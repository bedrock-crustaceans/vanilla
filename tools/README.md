# tools

Everything that produced `data/`. The tools are Apache-2.0 and contain no BDS data: you supply a Bedrock Dedicated Server folder or a running server.

Requirements: Rust for `cargo xtask`. The captures (`gdb/`, `capture/`) need Linux or WSL, a Linux BDS build and Python 3, and `gdb/` also needs gdb. `resolve/` needs only Python 3 and the server binary. Scripts find `tools/` from their own path, so they run from any folder. `tools/local` and `tools/dumps` are git-ignored.

## Updating to a new BDS version

Run the Python and shell commands from `tools/`. Download the Windows and Linux server builds: the extractors read either, the captures need Linux.

1. Put the new version in `BDS_VERSION`.
2. `cargo xtask bds <bds dir>`, then check `git diff --stat data/`. Added, removed and changed documents are the content changes of the version, including features in experiment-gated packs.
3. Make a layout for the new Linux build (see "Layouts"), put its name in `LAYOUT`, and fix `resolve/classes.json` if a class was renamed. Skip this when the Linux build did not change.
4. Blocks, first because `cargo xtask jigsaw` reads `data/blocks/block_hashes.json`:
   ```
   python capture/blocks.py <bds dir> <blocks capture.json>
   python capture/block_flags.py <blocks capture.json> ../data/blocks/flags.json
   python capture/block_states.py <bds dir> ../data/blocks/block_hashes.json
   ```
5. Jigsaw pools. `BDS_DIR=<linux bds dir>` for the first two commands:
   ```
   gdb/run_trace.sh dump_all.log gdb/jigsaw/dump_all.py
   gdb/run_trace.sh dump_aliases.log gdb/jigsaw/dump_aliases.py
   python gdb/jigsaw/split_dump.py dump_all.log <dump dir>
   python gdb/jigsaw/split_dump.py dump_aliases.log <dump dir>
   cargo xtask jigsaw <dump dir>
   ```
   `run_trace.sh` starts the server under gdb, the script dumps the registry at the first call of a registry getter, and the server is killed. The dumps print `DUMP`, `RULES`, `PROCS` and `ALIAS` lines, which `split_dump.py` writes to `pools_raw.json`, `rules_raw.json`, `procs_raw.json` and `aliases_raw.json`. Diff `data/jigsaw` against the old version.
6. Biome ids and climate. `biomes.py` fails if the `biomes` offsets of the layout no longer hold:
   ```
   python capture/biomes.py <bds dir> ../data/ids/biomes.json
   python capture/biome_climate.py <bds dir> <capture.json> [seed]
   python capture/convert_climate.py <capture.json> ../data/ids/biomes.json ../data/climate/biome_climate.json
   ```
7. `data/structures` has no converter. Compare the structure files of the new version with the old ones and convert what changed by hand.
8. `cargo xtask pack`, `cargo test --workspace`, commit `data/` and `pack/`.

Hardcoded generation (carvers, aquifers, surface rules, feature code) only changes in the binary and is in no data file. A data diff can miss such a change.

Notes on the captures:

- `biomes.py` finds the `Biome` objects by vtable and checks the layout against the well known ids of ocean, plains, desert and a few more. `biome_climate.py` finds the `ParameterList` entry vector through the pointers to those objects. `convert_climate.py` keys the output by BDS names, which are still the old ones for some biomes (`swampland`, `mesa`, `ice_plains`).
- `blocks.py` scans process memory for block type objects and needs no gdb. It stops when no object matches the layout.
- `block_states.py` finds every `Block` object by vtable and reads its serialization compound and network hash. The hash is the one stored in the serialization id. The id the server sends differs for `minecraft:unknown` only (`-2`, while its stored hash is the ordinary FNV-1a of its compound).

## Environment

Only `BDS_DIR` is required.

| Variable | Default | Used by |
|---|---|---|
| `BDS_DIR` | none | `gdb/run_trace.sh`: Linux BDS folder |
| `GDB_HOME` | `gdb` from `PATH` | `gdb/run_trace.sh`: local gdb install (`usr/bin/gdb`, libraries in `usr/lib/x86_64-linux-gnu`) |
| `BDS_LAYOUT` | `layouts/<LAYOUT>/layout.json` | `gdb/jigsaw`, `capture/` |
| `BDS_VTABLES` | `layouts/<LAYOUT>/blocktype_vtables.json` | `capture/blocks.py` |
| `BDS_COMMANDS` | `tickingarea add 0 0 0 48 0 48 probe true` | `capture/biome_climate.py`: `;` separated console commands sent after startup |
| `BDS_WAIT` | `25` | `capture/biome_climate.py`: seconds to wait after those commands |

## Layouts

`layouts/<name>/layout.json` holds the addresses and struct layouts of one Linux server build, which is stripped, so every new build needs a new layout. `LAYOUT` names the one in use. It is separate from `BDS_VERSION`, so the data version can move without a new layout when the Linux build did not change. Offsets the layout does not hold (other pool element and predicate fields, climate entries) are constants in the scripts that read them.

Keys:

- `base`: image base in the gdb session.
- `registry_getters`: offsets of the jigsaw registry getters to hook.
- `predicates`, `processors`, `elements`, `aliases`: vtable offsets to kind names (`rule`, `protected`, `capped`; `single`, `feature`, `empty`; `direct`, `random`, `group`). `dump_all.py` writes the kind names into the dump, so `cargo xtask jigsaw` has no build specific numbers.
- `rules`: processor rule layout: `words` (size in 8 byte words), `random_block_match_input` (input variant index), `input_word` (word holding that index), `block_word` (word holding the target block). Also read by `xtask jigsaw`.
- `protected_tag`: `offset` and `kind` (`string` for a libc++ string, `view` for a pointer and a length) of the tag name in a `protected` processor.
- `pool_element`: `processors_offset`.
- `block_states`: `vtable` of `Block`, the `tags` vtables (`byte`, `int`, `string`, `compound`), and the offsets of the serialization compound and the network hash.
- `biomes`: `vtable` of `Biome`, `name_offset`, `id_offset`.
- `blocks`: block type object layout (`properties_offset`, `flags_offset`, `thickness_offset`, the flag bits, optionally `object_size`, `name_offset`, `tag_offset`, `tag_element`).

### With RTTI

The Linux server up to 1.26.66.1 is stripped but keeps its RTTI, so `resolve/resolve_layout.py` finds every address from class names. It reads the ELF file only:

```
python resolve/resolve_layout.py <bedrock_server> layouts/<old> layouts/<new>
```

`resolve/classes.json` lists the Itanium mangled class names behind each role, plus `Level` with the vtable slots of its two registry getters. A vtable is found through the typeinfo name string, the `type_info` that points at it, and the primary vtable whose typeinfo slot points at that object. Block type vtables are those of the root class and every class derived from it. Unresolved keys (`base`, `rules`, the `blocks` struct offsets) are copied from the old layout. If a class was renamed the script stops with `expected one primary vtable, found 0` or `expected one typeinfo`; find the new name with `strings -n 6 bedrock_server | grep <part>` and edit `classes.json`.

It reproduces `layouts/1.26.60.6` from that server, and `layouts/1.26.66.1` came from it and the 1.26.66.1 server.

### Without RTTI

The 1.26.70.3 server has null typeinfo pointers and no class name strings, so `resolve_layout.py` finds nothing. `resolve/match_layout.py` carries a known layout over by matching code:

```
python resolve/match_layout.py <old bedrock_server> layouts/<old> <new bedrock_server> layouts/<new> [<item>=<address> ...]
```

- Vtables are runs of relocated pointers into code. Each virtual function is fingerprinted by its first bytes with call targets, `rip` displacements and `disp32` operands masked, so offsets that shift by a few bytes do not matter.
- The vtable sequences of both builds are aligned in link order to get anchor pairs. Each old vtable is matched against the new ones between its anchors and against those sharing rare functions. A match needs a score of 0.4 and a margin of 0.1 over the runner up. Vtables with fewer than 3 slots (`Block` and `Biome` have destructors only) are never matched. The tool stops and lists weak items; give each as `<item>=<address>` once confirmed, for example `biomes.vtable=264857152`. Confirm on a running server: `biomes.py` checks the known ids, and `block_states.py` must reproduce the old hashes for every unchanged block.
- Block type vtables are the largest family of vtables with 100 slots or more that share at least 30% of their slots. The tool first checks that this reproduces the old list.
- Registry getters are mapped through the slots of the vtable that holds them.
- Struct offsets are not matched. Fit them against the previous data: the block object offsets (`properties_offset`, `thickness_offset`, `block_states`) by trying offsets against `data/blocks/flags.json` and `block_hashes.json`, and `pool_element` and `rules` from a gdb dump of the same pools on both builds.

Matching the 1.26.66.1 server against `layouts/1.26.60.6` reproduces `layouts/1.26.66.1` without a pin.
