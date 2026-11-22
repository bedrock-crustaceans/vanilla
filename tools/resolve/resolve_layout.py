import json
import os
import sys

from rtti import Elf, WORD, containing_vtable, descendants, primary_vtable, primary_vtables, typeinfos

HERE = os.path.dirname(os.path.abspath(__file__))
ADDRESS_SECTIONS = ("processors", "aliases", "elements")
LAYOUT_FILE = "layout.json"
BLOCK_VTABLES_FILE = "blocktype_vtables.json"
OBSOLETE_BLOCK_KEYS = ("vtable_range",)


def load(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def registry_getters(elf, classes):
    vtable = primary_vtable(elf, classes["level"])
    return [elf.pointer(vtable + slot * WORD) for slot in classes["registry_getter_slots"]]


def block_vtables(elf, classes):
    root = classes["block_root"]
    found = set(primary_vtables(elf, typeinfos(elf, root)[0]))
    for typeinfo in descendants(elf, root):
        found.update(primary_vtables(elf, typeinfo))
    return sorted(found)


def resolve(elf, classes, previous):
    layout = json.loads(json.dumps(previous))
    for section in ADDRESS_SECTIONS:
        layout[section] = {role: primary_vtable(elf, name) for role, name in classes[section].items()}
    layout["predicates"] = {str(primary_vtable(elf, name)): role for role, name in classes["predicates"].items()}
    layout["registry_getters"] = registry_getters(elf, classes)
    layout["biomes"]["vtable"] = primary_vtable(elf, classes["biome"])
    layout["block_states"]["vtable"] = primary_vtable(elf, classes["block_states"]["block"])
    layout["block_states"]["tags"] = {role: primary_vtable(elf, name) for role, name in classes["block_states"]["tags"].items()}
    for key in OBSOLETE_BLOCK_KEYS:
        layout["blocks"].pop(key, None)
    return layout, block_vtables(elf, classes)


def write(directory, layout, vtables):
    os.makedirs(directory, exist_ok=True)
    with open(os.path.join(directory, LAYOUT_FILE), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(layout, handle, indent=2)
        handle.write("\n")
    with open(os.path.join(directory, BLOCK_VTABLES_FILE), "w", encoding="utf-8", newline="\n") as handle:
        json.dump(vtables, handle, separators=(",", ":"))
        handle.write("\n")


def main():
    if len(sys.argv) != 4:
        sys.exit("usage: resolve_layout.py <bedrock_server> <previous layout dir> <new layout dir>")
    binary, previous_dir, output_dir = sys.argv[1:]
    elf = Elf(binary)
    layout, vtables = resolve(elf, load(os.path.join(HERE, "classes.json")), load(os.path.join(previous_dir, LAYOUT_FILE)))
    write(output_dir, layout, vtables)
    print(f"resolved {len(layout['predicates'])} predicates, {len(vtables)} block type vtables, getters {layout['registry_getters']}")


if __name__ == "__main__":
    main()
