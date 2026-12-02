//! Testes do avaliador e da carga das regras reais de `regras/`.

use nv_tuner::nucleo::{
    Alvo, Api, Arquitetura, Capabilities, ConjuntoRegras, EstadoVrr, GameFacts, Origem, Plan,
    Preferences, Qualidade, Sincronismo, Status, Versao, avaliar,
};

fn regras() -> ConjuntoRegras {
    ConjuntoRegras::embutido().unwrap_or_else(|e| panic!("regras reais inválidas:\n{e}"))
}

fn jogo_dlss(id: &str) -> GameFacts {
    GameFacts {
        id: id.into(),
        api: Api::Dx12,
        dlss: Some(Versao::new(310, 6, 0, 0)),
        reflex: Some(true),
        anticheat_kernel: Some(true),
        ..GameFacts::default()
    }
}

fn jogo_sem_dlss(id: &str) -> GameFacts {
    GameFacts {
        id: id.into(),
        api: Api::Dx11,
        dlss: None,
        reflex: Some(false),
        anticheat_kernel: Some(true),
        ..GameFacts::default()
    }
}

fn gtx16() -> Capabilities {
    Capabilities {
        tem_tensor_cores: false,
        ..Capabilities::tipicas(Arquitetura::Turing)
    }
}

fn plano(caps: &Capabilities, jogos: &[GameFacts], prefs: &Preferences) -> Plan {
    avaliar(caps, jogos, prefs, &regras())
}

fn jogo(id: &str) -> Alvo {
    Alvo::Jogo(id.into())
}

fn valor(plan: &Plan, alvo: &Alvo, setting: &str) -> Option<u32> {
    plan.mudanca(alvo, setting).map(|m| m.valor)
}

fn tem_preset_e(plan: &Plan, id: &str) -> bool {
    let a = jogo(id);
    valor(plan, &a, "dlss_override") == Some(1)
        && valor(plan, &a, "dlss_perfil_preset") == Some(2)
        && valor(plan, &a, "dlss_preset") == Some(5)
}

fn tem_recomendado(plan: &Plan, id: &str) -> bool {
    let a = jogo(id);
    valor(plan, &a, "dlss_override") == Some(1)
        && valor(plan, &a, "dlss_perfil_preset") == Some(1)
        && valor(plan, &a, "dlss_preset") == Some(0x00FF_FFFF)
}

/// Jogo da base curada (spec competitivo F1-07): recebe a energia por jogo.
fn competitivo(id: &str) -> GameFacts {
    GameFacts {
        competitivo: true,
        limitador_nativo: Some(true),
        ..jogo_sem_dlss(id)
    }
}

#[test]
fn carrega_regras_reais() {
    let r = regras();
    // Só regras estáveis: o app não tem aceite de experimentais.
    assert_eq!(r.regras.len(), 10);
    assert!(r.regras.iter().all(|r| r.status == Status::Estavel));
    assert!(r.catalogo.len() >= 21);
    let ids = r.catalogo.ids_permitidos();
    for id in [0x10E41E01, 0x00634291, 0x10E41DF3, 0x00A879CF, 0x10835002] {
        assert!(ids.contains(&id), "ID 0x{id:08X} fora do catálogo");
    }
}

#[test]
fn gpu_sem_fp8_com_dlss_recebe_preset_e() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(&caps, &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(tem_preset_e(&plan, "jogo-a"));
    let m = plan.mudanca(&jogo("jogo-a"), "dlss_preset").unwrap();
    assert_eq!(m.id, 0x10E41DF3);
    assert_eq!(m.valor_nome.as_deref(), Some("e"));
    assert_eq!(
        m.origem,
        Origem::Regra {
            id: "dlss-cnn-sem-fp8".into()
        }
    );
    assert!(!m.explicacao.is_empty());
}

#[test]
fn ampere_sem_fp8_recebe_preset_e() {
    let caps = Capabilities::tipicas(Arquitetura::Ampere);
    let plan = plano(&caps, &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(tem_preset_e(&plan, "jogo-a"));
}

#[test]
fn gpu_com_fp8_recebe_preset_recomendado() {
    for arq in [Arquitetura::Ada, Arquitetura::Blackwell] {
        let caps = Capabilities::tipicas(arq);
        let plan = plano(&caps, &[jogo_dlss("jogo-a")], &Preferences::default());
        assert!(
            tem_recomendado(&plan, "jogo-a"),
            "{arq}: {:?}",
            plan.por_jogo
        );
        let m = plan.mudanca(&jogo("jogo-a"), "dlss_preset").unwrap();
        assert_eq!(
            m.origem,
            Origem::Regra {
                id: "dlss-recomendado-com-fp8".into()
            }
        );
        // F1-11: energia saiu do global; jogo não competitivo não a recebe.
        assert_eq!(valor(&plan, &Alvo::Global, "energia"), None);
    }
}

#[test]
fn gtx16_sem_tensor_cores_nao_recebe_override() {
    let plan = plano(&gtx16(), &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(plan.por_jogo.is_empty());
}

#[test]
fn arquitetura_desconhecida_decide_so_pelas_capacidades() {
    // O nome da arquitetura não entra nas regras: valem os fatos detectados.
    let sem_fp8 = Capabilities {
        tem_tensor_cores: true,
        ..Capabilities::tipicas(Arquitetura::Unknown(0x1C0))
    };
    let plan = plano(&sem_fp8, &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(tem_preset_e(&plan, "jogo-a"));

    let com_fp8 = Capabilities {
        tensor_fp8: true,
        ..sem_fp8
    };
    let plan = plano(&com_fp8, &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(tem_recomendado(&plan, "jogo-a"));

    let sem_tensor = Capabilities::tipicas(Arquitetura::Unknown(0x1C0));
    let plan = plano(&sem_tensor, &[jogo_dlss("jogo-a")], &Preferences::default());
    assert!(plan.por_jogo.is_empty());
}

#[test]
fn jogo_sem_dlss_nao_recebe_override() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(
        &caps,
        &[jogo_sem_dlss("jogo-b"), jogo_dlss("jogo-a")],
        &Preferences::default(),
    );
    assert!(!plan.por_jogo.contains_key("jogo-b"));
    assert!(tem_preset_e(&plan, "jogo-a"));
}

#[test]
fn dlss_desconhecido_conta_como_sem_dlss() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(&caps, &[GameFacts::new("jogo-c")], &Preferences::default());
    assert!(plan.por_jogo.is_empty());
}

#[test]
fn fidelidade_bloqueia_preset_e() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let prefs = Preferences {
        qualidade: Qualidade::Fidelidade,
        ..Preferences::default()
    };
    let plan = plano(&caps, &[jogo_dlss("jogo-a")], &prefs);
    assert!(plan.por_jogo.is_empty());
    assert!(plan.descartes.iter().any(|d| {
        d.regra.as_deref() == Some("dlss-cnn-sem-fp8")
            && d.alvo == jogo("jogo-a")
            && d.motivo.contains("teto")
    }));
    // Regras sem impacto visual continuam.
    assert_eq!(valor(&plan, &Alvo::Global, "low_latency_cpl"), Some(2));
}

#[test]
fn desempenho_permite_preset_e() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let prefs = Preferences {
        qualidade: Qualidade::Desempenho,
        ..Preferences::default()
    };
    let plan = plano(&caps, &[jogo_dlss("jogo-a")], &prefs);
    assert!(tem_preset_e(&plan, "jogo-a"));
}

#[test]
fn baseline_global_completo() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(&caps, &[], &Preferences::default());
    let g = Alvo::Global;
    assert_eq!(valor(&plan, &g, "low_latency_cpl"), Some(2));
    assert_eq!(valor(&plan, &g, "low_latency_enabled"), Some(1));
    // F1-11: energia não é mais global (regra por jogo).
    assert_eq!(valor(&plan, &g, "energia"), None);
    assert_eq!(valor(&plan, &g, "shader_cache"), Some(1));
    assert_eq!(valor(&plan, &g, "indicador_vrr"), Some(0));
    assert_eq!(valor(&plan, &g, "af_modo"), Some(0));
    assert_eq!(valor(&plan, &g, "af_otimizacao"), Some(0));
    assert_eq!(valor(&plan, &g, "af_otimizacao_amostras"), Some(0));
    assert_eq!(valor(&plan, &g, "aa_modo"), Some(0));
    // Ordenado por setting.
    let nomes: Vec<&str> = plan.global.iter().map(|m| m.setting.as_str()).collect();
    let mut ordenados = nomes.clone();
    ordenados.sort_unstable();
    assert_eq!(nomes, ordenados);
}

#[test]
fn sem_sync_desliga_vsync_e_gsync() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(&caps, &[], &Preferences::default());
    let g = Alvo::Global;
    assert_eq!(valor(&plan, &g, "vsync"), Some(0x08416747));
    assert_eq!(valor(&plan, &g, "gsync_global"), Some(0));
    assert_eq!(valor(&plan, &g, "gsync_app_state"), Some(1));
    assert_eq!(valor(&plan, &g, "limite_fps"), None);
    let m = plan.mudanca(&g, "vsync").unwrap();
    assert_eq!(
        m.origem,
        Origem::Preferencia {
            preferencia: "sincronismo".into(),
            regra: Some("sincronismo-sem-sync".into())
        }
    );
}

#[test]
fn gsync_com_refresh_conhecido_nao_grava_limite() {
    // Nenhuma regra estável grava limite com G-SYNC: o limite automático do
    // driver no modo G-SYNC já fica abaixo do refresh.
    let caps = Capabilities {
        refresh_mhz: Some(239_760),
        vrr: EstadoVrr {
            possivel: Some(true),
            ativo: Some(true),
        },
        ..Capabilities::tipicas(Arquitetura::Ada)
    };
    let prefs = Preferences {
        sincronismo: Sincronismo::GSync,
        ..Preferences::default()
    };
    let plan = plano(&caps, &[], &prefs);
    let g = Alvo::Global;
    assert_eq!(valor(&plan, &g, "gsync_global"), Some(1));
    assert_eq!(valor(&plan, &g, "gsync_app_mode"), Some(2));
    assert_eq!(valor(&plan, &g, "gsync_app_state"), Some(0));
    assert_eq!(valor(&plan, &g, "vsync"), Some(0x47814940));
    assert_eq!(valor(&plan, &g, "limite_fps"), None);
}

#[test]
fn gsync_sem_refresh_nao_grava_limite() {
    let caps = Capabilities::tipicas(Arquitetura::Ada);
    let prefs = Preferences {
        sincronismo: Sincronismo::GSync,
        ..Preferences::default()
    };
    let plan = plano(&caps, &[], &prefs);
    assert_eq!(valor(&plan, &Alvo::Global, "limite_fps"), None);
    assert_eq!(valor(&plan, &Alvo::Global, "gsync_global"), Some(1));
}

#[test]
fn vsync_liga_vsync_e_desliga_gsync() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let prefs = Preferences {
        sincronismo: Sincronismo::VSync,
        ..Preferences::default()
    };
    let plan = plano(&caps, &[], &prefs);
    assert_eq!(valor(&plan, &Alvo::Global, "vsync"), Some(0x47814940));
    // Escolher V-Sync depois de G-SYNC não pode deixar o VRR ligado.
    assert_eq!(valor(&plan, &Alvo::Global, "gsync_global"), Some(0));
    assert_eq!(valor(&plan, &Alvo::Global, "gsync_app_state"), Some(1));
    assert_eq!(valor(&plan, &Alvo::Global, "gsync_app_mode"), None);
}

#[test]
fn limite_do_usuario_vence_limite_da_regra() {
    let caps = Capabilities {
        refresh_mhz: Some(144_000),
        vrr: EstadoVrr {
            possivel: Some(true),
            ativo: Some(true),
        },
        ..Capabilities::tipicas(Arquitetura::Turing)
    };
    let prefs = Preferences {
        sincronismo: Sincronismo::GSync,
        limite_fps: Some(120),
        ..Preferences::default()
    };
    let plan = plano(&caps, &[], &prefs);
    let m = plan.mudanca(&Alvo::Global, "limite_fps").unwrap();
    assert_eq!(m.valor, 120);
    assert_eq!(
        m.origem,
        Origem::Preferencia {
            preferencia: "limite_fps".into(),
            regra: None
        }
    );
}

#[test]
fn limite_do_usuario_fora_da_faixa_e_descartado() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let prefs = Preferences {
        limite_fps: Some(5),
        ..Preferences::default()
    };
    let plan = plano(&caps, &[], &prefs);
    assert_eq!(valor(&plan, &Alvo::Global, "limite_fps"), None);
    assert!(
        plan.descartes
            .iter()
            .any(|d| d.setting.as_deref() == Some("limite_fps") && d.regra.is_none())
    );
}

#[test]
fn plano_e_deterministico() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let jogos = [jogo_dlss("z"), jogo_sem_dlss("m"), jogo_dlss("a")];
    let a = plano(&caps, &jogos, &Preferences::default());
    let mut invertidos = jogos.clone();
    invertidos.reverse();
    let b = plano(&caps, &invertidos, &Preferences::default());
    assert_eq!(a.global, b.global);
    assert_eq!(a.por_jogo, b.por_jogo);
    assert_eq!(a.por_jogo.keys().collect::<Vec<_>>(), ["a", "z"]);
}

#[test]
fn energia_por_jogo_so_em_jogo_competitivo() {
    // Spec competitivo F1-11 e §11 item 19: o competitivo recebe a energia no
    // próprio perfil; o não competitivo não recebe energia nem perfil.
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let plan = plano(
        &caps,
        &[competitivo("cs2"), jogo_sem_dlss("outro")],
        &Preferences::default(),
    );
    let cs2 = plan.mudancas(&jogo("cs2"));
    assert_eq!(cs2.len(), 1);
    assert_eq!(cs2[0].setting, "energia");
    assert_eq!(cs2[0].valor, 1);
    assert_eq!(
        cs2[0].origem,
        Origem::Regra {
            id: "energia-desempenho-maximo-por-jogo".into()
        }
    );
    assert!(!plan.por_jogo.contains_key("outro"));
    assert_eq!(valor(&plan, &Alvo::Global, "energia"), None);
}
