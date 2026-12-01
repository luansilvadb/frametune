//! Proveniência, "Desfazer tudo" e pausa por reset sob quedas e falhas do
//! driver e do disco: casos dirigidos e sequências aleatórias com oráculo.
//!
//! O oráculo sabe o que a pessoa pôs em cada ajuste. Exige que o app nunca
//! sobrescreva uma escolha dela nem que o Desfazer deixe um valor que não seja
//! dela (ou o padrão, depois de um reset). Só o que nenhuma leitura do driver
//! distingue fica de fora, por construção (ver `nao_vista` e `reposto`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

use nvt_drs::{
    DriverVersion, Error, GpuInfo, ProfileRef, Result, Setting, SettingValue, Snapshot, Status,
};
use nvt_engine::{
    DriverFalso, DriverStore, JogoEntrada, PerfilEncontrado, Portao, ProcessosFalsos, ValorOriginal,
};
use nvt_ipc::{MotivoPausa, Requisicao, Resposta};

use crate::nucleo::{Config, EstadoServico, Nucleo};
use crate::teste_util::DirTemp;

const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;
const PRESET: u32 = 0x10E4_1DF3;
const LIMITE: u32 = 0x1083_5002;
const ENERGIA: u32 = 0x1057_EB71;
const BASE: ProfileRef = ProfileRef::Base;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Modo {
    Ok,
    Erro,
    CaiAntes,
    CaiDepois,
    AppErro,
    CapturaErro,
}

#[derive(Clone)]
struct F(DriverFalso, Rc<Cell<Modo>>);
fn erro() -> Error {
    Error::Nvapi {
        function: "x",
        status: Status::Error,
        message: "falha".into(),
    }
}
impl DriverStore for F {
    fn versao_driver(&self) -> Result<DriverVersion> {
        self.0.versao_driver()
    }
    fn gpus(&self) -> Result<Vec<GpuInfo>> {
        self.0.gpus()
    }
    fn perfil_do_exe(&self, e: &str) -> Result<Option<PerfilEncontrado>> {
        self.0.perfil_do_exe(e)
    }
    fn perfil_existe(&self, n: &str) -> Result<bool> {
        self.0.perfil_existe(n)
    }
    fn criar_perfil(&mut self, n: &str) -> Result<()> {
        self.0.criar_perfil(n)
    }
    fn criar_aplicacao(&mut self, p: &str, e: &str) -> Result<()> {
        if self.1.get() == Modo::AppErro {
            return Err(erro());
        }
        self.0.criar_aplicacao(p, e)
    }
    fn ler_setting(&self, p: &ProfileRef, id: u32) -> Result<Option<Setting>> {
        self.0.ler_setting(p, id)
    }
    fn gravar_setting(&mut self, p: &ProfileRef, id: u32, v: &SettingValue) -> Result<()> {
        self.0.gravar_setting(p, id, v)
    }
    fn remover_setting(&mut self, p: &ProfileRef, id: u32, b: bool) -> Result<()> {
        self.0.remover_setting(p, id, b)
    }
    fn settings_do_perfil(&self, p: &ProfileRef) -> Result<Vec<Setting>> {
        self.0.settings_do_perfil(p)
    }
    fn capturar(&self, e: &[&str]) -> Result<Snapshot> {
        if self.1.get() == Modo::CapturaErro && e.contains(&"novo.exe") {
            return Err(erro());
        }
        self.0.capturar(e)
    }
    fn salvar(&mut self) -> Result<()> {
        match self.1.get() {
            Modo::Ok | Modo::AppErro | Modo::CapturaErro => self.0.salvar(),
            Modo::Erro => {
                self.0.falhar_salvar(true);
                let r = self.0.salvar();
                self.0.falhar_salvar(false);
                r
            }
            Modo::CaiAntes => {
                self.0.falhar_salvar(true);
                let _ = self.0.salvar();
                self.0.falhar_salvar(false);
                std::panic::resume_unwind(Box::new("queda"))
            }
            Modo::CaiDepois => {
                self.0.salvar().unwrap();
                std::panic::resume_unwind(Box::new("queda"))
            }
        }
    }
    fn recarregar(&mut self) -> Result<()> {
        self.0.recarregar()
    }
}

struct C {
    d: DriverFalso,
    m: Rc<Cell<Modo>>,
    dir: DirTemp,
    t: Instant,
    jogos: Rc<RefCell<Vec<JogoEntrada>>>,
    aberto: bool,
}
fn j(n: &str, e: &str) -> JogoEntrada {
    let mut x = JogoEntrada::new(n, e);
    x.api = nvt_core::Api::Dx12;
    x.dlss = Some(nvt_core::Versao::new(310, 6, 0, 0));
    x
}
fn c() -> C {
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    d.definir_padrao(0x0019_8FFF, 1);
    d.adicionar_perfil_predefinido("Jogo", &["jogo.exe"], &[]);
    C {
        d,
        m: Rc::new(Cell::new(Modo::Ok)),
        dir: DirTemp::novo("refuta"),
        t: Instant::now(),
        jogos: Rc::new(RefCell::new(vec![
            j("Jogo", "jogo.exe"),
            j("Novo", "novo.exe"),
        ])),
        aberto: false,
    }
}
impl C {
    fn n<'a>(&self) -> Nucleo<'a, F> {
        let (d, m, js) = (self.d.clone(), self.m.clone(), self.jogos.clone());
        let p = if self.aberto {
            ProcessosFalsos::com_nomes(&["cs2.exe"])
        } else {
            ProcessosFalsos::default()
        };
        Nucleo::novo_com_portao(
            // sessão nova descarta o que não foi salvo
            Box::new(move || {
                d.falhar_salvar(true);
                let _ = d.clone().salvar();
                d.falhar_salvar(false);
                Ok(F(d.clone(), m.clone()))
            }),
            Box::new(move || js.borrow().clone()),
            Box::new(|| None),
            Some(self.dir.0.clone()),
            Config::default(),
            self.t,
            Portao::new(p),
        )
        .unwrap()
    }
    fn ini<'a>(&self) -> Nucleo<'a, F> {
        let mut n = self.n();
        n.iniciar(self.t);
        n
    }
    fn lim(&self) -> Option<u32> {
        self.d.proprias(&BASE).get(&LIMITE).copied()
    }
    fn vs(&self) -> Option<u32> {
        self.d.proprias(&BASE).get(&VSYNC).copied()
    }
}
fn seg(n: u64) -> Duration {
    Duration::from_secs(n)
}
fn prefs(l: Option<u32>) -> Requisicao {
    Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::Desligado,
        qualidade: nvt_ipc::Qualidade::Equilibrado,
        limite_fps: l,
    }
}
fn cair(c: &C, m: Modo, f: impl FnOnce(&mut Nucleo<'_, F>)) {
    let mut n = c.n();
    c.m.set(m);
    assert!(catch_unwind(AssertUnwindSafe(|| f(&mut n))).is_err());
    c.m.set(Modo::Ok);
}

// A: queda pós-salvar na 1ª aplicação; depois escolha da pessoa / reset externo
#[test]
fn queda_depois_de_salvar_nao_sobrescreve_a_pessoa() {
    let c = c();
    cair(&c, Modo::CaiDepois, |n| n.iniciar(c.t));
    let mut n = c.ini();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(c.vs(), Some(VSYNC_ON), "escolha da pessoa sobrescrita");
}
#[test]
fn queda_depois_de_salvar_e_reset_externo_pausa() {
    let c = c();
    cair(&c, Modo::CaiDepois, |n| n.iniciar(c.t));
    let mut n = c.ini();
    c.d.resetar_settings();
    let g = c.d.gravacoes();
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(c.d.gravacoes(), g, "reset externo regravado");
    assert!(n.servico().autonomia_pausada);
}
#[test]
fn estado_perdido_e_reconstituido_da_proveniencia() {
    let c = c();
    drop(c.ini());
    for f in ["estado.json", "estado.anterior.json"] {
        let _ = std::fs::remove_file(c.dir.0.join(f));
    }
    let mut n = c.ini();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(c.vs(), Some(VSYNC_ON), "sobrescrita");
}
#[test]
fn queda_na_troca_respeita_a_volta_ao_valor_antigo() {
    let c = c();
    {
        let mut n = c.ini();
        n.tratar(prefs(Some(141)), c.t);
    }
    cair(&c, Modo::CaiDepois, |n| {
        n.varrer(c.t);
        n.tratar(prefs(Some(120)), c.t);
    });
    let mut n = c.ini();
    for k in 1..5 {
        n.ciclo(c.t + seg(60 * k), "t");
    }
    assert_eq!(c.lim(), Some(120));
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 141);
    n.ciclo(c.t + seg(600), "t");
    assert_eq!(c.lim(), Some(141), "sobrescrita");
}
#[test]
fn disco_com_erro_na_reaplicacao_nao_sobrescreve_a_pessoa() {
    let c = c();
    let mut n = c.ini();
    n.tratar(prefs(Some(120)), c.t);
    let bl = c.dir.0.join("estado.anterior.json.tmp");
    std::fs::create_dir(&bl).unwrap();
    c.d.resetar_settings();
    c.d.mudar_versao(70000);
    n.ciclo(c.t + seg(60), "t");
    std::fs::remove_dir(&bl).unwrap();
    n.ciclo(c.t + seg(120), "t");
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);
    n.ciclo(c.t + seg(180), "t");
    assert_eq!(c.lim(), Some(77));
}
#[test]
fn disco_com_erro_depois_do_driver_salvar_nao_sobrescreve_a_pessoa() {
    let c = c();
    c.jogos.borrow_mut().truncate(1);
    let mut n = c.n();
    let b = c.dir.0.join("estado.json.tmp");
    std::fs::create_dir_all(&b).unwrap();
    n.iniciar(c.t);
    std::fs::remove_dir(&b).unwrap();
    assert_eq!(c.vs(), Some(VSYNC_OFF));
    n.ciclo(c.t + seg(60), "t");
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    n.ciclo(c.t + seg(120), "t");
    assert_eq!(c.vs(), Some(VSYNC_ON), "sobrescrita");
}
// B: revertendo preso
#[test]
fn desfazer_falho_e_religar_respeita_a_volta_ao_original() {
    let c = c();
    let mut n = c.ini();
    n.tratar(prefs(Some(141)), c.t);
    c.m.set(Modo::Erro);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    n.tick(c.t + seg(15));
    n.tick(c.t + seg(30));
    c.m.set(Modo::Ok);
    let r = n.tratar(Requisicao::AplicarAgora, c.t + seg(40));
    assert!(matches!(r, Resposta::Plano(_)), "{r:?}");
    println!(
        "b1 revertendo={}",
        n.engine()
            .armazem()
            .proveniencia()
            .entradas
            .iter()
            .filter(|e| e.revertendo)
            .count()
    );
    c.d.remover_pelo_usuario(&BASE, LIMITE);
    n.ciclo(c.t + seg(100), "t");
    assert_eq!(c.lim(), None, "pessoa removeu e o app regravou");
}
#[test]
fn desfazer_falho_religar_e_reset_externo_pausa() {
    let c = c();
    let mut n = c.ini();
    c.m.set(Modo::Erro);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    n.tick(c.t + seg(15));
    n.tick(c.t + seg(30));
    c.m.set(Modo::Ok);
    n.tratar(Requisicao::AplicarAgora, c.t + seg(40));
    c.d.resetar_settings();
    let g = c.d.gravacoes();
    n.ciclo(c.t + seg(100), "t");
    assert_eq!(c.d.gravacoes(), g, "reset externo regravado sem perguntar");
}
#[test]
fn saida_do_plano_falha_e_volta_respeita_a_pessoa() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 60);
    let mut n = c.ini();
    n.tratar(prefs(Some(141)), c.t);
    c.m.set(Modo::Erro);
    n.tratar(prefs(None), c.t);
    c.m.set(Modo::Ok);
    n.tratar(prefs(Some(141)), c.t);
    n.ciclo(c.t + seg(60), "t");
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 60);
    n.ciclo(c.t + seg(100), "t");
    assert_eq!(c.lim(), Some(60), "sobrescrita");
}
// C: original velho ressuscitado
#[test]
fn desfazer_depois_de_assumido_nao_traz_o_original_velho() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let mut n = c.ini();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "t");
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(61));
    assert_eq!(c.vs(), None, "1o Desfazer mantém o padrão");
    n.tratar(Requisicao::AplicarAgora, c.t + seg(62));
    assert_eq!(c.vs(), Some(VSYNC_OFF));
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(63));
    assert_eq!(c.vs(), None, "2o Desfazer ressuscitou valor anterior");
}
#[test]
fn destravar_e_desfazer_nao_traz_o_original_velho() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let mut n = c.ini();
    c.d.remover_pelo_usuario(&BASE, VSYNC);
    n.ciclo(c.t + seg(60), "t");
    n.tratar(
        Requisicao::DestravarSetting {
            perfil: "global".into(),
            setting: "vsync".into(),
        },
        c.t + seg(61),
    );
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(63));
    assert_eq!(c.vs(), None);
}
// D: pausa
#[test]
fn reset_com_versao_nova_vista_depois_retoma() {
    let c = c();
    let mut n = c.ini();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "drs mudou antes da versão");
    assert!(n.servico().autonomia_pausada);
    c.d.mudar_versao(62210);
    n.ciclo(c.t + seg(120), "t");
    drop(n);
    let n = c.ini();
    assert!(
        !n.servico().autonomia_pausada,
        "driver novo e continua pausado"
    );
}
#[test]
fn reset_transitorio_retoma_sem_gravar() {
    let c = c();
    let mut n = c.ini();
    let ps = [
        BASE,
        ProfileRef::Named("Jogo".into()),
        ProfileRef::Named("Novo".into()),
    ];
    let g: Vec<_> = ps.iter().map(|p| c.d.proprias(p)).collect();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "t");
    for (p, g) in ps.iter().zip(g) {
        for (i, v) in g {
            c.d.mudar_pelo_usuario(p, i, v);
        }
    }
    for k in 2..5 {
        n.ciclo(c.t + seg(60 * k), "t");
    }
    assert!(
        !n.servico().autonomia_pausada,
        "nada divergente e continua pausado"
    );
}
#[test]
fn preferencia_nao_cancela_o_aplicar_agora_adiado() {
    let mut c = c();
    drop(c.ini());
    c.d.resetar_settings();
    c.aberto = true;
    let mut n = c.ini();
    assert!(n.servico().autonomia_pausada);
    n.tratar(Requisicao::AplicarAgora, c.t);
    assert!(!n.servico().autonomia_pausada);
    n.tratar(prefs(Some(120)), c.t);
    assert!(
        !n.servico().autonomia_pausada,
        "preferência cancelou o Aplicar agora adiado"
    );
}
#[test]
fn perfil_de_jogo_apagado_nao_pausa() {
    let c = c();
    let mut n = c.ini();
    c.d.apagar_perfil("Novo");
    n.ciclo(c.t + seg(60), "t");
    println!(
        "d5 travadas={} pausada={} perfis={:?}",
        n.engine().estado().travadas.len(),
        n.servico().autonomia_pausada,
        c.d.perfis()
    );
    assert!(!n.servico().autonomia_pausada);
}
#[test]
fn trocas_de_preferencia_nao_pausam_nem_travam() {
    let c = c();
    let mut n = c.ini();
    for k in 0..12u64 {
        let q = [
            nvt_ipc::Qualidade::Desempenho,
            nvt_ipc::Qualidade::Qualidade,
            nvt_ipc::Qualidade::Equilibrado,
        ][k as usize % 3];
        let s = [nvt_ipc::Sincronismo::GSync, nvt_ipc::Sincronismo::Desligado][k as usize % 2];
        n.tratar(
            Requisicao::DefinirPreferencias {
                sincronismo: s,
                qualidade: q,
                limite_fps: [None, Some(141)][k as usize % 2],
            },
            c.t + seg(k),
        );
        n.ciclo(c.t + seg(k), "t");
        assert!(!n.servico().autonomia_pausada);
        assert!(n.engine().estado().travadas.is_empty());
    }
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert!(foto(&c.d).is_empty());
    assert!(n.engine().armazem().proveniencia().entradas.is_empty());
}
// E: servico.json
#[test]
fn servico_json_corrompido_nao_esquece_o_desfazer() {
    let c = c();
    let mut n = c.ini();
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    std::fs::write(c.dir.0.join("servico.json"), b"{").unwrap();
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(c.vs(), None, "regravou após Desfazer");
}
#[test]
fn servico_json_corrompido_nao_esquece_a_restauracao() {
    let c = c();
    let mut n = c.ini();
    c.d.falhar_gravacao_de(&[PRESET]);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    std::fs::write(c.dir.0.join("servico.json"), b"{").unwrap();
    drop(n);
    let n = c.ini();
    assert!(n.pendente().is_some(), "pendência esquecida");
}
// G: perfis órfãos e captura
// H: dupla perda
#[test]
fn so_a_copia_atrasada_deixa_a_proveniencia_desconhecida() {
    let c = c();
    {
        let mut n = c.ini();
        n.tratar(prefs(Some(141)), c.t);
    }
    for f in ["estado.json", "proveniencia.json"] {
        std::fs::remove_file(c.dir.0.join(f)).unwrap();
    }
    let mut n = c.n();
    println!(
        "h1 desconhecida={}",
        n.engine().armazem().proveniencia().desconhecida
    );
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!((c.vs(), c.lim()), (None, None), "valor do app ficou");
}
#[test]
fn estado_corrompido_sem_registro_deixa_a_proveniencia_desconhecida() {
    let c = c();
    drop(c.ini());
    std::fs::write(c.dir.0.join("estado.json"), "x").unwrap();
    std::fs::remove_file(c.dir.0.join("proveniencia.json")).unwrap();
    let mut n = c.n();
    println!(
        "h2 desconhecida={} esperado={}",
        n.engine().armazem().proveniencia().desconhecida,
        n.engine().estado().esperado.len()
    );
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(c.vs(), None, "valor do app ficou");
}
#[test]
fn travada_com_o_valor_do_app_e_desfeita() {
    let c = c();
    let mut n = c.ini();
    n.tratar(
        Requisicao::TravarSetting {
            perfil: "global".into(),
            setting: "vsync".into(),
        },
        c.t,
    );
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    n.tratar(Requisicao::AplicarAgora, c.t);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(c.vs(), None);
}
#[test]
fn perfil_apagado_e_recriado_comeca_sem_original() {
    let c = c();
    let nv = ProfileRef::Named("Jogo".into());
    c.d.mudar_pelo_usuario(&nv, PRESET, 3);
    let mut n = c.ini();
    c.d.apagar_perfil("Jogo");
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    c.d.adicionar_perfil_predefinido("Jogo", &["jogo.exe"], &[]);
    n.tratar(Requisicao::AplicarAgora, c.t + seg(1));
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(2));
    assert_eq!(c.d.proprias(&nv).get(&PRESET), None);
}

// ── Aleatório ─────────────────────────────────────────────────────────────
struct Rng(u64);
impl Rng {
    fn n(&mut self, m: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % m
    }
}

type K = (String, u32);
fn refp(p: &str) -> ProfileRef {
    if p.is_empty() {
        BASE
    } else {
        ProfileRef::Named(p.into())
    }
}
fn foto(d: &DriverFalso) -> BTreeMap<K, u32> {
    let mut m = BTreeMap::new();
    for p in ["", "Jogo", "Novo"] {
        for (i, v) in d.proprias(&refp(p)) {
            m.insert((p.to_owned(), i), v);
        }
    }
    m
}
const TMPS: [&str; 4] = [
    "estado.json.tmp",
    "estado.anterior.json.tmp",
    "perfis-criados.json.tmp",
    "proveniencia.json.tmp",
];

fn rodar(semente: u64, passos: usize, falhas: bool) -> std::result::Result<u32, String> {
    let mut c = c();
    let mut r = Rng(semente.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut ok: BTreeMap<K, Vec<Option<u32>>> = BTreeMap::new();
    let mut dono: BTreeMap<K, u32> = BTreeMap::new();
    let mut log: Vec<String> = Vec::new();
    // Indistinguível: valor da pessoa apagado (reset, remoção) antes de o app
    // ler o driver de novo. Guarda o permitido de antes dele, que volta a valer.
    let mut nao_vista: BTreeMap<K, Vec<Option<u32>>> = BTreeMap::new();
    let mut versao = 62140;
    let mut desfeitos = 0;
    let mut n = Some(c.n());
    for passo in 0..passos {
        c.t += seg(700);
        let t = c.t;
        {
            c.d.falhar_salvar(true);
            let _ = c.d.clone().salvar();
            c.d.falhar_salvar(false);
        }
        let op = r.n(if falhas { 16 } else { 11 });
        let alvos: [(&str, u32, u32); 5] = [
            ("", VSYNC, 0x1234_5678),
            ("", LIMITE, 70 + r.n(25) as u32),
            ("Jogo", PRESET, 3 + r.n(2) as u32),
            ("Novo", PRESET, 3 + r.n(2) as u32),
            ("Jogo", ENERGIA, 4),
        ];
        let (p, id, v) = alvos[r.n(5) as usize];
        let k: K = (p.to_owned(), id);
        let existe = p.is_empty() || c.d.perfis().iter().any(|x| x == p);
        let mut nome = format!("op{op}");
        let exe = |n: &mut Option<Nucleo<'_, F>>, f: &mut dyn FnMut(&mut Nucleo<'_, F>)| -> bool {
            let m = n.as_mut().unwrap();
            catch_unwind(AssertUnwindSafe(|| f(m))).is_err()
        };
        let mut desfez = false;
        if matches!(op, 3 | 5..=10) {
            nao_vista.clear();
        }
        let mut caiu = false;
        match op {
            0 | 1 if existe => {
                let f = foto(&c.d);
                let vivo = f.get(&k).copied();
                let a = nvt_engine::Armazem::abrir_somente_leitura(&c.dir.0).unwrap();
                let prov = a
                    .proveniencia()
                    .entrada(&refp(p), id)
                    .is_some_and(|e| vivo.is_some_and(|x| e.gravados.contains(&x)));
                let ativa = !n.as_ref().unwrap().servico().autonomia_pausada;
                c.d.mudar_pelo_usuario(&refp(p), id, v);
                let velhos = ok.insert(k.clone(), vec![Some(v)]).unwrap_or(vec![None]);
                nao_vista.entry(k.clone()).or_insert(velhos);
                // Indistinguível: com a gravação ainda não confirmada (queda ou
                // falha), a pessoa repôs exatamente o valor de antes dela.
                let reposto = a.proveniencia().entrada(&refp(p), id).is_some_and(|e| {
                    e.em_curso
                        .as_ref()
                        .is_some_and(|c| c.antes == ValorOriginal::Valor(SettingValue::Dword(v)))
                });
                if reposto {
                    dono.remove(&k);
                } else if (prov && ativa) || dono.contains_key(&k) {
                    dono.insert(k.clone(), v);
                }
                nome = format!("pessoa {p}/{id:X}={v} prov={prov} vivo={vivo:?}");
            }
            2 if existe => {
                c.d.remover_pelo_usuario(&refp(p), id);
                let x = ok.entry(k.clone()).or_insert_with(|| vec![None]);
                x.push(None);
                x.extend(nao_vista.remove(&k).unwrap_or_default());
                dono.remove(&k);
                nome = format!("remove {p}/{id:X}");
            }
            3 => {
                let l = [None, Some(120), Some(141), Some(165)][r.n(4) as usize];
                let q = [
                    nvt_ipc::Qualidade::Desempenho,
                    nvt_ipc::Qualidade::Qualidade,
                    nvt_ipc::Qualidade::Equilibrado,
                ][r.n(3) as usize];
                let s =
                    [nvt_ipc::Sincronismo::GSync, nvt_ipc::Sincronismo::Desligado][r.n(2) as usize];
                nome = format!("prefs {l:?} {q:?} {s:?}");
                caiu = exe(&mut n, &mut |n| {
                    n.tratar(
                        Requisicao::DefinirPreferencias {
                            sincronismo: s,
                            qualidade: q,
                            limite_fps: l,
                        },
                        t,
                    );
                });
            }
            4 => {
                if r.n(2) == 0 {
                    versao += 10;
                    c.d.mudar_versao(versao);
                }
                c.d.resetar_settings();
                for (k, x) in ok.iter_mut() {
                    x.push(None);
                    x.extend(nao_vista.remove(k).unwrap_or_default());
                }
                dono.clear();
                nome = format!("reset v{versao}");
            }
            5 | 6 => {
                nome = "ciclo".into();
                caiu = exe(&mut n, &mut |n| {
                    n.tick(t);
                    n.ciclo(t, "t");
                });
            }
            7 => {
                nome = "desfazer".into();
                caiu = exe(&mut n, &mut |n| {
                    let r = n.tratar(Requisicao::RestaurarOriginal, t);
                    desfez = matches!(
                        r,
                        Resposta::Restauracao {
                            adiada: None,
                            falha: None
                        }
                    );
                });
            }
            8 => {
                nome = "aplicar".into();
                caiu = exe(&mut n, &mut |n| {
                    n.tratar(Requisicao::AplicarAgora, t);
                });
            }
            9 => {
                nome = "reinicio".into();
                drop(n.take());
                n = Some(c.n());
                caiu = exe(&mut n, &mut |n| n.iniciar(t));
            }
            10 => {
                nome = "jogos".into();
                let q = r.n(3) as usize;
                *c.jogos.borrow_mut() =
                    [j("Jogo", "jogo.exe"), j("Novo", "novo.exe")][..q].to_vec();
                caiu = exe(&mut n, &mut |n| {
                    n.tratar(Requisicao::ReescanearJogos, t);
                });
            }
            11 => {
                let m = [Modo::Ok, Modo::Erro, Modo::CaiAntes, Modo::CaiDepois][r.n(4) as usize];
                c.m.set(m);
                nome = format!("{m:?}");
            }
            12 | 13 => {
                c.m.set(Modo::Ok);
                c.d.falhar_gravacao_de(&[]);
                c.d.falhar_perfil(None);
                c.d.falhar_recarga(false);
                for f in TMPS {
                    let _ = std::fs::remove_dir(c.dir.0.join(f));
                }
                nome = "sem falhas".into();
            }
            14 => {
                match r.n(3) {
                    0 => c.d.falhar_gravacao_de(&[id]),
                    1 => c.d.falhar_perfil(Some("Jogo")),
                    _ => c.d.falhar_recarga(true),
                }
                nome = format!("falha driver {id:X}");
            }
            15 => {
                let f = TMPS[r.n(4) as usize];
                let _ = std::fs::create_dir_all(c.dir.0.join(f));
                nome = format!("bloqueia {f}");
            }
            _ => {}
        }
        if caiu {
            c.m.set(Modo::Ok);
            drop(n.take());
            for f in TMPS {
                let _ = std::fs::remove_dir(c.dir.0.join(f));
            }
            n = Some(c.n());
            c.d.falhar_gravacao_de(&[]);
            c.d.falhar_perfil(None);
            c.d.falhar_recarga(false);
            n.as_mut().unwrap().iniciar(t);
            nome += " CAIU";
        }
        let f = foto(&c.d);
        log.push(format!(
            "{passo}: {nome} pausada={} lim={:?}",
            n.as_ref().unwrap().servico().autonomia_pausada,
            c.lim()
        ));
        for (k, v) in &dono {
            if (c.d.perfis().contains(&k.0) || k.0.is_empty()) && f.get(k) != Some(v) {
                return Err(format!(
                    "SOBRESCRITA {k:?} era {v} agora {:?}\n{}",
                    f.get(k),
                    log.join("\n")
                ));
            }
        }
        if desfez {
            desfeitos += 1;
            let mut ks: Vec<K> = f.keys().cloned().collect();
            ks.extend(ok.keys().cloned());
            for k in ks {
                let perm = ok.get(&k).cloned().unwrap_or(vec![None]);
                let at = f.get(&k).copied();
                if !perm.contains(&at) {
                    return Err(format!(
                        "DESFAZER {k:?} tem {at:?}, permitido {perm:?}\n{}",
                        log.join("\n")
                    ));
                }
                ok.insert(k, vec![at]);
            }
            dono.clear();
        }
    }
    Ok(desfeitos)
}
/// Roda as sementes de 1 a `total`, em paralelo; falha com a mais curta.
fn campanha(falhas: bool, passos: usize, total: u64) {
    let fios = std::thread::available_parallelism().map_or(4, |n| n.get()) as u64;
    let r: Vec<_> = std::thread::scope(|e| {
        let h: Vec<_> = (0..fios)
            .map(|f| {
                e.spawn(move || {
                    (1..=total)
                        .filter(|s| s % fios == f)
                        .map(|s| (s, rodar(s, passos, falhas)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let desfeitos: u32 = r.iter().filter_map(|x| x.1.as_ref().ok()).sum();
    let violacoes = r.iter().filter(|x| x.1.is_err()).count();
    println!("falhas={falhas}: {violacoes} violações em {total}; {desfeitos} Desfazer conferidos");
    assert!(desfeitos > 0);
    let pior = r
        .iter()
        .filter_map(|x| x.1.as_ref().err().map(|e| (x.0, e)))
        .min_by_key(|x| x.1.len());
    if let Some((s, e)) = pior {
        panic!("{violacoes} de {total}; semente {s}: {e}");
    }
}

#[test]
fn aleatorio_sem_falhas() {
    campanha(false, 80, 60);
}

#[test]
fn aleatorio_com_falhas() {
    campanha(true, 60, 60);
}

/// `cargo test -p nvt-service -- --ignored campanha_completa` (minutos).
#[test]
#[ignore = "campanha longa"]
fn campanha_completa_sem_falhas() {
    campanha(false, 80, 2000);
}

#[test]
#[ignore = "campanha longa"]
fn campanha_completa_com_falhas() {
    campanha(true, 60, 4000);
}

#[test]
fn queda_entre_snapshot_e_registro_nao_desfaz_a_pessoa() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 90);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    {
        let mut n = c.n();
        let b = c.dir.0.join("proveniencia.json.tmp");
        c.jogos.borrow_mut().truncate(1);
        std::fs::create_dir_all(&b).unwrap();
        n.iniciar(c.t);
        std::fs::remove_dir(&b).unwrap();
    }
    assert_eq!(c.d.gravacoes(), 0, "nada gravado");
    c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);
    let mut n = c.n();
    println!(
        "k1 desconhecida={}",
        n.engine().armazem().proveniencia().desconhecida
    );
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert_eq!(
        c.lim(),
        Some(77),
        "Desfazer reverteu escolha da pessoa; app nunca gravou"
    );
}
#[test]
fn dois_jogos_no_mesmo_perfil_voltam_ao_original() {
    let c = c();
    c.d.adicionar_perfil_predefinido("Dup", &["a.exe", "b.exe"], &[]);
    let p = ProfileRef::Named("Dup".into());
    c.d.mudar_pelo_usuario(&p, PRESET, 3);
    *c.jogos.borrow_mut() = vec![j("A", "a.exe"), j("B", "b.exe")];
    let mut n = c.ini();
    c.jogos.borrow_mut().remove(0);
    n.tratar(Requisicao::ReescanearJogos, c.t);
    c.jogos.borrow_mut().push(j("A", "a.exe"));
    n.tratar(Requisicao::ReescanearJogos, c.t);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    let q = c.d.proprias(&p);
    assert_eq!((q.len(), q.get(&PRESET)), (1, Some(&3)));
}
#[test]
fn cli_restaurar_com_falha_e_aplicar() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    drop(c.ini());
    c.d.falhar_gravacao_de(&[PRESET]);
    let mut n = c.n();
    assert!(crate::relatorio::gravar_local(&mut n, true, c.t).is_err());
    drop(n);
    let n = c.n();
    assert!(n.pendente().is_some());
    drop(n);
    c.d.falhar_gravacao_de(&[]);
    let mut n = c.n();
    crate::relatorio::gravar_local(&mut n, false, c.t).unwrap();
    assert_eq!(c.vs(), Some(VSYNC_OFF));
    crate::relatorio::gravar_local(&mut n, true, c.t).unwrap();
    assert_eq!(foto(&c.d).len(), 1);
    assert_eq!(c.vs(), Some(VSYNC_ON));
}

// ── Pausa por reset externo: prazo e relógio ──────────────────────────────

/// Pausa por reset e muda quando ela aconteceu (segundos antes de agora).
fn pausada_ha(c: &C, segundos: i64) {
    let mut n = c.ini();
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(
        n.servico().motivo_da_pausa(),
        Some(MotivoPausa::ResetExterno)
    );
    let mut e = n.servico().clone();
    e.pausada_em_unix = crate::nucleo::agora_unix().checked_add_signed(-segundos);
    e.salvar(&c.dir.0).unwrap();
}

#[test]
fn versao_nova_so_explica_o_reset_por_24_horas_e_sem_relogio_recuado() {
    const DIA: i64 = 24 * 60 * 60;
    for (ha, retoma) in [
        (60, true),
        (DIA - 60, true),
        (DIA + 60, false),
        (-3600, false),
    ] {
        let c = c();
        pausada_ha(&c, ha);
        c.d.mudar_versao(62210);
        let g = c.d.gravacoes();
        // Reinício do serviço.
        let mut n = c.ini();
        assert_eq!(!n.servico().autonomia_pausada, retoma, "{ha}");
        assert_eq!(c.d.gravacoes() > g, retoma, "{ha}");
        assert_eq!(c.vs(), retoma.then_some(VSYNC_OFF), "{ha}");
        n.tratar(Requisicao::AplicarAgora, c.t + seg(5));
        assert_eq!(c.vs(), Some(VSYNC_OFF), "{ha}");
        assert!(!n.servico().autonomia_pausada);
    }
}

#[test]
fn versao_nova_retoma_e_respeita_o_que_a_pessoa_pos_na_pausa() {
    let c = c();
    pausada_ha(&c, 60);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    c.d.mudar_versao(62210);
    let n = c.ini();
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.vs(), Some(VSYNC_ON));
    let jogo = c.d.proprias(&ProfileRef::Named("Jogo".into()));
    assert_eq!(jogo.get(&PRESET), Some(&5));
}

/// Versão nova vista com o jogo aberto: retoma e reaplica quando ele fecha.
#[test]
fn versao_nova_com_jogo_aberto_reaplica_ao_fechar() {
    let mut c = c();
    pausada_ha(&c, 60);
    c.d.mudar_versao(62210);
    c.aberto = true;
    let n = c.ini();
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.vs(), None);
    drop(n);
    c.aberto = false;
    let n = c.ini();
    assert!(!n.servico().autonomia_pausada);
    assert_eq!(c.vs(), Some(VSYNC_OFF));
}

fn repor(c: &C, fotos: &[(ProfileRef, BTreeMap<u32, u32>)]) {
    for (p, v) in fotos {
        for (&i, &v) in v {
            c.d.mudar_pelo_usuario(p, i, v);
        }
    }
}

fn fotos(c: &C) -> Vec<(ProfileRef, BTreeMap<u32, u32>)> {
    [
        BASE,
        ProfileRef::Named("Jogo".into()),
        ProfileRef::Named("Novo".into()),
    ]
    .into_iter()
    .map(|p| (p.clone(), c.d.proprias(&p)))
    .collect()
}

/// Só a leitura seguinte conta como transitória, e ela não grava nada.
#[test]
fn so_a_leitura_seguinte_diz_que_o_reset_foi_transitorio() {
    for seguinte in [true, false] {
        let c = c();
        let mut n = c.ini();
        let antes = fotos(&c);
        c.d.resetar_settings();
        n.ciclo(c.t + seg(60), "t");
        if !seguinte {
            n.ciclo(c.t + seg(120), "t");
        }
        repor(&c, &antes);
        let g = c.d.gravacoes();
        n.ciclo(c.t + seg(180), "t");
        n.ciclo(c.t + seg(240), "t");
        assert_eq!(c.d.gravacoes(), g);
        assert_eq!(!n.servico().autonomia_pausada, seguinte);
    }
}

/// Leitura incompleta (perfil com erro) não decide: vale a próxima.
#[test]
fn leitura_com_erro_nao_conta_como_a_seguinte() {
    let c = c();
    let mut n = c.ini();
    let antes = fotos(&c);
    c.d.resetar_settings();
    n.ciclo(c.t + seg(60), "t");
    repor(&c, &antes);
    c.d.falhar_perfil(Some("Jogo"));
    n.ciclo(c.t + seg(120), "t");
    assert!(n.servico().autonomia_pausada);
    c.d.falhar_perfil(None);
    n.ciclo(c.t + seg(180), "t");
    assert!(!n.servico().autonomia_pausada);
}

/// Valor da pessoa visto na pausa e apagado por outro reset: é dele que o
/// Desfazer parte, não do original mais antigo.
#[test]
fn valor_da_pessoa_visto_na_pausa_vira_o_original() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    pausada_ha(&c, 60);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, 0x1234_5678);
    let mut n = c.ini();
    c.d.resetar_settings();
    n.tratar(Requisicao::AplicarAgora, c.t + seg(5));
    assert_eq!(c.vs(), Some(VSYNC_OFF));
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(6));
    assert_eq!(c.vs(), Some(0x1234_5678));
}

// ── "Aplicar agora" adiado ────────────────────────────────────────────────

#[test]
fn preferencia_e_destravar_mantem_o_aplicar_agora_ate_o_jogo_fechar() {
    let mut c = c();
    {
        let mut n = c.ini();
        c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
        n.ciclo(c.t + seg(30), "t");
        assert!(!n.engine().estado().travadas.is_empty());
    }
    c.d.resetar_settings();
    c.aberto = true;
    let mut n = c.ini();
    n.tratar(Requisicao::AplicarAgora, c.t);
    n.tratar(prefs(Some(120)), c.t);
    n.tratar(
        Requisicao::DestravarSetting {
            perfil: "global".into(),
            setting: "vsync".into(),
        },
        c.t,
    );
    n.aplicar_recomendadas(c.t);
    assert!(!n.servico().autonomia_pausada);
    assert!(n.pendente().is_some(), "o pedido continua");
    assert!(foto(&c.d).is_empty(), "jogo aberto: nada gravado");
    drop(n);
    c.aberto = false;
    let n = c.ini();
    assert_eq!((c.vs(), c.lim()), (Some(VSYNC_OFF), Some(120)));
    assert!(!n.servico().reaplicacao_autorizada, "vale uma vez");
}

// ── servico.json ──────────────────────────────────────────────────────────

#[test]
fn instalacao_nova_comeca_ligada_e_ja_grava_o_registro() {
    let c = c();
    let n = c.n();
    assert!(!n.servico().autonomia_pausada);
    assert!(c.dir.0.join("servico.json").exists());
    drop(n);
    assert_eq!(c.ini().servico().motivo_da_pausa(), None);
}

/// Um só dos arquivos: a outra cópia diz tudo, inclusive a geração.
#[test]
fn servico_json_sozinho_ilegivel_ou_ausente_vem_da_copia() {
    for conteudo in [Some("{"), Some(""), None] {
        let c = c();
        let mut n = c.ini();
        c.d.falhar_gravacao_de(&[PRESET]);
        n.tratar(Requisicao::RestaurarOriginal, c.t);
        let antes = n.servico().clone();
        assert_eq!(antes.geracao_restauracao, 1);
        drop(n);
        let arq = c.dir.0.join("servico.json");
        match conteudo {
            Some(x) => std::fs::write(&arq, x).unwrap(),
            None => std::fs::remove_file(&arq).unwrap(),
        }
        assert_eq!(EstadoServico::carregar(Some(&c.dir.0)), antes);
        let n = c.n();
        assert!(n.pendente().is_some());
        assert_eq!(n.servico(), &antes);
        let recuperado = nvt_ipc::codigo_aviso::ESTADO_SERVICO_RECUPERADO;
        assert!(n.avisos().iter().any(|a| a.codigo == recuperado));
    }
}

/// Sem nenhum dos dois numa instalação com estado: nada é gravado, com motivo
/// e aviso, inclusive depois de reiniciar; religar resolve.
#[test]
fn servico_json_e_copia_perdidos_pausam_ate_religar() {
    for conteudo in [Some("{"), None] {
        let c = c();
        drop(c.ini());
        c.d.resetar_settings();
        c.d.mudar_versao(62210);
        for f in ["servico.json", "servico.anterior.json"] {
            let arq = c.dir.0.join(f);
            match conteudo {
                Some(x) => std::fs::write(&arq, x).unwrap(),
                None => std::fs::remove_file(&arq).unwrap(),
            }
        }
        let g = c.d.gravacoes();
        for _ in 0..2 {
            let mut n = c.ini();
            assert_eq!(
                n.servico().motivo_da_pausa(),
                Some(MotivoPausa::EstadoPerdido)
            );
            n.ciclo(c.t + seg(60), "t");
            n.tratar(prefs(Some(120)), c.t);
            assert!(matches!(n.aplicar_recomendadas(c.t), Resposta::Erro { .. }));
            let Resposta::Estado(e) = n.tratar(Requisicao::ObterEstado, c.t) else {
                panic!("esperava estado");
            };
            assert_eq!(e.motivo_pausa, Some(MotivoPausa::EstadoPerdido));
            let perdido = nvt_ipc::codigo_aviso::ESTADO_SERVICO_PERDIDO;
            assert!(e.avisos.iter().any(|a| a.codigo == perdido));
        }
        assert_eq!(c.d.gravacoes(), g);
        let mut n = c.ini();
        let r = n.tratar(Requisicao::AplicarAgora, c.t);
        assert!(matches!(r, Resposta::Plano(_)), "{r:?}");
        assert_eq!((c.vs(), c.lim()), (Some(VSYNC_OFF), Some(120)));
        let mut n = c.ini();
        assert!(!n.servico().autonomia_pausada);
        let perdido = |a: &nvt_ipc::Aviso| a.codigo.starts_with("estado_servico");
        assert!(!n.avisos().iter().any(perdido));
        n.ciclo(c.t + seg(60), "t");
        assert!(!n.servico().autonomia_pausada);
    }
}

/// Com o serviço no ar, a memória dele vale.
#[test]
fn servico_json_e_copia_perdidos_com_o_servico_no_ar_valem_da_memoria() {
    let c = c();
    let mut n = c.ini();
    for f in ["servico.json", "servico.anterior.json"] {
        std::fs::remove_file(c.dir.0.join(f)).unwrap();
    }
    n.tratar(prefs(Some(120)), c.t);
    assert_eq!(c.lim(), Some(120));
    assert!(!EstadoServico::carregar(Some(&c.dir.0)).autonomia_pausada);
}

// ── Estado atrasado ───────────────────────────────────────────────────────

/// Só a cópia atrasada sobrou e o ciclo roda antes do Desfazer: o valor do
/// app mais novo não é sobrescrito nem fica para trás.
#[test]
fn copia_atrasada_com_ciclo_antes_do_desfazer_nao_deixa_valor_do_app() {
    let c = c();
    {
        let mut n = c.ini();
        n.tratar(prefs(Some(141)), c.t);
        n.tratar(prefs(Some(120)), c.t);
    }
    for f in ["estado.json", "proveniencia.json"] {
        std::fs::write(c.dir.0.join(f), "x").unwrap();
    }
    // A cópia é a da gravação de antes da troca.
    let mut v: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(c.dir.0.join("estado.anterior.json")).unwrap(),
    )
    .unwrap();
    for e in v["esperado"].as_array_mut().unwrap() {
        if e["id"] == LIMITE {
            e["valor"] = 141.into();
        }
    }
    std::fs::write(c.dir.0.join("estado.anterior.json"), v.to_string()).unwrap();
    let mut n = c.ini();
    assert!(n.engine().armazem().proveniencia().desconhecida);
    n.ciclo(c.t + seg(60), "t");
    assert_eq!(c.lim(), Some(120), "não sobrescrito");
    n.tratar(Requisicao::RestaurarOriginal, c.t + seg(61));
    assert_eq!((c.vs(), c.lim()), (None, None));
}

/// A pessoa voltou ao original à mão: o Desfazer não mexe e religar respeita.
#[test]
fn volta_ao_original_pela_pessoa_vira_escolha_ao_desfazer() {
    let c = c();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    let mut n = c.ini();
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
    n.tratar(Requisicao::RestaurarOriginal, c.t);
    n.tratar(Requisicao::AplicarAgora, c.t);
    assert_eq!(c.vs(), Some(VSYNC_ON));
}
