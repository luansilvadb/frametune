//! O executável de ponta a ponta. `abre_e_sai` abre janela e usa a GPU e
//! precisa do build otimizado (em debug o Bevy não chega a 100 quadros em
//! 2 s):
//!
//! ```text
//! cargo test --release --locked --manifest-path crates/nvt-bevy/Cargo.toml --target-dir target/nvt-bevy -- --ignored
//! ```

use std::path::PathBuf;
use std::process::{Command, Output};

fn nvt_bevy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nvt-bevy"))
        .args(args)
        .output()
        .expect("nvt-bevy roda")
}

/// Inteiro do campo `nome` da linha JSON do resumo.
fn inteiro(linha: &str, nome: &str) -> i64 {
    let chave = format!("\"{nome}\":");
    let resto = &linha[linha.find(&chave).unwrap_or_else(|| panic!("sem {nome}")) + chave.len()..];
    let fim = resto
        .find(|c: char| c != '-' && !c.is_ascii_digit())
        .unwrap_or(resto.len());
    resto[..fim]
        .parse()
        .unwrap_or_else(|_| panic!("{nome} não é inteiro"))
}

#[test]
fn opcao_invalida_sai_com_2() {
    for args in [&["--api", "dx11"][..], &["--latencia", "3"], &["--legado"]] {
        let saida = nvt_bevy(args);
        assert_eq!(saida.status.code(), Some(2), "{args:?}");
        assert!(saida.stdout.is_empty());
        assert!(String::from_utf8_lossy(&saida.stderr).starts_with("erro: "));
    }
}

#[test]
#[ignore = "abre janela e usa a GPU"]
fn abre_e_sai() {
    let pasta = std::env::temp_dir().join(format!("nvt-bevy-teste-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    for api in ["dx12", "vulkan"] {
        let arquivo: PathBuf = pasta.join(format!("{api}.quadros"));
        let caminho = arquivo.to_str().unwrap();
        let saida = nvt_bevy(&["--api", api, "--segundos", "2", "--quadros", caminho]);
        assert!(
            saida.status.success(),
            "{api}: {}",
            String::from_utf8_lossy(&saida.stderr)
        );
        let texto = String::from_utf8(saida.stdout).unwrap();
        let linha = texto.trim_end();
        assert_eq!(linha.lines().count(), 1, "{api}: uma linha só no stdout");
        assert!(linha.starts_with(r#"{"simulador":"nvt-bevy","#), "{linha}");
        assert!(linha.contains(&format!(r#""api":"{api}""#)));
        assert!(inteiro(linha, "pid") > 0 && inteiro(linha, "qpc_freq") > 0);
        let (t0, fim) = (inteiro(linha, "qpc_t0"), inteiro(linha, "qpc_fim"));
        let quadros = nvt_cena::ler_quadros(&std::fs::read_to_string(&arquivo).unwrap()).unwrap();
        assert!(quadros.len() >= 100, "{api}: {} quadros", quadros.len());
        assert_eq!(quadros.len() as i64, inteiro(linha, "frames"));
        assert!(
            quadros
                .iter()
                .all(|&(inicio, amostra)| t0 <= inicio && inicio < fim && inicio <= amostra)
        );
        assert!(quadros.windows(2).all(|p| p[0].0 < p[1].0));
    }
    let _ = std::fs::remove_dir_all(&pasta);
}
