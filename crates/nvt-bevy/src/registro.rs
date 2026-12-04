//! Registro por quadro, em QPC, no formato do contrato (`inicio,amostra`):
//!
//! - `inicio`: QPC logo depois do present do quadro anterior (o
//!   `CPUStartTime` do PresentMon), lido no mundo de render por
//!   [`depois_do_present`], depois do `render_system`;
//! - `amostra`: QPC da leitura da entrada do quadro, em
//!   `PreUpdate.after(InputSystems)` ([`ler_entrada`]), levado ao mundo de
//!   render pelo recurso [`Amostra`].
//!
//! O vetor é pré-alocado ([`capacidade`]) e só recebe quadros durante a
//! medição; a saída recorta a janela `qpc_t0..qpc_fim` ([`na_janela`]).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::material::variante_da_pipeline;
use bevy::app::AppExit;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor};
use bevy::render::renderer::{RenderAdapterInfo, render_system};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::ShaderCacheError;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

/// Teto de quadros por segundo previsto no registro (o mesmo do `nvt-sim`).
pub const QUADROS_POR_SEGUNDO: usize = 8000;

/// QPC agora.
pub fn qpc() -> i64 {
    let mut v = 0i64;
    // SAFETY: ponteiro para um i64 vivo.
    unsafe { QueryPerformanceCounter(&mut v) };
    v
}

/// Frequência do QPC.
pub fn qpc_freq() -> i64 {
    let mut v = 0i64;
    // SAFETY: ponteiro para um i64 vivo.
    unsafe { QueryPerformanceFrequency(&mut v) };
    v
}

/// Quadros reservados para `segundos` de medição.
pub fn capacidade(segundos: u32) -> usize {
    segundos as usize * QUADROS_POR_SEGUNDO
}

/// Só os pares com `inicio` em `[qpc_t0, qpc_fim)`.
pub fn na_janela(quadros: &[(i64, i64)], qpc_t0: i64, qpc_fim: i64) -> Vec<(i64, i64)> {
    quadros
        .iter()
        .copied()
        .filter(|(inicio, _)| (qpc_t0..qpc_fim).contains(inicio))
        .collect()
}

/// O que a medição guarda ao terminar (lido pela [`crate::saida`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fim {
    /// Tempo de preparo (pipelines e variantes), em ms.
    pub inicio_ms: f64,
    /// QPC do início da janela medida.
    pub qpc_t0: i64,
    /// QPC do fim da janela medida.
    pub qpc_fim: i64,
    /// Fração das amostras com a janela em primeiro plano.
    pub primeiro_plano: f64,
    /// Hz do monitor principal.
    pub hz: Option<u32>,
    /// Largura da superfície.
    pub largura: u32,
    /// Altura da superfície.
    pub altura: u32,
}

/// Estado dividido entre o mundo principal, o mundo de render e o `main`
/// (que escreve a saída depois que o `App` termina).
#[derive(Debug)]
pub struct Dados {
    /// `(inicio, amostra)` por quadro apresentado durante a medição.
    quadros: Mutex<Vec<(i64, i64)>>,
    /// QPC logo depois do último present.
    pub ultimo_present: AtomicI64,
    /// Pipelines esperando compilação no último quadro de render.
    pub pendentes: AtomicU32,
    /// Pipelines no cache no último quadro de render.
    pub pipelines: AtomicU32,
    /// Variantes de shader distintas com pipeline pronta.
    pub variantes_prontas: AtomicU32,
    /// Nome do adaptador que o wgpu escolheu.
    adaptador: Mutex<String>,
    /// Resultado da medição, quando ela termina.
    fim: Mutex<Option<Fim>>,
    /// Erro de execução que encerrou o `App`.
    erro: Mutex<Option<String>>,
    /// Houve erro (leitura sem trava a cada quadro).
    com_erro: AtomicBool,
}

fn travar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dados {
    /// Com espaço para `segundos` de medição.
    pub fn novo(segundos: u32) -> Self {
        Self {
            quadros: Mutex::new(Vec::with_capacity(capacidade(segundos))),
            ultimo_present: AtomicI64::new(0),
            pendentes: AtomicU32::new(0),
            pipelines: AtomicU32::new(0),
            variantes_prontas: AtomicU32::new(0),
            adaptador: Mutex::new(String::new()),
            fim: Mutex::new(None),
            erro: Mutex::new(None),
            com_erro: AtomicBool::new(false),
        }
    }

    /// Guarda um quadro, se ainda cabe (nunca realoca durante a medição).
    pub fn gravar(&self, quadro: (i64, i64)) {
        let mut q = travar(&self.quadros);
        if q.len() < q.capacity() {
            q.push(quadro);
        }
    }

    /// Cópia dos quadros gravados.
    pub fn quadros(&self) -> Vec<(i64, i64)> {
        travar(&self.quadros).clone()
    }

    /// Nome do adaptador.
    pub fn adaptador(&self) -> String {
        travar(&self.adaptador).clone()
    }

    /// Guarda o resultado da medição.
    pub fn terminar(&self, fim: Fim) {
        *travar(&self.fim) = Some(fim);
    }

    /// O resultado da medição, se ela terminou.
    pub fn fim(&self) -> Option<Fim> {
        travar(&self.fim).clone()
    }

    /// Registra um erro de execução (o primeiro vale).
    pub fn falhar(&self, erro: String) {
        travar(&self.erro).get_or_insert(erro);
        self.com_erro.store(true, Ordering::Release);
    }

    /// Houve erro de execução?
    pub fn tem_erro(&self) -> bool {
        self.com_erro.load(Ordering::Acquire)
    }

    /// O erro de execução, se houve.
    pub fn erro(&self) -> Option<String> {
        travar(&self.erro).clone()
    }
}

/// [`Dados`] como recurso, nos dois mundos.
#[derive(Resource, Clone, Debug, Deref)]
pub struct Comum(pub Arc<Dados>);

/// Leitura da entrada do quadro, levada ao mundo de render.
#[derive(Resource, Clone, Copy, Debug, Default, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Amostra {
    /// QPC da leitura da entrada.
    pub qpc: i64,
    /// O quadro entra no registro (só durante a medição).
    pub gravar: bool,
}

/// Lê a entrada do quadro depois que o Bevy processou as mensagens da janela,
/// como um jogo sem Reflex. Esc encerra (a sessão fica sem resumo).
pub fn ler_entrada(
    teclas: Option<Res<ButtonInput<KeyCode>>>,
    mut amostra: ResMut<Amostra>,
    mut saida: MessageWriter<AppExit>,
) {
    if teclas.is_some_and(|t| t.just_pressed(KeyCode::Escape)) {
        saida.write(AppExit::Success);
    }
    amostra.qpc = qpc();
}

/// Mundo de render, logo depois do `render_system` (que termina com o
/// present): o QPC aqui é o início do próximo quadro.
pub fn depois_do_present(
    amostra: Option<Res<Amostra>>,
    comum: Res<Comum>,
    mut anterior: Local<i64>,
) {
    let agora = qpc();
    comum.ultimo_present.store(agora, Ordering::Release);
    if let Some(a) = amostra
        && a.gravar
        && *anterior != 0
    {
        comum.gravar((*anterior, a.qpc));
    }
    *anterior = agora;
}

/// Erro de pipeline que não se resolve sozinho (o cache de pipelines tenta
/// de novo quando o shader ou um import ainda não carregou).
pub fn definitivo(e: &ShaderCacheError) -> bool {
    !matches!(
        e,
        ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable
    )
}

/// Mundo de render: pipelines esperando compilação, variantes de shader com
/// pipeline pronta (para o preparo), pipeline com erro definitivo (encerra a
/// execução: sem ela a cena sairia vazia) e o nome do adaptador. O cache só é
/// percorrido de novo quando muda.
pub fn observar_render(
    cache: Res<PipelineCache>,
    adaptador: Option<Res<RenderAdapterInfo>>,
    comum: Res<Comum>,
    mut visto: Local<Option<(usize, usize)>>,
    mut prontas: Local<Vec<bool>>,
    mut adaptador_lido: Local<bool>,
) {
    let pendentes = cache.waiting_pipelines().count();
    let total = cache.pipelines().count();
    if *visto != Some((pendentes, total)) {
        *visto = Some((pendentes, total));
        prontas.clear();
        let mut distintas = 0u32;
        for p in cache.pipelines() {
            match &p.state {
                CachedPipelineState::Err(e) if definitivo(e) => {
                    comum.falhar(format!("pipeline com erro: {e}"));
                }
                CachedPipelineState::Ok(_) => {
                    if let PipelineDescriptor::RenderPipelineDescriptor(d) = &p.descriptor
                        && let Some(f) = &d.fragment
                        && let Some(v) = variante_da_pipeline(&f.shader, &f.shader_defs)
                    {
                        let v = v as usize;
                        if prontas.len() <= v {
                            prontas.resize(v + 1, false);
                        }
                        if !prontas[v] {
                            prontas[v] = true;
                            distintas += 1;
                        }
                    }
                }
                _ => {}
            }
        }
        comum.variantes_prontas.store(distintas, Ordering::Release);
    }
    comum.pendentes.store(
        u32::try_from(pendentes).unwrap_or(u32::MAX),
        Ordering::Release,
    );
    comum
        .pipelines
        .store(u32::try_from(total).unwrap_or(u32::MAX), Ordering::Release);
    if !*adaptador_lido && let Some(info) = adaptador {
        travar(&comum.adaptador).clone_from(&info.name);
        *adaptador_lido = true;
    }
}

/// Sistemas do registro no mundo principal (sem GPU).
pub fn adicionar(app: &mut App, comum: &Comum) {
    app.insert_resource(comum.clone())
        .init_resource::<Amostra>()
        .add_systems(PreUpdate, ler_entrada.after(InputSystems));
}

/// Sistemas do registro no mundo de render.
pub fn adicionar_render(app: &mut App, comum: &Comum) {
    app.add_plugins(ExtractResourcePlugin::<Amostra>::default());
    let render = app.sub_app_mut(RenderApp);
    render.insert_resource(comum.clone()).add_systems(
        Render,
        (depois_do_present, observar_render)
            .chain()
            .after(render_system)
            .in_set(RenderSystems::Render),
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn filtra_a_janela() {
        // O primeiro quadro começa antes do t0 (o present anterior foi no
        // aquecimento): não entra; o que começa no qpc_fim também não.
        let quadros = [(90, 95), (100, 104), (110, 113), (150, 152), (200, 201)];
        assert_eq!(
            na_janela(&quadros, 100, 200),
            [(100, 104), (110, 113), (150, 152)]
        );
        assert!(na_janela(&quadros, 300, 400).is_empty());
    }

    #[test]
    fn registro_ignora_o_primeiro_present_e_o_que_nao_grava() {
        let mut mundo = World::new();
        let dados = Comum(Arc::new(Dados::novo(1)));
        mundo.insert_resource(dados.clone());
        mundo.insert_resource(Amostra {
            qpc: 7,
            gravar: true,
        });
        let mut sistema = IntoSystem::into_system(depois_do_present);
        sistema.initialize(&mut mundo);
        // Primeiro present: sem quadro anterior, nada a gravar.
        sistema.run((), &mut mundo).unwrap();
        assert!(dados.quadros().is_empty());
        let primeiro = dados.ultimo_present.load(Ordering::Acquire);
        assert!(primeiro > 0);
        sistema.run((), &mut mundo).unwrap();
        assert_eq!(dados.quadros(), [(primeiro, 7)]);
        mundo.resource_mut::<Amostra>().gravar = false;
        sistema.run((), &mut mundo).unwrap();
        assert_eq!(dados.quadros().len(), 1);
    }

    #[test]
    fn so_erro_definitivo_encerra() {
        assert!(!definitivo(&ShaderCacheError::ShaderNotLoaded(AssetId::<
            Shader,
        >::default(
        ))));
        assert!(!definitivo(&ShaderCacheError::ShaderImportNotYetAvailable));
        assert!(definitivo(&ShaderCacheError::ProcessShaderError(
            "x".into()
        )));
        assert!(definitivo(&ShaderCacheError::CreateShaderModule(
            "x".into()
        )));
    }

    #[test]
    fn capacidade_suficiente() {
        // 12 s a 600 FPS cabem com folga.
        assert!(capacidade(12) >= 12 * 600);
        let dados = Dados::novo(12);
        assert!(travar(&dados.quadros).capacity() >= capacidade(12));
        // Cheio: descarta em vez de realocar.
        let dados = Dados::novo(0);
        dados.gravar((1, 2));
        assert!(dados.quadros().is_empty());
    }

    #[test]
    fn qpc_avanca() {
        let a = qpc();
        let b = qpc();
        assert!(qpc_freq() > 0);
        assert!(b >= a && a > 0);
    }
}
