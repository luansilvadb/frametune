//! FrameTune instalado: tem de estar **desligado** (Desfazer tudo concluído) e
//! **fechado** durante a medição, para não regravar o driver no meio. O kit
//! nunca o religa: só lê `%ProgramData%\nv-tuner\nv-tuner.json`.

use nv_tuner::deteccao::{em_execucao, listar_processos};
use serde_json::{Value, json};

/// Recusa padrão.
const RECUSA: &str = "desligue o FrameTune instalado (Desfazer tudo) e feche-o";

/// Exe do FrameTune instalado.
const EXE_FRAMETUNE: &str = "nv-tuner.exe";

/// Confere o FrameTune instalado (sem subprocesso): estado desligado e sem
/// nada a voltar, `nv-tuner.exe` fechado e usuário que não é o SYSTEM.
/// Devolve o que leu, sem caminhos, para o `meta.json.frametune`.
pub fn conferir_frametune() -> Result<Value, String> {
    let caminho = nv_tuner::motor::estado::caminho_estado();
    let texto = match std::fs::read_to_string(&caminho) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(format!(
                "estado do FrameTune instalado ilegível ({e}): {RECUSA}"
            ));
        }
    };
    let mut lido = estado_instalado(texto.as_deref())?;
    let processos = listar_processos()
        .map_err(|e| format!("{e}: não dá para saber se o FrameTune está aberto"))?;
    if !em_execucao(&processos, &[EXE_FRAMETUNE]).is_empty() {
        return Err(format!("o FrameTune está aberto: {RECUSA}"));
    }
    if usuario_system() {
        return Err(
            "rode como o seu usuário (administrador), não como SYSTEM: os ajustes em HKCU iriam para outra conta"
                .into(),
        );
    }
    if let Value::Object(m) = &mut lido {
        m.insert("aberto".into(), Value::Bool(false));
    }
    Ok(lido)
}

/// Avalia o texto de `nv-tuner.json` (`None` = arquivo ausente). Passa
/// ausente, ou com `ligado = false`, `originais = []` e `sistema = []`.
pub(crate) fn estado_instalado(texto: Option<&str>) -> Result<Value, String> {
    let Some(texto) = texto else {
        return Ok(json!({ "estado": "ausente" }));
    };
    let v: Value = serde_json::from_str(texto)
        .map_err(|e| format!("nv-tuner.json ilegível ({e}): {RECUSA}"))?;
    let ilegivel = |campo: &str| format!("nv-tuner.json sem `{campo}` legível: {RECUSA}");
    let ligado = v
        .get("ligado")
        .and_then(Value::as_bool)
        .ok_or_else(|| ilegivel("ligado"))?;
    let originais = v
        .get("originais")
        .and_then(Value::as_array)
        .ok_or_else(|| ilegivel("originais"))?
        .len();
    // Ausente nas versões anteriores à 0.12 (sem ajustes do Windows).
    let sistema = match v.get("sistema") {
        None | Some(Value::Null) => 0,
        Some(s) => s.as_array().ok_or_else(|| ilegivel("sistema"))?.len(),
    };
    if ligado {
        return Err(format!("o FrameTune instalado está ligado: {RECUSA}"));
    }
    if originais > 0 || sistema > 0 {
        return Err(format!(
            "o Desfazer tudo não terminou ({originais} ajuste(s) do driver e {sistema} do Windows a voltar): abra o FrameTune e clique em Desfazer tudo de novo, depois feche-o"
        ));
    }
    Ok(json!({
        "estado": "desligado",
        "formato": v.get("formato").cloned().unwrap_or(Value::Null),
        "ligado": false,
        "originais": originais,
        "sistema": sistema,
        "tela_pendente": v.get("tela").is_some_and(|t| !t.is_null()),
    }))
}

/// O processo roda como SYSTEM (ou conta de máquina)?
fn usuario_system() -> bool {
    std::env::var("USERNAME").is_ok_and(|u| u.ends_with('$') || u.eq_ignore_ascii_case("SYSTEM"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn estado_instalado_aceita_so_desligado_e_vazio() {
        // Ausente: nunca instalado ou nunca aberto.
        let v = estado_instalado(None).unwrap();
        assert_eq!(v["estado"], "ausente");

        // Desfazer tudo concluído.
        let ok = r#"{"formato":1,"ligado":false,"preferencias":{"limite_fps":null},"originais":[],"perfis_criados":["X"],"tela":null,"sistema":[]}"#;
        let v = estado_instalado(Some(ok)).unwrap();
        assert_eq!(v["estado"], "desligado");
        assert_eq!(v["ligado"], false);
        assert_eq!(v["originais"], 0);
        assert_eq!(v["sistema"], 0);
        assert_eq!(v["tela_pendente"], false);
        // Sem caminhos nem perfis no que vai para o meta.
        assert!(!v.to_string().contains("perfis_criados"));

        // Versão sem `sistema` (0.11).
        let antigo = r#"{"formato":1,"ligado":false,"preferencias":{"limite_fps":null},"originais":[],"perfis_criados":[],"tela":null}"#;
        assert!(estado_instalado(Some(antigo)).is_ok());

        // Ligado: recusa (o kit nunca religa nem desliga).
        let ligado = r#"{"formato":1,"ligado":true,"preferencias":{"limite_fps":null},"originais":[],"perfis_criados":[],"tela":null,"sistema":[]}"#;
        let e = estado_instalado(Some(ligado)).unwrap_err();
        assert!(e.contains("Desfazer tudo"), "{e}");

        // Desligado com originais: o Desfazer tudo não terminou.
        let com_originais = r#"{"formato":1,"ligado":false,"preferencias":{"limite_fps":null},"originais":[{"perfil":{"tipo":"Base"},"id":1,"valor":null}],"perfis_criados":[],"tela":null,"sistema":[]}"#;
        let e = estado_instalado(Some(com_originais)).unwrap_err();
        assert!(e.contains("Desfazer tudo não terminou"), "{e}");
        let com_sistema = r#"{"formato":1,"ligado":false,"originais":[],"sistema":[{}]}"#;
        let e = estado_instalado(Some(com_sistema)).unwrap_err();
        assert!(e.contains("Desfazer tudo não terminou"), "{e}");

        // Ilegível.
        assert!(estado_instalado(Some("{lixo")).is_err());
        assert!(estado_instalado(Some(r#"{"ligado":"não"}"#)).is_err());
        assert!(estado_instalado(Some(r#"{"ligado":false}"#)).is_err());
    }
}
