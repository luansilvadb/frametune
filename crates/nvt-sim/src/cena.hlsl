// Cena do nvt-sim: um chão enorme (ângulos rasantes, onde a filtragem
// anisotrópica pesa) e uma grade de prédios, todos gerados no vertex shader a
// partir de SV_VertexID/SV_InstanceID (sem vertex buffer).
//
// VARIANTE (definida na compilação) torna cada pixel shader único, para o
// driver compilar e guardar cada um no shader cache.

cbuffer Quadro : register(b0)
{
    row_major float4x4 vp;
    // x = tempo (s), y = amostras de textura por pixel (carga), z, w livres
    float4 p;
};

cbuffer Lote : register(b1)
{
    // x = primeira instância deste lote
    uint4 lote;
};

Texture2DArray T : register(t0);
SamplerState S : register(s0);

struct VSOut
{
    float4 pos : SV_Position;
    float3 n : NORMAL;
    float2 uv : TEXCOORD0;
    nointerpolation uint camada : CAMADA;
};

static const float3 NORMAIS[6] = {
    float3(1, 0, 0), float3(-1, 0, 0), float3(0, 1, 0),
    float3(0, -1, 0), float3(0, 0, 1), float3(0, 0, -1)
};
static const float2 CANTOS[6] = {
    float2(-1, -1), float2(1, -1), float2(1, 1),
    float2(-1, -1), float2(1, 1), float2(-1, 1)
};

#define COLUNAS 200

VSOut vs(uint vid : SV_VertexID, uint iid : SV_InstanceID)
{
    uint id = iid + lote.x;
    float3 n = NORMAIS[vid / 6];
    float2 q = CANTOS[vid % 6];
    float3 a = abs(n.y) > 0.5 ? float3(1, 0, 0) : float3(0, 1, 0);
    float3 b = cross(n, a);
    float3 lp = n + a * q.x + b * q.y;
    float3 wp;
    float2 uv;
    if (id == 0)
    {
        wp = lp * float3(4000, 1, 4000) - float3(0, 1, 0);
        uv = (q * 0.5 + 0.5) * 800;
    }
    else
    {
        uint k = id - 1;
        float x = (k % COLUNAS) * 8.0 - COLUNAS * 4.0;
        float z = (k / COLUNAS) * 8.0;
        float h = 1 + frac(sin(k * 12.9898) * 43758.5453) * 6;
        wp = lp * float3(2, h, 2) + float3(x, h, z);
        uv = (q * 0.5 + 0.5) * float2(1, h);
    }
    VSOut o;
    o.pos = mul(vp, float4(wp, 1));
    o.n = n;
    o.uv = uv;
    o.camada = id % 4;
    return o;
}

float4 ps(VSOut i) : SV_Target
{
    float3 c = 0;
    int amostras = max((int)p.y, 1);
    [loop]
    for (int k = 0; k < amostras; k++)
    {
        float2 d = float2(k * 0.0137, k * 0.0071);
        c += T.Sample(S, float3(i.uv * (1 + k * 0.01) + d, i.camada)).rgb;
    }
    c /= amostras;
    // Aritmética própria da variante: o driver não pode juntar shaders iguais.
    c = c * (1 + VARIANTE * 0.0001) + sin(c * (VARIANTE + 1)) * 0.001;
    float luz = saturate(dot(normalize(i.n), normalize(float3(0.3, 1, 0.2)))) * 0.8 + 0.2;
    return float4(c * luz, 1);
}
