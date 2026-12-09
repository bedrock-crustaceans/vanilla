# xtask

Run as `cargo xtask <command>` (an alias for `cargo run --release --package xtask --`). `[data dir]` is the repository root; it defaults to `BEDROCK_DATA_DIR`, then to this repository.

```
cargo xtask pack [data dir]
cargo xtask bds <bds dir> [data dir]
cargo xtask extract <bds dir> [data dir]
cargo xtask features <bds dir> [data dir]
cargo xtask jigsaw <dump dir> [data dir]
```

- `pack`: writes `pack/tables.br` and `pack/templates.br` from `data/`.
- `extract`: rewrites `data/biomes` and `data/worldgen` from the behavior packs, a later pack replacing an earlier one. Comments, trailing commas and byte order marks are removed and the JSON is pretty printed with the key order of the source. Whole numbers are written without a decimal point (`0.0` becomes `0`). `data/structures` is never touched.
- `features`: rewrites `data/features` and `data/feature_rules`, one file per document, named after the last part of the identifier. Files in `definitions/` come first, then the packs oldest to newest, and the last document of an identifier wins. Three feature rules have Mojang's doubled namespace (`minecraft:minecraft:overworld_surface_sand_feature` and two more), which is kept.
- `bds`: `extract` then `features`.
- `jigsaw`: converts `pools_raw.json`, `rules_raw.json`, `procs_raw.json` and `aliases_raw.json` into `data/jigsaw/<family>.json` and patches the aliases into `data/jigsaw/trial_chambers_structure.json`, which must exist. Rule result blocks are resolved through `data/blocks/block_hashes.json`.
