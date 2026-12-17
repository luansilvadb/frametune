//! Atualização ao abrir o app: consulta o manifesto da release Latest no
//! GitHub, baixa o MSI, confere tamanho e SHA-256 e chama o `msiexec` por uma
//! cópia de espera do executável (ver [`abrir`]). A confiança na origem vem do
//! HTTPS, da lista de hosts permitidos e da conta do GitHub.
//! Nada roda em segundo plano.

pub mod abrir;
pub(crate) mod http;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nvt_atualizacao::{
    LIMITE_MANIFESTO, LIMITE_MSI, Manifesto, Versao, ler_manifesto, nome_msi, politica_url,
    sha256_hex, url_manifesto,
};

use http::{ErroRede, Rede};

/// Versão deste executável.
pub fn versao_instalada() -> Versao {
    env!("CARGO_PKG_VERSION")
        .parse()
        .expect("versão do Cargo.toml válida")
}

fn cliente() -> Result<impl Rede, String> {
    http::Cliente::nova(Arc::new(AtomicBool::new(false))).map_err(|e| e.to_string())
}

/// Versão nova publicada, se houver.
pub fn verificar() -> Result<Option<Manifesto>, String> {
    let rede = cliente()?;
    verificar_com(&rede, versao_instalada())
}

fn verificar_com(rede: &impl Rede, instalada: Versao) -> Result<Option<Manifesto>, String> {
    let url = politica_url(&url_manifesto()).map_err(|e| format!("URL recusada: {e:?}"))?;
    let manifesto = match rede.obter(&url, LIMITE_MANIFESTO as u64) {
        Ok(r) => r.corpo,
        // Nenhuma release com atualizador ainda.
        Err(ErroRede::NaoEncontrado) => return Ok(None),
        Err(e) => return Err(format!("consulta da versão: {e}")),
    };
    let m = ler_manifesto(&manifesto).map_err(|e| e.to_string())?;
    Ok((m.versao > instalada).then_some(m))
}

/// Pasta dos downloads.
fn pasta() -> PathBuf {
    crate::motor::estado::pasta_dados().join("atualizacao")
}

/// Baixa e confere o MSI e inicia a instalação. Quem chama deve fechar o
/// app logo depois, para o instalador poder trocar o executável.
///
/// O `msiexec` é chamado por uma cópia deste executável na pasta dos
/// downloads (fora da pasta do programa, para não segurar o arquivo), que
/// espera o fim e reabre esta versão se a instalação falhar ou for cancelada.
pub fn instalar(m: &Manifesto) -> Result<(), String> {
    let rede = cliente()?;
    let pasta = pasta();
    let msi = baixar(&rede, m, &pasta)?;
    let exe = std::env::current_exe().map_err(|e| format!("executável atual: {e}"))?;
    let espera = abrir::caminho_espera(&pasta);
    fs::copy(&exe, &espera).map_err(|e| format!("cópia de espera: {e}"))?;
    std::process::Command::new(&espera)
        .arg("--instalar")
        .arg(&msi)
        .arg(&exe)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("iniciar o instalador: {e}"))
}

/// Modo `--instalar` da cópia de espera.
pub fn instalar_e_esperar(msi: &Path, exe: &Path) -> Result<(), String> {
    abrir::instalar_e_esperar(msi, exe, &pasta())
}

fn baixar(rede: &impl Rede, m: &Manifesto, pasta: &Path) -> Result<PathBuf, String> {
    let erro = |e: std::io::Error| format!("pasta de download: {e}");
    let _ = fs::remove_dir_all(pasta);
    fs::create_dir_all(pasta).map_err(erro)?;
    let destino = pasta.join(nome_msi(m.versao));
    let mut arquivo = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destino)
        .map_err(erro)?;
    let url = politica_url(&m.url_msi()).map_err(|e| format!("URL recusada: {e:?}"))?;
    let n = rede
        .baixar(&url, m.tamanho.min(LIMITE_MSI), &mut arquivo)
        .map_err(|e| format!("download: {e}"))?;
    arquivo.flush().map_err(erro)?;
    drop(arquivo);
    let bytes = fs::read(&destino).map_err(erro)?;
    if n != m.tamanho || bytes.len() as u64 != m.tamanho || sha256_hex(&bytes) != m.sha256 {
        let _ = fs::remove_file(&destino);
        return Err("o arquivo baixado não confere com o manifesto".into());
    }
    Ok(destino)
}

#[cfg(test)]
mod testes {
    use std::io;

    use nvt_atualizacao::gerar_manifesto_json;

    use super::http::{Cliente, FonteFalsa, RespostaBruta};
    use super::*;

    fn resp(status: u16, corpo: &[u8]) -> RespostaBruta<io::Cursor<Vec<u8>>> {
        RespostaBruta {
            status,
            location: None,
            content_length: Some(corpo.len() as u64),
            retry_after: None,
            ratelimit_reset: None,
            corpo: io::Cursor::new(corpo.to_vec()),
        }
    }

    fn rede(r: Vec<RespostaBruta<io::Cursor<Vec<u8>>>>) -> Cliente<FonteFalsa> {
        Cliente::com_transporte(FonteFalsa::nova(r), Arc::new(AtomicBool::new(false)))
    }

    #[test]
    fn manifesto_malformado_e_recusado() {
        let r = rede(vec![resp(200, b"{}")]);
        let e = verificar_com(&r, versao_instalada()).unwrap_err();
        assert!(e.starts_with("manifesto malformado"), "{e}");
    }

    /// Só o manifesto está na fila da rede falsa: um segundo pedido (a
    /// assinatura, por exemplo) falharia com status 599.
    #[test]
    fn versao_maior_e_aceita_so_com_o_manifesto() {
        let nova: Versao = "1.2.4".parse().unwrap();
        let json = gerar_manifesto_json(nova, 9, &"0".repeat(64));
        let r = rede(vec![resp(200, json.as_bytes())]);
        let m = verificar_com(&r, "1.2.3".parse().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(m.versao, nova);
    }

    #[test]
    fn versao_igual_ou_menor_nao_atualiza() {
        for publicada in ["1.2.3", "1.2.2"] {
            let json = gerar_manifesto_json(publicada.parse().unwrap(), 9, &"0".repeat(64));
            let r = rede(vec![resp(200, json.as_bytes())]);
            assert_eq!(
                verificar_com(&r, "1.2.3".parse().unwrap()),
                Ok(None),
                "{publicada}"
            );
        }
    }

    #[test]
    fn msi_que_nao_confere_e_apagado() {
        let pasta = std::env::temp_dir().join(format!("nvt-atualizacao-{}", std::process::id()));
        let corpo = b"msi falso";
        let m = Manifesto {
            versao: "9.9.9".parse().unwrap(),
            msi: nome_msi("9.9.9".parse().unwrap()),
            tamanho: corpo.len() as u64,
            sha256: "0".repeat(64),
        };
        let r = rede(vec![resp(200, corpo)]);
        assert!(baixar(&r, &m, &pasta).is_err());
        assert!(!pasta.join(&m.msi).exists());

        let m = Manifesto {
            sha256: sha256_hex(corpo),
            ..m
        };
        let r = rede(vec![resp(200, corpo)]);
        let msi = baixar(&r, &m, &pasta).unwrap();
        assert_eq!(fs::read(msi).unwrap(), corpo);
        let _ = fs::remove_dir_all(&pasta);
    }
}
