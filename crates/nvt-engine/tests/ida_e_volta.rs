//! Ida e volta de versão: a v0.5.0 (sem `sequencia` nem `proveniencia.json`)
//! rodou depois da atual, deixando a proveniência velha. Só `DriverFalso`.
//!
//! [`V050`] grava o que a v0.5.0 grava: `estado.json` sem `sequencia`, com a
//! anterior em `estado.anterior.json`, e mais nada.

mod comum;

use std::path::{Path, PathBuf};

use nvt_core::{Alvo, Api, Origem, Versao};
use nvt_drs::{ProfileRef, SettingValue};
use nvt_engine::{
    Armazem, CodigoAviso, DriverFalso, Engine, Esperado, Estado, JogoEntrada, NivelAviso,
    OrigemRegistro, RegistroHistorico, Travada, ValorAntes, ValorOriginal,
};

const EXE: &str = "jogo.exe";
const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;
const LIMITE: u32 = 0x1083_5002;
const BASE: ProfileRef = ProfileRef::Base;

struct Cena {
    d: DriverFalso,
    dir: PathBuf,
}

impl Drop for Cena {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn cena(nome: &str) -> Cena {
    let dir = std::env::temp_dir().join(format!("nvt-ida-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    d.definir_padrao(0x0019_8FFF, 1);
    d.adicionar_perfil_predefinido("Jogo", &[EXE], &[]);
    Cena { d, dir }
}

fn jogos() -> Vec<JogoEntrada> {
    let mut j = JogoEntrada::new("Jogo", EXE);
    j.api = Api::Dx12;
    j.dlss = Some(Versao::new(310, 6, 0, 0));
    vec![j]
}

fn jogo() -> ProfileRef {
    ProfileRef::Named("Jogo".into())
}

impl Cena {
    /// A versão atual, com o que está em disco.
    fn atual(&self) -> Engine<DriverFalso> {
        comum::motor(self.d.clone(), Armazem::abrir(&self.dir).unwrap())
    }

    fn aplicar(&self, e: &mut Engine<DriverFalso>, jogos: &[JogoEntrada]) {
        let diff = e.planejar(jogos).unwrap();
        let r = e.aplicar(&diff, true).unwrap();
        assert!(r.falhas.is_empty() && r.erros.is_empty(), "{r:?}");
    }

    fn com_limite(&self, v: u32, jogos: &[JogoEntrada]) -> Engine<DriverFalso> {
        let mut e = self.atual();
        let mut p = e.estado().preferencias.clone();
        p.limite_fps = Some(v);
        e.definir_preferencias(p).unwrap();
        self.aplicar(&mut e, jogos);
        e
    }

    fn v050(&self) -> V050<'_> {
        V050 {
            c: self,
            estado: ler(&self.dir),
        }
    }

    fn lim(&self) -> Option<u32> {
        self.d.proprias(&BASE).get(&LIMITE).copied()
    }

    fn vs(&self) -> Option<u32> {
        self.d.proprias(&BASE).get(&VSYNC).copied()
    }
}

fn ler(dir: &Path) -> Estado {
    serde_json::from_str(&std::fs::read_to_string(dir.join("estado.json")).unwrap()).unwrap()
}

/// A v0.5.0 aberta sobre o mesmo diretório e o mesmo driver.
struct V050<'a> {
    c: &'a Cena,
    estado: Estado,
}

impl V050<'_> {
    fn salvar(&self) {
        let destino = self.c.dir.join("estado.json");
        std::fs::copy(&destino, self.c.dir.join("estado.anterior.json")).unwrap();
        std::fs::write(destino, serde_json::to_string_pretty(&self.estado).unwrap()).unwrap();
    }

    fn historico(
        &mut self,
        p: &ProfileRef,
        id: u32,
        antes: Option<u32>,
        depois: Option<u32>,
        origem: OrigemRegistro,
    ) {
        self.estado.historico.push(RegistroHistorico {
            data: nvt_engine::agora_iso(),
            perfil: nvt_engine::nome_perfil(p),
            setting: nome(id),
            id,
            antes,
            depois,
            origem,
            motivo: "v0.5.0".into(),
        });
    }

    /// Plano: grava no driver e passa a vigiar, com o antes lido do driver se
    /// ainda não era gerida.
    fn gravar(&mut self, p: &ProfileRef, id: u32, valor: u32) {
        let propria = self.c.d.proprias(p).get(&id).copied();
        let antes = match self.esperado(p, id) {
            Some(e) => e.antes_da_gestao,
            None => Some(propria.map_or(ValorAntes::Inexistente, ValorAntes::Valor)),
        };
        let origem = Origem::Preferencia {
            preferencia: "limite_fps".into(),
            regra: None,
        };
        self.esquecer(p, id);
        self.estado.esperado.push(Esperado {
            alvo: match p {
                ProfileRef::Base => Alvo::Global,
                ProfileRef::Named(n) => Alvo::Jogo(n.clone()),
            },
            perfil: p.clone(),
            setting: nome(id),
            id,
            valor,
            origem: origem.clone(),
            antes_da_gestao: antes,
        });
        let atual = self.c.d.valor(p, id);
        self.historico(p, id, atual, Some(valor), OrigemRegistro::Plano { origem });
        self.c.d.mudar_pelo_usuario(p, id, valor);
    }

    fn esperado(&self, p: &ProfileRef, id: u32) -> Option<&Esperado> {
        let mut x = self.estado.esperado.iter();
        x.find(|e| e.perfil == *p && e.id == id)
    }

    fn esquecer(&mut self, p: &ProfileRef, id: u32) {
        let x = &mut self.estado.esperado;
        x.retain(|e| !(e.perfil == *p && e.id == id));
    }

    /// Deriva: o valor de agora vira escolha travada.
    fn travar(&mut self, p: &ProfileRef, id: u32) {
        let e = self.esperado(p, id).unwrap().clone();
        let atual = self.c.d.valor(p, id);
        self.esquecer(p, id);
        self.estado.travadas.push(Travada {
            alvo: e.alvo.clone(),
            setting: e.setting.clone(),
            valor_usuario: atual,
            data: nvt_engine::agora_iso(),
            motivo: "mudança manual detectada numa setting gerida pelo app".into(),
        });
        self.historico(p, id, Some(e.valor), atual, OrigemRegistro::Usuario);
    }

    /// "Desfazer tudo": volta ao snapshot e esquece o esperado.
    fn desfazer(&mut self) {
        let a = Armazem::abrir_somente_leitura(&self.c.dir).unwrap();
        let snap = a.snapshot_original().unwrap().clone();
        for p in [BASE, jogo()] {
            let original = snap.profiles.iter().find(|x| x.profile == p);
            for (id, antes) in self.c.d.proprias(&p) {
                let volta = original
                    .and_then(|o| o.settings.iter().find(|s| s.id == id))
                    .and_then(|s| s.value.as_u32());
                if volta == Some(antes) {
                    continue;
                }
                match volta {
                    Some(v) => self.c.d.mudar_pelo_usuario(&p, id, v),
                    None => self.c.d.remover_pelo_usuario(&p, id),
                }
                let depois = self.c.d.valor(&p, id);
                self.historico(&p, id, Some(antes), depois, OrigemRegistro::Restauracao);
            }
        }
        self.estado.esperado.clear();
    }
}

fn nome(id: u32) -> String {
    match id {
        VSYNC => "vsync",
        LIMITE => "limite_fps",
        PRESET => "dlss_preset",
        _ => "outra",
    }
    .into()
}

fn desfazer_tudo(e: &mut Engine<DriverFalso>) {
    let r = e.restaurar(true).unwrap().unwrap();
    assert!(r.falhas.is_empty(), "{r:?}");
}

/// O valor novo da v0.5.0 é do app, e o original de antes da ida volta.
#[test]
fn valor_novo_da_v050_e_do_app_e_o_original_fica() {
    let c = cena("troca");
    let mut e = c.atual();
    c.aplicar(&mut e, &[]);
    drop(e);
    // Posto depois do snapshot: só a proveniência o conhece.
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 90);
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.gravar(&BASE, LIMITE, 120);
    v.salvar();

    let mut e = c.atual();
    let p = e.armazem().proveniencia().entrada(&BASE, LIMITE).unwrap();
    assert_eq!(p.gravados, [120]);
    assert_eq!(p.original, ValorOriginal::Valor(SettingValue::Dword(90)));
    assert!(e.verificar_deriva().unwrap().divergencias.is_empty());
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(90), None));
}

/// Ajuste que só a v0.5.0 passou a gerir também é desfeito.
#[test]
fn ajuste_gerido_so_pela_v050_e_desfeito() {
    let c = cena("novo");
    let mut e = c.atual();
    c.aplicar(&mut e, &[]);
    drop(e);
    let mut v = c.v050();
    v.gravar(&jogo(), PRESET, 11);
    v.salvar();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 75); // da pessoa, nunca gravado

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!(c.d.proprias(&jogo()).get(&PRESET), None);
    assert_eq!((c.vs(), c.lim()), (None, Some(75)));
}

/// Proveniência sem nenhuma entrada (a versão atual só abriu): tudo o que a
/// v0.5.0 gravou é do app, e o da pessoa fica.
#[test]
fn proveniencia_vazia_e_migracao_de_legado() {
    let c = cena("vazia");
    let mut e = c.atual();
    let p = e.estado().preferencias.clone();
    e.definir_preferencias(p).unwrap();
    assert!(e.armazem().proveniencia().entradas.is_empty());
    drop(e);
    assert!(c.dir.join("proveniencia.json").exists());
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 90);
    let foto = c.d.clone();
    let snap = nvt_engine::DriverStore::capturar(&foto, &[EXE]).unwrap();
    std::fs::write(
        c.dir.join("snapshot-original.json"),
        snap.to_json().unwrap(),
    )
    .unwrap();
    let mut v = c.v050();
    v.gravar(&BASE, VSYNC, VSYNC_OFF);
    v.gravar(&BASE, LIMITE, 120);
    v.gravar(&jogo(), PRESET, 11);
    v.salvar();

    let mut e = c.atual();
    assert!(!e.armazem().proveniencia().desconhecida);
    assert_eq!(e.armazem().proveniencia().entradas.len(), 3);
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(90), None));
    assert_eq!(c.d.proprias(&jogo()).get(&PRESET), None);
}

/// Desfeito pela v0.5.0: nada volta a ser vigiado nem vira escolha travada.
#[test]
fn desfeito_pela_v050_nao_e_reconstituido() {
    let c = cena("desfeito");
    drop(c.com_limite(141, &jogos()));
    let mut v = c.v050();
    v.desfazer();
    v.salvar();

    let e = c.atual();
    assert!(e.estado().esperado.is_empty());
    assert!(e.estado().travadas.is_empty());
    assert!(e.verificar_deriva().unwrap().divergencias.is_empty());
}

/// O Desfazer da v0.5.0 volta ao snapshot; religada, o original conhecido
/// (posto pela pessoa depois do snapshot) não se perde.
#[test]
fn original_sobrevive_ao_desfazer_e_religar_da_v050() {
    let c = cena("religar");
    let mut e = c.atual();
    c.aplicar(&mut e, &[]);
    drop(e);
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 90);
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.desfazer();
    v.gravar(&BASE, LIMITE, 141);
    v.gravar(&BASE, VSYNC, VSYNC_OFF);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(90), None));
}

/// Valor posto pela pessoa entre o Desfazer e o religar da v0.5.0.
#[test]
fn escolha_entre_desfazer_e_religar_da_v050_e_o_original() {
    let c = cena("entre");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.desfazer();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 66);
    v.gravar(&BASE, LIMITE, 141);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!(c.lim(), Some(66));
}

/// O Desfazer da v0.5.0 não achou o ajuste no driver (nada no histórico dele) e
/// a pessoa pôs outro valor antes de religar.
#[test]
fn escolha_depois_de_desfazer_sem_registro_da_v050_e_o_original() {
    let c = cena("sem-registro");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    c.d.remover_pelo_usuario(&BASE, LIMITE);
    v.desfazer();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 66);
    v.gravar(&BASE, LIMITE, 120);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(66), None));
}

/// Escolha da pessoa vista pela v0.5.0 fica, mesmo com o valor velho do app.
#[test]
fn escolha_travada_pela_v050_fica() {
    let c = cena("travada");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.gravar(&BASE, LIMITE, 120);
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 141);
    v.travar(&BASE, LIMITE);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    v.travar(&BASE, VSYNC);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(141), Some(VSYNC_ON)));
}

/// Travada pela interface com o valor que a própria v0.5.0 gravou: é do app.
#[test]
fn travada_com_o_valor_da_v050_e_desfeita() {
    let c = cena("travada-app");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.gravar(&BASE, LIMITE, 120);
    v.travar(&BASE, LIMITE);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (None, None));
}

/// Destravada e regravada pela v0.5.0: o original é o da pessoa.
#[test]
fn regravada_pela_v050_depois_da_pessoa_volta_ao_dela() {
    let c = cena("regravada");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);
    v.travar(&BASE, LIMITE);
    v.estado.travadas.clear();
    v.gravar(&BASE, LIMITE, 120);
    v.salvar();

    let mut e = c.atual();
    desfazer_tudo(&mut e);
    assert_eq!(c.lim(), Some(77));
}

/// Adotado pela versão atual (nunca gravado): continua da pessoa, e o valor
/// que a v0.5.0 pôs por cima volta a ele.
#[test]
fn adotado_antes_da_ida_continua_da_pessoa() {
    for troca in [false, true] {
        let c = cena(&format!("adotado-{troca}"));
        let mut e = c.atual();
        c.aplicar(&mut e, &[]);
        drop(e);
        c.d.mudar_pelo_usuario(&BASE, LIMITE, 141);
        drop(c.com_limite(141, &jogos()));
        let mut v = c.v050();
        if troca {
            v.gravar(&BASE, LIMITE, 120);
        }
        v.salvar();
        let mut e = c.atual();
        desfazer_tudo(&mut e);
        assert_eq!((c.lim(), c.vs()), (Some(141), None), "troca={troca}");
    }
}

/// A conciliação não grava nada em somente leitura e acontece uma vez só.
#[test]
fn conciliada_uma_vez_so() {
    let c = cena("uma-vez");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.gravar(&BASE, LIMITE, 120);
    v.salvar();
    let prov = || std::fs::read(c.dir.join("proveniencia.json")).unwrap();
    let antes = prov();
    let a = Armazem::abrir_somente_leitura(&c.dir).unwrap();
    let e = a.proveniencia().entrada(&BASE, LIMITE).unwrap();
    assert_eq!(e.gravados, [120]);
    assert_eq!(prov(), antes);
    drop(c.atual());
    let uma = prov();
    assert_ne!(uma, antes);
    drop(c.atual());
    assert_eq!(prov(), uma);
    let texto = std::fs::read_to_string(c.dir.join("estado.json")).unwrap();
    assert!(texto.contains("\"sequencia\""));
}

/// Queda da versão atual no meio de uma gravação e, depois, a v0.5.0 só salva
/// preferências (pausada): a gravação em curso ainda é conciliada.
#[test]
fn gravacao_em_curso_sobrevive_a_ida() {
    let c = cena("em-curso");
    drop(c.com_limite(141, &[]));
    let mut e = c.atual();
    let mut p = e.estado().preferencias.clone();
    p.limite_fps = Some(120);
    e.definir_preferencias(p).unwrap();
    let ler = |f: &str| std::fs::read_to_string(c.dir.join(f)).unwrap();
    let (estado, prov) = (ler("estado.json"), ler("proveniencia.json"));
    c.aplicar(&mut e, &[]);
    drop(e);
    // Como se caísse depois de o driver salvar: só a intenção ficou gravada.
    let mut prov: serde_json::Value = serde_json::from_str(&prov).unwrap();
    for x in prov["entradas"].as_array_mut().unwrap() {
        if x["id"] == LIMITE {
            let mut novo = x["esperado"].clone();
            novo["valor"] = 120.into();
            x["gravados"] = serde_json::json!([141, 120]);
            x["em_curso"] = serde_json::json!({
                "esperado": novo,
                "antes": {"tipo": "Valor", "valor": SettingValue::Dword(141)},
                "anterior": null,
            });
        }
    }
    std::fs::write(c.dir.join("proveniencia.json"), prov.to_string()).unwrap();
    std::fs::write(c.dir.join("estado.json"), estado).unwrap();
    c.v050().salvar();

    let mut e = c.atual();
    assert!(e.estado().travadas.is_empty());
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (None, None));
}

/// A `estado.json` da v0.5.0 se corrompeu e a cópia é dela também: o valor que
/// ela pôs não fica no driver com o Desfazer "concluído".
#[test]
fn estado_da_v050_corrompido_nao_deixa_valor_do_app() {
    let c = cena("corrompido");
    drop(c.com_limite(141, &[]));
    let mut v = c.v050();
    v.gravar(&BASE, LIMITE, 120);
    v.salvar();
    v.gravar(&BASE, LIMITE, 165);
    v.salvar();
    std::fs::write(c.dir.join("estado.json"), "{").unwrap();

    let mut e = c.atual();
    assert_eq!(c.lim(), Some(165), "não sobrescrito");
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (None, None));
}

/// Snapshot ilegível com a proveniência inteira: o aviso não diz que não dá
/// para desfazer; sem ela, diz.
#[test]
fn snapshot_ilegivel_so_diz_desabilitada_sem_a_proveniencia() {
    for inteira in [true, false] {
        let c = cena(&format!("snapshot-{inteira}"));
        drop(c.com_limite(141, &[]));
        std::fs::write(c.dir.join("snapshot-original.json"), "{").unwrap();
        if !inteira {
            std::fs::write(c.dir.join("proveniencia.json"), "{").unwrap();
        }
        let mut e = c.atual();
        assert_eq!(e.armazem().proveniencia().desconhecida, !inteira);
        let a = e
            .avisos()
            .iter()
            .find(|a| a.codigo == CodigoAviso::SnapshotIndisponivel)
            .unwrap()
            .clone();
        let texto = format!("{a} {}", e.armazem().snapshot_indisponivel().unwrap());
        assert_eq!(texto.contains("desabilitada"), !inteira, "{texto}");
        assert_eq!(a.nivel == NivelAviso::Erro, !inteira);
        assert_eq!(e.restaurar(true).is_ok(), inteira);
        assert_eq!(c.lim().is_none(), inteira);
    }
}

/// Migração sem serviço nem lista de jogos: o que o plano gravaria é do app (e
/// não é gravado de novo); o resto, da pessoa; somente leitura não grava nada.
#[test]
fn queda_da_v050_e_reconhecida_so_pelo_motor() {
    let c = cena("queda-v050");
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let mut e = c.atual();
    c.aplicar(&mut e, &jogos());
    desfazer_tudo(&mut e);
    drop(e);
    c.v050().salvar();
    // Religou e caiu antes de gravar o estado.
    let mut v = comum::motor(c.d.clone(), Armazem::em_memoria());
    c.aplicar(&mut v, &jogos());
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);

    let g = c.d.gravacoes();
    let disco = || std::fs::read(c.dir.join("proveniencia.json")).unwrap();
    let antes = disco();
    let lido = comum::motor(c.d.clone(), Armazem::abrir_somente_leitura(&c.dir).unwrap());
    assert!(lido.legado_a_conferir());
    assert_eq!(disco(), antes);
    let mut e = c.atual();
    let p = e.armazem().proveniencia().entrada(&BASE, VSYNC).unwrap();
    assert_eq!(
        p.original,
        ValorOriginal::Valor(SettingValue::Dword(VSYNC_ON))
    );
    assert_eq!(c.d.gravacoes(), g);
    desfazer_tudo(&mut e);
    assert_eq!((c.lim(), c.vs()), (Some(77), Some(VSYNC_ON)));
    assert!(c.d.proprias(&jogo()).is_empty());
}
