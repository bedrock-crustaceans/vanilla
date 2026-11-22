import json
import sys

FIXED_POINT_SCALE = 10000


def read_ids(path):
    with open(path, encoding="utf-8") as handle:
        return {int(number): name for number, name in (line.split() for line in handle)}


def to_ranges(values):
    return [[values[index] / FIXED_POINT_SCALE, values[index + 1] / FIXED_POINT_SCALE] for index in range(0, 12, 2)]


def group_by_biome(capture_path, ids):
    with open(capture_path, encoding="utf-8") as handle:
        entries = json.load(handle)["entries"]
    grouped = {}
    for biome_id, *values in entries:
        grouped.setdefault(ids[biome_id], []).append(to_ranges(values))
    return grouped


def render(grouped):
    blocks = []
    for name in sorted(grouped):
        points = ",\n".join("    " + json.dumps(point, separators=(",", ":")) for point in grouped[name])
        blocks.append(f"  {json.dumps(name)}: [\n{points}\n  ]")
    return "{\n" + ",\n".join(blocks) + "\n}\n"


def main():
    if len(sys.argv) != 4:
        sys.exit("usage: convert_climate.py <capture.json> <biome ids file> <out.json>")
    capture_path, ids_path, out_path = sys.argv[1:]
    grouped = group_by_biome(capture_path, read_ids(ids_path))
    with open(out_path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(render(grouped))
    print(len(grouped), "biomes")


if __name__ == "__main__":
    main()
