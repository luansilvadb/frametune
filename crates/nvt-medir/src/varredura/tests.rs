use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::candidatos::{self, Cenario};

/// O registro da varredura, como está no repositório.
const REGISTRO: &str = include_str!("../../../../regras/varredura-inspector.md");

/// Células de uma linha de tabela do registro (`\|` é um `|` escapado).
fn celulas(linha: &str) -> Vec<String> {
    let t = linha.trim().trim_start_matches('|').trim_end_matches('|');
    let mut v = Vec::new();
    let mut atual = String::new();
    let mut escape = false;
    for c in t.chars() {
        if escape {
            if c != '|' {
                atual.push('\\');
            }
            atual.push(c);
            escape = false;
        } else if c == '\\' {
            escape = true;
        } else if c == '|' {
            v.push(atual.trim().to_string());
            atual.clear();
        } else {
            atual.push(c);
        }
    }
    v.push(atual.trim().to_string());
    v
}

/// Linha do registro do ID: (valores citáveis, desfecho, referência).
fn linha(id: u32) -> Option<(String, String, String)> {
    let prefixo = format!("| `0x{id:08X}` |");
    REGISTRO.lines().find(|l| l.starts_with(&prefixo)).map(|l| {
        let c = celulas(l);
        (c[5].clone(), c[6].clone(), c[7].clone())
    })
}

/// Lote só de DRS (o do Windows, `lote-w1`, grava o registro do Windows).
fn drs_so(l: &Lote) -> bool {
    l.candidatos.iter().all(|c| !c.settings_drs().is_empty())
}

/// Candidatos combinados (chave e parâmetro gravados juntos; auditoria E1, achado 4).
const COMBINADOS: &[&str] = &["drs-000c0584-000c0585"];

#[test]
fn lotes_com_ate_8_candidatos_e_nomes_unicos() {
    let mut nomes_lotes = BTreeSet::new();
    let mut nomes = BTreeSet::new();
    for l in LOTES {
        assert!(nomes_lotes.insert(l.nome), "lote repetido {}", l.nome);
        assert!(!l.candidatos.is_empty(), "{} vazio", l.nome);
        assert!(
            l.candidatos.len() <= MAXIMO_POR_LOTE,
            "{} tem {} candidatos",
            l.nome,
            l.candidatos.len()
        );
        for c in l.candidatos {
            assert!(nomes.insert(c.nome), "candidato repetido {}", c.nome);
            // Nenhum nome de lote colide com o de um candidato.
            assert!(candidatos::candidato(l.nome).is_none());
        }
    }
    // Os lotes estão em `candidatos::todos()` e não repetem nome de outro candidato.
    let todos: Vec<&str> = candidatos::todos().map(|c| c.nome).collect();
    let unicos: BTreeSet<&str> = todos.iter().copied().collect();
    assert_eq!(todos.len(), unicos.len());
    for n in &nomes {
        assert!(candidatos::candidato(n).is_some(), "{n} fora de todos()");
    }
    assert_eq!(candidatos().count(), nomes.len());
}

#[test]
fn ficam_fora_do_auto_padrao() {
    let padrao = candidatos::nomes_auto(true);
    for c in candidatos() {
        assert!(!padrao.contains(&c.nome), "{} no auto padrão", c.nome);
        assert!(c.rejulga.is_none() && c.regra.is_none() && !c.arquivado);
    }
}

#[test]
fn um_valor_por_candidato_e_nome_estavel() {
    for l in LOTES.iter().filter(|l| drs_so(l)) {
        for c in l.candidatos {
            let s = c.settings_drs();
            assert!(candidatos::ajustes_windows(c.nome).is_empty());
            if COMBINADOS.contains(&c.nome) {
                // Combinado: `drs-<id1>-<id2>`, cada um com valor fixo no perfil base.
                assert_eq!(s.len(), 2, "{}", c.nome);
                let ids: Vec<String> = s.iter().map(|(id, _, _)| format!("{id:08x}")).collect();
                assert_eq!(c.nome, format!("drs-{}", ids.join("-")));
                assert!(s.iter().all(|(_, v, teste)| v.is_some() && !teste));
                assert_eq!(c.cenario, Cenario::Livre);
                continue;
            }
            assert_eq!(s.len(), 1, "{}: um valor por candidato", c.nome);
            let (id, valor, teste) = s[0];
            let valor = valor.expect("valor fixo, nunca o padrão");
            let mut esperado = format!("drs-{id:08x}-{valor:x}");
            if teste {
                esperado.push_str("-jogo");
            }
            assert_eq!(c.nome, esperado);
            // Perfil de teste ⇔ cenário `jogo`.
            assert_eq!(teste, c.cenario == Cenario::Jogo, "{}", c.nome);
        }
    }
}

#[test]
fn candidato_combinado_grava_as_duas_settings() {
    let c = candidatos::candidato("drs-000c0584-000c0585").expect("combinado");
    assert_eq!(
        c.settings_drs(),
        [
            (0x000C_0584, Some(0x3729_9934), false),
            (0x000C_0585, Some(0x18), false),
        ]
    );
    // O 0x000C0584 sozinho continua no lote 5.
    assert!(
        lote_por_nome("lote-5")
            .unwrap()
            .iter()
            .any(|c| c.nome == "drs-000c0584-37299934")
    );
    assert!(
        lote_por_nome("lote-8")
            .unwrap()
            .iter()
            .any(|x| x.nome == c.nome)
    );
}

#[test]
fn ids_e_valores_batem_com_o_registro() {
    let mut valores_por_id: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    // Lotes pendentes de cada ID, pelos candidatos (`lote-8`, `lote-r`…).
    let mut lotes_por_id: BTreeMap<u32, BTreeSet<&str>> = BTreeMap::new();
    for l in LOTES.iter().filter(|l| drs_so(l)) {
        for c in l.candidatos {
            for (id, valor, _) in c.settings_drs() {
                let valor = valor.unwrap();
                valores_por_id.entry(id).or_default().insert(valor);
                let (valores, desfecho, referencia) =
                    linha(id).unwrap_or_else(|| panic!("0x{id:08X} fora do registro"));
                // O valor é citado por fonte, e não é o padrão nem o valor da base.
                let citado = valores
                    .split("<br>")
                    .find(|v| v.starts_with(&format!("0x{valor:08X} ")))
                    .unwrap_or_else(|| panic!("{}: 0x{valor:08X} não é citado", c.nome));
                assert!(
                    !citado.contains("[padrão]") && !citado.contains("[base]"),
                    "{}: {citado}",
                    c.nome
                );
                let pendentes = lotes_pendentes(&desfecho);
                if l.medido {
                    // Medido: o ID não está pendente neste lote, e a linha registra o candidato.
                    assert!(!pendentes.iter().any(|x| x == l.nome), "{}", c.nome);
                    assert!(!desfecho.starts_with("triagem:"), "{}: {desfecho}", c.nome);
                    assert!(
                        referencia.contains(&format!("`{}`", c.nome)),
                        "{}: a linha não registra a medição",
                        c.nome
                    );
                } else {
                    assert!(
                        pendentes.iter().any(|x| x == l.nome),
                        "{}: desfecho “{desfecho}”, esperado pendente no {}",
                        c.nome,
                        l.nome
                    );
                    lotes_por_id.entry(id).or_default().insert(l.nome);
                }
            }
        }
    }
    // No máximo 3 valores por ID (§7.E), contando os já medidos.
    for (id, v) in &valores_por_id {
        assert!(v.len() <= 3, "0x{id:08X}: {} valores", v.len());
    }
    // Toda linha pendente do registro tem candidato em cada lote que cita.
    for l in REGISTRO.lines().filter(|l| l.starts_with("| `0x")) {
        let c = celulas(l);
        let pendentes = lotes_pendentes(&c[6]);
        if pendentes.is_empty() {
            assert!(
                !c[6].starts_with("pendente"),
                "desfecho mal formado: {}",
                c[6]
            );
            continue;
        }
        let id = u32::from_str_radix(c[0].trim_matches('`').trim_start_matches("0x"), 16).unwrap();
        let esperado: BTreeSet<&str> = pendentes.iter().map(String::as_str).collect();
        assert_eq!(
            lotes_por_id.get(&id),
            Some(&esperado),
            "0x{id:08X} pendente sem candidato em {}",
            c[6]
        );
    }
    // E nenhuma linha ficou em triagem.
    assert!(
        REGISTRO
            .lines()
            .filter(|l| l.starts_with("| `0x"))
            .all(|l| !celulas(l)[6].starts_with("triagem:"))
    );
}

#[test]
fn desfecho_pendente_pelo_nome_do_lote() {
    assert_eq!(lotes_pendentes("pendente (lote 8)"), ["lote-8"]);
    assert_eq!(lotes_pendentes("pendente (lote r)"), ["lote-r"]);
    assert_eq!(
        lotes_pendentes("pendente (lotes 5 e 8)"),
        ["lote-5", "lote-8"]
    );
    assert_eq!(
        lotes_pendentes("pendente (lotes 5, 8 e r2)"),
        ["lote-5", "lote-8", "lote-r2"]
    );
    assert!(lotes_pendentes("medida: SemEfeito — lote 1").is_empty());
    assert!(lotes_pendentes("descartada: F13").is_empty());
    // Todo lote citado existe.
    for l in REGISTRO.lines().filter(|l| l.starts_with("| `0x")) {
        for n in lotes_pendentes(&celulas(l)[6]) {
            assert!(lote_por_nome(&n).is_some(), "{n}");
        }
    }
}

#[test]
fn lotes_medidos_e_saidas_da_auditoria() {
    let medidos: Vec<&str> = LOTES.iter().filter(|l| l.medido).map(|l| l.nome).collect();
    assert_eq!(
        medidos,
        [
            "lote-1", "lote-2", "lote-3", "lote-4", "lote-5", "lote-6", "lote-7", "lote-8"
        ]
    );
    // Os lotes extras e o do Windows ficam definidos e sem medir (ciclo de 04/12 fechado).
    let pendentes: Vec<&str> = LOTES.iter().filter(|l| !l.medido).map(|l| l.nome).collect();
    assert_eq!(pendentes, ["lote-r", "lote-r2", "lote-w1"]);
    // Saíram dos lotes 5 e 7 (auditoria E1) e não voltam a nenhum lote.
    for nome in [
        "drs-00ead189-0",
        "drs-00ead189-3",
        "drs-005d35de-2",
        "drs-00e942fe-1",
    ] {
        assert!(candidatos::candidato(nome).is_none(), "{nome}");
    }
    for (id, desfecho) in [
        (0x00EA_D189, "descartada: F12"),
        (0x005D_35DE, "descartada: F12"),
        (0x00E9_42FE, "descartada: F9"),
        (0x20D6_90F8, "medida: SemEfeito (0x0); 0x1 descartada: F6"),
    ] {
        let (_, d, _) = linha(id).unwrap();
        assert_eq!(d.split(" — ").next(), Some(desfecho), "0x{id:08X}");
    }
    let (_, xqm, _) = linha(0x1011_5C8D).unwrap();
    assert!(xqm.starts_with("medida: Consultar → não promovida (decisão do líder"));
}

#[test]
fn energia_e_clock_so_por_jogo_em_lote_proprio() {
    for l in LOTES {
        let jogo = l
            .candidatos
            .iter()
            .filter(|c| c.cenario == Cenario::Jogo)
            .count();
        // Lote por jogo é só por jogo (F7), e todo candidato de energia é por jogo.
        assert!(jogo == 0 || jogo == l.candidatos.len(), "{}", l.nome);
        for c in l.candidatos {
            if c.energia {
                assert_eq!(c.cenario, Cenario::Jogo, "{}: energia só por jogo", c.nome);
            }
        }
    }
    let f7 = lote_por_nome("lote-3").unwrap();
    assert!(f7.iter().all(|c| c.energia && c.cenario == Cenario::Jogo));
}

#[test]
fn apis_restritas_pela_fonte() {
    assert!(candidatos::vale_para("drs-0005f512-53855200", "dx11"));
    assert!(!candidatos::vale_para("drs-0005f512-53855200", "dx12"));
    for c in lote_por_nome("lote-2").unwrap() {
        assert!(candidatos::vale_para(c.nome, "vulkan"));
        assert!(!candidatos::vale_para(c.nome, "dx11"));
        assert!(!candidatos::vale_para(c.nome, "dx12"));
    }
    assert!(candidatos::vale_para("drs-001abc0f-40000000", "dx12"));
    assert!(!candidatos::vale_para("drs-001abc0f-40000000", "vulkan"));
    assert!(candidatos::vale_para("drs-000bc863-1", "vulkan"));
    // Lote 8, lote r e lote r2.
    for (nome, api) in [
        ("drs-00110999-1000", "dx11"),
        ("drs-00035aed-1", "dx12"),
        ("drs-0005f512-89624578", "dx11"),
        ("drs-208845ac-2", "vulkan"),
        ("drs-20c0def0-2", "vulkan"),
        ("drs-0049c741-8", "dx12"),
        ("drs-00132a94-1", "dx12"),
        ("drs-00acfcc0-1", "dx12"),
    ] {
        for outra in ["dx11", "dx12", "vulkan"] {
            assert_eq!(
                candidatos::vale_para(nome, outra),
                outra == api,
                "{nome} {outra}"
            );
        }
    }
    for nome in [
        "drs-00987251-4",
        "drs-00f4889b-2",
        "drs-00c63a79-1",
        "drs-000c0584-000c0585",
    ] {
        assert!(
            ["dx11", "dx12", "vulkan"]
                .iter()
                .all(|a| candidatos::vale_para(nome, a))
        );
    }
    // D3D só (DX11 e DX12), do lote r2.
    for nome in ["drs-0092d8ba-2", "drs-00313536-1000"] {
        assert!(candidatos::vale_para(nome, "dx11"), "{nome}");
        assert!(candidatos::vale_para(nome, "dx12"), "{nome}");
        assert!(!candidatos::vale_para(nome, "vulkan"), "{nome}");
    }
}

#[test]
fn lote_do_windows_win32_priority_separation() {
    let w = lote_por_nome("lote-w1").unwrap();
    let nomes: Vec<&str> = w.iter().map(|c| c.nome).collect();
    assert_eq!(nomes, ["win32ps-16", "win32ps-28"]);
    for (c, dado) in w.iter().zip([0x16, 0x28]) {
        assert_eq!(c.cenario, Cenario::Livre);
        assert!(!c.energia && c.settings_drs().is_empty());
        let a = candidatos::ajustes_windows(c.nome);
        assert_eq!(
            a,
            [candidatos::AjusteWindows {
                raiz: "HKLM",
                chave: r"SYSTEM\CurrentControlSet\Control\PriorityControl",
                valor: "Win32PrioritySeparation",
                item: None,
                dado,
                por_exe: false,
            }]
        );
    }
}

#[test]
fn lote_pelo_nome() {
    assert_eq!(lote_por_nome("lote-1").map(<[_]>::len), Some(LOTE_1.len()));
    assert_eq!(lote_por_nome("LOTE_7").map(<[_]>::len), Some(LOTE_7.len()));
    assert_eq!(lote_por_nome("lote-8").map(<[_]>::len), Some(4));
    assert_eq!(lote_por_nome("LOTE_R").map(<[_]>::len), Some(6));
    assert_eq!(lote_por_nome("lote-r2").map(<[_]>::len), Some(7));
    assert_eq!(
        lote_por_nome("LOTE_R2").map(<[_]>::len),
        Some(LOTE_R2.len())
    );
    assert_eq!(lote_por_nome("LOTE_W1").map(<[_]>::len), Some(2));
    assert!(lote_por_nome("lote-99").is_none());
    assert!(lote_por_nome("sem-sync").is_none());
}
