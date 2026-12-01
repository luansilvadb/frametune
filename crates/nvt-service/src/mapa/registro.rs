//! Registro das funcionalidades (`regras/funcionalidades.toml`), embutido no
//! binário e validado na carga.

use std::collections::{BTreeMap, BTreeSet};

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

pub const FUNCIONALIDADES_TOML: &str = include_str!("../../../../regras/funcionalidades.toml");
pub const VERSAO_SCHEMA: u32 = 1;

/// Prefixos aceitos em `cobre`, e se a chave pertence a uma entrada só.
pub const PREFIXOS: &[(&str, bool)] = &[
    ("regra", true),
    ("ipc", true),
    ("cmd", true),
    ("launcher", true),
    ("jogo", true),
    ("flag", false),
    ("processo", false),
    ("controle", false),
    ("escrita", false),
    ("rede", false),
    ("executa", false),
];

/// Enum fechado com o nome do TOML (e da linha de comando) e o rótulo exibido.
macro_rules! enum_fechado {
    ($nome:ident { $($var:ident = $texto:literal, $rotulo:literal;)+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
        pub enum $nome {
            $(#[serde(rename = $texto)] #[value(name = $texto)] $var,)+
        }

        impl $nome {
            pub fn rotulo(self) -> &'static str {
                match self { $(Self::$var => $rotulo),+ }
            }
        }
    };
}

enum_fechado!(Area {
    Driver = "driver", "Driver";
    Servico = "servico", "Serviço";
    Windows = "windows", "Windows e arquivos de jogo";
    Interface = "interface", "Interface";
    Deteccao = "deteccao", "Detecção";
    Atualizacao = "atualizacao", "Atualização e ferramentas";
});

impl Area {
    /// Sigla usada no ID (`F-<sigla>-<número>`).
    fn sigla(self) -> &'static str {
        match self {
            Self::Driver => "DRV",
            Self::Servico => "SRV",
            Self::Windows => "WIN",
            Self::Interface => "UI",
            Self::Deteccao => "DET",
            Self::Atualizacao => "ATU",
        }
    }
}

enum_fechado!(TipoAtivacao {
    Sozinha = "sozinha", "sozinha";
    Clique = "clique", "clique";
    Preferencia = "preferencia", "prefer.";
    Aceite = "aceite", "aceite";
    Comando = "comando", "comando";
    Instalacao = "instalacao", "instal.";
    SemCaminhoNaUi = "sem_caminho_na_ui", "sem tela";
    Desligada = "desligada", "deslig.";
});

enum_fechado!(TipoEfeito {
    Grava = "grava", "grava";
    Rede = "rede", "rede";
    Executa = "executa", "executa";
    Protege = "protege", "protege";
    Le = "le", "lê";
    Mostra = "mostra", "mostra";
});

impl TipoEfeito {
    /// Grava, usa a rede ou executa (não só lê, mostra ou protege).
    pub fn age(self) -> bool {
        matches!(self, Self::Grava | Self::Rede | Self::Executa)
    }
}

enum_fechado!(Executor {
    Servico = "servico", "serviço (SYSTEM)";
    Agente = "agente", "agente (conta da pessoa)";
    Ui = "ui", "interface (conta da pessoa)";
    Instalador = "instalador", "instalador";
    Administrador = "administrador", "administrador, no console";
    Desenvolvedor = "desenvolvedor", "desenvolvedor";
    Ci = "ci", "CI";
    Ninguem = "ninguem", "ninguém";
});

enum_fechado!(EstadoCodigo {
    Ativa = "ativa", "ativa";
    AtivaSemCaminhoNaUi = "ativa_sem_caminho_na_ui", "ativa sem caminho na tela";
    DesligadaNaRelease = "desligada_na_release", "desligada na release";
    SoDesenvolvedor = "so_desenvolvedor", "só desenvolvedor";
    SoBuildDeTeste = "so_build_de_teste", "só build de teste";
    CodigoSemUso = "codigo_sem_uso", "código sem uso";
});

impl EstadoCodigo {
    pub fn ativa(self) -> bool {
        matches!(self, Self::Ativa | Self::AtivaSemCaminhoNaUi)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ativacao {
    pub tipo: TipoAtivacao,
    pub texto: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Efeito {
    pub tipo: TipoEfeito,
    #[serde(default)]
    pub onde: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Desfaz {
    pub como: String,
    #[serde(default)]
    pub nao_desfaz: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defeito {
    pub texto: String,
    pub arquivo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Funcionalidade {
    pub id: String,
    /// Conferida por quem mantém o projeto (não é o aceite da pessoa).
    pub revisado: bool,
    pub area: Area,
    pub o_que_faz: String,
    pub ativacao: Ativacao,
    pub efeito: Vec<Efeito>,
    pub executor: Vec<Executor>,
    pub desfaz: Desfaz,
    pub estado: EstadoCodigo,
    #[serde(default)]
    pub defeitos: Vec<Defeito>,
    /// IDs antigos fundidos nesta entrada.
    #[serde(default)]
    pub apelidos: Vec<String>,
    /// Entradas relacionadas.
    #[serde(default)]
    pub ver: Vec<String>,
    #[serde(default)]
    pub cobre: Vec<String>,
}

impl Funcionalidade {
    /// Efeito principal (a carga garante ao menos um).
    pub fn principal(&self) -> TipoEfeito {
        self.efeito[0].tipo
    }

    pub fn tem_efeito(&self, tipo: TipoEfeito) -> bool {
        self.efeito.iter().any(|e| e.tipo == tipo)
    }

    /// Está na release, age sem clique e grava, usa a rede ou executa?
    pub fn age_sozinha(&self) -> bool {
        self.estado.ativa()
            && self.ativacao.tipo == TipoAtivacao::Sozinha
            && self.efeito.iter().any(|e| e.tipo.age())
    }

    /// O que vem depois de `prefixo:` nas chaves de `cobre`.
    pub fn chaves<'a>(&'a self, prefixo: &'a str) -> impl Iterator<Item = &'a str> {
        self.cobre
            .iter()
            .filter_map(move |c| c.strip_prefix(prefixo)?.strip_prefix(':'))
    }
}

/// Grupo do resumo: o que age sem clique.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sozinho {
    pub efeito: TipoEfeito,
    pub frase: String,
    pub funcionalidades: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registro {
    pub versao_schema: u32,
    #[serde(rename = "sozinho")]
    pub sozinhos: Vec<Sozinho>,
    #[serde(rename = "funcionalidade")]
    pub funcionalidades: Vec<Funcionalidade>,
}

impl Registro {
    pub fn embutido() -> Result<Self, String> {
        Self::carregar(FUNCIONALIDADES_TOML)
    }

    /// Lê e valida; o erro lista tudo o que está errado.
    pub fn carregar(texto: &str) -> Result<Self, String> {
        let r: Self = toml::from_str(texto)
            .map_err(|e| format!("regras/funcionalidades.toml não pôde ser lido:\n{e}"))?;
        let erros = r.erros();
        if erros.is_empty() {
            return Ok(r);
        }
        Err(format!(
            "regras/funcionalidades.toml tem {} erro(s):\n  {}",
            erros.len(),
            erros.join("\n  ")
        ))
    }

    /// As entradas com este ID ou apelido (um apelido pode ter ido para várias).
    pub fn buscar_id(&self, id: &str) -> Vec<&Funcionalidade> {
        let id = id.to_uppercase();
        if let Some(f) = self.funcionalidades.iter().find(|f| f.id == id) {
            return vec![f];
        }
        self.funcionalidades
            .iter()
            .filter(|f| f.apelidos.contains(&id))
            .collect()
    }

    fn erros(&self) -> Vec<String> {
        let mut erros = Vec::new();
        if self.versao_schema != VERSAO_SCHEMA {
            erros.push(format!(
                "versao_schema {} não suportada (esperada {VERSAO_SCHEMA})",
                self.versao_schema
            ));
        }
        let mut ids = BTreeSet::new();
        for f in &self.funcionalidades {
            if !ids.insert(f.id.as_str()) {
                erros.push(format!("{}: ID repetido", f.id));
            }
        }
        let mut donos = BTreeMap::new();
        for f in &self.funcionalidades {
            f.erros(&ids, &mut donos, &mut erros);
        }
        self.erros_do_resumo(&mut erros);
        erros
    }

    /// Tudo o que age sozinho está em exatamente um grupo, com o efeito dele.
    fn erros_do_resumo(&self, erros: &mut Vec<String>) {
        let por_id: BTreeMap<&str, &Funcionalidade> = self
            .funcionalidades
            .iter()
            .map(|f| (f.id.as_str(), f))
            .collect();
        let mut vistos = BTreeSet::new();
        for g in &self.sozinhos {
            for id in &g.funcionalidades {
                if !vistos.insert(id.as_str()) {
                    erros.push(format!("{id}: em mais de um grupo [[sozinho]]"));
                }
                match por_id.get(id.as_str()) {
                    None => erros.push(format!("[[sozinho]] cita {id}, que não existe")),
                    Some(f) if !f.age_sozinha() => {
                        erros.push(format!("{id}: está em [[sozinho]] e não age sozinha"));
                    }
                    Some(f) if !f.tem_efeito(g.efeito) => erros.push(format!(
                        "{id}: está num grupo [[sozinho]] de efeito que não tem"
                    )),
                    Some(_) => {}
                }
            }
        }
        for f in self.funcionalidades.iter().filter(|f| f.age_sozinha()) {
            if !vistos.contains(f.id.as_str()) {
                erros.push(format!("{}: age sozinha e falta em [[sozinho]]", f.id));
            }
        }
    }
}

fn id_valido(id: &str, area: Area) -> bool {
    id.strip_prefix("F-")
        .and_then(|r| r.strip_prefix(area.sigla())?.strip_prefix('-'))
        .is_some_and(|n| n.len() >= 2 && n.bytes().all(|b| b.is_ascii_digit()))
}

impl Funcionalidade {
    /// `donos`: quem já cobre cada chave exclusiva.
    fn erros<'a>(
        &'a self,
        ids: &BTreeSet<&str>,
        donos: &mut BTreeMap<&'a str, &'a str>,
        erros: &mut Vec<String>,
    ) {
        let mut erro = |m: String| erros.push(format!("{}: {m}", self.id));
        if !id_valido(&self.id, self.area) {
            erro(format!(
                "ID fora do formato F-{}-NN da área",
                self.area.sigla()
            ));
        }
        for (campo, texto) in [
            ("o_que_faz", &self.o_que_faz),
            ("ativacao.texto", &self.ativacao.texto),
            ("desfaz.como", &self.desfaz.como),
        ] {
            if texto.trim().is_empty() || texto.contains('\n') {
                erro(format!("{campo} vazio ou com mais de uma linha"));
            }
        }
        if self.efeito.is_empty() || self.executor.is_empty() {
            erro("efeito e executor não podem ser vazios".into());
        }
        for e in &self.efeito {
            if e.tipo.age() && e.onde.trim().is_empty() {
                erro(format!("efeito {} sem `onde`", e.tipo.rotulo()));
            }
        }
        for d in &self.defeitos {
            if d.texto.trim().is_empty() || d.arquivo.trim().is_empty() {
                erro("defeito sem texto ou arquivo".into());
            }
        }
        for a in self.apelidos.iter().filter(|a| ids.contains(a.as_str())) {
            erro(format!("apelido {a} ainda é o ID de outra entrada"));
        }
        for v in self.ver.iter().filter(|v| !ids.contains(v.as_str())) {
            erro(format!("`ver` cita {v}, que não existe"));
        }
        let mut proprias = BTreeSet::new();
        for c in &self.cobre {
            let exclusiva = c
                .split_once(':')
                .filter(|(_, v)| !v.trim().is_empty())
                .and_then(|(p, _)| PREFIXOS.iter().find(|(x, _)| *x == p))
                .map(|(_, e)| *e);
            match exclusiva {
                None => erro(format!("chave inválida em `cobre`: {c}")),
                Some(_) if !proprias.insert(c.as_str()) => {
                    erro(format!("chave repetida em `cobre`: {c}"));
                }
                Some(true) => {
                    if let Some(dono) = donos.insert(c, &self.id) {
                        erro(format!("{c} já é coberta por {dono}"));
                    }
                }
                Some(false) => {}
            }
        }
    }
}
