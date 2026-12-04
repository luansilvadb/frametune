//! Etapas da execução e carga de cada quadro:
//!
//! 1. **Preparo**: as três fases da carga em rodízio, com todas as
//!    variantes de shader na tela, até toda variante ter pipeline pronta e o
//!    cache de pipelines ficar estável e sem pipeline esperando (a
//!    compilação roda em paralelo; nada compila depois daqui); `inicio_ms`
//!    vai até aqui.
//! 2. **Aquecimento**: `--aquecer` s na carga mais pesada, câmera parada.
//! 3. **Medição**: `--segundos` s; a carga do quadro é
//!    `nvt_cena::carga(t, ciclo)` e a câmera e as luzes seguem `t`.
//! 4. **Fim**: guarda o resultado e encerra o `App`.

use std::sync::atomic::Ordering;

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::window::{Monitor, PrimaryMonitor, PrimaryWindow};
use nvt_cena::carga::{AQUECIMENTO, Carga, Fase};
use nvt_cena::{Opcoes, luz};

use crate::cena::{CameraCena, Extra, LuzCena, Materiais, transform_da_camera};
use crate::cpu::{self, LoteCpu};
use crate::janela;
use crate::material::MaterialCarga;
use crate::registro::{self, Amostra, Comum, Fim, qpc, qpc_freq};

/// Quadros seguidos de cada fase no rodízio do preparo.
pub const QUADROS_POR_FASE: u32 = 3;
/// Quadros seguidos com o cache de pipelines parado, sem pendências e com
/// todas as variantes prontas para encerrar o preparo.
pub const QUADROS_ESTAVEIS: u32 = 3;
/// Limite do preparo, em s.
pub const PREPARO_MAXIMO: i64 = 120;

/// Fases do rodízio do preparo.
const RODIZIO: [Fase; 3] = [Fase::Pesada, Fase::Leve, Fase::Cpu];

/// Etapa da execução.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Compilando pipelines.
    Preparando,
    /// Carga pesada antes do t0.
    Aquecendo,
    /// Janela medida.
    Medindo,
    /// Medição encerrada.
    Fim,
}

/// Estado da execução (mundo principal).
#[derive(Resource, Debug)]
pub struct Sessao {
    /// Opções da linha de comando.
    pub opcoes: Opcoes,
    /// Etapa atual.
    pub etapa: Etapa,
    /// Frequência do QPC.
    pub freq: i64,
    /// QPC do primeiro quadro (início do preparo).
    pub qpc_inicio: i64,
    /// Quadros do preparo.
    pub quadros_preparo: u32,
    /// Quadros seguidos com o cache de pipelines estável.
    pub estaveis: u32,
    /// Pipelines no cache no quadro anterior.
    pub ultimo_total: u32,
    /// Tempo de preparo, em ms.
    pub inicio_ms: f64,
    /// QPC do fim do aquecimento.
    pub aquecer_ate: i64,
    /// QPC do início da janela medida.
    pub qpc_t0: i64,
    /// Tempo da cena no quadro, em s.
    pub t: f32,
    /// Carga do quadro.
    pub carga: Carga,
    /// Pedido para trazer a janela à frente (troca de modo).
    pub trazer: bool,
    /// QPC da próxima amostra de primeiro plano.
    pub proxima_amostra: i64,
    /// Amostras de primeiro plano: (na frente, total).
    pub amostras_frente: (u32, u32),
    /// Pedido para retirar as entidades e os materiais do preparo.
    pub tirar_extras: bool,
}

impl Sessao {
    /// Sessão no início do preparo.
    pub fn nova(opcoes: &Opcoes) -> Self {
        Self {
            opcoes: opcoes.clone(),
            etapa: Etapa::Preparando,
            freq: qpc_freq(),
            qpc_inicio: 0,
            quadros_preparo: 0,
            estaveis: 0,
            ultimo_total: 0,
            inicio_ms: 0.0,
            aquecer_ate: 0,
            qpc_t0: 0,
            t: 0.0,
            carga: AQUECIMENTO,
            trazer: false,
            proxima_amostra: 0,
            amostras_frente: (0, 0),
            tirar_extras: false,
        }
    }

    /// Segundos de QPC desde `desde`.
    fn segundos_desde(&self, desde: i64, agora: i64) -> f64 {
        (agora - desde) as f64 / self.freq as f64
    }
}

/// Fase do quadro `q` do preparo.
pub fn fase_do_preparo(q: u32) -> Fase {
    RODIZIO[(q / QUADROS_POR_FASE) as usize % RODIZIO.len()]
}

/// Avança a etapa no começo do quadro e decide a carga e o tempo da cena.
pub fn avancar(
    mut sessao: ResMut<Sessao>,
    comum: Res<Comum>,
    mut amostra: ResMut<Amostra>,
    mut saida: MessageWriter<AppExit>,
    janelas: Query<&Window, With<PrimaryWindow>>,
    monitores: Query<&Monitor, With<PrimaryMonitor>>,
) {
    if comum.tem_erro() {
        // Erro no render (pipeline que não compila): sem medição.
        if sessao.etapa != Etapa::Fim {
            sessao.etapa = Etapa::Fim;
            saida.write(AppExit::error());
        }
        amostra.gravar = false;
        return;
    }
    let agora = qpc();
    // O início do quadro: o QPC logo depois do último present.
    let ultimo_present = match comum.ultimo_present.load(Ordering::Acquire) {
        0 => agora,
        q => q,
    };
    match sessao.etapa {
        Etapa::Preparando => {
            if sessao.qpc_inicio == 0 {
                sessao.qpc_inicio = agora;
            }
            let q = sessao.quadros_preparo;
            sessao.quadros_preparo += 1;
            sessao.t = 0.0;
            sessao.carga = fase_do_preparo(q).carga();
            let total = comum.pipelines.load(Ordering::Acquire);
            let pendentes = comum.pendentes.load(Ordering::Acquire);
            let variantes = comum.variantes_prontas.load(Ordering::Acquire);
            if pendentes == 0
                && variantes >= sessao.opcoes.variantes
                && total == sessao.ultimo_total
            {
                sessao.estaveis += 1;
            } else {
                sessao.estaveis = 0;
            }
            sessao.ultimo_total = total;
            let rodizio_completo = q >= QUADROS_POR_FASE * RODIZIO.len() as u32;
            if rodizio_completo && sessao.estaveis >= QUADROS_ESTAVEIS {
                // Em décimos de ms, como o `nvt-sim`.
                let ms = sessao.segundos_desde(sessao.qpc_inicio, agora) * 1000.0;
                sessao.inicio_ms = (ms * 10.0).round() / 10.0;
                sessao.etapa = Etapa::Aquecendo;
                sessao.aquecer_ate = agora + i64::from(sessao.opcoes.aquecer) * sessao.freq;
                sessao.carga = AQUECIMENTO;
                sessao.trazer = true;
                sessao.tirar_extras = true;
            } else if sessao.segundos_desde(sessao.qpc_inicio, agora) > PREPARO_MAXIMO as f64 {
                comum.falhar(format!(
                    "as pipelines não ficaram prontas em {PREPARO_MAXIMO} s ({pendentes} pendentes)"
                ));
                sessao.etapa = Etapa::Fim;
                saida.write(AppExit::error());
            }
        }
        Etapa::Aquecendo => {
            sessao.t = 0.0;
            sessao.carga = AQUECIMENTO;
            if agora >= sessao.aquecer_ate {
                sessao.etapa = Etapa::Medindo;
                sessao.qpc_t0 = ultimo_present;
                sessao.proxima_amostra = agora;
                sessao.carga = nvt_cena::carga(0.0, sessao.opcoes.ciclo as f32);
            }
        }
        Etapa::Medindo => {
            let t = sessao.segundos_desde(sessao.qpc_t0, agora);
            if t >= f64::from(sessao.opcoes.segundos) {
                let (largura, altura) = janelas
                    .iter()
                    .next()
                    .map_or((0, 0), |j| (j.physical_width(), j.physical_height()));
                let hz = monitores
                    .iter()
                    .next()
                    .and_then(|m| m.refresh_rate_millihertz)
                    .map(|mhz| (mhz + 500) / 1000);
                let (frente, total) = sessao.amostras_frente;
                comum.terminar(Fim {
                    inicio_ms: sessao.inicio_ms,
                    qpc_t0: sessao.qpc_t0,
                    qpc_fim: ultimo_present,
                    primeiro_plano: f64::from(frente) / f64::from(total.max(1)),
                    hz,
                    largura,
                    altura,
                });
                sessao.etapa = Etapa::Fim;
                saida.write(AppExit::Success);
            } else {
                sessao.t = t as f32;
                sessao.carga = nvt_cena::carga(sessao.t, sessao.opcoes.ciclo as f32);
            }
        }
        Etapa::Fim => {}
    }
    amostra.gravar = sessao.etapa == Etapa::Medindo;
}

/// Aplica a carga e o tempo do quadro à cena: câmera, luzes, amostras dos
/// materiais (só quando mudam), draws da fase da CPU e o trabalho de CPU.
#[allow(clippy::type_complexity)]
pub fn aplicar(
    sessao: Res<Sessao>,
    mut aplicada: Local<Option<Carga>>,
    mut cameras: Query<&mut Transform, With<CameraCena>>,
    mut luzes: Query<(&LuzCena, &mut Transform, &mut Visibility), Without<CameraCena>>,
    mut lotes: Query<&mut Visibility, (With<LoteCpu>, Without<LuzCena>)>,
    materiais: Option<ResMut<Assets<MaterialCarga>>>,
    handles: Option<Res<Materiais>>,
) {
    let (t, c) = (sessao.t, sessao.carga);
    for mut camera in &mut cameras {
        *camera = transform_da_camera(t);
    }
    for (luz_cena, mut transform, mut visibilidade) in &mut luzes {
        let acesa = luz_cena.0 < c.luzes;
        visibilidade.set_if_neq(if acesa {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if acesa {
            transform.translation = Vec3::from(luz(luz_cena.0, t));
        }
    }
    let lotes_visiveis = if c.draws.is_some() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut visibilidade in &mut lotes {
        visibilidade.set_if_neq(lotes_visiveis);
    }
    if aplicada.is_none_or(|a| a.amostras != c.amostras)
        && let (Some(mut materiais), Some(handles)) = (materiais, handles)
    {
        for h in &handles.cena {
            if let Some(mut m) = materiais.get_mut(h) {
                m.extension.amostras = c.amostras;
            }
        }
        *aplicada = Some(c);
    }
    cpu::trabalhar(c.trabalho_cpu);
}

/// Retira as entidades e os materiais do preparo quando ele termina: a cena
/// medida fica com os materiais da cena só.
pub fn tirar_extras(
    mut commands: Commands,
    mut sessao: ResMut<Sessao>,
    extras: Query<Entity, With<Extra>>,
    handles: Option<ResMut<Materiais>>,
) {
    if !std::mem::take(&mut sessao.tirar_extras) {
        return;
    }
    for e in &extras {
        commands.entity(e).despawn();
    }
    if let Some(mut h) = handles {
        h.extras.clear();
    }
}

/// Sistemas do simulador no mundo principal (rodam sem GPU).
pub fn adicionar(app: &mut App, opcoes: &Opcoes, comum: &Comum) {
    registro::adicionar(app, comum);
    app.insert_resource(Sessao::nova(opcoes))
        .add_systems(First, avancar)
        .add_systems(
            Update,
            (aplicar, tirar_extras, janela::primeiro_plano).chain(),
        );
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn rodizio_do_preparo() {
        let fases: Vec<_> = (0..9).map(fase_do_preparo).collect();
        assert_eq!(fases[..3], [Fase::Pesada; 3]);
        assert_eq!(fases[3..6], [Fase::Leve; 3]);
        assert_eq!(fases[6..], [Fase::Cpu; 3]);
        assert_eq!(fase_do_preparo(9), Fase::Pesada);
    }
}
