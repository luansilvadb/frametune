//! Testes da tela Início.

use super::*;
use crate::modelo::painel::DesfazerPendente;
use crate::modelo::{Saude, TipoSinal, veredito};
use core::prelude::v1::test;

fn pronto() -> Fatos {
    Fatos {
        placa_nvidia: Some(true),
        plano_com_mudancas: true,
        ..Default::default()
    }
}

/// (caso, fatos, saúde, título esperado, aplicar, desfazer, voltar)
type Caso<'a> = (
    &'a str,
    Fatos,
    Option<&'a Saude>,
    String,
    Option<BotaoAplicar>,
    bool,
    bool,
);

fn feito(aceitas: usize, adiada: bool) -> Result<RespostaInicio, FalhaInicio> {
    Ok(RespostaInicio::Feito { aceitas, adiada })
}

#[test]
fn variacoes_do_veredito_e_botoes() {
    let s = Saude {
        em_atencao: vec![TipoSinal::EspacoLivre],
    };
    let hab = Some(BotaoAplicar::Habilitado);
    let des = Some(BotaoAplicar::Desabilitado(t::APLICAR_INDISPONIVEL));
    // (caso, fatos, saúde, título esperado, aplicar, desfazer, voltar)
    let casos: Vec<Caso> = Vec::from([
        (
            "otimizado",
            pronto(),
            None,
            t::OTIMIZADO_TITULO.into(),
            None,
            true,
            false,
        ),
        (
            "nada a fazer",
            Fatos {
                plano_com_mudancas: false,
                ..pronto()
            },
            None,
            t::NADA_A_FAZER_TITULO.into(),
            None,
            false,
            false,
        ),
        (
            "melhorias",
            Fatos {
                melhorias: 3,
                ..pronto()
            },
            None,
            t::MELHORIAS_TITULO.into(),
            hab,
            true,
            false,
        ),
        (
            "piorou",
            Fatos {
                melhorias: 3,
                ..pronto()
            },
            Some(&s),
            "Algo piorou: pouco espaço livre".into(),
            hab,
            true,
            false,
        ),
        (
            "esperando o jogo: aplicar continua habilitado",
            Fatos {
                melhorias: 2,
                esperando_jogo: true,
                ..pronto()
            },
            None,
            t::ESPERANDO_TITULO.into(),
            hab,
            true,
            false,
        ),
        (
            "desligado: só voltar a ajustar",
            Fatos {
                melhorias: 2,
                ajustes_desligados: true,
                ..pronto()
            },
            None,
            t::PAUSADO_TITULO.into(),
            None,
            false,
            true,
        ),
        (
            "sem placa",
            Fatos {
                placa_nvidia: Some(false),
                ..pronto()
            },
            None,
            t::SEM_PLACA_TITULO.into(),
            None,
            false,
            false,
        ),
        (
            "serviço ausente: aplicar desabilitado com motivo",
            Fatos {
                servico_ausente: true,
                melhorias: 2,
                ..pronto()
            },
            None,
            t::INDISPONIVEL_TITULO.into(),
            des,
            false,
            false,
        ),
        (
            "serviço ausente sem melhorias",
            Fatos {
                servico_ausente: true,
                ..pronto()
            },
            None,
            t::INDISPONIVEL_TITULO.into(),
            None,
            false,
            false,
        ),
        (
            "protocolo incompatível",
            Fatos {
                protocolo_incompativel: true,
                melhorias: 2,
                ..pronto()
            },
            None,
            t::INDISPONIVEL_TITULO.into(),
            None,
            false,
            false,
        ),
        (
            "verificando",
            Fatos {
                conectando: true,
                ..Default::default()
            },
            None,
            t::VERIFICANDO_TITULO.into(),
            None,
            false,
            false,
        ),
    ]);
    for (nome, f, saude, titulo, aplicar, desfazer, voltar) in casos {
        let v = veredito(&f, saude);
        assert_eq!(t::veredito(&v).titulo, titulo, "{nome}");
        let b = botoes(&v, &f);
        assert_eq!(b.aplicar, aplicar, "{nome}: aplicar");
        assert_eq!(b.desfazer, desfazer, "{nome}: desfazer");
        assert_eq!(b.voltar, voltar, "{nome}: voltar");
    }
}

#[test]
fn modo_visualizacao_diz_que_nao_esta_ativo() {
    // R-UI-14: somente leitura e frase de reinstalação, sem services.msc.
    let f = Fatos {
        servico_ausente: true,
        ..pronto()
    };
    let texto = t::veredito(&veredito(&f, None));
    assert_eq!(texto.titulo, "O nv-tuner não está ativo neste PC");
    assert_eq!(
        texto.frase,
        "Reinstale o nv-tuner para que ele volte a cuidar do PC."
    );
    assert!(!texto.frase.contains("services.msc"));
    let b = botoes(&veredito(&f, None), &f);
    assert!(!b.desfazer && !b.voltar);
}

#[test]
fn servico_iniciando_ou_sem_resposta_mostra_diagnostico_sem_acoes() {
    for (f, titulo) in [
        (
            Fatos {
                servico_iniciando: true,
                ..pronto()
            },
            "Iniciando o nv-tuner…",
        ),
        (
            Fatos {
                servico_sem_resposta: true,
                ..pronto()
            },
            "O nv-tuner não está respondendo",
        ),
    ] {
        let v = veredito(&f, None);
        assert_eq!(t::veredito(&v).titulo, titulo);
        assert_eq!(
            botoes(&v, &f),
            Botoes {
                aplicar: None,
                desfazer: false,
                desfazer_pausado: false,
                voltar: false
            }
        );
    }
}

#[test]
fn desfazer_so_aparece_com_algo_a_desfazer() {
    let com = pronto();
    assert!(botoes(&veredito(&com, None), &com).desfazer);
    let sem = Fatos {
        plano_com_mudancas: false,
        ..pronto()
    };
    assert!(!botoes(&veredito(&sem, None), &sem).desfazer);
    let desligado = Fatos {
        ajustes_desligados: true,
        ..pronto()
    };
    let b = botoes(&veredito(&desligado, None), &desligado);
    assert!(!b.desfazer && b.voltar);
}

#[test]
fn resultado_de_aplicar_recomendadas() {
    let a = AcaoInicio::AplicarRecomendadas;
    assert_eq!(
        texto_resultado(a, &feito(3, false)),
        (
            Tom::Sucesso,
            "Aplicamos 3 melhorias. Para voltar atrás, use Desfazer tudo.".into()
        )
    );
    let (tom, adiada) = texto_resultado(a, &feito(3, true));
    assert_eq!(tom, Tom::Informacao);
    assert!(adiada.starts_with("As melhorias serão aplicadas quando o jogo fechar."));
    assert!(adiada.contains("Desfazer tudo"));
    assert_eq!(texto_resultado(a, &feito(0, false)).1, t::NENHUMA_APLICADA);
    assert_eq!(
        texto_resultado(a, &Err(FalhaInicio::RecursoAusente)),
        (Tom::Informacao, t::RECOMENDADAS_AUSENTE.into())
    );
    assert_eq!(
        texto_resultado(a, &Err(FalhaInicio::SemServico)).0,
        Tom::Informacao
    );
    assert_eq!(
        texto_resultado(a, &Err(FalhaInicio::Outra("x".into()))),
        (Tom::Erro, "x".into())
    );
}

#[test]
fn desfazer_e_voltar_mudam_a_pausa() {
    let mut e = EstadoInicio::default();
    assert_eq!(
        e.concluir(AcaoInicio::DesfazerTudo, &feito(0, false)),
        Some(true)
    );
    assert_eq!(e.resultado, Some((Tom::Sucesso, t::DESFEITO_OK.into())));
    assert_eq!(
        e.concluir(AcaoInicio::VoltarAAjustar, &Err(FalhaInicio::SemServico)),
        None,
        "falha não religa"
    );
    assert_eq!(
        e.concluir(AcaoInicio::VoltarAAjustar, &feito(0, true)),
        Some(false)
    );
    assert_eq!(
        e.resultado,
        Some((Tom::Informacao, t::VOLTAR_ADIADO.into()))
    );
    e.concluir(AcaoInicio::DesfazerTudo, &feito(0, true));
    assert_eq!(
        e.resultado,
        Some((Tom::Informacao, t::DESFAZER_ADIADO.into()))
    );
    assert_eq!(e.ocupado, None);
}

#[test]
fn confirmacao_de_desfazer_tudo() {
    let c = CONFIRMAR_DESFAZER;
    assert_eq!(c.titulo, "Desfazer tudo?");
    assert_eq!(
        c.linhas,
        [
            "Todos os ajustes que o nv-tuner fez voltam a ser como eram antes.",
            "Se um jogo estiver aberto, isso acontece quando ele fechar.",
            "O nv-tuner para de ajustar até você pedir de novo.",
        ]
    );
    assert_eq!((c.cancelar, c.confirmar), ("Cancelar", "Desfazer tudo"));
    assert_eq!(c.acao, AcaoInicio::DesfazerTudo);
    assert_eq!(c.acao.requisicao(), nvt_ipc::Requisicao::RestaurarOriginal);
}

#[test]
fn saude_so_com_dados() {
    assert!(!mostra_saude(None));
    let s = crate::demonstracao::Cenario::Piorou.saude().unwrap();
    assert!(mostra_saude(Some(&s)));
    // "Algo piorou" vem dos sinais em atenção da resposta (R-S-06).
    let resumo = Saude::de_ipc(&s);
    assert_eq!(
        resumo.em_atencao,
        vec![TipoSinal::EspacoLivre, TipoSinal::PlanoEnergia]
    );
    let f = pronto();
    assert_eq!(
        t::veredito(&veredito(&f, Some(&resumo))).titulo,
        "Algo piorou: pouco espaço livre"
    );
    // Programas novos não pioram o veredito; só sinais em `Atencao`.
    let novos = crate::demonstracao::Cenario::Saude.saude().unwrap();
    assert!(Saude::de_ipc(&novos).em_atencao.is_empty());
}

#[test]
fn textos_novos_sem_sigla_e_curtos() {
    const SIGLAS: &[&str] = &[
        "GPU", "VRAM", "DLSS", "VRR", "G-SYNC", "FPS", "BAR", "DRS", "HAGS", "MPO", "SID", "IPC",
        "ETW", "MSI", "CPU", "RAM", "SSD", "API",
    ];
    let mut todos: Vec<String> = t::TODOS_L2.iter().map(|s| (*s).to_owned()).collect();

    todos.push(format!("{} {}", t::APLICAR_ADIADO, t::PARA_VOLTAR_ATRAS));
    for s in &todos {
        for sigla in SIGLAS {
            assert!(
                !s.split(|c: char| !c.is_alphanumeric() && c != '-')
                    .any(|p| p == *sigla),
                "{s:?} tem {sigla}"
            );
        }
        assert!(s.chars().all(|c| (c as u32) < 0x2600), "{s:?}");
        assert!(!s.contains("serviço"), "{s:?}");
    }
}

fn incompleto(falhas: u32) -> RespostaInicio {
    RespostaInicio::DesfazerIncompleto(nvt_ipc::FalhaRestauracao {
        desfeitos: 1,
        falhas,
        motivo: "NvAPI_DRS_SaveSettings".into(),
        tentativas: 1,
        esgotada: false,
        quando_unix: 1,
    })
}

#[test]
fn reset_externo_diz_o_que_houve() {
    let texto = t::veredito(&Veredito::AjustesDesligados(Desligado::ResetExterno));
    assert_eq!(texto.titulo, "Os ajustes estão desligados");
    assert_eq!(
        texto.frase,
        "As configurações da NVIDIA foram restauradas fora do nv-tuner. \
         Ligue a otimização para ajustar de novo."
    );
    assert!(!texto.frase.contains("Você pediu"));
}

#[test]
fn desfazer_com_falha_diz_quantos_e_que_continua() {
    for (n, frase) in [
        (
            0,
            "Ainda não conseguimos desfazer os ajustes. O nv-tuner continua tentando.",
        ),
        (
            1,
            "1 ajuste ainda não voltou. O nv-tuner continua tentando.",
        ),
        (
            3,
            "3 ajustes ainda não voltaram. O nv-tuner continua tentando.",
        ),
    ] {
        let texto = t::veredito(&Veredito::DesfazerIncompleto { falhas: n });
        assert_eq!(texto.titulo, "Nem tudo foi desfeito");
        assert_eq!(texto.frase, frase);
        assert_eq!(
            texto_resultado(AcaoInicio::DesfazerTudo, &Ok(incompleto(n))),
            (Tom::Erro, format!("Nem tudo foi desfeito. {frase}")),
            "a resposta imediata diz o mesmo, sem o motivo técnico"
        );
    }
}

#[test]
fn desfazer_com_agente_pendente_nao_diz_que_tudo_voltou() {
    let (tom, texto) = texto_resultado(
        AcaoInicio::DesfazerTudo,
        &Ok(RespostaInicio::DesfeitoNoDriver),
    );
    assert_eq!(tom, Tom::Sucesso);
    assert_eq!(
        texto,
        "Os ajustes da placa de vídeo já voltaram. O restante termina sozinho."
    );
    assert_eq!(
        t::veredito(&Veredito::AjustesDesligados(Desligado::Desfazendo)).frase,
        "Você pediu para desfazer tudo. O restante termina sozinho."
    );
}

#[test]
fn desfazer_adiado_mostra_a_espera() {
    let texto = t::veredito(&Veredito::DesfazerEsperandoJogo);
    assert_eq!(texto.titulo, "Há mudanças esperando o jogo fechar");
    assert_eq!(
        texto.frase,
        "Tudo volta a ser como era quando o jogo fechar."
    );
}

#[test]
fn religar_com_desfazer_pendente_nao_liga_por_otimismo() {
    let mut e = EstadoInicio::default();
    let a = AcaoInicio::VoltarAAjustar;
    assert_eq!(e.concluir(a, &Ok(RespostaInicio::DesfazerAntes)), None);
    assert_eq!(
        e.resultado,
        Some((
            Tom::Informacao,
            "Primeiro, os ajustes serão desfeitos quando o jogo fechar. Depois, ligue de novo."
                .into()
        ))
    );
    assert_eq!(e.concluir(a, &Err(FalhaInicio::Outra("erro".into()))), None);
    assert_eq!(e.resultado, Some((Tom::Erro, "erro".into())));
}

#[test]
fn interruptor_acessivel_mesmo_com_plano_vazio() {
    let vazio = Fatos {
        plano_com_mudancas: false,
        ajustes_desligados: true,
        ..pronto()
    };
    for f in [
        Fatos {
            reset_externo: true,
            ..vazio.clone()
        },
        Fatos {
            reset_externo: true,
            placa_nvidia: Some(false),
            ..vazio.clone()
        },
        Fatos {
            desfazer: Some(DesfazerPendente::Incompleto { falhas: 0 }),
            ..vazio.clone()
        },
        Fatos {
            desfazer: Some(DesfazerPendente::Incompleto { falhas: 2 }),
            placa_nvidia: Some(false),
            ..vazio.clone()
        },
        Fatos {
            desfazer: Some(DesfazerPendente::EsperandoJogo),
            esperando_jogo: true,
            ..vazio.clone()
        },
    ] {
        let b = botoes(&veredito(&f, None), &f);
        assert!(b.voltar && !b.desfazer && b.aplicar.is_none(), "{f:?}");
    }
}

/// Pausado por reset externo ou estado perdido, e só nesses: dá para desfazer
/// sem religar (e regravar) antes.
#[test]
fn desfazer_ao_lado_do_interruptor_so_pausado_sem_desfazer() {
    use nvt_ipc::MotivoPausa;
    let botoes_com = |mudar: &dyn Fn(&mut nvt_ipc::Estado)| {
        let mut ui = crate::modelo::EstadoUi::new();
        ui.aplicar(crate::modelo::Evento::Servico(crate::demonstracao::dados(
            crate::demonstracao::Cenario::Desligado,
        )));
        mudar(ui.dados.estado.as_mut().unwrap());
        let f = Fatos::de_ui(&ui, false);
        botoes(&veredito(&f, None), &f)
    };
    for motivo in [MotivoPausa::ResetExterno, MotivoPausa::EstadoPerdido] {
        for gpu_legivel in [true, false] {
            let b = botoes_com(&|e| {
                e.motivo_pausa = Some(motivo);
                if !gpu_legivel {
                    e.gpu = None;
                }
            });
            assert!(
                b.desfazer_pausado && b.voltar && !b.desfazer,
                "{motivo:?}, driver legível: {gpu_legivel}"
            );
        }
        // Já pedido: não oferece de novo.
        let b = botoes_com(&|e| {
            e.motivo_pausa = Some(motivo);
            e.restauracao = Some(nvt_ipc::RestauracaoPendente {
                desde_unix: 1,
                falha: None,
            });
        });
        assert!(!b.desfazer_pausado, "{motivo:?} com Desfazer pendente");
    }
    let f = pronto();
    for v in [
        Veredito::Verificando,
        Veredito::Iniciando,
        Veredito::Indisponivel(MotivoIndisponivel::ServicoAusente),
        Veredito::SemPlacaNvidia,
        Veredito::AjustesDesligados(Desligado::Desfeito),
        Veredito::AjustesDesligados(Desligado::Desfazendo),
        Veredito::DesfazerEsperandoJogo,
        Veredito::DesfazerIncompleto { falhas: 1 },
        Veredito::EsperandoJogo,
        Veredito::Piorou(TipoSinal::EspacoLivre),
        Veredito::Melhorias { quantidade: 1 },
        Veredito::Otimizado,
        Veredito::NadaAFazer,
    ] {
        assert!(!botoes(&v, &f).desfazer_pausado, "{v:?}");
    }
}

/// O botão usa a mesma confirmação do interruptor e o rótulo já existente.
#[test]
fn botao_desfazer_pausado_pede_a_confirmacao() {
    let fonte = include_str!("../inicio.rs").replace("\r\n", "\n");
    let i = fonte
        .find("fn botao_desfazer_pausado(")
        .expect("o botão existe");
    let corpo = &fonte[i..i + fonte[i..].find("\n}\n").unwrap()];
    assert!(corpo.contains("t::BOTAO_DESFAZER_TUDO"));
    assert!(corpo.contains("abrir_confirmacao(window, cx)"));
    assert!(!corpo.contains("executar("), "nada sem confirmação");
}

/// Snapshot ilegível não tira o "Desfazer tudo": quem decide é o serviço.
#[test]
fn snapshot_ilegivel_nao_bloqueia_o_desfazer() {
    let mut d = crate::demonstracao::dados(crate::demonstracao::Cenario::Otimizado);
    let e = d.estado.as_mut().unwrap();
    e.avisos = vec![nvt_ipc::Aviso::snapshot_indisponivel("x", 1)];
    assert!(e.restauracao_bloqueada().is_some());
    let mut ui = crate::modelo::EstadoUi::new();
    ui.aplicar(crate::modelo::Evento::Servico(d));
    assert!(ui.pode_executar(&crate::modelo::Comando::RestaurarOriginal));
    let f = Fatos::de_ui(&ui, false);
    assert!(botoes(&veredito(&f, None), &f).desfazer);
}

/// A antecipação mostra o mesmo veredito que o serviço vai confirmar.
#[test]
fn estado_antecipado_bate_com_a_resposta() {
    use crate::demonstracao::Cenario;
    let depois = |c: Cenario, pausada: bool, r: RespostaInicio| {
        let mut ui = crate::modelo::EstadoUi::new();
        ui.aplicar(crate::modelo::Evento::Servico(crate::demonstracao::dados(
            c,
        )));
        antecipar_pausa(ui.dados.estado.as_mut().unwrap(), pausada, &r);
        veredito(&Fatos::de_ui(&ui, false), None)
    };
    let feito = |adiada| RespostaInicio::Feito { aceitas: 0, adiada };
    for (c, pausada, r, esperado) in [
        (
            Cenario::Otimizado,
            true,
            feito(false),
            Veredito::AjustesDesligados(Desligado::Desfeito),
        ),
        (
            Cenario::Otimizado,
            true,
            RespostaInicio::DesfeitoNoDriver,
            Veredito::AjustesDesligados(Desligado::Desfazendo),
        ),
        (
            Cenario::Otimizado,
            true,
            incompleto(2),
            Veredito::DesfazerIncompleto { falhas: 2 },
        ),
        (
            Cenario::JogoAberto,
            true,
            feito(true),
            Veredito::DesfazerEsperandoJogo,
        ),
        (
            Cenario::ResetExterno,
            false,
            feito(false),
            Veredito::Otimizado,
        ),
        (
            Cenario::DesfazerIncompleto,
            false,
            feito(false),
            Veredito::Otimizado,
        ),
    ] {
        assert_eq!(depois(c, pausada, r), esperado, "{c:?}");
    }
}

#[test]
fn painel_mostra_o_estado_com_os_ajustes_parados() {
    let titulo = |v: Veredito| {
        let texto = t::veredito(&v).titulo;
        titulo_painel(&v, &texto, Some("Placa")).to_owned()
    };
    assert_eq!(titulo(Veredito::Otimizado), "Placa");
    assert_eq!(
        titulo(Veredito::DesfazerIncompleto { falhas: 1 }),
        "Nem tudo foi desfeito"
    );
    assert_eq!(
        titulo(Veredito::AjustesDesligados(Desligado::ResetExterno)),
        "Os ajustes estão desligados"
    );
}
