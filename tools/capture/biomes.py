import json
import struct
import sys
import time

from bds import Memory, Server, load_layout

OBJECT_SIZE = 512
NAME_PREFIX = "minecraft:"
ANCHORS = {"ocean": 0, "plains": 1, "desert": 2, "forest": 4, "taiga": 5, "swampland": 6, "river": 7, "hell": 8, "the_end": 9}


def find_biomes(memory, layout):
    vtable = struct.pack("<Q", memory.base + layout["vtable"])
    biomes = {}
    for address in memory.scan(vtable):
        if address % 8:
            continue
        try:
            raw = memory.read(address, OBJECT_SIZE)
        except OSError:
            continue
        name = memory.string(raw, layout["name_offset"])
        if name and name.startswith(NAME_PREFIX):
            (biome_id,) = struct.unpack_from("<H", raw, layout["id_offset"])
            biomes[address] = (biome_id, name[len(NAME_PREFIX) :])
    check(biomes)
    return biomes


def check(biomes):
    if not biomes:
        sys.exit("no biome object has the vtable from the layout, it is for another build of the server")
    ids = {}
    for biome_id, name in biomes.values():
        ids[name] = biome_id
    wrong = {name: (ids.get(name), expected) for name, expected in ANCHORS.items() if ids.get(name) != expected}
    if wrong:
        sys.exit(f"biome name or id offsets of the layout do not hold, (found, expected) {wrong}")
    if len(set(ids.values())) != len(ids):
        sys.exit("biome ids are not unique, the id offset of the layout does not hold")


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: biomes.py <bds dir> <out ids.json>")
    bds_dir, out_path = sys.argv[1:]
    server = Server(bds_dir, "capture_biomes", "1", 19394)
    server.start(240)
    try:
        time.sleep(5)
        biomes = find_biomes(Memory(server.pid), load_layout("biomes"))
        ids = sorted(set(biomes.values()))
        rows = ",\n".join(f"  {json.dumps(name)}: {biome_id}" for biome_id, name in ids)
        with open(out_path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write("{\n" + rows + "\n}\n")
        print("written", out_path, len(ids), flush=True)
    finally:
        server.stop()


if __name__ == "__main__":
    main()
