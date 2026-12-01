//! Estado real por regra e alvo, só leitura (`ObterMapa`, v9): é o que
//! `nvt-service mapa` mostra. Tudo é da conta e da sessão que pediu; o driver é
//! um só para a máquina.
//!
//! A resposta vem em páginas, para caber no quadro: peça de novo a partir de
//! [`PaginaMapa::proximo`] enquanto houver. Se [`PaginaMapa::marca`] mudar entre
//! páginas, o estado mudou no meio: recomece do zero.

use serde::{Deserialize, Serialize};

use crate::protocolo::{Aviso, Estado};
use crate::saude::{ModoLimpeza, ResultadoLimpeza};

/// Maior `inicio` aceito em `ObterMapa`.
pub const INICIO_MAPA_MAX: u32 = 1_000_000;
/// Tamanho máximo do JSON de uma página (o quadro aceita 1 MiB).
pub const PAGINA_MAPA_BYTES: usize = 768 * 1024;
/// Tamanho máximo do JSON do cabeçalho.
pub const CABECALHO_MAPA_BYTES: usize = 256 * 1024;
/// Caracteres de cada texto; o que passa é cortado com reticências.
pub const TEXTO_MAPA_MAX: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CamadaMapa {
    Driver,
    Windows,
    ArquivoJogo,
}

/// Situação de uma regra num alvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoMapa {
    /// O app gravou e o valor está valendo.
    Aplicado,
    /// Já estava no valor: o app não gravou.
    JaEstava,
    /// Espera o jogo (ou a Steam) fechar.
    PendenteJogoAberto,
    /// Ainda não feito, por outro motivo (ver `motivo`).
    Pendente,
    Falhou,
    /// A pessoa mudou por fora ou travou: o app não mexe.
    Travado,
    NaoSeAplica,
    /// Experimental que se aplica e espera o aceite.
    SemAceite,
    /// Seria feito, mas os ajustes estão pausados.
    Pausado,
    /// Não dá para saber (ver `motivo`).
    NaoDisponivel,
}

/// Última falha conhecida de um ajuste, que pode já ter sido superada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FalhaMapa {
    pub motivo: String,
    /// `None` = quando foi não é conhecido.
    pub quando_unix: Option<u64>,
}

/// Uma regra (ou preferência direta) num alvo e, quando há, num ajuste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemMapa {
    pub camada: CamadaMapa,
    /// ID da regra; `None` = preferência direta ou origem de outra conta.
    pub regra: Option<String>,
    /// Preferência que manda no ajuste (`"limite_fps"`, `"sincronismo"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferencia: Option<String>,
    /// `"global"`, o nome do perfil no driver, `"windows"` ou o ID do jogo.
    pub alvo: String,
    pub nome_alvo: String,
    /// Nome simbólico; `None` = a regra inteira.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setting: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub nome_setting: String,
    pub estado: EstadoMapa,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motivo: Option<String>,
    /// [`EstadoMapa::Aplicado`]: o valor de antes do app. Nos demais, o que está
    /// valendo agora. `None` = desconhecido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antes: Option<String>,
    /// O valor do app (ou aquele a que o ajuste volta).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depois: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falha: Option<FalhaMapa>,
    /// A conta que pediu aceitou a regra? `None` = a regra não pede aceite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aceite: Option<bool>,
}

/// Se uma camada pode ser lida agora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisponibilidadeMapa {
    pub camada: CamadaMapa,
    /// `None` = disponível; senão, por que não.
    pub motivo: Option<String>,
}

/// O que não é por regra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CabecalhoMapa {
    /// Pausa, Desfazer, atualização, agente, driver, placa, avisos e alertas.
    /// Os `diagnosticos` ficam de fora (vão em `ObterEstado`).
    pub estado: Estado,
    pub gerado_unix: u64,
    /// Quando o serviço leu o driver pela última vez (o pedido não relê).
    pub driver_lido_unix: Option<u64>,
    /// Última procura de jogos desde que o serviço iniciou.
    pub varredura_unix: Option<u64>,
    pub somente_leitura: bool,
    pub camadas: Vec<DisponibilidadeMapa>,
    pub modo_limpeza: ModoLimpeza,
    /// Última passada de limpeza da máquina e da própria sessão.
    pub limpeza: Vec<ResultadoLimpeza>,
    /// A gravação de partidas existe neste build?
    pub partidas: bool,
    /// Avisos, alertas e processos que não couberam.
    #[serde(default)]
    pub omitidos: u32,
}

/// Uma página de `ObterMapa`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaginaMapa {
    pub cabecalho: CabecalhoMapa,
    /// Muda quando a lista de itens muda.
    pub marca: u64,
    /// Itens de todas as páginas.
    pub total: u32,
    /// Índice do primeiro item desta página.
    pub inicio: u32,
    pub itens: Vec<ItemMapa>,
    /// `inicio` da próxima página; `None` = esta é a última.
    pub proximo: Option<u32>,
}

fn json_bytes<T: Serialize>(v: &T) -> usize {
    serde_json::to_vec(v).map_or(0, |b| b.len())
}

fn cortar(s: &mut String) {
    if let Some((i, _)) = s.char_indices().nth(TEXTO_MAPA_MAX) {
        s.truncate(i);
        s.push('…');
    }
}

impl ItemMapa {
    fn cortar(&mut self) {
        cortar(&mut self.alvo);
        cortar(&mut self.nome_alvo);
        cortar(&mut self.nome_setting);
        let opcionais = [
            &mut self.regra,
            &mut self.preferencia,
            &mut self.setting,
            &mut self.motivo,
            &mut self.antes,
            &mut self.depois,
        ];
        opcionais.into_iter().flatten().for_each(cortar);
        if let Some(f) = &mut self.falha {
            cortar(&mut f.motivo);
        }
    }
}

impl CabecalhoMapa {
    /// Corta os textos e, se preciso, os avisos e alertas do fim da lista.
    fn limitar(&mut self) {
        let e = &mut self.estado;
        e.diagnosticos.clear();
        for Aviso {
            mensagem, detalhe, ..
        } in &mut e.avisos
        {
            cortar(mensagem);
            detalhe.iter_mut().for_each(cortar);
        }
        for a in &mut e.alertas_deriva {
            cortar(&mut a.perfil);
            cortar(&mut a.nome_legivel);
            cortar(&mut a.esperado);
            a.encontrado.iter_mut().for_each(cortar);
        }
        if let Some(f) = e.restauracao.as_mut().and_then(|r| r.falha.as_mut()) {
            cortar(&mut f.motivo);
        }
        if let Some(a) = &mut e.adiamento {
            let sobra = a.processos.len().saturating_sub(crate::PROCESSOS_MAX);
            a.processos.truncate(crate::PROCESSOS_MAX);
            self.omitidos += sobra as u32;
        }
        for c in &mut self.camadas {
            c.motivo.iter_mut().for_each(cortar);
        }
        let mut bytes = json_bytes(self);
        while bytes > CABECALHO_MAPA_BYTES {
            let e = &mut self.estado;
            let saiu = match (e.alertas_deriva.pop(), e.avisos.len()) {
                (Some(a), _) => json_bytes(&a),
                (None, 0) => break,
                (None, _) => e.avisos.pop().map_or(0, |a| json_bytes(&a)),
            };
            bytes = bytes.saturating_sub(saiu + 1);
            self.omitidos += 1;
        }
    }
}

impl PaginaMapa {
    /// A página de `itens` que começa em `inicio`, com ao menos um item (se
    /// houver) e até [`PAGINA_MAPA_BYTES`].
    pub fn montar(mut cabecalho: CabecalhoMapa, mut itens: Vec<ItemMapa>, inicio: u32) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};

        cabecalho.limitar();
        itens.iter_mut().for_each(ItemMapa::cortar);
        let mut h = DefaultHasher::new();
        serde_json::to_vec(&itens).unwrap_or_default().hash(&mut h);
        let total = u32::try_from(itens.len()).unwrap_or(u32::MAX);
        let mut bytes = json_bytes(&cabecalho) + 256;
        let mut pagina = Vec::new();
        for item in itens.into_iter().skip(inicio as usize) {
            bytes += json_bytes(&item) + 1;
            if bytes > PAGINA_MAPA_BYTES && !pagina.is_empty() {
                break;
            }
            pagina.push(item);
        }
        let fim = inicio.saturating_add(pagina.len() as u32);
        Self {
            cabecalho,
            marca: h.finish(),
            total,
            inicio,
            proximo: (fim < total).then_some(fim),
            itens: pagina,
        }
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;
    use crate::{NivelAviso, Preferencias, Qualidade, Resposta, Sincronismo};

    fn cabecalho() -> CabecalhoMapa {
        CabecalhoMapa {
            estado: Estado {
                agente: Default::default(),
                diagnosticos: vec![],
                versao_servico: "1.0.0".into(),
                driver: None,
                gpu: None,
                preferencias: Preferencias {
                    sincronismo: Sincronismo::Desligado,
                    qualidade: Qualidade::Equilibrado,
                    limite_fps: None,
                },
                jogos: 0,
                ultima_aplicacao: None,
                alertas_deriva: vec![],
                avisos: vec![],
                adiamento: None,
                atualizacao: Default::default(),
                autonomia_pausada: false,
                motivo_pausa: None,
                restauracao: None,
            },
            gerado_unix: 1,
            driver_lido_unix: None,
            varredura_unix: Some(2),
            somente_leitura: false,
            camadas: vec![DisponibilidadeMapa {
                camada: CamadaMapa::Windows,
                motivo: Some("sem agente".into()),
            }],
            modo_limpeza: ModoLimpeza::Desligada,
            limpeza: vec![],
            partidas: false,
            omitidos: 0,
        }
    }

    fn item(n: usize) -> ItemMapa {
        ItemMapa {
            camada: CamadaMapa::Driver,
            regra: Some("baseline".into()),
            preferencia: None,
            alvo: format!("perfil {n}"),
            nome_alvo: "é".repeat(TEXTO_MAPA_MAX * 2),
            setting: Some("vsync".into()),
            nome_setting: "\u{1}".repeat(TEXTO_MAPA_MAX * 2),
            estado: EstadoMapa::Aplicado,
            motivo: Some("m".repeat(4000)),
            antes: None,
            depois: None,
            falha: Some(FalhaMapa {
                motivo: "f".into(),
                quando_unix: None,
            }),
            aceite: Some(true),
        }
    }

    /// Exemplo para os testes de ida e volta do protocolo.
    pub(crate) fn pagina() -> PaginaMapa {
        PaginaMapa::montar(cabecalho(), vec![item(0)], 0)
    }

    #[test]
    fn resposta_grande_e_paginada_e_cada_pagina_cabe_no_quadro() {
        let mut cab = cabecalho();
        for n in 0..400 {
            cab.estado.avisos.push(Aviso::novo(
                NivelAviso::Atencao,
                "x",
                format!("{n}{}", "\u{2}".repeat(3000)),
                Some("d".repeat(3000)),
                1,
            ));
        }
        let itens: Vec<_> = (0..600).map(item).collect();
        let (mut inicio, mut lidos, mut paginas, mut marcas) = (0, Vec::new(), 0, Vec::new());
        loop {
            let p = PaginaMapa::montar(cab.clone(), itens.clone(), inicio);
            let bytes = crate::codificar(&Resposta::Mapa(Box::new(p.clone()))).unwrap();
            assert!(bytes.len() <= crate::TAMANHO_MAXIMO as usize);
            assert!(p.cabecalho.omitidos > 0 && !p.cabecalho.estado.avisos.is_empty());
            assert_eq!((p.total, p.inicio), (600, inicio));
            paginas += 1;
            marcas.push(p.marca);
            lidos.extend(p.itens);
            match p.proximo {
                Some(n) => inicio = n,
                None => break,
            }
        }
        assert!(paginas > 1);
        marcas.dedup();
        assert_eq!(marcas.len(), 1, "a marca não muda entre páginas");
        let alvos: Vec<_> = lidos.iter().map(|i| i.alvo.clone()).collect();
        let todos: Vec<_> = itens.iter().map(|i| i.alvo.clone()).collect();
        assert_eq!(alvos, todos, "nenhum item some nem repete");
        let mut outros = itens;
        outros[0].estado = EstadoMapa::Falhou;
        assert_ne!(PaginaMapa::montar(cab, outros, 0).marca, marcas[0]);
    }

    #[test]
    fn inicio_alem_do_fim_e_lista_vazia() {
        let p = PaginaMapa::montar(cabecalho(), vec![item(0)], 9);
        assert!(p.itens.is_empty() && p.proximo.is_none());
        let p = PaginaMapa::montar(cabecalho(), vec![], 0);
        assert_eq!((p.total, p.proximo), (0, None));
    }
}
