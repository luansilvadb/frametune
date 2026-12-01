//! Restauração por geração (“Desfazer tudo”): a parte do Windows e a parte de
//! arquivo de jogo, cada uma relatada com a referência da sua tarefa.

use nvt_ipc::{DestinoJogoIpc, MotivoNaoAplicada, ResultadoJogo, TarefaJogo};

use super::*;

/// Espera entre tentativas sem mudança: 15 s, 30 s, 60 s e daí em diante 2 min.
const RECUO_INICIAL: Duration = Duration::from_secs(15);
const RECUO_DOBRAS: u32 = 3;

/// A revisão do serviço começa no relógio em nanossegundos e avança de um em
/// um: um salto maior que este só acontece quando o serviço reinicia.
const SALTO_DE_REINICIO: u64 = 1_000_000;

/// O que o portão vê: processos vigiados abertos e se a lista foi lida.
type SituacaoPortao = (BTreeSet<String>, bool);

/// Espera entre tentativas de uma geração pendente. Termina antes do prazo se
/// os fatos ou a situação do portão mudarem.
#[derive(Debug)]
pub(super) struct Recuo {
    tentativas: u32,
    vigiados: BTreeSet<String>,
    portao: SituacaoPortao,
}

/// Último resultado relatado de cada destino na geração pendente: o serviço já
/// o conhece, repeti-lo só regravaria `usuarios.json` e expulsaria histórico.
#[derive(Debug, Default)]
pub(super) struct Relatados {
    geracao: u64,
    windows: BTreeMap<SettingUsuario, (OperacaoUsuario, StatusMudanca, Option<String>)>,
    /// Sem hashes: o arquivo pode mudar sem que o adiamento mude.
    jogo: BTreeMap<DestinoJogoIpc, (OperacaoUsuario, StatusMudanca, Option<MotivoNaoAplicada>)>,
    /// Destinos de jogo que o serviço já sabe que não esperam a geração: uma
    /// nova restauração deles é pedido comum.
    liberados: BTreeSet<DestinoJogoIpc>,
}

impl Relatados {
    fn repete_windows(&self, operacao: OperacaoUsuario, rs: &[ResultadoUsuario]) -> bool {
        rs.iter().any(|r| !confirmado(r))
            && rs.iter().all(|r| {
                r.status != StatusMudanca::Aplicada
                    && self.windows.get(&r.destino)
                        == Some(&(operacao, r.status, r.detalhe.clone()))
            })
    }

    fn guardar_windows(&mut self, operacao: OperacaoUsuario, rs: Vec<ResultadoUsuario>) {
        for r in rs {
            self.windows
                .insert(r.destino, (operacao, r.status, r.detalhe));
        }
    }

    fn repete_jogo(&self, operacao: OperacaoUsuario, rs: &[ResultadoJogo]) -> bool {
        rs.iter().any(|r| !final_jogo(r))
            && rs.iter().all(|r| {
                r.status != StatusMudanca::Aplicada
                    && self.jogo.get(&r.destino) == Some(&(operacao, r.status, r.motivo.clone()))
            })
    }

    fn guardar_jogo(
        &mut self,
        operacao: OperacaoUsuario,
        rs: Vec<ResultadoJogo>,
        fora: Vec<DestinoJogoIpc>,
    ) {
        self.liberados.extend(fora);
        for r in rs {
            if final_jogo(&r) {
                self.liberados.insert(r.destino.clone());
            }
            self.jogo.insert(r.destino, (operacao, r.status, r.motivo));
        }
    }
}

impl<A: LeituraUsuario + EscritaUsuario, T: Transporte, P: Persistencia> Execucao<'_, A, T, P> {
    /// Uma passada da geração. Só a dá como concluída quando as duas partes
    /// existentes terminaram e o serviço confirmou o relato das que ofereceu.
    /// Só o destino pendente espera: o serviço volta a oferecer ajustes comuns
    /// do Windows e dos outros arquivos de jogo.
    pub(super) fn restaurar_geracao(
        &mut self,
        geracao: u64,
        windows: Option<TarefaUsuario>,
        jogo: Option<&TarefaJogo>,
        agora: Instant,
    ) -> io::Result<Controle> {
        // Antes de tentar: uma mudança durante a tentativa conta como nova.
        let portao = self.situacao_portao(&self.vigiados.clone().unwrap_or_default());
        if self.agente.relatados.geracao != geracao {
            self.agente.relatados = Relatados {
                geracao,
                ..Relatados::default()
            };
        }
        let (snapshot, comum) = match windows {
            Some(t) if t.acoes.contains(&AcaoUsuario::RestaurarSnapshot) => (Some(t.tarefa), None),
            outra => (None, outra),
        };

        // Windows: nunca espera a parte do jogo.
        if let Some(t) = &snapshot {
            self.iniciar(t)?;
        }
        let resultados = self.restaurar_snapshot(Some(geracao), snapshot.as_ref())?;
        let mut windows_ok = resultados.values().all(encerrado);
        let mut livre = true;
        if let Some(t) = &snapshot {
            windows_ok &= self.trabalho(t).resultados.iter().all(encerrado);
            // Com intenção aberta, a tarefa do Windows segue ocupando o trabalho.
            livre = !self.tem_intencao(t);
            let completa = windows_ok && jogo.is_none() && !self.geracao_jogo_pendente(geracao);
            if livre && self.relatar_windows(t, completa.then_some(geracao))? == Controle::Encerrar
            {
                return Ok(Controle::Encerrar);
            }
            windows_ok &= livre;
        }
        // Plano feito antes de uma restauração desta passada não vale depois dela.
        if let Some(t) = comum.filter(|_| resultados.is_empty()) {
            self.iniciar(&t.tarefa)?;
            if !self.trabalho(&t.tarefa).pronto {
                for acao in t.acoes {
                    self.executar(acao, &t.tarefa, geracao)?;
                }
            }
            livre = !self.tem_intencao(&t.tarefa);
            if livre && self.relatar_windows(&t.tarefa, None)? == Controle::Encerrar {
                return Ok(Controle::Encerrar);
            }
        }

        // Uma intenção aberta do Windows não segura o jogo: a tarefa dela retoma
        // o trabalho no fim, para receber o resultado recuperado.
        let aberto = match jogo {
            Some(_) if !livre => self.sessao_mut().trabalho.take(),
            _ => None,
        };
        if let Some(t) = jogo {
            self.iniciar(&t.tarefa)?;
            if !self.trabalho(&t.tarefa).pronto {
                for acao in &t.acoes {
                    // Sem pendência nesta sessão, o serviço já não oferece a
                    // restauração por geração.
                    let liberados = (self.sessao().geracao < geracao)
                        .then_some(&self.agente.relatados.liberados);
                    if acao_comum(acao, liberados) {
                        self.executar_jogo(acao, &t.tarefa, geracao)?;
                    }
                }
            }
        }
        let resultados = self.restaurar_jogo(Some(geracao), jogo)?;
        let mut jogo_ok = resultados.iter().all(final_jogo) && !self.geracao_jogo_pendente(geracao);
        let mut novidade = false;
        if let Some(t) = jogo
            && !self.trabalho(&t.tarefa).pronto
            && !self.tem_intencao_jogo(&t.tarefa)
        {
            let operacao = t.tarefa.operacao;
            let fora = self.completar_jogo(t, geracao);
            let relato = self.trabalho(&t.tarefa).resultados_jogo.clone();
            if fora.is_empty() && self.agente.relatados.repete_jogo(operacao, &relato) {
                self.descartar_repetido()?;
            } else {
                let concluida = (windows_ok && jogo_ok).then_some(geracao);
                if self.concluir_trabalho(&t.tarefa, concluida)? == Controle::Encerrar {
                    return Ok(Controle::Encerrar);
                }
                self.agente.relatados.guardar_jogo(operacao, relato, fora);
                novidade = true;
            }
        } else if let Some(t) = jogo {
            jogo_ok &= self.trabalho(&t.tarefa).confirmado;
        }
        if aberto.is_some() {
            self.sessao_mut().trabalho = aberto;
            self.salvar()?;
        }

        let completa = windows_ok && jogo_ok;
        if completa && self.sessao().geracao < geracao {
            self.sessao_mut().geracao = geracao;
            self.salvar()?;
        }
        if self.enviar_saude_avulsa()? == Controle::Encerrar {
            return Ok(Controle::Encerrar);
        }
        // A geração confirmada aparece na próxima consulta; a pendente recua.
        let espera = if completa {
            self.agente.recuo = None;
            Duration::from_secs(2)
        } else {
            let tentativas = self
                .agente
                .recuo
                .as_ref()
                .filter(|r| r.portao == portao)
                .map_or(0, |r| r.tentativas);
            self.agente.recuo = Some(Recuo {
                tentativas: (tentativas + 1).min(RECUO_DOBRAS),
                vigiados: self.vigiados.clone().unwrap_or_default(),
                portao,
            });
            if novidade {
                // O serviço pode ter os outros destinos a oferecer agora.
                Duration::from_secs(2)
            } else {
                RECUO_INICIAL * 2_u32.pow(tentativas)
            }
        };
        self.agente.proxima_consulta = agora + espera;
        Ok(Controle::Continuar)
    }

    /// Com uma geração pendente, a situação do portão mudou desde a tentativa.
    pub(super) fn portao_mudou(&self) -> bool {
        self.agente
            .recuo
            .as_ref()
            .is_some_and(|r| self.situacao_portao(&r.vigiados) != r.portao)
    }

    /// Fatos novos: a espera volta ao começo.
    pub(super) fn reiniciar_recuo(&mut self) {
        if let Some(r) = &mut self.agente.recuo {
            r.tentativas = 0;
        }
    }

    /// Um serviço reiniciado não conhece os adiamentos já relatados.
    pub(super) fn conferir_reinicio(&mut self, revisao: u64) {
        if revisao.saturating_sub(self.sessao().revisao) > SALTO_DE_REINICIO {
            self.agente.relatados = Relatados::default();
        }
    }

    fn situacao_portao(&self, vigiados: &BTreeSet<String>) -> SituacaoPortao {
        let jogo = self.processos_jogo();
        let extras: Vec<&str> = vigiados
            .iter()
            .map(String::as_str)
            .chain(jogo.iter().map(String::as_str))
            .collect();
        match self.agente.portao.verificar(&self.agente.base, &extras) {
            Ok(_) => (BTreeSet::new(), false),
            Err(a) => (a.processos.into_iter().collect(), a.lista_indisponivel),
        }
    }

    /// A contagem de gerações do serviço recomeçou (estado perdido): o que foi
    /// gravado em gerações que ele não conhece volta a contar como anterior à
    /// próxima, para um novo “Desfazer tudo” não o pular.
    pub(super) fn recomecar_geracoes(&mut self, geracao: u64) -> io::Result<()> {
        let e = &mut self.estado;
        e.geracao_vista = geracao;
        for s in e.sessoes.values_mut() {
            s.geracao = s.geracao.min(geracao);
            if let Some(t) = &mut s.trabalho {
                t.geracao_concluida = t.geracao_concluida.filter(|g| *g <= geracao);
            }
        }
        for d in &mut e.destinos {
            d.geracao_snapshot = d.geracao_snapshot.min(geracao);
            d.bloquear_snapshot_ate = d.bloquear_snapshot_ate.map(|g| g.min(geracao));
            if let Some(i) = &mut d.intencao {
                i.geracao = i.geracao.min(geracao);
            }
        }
        for a in &mut e.jogo.arquivos {
            a.geracao = a.geracao.min(geracao);
            if let Some(i) = &mut a.intencao {
                i.geracao = i.geracao.min(geracao);
            }
        }
        self.salvar()
    }

    fn trabalho(&self, tarefa: &ReferenciaTarefa) -> &Trabalho {
        self.sessao()
            .trabalho
            .as_ref()
            .filter(|t| t.tarefa == *tarefa)
            .expect("tarefa iniciada")
    }

    /// Relata a tarefa do Windows, salvo se só repetiria um adiamento.
    fn relatar_windows(
        &mut self,
        tarefa: &ReferenciaTarefa,
        concluida: Option<u64>,
    ) -> io::Result<Controle> {
        let trabalho = self.trabalho(tarefa);
        if trabalho.pronto {
            return Ok(Controle::Continuar);
        }
        let relato = trabalho.resultados.clone();
        if self
            .agente
            .relatados
            .repete_windows(tarefa.operacao, &relato)
        {
            self.descartar_repetido()?;
            return Ok(Controle::Continuar);
        }
        let r = self.concluir_trabalho(tarefa, concluida)?;
        if r != Controle::Encerrar {
            self.agente
                .relatados
                .guardar_windows(tarefa.operacao, relato);
        }
        Ok(r)
    }

    /// O serviço já conhece este adiamento: tentar de novo em silêncio. A tarefa
    /// continua aberta lá e é retomada na próxima tentativa.
    fn descartar_repetido(&mut self) -> io::Result<()> {
        self.sessao_mut().trabalho = None;
        self.salvar()
    }

    /// Persiste o trabalho pronto e o relata. `concluida` é a geração que a
    /// confirmação deste relato encerra.
    pub(super) fn concluir_trabalho(
        &mut self,
        tarefa: &ReferenciaTarefa,
        concluida: Option<u64>,
    ) -> io::Result<Controle> {
        let trabalho = self
            .sessao_mut()
            .trabalho
            .as_mut()
            .filter(|t| t.tarefa == *tarefa)
            .expect("tarefa iniciada");
        trabalho.geracao_concluida = concluida;
        trabalho.pronto = true;
        self.salvar()?;
        self.enviar_pendente(None)
    }
}
