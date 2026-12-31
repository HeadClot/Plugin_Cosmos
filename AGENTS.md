# Cosmos: rules for agents

`docs/spec.md` says what is built, in which order. `Ref/` holds the originals (Orrery and Gaea) and is never committed.

**The plugin is in `cosmos/`.** Every path to code below starts there: `systems/core` is `cosmos/systems/core`.

## The repository is a package

- People add it with `pulsar add`, by `pulsar-package.toml`. Its id, `headclot.cosmos`, never changes.
- The engine refuses the whole package for one script file (`.py`, `.sh`, `.ps1`, `.js`, ...), wherever it lies. Write such steps into `ci.yml`, or
  into a `.md` file as text.
- A `Cargo.toml` may have no `[workspace]`, `[patch]` or `[lints] workspace`, and there may be no `.cargo/` and no toolchain file.

## Both sides

- `systems/core`, `systems/design`, `planets/world`, `planets/design`, `planets/weather`, `settlements/core` and `settlements/design` take no UI crate, and no engine crate but the
  small `pulsar_solids`. Put logic there and test it there.
- Only the root crate registers anything.
- In the editor the plugin can be a library of its own. Then it has its own copy of what the engine links statically:
  `ui_common::ui_call` reaches the window only because the tabs and the empty item in the status bar
  (`planets/editor/src/open.rs`) call `ui_call::install`. It finds the tools and other entries of plugins, never the editor's own:
  open a file with `show_tab` from that file.
  The open levels come from `systems/editor/src/level/levels.rs`, never from `ai_sessions`: that list is empty in a library.
- Names that projects have saved never change: the classes `StarSystemComponent` and `PlanetTerrainComponent`, the script
  functions `orrery::...`, the endings of the files and their fields. Text keys keep `Orrery.` and `Terrain.` too.
- Every engine crate is `{ workspace = true }`, every crate of Cosmos a `path`. No `[lints]`: a game's workspace has none.

## Testing

Two ways, for `editor/` needs crates that a game does not have:

- In a project's `extensions/`, everything but the two `editor/` crates builds.
- In an engine checkout, list a link to `cosmos/` in the workspace's `members` for the time of the test. On Windows,
  whatever needs the editor builds only with `--release` (a debug `wgpui_dylib` has too many exports, LNK1189).

## Systems

- `systems/core/` and `systems/design/` take no engine crate and no UI crate. Put logic there and test it there.
- Only the root crate registers anything.
- A position is a function of the system and a time. Never add up steps.
- A game's time goes through `systems/core/src/clock.rs`, in whole nanoseconds. Change a speed only through it, or bodies jump.
- Ask for places through `System` (`state...`, `game_position_m`), never through `Orbit::state_at`: only then does the solver in
  `systems/core/src/solver.rs` count.
- In a game `BodyObject.body` can be old for far bodies (`systems/core/src/needed.rs`). What must always be exact is asked for with
  `StarSystem::object`. A new choice in `Choices` has to be named in `only_time_went_by`.
- The server decides about that clock. Its numbers (`LevelClock::numbers`) go to players (`systems/component/src/online.rs`) and into saved games (the
  hidden `clock` of `StarSystemComponent`). A build that reads other numbers starts them with another first word.
- Use `libm` for sines, cosines, powers and cube roots, never the methods of `f64`: every platform must give the same
  digits. `systems/core/tests/orbits.rs` holds the exact ones. A change that alters them moves bodies in existing games.
- Never change `systems/core/src/random.rs`: seeds would give other belts.
- A new field in the file is optional and has a default. When a field's meaning changes, raise `FORMAT`, bring older
  files forward in `systems/core/src/io.rs` and keep an old file as a test.
- A new number in a body goes into `numbers_of` in `systems/core/src/io.rs`.
- Text people read goes in `systems/editor/locales/en.yml`, in plain English, and in the six other languages beside it.
- Never read or write a file on the thread that draws. Use `cx.in_task` (`ui_common::in_task`), as `systems/editor/src/panel.rs` does.
- What the map draws and what a click finds must come from the same numbers: `View` in `systems/design/src/view.rs`. Map axes
  have Z up; the core has Y up. Only `chart.rs` converts.
- Work out map places from what the camera looks at, in `f64`, and make them short only as pixels. Otherwise a moon
  far from the star shakes.
- The map draws again only when something in `Drawn` (`systems/editor/src/map/mod.rs`) changes. Add to it what a new thing on
  the map depends on.
- `f64` methods are fine for pixels. Anything that ends up in a file or in the game still needs `libm`.
- Words such as `from` are reserved in the shader and stop the editor when the map opens. The test in
  `systems/editor/src/map/renderer.rs` finds them.
- What an edit does is in `systems/design/src/edits/`, and what a drag does in `systems/design/src/grab/`. The tab only calls them. Every
  edit goes through `StarSystemEditor::edit`, which makes it one step to undo.
- A step of a drag starts from the body as it was when the drag began. Never add steps up.
- A check is one more `Check` in `systems/design/src/checks/`, with a key that never changes, its words in `en.yml`
  (`systems/editor/src/problems/text.rs` picks them) and one mistake in the `broken` sample. `real_sun` must stay without errors
  and warnings.
- `checks/reach.rs` names only the farthest body, for one number puts all of them right.
- Change the scales of a system through `simple::scale::set_scales`, which keeps trips as long as they are. Man-made things keep
  their size, so look with `checks::crowded_since` at what has no room afterwards.
- A fix is an edit in `systems/design/src/checks/fix.rs`. It leaves the system alone when it finds no good place.
- Generate (`systems/design/src/generate/`) may depend only on the seed, the settings and what is locked. What will be made again
  is set aside first (`keep.rs`), or its old place would change the result.
- Presets are data: `systems/design/presets/built_in.json`.
- Reading, saving and the recovery copy are in `systems/editor/src/file/`. Files are written whole or not at all.
- The inspector is one table: `systems/design/src/fields/`. A new value is one more line there, with its name and tooltip in
  `en.yml`. The inspector itself knows no field by name.
- What an assistant can do is in `systems/design/src/assist.rs` and `planets/design/src/assist.rs`, on the same tables of fields as the inspectors. The tab's side is
  `systems/editor/src/assistant.rs`. A request with a mistake in it changes nothing.
- The moment that is shown is a `ViewClock` for each file (`systems/core/src/viewing.rs`), never part of the system. The map
  (`systems/editor/src/map/clock.rs`) and the levels share it. A new edit that depends on where bodies are takes `Map::days`.
- *Play* in a level that is edited is `systems/component/src/viewing.rs`. It never puts a `LevelClock` on the component. Whatever
  reads a level's places for a file or a game calls `viewing::stand_back` first (the save and play hooks in `src/systems/editor.rs`).
- The camera's ride never moves the camera: `viewing::carry` moves all bodies round the one that is held. Work out true places
  before it, never from the objects in the level.
- The dock needs a place of known size (the end of `render` in `systems/editor/src/panel.rs`). Measured by its contents, a side
  with only one group of tabs can get height 0 and look empty.
- `on_release` does not run when a tab that the engine restored at startup is closed: the engine's dock keeps it. Do not
  build anything on it that must happen.
- What a file looks like for an assistant is in `systems/design/src/layout.rs` and `planets/design/src/layout.rs`. A new field of a file needs its
  line there; a test fails without it.
- What the plugin does in the level editor is in `systems/editor/src/level/`: Create, the ways to the map and back, and Focus. Tabs
  are opened through `systems/editor/src/open.rs`, always from a thread of its own. `create` of a `CreateEntry` runs while the
  editor draws and the level is locked: only start work there.
- `systems/component/` is what games link. It never uses `cosmos_system_design` or `cosmos_system_editor`, and names lights and sub-levels by
  class name. Only `belts.rs` uses the meshes' crate, to fill in a mesh made in code. All rocks of a belt are one mesh:
  above about 1000 rocks, objects of their own are too slow.
- What is built on a body goes into a level of its own at a place on its ground (`systems/design/src/edits/site.rs`), never under the star
  system in the main level: regions are squares in x and z, and an object is in the region of its topmost parent. Never link one level round
  the middle of a planet for this. The file is made in `systems/editor/src/level/site.rs`, split from the start.
- *Easy to see* (`systems/component/src/easy.rs`) is only for looking while editing. A `LevelClock` on the component means a game runs:
  then real sizes and places count.
- The simple choices are in `systems/design/src/simple/` and the starting points in `systems/design/src/starts.rs`, with their systems in
  `systems/design/starts/`. Pictures are drawn in `systems/design/src/tile.rs`; look at them with the example `tiles`.
- Each file has an `id`, which levels remember to find it after a rename. The engine's own asset ids can be lost on
  Windows (Pulsar-Native issue 2674), so they are only the fallback for files without one.
- What the map has not saved yet reaches levels through `library::show_unsaved`. Whoever gives it up calls
  `drop_unsaved`.
- What a body becomes in a level is worked out in `systems/component/src/wanted.rs`, without engine objects. `sync.rs` compares
  that with the level and touches only what differs: linked content must keep running when another body changes.
- Systems know planet files through `systems/editor/src/planets.rs` only, which calls `planets/editor/src/tools.rs`. Planets never
  use a crate of systems. What to ask, and what follows from the answers, is in `systems/design/src/planets.rs` and
  `systems/design/src/checks/ground.rs`.
- The tools in `planets/editor/src/tools.rs` are also there for other plugins and assistants, by name: `planet_describe`,
  `planet_create`, `planet_set_climate`. Those names, arguments and answers never change; add to them.
- Orrery and Gaea bring the same classes and file types. `src/rivals.rs` says so in the Problems panel when one of them is on.
- The engine's sphere has a radius of 100 m at scale 1.
- The light of a star is a point light with shadows off. Shadows from spheres as large as planets turn near things black.
- Colours are in `systems/core/src/color.rs`, so the map and the game agree.
- How stars look and when a body is only a point is in `systems/core/src/shine.rs`; `systems/component/src/draw/far.rs` only draws it. Dot and sphere
  must give the same light where they fade into each other.
- Whatever changes in a star's look is a function of its id and the game's seconds, and never flashes more than 3 times a second, also in a game that
  runs ten times as fast.
- Man-made things are `Kind::Structure`. Ask a rule function on `Kind` (`may_go_round`, `has_substance`) instead of
  comparing kinds. Their size in the game never follows the size scale. Their shapes are made in code from
  `systems/core/src/craft.rs`; the map and tiles draw signs from the same parts (`systems/design/src/sign.rs`), so change them together.
- A structure in a level is turned by `systems/core/src/facing.rs`, a function of the file, the days and the seconds.

## Weather

- A type of weather is one line in `planets/weather/src/kinds.rs`. Its key is in files and never changes. The test in
  `planets/weather/tests/planets.rs` is the table of the spec: change both together.
- What cannot happen gives its reasons (`Outcome::Cannot`). Never switch a type on past a need that is not met.

## Settlements

- Generated buildings are not in files, so what a seed gives must never change. The exact ones are in
  `settlements/core/src/generate.rs`. A plot draws all its numbers in the same order, whatever comes of them.
- An edit goes through `record` in `settlements/design/src/change.rs`, which makes it one step to undo. A generated building is written down
  (`pick::keep`) before an edit changes it.
- Look at what is generated with the example `plan`, which draws a file from above.
