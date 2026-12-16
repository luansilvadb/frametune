//! Testes reais e descartáveis: o caminho de [`super::ambiente`] sobre o
//! `bcdedit`, a API de energia e o registro de verdade, sempre em alvos
//! temporários. Só rodam de propósito:
//!
//! `cargo test -p nv-tuner --lib -- --ignored testes_reais:: --nocapture`
//!
//! Regras de segurança:
//! - o `bcdedit` sempre com `/store <arquivo temporário>`, nunca o do sistema;
//! - só um plano de energia duplicado é gravado e nenhum é ativado;
//! - no registro, só uma chave temporária do HKCU.
//!
//! O que é criado é apagado num `Drop`, também se o teste falhar.

use std::ffi::OsStr;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use super::ambiente::testes::{BootFalso, EnergiaFalsa};
use super::ambiente::{
    AjusteAmbiente, MEMORIA, PAGINACAO_AUTOMATICA, PAGING_FILES, aplicar, desfazer, planejar,
};
use super::boot::{Boot, ElementoBcd, EntradaBcd, elementos, rodar_bcdedit, sim};
use super::energia::{EQUILIBRADO, Energia, EnergiaReal, Fonte, Guid, Indice};
use super::estado::Estado;
use super::sistema::testes::SistemaFalso;
use super::sistema::{Sistema, SistemaReal, multi};
use crate::nucleo::catalogo::Raiz;
use crate::nucleo::{Capabilities, ConjuntoRegras, EstadoHags, Plan, avaliar};

/// Sem administrador o teste não faz nada, e avisa (direto no `stderr`, que o
/// `cargo test` não esconde).
pub(super) fn elevado() -> bool {
    // SAFETY: sem argumentos; só consulta o token do processo atual.
    let sim = unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 };
    if !sim {
        let _ = writeln!(
            std::io::stderr(),
            "PULADO, nada foi testado: rode num terminal aberto como administrador."
        );
    }
    sim
}

/// O que as regras embutidas pedem.
fn regras() -> (ConjuntoRegras, Plan) {
    let regras = ConjuntoRegras::embutido().unwrap();
    let caps = Capabilities::sem_nvidia(EstadoHags::Desconhecido);
    let plano = avaliar(&caps, &[], &Estado::default().preferencias, &regras);
    (regras, plano)
}

fn ok(_: &Estado) -> Result<(), String> {
    Ok(())
}

// --- BCD ---------------------------------------------------------------

/// Entrada criada no store temporário.
const ENTRADA_DE_TESTE: &str = "{f7a3e700-0000-4000-8000-00000000bcd0}";

/// Pasta nova no TEMP, apagada com o conteúdo (o store do BCD e os logs dele,
/// ou o estado do app).
pub(super) struct PastaTemporaria(pub(super) PathBuf);

impl PastaTemporaria {
    pub(super) fn nova(para: &str) -> Self {
        let p = std::env::temp_dir().join(format!("frametune-teste-{para}-{}", std::process::id()));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
}

impl Drop for PastaTemporaria {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("SOBROU a pasta {}: {e}", self.0.display());
        }
    }
}

#[test]
#[ignore = "grava num BCD temporário (precisa de administrador)"]
fn bcd_num_store_temporario() {
    if !elevado() {
        return;
    }
    let pasta = PastaTemporaria::nova("bcd");
    let store = pasta.0.join("store-de-teste");
    // Sem caminho, o `bcdedit` mexeria no BCD do sistema.
    assert!(
        store.is_absolute(),
        "caminho do store vazio ou relativo: {store:?}"
    );
    println!("store: {}", store.display());
    rodar_bcdedit(&[OsStr::new("/createstore"), store.as_os_str()]).unwrap();
    assert!(store.is_file());
    let no_store = |args: &[&str]| {
        let mut v = vec![OsStr::new("/store"), store.as_os_str()];
        v.extend(args.iter().map(OsStr::new));
        rodar_bcdedit(&v).unwrap();
    };
    no_store(&[
        "/create",
        ENTRADA_DE_TESTE,
        "/d",
        "FrameTune teste",
        "/application",
        "osloader",
    ]);
    // O leitor só aceita uma entrada de boot, que tem `path`.
    no_store(&[
        "/set",
        ENTRADA_DE_TESTE,
        "path",
        r"\Windows\system32\winload.efi",
    ]);

    let mut boot = EntradaBcd {
        store: Some(&store),
        id: ENTRADA_DE_TESTE,
    };
    const TODOS: [ElementoBcd; 3] = [
        ElementoBcd::UsePlatformClock,
        ElementoBcd::UsePlatformTick,
        ElementoBcd::DisableDynamicTick,
    ];
    // Mostra a saída do `bcdedit` e devolve o valor lido de cada elemento.
    let ler = |boot: &EntradaBcd, quando: &str| {
        let saida = boot.enumerar().unwrap();
        println!("--- {quando} ---\n{}", saida.trim());
        let lido = elementos(&saida).unwrap();
        TODOS.map(|e| lido.get(e.nome()).map(|v| sim(v)))
    };

    assert_eq!(ler(&boot, "entrada nova"), [None; 3]);
    for e in TODOS {
        boot.ligar(e).unwrap();
    }
    assert_eq!(ler(&boot, "com os três ligados"), [Some(true); 3]);

    let (regras, plano) = regras();
    let mut energia = EnergiaFalsa::default();
    let mut registro = SistemaFalso::default();
    let mut estado = Estado::default();
    let (ajustes, reverter) = planejar(
        &energia,
        &boot,
        &registro,
        false,
        &plano,
        &regras.catalogo,
        &estado,
    );
    assert_eq!(
        ajustes,
        TODOS.map(|elemento| AjusteAmbiente::Bcd { elemento })
    );
    assert!(reverter.is_empty());
    let r = aplicar(
        &mut energia,
        &mut boot,
        &mut registro,
        &mut estado,
        &ajustes,
        &reverter,
        ok,
    )
    .unwrap();
    assert_eq!((r.confirmadas, r.falhas), (3, Vec::new()));
    assert_eq!(ler(&boot, "depois da correção"), [None; 3]);
    let pendente = planejar(
        &energia,
        &boot,
        &registro,
        false,
        &plano,
        &regras.catalogo,
        &estado,
    );
    assert_eq!(pendente, (Vec::new(), Vec::new()));

    let r = desfazer(&mut energia, &mut boot, &mut registro, &mut estado, ok).unwrap();
    assert_eq!((r.confirmadas, r.falhas), (3, Vec::new()));
    assert!(estado.ambiente.is_empty());
    assert_eq!(ler(&boot, "depois do Desfazer"), [Some(true); 3]);

    let caminho = pasta.0.clone();
    drop(pasta);
    assert!(!caminho.exists(), "sobrou {}", caminho.display());
}

// --- Energia -----------------------------------------------------------

/// GUID da cópia do Equilibrado. Fixo, para uma sobra ser reconhecida.
const PLANO_DE_TESTE: Guid = Guid(0xf7a3e700_0000_4000_8000_0000000e0e0e);
const INDICES: [Indice; 2] = [Indice::CpuOciosoDesligado, Indice::MinimoDeNucleos];

fn powercfg(args: &[&str]) -> Result<(), String> {
    let windows = std::env::var_os("SystemRoot").ok_or("sem SystemRoot")?;
    let s = Command::new(PathBuf::from(windows).join(r"System32\powercfg.exe"))
        .args(args)
        .output()
        .map_err(|e| format!("powercfg: {e}"))?;
    if s.status.success() {
        Ok(())
    } else {
        Err(format!(
            "powercfg {args:?}: {}",
            String::from_utf8_lossy(&s.stderr).trim()
        ))
    }
}

/// Cópia do Equilibrado, apagada no `Drop`.
struct PlanoDuplicado;

impl PlanoDuplicado {
    fn criar() -> Self {
        let (origem, novo) = (EQUILIBRADO.to_string(), PLANO_DE_TESTE.to_string());
        powercfg(&["/duplicatescheme", &origem, &novo]).unwrap();
        let criado = Self;
        powercfg(&["/changename", &novo, "FrameTune teste (pode apagar)"]).unwrap();
        criado
    }
}

impl Drop for PlanoDuplicado {
    fn drop(&mut self) {
        if let Err(e) = powercfg(&["/delete", &PLANO_DE_TESTE.to_string()]) {
            eprintln!(
                "SOBROU o plano de teste, apague com `powercfg /delete {PLANO_DE_TESTE}`: {e}"
            );
        }
    }
}

/// A API de energia real presa ao plano de teste: ele se passa pelo ativo, só
/// ele é gravado e nada é ativado (`PowerSetActiveScheme` não é chamada).
#[derive(Default)]
struct SoNoPlanoDeTeste {
    ativacoes: usize,
}

impl Energia for SoNoPlanoDeTeste {
    fn plano_ativo(&self) -> Result<Guid, String> {
        Ok(PLANO_DE_TESTE)
    }
    fn plano_existe(&self, plano: Guid) -> bool {
        EnergiaReal.plano_existe(plano)
    }
    fn ler(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Result<u32, String> {
        EnergiaReal.ler(plano, indice, fonte)
    }
    fn padrao(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Option<u32> {
        EnergiaReal.padrao(plano, indice, fonte)
    }
    fn gravar(
        &mut self,
        plano: Guid,
        indice: Indice,
        fonte: Fonte,
        valor: u32,
    ) -> Result<(), String> {
        assert_eq!(plano, PLANO_DE_TESTE, "só o plano de teste é gravado");
        EnergiaReal.gravar(plano, indice, fonte, valor)
    }
    fn ativar(&mut self, plano: Guid) -> Result<(), String> {
        assert_eq!(plano, PLANO_DE_TESTE);
        self.ativacoes += 1;
        Ok(())
    }
}

/// Os dois índices do plano, na tomada e na bateria.
fn indices_de(plano: Guid) -> [[Result<u32, String>; 2]; 2] {
    INDICES.map(|i| Fonte::TODAS.map(|f| EnergiaReal.ler(plano, i, f)))
}

#[test]
#[ignore = "grava num plano de energia duplicado (precisa de administrador)"]
fn energia_num_plano_duplicado() {
    if !elevado() {
        return;
    }
    let ativo = EnergiaReal.plano_ativo().unwrap();
    let antes = [indices_de(ativo), indices_de(EQUILIBRADO)];
    println!("plano ativo: {ativo}");
    assert!(
        !EnergiaReal.plano_existe(PLANO_DE_TESTE),
        "sobrou de um teste anterior: powercfg /delete {PLANO_DE_TESTE}"
    );
    let copia = PlanoDuplicado::criar();
    assert!(EnergiaReal.plano_existe(PLANO_DE_TESTE));
    println!("cópia do Equilibrado: {PLANO_DE_TESTE}");

    let mut energia = SoNoPlanoDeTeste::default();
    let mut esperados = Vec::new();
    for fonte in Fonte::TODAS {
        let [ocioso, nucleos] = INDICES.map(|indice| {
            let lido = energia.ler(PLANO_DE_TESTE, indice, fonte).unwrap();
            let padrao = energia.padrao(PLANO_DE_TESTE, indice, fonte);
            println!(
                "{} na {}: {lido} na cópia, padrão do Windows {padrao:?}",
                indice.nome(),
                fonte.nome()
            );
            padrao.expect("o Windows diz o padrão")
        });
        assert_eq!(ocioso, 0, "no padrão, os estados ociosos ficam ligados");
        esperados.push(AjusteAmbiente::Indice {
            plano: PLANO_DE_TESTE,
            indice: Indice::CpuOciosoDesligado,
            fonte,
            de: 1,
            para: 0,
        });
        // Onde o padrão do plano já é 100, o 100 não faz mal.
        if nucleos < 100 {
            esperados.push(AjusteAmbiente::Indice {
                plano: PLANO_DE_TESTE,
                indice: Indice::MinimoDeNucleos,
                fonte,
                de: 100,
                para: nucleos,
            });
        }
    }

    for fonte in Fonte::TODAS {
        for (indice, ruim) in INDICES.into_iter().zip([1, 100]) {
            energia.gravar(PLANO_DE_TESTE, indice, fonte, ruim).unwrap();
        }
    }
    let ruins = [[Ok(1), Ok(1)], [Ok(100), Ok(100)]];
    assert_eq!(indices_de(PLANO_DE_TESTE), ruins);
    println!("gravado e relido (IDLEDISABLE, CPMINCORES): {ruins:?}");

    let (regras, plano) = regras();
    let mut boot = BootFalso::default();
    let mut registro = SistemaFalso::default();
    let mut estado = Estado::default();
    let (ajustes, reverter) = planejar(
        &energia,
        &boot,
        &registro,
        false,
        &plano,
        &regras.catalogo,
        &estado,
    );
    assert_eq!(ajustes, esperados);
    assert!(reverter.is_empty());
    let r = aplicar(
        &mut energia,
        &mut boot,
        &mut registro,
        &mut estado,
        &ajustes,
        &reverter,
        ok,
    )
    .unwrap();
    assert_eq!((r.confirmadas, r.falhas), (esperados.len(), Vec::new()));
    for a in &esperados {
        println!("correção: {}", a.descricao());
        if let AjusteAmbiente::Indice {
            indice,
            fonte,
            para,
            ..
        } = *a
        {
            assert_eq!(EnergiaReal.ler(PLANO_DE_TESTE, indice, fonte), Ok(para));
        }
    }
    println!("depois da correção: {:?}", indices_de(PLANO_DE_TESTE));
    let pendente = planejar(
        &energia,
        &boot,
        &registro,
        false,
        &plano,
        &regras.catalogo,
        &estado,
    );
    assert_eq!(pendente, (Vec::new(), Vec::new()));

    let r = desfazer(&mut energia, &mut boot, &mut registro, &mut estado, ok).unwrap();
    assert_eq!((r.confirmadas, r.falhas), (esperados.len(), Vec::new()));
    assert!(estado.ambiente.is_empty());
    assert_eq!(indices_de(PLANO_DE_TESTE), ruins);
    println!("depois do Desfazer: {:?}", indices_de(PLANO_DE_TESTE));
    // Em produção o plano ativo é reativado para o índice valer.
    assert!(energia.ativacoes > 0);

    drop(copia);
    assert!(!EnergiaReal.plano_existe(PLANO_DE_TESTE), "sobrou a cópia");
    assert_eq!(EnergiaReal.plano_ativo(), Ok(ativo));
    assert_eq!([indices_de(ativo), indices_de(EQUILIBRADO)], antes);
    println!("cópia apagada; ativo e Equilibrado como antes");
}

// --- Arquivo de paginação ----------------------------------------------

const RAIZ_DE_TESTE: &str = r"Software\nv-tuner-teste";

/// O registro real com todo acesso desviado para uma chave temporária do HKCU,
/// apagada no `Drop`.
struct NaChaveTemporaria {
    real: SistemaReal,
    base: String,
}

impl NaChaveTemporaria {
    fn nova() -> Self {
        Self {
            real: SistemaReal::new(true),
            base: format!(r"{RAIZ_DE_TESTE}\paginacao-{}", std::process::id()),
        }
    }

    /// Onde fica a `chave` pedida, qualquer que seja a raiz.
    fn desvio(&self, chave: &str) -> String {
        format!(r"{}\{chave}", self.base)
    }
}

impl Drop for NaChaveTemporaria {
    fn drop(&mut self) {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        match hkcu.delete_subkey_all(&self.base) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!(r"SOBROU a chave HKCU\{}: {e}", self.base)
            }
            _ => {}
        }
        let _ = self.real.apagar_chave_vazia(Raiz::Hkcu, RAIZ_DE_TESTE);
    }
}

impl Sistema for NaChaveTemporaria {
    fn ler_dword(&self, _: Raiz, chave: &str, valor: &str) -> Result<Option<u32>, String> {
        self.real.ler_dword(Raiz::Hkcu, &self.desvio(chave), valor)
    }
    fn ler_texto(&self, _: Raiz, chave: &str, valor: &str) -> Result<Option<String>, String> {
        self.real.ler_texto(Raiz::Hkcu, &self.desvio(chave), valor)
    }
    fn gravar_dword(&mut self, _: Raiz, chave: &str, valor: &str, d: u32) -> Result<(), String> {
        let chave = self.desvio(chave);
        self.real.gravar_dword(Raiz::Hkcu, &chave, valor, d)
    }
    fn gravar_texto(&mut self, _: Raiz, chave: &str, valor: &str, d: &str) -> Result<(), String> {
        let chave = self.desvio(chave);
        self.real.gravar_texto(Raiz::Hkcu, &chave, valor, d)
    }
    fn ler_multi(&self, _: Raiz, chave: &str, valor: &str) -> Result<Option<Vec<u16>>, String> {
        self.real.ler_multi(Raiz::Hkcu, &self.desvio(chave), valor)
    }
    fn gravar_multi(&mut self, _: Raiz, chave: &str, valor: &str, d: &[u16]) -> Result<(), String> {
        let chave = self.desvio(chave);
        self.real.gravar_multi(Raiz::Hkcu, &chave, valor, d)
    }
    fn subchaves(&self, _: Raiz, chave: &str) -> Result<Vec<String>, String> {
        self.real.subchaves(Raiz::Hkcu, &self.desvio(chave))
    }
    fn apagar_valor(&mut self, _: Raiz, chave: &str, valor: &str) -> Result<(), String> {
        let chave = self.desvio(chave);
        self.real.apagar_valor(Raiz::Hkcu, &chave, valor)
    }
    fn chave_existe(&self, _: Raiz, chave: &str) -> bool {
        self.real.chave_existe(Raiz::Hkcu, &self.desvio(chave))
    }
    fn apagar_chave_vazia(&mut self, _: Raiz, chave: &str) -> Result<(), String> {
        let chave = self.desvio(chave);
        self.real.apagar_chave_vazia(Raiz::Hkcu, &chave)
    }
    fn hkcu_do_usuario(&self) -> bool {
        true
    }
}

/// Não precisa de administrador: tudo é no HKCU.
#[test]
#[ignore = "grava numa chave temporária do HKCU"]
fn paginacao_numa_chave_temporaria() {
    let (regras, plano) = regras();
    let mut energia = EnergiaFalsa::default();
    let mut boot = BootFalso::default();
    let mut registro = NaChaveTemporaria::nova();
    let mut estado = Estado::default();
    let ler = |s: &NaChaveTemporaria| s.ler_multi(Raiz::Hklm, MEMORIA, PAGING_FILES);
    let gravar = |s: &mut NaChaveTemporaria, d: &[u16]| {
        s.gravar_multi(Raiz::Hklm, MEMORIA, PAGING_FILES, d)
            .unwrap();
    };

    // Sem o valor, sem dado, lista vazia e texto vazio.
    for antes in [None, Some(Vec::new()), Some(multi(&[])), Some(multi(&[""]))] {
        // A chave existe nos quatro casos, como no Windows.
        registro
            .gravar_dword(Raiz::Hklm, MEMORIA, "Outro", 1)
            .unwrap();
        match &antes {
            Some(d) => gravar(&mut registro, d),
            None => registro
                .apagar_valor(Raiz::Hklm, MEMORIA, PAGING_FILES)
                .unwrap(),
        }
        assert_eq!(ler(&registro), Ok(antes.clone()));
        let (ajustes, reverter) = planejar(
            &energia,
            &boot,
            &registro,
            false,
            &plano,
            &regras.catalogo,
            &estado,
        );
        assert_eq!(ajustes, [AjusteAmbiente::Paginacao { de: antes.clone() }]);
        let r = aplicar(
            &mut energia,
            &mut boot,
            &mut registro,
            &mut estado,
            &ajustes,
            &reverter,
            ok,
        )
        .unwrap();
        assert_eq!((r.confirmadas, r.falhas), (1, Vec::new()));
        let corrigido = ler(&registro);
        assert_eq!(corrigido, Ok(Some(multi(&[PAGINACAO_AUTOMATICA]))));
        let r = desfazer(&mut energia, &mut boot, &mut registro, &mut estado, ok).unwrap();
        assert_eq!((r.confirmadas, r.falhas), (1, Vec::new()));
        assert_eq!(ler(&registro), Ok(antes.clone()));
        println!("{antes:?} -> {corrigido:?} -> Desfazer: igual ao original");
    }

    // O arquivo escolhido pelo usuário fica.
    gravar(&mut registro, &multi(&[r"c:\pagefile.sys 4096 8192"]));
    let pendente = planejar(
        &energia,
        &boot,
        &registro,
        false,
        &plano,
        &regras.catalogo,
        &estado,
    );
    assert_eq!(pendente, (Vec::new(), Vec::new()));
}
