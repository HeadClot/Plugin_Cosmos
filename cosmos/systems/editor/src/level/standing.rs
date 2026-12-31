//! What a designer put under a solar system in the open levels. What to say about
//! it is in `cosmos_system_design::checks`.

use super::levels::levels;
use super::show::system_in;
use cosmos_system::clock::LevelClock;
use cosmos_system::BodyId;
use cosmos_system_component::sync::{objects_of, BodyObject};
use cosmos_system_design::checks::Standing;
use pulsar_class::world::is_generated_child;
use pulsar_scene_model::level_instances::{is_member, LevelInstanceMember};
use pulsar_scene_model::world_ext::SceneWorldExt as _;
use pulsar_scene_model::Name;
use pulsar_scenedb::{Entity, World};
use std::path::Path;
use ui_level_editor::scene_edit::split_files;

/// What stands under the system in `file` in the open levels that are split into
/// regions: the others have none to share. `None` while a level is busy or plays:
/// ask again.
pub(crate) fn standing_in(file: &Path, project: &Path) -> Option<Standing> {
    let mut standing = Standing::default();
    for level in levels() {
        // Never wait here: this is asked while drawing.
        let scene = level.scene().try_read()?;
        let world = &scene.world;
        let Some((component, owner)) = system_in(world, file, project) else {
            continue;
        };
        // What a game puts there is gone when it stops.
        if world.get::<LevelClock>(component).is_some() {
            return None;
        }
        if split_files::files_of(world).is_some() {
            look(world, component, owner, &mut standing);
        }
    }
    Some(standing)
}

/// Looks at what is right under the system on `owner` and under each of its bodies.
fn look(world: &World, component: Entity, owner: Entity, standing: &mut Standing) {
    look_under(world, owner, owner, None, standing);
    for (id, object) in objects_of(world, component) {
        look_under(world, owner, object, Some(&id), standing);
    }
}

fn look_under(
    world: &World,
    owner: Entity,
    object: Entity,
    on: Option<&BodyId>,
    standing: &mut Standing,
) {
    // When Play stops, what we made has lost its marks for a moment.
    let ours = world.stable_id_of(owner).map(|id| format!("{id}/"));
    let is_ours = |object: Entity| {
        let id = world.stable_id_of(object);
        id.zip(ours.as_deref())
            .is_some_and(|(id, ours)| id.starts_with(ours))
    };
    let mut waiting = vec![object];
    while let Some(above) = waiting.pop() {
        for child in world.children_of(Some(above)) {
            // Each body is looked at for itself.
            if world.get::<BodyObject>(child).is_some() {
                continue;
            }
            let made = is_member(world, child) || is_generated_child(world, child);
            let name = world.get::<Name>(child).map_or("", |name| name.0.as_str());
            standing.add(on, name, made || is_ours(child));
            // Something can be under the sphere of a body too. What a linked level
            // has is not looked through: it can be a whole town.
            let part = world.get::<LevelInstanceMember>(child);
            if part.is_some_and(|part| part.root == owner) {
                waiting.push(child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmos_system_component::wanted::{Look, Wanted};
    use pulsar_scene_model::level_instances::mark_member;
    use pulsar_scene_model::world_ext::SpawnObject;

    #[test]
    fn only_what_a_designer_put_there_counts() {
        let mut world = World::new();
        let mut spawn = |name: &str, id: &str, parent: Option<Entity>| {
            let mut spawn = SpawnObject::new(name).with_id(id);
            spawn.parent = parent;
            world.spawn_object(spawn).expect("an object")
        };
        let system = spawn("System", "system", None);
        let body = spawn("Veyra", "system/veyra", Some(system));
        let sphere = spawn("Sphere", "system/veyra/sphere", Some(body));
        let town = spawn("Town hall", "system/veyra/hall", Some(body));
        let lamp = spawn("Lamp of the town", "system/veyra/lamp", Some(town));
        // Lost its mark.
        spawn("Old", "system/old", Some(system));
        spawn("Camera", "camera", Some(system));
        let hut = spawn("Hut", "hut", Some(body));
        // Goes with the hut.
        spawn("Door", "door", Some(hut));
        spawn("Flag", "flag", Some(sphere));
        spawn("Elsewhere", "elsewhere", None);
        for made in [body, sphere] {
            mark_member(&mut world, system, made);
        }
        for linked in [town, lamp] {
            mark_member(&mut world, body, linked);
        }
        let veyra = BodyId::new("veyra");
        let wanted = Wanted {
            id: veyra.clone(),
            name: "Veyra".to_owned(),
            place: [0.0; 3],
            turn_deg: [0.0; 3],
            moves: None,
            look: Look::default(),
        };
        // Only compared with, so any entity does for the component.
        let component = system;
        let made = BodyObject {
            system: component,
            body: wanted,
        };
        world.insert(body, made);

        let mut found = Standing::default();
        look(&world, component, system, &mut found);
        let mut expected = Standing::default();
        expected.add(None, "Camera", false);
        expected.add(Some(&veyra), "Hut", false);
        expected.add(Some(&veyra), "Flag", false);
        assert_eq!(found, expected);
    }
}
