//! Tela: taxa de atualização máxima e saída em faixa completa (Full) no
//! monitor principal, quando ele está na GPU NVIDIA.
//!
//! É o que o guia de pós-instalação do AtlasOS manda fazer à mão no Painel
//! NVIDIA ("Alterar resolução": maior taxa de atualização e "Faixa dinâmica
//! de saída: Completa").
//!
//! - **Taxa de atualização:** o maior Hz que o monitor anuncia para a
//!   resolução e a profundidade de cor atuais (lista de modos do Windows,
//!   montada a partir do EDID), testado antes de gravar (`CDS_TEST`). A NVAPI
//!   não serve para isso: `NvAPI_DISP_SetDisplayConfig` aceita qualquer
//!   valor, até um que o monitor não suporta.
//! - **Faixa dinâmica:** `NvAPI_Disp_ColorControl`, só com saída em RGB.
//!   Em YCbCr a faixa limitada é a esperada, e o app não mexe.
//!
//! Só funciona na sessão do usuário (a janela). Na tarefa do logon, que roda
//! como SYSTEM, a leitura volta `None` e nada é feito: o Windows e o driver
//! já guardam os dois ajustes de forma persistente.
//!
//! O valor original vai para o [`Estado`] antes de qualquer gravação, e o
//! **Desfazer tudo** volta os dois.

use nvt_drs::FaixaDinamica;
use serde::{Deserialize, Serialize};

use super::Resultado;
use super::estado::Estado;

/// O que o app lê da tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeituraTela {
    /// `displayId` NVAPI do monitor principal.
    pub display_id: u32,
    /// Taxa atual, em Hz inteiros (como a lista de modos do Windows).
    pub refresh_hz: u32,
    /// Maior taxa que o monitor anuncia na resolução e profundidade atuais.
    pub refresh_max_hz: u32,
    /// Saída em RGB (não YCbCr).
    pub rgb: bool,
    /// Faixa dinâmica atual; `None` = desconhecida.
    pub faixa: Option<FaixaDinamica>,
}

/// Uma mudança na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AjusteTela {
    Refresh {
        de: u32,
        para: u32,
    },
    Faixa {
        de: Option<FaixaDinamica>,
        para: FaixaDinamica,
    },
}

impl AjusteTela {
    /// Texto curto para a tela e para o log.
    pub fn descricao(&self) -> String {
        match self {
            Self::Refresh { de, para } => format!("taxa de atualização de {de} Hz para {para} Hz"),
            Self::Faixa { .. } => "saída de cor em faixa completa (Full)".into(),
        }
    }
}

/// Valores da tela antes do app, para o Desfazer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OriginalTela {
    /// Monitor em que o app gravou.
    pub display_id: u32,
    /// Taxa antes do app; `None` = o app não mudou a taxa.
    pub refresh_hz: Option<u32>,
    /// Faixa antes do app; `None` = o app não mudou a faixa.
    pub faixa: Option<FaixaDinamica>,
}

/// Acesso à tela. Implementado por [`TelaReal`] e, nos testes, por um falso.
pub trait Tela {
    /// Estado da tela; `None` = sem monitor principal na NVIDIA ou fora da
    /// sessão do usuário.
    fn ler(&self) -> Option<LeituraTela>;
    /// Troca a taxa do monitor principal, mantendo a resolução.
    fn gravar_refresh(&mut self, hz: u32) -> Result<(), String>;
    /// Troca a faixa dinâmica da saída do monitor `display_id`.
    fn gravar_faixa(&mut self, display_id: u32, faixa: FaixaDinamica) -> Result<(), String>;
}

/// O que precisa mudar para a tela ficar como o plano.
pub fn planejar(l: &LeituraTela) -> Vec<AjusteTela> {
    let mut v = Vec::new();
    if l.refresh_max_hz > l.refresh_hz {
        v.push(AjusteTela::Refresh {
            de: l.refresh_hz,
            para: l.refresh_max_hz,
        });
    }
    if l.rgb && l.faixa != Some(FaixaDinamica::Completa) {
        v.push(AjusteTela::Faixa {
            de: l.faixa,
            para: FaixaDinamica::Completa,
        });
    }
    v
}

/// Grava o plano da tela e confere relendo. Desligado, não faz nada.
///
/// `persistir` é chamado com os originais já registrados **antes** de
/// qualquer gravação, e de novo no fim.
pub fn aplicar<T: Tela>(
    tela: &mut T,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    if !estado.ligado {
        return Ok(r);
    }
    let Some(l) = tela.ler() else {
        return Ok(r);
    };
    let ajustes = planejar(&l);
    if ajustes.is_empty() {
        return Ok(r);
    }
    // 1. Originais, antes de mexer. Um original de outro monitor é trocado:
    // ele não tem como voltar neste.
    let orig = estado.tela.get_or_insert_with(|| OriginalTela {
        display_id: l.display_id,
        ..OriginalTela::default()
    });
    if orig.display_id != l.display_id {
        *orig = OriginalTela {
            display_id: l.display_id,
            ..OriginalTela::default()
        };
    }
    for a in &ajustes {
        match *a {
            AjusteTela::Refresh { de, .. } => {
                orig.refresh_hz.get_or_insert(de);
            }
            AjusteTela::Faixa { de: Some(de), .. } => {
                orig.faixa.get_or_insert(de);
            }
            // Faixa desconhecida: o Desfazer volta para a escolha do driver.
            AjusteTela::Faixa { de: None, .. } => {
                orig.faixa.get_or_insert(FaixaDinamica::Automatica);
            }
        }
    }
    persistir(estado)?;
    // 2. Gravações.
    for a in &ajustes {
        let feito = match *a {
            AjusteTela::Refresh { para, .. } => tela.gravar_refresh(para),
            AjusteTela::Faixa { para, .. } => tela.gravar_faixa(l.display_id, para),
        };
        if let Err(e) = feito {
            r.falhas.push(format!("{}: {e}", a.descricao()));
        }
    }
    // 3. Confere relendo.
    let depois = tela.ler();
    for a in &ajustes {
        let ok = match (*a, depois) {
            (AjusteTela::Refresh { para, .. }, Some(d)) => d.refresh_hz == para,
            (AjusteTela::Faixa { para, .. }, Some(d)) => d.faixa == Some(para),
            (_, None) => false,
        };
        if ok {
            r.confirmadas += 1;
        } else if !r.falhas.iter().any(|f| f.starts_with(&a.descricao())) {
            r.falhas
                .push(format!("{}: não confirmado na releitura", a.descricao()));
        }
    }
    persistir(estado)?;
    Ok(r)
}

/// Desfazer da tela: volta a taxa e a faixa originais. O que não voltou
/// continua registrado, para uma nova tentativa.
pub fn desfazer<T: Tela>(
    tela: &mut T,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    let Some(orig) = estado.tela.clone() else {
        return Ok(r);
    };
    let Some(l) = tela.ler() else {
        r.falhas
            .push("tela: monitor principal não encontrado na NVIDIA".into());
        return Ok(r);
    };
    if l.display_id != orig.display_id {
        // Outro monitor: os valores guardados não valem para ele.
        estado.tela = None;
        persistir(estado)?;
        return Ok(r);
    }
    let mut resto = orig.clone();
    if let Some(hz) = orig.refresh_hz {
        if l.refresh_hz == hz {
            resto.refresh_hz = None;
        } else {
            match tela.gravar_refresh(hz) {
                Ok(()) if tela.ler().is_some_and(|d| d.refresh_hz == hz) => {
                    r.confirmadas += 1;
                    resto.refresh_hz = None;
                }
                Ok(()) => r
                    .falhas
                    .push(format!("taxa de atualização não voltou a {hz} Hz")),
                Err(e) => r.falhas.push(format!("voltar a taxa para {hz} Hz: {e}")),
            }
        }
    }
    if let Some(f) = orig.faixa {
        if l.faixa == Some(f) {
            resto.faixa = None;
        } else {
            match tela.gravar_faixa(l.display_id, f) {
                Ok(()) => {
                    // A escolha do driver pode ler como qualquer faixa.
                    if f == FaixaDinamica::Automatica
                        || tela.ler().is_some_and(|d| d.faixa == Some(f))
                    {
                        r.confirmadas += 1;
                        resto.faixa = None;
                    } else {
                        r.falhas
                            .push("faixa dinâmica não voltou ao original".into());
                    }
                }
                Err(e) => r.falhas.push(format!("voltar a faixa dinâmica: {e}")),
            }
        }
    }
    estado.tela = (resto.refresh_hz.is_some() || resto.faixa.is_some()).then_some(resto);
    persistir(estado)?;
    Ok(r)
}

/// [`Tela`] real: NVAPI para o monitor e a cor, lista de modos do Windows para
/// a taxa de atualização.
pub struct TelaReal<'a> {
    api: &'a nvt_drs::NvApi,
}

impl<'a> TelaReal<'a> {
    pub fn new(api: &'a nvt_drs::NvApi) -> Self {
        Self { api }
    }
}

impl Tela for TelaReal<'_> {
    fn ler(&self) -> Option<LeituraTela> {
        let info = nvt_drs::ler_exibicao_principal(self.api);
        let display_id = info.display_id?;
        let (atual, max) = modos::taxa_atual_e_maxima()?;
        let cor = self.api.ler_cor(display_id).ok();
        Some(LeituraTela {
            display_id,
            refresh_hz: atual,
            refresh_max_hz: max,
            rgb: cor.is_some_and(|c| c.rgb),
            faixa: cor.and_then(|c| c.faixa),
        })
    }

    fn gravar_refresh(&mut self, hz: u32) -> Result<(), String> {
        modos::trocar_taxa(hz)
    }

    fn gravar_faixa(&mut self, display_id: u32, faixa: FaixaDinamica) -> Result<(), String> {
        self.api
            .definir_faixa(display_id, faixa)
            .map_err(|e| e.to_string())
    }
}

/// Lista de modos do monitor principal (APIs de vídeo do Windows).
mod modos {
    use windows_sys::Win32::Graphics::Gdi::{
        CDS_TEST, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
        DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DM_INTERLACED, ENUM_CURRENT_SETTINGS,
        EnumDisplayDevicesW, EnumDisplaySettingsW,
    };

    /// Limite de modos lidos (proteção contra uma lista sem fim).
    const MAX_MODOS: u32 = 4096;

    fn devmode() -> DEVMODEW {
        DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        }
    }

    /// Nome do dispositivo de vídeo primário (`\\.\DISPLAYn`), terminado em zero.
    fn primario() -> Option<[u16; 32]> {
        for i in 0..64 {
            let mut d = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            // SAFETY: estrutura com `cb` preenchido; dispositivo nulo = adaptadores.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) } == 0 {
                return None;
            }
            if d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
                return Some(d.DeviceName);
            }
        }
        None
    }

    fn atual(nome: &[u16; 32]) -> Option<DEVMODEW> {
        let mut m = devmode();
        // SAFETY: nome terminado em zero (vem do Windows); `dmSize` preenchido.
        (unsafe { EnumDisplaySettingsW(nome.as_ptr(), ENUM_CURRENT_SETTINGS, &mut m) } != 0)
            .then_some(m)
    }

    fn interlaced(m: &DEVMODEW) -> bool {
        // SAFETY: para monitores o campo da união é `dmDisplayFlags`.
        unsafe { m.Anonymous2.dmDisplayFlags & DM_INTERLACED != 0 }
    }

    /// Modos na mesma resolução e profundidade do atual, sem entrelaçados.
    fn mesmos_pixels(nome: &[u16; 32], ref_: &DEVMODEW) -> Vec<DEVMODEW> {
        let mut v = Vec::new();
        for i in 0..MAX_MODOS {
            let mut m = devmode();
            // SAFETY: idem a `atual`.
            if unsafe { EnumDisplaySettingsW(nome.as_ptr(), i, &mut m) } == 0 {
                break;
            }
            if m.dmPelsWidth == ref_.dmPelsWidth
                && m.dmPelsHeight == ref_.dmPelsHeight
                && m.dmBitsPerPel == ref_.dmBitsPerPel
                && !interlaced(&m)
                && m.dmDisplayFrequency > 1
            {
                v.push(m);
            }
        }
        v
    }

    /// Taxa atual e a maior anunciada para a resolução atual, em Hz.
    pub fn taxa_atual_e_maxima() -> Option<(u32, u32)> {
        let nome = primario()?;
        let a = atual(&nome)?;
        let max = mesmos_pixels(&nome, &a)
            .iter()
            .map(|m| m.dmDisplayFrequency)
            .max()?;
        Some((a.dmDisplayFrequency, max.max(a.dmDisplayFrequency)))
    }

    /// Troca para `hz` na resolução atual: só um modo da lista do monitor,
    /// testado antes (`CDS_TEST`) e gravado de forma persistente.
    pub fn trocar_taxa(hz: u32) -> Result<(), String> {
        let nome = primario().ok_or("monitor principal não encontrado")?;
        let a = atual(&nome).ok_or("modo atual ilegível")?;
        let modo = mesmos_pixels(&nome, &a)
            .into_iter()
            .find(|m| m.dmDisplayFrequency == hz)
            .ok_or_else(|| format!("o monitor não anuncia {hz} Hz nesta resolução"))?;
        let mudar = |flags| {
            // SAFETY: nome terminado em zero; `modo` veio da própria lista do Windows.
            unsafe {
                ChangeDisplaySettingsExW(
                    nome.as_ptr(),
                    &modo,
                    std::ptr::null_mut(),
                    flags,
                    std::ptr::null(),
                )
            }
        };
        match mudar(CDS_TEST) {
            DISP_CHANGE_SUCCESSFUL => {}
            c => return Err(format!("modo de {hz} Hz recusado no teste (código {c})")),
        }
        match mudar(CDS_UPDATEREGISTRY) {
            DISP_CHANGE_SUCCESSFUL => Ok(()),
            c => Err(format!("troca para {hz} Hz falhou (código {c})")),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Debug, Clone)]
    struct TelaFalsa {
        leitura: Option<LeituraTela>,
        falhar: bool,
        gravacoes: usize,
    }

    impl TelaFalsa {
        fn monitor(refresh_hz: u32, max: u32, faixa: FaixaDinamica) -> Self {
            Self {
                leitura: Some(LeituraTela {
                    display_id: 7,
                    refresh_hz,
                    refresh_max_hz: max,
                    rgb: true,
                    faixa: Some(faixa),
                }),
                falhar: false,
                gravacoes: 0,
            }
        }
    }

    impl Tela for TelaFalsa {
        fn ler(&self) -> Option<LeituraTela> {
            self.leitura
        }
        fn gravar_refresh(&mut self, hz: u32) -> Result<(), String> {
            if self.falhar {
                return Err("falha simulada".into());
            }
            self.gravacoes += 1;
            if let Some(l) = &mut self.leitura {
                l.refresh_hz = hz;
            }
            Ok(())
        }
        fn gravar_faixa(&mut self, _: u32, faixa: FaixaDinamica) -> Result<(), String> {
            if self.falhar {
                return Err("falha simulada".into());
            }
            self.gravacoes += 1;
            if let Some(l) = &mut self.leitura {
                l.faixa = Some(faixa);
            }
            Ok(())
        }
    }

    fn ok(_: &Estado) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn plano_pede_hz_maximo_e_full() {
        let l = TelaFalsa::monitor(60, 144, FaixaDinamica::Limitada)
            .leitura
            .unwrap();
        assert_eq!(
            planejar(&l),
            vec![
                AjusteTela::Refresh { de: 60, para: 144 },
                AjusteTela::Faixa {
                    de: Some(FaixaDinamica::Limitada),
                    para: FaixaDinamica::Completa
                },
            ]
        );
    }

    #[test]
    fn tela_ja_otimizada_nao_grava() {
        let mut t = TelaFalsa::monitor(240, 240, FaixaDinamica::Completa);
        let mut e = Estado::default();
        let r = aplicar(&mut t, &mut e, ok).unwrap();
        assert_eq!((r.confirmadas, t.gravacoes), (0, 0));
        assert!(e.tela.is_none());
    }

    #[test]
    fn ycbcr_nao_muda_a_faixa() {
        let mut l = TelaFalsa::monitor(144, 144, FaixaDinamica::Limitada)
            .leitura
            .unwrap();
        l.rgb = false;
        assert!(planejar(&l).is_empty());
    }

    #[test]
    fn aplica_confere_e_desfaz() {
        let mut t = TelaFalsa::monitor(60, 144, FaixaDinamica::Limitada);
        let mut e = Estado::default();
        let mut salvos = Vec::new();
        let r = aplicar(&mut t, &mut e, |e| {
            salvos.push(e.tela.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(r.confirmadas, 2, "{:?}", r.falhas);
        // O original foi salvo antes da primeira gravação.
        assert_eq!(
            salvos[0],
            Some(OriginalTela {
                display_id: 7,
                refresh_hz: Some(60),
                faixa: Some(FaixaDinamica::Limitada),
            })
        );
        let r = desfazer(&mut t, &mut e, ok).unwrap();
        assert_eq!(r.confirmadas, 2, "{:?}", r.falhas);
        let l = t.leitura.unwrap();
        assert_eq!((l.refresh_hz, l.faixa), (60, Some(FaixaDinamica::Limitada)));
        assert!(e.tela.is_none());
    }

    #[test]
    fn segunda_aplicacao_mantem_o_primeiro_original() {
        let mut t = TelaFalsa::monitor(60, 144, FaixaDinamica::Completa);
        let mut e = Estado::default();
        aplicar(&mut t, &mut e, ok).unwrap();
        // O usuário baixa para 120 Hz; o app volta para 144, e o original continua 60.
        t.leitura.as_mut().unwrap().refresh_hz = 120;
        aplicar(&mut t, &mut e, ok).unwrap();
        assert_eq!(e.tela.as_ref().unwrap().refresh_hz, Some(60));
    }

    #[test]
    fn desligado_nao_grava() {
        let mut t = TelaFalsa::monitor(60, 144, FaixaDinamica::Limitada);
        let mut e = Estado {
            ligado: false,
            ..Estado::default()
        };
        aplicar(&mut t, &mut e, ok).unwrap();
        assert_eq!(t.gravacoes, 0);
    }

    #[test]
    fn falha_fica_registrada_e_original_permanece() {
        let mut t = TelaFalsa::monitor(60, 144, FaixaDinamica::Completa);
        t.falhar = true;
        let mut e = Estado::default();
        let r = aplicar(&mut t, &mut e, ok).unwrap();
        assert_eq!(r.confirmadas, 0);
        assert_eq!(r.falhas.len(), 1, "{:?}", r.falhas);
        assert_eq!(e.tela.as_ref().unwrap().refresh_hz, Some(60));
    }

    #[test]
    fn sem_monitor_nvidia_nao_faz_nada() {
        let mut t = TelaFalsa {
            leitura: None,
            falhar: false,
            gravacoes: 0,
        };
        let mut e = Estado::default();
        let r = aplicar(&mut t, &mut e, ok).unwrap();
        assert_eq!(r, Resultado::default());
    }

    /// Só lê a tela real e mostra o plano; nada é gravado.
    /// `cargo test -p nv-tuner --lib leitura_real -- --ignored --nocapture`
    #[test]
    #[ignore = "depende do driver NVIDIA e de um monitor"]
    fn leitura_real() {
        let api = nvt_drs::NvApi::load().expect("NVAPI");
        let l = TelaReal::new(&api).ler();
        println!("leitura: {l:?}");
        if let Some(l) = l {
            println!("plano: {:?}", planejar(&l));
        }
    }

    #[test]
    fn outro_monitor_descarta_o_original() {
        let mut t = TelaFalsa::monitor(144, 144, FaixaDinamica::Completa);
        let mut e = Estado {
            tela: Some(OriginalTela {
                display_id: 99,
                refresh_hz: Some(60),
                faixa: None,
            }),
            ..Estado::default()
        };
        let r = desfazer(&mut t, &mut e, ok).unwrap();
        assert_eq!(t.gravacoes, 0);
        assert!(r.falhas.is_empty());
        assert!(e.tela.is_none());
    }
}
