use bevy_reflect::enums::VariantInfo;
use bevy_reflect::{Type, TypeInfo, Typed};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Fingerprint of a type's shape: size, alignment, field names and types.
///
/// Rust gives a type the same `TypeId` after its fields change, so this is what
/// stops a reloaded plugin from reading data laid out by its previous version.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Schema(u64);

impl Schema {
    pub fn of<T: Typed>() -> Self {
        let mut walker = Walker::default();
        size_of::<T>().hash(&mut walker.hasher);
        align_of::<T>().hash(&mut walker.hasher);
        walker.visit(T::type_info());
        Self(walker.hasher.finish())
    }
}

#[derive(Default)]
struct Walker {
    hasher: DefaultHasher,
    /// Types being visited, to stop on recursive ones.
    path: Vec<Type>,
}

impl Walker {
    fn visit(&mut self, info: &'static TypeInfo) {
        info.type_path().hash(&mut self.hasher);
        if self.path.contains(info.ty()) {
            return;
        }
        self.path.push(*info.ty());
        self.visit_content(info);
        self.path.pop();
    }

    fn visit_content(&mut self, info: &'static TypeInfo) {
        match info {
            TypeInfo::Struct(info) => {
                for field in info.iter() {
                    self.visit_field(field.name(), field.type_path(), field.type_info());
                }
            }
            TypeInfo::TupleStruct(info) => {
                for field in info.iter() {
                    self.visit_field("", field.type_path(), field.type_info());
                }
            }
            TypeInfo::Tuple(info) => {
                for field in info.iter() {
                    self.visit_field("", field.type_path(), field.type_info());
                }
            }
            TypeInfo::List(info) => self.visit_optional(info.item_info()),
            TypeInfo::Array(info) => {
                info.capacity().hash(&mut self.hasher);
                self.visit_optional(info.item_info());
            }
            TypeInfo::Map(info) => {
                self.visit_optional(info.key_info());
                self.visit_optional(info.value_info());
            }
            TypeInfo::Set(info) => info.value_ty().path().hash(&mut self.hasher),
            TypeInfo::Enum(info) => {
                for variant in info.iter() {
                    self.visit_variant(variant);
                }
            }
            TypeInfo::Opaque(_) => {}
        }
    }

    fn visit_variant(&mut self, variant: &'static VariantInfo) {
        variant.name().hash(&mut self.hasher);
        match variant {
            VariantInfo::Struct(info) => {
                for field in info.iter() {
                    self.visit_field(field.name(), field.type_path(), field.type_info());
                }
            }
            VariantInfo::Tuple(info) => {
                for field in info.iter() {
                    self.visit_field("", field.type_path(), field.type_info());
                }
            }
            VariantInfo::Unit(_) => {}
        }
    }

    fn visit_field(&mut self, name: &str, type_path: &str, info: Option<&'static TypeInfo>) {
        name.hash(&mut self.hasher);
        type_path.hash(&mut self.hasher);
        self.visit_optional(info);
    }

    fn visit_optional(&mut self, info: Option<&'static TypeInfo>) {
        if let Some(info) = info {
            self.visit(info);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::Reflect;

    mod before {
        use super::*;

        #[derive(Reflect)]
        #[type_path = "test"]
        pub struct Inner {
            pub a: u32,
        }

        #[derive(Reflect)]
        #[type_path = "test"]
        pub struct Outer {
            pub inner: Inner,
        }
    }

    mod after {
        use super::*;

        #[derive(Reflect)]
        #[type_path = "test"]
        pub struct Inner {
            pub b: u32,
        }

        #[derive(Reflect)]
        #[type_path = "test"]
        pub struct Outer {
            pub inner: Inner,
        }
    }

    #[test]
    fn nested_change_is_detected() {
        assert_ne!(Schema::of::<before::Outer>(), Schema::of::<after::Outer>());
    }

    #[test]
    fn schema_is_stable() {
        assert_eq!(Schema::of::<before::Outer>(), Schema::of::<before::Outer>());
    }
}
