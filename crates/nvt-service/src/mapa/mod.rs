//! `nvt-service mapa`: tudo o que o app faz, a partir do registro versionado, e
//! o que está valendo neste PC.
//!
//! Somente leitura: não abre o driver, processos nem logs e não grava nada. O
//! estado deste PC vem do serviço (só `ObterMapa`) ou, sem ele, dos dados salvos,
//! abertos somente leitura. Sem nenhum dos dois, a lista sai completa.

mod bloco;
mod mostrar;
mod neste_pc;
mod registro;
mod regras;
#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_neste_pc;
#[cfg(test)]
mod testes_trava;

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use clap::Args;

use neste_pc::NestePc;
use registro::{Area, EstadoCodigo, Funcionalidade, Registro, TipoAtivacao, TipoEfeito};
use regras::Regra;

/// Opções de `mapa`. Sem nenhuma: o resumo de uma tela. Os filtros se somam e
/// mostram a lista.
#[derive(Args, Debug, Clone, Default)]
pub struct Opcoes {
    /// Lista completa, uma linha por funcionalidade.
    #[arg(long)]
    tudo: bool,
    /// Só uma área.
    #[arg(long, value_name = "AREA")]
    area: Option<Area>,
    /// Só o que tem este efeito, principal ou não.
    #[arg(long, value_name = "EFEITO")]
    efeito: Option<TipoEfeito>,
    /// Só o que está neste estado no código.
    #[arg(long, value_name = "ESTADO")]
    estado: Option<EstadoCodigo>,
    /// Só o que ainda não foi revisado por quem mantém o projeto.
    #[arg(long)]
    nao_revisados: bool,
    /// Só o que age sozinho, sem clique.
    #[arg(long)]
    so_sozinhas: bool,
    /// Só o que contém este texto, sem diferenciar maiúsculas nem acentos.
    #[arg(long, value_name = "TEXTO")]
    busca: Option<String>,
    /// Só o que tem efeito neste PC agora, com o estado de cada uma.
    #[arg(long, conflicts_with = "sem_servico")]
    neste_pc: bool,
    /// Só o registro: não consulta o serviço nem os dados salvos.
    #[arg(long)]
    sem_servico: bool,
    /// Tudo sobre uma funcionalidade (aceita IDs antigos).
    #[arg(
        long,
        value_name = "F-XXX-NN",
        conflicts_with_all = ["tudo", "area", "efeito", "estado", "nao_revisados", "so_sozinhas", "busca", "neste_pc"]
    )]
    detalhe: Option<String>,
    /// Saída em JSON, da lista inteira ou da filtrada.
    #[arg(long)]
    json: bool,
}

impl Opcoes {
    fn filtra(&self) -> bool {
        self.area.is_some()
            || self.efeito.is_some()
            || self.estado.is_some()
            || self.nao_revisados
            || self.so_sozinhas
            || self.busca.is_some()
            || self.neste_pc
    }

    /// A lista de uma linha por funcionalidade não mostra o estado deste PC.
    fn so_do_registro(&self) -> bool {
        (self.tudo || self.filtra()) && !self.neste_pc && !self.json
    }

    fn passa(&self, f: &Funcionalidade, regras: &[Regra], pc: &NestePc) -> bool {
        self.area.is_none_or(|a| f.area == a)
            && self.efeito.is_none_or(|e| f.tem_efeito(e))
            && self.estado.is_none_or(|e| f.estado == e)
            && !(self.nao_revisados && f.revisado)
            && (!self.so_sozinhas || f.ativacao.tipo == TipoAtivacao::Sozinha)
            && self
                .busca
                .as_ref()
                .is_none_or(|b| contem(f, regras, &simplificar(b)))
            && (!self.neste_pc || pc.aqui(f).efeito)
    }
}

/// Minúsculas e sem acentos, para comparar.
fn simplificar(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

fn regras_de<'a>(f: &'a Funcionalidade, regras: &'a [Regra]) -> impl Iterator<Item = &'a Regra> {
    f.chaves("regra")
        .filter_map(|id| regras.iter().find(|r| r.id == id))
}

fn contem(f: &Funcionalidade, regras: &[Regra], texto: &str) -> bool {
    [
        &f.id,
        &f.o_que_faz,
        &f.ativacao.texto,
        &f.desfaz.como,
        &f.desfaz.nao_desfaz,
    ]
    .into_iter()
    .chain(&f.apelidos)
    .chain(&f.cobre)
    .chain(f.efeito.iter().map(|e| &e.onde))
    .chain(f.defeitos.iter().flat_map(|d| [&d.texto, &d.arquivo]))
    .chain(regras_de(f, regras).flat_map(|r| [&r.nome, &r.motivo]))
    .any(|s| simplificar(s).contains(texto))
}

/// O texto a mostrar; `Err` = mensagem de erro.
fn texto(op: &Opcoes, pc: &NestePc) -> Result<String, String> {
    let registro = Registro::embutido()?;
    let regras = regras::embutidas()?;
    if let Some(id) = op.detalhe.as_deref().map(str::trim) {
        let achadas = registro.buscar_id(id);
        if achadas.is_empty() {
            return Err(format!(
                "não há funcionalidade {id}; procure com `nvt-service mapa --busca TEXTO`"
            ));
        }
        return if op.json {
            mostrar::json(&registro, &achadas, &regras, pc)
        } else {
            Ok(mostrar::detalhe(&achadas, &regras, pc))
        };
    }
    let lista: Vec<_> = registro
        .funcionalidades
        .iter()
        .filter(|f| op.passa(f, &regras, pc))
        .collect();
    if op.json {
        mostrar::json(&registro, &lista, &regras, pc)
    } else if op.neste_pc {
        Ok(mostrar::neste_pc(&lista, pc))
    } else if op.tudo || op.filtra() {
        Ok(mostrar::lista(&lista))
    } else {
        Ok(mostrar::resumo(&registro, pc))
    }
}

/// Executa o comando. O stdout do Rust escreve em Unicode no console do Windows
/// e em UTF-8 quando redirecionado.
pub fn executar(op: &Opcoes, pipe: &str, dir: &Path) -> ExitCode {
    let pc = if op.sem_servico || op.so_do_registro() {
        NestePc::so_registro()
    } else {
        NestePc::consultar(pipe, dir)
    };
    let t = match texto(op, &pc) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Erro: {e}");
            return ExitCode::from(2);
        }
    };
    let mut saida = io::stdout().lock();
    match saida.write_all(t.as_bytes()).and_then(|()| saida.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        // Quem lia fechou antes do fim (ex.: `| more`).
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erro ao escrever a saída: {e}");
            ExitCode::FAILURE
        }
    }
}
