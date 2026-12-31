# Cosmos: what needs to be built

As of 2026-12-31. The reasons and the details are in [docs/spec.md](docs/spec.md); this is the list of work.

`[x]` done and checked, `[ ]` to do, `[~]` is being built now, `[?]` has to be tried before we know. A task that waits for something says so.

**Where we are:** in phase 2. Phase 1 has a few checks in the editor left, phase 0 only the 6 GB card. Cosmos runs in the editor of 31 December as a
library in the editor's own plugin folder. A project's `extensions/` is checked as far as it goes without its owner's permission.

**Next, in this order:**
1. Try the four merged parts of phase 2 together in the editor: level regions, the solver, far bodies and stars, *Play* in the viewport. *None of them was
   seen there yet; the list is at the end of phase 2*
2. Move the plugin into a folder of its own for `pulsar add` (*First release*)
3. Build a game with it, once its owner has allowed the plugin
4. The rest of phase 1: Biome and Connections beside the originals, the guide followed once, *Build for the editor*

**Order of the phases:** phases 2 and 3 now. **Phases 0 to 3 are the first release.**
**Level regions come first** in phase 2, before the rest of it (decided on 2026-12-31).

| Phase | What a designer gets | State |
| --- | --- | --- |
| [1](#phase-1-one-plugin) | Orrery and Gaea in one plugin | Nearly done |
| [0](#phase-0-trials) | Answers that decide how 3, 4 and 5 are built | Done, but for a 6 GB card |
| [2](#phase-2-real-size-and-orbits) | Systems at real size, orbits on and off, real stars | **Being built** |
| [3](#phase-3-voxel-planets-and-landing) | Fly from space to the ground and walk | To do |
| [4](#phase-4-weather-and-seasons) | Weather that fits each planet, seasons | To do |
| [5](#phase-5-settlements) | Towns and cities | To do |
| [6](#phase-6-exotic-objects) | Pulsars, black holes, nebulae, rifts | To do |
| [7](#phase-7-megastructures) | Ringworlds, orbitals, worldships | To do |
| [8](#phase-8-shared-editing) | Two people in one file | To do |
| [9](#phase-9-jump-looks) | Seven kinds of jump | To do, last by request |

## What the engine still owes us

Checked on GitHub on 2026-12-31. Merged work was read about, not tried from Cosmos.

| | Needed for | State |
| --- | --- | --- |
| U1 Editor tools in project plugins | Everything | **Merged** ([PR 3690](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3690)) |
| U5 Time runs in the editor viewport | 2, 4 | **Merged** ([PR 3580](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3580)): *Run time* in the Overlays menu, `PreviewClock` |
| U11 Warmth changes while weather runs | 4 | **Merged** ([PR 3574](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3574)) |
| U4 A sun for each planet's weather | 4 | **First part merged** ([PR 3602](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3602)). Open: skies that turn with their planet ([#3533](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3533)) |
| U9 Looks for each substance | 4 | **First part merged** ([PR 3589](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3589)): a game can ask what rains. Open: how it looks ([#3536](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3536)) |
| U3 Biomes in voxel terrain | 3 | Draft ([Plugin_Voxel 135](https://github.com/Far-Beyond-Pulsar/Plugin_Voxel/pull/135)) |
| U10 Ground stamps | 5 | **Merged** ([Plugin_Voxel 137](https://github.com/Far-Beyond-Pulsar/Plugin_Voxel/pull/137), [PR 3691](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3691)) |
| U12 Regions of a linked level | 2, 5 | Draft ([PR 3621](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3621)), for the editor: the two gaps we reported are closed in it. Streaming in play stays open ([#3539](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3539)) |
| U6 Voxels start without a stop | 3 | A draft measures it ([Plugin_Voxel 131](https://github.com/Far-Beyond-Pulsar/Plugin_Voxel/pull/131)). No fix yet |
| U2 One owner of a body's place | 2 | **Settled** ([#3531](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3531)): the engine will not ship orbits of its own, so Cosmos is the only owner |
| U8 Far stand-ins | 5 | **Merged** in another way ([PR 3758](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3758), [PR 3795](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3795)): merged squares, on moving frames too, and a plugin can add its own (`FarPartsRegistration`). *For streamed levels; a linked level is loaded whole. Not tried*. Left there: its picture test ([#2845](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/2845)) |
| U7 Shared documents | 8 | Already in the engine |

## Phase 1: one plugin

- [x] Bring over Orrery and Gaea: code, samples, presets, seven languages
- [x] One root crate, one descriptor (`headclot.cosmos`)
- [x] File, maths and editing rules: 385 tests pass
- [x] Components, drawing and both editors: 79 tests pass
- [x] Pass the same tests on today's engine. *All of them, the editor half too, in CI on Windows (31 December 2026)*
- [ ] Build it into a game from `extensions/cosmos/`, with and without `gpu` (dedicated server). *Ready for it: the engine's own finder of project plugins
  takes Cosmos and leaves the editor crates out, a game has every engine crate it uses, and both shapes compile. Left: allow the project once in the
  Extensions window, which only its owner can do, and build*
- [ ] *Build for the editor* works
- [ ] Open every tab once: System, Connections, Planet, Biome. Compare with the originals. *System and Planet were seen and used, Biome
  opened; Connections and the comparison are left*
- [ ] Open and save every sample and an old level in the editor; the files stay the same
- [ ] Say which to turn off when Orrery or Gaea is on as well. *Compiled, not tried yet*
- [ ] The system editor calls the planet editor directly, not by name. *Compiled, not tried yet*
- [x] Correct `AGENTS.md`
- [x] Bring `docs/spec.md` up to date with the table above
- [x] Make the repository and the first commit, without `Ref/`
- [x] Checks that run on every push. *Linux and Windows pass (31 December 2026). A push stops the run before it*

**Done when** the samples save unchanged, all tests pass and the tabs look as they did.

## Phase 0: trials

Each one is a small test level and a written answer. They can start as soon as phase 1 runs in the editor.

- [x] Add voxel terrain during play. How long is the longest frame? **41 ms the first time, 34 ms the second: no visible stop, so phase 3 can go on.**
  *RTX 3060, 1920 x 1080, the engine's moon with its ground 3 m under the scene, then a second planet 20 km above; the same with 27 moving things
  in the level. Frames take 4 ms before and 25 ms afterwards. Video memory grows by 1.8 GB (1.2 to 3.0). The engine had run before on that
  machine, so shaders were ready: a first start ever can be slower. Another program that uses the graphics card made it far worse (484 ms)*
- [x] Never put a voxel planet where moving things are in its middle. *There its cells are so small that physics asks for all memory (137 GB) and the
  game ends. The engine puts a planet at the origin of a level that has no voxels yet. Reported: [issue 3873](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3873)*
- [x] Can Cosmos bring its own voxel generator? **In a game yes, in the editor no.** *Read in the source: `terrain::register` is open to all, but its list
  is a `static`, and a library of its own has its own copy. In the editor the terrain would be missing. So Cosmos keeps to the 16 rules until U3*
- [x] Ground stamps from the draft: a pad and a road on a planet. **They work.** *A pad 300 m across and a road 8 m wide are level to the digit on planets
  of 2, 50 and 6,371 km, on ground that had up to 26 m between its lowest and highest point there; beside them nothing changes. A piece of ground costs
  0.36 ms without stamps and 0.75 to 1.4 ms with 1,000 of them (one processor core). Not tried: how it looks, the cost on a graphics card. Phase 5
  can count on U10, which is merged since*
- [x] Regions inside a linked level, with the draft. **For the editor only.** *The draft says that a game has every linked level whole. So a settlement must
  not be one large linked level: phase 5 has to load its parts itself, or wait for the rest of issue 3539*
- [x] A body that moves at 100 km/s with a player on it. **It works, at 300 km/s too.** *The engine's own tests with other speeds: a crate strays less
  than 1.1 cm and lands in the same place when played again; two players on a bad network walk without being set back more than at 30 km/s. On a
  planet of 2 km, without a picture*
- [?] Video memory and frame time on a 6 GB card. **Needs someone with an RTX 2060**
- [x] Change `sun_latitude_deg` and `warmest_c` while weather runs. **It works.** *Both changed once an hour for a day, over three days of weather: it never
  began anew, and nowhere did a step change the warmth by more than 0.03 degrees. The half under the sun got 5 to 8 degrees warmer, the other
  0.3 to 2. So phase 4 can move the seasons in small steps. Without a picture, and not from Cosmos itself yet*

## Phase 2: real size and orbits

**Level regions first** (what they can and cannot do: *Regions and levels* in the spec)
- [x] *Build here*: a place on the ground of a body with a level of its own, split into regions, opened with one click. *Pressed in the editor: the
  level is made, linked and opened, and what is built there is saved as one file for each object. A place is a man-made thing on the ground with a
  linked level, so the file needs nothing new. For assistants there is `orrery_build_here`, tried as well*
- [x] Such a place turns with its planet. *Played: in 6.04 s it went 45.25 degrees round Veyra (45.3 expected), upright, with what is built in it at the
  same height, 2 km away too*
- [x] Building on a body leads into such a level. A check names objects that stand under the star system instead, where all of them share one region
  (only in levels that are split). *Tested without the editor; not looked at there yet*
- [ ] Open and close regions of a body's level from the map and the inspector. *Needs U12, draft [PR 3621](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3621).
  The rules are ready (`systems/design/src/regions.rs`). Since 41848692 the draft lists the regions of our bodies too (`displays_in_regions`), so Cosmos need not read them itself*
- [ ] Try the draft with a level that hangs on a turning body, and report what is missing on issue 3539. *Read, not run: it should work on a turning
  body. The two gaps we told are closed in the draft (41848692), and its test now moves and turns the level*
- [ ] In a game: load and close the regions of a body's level around each player. *Decided from reading the draft: the engine should get it (U12), for
  saved games, other players, solid ground and navmesh hang on it. Until then one linked level for each place, and a large town is several*
- [ ] Try whether a saved game keeps what play changed inside a body's linked level. *From the source it seems not to*
- [ ] Settlements (phase 5) and ground (phase 3) keep to the regions' borders, so that a town far away stays closed

**Time** (`systems/core`)
- [x] One clock for a system: start, speed, running or not. The time follows from it and the game's time; nothing is added up (`systems/core/src/clock.rs`)
- [x] Whole rounds taken out in whole nanoseconds, so year 1,000 is as exact as day 1
- [x] The rule to hold or let go one body during play without a jump. *Held* in the file exists already
- [x] Turning keeps its own speed, apart from the orbits
- [x] The level uses this clock instead of adding up frames (`systems/component/src/sync.rs`), fed by the engine's `FrameTime`. *Not played in the
  editor yet. The server decides, see "The server holds the clock" below*

**In the level** (`systems/component`)
- [x] Bodies are rigid frames placed with `set_pose`, with their speed and turning, while a game runs. *Those that move, 200 at most: the engine has
  room for 255. Not played in the editor yet*
- [x] One solver behind a small trait, so that another solver can take over (U2) (`systems/core/src/solver.rs`)
- [x] The server holds the clock; whoever joins late gets it; saved games keep it (`systems/component/src/online.rs`, `sync.rs`). *Tested without a
  network; one server and two clients are left*
- [x] Work out only bodies that are near, large in the sky or asked for (`systems/core/src/needed.rs`). *311 bodies in the engine: 2.8 ms a frame
  before, 0.2 ms now. Not played yet*
- [x] Old levels keep `planets_move`, `days_per_second` and `turn_hours_per_second` as they are, and open at day 0

**Stars and far bodies** (drawing)
- [x] A point under 2 pixels, a sphere above that. *Both fade into each other up to 4 pixels. Measured outside the engine, not seen in the editor yet*
- [x] A preset for each class of star, O to M, and a brown dwarf
- [x] How they look: surface, corona, flares, the right colour and light. *Not seen in the editor yet*

**In the editor**
- [x] *Orbits* switch in the toolbar, saved in the system (`orbits_on`). *New levels follow it; older ones keep their own `planets_move`. Not tried in
  the editor yet*
- [ ] *In the level*: Real, Tenth, Hundredth. *Rules tested; the buttons are compiled, not tried yet*
- [x] *Play* moves the bodies in the viewport and never changes the level. *Tested by code, not tried in the editor yet*
- [x] The camera rides with a body that is near; selecting something on it pauses. *Not tried in the editor yet*
- [x] *Go to* a body from the level: a list in the viewport. *Not tried in the editor yet*
- [x] Check: too far for multiplayer, with a fix that makes the whole system smaller
- [x] Check in the level: time that runs too fast for a body one can land on (*Fast time* in the spec). *No fix button: the speed is the level's.
  Not seen in the editor yet*
- [ ] *Create* makes levels in real time, as the spec says. *They run at a day a second now, so each new level would show the warning above*
- [ ] `systems/core/examples/make_samples.rs` makes `broken.starsystem` without *Drifter*: bring it up to date before anybody runs it
- [x] Checks: too fast to land on, too many moving bodies (255). *100 km/s is the speed that phase 0 and 2 try; what comes out of it goes into `checks/pace.rs`*

**To try together in the editor**
- [ ] An object right under a planet in a split level: the warning, its *Build here* button
- [ ] *Fast time* in the Problems panel, in a level at a day a second
- [ ] Fly away from a planet and from a star: no jump or flicker between 2 and 4 pixels, no smears of fast points, the right brightness
- [ ] A star of each class near and far; a planet in front of one hides it with its corona; the cost of a frame when it fills the view
- [ ] *Play* on the map with the level beside it: bodies move, the level is not marked as changed. *Back to epoch*, and *Run time* off, put all back
- [ ] An object under a planet stays where it was when the level is saved, and when the game starts, during *Play*
- [ ] Close to a planet that turns the ground stands still; selecting something on it stops the time
- [ ] *Go to* a planet and a moon, with time stopped and running, *Easy to see* on and off; the map closed during *Play*
- [ ] A system with many bodies in a game: none jumps when the player comes near

**Done when** a town built on a planet that turns opens and closes by region, Halcyon runs at 1:1, orbits switch on and off in the editor and in play, an old level moves as before, and someone who
joins late sees every body that is worked out in that frame within 0.1 m, and the others within half a pixel.

## Phase 3: voxel planets and landing

*Waits for:* the first trial or U6. Better with U3.

- [ ] Turn a `.planet` file into voxel layers and materials: with the biome table if U3 is in, otherwise about 8 biomes
- [x] The rule that turns biomes into at most 16 boxes of climate and height, and says which are merged (`planets/world/src/boxes.rs`)
- [ ] A check that says which biomes are merged, and an editor that shows the real result. *The rule tells both. They wait for the voxel ground: until then the game still shows every biome*
- [ ] The far sphere: colours from the same rules, clouds, a rim of air, city lights
- [x] The rules: ground at 20 radii, gone at 25, two bodies at most, *Safe Speed* (`systems/core/src/approach.rs`)
- [ ] Change from sphere to voxels by those rules
- [ ] *Safe Speed* and *Ground Ready* as questions a script can ask, and a plain ball to stand on until the ground is there
- [ ] Sky, air and gravity from the planet's data
- [ ] Clouds and air cover stars and points. *They are drawn over the finished sky now*
- [ ] Voxel rocks for belts near the player
- [ ] Gas giants: no ground, thicker air, crushing depth
- [ ] New kinds: water world, city planet, one face to the star, rogue planet
- [ ] *Ground* view in the Planet tab on voxels
- [ ] Biome and height questions for scripts answer from the voxels
- [ ] Converter for levels with Gaea's ground
- [ ] Take out Gaea's `api`, `component`, `feature` and the tile parts of `world`

**Done when** a player flies from space to walking on Veyra without a cut (longest frame 50 ms on an RTX 3060), and sphere and ground
agree at 1,000 directions.

### First release

People install Cosmos with `pulsar add` (decided on 2026-12-31). The move waits until the open branches of phase 2 are merged, for it touches every path.
- [ ] Move the plugin into a folder of its own, `cosmos/`: `Cargo.toml`, `pulsar-plugin.toml`, `src`, `systems`, `planets`, `settlements`, `locales`,
  `icon.png`. At the top stay the readme, licence, `docs`, `AGENTS.md`, `TODO.md` and the new `pulsar-package.toml` with `plugins = ["cosmos"]`
- [ ] No scripts in the repository: the engine refuses a package that has one, wherever it lies. *Three today: `.github/add_to_engine.py` (goes into
  `ci.yml`), `systems/core/tests/make_reference_orbits.py` and `systems/samples/make.sh`*
- [ ] `pulsar check-package` finds nothing, and a new project gets Cosmos with `pulsar add --with-code`. *Its owner allows the code, nobody else*
- [ ] Version and release tag (`v0.1.0`). *From then on ids of files in the package never change*
- [ ] README with pictures (*there*), a short guide (*written, [docs/guide.md](docs/guide.md); to be followed once in the editor*), the sample system as a playable level
- [ ] Three designers try workflows 1, 2 and 4 of the spec
- [ ] One server and two clients through all of it

## Phase 4: weather and seasons

*Waits for:* skies that turn (rest of U4) only where a planet turns fast.

- [x] Weather types as data: what each needs and what it does (`planets/weather/`)
- [x] What a planet file gives for it: warmth, moisture, sea and dust of its real ground
- [ ] How each type looks
- [x] Climate from planet kind, orbit and ground, in the engine's numbers (`planets/weather/src/climate.rs`)
- [ ] Write it into the engine's `ClimateComponent`
- [ ] Each planet's climate names its own star (new in the engine)
- [x] The rules of seasons: height of the sun, warmth on an oval orbit, year and one face (`systems/core/src/season.rs`)
- [x] Flares by the class of the star, meteors from belts and comet paths (`systems/core/src/nearby.rs`)
- [ ] Seasons in the running weather (possible since U11)
- [ ] Snow line, sea ice and leaf colours as a cover. The ground itself never changes
- [x] The planet file keeps what a designer forbids or wants rarer or stronger
- [ ] *Weather* in the Planet tab: which types happen, and **why not** for the others; forbid, rarer, stronger
- [ ] *Season* slider; *Weather here* in the Biome tab
- [ ] Clouds and storms on the far sphere
- [ ] Cosmos's own looks: dust walls and devils, hail, ash, ember rain, acid, methane rain, geysers, aurora
- [ ] From space, also without air: flares, particle storms, meteor showers
- [ ] Damage, sight and grip as numbers that a game can ask for. *The numbers are there, the questions for scripts are not*

**Done when** each kind of planet has its types from the table, none where it cannot be, and winter shows from orbit.

## Phase 5: settlements

*Waits for nothing any more:* ground stamps (U10) are in the engine since 2026-12-31.

- [x] The `.settlement` file: read, write, plain things with their sizes, and six of the seven checks (`settlements/core/`)
- [x] Its edits, each one step to undo: draw, place, move, turn, points, lock, copy, delete, give back (`settlements/design/`)
- [ ] Its recovery copy, snapping in the tab, and values in an inspector
- [ ] The Settlement tab in Orrery's layout: Select, Road, District, Building, Generate, Level ground
- [ ] Roads and districts by exact numbers too, not only by mouse. **Still to be designed**
- [x] The rules of *Generate*: buildings from a seed; what is locked, touched or deleted stays (`settlements/core/src/generate.rs`)
- [ ] The *Generate* button, and the buildings in the level
- [ ] Place it on a body; everything stands on the ground with its own up
- [ ] Level the ground with stamps, or stand on foundations
- [ ] Buildings: a plain set of prefabs, landing pads, *Save as preset*
- [ ] Player spots, streaming on the body's frame, night lights from space
- [ ] People (NPCs plugin) and roads (Splines plugin) when these are on
- [ ] The fixes of the checks, their words in seven languages, and the seventh: ground that is moved too far. *It waits for how ground is
  levelled*

**Done when** two of three designers make an outpost in 3 minutes and a city in 5, and a city stays in the budget.

## Phase 6: exotic objects

Presets for white dwarf, neutron star, black hole and nebula exist, but look like plain balls and glows in the level.

- [ ] `remnant` in the file; kind `rift`
- [ ] Pulsar beams, held under 3 flashes a second; magnetar bursts and field lines
- [ ] Black hole: bent light, disc, shadow, in 1.5 ms at 1080p. Far ones are a picture
- [ ] Nebulae in five looks, at a quarter of the resolution
- [ ] Rift, which can be a jump point
- [ ] Heat, radiation and pull as numbers that a game can ask for

## Phase 7: megastructures

- [ ] Dyson swarm, ring, bubble and shell; less light for the planets behind it
- [ ] Ringworld and orbital: a painted band, and voxel patches to land on
- [ ] Bishop ring, O'Neill cylinder, Stanford torus as meshes
- [ ] Worldship with decks to walk on
- [ ] Space elevator
- [ ] Size, spin and weight: lock two, get the third

## Phase 8: shared editing

- [ ] Share `.starsystem`, `.planet`, `.biome` and `.settlement` through `ui::collab::share_model`
- [ ] Undo only your own steps; show who edits what
- [ ] Until then: say who has the file open

## Phase 9: jump looks

Orrery's jump points already work and stay.

- [ ] Gate, lane, natural point, tunnel to fly, sphere, rift, drive
- [ ] A picture of each in `docs/references.md`

## MCP tools

Beside the phases: each phase brings the tools for what it adds. The list and the rules are in
[the spec](docs/spec.md#tools-for-assistants-mcp).

- [x] 13 tools for systems and 3 for planets, from Orrery and Gaea
- [x] The rules of the new tools, without the editor, with tests: systems (`systems/design/src/assist/`) and planets
  (`planets/design/src/assist/`). Steps that all work or none, fixes by key, places, seasons, weather with what is missing, wishes, *Generate* and *Randomise*
- [ ] Try them in the editor as they are, before anything is renamed. *`planet_create` works. Those that need a tab could not reach the window
  from a library of its own; the tabs now start the way there themselves (`ui_call::install`). To be tried again*
- [ ] Before the first release: an `AssetFormat` for `.starsystem`, `.planet` and `.biome`, so that the engine's `asset_*` tools describe, read,
  check and write them. *Descriptions and checks are done and tested (`layout.rs` in both `design` crates). Registering them waits until that is
  in the engine's `main` (issue 3736)*
- [ ] With it: a system file without an id gets one when it is opened (`systems/editor/src/file/disk.rs`). Tell the contents without it until the
  first save, or `asset_read` refuses an open file. With a test
- [ ] Try whether the types show up in `asset_list_types` from a project's `extensions/`, and whether a tool of ours can call `asset_write`.
  *From the editor's own plugin folder all works: list, describe, read and write, with the file closed, open and unsaved*
- [ ] Before the first release: all as `McpToolRegistration`, new names, `path` in every call, and each says whether it changes something
- [ ] Before the first release: `cosmos_state`, `_undo`, `_check`, `_fix`, `_picture`
- [ ] Before the first release: `starsystem_create`, `_edit` in steps, `_generate`; `planet_edit`, `_randomise`, `_at`
- [x] `orrery_probe` is behind the feature `probe`, which is off, so that no release has it
- [ ] With phase 2: `starsystem_where`, `starsystem_in_level`
- [ ] With phase 4: `planet_weather`, `planet_set_weather`, `planet_season`. *All rules are there and tested; the tools are not*
- [x] `ice_over_water` and `volcanoes` in the planet file, the inspector and *Randomise*. *Not seen in the editor yet*
- [ ] With phase 5: `settlement_create`, `_describe`, `_edit`, `_generate`, `_place`
- [ ] With phase 8: tools use the shared edits
- [x] Tests: a wrong call changes nothing
- [ ] Tests: one undo brings back the same file, names and schemas are kept as a list

**Done when** an assistant that knows only the descriptions makes workflows 1, 2 and 6, three times out of three.

## In every phase

- New things that can be edited can also be edited by a tool, with the same limits
- Works with one server and two clients, and undo works
- Inside the budget in the spec on an RTX 3060, and on a 6 GB card once we have one
- Old files open unchanged; a changed meaning raises the format number
- New text in all seven languages
- A check that warns and offers a fix, never one that stops a save
- Quality levels change only drawing, never the ground

## Decisions for you

1. Who has an RTX 2060 to measure on?
2. Do new systems move by default, in real time? The spec says yes; in Orrery they stood still.
3. If U3 is late, do we release phase 3 with about 8 biomes that show? The spec says yes.
4. Release after phase 3? The spec says yes.
5. One level for each place on the ground, not one round a whole planet: is that right? It is built this way, for regions are flat squares and towns on
   opposite sides would share them.
6. Allow the plugin once in the Extensions window, when a project is ready for it: a game with it can be built only then.
7. Do the new assistant tools belong to the first release? The list below *MCP tools* says yes.

Decided: people install Cosmos with `pulsar add`; level regions come first in phase 2 (both 2026-12-31).
