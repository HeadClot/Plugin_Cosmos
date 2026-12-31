//! Building on the ground of a body, in a level of its own that is split into
//! regions.

use crate::level::site::new_level;
use crate::{open, StarSystemEditor};
use cosmos_system::BodyId;
use cosmos_system_component::library;
use cosmos_system_design::edits::site::{self, Way};
use cosmos_system_design::edits::What;
use cosmos_system_design::planets::file_name;
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use rust_i18n::t;
use ui::button::Button;
use ui::{h_flex, Disableable as _, Sizable as _};
use ui_common::in_task::InTask as _;

impl StarSystemEditor {
    /// The button that builds on the selected body, or opens the level it has.
    pub(super) fn site_part(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let [id] = &self.selected()[..] else {
            return None;
        };
        let button = self.site_button(id, "inspector", cx)?;
        Some(h_flex().child(button.xsmall()).into_any_element())
    }

    /// The same for the body `id`. `part`: where the button is.
    pub(crate) fn site_button(
        &self,
        id: &BodyId,
        part: &str,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        let way = {
            let map = self.map()?.borrow();
            site::way(map.system().body(id)?)
        };
        let name = |does: &str| ElementId::Name(format!("orrery-site-{does}-{part}-{id}").into());
        match way {
            Way::Open(level) => Some(
                Button::new(name("open"))
                    .label(t!("Orrery.Site.Open").to_string())
                    .tooltip(t!("Orrery.Site.OpenTip").to_string())
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        let level = level.clone();
                        open::on_a_thread(move || open::show_tab(&library::path_of(&level)));
                    }),
            ),
            Way::Build => {
                let id = id.clone();
                Some(
                    Button::new(name("build"))
                        .label(t!("Orrery.Site.Build").to_string())
                        .tooltip(t!("Orrery.Site.BuildTip").to_string())
                        .disabled(self.inspector.building.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.build_on(id.clone(), cx);
                        })),
                )
            }
            Way::Link => None,
        }
    }

    /// Makes the level, puts its place on the ground of the body `id` and opens it.
    fn build_on(&mut self, id: BodyId, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let about = self.map().and_then(|map| {
            let map = map.borrow();
            let body = map
                .system()
                .body(&id)
                .filter(|body| site::can_have_site(body))?;
            Some(file_name(&format!(
                "{} {}",
                body.name,
                t!("Orrery.Site.Name")
            )))
        });
        let (Some(about), Some(project)) = (about, self.project.clone()) else {
            return;
        };
        let task = TaskDescription::new("Make a level", "orrery", TaskDuration::Short);
        self.inspector.building = Some(cx.in_task(
            task,
            move |_| new_level(&project, &about),
            move |this, made, cx| {
                this.inspector.building = None;
                match made {
                    Ok(level) => this.place_level(&id, level, cx),
                    Err(why) => this.say(why, cx),
                }
                cx.notify();
            },
        ));
    }

    fn place_level(&mut self, on: &BodyId, level: String, cx: &mut Context<Self>) {
        let name = t!("Orrery.Site.Name").to_string();
        let Some(place) = self.link_level(on, &name, &level, cx) else {
            let planet = self.name_for(std::slice::from_ref(on));
            let said = t!("Orrery.Site.OnlyMade", file = level, name = planet);
            self.say(said.to_string(), cx);
            return;
        };
        let place = self.name_for(std::slice::from_ref(&place));
        let said = t!("Orrery.Site.Made", file = level, name = place);
        self.say(said.to_string(), cx);
        open::on_a_thread(move || open::show_tab(&library::path_of(&level)));
    }

    /// Puts a place with `level` on the ground of `on`, unless the body was changed
    /// so that nothing can stand there, or something is being dragged.
    pub(crate) fn link_level(
        &mut self,
        on: &BodyId,
        name: &str,
        level: &str,
        cx: &mut Context<Self>,
    ) -> Option<BodyId> {
        let can_have_one = self.held.is_none() && {
            let map = self.map()?.borrow();
            map.system().body(on).is_some_and(site::can_have_site)
        };
        if !can_have_one {
            return None;
        }
        self.edit(
            What::Add,
            name.to_owned(),
            |system, random| site::add_site(system, on, name, level, random),
            cx,
        )?
    }
}
