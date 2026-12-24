use crate::component::Component;
use crate::query::QueryData;
use crate::resource::Resource;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Component(&'static str),
    Resource(&'static str),
}

/// What a system reads and writes. Two systems whose accesses do not conflict
/// may run at the same time.
#[derive(Clone, Default, Debug)]
pub struct Access {
    reads: Vec<Target>,
    writes: Vec<Target>,
}

impl Access {
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares everything a query needs, such as `query::<(&mut Position, &Velocity)>()`.
    pub fn query<D: QueryData>(mut self) -> Self {
        D::declare(&mut self);
        self
    }

    pub fn read_resource<R: Resource>(mut self) -> Self {
        self.add_read(Target::Resource(R::ID));
        self
    }

    pub fn write_resource<R: Resource>(mut self) -> Self {
        self.add_write(Target::Resource(R::ID));
        self
    }

    pub fn conflicts_with(&self, other: &Self) -> bool {
        self.writes.iter().any(|target| other.touches(target))
            || other.writes.iter().any(|target| self.touches(target))
    }

    pub(crate) fn read_component<T: Component>(&mut self) {
        self.add_read(Target::Component(T::ID));
    }

    pub(crate) fn write_component<T: Component>(&mut self) {
        self.add_write(Target::Component(T::ID));
    }

    /// First access requested by `other` that is not declared here.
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

    fn touches(&self, target: &Target) -> bool {
        self.reads.contains(target) || self.writes.contains(target)
    }

    fn add_read(&mut self, target: Target) {
        if !self.reads.contains(&target) {
            self.reads.push(target);
        }
    }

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
        match self.target {
            Target::Component(id) => write!(f, "{action} component `{id}`"),
            Target::Resource(id) => write!(f, "{action} resource `{id}`"),
        }
    }
}
