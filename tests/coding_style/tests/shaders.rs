use coding_style::check_shader;

/// What is wrong in a shader, one problem per line.
///
/// # Arguments
///
/// * `source` - Content of a WGSL file.
fn problems(source: &str) -> String {
    let problems = check_shader(source);
    let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

#[test]
fn a_documented_shader_is_accepted() {
    let source = "\
struct Light {
    /// In meters.
    range: f32,
}

/// How much light is left.
///
/// # Arguments
///
/// * `light` - The light.
/// * `place` - Where to look.
fn left(light: Light, place: vec3<f32>) -> f32 {
    return light.range;
}

/// The color of a pixel.
@fragment
fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
    return vec4f(1.0);
}
";
    assert_eq!(problems(source), "");
}

#[test]
fn a_function_describes_what_it_takes() {
    let source = "\
fn left(
    range: f32,
    place: vec3f,
) -> f32 {
    return range;
}

@fragment
fn main() -> @location(0) vec4f {
    return vec4f(1.0);
}
";
    let expected = "1: `left` does not describe `range`, `place` in `# Arguments`\n\
                    1: `left` says nothing about what it does\n\
                    9: `main` says nothing about what it does";
    assert_eq!(problems(source), expected);
}

#[test]
fn comments_are_only_documentation() {
    let source = "\
// The size.
const SIZE: f32 = 1.0; // In meters.

/// Nothing.
fn nothing() {
    /// Not here.
    let a = 1.0;
}
";
    let lines: Vec<_> = check_shader(source).iter().map(|it| it.line).collect();
    assert_eq!(lines, [1, 2, 6]);
}

#[test]
fn four_levels_are_too_deep() {
    let source = "\
/// Goes deep.
fn deep() {
    for (var i = 0; i < 4; i++) {
        if i > 1 {
        } else if i > 2 {
            while true {
                if i > 3 {
                    return;
                }
            }
        }
    }
}
";
    let expected = "7: `deep` has more than 3 conditions and loops inside each other";
    assert_eq!(problems(source), expected);
}

#[test]
fn functions_on_a_single_line_are_checked() {
    let source = "\
fn half(x: f32) -> f32 { return x * 0.5; }

/// The color of a pixel.
@fragment fn main(in: Corner) -> @location(0) vec4f {
    return vec4f(1.0); // White.
}

@compute @workgroup_size(64) fn move_all() {}
";
    let expected = "1: `half` does not describe `x` in `# Arguments`\n\
                    1: `half` says nothing about what it does\n\
                    5: comment in the code: name things better, or move it to the documentation\n\
                    8: `move_all` says nothing about what it does";
    assert_eq!(problems(source), expected);
}

#[test]
fn a_switch_is_a_single_level() {
    let source = "\
/// Goes through some choices.
fn choose() {
    for (var i = 0; i < 4; i++) {
        while true {
            switch i {
                case 1: {
                    return;
                }
                default: {}
            }
        }
    }
}
";
    assert_eq!(problems(source), "");
}
