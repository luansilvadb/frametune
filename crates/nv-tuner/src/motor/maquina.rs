//! O que o app lê da máquina para decidir o que ajustar ([`Maquina`]): jogos,
//! placa, processador, driver e tela, o SMBIOS e os acessos à energia e ao
//! boot. O registro tem o trait dele ([`super::sistema`]). Nos testes do app, a
//! máquina é falsa.

use std::cell::OnceCell;

use nvt_drs::NvApi;

use super::boot::{Boot, BootReal};
use super::driver::{DriverStore, DrsReal, estado_hags};
use super::energia::{Energia, EnergiaReal};
use super::tela::{Tela, TelaReal};
use super::varredura::{self, JogoEntrada, Varredura};
use crate::deteccao::{self, processador::Processador, smbios::Smbios};
use crate::nucleo::{BaseJogos, EstadoHags};

pub trait Maquina {
    type Driver<'a>: DriverStore
    where
        Self: 'a;
    type Tela<'a>: Tela
    where
        Self: 'a;
    type Energia: Energia;
    type Boot: Boot;

    /// Jogos instalados e abertos.
    fn varrer(&self, base: &BaseJogos) -> Varredura;
    /// Jogos ou anticheats abertos agora. Erro = lista indisponível.
    fn jogos_abertos(&self, base: &BaseJogos, jogos: &[JogoEntrada])
    -> Result<Vec<String>, String>;
    /// Abre uma sessão do driver NVIDIA.
    fn driver(&self) -> Result<Self::Driver<'_>, String>;
    /// `None` = sem NVAPI.
    fn tela(&self) -> Option<Self::Tela<'_>>;
    /// Há placa de vídeo NVIDIA? Erro = não deu para saber.
    fn placa_nvidia(&self) -> Result<bool, String>;
    /// HAGS deste boot no PC sem placa NVIDIA (com ela, vem do driver:
    /// [`DriverStore::hags`]).
    fn hags_sem_nvidia(&self) -> EstadoHags;
    /// `None` = não deu para saber.
    fn processador(&self) -> Option<Processador>;
    /// Chassi, placa-mãe e memória pelo SMBIOS; `None` = não deu para saber.
    fn smbios(&self) -> Option<Smbios>;
    fn energia(&self) -> Self::Energia;
    fn boot(&self) -> Self::Boot;
}

/// [`Maquina`] real. Uma por operação do app: a NVAPI é carregada na primeira
/// vez que é preciso e fechada no fim.
#[derive(Default)]
pub struct MaquinaReal {
    api: OnceCell<Result<NvApi, String>>,
}

impl MaquinaReal {
    fn api(&self) -> Result<&NvApi, String> {
        self.api
            .get_or_init(|| NvApi::load().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl Maquina for MaquinaReal {
    type Driver<'a> = DrsReal<'a>;
    type Tela<'a> = TelaReal<'a>;
    type Energia = EnergiaReal;
    type Boot = BootReal;

    fn varrer(&self, base: &BaseJogos) -> Varredura {
        varredura::varrer(base)
    }

    fn jogos_abertos(
        &self,
        base: &BaseJogos,
        jogos: &[JogoEntrada],
    ) -> Result<Vec<String>, String> {
        varredura::jogos_abertos(base, jogos)
    }

    fn driver(&self) -> Result<DrsReal<'_>, String> {
        DrsReal::abrir(self.api()?).map_err(|e| e.to_string())
    }

    fn tela(&self) -> Option<TelaReal<'_>> {
        self.api().ok().map(TelaReal::new)
    }

    fn placa_nvidia(&self) -> Result<bool, String> {
        deteccao::placas::nvidia_presente()
    }

    fn hags_sem_nvidia(&self) -> EstadoHags {
        estado_hags(deteccao::hags::ler_sem_nvidia())
    }

    fn processador(&self) -> Option<Processador> {
        deteccao::processador::ler()
    }

    fn smbios(&self) -> Option<Smbios> {
        deteccao::smbios::ler()
    }

    fn energia(&self) -> EnergiaReal {
        EnergiaReal
    }

    fn boot(&self) -> BootReal {
        BootReal
    }
}
