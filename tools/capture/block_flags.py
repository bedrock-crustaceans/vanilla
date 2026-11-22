import json
import struct
import sys

from bds import load_layout


def support_of(properties, layout):
    if (properties >> layout["support_all_bit"]) & 1:
        return "all"
    if (properties >> layout["support_top_bit"]) & 1:
        return "top"
    return "none"


def describe(raw, layout):
    properties = struct.unpack_from("<Q", raw, layout["properties_offset"])[0]
    flags = raw[layout["flags_offset"]]
    return {
        "support": support_of(properties, layout),
        "solid": bool((flags >> layout["solid_bit"]) & 1),
        "blocking": bool((flags >> layout["blocking_bit"]) & 1),
        "thin": struct.unpack_from("<f", raw, layout["thickness_offset"])[0] > 0.0,
    }


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: block_flags.py <blocks capture.json> <out.json>")
    capture_path, out_path = sys.argv[1:]
    layout = load_layout("blocks")
    with open(capture_path, encoding="utf-8") as handle:
        blocks = json.load(handle)["blocks"]

    table = {name.removeprefix("minecraft:"): describe(bytes.fromhex(blocks[name]["raw"]), layout) for name in sorted(blocks)}
    lines = [f"  {json.dumps(name)}: {json.dumps(entry)}" for name, entry in table.items()]
    with open(out_path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("{\n" + ",\n".join(lines) + "\n}\n")
    print(len(table), "blocks written to", out_path)


if __name__ == "__main__":
    main()
