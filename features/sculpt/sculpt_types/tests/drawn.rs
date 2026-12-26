use edit_mesh_types::{Domain, EditMesh, MeshPart, Topology, names};
use glam::{Vec3, Vec4};
use mesh_testing::{ball, cube, grid};
use scene_types::{Mesh, MeshChange, Vertex};
use sculpt_types::{DrawnSource, DrawnSurface, SculptSurface};
use std::collections::BTreeMap;

/// Moves a part of a mesh, then checks that what is drawn is the same as if it was made again.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_follows(mesh: &EditMesh) {
    let mut surface = SculptSurface::new(mesh);
    let parts = mesh.parts_to_move(|_| true);
    let given = sources(&parts);
    let drawn = DrawnSurface::new(&surface, &given);
    let mut meshes: Vec<Mesh> = parts.iter().map(|part| part.mesh.clone()).collect();
    for radius in [1.5, 0.9, 99.0] {
        let vertices = surface.within(Vec3::X, radius).into_iter();
        let push = |place: Vec3| place + Vec3::new(place.y, place.z * place.x, 0.4) * 0.2;
        let moves = vertices.map(|vertex| (vertex, push(surface.position(vertex))));
        let moves: Vec<_> = moves.collect();
        let changed = surface.move_vertices(&moves);
        let redrawn = drawn.redraw(&surface, &changed);
        for (mesh, redrawn) in meshes.iter_mut().zip(redrawn) {
            mesh.move_vertices(redrawn);
        }
        let expected = surface.mesh().parts_to_move(|_| true);
        for ((mesh, part), new) in meshes.iter().zip(&parts).zip(&expected) {
            let (found, expected) = (corners(mesh, part), corners(&new.mesh, new));
            assert!(found.keys().eq(expected.keys()));
            for (at, vertex) in found {
                assert_same(vertex, expected[&at]);
            }
        }
    }
}

/// What each part comes from.
///
/// # Arguments
///
/// * `parts` - The parts.
fn sources(parts: &[MeshPart]) -> Vec<DrawnSource<'_>> {
    let sources = parts.iter().map(|part| DrawnSource {
        corners: &part.corners,
        faces: &part.faces,
    });
    sources.collect()
}

/// How each corner of each face is drawn. A face that bends can be cut in other triangles, with the same corners.
///
/// # Arguments
///
/// * `mesh` - What is drawn.
/// * `part` - Says where it comes from.
fn corners(mesh: &Mesh, part: &MeshPart) -> BTreeMap<(u32, u32), Vertex> {
    let triangles = mesh.indices().chunks(3).zip(&part.faces);
    let corners = triangles.flat_map(|(triangle, face)| triangle.iter().map(|it| (*face, *it)));
    let corners = corners.map(|(face, index)| {
        let vertex = part.vertices[index as usize];
        ((face, vertex), mesh.vertices()[index as usize])
    });
    corners.collect()
}

/// Checks that two vertices look the same.
///
/// # Arguments
///
/// * `found` - The first one.
/// * `expected` - The second one.
fn assert_same(found: Vertex, expected: Vertex) {
    assert_eq!((found.position, found.uv), (expected.position, expected.uv));
    let normals = [found.normal, expected.normal].map(Vec3::from);
    assert!(normals[0].distance(normals[1]) < 1e-4, "{normals:?}");
}

/// The same mesh with some faces that are smooth, and some that have another material.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn mixed(mut mesh: EditMesh) -> EditMesh {
    mesh.set_materials(vec!["one".into(), "two".into()]);
    let faces = 0..mesh.count(Domain::Face) as u32;
    let materials = faces.clone().map(|face| (face % 7 / 5) as i32).collect();
    mesh.set_values::<i32>(Domain::Face, names::MATERIAL, materials)
        .unwrap();
    let smooth = faces.map(|face| face % 5 != 0).collect();
    mesh.set_values::<bool>(Domain::Face, names::SMOOTH, smooth)
        .unwrap();
    mesh
}

#[test]
fn what_is_drawn_follows_the_surface() {
    for mesh in [cube(), grid(5), ball(30)] {
        assert_follows(&mesh);
        assert_follows(&mixed(mesh.clone()));
        let mut chosen = mesh;
        let topology = Topology::new(&chosen);
        chosen.set_normals(&topology, [(0, Some(Vec3::new(0.6, 0.8, 0.0)))]);
        assert_follows(&chosen);
    }
}

#[test]
fn nothing_is_drawn_for_a_vertex_without_a_face() {
    let mesh = EditMesh::new(vec![Vec3::ZERO, Vec3::X], &[], &[[0, 1]]).unwrap();
    assert_follows(&mesh);
}

/// Two faces that are shut on each other look nowhere at their common edge.
#[test]
fn a_fold_keeps_its_vertices_when_it_opens() {
    let shut = [Vec3::ZERO, Vec3::Y, Vec3::X, Vec3::X];
    let faces = [vec![0, 1, 2], vec![1, 0, 3]];
    let mut mesh = EditMesh::new(shut.to_vec(), &faces, &[]).unwrap();
    mesh.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let mut open = mesh.clone();
    open.positions_mut()[3] = Vec3::Z;
    let vertices = [mesh, open].map(|mesh| mesh.parts_to_move(|_| true).remove(0).vertices);
    assert_eq!(vertices[0], vertices[1]);
    assert_eq!(vertices[0].len(), 4);
}

#[test]
fn the_mask_that_is_drawn_follows_the_surface() {
    let mesh = mixed(cube());
    let mut surface = SculptSurface::new(&mesh);
    let parts = mesh.parts_to_move(|_| true);
    let given = sources(&parts);
    let drawn = DrawnSurface::new(&surface, &given);
    let start = vec![0.0; mesh.count(Domain::Vertex)];
    let mut masks = drawn.masks(&start);
    surface.set_mask(&[(2, 0.25), (5, 1.0)]);
    let mask = surface.mask().unwrap();
    for (values, changes) in masks.iter_mut().zip(drawn.redraw_mask(mask, &[2, 5])) {
        for (index, value) in changes {
            values[index as usize] = value;
        }
    }
    assert_eq!(masks, drawn.masks(mask));
    for (values, part) in masks.iter().zip(&parts) {
        let expected = part.vertices.iter().map(|vertex| mask[*vertex as usize]);
        assert_eq!(*values, expected.collect::<Vec<_>>());
    }
}

#[test]
fn the_values_of_the_faces_go_to_their_triangles() {
    let mesh = mixed(ball(12));
    let surface = SculptSurface::new(&mesh);
    let hidden = |face: u32| face % 4 != 1;
    let parts = mesh.parts_to_move(hidden);
    let drawn = DrawnSurface::new(&surface, &sources(&parts));
    let mut values = drawn.of_faces(|face| face);
    for (values, part) in values.iter().zip(&parts) {
        assert_eq!(*values, part.faces);
    }
    let changes = drawn.of_changed_faces(&[0, 1, 7], |face| face + 1000);
    for (values, changes) in values.iter_mut().zip(changes) {
        for (index, value) in changes {
            values[index as usize] = value;
        }
    }
    let new = |face| {
        if [0, 7].contains(&face) {
            face + 1000
        } else {
            face
        }
    };
    assert_eq!(values, drawn.of_faces(new));
}

/// Two faces can have different colors at the same vertex, and get the same one once it is painted.
#[test]
fn what_is_drawn_follows_the_colors() {
    let by_corner = |mut mesh: EditMesh| {
        let colors = (0..mesh.count(Domain::Corner)).map(|corner| match corner % 3 {
            0 => Vec4::ONE,
            _ => Vec4::W,
        });
        let colors = colors.collect();
        mesh.set_values(Domain::Corner, names::COLOR, colors)
            .unwrap();
        mesh
    };
    for mesh in [ball(12), mixed(ball(12)), by_corner(ball(12))] {
        let mut surface = SculptSurface::new(&mesh);
        let parts = mesh.parts_to_move(|_| true);
        let drawn = DrawnSurface::new(&surface, &sources(&parts));
        let vertices = surface.within(Vec3::X, 0.9);
        let red = Vec4::new(0.5, 0.0, 0.0, 0.5);
        let colored = vertices.iter().flat_map(|vertex| surface.colored(*vertex));
        let colors: Vec<_> = colored.map(|element| (element, red)).collect();
        surface.set_colors(&colors);
        let changes = drawn.recolor(&surface, &vertices).into_iter();
        let expected = surface.mesh().parts_to_move(|_| true);
        for ((part, changes), expected) in parts.into_iter().zip(changes).zip(expected) {
            let mut mesh = part.mesh;
            assert!(!changes.is_empty());
            mesh.change(MeshChange::Colors(changes)).unwrap();
            assert_eq!(mesh.vertices(), expected.mesh.vertices());
        }
    }
}
