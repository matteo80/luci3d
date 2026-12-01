// Vista 3D del palco: superfici illuminate e luce additiva (fasci, chiazze, fumo).

struct Uniforms {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: Uniforms;

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs(v: VIn) -> VOut {
    var o: VOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.world = v.pos;
    o.normal = v.normal;
    o.color = v.color;
    return o;
}

// Superfici: luce ambiente + una luce diffusa dall'alto. Normale nulla = emissivo (lenti accese).
@fragment
fn fs_lit(i: VOut) -> @location(0) vec4<f32> {
    if (length(i.normal) < 0.5) {
        return vec4<f32>(i.color.rgb, 1.0);
    }
    let n = normalize(i.normal);
    let l = normalize(vec3<f32>(0.3, 1.0, 0.7));
    let k = 0.35 + 0.65 * max(dot(n, l), 0.0);
    return vec4<f32>(i.color.rgb * k, 1.0);
}

// Luce additiva. Con la normale (fasci) l'intensità cresce dove il cono è visto "di taglio",
// cioè al centro del fascio, e sfuma sui bordi: effetto volumetrico economico.
@fragment
fn fs_add(i: VOut) -> @location(0) vec4<f32> {
    var k = i.color.a;
    if (length(i.normal) > 0.5) {
        let v = normalize(u.eye.xyz - i.world);
        let f = abs(dot(normalize(i.normal), v));
        k = k * f * f;
    }
    return vec4<f32>(i.color.rgb * k, 0.0);
}
