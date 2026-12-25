//! Groups of vertices.

use edit_mesh_types::Domain;
use mesh_operations::{AssignGroup, LeaveGroup};
use mesh_testing::{all, cube, select};
use modeling_types::Operation;

#[test]
fn vertices_enter_and_leave_groups() {
    let half = select(cube(), Domain::Vertex, |vertex| vertex < 4);
    let once = AssignGroup::default().apply(&half).unwrap();
    let twice = AssignGroup::default().apply(&once).unwrap();
    assert_eq!(twice.weights().groups(), ["group", "group 2"]);
    assert_eq!(twice.weights().value(3, 1), 1.0);
    assert!(twice.weights().of(4).is_empty());
    let half_weight = AssignGroup {
        name: "group".into(),
        weight: 0.5,
    };
    let broken = AssignGroup {
        weight: f32::NAN,
        ..half_weight.clone()
    };
    assert!(broken.apply(&half).is_err());
    let changed = half_weight.apply(&all(twice)).unwrap();
    assert_eq!(changed.weights().groups().len(), 2);
    assert_eq!(changed.weights().value(0, 0), 0.5);
    assert_eq!(changed.weights().value(7, 0), 0.5);
    let leave = |name: &str| LeaveGroup { name: name.into() };
    let left = leave("group").apply(&changed).unwrap();
    assert_eq!(left.weights().of(0).len(), 1);
    assert_eq!(left.weights().value(0, 1), 1.0);
    let alone = leave("").apply(&changed).unwrap();
    assert!((0..8).all(|vertex| alone.weights().of(vertex).is_empty()));
    assert!(leave("Other").apply(&changed).is_err());
}
