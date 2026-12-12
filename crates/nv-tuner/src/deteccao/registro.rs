//! Leitura (somente leitura) do registro do Windows.

use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};

use crate::deteccao::lacunas::Lacunas;

/// Hive de origem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    Hklm,
    Hkcu,
}

fn abrir(hive: Hive, caminho: &str, lacunas: &Lacunas) -> Option<RegKey> {
    let raiz = match hive {
        Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        Hive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
    };
    lacunas.ler(
        caminho,
        raiz.open_subkey_with_flags(caminho, KEY_READ | KEY_WOW64_64KEY),
    )
}

fn nomes_das_subchaves(k: &RegKey, caminho: &str, lacunas: &Lacunas) -> Vec<String> {
    k.enum_keys()
        .filter_map(|n| lacunas.ler(caminho, n))
        .collect()
}

/// Lê um valor texto (REG_SZ/REG_EXPAND_SZ).
pub fn texto(hive: Hive, caminho: &str, valor: &str, lacunas: &Lacunas) -> Option<String> {
    let k = abrir(hive, caminho, lacunas)?;
    lacunas.ler(format_args!(r"{caminho}\{valor}"), k.get_value(valor))
}

/// Lê um valor DWORD.
pub fn dword(hive: Hive, caminho: &str, valor: &str) -> Option<u32> {
    abrir(hive, caminho, &Lacunas::default())?
        .get_value::<u32, _>(valor)
        .ok()
}

/// Nomes das subchaves (vazio se a chave não existir).
pub fn subchaves(hive: Hive, caminho: &str, lacunas: &Lacunas) -> Vec<String> {
    abrir(hive, caminho, lacunas)
        .map(|k| nomes_das_subchaves(&k, caminho, lacunas))
        .unwrap_or_default()
}

/// Entrada de `...\CurrentVersion\Uninstall\*`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntradaDesinstalacao {
    pub chave: String,
    pub display_name: Option<String>,
    pub install_location: Option<String>,
    pub publisher: Option<String>,
}

const UNINSTALL: [(Hive, &str); 3] = [
    (
        Hive::Hklm,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Hive::Hklm,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
    (
        Hive::Hkcu,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    ),
];

/// Todas as entradas de desinstalação (HKLM 64/32 bits e HKCU).
pub fn entradas_desinstalacao(lacunas: &Lacunas) -> Vec<EntradaDesinstalacao> {
    let mut out = Vec::new();
    for (hive, base) in UNINSTALL {
        let Some(raiz) = abrir(hive, base, lacunas) else {
            continue;
        };
        for nome in nomes_das_subchaves(&raiz, base, lacunas) {
            let Some(k) = lacunas.ler(&nome, raiz.open_subkey_with_flags(&nome, KEY_READ)) else {
                continue;
            };
            let ler = |v: &str| {
                lacunas
                    .ler(format_args!(r"{nome}\{v}"), k.get_value::<String, _>(v))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            out.push(EntradaDesinstalacao {
                display_name: ler("DisplayName"),
                install_location: ler("InstallLocation"),
                publisher: ler("Publisher"),
                chave: nome,
            });
        }
    }
    out
}

/// Serviço ou driver registrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Servico {
    pub nome: String,
    /// `Type`: 1 = driver de kernel, 2 = driver de sistema de arquivos, 0x10/0x20 = processo.
    pub tipo: Option<u32>,
}

impl Servico {
    pub fn e_kernel(&self) -> bool {
        matches!(self.tipo, Some(1) | Some(2))
    }
}

/// Instantâneo de `HKLM\SYSTEM\CurrentControlSet\Services`.
#[derive(Debug, Clone, Default)]
pub struct ServicosSistema {
    pub servicos: Vec<Servico>,
}

impl ServicosSistema {
    pub fn ler() -> Self {
        Self::ler_com(&Lacunas::default())
    }

    /// [`Self::ler`], anotando o que não deu para ler.
    pub fn ler_com(lacunas: &Lacunas) -> Self {
        let base = r"SYSTEM\CurrentControlSet\Services";
        let Some(raiz) = abrir(Hive::Hklm, base, lacunas) else {
            return Self::default();
        };
        let servicos = nomes_das_subchaves(&raiz, base, lacunas)
            .into_iter()
            .map(|nome| {
                let tipo = raiz
                    .open_subkey_with_flags(&nome, KEY_READ)
                    .ok()
                    .and_then(|k| k.get_value::<u32, _>("Type").ok());
                Servico { nome, tipo }
            })
            .collect();
        Self { servicos }
    }

    pub fn exato(&self, nome: &str) -> Option<&Servico> {
        self.servicos
            .iter()
            .find(|s| s.nome.eq_ignore_ascii_case(nome))
    }

    pub fn com_prefixo<'a>(&'a self, prefixo: &'a str) -> impl Iterator<Item = &'a Servico> + 'a {
        // Comparação byte a byte sem alocar; equivale a comparar as versões
        // `to_ascii_lowercase`, que preservam o comprimento em bytes.
        let p = prefixo.as_bytes();
        self.servicos.iter().filter(move |s| {
            s.nome
                .as_bytes()
                .get(..p.len())
                .is_some_and(|ini| ini.eq_ignore_ascii_case(p))
        })
    }
}
