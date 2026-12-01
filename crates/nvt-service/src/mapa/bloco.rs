//! `NESTE PC AGORA`: o bloco do resumo com o que está valendo neste PC.

use std::collections::BTreeSet;

use nvt_ipc::{CabecalhoMapa, CamadaMapa, EstadoMapa, ItemMapa, NivelAviso};

use super::mostrar::{LARGURA, cortar, paragrafo};
use super::neste_pc::{self, Fonte, NestePc};
use super::registro::Registro;

/// Máximo de linhas do bloco, além da linha em branco.
pub const LINHAS: usize = 18;
const AVISOS: usize = 2;
const NADA_MUDADO: &str = "nada mudado pelo app";
/// Coluna do texto de um item.
const RECUO: usize = 13;
/// Máximo de linhas de um item: só mensagens e listas de valores enormes passam
/// disso, nunca a frase do ajuste.
const LINHAS_DO_ITEM: usize = 4;

/// Um item do bloco, quebrado em linhas de [`LARGURA`] colunas.
fn linha(rotulo: &str, texto: &str) -> String {
    let palavras: Vec<String> = texto
        .split_whitespace()
        .map(|p| cortar(p, LARGURA - RECUO - 1))
        .collect();
    let mut s = String::new();
    paragrafo(
        &mut s,
        &format!("  {rotulo:<10} "),
        RECUO,
        palavras.iter().map(String::as_str),
    );
    let mut linhas: Vec<String> = s.lines().map(str::to_owned).collect();
    if linhas.len() > LINHAS_DO_ITEM {
        linhas.truncate(LINHAS_DO_ITEM);
        let ultima = &mut linhas[LINHAS_DO_ITEM - 1];
        *ultima = cortar(&format!("{ultima} …"), LARGURA);
    }
    linhas.join("\n")
}

fn altura(itens: &[String]) -> usize {
    itens.iter().map(|i| i.lines().count()).sum()
}

fn camada(c: CamadaMapa) -> &'static str {
    match c {
        CamadaMapa::Driver => "Driver",
        CamadaMapa::Windows => "Windows",
        CamadaMapa::ArquivoJogo => "Jogos",
    }
}

/// Itens agrupados pelo que o bloco mostra num item: a regra, a preferência ou,
/// sem elas (trava fora do plano), o ajuste.
struct Grupo<'a> {
    camada: CamadaMapa,
    chave: &'a str,
    itens: Vec<&'a ItemMapa>,
}

fn grupos(itens: &[ItemMapa]) -> Vec<Grupo<'_>> {
    let mut v: Vec<Grupo<'_>> = Vec::new();
    for i in itens {
        let nome = Some(i.nome_setting.as_str()).filter(|n| !n.is_empty());
        let chave = i.regra.as_deref().or(i.preferencia.as_deref()).or(nome);
        let chave = chave.unwrap_or("ajuste");
        match v
            .iter_mut()
            .find(|g| g.camada == i.camada && g.chave == chave)
        {
            Some(g) => g.itens.push(i),
            None => v.push(Grupo {
                camada: i.camada,
                chave,
                itens: vec![i],
            }),
        }
    }
    v
}

impl Grupo<'_> {
    /// A frase simples do registro para a regra, ou a da preferência.
    fn nome(&self, registro: &Registro) -> String {
        match (self.chave, self.camada) {
            ("limite_fps", _) => "Limite de FPS".into(),
            (id, CamadaMapa::Driver) if id.starts_with("jogo-") => {
                "Limite do driver desligado onde o jogo já limita".into()
            }
            (id, _) => registro
                .funcionalidades
                .iter()
                .find(|f| f.chaves("regra").any(|r| r == id))
                .map_or_else(|| id.to_owned(), |f| f.o_que_faz.clone()),
        }
    }

    fn com(&self, filtro: impl Fn(&ItemMapa) -> bool) -> Vec<&ItemMapa> {
        self.itens.iter().copied().filter(|i| filtro(i)).collect()
    }

    /// `nome (3 de 5 jogos)`.
    fn nome_e_alvos(&self, registro: &Registro, destes: &[&ItemMapa]) -> String {
        let de_jogo = |i: &&ItemMapa| !matches!(i.alvo.as_str(), "global" | "windows" | "jogos");
        let nomes = |v: &[&'_ ItemMapa]| -> BTreeSet<String> {
            v.iter()
                .copied()
                .filter(de_jogo)
                .map(|i| i.nome_alvo.clone())
                .collect()
        };
        let (a, b) = (nomes(destes), nomes(&self.itens));
        let destes = a.iter().map(String::as_str).collect();
        let todos = b.iter().map(String::as_str).collect();
        match neste_pc::alvos(&destes, &todos) {
            onde if onde.is_empty() => self.nome(registro),
            onde => format!("{} ({onde})", self.nome(registro)),
        }
    }
}

/// O bloco, com no máximo [`LINHAS`] linhas de [`LARGURA`] colunas.
pub fn bloco(pc: &NestePc, registro: &Registro) -> String {
    let grupos = grupos(&pc.itens);
    let mut topo: Vec<String> = cabecalho(pc);
    let mut fim: Vec<String> = Vec::new();
    for e in [
        EstadoMapa::Falhou,
        EstadoMapa::PendenteJogoAberto,
        EstadoMapa::Pendente,
        EstadoMapa::Pausado,
        EstadoMapa::Travado,
    ] {
        fim.extend(linha_de_estado(&grupos, registro, e));
    }
    let esperam = grupos
        .iter()
        .filter(|g| g.itens.iter().any(|i| i.estado == EstadoMapa::SemAceite))
        .count();
    if esperam > 0 {
        fim.push(linha(
            "Sem aceite",
            &format!("{esperam} experimental(is) que se aplica(m) aqui e espera(m) o seu aceite"),
        ));
    }
    if let Some(c) = &pc.cabecalho {
        fim.extend(avisos(c));
    }
    let mut valendo = Vec::new();
    for c in [
        CamadaMapa::Driver,
        CamadaMapa::Windows,
        CamadaMapa::ArquivoJogo,
    ] {
        valendo.extend(linhas_da_camada(pc, &grupos, registro, c));
    }
    // A camada sem leitura ou sem mudança vem primeiro, para não cair no "e mais".
    valendo.sort_by_key(|l| !(l.contains("não disponível") || l.ends_with(NADA_MUDADO)));
    let livre = LINHAS.saturating_sub(altura(&topo) + altura(&fim));
    if altura(&valendo) > livre {
        let mut cabem = valendo.len();
        while cabem > 0 && altura(&valendo[..cabem]) >= livre {
            cabem -= 1;
        }
        let sobra = valendo.len() - cabem;
        valendo.truncate(cabem);
        valendo.push(linha(
            "",
            &format!("e mais {sobra}: nvt-service mapa --neste-pc"),
        ));
    }
    topo.extend(valendo);
    topo.extend(fim);
    let topo = topo.join("\n");
    let topo: Vec<&str> = topo.lines().take(LINHAS).collect();
    let mut s = topo.join("\n");
    s.push('\n');
    s
}

/// Título e situação geral, em até três linhas.
fn cabecalho(pc: &NestePc) -> Vec<String> {
    const TITULO: &str = "NESTE PC AGORA:";
    let mut partes: Vec<String> = Vec::new();
    match (pc.fonte, &pc.cabecalho) {
        (Fonte::Nenhuma, _) => partes.push(neste_pc::SO_REGISTRO.into()),
        (Fonte::Servico, Some(c)) => {
            partes.extend(situacao(c));
            let e = &c.estado;
            partes.push(
                if e.agente.presente {
                    "agente rodando"
                } else {
                    "agente parado"
                }
                .into(),
            );
            partes.push(match &e.driver {
                Some(d) => format!("driver {}", d.versao),
                None => "sem driver".into(),
            });
            partes.extend(e.gpu.as_ref().map(|g| g.nome.clone()));
            partes.push(format!("{} jogo(s)", e.jogos));
            if c.somente_leitura {
                partes.push("serviço em somente leitura".into());
            }
        }
        _ => {
            let motivo = pc.motivo.as_deref().unwrap_or_default();
            partes.push(format!("não disponível ({motivo})"));
        }
    }
    let mut texto = String::new();
    let tudo = partes.join("; ");
    paragrafo(
        &mut texto,
        &format!("{TITULO} "),
        2,
        tudo.split_whitespace(),
    );
    let mut v: Vec<String> = texto.lines().map(|l| cortar(l, LARGURA)).take(3).collect();
    if pc.fonte == Fonte::Disco {
        let registro = match (&pc.cabecalho, &pc.sem_disco) {
            (None, Some(m)) | (Some(_), Some(m)) => m.clone(),
            (Some(c), None) => {
                let n = pc.itens.iter().filter(|i| registrado(i)).count();
                format!(
                    "{}; {n} ajuste(s) gravado(s) pelo app no driver, sem conferir",
                    situacao(c).join("; ")
                )
            }
            (None, None) => String::new(),
        };
        v.push(linha("Registro", &registro));
    }
    v
}

/// Pausa e Desfazer.
fn situacao(c: &CabecalhoMapa) -> Vec<String> {
    let mut v = vec![match c.estado.motivo_pausa {
        Some(m) => format!("ajustes {}", crate::nucleo::texto_pausa(m)),
        None => "ajustes automáticos ligados".into(),
    }];
    v.extend(
        c.estado
            .restauracao
            .as_ref()
            .map(|r| neste_pc::texto_desfazer(c, r)),
    );
    v
}

fn linhas_da_camada(
    pc: &NestePc,
    grupos: &[Grupo<'_>],
    registro: &Registro,
    c: CamadaMapa,
) -> Vec<String> {
    if pc.fonte == Fonte::Nenhuma {
        return Vec::new();
    }
    let valendo = |i: &ItemMapa| match pc.fonte {
        Fonte::Servico => i.estado == EstadoMapa::Aplicado || registrado(i),
        _ => registrado(i),
    };
    let mut v = Vec::new();
    for g in grupos.iter().filter(|g| g.camada == c) {
        let itens = g.com(valendo);
        if itens.is_empty() {
            continue;
        }
        let texto = format!(
            "{}: {}",
            g.nome_e_alvos(registro, &itens),
            neste_pc::transicoes(itens.iter().copied())
        );
        v.push(linha(camada(c), &texto));
    }
    if let Some(m) = pc.camada_fora(c).filter(|_| pc.ao_vivo()) {
        v.insert(0, linha(camada(c), &format!("não disponível: {m}")));
    } else if !pc.ao_vivo() {
        if v.is_empty() {
            v.push(linha(
                camada(c),
                "não disponível sem o serviço (motivo acima)",
            ));
        }
    } else if v.is_empty() {
        v.push(linha(camada(c), NADA_MUDADO));
    }
    v
}

/// Sem leitura agora, mas o registro diz que o app gravou.
fn registrado(i: &ItemMapa) -> bool {
    i.estado == EstadoMapa::NaoDisponivel && i.depois.is_some()
}

fn linha_de_estado(grupos: &[Grupo<'_>], registro: &Registro, e: EstadoMapa) -> Option<String> {
    let rotulo = match e {
        EstadoMapa::Falhou => "Falhou",
        EstadoMapa::PendenteJogoAberto | EstadoMapa::Pendente => "Pendente",
        EstadoMapa::Pausado => "Pausado",
        _ => "Travado",
    };
    let destes: Vec<(String, Vec<&ItemMapa>)> = grupos
        .iter()
        .filter_map(|g| {
            let itens = g.com(|i| i.estado == e);
            (!itens.is_empty()).then(|| (g.nome_e_alvos(registro, &itens), itens))
        })
        .collect();
    let (nome, itens) = destes.first()?;
    let outros = match destes.len() {
        1 => String::new(),
        n => format!("{n} ajustes, como "),
    };
    let detalhe = match e {
        EstadoMapa::Travado => {
            let mut valores = neste_pc::transicoes(itens.iter().copied());
            if let Some(t) = neste_pc::travado_em(itens.iter().copied()) {
                valores += &format!("; {t}");
            }
            Some(valores)
        }
        _ => itens.iter().find_map(|i| i.motivo.clone()),
    };
    let detalhe = detalhe.filter(|d| !d.is_empty());
    let detalhe = detalhe.map_or_else(String::new, |d| format!(": {d}"));
    Some(linha(rotulo, &format!("{outros}{nome}{detalhe}")))
}

fn avisos(c: &CabecalhoMapa) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(t) = neste_pc::texto_atualizacao(c) {
        v.push(linha("Atualização", &t));
    }
    let e = &c.estado;
    if let Some(a) = e.alertas_deriva.last() {
        v.push(linha(
            "Por fora",
            &format!(
                "{} mudança(s) vista(s), como {} em {}",
                e.alertas_deriva.len(),
                a.nome_legivel,
                a.perfil
            ),
        ));
    }
    for a in e.avisos.iter().take(AVISOS) {
        let rotulo = match a.nivel {
            NivelAviso::Erro => "Erro",
            NivelAviso::Atencao => "Atenção",
            NivelAviso::Info => "Aviso",
        };
        v.push(linha(rotulo, &a.mensagem));
    }
    let resto = e.avisos.len().saturating_sub(AVISOS) + c.omitidos as usize;
    if resto > 0 {
        v.push(linha(
            "",
            &format!("e mais {resto} aviso(s): nvt-service mapa --json"),
        ));
    }
    v
}
