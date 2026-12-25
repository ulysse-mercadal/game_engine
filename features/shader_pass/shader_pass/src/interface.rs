//! Reads what a shader needs and gives from its source.

use render_api::wgpu::Features;
use render_api::wgpu::naga::valid::{
    Capabilities, FunctionInfo, GlobalUse, ModuleInfo, ValidationError, ValidationFlags, Validator,
};
use render_api::wgpu::naga::{
    AddressSpace, Binding, EntryPoint, GlobalVariable, Handle, ImageClass, ImageDimension, Module,
    Scalar, ScalarKind, ShaderStage, StorageAccess, StructMember, Type, TypeInner, VectorSize,
    WithSpan,
    front::wgsl::{self, Frontend, Options},
};
use render_api::{InputKind, RenderError, TextureKind, ValueType};

pub const ITERATION: &str = "iteration";
pub const FIRST_FRAME: &str = "first_frame";
/// Values filled by the node itself.
pub const BUILT_IN: [&str; 2] = [ITERATION, FIRST_FRAME];

/// What the language allows, and the feature of the GPU that it needs.
const OPTIONAL: [(Capabilities, Features); 9] = [
    (Capabilities::SHADER_FLOAT16, Features::SHADER_F16),
    (Capabilities::FLOAT64, Features::SHADER_F64),
    (Capabilities::SHADER_INT64, Features::SHADER_INT64),
    (Capabilities::SHADER_INT16, Features::SHADER_I16),
    (
        Capabilities::SHADER_BARYCENTRICS,
        Features::SHADER_BARYCENTRICS,
    ),
    (Capabilities::PER_VERTEX, Features::SHADER_PER_VERTEX),
    (Capabilities::PRIMITIVE_INDEX, Features::PRIMITIVE_INDEX),
    (Capabilities::SUBGROUP, Features::SUBGROUP),
    (
        Capabilities::DUAL_SOURCE_BLENDING,
        Features::DUAL_SOURCE_BLENDING,
    ),
];

#[derive(Debug, PartialEq)]
pub struct Interface {
    /// Name of the fragment function.
    pub entry: String,
    pub inputs: Vec<Input>,
    pub samplers: Vec<Sampler>,
    pub uniform: Option<Uniform>,
    pub outputs: Vec<Output>,
    /// What the GPU must support to run the shader.
    pub features: Features,
}

#[derive(Debug, PartialEq)]
pub struct Input {
    pub name: String,
    pub binding: u32,
    pub kind: InputKind,
}

#[derive(Debug, PartialEq)]
pub struct Sampler {
    pub name: String,
    pub binding: u32,
}

#[derive(Debug, PartialEq)]
pub struct Uniform {
    pub binding: u32,
    /// In bytes.
    pub size: u32,
    pub fields: Vec<Field>,
}

#[derive(Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub offset: u32,
    pub kind: ValueType,
}

#[derive(Debug, PartialEq)]
pub struct Output {
    pub name: String,
    pub location: u32,
    /// Whether it writes decimal numbers.
    pub is_float: bool,
}

impl Interface {
    /// Reads what a shader asks for and gives.
    ///
    /// # Arguments
    ///
    /// * `source` - Text of the shader.
    /// * `path` - Path of the shader, for the messages.
    ///
    /// # Errors
    ///
    /// Fails if the shader is not valid, does not have exactly one `@fragment`
    /// function, does not return a color with a `@location`, or uses something that a
    /// pass cannot give it.
    pub fn read(source: &str, path: &str) -> Result<Self, RenderError> {
        let module = wgsl::parse_str(source)
            .map_err(|error| RenderError::new(error.emit_to_string_with_path(source, path)))?;
        let info = validate(&module, Capabilities::all())
            .map_err(|error| RenderError::new(error.emit_to_string_with_path(source, path)))?;
        let (index, entry) = fragment(&module, path)?;
        let mut interface = Self {
            entry: entry.name.clone(),
            inputs: Vec::new(),
            samplers: Vec::new(),
            uniform: None,
            outputs: outputs(&module, entry)?,
            features: features(source),
        };
        interface.read_variables(&module, info.get_entry_point(index))?;
        Ok(interface)
    }

    /// Adds the inputs, the samplers and the uniform that the shader uses. Variables
    /// that it never uses are not part of its interface: the GPU would refuse them.
    ///
    /// # Arguments
    ///
    /// * `module` - The shader.
    /// * `info` - What the function of the shader uses.
    fn read_variables(&mut self, module: &Module, info: &FunctionInfo) -> Result<(), RenderError> {
        for (handle, variable) in module.global_variables.iter() {
            let Some(place) = variable
                .binding
                .filter(|_| info[handle] != GlobalUse::empty())
            else {
                continue;
            };
            let name = variable.name.clone().unwrap_or_default();
            if place.group != 0 {
                let message = format!("`{name}` must be in group 0, not {}", place.group);
                return Err(RenderError::new(message));
            }
            let binding = place.binding;
            match (variable.space, &module.types[variable.ty].inner) {
                (AddressSpace::Uniform, _) if self.uniform.is_some() => {
                    return Err(RenderError::new("a shader can only have one uniform"));
                }
                (AddressSpace::Uniform, _) => {
                    self.uniform = Some(uniform(module, variable, &name, binding)?);
                }
                (_, TypeInner::Sampler { comparison: false }) => {
                    self.samplers.push(Sampler { name, binding });
                }
                (space, inner) => {
                    let kind = input_kind(space, inner).ok_or_else(|| {
                        RenderError::new(format!("the type of `{name}` is not supported"))
                    })?;
                    self.inputs.push(Input {
                        name,
                        binding,
                        kind,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Checks a shader, and tells what its functions use.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `capabilities` - What the shader is allowed to use.
fn validate(
    module: &Module,
    capabilities: Capabilities,
) -> Result<ModuleInfo, Box<WithSpan<ValidationError>>> {
    let mut validator = Validator::new(ValidationFlags::all(), capabilities);
    validator.validate(module).map_err(Box::new)
}

/// A shader needs a feature if it is not valid without it.
///
/// # Arguments
///
/// * `source` - Text of the shader.
fn features(source: &str) -> Features {
    let is_valid = |capabilities| {
        let mut options = Options::new();
        options.capabilities = capabilities;
        let module = Frontend::new_with_options(options).parse(source);
        module.is_ok_and(|module| validate(&module, capabilities).is_ok())
    };
    let needed = OPTIONAL
        .iter()
        .filter(|(optional, _)| !is_valid(Capabilities::all() - *optional));
    needed.fold(Features::empty(), |all, (_, feature)| all | *feature)
}

/// The only function of the shader that gives colors, and its place among the functions
/// that a card can start.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `path` - Path of the shader, for the messages.
fn fragment<'a>(module: &'a Module, path: &str) -> Result<(usize, &'a EntryPoint), RenderError> {
    let mut fragments = module
        .entry_points
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.stage == ShaderStage::Fragment);
    match (fragments.next(), fragments.next()) {
        (Some(fragment), None) => Ok(fragment),
        _ => Err(RenderError::new(format!(
            "{path} must have exactly one `@fragment` function"
        ))),
    }
}

/// The input that a variable makes. `None` if a pass cannot give such a thing.
///
/// # Arguments
///
/// * `space` - Where the shader reads the variable.
/// * `inner` - Its type.
fn input_kind(space: AddressSpace, inner: &TypeInner) -> Option<InputKind> {
    if let AddressSpace::Storage { access } = space {
        let is_read_only = access == StorageAccess::LOAD;
        return is_read_only.then_some(InputKind::Buffer);
    }
    let TypeInner::Image {
        dim: ImageDimension::D2,
        arrayed: false,
        class,
    } = inner
    else {
        return None;
    };
    let kind = match class {
        ImageClass::Depth { multi: false } => TextureKind::Depth,
        ImageClass::Sampled { kind, multi: false } => match kind {
            ScalarKind::Float => TextureKind::Float,
            ScalarKind::Sint => TextureKind::Int,
            ScalarKind::Uint => TextureKind::Uint,
            _ => return None,
        },
        _ => return None,
    };
    Some(InputKind::Texture(kind))
}

/// The values that the shader reads.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `variable` - The variable that holds them.
/// * `name` - Name of the variable.
/// * `binding` - Number of its binding.
fn uniform(
    module: &Module,
    variable: &GlobalVariable,
    name: &str,
    binding: u32,
) -> Result<Uniform, RenderError> {
    let TypeInner::Struct { members, span } = &module.types[variable.ty].inner else {
        let message = format!("the uniform `{name}` must be a struct, each field is a value");
        return Err(RenderError::new(message));
    };
    let fields = members.iter().map(|member| field(module, member));
    Ok(Uniform {
        binding,
        size: *span,
        fields: fields.collect::<Result<_, _>>()?,
    })
}

/// A value that the shader reads.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `member` - The field of the struct of values.
fn field(module: &Module, member: &StructMember) -> Result<Field, RenderError> {
    let name = member.name.clone().unwrap_or_default();
    let kind = match &module.types[member.ty].inner {
        TypeInner::Scalar(Scalar::F32) => Some(ValueType::Float),
        TypeInner::Scalar(Scalar::I32) => Some(ValueType::Int),
        TypeInner::Scalar(Scalar::U32) => Some(ValueType::Uint),
        TypeInner::Vector { size, scalar } if *scalar == Scalar::F32 => Some(match size {
            VectorSize::Bi => ValueType::Vec2,
            VectorSize::Tri => ValueType::Vec3,
            VectorSize::Quad => ValueType::Vec4,
        }),
        _ => None,
    };
    match kind {
        Some(kind) if !BUILT_IN.contains(&&*name) || kind == ValueType::Uint => Ok(Field {
            name,
            offset: member.offset,
            kind,
        }),
        Some(_) => Err(RenderError::new(format!("`{name}` must be a u32"))),
        None => Err(RenderError::new(format!(
            "the field `{name}` must be a f32, i32, u32 or a vector of f32"
        ))),
    }
}

/// More than any graphics card has. The card tells its own limit.
const MAX_OUTPUTS: u32 = 32;

/// What the shader gives. A shader that returns a color alone has one output, named
/// `color`.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `entry` - The function that gives the colors.
fn outputs(module: &Module, entry: &EntryPoint) -> Result<Vec<Output>, RenderError> {
    let nothing = || RenderError::new("the shader must return a color");
    let result = entry.function.result.as_ref().ok_or_else(nothing)?;
    let TypeInner::Struct { members, .. } = &module.types[result.ty].inner else {
        let binding = result.binding.as_ref();
        return Ok(vec![output(module, "color", result.ty, binding)?]);
    };
    let outputs = members.iter().map(|member| {
        let name = member.name.as_deref().unwrap_or_default();
        output(module, name, member.ty, member.binding.as_ref())
    });
    outputs.collect()
}

/// Reads one of the colors that a shader returns.
///
/// # Arguments
///
/// * `module` - The shader.
/// * `name` - The one of the output, for the pipeline and the errors.
/// * `ty` - What the shader gives.
/// * `binding` - Where it gives it.
///
/// # Errors
///
/// Fails without a `@location`, or if no graphics card has so many.
fn output(
    module: &Module,
    name: &str,
    ty: Handle<Type>,
    binding: Option<&Binding>,
) -> Result<Output, RenderError> {
    let Some(Binding::Location { location, .. }) = binding else {
        let message = format!("the output `{name}` must have a `@location`");
        return Err(RenderError::new(message));
    };
    if *location >= MAX_OUTPUTS {
        let message = format!("`{name}` has a `@location` that is too large");
        return Err(RenderError::new(message));
    }
    let kind = module.types[ty].inner.scalar_kind();
    Ok(Output {
        name: name.to_owned(),
        location: *location,
        is_float: kind == Some(ScalarKind::Float),
    })
}
