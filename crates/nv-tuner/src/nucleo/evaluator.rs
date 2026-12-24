//! Avaliador: cruza capacidades, fatos e preferências com as regras e
//! resolve conflitos de forma determinística.
//!
//! Ordem de decisão para cada par (alvo, setting):
//! 1. preferência direta do usuário (ex.: `limite_fps`);
//! 2. regra que traduz uma preferência (condicionada a ela);
//! 3. regra comum.
//!
//! Empate dentro da mesma classe: escopo por jogo > global; mais condições >
//! menos; maior prioridade; menor id (ordem lexicográfica). Regras
//! experimentais nunca entram no plano.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};

use crate::nucleo::capabilities::Capabilities;
use crate::nucleo::catalogo::{Catalogo, PreferenciaGovernante};
use crate::nucleo::explicacao::{MotivoNaoAplicada, RegraAplicada, RegraNaoAplicada, ResumoJogo};
use crate::nucleo::facts::GameFacts;
use crate::nucleo::plan::{Descarte, Origem, Plan, SettingChange};
use crate::nucleo::preferences::{Alvo, Preferences};
use crate::nucleo::rules::{ConjuntoRegras, Escopo, Rule, Status, ValorAcao};

/// Setting do catálogo usada pela preferência `limite_fps`.
pub const SETTING_LIMITE_FPS: &str = "limite_fps";

/// Limite de FPS para VRR (`limite_fps = { limite_vrr = true }`):
/// `min(Hz − 3, floor(Hz − Hz²/3600))`. Coincide com o limite automático do
/// driver no modo G-SYNC (≈224 a 240 Hz) e nunca fica a menos de 3 FPS do
/// refresh (spec competitivo §7.4). `None` se o resultado não for positivo.
pub fn limite_vrr(hz: u32) -> Option<u32> {
    let hz = u64::from(hz);
    // floor(Hz − Hz²/3600) = Hz − ceil(Hz²/3600), em inteiros.
    let heuristica = hz.checked_sub((hz * hz).div_ceil(3600))?;
    let margem = hz.checked_sub(3)?;
    u32::try_from(heuristica.min(margem))
        .ok()
        .filter(|&v| v > 0)
}

/// Chave de precedência; maior vence.
pub(crate) type Chave = (u8, u8, usize, i32, Reverse<String>);

struct Candidato {
    chave: Chave,
    mudanca: SettingChange,
}

/// O que a avaliação acumula de uma etapa para a outra.
#[derive(Default)]
struct Avaliacao {
    plan: Plan,
    candidatos: BTreeMap<(Alvo, String), Vec<Candidato>>,
    /// Explicação por jogo: motivos de regras por jogo que ficaram de fora.
    nao_aplicadas: BTreeMap<String, Vec<RegraNaoAplicada>>,
    /// Settings aplicadas por (jogo, regra).
    aplicadas: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Gera o plano de configuração.
pub fn avaliar(
    caps: &Capabilities,
    jogos: &[GameFacts],
    prefs: &Preferences,
    conjunto: &ConjuntoRegras,
) -> Plan {
    let mut avaliacao = Avaliacao::default();
    avaliacao.coletar_das_regras(caps, jogos, prefs, conjunto);
    avaliacao.coletar_limite_fps(prefs, &conjunto.catalogo);
    avaliacao.escolher_vencedores(&conjunto.catalogo);
    avaliacao.montar_resumos(jogos);
    avaliacao.plan
}

impl Avaliacao {
    /// Registra, sem repetir, por que uma regra ficou de fora. Só alvo de jogo
    /// tem explicação.
    fn registrar_nao_aplicada(&mut self, alvo: &Alvo, regra: &str, motivo: MotivoNaoAplicada) {
        if let Alvo::Jogo(id) = alvo {
            let lista = self.nao_aplicadas.entry(id.clone()).or_default();
            let item = RegraNaoAplicada {
                regra: regra.to_owned(),
                motivo,
            };
            if !lista.contains(&item) {
                lista.push(item);
            }
        }
    }

    /// Passa cada regra pelos alvos do seu escopo e junta os candidatos.
    fn coletar_das_regras(
        &mut self,
        caps: &Capabilities,
        jogos: &[GameFacts],
        prefs: &Preferences,
        conjunto: &ConjuntoRegras,
    ) {
        // Alvos montados uma vez, e não a cada regra.
        let alvos_global: [(Alvo, Option<&GameFacts>); 1] = [(Alvo::Global, None)];
        let alvos_jogos: Vec<(Alvo, Option<&GameFacts>)> = jogos
            .iter()
            .map(|j| (Alvo::Jogo(j.id.clone()), Some(j)))
            .collect();

        for regra in &conjunto.regras {
            let alvos: &[(Alvo, Option<&GameFacts>)] = match regra.escopo {
                Escopo::Global => &alvos_global,
                Escopo::PorJogo => &alvos_jogos,
            };
            for (alvo, jogo) in alvos.iter().map(|(a, j)| (a, *j)) {
                if !self.atende_condicoes(regra, caps, prefs, alvo, jogo) {
                    continue;
                }
                let mudancas = resolver(
                    regra,
                    caps,
                    &conjunto.catalogo,
                    alvo,
                    &mut self.plan.descartes,
                );
                self.adicionar_candidatos(regra, alvo, mudancas);
            }
        }
    }

    /// Diz se as condições da regra valem para o alvo. Quando não valem para um
    /// jogo, registra o motivo.
    fn atende_condicoes(
        &mut self,
        regra: &Rule,
        caps: &Capabilities,
        prefs: &Preferences,
        alvo: &Alvo,
        jogo: Option<&GameFacts>,
    ) -> bool {
        // Regra global com fatos de jogo não casa; as condições são avaliadas uma vez só.
        if jogo.is_none() && regra.quando.usa_fatos_de_jogo() {
            return false;
        }
        let falhas = regra.quando.falhas(caps, jogo, prefs);
        if falhas.is_empty() {
            return true;
        }
        if jogo.is_some() {
            self.registrar_nao_aplicada(alvo, &regra.id, regra.motivo_nao_casou(&falhas));
        }
        false
    }

    /// Torna candidatas as mudanças de uma regra para o alvo, ou registra por
    /// que ela ficou de fora.
    fn adicionar_candidatos(
        &mut self,
        regra: &Rule,
        alvo: &Alvo,
        mudancas: Vec<(u8, SettingChange)>,
    ) {
        if mudancas.is_empty() {
            // Todas as ações descartadas (ex.: refresh − margem fora da faixa).
            self.registrar_nao_aplicada(
                alvo,
                &regra.id,
                MotivoNaoAplicada::CondicaoNaoAtendida {
                    condicao: "aplicar".into(),
                    esperado: "valor aceito pelo catálogo".into(),
                    encontrado: "fora da faixa".into(),
                },
            );
        }
        if regra.status == Status::Experimental {
            if !mudancas.is_empty() {
                self.registrar_nao_aplicada(alvo, &regra.id, MotivoNaoAplicada::Experimental);
            }
            return;
        }
        for (classe, mudanca) in mudancas {
            let chave = (
                classe,
                u8::from(regra.escopo == Escopo::PorJogo),
                regra.quando.quantidade(),
                regra.prioridade,
                Reverse(regra.id.clone()),
            );
            self.candidatos
                .entry((alvo.clone(), mudanca.setting.clone()))
                .or_default()
                .push(Candidato { chave, mudanca });
        }
    }

    /// Torna candidata a preferência `limite_fps`, ou registra o descarte se o
    /// catálogo não aceitar o valor.
    fn coletar_limite_fps(&mut self, prefs: &Preferences, catalogo: &Catalogo) {
        let Some(limite) = prefs.limite_fps else {
            return;
        };
        match catalogo.get(SETTING_LIMITE_FPS) {
            Some(def) if def.aceita(limite) => {
                let mudanca = SettingChange {
                    setting: def.nome.clone(),
                    id: def.id,
                    valor: limite,
                    valor_nome: def.nome_do_valor(limite).map(str::to_owned),
                    valor_anterior: None,
                    origem: Origem::Preferencia {
                        preferencia: PreferenciaGovernante::LimiteFps.to_string(),
                        regra: None,
                    },
                    explicacao: format!("Limite de FPS escolhido pelo usuário: {limite}."),
                };
                self.candidatos
                    .entry((Alvo::Global, def.nome.clone()))
                    .or_default()
                    .push(Candidato {
                        chave: (2, 0, 0, 0, Reverse(String::new())),
                        mudanca,
                    });
            }
            def => self.plan.descartes.push(Descarte {
                regra: None,
                alvo: Alvo::Global,
                setting: Some(SETTING_LIMITE_FPS.to_owned()),
                motivo: match def {
                    Some(d) => format!(
                        "limite de FPS {limite} fora dos valores aceitos ({})",
                        d.valores_aceitos()
                    ),
                    None => format!("catálogo sem a setting \"{SETTING_LIMITE_FPS}\""),
                },
            }),
        }
    }

    /// Resolve os conflitos: em cada par (alvo, setting), só o candidato de
    /// maior chave entra no plano.
    fn escolher_vencedores(&mut self, catalogo: &Catalogo) {
        for ((alvo, setting), mut cands) in std::mem::take(&mut self.candidatos) {
            cands.sort_by(|a, b| b.chave.cmp(&a.chave));
            let mut iter = cands.into_iter();
            let Some(vencedor) = iter.next() else {
                continue;
            };
            self.descartar_perdedores(&alvo, &setting, &vencedor.mudanca.origem, iter);
            self.incluir_no_plano(alvo, setting, vencedor.mudanca, catalogo);
        }
    }

    /// Registra quem perdeu o conflito e para qual origem.
    fn descartar_perdedores(
        &mut self,
        alvo: &Alvo,
        setting: &str,
        vencedor: &Origem,
        perdedores: impl Iterator<Item = Candidato>,
    ) {
        let nome_vencedor = descrever(vencedor);
        let id_vencedor = id_origem(vencedor);
        for perdedor in perdedores {
            if let Some(r) = perdedor.mudanca.origem.regra() {
                self.registrar_nao_aplicada(
                    alvo,
                    r,
                    MotivoNaoAplicada::ConflitoComRegraMaisEspecifica {
                        regra: id_vencedor.clone(),
                    },
                );
            }
            self.plan.descartes.push(Descarte {
                regra: perdedor.mudanca.origem.regra().map(str::to_owned),
                alvo: alvo.clone(),
                setting: Some(setting.to_owned()),
                motivo: format!("conflito: suplantada por {nome_vencedor}"),
            });
        }
    }

    /// Põe a mudança vencedora na lista do plano que cabe ao alvo e ao destino
    /// da setting (driver ou Windows).
    fn incluir_no_plano(
        &mut self,
        alvo: Alvo,
        setting: String,
        mudanca: SettingChange,
        catalogo: &Catalogo,
    ) {
        let sistema = catalogo.eh_sistema(&setting);
        match alvo {
            Alvo::Global if sistema => self.plan.sistema_global.push(mudanca),
            Alvo::Global => self.plan.global.push(mudanca),
            Alvo::Jogo(id) => {
                self.aplicadas
                    .entry(id.clone())
                    .or_default()
                    .entry(id_origem(&mudanca.origem))
                    .or_default()
                    .push(setting);
                let lista = if sistema {
                    &mut self.plan.sistema_por_jogo
                } else {
                    &mut self.plan.por_jogo
                };
                lista.entry(id).or_default().push(mudanca);
            }
        }
    }

    /// Monta a explicação de cada jogo. Exige o plano já completo, porque
    /// `herda_do_global` depende dele.
    fn montar_resumos(&mut self, jogos: &[GameFacts]) {
        for j in jogos {
            let proprias: HashSet<&str> = self
                .plan
                .mudancas(&Alvo::Jogo(j.id.clone()))
                .iter()
                .map(|m| m.setting.as_str())
                .collect();
            let herda_do_global = self
                .plan
                .global
                .iter()
                .filter(|m| !proprias.contains(m.setting.as_str()))
                .map(|m| m.setting.clone())
                .collect();
            let mut nao_aplicadas = self.nao_aplicadas.remove(&j.id).unwrap_or_default();
            nao_aplicadas.sort_by(|a, b| a.regra.cmp(&b.regra));
            let aplicadas = self
                .aplicadas
                .remove(&j.id)
                .unwrap_or_default()
                .into_iter()
                .map(|(regra, settings)| RegraAplicada { regra, settings })
                .collect();
            self.plan.resumos.insert(
                j.id.clone(),
                ResumoJogo {
                    aplicadas,
                    nao_aplicadas,
                    herda_do_global,
                    orientacoes: j.orientacoes.clone(),
                },
            );
        }
    }
}

/// Valor calculado a partir do refresh (`(hz_piso, valor)`) e o texto que o
/// explica, ou `None` se não houver valor aceito pela setting.
fn por_refresh(
    caps: &Capabilities,
    def: &crate::nucleo::catalogo::DefSetting,
    calculado: Option<(u32, u32)>,
    formula: impl FnOnce(u32, u32) -> String,
) -> Option<(u32, String)> {
    let (hz, v) = calculado.filter(|&(_, v)| def.aceita(v))?;
    let formula = formula(hz, v);
    let texto = match caps.refresh_hz() {
        Some(exib) if exib != hz => {
            format!(" Valor: refresh de ≈{exib} Hz, contado como {hz} Hz (para baixo); {formula}.")
        }
        _ => format!(" Valor: {formula}."),
    };
    Some((v, texto))
}

/// Id estável da origem: o id da regra ou `preferencia:<nome>`.
fn id_origem(origem: &Origem) -> String {
    match origem.regra() {
        Some(r) => r.to_owned(),
        None => match origem {
            Origem::Preferencia { preferencia, .. } => format!("preferencia:{preferencia}"),
            Origem::Regra { id } => id.clone(),
        },
    }
}

fn descrever(origem: &Origem) -> String {
    match origem {
        Origem::Regra { id } => format!("regra \"{id}\""),
        Origem::Preferencia {
            preferencia,
            regra: Some(id),
        } => format!("preferência {preferencia} (regra \"{id}\")"),
        Origem::Preferencia {
            preferencia,
            regra: None,
        } => format!("preferência {preferencia} do usuário"),
    }
}

/// Converte as ações de uma regra em mudanças concretas, com a classe de
/// precedência (1 = traduz preferência, 0 = regra comum).
fn resolver(
    regra: &Rule,
    caps: &Capabilities,
    catalogo: &Catalogo,
    alvo: &Alvo,
    descartes: &mut Vec<Descarte>,
) -> Vec<(u8, SettingChange)> {
    let base = format!(
        "{}. {}",
        regra.descricao.trim_end_matches('.'),
        regra.motivo
    );
    let mut saida = Vec::new();
    for (setting, acao) in &regra.aplicar {
        // A validação garante que a setting existe no catálogo.
        let Some(def) = catalogo.get(setting) else {
            continue;
        };
        let (valor, extra) = match acao {
            ValorAcao::Nome(n) => (def.valores[n], String::new()),
            ValorAcao::Numero(v) => (*v, String::new()),
            // O cálculo usa o piso do refresh (59,94 Hz → 59): arredondar para
            // cima deixaria o limite a menos de 3 FPS do refresh real. O
            // arredondamento fica só na exibição.
            ValorAcao::LimiteVrr => {
                let calculado = caps
                    .refresh_hz_piso()
                    .and_then(|hz| limite_vrr(hz).map(|v| (hz, v)));
                match por_refresh(caps, def, calculado, |hz, v| {
                    format!("mínimo entre {hz} Hz − 3 e ⌊{hz} − {hz}²/3600⌋ = {v}")
                }) {
                    Some(par) => par,
                    None => {
                        descartes.push(Descarte {
                            regra: Some(regra.id.clone()),
                            alvo: alvo.clone(),
                            setting: Some(setting.clone()),
                            motivo: format!(
                                "limite para VRR com refresh {:?} Hz não gera valor aceito ({})",
                                caps.refresh_hz(),
                                def.valores_aceitos()
                            ),
                        });
                        continue;
                    }
                }
            }
            // Mesmo critério do limite para VRR: a conta usa o piso do refresh
            // (59,94 Hz → 59), senão `Hz − N` ficaria a menos de N FPS do
            // refresh real; o arredondamento fica só na exibição.
            ValorAcao::RefreshMenos(margem) => {
                let calculado = caps
                    .refresh_hz_piso()
                    .and_then(|hz| hz.checked_sub(*margem).map(|v| (hz, v)));
                match por_refresh(caps, def, calculado, |hz, v| {
                    format!("{hz} Hz − {margem} = {v}")
                }) {
                    Some(par) => par,
                    None => {
                        descartes.push(Descarte {
                            regra: Some(regra.id.clone()),
                            alvo: alvo.clone(),
                            setting: Some(setting.clone()),
                            motivo: format!(
                                "refresh {:?} Hz menos {margem} não gera valor aceito ({})",
                                caps.refresh_hz(),
                                def.valores_aceitos()
                            ),
                        });
                        continue;
                    }
                }
            }
        };
        let governante = def
            .governada_por
            .iter()
            .find(|p| regra.quando.condiciona(**p));
        let (classe, origem) = match governante {
            Some(p) => (
                1,
                Origem::Preferencia {
                    preferencia: p.to_string(),
                    regra: Some(regra.id.clone()),
                },
            ),
            None => (
                0,
                Origem::Regra {
                    id: regra.id.clone(),
                },
            ),
        };
        saida.push((
            classe,
            SettingChange {
                setting: setting.clone(),
                id: def.id,
                valor,
                valor_nome: def.nome_do_valor(valor).map(str::to_owned),
                valor_anterior: None,
                origem,
                explicacao: format!("{base}{extra}"),
            },
        ));
    }
    saida
}
