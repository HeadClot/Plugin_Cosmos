# Cosmos: spec

Written 2026-12-30 against Pulsar Native `main` at `25c13979f`. Status on 2026-12-31: phase 1 is nearly done.
What is built and what the engine has by now is in [TODO.md](../TODO.md).

- Mockups: [mockups/cosmos-editor.html](mockups/cosmos-editor.html) (open it in a browser)
- Pictures and research: [references.md](references.md)
- What was attacked, what was fixed, what is still open: [grill.md](grill.md)

Unless a number is called *measured*, it is a target or an estimate. **U1** to **U12** are things asked of the engine;
they are listed under [Engine changes](#engine-changes-cosmos-needs).

## Summary

Cosmos is one project plugin that replaces Orrery and Gaea. A designer makes a whole star system in it: the orbits, the
planets with their biomes and weather, the settlements on them, and the odd things between them. Planets are Pulsar voxel
terrain, so a player can fly down from space, land and walk without a loading screen. Stars are not voxels.

**Targets:** a playable system from a starting point in 2 minutes; a planet with its own climate in 5; an outpost with a
landing pad in 3.

### The gate is open

Until 31 December a project plugin could not have editor tools. The engine now allows it ([U1](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3690)): crates that only the `editor`
feature reaches are left out of the game. So Cosmos is one project plugin in `<project>/extensions/cosmos/`, editor and game
together, as the notes ask. The page linked in the notes, *Add a plugin*, describes something else: a plugin built into the engine.

### Main decisions

| Choice | Taken | Instead of | Because |
| --- | --- | --- | --- |
| Owner | One plugin, `headclot.cosmos` | Two that refer to each other | Weather needs the orbit, the biome and the planet at once. Ids that start with `pulsar.` belong to the engine |
| Ground | `VoxelTerrainComponent` | Gaea's own terrain | Asked for. It has collision, digging and multiplayer, which Gaea never had |
| Big worlds | One moving frame per body, plus one linked level for each place that is built on | Level regions alone | A region is a square on a flat map, and an object belongs to the region of its topmost parent. Everything under one star system would be in one region |
| Position | A function of system and time | Steps added up | Kept from Orrery: the same everywhere, and any moment can be shown |
| Far planets | A sphere drawn by Cosmos | Voxels at every distance | Voxel memory is shared. Ten planets would leave none for the one you stand on |
| Weather | Pulsar's `ClimateComponent`, driven by orbit and planet | A second weather system | It already simulates seven climates. Cosmos adds seasons, rules and looks |
| Settlements | Their own file, `.settlement`, placed on a body | A part of `.planet` | One planet file can serve several bodies |
| Assistants | MCP tools for every file, over the same edits as the tabs | Clicking through the editor | One set of rules, limits and undo. See [Tools for assistants](#tools-for-assistants-mcp) |
| Old files | Open unchanged | An import step | Formats and the class name `StarSystemComponent` stay |

## Who uses it

| Person | Wants | Uses mostly |
| --- | --- | --- |
| Level designer (the main user) | A system to play in, soon | Starting points, presets, map, settlement editor |
| World designer | Planets that differ and make sense | Climate chart, weather, seasons |
| Environment artist | The look of a biome, a sky, a nebula | Inspector, ground view, level viewport |
| Programmer | Where is it, what is the weather, which biome? | Queries from Rust and Blueprints |
| Anyone with an assistant | Say what they want, look at the result, undo it | [MCP tools](#tools-for-assistants-mcp) in the chat panel or from outside |

### Workflows

| # | Task | Steps | Target |
| --- | --- | --- | --- |
| 1 | A playable system | New system, pick a start, *Put in the level*, Play | 2 min |
| 2 | A planet to a brief ("cold, with storms at the equator") | Drag a preset in, open it, move biomes on the chart, set its weather | 5 min |
| 3 | An outpost with a pad | Right-click the planet, *New settlement here*, pick a start, drop a pad | 3 min |
| 4 | Stop the planets while building | Press *Orbits* in the toolbar | 1 click |
| 5 | A city from an outline | Draw a district, *Generate*, lock what is good, *Generate* again | 5 min |
| 6 | See what a season does | Open the planet, drag *Season* | 5 s |

The times are measured with three designers who have not used Cosmos, after a two-minute introduction. Two of three must
make each one.

## The editor

Cosmos keeps the screens of Orrery and Gaea. A person who knows them should find everything where it was. The frame is the
same for each file: toolbar on top, presets and list on the left, the picture in the middle, problems below, inspector on
the right.

| Tab | File | Comes from | New in it |
| --- | --- | --- | --- |
| System, *Map* | `.starsystem` | Orrery | *Orbits* switch, *In the level* scale (inspector, nothing selected), preset groups *Exotic* and *Megastructures*, spectral and remnant stars |
| System, *Connections* | `.galaxy` | Orrery | Nothing until the last phase, then more jump looks |
| Planet | `.planet` | Gaea | *Weather* beside *Flat map* and *Problems*, *Season* slider, clouds on the globe |
| Biome | `.biome` | Gaea | *Weather here* section |
| Settlement | `.settlement` | **New**, in Orrery's layout | Everything |
| Level viewport | the level | Pulsar | Bodies at true places, *Go to*, orbits that move in the viewport |

Rules, kept from the originals:

- Every edit is one step to undo, a drag included.
- Checks warn and offer a fix. They never stop a save.
- The inspector shows simple choices first, and *Advanced: exact numbers* last.
- What the picture shows and what a click finds come from the same numbers.
- Every text is in the language files. Orrery's seven languages stay.

### The Orbits switch

"Orbits on or off" has three meanings, so there are three controls, each in its own place:

| Control | Where | What it does | Saved |
| --- | --- | --- | --- |
| **Orbits** | System toolbar | Off: in the game every body stays where it is at day 0 of the system | Yes, in the system |
| **Moving / Held** | Inspector of a body | Holds one body. Its moons still go round it | Yes, in the body |
| **Play** | Time bar and level viewport | Shows time passing while you edit | No. Yours alone, also when others share the session |

*Orbits* off does not hide the orbit lines; *Overlays* does that. In the game a script can switch orbits too. They then stop
where they are and go on from there, so nothing jumps (see [Time](#time)).

### Preview in the level viewport

- *Play* in the time bar moves the bodies in every open viewport of that person. The level file never changes from it: while
  it is saved or played, the bodies stand at day 0 for a moment. *Back to epoch* ends it. So does switching *Run time* off,
  if *Play* switched it on. A crash-recovery copy made meanwhile can hold the shown places of things under a body.
- A camera closer than 3 radii to a body rides with it: that body stays where it is shown and everything else moves round it,
  so the ground does not fly away while you build. When the preview ends, the camera goes home with the body.
- Selecting something on a body pauses the preview. The gizmo would otherwise chase it.
- *Go to* (the compass in the Hierarchy, or the Overlays menu) lists the bodies in the viewport. A click selects one and flies there.
- Weather advances in the editor viewport with the engine's own *Run time* ([U5](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3580)). *Play* uses the same clock. The Planet tab
  shows a moving picture of the weather, and it is labelled *Preview*.

## Scale, and the way from space to the ground

### Scale

A system has two numbers, both 1 for real size: **distances** and **sizes**. Orrery's files have them already. *In the level*, in the inspector when
nothing is selected, offers *Real*, *Tenth* and *Hundredth*; any other number goes under *Advanced*. Periods and gravity at the ground stay as they are, so a small system still has the
same day and the same jump height.

| Limit | Value | What Cosmos does |
| --- | --- | --- |
| Radius of a voxel planet | 1 km to 50,000 km | Smaller: a mesh, or voxel rocks near the player for belts (`AsteroidFieldComponent`). Larger: no ground at all (gas giants, stars) |
| Precision of a frame's place | 0.03 mm at 1 AU, 2 m at a light-year | Enough for a system. Other systems are other levels |
| Reach in multiplayer | 2^43 m, about 59 AU from the origin on each axis | Check: "Kelda is too far out for multiplayer", with the fix *Make it smaller*. It scales sizes too: distances alone would push moons and stations into their planets |
| Drawn coordinate spaces | 255 | Bodies too small to see share one. A check counts them, without what stands on the ground |
| Speed of a place to stand on | 100 km/s, until phase 2 has tried it | Check: "Veyra is too fast to land on", with the fix *Hold it*. All speeds up to the middle of the system count, at its scale and in real time. Faster time is a check of its own, in the level (*Fast time*, below) |

Orrery allows orbits up to 100,000 AU. They stay valid on the map. In the level such a body is only a light in the sky.

### How a body is shown

| Stage | When | What is drawn | Who draws it |
| --- | --- | --- | --- |
| Point | Under 2 pixels, fading out up to 4 | A dot with the light of the lit disc; smaller ones dim with their width | Cosmos, one draw for all |
| Sphere | From 2 pixels (alone from 4) to 20 radii away | Colours baked from the planet's rules, clouds as a picture, a rim of air, night lights of cities | Cosmos |
| Ground, coarse | From 20 radii, or 15 s before arrival if that is sooner | Voxel terrain, faded in over the sphere once its coarsest parts are there | Voxel plugin |
| Ground, full | Near | Voxel terrain, the frame sky, volumetric clouds, weather | Voxel, Sky |
| Places | Within the load range | Settlements, water, plants, people | Streaming cells |

- A body turns back into a sphere at 25 radii, so it does not flicker at the border.
- The planet a player is on or nearest to comes first. On the target PC two bodies have voxels at once: that planet, and one
  moon or neighbour.
- The sphere and the ground use the same rules for colour and height. A test compares them at 1,000 directions.
- There is no loading screen and no cut. **There is a speed limit instead.** Under 20 radii a game should fly at no more than 1 radius
  a second. Cosmos gives the ship code that number (*Safe Speed*), and *Ground Ready* when the ground is there.
- If someone arrives sooner, the sphere stays and has a plain ball to collide with, so nobody falls through. They stand on a smooth
  ball until the ground is there.
- Leaving one planet for another drops the voxels of the first when it is past 25 radii, before the next one starts.

**Known trouble:** measured in #2854 on an RTX 3060, one frame of 1.9 s passes when voxels start, and one of 260 ms after it; the
planets world takes 5 s to load. **That is over.** Measured on 2026-12-31 on the same card at 1920 x 1080: ground that arrives under a
running game takes 41 ms at the longest, a second planet 34 ms. So phase 3 does not wait for U6. What still counts: frames take 25 ms while
standing on it, more than the 16.6 ms below, and voxels take 1.8 GB of video memory, more than the 1.5 GB for a 6 GB card.

**Never the middle of a planet:** cells get smaller towards it, and a moving thing in there makes the engine ask for more memory than there
is. Cosmos keeps the ground of a body away from the level's origin unless the origin is on its surface.

### Regions and levels

**A priority** (decided on 2026-12-31): this is the first part of phase 2, and U12 is the engine request that matters most to us.

The notes ask for Level Regions (#2854) to make systems big in the editor. Read closely, they cannot do that alone:

- A region is a square of the ground, 512 m by default. An object is in the region its **topmost parent** stands in. Orrery puts every
  body under one star system object, so everything built on every planet would share one region.
- Nothing opens or closes in a shared session, or while there are unsaved changes.
- Nothing is drawn past the load range, so a city would vanish from orbit.

So Cosmos does this:

1. **One level for each place that is built on**, lying flat on the ground of its body at a latitude, longitude and heading. Opening Port
   Veyra loads that town and nothing else. Every body is still in the viewport, as a sphere. *Not one level round the middle of a planet:
   regions are squares in x and z only, so a town and the one opposite it would be in the same square.*
2. **Inside that level, regions work as they were made**, since objects there have no star system above them. A check
   names what stands under the star system instead, in a level that is split.
3. **In the game** a place's level loads whole for now. Streaming it in cells that hang on the body's frame is asked of the engine (**U12**).
4. Cosmos draws the night lights and outline of a city from far away itself.

Orrery does not let a body with a linked level turn. With frames it can. The engine opens linked levels whole.
Its draft [PR 3621](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3621) opens and closes their regions in the editor, by its code
also on a turning body; play is not in it.

## Orbits

### Time

Every system has one clock, held by the server. It runs on the engine's **frame time**, which already stands still while the game is
paused, is the same on every machine and is kept in saved games:

```text
days(t) = days_at_start + (t - started_at) * days_per_second        t = frame time
```

| What happens | What is written |
| --- | --- |
| Speed changed | `days_at_start` = days now, `started_at` = now, the new speed |
| Orbits off | The same, with speed 0. The old speed is remembered for later |
| One body held, or let go, during play | `held_since` or an `offset` of its own, so that it goes on from where it stood |
| The game gives a body another orbit | The new orbit and its start time, sent a little ahead of time and kept in saved games |

A level opens at day 0, however long the game has run by then. Nothing is added up frame by frame. Someone who joins late gets these few numbers and has every body in its right place.

**Turning has its own speed**, as in Orrery. With one clock for both, a planet at one day a second would spin once a second.

`days_per_second` starts at real time (1/86,400) in new systems. Levels made with Orrery keep what they had:

| In an Orrery level | In Cosmos |
| --- | --- |
| `planets_move` | *Orbits* for this level |
| `days_per_second` (1 by default) | The same number |
| `planets_turn`, `turn_hours_per_second` | The same, as *Turning* |
| `orbits_from_system` (new, off in older levels) | The `.starsystem` decides (`orbits_on`, new), and `planets_move` does nothing |

Levels from *Create* have `orbits_from_system` on. A level that turns it off decides for itself.

### Rules

These follow what #2962 had decided for orbits in the engine, before the engine left them to plugins:

1. The pose of a body, its day included, follows from the clock. The orbit is the only thing that writes it, through
   `set_pose`.
2. The place in the level file is the place at day 0.
3. A moon follows its planet's place, never its turning.
4. Bodies do not pull on each other.
5. Only bodies near a player, or large enough in the sky, are worked out each frame. Any other is worked out when asked for.
   A body is left out only while it cannot be more than half a pixel off for anyone; the engine's frame keeps it moving.
6. Whole periods are taken out in whole nanoseconds, so that year 1,000 is as exact as day 1.

**One owner.** Two writers for one pose would break rule 1. The engine leaves orbits to plugins and ships none (**U2**, settled on
2026-12-31), so Cosmos is the only writer. Its solver is behind a small trait, `Solver::state(system, body, time)`, so that a game can
bring another one.

### Standing on something that moves

Physics runs inside the frame of the body, so the 30 km/s of an orbit is not felt. Two things still go wrong:

- **Fast time.** At one day a second the Earth flies at 2.6 million km/s, so no ship can reach it. If turning is as fast, the sun
  strobes. A check warns above 60 times real time when a body one can land on then moves faster than 100 km/s, or its day is
  shorter than 24 minutes.
- **Fast orbits.** The engine's tests cover 29.8 km/s. Bodies close to a star or a black hole are faster. Phase 0 ran the same tests
  at 100 and 300 km/s, and they pass. The check warns above 300 km/s.

## Planets

### From Gaea's rules to voxels

Gaea lets a planet have 32 biomes, each with its own ground shape and layers, and gives each place to the nearest dot on
the climate chart. Pulsar's voxel terrain has one stack of layers for the planet and **at most 16 material rules**, each a
box in height, slope, moisture and temperature. The two do not match. Something has to give:

| Way | Result | Verdict |
| --- | --- | --- |
| **Ask the voxel plugin for a biome table (U3)** | The chart as it is, with a shape for each biome | **Recommended**, as the real answer |
| Turn the chart into boxes | Up to about 8 biomes that show; edges are straight on the chart | **Taken until U3** |
| Cosmos registers its own generator | Full freedom | Works in a game, not in the editor: the list of generators is a `static` in a crate that the editor and a plugin each have a copy of (read in the source, phase 0) |

The boxes are cut from the climates and heights that the planet really has (`planets/world/src/boxes.rs`), so paint and
latitudes count only as far as these tell them apart. Biomes in patches, such as the crust on lava, are rules of their own on top: as
large and as many, but not at the same places. One rule of the 16 is for the rock below, and a biome takes one for each layer that can
be seen.

Until U3, a planet file still holds all its biomes, and the editor shows the result **after** the turn into boxes, never the
ideal one. A check says "3 of 11 biomes are merged with their neighbours on the ground". Files need no change when U3
arrives.

Kept from Gaea: chart, presets, special biomes, *Randomise* with locks, views, *Ground* view, the biome editor, *Take climate
from the orbit*. **Painting is not parity:** it was planned in Gaea (phase 5) and never built. It needs U3 as well, so it comes
after it. The same goes for plants.

### Kinds of planet

Gas and ice giants have no ground. Their planet tab shows bands instead of biomes, and has no *Ground* view. A ship that goes down meets thicker air, then crushing pressure at a depth the designer
sets. Stars burn from a distance the designer sets.

| Kind | Status | Ground |
| --- | --- | --- |
| Barren, rocky, desert, ocean, earthlike, ice, lava, dwarf | In Orrery | Voxel |
| Gas giant, ice giant | In Orrery | None |
| Water world: no land at all | New | Voxel sea floor under a deep sea |
| City planet | New | Voxel, with settlement districts made from the seed near the player and lights from far away |
| Tidally locked ("eyeball") | New, as a way of turning, not as a kind | As its kind |
| Rogue planet | New: a system without a star | As its kind, frozen |

### Reacting to the orbit

What the orbit decides, worked out by `core` with no engine in it:

| From the orbit | Changes | How often |
| --- | --- | --- |
| Mean distance and light of all stars | Mean warmth (light to the power of 1/4) and so which biomes fit | On *Take climate from the orbit*, or always when the designer turns on *Follow the orbit* |
| Distance today, on an oval orbit | Snow line, sea ice, colours. The weather too, since U11 | At most once a game hour |
| Tilt and place in the year | `sun_latitude_deg`: summer and winter | At most once a game hour |
| Turning once an orbit | `one_face`: a hot side, a cold side, a ring of twilight | At load |

**The shape of the ground never changes with the season.** Regrowing voxels each season would cost seconds and would move the
floor under buildings. What changes: snow line, sea ice, leaf colour, wetness, clouds and weather. Biomes react through a
*cover* laid over the ground, not by moving their borders.

The engine docs say "There are no seasons". Its code lets some values change while weather runs, and not others (read, not tried):

- `sun_latitude_deg` can change. That is summer and winter.
- `warmest_c`, the warmth of the upper air and the depth of the air can too ([U11](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3574)): a running weather drifts to the new
  value. So an oval orbit can drive the weather. The other values begin it anew.
- The numbers count only when the climate's kind is *Custom*. Cosmos therefore starts from the engine's Methane, Acid or gas giant
  values and writes them out as Custom.

## Weather

### How it is decided

```text
orbit + star  ->  warmth, season, day      \
planet kind   ->  air, substances, wind     >  ClimateComponent  ->  clouds, wind, rain in the engine
biomes        ->  moisture, loose ground   /                     ->  Cosmos looks, sounds and effects
```

A **weather type** is a line of data: what it needs, what it looks like, what it does. A type happens where its needs are met.
Nobody ticks "sandstorm on" for a place; they make it dry, windy and sandy, and the Weather tab says why a type does or does
not happen. A designer can still forbid a type, make it rarer or stronger, or start one from a script.

### Which types go in

| Type | Needs | Kinds | Made with | Effect in the game |
| --- | --- | --- | --- | --- |
| Clear, high haze | Air | All with air | Sky | None |
| Fair-weather, layered, high ice clouds | Water vapour, −60 °C to the boiling point at that pressure | Earthlike, ocean, water, city | Sky | Light |
| Rain | Clouds, over 0 °C | Earthlike, ocean, water, city | Sky | Wet ground, less grip |
| Thunderstorm | Warm moist air, a planet radius of 4 storm sizes or more for full strength | Same | Sky, lightning | Lightning, gusts |
| Snow, blizzard | Under 0 °C, moisture | Earthlike, ice, dwarf | Sky, cover | Cover, cold, sight |
| Hail | Strong storm, tall cloud | Earthlike, ocean | **Cosmos**, over Particles | Damage |
| Hurricane | Sea over 26 °C, away from the equator | Earthlike, ocean, water | Sky storms, own preset | Landing not advised |
| Fog, sea smoke | Near dew point, little wind | Earthlike, ocean, ice | Fog | Sight |
| Dust storm, dust devils | Loose dry ground, wind | Desert, rocky, barren with thin air | Sky haze, **Cosmos** walls and devils | Sight, solar power, wear |
| Sandstorm | Sand, stronger wind | Desert | Same, denser | Same, damage |
| Methane rain | About −180 °C, thick nitrogen air | Ice ("Titan") | Climate *Methane* | Large slow drops |
| Acid cloud deck, acid rain that dries up in the air | Hot thick air | Lava, rocky ("Venus") | Climate *Acid*, **Cosmos** look | Hull damage inside the deck |
| Ash fall, ember rain | Volcanoes | Lava | **Cosmos** | Sight, heat |
| Rock-vapour cloud and rain | Over about 1,500 °C on the day side | Lava, one face | **Cosmos**, artistic | Deadly |
| Bands, great storm, ammonia lightning | Deep hydrogen air | Gas giant | Climate *GasGiant* | Turbulence, pressure |
| Methane bands, fast jets, dark spots | Deep cold air | Ice giant | Climate *Custom* | Turbulence |
| Twilight ring storms | One face to the star | Any, one face | Climate *OneFace* | Steady wind towards the hot side |
| Geysers, plumes | Ice crust, tides or sun | Ice, dwarf | **Cosmos** | Push, sight |
| Thin frost haze in layers | Very thin air | Dwarf ("Pluto") | Sky | None |
| Aurora | Magnetic field, active star | All with air | **Cosmos** | Light |
| Stellar flare, particle storm | Active star, magnetar or pulsar near | **All, also airless** | **Cosmos** | Radiation, shelter |
| Meteor shower | A belt or a comet's path crossed | **All** | **Cosmos** | Impacts |
| Smog, heat haze | City districts | City | Fog, Sky | Sight |

**What never happens where:** no clouds, rain, wind or sound of wind without air; no water rain under −60 °C or over the boiling
point at that pressure; no blowing dust over a sea; no hurricane on a planet too small for one (the engine gives none when the
radius is less than the storm). Airless bodies get only what comes from space.

**Contested science** (iron rain, rock rain, water worlds, rifts) is marked *Artistic* on its preset, with the source in
[references.md](references.md).

### Biomes

A biome can change its planet's weather, never replace it. *Weather here* has four values: extra moisture, extra dust, how
often types are allowed, and a look (for example, coloured rain in a forest). The default values come from the biome's
place on the chart, so a designer need not open the section at all.

### Limits of the engine, and what a player sees of them

| Limit today | What happens | Answer |
| --- | --- | --- |
| Only one planet has a full sky | From the ground, other planets have air but no clouds | The Cosmos sphere shows clouds as a picture |
| A level has one direction of sunlight | With players on two planets, the server gives one of them the wrong day and night. Two suns count as one | Each player's screen uses the sun of their own planet. The weather on the server needs **U4** |
| A sky does not turn with its planet | At Earth's speed the ground slides 463 m/s under the clouds | **U4**. Until then the fast day is made by moving the sun, and a check says so |
| Haze and wind belong to the viewer | A dust storm seen from orbit is not there | The Cosmos sphere draws it |
| All rain looks like water | Methane, acid and ash look wrong | Cosmos draws its own |

## Settlements

A settlement is a plan laid over the ground: roads, districts, buildings, pads and spots. It is one file, `.settlement`,
placed on a body at a latitude, longitude and heading, as Orrery already does for structures *On the ground*.

| Size | Across | Buildings | Example |
| --- | --- | --- | --- |
| Outpost | to 300 m | to 20 | Pad, dome, mast |
| Base | to 1 km | to 80 | Walls, hangars |
| Settlement | to 3 km | to 400 | A few streets |
| City | to 12 km | to 5,000, most from generation | Districts |

### The tab

Same frame as the System tab. Left: presets (*Pads and transport, Homes, Industry, Defence, Spots, Whole places*) and the list.
Middle: the plan of the real ground, *Top* with height lines or *Tilted* with heights, as in Orrery, or *Ground* at eye height, as in
Gaea. Right: inspector. Below:
problems.

| Tool | Key | What it does |
| --- | --- | --- |
| Select | V | Move; turn with Q and E. Snaps to the grid |
| Road | R | Click points. The road bends round slopes that are too steep |
| District | D | Draw an outline; pick a use, how dense and how high |
| Building | B | Place one after another |
| Generate | G | Fills districts from the seed. Locked districts and buildings you touched stay |
| Level ground | L | Flattens under the selection, with a soft edge |

**Checks**, each with a fix: a building on a slope or in the sea; a road too steep; a pad under something; no way from a pad to
a door; no player spot; too many things for the budget; ground that must be moved by more than 20 m. Generated buildings that were touched are checked like placed ones; the way to a door only once they
have left their district.

### On a round, moving, voxel planet

- The plan is flat and the planet is not. Each thing stands on the ground below it with its own up. From the middle of a
  12 km city to its edge the ground drops 3 m on a planet as large as Earth, and 15 m on one of 1,200 km radius, so one flat piece
  would hang in the air.
- **Levelled ground has no finished answer yet.** The voxel plugin changes ground in two ways: by its rules, which cannot say "flat, here",
  and by digging, which is kept in the level and set aside when the planet's size changes. **U10** in the list asks for ground stamps at a
  given place. Until then Cosmos digs: the server does it once when the ground first appears, from the settlement file, and again
  when the file or the planet changed. If the trial in phase 0 shows that this is too slow, a settlement stands on foundations and
  the tool is left out.
- Everything hangs on the body's frame and in its streaming cells. Nothing is a loose object in space.
- Buildings are prefabs. Cosmos ships plain ones, made for it. A project adds its own with *Save as preset*.
- Generated buildings that nobody touched are not saved one by one: seed and rules are. A building that was moved, turned or locked is
  written down whole, with its size, so nothing changes it later.
- A district is a grid of plots that moves only with the whole district (`grid`), and each plot draws its own numbers from the seed, the district and its place. So a
  district that grows or a road that moves changes only what is there. `density` is the share of plots that are built on. Fronts look to a
  road within 60 m. Nothing is built on roads, pads, spots, slopes or in the sea, and where districts overlap the first one has the ground.
- What is locked is not moved, turned or deleted, and the lock of a district holds its buildings too. A locked building goes along when
  its district is moved, turned or deleted. A copy of a building is one that
  was placed by hand. A district that is turned keeps straight plots, so its untouched buildings are made again.
- *Generate* gives the settlement another seed. A locked district remembers the one it was filled from.
- From far away: night lights, and an outline of the district. People use the NPCs plugin, roads the Splines plugin.

## Objects in space

Stars are never voxels. All of these are rows of data plus a drawing in `systems/component/src/draw/`. Orrery already has presets for a white dwarf, a
neutron star, a black hole and a nebula patch, but in the level they are plain coloured balls and glows. Cosmos gives them their look.

| Object | In the file | Looks | Effects that a game can use | Phase |
| --- | --- | --- | --- | --- |
| Stars O to M, giants, dwarfs | Star | Surface, corona, flares | Heat, light | 2 |
| White dwarf | Star, `remnant` | Small, blinding | Heat, strong pull | 6 |
| Neutron star, **pulsar** | Star, `remnant` | Two beams that sweep; 0.03 to 10 s a turn, slowed when it would flash (see below) | Radiation in the beam | 6 |
| **Magnetar** | Star, `remnant` | Field lines, bursts | Electronics fail, flares | 6 |
| **Black hole / singularity** | Star, `remnant` | Bent light, disc, shadow | Pull, time effects by script, an edge of no return | 6 |
| **Nebula** | Cloud | Emission, reflection, dark, planetary, remnant | Sensors, sight, damage | 6 |
| **Cosmic rift** | New kind `rift`; fiction | A tear with depth | Hazard; can be a jump point | 6 |
| Quasar core, protostar disc | Star, field | Preset | As above | Later |

- A *singularity* is what lies inside a black hole, and it cannot be seen. In Cosmos it is a preset of the black hole without a
  disc.
- Bent light: one full-screen step for the nearest black hole only, on the non-spinning solution, which is known to run in real
  time. Far ones are a picture.
- **Flashing:** a pulsar at 30 turns a second would flash far over the 3 times a second that accessibility rules allow. The look is
  held under 3 and blended; the true period is in the data.
- A nebula is drawn at a quarter of the resolution and is part of the background unless the player is inside it.

## Megastructures

| Structure | Size | Shown as | Can you stand on it? |
| --- | --- | --- | --- |
| **Dyson swarm** (also ring, bubble, shell) | About 1 AU | Panels drawn as instances, thinning with distance; dims the star for every planet behind it | On a panel you place by hand |
| **Ringworld** | 1 AU radius, about 1.6 million km wide | A band with land painted from the same rules; walls; shadow squares | Yes, on patches |
| **Orbital** | 1.85 million km radius | The same, smaller | Yes, on patches |
| Bishop ring, O'Neill cylinder, Stanford torus | 1 to 1,000 km | Mesh | Yes, on meshes. The ground curves too much for a flat patch |
| **Worldship, generation ark** | 1 to 60 km | Mesh hull, `PhysicsGridComponent` for each deck | Yes, inside |
| Space elevator | To the height where a day equals an orbit | Cable with a cabin | At the ends |

- **A patch** is a flat voxel plane with its own frame, placed where players may land. On a ringworld a plane 13,000 km wide is off
  by 140 m at its edge, so patches are easy there. On an orbital a patch is at most 200 km wide (off by 2.7 m).
- Between patches the band is only a picture. A player who walks to the edge of a patch meets a sea or a wall that the preset puts
  there. This is a real limit, and the inspector says so.
- **Spin, size and weight belong together.** With 1 g and a 24 h day, an orbital must have a radius of 1.85 million km. The inspector
  lets a designer lock two and works out the third.
- A solid Dyson shell and a free ringworld would not hold together in reality. The presets say so and do not mind.
- A space elevator needs a height that some planets do not have. The check offers a slower or faster day.

## Jump points

Last, as asked. Orrery's jump points, connections, locks, tunnels and galaxy file are parity and work from phase 1 on. The last
phase adds looks, each a preset with pictures in [references.md](references.md):

| Look | Idea |
| --- | --- |
| Gate | A built ring with a surface that breaks open |
| Lane | A chain of rings that hurls ships along |
| Natural point | A shimmer that must be found and lined up with |
| Tunnel to fly | A course with walls; leave it and you are thrown out |
| Sphere | A wormhole that shows the other system on its surface |
| Rift | Unsteady; opens at times, or moves |
| Drive | No point at all: the ship opens its own |

## Multiplayer and sharing

| Case | How | State of the engine |
| --- | --- | --- |
| One player | The same code with a local server | Works |
| Game, one server | The server holds the clock and the weather. Clients work out poses for drawing from the numbers of the clock; the engine's own pose decides in a dispute | Frames are sent today; Cosmos adds the clock |
| Game, many servers | The zones file names a body's frame. One server moves it; several may `share` its ground | In `main` and in the docs. Zones that change with load cannot have frames, and the body needs a `ReplicationComponent` |
| Players on different planets | Each has their own sun and sky | Weather on the server needs **U4** |
| Shared editing of the level | Pulsar's | Works. Play is refused in a session |
| Shared editing of `.starsystem`, `.planet`, `.settlement` | Edits go through `collab` | Possible with `ui::collab::share_model` (**U7**); done in phase 8. Until then one person at a time has the file, and others see who |

**Not in the first version:** two people changing one planet at the same moment. The notes ask for it, so it has its own phase and
its own engine change, and is not promised earlier.

## Tools for assistants (MCP)

Pulsar's editor runs a server for the Model Context Protocol. An assistant in the editor's chat, or one outside such as Claude
Code, calls named tools through it. Cosmos adds its own, so that "make me a cold moon with geysers and an outpost on it" can be
done without a mouse, **by the same edits, with the same limits and undo as by hand**.

### What there is already

Orrery brought 13 tools and Gaea 3. They came along with the code; none has been called from Cosmos in the editor yet.

| Today | Does | Offered through |
| --- | --- | --- |
| `orrery_list_bodies`, `_add_body`, `_edit_body`, `_delete_body`, `_check`, `_save` | Bodies of an open system | The tab (`ai_tools`) |
| `orrery_build_here` | A place on a body, with a level of its own that is split into regions | The tab |
| `orrery_list_presets`, `_save_preset` | Presets | The tab |
| `orrery_list_connections`, `_link_jump`, `_unlink_jump`, `_list_places`, `_set_place` | Jumps and the galaxy | The tab |
| `planet_describe`, `planet_create`, `planet_set_climate` | Planet files | `McpToolRegistration` |
| `orrery_probe` | Clicks and types anywhere in the editor | For trying the plugin only |

What is wrong with that: the names say Orrery; a system must be opened by hand first; a system cannot be made; a planet's biomes, checks
and saving have no tool; nothing knows weather, seasons, orbits or settlements; and most do not say whether they change anything, so
the engine guesses from the name.

### Decisions

| Choice | Taken | Instead of | Because |
| --- | --- | --- | --- |
| How tools are offered | All as `McpToolRegistration`, from the root crate | The tab's `ai_tools` | It says what a call may change, works without a tab, and also reaches the engine's command line (`pulsar planet_describe ...`). The chat panel shows both kinds |
| Names | The kind of file first: `starsystem_`, `planet_`, `biome_`, `settlement_`; `cosmos_` for what covers all | `orrery_` | The engine's rule. Renamed **once, before the first release**; after that a name, its arguments and its answers only grow. The three `planet_` tools stay as they are, for other plugins call them |
| How many | Few tools that take fields by key | One tool for each value | Every request of a chat carries the whole list. The table of fields already has names, units and limits, so a new field needs no new tool |
| Which file | `path` in every call | "The open tab" | Two files can be open, or none |
| Whole files | The engine's `asset_*` tools, through one `AssetFormat` for each file type (Pulsar-Native issue 3736) | Tools of Cosmos to describe, read, check and save | One way for all plugins. It keeps a call inside the project, notices a file that changed meanwhile, and keeps fields it does not know |
| Saving | Saved with every change, as `asset_write` does. In an open tab it is one step to undo | A call of its own | What the engine's tools do. A tab with unsaved changes is left alone, and **a change to a closed file cannot be undone** |

### Who builds what

Agreed on 31 December 2026 with the work on the engine's tools. **Not in the engine's `main` yet**, so nothing in Cosmos may need it there
before it is.

| Part | Where |
| --- | --- |
| `asset_list_types`, `asset_describe_type`, `asset_read`, `asset_write`, `create_file_of_type` | The engine |
| An `AssetFormat` with an `AssetEditor` for `.starsystem`, `.planet` and `.biome` | Cosmos |
| What a file format cannot say: steps on named things, fixes, *Generate*, *Randomise*, weather, seasons, places | Cosmos, as `McpToolRegistration` |

- **How a tool of Cosmos writes.** It calls `asset_read`, works out the new contents with the rules in `assist`, and gives them to `asset_write`
  with the revision, all through `pulsar_mcp`'s `call`. It never calls `EditsAsset::replace_asset` itself: that checks no revision and no unsaved
  changes, and does not wait for the save. From the code this works in a plugin library. *Not tried.*
- **Ids.** What a new file begins with is the same for every file of its type, so no id may be in it. A biome has none. A planet
  gets one when it is begun, which is a change like any other. A system gets one when it is **opened**, before anything is saved, so the tab holds
  something else than the file while it counts as saved, and `asset_read` would refuse it. Either new files begin with the engine's
  `NEW_ID_PLACEHOLDER`, or the tab tells its contents without that id until the first save and keeps the same one from then on. Older files
  without an id need the second in any case.
- **What stops a write.** Only what ruins a file: a body with no parent, a loop, half a pair, a value that makes no sense, two biomes in one
  slot. And only when the change brings it, so that a file with several mistakes can be put right one after the other. All else is a warning:
  missing files, words Cosmos does not know, numbers out of range, a fifth ground layer. The descriptions and checks are `layout.rs` in
  `systems/design` and `planets/design`, without the engine.
- **First thing to try**: that the three types show up in `asset_list_types` when Cosmos is in a project's `extensions/`. The contract has only
  run with plugins that are linked into the editor.

### The tools

R reads. W changes a file, one step to undo when it is open. **D** writes over a file, so a client may ask first. The number is the phase it
comes in; those with 1 follow once phase 1 runs in the editor, before the first release, and do not hold phase 1 up.

| Tool | Does | | Phase |
| --- | --- | --- | --- |
| `cosmos_state` | The files of the project by kind, which are open or not saved, and how many problems each has. The first call to make | R | 1 |
| `cosmos_undo` | Undoes or redoes steps in one file | W | 1 |
| `cosmos_check`, `cosmos_fix` | Problems of a file, worst first, with the key and the body or biome of each; and the fix of one. `asset_read` also tells of problems, but not which can be fixed | R, W | 1 |
| `cosmos_picture` | A picture of a system's map, a planet's globe or flat map, or a settlement's plan, up to 1024 pixels | R | 1 |
| `starsystem_create` | A new file from a starting point. Never over another | W | 1 |
| `starsystem_describe` | The system, all bodies in short, or one with all its fields | R | 1 |
| `starsystem_edit` | A list of steps: add, change, move to another parent, delete. All of them or none | W | 1 |
| `starsystem_generate` | Planets and moons from a seed. What is locked stays | W | 1 |
| `starsystem_presets`, `starsystem_save_preset` | As today | R, W | 1 |
| `starsystem_connections`, `starsystem_link`, `starsystem_unlink` | As today | R, W, W | 1 |
| `starsystem_places`, `starsystem_set_place` | As today | R, W | 1 |
| `starsystem_where` | Place, speed and distance of bodies at a time, and seen from another body | R | 2 |
| `starsystem_in_level` | Puts a system in the open level, switches *Orbits* on or off, sets scale and time | W | 2 |
| `planet_describe`, `planet_create`, `planet_set_climate` | As today. `planet_describe` later adds what the phases bring | R, W, W | 1 |
| `planet_edit` | A list of steps: fields of the planet or a biome; add, copy or remove a biome; lock | W | 1 |
| `planet_randomise` | With a seed. What is locked stays | W | 1 |
| `planet_at` | Height, biome, warmth and moisture at up to 100 places, by latitude and longitude. `planet_describe` tells the heights of 10,000 | R | 1 |
| `planet_weather` | Every type of weather: how strong and how often, or **what is missing for it** | R | 4 |
| `planet_set_weather` | Forbids a type, or makes it rarer or stronger. What cannot happen is refused with the reasons | W | 4 |
| `planet_season` | For a planet in a system, at a time: season, height of the sun, length of the year, how much warmer than usual | R | 4 |
| `settlement_create`, `settlement_describe`, `settlement_edit` | Roads, districts, buildings, pads and spots by exact numbers, as steps | W, R, W | 5 |
| `settlement_generate` | Fills districts from the seed. What is locked or touched stays | W | 5 |
| `settlement_place` | Puts it on a body at a latitude, longitude and heading | W | 5 |

Exotic objects, megastructures and jump looks (phases 6, 7, 9) need **no tools of their own**: they are presets and fields. Cosmos has no
tool to press *Play*, take a picture of the viewport or build: the engine has those.

### How they behave

- **A change is a list of steps and one undo.** If one step is wrong, nothing changes, and the answer names the step, the key and the limit.
- **An answer says what became of it**: the changed things as they are now, and the problems that this change brought.
- **Numbers past a limit are refused**, with the limit. By hand they stop at it, where one sees that.
- **Units are in the name or in the text**: `mean_c`, `radius_km`, `"1.2 AU"`, `"*1.5"`. The answer uses the same keys as the question.
- **Ids or names.** A name that two bodies have is refused, with both ids.
- **Short.** An answer stays below 20 KB. A longer list comes in parts, with `next` to go on from.
- **Mistakes help.** Not "invalid argument", but "There is no body 'Vyera'. Did you mean 'Veyra'?".
- **Time.** A call waits at most 10 s for the editor and 30 s for the disk. What takes longer, such as generating a city, runs as a
  task of the editor; the answer has its id, and the call asked again tells how far it is.
- **The threads.** Calls come in on a thread of the server. Files are read there. Only the edit itself goes to the thread that draws.

What an assistant must not be able to do:

- Reach outside the project: every path is checked after `..` and links are resolved.
- Lose work: nothing deletes a file, `_create` never writes over one, and unsaved changes are never thrown away.
- Go past a lock, as by hand: a locked body cannot be changed or deleted, and *Generate* and *Randomise* leave locked things alone.
  Unlocking is a change of its own that shows in the answer.
- Change what someone else is editing: in a shared session (phase 8) a tool goes through the same shared edits, and undoes only its own.
- Take orders from a file. Names and notes in files are given back as data, in fields of their own, never as part of a sentence.
- Use `orrery_probe`. It can click on anything in the editor, so it is behind a feature `probe` that is off, and is **not in a release**.

### An example

"Give Halcyon a cold moon round Veyra, with geysers." The assistant calls:

```jsonc
cosmos_state       {}                                       // finds assets/halcyon.starsystem
planet_create      { "path": "assets/planets/Nim.planet", "start": "ice", "radius_km": 900 }
starsystem_edit    { "path": "assets/halcyon.starsystem", "steps": [
                       { "add": "Icy moon", "around": "Veyra", "values": { "name": "Nim" } },
                       { "change": "Nim", "values": { "planet": "assets/planets/Nim.planet" } } ] }
planet_weather     { "path": "assets/planets/Nim.planet", "system": "assets/halcyon.starsystem", "body": "Nim" }
// -> { "geysers": { "missing": ["ice over something warmer"] }, ... }
planet_edit        { "path": "assets/planets/Nim.planet", "steps": [{ "set": { "ice_over_water": 80 } }] }
cosmos_check       { "path": "assets/halcyon.starsystem" }
cosmos_picture     { "path": "assets/planets/Nim.planet" }  // and shows it
```

This shows the shape; the exact keys come from the tables of fields. Steps take numbers as the inspector shows them, such as 80 %; the file itself holds 0.8.
Without them no assistant and no designer can ask for geysers or ash, so phase 4 adds them.

### How it is built

What a tool asks and changes is worked out in the `design` crates, on JSON, with no engine: `assist` is there for systems and planets, and
settlements get the same. The `editor` crates find the file or the tab, and the root crate registers. So nearly everything can be
tested without an editor.

**Tests.** Each tool: one good call, one wrong one that changes nothing, and one undo that brings back the same file. Every schema is valid
JSON and has a description for each argument. No two tools share a name. A list of names, arguments and answers is kept as a test, so that a change
to the promise is seen. The full list of definitions stays below 40 KB.

**Done when** an assistant that has seen only the descriptions makes workflows 1, 2 and 6 in a running editor, each in three tries out of
three; from phase 5 on also 3 and 5.

## Speed

| PC | Aim | Where it comes from |
| --- | --- | --- |
| **RTX 2060 6 GB, 6 cores, 16 GB, SSD** (mid-range of 2020) | 1080p, **30 frames a second**, scenery on low | The weakest PC chosen for the engine in #2854 |
| RTX 3060 | 1080p, 60 frames a second, medium | This spec |
| GTX 1660 | Try it, promise nothing | "Aim lower if we can" |

**Nothing has been measured on an RTX 2060**; #2854 still has that to do. The nearest numbers are from an RTX 3060 at 1280 x 720: the
planets world uses up to 1.7 GB of main memory, not video memory, and loads in 5 s.

| Part of a frame of 16.6 ms on the RTX 3060, standing on a planet | GPU | CPU, main thread |
| --- | --- | --- |
| Voxel ground | 5.0 ms | 1.0 ms |
| Sky, clouds, weather | 3.0 ms | 0.5 ms |
| Settlement in view | 2.5 ms | 1.0 ms |
| Cosmos: bodies, rings, nebula, effects | 1.5 ms | 0.5 ms |
| The rest of the engine and the game | 4.0 ms | the remainder |

| Other budget | Value |
| --- | --- |
| Video memory on 6 GB: voxels / settlement / Cosmos | 1.5 / 1.0 / 0.25 GB |
| The same frame on the RTX 2060 | 33 ms, on low |
| 500 bodies worked out | 0.2 ms |
| Longest frame during a landing | 50 ms (RTX 3060), 100 ms (RTX 2060) |
| An edit until the map or globe shows it | 1 frame / 100 ms |
| Editor viewport with a full system, nothing selected | 60 frames a second |

Voxels take 2 GB by default. Cosmos sets 1.5 on 6 GB cards. Quality has three steps (Low, Medium, High) that change only drawing;
a planet has the same ground on every machine. The Forward renderer does not draw voxels, so Cosmos needs the deferred one and a
check says so.

## Parity with the originals

| Orrery | In Cosmos | Gaea | In Cosmos |
| --- | --- | --- | --- |
| Map, True scale, Spread out, Top, Tilted | Same | Starting points, *Randomise*, locks | Same |
| Presets, own presets, custom bodies | Same, more groups | Climate chart, special biomes | Same (limits until U3) |
| Outliner, inspector, own values | Same | Globe, flat map, views | Same, plus clouds |
| Snap, Fill, Generate, Measure, Overlays | Same | Ground view | Pulsar voxel ground |
| Time bar, dates | Same, plus *Orbits* | Biome presets and editor | Same, plus *Weather here* |
| Checks and fixes | Same, more checks | Put in the level | Makes a voxel planet |
| Structures, on the ground too | Same, plus settlements | Gaea's own terrain | **Dropped on purpose** |
| Connections, galaxy, jump tunnels | Same | Painting, plants | Never built. After U3 |
| Tools for assistants | Same, [for all files](#tools-for-assistants-mcp), under new names | Queries for biome and height | Same questions, voxel answers |

Smaller things, so that none gets lost:

| Orrery | In Cosmos |
| --- | --- |
| *Easy To See In Editor*, *Origin body* | Same |
| *Star light*, *Light strength*, *Night light* | Same. The sun of a planet with weather is the level's directional light |
| *Planets Turn* | Same, as *Turning* |
| *Calm Jumps*, *Jump Quality* | Same. *Calm* covers pulsars, lightning and rifts too |
| Levels, classes, models and materials on a body; *Only shown within* | Same |
| *Intended*, with a reason, on a warning | Same, for every file |
| Recovery copy; *keep mine* or *load theirs* | Same, for every file |
| Blueprint nodes and jump events | Same names |
| All keys and mouse actions, handles, several selected, pairs, new parent | Same |

The mockup leaves some of these out and says which. That is the mockup, not the plan.

Parity is checked with the originals' own samples and tests: each sample opens in Cosmos, saves without a change, and gives the
same places to the last digit.

**Both installed at once:** the class name `StarSystemComponent` would exist twice. A plugin cannot stop itself, so Cosmos puts an error in
the Problems panel that says which one to turn off. A level that used Gaea's terrain gets a converter; the ground will differ, and buildings placed on it
must be set down again.

## Files

| File | Change |
| --- | --- |
| `.starsystem` | `distance_scale` and `size_scale` are there already. New, optional: `orbits_on`, `remnant`, kind `rift`, structure `megastructure`, `settlement` on a structure |
| `.planet` | New, optional: `weather` (forbidden types, how often, how strong; **done**), `ice_over_water` and `volcanoes` (**done**; without them 0 and 5 %, whatever the type of the planet, so planets made earlier have to be set by hand for geysers and ash), `follow_orbit`, kinds `water_world` and `city` |
| `.biome` | New, optional: `weather_here` |
| `.settlement` | New |
| `.galaxy`, `.bodypreset` | None |

New fields have defaults. When a meaning changes, the format number goes up and an old file stays as a test. A file from a newer
Cosmos opens read-only rather than losing what it does not know.

```jsonc
// port_veyra.settlement
{
  "format": 1, "id": "port-veyra", "name": "Port Veyra", "seed": 4711,
  "roads":     [{ "id": 1, "width": 8, "points": [[-180, 0], [0, 0], [140, 60]] }],
  "districts": [{ "id": 2, "use": "homes", "density": 0.6, "storeys": [1, 4], "outline": [[20, 10], [150, 80], [90, 190]] }],
  "things":    [{ "id": 3, "preset": "pad_medium", "at": [-220, 40], "turn": 90, "locked": true }],
  "kept":      [{ "from": "2:44:60", "preset": "house", "size": [14.4, 10.6, 6.4], "at": [48, 61], "turn": 15, "locked": true }],
  "gone":      ["2:66:80"]   // generated buildings that were deleted
}
```

Points are metres from the middle: right, then forward. A turn is in degrees to the right. A thing may have a `size` of its own, and a
district may be `locked`. The place of the settlement (body, latitude, longitude, heading) is in the `.starsystem`. What the numbers of
the checks are is in `settlements/core/src/checks.rs`: 2 m of fall under a building, 15 % for a road, 30 m to walk.

## How it is built

```text
Plugin_Cosmos/
  pulsar-package.toml  what `pulsar add` reads; names the folder below
  docs/                this spec and the guide
  Ref/                 the originals. In .gitignore, never committed

Plugin_Cosmos/cosmos/
  pulsar-plugin.toml   id headclot.cosmos
  src/                 registers everything; nothing else does
  systems/
    core/              the file, orbits, time, light                 no engine, no UI
    design/            edits, checks, fields, generation             no engine, no UI
    component/         components, sync, clock, jumps, their drawing   what games link
    editor/            the System and Galaxy tabs                    editor only
  planets/
    world/             the file, recipe, climate, biomes, heights    no engine, no UI
    design/            edits, checks, chart, presets                 no engine, no UI
    api/ component/ feature/   the tile ground, until phase 3        what games link
    editor/            the Planet tab                                editor only
  settlements/
    core/              the file, plain things, checks, generation   no engine, no UI
    design/            edits and undo                              no engine, no UI
```

The first plan had one `core`, `design`, `game`, `render` and `editor` for everything. The two sides stay apart instead: that is
how the originals are cut, so their tests came along unchanged. What both need, such as climate from the orbit, gets a crate of its own
when the first feature needs it. The first release (after phase 3) is what people install with `pulsar add`.

| Part of the originals | Fate |
| --- | --- |
| Orrery `core`, `design`, `editor`, presets, samples, 7 languages | Moved in, with their tests. `random.rs` and `libm` rules stay |
| Orrery `component` | Moved in; places now go through `set_pose` |
| Gaea `design` (rules, chart, presets), `editor` | Moved in; the ground preview is replaced |
| Gaea `world`: the reader and writer of files, recipe, climate, biomes, heights | Moved into `design`, with their tests. `design` and `editor` cannot do without them |
| Gaea `world`: tiles, meshes, selection; `feature`; `component` | Moved in for now: the globe of the Planet tab draws through them. They leave in phase 3, with their tests, when voxels are the ground |

Both originals are MPL 2.0, as Cosmos is. Files that move keep their notices.

**Delivery.** The person installing it must allow the plugin in the Extensions window or with `pulsar allow`. *Build for the editor* needs
the source checkout the editor was built from, so someone with only an installed editor cannot use the Cosmos editor. The README says
this first.

### Engine plugins used

The notes ask which are missing. **None that exists is missing: every plugin Cosmos needs is already built in.** What is missing does not
exist anywhere in the organisation.

| | Plugins |
| --- | --- |
| Required | Voxel, Sky, Lights, Meshes, Physics |
| Used when there | Water, Fluids, Fog, Particles, Loose ground, Foliage, Materials, Post, Splines, Geometry, NPCs, Audio, Portals, Decals, View icons, Character, Vehicles |
| **Missing, made in Cosmos** | Orbits, settlements, stars and remnants, nebulae, megastructures, jump looks, ash, acid, hail, dust walls, aurora, flares |

Without an optional plugin the feature is off and a check says which plugin it needs.

### Engine changes Cosmos needs

| | Change | Blocks | Without it |
| --- | --- | --- | --- |
| **U1** ([#3530](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3530)) | A project plugin may have editor tools: dependencies only the `editor` feature reaches are ignored in the game build | **The whole editor** | **Merged** ([PR 3690](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3690)) |
| **U2** ([#3531](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3531)) | The engine's orbit plugin accepts an outside solver, or agrees on one writer | Nothing | **Settled**: the engine leaves orbits to plugins and ships none |
| **U3** ([#3532](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3532)) | Voxel terrain takes a table of biomes (up to 32), each with a shape | Full Gaea parity, painting | About 8 biomes that show |
| **U4** ([#3533](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3533)) | A sun direction for each climate and sky, and skies that turn with their body | Right weather for players on two planets; two suns | A climate can name its star ([PR 3602](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3602)). Turning skies are open |
| **U5** ([#3534](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3534)) | Weather that advances in the editor viewport | "Real time in the viewport" for weather | **Merged** ([PR 3580](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3580)) |
| **U6** ([#3535](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3535)) | Voxel start spread over frames | Smooth first landing | Start it with the level |
| **U7** (already there) | `collab` takes documents of project plugins: any editor of a plugin can share its document with `ui::collab::share_model`, as 13 engine plugins do | Two people in one file | Our own work in phase 8 |
| **U8** ([#2845](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/2845), [#2962](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/2962)) | Far stand-ins for streamed content | Cities from orbit | **Merged** as merged squares ([PR 3758](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3758)), for streamed levels. A linked level is loaded whole, so Cosmos still draws lights and outlines |
| **U9** ([#3536](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3536)) | Looks for each substance (rain, snow, lightning) | Methane, acid | Cosmos draws them. What rains can be asked ([PR 3589](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3589)) |
| **U10** ([#3537](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3537)) | Ground stamps: "flat here, this high, this wide", from a file and not kept as digging | A clean *Level ground* | Digging by the server, or foundations |
| **U11** ([#3538](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3538)) | `warmest_c` may change while weather runs | Weather that follows an oval orbit | **Merged** ([PR 3574](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/pull/3574)) |
| **U12** ([#3539](https://github.com/Far-Beyond-Pulsar/Pulsar-Native/issues/3539)) | Regions inside a level that is linked to a frame: in the editor (draft PR 3621) and in play (open) | Opening part of a planet | A planet's content opens whole |

## Phases

Each phase ends with something a designer can use. In each one, "done" includes: works with one server and two clients, undo works, and it
stays in the budget on an RTX 3060 **and on a real 6 GB card**. The second needs a PC that nobody has offered yet.

| # | Phase | Needs | Done when |
| --- | --- | --- | --- |
| **0** | **Gate and trials** | | U1 is merged (done). Seven trials have an answer: voxels added during play (longest frame); `sun_latitude_deg` and `warmest_c` changed while weather runs; own generator; ground levelled from a file by digging; regions inside a linked level; a frame at 100 km/s; 6 GB of video memory |
| 1 | One plugin | U1 (done) | Orrery's and Gaea's samples open and save unchanged. The tests of Orrery and of Gaea's `design`, `editor` and moved parts of `world` pass. The tabs look as they did |
| 2 | Real size and orbits, **level regions first** | U12 for regions in a linked level | What is built on one body opens and closes by region, also while the body turns; Halcyon at 1:1 in the level; *Orbits* on and off, in the editor and in play; an old Orrery level moves as before; a late joiner sees every body that is worked out within 0.1 m, the others within half a pixel; stars drawn |
| 3 | Voxel planets and landing | Trial or U6 | Space to walking on Veyra without a cut and within the longest frame; the sphere matches the ground at 1,000 directions |
| 4 | Weather and seasons | U4 for players on different planets | Each planet kind has its types from the table; the Weather tab says why; winter shows from orbit; no type where it cannot be |
| 5 | Settlements | Trial or U10 | Workflow 3 in 3 minutes and 5 in 5 minutes by two of three designers; a city in budget |
| 6 | Exotic objects | | Pulsar, magnetar, black hole, nebula, rift; one black hole in 1.5 ms at 1080p |
| 7 | Megastructures | | Land on a ringworld patch, an orbital patch and inside a worldship |
| 8 | Shared editing | U1 (done) | Two people in one system and one settlement, neither losing work |
| 9 | Jump looks | | The seven looks, each with a picture in the references |

**The smallest Cosmos worth releasing is phases 0 to 3.** Phases 4 and 5 are what sets it apart. 6 to 9 can change order, except that
jumps are last by request.

## Risks

| Risk | Chance | Harm | What we do |
| --- | --- | --- | --- |
| The first landing stutters | Low (41 ms measured) | The main promise breaks | Trial in phase 0; start voxels early; U6 |
| Another plugin moves the same bodies | Low | Two writers | One solver behind a trait; the Problems panel names Orrery and Gaea when they are on |
| 6 GB of video memory is not enough | Medium | Misses the target PC | Two voxel bodies at most; lower voxel budget; measure early |
| Biomes look poorer than in Gaea | High until U3 | "Not parity" | Say so in the editor; U3 |
| An assistant changes more than was meant | Medium | Lost work | One undo for each call, saving apart, locks hold, nothing deletes files |
| It is too much for one plugin | High | Nothing is finished | Release after phase 3; each later phase stands alone |

## Not in Cosmos

- Gravity between bodies, or orbits that decay.
- Flying ships: a game or a vehicle plugin does that. Cosmos gives pull, air density and frames.
- Caves by hand, economy, quests.
- A galaxy to fly through without jumps.
- Digging as an editor tool; the voxel plugin has it.

## Questions

The recommended answer comes first.

1. ~~How do we get past the gate?~~ Answered: the engine allows editor tools in project plugins (U1).
2. **Is a smaller number of visible biomes fine until U3?** Yes, with the check that says so. Otherwise U3 moves into phase 0.
3. **Who has an RTX 2060 to measure on?** The engine chose it as its weakest PC. Until one is measured, every number about speed is a hope.
4. **Do new systems move by default?** Yes, in real time. Orrery's did not.
5. ~~If U1 is refused, do we stop?~~ It was merged.
6. **Release after phase 3?** Yes.
7. **May the `orrery_` tools get new names before the first release?** Yes. Later it would break what people have set up.
