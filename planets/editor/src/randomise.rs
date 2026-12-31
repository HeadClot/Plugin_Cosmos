//! The card that makes variations of the planet, and the locks that keep what
//! must stay. Every variation is one step to undo.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cosmos_planet::Recipe;
use cosmos_planet_design::fields::Whose;
use cosmos_planet_design::locks;
use cosmos_planet_design::randomise::{Amount, SEEDS, Settings, randomise};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, Styled as _, Subscription, Task, Window, div,
    px,
};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::checkbox::Checkbox;
use ui::input::{Escape, InputEvent, InputState, TextInput};
use ui::{ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex};
use ui_common::in_task::InTask as _;

use crate::actions::{CONTEXT, Randomise};
use crate::cards::card;
use crate::panel::PlanetEditor;
use crate::start::surprise;

/// A variation, and what it is one of.
struct Made {
    settings: Settings,
    from: Arc<Recipe>,
    recipe: Arc<Recipe>,
}

/// What the card remembers.
#[derive(Default)]
pub(crate) struct RandomiseState {
    open: bool,
    amount: Amount,
    clear_painting: bool,
    /// The field with the seed, made when the card is first shown.
    seed: Option<(Entity<InputState>, Subscription)>,
    /// What was typed is no seed.
    wrong: bool,
    /// What works on a variation, and the sign for it to stop.
    running: Option<(Task<()>, Arc<AtomicBool>)>,
    /// The last variations, the newest at the end. Undoing brings one back that is
    /// not the last.
    made: Vec<Made>,
}

/// Variations that are remembered.
const REMEMBERED: usize = 32;

impl RandomiseState {
    fn stop(&mut self) {
        if let Some((_, stop)) = self.running.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn made(&self, now: &Arc<Recipe>) -> Option<&Made> {
        let mut made = self.made.iter().rev();
        made.find(|made| Arc::ptr_eq(&made.recipe, now) || made.recipe == *now)
    }

    fn remember(&mut self, made: Made) {
        if self.made.len() >= REMEMBERED {
            self.made.remove(0);
        }
        self.made.push(made);
    }

    /// The planet to vary. As long as nothing else changed, another try is one of
    /// the same planet and not of the last try, or it would drift away.
    fn from(&self, now: &Arc<Recipe>) -> Arc<Recipe> {
        self.made(now).map_or(now, |made| &made.from).clone()
    }

    /// Whether these settings gave the planet that is shown. Then it takes another
    /// seed to see something else.
    fn is_shown(&self, settings: &Settings, now: &Arc<Recipe>) -> bool {
        self.made(now)
            .is_some_and(|made| made.settings == *settings)
    }
}

fn amount_name(amount: Amount) -> String {
    match amount {
        Amount::Little => t!("Terrain.Randomise.Little"),
        Amount::Lot => t!("Terrain.Randomise.Lot"),
        Amount::Everything => t!("Terrain.Randomise.Everything"),
    }
    .to_string()
}

fn amount_tip(amount: Amount) -> String {
    match amount {
        Amount::Little => t!("Terrain.Randomise.LittleTip"),
        Amount::Lot => t!("Terrain.Randomise.LotTip"),
        Amount::Everything => t!("Terrain.Randomise.EverythingTip"),
    }
    .to_string()
}

/// A lock that is open or closed.
pub(crate) fn lock_button(id: SharedString, locked: bool, cx: &App) -> Button {
    let (icon, color) = if locked {
        (IconName::Lock, cx.theme().foreground)
    } else {
        (
            IconName::LockSlash,
            cx.theme().muted_foreground.opacity(0.45),
        )
    };
    Button::new(id)
        .icon(ui::Icon::new(icon).text_color(color))
        .xsmall()
        .ghost()
}

impl PlanetEditor {
    /// Opens the card. When it is open, makes a variation.
    pub(crate) fn randomise_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.starting {
            return;
        }
        if self.randomise.open {
            self.randomise_now(window, cx);
        } else {
            self.toggle_randomise(cx);
        }
    }

    pub(crate) fn randomise_is_open(&self) -> bool {
        self.randomise.open
    }

    pub(crate) fn toggle_randomise(&mut self, cx: &mut Context<Self>) {
        // The page of starting planets and a preset have no place for it.
        if self.starting || self.is_preset(cx) {
            return;
        }
        self.randomise.open = !self.randomise.open;
        self.randomise.stop();
        cx.notify();
    }

    /// Closes the card. Whether it was open.
    pub(crate) fn close_randomise(&mut self, cx: &mut Context<Self>) -> bool {
        self.randomise.stop();
        cx.notify();
        std::mem::take(&mut self.randomise.open)
    }

    fn seed_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let (field, _) = self.randomise.seed.get_or_insert_with(|| {
            let seed = surprise().to_string();
            let field = cx.new(|cx| InputState::new(window, cx).default_value(seed));
            let events =
                cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => {
                            this.randomise.wrong = false;
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => this.vary(false, window, cx),
                        _ => {}
                    }
                });
            (field, events)
        });
        field.clone()
    }

    fn settings(&self, cx: &App) -> Option<Settings> {
        let (field, _) = self.randomise.seed.as_ref()?;
        Some(Settings {
            amount: self.randomise.amount,
            seed: field.read(cx).value().trim().parse().ok()?,
            clear_painting: self.randomise.clear_painting,
        })
    }

    fn randomise_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vary(true, window, cx);
    }

    /// Makes a variation with the seed in the field. With `again`, takes the next
    /// seed if that one is what is shown already.
    fn vary(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.starting || self.randomise.running.is_some() {
            return;
        }
        self.finish_typing(cx);
        let field = self.seed_field(window, cx);
        let Some(mut settings) = self.settings(cx) else {
            self.randomise.wrong = true;
            cx.notify();
            return;
        };
        let document = self.document.read(cx);
        if !document.is_ready() {
            return;
        }
        let before = document.recipe().clone();
        if again && self.randomise.is_shown(&settings, &before) {
            settings.seed = settings.seed.wrapping_add(1) % SEEDS;
            field.update(cx, |field, cx| {
                field.set_value(settings.seed.to_string(), window, cx);
            });
        }
        let from = self.randomise.from(&before);
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, base) = (stop.clone(), from.clone());
        let about = TaskDescription::new(
            t!("Terrain.Randomise.Task").to_string(),
            "terrain.editor",
            TaskDuration::Short,
        );
        let task = cx.in_task(
            about,
            move |_| randomise(&base, &settings, &|| !stopped.load(Ordering::Relaxed)),
            move |this, made, cx| {
                this.randomise.running = None;
                cx.notify();
                // What was changed meanwhile is worth more than a variation of what
                // was there before.
                let now = this.document.read(cx).recipe().clone();
                if let Some(made) = made.filter(|_| Arc::ptr_eq(&now, &before)) {
                    let what = t!("Terrain.Randomise.Undo", seed = settings.seed).to_string();
                    this.edit(what, cx, |recipe| *recipe = made);
                    let recipe = this.document.read(cx).recipe().clone();
                    this.randomise.remember(Made {
                        settings,
                        from,
                        recipe,
                    });
                }
            },
        );
        self.randomise.running = Some((task, stop));
        cx.notify();
    }

    pub(crate) fn randomise_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.randomise.open {
            return None;
        }
        let field = self.seed_field(window, cx);
        let recipe = self.recipe()?.clone();
        let count = locks::count(&recipe);
        let state = &self.randomise;
        let is_running = state.running.is_some();
        let settings = self.settings(cx);
        let again = settings.is_some_and(|settings| state.is_shown(&settings, &recipe));
        let go = if is_running {
            t!("Terrain.Randomise.Working")
        } else if again {
            t!("Terrain.Randomise.Again")
        } else {
            t!("Terrain.Randomise.Go")
        };
        let faint = cx.theme().muted_foreground;
        let amounts = Amount::ALL.map(|amount| {
            Button::new(SharedString::from(format!("planet-randomise-{amount:?}")))
                .label(amount_name(amount))
                .tooltip(amount_tip(amount))
                .small()
                .outline()
                .selected(state.amount == amount)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.randomise.amount = amount;
                    cx.notify();
                }))
        });
        let title = h_flex()
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("Terrain.Randomise.Title").to_string()),
            )
            .child(
                Button::new("planet-randomise-close")
                    .icon(IconName::Close)
                    .tooltip(t!("Terrain.Randomise.Close").to_string())
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_randomise(cx);
                    })),
            );
        let seed = h_flex()
            .gap_2()
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                window.focus(&gpui::Focusable::focus_handle(this, cx), cx);
            }))
            .child(t!("Terrain.Randomise.Seed").to_string())
            .child(div().flex_1().child(TextInput::new(&field).small()))
            .child(
                Button::new("planet-randomise-go")
                    .label(go.to_string())
                    .tooltip_with_action(
                        t!("Terrain.Randomise.GoTip").to_string(),
                        &Randomise,
                        Some(CONTEXT),
                    )
                    .small()
                    .primary()
                    .disabled(is_running)
                    .on_click(cx.listener(|this, _, window, cx| this.randomise_now(window, cx))),
            );
        let wrong = state
            .wrong
            .then(|| div().child(t!("Terrain.Inspector.NotWhole").to_string()));
        // Only a planet with painting has a choice.
        let painting = (!recipe.strokes.is_empty()).then(|| {
            Checkbox::new("planet-randomise-painting")
                .label(t!("Terrain.Randomise.Painting").to_string())
                .checked(state.clear_painting)
                .small()
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.randomise.clear_painting = *on;
                    cx.notify();
                }))
        });
        let kept = if count == 0 {
            t!("Terrain.Randomise.NoLocks")
        } else {
            t!("Terrain.Randomise.Locks", count = count)
        };
        let card = card(cx)
            .right_3()
            .top_3()
            .w(px(290.0))
            .child(title)
            .child(h_flex().gap_1().children(amounts))
            .child(seed)
            .children(wrong)
            .children(painting)
            .child(div().text_color(faint).child(kept.to_string()));
        Some(card.into_any_element())
    }

    /// Locks or unlocks some values, as one step to undo. `what` names them.
    pub(crate) fn set_lock(
        &mut self,
        whose: Whose,
        keys: &[&str],
        on: bool,
        what: &str,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        let what = if on {
            t!("Terrain.Lock.UndoLock", what = what)
        } else {
            t!("Terrain.Lock.UndoUnlock", what = what)
        };
        self.edit(what.to_string(), cx, |recipe| {
            locks::set(recipe, whose, keys, on);
        });
    }

    /// The lock of a whole biome.
    pub(crate) fn biome_lock(
        &self,
        place: &str,
        slot: u8,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        // Nothing is made at random from a preset.
        if self.is_preset(cx) {
            return None;
        }
        let whose = Whose::Biome(slot);
        let recipe = self.recipe()?;
        let (_, biome) = cosmos_planet_design::edits::biome(recipe, slot)?;
        let (on, name) = (
            locks::is_locked(recipe, whose, locks::BIOME),
            biome.name.clone(),
        );
        let tip = if on {
            t!("Terrain.Lock.BiomeOff")
        } else {
            t!("Terrain.Lock.BiomeOn")
        };
        Some(
            lock_button(format!("planet-lock-{place}").into(), on, cx)
                .tooltip(tip.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_lock(whose, &[locks::BIOME], !on, &name, cx);
                })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmos_planet_design::starts::Start;

    #[test]
    fn another_try_is_one_of_the_same_planet() {
        let planet = |start: Start| Arc::new(start.recipe(0));
        let (first, made) = (planet(Start::Temperate), planet(Start::Ice));
        let settings = Settings {
            amount: Amount::Lot,
            seed: 1,
            clear_painting: false,
        };
        let mut state = RandomiseState::default();
        assert!(Arc::ptr_eq(&state.from(&first), &first));
        state.remember(Made {
            settings,
            from: first.clone(),
            recipe: made.clone(),
        });
        assert!(Arc::ptr_eq(&state.from(&made), &first));
        assert!(state.is_shown(&settings, &made));
        // A second try is one of the same planet, also after undoing it.
        let second = planet(Start::Ocean);
        let next = Settings {
            seed: 2,
            ..settings
        };
        state.remember(Made {
            settings: next,
            from: state.from(&made),
            recipe: second.clone(),
        });
        assert!(Arc::ptr_eq(&state.from(&second), &first));
        assert!(Arc::ptr_eq(&state.from(&made), &first));
        // Undone, or changed by hand: then that is the planet to vary.
        assert!(Arc::ptr_eq(&state.from(&first), &first));
        assert!(!state.is_shown(&settings, &first));
        let other = planet(Start::Desert);
        assert!(Arc::ptr_eq(&state.from(&other), &other));
        assert!(!state.is_shown(&next, &made));
    }
}
