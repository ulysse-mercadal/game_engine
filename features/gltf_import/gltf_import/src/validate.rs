//! Checks what the `gltf` crate takes for granted, and would panic on. Files may come
//! from anywhere.

use gltf::accessor::{DataType, Dimensions};
use gltf::buffer::View;
use gltf::{Accessor, Primitive, Semantic};
use import_types::ImportError;

/// More than enough for a file. Without it, a tiny file could ask for all the memory.
const MAX_COUNT: usize = 1 << 26;

/// What comes before the content of a `.glb` file: `glTF`, the version, and the length of the
/// file with this.
const HEADER_LENGTH: usize = 12;

/// Checks the start of a `.glb` file. Any other content is right.
///
/// # Arguments
///
/// * `file` - The whole file.
///
/// # Errors
///
/// Fails if the file ends before its header does, or says so.
pub fn check_header(file: &[u8]) -> Result<(), ImportError> {
    if !file.starts_with(b"glTF") {
        return Ok(());
    }
    let length = file.get(8..HEADER_LENGTH).and_then(|it| it.try_into().ok());
    let length = length.map(u32::from_le_bytes);
    match length.is_some_and(|length| length as usize >= HEADER_LENGTH) {
        true => Ok(()),
        false => Err(ImportError::new("the file is cut short")),
    }
}

/// Checks that the meshes of a file fit in memory together. Each primitive has its own copy of
/// what it uses.
///
/// # Arguments
///
/// * `document` - The whole file.
///
/// # Errors
///
/// Fails if there are too many vertices. Those of a primitive that is refused do not count.
pub fn check_vertices(document: &gltf::Document) -> Result<(), ImportError> {
    let primitives = document.meshes().flat_map(|mesh| mesh.primitives());
    let counts = primitives.map(|primitive| {
        let vertices = primitive.get(&Semantic::Positions);
        let vertices = vertices.map_or(0, |accessor| accessor.count());
        let corners = primitive.indices().map_or(0, |accessor| accessor.count());
        vertices.max(corners)
    });
    let counts = counts.filter(|count| *count <= MAX_COUNT);
    match counts.fold(0, usize::saturating_add) <= MAX_COUNT {
        true => Ok(()),
        false => Err(ImportError::new("the file has too many vertices")),
    }
}

/// Checks everything that will be read for a primitive.
///
/// What the engine does not read is not checked.
///
/// # Arguments
///
/// * `primitive` - The primitive.
///
/// # Errors
///
/// Fails if something has another type than expected, is empty or too long, or is out
/// of its buffer.
pub fn check_primitive(primitive: &Primitive) -> Result<(), ImportError> {
    let is_float = |accessor: &Accessor| accessor.data_type() == DataType::F32;
    for (semantic, accessor) in primitive.attributes() {
        let is_expected = match semantic {
            Semantic::Positions | Semantic::Normals => {
                is_float(&accessor) && accessor.dimensions() == Dimensions::Vec3
            }
            Semantic::TexCoords(0) => {
                let kinds = [DataType::F32, DataType::U8, DataType::U16];
                let is_known = kinds.contains(&accessor.data_type());
                is_known && accessor.dimensions() == Dimensions::Vec2
            }
            _ => continue,
        };
        check_accessor(&accessor, is_expected)?;
    }
    if let Some(indices) = primitive.indices() {
        let kinds = [DataType::U8, DataType::U16, DataType::U32];
        let is_known = kinds.contains(&indices.data_type());
        check_accessor(
            &indices,
            is_known && indices.dimensions() == Dimensions::Scalar,
        )?;
    }
    Ok(())
}

/// Whether a primitive has weights with this number. Both parts have to be there.
///
/// # Arguments
///
/// * `primitive` - The primitive.
/// * `set` - Their number.
/// * `count` - How many vertices the primitive has.
///
/// # Errors
///
/// Fails if some vertices have no weight, if the weights have another type than
/// expected, or if they are out of their buffer.
pub fn check_weights(primitive: &Primitive, set: u32, count: usize) -> Result<bool, ImportError> {
    let joints = primitive.get(&Semantic::Joints(set));
    let weights = primitive.get(&Semantic::Weights(set));
    let (Some(joints), Some(weights)) = (joints, weights) else {
        return Ok(false);
    };
    let is_four = |accessor: &Accessor| accessor.dimensions() == Dimensions::Vec4;
    if joints.count() != count || weights.count() != count {
        return Err(ImportError::new("some vertices have no weight"));
    }
    let kinds = [DataType::U8, DataType::U16];
    check_accessor(
        &joints,
        is_four(&joints) && kinds.contains(&joints.data_type()),
    )?;
    let kinds = [DataType::F32, DataType::U8, DataType::U16];
    check_accessor(
        &weights,
        is_four(&weights) && kinds.contains(&weights.data_type()),
    )?;
    Ok(true)
}

/// Checks that a list can be read.
///
/// # Arguments
///
/// * `accessor` - The accessor.
/// * `has_expected_type` - Whether its values are what the format asks for.
///
/// # Errors
///
/// Fails if the values do not have the expected type, if the list is empty or too long,
/// or if it is out of its buffer.
pub fn check_accessor(accessor: &Accessor, has_expected_type: bool) -> Result<(), ImportError> {
    let index = accessor.index();
    if !has_expected_type {
        let message = format!("the accessor {index} has the wrong type");
        return Err(ImportError::new(message));
    }
    let count = accessor.count();
    if !(1..=MAX_COUNT).contains(&count) {
        let message = format!("the accessor {index} cannot have {count} elements");
        return Err(ImportError::new(message));
    }
    let size = accessor.size();
    if let Some(view) = accessor.view() {
        check_elements(&view, accessor.offset(), count, size)?;
    }
    if let Some(sparse) = accessor.sparse() {
        let (indices, values) = (sparse.indices(), sparse.values());
        let count = sparse.count();
        let index_size = indices.index_type().size();
        check_elements(&indices.view(), indices.offset(), count, index_size)?;
        check_elements(&values.view(), values.offset(), count, size)?;
    }
    Ok(())
}

/// Fails if elements go out of their view.
///
/// # Arguments
///
/// * `view` - The view.
/// * `offset` - Where the first one starts in the view, in bytes.
/// * `count` - How many there are.
/// * `size` - Size of one, in bytes.
fn check_elements(
    view: &View,
    offset: usize,
    count: usize,
    size: usize,
) -> Result<(), ImportError> {
    view_range(view)?;
    let stride = view.stride().unwrap_or(size);
    let last = count
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride));
    let end = last.and_then(|last| last.checked_add(offset)?.checked_add(size));
    let fits = end.is_some_and(|end| end <= view.length());
    (fits && stride >= size).then_some(()).ok_or_else(|| {
        let index = view.index();
        ImportError::new(format!("the buffer view {index} is too small"))
    })
}

/// Where a view is in its buffer.
///
/// # Arguments
///
/// * `view` - The view.
///
/// # Errors
///
/// Fails if it goes out of the buffer.
pub fn view_range(view: &View) -> Result<std::ops::Range<usize>, ImportError> {
    let start = view.offset();
    let end = start.checked_add(view.length());
    let end = end.filter(|end| *end <= view.buffer().length());
    end.map(|end| start..end).ok_or_else(|| {
        let index = view.index();
        ImportError::new(format!("the buffer view {index} is out of its buffer"))
    })
}

/// Checks that an image says where its data is. The data itself is not checked. The buffer view
/// comes first if there is also an address.
///
/// # Arguments
///
/// * `image` - The image.
///
/// # Errors
///
/// Fails if the image has no address, and no buffer view with the type of the image.
pub fn check_image(image: &gltf::json::Image) -> Result<(), ImportError> {
    let is_known = match image.buffer_view {
        Some(_) => image.mime_type.is_some(),
        None => image.uri.is_some(),
    };
    match is_known {
        true => Ok(()),
        false => Err(ImportError::new("it does not say where its data is")),
    }
}
