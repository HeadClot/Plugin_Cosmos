//! *Play* of the time bar in the viewports of the levels that show the system.
//!
//! The bodies move by the level editor's own *Run time*, which weather uses too: *Play*
//! switches it on, and off again when the time bar goes back to the start. The level
//! never changes from it. What moves the bodies is
//! [`cosmos_system_component::viewing`].

use super::levels::Level;
use super::show::draw_again;
use crate::open;
use cosmos_system_component::viewing;
use engine_backend::scene::SharedScene;
use engine_backend::subsystems::render::EditorCameraState;
use glam::{DMat4, DVec3};
use rust_i18n::t;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
use ui_level_editor::LevelEditorState;

/// How long the viewport may take to say where its camera is.
const WAIT: Duration = Duration::from_secs(2);

/// A level whose time runs because of a time bar.
struct Playing {
    scene: Weak<<SharedScene as std::ops::Deref>::Target>,
    /// Whether *Run time* was off before, and is ours to switch off again.
    switched_on: bool,
    /// Whether the viewport went on drawing by itself before.
    realtime: bool,
}

static PLAYING: Mutex<Vec<Playing>> = Mutex::new(Vec::new());

fn playing() -> MutexGuard<'static, Vec<Playing>> {
    PLAYING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_playing(scene: &SharedScene) -> bool {
    let is_it = |one: &Playing| std::ptr::eq(one.scene.as_ptr(), Arc::as_ptr(scene));
    playing().iter().any(is_it)
}

fn take(scene: &SharedScene) -> Option<Playing> {
    let mut playing = playing();
    playing.retain(|one| one.scene.strong_count() > 0);
    let is_it = |one: &Playing| std::ptr::eq(one.scene.as_ptr(), Arc::as_ptr(scene));
    let place = playing.iter().position(is_it)?;
    Some(playing.swap_remove(place))
}

/// What has to be done in a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Nothing,
    Start,
    /// The time bar went back to the start, or the system left the level.
    Stop,
    /// *Run time* was switched off in the level's own menu.
    Leave,
}

/// `wanted`: a time bar moves bodies of the level. `runs`: *Run time* is on.
fn next(wanted: bool, is_playing: bool, runs: bool) -> Next {
    match (wanted, is_playing) {
        (true, false) => Next::Start,
        (true, true) if !runs => Next::Leave,
        (false, true) => Next::Stop,
        _ => Next::Nothing,
    }
}

fn next_in(state: &LevelEditorState) -> Next {
    // A game has a clock of its own.
    if !state.scene.is_edit_mode() {
        return Next::Nothing;
    }
    let scene = state.scene.shared_scene();
    // Never wait here: this is asked while drawing.
    let Some(open) = scene.try_read() else {
        return Next::Nothing;
    };
    let wanted = !viewing::played_files(&open.world).is_empty();
    let runs = state.editor.preview_speed.is_some();
    next(wanted, is_playing(&scene), runs)
}

/// Whether a time bar was started or stopped since the last look, or a camera has to
/// follow its body home. The editor asks all the time.
pub fn has_work(state: &LevelEditorState) -> bool {
    next_in(state) != Next::Nothing || viewing::camera_waits()
}

pub fn do_work(state: &mut LevelEditorState, _before_undo: bool) {
    let scene = state.scene.shared_scene();
    match next_in(state) {
        Next::Nothing => {}
        Next::Start => {
            let switched_on = state.editor.preview_speed.is_none();
            playing().push(Playing {
                scene: Arc::downgrade(&scene),
                switched_on,
                realtime: state.editor.realtime_viewport,
            });
            if switched_on {
                run_time(state, Some(1));
                state.editor.realtime_viewport = true;
            }
        }
        Next::Stop => {
            if let Some(was) = take(&scene).filter(|was| was.switched_on) {
                run_time(state, None);
                state.editor.realtime_viewport = was.realtime;
                viewing::stop(&mut scene.write().world);
            }
        }
        Next::Leave => {
            let was = take(&scene);
            let files = viewing::played_files(&scene.read().world);
            for file in files {
                viewing::clock(&file, |clock| clock.leave_levels());
            }
            if let Some(was) = was.filter(|was| was.switched_on) {
                state.editor.realtime_viewport = was.realtime;
            }
            viewing::stop(&mut scene.write().world);
        }
    }
    if viewing::camera_waits() {
        let back = viewing::take_camera_back(&mut scene.write().world);
        if let Some(back) = back {
            bring_camera(Level::of(state), back);
        }
    }
}

/// The same as *Run time* in the viewport's Overlays menu, which shows it.
fn run_time(state: &mut LevelEditorState, speed: Option<u32>) {
    state.editor.preview_speed = speed;
    let speed = speed.map(|speed| speed as f32);
    state.scene.construct_pump.set_preview(speed);
}

/// Every body stands at its place while the level is saved, or read for Play.
pub fn stand_back(scene: &SharedScene) {
    let is_moved = viewing::is_moved(&scene.read().world);
    if is_moved {
        viewing::stand_back(&mut scene.write().world);
    }
}

/// Moves the camera as the body went that it was riding with.
fn bring_camera(level: Level, back: DMat4) {
    open::on_a_thread(move || {
        let (reply, answer) = channel();
        level.with(move |state| state.build.pending_camera_query = Some(reply))?;
        draw_again();
        let camera = answer.recv_timeout(WAIT);
        let camera = camera.map_err(|_| t!("Orrery.Level.Closed").to_string())?;
        level.with(move |state| state.build.pending_camera = Some(moved(camera, back)))?;
        draw_again();
        Ok(())
    });
}

fn moved(camera: EditorCameraState, by: DMat4) -> EditorCameraState {
    let (yaw, pitch) = (f64::from(camera.yaw), f64::from(camera.pitch));
    let forward = DVec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    let forward = by.transform_vector3(forward).normalize_or(forward);
    EditorCameraState {
        position: by
            .transform_point3(DVec3::from_array(camera.position))
            .to_array(),
        yaw: forward.x.atan2(-forward.z) as f32,
        pitch: forward.y.clamp(-1.0, 1.0).asin() as f32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_time_goes_on_and_off_with_the_time_bar() {
        assert_eq!(next(false, false, false), Next::Nothing);
        assert_eq!(next(false, false, true), Next::Nothing, "the user's own");
        assert_eq!(next(true, false, false), Next::Start);
        assert_eq!(next(true, false, true), Next::Start);
        assert_eq!(next(true, true, true), Next::Nothing);
        assert_eq!(next(true, true, false), Next::Leave);
        assert_eq!(next(false, true, true), Next::Stop);
        assert_eq!(next(false, true, false), Next::Stop);
    }

    #[test]
    fn a_camera_goes_home_with_its_body() {
        let camera = EditorCameraState {
            position: [10.0, 5.0, 0.0],
            yaw: 0.3,
            pitch: -0.4,
        };
        let same = moved(camera, DMat4::from_translation(DVec3::X * 100.0));
        assert_eq!(same.position, [110.0, 5.0, 0.0]);
        assert!((same.yaw - 0.3).abs() < 1e-6 && (same.pitch + 0.4).abs() < 1e-6);
        // A quarter to the left: what was before the camera still is.
        let turned = moved(camera, DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2));
        let left = 0.3 - std::f32::consts::FRAC_PI_2;
        assert!((turned.yaw - left).abs() < 1e-6, "{}", turned.yaw);
        assert!((turned.position[2] + 10.0).abs() < 1e-9);
    }
}
