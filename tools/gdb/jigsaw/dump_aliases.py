import json
import os
import struct
import sys

import gdb

sys.path.insert(0, os.path.join(os.environ["TOOLS_DIR"], "gdb", "jigsaw"))
from common import ALIASES, BASE, NL, install_registry_dump, libcxx_string, read, u64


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
