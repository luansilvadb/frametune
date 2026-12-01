//! Conferência, com o driver, do que uma versão sem `proveniencia.json`
//! (v0.5.0) pode ter gravado sem registrar: ela salvava no driver antes de
//! gravar `estado.json`, e uma queda no meio esquecia o que pôs.
//!
//! Só na migração, uma vez ([`ConferenciaLegado`]). Um valor que diverge do
//! original conhecido e coincide com o que o plano gravaria ali entra como
//! gravado pelo app. Nada é gravado no driver. Travas e valores que o plano não
//! gravaria ficam como estão.

use nvt_core::{Qualidade, Sincronismo, Versao};
use nvt_drs::SettingLocation;

use super::*;
use crate::estado::mesmo_nome_perfil;
use crate::proveniencia::ConferenciaLegado;

/// Um valor que o plano gravaria.
struct Candidata {
    alvo: Alvo,
    perfil: ProfileRef,
    mudanca: SettingChange,
}

/// Perfil que não pôde ser lido, e por quê.
pub(super) type NaoLido = (ProfileRef, String);

impl<S: DriverStore> Engine<S> {
    /// Falta conferir o que a v0.5.0 pode ter deixado no driver (ver
    /// [`Engine::conferir_legado`])?
    pub fn legado_a_conferir(&self) -> bool {
        self.armazem.proveniencia.a_conferir.is_some()
    }

    /// Conclui a conferência com o plano dos jogos instalados. O que não puder
    /// ser lido a deixa para a próxima vez, e a lista de jogos incompleta
    /// ([`Portao::jogos_incompletos`]) também: o que já se conhece é reconhecido,
    /// sem concluir. Só mexe no estado do app.
    pub fn conferir_legado(&mut self, diff: &Diff) {
        let Some(c) = self.armazem.proveniencia.a_conferir else {
            return;
        };
        let mut todas: Vec<Candidata> = diff
            .conformes
            .iter()
            .map(|m| Candidata {
                alvo: m.alvo.clone(),
                perfil: m.perfil.clone(),
                mudanca: m.mudanca.clone(),
            })
            .collect();
        let instalado =
            |nome: &str| (diff.jogos.iter()).any(|j| mesmo_nome_perfil(&j.perfil, nome));
        let fora = self.jogos_conhecidos();
        let fatos: Vec<GameFacts> = diff
            .jogos
            .iter()
            .map(|j| j.fatos.clone())
            .chain(fora.into_iter().filter(|f| !instalado(&f.id)))
            .collect();
        let Ok(planos) = self.planos_possiveis(c, &fatos) else {
            return;
        };
        candidatas(&planos, &mut todas);
        let criados: Vec<PerfilCriado> = diff
            .jogos
            .iter()
            .filter(|j| j.origem == OrigemPerfil::Usuario && self.parece_criado(j))
            .map(|j| PerfilCriado {
                nome: j.perfil.clone(),
                exe: j.entrada.exe.clone(),
            })
            .collect();
        let erros = self.conferir_candidatas(c, &todas, &criados);
        if !erros.is_empty() || self.portao.jogos_incompletos() {
            return;
        }
        if c.preferencias_incertas && !c.duvidosa && self.limite_sem_dono() {
            self.duvidar();
        }
        self.armazem.proveniencia.a_conferir = None;
        self.gravar_conferencia();
    }

    /// Antes de conhecer os jogos (ao montar o motor): o global e o que já é
    /// gerido, para a deriva não tomar por escolha da pessoa o que é do app.
    pub(super) fn conferir_geridos(&mut self) {
        let Some(c) = self.armazem.proveniencia.a_conferir else {
            return;
        };
        let antes = (
            self.armazem.proveniencia.clone(),
            self.armazem.estado.esperado.clone(),
        );
        let vigiados = antes.1.iter().map(|e| (&e.perfil, e.id));
        let gravados = (antes.0.entradas.iter())
            .filter(|e| !e.gravados.is_empty())
            .map(|e| (&e.perfil, e.id));
        let geridos: Vec<(&ProfileRef, u32)> = vigiados.chain(gravados).collect();
        let mut todas = self.candidatas_cobertas(c);
        todas.retain(|x| {
            x.perfil == ProfileRef::Base
                || (geridos.iter()).any(|(p, id)| *id == x.mudanca.id && mesmo_perfil(p, &x.perfil))
        });
        self.conferir_candidatas(c, &todas, &[]);
        if (&self.armazem.proveniencia, &self.armazem.estado.esperado) != (&antes.0, &antes.1) {
            self.gravar_conferencia();
        }
    }

    /// Sem a lista de jogos: tudo o que o snapshot e os perfis criados cobrem.
    /// Devolve o que não pôde ser lido; a conferência continua valendo para
    /// quando houver a lista.
    pub(super) fn conferir_cobertos(&mut self) -> Vec<NaoLido> {
        let Some(c) = self.armazem.proveniencia.a_conferir else {
            return Vec::new();
        };
        let todas = self.candidatas_cobertas(c);
        self.conferir_candidatas(c, &todas, &[])
    }

    fn candidatas_cobertas(&self, c: ConferenciaLegado) -> Vec<Candidata> {
        let mut todas = Vec::new();
        if let Ok(planos) = self.planos_possiveis(c, &self.jogos_conhecidos()) {
            candidatas(&planos, &mut todas);
        }
        todas
    }

    fn conferir_candidatas(
        &mut self,
        c: ConferenciaLegado,
        todas: &[Candidata],
        criados: &[PerfilCriado],
    ) -> Vec<NaoLido> {
        let mut erros: Vec<NaoLido> = Vec::new();
        for x in todas {
            match self.store.ler_setting(&x.perfil, x.mudanca.id) {
                Ok(Some(lido)) => {
                    let criado = criados
                        .iter()
                        .find(|p| mesmo_perfil(&ProfileRef::Named(p.nome.clone()), &x.perfil));
                    self.reconhecer(c, x, criado, &lido);
                }
                Ok(None) => {}
                Err(e) if perfil_ausente(&e) => {}
                Err(e) => {
                    if !erros.iter().any(|(p, _)| *p == x.perfil) {
                        erros.push((x.perfil.clone(), e.to_string()));
                    }
                }
            }
        }
        erros
    }

    /// O driver está com o valor do plano, sem registro: é do app.
    fn reconhecer(
        &mut self,
        c: ConferenciaLegado,
        x: &Candidata,
        criado: Option<&PerfilCriado>,
        lido: &Setting,
    ) {
        let (perfil, id, valor) = (&x.perfil, x.mudanca.id, x.mudanca.valor);
        if lido.location != SettingLocation::Current
            || lido.value.as_u32() != Some(valor)
            || self.armazem.estado.travada(&x.alvo, &x.mudanca.setting)
        {
            return;
        }
        let prov = &self.armazem.proveniencia;
        let entrada = prov.entrada(perfil, id);
        let original = match entrada {
            // Pedido pela versão atual: a conciliação resolve.
            Some(e) if e.em_curso.is_some() || e.revertendo => return,
            Some(e) if e.gravados.contains(&valor) => return,
            // Sem certeza de que houve v0.5.0, vale o registro.
            Some(_) if c.duvidosa => return,
            Some(e) if !e.gravados.is_empty() => e.original.clone(),
            _ => {
                if prov.adotado(perfil, id).is_some_and(|a| a.valor == valor) {
                    return;
                }
                match self.original_do_legado(x, criado.is_some()) {
                    Some(o) if !o.confere(Some(lido)) => o,
                    _ => return,
                }
            }
        };
        if let Some(p) = criado
            && !self.armazem.estado.criado_pelo_app(&p.nome)
        {
            self.armazem.estado.perfis_criados.push(p.clone());
        }
        let esperado = Esperado {
            alvo: x.alvo.clone(),
            perfil: perfil.clone(),
            setting: x.mudanca.setting.clone(),
            id,
            valor,
            origem: x.mudanca.origem.clone(),
            antes_da_gestao: original.antes_da_gestao(),
        };
        let prov = &mut self.armazem.proveniencia;
        prov.reconhecida(perfil, id, original, valor);
        self.armazem.estado.registrar_esperado(esperado);
        if c.duvidosa {
            self.duvidar();
        }
    }

    /// O valor de antes do app num ajuste sem registro.
    fn original_do_legado(&self, x: &Candidata, criado: bool) -> Option<ValorOriginal> {
        let (perfil, id) = (&x.perfil, x.mudanca.id);
        let do_app = ValorOriginal::Valor(SettingValue::Dword(x.mudanca.valor));
        let mut vigiados = self.armazem.estado.esperado.iter();
        let antes = vigiados
            .find(|e| e.id == id && mesmo_perfil(&e.perfil, perfil))
            .and_then(|e| e.antes_da_gestao)
            .map(ValorOriginal::from)
            .filter(|v| *v != do_app);
        let adotado = (self.armazem.proveniencia.adotado(perfil, id))
            .map(|a| ValorOriginal::Valor(SettingValue::Dword(a.valor)));
        antes
            .or(adotado)
            .or_else(|| match self.original_de(perfil, id, &mut None) {
                Original::Valor(v) => Some(ValorOriginal::Valor(v)),
                Original::Ausente => Some(ValorOriginal::Inexistente),
                Original::Desconhecido => criado.then_some(ValorOriginal::Inexistente),
            })
    }

    /// Os planos de que um valor pode ter vindo: o das preferências de agora e,
    /// com elas incertas, os das outras.
    fn planos_possiveis(&self, c: ConferenciaLegado, fatos: &[GameFacts]) -> Resultado<Vec<Plan>> {
        let caps = self.capacidades()?;
        let prefs = self.armazem.estado.preferencias_efetivas();
        let mut todas = vec![prefs.clone()];
        if c.preferencias_incertas && !c.duvidosa {
            let modos = [Sincronismo::SemSync, Sincronismo::GSync, Sincronismo::VSync];
            todas.extend(modos.map(|sincronismo| Preferences {
                sincronismo,
                qualidade: Qualidade::Desempenho,
                ..prefs.clone()
            }));
        }
        Ok(todas
            .iter()
            .map(|p| nvt_core::avaliar(&caps, fatos, p, &self.regras))
            .collect())
    }

    /// Jogos dos perfis que o app pode ter gravado, sem a lista dos instalados:
    /// fora da base curada, contam como se tivessem DLSS.
    fn jogos_conhecidos(&self) -> Vec<GameFacts> {
        let estado = &self.armazem.estado;
        let cobertos = self
            .armazem
            .snapshot_original()
            .into_iter()
            .flat_map(|s| &s.profiles)
            .chain(&estado.perfis_adicionais)
            .map(|p| (p.profile.clone(), p.applications.clone()));
        let criados = estado
            .perfis_criados
            .iter()
            .map(|c| (ProfileRef::Named(c.nome.clone()), vec![c.exe.clone()]));
        let geridos = (estado.esperado.iter()).map(|e| (e.perfil.clone(), Vec::new()));
        let mut saida = Vec::new();
        for (perfil, mut exes) in cobertos.chain(criados).chain(geridos) {
            let ProfileRef::Named(nome) = perfil else {
                continue;
            };
            if exes.is_empty() {
                exes.push(String::new());
            }
            for exe in exes {
                let mut j = JogoEntrada::new(&nome, exe);
                j.dlss = Some(Versao::default());
                let fatos = fatos_do_jogo(nome.clone(), &j, casar_na_base(&self.base, &j));
                if !saida.contains(&fatos) {
                    saida.push(fatos);
                }
            }
        }
        saida
    }

    /// Perfil de usuário com o nome que o app daria e fora do snapshot: a
    /// v0.5.0 guardava o original de todo perfil que já existia.
    fn parece_criado(&self, j: &JogoResolvido) -> bool {
        let base = nome_perfil_seguro(&j.entrada.nome, &j.entrada.exe);
        let do_app = j
            .perfil
            .strip_prefix(&base)
            .is_some_and(|s| s.is_empty() || s.starts_with(" (nv-tuner"));
        do_app
            && self.armazem.snapshot_original().is_some_and(|s| {
                let perfil = ProfileRef::Named(j.perfil.clone());
                !(s.profiles.iter())
                    .chain(&self.armazem.estado.perfis_adicionais)
                    .any(|p| mesmo_perfil(&p.profile, &perfil))
            })
    }

    /// Com as preferências da v0.5.0 perdidas: há no global um valor livre
    /// (limite de FPS) que não é o original, nem registrado, nem travado?
    fn limite_sem_dono(&self) -> bool {
        let base = ProfileRef::Base;
        let prov = &self.armazem.proveniencia;
        let livres = self.regras.catalogo.iter().filter(|d| d.faixa.is_some());
        livres.into_iter().any(|d| {
            let Ok(lido) = self.store.ler_setting(&base, d.id) else {
                return true;
            };
            let atual = proprio(lido.as_ref()).and_then(|s| s.value.as_u32());
            let Some(v) = atual.filter(|v| d.aceita(*v)) else {
                return false;
            };
            let original = match self.original_de(&base, d.id, &mut None) {
                Original::Valor(o) => o.as_u32(),
                Original::Ausente | Original::Desconhecido => None,
            };
            let registrado = prov
                .entrada(&base, d.id)
                .is_some_and(|e| e.gravados.contains(&v));
            original != Some(v)
                && !registrado
                && prov.adotado(&base, d.id).is_none_or(|a| a.valor != v)
                && !self.armazem.estado.travada(&Alvo::Global, &d.nome)
        })
    }

    fn duvidar(&mut self) {
        self.armazem.proveniencia.duvida = true;
        self.armazem.avisar_duvida();
    }

    /// Se falhar, vale a memória ([`Armazem::nao_gravado`]).
    fn gravar_conferencia(&mut self) {
        if !self.armazem.somente_leitura() {
            self.lembrar_driver();
            let _ = self.armazem.salvar();
        }
    }
}

/// Acrescenta as mudanças dos planos.
fn candidatas(planos: &[Plan], saida: &mut Vec<Candidata>) {
    for p in planos {
        saida.extend(p.global.iter().map(|m| Candidata {
            alvo: Alvo::Global,
            perfil: ProfileRef::Base,
            mudanca: m.clone(),
        }));
        for (id, lista) in &p.por_jogo {
            saida.extend(lista.iter().map(|m| Candidata {
                alvo: Alvo::Jogo(id.clone()),
                perfil: ProfileRef::Named(id.clone()),
                mudanca: m.clone(),
            }));
        }
    }
}
