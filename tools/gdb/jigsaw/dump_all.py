import json
import os
import struct
import sys

import gdb

sys.path.insert(0, os.path.join(os.environ["TOOLS_DIR"], "gdb", "jigsaw"))
from common import BASE, CLASSES, LAYOUT, MAX_POINTER, MIN_POINTER, NL, PROCESSOR_KINDS, PROCESSORS, hashed_strings, hex_words, install_registry_dump, libcxx_string, pointers_between, read, string_view, tree_values, u64

ELEMENT_KINDS = {offset: kind for kind, offset in LAYOUT["elements"].items()}
RULE_LAYOUT = LAYOUT["rules"]
HASH_OFFSET = LAYOUT["block_states"]["hash_offset"]
PROCESSORS_OFFSET = LAYOUT["pool_element"]["processors_offset"]
PROTECTED_TAG = LAYOUT["protected_tag"]
PROTECTED_TAG_READERS = {"string": libcxx_string, "view": string_view}
ELEMENT_SIZE = PROCESSORS_OFFSET + 0x18
BLOCKS = {}


def block_name(pointer):
    if pointer in BLOCKS:
        return BLOCKS[pointer]
    result = {"ptr": hex(pointer)}
    try:
        raw = read(pointer, 0x200)
        result["hash"] = struct.unpack("<I", raw[HASH_OFFSET : HASH_OFFSET + 4])[0]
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
        out["blocks"] = [block_name(p) for p in tree_values(pointer + 8)]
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
    elif kind == "actor_match":
        out["actor"] = libcxx_string(pointer + 8)
    elif kind == "tag_string_matches":
        out["block"] = block_name(struct.unpack("<Q", raw[8:16])[0])
        out["key"] = libcxx_string(pointer + 16)
        out["value"] = libcxx_string(pointer + 40)
    else:
        out["words"] = hex_words(raw)
    return out


RULES = {}


def tag_vector(address):
    result = []
    try:
        begin, end = struct.unpack("<QQ", read(address, 16))
        for pointer in pointers_between(begin, end):
            source = struct.unpack("<Q", read(pointer, 8))[0]
            result.append({"source": predicate(source), "key": libcxx_string(pointer + 8), "value": libcxx_string(pointer + 32)})
    except Exception as error:
        result = {"error": str(error)}
    return result


def actor_vector(address):
    result = []
    try:
        begin, end = struct.unpack("<QQ", read(address, 16))
        for pointer in pointers_between(begin, end):
            source = struct.unpack("<Q", read(pointer, 8))[0]
            result.append({"actor": libcxx_string(pointer + 8), "source": predicate(source)})
    except Exception as error:
        result = {"error": str(error)}
    return result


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
        try:
            result = {"error": str(error), "raw": hex_words(read(address, 64))}
        except Exception as inner:
            result = {"error": str(error) + " / " + str(inner)}
    RULES[address] = result
    return result


def deep_name(pointer):
    if not (MIN_POINTER < pointer < MAX_POINTER):
        return None
    try:
        words = struct.unpack("<64Q", read(pointer, 0x200))
    except Exception:
        return None
    for word in words:
        if MIN_POINTER < word < MAX_POINTER:
            try:
                data = read(word, 48)
            except Exception:
                continue
            if data.startswith(b"minecraft:"):
                return data.split(bytes(1))[0].decode("latin1")
    return None


def try_name(pointer):
    if not (MIN_POINTER < pointer < MAX_POINTER):
        return None
    out = {}
    try:
        blob = read(pointer, 0x400)
        index = blob.find(b"minecraft:")
        if 0 <= index < 0x300:
            out["type_name"] = blob[index : blob.find(bytes(1), index)].decode("latin1")
    except Exception:
        pass
    try:
        out["block"] = block_name(pointer)
    except Exception:
        pass
    return out or None


def describe(pointer, depth):
    raw = read(pointer, 0x180)
    vtable = struct.unpack("<Q", raw[:8])[0] - BASE
    words = struct.unpack("<48Q", raw)
    result = {"ptr": hex(pointer), "vtable": vtable, "kind": PROCESSOR_KINDS.get(vtable, "unknown"), "words": hex_words(raw)}
    if vtable == PROCESSORS["rule"]:
        begin, end = words[1], words[2]
        result["rules_bytes"] = end - begin
        result["rule_words"] = RULE_LAYOUT["words"]
        result["rule_input_word"] = RULE_LAYOUT["input_word"]
        result["rule_block_word"] = RULE_LAYOUT["block_word"]
        result["random_block_match_input"] = RULE_LAYOUT["random_block_match_input"]
        result["rules_raw"] = [hex(w) for w in pointers_between(begin, end)]
        names = {}
        for index, w in enumerate(pointers_between(begin, end)):
            info = try_name(w)
            deep = deep_name(w)
            if info or deep:
                names[str(index)] = {"info": info, "deep": deep}
        result["rules_names"] = names
    if vtable == PROCESSORS["protected"]:
        result["protected"] = PROTECTED_TAG_READERS[PROTECTED_TAG["kind"]](pointer + PROTECTED_TAG["offset"])
    if vtable == PROCESSORS["capped"] and depth < 3:
        result["delegate"] = describe(words[1], depth + 1)
    return result


def dump(registry):
    words = struct.unpack("<8Q", read(registry, 64))
    node = words[2]
    elements = {}
    pools = []
    while node:
        name = libcxx_string(node + 0x10)
        pool = u64(node + 0x28)
        mem = struct.unpack("<12Q", read(pool, 96))
        begin, end = mem[3], mem[4]
        pointers = pointers_between(begin, end) if end > begin else ()
        pools.append({"name": name, "fallback": libcxx_string(pool + 0x30), "templates": [hex(p) for p in pointers]})
        for pointer in set(pointers):
            if pointer in elements:
                continue
            raw = read(pointer, ELEMENT_SIZE)
            vtable = struct.unpack("<Q", raw[:8])[0]
            elements[pointer] = {
                "vtable": vtable - BASE,
                "kind": ELEMENT_KINDS.get(vtable - BASE, "unknown"),
                "location": libcxx_string(pointer + 0x88),
                "id": libcxx_string(pointer + 0xA0),
                "settings": list(raw[0xE8:0xEB]),
                "processors": hex(struct.unpack("<Q", raw[PROCESSORS_OFFSET : PROCESSORS_OFFSET + 8])[0]),
                "block_rules": hex(struct.unpack("<Q", raw[0xD0:0xD8])[0]),
                "tag_rules": hex(struct.unpack("<Q", raw[0xD8:0xE0])[0]),
                "actor_rules": hex(struct.unpack("<Q", raw[0xE0:0xE8])[0]),
                "words": hex_words(raw),
            }
        node = u64(node)
    unknown = sorted({element["vtable"] for element in elements.values() if element["kind"] == "unknown"})
    if unknown:
        raise RuntimeError(f"pool element vtables {unknown} are not in the layout, it is for another build of the server")
    rules = {}
    for element in elements.values():
        for key, reader in (("block_rules", rule_vector), ("tag_rules", tag_vector), ("actor_rules", actor_vector)):
            address = int(element[key], 16)
            if address and (key, element[key]) not in rules:
                rules[(key, element[key])] = reader(address)
    rules = {key[0] + ":" + key[1]: value for key, value in rules.items()}
    gdb.write("RULES " + json.dumps(rules) + NL)
    procs = {}
    for element in elements.values():
        address = int(element["processors"], 16)
        if address in procs:
            continue
        vb, ve = struct.unpack("<QQ", read(address, 16))
        entries = []
        if ve > vb:
            refs = pointers_between(vb, ve)
            for index in range(0, len(refs), 2):
                entries.append(describe(refs[index], 0))
        procs[address] = entries
    gdb.write("PROCS " + json.dumps({hex(k): v for k, v in procs.items() if v}) + NL)
    gdb.write("DUMP " + json.dumps({"pools": pools, "elements": {hex(k): v for k, v in elements.items()}}) + NL)
    gdb.write("POOLS " + str(len(pools)) + NL)


install_registry_dump(dump)
