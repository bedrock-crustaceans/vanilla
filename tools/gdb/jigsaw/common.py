import json
import os
import struct

import gdb

TOOLS_DIR = os.environ["TOOLS_DIR"]

with open(os.path.join(os.path.dirname(TOOLS_DIR), "LAYOUT"), encoding="utf-8") as handle:
    LAYOUT_NAME = handle.read().strip()

LAYOUT_PATH = os.environ.get("BDS_LAYOUT") or os.path.join(TOOLS_DIR, "layouts", LAYOUT_NAME, "layout.json")

with open(LAYOUT_PATH, encoding="utf-8") as handle:
    LAYOUT = json.load(handle)

BASE = LAYOUT["base"]
GETS = [BASE + offset for offset in LAYOUT["registry_getters"]]
CLASSES = {int(vtable): name for vtable, name in LAYOUT["predicates"].items()}
PROCESSORS = LAYOUT["processors"]
ALIASES = LAYOUT["aliases"]
PROCESSOR_KINDS = {offset: kind for kind, offset in PROCESSORS.items()}
NL = "\n"
MAX_STRING_READ = 200
MIN_POINTER = 0x10000
MAX_POINTER = 0x7FFFFFFFFFFF


def read(address, size):
    return bytes(gdb.selected_inferior().read_memory(address, size))


def u64(address):
    return struct.unpack("<Q", read(address, 8))[0]


def pointers_between(begin, end):
    return struct.unpack(f"<{(end - begin) // 8}Q", read(begin, end - begin))


def hex_words(raw):
    return [hex(word) for word in struct.unpack(f"<{len(raw) // 8}Q", raw)]


def libcxx_string(address):
    try:
        raw = read(address, 24)
        if raw[0] & 1:
            size = struct.unpack("<Q", raw[8:16])[0]
            pointer = struct.unpack("<Q", raw[16:24])[0]
            return read(pointer, min(size, MAX_STRING_READ)).decode("latin1")
        return raw[1 : 1 + (raw[0] >> 1)].decode("latin1")
    except Exception:
        return "?"


def string_view(address):
    try:
        data, size = struct.unpack("<QQ", read(address, 16))
        return read(data, min(size, MAX_STRING_READ)).decode("latin1")
    except Exception:
        return "?"


def tree_values(set_address):
    values = []
    try:
        stack = [u64(set_address + 8)]
        while stack:
            node = stack.pop()
            if not node:
                continue
            values.append(u64(node + 0x20))
            stack.append(u64(node))
            stack.append(u64(node + 8))
    except Exception:
        pass
    return values


def hashed_strings(begin, end):
    for stride in (48, 40, 32):
        strings = [libcxx_string(address + 8) for address in range(begin, end, stride)]
        if all(text.startswith("minecraft:") for text in strings):
            return strings
    return None


def install_registry_dump(dump):
    state = {"done": False}

    class Done(gdb.FinishBreakpoint):
        def __init__(self):
            super().__init__(gdb.newest_frame(), internal=True)

        def stop(self):
            if not state["done"]:
                state["done"] = True
                try:
                    dump(int(gdb.parse_and_eval("$rax")) & 0xFFFFFFFFFFFFFFFF)
                except Exception as error:
                    gdb.write("POOLS error " + str(error) + NL)
                gdb.execute("kill")
                gdb.execute("quit")
            return False

        def out_of_scope(self):
            pass

    class Get(gdb.Breakpoint):
        def stop(self):
            if not state["done"]:
                Done()
            return False

    gdb.execute("set pagination off")
    gdb.execute("set confirm off")
    gdb.execute("set breakpoint pending on")
    gdb.execute("starti")
    for address in GETS:
        Get("*" + hex(address))
    gdb.execute("continue")
