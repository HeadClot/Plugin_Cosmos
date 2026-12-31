//! Typing, dragging and setting a value.

use cosmos_planet::Recipe;

use super::{Control, Field, Value, Whose, plain};

/// Why a value was not taken. The planet is as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NotANumber,
    /// It has to be a whole number from 0 up.
    NotWhole,
    /// It has to have a name.
    Empty,
    /// It is not one of the choices.
    NoChoice,
    /// The biome, the layer or the value is not there any more.
    Gone,
}

/// What became of a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wrote {
    /// It was so already.
    Same,
    Done,
    /// It went past what it may be, from the first to the second, and was
    /// stopped there.
    Stopped([f64; 2]),
}

/// What typed text means. The unit may be typed behind a number.
pub fn read_text(field: &Field, text: &str) -> Result<Value, Problem> {
    let text = text.trim();
    match field.control {
        Control::Number(number) => {
            let digits = text.strip_suffix(number.unit).unwrap_or(text).trim_end();
            // Some keyboards and pages write a minus of their own.
            let read = digits.replace('\u{2212}', "-").parse::<f64>();
            let value = read.ok().filter(|value| value.is_finite());
            value.map(Value::Number).ok_or(Problem::NotANumber)
        }
        Control::Whole => {
            let value = text.parse().map_err(|_| Problem::NotWhole)?;
            Ok(Value::Whole(value))
        }
        Control::Text(may_be_empty) if text.is_empty() && !may_be_empty => Err(Problem::Empty),
        Control::Text(_) => Ok(Value::Text(text.to_owned())),
        // Windows writes paths the other way round.
        Control::Asset => Ok(Value::Text(text.replace('\\', "/"))),
        Control::Choice(_) | Control::Color | Control::Flag => Err(Problem::NoChoice),
    }
}

/// Sets a value. A number is stopped at what it may be. What is shown the same as
/// before is not written, so that looking at a value never rounds it.
pub fn write(
    recipe: &mut Recipe,
    field: &Field,
    whose: Whose,
    value: &Value,
) -> Result<Wrote, Problem> {
    let old = field.read(recipe, whose).ok_or(Problem::Gone)?;
    let mut stopped = None;
    let new = match (field.control, value) {
        (Control::Number(number), Value::Number(wanted)) => {
            if !wanted.is_finite() {
                return Err(Problem::NotANumber);
            }
            if plain(*wanted, number.decimals) == field.text(&old) {
                return Ok(Wrote::Same);
            }
            let limits = field.limits(recipe, whose).ok_or(Problem::Gone)?;
            let kept = wanted.clamp(limits[0], limits[1]);
            stopped = (kept != *wanted).then_some(limits);
            Value::Number(tidy(tidy(kept, number.decimals) / number.times, 9))
        }
        (Control::Text(false), Value::Text(text)) if text.trim().is_empty() => {
            return Err(Problem::Empty);
        }
        (Control::Choice(choices), Value::Text(text)) if value != &old => {
            if !choices.contains(&text.as_str()) {
                return Err(Problem::NoChoice);
            }
            value.clone()
        }
        // Each control has values of one type.
        _ if std::mem::discriminant(value) == std::mem::discriminant(&old) => value.clone(),
        _ => return Err(Problem::NoChoice),
    };
    let is_same = match &new {
        Value::Number(_) => false,
        new => *new == old,
    };
    if is_same {
        return Ok(Wrote::Same);
    }
    (field.write)(recipe, whose, &new);
    Ok(stopped.map_or(Wrote::Done, Wrote::Stopped))
}

/// The number that `start` becomes when its label is dragged this many pixels to
/// the right. Reckoned from the start, so that dragging back undoes it.
pub fn pull(field: &Field, start: f64, pixels: f64) -> f64 {
    /// A value that is dragged fast doubles in this many pixels.
    const DOUBLES: f64 = 200.0;
    let Control::Number(number) = field.control else {
        return start;
    };
    let step = if number.grows {
        number.step.max(start.abs() / DOUBLES)
    } else {
        number.step
    };
    tidy(start + pixels * step, number.decimals)
}

/// The number as a person would write it, so that files hold 0.07 and not
/// 0.07000000000000001.
fn tidy(value: f64, decimals: usize) -> f64 {
    // Zero has no sign.
    format!("{value:.decimals$}").parse().unwrap_or(value) + 0.0
}
