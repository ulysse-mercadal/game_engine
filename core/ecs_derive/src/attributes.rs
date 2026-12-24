use syn::{DeriveInput, Error, LitInt, LitStr, Path, Result};

/// Content of `#[component(...)]`.
pub struct Attributes {
    pub id: String,
    pub version: u32,
    pub migrate: Option<Path>,
}

impl Attributes {
    pub fn parse(input: &DeriveInput) -> Result<Self> {
        let mut id = None;
        let mut version = 1;
        let mut migrate = None;

        for attribute in &input.attrs {
            if !attribute.path().is_ident("component") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("id") {
                    id = Some(parse_id(&meta.value()?.parse()?)?);
                } else if meta.path.is_ident("version") {
                    version = parse_version(&meta.value()?.parse()?)?;
                } else if meta.path.is_ident("migrate") {
                    migrate = Some(meta.value()?.parse()?);
                } else {
                    return Err(meta.error("expected `id`, `version` or `migrate`"));
                }
                Ok(())
            })?;
        }

        let id = id.ok_or_else(|| {
            Error::new_spanned(
                &input.ident,
                "missing component id, add `#[component(id = \"feature.name\")]`",
            )
        })?;
        Ok(Self {
            id,
            version,
            migrate,
        })
    }
}

fn parse_id(literal: &LitStr) -> Result<String> {
    let id = literal.value();
    if id.is_empty() {
        return Err(Error::new_spanned(
            literal,
            "the component id cannot be empty",
        ));
    }
    Ok(id)
}

fn parse_version(literal: &LitInt) -> Result<u32> {
    match literal.base10_parse()? {
        0 => Err(Error::new_spanned(literal, "versions start at 1")),
        version => Ok(version),
    }
}
