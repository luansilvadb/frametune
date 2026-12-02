//! Sonda SOMENTE LEITURA da tela contra o driver instalado (ignorada por padrão).
//!
//! Lê o monitor principal e a cor de saída. Nada é gravado. Rodar com:
//!
//! ```text
//! cargo test -p nvt-drs --test tela_leitura -- --ignored --nocapture
//! ```

use nvt_drs::{NvApi, ler_exibicao_principal};

#[test]
#[ignore = "depende do driver NVIDIA e de um monitor"]
fn sonda_da_tela() {
    let api = NvApi::load().expect("NVAPI");
    let info = ler_exibicao_principal(&api);
    println!("principal: {info:?}");
    let id = info.display_id.expect("monitor principal na NVIDIA");
    println!("cor: {:?}", api.ler_cor(id));
}
