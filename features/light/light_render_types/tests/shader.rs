use light_render_types::{LIGHTS_SHADER, MAX_LIGHTS};

#[test]
fn the_shader_has_room_for_as_many_lights() {
    assert!(LIGHTS_SHADER.contains(&format!("array<Light, {MAX_LIGHTS}>")));
}
