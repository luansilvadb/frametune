// Cena do nvt-sim para Vulkan: a mesma de `cena.hlsl` (chão enorme e grade de
// prédios gerados a partir do índice do vértice e da instância). O naga
// converte para SPIR-V e ajusta o espaço de recorte (Y para baixo).
//
// No Vulkan, `instance_index` já inclui a primeira instância do draw: o lote
// vem do próprio draw, sem constantes extras.
//
// VARIANTE é trocada na geração do SPIR-V para tornar cada pixel shader único.

const VARIANTE: f32 = 0.0;
const COLUNAS: u32 = 200u;

struct Quadro {
    // Linhas da matriz vista×projeção: clip = (dot(l0, v), …).
    l0: vec4<f32>,
    l1: vec4<f32>,
    l2: vec4<f32>,
    l3: vec4<f32>,
    // x = tempo (s), y = amostras de textura por pixel (carga).
    p: vec4<f32>,
}

var<immediate> q: Quadro;

@group(0) @binding(0) var t: texture_2d_array<f32>;
@group(0) @binding(1) var s: sampler;

struct VSOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) n: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) camada: u32,
}

@vertex
fn vs(@builtin(vertex_index) vid: u32, @builtin(instance_index) id: u32) -> VSOut {
    var normais = array<vec3<f32>, 6>(
        vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0),
        vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 0.0, -1.0)
    );
    var cantos = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0)
    );
    let n = normais[vid / 6u];
    let c = cantos[vid % 6u];
    var a = vec3<f32>(0.0, 1.0, 0.0);
    if (abs(n.y) > 0.5) {
        a = vec3<f32>(1.0, 0.0, 0.0);
    }
    let b = cross(n, a);
    let lp = n + a * c.x + b * c.y;
    var wp: vec3<f32>;
    var uv: vec2<f32>;
    if (id == 0u) {
        wp = lp * vec3<f32>(4000.0, 1.0, 4000.0) - vec3<f32>(0.0, 1.0, 0.0);
        uv = (c * 0.5 + 0.5) * 800.0;
    } else {
        let k = id - 1u;
        let x = f32(k % COLUNAS) * 8.0 - f32(COLUNAS) * 4.0;
        let z = f32(k / COLUNAS) * 8.0;
        let h = 1.0 + fract(sin(f32(k) * 12.9898) * 43758.5453) * 6.0;
        wp = lp * vec3<f32>(2.0, h, 2.0) + vec3<f32>(x, h, z);
        uv = (c * 0.5 + 0.5) * vec2<f32>(1.0, h);
    }
    let v = vec4<f32>(wp, 1.0);
    var o: VSOut;
    o.pos = vec4<f32>(dot(q.l0, v), dot(q.l1, v), dot(q.l2, v), dot(q.l3, v));
    o.n = n;
    o.uv = uv;
    o.camada = id % 4u;
    return o;
}

@fragment
fn ps(i: VSOut) -> @location(0) vec4<f32> {
    var c = vec3<f32>(0.0);
    let amostras = max(i32(q.p.y), 1);
    for (var k = 0; k < amostras; k++) {
        let d = vec2<f32>(f32(k) * 0.0137, f32(k) * 0.0071);
        c += textureSample(t, s, i.uv * (1.0 + f32(k) * 0.01) + d, i.camada).rgb;
    }
    c /= f32(amostras);
    // Aritmética própria da variante: o driver não pode juntar shaders iguais.
    c = c * (1.0 + VARIANTE * 0.0001) + sin(c * (VARIANTE + 1.0)) * 0.001;
    let luz = saturate(dot(normalize(i.n), normalize(vec3<f32>(0.3, 1.0, 0.2)))) * 0.8 + 0.2;
    return vec4<f32>(c * luz, 1.0);
}
