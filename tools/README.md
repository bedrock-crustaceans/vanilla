# tools

The tools that produced `data/`. They are Apache-2.0 and contain no BDS data: you supply a Bedrock Dedicated Server folder or a running server (the version these tools were last run against is in `BDS_VERSION`).

## Which tool produces what

| Data | Tool |
|---|---|
| `data/biomes`, `data/worldgen`, `data/features`, `data/feature_rules` | `cargo xtask bds <bds dir>` (or `extract` and `features` separately). See [xtask/README.md](xtask/README.md). |
| `data/jigsaw` (including `trial_chambers_structure.json`) | `gdb/jigsaw` scripts, then `cargo xtask jigsaw`. |
| `data/climate/biome_climate.json` | `capture/biome_climate.py`, then `capture/convert_climate.py`. |
| `data/blocks/flags.json` | `capture/blocks.py`, then `capture/block_flags.py`. |
| `data/blocks/block_hashes.json` | `capture/block_states.py`. |
| `data/structures` | Converted once from the Java templates. No converter here. |
| `pack/*.br` | `cargo xtask pack`, after every change to `data/`. |

## Requirements

`cargo xtask` needs Rust, plus a BDS folder for the extractors.

The memory captures (`gdb/`, `capture/`) need Linux or WSL, a Linux BDS build, Python 3 and, for `gdb/`, gdb. `gdb/run_trace.sh` takes its BDS folder from the environment, and every other setting is optional:

| Variable | Default | Used by | Meaning |
|---|---|---|---|
| `BDS_DIR` | none, required | `gdb/run_trace.sh` | Linux BDS folder. |
| `GDB_HOME` | `gdb` from `PATH` | `gdb/run_trace.sh` | Local gdb install (`usr/bin/gdb`, libraries in `usr/lib/x86_64-linux-gnu`). |
| `BDS_LAYOUT` | `tools/layouts/<LAYOUT>/layout.json` | `gdb/jigsaw`, `capture/` | Addresses and offsets of the pinned build. |
| `BDS_VTABLES` | `tools/layouts/<LAYOUT>/blocktype_vtables.json` | `capture/blocks.py` | Block type vtable offsets. |
| `BIOME_ID_OFFSET` | `360` | `capture/biome_climate.py` | Offset of the biome id in a biome object. |
| `BDS_COMMANDS` | `tickingarea add 0 0 0 48 0 48 probe true` | `capture/biome_climate.py` | `;` separated console commands sent after startup. |
| `BDS_WAIT` | `25` | `capture/biome_climate.py` | Seconds to wait after those commands. |

The scripts locate `tools/` from their own path, so they can be run from any folder.

The layout files of each server build are committed in `tools/layouts/<name>/`, and the file `LAYOUT` in the repository root names the one the tools use. It is separate from `BDS_VERSION`, so the data version can move without a new layout when the Linux build did not change. The struct offsets they do not hold (the other pool element and predicate fields, climate entries) are constants in the scripts that read them. The Linux server is stripped, so a new version needs new addresses, see the update checklist. `tools/local` and `tools/dumps` are git-ignored and free for your own files. A layout that does not match the build is reported early: `capture/blocks.py` stops when no block object matches, and the jigsaw dump fails on an unknown pool element vtable.

## Jigsaw capture

The jigsaw pools are built in C++ at startup, so BDS ships no data file for them.

1. Run `gdb/run_trace.sh <out.log> <gdb script>`. It starts the server under gdb. BDS builds the jigsaw registry while it starts, so the script dumps it at the first call of a registry getter and stops the server.
2. Run it once with `gdb/jigsaw/dump_all.py` (prints `DUMP`, `RULES` and `PROCS` lines) and once with `gdb/jigsaw/dump_aliases.py` (prints an `ALIAS` line).

   For example:

   ```
   BDS_DIR=~/bds60 gdb/run_trace.sh dump_all.log gdb/jigsaw/dump_all.py
   BDS_DIR=~/bds60 gdb/run_trace.sh dump_aliases.log gdb/jigsaw/dump_aliases.py
   ```
3. Run `python gdb/jigsaw/split_dump.py <log> <dump dir>` on each log. It writes `pools_raw.json`, `rules_raw.json`, `procs_raw.json` and `aliases_raw.json`.
4. Run `cargo xtask jigsaw <dump dir>`.

## Climate capture

```
python capture/biomes.py <bds dir> <biome ids file>
python capture/biome_climate.py <bds dir> <capture.json> [seed]
python capture/convert_climate.py <capture.json> <biome ids file> <out.json>
```

`biomes.py` starts the server, finds the `Biome` objects by their vtable and writes one `<id> <name>` pair per line. It checks the offsets of the layout against the well known ids of ocean, plains, desert and a few more, and fails when they do not hold. `biome_climate.py` finds the `ParameterList` entry vector by the pointers to those objects, so it needs no earlier capture. `convert_climate.py` keys the output by the BDS names, which still are the old ones for some biomes (`swampland`, `mesa`, `ice_plains`).

## Block capture

```
python capture/blocks.py <bds dir> <blocks capture.json>
python capture/block_flags.py <blocks capture.json> <out.json>
python capture/block_states.py <bds dir> <block_hashes.json>
```

`blocks.py` scans process memory for block type objects and needs no gdb. `block_flags.py` reads the support, solid, blocking and thin flags from that capture. `block_states.py` finds every `Block` object by its vtable and reads its serialization compound (name and states) and its network hash, which is the table `cargo xtask jigsaw` needs. The hash is the one stored in the serialization id. The network id the server sends differs for one block only, `minecraft:unknown`, which uses `-2` there while its stored hash is the ordinary FNV-1a of its compound.

## Layout file

`tools/layouts/<name>/layout.json` holds the addresses and struct layouts of one build, and a new folder must be made whenever the Linux build changes, see "Resolving a layout" (the captures validate against the previous version's output, so compare before trusting a new layout). Keys:

| Key | Used by | Meaning |
|---|---|---|
| `base` | `gdb/jigsaw` | Image base of the server in the gdb session. |
| `registry_getters` | `gdb/jigsaw` | Offsets of the jigsaw registry getters to hook. |
| `predicates` | `gdb/jigsaw` | Predicate vtable offset to kind name. |
| `processors` | `gdb/jigsaw` | Vtable offsets of the `rule`, `protected` and `capped` processors. |
| `elements` | `gdb/jigsaw` | Vtable offsets of the `single`, `feature` and `empty` pool elements. |
| `rules` | `gdb/jigsaw`, `xtask jigsaw` | Processor rule layout: `words` (size of a rule in 8 byte words), `random_block_match_input` (input variant index), `input_word` (word holding that index) and `block_word` (word holding the target block). |
| `protected_tag` | `gdb/jigsaw` | `offset` and `kind` (`string` for a libc++ string, `view` for a pointer and a length) of the tag name in a `protected` processor. |
| `pool_element` | `gdb/jigsaw` | `processors_offset`, the offset of the processors pointer in a pool element. |
| `block_states` | `capture/block_states.py` | `vtable` of `Block`, the `tags` vtables (`byte`, `int`, `string`, `compound`), and the offsets of the serialization compound and the network hash. |
| `biomes` | `capture/biomes.py`, `capture/biome_climate.py` | `vtable` of `Biome`, and the offsets of its `name_offset` and `id_offset`. |
| `aliases` | `gdb/jigsaw` | Vtable offsets of the `direct`, `random` and `group` pool aliases. |
| `blocks` | `capture/` | Block type object layout (`properties_offset`, `flags_offset`, `thickness_offset`, the flag bits, and optionally `object_size`, `name_offset`, `tag_offset`, `tag_element`). |

`dump_all.py` writes the kind names (`rule`, `feature`, `empty` and so on) into the dump, so `cargo xtask jigsaw` contains no build specific numbers.

## Resolving a layout

The Linux server up to 1.26.66.1 is stripped, but its RTTI is not, so `resolve/resolve_layout.py` finds every address of a layout from class names. It reads the ELF file only, no server needs to run, and uses the standard library only:

```
python resolve/resolve_layout.py <bedrock_server> layouts/<old version> layouts/<new version>
```

- `resolve/classes.json` names the classes (Itanium mangled names, as in the typeinfo name strings) behind each role: pool elements, processors, predicates, pool aliases, the root of the block type classes, and `Level` with the vtable slots of its two jigsaw registry getters. It is the same for every version.
- A vtable is found by locating the typeinfo name string, the `type_info` that points at it, and the primary vtable whose typeinfo slot points at that object. The block type vtables are those of the root class and every class derived from it, found by walking the typeinfo base class entries.
- The registry getters are read from the `Level` vtable, so they follow the build.
- The output keeps the unresolved keys of the old layout (`base`, `rules` and the `blocks` struct offsets). Nothing here resolves a struct offset.
- If a class was renamed, the script stops with `expected one primary vtable, found 0` or `expected one typeinfo` naming it. Find the new name with `strings -n 6 bedrock_server | grep <part of the name>` and edit `classes.json`.

The tool reproduces `layouts/1.26.60.6` exactly from the 1.26.60.6 server. `layouts/1.26.66.1` was made from `layouts/1.26.60.6` and the 1.26.66.1 server, and every capture then reproduced the committed data.

### Servers without RTTI

The 1.26.70.3 server has no class names for Mojang classes: the typeinfo pointer of every vtable is null and the name strings are gone, so `resolve_layout.py` finds nothing. `resolve/match_layout.py` then carries the layout of a known build over by matching code:

```
python resolve/match_layout.py <old bedrock_server> layouts/<old name> <new bedrock_server> layouts/<new name> [<item>=<address> ...]
```

- Vtables are the runs of relocated pointers into code. Each virtual function is fingerprinted by its first bytes with call targets, `rip` displacements and `disp32` operands masked, so struct offsets that move by a few bytes do not matter.
- The vtable sequences of both builds are aligned in link order, which gives anchor pairs. Every vtable of the old layout is matched against the new vtables between its anchors and against those that share rare functions. A match needs a score of 0.4 and a margin of 0.1 over the runner up. Vtables with fewer than 3 slots (`Block` and `Biome` have destructors only) are never matched by code. The tool stops and lists every weak item, to be given as `<item>=<address>` once confirmed, for example `biomes.vtable=264857152`. Confirm it on a running server: `capture/biomes.py` checks the well known biome ids, and `capture/block_states.py` must reproduce the hashes of the previous build for every unchanged block.
- The block type vtables are the largest family of vtables with 100 slots or more that share at least 30% of their slots. The tool first checks that this reproduces the old list.
- The registry getters are mapped through the slots of the vtable that holds them.
- Struct offsets are not matched. Fit them against the previous data: the block object offsets (`properties_offset`, `thickness_offset`, the offsets in `block_states`) by trying every offset against `data/blocks/flags.json` and `data/blocks/block_hashes.json`, and the pool element and rule offsets (`pool_element`, `rules`) from a gdb dump of the same pools on the old and the new build.

Matching the 1.26.66.1 server against `layouts/1.26.60.6` reproduces `layouts/1.26.66.1` without a pin.

## Updating to a new BDS version

1. Put the new version in `BDS_VERSION`. Download the Windows and Linux server builds. The extractors read either, the memory captures need Linux.
2. Run `cargo xtask bds <bds dir>` and check `git diff --stat data/`. Added, removed and changed documents are the content changes of the version. Features and rules in experiment-gated packs show up here too.
3. Run `resolve/resolve_layout.py` on the new Linux server to make a new `tools/layouts/<name>` from the old one (see above, or `resolve/match_layout.py` when the build has no RTTI), put its name in `LAYOUT`, and fix `classes.json` if it reports a renamed class. The struct offsets in the scripts rarely change, so check the captures against the previous version's output.
4. Redo the jigsaw capture (see above) and run `cargo xtask jigsaw`. Diff `data/jigsaw` against the old version.
5. Redo the biome id and climate captures (see above). They fail if the `Biome` offsets of the layout no longer hold.
6. Redo the block capture and flags. Redo the block states capture for `data/blocks/block_hashes.json`.
7. `data/structures` has no converter. Compare the structure files of the new version with the old ones and convert what changed by hand.
8. Run `cargo xtask pack`, `cargo test --workspace` and commit `data/` and `pack/`.

The code of a version is not in any file: hardcoded generation rules (carvers, aquifers, surface rules, feature code) only change in the binary. A data diff can miss a change that a live capture or a code diff shows.
