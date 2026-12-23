//! Anticheat a partir de `data/anticheats.toml` (dados, não código).

use std::sync::OnceLock;

use serde::Deserialize;

use super::arquivos::Listagem;
use super::{Confianca, pe};
use crate::deteccao::registro::ServicosSistema;

pub const ANTICHEATS_TOML: &str = include_str!("../../../data/anticheats.toml");

#[derive(Debug, Deserialize)]
struct Tabela {
    #[allow(dead_code)]
    versao_schema: u32,
    anticheat: Vec<Entrada>,
}

#[derive(Debug, Deserialize)]
struct DescricaoDll {
    arquivo: String,
    contem: String,
}

#[derive(Debug, Deserialize)]
struct Entrada {
    nome: String,
    kernel: bool,
    #[serde(default)]
    pastas: Vec<String>,
    #[serde(default)]
    arquivos: Vec<String>,
    #[serde(default)]
    prefixos_arquivo: Vec<String>,
    #[serde(default)]
    sufixos_arquivo: Vec<String>,
    descricao_dll: Option<DescricaoDll>,
    #[serde(default)]
    metadata_riot: bool,
    #[serde(default)]
    servicos: Vec<String>,
    #[serde(default)]
    prefixos_servico: Vec<String>,
}

fn tabela() -> &'static Tabela {
    static T: OnceLock<Tabela> = OnceLock::new();
    T.get_or_init(|| {
        let mut t: Tabela = toml::from_str(ANTICHEATS_TOML).expect("data/anticheats.toml inválido");
        // Normaliza uma vez os campos só comparados em minúsculas, para o laço
        // de detecção não alocar `to_lowercase` por entrada e arquivo.
        for e in &mut t.anticheat {
            for v in e
                .pastas
                .iter_mut()
                .chain(&mut e.prefixos_arquivo)
                .chain(&mut e.sufixos_arquivo)
            {
                *v = v.to_lowercase();
            }
            if let Some(dd) = &mut e.descricao_dll {
                dd.contem = dd.contem.to_lowercase();
            }
        }
        t
    })
}

/// Anticheat detectado para um jogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatoAnticheat {
    pub nome: String,
    /// Anticheat de kernel (tabela) ou confirmado por driver registrado (Type 1).
    pub kernel: bool,
    pub confianca: Confianca,
    pub evidencias: Vec<String>,
}

/// Procura anticheats na instalação, no metadado do launcher e nos serviços do sistema.
///
/// Serviço sozinho não é atribuído ao jogo (não diz qual jogo o instalou); ele só
/// reforça um indício encontrado na pasta ou no metadado.
pub fn detectar(
    listagem: &Listagem,
    exige_vanguard: bool,
    servicos: &ServicosSistema,
) -> Vec<FatoAnticheat> {
    detectar_verificado(listagem, exige_vanguard, servicos, &mut |caminho| {
        Ok::<_, std::convert::Infallible>(pe::ler_compartilhado(caminho))
    })
    .unwrap_or_else(|impossivel| match impossivel {})
}

pub(super) fn detectar_verificado<E>(
    listagem: &Listagem,
    exige_vanguard: bool,
    servicos: &ServicosSistema,
    ler: &mut impl FnMut(&std::path::Path) -> Result<Result<Vec<u8>, pe::ErroPe>, E>,
) -> Result<Vec<FatoAnticheat>, E> {
    let mut out = Vec::new();
    for e in &tabela().anticheat {
        let (mut fortes, medias) = indicios_na_pasta(e, listagem, exige_vanguard);
        if let Some(dd) = &e.descricao_dll {
            fortes.extend(dlls_confirmadas(dd, listagem, ler)?);
        }
        if fortes.is_empty() && medias.is_empty() {
            continue;
        }
        out.push(fato_reforcado(e, fortes, medias, servicos));
    }
    Ok(out)
}

/// Indícios do metadado do launcher e dos nomes na pasta: os fortes e os médios.
fn indicios_na_pasta(
    e: &Entrada,
    listagem: &Listagem,
    exige_vanguard: bool,
) -> (Vec<String>, Vec<String>) {
    let mut fortes = Vec::new();
    let mut medias = Vec::new();

    if e.metadata_riot && exige_vanguard {
        fortes.push("metadata Riot: dependencies.vanguard = true".to_string());
    }
    for p in &e.pastas {
        if let Some(d) = listagem
            .pastas
            .iter()
            .find(|d| d.rsplit('\\').next() == Some(p.as_str()))
        {
            medias.push(format!("pasta {d}"));
        }
    }
    for a in &listagem.arquivos {
        if arquivo_conhecido(e, &a.nome) {
            medias.push(format!("arquivo {}", a.rel));
        }
    }
    (fortes, medias)
}

/// `nome` bate com um arquivo, prefixo ou sufixo do anticheat?
fn arquivo_conhecido(e: &Entrada, nome: &str) -> bool {
    e.arquivos.iter().any(|x| x.eq_ignore_ascii_case(nome))
        || e.prefixos_arquivo
            .iter()
            .any(|x| nome.starts_with(x.as_str()))
        || e.sufixos_arquivo.iter().any(|x| nome.ends_with(x.as_str()))
}

/// Indícios fortes das DLLs cujo VERSIONINFO cita o anticheat. O erro de `ler`
/// volta para quem chamou; o de PE só descarta a DLL.
fn dlls_confirmadas<E>(
    dd: &DescricaoDll,
    listagem: &Listagem,
    ler: &mut impl FnMut(&std::path::Path) -> Result<Result<Vec<u8>, pe::ErroPe>, E>,
) -> Result<Vec<String>, E> {
    let mut fortes = Vec::new();
    for a in listagem
        .arquivos
        .iter()
        .filter(|a| a.nome.eq_ignore_ascii_case(&dd.arquivo))
    {
        if let Ok(v) = ler(&a.caminho)?.and_then(|bytes| pe::versao_de_bytes(&bytes)) {
            let texto = format!(
                "{} {}",
                v.descricao.unwrap_or_default(),
                v.produto.unwrap_or_default()
            );
            if texto.to_lowercase().contains(dd.contem.as_str()) {
                fortes.push(format!("{} (VERSIONINFO: {})", a.rel, texto.trim()));
            }
        }
    }
    Ok(fortes)
}

/// Os serviços do sistema que reforçam o anticheat: as evidências e se algum é
/// driver de kernel.
fn servicos_presentes(e: &Entrada, servicos: &ServicosSistema) -> (Vec<String>, bool) {
    let mut sistema = Vec::new();
    let mut kernel_sistema = false;
    for s in &e.servicos {
        if let Some(sv) = servicos.exato(s) {
            kernel_sistema |= sv.e_kernel();
            sistema.push(format!("serviço {}", sv.nome));
        }
    }
    for p in &e.prefixos_servico {
        let drivers: Vec<_> = servicos.com_prefixo(p).collect();
        if !drivers.is_empty() {
            kernel_sistema |= drivers.iter().any(|d| d.e_kernel());
            sistema.push(format!("{} drivers {p}*", drivers.len()));
        }
    }
    (sistema, kernel_sistema)
}

/// Monta o fato de um anticheat já indicado, com o reforço dos serviços.
fn fato_reforcado(
    e: &Entrada,
    fortes: Vec<String>,
    medias: Vec<String>,
    servicos: &ServicosSistema,
) -> FatoAnticheat {
    let (sistema, kernel_sistema) = servicos_presentes(e, servicos);
    let confianca = if !fortes.is_empty() || !sistema.is_empty() {
        Confianca::Alta
    } else {
        Confianca::Media
    };
    let mut evidencias = fortes;
    evidencias.extend(medias.into_iter().take(5));
    evidencias.extend(sistema);
    FatoAnticheat {
        nome: e.nome.clone(),
        kernel: e.kernel || kernel_sistema,
        confianca,
        evidencias,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tabela_carrega() {
        assert!(tabela().anticheat.len() >= 4);
    }
}
