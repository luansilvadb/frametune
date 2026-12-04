// Material da cidade do nvt-bevy: o StandardMaterial do Bevy (PBR, sombras,
// luzes pontuais) com o laço de amostras de textura do nvt-sim (`cena.wgsl`)
// como custo de GPU controlado pela fase.
//
// `constants::VARIANTE` vem do shader def que o `material.rs` põe em cada
// pipeline: a aritmética muda por variante e o driver não junta os shaders.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Carga {
    // Amostras de textura por pixel (carga da fase).
    amostras: f32,
    // Camada da textura array.
    camada: u32,
    // Texels por unidade do mundo.
    escala: f32,
    folga: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> carga: Carga;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var textura: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var amostrador: sampler;

@fragment
fn fragment(vertice: VertexOutput, @builtin(front_facing) frente: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertice, frente);

    // Coordenadas pela posição no mundo, na face dominante.
    let p = vertice.world_position.xyz;
    let n = abs(vertice.world_normal);
    var uv = p.xz;
    if n.x > 0.5 {
        uv = p.zy;
    } else if n.z > 0.5 {
        uv = p.xy;
    }
    uv = uv * carga.escala;

    var c = vec3<f32>(0.0);
    let amostras = max(i32(carga.amostras), 1);
    for (var k = 0; k < amostras; k++) {
        let d = vec2<f32>(f32(k) * 0.0137, f32(k) * 0.0071);
        c += textureSample(textura, amostrador, uv * (1.0 + f32(k) * 0.01) + d, carga.camada).rgb;
    }
    c /= f32(amostras);
    let variante = f32(constants::VARIANTE);
    c = c * (1.0 + variante * 0.0001) + sin(c * (variante + 1.0)) * 0.001;

    pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * c, pbr.material.base_color.a);
    var saida: FragmentOutput;
    saida.color = apply_pbr_lighting(pbr);
    saida.color = main_pass_post_lighting_processing(pbr, saida.color);
    return saida;
}
