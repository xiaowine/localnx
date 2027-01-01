//! Expansion entry points used by the localnx facade.
mod catalog;
mod generate;
mod locales;
mod resources;
mod shared;

use proc_macro::TokenStream;

#[proc_macro]
pub fn __define(input: TokenStream) -> TokenStream {
    locales::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn __catalog(input: TokenStream) -> TokenStream {
    catalog::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
