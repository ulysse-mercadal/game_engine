use egui::{Color32, Image, ImageSource, Pos2, Rect, Ui, Vec2, load::Bytes};

/// Pictures drawn with lines, on a grid of 16. They take the color of the text around
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Add,
    Animation,
    Bisect,
    Blur,
    Bone,
    Brush,
    Build,
    Cage,
    Camera,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    Clone,
    Close,
    Collision,
    Cone,
    Cube,
    Curve,
    Cylinder,
    Delete,
    Detach,
    Duplicate,
    Edge,
    Error,
    Eyedropper,
    Face,
    File,
    Fill,
    FirstFrame,
    Folder,
    Gizmo,
    Grid,
    Group,
    Handle,
    Hidden,
    Icosphere,
    Info,
    Keyframe,
    Knife,
    LastFrame,
    Link,
    Lock,
    Magnet,
    Material,
    Measure,
    Merge,
    Mesh,
    Modifier,
    Moon,
    Move,
    NextFrame,
    NextKey,
    Options,
    Particles,
    Pause,
    Play,
    Plugin,
    PointLight,
    PreviousKey,
    Record,
    Redo,
    Remove,
    Reset,
    Restart,
    Rotate,
    RoundCube,
    Save,
    Scale,
    Scene,
    Script,
    Search,
    SeeThrough,
    Select,
    Sky,
    Smear,
    Sound,
    Sphere,
    Spin,
    Spread,
    StartPoint,
    Stats,
    Stop,
    Sun,
    Swap,
    Texture,
    Transform,
    Undo,
    Vertex,
    Visible,
    Warning,
    World,
}

/// Size of an icon in a line or a button.
pub const SMALL: f32 = 14.0;
/// Size of an icon in the toolbar.
pub const LARGE: f32 = 16.0;
/// Size of a chevron.
pub const CHEVRON: f32 = 12.0;

macro_rules! source {
    ($name:literal) => {
        (
            concat!("bytes://ui_kit/", $name, ".svg"),
            include_bytes!(concat!("../icons/", $name, ".svg")),
        )
    };
}

impl Icon {
    /// Draws the icon around a point.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `center` - The middle of the icon.
    /// * `size` - The length of its sides.
    /// * `color` - Its color.
    pub fn paint(self, ui: &Ui, center: Pos2, size: f32, color: Color32) {
        let area = Rect::from_center_size(center, Vec2::splat(size));
        self.image().tint(color).paint_at(ui, area);
    }

    fn image(self) -> Image<'static> {
        let (uri, bytes) = self.source();
        Image::new(ImageSource::Bytes {
            uri: uri.into(),
            bytes: Bytes::Static(bytes),
        })
    }

    fn source(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Add => source!("add"),
            Self::Animation => source!("animation"),
            Self::Bisect => source!("bisect"),
            Self::Blur => source!("blur"),
            Self::Bone => source!("bone"),
            Self::Brush => source!("brush"),
            Self::Build => source!("build"),
            Self::Cage => source!("cage"),
            Self::Camera => source!("camera"),
            Self::Check => source!("check"),
            Self::ChevronDown => source!("chevron_down"),
            Self::ChevronLeft => source!("chevron_left"),
            Self::ChevronRight => source!("chevron_right"),
            Self::ChevronUp => source!("chevron_up"),
            Self::Clone => source!("clone"),
            Self::Close => source!("close"),
            Self::Collision => source!("collision"),
            Self::Cone => source!("cone"),
            Self::Cube => source!("cube"),
            Self::Curve => source!("curve"),
            Self::Cylinder => source!("cylinder"),
            Self::Delete => source!("delete"),
            Self::Detach => source!("detach"),
            Self::Duplicate => source!("duplicate"),
            Self::Edge => source!("edge"),
            Self::Error => source!("error"),
            Self::Eyedropper => source!("eyedropper"),
            Self::Face => source!("face"),
            Self::File => source!("file"),
            Self::Fill => source!("fill"),
            Self::FirstFrame => source!("first_frame"),
            Self::Folder => source!("folder"),
            Self::Gizmo => source!("gizmo"),
            Self::Grid => source!("grid"),
            Self::Group => source!("group"),
            Self::Handle => source!("handle"),
            Self::Hidden => source!("hidden"),
            Self::Icosphere => source!("icosphere"),
            Self::Info => source!("info"),
            Self::Keyframe => source!("keyframe"),
            Self::Knife => source!("knife"),
            Self::LastFrame => source!("last_frame"),
            Self::Link => source!("link"),
            Self::Lock => source!("lock"),
            Self::Magnet => source!("magnet"),
            Self::Material => source!("material"),
            Self::Measure => source!("measure"),
            Self::Merge => source!("merge"),
            Self::Mesh => source!("mesh"),
            Self::Modifier => source!("modifier"),
            Self::Moon => source!("moon"),
            Self::Move => source!("move"),
            Self::NextFrame => source!("next_frame"),
            Self::NextKey => source!("next_key"),
            Self::Options => source!("options"),
            Self::Particles => source!("particles"),
            Self::Pause => source!("pause"),
            Self::Play => source!("play"),
            Self::Plugin => source!("plugin"),
            Self::PointLight => source!("point_light"),
            Self::PreviousKey => source!("previous_key"),
            Self::Record => source!("record"),
            Self::Redo => source!("redo"),
            Self::Remove => source!("remove"),
            Self::Reset => source!("reset"),
            Self::Restart => source!("restart"),
            Self::Rotate => source!("rotate"),
            Self::RoundCube => source!("round_cube"),
            Self::Save => source!("save"),
            Self::Scale => source!("scale"),
            Self::Scene => source!("scene"),
            Self::Script => source!("script"),
            Self::Search => source!("search"),
            Self::SeeThrough => source!("see_through"),
            Self::Select => source!("select"),
            Self::Sky => source!("sky"),
            Self::Smear => source!("smear"),
            Self::Sound => source!("sound"),
            Self::Sphere => source!("sphere"),
            Self::Spin => source!("spin"),
            Self::Spread => source!("spread"),
            Self::StartPoint => source!("start_point"),
            Self::Stats => source!("stats"),
            Self::Stop => source!("stop"),
            Self::Sun => source!("sun"),
            Self::Swap => source!("swap"),
            Self::Texture => source!("texture"),
            Self::Transform => source!("transform"),
            Self::Undo => source!("undo"),
            Self::Vertex => source!("vertex"),
            Self::Visible => source!("visible"),
            Self::Warning => source!("warning"),
            Self::World => source!("world"),
        }
    }
}
