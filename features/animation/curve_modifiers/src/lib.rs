//! What transforms a whole curve: repeats it, shakes it, keeps it between limits...

mod cycles;
mod function;
mod limits;
mod noise;
mod stepped;

use animation_types::{CurveModifiers, Parameter, ParameterKind};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};

#[derive(Default)]
struct CurveModifiersPlugin;

export_plugin!(CurveModifiersPlugin);

impl LogicPlugin for CurveModifiersPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("curve_modifiers", env!("CARGO_PKG_VERSION")).depends_on("animation")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<CurveModifiers>(Box::new(cycles::Cycles));
        registrar.provide::<CurveModifiers>(Box::new(noise::Noise));
        registrar.provide::<CurveModifiers>(Box::new(limits::Limits));
        registrar.provide::<CurveModifiers>(Box::new(stepped::Stepped));
        registrar.provide::<CurveModifiers>(Box::new(function::Function));
    }
}

/// The same setting, among those that are rarely changed.
///
/// # Arguments
///
/// * `setting` - The setting.
const fn detail(setting: Parameter) -> Parameter {
    Parameter {
        is_detail: true,
        ..setting
    }
}

/// A setting that can be any number.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
/// * `default` - Its value until the user changes it.
const fn number(name: &'static str, label: &'static str, default: f32) -> Parameter {
    at_least(name, label, default, f32::NEG_INFINITY)
}

/// A setting in the unit of the curve.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
/// * `default` - Its value until the user changes it.
const fn value(name: &'static str, label: &'static str, default: f32) -> Parameter {
    Parameter {
        name,
        label,
        default,
        kind: ParameterKind::Value,
        is_detail: false,
    }
}

/// A setting that has a lowest value.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
/// * `default` - Its value until the user changes it.
/// * `lowest` - Its lowest value.
const fn at_least(name: &'static str, label: &'static str, default: f32, lowest: f32) -> Parameter {
    let highest = f32::INFINITY;
    Parameter {
        name,
        label,
        default,
        kind: ParameterKind::Number { lowest, highest },
        is_detail: false,
    }
}

/// A setting that is on or off. It starts off.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
const fn toggle(name: &'static str, label: &'static str) -> Parameter {
    Parameter {
        name,
        label,
        default: 0.0,
        kind: ParameterKind::Toggle,
        is_detail: false,
    }
}

/// A setting that is chosen in a list.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
/// * `default` - The position of the choice until the user changes it.
/// * `names` - The names of the choices.
const fn one_of(
    name: &'static str,
    label: &'static str,
    default: f32,
    names: &'static [&'static str],
) -> Parameter {
    Parameter {
        name,
        label,
        default,
        kind: ParameterKind::Choice(names),
        is_detail: false,
    }
}
