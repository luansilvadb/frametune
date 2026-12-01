//! A camada do driver em `ObterMapa`: por regra e alvo, o que está valendo, o
//! que falta e por quê.
//!
//! Só leitura, garantida pelo tipo: tudo é `&self`, então nada renova o motor
//! (o que poderia renomear ou salvar estado), varre jogos, aplica, trata deriva
//! ou mexe em agendamentos. Usa a sessão do driver e o estado já abertos.

use super::*;

use nvt_core::{Escopo, MotivoNaoAplicada, Rule, SettingChange, Status};
use nvt_drs::{Setting, SettingLocation};
use nvt_engine::{EntradaProveniencia, JogoResolvido, TratamentoDeriva, Travada, ValorOriginal};
use nvt_ipc::{CamadaMapa, EstadoMapa, FalhaMapa, ItemMapa};

/// Valor de antes do app num ajuste que não existia no perfil.
pub(crate) const PADRAO: &str = "padrão";

/// A conta que pediu o mapa.
pub(crate) struct QuemPediu {
    /// Regras experimentais do driver que ela aceitou.
    pub aceites: BTreeSet<String>,
    /// É a da sessão de console (a única cujo aceite vale no driver).
    pub console: bool,
}

/// O que o núcleo (ou a falta do driver) sabe para o mapa.
pub(crate) struct ParteDriver {
    pub estado: nvt_ipc::Estado,
    pub itens: Vec<ItemMapa>,
    /// Por que o driver não pôde ser lido.
    pub indisponivel: Option<String>,
    pub lido_unix: Option<u64>,
    pub varredura_unix: Option<u64>,
    pub somente_leitura: bool,
}

/// Item sem ajuste nem valores.
pub(crate) fn item(
    camada: CamadaMapa,
    regra: Option<&str>,
    (alvo, nome_alvo): (&str, &str),
    estado: EstadoMapa,
    motivo: impl Into<Option<String>>,
) -> ItemMapa {
    ItemMapa {
        camada,
        regra: regra.map(str::to_owned),
        preferencia: None,
        alvo: alvo.to_owned(),
        nome_alvo: nome_alvo.to_owned(),
        setting: None,
        nome_setting: String::new(),
        estado,
        motivo: motivo.into(),
        antes: None,
        depois: None,
        falha: None,
        aceite: None,
    }
}

/// Por que os ajustes estão parados.
pub(crate) fn texto_pausa(m: MotivoPausa) -> &'static str {
    match m {
        MotivoPausa::Desfazer => "pausados pelo Desfazer tudo, até ligar a otimização",
        MotivoPausa::ResetExterno => {
            "pausados porque muitos ajustes voltaram ao padrão por fora, até ligar a otimização"
        }
        MotivoPausa::EstadoPerdido => {
            "pausados porque o registro do serviço se perdeu, até ligar a otimização"
        }
    }
}

/// Valor em palavras simples: o nome do catálogo, senão o da referência.
fn valor(def: Option<&DefSetting>, v: Option<u32>) -> Option<String> {
    let v = v?;
    let Some(nome) = def.and_then(|d| d.nome_do_valor(v)) else {
        return match def {
            Some(d) if d.faixa.is_some_and(|f| f.contem(v)) => Some(format!("{v} FPS")),
            _ => nomes::valor(def, Some(v)),
        };
    };
    Some(match nome {
        "off" => "desligado".into(),
        "on" => "ligado".into(),
        "force_off" | "forcar_off" => "forçado desligado".into(),
        "force_on" => "forçado ligado".into(),
        "aplicacao" => "a cargo do jogo".into(),
        "usuario" => "a cargo do usuário".into(),
        "desempenho_maximo" => "desempenho máximo".into(),
        "tela_cheia_e_janela" => "tela cheia e janela".into(),
        "na" => "não definido".into(),
        n if n.chars().count() == 1 => format!("modelo {}", n.to_uppercase()),
        n => n.replace('_', " "),
    })
}

/// O valor lido e a camada de onde vem, quando não é gravado no próprio perfil.
fn texto_atual(def: Option<&DefSetting>, lido: Option<&Setting>) -> String {
    let Some(s) = lido.filter(|s| s.location != SettingLocation::Default) else {
        return PADRAO.to_owned();
    };
    let v = match s.value.as_u32() {
        Some(v) => valor(def, Some(v)).unwrap_or_default(),
        None => "valor não numérico".to_owned(),
    };
    match s.location {
        SettingLocation::Global | SettingLocation::Base => format!("{v}, do perfil global"),
        _ if s.is_current_predefined => format!("{v}, predefinido da NVIDIA"),
        _ => v,
    }
}

fn texto_da_trava(def: Option<&DefSetting>, v: Option<u32>) -> String {
    valor(def, v).unwrap_or_else(|| PADRAO.to_owned())
}

fn texto_original(def: Option<&DefSetting>, o: &ValorOriginal) -> Option<String> {
    match o {
        ValorOriginal::Inexistente => Some(PADRAO.to_owned()),
        ValorOriginal::Valor(v) => valor(def, v.as_u32()),
    }
}

/// Uma condição de regra em palavras simples.
fn condicao(nome: &str) -> String {
    match nome {
        "jogo_competitivo" => "ser jogo competitivo da lista".into(),
        "jogo_reflex" => "o jogo ter Reflex".into(),
        "jogo_dlss" | "jogo_dlss_min" => "o jogo ter DLSS".into(),
        "jogo_api" => "API gráfica do jogo".into(),
        "arquitetura" => "geração da placa".into(),
        "tem_tensor_cores" => "a placa ter Tensor Cores".into(),
        "sincronismo" => "sincronismo escolhido".into(),
        "qualidade" => "perfil escolhido".into(),
        "limite_fps_definido" => "ter limite de FPS escolhido".into(),
        "refresh_conhecido" => "taxa da tela conhecida".into(),
        "vrr_ativo" => "VRR (G-SYNC) ligado na tela".into(),
        "vrr_possivel" => "a tela aceitar VRR".into(),
        outra => outra.replace('_', " "),
    }
}

fn sim_nao(v: &str) -> &str {
    match v {
        "true" => "sim",
        "false" => "não",
        outro => outro,
    }
}

/// Por que a regra não vale neste alvo.
fn texto_motivo(m: &MotivoNaoAplicada) -> String {
    use MotivoNaoAplicada as M;
    match m {
        M::JogoSemDlss => "o jogo não tem DLSS".into(),
        M::ArquiteturaNaoPrecisa { arquitetura } => {
            format!("esta placa ({}) não precisa", arquitetura.nome_regra())
        }
        M::SemTensorCores => "a placa não tem Tensor Cores".into(),
        M::Experimental => "experimental: espera o seu aceite".into(),
        M::BloqueadaPeloTetoDeQualidade { .. } => {
            "perde mais imagem do que o perfil escolhido permite".into()
        }
        M::EscolhaDoUsuario { .. } => "escolha sua".into(),
        M::ConflitoComRegraMaisEspecifica { regra } => format!("vale no lugar dela: {regra}"),
        M::FatoDesconhecido { fato } => format!("não se sabe: {}", condicao(fato)),
        M::CondicaoNaoAtendida { condicao: c, .. } if c == "aplicar" => {
            "o valor calculado não é aceito pelo driver".into()
        }
        M::CondicaoNaoAtendida {
            condicao: c,
            esperado,
            encontrado,
        } => format!(
            "pede {}: {}; aqui: {}",
            condicao(c),
            sim_nao(esperado),
            sim_nao(encontrado)
        ),
    }
}

/// Em que alvo a regra está.
struct AlvoMapa {
    perfil: ProfileRef,
    nome: String,
}

impl AlvoMapa {
    fn chave(&self) -> String {
        perfil_ipc(&self.perfil)
    }
}

impl<'a, S: DriverStore> Nucleo<'a, S> {
    /// Estado da camada do driver para quem pediu.
    pub(crate) fn mapa(&self, quem: &QuemPediu) -> ParteDriver {
        let (itens, indisponivel) = match self.planejar_lido() {
            Ok(diff) => (self.itens_do_mapa(&diff, quem), None),
            Err(e) => {
                let motivo = format!("o driver não pôde ser lido: {e}");
                let itens = itens_do_registro(self.engine.armazem(), &self.regras_drs, &motivo);
                (itens, Some(motivo))
            }
        };
        ParteDriver {
            estado: self.estado_lido(Ok(())),
            itens,
            indisponivel,
            lido_unix: Some(self.lido_unix),
            varredura_unix: self.varrido_unix,
            somente_leitura: !self.pode_gravar(),
        }
    }

    fn itens_do_mapa(&self, diff: &Diff, quem: &QuemPediu) -> Vec<ItemMapa> {
        let mut v: Vec<ItemMapa> = Vec::new();
        let mut vistos: BTreeSet<(String, u32)> = BTreeSet::new();
        let por_fora = self.mudados_por_fora();
        for m in &diff.mudancas {
            vistos.insert((perfil_ipc(&m.perfil).to_lowercase(), m.mudanca.id));
            v.push(self.item_a_mudar(diff, m, quem, &por_fora));
        }
        for m in &diff.conformes {
            vistos.insert((perfil_ipc(&m.perfil).to_lowercase(), m.mudanca.id));
            v.push(self.item_conforme(diff, m, quem));
        }
        for r in &diff.plano.respeitadas {
            let a = self.alvo_mapa(diff, &r.alvo);
            vistos.insert((a.chave().to_lowercase(), r.mudanca.id));
            let mut i = self.item_da_mudanca(&a, &r.mudanca, EstadoMapa::Travado, quem);
            let mut travadas = self.engine.estado().travadas.iter();
            let trava =
                travadas.find(|t| t.setting == r.mudanca.setting && mesmo_alvo(&t.alvo, &r.alvo));
            self.marcar_travado(&mut i, trava, &a.perfil, r.mudanca.id);
            v.push(i);
        }
        for s in &diff.plano.experimentais {
            let a = self.alvo_mapa(diff, &s.alvo);
            for m in &s.mudancas {
                let mut i = self.item_da_mudanca(&a, m, EstadoMapa::SemAceite, quem);
                i.antes = self.valor_lido(&a.perfil, m.id);
                i.motivo = Some(
                    if quem.aceites.contains(&s.regra) {
                        "o seu aceite só vale no driver com a sua conta no console"
                    } else {
                        "experimental: espera o seu aceite"
                    }
                    .into(),
                );
                v.push(i);
            }
        }
        for r in &diff.reverter {
            if r.acao == AcaoReversao::SoDeixarDeVigiar {
                continue;
            }
            vistos.insert((perfil_ipc(&r.esperado.perfil).to_lowercase(), r.esperado.id));
            v.push(self.item_a_reverter(diff, r, quem, &por_fora));
        }
        self.travas_fora_do_plano(diff, &mut vistos, &mut v);
        self.itens_de_fora_do_plano(diff, quem, &vistos, &mut v);
        self.regras_sem_item(diff, &mut v);
        for i in &mut v {
            i.aceite = i.regra.as_ref().and_then(|id| self.aceite_de(id, quem));
        }
        v
    }

    fn aceite_de(&self, regra: &str, quem: &QuemPediu) -> Option<bool> {
        self.regras_drs
            .regras
            .iter()
            .any(|r| r.id == regra && r.status == Status::Experimental)
            .then(|| quem.aceites.contains(regra))
    }

    fn alvo_mapa(&self, diff: &Diff, alvo: &Alvo) -> AlvoMapa {
        match alvo {
            Alvo::Global => AlvoMapa {
                perfil: ProfileRef::Base,
                nome: "todos os jogos".into(),
            },
            Alvo::Jogo(id) => AlvoMapa {
                perfil: ProfileRef::Named(id.clone()),
                nome: diff
                    .jogos
                    .iter()
                    .find(|j| mesmo_nome_perfil(&j.perfil, id))
                    .map_or_else(|| id.clone(), |j| j.entrada.nome.clone()),
            },
        }
    }

    fn valor_lido(&self, perfil: &ProfileRef, id: u32) -> Option<String> {
        let lido = self.engine.store().ler_setting(perfil, id).ok().flatten();
        let def = self.regras_drs.catalogo.por_id(id);
        valor(def, lido.and_then(|s| s.value.as_u32()))
    }

    /// O que um ajuste travado tem agora no driver e, se for outro, o que tinha
    /// quando foi travado. Sem leitura, fica o da trava, com a ressalva.
    fn marcar_travado(
        &self,
        i: &mut ItemMapa,
        trava: Option<&Travada>,
        perfil: &ProfileRef,
        id: u32,
    ) {
        let def = self.regras_drs.catalogo.por_id(id);
        let motivo = trava.map(|t| t.motivo.clone());
        let partes = match self.engine.store().ler_setting(perfil, id) {
            Ok(lido) => {
                i.antes = Some(texto_atual(def, lido.as_ref()));
                let lido = lido.and_then(|s| s.value.as_u32());
                let mudou = trava.filter(|t| t.valor_usuario != lido);
                let mudou =
                    mudou.map(|t| format!("{TRAVADO_EM}{}", texto_da_trava(def, t.valor_usuario)));
                [mudou, motivo]
            }
            Err(_) => {
                i.antes = trava.map(|t| texto_da_trava(def, t.valor_usuario));
                [motivo, Some(SEM_CONFERIR.to_owned())]
            }
        };
        let partes: Vec<String> = partes.into_iter().flatten().collect();
        i.motivo = (!partes.is_empty()).then(|| partes.join("; "));
    }

    /// Regra e preferência a mostrar. O limite desligado por um arquivo de jogo
    /// (F3-13) vem de um aceite da conta do console: as outras não veem a regra.
    fn origem(&self, o: &Origem, quem: &QuemPediu) -> (Option<String>, Option<String>) {
        let regra = o
            .regra()
            .filter(|id| quem.console || self.regras_drs.regras.iter().any(|r| r.id == *id))
            .map(str::to_owned);
        let preferencia = match o {
            Origem::Preferencia { preferencia, .. } => Some(preferencia.clone()),
            Origem::Regra { .. } => None,
        };
        (regra, preferencia)
    }

    fn item_da_mudanca(
        &self,
        a: &AlvoMapa,
        m: &SettingChange,
        estado: EstadoMapa,
        quem: &QuemPediu,
    ) -> ItemMapa {
        let def = self.def(&m.setting);
        let (regra, preferencia) = self.origem(&m.origem, quem);
        let mut i = item(
            CamadaMapa::Driver,
            regra.as_deref(),
            (&a.chave(), &a.nome),
            estado,
            None,
        );
        i.preferencia = preferencia;
        i.setting = Some(m.setting.clone());
        i.nome_setting = def.map_or_else(|| m.setting.clone(), nomes::nome_setting);
        i.depois = valor(def, Some(m.valor));
        i.falha = self.falha_de(&a.perfil, m.id);
        i
    }

    fn falha_de(&self, perfil: &ProfileRef, id: u32) -> Option<FalhaMapa> {
        self.falhas.get(&chave_falha(perfil, id)).cloned()
    }

    /// Vigiados que alguém mudou e o ciclo ainda não tratou.
    fn mudados_por_fora(&self) -> BTreeSet<(String, u32)> {
        let Ok(deriva) = self.engine.verificar_deriva() else {
            return BTreeSet::new();
        };
        let v = deriva.divergencias.iter().map(|d| &d.esperado);
        v.map(|e| chave_falha(&e.perfil, e.id)).collect()
    }

    /// Por que uma gravação ainda não foi feita. A restauração pendente vence a
    /// pausa, que é dela.
    fn por_que_falta(&self, falha: Option<&FalhaMapa>, por_fora: bool) -> (EstadoMapa, String) {
        if !self.pode_gravar() {
            return (
                EstadoMapa::Pendente,
                "o serviço está em modo somente leitura".into(),
            );
        }
        if self.servico.restauracao_pendente_desde_unix.is_some() {
            return (EstadoMapa::Pausado, "espera o Desfazer terminar".into());
        }
        if let Some(m) = self.servico.motivo_da_pausa() {
            return (EstadoMapa::Pausado, texto_pausa(m).into());
        }
        let adiamento = self.adiamento_ipc();
        // Já tratada e só à espera do jogo fechar, ou tentada: vale o de baixo.
        let tratada = falha.is_some()
            || adiamento
                .as_ref()
                .is_some_and(|a| a.acao == nvt_ipc::AcaoAdiada::TratarDeriva);
        if por_fora && !tratada {
            return (
                EstadoMapa::Pendente,
                "mudou por fora; o app vai conferir".into(),
            );
        }
        if let Some(a) = adiamento {
            return (EstadoMapa::PendenteJogoAberto, texto_adiamento(&a));
        }
        match falha {
            Some(f) => (EstadoMapa::Falhou, f.motivo.clone()),
            None => (EstadoMapa::Pendente, "entra no próximo ciclo".into()),
        }
    }

    fn item_a_mudar(
        &self,
        diff: &Diff,
        m: &nvt_engine::MudancaPlanejada,
        quem: &QuemPediu,
        por_fora: &BTreeSet<(String, u32)>,
    ) -> ItemMapa {
        let a = self.alvo_mapa(diff, &m.alvo);
        let mut i = self.item_da_mudanca(&a, &m.mudanca, EstadoMapa::Pendente, quem);
        if self.marcar_a_desfazer(&mut i, &m.perfil, m.mudanca.id) {
            return i;
        }
        i.antes = valor(self.def(&m.mudanca.setting), m.mudanca.valor_anterior);
        let por_fora = por_fora.contains(&chave_falha(&m.perfil, m.mudanca.id));
        let (estado, motivo) = self.por_que_falta(i.falha.as_ref(), por_fora);
        (i.estado, i.motivo) = (estado, Some(motivo));
        i
    }

    fn item_conforme(
        &self,
        diff: &Diff,
        m: &nvt_engine::MudancaPlanejada,
        quem: &QuemPediu,
    ) -> ItemMapa {
        let a = self.alvo_mapa(diff, &m.alvo);
        let mut i = self.item_da_mudanca(&a, &m.mudanca, EstadoMapa::JaEstava, quem);
        let prov = self.engine.armazem().proveniencia();
        let lido = self.engine.store().ler_setting(&m.perfil, m.mudanca.id);
        let lido = lido.ok().flatten();
        match prov.entrada(&m.perfil, m.mudanca.id) {
            Some(p) if p.valor_do_app(lido.as_ref()) => self.marcar_aplicado(&mut i, p),
            _ if prov.a_conferir.is_some() => {
                i.motivo = Some(
                    "ainda falta conferir se foi uma versão anterior do app que gravou".into(),
                );
            }
            _ if prov.desconhecida || prov.duvida => {
                i.motivo = Some("o registro está incompleto: pode ter sido o app".into());
            }
            _ => {}
        }
        i
    }

    fn marcar_aplicado(&self, i: &mut ItemMapa, p: &EntradaProveniencia) {
        i.estado = EstadoMapa::Aplicado;
        i.antes = texto_original(self.regras_drs.catalogo.por_id(p.id), &p.original);
        i.motivo = if self.servico.restauracao_pendente_desde_unix.is_some() {
            let quando = match self.adiamento_ipc() {
                Some(a) if a.lista_indisponivel => " quando der para ver se há jogo aberto",
                Some(_) => " quando o jogo fechar",
                None => "",
            };
            Some(format!(
                "vai voltar ao valor de antes{quando} (Desfazer pendente)"
            ))
        } else if p.em_curso.is_some() || p.revertendo || p.incerta {
            Some("a última gravação ainda não foi confirmada".into())
        } else {
            None
        };
    }

    /// Com o Desfazer pendente, o valor do app que ainda vale: o plano novo (que
    /// não será aplicado) não importa. `false` = não é o caso.
    fn marcar_a_desfazer(&self, i: &mut ItemMapa, perfil: &ProfileRef, id: u32) -> bool {
        if self.servico.restauracao_pendente_desde_unix.is_none() {
            return false;
        }
        let Ok(lido) = self.engine.store().ler_setting(perfil, id) else {
            return false;
        };
        let prov = self.engine.armazem().proveniencia();
        let Some(p) = prov.entrada(perfil, id) else {
            return false;
        };
        if !p.valor_do_app(lido.as_ref()) {
            return false;
        }
        self.marcar_aplicado(i, p);
        let def = self.regras_drs.catalogo.por_id(id);
        i.depois = valor(def, lido.and_then(|s| s.value.as_u32()));
        true
    }

    fn item_a_reverter(
        &self,
        diff: &Diff,
        r: &nvt_engine::Reversao,
        quem: &QuemPediu,
        por_fora: &BTreeSet<(String, u32)>,
    ) -> ItemMapa {
        let e = &r.esperado;
        let a = self.alvo_mapa(diff, &e.alvo);
        let def = self.def(&e.setting);
        let (regra, preferencia) = self.origem(&e.origem, quem);
        let falha = self.falha_de(&e.perfil, e.id);
        let por_fora = por_fora.contains(&chave_falha(&e.perfil, e.id));
        let (estado, motivo) = self.por_que_falta(falha.as_ref(), por_fora);
        let mut i = item(
            CamadaMapa::Driver,
            regra.as_deref(),
            (&perfil_ipc(&e.perfil), &a.nome),
            estado,
            format!("saiu do plano e volta ao valor de antes ({motivo})"),
        );
        i.preferencia = preferencia;
        i.setting = Some(e.setting.clone());
        i.nome_setting = def.map_or_else(|| e.setting.clone(), nomes::nome_setting);
        i.antes = valor(def, r.atual);
        i.depois = match &r.acao {
            AcaoReversao::Gravar(v) => valor(def, v.as_u32()),
            _ => Some(PADRAO.to_owned()),
        };
        i.falha = falha;
        self.marcar_a_desfazer(&mut i, &e.perfil, e.id);
        i
    }

    /// Travas de ajustes que o plano de agora não traz (perfil escolhido, jogo
    /// desinstalado, perfil com erro): continuam valendo.
    fn travas_fora_do_plano(
        &self,
        diff: &Diff,
        vistos: &mut BTreeSet<(String, u32)>,
        v: &mut Vec<ItemMapa>,
    ) {
        for t in &self.engine.estado().travadas {
            let no_plano = diff
                .plano
                .respeitadas
                .iter()
                .any(|r| r.mudanca.setting == t.setting && mesmo_alvo(&r.alvo, &t.alvo));
            if no_plano {
                continue;
            }
            let a = self.alvo_mapa(diff, &t.alvo);
            let mut i = item_travado(t, &a.nome, &self.regras_drs, SEM_CONFERIR);
            if let Some(def) = self.def(&t.setting) {
                vistos.insert(chave_falha(&a.perfil, def.id));
                self.marcar_travado(&mut i, Some(t), &a.perfil, def.id);
                i.motivo = i.motivo.map(|m| format!("{m}; fora do plano de agora"));
            }
            v.push(i);
        }
    }

    /// Gravado pelo app, valendo, e fora do plano de agora (jogo que sumiu da
    /// procura, perfil com erro).
    fn itens_de_fora_do_plano(
        &self,
        diff: &Diff,
        quem: &QuemPediu,
        vistos: &BTreeSet<(String, u32)>,
        v: &mut Vec<ItemMapa>,
    ) {
        for p in &self.engine.armazem().proveniencia().entradas {
            let chave = perfil_ipc(&p.perfil);
            if p.gravados.is_empty() || vistos.contains(&(chave.to_lowercase(), p.id)) {
                continue;
            }
            let Ok(lido) = self.engine.store().ler_setting(&p.perfil, p.id) else {
                continue;
            };
            if !p.valor_do_app(lido.as_ref()) {
                continue;
            }
            let def = self.regras_drs.catalogo.por_id(p.id);
            let esperado = p.esperado.as_ref();
            let (regra, preferencia) =
                esperado.map_or((None, None), |e| self.origem(&e.origem, quem));
            let nome = match &p.perfil {
                ProfileRef::Base => "todos os jogos".to_owned(),
                ProfileRef::Named(n) => diff
                    .jogos
                    .iter()
                    .find(|j| mesmo_nome_perfil(&j.perfil, n))
                    .map_or_else(|| n.clone(), |j| j.entrada.nome.clone()),
            };
            let mut i = item(
                CamadaMapa::Driver,
                regra.as_deref(),
                (&chave, &nome),
                EstadoMapa::Aplicado,
                None,
            );
            self.marcar_aplicado(&mut i, p);
            i.motivo = i
                .motivo
                .or_else(|| Some("fora do plano de agora (jogo não encontrado ou travado)".into()));
            i.preferencia = preferencia;
            i.setting = def.map(|d| d.nome.clone());
            i.nome_setting = def.map(nomes::nome_setting).unwrap_or_default();
            i.depois = valor(def, lido.and_then(|s| s.value.as_u32()));
            v.push(i);
        }
    }

    /// O motivo de cada regra que não gerou item num alvo.
    fn regras_sem_item(&self, diff: &Diff, v: &mut Vec<ItemMapa>) {
        let caps = &diff.capacidades;
        let prefs = self.engine.estado().preferencias_efetivas();
        let com_item: BTreeSet<(String, String)> = v
            .iter()
            .filter_map(|i| Some((i.regra.clone()?, i.alvo.to_lowercase())))
            .collect();
        let tem =
            |regra: &Rule, alvo: &str| com_item.contains(&(regra.id.clone(), alvo.to_lowercase()));
        for d in &diff.plano.descartes {
            // O que perdeu só num ajuste ainda aparece; o resto vem abaixo.
            let (Some(id), Some(setting)) = (&d.regra, &d.setting) else {
                continue;
            };
            let a = self.alvo_mapa(diff, &d.alvo);
            let mut i = item(
                CamadaMapa::Driver,
                Some(id),
                (&a.chave(), &a.nome),
                EstadoMapa::NaoSeAplica,
                d.motivo.clone(),
            );
            i.nome_setting = self
                .def(setting)
                .map_or_else(|| setting.clone(), nomes::nome_setting);
            i.setting = Some(setting.clone());
            v.push(i);
        }
        let descartada = |regra: &Rule, alvo: &Alvo| {
            diff.plano.descartes.iter().any(|d| {
                d.regra.as_deref() == Some(regra.id.as_str())
                    && d.setting.is_some()
                    && mesmo_alvo(&d.alvo, alvo)
            })
        };
        for regra in &self.regras_drs.regras {
            match regra.escopo {
                Escopo::Global => {
                    if tem(regra, PERFIL_GLOBAL) || descartada(regra, &Alvo::Global) {
                        continue;
                    }
                    let falhas = regra.quando.falhas(caps, None, &prefs);
                    let motivo = if falhas.is_empty() {
                        diff.plano
                            .descartes
                            .iter()
                            .find(|d| d.regra.as_deref() == Some(regra.id.as_str()))
                            .map_or_else(
                                || "outro ajuste vale no lugar dela".to_owned(),
                                |d| d.motivo.clone(),
                            )
                    } else {
                        texto_motivo(&regra.motivo_nao_casou(&falhas, caps.arquitetura))
                    };
                    v.push(item(
                        CamadaMapa::Driver,
                        Some(&regra.id),
                        (PERFIL_GLOBAL, "todos os jogos"),
                        EstadoMapa::NaoSeAplica,
                        motivo,
                    ));
                }
                Escopo::PorJogo => {
                    for j in &diff.jogos {
                        if !tem(regra, &j.perfil)
                            && !descartada(regra, &Alvo::Jogo(j.perfil.clone()))
                        {
                            v.push(self.regra_fora_do_jogo(diff, regra, j));
                        }
                    }
                    for j in &diff.ignorados {
                        v.push(item(
                            CamadaMapa::Driver,
                            Some(&regra.id),
                            (&j.nome, &j.nome),
                            EstadoMapa::NaoDisponivel,
                            j.motivo.clone(),
                        ));
                    }
                    if diff.jogos.is_empty() && diff.ignorados.is_empty() {
                        let (estado, motivo) = if self.varrido_unix.is_some() {
                            (EstadoMapa::NaoSeAplica, "nenhum jogo encontrado")
                        } else {
                            (EstadoMapa::NaoDisponivel, "ainda não procurou jogos")
                        };
                        v.push(item(
                            CamadaMapa::Driver,
                            Some(&regra.id),
                            ("jogos", "jogos"),
                            estado,
                            motivo.to_owned(),
                        ));
                    }
                }
            }
        }
    }

    fn regra_fora_do_jogo(&self, diff: &Diff, regra: &Rule, j: &JogoResolvido) -> ItemMapa {
        let motivo = diff
            .plano
            .resumos
            .get(&j.perfil)
            .and_then(|r| r.nao_aplicadas.iter().find(|n| n.regra == regra.id))
            .map_or_else(
                || "outro ajuste vale no lugar dela neste jogo".to_owned(),
                |n| texto_motivo(&n.motivo),
            );
        item(
            CamadaMapa::Driver,
            Some(&regra.id),
            (&j.perfil, &j.entrada.nome),
            EstadoMapa::NaoSeAplica,
            motivo,
        )
    }

    // ── Falhas do ciclo (para o mapa; só memória) ──────────────────────────

    /// Depois de aplicar: o que deu certo sai, o que não deu entra.
    pub(super) fn guardar_falhas(&mut self, diff: &Diff, ap: &Aplicacao) {
        let quando = agora_unix();
        self.falhas.clear();
        for m in &diff.mudancas {
            if ap.verificadas.contains(m) {
                continue;
            }
            let lido = ap.falhas.iter().find(|(f, _)| f == m);
            let motivo = match lido {
                Some((_, lido)) => {
                    let def = self.def(&m.mudanca.setting);
                    let lido = valor(def, *lido).unwrap_or_else(|| PADRAO.to_owned());
                    format!("gravado, mas o driver devolveu: {lido}")
                }
                None => erro_do_perfil(&ap.erros, &m.perfil),
            };
            self.falhas.insert(
                chave_falha(&m.perfil, m.mudanca.id),
                FalhaMapa {
                    motivo,
                    quando_unix: Some(quando),
                },
            );
        }
        for r in &diff.reverter {
            if r.acao != AcaoReversao::SoDeixarDeVigiar && !ap.revertidas.contains(&r.esperado) {
                let motivo = erro_do_perfil(&ap.erros, &r.esperado.perfil);
                self.falhas.insert(
                    chave_falha(&r.esperado.perfil, r.esperado.id),
                    FalhaMapa {
                        motivo,
                        quando_unix: Some(quando),
                    },
                );
            }
        }
    }

    /// A aplicação inteira falhou (jogo aberto não é falha).
    pub(super) fn guardar_falha_geral(&mut self, diff: &Diff, e: &ErroEngine) {
        if matches!(e, ErroEngine::Adiada(_)) {
            return;
        }
        let falha = FalhaMapa {
            motivo: e.to_string(),
            quando_unix: Some(agora_unix()),
        };
        for m in &diff.mudancas {
            self.falhas
                .insert(chave_falha(&m.perfil, m.mudanca.id), falha.clone());
        }
    }

    /// Reaplicação depois de um reset do driver.
    pub(super) fn guardar_falhas_deriva(&mut self, t: &TratamentoDeriva) {
        for e in &t.reaplicadas {
            self.falhas.remove(&chave_falha(&e.perfil, e.id));
        }
        for (e, lido) in &t.falhas {
            let lido = valor(self.def(&e.setting), *lido).unwrap_or_else(|| PADRAO.to_owned());
            self.falhas.insert(
                chave_falha(&e.perfil, e.id),
                FalhaMapa {
                    motivo: format!("recolocado, mas o driver devolveu: {lido}"),
                    quando_unix: Some(agora_unix()),
                },
            );
        }
    }
}

fn chave_falha(perfil: &ProfileRef, id: u32) -> (String, u32) {
    (perfil_ipc(perfil).to_lowercase(), id)
}

/// O erro isolado deste perfil (as mensagens do motor citam o nome dele).
fn erro_do_perfil(erros: &[String], perfil: &ProfileRef) -> String {
    let nome = format!("“{}”", nvt_engine::nome_perfil(perfil));
    erros
        .iter()
        .find(|e| e.contains(&nome))
        .cloned()
        .unwrap_or_else(|| "a gravação não foi confirmada".to_owned())
}

/// Começo do motivo de uma trava cujo ajuste tem agora outro valor.
pub(crate) const TRAVADO_EM: &str = "a pessoa tinha travado em ";

/// Motivo de uma trava cujo valor não pôde ser lido.
const SEM_CONFERIR: &str = "segundo o registro do app, sem conferir agora";

/// Uma trava fora de qualquer regra, com o valor de quando foi travada.
fn item_travado(
    t: &Travada,
    nome: &str,
    regras: &nvt_core::ConjuntoRegras,
    ressalva: &str,
) -> ItemMapa {
    let def = regras.catalogo.get(&t.setting);
    let alvo = match &t.alvo {
        Alvo::Global => PERFIL_GLOBAL,
        Alvo::Jogo(id) => id.as_str(),
    };
    let mut i = item(
        CamadaMapa::Driver,
        None,
        (alvo, nome),
        EstadoMapa::Travado,
        format!("{}; {ressalva}", t.motivo),
    );
    i.setting = Some(t.setting.clone());
    i.nome_setting = def.map_or_else(|| t.setting.clone(), nomes::nome_setting);
    i.antes = Some(texto_da_trava(def, t.valor_usuario));
    i
}

/// Por que o portão adiou.
pub(crate) fn texto_adiamento(a: &nvt_ipc::Adiamento) -> String {
    if a.lista_indisponivel {
        "não deu para ver se há jogo aberto".to_owned()
    } else {
        format!("espera fechar: {}", a.processos.join(", "))
    }
}

/// Sem o driver: o que o registro do app diz ter gravado e o que está travado,
/// sem conferir, e cada regra como não disponível.
pub(crate) fn itens_do_registro(
    armazem: &Armazem,
    regras: &nvt_core::ConjuntoRegras,
    motivo: &str,
) -> Vec<ItemMapa> {
    let mut v = Vec::new();
    for p in &armazem.proveniencia().entradas {
        let do_estado = || {
            let mut esperados = armazem.estado.esperado.iter();
            esperados.find(|e| e.id == p.id && e.perfil == p.perfil)
        };
        let Some(e) = p.esperado.as_ref().or_else(do_estado) else {
            continue;
        };
        let Some(valor_app) = p.gravados.last() else {
            continue;
        };
        let Some(regra) = e.origem.regra() else {
            continue;
        };
        // A origem F3-13 é de um aceite de outra camada, que aqui não se confere.
        if !regras.regras.iter().any(|r| r.id == regra) {
            continue;
        }
        let def = regras.catalogo.por_id(p.id);
        let nome = match &p.perfil {
            ProfileRef::Base => "todos os jogos",
            ProfileRef::Named(n) => n.as_str(),
        };
        let mut i = item(
            CamadaMapa::Driver,
            Some(regra),
            (&perfil_ipc(&p.perfil), nome),
            EstadoMapa::NaoDisponivel,
            format!("gravado pelo app, segundo o registro dele, sem conferir agora ({motivo})"),
        );
        i.setting = Some(e.setting.clone());
        i.nome_setting = def.map(nomes::nome_setting).unwrap_or_default();
        i.antes = texto_original(def, &p.original);
        i.depois = valor(def, Some(*valor_app));
        v.push(i);
    }
    for t in &armazem.estado.travadas {
        let nome = match &t.alvo {
            Alvo::Global => "todos os jogos",
            Alvo::Jogo(id) => id.as_str(),
        };
        let ressalva = format!("{SEM_CONFERIR} ({motivo})");
        v.push(item_travado(t, nome, regras, &ressalva));
    }
    for r in &regras.regras {
        if !v.iter().any(|i| i.regra.as_deref() == Some(r.id.as_str())) {
            let alvo = match r.escopo {
                Escopo::Global => (PERFIL_GLOBAL, "todos os jogos"),
                Escopo::PorJogo => ("jogos", "jogos"),
            };
            v.push(item(
                CamadaMapa::Driver,
                Some(&r.id),
                alvo,
                EstadoMapa::NaoDisponivel,
                motivo.to_owned(),
            ));
        }
    }
    v
}

/// A camada do driver sem o driver: só o registro salvo em `dir`, aberto
/// somente leitura (nada é criado, renomeado nem gravado).
pub(crate) fn mapa_sem_driver(
    servico: &EstadoServico,
    dir: &Path,
    regras: &nvt_core::ConjuntoRegras,
    motivo: &str,
) -> ParteDriver {
    let mut estado = estado_ipc(&Preferences::default(), servico.ultima_aplicacao);
    estado.autonomia_pausada = servico.autonomia_pausada;
    estado.motivo_pausa = servico.motivo_da_pausa();
    estado.restauracao = servico.restauracao_ipc();
    estado.avisos = servico.aviso_perdido().into_iter().collect();
    let armazem = match Armazem::abrir_somente_leitura(dir) {
        Ok(a) => {
            estado.preferencias = prefs_ipc(&a.estado.preferencias);
            let quando = agora_unix();
            let avisos = avisos_do_armazem(a.avisos(), a.snapshot_indisponivel(), quando);
            estado.avisos.extend(avisos);
            nvt_ipc::ordenar_avisos(&mut estado.avisos);
            a
        }
        Err(e) => {
            warn!("mapa sem driver: o registro não pôde ser lido: {e}");
            Armazem::em_memoria()
        }
    };
    ParteDriver {
        estado,
        itens: itens_do_registro(&armazem, regras, motivo),
        indisponivel: Some(motivo.to_owned()),
        lido_unix: None,
        varredura_unix: None,
        somente_leitura: false,
    }
}
