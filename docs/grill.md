# Cosmos: the grilling

Done 2026-12-30 on the [spec](spec.md) and the [mockup](mockups/cosmos-editor.html). Two passes: my own, with a script that works the
mockup, and one by an independent reviewer who was given the files and not my opinion. The findings the design rests on were checked
again in the engine's source at `25c13979f`. Nothing was built or run in Pulsar.

## What is still open

Worst first. None of these can be settled by writing.

| | Problem | What settles it |
| --- | --- | --- |
| 1 | **A project plugin cannot have an editor.** Pulsar refuses it today | You choose: change the engine (U1), or use `plugins/vendor` for now |
| 2 | **The first landing may stop for 1.9 s** (measured in #2854 when voxels start) | Trial in phase 0; otherwise U6. Phase 3 waits for it |
| 3 | **Biomes will look poorer than in Gaea.** Voxels take 16 ground rules, Gaea allows 32 biomes with a shape each | U3. Until then about 8 that show |
| 4 | **Levelling ground under a city has no clean way** | Trial of digging from a file; otherwise U10 or foundations |
| 5 | **Two players on two planets: the server knows one sun** | U4 |
| 6 | **Nothing has been measured on the target PC** | Someone with an RTX 2060 |
| 7 | **The engine will get its own orbits.** Two writers would fight | Agree on U2 before phase 2 |
| 8 | Two people in one planet or system file at once | The engine can do it already (`ui::collab::share_model`); our own work in phase 8 |
| 9 | Opening only part of a planet's content in the editor | Trial in phase 0, or U12 |
| 10 | It is a lot for one plugin | Release after phase 3 |

## What was wrong in the spec and is fixed

| Finding | Was | Now |
| --- | --- | --- |
| Regions | "One region per body". An object belongs to the region of its topmost parent, so all planets would have shared one | One linked level per body, regions inside it |
| Seasons | Drove `warmest_c`, which restarts the weather and wipes every storm | Tilt only; distance changes colours. U11 |
| Phase 1 | Left Gaea's `world` behind, which holds the `.planet` reader | The file and rule parts move, the drawing parts stay |
| Target PC | Called open, at 60 frames | The engine has chosen: RTX 2060 6 GB, 1080p, 30 frames |
| 1.7 GB | Used as if it were video memory | It is main memory |
| One planet, one server | Said to be a limit | Servers can share a planet; it is in `main` |
| Clock | Turning tied to the orbit: once a second at Orrery's speed. No word on pause, held bodies or new orbits | Frame time, turning on its own, a table for old levels |
| Landing | 20 radii in 2 s, though voxels need longer | A safe speed, and a ball to stand on |
| Generated buildings | Only the move was kept, so *Generate* changed the size | Written down whole when touched |
| Phases | Did not say which engine change each one needs; tested on the wrong card | Both stated |
| Exotic stars | Neutron star, black hole and nebula called new | Orrery has them as plain balls; the look is new |
| Scale | Called new | Orrery's files have it |
| Parity | About ten smaller Orrery features missing | Listed one by one |
| Rocks | Meshes only | The engine's voxel rocks near the player |

## What was wrong in the mockup and is fixed

- Undo in *Connections* undid the system instead.
- Delete and the inspector ignored locks. Now they hold, also on single generated buildings.
- *Generate* changed buildings that said "Generate leaves it".
- F and double-click fitted or opened; they fly to the body again, as in Orrery. Keys 1, 2, T, S, L, H, Ctrl+D and Shift+Delete are back.
- *Climate*, *Moons* and exact numbers are back in the inspector; whole systems to start from are back, one of them without a star.
- *Play* in the level had a clock of its own. All tabs share one day.
- Methane rain was listed at 30 °C. The rules test warmth now, and three missing kinds of weather were added.
- *Randomise* broke the very hot and very cold planets. *Follow the orbit* lost the old values.
- The keyboard lost its place after each edit, and choices did not say that they were on.
- The default settlement had a dozen problems; pads could stand under buildings unnoticed.

## Not taken over

| Finding | Why |
| --- | --- |
| Put every Orrery feature in the mockup | Handles, several selected, pairs and the like exist and stay as they are. The mockup lists what it leaves out |
| Draw roads and districts by keyboard | True for the mockup. The plugin gets what Orrery's map has; an exact way for roads is still to be designed |

## Not verified

- That a plugin cannot register its own voxel generator: read, not tried.
- Every budget: worked out, not measured.
- The pages behind the [reference links](references.md) were not opened.
- No designer has tried the mockup.
