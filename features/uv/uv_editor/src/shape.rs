use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, Topology, triangulate};
use editor_api::{Selection, WorldView};
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::{UVec2, Vec2};
use mesh_tools_types::Selection as Selected;
use scene_types::{Image, Material, MeshInstance};
use std::sync::Arc;
use uv_types::{UvPoints, names};

/// The mesh of the selected object, if it can be edited.
pub struct Edited {
    pub object: Entity,
    pub path: String,
    pub mesh: Arc<EditMesh>,
    /// Name of the image that its material shows.
    pub image: Option<String>,
}

impl Edited {
    /// The mesh of the main object that is selected. `None` if it cannot be edited.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `selection` - What the user selected.
    pub fn find(world: WorldView, selection: &Selection) -> Option<Self> {
        Self::of(world, selection.main()?)
    }

    /// The mesh of an object. `None` if it cannot be edited.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `object` - What has the mesh.
    pub fn of(world: WorldView, object: Entity) -> Option<Self> {
        let path = world.get::<EditableMesh>(object)?.path.clone();
        let assets = world.resource::<Assets>()?;
        let mesh = assets.get::<StoredMesh>(&path)?.0.clone();
        let image = image_of(world, &assets, object, &mesh);
        Some(Self {
            object,
            path,
            mesh,
            image,
        })
    }

    /// The size of its image in pixels, or of a square without any.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    pub fn size(&self, world: WorldView) -> Vec2 {
        let assets = world.resource::<Assets>();
        let image = self.image.as_deref();
        let size = assets
            .as_ref()
            .and_then(|assets| Some(assets.get::<Image>(image?)?.size()));
        size.map_or(Vec2::ONE, |size| UVec2::from(size).as_vec2())
    }
}

/// The color of the first material that is found: the one of a selected face, or the first.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `assets` - The files of the project that are loaded.
/// * `object` - What has the mesh.
/// * `mesh` - Its mesh.
fn image_of(world: WorldView, assets: &Assets, object: Entity, mesh: &EditMesh) -> Option<String> {
    let selected = Selected::of(mesh).elements(Domain::Face).next();
    let face = selected.or((mesh.count(Domain::Face) > 0).then_some(0));
    let material = mesh
        .materials()
        .get(face.map_or(0, |face| mesh.face_material(face)));
    let own = world
        .get::<MeshInstance>(object)
        .map(|it| it.material.clone());
    let mut names = material.cloned().into_iter().chain(own);
    names.find_map(|name| assets.get::<Material>(&name)?.images.color.clone())
}

/// What the panel shows of a mesh, computed again when it changes.
pub struct Shape {
    pub mesh: Arc<EditMesh>,
    /// Name of the texture coordinates.
    pub map: String,
    pub topology: Topology,
    pub points: UvPoints,
    /// The points of the triangles of the faces.
    pub triangles: Vec<[u32; 3]>,
    /// For each point.
    pub selected: Vec<bool>,
    pub pinned: Vec<bool>,
}

impl Shape {
    /// Computes what the panel shows. `None` if the mesh has no texture coordinates.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh to show.
    pub fn new(mesh: Arc<EditMesh>) -> Option<Self> {
        let map = mesh.drawn_uv()?.to_owned();
        let topology = Topology::new(&mesh);
        let uvs = mesh.values::<Vec2>(Domain::Corner, &map)?;
        let points = UvPoints::new(&mesh, &topology, uvs, &shown_faces(&mesh));
        let list = |name| {
            let corners = mesh.values::<bool>(Domain::Corner, name);
            corners.map_or(vec![false; points.places.len()], |it| points.of_corners(it))
        };
        Some(Self {
            selected: list(names::SELECTED),
            pinned: list(names::PINNED),
            triangles: triangles_of(&mesh, &points),
            map,
            topology,
            points,
            mesh,
        })
    }

    /// The mesh with other points selected. `None` if they are already.
    ///
    /// # Arguments
    ///
    /// * `selected` - Whether each point is selected.
    pub fn with_selected(&self, selected: &[bool]) -> Option<EditMesh> {
        (selected != self.selected).then(|| self.with_marks(names::SELECTED, selected))
    }

    /// The mesh with other points that unfolding leaves in place.
    ///
    /// # Arguments
    ///
    /// * `pinned` - Whether each point is left in place.
    pub fn with_pinned(&self, pinned: &[bool]) -> Option<EditMesh> {
        (pinned != self.pinned).then(|| self.with_marks(names::PINNED, pinned))
    }

    /// The mesh with other marks on its corners.
    ///
    /// # Arguments
    ///
    /// * `name` - The attribute that has them.
    /// * `points` - Whether each point is marked.
    fn with_marks(&self, name: &str, points: &[bool]) -> EditMesh {
        let mut mesh = EditMesh::clone(&self.mesh);
        let corners = mesh.values_mut::<bool>(Domain::Corner, name);
        self.points.write_corners(points, corners);
        mesh
    }

    /// The mesh with points at other places.
    ///
    /// # Arguments
    ///
    /// * `places` - The new texture coordinates of each point.
    pub fn with_places(&self, places: &[Vec2]) -> EditMesh {
        let mut mesh = EditMesh::clone(&self.mesh);
        self.points
            .write_places(places, mesh.values_mut(Domain::Corner, &self.map));
        mesh
    }

    /// The box around the selected points.
    pub fn selected_box(&self) -> Option<[Vec2; 2]> {
        let places = self.points.places.iter().zip(&self.selected);
        let places = places.filter_map(|(place, is_in)| is_in.then_some([*place; 2]));
        places.reduce(|[low, high], [place, _]| [low.min(place), high.max(place)])
    }
}

/// As the surface is cut, so that the faces that are drawn are the ones of the model.
///
/// # Arguments
///
/// * `mesh` - The surface.
/// * `points` - The corners of the faces that are shown, by place in the image.
fn triangles_of(mesh: &EditMesh, points: &UvPoints) -> Vec<[u32; 3]> {
    let triangles = points.faces().iter().flat_map(|face| {
        let around = mesh.face(*face);
        let places = around.vertices().map(|vertex| mesh.position(vertex));
        let triangles = triangulate(&places.collect::<Vec<_>>());
        let around: Vec<_> = points.face_points(mesh, *face).collect();
        triangles
            .into_iter()
            .map(move |triangle| triangle.map(|corner| around[corner]))
    });
    triangles.collect()
}

/// The faces that the user selected on the model, or all those that are not hidden.
///
/// # Arguments
///
/// * `mesh` - The mesh, with what the user selected and hid.
pub fn shown_faces(mesh: &EditMesh) -> Vec<u32> {
    let selected: Vec<_> = Selected::of(mesh).elements(Domain::Face).collect();
    match selected.is_empty() {
        true => Selected::of_faces(mesh, |_| true)
            .elements(Domain::Face)
            .collect(),
        false => selected,
    }
}
