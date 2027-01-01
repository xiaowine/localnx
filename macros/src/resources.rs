mod references;
mod template;

use proc_macro2::Span;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use syn::{Error, Ident, Result};
use template::Template;

pub(crate) struct Catalog {
    pub messages: Vec<Message>,
    pub files: Vec<PathBuf>,
}

pub(crate) fn directory(path: &syn::LitStr) -> Result<PathBuf> {
    let base = std::env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| Error::new(path.span(), "missing CARGO_MANIFEST_DIR"))?;
    Ok(PathBuf::from(base).join(path.value()))
}

impl Catalog {
    pub(crate) fn tracking(&self) -> Result<proc_macro2::TokenStream> {
        let mut tokens = proc_macro2::TokenStream::new();
        for file in &self.files {
            let path = file
                .to_str()
                .ok_or_else(|| error(file, "non UTF-8 catalog path"))?;
            tokens.extend(quote::quote! { const _: &str = ::core::include_str!(#path); });
        }
        Ok(tokens)
    }
}

pub(crate) struct Message {
    pub key: String,
    pub translations: Vec<String>,
    pub params: Params,
}

impl Message {
    // Empty translations cannot occur in a valid input. Missing slots borrow
    // the expanded default only when emitting a local message, never a term.
    pub(crate) fn texts(&self, default: usize) -> impl Iterator<Item = &str> {
        self.translations.iter().map(move |value| {
            if value.is_empty() {
                self.translations[default].as_str()
            } else {
                value.as_str()
            }
        })
    }
}

type Params = BTreeMap<String, BTreeSet<&'static str>>;
type Entries = BTreeMap<String, Template>;

pub(crate) type Terms = BTreeMap<String, Vec<String>>;

#[derive(Clone, Copy)]
struct Shared<'a> {
    terms: &'a Terms,
    index: usize,
}

impl<'a> Shared<'a> {
    fn get(self, key: &str) -> Option<&'a str> {
        let text = &self.terms.get(key)?[self.index];
        (!text.is_empty()).then_some(text.as_str())
    }

    fn is_group(self, key: &str) -> bool {
        let prefix = format!("{key}.");
        self.terms
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .any(|(_, values)| !values[self.index].is_empty())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Scope<'a> {
    Terms,
    Local(Option<&'a Terms>),
}

pub(crate) fn load(
    dir: &Path,
    tags: &[String],
    default: usize,
    fallback: bool,
    scope: Scope<'_>,
) -> Result<Catalog> {
    let path = |index: usize| dir.join(format!("{}.toml", tags[index]));
    let mut files = Vec::with_capacity(tags.len());
    let mut read = |index| {
        let file = path(index);
        let source = match fs::read_to_string(&file) {
            Ok(source) => source,
            Err(e) if fallback && index != default && e.kind() == ErrorKind::NotFound => {
                return Ok(Entries::new());
            }
            Err(e) => return Err(error(&file, e)),
        };
        let shared = match scope {
            Scope::Local(terms) => terms.map(|terms| Shared { terms, index }),
            Scope::Terms => None,
        };
        let mut entries = parse(&file, &source, shared)?;
        for (key, entry) in &mut entries {
            match scope {
                Scope::Terms if !entry.params.is_empty() => {
                    return Err(error(
                        &file,
                        format_args!("shared term `{key}` contains dynamic parameters"),
                    ));
                }
                Scope::Terms => (),
                Scope::Local(_) => entry.finish(),
            }
        }
        files.push(file);
        Ok(entries)
    };
    let entries = read(default)?;
    if entries.is_empty() {
        return Err(error(
            &path(default),
            "the default locale has no translations",
        ));
    }
    let mut messages: Vec<_> = entries
        .into_iter()
        .map(|(key, Template { text, params, .. })| {
            let mut translations = vec![String::new(); tags.len()];
            translations[default] = text;
            Message {
                key,
                translations,
                params,
            }
        })
        .collect();

    let mut errors = None;
    for index in 0..tags.len() {
        if index == default {
            continue;
        }
        let mut entries = match read(index) {
            Ok(entries) => entries.into_iter().peekable(),
            Err(e) => {
                combine(&mut errors, e);
                continue;
            }
        };
        // Both inputs are ordered by the full key. Consume each translation once.
        let extra = |key: &str| error(&path(index), format_args!("extra translation `{key}`"));
        for message in &mut messages {
            let key = &message.key;
            while let Some((unexpected, _)) = entries.next_if(|(k, _)| k < key) {
                combine(&mut errors, extra(&unexpected));
            }
            match entries.next_if(|(k, _)| k == key).map(|(_, entry)| entry) {
                Some(entry) if entry.params.keys().eq(message.params.keys()) => {
                    message.translations[index] = entry.text;
                    for (name, traits) in entry.params {
                        message.params.entry(name).or_default().extend(traits);
                    }
                }
                Some(entry) => {
                    let expected = message.params.keys().collect::<Vec<_>>();
                    let found = entry.params.keys().collect::<Vec<_>>();
                    combine(
                        &mut errors,
                        error(
                            &path(index),
                            format_args!(
                                "`{key}` has mismatched placeholders: expected {expected:?}, found {found:?}"
                            ),
                        ),
                    );
                }
                None if fallback => (),
                None => combine(
                    &mut errors,
                    error(&path(index), format_args!("missing translation `{key}`")),
                ),
            }
        }
        for (key, _) in entries {
            combine(&mut errors, extra(&key));
        }
    }
    match errors {
        Some(e) => Err(e),
        None => Ok(Catalog { messages, files }),
    }
}

fn parse(path: &Path, source: &str, shared: Option<Shared<'_>>) -> Result<Entries> {
    let table = source.parse::<toml::Table>().map_err(|e| error(path, e))?;
    let mut entries = Entries::new();
    let mut nodes = BTreeSet::new();
    let mut errors = collect(path, "", table, &mut entries, &mut nodes).err();
    if let Err(e) = references::expand(path, &mut entries, &nodes, shared) {
        combine(&mut errors, e);
    }
    match errors {
        Some(e) => Err(e),
        None => Ok(entries),
    }
}

fn collect(
    path: &Path,
    prefix: &str,
    table: toml::Table,
    entries: &mut Entries,
    nodes: &mut BTreeSet<String>,
) -> Result<()> {
    let mut errors = None;
    for (name, value) in table {
        let valid = valid_name(&name);
        let key = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}.{name}")
        };
        if !valid {
            combine(
                &mut errors,
                error(
                    path,
                    format_args!(
                        "invalid key `{key}`: each segment must be a non-keyword Rust identifier"
                    ),
                ),
            );
            continue;
        }
        if !value.is_str() {
            nodes.insert(key.clone());
        }
        let result = match value {
            toml::Value::Table(children) if !children.is_empty() => {
                collect(path, &key, children, entries, nodes)
            }
            toml::Value::String(text) if !text.trim().is_empty() => match Template::parse(text) {
                Ok(template) => {
                    entries.insert(key, template);
                    Ok(())
                }
                Err(reason) => Err(error(path, format_args!("`{key}`: {reason}"))),
            },
            _ => Err(error(
                path,
                format_args!("`{key}` must be a nonempty string or nonempty table"),
            )),
        };
        if let Err(e) = result {
            combine(&mut errors, e);
        }
    }
    match errors {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn valid_name(name: &str) -> bool {
    name != "gen"
        && !name.starts_with("r#")
        && syn::parse_str::<Ident>(name).is_ok_and(|ident| ident == name)
}

fn error(path: &Path, reason: impl Display) -> Error {
    Error::new(Span::call_site(), format!("{}: {reason}", path.display()))
}

fn combine(errors: &mut Option<Error>, e: Error) {
    match errors {
        Some(errors) => errors.combine(e),
        None => *errors = Some(e),
    }
}

#[cfg(test)]
mod tests;
