//! XMP/EXPO desligado: a memória roda abaixo da velocidade vendida do kit.
//! O app não grava nada na BIOS; mostra uma linha de guia, e só quando tem
//! certeza. Na dúvida, silêncio.
//!
//! A velocidade vendida vem do part number ([`super::part_number`]). Comparar
//! o Speed do SMBIOS com o Configured Speed não serve: muitas BIOS põem o
//! valor JEDEC no Speed, e os dois ficam iguais com o perfil desligado.
//!
//! Ganho medido com o perfil ligado: cerca de 4–5% de FPS médio sem X3D e
//! 1–2% com X3D (ver `regras/candidatos-ambiente.md`).

use super::part_number::{self, Ddr, Kit};
use super::smbios::{Modulo, Smbios};

/// Form Factor do tipo 17: só módulo de desktop (SODIMM é 0x0D, e memória
/// soldada usa outros).
const DIMM: u8 = 0x09;

/// Chassis de portátil (DSP0134, tabela 17): portátil, laptop, notebook, de
/// mão, dock, subnotebook, tablet, conversível e destacável.
const PORTATEIS: [u8; 9] = [0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0E, 0x1E, 0x1F, 0x20];

/// Só avisa se a velocidade em uso for menor que esta porcentagem da vendida.
/// A folga de 5% cobre o arredondamento da placa: um perfil de 3600 rodando
/// em 3533 ou 3466 está ligado.
const MINIMO_POR_CENTO: u32 = 95;

/// Chipsets Intel em que o perfil pode não passar da velocidade do
/// processador, e o aviso apareceria com o XMP já ligado: aí o app se cala.
/// Antes da série 500, só os Z fazem overclock de memória; nela, o B560 e o
/// H570 passaram a fazer
/// (<https://www.tomshardware.com/news/intel-enables-memory-overclocking-on-h570-and-b560-chipsets>).
/// Os H e Q das séries seguintes (H510, H610, H810 e Q) entram por precaução,
/// sem fonte oficial: o erro possível é só o app ficar calado.
const CHIPSETS_TRAVADOS: [&str; 23] = [
    "H110", "B150", "H170", "Q150", "Q170", "B250", "H270", "Q270", "H310", "B360", "B365", "H370",
    "Q370", "H410", "B460", "H470", "Q470", "H510", "Q570", "H610", "Q670", "H810", "Q870",
];

/// A memória está abaixo da velocidade vendida do kit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XmpDesligado {
    pub ddr: Ddr,
    /// Velocidade em uso, em MT/s.
    pub atual: u32,
    /// Velocidade vendida do kit, em MT/s.
    pub vendida: u32,
}

impl XmpDesligado {
    /// A linha de guia, mostrada na janela e no `--plano`.
    pub fn aviso(&self) -> String {
        // O EXPO só existe em DDR5.
        let ligar = match self.ddr {
            Ddr::Ddr4 => "Ligue o XMP na BIOS (em algumas placas AMD ele se chama DOCP)",
            Ddr::Ddr5 => "Ligue o XMP (Intel) ou o EXPO (AMD) na BIOS",
        };
        format!(
            "A memória está a {} MT/s, abaixo dos {} MT/s do kit. {ligar}: costuma render \
             alguns por cento de FPS. Se o PC ficar instável, desligue de novo.",
            self.atual, self.vendida
        )
    }
}

/// Há XMP/EXPO desligado neste PC? `None` = não há, ou não dá para saber.
pub fn verificar(s: &Smbios) -> Option<XmpDesligado> {
    // Sem o tipo do chassi, não dá para saber se é notebook.
    if PORTATEIS.contains(&s.chassi?) || s.placa_mae.as_deref().is_some_and(chipset_travado) {
        return None;
    }
    let (kit, atual) = modulo(s.modulos.first()?)?;
    // Kit misto (ou um módulo que não se reconhece): não há uma velocidade
    // vendida para cobrar.
    if s.modulos.iter().any(|m| modulo(m) != Some((kit, atual))) {
        return None;
    }
    let (ddr, vendida) = (kit.ddr, kit.velocidade);
    // Com três ou quatro módulos DDR5 a placa baixa a velocidade de propósito,
    // com o perfil ligado ou não.
    if ddr == Ddr::Ddr5 && s.modulos.len() > 2 {
        return None;
    }
    // Sem perfil, a memória roda numa velocidade JEDEC: até 3200 no DDR4 e
    // 5600 no DDR5. Acima disso o perfil (ou um ajuste à mão) já está ligado,
    // como num kit de 6400 posto em 6000. Abaixo do mínimo JEDEC desses
    // processadores, a BIOS está informando outra coisa (o clock, por
    // exemplo, que é a metade).
    let plausivel = match ddr {
        Ddr::Ddr4 => 2100..=3200,
        Ddr::Ddr5 => 3600..=5600,
    };
    let desligado = plausivel.contains(&atual) && atual * 100 < vendida * MINIMO_POR_CENTO;
    desligado.then_some(XmpDesligado {
        ddr,
        atual,
        vendida,
    })
}

/// O kit e a velocidade em uso de um módulo de desktop reconhecido.
fn modulo(m: &Modulo) -> Option<(Kit, u32)> {
    let kit = part_number::decodificar(m.part_number.as_deref()?)?;
    // O código tem de ser da mesma geração que o SMBIOS informa.
    (m.formato == DIMM && m.tipo == kit.ddr.tipo_smbios()).then_some((kit, m.configurada?))
}

/// O modelo da placa-mãe cita um chipset travado ("PRIME B460M-A")?
fn chipset_travado(placa: &str) -> bool {
    let placa = placa.to_ascii_uppercase();
    CHIPSETS_TRAVADOS.iter().any(|c| {
        placa.match_indices(c).any(|(i, _)| {
            let antes = placa[..i].chars().next_back();
            let depois = placa[i + c.len()..].chars().next();
            !antes.is_some_and(|a| a.is_ascii_alphanumeric())
                && !depois.is_some_and(|d| d.is_ascii_digit())
        })
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::deteccao::smbios::{self, exemplos};

    const DDR4: u8 = 0x1A;
    const DDR5: u8 = 0x22;
    const SODIMM: u8 = 0x0D;

    const LPX_3200: &str = "CMK16GX4M2B3200C16";
    const FURY_6000: &str = "KF560C36BBE2A-16";

    /// PC com este chassi e estes módulos (tipo, formato, configurada, código).
    fn pc(chassi: u8, modulos: &[(u8, u8, u32, &str)]) -> Smbios {
        let mut e = vec![exemplos::chassi(chassi), exemplos::soquete_vazio()];
        // Speed igual à configurada: o caso em que o SMBIOS sozinho não diz nada.
        e.extend(
            modulos
                .iter()
                .map(|&(t, f, v, codigo)| exemplos::modulo(0x5C, t, f, v, v, codigo)),
        );
        smbios::interpretar(&exemplos::tabela(&e)).unwrap()
    }

    /// Desktop com `n` módulos iguais.
    fn desktop(tipo: u8, n: usize, configurada: u32, codigo: &str) -> Smbios {
        pc(0x03, &vec![(tipo, DIMM, configurada, codigo); n])
    }

    fn avisa(s: &Smbios) -> Option<(u32, u32)> {
        verificar(s).map(|x| (x.atual, x.vendida))
    }

    #[test]
    fn xmp_desligado_no_desktop() {
        for n in [1, 2, 4] {
            let s = desktop(DDR4, n, 2133, LPX_3200);
            assert_eq!(avisa(&s), Some((2133, 3200)), "{n}");
        }
        for v in [4800, 5200, 5600] {
            let s = desktop(DDR5, 2, v, FURY_6000);
            assert_eq!(avisa(&s), Some((v, 6000)));
        }
        // Kit misto de tamanhos, mas mesma marca e velocidade.
        let s = pc(
            0x03,
            &[
                (DDR4, DIMM, 2666, LPX_3200),
                (DDR4, DIMM, 2666, "CMK32GX4M2E3200C16"),
            ],
        );
        assert_eq!(avisa(&s), Some((2666, 3200)));
    }

    #[test]
    fn xmp_ligado_ou_dentro_da_folga() {
        for (tipo, v, codigo) in [
            (DDR4, 3200, LPX_3200),
            (DDR4, 3600, "KF436C16RB1/16"),
            // Arredondamento da placa.
            (DDR4, 3533, "KF436C16RB1/16"),
            (DDR4, 3466, "KF436C16RB1/16"),
            (DDR5, 6000, FURY_6000),
            (DDR5, 5800, FURY_6000),
        ] {
            assert_eq!(avisa(&desktop(tipo, 2, v, codigo)), None, "{v} {codigo}");
        }
        // Limite da folga de 5%: 95% da vendida ainda não avisa.
        assert_eq!(avisa(&desktop(DDR4, 2, 3040, LPX_3200)), None);
        assert!(avisa(&desktop(DDR4, 2, 3000, LPX_3200)).is_some());
    }

    #[test]
    fn velocidade_acima_do_jedec_e_perfil_ou_ajuste_a_mao() {
        // Kit de 4000 posto em 3600, kit de 6400 posto em 6000.
        let s = desktop(DDR4, 2, 3600, "KF440C19RBK2/16");
        assert_eq!(avisa(&s), None);
        let s = desktop(DDR5, 2, 6000, "KF564C32RS-16");
        assert_eq!(avisa(&s), None);
    }

    #[test]
    fn velocidade_implausivel_e_silencio() {
        // BIOS antiga informando o clock em MHz (metade dos MT/s).
        assert_eq!(avisa(&desktop(DDR4, 2, 1600, LPX_3200)), None);
        assert_eq!(avisa(&desktop(DDR5, 2, 3000, FURY_6000)), None);
        // Desconhecida.
        assert_eq!(avisa(&desktop(DDR4, 2, 0, LPX_3200)), None);
    }

    #[test]
    fn notebook_e_sodimm_ficam_de_fora() {
        for chassi in PORTATEIS {
            let s = pc(chassi, &[(DDR4, DIMM, 2133, LPX_3200)]);
            assert_eq!(avisa(&s), None, "{chassi}");
        }
        // Todos os chassis de mesa comuns valem, inclusive "outro" e
        // "desconhecido", que placas avulsas usam.
        for chassi in [0x01, 0x02, 0x03, 0x04, 0x06, 0x07] {
            let s = pc(chassi, &[(DDR4, DIMM, 2133, LPX_3200)]);
            assert!(avisa(&s).is_some(), "{chassi}");
        }
        let s = pc(0x03, &[(DDR4, SODIMM, 2133, LPX_3200)]);
        assert_eq!(avisa(&s), None);
        // Sem o tipo 3, não dá para saber.
        let mut s = desktop(DDR4, 2, 2133, LPX_3200);
        s.chassi = None;
        assert_eq!(avisa(&s), None);
    }

    #[test]
    fn kit_misto_ou_desconhecido_e_silencio() {
        for outro in [
            // Outra velocidade, outra marca, código de fábrica (JEDEC) e vazio.
            (DDR4, DIMM, 2133, "CMK16GX4M2B3600C18"),
            (DDR4, DIMM, 2133, "KF432C16BB/8"),
            (DDR4, DIMM, 2133, "M378A1K43CB2-CRC"),
            (DDR4, DIMM, 2133, ""),
            // Velocidades em uso diferentes.
            (DDR4, DIMM, 2400, LPX_3200),
        ] {
            let s = pc(0x03, &[(DDR4, DIMM, 2133, LPX_3200), outro]);
            assert_eq!(avisa(&s), None, "{outro:?}");
            let s = pc(0x03, &[outro, (DDR4, DIMM, 2133, LPX_3200)]);
            assert_eq!(avisa(&s), None, "{outro:?}");
        }
        // Código de DDR4 num módulo que o SMBIOS diz ser DDR5, e o contrário.
        assert_eq!(avisa(&desktop(DDR5, 2, 4800, LPX_3200)), None);
        assert_eq!(avisa(&desktop(DDR4, 2, 2133, FURY_6000)), None);
        // Sem módulo nenhum.
        assert_eq!(avisa(&pc(0x03, &[])), None);
    }

    #[test]
    fn quatro_modulos_ddr5_e_silencio() {
        for n in [3, 4] {
            assert_eq!(avisa(&desktop(DDR5, n, 3600, FURY_6000)), None, "{n}");
        }
    }

    #[test]
    fn chipset_intel_travado_e_silencio() {
        let mut s = desktop(DDR4, 2, 2666, LPX_3200);
        for placa in [
            "PRIME B460M-A",
            "H410M S2H",
            "B365M PRO-VDH",
            "GA-B250M-DS3H",
            "PRIME H610M-K D4",
            "h470 steel legend",
        ] {
            s.placa_mae = Some(placa.into());
            assert_eq!(avisa(&s), None, "{placa}");
        }
        for placa in [
            "PRIME Z490-A",
            "TUF GAMING B560M-PLUS",
            "B660M DS3H DDR4",
            "PRIME B450M-A",
            "B550M PRO4",
            "A320M-K",
            "MAG B760 TOMAHAWK",
            "0H4100",
        ] {
            s.placa_mae = Some(placa.into());
            assert!(avisa(&s).is_some(), "{placa}");
        }
    }

    #[test]
    fn a_linha_fala_do_perfil_certo() {
        let linha = |s: &Smbios| verificar(s).unwrap().aviso();
        let d4 = linha(&desktop(DDR4, 2, 2133, LPX_3200));
        assert_eq!(
            d4,
            "A memória está a 2133 MT/s, abaixo dos 3200 MT/s do kit. Ligue o XMP na BIOS \
             (em algumas placas AMD ele se chama DOCP): costuma render alguns por cento de \
             FPS. Se o PC ficar instável, desligue de novo."
        );
        let d5 = linha(&desktop(DDR5, 2, 4800, FURY_6000));
        assert!(d5.contains("XMP (Intel) ou o EXPO (AMD)"), "{d5}");
        assert!(!d4.contains("EXPO"));
    }
}
