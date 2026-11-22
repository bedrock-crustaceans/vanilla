import json
import struct
import sys
import time

from bds import Memory, Server, load_layout

NODE_KEY = 32
NODE_VALUE = 56
VALUE_PAYLOAD = 8
COMPOUND_MAP = 8
STRING_PAYLOAD = 8
NODE_SIZE = 96
TAG_SIZE = 40


def tree_nodes(memory, root):
    stack = []
    node = root
    while stack or node:
        while node:
            stack.append(node)
            node = memory.u64(node)
        node = stack.pop()
        yield node
        node = memory.u64(node + 8)


def read_value(memory, address, tags, base):
    kind = tags.get(memory.u64(address) - base)
    if kind is None:
        raise ValueError("a state value has a tag that is not in the layout")
    body = memory.read(address, TAG_SIZE)
    if kind == "byte":
        return bool(body[VALUE_PAYLOAD]) if body[VALUE_PAYLOAD] <= 1 else body[VALUE_PAYLOAD]
    if kind == "int":
        return struct.unpack_from("<i", body, VALUE_PAYLOAD)[0]
    if kind == "string":
        return memory.string(body, STRING_PAYLOAD)
    raise ValueError(f"a state value of kind {kind} is not supported")


def read_compound(memory, address, tags, base):
    root = memory.u64(address + COMPOUND_MAP + 8)
    result = {}
    for node in tree_nodes(memory, root):
        raw = memory.read(node, NODE_SIZE)
        key = memory.string(raw, NODE_KEY)
        value = node + NODE_VALUE
        if tags.get(memory.u64(value) - base) == "compound":
            result[key] = read_compound(memory, value, tags, base)
        else:
            result[key] = read_value(memory, value, tags, base)
    return result


def read_block(memory, address, layout, tags):
    compound = read_compound(memory, address + layout["serialization_offset"], tags, memory.base)
    name = compound["name"]
    states = dict(sorted(compound.get("states", {}).items()))
    (network_hash,) = struct.unpack("<I", memory.read(address + layout["hash_offset"], 4))
    return network_hash, [name, states]


def render(blocks):
    lines = ",\n".join(f'"{key}":{json.dumps(blocks[key], separators=(",", ":"))}' for key in sorted(blocks, key=int))
    return "{\n" + lines + "\n}\n"


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: block_states.py <bds dir> <out.json>")
    bds_dir, out_path = sys.argv[1:]
    layout = load_layout("block_states")
    tags = {offset: kind for kind, offset in layout["tags"].items()}
    server = Server(bds_dir, "capture_block_states", "1", 19395)
    server.start(240)
    try:
        time.sleep(5)
        memory = Memory(server.pid)
        addresses = [address for address in memory.scan(struct.pack("<Q", memory.base + layout["vtable"])) if address % 8 == 0]
        if not addresses:
            sys.exit("no block has the vtable from the layout, it is for another build of the server")
        blocks = {}
        for address in addresses:
            network_hash, block = read_block(memory, address, layout, tags)
            if str(network_hash) in blocks and blocks[str(network_hash)] != block:
                sys.exit(f"two blocks share the hash {network_hash}")
            blocks[str(network_hash)] = block
        with open(out_path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(render(blocks))
        print("written", out_path, len(blocks), flush=True)
    finally:
        server.stop()


if __name__ == "__main__":
    main()
