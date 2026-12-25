struct Influence {
    bones: vec4u,
    weights: vec4f,
}

/// Three numbers for the position, three for the normal, and two for the image.
const SIZE: u32 = 8u;

@group(0) @binding(0) var<storage, read> vertices: array<f32>;
@group(0) @binding(1) var<storage, read> influences: array<Influence>;
@group(0) @binding(2) var<storage, read> moves: array<mat4x4f>;
@group(0) @binding(3) var<storage, read_write> bent: array<f32>;

/// Moves a vertex with the bones that pull it. What nothing pulls stays there.
@compute @workgroup_size(64)
fn bend(@builtin(global_invocation_id) id: vec3u) {
    let index = id.x;
    if index >= arrayLength(&influences) {
        return;
    }
    let first = index * SIZE;
    let influence = influences[index];
    var moved = mat4x4f();
    var total = 0.0;
    for (var i = 0; i < 4; i++) {
        let weight = influence.weights[i];
        let bone = influence.bones[i];
        if weight > 0.0 && bone < arrayLength(&moves) {
            moved += moves[bone] * weight;
            total += weight;
        }
    }
    let still = 1.0 - total;
    moved += mat4x4f(
        still, 0.0, 0.0, 0.0,
        0.0, still, 0.0, 0.0,
        0.0, 0.0, still, 0.0,
        0.0, 0.0, 0.0, still,
    );
    let position = (moved * vec4f(load(first), 1.0)).xyz;
    let normal = turn_normal(moved, load(first + 3u));
    store(first, position);
    store(first + 3u, normal);
    bent[first + 6u] = vertices[first + 6u];
    bent[first + 7u] = vertices[first + 7u];
}

/// Turns a normal, which stays at a right angle even if the matrix stretches. Returns it with a
/// length of 1, or as it was if the matrix flattens it.
///
/// # Arguments
///
/// * `matrix` - How the surface moves.
/// * `normal` - The normal, of any length.
fn turn_normal(matrix: mat4x4f, normal: vec3f) -> vec3f {
    let x = matrix[0].xyz;
    let y = matrix[1].xyz;
    let z = matrix[2].xyz;
    let turned = cross(y, z) * normal.x + cross(z, x) * normal.y + cross(x, y) * normal.z;
    let side = select(1.0, -1.0, dot(x, cross(y, z)) < 0.0);
    let size = length(turned);
    return select(normal, turned * side / size, size > 0.0);
}

/// Reads three numbers of a vertex, before it moves.
///
/// # Arguments
///
/// * `first` - Index of the first one.
fn load(first: u32) -> vec3f {
    return vec3f(vertices[first], vertices[first + 1u], vertices[first + 2u]);
}

/// Writes three numbers of a vertex, once it is moved.
///
/// # Arguments
///
/// * `first` - Index of the first one.
/// * `value` - The numbers.
fn store(first: u32, value: vec3f) {
    bent[first] = value.x;
    bent[first + 1u] = value.y;
    bent[first + 2u] = value.z;
}
