# Notice

This repository contains Rust code under the Apache License 2.0 and data derived from Minecraft: Bedrock Edition that is not under that license. It is not affiliated with, endorsed by or sponsored by Mojang Studios or Microsoft. Minecraft is a trademark of Mojang Studios.

## Code

`src/`, `codec/`, `tools/` and the Cargo manifests are licensed under Apache-2.0, see `LICENSE`. The tools contain no BDS data. They read a server folder or a running server that you supply.

## Content derived from Minecraft: Bedrock Edition

- **Files:** everything under `data/` and `pack/` (`pack/` is the compressed form of `data/`).
- **Copyright:** Mojang Studios / Microsoft Corporation, in whatever of it remains in these files.
- **Origin:** Bedrock Dedicated Server, version in `BDS_VERSION`. Behavior packs and structure templates it ships (`data/biomes`, `data/worldgen`, `data/features`, `data/feature_rules`, `data/structures`), and parameters, weights, identifiers and hashes read from a running server (`data/climate`, `data/jigsaw`, `data/jigsaw/trial_chambers_structure.json`, `data/blocks/flags.json`).
- **`data/blocks/block_hashes.json`:** block permutation hashes, names and states for that version, read from a running server. Only the tools use it.
- **Terms:** kept so that servers such as Chorus stay compatible with vanilla Bedrock worlds and clients, since a world made in vanilla has to keep generating the same way next to its explored chunks. Use is subject to the Minecraft End User License Agreement and usage guidelines. This repository grants no license or other rights in this content, and the Apache-2.0 license does not cover it. Anyone who uses it is responsible for having the rights to do so.

## Crates

`bedrock_vanilla` has no SPDX license field because its package mixes code with the content above. `bedrock_vanilla_codec` and `xtask` contain only code and are Apache-2.0. Every crate has `publish = false`.

## Removal

If you hold rights in something here and want it removed or changed, open an issue.
