//! Derive macros for the `ecs` crate.

mod attributes;
mod token;

use attributes::Attributes;
use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Ident, LitStr, Member, Type, parse_macro_input};

/// Implements `ecs::Component`.
///
/// `#[component(id = "light.point")]` is required: this name identifies the
/// component in scenes and across plugin reloads. `version = 2` is optional,
/// and `migrate = path::to::function` handles data saved by older versions.
///
/// `relation = "despawn"` or `relation = "detach"` also implements `ecs::Relation`.
/// The first field is the target.
///
/// `always_active` keeps it visible to queries on an entity that is `ecs::Inactive`.
/// `transient` leaves it out of scenes, prefabs and copies.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
#[proc_macro_derive(Component, attributes(component))]
pub fn derive_component(input: TokenStream) -> TokenStream {
    expand(input, expand_component)
}

/// Implements `ecs::Resource`. `#[resource(id = "physics.gravity")]` is required.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
#[proc_macro_derive(Resource, attributes(resource))]
pub fn derive_resource(input: TokenStream) -> TokenStream {
    expand(input, expand_resource)
}

/// Implements `ecs::Event`.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
#[proc_macro_derive(Event)]
pub fn derive_event(input: TokenStream) -> TokenStream {
    expand(input, expand_event)
}

/// Expands to a `u64` that is different for each use, and that changes each time
/// the crate that contains it is compiled.
#[proc_macro]
pub fn unique_token(_: TokenStream) -> TokenStream {
    let token = token::unique_token();
    quote!(#token).into()
}

/// Runs a derive macro. An error becomes one of the compiler, at the right place.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
/// * `derive` - What writes the implementation.
fn expand(input: TokenStream, derive: fn(&DeriveInput) -> syn::Result<Tokens>) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    reject_generics(&input)
        .and_then(|()| derive(&input))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Writes the implementation of `Component`.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
fn expand_component(input: &DeriveInput) -> syn::Result<Tokens> {
    let attributes = Attributes::parse(
        input,
        "component",
        &[
            "id",
            "version",
            "migrate",
            "relation",
            "always_active",
            "transient",
        ],
    )?;
    let ecs = ecs_path();
    let name = &input.ident;
    let id = &attributes.id;
    let version = attributes.version;
    let schema = token::unique_token();
    let Attributes {
        always_active,
        transient,
        ..
    } = attributes;
    let relation = attributes.relation;
    let relation = relation.map(|rule| expand_relation(input, &rule, &ecs));
    let (rule, relation) = relation.transpose()?.unzip();
    let migrate = attributes.migrate.map(|function| {
        quote! {
            fn migrate(from: u32, old: #ecs::Value) -> ::core::result::Result<#ecs::Value, #ecs::MigrationError> {
                #function(from, old)
            }
        }
    });

    Ok(quote! {
        impl #ecs::Component for #name {
            const ID: &'static str = #id;
            const VERSION: u32 = #version;
            const SCHEMA: #ecs::Schema = #ecs::Schema::new(#schema);
            const ALWAYS_ACTIVE: bool = #always_active;
            const TRANSIENT: bool = #transient;
            #rule
            #migrate
        }

        #relation
    })
}

/// The rule of a relation, for `Component`, and the implementation of `Relation`.
///
/// The target is read in the span of its field, so that the error is on the field if it
/// has another type.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
/// * `rule` - What happens when the target dies.
/// * `ecs` - Path of the ECS crate.
fn expand_relation(
    input: &DeriveInput,
    rule: &LitStr,
    ecs: &Tokens,
) -> syn::Result<(Tokens, Tokens)> {
    let name = &input.ident;
    let rule = match rule.value().as_str() {
        "despawn" => quote!(Despawn),
        "detach" => quote!(Detach),
        _ => {
            return Err(syn::Error::new_spanned(
                rule,
                "expected \"despawn\" or \"detach\"",
            ));
        }
    };
    let (target, target_type) = first_field(input)?;
    let read = quote_spanned!(target_type.span()=> let target: #ecs::Entity = relation.#target;);
    let constant = quote! {
        const RELATION: ::core::option::Option<#ecs::RelationRule<Self>> =
            ::core::option::Option::Some(#ecs::RelationRule {
                on_target_despawn: #ecs::OnTargetDespawn::#rule,
                target: |relation| {
                    #read
                    target
                },
            });
    };
    let implementation = quote! {
        impl #ecs::Relation for #name {
            fn target(&self) -> #ecs::Entity {
                let relation = self;
                #read
                target
            }
        }
    };
    Ok((constant, implementation))
}

/// The first field of a struct, with its type.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
fn first_field(input: &DeriveInput) -> syn::Result<(Member, &Type)> {
    let field = match &input.data {
        Data::Struct(data) => data.fields.members().zip(&data.fields).next(),
        _ => None,
    };
    let field = field.map(|(member, field)| (member, &field.ty));
    field.ok_or_else(|| {
        syn::Error::new_spanned(&input.ident, "a relation needs a first field, its target")
    })
}

/// Writes the implementation of `Resource`.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
fn expand_resource(input: &DeriveInput) -> syn::Result<Tokens> {
    let attributes = Attributes::parse(input, "resource", &["id"])?;
    let ecs = ecs_path();
    let name = &input.ident;
    let id = &attributes.id;
    let schema = token::unique_token();

    Ok(quote! {
        impl #ecs::Resource for #name {
            const ID: &'static str = #id;
            const SCHEMA: #ecs::Schema = #ecs::Schema::new(#schema);
        }
    })
}

/// Writes the implementation of `Event`.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
fn expand_event(input: &DeriveInput) -> syn::Result<Tokens> {
    let ecs = ecs_path();
    let name = &input.ident;
    let schema = token::unique_token();

    Ok(quote! {
        impl #ecs::Event for #name {
            const SCHEMA: #ecs::Schema = #ecs::Schema::new(#schema);
        }
    })
}

/// Refuses a type that has generic parameters.
///
/// # Arguments
///
/// * `input` - The type that has the attribute.
fn reject_generics(input: &DeriveInput) -> syn::Result<()> {
    if input.generics.params.is_empty() {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        &input.generics,
        "this type cannot be generic, it needs a single definition",
    ))
}

/// Path to the `ecs` crate, whether it is used directly or through `engine_api`.
fn ecs_path() -> Tokens {
    if let Ok(found) = crate_name("ecs") {
        return absolute_path(&found, "ecs");
    }
    match crate_name("engine_api") {
        Ok(found) => {
            let engine_api = absolute_path(&found, "engine_api");
            quote!(#engine_api::ecs)
        }
        Err(_) => quote!(::ecs),
    }
}

/// Path of a crate, under the name that `Cargo.toml` gives it.
///
/// # Arguments
///
/// * `found` - What was found in `Cargo.toml`.
/// * `original` - The real name of the crate.
fn absolute_path(found: &FoundCrate, original: &str) -> Tokens {
    let name = match found {
        FoundCrate::Itself => original,
        FoundCrate::Name(name) => name,
    };
    let ident = Ident::new(name, Span::call_site());
    quote!(::#ident)
}
