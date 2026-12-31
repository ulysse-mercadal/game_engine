use edit_mesh_types::{Domain, EditMesh, Weight, Weights};
use editor_api::WorldView;
use engine_api::Extensions;
use engine_api::ecs::{Entity, Value};
use glam::{Affine3A, Quat, Vec2, Vec3};
use modeling_types::{FileContent, ModifierKind, Modifiers, Places};
use serde_json::Map;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;

/// How a mesh of an example is colored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paint {
    /// As light shows it.
    #[default]
    Light,
    /// By the weights of the group [`Sample::GROUP`]: blue for 0, red for 1.
    Weights,
    /// With squares that follow the texture coordinates.
    Squares,
}

/// Another object, which a modifier needs.
#[derive(Clone, Debug)]
pub struct SampleObject {
    pub entity: Entity,
    pub place: Affine3A,
    /// Its mesh, if it has one.
    pub mesh: Option<Arc<EditMesh>>,
}

/// A small mesh with what a modifier does to it, for the [example](crate::ModifierLesson) of this modifier. It is
/// around the origin, and about a meter large.
#[derive(Clone, Debug)]
pub struct Sample {
    pub mesh: EditMesh,
    /// The mesh that the user edits, when it is not the one that the modifier gets.
    pub edited: Option<EditMesh>,
    /// The settings that are not the usual ones. The modifier does nothing without this.
    pub settings: Option<Map<String, Value>>,
    pub objects: Vec<SampleObject>,
    pub file: Option<Vec<u8>>,
    /// Drawn over the mesh.
    pub lines: Vec<Vec<Vec3>>,
    pub dots: Vec<Vec3>,
    pub paint: Paint,
    /// How far the faces go from each other after the modifier, to show which ones are attached.
    pub gap: f32,
    /// What the user reads beside the mesh, such as the value that changes.
    pub says: String,
}

impl Sample {
    /// The first of the [other objects](Self::with_object).
    pub const OTHER: Entity = Entity::new(0, 0);
    /// The second one.
    pub const SECOND: Entity = Entity::new(1, 0);
    /// The name of the group of [`weighted`](Self::weighted).
    pub const GROUP: &'static str = "Group";
    /// The path of the [file](Self::with_file).
    pub const FILE: &'static str = "example";

    /// A mesh with these faces.
    ///
    /// # Arguments
    ///
    /// * `positions` - Where the vertices are.
    /// * `faces` - The vertices of each face.
    /// * `edges` - The edges that no face has.
    ///
    /// # Panics
    ///
    /// Panics if there is no such mesh.
    pub fn new(positions: Vec<Vec3>, faces: &[Vec<u32>], edges: &[[u32; 2]]) -> Self {
        let mesh = EditMesh::new(positions, faces, edges);
        Self {
            mesh: mesh.expect("the mesh of an example is valid"),
            edited: None,
            settings: None,
            objects: Vec::new(),
            file: None,
            lines: Vec::new(),
            dots: Vec::new(),
            paint: Paint::Light,
            gap: 0.0,
            says: String::new(),
        }
    }

    /// A cube of a meter.
    ///
    /// # Arguments
    ///
    /// * `pieces` - How many pieces each side is cut into.
    pub fn cube(pieces: u32) -> Self {
        let (positions, faces) = cube(pieces, false);
        Self::new(positions, &faces, &[])
    }

    /// A flat square that looks up, 1.6 meters large.
    ///
    /// # Arguments
    ///
    /// * `pieces` - How many pieces each side is cut into.
    pub fn grid(pieces: u32) -> Self {
        const SIDE: f32 = 1.6;
        let along = |step: u32| (step as f32 / pieces as f32 - 0.5) * SIDE;
        let row = pieces + 1;
        let places = (0..row).flat_map(|z| (0..row).map(move |x| [x, z]));
        let positions = places.map(|[x, z]| Vec3::new(along(x), 0.0, along(z)));
        let squares = (0..pieces).flat_map(|z| (0..pieces).map(move |x| z * row + x));
        let faces = squares.map(|at| vec![at, at + row, at + row + 1, at + 1]);
        Self::new(positions.collect(), &faces.collect::<Vec<_>>(), &[])
    }

    /// A standing column.
    ///
    /// # Arguments
    ///
    /// * `sides` - How many sides it has.
    /// * `rows` - How many pieces each side is cut into.
    /// * `radius` - How far its edges are from its middle, in meters.
    /// * `height` - Its height, in meters.
    pub fn column(sides: u32, rows: u32, radius: f32, height: f32) -> Self {
        let place = |row: u32, side: u32| {
            let turn = Quat::from_rotation_y((side as f32 + 0.5) / sides as f32 * TAU);
            let up = (row as f32 / rows as f32 - 0.5) * height;
            turn * Vec3::X * radius + Vec3::Y * up
        };
        let places = (0..=rows).flat_map(|row| (0..sides).map(move |side| (row, side)));
        let positions = places.map(|(row, side)| place(row, side)).collect();
        let squares = (0..rows).flat_map(|row| (0..sides).map(move |side| (row, side)));
        let squares = squares.map(|(row, side)| {
            let (now, next) = (row * sides + side, row * sides + (side + 1) % sides);
            vec![now, next, next + sides, now + sides]
        });
        let ends = [
            (0..sides).rev().collect(),
            (rows * sides..(rows + 1) * sides).collect(),
        ];
        let faces: Vec<_> = squares.chain(ends).collect();
        Self::new(positions, &faces, &[])
    }

    /// A ball of 60 centimeters around its middle, whose faces go from the bottom to the top.
    ///
    /// # Arguments
    ///
    /// * `sides` - How many faces go around it.
    /// * `rows` - How many there are from the bottom to the top.
    pub fn ball(sides: u32, rows: u32) -> Self {
        const RADIUS: f32 = 0.6;
        let ring = |row: u32| {
            let up = (row as f32 / rows as f32 - 0.5) * TAU / 2.0;
            let (height, width) = up.sin_cos();
            (0..sides).map(move |side| {
                let turn = Quat::from_rotation_y(side as f32 / sides as f32 * TAU);
                (turn * Vec3::X * width + Vec3::Y * height) * RADIUS
            })
        };
        let mut positions = vec![-Vec3::Y * RADIUS];
        positions.extend((1..rows).flat_map(ring));
        positions.push(Vec3::Y * RADIUS);
        let top = positions.len() as u32 - 1;
        let at = |row: u32, side: u32| match row {
            0 => 0,
            row if row == rows => top,
            row => 1 + (row - 1) * sides + side % sides,
        };
        let places = (0..rows).flat_map(|row| (0..sides).map(move |side| (row, side)));
        let faces = places.map(|(row, side)| {
            let [low, high] = [row, row + 1];
            let mut face = vec![
                at(low, side),
                at(low, side + 1),
                at(high, side + 1),
                at(high, side),
            ];
            face.dedup();
            if face.first() == face.last() {
                face.pop();
            }
            face
        });
        Self::new(positions, &faces.collect::<Vec<_>>(), &[])
    }

    /// Edges without faces.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the vertices are.
    /// * `edges` - The ends of each edge.
    pub fn lines(places: &[[f32; 3]], edges: &[[u32; 2]]) -> Self {
        let places = places.iter().copied().map(Vec3::from).collect();
        Self::new(places, &[], edges)
    }

    /// Moves every vertex.
    ///
    /// # Arguments
    ///
    /// * `place` - Where each one goes, from where it is.
    #[must_use]
    pub fn moved(mut self, place: impl Fn([f32; 3]) -> [f32; 3]) -> Self {
        for position in self.mesh.positions_mut() {
            *position = place(position.to_array()).into();
        }
        self
    }

    /// Moves every vertex by a small length that seems random, but is always the same.
    ///
    /// # Arguments
    ///
    /// * `most` - The longest one, in meters.
    #[must_use]
    pub fn shaken(mut self, most: f32) -> Self {
        let part = |number: f32| (number.sin() * 43_758.547).fract();
        for (index, position) in self.mesh.positions_mut().iter_mut().enumerate() {
            let start = index as f32 * 12.989;
            let by = Vec3::new(part(start), part(start + 7.1), part(start + 3.7));
            *position += by * most;
        }
        self
    }

    /// Where the vertices are, as settings that remember them.
    pub fn places(&self) -> Value {
        let places = self.mesh.positions().iter();
        places.map(|place| place.to_array().to_vec()).collect()
    }

    /// The same with the edges of the mesh drawn over it, as they are now.
    #[must_use]
    pub fn outlined(mut self) -> Self {
        let edges = self.mesh.edges().iter();
        let edges = edges.map(|ends| ends.map(|end| self.mesh.position(end)).to_vec());
        let edges: Vec<_> = edges.collect();
        self.lines.extend(edges);
        self
    }

    /// Draws a line over the mesh.
    ///
    /// # Arguments
    ///
    /// * `places` - What it goes through.
    #[must_use]
    pub fn line(mut self, places: &[[f32; 3]]) -> Self {
        let places = places.iter().copied().map(Vec3::from).collect();
        self.lines.push(places);
        self
    }

    /// Draws a point over the mesh.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    #[must_use]
    pub fn dot(mut self, place: [f32; 3]) -> Self {
        self.dots.push(place.into());
        self
    }

    /// Applies the modifier, with a setting that is not the usual one.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the field.
    /// * `value` - Its value.
    #[must_use]
    pub fn set(mut self, name: &str, value: impl Into<Value>) -> Self {
        let settings = self.settings.get_or_insert_default();
        settings.insert(name.to_owned(), value.into());
        self
    }

    /// The same for a field that is another object.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the field.
    /// * `object` - The object.
    #[must_use]
    pub fn set_object(self, name: &str, object: Entity) -> Self {
        self.set(name, format!("{object:?}"))
    }

    /// Adds another object. A small cross shows it.
    ///
    /// # Arguments
    ///
    /// * `entity` - [`Self::OTHER`] or [`Self::SECOND`].
    /// * `at` - Where it is.
    #[must_use]
    pub fn with_object(self, entity: Entity, at: [f32; 3]) -> Self {
        self.with_placed(entity, Affine3A::from_translation(at.into()), None)
    }

    /// Adds another object that has a mesh. Its edges show it.
    ///
    /// # Arguments
    ///
    /// * `entity` - [`Self::OTHER`] or [`Self::SECOND`].
    /// * `at` - Where it is.
    /// * `sample` - Has its mesh.
    #[must_use]
    pub fn with_mesh(self, entity: Entity, at: [f32; 3], sample: Self) -> Self {
        let place = Affine3A::from_translation(at.into());
        self.with_placed(entity, place, Some(sample))
    }

    /// Adds another object.
    ///
    /// # Arguments
    ///
    /// * `entity` - [`Self::OTHER`] or [`Self::SECOND`].
    /// * `place` - Where it is.
    /// * `sample` - Has its mesh. `None` for an object without one.
    #[must_use]
    pub fn with_placed(mut self, entity: Entity, place: Affine3A, sample: Option<Self>) -> Self {
        self.objects.push(SampleObject {
            entity,
            place,
            mesh: sample.map(|sample| Arc::new(sample.mesh)),
        });
        self
    }

    /// Gives a file to the modifier. Its path is [`Self::FILE`].
    ///
    /// # Arguments
    ///
    /// * `bytes` - What is in the file.
    #[must_use]
    pub fn with_file(mut self, bytes: Vec<u8>) -> Self {
        self.file = Some(bytes);
        self
    }

    /// Tells the modifier how the mesh was before other ones changed it.
    ///
    /// # Arguments
    ///
    /// * `sample` - Has the mesh that the user edits.
    #[must_use]
    pub fn edited_as(mut self, sample: Self) -> Self {
        self.edited = Some(sample.mesh);
        self
    }

    /// Puts the vertices in the group [`Self::GROUP`].
    ///
    /// # Arguments
    ///
    /// * `weight` - The weight at each place, from 0 to 1.
    #[must_use]
    pub fn weighted(self, weight: impl Fn([f32; 3]) -> f32) -> Self {
        self.weighted_in(Self::GROUP, weight)
    }

    /// Puts the vertices in a group.
    ///
    /// # Arguments
    ///
    /// * `group` - Its name.
    /// * `weight` - The weight at each place, from 0 to 1.
    ///
    /// # Panics
    ///
    /// Panics if the mesh cannot have these weights.
    #[must_use]
    pub fn weighted_in(mut self, group: &str, weight: impl Fn([f32; 3]) -> f32) -> Self {
        let places = self.mesh.positions().iter();
        let weights: Vec<_> = places
            .map(|place| Some(weight(place.to_array()).clamp(0.0, 1.0)))
            .collect();
        let old = match self.mesh.weights().groups().is_empty() {
            true => {
                let nothing: Vec<Vec<Weight>> = vec![Vec::new(); weights.len()];
                Weights::new(Vec::new(), nothing).expect("no vertex is in a group")
            }
            false => self.mesh.weights().clone(),
        };
        let weights = old.with_group(group, weights);
        let fits = self.mesh.set_weights(weights);
        fits.expect("there is a weight for each vertex");
        self
    }

    /// Gives texture coordinates to the corners.
    ///
    /// # Arguments
    ///
    /// * `uv` - The ones at each place.
    ///
    /// # Panics
    ///
    /// Panics if the mesh cannot have texture coordinates.
    #[must_use]
    pub fn mapped(mut self, uv: impl Fn([f32; 3]) -> [f32; 2]) -> Self {
        let faces = self.mesh.faces().flat_map(|face| face.vertices());
        let places = faces.map(|vertex| self.mesh.position(vertex));
        let uvs: Vec<_> = places.map(|at| Vec2::from(uv(at.to_array()))).collect();
        let fits = self.mesh.set_values(Domain::Corner, "UV", uvs);
        fits.expect("there is a place for each corner");
        self
    }

    /// Makes light go over the edges without showing them.
    #[must_use]
    pub fn smooth(mut self) -> Self {
        let count = self.mesh.count(Domain::Face);
        let name = edit_mesh_types::names::SMOOTH;
        let fits = self.mesh.set_values(Domain::Face, name, vec![true; count]);
        fits.expect("there is a value for each face");
        self
    }

    /// Colors the mesh.
    ///
    /// # Arguments
    ///
    /// * `paint` - How.
    #[must_use]
    pub fn painted(mut self, paint: Paint) -> Self {
        self.paint = paint;
        self
    }

    /// Moves the faces away from each other after the modifier.
    ///
    /// # Arguments
    ///
    /// * `gap` - How far, in meters.
    #[must_use]
    pub fn spread(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Writes something beside the mesh.
    ///
    /// # Arguments
    ///
    /// * `text` - What the user reads. It has no words, since it is not translated.
    #[must_use]
    pub fn says(mut self, text: impl Into<String>) -> Self {
        self.says = text.into();
        self
    }

    /// The mesh once the modifier changed it.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the modifiers.
    /// * `component` - The one of the modifier.
    ///
    /// # Errors
    ///
    /// Fails if the plugin of the modifier is gone, or if the modifier refuses the settings or the mesh.
    pub fn applied(&self, world: WorldView, component: &str) -> Result<EditMesh, String> {
        let Some(settings) = &self.settings else {
            return Ok(self.mesh.clone());
        };
        let edited = self.edited.as_ref().unwrap_or(&self.mesh);
        let mut places = Places::default().with_edited(Arc::new(edited.clone()));
        for object in &self.objects {
            places = places.with(object.entity, object.place);
            if let Some(mesh) = &object.mesh {
                places = places.with_mesh(object.entity, mesh.clone());
            }
        }
        if let Some(file) = &self.file {
            places = places.with_file(Self::FILE, FileContent::new(Ok(file.clone())));
        }
        let extensions = world.resource::<Extensions>();
        let extensions = extensions.ok_or("there are no modifiers")?;
        let read = |kind: &dyn ModifierKind| {
            let is_it = kind.component() == component;
            is_it.then(|| kind.read(settings.clone().into()))
        };
        let mut kinds = extensions.get::<Modifiers>();
        let modifier = kinds.find_map(|kind| kind.call(read).flatten());
        let modifier = modifier.ok_or("there is no such modifier")??;
        let applied = modifier.apply(&self.mesh, &places);
        applied.map_err(|error| error.to_string())
    }
}

/// The vertices and the faces of a cube.
///
/// # Arguments
///
/// * `pieces` - How many pieces each side is cut into.
/// * `is_open` - Whether the top is missing.
pub(crate) fn cube(pieces: u32, is_open: bool) -> (Vec<Vec3>, Vec<Vec<u32>>) {
    let mut positions = Vec::new();
    let mut known = HashMap::new();
    let mut vertex = |place: [u32; 3]| {
        *known.entry(place).or_insert_with(|| {
            let place = place.map(|part| part as f32 / pieces as f32 - 0.5);
            positions.push(Vec3::from(place));
            positions.len() as u32 - 1
        })
    };
    let squares = (0..pieces).flat_map(|row| (0..pieces).map(move |column| (row, column)));
    let sides = (0..3).flat_map(|axis| [(axis, 0), (axis, pieces)]);
    let sides = sides.filter(|side| !is_open || *side != (1, pieces));
    let faces = sides.flat_map(|side| squares.clone().map(move |square| (side, square)));
    let faces = faces.map(|((axis, far), (row, column))| {
        let mut face = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(across, up)| {
            let mut place = [far; 3];
            place[(axis + 1) % 3] = row + across;
            place[(axis + 2) % 3] = column + up;
            vertex(place)
        });
        if far == 0 {
            face.reverse();
        }
        face.to_vec()
    });
    let faces = faces.collect();
    (positions, faces)
}
