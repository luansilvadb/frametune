//! `nvt-service mapa` de fora: não grava nada e a saída redirecionada é UTF-8.
//! Sempre num pipe que não existe: nunca fala com o serviço instalado.

use std::path::{Path, PathBuf};
use std::process::Command;

struct DirTemp(PathBuf);

impl DirTemp {
    fn novo(nome: &str) -> Self {
        let p = std::env::temp_dir().join(format!("nvt-mapa-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for DirTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Roda com a pasta atual e todas as pastas de dados apontando para `dir`.
fn mapa(dir: &Path, args: &[&str]) -> (Option<i32>, Vec<u8>, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_nvt-service"));
    for var in ["ProgramData", "LOCALAPPDATA", "APPDATA", "TEMP", "TMP"] {
        c.env(var, dir);
    }
    let pipe = format!("nvt-mapa-ninguem-{}", std::process::id());
    let s = c
        .args(["--pipe", &pipe])
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let erro = String::from_utf8_lossy(&s.stderr).into_owned();
    (s.status.code(), s.stdout, erro)
}

#[test]
fn nada_e_gravado_e_a_saida_e_utf8() {
    let dir = DirTemp::novo("vazia");
    let inexistente = dir.0.join("estado");
    let inexistente = inexistente.to_str().unwrap();
    for args in [
        &["mapa"][..],
        &["mapa", "--tudo"],
        &["mapa", "--detalhe", "F-DRV-01"],
        &["mapa", "--json"],
        &["mapa", "--neste-pc"],
        &["mapa", "--sem-servico"],
        &["mapa", "--busca", "sessão"],
        &["--somente-leitura", "mapa"],
        &["--detalhado", "--estado-dir", inexistente, "mapa"],
    ] {
        let (codigo, saida, erro) = mapa(&dir.0, args);
        assert_eq!(codigo, Some(0), "{args:?}: {erro}");
        assert_eq!(erro, "", "{args:?}");
        let texto = String::from_utf8(saida).unwrap();
        assert!(texto.contains('ã'), "{args:?}");
        let criados: Vec<_> = std::fs::read_dir(&dir.0).unwrap().collect();
        assert!(criados.is_empty(), "{args:?}: {criados:?}");
    }
}

#[test]
fn id_desconhecido_sai_com_erro() {
    let dir = DirTemp::novo("erro");
    let (codigo, saida, erro) = mapa(&dir.0, &["mapa", "--detalhe", "F-XXX-00"]);
    assert_eq!(codigo, Some(2));
    assert!(saida.is_empty());
    assert!(erro.contains("não há funcionalidade F-XXX-00"), "{erro}");
}
