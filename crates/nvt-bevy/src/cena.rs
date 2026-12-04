//! Cidade procedural (0 bytes de asset, determinística pela semente): chão
//! com mips e amostrador anisotrópico 16×, 20 000 prédios instanciados,
//! ≤ 16 materiais ([`nvt_cena::sorteio::MATERIAIS`]), luz direcional com
//! sombras em [`CASCATAS`] cascatas, luzes pontuais animadas e câmera com
//! tonemapper sem LUT.
//!
//! Além da cena medida:
//! - [`LoteCpu`]: cópias (por dentro) de prédios espalhados, cada uma numa
//!   draw própria, visíveis só na fase presa na CPU;
//! - [`Extra`]: uma entidade por variante de shader além das 16 dos
//!   materiais, num material leve ([`MaterialVariante`]), só no preparo
//!   (aquecimento das pipelines).

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use bevy::render::batching::NoAutomaticBatching;
use bevy::render::render_resource::{
    Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::view::Tonemapping;
use nvt_cena::camera::{FOV_Y_GRAUS, LONGE, PERTO};
use nvt_cena::carga::{AQUECIMENTO, DRAWS_CPU, LUZES_MAX};
use nvt_cena::sorteio::MATERIAIS;
use nvt_cena::texturas::{CAMADAS, TEXTURA};
use nvt_cena::{Predio, olho_e_alvo};

use crate::cpu::LoteCpu;
use crate::fases::Sessao;
use crate::material::{CargaGpu, MaterialCarga, MaterialVariante};

/// Tonemapper da câmera: não depende das LUTs (`tonemapping_luts` fica de
/// fora do build).
pub const TONEMAPPER: Tonemapping = Tonemapping::SomewhatBoringDisplayTransform;

/// Cor do céu (a do `nvt-sim`).
pub const CEU: Color = Color::srgb(0.45, 0.6, 0.8);

/// Lado do chão (o do `nvt-sim`).
pub const LADO_CHAO: f32 = 8000.0;

/// Texels por unidade do mundo.
pub const ESCALA_TEXTURA: f32 = 0.25;

/// As cópias da fase da CPU ficam por dentro do prédio (sem briga de
/// profundidade; o custo é o da draw, não o dos pixels).
const ESCALA_LOTE: f32 = 0.97;

/// Cascatas de sombra da luz direcional (com 4, o recorte e a fila de cada
/// cascata deixavam a fase leve presa na CPU perto do Hz; fase B).
pub const CASCATAS: usize = 2;

/// Câmera da cena.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CameraCena;

/// Luz pontual `i` da cena (acesa se `i < Carga::luzes`).
#[derive(Component, Debug, Clone, Copy)]
pub struct LuzCena(pub u32);

/// Entidade só do preparo (variante além das dos materiais).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Extra;

/// Materiais criados: os da cena (≤ 16) e os do preparo.
#[derive(Resource, Debug, Default)]
pub struct Materiais {
    /// Materiais da cena medida.
    pub cena: Vec<Handle<MaterialCarga>>,
    /// Materiais das variantes extras (só no preparo).
    pub extras: Vec<Handle<MaterialVariante>>,
}

/// Textura array com as camadas procedurais do `nvt-cena`, mips completos e
/// amostrador anisotrópico 16×.
pub fn textura() -> Image {
    let mut imagem = Image::new_uninit(
        Extent3d {
            width: TEXTURA,
            height: TEXTURA,
            depth_or_array_layers: CAMADAS,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    imagem.data = Some(nvt_cena::texturas().concat());
    // Os níveis vêm em ordem (camada, mip).
    imagem.data_order = TextureDataOrder::LayerMajor;
    imagem.texture_descriptor.mip_level_count = nvt_cena::texturas::mips();
    imagem.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    imagem.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    });
    imagem
}

/// Posição e tamanho de um prédio (cubo unitário escalado).
pub fn transform_do_predio(p: &Predio) -> Transform {
    Transform {
        translation: Vec3::new(p.x, p.altura / 2.0, p.z),
        scale: Vec3::new(2.0 * p.meia_largura, p.altura, 2.0 * p.meia_largura),
        ..default()
    }
}

/// Transform da câmera no instante `t`.
pub fn transform_da_camera(t: f32) -> Transform {
    let (olho, alvo) = olho_e_alvo(t);
    Transform::from_translation(Vec3::from(olho)).looking_at(Vec3::from(alvo), Vec3::Y)
}

/// Componentes da câmera.
pub fn camera() -> (Camera3d, Tonemapping, Projection, Transform, CameraCena) {
    (
        Camera3d::default(),
        TONEMAPPER,
        Projection::Perspective(PerspectiveProjection {
            fov: FOV_Y_GRAUS.to_radians(),
            near: PERTO,
            far: LONGE,
            ..default()
        }),
        transform_da_camera(0.0),
        CameraCena,
    )
}

/// Índices dos prédios copiados para a fase da CPU: espalhados pela cidade.
pub fn indices_dos_lotes(predios: usize) -> impl Iterator<Item = usize> {
    let n = DRAWS_CPU as usize;
    (0..n).map(move |k| k * predios / n)
}

/// Cor do material `m`.
fn cor(m: u32) -> Color {
    Color::hsl(m as f32 * 360.0 / MATERIAIS as f32, 0.35, 0.65)
}

/// Monta a cena (sistema de `Startup`).
pub fn montar(
    mut commands: Commands,
    sessao: Res<Sessao>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut imagens: ResMut<Assets<Image>>,
    mut materiais: ResMut<Assets<MaterialCarga>>,
    mut leves: ResMut<Assets<MaterialVariante>>,
) {
    let o = &sessao.opcoes;
    let textura = imagens.add(textura());
    let mut criar = |variante: u32, m: u32| {
        materiais.add(MaterialCarga {
            base: StandardMaterial {
                base_color: cor(m),
                perceptual_roughness: 0.8,
                ..default()
            },
            extension: CargaGpu {
                amostras: AQUECIMENTO.amostras,
                camada: m % CAMADAS,
                escala: ESCALA_TEXTURA,
                folga: 0.0,
                textura: textura.clone(),
                variante,
            },
        })
    };
    // Material m da cena = variante m (módulo `--variantes`); as variantes
    // além das 16 só existem no preparo, no material leve.
    let cena: Vec<_> = (0..MATERIAIS).map(|m| criar(m % o.variantes, m)).collect();
    let extras: Vec<_> = (MATERIAIS..o.variantes)
        .map(|v| {
            leves.add(MaterialVariante {
                amostras: AQUECIMENTO.amostras,
                camada: v % CAMADAS,
                escala: ESCALA_TEXTURA,
                folga: 0.0,
                textura: textura.clone(),
                variante: v,
            })
        })
        .collect();

    let cubo = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let chao = meshes.add(Plane3d::default().mesh().size(LADO_CHAO, LADO_CHAO));
    commands.spawn((
        Mesh3d(chao),
        MeshMaterial3d(cena[0].clone()),
        Transform::default(),
    ));

    let predios = nvt_cena::predios(o.semente);
    let material = |m: u32| MeshMaterial3d(cena[m as usize].clone());
    commands.spawn_batch(
        predios
            .iter()
            .map(|p| {
                (
                    Mesh3d(cubo.clone()),
                    material(p.material),
                    transform_do_predio(p),
                )
            })
            .collect::<Vec<_>>(),
    );
    commands.spawn_batch(
        indices_dos_lotes(predios.len())
            .map(|i| {
                let p = &predios[i];
                let mut t = transform_do_predio(p);
                t.scale *= ESCALA_LOTE;
                (
                    Mesh3d(cubo.clone()),
                    material(p.material),
                    t,
                    Visibility::Hidden,
                    NoAutomaticBatching,
                    NoFrustumCulling,
                    NotShadowCaster,
                    LoteCpu,
                )
            })
            .collect::<Vec<_>>(),
    );
    for (i, h) in extras.iter().enumerate() {
        // Embaixo do chão, sempre desenhadas (sem recorte), sem sombra.
        commands.spawn((
            Mesh3d(cubo.clone()),
            MeshMaterial3d(h.clone()),
            Transform::from_xyz((i % 32) as f32 * 3.0, -20.0, 10.0 + (i / 32) as f32 * 3.0),
            NoFrustumCulling,
            NotShadowCaster,
            Extra,
        ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 8000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: CASCATAS,
            first_cascade_far_bound: 20.0,
            maximum_distance: 400.0,
            ..default()
        }
        .build(),
        Transform::default().looking_to(Vec3::new(-0.4, -1.0, 0.6), Vec3::Y),
    ));
    for i in 0..LUZES_MAX {
        commands.spawn((
            PointLight {
                color: Color::hsl(i as f32 * 137.5 % 360.0, 0.8, 0.6),
                intensity: 300_000.0,
                range: 24.0,
                radius: 0.3,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(Vec3::from(nvt_cena::luz(i, 0.0))),
            Visibility::Visible,
            LuzCena(i),
        ));
    }
    commands.spawn(camera());
    commands.insert_resource(Materiais { cena, extras });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tonemapper_sem_lut() {
        assert_eq!(camera().1, Tonemapping::SomewhatBoringDisplayTransform);
        assert_eq!(TONEMAPPER, Tonemapping::SomewhatBoringDisplayTransform);
        let manifesto = include_str!("../Cargo.toml");
        for feature in ["tonemapping_luts", "ktx2", "zstd_rust"] {
            assert!(!manifesto.contains(feature), "{feature} no Cargo.toml");
        }
    }

    #[test]
    fn textura_com_mips_e_camadas() {
        let t = textura();
        let d = &t.texture_descriptor;
        assert_eq!(d.size.depth_or_array_layers, CAMADAS);
        assert_eq!(d.mip_level_count, nvt_cena::texturas::mips());
        let bytes: usize = nvt_cena::texturas().iter().map(Vec::len).sum();
        assert_eq!(t.data.as_ref().map(Vec::len), Some(bytes));
        assert_eq!(t.data_order, TextureDataOrder::LayerMajor);
        match &t.sampler {
            ImageSampler::Descriptor(s) => assert_eq!(s.anisotropy_clamp, 16),
            ImageSampler::Default => panic!("amostrador padrão"),
        }
    }

    #[test]
    fn lotes_espalhados_e_distintos() {
        let n = nvt_cena::sorteio::COLUNAS as usize * nvt_cena::sorteio::FILEIRAS as usize;
        let lotes: Vec<_> = indices_dos_lotes(n).collect();
        assert_eq!(lotes.len(), DRAWS_CPU as usize);
        assert!(lotes.windows(2).all(|p| p[0] < p[1]));
        assert!(*lotes.last().unwrap() < n);
    }

    #[test]
    fn predio_apoiado_no_chao() {
        let p = Predio {
            x: 8.0,
            z: 16.0,
            meia_largura: 2.0,
            altura: 10.0,
            material: 3,
        };
        let t = transform_do_predio(&p);
        assert_eq!(t.translation, Vec3::new(8.0, 5.0, 16.0));
        assert_eq!(t.scale, Vec3::new(4.0, 10.0, 4.0));
    }

    #[test]
    fn camera_olha_para_o_alvo() {
        for t in [0.0, 3.3, 11.9] {
            let (olho, alvo) = olho_e_alvo(t);
            let c = transform_da_camera(t);
            let frente = (Vec3::from(alvo) - Vec3::from(olho)).normalize();
            assert!(c.forward().dot(frente) > 0.9999, "t = {t}");
        }
    }
}
