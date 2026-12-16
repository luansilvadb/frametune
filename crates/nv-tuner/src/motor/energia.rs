//! Planos de energia do Windows ([`Energia`]), pela API do sistema (powrprof):
//! o app não grava os planos direto no registro. Só os índices de [`Indice`]
//! são lidos e gravados.

use std::fmt;

use serde::{Deserialize, Serialize};

/// GUID de um plano, subgrupo ou índice de energia.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Guid(pub u128);

/// Plano Equilibrado, o padrão do Windows (`SCHEME_BALANCED`).
pub const EQUILIBRADO: Guid = Guid(0x381b4222_f694_41f0_9685_ff5bb260df2e);
/// Plano Alto desempenho (`SCHEME_MIN`).
pub const ALTO_DESEMPENHO: Guid = Guid(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
/// Plano Economia de energia (`SCHEME_MAX`).
pub const ECONOMIA: Guid = Guid(0xa1841308_3541_4fab_bc81_f71556f20b4a);

/// Subgrupo do processador (`SUB_PROCESSOR`).
const SUB_PROCESSADOR: Guid = Guid(0x54533251_82be_4824_96c1_47b60b740d00);

impl fmt::Display for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (v >> 96) as u32,
            (v >> 80) as u16,
            (v >> 64) as u16,
            (v >> 48) as u16,
            v & 0xffff_ffff_ffff
        )
    }
}

impl fmt::Debug for Guid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl TryFrom<String> for Guid {
    type Error = String;

    fn try_from(s: String) -> Result<Self, String> {
        let partes: Vec<&str> = s.split('-').collect();
        let hex = partes.concat();
        if partes.iter().map(|p| p.len()).ne([8, 4, 4, 4, 12])
            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(format!("GUID inválido: {s}"));
        }
        u128::from_str_radix(&hex, 16)
            .map(Guid)
            .map_err(|e| format!("GUID inválido: {s}: {e}"))
    }
}

impl From<Guid> for String {
    fn from(g: Guid) -> Self {
        g.to_string()
    }
}

/// Índices do processador que o app lê e grava.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indice {
    /// `IDLEDISABLE`: 1 desliga os estados ociosos da CPU.
    CpuOciosoDesligado,
    /// `CPMINCORES`: % mínima de núcleos sem estacionar; 100 desliga o
    /// estacionamento.
    MinimoDeNucleos,
}

impl Indice {
    pub const fn guid(self) -> Guid {
        match self {
            Self::CpuOciosoDesligado => Guid(0x5d76a2ca_e8c0_402f_a133_2158492d58ad),
            Self::MinimoDeNucleos => Guid(0x0cc5b647_c1df_4637_891a_dec35c318583),
        }
    }

    /// Nome no `powercfg`.
    pub const fn nome(self) -> &'static str {
        match self {
            Self::CpuOciosoDesligado => "IDLEDISABLE",
            Self::MinimoDeNucleos => "CPMINCORES",
        }
    }
}

/// Cada índice tem um valor para a tomada (AC) e outro para a bateria (DC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fonte {
    Tomada,
    Bateria,
}

impl Fonte {
    pub const TODAS: [Self; 2] = [Self::Tomada, Self::Bateria];

    pub const fn nome(self) -> &'static str {
        match self {
            Self::Tomada => "tomada",
            Self::Bateria => "bateria",
        }
    }
}

/// Acesso aos planos de energia.
pub trait Energia {
    fn plano_ativo(&self) -> Result<Guid, String>;
    fn plano_existe(&self, plano: Guid) -> bool;
    /// Valor do índice no plano (o gravado nele ou o padrão).
    fn ler(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Result<u32, String>;
    /// Padrão do Windows para o índice num plano desse tipo; `None` = o
    /// Windows não diz.
    fn padrao(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Option<u32>;
    fn gravar(
        &mut self,
        plano: Guid,
        indice: Indice,
        fonte: Fonte,
        valor: u32,
    ) -> Result<(), String>;
    /// Ativa o plano; no já ativo, faz os índices gravados valerem.
    fn ativar(&mut self, plano: Guid) -> Result<(), String>;
}

/// [`Energia`] real, sobre a powrprof.
pub struct EnergiaReal;

mod real {
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
    use windows_sys::Win32::System::Power::{
        PowerGetActiveScheme, PowerReadACDefaultIndex, PowerReadACValueIndex,
        PowerReadDCDefaultIndex, PowerReadDCValueIndex, PowerSetActiveScheme,
        PowerWriteACValueIndex, PowerWriteDCValueIndex,
    };
    use windows_sys::core::GUID;

    use super::*;

    /// Subgrupo "nenhum" (`SUB_NONE`), onde fica o tipo do plano.
    const SEM_SUBGRUPO: Guid = Guid(0xfea3413e_7e05_4911_9a71_700331f1c294);
    /// Tipo do plano (`PERSONALITY`): 0 economia, 1 alto desempenho, 2
    /// equilibrado. É o tipo que tem padrões, e um plano criado pelo usuário
    /// herda o do plano de que foi copiado.
    const TIPO: Guid = Guid(0x245d8541_3943_4422_b025_13a784f679b7);

    fn win(g: Guid) -> GUID {
        GUID::from_u128(g.0)
    }

    fn conferir(codigo: u32, o_que: &str) -> Result<(), String> {
        if codigo == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("{o_que}: erro {codigo} da API de energia"))
        }
    }

    fn ler_indice(plano: Guid, sub: Guid, indice: Guid, fonte: Fonte) -> Result<u32, String> {
        let (p, s, i) = (win(plano), win(sub), win(indice));
        let mut v = 0;
        // SAFETY: raiz nula é a aceita pela API; os GUIDs e `v` vivem até o
        // fim da chamada.
        let codigo = unsafe {
            match fonte {
                Fonte::Tomada => PowerReadACValueIndex(std::ptr::null_mut(), &p, &s, &i, &mut v),
                Fonte::Bateria => PowerReadDCValueIndex(std::ptr::null_mut(), &p, &s, &i, &mut v),
            }
        };
        conferir(codigo, "ler o plano de energia")?;
        Ok(v)
    }

    impl Energia for EnergiaReal {
        fn plano_ativo(&self) -> Result<Guid, String> {
            let mut p: *mut GUID = std::ptr::null_mut();
            // SAFETY: em caso de sucesso `p` aponta para um GUID alocado pelo
            // sistema, lido e liberado logo abaixo com `LocalFree`.
            let codigo = unsafe { PowerGetActiveScheme(std::ptr::null_mut(), &mut p) };
            conferir(codigo, "plano de energia ativo")?;
            if p.is_null() {
                return Err("plano de energia ativo: resposta vazia".into());
            }
            // SAFETY: `p` não é nulo e veio de `PowerGetActiveScheme`; é
            // liberado uma vez.
            let g = unsafe {
                let g = *p;
                LocalFree(p.cast());
                g
            };
            Ok(Guid(
                (u128::from(g.data1) << 96)
                    | (u128::from(g.data2) << 80)
                    | (u128::from(g.data3) << 64)
                    | u128::from(u64::from_be_bytes(g.data4)),
            ))
        }

        fn plano_existe(&self, plano: Guid) -> bool {
            ler_indice(plano, SEM_SUBGRUPO, TIPO, Fonte::Tomada).is_ok()
        }

        fn ler(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Result<u32, String> {
            ler_indice(plano, SUB_PROCESSADOR, indice.guid(), fonte)
        }

        fn padrao(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Option<u32> {
            let tipo = match ler_indice(plano, SEM_SUBGRUPO, TIPO, Fonte::Tomada).ok()? {
                0 => ECONOMIA,
                1 => ALTO_DESEMPENHO,
                2 => EQUILIBRADO,
                _ => return None,
            };
            let (p, s, i) = (win(tipo), win(SUB_PROCESSADOR), win(indice.guid()));
            let mut v = 0;
            // SAFETY: como em `ler_indice`.
            let codigo = unsafe {
                match fonte {
                    Fonte::Tomada => {
                        PowerReadACDefaultIndex(std::ptr::null_mut(), &p, &s, &i, &mut v)
                    }
                    Fonte::Bateria => {
                        PowerReadDCDefaultIndex(std::ptr::null_mut(), &p, &s, &i, &mut v)
                    }
                }
            };
            (codigo == ERROR_SUCCESS).then_some(v)
        }

        fn gravar(
            &mut self,
            plano: Guid,
            indice: Indice,
            fonte: Fonte,
            valor: u32,
        ) -> Result<(), String> {
            let (p, s, i) = (win(plano), win(SUB_PROCESSADOR), win(indice.guid()));
            // SAFETY: raiz nula é a aceita pela API; os GUIDs vivem até o fim
            // da chamada.
            let codigo = unsafe {
                match fonte {
                    Fonte::Tomada => {
                        PowerWriteACValueIndex(std::ptr::null_mut(), &p, &s, &i, valor)
                    }
                    Fonte::Bateria => {
                        PowerWriteDCValueIndex(std::ptr::null_mut(), &p, &s, &i, valor)
                    }
                }
            };
            conferir(codigo, "gravar no plano de energia")
        }

        fn ativar(&mut self, plano: Guid) -> Result<(), String> {
            let p = win(plano);
            // SAFETY: como em `gravar`.
            let codigo = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), &p) };
            conferir(codigo, "ativar o plano de energia")
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guid_ida_e_volta() {
        let texto = "381b4222-f694-41f0-9685-ff5bb260df2e";
        assert_eq!(EQUILIBRADO.to_string(), texto);
        assert_eq!(Guid::try_from(texto.to_owned()), Ok(EQUILIBRADO));
        for ruim in ["", "381b4222", "381b4222-f694-41f0-9685-ff5bb260df2g"] {
            assert!(Guid::try_from(ruim.to_owned()).is_err(), "{ruim}");
        }
    }

    #[test]
    #[ignore = "lê os planos de energia desta máquina"]
    fn le_esta_maquina() {
        let e = EnergiaReal;
        let ativo = e.plano_ativo().unwrap();
        println!(
            "ativo: {ativo}; equilibrado existe: {}",
            e.plano_existe(EQUILIBRADO)
        );
        assert!(e.plano_existe(ativo));
        assert!(!e.plano_existe(Guid(1)));
        for plano in [ativo, EQUILIBRADO] {
            for i in [Indice::CpuOciosoDesligado, Indice::MinimoDeNucleos] {
                for f in Fonte::TODAS {
                    println!(
                        "{plano} {} {}: {:?}, padrão {:?}",
                        i.nome(),
                        f.nome(),
                        e.ler(plano, i, f),
                        e.padrao(plano, i, f)
                    );
                }
            }
        }
    }
}
