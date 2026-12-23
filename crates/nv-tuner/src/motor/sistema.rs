//! Ajustes do Windows (`[[sistema]]` do catálogo): um valor no registro,
//! DWORD ou item `nome=valor;` dentro de um REG_SZ.
//!
//! Alguns só corrigem um valor que faz mal (`ruim` no catálogo): ausente ou
//! bom, o app não mexe; a correção grava o valor da regra ou apaga o valor.
//!
//! Os do adaptador de vídeo valem em cada subchave NVIDIA da classe de vídeo
//! ([`adaptadores_nvidia`]). O app nunca cria uma: se ela sumiu ou hoje é de
//! outra placa, não há o que devolver.
//!
//! Mesmo contrato do driver e da tela: o valor original vai para o
//! [`Estado`] antes de qualquer gravação, a gravação é conferida relendo, um
//! ajuste que saiu do plano volta ao original, e o **Desfazer tudo** volta
//! todos. Chaves que o app criou são apagadas no Desfazer (se ficarem
//! vazias). Num REG_SZ, os itens que mudaram depois do app ficam como estão.
//!
//! HKLM vale para a máquina e a tarefa do logon grava. HKCU só pode ser
//! gravado na sessão do usuário (a janela): a tarefa do logon roda como
//! SYSTEM e o HKCU dela é outro.

use serde::{Deserialize, Serialize};

use super::estado::Estado;
use super::{Jogo, Resultado};
use crate::nucleo::catalogo::{
    CHAVE_CLASSE_VIDEO, CHAVE_HAGS, Correcao, MARCADOR_EXE, MARCADOR_GPU_NVIDIA, Raiz, VALOR_HAGS,
};
use crate::nucleo::{Catalogo, EstadoHags, Plan};

/// Onde fica um ajuste no registro.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub raiz: Raiz,
    pub chave: String,
    pub valor: String,
    /// Item dentro de um REG_SZ; `None` = DWORD.
    pub item: Option<String>,
}

impl Local {
    /// Mesmo lugar (o registro não diferencia maiúsculas).
    pub fn mesmo(&self, o: &Local) -> bool {
        self.raiz == o.raiz
            && self.chave.eq_ignore_ascii_case(&o.chave)
            && self.valor.eq_ignore_ascii_case(&o.valor)
            && match (&self.item, &o.item) {
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                (None, None) => true,
                _ => false,
            }
    }

    fn eh_hags(&self) -> bool {
        self.raiz == Raiz::Hklm
            && self.chave.eq_ignore_ascii_case(CHAVE_HAGS)
            && self.valor.eq_ignore_ascii_case(VALOR_HAGS)
    }

    /// Fica na subchave de um adaptador de vídeo.
    fn eh_adaptador(&self) -> bool {
        self.raiz == Raiz::Hklm
            && self
                .chave
                .get(..CHAVE_CLASSE_VIDEO.len())
                .is_some_and(|c| c.eq_ignore_ascii_case(CHAVE_CLASSE_VIDEO))
    }

    pub fn descricao(&self) -> String {
        let raiz = match self.raiz {
            Raiz::Hklm => "HKLM",
            Raiz::Hkcu => "HKCU",
        };
        match &self.item {
            Some(i) => format!(r"{raiz}\{}\{} ({i})", self.chave, self.valor),
            None => format!(r"{raiz}\{}\{}", self.chave, self.valor),
        }
    }
}

/// Valor antes do app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anterior {
    /// DWORD; `None` = não existia.
    Dword(Option<u32>),
    /// O REG_SZ inteiro (com os outros itens); `None` = não existia.
    Texto(Option<String>),
}

/// Original de um ajuste do Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalSistema {
    pub local: Local,
    pub anterior: Anterior,
    /// Chaves que não existiam e o app criou, da mais funda para a raiz.
    pub criadas: Vec<String>,
}

/// Um ajuste pendente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AjusteSistema {
    /// Nome no catálogo.
    pub setting: String,
    pub local: Local,
    /// Valor atual (`None` = não existe).
    pub de: Option<u32>,
    /// `None` = apagar o valor.
    pub para: Option<u32>,
}

impl AjusteSistema {
    pub fn descricao(&self) -> String {
        let local = self.local.descricao();
        match self.para {
            Some(v) => format!("{local} = {v}"),
            None => format!("{local}: apagar (volta ao padrão do Windows)"),
        }
    }
}

/// Acesso ao registro.
pub trait Sistema {
    fn ler_dword(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<u32>, String>;
    fn ler_texto(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<String>, String>;
    /// Grava, criando a chave se precisar.
    fn gravar_dword(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: u32,
    ) -> Result<(), String>;
    fn gravar_texto(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: &str,
    ) -> Result<(), String>;
    /// Os dados de um REG_MULTI_SZ, em UTF-16 e com os terminadores.
    fn ler_multi(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<Vec<u16>>, String>;
    fn gravar_multi(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: &[u16],
    ) -> Result<(), String>;
    /// Nomes das subchaves; chave que não existe não tem nenhuma.
    fn subchaves(&self, raiz: Raiz, chave: &str) -> Result<Vec<String>, String>;
    /// Apaga o valor; não existir não é erro.
    fn apagar_valor(&mut self, raiz: Raiz, chave: &str, valor: &str) -> Result<(), String>;
    fn chave_existe(&self, raiz: Raiz, chave: &str) -> bool;
    /// Apaga a chave se ela existir e estiver vazia.
    fn apagar_chave_vazia(&mut self, raiz: Raiz, chave: &str) -> Result<(), String>;
    /// O HKCU é o do usuário da sessão? (Falso na tarefa do logon.)
    fn hkcu_do_usuario(&self) -> bool;
}

/// A subchave é de um adaptador NVIDIA: o ID do dispositivo tem o fornecedor
/// PCI 10DE, ou o driver dele é da NVIDIA.
fn adaptador_nvidia<S: Sistema>(s: &S, chave: &str) -> Result<bool, String> {
    let dispositivo = s.ler_texto(Raiz::Hklm, chave, "MatchingDeviceId")?;
    if dispositivo.is_some_and(|d| d.to_ascii_lowercase().contains("ven_10de")) {
        return Ok(true);
    }
    Ok(s.ler_texto(Raiz::Hklm, chave, "ProviderName")?
        .is_some_and(|p| p.eq_ignore_ascii_case("NVIDIA")))
}

/// Subchaves (`0000`, `0001`…) dos adaptadores NVIDIA na classe de vídeo. A
/// classe tem outras (`Configuration`, `Properties`), que ficam de fora, e um
/// adaptador que não dá para ler também.
pub fn adaptadores_nvidia<S: Sistema>(s: &S) -> Result<Vec<String>, String> {
    Ok(s.subchaves(Raiz::Hklm, CHAVE_CLASSE_VIDEO)?
        .into_iter()
        .filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()))
        .filter(|n| adaptador_nvidia(s, &format!(r"{CHAVE_CLASSE_VIDEO}\{n}")) == Ok(true))
        .collect())
}

/// O lugar é de um adaptador que sumiu ou hoje é de outra placa (driver
/// reinstalado, placa trocada): não há o que devolver.
fn sem_o_adaptador<S: Sistema>(s: &S, l: &Local) -> Result<bool, String> {
    Ok(l.eh_adaptador() && !adaptador_nvidia(s, &l.chave)?)
}

/// Os textos não vazios de um REG_MULTI_SZ.
pub fn textos_multi(dado: &[u16]) -> Vec<String> {
    dado.split(|&c| c == 0)
        .filter(|t| !t.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// Os dados de um REG_MULTI_SZ com estes textos.
pub fn multi(textos: &[&str]) -> Vec<u16> {
    textos
        .iter()
        .flat_map(|t| t.encode_utf16().chain([0]))
        .chain([0])
        .collect()
}

/// Itens `nome=valor;` de um REG_SZ, na ordem.
pub fn itens(texto: &str) -> Vec<(String, String)> {
    texto
        .split(';')
        .filter_map(|p| {
            let p = p.trim();
            if p.is_empty() {
                return None;
            }
            let (n, v) = p.split_once('=').unwrap_or((p, ""));
            Some((n.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// `texto` com o item `nome` igual a `valor`, preservando os outros e a
/// ordem; um item novo vai para o fim.
pub fn com_item(texto: &str, nome: &str, valor: &str) -> String {
    let mut v = itens(texto);
    match v.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(nome)) {
        Some(x) => valor.clone_into(&mut x.1),
        None => v.push((nome.to_owned(), valor.to_owned())),
    }
    montar(&v)
}

fn montar(itens: &[(String, String)]) -> String {
    itens.iter().map(|(n, x)| format!("{n}={x};")).collect()
}

fn item_de(texto: &str, nome: &str) -> Option<String> {
    itens(texto)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(nome))
        .map(|(_, v)| v)
}

/// O texto a gravar para desfazer um item (`None` = apagar o valor). Se só ele
/// mudou desde o app, volta o original exato; se outros itens mudaram depois,
/// eles ficam como estão e só o item volta.
fn texto_restaurado(atual: Option<&str>, original: Option<&str>, item: &str) -> Option<String> {
    let outros = |t: Option<&str>| {
        let mut v = t.map(itens).unwrap_or_default();
        v.retain(|(n, _)| !n.eq_ignore_ascii_case(item));
        v
    };
    match atual {
        Some(a) if outros(Some(a)) != outros(original) => {
            let novo = match original.and_then(|t| item_de(t, item)) {
                Some(v) => com_item(a, item, &v),
                None => montar(&outros(Some(a))),
            };
            (!novo.is_empty()).then_some(novo)
        }
        _ => original.map(str::to_owned),
    }
}

fn ler<S: Sistema>(s: &S, l: &Local) -> Result<Option<u32>, String> {
    match &l.item {
        None => s.ler_dword(l.raiz, &l.chave, &l.valor),
        Some(i) => Ok(s
            .ler_texto(l.raiz, &l.chave, &l.valor)?
            .and_then(|t| item_de(&t, i))
            .and_then(|v| v.parse().ok())),
    }
}

/// `None` apaga o valor.
fn gravar<S: Sistema>(s: &mut S, l: &Local, v: Option<u32>) -> Result<(), String> {
    match (&l.item, v) {
        (None, Some(v)) => s.gravar_dword(l.raiz, &l.chave, &l.valor, v),
        (None, None) => s.apagar_valor(l.raiz, &l.chave, &l.valor),
        // O catálogo não deixa: apagar o valor levaria os outros itens junto.
        (Some(i), None) => Err(format!("o item {i} não pode ser apagado")),
        (Some(i), Some(v)) => {
            let atual = s.ler_texto(l.raiz, &l.chave, &l.valor)?.unwrap_or_default();
            s.gravar_texto(
                l.raiz,
                &l.chave,
                &l.valor,
                &com_item(&atual, i, &v.to_string()),
            )
        }
    }
}

fn anterior<S: Sistema>(s: &S, l: &Local) -> Result<Anterior, String> {
    Ok(match &l.item {
        None => Anterior::Dword(s.ler_dword(l.raiz, &l.chave, &l.valor)?),
        Some(_) => Anterior::Texto(s.ler_texto(l.raiz, &l.chave, &l.valor)?),
    })
}

/// Chaves de `chave` para cima que ainda não existem (da mais funda à raiz).
pub fn ausentes<S: Sistema>(s: &S, raiz: Raiz, chave: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut atual = chave.to_owned();
    while !s.chave_existe(raiz, &atual) {
        v.push(atual.clone());
        match atual.rsplit_once('\\') {
            Some((pai, _)) => atual = pai.to_owned(),
            None => break,
        }
    }
    v
}

fn restaurar<S: Sistema>(s: &mut S, o: &OriginalSistema) -> Result<(), String> {
    let l = &o.local;
    if sem_o_adaptador(s, l)? {
        return Ok(());
    }
    match &o.anterior {
        Anterior::Dword(Some(v)) => s.gravar_dword(l.raiz, &l.chave, &l.valor, *v)?,
        Anterior::Dword(None) => apagar_se_houver(s, l)?,
        Anterior::Texto(t) => {
            let novo = match &l.item {
                Some(i) => {
                    let atual = s.ler_texto(l.raiz, &l.chave, &l.valor)?;
                    texto_restaurado(atual.as_deref(), t.as_deref(), i)
                }
                None => t.clone(),
            };
            match novo {
                Some(t) => s.gravar_texto(l.raiz, &l.chave, &l.valor, &t)?,
                None => apagar_se_houver(s, l)?,
            }
        }
    }
    for c in &o.criadas {
        s.apagar_chave_vazia(l.raiz, c)?;
    }
    Ok(())
}

fn apagar_se_houver<S: Sistema>(s: &mut S, l: &Local) -> Result<(), String> {
    if s.chave_existe(l.raiz, &l.chave) {
        s.apagar_valor(l.raiz, &l.chave, &l.valor)?;
    }
    Ok(())
}

/// O original voltou? Num REG_SZ com item, só o item é do app.
fn restaurado<S: Sistema>(s: &S, o: &OriginalSistema) -> Result<bool, String> {
    let l = &o.local;
    if sem_o_adaptador(s, l)? {
        return Ok(true);
    }
    Ok(match &o.anterior {
        Anterior::Dword(v) => s.ler_dword(l.raiz, &l.chave, &l.valor)? == *v,
        Anterior::Texto(t) => {
            let atual = s.ler_texto(l.raiz, &l.chave, &l.valor)?;
            match &l.item {
                Some(i) => {
                    atual.and_then(|a| item_de(&a, i)) == t.as_deref().and_then(|t| item_de(t, i))
                }
                None => atual == *t,
            }
        }
    })
}

/// Executável seguro para entrar numa chave do registro.
fn exe_valido(exe: &str) -> bool {
    !exe.is_empty()
        && exe.len() <= 260
        && !exe.contains(['\\', '/', ':'])
        && !exe.chars().any(char::is_control)
        && exe.to_ascii_lowercase().ends_with(".exe")
}

/// Um ajuste que o plano quer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Desejado {
    pub setting: String,
    pub local: Local,
    pub valor: u32,
    /// Só corrige o valor ruim.
    pub correcao: Option<Correcao>,
}

/// Ajustes que o plano quer. Um mesmo lugar fica com o primeiro (o global vem
/// antes; jogos em ordem).
pub fn desejados(plano: &Plan, cat: &Catalogo, jogos: &[Jogo]) -> Vec<Desejado> {
    let mut v: Vec<Desejado> = Vec::new();
    let mut por_ajuste = |setting: &str, exe: Option<&str>, valor: u32| {
        let Some(reg) = cat.get(setting).and_then(|d| d.registro.as_ref()) else {
            return;
        };
        let chave = match (reg.por_jogo, exe) {
            (false, None) => reg.chave.clone(),
            (true, Some(e)) if exe_valido(e) => reg.chave.replace(MARCADOR_EXE, e),
            _ => return,
        };
        let l = Local {
            raiz: reg.raiz,
            chave,
            valor: reg.valor.clone(),
            item: reg.item.clone(),
        };
        if !v.iter().any(|d| d.local.mesmo(&l)) {
            v.push(Desejado {
                setting: setting.to_owned(),
                local: l,
                valor,
                correcao: reg.correcao.clone(),
            });
        }
    };
    for m in &plano.sistema_global {
        por_ajuste(&m.setting, None, m.valor);
    }
    for (perfil, ms) in &plano.sistema_por_jogo {
        let Some(j) = jogos.iter().find(|j| j.perfil == *perfil) else {
            continue;
        };
        for m in ms {
            por_ajuste(&m.setting, Some(&j.exe), m.valor);
        }
    }
    v
}

/// O que falta gravar e o que saiu do plano. Fora da sessão do usuário, o
/// HKCU fica de fora (nem grava nem volta).
///
/// O HAGS muda só ao reiniciar, e o registro pode não ter o valor com ele já
/// ligado: só se grava com ele desligado neste boot (`hags`). Sem saber o
/// estado dele, nem grava nem volta.
pub fn planejar<S: Sistema>(
    s: &S,
    plano: &Plan,
    cat: &Catalogo,
    jogos: &[Jogo],
    estado: &Estado,
    hags: EstadoHags,
) -> Result<(Vec<AjusteSistema>, Vec<OriginalSistema>), String> {
    let usuario = s.hkcu_do_usuario();
    let alcanca = |l: &Local| l.raiz == Raiz::Hklm || usuario;
    let adaptadores = adaptadores_nvidia(s);
    // O do adaptador vira um por placa NVIDIA.
    let desejados: Vec<Desejado> = desejados(plano, cat, jogos)
        .into_iter()
        .flat_map(|d| {
            if !d.local.chave.contains(MARCADOR_GPU_NVIDIA) {
                return vec![d];
            }
            adaptadores
                .iter()
                .flatten()
                .map(|n| {
                    let mut d = d.clone();
                    d.local.chave = d.local.chave.replace(MARCADOR_GPU_NVIDIA, n);
                    d
                })
                .collect()
        })
        .collect();
    let mut ajustes = Vec::new();
    for d in &desejados {
        if !alcanca(&d.local) || (d.local.eh_hags() && hags != EstadoHags::Desligado) {
            continue;
        }
        let (de, para) = match &d.correcao {
            None => {
                let de = ler(s, &d.local)?;
                if de == Some(d.valor) {
                    continue;
                }
                (de, Some(d.valor))
            }
            // Sem conseguir ler (outro tipo no registro, por exemplo), não se
            // sabe se é ruim: não mexe.
            Some(c) => match ler(s, &d.local) {
                Ok(Some(v)) if c.ruim.pega(v) => (Some(v), (!c.apagar).then_some(d.valor)),
                _ => continue,
            },
        };
        ajustes.push(AjusteSistema {
            setting: d.setting.clone(),
            local: d.local.clone(),
            de,
            para,
        });
    }
    let reverter = estado
        .sistema
        .iter()
        .filter(|o| alcanca(&o.local))
        .filter(|o| !o.local.eh_hags() || hags != EstadoHags::Desconhecido)
        // Sem saber quais são os adaptadores, nada deles volta.
        .filter(|o| !o.local.eh_adaptador() || adaptadores.is_ok())
        .filter(|o| !desejados.iter().any(|d| d.local.mesmo(&o.local)))
        .cloned()
        .collect();
    Ok((ajustes, reverter))
}

/// Grava os ajustes e volta os que saíram do plano, conferindo relendo.
/// Desligado, não faz nada.
///
/// `persistir` é chamado com os originais já registrados **antes** de
/// qualquer gravação, e de novo no fim.
pub fn aplicar<S: Sistema>(
    s: &mut S,
    estado: &mut Estado,
    ajustes: &[AjusteSistema],
    reverter: &[OriginalSistema],
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    if !estado.ligado || (ajustes.is_empty() && reverter.is_empty()) {
        return Ok(r);
    }
    // 1. Originais, antes de mexer.
    for a in ajustes {
        if !estado.sistema.iter().any(|o| o.local.mesmo(&a.local)) {
            estado.sistema.push(OriginalSistema {
                local: a.local.clone(),
                anterior: anterior(s, &a.local)?,
                criadas: ausentes(s, a.local.raiz, &a.local.chave),
            });
        }
    }
    persistir(estado)?;
    // 2. Gravações, conferidas relendo.
    for a in ajustes {
        match gravar(s, &a.local, a.para) {
            Ok(()) if ler(s, &a.local)? == a.para => r.confirmadas += 1,
            Ok(()) => r
                .falhas
                .push(format!("{}: não confirmado na releitura", a.descricao())),
            Err(e) => r.falhas.push(format!("{}: {e}", a.descricao())),
        }
    }
    // 3. O que saiu do plano volta ao original.
    for o in reverter {
        match restaurar(s, o).and_then(|()| restaurado(s, o)) {
            Ok(true) => {
                r.confirmadas += 1;
                estado.sistema.retain(|x| !x.local.mesmo(&o.local));
            }
            Ok(false) => r
                .falhas
                .push(format!("{}: não voltou ao original", o.local.descricao())),
            Err(e) => r
                .falhas
                .push(format!("voltar {}: {e}", o.local.descricao())),
        }
    }
    persistir(estado)?;
    Ok(r)
}

/// Desfazer: volta todos os ajustes do Windows ao original. O que não voltou
/// (ou o HKCU fora da sessão do usuário) continua registrado.
pub fn desfazer<S: Sistema>(
    s: &mut S,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    if estado.sistema.is_empty() {
        return Ok(r);
    }
    let usuario = s.hkcu_do_usuario();
    for o in estado.sistema.clone() {
        if o.local.raiz == Raiz::Hkcu && !usuario {
            r.falhas.push(format!(
                "{}: só volta na sessão do usuário",
                o.local.descricao()
            ));
            continue;
        }
        match restaurar(s, &o).and_then(|()| restaurado(s, &o)) {
            Ok(true) => {
                r.confirmadas += 1;
                estado.sistema.retain(|x| !x.local.mesmo(&o.local));
            }
            Ok(false) => r
                .falhas
                .push(format!("{}: não voltou ao original", o.local.descricao())),
            Err(e) => r
                .falhas
                .push(format!("voltar {}: {e}", o.local.descricao())),
        }
    }
    persistir(estado)?;
    Ok(r)
}

/// [`Sistema`] real, sobre o registro do Windows.
pub struct SistemaReal {
    usuario: bool,
}

impl SistemaReal {
    /// `usuario`: o processo roda na sessão do usuário (a janela), e o HKCU
    /// é o dele.
    pub fn new(usuario: bool) -> Self {
        Self { usuario }
    }
}

fn raiz_real(r: Raiz) -> winreg::RegKey {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    winreg::RegKey::predef(match r {
        Raiz::Hklm => HKEY_LOCAL_MACHINE,
        Raiz::Hkcu => HKEY_CURRENT_USER,
    })
}

fn nao_existe(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound
}

impl Sistema for SistemaReal {
    fn ler_dword(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<u32>, String> {
        let k = match raiz_real(raiz).open_subkey_with_flags(chave, winreg::enums::KEY_READ) {
            Ok(k) => k,
            Err(e) if nao_existe(&e) => return Ok(None),
            Err(e) => return Err(format!("{chave}: {e}")),
        };
        match k.get_value::<u32, _>(valor) {
            Ok(v) => Ok(Some(v)),
            Err(e) if nao_existe(&e) => Ok(None),
            Err(e) => Err(format!(r"{chave}\{valor}: {e}")),
        }
    }

    fn ler_texto(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<String>, String> {
        let k = match raiz_real(raiz).open_subkey_with_flags(chave, winreg::enums::KEY_READ) {
            Ok(k) => k,
            Err(e) if nao_existe(&e) => return Ok(None),
            Err(e) => return Err(format!("{chave}: {e}")),
        };
        match k.get_value::<String, _>(valor) {
            Ok(v) => Ok(Some(v)),
            Err(e) if nao_existe(&e) => Ok(None),
            Err(e) => Err(format!(r"{chave}\{valor}: {e}")),
        }
    }

    fn gravar_dword(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: u32,
    ) -> Result<(), String> {
        let (k, _) = raiz_real(raiz)
            .create_subkey(chave)
            .map_err(|e| format!("{chave}: {e}"))?;
        k.set_value(valor, &dado)
            .map_err(|e| format!(r"{chave}\{valor}: {e}"))
    }

    fn gravar_texto(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: &str,
    ) -> Result<(), String> {
        let (k, _) = raiz_real(raiz)
            .create_subkey(chave)
            .map_err(|e| format!("{chave}: {e}"))?;
        k.set_value(valor, &dado)
            .map_err(|e| format!(r"{chave}\{valor}: {e}"))
    }

    fn ler_multi(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<Vec<u16>>, String> {
        let k = match raiz_real(raiz).open_subkey_with_flags(chave, winreg::enums::KEY_READ) {
            Ok(k) => k,
            Err(e) if nao_existe(&e) => return Ok(None),
            Err(e) => return Err(format!("{chave}: {e}")),
        };
        match k.get_raw_value(valor) {
            Ok(v) if v.vtype == winreg::enums::REG_MULTI_SZ && v.bytes.len() % 2 == 0 => Ok(Some(
                v.bytes
                    .chunks_exact(2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect(),
            )),
            Ok(_) => Err(format!(r"{chave}\{valor}: não é um REG_MULTI_SZ")),
            Err(e) if nao_existe(&e) => Ok(None),
            Err(e) => Err(format!(r"{chave}\{valor}: {e}")),
        }
    }

    fn gravar_multi(
        &mut self,
        raiz: Raiz,
        chave: &str,
        valor: &str,
        dado: &[u16],
    ) -> Result<(), String> {
        let (k, _) = raiz_real(raiz)
            .create_subkey(chave)
            .map_err(|e| format!("{chave}: {e}"))?;
        let dado = winreg::RegValue {
            bytes: dado.iter().flat_map(|c| c.to_le_bytes()).collect(),
            vtype: winreg::enums::REG_MULTI_SZ,
        };
        k.set_raw_value(valor, &dado)
            .map_err(|e| format!(r"{chave}\{valor}: {e}"))
    }

    fn subchaves(&self, raiz: Raiz, chave: &str) -> Result<Vec<String>, String> {
        let k = match raiz_real(raiz).open_subkey_with_flags(chave, winreg::enums::KEY_READ) {
            Ok(k) => k,
            Err(e) if nao_existe(&e) => return Ok(Vec::new()),
            Err(e) => return Err(format!("{chave}: {e}")),
        };
        k.enum_keys()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{chave}: {e}"))
    }

    fn apagar_valor(&mut self, raiz: Raiz, chave: &str, valor: &str) -> Result<(), String> {
        let k = match raiz_real(raiz).open_subkey_with_flags(chave, winreg::enums::KEY_SET_VALUE) {
            Ok(k) => k,
            Err(e) if nao_existe(&e) => return Ok(()),
            Err(e) => return Err(format!("{chave}: {e}")),
        };
        match k.delete_value(valor) {
            Err(e) if !nao_existe(&e) => Err(format!(r"{chave}\{valor}: {e}")),
            _ => Ok(()),
        }
    }

    fn chave_existe(&self, raiz: Raiz, chave: &str) -> bool {
        raiz_real(raiz)
            .open_subkey_with_flags(chave, winreg::enums::KEY_READ)
            .is_ok()
    }

    fn apagar_chave_vazia(&mut self, raiz: Raiz, chave: &str) -> Result<(), String> {
        let r = raiz_real(raiz);
        let Ok(k) = r.open_subkey_with_flags(chave, winreg::enums::KEY_READ) else {
            return Ok(());
        };
        let vazia = k.enum_keys().next().is_none() && k.enum_values().next().is_none();
        drop(k);
        if !vazia {
            return Ok(());
        }
        match r.delete_subkey(chave) {
            Err(e) if !nao_existe(&e) => Err(format!("apagar {chave}: {e}")),
            _ => Ok(()),
        }
    }

    fn hkcu_do_usuario(&self) -> bool {
        self.usuario
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use std::collections::BTreeMap;

    use super::*;
    use crate::motor::{self, falso::DriverFalso};
    use crate::nucleo::plan::Origem;
    use crate::nucleo::{BaseJogos, Capabilities, ConjuntoRegras, SettingChange, avaliar};

    /// Registro em memória: (raiz, chave em minúsculas) → valores.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct SistemaFalso {
        pub(crate) chaves: BTreeMap<(Raiz, String), BTreeMap<String, Dado>>,
        sistema: bool,
        pub(crate) gravacoes: usize,
        /// Enumerar subchaves falha.
        sem_enumerar: bool,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub(crate) enum Dado {
        Dword(u32),
        Texto(String),
        Multi(Vec<u16>),
    }

    impl SistemaFalso {
        /// Como a tarefa do logon o vê (SYSTEM).
        pub(crate) fn como_system() -> Self {
            Self {
                sistema: true,
                ..Self::default()
            }
        }
        fn chave(raiz: Raiz, c: &str) -> (Raiz, String) {
            (raiz, c.to_lowercase())
        }
        fn criar(&mut self, raiz: Raiz, chave: &str) {
            // Cria a chave e as de cima.
            let mut atual = chave.to_owned();
            loop {
                self.chaves.entry(Self::chave(raiz, &atual)).or_default();
                match atual.rsplit_once('\\') {
                    Some((pai, _)) => atual = pai.to_owned(),
                    None => break,
                }
            }
        }
        fn valor(&self, raiz: Raiz, chave: &str, v: &str) -> Option<&Dado> {
            self.chaves
                .get(&Self::chave(raiz, chave))
                .and_then(|m| m.get(&v.to_lowercase()))
        }
    }

    impl Sistema for SistemaFalso {
        fn ler_dword(&self, raiz: Raiz, chave: &str, valor: &str) -> Result<Option<u32>, String> {
            match self.valor(raiz, chave, valor) {
                Some(Dado::Dword(v)) => Ok(Some(*v)),
                Some(_) => Err(format!(r"{chave}\{valor}: não é DWORD")),
                None => Ok(None),
            }
        }
        fn ler_texto(
            &self,
            raiz: Raiz,
            chave: &str,
            valor: &str,
        ) -> Result<Option<String>, String> {
            match self.valor(raiz, chave, valor) {
                Some(Dado::Texto(v)) => Ok(Some(v.clone())),
                Some(_) => Err(format!(r"{chave}\{valor}: não é texto")),
                None => Ok(None),
            }
        }
        fn gravar_dword(
            &mut self,
            raiz: Raiz,
            chave: &str,
            valor: &str,
            dado: u32,
        ) -> Result<(), String> {
            self.criar(raiz, chave);
            self.gravacoes += 1;
            self.chaves
                .get_mut(&Self::chave(raiz, chave))
                .unwrap()
                .insert(valor.to_lowercase(), Dado::Dword(dado));
            Ok(())
        }
        fn gravar_texto(
            &mut self,
            raiz: Raiz,
            chave: &str,
            valor: &str,
            dado: &str,
        ) -> Result<(), String> {
            self.criar(raiz, chave);
            self.gravacoes += 1;
            self.chaves
                .get_mut(&Self::chave(raiz, chave))
                .unwrap()
                .insert(valor.to_lowercase(), Dado::Texto(dado.to_owned()));
            Ok(())
        }
        fn ler_multi(
            &self,
            raiz: Raiz,
            chave: &str,
            valor: &str,
        ) -> Result<Option<Vec<u16>>, String> {
            match self.valor(raiz, chave, valor) {
                Some(Dado::Multi(v)) => Ok(Some(v.clone())),
                Some(_) => Err(format!(r"{chave}\{valor}: não é um REG_MULTI_SZ")),
                None => Ok(None),
            }
        }
        fn gravar_multi(
            &mut self,
            raiz: Raiz,
            chave: &str,
            valor: &str,
            dado: &[u16],
        ) -> Result<(), String> {
            self.criar(raiz, chave);
            self.gravacoes += 1;
            self.chaves
                .get_mut(&Self::chave(raiz, chave))
                .unwrap()
                .insert(valor.to_lowercase(), Dado::Multi(dado.to_vec()));
            Ok(())
        }
        fn subchaves(&self, raiz: Raiz, chave: &str) -> Result<Vec<String>, String> {
            if self.sem_enumerar {
                return Err(format!("{chave}: acesso negado"));
            }
            let prefixo = format!("{}\\", chave.to_lowercase());
            let mut v: Vec<String> = self
                .chaves
                .keys()
                .filter(|(r, _)| *r == raiz)
                .filter_map(|(_, c)| c.strip_prefix(&prefixo)?.split('\\').next())
                .map(str::to_owned)
                .collect();
            v.dedup();
            Ok(v)
        }
        fn apagar_valor(&mut self, raiz: Raiz, chave: &str, valor: &str) -> Result<(), String> {
            if let Some(m) = self.chaves.get_mut(&Self::chave(raiz, chave)) {
                m.remove(&valor.to_lowercase());
            }
            Ok(())
        }
        fn chave_existe(&self, raiz: Raiz, chave: &str) -> bool {
            self.chaves.contains_key(&Self::chave(raiz, chave))
        }
        fn apagar_chave_vazia(&mut self, raiz: Raiz, chave: &str) -> Result<(), String> {
            let k = Self::chave(raiz, chave);
            let prefixo = format!("{}\\", k.1);
            let tem_filha = self
                .chaves
                .keys()
                .any(|(r, c)| *r == raiz && c.starts_with(&prefixo));
            if self.chaves.get(&k).is_some_and(BTreeMap::is_empty) && !tem_filha {
                self.chaves.remove(&k);
            }
            Ok(())
        }
        fn hkcu_do_usuario(&self) -> bool {
            !self.sistema
        }
    }

    /// Para os testes dos outros ajustes.
    const HAGS: EstadoHags = EstadoHags::Desconhecido;

    const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";

    fn catalogo() -> Catalogo {
        Catalogo::from_toml(
            "settings.toml",
            r#"
versao_schema = 1

[[sistema]]
nome = "prioridade_cpu"
descricao = "teste"
raiz = "hklm"
chave = 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}\PerfOptions'
valor = "CpuPriorityClass"
por_jogo = true
valores = { normal = 2, alta = 3 }
"#,
        )
        .unwrap()
    }

    fn mudanca(setting: &str, valor: u32) -> SettingChange {
        SettingChange {
            setting: setting.into(),
            id: 0,
            valor,
            valor_nome: None,
            valor_anterior: None,
            origem: Origem::Regra { id: "r".into() },
            explicacao: String::new(),
        }
    }

    fn jogo(perfil: &str, exe: &str) -> Jogo {
        Jogo {
            nome: perfil.into(),
            exe: exe.into(),
            perfil: perfil.into(),
            criar: false,
            fatos: crate::nucleo::GameFacts::default(),
        }
    }

    fn plano_cs2() -> (Plan, Vec<Jogo>) {
        let mut p = Plan::default();
        p.sistema_por_jogo.insert(
            "Counter-Strike 2".into(),
            vec![mudanca("prioridade_cpu", 3)],
        );
        (p, vec![jogo("Counter-Strike 2", "cs2.exe")])
    }

    fn ok(_: &Estado) -> Result<(), String> {
        Ok(())
    }

    fn chave_cs2() -> String {
        format!(r"{IFEO}\cs2.exe\PerfOptions")
    }

    #[test]
    fn grava_conferido_e_desfazer_apaga_as_chaves_criadas() {
        let mut s = SistemaFalso::default();
        s.criar(Raiz::Hklm, IFEO);
        let mut e = Estado::default();
        let (p, jogos) = plano_cs2();
        let (aj, rev) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        assert_eq!(aj.len(), 1);
        assert!(rev.is_empty());
        let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        assert_eq!(r.confirmadas, 1);
        assert!(r.falhas.is_empty());
        assert_eq!(
            s.ler_dword(Raiz::Hklm, &chave_cs2(), "CpuPriorityClass")
                .unwrap(),
            Some(3)
        );
        // As duas chaves novas (cs2.exe e PerfOptions) ficam registradas.
        assert_eq!(e.sistema[0].criadas.len(), 2);
        // Aplicar de novo: nada pendente.
        let (aj, _) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        assert!(aj.is_empty());
        // Desfazer volta tudo e apaga as chaves criadas.
        let r = desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!(r.confirmadas, 1);
        assert!(e.sistema.is_empty());
        assert!(!s.chave_existe(Raiz::Hklm, &format!(r"{IFEO}\cs2.exe")));
        assert!(s.chave_existe(Raiz::Hklm, IFEO));
    }

    #[test]
    fn original_salvo_antes_da_primeira_gravacao() {
        let mut s = SistemaFalso::default();
        s.gravar_dword(Raiz::Hklm, &chave_cs2(), "CpuPriorityClass", 2)
            .unwrap();
        s.gravacoes = 0;
        let mut e = Estado::default();
        let (p, jogos) = plano_cs2();
        let (aj, rev) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        let mut primeira = None;
        aplicar(&mut s, &mut e, &aj, &rev, |x| {
            if primeira.is_none() {
                primeira = Some(x.sistema.clone());
            }
            Ok(())
        })
        .unwrap();
        let primeira = primeira.unwrap();
        assert_eq!(primeira[0].anterior, Anterior::Dword(Some(2)));
        assert!(primeira[0].criadas.is_empty());
        // Desfazer volta ao 2, sem apagar a chave que já existia.
        desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!(
            s.ler_dword(Raiz::Hklm, &chave_cs2(), "CpuPriorityClass")
                .unwrap(),
            Some(2)
        );
    }

    #[test]
    fn falha_ao_persistir_nao_grava() {
        let mut s = SistemaFalso::default();
        let mut e = Estado::default();
        let (p, jogos) = plano_cs2();
        let (aj, rev) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        assert!(aplicar(&mut s, &mut e, &aj, &rev, |_| Err("disco".into())).is_err());
        assert_eq!(s.gravacoes, 0);
    }

    #[test]
    fn saiu_do_plano_volta_ao_original() {
        let mut s = SistemaFalso::default();
        let mut e = Estado::default();
        let (p, jogos) = plano_cs2();
        let (aj, rev) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        // O jogo foi desinstalado: o plano não tem mais o ajuste.
        let (aj, rev) = planejar(&s, &Plan::default(), &catalogo(), &[], &e, HAGS).unwrap();
        assert!(aj.is_empty());
        assert_eq!(rev.len(), 1);
        let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        assert_eq!(r.confirmadas, 1);
        assert!(e.sistema.is_empty());
        assert!(!s.chave_existe(Raiz::Hklm, &format!(r"{IFEO}\cs2.exe")));
    }

    #[test]
    fn desligado_nao_grava() {
        let mut s = SistemaFalso::default();
        let mut e = Estado {
            ligado: false,
            ..Estado::default()
        };
        let (p, jogos) = plano_cs2();
        let (aj, rev) = planejar(&s, &p, &catalogo(), &jogos, &e, HAGS).unwrap();
        let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        assert_eq!(r, Resultado::default());
        assert_eq!(s.gravacoes, 0);
    }

    /// O que as regras do app pedem com o HAGS neste estado.
    fn planejar_hags(
        s: &SistemaFalso,
        e: &Estado,
        hags: EstadoHags,
    ) -> (Vec<AjusteSistema>, Vec<OriginalSistema>) {
        let regras = ConjuntoRegras::embutido().unwrap();
        let d = DriverFalso::turing();
        d.definir_hags(hags);
        let diff = motor::planejar(&d, &regras, &BaseJogos::embutida().unwrap(), e, &[]).unwrap();
        let (mut ajustes, mut reverter) = planejar(
            s,
            &diff.plano,
            &regras.catalogo,
            &diff.jogos,
            e,
            diff.capacidades.hags,
        )
        .unwrap();
        ajustes.retain(|a| a.setting == "hags");
        reverter.retain(|o| o.local.eh_hags());
        (ajustes, reverter)
    }

    /// Registro com o HAGS pedido (ou sem o valor) ao lado de outro valor.
    fn registro_hags(pedido: Option<u32>) -> SistemaFalso {
        let mut s = SistemaFalso::default();
        s.gravar_dword(Raiz::Hklm, CHAVE_HAGS, "TdrDelay", 8)
            .unwrap();
        if let Some(v) = pedido {
            s.gravar_dword(Raiz::Hklm, CHAVE_HAGS, VALOR_HAGS, v)
                .unwrap();
        }
        s
    }

    #[test]
    fn hags_desligado_liga_e_desfazer_volta_ao_exato() {
        for antes in [None, Some(1)] {
            let original = registro_hags(antes);
            let mut s = original.clone();
            let mut e = Estado::default();
            let (aj, rev) = planejar_hags(&s, &e, EstadoHags::Desligado);
            assert_eq!((aj.len(), aj[0].de, aj[0].para), (1, antes, Some(2)));
            let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
            assert_eq!((r.confirmadas, r.falhas.len()), (1, 0));
            // À espera do reinício, e depois dele: nada a gravar nem a voltar.
            for hags in [EstadoHags::Desligado, EstadoHags::Ligado] {
                assert_eq!(planejar_hags(&s, &e, hags), (vec![], vec![]), "{hags:?}");
            }
            desfazer(&mut s, &mut e, ok).unwrap();
            assert!(e.sistema.is_empty());
            assert_eq!(s.chaves, original.chaves);
        }
    }

    #[test]
    fn hags_so_e_gravado_com_ele_desligado() {
        for hags in [
            EstadoHags::Ligado,
            EstadoHags::SemSuporte,
            EstadoHags::Desconhecido,
        ] {
            for pedido in [None, Some(1)] {
                let s = registro_hags(pedido);
                let p = planejar_hags(&s, &Estado::default(), hags);
                assert_eq!(p, (vec![], vec![]), "{hags:?} {pedido:?}");
            }
        }
    }

    #[test]
    fn hags_gravado_so_volta_se_a_placa_diz_que_nao_suporta() {
        let mut s = registro_hags(None);
        let mut e = Estado::default();
        let (aj, rev) = planejar_hags(&s, &e, EstadoHags::Desligado);
        aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        // Uma leitura que falhou não é motivo para mexer.
        assert_eq!(
            planejar_hags(&s, &e, EstadoHags::Desconhecido),
            (vec![], vec![])
        );
        assert_eq!(
            planejar_hags(&s, &e, EstadoHags::SemSuporte),
            (vec![], e.sistema)
        );
    }

    #[test]
    fn hkcu_fica_de_fora_fora_da_sessao_do_usuario() {
        let local = Local {
            raiz: Raiz::Hkcu,
            chave: r"Software\Teste".into(),
            valor: "Lista".into(),
            item: Some("B".into()),
        };
        let mut e = Estado::default();
        e.sistema.push(OriginalSistema {
            local,
            anterior: Anterior::Texto(Some("A=1;".into())),
            criadas: Vec::new(),
        });
        let mut s = SistemaFalso {
            sistema: true,
            ..SistemaFalso::default()
        };
        // Na tarefa do logon (SYSTEM), nem reverte nem desfaz o HKCU.
        let (_, rev) = planejar(&s, &Plan::default(), &catalogo(), &[], &e, HAGS).unwrap();
        assert!(rev.is_empty());
        let r = desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!(r.falhas.len(), 1);
        assert_eq!(e.sistema.len(), 1);
        // Na janela, volta o REG_SZ inteiro.
        s.sistema = false;
        s.gravar_texto(Raiz::Hkcu, r"Software\Teste", "Lista", "A=1;B=1;")
            .unwrap();
        let r = desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!(r.confirmadas, 1);
        assert_eq!(
            s.ler_texto(Raiz::Hkcu, r"Software\Teste", "Lista").unwrap(),
            Some("A=1;".into())
        );
    }

    #[test]
    fn item_preserva_os_vizinhos() {
        assert_eq!(com_item("A=0;", "B", "1"), "A=0;B=1;");
        assert_eq!(com_item("B=0;A=1;", "b", "1"), "B=1;A=1;");
        assert_eq!(com_item("", "A", "1"), "A=1;");
        let mut s = SistemaFalso::default();
        let l = Local {
            raiz: Raiz::Hkcu,
            chave: r"Software\Teste".into(),
            valor: "Lista".into(),
            item: Some("B".into()),
        };
        s.gravar_texto(Raiz::Hkcu, &l.chave, &l.valor, "A=7;")
            .unwrap();
        gravar(&mut s, &l, Some(1)).unwrap();
        assert_eq!(ler(&s, &l).unwrap(), Some(1));
        assert_eq!(
            s.ler_texto(Raiz::Hkcu, &l.chave, &l.valor).unwrap(),
            Some("A=7;B=1;".into())
        );
    }

    const OWG: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
    const OWG_VALOR: &str = "DirectXUserGlobalSettings";
    const DESKTOP: &str = r"Control Panel\Desktop";
    const SCHEDULER: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers\Scheduler";

    /// Um valor que só se corrige quando faz mal.
    struct Caso {
        raiz: Raiz,
        chave: &'static str,
        valor: &'static str,
        ruins: &'static [u32],
        /// Bons que não são o padrão contam: ficam como estão.
        bons: &'static [u32],
        /// Depois da correção (`None` = apagado).
        depois: Option<u32>,
    }

    fn casos() -> Vec<Caso> {
        use Raiz::{Hkcu, Hklm};
        let caso = |raiz, chave, valor, ruins, bons, depois| Caso {
            raiz,
            chave,
            valor,
            ruins,
            bons,
            depois,
        };
        vec![
            caso(
                Hkcu,
                r"Software\Microsoft\GameBar",
                "AutoGameModeEnabled",
                &[0],
                &[1],
                Some(1),
            ),
            caso(
                Hklm,
                r"SYSTEM\CurrentControlSet\Control\FileSystem",
                "DisableDeleteNotification",
                &[1],
                &[0],
                Some(0),
            ),
            caso(Hklm, SCHEDULER, "EnablePreemption", &[0], &[1], None),
            caso(
                Hklm,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel",
                "ThreadDpcEnable",
                &[0],
                &[1],
                None,
            ),
            caso(Hklm, CHAVE_HAGS, "TdrLevel", &[0, 1, 2], &[3], None),
            caso(Hklm, CHAVE_HAGS, "TdrDelay", &[0, 1], &[2, 8, 60], None),
            caso(Hklm, CHAVE_HAGS, "TdrDdiDelay", &[4], &[5, 60], None),
            caso(
                Hkcu,
                DESKTOP,
                "ForegroundLockTimeout",
                &[0],
                &[200_000, 500_000],
                Some(200_000),
            ),
            caso(
                Hklm,
                r"SYSTEM\CurrentControlSet\Services\mouclass\Parameters",
                "MouseDataQueueSize",
                &[16, 99],
                &[100, 200],
                Some(100),
            ),
            caso(
                Hklm,
                r"SYSTEM\CurrentControlSet\Services\kbdclass\Parameters",
                "KeyboardDataQueueSize",
                &[16, 99],
                &[100, 200],
                Some(100),
            ),
        ]
    }

    /// O que as regras embutidas pedem, num PC sem placa NVIDIA.
    fn planejar_embutidas(
        s: &SistemaFalso,
        e: &Estado,
    ) -> (Vec<AjusteSistema>, Vec<OriginalSistema>) {
        let regras = ConjuntoRegras::embutido().unwrap();
        let caps = Capabilities::sem_nvidia(HAGS);
        let plano = avaliar(&caps, &[], &e.preferencias, &regras);
        planejar(s, &plano, &regras.catalogo, &[], e, caps.hags).unwrap()
    }

    /// As otimizações em janela já ligadas: sobram só as correções.
    fn com_owg_ligado() -> SistemaFalso {
        let mut s = SistemaFalso::default();
        s.gravar_texto(Raiz::Hkcu, OWG, OWG_VALOR, "SwapEffectUpgradeEnable=1;")
            .unwrap();
        s.gravacoes = 0;
        s
    }

    #[test]
    fn corrige_o_valor_ruim_e_desfazer_volta_ao_exato() {
        for c in casos() {
            for &ruim in c.ruins {
                let mut s = com_owg_ligado();
                s.gravar_dword(c.raiz, c.chave, c.valor, ruim).unwrap();
                let original = s.clone();
                let mut e = Estado::default();
                let (aj, rev) = planejar_embutidas(&s, &e);
                let pedidos: Vec<_> = aj
                    .iter()
                    .map(|a| (a.local.valor.as_str(), a.de, a.para))
                    .collect();
                assert_eq!(pedidos, [(c.valor, Some(ruim), c.depois)]);
                let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
                assert_eq!((r.confirmadas, r.falhas.len()), (1, 0), "{}", c.valor);
                assert_eq!(s.ler_dword(c.raiz, c.chave, c.valor).unwrap(), c.depois);
                // Corrigido: nada a gravar nem a voltar.
                assert_eq!(planejar_embutidas(&s, &e), (vec![], vec![]));
                let r = desfazer(&mut s, &mut e, ok).unwrap();
                assert_eq!((r.confirmadas, r.falhas.len()), (1, 0), "{}", c.valor);
                assert!(e.sistema.is_empty());
                assert_eq!(s.chaves, original.chaves, "{} = {ruim}", c.valor);
            }
        }
    }

    #[test]
    fn valor_bom_ou_ausente_fica_como_esta() {
        // Ausente.
        let e = Estado::default();
        assert_eq!(planejar_embutidas(&com_owg_ligado(), &e), (vec![], vec![]));
        for c in casos() {
            for &bom in c.bons {
                let mut s = com_owg_ligado();
                s.gravar_dword(c.raiz, c.chave, c.valor, bom).unwrap();
                assert_eq!(
                    planejar_embutidas(&s, &e),
                    (vec![], vec![]),
                    "{} = {bom}",
                    c.valor
                );
            }
        }
    }

    #[test]
    fn correcao_do_hkcu_so_na_sessao_do_usuario() {
        let mut s = SistemaFalso::como_system();
        for c in casos() {
            s.gravar_dword(c.raiz, c.chave, c.valor, c.ruins[0])
                .unwrap();
        }
        let original = s.clone();
        let mut e = Estado::default();
        // Na tarefa do logon: só HKLM, e nem as otimizações em janela.
        let (aj, rev) = planejar_embutidas(&s, &e);
        assert!(aj.iter().all(|a| a.local.raiz == Raiz::Hklm));
        assert_eq!(
            aj.len(),
            casos().iter().filter(|c| c.raiz == Raiz::Hklm).count()
        );
        let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        assert!(r.falhas.is_empty(), "{:?}", r.falhas);
        // Na janela: o que falta é o HKCU.
        s.sistema = false;
        let (aj, rev) = planejar_embutidas(&s, &e);
        assert!(aj.iter().all(|a| a.local.raiz == Raiz::Hkcu));
        assert_eq!(
            aj.len(),
            1 + casos().iter().filter(|c| c.raiz == Raiz::Hkcu).count()
        );
        aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!(s.chaves, original.chaves);
    }

    #[test]
    fn valor_de_outro_tipo_nao_e_mexido_nem_trava_os_outros() {
        let mut s = com_owg_ligado();
        s.gravar_texto(Raiz::Hkcu, DESKTOP, "ForegroundLockTimeout", "0")
            .unwrap();
        s.gravar_dword(Raiz::Hklm, SCHEDULER, "EnablePreemption", 0)
            .unwrap();
        let (aj, _) = planejar_embutidas(&s, &Estado::default());
        let pedidos: Vec<_> = aj.iter().map(|a| a.setting.as_str()).collect();
        assert_eq!(pedidos, ["preempcao_gpu"]);
    }

    #[test]
    fn otimizacoes_em_janela_preservam_os_outros_itens() {
        let ler_owg = |s: &SistemaFalso| s.ler_texto(Raiz::Hkcu, OWG, OWG_VALOR).unwrap();
        let aplicado = |antes: Option<&str>| {
            let mut s = SistemaFalso::default();
            if let Some(t) = antes {
                s.gravar_texto(Raiz::Hkcu, OWG, OWG_VALOR, t).unwrap();
            }
            let original = s.clone();
            let mut e = Estado::default();
            let (aj, rev) = planejar_embutidas(&s, &e);
            let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
            assert_eq!((r.confirmadas, r.falhas.len()), (1, 0), "{antes:?}");
            (s, original, e)
        };
        // Sem mais mudanças, o Desfazer volta o texto exato (ou apaga o valor
        // e as chaves criadas).
        for (antes, depois) in [
            (None, "SwapEffectUpgradeEnable=1;"),
            (
                Some("VRROptimizeEnable=0;AutoHDREnable=1;"),
                "VRROptimizeEnable=0;AutoHDREnable=1;SwapEffectUpgradeEnable=1;",
            ),
            (
                Some("SwapEffectUpgradeEnable=0;AutoHDREnable=1;"),
                "SwapEffectUpgradeEnable=1;AutoHDREnable=1;",
            ),
        ] {
            let (mut s, original, mut e) = aplicado(antes);
            assert_eq!(ler_owg(&s).as_deref(), Some(depois));
            desfazer(&mut s, &mut e, ok).unwrap();
            assert_eq!(s.chaves, original.chaves, "{antes:?}");
        }
        // Outro item mudado depois do app fica; só o do app volta.
        for (antes, mudado, desfeito) in [
            (
                Some("AutoHDREnable=1;"),
                "AutoHDREnable=0;SwapEffectUpgradeEnable=1;",
                "AutoHDREnable=0;",
            ),
            (
                Some("SwapEffectUpgradeEnable=0;AutoHDREnable=1;"),
                "SwapEffectUpgradeEnable=1;AutoHDREnable=0;",
                "SwapEffectUpgradeEnable=0;AutoHDREnable=0;",
            ),
            (
                None,
                "SwapEffectUpgradeEnable=1;VRROptimizeEnable=1;",
                "VRROptimizeEnable=1;",
            ),
        ] {
            let (mut s, _, mut e) = aplicado(antes);
            s.gravar_texto(Raiz::Hkcu, OWG, OWG_VALOR, mudado).unwrap();
            let r = desfazer(&mut s, &mut e, ok).unwrap();
            assert_eq!((r.confirmadas, r.falhas.len()), (1, 0), "{antes:?}");
            assert!(e.sistema.is_empty());
            assert_eq!(ler_owg(&s).as_deref(), Some(desfeito), "{antes:?}");
        }
    }

    #[test]
    fn exe_estranho_nao_entra_na_chave() {
        for exe in [r"..\x.exe", "a/b.exe", "c:x.exe", "semextensao", ""] {
            let mut p = Plan::default();
            p.sistema_por_jogo
                .insert("J".into(), vec![mudanca("prioridade_cpu", 3)]);
            assert!(
                desejados(&p, &catalogo(), &[jogo("J", exe)]).is_empty(),
                "{exe}"
            );
        }
    }

    const PSTATE: &str = "DisableDynamicPstate";

    fn subchave(n: &str) -> String {
        format!(r"{CHAVE_CLASSE_VIDEO}\{n}")
    }

    /// Classe de vídeo com uma Intel, duas NVIDIA (uma só pelo fornecedor do
    /// driver) e as subchaves que não são adaptador; todas com o valor ruim.
    fn classe_de_video() -> SistemaFalso {
        let mut s = com_owg_ligado();
        for (sub, dispositivo, fornecedor) in [
            ("0000", Some(r"PCI\VEN_8086&DEV_A780"), "Intel Corporation"),
            ("0001", Some(r"pci\ven_10de&dev_1f06"), "NVIDIA"),
            ("0002", None, "NVIDIA"),
            ("Configuration", None, "NVIDIA"),
            ("Properties", Some(r"pci\ven_10de&dev_1f06"), "NVIDIA"),
        ] {
            let chave = subchave(sub);
            if let Some(d) = dispositivo {
                s.gravar_texto(Raiz::Hklm, &chave, "MatchingDeviceId", d)
                    .unwrap();
            }
            s.gravar_texto(Raiz::Hklm, &chave, "ProviderName", fornecedor)
                .unwrap();
            s.gravar_dword(Raiz::Hklm, &chave, PSTATE, 1).unwrap();
        }
        s.gravacoes = 0;
        s
    }

    fn pstate(s: &SistemaFalso, sub: &str) -> Option<u32> {
        s.ler_dword(Raiz::Hklm, &subchave(sub), PSTATE).unwrap()
    }

    #[test]
    fn acha_so_as_subchaves_dos_adaptadores_nvidia() {
        assert_eq!(
            adaptadores_nvidia(&classe_de_video()).unwrap(),
            ["0001", "0002"]
        );
        assert_eq!(
            adaptadores_nvidia(&SistemaFalso::default()).unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn pstate_0_forcado_e_apagado_so_no_adaptador_nvidia() {
        let mut s = classe_de_video();
        let original = s.clone();
        let mut e = Estado::default();
        let (aj, rev) = planejar_embutidas(&s, &e);
        let pedidos: Vec<_> = aj
            .iter()
            .map(|a| (a.local.chave.clone(), a.de, a.para))
            .collect();
        assert_eq!(
            pedidos,
            [
                (subchave("0001"), Some(1), None),
                (subchave("0002"), Some(1), None)
            ]
        );
        let r = aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        assert_eq!((r.confirmadas, r.falhas.len()), (2, 0));
        assert_eq!(
            ["0000", "0001", "0002"].map(|n| pstate(&s, n)),
            [Some(1), None, None]
        );
        assert_eq!(planejar_embutidas(&s, &e), (vec![], vec![]));
        let r = desfazer(&mut s, &mut e, ok).unwrap();
        assert_eq!((r.confirmadas, r.falhas.len()), (2, 0));
        assert!(e.sistema.is_empty());
        assert_eq!(s.chaves, original.chaves);
    }

    #[test]
    fn pstate_desligado_ou_ausente_fica_como_esta() {
        let mut s = classe_de_video();
        s.gravar_dword(Raiz::Hklm, &subchave("0001"), PSTATE, 0)
            .unwrap();
        s.apagar_valor(Raiz::Hklm, &subchave("0002"), PSTATE)
            .unwrap();
        assert_eq!(planejar_embutidas(&s, &Estado::default()), (vec![], vec![]));
    }

    #[test]
    fn subchave_que_sumiu_ou_mudou_de_placa_nao_e_recriada() {
        let mut s = classe_de_video();
        let mut e = Estado::default();
        let (aj, rev) = planejar_embutidas(&s, &e);
        aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        // Driver reinstalado: a 0001 é de outra placa e a 0002 sumiu.
        s.gravar_texto(
            Raiz::Hklm,
            &subchave("0001"),
            "MatchingDeviceId",
            r"PCI\VEN_8086&DEV_A780",
        )
        .unwrap();
        s.gravar_texto(Raiz::Hklm, &subchave("0001"), "ProviderName", "Intel")
            .unwrap();
        s.chaves
            .remove(&SistemaFalso::chave(Raiz::Hklm, &subchave("0002")));
        s.gravacoes = 0;
        let r = desfazer(&mut s, &mut e, ok).unwrap();
        assert!(r.falhas.is_empty(), "{:?}", r.falhas);
        assert!(e.sistema.is_empty());
        assert_eq!(s.gravacoes, 0);
        assert!(!s.chave_existe(Raiz::Hklm, &subchave("0002")));
    }

    #[test]
    fn sem_conseguir_enumerar_nada_do_adaptador_volta() {
        let mut s = classe_de_video();
        let mut e = Estado::default();
        let (aj, rev) = planejar_embutidas(&s, &e);
        aplicar(&mut s, &mut e, &aj, &rev, ok).unwrap();
        s.sem_enumerar = true;
        assert_eq!(planejar_embutidas(&s, &e), (vec![], vec![]));
    }

    #[test]
    fn registro_real_numa_chave_temporaria() {
        let chave = format!(r"Software\nv-tuner-teste\{}", std::process::id());
        let mut s = SistemaReal::new(true);
        assert_eq!(s.ler_dword(Raiz::Hkcu, &chave, "X").unwrap(), None);
        s.gravar_dword(Raiz::Hkcu, &chave, "X", 3).unwrap();
        assert_eq!(s.ler_dword(Raiz::Hkcu, &chave, "X").unwrap(), Some(3));
        s.gravar_texto(Raiz::Hkcu, &chave, "T", "A=1;").unwrap();
        // Tipo errado é erro, não "ausente": o app não apaga o que não entende.
        assert!(s.ler_dword(Raiz::Hkcu, &chave, "T").is_err());
        assert!(s.ler_texto(Raiz::Hkcu, &chave, "X").is_err());
        assert_eq!(
            s.ler_texto(Raiz::Hkcu, &chave, "T").unwrap(),
            Some("A=1;".into())
        );
        // REG_MULTI_SZ volta com os mesmos dados, também o vazio.
        for dado in [multi(&[r"?:\pagefile.sys"]), multi(&[]), Vec::new()] {
            s.gravar_multi(Raiz::Hkcu, &chave, "M", &dado).unwrap();
            assert_eq!(s.ler_multi(Raiz::Hkcu, &chave, "M").unwrap(), Some(dado));
        }
        assert!(s.ler_multi(Raiz::Hkcu, &chave, "T").is_err());
        assert_eq!(textos_multi(&multi(&["a", "b"])), ["a", "b"]);
        s.apagar_valor(Raiz::Hkcu, &chave, "M").unwrap();
        s.apagar_valor(Raiz::Hkcu, &chave, "X").unwrap();
        s.apagar_valor(Raiz::Hkcu, &chave, "T").unwrap();
        assert_eq!(
            s.subchaves(Raiz::Hkcu, &chave).unwrap(),
            Vec::<String>::new()
        );
        let filha = format!(r"{chave}\0000");
        s.gravar_dword(Raiz::Hkcu, &filha, "X", 1).unwrap();
        assert_eq!(s.subchaves(Raiz::Hkcu, &chave).unwrap(), ["0000"]);
        s.apagar_valor(Raiz::Hkcu, &filha, "X").unwrap();
        s.apagar_chave_vazia(Raiz::Hkcu, &filha).unwrap();
        s.apagar_chave_vazia(Raiz::Hkcu, &chave).unwrap();
        assert!(!s.chave_existe(Raiz::Hkcu, &chave));
        s.apagar_chave_vazia(Raiz::Hkcu, r"Software\nv-tuner-teste")
            .unwrap();
    }
}
