//! Fatos congelados: o motor recebe um [`DriverStore`] que delega tudo ao
//! driver real, mas devolve em [`DriverStore::exibicao`] a leitura do início.
//! Assim a própria base (ex.: G-SYNC desligado por `sync-desligado`) não muda
//! um fato no meio da execução e o plano não oscila.
//!
//! O HAGS fica desconhecido de propósito: ele só muda ao reiniciar, então a
//! regra que o liga não entra na base do kit. O HAGS de cada medição é o que
//! o PC já tem, ou o que o `nvt-medir reinicio` gravou.

use nv_tuner::motor::DriverStore;
use nv_tuner::motor::driver::PerfilEncontrado;
use nv_tuner::nucleo::EstadoHags;
use nvt_drs::{DriverVersion, GpuInfo, InfoExibicao, ProfileRef, Result, Setting, SettingValue};
use serde::{Deserialize, Serialize};

/// [`DriverStore`] com a exibição (refresh e VRR) lida uma vez.
pub struct DrsCongelado<S> {
    interno: S,
    exibicao: InfoExibicao,
}

impl<S: DriverStore> DrsCongelado<S> {
    /// Lê a exibição agora e a congela.
    pub fn congelar(interno: S) -> Self {
        let exibicao = interno.exibicao();
        Self { interno, exibicao }
    }

    /// Com a exibição já lida (no início da execução).
    pub fn com_exibicao(interno: S, exibicao: InfoExibicao) -> Self {
        Self { interno, exibicao }
    }

    /// A exibição congelada.
    pub fn exibicao_congelada(&self) -> InfoExibicao {
        self.exibicao
    }

    /// O driver por baixo.
    pub fn interno(&self) -> &S {
        &self.interno
    }
}

impl<S: DriverStore> DriverStore for DrsCongelado<S> {
    fn versao_driver(&self) -> Result<DriverVersion> {
        self.interno.versao_driver()
    }

    fn gpus(&self) -> Result<Vec<GpuInfo>> {
        self.interno.gpus()
    }

    fn perfil_do_exe(&self, exe: &str) -> Result<Option<PerfilEncontrado>> {
        self.interno.perfil_do_exe(exe)
    }

    fn perfil_existe(&self, nome: &str) -> Result<bool> {
        self.interno.perfil_existe(nome)
    }

    fn nome_canonico(&self, nome: &str) -> Result<Option<String>> {
        self.interno.nome_canonico(nome)
    }

    fn criar_perfil(&mut self, nome: &str) -> Result<()> {
        self.interno.criar_perfil(nome)
    }

    fn criar_aplicacao(&mut self, perfil: &str, exe: &str) -> Result<()> {
        self.interno.criar_aplicacao(perfil, exe)
    }

    fn ler_setting(&self, perfil: &ProfileRef, id: u32) -> Result<Option<Setting>> {
        self.interno.ler_setting(perfil, id)
    }

    fn gravar_setting(&mut self, perfil: &ProfileRef, id: u32, valor: &SettingValue) -> Result<()> {
        self.interno.gravar_setting(perfil, id, valor)
    }

    fn remover_setting(
        &mut self,
        perfil: &ProfileRef,
        id: u32,
        predefinido_valido: bool,
    ) -> Result<()> {
        self.interno.remover_setting(perfil, id, predefinido_valido)
    }

    fn salvar(&mut self) -> Result<()> {
        self.interno.salvar()
    }

    fn recarregar(&mut self) -> Result<()> {
        self.interno.recarregar()
    }

    fn exibicao(&self) -> InfoExibicao {
        self.exibicao
    }

    fn hags(&self) -> EstadoHags {
        EstadoHags::Desconhecido
    }
}

/// [`InfoExibicao`] gravável (vai para `ambiente.json`, para um processo
/// seguinte retomar com os mesmos fatos).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExibicaoGravada {
    pub display_id: Option<u32>,
    pub refresh_mhz: Option<u32>,
    pub vrr_possivel: Option<bool>,
    pub vrr_ativo: Option<bool>,
}

impl From<InfoExibicao> for ExibicaoGravada {
    fn from(e: InfoExibicao) -> Self {
        Self {
            display_id: e.display_id,
            refresh_mhz: e.refresh_mhz,
            vrr_possivel: e.vrr_possivel,
            vrr_ativo: e.vrr_ativo,
        }
    }
}

impl From<ExibicaoGravada> for InfoExibicao {
    fn from(e: ExibicaoGravada) -> Self {
        Self {
            display_id: e.display_id,
            refresh_mhz: e.refresh_mhz,
            vrr_possivel: e.vrr_possivel,
            vrr_ativo: e.vrr_ativo,
        }
    }
}

#[cfg(test)]
pub(crate) mod falso {
    //! DRS em memória para os testes (o `DriverFalso` do `nv_tuner` só existe
    //! nos testes dele).

    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use nv_tuner::motor::DriverStore;
    use nv_tuner::motor::driver::PerfilEncontrado;
    use nv_tuner::nucleo::EstadoHags;
    use nvt_drs::{
        ArchInfo, DriverVersion, Error, GpuInfo, InfoExibicao, ProfileRef, Result, Setting,
        SettingLocation, SettingValue, Status,
    };

    #[derive(Debug, Clone, Default)]
    pub struct Perfil {
        pub nome: String,
        pub apps: Vec<String>,
        pub settings: BTreeMap<u32, SettingValue>,
    }

    /// Driver em memória: base, perfis nomeados com apps, herança do base.
    #[derive(Debug, Clone, Default)]
    pub struct DrsFalso {
        pub base: BTreeMap<u32, SettingValue>,
        pub perfis: Vec<Perfil>,
        /// Refresh em mHz devolvido por `exibicao()`; compartilhado com o teste.
        pub refresh: Rc<Cell<u32>>,
        pub salvos: usize,
        pub recargas: usize,
    }

    fn nao_encontrado(n: &str) -> Error {
        Error::Nvapi {
            function: "NvAPI_DRS_FindProfileByName",
            status: Status::ProfileNotFound,
            message: format!("perfil “{n}” não encontrado"),
        }
    }

    impl DrsFalso {
        pub fn com_perfil(nome: &str, apps: &[&str]) -> Self {
            Self {
                perfis: vec![Perfil {
                    nome: nome.into(),
                    apps: apps.iter().map(|a| (*a).to_owned()).collect(),
                    settings: BTreeMap::new(),
                }],
                ..Self::default()
            }
        }

        fn mapa(&self, r: &ProfileRef) -> Result<&BTreeMap<u32, SettingValue>> {
            match r {
                ProfileRef::Base => Ok(&self.base),
                ProfileRef::Named(n) => self
                    .perfis
                    .iter()
                    .find(|p| p.nome.eq_ignore_ascii_case(n))
                    .map(|p| &p.settings)
                    .ok_or_else(|| nao_encontrado(n)),
            }
        }

        fn mapa_mut(&mut self, r: &ProfileRef) -> Result<&mut BTreeMap<u32, SettingValue>> {
            match r {
                ProfileRef::Base => Ok(&mut self.base),
                ProfileRef::Named(n) => self
                    .perfis
                    .iter_mut()
                    .find(|p| p.nome.eq_ignore_ascii_case(n))
                    .map(|p| &mut p.settings)
                    .ok_or_else(|| nao_encontrado(n)),
            }
        }

        pub fn valor(&self, r: &ProfileRef, id: u32) -> Option<u32> {
            self.mapa(r).ok()?.get(&id)?.as_u32()
        }
    }

    impl DriverStore for DrsFalso {
        fn versao_driver(&self) -> Result<DriverVersion> {
            Ok(DriverVersion {
                raw: 62140,
                branch: "r620".into(),
            })
        }

        fn gpus(&self) -> Result<Vec<GpuInfo>> {
            Ok(vec![GpuInfo {
                index: 0,
                name: "NVIDIA GeForce RTX 2060 SUPER".into(),
                arch: Some(ArchInfo {
                    architecture: 0x160,
                    implementation: 0x06,
                    revision: 0xA1,
                }),
                vram_kib: Some(8 * 1024 * 1024),
            }])
        }

        fn perfil_do_exe(&self, exe: &str) -> Result<Option<PerfilEncontrado>> {
            Ok(self
                .perfis
                .iter()
                .find(|p| p.apps.iter().any(|a| a.eq_ignore_ascii_case(exe)))
                .map(|p| PerfilEncontrado {
                    nome: p.nome.clone(),
                    predefinido: false,
                }))
        }

        fn perfil_existe(&self, nome: &str) -> Result<bool> {
            Ok(self
                .perfis
                .iter()
                .any(|p| p.nome.eq_ignore_ascii_case(nome)))
        }

        fn criar_perfil(&mut self, nome: &str) -> Result<()> {
            self.perfis.push(Perfil {
                nome: nome.into(),
                ..Perfil::default()
            });
            Ok(())
        }

        fn criar_aplicacao(&mut self, perfil: &str, exe: &str) -> Result<()> {
            let p = self
                .perfis
                .iter_mut()
                .find(|p| p.nome.eq_ignore_ascii_case(perfil))
                .ok_or_else(|| nao_encontrado(perfil))?;
            p.apps.push(exe.into());
            Ok(())
        }

        fn ler_setting(&self, perfil: &ProfileRef, id: u32) -> Result<Option<Setting>> {
            let setting = |v: &SettingValue, location| Setting {
                id,
                name: String::new(),
                location,
                is_current_predefined: false,
                predefined: None,
                value: v.clone(),
            };
            if let Some(v) = self.mapa(perfil)?.get(&id) {
                return Ok(Some(setting(v, SettingLocation::Current)));
            }
            if matches!(perfil, ProfileRef::Named(_)) {
                if let Some(v) = self.base.get(&id) {
                    return Ok(Some(setting(v, SettingLocation::Global)));
                }
            }
            Ok(None)
        }

        fn gravar_setting(
            &mut self,
            perfil: &ProfileRef,
            id: u32,
            valor: &SettingValue,
        ) -> Result<()> {
            self.mapa_mut(perfil)?.insert(id, valor.clone());
            Ok(())
        }

        fn remover_setting(&mut self, perfil: &ProfileRef, id: u32, _: bool) -> Result<()> {
            self.mapa_mut(perfil)?.remove(&id);
            Ok(())
        }

        fn salvar(&mut self) -> Result<()> {
            self.salvos += 1;
            Ok(())
        }

        fn recarregar(&mut self) -> Result<()> {
            self.recargas += 1;
            Ok(())
        }

        fn exibicao(&self) -> InfoExibicao {
            InfoExibicao {
                display_id: Some(1),
                refresh_mhz: Some(self.refresh.get()),
                vrr_possivel: Some(true),
                vrr_ativo: Some(self.refresh.get() >= 200_000),
            }
        }

        fn hags(&self) -> EstadoHags {
            EstadoHags::Desligado
        }
    }
}

#[cfg(test)]
mod testes {
    use nv_tuner::motor::DriverStore;
    use nvt_drs::{InfoExibicao, ProfileRef, SettingValue};

    use super::falso::DrsFalso;
    use super::*;

    #[test]
    fn exibicao_fica_a_do_inicio() {
        let interno = DrsFalso::default();
        interno.refresh.set(240_000);
        let refresh = interno.refresh.clone();
        let mut d = DrsCongelado::congelar(interno);
        let inicio = d.exibicao();
        assert_eq!(inicio.refresh_mhz, Some(240_000));

        // A interna muda (ex.: a base desligou o G-SYNC); a congelada não.
        refresh.set(60_000);
        assert_eq!(d.interno().exibicao().refresh_mhz, Some(60_000));
        assert_eq!(d.exibicao(), inicio);
        assert_eq!(d.exibicao_congelada(), inicio);

        // Leituras e gravações são delegadas.
        d.gravar_setting(&ProfileRef::Base, 7, &SettingValue::Dword(3))
            .unwrap();
        assert_eq!(d.interno().valor(&ProfileRef::Base, 7), Some(3));
        assert_eq!(
            d.ler_setting(&ProfileRef::Base, 7)
                .unwrap()
                .and_then(|s| s.value.as_u32()),
            Some(3)
        );
        d.remover_setting(&ProfileRef::Base, 7, false).unwrap();
        assert!(d.ler_setting(&ProfileRef::Base, 7).unwrap().is_none());
        d.criar_perfil("P").unwrap();
        d.criar_aplicacao("P", "a.exe").unwrap();
        assert!(d.perfil_existe("p").unwrap());
        assert_eq!(
            d.perfil_do_exe("A.EXE").unwrap().map(|p| p.nome),
            Some("P".into())
        );
        assert_eq!(d.nome_canonico("P").unwrap(), Some("P".into()));
        d.salvar().unwrap();
        d.recarregar().unwrap();
        assert_eq!((d.interno().salvos, d.interno().recargas), (1, 1));
        assert_eq!(d.versao_driver().unwrap().raw, 62140);
        assert_eq!(d.gpus().unwrap().len(), 1);

        // Com a exibição dada.
        let dada = InfoExibicao {
            refresh_mhz: Some(144_000),
            ..InfoExibicao::default()
        };
        assert_eq!(
            DrsCongelado::com_exibicao(DrsFalso::default(), dada).exibicao(),
            dada
        );
    }

    #[test]
    fn exibicao_gravada_ida_e_volta() {
        let e = InfoExibicao {
            display_id: Some(9),
            refresh_mhz: Some(239_760),
            vrr_possivel: Some(true),
            vrr_ativo: Some(false),
        };
        let json = serde_json::to_string(&ExibicaoGravada::from(e)).unwrap();
        let volta: ExibicaoGravada = serde_json::from_str(&json).unwrap();
        assert_eq!(InfoExibicao::from(volta), e);
    }
}
