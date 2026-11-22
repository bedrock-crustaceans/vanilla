import json
import os
import struct
import sys
import time

from bds import Memory, Server, load_layout
from biomes import find_biomes

ENTRY_STRIDE = 224
NODE_STRIDE = 160
ENTRY_RANGE_COUNT = 12
MIN_ENTRIES = 1000
MIN_RUN = 8
MAX_ENTRIES = 40000
MAX_PARAMETER = 12000
ENTRY_LAYOUT = "biome bedrock id, then min and max of temperature, humidity, continentalness, erosion, depth, weirdness (quantised int64, value * 10000); the offset parameter is 0 for every entry and omitted"
TREE_LAYOUT = "depth first list of [depth, entry index or -1 for an inner node]"


def start_server(bds_dir, seed):
    server = Server(bds_dir, "capture", seed, 19391)
    server.start(180)
    time.sleep(3)
    for command in os.environ.get("BDS_COMMANDS", "tickingarea add 0 0 0 48 0 48 probe true").split(";"):
        if command:
            server.send(command)
    time.sleep(int(os.environ.get("BDS_WAIT", "25")))
    return server


def is_entry(memory, address, biomes):
    try:
        pointer = memory.u64(address)
        ranges = memory.i64s(address + 8, ENTRY_RANGE_COUNT)
    except (OSError, struct.error):
        return False
    pairs = zip(ranges[::2], ranges[1::2])
    return pointer in biomes and all(-MAX_PARAMETER <= low <= high <= MAX_PARAMETER for low, high in pairs)


def find_entry_vector(memory, biomes):
    for pointer in biomes:
        for hit in memory.scan(struct.pack("<Q", pointer)):
            if all(is_entry(memory, hit + ENTRY_STRIDE * index, biomes) for index in range(MIN_RUN)):
                begin = hit
                while is_entry(memory, begin - ENTRY_STRIDE, biomes):
                    begin -= ENTRY_STRIDE
                return begin
    sys.exit("entry vector not found")


def find_vector_holder(memory, begin):
    for hit in memory.scan(struct.pack("<Q", begin)):
        end, capacity = struct.unpack("<QQ", memory.read(hit + 8, 16))
        length = end - begin
        if end > begin and length % ENTRY_STRIDE == 0 and MIN_ENTRIES < length // ENTRY_STRIDE < MAX_ENTRIES and capacity >= end:
            return hit
    sys.exit("vector holder not found")


def read_entries(memory, begin, count, biomes):
    entries = []
    by_key = {}
    for index in range(count):
        base = begin + index * ENTRY_STRIDE
        pointer = memory.u64(base)
        ranges = memory.i64s(base + 8, ENTRY_RANGE_COUNT)
        biome_id = biomes[pointer][0]
        entries.append([biome_id, *ranges])
        by_key.setdefault((pointer, ranges), []).append(index)
        offset = memory.i64s(base + 8 + 8 * ENTRY_RANGE_COUNT, 1)[0]
        if offset != 0:
            print("nonzero offset at", index, offset)
    return entries, by_key


def read_tree(memory, root, by_key):
    tree = []
    used = {}

    def walk(node, depth):
        params = memory.i64s(node, 14)
        children_begin, children_end = struct.unpack("<QQ", memory.read(node + 112, 16))
        pointer = memory.u64(node + 136)
        has_biome = memory.read(node + 144, 1)[0]
        if has_biome:
            key = (pointer, params[:ENTRY_RANGE_COUNT])
            slot = used.get(key, 0)
            used[key] = slot + 1
            tree.append([depth, by_key[key][slot]])
        else:
            tree.append([depth, -1])
        for child in range(children_begin, children_end, NODE_STRIDE):
            walk(child, depth + 1)

    sys.setrecursionlimit(10000)
    walk(root, 0)
    return tree


def write_capture(path, entries, tree):
    compact = {"separators": (",", ":")}
    entry_lines = ",\n".join(json.dumps(entry, **compact) for entry in entries)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("{\n")
        handle.write(f'"entry_layout": {json.dumps(ENTRY_LAYOUT)},\n')
        handle.write(f'"entries": [\n{entry_lines}\n],\n')
        handle.write(f'"tree_layout": {json.dumps(TREE_LAYOUT)},\n')
        handle.write(f'"tree": {json.dumps(tree, **compact)}\n}}\n')


def main():
    if len(sys.argv) not in (3, 4):
        sys.exit("usage: biome_climate.py <bds dir> <out.json> [seed]")
    bds_dir, out_path = sys.argv[1:3]
    seed = sys.argv[3] if len(sys.argv) == 4 else "1"

    server = start_server(bds_dir, seed)
    try:
        print("server up, pid", server.pid, flush=True)
        memory = Memory(server.pid)

        biomes = find_biomes(memory, load_layout("biomes"))
        print("biome objects", len(biomes), flush=True)
        begin = find_entry_vector(memory, biomes)
        print("entry vector at", hex(begin), flush=True)
        holder = find_vector_holder(memory, begin)
        count = (memory.u64(holder + 8) - begin) // ENTRY_STRIDE
        print("ParameterList at", hex(holder), "entries", count, flush=True)

        entries, by_key = read_entries(memory, begin, count, biomes)
        root = holder + 24
        print("tree engaged", memory.read(root + 160, 1)[0], flush=True)
        tree = read_tree(memory, root, by_key)
        print("tree nodes", len(tree), flush=True)

        write_capture(out_path, entries, tree)
        print("written", out_path)
    finally:
        server.stop()


if __name__ == "__main__":
    main()
