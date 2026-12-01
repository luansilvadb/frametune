//! Proveniência: o que o app gravou em cada (perfil, setting) e o valor que
//! havia antes dele (P06, P09).
//!
//! Fica em `proveniencia.json`, à parte de `estado.json`, e é gravado **antes**
//! de o driver salvar (write-ahead): uma queda entre salvar o DRS e salvar o
//! estado não perde o original nem faz o valor do app parecer o original.
//!
//! Uma entrada nasce na primeira gravação do app e só sai quando o ajuste volta
//! de fato ao original ou o perfil deixa de existir. Um ajuste apenas adotado
//! (já estava no valor do plano) não tem entrada e nunca é revertido.
//!
//! Uma gravação ([`EmCurso`]) ou volta ao original (`revertendo`) ainda não
//! confirmada é conciliada com o driver quando o motor é montado de novo:
//! chegou a ser salva, ou não. A entrada guarda também o que se espera
//! encontrar, para reconstituir um estado perdido.
//!
//! Uma versão anterior a este registro (v0.5.0) que rode depois grava o estado
//! e não o registro: ele é atualizado pelo estado e pelo histórico dela
//! (`Proveniencia::migrar`).

use std::collections::BTreeMap;

use nvt_drs::{ProfileRef, ProfileSnapshot, Setting, SettingLocation, SettingValue, Snapshot};
use serde::{Deserialize, Serialize};

use crate::engine::NOME_PERFIL_BASE;
use crate::estado::{Esperado, Estado, OrigemRegistro, RegistroHistorico, ValorAntes};

/// Versão do formato de `proveniencia.json`.
pub const VERSAO_PROVENIENCIA: u32 = 1;

/// Começo do motivo, no histórico, da reversão de uma setting que saiu do
/// plano (lido pela migração).
pub(crate) const MOTIVO_SAIU_DO_PLANO: &str = "saiu do plano";

/// Mesmo perfil, sem diferenciar maiúsculas.
pub(crate) fn mesmo_perfil(a: &ProfileRef, b: &ProfileRef) -> bool {
    match (a, b) {
        (ProfileRef::Base, ProfileRef::Base) => true,
        (ProfileRef::Named(x), ProfileRef::Named(y)) => x.eq_ignore_ascii_case(y),
        _ => false,
    }
}

/// Valor de (perfil, setting) antes de o app gravar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor")]
pub enum ValorOriginal {
    /// Não estava gravada no perfil (ausente, herdada ou predefinida).
    Inexistente,
    /// Gravada no próprio perfil.
    Valor(SettingValue),
}

impl ValorOriginal {
    /// O que está gravado no próprio perfil, segundo a leitura.
    pub(crate) fn lido(s: Option<&Setting>) -> Self {
        match proprio(s) {
            Some(s) => Self::Valor(s.value.clone()),
            None => Self::Inexistente,
        }
    }

    /// A leitura já é este original? Gravar um valor igual ao predefinido
    /// deixa de contar como próprio do perfil: vale o valor efetivo.
    pub(crate) fn confere(&self, s: Option<&Setting>) -> bool {
        match self {
            Self::Inexistente => proprio(s).is_none(),
            Self::Valor(v) => s.is_some_and(|s| {
                s.value == *v && (s.is_user_specified() || s.predefined.as_ref() == Some(v))
            }),
        }
    }

    pub(crate) fn antes_da_gestao(&self) -> Option<ValorAntes> {
        match self {
            Self::Inexistente => Some(ValorAntes::Inexistente),
            Self::Valor(v) => v.as_u32().map(ValorAntes::Valor),
        }
    }
}

impl From<ValorAntes> for ValorOriginal {
    fn from(v: ValorAntes) -> Self {
        match v {
            ValorAntes::Inexistente => Self::Inexistente,
            ValorAntes::Valor(v) => Self::Valor(SettingValue::Dword(v)),
        }
    }
}

/// A leitura, se a setting estiver gravada no próprio perfil.
pub(crate) fn proprio(s: Option<&Setting>) -> Option<&Setting> {
    s.filter(|s| s.is_user_specified())
}

/// O que o app fez em (perfil, setting).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntradaProveniencia {
    pub perfil: ProfileRef,
    pub id: u32,
    pub original: ValorOriginal,
    /// Valores do app que podem estar no driver: o último confirmado e, com
    /// uma gravação em curso, o novo. Vazio = outra pessoa assumiu o ajuste.
    pub gravados: Vec<u32>,
    /// A volta ao original foi pedida ao driver e ainda não foi confirmada.
    #[serde(default)]
    pub revertendo: bool,
    /// Gravação pedida ao driver e ainda não confirmada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub em_curso: Option<EmCurso>,
    /// Cópia do estado esperado deste ajuste, para reconstituir um
    /// `estado.json` perdido ou atrasado. Refeita a cada gravação em disco.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esperado: Option<Esperado>,
    /// Semeada de um estado atrasado: o driver pode ter um valor do app mais
    /// novo que os registrados.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incerta: bool,
}

/// Gravação do app entre o registro da intenção e a confirmação.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmCurso {
    /// O que passa a ser vigiado quando a gravação se confirmar.
    pub esperado: Esperado,
    /// O que o perfil tinha logo antes da gravação.
    pub antes: ValorOriginal,
    /// A entrada como era (`None` = não existia).
    pub anterior: Option<Box<EntradaProveniencia>>,
}

impl EntradaProveniencia {
    fn nova(perfil: ProfileRef, id: u32, original: ValorOriginal, gravado: u32) -> Self {
        Self {
            perfil,
            id,
            original,
            gravados: vec![gravado],
            revertendo: false,
            em_curso: None,
            esperado: None,
            incerta: false,
        }
    }

    /// Falta conferir no driver o que aconteceu com esta entrada?
    pub(crate) fn a_conciliar(&self) -> bool {
        self.revertendo || self.incerta || self.em_curso.is_some()
    }

    /// O driver está com um valor do app nesta setting? Conta o gravado no
    /// próprio perfil, mesmo que coincida com o predefinido da NVIDIA.
    pub fn valor_do_app(&self, s: Option<&Setting>) -> bool {
        s.filter(|s| s.location == SettingLocation::Current)
            .and_then(|s| s.value.as_u32())
            .is_some_and(|v| self.gravados.contains(&v))
    }
}

/// Falta conferir com o driver o que uma versão sem este registro (v0.5.0) pode
/// ter gravado sem registrar (ver [`crate::Engine::conferir_legado`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConferenciaLegado {
    /// `estado.json` se perdeu: as preferências em uso podem não ser as dela.
    pub preferencias_incertas: bool,
    /// `estado.json` se perdeu e nada diz que houve mesmo v0.5.0.
    pub duvidosa: bool,
}

/// Conteúdo de `proveniencia.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proveniencia {
    pub versao: u32,
    /// O registro pode não conter tudo o que o app gravou (estado perdido,
    /// quarentena): a restauração usa também o snapshot original.
    #[serde(default)]
    pub desconhecida: bool,
    /// Ordem da gravação, comparável com a de `estado.json`.
    #[serde(default)]
    pub sequencia: u64,
    pub entradas: Vec<EntradaProveniencia>,
    /// Vigiados que o app nunca gravou (já estavam no valor do plano).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adotados: Vec<Esperado>,
    /// Último registro do histórico gravado por uma versão que mantém este
    /// arquivo: os seguintes são de uma que não o mantém.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultimo_historico: Option<RegistroHistorico>,
    /// Migração de uma versão sem este registro, ainda não conferida.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_conferir: Option<ConferenciaLegado>,
    /// A conferência não soube dizer de quem é algum ajuste.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub duvida: bool,
}

impl Default for Proveniencia {
    fn default() -> Self {
        Self {
            versao: VERSAO_PROVENIENCIA,
            desconhecida: false,
            sequencia: 0,
            entradas: Vec::new(),
            adotados: Vec::new(),
            ultimo_historico: None,
            a_conferir: None,
            duvida: false,
        }
    }
}

impl Proveniencia {
    pub(crate) fn interpretar(s: &str) -> Result<Self, String> {
        let p: Self = serde_json::from_str(s).map_err(|e| e.to_string())?;
        if p.versao != VERSAO_PROVENIENCIA {
            return Err(format!(
                "versão {} não suportada (esperada {VERSAO_PROVENIENCIA})",
                p.versao
            ));
        }
        Ok(p)
    }

    /// Entrada de (perfil, id).
    pub fn entrada(&self, perfil: &ProfileRef, id: u32) -> Option<&EntradaProveniencia> {
        self.entradas
            .iter()
            .find(|e| e.id == id && mesmo_perfil(&e.perfil, perfil))
    }

    fn entrada_mut(&mut self, perfil: &ProfileRef, id: u32) -> Option<&mut EntradaProveniencia> {
        self.entradas
            .iter_mut()
            .find(|e| e.id == id && mesmo_perfil(&e.perfil, perfil))
    }

    /// Registra a intenção de gravar `esperado`. `lido` é o que está no driver
    /// agora; `original` vale para uma entrada nova ou assumida por outra
    /// pessoa (o original guardado antes dela não vale mais).
    ///
    /// Um valor próprio que não é do app foi posto depois dele por outra
    /// pessoa: passa a ser o original.
    pub(crate) fn vai_gravar(
        &mut self,
        esperado: &Esperado,
        lido: Option<&Setting>,
        original: ValorOriginal,
    ) {
        let (perfil, id, valor) = (&esperado.perfil, esperado.id, esperado.valor);
        let mut em_curso = EmCurso {
            esperado: esperado.clone(),
            antes: ValorOriginal::lido(lido),
            anterior: None,
        };
        let Some(e) = self.entrada_mut(perfil, id) else {
            let mut nova = EntradaProveniencia::nova(perfil.clone(), id, original, valor);
            nova.em_curso = Some(em_curso);
            self.entradas.push(nova);
            return;
        };
        em_curso.anterior = Some(Box::new(EntradaProveniencia {
            em_curso: None,
            ..e.clone()
        }));
        if e.gravados.is_empty() {
            e.original = original;
        } else if let Some(s) = proprio(lido)
            && !e.valor_do_app(lido)
            && !e.incerta
        {
            e.original = ValorOriginal::Valor(s.value.clone());
            e.gravados.clear();
        }
        e.revertendo = false;
        e.em_curso = Some(em_curso);
        if !e.gravados.contains(&valor) {
            e.gravados.push(valor);
        }
    }

    /// A releitura confirmou `valor`: os outros não estão mais no driver.
    pub(crate) fn confirmar(&mut self, perfil: &ProfileRef, id: u32, valor: u32) {
        if let Some(e) = self.entrada_mut(perfil, id) {
            e.gravados = vec![valor];
            e.revertendo = false;
            e.em_curso = None;
            e.incerta = false;
        }
    }

    /// Achado no driver com `valor`, gravado pelo app sem registro.
    pub(crate) fn reconhecida(
        &mut self,
        perfil: &ProfileRef,
        id: u32,
        original: ValorOriginal,
        valor: u32,
    ) {
        match self.entrada_mut(perfil, id) {
            Some(e) => e.original = original,
            None => self.entradas.push(EntradaProveniencia::nova(
                perfil.clone(),
                id,
                original,
                valor,
            )),
        }
        self.confirmar(perfil, id, valor);
    }

    /// A gravação em curso não chegou ao driver.
    pub(crate) fn encerrar_em_curso(&mut self, perfil: &ProfileRef, id: u32) -> Option<EmCurso> {
        self.entrada_mut(perfil, id)?.em_curso.take()
    }

    /// A entrada semeada de um estado atrasado foi conferida; `do_app` é um
    /// valor achado no driver que pode ser do app.
    pub(crate) fn conferida(&mut self, perfil: &ProfileRef, id: u32, do_app: Option<u32>) {
        if let Some(e) = self.entrada_mut(perfil, id) {
            e.incerta = false;
            e.gravados.extend(do_app);
        }
    }

    /// Cópia para gravar em disco, com o esperado atual em cada entrada e os
    /// adotados.
    pub(crate) fn com_esperados(&self, estado: &Estado) -> Self {
        let mut p = self.clone();
        for e in &mut p.entradas {
            e.esperado = estado
                .esperado
                .iter()
                .find(|x| x.id == e.id && mesmo_perfil(&x.perfil, &e.perfil))
                .cloned();
        }
        // Na conferência, vale o que se sabia antes dela: um valor da v0.5.0
        // achado no driver não passa por adotado.
        if p.a_conferir.is_some() {
            return p;
        }
        p.adotados = estado
            .esperado
            .iter()
            .filter(|x| self.entrada(&x.perfil, x.id).is_none())
            .cloned()
            .collect();
        p
    }

    /// Adotado por uma versão que mantém este registro.
    pub(crate) fn adotado(&self, perfil: &ProfileRef, id: u32) -> Option<&Esperado> {
        self.adotados
            .iter()
            .find(|x| x.id == id && mesmo_perfil(&x.perfil, perfil))
    }

    /// Repõe em `estado` (perdido ou atrasado) o que as entradas dizem estar
    /// sendo vigiado.
    pub(crate) fn reconstituir(&self, estado: &mut Estado) {
        for e in self.entradas.iter().filter_map(|e| e.esperado.as_ref()) {
            if !estado.travada(&e.alvo, &e.setting) {
                estado.registrar_esperado(e.clone());
            }
        }
    }

    pub(crate) fn marcar_revertendo(&mut self, perfil: &ProfileRef, id: u32, sim: bool) {
        if let Some(e) = self.entrada_mut(perfil, id) {
            e.revertendo = sim;
        }
    }

    /// Visto no driver, sem tratar (pausado): um valor de outra pessoa passa a
    /// ser o original. Devolve se mudou.
    pub(crate) fn observada(&mut self, perfil: &ProfileRef, id: u32, lido: &Setting) -> bool {
        let novo = ValorOriginal::Valor(lido.value.clone());
        match self.entrada_mut(perfil, id) {
            Some(e) if e.original != novo => {
                e.original = novo;
                true
            }
            _ => false,
        }
    }

    /// Outra pessoa assumiu o ajuste: nada do app está mais no driver.
    pub(crate) fn assumida(&mut self, perfil: &ProfileRef, id: u32) {
        if let Some(e) = self.entrada_mut(perfil, id) {
            e.gravados.clear();
            e.revertendo = false;
            e.em_curso = None;
            e.incerta = false;
        }
    }

    /// Volta a entrada de (perfil, id) a como era (`None` = não existia).
    pub(crate) fn repor(
        &mut self,
        perfil: &ProfileRef,
        id: u32,
        antes: Option<EntradaProveniencia>,
    ) {
        self.remover(perfil, id);
        self.entradas.extend(antes);
    }

    pub(crate) fn remover(&mut self, perfil: &ProfileRef, id: u32) {
        self.entradas
            .retain(|e| !(e.id == id && mesmo_perfil(&e.perfil, perfil)));
    }

    /// Semeia o registro de uma instalação de antes dele, a partir do estado
    /// esperado, do snapshot e do histórico. Não lê nem grava nada.
    pub(crate) fn semear(estado: &Estado, snapshot: Option<&Snapshot>) -> Self {
        let mut p = Self::default();
        let historico = gravados_no_historico(estado);
        let original = |perfil: &ProfileRef, id| original_no_snapshot(estado, snapshot, perfil, id);
        for e in &estado.esperado {
            let do_app = ValorOriginal::Valor(SettingValue::Dword(e.valor));
            let do_snapshot = original(&e.perfil, e.id);
            let do_historico = historico
                .get(&chave(&e.perfil, e.id))
                .map(|(_, antes, _)| antes.clone());
            let semente = match e.antes_da_gestao.map(ValorOriginal::from) {
                Some(antes) if antes != do_app => Some(antes),
                // "Antes" igual ao valor do app: adotado, a não ser que o
                // snapshot mostre outro valor (queda antiga, P09).
                Some(_) => do_snapshot.filter(|o| *o != do_app),
                None => match do_snapshot {
                    Some(o) => (o != do_app).then_some(o),
                    None => {
                        p.desconhecida |= do_historico.is_none();
                        do_historico
                    }
                },
            };
            if let Some(original) = semente {
                p.entradas.push(EntradaProveniencia::nova(
                    e.perfil.clone(),
                    e.id,
                    original,
                    e.valor,
                ));
            }
        }
        // Gravado pelo app e fora do esperado (travado com o valor do app).
        for ((_, id), (perfil, antes, valor)) in historico {
            if p.entrada(&perfil, id).is_some()
                || estado
                    .esperado
                    .iter()
                    .any(|e| e.id == id && mesmo_perfil(&e.perfil, &perfil))
            {
                continue;
            }
            let original = original(&perfil, id).unwrap_or(antes);
            p.entradas
                .push(EntradaProveniencia::nova(perfil, id, original, valor));
        }
        p
    }

    /// Só sobrou do estado a cópia de uma versão que não mantém este registro:
    /// acrescenta o que ela gravou e marca o que ela pode ter mudado depois
    /// para conferir com o driver.
    pub(crate) fn completar(&mut self, estado: &Estado, snapshot: Option<&Snapshot>) {
        let semeada = Self::semear(estado, snapshot);
        self.desconhecida |= semeada.desconhecida;
        for e in semeada.entradas {
            let adotado = self.adotado(&e.perfil, e.id);
            if self.entrada(&e.perfil, e.id).is_none()
                && adotado.is_none_or(|a| !e.gravados.contains(&a.valor))
            {
                self.entradas.push(e);
            }
        }
        for e in &mut self.entradas {
            e.incerta |= !e.gravados.is_empty();
        }
    }

    /// Este registro atualizado por um estado gravado depois dele por uma
    /// versão que não o mantém (v0.5.0): o que ela gravou é do app, o original
    /// já conhecido vale e o que ela deixou para a pessoa é da pessoa. Não lê
    /// nem grava nada.
    ///
    /// `estado` é o dela: o histórico diz o que fez, e
    /// [`Esperado::antes_da_gestao`] o que havia quando (re)começou a gerir.
    pub(crate) fn migrar(&self, estado: &Estado, snapshot: Option<&Snapshot>) -> Self {
        let janela = historico_depois(self.ultimo_historico.as_ref(), &estado.historico);
        let mut p = self.clone();
        p.entradas.clear();
        for e in &self.entradas {
            let esperado = estado
                .esperado
                .iter()
                .find(|x| x.id == e.id && mesmo_perfil(&x.perfil, &e.perfil));
            let snap = original_no_snapshot(estado, snapshot, &e.perfil, e.id);
            p.entradas.extend(migrar_entrada(e, janela, esperado, snap));
        }
        // O que este registro não conhece: como numa instalação de antes dele.
        let mut novo = estado.clone();
        novo.historico = janela.to_vec();
        novo.esperado.retain(|x| {
            self.entrada(&x.perfil, x.id).is_none()
                && self
                    .adotado(&x.perfil, x.id)
                    .is_none_or(|a| a.valor != x.valor || a.antes_da_gestao != x.antes_da_gestao)
        });
        let semeada = Self::semear(&novo, snapshot);
        p.desconhecida |= semeada.desconhecida;
        for mut e in semeada.entradas {
            if self.entrada(&e.perfil, e.id).is_some() {
                continue;
            }
            let mut vigiados = novo.esperado.iter();
            let vigiada = vigiados.any(|x| x.id == e.id && mesmo_perfil(&x.perfil, &e.perfil));
            if !vigiada && let Some(a) = self.adotado(&e.perfil, e.id) {
                if e.gravados.contains(&a.valor) {
                    continue;
                }
                e.original = ValorOriginal::Valor(SettingValue::Dword(a.valor));
            }
            p.entradas.push(e);
        }
        p
    }
}

/// Os registros de `historico` depois de `marca` (todos, sem ela). Entre iguais
/// (mesmo segundo), vale o último. Um travamento repetido só tem a data trocada,
/// por uma mais nova ([`Estado::registrar_historico`]).
fn historico_depois<'a>(
    marca: Option<&RegistroHistorico>,
    historico: &'a [RegistroHistorico],
) -> &'a [RegistroHistorico] {
    let Some(m) = marca else {
        return historico;
    };
    let sem_data = |r: &RegistroHistorico| {
        let mesma_data = RegistroHistorico {
            data: m.data.clone(),
            ..r.clone()
        };
        m.origem == OrigemRegistro::Usuario && *m == mesma_data && r.data >= m.data
    };
    historico
        .iter()
        .rposition(|r| r == m)
        .or_else(|| historico.iter().position(sem_data))
        .map_or(historico, |i| &historico[i + 1..])
}

/// A gestão de um ajuste parou e pode ter recomeçado com outro original.
enum Parada {
    /// Com a pessoa (o valor dela, se conhecido), ou já no original: o antes
    /// lido ao recomeçar é o original.
    Entregue(Option<ValorOriginal>),
    /// Com um valor que o próprio app pôs (a v0.5.0 desfaz para o snapshot): o
    /// original conhecido continua valendo.
    ComOApp(Vec<u32>),
}

/// Uma entrada do registro depois do que uma versão que não o mantém fez (ver
/// [`Proveniencia::migrar`]). `None` = nada do app vive mais ali.
fn migrar_entrada(
    e: &EntradaProveniencia,
    janela: &[RegistroHistorico],
    esperado: Option<&Esperado>,
    snapshot: Option<ValorOriginal>,
) -> Option<EntradaProveniencia> {
    let eventos: Vec<&RegistroHistorico> = janela
        .iter()
        .filter(|h| h.id == e.id || h.origem == OrigemRegistro::CriacaoPerfil)
        .filter(|h| mesmo_perfil(&perfil_do_historico(h), &e.perfil))
        .collect();
    // Não tocada: o que estiver em curso ainda é conciliado com o driver.
    if eventos.is_empty() && esperado.map(|x| x.valor) == e.esperado.as_ref().map(|x| x.valor) {
        return Some(e.clone());
    }
    let mut e = EntradaProveniencia {
        em_curso: None,
        revertendo: false,
        ..e.clone()
    };
    // A gestão recomeçou: sem isso, o antes não muda.
    let recomecou = e
        .esperado
        .as_ref()
        .zip(esperado)
        .is_some_and(|(a, b)| a.antes_da_gestao != b.antes_da_gestao);
    // Tudo o que o app pôs.
    let mut postos = e.gravados.clone();
    let mut parada = if e.gravados.is_empty() {
        Some(Parada::Entregue(None))
    } else if e.esperado.is_none() {
        Some(Parada::ComOApp(e.gravados.clone()))
    } else {
        None
    };
    // O original guardado vale (o de um ajuste assumido pela pessoa, não).
    let mut vale = !e.gravados.is_empty();
    // No original, por obra do app.
    let mut devolvida = false;
    // Gravada pelo app desde a última parada.
    let mut regravada = None;
    // O valor efetivo depois do último desfazer.
    let mut deixado = None;
    for h in eventos {
        let depois = h
            .depois
            .map(|v| ValorOriginal::Valor(SettingValue::Dword(v)));
        match &h.origem {
            // O perfil não existia: nada do que havia nele vale.
            OrigemRegistro::CriacaoPerfil => {
                e.original = ValorOriginal::Inexistente;
                vale = true;
                e.gravados.clear();
                parada = Some(Parada::Entregue(Some(ValorOriginal::Inexistente)));
                devolvida = true;
                regravada = None;
            }
            // Da pessoa: o que ficou no lugar (o do snapshot) também é dela.
            OrigemRegistro::Restauracao if !vale => {
                parada = Some(Parada::Entregue(snapshot.clone()));
                regravada = None;
            }
            OrigemRegistro::Plano { .. } if h.motivo.starts_with(MOTIVO_SAIU_DO_PLANO) => {
                let volta = match e.original {
                    ValorOriginal::Inexistente => Some(ValorOriginal::Inexistente),
                    ValorOriginal::Valor(_) => depois,
                };
                let p;
                (p, devolvida) = devolver(&mut e, volta);
                parada = Some(p);
                regravada = None;
            }
            OrigemRegistro::Restauracao => {
                // Removido pela v0.5.0 com um valor que não era do app.
                if let (Some(ValorOriginal::Inexistente), Some(a)) = (&snapshot, h.antes)
                    && !e.gravados.contains(&a)
                {
                    e.original = ValorOriginal::Valor(SettingValue::Dword(a));
                }
                let p;
                (p, devolvida) = devolver(&mut e, snapshot.clone());
                parada = Some(p);
                regravada = None;
            }
            // Travada com o próprio valor do app: continua do app.
            OrigemRegistro::Usuario if h.depois.is_some_and(|v| e.gravados.contains(&v)) => {}
            OrigemRegistro::Usuario => {
                e.gravados.clear();
                vale = false;
                parada = Some(Parada::Entregue(depois));
                devolvida = false;
                regravada = None;
            }
            OrigemRegistro::Plano { .. } | OrigemRegistro::Reaplicacao { .. } => {
                if let Some(v) = h.depois {
                    // Não é o que o app deixou ao desfazer: alguém o pôs.
                    let lido = h.antes.map_or(ValorOriginal::Inexistente, |a| {
                        ValorOriginal::Valor(SettingValue::Dword(a))
                    });
                    if h.antes.is_some() && deixado.is_some_and(|d| d != h.antes) {
                        parada = Some(Parada::Entregue(Some(lido.clone())));
                    }
                    if regravada.is_none()
                        && let Some(Parada::Entregue(conhecido)) = &mut parada
                    {
                        e.original = conhecido.get_or_insert(lido).clone();
                    }
                    e.gravados = vec![v];
                    postos.push(v);
                    vale = true;
                    devolvida = false;
                    regravada = Some(v);
                }
            }
        }
        deixado = (h.origem == OrigemRegistro::Restauracao).then_some(h.depois);
    }
    if let (Some(x), None) = (esperado, &parada)
        && !e.gravados.contains(&x.valor)
    {
        e.gravados.push(x.valor);
    }
    if let Some(valor) = regravada {
        let do_app = ValorOriginal::Valor(SettingValue::Dword(valor));
        let antes = esperado
            .and_then(|x| x.antes_da_gestao.map(ValorOriginal::from))
            .filter(|v| *v != do_app);
        let mut recomeco = false;
        match parada {
            Some(Parada::Entregue(conhecido)) => {
                e.original = antes.clone().or(conhecido).unwrap_or(e.original);
            }
            Some(Parada::ComOApp(p)) => {
                postos = p;
                recomeco = true;
            }
            // O desfazer dela não achou o que mudar: não há registro dele.
            None => recomeco = recomecou,
        }
        if recomeco
            && let Some(ValorOriginal::Valor(v)) = antes
            && v.as_u32().is_none_or(|v| !postos.contains(&v))
        {
            e.original = ValorOriginal::Valor(v);
        }
    }
    (!devolvida).then_some(e)
}

/// O app levou o ajuste a `volta` (`None` = não se sabe). Devolve em que pé
/// ficou a gestão e se foi mesmo ao original.
fn devolver(e: &mut EntradaProveniencia, volta: Option<ValorOriginal>) -> (Parada, bool) {
    match volta {
        Some(v) if v == e.original => {
            e.gravados.clear();
            (Parada::Entregue(Some(v)), true)
        }
        Some(ValorOriginal::Valor(v)) => {
            e.gravados = v.as_u32().into_iter().collect();
            (Parada::ComOApp(e.gravados.clone()), false)
        }
        // Removido: o original continua guardado para quando voltar a gravar.
        Some(ValorOriginal::Inexistente) | None => (Parada::ComOApp(Vec::new()), false),
    }
}

/// Perfil de um registro do histórico.
fn perfil_do_historico(h: &RegistroHistorico) -> ProfileRef {
    if h.perfil == NOME_PERFIL_BASE {
        ProfileRef::Base
    } else {
        ProfileRef::Named(h.perfil.clone())
    }
}

/// (perfil em minúsculas ou `None` para o global, id).
type Chave = (Option<String>, u32);

fn chave(perfil: &ProfileRef, id: u32) -> Chave {
    match perfil {
        ProfileRef::Base => (None, id),
        ProfileRef::Named(n) => (Some(n.to_ascii_lowercase()), id),
    }
}

/// Último valor gravado pelo app e ainda dele, segundo o histórico, com o
/// perfil e o valor efetivo de antes da primeira gravação.
fn gravados_no_historico(estado: &Estado) -> BTreeMap<Chave, (ProfileRef, ValorOriginal, u32)> {
    let mut v: BTreeMap<Chave, (ProfileRef, ValorOriginal, u32)> = BTreeMap::new();
    for h in estado.historico.iter().filter(|h| !h.setting.is_empty()) {
        let perfil = perfil_do_historico(h);
        let k = chave(&perfil, h.id);
        match (&h.origem, h.depois) {
            (OrigemRegistro::Plano { .. }, _) if h.motivo.starts_with(MOTIVO_SAIU_DO_PLANO) => {
                v.remove(&k);
            }
            (OrigemRegistro::Plano { .. } | OrigemRegistro::Reaplicacao { .. }, Some(depois)) => {
                let antes = match h.antes {
                    Some(a) => ValorOriginal::Valor(SettingValue::Dword(a)),
                    None => ValorOriginal::Inexistente,
                };
                v.entry(k).or_insert((perfil, antes, depois)).2 = depois;
            }
            // Travada com o próprio valor do app: continua do app.
            (OrigemRegistro::Usuario, depois)
                if v.get(&k).is_some_and(|(_, _, d)| Some(*d) == depois) => {}
            (OrigemRegistro::CriacaoPerfil, _) => {}
            _ => {
                v.remove(&k);
            }
        }
    }
    v
}

/// Valor de (perfil, id) no snapshot original (ou nos perfis adicionais);
/// `None` = perfil não coberto. Perfil criado pelo app não tinha nada.
fn original_no_snapshot(
    estado: &Estado,
    snapshot: Option<&Snapshot>,
    perfil: &ProfileRef,
    id: u32,
) -> Option<ValorOriginal> {
    if let ProfileRef::Named(n) = perfil
        && estado.criado_pelo_app(n)
    {
        return Some(ValorOriginal::Inexistente);
    }
    let coberto: &ProfileSnapshot = snapshot
        .into_iter()
        .flat_map(|s| s.profiles.iter())
        .chain(&estado.perfis_adicionais)
        .find(|p| mesmo_perfil(&p.profile, perfil))?;
    Some(
        coberto
            .settings
            .iter()
            .find(|s| s.id == id)
            .map_or(ValorOriginal::Inexistente, |s| {
                ValorOriginal::Valor(s.value.clone())
            }),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    fn registro(data: &str, depois: u32, origem: OrigemRegistro) -> RegistroHistorico {
        RegistroHistorico {
            data: data.into(),
            perfil: NOME_PERFIL_BASE.into(),
            setting: "limite_fps".into(),
            id: 1,
            antes: None,
            depois: Some(depois),
            origem,
            motivo: String::new(),
        }
    }

    #[test]
    fn janela_comeca_no_ultimo_registro_igual_a_marca() {
        let r = |v| registro("2026-01-01T00:00:00Z", v, OrigemRegistro::Restauracao);
        let h = [r(1), r(2), r(1), r(3)];
        assert_eq!(historico_depois(Some(&r(1)), &h), &h[3..]);
        assert_eq!(historico_depois(Some(&r(9)), &h), &h);
        assert_eq!(historico_depois(None, &h), &h);
    }

    /// A marca teve a data trocada; um travamento igual e mais velho não é ela.
    #[test]
    fn janela_de_travamento_repetido_ignora_o_mais_velho() {
        let r = |dia: u32, v| {
            let data = format!("2026-01-{dia:02}T00:00:00Z");
            registro(&data, v, OrigemRegistro::Usuario)
        };
        let h = [r(1, 77), r(2, 88), r(5, 77), r(6, 99)];
        assert_eq!(historico_depois(Some(&r(3, 77)), &h), &h[3..]);
    }

    // ── Parada::ComOApp ─────────────────────────────────────────────────────

    fn valor(v: u32) -> ValorOriginal {
        ValorOriginal::Valor(SettingValue::Dword(v))
    }

    fn vigiado(valor: u32, antes: u32) -> Esperado {
        Esperado {
            alvo: nvt_core::Alvo::Global,
            perfil: ProfileRef::Base,
            setting: "limite_fps".into(),
            id: 1,
            valor,
            origem: preferencia(),
            antes_da_gestao: Some(ValorAntes::Valor(antes)),
        }
    }

    fn preferencia() -> nvt_core::Origem {
        nvt_core::Origem::Preferencia {
            preferencia: "limite_fps".into(),
            regra: None,
        }
    }

    fn plano(antes: u32, depois: u32) -> RegistroHistorico {
        let origem = OrigemRegistro::Plano {
            origem: preferencia(),
        };
        RegistroHistorico {
            antes: Some(antes),
            ..registro("2026-01-02T00:00:00Z", depois, origem)
        }
    }

    /// O app pôs 141 sobre 60 (`vigiada` = ainda o geria) e a v0.5.0 fez
    /// `janela`, terminando em `esperado`.
    fn original_depois(
        vigiada: bool,
        janela: &[RegistroHistorico],
        esperado: &Esperado,
    ) -> ValorOriginal {
        let mut e = EntradaProveniencia::nova(ProfileRef::Base, 1, valor(60), 141);
        e.esperado = vigiada.then(|| vigiado(141, 60));
        let e = migrar_entrada(&e, janela, Some(esperado), None).unwrap();
        assert_eq!(e.gravados, [esperado.valor]);
        e.original
    }

    /// Parada com o valor do app (travada com ele): retomada por cima dele, o
    /// original fica; por cima de outro, o outro é da pessoa, mesmo que o app o
    /// tenha posto depois de retomar.
    #[test]
    fn parada_com_o_valor_do_app_so_muda_o_original_se_outro_o_trocou() {
        let o = |janela: &[_], v, antes| original_depois(false, janela, &vigiado(v, antes));
        assert_eq!(o(&[plano(141, 120)], 120, 141), valor(60));
        assert_eq!(o(&[plano(77, 120)], 120, 77), valor(77));
        let voltas = [plano(120, 130), plano(130, 120), plano(120, 165)];
        assert_eq!(o(&voltas, 165, 120), valor(120));
    }

    /// Saiu do plano com outro valor, posto pela própria v0.5.0: o original
    /// conhecido vale. Removida por ela, o que houver depois é da pessoa.
    #[test]
    fn saida_do_plano_para_um_valor_do_app_nao_muda_o_original() {
        let saiu = |depois| RegistroHistorico {
            motivo: MOTIVO_SAIU_DO_PLANO.into(),
            depois,
            ..plano(141, 0)
        };
        let o = |janela: &[_], antes| original_depois(true, janela, &vigiado(120, antes));
        assert_eq!(o(&[saiu(Some(50)), plano(50, 120)], 50), valor(60));
        assert_eq!(o(&[saiu(Some(50)), plano(77, 120)], 77), valor(77));
        assert_eq!(o(&[saiu(None), plano(141, 120)], 141), valor(141));
    }
}
