//! Estado do app num arquivo só (`%ProgramData%\nv-tuner\nv-tuner.json`):
//! ligado ou desligado, preferências, valor original de cada ajuste que o app
//! gravou (para o Desfazer), perfis que o app criou no driver, a tela, os
//! ajustes do Windows e os de energia, boot e paginação antes do app.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use nvt_drs::{ProfileRef, SettingValue};
use serde::{Deserialize, Serialize};

use crate::motor::ambiente::OriginalAmbiente;
use crate::motor::sistema::OriginalSistema;
use crate::motor::tela::OriginalTela;
use crate::nucleo::Preferences;

/// Formato atual do arquivo.
pub const FORMATO: u32 = 1;

/// Valor de (perfil, setting) antes de o app gravar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Original {
    pub perfil: ProfileRef,
    pub id: u32,
    /// Valor gravado no próprio perfil; `None` = não estava gravado (herdado,
    /// padrão do driver ou predefinido pela NVIDIA).
    pub valor: Option<SettingValue>,
}

/// Estado persistido.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estado {
    pub formato: u32,
    /// Desligado = o app não grava nada (depois do Desfazer tudo).
    pub ligado: bool,
    pub preferencias: Preferences,
    pub originais: Vec<Original>,
    pub perfis_criados: Vec<String>,
    /// Taxa de atualização e faixa dinâmica antes do app (ausente nas
    /// versões anteriores).
    #[serde(default)]
    pub tela: Option<OriginalTela>,
    /// Ajustes do Windows antes do app (ausente nas versões anteriores).
    #[serde(default)]
    pub sistema: Vec<OriginalSistema>,
    /// Energia, boot e arquivo de paginação antes do app (ausente nas versões
    /// anteriores).
    #[serde(default)]
    pub ambiente: Vec<OriginalAmbiente>,
}

impl Default for Estado {
    fn default() -> Self {
        Self {
            formato: FORMATO,
            ligado: true,
            preferencias: Preferences::default(),
            originais: Vec::new(),
            perfis_criados: Vec::new(),
            tela: None,
            sistema: Vec::new(),
            ambiente: Vec::new(),
        }
    }
}

/// Mesmo perfil (o DRS não diferencia maiúsculas nos nomes).
pub fn mesmo_perfil(a: &ProfileRef, b: &ProfileRef) -> bool {
    match (a, b) {
        (ProfileRef::Base, ProfileRef::Base) => true,
        (ProfileRef::Named(x), ProfileRef::Named(y)) => x.eq_ignore_ascii_case(y),
        _ => false,
    }
}

impl Estado {
    /// Original de (perfil, id), se o app já gravou ali.
    pub fn original(&self, perfil: &ProfileRef, id: u32) -> Option<&Original> {
        self.originais
            .iter()
            .find(|o| o.id == id && mesmo_perfil(&o.perfil, perfil))
    }

    /// O perfil foi criado pelo app.
    pub fn criado_pelo_app(&self, nome: &str) -> bool {
        self.perfis_criados
            .iter()
            .any(|p| p.eq_ignore_ascii_case(nome))
    }

    /// Lê o arquivo. Ausente = estado novo. Ilegível: o arquivo é guardado
    /// como `.invalido` e o app volta **desligado**, para não tomar os valores
    /// dele mesmo como originais; o texto do erro vai junto.
    pub fn carregar(caminho: &Path) -> (Self, Option<String>) {
        let bytes = match fs::read(caminho) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::desligado(), Some(format!("estado ilegível: {e}"))),
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(e) if e.formato == FORMATO => (e, None),
            Ok(e) => (
                Self::desligado(),
                Some(format!("formato de estado {} desconhecido", e.formato)),
            ),
            Err(e) => {
                let _ = fs::rename(caminho, caminho.with_extension("json.invalido"));
                (Self::desligado(), Some(format!("estado ilegível: {e}")))
            }
        }
    }

    fn desligado() -> Self {
        Self {
            ligado: false,
            ..Self::default()
        }
    }

    /// Grava de forma atômica: arquivo temporário novo (nunca segue um atalho
    /// já existente) e troca pelo definitivo.
    pub fn salvar(&self, caminho: &Path) -> Result<(), String> {
        if let Some(pasta) = caminho.parent() {
            fs::create_dir_all(pasta).map_err(|e| format!("pasta de dados: {e}"))?;
        }
        let tmp = caminho.with_extension("json.tmp");
        let _ = fs::remove_file(&tmp);
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let gravar = || -> std::io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            f.write_all(&json)?;
            f.sync_all()
        };
        gravar().map_err(|e| format!("gravar estado: {e}"))?;
        fs::rename(&tmp, caminho).map_err(|e| format!("gravar estado: {e}"))
    }
}

/// Pasta de dados: `%ProgramData%\nv-tuner`.
pub fn pasta_dados() -> PathBuf {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(base).join("nv-tuner")
}

/// Caminho do estado. O nome é outro que o `estado.json` das versões com
/// serviço: o estado antigo não é lido (corte limpo).
pub fn caminho_estado() -> PathBuf {
    pasta_dados().join("nv-tuner.json")
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Pasta temporária de um teste, apagada no fim, também quando ele falha.
    struct Pasta(PathBuf);

    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pasta() -> Pasta {
        let p = std::env::temp_dir().join(format!(
            "nvt-estado-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Pasta(p)
    }

    #[test]
    fn ida_e_volta() {
        let p = pasta();
        let c = p.0.join("estado.json");
        let mut e = Estado::default();
        e.originais.push(Original {
            perfil: ProfileRef::Named("Jogo".into()),
            id: 7,
            valor: Some(SettingValue::Dword(3)),
        });
        e.salvar(&c).unwrap();
        e.salvar(&c).unwrap();
        assert_eq!(Estado::carregar(&c), (e, None));
    }

    #[test]
    fn estado_da_versao_anterior_carrega() {
        // nv-tuner.json antigo: sem `sistema`, com as preferências que já
        // saíram (`qualidade`, `sincronismo`) e um original gravado.
        let p = pasta();
        let c = p.0.join("antigo.json");
        fs::write(
            &c,
            r#"{"formato":1,"ligado":true,"preferencias":{"sincronismo":"GSync","qualidade":"Equilibrado","limite_fps":141},"originais":[{"perfil":{"tipo":"Named","nome":"X"},"id":7,"valor":{"tipo":"Dword","valor":3}}],"perfis_criados":["X"],"tela":null}"#,
        )
        .unwrap();
        let (e, erro) = Estado::carregar(&c);
        assert!(erro.is_none());
        assert!(e.ligado && e.sistema.is_empty() && e.ambiente.is_empty());
        assert_eq!(e.preferencias.limite_fps, Some(141));
        // Sem o original, o Desfazer tudo não teria o que restaurar.
        assert_eq!(
            e.originais,
            [Original {
                perfil: ProfileRef::Named("X".into()),
                id: 7,
                valor: Some(SettingValue::Dword(3)),
            }]
        );
        assert_eq!(e.perfis_criados, ["X"]);
    }

    #[test]
    fn ilegivel_volta_desligado_e_guarda_o_arquivo() {
        let p = pasta();
        let c = p.0.join("estado.json");
        fs::write(&c, b"{lixo").unwrap();
        let (e, erro) = Estado::carregar(&c);
        assert!(!e.ligado && erro.is_some());
        assert!(p.0.join("estado.json.invalido").exists());
    }
}
