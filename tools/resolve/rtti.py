import mmap
import struct
from collections import defaultdict

PT_LOAD = 1
PT_DYNAMIC = 2
DT_NULL = 0
DT_RELA = 7
DT_RELASZ = 8
R_X86_64_RELATIVE = 8
WORD = 8


class Elf:
    def __init__(self, path):
        self.handle = open(path, "rb")
        self.data = mmap.mmap(self.handle.fileno(), 0, access=mmap.ACCESS_READ)
        self.segments = self._load_segments()
        self.relative = self._load_relative_relocations()
        self._slots_by_target = None

    def close(self):
        self.data.close()
        self.handle.close()

    def _load_segments(self):
        header_offset, = struct.unpack_from("<Q", self.data, 0x20)
        entry_size, count = struct.unpack_from("<HH", self.data, 0x36)
        self.dynamic = None
        loads = []
        for index in range(count):
            kind, _, offset, address, _, file_size, memory_size, _ = struct.unpack_from("<IIQQQQQQ", self.data, header_offset + index * entry_size)
            if kind == PT_LOAD:
                loads.append((address, offset, file_size))
            elif kind == PT_DYNAMIC:
                self.dynamic = (offset, file_size)
        return loads

    def file_offset(self, address):
        for start, offset, size in self.segments:
            if start <= address < start + size:
                return offset + address - start
        return None

    def _load_relative_relocations(self):
        offset, size = self.dynamic
        tags = {}
        for position in range(offset, offset + size, 16):
            tag, value = struct.unpack_from("<qQ", self.data, position)
            if tag == DT_NULL:
                break
            tags[tag] = value
        start = self.file_offset(tags[DT_RELA])
        table = self.data[start : start + tags[DT_RELASZ]]
        return {slot: addend for slot, info, addend in struct.iter_unpack("<QQq", table) if info & 0xFFFFFFFF == R_X86_64_RELATIVE}

    def section(self, name):
        header_offset, = struct.unpack_from("<Q", self.data, 0x28)
        entry_size, count, names_index = struct.unpack_from("<HHH", self.data, 0x3A)
        headers = [struct.unpack_from("<IIQQQQ", self.data, header_offset + index * entry_size) for index in range(count)]
        names_offset = headers[names_index][4]
        for name_offset, _, _, address, _, size in headers:
            start = names_offset + name_offset
            if bytes(self.data[start : self.data.find(b"\0", start)]) == name.encode():
                return address, size
        raise LookupError(f"no section {name}")

    def pointer(self, address):
        return self.relative.get(address)

    def is_plain_zero(self, address):
        offset = self.file_offset(address)
        return address not in self.relative and offset is not None and struct.unpack_from("<Q", self.data, offset)[0] == 0

    def c_string(self, address, limit=256):
        offset = self.file_offset(address)
        if offset is None:
            return None
        return bytes(self.data[offset : offset + limit]).split(b"\0", 1)[0]

    def slots_pointing_to(self, target):
        if self._slots_by_target is None:
            index = defaultdict(list)
            for slot, addend in self.relative.items():
                index[addend].append(slot)
            self._slots_by_target = index
        return self._slots_by_target.get(target, [])

    def string_addresses(self, text):
        needle = b"\0" + text + b"\0"
        addresses = []
        position = self.data.find(needle)
        while position != -1:
            addresses.append(self.address_of(position + 1))
            position = self.data.find(needle, position + 1)
        return [address for address in addresses if address is not None]

    def address_of(self, file_offset):
        for start, offset, size in self.segments:
            if offset <= file_offset < offset + size:
                return start + file_offset - offset
        return None


def typeinfos(elf, mangled_name):
    found = []
    for name_address in elf.string_addresses(mangled_name.encode()):
        for slot in elf.slots_pointing_to(name_address):
            found.append(slot - WORD)
    return found


def primary_vtables(elf, typeinfo):
    vtables = []
    for slot in elf.slots_pointing_to(typeinfo):
        if elf.is_plain_zero(slot - WORD) and elf.pointer(slot + WORD) is not None:
            vtables.append(slot + WORD)
    return vtables


def primary_vtable(elf, mangled_name):
    candidates = [vtable for typeinfo in typeinfos(elf, mangled_name) for vtable in primary_vtables(elf, typeinfo)]
    if len(candidates) != 1:
        raise LookupError(f"{mangled_name}: expected one primary vtable, found {len(candidates)}")
    return candidates[0]


def class_name(elf, vtable):
    typeinfo = elf.pointer(vtable - WORD)
    name_address = elf.pointer(typeinfo + WORD) if typeinfo is not None else None
    return elf.c_string(name_address).decode() if name_address is not None else None


SINGLE_INHERITANCE = "N10__cxxabiv120__si_class_type_infoE"
MULTIPLE_INHERITANCE = "N10__cxxabiv121__vmi_class_type_infoE"
SINGLE_BASE_OFFSET = 2 * WORD
MULTIPLE_BASES_OFFSET = 24
MULTIPLE_BASE_SIZE = 16
MULTIPLE_BASE_COUNT_OFFSET = 20
MAX_BASES = 16


def typeinfo_kind(elf, typeinfo):
    vtable = elf.pointer(typeinfo)
    return class_name(elf, vtable) if vtable is not None else None


def derived_typeinfos(elf, base):
    derived = set()
    for slot in elf.slots_pointing_to(base):
        single = slot - SINGLE_BASE_OFFSET
        if typeinfo_kind(elf, single) == SINGLE_INHERITANCE:
            derived.add(single)
        for index in range(MAX_BASES):
            multiple = slot - MULTIPLE_BASES_OFFSET - MULTIPLE_BASE_SIZE * index
            if typeinfo_kind(elf, multiple) == MULTIPLE_INHERITANCE and struct.unpack_from("<I", elf.data, elf.file_offset(multiple) + MULTIPLE_BASE_COUNT_OFFSET)[0] > index:
                derived.add(multiple)
    return derived


def descendants(elf, mangled_name):
    roots = typeinfos(elf, mangled_name)
    if len(roots) != 1:
        raise LookupError(f"{mangled_name}: expected one typeinfo, found {len(roots)}")
    seen, pending = set(), [roots[0]]
    while pending:
        for typeinfo in derived_typeinfos(elf, pending.pop()) - seen:
            seen.add(typeinfo)
            pending.append(typeinfo)
    return seen


def containing_vtable(elf, slot, limit=4096):
    address = slot
    for _ in range(limit):
        address -= WORD
        typeinfo = elf.pointer(address)
        if typeinfo is not None and elf.is_plain_zero(address - WORD) and elf.pointer(typeinfo + WORD) is not None and elf.pointer(address + WORD) is not None:
            return address + WORD, (slot - address - WORD) // WORD
    return None
