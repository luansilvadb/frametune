//! Textos de `nvt-service mapa`: resumo de uma tela, lista, detalhe e JSON.

use std::fmt::Write;

use clap::ValueEnum;
use serde_json::json;

use super::bloco;
use super::neste_pc::{self, Fonte, NestePc};
use super::registro::{
    Area, EstadoCodigo, Funcionalidade, Registro, TipoAtivacao, TipoEfeito, VERSAO_SCHEMA,
};
use super::regras::Regra;
use super::regras_de;

pub const LARGURA: usize = 100;

fn tamanho(s: &str) -> usize {
    s.chars().count()
}

/// Corta em `max` colunas, com reticências.
pub(super) fn cortar(s: &str, max: usize) -> String {
    if tamanho(s) <= max {
        return s.to_owned();
    }
    let inicio: String = s.chars().take(max - 1).collect();
    format!("{}…", inicio.trim_end())
}

/// Parágrafo de até [`LARGURA`] colunas que começa com `inicio`; as outras
/// linhas são recuadas. Palavra maior que a linha fica inteira.
pub(super) fn paragrafo<'a>(
    saida: &mut String,
    inicio: &str,
    recuo: usize,
    palavras: impl Iterator<Item = &'a str>,
) {
    let mut linha = inicio.to_owned();
    let mut vazia = true;
    for palavra in palavras {
        if !vazia {
            if tamanho(&linha) + 1 + tamanho(palavra) > LARGURA {
                let _ = writeln!(saida, "{linha}");
                linha = " ".repeat(recuo);
            } else {
                linha.push(' ');
            }
        }
        linha.push_str(palavra);
        vazia = false;
    }
    let _ = writeln!(saida, "{linha}");
}

fn contagem(titulo: &str, itens: impl Iterator<Item = (&'static str, usize)>) -> String {
    let mut partes: Vec<_> = itens
        .filter(|(_, n)| *n > 0)
        .map(|(r, n)| format!("{r} {n} ·"))
        .collect();
    if let Some(ultima) = partes.last_mut() {
        ultima.truncate(ultima.len() - " ·".len());
    }
    let mut s = String::new();
    let inicio = format!("{titulo}: ");
    paragrafo(&mut s, &inicio, 2, partes.iter().map(String::as_str));
    s
}

/// Resumo de uma tela: versão, este PC agora, totais e o que age sozinho.
pub fn resumo(r: &Registro, pc: &NestePc) -> String {
    let fs = &r.funcionalidades;
    let nao_revisados = |a: Option<Area>| {
        fs.iter()
            .filter(|f| !f.revisado && a.is_none_or(|a| f.area == a))
            .count()
    };
    let mut s = String::new();
    let _ = writeln!(
        s,
        "nv-tuner {}: {} funcionalidades, {} não revisadas",
        crate::VERSAO,
        fs.len(),
        nao_revisados(None)
    );
    let _ = writeln!(s, "{}", bloco::bloco(pc, r));
    let _ = write!(s, "{:<28}{:>6}", "Área (por efeito principal)", "total");
    for e in TipoEfeito::value_variants() {
        let _ = write!(s, "{:>9}", e.rotulo());
    }
    let _ = writeln!(s, "{:>11}", "não rev.");
    for a in Area::value_variants()
        .iter()
        .copied()
        .map(Some)
        .chain([None])
    {
        let da_area: Vec<_> = fs
            .iter()
            .filter(|f| a.is_none_or(|a| f.area == a))
            .collect();
        let rotulo = a.map_or("Total", Area::rotulo);
        let _ = write!(s, "{rotulo:<28}{:>6}", da_area.len());
        for e in TipoEfeito::value_variants() {
            let n = da_area.iter().filter(|f| f.principal() == *e).count();
            let _ = write!(s, "{n:>9}");
        }
        let _ = writeln!(s, "{:>11}", nao_revisados(a));
    }
    s.push('\n');
    s += &contagem(
        "Estado no código",
        EstadoCodigo::value_variants()
            .iter()
            .map(|e| (e.rotulo(), fs.iter().filter(|f| f.estado == *e).count())),
    );
    s += &contagem(
        "Ativação",
        TipoAtivacao::value_variants().iter().map(|t| {
            let n = fs.iter().filter(|f| f.ativacao.tipo == *t).count();
            (t.rotulo(), n)
        }),
    );
    let total: usize = r.sozinhos.iter().map(|g| g.funcionalidades.len()).sum();
    let _ = writeln!(
        s,
        "\nO QUE FAZ SOZINHO, sem clique ({total} que gravam, usam a rede ou executam)"
    );
    for g in &r.sozinhos {
        let inicio = format!("  {:<8}", g.efeito.rotulo());
        let fim = format!(" ({})", g.funcionalidades.len());
        let livre = LARGURA - tamanho(&inicio) - tamanho(&fim);
        let _ = writeln!(s, "{inicio}{}{fim}", cortar(&g.frase, livre));
    }
    s.push_str(
        "\nMais: mapa --neste-pc | --tudo | --area driver | --efeito rede | --estado ativa\n\
         \x20     mapa --so-sozinhas | --sem-servico\n\
         \x20     mapa --nao-revisados | --busca TEXTO | --detalhe F-DRV-01 | --json | --help\n",
    );
    s
}

/// Marca curta do que não está simplesmente ativo.
fn marca_estado(e: EstadoCodigo) -> &'static str {
    match e {
        EstadoCodigo::Ativa => "",
        EstadoCodigo::AtivaSemCaminhoNaUi => "(sem tela) ",
        EstadoCodigo::DesligadaNaRelease => "(desligada) ",
        EstadoCodigo::SoDesenvolvedor => "(dev) ",
        EstadoCodigo::SoBuildDeTeste => "(teste) ",
        EstadoCodigo::CodigoSemUso => "(sem uso) ",
    }
}

/// Uma linha da lista.
fn linha(f: &Funcionalidade) -> String {
    let inicio = format!(
        "{} {:<9} {:<8} {:<7} ",
        if f.revisado { "[x]" } else { "[ ]" },
        f.id,
        f.ativacao.tipo.rotulo(),
        f.principal().rotulo()
    );
    let frase = format!("{}{}", marca_estado(f.estado), f.o_que_faz);
    let livre = LARGURA - tamanho(&inicio);
    format!("{inicio}{}", cortar(&frase, livre))
}

/// Uma linha por funcionalidade, agrupadas por área.
pub fn lista(fs: &[&Funcionalidade]) -> String {
    if fs.is_empty() {
        return "Nenhuma funcionalidade com esses filtros.\n".into();
    }
    let mut s = String::new();
    for a in Area::value_variants() {
        let da_area: Vec<_> = fs.iter().filter(|f| f.area == *a).collect();
        if da_area.is_empty() {
            continue;
        }
        let _ = writeln!(s, "{} ({})", a.rotulo(), da_area.len());
        for f in da_area {
            let _ = writeln!(s, "{}", linha(f));
        }
    }
    let _ = writeln!(
        s,
        "{} funcionalidade(s), {} não revisada(s). [x] = revisada.",
        fs.len(),
        fs.iter().filter(|f| !f.revisado).count()
    );
    s
}

/// Só as dadas, cada uma com o estado neste PC na linha de baixo.
pub fn neste_pc(fs: &[&Funcionalidade], pc: &NestePc) -> String {
    let mut s = String::new();
    if !pc.ao_vivo() {
        let motivo = pc.motivo.as_deref().unwrap_or_default();
        let mut partes = vec![motivo.to_owned()];
        partes.extend(pc.sem_disco.clone());
        if pc.fonte == Fonte::Disco && pc.cabecalho.is_some() {
            partes.push("abaixo, só o que o app anotou ter gravado".into());
        }
        paragrafo(
            &mut s,
            "Neste PC, não disponível: ",
            2,
            partes.join("; ").split_whitespace(),
        );
    }
    if fs.is_empty() {
        s.push_str("Nenhuma funcionalidade com efeito neste PC agora, com esses filtros.\n");
        return s;
    }
    for a in Area::value_variants() {
        let da_area: Vec<_> = fs.iter().filter(|f| f.area == *a).collect();
        if da_area.is_empty() {
            continue;
        }
        let _ = writeln!(s, "{} ({})", a.rotulo(), da_area.len());
        for f in da_area {
            let _ = writeln!(s, "{}", linha(f));
            let aqui = pc.aqui(f).resumo;
            paragrafo(&mut s, "      ", 6, aqui.split_whitespace());
        }
    }
    let _ = writeln!(s, "{} funcionalidade(s) com efeito neste PC.", fs.len());
    s
}

/// Tudo sobre cada uma, quebrado em [`LARGURA`].
pub fn detalhe(fs: &[&Funcionalidade], regras: &[Regra], pc: &NestePc) -> String {
    fs.iter()
        .map(|f| ficha(f, regras, pc))
        .collect::<Vec<_>>()
        .join("\n")
}

fn ficha(f: &Funcionalidade, regras: &[Regra], pc: &NestePc) -> String {
    const RECUO: usize = 12;
    let mut s = String::new();
    let mut campo = |nome: &str, texto: &str| {
        if !texto.is_empty() {
            paragrafo(
                &mut s,
                &format!("{nome:<RECUO$}"),
                RECUO,
                texto.split_whitespace(),
            );
        }
    };
    campo(&f.id, &f.o_que_faz);
    campo("Área", f.area.rotulo());
    campo(
        "Revisão",
        if f.revisado {
            "revisada"
        } else {
            "não revisada"
        },
    );
    campo("Estado", f.estado.rotulo());
    let aqui = pc.aqui(f);
    campo("Neste PC", &aqui.resumo);
    let repetido = aqui.itens.len() == 1 && aqui.itens[0].setting.is_none();
    for i in aqui.itens.iter().filter(|_| !repetido) {
        campo("", &linha_do_item(i));
    }
    let tipo = match f.ativacao.tipo {
        TipoAtivacao::Preferencia => "preferência",
        TipoAtivacao::Instalacao => "instalação",
        TipoAtivacao::SemCaminhoNaUi => "sem caminho na tela",
        TipoAtivacao::Desligada => "desligada",
        t => t.rotulo(),
    };
    campo("Ativação", &format!("{tipo}: {}", f.ativacao.texto));
    for e in &f.efeito {
        let separador = if e.onde.is_empty() { "" } else { ": " };
        campo(
            "Efeito",
            &format!("{}{separador}{}", e.tipo.rotulo(), e.onde),
        );
    }
    let quem: Vec<_> = f.executor.iter().map(|e| e.rotulo()).collect();
    campo("Executa", &quem.join("; "));
    campo("Desfaz", &f.desfaz.como);
    campo("Não desfaz", &f.desfaz.nao_desfaz);
    for d in &f.defeitos {
        campo("Defeito", &format!("{} ({})", d.texto, d.arquivo));
    }
    for r in regras_de(f, regras) {
        let status = if r.status == "estavel" {
            "estável"
        } else {
            &r.status
        };
        campo(
            "Regra",
            &format!("{} ({status}, {}): {}", r.id, r.arquivo, r.nome),
        );
        campo("  Motivo", &r.motivo);
        campo("  Valores", &r.aplicar.join("; "));
    }
    campo("Já foi", &f.apelidos.join(", "));
    campo("Ver também", &f.ver.join(", "));
    campo("Cobre", &f.cobre.join(", "));
    s
}

/// Um alvo e ajuste, com valores, motivo e falha.
fn linha_do_item(i: &nvt_ipc::ItemMapa) -> String {
    let mut s = format!("- {}", i.nome_alvo);
    if !i.nome_setting.is_empty() {
        let _ = write!(s, ", {}", i.nome_setting);
    } else if let Some(setting) = &i.setting {
        let _ = write!(s, ", {setting}");
    }
    let _ = write!(s, ": {}", neste_pc::rotulo(i.estado));
    let valores = neste_pc::transicoes(std::iter::once(i));
    if !valores.is_empty() {
        let _ = write!(s, ": {valores}");
    }
    if let Some(m) = &i.motivo {
        let _ = write!(s, " ({m})");
    }
    if let Some(aceite) = i.aceite {
        s.push_str(if aceite {
            " [aceita por você]"
        } else {
            " [sem o seu aceite]"
        });
    }
    if let Some(f) = i
        .falha
        .as_ref()
        .filter(|f| Some(&f.motivo) != i.motivo.as_ref())
    {
        let _ = write!(s, "; última falha: {}", f.motivo);
    }
    if let Some(t) = i.falha.as_ref().and_then(|f| f.quando_unix) {
        let agora = crate::nucleo::agora_unix();
        let _ = write!(s, ", {}", neste_pc::ha_quanto(agora, t));
    }
    s
}

/// JSON com a lista dada, as regras de cada uma e o estado neste PC.
pub fn json(
    r: &Registro,
    fs: &[&Funcionalidade],
    regras: &[Regra],
    pc: &NestePc,
) -> Result<String, String> {
    let erro = |e: serde_json::Error| format!("JSON: {e}");
    let mut itens = Vec::with_capacity(fs.len());
    for f in fs {
        let mut v = serde_json::to_value(f).map_err(erro)?;
        v["regras"] = json!(regras_de(f, regras).collect::<Vec<_>>());
        v["neste_pc"] = json!(pc.aqui(f));
        itens.push(v);
    }
    let v = json!({
        "versao": crate::VERSAO,
        "versao_schema": VERSAO_SCHEMA,
        "total": fs.len(),
        "nao_revisados": fs.iter().filter(|f| !f.revisado).count(),
        "sozinho": r.sozinhos,
        "neste_pc": pc,
        "funcionalidades": itens,
    });
    let mut s = serde_json::to_string_pretty(&v).map_err(erro)?;
    s.push('\n');
    Ok(s)
}
