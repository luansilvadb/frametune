//! Atualização a partir da v0.5.0 e volta a ela: `servico.json` ausente não é
//! registro perdido, e a cópia acompanha o que a outra versão gravou.
//!
//! A v0.5.0 só criava `servico.json` ao aplicar, pausar ou adiar o Desfazer, e
//! não tinha `servico.anterior.json`, `proveniencia.json` nem `sequencia`.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use nvt_drs::{DriverVersion, GpuInfo, ProfileRef, Result, Setting, SettingValue, Snapshot};
use nvt_engine::{
    Armazem, DriverFalso, DriverStore, JogoEntrada, PerfilEncontrado, Portao, ProcessosFalsos,
};
use nvt_ipc::{MotivoPausa, Requisicao, Resposta};

use crate::nucleo::{Config, EstadoServico, Nucleo};
use crate::teste_util::DirTemp;

const VSYNC: u32 = 0x00A8_79CF;
const VSYNC_APP: u32 = 0x6092_5292;
const VSYNC_OFF: u32 = 0x0841_6747;
const VSYNC_ON: u32 = 0x4781_4940;

/// [`DriverFalso`] que conta as leituras.
#[derive(Clone)]
struct Contado(DriverFalso, Rc<Cell<usize>>);

impl Contado {
    fn contar(&self) -> &DriverFalso {
        self.1.set(self.1.get() + 1);
        &self.0
    }
}

impl DriverStore for Contado {
    fn versao_driver(&self) -> Result<DriverVersion> {
        self.contar().versao_driver()
    }
    fn gpus(&self) -> Result<Vec<GpuInfo>> {
        self.contar().gpus()
    }
    fn perfil_do_exe(&self, e: &str) -> Result<Option<PerfilEncontrado>> {
        self.contar().perfil_do_exe(e)
    }
    fn perfil_existe(&self, n: &str) -> Result<bool> {
        self.contar().perfil_existe(n)
    }
    fn criar_perfil(&mut self, n: &str) -> Result<()> {
        self.0.criar_perfil(n)
    }
    fn criar_aplicacao(&mut self, p: &str, e: &str) -> Result<()> {
        self.0.criar_aplicacao(p, e)
    }
    fn ler_setting(&self, p: &ProfileRef, id: u32) -> Result<Option<Setting>> {
        self.contar().ler_setting(p, id)
    }
    fn gravar_setting(&mut self, p: &ProfileRef, id: u32, v: &SettingValue) -> Result<()> {
        self.0.gravar_setting(p, id, v)
    }
    fn remover_setting(&mut self, p: &ProfileRef, id: u32, b: bool) -> Result<()> {
        self.0.remover_setting(p, id, b)
    }
    fn settings_do_perfil(&self, p: &ProfileRef) -> Result<Vec<Setting>> {
        self.contar().settings_do_perfil(p)
    }
    fn capturar(&self, e: &[&str]) -> Result<Snapshot> {
        self.contar().capturar(e)
    }
    fn salvar(&mut self) -> Result<()> {
        self.0.salvar()
    }
    fn recarregar(&mut self) -> Result<()> {
        self.0.recarregar()
    }
}

struct Cena {
    d: DriverFalso,
    leituras: Rc<Cell<usize>>,
    jogos: Vec<JogoEntrada>,
    dir: DirTemp,
    t: Instant,
}

fn jogo(n: &str) -> JogoEntrada {
    let mut x = JogoEntrada::new(n, format!("{n}.exe"));
    x.api = nvt_core::Api::Dx12;
    x.dlss = Some(nvt_core::Versao::new(310, 6, 0, 0));
    x
}

fn cena_com(jogos: usize) -> Cena {
    let d = DriverFalso::turing();
    d.definir_padrao(VSYNC, VSYNC_APP);
    Cena {
        d,
        leituras: Rc::default(),
        jogos: (0..jogos).map(|i| jogo(&format!("jogo{i}"))).collect(),
        dir: DirTemp::criado("legado"),
        t: Instant::now(),
    }
}

fn cena() -> Cena {
    cena_com(1)
}

impl Cena {
    fn abrir<'a>(&self, cfg: Config) -> nvt_engine::Resultado<Nucleo<'a, Contado>> {
        let s = Contado(self.d.clone(), self.leituras.clone());
        let js = self.jogos.clone();
        Nucleo::novo_com_portao(
            Box::new(move || Ok(s.clone())),
            Box::new(move || js.clone()),
            Box::new(|| None),
            Some(self.dir.0.clone()),
            cfg,
            self.t,
            Portao::new(ProcessosFalsos::default()),
        )
    }

    fn n<'a>(&self) -> Nucleo<'a, Contado> {
        self.abrir(Config::default()).unwrap()
    }

    fn ini<'a>(&self) -> Nucleo<'a, Contado> {
        let mut n = self.n();
        n.iniciar(self.t);
        n
    }

    fn vs(&self) -> Option<u32> {
        let p = self.d.proprias(&ProfileRef::Base);
        p.get(&VSYNC).copied()
    }

    fn arq(&self, nome: &str) -> std::path::PathBuf {
        self.dir.0.join(nome)
    }

    fn motivo(&self) -> Option<MotivoPausa> {
        EstadoServico::carregar(Some(&self.dir.0)).motivo_da_pausa()
    }

    /// Deixa o diretório como a v0.5.0 o deixaria, sem `servico.json`.
    fn virar_v050(&self) {
        for f in ["servico.json", "servico.anterior.json", "proveniencia.json"] {
            let _ = std::fs::remove_file(self.arq(f));
        }
        for f in ["estado.json", "estado.anterior.json"] {
            sem_sequencia(&self.arq(f));
        }
    }

    /// `snapshot-original.json`, gravado antes de qualquer outra coisa.
    fn so_snapshot(&self) {
        let s = self.d.capturar(&[]).unwrap().to_json().unwrap();
        std::fs::write(self.arq("snapshot-original.json"), s).unwrap();
    }
}

fn sem_sequencia(arq: &Path) {
    let Ok(s) = std::fs::read_to_string(arq) else {
        return;
    };
    let mut v: serde_json::Value = serde_json::from_str(&s).unwrap();
    v.as_object_mut().unwrap().remove("sequencia");
    std::fs::write(arq, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

fn prefs(l: Option<u32>) -> Requisicao {
    Requisicao::DefinirPreferencias {
        sincronismo: nvt_ipc::Sincronismo::Desligado,
        qualidade: nvt_ipc::Qualidade::Equilibrado,
        limite_fps: l,
    }
}

/// Sem perda: os ajustes seguem ligados e o registro passa a existir.
#[track_caller]
fn segue_ligado(c: &Cena) {
    assert!(!c.arq("servico.json").exists());
    assert_eq!(c.motivo(), None);
    for _ in 0..2 {
        assert_eq!(c.ini().servico().motivo_da_pausa(), None);
        assert_eq!(c.vs(), Some(VSYNC_OFF));
    }
    assert!(c.arq("servico.json").exists());
}

// ── Os quatro estados da v0.5.0 sem `servico.json` ──────────────────────────

/// Só preferências salvas: `estado.json` e `perfis-criados.json`.
#[test]
fn v050_com_so_preferencias_salvas_nao_pausa() {
    let c = cena();
    let e = serde_json::to_string_pretty(&nvt_engine::Estado::default()).unwrap();
    std::fs::write(c.arq("estado.json"), e).unwrap();
    std::fs::write(c.arq("perfis-criados.json"), "[]").unwrap();
    segue_ligado(&c);
}

/// Plano já conforme: nada foi aplicado, mas há preferências e cópia.
#[test]
fn v050_com_plano_conforme_nao_pausa() {
    let c = cena();
    drop(c.ini());
    c.virar_v050();
    std::fs::remove_file(c.arq("snapshot-original.json")).unwrap();
    segue_ligado(&c);
}

/// Salvar recusado pelo driver: só o snapshot original.
#[test]
fn v050_com_salvar_recusado_nao_pausa() {
    let c = cena();
    c.so_snapshot();
    segue_ligado(&c);
}

/// Queda na primeira aplicação, com o driver já salvo: só o snapshot original.
#[test]
fn v050_com_queda_na_primeira_aplicacao_nao_pausa() {
    let c = cena();
    c.so_snapshot();
    c.d.mudar_pelo_usuario(&ProfileRef::Base, VSYNC, VSYNC_OFF);
    segue_ligado(&c);
}

/// Legado com `servico.json` ilegível: perdido, porque ele existia.
#[test]
fn v050_com_servico_json_ilegivel_pausa() {
    let c = cena();
    drop(c.ini());
    c.virar_v050();
    std::fs::write(c.arq("servico.json"), "{").unwrap();
    let n = c.ini();
    assert_eq!(
        n.servico().motivo_da_pausa(),
        Some(MotivoPausa::EstadoPerdido)
    );
}

/// O registro é criado antes de qualquer marca do formato novo: uma queda na
/// primeira abertura nunca deixa a marca sem ele.
#[test]
fn registro_do_servico_nasce_antes_da_marca_do_formato_novo() {
    let c = cena();
    drop(c.ini());
    c.virar_v050();
    // A abertura recupera a cópia, grava `proveniencia.json` e falha no estado.
    let estado = c.arq("estado.json");
    std::fs::copy(&estado, c.arq("estado.anterior.json")).unwrap();
    std::fs::remove_file(&estado).unwrap();
    std::fs::create_dir(c.arq("estado.json.tmp")).unwrap();
    assert!(c.abrir(Config::default()).is_err());
    std::fs::remove_dir(c.arq("estado.json.tmp")).unwrap();
    assert!(c.arq("servico.json").exists());
    assert_eq!(c.ini().servico().motivo_da_pausa(), None);
}

/// Qualquer uma das marcas do formato novo basta para ser perda.
#[test]
fn formato_novo_sem_registro_pausa() {
    for fica in ["estado.json", "proveniencia.json", "estado.anterior.json"] {
        let c = cena();
        c.n().tratar(prefs(Some(120)), c.t);
        drop(c.ini());
        for f in std::fs::read_dir(&c.dir.0).unwrap() {
            let f = f.unwrap();
            if f.file_name() != fica {
                std::fs::remove_file(f.path()).unwrap();
            }
        }
        assert_eq!(c.motivo(), Some(MotivoPausa::EstadoPerdido), "{fica}");
    }
}

/// Diretório em quarentena: o marcador sozinho não diz nada do registro; se
/// ele foi junto, é perda.
#[test]
fn quarentena_so_e_perda_se_o_registro_foi_junto() {
    let c = cena();
    Armazem::marcar_snapshot_perdido(&c.dir.0, "d").unwrap();
    assert_eq!(c.n().servico().motivo_da_pausa(), None);
    for (foi_junto, motivo) in [
        (Some("servico.json"), Some(MotivoPausa::EstadoPerdido)),
        (
            Some("servico.anterior.json"),
            Some(MotivoPausa::EstadoPerdido),
        ),
        (None, None),
    ] {
        let (c, quarentena) = (cena(), DirTemp::criado("quarentena"));
        if let Some(f) = foi_junto {
            std::fs::write(quarentena.0.join(f), "{}").unwrap();
        }
        Armazem::marcar_snapshot_perdido(&c.dir.0, "d").unwrap();
        EstadoServico::perder_na_quarentena(&quarentena.0, &c.dir.0).unwrap();
        assert_eq!(c.n().servico().motivo_da_pausa(), motivo);
    }
}

// ── Cópia de `servico.json` ─────────────────────────────────────────────────

const PAUSADO_PELA_V050: &str = r#"{"autonomia_pausada":true,"pausada_em_unix":5,
    "ultima_aplicacao":null,"restauracao_pendente_desde_unix":null,"geracao_restauracao":7}"#;

/// A v0.5.0 pausou (só `servico.json`): ao voltar, a cópia acompanha e a perda
/// dele depois não religa os ajustes.
#[test]
fn copia_velha_e_ressincronizada_ao_iniciar() {
    let c = cena();
    drop(c.ini());
    std::fs::write(c.arq("servico.json"), PAUSADO_PELA_V050).unwrap();
    drop(c.n());
    std::fs::remove_file(c.arq("servico.json")).unwrap();
    assert_eq!(c.motivo(), Some(MotivoPausa::Desfazer));
    let e = EstadoServico::carregar(Some(&c.dir.0));
    assert_eq!((e.pausada_em_unix, e.geracao_restauracao), (Some(5), 7));
}

/// Em somente leitura a cópia não é tocada.
#[test]
fn copia_velha_fica_em_somente_leitura() {
    let c = cena();
    drop(c.ini());
    let copia = || std::fs::read(c.arq("servico.anterior.json")).unwrap();
    let antes = copia();
    std::fs::write(c.arq("servico.json"), PAUSADO_PELA_V050).unwrap();
    let cfg = Config {
        somente_leitura: true,
        ..Config::default()
    };
    assert!(c.abrir(cfg).unwrap().servico().autonomia_pausada);
    assert_eq!(copia(), antes);
}

// ── Primeira gravação sobre um estado da v0.5.0 ─────────────────────────────

/// Não pode parecer ida e volta: o estado ganha a marca antes de existir
/// `proveniencia.json`, e a gravação em curso não se perde.
#[test]
fn primeira_gravacao_sobre_legado_marca_o_estado_antes() {
    for pelas_preferencias in [true, false] {
        let c = cena();
        drop(c.ini());
        c.virar_v050();
        // `proveniencia.json` não pode ser gravada: o driver não é tocado.
        std::fs::create_dir(c.arq("proveniencia.json.tmp")).unwrap();
        if pelas_preferencias {
            c.n().tratar(prefs(Some(120)), c.t);
        } else {
            // Reaplicação: a primeira gravação é a da intenção.
            c.d.resetar_settings();
            c.d.mudar_versao(62210);
            let g = c.d.gravacoes();
            drop(c.ini());
            assert_eq!(c.d.gravacoes(), g);
        }
        let estado = std::fs::read_to_string(c.arq("estado.json")).unwrap();
        assert!(estado.contains("\"sequencia\""), "{pelas_preferencias}");
        std::fs::remove_dir(c.arq("proveniencia.json.tmp")).unwrap();
        let mut n = c.ini();
        assert!(n.engine().estado().travadas.is_empty());
        assert_eq!(c.vs(), Some(VSYNC_OFF));
        let r = n.tratar(Requisicao::RestaurarOriginal, c.t);
        let feito = Resposta::Restauracao {
            adiada: None,
            falha: None,
        };
        assert_eq!(r, feito);
        assert_eq!(c.vs(), None);
    }
}

// ── Textos ──────────────────────────────────────────────────────────────────

#[test]
fn pausa_pede_para_ligar_a_otimizacao() {
    for motivo in [MotivoPausa::ResetExterno, MotivoPausa::EstadoPerdido] {
        let c = cena();
        drop(c.ini());
        let mut e = EstadoServico::carregar(Some(&c.dir.0));
        e.autonomia_pausada = true;
        e.motivo_pausa = Some(motivo);
        e.salvar(&c.dir.0).unwrap();
        let Resposta::Erro { mensagem, .. } = c.n().aplicar_recomendadas(c.t) else {
            panic!("esperava erro");
        };
        assert!(mensagem.contains("ligue a otimização"), "{mensagem}");
        assert!(!mensagem.contains("Aplicar agora"), "{mensagem}");
    }
}

// ── Custo ───────────────────────────────────────────────────────────────────

/// Um ciclo ocioso lê cada ajuste uma vez na deriva e uma no plano, e só: as
/// mesmas leituras da v0.5.0.
#[test]
fn ciclo_ocioso_nao_rele_o_que_ja_leu() {
    for (jogos, v050) in [(2, 43), (20, 169), (60, 449)] {
        let c = cena_com(jogos);
        let mut n = c.ini();
        n.ciclo(c.t + Duration::from_secs(60), "t");
        c.leituras.set(0);
        n.ciclo(c.t + Duration::from_secs(120), "t");
        println!("{jogos} jogos: {} leituras", c.leituras.get());
        assert!(c.leituras.get() <= v050, "{jogos} jogos");
    }
}

/// O que já estava no valor do plano (nada a aplicar) passa a ser vigiado, e a
/// mudança seguinte da pessoa é vista e respeitada.
#[test]
fn conforme_sem_nada_a_aplicar_e_vigiado() {
    let c = cena();
    drop(c.ini());
    for f in std::fs::read_dir(&c.dir.0).unwrap() {
        std::fs::remove_file(f.unwrap().path()).unwrap();
    }
    let g = c.d.gravacoes();
    let mut n = c.ini();
    assert_eq!(c.d.gravacoes(), g, "plano conforme");
    let vigiada = |n: &Nucleo<'_, Contado>| {
        let esperado = &n.engine().estado().esperado;
        esperado.iter().any(|e| e.id == VSYNC)
    };
    assert!(vigiada(&n));
    n.ciclo(c.t + Duration::from_secs(60), "ocioso");
    c.d.mudar_pelo_usuario(&ProfileRef::Base, VSYNC, VSYNC_ON);
    n.ciclo(c.t + Duration::from_secs(120), "mudança");
    assert_eq!(c.vs(), Some(VSYNC_ON));
    let travadas = &n.engine().estado().travadas;
    assert!(travadas.iter().any(|t| t.valor_usuario == Some(VSYNC_ON)));
}

// ── Queda da v0.5.0: driver salvo, estado.json não ──────────────────────────

const LIMITE: u32 = 0x1083_5002;
const PRESET: u32 = 0x10E4_1DF3;
const ENERGIA: u32 = 0x1057_EB71;
const BASE: ProfileRef = ProfileRef::Base;

fn perfil(n: &str) -> ProfileRef {
    ProfileRef::Named(n.into())
}

impl Cena {
    /// Perfil do driver "Jogo", com o jogo já instalado ou não.
    fn com_jogo(&mut self, instalado: bool) {
        if !self.d.perfis().iter().any(|p| p == "Jogo") {
            self.d
                .adicionar_perfil_predefinido("Jogo", &["jogo.exe"], &[]);
        }
        self.jogos = if instalado {
            vec![jogo("jogo")]
        } else {
            Vec::new()
        };
    }

    /// O que a v0.5.0 põe no driver, sem nada chegar ao disco.
    fn aplicar_e_cair(&self, limite: Option<u32>) {
        let (s, js) = (
            Contado(self.d.clone(), self.leituras.clone()),
            self.jogos.clone(),
        );
        let mut n = Nucleo::novo_com_portao(
            Box::new(move || Ok(s.clone())),
            Box::new(move || js.clone()),
            Box::new(|| None),
            None,
            Config::default(),
            self.t,
            Portao::new(ProcessosFalsos::default()),
        )
        .unwrap();
        n.tratar(prefs(limite), self.t);
        n.iniciar(self.t);
    }

    fn estado_json(&self, f: impl FnOnce(&mut serde_json::Value)) {
        let arq = self.arq("estado.json");
        let mut v = serde_json::from_str(&std::fs::read_to_string(&arq).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(arq, v.to_string()).unwrap();
    }

    /// Antes de gravar num perfil do driver novo, a v0.5.0 guarda o original.
    fn original_do_jogo_guardado(&self) {
        let s = self.d.capturar(&["jogo.exe"]).unwrap();
        let s = serde_json::to_value(&s).unwrap();
        self.estado_json(|v| v["perfis_adicionais"] = serde_json::json!([s["profiles"][1]]));
    }

    /// `servico.json` como a v0.5.0 o grava ao religar.
    fn servico_v050(&self) {
        let s = r#"{"autonomia_pausada":false,"pausada_em_unix":null,"ultima_aplicacao":null,
            "restauracao_pendente_desde_unix":null,"geracao_restauracao":1}"#;
        std::fs::write(self.arq("servico.json"), s).unwrap();
    }

    /// A v0.5.0 salvou só preferências: `estado.json` sem a ordem.
    fn preferencias_v050(&self, limite: Option<u32>) {
        self.estado_json(|v| {
            v.as_object_mut().unwrap().remove("sequencia");
            v["preferencias"]["limite_fps"] = limite.into();
        });
    }

    fn proprias(&self) -> Vec<(String, u32, u32)> {
        let mut v = Vec::new();
        for p in std::iter::once(String::new()).chain(self.d.perfis()) {
            let r = if p.is_empty() { BASE } else { perfil(&p) };
            for (i, x) in self.d.proprias(&r) {
                v.push((p.clone(), i, x));
            }
        }
        v
    }
}

#[track_caller]
fn desfazer(n: &mut Nucleo<'_, Contado>, t: Instant) {
    let feito = Resposta::Restauracao {
        adiada: None,
        falha: None,
    };
    assert_eq!(n.tratar(Requisicao::RestaurarOriginal, t), feito);
}

/// Como a pessoa chega ao Desfazer.
const CAMINHOS: [&str; 4] = ["iniciar", "direto", "preferencias", "qualidade"];

fn chegar<'a>(c: &Cena, caminho: &str) -> Nucleo<'a, Contado> {
    if caminho == "direto" {
        return c.n();
    }
    if caminho == "qualidade" {
        // Antes de qualquer ciclo: o plano novo não quer mais o DLSS.
        let mut n = c.n();
        let r = Requisicao::DefinirPreferencias {
            sincronismo: nvt_ipc::Sincronismo::GSync,
            qualidade: nvt_ipc::Qualidade::Qualidade,
            limite_fps: None,
        };
        n.tratar(r, c.t);
        return n;
    }
    let mut n = c.ini();
    if caminho == "preferencias" {
        n.tratar(prefs(None), c.t);
    }
    n
}

/// (i) Queda na segunda aplicação, com um jogo novo: perfil do driver (o
/// original dele foi guardado antes) e perfil criado pelo app (em lugar nenhum).
#[test]
fn queda_na_segunda_aplicacao_da_v050_nao_deixa_ajustes_do_jogo() {
    for caminho in CAMINHOS {
        // Ida e volta: só o perfil do driver deixa rastro em disco.
        for (criado, ida_e_volta) in [(false, false), (true, false), (false, true)] {
            let mut c = cena_com(0);
            c.com_jogo(false);
            drop(c.ini());
            if ida_e_volta {
                c.preferencias_v050(None);
            } else {
                c.virar_v050();
            }
            if criado {
                c.jogos = vec![jogo("jogo0")];
            } else {
                c.com_jogo(true);
                c.original_do_jogo_guardado();
            }
            c.aplicar_e_cair(None);
            let p = perfil(if criado { "jogo0" } else { "Jogo" });
            assert_eq!(c.d.proprias(&p).len(), 3);
            // Da pessoa, com valor que o app não gravaria (não competitivo).
            c.d.mudar_pelo_usuario(&p, ENERGIA, 1);
            let g = c.d.gravacoes();
            drop(c.n());
            assert_eq!(c.d.gravacoes(), g, "migrar não grava no driver");
            desfazer(&mut chegar(&c, caminho), c.t);
            let ficou = c.d.proprias(&p);
            assert_eq!(ficou, [(ENERGIA, 1)].into(), "{caminho} {criado}");
            assert_eq!(c.vs(), None);
        }
    }
}

/// (i) O que a pessoa mudou depois da queda fica; o resto sai.
#[test]
fn escolha_da_pessoa_depois_da_queda_da_v050_fica() {
    for caminho in ["iniciar", "direto"] {
        let mut c = cena_com(0);
        c.com_jogo(false);
        drop(c.ini());
        c.virar_v050();
        c.com_jogo(true);
        c.original_do_jogo_guardado();
        c.aplicar_e_cair(None);
        c.d.mudar_pelo_usuario(&perfil("Jogo"), PRESET, 3);
        c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);
        c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_ON);
        let g = c.d.gravacoes();
        let mut n = c.n();
        if caminho == "iniciar" {
            // Nada é gerido no perfil do jogo: só a trava impediria o plano.
            let mut e = EstadoServico::carregar(Some(&c.dir.0));
            e.autonomia_pausada = true;
            e.salvar(&c.dir.0).unwrap();
            n = c.ini();
        }
        assert_eq!(c.d.gravacoes(), g);
        desfazer(&mut n, c.t);
        assert_eq!(c.d.proprias(&perfil("Jogo")), [(PRESET, 3)].into());
        let base = [(LIMITE, 77), (VSYNC, VSYNC_ON)].into();
        assert_eq!(c.d.proprias(&BASE), base);
    }
}

/// (ii) Queda ao mudar o limite: nem travado nem esquecido.
#[test]
fn queda_da_v050_ao_mudar_o_limite_nao_vira_escolha_da_pessoa() {
    for ida_e_volta in [false, true] {
        for original in [None, Some(90)] {
            let c = cena();
            if let Some(v) = original {
                c.d.mudar_pelo_usuario(&BASE, LIMITE, v);
            }
            let mut n = c.ini();
            n.tratar(prefs(Some(141)), c.t);
            drop(n);
            if !ida_e_volta {
                c.virar_v050();
            }
            c.preferencias_v050(Some(120));
            c.aplicar_e_cair(Some(120));
            let g = c.d.gravacoes();
            let mut n = c.ini();
            assert!(n.engine().estado().travadas.is_empty(), "{ida_e_volta}");
            assert_eq!(c.d.gravacoes(), g);
            let lim = || c.d.proprias(&BASE).get(&LIMITE).copied();
            assert_eq!(lim(), Some(120));
            n.tratar(prefs(Some(144)), c.t);
            assert_eq!(lim(), Some(144), "continua gerido");
            desfazer(&mut n, c.t);
            assert_eq!((lim(), c.vs()), (original, None), "{ida_e_volta}");
        }
    }
}

/// (ii) Valor que o app não gravaria, e trava que já existia: da pessoa.
#[test]
fn limite_da_pessoa_depois_da_v050_fica() {
    for travada in [false, true] {
        let c = cena();
        let mut n = c.ini();
        n.tratar(prefs(Some(141)), c.t);
        if travada {
            c.d.mudar_pelo_usuario(&BASE, LIMITE, 120);
            n.ciclo(c.t + Duration::from_secs(60), "t");
        }
        drop(n);
        c.virar_v050();
        c.preferencias_v050(Some(120));
        let valor = if travada { 120 } else { 77 };
        c.d.mudar_pelo_usuario(&BASE, LIMITE, valor);
        let mut n = c.ini();
        assert_eq!(n.engine().estado().travadas.len(), 1);
        desfazer(&mut n, c.t);
        assert_eq!(c.d.proprias(&BASE), [(LIMITE, valor)].into());
    }
}

/// (iii) Desfeito pela versão nova; a v0.5.0 religa e cai, ou religa e perde
/// `estado.json`.
#[test]
fn v050_que_religa_depois_do_desfazer_e_cai_nao_deixa_ajustes() {
    let modos = [
        "cai",
        "cai_com_preferencias",
        "perde",
        "perde_tudo",
        "corrompe",
    ];
    for modo in modos {
        for caminho in CAMINHOS {
            let mut c = cena();
            c.com_jogo(true);
            c.jogos.push(jogo("jogo0"));
            c.d.mudar_pelo_usuario(&BASE, LIMITE, 77);
            let mut n = c.ini();
            desfazer(&mut n, c.t);
            drop(n);
            let antes = c.proprias();
            assert_eq!(antes, [(String::new(), LIMITE, 77)]);
            c.servico_v050();
            match modo {
                "cai_com_preferencias" => c.preferencias_v050(None),
                "perde" => std::fs::remove_file(c.arq("estado.json")).unwrap(),
                "perde_tudo" => {
                    std::fs::remove_file(c.arq("estado.json")).unwrap();
                    std::fs::remove_file(c.arq("estado.anterior.json")).unwrap();
                }
                "corrompe" => std::fs::write(c.arq("estado.json"), "{").unwrap(),
                _ => {}
            }
            c.aplicar_e_cair(None);
            assert!(c.proprias().len() >= 16, "{:?}", c.proprias());
            let mut n = chegar(&c, caminho);
            desfazer(&mut n, c.t);
            assert_eq!(c.proprias(), antes, "{modo} {caminho}");
        }
    }
}

/// Sem as preferências da v0.5.0 (`estado.json` perdido), um limite qualquer
/// pode ser dela: fica, mas o Desfazer avisa.
#[test]
fn limite_sem_saber_de_quem_e_avisa_no_desfazer() {
    for iniciar in [true, false] {
        let c = cena();
        let mut n = c.ini();
        desfazer(&mut n, c.t);
        drop(n);
        c.servico_v050();
        for f in ["estado.json", "estado.anterior.json"] {
            std::fs::remove_file(c.arq(f)).unwrap();
        }
        c.aplicar_e_cair(Some(120));
        let mut n = if iniciar { c.ini() } else { c.n() };
        desfazer(&mut n, c.t);
        assert_eq!(c.d.proprias(&BASE), [(LIMITE, 120)].into());
        let avisos = n.avisos();
        let codigo = nvt_ipc::codigo_aviso::PROVENIENCIA_DESCONHECIDA;
        assert!(avisos.iter().any(|a| a.codigo == codigo), "{avisos:?}");
    }
}

/// Sem v0.5.0 no meio, um valor igual ao do plano é da pessoa.
#[test]
fn sem_legado_o_valor_da_pessoa_igual_ao_do_app_fica() {
    let c = cena();
    let mut n = c.ini();
    desfazer(&mut n, c.t);
    drop(n);
    c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_OFF);
    let mut n = c.ini();
    desfazer(&mut n, c.t);
    assert_eq!(c.vs(), Some(VSYNC_OFF));
}

/// A conferência acontece uma vez só: depois dela, o que aparecer é da pessoa.
#[test]
fn conferencia_do_legado_e_uma_vez_so() {
    for servico in [true, false] {
        let c = cena();
        drop(c.ini());
        if servico {
            c.servico_v050();
        } else {
            c.virar_v050();
        }
        let mut n = c.ini();
        desfazer(&mut n, c.t);
        drop(n);
        c.d.mudar_pelo_usuario(&BASE, VSYNC, VSYNC_OFF);
        let mut n = c.ini();
        desfazer(&mut n, c.t);
        assert_eq!(c.vs(), Some(VSYNC_OFF), "{servico}");
    }
}

/// Perfil ilegível na conferência: o Desfazer não diz concluído.
#[test]
fn conferencia_com_perfil_ilegivel_nao_conclui_o_desfazer() {
    let mut c = cena_com(0);
    c.com_jogo(true);
    let mut n = c.ini();
    desfazer(&mut n, c.t);
    drop(n);
    c.servico_v050();
    c.aplicar_e_cair(None);
    c.d.falhar_perfil(Some("Jogo"));
    let mut n = c.n();
    let r = n.tratar(Requisicao::RestaurarOriginal, c.t);
    assert!(
        matches!(r, Resposta::Restauracao { falha: Some(_), .. }),
        "{r:?}"
    );
    c.d.falhar_perfil(None);
    n.tick(c.t + Duration::from_secs(60));
    assert_eq!(c.proprias(), []);
}

/// Nenhum texto manda usar o botão que não existe mais nem diz que o driver
/// está no original quando só não há nada do app a desfazer.
#[test]
fn textos_dizem_o_que_e_verdade() {
    for acao in [
        nvt_ipc::AcaoAdiada::AplicarPlano,
        nvt_ipc::AcaoAdiada::TratarDeriva,
    ] {
        let a = nvt_ipc::Aviso::acao_pendente_descartada(acao, 3, "x", 0);
        assert!(!a.mensagem.contains("Aplicar agora"), "{}", a.mensagem);
    }
    let origem = nvt_core::Origem::Regra { id: "x".into() };
    let acao = nvt_ipc::AcaoReversao::SoDeixarDeVigiar;
    let texto = crate::nucleo::motivo_reversao(&origem, acao);
    assert!(!texto.contains("já está como no original"), "{texto}");
    assert!(texto.contains("nada a desfazer do que o nv-tuner gravou"));
}
