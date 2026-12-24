//! Derive macros for the `ecs` crate.

mod attributes;

use attributes::Attributes;
use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream as Tokens};
use quote::quote;
use syn::{DeriveInput, Ident, parse_macro_input};

/// Implements `ecs::Component`.
///
/// `#[component(id = "light.point")]` is required: this name identifies the
/// component in scenes and across plugin reloads. `version = 2` is optional,
/// and `migrate = path::to::function` handles data saved by older versions.
#[proc_macro_derive(Component, attributes(component))]
pub fn derive_component(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_component(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_component(input: &DeriveInput) -> syn::Result<Tokens> {
    let attributes = Attributes::parse(input)?;
    reject_generics(input)?;

    let ecs = ecs_path();
    let name = &input.ident;
    let id = &attributes.id;
    let version = attributes.version;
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

            fn schema() -> #ecs::Schema {
                static SCHEMA: ::std::sync::OnceLock<#ecs::Schema> = ::std::sync::OnceLock::new();
                *SCHEMA.get_or_init(#ecs::Schema::of::<Self>)
            }

            #migrate
        }
    })
}

fn reject_generics(input: &DeriveInput) -> syn::Result<()> {
    if input.generics.params.is_empty() {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        &input.generics,
        "a component cannot be generic: its id would be shared by several types",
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

fn absolute_path(found: &FoundCrate, original: &str) -> Tokens {
    let name = match found {
        FoundCrate::Itself => original,
        FoundCrate::Name(name) => name,
    };
    let ident = Ident::new(name, Span::call_site());
    quote!(::#ident)
}
