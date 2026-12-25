struct Settings {
    exposure: f32,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> settings: Settings;

const START: f32 = 0.8 - 0.04;
const DESATURATION: f32 = 0.15;

/// Fits any brightness in what a screen can show, with the "PBR Neutral" curve of Khronos.
/// Colors that already fit barely change.
///
/// # Arguments
///
/// * `color` - The color, as light.
fn neutral(color: vec3f) -> vec3f {
    let darkest = min(color.r, min(color.g, color.b));
    let offset = select(0.04, darkest - 6.25 * darkest * darkest, darkest < 0.08);
    let fitted = color - offset;
    let peak = max(fitted.r, max(fitted.g, fitted.b));
    if peak < START {
        return fitted;
    }
    let room = 1.0 - START;
    let new_peak = 1.0 - room * room / (peak + room - START);
    let whiteness = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
    return mix(fitted * new_peak / peak, vec3f(new_peak), whiteness);
}

/// Makes the image brighter or darker, then fits it in what a screen can show.
@fragment
fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let color = textureLoad(source, vec2i(position.xy), 0).rgb;
    let exposed = min(color * settings.exposure, vec3f(65504.0));
    return vec4f(neutral(exposed), 1.0);
}
