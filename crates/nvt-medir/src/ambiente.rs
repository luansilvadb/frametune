//! Ponto único de integração do `nvt-medir` com o ambiente de medição
//! (`nvt-ambiente`, PRD §4): a base de toda sessão são as regras do
//! repositório — as da árvore de trabalho ou, com `--base-de <rev>`, as de
//! outra revisão — aplicadas com o avaliador e o motor do `nv_tuner`, sobre
//! fatos congelados no início. O FrameTune instalado fica **desligado e
//! fechado** o tempo todo; o kit nunca o religa.
//!
//! Ordem de uma execução (`auto`, `checar`, `calibrar`):
//! 1. [`Base::abrir`]: FrameTune desligado e fechado, nada pendente de uma
//!    execução anterior, capacidades congeladas, regras carregadas, tela lida
//!    (Hz da trava 5) e vigília (o PC não dorme);
//! 2. [`Base::preparar_jogo`] (só com o cenário `jogo`): o exe de teste no
//!    perfil de teste (snapshot do DRS antes da primeira gravação);
//! 3. antes de cada sessão, **com o candidato desligado**,
//!    [`Base::antes_da_sessao`]: regras aplicadas (de novo na troca de API),
//!    FrameTune conferido e `Ambiente::conferir` (impressão digital da base);
//! 4. o candidato liga, a sessão roda, o candidato volta (o composto liga e
//!    volta pelo ambiente: [`Base::ligar_composto`], [`Base::voltar_composto`]);
//! 5. [`Base::fechar`], sempre, também depois de erro ou Ctrl+C
//!    ([`interrupcao`]): candidato → regras → preparo, comparando o DRS e o
//!    registro com o snapshot de antes.
//!
//! Aqui também ficam os subcomandos `ambiente`, `voltar` e `estado`, e o que
//! o `decidir --aplicar` usa ([`validar_regras`], [`regras_atuais`]).

use std::path::{Path, PathBuf};

use nvt_ambiente::{
    Ambiente, EXES_DE_TESTE, JogoTeste, Origem, PERFIL_TESTE, Regras, Relato, Tela, Vigilia,
    carregar_regras, conferir_frametune, pendente,
};
use serde_json::{Value, json};

use crate::candidatos::{self, Fonte};
use crate::reinicio;
use crate::sim::Simulador;
use crate::{PASTA, opcao};

/// Pasta do ambiente dentro de `local/medicao/`: originais do driver e do
/// Windows, snapshot de antes, catálogo copiado e o registro do preparo.
pub const SUBPASTA: &str = "ambiente";

pub fn pasta_ambiente() -> PathBuf {
    Path::new(PASTA).join(SUBPASTA)
}

/// Origem das regras da base: a árvore, ou a revisão de `--base-de`/`--de`.
pub fn origem_de(rev: Option<&str>) -> Origem {
    rev.map_or(Origem::Arvore, |r| Origem::Revisao(r.to_owned()))
}

/// Gravações que não confirmaram = a base não é a das regras: erro.
fn exigir(r: &Relato, o_que: &str) -> Result<(), String> {
    if r.falhas.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{o_que}: {} gravação(ões) não confirmaram: {}",
            r.falhas.len(),
            r.falhas.join("; ")
        ))
    }
}

fn texto_tela(t: &Tela) -> String {
    format!(
        "{}×{} a {} Hz{}",
        t.largura,
        t.altura,
        t.hz,
        t.hz_max
            .filter(|m| *m != t.hz)
            .map(|m| format!(" (máximo {m} Hz)"))
            .unwrap_or_default()
    )
}

fn aviso_tela(t: &Tela) {
    if t.abaixo_do_maximo() {
        eprintln!(
            "aviso: o monitor está a {} Hz e vai até {} Hz; meça no máximo (o Hz fica registrado e a trava recusa troca no meio)",
            t.hz,
            t.hz_max.unwrap_or(t.hz)
        );
    }
}

/// A base de um comando que roda sessões.
pub struct Base {
    sim: Simulador,
    /// `local/medicao/` (o `originais.json` do candidato).
    pasta: PathBuf,
    amb: Ambiente,
    /// Regras da base (árvore, ou a revisão de `--base-de`).
    regras: Regras,
    /// Regras da árvore, que os compostos ligam (só com `--base-de`).
    arvore: Option<Regras>,
    /// O que está aplicado agora pelo kit: (sha da base das regras, API).
    aplicadas: Option<(String, String)>,
    frametune: Value,
    /// Tela no início (Hz do `meta.json` e da trava 5).
    tela: Tela,
    /// O PC e a tela não dormem enquanto a base existir (não é `Send`: fica
    /// na thread que roda as sessões).
    _vigilia: Vigilia,
}

impl Base {
    /// Abre a base no início de `auto`, `checar` e `calibrar`, antes de
    /// qualquer gravação: FrameTune desligado e fechado, nada pendente, fatos
    /// congelados, regras da origem (`base_de` = `--base-de <rev>`), tela e
    /// vigília. Só lê.
    pub fn abrir(sim: Simulador, base_de: Option<&str>) -> Result<Self, String> {
        interrupcao::instalar();
        let frametune = conferir_frametune()?;
        let pasta_amb = pasta_ambiente();
        if let Some(p) = pendente(&pasta_amb)? {
            return Err(format!(
                "o ambiente de uma execução anterior não foi desfeito ({p}): rode `nvt-medir voltar` antes"
            ));
        }
        let regras = carregar_regras(&origem_de(base_de))?;
        let arvore = match base_de {
            Some(_) => Some(carregar_regras(&Origem::Arvore)?),
            None => None,
        };
        if let Some(a) = &arvore {
            if a.sha_base == regras.sha_base {
                eprintln!(
                    "aviso: as regras da árvore são iguais às de {} (mesmo sha): o composto mede o mesmo conjunto",
                    regras.origem
                );
            }
        }
        let tela = nvt_ambiente::tela().map_err(|e| format!("tela: {e}"))?;
        aviso_tela(&tela);
        let amb = Ambiente::abrir(&pasta_amb)?;
        println!(
            "base: regras da {} (base {}) · FrameTune instalado desligado e fechado · tela {}",
            regras.origem,
            curto(&regras.sha_base),
            texto_tela(&tela)
        );
        Ok(Self {
            sim,
            pasta: PathBuf::from(PASTA),
            amb,
            regras,
            arvore,
            aplicadas: None,
            frametune,
            tela,
            _vigilia: Vigilia::iniciar(),
        })
    }

    /// Prepara o cenário `jogo` pelo ambiente: copia o simulador compilado
    /// (`exe_sim`) com o nome do exe de teste e põe o exe no perfil de teste.
    pub fn preparar_jogo(&mut self, exe_sim: &Path) -> Result<(), String> {
        let origem =
            std::path::absolute(exe_sim).map_err(|e| format!("{}: {e}", exe_sim.display()))?;
        self.amb.preparar_jogo(&JogoTeste {
            exe: self.sim.exe_jogo().into(),
            origem,
        })
    }

    /// Aplica as regras da base na API, se ainda não estão (início, troca de
    /// API ou volta de um composto).
    fn aplicar_base(&mut self, api: &str) -> Result<(), String> {
        let quer = (self.regras.sha_base.clone(), api.to_owned());
        if self.aplicadas.as_ref() == Some(&quer) {
            return Ok(());
        }
        // Até confirmar, o que está aplicado é desconhecido.
        self.aplicadas = None;
        let r = self.amb.aplicar(&self.regras, api)?;
        exigir(&r, &format!("regras da {} em {api}", self.regras.origem))?;
        if r.confirmadas > 0 {
            println!(
                "  base: regras da {} em {api} ({} gravação(ões) confirmadas)",
                self.regras.origem, r.confirmadas
            );
        }
        self.aplicadas = Some(quer);
        Ok(())
    }

    /// Antes de cada sessão (também as de aquecimento), na API dela e com o
    /// candidato **desligado**: Ctrl+C, FrameTune desligado e fechado, regras
    /// da base aplicadas nesta API e a base conferida (o driver e o Windows
    /// exatamente como as regras pedem).
    pub fn antes_da_sessao(&mut self, api: &str) -> Result<(), String> {
        interrupcao::conferir()?;
        conferir_frametune()?;
        self.aplicar_base(api)?;
        self.amb.conferir(&self.regras, api)
    }

    /// Liga um composto: aplica o conjunto de regras dele pelo ambiente.
    pub fn ligar_composto(&mut self, fonte: Fonte, api: &str) -> Result<(), String> {
        let regras = match fonte {
            Fonte::Arvore => self.arvore.as_ref().ok_or(
                "os compostos comparam as regras da árvore com as de outra revisão: use --base-de <rev>",
            )?,
        };
        self.aplicadas = None;
        let r = self.amb.aplicar(regras, api)?;
        exigir(
            &r,
            &format!("composto (regras da {}) em {api}", regras.origem),
        )?;
        self.aplicadas = Some((regras.sha_base.clone(), api.to_owned()));
        Ok(())
    }

    /// Volta um composto: aplica de novo as regras da base.
    pub fn voltar_composto(&mut self, api: &str) -> Result<(), String> {
        self.aplicar_base(api)
    }

    /// Hz do monitor no início do comando (vai para o `meta.json`).
    pub fn hz_inicio(&self) -> Option<u32> {
        Some(self.tela.hz)
    }

    /// Hz do monitor agora, no fim de uma sessão (trava 5).
    pub fn hz_agora(&self) -> Option<u32> {
        nvt_ambiente::tela().ok().map(|t| t.hz)
    }

    /// Campos do `meta.json` que vêm do ambiente: `regras` (origem, sha de
    /// settings, base e catálogo, commit e se `regras/` está limpo),
    /// `capacidades` (congeladas, com GPU e driver), `tela` (Hz e resolução
    /// do início), `frametune` (o que `conferir_frametune` leu) e, com
    /// `--base-de`, `regras_compostos` (as da árvore, que os compostos ligam).
    pub fn meta(&self) -> Value {
        let mut m = json!({
            "regras": self.regras.meta(),
            "capacidades": self.amb.capacidades(),
            "tela": serde_json::to_value(self.tela).unwrap_or(Value::Null),
            "frametune": self.frametune,
        });
        if let Some(a) = &self.arvore {
            m["regras_compostos"] = a.meta();
        }
        m
    }

    /// Desfaz tudo, na ordem candidato → regras → preparo, e compara com o
    /// snapshot de antes. Sempre chamado no fim, também depois de erro.
    pub fn fechar(self) -> Result<(), String> {
        let Base { pasta, mut amb, .. } = self;
        let havia = pendente(&pasta_ambiente()).ok().flatten().is_some();
        // `originais.json` ilegível: tenta voltar (e falha ali, sem passar às
        // regras), para não deixar o candidato por baixo.
        let ligado = candidatos::estado(&pasta).map_or(true, |c| c.is_some());
        let r = amb.desfazer_com(ligado, || candidatos::voltar_candidato(&pasta).map(|_| ()))?;
        if havia || ligado {
            println!(
                "ambiente desfeito (candidato → regras → preparo, {} gravação(ões) voltaram){}",
                r.confirmadas,
                if havia {
                    ": DRS e registro iguais aos de antes"
                } else {
                    ""
                }
            );
        }
        Ok(())
    }
}

fn curto(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// Confere o texto de `regras/settings.toml` e `regras/base.toml` antes de o
/// `decidir --aplicar` gravar: carregado pelo avaliador do produto.
pub fn validar_regras(settings: &str, base: &str) -> Result<(), String> {
    nvt_ambiente::regras_de_texto(settings, base).map(|_| ())
}

/// `{sha_settings, sha_base}` das regras da árvore agora, para o `decidir
/// --aplicar` recusar execuções medidas com outras regras.
pub fn regras_atuais() -> Result<Option<Value>, String> {
    let r = carregar_regras(&Origem::Arvore)?;
    Ok(Some(json!({
        "sha_settings": r.sha_settings,
        "sha_base": r.sha_base,
    })))
}

// ── voltar e estado ─────────────────────────────────────────────────────────

/// `nvt-medir voltar`: o ambiente ([`desfazer`]) e a campanha com reinício
/// (`reinicio.rs`); uma falha num não impede a volta do outro.
pub fn voltar() -> Result<(), String> {
    // Ctrl+C no meio não corta o Desfazer pela metade.
    interrupcao::instalar();
    let _vez = reinicio::assumir()?;
    match (desfazer(), reinicio::voltar()) {
        (Ok(false), Ok(false)) => {
            println!("nada a voltar.");
            Ok(())
        }
        (Err(a), Err(b)) => Err(format!("{a}\n{b}")),
        (a, b) => a.and(b).map(|_| ()),
    }
}

/// Candidato → regras → preparo, comparando com o snapshot de antes; os
/// arquivos do ambiente só somem quando tudo voltou. Falso = nada a voltar.
pub fn desfazer() -> Result<bool, String> {
    let pasta = Path::new(PASTA);
    let candidato = candidatos::estado(pasta)?;
    let pend = pendente(&pasta_ambiente())?;
    if candidato.is_none() && pend.is_none() {
        return Ok(false);
    }
    if let Some(c) = &candidato {
        println!("candidato ligado: {c}");
    }
    if let Some(p) = &pend {
        println!("ambiente: {p}");
    }
    let mut amb = Ambiente::abrir(&pasta_ambiente())?;
    let r = amb.desfazer_com(candidato.is_some(), || {
        candidatos::voltar_candidato(pasta).map(|_| ())
    })?;
    println!(
        "voltou ao original: {}{} gravação(ões) desfeitas{}",
        candidato.map(|c| format!("{c}; ")).unwrap_or_default(),
        r.confirmadas,
        if pend.is_some() {
            "; DRS e registro iguais aos de antes"
        } else {
            ""
        }
    );
    Ok(true)
}

/// `nvt-medir estado`: candidato ligado, regras aplicadas e preparo do
/// ambiente, campanha com reinício, exes de teste no DRS e o perfil de teste.
/// "nada aplicado" só com tudo vazio.
pub fn estado() -> Result<(), String> {
    let pasta = Path::new(PASTA);
    let mut limpo = true;
    match candidatos::estado(pasta)? {
        Some(c) => {
            limpo = false;
            println!("candidato ligado: {c}");
        }
        None => println!("candidato: nenhum ligado"),
    }
    let pend = pendente(&pasta_ambiente())?;
    match &pend {
        Some(p) => {
            limpo = false;
            println!("ambiente: {p}");
        }
        None => println!("ambiente: sem regras aplicadas nem preparo"),
    }
    match reinicio::resumo() {
        Ok(None) => println!("campanha com reinício: nenhuma"),
        Ok(Some(r)) => {
            limpo = false;
            println!("{r}");
        }
        Err(e) => {
            limpo = false;
            println!("campanha com reinício: não lida ({e})");
        }
    }
    match nvt_ambiente::exes_de_teste_no_drs() {
        Ok(v) if v.is_empty() => {
            println!("DRS: nenhum exe de teste ({})", EXES_DE_TESTE.join(", "))
        }
        Ok(v) => {
            limpo = false;
            for (exe, perfil) in v {
                println!("DRS: {exe} no perfil “{perfil}”");
            }
        }
        Err(e) => {
            limpo = false;
            println!("DRS: não lido ({e})");
        }
    }
    match nvt_ambiente::apps_do_perfil_de_teste() {
        Ok(None) => println!("perfil “{PERFIL_TESTE}”: não existe"),
        Ok(Some(apps)) => {
            limpo = false;
            println!(
                "perfil “{PERFIL_TESTE}”: existe ({}){}",
                if apps.is_empty() {
                    "sem apps".to_owned()
                } else {
                    apps.join(", ")
                },
                if pend.is_none() {
                    "; não é de um ambiente pendente: apague à mão se sobrou"
                } else {
                    ""
                }
            );
        }
        Err(e) => {
            limpo = false;
            println!("perfil “{PERFIL_TESTE}”: não lido ({e})");
        }
    }
    println!(
        "{}",
        if limpo {
            "nada aplicado"
        } else {
            "há algo aplicado: rode `nvt-medir voltar`"
        }
    );
    Ok(())
}

// ── nvt-medir ambiente plano|aplicar|ida-e-volta ────────────────────────────

/// `nvt-medir ambiente plano|aplicar|ida-e-volta [--de <rev>] [--sim X]`.
pub fn comando(args: &[String]) -> Result<(), String> {
    let sim = crate::simulador_pedido(args)?;
    let rev = opcao(args, "--de");
    if args.iter().any(|a| a == "--de") && rev.is_none() {
        return Err("--de precisa de uma revisão (ex.: 3eb74b8)".into());
    }
    let origem = origem_de(rev.as_deref());
    match args.first().map(String::as_str) {
        Some("plano") => plano(sim, &origem),
        Some("aplicar") => aplicar(sim, &origem, false),
        Some("ida-e-volta") => aplicar(sim, &origem, true),
        _ => Err("uso: nvt-medir ambiente plano|aplicar|ida-e-volta [--de <rev>] [--sim X]".into()),
    }
}

/// Só lê: capacidades congeladas, o que está pendente, o FrameTune instalado,
/// a tela e o plano das regras em cada API do simulador (globais, perfil de
/// teste e Windows, com o que ainda falta gravar).
fn plano(sim: Simulador, origem: &Origem) -> Result<(), String> {
    let pasta = pasta_ambiente();
    let regras = carregar_regras(origem)?;
    let amb = Ambiente::abrir(&pasta)?;
    match pendente(&pasta)? {
        Some(p) => println!("ambiente pendente: {p}"),
        None => println!("ambiente: nada aplicado"),
    }
    match conferir_frametune() {
        Ok(_) => println!("FrameTune instalado: desligado e fechado"),
        Err(e) => println!(
            "FrameTune instalado: {e} (auto, checar, calibrar e ambiente aplicar recusam assim)"
        ),
    }
    match nvt_ambiente::tela() {
        Ok(t) => {
            println!("tela: {}", texto_tela(&t));
            aviso_tela(&t);
        }
        Err(e) => println!("tela: não lida ({e})"),
    }
    for api in sim.apis() {
        println!("\n── {} · {api} ──", sim.nome());
        print!("{}", amb.plano(&regras, api)?);
    }
    Ok(())
}

/// `aplicar`: prepara o jogo de teste do simulador e aplica as regras na
/// primeira API dele, e deixa assim (desfaça com `voltar`). `ida-e-volta`:
/// aplica e confere em cada API do simulador e desfaz, comparando com o
/// snapshot de antes. Erro no meio = desfeito na hora.
fn aplicar(sim: Simulador, origem: &Origem, ida_e_volta: bool) -> Result<(), String> {
    interrupcao::instalar();
    conferir_frametune()?;
    let pasta = pasta_ambiente();
    if let Some(p) = pendente(&pasta)? {
        return Err(format!(
            "o ambiente já tem algo aplicado ({p}): rode `nvt-medir voltar` antes"
        ));
    }
    if let Some(c) = candidatos::estado(Path::new(PASTA))? {
        return Err(format!(
            "“{c}” ainda está ligado: rode `nvt-medir voltar` antes"
        ));
    }
    let regras = carregar_regras(origem)?;
    if let Ok(t) = nvt_ambiente::tela() {
        aviso_tela(&t);
    }
    let exe = sim.compilar()?;
    let jogo = JogoTeste {
        exe: sim.exe_jogo().into(),
        origem: std::path::absolute(&exe).map_err(|e| format!("{}: {e}", exe.display()))?,
    };
    let mut amb = Ambiente::abrir(&pasta)?;
    let apis: &[&str] = if ida_e_volta {
        sim.apis()
    } else {
        &sim.apis()[..1]
    };
    let feito = (|| -> Result<usize, String> {
        amb.preparar_jogo(&jogo)?;
        println!(
            "jogo de teste preparado: {} no perfil “{PERFIL_TESTE}”",
            jogo.exe
        );
        let mut n = 0;
        for api in apis {
            interrupcao::conferir()?;
            let r = amb.aplicar(&regras, api)?;
            exigir(&r, &format!("regras da {} em {api}", regras.origem))?;
            amb.conferir(&regras, api)?;
            println!(
                "{api}: regras da {} aplicadas e conferidas ({} gravação(ões) confirmadas)",
                regras.origem, r.confirmadas
            );
            n += r.confirmadas;
        }
        Ok(n)
    })();
    if !ida_e_volta && feito.is_ok() {
        println!(
            "aplicado (API {}). Desfaça com `nvt-medir voltar` (candidato → regras → preparo, comparando com o snapshot de antes).",
            apis[0]
        );
        return Ok(());
    }
    let desfeito = amb.desfazer();
    let (n, r) = match (feito, desfeito) {
        (Ok(n), Ok(r)) => (n, r),
        (Err(e), Ok(_)) => return Err(format!("{e} (o ambiente foi desfeito)")),
        (Ok(_), Err(d)) => return Err(d),
        (Err(e), Err(d)) => return Err(format!("{e}; e o Desfazer falhou: {d}")),
    };
    if let Some(p) = pendente(&pasta)? {
        return Err(format!("ainda pendente depois do Desfazer: {p}"));
    }
    println!(
        "ida e volta: {n} gravação(ões) na ida, {} desfeitas; DRS e registro iguais aos de antes; nada pendente",
        r.confirmadas
    );
    Ok(())
}

// ── Ctrl+C ──────────────────────────────────────────────────────────────────

/// Ctrl+C no meio de um comando que grava: em vez de matar o processo (e
/// deixar candidato, regras e preparo aplicados), marca o pedido; a sessão em
/// curso termina, nenhuma outra começa e o Desfazer roda. Ctrl+Break e fechar
/// a janela seguem o padrão do Windows (encerram sem desfazer: rode `voltar`).
pub mod interrupcao {
    use std::sync::Once;
    use std::sync::atomic::{AtomicBool, Ordering};

    static PEDIDA: AtomicBool = AtomicBool::new(false);
    static INSTALADA: Once = Once::new();

    /// `CTRL_C_EVENT`.
    const CTRL_C: u32 = 0;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        /// `SetConsoleCtrlHandler` (sem dependência nova: o kernel32 já vem
        /// com a biblioteca padrão).
        fn SetConsoleCtrlHandler(
            rotina: Option<extern "system" fn(u32) -> i32>,
            adicionar: i32,
        ) -> i32;
    }

    /// Roda numa thread do Windows: só mexe num atômico e no stderr.
    extern "system" fn rotina(evento: u32) -> i32 {
        if evento != CTRL_C {
            return 0;
        }
        if PEDIDA.swap(true, Ordering::SeqCst) {
            eprintln!(
                "\nainda desfazendo: espere (Ctrl+Break encerra sem desfazer; rode `nvt-medir voltar` depois)"
            );
        } else {
            eprintln!(
                "\nCtrl+C: a sessão em curso termina e o candidato, as regras e o preparo voltam…"
            );
        }
        1
    }

    /// Instala a rotina (uma vez por processo).
    pub fn instalar() {
        INSTALADA.call_once(|| {
            // SAFETY: a rotina é uma função `extern "system"` estática com a
            // assinatura de `PHANDLER_ROUTINE`.
            unsafe { SetConsoleCtrlHandler(Some(rotina), 1) };
        });
    }

    /// Para como um Ctrl+C, a pedido de um `nvt-medir voltar` em outra janela.
    pub fn pedir() {
        if !PEDIDA.swap(true, Ordering::SeqCst) {
            eprintln!("\n`nvt-medir voltar` em outra janela: parando…");
        }
    }

    /// Houve Ctrl+C?
    pub fn pedida() -> bool {
        PEDIDA.load(Ordering::SeqCst)
    }

    /// Erro se houve Ctrl+C (antes de começar algo novo).
    pub fn conferir() -> Result<(), String> {
        if pedida() {
            Err("interrompido a pedido".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exes_de_teste_iguais_aos_do_ambiente() {
        // O exe do cenário `jogo` de cada simulador é um exe de teste da base
        // de jogos do ambiente (senão o preparo recusa).
        let exes: Vec<&str> = Simulador::TODOS.iter().map(|s| s.exe_jogo()).collect();
        assert_eq!(exes, EXES_DE_TESTE);
        for s in Simulador::TODOS {
            assert!(nvt_ambiente::entrada_do_jogo_de_teste(s.exe_jogo(), s.apis()[0]).is_ok());
        }
    }

    #[test]
    fn origem_pela_opcao() {
        assert_eq!(origem_de(None), Origem::Arvore);
        assert_eq!(
            origem_de(Some("3eb74b8")),
            Origem::Revisao("3eb74b8".into())
        );
    }

    #[test]
    fn exigir_recusa_falhas() {
        assert!(exigir(&Relato::default(), "x").is_ok());
        let r = Relato {
            confirmadas: 3,
            falhas: vec!["0x1 lido 2".into()],
        };
        let e = exigir(&r, "regras").unwrap_err();
        assert!(e.contains("regras") && e.contains("0x1 lido 2"), "{e}");
    }

    #[test]
    fn validar_regras_usa_o_avaliador() {
        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let s = std::fs::read_to_string(raiz.join("regras/settings.toml")).unwrap();
        let b = std::fs::read_to_string(raiz.join("regras/base.toml")).unwrap();
        validar_regras(&s, &b).unwrap_or_else(|e| panic!("{e}"));
        // TOML válido, regra que não carrega (setting fora do catálogo).
        let ruim = format!(
            "{b}\n[[regra]]\nid = \"x\"\ndescricao = \"x\"\nstatus = \"estavel\"\nescopo = \"global\"\nimpacto_visual = \"nenhum\"\nprioridade = 50\nmotivo = \"x\"\nevidencia = \"x\"\n\n[regra.aplicar]\nnao_existe = \"on\"\n"
        );
        assert!(validar_regras(&s, &ruim).is_err());
        assert!(validar_regras(&s, "isto não é toml").is_err());
        let agora = regras_atuais().unwrap().unwrap();
        assert_eq!(
            agora["sha_base"].as_str().map(str::len),
            Some(64),
            "{agora}"
        );
    }

    #[test]
    fn ctrl_c_sem_pedido() {
        assert!(!interrupcao::pedida());
        assert!(interrupcao::conferir().is_ok());
    }
}
