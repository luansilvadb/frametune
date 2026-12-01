//! Conciliação da proveniência com o driver: o que foi pedido a ele e ainda
//! não foi confirmado (queda, falha ao salvar) chegou ou não a ser salvo.

use nvt_drs::SettingLocation;

use super::*;
use crate::proveniencia::EmCurso;

impl<S: DriverStore> Engine<S> {
    /// Resolve cada gravação em curso, volta ao original e entrada semeada de
    /// um estado atrasado pelo que está no driver agora. Só lê o driver; nunca
    /// grava nele. O que não puder ser lido fica para a próxima abertura.
    ///
    /// Chamada ao montar o motor (sessão nova do DRS). Se alguém pôs no ajuste,
    /// entre a queda e esta leitura, **exatamente** o valor de antes ou o novo,
    /// o driver não permite distinguir; qualquer outro valor é de outra pessoa.
    pub(super) fn conciliar(&mut self) {
        let chaves: Vec<(ProfileRef, u32)> = self
            .armazem
            .proveniencia
            .entradas
            .iter()
            .filter(|e| e.a_conciliar())
            .map(|e| (e.perfil.clone(), e.id))
            .collect();
        let mut mudou = false;
        for (perfil, id) in chaves {
            match self.store.ler_setting(&perfil, id) {
                Ok(lido) => self.conciliar_lido(&perfil, id, lido.as_ref()),
                Err(e) if perfil_ausente(&e) => self.conciliar_sem_perfil(&perfil, id),
                Err(_) => continue,
            }
            mudou = true;
        }
        if mudou && !self.armazem.somente_leitura() {
            self.lembrar_driver();
            // Se falhar, vale a memória ([`Armazem::nao_gravado`]).
            let _ = self.armazem.salvar();
        }
    }

    /// Guarda a versão do driver, se algo é vigiado e nenhuma foi vista ainda.
    pub(super) fn lembrar_driver(&mut self) {
        let estado = &mut self.armazem.estado;
        if estado.driver_visto.is_none() && !estado.esperado.is_empty() {
            estado.driver_visto = self.store.versao_driver().ok().map(|v| v.raw);
        }
    }

    /// O driver recusou salvar: relê o que está de fato salvo e desfaz as
    /// intenções que não chegaram lá.
    pub(super) fn conciliar_apos_falha(&mut self, licenca: &Licenca) {
        if self.store.escrita(licenca).recarregar().is_ok() {
            self.conciliar();
        }
    }

    /// Salva no driver; se ele recusar, concilia as intenções registradas.
    pub(super) fn salvar_driver(&mut self, licenca: &Licenca) -> Resultado<()> {
        let r = self.store.escrita(licenca).salvar();
        if r.is_err() {
            self.conciliar_apos_falha(licenca);
        }
        Ok(r?)
    }

    /// O perfil não existe: nada do app vive nele.
    fn conciliar_sem_perfil(&mut self, perfil: &ProfileRef, id: u32) {
        let prov = &mut self.armazem.proveniencia;
        match prov.encerrar_em_curso(perfil, id) {
            Some(c) => prov.repor(perfil, id, c.anterior.map(|a| *a)),
            None => {
                prov.remover(perfil, id);
                self.armazem.estado.remover_esperado(perfil, id);
            }
        }
    }

    pub(super) fn conciliar_lido(&mut self, perfil: &ProfileRef, id: u32, lido: Option<&Setting>) {
        let Some(e) = self.armazem.proveniencia.entrada(perfil, id).cloned() else {
            return;
        };
        if let Some(c) = e.em_curso.clone() {
            self.conciliar_em_curso(&e, c, lido);
        } else if e.revertendo {
            if e.original.confere(lido) {
                self.armazem.proveniencia.remover(perfil, id);
                self.armazem.estado.remover_esperado(perfil, id);
            } else {
                self.armazem
                    .proveniencia
                    .marcar_revertendo(perfil, id, false);
            }
        } else {
            self.conferir_incerta(&e, lido);
        }
    }

    fn conciliar_em_curso(&mut self, e: &EntradaProveniencia, c: EmCurso, lido: Option<&Setting>) {
        let (perfil, id) = (&e.perfil, e.id);
        let novo = c.esperado.valor;
        let chegou = lido.is_some_and(|s| {
            s.location == SettingLocation::Current && s.value.as_u32() == Some(novo)
        });
        let prov = &mut self.armazem.proveniencia;
        if !chegou && c.antes.confere(lido) {
            return prov.repor(perfil, id, c.anterior.map(|a| *a));
        }
        let vigiada = self.vigiado(perfil, id).is_some();
        let travada = self
            .armazem
            .estado
            .travada(&c.esperado.alvo, &c.esperado.setting);
        let alheio = proprio(lido).filter(|_| !chegou);
        let prov = &mut self.armazem.proveniencia;
        if alheio.is_some() && (vigiada || travada) {
            // Posto depois por outra pessoa: se vigiado, a deriva o trava.
            return prov.assumida(perfil, id);
        }
        // Chegou, ou foi apagada por um reset depois (que a deriva mostra).
        prov.confirmar(perfil, id, novo);
        let esperado = Esperado {
            antes_da_gestao: e.original.antes_da_gestao(),
            ..c.esperado
        };
        match alheio {
            Some(s) => {
                self.travar_escolha(&esperado, s.value.as_u32(), &agora_iso());
            }
            None if !travada => self.armazem.estado.registrar_esperado(esperado),
            None => {}
        }
    }

    /// Entrada semeada de um estado atrasado. Um valor que não é o original nem
    /// um registrado pode ser do app ou da pessoa: não é sobrescrito (fica
    /// travado), e o Desfazer o leva ao original guardado.
    fn conferir_incerta(&mut self, e: &EntradaProveniencia, lido: Option<&Setting>) {
        let (perfil, id) = (&e.perfil, e.id);
        let estranho = proprio(lido)
            .filter(|_| !e.valor_do_app(lido) && !e.original.confere(lido))
            .and_then(|s| s.value.as_u32());
        if estranho.is_some() && self.travada_com(perfil, id, estranho) {
            return self.armazem.proveniencia.assumida(perfil, id);
        }
        self.armazem.proveniencia.conferida(perfil, id, estranho);
        if let Some(v) = estranho
            && let Some(x) = self.vigiado(perfil, id).cloned()
            && x.valor != v
        {
            self.travar_escolha(&x, estranho, &agora_iso());
        }
    }

    fn vigiado(&self, perfil: &ProfileRef, id: u32) -> Option<&Esperado> {
        let mut vigiados = self.armazem.estado.esperado.iter();
        vigiados.find(|x| x.id == id && mesmo_perfil(&x.perfil, perfil))
    }

    /// Escolha travada pela pessoa com este valor?
    pub(super) fn travada_com(&self, perfil: &ProfileRef, id: u32, valor: Option<u32>) -> bool {
        let alvo = match perfil {
            ProfileRef::Base => Alvo::Global,
            ProfileRef::Named(n) => Alvo::Jogo(n.clone()),
        };
        let setting = self.nome_setting(id);
        self.armazem
            .estado
            .travadas
            .iter()
            .any(|t| t.setting == setting && mesmo_alvo(&t.alvo, &alvo) && t.valor_usuario == valor)
    }
}
