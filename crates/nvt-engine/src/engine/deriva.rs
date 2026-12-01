//! Verificação e tratamento de deriva entre o estado esperado e o DRS.

use super::*;

impl<S: DriverStore> Engine<S> {
    // ── Deriva ─────────────────────────────────────────────────────────────

    /// Compara o estado esperado com o DRS atual e classifica. Somente leitura.
    pub fn verificar_deriva(&self) -> Resultado<Deriva> {
        let versao = self.store.versao_driver()?.raw;
        let mut divergencias = Vec::new();
        for e in &self.armazem.estado.esperado {
            let lido: Option<Setting> = match self.store.ler_setting(&e.perfil, e.id) {
                Ok(s) => s,
                // Perfil sumiu: tudo dele voltou ao padrão.
                Err(err) if perfil_ausente(&err) => None,
                // Erro de um perfil de jogo: isolado (fica para o próximo ciclo).
                Err(_) if matches!(e.perfil, ProfileRef::Named(_)) => continue,
                Err(err) => return Err(err.into()),
            };
            let atual = lido.as_ref().and_then(|s| s.value.as_u32());
            if atual == Some(e.valor) {
                continue;
            }
            // O que está no driver é do próprio app, ou falta conciliar o que
            // foi pedido a ele ([`Engine::conciliar`] não conseguiu ler).
            if let Some(p) = self.armazem.proveniencia.entrada(&e.perfil, e.id)
                && (p.a_conciliar() || p.valor_do_app(lido.as_ref()))
            {
                continue;
            }
            let voltou_ao_padrao = lido.as_ref().is_none_or(|s| !s.is_user_specified());
            divergencias.push(Divergencia {
                esperado: e.clone(),
                atual,
                voltou_ao_padrao,
            });
        }
        let classe = classificar_deriva(
            self.armazem.estado.esperado.len(),
            &divergencias,
            self.armazem.estado.driver_visto,
            versao,
        );
        Ok(Deriva {
            classe,
            divergencias,
            versao_driver: versao,
        })
    }

    /// Tudo o que é vigiado (algo é) foi lido e está no valor esperado?
    /// Somente leitura.
    pub fn tudo_como_esperado(&self) -> Resultado<bool> {
        let estado = &self.armazem.estado;
        for e in &estado.esperado {
            let lido = match self.store.ler_setting(&e.perfil, e.id) {
                Ok(s) => s,
                Err(err) if perfil_ausente(&err) => return Ok(false),
                Err(err) => return Err(err.into()),
            };
            let prov = self.armazem.proveniencia.entrada(&e.perfil, e.id);
            if lido.as_ref().and_then(|s| s.value.as_u32()) != Some(e.valor)
                && !prov.is_some_and(|p| p.valor_do_app(lido.as_ref()))
            {
                return Ok(false);
            }
        }
        Ok(!estado.esperado.is_empty())
    }

    /// Sem tratar a deriva (pausado), guarda o valor que outra pessoa pôs num
    /// ajuste vigiado: é dele que o Desfazer parte se um reset o apagar antes
    /// de ser tratado. Só mexe no estado do app.
    pub fn observar_deriva(&mut self, deriva: &Deriva) -> Resultado<()> {
        self.exigir_gravacao()?;
        let mut mudou = false;
        for d in deriva.divergencias.iter().filter(|d| !d.voltou_ao_padrao) {
            let e = &d.esperado;
            let Ok(Some(lido)) = self.store.ler_setting(&e.perfil, e.id) else {
                continue;
            };
            if !lido.is_user_specified() {
                continue;
            }
            let prov = &mut self.armazem.proveniencia;
            if prov.entrada(&e.perfil, e.id).is_some() {
                mudou |= prov.observada(&e.perfil, e.id, &lido);
            } else if let Some(v) = lido.value.as_u32()
                && let Some(x) = self
                    .armazem
                    .estado
                    .esperado
                    .iter_mut()
                    .find(|x| x.perfil == e.perfil && x.id == e.id)
            {
                // Só adotado: o de agora, e não o de quando foi adotado.
                mudou |=
                    x.antes_da_gestao.replace(ValorAntes::Valor(v)) != Some(ValorAntes::Valor(v));
            }
        }
        if mudou {
            // A proveniência primeiro: se `estado.json` não puder ser gravado,
            // o original visto não se perde.
            self.armazem.salvar_proveniencia()?;
            self.armazem.salvar()?;
        }
        Ok(())
    }

    /// Trata a deriva. **Só age com `confirmar = true`.**
    ///
    /// - Reset em massa: regrava as settings que voltaram ao padrão; as que mudaram para
    ///   outro valor gravado são tratadas como pontuais.
    /// - Pontual: cada divergência vira escolha travada (o avaliador deixa de tocá-la) e
    ///   sai do estado esperado.
    ///
    /// Perfil de jogo que sumiu do driver (instalação limpa, apagado no NPI) não
    /// derruba o tratamento: suas settings saem do estado esperado
    /// ([`TratamentoDeriva::removidas`]) e o próximo plano recria o perfil se alguma
    /// regra ainda o exigir. Outros erros de um perfil de jogo ficam em
    /// [`TratamentoDeriva::erros`]; o perfil global sempre segue.
    pub fn tratar_deriva(
        &mut self,
        deriva: &Deriva,
        confirmar: bool,
    ) -> Resultado<TratamentoDeriva> {
        let mut t = TratamentoDeriva::default();
        if !confirmar {
            return Ok(t);
        }
        self.exigir_gravacao()?;
        let agora = agora_iso();
        let massa = matches!(deriva.classe, ClasseDeriva::ResetEmMassa(_));
        let (reaplicar, travar): (Vec<&Divergencia>, Vec<&Divergencia>) = deriva
            .divergencias
            .iter()
            .partition(|d| massa && d.voltou_ao_padrao);

        // Portão (T-02) só se houver o que regravar: travar uma mudança
        // manual mexe apenas no estado do app, não no driver.
        let licenca = if reaplicar.is_empty() {
            None
        } else {
            Some(self.licenca(&[])?)
        };
        // Write-ahead: originais e intenções no disco antes de o driver salvar.
        let mut previstas: Vec<(&Divergencia, Option<EntradaProveniencia>)> = Vec::new();
        for d in reaplicar {
            let e = &d.esperado;
            match self.vai_gravar(e) {
                Ok(antes) => previstas.push((d, antes)),
                Err(err) => self.falha_ao_reaplicar(e, err, &mut t)?,
            }
        }
        if !previstas.is_empty() {
            self.armazem.salvar_proveniencia()?;
        }
        let intencoes = self.armazem.proveniencia.clone();
        let mut gravadas: Vec<&Divergencia> = Vec::new();
        for (d, antes) in previstas {
            let Some(licenca) = &licenca else { break };
            let e = &d.esperado;
            match self.gravar_com(licenca, &e.perfil, e.id, e.valor) {
                Ok(()) => gravadas.push(d),
                Err(err) => {
                    self.armazem.proveniencia.repor(&e.perfil, e.id, antes);
                    if let Err(err) = self.falha_ao_reaplicar(e, err, &mut t) {
                        // Nada foi salvo: as outras intenções também não valem.
                        self.armazem.proveniencia = intencoes;
                        self.conciliar_apos_falha(licenca);
                        return Err(err);
                    }
                }
            }
        }
        let reaplicar = gravadas;
        if let Some(licenca) = &licenca
            && !reaplicar.is_empty()
        {
            self.salvar_driver(licenca)?;
        }
        let motivo_massa = match &deriva.classe {
            ClasseDeriva::ResetEmMassa(MotivoReset::VersaoDriver { antes, agora }) => {
                format!("driver mudou de {antes} para {agora}: settings voltaram ao padrão")
            }
            ClasseDeriva::ResetEmMassa(MotivoReset::MuitasSettings { revertidas, total }) => {
                format!("{revertidas} de {total} settings geridas voltaram ao padrão juntas")
            }
            _ => String::new(),
        };
        for d in reaplicar {
            let msg = |err: &ErroEngine| {
                format!(
                    "releitura de {} em “{}” falhou: {err}",
                    d.esperado.setting,
                    nome_perfil(&d.esperado.perfil)
                )
            };
            let lido = self.ler_u32(&d.esperado.perfil, d.esperado.id);
            let Some(lido) = isolar(&d.esperado.perfil, lido, &mut t.erros, msg)? else {
                continue;
            };
            if lido == Some(d.esperado.valor) {
                let e = &d.esperado;
                self.armazem
                    .proveniencia
                    .confirmar(&e.perfil, e.id, e.valor);
                self.registrar(RegistroHistorico {
                    data: agora.clone(),
                    perfil: nome_perfil(&d.esperado.perfil),
                    setting: d.esperado.setting.clone(),
                    id: d.esperado.id,
                    antes: d.atual,
                    depois: Some(d.esperado.valor),
                    origem: OrigemRegistro::Reaplicacao {
                        origem: d.esperado.origem.clone(),
                    },
                    motivo: format!("reaplicada: {motivo_massa}"),
                });
                t.reaplicadas.push(d.esperado.clone());
            } else {
                self.gravacao_divergente(&d.esperado.perfil, d.esperado.id);
                t.falhas.push((d.esperado.clone(), lido));
            }
        }
        for d in travar {
            let e = &d.esperado;
            t.travadas.push(self.travar_escolha(e, d.atual, &agora));
        }
        self.armazem.estado.driver_visto = Some(deriva.versao_driver);
        self.armazem.salvar()?;
        t.aplicado = true;
        Ok(t)
    }

    /// Erro ao reaplicar `e`: isolado num perfil de jogo; perfil que sumiu
    /// deixa de ser vigiado (e nada do app vive mais ali).
    fn falha_ao_reaplicar(
        &mut self,
        e: &Esperado,
        err: ErroEngine,
        t: &mut TratamentoDeriva,
    ) -> Resultado<()> {
        if !matches!(e.perfil, ProfileRef::Named(_)) {
            return Err(err);
        }
        if matches!(&err, ErroEngine::Drs(x) if perfil_ausente(x)) {
            self.armazem.estado.remover_esperado(&e.perfil, e.id);
            self.armazem.proveniencia.remover(&e.perfil, e.id);
            t.removidas.push(e.clone());
        } else {
            t.erros.push(format!(
                "reaplicação de {} em “{}” falhou: {err}",
                e.setting,
                nome_perfil(&e.perfil)
            ));
        }
        Ok(())
    }

    /// Trava (alvo, setting) como escolha do usuário, com o valor `atual`, e
    /// deixa de vigiar. Só mexe no estado do app.
    pub(super) fn travar_escolha(
        &mut self,
        e: &Esperado,
        atual: Option<u32>,
        agora: &str,
    ) -> Travada {
        let trava = Travada {
            alvo: e.alvo.clone(),
            setting: e.setting.clone(),
            valor_usuario: atual,
            data: agora.to_owned(),
            motivo: "mudança manual detectada numa setting gerida pelo app".into(),
        };
        self.armazem.estado.remover_esperado(&e.perfil, e.id);
        // Travada com o próprio valor do app (pela interface): continua dele.
        let do_app = self
            .armazem
            .proveniencia
            .entrada(&e.perfil, e.id)
            .is_some_and(|p| atual.is_some_and(|v| p.gravados.contains(&v)));
        if !do_app {
            self.armazem.proveniencia.assumida(&e.perfil, e.id);
        }
        if !self
            .armazem
            .estado
            .travadas
            .iter()
            .any(|x| mesmo_alvo(&x.alvo, &trava.alvo) && x.setting == trava.setting)
        {
            self.armazem.estado.travadas.push(trava.clone());
        }
        self.registrar(RegistroHistorico {
            data: agora.to_owned(),
            perfil: nome_perfil(&e.perfil),
            setting: e.setting.clone(),
            id: e.id,
            antes: Some(e.valor),
            depois: atual,
            origem: OrigemRegistro::Usuario,
            motivo: "mudança manual: travada como escolha do usuário".into(),
        });
        trava
    }

    /// Lê o ajuste e registra na proveniência a intenção de gravar `esperado`.
    /// Devolve a entrada como era, para repor se a gravação falhar. Quem chama
    /// persiste antes de o driver salvar.
    pub(super) fn vai_gravar(
        &mut self,
        esperado: &Esperado,
    ) -> Resultado<Option<EntradaProveniencia>> {
        let (perfil, id) = (&esperado.perfil, esperado.id);
        let lido = self.store.ler_setting(perfil, id)?;
        let prov = &mut self.armazem.proveniencia;
        if prov.entrada(perfil, id).is_some_and(|e| e.a_conciliar()) {
            self.conciliar_lido(perfil, id, lido.as_ref());
        }
        let antes = self.armazem.proveniencia.entrada(perfil, id).cloned();
        let original = self.original_da_primeira_gravacao(perfil, id, lido.as_ref());
        self.armazem
            .proveniencia
            .vai_gravar(esperado, lido.as_ref(), original);
        Ok(antes)
    }

    /// Salvo, mas o driver ficou com outro valor: o que está lá veio do app.
    pub(super) fn gravacao_divergente(&mut self, perfil: &ProfileRef, id: u32) {
        let Ok(lido) = self.store.ler_setting(perfil, id) else {
            return;
        };
        let prov = &mut self.armazem.proveniencia;
        match proprio(lido.as_ref()).and_then(|s| s.value.as_u32()) {
            Some(v) => prov.confirmar(perfil, id, v),
            None => {
                if let Some(c) = prov.encerrar_em_curso(perfil, id) {
                    prov.repor(perfil, id, c.anterior.map(|a| *a));
                }
            }
        }
    }

    /// Original de um ajuste que o app vai gravar pela primeira vez, ou de novo
    /// depois de outra pessoa o ter assumido.
    fn original_da_primeira_gravacao(
        &self,
        perfil: &ProfileRef,
        id: u32,
        lido: Option<&Setting>,
    ) -> ValorOriginal {
        // O que está no driver pode ser um valor do app já esquecido.
        if self.armazem.proveniencia.desconhecida
            && self.armazem.proveniencia.entrada(perfil, id).is_none()
        {
            match self.original_de(perfil, id, &mut None) {
                Original::Valor(v) => return ValorOriginal::Valor(v),
                Original::Ausente => return ValorOriginal::Inexistente,
                Original::Desconhecido => {}
            }
        }
        let adotado = self
            .armazem
            .estado
            .esperado
            .iter()
            .find(|e| mesmo_perfil(&e.perfil, perfil) && e.id == id);
        match (adotado, proprio(lido)) {
            // Adotado e depois mudado por alguém: vale o valor de agora.
            (Some(e), Some(s)) if s.value.as_u32() != Some(e.valor) => {
                ValorOriginal::Valor(s.value.clone())
            }
            // Adotado e apagado por um reset: vale o de quando foi adotado.
            (Some(e), _) => e
                .antes_da_gestao
                .map_or_else(|| ValorOriginal::lido(lido), ValorOriginal::from),
            (None, _) => ValorOriginal::lido(lido),
        }
    }
}
