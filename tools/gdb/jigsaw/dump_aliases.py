import json
import os
import struct
import sys

import gdb

sys.path.insert(0, os.path.join(os.environ["TOOLS_DIR"], "gdb", "jigsaw"))
from common import ALIASES, BASE, CLASSES, NL, hashed_strings, hex_words, install_registry_dump, libcxx_string, pointers_between, read, tree_values, u64

BLOCKS = {}


def block_name(pointer):
    if pointer in BLOCKS:
        return BLOCKS[pointer]
    result = {"ptr": hex(pointer)}
    try:
        raw = read(pointer, 0x80)
        result["words"] = hex_words(raw)
        legacy = struct.unpack("<Q", raw[0x68:0x70])[0]
        blob = read(legacy, 0x400)
        index = blob.find(b"minecraft:")
        if index >= 0:
            result["name"] = blob[index : blob.find(bytes(1), index)].decode("latin1")
    except Exception as error:
        result["error"] = str(error)
    BLOCKS[pointer] = result
    return result


def predicate(pointer):
    if not pointer:
        return None
    raw = read(pointer, 0x80)
    vtable = struct.unpack("<Q", raw[:8])[0] - BASE
    kind = CLASSES.get(vtable, "unknown_" + str(vtable))
    out = {"kind": kind}
    if kind in ("always_true_except", "true_if_found"):
        out["blocks"] = [block_name(p).get("name") for p in tree_values(pointer + 8)]
        out["probability"] = struct.unpack("<f", raw[0x20:0x24])[0]
    elif kind == "block_match":
        begin, end = struct.unpack("<QQ", raw[8:24])
        out["blocks"] = hashed_strings(begin, end)
    elif kind == "block_match_random":
        out["block"] = block_name(struct.unpack("<Q", raw[8:16])[0])
        out["probability"] = struct.unpack("<f", raw[16:20])[0]
    elif kind == "axis_aligned_position":
        out["min_chance"], out["max_chance"] = struct.unpack("<ff", raw[8:16])
        out["min_dist"], out["max_dist"] = struct.unpack("<ii", raw[16:24])
        out["axis"] = raw[24]
    elif kind == "tag_string_matches":
        out["block"] = block_name(struct.unpack("<Q", raw[8:16])[0])
        out["key"] = libcxx_string(pointer + 16)
        out["value"] = libcxx_string(pointer + 40)
    else:
        out["words"] = hex_words(raw)
    return out


RULES = {}


def rule_vector(address):
    if not address:
        return None
    if address in RULES:
        return RULES[address]
    result = []
    try:
        begin, end = struct.unpack("<QQ", read(address, 16))
        for pointer in pointers_between(begin, end):
            raw = read(pointer, 0x40)
            source, target, position, block = struct.unpack("<4Q", raw[:32])
            result.append(
                {
                    "source": predicate(source),
                    "target": predicate(target),
                    "position": predicate(position),
                    "block": block_name(block),
                    "words": hex_words(raw),
                }
            )
    except Exception as error:
        result = str(error)
    RULES[address] = result
    return result


def regions():
    pid = gdb.selected_inferior().pid
    out = []
    for line in open("/proc/" + str(pid) + "/maps"):
        parts = line.split()
        if "rw" not in parts[1]:
            continue
        low, high = (int(x, 16) for x in parts[0].split("-"))
        if high - low > 0x40000000:
            continue
        out.append((low, high))
    return out


def search(value_bytes, areas):
    found = []
    for low, high in areas:
        position = low
        while position < high:
            chunk = min(0x400000, high - position)
            try:
                data = read(position, chunk)
            except Exception:
                position += chunk
                continue
            start = 0
            while True:
                index = data.find(value_bytes, start)
                if index < 0:
                    break
                found.append(position + index)
                start = index + 1
            position += chunk
    return found


def dump(registry):
    areas = regions()
    kinds = {BASE + ALIASES[name]: name for name in ("direct", "random", "group")}
    objects = {}
    for vtable, kind in kinds.items():
        for address in search(struct.pack("<Q", vtable), areas):
            objects[address] = kind
    out = {}
    referenced = set()
    for address, kind in objects.items():
        entry = {"kind": kind}
        try:
            if kind == "direct":
                entry["id"] = libcxx_string(address + 8)
                entry["target"] = libcxx_string(address + 32)
            elif kind == "random":
                entry["id"] = libcxx_string(address + 8)
                begin, end = struct.unpack("<QQ", read(address + 32, 16))
                targets = []
                for item in range(begin, end, 32):
                    weight = struct.unpack("<i", read(item + 24, 4))[0]
                    targets.append([weight, libcxx_string(item)])
                entry["targets"] = targets
            else:
                begin, end = struct.unpack("<QQ", read(address + 8, 16))
                groups = []
                for item in range(begin, end, 32):
                    weight = struct.unpack("<i", read(item + 24, 4))[0]
                    vbegin, vend = struct.unpack("<QQ", read(item, 16))
                    members = []
                    for ref in range(vbegin, vend, 16):
                        member = u64(ref)
                        members.append(hex(member))
                        referenced.add(member)
                    groups.append([weight, members])
                entry["groups"] = groups
        except Exception as error:
            entry["error"] = str(error)
        out[hex(address)] = entry
    roots = [a for a in objects if a not in referenced and objects[a] != "direct"]
    hits = []
    for root in roots:
        for location in search(struct.pack("<Q", root), areas):
            hits.append((location, root))
    hits.sort()
    order = [hex(root) for _, root in hits]
    gdb.write("ALIAS " + json.dumps({"objects": out, "referenced": [hex(x) for x in referenced], "root_order": order, "root_locations": [hex(l) for l, _ in hits]}) + NL)
    gdb.write("POOLS done" + NL)


install_registry_dump(dump)
