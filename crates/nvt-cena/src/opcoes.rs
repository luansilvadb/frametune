//! Opções de linha de comando do `nvt-bevy` (mesmos nomes do `nvt-sim` onde
//! existem):
//!
//! ```text
//! nvt-bevy [--api dx12|vulkan] [--segundos 12] [--ciclo S] [--aquecer 2] [--quadros arquivo]
//!          [--variantes 64] [--latencia 1|2] [--pipeline] [--semente 1] [--janela]
//! ```
//!
//! Opção desconhecida, repetida, sem valor ou fora do intervalo é erro (o
//! `nvt-bevy` sai com código 2).

use std::path::PathBuf;

use crate::{LATENCIA_PADRAO, PIPELINE_PADRAO, SEMENTE_PADRAO};

/// API gráfica do `nvt-bevy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Api {
    /// Direct3D 12, janela sem borda.
    Dx12,
    /// Vulkan, tela cheia exclusiva.
    Vulkan,
}

impl Api {
    /// Todas, na ordem do `--api`.
    pub const TODAS: [Api; 2] = [Api::Dx12, Api::Vulkan];

    /// Nome no `--api` e no resumo.
    pub fn nome(self) -> &'static str {
        match self {
            Api::Dx12 => "dx12",
            Api::Vulkan => "vulkan",
        }
    }

    /// API pelo nome do `--api`.
    pub fn de_nome(nome: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|a| a.nome() == nome)
    }
}

/// Opções de uma execução.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opcoes {
    /// `--api` (padrão `dx12`).
    pub api: Api,
    /// `--segundos`: duração medida, em s (padrão 12).
    pub segundos: u32,
    /// `--ciclo`: as quatro fases se repetem a cada `ciclo` s (padrão: a
    /// duração inteira, uma fase por quarto).
    pub ciclo: u32,
    /// `--aquecer`: carga pesada por `aquecer` s antes do t0, fora da medição
    /// (padrão 2).
    pub aquecer: u32,
    /// `--quadros`: arquivo do registro por quadro (`inicio,amostra`).
    pub quadros: Option<PathBuf>,
    /// `--variantes`: variantes do shader do material (padrão 64).
    pub variantes: u32,
    /// `--latencia`: latência máxima de quadros, 1 ou 2.
    pub latencia: u32,
    /// `--pipeline`: liga o pipelined rendering do Bevy.
    pub pipeline: bool,
    /// `--semente`: semente do layout da cidade.
    pub semente: u64,
    /// `--janela`: janela 1280×720 em vez de tela cheia.
    pub janela: bool,
}

/// Opções que recebem valor.
const COM_VALOR: [&str; 8] = [
    "--api",
    "--segundos",
    "--ciclo",
    "--aquecer",
    "--quadros",
    "--variantes",
    "--latencia",
    "--semente",
];
/// Opções sem valor.
const SEM_VALOR: [&str; 2] = ["--pipeline", "--janela"];

/// Maior duração aceita em `--segundos`, `--ciclo` e `--aquecer` (1 h).
const MAX_SEGUNDOS: u32 = 3600;
/// Maior número de variantes (o mesmo teto do `nvt-sim`).
const MAX_VARIANTES: u32 = 4096;

/// Lê as opções de `args` (sem o nome do programa).
pub fn opcoes<I>(args: I) -> Result<Opcoes, String>
where
    I: IntoIterator,
    I::Item: AsRef<str>,
{
    let args: Vec<String> = args.into_iter().map(|a| a.as_ref().to_owned()).collect();
    let mut vistas: Vec<&str> = Vec::new();
    let mut valores: Vec<(&str, &str)> = Vec::new();
    let mut o = Opcoes {
        api: Api::Dx12,
        segundos: 12,
        ciclo: 0,
        aquecer: 2,
        quadros: None,
        variantes: 64,
        latencia: LATENCIA_PADRAO,
        pipeline: PIPELINE_PADRAO,
        semente: SEMENTE_PADRAO,
        janela: false,
    };
    let mut it = args.iter();
    while let Some(nome) = it.next() {
        let nome = nome.as_str();
        if !COM_VALOR.contains(&nome) && !SEM_VALOR.contains(&nome) {
            return Err(format!("opção desconhecida: {nome}"));
        }
        if vistas.contains(&nome) {
            return Err(format!("{nome} repetida"));
        }
        vistas.push(nome);
        match nome {
            "--pipeline" => o.pipeline = true,
            "--janela" => o.janela = true,
            _ => {
                let valor = it
                    .next()
                    .map(String::as_str)
                    .filter(|v| !v.starts_with("--"))
                    .ok_or_else(|| format!("{nome} precisa de um valor"))?;
                valores.push((nome, valor));
            }
        }
    }
    let mut ciclo = None;
    for (nome, v) in valores {
        match nome {
            "--api" => {
                o.api = Api::de_nome(v).ok_or_else(|| {
                    let nomes: Vec<&str> = Api::TODAS.iter().map(|a| a.nome()).collect();
                    format!("--api precisa ser {}", nomes.join(" ou "))
                })?;
            }
            "--segundos" => o.segundos = inteiro(nome, v, 1, MAX_SEGUNDOS)?,
            "--ciclo" => ciclo = Some(inteiro(nome, v, 1, MAX_SEGUNDOS)?),
            "--aquecer" => o.aquecer = inteiro(nome, v, 0, MAX_SEGUNDOS)?,
            "--quadros" => o.quadros = Some(PathBuf::from(v)),
            "--variantes" => o.variantes = inteiro(nome, v, 1, MAX_VARIANTES)?,
            "--latencia" => o.latencia = inteiro(nome, v, 1, 2)?,
            _ => {
                o.semente = v
                    .parse()
                    .map_err(|_| format!("{nome} precisa ser um inteiro sem sinal"))?;
            }
        }
    }
    o.ciclo = ciclo.unwrap_or(o.segundos);
    Ok(o)
}

/// Inteiro de `min` a `max`.
fn inteiro(nome: &str, v: &str, min: u32, max: u32) -> Result<u32, String> {
    v.parse::<u32>()
        .ok()
        .filter(|x| (min..=max).contains(x))
        .ok_or_else(|| format!("{nome} precisa ser um inteiro de {min} a {max}"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::CENA_BEVY;

    fn com(args: &[&str]) -> Result<Opcoes, String> {
        opcoes(args.iter().copied())
    }

    #[test]
    fn padroes() {
        let o = com(&[]).unwrap();
        assert_eq!(o.api, Api::Dx12);
        assert_eq!(o.segundos, 12);
        assert_eq!(o.ciclo, o.segundos);
        assert_eq!(o.aquecer, 2);
        assert_eq!(o.quadros, None);
        assert_eq!(o.variantes, 64);
        assert_eq!((o.latencia, o.pipeline), (LATENCIA_PADRAO, PIPELINE_PADRAO));
        assert_eq!(o.semente, 1);
        assert!(!o.janela);
        assert!(CENA_BEVY.contains(&format!("semente {}", o.semente)));
        // Sem --ciclo, o ciclo acompanha a duração.
        assert_eq!(com(&["--segundos", "20"]).unwrap().ciclo, 20);
    }

    #[test]
    fn valores() {
        let o = com(&[
            "--api",
            "vulkan",
            "--segundos",
            "5",
            "--ciclo",
            "6",
            "--aquecer",
            "0",
            "--quadros",
            r"local\bevy vulkan.quadros",
            "--variantes",
            "8",
            "--latencia",
            "1",
            "--pipeline",
            "--semente",
            "18446744073709551615",
            "--janela",
        ])
        .unwrap();
        assert_eq!(
            o,
            Opcoes {
                api: Api::Vulkan,
                segundos: 5,
                ciclo: 6,
                aquecer: 0,
                quadros: Some(PathBuf::from(r"local\bevy vulkan.quadros")),
                variantes: 8,
                latencia: 1,
                pipeline: true,
                semente: u64::MAX,
                janela: true,
            }
        );
        assert_eq!(Api::de_nome("dx12"), Some(Api::Dx12));
        assert_eq!(Api::Vulkan.nome(), "vulkan");
    }

    #[test]
    fn erros() {
        for args in [
            &["--api", "dx11"][..],
            &["--latencia", "0"],
            &["--latencia", "3"],
            &["--segundos", "x"],
            &["--segundos", "0"],
            &["--ciclo", "-1"],
            &["--ciclo", "0"],
            &["--aquecer", "1.5"],
            &["--variantes", "0"],
            &["--semente", "-1"],
            &["--quadros"],
            &["--quadros", "--janela"],
            &["--api", "dx12", "--api", "vulkan"],
            &["--legado"],
            &["--cache", "x"],
            &["dx12"],
        ] {
            assert!(com(args).is_err(), "{args:?} deveria ser erro");
        }
    }
}
