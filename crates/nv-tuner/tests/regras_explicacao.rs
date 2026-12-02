//! Explicação por jogo: regras aplicadas, não aplicadas com motivo
//! estruturado e herança do global, com as regras reais e sintéticas.

use nv_tuner::nucleo::{
    Api, Arquitetura, Capabilities, Catalogo, ConjuntoRegras, ErroRegra, GameFacts,
    MotivoNaoAplicada, Plan, Preferences, Qualidade, RegraAplicada, ResumoJogo, SETTINGS_TOML,
    Versao, avaliar,
};

// Regras de DLSS por capacidade: uma para GPU sem FP8 (CNN), outra com FP8
// (recomendado do driver). Em cada GPU RTX exatamente uma casa.
const CNN: &str = "dlss-cnn-sem-fp8";
const FP8: &str = "dlss-recomendado-com-fp8";
// Regra por jogo da fase competitiva: só vale para jogo competitivo, então
// aparece como não aplicada nos jogos fora da base; os testes de DLSS a
// descontam.
const ENERGIA: &str = "energia-desempenho-maximo-por-jogo";

fn regras() -> ConjuntoRegras {
    ConjuntoRegras::embutido().unwrap_or_else(|e| panic!("regras reais inválidas:\n{e}"))
}

fn com_dlss(id: &str) -> GameFacts {
    GameFacts {
        id: id.into(),
        api: Api::Dx12,
        dlss: Some(Versao::new(310, 6, 0, 0)),
        reflex: Some(true),
        anticheat_kernel: Some(true),
        ..GameFacts::default()
    }
}

fn sem_dlss(id: &str) -> GameFacts {
    GameFacts {
        id: id.into(),
        api: Api::Dx11,
        dlss: None,
        reflex: Some(false),
        anticheat_kernel: Some(true),
        ..GameFacts::default()
    }
}

fn plano(caps: &Capabilities, jogos: &[GameFacts], prefs: &Preferences) -> Plan {
    avaliar(caps, jogos, prefs, &regras())
}

fn resumo<'a>(p: &'a Plan, id: &str) -> &'a ResumoJogo {
    p.resumos
        .get(id)
        .unwrap_or_else(|| panic!("sem resumo para {id}: {:?}", p.resumos))
}

fn motivo<'a>(r: &'a ResumoJogo, regra: &str) -> &'a MotivoNaoAplicada {
    &r.nao_aplicadas
        .iter()
        .find(|n| n.regra == regra)
        .unwrap_or_else(|| panic!("{regra} não está em nao_aplicadas: {r:?}"))
        .motivo
}

fn dlss_settings() -> Vec<String> {
    ["dlss_override", "dlss_perfil_preset", "dlss_preset"]
        .map(String::from)
        .to_vec()
}

#[test]
fn gpu_sem_fp8_com_dlss_aplica_preset_e() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let p = plano(&caps, &[com_dlss("WARDOGS")], &Preferences::default());
    let r = resumo(&p, "WARDOGS");
    assert_eq!(
        r.aplicadas,
        vec![RegraAplicada {
            regra: CNN.into(),
            settings: dlss_settings(),
        }]
    );
    assert_eq!(
        r.nao_aplicadas
            .iter()
            .filter(|n| n.regra != ENERGIA && n.regra != FP8)
            .count(),
        0
    );
    assert!(matches!(
        motivo(r, FP8),
        MotivoNaoAplicada::CondicaoNaoAtendida { condicao, .. } if condicao == "tensor_fp8"
    ));
    // Herda todo o global (o jogo não sobrescreve nenhuma setting global).
    assert_eq!(r.herda_do_global.len(), p.global.len());
    // F1-11: energia saiu do global e só vale para jogo competitivo.
    assert!(!r.herda_do_global.contains(&"energia".to_string()));
    assert!(matches!(
        motivo(r, ENERGIA),
        MotivoNaoAplicada::CondicaoNaoAtendida { condicao, .. } if condicao == "jogo_competitivo"
    ));
}

#[test]
fn jogo_competitivo_recebe_energia_por_jogo() {
    // Spec competitivo F1-11 e §11 item 19.
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let cs2 = GameFacts {
        competitivo: true,
        ..sem_dlss("cs2")
    };
    let p = plano(&caps, &[cs2], &Preferences::default());
    let r = resumo(&p, "cs2");
    assert_eq!(
        r.aplicadas,
        vec![RegraAplicada {
            regra: ENERGIA.into(),
            settings: vec!["energia".into()],
        }]
    );
    assert!(r.nao_aplicadas.iter().all(|n| n.regra != ENERGIA));
}

#[test]
fn ampere_sem_fp8_recebe_a_mesma_regra_que_turing() {
    let caps = Capabilities::tipicas(Arquitetura::Ampere);
    let p = plano(&caps, &[com_dlss("j")], &Preferences::default());
    let r = resumo(&p, "j");
    assert_eq!(
        r.aplicadas,
        vec![RegraAplicada {
            regra: CNN.into(),
            settings: dlss_settings(),
        }]
    );
}

#[test]
fn gpu_com_fp8_aplica_recomendado_e_dispensa_cnn() {
    for arq in [Arquitetura::Ada, Arquitetura::Blackwell] {
        let caps = Capabilities::tipicas(arq);
        let p = plano(&caps, &[com_dlss("j")], &Preferences::default());
        let r = resumo(&p, "j");
        assert_eq!(
            r.aplicadas,
            vec![RegraAplicada {
                regra: FP8.into(),
                settings: dlss_settings(),
            }],
            "{arq}"
        );
        assert_eq!(motivo(r, CNN), &MotivoNaoAplicada::GpuNaoPrecisa, "{arq}");
        assert!(!r.herda_do_global.is_empty());
    }
}

#[test]
fn gtx16_sem_tensor_cores() {
    let caps = Capabilities {
        tem_tensor_cores: false,
        ..Capabilities::tipicas(Arquitetura::Turing)
    };
    let p = plano(&caps, &[com_dlss("j")], &Preferences::default());
    let r = resumo(&p, "j");
    // Tensor Cores vêm antes do FP8: nenhuma regra de DLSS se aplica.
    assert!(r.aplicadas.is_empty());
    assert_eq!(motivo(r, CNN), &MotivoNaoAplicada::SemTensorCores);
    assert_eq!(motivo(r, FP8), &MotivoNaoAplicada::SemTensorCores);
}

#[test]
fn jogo_sem_dlss_em_qualquer_gpu() {
    for arq in [
        Arquitetura::Turing,
        Arquitetura::Ampere,
        Arquitetura::Ada,
        Arquitetura::Blackwell,
    ] {
        let caps = Capabilities::tipicas(arq);
        let p = plano(&caps, &[sem_dlss("LoL")], &Preferences::default());
        let r = resumo(&p, "LoL");
        assert!(r.aplicadas.is_empty());
        // Fatos do jogo vêm antes das capacidades.
        assert_eq!(motivo(r, CNN), &MotivoNaoAplicada::JogoSemDlss, "{arq}");
        assert_eq!(motivo(r, FP8), &MotivoNaoAplicada::JogoSemDlss, "{arq}");
    }
}

#[test]
fn fidelidade_bloqueia_pelo_teto() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let prefs = Preferences {
        qualidade: Qualidade::Fidelidade,
        ..Default::default()
    };
    let p = plano(&caps, &[com_dlss("j")], &prefs);
    let r = resumo(&p, "j");
    assert!(r.aplicadas.is_empty());
    assert_eq!(
        motivo(r, CNN),
        &MotivoNaoAplicada::BloqueadaPeloTetoDeQualidade {
            teto: Qualidade::Fidelidade,
            impacto: nv_tuner::nucleo::ImpactoVisual::Leve,
        }
    );
}

#[test]
fn todo_jogo_tem_resumo_e_heranca_desconta_o_que_o_jogo_sobrescreve() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let p = plano(
        &caps,
        &[com_dlss("a"), sem_dlss("b")],
        &Preferences::default(),
    );
    assert_eq!(p.resumos.len(), 2);
    assert_eq!(
        resumo(&p, "b").herda_do_global.len(),
        p.global.len(),
        "o jogo sem regras herda tudo"
    );
}

// ── Regras sintéticas ───────────────────────────────────────────────────────

fn catalogo() -> Catalogo {
    Catalogo::from_toml("settings.toml", SETTINGS_TOML).unwrap()
}

fn carregar(regras: &str) -> Result<ConjuntoRegras, Vec<ErroRegra>> {
    ConjuntoRegras::carregar(catalogo(), &[("teste.toml", regras)]).map_err(|e| e.0)
}

fn regra(id: &str, extra: &str) -> String {
    format!(
        r#"
[[regra]]
id = "{id}"
descricao = "teste"
status = "estavel"
escopo = "por_jogo"
impacto_visual = "nenhum"
motivo = "m"
evidencia = "e"
{extra}
"#
    )
}

fn arquivo(regras: &[String]) -> String {
    format!("versao_schema = 1\n{}", regras.concat())
}

#[test]
fn fato_desconhecido_e_conflito() {
    let r = carregar(&arquivo(&[
        regra(
            "reflex",
            "[regra.quando]\njogo_reflex = true\n[regra.aplicar]\nshader_cache = \"on\"\n",
        ),
        regra("geral", "[regra.aplicar]\nshader_cache = \"off\"\n"),
        regra(
            "especifica",
            "[regra.quando]\njogo_api = [\"dx12\"]\n[regra.aplicar]\nshader_cache = \"on\"\n",
        ),
    ]))
    .unwrap();
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let jogo = GameFacts {
        api: Api::Dx12,
        ..GameFacts::new("j")
    };
    let p = avaliar(&caps, &[jogo], &Preferences::default(), &r);
    let res = &p.resumos["j"];
    assert_eq!(
        motivo(res, "reflex"),
        &MotivoNaoAplicada::FatoDesconhecido {
            fato: "jogo_reflex".into()
        }
    );
    assert_eq!(
        motivo(res, "geral"),
        &MotivoNaoAplicada::ConflitoComRegraMaisEspecifica {
            regra: "especifica".into()
        }
    );
    assert_eq!(res.aplicadas[0].regra, "especifica");
}

#[test]
fn motivo_declarado_sempre_substitui_o_padrao() {
    let r = carregar(&arquivo(&[regra(
        "x",
        "[regra.quando]\njogo_dlss = true\n\
         [regra.motivo_quando_nao_aplica]\njogo_dlss = \"gpu_nao_precisa\"\n\
         [regra.aplicar]\nshader_cache = \"on\"\n",
    )]))
    .unwrap();
    let caps = Capabilities::tipicas(Arquitetura::Ada);
    let p = avaliar(&caps, &[GameFacts::new("j")], &Preferences::default(), &r);
    assert_eq!(
        motivo(&p.resumos["j"], "x"),
        &MotivoNaoAplicada::GpuNaoPrecisa
    );
}

#[test]
fn motivo_quando_nao_aplica_invalido() {
    let casos = [
        // Condição ausente em `quando`.
        "[regra.motivo_quando_nao_aplica]\ntensor_fp8 = \"sem_tensor_cores\"\n",
        // Motivo desconhecido.
        "[regra.quando]\njogo_dlss = true\n[regra.motivo_quando_nao_aplica]\njogo_dlss = \"qualquer\"\n",
        // Tabela em condição que não é lista.
        "[regra.quando]\njogo_dlss = true\n[regra.motivo_quando_nao_aplica]\njogo_dlss = { ada = \"jogo_sem_dlss\" }\n",
        // Valor que está na lista (nunca falharia).
        "[regra.quando]\nqualidade = [\"desempenho\"]\n[regra.motivo_quando_nao_aplica]\nqualidade = { desempenho = \"gpu_nao_precisa\" }\n",
        // Valor desconhecido.
        "[regra.quando]\nqualidade = [\"desempenho\"]\n[regra.motivo_quando_nao_aplica]\nqualidade = { rtx = \"gpu_nao_precisa\" }\n",
    ];
    for extra in casos {
        let e = carregar(&arquivo(&[regra(
            "x",
            &format!("{extra}[regra.aplicar]\nshader_cache = \"on\"\n"),
        )]))
        .expect_err(extra);
        assert!(
            e.iter()
                .any(|e| matches!(e, ErroRegra::MotivoInvalido { regra, .. } if regra == "x")),
            "{extra}: {e:?}"
        );
        assert!(e[0].to_string().contains("motivo_quando_nao_aplica"));
    }
}

#[test]
fn falhas_e_casa_concordam() {
    // `casa` é `falhas().is_empty()` para regras por jogo.
    let r = regras();
    for arq in [
        Arquitetura::Turing,
        Arquitetura::Ampere,
        Arquitetura::Ada,
        Arquitetura::Unknown(0x140),
    ] {
        let caps = Capabilities::tipicas(arq);
        for j in [com_dlss("a"), sem_dlss("b"), GameFacts::new("c")] {
            for regra in &r.regras {
                let prefs = Preferences::default();
                let casa = regra.quando.casa(&caps, Some(&j), &prefs);
                let falhas = regra.quando.falhas(&caps, Some(&j), &prefs);
                assert_eq!(casa, falhas.is_empty(), "{} {arq} {}", regra.id, j.id);
            }
        }
    }
}
