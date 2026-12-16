//! Testes das correções do driver sobre o [`DriverFalso`], com as regras
//! embutidas.

use nvt_drs::{ProfileRef, SettingValue};

use super::falso::DriverFalso;
use super::*;
use crate::nucleo::{BASE_TOML, SETTINGS_TOML};

const CS2: &str = "Counter-Strike 2";

fn regras() -> ConjuntoRegras {
    ConjuntoRegras::embutido().unwrap()
}

fn id(nome: &str) -> u32 {
    regras().catalogo.get(nome).unwrap().id
}

fn jogos() -> Vec<JogoEntrada> {
    vec![JogoEntrada::new(CS2, "cs2.exe")]
}

fn jogo() -> ProfileRef {
    ProfileRef::Named(CS2.into())
}

/// Driver com o perfil da NVIDIA do CS2, com estes predefinidos.
fn driver(predefinidos: &[(&str, u32)]) -> DriverFalso {
    let d = DriverFalso::turing();
    let p: Vec<(u32, u32)> = predefinidos.iter().map(|&(n, v)| (id(n), v)).collect();
    d.adicionar_perfil_predefinido(CS2, &["cs2.exe"], &p);
    d
}

fn planejar_(d: &DriverFalso, regras: &ConjuntoRegras, e: &Estado) -> Diff {
    planejar(d, regras, &BaseJogos::embutida().unwrap(), e, &jogos()).unwrap()
}

fn aplicar_com(d: &mut DriverFalso, regras: &ConjuntoRegras, e: &mut Estado) -> Resultado {
    let diff = planejar_(d, regras, e);
    let r = aplicar(d, &regras.catalogo, e, &diff, |_| Ok(())).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    r
}

fn aplicar_(d: &mut DriverFalso, e: &mut Estado) -> Resultado {
    aplicar_com(d, &regras(), e)
}

fn desfazer_(d: &mut DriverFalso, e: &mut Estado) {
    let r = desfazer(d, &regras().catalogo, e, |_| Ok(())).unwrap();
    assert!(r.falhas.is_empty(), "{:?}", r.falhas);
    assert!(e.originais.is_empty());
}

/// (perfil, setting) das correções pedidas.
fn pedidas(d: &DriverFalso) -> Vec<(ProfileRef, String)> {
    planejar_(d, &regras(), &Estado::default())
        .correcoes
        .into_iter()
        .map(|c| (c.perfil, c.setting))
        .collect()
}

/// Um valor de uma setting e onde as regras o corrigem.
struct Caso {
    setting: &'static str,
    ruins: &'static [u32],
    bons: &'static [u32],
    global: bool,
    jogos: bool,
}

fn casos() -> Vec<Caso> {
    let caso = |setting, ruins, bons, global, jogos| Caso {
        setting,
        ruins,
        bons,
        global,
        jogos,
    };
    vec![
        caso("rbar", &[1], &[0], true, true),
        caso("shader_cache", &[0], &[1], false, true),
        caso(
            "shader_cache_tamanho",
            &[0, 0x80, 0x100, 0x200, 0x400],
            &[0x1000, 0x2800, 0x4000, 0x19000, u32::MAX],
            true,
            true,
        ),
        caso("aa_modo", &[1, 2], &[0], false, true),
        caso(
            "aa_transparencia_ss",
            &[0x23, 0x14, 0x34, 0x28, 0x114],
            &[0, 0x100],
            true,
            true,
        ),
        caso("fxaa", &[1], &[0], true, false),
        caso("silk_suavizacao", &[2, 3], &[0, 1, 4], true, true),
        caso("optimus_modo", &[0], &[1, 2, 0x10, 0x11], false, true),
        caso("optimus_flags", &[0], &[1, 2, 0x10, 0x11], false, true),
    ]
}

/// Perfis em que o caso é corrigido.
fn perfis_de(c: &Caso) -> Vec<ProfileRef> {
    [(c.global, ProfileRef::Base), (c.jogos, jogo())]
        .into_iter()
        .filter_map(|(vale, p)| vale.then_some(p))
        .collect()
}

#[test]
fn corrige_o_gravado_e_o_desfazer_o_devolve() {
    for c in casos() {
        for perfil in perfis_de(&c) {
            for &ruim in c.ruins {
                let caso = format!("{} = {ruim:#x} em {perfil:?}", c.setting);
                let mut d = driver(&[]);
                d.mudar_pelo_usuario(&perfil, id(c.setting), ruim);
                assert_eq!(pedidas(&d), [(perfil.clone(), c.setting.into())], "{caso}");
                let mut e = Estado::default();
                aplicar_(&mut d, &mut e);
                assert_eq!(d.valor_proprio(&perfil, id(c.setting)), None, "{caso}");
                // Corrigido: nada a corrigir de novo nem a voltar.
                let depois = planejar_(&d, &regras(), &e);
                assert!(depois.vazio(), "{caso}: {depois:?}");
                let gravacoes = d.gravacoes();
                assert_eq!(aplicar_(&mut d, &mut e), Resultado::default(), "{caso}");
                assert_eq!(d.gravacoes(), gravacoes, "{caso}");
                desfazer_(&mut d, &mut e);
                assert_eq!(
                    d.valor_proprio(&perfil, id(c.setting)),
                    Some(SettingValue::Dword(ruim)),
                    "{caso}"
                );
            }
        }
    }
}

#[test]
fn valor_bom_ausente_ou_em_outro_tipo_de_perfil_fica() {
    assert_eq!(pedidas(&driver(&[])), []);
    for c in casos() {
        for perfil in [ProfileRef::Base, jogo()] {
            let corrigido = perfis_de(&c).contains(&perfil);
            let valores = if corrigido { c.bons } else { c.ruins };
            for &v in valores {
                let d = driver(&[]);
                d.mudar_pelo_usuario(&perfil, id(c.setting), v);
                assert_eq!(pedidas(&d), [], "{} = {v:#x} em {perfil:?}", c.setting);
            }
        }
    }
}

#[test]
fn predefinido_da_nvidia_igual_ao_ruim_fica() {
    let d = driver(&[
        ("rbar", 1),
        ("shader_cache", 0),
        ("shader_cache_tamanho", 0x80),
        ("aa_modo", 1),
        ("aa_transparencia_ss", 0x14),
        ("silk_suavizacao", 2),
        ("optimus_modo", 0),
        ("optimus_flags", 0),
    ]);
    assert_eq!(pedidas(&d), []);
}

#[test]
fn valor_herdado_do_global_nao_vira_correcao_no_jogo() {
    let d = driver(&[]);
    d.mudar_pelo_usuario(&ProfileRef::Base, id("silk_suavizacao"), 3);
    assert_eq!(pedidas(&d), [(ProfileRef::Base, "silk_suavizacao".into())]);
}

#[test]
fn rbar_compara_com_a_fabrica_de_cada_perfil() {
    let rbar = id("rbar");
    for (predefinido, gravado, corrige) in [
        (Some(0), 1, true),
        (Some(1), 0, true),
        (None, 1, true),
        (None, 0, false),
    ] {
        let caso = format!("predefinido {predefinido:?}, gravado {gravado}");
        let mut d = driver(
            &predefinido
                .map(|v| ("rbar", v))
                .into_iter()
                .collect::<Vec<_>>(),
        );
        d.mudar_pelo_usuario(&jogo(), rbar, gravado);
        assert_eq!(!pedidas(&d).is_empty(), corrige, "{caso}");
        let mut e = Estado::default();
        aplicar_(&mut d, &mut e);
        let esperado = if corrige { predefinido } else { Some(gravado) };
        assert_eq!(d.valor(&jogo(), rbar), esperado, "{caso}");
        desfazer_(&mut d, &mut e);
        assert_eq!(d.valor(&jogo(), rbar), Some(gravado), "{caso}");
    }
}

#[test]
fn rbar_leva_junto_as_opcoes_e_o_limite_gravados() {
    let [rbar, opcoes, limite] = ["rbar", "rbar_opcoes", "rbar_limite"].map(id);
    for perfil in [ProfileRef::Base, jogo()] {
        let mut d = driver(&[]);
        // Size Limit é QWORD no driver.
        let grande = SettingValue::Qword(0x2_0000_0000);
        d.mudar_pelo_usuario(&perfil, rbar, 1);
        d.mudar_pelo_usuario(&perfil, opcoes, 1);
        d.mudar_pelo_usuario_valor(&perfil, limite, grande.clone());
        assert_eq!(pedidas(&d).len(), 3, "{perfil:?}");
        let mut e = Estado::default();
        aplicar_(&mut d, &mut e);
        for i in [rbar, opcoes, limite] {
            assert_eq!(d.valor_proprio(&perfil, i), None, "{perfil:?} {i:#x}");
        }
        assert!(planejar_(&d, &regras(), &e).vazio());
        desfazer_(&mut d, &mut e);
        assert_eq!(d.valor(&perfil, rbar), Some(1));
        assert_eq!(d.valor(&perfil, opcoes), Some(1));
        assert_eq!(d.valor_proprio(&perfil, limite), Some(grande));
    }
    // Sozinhos, ou junto de um rBAR no valor de fábrica, ficam.
    let d = driver(&[("rbar", 1)]);
    d.mudar_pelo_usuario(&jogo(), opcoes, 1);
    d.mudar_pelo_usuario_valor(&jogo(), limite, SettingValue::Qword(0x4000_0000));
    assert_eq!(pedidas(&d), []);
}

#[test]
fn aa_e_optimus_levam_o_conjunto_junto() {
    for (decide, ruim, junto) in [
        ("aa_modo", 2, &["aa_amostras"][..]),
        ("optimus_modo", 0, &["optimus_flags", "optimus_opcoes"][..]),
    ] {
        let mut d = driver(&[]);
        for &n in junto {
            d.mudar_pelo_usuario(&jogo(), id(n), 0x10);
        }
        // Sozinhos, ficam.
        assert_eq!(pedidas(&d), [], "{decide}");
        d.mudar_pelo_usuario(&jogo(), id(decide), ruim);
        assert_eq!(pedidas(&d).len(), 1 + junto.len(), "{decide}");
        let antes = d.proprias(&jogo());
        let mut e = Estado::default();
        aplicar_(&mut d, &mut e);
        assert!(d.proprias(&jogo()).is_empty(), "{decide}");
        desfazer_(&mut d, &mut e);
        assert_eq!(d.proprias(&jogo()), antes, "{decide}");
    }
}

#[test]
fn as_duas_settings_do_optimus_na_integrada_saem_uma_vez_cada() {
    let mut d = driver(&[]);
    for n in ["optimus_modo", "optimus_flags"] {
        d.mudar_pelo_usuario(&jogo(), id(n), 0);
    }
    assert_eq!(
        pedidas(&d),
        [
            (jogo(), "optimus_modo".into()),
            (jogo(), "optimus_flags".into())
        ]
    );
    let antes = d.proprias(&jogo());
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e);
    assert!(d.proprias(&jogo()).is_empty());
    desfazer_(&mut d, &mut e);
    assert_eq!(d.proprias(&jogo()), antes);
}

#[test]
fn jogo_sem_perfil_nao_ganha_perfil() {
    let mut d = DriverFalso::turing();
    d.mudar_pelo_usuario(&ProfileRef::Base, id("fxaa"), 1);
    let mut e = Estado::default();
    let diff = planejar_(&d, &regras(), &e);
    assert!(diff.correcoes.iter().all(|c| c.alvo == Alvo::Global));
    aplicar_(&mut d, &mut e);
    assert!(d.perfis().is_empty());
    assert!(e.perfis_criados.is_empty());
}

#[test]
fn convive_com_as_regras_que_gravam_o_global() {
    let [aa, cache] = ["aa_modo", "shader_cache"].map(id);
    let mut d = driver(&[]);
    for perfil in [ProfileRef::Base, jogo()] {
        d.mudar_pelo_usuario(&perfil, aa, 1);
        d.mudar_pelo_usuario(&perfil, cache, 0);
    }
    let mut e = Estado::default();
    let diff = planejar_(&d, &regras(), &e);
    // No global, a regra grava; no jogo, a correção remove.
    assert!(diff.correcoes.iter().all(|c| c.perfil == jogo()));
    for i in [aa, cache] {
        assert!(diff.mudancas.iter().any(|m| m.mudanca.id == i));
        assert!(diff.mudancas.iter().all(|m| m.perfil == ProfileRef::Base));
    }
    assert_eq!(diff.pendentes(&Alvo::Jogo(CS2.into())), 2);
    aplicar_(&mut d, &mut e);
    assert_eq!(d.valor(&ProfileRef::Base, aa), Some(0));
    assert_eq!(d.valor(&ProfileRef::Base, cache), Some(1));
    // O jogo herda o global já certo.
    assert_eq!(d.valor(&jogo(), aa), Some(0));
    assert_eq!(d.valor(&jogo(), cache), Some(1));
    assert!(planejar_(&d, &regras(), &e).vazio());
    desfazer_(&mut d, &mut e);
    for perfil in [ProfileRef::Base, jogo()] {
        assert_eq!(d.valor(&perfil, aa), Some(1), "{perfil:?}");
        assert_eq!(d.valor(&perfil, cache), Some(0), "{perfil:?}");
    }
}

#[test]
fn gravado_de_novo_e_corrigido_e_o_desfazer_volta_ao_primeiro() {
    let silk = id("silk_suavizacao");
    let mut d = driver(&[]);
    d.mudar_pelo_usuario(&jogo(), silk, 2);
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e);
    d.mudar_pelo_usuario(&jogo(), silk, 3);
    aplicar_(&mut d, &mut e);
    assert_eq!(d.valor_proprio(&jogo(), silk), None);
    desfazer_(&mut d, &mut e);
    assert_eq!(d.valor(&jogo(), silk), Some(2));
}

#[test]
fn correcao_que_sai_das_regras_devolve_o_valor() {
    let fxaa = id("fxaa");
    let mut d = driver(&[]);
    d.mudar_pelo_usuario(&ProfileRef::Base, fxaa, 1);
    let mut e = Estado::default();
    aplicar_(&mut d, &mut e);
    let mut sem = regras();
    sem.correcoes.clear();
    aplicar_com(&mut d, &sem, &mut e);
    assert_eq!(d.valor(&ProfileRef::Base, fxaa), Some(1));
    assert!(e.original(&ProfileRef::Base, fxaa).is_none());
}

#[test]
fn correcao_pode_gravar_um_valor() {
    let teste = r#"
versao_schema = 1
[[correcao]]
id = "grava-do-teste"
descricao = "teste"
perfis = ["global"]
setting = "fxaa"
ruim = { igual = [1] }
gravar = "off"
motivo = "m"
evidencia = "e"
"#;
    let regras = ConjuntoRegras::from_toml(SETTINGS_TOML, &[("teste.toml", teste)]).unwrap();
    let fxaa = id("fxaa");
    let mut d = driver(&[]);
    d.mudar_pelo_usuario(&ProfileRef::Base, fxaa, 1);
    let mut e = Estado::default();
    let r = aplicar_com(&mut d, &regras, &mut e);
    assert_eq!(r.confirmadas, 1);
    assert_eq!(
        d.valor_proprio(&ProfileRef::Base, fxaa),
        Some(SettingValue::Dword(0))
    );
    // O valor gravado pela correção é bom: nada a fazer nem a voltar.
    assert!(planejar_(&d, &regras, &e).vazio());
    desfazer_(&mut d, &mut e);
    assert_eq!(d.valor(&ProfileRef::Base, fxaa), Some(1));
}

#[test]
fn original_salvo_antes_de_corrigir() {
    let mut d = driver(&[]);
    d.mudar_pelo_usuario(&jogo(), id("fxaa"), 1);
    d.mudar_pelo_usuario(&jogo(), id("silk_suavizacao"), 3);
    let mut e = Estado::default();
    let diff = planejar_(&d, &regras(), &e);
    let espiao = d.clone();
    let mut primeiro = None;
    aplicar(&mut d, &regras().catalogo, &mut e, &diff, |est| {
        primeiro.get_or_insert((
            espiao.gravacoes(),
            est.original(&jogo(), id("silk_suavizacao")).cloned(),
        ));
        Ok(())
    })
    .unwrap();
    let (gravacoes, original) = primeiro.unwrap();
    assert_eq!(gravacoes, 0);
    assert_eq!(original.and_then(|o| o.valor), Some(SettingValue::Dword(3)));
}

#[test]
fn erro_ao_ler_o_perfil_do_jogo_nao_trava_o_global() {
    let d = driver(&[]);
    d.mudar_pelo_usuario(&ProfileRef::Base, id("fxaa"), 1);
    d.falhar_leitura_de(CS2);
    // Sem regra por jogo, só as correções leem o perfil do jogo.
    let regras = ConjuntoRegras::from_toml(SETTINGS_TOML, &[("base.toml", BASE_TOML)]).unwrap();
    let diff = planejar_(&d, &regras, &Estado::default());
    assert_eq!(diff.correcoes.len(), 1);
    assert_eq!(diff.ignorados.len(), 1, "{:?}", diff.ignorados);
    assert!(diff.ignorados[0].starts_with(CS2), "{:?}", diff.ignorados);
}
