use light_render_types::{GRID, LIGHTS_SHADER, LightUniform, MAX_SHADOW_MAPS, TABLE_WIDTH};

#[test]
fn the_shader_has_room_for_as_many_shadows() {
    assert!(LIGHTS_SHADER.contains(&format!("array<Shadow, {MAX_SHADOW_MAPS}>")));
}

#[test]
fn the_shader_reads_the_same_cells() {
    let [columns, rows, slices] = GRID;
    let grid = format!("GRID = vec3u({columns}u, {rows}u, {slices}u)");
    assert!(LIGHTS_SHADER.contains(&grid));
    assert!(LIGHTS_SHADER.contains(&format!("TABLE_WIDTH = {TABLE_WIDTH}u")));
    let pixels = size_of::<LightUniform>() / 16;
    assert!(LIGHTS_SHADER.contains(&format!("LIGHT_PIXELS = {pixels}u")));
}
