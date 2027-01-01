use crate::resources::Message;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use std::collections::BTreeMap;
use syn::{Attribute, Ident};

struct Generator<'a> {
    owner: &'a TokenStream,
    variants: &'a [Ident],
    default: usize,
    conditions: &'a mut BTreeMap<String, Vec<Attribute>>,
}

pub(crate) fn modules(
    messages: &[Message],
    owner: &TokenStream,
    variants: &[Ident],
    default: usize,
    root: &Ident,
    conditions: &mut BTreeMap<String, Vec<Attribute>>,
) -> TokenStream {
    Generator {
        owner,
        variants,
        default,
        conditions,
    }
    .group(messages, 0, &quote!(crate::#root))
}

// Resource collection has already checked every key segment and placeholder.
fn ident(name: &str) -> Ident {
    Ident::new(name, Span::call_site())
}

impl Generator<'_> {
    fn group(
        &mut self,
        mut messages: &[Message],
        offset: usize,
        path: &TokenStream,
    ) -> TokenStream {
        let mut output = TokenStream::new();
        while let Some((message, rest)) = messages.split_first() {
            let key = &message.key[offset..];
            if let Some((segment, _)) = key.split_once('.') {
                // Sorted keys with the same dotted prefix form one contiguous slice.
                let end = offset + segment.len();
                let prefix = &message.key[..=end];
                let count = 1 + rest.partition_point(|m| m.key.starts_with(prefix));
                let name = ident(segment);
                let attrs = self
                    .conditions
                    .remove(&message.key[..end])
                    .unwrap_or_default();
                let body = self.group(&messages[..count], end + 1, &quote!(#path::#name));
                output.extend(quote! { #(#attrs)* pub(crate) mod #name { #body } });
                messages = &messages[count..];
            } else {
                let name = ident(key);
                output.extend(if message.params.is_empty() {
                    self.static_message(&name, message)
                } else {
                    self.formatted_message(&name, message, path)
                });
                messages = rest;
            }
        }
        output
    }

    fn static_message(&self, name: &Ident, msg: &Message) -> TokenStream {
        let owner = self.owner;
        let variants = self.variants;
        let texts = msg.texts(self.default);
        quote! { #owner::__localnx::static_message! { #owner, #name, #(#variants #texts),* } }
    }

    fn formatted_message(&self, name: &Ident, msg: &Message, path: &TokenStream) -> TokenStream {
        let owner = self.owner;
        let variants = self.variants;
        let texts = msg.texts(self.default);
        let count = msg.params.len();
        let mut fields = Vec::with_capacity(count);
        let mut args = Vec::with_capacity(count);
        let mut signature = Vec::with_capacity(count);
        for (index, (key, traits)) in msg.params.iter().enumerate() {
            fields.push(ident(key));
            let arg = format_ident!("__arg{index}");
            let bounds = traits.iter().map(|t| ident(t));
            signature.push(quote!(#arg: impl #(::core::fmt::#bounds)+*));
            args.push(arg);
        }
        let substitutions = quote! { #(#fields = #args),* };
        let (outer, inner) = if count == 1 {
            (
                quote! {
                    pub(crate) fn #name(#(#signature),*) -> ::std::string::String {
                        #name::get(#owner::locale(), #(#args),*)
                    }
                },
                TokenStream::new(),
            )
        } else {
            let target = quote!(#path::#name);
            let generics: Vec<_> = (0..count).map(|i| format_ident!("T{i}")).collect();
            let current = named_call(&target, &fields, "__current", "current", false);
            let get = named_call(&target, &fields, "get", "get", true);
            let all = named_call(&target, &fields, "all", "all", false);
            (
                quote! { pub(crate) use #name::__current as #name; },
                quote! {
                    pub(crate) struct Args<#(#generics),*> {
                        #(pub(crate) #fields: #generics,)*
                    }
                    pub(crate) fn current(#(#signature),*) -> ::std::string::String {
                        get(#owner::locale(), #(#args),*)
                    }
                    #current #get #all
                },
            )
        };
        quote! {
            #outer
            pub(crate) mod #name {
                #inner
                pub(crate) fn get(__locale: #owner::Locale, #(#signature),*) -> ::std::string::String {
                    match __locale { #(#owner::Locale::#variants => ::std::format!(#texts, #substitutions),)* }
                }
                pub(crate) fn all(#(#signature),*) -> impl ::core::iter::ExactSizeIterator<Item = (#owner::Locale, ::std::string::String)> {
                    #owner::Locale::ALL.iter().copied().map(move |__locale| {
                        (__locale, get(__locale, #(&#args),*))
                    })
                }
            }
        }
    }
}

// A struct literal rejects unknown, missing and duplicate fields. Expressions
// run exactly once in source order before the values are reordered.
fn named_call(
    target: &TokenStream,
    fields: &[Ident],
    name: &str,
    function: &str,
    explicit: bool,
) -> TokenStream {
    let private = format_ident!("__localnx_{}", name);
    let name = ident(name);
    let function = ident(function);
    let pattern = explicit.then(|| quote!($language:expr,));
    let bind = explicit.then(|| quote!(let language = $language;));
    let pass = explicit.then(|| quote!(language,));
    quote! {
        macro_rules! #private {
            (#pattern $($key:ident = $value:expr),+ $(,)?) => {{
                #bind
                let args = #target::Args { $($key: $value),+ };
                #target::#function(#pass #(args.#fields),*)
            }};
        }
        pub(crate) use #private as #name;
    }
}
