//! Only the configuration package reads shared files. Pass their expanded
//! literals in locale order through its exported macro, preserving doubled braces.
use crate::resources::{self, Scope, Terms};
use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::ParseStream;
use syn::{LitStr, Result, bracketed};

pub(crate) fn export(
    path: &LitStr,
    supported: &[LitStr],
    default: usize,
    fallback: bool,
) -> Result<(TokenStream, TokenStream)> {
    let dir = resources::directory(path)?;
    let tags: Vec<_> = supported.iter().map(LitStr::value).collect();
    let catalog = resources::load(&dir, &tags, default, fallback, Scope::Terms)?;
    let tracking = catalog.tracking()?;
    let mut terms = TokenStream::new();
    for message in catalog.messages {
        let key = message.key;
        let values = message.translations;
        terms.extend(quote! { #key [#(#values)*] });
    }
    Ok((tracking, terms))
}

pub(crate) fn import(input: ParseStream, locales: usize) -> Result<Option<Terms>> {
    let terms;
    bracketed!(terms in input);
    if terms.is_empty() {
        return Ok(None);
    }
    let mut catalog = Terms::new();
    while !terms.is_empty() {
        let key = terms.parse::<LitStr>()?.value();
        let values;
        bracketed!(values in terms);
        let mut translations = Vec::with_capacity(locales);
        for _ in 0..locales {
            translations.push(values.parse::<LitStr>()?.value());
        }
        catalog.insert(key, translations);
        if !values.is_empty() {
            return Err(values.error("unexpected extra shared translation"));
        }
    }
    Ok(Some(catalog))
}
