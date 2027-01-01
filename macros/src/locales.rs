use std::collections::HashMap;

use proc_macro2::{Literal, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{Error, Ident, LitBool, LitStr, Result, Token, bracketed};

struct Config {
    default: LitStr,
    supported: Vec<LitStr>,
    fallback: bool,
    shared: Option<LitStr>,
}

impl Parse for Config {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut default = None;
        let mut supported = None;
        let mut fallback = None;
        let mut shared = None;
        while !input.is_empty() {
            let key = input.call(Ident::parse_any)?;
            input.parse::<Token![:]>()?;
            match key.to_string().as_str() {
                "default" if default.is_none() => default = Some(input.parse()?),
                "supported" if supported.is_none() => {
                    let list;
                    bracketed!(list in input);
                    let tags = list.parse_terminated(<LitStr as Parse>::parse, Token![,])?;
                    if tags.is_empty() {
                        return Err(Error::new(key.span(), "`supported` must not be empty"));
                    }
                    supported = Some(tags.into_iter().collect());
                }
                "fallback" if fallback.is_none() => {
                    fallback = Some(input.parse::<LitBool>()?.value);
                }
                "shared" if shared.is_none() => shared = Some(input.parse()?),
                "default" | "supported" | "fallback" | "shared" => {
                    return Err(Error::new(key.span(), format!("duplicate option `{key}`")));
                }
                _ => {
                    return Err(Error::new(
                        key.span(),
                        format!("unknown locale option `{key}`"),
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(Self {
            default: default.ok_or_else(|| input.error("missing `default` locale"))?,
            supported: supported.ok_or_else(|| input.error("missing `supported` locales"))?,
            fallback: fallback.unwrap_or(false),
            shared,
        })
    }
}

// Accept language, optional script, optional region and variant subtags.
// Extensions and POSIX modifiers are properties of a runtime preference, not
// part of a catalog file name.
fn valid_tag(tag: &str) -> bool {
    let letters = |s: &str| s.bytes().all(|b| b.is_ascii_alphabetic());
    let mut parts = tag.split('-').peekable();
    let language = parts.next().unwrap();
    if !(2..=8).contains(&language.len()) || !letters(language) {
        return false;
    }
    parts.next_if(|s| s.len() == 4 && letters(s));
    parts.next_if(|s| {
        (s.len() == 2 && letters(s)) || (s.len() == 3 && s.bytes().all(|b| b.is_ascii_digit()))
    });
    parts.all(|s| {
        ((5..=8).contains(&s.len()) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit()))
            && s.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn variant_name(tag: &str) -> String {
    let mut name = String::with_capacity(tag.len());
    for part in tag.split('-') {
        let mut chars = part.chars();
        name.push(chars.next().unwrap().to_ascii_uppercase());
        name.extend(chars.map(|ch| ch.to_ascii_lowercase()));
    }
    name
}

pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let Config {
        default,
        supported,
        fallback,
        shared,
    } = syn::parse2(input)?;
    let default_tag = default.value();
    let mut default_index = None;
    let mut variants = Vec::with_capacity(supported.len());
    let mut names = HashMap::<String, String>::with_capacity(supported.len());
    for (index, literal) in supported.iter().enumerate() {
        let tag = literal.value();
        let span = literal.span();
        if !valid_tag(&tag) {
            return Err(Error::new(span, format!("invalid locale tag `{tag}`")));
        }
        if tag.eq_ignore_ascii_case(&default_tag) {
            default_index = Some(index);
        }
        let name = variant_name(&tag);
        if name == "Self" {
            return Err(Error::new(
                span,
                "locale tag generates reserved variant `Self`",
            ));
        }
        if let Some(previous) = names.get(&name) {
            let message = if tag.eq_ignore_ascii_case(previous) {
                format!("duplicate locale `{tag}`")
            } else {
                format!("locales `{previous}` and `{tag}` both generate `Locale::{name}`")
            };
            return Err(Error::new(span, message));
        }
        variants.push(Ident::new(&name, span));
        names.insert(name, tag);
    }
    let index = default_index.ok_or_else(|| {
        Error::new(
            default.span(),
            "default locale must be listed in `supported`",
        )
    })?;
    let (tracking, terms) = match shared {
        Some(path) => crate::shared::export(&path, &supported, index, fallback)?,
        None => (TokenStream::new(), TokenStream::new()),
    };
    let default_variant = &variants[index];
    let default_index = Literal::usize_unsuffixed(index);
    // The outer define_locales! wrapper lives in localnx. Resolve $crate at
    // the declaration instead so it names the project configuration crate.
    let owner = quote::quote_spanned!(default.span()=> $crate);

    Ok(quote! {
        #tracking
        /// The locales shared by all catalogs in this application.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Locale {
            #(#[doc = #supported] #variants,)*
        }

        impl Locale {
            /// All supported locales, in declaration order.
            pub const ALL: &'static [Self] = &[#(Self::#variants),*];
            /// The initial locale, also restored by `reset_locale()`.
            pub const DEFAULT: Self = Self::#default_variant;

            /// Return the tag as declared in `supported`.
            pub const fn as_str(self) -> &'static str {
                match self {
                    #(Self::#variants => #supported,)*
                }
            }

            /// Match a language tag or system locale without changing the current locale.
            pub fn parse(tag: &str) -> ::core::option::Option<Self> {
                crate::__localnx::lookup(tag, &[#(#supported),*]).map(|i| Self::ALL[i])
            }
        }

        impl ::core::default::Default for Locale {
            fn default() -> Self {
                Self::DEFAULT
            }
        }

        mod __localnx_state {
            use super::Locale;
            use ::core::sync::atomic::{AtomicUsize, Ordering};

            // Only the index is shared. A locale change publishes no other data.
            static CURRENT: AtomicUsize = AtomicUsize::new(Locale::DEFAULT as usize);

            /// Read the current application locale.
            #[inline]
            pub fn locale() -> Locale {
                Locale::ALL[CURRENT.load(Ordering::Relaxed)]
            }

            /// Change the locale for all catalogs sharing this configuration.
            #[inline]
            pub fn set_locale(locale: Locale) {
                CURRENT.store(locale as usize, Ordering::Relaxed);
            }

            /// Restore the application's declared default locale.
            #[inline]
            pub fn reset_locale() {
                set_locale(Locale::DEFAULT);
            }
        }

        pub use self::__localnx_state::{locale, reset_locale, set_locale};

        /// Compile this crate's translations using the shared locale configuration.
        #[macro_export]
        macro_rules! catalog {
            ($($options:tt)*) => {
                #owner::__localnx::__catalog! {
                    (#owner) [#((#supported, #variants)),*] #default_index #fallback [#terms] ; $($options)*
                }
            };
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_or_ambiguous_variants_are_rejected() {
        for (tags, diagnostic) in [
            (quote!(["en", "EN"]), "duplicate locale"),
            (
                quote!(["en", "de-123-45678", "de-12345678"]),
                "Locale::De12345678",
            ),
            (quote!(["en", "self"]), "reserved variant"),
            (quote!(["en", "../fr"]), "invalid locale tag"),
        ] {
            let error = expand(quote! { default: "en", supported: #tags }).unwrap_err();
            assert!(error.to_string().contains(diagnostic), "{error}");
        }
    }
}
