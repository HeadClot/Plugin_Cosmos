//! One step to undo.

use std::sync::Arc;

use cosmos_settlement::Settlement;

/// The kind of an edit, for "Undo ..." in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Draw,
    Place,
    Move,
    Turn,
    /// Moved, added or took away a point of a road or district.
    Reshape,
    Lock,
    Unlock,
    Duplicate,
    Delete,
    /// Gave touched buildings back to *Generate*.
    GiveBack,
    Generate,
}

/// The settlement before and after an edit. Steps in a row share the one between
/// them, so each costs one copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub what: What,
    before: Arc<Settlement>,
    after: Arc<Settlement>,
}

impl Change {
    pub fn undo(&self, plan: &mut Arc<Settlement>) {
        put(plan, &self.before);
    }

    pub fn redo(&self, plan: &mut Arc<Settlement>) {
        put(plan, &self.after);
    }
}

fn put(plan: &mut Arc<Settlement>, wanted: &Arc<Settlement>) {
    // Never part of undo: a file keeps the id it has.
    let id = plan.id.clone();
    *plan = wanted.clone();
    if plan.id != id {
        Arc::make_mut(plan).id = id;
    }
}

/// Runs an edit and tells what it changed. `None` when it changed nothing.
pub fn record<R>(
    plan: &mut Arc<Settlement>,
    what: What,
    edit: impl FnOnce(&mut Settlement) -> R,
) -> (R, Option<Change>) {
    let before = plan.clone();
    let result = edit(Arc::make_mut(plan));
    if before == *plan {
        *plan = before;
        return (result, None);
    }
    let after = plan.clone();
    let change = Change {
        what,
        before,
        after,
    };
    (result, Some(change))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_give_back_the_exact_file() {
        let text = include_str!("../../core/samples/port_veyra.settlement").replace("\r\n", "\n");
        let as_text = |plan: &Settlement| cosmos_settlement::to_text(plan).unwrap();
        let mut plan = Arc::new(cosmos_settlement::from_text(&text).unwrap().settlement);
        let (_, one) = record(&mut plan, What::Delete, |plan| plan.roads.remove(0));
        let ((), two) = record(&mut plan, What::Move, |plan| plan.things[0].turn = 1.0);
        let (one, two) = (one.unwrap(), two.unwrap());
        assert!(Arc::ptr_eq(&one.after, &two.before));
        let end = as_text(&plan);
        two.undo(&mut plan);
        one.undo(&mut plan);
        assert_eq!(as_text(&plan), text);
        one.redo(&mut plan);
        two.redo(&mut plan);
        assert_eq!(as_text(&plan), end);
    }

    #[test]
    fn a_file_that_got_an_id_keeps_it() {
        let mut plan = Arc::new(Settlement::default());
        let ((), change) = record(&mut plan, What::Generate, |plan| plan.seed = 4);
        Arc::make_mut(&mut plan).id = "new".into();
        change.unwrap().undo(&mut plan);
        assert_eq!((plan.id.as_str(), plan.seed), ("new", 0));
    }

    #[test]
    fn an_edit_that_changes_nothing_is_no_step() {
        let mut plan = Arc::new(Settlement::default());
        let same = plan.clone();
        assert_eq!(record(&mut plan, What::Move, |_| ()).1, None);
        assert!(Arc::ptr_eq(&same, &plan));
    }
}
