// Full-screen triangle blit shader.
// Generates a triangle that covers the entire viewport from vertex ID,
// then samples the Vello output texture.

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4f {
    // Full-screen triangle: three vertices that cover [-1,1] x [-1,1]
    var pos = array<vec2f, 3>(
        vec2f(-1.0, -1.0),
        vec2f( 3.0, -1.0),
        vec2f(-1.0,  3.0),
    );
    return vec4f(pos[vertex_index], 0.0, 1.0);
}

@group(0) @binding(0)
var vello_output: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) coord: vec4f) -> @location(0) vec4f {
    let tex_coord = vec2u(u32(coord.x), u32(coord.y));
    return textureLoad(vello_output, tex_coord, 0);
}
