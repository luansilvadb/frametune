//! Materiais e variantes de shader.
//!
//! - [`MaterialCarga`]: o material da cidade, `ExtendedMaterial<StandardMaterial,
//!   CargaGpu>`, com o laço de `amostras` de textura do `nvt-sim` (shader WESL
//!   embutido, `carga.wesl`) e uma variante de shader por material (shader def
//!   `VARIANTE`, uma pipeline por variante; a cena tem ≤ 16).
//! - [`MaterialVariante`]: as variantes além das da cena (`--variantes` > 16),
//!   só no preparo, num material leve (o pixel shader do `nvt-sim`, sem o PBR,
//!   `variante.wesl`): compilar o PBR inteiro por variante leva segundos por
//!   shader (com o FXC, no DX12, ainda mais; a cena usa o DXC, veja `app`).

use bevy::asset::uuid_handle;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
    MaterialPipeline, MaterialPipelineKey,
};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::{ShaderDefVal, ShaderRef};

/// O material da cena.
pub type MaterialCarga = ExtendedMaterial<StandardMaterial, CargaGpu>;

/// Shader do material da cena, embutido no executável (0 bytes de asset em
/// disco).
pub const SHADER: Handle<Shader> = uuid_handle!("6a2f4b8e-2d1c-4c7e-9a51-3f0e8b7d2c14");
/// Shader do material leve das variantes.
pub const SHADER_VARIANTE: Handle<Shader> = uuid_handle!("0b7c5e1a-93d4-4f62-8a0e-5c2d71f9b346");

/// Fonte do shader da cena.
const FONTE: &str = include_str!("carga.wesl");
/// Fonte do shader das variantes.
const FONTE_VARIANTE: &str = include_str!("variante.wesl");

/// Nome do shader def da variante.
const VARIANTE: &str = "VARIANTE";

/// Extensão com a carga de GPU do material da cena.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(ChaveCarga)]
pub struct CargaGpu {
    /// Amostras de textura por pixel (`nvt_cena::Carga::amostras`).
    #[uniform(100)]
    pub amostras: f32,
    /// Camada da textura array.
    #[uniform(100)]
    pub camada: u32,
    /// Texels por unidade do mundo.
    #[uniform(100)]
    pub escala: f32,
    /// Alinhamento a 16 bytes.
    #[uniform(100)]
    pub folga: f32,
    /// Texturas procedurais (`nvt_cena::texturas`).
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    pub textura: Handle<Image>,
    /// Variante do shader (`--variantes`): cada valor é uma pipeline.
    pub variante: u32,
}

/// Material leve de uma variante de shader (só no preparo).
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
#[bind_group_data(ChaveCarga)]
pub struct MaterialVariante {
    /// Amostras de textura por pixel.
    #[uniform(0)]
    pub amostras: f32,
    /// Camada da textura array.
    #[uniform(0)]
    pub camada: u32,
    /// Texels por unidade do mundo.
    #[uniform(0)]
    pub escala: f32,
    /// Alinhamento a 16 bytes.
    #[uniform(0)]
    pub folga: f32,
    /// Texturas procedurais.
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    pub textura: Handle<Image>,
    /// Variante do shader.
    pub variante: u32,
}

/// Chave de especialização: só a variante.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChaveCarga {
    /// Variante do shader.
    pub variante: u32,
}

impl From<&CargaGpu> for ChaveCarga {
    fn from(m: &CargaGpu) -> Self {
        Self {
            variante: m.variante,
        }
    }
}

impl From<&MaterialVariante> for ChaveCarga {
    fn from(m: &MaterialVariante) -> Self {
        Self {
            variante: m.variante,
        }
    }
}

/// Shader def de uma variante.
pub fn def_da_variante(variante: u32) -> ShaderDefVal {
    ShaderDefVal::UInt(VARIANTE.into(), variante)
}

/// A variante de uma pipeline de fragmento dos materiais do simulador.
pub fn variante_da_pipeline(shader: &Handle<Shader>, defs: &[ShaderDefVal]) -> Option<u32> {
    if shader.id() != SHADER.id() && shader.id() != SHADER_VARIANTE.id() {
        return None;
    }
    defs.iter().find_map(|d| match d {
        ShaderDefVal::UInt(nome, v) if nome == VARIANTE => Some(*v),
        _ => None,
    })
}

/// Põe o shader def da variante no fragmento.
fn especializar(descriptor: &mut RenderPipelineDescriptor, chave: ChaveCarga) {
    if let Some(fragmento) = descriptor.fragment.as_mut() {
        fragmento.shader_defs.push(def_da_variante(chave.variante));
    }
}

impl MaterialExtension for CargaGpu {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        especializar(descriptor, key.bind_group_data);
        Ok(())
    }
}

impl Material for MaterialVariante {
    fn fragment_shader() -> ShaderRef {
        SHADER_VARIANTE.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        especializar(descriptor, key.bind_group_data);
        Ok(())
    }
}

/// Registra os materiais e os shaders embutidos.
pub fn registrar(app: &mut App) {
    app.add_plugins((
        MaterialPlugin::<MaterialCarga>::default(),
        MaterialPlugin::<MaterialVariante>::default(),
    ));
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    for (handle, fonte, caminho) in [
        (&SHADER, FONTE, "nvt_bevy/carga.wesl"),
        (&SHADER_VARIANTE, FONTE_VARIANTE, "nvt_bevy/variante.wesl"),
    ] {
        // UUID fixo: nunca falha.
        let _ = shaders.insert(handle.id(), Shader::from_wesl(fonte, caminho));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn variante_vira_shader_def() {
        assert_eq!(def_da_variante(7), ShaderDefVal::UInt("VARIANTE".into(), 7));
        let m = CargaGpu {
            amostras: 1.0,
            camada: 0,
            escala: 0.25,
            folga: 0.0,
            textura: Handle::default(),
            variante: 5,
        };
        assert_eq!(ChaveCarga::from(&m), ChaveCarga { variante: 5 });
        let leve = MaterialVariante {
            amostras: 1.0,
            camada: 0,
            escala: 0.25,
            folga: 0.0,
            textura: Handle::default(),
            variante: 40,
        };
        assert_eq!(ChaveCarga::from(&leve), ChaveCarga { variante: 40 });
    }

    #[test]
    fn variante_so_dos_shaders_do_simulador() {
        let defs = [ShaderDefVal::Bool("X".into(), true), def_da_variante(3)];
        assert_eq!(variante_da_pipeline(&SHADER, &defs), Some(3));
        assert_eq!(variante_da_pipeline(&SHADER_VARIANTE, &defs), Some(3));
        assert_eq!(variante_da_pipeline(&Handle::default(), &defs), None);
        assert_eq!(variante_da_pipeline(&SHADER, &defs[..1]), None);
    }

    #[test]
    fn shaders_usam_a_variante_e_as_ligacoes_do_material() {
        for (fonte, ligacoes) in [
            (FONTE, ["@binding(100)", "@binding(101)", "@binding(102)"]),
            (
                FONTE_VARIANTE,
                ["@binding(0)", "@binding(1)", "@binding(2)"],
            ),
        ] {
            assert!(fonte.contains("constants::VARIANTE"));
            for ligacao in ligacoes {
                assert!(fonte.contains(ligacao), "{ligacao}");
            }
        }
    }
}
