//! Testes do motor sobre o [`DriverFalso`].

use std::cell::RefCell;

use nvt_drs::ProfileRef;

use super::falso::DriverFalso;
use super::*;
use crate::nucleo::{Api, BASE_TOML, SETTINGS_TOML, Versao};

/// Regras por jogo que a 0.14.0 tirou (energia e DLSS). A base atual não tem
/// regra por jogo, mas o motor continua suportando: os testes dos perfis de
/// jogo usam estas.
const POR_JOGO_REMOVIDAS: &str = r#"
versao_schema = 1

[[regra]]
id = "energia-do-teste"
descricao = "teste"
status = "estavel"
escopo = "por_jogo"
impacto_visual = "nenhum"
motivo = "m"
evidencia = "e"
[regra.quando]
jogo_competitivo = true
[regra.aplicar]
energia = "desempenho_maximo"

[[regra]]
id = "dlss-do-teste"
descricao = "teste"
status = "estavel"
escopo = "por_jogo"
impacto_visual = "leve"
motivo = "m"
evidencia = "e"
[regra.quando]
jogo_dlss = true
[regra.aplicar]
dlss_override = "on"
dlss_perfil_preset = "personalizado"
dlss_preset = "e"
"#;

/// Ajustes do perfil global que a 0.14.0 tirou.
const GLOBAIS_REMOVIDAS: &str = r#"
versao_schema = 1

[[regra]]
id = "globais-do-teste"
descricao = "teste"
status = "estavel"
escopo = "global"
impacto_visual = "leve"
motivo = "m"
evidencia = "e"
[regra.aplicar]
filtragem_qualidade = "alto_desempenho"
indicador_vrr = "off"
indicador_mfaa = "off"
indicador_triple_buffering = "off"
"#;

/// Regras embutidas mais as por jogo do teste.
fn regras() -> ConjuntoRegras {
    let arquivos = [("base.toml", BASE_TOML), ("jogo.toml", POR_JOGO_REMOVIDAS)];
    ConjuntoRegras::from_toml(SETTINGS_TOML, &arquivos).unwrap()
}

fn base() -> BaseJogos {
    BaseJogos::embutida().unwrap()
}

fn id(nome: &str) -> u32 {
    regras().catalogo.get(nome).unwrap().id
}

/// Jogo com DLSS (casa a regra de DLSS do teste).
fn jogo_dlss() -> JogoEntrada {
    let mut j = JogoEntrada::new("WARDOGS", "wardogs.exe");
    j.api = Api::Dx12;
    j.dlss = Some(Versao::new(310, 6, 0, 0));
    j
}

fn planejar_(d: &DriverFalso, e: &Estado, jogos: &[JogoEntrada]) -> Diff {
    planejar(d, &regras(), &base(), e, jogos).unwrap()
}

fn aplicar_(d: &mut DriverFalso, e: &mut Estado, jogos: &[JogoEntrada]) -> Resultado {
    let diff = planejar_(d, e, jogos);
    aplicar(d, &regras().catalogo, e, &diff, |_| Ok(())).unwrap()
}

#[test]
fn aplicar_duas_vezes_nao_grava_na_segunda() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    let r = aplicar_(&mut d, &mut e, &[jogo_dlss()]);
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert!(r.confirmadas > 0);
    let gravacoes = d.gravacoes();
    let diff = planejar_(&d, &e, &[jogo_dlss()]);
    assert!(diff.vazio(), "{:?}", diff.mudancas);
    let r = aplicar(&mut d, &regras().catalogo, &mut e, &diff, |_| Ok(())).unwrap();
    assert_eq!(r, Resultado::default());
    assert_eq!(d.gravacoes(), gravacoes);
}

#[test]
fn cria_perfil_para_jogo_sem_perfil() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e, &[jogo_dlss()]);
    assert!(d.perfis().iter().any(|p| p == "WARDOGS"));
    assert_eq!(d.apps("WARDOGS"), ["wardogs.exe"]);
    assert!(e.criado_pelo_app("WARDOGS"));
    let perfil = ProfileRef::Named("WARDOGS".into());
    assert!(d.valor(&perfil, id("dlss_preset")).is_some());
}

#[test]
fn mudanca_feita_por_fora_e_sobrescrita() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e, &[]);
    let vsync = id("vsync");
    let esperado = d.valor(&ProfileRef::Base, vsync);
    d.mudar_pelo_usuario(&ProfileRef::Base, vsync, 0x4781_4940);
    let r = aplicar_(&mut d, &mut e, &[]);
    assert!(r.falhas.is_empty());
    assert_eq!(d.valor(&ProfileRef::Base, vsync), esperado);
}

#[test]
fn desfazer_volta_ao_original_e_desliga() {
    let mut d = DriverFalso::turing();
    let shader = id("shader_cache");
    // Um valor da pessoa antes do app e um ajuste que não existia.
    d.mudar_pelo_usuario(&ProfileRef::Base, shader, 1);
    let antes = d.proprias(&ProfileRef::Base);
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e, &[jogo_dlss()]);
    assert_ne!(d.proprias(&ProfileRef::Base), antes);

    let r = desfazer(&mut d, &regras().catalogo, &mut e, |_| Ok(())).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert_eq!(d.proprias(&ProfileRef::Base), antes);
    assert!(d.proprias(&ProfileRef::Named("WARDOGS".into())).is_empty());
    assert!(!e.ligado);
    assert!(e.originais.is_empty());

    // Desligado: nada é gravado.
    let gravacoes = d.gravacoes();
    let r = aplicar_(&mut d, &mut e, &[jogo_dlss()]);
    assert_eq!(r, Resultado::default());
    assert_eq!(d.gravacoes(), gravacoes);
}

#[test]
fn originais_sao_salvos_antes_de_gravar_no_driver() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    let diff = planejar_(&d, &e, &[jogo_dlss()]);
    let espiao = d.clone();
    let vistos = RefCell::new(Vec::new());
    aplicar(&mut d, &regras().catalogo, &mut e, &diff, |est| {
        vistos
            .borrow_mut()
            .push((espiao.gravacoes(), est.originais.len()));
        Ok(())
    })
    .unwrap();
    let vistos = vistos.into_inner();
    assert_eq!(vistos[0], (0, diff.mudancas.len()));
}

#[test]
fn falha_ao_persistir_nao_toca_no_driver() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    let diff = planejar_(&d, &e, &[]);
    let r = aplicar(&mut d, &regras().catalogo, &mut e, &diff, |_| {
        Err("disco cheio".into())
    });
    assert!(r.is_err());
    assert_eq!(d.gravacoes(), 0);
}

#[test]
fn ajuste_que_sai_do_plano_volta_ao_original() {
    let mut d = DriverFalso::turing();
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e, &[jogo_dlss()]);
    let perfil = ProfileRef::Named("WARDOGS".into());
    assert!(d.valor(&perfil, id("dlss_preset")).is_some());
    // O jogo deixou de ter DLSS (ex.: atualização): a regra de DLSS sai do plano.
    let mut sem_dlss = jogo_dlss();
    sem_dlss.dlss = None;
    let r = aplicar_(&mut d, &mut e, &[sem_dlss]);
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert!(!d.proprias(&perfil).contains_key(&id("dlss_preset")));
    assert!(e.original(&perfil, id("dlss_preset")).is_none());
}

/// Quem vem da 0.13.0 tem gravados ajustes de regras que saíram. Eles voltam
/// ao original no perfil global e nos perfis de jogo; para isso as settings
/// continuam no catálogo.
#[test]
fn ajustes_de_regras_removidas_voltam_ao_original() {
    let antigas = ConjuntoRegras::from_toml(
        SETTINGS_TOML,
        &[
            ("base.toml", BASE_TOML),
            ("jogo.toml", POR_JOGO_REMOVIDAS),
            ("global.toml", GLOBAIS_REMOVIDAS),
        ],
    )
    .unwrap();
    let atuais = ConjuntoRegras::embutido().unwrap();
    let mut d = DriverFalso::turing();
    let energia = id("energia");
    d.adicionar_perfil_predefinido("Counter-Strike 2", &["cs2.exe"], &[(energia, 0)]);
    let cs2 = ProfileRef::Named("Counter-Strike 2".into());
    let wardogs = ProfileRef::Named("WARDOGS".into());
    // Um valor que a pessoa já tinha antes do app.
    d.mudar_pelo_usuario(&ProfileRef::Base, id("indicador_mfaa"), 1);
    let jogos = [JogoEntrada::new("Counter-Strike 2", "cs2.exe"), jogo_dlss()];
    let mut e = Estado::default();
    let diff = planejar(&d, &antigas, &base(), &e, &jogos).unwrap();
    aplicar(&mut d, &antigas.catalogo, &mut e, &diff, |_| Ok(())).unwrap();
    assert_eq!(d.valor(&cs2, energia), Some(1));
    assert!(d.proprias(&wardogs).contains_key(&id("dlss_preset")));
    assert_eq!(d.valor(&ProfileRef::Base, id("indicador_mfaa")), Some(0));

    // Atualizou o app: nada muda nos jogos, só há o que devolver.
    let diff = planejar(&d, &atuais, &base(), &e, &jogos).unwrap();
    assert!(diff.mudancas.is_empty(), "{:?}", diff.mudancas);
    assert!(!diff.vazio());
    let r = aplicar(&mut d, &atuais.catalogo, &mut e, &diff, |_| Ok(())).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);

    assert_eq!(d.valor(&ProfileRef::Base, id("indicador_mfaa")), Some(1));
    for nome in [
        "filtragem_qualidade",
        "indicador_vrr",
        "indicador_triple_buffering",
    ] {
        let global = d.proprias(&ProfileRef::Base);
        assert!(!global.contains_key(&id(nome)), "{nome}");
        assert!(e.original(&ProfileRef::Base, id(nome)).is_none(), "{nome}");
    }
    // Perfil da NVIDIA volta ao predefinido; o criado pelo app fica vazio.
    assert_eq!(d.valor(&cs2, energia), Some(0));
    assert!(d.proprias(&wardogs).is_empty());
    assert!(e.originais.iter().all(|o| o.perfil == ProfileRef::Base));
    assert!(planejar(&d, &atuais, &base(), &e, &jogos).unwrap().vazio());
}

#[test]
fn erro_num_jogo_nao_derruba_os_outros() {
    let mut d = DriverFalso::turing();
    let e = Estado::default();
    let ruim = JogoEntrada::new("Ruim", "");
    let diff = planejar_(&d, &e, &[ruim, jogo_dlss()]);
    assert_eq!(diff.ignorados.len(), 1);
    assert_eq!(diff.jogos.len(), 1);
    d.falhar_gravacao_de(&[id("dlss_preset")]);
    let mut e = e;
    let r = aplicar(&mut d, &regras().catalogo, &mut e, &diff, |_| Ok(())).unwrap();
    assert_eq!(r.falhas.len(), 1);
    assert!(r.confirmadas > 0);
}

#[test]
fn falha_ao_salvar_no_driver_e_erro() {
    let mut d = DriverFalso::turing();
    d.falhar_salvar(true);
    let mut e = Estado::default();
    let diff = planejar_(&d, &e, &[]);
    assert!(aplicar(&mut d, &regras().catalogo, &mut e, &diff, |_| Ok(())).is_err());
    assert!(d.proprias(&ProfileRef::Base).is_empty());
}

#[test]
fn perfil_da_nvidia_volta_ao_predefinido() {
    let mut d = DriverFalso::turing();
    let energia = id("energia");
    // Perfil da NVIDIA para o CS2, com um valor predefinido de energia.
    d.adicionar_perfil_predefinido("Counter-Strike 2", &["cs2.exe"], &[(energia, 0)]);
    let perfil = ProfileRef::Named("Counter-Strike 2".into());
    let mut e = Estado::default();
    aplicar_(
        &mut d,
        &mut e,
        &[JogoEntrada::new("Counter-Strike 2", "cs2.exe")],
    );
    assert_ne!(d.valor(&perfil, energia), Some(0));
    assert!(
        d.perfis()
            .iter()
            .all(|p| p != "Counter-Strike 2 (nv-tuner)")
    );
    desfazer(&mut d, &regras().catalogo, &mut e, |_| Ok(())).unwrap();
    assert_eq!(d.valor(&perfil, energia), Some(0));
}
