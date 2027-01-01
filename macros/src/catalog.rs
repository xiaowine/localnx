use crate::{generate, resources};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use std::collections::BTreeMap;
use std::path::PathBuf;
use syn::parse::{Parse, ParseStream};
use syn::{
    Attribute, Error, Ident, LitBool, LitInt, LitStr, Result, Token, bracketed, parenthesized,
};

struct Language(String, Ident);

impl Parse for Language {
    fn parse(input: ParseStream) -> Result<Self> {
        let pair;
        parenthesized!(pair in input);
        let tag = pair.parse::<LitStr>()?.value();
        pair.parse::<Token![,]>()?;
        let variant = pair.parse()?;
        if !pair.is_empty() {
            return Err(pair.error("unexpected tokens after locale variant"));
        }
        Ok(Self(tag, variant))
    }
}

struct CatalogInput {
    owner: TokenStream,
    languages: Vec<Language>,
    default: usize,
    fallback: bool,
    module: Ident,
    path: LitStr,
    groups: BTreeMap<String, Vec<Attribute>>,
}

impl Parse for CatalogInput {
    fn parse(input: ParseStream) -> Result<Self> {
        // Keep the original $crate token, including its hygiene, across the expansion.
        let owner;
        parenthesized!(owner in input);
        let owner = owner.parse()?;
        let list;
        bracketed!(list in input);
        let languages: Vec<_> = list
            .parse_terminated(Language::parse, Token![,])?
            .into_iter()
            .collect();
        let default = input.parse::<LitInt>()?.base10_parse()?;
        let fallback = input.parse::<LitBool>()?.value;
        input.parse::<Token![;]>()?;
        if default >= languages.len() {
            return Err(input.error("missing default locale"));
        }
        let mut module = None;
        let mut path = None;
        let mut groups = BTreeMap::new();
        while !input.is_empty() {
            let attrs = input.call(Attribute::parse_outer)?;
            let option: Ident = input.parse()?;
            if option == "group" {
                if attrs.is_empty() || attrs.iter().any(|a| !a.path().is_ident("cfg")) {
                    return Err(Error::new(option.span(), "use #[cfg(...)] before group"));
                }
                let mut key = input.parse::<Ident>()?.to_string();
                while input.peek(Token![.]) {
                    input.parse::<Token![.]>()?;
                    key.push('.');
                    key.push_str(&input.parse::<Ident>()?.to_string());
                }
                input.parse::<Token![;]>()?;
                if groups.insert(key, attrs).is_some() {
                    return Err(Error::new(option.span(), "duplicate conditional group"));
                }
                continue;
            }
            if !attrs.is_empty() {
                return Err(Error::new(option.span(), "only groups accept attributes"));
            }
            input.parse::<Token![:]>()?;
            match option.to_string().as_str() {
                "module" if module.is_none() => module = Some(input.parse::<Ident>()?),
                "path" if path.is_none() => path = Some(input.parse::<LitStr>()?),
                _ => {
                    return Err(Error::new(
                        option.span(),
                        "unknown or duplicate catalog option",
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(Self {
            owner,
            languages,
            default,
            fallback,
            groups,
            module: module.unwrap_or_else(|| Ident::new("text", Span::call_site())),
            path: path.unwrap_or_else(|| LitStr::new("locales", Span::call_site())),
        })
    }
}

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let CatalogInput {
        owner,
        languages,
        default,
        fallback,
        module,
        path,
        mut groups,
    } = syn::parse2(input)?;
    let base = std::env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| Error::new(path.span(), "missing CARGO_MANIFEST_DIR"))?;
    let dir = PathBuf::from(base).join(path.value());
    let (tags, variants): (Vec<_>, Vec<_>) =
        languages.into_iter().map(|Language(t, v)| (t, v)).unzip();
    let catalog = resources::load(&dir, &tags, default, fallback)?;
    let files = catalog
        .files
        .iter()
        .map(|p| {
            p.to_str()
                .ok_or_else(|| Error::new(path.span(), "non UTF-8 catalog path"))
        })
        .collect::<Result<Vec<_>>>()?;
    let body = generate::modules(&catalog.messages, &owner, &variants, &module, &mut groups)?;
    if let Some((key, attrs)) = groups.first_key_value() {
        return Err(Error::new_spanned(
            &attrs[0],
            format!("unknown translation group `{key}`"),
        ));
    }
    Ok(quote! {
        // Register each successful read in rustc's dep-info for incremental builds.
        #(const _: &str = ::core::include_str!(#files);)*
        #[allow(dead_code, unused_macros, unused_imports, non_snake_case)]
        pub(crate) mod #module { #body }
    })
}
