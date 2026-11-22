import json
import re
import struct
import sys
import time
from collections import Counter

from bds import Memory, Server, is_pointer, layout_file, load_layout

SCAN_CHUNK = 1 << 26
DEFAULT_OBJECT_SIZE = 1024
TAG_ELEMENT_SIZES = (32, 40, 48)
MAX_TAG_VECTOR_BYTES = 1 << 16
VTABLE_SHIFTS = (0, 16)


def load_vtable_pointers(base):
    with open(layout_file("BDS_VTABLES", "blocktype_vtables.json"), encoding="utf-8") as handle:
        offsets = json.load(handle)
    return {base + offset + shift for shift in VTABLE_SHIFTS for offset in offsets}


def find_candidates(memory, vtable_pointers):
    prefixes = range(min(vtable_pointers) >> 24, (max(vtable_pointers) >> 24) + 1)
    patterns = [re.compile(rb".{3}" + re.escape(prefix.to_bytes(5, "little")), re.S) for prefix in prefixes]
    candidates = []
    for address, block in memory.chunks(SCAN_CHUNK):
        for pattern in patterns:
            for match in pattern.finditer(block):
                position = match.start()
                if position % 8 == 0 and struct.unpack_from("<Q", block, position)[0] in vtable_pointers:
                    candidates.append(address + position)
    return candidates


def read_objects(memory, addresses, size):
    objects = []
    for address in addresses:
        try:
            objects.append(memory.read(address, size))
        except OSError:
            pass
    return objects


def is_block_name(text):
    return bool(text) and text.startswith("minecraft:") and text.replace("_", "").replace(":", "").isalnum()


def detect_name_offset(memory, objects, size):
    offsets = Counter()
    for raw in objects:
        for offset in range(8, size - 24, 8):
            if is_block_name(memory.string(raw, offset)):
                offsets[offset] += 1
    print("name offsets", offsets.most_common(6), flush=True)
    return offsets.most_common(1)[0][0] if offsets else 0


def tag_names(memory, raw, offset, element):
    begin, end, capacity = struct.unpack_from("<QQQ", raw, offset)
    if not (is_pointer(begin) and begin < end <= capacity < 0x7FFFFFFFFFFF):
        return None
    if (end - begin) % element or capacity - begin > MAX_TAG_VECTOR_BYTES:
        return None
    names = []
    for index in range((end - begin) // element):
        try:
            record = memory.read(begin + index * element, element)
        except OSError:
            return None
        text = memory.string(record, 8)
        if not text or not all(char.isalnum() or char in "_:." for char in text):
            return None
        names.append(text)
    return names


def detect_tag_layout(memory, named, size):
    scores = Counter()
    samples = {}
    for name, raw in named:
        for offset in range(8, size - 24, 8):
            for element in TAG_ELEMENT_SIZES:
                names = tag_names(memory, raw, offset, element)
                if names:
                    scores[(offset, element)] += 1
                    samples.setdefault((offset, element), (name, names[:4]))
    print("tag vector candidates", [(key, count, samples[key]) for key, count in scores.most_common(5)], flush=True)
    return scores.most_common(1)[0][0] if scores else (0, 0)


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: blocks.py <bds dir> <out.json>")
    bds_dir, out_path = sys.argv[1:]
    layout = load_layout("blocks")
    size = layout.get("object_size", DEFAULT_OBJECT_SIZE)

    server = Server(bds_dir, "capture_blocks", "1", 19393)
    server.start(240)
    try:
        time.sleep(5)
        memory = Memory(server.pid)
        print("image base", hex(memory.base), "writable regions", len(memory.regions), flush=True)

        candidates = find_candidates(memory, load_vtable_pointers(memory.base))
        print("candidate objects", len(candidates), flush=True)
        if not candidates:
            sys.exit("no block type object has a vtable from the layout, it is for another build of the server")
        objects = read_objects(memory, candidates, size)

        name_offset = int(layout.get("name_offset") or detect_name_offset(memory, objects, size))
        named = [(name, raw) for raw in objects if (name := memory.string(raw, name_offset)) and name.startswith("minecraft:")]
        print("named block types", len(named), "unique", len({name for name, _ in named}), flush=True)

        if layout.get("tag_offset"):
            tag_offset, tag_element = layout["tag_offset"], layout["tag_element"]
        else:
            tag_offset, tag_element = detect_tag_layout(memory, named, size)

        records = {}
        for name, raw in named:
            tags = tag_names(memory, raw, tag_offset, tag_element) if tag_offset else None
            records[name] = {"tags": tags or [], "raw": raw.hex()}
        capture = {"image_base": memory.base, "name_offset": name_offset, "tag_offset": tag_offset, "tag_element": tag_element, "blocks": records}
        with open(out_path, "w", encoding="utf-8") as handle:
            json.dump(capture, handle)
        print("written", out_path, len(records), "with tags", sum(1 for record in records.values() if record["tags"]), flush=True)
    finally:
        server.stop()


if __name__ == "__main__":
    main()
