# Cosmos

Design solar systems and the planets in them, for the [Pulsar engine](https://github.com/Far-Beyond-Pulsar/Pulsar-Native).
Cosmos brings [Orrery](https://github.com/HeadClot/Plugin_Orrery) and [Gaea](https://github.com/HeadClot/Gaea) together in one project plugin.

![A solar system on the map, with time running](docs/images/orbits.gif)

> **Early development.** So far it holds what the two could do, under one roof. The plan is in [docs/spec.md](docs/spec.md).

## What it looks like

**Solar systems.** Drag bodies and their orbits on the map, let time run, and change what is selected in the inspector.

![The solar system editor: presets and outline, the map, the inspector](docs/images/system.png)

**Planets.** Set climate and land, and see at once where each biome grows, on the globe and on the flat map.

![The planet editor: biomes, the globe, the climate chart and the flat map](docs/images/planet.png)

## What it needs

- **An engine that lets a project's plugin have editor tools**
  ([Pulsar-Native issue 3530](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3530)). Without that, the plugin is
  left out of the game and there is no editor.
- **The source checkout that your editor was built from.** *Build for the editor* compiles the two tabs in it. With only an
  installed editor, games get Cosmos, but you cannot edit systems or planets.
- **Not together with Orrery or Gaea.** Turn both off: Cosmos has the same classes and file types.

## Install

1. Put this folder in your project as `extensions/cosmos/`.
2. In the Extensions window, allow the project's plugins and press **Build for the editor**.

Systems (`.starsystem`), planets (`.planet`) and presets made with Orrery or Gaea open as they are.

**New here?** The [short guide](docs/guide.md) goes from an empty level to a system you can play.

## What is where

| Folder | Holds |
| --- | --- |
| `systems/` | Solar systems: file and orbits (`core`), rules of editing (`design`), what games link (`component`), the tab (`editor`), `samples` |
| `planets/` | Planets: file and ground (`world`), rules of editing (`design`), what games link (`api`, `component`), drawing (`feature`), the tab (`editor`) |
| `settlements/` | Settlements: file, checks and generated buildings (`core`), rules of editing (`design`). Nothing shows them yet |
| `src/` | Registers all of it with the engine |

## License

[MPL 2.0](LICENSE), as Orrery and Gaea.
