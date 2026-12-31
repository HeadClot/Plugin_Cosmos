//! What the pointer holds in the inspector: the label of a number, which is
//! dragged to the left or right, or a colour that is being picked. Each is one
//! step to undo, however far it goes.

use std::time::Duration;

use cosmos_planet::Color;
use cosmos_planet_design::fields::{self, Field, Value, Whose};
use gpui::{
    Canvas, Context, CursorStyle, DispatchPhase, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Task, Window, canvas,
};
use ui::input::SelectAll;

use super::spot;
use crate::panel::PlanetEditor;

/// The pointer may move this far during a click, in pixels.
const CLICK_PX: f32 = 3.0;
/// How much slower a drag is with Shift held.
const FINE: f32 = 0.1;
/// Colours that are typed or clicked come one by one. After this long without
/// another the change is complete.
const SETTLE: Duration = Duration::from_millis(500);

/// The label of a number.
struct Label {
    field: &'static Field,
    whose: Whose,
    /// The value before the drag.
    start: f64,
    last_x: Pixels,
    /// How far it was dragged. Slow ones count less.
    pixels: f32,
    /// It moved farther than a click does.
    moved: bool,
}

#[derive(Default)]
pub(super) struct Pointer {
    /// The left button is down, wherever.
    pressed: bool,
    label: Option<Label>,
    /// A colour is being picked. The task ends that when no button does.
    picking: Option<Option<Task<()>>>,
}

impl Pointer {
    pub fn holds_label(&self) -> bool {
        self.label.is_some()
    }
}

/// The name of a value while it is dragged: changes with the same one are one
/// step to undo.
fn merge_name(field: &Field, whose: Whose) -> String {
    format!("{} {whose:?}", field.key)
}

impl PlanetEditor {
    pub(super) fn take_label(
        &mut self,
        field: &'static Field,
        whose: Whose,
        at: Pixels,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        self.inspector.said = None;
        // What was typed is in the document before the panels hear of it.
        let value = field.read(self.document.read(cx).recipe(), whose);
        let Some(Value::Number(start)) = value else {
            return;
        };
        self.inspector.pointer.label = Some(Label {
            field,
            whose,
            start,
            last_x: at,
            pixels: 0.0,
            moved: false,
        });
        cx.notify();
    }

    /// Hears the pointer in the whole window, for a drag may go anywhere.
    pub(super) fn hear_pointer(&self, cx: &mut Context<Self>) -> Canvas<()> {
        let editor = cx.weak_entity();
        let holds = self.inspector.pointer.holds_label();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if holds {
                    window.set_window_cursor_style(CursorStyle::ResizeLeftRight);
                }
                // Also while nothing is held: a quick drag is over before the
                // next frame.
                let moved = editor.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        // The tab may be closed by now.
                        let _ = moved.update(cx, |this, cx| this.drag_label(event, cx));
                    }
                });
                let up = editor.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = editor.update(cx, |this, cx| {
                            this.end_pick(cx);
                            this.inspector.pointer.pressed = true;
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let _ = up.update(cx, |this, cx| {
                            this.inspector.pointer.pressed = false;
                            this.end_pick(cx);
                            this.drop_label(Some(window), cx);
                        });
                    }
                });
            },
        )
    }

    fn drag_label(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // The button may have gone up outside the window.
        if event.pressed_button != Some(MouseButton::Left) {
            return self.drop_label(None, cx);
        }
        let Some(label) = &mut self.inspector.pointer.label else {
            return;
        };
        let x = event.position.x;
        if !label.moved {
            if f32::from(x - label.last_x).abs() < CLICK_PX {
                return;
            }
            // The value starts to move from here, without a jump.
            label.moved = true;
            label.last_x = x;
            return;
        }
        let by = f32::from(x - std::mem::replace(&mut label.last_x, x));
        label.pixels += if event.modifiers.shift { by * FINE } else { by };
        let (field, whose) = (label.field, label.whose);
        let value = Value::Number(fields::pull(field, label.start, f64::from(label.pixels)));
        let what = self.name_change(field, whose);
        let wrote = self.drag_edit(what, merge_name(field, whose), cx, |recipe| {
            fields::write(recipe, field, whose, &value)
        });
        // What it is of can go away, by undoing for example.
        if !matches!(wrote, Some(Ok(_))) {
            self.drop_label(None, cx);
        }
    }

    /// The label was let go. A click on it goes to its text field.
    fn drop_label(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(label) = self.inspector.pointer.label.take() else {
            return;
        };
        if label.moved {
            self.end_drag(cx);
        } else if let Some(window) = window
            && let Some(input) = self.inspector.texts.get(&spot(label.field, label.whose))
        {
            input.state.update(cx, |state, cx| state.focus(window, cx));
            // Ready to be typed over.
            window.dispatch_action(Box::new(SelectAll), cx);
        }
        cx.notify();
    }

    pub(super) fn pick_color(
        &mut self,
        field: &'static Field,
        layer: u8,
        color: Color,
        cx: &mut Context<Self>,
    ) {
        let whose = self.whose(field, layer);
        let Some(picker) = self.inspector.colors.get_mut(&spot(field, whose)) else {
            return;
        };
        if picker.shown.replace(color) == Some(color) {
            return;
        }
        let what = self.name_change(field, whose);
        self.drag_edit(what, merge_name(field, whose), cx, |recipe| {
            fields::write(recipe, field, whose, &Value::Color(color))
        });
        let settle = (!self.inspector.pointer.pressed).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SETTLE).await;
                // The tab may be closed by then.
                let _ = this.update(cx, |this, cx| this.end_pick(cx));
            })
        });
        self.inspector.pointer.picking = Some(settle);
    }

    fn end_pick(&mut self, cx: &mut Context<Self>) {
        if self.inspector.pointer.picking.take().is_some() {
            self.end_drag(cx);
        }
    }
}
