use syn::meta::ParseNestedMeta;
use syn::{DeriveInput, Error, LitInt, LitStr, Path, Result};

/// Content of `#[component(...)]` or `#[resource(...)]`.
pub struct Attributes {
    pub id: String,
    pub version: u32,
    pub migrate: Option<Path>,
    pub relation: Option<LitStr>,
    pub always_active: bool,
    pub transient: bool,
}

impl Attributes {
    /// Reads the attribute called `name`, which only accepts the keys in `allowed`.
    pub fn parse(input: &DeriveInput, name: &str, allowed: &[&str]) -> Result<Self> {
        let mut attributes = Self {
            id: String::new(),
            version: 1,
            migrate: None,
            relation: None,
            always_active: false,
            transient: false,
        };
        for attribute in &input.attrs {
            if attribute.path().is_ident(name) {
                attribute.parse_nested_meta(|meta| attributes.read(&meta, allowed))?;
            }
        }
        if attributes.id.is_empty() {
            return Err(Error::new_spanned(
                &input.ident,
                format!("missing id, add `#[{name}(id = \"feature.name\")]`"),
            ));
        }
        Ok(attributes)
    }

    fn read(&mut self, meta: &ParseNestedMeta<'_>, allowed: &[&str]) -> Result<()> {
        let Some(key) = allowed.iter().find(|key| meta.path.is_ident(key)) else {
            return Err(meta.error(format!("expected one of: {}", allowed.join(", "))));
        };
        match *key {
            "always_active" => self.always_active = true,
            "transient" => self.transient = true,
            "id" => self.id = meta.value()?.parse::<LitStr>()?.value(),
            "version" => self.version = parse_version(&meta.value()?.parse()?)?,
            "relation" => self.relation = Some(meta.value()?.parse()?),
            _ => self.migrate = Some(meta.value()?.parse()?),
        }
        Ok(())
    }
}

fn parse_version(literal: &LitInt) -> Result<u32> {
    match literal.base10_parse()? {
        0 => Err(Error::new_spanned(literal, "versions start at 1")),
        version => Ok(version),
    }
}
