//! O que as regras podem mandar gravar: as embutidas carregam, e só settings,
//! valores e chaves do Windows do catálogo passam.

use nv_tuner::nucleo::{
    Arquitetura, BaseJogos, Capabilities, Catalogo, ConjuntoRegras, ErroRegra, EstadoHags,
    GameFacts, Preferences, SETTINGS_TOML, Status, avaliar,
};

fn catalogo() -> Catalogo {
    Catalogo::from_toml("settings.toml", SETTINGS_TOML).expect("catálogo real válido")
}

fn carregar(regras: &str) -> Result<ConjuntoRegras, Vec<ErroRegra>> {
    ConjuntoRegras::carregar(catalogo(), &[("teste.toml", regras)]).map_err(|e| e.0)
}

fn erros(regras: &str) -> Vec<ErroRegra> {
    carregar(regras).expect_err("deveria falhar")
}

/// Regra mínima válida com corpo extra (condições/ações) anexado.
fn regra(id: &str, escopo: &str, extra: &str) -> String {
    format!(
        r#"
[[regra]]
id = "{id}"
descricao = "teste"
status = "estavel"
escopo = "{escopo}"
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
fn regras_e_jogos_embutidos_carregam() {
    let r = ConjuntoRegras::embutido().unwrap_or_else(|e| panic!("regras reais inválidas:\n{e}"));
    assert!(!r.regras.is_empty());
    // Só regras estáveis: o app não tem aceite de experimentais.
    assert!(r.regras.iter().all(|r| r.status == Status::Estavel));
    let b = BaseJogos::embutida().unwrap_or_else(|e| panic!("{e}"));
    assert!(!b.jogos().is_empty());
}

#[test]
fn hags_so_entra_no_plano_com_suporte_confirmado() {
    let r = ConjuntoRegras::embutido().unwrap();
    for (hags, esperado) in [
        (EstadoHags::Desligado, Some(2)),
        // Já ligado continua no plano: sair dele faria o app voltar o original.
        (EstadoHags::Ligado, Some(2)),
        (EstadoHags::SemSuporte, None),
        (EstadoHags::Desconhecido, None),
    ] {
        let mut caps = Capabilities::tipicas(Arquitetura::Turing);
        caps.hags = hags;
        let plano = avaliar(&caps, &[], &Preferences::default(), &r);
        let pedido = plano.sistema_global.iter().find(|m| m.setting == "hags");
        assert_eq!(pedido.map(|m| m.valor), esperado, "{hags:?}");
    }
}

#[test]
fn setting_desconhecida() {
    let e = erros(&arquivo(&[regra(
        "x",
        "global",
        "[regra.aplicar]\nturbo = \"on\"\n",
    )]));
    assert!(
        matches!(&e[..], [ErroRegra::SettingDesconhecida { setting, .. }] if setting == "turbo")
    );
    assert!(e[0].to_string().contains("não existe no catálogo"));
}

#[test]
fn valor_nomeado_invalido() {
    let e = erros(&arquivo(&[regra(
        "x",
        "global",
        "[regra.aplicar]\nenergia = \"turbo\"\n",
    )]));
    assert!(
        matches!(&e[..], [ErroRegra::ValorInvalido { aceitos, .. }] if aceitos.contains("desempenho_maximo"))
    );
}

#[test]
fn valor_numerico_fora_da_faixa_e_negativo() {
    let quando = "[regra.quando]\nlimite_fps_definido = false\n";
    for v in ["5", "-1", "2000"] {
        let e = erros(&arquivo(&[regra(
            "x",
            "global",
            &format!("{quando}[regra.aplicar]\nlimite_fps = {v}\n"),
        )]));
        assert!(
            matches!(&e[..], [ErroRegra::ValorInvalido { .. }]),
            "{v}: {e:?}"
        );
    }
    let ok = carregar(&arquivo(&[regra(
        "x",
        "global",
        &format!("{quando}[regra.aplicar]\nlimite_fps = 141\n"),
    )]));
    assert!(ok.is_ok());
}

#[test]
fn catalogo_invalido() {
    let toml = r#"
versao_schema = 1
[[setting]]
nome = "a"
id = 1
descricao = "x"
valores = { on = 1 }
[[setting]]
nome = "B"
id = 1
descricao = "x"
"#;
    let e = Catalogo::from_toml("settings.toml", toml).unwrap_err().0;
    // "B": nome inválido, sem valores, ID repetido.
    assert_eq!(e.len(), 3, "{e:?}");
}

#[test]
fn ajuste_do_windows_por_jogo_vai_para_o_plano_do_sistema() {
    let caps = Capabilities::tipicas(Arquitetura::Turing);
    let r = carregar(&arquivo(&[regra(
        "prioridade",
        "por_jogo",
        "[regra.quando]\njogo_competitivo = true\n[regra.aplicar]\nprioridade_cpu = \"alta\"\n",
    )]))
    .unwrap();
    let mut j = GameFacts::new("cs2");
    j.competitivo = true;
    let plan = avaliar(&caps, &[j], &Preferences::default(), &r);
    // Não vai para o driver.
    assert!(plan.por_jogo.is_empty());
    let m = &plan.sistema_por_jogo["cs2"];
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].setting, "prioridade_cpu");
    assert_eq!(m[0].valor, 3);
    assert!(!plan.vazio());
    // O catálogo não deixa o ajuste do Windows na lista de IDs DRS.
    assert!(!catalogo().ids_permitidos().contains(&0));
    assert!(catalogo().eh_sistema("prioridade_cpu"));
}

#[test]
fn ajuste_do_windows_por_jogo_em_regra_global_e_erro() {
    let e = erros(&arquivo(&[regra(
        "prioridade-global",
        "global",
        "[regra.aplicar]\nprioridade_cpu = \"alta\"\n",
    )]));
    assert!(
        e.iter().any(|x| matches!(
            x,
            ErroRegra::EscopoInvalido {
                esperado: "por_jogo",
                ..
            }
        )),
        "{e:?}"
    );
}

#[test]
fn catalogo_so_aceita_chaves_da_lista_permitida() {
    let toml = |chave: &str, valor: &str, por_jogo: bool| {
        format!(
            r#"
versao_schema = 1
[[sistema]]
nome = "x"
descricao = "x"
raiz = "hklm"
chave = '{chave}'
valor = "{valor}"
por_jogo = {por_jogo}
valores = {{ on = 1 }}
"#
        )
    };
    let ifeo = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions";
    assert!(Catalogo::from_toml("s.toml", &toml(ifeo, "CpuPriorityClass", true)).is_ok());
    // Fora da lista permitida.
    assert!(
        Catalogo::from_toml(
            "s.toml",
            &toml(r"SYSTEM\CurrentControlSet\Services\x", "Start", false)
        )
        .is_err()
    );
    // {exe} sem por_jogo.
    assert!(Catalogo::from_toml("s.toml", &toml(ifeo, "CpuPriorityClass", false)).is_err());
    // Debugger no IFEO desviaria o jogo para outro programa.
    assert!(Catalogo::from_toml("s.toml", &toml(ifeo, "Debugger", true)).is_err());
    // Na chave do HAGS, só o valor dele.
    let video = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
    assert!(Catalogo::from_toml("s.toml", &toml(video, "HwSchMode", false)).is_ok());
    assert!(Catalogo::from_toml("s.toml", &toml(video, "TdrLevel", false)).is_err());
}
