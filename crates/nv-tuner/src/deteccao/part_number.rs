//! Velocidade vendida (perfil XMP/EXPO, em MT/s) pelo part number do módulo de
//! desktop.
//!
//! Conservador: só entra formato com pelo menos dois exemplos em página ou
//! ficha oficial do fabricante, ou descrito no guia oficial de leitura do
//! código (as fontes estão em cada função). Código que não casa por inteiro,
//! módulo sem perfil (JEDEC de fábrica, como os de Samsung, SK hynix e
//! Micron), SODIMM e módulo de servidor não dizem nada.
//!
//! Da Crucial, só a linha Pro DDR5. A Ballistix (DDR4) saiu de catálogo e, na
//! conferência das fontes (dezembro de 2026), nenhuma página oficial dela pôde
//! ser lida: fica sem leitura.
//!
//! O que está confirmado é o código **de venda**. O módulo informa ao SMBIOS o
//! código gravado no SPD, que pode ser outro (ex.: `TEAMGROUP-UD4-3200`): aí o
//! app se cala. Que o SPD traz o código de venda está visto no Corsair DDR5 e
//! na G.Skill, por pente (capturas oficiais, citadas em cada função), e num
//! Crucial Ballistix lido num PC real, que acrescenta a revisão
//! (`BLS4G4D240FSB.8FBD2`). Nas outras marcas, não.

/// Geração da memória.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ddr {
    Ddr4,
    Ddr5,
}

impl Ddr {
    /// Memory Type do SMBIOS tipo 17.
    pub fn tipo_smbios(self) -> u8 {
        match self {
            Self::Ddr4 => 0x1A,
            Self::Ddr5 => 0x22,
        }
    }
}

/// Fabricante do kit, pelo formato do código.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marca {
    Corsair,
    Kingston,
    TeamGroup,
    Patriot,
    GSkill,
    Crucial,
    Adata,
}

/// O que o código diz do kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kit {
    pub marca: Marca,
    pub ddr: Ddr,
    /// Velocidade vendida, em MT/s.
    pub velocidade: u32,
}

/// O que um formato leu: geração, MT/s e a latência CL, quando o código a traz.
type Lido = (Ddr, u32, Option<u32>);

/// Decodifica o part number; `None` = não reconhecido.
pub fn decodificar(part_number: &str) -> Option<Kit> {
    let c = part_number.trim().to_ascii_uppercase();
    let (marca, (ddr, velocidade, cl)) = corsair(&c)
        .map(|l| (Marca::Corsair, l))
        .or_else(|| kingston(&c).map(|l| (Marca::Kingston, l)))
        .or_else(|| teamgroup(&c).map(|l| (Marca::TeamGroup, l)))
        .or_else(|| patriot(&c).map(|l| (Marca::Patriot, l)))
        .or_else(|| gskill(&c).map(|l| (Marca::GSkill, l)))
        .or_else(|| crucial(&c).map(|l| (Marca::Crucial, l)))
        .or_else(|| adata(&c).map(|l| (Marca::Adata, l)))?;
    // Velocidade e latência do padrão JEDEC: módulo sem perfil, mesmo com o
    // código no formato da linha que os tem.
    let jedec = ddr == Ddr::Ddr4
        && matches!(
            (velocidade, cl),
            (2133, Some(15..))
                | (2400, Some(17..))
                | (2666, Some(19..))
                | (2933, Some(21..))
                | (3200, Some(22..))
        );
    let faixa = match ddr {
        Ddr::Ddr4 => 2133..=5333,
        Ddr::Ddr5 => 4800..=9600,
    };
    (!jedec && faixa.contains(&velocidade)).then_some(Kit {
        marca,
        ddr,
        velocidade,
    })
}

/// Corsair: `CM`, a linha, a capacidade do kit, `GX4M`/`GX5M`, o número de
/// módulos, a revisão, os MT/s do perfil, `C` (XMP) ou `Z` (EXPO, só DDR5), a
/// CL e o sufixo. Ex.: `CMK16GX4M2B3200C16`, `CMH32GX5M2B6000Z30K`.
///
/// Guias oficiais de leitura do código (a regra geral):
/// - <https://www.corsair.com/us/en/explorer/diy-builder/memory/how-to-read-the-corsair-memory-part-number/>
/// - <https://www.corsair.com/us/en/explorer/diy-builder/memory/how-to-decode-your-corsair-memory/>
/// - O SPD traz o código do kit inteiro (capturas do CPU-Z):
///   <https://www.corsair.com/us/en/explorer/diy-builder/memory/how-to-check-your-ram-in-windows/>
///
/// As linhas que a tabela do guia não traz têm duas páginas de produto cada:
/// - `R` (DDR4): <https://www.corsair.com/us/en/p/memory/cmr16gx4m2c3200c16/vengeancea-rgb-16gb-2-x-8gb-ddr4-dram-3200mhz-c16-memory-kit-cmr16gx4m2c3200c16>,
///   <https://www.corsair.com/us/en/p/memory/cmr64gx4m4c3200c16/vengeancea-rgb-64gb-4-x-16gb-ddr4-dram-3200mhz-c16-memory-kit-cmr64gx4m4c3200c16>
/// - `G` (DDR5): <https://www.corsair.com/us/en/p/memory/cmg32gx5m2b5200z40/vengeance-rgb-rs-32gb-2x16gb-ddr5-dram-5200mt-s-cl40-memory-kit-grey-cmg32gx5m2b5200z40>,
///   <https://www.corsair.com/us/en/p/memory/cmg32gx5m2b5600z40/vengeance-rgb-rs-32gb-2x16gb-ddr5-dram-5600mt-s-cl40-memory-kit-grey-cmg32gx5m2b5600z40>
/// - `Z` (DDR5): <https://www.corsair.com/us/en/p/memory/cmz32gx5m2x6000z28sn/shugo-32gb-2x16gb-2x-leks-ddr5-dram-6000mt-s-cl28-memory-kit-sakura-noa-cmz32gx5m2x6000z28sn>,
///   <https://www.corsair.com/us/en/p/memory/cmz32gx5m2x6000z28ob/shugo-32gb-2x16gb-2x-leks-ddr5-dram-6000mt-s-cl28-memory-kit-onyx-blade-cmz32gx5m2x6000z28ob>
/// - `KC` (CUDIMM): <https://www.corsair.com/us/en/p/memory/cmkc48gx5m2x8000c38/vengeance-48gb-2x24gb-ddr5-cudimm-8000mts-cl38-memory-kit-silver-cmkc48gx5m2x8000c38>,
///   <https://www.corsair.com/us/en/p/memory/cmkc48gx5m2x8200c40/vengeance-48gb-2x24gb-ddr5-cudimm-8200mts-cl40-memory-kit-silver-cmkc48gx5m2x8200c40>
/// - `HC` (CUDIMM): <https://www.corsair.com/us/en/p/memory/cmhc48gx5m2x8000c38/vengeance-rgb-48gb-2x24gb-ddr5-cudimm-8000mts-cl38-memory-kit-cmhc48gx5m2x8000c38>,
///   <https://www.corsair.com/us/en/p/memory/cmhc48gx5m2x8400c40/vengeance-rgb-48gb-2x24gb-ddr5-cudimm-8400mts-cl40-memory-kit-cmhc48gx5m2x8400c40>
///
/// Ficam de fora, por não estarem na lista de linhas: `CMSX`, `CMSO` e `CMSA`
/// (SODIMM), `CMV` (Value Select, sem XMP) e `CMA` (servidor).
fn corsair(c: &str) -> Option<Lido> {
    // A Corsair anuncia 4000 no código deste kit e 3000 como velocidade
    // testada na própria ficha.
    if c.starts_with("CMR16GX4M2F4000") {
        return None;
    }
    let r = c.strip_prefix("CM")?;
    // `KC` e `HC` são CUDIMM (desktop, só DDR5).
    let (linha, r) = [
        "KC", "HC", "K", "W", "H", "T", "D", "G", "N", "R", "U", "P", "Z",
    ]
    .into_iter()
    .find_map(|l| Some((l, r.strip_prefix(l)?)))?;
    let (_, r) = digitos(r, 1..=3)?;
    let (ddr, r) = geracao(r, "GX4M", "GX5M")?;
    let linhas: &[&str] = match ddr {
        Ddr::Ddr4 => &["K", "W", "H", "T", "D", "G", "N", "R", "U"],
        Ddr::Ddr5 => &["K", "H", "T", "P", "G", "Z", "KC", "HC"],
    };
    if !linhas.contains(&linha) {
        return None;
    }
    let (_, r) = digitos(r, 1..=1)?;
    let (_, r) = um_de(r, |x| x.is_ascii_uppercase())?;
    let (velocidade, r) = digitos(r, 4..=4)?;
    let (_, r) = um_de(r, |x| x == 'C' || (x == 'Z' && ddr == Ddr::Ddr5))?;
    let (cl, r) = digitos(r, 2..=2)?;
    sufixo(r).then_some((ddr, velocidade, Some(cl)))
}

/// Kingston FURY e HyperX, pelo código de venda. DDR5: `KF5`, MT/s ÷ 100,
/// `C` ou `CU` (CUDIMM), CL, série e `-` capacidade (`KF560C36BBEK2-32`).
/// DDR4: `KF4` ou `HX4`, a velocidade numa tabela (não é × 100), `C`, CL,
/// série e `/` capacidade (`KF432C16BB/8`, `HX432C16FB3/8`).
///
/// Fichas em `https://www.kingston.com/datasheets/<código, com _ no lugar de
/// />.pdf`, duas por série:
/// - DDR5 `BB`: KF560C36BBE2A-16, KF556C40BB-16
/// - DDR5 `BW`: KF556C40BW-16, KF560C40BW-16
/// - DDR5 `RS`: KF564C32RS-16, KF560C32RS-16
/// - DDR5 `RW`: KF564C32RW-16, KF560C32RW-16
/// - DDR5 `CU`: KF584CU40RS-24, KF588CU42RSA-24
///
/// No DDR5 o número é MT/s ÷ 100, e cada um só entra se visto em duas fichas:
/// - 48: KF548C38BB-8, KF548C38BB-16
/// - 52: KF552C40BB-16, KF552C40BW-16
/// - 56: KF556C40BB-16, KF556C40BW-16
/// - 60: KF560C36BBE2A-16, KF560C40BW-16
/// - 64: KF564C32RS-16, KF564C32RW-16
/// - 68: KF568C34BB-16, KF568C34BW-16
/// - 72: KF572C38RS-16, KF572C38RW-16
/// - 76: KF576C38RS-16, KF576C38RW-16
/// - 80: KF580C38RS-16, KF580C38RSA-16
/// - 84: KF584CU40RS-24, KF584CU40RW-24
/// - 88: KF588CU42RS-24, KF588CU42RSA-24
///
/// DDR4, duas fichas por série:
/// - DDR4 `BB`: KF432C16BB/8, KF426C16BB/8
/// - DDR4 `RB`: KF436C16RB1/16, KF440C19RBK2/16
/// - DDR4 `FB`: HX432C16FB3/8, HX434C16FB3/16
/// - DDR4 `FR`: HX426C16FR/8, HX432C18FR/16
/// - DDR4 `FW`: HX424C15FW2/8, HX432C18FW2/8
/// - DDR4 `PB`: HX433C16PB3/8, HX440C19PB3/8
/// - DDR4 `SB`: HX424C12SB2/8, HX430C15SB2/8
///
/// Na tabela do DDR4, cada número só entra se visto em duas fichas (ao lado de
/// cada um). O 51 (5133) fica de fora: só há a da KF451C20RBK2/16.
///
/// Os códigos curtos que os módulos parecem gravar no SPD (`KF3200C16D4/8GX`,
/// `KHX...`, `KF560C36-16`) não têm fonte oficial: ficam sem leitura. Ficam de
/// fora também SODIMM (`S` no lugar do `C`), servidor (`R`, `KSM`) e módulo
/// sem XMP (`KVR`, `KCP`).
fn kingston(c: &str) -> Option<Lido> {
    if let Some(r) = c.strip_prefix("KF5") {
        let (nn, r) = digitos(r, 2..=2)?;
        if ![48, 52, 56, 60, 64, 68, 72, 76, 80, 84, 88].contains(&nn) {
            return None;
        }
        let r = r.strip_prefix("CU").or_else(|| r.strip_prefix('C'))?;
        let (cl, r) = digitos(r, 2..=2)?;
        let r = ["BB", "BW", "RS", "RW"]
            .into_iter()
            .find_map(|s| r.strip_prefix(s))?;
        return serie_kingston(r, '-', 5).then_some((Ddr::Ddr5, nn * 100, Some(cl)));
    }
    let (r, series): (_, &[&str]) = match c.strip_prefix("KF4") {
        Some(r) => (r, &["BB", "RB"]),
        None => (c.strip_prefix("HX4")?, &["FB", "FR", "FW", "PB", "SB"]),
    };
    let (nn, r) = digitos(r, 2..=2)?;
    let velocidade = match nn {
        21 => 2133, // HX421C14FB/8, HX421C14FB2/8
        24 => 2400, // HX424C15FB/8, HX424C15FW2/8
        26 => 2666, // KF426C16BB/8, HX426C16FB3/8
        28 => 2800, // HX428C14SB2/4, HX428C14SB/8
        29 => 2933, // HX429C17FB2/8, HX429C17FB2K2/16
        30 => 3000, // KF430C15BB/8, HX430C15FB3/8
        32 => 3200, // KF432C16BB/8, HX432C16FB3/8
        33 => 3333, // HX433C16PB3/8, HX433C16PB3K2/16
        34 => 3466, // HX434C16FB3/8, HX434C16FB3/16
        36 => 3600, // KF436C16RB1/16, HX436C17FB3/8
        37 => 3733, // KF437C19BB/8, HX437C19FB3/8
        40 => 4000, // KF440C19RBK2/16, HX440C19PB3/8
        41 => 4133, // HX441C19PB3/8, HX441C19PB3K2/16
        42 => 4266, // KF442C19RB2K2/16, HX442C19PB3K2/16
        46 => 4600, // KF446C19RBK2/16, HX446C19PB3K2/16
        48 => 4800, // KF448C19RBK2/16, HX448C19PB3K2/16
        53 => 5333, // KF453C20RBK2/16, KF453C20RB2K2/16
        _ => return None,
    };
    let (cl, r) = digitos(r.strip_prefix('C')?, 2..=2)?;
    let r = series.iter().find_map(|s| r.strip_prefix(s))?;
    serie_kingston(r, '/', 6).then_some((Ddr::Ddr4, velocidade, Some(cl)))
}

/// O fim do código Kingston: revisão e cor (até `maximo`), o separador e a
/// capacidade.
fn serie_kingston(r: &str, separador: char, maximo: usize) -> bool {
    r.split_once(separador).is_some_and(|(serie, capacidade)| {
        serie.len() <= maximo
            && serie.bytes().all(|b| b.is_ascii_alphanumeric())
            && digitos(capacidade, 1..=3).is_some_and(|(_, resto)| resto.is_empty())
    })
}

/// TeamGroup T-Force: linha, `D4`/`D5`, capacidade, `G`, os MT/s, `HC`, a CL e
/// o final (`TF3D416G3600HC18JDC01`, `FF3D532G6000HC30DC01`).
///
/// O decodificador oficial é a regra geral do código e das linhas:
/// <https://www.teamgroupinc.com/community/en/questions-and-answers-detail/memory-module-decoder/>
///
/// Nove linhas DDR4 não estão nele. Cada uma tem duas páginas de produto, em
/// `https://www.teamgroupinc.com/en/product-detail/memory/T-FORCE/<pasta>/<pasta>-<código>/`:
/// - `night-hawk-rgb-ddr4-gen1-black`: TF1D416G3200HC16CDC01, TF1D416G3600HC18EDC01
/// - `night-hawk-rgb-ddr4-gen1-white`: TF2D416G3000HC16CDC01, TF2D416G3200HC16CDC01
/// - `dark-ddr4-gray`: TDGED416G3000HC16CDC01, TDGED416G3200HC16CQC01
/// - `dark-ddr4-red`: TDRED416G3000HC16CDC01, TDRED416G3200HC16CQC01
/// - `dark-pro-ddr4-red`: TDPRD416G3200HC16ADC01, TDPRD48G3333HC17CDC01
/// - `vulcan-ddr4-gray`: TLGED416G3200HC16CDC01, TLGED432G3200HC16CQC01
/// - `vulcan-ddr4-red`: TLRED416G3200HC16CQC01, TLRED432G3200HC16CDC01
/// - `vulcan-z-black`: TLZBD416G3200HC16FDC01, TLZBD416G3600HC18JDC01
/// - `xtreem-8pack`: TXBD416G4000HC18GDC01, TXBD432G3600HC16AQC01
///
/// Ficam de fora as linhas sem XMP ou que não são T-Force (`TED4`, `TED5`,
/// `TPD4`, `TTCCD4`, `CTCCD5`), SODIMM (`-S01`), servidor e, por estarem fora
/// do decodificador e com um código só em página oficial, `TDRG`, `TDRR`,
/// `FFR`, `FFU7`, `FFU8`, `FLUB` e `FLUR`.
fn teamgroup(c: &str) -> Option<Lido> {
    const DDR4: [&str; 31] = [
        // No decodificador.
        "TF3", "TF4", "TF5", "TF6", "TF7", "TF8", "TF9", "TF10", "TF13", "TF14", "TF15", "TDPG",
        "TDZG", "TDZR", "TDZA", "TDZF", "TLTY", "TLZG", "TLZR", "TXK", "TTZ", "TTCE",
        // Fora dele, com duas páginas de produto cada.
        "TF1", "TF2", "TDGE", "TDRE", "TDPR", "TLGE", "TLRE", "TLZB", "TXB",
    ];
    const DDR5: [&str; 17] = [
        "FF3", "FF4", "FF5", "FF6", "FF7", "FF8", "FF9", "FFA", "FFP", "FFW", "FFX", "FLB", "FLR",
        "FLAB", "FLAR", "CTCE", "CTCW",
    ];
    let linha = |linhas: &[&str], geracao: &str| {
        linhas
            .iter()
            .find_map(|l| c.strip_prefix(l)?.strip_prefix(geracao))
    };
    let (ddr, r) = linha(&DDR4, "D4")
        .map(|r| (Ddr::Ddr4, r))
        .or_else(|| linha(&DDR5, "D5").map(|r| (Ddr::Ddr5, r)))?;
    let (_, r) = digitos(r, 1..=3)?;
    let (velocidade, r) = digitos(r.strip_prefix('G')?, 4..=4)?;
    let (cl, r) = exatos(r.strip_prefix("HC")?, 2)?;
    let valido = match ddr {
        // O SPD do DDR4 corta em 20 caracteres: o final pode faltar.
        Ddr::Ddr4 => {
            velocidade >= 3000
                && !(velocidade <= 3200 && cl >= 19)
                && r.len() <= 6
                && r.bytes().all(|b| b.is_ascii_alphanumeric())
        }
        // Revisão e canal, e `01` (com mais um dígito ou não) ou `-CU01`.
        Ddr::Ddr5 => {
            let meio = r
                .strip_suffix("-CU01")
                .or_else(|| r.strip_suffix("01"))
                .or_else(|| {
                    r.strip_suffix(|x: char| x.is_ascii_digit())?
                        .strip_suffix("01")
                });
            (20..=42).contains(&cl)
                && meio.is_some_and(|m| m.len() <= 3 && m.bytes().all(|b| b.is_ascii_uppercase()))
        }
    };
    valido.then_some((ddr, velocidade, Some(cl)))
}

/// Patriot Viper. DDR4: `PV` e a linha, `4`, capacidade, `G`, MT/s ÷ 10, `C` e
/// um dígito da CL (`PVS416G320C6K`; 413 = 4133). DDR5: a linha, `5`,
/// capacidade, `G` e a velocidade (`PVV532G600C30K`, `VI532G60C36K`,
/// `VEU564G6432K`).
///
/// Fichas do fabricante: duas por linha, e duas para cada velocidade do DDR4
/// (320 e 360 já aparecem nas fichas das linhas).
///
/// Em <https://patriot-cms-media.sgp1.cdn.digitaloceanspaces.com/>:
/// - `PVS4`: `PVS_416_G320_C6_K_sku_sheet_96c3f3b880.pdf`,
///   `PVS_432_G360_C8_K_sku_sheet_780bfd09cb.pdf`
/// - `PVSR4`: `PVSR_416_G360_C0_K_sku_sheet_6b1a8955f0.pdf`,
///   `PVSR_432_G320_C8_K_Sku_Sheet_042621_90a0d1f63d.pdf`
/// - `PVE24`: `PVE_2416_G320_C8_K_sku_sheet_c2bac2045e.pdf`,
///   `PVE_2432_G360_C0_K_sku_sheet_8a4832f60a.pdf`
/// - `PVVR5`: `PVVR_532_G600_C30_K_sku_sheet_2e1a1e0c04.pdf`,
///   `PVVR_532_G720_C34_K_sku_sheet_b2076442eb.pdf`
/// - `PVV5`: `PVV_532_G600_C30_K_sku_sheet_52c59031dd.pdf`,
///   `PVV_516_G520_C36_K_sku_sheet_5b313ae928.pdf`
/// - `PVXR5`: `PVXR_532_G60_C30_K_sku_sheet_93eba4837f.pdf`,
///   `PVXR_532_G80_C38_K_sku_sheet_446a654f1c.pdf`
/// - `PVX5`: `PVX_532_G60_C30_K_sku_sheet_989084da56.pdf`,
///   `PVX_532_G82_C38_K_sku_sheet_ecd485dca2.pdf`
/// - `PVER5`: `PVER_516_G60_C30_W_sku_sheet_72703f00cb.pdf`,
///   `PVER_532_G60_C36_KT_sku_sheet_76471be9f2.pdf`
/// - `VIR5`: `VIR_532_G60_C36_K_Viper_SKU_Sheet_Ver_26_Q4a_32be25803b.pdf`,
///   `VIR_564_G64_C36_K_Viper_SKU_Sheet_Ver_26_Q4a_7b3216d1fd.pdf`
/// - `VI5`: `VI_532_G60_C36_K_Viper_SKU_Sheet_Ver_26_Q4a_76c528cea3.pdf`,
///   `VI_532_G64_C36_K_Viper_SKU_Sheet_Ver_26_Q4a_d2a6e3396a.pdf`
/// - `VV5`: `VV_532_G60_C28_AK_sku_sheet_cbfaea94d8.pdf`,
///   `VV_516_G60_C36_A_sku_sheet_881752e39f.pdf`
/// - `VEB5`: `VEB_532_G6030_KW_sku_sheet_ca0f6f76ee.pdf`,
///   `VEB_532_G6432_KW_sku_sheet_4fdb7b8a6d.pdf`
/// - `VEUR5`: `VEUR_532_G6036_K_sku_sheet_0f85419469.pdf`,
///   `VEUR_548_G8038_K_sku_sheet_05db1f768f.pdf`
/// - `VEU5`: `VEU_564_G6432_K_sku_sheet_dd2c47bcb5.pdf`,
///   `VEU_532_G6036_sku_sheets_120925_a6171320cd.pdf`
/// - `VXA5`: `VXA_532_G8038_K_sku_sheet_48d8b32245.pdf`,
///   `VXA_532_G6030_K_sku_sheet_c1ed58b189.pdf`
/// - `VXR5`: `VXR_548_G8640_CK_sku_sheet_2f62d21dc3.pdf`,
///   `VXR_548_G9244_CK_sku_sheet_86e509d2a9.pdf`
/// - `VX5`: `VX_548_G8640_CK_sku_sheet_83d1f3d9d0.pdf`,
///   `VX_548_G9646_CK_sku_sheet_43a0ad294a.pdf`
/// - `VIR5` com velocidade e CL juntas: `VIR_532_G6036_KRG_sku_sheet_41058bd30f.pdf`,
///   `VIR_548_G8640_KRG_sku_sheet_71645707f8.pdf`
/// - velocidade 300: `PVS_416_G300_C6_K_sku_sheet_bc949a4a91.pdf`,
///   `PVS_432_G300_C6_K_sku_sheet_50ca659b93.pdf`
/// - velocidade 400: `PVE_2416_G400_C0_K_sku_sheet_204a99470a.pdf`,
///   `PVE_2432_G400_C0_K_sku_sheet_6387a8ebd5.pdf`
///
/// Em <https://cdn.prod.website-files.com/>, ligadas das páginas de produto:
/// - `PVB4` (e o 4133, escrito 413): `62d7c6f313edf25aa518b7ff/62d7c6f313edf2a7d018bb39_PVB416G320C6K%20Sku%20Sheet_%20111320.pdf`,
///   `62d7c6f313edf25aa518b7ff/62d7c6f313edf252dc18bb33_PVB416G413C8K%20Sku%20Sheet_%20080320.pdf`
/// - `PVR4` (e o 4133): `62d7c6f313edf25aa518b7ff/62d7c6f313edf27a9418bb3e_PVR416G320C6K%20Sku%20Sheet_111820.pdf`,
///   `62d7c6f313edf25aa518b7ff/62d7c6f313edf2274218ba87_PVR416G413C9K_16GB_4133_KIT.pdf`
/// - `PV4`: `63b6412d4ef17b35c8b5f9d5/643385974dcd204658bdaac4_PV416G320C6K_sku_sheet.pdf`,
///   `63b6412d4ef17b35c8b5f9d5/643384da3030fd14c2dcdbc1_PV416G360C8K_sku_sheet.pdf`
/// - velocidade 340: `63b6412d4ef17b35c8b5f9d5/6433850e5d665f7921509500_PV416G340C6K_sku_sheet.pdf`
///   (a segunda é a `PVS_416_G340_C6_K_sku_sheet_930fe88e51.pdf`, do primeiro endereço)
///
/// Os sufixos que as fichas acima não mostram. A lista de todas as fichas está
/// em <https://www.patriotmemory.com/sku-sheets>.
/// - DDR4 sem sufixo (primeiro endereço): `PVSR_416_G320_C8_sku_sheet_4166a73271.pdf`
/// - DDR4 `KW`: `62d7c6f313edf25aa518b7ff/62d7c6f313edf2b33b18bb3c_PVR416G320C6KW%20Sku%20Sheet_111620.pdf`,
///   `63b6412d4ef17b35c8b5f9d5/642fdbbd9fb1f7c2da3153d6_PVR416G360C8KW_sku_sheet.pdf`
///   (segundo endereço)
/// - DDR5 sem sufixo, `KW` e `KM` (segundo endereço):
///   `63b6412d4ef17b35c8b5f9d5/66c70b76e52049a3595a34ee_PVV532G60C30_sku%20sheet_081524.pdf`,
///   `64128225fa2227fed9c1e16d/6699c94c2f993d3d6083d860_PVER532G60C30KW_sku_sheet_071624.pdf`,
///   `62d7c6f313edf25aa518b7ff/66cf41f69c2aef510f10f025_PVXR532G60C30KM_sku_sheet_050924.pdf`
/// - DDR5 `G` e `GK` (primeiro endereço; uma ficha cada):
///   `PVV_58_G600_C36_G_sku_sheet_1c18c1a853.pdf`,
///   `PVV_516_G600_C36_GK_sku_sheet_90152f5bfc.pdf`
/// - DDR5 `W` depois de velocidade e CL juntas (primeiro endereço):
///   `VEB_516_G5636_W_sku_sheet_b0fd1351c4.pdf`,
///   `VEB_516_G6030_W_sku_sheet_728e85ba2f.pdf`
///
/// Ficam de fora SODIMM (sufixo com `S`), a linha Signature (`PSD`, `PSP`,
/// JEDEC), os dois códigos cujo primeiro perfil é menor que o do código e os
/// sufixos sem exemplo nas páginas do fabricante.
fn patriot(c: &str) -> Option<Lido> {
    if ["VIR532G70C32K", "VIR548G82C38K"].contains(&c) {
        return None;
    }
    let linha = |linhas: &[&str]| linhas.iter().find_map(|l| c.strip_prefix(l));
    /// Depois da capacidade e do `G`.
    fn capacidade(r: &str) -> Option<&str> {
        let (n, r) = digitos(r, 1..=3)?;
        let conhecida = [4, 8, 16, 24, 32, 48, 64, 96, 128].contains(&n);
        r.strip_prefix('G').filter(|_| conhecida)
    }
    if let Some(r) = linha(&["PVSR4", "PVS4", "PVB4", "PVR4", "PVE24", "PV4"]) {
        let (n, r) = digitos(capacidade(r)?, 3..=3)?;
        let (_, r) = digitos(r.strip_prefix('C')?, 1..=1)?;
        let velocidade = match n {
            413 => 4133,
            300 | 320 | 340 | 360 | 400 => n * 10,
            _ => return None,
        };
        let valido = ["", "K", "KW"].contains(&r);
        return valido.then_some((Ddr::Ddr4, velocidade, None));
    }
    // `PVV532G600C30K`: três dígitos ÷ 10, ou dois ÷ 100.
    if let Some(r) = linha(&["PVVR5", "PVV5", "PVXR5", "PVX5", "PVER5"]) {
        let (n, r) = digitos(capacidade(r)?, 2..=3)?;
        let (_, r) = digitos(r.strip_prefix('C')?, 2..=2)?;
        let velocidade = match n {
            0..100 => n * 100,
            n if n % 10 == 0 => n * 10,
            _ => return None,
        };
        let valido = ["", "K", "W", "KW", "KT", "KM", "G", "GK"].contains(&r);
        return valido.then_some((Ddr::Ddr5, velocidade, None));
    }
    // `VI532G60C36K`: dois dígitos ÷ 100 e `C`.
    if let Some(r) = linha(&["VIR5", "VI5", "VV5"])
        && let Some((n, r)) = digitos(capacidade(r)?, 2..=2)
        && let Some(r) = r.strip_prefix('C')
    {
        let (_, r) = digitos(r, 2..=2)?;
        let valido = ["A", "AK", "K"].contains(&r);
        return valido.then_some((Ddr::Ddr5, n * 100, None));
    }
    // `VEU564G6432K`: velocidade ÷ 100 e CL juntas.
    let r = linha(&["VEB5", "VEUR5", "VEU5", "VXA5", "VXR5", "VX5", "VIR5"])?;
    let (n, r) = digitos(capacidade(r)?, 4..=4)?;
    let valido = ["", "W", "KW", "K", "CK", "KRG"].contains(&r);
    valido.then_some((Ddr::Ddr5, n / 100 * 100, None))
}

/// G.Skill. DDR4: `F4-`, os MT/s, `C`, a CL, `-`, a capacidade, `G` e a série;
/// no código do kit, `D`, `Q` ou `S` depois da CL (dois, quatro ou um módulo):
/// `F4-3600C16D-16GTZNC`. DDR5: `F5-`, os MT/s, `J` ou `U` (U-DIMM) ou `C`
/// (CUDIMM), CL e tRCD juntos, uma letra, a capacidade e `G`; no código do kit,
/// `X2` ou `A2`, `-` e a série: `F5-6000J3038F16GX2-TZ5NR`. O pente grava no
/// SPD o código sem o que é do kit (`F4-3800C14-8GTZN`, `F5-6400J3239G16G`).
///
/// Fichas do kit, em `https://www.gskill.com/specification/<caminho>-Specification`:
/// - DDR4 `D`: `165/184/1536110676/F4-3200C16D-16GVKB`,
///   `165/326/1562840073/F4-3600C16D-16GTZNC`
/// - DDR4 `Q`: `165/326/1562840141/F4-3600C16Q-32GTZNC`,
///   `165/184/1562832133/F4-3600C16Q-64GVKC`
/// - DDR4 `S`: `165/184/1535687484/F4-3200C16S-16GVK`,
///   `165/185/1567584456/F4-3200C16S-8GIS`
/// - DDR5 `J`: `165/390/1661410135/F5-6000J3038F16GX2-TZ5NR`,
///   `165/396/1662622664/F5-6000J3636F16GX2-FX5`
/// - DDR5 `U` e `A2`:
///   `165/377/1638949155/F5-5600U3636C16GX2-RS5K-EOL-F5-5600U3636C16GA2-RS5K-EOL`,
///   `165/371/1642064625/F5-6400J3239G16GX2-TZ5K-F5-6400J3239G16GA2-TZ5K`
/// - DDR5 `C`: `165/434/1730699010/F5-8200C4052G24GX2-TZ5CK`,
///   `165/434/1730699458/F5-8400C4052G24GX2-TZ5CK`
///
/// Código por pente, lido do SPD em capturas dos comunicados, em
/// `https://www.gskill.com/<caminho>`:
/// - `F4-3800C14-8GTZN`:
///   `img/pr/2019.07.31-tzneo-ddr4-3800-for-amd/02-tzneo-ddr4-3800-c14-8gbx2-bandwidth.png`
/// - `F4-4266C17-8GTZR`: `_upload/htmlEdit/02_tzr_4266mhz_4x8gb%5B1%5D.png`
/// - `F4-4266C19-8GTZKKB`: `_upload/htmlEdit/03_tz_64gb_4266.png`
/// - `F5-6400J3239G16G`:
///   `img/pr/2023.08.22-gskill-ddr5-6400-amd-announce/03-ddr5-6400-c3239-16gx2-screenshot.png`
/// - `F5-9200C7474A16G`:
///   `img/pr/2026.05.29-gskill-showcase-ddr5-9200-1.1v-computex-2026/03-gskill-ddr5-9200-stress-test-screenshot.jpg`
///
/// Ficam de fora SODIMM (`S` no DDR5, série `RS` no DDR4:
/// `2/384/1683883097/F5-5600S4040A16GX1-RS`,
/// `2/197/1594018997/F4-3200C22S-16GRS`), RDIMM (`R`) e a linha Value, séries
/// `NT` e `NS` (`165/186/1535963581/F4-2666C19D-16GNT`, sem XMP).
fn gskill(c: &str) -> Option<Lido> {
    let letras = |s: &str| (2..=6).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_uppercase());
    if let Some(r) = c.strip_prefix("F4-") {
        let (velocidade, r) = digitos(r, 4..=4)?;
        let (cl, r) = digitos(r.strip_prefix('C')?, 2..=2)?;
        let r = r.strip_prefix(['D', 'Q', 'S']).unwrap_or(r);
        let (_, r) = digitos(r.strip_prefix('-')?, 1..=3)?;
        let serie = r.strip_prefix('G')?;
        let valida = letras(serie) && !serie.starts_with("RS") && !["NT", "NS"].contains(&serie);
        return valida.then_some((Ddr::Ddr4, velocidade, Some(cl)));
    }
    let (velocidade, r) = digitos(c.strip_prefix("F5-")?, 4..=4)?;
    let (timings, r) = digitos(r.strip_prefix(['J', 'U', 'C'])?, 4..=4)?;
    let (_, r) = um_de(r, |x| x.is_ascii_uppercase())?;
    let (_, r) = digitos(r, 1..=3)?;
    let r = r.strip_prefix('G')?;
    let do_kit = r.strip_prefix("X2-").or_else(|| r.strip_prefix("A2-"));
    let valido = r.is_empty()
        || do_kit.is_some_and(|serie| {
            (2..=8).contains(&serie.len()) && serie.bytes().all(|b| b.is_ascii_alphanumeric())
        });
    valido.then_some((Ddr::Ddr5, velocidade, Some(timings / 100)))
}

/// Crucial Pro DDR5: `CP` (`CP2K` no kit de dois), a capacidade do módulo, `G`,
/// os MT/s ÷ 100, `C`, a CL, `U5` (U-DIMM DDR5) e a cor (`B`, `W` ou nada):
/// `CP16G60C36U5B`.
///
/// Páginas de produto em `https://www.crucial.com/memory/ddr5/<código em
/// minúsculas>`, todas com perfil XMP e EXPO na velocidade do código; duas por
/// velocidade ou mais:
/// - 56: CP16G56C46U5, CP2K16G56C46U5
/// - 60: CP16G60C36U5B, CP2K16G60C48U5
/// - 64: CP2K16G64C38U5B, e a lista de kits das páginas acima (CP2K16G64C32U5W,
///   CP2K32G64C40U5B)
///
/// Ficam de fora a Crucial básica (`CT`, JEDEC), a Ballistix (sem fonte lida) e
/// o código com revisão (`.` e letras), que não se viu na linha Pro.
fn crucial(c: &str) -> Option<Lido> {
    let r = c.strip_prefix("CP")?;
    let (_, r) = digitos(r.strip_prefix("2K").unwrap_or(r), 1..=3)?;
    let (nn, r) = digitos(r.strip_prefix('G')?, 2..=2)?;
    if ![56, 60, 64].contains(&nn) {
        return None;
    }
    let (cl, r) = digitos(r.strip_prefix('C')?, 2..=2)?;
    ["U5", "U5B", "U5W"]
        .contains(&r)
        .then_some((Ddr::Ddr5, nn * 100, Some(cl)))
}

/// ADATA XPG, U-DIMM. DDR4: `AX4U`, os MT/s, a capacidade, `G`, a CL, a letra da
/// revisão, `-` e o acabamento (`AX4U320016G16A-SB10`: 3200, 16 GB, CL16).
/// DDR5: `AX5U`, os MT/s, `C`, a CL, a capacidade, `G`, `-` e o acabamento
/// (`AX5U6000C3016G-CLABK`: 6000, CL30, 16 GB).
///
/// Fichas em `https://webapi3.adata.com/storage/downloadfile/<arquivo>`:
/// - `datasheet_xpg_gammix_d10_ddr4_memory_module.pdf`
/// - `datasheet_xpg_spectrix_d35g_ddr4_rgb_memory_20260402.pdf`
/// - `datasheet_xpg_spectrix_d41_ddr4_rgb_memory_20250926.pdf`
/// - `datasheet_xpg_spectrix_d50_ddr4_rgb_dram_20250926_v2.pdf`
/// - `datasheet_xpg_lancer_ddr5_memory_20240930.pdf`
/// - `datasheet_xpg_lancer_rgb_ddr5_memory_20250916.pdf`
///
/// Ficam de fora SODIMM (`AX4S`), a ADATA sem XPG (`AD4U`, `AD5U`, JEDEC) e o
/// código sem o acabamento.
fn adata(c: &str) -> Option<Lido> {
    let (lido, r) = if let Some(r) = c.strip_prefix("AX4U") {
        let (velocidade, r) = exatos(r, 4)?;
        let (_, r) = digitos(r, 1..=3)?;
        let (cl, r) = digitos(r.strip_prefix('G')?, 2..=2)?;
        let (_, r) = um_de(r, |x| x.is_ascii_uppercase())?;
        ((Ddr::Ddr4, velocidade, Some(cl)), r)
    } else {
        let (velocidade, r) = digitos(c.strip_prefix("AX5U")?, 4..=4)?;
        let (cl, r) = exatos(r.strip_prefix('C')?, 2)?;
        let (_, r) = digitos(r, 1..=3)?;
        ((Ddr::Ddr5, velocidade, Some(cl)), r.strip_prefix('G')?)
    };
    let acabamento = r.strip_prefix('-')?;
    let valido = (2..=10).contains(&acabamento.len())
        && acabamento.bytes().all(|b| b.is_ascii_alphanumeric());
    valido.then_some(lido)
}

/// Exatamente `n` dígitos do começo, sem olhar o que vem depois.
fn exatos(s: &str, n: usize) -> Option<(u32, &str)> {
    let digitos = s.get(..n)?;
    if !digitos.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digitos.parse().ok()?, &s[n..]))
}

/// Os dígitos do começo, se a sequência inteira deles tiver esse tamanho.
fn digitos(s: &str, tamanho: std::ops::RangeInclusive<usize>) -> Option<(u32, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if !tamanho.contains(&n) {
        return None;
    }
    Some((s[..n].parse().ok()?, &s[n..]))
}

/// O primeiro caractere, se for aceito.
fn um_de(s: &str, aceita: impl Fn(char) -> bool) -> Option<(char, &str)> {
    let mut resto = s.chars();
    let c = resto.next().filter(|c| aceita(*c))?;
    Some((c, resto.as_str()))
}

/// A marca de DDR4 ou DDR5 no meio do código.
fn geracao<'a>(s: &'a str, ddr4: &str, ddr5: &str) -> Option<(Ddr, &'a str)> {
    s.strip_prefix(ddr4)
        .map(|r| (Ddr::Ddr4, r))
        .or_else(|| s.strip_prefix(ddr5).map(|r| (Ddr::Ddr5, r)))
}

/// Resto sem nada que não caiba num sufixo de cor ou revisão.
fn sufixo(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Cada código dá esta marca, geração e velocidade.
    fn confere(marca: Marca, ddr: Ddr, casos: &[(&str, u32)]) {
        for &(codigo, velocidade) in casos {
            let esperado = Kit {
                marca,
                ddr,
                velocidade,
            };
            assert_eq!(decodificar(codigo), Some(esperado), "{codigo}");
        }
    }

    #[test]
    fn corsair() {
        confere(
            Marca::Corsair,
            Ddr::Ddr4,
            &[
                ("CMK16GX4M2B3200C16", 3200),
                ("CMK32GX4M2Z3200C16W", 3200),
                ("CMW32GX4M2D3600C18", 3600),
                ("CMH32GX4M2E3200C16W", 3200),
                ("CMW32GX4M2A2666C16", 2666),
                ("CMG32GX4M2E3200C16", 3200),
                ("CMW16GX4M2D3000C16", 3000),
                ("CMK16GX4M2A2400C16", 2400),
                ("CMK8GX4M1A2400C16", 2400),
                ("CMT32GX4M2C3200C16", 3200),
                ("CMD32GX4M2C3200C16", 3200),
                ("CMN32GX4M2Z3600C18", 3600),
                ("CMR16GX4M2C3200C16", 3200),
                ("CMR64GX4M4C3200C16", 3200),
                ("CMU32GX4M2C3000C15", 3000),
                // Espaços do SMBIOS e caixa.
                ("  cmk16gx4m2b3200c16   ", 3200),
            ],
        );
        confere(
            Marca::Corsair,
            Ddr::Ddr5,
            &[
                ("CMH32GX5M2B6000C30", 6000),
                ("CMH64GX5M2D6000Z40", 6000),
                ("CMK32GX5M2B6000C28", 6000),
                ("CMH32GX5M2B6000Z32W", 6000),
                ("CMZ32GX5M2X6000Z28SN", 6000),
                ("CMZ32GX5M2X6000Z28OB", 6000),
                ("CMK16GX5M2E5200Z44", 5200),
                ("CMG32GX5M2B5200Z40", 5200),
                ("CMG32GX5M2B5600Z40", 5600),
                ("CMG64GX5M2B5600Z40", 5600),
                ("CMP32GX5M2B6000C30", 6000),
                ("CMT32GX5M2X6200C36", 6200),
                ("CMK32GX5M2A4800C40", 4800),
                ("CMKC48GX5M2X8000C38", 8000),
                ("CMKC48GX5M2X8200C40", 8200),
                ("CMHC48GX5M2X8000C38", 8000),
                ("CMHC48GX5M2X8400C40", 8400),
            ],
        );
    }

    #[test]
    fn kingston() {
        confere(
            Marca::Kingston,
            Ddr::Ddr4,
            &[
                ("HX421C14FB/8", 2133),
                ("HX421C14FB2/8", 2133),
                ("HX424C15FB/8", 2400),
                ("HX424C15FW2/8", 2400),
                ("KF426C16BB/8", 2666),
                ("HX426C16FB3/8", 2666),
                ("HX426C16FR/8", 2666),
                ("HX424C12SB2/8", 2400),
                ("HX428C14SB2/4", 2800),
                ("HX428C14SB/8", 2800),
                ("HX429C17FB2/8", 2933),
                ("HX429C17FB2K2/16", 2933),
                ("KF430C15BB/8", 3000),
                ("HX430C15FB3/8", 3000),
                ("HX430C15SB2/8", 3000),
                ("KF432C16BB/8", 3200),
                ("KF432C16BBK2/16", 3200),
                ("KF432C16BB1/16", 3200),
                ("HX432C16FB3/8", 3200),
                ("HX432C18FR/16", 3200),
                ("HX432C18FW2/8", 3200),
                ("HX433C16PB3/8", 3333),
                ("HX433C16PB3K2/16", 3333),
                ("HX434C16FB3/8", 3466),
                ("HX434C16FB3/16", 3466),
                ("KF436C16RB1/16", 3600),
                ("HX436C17FB3/8", 3600),
                ("KF437C19BB/8", 3733),
                ("HX437C19FB3/8", 3733),
                ("KF440C19RBK2/16", 4000),
                ("HX440C19PB3/8", 4000),
                ("HX441C19PB3/8", 4133),
                ("HX441C19PB3K2/16", 4133),
                ("KF442C19RB2K2/16", 4266),
                ("HX442C19PB3K2/16", 4266),
                ("KF446C19RBK2/16", 4600),
                ("HX446C19PB3K2/16", 4600),
                ("KF448C19RBK2/16", 4800),
                ("HX448C19PB3K2/16", 4800),
                ("KF453C20RBK2/16", 5333),
                ("KF453C20RB2K2/16", 5333),
            ],
        );
        confere(
            Marca::Kingston,
            Ddr::Ddr5,
            &[
                ("KF560C36BBE2A-16", 6000),
                ("KF556C40BB-16", 5600),
                ("KF556C40BW-16", 5600),
                ("KF560C40BW-16", 6000),
                ("KF564C32RS-16", 6400),
                ("KF560C32RS-16", 6000),
                ("KF564C32RW-16", 6400),
                ("KF560C32RW-16", 6000),
                ("KF584CU40RS-24", 8400),
                ("KF588CU42RSA-24", 8800),
                ("KF560C36BBEK2-32", 6000),
                ("KF548C38BB-8", 4800),
                ("KF548C38BB-16", 4800),
                ("KF552C40BB-16", 5200),
                ("KF552C40BW-16", 5200),
                ("KF568C34BB-16", 6800),
                ("KF568C34BW-16", 6800),
                ("KF572C38RS-16", 7200),
                ("KF572C38RW-16", 7200),
                ("KF576C38RS-16", 7600),
                ("KF576C38RW-16", 7600),
                ("KF580C38RS-16", 8000),
                ("KF580C38RSA-16", 8000),
                ("KF584CU40RW-24", 8400),
                ("KF588CU42RS-24", 8800),
            ],
        );
    }

    #[test]
    fn teamgroup() {
        confere(
            Marca::TeamGroup,
            Ddr::Ddr4,
            &[
                ("TLZGD416G3200HC16CDC01", 3200),
                ("TLZGD432G3600HC18JDC01", 3600),
                ("TF3D416G3600HC18JDC01", 3600),
                ("TF3D416G3200HC16CDC01", 3200),
                ("TDZGD416G3200HC16CDC01", 3200),
                ("TTZD432G3200HC16FDC01", 3200),
                // Cortado em 20 caracteres pelo SPD.
                ("TF3D416G3600HC18JDC0", 3600),
                // Linhas fora do decodificador, das páginas de produto.
                ("TF1D416G3200HC16CDC01", 3200),
                ("TF1D416G3600HC18EDC01", 3600),
                ("TF2D416G3000HC16CDC01", 3000),
                ("TF2D416G3200HC16CDC01", 3200),
                ("TDGED416G3000HC16CDC01", 3000),
                ("TDGED416G3200HC16CQC01", 3200),
                ("TDRED416G3000HC16CDC01", 3000),
                ("TDRED416G3200HC16CQC01", 3200),
                ("TDPRD416G3200HC16ADC01", 3200),
                ("TDPRD48G3333HC17CDC01", 3333),
                ("TLGED416G3200HC16CDC01", 3200),
                ("TLGED432G3200HC16CQC01", 3200),
                ("TLRED416G3200HC16CQC01", 3200),
                ("TLRED432G3200HC16CDC01", 3200),
                ("TLZBD416G3200HC16FDC01", 3200),
                ("TLZBD416G3600HC18JDC01", 3600),
                ("TXBD416G4000HC18GDC01", 4000),
                ("TXBD432G3600HC16AQC01", 3600),
            ],
        );
        confere(
            Marca::TeamGroup,
            Ddr::Ddr5,
            &[
                ("FF3D532G6000HC30DC01", 6000),
                ("FF3D516G6000HC38A01", 6000),
                ("FF7D532G6000HC38ADC01", 6000),
                ("FLBD564G6400HC34BDC01", 6400),
                ("FLRD532G7000HC32CDC01", 7000),
                ("FF9D548G8400HC42BDC-CU01", 8400),
            ],
        );
    }

    #[test]
    fn patriot() {
        confere(
            Marca::Patriot,
            Ddr::Ddr4,
            &[
                ("PVS416G320C6K", 3200),
                ("PVS432G360C8K", 3600),
                ("PVSR416G360C0K", 3600),
                ("PVSR432G320C8K", 3200),
                ("PVSR416G320C8", 3200),
                ("PVB416G320C6K", 3200),
                ("PVB416G413C8K", 4133),
                ("PVR416G320C6K", 3200),
                ("PVR416G320C6KW", 3200),
                ("PVR416G360C8KW", 3600),
                ("PVR416G413C9K", 4133),
                ("PVE2416G320C8K", 3200),
                ("PVE2432G360C0K", 3600),
                ("PV416G320C6K", 3200),
                ("PV416G360C8K", 3600),
                ("PVS416G300C6K", 3000),
                ("PVS432G300C6K", 3000),
                ("PVS416G340C6K", 3400),
                ("PV416G340C6K", 3400),
                ("PVE2416G400C0K", 4000),
                ("PVE2432G400C0K", 4000),
            ],
        );
        confere(
            Marca::Patriot,
            Ddr::Ddr5,
            &[
                ("PVVR532G600C30K", 6000),
                ("PVVR532G720C34K", 7200),
                ("PVV532G600C30K", 6000),
                ("PVV516G520C36K", 5200),
                ("PVV532G60C30", 6000),
                ("PVV58G600C36G", 6000),
                ("PVV516G600C36GK", 6000),
                ("PVXR532G60C30K", 6000),
                ("PVXR532G60C30KM", 6000),
                ("PVXR532G80C38K", 8000),
                ("PVX532G60C30K", 6000),
                ("PVX532G82C38K", 8200),
                ("PVER516G60C30W", 6000),
                ("PVER532G60C30KW", 6000),
                ("PVER532G60C36KT", 6000),
                ("VIR532G60C36K", 6000),
                ("VIR564G64C36K", 6400),
                ("VI532G60C36K", 6000),
                ("VI532G64C36K", 6400),
                ("VV532G60C28AK", 6000),
                ("VV516G60C36A", 6000),
                ("VEB532G6030KW", 6000),
                ("VEB532G6432KW", 6400),
                ("VEB516G5636W", 5600),
                ("VEB516G6030W", 6000),
                ("VEUR532G6036K", 6000),
                ("VEUR548G8038K", 8000),
                ("VEU564G6432K", 6400),
                ("VEU532G6036", 6000),
                ("VXA532G8038K", 8000),
                ("VXA532G6030K", 6000),
                ("VXR548G8640CK", 8600),
                ("VXR548G9244CK", 9200),
                ("VX548G8640CK", 8600),
                ("VX548G9646CK", 9600),
                ("VIR532G6036KRG", 6000),
                ("VIR548G8640KRG", 8600),
            ],
        );
    }

    #[test]
    fn gskill() {
        confere(
            Marca::GSkill,
            Ddr::Ddr4,
            &[
                // Kits.
                ("F4-3200C16D-16GVKB", 3200),
                ("F4-3600C16D-16GTZNC", 3600),
                ("F4-3600C16Q-32GTZNC", 3600),
                ("F4-3600C16Q-64GVKC", 3600),
                ("F4-3200C16S-16GVK", 3200),
                ("F4-3200C16S-8GIS", 3200),
                // Por pente, como o SPD grava.
                ("F4-3800C14-8GTZN", 3800),
                ("F4-4266C17-8GTZR", 4266),
                ("F4-4266C19-8GTZKKB", 4266),
            ],
        );
        confere(
            Marca::GSkill,
            Ddr::Ddr5,
            &[
                ("F5-6000J3038F16GX2-TZ5NR", 6000),
                ("F5-6000J3636F16GX2-FX5", 6000),
                ("F5-5600U3636C16GX2-RS5K", 5600),
                ("F5-5600U3636C16GA2-RS5K", 5600),
                ("F5-6400J3239G16GX2-TZ5K", 6400),
                ("F5-6400J3239G16GA2-TZ5K", 6400),
                ("F5-8200C4052G24GX2-TZ5CK", 8200),
                ("F5-8400C4052G24GX2-TZ5CK", 8400),
                ("F5-6400J3239G16G", 6400),
                ("F5-9200C7474A16G", 9200),
            ],
        );
    }

    #[test]
    fn crucial() {
        confere(
            Marca::Crucial,
            Ddr::Ddr5,
            &[
                ("CP16G56C46U5", 5600),
                ("CP2K16G56C46U5", 5600),
                ("CP16G60C36U5B", 6000),
                ("CP16G60C36U5W", 6000),
                ("CP2K16G60C48U5", 6000),
                ("CP2K16G64C38U5B", 6400),
                ("CP2K16G64C32U5W", 6400),
                ("CP2K32G64C40U5B", 6400),
            ],
        );
    }

    #[test]
    fn adata() {
        confere(
            Marca::Adata,
            Ddr::Ddr4,
            &[
                ("AX4U32008G16A-SB10", 3200),
                ("AX4U36008G18I-DB10", 3600),
                ("AX4U320016G16A-SBKD35G", 3200),
                ("AX4U32008G16A-DTBKD35G", 3200),
                ("AX4U32008G16A-ST41", 3200),
                ("AX4U360016G18I-DT41", 3600),
                ("AX4U32008G16A-ST50", 3200),
                ("AX4U320032G16A-DT50", 3200),
            ],
        );
        confere(
            Marca::Adata,
            Ddr::Ddr5,
            &[
                ("AX5U6000C3016G-CLABK", 6000),
                ("AX5U6400C3232G-DCLAWH", 6400),
                ("AX5U6000C3048G-DCLARWH", 6000),
                ("AX5U7200C3416G-CLARBK", 7200),
                ("AX5U8000C3816G-CLARBK", 8000),
            ],
        );
    }

    #[test]
    fn o_que_nao_deve_casar() {
        for codigo in [
            // JEDEC de fábrica: Samsung, SK hynix, Micron, Kingston, Corsair e
            // Crucial básico.
            "M378A1K43CB2-CRC",
            "M378A2G43AB3-CWE",
            "M323R2GA3BB0-CQKOL",
            "HMA81GU6CJR8N-VK",
            "HMCG78AGBUA081N",
            "8ATF1G64AZ-3G2R1",
            "MTA8ATF1G64AZ-3G2E1",
            "KVR32N22S8/8",
            "KVR56U46BS8-16",
            "KCP432NS8/8",
            "CMV8GX4M1A2666C18",
            "CT8G4DFRA32A",
            "CT16G4DFRA32A",
            "CT16G48C40U5",
            "CT16G56C46U5",
            "CT16G64C52CU5",
            "CP16G4DFRA32A",
            "AD4U320038G22-SGN",
            "AD5U560016G-S",
            // G.Skill sem XMP (Value), SODIMM e RDIMM.
            "F4-2666C19D-16GNT",
            "F4-2400C15D-16GNS",
            "F4-3200C22S-16GRS",
            "F4-3200C16D-16GRS",
            "F5-5600S4040A16GX1-RS",
            "F5-6400R3239G16GQ4-T5N",
            "AX4S32008G16A-SB10",
            // SODIMM.
            "CMSX16GX4M2A3200C22",
            "CMSX32GX5M2A5600C48",
            "CMSO16GX4M1A2133C15",
            "HX426S15IB2/8",
            "KF426S15IB/8",
            "KF432S20IB/16",
            "KF548S38IB-16",
            "KF556S40IB-16",
            "CT16G4SFRA32A",
            // Servidor e ECC.
            "CMA64GX5M4B6400C32",
            "KF556R36RBK4-64",
            "KSM32ED8/32HC",
            "KSM56E46BS8KM-16HA",
            // DDR3.
            "KHX1600C9D3K2/8G",
            "HX318C10FK2/16",
            // Curtos do SPD Kingston, sem fonte oficial.
            "KF3200C16D4/8GX",
            "KF3600C18D4/16GX",
            "KHX3200C16D4/8GX",
            "KHX2666C16/8G",
            "KF560C36-16",
            "KF556C40-16",
            // Anomalias oficiais: 4000 no código e 3000 testado; primeiro
            // perfil menor que o do código.
            "CMR16GX4M2F4000C19",
            "VIR532G70C32K",
            "VIR548G82C38K",
            // TeamGroup sem XMP, SODIMM e linhas fora do T-Force.
            "TTZD416G3200HC2201",
            "TED416G3200C22DC01",
            "TPD416G2666HC19QC01",
            "TPD432G3200HC22DC01",
            "TTZD464G3200HC22DC-S01",
            "TF12D416G3200HC16CDC01",
            // Patriot SODIMM e Signature.
            "PVS416G320C8S",
            "PV432G240C5SK",
            "PSD48G266681",
            // Códigos genéricos que alguns módulos gravam no SPD.
            "TEAMGROUP-UD4-3200",
            "TEAMGROUP-UD5-6000",
            "DDR4 3200",
            "3200 C16 Series",
            // Truncados, lixo e variações do formato.
            "CMK16GX4M2B",
            "KF432C16BB",
            "FF3D532G6000HC",
            "PVS416G320C",
            "F4-3600C16D-16G",
            "F4-3600C16D",
            "F5-6000J3038F16",
            "F5-6000J3038F16GX2",
            "CP16G60C36U5X",
            "AX4U32008G16A-",
            "AX5U6000C3016G",
            "CMK16GX4M2B32000C16",
            "XCMK16GX4M2B3200C16",
            "CMK16GX4M2B3200C16 rev",
            "Unknown",
            "None",
            "",
            "   ",
            "Ⓜ️ção",
        ] {
            assert_eq!(decodificar(codigo), None, "{codigo}");
        }
    }

    #[test]
    fn sem_duas_fontes_e_silencio() {
        for codigo in [
            // Crucial Ballistix. Os dois primeiros são módulos lidos num PC.
            "BLS4G4D240FSB.8FBD2",
            "BLS4G4D240FSB.8FBD",
            "BLS4G4D240FSB",
            "BL2K8G32C16U4B",
            "BL2K8G36C16U4R",
            "BLM8G32C16U4B",
            "BLT8G4D32AETA",
            "BLS8G4D32AESCK",
            "BLE4K8G4D36BEEAK",
            // Crucial Pro com a revisão no fim: sem exemplo nessa linha.
            "CP16G60C36U5B.M8D1",
            // G.Skill: kit de oito e de quatro DDR5, sem ficha aberta.
            "F4-3600C14Q2-64GTZNA",
            "F5-6000J3040G32GX4-TZ5NR",
            // ADATA sem o acabamento.
            "AX4U32008G16A",
            // Kingston: o 5133 tem uma ficha só.
            "KF451C20RBK2/16",
            // TeamGroup: fora do decodificador e com um código só.
            "TDRGD416G3000HC16CDC01",
            "TDRRD416G3000HC16CDC01",
            "FFRD532G6000HC30DC01",
            "FFU7D532G6000HC28ADC01",
            "FFU8D532G6000HC28ADC01",
            "FLUBD532G6000HC28ADC01",
            "FLURD532G6000HC28ADC01",
            // Patriot: sufixos sem exemplo.
            "PVS416G320C6W",
            "VI532G60C36",
        ] {
            assert_eq!(decodificar(codigo), None, "{codigo}");
        }
    }

    #[test]
    fn latencia_jedec_e_modulo_sem_perfil() {
        for codigo in [
            "CMK8GX4M1A2133C15",
            "CMK8GX4M1A2400C17",
            "CMK8GX4M1A2666C19",
            "CMK8GX4M1A2933C21",
            "CMK8GX4M1A3200C22",
            "KF432C22BB/8",
            "F4-2666C19D-16GVR",
            "F4-3200C22D-32GVK",
            "AX4U32008G22A-SB10",
        ] {
            assert_eq!(decodificar(codigo), None, "{codigo}");
        }
        assert!(decodificar("CMK8GX4M1A2666C16").is_some());
    }

    #[test]
    fn nenhum_pedaco_de_codigo_derruba() {
        for codigo in [
            "CMK16GX4M2B3200C16",
            "KF560C36BBEK2-32",
            "HX429C17FB2K2/16",
            "FF9D548G8400HC42BDC-CU01",
            "TLZBD416G3600HC18JDC01",
            "PVS416G320C6K",
            "PVV532G600C30K",
            "VI532G60C36K",
            "VEU564G6432K",
            "F4-3600C16D-16GTZNC",
            "F5-6000J3038F16GX2-TZ5NR",
            "CP2K16G60C48U5",
            "AX4U320016G16A-SB10",
            "AX5U6000C3016G-CLABK",
        ] {
            for n in 0..=codigo.len() {
                decodificar(&codigo[..n]);
                decodificar(&codigo[n..]);
            }
        }
    }
}
