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

/// Linha do registro do ID: (valores citáveis, desfecho).
fn linha(id: u32) -> Option<(String, String)> {
    let prefixo = format!("| `0x{id:08X}` |");
    REGISTRO.lines().find(|l| l.starts_with(&prefixo)).map(|l| {
        let c = celulas(l);
        (c[5].clone(), c[6].clone())
    })
}

/// Número do lote DRS (`lote-4` → 4); `None` no lote do Windows.
fn numero(lote: &str) -> Option<u32> {
    lote.strip_prefix("lote-")?.parse().ok()
}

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
    for l in LOTES.iter().filter(|l| numero(l.nome).is_some()) {
        for c in l.candidatos {
            let s = c.settings_drs();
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
            assert!(candidatos::ajustes_windows(c.nome).is_empty());
        }
    }
}

#[test]
fn ids_e_valores_batem_com_o_registro() {
    let mut por_id: BTreeMap<u32, (u32, BTreeSet<u32>)> = BTreeMap::new();
    for l in LOTES {
        let Some(n) = numero(l.nome) else { continue };
        for c in l.candidatos {
            let (id, valor, _) = c.settings_drs()[0];
            let valor = valor.unwrap();
            let e = por_id.entry(id).or_insert((n, BTreeSet::new()));
            assert_eq!(e.0, n, "0x{id:08X} em dois lotes");
            e.1.insert(valor);
            let (valores, desfecho) =
                linha(id).unwrap_or_else(|| panic!("0x{id:08X} fora do registro"));
            assert_eq!(desfecho, format!("pendente (lote {n})"), "{}", c.nome);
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
        }
    }
    // No máximo 3 valores por ID (§7.E).
    for (id, (_, v)) in &por_id {
        assert!(v.len() <= 3, "0x{id:08X}: {} valores", v.len());
    }
    // Toda linha pendente do registro tem candidato no lote certo.
    for l in REGISTRO.lines().filter(|l| l.starts_with("| `0x")) {
        let c = celulas(l);
        let Some(n) = c[6].strip_prefix("pendente (lote ") else {
            continue;
        };
        let n: u32 = n.trim_end_matches(')').parse().unwrap();
        let id = u32::from_str_radix(c[0].trim_matches('`').trim_start_matches("0x"), 16).unwrap();
        assert_eq!(
            por_id.get(&id).map(|x| x.0),
            Some(n),
            "0x{id:08X} pendente sem candidato no lote {n}"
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
    assert_eq!(lote_por_nome("LOTE_W1").map(<[_]>::len), Some(2));
    assert!(lote_por_nome("lote-99").is_none());
    assert!(lote_por_nome("sem-sync").is_none());
}
