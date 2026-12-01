//! As camadas do Windows e de arquivos de jogo em `ObterMapa`, só da identidade
//! (SID + sessão) que pediu. Só leitura: tudo é `&self`.

use super::*;

use nvt_core::config_jogo::{MotivoDescarteJogo, MudancaJogo, RegraJogo};
use nvt_core::usuario::{MotivoRespeitadaUsuario, MudancaUsuario, SituacaoUsuario};
use nvt_ipc::{CamadaMapa, EstadoMapa, FalhaMapa, ItemMapa};

use crate::nucleo::item;

const WINDOWS: (&str, &str) = ("windows", "Windows");

/// Última falha ou adiamento relatado pelo agente para um destino.
enum Relato {
    Falha(FalhaMapa),
    Adiado(Option<String>),
    Bom,
}

fn valor_windows(v: &ValorUsuario) -> String {
    match v {
        ValorUsuario::Ausente => "não definido".into(),
        ValorUsuario::Dword(0) => "desligado".into(),
        ValorUsuario::Dword(1) => "ligado".into(),
        ValorUsuario::Token(t) if t == "0" => "desligado".into(),
        ValorUsuario::Token(t) if t == "1" => "ligado".into(),
        ValorUsuario::Spi([_, _, 0]) => "sem aceleração".into(),
        ValorUsuario::Spi(_) => "com aceleração".into(),
        ValorUsuario::Refresh(t) if t.denominador > 0 => {
            let hz = f64::from(t.numerador) / f64::from(t.denominador);
            format!("{} Hz", (hz * 100.0).round() / 100.0)
        }
        outro => valor_legivel(outro).unwrap_or_default(),
    }
}

fn valor_jogo(v: &ValorJogo) -> String {
    match v {
        ValorJogo::Booleano(true) => "ligado".into(),
        ValorJogo::Booleano(false) => "desligado".into(),
        ValorJogo::TokenLancamento(Some(n)) => format!("+fps_max {n}"),
        ValorJogo::Ausente | ValorJogo::TokenLancamento(None) => "não definido".into(),
        outro => valor_legivel_jogo(&valor_ipc(outro)).unwrap_or_default(),
    }
}

fn texto_motivo_jogo(m: &MotivoNaoAplicada) -> String {
    match m {
        MotivoNaoAplicada::ConfigPolitica { .. } => "o app não edita arquivos deste jogo".into(),
        MotivoNaoAplicada::JanelaFechadaExigida { processos } => {
            format!("espera fechar: {}", processos.join(", "))
        }
        MotivoNaoAplicada::ArquivoNaNuvem => "o arquivo está na nuvem".into(),
        MotivoNaoAplicada::ArquivoSomenteLeitura => "o arquivo é somente leitura".into(),
        MotivoNaoAplicada::FormatoInesperado => "o arquivo tem formato inesperado".into(),
        MotivoNaoAplicada::ArquivoAlteradoPeloJogo => "o jogo mudou o arquivo depois do app".into(),
        MotivoNaoAplicada::ContaAmbigua => "há mais de uma conta possível".into(),
        MotivoNaoAplicada::ArquivoAusente => "o arquivo não foi encontrado".into(),
        MotivoNaoAplicada::ReparseRecusado => "há um link no caminho do arquivo".into(),
        outro => format!("{outro:?}"),
    }
}

fn texto_descarte(m: &MotivoDescarteJogo) -> String {
    match m {
        MotivoDescarteJogo::ForaDoMenu { pedido } => {
            format!("o jogo não aceita o limite de {pedido} FPS")
        }
        MotivoDescarteJogo::NaoSobeOLimite => "o limite de agora já é igual ou maior".into(),
        MotivoDescarteJogo::LeituraDesconhecida => "o valor não pôde ser lido".into(),
        MotivoDescarteJogo::SomenteLeitura => "o arquivo é somente leitura".into(),
        MotivoDescarteJogo::NaNuvem => "o arquivo está na nuvem".into(),
        MotivoDescarteJogo::ContaAmbigua => "há mais de uma conta possível".into(),
    }
}

fn texto_respeitada(m: MotivoRespeitadaUsuario) -> &'static str {
    match m {
        MotivoRespeitadaUsuario::Travada => "travado: o app não mexe",
        MotivoRespeitadaUsuario::AlteradaForaDaGestao => "mudou por fora do app, que não mexe mais",
    }
}

/// O que a sessão oferece a cada item das duas camadas.
struct Contexto<'a> {
    c: &'a Coordenador,
    s: &'a Sessao,
    id: &'a IdentidadeCliente,
    /// Por que os ajustes estão parados.
    pausa: Option<&'a str>,
}

impl Coordenador {
    /// Itens das duas camadas e, se não puderem ser lidas, o motivo. `pausa` =
    /// por que os ajustes estão parados.
    pub(crate) fn mapa(
        &self,
        identidade: &IdentidadeCliente,
        pausa: Option<&str>,
        agora: Instant,
    ) -> (Vec<ItemMapa>, Option<String>) {
        let sessao = self.sessoes.get(identidade).filter(|s| s.presente(agora));
        let (mut itens, indisponivel) = match sessao {
            None => {
                let motivo = "o agente não está rodando nesta sessão";
                (itens_sem_sessao(motivo), Some(motivo.to_owned()))
            }
            Some(s) => {
                let cx = Contexto {
                    c: self,
                    s,
                    id: identidade,
                    pausa: pausa.filter(|_| self.pausado),
                };
                let mut v = cx.windows();
                v.extend(cx.jogos());
                (v, None)
            }
        };
        let aceites = self.dados.por_sid.get(&identidade.sid).map(|d| &d.aceites);
        for i in &mut itens {
            i.aceite = i
                .regra
                .as_deref()
                .filter(|r| self.experimental(r))
                .map(|r| aceites.is_some_and(|a| a.contains(r)));
        }
        (itens, indisponivel)
    }

    pub(super) fn aceites_de(&self, sid: &str) -> BTreeSet<String> {
        self.dados
            .por_sid
            .get(sid)
            .map(|d| d.aceites.clone())
            .unwrap_or_default()
    }

    /// Última data do histórico do SID para este ajuste.
    fn quando(&self, sid: &str, setting: &str, perfil: Option<&str>) -> Option<u64> {
        let historico = &self.dados.por_sid.get(sid)?.historico;
        historico
            .iter()
            .find(|h| h.setting.as_deref() == Some(setting) && h.perfil.as_deref() == perfil)
            .map(|h| h.quando_unix)
    }

    fn recibos(&self, id: &IdentidadeCliente) -> impl Iterator<Item = &Recibo> {
        self.dados
            .por_sid
            .get(&id.sid)
            .and_then(|d| d.recibos.get(&id.sessao))
            .into_iter()
            .flatten()
    }
}

/// Cada regra das duas camadas como não disponível.
pub(crate) fn itens_sem_sessao(motivo: &str) -> Vec<ItemMapa> {
    let windows = nvt_core::ConjuntoRegras::embutido()
        .and_then(|drs| ConjuntoRegrasUsuario::embutido(&drs))
        .map(|c| c.metadados().map(|m| m.id.to_owned()).collect::<Vec<_>>())
        .unwrap_or_default();
    let base = BaseJogos::embutida().unwrap_or_else(|_| BaseJogos::vazia());
    let fora = |camada, regra: &str, alvo: (&str, &str)| {
        item(
            camada,
            Some(regra),
            alvo,
            EstadoMapa::NaoDisponivel,
            motivo.to_owned(),
        )
    };
    let mut v: Vec<_> = windows
        .iter()
        .map(|r| fora(CamadaMapa::Windows, r, WINDOWS))
        .collect();
    for r in base.config_jogo().regras() {
        for jogo in &r.quando.jogo {
            let nome = nome_jogo(&base, jogo.as_str());
            v.push(fora(CamadaMapa::ArquivoJogo, &r.id, (jogo.as_str(), &nome)));
        }
    }
    v
}

fn nome_jogo(base: &BaseJogos, id: &str) -> String {
    base.jogo(id)
        .map_or_else(|| id.to_owned(), |j| j.nome.clone())
}

impl Contexto<'_> {
    fn aceites(&self) -> BTreeSet<String> {
        self.c.aceites_de(&self.id.sid)
    }

    fn espera_desfazer(&self) -> bool {
        self.s.restaurada < self.c.geracao
    }

    // ── Windows ────────────────────────────────────────────────────────────

    fn windows(&self) -> Vec<ItemMapa> {
        let Some(mut fatos) = self.s.fatos.clone() else {
            return self
                .c
                .metadados
                .keys()
                .map(|r| {
                    item(
                        CamadaMapa::Windows,
                        Some(r),
                        WINDOWS,
                        EstadoMapa::NaoDisponivel,
                        "o agente ainda vai reler o Windows".to_owned(),
                    )
                })
                .collect();
        };
        preencher_gestao(&mut fatos, self.s);
        let plano = usuario::avaliar(
            &fatos,
            Qualidade::default(),
            &self.c.regras,
            &self.aceites(),
        );
        usuario::situacoes(&fatos, &self.c.regras)
            .into_iter()
            .map(|(regra, setting, situacao)| {
                self.item_windows(&fatos, &plano, &regra, setting, situacao)
            })
            .collect()
    }

    fn item_windows(
        &self,
        fatos: &FatosUsuario,
        plano: &PlanoUsuario,
        regra: &str,
        setting: Setting,
        situacao: SituacaoUsuario,
    ) -> ItemMapa {
        let mut i = item(
            CamadaMapa::Windows,
            Some(regra),
            WINDOWS,
            EstadoMapa::NaoSeAplica,
            None,
        );
        let atual = fatos.valor_atual(setting);
        let tela = fatos.tela.as_ref().map(|t| t.alvo.as_str());
        let destino = destino(setting, tela);
        i.setting = Some(
            match setting {
                Setting::TelaRefresh => "tela_refresh",
                Setting::MouseAceleracao => "mouse_aceleracao",
                Setting::DxSwapEffectUpgrade => "dx_swap_effect_upgrade",
                Setting::GamedvrCapturaHistorica => "gamedvr_captura_historica",
            }
            .into(),
        );
        i.antes = atual.as_ref().map(valor_windows);
        let relato = destino
            .as_ref()
            .map_or(Relato::Bom, |d| self.relato_windows(d));
        if let Relato::Falha(f) = &relato {
            i.falha = Some(f.clone());
        }
        let gestao = destino.as_ref().and_then(|d| self.s.gestao.get(d));
        let mudanca = plano
            .resumo
            .mudancas
            .get(&setting)
            .filter(|m| m.regra == regra);
        if let Some(m) = plano.resumo.respeitadas.get(&setting) {
            i.estado = EstadoMapa::Travado;
            i.motivo = Some(texto_respeitada(*m).into());
            return i;
        }
        if let (Some(m), Some(atual)) = (mudanca, &atual) {
            self.mudanca_windows(&mut i, m, atual, gestao, destino.as_ref(), &relato);
            return i;
        }
        if let Some(g) = gestao {
            // Ainda gerido e fora do plano: volta ao valor de antes.
            i.depois = Some(valor_windows(&g.antes));
            let (estado, motivo) = self.por_que_falta(&relato);
            i.estado = estado;
            i.motivo = Some(format!("volta ao valor de antes ({motivo})"));
            return i;
        }
        if let Some(e) = plano.experimentais.iter().find(|e| e.regra == regra) {
            i.estado = EstadoMapa::SemAceite;
            i.motivo = Some("experimental: espera o seu aceite".into());
            i.depois = e
                .mudancas
                .iter()
                .find(|m| m.setting == setting)
                .map(|m| valor_windows(&m.valor));
            return i;
        }
        (i.estado, i.motivo) = match situacao {
            SituacaoUsuario::JaAtende => {
                i.depois = i.antes.take();
                (EstadoMapa::JaEstava, None)
            }
            SituacaoUsuario::BuildMinimo(min) => (
                EstadoMapa::NaoSeAplica,
                Some(format!("pede o Windows compilação {min} ou mais novo")),
            ),
            SituacaoUsuario::LeituraDesconhecida => (
                EstadoMapa::NaoDisponivel,
                Some("o valor não pôde ser lido".into()),
            ),
            SituacaoUsuario::Casa => (
                EstadoMapa::NaoSeAplica,
                Some("outro ajuste vale no lugar dela".into()),
            ),
        };
        i
    }

    fn mudanca_windows(
        &self,
        i: &mut ItemMapa,
        m: &MudancaUsuario,
        atual: &ValorUsuario,
        gestao: Option<&GestaoUsuario>,
        destino: Option<&SettingUsuario>,
        relato: &Relato,
    ) {
        i.depois = Some(valor_windows(&m.valor));
        if corresponde(atual, &m.valor) {
            match gestao {
                Some(g) => {
                    i.estado = EstadoMapa::Aplicado;
                    i.antes = Some(valor_windows(&g.antes));
                    i.motivo = self.espera_desfazer().then(volta_por_desfazer);
                }
                None => {
                    i.estado = EstadoMapa::JaEstava;
                    i.antes = None;
                }
            }
            return;
        }
        let (estado, motivo) = if destino.is_some_and(|d| self.s.reversoes.contains(d)) {
            (EstadoMapa::Pendente, "reversão pedida".to_owned())
        } else {
            self.por_que_falta(relato)
        };
        (i.estado, i.motivo) = (estado, Some(motivo));
    }

    /// Por que uma gravação do agente ainda não foi feita.
    fn por_que_falta(&self, relato: &Relato) -> (EstadoMapa, String) {
        if let Some(p) = self.pausa {
            return (EstadoMapa::Pausado, p.to_owned());
        }
        if self.espera_desfazer() {
            return (EstadoMapa::Pendente, "espera o Desfazer terminar".into());
        }
        match relato {
            Relato::Falha(f) => (EstadoMapa::Falhou, f.motivo.clone()),
            Relato::Adiado(m) => {
                let m = m.clone().unwrap_or_else(|| {
                    "o agente adiou (jogo aberto ou destino indisponível)".to_owned()
                });
                let por_jogo =
                    m.starts_with("espera fechar") || m == "jogo ou anticheat em execução";
                let estado = if por_jogo {
                    EstadoMapa::PendenteJogoAberto
                } else {
                    EstadoMapa::Pendente
                };
                (estado, m)
            }
            Relato::Bom => (
                EstadoMapa::Pendente,
                "o agente faz na próxima consulta".into(),
            ),
        }
    }

    fn relato_windows(&self, destino: &SettingUsuario) -> Relato {
        let ultimo = self
            .c
            .recibos(self.id)
            .flat_map(|r| &r.resultados)
            .find(|r| r.destino == *destino);
        let Some(r) = ultimo else {
            return Relato::Bom;
        };
        match r.status {
            StatusMudanca::Falhou | StatusMudanca::Recusada => Relato::Falha(FalhaMapa {
                motivo: r
                    .detalhe
                    .clone()
                    .unwrap_or_else(|| "o agente não conseguiu mudar".into()),
                quando_unix: self.c.quando(&self.id.sid, nome(destino), alvo(destino)),
            }),
            StatusMudanca::Pendente => Relato::Adiado(r.detalhe.clone()),
            _ => Relato::Bom,
        }
    }

    // ── Arquivos de jogo ───────────────────────────────────────────────────

    fn jogos(&self) -> Vec<ItemMapa> {
        let base = BaseJogos::embutida().unwrap_or_else(|_| BaseJogos::vazia());
        let plano = self.c.plano_jogo(&self.id.sid, self.s);
        let mut v = Vec::new();
        for regra in self.c.catalogo_jogo.regras() {
            for setting in regra.aplicar.keys() {
                let jogo = setting.jogo();
                let destinos: Vec<&DestinoJogo> = self
                    .s
                    .destinos_jogo
                    .keys()
                    .chain(self.s.gestao_jogo.keys())
                    .filter(|d| d.setting == *setting)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let nome = nome_jogo(&base, jogo);
                for (n, d) in destinos.iter().enumerate() {
                    // A conta é opaca: só o número, quando há mais de uma.
                    let nome = match destinos.len() {
                        1 => nome.clone(),
                        _ => format!("{nome} (conta {})", n + 1),
                    };
                    v.push(self.item_jogo(&plano, regra, d, (jogo, &nome)));
                }
                if destinos.is_empty() {
                    let mut i = item(
                        CamadaMapa::ArquivoJogo,
                        Some(&regra.id),
                        (jogo, &nome),
                        EstadoMapa::NaoSeAplica,
                        "o arquivo do jogo não foi encontrado nesta conta".to_owned(),
                    );
                    i.setting = Some(setting.codigo().into());
                    v.push(i);
                }
            }
        }
        v
    }

    fn item_jogo(
        &self,
        plano: &PlanoJogo,
        regra: &RegraJogo,
        d: &DestinoJogo,
        alvo: (&str, &str),
    ) -> ItemMapa {
        let mut i = item(
            CamadaMapa::ArquivoJogo,
            Some(&regra.id),
            alvo,
            EstadoMapa::NaoSeAplica,
            None,
        );
        i.setting = Some(d.setting.codigo().into());
        let atual = self.s.destinos_jogo.get(d).and_then(|e| e.atual.as_ref());
        i.antes = atual.map(valor_jogo);
        let relato = self.relato_jogo(d);
        if let Relato::Falha(f) = &relato {
            i.falha = Some(f.clone());
        }
        let gestao = self.s.gestao_jogo.get(d);
        let arquivo = self.s.arquivo_jogo(d);
        if let Some(m) = plano.respeitadas.get(d) {
            i.estado = EstadoMapa::Travado;
            i.motivo = Some(texto_respeitada(*m).into());
        } else if let Some(m) = plano.mudancas.get(d).filter(|m| m.regra == regra.id) {
            self.mudanca_jogo(&mut i, m, gestao, &relato);
        } else if plano.mudancas.contains_key(d) {
            i.motivo = Some("outro ajuste vale no lugar dela".into());
        } else if let Some(g) = gestao {
            i.depois = Some(valor_jogo(&g.antes));
            let (estado, motivo) = self.por_que_falta(&relato);
            i.estado = estado;
            i.motivo = Some(format!("volta ao valor de antes ({motivo})"));
        } else if arquivo.is_some_and(|f| !f.presente) {
            i.motivo = Some("o arquivo do jogo não foi encontrado nesta conta".into());
        } else if let Some(m) = plano
            .experimentais
            .iter()
            .filter(|e| e.regra == regra.id)
            .flat_map(|e| &e.mudancas)
            .find(|m| m.destino == *d)
        {
            i.depois = Some(valor_jogo(&m.valor));
            i.estado = EstadoMapa::SemAceite;
            i.motivo = Some("experimental: espera o seu aceite".into());
        } else if let Some(x) = plano
            .descartes
            .iter()
            .find(|x| x.regra == regra.id && x.destino == *d)
        {
            if x.motivo == MotivoDescarteJogo::LeituraDesconhecida {
                i.estado = EstadoMapa::NaoDisponivel;
            }
            i.motivo = Some(texto_descarte(&x.motivo));
        } else {
            i.motivo = Some(self.condicao_jogo(regra));
        }
        i
    }

    fn condicao_jogo(&self, regra: &RegraJogo) -> String {
        let q = &regra.quando;
        match (q.limite_fps_definido, self.c.prefs.limite_fps) {
            (Some(true), None) => "pede um limite de FPS escolhido".into(),
            (Some(false), Some(_)) => "só vale sem limite de FPS escolhido".into(),
            _ if q.refresh_conhecido == Some(true) && self.s.refresh_hz.is_none() => {
                "a taxa da tela não é conhecida".into()
            }
            _ => "a regra não vale para este arquivo".into(),
        }
    }

    fn mudanca_jogo(
        &self,
        i: &mut ItemMapa,
        m: &MudancaJogo,
        gestao: Option<&GestaoJogo>,
        relato: &Relato,
    ) {
        i.depois = Some(valor_jogo(&m.valor));
        if m.atual == m.valor {
            match gestao {
                Some(g) => {
                    i.estado = EstadoMapa::Aplicado;
                    i.antes = Some(valor_jogo(&g.antes));
                    i.motivo = self.s.jogo_pendente(&m.destino).then(volta_por_desfazer);
                }
                None => {
                    i.estado = EstadoMapa::JaEstava;
                    i.antes = None;
                }
            }
            return;
        }
        let arquivo = self.s.arquivo_jogo(&m.destino);
        (i.estado, i.motivo) = if arquivo.is_some_and(|f| !f.presente) {
            (
                EstadoMapa::NaoSeAplica,
                Some("o arquivo do jogo não foi encontrado nesta conta".into()),
            )
        } else if arquivo.is_some_and(|f| f.backup == nvt_ipc::EstadoBackup::Comprometido) {
            (
                EstadoMapa::NaoSeAplica,
                Some("a cópia do arquivo original não confere: nada é gravado".into()),
            )
        } else if self.s.reversoes_jogo.contains(&m.destino) {
            (EstadoMapa::Pendente, Some("reversão pedida".into()))
        } else {
            let (estado, motivo) = self.por_que_falta(relato);
            (estado, Some(motivo))
        };
    }

    fn relato_jogo(&self, d: &DestinoJogo) -> Relato {
        let motivo = |m: Option<&MotivoNaoAplicada>| m.map(texto_motivo_jogo);
        let falha = |m: Option<&MotivoNaoAplicada>| {
            Relato::Falha(FalhaMapa {
                motivo: motivo(m).unwrap_or_else(|| "o agente não conseguiu gravar".into()),
                quando_unix: self.c.quando(
                    &self.id.sid,
                    d.setting.codigo(),
                    Some(d.setting.jogo()),
                ),
            })
        };
        if let Some(f) = self.s.falhas_jogo.get(d) {
            return if f.adiamento() {
                Relato::Adiado(motivo(f.motivo.as_ref()))
            } else {
                falha(f.motivo.as_ref())
            };
        }
        // Depois de o serviço reiniciar, só o recibo lembra.
        let destino = destino_ipc(d);
        let ultimo = self
            .c
            .recibos(self.id)
            .flat_map(|r| &r.resultados_jogo)
            .find(|r| r.destino == destino);
        match ultimo {
            Some(r) if matches!(r.status, StatusMudanca::Falhou | StatusMudanca::Recusada) => {
                let janela = matches!(
                    r.motivo,
                    Some(MotivoNaoAplicada::JanelaFechadaExigida { .. })
                );
                if janela {
                    Relato::Adiado(motivo(r.motivo.as_ref()))
                } else {
                    falha(r.motivo.as_ref())
                }
            }
            Some(r) if r.status == StatusMudanca::Pendente => {
                Relato::Adiado(motivo(r.motivo.as_ref()))
            }
            _ => Relato::Bom,
        }
    }
}

fn volta_por_desfazer() -> String {
    "vai voltar ao valor de antes (Desfazer pendente)".to_owned()
}
