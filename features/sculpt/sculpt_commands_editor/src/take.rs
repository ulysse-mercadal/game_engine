use crate::groups;
use crate::mask::MENU;
use crate::shared::pointed;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, names};
use mesh_tools_types::{Shell, groups as grouped, keep_faces, shell, simple_loops};
use sculpt_editor_types::{CommandChange, CommandKind, SculptCommand};
use sculpt_types::{SculptEdit, SculptInput, new_group};
use std::collections::HashMap;

/// A face that is protected more than this is taken.
const PROTECTED: f32 = 0.5;

/// What takes the protected part of the mesh.
pub const OF_MASK: [SculptCommand; 4] = [
    take("sculpt.mask_extract", "Copy into an object", |input| {
        copy(input, &protected(input)?)
    }),
    take("sculpt.mask_slice", "Slice off", |input| {
        let taken = part(input)?;
        Ok(SculptEdit::Mesh(Box::new(rest(input, &taken))))
    }),
    take("sculpt.mask_slice_closed", "Slice off and close", |input| {
        let taken = part(input)?;
        let holes = holes(input, &taken).ok_or("The cut goes through a hole. Fill it first.")?;
        let rest = rest(input, &taken);
        Ok(SculptEdit::Mesh(Box::new(closed(
            input, &taken, &rest, &holes,
        ))))
    }),
    take("sculpt.mask_split", "Slice into an object", |input| {
        let taken = part(input)?;
        Ok(SculptEdit::Split {
            rest: Some(Box::new(rest(input, &taken))),
            object: Box::new(piece(input, &taken)),
        })
    }),
];

/// What takes the group that the user points at.
pub const OF_GROUP: [SculptCommand; 2] = [
    SculptCommand {
        menu: groups::MENU,
        ..take("sculpt.group_extract", "Copy into an object", |input| {
            copy(input, &pointed_faces(input)?)
        })
    },
    SculptCommand {
        menu: groups::MENU,
        ..take("sculpt.group_slice", "Slice off", |input| {
            let taken = not_all(pointed_faces(input)?)?;
            let rest = keep_faces(input.mesh, |face| !taken[face as usize]);
            Ok(SculptEdit::Mesh(Box::new(rest)))
        })
    },
];

/// A command of the menu of the mask.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `change` - What it does.
const fn take(id: &'static str, label: &'static str, change: CommandChange) -> SculptCommand {
    SculptCommand::new(id, label, MENU, CommandKind::Take, change)
}

/// Whether each visible face is protected.
///
/// # Arguments
///
/// * `input` - The sculpture.
///
/// # Errors
///
/// Fails if none is.
fn protected(input: &SculptInput) -> Result<Vec<bool>, &'static str> {
    let faces = (0..).zip(input.hidden);
    let taken = faces.map(|(face, hidden)| !hidden && input.face_mask(face) > PROTECTED);
    let taken: Vec<_> = taken.collect();
    match taken.contains(&true) {
        true => Ok(taken),
        false => Err("Protect a part of the mesh first"),
    }
}

/// The same, if this is not the whole mesh.
///
/// # Arguments
///
/// * `input` - The sculpture.
///
/// # Errors
///
/// Fails if no face is protected, or if all of them are.
fn part(input: &SculptInput) -> Result<Vec<bool>, &'static str> {
    not_all(protected(input)?)
}

/// Whether each visible face is in the group that the user points at.
///
/// # Arguments
///
/// * `input` - The sculpture.
///
/// # Errors
///
/// Fails if they point at nothing.
fn pointed_faces(input: &SculptInput) -> Result<Vec<bool>, &'static str> {
    let group = pointed(input)?;
    let faces = input.groups.iter().zip(input.hidden);
    let taken = faces.map(|(own, hidden)| *own == group && !hidden);
    Ok(taken.collect())
}

/// The same faces, if something would be left without them.
///
/// # Arguments
///
/// * `taken` - Whether each face is taken.
///
/// # Errors
///
/// Fails if all of them are.
fn not_all(taken: Vec<bool>) -> Result<Vec<bool>, &'static str> {
    match taken.contains(&false) {
        true => Ok(taken),
        false => Err("Nothing would be left"),
    }
}

/// Copies faces into another object, over the surface and with a thickness.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is copied.
///
/// # Errors
///
/// Fails if no face is.
fn copy(input: &SculptInput, taken: &[bool]) -> Result<SculptEdit, &'static str> {
    if !taken.contains(&true) {
        return Err("No visible face can be copied");
    }
    let over = Shell {
        thickness: input.thickness,
        offset: 1.0,
        fills_rim: true,
    };
    let piece = piece(input, taken);
    let object = match input.thickness > 0.0 {
        true => shell(&piece, over, |_| true),
        false => piece,
    };
    Ok(SculptEdit::Split {
        rest: None,
        object: Box::new(object),
    })
}

/// The faces that are taken alone, free and in no group. Those that only touch at a vertex do not share it.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is taken.
fn piece(input: &SculptInput, taken: &[bool]) -> EditMesh {
    let (mesh, topology) = (input.mesh, input.topology);
    let is_taken = |corner: &&u32| taken[topology.corner_face(**corner) as usize];
    let edges = 0..mesh.count(Domain::Edge) as u32;
    let links = edges.flat_map(|edge| {
        let corners = topology.edge_corners(edge).iter().filter(is_taken);
        let ends = corners.flat_map(|corner| [*corner, topology.next(*corner)]);
        let mut ends: Vec<_> = ends.collect();
        ends.sort_by_key(|corner| mesh.corner_vertex(*corner));
        let is_same = |[a, b]: &[u32; 2]| mesh.corner_vertex(*a) == mesh.corner_vertex(*b);
        let links = ends.windows(2).map(|pair| [pair[0], pair[1]]);
        links.filter(is_same).collect::<Vec<_>>()
    });
    let fans = grouped(mesh.count(Domain::Corner), links);
    let mut builder = MeshBuilder::new(mesh);
    let mut vertices = HashMap::new();
    for (_, face) in taken.iter().zip(mesh.faces()).filter(|(taken, _)| **taken) {
        let sides = face.vertices().zip(face.indices());
        let sides = sides.map(|(vertex, corner)| {
            let fan = vertices.entry(fans[corner as usize]);
            (*fan.or_insert_with(|| builder.copy_vertex(vertex)), corner)
        });
        let sides: Vec<_> = sides.collect();
        let next = sides.iter().cycle().skip(1);
        for ((side, next), edge) in sides.iter().zip(next).zip(face.edges()) {
            builder.edge([side.0, next.0], Mix::copy(edge));
        }
        let from = Mix::copy(topology.corner_face(sides[0].1));
        let corners = sides.into_iter().map(|(new, old)| (new, Mix::copy(old)));
        builder.face(corners.collect::<Vec<_>>(), from);
    }
    let mut piece = builder.finish();
    piece.remove_values(Domain::Vertex, names::MASK);
    piece.remove_values(Domain::Face, names::GROUP);
    piece
}

/// The mesh without the faces that are taken. What is visible is free, and what is put away keeps its mask.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is taken.
fn rest(input: &SculptInput, taken: &[bool]) -> EditMesh {
    let mut rest = keep_faces(input.mesh, |face| !taken[face as usize]);
    let hidden = rest.values::<bool>(Domain::Vertex, names::HIDDEN);
    let Some(hidden) = hidden.map(<[bool]>::to_vec) else {
        rest.remove_values(Domain::Vertex, names::MASK);
        return rest;
    };
    let mask = rest.values_mut::<f32>(Domain::Vertex, names::MASK);
    let visible = mask.iter_mut().zip(hidden).filter(|(_, hidden)| !hidden);
    visible.for_each(|(mask, _)| *mask = 0.0);
    rest
}

/// The mesh without the faces that are taken, with a visible face in each hole that they leave. These faces are in a new
/// group.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is taken.
/// * `rest` - The mesh without them.
/// * `holes` - See [`holes`].
fn closed(input: &SculptInput, taken: &[bool], rest: &EditMesh, holes: &[Vec<u32>]) -> EditMesh {
    let mut builder = MeshBuilder::new(rest);
    builder.copy_all(|place| place);
    let first = builder.face_count();
    let mut sources = HashMap::new();
    let kept = input.mesh.faces().zip(taken).filter(|(_, taken)| !**taken);
    for (face, (new, (old, _))) in (0..).zip(rest.faces().zip(kept)) {
        for ((old, corner), vertex) in old.indices().zip(new.indices()).zip(new.vertices()) {
            sources.insert(old, (vertex, corner, face));
        }
    }
    for hole in holes {
        let sides = hole.iter().map(|corner| sources[corner]);
        let corners = sides.map(|(vertex, corner, _)| (vertex, Mix::copy(corner)));
        let (_, _, beside) = sources[&hole[0]];
        builder.face(corners.collect::<Vec<_>>(), Mix::copy(beside));
    }
    let mut closed = builder.finish();
    let group = new_group(input.groups);
    closed.values_mut::<i32>(Domain::Face, names::GROUP)[first..].fill(group);
    if closed.values::<bool>(Domain::Face, names::HIDDEN).is_some() {
        closed.values_mut::<bool>(Domain::Face, names::HIDDEN)[first..].fill(false);
    }
    closed
}

/// The holes that the faces that are taken leave: the corners around each one, in the order that a face there needs. They
/// are those of the faces that stay. `None` if one of them is not closed.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is taken.
fn holes(input: &SculptInput, taken: &[bool]) -> Option<Vec<Vec<u32>>> {
    let (mesh, topology) = (input.mesh, input.topology);
    let is_taken = |corner: u32| taken[topology.corner_face(corner) as usize];
    let edges = 0..mesh.count(Domain::Edge) as u32;
    let borders = edges.filter_map(|edge| {
        let corners = topology.edge_corners(edge).iter().copied();
        let (gone, left): (Vec<_>, Vec<_>) = corners.partition(|corner| is_taken(*corner));
        (!gone.is_empty())
            .then_some(left)
            .filter(|left| !left.is_empty())
    });
    let mut is_seen = vec![false; mesh.count(Domain::Corner)];
    let mut holes = Vec::new();
    for border in borders {
        let mut side = border[0];
        let mut around = Vec::new();
        while !std::mem::replace(&mut is_seen[side as usize], true) {
            let corner = topology.next(side);
            around.push((mesh.corner_vertex(corner), corner));
            side = next_side(input, taken, side)?;
        }
        let loops = simple_loops(around).into_iter();
        holes.extend(loops.map(|line| line.into_iter().map(|(_, corner)| corner).collect()));
    }
    Some(holes)
}

/// The side of a face that stays which comes after another one around a hole. It turns around their vertex, over the faces
/// that are taken. `None` if there is nothing on the other side of an edge, or several faces.
///
/// # Arguments
///
/// * `input` - The sculpture.
/// * `taken` - Whether each face is taken.
/// * `side` - The corner that starts the side.
fn next_side(input: &SculptInput, taken: &[bool], side: u32) -> Option<u32> {
    let (mesh, topology) = (input.mesh, input.topology);
    let is_taken = |corner: u32| taken[topology.corner_face(corner) as usize];
    let vertex = mesh.corner_vertex(side);
    let across = |corner: u32| match *topology.edge_corners(mesh.corner_edge(corner)) {
        [a, b] => Some(if a == corner { b } else { a }),
        _ => None,
    };
    let mut other = across(side)?;
    while is_taken(other) {
        let start = topology.next(other);
        if mesh.corner_vertex(start) != vertex {
            return None;
        }
        other = across(start)?;
    }
    (mesh.corner_vertex(topology.next(other)) == vertex).then_some(other)
}
