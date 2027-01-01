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

pub(crate) struct Message {
    pub key: String,
    pub translations: Vec<String>,
    pub params: Params,
}

type Params = BTreeMap<String, BTreeSet<String>>;
type Entries = BTreeMap<String, Template>;

pub(crate) fn load(dir: &Path, tags: &[String], default: usize, fallback: bool) -> Result<Catalog> {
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
        let entries = parse(&file, &source)?;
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
        .map(|(key, Template { text, params })| {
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
            Ok(entries) => entries,
            Err(e) => {
                combine(&mut errors, e);
                continue;
            }
        };
        for message in &mut messages {
            let key = &message.key;
            match entries.remove(key) {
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
                None if fallback => {
                    message.translations[index] = message.translations[default].clone();
                }
                None => combine(
                    &mut errors,
                    error(&path(index), format_args!("missing translation `{key}`")),
                ),
            }
        }
        for key in entries.keys() {
            combine(
                &mut errors,
                error(&path(index), format_args!("extra translation `{key}`")),
            );
        }
    }
    match errors {
        Some(e) => Err(e),
        None => Ok(Catalog { messages, files }),
    }
}

fn parse(path: &Path, source: &str) -> Result<Entries> {
    let table = source.parse::<toml::Table>().map_err(|e| error(path, e))?;
    let mut entries = Entries::new();
    collect(path, "", table, &mut entries)?;
    Ok(entries)
}

fn collect(path: &Path, prefix: &str, table: toml::Table, entries: &mut Entries) -> Result<()> {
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
        let result = match value {
            toml::Value::Table(children) if !children.is_empty() => {
                collect(path, &key, children, entries)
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
