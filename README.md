# Voxelcraft

A complete little Minecraft-like voxel sandbox written in Rust with
[Bevy](https://bevyengine.org) 0.20. The world is procedurally generated from a
single seed, streams in while you walk, and remembers every block you change.

![Rust](https://img.shields.io/badge/Rust-2024-orange)
![Bevy](https://img.shields.io/badge/Bevy-0.20-blue)

## Features

- **Infinite terrain** — deterministic value-noise hills, mountains, beaches,
  deserts and snowy peaks, plus caves, ore veins and trees. Chunk columns are
  16×16×128 and stream in and out as you travel; generation and meshing are
  budgeted per frame so the game stays responsive.
- **Real block editing** — break and place blocks with a DDA raycast, a
  selection outline, and a nine-slot hotbar with generated pixel-art icons.
- **Solid first-person movement** — swept AABB collision, sprinting, jumping with
  coyote time and input buffering, swimming, head bob and creative flight.
- **A living sky** — ten-minute day/night cycle with a moving sun and moon,
  animated sky gradient, distance fog, and a blue-green tint underwater.
- **Persistent world** — edits are stored in a compact binary save at
  `saves/world.vxl`, written atomically on pause, autosave and exit. Saves are
  tied to the world seed so a mismatched save cannot corrupt a new world.
- **Finished presentation** — title screen, pause menu, crosshair, toasts,
  hotbar and an F3 debug overlay with position, biome, chunk and perf stats.
- **Zero asset files** — the 8×8 texture atlas is painted procedurally at
  startup, so the repository only contains Rust code.

## Build and run

Requires a Rust toolchain (2024 edition) and the usual Linux desktop graphics
libraries (X11; Vulkan or Mesa OpenGL).

```bash
cargo run --release
```

The default Bevy feature set for this project is deliberately trimmed to X11 +
3D + UI, which avoids pulling in audio and Wayland system libraries. If your
machine has those installed and you want the full default set, adjust
`Cargo.toml`.

### Command line

```text
voxelcraft [OPTIONS]

  --seed <N>     Generate a world from integer seed N
  --seed=<N>     Same as above
  --save <path>  Use a custom save file (default: saves/world.vxl)
  --fresh        Ignore the existing save and start clean
  --exit-after <S>  Quit automatically after S seconds (testing)
  -h, --help     Show help
```

Environment variables `VOXELCRAFT_SEED`, `VOXELCRAFT_FRESH=1` and
`VOXELCRAFT_EXIT_AFTER` mirror the flags. The default seed is fixed so the
starting world is reproducible; pass `--seed` with any number to explore a
different one.

## Controls

| Input | Action |
| --- | --- |
| `W` `A` `S` `D` | Move |
| Mouse | Look |
| `Space` | Jump, swim up, fly up |
| `Shift` | Sprint, swim down, fly down |
| `F` | Toggle creative flight |
| Left mouse | Break block |
| Right mouse | Place selected block |
| Middle mouse | Pick the targeted block into the hotbar |
| `1`–`9` / mouse wheel | Select hotbar slot |
| `R` | Return to world spawn |
| `F3` | Toggle the debug overlay |
| `Esc` | Pause / resume |

## Project layout

The crate is split into a testable core library and a thin Bevy application
layer:

| Module | Responsibility |
| --- | --- |
| `block` | Block enum, stable IDs and atlas tile mapping |
| `chunk` | Chunk/section coordinates and packed block storage |
| `generator` | Deterministic noise, biomes, caves, ores and trees |
| `voxel_world` | Loaded chunk map, block access and the edit log |
| `mesher` | Per-face chunk-section meshing with baked face shading |
| `raycast` | Amanatides–Woo voxel raycast for block targeting |
| `physics` | AABB player collision and water queries |
| `save` | Versioned binary save/load with atomic writes |
| `assets` | Procedural pixel-art atlas and world materials |
| `visuals` | Camera, sky, sun/moon, fog and selection outline |
| `streaming` | Chunk generation/meshing queues and render entities |
| `player` | Input, movement, interaction and hotbar state |
| `ui` | HUD, menus, debug overlay and screen flow |
| `app` | Plugin, configuration, saves and system schedule |

Everything in the core runs without a GPU or an ECS, which makes the world
logic easy to unit test.

## Tests

```bash
cargo test
```

The suite covers coordinate math, terrain determinism, meshing, collision,
raycasting, save round-trips, streaming bookkeeping and UI data. Rendering and
input need a display and are exercised by running the game.

## Save format

`world.vxl` starts with an eight-byte magic (`VXLEDIT1`), a format version and
the world seed, followed by `(x, y, z, block id)` records for edited blocks.
Writes go to a temporary file and are renamed into place, so a crash mid-save
leaves the previous world intact.

## License

MIT OR Apache-2.0.
