# vanilla

Vanilla Bedrock worldgen data from Bedrock Dedicated Server (the version is in [BDS_VERSION](BDS_VERSION)), used by Chorus as the `bedrock_vanilla` crate.

The code is Apache-2.0. The data comes from Mojang's server and is not covered by that license, see [NOTICE.md](NOTICE.md).

## Layout

| Path | Contents |
|---|---|
| `data/biomes/` | Biome documents (`<name>.biome.json`). |
| `data/worldgen/` | `template_pools`, `processors`, `structures` and `structure_sets` documents. |
| `data/features/`, `data/feature_rules/` | One file per feature or feature rule document. |
| `data/structures/<family>/` | Structure templates (1300 files). |
| `data/jigsaw/` | `<family>.json` pools and rule sets for the village, bastion, ancient city and trial chambers, plus `trial_chambers_structure.json`. |
| `data/climate/biome_climate.json` | Biome climate parameter points. |
| `data/blocks/` | `block_hashes.json` and `flags.json`, used by the tools only. |
| `pack/` | Compressed form of `data/`, embedded by the crate. |
| `codec/` | The pack formats (`bedrock_vanilla_codec`). |
| `tools/` | Everything that produced the data, and how to update it for a new BDS version. See [tools/README.md](tools/README.md). |

Later behavior packs override earlier ones, so `data/biomes` and `data/worldgen` hold the effective documents.

## Using the crate

```toml
[dependencies]
bedrock_vanilla = { git = "https://github.com/bedrock-crustaceans/vanilla" }
```

To work on the data next to a project that uses it, add a `[patch."https://github.com/bedrock-crustaceans/vanilla"]` section that points `bedrock_vanilla` at a local checkout.

The crate embeds two brotli packs instead of the loose files, so a binary carries a few hundred KB instead of tens of MB. The packs are decoded on first use.

- `biomes()`, `climate()`, `features()`, `feature_rules()`, `jigsaw()` and `worldgen()` return a sorted table of `(path, bytes)`, with paths relative to `data/`. `table(folder)` does the same for any folder. `get(table, key)` and `text(table, key)` look a key up by binary search.
- `structures()` returns the `TemplatePack`. `names()` lists the templates and `get(name)` returns either a decoded `Listed` template (size, palette, blocks, where a block's `nbt` is an [`nbtx`](https://github.com/bedrock-crustaceans/nbtx) `Compound`) or the raw bytes of a file stored as shipped. `Entry::to_bytes` returns the original file.

## Updating the packs

After changing anything under `data/`, run:

```
cargo xtask pack
```

and commit the new `pack/` files. The tests fail while a pack is out of date, and CI checks it too. The packer refuses to write a pack unless every file decodes back to its exact original bytes.

## Pack formats

- **Tables** (`pack/tables.br`): a name and length index followed by the file bytes, compressed as one stream.
- **Templates** (`pack/templates.br`): a global dictionary of block names, property keys and values, a global list of palette entries, and per-template columns for palette ids, block positions (zigzag varint deltas of the linear index), block states, and the little-endian NBT of blocks that carry any (jigsaws, markers, chests). Block order is kept because it affects generation. Files that do not have the expected shape, and every `.mcstructure`, are stored as raw bytes.

## Structures

BDS has two kinds of structure files, and so does this repository.

- **Native structures** (`.mcstructure`, 15 files: the bastion mob structures and the sulfur springs) are unchanged BDS files. They are read as a position grid.
- **Legacy structures** (`.bin`, 1285 files) are Java structure files that BDS loads into a legacy template and walks in file order. Jigsaw expansion shuffles the jigsaw list with a seeded generator, and decayed structures (ruins, shipwrecks, ruined portals, outposts) roll once per block, both in list order, so no position order reproduces BDS. These files therefore keep the Java layout, written as uncompressed little-endian NBT: `size`, `palette` (`Name`, `Properties`), `blocks` (`pos`, `state`, optional `nbt`) and an empty `entities`, with Bedrock block names and states in the palette.

The legacy files were converted once from the Java originals and are not regenerated. `data/structures` is the source and there is no converter here.

Conventions in the legacy files:

- A waterlogged block has a `waterlogged` property.
- `jigsaw` blocks carry `nbt` with `name`, `target`, `pool`, `joint`, `final_state` (`minecraft:name[states]`) and the two priorities.
- `structure_block` blocks carry `metadata`. A `structure_block_type` of `data` marks a data marker.
- A chest with `nbt` and no `LootTableSeed` is filled with loot.
- Ceiling vines are four-sided vines (`vine_direction_bits=15`), which is what BDS places for Java `up=true` vines.
- Rotation is not stored. Chorus rotates block states generically.

Two edits were made on purpose: the ceiling vines above, and `bastion/jigsaw_test`, whose junk jigsaw orientations were replaced by `north_up`.

## Features, rules and climate

- `data/features` and `data/feature_rules` come from the `.brarchive` and loose files of `behavior_packs/vanilla_<version>` and `definitions/`, newest pack first, the first document of an identifier winning. Comments and trailing commas are removed and the JSON is pretty printed, keeping the key order of the source. Numbers that are whole are written without a decimal point (`0.0` becomes `0`), otherwise the content is as shipped. File names are the last part of the identifier, which is read from `description.identifier`. Three feature rules have Mojang's own doubled namespace (`minecraft:minecraft:overworld_surface_sand_feature` and two more), which is kept.
- `data/climate/biome_climate.json` was read from the memory of a running Linux BDS (the `ParameterList` constructor, 7594 parameter points in game order). It maps a biome name to a list of points, each with six `[min, max]` ranges in the order temperature, humidity, continentalness, erosion, depth, weirdness. It is a measurement, not a file BDS ships.
- Biome surface rules are components of the `data/biomes` documents.

## Jigsaw

The village, bastion, ancient city and trial chamber pools only exist in BDS as C++ registry code. They were read from a running server with the gdb scripts in `tools/gdb/jigsaw` and converted by `cargo xtask jigsaw`. Each `data/jigsaw/<family>.json` has `rule_sets` (named lists of block rules) and `pools` (`template`, `feature` and `empty` elements with weights). The JSON is the source of truth from there on.

`data/jigsaw/trial_chambers_structure.json` is not in the BDS archives. It is a `minecraft:jigsaw` document whose `pool_aliases` were converted from a BDS dump.

## License

Code (`src/`, `codec/`, `tools/`) is Apache-2.0, see [LICENSE](LICENSE).

Everything under `data/` and `pack/` is derived from Mojang's Bedrock Dedicated Server and is not covered by that license. This project is not affiliated with Mojang or Microsoft. See [NOTICE.md](NOTICE.md).
