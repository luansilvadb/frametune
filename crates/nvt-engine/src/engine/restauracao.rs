//! "Desfazer tudo": volta ao valor de antes do app o que ele gravou e ainda
//! está com valor dele (ver [`crate::Proveniencia`]).

use std::collections::HashSet;

use nvt_drs::{ProfileSnapshot, SNAPSHOT_FORMAT, SettingSnapshot, Snapshot};

use super::*;

/// Operação da restauração, com o original que a releitura precisa confirmar.
struct Passo {
    op: RestoreOp,
    perfil: ProfileRef,
    id: u32,
    original: ValorOriginal,
}

/// O que a restauração encontrou no driver.
#[derive(Default)]
struct Levantamento {
    passos: Vec<Passo>,
    ignoradas: Vec<RestoreOp>,
    falhas: Vec<FalhaRestauracao>,
    /// Já estão no original, ou o perfil não existe mais: saem do registro.
    resolvidas: Vec<(ProfileRef, u32)>,
    /// Das resolvidas, as que o app levou ao original.
    desfeitas: Vec<(ProfileRef, u32)>,
    /// Gravadas pelo app e mudadas depois por outra pessoa: ficam.
    mantidas: Vec<(ProfileRef, u32)>,
}

impl Levantamento {
    fn falha(&mut self, perfil: &ProfileRef, id: Option<u32>, motivo: impl ToString) {
        self.falhas.push(FalhaRestauracao {
            perfil: perfil.clone(),
            id,
            motivo: motivo.to_string(),
        });
    }
}

impl<S: DriverStore> Engine<S> {
    // ── Restauração ────────────────────────────────────────────────────────

    /// O que "Desfazer tudo" faria (`None` se o app nunca gravou nada).
    /// Somente leitura.
    ///
    /// Só volta o que o app gravou e ainda está com valor dele: o que ele nunca
    /// gravou, só adotou, ou que outra pessoa mudou depois fica intacto,
    /// inclusive nos perfis criados pelo app. Perfil que não existe mais não é
    /// recriado, e o executável ter mudado de perfil não importa. Um erro de
    /// leitura vira [`Restauracao::falhas`] e não impede o resto.
    ///
    /// Com a proveniência desconhecida, o que não tem registro volta ao
    /// snapshot original (nos perfis criados pelo app, sai tudo o que é do
    /// catálogo). Nesse caso, snapshot ilegível
    /// ([`Armazem::snapshot_indisponivel`]) é erro.
    pub fn plano_restauracao(&self) -> Resultado<Option<Restauracao>> {
        Ok(self
            .levantar_restauracao()?
            .map(|l| self.restauracao_de(&l)))
    }

    fn restauracao_de(&self, l: &Levantamento) -> Restauracao {
        Restauracao {
            ops: l.passos.iter().map(|p| p.op.clone()).collect(),
            ignoradas: l.ignoradas.clone(),
            mantidas: l.mantidas.len(),
            por_snapshot: self.armazem.proveniencia.desconhecida,
            falhas: l.falhas.clone(),
            ..Restauracao::default()
        }
    }

    fn levantar_restauracao(&self) -> Resultado<Option<Levantamento>> {
        let prov = &self.armazem.proveniencia;
        if prov.desconhecida
            && let Some(motivo) = self.armazem.snapshot_indisponivel()
        {
            return Err(ErroEngine::Io(format!("restauração recusada: {motivo}")));
        }
        if prov.entradas.is_empty() && self.armazem.snapshot_original().is_none() {
            return Ok(None);
        }
        let mut l = Levantamento::default();
        for e in &prov.entradas {
            self.levantar_entrada(e, &mut l);
        }
        if prov.desconhecida {
            self.levantar_pelo_snapshot(&mut l);
        }
        Ok(Some(l))
    }

    fn levantar_entrada(&self, e: &EntradaProveniencia, l: &mut Levantamento) {
        let chave = || (e.perfil.clone(), e.id);
        let lido = match self.store.ler_setting(&e.perfil, e.id) {
            Ok(s) => s,
            Err(err) if perfil_ausente(&err) => return l.resolvidas.push(chave()),
            Err(err) => return l.falha(&e.perfil, Some(e.id), err),
        };
        if e.original.confere(lido.as_ref()) {
            if e.revertendo {
                l.desfeitas.push(chave());
            }
            return l.resolvidas.push(chave());
        }
        if !e.valor_do_app(lido.as_ref()) {
            return l.mantidas.push(chave());
        }
        if let Err(err) = self.validar(e.id, None) {
            return l.falha(&e.perfil, Some(e.id), err);
        }
        let op = match &e.original {
            ValorOriginal::Valor(v) => RestoreOp::Set {
                profile: e.perfil.clone(),
                id: e.id,
                value: v.clone(),
            },
            ValorOriginal::Inexistente => RestoreOp::Reset {
                profile: e.perfil.clone(),
                id: e.id,
                predefined_valid: lido.is_some_and(|s| s.predefined.is_some()),
            },
        };
        l.passos.push(Passo {
            op,
            perfil: e.perfil.clone(),
            id: e.id,
            original: e.original.clone(),
        });
    }

    /// O que não tem registro, pelo snapshot original e pelos perfis adicionais
    /// (proveniência desconhecida). Escolha travada com o valor de agora é da
    /// pessoa e fica.
    fn levantar_pelo_snapshot(&self, l: &mut Levantamento) {
        let Some(original) = self.armazem.snapshot_original() else {
            return;
        };
        let estado = &self.armazem.estado;
        let mut alvos: Vec<ProfileSnapshot> = original.profiles.clone();
        for p in &estado.perfis_adicionais {
            if !alvos.iter().any(|x| mesmo_perfil(&x.profile, &p.profile)) {
                alvos.push(p.clone());
            }
        }
        // Perfil criado pelo app não tinha nada: sai tudo o que é do catálogo.
        for c in &estado.perfis_criados {
            let profile = ProfileRef::Named(c.nome.clone());
            alvos.retain(|x| !mesmo_perfil(&x.profile, &profile));
            alvos.push(ProfileSnapshot {
                profile,
                name: c.nome.clone(),
                is_predefined: false,
                applications: Vec::new(),
                settings: Vec::new(),
            });
        }
        let foto = |p: ProfileSnapshot| Snapshot {
            format: SNAPSHOT_FORMAT,
            driver_version: 0,
            driver_branch: String::new(),
            captured_at: String::new(),
            captured_at_unix: 0,
            profiles: vec![p],
            missing_applications: Vec::new(),
        };
        for alvo in alvos {
            let settings = match self.store.settings_do_perfil(&alvo.profile) {
                Ok(s) => s,
                Err(e) if perfil_ausente(&e) => continue,
                Err(e) => {
                    l.falha(&alvo.profile, None, e);
                    continue;
                }
            };
            let atual = ProfileSnapshot {
                settings: settings
                    .into_iter()
                    .filter(Setting::is_user_specified)
                    .map(|s| SettingSnapshot {
                        id: s.id,
                        name: s.name,
                        predefined_valid: s.predefined.is_some(),
                        value: s.value,
                    })
                    .collect(),
                // Executáveis não são restaurados.
                ..alvo.clone()
            };
            for op in nvt_drs::restore_plan(&foto(alvo), &foto(atual)).ops {
                let (perfil, id, original) = match &op {
                    RestoreOp::Set { profile, id, value } => {
                        (profile.clone(), *id, ValorOriginal::Valor(value.clone()))
                    }
                    RestoreOp::Reset { profile, id, .. } => {
                        (profile.clone(), *id, ValorOriginal::Inexistente)
                    }
                    RestoreOp::CreateProfile { .. } | RestoreOp::CreateApplication { .. } => {
                        continue;
                    }
                };
                if self.armazem.proveniencia.entrada(&perfil, id).is_some() {
                    continue;
                }
                if self.validar(id, None).is_err() {
                    l.ignoradas.push(op);
                } else if self.travada_com(&perfil, id, self.ler_u32(&perfil, id).unwrap_or(None)) {
                    l.mantidas.push((perfil, id));
                } else {
                    l.passos.push(Passo {
                        op,
                        perfil,
                        id,
                        original,
                    });
                }
            }
        }
    }

    /// "Desfazer tudo" (ver [`Engine::plano_restauracao`]). **Só age com
    /// `confirmar = true`.**
    ///
    /// Cada ajuste é isolado: o que falha fica em [`Restauracao::falhas`], com
    /// o original guardado, e o resto é salvo. Nada conta como desfeito antes
    /// de o driver salvar e uma releitura em sessão nova confirmar o valor. O
    /// que não falhou deixa de ser vigiado; a mudança de outra pessoa ainda não
    /// tratada vira escolha travada (religar não a sobrescreve).
    pub fn restaurar(&mut self, confirmar: bool) -> Resultado<Option<Restauracao>> {
        let nao_lidos = if confirmar {
            self.conferir_cobertos()
        } else {
            Vec::new()
        };
        let Some(mut l) = self.levantar_restauracao()? else {
            return Ok(None);
        };
        for (perfil, motivo) in nao_lidos {
            // Pode haver ali um ajuste da v0.5.0 sem registro.
            if !l.falhas.iter().any(|f| mesmo_perfil(&f.perfil, &perfil)) {
                l.falha(&perfil, None, motivo);
            }
        }
        let mut r = self.restauracao_de(&l);
        if !confirmar || (l.passos.is_empty() && self.armazem.somente_leitura()) {
            return Ok(Some(r));
        }
        let agora = agora_iso();
        if !l.passos.is_empty() {
            let licenca = self.licenca(&[])?;
            // Write-ahead: numa queda depois de o driver salvar, o valor
            // original não parece mudança de outra pessoa.
            for p in &l.passos {
                self.armazem
                    .proveniencia
                    .marcar_revertendo(&p.perfil, p.id, true);
            }
            self.armazem.salvar_proveniencia()?;
            let passos = std::mem::take(&mut l.passos);
            r.aplicada = self.desfazer_passos(&licenca, &passos, &mut l, &agora);
            r.desfeitas = passos.len() - (l.falhas.len() - r.falhas.len());
            if l.falhas.len() > r.falhas.len() {
                // O que não voltou continua do app, não a caminho do original.
                self.conciliar_apos_falha(&licenca);
            }
        }
        self.fechar_restauracao(&l, &agora);
        r.falhas = l.falhas;
        self.armazem.salvar()?;
        Ok(Some(r))
    }

    /// Executa, salva e confere os passos; devolve se o driver salvou. O que
    /// voltou vai para `l.resolvidas`; o que não, para `l.falhas`.
    fn desfazer_passos(
        &mut self,
        licenca: &Licenca,
        passos: &[Passo],
        l: &mut Levantamento,
        agora: &str,
    ) -> bool {
        let mut feitos: Vec<(&Passo, Option<u32>)> = Vec::new();
        for p in passos {
            let antes = self.ler_u32(&p.perfil, p.id).unwrap_or(None);
            let feito = match &p.op {
                RestoreOp::Set { value, .. } => {
                    self.gravar_valor_original(licenca, &p.perfil, p.id, value)
                }
                RestoreOp::Reset {
                    predefined_valid, ..
                } => self.remover_permitido(licenca, &p.perfil, p.id, *predefined_valid),
                RestoreOp::CreateProfile { .. } | RestoreOp::CreateApplication { .. } => continue,
            };
            match feito {
                Ok(()) => feitos.push((p, antes)),
                Err(e) => {
                    self.armazem
                        .proveniencia
                        .marcar_revertendo(&p.perfil, p.id, false);
                    l.falha(&p.perfil, Some(p.id), e);
                }
            }
        }
        if feitos.is_empty() {
            return false;
        }
        let salvo = self.store.escrita(licenca).salvar();
        let aplicada = salvo.is_ok();
        let relido = match salvo {
            Ok(()) => (self.store.escrita(licenca).recarregar())
                .map_err(|e| format!("salvo, mas a releitura falhou: {e}")),
            Err(e) => Err(format!("o driver não salvou: {e}")),
        };
        for (p, antes) in feitos {
            let conferido = relido.clone().and_then(|()| {
                let lido = self
                    .store
                    .ler_setting(&p.perfil, p.id)
                    .map_err(|e| format!("releitura falhou: {e}"))?;
                if p.original.confere(lido.as_ref()) {
                    Ok(lido.and_then(|s| s.value.as_u32()))
                } else {
                    Err("o driver não ficou com o valor de antes".to_owned())
                }
            });
            match conferido {
                Ok(depois) => {
                    l.resolvidas.push((p.perfil.clone(), p.id));
                    l.desfeitas.push((p.perfil.clone(), p.id));
                    let setting = self.nome_setting(p.id);
                    self.registrar(RegistroHistorico {
                        data: agora.to_owned(),
                        perfil: nome_perfil(&p.perfil),
                        setting,
                        id: p.id,
                        antes,
                        depois,
                        origem: OrigemRegistro::Restauracao,
                        motivo: "desfeito: volta ao valor de antes do nv-tuner".into(),
                    });
                }
                Err(motivo) => l.falha(&p.perfil, Some(p.id), motivo),
            }
        }
        aplicada
    }

    /// Tira do registro e do estado esperado o que foi resolvido. Só mexe no
    /// estado do app.
    fn fechar_restauracao(&mut self, l: &Levantamento, agora: &str) {
        for (perfil, id) in &l.resolvidas {
            self.armazem.proveniencia.remover(perfil, *id);
        }
        let falhou: HashSet<(String, Option<u32>)> = l
            .falhas
            .iter()
            .map(|f| (nome_perfil(&f.perfil).to_lowercase(), f.id))
            .collect();
        for e in self.armazem.estado.esperado.clone() {
            let perfil = nome_perfil(&e.perfil).to_lowercase();
            if falhou.contains(&(perfil.clone(), Some(e.id))) || falhou.contains(&(perfil, None)) {
                continue;
            }
            // Mudança de outra pessoa ainda não tratada.
            let lido = match self.store.ler_setting(&e.perfil, e.id) {
                Ok(s) => s,
                Err(err) if perfil_ausente(&err) => None,
                Err(_) => continue,
            };
            // Também a que a própria pessoa levou de volta ao original.
            let desfeita = l
                .desfeitas
                .iter()
                .any(|(p, id)| *id == e.id && mesmo_perfil(p, &e.perfil));
            let atual = proprio(lido.as_ref()).and_then(|s| s.value.as_u32());
            if !desfeita && atual.is_some_and(|v| v != e.valor) {
                self.travar_escolha(&e, atual, agora);
            } else {
                self.armazem.estado.remover_esperado(&e.perfil, e.id);
            }
        }
        if !l.falhas.is_empty() {
            return;
        }
        // Concluída: nada do app ficou no driver.
        for (perfil, id) in &l.mantidas {
            self.armazem.proveniencia.assumida(perfil, *id);
        }
        self.armazem.proveniencia.duvida = false;
        // Sem snapshot, o que não tem registro não foi conferido.
        if self.armazem.snapshot_original().is_some() {
            self.armazem.proveniencia.desconhecida = false;
        }
    }
}
