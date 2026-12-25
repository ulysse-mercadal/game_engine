use syn::visit::{self, Visit};
use syn::{
    Attribute, Block, File, ForeignItemFn, ImplItemFn, ItemFn, ItemImpl, ItemTrait, Signature,
    TraitItemFn, Visibility,
};

/// A function, wherever it is declared.
pub struct Function<'ast> {
    pub attributes: &'ast [Attribute],
    pub signature: &'ast Signature,
    /// Nothing for a method that a trait only declares.
    pub body: Option<&'ast Block>,
    pub is_public: bool,
    /// Whether the documentation is the one of a trait, which is not repeated.
    pub is_inherited: bool,
}

/// Lists the functions of a file, those inside other functions included.
///
/// # Arguments
///
/// * `file` - The file to go through.
pub fn all(file: &File) -> Vec<Function<'_>> {
    let mut finder = Finder::default();
    finder.visit_file(file);
    finder.found
}

/// Goes through a file to collect its functions.
#[derive(Default)]
struct Finder<'ast> {
    found: Vec<Function<'ast>>,
    is_in_trait_impl: bool,
    is_in_public_trait: bool,
}

impl<'ast> Visit<'ast> for Finder<'ast> {
    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        self.found.push(Function {
            attributes: &function.attrs,
            signature: &function.sig,
            body: Some(&function.block),
            is_public: is_public(&function.vis),
            is_inherited: false,
        });
        visit::visit_item_fn(self, function);
    }

    fn visit_item_impl(&mut self, block: &'ast ItemImpl) {
        let outside = std::mem::replace(&mut self.is_in_trait_impl, block.trait_.is_some());
        visit::visit_item_impl(self, block);
        self.is_in_trait_impl = outside;
    }

    fn visit_impl_item_fn(&mut self, function: &'ast ImplItemFn) {
        self.found.push(Function {
            attributes: &function.attrs,
            signature: &function.sig,
            body: Some(&function.block),
            is_public: is_public(&function.vis),
            is_inherited: self.is_in_trait_impl,
        });
        visit::visit_impl_item_fn(self, function);
    }

    fn visit_foreign_item_fn(&mut self, function: &'ast ForeignItemFn) {
        self.found.push(Function {
            attributes: &function.attrs,
            signature: &function.sig,
            body: None,
            is_public: is_public(&function.vis),
            is_inherited: false,
        });
    }

    fn visit_item_trait(&mut self, declaration: &'ast ItemTrait) {
        let is_public = is_public(&declaration.vis);
        let outside = std::mem::replace(&mut self.is_in_public_trait, is_public);
        visit::visit_item_trait(self, declaration);
        self.is_in_public_trait = outside;
    }

    fn visit_trait_item_fn(&mut self, function: &'ast TraitItemFn) {
        self.found.push(Function {
            attributes: &function.attrs,
            signature: &function.sig,
            body: function.default.as_ref(),
            is_public: self.is_in_public_trait,
            is_inherited: false,
        });
        visit::visit_trait_item_fn(self, function);
    }
}

/// Whether other crates can use an item, as far as its own declaration tells.
///
/// # Arguments
///
/// * `visibility` - What is written in front of the item.
fn is_public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}
