//! Ajustes de ambiente do Windows que não são um valor simples do registro
//! (`[[ambiente]]` do catálogo, [`AlvoAmbiente`]): plano de energia
//! ([`Energia`]), opções de boot ([`Boot`]) e arquivo de paginação
//! (REG_MULTI_SZ, [`Sistema`]).
//!
//! Todos só corrigem um valor que faz mal; bom, ausente ou ilegível, o app não
//! mexe. Mesmo contrato de [`super::sistema`]: o original vai para o
//! [`Estado`] antes de qualquer gravação, a gravação é conferida relendo, um
//! ajuste que saiu do plano volta ao original, e o **Desfazer tudo** volta
//! todos. São da máquina: a tarefa do logon também os aplica.

use serde::{Deserialize, Serialize};

use super::Resultado;
use super::boot::{Boot, ElementoBcd, elementos, sim};
use super::energia::{EQUILIBRADO, Energia, Fonte, Guid, Indice};
use super::estado::Estado;
use super::sistema::{Sistema, multi, textos_multi};
use crate::nucleo::catalogo::Raiz;
use crate::nucleo::{AlvoAmbiente, Catalogo, Plan};

/// Chave do arquivo de paginação.
pub(super) const MEMORIA: &str =
    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
/// REG_MULTI_SZ com um arquivo de paginação por texto.
pub(super) const PAGING_FILES: &str = "PagingFiles";
/// Gerenciado pelo sistema em todos os discos: é o que o Windows grava com
/// "Gerenciar automaticamente" (`AutomaticManagedPagefile`) marcado.
pub const PAGINACAO_AUTOMATICA: &str = r"?:\pagefile.sys";
/// Política do BitLocker.
const FVE: &str = r"SOFTWARE\Policies\Microsoft\FVE";
/// Liga o perfil personalizado de validação do BCD. No perfil padrão, os três
/// elementos de [`ElementoBcd`] são ignorados; num personalizado, mudar o BCD
/// pode pedir a chave de recuperação no boot, e o app não mexe.
const PERFIL_BCD: &str = "OSUseEnhancedBcdProfile";

/// Um ajuste pendente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AjusteAmbiente {
    Indice {
        plano: Guid,
        indice: Indice,
        fonte: Fonte,
        de: u32,
        para: u32,
    },
    /// Ativar o Equilibrado.
    Plano { de: Guid },
    /// Apagar o elemento, que está em "sim".
    Bcd { elemento: ElementoBcd },
    /// Voltar ao arquivo gerenciado pelo sistema.
    Paginacao { de: Option<Vec<u16>> },
}

/// Valor antes do app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum OriginalAmbiente {
    Indice {
        plano: Guid,
        indice: Indice,
        fonte: Fonte,
        valor: u32,
    },
    Plano {
        anterior: Guid,
    },
    /// O elemento estava em "sim" (o único caso em que o app o apaga).
    Bcd {
        elemento: ElementoBcd,
    },
    /// Os dados do REG_MULTI_SZ; `None` = o valor não existia.
    Paginacao {
        anterior: Option<Vec<u16>>,
    },
}

impl AjusteAmbiente {
    fn original(&self) -> OriginalAmbiente {
        match *self {
            Self::Indice {
                plano,
                indice,
                fonte,
                de,
                ..
            } => OriginalAmbiente::Indice {
                plano,
                indice,
                fonte,
                valor: de,
            },
            Self::Plano { de } => OriginalAmbiente::Plano { anterior: de },
            Self::Bcd { elemento } => OriginalAmbiente::Bcd { elemento },
            Self::Paginacao { ref de } => OriginalAmbiente::Paginacao {
                anterior: de.clone(),
            },
        }
    }

    pub fn descricao(&self) -> String {
        match self {
            Self::Indice {
                indice,
                fonte,
                de,
                para,
                ..
            } => {
                let o_que = match indice {
                    Indice::CpuOciosoDesligado => "religar os estados ociosos da CPU",
                    Indice::MinimoDeNucleos => "estacionamento de núcleos no padrão do Windows",
                };
                format!(
                    "Energia, na {}: {o_que} ({} {de} → {para})",
                    fonte.nome(),
                    indice.nome()
                )
            }
            Self::Plano { .. } => {
                "Energia: ativar o plano Equilibrado (processador X3D de dois CCDs)".into()
            }
            Self::Bcd { elemento } => format!(
                "Boot (BCD): apagar {} (volta ao padrão do Windows)",
                elemento.nome()
            ),
            Self::Paginacao { .. } => "Arquivo de paginação: gerenciado pelo sistema".into(),
        }
    }
}

impl OriginalAmbiente {
    /// Mesmo lugar (o valor guardado não conta).
    fn mesmo(&self, o: &Self) -> bool {
        match (self, o) {
            (
                Self::Indice {
                    plano,
                    indice,
                    fonte,
                    ..
                },
                Self::Indice {
                    plano: p,
                    indice: i,
                    fonte: f,
                    ..
                },
            ) => (plano, indice, fonte) == (p, i, f),
            (Self::Bcd { elemento }, Self::Bcd { elemento: e }) => elemento == e,
            (Self::Plano { .. }, Self::Plano { .. })
            | (Self::Paginacao { .. }, Self::Paginacao { .. }) => true,
            _ => false,
        }
    }

    fn alvo(&self) -> AlvoAmbiente {
        match self {
            Self::Indice { indice, .. } => match indice {
                Indice::CpuOciosoDesligado => AlvoAmbiente::CpuOcioso,
                Indice::MinimoDeNucleos => AlvoAmbiente::EstacionamentoDeNucleos,
            },
            Self::Plano { .. } => AlvoAmbiente::PlanoX3d,
            Self::Bcd { elemento } => match elemento {
                ElementoBcd::UsePlatformClock => AlvoAmbiente::RelogioDePlataforma,
                ElementoBcd::UsePlatformTick => AlvoAmbiente::TickDePlataforma,
                ElementoBcd::DisableDynamicTick => AlvoAmbiente::TickDinamico,
            },
            Self::Paginacao { .. } => AlvoAmbiente::ArquivoDePaginacao,
        }
    }

    pub fn descricao(&self) -> String {
        match self {
            Self::Indice {
                plano,
                indice,
                fonte,
                ..
            } => format!(
                "Energia, na {}: {} do plano {plano}",
                fonte.nome(),
                indice.nome()
            ),
            Self::Plano { anterior } => format!("Energia: plano {anterior}"),
            Self::Bcd { elemento } => format!("Boot (BCD): {}", elemento.nome()),
            Self::Paginacao { .. } => "Arquivo de paginação".into(),
        }
    }
}

/// O boot pode ser mexido? Sem saber, não.
fn boot_liberado<S: Sistema>(s: &S) -> bool {
    matches!(s.ler_dword(Raiz::Hklm, FVE, PERFIL_BCD), Ok(None | Some(0)))
}

/// O elemento está em "sim"? Erro = não deu para ler.
fn em_sim<B: Boot>(b: &B, e: ElementoBcd) -> Result<bool, String> {
    Ok(elementos(&b.enumerar()?)?
        .get(e.nome())
        .is_some_and(|v| sim(v)))
}

fn paginacao<S: Sistema>(s: &S) -> Result<Option<Vec<u16>>, String> {
    s.ler_multi(Raiz::Hklm, MEMORIA, PAGING_FILES)
}

/// O que falta gravar e o que saiu do plano. O que não dá para ler fica como
/// está.
pub fn planejar<E: Energia, B: Boot, S: Sistema>(
    energia: &E,
    boot: &B,
    s: &S,
    x3d_de_dois_ccds: bool,
    plano: &Plan,
    cat: &Catalogo,
    estado: &Estado,
) -> (Vec<AjusteAmbiente>, Vec<OriginalAmbiente>) {
    let desejados: Vec<AlvoAmbiente> = plano
        .sistema_global
        .iter()
        .filter_map(|m| cat.get(&m.setting)?.ambiente)
        .collect();
    let quer = |a| desejados.contains(&a);
    let mut ajustes = planejar_energia(energia, x3d_de_dois_ccds, &quer);
    ajustes.extend(planejar_boot(boot, s, &quer));
    ajustes.extend(planejar_paginacao(s, &quer));

    let reverter = estado
        .ambiente
        .iter()
        .filter(|o| !quer(o.alvo()))
        .cloned()
        .collect();
    (ajustes, reverter)
}

/// Os índices de energia e, depois deles, a troca de plano.
fn planejar_energia<E: Energia>(
    energia: &E,
    x3d_de_dois_ccds: bool,
    quer: &impl Fn(AlvoAmbiente) -> bool,
) -> Vec<AjusteAmbiente> {
    // Os índices se corrigem no plano que vai ficar ativo.
    let (destino, troca) = plano_de_destino(energia, x3d_de_dois_ccds, quer);
    let mut ajustes = Vec::new();
    if let Some(p) = destino {
        ajustes = planejar_indices(energia, p, quer);
    }
    ajustes.extend(troca);
    ajustes
}

/// O plano de energia que vai ficar ativo (`None` = energia fora do plano ou
/// plano ativo ilegível) e a troca para chegar a ele, se houver.
fn plano_de_destino<E: Energia>(
    energia: &E,
    x3d_de_dois_ccds: bool,
    quer: &impl Fn(AlvoAmbiente) -> bool,
) -> (Option<Guid>, Option<AjusteAmbiente>) {
    let mut troca = None;
    let mut destino = None;
    if quer(AlvoAmbiente::CpuOcioso)
        || quer(AlvoAmbiente::EstacionamentoDeNucleos)
        || quer(AlvoAmbiente::PlanoX3d)
    {
        destino = energia.plano_ativo().ok();
        if let Some(ativo) = destino
            && quer(AlvoAmbiente::PlanoX3d)
            && x3d_de_dois_ccds
            && ativo != EQUILIBRADO
            && energia.plano_existe(EQUILIBRADO)
        {
            troca = Some(AjusteAmbiente::Plano { de: ativo });
            destino = Some(EQUILIBRADO);
        }
    }
    (destino, troca)
}

/// Os índices do plano `p` a corrigir, na tomada e na bateria.
fn planejar_indices<E: Energia>(
    energia: &E,
    p: Guid,
    quer: &impl Fn(AlvoAmbiente) -> bool,
) -> Vec<AjusteAmbiente> {
    let mut ajustes = Vec::new();
    for fonte in Fonte::TODAS {
        let ler = |indice| energia.ler(p, indice, fonte).ok();
        if quer(AlvoAmbiente::CpuOcioso) && ler(Indice::CpuOciosoDesligado) == Some(1) {
            ajustes.push(AjusteAmbiente::Indice {
                plano: p,
                indice: Indice::CpuOciosoDesligado,
                fonte,
                de: 1,
                para: 0,
            });
        }
        // 100 só faz mal onde não é o padrão do próprio plano.
        if quer(AlvoAmbiente::EstacionamentoDeNucleos)
            && ler(Indice::MinimoDeNucleos) == Some(100)
            && let Some(padrao) = energia.padrao(p, Indice::MinimoDeNucleos, fonte)
            && padrao < 100
        {
            ajustes.push(AjusteAmbiente::Indice {
                plano: p,
                indice: Indice::MinimoDeNucleos,
                fonte,
                de: 100,
                para: padrao,
            });
        }
    }
    ajustes
}

/// Os elementos do BCD que o plano quer apagar e que estão em "sim".
fn planejar_boot<B: Boot, S: Sistema>(
    boot: &B,
    s: &S,
    quer: &impl Fn(AlvoAmbiente) -> bool,
) -> Vec<AjusteAmbiente> {
    let bcd: Vec<ElementoBcd> = [
        ElementoBcd::UsePlatformClock,
        ElementoBcd::UsePlatformTick,
        ElementoBcd::DisableDynamicTick,
    ]
    .into_iter()
    .filter(|&elemento| quer(OriginalAmbiente::Bcd { elemento }.alvo()))
    .collect();
    if !bcd.is_empty()
        && boot_liberado(s)
        && let Ok(lido) = boot.enumerar().and_then(|t| elementos(&t))
    {
        return bcd
            .into_iter()
            .filter(|e| lido.get(e.nome()).is_some_and(|v| sim(v)))
            .map(|elemento| AjusteAmbiente::Bcd { elemento })
            .collect();
    }
    Vec::new()
}

/// Volta ao arquivo gerenciado pelo sistema quem está sem arquivo de paginação.
fn planejar_paginacao<S: Sistema>(
    s: &S,
    quer: &impl Fn(AlvoAmbiente) -> bool,
) -> Option<AjusteAmbiente> {
    // Sem a chave, não é o Windows que se conhece: não mexe.
    if quer(AlvoAmbiente::ArquivoDePaginacao)
        && s.chave_existe(Raiz::Hklm, MEMORIA)
        && let Ok(de) = paginacao(s)
        && de.as_deref().is_none_or(|d| textos_multi(d).is_empty())
    {
        return Some(AjusteAmbiente::Paginacao { de });
    }
    None
}

/// Grava um ajuste e diz se a releitura o confirma.
fn gravar<E: Energia, B: Boot, S: Sistema>(
    energia: &mut E,
    boot: &mut B,
    s: &mut S,
    a: &AjusteAmbiente,
) -> Result<bool, String> {
    Ok(match *a {
        AjusteAmbiente::Indice {
            plano,
            indice,
            fonte,
            para,
            ..
        } => {
            energia.gravar(plano, indice, fonte, para)?;
            energia.ler(plano, indice, fonte)? == para
        }
        AjusteAmbiente::Plano { .. } => {
            energia.ativar(EQUILIBRADO)?;
            energia.plano_ativo()? == EQUILIBRADO
        }
        AjusteAmbiente::Bcd { elemento } => {
            boot.apagar(elemento)?;
            !elementos(&boot.enumerar()?)?.contains_key(elemento.nome())
        }
        AjusteAmbiente::Paginacao { .. } => {
            let novo = multi(&[PAGINACAO_AUTOMATICA]);
            s.gravar_multi(Raiz::Hklm, MEMORIA, PAGING_FILES, &novo)?;
            paginacao(s)? == Some(novo)
        }
    })
}

/// O que aconteceu ao voltar um original.
enum Volta {
    Feita,
    /// O plano de energia do original não existe mais.
    SemOndeVoltar,
    NaoConfirmada,
}

impl Volta {
    fn conferida(ok: bool) -> Self {
        if ok { Self::Feita } else { Self::NaoConfirmada }
    }
}

fn restaurar<E: Energia, B: Boot, S: Sistema>(
    energia: &mut E,
    boot: &mut B,
    s: &mut S,
    o: &OriginalAmbiente,
) -> Result<Volta, String> {
    Ok(match *o {
        OriginalAmbiente::Indice {
            plano,
            indice,
            fonte,
            valor,
        } => {
            if !energia.plano_existe(plano) {
                return Ok(Volta::SemOndeVoltar);
            }
            energia.gravar(plano, indice, fonte, valor)?;
            if energia.plano_ativo()? == plano {
                energia.ativar(plano)?;
            }
            Volta::conferida(energia.ler(plano, indice, fonte)? == valor)
        }
        OriginalAmbiente::Plano { anterior } => {
            if !energia.plano_existe(anterior) {
                return Ok(Volta::SemOndeVoltar);
            }
            energia.ativar(anterior)?;
            Volta::conferida(energia.plano_ativo()? == anterior)
        }
        OriginalAmbiente::Bcd { elemento } => {
            if !boot_liberado(s) {
                return Err("o BitLocker usa um perfil próprio de validação do boot".into());
            }
            boot.ligar(elemento)?;
            Volta::conferida(em_sim(boot, elemento)?)
        }
        OriginalAmbiente::Paginacao { ref anterior } => {
            match anterior {
                Some(d) => s.gravar_multi(Raiz::Hklm, MEMORIA, PAGING_FILES, d)?,
                None => s.apagar_valor(Raiz::Hklm, MEMORIA, PAGING_FILES)?,
            }
            Volta::conferida(paginacao(s)? == *anterior)
        }
    })
}

/// Volta os originais dados, tirando do estado os que não têm mais o que
/// voltar.
fn voltar<E: Energia, B: Boot, S: Sistema>(
    energia: &mut E,
    boot: &mut B,
    s: &mut S,
    estado: &mut Estado,
    originais: &[OriginalAmbiente],
    r: &mut Resultado,
) {
    for o in originais {
        match restaurar(energia, boot, s, o) {
            Ok(Volta::NaoConfirmada) => r
                .falhas
                .push(format!("{}: não voltou ao original", o.descricao())),
            Ok(volta) => {
                if matches!(volta, Volta::Feita) {
                    r.confirmadas += 1;
                }
                estado.ambiente.retain(|x| !x.mesmo(o));
            }
            Err(e) => r.falhas.push(format!("voltar {}: {e}", o.descricao())),
        }
    }
}

/// Grava os ajustes e volta os que saíram do plano, conferindo relendo.
/// Desligado, não faz nada.
///
/// `persistir` é chamado com os originais já registrados **antes** de
/// qualquer gravação, e de novo no fim.
#[allow(clippy::too_many_arguments)]
pub fn aplicar<E: Energia, B: Boot, S: Sistema>(
    energia: &mut E,
    boot: &mut B,
    s: &mut S,
    estado: &mut Estado,
    ajustes: &[AjusteAmbiente],
    reverter: &[OriginalAmbiente],
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    if !estado.ligado || (ajustes.is_empty() && reverter.is_empty()) {
        return Ok(r);
    }
    for a in ajustes {
        let o = a.original();
        if !estado.ambiente.iter().any(|x| x.mesmo(&o)) {
            estado.ambiente.push(o);
        }
    }
    persistir(estado)?;
    for a in ajustes {
        match gravar(energia, boot, s, a) {
            Ok(true) => r.confirmadas += 1,
            Ok(false) => r
                .falhas
                .push(format!("{}: não confirmado na releitura", a.descricao())),
            Err(e) => r.falhas.push(format!("{}: {e}", a.descricao())),
        }
    }
    // Um índice gravado no plano ativo só vale depois de ativá-lo de novo.
    if let Ok(ativo) = energia.plano_ativo()
        && ajustes
            .iter()
            .any(|a| matches!(a, AjusteAmbiente::Indice { plano, .. } if *plano == ativo))
        && let Err(e) = energia.ativar(ativo)
    {
        r.falhas.push(e);
    }
    voltar(energia, boot, s, estado, reverter, &mut r);
    persistir(estado)?;
    Ok(r)
}

/// Desfazer: volta todos ao original. O que não voltou continua registrado.
pub fn desfazer<E: Energia, B: Boot, S: Sistema>(
    energia: &mut E,
    boot: &mut B,
    s: &mut S,
    estado: &mut Estado,
    mut persistir: impl FnMut(&Estado) -> Result<(), String>,
) -> Result<Resultado, String> {
    let mut r = Resultado::default();
    if estado.ambiente.is_empty() {
        return Ok(r);
    }
    let originais = estado.ambiente.clone();
    voltar(energia, boot, s, estado, &originais, &mut r);
    persistir(estado)?;
    Ok(r)
}

#[cfg(test)]
pub(crate) mod testes {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashMap};
    use std::rc::Rc;

    use super::*;
    use crate::motor::energia::ALTO_DESEMPENHO;
    use crate::motor::sistema::testes::SistemaFalso;
    use crate::nucleo::{Capabilities, ConjuntoRegras, EstadoHags, avaliar};

    type Indices = HashMap<(Guid, Indice, Fonte), u32>;

    /// Equilibrado (ativo) e Alto desempenho, nos padrões.
    #[derive(Debug, Clone)]
    pub(crate) struct EnergiaFalsa {
        pub(crate) ativo: Guid,
        pub(crate) planos: Vec<Guid>,
        pub(crate) valores: Indices,
        padroes: Indices,
        ativacoes: Vec<Guid>,
    }

    impl Default for EnergiaFalsa {
        fn default() -> Self {
            let mut padroes = Indices::new();
            for (plano, tomada, bateria) in [(EQUILIBRADO, 100, 10), (ALTO_DESEMPENHO, 100, 100)] {
                for (fonte, nucleos) in [(Fonte::Tomada, tomada), (Fonte::Bateria, bateria)] {
                    padroes.insert((plano, Indice::CpuOciosoDesligado, fonte), 0);
                    padroes.insert((plano, Indice::MinimoDeNucleos, fonte), nucleos);
                }
            }
            Self {
                ativo: EQUILIBRADO,
                planos: vec![EQUILIBRADO, ALTO_DESEMPENHO],
                valores: padroes.clone(),
                padroes,
                ativacoes: Vec::new(),
            }
        }
    }

    impl EnergiaFalsa {
        pub(crate) fn definir(&mut self, plano: Guid, indice: Indice, fonte: Fonte, v: u32) {
            self.valores.insert((plano, indice, fonte), v);
        }
    }

    impl Energia for EnergiaFalsa {
        fn plano_ativo(&self) -> Result<Guid, String> {
            Ok(self.ativo)
        }
        fn plano_existe(&self, plano: Guid) -> bool {
            self.planos.contains(&plano)
        }
        fn ler(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Result<u32, String> {
            self.valores
                .get(&(plano, indice, fonte))
                .copied()
                .ok_or_else(|| "plano sem o índice".into())
        }
        fn padrao(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Option<u32> {
            self.padroes.get(&(plano, indice, fonte)).copied()
        }
        fn gravar(
            &mut self,
            plano: Guid,
            indice: Indice,
            fonte: Fonte,
            valor: u32,
        ) -> Result<(), String> {
            self.definir(plano, indice, fonte, valor);
            Ok(())
        }
        fn ativar(&mut self, plano: Guid) -> Result<(), String> {
            if !self.plano_existe(plano) {
                return Err("plano inexistente".into());
            }
            self.ativo = plano;
            self.ativacoes.push(plano);
            Ok(())
        }
    }

    /// Como o app a vê: o estado continua entre uma operação e outra.
    impl Energia for Rc<RefCell<EnergiaFalsa>> {
        fn plano_ativo(&self) -> Result<Guid, String> {
            self.borrow().plano_ativo()
        }
        fn plano_existe(&self, plano: Guid) -> bool {
            self.borrow().plano_existe(plano)
        }
        fn ler(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Result<u32, String> {
            self.borrow().ler(plano, indice, fonte)
        }
        fn padrao(&self, plano: Guid, indice: Indice, fonte: Fonte) -> Option<u32> {
            self.borrow().padrao(plano, indice, fonte)
        }
        fn gravar(
            &mut self,
            plano: Guid,
            indice: Indice,
            fonte: Fonte,
            valor: u32,
        ) -> Result<(), String> {
            self.borrow_mut().gravar(plano, indice, fonte, valor)
        }
        fn ativar(&mut self, plano: Guid) -> Result<(), String> {
            self.borrow_mut().ativar(plano)
        }
    }

    /// BCD em memória; responde como o `bcdedit` em inglês ou em português.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct BootFalso {
        /// Elemento → ligado.
        pub(crate) elementos: BTreeMap<&'static str, bool>,
        pub(crate) portugues: bool,
        /// Sem administrador: o `bcdedit` não lê.
        negado: bool,
        gravacoes: usize,
    }

    impl Boot for BootFalso {
        fn enumerar(&self) -> Result<String, String> {
            if self.negado {
                return Err("bcdedit: acesso negado".into());
            }
            let (titulo, id, sim, nao) = if self.portugues {
                (
                    "Carregador de Inicialização do Windows",
                    "identificador",
                    "Sim",
                    "Não",
                )
            } else {
                ("Windows Boot Loader", "identifier", "Yes", "No")
            };
            let mut s = format!(
                "\r\n{titulo}\r\n-------------------\r\n{id}           {{current}}\r\n\
                 path                    \\WINDOWS\\system32\\winload.efi\r\n"
            );
            for (nome, ligado) in &self.elementos {
                let v = if *ligado { sim } else { nao };
                s += &format!("{nome:<24}{v}\r\n");
            }
            Ok(s)
        }
        fn ligar(&mut self, e: ElementoBcd) -> Result<(), String> {
            self.gravacoes += 1;
            self.elementos.insert(e.nome(), true);
            Ok(())
        }
        fn apagar(&mut self, e: ElementoBcd) -> Result<(), String> {
            self.gravacoes += 1;
            self.elementos.remove(e.nome());
            Ok(())
        }
    }

    impl Boot for Rc<RefCell<BootFalso>> {
        fn enumerar(&self) -> Result<String, String> {
            self.borrow().enumerar()
        }
        fn ligar(&mut self, e: ElementoBcd) -> Result<(), String> {
            self.borrow_mut().ligar(e)
        }
        fn apagar(&mut self, e: ElementoBcd) -> Result<(), String> {
            self.borrow_mut().apagar(e)
        }
    }

    /// Um PC: energia, boot e registro (com o arquivo de paginação
    /// automático).
    #[derive(Debug, Clone)]
    struct Pc {
        energia: EnergiaFalsa,
        boot: BootFalso,
        registro: SistemaFalso,
        x3d: bool,
        estado: Estado,
    }

    fn ok(_: &Estado) -> Result<(), String> {
        Ok(())
    }

    impl Pc {
        fn novo() -> Self {
            let mut registro = SistemaFalso::default();
            registro
                .gravar_multi(
                    Raiz::Hklm,
                    MEMORIA,
                    PAGING_FILES,
                    &multi(&[PAGINACAO_AUTOMATICA]),
                )
                .unwrap();
            registro.gravacoes = 0;
            Self {
                energia: EnergiaFalsa::default(),
                boot: BootFalso::default(),
                registro,
                x3d: false,
                estado: Estado::default(),
            }
        }

        /// Um PC com este `PagingFiles` (`None` = sem o valor).
        fn com_paginacao(dado: Option<Vec<u16>>) -> Self {
            let mut pc = Self::novo();
            match dado {
                Some(d) => pc
                    .registro
                    .gravar_multi(Raiz::Hklm, MEMORIA, PAGING_FILES, &d)
                    .unwrap(),
                None => pc
                    .registro
                    .apagar_valor(Raiz::Hklm, MEMORIA, PAGING_FILES)
                    .unwrap(),
            }
            pc.registro.gravacoes = 0;
            pc
        }

        /// O que as regras embutidas pedem.
        fn planejar(&self) -> (Vec<AjusteAmbiente>, Vec<OriginalAmbiente>) {
            let regras = ConjuntoRegras::embutido().unwrap();
            let caps = Capabilities::sem_nvidia(EstadoHags::Desconhecido);
            let plano = avaliar(&caps, &[], &self.estado.preferencias, &regras);
            planejar(
                &self.energia,
                &self.boot,
                &self.registro,
                self.x3d,
                &plano,
                &regras.catalogo,
                &self.estado,
            )
        }

        fn aplicar(&mut self) -> Resultado {
            let (aj, rev) = self.planejar();
            aplicar(
                &mut self.energia,
                &mut self.boot,
                &mut self.registro,
                &mut self.estado,
                &aj,
                &rev,
                ok,
            )
            .unwrap()
        }

        fn desfazer(&mut self) -> Resultado {
            desfazer(
                &mut self.energia,
                &mut self.boot,
                &mut self.registro,
                &mut self.estado,
                ok,
            )
            .unwrap()
        }

        /// Tudo o que os ajustes podem mudar na máquina.
        fn retrato(&self) -> impl PartialEq + std::fmt::Debug + use<> {
            (
                self.energia.ativo,
                self.energia.valores.clone(),
                self.boot.elementos.clone(),
                self.registro.chaves.clone(),
            )
        }

        fn nada_a_fazer(&self) -> bool {
            self.planejar() == (Vec::new(), Vec::new())
        }

        /// Aplica, confere que não sobra nada, e o Desfazer volta exato.
        fn ida_e_volta(&mut self, ajustes: usize) {
            let original = self.retrato();
            assert_eq!(self.planejar().0.len(), ajustes);
            let r = self.aplicar();
            assert_eq!((r.confirmadas, r.falhas), (ajustes, Vec::new()));
            assert!(self.nada_a_fazer(), "{:?}", self.planejar());
            let r = self.desfazer();
            assert_eq!((r.confirmadas, r.falhas), (ajustes, Vec::new()));
            assert!(self.estado.ambiente.is_empty());
            assert_eq!(self.retrato(), original);
        }
    }

    #[test]
    fn nos_padroes_nada_e_mexido() {
        let mut pc = Pc::novo();
        for x3d in [false, true] {
            pc.x3d = x3d;
            assert!(pc.nada_a_fazer(), "{:?}", pc.planejar());
        }
        // Outro plano também está bom fora do X3D.
        pc.x3d = false;
        pc.energia.ativo = ALTO_DESEMPENHO;
        assert!(pc.nada_a_fazer(), "{:?}", pc.planejar());
    }

    #[test]
    fn cpu_idle_desligado_e_religado_no_plano_ativo() {
        let mut pc = Pc::novo();
        pc.energia.ativo = ALTO_DESEMPENHO;
        for f in Fonte::TODAS {
            pc.energia
                .definir(ALTO_DESEMPENHO, Indice::CpuOciosoDesligado, f, 1);
        }
        // O de um plano que não está ativo não faz mal.
        pc.energia
            .definir(EQUILIBRADO, Indice::CpuOciosoDesligado, Fonte::Tomada, 1);
        pc.clone().ida_e_volta(2);
        pc.aplicar();
        assert_eq!(pc.energia.ativo, ALTO_DESEMPENHO);
        // O plano é ativado de novo para o índice valer.
        assert_eq!(pc.energia.ativacoes, [ALTO_DESEMPENHO]);
        let ler = |p| pc.energia.ler(p, Indice::CpuOciosoDesligado, Fonte::Tomada);
        assert_eq!((ler(ALTO_DESEMPENHO), ler(EQUILIBRADO)), (Ok(0), Ok(1)));
    }

    #[test]
    fn estacionamento_volta_ao_padrao_do_plano() {
        let mut pc = Pc::novo();
        let definir = |pc: &mut Pc, f, v| {
            pc.energia
                .definir(EQUILIBRADO, Indice::MinimoDeNucleos, f, v);
        };
        // Na bateria o padrão é 10; na tomada, o próprio 100.
        definir(&mut pc, Fonte::Bateria, 100);
        assert_eq!(
            pc.planejar().0,
            [AjusteAmbiente::Indice {
                plano: EQUILIBRADO,
                indice: Indice::MinimoDeNucleos,
                fonte: Fonte::Bateria,
                de: 100,
                para: 10,
            }]
        );
        pc.clone().ida_e_volta(1);
        // Um valor que não desliga o estacionamento fica.
        definir(&mut pc, Fonte::Bateria, 50);
        assert!(pc.nada_a_fazer());
        // Sem o padrão do Windows, não se sabe para onde voltar.
        definir(&mut pc, Fonte::Bateria, 100);
        pc.energia.padroes.clear();
        assert!(pc.nada_a_fazer());
    }

    #[test]
    fn x3d_de_dois_ccds_volta_ao_equilibrado() {
        let mut pc = Pc::novo();
        pc.energia.ativo = ALTO_DESEMPENHO;
        assert!(pc.nada_a_fazer());
        pc.x3d = true;
        assert_eq!(
            pc.planejar().0,
            [AjusteAmbiente::Plano {
                de: ALTO_DESEMPENHO
            }]
        );
        pc.clone().ida_e_volta(1);
        // Sem o Equilibrado, não há para onde trocar.
        pc.energia.planos = vec![ALTO_DESEMPENHO];
        assert!(pc.nada_a_fazer());
    }

    #[test]
    fn x3d_corrige_os_indices_do_plano_que_vai_ficar_ativo() {
        let mut pc = Pc::novo();
        pc.x3d = true;
        pc.energia.ativo = ALTO_DESEMPENHO;
        for p in [ALTO_DESEMPENHO, EQUILIBRADO] {
            pc.energia
                .definir(p, Indice::CpuOciosoDesligado, Fonte::Tomada, 1);
        }
        // O índice do Equilibrado e a troca de plano; o outro plano fica.
        pc.clone().ida_e_volta(2);
        pc.aplicar();
        assert!(pc.nada_a_fazer());
        assert_eq!(
            pc.energia
                .ler(ALTO_DESEMPENHO, Indice::CpuOciosoDesligado, Fonte::Tomada),
            Ok(1)
        );
    }

    #[test]
    fn plano_anterior_apagado_nao_trava_o_desfazer() {
        let mut pc = Pc::novo();
        pc.x3d = true;
        pc.energia.ativo = ALTO_DESEMPENHO;
        pc.aplicar();
        pc.energia.planos = vec![EQUILIBRADO];
        let r = pc.desfazer();
        assert_eq!(r, Resultado::default());
        assert!(pc.estado.ambiente.is_empty());
        assert_eq!(pc.energia.ativo, EQUILIBRADO);
    }

    #[test]
    fn plano_trocado_pelo_usuario_volta_a_ser_trocado_e_o_original_fica() {
        let mut pc = Pc::novo();
        pc.x3d = true;
        pc.energia.ativo = ALTO_DESEMPENHO;
        pc.aplicar();
        let outro = Guid(7);
        pc.energia.planos.push(outro);
        pc.energia.ativo = outro;
        pc.aplicar();
        assert_eq!(pc.energia.ativo, EQUILIBRADO);
        pc.desfazer();
        assert_eq!(pc.energia.ativo, ALTO_DESEMPENHO);
    }

    #[test]
    fn opcoes_de_boot_forcadas_sao_apagadas_em_ingles_e_em_portugues() {
        for portugues in [false, true] {
            let mut pc = Pc::novo();
            pc.boot.portugues = portugues;
            pc.boot.elementos = BTreeMap::from([
                ("useplatformclock", true),
                ("useplatformtick", true),
                ("disabledynamictick", true),
            ]);
            pc.clone().ida_e_volta(3);
            pc.aplicar();
            assert!(pc.boot.elementos.is_empty(), "{portugues}");
            // Em "não", é o padrão: fica.
            pc.boot.elementos =
                BTreeMap::from([("useplatformclock", false), ("disabledynamictick", false)]);
            assert!(pc.nada_a_fazer(), "{portugues}");
        }
    }

    #[test]
    fn boot_que_nao_da_para_ler_ou_protegido_nao_e_mexido() {
        let mut pc = Pc::novo();
        pc.boot.elementos.insert("useplatformclock", true);
        pc.boot.negado = true;
        assert!(pc.nada_a_fazer());
        pc.boot.negado = false;
        // Perfil do BitLocker com validação própria do BCD.
        pc.registro
            .gravar_dword(Raiz::Hklm, FVE, PERFIL_BCD, 1)
            .unwrap();
        assert!(pc.nada_a_fazer());
        pc.registro
            .gravar_dword(Raiz::Hklm, FVE, PERFIL_BCD, 0)
            .unwrap();
        pc.aplicar();
        assert!(pc.boot.elementos.is_empty());
        // Ligada a proteção depois: o Desfazer também não mexe, e avisa.
        pc.registro
            .gravar_dword(Raiz::Hklm, FVE, PERFIL_BCD, 1)
            .unwrap();
        let r = pc.desfazer();
        assert_eq!((r.confirmadas, r.falhas.len()), (0, 1));
        assert_eq!(pc.estado.ambiente.len(), 1);
        assert_eq!(pc.boot.gravacoes, 1);
    }

    #[test]
    fn sem_arquivo_de_paginacao_volta_ao_gerenciado() {
        // Sem o valor, lista vazia e texto vazio.
        for antes in [None, Some(Vec::new()), Some(vec![0]), Some(multi(&[""]))] {
            let mut pc = Pc::com_paginacao(antes.clone());
            pc.clone().ida_e_volta(1);
            pc.aplicar();
            assert_eq!(
                paginacao(&pc.registro),
                Ok(Some(multi(&[r"?:\pagefile.sys"])))
            );
            pc.desfazer();
            assert_eq!(paginacao(&pc.registro), Ok(antes));
        }
    }

    #[test]
    fn arquivo_de_paginacao_do_usuario_nao_e_tocado() {
        for arquivos in [
            &[r"c:\pagefile.sys 4096 8192"][..],
            &[r"c:\pagefile.sys 0 0"],
            &[r"c:\pagefile.sys"],
            &[r"d:\pagefile.sys 1024 1024", r"c:\pagefile.sys 16 16"],
            &[PAGINACAO_AUTOMATICA],
        ] {
            let pc = Pc::com_paginacao(Some(multi(arquivos)));
            assert!(pc.nada_a_fazer(), "{arquivos:?}");
        }
        // Sem a chave, ou com outro tipo no lugar, não dá para saber.
        let mut pc = Pc::novo();
        pc.registro = SistemaFalso::default();
        assert!(pc.nada_a_fazer());
        pc.registro
            .gravar_texto(Raiz::Hklm, MEMORIA, PAGING_FILES, "")
            .unwrap();
        assert!(pc.nada_a_fazer());
    }

    #[test]
    fn original_salvo_antes_e_sem_salvar_nada_e_gravado() {
        let mut pc = Pc::com_paginacao(None);
        pc.boot.elementos.insert("useplatformclock", true);
        let original = pc.retrato();
        let (aj, rev) = pc.planejar();
        let r = aplicar(
            &mut pc.energia,
            &mut pc.boot,
            &mut pc.registro,
            &mut pc.estado,
            &aj,
            &rev,
            |_| Err("disco".into()),
        );
        assert!(r.is_err());
        assert_eq!(pc.retrato(), original);
        assert_eq!((pc.boot.gravacoes, pc.registro.gravacoes), (0, 0));
    }

    #[test]
    fn desligado_nao_grava() {
        let mut pc = Pc::com_paginacao(None);
        pc.estado.ligado = false;
        assert_eq!(pc.aplicar(), Resultado::default());
        assert_eq!(pc.registro.gravacoes, 0);
    }

    #[test]
    fn saiu_do_plano_volta_ao_original() {
        let mut pc = Pc::com_paginacao(None);
        pc.boot.elementos.insert("disabledynamictick", true);
        pc.x3d = true;
        pc.energia.ativo = ALTO_DESEMPENHO;
        let original = pc.retrato();
        pc.aplicar();
        // Uma versão sem as regras.
        let (aj, rev) = planejar(
            &pc.energia,
            &pc.boot,
            &pc.registro,
            pc.x3d,
            &Plan::default(),
            &ConjuntoRegras::embutido().unwrap().catalogo,
            &pc.estado,
        );
        assert!(aj.is_empty());
        assert_eq!(rev.len(), 3);
        let r = aplicar(
            &mut pc.energia,
            &mut pc.boot,
            &mut pc.registro,
            &mut pc.estado,
            &aj,
            &rev,
            ok,
        )
        .unwrap();
        assert_eq!((r.confirmadas, r.falhas), (3, Vec::new()));
        assert!(pc.estado.ambiente.is_empty());
        assert_eq!(pc.retrato(), original);
    }

    #[test]
    fn originais_sobrevivem_ao_arquivo_de_estado() {
        let mut pc = Pc::com_paginacao(Some(multi(&[])));
        pc.boot.elementos.insert("useplatformtick", true);
        pc.x3d = true;
        pc.energia.ativo = ALTO_DESEMPENHO;
        pc.energia
            .definir(EQUILIBRADO, Indice::CpuOciosoDesligado, Fonte::Bateria, 1);
        pc.aplicar();
        assert_eq!(pc.estado.ambiente.len(), 4);
        let json = serde_json::to_string(&pc.estado).unwrap();
        assert_eq!(serde_json::from_str::<Estado>(&json).unwrap(), pc.estado);
        assert!(json.contains(&ALTO_DESEMPENHO.to_string()), "{json}");
    }
}
