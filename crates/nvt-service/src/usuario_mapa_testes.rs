//! `ObterMapa` nas camadas do Windows e de arquivos de jogo.

use super::*;
use nvt_ipc::{CamadaMapa, EstadoMapa as E, ItemMapa};

const R6: &str = "jogo-limite-no-jogo-r6";
const PAUSA: &str = "pausados para o teste";

fn itens(c: &Coordenador, id: &IdentidadeCliente, t: Instant) -> Vec<ItemMapa> {
    c.mapa(id, Some(PAUSA), t).0
}

fn de(c: &Coordenador, id: &IdentidadeCliente, t: Instant, regra: &str) -> ItemMapa {
    let mut v = itens(c, id, t).into_iter();
    v.find(|i| i.regra.as_deref() == Some(regra)).unwrap()
}

fn valores_de(i: &ItemMapa) -> (Option<&str>, Option<&str>) {
    (i.antes.as_deref(), i.depois.as_deref())
}

#[test]
fn windows_do_sem_aceite_ao_aplicado_travado_pausado_e_desfeito() {
    let m = Memoria::default();
    let mut c = abrir(m.clone());
    let a = cliente("A", 1);
    let t = Instant::now();
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!((i.estado, i.aceite), (E::NaoDisponivel, Some(false)));

    consultar(&mut c, &a, t, 0, 1);
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!((i.estado, i.aceite), (E::SemAceite, Some(false)));
    assert_eq!(valores_de(&i), (Some("ligado"), Some("desligado")));
    // Lido como desligado: já estava. Os não lidos: não disponível.
    consultar(&mut c, &a, t, 0, 0);
    assert_eq!(de(&c, &a, t, CAPTURA).estado, E::JaEstava);
    let mouse = de(&c, &a, t, "windows-mouse-sem-aceleracao");
    assert_eq!(mouse.estado, E::NaoDisponivel);
    assert!(mouse.motivo.unwrap().contains("não pôde ser lido"));

    aceite(&mut c, &a, t, CAPTURA, true);
    let tarefa = consultar(&mut c, &a, t, 0, 1).tarefa.unwrap();
    assert_eq!(de(&c, &a, t, CAPTURA).estado, E::Pendente);
    // Adiado por jogo, depois falha, depois aplicado.
    for (status, detalhe, esperado) in [
        (
            StatusMudanca::Pendente,
            "jogo ou anticheat em execução",
            E::PendenteJogoAberto,
        ),
        (StatusMudanca::Falhou, "acesso negado", E::Falhou),
    ] {
        let tarefa = consultar(&mut c, &a, t, 0, 1).tarefa.unwrap();
        let mut req = relato(&tarefa, status, None);
        if let Requisicao::AgenteRelatar { resultados, .. } = &mut req {
            resultados[0].detalhe = Some(detalhe.into());
        }
        assert_eq!(c.tratar(&a, &req, t, 77), Some(Resposta::Ok));
        assert_eq!(de(&c, &a, t, CAPTURA).estado, E::NaoDisponivel, "a reler");
        consultar(&mut c, &a, t, 0, 1);
        let i = de(&c, &a, t, CAPTURA);
        assert_eq!((i.estado, i.motivo.as_deref()), (esperado, Some(detalhe)));
    }
    let falha = de(&c, &a, t, CAPTURA).falha.unwrap();
    assert_eq!(falha.quando_unix, Some(77));
    // A falha sobrevive ao reinício do serviço (recibos em disco).
    let mut novo = abrir(m.clone());
    consultar(&mut novo, &a, t, 0, 1);
    assert_eq!(de(&novo, &a, t, CAPTURA).estado, E::Falhou);

    let tarefa = consultar(&mut c, &a, t, 0, 1).tarefa.unwrap_or(tarefa);
    let req = relato(&tarefa, StatusMudanca::Aplicada, Some(captura(1, 0)));
    assert_eq!(c.tratar(&a, &req, t, 88), Some(Resposta::Ok));
    consultar(&mut c, &a, t, 0, 0);
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!((i.estado, i.falha.clone()), (E::Aplicado, None));
    assert_eq!(valores_de(&i), (Some("ligado"), Some("desligado")));
    assert_eq!(i.aceite, Some(true));

    // Aceite retirado, pausado: voltaria ao de antes, mas está parado.
    aceite(&mut c, &a, t, CAPTURA, false);
    c.atualizar_restauracao(0, true);
    consultar(&mut c, &a, t, 0, 0);
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!(i.estado, E::Pausado);
    assert!(i.motivo.unwrap().contains(PAUSA));
    c.atualizar_restauracao(0, false);
    aceite(&mut c, &a, t, CAPTURA, true);

    // Mudado por fora: travado.
    consultar(&mut c, &a, t, 0, 1);
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!(i.estado, E::Travado);
    assert!(i.motivo.unwrap().contains("por fora"));

    // Desfazer pendente: o que ainda vale vai voltar.
    c.atualizar_restauracao(1, true);
    consultar(&mut c, &a, t, 0, 0);
    let i = de(&c, &a, t, CAPTURA);
    assert_eq!(i.estado, E::Aplicado);
    assert!(i.motivo.unwrap().contains("Desfazer pendente"));
}

#[test]
fn windows_todas_as_regras_com_estado_no_pc_lido() {
    let mut c = abrir(Memoria::default());
    let a = cliente("A", 1);
    let t = Instant::now();
    consultar_com(&mut c, &a, t, fatos_base());
    let v = itens(&c, &a, t);
    let do_windows: Vec<_> = v
        .iter()
        .filter(|i| i.camada == CamadaMapa::Windows)
        .collect();
    assert_eq!(do_windows.len(), 4);
    for i in do_windows {
        assert!(
            matches!(i.estado, E::SemAceite | E::JaEstava),
            "{i:?}: lido, e as condições decidem"
        );
        assert!(i.depois.is_some(), "{i:?}");
    }
}

#[test]
fn arquivo_de_jogo_do_sem_aceite_ao_aplicado_sem_driver() {
    let m = Memoria::default();
    let mut c = com_limite(m);
    let a = cliente("A", 1);
    let t = Instant::now();
    let fato = |v| vec![fato_r6(v, &h('a'), vec![])];
    consultar_jogo(&mut c, &a, t, 0, fato(0));
    let i = de(&c, &a, t, R6);
    assert_eq!((i.estado, i.alvo.as_str()), (E::SemAceite, "r6-siege"));
    assert_eq!(valores_de(&i), (Some("0"), Some("141")));
    assert!(!i.nome_alvo.contains("conta"), "uma conta só: {i:?}");
    // Jogos sem arquivo nesta conta.
    let rl = de(&c, &a, t, "jogo-rl-one-frame-thread-lag-off");
    assert_eq!(rl.estado, E::NaoSeAplica);
    assert!(rl.motivo.unwrap().contains("não foi encontrado"));

    aceite(&mut c, &a, t, R6, true);
    let tarefa = consultar_jogo(&mut c, &a, t, 0, fato(0))
        .tarefa_jogo
        .unwrap();
    assert_eq!(de(&c, &a, t, R6).estado, E::Pendente);
    let janela = MotivoNaoAplicada::JanelaFechadaExigida {
        processos: vec!["RainbowSix.exe".into()],
    };
    let r = resultado(StatusMudanca::Recusada, 0, 141, &h('a'), Some(janela));
    assert_eq!(
        c.tratar(&a, &relato_jogo(&tarefa, vec![r]), t, 12),
        Some(Resposta::Ok)
    );
    let i = de(&c, &a, t, R6);
    assert_eq!(i.estado, E::PendenteJogoAberto);
    assert_eq!(i.motivo.as_deref(), Some("espera fechar: RainbowSix.exe"));

    let tarefa = consultar_jogo(&mut c, &a, t, 0, fato(0))
        .tarefa_jogo
        .unwrap();
    let r = resultado(
        StatusMudanca::Recusada,
        0,
        141,
        &h('a'),
        Some(MotivoNaoAplicada::FormatoInesperado),
    );
    assert_eq!(
        c.tratar(&a, &relato_jogo(&tarefa, vec![r]), t, 55),
        Some(Resposta::Ok)
    );
    let i = de(&c, &a, t, R6);
    assert_eq!(i.estado, E::Falhou);
    assert_eq!(i.falha.unwrap().quando_unix, Some(55));

    // Gerido pelo agente e no valor: aplicado, com o valor de antes.
    let gerido = vec![fato_r6(141, &h('b'), vec![gestao_r6(0, 141)])];
    consultar_jogo(&mut c, &a, t, 0, gerido.clone());
    let i = de(&c, &a, t, R6);
    assert_eq!(i.estado, E::Aplicado);
    assert_eq!(valores_de(&i), (Some("0"), Some("141")));
    // Mudado por fora.
    let mudado = vec![fato_r6(60, &h('c'), vec![gestao_r6(0, 141)])];
    consultar_jogo(&mut c, &a, t, 0, mudado);
    assert_eq!(de(&c, &a, t, R6).estado, E::Travado);
    // Sem limite escolhido: o gerido volta ao de antes.
    let mut c = abrir(Memoria::default());
    aceite(&mut c, &a, t, R6, true);
    consultar_jogo(&mut c, &a, t, 0, gerido);
    let i = de(&c, &a, t, R6);
    assert_eq!(i.estado, E::Pendente);
    assert_eq!(valores_de(&i), (Some("141"), Some("0")));
    assert!(i.motivo.unwrap().starts_with("volta ao valor de antes"));
}

#[test]
fn arquivo_de_jogo_bloqueado_ou_em_duas_contas_diz_o_motivo() {
    let mut c = com_limite(Memoria::default());
    let a = cliente("A", 1);
    let t = Instant::now();
    let mut f = fato_r6(0, &h('a'), vec![]);
    f.somente_leitura = true;
    consultar_jogo(&mut c, &a, t, 0, vec![f]);
    let i = de(&c, &a, t, R6);
    assert_eq!(i.estado, E::NaoSeAplica);
    assert_eq!(i.motivo.as_deref(), Some("o arquivo é somente leitura"));
    let mut f = fato_r6(0, &h('a'), vec![]);
    f.presente = false;
    consultar_jogo(&mut c, &a, t, 0, vec![f]);
    assert!(
        de(&c, &a, t, R6)
            .motivo
            .unwrap()
            .contains("não foi encontrado")
    );
    let (um, mut dois) = (fato_r6(0, &h('a'), vec![]), fato_r6(0, &h('a'), vec![]));
    dois.instancia = "conta2".into();
    consultar_jogo(&mut c, &a, t, 0, vec![um, dois]);
    let nomes: Vec<_> = itens(&c, &a, t)
        .into_iter()
        .filter(|i| i.regra.as_deref() == Some(R6))
        .map(|i| i.nome_alvo)
        .collect();
    assert_eq!(
        nomes,
        ["Rainbow Six Siege (conta 1)", "Rainbow Six Siege (conta 2)"]
    );
    c.definir_preferencias(&Preferences::default());
    let i = de(&c, &a, t, R6);
    assert_eq!(i.motivo.as_deref(), Some("pede um limite de FPS escolhido"));
}

#[test]
fn outra_conta_e_outra_sessao_nao_veem_valores_nem_aceites() {
    let m = Memoria::default();
    let mut c = com_limite(m.clone());
    let a = cliente("A", 1);
    let t = Instant::now();
    aceite(&mut c, &a, t, R6, true);
    aceite(&mut c, &a, t, CAPTURA, true);
    consultar_jogo(&mut c, &a, t, 0, vec![fato_r6(0, &h('a'), vec![])]);
    let gravacoes = m.gravacoes.get();
    for (outro, aceito) in [(cliente("A", 2), true), (cliente("B", 1), false)] {
        let (v, motivo) = c.mapa(&outro, None, t);
        assert!(motivo.unwrap().contains("agente"));
        assert!(v.iter().all(|i| i.estado == E::NaoDisponivel));
        assert!(v.iter().all(|i| i.antes.is_none() && i.depois.is_none()));
        let r6 = v.iter().find(|i| i.regra.as_deref() == Some(R6)).unwrap();
        assert_eq!(r6.aceite, Some(aceito), "o aceite é da conta");
    }
    // Agente que parou de falar: nada velho é mostrado como atual.
    let depois = t + PRESENCA;
    assert!(
        itens(&c, &a, depois)
            .iter()
            .all(|i| i.estado == E::NaoDisponivel)
    );
    assert_eq!(m.gravacoes.get(), gravacoes);
}
