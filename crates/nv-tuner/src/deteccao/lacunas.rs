//! O que a varredura não conseguiu ler e pode esconder um jogo.
//!
//! Para o app, um manifesto ilegível é só um jogo a menos na lista. Para quem
//! precisa saber se um jogo **não** está instalado (a trava de anticheat do
//! laboratório), é "não sei". Os varredores seguem como antes e anotam aqui.

use std::fmt::Display;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

/// Anotações de uma varredura (compartilhadas entre os varredores).
#[derive(Debug, Default)]
pub struct Lacunas(Mutex<Vec<String>>);

impl Lacunas {
    pub fn anotar(&self, onde: impl Display, erro: impl Display) {
        let nota = format!("{onde}: {erro}");
        let mut v = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !v.contains(&nota) {
            v.push(nota);
        }
    }

    /// O valor lido. `None` = não existe (não é lacuna) ou não deu para ler.
    pub fn ler<T>(&self, onde: impl Display, r: io::Result<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => {
                self.anotar(onde, e);
                None
            }
        }
    }

    /// A pasta de um jogo registrado existe? Sumida com a unidade no lugar é
    /// desinstalação incompleta; sem a unidade, não dá para saber.
    pub fn pasta_existe(&self, pasta: &Path) -> bool {
        match std::fs::metadata(pasta) {
            Ok(m) => m.is_dir(),
            Err(e) => {
                let unidade = pasta.ancestors().last().is_some_and(Path::is_dir);
                if !(unidade && e.kind() == ErrorKind::NotFound) {
                    self.anotar(pasta.display(), e);
                }
                false
            }
        }
    }

    pub fn tomar(self) -> Vec<String> {
        self.0.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod testes {
    use std::path::PathBuf;

    use super::Lacunas;
    use crate::deteccao::launchers::{epic, riot, steam, xbox};

    fn unidade_ausente() -> PathBuf {
        ('A'..='Z')
            .map(|l| PathBuf::from(format!(r"{l}:\")))
            .find(|p| !p.exists())
            .expect("todas as letras de unidade em uso")
    }

    /// O app continua com a mesma lista de jogos; cada leitura que falhou
    /// deixa uma anotação.
    #[test]
    fn leitura_que_falha_nao_vira_sem_jogo() {
        let raiz = std::env::temp_dir().join(format!("nvt-lacunas-{}", std::process::id()));
        let gravar = |nome: &str, conteudo: &[u8]| {
            let p = raiz.join(nome);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, conteudo).unwrap();
        };
        // (jogos achados, anotações) de cada varredor.
        let conferir = |varrer: &dyn Fn(&Lacunas) -> usize, jogos: usize, notas: &[&str]| {
            let l = Lacunas::default();
            assert_eq!(varrer(&l), jogos);
            let v = l.tomar();
            assert_eq!(v.len(), notas.len(), "{v:?}");
            for n in notas {
                assert!(v.iter().any(|v| v.contains(n)), "{n}: {v:?}");
            }
        };

        let fora = unidade_ausente().join("SteamLibrary");
        let libs = format!(
            r#""libraryfolders" {{ "0" {{ "path" "{}" }} }}"#,
            fora.to_string_lossy().replace('\\', r"\\")
        );
        gravar(r"steam\steamapps\libraryfolders.vdf", libs.as_bytes());
        let manifesto = |id: u32, estado: &str| {
            let src = format!(
                r#""AppState" {{ "appid" "{id}" "name" "J{id}" "installdir" "j" {estado} }}"#
            );
            gravar(
                &format!(r"steam\steamapps\appmanifest_{id}.acf"),
                src.as_bytes(),
            );
        };
        manifesto(1, r#""StateFlags" "4""#);
        manifesto(2, r#""StateFlags" "1026""#);
        manifesto(3, "");
        let varrer = |l: &Lacunas| steam::varrer_raiz(&raiz.join("steam"), l).unwrap().len();
        conferir(
            &varrer,
            1,
            &["SteamLibrary", "appmanifest_2", "appmanifest_3"],
        );

        gravar(
            r"epic\bom.item",
            br#"{"DisplayName": "B", "InstallLocation": "C:/B"}"#,
        );
        gravar(r"epic\cortado.item", br#"{"DisplayName": "C", "Inst"#);
        gravar(r"epic\sem_pasta.item", br#"{"DisplayName": "S"}"#);
        let varrer = |l: &Lacunas| epic::varrer_dir(&raiz.join("epic"), l).unwrap().len();
        conferir(&varrer, 1, &["cortado", "sem_pasta"]);
        let varrer = |l: &Lacunas| epic::varrer_dir(&raiz.join("nada"), l).unwrap().len();
        conferir(&varrer, 0, &[]);

        gravar(
            r"riot\Metadata\valorant.live\valorant.live.product_settings.yaml",
            b"\xff",
        );
        let varrer = |l: &Lacunas| riot::varrer_dir(&raiz.join("riot"), l).unwrap().len();
        conferir(&varrer, 0, &["valorant.live"]);

        // Arquivo no lugar da pasta: a listagem falha.
        gravar("XboxGames", b"");
        let varrer = |l: &Lacunas| xbox::varrer_dir(&raiz.join("XboxGames"), l).len();
        conferir(&varrer, 0, &["XboxGames"]);

        // Pasta de jogo registrado: apagada não é lacuna; sem a unidade, é.
        let varrer = |l: &Lacunas| usize::from(l.pasta_existe(&raiz.join("apagado")));
        conferir(&varrer, 0, &[]);
        conferir(
            &|l| usize::from(l.pasta_existe(&fora)),
            0,
            &["SteamLibrary"],
        );
        std::fs::remove_dir_all(&raiz).unwrap();
    }
}
