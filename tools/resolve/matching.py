import difflib
import hashlib
from bisect import bisect_left
from collections import Counter, defaultdict, namedtuple

from rtti import WORD

WINDOW = 48
PREFIX = 16
PADDING = bytes([0xCC, 0xCC])
RELATIVE_JUMPS = (0xE8, 0xE9)
CONDITIONAL_JUMP_PREFIX = 0x0F
CONDITIONAL_JUMPS = range(0x80, 0x90)
LEGACY_PREFIXES = (0x66, 0xF2, 0xF3)
REX_PREFIXES = range(0x40, 0x50)
MODRM_OPCODES = frozenset((0x8B, 0x8D, 0x89, 0x03, 0x2B, 0x3B, 0x39, 0x01, 0x29, 0x83, 0x81, 0xC7, 0xFF, 0x85, 0x84, 0x80, 0x88, 0x8A, 0x63, 0x2D, 0x0B, 0x09, 0x23, 0x21, 0x33, 0x31, 0xC6, 0x38, 0x3A, 0xF6, 0xF7))
TWO_BYTE_MODRM_OPCODES = frozenset((0xB6, 0xB7, 0xBE, 0xBF, 0x28, 0x29, 0x10, 0x11, 0x6F, 0x7F, 0xD6, 0xEF, 0x57, 0x1F, 0xAF, 0x2E, 0x2F, 0x54, 0x58, 0x59, 0x5C, 0x6E, 0x7E, 0xA3, 0xAB, 0xBA, 0xBC, 0xBD))
TWO_BYTE_MODRM_RANGES = (range(0x40, 0x50), range(0x90, 0xA0))
MODE_RIP = 0
MODE_DISPLACEMENT = 2
RM_RIP = 5
RM_SIB = 4
DISPLACEMENT = 4
ANCHOR_MIN_SLOTS = 2
RARE_HASH = 60
WINDOW_MARGIN = 80
VOTED_CANDIDATES = 25

Fingerprint = namedtuple("Fingerprint", "body prefix")


def displacement_at(code, position):
    size = len(code)
    cursor = position
    if code[cursor] in LEGACY_PREFIXES and cursor + 1 < size:
        cursor += 1
    if code[cursor] in REX_PREFIXES and cursor + 1 < size:
        cursor += 1
    if code[cursor] == 0x0F and cursor + 2 < size and (code[cursor + 1] in TWO_BYTE_MODRM_OPCODES or any(code[cursor + 1] in span for span in TWO_BYTE_MODRM_RANGES)):
        cursor += 1
    elif code[cursor] not in MODRM_OPCODES:
        return None
    if cursor + 2 > size:
        return None
    mode, rm = code[cursor + 1] >> 6, code[cursor + 1] & 7
    if mode == MODE_RIP and rm == RM_RIP:
        start = cursor + 2
    elif mode == MODE_DISPLACEMENT:
        start = cursor + 3 if rm == RM_SIB else cursor + 2
    else:
        return None
    return start if start + DISPLACEMENT <= size else None


def mask(code):
    code = bytearray(code)
    size = len(code)
    position = 0
    while position < size:
        if code[position] in RELATIVE_JUMPS and position + 5 <= size:
            code[position + 1 : position + 5] = bytes(DISPLACEMENT)
            position += 5
            continue
        if code[position] == CONDITIONAL_JUMP_PREFIX and position + 6 <= size and code[position + 1] in CONDITIONAL_JUMPS:
            code[position + 2 : position + 6] = bytes(DISPLACEMENT)
            position += 6
            continue
        start = displacement_at(code, position)
        if start is None:
            position += 1
            continue
        code[start : start + DISPLACEMENT] = bytes(DISPLACEMENT)
        position = start + DISPLACEMENT
    return bytes(code)


class Image:
    def __init__(self, elf):
        self.elf = elf
        self.code = [elf.section(".text"), elf.section(".plt")]
        start, size = elf.section(".data.rel.ro")
        self.vtables = self._vtables(start, start + size)
        self.order = sorted(self.vtables)
        self.positions = {vtable: position for position, vtable in enumerate(self.order)}
        self._fingerprints = {}

    def in_code(self, address):
        return any(start <= address < start + size for start, size in self.code)

    def _vtables(self, start, end):
        tables, run = {}, []
        for slot in sorted(slot for slot in self.elf.relative if start <= slot < end):
            if run and slot == run[-1] + WORD and self.in_code(self.elf.relative[slot]):
                run.append(slot)
                continue
            if run:
                tables[run[0]] = [self.elf.relative[member] for member in run]
            run = [slot] if self.in_code(self.elf.relative[slot]) else []
        if run:
            tables[run[0]] = [self.elf.relative[member] for member in run]
        return tables

    def fingerprint(self, function):
        found = self._fingerprints.get(function)
        if found is None:
            offset = self.elf.file_offset(function)
            code = bytes(self.elf.data[offset : offset + WINDOW])
            end = code.find(PADDING)
            masked = mask(code if end < 0 else code[:end])
            found = Fingerprint(hashlib.md5(masked).digest()[:8], hashlib.md5(masked[:PREFIX]).digest()[:4])
            self._fingerprints[function] = found
        return found

    def fingerprints(self, vtable):
        return [self.fingerprint(function) for function in self.vtables[vtable]]

    def containing(self, function):
        return [vtable for vtable, functions in self.vtables.items() if function in functions]


def block_family(image, minimum_slots=100, shared=0.3):
    large = {vtable: functions for vtable, functions in image.vtables.items() if len(functions) >= minimum_slots}
    holders = defaultdict(set)
    for vtable, functions in large.items():
        for index, function in enumerate(functions):
            holders[(index, function)].add(vtable)
    best = set()
    for vtable, functions in large.items():
        common = Counter()
        for index, function in enumerate(functions):
            for other in holders[(index, function)]:
                common[other] += other != vtable
        family = {vtable} | {other for other, count in common.items() if count >= shared * len(functions) and len(large[other]) >= len(functions)}
        if len(family) > len(best):
            best = family
    return sorted(best)


def ratio(first, second):
    return difflib.SequenceMatcher(None, first, second, autojunk=False).ratio()


class Matcher:
    def __init__(self, old, new):
        self.old, self.new = old, new
        self.anchors = self._anchors()
        self.anchor_positions = [position for position, _ in self.anchors]
        self.index = self._index()

    def _signatures(self, image, key):
        return [tuple(getattr(fingerprint, key) for fingerprint in image.fingerprints(vtable)) for vtable in image.order]

    def _anchors(self):
        old, new = self._signatures(self.old, "body"), self._signatures(self.new, "body")
        old_counts, new_counts = Counter(old), Counter(new)
        anchors = []
        for tag, old_start, old_end, new_start, _ in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes():
            if tag != "equal":
                continue
            for offset in range(old_end - old_start):
                signature = old[old_start + offset]
                if len(signature) >= ANCHOR_MIN_SLOTS and old_counts[signature] == 1 and new_counts[signature] == 1:
                    anchors.append((old_start + offset, new_start + offset))
        return anchors

    def _index(self):
        counts = Counter(fingerprint.prefix for vtable in self.new.order for fingerprint in self.new.fingerprints(vtable))
        index = defaultdict(list)
        for vtable in self.new.order:
            for prefix in {fingerprint.prefix for fingerprint in self.new.fingerprints(vtable)}:
                if counts[prefix] <= RARE_HASH:
                    index[prefix].append(vtable)
        return index

    def _candidates(self, vtable):
        position = self.old.positions[vtable]
        after = bisect_left(self.anchor_positions, position)
        low = self.anchors[after - 1][1] if after > 0 else 0
        high = self.anchors[after][1] if after < len(self.anchors) else len(self.new.order) - 1
        found = set(self.new.order[max(0, low - WINDOW_MARGIN) : high + WINDOW_MARGIN])
        votes = Counter()
        for prefix in {fingerprint.prefix for fingerprint in self.old.fingerprints(vtable)}:
            votes.update(self.index.get(prefix, ()))
        found.update(candidate for candidate, _ in votes.most_common(VOTED_CANDIDATES))
        return found

    def rank(self, vtable):
        old = [fingerprint.prefix for fingerprint in self.old.fingerprints(vtable)]
        ranked = [(ratio(old, [fingerprint.prefix for fingerprint in self.new.fingerprints(candidate)]), candidate) for candidate in self._candidates(vtable)]
        return sorted(ranked, reverse=True)

    def slots(self, old_vtable, new_vtable):
        old = [fingerprint.prefix for fingerprint in self.old.fingerprints(old_vtable)]
        new = [fingerprint.prefix for fingerprint in self.new.fingerprints(new_vtable)]
        mapping = {}
        for tag, old_start, old_end, new_start, _ in difflib.SequenceMatcher(None, old, new, autojunk=False).get_opcodes():
            if tag == "equal":
                mapping.update({old_start + offset: new_start + offset for offset in range(old_end - old_start)})
        return mapping
