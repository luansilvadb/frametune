// Material leve das variantes de shader além das da cena (só no preparo do
// nvt-bevy): o pixel shader do nvt-sim (`cena.wgsl`), sem o PBR do Bevy. Exercita
// a compilação e o cache de shaders do driver sem o custo do PBR inteiro por
// variante (no DX12 o wgpu compila com o FXC, segundos por shader PBR).
//
// `constants::VARIANTE` vem do shader def que o `material.rs` põe em cada
// pipeline.

import bevy_pbr::render::forward_io::VertexOutput;

struct Carga {
    amostras: f32,
    camada: u32,
    escala: f32,
    folga: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> carga: Carga;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var textura: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var amostrador: sampler;

@fragment
fn fragment(vertice: VertexOutput) -> @location(0) vec4<f32> {
    let uv = vertice.world_position.xz * carga.escala;
    var c = vec3<f32>(0.0);
    let amostras = max(i32(carga.amostras), 1);
    for (var k = 0; k < amostras; k++) {
        let d = vec2<f32>(f32(k) * 0.0137, f32(k) * 0.0071);
        c += textureSample(textura, amostrador, uv * (1.0 + f32(k) * 0.01) + d, carga.camada).rgb;
    }
    c /= f32(amostras);
    let variante = f32(constants::VARIANTE);
    c = c * (1.0 + variante * 0.0001) + sin(c * (variante + 1.0)) * 0.001;
    let luz = saturate(dot(normalize(vertice.world_normal), normalize(vec3<f32>(0.3, 1.0, 0.2)))) * 0.8 + 0.2;
    return vec4<f32>(c * luz, 1.0);
}
