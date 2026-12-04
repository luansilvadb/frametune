//! Contrato de saída do `nvt-bevy`, lido pelo `nvt-medir`:
//!
//! - resumo JSON numa linha no stdout ([`Resumo`], [`linha_resumo`]);
//! - registro por quadro `.quadros`: `inicio,amostra` em QPC, uma linha por
//!   quadro apresentado na janela medida ([`gravar_quadros`],
//!   [`ler_quadros`]).
//!
//! Exemplos versionados: `contrato/resumo-bevy.json` (igual, byte a byte, a
//! [`linha_resumo`] dos mesmos valores) e `contrato/exemplo.quadros`.

use std::fmt::Write as _;
use std::io::{self, BufWriter, Write};

use serde::{Deserialize, Serialize};

/// Valor do campo `simulador`.
pub const SIMULADOR: &str = "nvt-bevy";

/// Resumo de uma execução do `nvt-bevy`, na ordem dos campos da linha JSON.
///
/// Exigidos pelo `nvt-medir`: `pid`, `qpc_freq`, `qpc_t0`, `qpc_fim`; usados
/// quando existem: `inicio_ms`, `exe`, `prioridade`, `recursos_jogo`,
/// `primeiro_plano`. Os demais são informativos.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Resumo {
    /// Sempre [`SIMULADOR`].
    pub simulador: String,
    /// [`crate::CENA_BEVY`].
    pub cena: String,
    /// `dx12` ou `vulkan`.
    pub api: String,
    /// Nome do adaptador (GPU) que o wgpu escolheu.
    pub adaptador: String,
    /// Tempo de preparo (pipelines e aquecimento das variantes), em ms.
    pub inicio_ms: f64,
    /// Quadros desenhados na janela medida.
    pub frames: u64,
    /// Duração medida, em s.
    pub segundos: u32,
    /// Largura da superfície, em pixels.
    pub largura: u32,
    /// Altura da superfície, em pixels.
    pub altura: u32,
    /// Hz do monitor, quando o sistema informa.
    pub hz: Option<u32>,
    /// Variantes do shader do material.
    pub variantes: u32,
    /// Modo de apresentação pedido ao wgpu (`Immediate`); o efetivo só o
    /// PresentMon mostra.
    pub present_mode_pedido: String,
    /// `sem-borda`, `exclusiva` ou `janela`.
    pub janela: String,
    /// Latência máxima de quadros pedida.
    pub latencia: u32,
    /// Pipelined rendering ligado.
    pub pipeline: bool,
    /// Fração das amostras (uma por segundo) com a janela em primeiro plano.
    pub primeiro_plano: f64,
    /// Ciclo das fases, em s.
    pub ciclo: u32,
    /// Aquecimento antes do t0, em s.
    pub aquecer: u32,
    /// Semente do layout.
    pub semente: u64,
    /// Id do processo.
    pub pid: u32,
    /// Nome do executável.
    pub exe: String,
    /// Classe de prioridade do processo (`GetPriorityClass`).
    pub prioridade: u32,
    /// O Windows deu recursos de jogo (`HasExpandedResources`); `None` se a
    /// consulta falhou.
    pub recursos_jogo: Option<bool>,
    /// Frequência do QPC.
    pub qpc_freq: i64,
    /// QPC do início da janela medida.
    pub qpc_t0: i64,
    /// QPC do fim da janela medida.
    pub qpc_fim: i64,
}

/// Texto JSON com aspas e os escapes do `serde_json`.
fn texto(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", u32::from(c));
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Real JSON: a menor representação que volta ao mesmo valor, com `.0` nos
/// inteiros (`1.0`, não `1` nem `1.00`); igual ao `serde_json` para os
/// valores do resumo. Não finito vira `null`, como no `serde_json`.
fn real(x: f64) -> String {
    if x.is_finite() {
        format!("{x:?}")
    } else {
        "null".into()
    }
}

/// `null` ou o valor.
fn opcional<T: ToString>(x: Option<T>) -> String {
    x.map_or_else(|| "null".into(), |v| v.to_string())
}

/// A linha JSON do resumo (sem `\n`), com os campos na ordem de [`Resumo`].
pub fn linha_resumo(r: &Resumo) -> String {
    format!(
        concat!(
            "{{\"simulador\":{},\"cena\":{},\"api\":{},\"adaptador\":{},\"inicio_ms\":{},",
            "\"frames\":{},\"segundos\":{},\"largura\":{},\"altura\":{},\"hz\":{},",
            "\"variantes\":{},\"present_mode_pedido\":{},\"janela\":{},\"latencia\":{},",
            "\"pipeline\":{},\"primeiro_plano\":{},\"ciclo\":{},\"aquecer\":{},",
            "\"semente\":{},\"pid\":{},\"exe\":{},\"prioridade\":{},\"recursos_jogo\":{},",
            "\"qpc_freq\":{},\"qpc_t0\":{},\"qpc_fim\":{}}}"
        ),
        texto(&r.simulador),
        texto(&r.cena),
        texto(&r.api),
        texto(&r.adaptador),
        real(r.inicio_ms),
        r.frames,
        r.segundos,
        r.largura,
        r.altura,
        opcional(r.hz),
        r.variantes,
        texto(&r.present_mode_pedido),
        texto(&r.janela),
        r.latencia,
        r.pipeline,
        real(r.primeiro_plano),
        r.ciclo,
        r.aquecer,
        r.semente,
        r.pid,
        texto(&r.exe),
        r.prioridade,
        opcional(r.recursos_jogo),
        r.qpc_freq,
        r.qpc_t0,
        r.qpc_fim,
    )
}

/// Grava os quadros em `saida`: `inicio,amostra` em QPC, um por linha
/// (`\n`), com buffer.
pub fn gravar_quadros(saida: impl Write, quadros: &[(i64, i64)]) -> io::Result<()> {
    let mut w = BufWriter::new(saida);
    for (inicio, amostra) in quadros {
        writeln!(w, "{inicio},{amostra}")?;
    }
    w.flush()
}

/// Lê o registro por quadro: `inicio,amostra` em QPC (o mesmo formato que o
/// `nvt-medir` lê); linhas em branco são ignoradas.
pub fn ler_quadros(texto: &str) -> Result<Vec<(i64, i64)>, String> {
    texto
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let invalido = || format!("quadro inválido: “{l}”");
            let (a, b) = l.split_once(',').ok_or_else(invalido)?;
            Ok((
                a.trim().parse().map_err(|_| invalido())?,
                b.trim().parse().map_err(|_| invalido())?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::CENA_BEVY;

    const FIXTURE: &str = include_str!("../contrato/resumo-bevy.json");
    const EXEMPLO: &str = include_str!("../contrato/exemplo.quadros");

    /// O fixture sem a quebra de linha final (o checkout pode trazê-la como
    /// `\r\n`).
    fn fixture() -> &'static str {
        FIXTURE
            .strip_suffix('\n')
            .map(|s| s.strip_suffix('\r').unwrap_or(s))
            .expect("fixture termina com quebra de linha")
    }

    fn do_fixture() -> Resumo {
        Resumo {
            simulador: SIMULADOR.into(),
            cena: CENA_BEVY.into(),
            api: "dx12".into(),
            adaptador: "GPU de teste".into(),
            inicio_ms: 812.4,
            frames: 5321,
            segundos: 12,
            largura: 1920,
            altura: 1080,
            hz: Some(240),
            variantes: 64,
            present_mode_pedido: "Immediate".into(),
            janela: "sem-borda".into(),
            latencia: 2,
            pipeline: false,
            primeiro_plano: 1.0,
            ciclo: 6,
            aquecer: 2,
            semente: 1,
            pid: 4242,
            exe: "nvt-bevy.exe".into(),
            prioridade: 32,
            recursos_jogo: Some(false),
            qpc_freq: 10_000_000,
            qpc_t0: 123_456_789,
            qpc_fim: 243_456_789,
        }
    }

    #[test]
    fn resumo_igual_ao_fixture() {
        let r = do_fixture();
        assert_eq!(linha_resumo(&r), fixture());
        // Ida e volta pelo serde: o fixture é o que o serde gera e lê.
        assert_eq!(serde_json::from_str::<Resumo>(fixture()).unwrap(), r);
        assert_eq!(serde_json::to_string(&r).unwrap(), fixture());
    }

    #[test]
    fn igual_ao_serde() {
        let mut r = do_fixture();
        r.adaptador = "NVIDIA \"GeForce\" \\ação\n\t\u{1}\u{1f}\u{8}\u{c}\r/\u{7f}".into();
        r.exe = String::new();
        r.hz = None;
        r.recursos_jogo = None;
        r.pipeline = true;
        r.semente = u64::MAX;
        r.qpc_t0 = -5;
        for (inicio, frente) in [
            (0.0, 0.0),
            (22.3, 0.5),
            (1234.5678, 2.0 / 3.0),
            (0.1 + 0.2, 0.9),
            (1e15, 0.0001),
        ] {
            r.inicio_ms = inicio;
            r.primeiro_plano = frente;
            let linha = linha_resumo(&r);
            assert_eq!(linha, serde_json::to_string(&r).unwrap());
            assert_eq!(serde_json::from_str::<Resumo>(&linha).unwrap(), r);
        }
    }

    #[test]
    fn real_inteiro_sai_com_ponto() {
        let mut r = do_fixture();
        r.primeiro_plano = 1.0;
        assert!(linha_resumo(&r).contains("\"primeiro_plano\":1.0,"));
        r.primeiro_plano = 0.5;
        assert!(linha_resumo(&r).contains("\"primeiro_plano\":0.5,"));
        r.inicio_ms = 800.0;
        assert!(linha_resumo(&r).contains("\"inicio_ms\":800.0,"));
        r.inicio_ms = f64::NAN;
        assert!(linha_resumo(&r).contains("\"inicio_ms\":null,"));
    }

    #[test]
    fn resumo_tem_as_chaves_do_medidor() {
        let v: serde_json::Value = serde_json::from_str(&linha_resumo(&do_fixture())).unwrap();
        for chave in ["pid", "qpc_freq", "qpc_t0", "qpc_fim", "prioridade"] {
            assert!(v[chave].is_i64(), "{chave} inteiro");
        }
        for chave in ["inicio_ms", "primeiro_plano"] {
            assert!(v[chave].is_f64(), "{chave} real");
        }
        assert_eq!(v["exe"].as_str(), Some("nvt-bevy.exe"));
        assert!(v["recursos_jogo"].is_boolean());
        assert_eq!(v["pid"].as_i64(), Some(4242));
        assert_eq!(v["qpc_freq"].as_i64(), Some(10_000_000));
    }

    #[test]
    fn quadros_ida_e_volta() {
        let quadros = [(5, 6), (-1, 0), (i64::MAX, i64::MIN)];
        let mut saida = Vec::new();
        gravar_quadros(&mut saida, &quadros).unwrap();
        let texto = String::from_utf8(saida).unwrap();
        assert_eq!(texto, format!("5,6\n-1,0\n{},{}\n", i64::MAX, i64::MIN));
        assert_eq!(ler_quadros(&texto).unwrap(), quadros);

        // O exemplo: 5 pares crescentes, dentro da janela do fixture.
        let exemplo = ler_quadros(EXEMPLO).unwrap();
        assert_eq!(exemplo.len(), 5);
        assert!(
            exemplo
                .windows(2)
                .all(|p| p[0].0 < p[1].0 && p[0].1 < p[1].1)
        );
        let r = do_fixture();
        assert!(
            exemplo
                .iter()
                .all(|&(i, a)| r.qpc_t0 <= i && i <= a && a < r.qpc_fim)
        );
        let mut saida = Vec::new();
        gravar_quadros(&mut saida, &exemplo).unwrap();
        assert_eq!(
            String::from_utf8(saida).unwrap(),
            EXEMPLO.replace("\r\n", "\n")
        );

        assert!(ler_quadros("1;2").is_err());
        assert!(ler_quadros("1,x").is_err());
        assert_eq!(ler_quadros("\n 1 , 2 \r\n\n").unwrap(), [(1, 2)]);
    }

    #[test]
    fn cena_do_fixture_e_a_constante() {
        let v: serde_json::Value = serde_json::from_str(fixture()).unwrap();
        assert_eq!(v["cena"].as_str(), Some(CENA_BEVY));
        assert_eq!(v["simulador"].as_str(), Some(SIMULADOR));
    }
}
