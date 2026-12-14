# vanilla

Vanilla Bedrock worldgen data taken from Bedrock Dedicated Server (version in [BDS_VERSION](BDS_VERSION)), published as the `bedrock_vanilla` crate for Chorus.

The code is Apache-2.0. The data comes from Mojang's server and is not covered by that license, see [NOTICE.md](NOTICE.md).

## Using the crate

```toml
[dependencies]
bedrock_vanilla = { git = "https://github.com/bedrock-crustaceans/vanilla" }
```

```rust
let village = bedrock_vanilla::text(bedrock_vanilla::jigsaw(), "jigsaw/village.json");
let house = bedrock_vanilla::structures().get("village/plains/houses/plains_small_house_1.bin");
```

The crate embeds the brotli packs in `pack/`, not the loose files, and decodes them on first use. Folder tables hold sorted `(path, bytes)` rows with paths relative to `data/`. Structure templates are decoded into `Listed` values, with block NBT as [`nbtx`](https://github.com/bedrock-crustaceans/nbtx) compounds. To work on the data from another project, `[patch]` the git URL to a local checkout.

## Layout

| Path | Source |
|---|---|
| `data/biomes`, `data/worldgen` | `cargo xtask extract` from the behavior packs of a BDS folder. `worldgen` holds `template_pools`, `processors`, `structures` and `structure_sets`. |
| `data/features`, `data/feature_rules` | `cargo xtask features`, same source. |
| `data/jigsaw` | Pools and rule sets that BDS builds in C++ at startup, dumped from a running server (`tools/gdb/jigsaw`) and converted by `cargo xtask jigsaw`. `trial_chambers_structure.json` is a `minecraft:jigsaw` document with the pool aliases patched in. |
| `data/ids/biomes.json` | Read from server memory by `tools/capture/biomes.py`. Pack biome name to the numeric biome id the server stores in chunks. |
| `data/climate/biome_climate.json` | Read from server memory by `tools/capture`. Biome name to a list of points, each six `[min, max]` ranges: temperature, humidity, continentalness, erosion, depth, weirdness. |
| `data/blocks` | `flags.json` and `block_hashes.json`, captured from server memory. Used by the tools only, not embedded. |
| `data/structures` | Structure templates, see below. |
| `pack/` | Compressed form of `data/`, written by `cargo xtask pack`. |
| `codec/` | The pack formats (`bedrock_vanilla_codec`). |
| `tools/` | Everything that produces the data. |

Later behavior packs override earlier ones, so `data/biomes` and `data/worldgen` hold the effective documents. Biome surface rules are components of the biome documents.

## Updating to a new BDS version

See [tools/README.md](tools/README.md). After any change under `data/`, run `cargo xtask pack` and commit `pack/`. The tests and CI fail while a pack is stale.

## Pack formats

- `pack/tables.br`: a name and length index followed by the file bytes, one brotli stream.
- `pack/templates.br`: a global dictionary of block names, property keys and values, a global palette entry list, and per-template columns for palette ids, block positions (zigzag varint deltas of the linear index), block states, and the little-endian NBT of blocks that carry any (jigsaws, markers, chests). Block order is kept because it affects generation. Files that do not have the expected shape, and every `.mcstructure`, are stored raw.

The packer refuses to write unless every file decodes back to its exact original bytes.

## Structures

- `.mcstructure` (15 files: the bastion mob structures and the sulfur springs) are unchanged BDS files.
- `.bin` (1285 files) are Java structure files that BDS loads into a legacy template and walks in file order. Jigsaw expansion shuffles the jigsaw list with a seeded generator, and decayed structures (ruins, shipwrecks, ruined portals, outposts) roll once per block, both in list order, so no position order reproduces BDS. They keep the Java layout as uncompressed little-endian NBT: `size`, `palette` (`Name`, `Properties`), `blocks` (`pos`, `state`, optional `nbt`) and an empty `entities`, with Bedrock block names and states.

The `.bin` files were converted once from the Java originals and are not regenerated. There is no converter here. Conventions:

- Waterlogged blocks have a `waterlogged` property.
- `jigsaw` blocks carry `nbt` with `name`, `target`, `pool`, `joint`, `final_state` (`minecraft:name[states]`) and the two priorities.
- `structure_block` blocks carry `metadata`. A `structure_block_type` of `data` is a data marker.
- A chest with `nbt` and no `LootTableSeed` is filled with loot.
- Ceiling vines are four-sided vines (`vine_direction_bits=15`), which is what BDS places for Java `up=true` vines.
- Rotation is not stored.

Two files were edited by hand: the ceiling vines above, and `bastion/jigsaw_test`, whose junk jigsaw orientations became `north_up`.

## License

Code (`src/`, `codec/`, `tools/`) is Apache-2.0, see [LICENSE](LICENSE). Everything under `data/` and `pack/` is derived from Mojang's Bedrock Dedicated Server and is not covered by it, see [NOTICE.md](NOTICE.md). This project is not affiliated with Mojang or Microsoft.
