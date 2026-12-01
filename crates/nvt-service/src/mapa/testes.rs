//! Registro, filtros e textos de `mapa`. O que o comando faz de fora (nada
//! gravado, UTF-8 redirecionado) está em `tests/mapa.rs`.

use std::collections::BTreeSet;

use clap::{CommandFactory, Parser, ValueEnum};

use super::*;
use crate::{Cli, Comando};

/// Todas as funcionalidades do catálogo da v0.5.0 (`área`, `números`). Lista
/// fixa: nenhuma pode sumir do registro.
const DO_CATALOGO: &[(&str, &str)] = &[
    ("DRV", "1-30 33 35 40 46-56 59-73 76-77 81-92"),
    (
        "SRV",
        "6 8-10 13 18-28 31-33 42-55 57-58 60-63 66-76 79 81-83 85 88 92-104 106-122",
    ),
    ("WIN", "1-31 34-63 65-77 83-85 88 90-92 95-99"),
    ("UI", "2-6 10 14-21 23-38 40-87 89-92 94-102 104-111"),
    ("DET", "1-3 5-13 15-37 39-45"),
    (
        "ATU",
        "1-6 8-25 28-29 34-45 47-49 52 54-70 73-79 81-82 92-97",
    ),
];

fn do_catalogo() -> Vec<String> {
    let mut ids = Vec::new();
    for (area, faixas) in DO_CATALOGO {
        for faixa in faixas.split(' ') {
            let (de, ate) = faixa.split_once('-').unwrap_or((faixa, faixa));
            let (de, ate): (u32, u32) = (de.parse().unwrap(), ate.parse().unwrap());
            ids.extend((de..=ate).map(|n| format!("F-{area}-{n:02}")));
        }
    }
    ids
}

pub(super) fn registro() -> Registro {
    Registro::embutido().unwrap_or_else(|e| panic!("{e}"))
}

/// As opções, como digitadas depois de `nvt-service mapa`.
pub(super) fn opcoes(args: &[&str]) -> Opcoes {
    let args = ["nvt-service", "mapa"].iter().chain(args);
    match Cli::try_parse_from(args).unwrap().comando {
        Some(Comando::Mapa(op)) => op,
        outro => panic!("{outro:?}"),
    }
}

fn saida(args: &[&str]) -> String {
    texto(&opcoes(args), &NestePc::so_registro()).unwrap_or_else(|e| panic!("{e}"))
}

/// IDs da lista (linhas `[ ] F-...`).
fn ids(args: &[&str]) -> BTreeSet<String> {
    saida(args)
        .lines()
        .filter(|l| l.starts_with("[ ] F-") || l.starts_with("[x] F-"))
        .map(|l| l[4..].split(' ').next().unwrap().to_owned())
        .collect()
}

fn ids_de(filtro: impl Fn(&Funcionalidade) -> bool) -> BTreeSet<String> {
    registro()
        .funcionalidades
        .iter()
        .filter(|f| filtro(f))
        .map(|f| f.id.clone())
        .collect()
}

/// Tudo o que aparece em `cobre` com o prefixo, em ordem e com repetições.
fn cobertas(prefixo: &str) -> Vec<String> {
    let mut v = Vec::new();
    for f in &registro().funcionalidades {
        v.extend(f.chaves(prefixo).map(str::to_owned));
    }
    v.sort();
    v
}

#[test]
fn carga_valida_e_ids_unicos() {
    let r = registro();
    let unicos: BTreeSet<_> = r.funcionalidades.iter().map(|f| &f.id).collect();
    assert_eq!(unicos.len(), r.funcionalidades.len());
}

#[test]
fn toda_funcionalidade_do_catalogo_esta_no_registro() {
    let esperadas = do_catalogo();
    assert_eq!(esperadas.len(), 460);
    let r = ids_de(|_| true);
    let faltam: Vec<_> = esperadas.iter().filter(|id| !r.contains(*id)).collect();
    assert!(faltam.is_empty(), "{faltam:?}");
}

#[test]
fn toda_regra_aparece_uma_vez_e_nenhuma_inexistente() {
    let mut existentes: Vec<String> = regras::embutidas()
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect();
    existentes.sort();
    assert!(!existentes.is_empty());
    assert_eq!(cobertas("regra"), existentes);
}

/// O leitor simples do mapa vê as mesmas regras que o motor carrega.
#[test]
fn regras_do_mapa_sao_as_do_motor() {
    let motor = nvt_core::ConjuntoRegras::embutido().unwrap();
    let lidas = regras::embutidas().unwrap();
    for r in &motor.regras {
        let m = lidas.iter().find(|m| m.id == r.id).unwrap();
        assert_eq!((&m.nome, &m.motivo), (&r.descricao, &r.motivo));
    }
}

#[test]
fn todo_jogo_da_base_aparece_uma_vez() {
    let v: toml::Table = toml::from_str(nvt_core::JOGOS_TOML).unwrap();
    let mut existentes: Vec<String> = v["jogo"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["id"].as_str().unwrap().to_owned())
        .collect();
    existentes.sort();
    assert_eq!(cobertas("jogo"), existentes);
}

#[test]
fn todo_subcomando_aparece() {
    let cmds = cobertas("cmd");
    for c in Cli::command().get_subcommands() {
        assert!(cmds.iter().any(|x| x == c.get_name()), "{}", c.get_name());
    }
}

#[test]
fn revisado_pode_ser_true_ou_false() {
    let nenhum = registro::FUNCIONALIDADES_TOML
        .replace("\r\n", "\n")
        .replace("\nrevisado = true\n", "\nrevisado = false\n");
    let todos = nenhum.replace("\nrevisado = false\n", "\nrevisado = true\n");
    let um = nenhum.replacen("\nrevisado = false\n", "\nrevisado = true\n", 1);
    let total = registro().funcionalidades.len();
    for (texto, nao_revisadas) in [(nenhum, total), (todos, 0), (um, total - 1)] {
        let r = Registro::carregar(&texto).unwrap_or_else(|e| panic!("{e}"));
        let resumo = mostrar::resumo(&r, &NestePc::so_registro());
        let esperado = format!(" {nao_revisadas} não revisadas");
        assert!(resumo.contains(&esperado), "{resumo}");
    }
}

#[test]
fn erros_de_carga_dizem_o_que_esta_errado() {
    let original = registro::FUNCIONALIDADES_TOML
        .replace("\r\n", "\n")
        .replace("\nrevisado = true\n", "\nrevisado = false\n");
    for (de, para, esperado) in [
        (
            "\nversao_schema = 1",
            "\nversao_schema = 2",
            "versao_schema 2 não suportada",
        ),
        (
            "id = \"F-DRV-02\"",
            "id = \"F-DRV-01\"",
            "F-DRV-01: ID repetido",
        ),
        (
            "id = \"F-DRV-02\"",
            "id = \"F-UI-02\"",
            "ID fora do formato F-DRV-NN",
        ),
        (
            "\nrevisado = false\n",
            "\nrevisado = false\nextra = 1\n",
            "extra",
        ),
        (
            "[\"regra:sincronismo-vsync\"",
            "[\"regra:sincronismo-gsync\"",
            "regra:sincronismo-gsync já é coberta por F-DRV-20",
        ),
        (
            "[\"regra:sincronismo-vsync\"",
            "[\"outra:a\"",
            "chave inválida em `cobre`: outra:a",
        ),
        (
            "    \"F-DRV-11\",\n",
            "",
            "F-DRV-11: age sozinha e falta em [[sozinho]]",
        ),
        ("tipo = \"sozinha\"", "tipo = \"talvez\"", "talvez"),
    ] {
        assert!(original.contains(de), "{de}");
        let e = Registro::carregar(&original.replacen(de, para, 1)).unwrap_err();
        assert!(e.starts_with("regras/funcionalidades.toml"), "{e}");
        assert!(e.contains(esperado), "esperado {esperado:?} em:\n{e}");
    }
}

/// Os defeitos apontam arquivos que existem no repositório.
#[test]
fn arquivos_dos_defeitos_existem() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for f in registro().funcionalidades {
        for d in f.defeitos {
            assert!(raiz.join(&d.arquivo).is_file(), "{}: {}", f.id, d.arquivo);
        }
    }
}

#[test]
fn resumo_cabe_em_uma_tela() {
    let s = saida(&[]);
    let linhas = s.lines().count();
    assert!(linhas <= 45, "{linhas} linhas");
    for trecho in [
        crate::VERSAO,
        "não revisadas",
        "FAZ SOZINHO",
        "V-Sync",
        "GitHub",
    ] {
        assert!(s.contains(trecho), "{trecho}");
    }
    assert!(!s.contains('…'), "frase cortada:\n{s}");
}

#[test]
fn tudo_tem_uma_linha_por_funcionalidade() {
    assert_eq!(ids(&["--tudo"]), ids_de(|_| true));
    let linhas = saida(&["--tudo"]).lines().count();
    let total = registro().funcionalidades.len();
    assert_eq!(linhas, total + Area::value_variants().len() + 1);
}

#[test]
fn nenhuma_linha_passa_da_largura() {
    let mut textos = vec![saida(&[]), saida(&["--tudo"])];
    for f in registro().funcionalidades {
        textos.push(saida(&["--detalhe", &f.id]));
    }
    for t in textos {
        for l in t.lines() {
            assert!(l.chars().count() <= mostrar::LARGURA, "{l}");
        }
    }
}

#[test]
fn filtros() {
    assert_eq!(
        ids(&["--area", "windows"]),
        ids_de(|f| f.area == Area::Windows)
    );
    assert_eq!(
        ids(&["--efeito", "rede"]),
        ids_de(|f| f.tem_efeito(TipoEfeito::Rede))
    );
    assert_eq!(
        ids(&["--estado", "ativa_sem_caminho_na_ui"]),
        ids_de(|f| f.estado == EstadoCodigo::AtivaSemCaminhoNaUi)
    );
    assert_eq!(ids(&["--nao-revisados"]), ids_de(|f| !f.revisado));
    assert_eq!(
        ids(&["--so-sozinhas", "--efeito", "executa"]),
        ids_de(|f| f.ativacao.tipo == TipoAtivacao::Sozinha && f.tem_efeito(TipoEfeito::Executa))
    );
    // Sem acentos nem maiúsculas, inclusive no nome que só está na regra.
    assert!(ids(&["--busca", "ACELERACAO do mouse"]).contains("F-WIN-23"));
    assert!(ids(&["--busca", "OneFrameThreadLag"]).contains("F-WIN-27"));
    assert_eq!(
        saida(&["--busca", "nada disso existe"]),
        "Nenhuma funcionalidade com esses filtros.\n"
    );
    assert!(Cli::try_parse_from(["nvt-service", "mapa", "--area", "outra"]).is_err());
}

#[test]
fn detalhe_mostra_a_regra_do_toml_e_aceita_apelido() {
    // Sem as quebras de linha.
    let s = saida(&["--detalhe", "f-drv-03"]);
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let todas = regras::embutidas().unwrap();
    let r = todas
        .iter()
        .find(|r| r.id == "baseline-baixa-latencia-ultra")
        .unwrap();
    assert!(
        s.contains(&r.nome) && s.contains(&r.aplicar.join("; ")),
        "{s}"
    );
    let s = saida(&["--detalhe", "F-SRV-37"]);
    for id in ["F-DRV-19", "F-DRV-20", "F-DRV-21"] {
        assert!(s.contains(id), "{s}");
    }
    let e = texto(&opcoes(&["--detalhe", "F-XXX-00"]), &NestePc::so_registro()).unwrap_err();
    assert!(e.contains("F-XXX-00"), "{e}");
}

#[test]
fn json_valido_e_filtrado() {
    let v: serde_json::Value = serde_json::from_str(&saida(&["--json"])).unwrap();
    assert_eq!(v["total"], registro().funcionalidades.len());
    let v: serde_json::Value =
        serde_json::from_str(&saida(&["--json", "--busca", "regra:windows-mouse"])).unwrap();
    assert_eq!(v["total"], 1);
    let f = &v["funcionalidades"][0];
    assert_eq!(f["id"], "F-WIN-23");
    assert_eq!(f["regras"][0]["status"], "experimental");
    assert_eq!(f["neste_pc"]["disponivel"], false);
}
