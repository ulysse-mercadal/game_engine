use boolean_modifier::{Boolean, Volumes};
use edit_mesh_types::{Domain, EditMesh, Topology, Weight, Weights, names};
use engine_api::ecs::Prefab;
use glam::{Affine3A, Vec2, Vec3};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use mesh_tools_types::keep_faces;
use modeling_types::{Modifier, ModifierError, Places};
use std::sync::Arc;

/// Combines a mesh with another one.
///
/// # Arguments
///
/// * `operation` - What to keep.
/// * `mesh` - The mesh that has the modifier.
/// * `other` - The other mesh.
/// * `place` - Where the other one is.
fn combine(
    operation: Volumes,
    mesh: &EditMesh,
    other: EditMesh,
    place: Affine3A,
) -> Result<EditMesh, ModifierError> {
    let object = Prefab::reference(1);
    let places = Places::default().with(object, place);
    let places = places.with_mesh(object, Arc::new(other));
    let boolean = Boolean {
        operation,
        object: Some(object),
    };
    boolean.apply(mesh, &places)
}

/// Moves without turning.
///
/// # Arguments
///
/// * `x` - How far on the axis X.
/// * `y` - How far on the axis Y.
/// * `z` - How far on the axis Z.
fn at(x: f32, y: f32, z: f32) -> Affine3A {
    Affine3A::from_translation(Vec3::new(x, y, z))
}

/// Checks a volume.
///
/// # Arguments
///
/// * `mesh` - The one around the volume.
/// * `expected` - The volume that it should have.
fn assert_volume(mesh: &EditMesh, expected: f32) {
    assert_closed(mesh);
    let found = volume(mesh);
    assert!((found - expected).abs() < 1e-3, "{found}, not {expected}");
}

#[test]
fn a_corner_is_cut_added_or_kept() {
    let place = at(1.0, 1.0, 1.0);
    let [cut, added, kept] = [Volumes::Difference, Volumes::Union, Volumes::Intersection]
        .map(|operation| combine(operation, &cube(), cube(), place).unwrap());
    assert_volume(&cut, 7.0);
    assert_volume(&added, 15.0);
    assert_volume(&kept, 1.0);
    assert_eq!(kept.count(Domain::Face), 6);
    assert_eq!(cut.count(Domain::Face), 9);
    assert_eq!(added.count(Domain::Face), 12);
}

#[test]
fn a_hole_goes_through() {
    let thin = at(0.0, 0.0, 0.0) * Affine3A::from_scale(Vec3::new(0.5, 0.5, 2.0));
    let result = combine(Volumes::Difference, &cube(), cube(), thin).unwrap();
    assert_volume(&result, 6.0);
}

#[test]
fn faces_in_the_same_plane_are_no_problem() {
    let beside = combine(Volumes::Union, &cube(), cube(), at(2.0, 0.0, 0.0)).unwrap();
    assert_volume(&beside, 16.0);
    let shifted = combine(Volumes::Union, &cube(), cube(), at(1.0, 0.0, 0.0)).unwrap();
    assert_volume(&shifted, 12.0);
    let same = combine(Volumes::Difference, &cube(), cube(), at(0.0, 0.0, 0.0)).unwrap();
    assert_eq!(same.count(Domain::Face), 0);
}

#[test]
fn round_shapes_and_mirrored_ones_are_cut() {
    let place = at(0.7, 0.3, 0.2) * Affine3A::from_scale(Vec3::new(-0.8, 0.8, 0.8));
    let [cut, kept] = [Volumes::Difference, Volumes::Intersection]
        .map(|operation| combine(operation, &cube(), ball(24), place).unwrap());
    assert_closed(&cut);
    assert_volume(&kept, 8.0 - volume(&cut));
    assert!(volume(&kept) > 0.5);
}

#[test]
fn attributes_follow_the_pieces() {
    let paint = |mesh: &mut EditMesh, material: &str, group: &str| {
        mesh.set_materials(vec![material.into()]);
        let corners = 0..mesh.count(Domain::Corner) as u32;
        let uv = corners.map(|corner| {
            let place = mesh.position(mesh.corner_vertex(corner));
            Vec2::new(place.x, place.y)
        });
        let uv: Vec<_> = uv.collect();
        mesh.set_values(Domain::Corner, names::UV, uv).unwrap();
        let weight = Weight {
            group: 0,
            value: 1.0,
        };
        let weights = vec![vec![weight]; mesh.count(Domain::Vertex)];
        mesh.set_weights(Weights::new(vec![group.into()], weights).unwrap())
            .unwrap();
        mesh.values_mut::<bool>(Domain::Edge, names::SEAM)
            .fill(true);
    };
    let (mut mesh, mut other) = (cube(), cube());
    paint(&mut mesh, "wood", "one");
    paint(&mut other, "steel", "two");
    let result = combine(Volumes::Difference, &mesh, other, at(1.0, 1.0, 1.0)).unwrap();
    assert_eq!(result.materials(), ["wood", "steel"]);
    let steel = (0..result.count(Domain::Face) as u32).filter(|it| result.face_material(*it) == 1);
    assert_eq!(steel.count(), 3);
    let uv = result.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    for (face, corners) in (0..).zip(result.faces()) {
        let offset = if result.face_material(face) == 1 {
            1.0
        } else {
            0.0
        };
        for (corner, vertex) in corners.indices().zip(corners.vertices()) {
            let place = result.position(vertex) - offset;
            assert!(uv[corner as usize].distance(Vec2::new(place.x, place.y)) < 1e-4);
        }
    }
    let seams = result.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    let cuts = seams.iter().filter(|is_seam| !**is_seam).count();
    assert_eq!(cuts, 6, "only where both meshes meet");
    assert_eq!(result.weights().groups(), ["one", "two"]);
}

#[test]
fn an_open_mesh_is_refused_with_its_name() {
    let error = combine(Volumes::Union, &cube(), grid(2), at(0.0, 0.0, 0.0)).unwrap_err();
    assert!(error.to_string().contains("other mesh"), "{error}");
    let open = keep_faces(&cube(), |face| face != 0);
    let error = combine(Volumes::Union, &open, cube(), at(0.0, 0.0, 0.0)).unwrap_err();
    assert!(error.to_string().starts_with("the mesh"), "{error}");
}

#[test]
fn nothing_changes_without_another_object() {
    let result = Boolean::default().apply(&cube(), &Places::default());
    assert_eq!(result.unwrap(), cube());
    let gone = Boolean {
        object: Some(Prefab::reference(1)),
        ..Boolean::default()
    };
    assert!(gone.apply(&cube(), &Places::default()).is_err());
}

#[test]
fn a_mesh_that_looks_inside_is_a_volume_too() {
    let place = at(1.0, 1.0, 1.0);
    let mut inside_out = Vec::new();
    let turned = cube();
    for face in turned.faces() {
        inside_out.push(face.vertices().rev().collect());
    }
    let turned = EditMesh::new(turned.positions().to_vec(), &inside_out, &[]).unwrap();
    let cut = combine(Volumes::Difference, &cube(), turned.clone(), place).unwrap();
    assert_volume(&cut, 7.0);
    let room = combine(Volumes::Union, &turned, cube(), place).unwrap();
    assert_volume(&room, -15.0);
}

#[test]
fn faces_keep_the_material_that_they_are_drawn_with() {
    let (mut mesh, mut other) = (cube(), cube());
    mesh.set_materials(vec!["wood".into()]);
    mesh.values_mut::<i32>(Domain::Face, names::MATERIAL)
        .fill(1);
    other.set_materials(vec!["steel".into()]);
    let place = at(1.0, 1.0, 1.0);
    let result = combine(Volumes::Difference, &mesh, other, place).unwrap();
    let materials = (0..9).map(|face| result.face_material(face));
    assert_eq!(materials.filter(|it| *it == 0).count(), 6);

    let mut plain = cube();
    plain
        .values_mut::<i32>(Domain::Face, names::MATERIAL)
        .fill(1);
    mesh.set_materials(vec!["wood".into(), "gold".into()]);
    let result = combine(Volumes::Difference, &mesh, plain, place).unwrap();
    let materials = (0..9).map(|face| result.face_material(face));
    assert_eq!(materials.filter(|it| *it == 0).count(), 3);
}

/// What is dug looks inside, and so does the light that was chosen for the shape that digs.
#[test]
fn a_hole_is_lit_from_inside() {
    let topology = Topology::new(&cube());
    let mut other = cube();
    let places = other.corner_vertices();
    let round = (0..)
        .zip(places)
        .map(|(corner, vertex)| (corner, Some(cube().position(vertex))));
    other.set_normals(&topology, round);
    let place = at(0.7, 0.6, 0.5);
    let center = Vec3::from(place.translation);
    let dug = combine(Volumes::Difference, &cube(), other, place).unwrap();
    let corner = center - Vec3::ONE;
    let normals = dug.corner_normals(&Topology::new(&dug));
    let normals = (0..)
        .zip(normals)
        .filter(|(index, _)| dug.position(dug.corner_vertex(*index)).distance(corner) < 1e-3);
    let normals: Vec<_> = normals.collect();
    assert_eq!(normals.len(), 3);
    for (_, normal) in normals {
        assert!(normal.distance(Vec3::ONE.normalize()) < 1e-3, "{normal}");
    }
}
