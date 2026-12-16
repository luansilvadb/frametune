//! HAGS (agendamento de GPU acelerado por hardware) **neste boot**, só
//! leitura. O registro (`HwSchMode`) diz o que foi pedido e só vale depois de
//! reiniciar; o que vale agora está nas capacidades WDDM 2.7 da placa.

use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO,
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo,
    KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, KMTQAITYPE_WDDM_2_7_CAPS, KMTQUERYADAPTERINFOTYPE,
};

/// Fabricante PCI da NVIDIA.
const NVIDIA: u32 = 0x10DE;
/// Fabricante PCI da Microsoft (o adaptador de vídeo por software).
const MICROSOFT: u32 = 0x1414;

/// HAGS ligado agora nas placas NVIDIA; `None` = nenhuma suporta. Erro = não
/// deu para saber.
pub fn ler() -> Result<Option<bool>, String> {
    ligado(&placas(|fabricante| fabricante == NVIDIA)?)
}

/// Como [`ler`], no PC sem placa NVIDIA: vale qualquer placa (AMD, Intel...),
/// fora o adaptador por software da Microsoft. A consulta é ao Windows (WDDM),
/// sem passar pela biblioteca de fabricante nenhum.
pub fn ler_sem_nvidia() -> Result<Option<bool>, String> {
    ligado(&placas(|fabricante| fabricante != MICROSOFT)?)
}

/// Capacidades de cada placa (bit 0 = suporta, bit 1 = ligado); `None` = a
/// placa não respondeu.
fn ligado(placas: &[Option<u32>]) -> Result<Option<bool>, String> {
    if placas.is_empty() {
        return Err("nenhuma placa de vídeo para ler na lista do Windows".into());
    }
    let mut suporta = placas
        .iter()
        .flatten()
        .filter(|c| **c & 1 != 0)
        .map(|c| c & 2 != 0);
    match suporta.next() {
        Some(l) if suporta.all(|o| o == l) => Ok(Some(l)),
        Some(_) => Err("HAGS ligado em uma placa e desligado em outra".into()),
        None if placas.contains(&None) => Err("a placa não respondeu se suporta o HAGS".into()),
        None => Ok(None),
    }
}

/// Capacidades WDDM 2.7 de cada placa dos fabricantes aceitos.
fn placas(aceita: impl Fn(u32) -> bool) -> Result<Vec<Option<u32>>, String> {
    let mut pedido = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: 0,
        pAdapters: std::ptr::null_mut(),
    };
    // SAFETY: com `pAdapters` nulo a chamada só preenche `NumAdapters` (a
    // quantidade máxima), num struct nosso.
    let st = unsafe { D3DKMTEnumAdapters2(&mut pedido) };
    if st < 0 {
        return Err(format!("D3DKMTEnumAdapters2 falhou: {st:#010x}"));
    }
    let mut lista = vec![D3DKMT_ADAPTERINFO::default(); pedido.NumAdapters as usize];
    pedido.pAdapters = lista.as_mut_ptr();
    // SAFETY: `pAdapters` aponta para `NumAdapters` itens graváveis de
    // `lista`, que não é realocada enquanto a chamada roda.
    let st = unsafe { D3DKMTEnumAdapters2(&mut pedido) };
    if st < 0 {
        return Err(format!("D3DKMTEnumAdapters2 falhou: {st:#010x}"));
    }
    lista.truncate(pedido.NumAdapters as usize);
    let mut placas = Vec::new();
    for a in &lista {
        // D3DKMT_QUERY_DEVICE_IDS: índice da placa física (0), fabricante e
        // mais cinco campos.
        let ids = consultar::<7>(a.hAdapter, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS);
        if ids.is_some_and(|i| aceita(i[1])) {
            // D3DKMT_WDDM_2_7_CAPS: um u32 de bits.
            let caps = consultar::<1>(a.hAdapter, KMTQAITYPE_WDDM_2_7_CAPS);
            placas.push(caps.map(|c| c[0]));
        }
        let fechar = D3DKMT_CLOSEADAPTER {
            hAdapter: a.hAdapter,
        };
        // SAFETY: fecha uma vez o handle que a enumeração abriu para nós.
        unsafe { D3DKMTCloseAdapter(&fechar) };
    }
    Ok(placas)
}

/// Uma consulta ao adaptador, com a resposta em `N` campos de 32 bits; `None`
/// = ele não a responde.
fn consultar<const N: usize>(adaptador: u32, tipo: KMTQUERYADAPTERINFOTYPE) -> Option<[u32; N]> {
    let mut dados = [0u32; N];
    let mut consulta = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adaptador,
        Type: tipo,
        pPrivateDriverData: (&raw mut dados).cast(),
        PrivateDriverDataSize: size_of_val(&dados) as u32,
    };
    // SAFETY: `pPrivateDriverData` aponta para `dados`, gravável e vivo até o
    // fim da chamada, e `PrivateDriverDataSize` é o tamanho dele; qualquer
    // valor de 32 bits é válido. Um handle errado só devolve erro.
    (unsafe { D3DKMTQueryAdapterInfo(&mut consulta) } >= 0).then_some(dados)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_afirma_o_que_a_placa_respondeu() {
        assert_eq!(ligado(&[Some(0b1011)]), Ok(Some(true)));
        assert_eq!(ligado(&[Some(0b0001)]), Ok(Some(false)));
        // Placa sem suporte (ou que não respondeu) ao lado de uma que suporta.
        assert_eq!(ligado(&[Some(0), Some(0b0001), None]), Ok(Some(false)));
        assert_eq!(ligado(&[Some(0), Some(0)]), Ok(None));
        // Bit 1 sem o bit 0 não é suporte.
        assert_eq!(ligado(&[Some(0b0010)]), Ok(None));
        // Não dá para saber.
        assert!(ligado(&[]).is_err());
        assert!(ligado(&[Some(0), None]).is_err());
        assert!(ligado(&[Some(0b0011), Some(0b0001)]).is_err());
    }

    #[test]
    #[ignore = "lê o estado desta máquina"]
    fn le_esta_maquina() {
        println!("{:?} {:?}", ler(), ler_sem_nvidia());
    }
}
