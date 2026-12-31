use data_transfer_modifier::{DataTransfer, Match, Mixing};
use edit_mesh_types::{Domain, EditMesh, Topology, Weights, names};
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec2, Vec3};
use mesh_testing::{ball, cube, grid, mesh};
use modeling_types::{Modifier, ModifierError, Places};
use std::sync::Arc;

const SOURCE: Entity = Entity::new(1, 0);

/// Copies from a mesh at some place.
///
/// # Arguments
///
/// * `transfer` - The settings, without the object.
/// * `mesh` - The mesh that gets the data.
/// * `source` - The one that gives it.
/// * `place` - Where the source is.
fn copied(
    transfer: &DataTransfer,
    mesh: &EditMesh,
    source: EditMesh,
    place: Affine3A,
) -> Result<EditMesh, ModifierError> {
    let transfer = DataTransfer {
        object: Some(SOURCE),
        ..transfer.clone()
    };
    let places = Places::default().with(SOURCE, place);
    transfer.apply(mesh, &places.with_mesh(SOURCE, Arc::new(source)))
}

/// A sheet of four meters with a value of each kind, that follows its X axis.
fn painted() -> EditMesh {
    let mut sheet = grid(4);
    let weights = sheet.positions().iter().map(|place| Some(place.x / 4.0));
    let weights = Weights::default().with_group("right", weights.collect::<Vec<_>>());
    sheet.set_weights(weights).unwrap();
    let places = sheet.corner_vertices().into_iter();
    let uvs: Vec<_> = places.map(|vertex| sheet.position(vertex)).collect();
    let uvs = uvs
        .into_iter()
        .map(|place| Vec2::new(place.x, place.z) / 4.0);
    let uvs: Vec<_> = uvs.collect();
    sheet
        .values_mut::<Vec2>(Domain::Corner, names::UV)
        .copy_from_slice(&uvs);
    let faces = sheet.values_mut::<bool>(Domain::Face, names::SMOOTH);
    faces.fill(true);
    sheet
        .values_mut::<bool>(Domain::Edge, names::SEAM)
        .fill(true);
    sheet
        .values_mut::<f32>(Domain::Edge, names::CREASE)
        .fill(0.75);
    sheet
}

/// Copies everything but the normals.
fn everything() -> DataTransfer {
    DataTransfer {
        weights: true,
        uvs: true,
        smooth_faces: true,
        seams: true,
        creases: true,
        ..DataTransfer::default()
    }
}

#[test]
fn the_same_mesh_gives_the_same_data() {
    for matches in [Match::Number, Match::Nearest, Match::Surface] {
        let transfer = DataTransfer {
            matches,
            ..everything()
        };
        let mut bare = grid(4);
        bare.values_mut::<Vec2>(Domain::Corner, names::UV)
            .fill(Vec2::ZERO);
        let result = copied(&transfer, &bare, painted(), Affine3A::IDENTITY).unwrap();
        assert_eq!(result.weights(), painted().weights(), "{matches:?}");
        for attribute in painted().attributes() {
            let mut all = result.attributes().iter();
            let found = all.find(|it| it.name == attribute.name && it.domain == attribute.domain);
            assert_eq!(found, Some(attribute), "{matches:?}");
        }
    }
}

#[test]
fn a_surface_is_read_between_its_vertices() {
    let points = [[0.5, 0.3, 0.5], [3.7, 0.3, 0.5], [2.0, 0.3, 3.1]];
    let small = mesh(&points, &[&[0, 2, 1]], &[]);
    let result = copied(&everything(), &small, painted(), Affine3A::IDENTITY).unwrap();
    let uvs = result.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    for (uv, vertex) in uvs.iter().zip(result.corner_vertices()) {
        let place = result.position(vertex);
        assert!(
            uv.distance(Vec2::new(place.x, place.z) / 4.0) < 1e-5,
            "{uv}"
        );
        let weight = result.weights().value(vertex, 0);
        assert!((weight - place.x / 4.0).abs() < 1e-5, "{weight}");
    }
    let near = DataTransfer {
        farthest: Some(0.2),
        ..everything()
    };
    let far = copied(&near, &small, painted(), Affine3A::IDENTITY).unwrap();
    assert_eq!(far.weights().find(0, 0), None);
}

#[test]
fn the_place_of_the_objects_counts_if_it_is_asked() {
    let aside = Affine3A::from_translation(Vec3::X * 2.0);
    let moved = copied(&everything(), &grid(4), painted(), aside).unwrap();
    assert_eq!(moved.weights().value(2, 0), 0.0);
    assert_eq!(moved.weights().value(4, 0), 0.5);
    let ignores = DataTransfer {
        uses_place: false,
        ..everything()
    };
    let same = copied(&ignores, &grid(4), painted(), aside).unwrap();
    assert_eq!(same.weights(), painted().weights());
}

#[test]
fn light_sees_the_normals_of_the_source() {
    let transfer = DataTransfer {
        normals: true,
        ..DataTransfer::default()
    };
    let mut round = ball(24);
    round
        .values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let mirrored = Affine3A::from_scale(Vec3::new(-2.0, 2.0, 2.0));
    let result = copied(&transfer, &cube(), round, mirrored).unwrap();
    let normals = result.corner_normals(&Topology::new(&result));
    for (normal, vertex) in normals.iter().zip(result.corner_vertices()) {
        let expected = result.position(vertex).normalize();
        assert!(normal.distance(expected) < 0.1, "{normal} {expected}");
    }
}

#[test]
fn values_are_mixed_with_the_old_ones() {
    let half = DataTransfer {
        creases: true,
        seams: true,
        strength: 0.4,
        ..DataTransfer::default()
    };
    let result = copied(&half, &grid(4), painted(), Affine3A::IDENTITY).unwrap();
    let creases = result.values::<f32>(Domain::Edge, names::CREASE).unwrap();
    assert!(creases.iter().all(|crease| (crease - 0.3).abs() < 1e-6));
    let seams = result.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert!(seams.iter().all(|seam| !seam));
    let twice = DataTransfer {
        mixing: Mixing::Add,
        strength: 1.0,
        ..half
    };
    let result = copied(&twice, &painted(), painted(), Affine3A::IDENTITY).unwrap();
    let creases = result.values::<f32>(Domain::Edge, names::CREASE).unwrap();
    assert!(creases.iter().all(|crease| *crease == 1.0));
}

#[test]
fn elements_with_the_same_number_need_as_many() {
    let transfer = DataTransfer {
        matches: Match::Number,
        ..everything()
    };
    let result = copied(&transfer, &grid(3), painted(), Affine3A::IDENTITY);
    assert!(result.is_err());
    let nothing = DataTransfer::default();
    let same = nothing.apply(&grid(3), &Places::default());
    assert_eq!(same.unwrap(), grid(3));
}

#[test]
fn corners_with_the_same_number_match_in_a_mirror() {
    let transfer = DataTransfer {
        matches: Match::Number,
        uvs: true,
        ..DataTransfer::default()
    };
    let mirror = Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let result = copied(&transfer, &painted(), painted(), mirror).unwrap();
    let uvs = |mesh: &EditMesh| {
        let uvs = mesh.values::<Vec2>(Domain::Corner, names::UV);
        uvs.unwrap().to_vec()
    };
    assert_eq!(uvs(&result), uvs(&painted()));
}
