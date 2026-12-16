//! Teste real e descartável das correções do driver ([`super::correcao`]) sobre o
//! DRS de verdade, num perfil criado pelo próprio teste. Só roda de propósito,
//! como administrador e com os jogos fechados.
//!
//! **Atenção: grava no driver NVIDIA real**, num perfil próprio, apagado no fim.
//! Ao salvar, o driver também reordena a lista de executáveis de perfis que já
//! existiam.
//!
//! Para rodar só este teste:
//!
//! `cargo test -p nv-tuner --lib -- --ignored correcoes_num_perfil_drs --nocapture`
//!
//! Regras de segurança:
//! - toda escrita do motor passa por [`SoNoPerfilDeTeste`], que derruba o teste
//!   antes de o driver ser tocado em qualquer outro perfil, o global inclusive;
//! - o perfil e o executável levam o PID no nome e não podem existir antes;
//! - o perfil é apagado num `Drop`, também se o teste falhar;
//! - antes e depois, um retrato de todos os perfis do driver, que tem de ser o
//!   mesmo, fora a ordem dos executáveis: essa é contada à parte.
//!
//! A comparação inteira fica num arquivo do TEMP, cujo caminho o teste mostra.
//!
//! Um processo morto no meio não roda o `Drop`: sobra o perfil “FrameTune teste
//! PID”, que se apaga pelo NVIDIA Profile Inspector.

use std::collections::BTreeMap;
use std::io::Write;

use nvt_drs::{
    DriverVersion, GpuInfo, InfoExibicao, NvApi, Profile, ProfileRef, Session, Setting,
    SettingValue,
};

use super::driver::PerfilEncontrado;
use super::testes_reais::{PastaTemporaria, elevado};
use super::*;

/// Setting das correções que só valem no global: num perfil de jogo ela fica.
const SO_NO_GLOBAL: &str = "fxaa";
/// Size Limit do rBAR: QWORD no driver.
const LIMITE_DO_REBAR: &str = "rbar_limite";

/// O que o teste grava no perfil, como um usuário teria gravado: nome no
/// catálogo e valor ruim.
fn gravados() -> [(&'static str, SettingValue); 13] {
    use SettingValue::{Dword, Qword};
    [
        ("rbar", Dword(1)),
        ("rbar_opcoes", Dword(1)),
        // 8 GiB: não cabe em 32 bits.
        (LIMITE_DO_REBAR, Qword(0x2_0000_0000)),
        ("shader_cache", Dword(0)),
        ("shader_cache_tamanho", Dword(0x100)),
        ("aa_modo", Dword(1)),
        ("aa_amostras", Dword(0x10)),
        ("aa_transparencia_ss", Dword(0x23)),
        ("silk_suavizacao", Dword(2)),
        ("optimus_flags", Dword(0)),
        ("optimus_modo", Dword(0)),
        ("optimus_opcoes", Dword(1)),
        (SO_NO_GLOBAL, Dword(1)),
    ]
}

// --- O driver real preso ao perfil de teste --------------------------------

/// [`DrsReal`] com toda escrita presa ao perfil de teste.
struct SoNoPerfilDeTeste<'a> {
    real: DrsReal<'a>,
    nome: String,
    exe: String,
    /// Gravações e remoções de setting que chegaram ao driver.
    escritas: usize,
}

impl SoNoPerfilDeTeste<'_> {
    fn conferir(&mut self, perfil: &ProfileRef) {
        assert_eq!(
            perfil,
            &ProfileRef::Named(self.nome.clone()),
            "só o perfil de teste é gravado"
        );
        self.escritas += 1;
    }
}

impl DriverStore for SoNoPerfilDeTeste<'_> {
    fn versao_driver(&self) -> nvt_drs::Result<DriverVersion> {
        self.real.versao_driver()
    }
    fn gpus(&self) -> nvt_drs::Result<Vec<GpuInfo>> {
        self.real.gpus()
    }
    fn perfil_do_exe(&self, exe: &str) -> nvt_drs::Result<Option<PerfilEncontrado>> {
        self.real.perfil_do_exe(exe)
    }
    fn perfil_existe(&self, nome: &str) -> nvt_drs::Result<bool> {
        self.real.perfil_existe(nome)
    }
    fn nome_canonico(&self, nome: &str) -> nvt_drs::Result<Option<String>> {
        self.real.nome_canonico(nome)
    }
    fn criar_perfil(&mut self, nome: &str) -> nvt_drs::Result<()> {
        assert_eq!(nome, self.nome, "só o perfil de teste é criado");
        self.real.criar_perfil(nome)
    }
    fn criar_aplicacao(&mut self, perfil: &str, exe: &str) -> nvt_drs::Result<()> {
        assert_eq!((perfil, exe), (self.nome.as_str(), self.exe.as_str()));
        self.real.criar_aplicacao(perfil, exe)
    }
    fn ler_setting(&self, perfil: &ProfileRef, id: u32) -> nvt_drs::Result<Option<Setting>> {
        self.real.ler_setting(perfil, id)
    }
    fn gravar_setting(
        &mut self,
        perfil: &ProfileRef,
        id: u32,
        valor: &SettingValue,
    ) -> nvt_drs::Result<()> {
        self.conferir(perfil);
        self.real.gravar_setting(perfil, id, valor)
    }
    fn remover_setting(
        &mut self,
        perfil: &ProfileRef,
        id: u32,
        predefinido_valido: bool,
    ) -> nvt_drs::Result<()> {
        self.conferir(perfil);
        self.real.remover_setting(perfil, id, predefinido_valido)
    }
    fn salvar(&mut self) -> nvt_drs::Result<()> {
        self.real.salvar()
    }
    fn recarregar(&mut self) -> nvt_drs::Result<()> {
        self.real.recarregar()
    }
    fn exibicao(&self) -> InfoExibicao {
        self.real.exibicao()
    }
    fn hags(&self) -> EstadoHags {
        self.real.hags()
    }
}

// --- Retrato do driver -----------------------------------------------------

/// Um perfil como o driver o guarda, com todos os campos que o `nvt-drs` lê.
#[derive(Debug, Clone, PartialEq)]
struct PerfilRetratado {
    predefinido: bool,
    gpu_support: u32,
    num_apps: u32,
    num_settings: u32,
    /// Os executáveis com todos os campos, na ordem em que o driver os enumera.
    apps: Vec<String>,
    /// Todas as settings do perfil, as gravadas pelo usuário e as de fábrica.
    settings: Vec<Setting>,
}

impl PerfilRetratado {
    /// Com os executáveis como conjunto: o `SaveSettings` do driver muda a
    /// ordem em que ele os enumera, sem mudar o perfil.
    fn sem_ordem(&self) -> Self {
        let mut p = self.clone();
        p.apps.sort_unstable();
        p
    }

    fn do_usuario(&self) -> Vec<String> {
        self.settings
            .iter()
            .filter(|x| x.is_user_specified())
            .map(|x| format!("0x{:08X} = {:?}", x.id, x.value))
            .collect()
    }
}

/// Todos os perfis do driver.
struct Retrato {
    global: PerfilRetratado,
    perfis: BTreeMap<String, PerfilRetratado>,
}

fn retratar_um(s: &Session<'_>, p: Profile<'_>) -> nvt_drs::Result<(String, PerfilRetratado)> {
    let info = s.profile_info(p)?;
    let apps = if info.num_apps > 0 {
        s.enum_applications(p)?
            .iter()
            .map(|a| format!("{a:?}"))
            .collect()
    } else {
        Vec::new()
    };
    let mut settings = s.enum_settings(p)?;
    settings.sort_by_key(|x| x.id);
    let retratado = PerfilRetratado {
        predefinido: info.is_predefined,
        gpu_support: info.gpu_support,
        num_apps: info.num_apps,
        num_settings: info.num_settings,
        apps,
        settings,
    };
    Ok((info.name, retratado))
}

/// Só lê, numa sessão nova (o que está no disco).
fn retratar(api: &NvApi) -> nvt_drs::Result<Retrato> {
    let s = Session::open(api)?;
    let mut perfis = BTreeMap::new();
    for p in s.enum_profiles()? {
        let (nome, retratado) = retratar_um(&s, p)?;
        assert!(
            perfis.insert(nome.clone(), retratado).is_none(),
            "dois perfis chamados {nome}"
        );
    }
    let (_, global) = retratar_um(&s, s.base_profile()?)?;
    Ok(Retrato { global, perfis })
}

/// O que mudou de um retrato para o outro.
#[derive(Default)]
struct Comparacao {
    /// Perfis em que só a ordem dos executáveis mudou: não reprova.
    so_ordem: Vec<String>,
    /// Todo o resto, uma entrada por diferença: reprova.
    mudou: Vec<String>,
}

impl Comparacao {
    fn perfil(&mut self, nome: &str, antes: &PerfilRetratado, depois: &PerfilRetratado) {
        if antes == depois {
            return;
        }
        if antes.sem_ordem() == depois.sem_ordem() {
            self.so_ordem.push(nome.to_owned());
        } else {
            self.mudou.push(format!(
                "mudou “{nome}”:\n  antes:  {antes:?}\n  depois: {depois:?}"
            ));
        }
    }

    fn texto(&self) -> String {
        format!(
            "perfis em que só a ordem dos executáveis mudou: {}\n{}\n\noutras diferenças: {}\n{}\n",
            self.so_ordem.len(),
            self.so_ordem.join("\n"),
            self.mudou.len(),
            self.mudou.join("\n")
        )
    }

    /// Grava tudo num arquivo do TEMP, que fica, e mostra o caminho.
    fn gravar(&self) {
        let caminho = std::env::temp_dir().join(format!(
            "frametune-teste-drs-{}-diferencas.txt",
            std::process::id()
        ));
        match std::fs::write(&caminho, self.texto()) {
            Ok(()) => eprintln!("comparação completa em {}", caminho.display()),
            Err(e) => eprintln!("comparação não gravada ({e}):\n{}", self.texto()),
        }
    }
}

fn comparar(antes: &Retrato, depois: &Retrato) -> Comparacao {
    let mut c = Comparacao::default();
    c.perfil("global", &antes.global, &depois.global);
    for (nome, a) in &antes.perfis {
        match depois.perfis.get(nome) {
            None => c.mudou.push(format!("sumiu o perfil “{nome}”: {a:?}")),
            Some(d) => c.perfil(nome, a, d),
        }
    }
    for (nome, d) in &depois.perfis {
        if !antes.perfis.contains_key(nome) {
            c.mudou.push(format!("surgiu o perfil “{nome}”: {d:?}"));
        }
    }
    c
}

/// Mostra o retrato: o global, os jogos detectados e o tipo com que o driver
/// guarda o Size Limit do rBAR.
fn mostrar(api: &NvApi, r: &Retrato, jogos: &[JogoEntrada], limite: u32) {
    let com_valor = r
        .perfis
        .values()
        .filter(|p| !p.do_usuario().is_empty())
        .count();
    println!(
        "--- retrato antes: {} perfis; {com_valor} com valor gravado pelo usuário ---",
        r.perfis.len()
    );
    let apps: usize = r.perfis.values().map(|p| p.apps.len()).sum();
    let do_usuario: usize = r.perfis.values().map(|p| p.do_usuario().len()).sum();
    let incompletos: Vec<&String> = r
        .perfis
        .iter()
        .filter(|(_, p)| {
            p.apps.len() != p.num_apps as usize || p.settings.len() != p.num_settings as usize
        })
        .map(|(nome, _)| nome)
        .collect();
    let sobras = r
        .perfis
        .keys()
        .filter(|n| n.starts_with("FrameTune teste "))
        .count();
    println!("{apps} executáveis; {do_usuario} valores gravados pelo usuário");
    println!("perfis com itens enumerados em número diferente do contado: {incompletos:?}");
    println!("perfis de teste que já existiam: {sobras}");
    println!("global: {:?}", r.global.do_usuario());
    let s = Session::open(api).unwrap();
    for j in jogos {
        match s.find_application(&j.exe).unwrap() {
            None => println!("{} ({}): sem perfil", j.nome, j.exe),
            Some((p, _)) => {
                let perfil = s.profile_info(p).unwrap().name;
                println!(
                    "{} ({}), perfil “{perfil}”: {:?}",
                    j.nome,
                    j.exe,
                    r.perfis[&perfil].do_usuario()
                );
            }
        }
    }
    let mut tipos: BTreeMap<u32, usize> = BTreeMap::new();
    for p in r.perfis.values().chain([&r.global]) {
        for x in p.settings.iter().filter(|x| x.id == limite) {
            *tipos.entry(x.value.type_code()).or_default() += 1;
        }
    }
    println!("0x{limite:08X} já no driver, por código de tipo (4 = QWORD): {tipos:?}");
}

/// O perfil de teste no driver de verdade, apagado (e salvo) no `Drop`.
struct PerfilDescartavel<'a> {
    api: &'a NvApi,
    nome: String,
    antes: Retrato,
    encerrado: bool,
}

impl PerfilDescartavel<'_> {
    /// Apaga o perfil, salva e devolve o que ficou diferente do retrato.
    fn encerrar(&mut self) -> nvt_drs::Result<Comparacao> {
        let s = Session::open(self.api)?;
        if let Some(p) = s.find_profile_by_name(&self.nome)? {
            s.delete_profile(p)?;
            s.save()?;
        }
        self.encerrado = true;
        let c = comparar(&self.antes, &retratar(self.api)?);
        c.gravar();
        Ok(c)
    }
}

impl Drop for PerfilDescartavel<'_> {
    fn drop(&mut self) {
        if self.encerrado {
            return;
        }
        match self.encerrar() {
            Ok(c) => eprintln!(
                "teste interrompido: perfil apagado; {} diferenças além da ordem",
                c.mudou.len()
            ),
            Err(e) => eprintln!(
                "CONFIRA o driver: apague o perfil “{}” pelo NVIDIA Profile Inspector, se existir: {e}",
                self.nome
            ),
        }
    }
}

// --- O teste ---------------------------------------------------------------

/// O que o perfil de teste tem gravado, relido numa sessão nova: id → valor.
fn do_perfil(api: &NvApi, nome: &str) -> BTreeMap<u32, SettingValue> {
    let s = Session::open(api).unwrap();
    let p = s.find_profile_by_name(nome).unwrap().expect("perfil");
    s.enum_settings(p)
        .unwrap()
        .into_iter()
        .map(|x| {
            assert!(x.is_user_specified(), "{x:?}");
            (x.id, x.value)
        })
        .collect()
}

/// [`planejar`] como o app faz, com o perfil de teste como o de um jogo
/// instalado, cortado ao que as correções mexem nele: o resto (o global e as
/// regras que gravam) é descartado antes de chegar a [`aplicar`].
fn planejar_no_teste(
    driver: &SoNoPerfilDeTeste,
    regras: &ConjuntoRegras,
    base: &BaseJogos,
    estado: &Estado,
) -> Diff {
    let jogo = JogoEntrada::new(&driver.nome, &driver.exe);
    let mut diff = planejar(driver, regras, base, estado, &[jogo]).unwrap();
    assert!(diff.ignorados.is_empty(), "{:?}", diff.ignorados);
    assert_eq!(diff.jogos.len(), 1);
    assert_eq!(
        (&diff.jogos[0].perfil, diff.jogos[0].criar),
        (&driver.nome, false)
    );
    let perfil = ProfileRef::Named(driver.nome.clone());
    let fora: Vec<&str> = diff
        .correcoes
        .iter()
        .filter(|c| c.perfil != perfil)
        .map(|c| c.setting.as_str())
        .collect();
    println!(
        "planejar: descartadas {} gravações de regras e as correções de outros perfis {fora:?}",
        diff.mudancas.len()
    );
    diff.mudancas.clear();
    diff.correcoes.retain(|c| c.perfil == perfil);
    diff.reverter.retain(|o| o.perfil == perfil);
    diff
}

#[test]
#[ignore = "grava num perfil descartável do driver NVIDIA (precisa de administrador)"]
fn correcoes_num_perfil_drs_descartavel() {
    if !elevado() {
        return;
    }
    let base = BaseJogos::embutida().unwrap();
    let varredura = varredura::varrer(&base);
    // Como o app: com jogo aberto, nada é gravado.
    if !varredura.abertos.is_empty() {
        let _ = writeln!(
            std::io::stderr(),
            "PULADO, nada foi testado: feche antes {:?}",
            varredura.abertos
        );
        return;
    }
    let api = NvApi::load().unwrap();
    let regras = ConjuntoRegras::embutido().unwrap();
    let id = |nome: &str| regras.catalogo.get(nome).unwrap().id;
    let pid = std::process::id();
    let nome = format!("FrameTune teste {pid}");
    let exe = format!("frametune-teste-{pid}.exe");
    let perfil = ProfileRef::Named(nome.clone());

    let antes = retratar(&api).unwrap();
    mostrar(&api, &antes, &varredura.jogos, id(LIMITE_DO_REBAR));
    {
        let s = Session::open(&api).unwrap();
        assert!(s.find_profile_by_name(&nome).unwrap().is_none(), "{nome}");
        assert!(s.find_application(&exe).unwrap().is_none(), "{exe}");
    }

    // Daqui em diante o perfil pode existir: o `Drop` o apaga.
    let mut guarda = PerfilDescartavel {
        api: &api,
        nome: nome.clone(),
        antes,
        encerrado: false,
    };
    let pasta = PastaTemporaria::nova("drs");
    let caminho = pasta.0.join("nv-tuner.json");
    let mut driver = SoNoPerfilDeTeste {
        real: DrsReal::abrir(&api).unwrap(),
        nome: nome.clone(),
        exe: exe.clone(),
        escritas: 0,
    };

    // 1. Os valores ruins, pelo caminho real.
    driver.criar_perfil(&nome).unwrap();
    driver.criar_aplicacao(&nome, &exe).unwrap();
    let mut gravado = BTreeMap::new();
    for (setting, valor) in gravados() {
        driver
            .gravar_setting(&perfil, id(setting), &valor)
            .unwrap_or_else(|e| panic!("{setting}: {e}"));
        gravado.insert(id(setting), valor);
    }
    driver.salvar().unwrap();
    driver.recarregar().unwrap();
    assert_eq!(do_perfil(&api, &nome), gravado);
    println!("--- gravado em “{nome}” ({exe}) e relido ---");
    for (id, v) in &gravado {
        println!("0x{id:08X} = {v:?}");
    }

    // 2. Planejar e aplicar.
    let mut estado = Estado::default();
    let diff = planejar_no_teste(&driver, &regras, &base, &estado);
    let fxaa = id(SO_NO_GLOBAL);
    let esperadas: Vec<u32> = gravado.keys().copied().filter(|&i| i != fxaa).collect();
    let mut planejadas: Vec<u32> = diff.correcoes.iter().map(|c| c.id).collect();
    planejadas.sort_unstable();
    assert_eq!(planejadas, esperadas);
    assert!(diff.reverter.is_empty());
    println!("--- correções planejadas ---");
    for c in &diff.correcoes {
        assert_eq!((&c.atual, c.para), (&gravado[&c.id], None), "{c:?}");
        println!(
            "{}: {} (0x{:08X}) = {:?}, remover",
            c.regra, c.setting, c.id, c.atual
        );
    }
    let persistir = |e: &Estado| e.salvar(&caminho);
    let r = aplicar(&mut driver, &regras.catalogo, &mut estado, &diff, persistir).unwrap();
    assert_eq!((r.confirmadas, r.falhas), (esperadas.len(), Vec::new()));

    // 3. Saíram; o que o perfil enxerga agora é o de fábrica ou o herdado.
    let ficou = do_perfil(&api, &nome);
    assert_eq!(ficou, BTreeMap::from([(fxaa, SettingValue::Dword(1))]));
    println!(
        "--- depois de aplicar: {} confirmadas; no perfil só ficou o FXAA ---",
        r.confirmadas
    );
    {
        let s = Session::open(&api).unwrap();
        let p = s.find_profile_by_name(&nome).unwrap().expect("perfil");
        for &id in &esperadas {
            let visto = s.get_setting(p, id).unwrap();
            assert!(!visto.as_ref().is_some_and(Setting::is_user_specified));
            match visto {
                None => println!("0x{id:08X}: ausente"),
                Some(x) => println!("0x{id:08X}: {:?} de {:?}", x.value, x.location),
            }
        }
    }
    assert!(planejar_no_teste(&driver, &regras, &base, &estado).vazio());

    // 4. A correção só do global não é testada no global: a mesma remoção, no
    // perfil de teste, com o pedido montado à mão.
    let mut so_fxaa = diff.clone();
    so_fxaa.correcoes = vec![CorrecaoPendente {
        alvo: Alvo::Jogo(nome.clone()),
        perfil: perfil.clone(),
        setting: SO_NO_GLOBAL.into(),
        id: fxaa,
        atual: SettingValue::Dword(1),
        para: None,
        regra: "fxaa-desligado-no-global".into(),
    }];
    let r = aplicar(
        &mut driver,
        &regras.catalogo,
        &mut estado,
        &so_fxaa,
        persistir,
    )
    .unwrap();
    assert_eq!((r.confirmadas, r.falhas), (1, Vec::new()));
    assert_eq!(do_perfil(&api, &nome), BTreeMap::new());
    println!("FXAA removido pela mesma função; perfil sem nada gravado");

    // 5. Desfazer como o app numa execução seguinte: estado lido do disco e
    // sessão nova.
    let (mut estado, erro) = Estado::carregar(&caminho);
    assert_eq!(erro, None);
    assert_eq!(estado.originais.len(), gravado.len());
    driver.recarregar().unwrap();
    let r = desfazer(&mut driver, &regras.catalogo, &mut estado, persistir).unwrap();
    assert_eq!((r.confirmadas, r.falhas), (gravado.len(), Vec::new()));
    assert!(estado.originais.is_empty());
    let voltou = do_perfil(&api, &nome);
    assert_eq!(voltou, gravado);
    println!("--- depois do Desfazer: {} confirmadas ---", r.confirmadas);
    for (id, v) in &voltou {
        println!("0x{id:08X} = {v:?}");
    }
    println!(
        "gravações e remoções que chegaram ao driver: {}, todas em “{nome}”",
        driver.escritas
    );

    // 6. Apagar o perfil e conferir contra o retrato.
    drop(driver);
    let c = guarda.encerrar().unwrap();
    let s = Session::open(&api).unwrap();
    assert!(s.find_profile_by_name(&nome).unwrap().is_none());
    assert!(s.find_application(&exe).unwrap().is_none());
    println!(
        "--- fim: perfil de teste apagado; {} perfis ---",
        s.enum_profiles().unwrap().len()
    );
    println!(
        "perfis em que só a ordem dos executáveis mudou: {} {:?}",
        c.so_ordem.len(),
        c.so_ordem
    );
    assert!(
        c.mudou.is_empty(),
        "{} diferenças além da ordem: {:#?}",
        c.mudou.len(),
        c.mudou
    );
    println!("nada além da ordem mudou: global e demais perfis iguais ao retrato");
}
