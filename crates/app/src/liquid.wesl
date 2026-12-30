// Wasser, Lava, Sumpf und Eis: ruhige Muster, an denen man Art und Strömung
// erkennt. Die UVs sind in Metern; bei Flüssen zeigt V flussabwärts.
import bevy_pbr::render::{
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
};

struct LiquidSettings {
    // x: 0 Wasser, 1 Lava, 2 Sumpf, 3 Eis; y: Strömung in m/s
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> liquid: LiquidSettings;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x);
    let b = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

// Schmale helle Linien, wo zwei Rauschfelder gleich hoch sind.
fn veins(p: vec2<f32>, shift: vec2<f32>, width: f32) -> f32 {
    let d = abs(noise(p + shift) - noise(p.yx * 1.13 - shift + 17.0));
    return 1.0 - smoothstep(0.0, width, d);
}

// Blendet Muster aus, bevor sie in der Ferne flimmern.
fn visible(uv: vec2<f32>, size: f32) -> f32 {
    let w = fwidth(uv) / size;
    return 1.0 - smoothstep(0.04, 0.14, max(w.x, w.y));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    let kind = liquid.params.x;
    let t = globals.time;
    // Flüsse ziehen ihr Muster in Fließrichtung in die Länge.
    let speed = liquid.params.y;
    let stretch = select(vec2(1.0), vec2(1.0, 0.35), speed > 0.0);
    let uv = (in.uv - vec2(0.0, speed * t)) * stretch;
    let near = visible(in.uv, 2.0);
    let far = visible(in.uv, 14.0);
    var c = pbr.material.base_color;
    var glow = pbr.material.emissive;
    if kind < 0.5 {
        let small = veins(uv / 2.0, vec2(t * 0.12, t * 0.07), 0.07) * near;
        let large = veins(uv / 14.0, vec2(t * 0.03, -t * 0.02), 0.06) * far;
        c = vec4(mix(c.rgb, vec3(1.0), small * 0.28 + large * 0.1), min(c.a + small * 0.1, 1.0));
    } else if kind < 1.5 {
        // Dunkle Kruste, aus deren Rissen es leuchtet.
        let crust = smoothstep(0.35, 0.75, noise(uv / 5.0 + t * 0.015)) * far;
        let cracks = veins(uv / 3.0, vec2(t * 0.02, 0.0), 0.16) * visible(in.uv, 3.0);
        let dark = crust * (1.0 - cracks);
        c = vec4(c.rgb * (1.0 - dark * 0.8), c.a);
        glow = vec4(glow.rgb * (1.0 - dark * 0.9) * (0.9 + 0.1 * sin(t * 0.8)), glow.a);
    } else if kind < 2.5 {
        let moss = smoothstep(0.45, 0.6, noise(uv / 3.5) * 0.7 + noise(uv / 1.1) * 0.3) * visible(in.uv, 3.5);
        let bubble = veins(uv / 1.6, vec2(t * 0.02, t * 0.015), 0.03) * near;
        c = vec4(c.rgb * (0.72 + moss * 0.5) + bubble * 0.06, c.a);
    } else {
        let cracks = veins(uv / 7.0, vec2(0.0), 0.02) * visible(in.uv, 5.0);
        let frost = noise(uv / 9.0) * 0.12 * far;
        c = vec4(mix(c.rgb, vec3(1.0), cracks * 0.55 + frost), c.a);
    }
    pbr.material.base_color = c;
    pbr.material.emissive = glow;
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
