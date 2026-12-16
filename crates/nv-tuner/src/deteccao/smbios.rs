//! SMBIOS (DMTF DSP0134) lido direto do Windows com
//! `GetSystemFirmwareTable("RSMB")`, sem WMI nem COM. Só leitura, e só o que a
//! checagem de XMP/EXPO ([`super::xmp`]) usa: o chassi (tipo 3), a placa-mãe
//! (tipo 2) e os módulos de memória instalados (tipo 17). Número de série não
//! é lido.
//!
//! Offsets conferidos na DSP0134 3.8.0:
//! <https://www.dmtf.org/sites/default/files/standards/documents/DSP0134_3.8.0.pdf>
//! Versões antigas têm estruturas mais curtas: campo além do tamanho da
//! estrutura é campo desconhecido.

use windows_sys::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};

/// O que o SMBIOS diz deste PC, do que a checagem usa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Smbios {
    /// Tipo do chassi (tipo 3, 05h), sem o bit do cadeado.
    pub chassi: Option<u8>,
    /// Modelo da placa-mãe (tipo 2, 05h), ex.: "PRIME B460M-A".
    pub placa_mae: Option<String>,
    /// Módulos instalados (tipo 17 com Size diferente de zero).
    pub modulos: Vec<Modulo>,
}

/// Um módulo de memória (tipo 17).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Modulo {
    /// Memory Type (12h): 0x1A = DDR4, 0x22 = DDR5.
    pub tipo: u8,
    /// Form Factor (0Eh): 0x09 = DIMM, 0x0D = SODIMM.
    pub formato: u8,
    /// Speed (15h; 54h se não couber), em MT/s: a máxima que a BIOS informa.
    pub velocidade: Option<u32>,
    /// Configured Memory Speed (20h; 58h se não couber), em MT/s: a que está
    /// em uso.
    pub configurada: Option<u32>,
    /// Manufacturer (17h).
    pub fabricante: Option<String>,
    /// Part Number (1Ah), sem os espaços das pontas.
    pub part_number: Option<String>,
}

/// Lê o SMBIOS desta máquina; `None` = não deu para saber.
pub fn ler() -> Option<Smbios> {
    // SAFETY: com buffer nulo e tamanho zero a chamada só informa o tamanho.
    let tamanho = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    if tamanho == 0 {
        return None;
    }
    let mut buffer = vec![0u8; tamanho as usize];
    // SAFETY: `buffer` tem `tamanho` bytes graváveis.
    let lido = unsafe { GetSystemFirmwareTable(RSMB, 0, buffer.as_mut_ptr(), tamanho) };
    // Zero = falhou; mais que o buffer = nada foi copiado.
    if lido == 0 || lido > tamanho {
        return None;
    }
    buffer.truncate(lido as usize);
    interpretar(&buffer)
}

/// Interpreta o retorno de `GetSystemFirmwareTable("RSMB")`
/// (`RawSMBIOSData`: quatro bytes de versão, o tamanho da tabela em `u32` e a
/// tabela). `None` = tabela cortada ou malformada.
pub fn interpretar(bruto: &[u8]) -> Option<Smbios> {
    let tamanho = usize::try_from(dword(bruto, 4)?).ok()?;
    let mut resto = bruto.get(8..)?.get(..tamanho)?;
    let mut lido = Smbios::default();
    while !resto.is_empty() {
        // Cabeçalho: tipo, tamanho da parte formatada e handle.
        let tipo = resto[0];
        let formatada = resto.get(..usize::from(byte(resto, 1)?))?;
        if formatada.len() < 4 {
            return None;
        }
        // Depois vêm os textos, cada um com um zero no fim, e mais um zero.
        let depois = &resto[formatada.len()..];
        let fim = depois.windows(2).position(|p| p == [0, 0])?;
        let textos = &depois[..fim];
        resto = &depois[fim + 2..];
        match tipo {
            2 => lido.placa_mae = lido.placa_mae.or_else(|| texto(formatada, 0x05, textos)),
            // Com mais de um chassi (gabinete de expansão), vale o primeiro.
            3 => lido.chassi = lido.chassi.or_else(|| Some(byte(formatada, 0x05)? & 0x7F)),
            17 => lido.modulos.extend(tipo_17(formatada, textos)),
            // Fim da tabela.
            127 => break,
            _ => {}
        }
    }
    Some(lido)
}

/// O módulo de uma estrutura do tipo 17; `None` = soquete vazio.
fn tipo_17(f: &[u8], textos: &[u8]) -> Option<Modulo> {
    // Size (0Ch): zero = soquete vazio.
    if word(f, 0x0C)? == 0 {
        return None;
    }
    Some(Modulo {
        tipo: byte(f, 0x12).unwrap_or(0),
        formato: byte(f, 0x0E).unwrap_or(0),
        velocidade: velocidade(f, 0x15, 0x54),
        configurada: velocidade(f, 0x20, 0x58),
        fabricante: texto(f, 0x17, textos),
        part_number: texto(f, 0x1A, textos),
    })
}

/// Velocidade em MT/s: zero = desconhecida; 0xFFFF = está no campo estendido
/// (SMBIOS 3.3), em 31 bits.
fn velocidade(f: &[u8], campo: usize, estendido: usize) -> Option<u32> {
    match word(f, campo)? {
        0 => None,
        0xFFFF => Some(dword(f, estendido)? & 0x7FFF_FFFF).filter(|v| *v > 0),
        v => Some(v.into()),
    }
}

/// O texto que o campo em `campo` referencia (1 = o primeiro; 0 = nenhum).
fn texto(f: &[u8], campo: usize, textos: &[u8]) -> Option<String> {
    let indice = usize::from(byte(f, campo)?).checked_sub(1)?;
    let t = String::from_utf8_lossy(textos.split(|b| *b == 0).nth(indice)?);
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

fn byte(b: &[u8], em: usize) -> Option<u8> {
    b.get(em).copied()
}

fn word(b: &[u8], em: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(em..em + 2)?.try_into().ok()?))
}

fn dword(b: &[u8], em: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(em..em + 4)?.try_into().ok()?))
}

/// Blobs de exemplo, também usados nos testes da regra e do app.
#[cfg(test)]
pub(crate) mod exemplos {
    /// Uma estrutura: cabeçalho, parte formatada até `tamanho` e os textos.
    pub fn estrutura(tipo: u8, tamanho: u8, campos: &[(usize, &[u8])], textos: &[&str]) -> Vec<u8> {
        let mut e = vec![0u8; usize::from(tamanho)];
        e[0] = tipo;
        e[1] = tamanho;
        for (em, bytes) in campos {
            // Campo além do tamanho da versão: não existe nela.
            if let Some(alvo) = e.get_mut(*em..*em + bytes.len()) {
                alvo.copy_from_slice(bytes);
            }
        }
        // O SMBIOS não tem texto vazio: um zero a mais encerraria a lista.
        let vazia = e.len();
        for t in textos.iter().filter(|t| !t.is_empty()) {
            e.extend_from_slice(t.as_bytes());
            e.push(0);
        }
        if e.len() == vazia {
            e.push(0);
        }
        e.push(0);
        e
    }

    /// `RawSMBIOSData` com as estruturas e a de fim de tabela.
    pub fn tabela(estruturas: &[Vec<u8>]) -> Vec<u8> {
        let mut t: Vec<u8> = estruturas.concat();
        t.extend(estrutura(127, 4, &[], &[]));
        let mut bruto = vec![0, 3, 8, 0];
        bruto.extend((t.len() as u32).to_le_bytes());
        bruto.extend(t);
        bruto
    }

    pub fn chassi(tipo: u8) -> Vec<u8> {
        estrutura(3, 0x15, &[(0x05, &[tipo])], &[])
    }

    pub fn placa(modelo: &str) -> Vec<u8> {
        estrutura(
            2,
            0x0F,
            &[(0x04, &[1]), (0x05, &[2])],
            &["Fabricante", modelo],
        )
    }

    /// Um módulo instalado; `tamanho` é o da parte formatada (a versão do
    /// SMBIOS): 0x54 não tem os campos estendidos, 0x5C tem.
    pub fn modulo(
        tamanho: u8,
        tipo: u8,
        formato: u8,
        velocidade: u32,
        configurada: u32,
        part_number: &str,
    ) -> Vec<u8> {
        let curta = |v: u32| (u16::try_from(v).unwrap_or(0xFFFF)).to_le_bytes();
        let longa = |v: u32| if v < 0xFFFF { 0 } else { v }.to_le_bytes();
        estrutura(
            17,
            tamanho,
            &[
                (0x0C, &8192u16.to_le_bytes()),
                (0x0E, &[formato]),
                (0x12, &[tipo]),
                (0x15, &curta(velocidade)),
                (0x17, &[1]),
                (0x1A, &[2]),
                (0x20, &curta(configurada)),
                (0x54, &longa(velocidade)),
                (0x58, &longa(configurada)),
            ],
            &["Fabricante", part_number],
        )
    }

    /// Soquete sem módulo: Size zero.
    pub fn soquete_vazio() -> Vec<u8> {
        estrutura(17, 0x54, &[(0x0E, &[0x09])], &[])
    }
}

#[cfg(test)]
mod testes {
    use super::exemplos::*;
    use super::*;

    const DDR4: u8 = 0x1A;
    const DDR5: u8 = 0x22;
    const DIMM: u8 = 0x09;

    fn um(estrutura: Vec<u8>) -> Modulo {
        let s = interpretar(&tabela(&[estrutura])).unwrap();
        assert_eq!(s.modulos.len(), 1);
        s.modulos.into_iter().next().unwrap()
    }

    #[test]
    fn ddr4_sem_os_campos_estendidos() {
        // SMBIOS 3.2: a estrutura acaba antes do 54h.
        let s = interpretar(&tabela(&[
            placa("PRIME B450M-A"),
            chassi(0x03),
            soquete_vazio(),
            modulo(0x54, DDR4, DIMM, 2133, 2133, "CMK16GX4M2B3200C16  "),
            modulo(0x54, DDR4, DIMM, 2133, 2133, "CMK16GX4M2B3200C16  "),
        ]))
        .unwrap();
        let esperado = Modulo {
            tipo: DDR4,
            formato: DIMM,
            velocidade: Some(2133),
            configurada: Some(2133),
            fabricante: Some("Fabricante".into()),
            part_number: Some("CMK16GX4M2B3200C16".into()),
        };
        assert_eq!(
            s,
            Smbios {
                chassi: Some(0x03),
                placa_mae: Some("PRIME B450M-A".into()),
                modulos: vec![esperado.clone(), esperado],
            }
        );
    }

    #[test]
    fn ddr5_com_e_sem_os_campos_estendidos() {
        for tamanho in [0x5C, 0x64] {
            let m = um(modulo(tamanho, DDR5, DIMM, 4800, 6000, "F5-6000J3038F16G"));
            assert_eq!((m.velocidade, m.configurada), (Some(4800), Some(6000)));
        }
        // 0xFFFF manda ler o campo estendido.
        let m = um(modulo(0x5C, DDR5, DIMM, 70_000, 66_000, "X"));
        assert_eq!((m.velocidade, m.configurada), (Some(70_000), Some(66_000)));
        // 0xFFFF sem o campo estendido: desconhecida.
        let m = um(modulo(0x54, DDR5, DIMM, 70_000, 66_000, "X"));
        assert_eq!((m.velocidade, m.configurada), (None, None));
        // Zero é desconhecida.
        let m = um(modulo(0x5C, DDR5, DIMM, 0, 0, "X"));
        assert_eq!((m.velocidade, m.configurada), (None, None));
    }

    #[test]
    fn versoes_antigas_e_textos_ausentes() {
        // SMBIOS 2.3 (1Bh): sem a velocidade configurada.
        let m = um(modulo(0x1B, DDR4, DIMM, 2400, 2400, "ABC"));
        assert_eq!((m.velocidade, m.configurada), (Some(2400), None));
        assert_eq!(m.part_number.as_deref(), Some("ABC"));
        // SMBIOS 2.1 (15h): só o tipo e o formato.
        let m = um(modulo(0x15, DDR4, DIMM, 2400, 2400, "ABC"));
        assert_eq!(
            m,
            Modulo {
                tipo: DDR4,
                formato: DIMM,
                ..Modulo::default()
            }
        );
        // Sem textos, com índice zero, com índice que não existe e com texto
        // só de espaços.
        for (indice, textos) in [
            (0, &[][..]),
            (0, &["a"][..]),
            (3, &["a"][..]),
            (1, &[][..]),
            (1, &["    "][..]),
        ] {
            let m = um(estrutura(
                17,
                0x54,
                &[(0x0C, &[0, 16]), (0x17, &[indice]), (0x1A, &[indice])],
                textos,
            ));
            assert_eq!((m.fabricante, m.part_number), (None, None), "{indice}");
        }
    }

    #[test]
    fn chassi_sem_o_bit_do_cadeado_e_so_o_primeiro() {
        let s = interpretar(&tabela(&[chassi(0x8A), chassi(0x03)])).unwrap();
        assert_eq!(s.chassi, Some(0x0A));
        assert_eq!(interpretar(&tabela(&[])), Some(Smbios::default()));
    }

    #[test]
    fn para_no_fim_da_tabela() {
        let depois = [estrutura(127, 4, &[], &[]), chassi(0x03)];
        assert_eq!(interpretar(&tabela(&depois)).unwrap().chassi, None);
    }

    #[test]
    fn tabela_estragada_nao_derruba() {
        let boa = tabela(&[
            chassi(0x03),
            modulo(0x5C, DDR5, DIMM, 4800, 6000, "F5-6000J3038F16G"),
        ]);
        // Cortada em qualquer ponto.
        for n in 0..boa.len() {
            assert_eq!(interpretar(&boa[..n]), None, "{n}");
        }
        // Cada byte trocado por valores extremos: pode ler ou não, sem pânico.
        for i in 0..boa.len() {
            for v in [0, 1, 4, 0x7F, 0xFF] {
                let mut ruim = boa.clone();
                ruim[i] = v;
                interpretar(&ruim);
            }
        }
        // Estrutura menor que o cabeçalho.
        assert_eq!(interpretar(&tabela(&[vec![1, 2, 0, 0, 0, 0]])), None);
    }

    #[test]
    #[ignore = "lê o hardware desta máquina"]
    fn le_esta_maquina() {
        let s = ler();
        println!("{s:#?}");
        println!("{:?}", s.as_ref().and_then(crate::deteccao::xmp::verificar));
    }
}
