//! Motor: jogos → plano → diferença contra o driver → gravação conferida, e o
//! Desfazer tudo.
//!
//! O plano do app sempre vence: o que estiver diferente no driver é gravado de
//! novo. Antes da primeira gravação de cada (perfil, setting), o valor original
//! vai para o [`Estado`], que é salvo antes de o driver ser tocado; o Desfazer
//! volta cada um deles. Só settings e valores do catálogo
//! (`regras/settings.toml`) são gravados. Os ajustes do Windows do catálogo
//! ficam em [`sistema`], com o mesmo contrato. Sem placa NVIDIA, só eles entram
//! no plano ([`planejar_sem_driver`]).
//!
//! Além do plano, as correções ([`correcao`]) tiram o valor que alguém gravou e
//! faz mal, no perfil global e nos perfis que os jogos já têm.

pub mod ambiente;
pub mod boot;
pub mod correcao;
pub mod driver;
pub mod energia;
pub mod estado;
#[cfg(test)]
pub(crate) mod falso;
pub mod maquina;
pub mod sistema;
pub mod tela;
#[cfg(test)]
mod testes;
#[cfg(test)]
mod testes_correcao;
#[cfg(test)]
mod testes_reais;
#[cfg(test)]
mod testes_reais_drs;
pub mod varredura;

use std::collections::HashSet;

use nvt_drs::{ProfileRef, Setting, SettingValue};

use crate::nucleo::{
    Alvo, BaseJogos, Capabilities, Catalogo, ConjuntoRegras, EstadoHags, GameFacts, Plan,
    SettingChange,
};

pub use correcao::CorrecaoPendente;
pub use driver::{DriverStore, DrsReal};
pub use estado::{Estado, Original};
pub use maquina::{Maquina, MaquinaReal};
pub use varredura::{JogoEntrada, Varredura};

/// Máximo de unidades UTF-16 do nome de um perfil criado pelo app.
const MAX_NOME_PERFIL: usize = 200;
/// Máximo de unidades UTF-16 do executável (`MAX_PATH`).
const MAX_EXE: usize = 260;
/// Tentativas de sufixo ` (nv-tuner N)` antes de desistir de um jogo.
const MAX_SUFIXOS: usize = 100;

/// Jogo cruzado com o driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jogo {
    pub nome: String,
    pub exe: String,
    /// Perfil do jogo no driver (existente ou a criar); também é `GameFacts::id`.
    pub perfil: String,
    /// Não há perfil: o app cria se houver o que gravar.
    pub criar: bool,
    pub fatos: GameFacts,
}

/// Uma mudança do plano já posicionada no driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mudanca {
    pub alvo: Alvo,
    pub perfil: ProfileRef,
    /// `valor_anterior` = valor efetivo lido agora (`None` = não definido).
    pub mudanca: SettingChange,
}

/// O que precisa mudar para o driver ficar como o plano.
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub capacidades: Capabilities,
    pub jogos: Vec<Jogo>,
    pub plano: Plan,
    /// Mudanças necessárias (o resto do plano o driver já tem).
    pub mudancas: Vec<Mudanca>,
    /// Valores gravados que fazem mal, a remover ou trocar.
    pub correcoes: Vec<CorrecaoPendente>,
    /// Ajustes que o app gravou e que saíram do plano: voltam ao original.
    pub reverter: Vec<Original>,
    /// Jogos deixados de fora por erro só deles, e correções que não puderam
    /// ser lidas.
    pub ignorados: Vec<String>,
}

impl Diff {
    /// Nada a gravar.
    pub fn vazio(&self) -> bool {
        self.mudancas.is_empty() && self.correcoes.is_empty() && self.reverter.is_empty()
    }

    /// Mudanças e correções pendentes de um alvo.
    pub fn pendentes(&self, alvo: &Alvo) -> usize {
        self.mudancas.iter().filter(|m| &m.alvo == alvo).count()
            + self.correcoes.iter().filter(|c| &c.alvo == alvo).count()
    }
}

/// Resultado de [`aplicar`] e [`desfazer`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resultado {
    /// Gravações confirmadas na releitura.
    pub confirmadas: usize,
    /// O que não deu certo (o resto seguiu).
    pub falhas: Vec<String>,
}

impl Resultado {
    /// Junta outro resultado a este.
    pub fn somar(&mut self, outro: Resultado) {
        self.confirmadas += outro.confirmadas;
        self.falhas.extend(outro.falhas);
    }
}

fn txt(e: nvt_drs::Error) -> String {
    e.to_string()
}

fn proprio(s: Option<&Setting>) -> Option<&Setting> {
    s.filter(|s| s.is_user_specified())
}

fn nome_perfil(p: &ProfileRef) -> &str {
    match p {
        ProfileRef::Base => "global",
        ProfileRef::Named(n) => n,
    }
}

fn truncar_utf16(s: &str, max: usize) -> &str {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > max {
            return &s[..i];
        }
    }
    s
}

fn validar_exe(exe: &str) -> Result<(), String> {
    if exe.trim().is_empty() || exe.chars().any(char::is_control) {
        return Err("executável inválido".into());
    }
    if exe.encode_utf16().count() > MAX_EXE {
        return Err("executável com nome longo demais".into());
    }
    Ok(())
}

/// Nome de perfil seguro a partir do nome do launcher.
fn nome_perfil_seguro(nome: &str, exe: &str) -> String {
    let limpo: String = nome.chars().filter(|c| !c.is_control()).collect();
    let limpo = limpo.trim();
    let base = if limpo.is_empty() {
        std::path::Path::new(exe)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| exe.to_owned())
    } else {
        limpo.to_owned()
    };
    truncar_utf16(&base, MAX_NOME_PERFIL).trim_end().to_owned()
}

/// Acha o perfil de cada jogo pelo exe. Jogos no mesmo perfil ficam só com o
/// primeiro; erro de um jogo não derruba os outros.
pub fn resolver_jogos<S: DriverStore>(
    driver: &S,
    base: &BaseJogos,
    estado: &Estado,
    entradas: &[JogoEntrada],
) -> (Vec<Jogo>, Vec<String>) {
    let mut jogos: Vec<Jogo> = Vec::new();
    let mut ignorados = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for e in entradas {
        match resolver_um(driver, estado, e, &vistos) {
            Ok((perfil, criar)) => {
                if vistos.insert(perfil.to_lowercase()) {
                    jogos.push(Jogo {
                        nome: e.nome.clone(),
                        exe: e.exe.clone(),
                        fatos: e.fatos(perfil.clone(), base),
                        perfil,
                        criar,
                    });
                }
            }
            Err(m) => ignorados.push(format!("{}: {m}", e.nome)),
        }
    }
    (jogos, ignorados)
}

fn resolver_um<S: DriverStore>(
    driver: &S,
    estado: &Estado,
    e: &JogoEntrada,
    vistos: &HashSet<String>,
) -> Result<(String, bool), String> {
    validar_exe(&e.exe)?;
    if let Some(p) = driver.perfil_do_exe(&e.exe).map_err(txt)? {
        return Ok((p.nome, false));
    }
    let base = nome_perfil_seguro(&e.nome, &e.exe);
    let mut nome = base.clone();
    for n in 1..=MAX_SUFIXOS {
        let existe = driver.perfil_existe(&nome).map_err(txt)?;
        if !vistos.contains(&nome.to_lowercase()) && (!existe || estado.criado_pelo_app(&nome)) {
            return Ok((nome, !existe));
        }
        nome = if n == 1 {
            format!("{base} (nv-tuner)")
        } else {
            format!("{base} (nv-tuner {n})")
        };
    }
    Err(format!("nenhum nome livre para o perfil “{base}”"))
}

/// Detecta, avalia e compara com o driver. Só lê.
pub fn planejar<S: DriverStore>(
    driver: &S,
    regras: &ConjuntoRegras,
    base: &BaseJogos,
    estado: &Estado,
    entradas: &[JogoEntrada],
) -> Result<Diff, String> {
    let caps = varredura::capacidades(driver)?;
    let (resolvidos, mut ignorados) = resolver_jogos(driver, base, estado, entradas);
    let fatos: Vec<GameFacts> = resolvidos.iter().map(|j| j.fatos.clone()).collect();
    let plano = crate::nucleo::avaliar(&caps, &fatos, &estado.preferencias, regras);

    let ler = |perfil: &ProfileRef, id| -> Result<Option<u32>, String> {
        Ok(driver
            .ler_setting(perfil, id)
            .map_err(txt)?
            .and_then(|s| s.value.as_u32()))
    };
    let mut mudancas = Vec::new();
    for m in &plano.global {
        let atual = ler(&ProfileRef::Base, m.id)?;
        if atual != Some(m.valor) {
            let mut mudanca = m.clone();
            mudanca.valor_anterior = atual;
            mudancas.push(Mudanca {
                alvo: Alvo::Global,
                perfil: ProfileRef::Base,
                mudanca,
            });
        }
    }
    let mut correcoes = correcao::no_perfil(driver, regras, &ProfileRef::Base, &Alvo::Global)
        .unwrap_or_else(|e| {
            ignorados.push(format!("perfil global: correções não lidas: {e}"));
            Vec::new()
        });
    let mut jogos = Vec::with_capacity(resolvidos.len());
    for j in resolvidos {
        let alvo = Alvo::Jogo(j.perfil.clone());
        let perfil = ProfileRef::Named(j.perfil.clone());
        let lido: Result<Vec<Mudanca>, String> = plano
            .mudancas(&alvo)
            .iter()
            .map(|m| {
                let atual = if j.criar { None } else { ler(&perfil, m.id)? };
                let mut mudanca = m.clone();
                mudanca.valor_anterior = atual;
                Ok(Mudanca {
                    alvo: alvo.clone(),
                    perfil: perfil.clone(),
                    mudanca,
                })
            })
            .filter(|m| {
                m.as_ref()
                    .map_or(true, |m| m.mudanca.valor_anterior != Some(m.mudanca.valor))
            })
            .collect();
        match lido {
            Ok(m) => {
                mudancas.extend(m);
                // Sem perfil, não há valor gravado.
                if !j.criar {
                    match correcao::no_perfil(driver, regras, &perfil, &alvo) {
                        Ok(c) => correcoes.extend(c),
                        Err(e) => ignorados.push(format!("{}: correções não lidas: {e}", j.nome)),
                    }
                }
                jogos.push(j);
            }
            Err(e) => ignorados.push(format!("{}: leitura do perfil falhou: {e}", j.nome)),
        }
    }

    // Ajustes do app fora do plano, só no global e nos perfis dos jogos
    // presentes (um jogo que sumiu da varredura mantém o que tinha).
    let perfis: HashSet<String> = jogos.iter().map(|j| j.perfil.to_lowercase()).collect();
    let no_plano = |o: &Original| match &o.perfil {
        ProfileRef::Base => plano.global.iter().any(|m| m.id == o.id),
        ProfileRef::Named(n) => plano
            .mudancas(&Alvo::Jogo(
                jogos
                    .iter()
                    .find(|j| j.perfil.eq_ignore_ascii_case(n))
                    .map_or_else(|| n.clone(), |j| j.perfil.clone()),
            ))
            .iter()
            .any(|m| m.id == o.id),
    };
    let reverter = estado
        .originais
        .iter()
        .filter(|o| match &o.perfil {
            ProfileRef::Base => true,
            ProfileRef::Named(n) => perfis.contains(&n.to_lowercase()),
        })
        .filter(|o| !no_plano(o) && !correcao::cuida(regras, o))
        .cloned()
        .collect();

    Ok(Diff {
        capacidades: caps,
        jogos,
        plano,
        mudancas,
        correcoes,
        reverter,
        ignorados,
    })
}

/// [`planejar`] num PC sem placa NVIDIA: as regras são avaliadas sem as
/// capacidades do driver, e do plano só ficam os ajustes do Windows. Não há
/// perfil, então o jogo é identificado pelo executável, e as dicas, que são de
/// recursos da NVIDIA, saem.
pub fn planejar_sem_driver(
    hags: EstadoHags,
    regras: &ConjuntoRegras,
    base: &BaseJogos,
    estado: &Estado,
    entradas: &[JogoEntrada],
) -> Diff {
    let capacidades = Capabilities::sem_nvidia(hags);
    let mut jogos: Vec<Jogo> = Vec::new();
    let mut ignorados = Vec::new();
    let mut vistos: HashSet<String> = HashSet::new();
    for e in entradas {
        if let Err(m) = validar_exe(&e.exe) {
            ignorados.push(format!("{}: {m}", e.nome));
            continue;
        }
        let perfil = e.exe.to_lowercase();
        if !vistos.insert(perfil.clone()) {
            continue;
        }
        let mut fatos = e.fatos(perfil.clone(), base);
        fatos.orientacoes.clear();
        jogos.push(Jogo {
            nome: e.nome.clone(),
            exe: e.exe.clone(),
            perfil,
            criar: false,
            fatos,
        });
    }
    let fatos: Vec<GameFacts> = jogos.iter().map(|j| j.fatos.clone()).collect();
    let mut plano = crate::nucleo::avaliar(&capacidades, &fatos, &estado.preferencias, regras);
    plano.global.clear();
    plano.por_jogo.clear();
    Diff {
        capacidades,
        jogos,
        plano,
        mudancas: Vec::new(),
        correcoes: Vec::new(),
        // Os originais do driver ficam no estado até haver driver.
        reverter: Vec::new(),
        ignorados,
    }
}

/// Grava o que o [`Diff`] pede e confere relendo o driver.
///
/// `persistir` é chamado com os originais já registrados **antes** de qualquer
/// gravação no driver, e de novo no fim.
pub fn aplicar<S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    estado: &mut Estado,
    diff: &Diff,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    if !estado.ligado {
        return Ok(Resultado::default());
    }
    let mut r = Resultado::default();
    let criar = perfis_a_criar(diff);

    // 1. Originais, gravados antes de mexer no driver.
    registrar_originais(driver, estado, diff, &criar)?;
    persistir(estado)?;

    // 2. Perfis novos.
    let sem_perfil = criar_perfis(driver, &criar, &mut r.falhas);

    // 3. Gravações (só o que o catálogo permite).
    let gravadas = gravar_mudancas(driver, catalogo, &diff.mudancas, &sem_perfil, &mut r.falhas);

    // 4. Correções dos valores gravados que fazem mal.
    let corrigidas = corrigir_valores(driver, catalogo, &diff.correcoes, &mut r.falhas);

    // 5. Ajustes que saíram do plano voltam ao original.
    let revertidos = voltar_fora_do_plano(driver, catalogo, &diff.reverter, &mut r.falhas);

    // 6. Salva e confere relendo.
    if !gravadas.is_empty() || !corrigidas.is_empty() || !revertidos.is_empty() || !criar.is_empty()
    {
        driver.salvar().map_err(txt)?;
        driver.recarregar().map_err(txt)?;
    }
    conferir_gravadas(driver, gravadas, &mut r);
    conferir_corrigidas(driver, corrigidas, &mut r);
    conferir_revertidos(driver, estado, revertidos, &mut r);
    persistir(estado)?;
    Ok(r)
}

/// Jogos sem perfil que têm algo a gravar.
fn perfis_a_criar(diff: &Diff) -> Vec<&Jogo> {
    diff.jogos
        .iter()
        .filter(|j| j.criar && diff.pendentes(&Alvo::Jogo(j.perfil.clone())) > 0)
        .collect()
}

/// Registra no estado o que havia antes do app: o valor de cada (perfil,
/// setting) que ainda não está lá e os perfis que o app vai criar.
fn registrar_originais<S: DriverStore>(
    driver: &S,
    estado: &mut Estado,
    diff: &Diff,
    criar: &[&Jogo],
) -> Result<(), String> {
    originais_das_mudancas(driver, estado, &diff.mudancas, criar)?;
    originais_das_correcoes(driver, estado, &diff.correcoes)?;
    for j in criar {
        if !estado.criado_pelo_app(&j.perfil) {
            estado.perfis_criados.push(j.perfil.clone());
        }
    }
    Ok(())
}

/// Num perfil que ainda vai ser criado, não há valor anterior.
fn originais_das_mudancas<S: DriverStore>(
    driver: &S,
    estado: &mut Estado,
    mudancas: &[Mudanca],
    criar: &[&Jogo],
) -> Result<(), String> {
    for m in mudancas {
        if estado.original(&m.perfil, m.mudanca.id).is_some() {
            continue;
        }
        let criado =
            matches!(&m.perfil, ProfileRef::Named(n) if criar.iter().any(|j| &j.perfil == n));
        let valor = if criado {
            None
        } else {
            let lido = driver.ler_setting(&m.perfil, m.mudanca.id).map_err(txt)?;
            proprio(lido.as_ref()).map(|s| s.value.clone())
        };
        estado.originais.push(Original {
            perfil: m.perfil.clone(),
            id: m.mudanca.id,
            valor,
        });
    }
    Ok(())
}

/// Só há o que guardar se o valor a corrigir ainda está gravado.
fn originais_das_correcoes<S: DriverStore>(
    driver: &S,
    estado: &mut Estado,
    correcoes: &[CorrecaoPendente],
) -> Result<(), String> {
    for c in correcoes {
        if estado.original(&c.perfil, c.id).is_some() {
            continue;
        }
        let lido = driver.ler_setting(&c.perfil, c.id).map_err(txt)?;
        if let Some(s) = proprio(lido.as_ref()) {
            estado.originais.push(Original {
                perfil: c.perfil.clone(),
                id: c.id,
                valor: Some(s.value.clone()),
            });
        }
    }
    Ok(())
}

/// Cria os perfis novos e devolve os que não puderam ser criados.
fn criar_perfis<S: DriverStore>(
    driver: &mut S,
    criar: &[&Jogo],
    falhas: &mut Vec<String>,
) -> HashSet<String> {
    let mut sem_perfil: HashSet<String> = HashSet::new();
    for j in criar {
        let feito = driver
            .criar_perfil(&j.perfil)
            .and_then(|()| driver.criar_aplicacao(&j.perfil, &j.exe));
        if let Err(e) = feito {
            falhas.push(format!("criar o perfil “{}”: {e}", j.perfil));
            sem_perfil.insert(j.perfil.clone());
        }
    }
    sem_perfil
}

/// Grava as mudanças, menos as dos perfis `sem_perfil`. Devolve as gravadas
/// (perfil, id, valor), a conferir.
fn gravar_mudancas<'a, S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    mudancas: &'a [Mudanca],
    sem_perfil: &HashSet<String>,
    falhas: &mut Vec<String>,
) -> Vec<(&'a ProfileRef, u32, u32)> {
    let mut gravadas: Vec<(&ProfileRef, u32, u32)> = Vec::new();
    for m in mudancas {
        if matches!(&m.perfil, ProfileRef::Named(n) if sem_perfil.contains(n)) {
            continue;
        }
        let (id, valor) = (m.mudanca.id, m.mudanca.valor);
        if !catalogo.por_id(id).is_some_and(|d| d.aceita(valor)) {
            falhas.push(format!("valor {valor} fora da lista para 0x{id:08X}"));
            continue;
        }
        match driver.gravar_setting(&m.perfil, id, &SettingValue::Dword(valor)) {
            Ok(()) => gravadas.push((&m.perfil, id, valor)),
            Err(e) => falhas.push(format!(
                "{} em {}: {e}",
                m.mudanca.setting,
                nome_perfil(&m.perfil)
            )),
        }
    }
    gravadas
}

/// Faz as correções e devolve as que mudaram algo, a conferir.
fn corrigir_valores<'a, S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    correcoes: &'a [CorrecaoPendente],
    falhas: &mut Vec<String>,
) -> Vec<&'a CorrecaoPendente> {
    let mut corrigidas: Vec<&CorrecaoPendente> = Vec::new();
    for c in correcoes {
        match correcao::corrigir(driver, catalogo, c) {
            Ok(true) => corrigidas.push(c),
            Ok(false) => {}
            Err(e) => falhas.push(e),
        }
    }
    corrigidas
}

/// Volta ao original o que saiu do plano. Devolve os que voltaram, a conferir.
fn voltar_fora_do_plano<'a, S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    reverter: &'a [Original],
    falhas: &mut Vec<String>,
) -> Vec<&'a Original> {
    let mut revertidos: Vec<&Original> = Vec::new();
    for o in reverter {
        match voltar(driver, catalogo, o) {
            Ok(()) => revertidos.push(o),
            Err(e) => falhas.push(e),
        }
    }
    revertidos
}

/// Confere relendo o que foi gravado.
fn conferir_gravadas<S: DriverStore>(
    driver: &S,
    gravadas: Vec<(&ProfileRef, u32, u32)>,
    r: &mut Resultado,
) {
    for (perfil, id, valor) in gravadas {
        let lido = driver
            .ler_setting(perfil, id)
            .ok()
            .flatten()
            .and_then(|s| s.value.as_u32());
        if lido == Some(valor) {
            r.confirmadas += 1;
        } else {
            r.falhas.push(format!(
                "0x{id:08X} em {}: lido {lido:?} depois de gravar {valor}",
                nome_perfil(perfil)
            ));
        }
    }
}

/// Confere relendo o que foi corrigido.
fn conferir_corrigidas<S: DriverStore>(
    driver: &S,
    corrigidas: Vec<&CorrecaoPendente>,
    r: &mut Resultado,
) {
    for c in corrigidas {
        if correcao::confere(driver, c) {
            r.confirmadas += 1;
        } else {
            r.falhas.push(format!(
                "{} em {} não foi corrigido",
                c.setting,
                nome_perfil(&c.perfil)
            ));
        }
    }
}

/// Confere relendo o que voltou. O original só sai do estado quando a releitura
/// confirma.
fn conferir_revertidos<S: DriverStore>(
    driver: &S,
    estado: &mut Estado,
    revertidos: Vec<&Original>,
    r: &mut Resultado,
) {
    for o in revertidos {
        if confere(driver, o) {
            r.confirmadas += 1;
            estado
                .originais
                .retain(|x| !(x.id == o.id && estado::mesmo_perfil(&x.perfil, &o.perfil)));
        } else {
            r.falhas.push(format!(
                "0x{:08X} em {} não voltou ao original",
                o.id,
                nome_perfil(&o.perfil)
            ));
        }
    }
}

/// Desfazer tudo: volta cada ajuste gravado pelo app ao original e desliga o
/// app. O que não voltou continua registrado, para uma nova tentativa.
pub fn desfazer<S: DriverStore>(
    driver: &mut S,
    catalogo: &Catalogo,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    estado.ligado = false;
    persistir(estado)?;
    let mut r = Resultado::default();
    let mut feitos = Vec::new();
    for o in &estado.originais {
        match voltar(driver, catalogo, o) {
            Ok(()) => feitos.push(o.clone()),
            Err(e) => r.falhas.push(e),
        }
    }
    if !feitos.is_empty() {
        driver.salvar().map_err(txt)?;
        driver.recarregar().map_err(txt)?;
    }
    for o in feitos {
        if confere(driver, &o) {
            r.confirmadas += 1;
            estado.originais.retain(|x| x != &o);
        } else {
            r.falhas.push(format!(
                "0x{:08X} em {} não voltou ao original",
                o.id,
                nome_perfil(&o.perfil)
            ));
        }
    }
    persistir(estado)?;
    Ok(r)
}

/// Volta (perfil, id) ao original na sessão (sem salvar).
fn voltar<S: DriverStore>(driver: &mut S, catalogo: &Catalogo, o: &Original) -> Result<(), String> {
    let erro = |e: nvt_drs::Error| format!("0x{:08X} em {}: {e}", o.id, nome_perfil(&o.perfil));
    if catalogo.por_id(o.id).is_none() {
        return Err(format!("0x{:08X} fora da lista permitida", o.id));
    }
    let lido = match driver.ler_setting(&o.perfil, o.id) {
        Ok(s) => s,
        // Perfil apagado: não há o que voltar.
        Err(nvt_drs::Error::Nvapi {
            status: nvt_drs::Status::ProfileNotFound,
            ..
        }) => return Ok(()),
        Err(e) => return Err(erro(e)),
    };
    match &o.valor {
        Some(v) if proprio(lido.as_ref()).is_some_and(|s| &s.value == v) => Ok(()),
        Some(v) => driver.gravar_setting(&o.perfil, o.id, v).map_err(erro),
        None => match proprio(lido.as_ref()) {
            None => Ok(()),
            Some(s) => driver
                .remover_setting(&o.perfil, o.id, s.predefined.is_some())
                .map_err(erro),
        },
    }
}

/// A releitura mostra o original?
fn confere<S: DriverStore>(driver: &S, o: &Original) -> bool {
    match driver.ler_setting(&o.perfil, o.id) {
        Ok(lido) => match &o.valor {
            Some(v) => lido.is_some_and(|s| &s.value == v),
            None => proprio(lido.as_ref()).is_none(),
        },
        Err(nvt_drs::Error::Nvapi {
            status: nvt_drs::Status::ProfileNotFound,
            ..
        }) => true,
        Err(_) => false,
    }
}
