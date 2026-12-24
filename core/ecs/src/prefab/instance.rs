use super::changes::{changed_fields, merge};
use super::{Change, Members, Prefab, PrefabInstance, PrefabNode, SavedComponent};
use crate::component::{Component, Value};
use crate::entity::Entity;
use crate::error::EcsError;
use crate::relation::ChildOf;
use crate::world::{World, invalid_value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Prefabs.
impl World {
    pub fn prefab(&self, name: &str) -> Option<&Prefab> {
        self.prefabs.get(name)
    }

    pub fn prefabs(&self) -> impl Iterator<Item = (&str, &Prefab)> {
        self.prefabs.iter().map(|(name, prefab)| (&**name, prefab))
    }

    /// Adds a prefab, or replaces it and updates its instances. They follow each
    /// field, component and node that changed, except those that no longer matched
    /// the previous version. Lists and maps count as a single field.
    ///
    /// Nothing changes on error, which means that a component is unknown or that
    /// its value is not valid.
    pub fn set_prefab(&mut self, name: &str, prefab: Prefab) -> Result<(), EcsError> {
        self.check_prefab(&prefab)?;
        let old = self.prefabs.insert(name.to_owned(), prefab.clone());
        let Some(old) = old.filter(|old| *old != prefab) else {
            return Ok(());
        };
        for (root, members) in self.instances_of(name) {
            self.update_instance(name, root, members, &old, &prefab)?;
        }
        Ok(())
    }

    /// Makes a prefab from an entity and its children, which become an instance of
    /// it. This is also how the changes made to an instance go to its prefab, and so
    /// to the other instances.
    ///
    /// References to entities outside of the tree are not kept. An instance of
    /// another prefab in the tree becomes a part of this one.
    pub fn save_prefab(&mut self, name: &str, root: Entity) -> Result<(), EcsError> {
        if !self.is_alive(root) {
            return Err(EcsError::DeadEntity(root));
        }
        let nodes = self.number_nodes(name, root);
        let prefab = self.capture(root, &nodes)?;
        self.check_prefab(&prefab)?;
        for (entity, node) in &nodes {
            self.mark_instance(name, *entity, *node, root)?;
        }
        self.set_prefab(name, prefab)
    }

    /// Returns the root of the new instance.
    pub fn spawn_prefab(&mut self, name: &str) -> Result<Entity, EcsError> {
        let root = self.spawn(())?;
        self.fill_prefab(name, root).inspect_err(|_| {
            self.despawn(root);
        })?;
        Ok(root)
    }

    /// Forgets a prefab. Its instances stay, but no longer follow anything.
    pub fn remove_prefab(&mut self, name: &str) -> Option<Prefab> {
        self.prefabs.remove(name)
    }

    /// What was changed on an entity compared to its prefab, with the id of each
    /// component. Empty if it does not follow one.
    pub fn prefab_changes(&self, entity: Entity) -> Result<Vec<(String, Change)>, EcsError> {
        let Some((node, members)) = self.model_of(entity) else {
            return Ok(Vec::new());
        };
        let current = self.components_of(entity, &members);
        let mut changes = Vec::new();
        for (id, saved) in &node.components {
            if !current.contains(&&**id) {
                changes.push((id.clone(), Change::Removed));
                continue;
            }
            let model = self.localize(id, saved, &members)?;
            let fields = changed_fields(&model, &self.current_value(entity, id)?);
            changes.extend(
                fields
                    .into_iter()
                    .map(|path| (id.clone(), Change::Field(path))),
            );
            if self.is_enabled_by_id(entity, id) != Some(saved.enabled) {
                changes.push((id.clone(), Change::Enabled));
            }
        }
        let added = current
            .into_iter()
            .filter(|id| !node.components.contains_key(*id));
        changes.extend(added.map(|id| (id.to_owned(), Change::Added)));
        Ok(changes)
    }

    /// Makes a component of an entity the same as in its prefab again. It is added
    /// or removed if needed. Returns `false` if the entity does not follow a prefab.
    pub fn revert_to_prefab(&mut self, entity: Entity, component: &str) -> Result<bool, EcsError> {
        let Some((node, members)) = self.model_of(entity) else {
            return Ok(false);
        };
        match node.components.get(component).cloned() {
            Some(saved) => self.insert_saved(entity, component, &saved, &members)?,
            None => self.remove_by_id(entity, component),
        }
        Ok(true)
    }

    /// Turns an entity that was just spawned into the root of an instance.
    pub(crate) fn fill_prefab(&mut self, name: &str, root: Entity) -> Result<(), EcsError> {
        let prefab = self.prefabs.get(name).cloned();
        let prefab = prefab.ok_or_else(|| EcsError::UnknownPrefab(name.to_owned()))?;
        let mut members = Members::from([(Prefab::ROOT, root)]);
        for node in prefab.nodes.keys().filter(|node| **node != Prefab::ROOT) {
            members.insert(*node, self.spawn(())?);
        }
        let filled = self.fill_nodes(name, root, &prefab.nodes, &members);
        if filled.is_err() {
            for entity in members.into_values().filter(|entity| *entity != root) {
                self.despawn(entity);
            }
        }
        filled
    }

    fn fill_nodes<'a>(
        &mut self,
        name: &str,
        root: Entity,
        nodes: impl IntoIterator<Item = (&'a u32, &'a PrefabNode)>,
        members: &Members,
    ) -> Result<(), EcsError> {
        for (node, content) in nodes {
            let entity = members[node];
            self.mark_instance(name, entity, *node, root)?;
            for (id, saved) in &content.components {
                self.insert_saved(entity, id, saved, members)?;
            }
        }
        Ok(())
    }

    fn mark_instance(
        &mut self,
        name: &str,
        entity: Entity,
        node: u32,
        root: Entity,
    ) -> Result<(), EcsError> {
        self.components.register_builtin::<PrefabInstance>()?;
        let instance = PrefabInstance {
            prefab: name.to_owned(),
            node,
            root,
        };
        self.insert(entity, instance).map(|_| ())
    }

    /// Reads every value once, so that an error is found before anything changes.
    fn check_prefab(&self, prefab: &Prefab) -> Result<(), EcsError> {
        if !prefab.nodes.contains_key(&Prefab::ROOT) {
            return Err(EcsError::PrefabWithoutRoot);
        }
        let components = prefab.nodes.values().flat_map(|node| &node.components);
        for (id, saved) in components {
            self.localize(id, saved, &Members::new())?;
        }
        Ok(())
    }

    /// Entities of each instance of a prefab, by root.
    fn instances_of(&self, name: &str) -> BTreeMap<Entity, Members> {
        let mut instances = BTreeMap::<_, Members>::new();
        for (entity, instance) in &self.query::<(Entity, &PrefabInstance)>() {
            if instance.prefab == name {
                let members = instances.entry(instance.root).or_default();
                members.entry(instance.node).or_insert(entity);
            }
        }
        instances
    }

    /// Node that an entity follows, and the entities of its instance.
    fn model_of(&self, entity: Entity) -> Option<(&PrefabNode, Members)> {
        let instance = self.get::<PrefabInstance>(entity)?.clone();
        let node = self
            .prefabs
            .get(&instance.prefab)?
            .nodes
            .get(&instance.node)?;
        let mut instances = self.instances_of(&instance.prefab);
        Some((node, instances.remove(&instance.root).unwrap_or_default()))
    }

    fn update_instance(
        &mut self,
        name: &str,
        root: Entity,
        mut members: Members,
        old: &Prefab,
        new: &Prefab,
    ) -> Result<(), EcsError> {
        // A node that was there before but has no entity was removed by hand.
        let is_new = |node: &u32| !old.nodes.contains_key(node) && !members.contains_key(node);
        let added: Vec<_> = new.nodes.keys().copied().filter(is_new).collect();
        let kept: Vec<_> = members
            .iter()
            .map(|(node, entity)| (*node, *entity))
            .collect();
        for node in &added {
            members.insert(*node, self.spawn(())?);
        }
        for node in added {
            let filled = self.fill_nodes(name, root, [(&node, &new.nodes[&node])], &members);
            match filled {
                // What it depends on was removed by hand.
                Err(EcsError::DeadTarget(_)) => {
                    self.despawn(members[&node]);
                }
                filled => filled?,
            }
        }
        for (node, entity) in &kept {
            if let (Some(old), Some(new)) = (old.nodes.get(node), new.nodes.get(node)) {
                self.update_node(*entity, &members, old, new)?;
            }
        }
        // At the end, since some of their children may have moved elsewhere.
        for (_, entity) in kept
            .iter()
            .filter(|(node, _)| !new.nodes.contains_key(node))
        {
            self.despawn(*entity);
        }
        Ok(())
    }

    fn update_node(
        &mut self,
        entity: Entity,
        members: &Members,
        old: &PrefabNode,
        new: &PrefabNode,
    ) -> Result<(), EcsError> {
        let ids: BTreeSet<_> = old.components.keys().chain(new.components.keys()).collect();
        for id in ids {
            let (old, new) = (old.components.get(id), new.components.get(id));
            if old == new || !self.is_alive(entity) {
                continue;
            }
            let has = self.is_enabled_by_id(entity, id).is_some();
            match (old, new) {
                (Some(old), Some(new)) if has => {
                    self.update_component(entity, id, members, old, new)?;
                }
                (None, Some(new)) if !has => {
                    allow_impossible_link(self.insert_saved(entity, id, new, members))?;
                }
                (Some(old), None) if has && self.is_same(entity, id, old, members)? => {
                    self.remove_by_id(entity, id);
                }
                // Added or removed by hand.
                _ => {}
            }
        }
        Ok(())
    }

    fn update_component(
        &mut self,
        entity: Entity,
        id: &str,
        members: &Members,
        old: &SavedComponent,
        new: &SavedComponent,
    ) -> Result<(), EcsError> {
        let old_value = self.localize(id, old, members)?;
        let new_value = self.localize(id, new, members)?;
        let current = self.current_value(entity, id)?;
        let merged = merge(&old_value, &new_value, &current);
        if merged != current {
            allow_impossible_link(self.insert_value(entity, id, merged))?;
        }
        if self.is_enabled_by_id(entity, id) == Some(old.enabled) {
            self.set_enabled_by_id(entity, id, new.enabled);
        }
        Ok(())
    }

    fn is_same(
        &self,
        entity: Entity,
        id: &str,
        saved: &SavedComponent,
        members: &Members,
    ) -> Result<bool, EcsError> {
        let is_same_value = self.localize(id, saved, members)? == self.current_value(entity, id)?;
        Ok(is_same_value && self.is_enabled_by_id(entity, id) == Some(saved.enabled))
    }

    fn insert_saved(
        &mut self,
        entity: Entity,
        id: &str,
        saved: &SavedComponent,
        members: &Members,
    ) -> Result<(), EcsError> {
        let value = self.localize(id, saved, members)?;
        self.insert_value(entity, id, value)?;
        self.set_enabled_by_id(entity, id, saved.enabled);
        Ok(())
    }

    /// Value of a saved component inside of an instance, in the current version.
    fn localize(
        &self,
        id: &str,
        saved: &SavedComponent,
        members: &Members,
    ) -> Result<Value, EcsError> {
        let map = |reference: Entity| {
            let entity = members.get(&reference.index()).copied();
            entity
                .filter(|_| reference != Entity::default())
                .unwrap_or_default()
        };
        self.convert(id, saved.value.clone(), saved.version, &map)
    }

    fn current_value(&self, entity: Entity, id: &str) -> Result<Value, EcsError> {
        let value = self.value(entity, id);
        let value = value.unwrap_or_else(|| Err("the entity does not have it".to_owned()));
        value.map_err(|message| invalid_value(id, message))
    }

    /// Ids of the components that a prefab would save.
    fn components_of(&self, entity: Entity, members: &Members) -> Vec<&'static str> {
        let is_root = members.get(&Prefab::ROOT) == Some(&entity);
        let ids = self.component_ids(entity).into_iter();
        // Where the instance is belongs to the scene.
        ids.filter(|id| *id != PrefabInstance::ID && !(is_root && *id == ChildOf::ID))
            .collect()
    }

    /// Gives a number to each entity of a tree, parents first. Those that already
    /// are in this prefab keep theirs.
    fn number_nodes(&self, name: &str, root: Entity) -> Vec<(Entity, u32)> {
        let known = self.instances_of(name).remove(&root).unwrap_or_default();
        let known: HashMap<_, _> = known
            .iter()
            .map(|(node, entity)| (*entity, *node))
            .collect();
        let used = self.prefabs.get(name).map(|prefab| prefab.nodes.keys());
        let last = used.into_iter().flatten().chain(known.values()).max();
        let mut next = last.copied().unwrap_or(Prefab::ROOT) + 1;

        let mut nodes = vec![(root, Prefab::ROOT)];
        let mut position = 0;
        while let Some((parent, _)) = nodes.get(position).copied() {
            for child in self.sources::<ChildOf>(parent) {
                let node = known.get(child).copied().unwrap_or_else(|| {
                    next += 1;
                    next - 1
                });
                nodes.push((*child, node));
            }
            position += 1;
        }
        nodes
    }

    fn capture(&self, root: Entity, nodes: &[(Entity, u32)]) -> Result<Prefab, EcsError> {
        let numbers: HashMap<_, _> = nodes.iter().copied().collect();
        let map = |entity: Entity| {
            let node = numbers.get(&entity);
            node.map_or_else(Entity::default, |node| Prefab::reference(*node))
        };
        let members = Members::from([(Prefab::ROOT, root)]);
        let mut prefab = Prefab::default();
        for (entity, node) in nodes {
            let mut content = PrefabNode::default();
            for id in self.components_of(*entity, &members) {
                let version = self.descriptor(id)?.version;
                let value = self.current_value(*entity, id)?;
                let saved = SavedComponent {
                    version,
                    enabled: self.is_enabled_by_id(*entity, id) == Some(true),
                    value: self.convert(id, value, version, &map)?,
                };
                content.components.insert(id.to_owned(), saved);
            }
            prefab.nodes.insert(*node, content);
        }
        Ok(prefab)
    }
}

/// The prefab and the changes made by hand can both be right but not work together,
/// such as two entities that become the parent of each other. The entity then keeps
/// what it had.
fn allow_impossible_link(result: Result<(), EcsError>) -> Result<(), EcsError> {
    match result {
        Err(EcsError::DeadTarget(_) | EcsError::RelationCycle { .. }) => Ok(()),
        result => result,
    }
}
