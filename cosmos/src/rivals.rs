//! Orrery and Gaea, the two plugins that Cosmos took over. They bring the same
//! classes and file types, so a project may have either them or Cosmos.
//!
//! The engine lets one contract have one provider, but its ids belong to the
//! plugin that made them. So it cannot see this clash, and Cosmos tells it.

use pulsar_findings::{Category, Finding, FindingSource, Severity};
use rust_i18n::t;

const OURS: &str = "headclot.cosmos";
const RIVALS: [(&str, &str); 2] = [("pulsar.orrery", "Orrery"), ("pulsar.terrain", "Gaea")];

/// Lists those that are on beside Cosmos in the editor's Problems panel. The editor
/// asks about once a second, and takes them off the list when Cosmos is turned off.
pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.add(FindingSource {
        origin: p.origin(),
        id: "rivals",
        label: "Cosmos",
        collect: || found(pulsar_plugins::is_enabled),
    });
}

fn found(is_on: impl Fn(&str) -> bool) -> Vec<Finding> {
    if !is_on(OURS) {
        return Vec::new();
    }
    let rivals = RIVALS.into_iter().filter(|(id, _)| is_on(id));
    let findings = rivals.map(|(id, name)| {
        let title = t!("Cosmos.Rival.Title", name = name).to_string();
        Finding::new(id, Category::Project, Severity::Error, title)
            .detail(t!("Cosmos.Rival.Detail", name = name, id = id).to_string())
            .subject("Cosmos")
    });
    findings.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_plugin_that_cosmos_took_over_is_named_while_both_are_on() {
        let keys = |on: &[&str]| -> Vec<String> {
            let found = found(|id| on.contains(&id));
            found.into_iter().map(|finding| finding.key).collect()
        };
        assert!(keys(&[OURS]).is_empty());
        assert!(keys(&["pulsar.orrery"]).is_empty(), "Cosmos is off");
        assert_eq!(keys(&[OURS, "pulsar.terrain"]), ["pulsar.terrain"]);
        let both = [OURS, "pulsar.orrery", "pulsar.terrain"];
        assert_eq!(keys(&both), ["pulsar.orrery", "pulsar.terrain"]);
        let one = &found(|id| both.contains(&id))[0];
        assert!(one.title.contains("Orrery"), "{}", one.title);
        assert!(one.detail.contains("pulsar.orrery"), "{}", one.detail);
    }
}
