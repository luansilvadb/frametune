//! Leitura textual do código-fonte, compartilhada pelos testes que varrem o
//! workspace (`proibicoes.rs`, `pontos.rs` e, por `#[path]`, as travas do
//! registro em `nvt-service` e `nvt-ui`). As limitações estão em `proibicoes.rs`.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const DIRETORIOS_EXCLUIDOS: &[&str] = &["tests", "examples", "benches"];

/// Uma linha já processada pelo lexer.
pub struct Linha {
    /// Código sem comentários, com o conteúdo das strings preservado (usado na busca).
    pub busca: String,
    /// Código sem comentários e sem conteúdo de strings/chars (usado para contar chaves).
    pub estrutura: String,
    /// Conteúdo das strings que terminam na linha, em ordem.
    pub literais: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Estado {
    Codigo,
    Str,
    /// String bruta `r"..."`/`r#"..."#`, com o número de `#`.
    StrBruta(usize),
    ComentarioBloco(u32),
}

/// Remove comentários e separa o texto de strings, mantendo o estado entre linhas.
pub fn lexer(fonte: &str) -> Vec<Linha> {
    let mut estado = Estado::Codigo;
    let mut linhas = Vec::new();
    let mut literal = String::new();
    for texto in fonte.lines() {
        let c: Vec<char> = texto.chars().collect();
        let mut busca = String::new();
        let mut estrutura = String::new();
        let mut literais = Vec::new();
        let mut i = 0;
        while i < c.len() {
            match estado {
                Estado::ComentarioBloco(n) => {
                    if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        estado = if n == 1 {
                            Estado::Codigo
                        } else {
                            Estado::ComentarioBloco(n - 1)
                        };
                        i += 2;
                    } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        estado = Estado::ComentarioBloco(n + 1);
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                Estado::Str => {
                    if c[i] == '\\' {
                        busca.push(c[i]);
                        literal.push(c[i]);
                        if let Some(&p) = c.get(i + 1) {
                            busca.push(p);
                            literal.push(p);
                        }
                        i += 2;
                    } else if c[i] == '"' {
                        busca.push('"');
                        estrutura.push('"');
                        literais.push(std::mem::take(&mut literal));
                        estado = Estado::Codigo;
                        i += 1;
                    } else {
                        busca.push(c[i]);
                        literal.push(c[i]);
                        i += 1;
                    }
                }
                Estado::StrBruta(n) => {
                    let fecha = c[i] == '"' && (1..=n).all(|k| c.get(i + k) == Some(&'#'));
                    if fecha {
                        busca.push('"');
                        estrutura.push('"');
                        literais.push(std::mem::take(&mut literal));
                        estado = Estado::Codigo;
                        i += 1 + n;
                    } else {
                        busca.push(c[i]);
                        literal.push(c[i]);
                        i += 1;
                    }
                }
                Estado::Codigo => {
                    if let Some((prefixo, n)) = inicio_str_bruta(&c, i) {
                        busca.push('"');
                        estrutura.push('"');
                        estado = Estado::StrBruta(n);
                        i += prefixo;
                    } else if c[i] == '/' && c.get(i + 1) == Some(&'/') {
                        break;
                    } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        estado = Estado::ComentarioBloco(1);
                        busca.push(' ');
                        estrutura.push(' ');
                        i += 2;
                    } else if c[i] == '"' {
                        busca.push('"');
                        estrutura.push('"');
                        estado = Estado::Str;
                        i += 1;
                    } else if c[i] == '\'' {
                        // Literal de char ('x', '\n', '\u{..}') ou lifetime ('a).
                        if c.get(i + 1) == Some(&'\\') {
                            let fim = (i + 2..c.len()).find(|&j| c[j] == '\'');
                            let fim = fim.map_or(c.len(), |j| j + 1);
                            busca.push_str("' '");
                            estrutura.push_str("' '");
                            i = fim;
                        } else if c.get(i + 2) == Some(&'\'') {
                            busca.push_str("' '");
                            estrutura.push_str("' '");
                            i += 3;
                        } else {
                            busca.push('\'');
                            estrutura.push('\'');
                            i += 1;
                        }
                    } else {
                        busca.push(c[i]);
                        estrutura.push(c[i]);
                        i += 1;
                    }
                }
            }
        }
        linhas.push(Linha {
            busca,
            estrutura,
            literais,
        });
    }
    linhas
}

/// Se em `c[i]` começa uma string bruta (`r"`, `r#"`, `br"`...), devolve
/// (tamanho do prefixo até a aspa inclusive, número de `#`).
pub fn inicio_str_bruta(c: &[char], i: usize) -> Option<(usize, usize)> {
    if i > 0 && eh_ident(c[i - 1]) {
        return None;
    }
    let mut j = i;
    if c.get(j) == Some(&'b') {
        j += 1;
    }
    if c.get(j) != Some(&'r') {
        return None;
    }
    j += 1;
    let mut n = 0;
    while c.get(j) == Some(&'#') {
        n += 1;
        j += 1;
    }
    (c.get(j) == Some(&'"')).then_some((j + 1 - i, n))
}

/// Marca as linhas pertencentes a itens sob `#[cfg(test)]`.
pub fn linhas_de_teste(linhas: &[Linha]) -> Vec<bool> {
    let mut excluida = vec![false; linhas.len()];
    let mut i = 0;
    while i < linhas.len() {
        let Some(pos) = linhas[i].estrutura.find("#[cfg(test)]") else {
            i += 1;
            continue;
        };
        // Percorre a partir do fim do atributo até fechar o item.
        let mut profundidade: i64 = 0;
        let mut abriu = false;
        let mut j = i;
        let mut inicio = pos + "#[cfg(test)]".len();
        'item: while j < linhas.len() {
            excluida[j] = true;
            for ch in linhas[j].estrutura[inicio..].chars() {
                match ch {
                    '{' => {
                        profundidade += 1;
                        abriu = true;
                    }
                    '}' => {
                        profundidade -= 1;
                        if abriu && profundidade == 0 {
                            break 'item;
                        }
                    }
                    ';' if !abriu => break 'item,
                    _ => {}
                }
            }
            j += 1;
            inicio = 0;
        }
        i = j + 1;
    }
    excluida
}

pub fn eh_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Procura `termo` como palavra inteira em `texto`.
pub fn contem_palavra(texto: &str, termo: &str) -> bool {
    let mut desde = 0;
    while let Some(rel) = texto[desde..].find(termo) {
        let ini = desde + rel;
        let fim = ini + termo.len();
        let antes_ok = texto[..ini]
            .chars()
            .next_back()
            .is_none_or(|c| !eh_ident(c));
        let depois_ok = texto[fim..].chars().next().is_none_or(|c| !eh_ident(c));
        if antes_ok && depois_ok {
            return true;
        }
        desde = ini + termo.chars().next().map_or(1, char::len_utf8);
    }
    false
}

pub fn coletar_rs(dir: &Path, saida: &mut Vec<PathBuf>) {
    let Ok(entradas) = fs::read_dir(dir) else {
        return;
    };
    for entrada in entradas.flatten() {
        let caminho = entrada.path();
        let nome = entrada.file_name();
        let nome = nome.to_string_lossy();
        if caminho.is_dir() {
            if !DIRETORIOS_EXCLUIDOS.contains(&nome.as_ref()) {
                coletar_rs(&caminho, saida);
            }
        } else if caminho.extension().is_some_and(|e| e == "rs") && nome != "build.rs" {
            saida.push(caminho);
        }
    }
}

pub fn raiz_workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("CARGO_MANIFEST_DIR deve estar em <workspace>/crates/nvt-core")
        .to_path_buf()
}

// ---------------------------------------------------------------------------
// Código de produção e registro (travas de regras/funcionalidades.toml)
// ---------------------------------------------------------------------------

/// Um arquivo do workspace sem comentários nem código de teste.
pub struct Fonte {
    /// Caminho relativo à raiz, com `/`.
    pub arquivo: String,
    /// Conteúdo das strings, em ordem.
    pub literais: Vec<String>,
    /// Com as strings vazias (só as aspas) e sem espaços em volta de `.`, `::` e `(`, para
    /// achar termos quebrados em várias linhas.
    pub codigo: String,
}

impl Fonte {
    /// De um texto solto (testes do detector).
    pub fn de(texto: &str) -> Self {
        Self::montar(String::new(), &lexer(texto))
    }

    /// Cada string, com o código colado antes e depois dela.
    pub fn strings(&self) -> Vec<(&str, &str, &str)> {
        let partes: Vec<&str> = self.codigo.split('"').collect();
        assert_eq!(
            partes.len(),
            2 * self.literais.len() + 1,
            "{}: aspas sem par",
            self.arquivo
        );
        self.literais
            .iter()
            .enumerate()
            .map(|(k, l)| (partes[2 * k], l.as_str(), partes[2 * k + 2]))
            .collect()
    }

    fn montar(arquivo: String, linhas: &[Linha]) -> Self {
        let excluida = linhas_so_de_teste(linhas);
        let mut literais = Vec::new();
        let mut codigo = String::new();
        for (l, _) in linhas.iter().zip(&excluida).filter(|(_, ex)| !**ex) {
            literais.extend(l.literais.iter().cloned());
            codigo += &l.estrutura;
            codigo.push('\n');
        }
        Self {
            arquivo,
            literais,
            codigo: colado(&codigo),
        }
    }
}

/// Marca os itens, campos e comandos sob `#[cfg(test)]` ou `#[cfg(all(test, ..))]`.
/// Na dúvida, termina antes: sobra código para conferir, nunca falta.
fn linhas_so_de_teste(linhas: &[Linha]) -> Vec<bool> {
    let mut excluida = vec![false; linhas.len()];
    let mut i = 0;
    while i < linhas.len() {
        let l = &linhas[i].estrutura;
        let inicio_teste = ["#[cfg(test)]", "#[cfg(all(test,"]
            .iter()
            .find_map(|a| l.find(a));
        let Some(pos) = inicio_teste else {
            i += 1;
            continue;
        };
        let (mut chaves, mut outros) = (0i32, 0i32);
        let mut j = i;
        let mut inicio = pos;
        'item: while j < linhas.len() {
            excluida[j] = true;
            for ch in linhas[j].estrutura[inicio..].chars() {
                match ch {
                    '{' => chaves += 1,
                    '(' | '[' => outros += 1,
                    ')' | ']' => outros -= 1,
                    '}' => {
                        chaves -= 1;
                        if chaves <= 0 {
                            break 'item;
                        }
                    }
                    ';' | ',' if chaves == 0 && outros == 0 => break 'item,
                    _ => {}
                }
            }
            j += 1;
            inicio = 0;
        }
        // `}` de quem contém o item: a linha continua fora dele.
        if chaves < 0 && j < linhas.len() {
            excluida[j] = false;
        }
        i = j + 1;
    }
    excluida
}

/// Arquivos dos `mod nome;` de um arquivo, com `#[path = ".."]`: só os que
/// valem nos testes ou todos.
fn modulos(arquivo: &Path, linhas: &[Linha], todos: bool) -> Vec<PathBuf> {
    let excluida = linhas_so_de_teste(linhas);
    let pai = arquivo.parent().unwrap();
    let base = match arquivo.file_stem().and_then(|s| s.to_str()) {
        Some("mod" | "lib" | "main") | None => pai.to_path_buf(),
        Some(nome) => pai.join(nome),
    };
    let mut achados = Vec::new();
    let mut caminho: Option<&str> = None;
    for (n, l) in linhas.iter().enumerate() {
        let t = l.busca.trim();
        if let Some(p) = t.strip_prefix("#[path = \"") {
            caminho = p.split('"').next();
            continue;
        }
        let Some(nome) = t
            .strip_suffix(';')
            .and_then(|t| t.split_once("mod "))
            .filter(|(antes, _)| antes.is_empty() || antes.starts_with("pub"))
            .map(|(_, nome)| nome)
        else {
            continue;
        };
        if excluida[n] || todos {
            achados.extend(match caminho {
                Some(p) => vec![pai.join(p)],
                None => vec![
                    base.join(format!("{nome}.rs")),
                    base.join(nome).join("mod.rs"),
                ],
            });
        }
        caminho = None;
    }
    achados.into_iter().filter(|p| p.is_file()).collect()
}

/// Tudo numa linha, sem espaços em volta de `.`, `::` e `(`.
pub fn colado(texto: &str) -> String {
    let mut s = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    for c in [".", "::", "("] {
        s = s.replace(&format!(" {c}"), c).replace(&format!("{c} "), c);
    }
    s
}

/// Todo o código de produção em `crates/*/src`. Arquivos que só existem nos
/// testes ficam fora pelo `mod` que os declara, não pelo nome.
pub fn producao() -> Vec<Fonte> {
    let raiz = raiz_workspace();
    let mut arquivos = Vec::new();
    for e in fs::read_dir(raiz.join("crates"))
        .expect("diretório crates/ do workspace")
        .flatten()
    {
        coletar_rs(&e.path().join("src"), &mut arquivos);
    }
    arquivos.sort();
    assert!(arquivos.len() > 100, "poucos arquivos: {}", arquivos.len());
    let lidos: Vec<(PathBuf, Vec<Linha>)> = arquivos
        .into_iter()
        .map(|p| {
            let texto = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let linhas = lexer(&texto.replace("\r\n", "\n"));
            (p, linhas)
        })
        .collect();
    let mut de_teste = BTreeSet::new();
    let mut novos: Vec<PathBuf> = lidos
        .iter()
        .flat_map(|(p, l)| modulos(p, l, false))
        .collect();
    while let Some(p) = novos.pop() {
        if let Some((p, l)) = lidos.iter().find(|(q, _)| *q == p)
            && de_teste.insert(p.clone())
        {
            novos.extend(modulos(p, l, true));
        }
    }
    lidos
        .into_iter()
        .filter(|(p, _)| !de_teste.contains(p))
        .map(|(p, linhas)| {
            let relativo = p.strip_prefix(&raiz).unwrap_or(&p);
            Fonte::montar(relativo.display().to_string().replace('\\', "/"), &linhas)
        })
        .collect()
}

/// Posições de `termo` como palavra inteira.
pub fn posicoes(texto: &str, termo: &str) -> Vec<usize> {
    let comeca = termo.chars().next().is_some_and(eh_ident);
    let termina = termo.chars().next_back().is_some_and(eh_ident);
    texto
        .match_indices(termo)
        .map(|(i, _)| i)
        .filter(|i| {
            let antes = texto[..*i].chars().next_back().is_some_and(eh_ident);
            let depois = texto[i + termo.len()..]
                .chars()
                .next()
                .is_some_and(eh_ident);
            !(comeca && antes || termina && depois)
        })
        .collect()
}

/// Uma funcionalidade do registro, só com o que as travas usam.
pub struct Entrada {
    pub id: String,
    pub ativacao: String,
    pub estado: String,
    pub cobre: Vec<String>,
}

impl Entrada {
    /// O que vem depois de `prefixo:` nas chaves.
    pub fn chaves<'a>(&'a self, prefixo: &'a str) -> impl Iterator<Item = &'a str> {
        self.cobre
            .iter()
            .filter_map(move |c| c.strip_prefix(prefixo)?.strip_prefix(':'))
    }
}

/// `regras/funcionalidades.toml`.
pub fn registro() -> Vec<Entrada> {
    let p = raiz_workspace().join("regras/funcionalidades.toml");
    let texto = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let v: toml::Table = toml::from_str(&texto).unwrap_or_else(|e| panic!("{e}"));
    let lista = v["funcionalidade"].as_array().unwrap();
    let texto = |v: &toml::Value| v.as_str().unwrap().to_owned();
    lista
        .iter()
        .map(|f| Entrada {
            id: texto(&f["id"]),
            ativacao: texto(&f["ativacao"]["tipo"]),
            estado: texto(&f["estado"]),
            cobre: f
                .get("cobre")
                .and_then(|c| c.as_array())
                .map(|c| c.iter().map(texto).collect())
                .unwrap_or_default(),
        })
        .collect()
}

/// Todas as chaves de `cobre` com o prefixo (`escrita`, `controle`..), sem ele.
pub fn chaves(prefixo: &str) -> BTreeSet<String> {
    registro()
        .iter()
        .flat_map(|f| f.chaves(prefixo).map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

/// Junta os problemas numa falha só, com a instrução no fim.
pub fn falhar(erros: &[String], o_que_fazer: &str) {
    assert!(
        erros.is_empty(),
        "{} problema(s):\n  {}\n{o_que_fazer}",
        erros.len(),
        erros.join("\n  ")
    );
}
