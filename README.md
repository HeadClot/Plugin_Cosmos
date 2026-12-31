# Cosmos

Design solar systems and the planets in them, for the [Pulsar engine](https://github.com/Far-Beyond-Pulsar/Pulsar-Native).
Cosmos brings [Orrery](https://github.com/HeadClot/Plugin_Orrery) and [Gaea](https://github.com/HeadClot/Gaea) together in one project plugin.

![A solar system on the map, with time running](docs/images/orbits.gif)

> **Early development.** So far it holds what the two could do, under one roof. The plan is in [docs/spec.md](docs/spec.md).

## What it looks like

**Solar systems.** Drag bodies and their orbits on the map, let time run, and change what is selected in the inspector.

![The solar system editor: presets and outline, the map, the inspector](docs/images/system.png)

**From nothing to a system.** *Create → Solar System* makes the file, puts the system in the level and opens its map.

![Create, Solar System: the new system on its map, with time running](docs/images/create.gif)

**In the level.** *Show in the level* goes from a body on the map to the same body in the level.

![A ringed gas giant and its moons in the level's viewport](docs/images/level.png)

**Planets.** Set climate and land, and see at once where each biome grows, on the globe and on the flat map.

![The planet editor: biomes, the globe, the climate chart and the flat map](docs/images/planet.png)

![A planet's globe, turned by hand](docs/images/globe.gif)

## What it needs

- **An engine that lets a project's plugin have editor tools**
  ([Pulsar-Native issue 3530](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3530)). Without that, the plugin is
  left out of the game and there is no editor.
- **The source checkout that your editor was built from.** *Build for the editor* compiles the two tabs in it. With only an
  installed editor, games get Cosmos, but you cannot edit systems or planets.
- **Not together with Orrery or Gaea.** Turn both off: Cosmos has the same classes and file types.

## Install

Cosmos is a package with native code. Adding it builds nothing yet: you read what it would compile, and allow it yourself.

1. In your project's folder run `pulsar add HeadClot/Plugin_Cosmos --with-code`. *Until the first release, name a commit too: `--rev <commit>`.*
2. Allow it: `pulsar allow headclot.cosmos` shows the list, and `--yes` behind it allows that list. The Extensions window does the same.
3. In the Extensions window, press **Build for the editor**.

To work on Cosmos itself, put its folder `cosmos/` in a project as `extensions/cosmos/` instead, and allow the project's plugins.

Systems (`.starsystem`), planets (`.planet`) and presets made with Orrery or Gaea open as they are.

**New here?** The [short guide](docs/guide.md) goes from an empty level to a system you can play.

## What is where

The plugin is the folder `cosmos/`. Beside it are the documents and `pulsar-package.toml`, which `pulsar add` reads.

| In `cosmos/` | Holds |
| --- | --- |
| `systems/` | Solar systems: file and orbits (`core`), rules of editing (`design`), what games link (`component`), the tab (`editor`), `samples` |
| `planets/` | Planets: file and ground (`world`), rules of editing (`design`), what games link (`api`, `component`), drawing (`feature`), the tab (`editor`) |
| `settlements/` | Settlements: file, checks and generated buildings (`core`), rules of editing (`design`). Nothing shows them yet |
| `src/` | Registers all of it with the engine |

## License

[MPL 2.0](LICENSE), as Orrery and Gaea.
