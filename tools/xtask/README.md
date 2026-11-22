# xtask

Regenerates and packs the data, run as `cargo xtask <command>` (an alias for `cargo run --release --package xtask --`).

```
cargo xtask pack [data dir]
cargo xtask bds <bds dir> [data dir]
cargo xtask extract <bds dir> [data dir]
cargo xtask features <bds dir> [data dir]
cargo xtask jigsaw <dump dir> [data dir]
```

`[data dir]` is the repository root (the folder that holds `data/`). When omitted, `BEDROCK_DATA_DIR` is used, then the repository this crate is in.

| Command | What it does |
|---|---|
| `pack` | Packs `data/` into `pack/tables.br` and `pack/templates.br`. Refuses to write unless every file decodes back to its exact original bytes. |
| `extract` | Writes `data/biomes/*.biome.json` and `data/worldgen/{template_pools,structures,structure_sets,processors}`, a later pack replacing an earlier one, with comments and trailing commas removed and pretty printed. Deletes the old `biomes` and `worldgen` folders first and never touches `data/structures`. |
| `features` | Writes one file per document into `data/features` and `data/feature_rules`, with comments and trailing commas removed, pretty printed, named after the last part of the identifier. |
| `bds` | Runs `extract` and `features`. |
| `jigsaw` | Converts the dumps of a running BDS (`pools_raw.json`, `rules_raw.json`, `procs_raw.json`, `aliases_raw.json`) into `data/jigsaw/<family>.json`, and patches the pool aliases into `data/jigsaw/trial_chambers_structure.json`, which must exist. |

`jigsaw` resolves rule result blocks through `data/blocks/block_hashes.json`, a table from block permutation hash to identifier and states. Capture it from a running server with `capture/block_states.py` when the BDS version changes.

`data/climate/biome_climate.json` is a memory capture and is not produced here. See [../README.md](../README.md) for how the capture scripts work.
