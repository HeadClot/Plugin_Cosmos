//! What stands under a star system in a level that is split into regions. An
//! object is in the region of its topmost parent, so all of it shares one region,
//! whatever body it is on. It belongs into a level of its own at a place on the
//! ground ([`crate::edits::site`]).
//!
//! Only an open level knows what stands in it, so that comes from outside.

use super::{intended, Check, Finding};
use cosmos_system::{BodyId, System};
use std::collections::BTreeMap;

/// How many objects of a body are named. The others are counted.
const NAMED: usize = 3;

/// What stands under a star system in the open levels that are split.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Standing(BTreeMap<Option<BodyId>, Group>);

#[derive(Clone, Debug, Default, PartialEq)]
struct Group {
    count: usize,
    names: Vec<String>,
}

impl Standing {
    /// An object right under the body `on`, or under the system's own object. What
    /// is `made`, by us or from a linked level or class, is nobody's to move.
    pub fn add(&mut self, on: Option<&BodyId>, name: &str, made: bool) {
        if made {
            return;
        }
        self.0.entry(on.cloned()).or_default().add(1, [name]);
    }
}

impl Group {
    fn add<'a>(&mut self, count: usize, names: impl IntoIterator<Item = &'a str>) {
        self.count += count;
        for name in names {
            if self.names.len() < NAMED && !name.trim().is_empty() {
                self.names.push(name.trim().to_owned());
            }
        }
    }
}

/// The bodies with objects under them that share the region of the system. What is
/// under the system's own object is told of the body in the middle.
pub fn in_one_region(system: &System, standing: &Standing) -> Vec<Finding> {
    let middle = system.bodies.values().find(|body| body.parent.is_none());
    let mut groups: BTreeMap<&BodyId, Group> = BTreeMap::new();
    for (on, group) in &standing.0 {
        // The level can still show a body that was just deleted on the map.
        let body = on.as_ref().and_then(|id| system.body(id)).or(middle);
        if let Some(body) = body {
            let names = group.names.iter().map(String::as_str);
            groups.entry(&body.id).or_default().add(group.count, names);
        }
    }
    let found = groups.into_iter().filter_map(|(id, group)| {
        let mut names = group.names.join(", ");
        if group.count > group.names.len() {
            names.push_str(if names.is_empty() { "…" } else { ", …" });
        }
        let finding = Finding::new(Check::OneRegion, system.body(id)?);
        let mut finding = finding.at(group.count as f64, 0.0).what(names);
        finding.intended = intended::reason(system, &finding);
        Some(finding)
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use super::super::{accept, Level, Unit};
    use super::*;
    use cosmos_system::{Body, Kind};

    fn id(text: &str) -> BodyId {
        BodyId::new(text)
    }

    fn system() -> System {
        let mut system = System::with_one_star("One", id("sun"));
        let mut veyra = Body::new(id("veyra"), "Veyra", Kind::Planet);
        veyra.parent = Some(id("sun"));
        system.insert(veyra);
        system
    }

    fn told(system: &System, standing: &Standing) -> Vec<(String, f64, String)> {
        let found = in_one_region(system, standing).into_iter();
        found
            .map(|f| (f.body.to_string(), f.now_km, f.what))
            .collect()
    }

    #[test]
    fn objects_under_a_body_are_named_and_counted() {
        let mut standing = Standing::default();
        for name in ["Hut", " ", "Lamp", "Well", "Barn"] {
            standing.add(Some(&id("veyra")), name, false);
        }
        let expected = ("veyra".to_owned(), 5.0, "Hut, Lamp, Well, …".to_owned());
        assert_eq!(told(&system(), &standing), [expected]);
        let finding = &in_one_region(&system(), &standing)[0];
        assert_eq!(finding.level(), Level::Warning);
        assert_eq!(finding.check.unit(), Unit::Objects);
    }

    #[test]
    fn what_is_made_is_never_named() {
        let mut standing = Standing::default();
        standing.add(Some(&id("veyra")), "Sphere", true);
        standing.add(None, "Veyra", true);
        assert_eq!(standing, Standing::default());
        assert!(in_one_region(&system(), &standing).is_empty());
    }

    #[test]
    fn what_is_under_the_system_or_a_body_that_is_gone_is_told_of_the_middle() {
        let mut standing = Standing::default();
        standing.add(None, "Camera", false);
        standing.add(Some(&id("gone")), "Crate", false);
        standing.add(Some(&id("sun")), "", false);
        let expected = ("sun".to_owned(), 3.0, "Camera, Crate, …".to_owned());
        assert_eq!(told(&system(), &standing), [expected]);
    }

    #[test]
    fn it_can_be_kept_as_it_is_and_stays_so_when_more_is_added() {
        let (mut system, mut standing) = (system(), Standing::default());
        standing.add(Some(&id("veyra")), "Hut", false);
        let finding = in_one_region(&system, &standing).remove(0);
        accept(&mut system, &finding, "only a hut");
        standing.add(Some(&id("veyra")), "Lamp", false);
        let again = in_one_region(&system, &standing).remove(0);
        assert_eq!(again.intended.as_deref(), Some("only a hut"));
    }
}
