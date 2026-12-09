import json
import os
import sys

from matching import Image, Matcher, block_family
from resolve_layout import ADDRESS_SECTIONS, BLOCK_VTABLES_FILE, LAYOUT_FILE, load, write
from rtti import Elf

MIN_SCORE = 0.4
MIN_MARGIN = 0.1
MIN_SLOTS = 3


def vtable_items(layout):
    items = {f"{section}.{role}": (section, role) for section in ADDRESS_SECTIONS for role in layout[section]}
    items.update({f"block_states.tags.{role}": ("block_states", "tags", role) for role in layout["block_states"]["tags"]})
    items["block_states.vtable"] = ("block_states", "vtable")
    items["biomes.vtable"] = ("biomes", "vtable")
    return items


def read(layout, path):
    for key in path:
        layout = layout[key]
    return layout


def assign(layout, path, value):
    read(layout, path[:-1])[path[-1]] = value


def settle(name, slots, ranked, pins):
    if name in pins:
        return pins[name], 1.0, 1.0
    if slots < MIN_SLOTS:
        raise LookupError(f"{name}: {slots} slots are too few to match by code, pass {name}=<address> once it is confirmed")
    score, vtable = ranked[0]
    margin = score - (ranked[1][0] if len(ranked) > 1 else 0.0)
    if score < MIN_SCORE or margin < MIN_MARGIN:
        raise LookupError(f"{name}: the best match {vtable} scores {score:.2f} with a margin of {margin:.2f}, pass {name}=<address> once it is confirmed")
    return vtable, score, margin


def registry_getters(matcher, getters):
    old = matcher.old
    holders = sorted(vtable for vtable in old.containing(getters[0]) if all(getter in old.vtables[vtable] for getter in getters))
    found = set()
    for holder in holders:
        score, vtable = matcher.rank(holder)[0]
        mapping = matcher.slots(holder, vtable)
        slots = [old.vtables[holder].index(getter) for getter in getters]
        if score >= MIN_SCORE and all(slot in mapping for slot in slots):
            found.add(tuple(matcher.new.vtables[vtable][mapping[slot]] for slot in slots))
    if len(found) != 1:
        raise LookupError(f"registry_getters: {len(found)} distinct results from {len(holders)} vtables holding both getters")
    return list(found.pop())


def resolve(old, new, layout, old_block_vtables, pins):
    matcher = Matcher(old, new)
    resolved = json.loads(json.dumps(layout))
    problems = []

    def place(name, vtable):
        try:
            found, score, margin = settle(name, len(old.vtables[vtable]), matcher.rank(vtable), pins)
        except LookupError as error:
            problems.append(str(error))
            return None
        print(f"{name}: {vtable} -> {found} (score {score:.2f}, margin {margin:.2f})")
        return found

    for name, path in vtable_items(layout).items():
        found = place(name, read(layout, path))
        if found is not None:
            assign(resolved, path, found)
    resolved["predicates"] = {}
    for vtable, role in layout["predicates"].items():
        found = place(f"predicates.{role}", int(vtable))
        if found is not None:
            resolved["predicates"][str(found)] = role
    try:
        resolved["registry_getters"] = registry_getters(matcher, layout["registry_getters"])
    except LookupError as error:
        problems.append(str(error))
    if block_family(old) != sorted(old_block_vtables):
        problems.append("block types: the family of the old image is not the old block type list")
    if problems:
        raise LookupError("\n".join(problems))
    return resolved, block_family(new)


def main():
    arguments = [argument for argument in sys.argv[1:] if "=" not in argument]
    pins = {name: int(value, 0) for name, value in (argument.split("=", 1) for argument in sys.argv[1:] if "=" in argument)}
    if len(arguments) != 4:
        sys.exit("usage: match_layout.py <old bedrock_server> <old layout dir> <new bedrock_server> <new layout dir> [<item>=<address> ...]")
    old_binary, old_dir, new_binary, new_dir = arguments
    old, new = Image(Elf(old_binary)), Image(Elf(new_binary))
    try:
        layout, vtables = resolve(old, new, load(os.path.join(old_dir, LAYOUT_FILE)), load(os.path.join(old_dir, BLOCK_VTABLES_FILE)), pins)
    except LookupError as error:
        sys.exit(str(error))
    write(new_dir, layout, vtables)
    print(f"matched {len(layout['predicates'])} predicates, {len(vtables)} block type vtables, getters {layout['registry_getters']}")


if __name__ == "__main__":
    main()
