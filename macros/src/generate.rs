use crate::resources::Message;
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use std::collections::BTreeMap;
use syn::{Attribute, Ident, Result};

#[derive(Default)]
struct Group<'a> {
    children: BTreeMap<&'a str, Group<'a>>,
    messages: Vec<(&'a str, &'a Message)>,
}

struct Generator<'a> {
    owner: &'a TokenStream,
    variants: &'a [Ident],
    conditions: &'a mut BTreeMap<String, Vec<Attribute>>,
}

pub(crate) fn modules(
    messages: &[Message],
    owner: &TokenStream,
    variants: &[Ident],
    root: &Ident,
    conditions: &mut BTreeMap<String, Vec<Attribute>>,
) -> Result<TokenStream> {
    let mut tree = Group::default();
    for message in messages {
        let mut parts = message.key.split('.');
        let name = parts.next_back().expect("nonempty translation key");
        let mut group = &mut tree;
        for part in parts {
            group = group.children.entry(part).or_default();
        }
        group.messages.push((name, message));
    }
    Generator {
        owner,
        variants,
        conditions,
    }
    .group(tree, "", &quote!(crate::#root))
}

impl Generator<'_> {
    fn group(&mut self, tree: Group<'_>, prefix: &str, path: &TokenStream) -> Result<TokenStream> {
        let mut output = TokenStream::new();
        for (key, child) in tree.children {
            let ident = syn::parse_str::<Ident>(key)?;
            let full = format!("{prefix}{key}");
            let attrs = self.conditions.remove(&full).unwrap_or_default();
            let body = self.group(child, &format!("{full}."), &quote!(#path::#ident))?;
            output.extend(quote! { #(#attrs)* pub(crate) mod #ident { #body } });
        }
        for (key, message) in tree.messages {
            let name = syn::parse_str::<Ident>(key)?;
            output.extend(self.message(&name, message, path)?);
        }
        Ok(output)
    }

    fn message(&self, name: &Ident, msg: &Message, path: &TokenStream) -> Result<TokenStream> {
        let owner = self.owner;
        let variants = self.variants;
        let texts = &msg.translations;
        let mut fields = Vec::new();
        let mut args = Vec::new();
        let mut signature = Vec::new();
        for (index, (key, traits)) in msg.params.iter().enumerate() {
            fields.push(syn::parse_str::<Ident>(key)?);
            let arg = format_ident!("__arg{index}");
            let bounds = traits.iter().map(|t| Ident::new(t, Span::call_site()));
            signature.push(quote!(#arg: impl #(::core::fmt::#bounds)+*));
            args.push(arg);
        }
        let (constant, result, arms) = if args.is_empty() {
            (
                quote!(const),
                quote!(&'static str),
                quote! { #(#owner::Locale::#variants => #texts,)* },
            )
        } else {
            let substitutions = quote! { #(#fields = #args),* };
            let arms =
                quote! { #(#owner::Locale::#variants => ::std::format!(#texts, #substitutions),)* };
            (quote!(), quote!(::std::string::String), arms)
        };
        let (outer, inner) = if args.len() < 2 {
            (
                quote! {
                    pub(crate) fn #name(#(#signature),*) -> #result {
                        #name::get(#owner::locale(), #(#args),*)
                    }
                },
                TokenStream::new(),
            )
        } else {
            let target = quote!(#path::#name);
            let generics: Vec<_> = (0..fields.len()).map(|i| format_ident!("T{}", i)).collect();
            let current = named_call(&target, &fields, "__current", "current", false);
            let get = named_call(&target, &fields, "get", "get", true);
            let all = named_call(&target, &fields, "all", "all", false);
            (
                quote! { pub(crate) use #name::__current as #name; },
                quote! {
                    pub(crate) struct Args<#(#generics),*> {
                        #(pub(crate) #fields: #generics,)*
                    }
                    pub(crate) fn current(#(#signature),*) -> #result {
                        get(#owner::locale(), #(#args),*)
                    }
                    #current #get #all
                },
            )
        };
        Ok(quote! {
            #outer
            pub(crate) mod #name {
                #inner
                pub(crate) #constant fn get(__locale: #owner::Locale, #(#signature),*) -> #result {
                    match __locale { #arms }
                }
                pub(crate) fn all(#(#signature),*) -> impl ::core::iter::ExactSizeIterator<Item = (#owner::Locale, #result)> {
                    #owner::Locale::ALL.iter().copied().map(move |__locale| {
                        (__locale, get(__locale, #(&#args),*))
                    })
                }
            }
        })
    }
}

// A struct literal gives Rust responsibility for unknown, missing, and duplicate fields.
// It also evaluates expressions exactly once in source order before reordering the values.
fn named_call(
    target: &TokenStream,
    fields: &[Ident],
    name: &str,
    function: &str,
    explicit: bool,
) -> TokenStream {
    let private = format_ident!("__localnx_{}", name);
    let name = format_ident!("{}", name);
    let function = format_ident!("{}", function);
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
