//! Estado de cada funcionalidade neste PC, pelo serviço em execução ou, sem
//! ele, pelo registro salvo em disco. Nada é gravado: ao serviço só vai
//! `ObterMapa` ([`Pedido`] é a lista inteira), e o disco é aberto somente
//! leitura.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nvt_ipc::pipe::{Cliente, ConfigCliente};
use nvt_ipc::{
    CabecalhoMapa, CamadaMapa, DisponibilidadeMapa, ErroIpc, EstadoMapa, ItemMapa, MotivoPausa,
    PaginaMapa, Requisicao, Resposta,
};
use serde::Serialize;

use crate::nucleo::{
    EstadoServico, LeituraServico, TRAVADO_EM, agora_unix, mapa_sem_driver, texto_adiamento,
    texto_pausa,
};

use super::registro::Funcionalidade;

/// Motivo de quem pediu só o registro.
pub const SO_REGISTRO: &str = "não consultado (--sem-servico)";
/// Sem fonte ao vivo: nada é inventado.
const SEM_FONTE: &str = "não há leitura ao vivo para esta funcionalidade";
/// Tentativas de ler todas as páginas sem o estado mudar no meio.
const TENTATIVAS: u32 = 3;

// ── Serviço ────────────────────────────────────────────────────────────────

/// Tudo o que este comando pode pedir ao serviço.
enum Pedido {
    Mapa { inicio: u32 },
}

impl From<Pedido> for Requisicao {
    fn from(p: Pedido) -> Self {
        match p {
            Pedido::Mapa { inicio } => Self::ObterMapa { inicio },
        }
    }
}

/// O serviço atende um pedido por conexão.
struct Servico<'a> {
    pipe: &'a str,
    cfg: &'a ConfigCliente,
}

impl Servico<'_> {
    fn pedir(&self, p: Pedido) -> Result<PaginaMapa, String> {
        let resposta =
            Cliente::conectar(self.pipe, self.cfg).and_then(|mut c| c.requisitar(&p.into()));
        match resposta {
            Ok(Resposta::Mapa(pagina)) => Ok(*pagina),
            Ok(Resposta::Erro { mensagem, .. }) => Err(format!("o serviço recusou: {mensagem}")),
            Ok(_) => Err("o serviço respondeu outra coisa".into()),
            Err(e) => Err(texto_erro(&e)),
        }
    }

    /// Todas as páginas; `None` se o estado mudou no meio.
    fn ler_tudo(&self) -> Result<Option<(CabecalhoMapa, Vec<ItemMapa>)>, String> {
        let primeira = self.pedir(Pedido::Mapa { inicio: 0 })?;
        let marca = primeira.marca;
        let (cabecalho, mut itens, mut proximo) =
            (primeira.cabecalho, primeira.itens, primeira.proximo);
        while let Some(inicio) = proximo {
            let p = self.pedir(Pedido::Mapa { inicio })?;
            if p.marca != marca || p.inicio != inicio || p.itens.is_empty() {
                return Ok(None);
            }
            itens.extend(p.itens);
            proximo = p.proximo.filter(|n| *n > inicio);
        }
        Ok(Some((cabecalho, itens)))
    }
}

pub(super) fn texto_erro(e: &ErroIpc) -> String {
    match e {
        ErroIpc::ServicoIndisponivel => "o serviço não está rodando".into(),
        ErroIpc::VersaoIncompativel { recebida, esperada } => format!(
            "o serviço instalado é mais {} que este comando: fala o protocolo {recebida}, não o \
             {esperada}",
            if *recebida < u64::from(*esperada) {
                "antigo"
            } else {
                "novo"
            }
        ),
        ErroIpc::ServidorNaoConfiavel => {
            "quem atende no lugar do serviço não é uma conta do Windows; nada foi pedido".into()
        }
        outro => format!("a conversa com o serviço falhou ({outro})"),
    }
}

fn ler_do_servico(
    pipe: &str,
    cfg: &ConfigCliente,
) -> Result<(CabecalhoMapa, Vec<ItemMapa>), String> {
    let s = Servico { pipe, cfg };
    for _ in 0..TENTATIVAS {
        if let Some(r) = s.ler_tudo()? {
            return Ok(r);
        }
    }
    Err("o estado mudou a cada leitura; tente de novo".into())
}

// ── Registro em disco ──────────────────────────────────────────────────────

struct DoDisco {
    cabecalho: CabecalhoMapa,
    itens: Vec<ItemMapa>,
    /// O registro do serviço (pausa, Desfazer) pôde ser lido?
    servico: Result<(), String>,
}

/// O que o app deixou salvo em `dir`, sem criar nem mudar nada.
fn ler_do_disco(dir: &Path, motivo: &str) -> Result<DoDisco, String> {
    match std::fs::metadata(dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err("a pasta de dados não é uma pasta".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err("não há dados salvos neste PC".into());
        }
        Err(e) => return Err(format!("a pasta de dados não pôde ser lida ({e})")),
    }
    nvt_engine::Armazem::abrir_somente_leitura(dir)
        .map_err(|e| format!("os dados salvos não puderam ser lidos ({e})"))?;
    let regras = nvt_core::ConjuntoRegras::embutido().map_err(|e| e.to_string())?;
    let (estado, leitura) = EstadoServico::ler(dir);
    let (estado, servico) = match leitura {
        LeituraServico::Perdido(m) => (EstadoServico::default(), Err(m)),
        _ => (estado, Ok(())),
    };
    let parte = mapa_sem_driver(&estado, dir, &regras, motivo);
    let mut itens = parte.itens;
    itens.extend(crate::usuario::itens_sem_sessao(motivo));
    let camadas = [
        CamadaMapa::Driver,
        CamadaMapa::Windows,
        CamadaMapa::ArquivoJogo,
    ]
    .map(|camada| DisponibilidadeMapa {
        camada,
        motivo: Some(motivo.to_owned()),
    });
    Ok(DoDisco {
        cabecalho: CabecalhoMapa {
            estado: parte.estado,
            gerado_unix: agora_unix(),
            driver_lido_unix: None,
            varredura_unix: None,
            somente_leitura: false,
            camadas: camadas.into(),
            modo_limpeza: nvt_manutencao::MODO_LIMPEZA,
            limpeza: vec![],
            partidas: false,
            omitidos: 0,
        },
        itens,
        servico,
    })
}

// ── Resultado ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fonte {
    /// Só o registro das funcionalidades (`--sem-servico`).
    Nenhuma,
    Servico,
    /// Sem o serviço: os dados salvos, sem conferir nada.
    Disco,
}

/// O que se sabe deste PC.
#[derive(Debug, Clone, Serialize)]
pub struct NestePc {
    pub fonte: Fonte,
    /// Por que não veio do serviço.
    pub motivo: Option<String>,
    /// Por que os dados salvos não foram lidos (só sem o serviço).
    pub sem_disco: Option<String>,
    pub cabecalho: Option<CabecalhoMapa>,
    #[serde(skip)]
    pub itens: Vec<ItemMapa>,
}

/// Uma funcionalidade neste PC.
#[derive(Debug, Clone, Serialize)]
pub struct Aqui<'a> {
    pub disponivel: bool,
    /// Frase curta, com os alvos agregados.
    pub resumo: String,
    /// Muda algo neste PC agora (ou está para mudar, falhou, foi travado)?
    pub efeito: bool,
    pub itens: Vec<&'a ItemMapa>,
}

impl NestePc {
    /// Só o registro: nada é consultado.
    pub fn so_registro() -> Self {
        Self {
            fonte: Fonte::Nenhuma,
            motivo: Some(SO_REGISTRO.into()),
            sem_disco: None,
            cabecalho: None,
            itens: Vec::new(),
        }
    }

    /// Pergunta ao serviço em `pipe`; sem ele, lê os dados salvos em `dir`.
    pub fn consultar(pipe: &str, dir: &Path) -> Self {
        Self::consultar_com(pipe, dir, &ConfigCliente::default())
    }

    pub(super) fn consultar_com(pipe: &str, dir: &Path, cfg: &ConfigCliente) -> Self {
        let motivo = match ler_do_servico(pipe, cfg) {
            Ok((cabecalho, itens)) => {
                return Self {
                    fonte: Fonte::Servico,
                    motivo: None,
                    sem_disco: None,
                    cabecalho: Some(cabecalho),
                    itens,
                };
            }
            Err(m) => m,
        };
        match ler_do_disco(dir, &motivo) {
            Ok(d) => Self {
                fonte: Fonte::Disco,
                motivo: Some(motivo),
                sem_disco: d
                    .servico
                    .err()
                    .map(|m| format!("o registro do serviço não pôde ser lido ({m})")),
                cabecalho: Some(d.cabecalho),
                itens: d.itens,
            },
            Err(sem_disco) => {
                let regras = nvt_core::ConjuntoRegras::embutido();
                let vazio = nvt_engine::Armazem::em_memoria();
                let mut itens = regras
                    .map(|r| crate::nucleo::itens_do_registro(&vazio, &r, &motivo))
                    .unwrap_or_default();
                itens.extend(crate::usuario::itens_sem_sessao(&motivo));
                Self {
                    fonte: Fonte::Disco,
                    motivo: Some(motivo),
                    sem_disco: Some(sem_disco),
                    cabecalho: None,
                    itens,
                }
            }
        }
    }

    /// Veio do serviço, agora?
    pub fn ao_vivo(&self) -> bool {
        self.fonte == Fonte::Servico
    }

    /// Por que a camada não pode ser lida agora.
    pub fn camada_fora(&self, camada: CamadaMapa) -> Option<&str> {
        let camadas = &self.cabecalho.as_ref()?.camadas;
        camadas
            .iter()
            .find(|c| c.camada == camada)?
            .motivo
            .as_deref()
    }

    /// Os itens que a funcionalidade explica.
    pub fn itens_de<'a>(&'a self, f: &'a Funcionalidade) -> Vec<&'a ItemMapa> {
        self.itens
            .iter()
            .filter(|i| match especial(i) {
                Some(id) => f.id == id,
                None => f.chaves("regra").any(|r| i.regra.as_deref() == Some(r)),
            })
            .collect()
    }

    pub fn aqui<'a>(&'a self, f: &'a Funcionalidade) -> Aqui<'a> {
        let itens = self.itens_de(f);
        let vivo = self.ao_vivo();
        // As travas contam também as que estão nas regras: vale a conta.
        if !itens.is_empty() && !(vivo && f.id == TRAVAS) {
            return Aqui {
                disponivel: vivo,
                resumo: agregar(&itens),
                efeito: itens.iter().any(|i| tem_efeito(i)),
                itens,
            };
        }
        let fonte = self.cabecalho.as_ref().filter(|_| vivo);
        let (disponivel, resumo, efeito) = match fonte.map(|c| self.ao_vivo_de(&f.id, c)) {
            Some(Some((texto, efeito))) => (true, texto, efeito),
            Some(None) => (false, SEM_FONTE.to_owned(), false),
            None => {
                let motivo = self.motivo.as_deref().unwrap_or(SEM_FONTE);
                let texto = match self.fonte {
                    Fonte::Nenhuma => motivo.to_owned(),
                    _ => format!("não disponível: {motivo}"),
                };
                (false, texto, false)
            }
        };
        Aqui {
            disponivel,
            resumo,
            efeito,
            itens,
        }
    }

    /// O que se sabe agora de uma funcionalidade que não é regra, e se muda algo
    /// neste PC. Só o que tem fonte; o resto é `None`.
    fn ao_vivo_de(&self, id: &str, c: &CabecalhoMapa) -> Option<(String, bool)> {
        use nvt_ipc::{MotivoPendente, Qualidade};
        let e = &c.estado;
        let ha = |t: u64| ha_quanto(c.gerado_unix, t);
        let pausa_por = |m: MotivoPausa| {
            if e.motivo_pausa == Some(m) {
                (format!("ajustes {}", texto_pausa(m)), true)
            } else {
                ("não está pausado por isso".to_owned(), false)
            }
        };
        let travados = |camada| {
            let n = self
                .itens
                .iter()
                .filter(|i| i.camada == camada && i.estado == EstadoMapa::Travado)
                .count();
            match (n, self.camada_fora(camada)) {
                (0, None) => ("nada travado".to_owned(), false),
                (0, Some(m)) => (format!("não disponível: {m}"), false),
                (n, None) => (format!("{n} ajuste(s) travado(s)"), true),
                (n, Some(m)) => (
                    format!("{n} ajuste(s) travado(s), sem conferir agora ({m})"),
                    true,
                ),
            }
        };
        let perfil = |q: Qualidade| {
            let em_uso = e.preferencias.qualidade == q;
            let texto = if em_uso { "em uso" } else { "não escolhido" };
            (texto.to_owned(), em_uso)
        };
        Some(match id {
            "F-DRV-01" => match &e.ultima_aplicacao {
                Some(u) => (
                    format!(
                        "última gravação {}: {} ajuste(s), {} falha(s)",
                        ha(u.quando_unix),
                        u.mudancas,
                        u.falhas
                    ),
                    true,
                ),
                None => ("o app ainda não gravou no driver".into(), false),
            },
            "F-DRV-09" | "F-DRV-17" => match e.alertas_deriva.len() {
                0 => ("nenhuma mudança por fora vista".into(), false),
                n => (format!("{n} mudança(s) por fora vista(s)"), true),
            },
            TRAVAS => travados(CamadaMapa::Driver),
            "F-WIN-06" => travados(CamadaMapa::Windows),
            "F-WIN-07" => travados(CamadaMapa::ArquivoJogo),
            "F-DRV-18" | "F-SRV-131" => match &e.restauracao {
                None => ("nenhum Desfazer pendente".into(), false),
                Some(r) => (texto_desfazer(c, r), true),
            },
            "F-WIN-30" if !e.agente.presente => (
                "não disponível: o agente não está rodando nesta sessão".into(),
                false,
            ),
            "F-WIN-30" if e.agente.restauracao_pendente => {
                ("o agente ainda vai devolver o que falta".into(), true)
            }
            "F-WIN-30" => ("nenhum Desfazer pendente".into(), false),
            "F-DRV-22" => perfil(Qualidade::Desempenho),
            "F-DRV-23" => perfil(Qualidade::Equilibrado),
            "F-DRV-24" => perfil(Qualidade::Qualidade),
            "F-DRV-25" | "F-DRV-26" => match e.preferencias.limite_fps {
                Some(n) => (format!("limite escolhido: {n} FPS"), id == "F-DRV-25"),
                None => ("nenhum limite escolhido".into(), id == "F-DRV-26"),
            },
            "F-DRV-35" => ("nenhum limite do driver desligado por isso".into(), false),
            "F-SRV-08" => match &e.adiamento {
                Some(a) => (texto_adiamento(a), true),
                None => ("nada esperando jogo fechar".into(), false),
            },
            "F-SRV-10" => match e.motivo_pausa {
                Some(m) => (format!("ajustes {}", texto_pausa(m)), true),
                None => ("ajustes automáticos ligados".into(), false),
            },
            "F-SRV-127" => pausa_por(MotivoPausa::ResetExterno),
            "F-SRV-130" => pausa_por(MotivoPausa::EstadoPerdido),
            "F-SRV-134" => match e.avisos.len() {
                0 => ("nenhum aviso".into(), false),
                n => (format!("{n} aviso(s): {}", e.avisos[0].mensagem), true),
            },
            "F-WIN-01" | "F-SRV-88" => {
                let texto = if e.agente.presente {
                    "o agente está rodando nesta sessão"
                } else {
                    "o agente não está rodando nesta sessão"
                };
                (texto.into(), e.agente.presente && id == "F-WIN-01")
            }
            "F-DET-01" | "F-DET-02" => match c.varredura_unix {
                Some(t) => (
                    format!("última procura {}: {} jogo(s)", ha(t), e.jogos),
                    false,
                ),
                None => ("ainda não procurou jogos".into(), false),
            },
            "F-ATU-01" => {
                let ultima = match e.atualizacao.ultima_verificacao_unix {
                    Some(t) => format!("última consulta {}", ha(t)),
                    None => "ainda não consultou".into(),
                };
                let erro = match &e.atualizacao.erro_verificacao {
                    Some(x) => format!("; com erro: {}", texto_erro_verificacao(*x)),
                    None => String::new(),
                };
                (format!("{ultima}{erro}"), false)
            }
            "F-ATU-04" => match &e.atualizacao.pendente {
                Some(p) if p.motivo == MotivoPendente::Baixando => {
                    (format!("baixando a v{}", p.versao), true)
                }
                _ => ("nada baixando".into(), false),
            },
            "F-ATU-05" => texto_atualizacao(c)
                .map_or_else(|| ("nenhuma versão esperando".into(), false), |t| (t, true)),
            "F-SRV-93" => {
                use nvt_ipc::ModoLimpeza as M;
                let modo = match c.modo_limpeza {
                    M::Desligada => "limpeza desligada",
                    M::Simulacao => "limpeza só simulada",
                    M::Ativa => "limpeza ligada",
                };
                (modo.into(), c.modo_limpeza == M::Ativa)
            }
            "F-SRV-95" => {
                let texto = if c.partidas {
                    "este build grava partidas"
                } else {
                    "não existe neste build"
                };
                (texto.into(), c.partidas)
            }
            _ => return None,
        })
    }
}

/// A funcionalidade das travas do driver.
const TRAVAS: &str = "F-DRV-10";

/// IDs com leitura ao vivo fora das regras (para o teste conferir).
#[cfg(test)]
pub(super) const COM_FONTE: &[&str] = &[
    "F-DRV-01",
    "F-DRV-09",
    "F-DRV-10",
    "F-DRV-17",
    "F-DRV-18",
    "F-DRV-22",
    "F-DRV-23",
    "F-DRV-24",
    "F-DRV-25",
    "F-DRV-26",
    "F-DRV-35",
    "F-SRV-08",
    "F-SRV-10",
    "F-SRV-88",
    "F-SRV-93",
    "F-SRV-95",
    "F-SRV-127",
    "F-SRV-130",
    "F-SRV-131",
    "F-SRV-134",
    "F-WIN-01",
    "F-WIN-06",
    "F-WIN-07",
    "F-WIN-30",
    "F-DET-01",
    "F-DET-02",
    "F-ATU-01",
    "F-ATU-04",
    "F-ATU-05",
];

/// Itens do driver que não são de uma regra: o limite escolhido pela pessoa, o
/// do driver desligado por um limite no jogo (F3-13) e a trava fora do plano.
fn especial(i: &ItemMapa) -> Option<&'static str> {
    if i.camada == CamadaMapa::Driver
        && i.estado == EstadoMapa::Travado
        && i.regra.is_none()
        && i.preferencia.is_none()
    {
        return Some(TRAVAS);
    }
    let limite = i.camada == CamadaMapa::Driver
        && i.preferencia.as_deref() == Some("limite_fps")
        && i.regra.as_ref().is_none_or(|r| r.starts_with("jogo-"));
    limite.then_some(if i.alvo == crate::nucleo::PERFIL_GLOBAL {
        "F-DRV-25"
    } else {
        "F-DRV-35"
    })
}

/// O app mudou, vai mudar, tentou e não conseguiu ou foi impedido?
pub fn tem_efeito(i: &ItemMapa) -> bool {
    use EstadoMapa as E;
    match i.estado {
        E::Aplicado | E::PendenteJogoAberto | E::Pendente | E::Falhou | E::Travado | E::Pausado => {
            true
        }
        // Sem o serviço: gravado pelo app, segundo o registro dele.
        E::NaoDisponivel => i.depois.is_some(),
        E::JaEstava | E::NaoSeAplica | E::SemAceite => false,
    }
}

pub fn rotulo(e: EstadoMapa) -> &'static str {
    match e {
        EstadoMapa::Aplicado => "aplicado pelo app",
        EstadoMapa::JaEstava => "já estava no valor",
        EstadoMapa::PendenteJogoAberto => "espera jogo fechar",
        EstadoMapa::Pendente => "pendente",
        EstadoMapa::Falhou => "falhou",
        EstadoMapa::Travado => "travado",
        EstadoMapa::NaoSeAplica => "não se aplica",
        EstadoMapa::SemAceite => "sem aceite",
        EstadoMapa::Pausado => "pausado",
        EstadoMapa::NaoDisponivel => "não disponível",
    }
}

/// Com mais de um ajuste no mesmo alvo, o que decide o estado dele.
fn peso(e: EstadoMapa) -> u8 {
    match e {
        EstadoMapa::Falhou => 0,
        EstadoMapa::PendenteJogoAberto => 1,
        EstadoMapa::Pendente => 2,
        EstadoMapa::Pausado => 3,
        EstadoMapa::Travado => 4,
        EstadoMapa::Aplicado => 5,
        EstadoMapa::JaEstava => 6,
        EstadoMapa::SemAceite => 7,
        EstadoMapa::NaoDisponivel => 8,
        EstadoMapa::NaoSeAplica => 9,
    }
}

fn alvo_unico(i: &ItemMapa) -> bool {
    matches!(i.alvo.as_str(), "global" | "windows" | "jogos")
}

/// `3 de 5 jogos`, o nome do único jogo ou nada (global e Windows).
pub fn alvos(destes: &BTreeSet<&str>, todos: &BTreeSet<&str>) -> String {
    match (destes.len(), todos.len()) {
        (_, 0) => String::new(),
        (1, 1) => destes.iter().next().copied().unwrap_or_default().to_owned(),
        (n, total) => format!("{n} de {total} jogos"),
    }
}

/// `antes -> depois`, sem repetir; os do mesmo `antes` saem juntos (`a -> b, c`).
pub fn transicoes<'a>(itens: impl Iterator<Item = &'a ItemMapa>) -> String {
    let mut grupos: Vec<(String, Vec<String>)> = Vec::new();
    for i in itens {
        let (inicio, fim) = match (i.estado, &i.antes, &i.depois) {
            (EstadoMapa::JaEstava, _, Some(d)) => (String::new(), d.clone()),
            (EstadoMapa::Travado, Some(a), Some(d)) => {
                (String::new(), format!("fica {a} (o app poria {d})"))
            }
            (EstadoMapa::Travado, Some(a), None) => (String::new(), format!("fica {a}")),
            // Valor de agora desconhecido: o do app não pode parecer aplicado.
            (EstadoMapa::Travado, None, Some(d)) => {
                (String::new(), format!("fica como está (o app poria {d})"))
            }
            (_, Some(a), Some(d)) => (format!("{a} -> "), d.clone()),
            (_, None, Some(d)) => ("-> ".to_owned(), d.clone()),
            _ => continue,
        };
        match grupos.iter_mut().find(|(g, _)| *g == inicio) {
            Some((_, fins)) if fins.contains(&fim) => {}
            Some((_, fins)) => fins.push(fim),
            None => grupos.push((inicio, vec![fim])),
        }
    }
    let partes: Vec<_> = grupos
        .iter()
        .map(|(inicio, fins)| format!("{inicio}{}", fins.join(", ")))
        .collect();
    partes.join("; ")
}

/// O que a pessoa tinha travado, nos ajustes que agora têm outro valor.
pub fn travado_em<'a>(itens: impl Iterator<Item = &'a ItemMapa>) -> Option<String> {
    let mut valores: Vec<&str> = Vec::new();
    for i in itens.filter(|i| i.estado == EstadoMapa::Travado) {
        let motivo = i.motivo.as_deref().unwrap_or_default();
        let Some(resto) = motivo.strip_prefix(TRAVADO_EM) else {
            continue;
        };
        let valor = resto.split("; ").next().unwrap_or(resto);
        if !valores.contains(&valor) {
            valores.push(valor);
        }
    }
    (!valores.is_empty()).then(|| format!("{TRAVADO_EM}{}", valores.join(", ")))
}

/// Estado de uma funcionalidade, com os alvos agregados:
/// `aplicado pelo app em 3 de 5 jogos: a -> b; não se aplica em 2 de 5 jogos: motivo`.
pub fn agregar(itens: &[&ItemMapa]) -> String {
    // O estado de cada alvo é o mais importante entre os ajustes dele.
    let mut por_alvo: BTreeMap<(CamadaMapa, &str), EstadoMapa> = BTreeMap::new();
    for i in itens {
        let e = por_alvo
            .entry((i.camada, i.nome_alvo.as_str()))
            .or_insert(i.estado);
        if peso(i.estado) < peso(*e) {
            *e = i.estado;
        }
    }
    let todos: BTreeSet<&str> = itens
        .iter()
        .filter(|i| !alvo_unico(i))
        .map(|i| i.nome_alvo.as_str())
        .collect();
    let mut estados: Vec<EstadoMapa> = por_alvo.values().copied().collect();
    estados.sort_by_key(|e| peso(*e));
    estados.dedup();
    let mut partes = Vec::new();
    for e in estados {
        let destes: Vec<&ItemMapa> = itens
            .iter()
            .copied()
            .filter(|i| por_alvo[&(i.camada, i.nome_alvo.as_str())] == e && i.estado == e)
            .collect();
        let nomes: BTreeSet<&str> = destes
            .iter()
            .filter(|i| !alvo_unico(i))
            .map(|i| i.nome_alvo.as_str())
            .collect();
        let mut s = rotulo(e).to_owned();
        let onde = alvos(&nomes, &todos);
        if !onde.is_empty() {
            s += &format!(" em {onde}");
        }
        let valores = transicoes(destes.iter().copied());
        if !valores.is_empty() {
            s += &format!(": {valores}");
        }
        let motivos: BTreeSet<&str> = destes.iter().filter_map(|i| i.motivo.as_deref()).collect();
        if let (1, Some(m)) = (motivos.len(), motivos.iter().next()) {
            s += &format!(" ({m})");
        } else if let Some(t) = travado_em(destes.iter().copied()) {
            s += &format!(" ({t}; veja --detalhe)");
        } else if motivos.len() > 1 {
            s += &format!(" ({} motivos; veja --detalhe)", motivos.len());
        }
        partes.push(s);
    }
    partes.join("; ")
}

// ── Textos do cabeçalho ────────────────────────────────────────────────────

/// `há 5 min`, em relação a `agora`.
pub fn ha_quanto(agora: u64, t: u64) -> String {
    let s = agora.saturating_sub(t);
    match s {
        0..60 => format!("há {s} s"),
        60..3600 => format!("há {} min", s / 60),
        3600..172_800 => format!("há {} h", s / 3600),
        _ => format!("há {} dias", s / 86_400),
    }
}

pub fn texto_desfazer(c: &CabecalhoMapa, r: &nvt_ipc::RestauracaoPendente) -> String {
    let desde = ha_quanto(c.gerado_unix, r.desde_unix);
    match &r.falha {
        Some(f) => format!(
            "Desfazer pedido {desde} e não terminado: {} desfeito(s), {} com falha ({})",
            f.desfeitos, f.falhas, f.motivo
        ),
        None => match &c.estado.adiamento {
            Some(a) => format!("Desfazer pedido {desde}; {}", texto_adiamento(a)),
            None => format!("Desfazer pedido {desde} e ainda não feito"),
        },
    }
}

fn texto_erro_verificacao(e: nvt_ipc::ErroVerificacao) -> String {
    use nvt_ipc::ErroVerificacao as E;
    match e {
        E::SemConexao => "sem conexão".into(),
        E::RecusadoHttp(n) => format!("recusado (HTTP {n})"),
        E::Assinatura => "assinatura inválida".into(),
        E::Manifesto => "ficha da versão inválida".into(),
        E::Disco => "disco".into(),
    }
}

/// O que a atualização espera ou em que falhou.
pub fn texto_atualizacao(c: &CabecalhoMapa) -> Option<String> {
    use nvt_ipc::MotivoPendente as P;
    let a = &c.estado.atualizacao;
    if let Some(p) = &a.pendente {
        let motivo = match p.motivo {
            P::JogoAberto => "espera o jogo fechar",
            P::ListaIndisponivel => "não deu para ver se há jogo aberto",
            P::OutraInstalacao => "espera outra instalação do Windows",
            P::Baixando => "baixando",
            P::Instalando => "instalando",
        };
        return Some(format!("v{} pendente: {motivo}", p.versao));
    }
    if let Some(f) = &a.falha {
        let fim = if f.abandonada { ", desistiu" } else { "" };
        return Some(format!(
            "v{} falhou (código {}, {} tentativa(s){fim})",
            f.versao, f.codigo, f.tentativas
        ));
    }
    let u = a.ultima_atualizacao.as_ref().filter(|_| a.nao_vista)?;
    Some(format!("atualizado da v{} para a v{}", u.de, u.para))
}
