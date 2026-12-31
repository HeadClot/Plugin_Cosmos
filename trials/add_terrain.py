"""Gives a copy of the voxel plugin's `voxel_editor_harness` one more step,
`add:<planet>`: a planet that comes into a level while it is played. The call and
each of the next frames are timed. For the trial "add voxel terrain during play".

    python add_terrain.py <voxel_editor_harness.rs> <the copy>
"""
import sys

STEP = '''            "add" => {
                use voxel_component::presets::{VoxelWorldPreset, add_planet};
                let name = parts.get(1).copied().unwrap_or("moon");
                let preset = VoxelWorldPreset::ALL
                    .into_iter()
                    .find(|preset| format!("{preset:?}").eq_ignore_ascii_case(name))
                    .unwrap_or_else(|| panic!("add:{name}: no such world"));
                h.memory_line(&format!("before {name}"));
                let started = Instant::now();
                let setup = add_planet(&mut h.scene.write().world, preset).expect("a planet");
                println!(
                    "TRIAL add {name}: the call {:.1} ms, object {}",
                    started.elapsed().as_secs_f64() * 1e3,
                    setup.object
                );
                let camera = h.camera();
                let mailbox = h.renderer.editor_mailbox();
                let (started, mut times) = (Instant::now(), Vec::new());
                while started.elapsed().as_secs_f64() < number(2, 12.0) {
                    let mut nudged = camera;
                    nudged.position[1] += (times.len() % 2) as f64 * 1e-3;
                    mailbox.queue_camera(nudged);
                    let at = started.elapsed().as_secs_f64();
                    if let Some(ms) = h.frame() {
                        if ms > 33.4 {
                            println!(
                                "TRIAL add {name}: frame {} at {at:.2} s took {ms:.0} ms: {:?}",
                                times.len(),
                                h.renderer.last_frame_phases().iter().filter(|(_, ms)| *ms >= 5.0).collect::<Vec<_>>()
                            );
                        }
                        times.push(ms);
                    }
                }
                h.report(&format!("TRIAL add {name}"), &times);
                h.memory_line(&format!("after {name}"));
            }
'''


def main():
    text = open(sys.argv[1], encoding="utf-8").read()
    before = '            "dig" => {\n'
    assert text.count(before) == 1, "the harness has changed"
    open(sys.argv[2], "w", encoding="utf-8", newline="\n").write(text.replace(before, STEP + before))


main()
