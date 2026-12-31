use super::changes::changed_fields;
use super::{Change, Members, Prefab, PrefabInstance, PrefabNode, SavedComponent};
use crate::component::{Component, Value};
use crate::entity::Entity;
use crate::error::EcsError;
use crate::relation::{ChildOf, Relation};
use crate::world::{World, invalid_value};
use std::collections::HashMap;

/// Prefabs.
impl World {
    /// A prefab, by its name.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    pub fn prefab(&self, name: &str) -> Option<&Prefab> {
        self.prefabs.get(name)
    }

    /// Every prefab, with its name.
    pub fn prefabs(&self) -> impl Iterator<Item = (&str, &Prefab)> {
        self.prefabs.iter().map(|(name, prefab)| (&**name, prefab))
    }

    /// Adds a prefab, or replaces it and updates its instances. They follow each
    /// field, component and node that changed, except those that no longer matched
    /// the previous version. Lists and maps count as a single field.
    ///
    /// An entity whose node is gone is despawned, unless it was changed or was given
    /// children. It then stays, and no longer follows the prefab.
    ///
    /// Fields that are not saved go back to their default value in the components that
    /// are updated. Nothing changes on error.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `prefab` - The new prefab. It may come from a file older than the last reload.
    ///
    /// # Errors
    ///
    /// Fails if the nodes are not a tree, or if a component is unknown or cannot be
    /// read.
    pub fn set_prefab(&mut self, name: &str, mut prefab: Prefab) -> Result<(), EcsError> {
        prefab.rename_components(&self.components.renamed());
        self.check_prefab(&prefab)?;
        match self.prefabs.get(name).cloned() {
            Some(old) if old != prefab => {
                self.check_prefab(&old)?;
                self.update_instances(name, &old, &prefab)?;
            }
            _ => {}
        }
        self.prefabs.insert(name.to_owned(), prefab);
        Ok(())
    }

    /// Makes a prefab from an entity and its children, which become an instance of it,
    /// unless they are a part of an instance of another prefab. This is also how the
    /// changes made to an instance go to its prefab, and so to the other instances, see
    /// [`World::set_prefab`].
    ///
    /// References to entities outside of the tree are not kept. An instance of
    /// another prefab in the tree becomes a part of this one.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - The entity at the top of the tree.
    ///
    /// # Errors
    ///
    /// Fails if the entity is dead or inside of an instance of this prefab, or if a
    /// component cannot be saved.
    pub fn save_prefab(&mut self, name: &str, root: Entity) -> Result<(), EcsError> {
        if !self.is_alive(root) {
            return Err(EcsError::DeadEntity(root));
        }
        if self.is_inside_instance(name, root) {
            return Err(EcsError::PrefabInsideItself(name.to_owned()));
        }
        let nodes = self.number_nodes(name, root);
        let prefab = self.capture(name, &nodes)?;
        self.check_prefab(&prefab)?;
        if let Some(old) = self.prefabs.get(name) {
            self.check_prefab(old)?;
        }
        let instance = self.get::<PrefabInstance>(root);
        let is_part = instance.is_some_and(|instance| instance.root != root);
        if !is_part {
            self.mark_tree(name, root, nodes)?;
        }
        self.set_prefab(name, prefab)
    }

    /// Returns the root of the new instance.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    ///
    /// # Errors
    ///
    /// Fails if there is no such prefab, or if a component cannot be read.
    pub fn spawn_prefab(&mut self, name: &str) -> Result<Entity, EcsError> {
        let root = self.spawn(())?;
        self.fill_prefab(name, root).inspect_err(|_| {
            self.despawn(root);
        })?;
        Ok(root)
    }

    /// Forgets a prefab, and returns it. `None` if there is none with this name. Its
    /// instances stay, but no longer follow anything.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    pub fn remove_prefab(&mut self, name: &str) -> Option<Prefab> {
        for (entity, _) in self.followers(name) {
            self.remove::<PrefabInstance>(entity);
        }
        self.prefabs.remove(name)
    }

    /// What was changed on an entity compared to its prefab, with the id of each
    /// component. Empty if it does not follow one.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot be read.
    pub fn prefab_changes(&self, entity: Entity) -> Result<Vec<(String, Change)>, EcsError> {
        match self.model_of(entity) {
            Some((node, members)) => self.changes_from(node, entity, &members),
            None => Ok(Vec::new()),
        }
    }

    /// Makes a component of an entity the same as in its prefab again. It is added
    /// or removed if needed. Returns `false` if this component does not follow a
    /// prefab, such as the parent of a whole instance, or if it is a relation that is
    /// no longer possible.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - Id of the component.
    ///
    /// # Errors
    ///
    /// Fails if the component of the prefab cannot be read.
    pub fn revert_to_prefab(&mut self, entity: Entity, component: &str) -> Result<bool, EcsError> {
        let Some((node, members)) = self.model_of(entity) else {
            return Ok(false);
        };
        let node = node.clone();
        if component == PrefabInstance::ID {
            return Ok(false);
        }
        if component == ChildOf::ID {
            let parent = node.parent.and_then(|parent| members.get(&parent));
            return Ok(parent.is_some_and(|parent| self.insert(entity, ChildOf(*parent)).is_ok()));
        }
        match node.components.get(component) {
            Some(saved) => self.insert_saved(entity, component, saved, &members),
            None => {
                self.remove_by_id(entity, component);
                Ok(true)
            }
        }
    }

    /// Turns an entity that was just spawned into the root of an instance.
    ///
    /// The prefab is checked first, so that a component whose type changed is found
    /// before anything is spawned.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - The entity.
    pub(crate) fn fill_prefab(&mut self, name: &str, root: Entity) -> Result<(), EcsError> {
        let prefab = self.prefabs.get(name).cloned();
        let prefab = prefab.ok_or_else(|| EcsError::UnknownPrefab(name.to_owned()))?;
        self.check_prefab(&prefab)?;
        self.mark_instance(name, root, Prefab::ROOT, root)?;
        let mut members = Members::from([(Prefab::ROOT, root)]);
        let order = prefab.tree_order().ok_or(EcsError::PrefabNotATree)?;
        self.spawn_nodes(name, root, &order[1..], &prefab, &mut members)?;
        for node in order {
            for (id, saved) in &prefab.nodes[&node].components {
                self.insert_saved(members[&node], id, saved, &members)?;
            }
        }
        Ok(())
    }

    /// Spawns nodes with nothing but their parent. `nodes` has parents first. Those
    /// whose parent has no entity are left out.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - Root of the instance.
    /// * `nodes` - The nodes to spawn.
    /// * `prefab` - The prefab.
    /// * `members` - The entity of each node of the instance.
    pub(super) fn spawn_nodes(
        &mut self,
        name: &str,
        root: Entity,
        nodes: &[u32],
        prefab: &Prefab,
        members: &mut Members,
    ) -> Result<(), EcsError> {
        self.components.register_builtin::<ChildOf>()?;
        for node in nodes {
            let parent = prefab.nodes[node].parent;
            if let Some(parent) = parent.and_then(|parent| members.get(&parent)) {
                let entity = self.spawn(ChildOf(*parent))?;
                self.mark_instance(name, entity, *node, root)?;
                members.insert(*node, entity);
            }
        }
        Ok(())
    }

    /// Makes entities an instance of a prefab. Those that were in this instance and are
    /// not in the tree anymore are on their own.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - Root of the instance.
    /// * `nodes` - Each entity of the tree, with its node.
    fn mark_tree(
        &mut self,
        name: &str,
        root: Entity,
        nodes: Vec<(Entity, u32)>,
    ) -> Result<(), EcsError> {
        for member in self.sources::<PrefabInstance>(root).to_vec() {
            self.remove::<PrefabInstance>(member);
        }
        for (entity, node) in nodes {
            self.mark_instance(name, entity, node, root)?;
        }
        Ok(())
    }

    /// Makes one entity follow a node of a prefab.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `entity` - The entity.
    /// * `node` - The node.
    /// * `root` - Root of the instance.
    fn mark_instance(
        &mut self,
        name: &str,
        entity: Entity,
        node: u32,
        root: Entity,
    ) -> Result<(), EcsError> {
        self.components.register_builtin::<PrefabInstance>()?;
        let instance = PrefabInstance {
            root,
            prefab: name.to_owned(),
            node,
        };
        self.insert(entity, instance).map(|_| ())
    }

    /// Reads every value once, so that an error is found before anything changes. The
    /// numbers of the nodes must leave some for new ones.
    ///
    /// # Arguments
    ///
    /// * `prefab` - The prefab.
    fn check_prefab(&self, prefab: &Prefab) -> Result<(), EcsError> {
        let last = prefab.nodes.keys().last().copied();
        let last = last.filter(|node| !is_node_number(*node));
        let next = Some(prefab.next_node).filter(|node| *node > Entity::MAX_INDEX);
        if let Some(number) = last.or(next) {
            return Err(EcsError::InvalidEntity(Prefab::reference(number)));
        }
        prefab.tree_order().ok_or(EcsError::PrefabNotATree)?;
        for (id, saved) in prefab.nodes.values().flat_map(|node| &node.components) {
            if [ChildOf::ID, PrefabInstance::ID].contains(&&**id) {
                let message = "it cannot be saved in a prefab".to_owned();
                return Err(invalid_value(id, message));
            }
            self.localize(id, saved, &Members::new())?;
        }
        Ok(())
    }

    /// Every entity that follows a prefab, with the root of its instance.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    pub(super) fn followers(&self, name: &str) -> Vec<(Entity, Entity)> {
        let query = self.query::<(Entity, &PrefabInstance)>();
        let followers = query.iter().filter(|(_, instance)| instance.prefab == name);
        followers
            .map(|(entity, instance)| (entity, instance.root))
            .collect()
    }

    /// Entities of an instance that follow a prefab.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - Root of the instance.
    pub(super) fn members_of(&self, name: &str, root: Entity) -> Members {
        let mut members = Members::new();
        for entity in self.sources::<PrefabInstance>(root) {
            let instance = self.get::<PrefabInstance>(*entity);
            if let Some(instance) = instance.filter(|instance| instance.prefab == name) {
                members.entry(instance.node).or_insert(*entity);
            }
        }
        members
    }

    /// Node that an entity follows, and the entities of its instance.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn model_of(&self, entity: Entity) -> Option<(&PrefabNode, Members)> {
        let instance = self.get::<PrefabInstance>(entity)?;
        let prefab = self.prefabs.get(&instance.prefab)?;
        let node = prefab.nodes.get(&instance.node)?;
        Some((node, self.members_of(&instance.prefab, instance.root)))
    }

    /// Whether an entity is a part of an instance of this prefab, or below one, but not
    /// the root of an instance.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `entity` - The entity.
    fn is_inside_instance(&self, name: &str, entity: Entity) -> bool {
        let root_of = |entity: Entity| {
            let instance = self.get::<PrefabInstance>(entity);
            let instance = instance.filter(|instance| instance.prefab == name);
            instance.map(|instance| instance.root)
        };
        let mut path = std::iter::successors(Some(entity), |entity| self.parent_of(*entity));
        root_of(entity) != Some(entity) && path.any(|entity| root_of(entity).is_some())
    }

    /// What was changed on an entity compared to a node.
    ///
    /// # Arguments
    ///
    /// * `node` - The node.
    /// * `entity` - The entity.
    /// * `members` - The entity of each node of the instance.
    pub(super) fn changes_from(
        &self,
        node: &PrefabNode,
        entity: Entity,
        members: &Members,
    ) -> Result<Vec<(String, Change)>, EcsError> {
        let mut added = self.saved_ids(entity);
        let mut changes = Vec::new();
        if let Some(parent) = node.parent
            && self.parent_of(entity).as_ref() != members.get(&parent)
        {
            changes.push((ChildOf::ID.to_owned(), Change::Field(String::new())));
        }
        for (id, saved) in &node.components {
            added.retain(|added| added != id);
            let Some(model) = self.localize(id, saved, members)? else {
                continue;
            };
            let Some(enabled) = self.is_enabled_by_id(entity, id) else {
                changes.push((id.clone(), Change::Removed));
                continue;
            };
            let fields = changed_fields(&model, &self.current_value(entity, id)?);
            changes.extend(
                fields
                    .into_iter()
                    .map(|path| (id.clone(), Change::Field(path))),
            );
            if enabled != saved.enabled {
                changes.push((id.clone(), Change::Enabled));
            }
        }
        changes.extend(added.into_iter().map(|id| (id.to_owned(), Change::Added)));
        Ok(changes)
    }

    /// The parent of an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub(super) fn parent_of(&self, entity: Entity) -> Option<Entity> {
        self.get::<ChildOf>(entity).map(|parent| parent.target())
    }

    /// Returns `false` for a relation that is not possible in this instance.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `id` - Id of the component.
    /// * `saved` - The component of the prefab.
    /// * `members` - The entity of each node of the instance.
    fn insert_saved(
        &mut self,
        entity: Entity,
        id: &str,
        saved: &SavedComponent,
        members: &Members,
    ) -> Result<bool, EcsError> {
        match self.localize(id, saved, members)? {
            Some(value) => self.insert_if_possible(entity, id, value, saved.enabled),
            None => Ok(false),
        }
    }

    /// The prefab and the changes made by hand can both be right but not work
    /// together, such as two entities that would depend on each other. The entity
    /// then keeps what it had, and this returns `false`.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `id` - Id of the component.
    /// * `value` - Value of the component, in the current version.
    /// * `enabled` - Whether the component is enabled.
    pub(super) fn insert_if_possible(
        &mut self,
        entity: Entity,
        id: &str,
        value: Value,
        enabled: bool,
    ) -> Result<bool, EcsError> {
        match self.insert_value(entity, id, value) {
            Err(EcsError::DeadTarget(_) | EcsError::RelationCycle { .. }) => Ok(false),
            result => {
                result?;
                self.set_enabled_by_id(entity, id, enabled);
                Ok(true)
            }
        }
    }

    /// Value of a saved component inside of an instance, in the current version.
    /// `None` for a relation whose target is not in the instance.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the component.
    /// * `saved` - The component of the prefab.
    /// * `members` - The entity of each node of the instance.
    pub(super) fn localize(
        &self,
        id: &str,
        saved: &SavedComponent,
        members: &Members,
    ) -> Result<Option<Value>, EcsError> {
        let map = |reference: Entity| {
            let entity = members.get(&reference.index());
            entity.copied().unwrap_or_default()
        };
        self.convert_inside(id, saved.value.clone(), saved.version, &map)
    }

    /// Brings a value to the current version of its component, and replaces each entity
    /// in it. `None` for a relation that loses its target.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the component.
    /// * `value` - The value.
    /// * `version` - Version that saved it.
    /// * `map` - Gives the entity that replaces another one, or the default one if there is none.
    fn convert_inside(
        &self,
        id: &str,
        value: Value,
        version: u32,
        map: &dyn Fn(Entity) -> Entity,
    ) -> Result<Option<Value>, EcsError> {
        let converted = self.convert(id, value, version, map)?;
        let has_target = converted.target != Some(Entity::default());
        Ok(has_target.then_some(converted.value))
    }

    /// Value of a component that the entity must have.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `id` - Id of the component.
    pub(super) fn current_value(&self, entity: Entity, id: &str) -> Result<Value, EcsError> {
        let value = self.value(entity, id);
        let value = value.unwrap_or_else(|| Err("the entity does not have it".to_owned()));
        value.map_err(|message| invalid_value(id, message))
    }

    /// Ids of the components that a prefab saves as they are.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    fn saved_ids(&self, entity: Entity) -> Vec<&'static str> {
        let ids = self.lasting_ids(entity).into_iter();
        ids.filter(|id| ![ChildOf::ID, PrefabInstance::ID].contains(id))
            .collect()
    }

    /// Gives a number to each entity of a tree, parents first. Those that already
    /// are in this prefab keep theirs, unless it is too large, which only comes from a
    /// broken file.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab.
    /// * `root` - The entity at the top of the tree.
    fn number_nodes(&self, name: &str, root: Entity) -> Vec<(Entity, u32)> {
        let members = self.members_of(name, root).into_iter();
        let known = members.filter(|(node, _)| is_node_number(*node));
        let known: HashMap<_, _> = known.map(|(node, entity)| (entity, node)).collect();
        let first_free = self.prefabs.get(name).map(Prefab::free_node);
        let last_known = known.values().max().copied().unwrap_or(Prefab::ROOT);
        let mut free = first_free.unwrap_or_default().max(last_known + 1)..;

        let mut nodes = vec![(root, Prefab::ROOT)];
        let mut position = 0;
        while let Some((parent, _)) = nodes.get(position).copied() {
            for child in self.sources::<ChildOf>(parent) {
                let node = known.get(child).copied().or_else(|| free.next());
                nodes.push((*child, node.expect("there are fewer entities than numbers")));
            }
            position += 1;
        }
        nodes
    }

    /// Makes a prefab from the current state of a tree.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the prefab, whose earlier version says which numbers were taken.
    /// * `nodes` - Each entity of the tree, with its node.
    fn capture(&self, name: &str, nodes: &[(Entity, u32)]) -> Result<Prefab, EcsError> {
        let numbers: HashMap<_, _> = nodes.iter().copied().collect();
        let map = |entity: Entity| {
            let node = numbers.get(&entity);
            node.map_or_else(Entity::default, |node| Prefab::reference(*node))
        };
        let mut prefab = Prefab::default();
        for (entity, node) in nodes {
            let parent = self.parent_of(*entity);
            let mut content = PrefabNode {
                parent: parent.and_then(|parent| numbers.get(&parent).copied()),
                ..PrefabNode::default()
            };
            for id in self.saved_ids(*entity) {
                let version = self.descriptor(id)?.version;
                let value = self.current_value(*entity, id)?;
                if let Some(value) = self.convert_inside(id, value, version, &map)? {
                    let enabled = self.is_enabled_by_id(*entity, id) == Some(true);
                    let saved = SavedComponent {
                        version,
                        enabled,
                        value,
                    };
                    content.components.insert(id.to_owned(), saved);
                }
            }
            prefab.nodes.insert(*node, content);
        }
        let used = self.prefabs.get(name).map(Prefab::free_node);
        prefab.next_node = prefab.free_node().max(used.unwrap_or_default());
        Ok(prefab)
    }
}

/// Whether a node can have this number, and leave one for the next node.
///
/// # Arguments
///
/// * `number` - The number.
fn is_node_number(number: u32) -> bool {
    number < Entity::MAX_INDEX
}
