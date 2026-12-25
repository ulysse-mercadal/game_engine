use crate::component::Component;
use crate::query::QueryData;
use crate::resource::Resource;
use crate::schema::Definition;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Component(&'static str),
    Resource(&'static str),
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Component(id) => write!(f, "component `{id}`"),
            Self::Resource(id) => write!(f, "resource `{id}`"),
        }
    }
}

/// What a system reads and writes. Two systems whose accesses do not conflict
/// may run at the same time.
#[derive(Clone, Default, Debug)]
pub struct Access {
    reads: Vec<Target>,
    writes: Vec<Target>,
    definitions: Vec<Definition>,
}

impl Access {
    /// Declares nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares everything a query needs, such as `query::<(&mut Position, &Velocity)>()`.
    pub fn query<D: QueryData>(mut self) -> Self {
        let query = Self::of_query::<D>();
        for definition in &query.definitions {
            self.define(*definition);
        }
        for (target, write) in query.targets() {
            if write {
                self.add_write(target);
            } else {
                self.add_read(target);
            }
        }
        self
    }

    /// Panics if the query borrows a component twice, once to write it.
    fn of_query<D: QueryData>() -> Self {
        let mut access = Self::default();
        D::declare(&mut access);
        let twice = access.writes.iter().enumerate().find(|(i, target)| {
            access.reads.contains(target) || access.writes[i + 1..].contains(target)
        });
        if let Some((_, target)) = twice {
            panic!("a query cannot write {target} and use it a second time");
        }
        access
    }

    fn targets(&self) -> impl Iterator<Item = (Target, bool)> + '_ {
        let reads = self.reads.iter().map(|target| (*target, false));
        let writes = self.writes.iter().map(|target| (*target, true));
        reads.chain(writes)
    }

    /// Declares that a resource is read.
    pub fn read_resource<R: Resource>(mut self) -> Self {
        self.define(Definition::resource::<R>());
        self.add_read(Target::Resource(R::ID));
        self
    }

    /// Declares that a resource is read and changed.
    pub fn write_resource<R: Resource>(mut self) -> Self {
        self.define(Definition::resource::<R>());
        self.add_write(Target::Resource(R::ID));
        self
    }

    /// The types it is about, as this code knows them.
    pub fn definitions(&self) -> &[Definition] {
        &self.definitions
    }

    /// Whether two systems with these accesses cannot run at the same time: one writes
    /// what the other uses.
    ///
    /// # Arguments
    ///
    /// * `other` - The other access.
    pub fn conflicts_with(&self, other: &Self) -> bool {
        self.writes.iter().any(|target| other.touches(target))
            || other.writes.iter().any(|target| self.touches(target))
    }

    /// Whether a component is read or changed.
    pub(crate) fn has_component<T: Component>(&self) -> bool {
        self.touches(&Target::Component(T::ID))
    }

    pub(crate) fn read_component<T: Component>(&mut self) {
        self.define(Definition::component::<T>());
        self.add_read(Target::Component(T::ID));
    }

    /// Keeps duplicates, for [`Access::of_query`] to find them.
    pub(crate) fn write_component<T: Component>(&mut self) {
        self.define(Definition::component::<T>());
        self.writes.push(Target::Component(T::ID));
    }

    /// First access requested by `other` that is not declared here.
    ///
    /// # Arguments
    ///
    /// * `other` - What is asked for.
    pub(crate) fn first_missing(&self, other: &Self) -> Option<MissingAccess> {
        let write = other
            .writes
            .iter()
            .find(|target| !self.writes.contains(target));
        if let Some(target) = write {
            return Some(MissingAccess {
                target: *target,
                write: true,
            });
        }
        let read = other.reads.iter().find(|target| !self.touches(target));
        read.map(|target| MissingAccess {
            target: *target,
            write: false,
        })
    }

    /// Remembers the definition of a component or a resource, once.
    ///
    /// # Arguments
    ///
    /// * `definition` - The definition.
    fn define(&mut self, definition: Definition) {
        if !self.definitions.contains(&definition) {
            self.definitions.push(definition);
        }
    }

    /// Whether this is read or written.
    ///
    /// # Arguments
    ///
    /// * `target` - The resource or the component.
    fn touches(&self, target: &Target) -> bool {
        self.reads.contains(target) || self.writes.contains(target)
    }

    /// Declares that this is read, once.
    ///
    /// # Arguments
    ///
    /// * `target` - The resource or the component.
    fn add_read(&mut self, target: Target) {
        if !self.reads.contains(&target) {
            self.reads.push(target);
        }
    }

    /// Declares that this is written, once.
    ///
    /// # Arguments
    ///
    /// * `target` - The resource or the component.
    fn add_write(&mut self, target: Target) {
        if !self.writes.contains(&target) {
            self.writes.push(target);
        }
    }
}

pub(crate) struct MissingAccess {
    target: Target,
    write: bool,
}

impl fmt::Display for MissingAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = if self.write { "writes" } else { "reads" };
        write!(f, "{action} {}", self.target)
    }
}
