struct Cage {
    place: mat4x4f,
    /// Pixels in a point of the screen.
    scale: f32,
    /// How much of what is behind the surface is shown.
    behind: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> cage: Cage;
@group(0) @binding(2) var depth: texture_2d<f32>;

const SELECTED: u32 = 1u;
const SEAM: u32 = 2u;
const SHARP: u32 = 4u;
const ACTIVE: u32 = 8u;

/// #2BD96A, as the linear color that the image takes.
const SELECTED_COLOR: vec3f = vec3f(0.0242, 0.6939, 0.1441);
/// For the last element that was picked.
const ACTIVE_COLOR: vec3f = vec3f(1.0);
/// #FF5A4D, as the linear color that the image takes.
const SEAM_COLOR: vec3f = vec3f(1.0, 0.1022, 0.0742);
/// #4DC3FF, as the linear color that the image takes.
const SHARP_COLOR: vec3f = vec3f(0.0742, 0.5457, 1.0);
const EDGE_COLOR: vec3f = vec3f(0.004);

/// In points of the screen.
const LINE_WIDTH: f32 = 1.2;
/// In points of the screen, for a seam or a sharp edge.
const MARK_WIDTH: f32 = 2.4;
/// In points of the screen.
const POINT_SIZE: f32 = 5.5;
/// How much the color of a selected face hides.
const FILL: f32 = 0.22;

const CORNERS = array(
    vec2f(-1.0, -1.0),
    vec2f(1.0, -1.0),
    vec2f(1.0, 1.0),
    vec2f(-1.0, -1.0),
    vec2f(1.0, 1.0),
    vec2f(-1.0, 1.0),
);

/// Size of the image, in pixels.
fn image_size() -> vec2f {
    return vec2f(textureDimensions(depth));
}

/// Where a point of the mesh is in the view, before perspective.
///
/// # Arguments
///
/// * `position` - The point, in the object.
fn to_clip(position: vec3f) -> vec4f {
    return view.projection * cage.place * vec4f(position, 1.0);
}

/// Where a point of the view is in the image, in pixels from the top left.
///
/// # Arguments
///
/// * `clip` - The point, before perspective.
/// * `size` - Size of the image, in pixels.
fn to_pixels(clip: vec4f, size: vec2f) -> vec2f {
    return (clip.xy / clip.w * vec2f(0.5, -0.5) + 0.5) * size;
}

/// Moves a point of the view to a pixel, at the same depth.
///
/// # Arguments
///
/// * `pixel` - The pixel, from the top left.
/// * `clip` - The point, before perspective.
/// * `size` - Size of the image, in pixels.
fn from_pixels(pixel: vec2f, clip: vec4f, size: vec2f) -> vec4f {
    let place = (pixel / size - 0.5) * vec2f(2.0, -2.0);
    return vec4f(place * clip.w, clip.zw);
}

/// How much of something at a pixel is shown: all of it in front of the surface.
///
/// A small margin on the depth keeps what is on the surface from flickering. It is added in a
/// plan, where the depth changes by the same amount for each meter, and multiplied with
/// perspective, where it does not.
///
/// # Arguments
///
/// * `pixel` - The pixel, from the top left.
/// * `own` - Depth of what is drawn there.
fn shown(pixel: vec2f, own: f32) -> f32 {
    let last = vec2i(textureDimensions(depth)) - 1;
    let surface = textureLoad(depth, clamp(vec2i(pixel), vec2i(0), last), 0).r;
    let moved = select(own + 2e-5, own * 1.002, view.is_perspective > 0.0);
    return select(cage.behind, 1.0, moved >= surface);
}

struct Fill {
    @builtin(position) clip: vec4f,
}

/// A corner of a selected face.
@vertex
fn fill_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) a: vec3f,
    @location(1) b: vec3f,
    @location(2) c: vec3f,
) -> Fill {
    var corners = array(a, b, c);
    return Fill(to_clip(corners[index]));
}

/// The color over a selected face.
@fragment
fn fill(in: Fill) -> @location(0) vec4f {
    return vec4f(SELECTED_COLOR, FILL * shown(in.clip.xy, in.clip.z));
}

struct Line {
    @builtin(position) clip: vec4f,
    @location(0) selected: f32,
    /// From the middle of the line, in pixels.
    @location(1) @interpolate(linear) from_middle: f32,
    @location(2) @interpolate(flat, either) across: vec2f,
    @location(3) @interpolate(flat, either) flags: u32,
}

/// The color of what is selected.
///
/// # Arguments
///
/// * `flags` - The marks of the element.
fn selected_color(flags: u32) -> vec3f {
    return select(SELECTED_COLOR, ACTIVE_COLOR, (flags & ACTIVE) != 0u);
}

/// Half of the width of a line, in pixels. An edge with a mark is wider.
///
/// # Arguments
///
/// * `flags` - What the edge is.
fn half_width(flags: u32) -> f32 {
    let is_marked = (flags & (SEAM | SHARP)) != 0u;
    return select(LINE_WIDTH, MARK_WIDTH, is_marked) * cage.scale / 2.0;
}

/// A corner of the rectangle that an edge is drawn in. Only the part in front of the eye is
/// drawn, with half a pixel more on each side for soft borders.
@vertex
fn line_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) start: vec3f,
    @location(1) start_flags: u32,
    @location(2) end: vec3f,
    @location(3) end_flags: u32,
) -> Line {
    var a = to_clip(start);
    var b = to_clip(end);
    let in_front = vec2f(a.w - a.z, b.w - b.z);
    if in_front.x < 0.0 && in_front.y < 0.0 {
        return Line(vec4f(0.0, 0.0, 0.0, 0.0), 0.0, 0.0, vec2f(0.0), 0u);
    }
    let cut = in_front.x / (in_front.x - in_front.y);
    if in_front.x < 0.0 {
        a = mix(a, b, cut);
    } else if in_front.y < 0.0 {
        b = mix(a, b, cut);
    }
    let size = image_size();
    let from_pixel = to_pixels(a, size);
    let to_pixel = to_pixels(b, size);
    let length = max(distance(from_pixel, to_pixel), 1e-4);
    let along = (to_pixel - from_pixel) / length;
    let across = vec2f(-along.y, along.x);
    var corners = CORNERS;
    let corner = corners[index];
    let half = half_width(start_flags) + 0.5;
    let is_end = corner.x > 0.0;
    let clip = select(a, b, is_end);
    let pixel = select(from_pixel, to_pixel, is_end) + across * corner.y * half;
    let flags = select(start_flags, end_flags, is_end);
    return Line(
        from_pixels(pixel, clip, size),
        f32(flags & SELECTED),
        corner.y * half,
        across,
        start_flags,
    );
}

/// The color of an edge: the one of its mark, which turns into the one of the selection towards a
/// selected end.
@fragment
fn line(in: Line) -> @location(0) vec4f {
    var color = EDGE_COLOR;
    if (in.flags & SEAM) != 0u {
        color = SEAM_COLOR;
    } else if (in.flags & SHARP) != 0u {
        color = SHARP_COLOR;
    }
    color = mix(color, selected_color(in.flags), in.selected);
    let covered = saturate(half_width(in.flags) + 0.5 - abs(in.from_middle));
    let middle = in.clip.xy - in.across * in.from_middle;
    return vec4f(color, covered * shown(middle, in.clip.z));
}

struct Point {
    @builtin(position) clip: vec4f,
    @location(0) from_middle: vec2f,
    @location(1) @interpolate(flat, either) middle: vec2f,
    @location(2) @interpolate(flat, either) flags: u32,
}

/// A corner of the square that a vertex is drawn in. Nothing is drawn behind the eye.
@vertex
fn point_vertex(
    @builtin(vertex_index) index: u32,
    @location(0) position: vec3f,
    @location(1) flags: u32,
) -> Point {
    let clip = to_clip(position);
    if clip.w - clip.z < 0.0 {
        return Point(vec4f(0.0, 0.0, 0.0, 0.0), vec2f(0.0), vec2f(0.0), 0u);
    }
    var corners = CORNERS;
    let size = image_size();
    let from_middle = corners[index] * (POINT_SIZE * cage.scale / 2.0 + 0.5);
    let middle = to_pixels(clip, size);
    let placed = from_pixels(middle + from_middle, clip, size);
    return Point(vec4f(placed.xyz / placed.w, 1.0), from_middle, middle, flags);
}

/// The color of a vertex, in a disk with a soft border.
@fragment
fn point(in: Point) -> @location(0) vec4f {
    let is_selected = (in.flags & SELECTED) != 0u;
    let color = select(EDGE_COLOR, selected_color(in.flags), is_selected);
    let half = POINT_SIZE * cage.scale / 2.0;
    let covered = saturate(half + 0.5 - length(in.from_middle));
    return vec4f(color, covered * shown(in.middle, in.clip.z));
}
