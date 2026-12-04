//! Ponto único de integração do `nvt-medir` com o ambiente de medição: a
//! base de toda sessão (PRD §4).
//!
//! `auto`, `checar` e `calibrar` só falam com o ambiente por [`Base`], e o
//! `decidir --aplicar` só por [`validar_regras`] e [`regras_atuais`].
//!
//! **Hoje (A3, parte 1):** a base ainda é o FrameTune instalado, ligado e
//! fechado (conferido no início e antes de cada sessão); o preparo do
//! cenário `jogo` é o de `candidatos.rs`; regras, capacidades e tela não são
//! lidas (ficam `null` no `meta.json`).
//!
//! **Parte 2 (M3-preparo, M14, M15), depois do commit do `nvt-ambiente`:**
//! muda o corpo das funções deste arquivo (mais a dependência no
//! `Cargo.toml` e os subcomandos `ambiente`, `voltar`, `estado`):
//! - [`Base::abrir`] → `nvt_ambiente::conferir_frametune` (FrameTune
//!   **desligado** e fechado), `Ambiente::abrir` (capacidades congeladas),
//!   `carregar_regras(origem)` (`--base-de`), `tela()`, `Vigilia::iniciar`;
//! - [`Base::preparar_jogo`] → `Ambiente::preparar_jogo(JogoTeste)` (saem
//!   `candidatos::preparar_jogo` e `desfazer_preparo`);
//! - [`Base::antes_da_sessao`] → `conferir_frametune` + `Ambiente::aplicar`
//!   na troca de API + `Ambiente::conferir` (impressão digital da base);
//! - [`Base::hz_agora`] / [`Base::hz_inicio`] → `tela().hz` (trava 5 de §3.4);
//! - [`Base::meta`] → `regras` (§4.9), `capacidades`, `tela`, `frametune`;
//! - [`Base::fechar`] → `Ambiente::desfazer` (regras, preparo, snapshot);
//! - [`validar_regras`] → `nvt_ambiente::regras_de_texto`;
//! - [`regras_atuais`] → `carregar_regras(Origem::Arvore)` (sha de agora).

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::PASTA;
use crate::candidatos;
use crate::sim::Simulador;

/// A base de um comando que roda sessões.
pub struct Base {
    sim: Simulador,
    pasta: PathBuf,
    frametune: Value,
}

impl Base {
    /// Abre a base no início de `auto`, `checar` e `calibrar`, antes de
    /// qualquer gravação.
    pub fn abrir(sim: Simulador) -> Result<Self, String> {
        let frametune = conferir_frametune()?;
        Ok(Self {
            sim,
            pasta: PathBuf::from(PASTA),
            frametune,
        })
    }

    /// Prepara o cenário `jogo` com o exe de teste do simulador (`exe_sim` é
    /// o simulador compilado).
    pub fn preparar_jogo(&mut self, exe_sim: &Path) -> Result<(), String> {
        candidatos::preparar_jogo(&self.pasta, exe_sim, self.sim.exe_jogo())
    }

    /// Antes de cada sessão (também as de aquecimento), na API dela.
    pub fn antes_da_sessao(&mut self, _api: &str) -> Result<(), String> {
        conferir_frametune().map(|_| ())
    }

    /// Hz do monitor no início do comando (vai para o `meta.json`).
    pub fn hz_inicio(&self) -> Option<u32> {
        None
    }

    /// Hz do monitor agora, no fim de uma sessão.
    pub fn hz_agora(&self) -> Option<u32> {
        None
    }

    /// Campos do `meta.json` que vêm do ambiente. Parte 2: `regras` =
    /// `{origem, sha_settings, sha_base, commit, limpo}`, `capacidades`,
    /// `tela` = `{hz, hz_max, largura, altura}`, `frametune` (o que
    /// `conferir_frametune` leu).
    pub fn meta(&self) -> Value {
        json!({
            "regras": null,
            "capacidades": null,
            "tela": null,
            "frametune": self.frametune,
        })
    }

    /// Desfaz o que a base gravou (hoje: o preparo do cenário `jogo`, se
    /// houver). Sempre chamado no fim, também depois de erro.
    pub fn fechar(self) -> Result<(), String> {
        candidatos::desfazer_preparo(&self.pasta).map(|_| ())
    }
}

/// O FrameTune instalado precisa estar ligado (hoje a base é o FrameTune
/// aplicado) e fechado (ele regravaria o driver no meio da medição). Devolve
/// o que leu, para o `meta.json`.
fn conferir_frametune() -> Result<Value, String> {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let caminho = Path::new(&base).join("nv-tuner").join("nv-tuner.json");
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("estado do FrameTune ({}): {e}", caminho.display()))?;
    let ligado = serde_json::from_str::<Value>(&texto)
        .ok()
        .and_then(|v| v.get("ligado")?.as_bool())
        .unwrap_or(false);
    if !ligado {
        return Err("o FrameTune está desligado: abra-o e clique em “Voltar a ajustar” (a base é o FrameTune aplicado)".into());
    }
    let aberto = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq nv-tuner.exe", "/NH"])
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("nv-tuner.exe")
        });
    if aberto {
        return Err("feche o FrameTune antes de medir: ele regravaria o driver no meio".into());
    }
    if std::env::var("USERNAME").is_ok_and(|u| u.ends_with('$') || u == "SYSTEM") {
        return Err("rode como o seu usuário (administrador), não como SYSTEM: os ajustes em HKCU iriam para outra conta".into());
    }
    Ok(json!({ "ligado": ligado }))
}

/// Confere o texto de `regras/settings.toml` e `regras/base.toml` antes de o
/// `decidir --aplicar` gravar. Hoje só a sintaxe TOML; parte 2: carregar com
/// o avaliador do produto (`nvt_ambiente::regras_de_texto`).
pub fn validar_regras(settings: &str, base: &str) -> Result<(), String> {
    for (nome, t) in [("settings.toml", settings), ("base.toml", base)] {
        toml::from_str::<toml::Value>(t).map_err(|e| format!("{nome}: {e}"))?;
    }
    Ok(())
}

/// `{sha_settings, sha_base}` das regras da árvore agora, para o `decidir
/// --aplicar` recusar execuções medidas com outras regras. `None` = não
/// calculado (hoje; parte 2: `carregar_regras(Origem::Arvore)`).
pub fn regras_atuais() -> Result<Option<Value>, String> {
    Ok(None)
}
