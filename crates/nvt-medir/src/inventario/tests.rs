//! Testes do inventário (sem driver: o `Driver` é montado à mão).

use super::*;

const H: &str = r#"
#define VSYNCMODE_STRING                           L"Vertical Sync"
#define PRERENDERLIMIT_STRING                      L"Maximum pre-rendered frames"
#define CUDA_EXCLUDED_GPUS_STRING                  L"List of disabled GPUs"
#define    CUDA_EXCLUDED_GPUS_NONE                 L"none"
#define    CUDA_EXCLUDED_GPUS_ENV_VAR              L"CUDA_X"
#define    CUDA_EXCLUDED_GPUS_DEFAULT CUDA_EXCLUDED_GPUS_NONE

enum ESetting {
    VSYNCMODE_ID                                  = 0x00A879CF,
    PRERENDERLIMIT_ID                             = 0x007BA09E,
    CUDA_EXCLUDED_GPUS_ID                         = 0x105A8BBD,
    TOTAL_SETTING_NUM = 3,
    INVALID_SETTING_ID = 0xFFFFFFFF
};

enum EValues_VSYNCMODE {
    VSYNCMODE_PASSIVE                                    = 0x60925292,
    VSYNCMODE_FORCEOFF                                   = 0x08416747U, // comentário
    VSYNCMODE_NUM_VALUES = 2,
    VSYNCMODE_DEFAULT = VSYNCMODE_PASSIVE
};

enum EValues_PRERENDERLIMIT {
    PRERENDERLIMIT_MIN                                   = 0x00,
    PRERENDERLIMIT_MAX                                   = 0xff,
    PRERENDERLIMIT_APP_CONTROLLED                        = 0x00,
    PRERENDERLIMIT_NUM_VALUES = 3,
    PRERENDERLIMIT_DEFAULT = PRERENDERLIMIT_APP_CONTROLLED
};
"#;

const CSN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<CustomSettingNames>
  <Settings>
    <!-- <CustomSetting><UserfriendlyName>Comentado</UserfriendlyName><HexSettingID>0x0BADBAD0</HexSettingID></CustomSetting> -->
    <CustomSetting>
      <UserfriendlyName>Ultra Low Latency - CPL State</UserfriendlyName>
      <HexSettingID>0x0005F543</HexSettingID>
      <GroupName>2 - Sync &amp; Refresh</GroupName>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>Off</UserfriendlyName>
          <HexValue>0x00000000</HexValue>
        </CustomSettingValue>
        <CustomSettingValue>
          <UserfriendlyName>Ultra &lt;2&gt;</UserfriendlyName>
          <HexValue>0x00000002</HexValue>
        </CustomSettingValue>
      </SettingValues>
      <SettingMasks />
    </CustomSetting>
    <CustomSetting>
      <UserfriendlyName>Fantasma</UserfriendlyName>
      <HexSettingID>0x0FA57A5A</HexSettingID>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>On</UserfriendlyName>
          <HexValue>0x00000001</HexValue>
        </CustomSettingValue>
      </SettingValues>
    </CustomSetting>
    <CustomSetting>
      <UserfriendlyName>Ultra Low Latency - CPL State (repetido)</UserfriendlyName>
      <HexSettingID>0x0005F543</HexSettingID>
      <SettingValues />
    </CustomSetting>
  </Settings>
</CustomSettingNames>
"#;

const REF: &str = r#"<CustomSettingNames><Settings>
    <CustomSetting>
      <UserfriendlyName>Oculta com nome</UserfriendlyName>
      <HexSettingID>0x00031DFE</HexSettingID>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>Ligado pelo ref</UserfriendlyName>
          <HexValue>0x00000007</HexValue>
        </CustomSettingValue>
      </SettingValues>
    </CustomSetting>
    <CustomSetting>
      <UserfriendlyName>So no ref</UserfriendlyName>
      <HexSettingID>0x0000AAAA</HexSettingID>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>X</UserfriendlyName>
          <HexValue>0x00000001</HexValue>
        </CustomSettingValue>
      </SettingValues>
    </CustomSetting>
    <CustomSetting>
      <UserfriendlyName>Sem valor citavel</UserfriendlyName>
      <HexSettingID>0x0000BBBB</HexSettingID>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>0x00000003</UserfriendlyName>
          <HexValue>0x00000003</HexValue>
        </CustomSettingValue>
        <CustomSettingValue>
          <UserfriendlyName>50 [Default]</UserfriendlyName>
          <HexValue>0x00000032</HexValue>
        </CustomSettingValue>
      </SettingValues>
    </CustomSetting>
    <CustomSetting>
      <UserfriendlyName>Com valor nomeado so no ref</UserfriendlyName>
      <HexSettingID>0x0000DDDD</HexSettingID>
      <SettingValues>
        <CustomSettingValue>
          <UserfriendlyName>Low [Default]</UserfriendlyName>
          <HexValue>0x00000000</HexValue>
        </CustomSettingValue>
        <CustomSettingValue>
          <UserfriendlyName>Value 0x00000004</UserfriendlyName>
          <HexValue>0x00000004</HexValue>
        </CustomSettingValue>
        <CustomSettingValue>
          <UserfriendlyName>Off</UserfriendlyName>
          <HexValue>0x00000005</HexValue>
        </CustomSettingValue>
      </SettingValues>
    </CustomSetting>
</Settings></CustomSettingNames>"#;

#[test]
fn sha256_vetores_fips() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // 1 000 000 × 'a' (vetor longo do FIPS 180-2).
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn le_o_h() {
    let h = ler_h(H).expect("h");
    assert_eq!(h.len(), 3);
    let v = &h[&0x00A8_79CF];
    assert_eq!(v.nome, "Vertical Sync");
    assert_eq!(v.simbolo, "VSYNCMODE");
    assert_eq!(
        v.valores,
        vec![
            (Valor::Dword(0x6092_5292), "PASSIVE".into()),
            (Valor::Dword(0x0841_6747), "FORCEOFF".into()),
        ]
    );
    // MIN/MAX também são membros do enum (o .h os cita como valores).
    assert_eq!(h[&0x007B_A09E].valores.len(), 3);
    // Setting de texto: os #define do macro, sem _STRING/_ENV_VAR/_DEFAULT simbólico.
    assert_eq!(
        h[&0x105A_8BBD].valores,
        vec![(Valor::Texto("none".into()), "NONE".into())]
    );
    assert!(ler_h("nada").is_err());
}

#[test]
fn le_o_xml_sem_comentarios_e_com_entidades() {
    let x = ler_xml(CSN).expect("xml");
    assert_eq!(
        x.len(),
        2,
        "o comentado não entra; o repetido fica o primeiro"
    );
    let c = &x[&0x0005_F543];
    assert_eq!(c.nome, "Ultra Low Latency - CPL State");
    assert_eq!(c.grupo, "2 - Sync & Refresh");
    assert_eq!(
        c.valores,
        vec![
            (Valor::Dword(0), "Off".into()),
            (Valor::Dword(2), "Ultra <2>".into()),
        ]
    );
    assert!(ler_xml("<!DOCTYPE x [<!ENTITY a \"b\">]><CustomSetting/>").is_err());
    assert!(ler_xml("<x/>").is_err());
    assert_eq!(
        desescapa_xml("a &amp; b &#65;&#x42; &zz; &"),
        "a & b AB &zz; &"
    );
}

#[test]
fn csv_com_aspas_virgulas_e_quebras() {
    let t = "id,filtro,interesse,lote_sugerido,justificativa\n\
             0x00000001,F5,,,\"só OpenGL, \"\"legado\"\"\nfim\"\r\n\
             0x00000002,candidato,alto,1,fila\n";
    let p = ler_pretriagem(t).expect("csv");
    assert_eq!(p[&1].filtro, "F5");
    assert_eq!(p[&1].justificativa, "só OpenGL, \"legado\" fim");
    assert_eq!(p[&2].lote, "1");
    assert!(ler_pretriagem("x,y\n").is_err());
}

#[test]
fn celulas_respeitam_pipe_escapado() {
    assert_eq!(
        celulas(r"| `0x1` | a \| b | c\\d |"),
        vec!["`0x1`", "a | b", r"c\\d"]
    );
    assert_eq!(cel("a|b <i>\nc"), r"a\|b &lt;i&gt; c");
    assert_eq!(cel_crua("a | b"), r"a \| b");
}

#[test]
fn fontes_md_e_commit() {
    let md = "| Arquivo local | URL | Origem | Bytes | sha-256 | blob |\n|---|---|---|---|---|---|\n\
              | `nvapi-r620/NvApiDriverSettings.h` | https://raw.githubusercontent.com/NVIDIA/nvapi/51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e/NvApiDriverSettings.h | NVIDIA/nvapi | 1 | `95FFDA903832840343A81189E052A0756774BD92E4B37F2DC49598D493F951D4` | `x` |\n\
              | `NvApiDriverSettings.h` (`enum`) | **128** |\n";
    let f = ler_fontes_md(md);
    assert_eq!(f.len(), 1);
    assert_eq!(
        f[0].sha256,
        "95ffda903832840343a81189e052a0756774bd92e4b37f2dc49598d493f951d4"
    );
    let c = citacao_de(
        &f,
        Path::new(r"local\inspector\nvapi-r620\NvApiDriverSettings.h"),
    );
    assert_eq!(
        c.map(|c| c.local.as_str()),
        Some("nvapi-r620/NvApiDriverSettings.h")
    );
    assert_eq!(
        commit_da_url(&f[0].url),
        Some("51e5aae4bc40c3ccd3fb7d4dfd94256e7bfc496e")
    );
    assert_eq!(
        rotulo_csn(Path::new("x/npi-3.0.2.3/CustomSettingNames.xml"), &[]),
        "csn-3.0.2.3"
    );
    assert_eq!(
        rotulo_csn(
            Path::new("x/npi-3.0.2.3/CustomSettingNames.xml"),
            &["csn-3.0.2.3".into()]
        ),
        "csn-3.0.2.3-2"
    );
}

/// Driver de mentira: 0x00A879CF e 0x007BA09E públicos; 0x0005F543 só na enumeração interna
/// (a pública recusa); 0x00031DFE e 0x0000BBBB só em perfis (o primeiro com valor
/// predefinido, num perfil de jogo; o segundo só com valor do usuário); 0x0FA57A5A não existe.
fn driver() -> Driver {
    let set = |v: &[u32]| Ok(v.iter().copied().collect::<BTreeSet<u32>>());
    let mut respostas = BTreeMap::new();
    respostas.insert(
        0x00A8_79CF,
        Resposta::Valores {
            padrao: Some(Valor::Dword(0x6092_5292)),
            valores: vec![Valor::Dword(0x6092_5292), Valor::Dword(0x0841_6747)],
        },
    );
    respostas.insert(
        0x007B_A09E,
        Resposta::Valores {
            padrao: Some(Valor::Dword(0)),
            valores: vec![Valor::Dword(0), Valor::Dword(1), Valor::Dword(0xFF)],
        },
    );
    for id in [
        0x0005_F543,
        0x0003_1DFE,
        0x0FA5_7A5A,
        0x0000_BBBB,
        0x0000_AAAA,
        0x105A_8BBD,
    ] {
        respostas.insert(id, Resposta::NaoAchada);
    }
    let mut usos = BTreeMap::new();
    usos.insert(
        0x0003_1DFE,
        vec![
            Uso {
                perfil: 0,
                predefinido: Some(Valor::Dword(7)),
            },
            Uso {
                perfil: 1,
                predefinido: Some(Valor::Dword(7)),
            },
            Uso {
                perfil: 2,
                predefinido: Some(Valor::Dword(9)),
            },
        ],
    );
    usos.insert(
        0x0000_BBBB,
        vec![Uso {
            perfil: 1,
            predefinido: None,
        }],
    );
    let mut base = BTreeMap::new();
    base.insert(
        0x00A8_79CF,
        NaBase {
            atual: Valor::Dword(0x0841_6747),
            predefinido: None,
        },
    );
    Driver {
        versao: "621.40 (r621_20)".into(),
        gpu: "GPU de teste".into(),
        ids_interna: set(&[0x00A8_79CF, 0x007B_A09E, 0x0005_F543]),
        ids_publica: set(&[0x00A8_79CF, 0x007B_A09E]),
        respostas,
        nomes: [(0x00A8_79CF, "Vertical Sync".to_string())]
            .into_iter()
            .collect(),
        nomes_perfis: BTreeMap::new(),
        perfis: vec![
            Perfil {
                nome: "Counter-Strike 2".into(),
                predefinido: true,
                jogo: Some(0),
            },
            Perfil {
                nome: "Jogo A".into(),
                predefinido: true,
                jogo: None,
            },
            Perfil {
                nome: "Jogo B".into(),
                predefinido: true,
                jogo: None,
            },
        ],
        usos,
        base,
        nome_base: "Base Profile".into(),
        jogos: vec!["Counter-Strike 2".into()],
        controles: Vec::new(),
    }
}

fn entradas() -> Entradas {
    let mut pre = BTreeMap::new();
    pre.insert(
        0x0005_F543,
        Pre {
            filtro: "F10".into(),
            justificativa: "regra ativa".into(),
            ..Pre::default()
        },
    );
    pre.insert(
        0x007B_A09E,
        Pre {
            filtro: "candidato".into(),
            interesse: "alto".into(),
            lote: "1".into(),
            justificativa: "fila".into(),
        },
    );
    pre.insert(
        0x00A8_79CF,
        Pre {
            filtro: "F6".into(),
            justificativa: "V-Sync".into(),
            ..Pre::default()
        },
    );
    let mut medidos_ = BTreeMap::new();
    medidos_.insert(
        0x0005_F543,
        Medido {
            f10: vec!["regra ativa `baseline-baixa-latencia-ultra`".into()],
            ..Medido::default()
        },
    );
    medidos_.insert(
        0x007B_A09E,
        Medido {
            f11: vec!["`low-latency-on` = 0x00000001".into()],
            ..Medido::default()
        },
    );
    Entradas {
        listas: vec![
            Lista {
                rotulo: "h".into(),
                entradas: ler_h(H).expect("h"),
            },
            Lista {
                rotulo: "csn-3.0.2.3".into(),
                entradas: ler_xml(CSN).expect("csn"),
            },
        ],
        referencia: Some(Lista {
            rotulo: "ref".into(),
            entradas: ler_xml(REF).expect("ref"),
        }),
        pre,
        medidos: medidos_,
    }
}

fn achar(v: &[Linha], id: u32) -> &Linha {
    v.iter()
        .find(|l| l.id == id)
        .unwrap_or_else(|| panic!("0x{id:08X} fora do universo"))
}

#[test]
fn universo_provas_e_filtros_mecanicos() {
    let (e, d) = (entradas(), driver());
    let v = montar(&e, &d);
    let ids: Vec<u32> = v.iter().map(|l| l.id).collect();
    // Listas (5) + ocultas do driver (0x00031DFE). 0x0000AAAA (só no ref, sem prova) e
    // 0x0000BBBB (só valor do usuário) ficam fora.
    assert_eq!(
        ids,
        vec![
            0x0003_1DFE,
            0x0005_F543,
            0x007B_A09E,
            0x00A8_79CF,
            0x0FA5_7A5A,
            0x105A_8BBD
        ]
    );

    // F0: está na lista, nenhuma prova.
    let f0 = achar(&v, 0x0FA5_7A5A);
    assert!(!f0.existe);
    assert_eq!(f0.desfecho, "descartada: F0");
    assert!(f0.referencia.starts_with("mecânico: F0"));

    // Sem prova também: o texto do .h não prova existência.
    assert_eq!(achar(&v, 0x105A_8BBD).desfecho, "descartada: F0");

    // Oculta das listas (a pública recusa) com F10 mecânico.
    let cpl = achar(&v, 0x0005_F543);
    assert!(cpl.oculta && cpl.existe);
    assert!(cpl.prova.contains("enum interna") && cpl.prova.contains("pública: -160"));
    assert_eq!(cpl.desfecho, "já medida");
    assert!(cpl.referencia.starts_with("mecânico: F10 — regra ativa"));

    // Oculta fora das listas: valor só de perfis, com o jogo e o nome do Reference.xml.
    let oc = achar(&v, 0x0003_1DFE);
    assert!(oc.oculta);
    assert!(oc.fontes.ends_with("· oculta"));
    assert_eq!(oc.citados[0].valor, Valor::Dword(7));
    assert_eq!(oc.citados[0].perfis, 2);
    assert_eq!(oc.citados[0].jogos, vec!["Counter-Strike 2".to_string()]);
    assert_eq!(oc.citados[0].nome, "Ligado pelo ref");
    // Valor nomeado do Reference.xml: fonte citável `ref` (política de fonte da E1).
    assert_eq!(oc.citados[0].fontes, vec!["ref".to_string()]);
    assert_eq!(oc.desfecho, "triagem: sem pré-triagem");
    assert_eq!((oc.pares, oc.pares_prioritarios), (2, 2));

    // Provável F6 da pré-triagem; o padrão é o do driver e a base hoje difere.
    let vs = achar(&v, 0x00A8_79CF);
    assert!(!vs.oculta);
    assert_eq!(vs.desfecho, "triagem: provável F6");
    assert_eq!(vs.padrao, Some(Valor::Dword(0x6092_5292)));
    assert_eq!(vs.base_atual, Some(Valor::Dword(0x0841_6747)));
    assert_eq!(vs.pares, 0, "padrão e base hoje não contam");

    // Candidata com nota F11: valores 0 (padrão), 1 e 0xFF.
    let pr = achar(&v, 0x007B_A09E);
    assert_eq!(pr.desfecho, "triagem: candidata (lote 1, interesse alto)");
    assert!(pr.referencia.contains("F11: `low-latency-on`"));
    assert_eq!(pr.pares, 2);
    let fontes0: Vec<&str> = pr.citados[0].fontes.iter().map(String::as_str).collect();
    assert!(fontes0.contains(&"h") && fontes0.contains(&"drv"));
}

#[test]
fn f1_quando_existe_sem_valor_citavel() {
    let mut d = driver();
    // 0x0000BBBB passa a ter prova (nome), mas valor só do usuário e, no ref, só com o
    // número como nome (nem `50 [Default]` conta).
    d.nomes.insert(0x0000_BBBB, "Sem valor".into());
    let v = montar(&entradas(), &d);
    let l = achar(&v, 0x0000_BBBB);
    assert!(l.existe && l.oculta);
    assert_eq!(l.desfecho, "descartada: F1");
    assert!(l.referencia.contains("nem valor nomeado do Reference.xml"));
    assert!(
        l.referencia
            .contains("o Reference.xml lista 2 valor(es) só com o número, sem nome: não contam")
    );
}

#[test]
fn valor_nomeado_do_reference_xml_conta_como_fonte() {
    let mut d = driver();
    // 0x0000DDDD só no ref, com prova no driver (nome): os valores nomeados saem do F1.
    d.nomes.insert(0x0000_DDDD, "Com valor".into());
    let v = montar(&entradas(), &d);
    let l = achar(&v, 0x0000_DDDD);
    assert_eq!(l.desfecho, "triagem: sem pré-triagem");
    let citados: Vec<(Valor, &str, Vec<&str>)> = l
        .citados
        .iter()
        .map(|c| {
            (
                c.valor.clone(),
                c.nome.as_str(),
                c.fontes.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    // `Value 0x00000004` é só o número: fica de fora.
    assert_eq!(
        citados,
        vec![
            (Valor::Dword(0), "Low [Default]", vec!["ref"]),
            (Valor::Dword(5), "Off", vec!["ref"]),
        ]
    );
    for (nome, nomeado) in [
        ("Off", true),
        ("High Command Queue", true),
        ("0 FPS", true),
        ("Low [Default]", true),
        ("0x00000001", false),
        ("5", false),
        ("0.60", false),
        ("Value 0x00000004", false),
        ("50 [Default]", false),
        ("", false),
    ] {
        assert_eq!(valor_nomeado(nome), nomeado, "{nome:?}");
    }
}

#[test]
fn controle_negativo_entra_no_cabecalho() {
    let mut d = driver();
    d.controles = vec![(0x1234_5678, Vec::new())];
    let e = entradas();
    let v = montar(&e, &d);
    let cab = Cabecalho {
        data: "2026-12-04 12:00:00".into(),
        comando: "nvt-medir inventario".into(),
        citacoes: vec!["| `h` | `x` | — | — | `00` |".into()],
        estado: "FrameTune instalado desligado e fechado".into(),
        driver: &d,
    };
    let md = render(&e, &v, &cab, &BTreeMap::new());
    assert!(md.contains("`0x12345678` sem prova"));
    assert!(md.contains("| **Linhas do registro (universo)** | **6** |"));
    assert!(md.contains("| descartada: F0 | 2 |"));
    assert!(md.contains("| já medida | 1 |"));
    // Cada linha da tabela tem as 8 colunas do §7.E.
    for l in md.lines().filter(|l| l.starts_with("| `0x")) {
        assert_eq!(celulas(l).len(), 8, "{l}");
    }
}

#[test]
fn mescla_preserva_desfecho_escrito_e_recalcula_o_automatico() {
    let (e, d) = (entradas(), driver());
    let v = montar(&e, &d);
    let cab = Cabecalho {
        data: "2026-12-04 12:00:00".into(),
        comando: "nvt-medir inventario".into(),
        citacoes: Vec::new(),
        estado: "FrameTune instalado desligado e fechado".into(),
        driver: &d,
    };
    let primeiro = render(&e, &v, &cab, &BTreeMap::new());
    // O executor escreve a triagem de 0x007BA09E e de um ID que sumiu do driver.
    let editado: String = primeiro
        .lines()
        .map(|l| {
            if l.starts_with("| `0x007BA09E`") {
                let mut c = celulas(l);
                c[6] = "pendente (lote 1)".into();
                c[7] = "E1: fila \\| apresentação".into();
                format!("| {} |", c.join(" | "))
            } else {
                l.to_string()
            }
        })
        .chain(std::iter::once(
            "| `0x0000CCCC` | velho | h | sim | — | — | descartada: F5 | E1 manual |".to_string(),
        ))
        .collect::<Vec<_>>()
        .join("\n");
    let ant = anteriores(&editado);
    assert_eq!(ant.len(), 2, "só os escritos à mão: {:?}", ant.keys());
    let segundo = render(&e, &v, &cab, &ant);
    let linha = segundo
        .lines()
        .find(|l| l.starts_with("| `0x007BA09E`"))
        .expect("linha");
    let c = celulas(linha);
    assert_eq!(c[6], "pendente (lote 1)");
    assert_eq!(c[7], "E1: fila | apresentação");
    assert!(linha.contains(r"fila \| apresentação"), "{linha}");
    assert!(segundo.contains("| `0x0000CCCC` | velho |"));
    assert!(
        segundo.contains("| Linhas mantidas do registro anterior fora do universo atual | 1 |")
    );
    // O automático (F0) continua igual e o desfecho preservado entra na contagem.
    assert!(segundo.contains("| pendente (lote 1) | 1 |"));
    let ant2 = anteriores(&segundo);
    assert_eq!(ant2.len(), 2, "a regeração é estável");
}

#[test]
fn medidos_pelo_repositorio_real() {
    let m = medidos(
        include_str!("../../../../regras/base.toml"),
        include_str!("../../../../regras/settings.toml"),
        include_str!("../../../../regras/candidatos-drs.md"),
    )
    .expect("medidos");
    // Regra ativa rejulgada no ciclo.
    let vs = &m[&0x00A8_79CF];
    assert!(
        vs.f10
            .iter()
            .any(|t| t.contains("`sync-desligado`") && t.contains("rejulgamento: fica")),
        "{vs:?}"
    );
    // Regra ativa que fica por política (higiene), sem medição.
    assert!(
        m[&0x0019_8FFF]
            .f10
            .iter()
            .any(|t| t.contains("fica por política"))
    );
    // Platform Boost: medido na fase D do ciclo.
    let pb = &m[&0x1083_4FFE];
    assert!(
        pb.f10
            .iter()
            .any(|t| t.contains("medido no ciclo: `platform-boost-jogo`")
                && t.contains("fora: piora")),
        "{pb:?}"
    );
    // Arquivados antes do ciclo: F11, não F10.
    let to = &m[&0x20C1_221E];
    assert!(to.f10.is_empty() && to.f11.len() == 2, "{to:?}");
    // Item do catálogo julgado no ciclo sem medir.
    assert!(
        m[&0x005A_375C]
            .notas
            .iter()
            .any(|t| t.contains("inalcançável"))
    );
}

#[test]
fn jogos_e_exes() {
    let j = ler_jogos(include_str!("../../../../regras/jogos.toml")).expect("jogos");
    assert!(
        j.iter()
            .any(|(n, e)| n == "Counter-Strike 2" && e.contains(&"cs2.exe".to_string()))
    );
    assert_eq!(exe_de(r"game\bin\win64\CS2.exe"), "cs2.exe");
    assert_eq!(exe_de("cs2.exe"), "cs2.exe");
}

#[test]
fn valores_exibidos() {
    assert_eq!(Valor::Dword(1).to_string(), "0x00000001");
    assert_eq!(Valor::Texto("a".into()).to_string(), "\"a\"");
    assert_eq!(
        Valor::Binario((0u8..10).collect()).to_string(),
        "bin[10]:0001020304050607…"
    );
    assert_eq!(literal_c("0x00000001U"), Some(1));
    assert_eq!(literal_c("-1"), Some(u32::MAX));
}

#[test]
fn usos_listam_os_perfis_de_cada_valor() {
    let csv = usos_csv(&driver());
    let linhas: Vec<&str> = csv.lines().collect();
    assert_eq!(linhas[0], "id,valor,perfis,jogos,nomes");
    // Só valores predefinidos pela NVIDIA: o uso sem `predefinido` (0x0000BBBB) não entra.
    assert_eq!(
        &linhas[1..],
        [
            "0x00031DFE,\"0x00000007\",2,\"Counter-Strike 2\",\"Counter-Strike 2; Jogo A\"",
            "0x00031DFE,\"0x00000009\",1,\"\",\"Jogo B\"",
        ]
    );
    assert_eq!(campo_csv("a\"b"), "\"a\"\"b\"");
}
