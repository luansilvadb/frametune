//! "Desfazer tudo" por proveniência (P06), isolamento por perfil (P03) e
//! queda entre gravar no driver e no estado (P09). Só `DriverFalso`.

mod comum;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use nvt_core::{Alvo, Api, Preferences, Versao};
use nvt_drs::{DriverVersion, GpuInfo, ProfileRef, Result, Setting, SettingValue, Snapshot};
use nvt_engine::{
    Armazem, CodigoAviso, DriverFalso, DriverStore, Engine, JogoEntrada, PerfilEncontrado,
};

const EXE: &str = "jogo.exe";
const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;
const ENERGIA: u32 = 0x1057_EB71;
const LIMITE: u32 = 0x1083_5002;
const BASE: ProfileRef = ProfileRef::Base;

fn dir_teste(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nvt-prov-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn driver() -> DriverFalso {
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    d.definir_padrao(0x0019_8FFF, 1); // shader cache: já conforme
    d.adicionar_perfil_predefinido("Jogo", &[EXE], &[]);
    d
}

fn jogo(nome: &str, exe: &str) -> JogoEntrada {
    let mut j = JogoEntrada::new(nome, exe);
    j.api = Api::Dx12;
    j.dlss = Some(Versao::new(310, 6, 0, 0));
    j
}

/// "Jogo" tem perfil do driver; "Novo" ganha um criado pelo app.
fn jogos() -> Vec<JogoEntrada> {
    vec![jogo("Jogo", EXE), jogo("Novo", "novo.exe")]
}

fn nomeado(n: &str) -> ProfileRef {
    ProfileRef::Named(n.into())
}

fn aplicar<S: DriverStore>(e: &mut Engine<S>, jogos: &[JogoEntrada]) {
    let d = e.planejar(jogos).unwrap();
    let r = e.aplicar(&d, true).unwrap();
    assert!(r.falhas.is_empty() && r.erros.is_empty(), "{r:?}");
}

fn com_limite(e: &Engine<impl DriverStore>, limite: Option<u32>) -> Preferences {
    let mut p = e.estado().preferencias.clone();
    p.limite_fps = limite;
    p
}

// ── P06 ───────────────────────────────────────────────────────────────────

/// Ajuste que o app nunca gravou fica, no global e em perfil criado pelo app.
#[test]
fn p06_ajuste_nunca_gravado_pelo_app_fica() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &jogos());
    let alheia = e
        .regras()
        .catalogo
        .ids_permitidos()
        .into_iter()
        .find(|id| e.estado().esperado.iter().all(|x| x.id != *id))
        .expect("setting do catálogo fora do plano");
    d.mudar_pelo_usuario(&BASE, alheia, 1);
    d.mudar_pelo_usuario(&nomeado("Novo"), alheia, 1);

    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&alheia), Some(&1));
    assert_eq!(d.proprias(&nomeado("Novo")).get(&alheia), Some(&1));
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    assert_eq!(d.valor(&nomeado("Jogo"), PRESET), None);
}

/// Mudança manual depois do app (travada, ou deriva ainda não tratada) fica,
/// inclusive no perfil criado pelo app, e religar não a sobrescreve.
#[test]
fn p06_escolha_da_pessoa_travada_ou_ainda_nao_tratada_fica() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &jogos());
    d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let deriva = e.verificar_deriva().unwrap();
    e.tratar_deriva(&deriva, true).unwrap();
    d.mudar_pelo_usuario(&nomeado("Novo"), PRESET, 3); // não tratada

    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
    assert_eq!(d.proprias(&nomeado("Novo")).get(&PRESET), Some(&3));
    assert!(e.estado().travada(&Alvo::Global, "vsync"));
    aplicar(&mut e, &jogos());
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
    assert_eq!(d.proprias(&nomeado("Novo")).get(&PRESET), Some(&3));
}

/// Volta o valor que a pessoa tinha depois do snapshot e antes da gestão.
#[test]
fn p06_volta_ao_valor_de_antes_do_app_e_nao_ao_do_snapshot() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &[]);
    d.mudar_pelo_usuario(&BASE, LIMITE, 90);
    for v in [141, 120] {
        e.definir_preferencias(com_limite(&e, Some(v))).unwrap();
        aplicar(&mut e, &[]);
    }
    assert_eq!(d.valor(&BASE, LIMITE), Some(120));
    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&LIMITE), Some(&90));
}

/// Valor da pessoa que já era o do plano (adotado, nunca gravado) fica.
#[test]
fn p06_adotado_como_conforme_nao_e_revertido() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &[]);
    d.mudar_pelo_usuario(&BASE, LIMITE, 141);
    e.definir_preferencias(com_limite(&e, Some(141))).unwrap();
    aplicar(&mut e, &jogos());
    assert!(
        e.estado().esperado.iter().any(|x| x.id == LIMITE),
        "adotado"
    );
    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&LIMITE), Some(&141));
}

/// Reaplicar depois de um reset não troca o original guardado.
#[test]
fn p06_original_sobrevive_ao_reset_e_a_reaplicacao() {
    let d = driver();
    d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &jogos());
    d.mudar_versao(62210);
    d.resetar_settings();
    let deriva = e.verificar_deriva().unwrap();
    e.tratar_deriva(&deriva, true).unwrap();
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
}

// ── P03 ───────────────────────────────────────────────────────────────────

/// Exe em outro perfil e perfil apagado: nada é recriado e o resto volta.
#[test]
fn p03_exe_movido_e_perfil_apagado_nao_impedem_o_resto() {
    let d = driver();
    d.adicionar_perfil_predefinido("Outro", &["outro.exe"], &[]);
    d.adicionar_perfil_predefinido("Destino", &[], &[]);
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    let mut todos = jogos();
    todos.push(jogo("Outro", "outro.exe"));
    aplicar(&mut e, &todos);
    d.mover_exe(EXE, "Destino");
    d.apagar_perfil("Outro");
    d.apagar_perfil("Novo");
    e.restaurar(true).unwrap();
    assert_eq!(d.perfis(), ["Jogo", "Destino"], "nada recriado");
    assert_eq!(d.apps("Destino"), [EXE]);
    assert_eq!(d.valor(&nomeado("Jogo"), PRESET), None);
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
}

/// Erro em um perfil: os demais voltam; o que falhou continua registrado e
/// volta na tentativa seguinte.
#[test]
fn p03_erro_em_um_perfil_nao_impede_os_demais() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &jogos());
    d.falhar_perfil(Some("Jogo"));
    let _ = e.restaurar(true);
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    d.falhar_perfil(None);
    assert_eq!(d.valor(&nomeado("Jogo"), PRESET), Some(5));
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&nomeado("Jogo"), PRESET), None);
}

/// Falha ao salvar ou ao reler: nada é dado como desfeito, o registro fica e
/// a tentativa seguinte conclui.
#[test]
fn p03_falha_ao_salvar_ou_reler_nao_da_nada_como_desfeito() {
    for reler in [false, true] {
        let d = driver();
        let mut e = comum::motor(d.clone(), Armazem::em_memoria());
        aplicar(&mut e, &jogos());
        let entradas = e.armazem().proveniencia().entradas.len();
        if reler {
            d.falhar_recarga(true);
        } else {
            d.falhar_salvar(true);
        }
        let r = e.restaurar(true).unwrap().unwrap();
        assert_eq!(r.desfeitas, 0);
        assert_eq!(r.falhas.len(), r.ops.len());
        assert_eq!(r.aplicada, reler);
        assert_eq!(e.armazem().proveniencia().entradas.len(), entradas);
        assert!(e.estado().esperado.iter().any(|x| x.id == VSYNC));
        let historico = e.estado().historico.len();
        if !reler {
            assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_OFF));
        }

        d.falhar_recarga(false);
        d.falhar_salvar(false);
        let r = e.restaurar(true).unwrap().unwrap();
        assert!(r.falhas.is_empty(), "{r:?}");
        assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
        assert!(e.armazem().proveniencia().entradas.is_empty());
        assert!(e.estado().esperado.is_empty() && e.estado().travadas.is_empty());
        assert!(e.estado().historico.len() >= historico);
    }
}

/// Uma setting com erro (aqui no próprio global) não impede as outras, e o
/// resultado diz quantas e por quê.
#[test]
fn p03_resultado_conta_o_que_voltou_e_o_que_falhou() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &jogos());
    d.falhar_gravacao_de(&[VSYNC]);
    let r = e.restaurar(true).unwrap().unwrap();
    assert!(r.aplicada);
    assert_eq!(r.desfeitas, r.ops.len() - 1);
    assert_eq!(r.falhas.len(), 1);
    assert_eq!(r.falhas[0].id, Some(VSYNC));
    assert!(r.falhas[0].motivo.contains("falha simulada"));
    let prov = e.armazem().proveniencia();
    assert_eq!(prov.entradas.len(), 1, "só a que falhou continua");
    let vigiadas: Vec<u32> = e.estado().esperado.iter().map(|x| x.id).collect();
    assert_eq!(vigiadas, [VSYNC]);
}

/// Aplicação que falha antes de o driver salvar não deixa intenção registrada.
#[test]
fn aplicacao_com_erro_antes_de_salvar_nao_deixa_intencao() {
    let d = driver();
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    let diff = e.planejar(&jogos()).unwrap();
    d.falhar_gravacao_de(&[VSYNC]);
    assert!(e.aplicar(&diff, true).is_err());
    assert!(e.armazem().proveniencia().entradas.is_empty());
}

/// Valor do app igual ao predefinido da NVIDIA: o da pessoa volta.
#[test]
fn valor_do_app_igual_ao_predefinido_volta_ao_da_pessoa() {
    let d = driver();
    d.adicionar_perfil_predefinido("Pre", &["pre.exe"], &[(PRESET, 5)]);
    d.mudar_pelo_usuario(&nomeado("Pre"), PRESET, 3);
    let mut e = comum::motor(d.clone(), Armazem::em_memoria());
    aplicar(&mut e, &[jogo("Pre", "pre.exe")]);
    assert_eq!(d.valor(&nomeado("Pre"), PRESET), Some(5));
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&nomeado("Pre"), PRESET), Some(3));
}

// ── P09 ───────────────────────────────────────────────────────────────────

/// Driver que "cai" logo depois de o DRS salvar, antes do estado.
struct Queda(DriverFalso);

impl DriverStore for Queda {
    fn versao_driver(&self) -> Result<DriverVersion> {
        self.0.versao_driver()
    }
    fn gpus(&self) -> Result<Vec<GpuInfo>> {
        self.0.gpus()
    }
    fn perfil_do_exe(&self, exe: &str) -> Result<Option<PerfilEncontrado>> {
        self.0.perfil_do_exe(exe)
    }
    fn perfil_existe(&self, nome: &str) -> Result<bool> {
        self.0.perfil_existe(nome)
    }
    fn criar_perfil(&mut self, nome: &str) -> Result<()> {
        self.0.criar_perfil(nome)
    }
    fn criar_aplicacao(&mut self, perfil: &str, exe: &str) -> Result<()> {
        self.0.criar_aplicacao(perfil, exe)
    }
    fn ler_setting(&self, p: &ProfileRef, id: u32) -> Result<Option<Setting>> {
        self.0.ler_setting(p, id)
    }
    fn gravar_setting(&mut self, p: &ProfileRef, id: u32, v: &SettingValue) -> Result<()> {
        self.0.gravar_setting(p, id, v)
    }
    fn remover_setting(&mut self, p: &ProfileRef, id: u32, pv: bool) -> Result<()> {
        self.0.remover_setting(p, id, pv)
    }
    fn settings_do_perfil(&self, p: &ProfileRef) -> Result<Vec<Setting>> {
        self.0.settings_do_perfil(p)
    }
    fn capturar(&self, e: &[&str]) -> Result<Snapshot> {
        self.0.capturar(e)
    }
    fn salvar(&mut self) -> Result<()> {
        self.0.salvar()?;
        panic!("queda simulada");
    }
}

/// Roda `f` num motor que cai ao salvar o DRS.
fn cair(d: &DriverFalso, dir: &Path, f: impl FnOnce(&mut Engine<Queda>)) {
    let mut e = comum::motor(Queda(d.clone()), Armazem::abrir(dir).unwrap());
    let r = catch_unwind(AssertUnwindSafe(|| f(&mut e)));
    assert!(r.is_err(), "deveria ter caído ao salvar");
}

#[test]
fn p09_queda_na_primeira_aplicacao_nao_esquece_o_que_mudou() {
    let dir = dir_teste("queda1");
    let d = driver();
    d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    cair(&d, &dir, |e| {
        let diff = e.planejar(&jogos()).unwrap();
        let _ = e.aplicar(&diff, true);
    });
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_OFF), "o DRS foi salvo");
    // Em outra instalação o snapshot pode não cobrir: só o registro vale.
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(e.estado().criado_pelo_app("Novo"));
    aplicar(&mut e, &jogos());
    // Próxima mudança: o "antes" não pode ser o valor do próprio app.
    e.definir_preferencias(com_limite(&e, Some(141))).unwrap();
    aplicar(&mut e, &jogos());
    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Valor de depois do snapshot: só o registro sabe o original.
#[test]
fn p09_queda_nao_transforma_valor_do_app_em_original() {
    let dir = dir_teste("queda4");
    let d = driver();
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        aplicar(&mut e, &[]);
        d.mudar_pelo_usuario(&BASE, LIMITE, 90);
        e.definir_preferencias(com_limite(&e, Some(141))).unwrap();
    }
    cair(&d, &dir, |e| {
        let diff = e.planejar(&[]).unwrap();
        let _ = e.aplicar(&diff, true);
    });
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert_eq!(d.valor(&BASE, LIMITE), Some(141));
    aplicar(&mut e, &jogos());
    e.definir_preferencias(com_limite(&e, None)).unwrap();
    aplicar(&mut e, &jogos());
    assert_eq!(d.proprias(&BASE).get(&LIMITE), Some(&90), "saiu do plano");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn p09_queda_numa_troca_de_valor_nao_vira_escolha_da_pessoa() {
    let dir = dir_teste("queda2");
    let d = driver();
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        e.definir_preferencias(com_limite(&e, Some(141))).unwrap();
        aplicar(&mut e, &[]);
        e.definir_preferencias(com_limite(&e, Some(120))).unwrap();
    }
    cair(&d, &dir, |e| {
        let diff = e.planejar(&[]).unwrap();
        let _ = e.aplicar(&diff, true);
    });
    assert_eq!(d.valor(&BASE, LIMITE), Some(120));
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    let deriva = e.verificar_deriva().unwrap();
    e.tratar_deriva(&deriva, true).unwrap();
    assert!(
        !e.estado().travada(&Alvo::Global, "limite_fps"),
        "o valor é do app"
    );
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&BASE, LIMITE), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Queda ao reverter o que saiu do plano e ao restaurar: na volta, o original
/// não é confundido com escolha da pessoa.
#[test]
fn p09_queda_ao_voltar_ao_original() {
    let dir = dir_teste("queda3");
    let d = driver();
    d.mudar_pelo_usuario(&BASE, LIMITE, 60);
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        e.definir_preferencias(com_limite(&e, Some(141))).unwrap();
        aplicar(&mut e, &[]);
        e.definir_preferencias(com_limite(&e, None)).unwrap();
    }
    cair(&d, &dir, |e| {
        let diff = e.planejar(&[]).unwrap();
        let _ = e.aplicar(&diff, true);
    });
    assert_eq!(d.valor(&BASE, LIMITE), Some(60));
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    let deriva = e.verificar_deriva().unwrap();
    e.tratar_deriva(&deriva, true).unwrap();
    assert!(!e.estado().travada(&Alvo::Global, "limite_fps"));
    drop(e);

    cair(&d, &dir, |e| {
        let _ = e.restaurar(true);
    });
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    assert_eq!(d.valor(&BASE, LIMITE), Some(60));
    assert!(e.estado().travadas.is_empty());
    assert!(e.estado().esperado.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

// ── Migração e proveniência desconhecida ──────────────────────────────────

/// Instalação de antes do registro: estado e snapshot, sem `proveniencia.json`.
fn instalacao_antiga(
    nome: &str,
    d: &DriverFalso,
    f: impl FnOnce(&mut serde_json::Value),
) -> PathBuf {
    let dir = dir_teste(nome);
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        aplicar(&mut e, &jogos());
    }
    let _ = std::fs::remove_file(dir.join("proveniencia.json"));
    let caminho = dir.join("estado.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&caminho).unwrap()).unwrap();
    f(&mut v);
    std::fs::write(&caminho, v.to_string()).unwrap();
    dir
}

fn desconhecida(e: &Engine<DriverFalso>) -> bool {
    e.avisos()
        .iter()
        .any(|a| a.codigo.como_str() == "proveniencia_desconhecida")
}

#[test]
fn migracao_semeia_do_estado_e_nao_grava_nada() {
    let d = driver();
    d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let dir = instalacao_antiga("migra", &d, |_| {});
    let antes = (d.gravacoes(), d.salvamentos());
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(!dir.join("proveniencia.json").exists());
    assert!(!desconhecida(&e), "{:?}", e.avisos());
    assert!(e.planejar(&jogos()).unwrap().vazio());
    assert_eq!((d.gravacoes(), d.salvamentos()), antes);
    d.mudar_pelo_usuario(&nomeado("Jogo"), ENERGIA, 1); // nunca gravada

    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
    assert_eq!(d.valor(&nomeado("Jogo"), PRESET), None);
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    assert_eq!(d.proprias(&nomeado("Jogo")).get(&ENERGIA), Some(&1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// P09 já ocorrido: "antes" igual ao valor do app; vale o snapshot. E sem
/// `antes_da_gestao` (estado antigo) também.
#[test]
fn migracao_com_antes_igual_ao_do_app_ou_ausente_usa_o_snapshot() {
    for (nome, antes) in [
        (
            "igual",
            serde_json::json!({"tipo": "Valor", "valor": VSYNC_OFF}),
        ),
        ("ausente", serde_json::Value::Null),
    ] {
        let d = driver();
        d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
        let dir = instalacao_antiga(nome, &d, |v| {
            for e in v["esperado"].as_array_mut().unwrap() {
                if e["id"] == VSYNC {
                    e["antes_da_gestao"] = antes.clone();
                }
            }
        });
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        e.restaurar(true).unwrap();
        assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON), "{nome}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Saiu do esperado com o próprio valor do app: continua do app (histórico).
#[test]
fn migracao_semeia_do_historico_o_que_saiu_do_esperado() {
    let d = driver();
    let dir = instalacao_antiga("historico", &d, |v| {
        v["esperado"]
            .as_array_mut()
            .unwrap()
            .retain(|e| e["id"] != VSYNC);
    });
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Estado e registro perdidos: restaura pelo snapshot, com aviso; depois de
/// restaurar tudo, a proveniência volta a ser conhecida.
#[test]
fn proveniencia_desconhecida_cai_no_snapshot_com_aviso() {
    let d = driver();
    let dir = instalacao_antiga("perdida", &d, |_| {});
    std::fs::remove_file(dir.join("estado.json")).unwrap();
    let _ = std::fs::remove_file(dir.join("estado.anterior.json"));
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(desconhecida(&e), "{:?}", e.avisos());
    d.mudar_pelo_usuario(&BASE, LIMITE, 77);
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    assert_eq!(d.valor(&BASE, LIMITE), None, "pelo snapshot");
    let e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(!desconhecida(&e), "conhecida depois de restaurar tudo");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn quarentena_deixa_a_proveniencia_desconhecida() {
    let dir = dir_teste("quarentena");
    Armazem::marcar_snapshot_perdido(&dir, "quarentena em X").unwrap();
    let a = Armazem::abrir(&dir).unwrap();
    let codigos: Vec<_> = a.avisos().iter().map(|x| x.codigo).collect();
    assert!(codigos.contains(&CodigoAviso::SnapshotOriginalPerdido));
    assert!(
        codigos
            .iter()
            .any(|c| c.como_str() == "proveniencia_desconhecida")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Registro ilegível: guardado à parte, semeado de novo e dado como incompleto.
#[test]
fn registro_corrompido_fica_desconhecido_sem_perder_os_originais() {
    let dir = dir_teste("corrompido");
    let d = driver();
    d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        aplicar(&mut e, &jogos());
    }
    std::fs::write(dir.join("proveniencia.json"), b"{ lixo").unwrap();
    assert!(Armazem::abrir_somente_leitura(&dir).is_ok());
    assert_eq!(
        std::fs::read(dir.join("proveniencia.json")).unwrap(),
        b"{ lixo",
        "somente leitura não mexe"
    );
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(desconhecida(&e));
    e.restaurar(true).unwrap();
    assert_eq!(d.proprias(&BASE).get(&VSYNC), Some(&VSYNC_ON));
    assert_eq!(d.valor(&nomeado("Novo"), PRESET), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Estado perdido com o registro de originais intacto: continua exato.
#[test]
fn estado_perdido_com_registro_intacto_continua_exato() {
    let dir = dir_teste("registro");
    let d = driver();
    {
        let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
        aplicar(&mut e, &jogos());
    }
    std::fs::write(dir.join("estado.json"), b"lixo").unwrap();
    let _ = std::fs::remove_file(dir.join("estado.anterior.json"));
    d.mudar_pelo_usuario(&BASE, LIMITE, 77);
    let mut e = comum::motor(d.clone(), Armazem::abrir(&dir).unwrap());
    assert!(!desconhecida(&e));
    e.restaurar(true).unwrap();
    assert_eq!(d.valor(&BASE, VSYNC), Some(VSYNC_APP));
    assert_eq!(d.valor(&BASE, LIMITE), Some(77));
    let _ = std::fs::remove_dir_all(&dir);
}
