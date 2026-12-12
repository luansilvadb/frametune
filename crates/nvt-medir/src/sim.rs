//! Simuladores que o `nvt-medir` roda (PRD §5, M1):
//!
//! - `nvt-sim`: Direct3D 11, 12 e Vulkan (e o cenário `legado`); decide só o
//!   DX11;
//! - `nvt-bevy` (`--sim bevy`): Bevy/wgpu em Direct3D 12 e Vulkan; decide os
//!   dois.
//!
//! Cada um tem as suas APIs, a sua cena (execuções com cenas diferentes não
//! se comparam), os seus executáveis, o seu arquivo de decisões e a sua
//! máscara de grupos (PRD §6.3). O `nvt-medir` não depende do Bevy nem do
//! `nvt-cena`: [`CENA_BEVY`] é uma cópia, conferida por teste contra o
//! contrato (`crates/nvt-cena/contrato/resumo-bevy.json`).

use std::path::PathBuf;
use std::process::Command;

use crate::candidatos::Cenario;
use crate::relatorio::Grupo;

/// Cópia de `nvt_cena::CENA_BEVY`: muda junto com o campo `cena` do contrato
/// (fixada na fase B5: DX12 com DXC, pipeline desligado, latência 2).
pub const CENA_BEVY: &str = "nvt-bevy 2 (cidade procedural, semente 1)";
/// Latência máxima de quadros da cena fixada (`nvt_cena::LATENCIA_PADRAO`).
pub const LATENCIA_BEVY: u32 = 2;
/// Pipelined rendering da cena fixada (`nvt_cena::PIPELINE_PADRAO`).
pub const PIPELINE_BEVY: bool = false;

/// Grupos fora das decisões do Bevy, por API: onde o controle positivo não
/// passou (PRD §6.3). Fixada na fase B5 (execução `20261204-131454`): no
/// DX12 o `sem-baixa-latencia` não muda a entrada→tela (o modo de baixa
/// latência só age em DX9/DX11), e a latência sai das decisões; no Vulkan o
/// controle passou (entrada→tela média +14,5 % e +13,6 %).
pub const MASCARA_BEVY: &[(&str, Grupo)] = &[("dx12", Grupo::Latencia)];

pub const EXE_SIM: &str = "nvt-sim.exe";
pub const EXE_SIM_JOGO: &str = "nvt-sim-jogo.exe";
pub const EXE_BEVY: &str = "nvt-bevy.exe";
pub const EXE_BEVY_JOGO: &str = "nvt-bevy-jogo.exe";
/// Todos os executáveis que o PresentMon acompanha.
pub const EXES: [&str; 4] = [EXE_SIM, EXE_SIM_JOGO, EXE_BEVY, EXE_BEVY_JOGO];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Simulador {
    #[default]
    NvtSim,
    Bevy,
}

impl Simulador {
    pub const TODOS: [Simulador; 2] = [Simulador::NvtSim, Simulador::Bevy];

    /// Pelo valor de `--sim` (`nvt-sim` ou `bevy`) ou pelo nome gravado no
    /// `meta.json` (`nvt-bevy`).
    pub fn de_nome(s: &str) -> Result<Self, String> {
        match s {
            "nvt-sim" => Ok(Simulador::NvtSim),
            "bevy" | "nvt-bevy" => Ok(Simulador::Bevy),
            _ => Err(format!(
                "simulador desconhecido “{s}” (use nvt-sim ou bevy)"
            )),
        }
    }

    /// Simulador de uma execução; execuções antigas, sem o campo, são do
    /// `nvt-sim`.
    pub fn do_meta(meta: &serde_json::Value) -> Result<Self, String> {
        meta.get("simulador")
            .and_then(|v| v.as_str())
            .map_or(Ok(Simulador::NvtSim), Self::de_nome)
    }

    /// Nome do programa (campo `simulador` do `meta.json` e do resumo).
    pub fn nome(self) -> &'static str {
        match self {
            Simulador::NvtSim => "nvt-sim",
            Simulador::Bevy => "nvt-bevy",
        }
    }

    /// Valor de `--sim`.
    pub fn opcao(self) -> &'static str {
        match self {
            Simulador::NvtSim => "nvt-sim",
            Simulador::Bevy => "bevy",
        }
    }

    /// APIs que o simulador roda.
    pub fn apis(self) -> &'static [&'static str] {
        match self {
            Simulador::NvtSim => &crate::APIS,
            Simulador::Bevy => &["dx12", "vulkan"],
        }
    }

    /// APIs em que as medições do simulador contam numa decisão (`decidir`).
    pub fn apis_decisivas(self) -> &'static [&'static str] {
        match self {
            Simulador::NvtSim => &["dx11"],
            Simulador::Bevy => &["dx12", "vulkan"],
        }
    }

    /// Cenários que o simulador tem (o `legado`, blt em DX11, só no `nvt-sim`).
    pub fn cenarios(self) -> &'static [Cenario] {
        match self {
            Simulador::NvtSim => &Cenario::TODOS,
            Simulador::Bevy => &[Cenario::Livre, Cenario::Jogo],
        }
    }

    /// Cena fixada do simulador.
    pub fn cena(self) -> &'static str {
        match self {
            Simulador::NvtSim => crate::auto::CENA,
            Simulador::Bevy => CENA_BEVY,
        }
    }

    /// Cena de uma execução: a fixada, ou ela marcada com a latência e o
    /// pipeline quando diferem dos fixados (configurações da fase B1, que não
    /// se comparam com a cena fixada).
    pub fn cena_com(self, latencia: u32, pipeline: bool) -> String {
        match self {
            Simulador::Bevy if (latencia, pipeline) != (LATENCIA_BEVY, PIPELINE_BEVY) => format!(
                "{CENA_BEVY} [latência {latencia}, pipeline {}]",
                if pipeline { "ligado" } else { "desligado" }
            ),
            _ => self.cena().to_owned(),
        }
    }

    /// Executável do simulador no cenário.
    pub fn exe(self, c: Cenario) -> &'static str {
        match c {
            Cenario::Jogo => self.exe_jogo(),
            _ => match self {
                Simulador::NvtSim => EXE_SIM,
                Simulador::Bevy => EXE_BEVY,
            },
        }
    }

    /// Executável do cenário `jogo` (cópia do simulador com o nome do jogo de
    /// teste): o `{exe}` das chaves do registro.
    pub fn exe_jogo(self) -> &'static str {
        match self {
            Simulador::NvtSim => EXE_SIM_JOGO,
            Simulador::Bevy => EXE_BEVY_JOGO,
        }
    }

    /// Compila o simulador em release e devolve o executável.
    pub fn compilar(self) -> Result<PathBuf, String> {
        println!("compilando o {} (release)…", self.nome());
        let (args, exe): (&[&str], &str) = match self {
            Simulador::NvtSim => (
                &["build", "-q", "--release", "-p", "nvt-sim"],
                "target/release/nvt-sim.exe",
            ),
            // Fora do workspace (lock e target próprios; PRD §2.1).
            Simulador::Bevy => (
                &[
                    "build",
                    "-q",
                    "--release",
                    "--locked",
                    "--manifest-path",
                    "crates/nvt-bevy/Cargo.toml",
                    "--target-dir",
                    "target/nvt-bevy",
                ],
                "target/nvt-bevy/release/nvt-bevy.exe",
            ),
        };
        let st = Command::new("cargo")
            .args(args)
            .status()
            .map_err(|e| format!("cargo: {e}"))?;
        if !st.success() {
            return Err(format!("falha ao compilar o {}", self.nome()));
        }
        let p = PathBuf::from(exe);
        p.exists()
            .then_some(p)
            .ok_or_else(|| format!("{exe} não encontrado"))
    }

    /// Argumentos extras do simulador (o Bevy recebe sempre a latência e o
    /// pipeline da execução, explícitos).
    pub fn args_extra(self, latencia: u32, pipeline: bool) -> Vec<String> {
        match self {
            Simulador::NvtSim => Vec::new(),
            Simulador::Bevy => {
                let mut v = vec!["--latencia".to_owned(), latencia.to_string()];
                if pipeline {
                    v.push("--pipeline".into());
                }
                v
            }
        }
    }

    /// Custo fixo estimado de uma sessão (abrir o processo e o dispositivo,
    /// criar shaders e pipelines, fechar, ligar e voltar o candidato), em
    /// segundos.
    pub fn custo_sessao(self) -> f64 {
        match self {
            Simulador::NvtSim => 2.5,
            Simulador::Bevy => 5.0,
        }
    }

    /// Decisões do `auto` com este simulador, em `local/medicao/`.
    pub fn arquivo_decisoes(self) -> &'static str {
        match self {
            Simulador::NvtSim => "decisoes.json",
            Simulador::Bevy => "decisoes-bevy.json",
        }
    }

    /// Grupos fora das decisões, por API (PRD §6.3). O `nvt-sim` não tem.
    pub fn mascara(self) -> &'static [(&'static str, Grupo)] {
        match self {
            Simulador::NvtSim => &[],
            Simulador::Bevy => MASCARA_BEVY,
        }
    }

    /// Grupos mascarados numa API.
    pub fn fora(self, api: &str) -> Vec<Grupo> {
        self.mascara()
            .iter()
            .filter(|(a, _)| *a == api)
            .map(|(_, g)| *g)
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const RESUMO_BEVY: &str = include_str!("../../nvt-cena/contrato/resumo-bevy.json");

    fn fixture() -> serde_json::Value {
        serde_json::from_str(RESUMO_BEVY).unwrap()
    }

    #[test]
    fn apis_e_decisivas() {
        assert_eq!(Simulador::NvtSim.apis(), ["dx11", "dx12", "vulkan"]);
        assert_eq!(Simulador::NvtSim.apis_decisivas(), ["dx11"]);
        assert_eq!(Simulador::Bevy.apis(), ["dx12", "vulkan"]);
        assert_eq!(Simulador::Bevy.apis_decisivas(), ["dx12", "vulkan"]);
        for s in Simulador::TODOS {
            assert!(s.apis_decisivas().iter().all(|a| s.apis().contains(a)));
        }
    }

    #[test]
    fn exe_por_cenario() {
        assert_eq!(Simulador::Bevy.exe(Cenario::Livre), "nvt-bevy.exe");
        assert_eq!(Simulador::Bevy.exe(Cenario::Jogo), "nvt-bevy-jogo.exe");
        assert_eq!(Simulador::NvtSim.exe(Cenario::Livre), "nvt-sim.exe");
        assert_eq!(Simulador::NvtSim.exe(Cenario::Jogo), "nvt-sim-jogo.exe");
        assert_eq!(Simulador::NvtSim.exe(Cenario::Legado), "nvt-sim.exe");
        assert!(!Simulador::Bevy.cenarios().contains(&Cenario::Legado));
        for s in Simulador::TODOS {
            for c in s.cenarios() {
                assert!(EXES.contains(&s.exe(*c)));
            }
        }
    }

    #[test]
    fn cena_por_simulador() {
        assert_eq!(Simulador::NvtSim.cena(), crate::auto::CENA);
        assert_eq!(
            crate::auto::CENA,
            "nvt-sim 3 (ciclo 6 s, 12 s úteis, QPC)",
            "a cena do nvt-sim não muda neste ciclo"
        );
        let f = fixture();
        assert_eq!(f["cena"].as_str(), Some(CENA_BEVY));
        assert_eq!(Simulador::Bevy.cena(), CENA_BEVY);
        // Latência e pipeline fixados são os do contrato.
        assert_eq!(f["latencia"].as_u64(), Some(u64::from(LATENCIA_BEVY)));
        assert_eq!(f["pipeline"].as_bool(), Some(PIPELINE_BEVY));
        assert_eq!(f["simulador"].as_str(), Some(Simulador::Bevy.nome()));
        assert_eq!(f["exe"].as_str(), Some(EXE_BEVY));
    }

    #[test]
    fn cena_com_outra_configuracao_nao_se_compara() {
        assert_eq!(
            Simulador::Bevy.cena_com(LATENCIA_BEVY, PIPELINE_BEVY),
            CENA_BEVY
        );
        assert_ne!(Simulador::Bevy.cena_com(1, PIPELINE_BEVY), CENA_BEVY);
        assert_ne!(Simulador::Bevy.cena_com(LATENCIA_BEVY, true), CENA_BEVY);
        assert_eq!(Simulador::NvtSim.cena_com(1, true), crate::auto::CENA);
    }

    #[test]
    fn mascara_valida() {
        for (api, g) in MASCARA_BEVY {
            assert!(Simulador::Bevy.apis().contains(api), "{api}");
            assert_ne!(*g, Grupo::Informativa);
        }
        assert!(Simulador::NvtSim.mascara().is_empty());
        // Controle da fase B5: DX12 sem latência; Vulkan sem máscara.
        assert_eq!(Simulador::Bevy.mascara(), [("dx12", Grupo::Latencia)]);
        assert!(MASCARA_BEVY.iter().all(|(api, _)| *api != "vulkan"));
    }

    #[test]
    fn nomes_e_meta() {
        assert_eq!(Simulador::de_nome("bevy"), Ok(Simulador::Bevy));
        assert_eq!(Simulador::de_nome("nvt-bevy"), Ok(Simulador::Bevy));
        assert_eq!(Simulador::de_nome("nvt-sim"), Ok(Simulador::NvtSim));
        assert!(Simulador::de_nome("xyz").is_err());
        assert_eq!(
            Simulador::do_meta(&serde_json::json!({})),
            Ok(Simulador::NvtSim)
        );
        assert_eq!(
            Simulador::do_meta(&serde_json::json!({"simulador": "nvt-bevy"})),
            Ok(Simulador::Bevy)
        );
        assert_ne!(
            Simulador::NvtSim.arquivo_decisoes(),
            Simulador::Bevy.arquivo_decisoes()
        );
    }

    #[test]
    fn args_do_bevy() {
        assert_eq!(Simulador::Bevy.args_extra(2, false), ["--latencia", "2"]);
        assert_eq!(
            Simulador::Bevy.args_extra(1, true),
            ["--latencia", "1", "--pipeline"]
        );
        assert!(Simulador::NvtSim.args_extra(2, true).is_empty());
    }
}
