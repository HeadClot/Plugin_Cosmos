# A short guide

Your first solar system, in a level, with a planet of its own. Install Cosmos first: see the [README](../README.md#install).

Nothing here is final. Every step can be undone with **Ctrl+Z**.

## 1. Make a system and play it

1. In the level editor open **Create** and choose **Solar System**. The system is put in the level and its map opens.
2. Under **Pick a starting point**, click a few pictures: *Quiet family*, *Twin suns*, *Ringed giant* or *Surprise me*. Then press
   **Keep this one**.
3. Press **Show in the level**, and then *Play*. The planets move: one day goes by in a second.

Planets look large and close together while you edit, so that you can find them. That is *Easy To See In Editor* on the solar system
in the level. The game always has the real sizes and places.

**To stop the planets while you build,** turn off *Orbits* above the map. In a level made with Orrery, turn off *Planets Move* on the
solar system in the level instead.

## 2. Change it

On the map:

| To | Do |
| --- | --- |
| Add a planet, moon or station | Drag it in from the presets on the left |
| Move a body or change its orbit | Drag the body, or the handles of its orbit |
| See sizes and distances as they are, or spread out | **1**, **2** |
| Fly to what is selected, see everything | **F**, **Home** |
| Let time run | **Space**. This never changes the file |
| Make a whole system from a number | **G**. What you locked with **L** stays |
| Measure the way between two bodies | **M** |

Select a body, and the inspector on the right offers simple choices: how it looks, how large it is, how warm, how many moons. All
numbers are under **Advanced: exact numbers**. You can type units, such as `1.5 AU`.

**Problems** says in plain words what does not work, such as a moon that its planet could not hold. Many have a button that puts it
right. Nothing stops you from saving.

## 3. Give a planet its own ground

1. Select the planet on the map, open **My own look** in the inspector and press **New planet**. It makes a planet file that suits the body.
2. Press **Edit planet**. The Planet tab opens.
3. Drag the dots on the **climate chart**. Each is a biome, and it grows where the planet is that warm and that wet.
4. Drag to turn the globe, scroll to come closer, and double-click to land. A single click tells what grows there and why.
5. **Randomise** makes variations. What you lock stays.

You see the ground, but nobody can stand on it yet. That comes with voxel planets.

## 4. If something is wrong

| What you see | What helps |
| --- | --- |
| No Cosmos tabs | In the Extensions window allow the project's plugins and press **Build for the editor**. It needs the source checkout your editor was built from |
| A finding that names Orrery or Gaea | Turn both off. Cosmos has the same classes and file types |
| Ships cannot catch up with a planet | Lower *Days Per Second* on the solar system in the level |
| The editor closed before you saved | Open the system again and press **Restore it** |

The sample systems are in `systems/samples/`. Copy one into your project's `assets/` to open it. *Halcyon* shows the most.
