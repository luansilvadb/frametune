//! Montagem do `App`: plugins do Bevy (backend pela API, pipelined
//! rendering só com `--pipeline`, compilação de pipelines em paralelo no
//! preparo), materiais, cena e os sistemas do simulador.

use bevy::app::{TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::tasks::available_parallelism;
use bevy::winit::WinitSettings;
use nvt_cena::Opcoes;

use crate::registro::{self, Comum};
use crate::{cena, fases, janela, material};

/// Política de pool com exatamente `n` threads.
fn exatas(n: usize) -> TaskPoolThreadAssignmentPolicy {
    TaskPoolThreadAssignmentPolicy {
        min_threads: n,
        max_threads: n,
        percent: 0.0,
        on_thread_spawn: None,
        on_thread_destroy: None,
    }
}

/// Pools de tarefas para `nucleos` threads lógicas: IO e compute (o que roda
/// durante a medição) com os tamanhos padrão do Bevy; o pool de computação
/// assíncrona, onde as pipelines compilam, com uma thread por núcleo (só
/// trabalha no preparo; no DX12 o FXC leva segundos por shader PBR).
pub fn pools(nucleos: usize) -> TaskPoolOptions {
    let nucleos = nucleos.max(1);
    // A conta do Bevy: 25 % dos núcleos, de 1 a 4, para IO e para async.
    let quarto = |restantes: usize| {
        ((nucleos as f32 * 0.25).round() as usize)
            .min(restantes)
            .clamp(1, 4)
    };
    let io = quarto(nucleos);
    let assincrono_padrao = quarto(nucleos.saturating_sub(io));
    let compute = nucleos.saturating_sub(io + assincrono_padrao).max(1);
    let assincrono = nucleos.max(assincrono_padrao);
    let total = io + assincrono + compute;
    TaskPoolOptions {
        min_total_threads: total,
        max_total_threads: total,
        io: exatas(io),
        async_compute: exatas(assincrono),
        compute: exatas(compute),
    }
}

/// O `App` do simulador.
pub fn montar(o: &Opcoes, comum: &Comum) -> App {
    let plugins = DefaultPlugins
        .set(TaskPoolPlugin {
            task_pool_options: pools(available_parallelism()),
        })
        .set(WindowPlugin {
            primary_window: Some(janela::janela(o)),
            ..default()
        })
        .set(RenderPlugin {
            render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                backends: Some(janela::backends(o.api)),
                ..default()
            })),
            // Em paralelo: o preparo espera toda variante ficar pronta e nada
            // compila durante a medição (veja `fases`).
            synchronous_pipeline_compilation: false,
            ..default()
        });
    let mut app = App::new();
    if o.pipeline {
        app.add_plugins(plugins);
    } else {
        app.add_plugins(plugins.build().disable::<PipelinedRenderingPlugin>());
    }
    material::registrar(&mut app);
    app.insert_resource(WinitSettings::continuous())
        .insert_resource(ClearColor(cena::CEU))
        .add_systems(Startup, cena::montar);
    fases::adicionar(&mut app, o, comum);
    registro::adicionar_render(&mut app, comum);
    app
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use bevy::app::AppExit;
    use nvt_cena::carga::{AQUECIMENTO, LEVE, LUZES_MAX};

    use super::*;
    use crate::cena::{CameraCena, LuzCena, transform_da_camera};
    use crate::cpu::LoteCpu;
    use crate::fases::{Etapa, Sessao};
    use crate::registro::{Amostra, Dados};

    fn sem_gpu(args: &[&str]) -> (App, Comum) {
        let o = nvt_cena::opcoes(args.iter().copied()).unwrap();
        let comum = Comum(Arc::new(Dados::novo(o.segundos)));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        fases::adicionar(&mut app, &o, &comum);
        let mundo = app.world_mut();
        mundo.spawn((CameraCena, Transform::default()));
        for i in [0, LEVE.luzes, LUZES_MAX - 1] {
            mundo.spawn((LuzCena(i), Transform::default(), Visibility::Hidden));
        }
        mundo.spawn((LoteCpu, Visibility::Visible));
        (app, comum)
    }

    fn sessao(app: &App) -> &Sessao {
        app.world().resource::<Sessao>()
    }

    #[test]
    fn pools_so_aumentam_a_compilacao() {
        // Tamanhos padrão do Bevy para IO e compute; async com um por núcleo.
        for (nucleos, io, compute) in [(24, 4, 16), (8, 2, 4), (4, 1, 2), (2, 1, 1), (1, 1, 1)] {
            let p = pools(nucleos);
            assert_eq!(p.io.min_threads, io, "{nucleos}");
            assert_eq!(p.compute.min_threads, compute, "{nucleos}");
            assert!(p.async_compute.min_threads >= nucleos);
            assert_eq!(
                p.min_total_threads,
                io + compute + p.async_compute.min_threads
            );
            assert_eq!(p.min_total_threads, p.max_total_threads);
        }
    }

    #[test]
    fn monta_sem_gpu() {
        let (mut app, _) = sem_gpu(&[]);
        for _ in 0..3 {
            app.update();
        }
        // Sem mundo de render as pipelines nunca ficam prontas: segue no
        // preparo, na fase pesada (primeira do rodízio).
        assert_eq!(sessao(&app).etapa, Etapa::Preparando);
        assert_eq!(sessao(&app).carga, AQUECIMENTO);
        let mundo = app.world_mut();
        let camera = *mundo
            .query_filtered::<&Transform, With<CameraCena>>()
            .single(mundo)
            .unwrap();
        assert_eq!(camera, transform_da_camera(0.0));
        let mut luzes = mundo.query::<(&LuzCena, &Visibility)>();
        assert!(luzes.iter(mundo).all(|(_, v)| *v == Visibility::Visible));
        let mut lotes = mundo.query_filtered::<&Visibility, With<LoteCpu>>();
        assert!(lotes.iter(mundo).all(|v| *v == Visibility::Hidden));
        assert!(!mundo.resource::<Amostra>().gravar);
        assert!(app.should_exit().is_none());
    }

    #[test]
    fn erro_no_render_encerra_sem_medir() {
        let (mut app, comum) = sem_gpu(&[]);
        app.update();
        comum.falhar("pipeline com erro: teste".into());
        app.update();
        assert_eq!(sessao(&app).etapa, Etapa::Fim);
        assert!(app.should_exit().is_some_and(|e| e.is_error()));
        assert!(comum.fim().is_none());
        assert_eq!(comum.erro().as_deref(), Some("pipeline com erro: teste"));
    }

    #[test]
    fn etapas_ate_o_fim() {
        let (mut app, comum) = sem_gpu(&["--segundos", "1", "--aquecer", "0"]);
        // Render simulado: cache de pipelines estável, sem pendências.
        comum.pipelines.store(10, Ordering::Release);
        comum.variantes_prontas.store(64, Ordering::Release);
        comum
            .ultimo_present
            .store(registro::qpc(), Ordering::Release);
        for _ in 0..30 {
            app.update();
            if sessao(&app).etapa == Etapa::Medindo {
                break;
            }
        }
        assert_eq!(sessao(&app).etapa, Etapa::Medindo);
        assert!(sessao(&app).inicio_ms > 0.0);
        assert!(app.world().resource::<Amostra>().gravar);
        let t0 = sessao(&app).qpc_t0;
        assert_eq!(t0, comum.ultimo_present.load(Ordering::Acquire));
        // Fase leve: luzes da fase leve acesas, as outras apagadas.
        let freq = sessao(&app).freq;
        let leve = |app: &mut App| {
            let s = &mut *app.world_mut().resource_mut::<Sessao>();
            s.qpc_t0 = registro::qpc() - freq * 3 / 8;
        };
        leve(&mut app);
        app.update();
        assert_eq!(sessao(&app).carga, LEVE);
        let mundo = app.world_mut();
        let mut luzes = mundo.query::<(&LuzCena, &Visibility)>();
        for (l, v) in luzes.iter(mundo) {
            let acesa = l.0 < LEVE.luzes;
            assert_eq!(*v == Visibility::Visible, acesa, "luz {}", l.0);
        }
        // Passa do fim: guarda o resultado e pede para sair.
        app.world_mut().resource_mut::<Sessao>().qpc_t0 = registro::qpc() - 2 * freq;
        app.update();
        assert_eq!(sessao(&app).etapa, Etapa::Fim);
        assert!(!app.world().resource::<Amostra>().gravar);
        let fim = comum.fim().expect("resultado guardado");
        assert!(fim.qpc_fim > 0 && fim.primeiro_plano == 0.0);
        assert!(app.should_exit().is_some_and(|e| e == AppExit::Success));
    }
}
