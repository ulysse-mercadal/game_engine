use proc_macro2::TokenStream as Tokens;
use quote::{ToTokens, quote};
use syn::{Data, DeriveInput, Member};

/// Generates `fn schema()`, computed once per process by `Schema::<constructor>`.
pub fn schema_function(input: &DeriveInput, ecs: &Tokens, constructor: &Tokens) -> Tokens {
    let definition = input.to_token_stream().to_string();
    let offsets = field_members(&input.data);

    quote! {
        fn schema() -> #ecs::Schema {
            static SCHEMA: ::std::sync::OnceLock<#ecs::Schema> = ::std::sync::OnceLock::new();
            *SCHEMA.get_or_init(|| {
                #ecs::Schema::#constructor::<Self>(
                    #definition,
                    &[#(::core::mem::offset_of!(Self, #offsets)),*],
                )
            })
        }
    }
}

/// Fields whose offset can be read. Enums have none, their definition has to do.
fn field_members(data: &Data) -> Vec<Member> {
    match data {
        Data::Struct(data) => data.fields.members().collect(),
        Data::Enum(_) | Data::Union(_) => Vec::new(),
    }
}
