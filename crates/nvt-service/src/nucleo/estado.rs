//! Construção do Nucleo, abertura do armazém e acessores de estado.

use super::*;

impl<'a, S: DriverStore> Nucleo<'a, S> {
    /// Abre o estado de `dir` (`None` = só em memória) e a primeira sessão do
    /// DRS, com o portão e a detecção da máquina. Para os comandos de console,
    /// que varrem uma vez só: sem varredura de confirmação a esperar, a pasta não
    /// listada não retém o portão.
    pub fn novo(
        fabrica: Fabrica<'a, S>,
        varredor: Varredor<'a>,
        assinador: Assinador<'a>,
        dir: Option<PathBuf>,
        cfg: Config,
        agora: Instant,
    ) -> Resultado<Self> {
        let n = Self::novo_com_portao(
            fabrica,
            varredor,
            assinador,
            dir,
            cfg,
            agora,
            Portao::do_sistema(),
        )?;
        let mut n = n.com_vigilancia(Box::new(nvt_engine::vigilancia_da_maquina));
        n.uma_varredura = true;
        Ok(n)
    }

    /// De onde vem o que vigiar além dos jogos (padrão: nada).
    pub fn com_vigilancia(mut self, leitor: LeitorVigilancia<'a>) -> Self {
        self.leitor_vigilancia = leitor;
        self
    }

    /// Como [`Nucleo::novo`], com o portão dado (fonte de processos injetável).
    pub fn novo_com_portao(
        mut fabrica: Fabrica<'a, S>,
        varredor: Varredor<'a>,
        assinador: Assinador<'a>,
        dir: Option<PathBuf>,
        cfg: Config,
        agora: Instant,
        portao: Portao,
    ) -> Resultado<Self> {
        let mut avisos_estado = Vec::new();
        // Antes do estado do motor: a marca do formato novo nunca fica sem ele.
        let servico = match &dir {
            Some(d) => abrir_servico(d, &cfg, None, &mut avisos_estado),
            None => EstadoServico::default(),
        };
        let mut armazem = match &dir {
            Some(d) => abrir_armazem(d, &cfg, &mut avisos_estado)?,
            None => Armazem::em_memoria(),
        };
        let da_v050 = dir.as_deref().filter(|d| servico_da_v050(d));
        if da_v050.is_some() {
            armazem.marcar_legado();
        }
        let engine = Engine::new(fabrica()?, armazem)?.com_portao(portao.clone());
        if let Some(d) = da_v050
            && !cfg.somente_leitura
        {
            // O sinal só sai depois de a conferência estar garantida em disco.
            let feito = engine.armazem().salvar();
            if let Err(e) = feito.and_then(|()| servico.salvar(d).map_err(erro_io)) {
                warn!("migração da v0.5.0 ainda não gravada: {e}");
            }
        }
        // Restauração adiada antes de o serviço parar: volta a ser a ação
        // pendente, reavaliada já (nunca em somente leitura).
        let pendente = servico
            .restauracao_pendente_desde_unix
            .filter(|_| !cfg.somente_leitura)
            .map(|desde_unix| {
                let falha = servico.restauracao_falha.as_ref();
                Pendente {
                    acao: AcaoPendente::RestaurarOriginal,
                    adiamento: Adiamento {
                        processos: Vec::new(),
                        desde_unix,
                        lista_indisponivel: false,
                    },
                    tentativas: falha.map_or(0, |f| f.tentativas),
                    ultimo_erro: falha.map(|f| f.motivo.clone()),
                }
            });
        let proxima_reavaliacao = pendente.as_ref().map(|_| agora);
        Ok(Self {
            regras_drs: engine.regras().clone(),
            aceites_drs: BTreeSet::new(),
            limites_jogo: BTreeMap::new(),
            engine,
            fabrica,
            varredor,
            leitor_vigilancia: Box::new(Vigilancia::default),
            assinador,
            cfg,
            servico,
            dir,
            jogos: Vec::new(),
            varrido_unix: None,
            vigilancia: Vigilancia::default(),
            uma_varredura: false,
            confirmacoes: 0,
            proxima_confirmacao: None,
            lido_unix: agora_unix(),
            falhas: BTreeMap::new(),
            alertas: Vec::new(),
            avisos_estado,
            erros_aplicacao: Vec::new(),
            erros_deriva: Vec::new(),
            erros_pendente: Vec::new(),
            ignorados: Vec::new(),
            ignorados_unix: 0,
            avisos_plano: Vec::new(),
            avisos_plano_unix: 0,
            ultima_gravacao: None,
            assinatura_propria: None,
            mudanca_pendente: None,
            proxima_verificacao: agora + cfg.intervalo_verificacao,
            proxima_varredura: agora + cfg.intervalo_varredura,
            portao,
            pendente,
            proxima_reavaliacao,
        })
    }

    pub fn engine(&self) -> &Engine<S> {
        &self.engine
    }

    pub fn servico(&self) -> &EstadoServico {
        &self.servico
    }

    pub fn jogos(&self) -> &[JogoEntrada] {
        &self.jogos
    }

    #[cfg(test)]
    pub fn alertas(&self) -> &[nvt_ipc::AlertaDeriva] {
        &self.alertas
    }

    /// Tudo o que está marcado para depois.
    #[cfg(test)]
    pub(crate) fn agendamentos(&self) -> impl PartialEq + use<'a, S> {
        (
            self.proxima_verificacao,
            self.proxima_varredura,
            self.proxima_reavaliacao,
            self.mudanca_pendente,
            self.pendente.clone(),
        )
    }

    /// O serviço pode gravar (não está em modo somente leitura)?
    pub fn pode_gravar(&self) -> bool {
        !self.cfg.somente_leitura
    }

    /// Aplicação automática ativa?
    pub fn autonomia_ativa(&self) -> bool {
        self.pode_gravar() && !self.servico.autonomia_pausada
    }

    /// Regras experimentais do driver aceitas pela sessão de console.
    pub(crate) fn definir_aceites_drs(&mut self, aceites: BTreeSet<String>) {
        self.aceites_drs = aceites;
    }

    /// F3-13: limites no jogo efetivos (de [`crate::usuario::Coordenador::limites_no_jogo_efetivos`]).
    pub(crate) fn definir_limites_jogo(&mut self, limites: BTreeMap<nvt_core::IdJogo, String>) {
        self.limites_jogo = limites;
    }

    /// Preferências persistidas no estado do motor (repassadas ao coordenador).
    pub(crate) fn preferencias(&self) -> Preferences {
        self.engine.estado().preferencias.clone()
    }
}

/// Abre o estado do serviço. Sem registro ainda, recuperado da cópia ou
/// perdido: já sai gravado (nunca em somente leitura), para a próxima abertura
/// não depender do que faltou. Ao iniciar (sem `memoria`), a cópia que outra
/// versão deixou para trás é refeita. `memoria` = o que este processo já sabia:
/// vale mais que o padrão ou o "perdido".
pub(super) fn abrir_servico(
    dir: &Path,
    cfg: &Config,
    memoria: Option<&EstadoServico>,
    avisos: &mut Vec<Aviso>,
) -> EstadoServico {
    let (lido, leitura) = EstadoServico::ler(dir);
    let servico = match (&leitura, memoria) {
        (LeituraServico::EmDia, _) => {
            if !cfg.somente_leitura && memoria.is_none() {
                lido.sincronizar_copia(dir);
            }
            return lido;
        }
        (LeituraServico::Nova | LeituraServico::Perdido(_), Some(m)) => m.clone(),
        _ => lido,
    };
    match &leitura {
        LeituraServico::Perdido(motivo) if memoria.is_none() => {
            error!("servico.json {motivo} e sem cópia: ajustes automáticos pausados");
        }
        LeituraServico::Copia(motivo) | LeituraServico::Perdido(motivo) => {
            warn!("servico.json {motivo}: recuperado");
            let a = Aviso::estado_servico_recuperado(motivo, agora_unix());
            if !avisos.iter().any(|x| x.codigo == a.codigo) {
                avisos.push(a);
            }
        }
        LeituraServico::EmDia | LeituraServico::Nova => {}
    }
    if !cfg.somente_leitura
        && let Err(e) = servico.salvar(dir)
    {
        error!("falha ao gravar servico.json: {e}");
    }
    servico
}

/// Abre o armazém e acumula os avisos novos em `acumulados` (registrando no
/// log). O estado recuperado ou reiniciado já sai gravado de
/// [`Armazem::abrir`] (que falha se não conseguir gravá-lo); e, se uma
/// gravação se perder, a abertura seguinte recupera de novo de
/// `estado.anterior.json` em vez de começar vazia.
///
/// Em modo somente leitura usa [`Armazem::abrir_somente_leitura`]: nada é
/// renomeado, criado nem gravado no diretório de estado.
pub(super) fn abrir_armazem(
    dir: &Path,
    cfg: &Config,
    acumulados: &mut Vec<Aviso>,
) -> Resultado<Armazem> {
    let armazem = if cfg.somente_leitura {
        Armazem::abrir_somente_leitura(dir)?
    } else {
        Armazem::abrir(dir)?
    };
    acumular_avisos(&armazem, acumulados);
    Ok(armazem)
}

/// Junta os avisos novos do armazém, registrando-os no log.
pub(super) fn acumular_avisos(armazem: &Armazem, acumulados: &mut Vec<Aviso>) {
    let novos = avisos_do_armazem(
        armazem.avisos(),
        armazem.snapshot_indisponivel(),
        agora_unix(),
    );
    let estado_recuperado = novos.iter().any(|a| {
        a.codigo == nvt_ipc::codigo_aviso::ESTADO_RECUPERADO
            || a.codigo == nvt_ipc::codigo_aviso::ESTADO_REINICIADO
    });
    for a in novos {
        let repetido = acumulados
            .iter()
            .any(|x| x.codigo == a.codigo && x.detalhe == a.detalhe);
        if repetido {
            continue;
        }
        let detalhe = a.detalhe.as_deref().unwrap_or("");
        match a.nivel {
            NivelAviso::Erro => error!("estado: {} {detalhe}", a.mensagem),
            NivelAviso::Atencao => warn!("estado: {} {detalhe}", a.mensagem),
            NivelAviso::Info => info!("estado: {} {detalhe}", a.mensagem),
        }
        acumulados.push(a);
    }
    if estado_recuperado && !armazem.somente_leitura() {
        info!("estado recuperado gravado em estado.json");
    }
}

/// `servico.json` foi gravado pela v0.5.0, que não tinha a causa da pausa?
fn servico_da_v050(dir: &Path) -> bool {
    let arq = crate::diretorio::abrir_sem_reparse(
        &dir.join(ARQ_SERVICO),
        fs::OpenOptions::new().read(true),
    );
    arq.ok()
        .and_then(|f| serde_json::from_reader::<_, serde_json::Value>(f).ok())
        .is_some_and(|v| v.is_object() && v.get("motivo_pausa").is_none())
}

fn erro_io(e: std::io::Error) -> ErroEngine {
    ErroEngine::Io(e.to_string())
}
