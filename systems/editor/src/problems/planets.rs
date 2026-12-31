//! What the planet editor knows about the ground of the planets of the open system.

use crate::{planets as files, StarSystemEditor};
use cosmos_system::{BodyId, System};
use cosmos_system_design::checks::Grounds;
use cosmos_system_design::planets::{self, Ask};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use std::collections::BTreeMap;
use ui_common::in_task::InTask as _;

#[derive(Default)]
pub(super) struct Planets {
    /// What was last asked.
    asked: BTreeMap<BodyId, Ask>,
    /// The files may be others by now, so the same has to be asked again.
    is_old: bool,
    /// Something was dragged, and nothing asked meanwhile.
    waits: bool,
    grounds: Grounds,
    asking: Option<Task<()>>,
}

impl Planets {
    pub fn grounds(&self) -> &Grounds {
        &self.grounds
    }

    /// The files may be others by now. What was said counts until the new answer.
    pub fn forget(&mut self) {
        self.is_old = true;
    }

    pub fn waits(&self) -> bool {
        self.waits
    }
}

impl StarSystemEditor {
    /// Asks about the ground in the background, unless it was asked the same the
    /// last time.
    pub(super) fn ask_about_ground(&mut self, system: &System, cx: &mut Context<Self>) {
        let about = &mut self.problems.planets;
        // Not for every step of a drag.
        about.waits = self.held.is_some();
        if about.waits {
            return;
        }
        let asks = planets::asks(system);
        let is_same = asks == about.asked;
        if is_same && !about.is_old {
            return;
        }
        about.is_old = false;
        if !is_same {
            // The old answers are about other places.
            about.grounds = Grounds::default();
            about.asked.clone_from(&asks);
        }
        about.asking = None;
        if asks.is_empty() {
            about.grounds = Grounds::default();
            return;
        }
        let task = TaskDescription::new("Look at the ground", "orrery", TaskDuration::Short);
        about.asking = Some(cx.in_task(
            task,
            move |_| files::grounds(&asks),
            |this, grounds, cx| {
                this.problems.planets.asking = None;
                this.problems.planets.grounds = grounds;
                this.check_again(cx);
            },
        ));
    }
}
