// Graue Flächen mit Meterraster. Die UVs aller Meshes sind in Metern.
import bevy_pbr::render::{
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
};

struct GridSettings {
    // x: Stärke des Rasters (0 = aus)
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> grid: GridSettings;

// Kantengeglättete Linien, die verschwinden, bevor sie flimmern.
fn lines(uv: vec2<f32>, spacing: f32, width: f32) -> f32 {
    let d = max(fwidth(uv) / spacing, vec2(1e-5));
    let p = abs(fract(uv / spacing - 0.5) - 0.5) / d;
    let l = 1.0 - clamp(p - (width - 1.0), vec2(0.0), vec2(1.0));
    let fade = 1.0 - smoothstep(vec2(0.08), vec2(0.3), d);
    let v = l * fade;
    return max(v.x, v.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let line = max(
        max(lines(in.uv, 1.0, 1.0) * 0.28, lines(in.uv, 10.0, 1.0) * 0.55),
        lines(in.uv, 100.0, 1.6) * 0.8,
    ) * grid.params.x;
    let c = pbr.material.base_color;
    pbr.material.base_color = vec4(c.rgb * (1.0 - line * 0.6), c.a);
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
