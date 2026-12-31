//! What an assistant can ask about a system without changing it, and the problems
//! that it can have put right.

use super::{find, head};
use crate::checks::{self, Finding, Level, Stuck, Unit};
use cosmos_system::{BodyId, Random, System};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// An answer stays below this many bytes.
pub const MOST_BYTES: usize = 20_000;

/// The part of a long list that starts at `from`, and where the next part starts.
pub fn part(all: Vec<Value>, from: usize) -> (Vec<Value>, Option<usize>) {
    let count = all.len();
    let mut bytes = 0;
    let mut shown = Vec::new();
    for one in all.into_iter().skip(from) {
        bytes += one.to_string().len();
        // One that is too long by itself is still shown, or it would never end.
        if bytes > MOST_BYTES && !shown.is_empty() {
            break;
        }
        shown.push(one);
    }
    let next = from.saturating_add(shown.len());
    (shown, Some(next).filter(|next| *next < count))
}

/// Problems as an assistant reads them. The sentence for each is the editor's,
/// which knows the language.
pub fn problem(system: &System, finding: &Finding) -> Value {
    let level = match finding.level() {
        Level::Error => "error",
        Level::Warning => "warning",
        Level::Info => "info",
    };
    let name = |id: &BodyId| system.body(id).map(|body| body.name.as_str());
    let mut shown = json!({
        "key": finding.check.key(),
        "level": level,
        "body": finding.body.as_str(),
        "name": name(&finding.body),
        "can_be_fixed": finding.fix.is_some(),
    });
    if let Some(other) = &finding.other {
        shown["other"] = json!(other.as_str());
        shown["other_name"] = json!(name(other));
    }
    if finding.km > 0.0 || finding.now_km > 0.0 {
        let [now, right] = match finding.check.unit() {
            Unit::Km => ["now_km", "right_km"],
            Unit::KmPerSecond => ["now_km_s", "right_km_s"],
            Unit::Times => ["now_times", "right_times"],
            Unit::Bodies => ["now_bodies", "right_bodies"],
            Unit::Objects => ["now_objects", "right_objects"],
        };
        shown[now] = json!(finding.now_km);
        shown[right] = json!(finding.km);
    }
    if !finding.what.is_empty() {
        shown["what"] = json!(finding.what);
    }
    if let Some(reason) = &finding.intended {
        shown["intended"] = json!(reason);
    }
    shown
}

/// The problems that are there `now` and were not `before`: what a change brought.
pub fn new_problems(before: &[Finding], now: &[Finding]) -> Vec<Finding> {
    let same = |a: &Finding, b: &Finding| {
        (a.check, &a.body, &a.other, &a.what) == (b.check, &b.body, &b.other, &b.what)
    };
    let is_new = |one: &&Finding| !before.iter().any(|old| same(old, one));
    now.iter().filter(is_new).cloned().collect()
}

/// Puts one problem right, by its key and the body it is about.
pub fn fix(
    system: &mut System,
    key: &str,
    body: &str,
    missing: &BTreeSet<String>,
    random: &mut Random,
) -> Result<Value, String> {
    let id = find(system, body)?;
    let found = checks::check(system, missing);
    let mut about = found.iter().filter(|finding| finding.body == id);
    let Some(finding) = about.find(|finding| finding.check.key() == key) else {
        return Err(format!("{body} has no problem \"{key}\"."));
    };
    if finding.fix.is_none() {
        return Err(format!("\"{key}\" has to be put right by hand."));
    }
    let mut next = system.clone();
    checks::fix(&mut next, finding, random).map_err(|why| match why {
        Stuck::Locked(name) => format!("{name} is locked."),
        Stuck::NoRoom => "There is no good place for it nearby.".to_owned(),
    })?;
    let left = checks::check(&next, missing);
    let brought = new_problems(&found, &left).into_iter();
    let brought: Vec<Value> = brought.map(|one| problem(&next, &one)).collect();
    let gone = found.len() + brought.len() - left.len();
    let fixed = head(&next, &id);
    *system = next;
    Ok(json!({ "body": fixed, "problems_gone": gone, "new_problems": brought }))
}

/// Where bodies are, `days` after time zero, from the middle of the system or seen
/// from another body. Without names, all of them.
pub fn places(
    system: &System,
    bodies: &[&str],
    from: Option<&str>,
    days: f64,
) -> Result<Vec<Value>, String> {
    if !days.is_finite() {
        return Err("The time must be a number of days.".to_owned());
    }
    let ids = if bodies.is_empty() {
        system.bodies.keys().cloned().collect()
    } else {
        let ids = bodies.iter().map(|name| find(system, name));
        ids.collect::<Result<Vec<BodyId>, String>>()?
    };
    let from = from.map(|name| find(system, name)).transpose()?;
    let one = |id: &BodyId| {
        let state = match &from {
            Some(from) => system.state_seen_from(id, from, days),
            None => system.state(id, days),
        }?;
        let mut shown = head(system, id);
        shown.insert("position_km".into(), json!(state.position_km.to_array()));
        shown.insert("distance_km".into(), json!(state.position_km.length()));
        shown.insert("speed_km_s".into(), json!(state.velocity_km_s.length()));
        Some(Value::from(shown))
    };
    Ok(ids.iter().filter_map(one).collect())
}

/// The sky of a planet or moon `days` after time zero: its sun, season and day, and
/// what is around it that makes weather. `mean_c` is how warm its ground is on
/// average, from its planet file; without it, what its stars make it.
pub fn season(
    system: &System,
    body: &str,
    mean_c: Option<f64>,
    days: f64,
) -> Result<Value, String> {
    use cosmos_system::season::Season;
    let id = find(system, body)?;
    let sun = system.sun(&id, days).filter(|_| days.is_finite());
    let sun = sun.ok_or("No star shines on it.")?;
    let word = |season: Season| match season {
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Autumn => "autumn",
        Season::Winter => "winter",
    };
    let mean_c = mean_c.or_else(|| crate::planets::mean_c(system, &id));
    let turning = system.turning(&id);
    let nearby = system.nearby(&id, days);
    Ok(json!({
        "body": head(system, &id),
        "sun": head(system, &sun.star),
        "sun_latitude_deg": sun.latitude_deg,
        "light_of_earth": sun.light,
        "season_north": sun.season.map(word),
        "season_south": sun.season.map(|season| word(season.opposite())),
        "year_days": system.year_days(&id, days),
        "mean_c": mean_c,
        "warmer_today_c": mean_c.and_then(|mean| system.warmer_today_c(&id, mean, days)),
        "one_face": turning.map(|turning| turning.one_face),
        "day_hours": turning.map(|turning| turning.day_hours),
        "star_activity": nearby.map(|nearby| nearby.star_activity),
        "rubble": nearby.map(|nearby| nearby.rubble),
    }))
}

/// The name that is nearest to what was typed, when it is near enough to be meant.
pub(super) fn meant<'a>(names: impl Iterator<Item = &'a str>, wanted: &str) -> Option<&'a str> {
    let wanted: Vec<char> = wanted.to_lowercase().chars().take(64).collect();
    let most = 1 + wanted.len() / 5;
    let near = names.map(|name| (typos(&wanted, name), name));
    let near = near.filter(|(typos, _)| *typos <= most);
    near.min_by_key(|(typos, _)| *typos).map(|(_, name)| name)
}

/// How many letters are missing, too many, other or swapped.
fn typos(wanted: &[char], name: &str) -> usize {
    let name: Vec<char> = name.to_lowercase().chars().take(64).collect();
    let mut rows = vec![(0..=name.len()).collect::<Vec<usize>>()];
    for (i, a) in wanted.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, b) in name.iter().enumerate() {
            let mut least = rows[i][j] + usize::from(a != b);
            least = least.min(rows[i][j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && *a == name[j - 1] && wanted[i - 1] == *b {
                least = least.min(rows[i - 1][j - 1] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[wanted.len()][name.len()]
}
