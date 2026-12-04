//! Jogo de teste do cenário `jogo`: uma cópia do simulador com outro nome de
//! exe, num perfil DRS próprio, que casa como **jogo competitivo** numa base de
//! jogos só dele (`jogo-de-teste.toml`). A `regras/jogos.toml` real não entra:
//! o medidor não toca perfis de jogos instalados.

use std::path::PathBuf;

use nv_tuner::motor::JogoEntrada;
use nv_tuner::nucleo::{Api, BaseJogos, GameFacts};

/// Perfil DRS do jogo de teste.
pub const PERFIL_TESTE: &str = "nvt-medir: jogo de teste";

/// Id do jogo de teste na base própria do medidor.
pub const ID_JOGO_DE_TESTE: &str = "nvt-medir-jogo-de-teste";

/// Executáveis de teste (um por simulador), iguais aos de `jogo-de-teste.toml`.
pub const EXES_DE_TESTE: [&str; 2] = ["nvt-sim-jogo.exe", "nvt-bevy-jogo.exe"];

/// Base de jogos do medidor (um jogo só).
const JOGO_DE_TESTE_TOML: &str = include_str!("jogo-de-teste.toml");

/// O que preparar: o exe de teste (um de [`EXES_DE_TESTE`]) e o simulador que
/// vira esse exe (copiado ao lado, com o nome do exe de teste).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JogoTeste {
    pub exe: String,
    pub origem: PathBuf,
}

/// A base com o jogo de teste (`jogo-de-teste.toml`).
pub fn base_jogo_de_teste() -> Result<BaseJogos, String> {
    BaseJogos::from_toml("jogo-de-teste.toml", JOGO_DE_TESTE_TOML).map_err(|e| e.to_string())
}

/// API pelo nome usado nas regras (`dx11`, `dx12`, `vulkan`…).
pub(crate) fn api_de(nome: &str) -> Result<Api, String> {
    [Api::Dx9, Api::Dx11, Api::Dx12, Api::Vulkan, Api::OpenGL]
        .into_iter()
        .find(|a| a.nome_regra().eq_ignore_ascii_case(nome))
        .ok_or_else(|| format!("API desconhecida: “{nome}” (use dx11, dx12 ou vulkan)"))
}

/// O exe é um dos exes de teste da base?
pub(crate) fn validar_exe(exe: &str, base: &BaseJogos) -> Result<(), String> {
    if exe.contains(['\\', '/']) || base.casar(exe, None).is_none() {
        return Err(format!(
            "“{exe}” não é exe de teste (use {})",
            EXES_DE_TESTE.join(" ou ")
        ));
    }
    Ok(())
}

/// Entrada do jogo de teste para o motor: nome = perfil de teste, API do
/// estrato, sem DLSS. Reflex, limitador e anticheat vêm da base de teste.
pub fn entrada_do_jogo_de_teste(exe: &str, api: &str) -> Result<JogoEntrada, String> {
    let base = base_jogo_de_teste()?;
    validar_exe(exe, &base)?;
    let mut e = JogoEntrada::new(PERFIL_TESTE, exe);
    e.api = api_de(api)?;
    Ok(e)
}

/// Fatos do jogo de teste como o avaliador os vê (id = perfil de teste).
pub(crate) fn fatos(exe: &str, api: &str) -> Result<GameFacts, String> {
    let base = base_jogo_de_teste()?;
    Ok(entrada_do_jogo_de_teste(exe, api)?.fatos(PERFIL_TESTE, &base))
}

#[cfg(test)]
mod testes {
    use nv_tuner::nucleo::jogos::VERSAO_SCHEMA_JOGOS;

    use super::*;

    #[test]
    fn casa_como_competitivo() {
        let base = base_jogo_de_teste().unwrap_or_else(|e| panic!("{e}"));
        for exe in EXES_DE_TESTE {
            for (nome, api) in [
                ("dx11", Api::Dx11),
                ("dx12", Api::Dx12),
                ("vulkan", Api::Vulkan),
            ] {
                let f = fatos(exe, nome).unwrap_or_else(|e| panic!("{e}"));
                assert!(f.competitivo, "{exe}");
                assert_eq!(f.id, PERFIL_TESTE);
                assert_eq!(f.reflex, Some(false));
                assert_eq!(f.anticheat_kernel, Some(false));
                assert_eq!(f.limitador_nativo, Some(false));
                assert_eq!(f.dlss, None);
                assert_eq!(f.api, api);
                assert!(f.orientacoes.is_empty());
                assert_eq!(
                    f.jogo_base.as_ref().map(|i| i.as_str()),
                    Some(ID_JOGO_DE_TESTE)
                );
            }
            assert!(base.casar(&exe.to_uppercase(), None).is_some());
        }
        assert!(base.casar("cs2.exe", None).is_none());
        assert!(base.casar("nvt-sim.exe", None).is_none());
        assert!(base.casar("nvt-bevy.exe", None).is_none());
        assert!(entrada_do_jogo_de_teste("cs2.exe", "dx12").is_err());
        assert!(entrada_do_jogo_de_teste("nvt-bevy-jogo.exe", "dx10").is_err());
    }

    #[test]
    fn schema_do_produto() {
        let versao: u32 = JOGO_DE_TESTE_TOML
            .lines()
            .find_map(|l| l.trim().strip_prefix("versao_schema"))
            .and_then(|v| v.trim().trim_start_matches('=').trim().parse().ok())
            .expect("versao_schema no jogo-de-teste.toml");
        assert_eq!(versao, VERSAO_SCHEMA_JOGOS);
    }

    #[test]
    fn exes_iguais_aos_da_base() {
        let base = base_jogo_de_teste().unwrap();
        assert_eq!(base.jogos().len(), 1);
        let j = &base.jogos()[0];
        assert_eq!(j.id.as_str(), ID_JOGO_DE_TESTE);
        assert_eq!(j.executaveis, EXES_DE_TESTE);
    }
}
