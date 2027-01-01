//! Compile-time localization with a shared, application-defined set of locales.
//!
//! Declare the application's languages once with `localnx::define_locales!`.
//! Its generated `catalog!` macro compiles each package's TOML files into a
//! crate-visible `text` module. For example, `[account]` with a `login` key
//! generates `text::account::login`. No files are read at runtime.
//!
//! Static messages return `&'static str`. A message with one distinct placeholder
//! takes one argument and returns a `String`. For multiple placeholders, use a
//! macro with named arguments, such as `text::transfer::progress!(name = file,
//! percent = 65.0)`. Translations may reorder and repeat the same named arguments.
//!
//! The default `macros` feature provides `define_locales!`. Enable `system` to
//! add `Locale::detect()` or `serde` to serialize and deserialize locale tags.

#[cfg(feature = "macros")]
mod locale;

// Reexport this module from the configuration crate so `catalog!` can reach
// the proc macro even when the caller depends only on that crate.
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod __localnx {
    pub use crate::__localnx_static as static_message;
    pub use crate::locale::lookup;
    pub use localnx_macros::{__catalog, __define};
    #[cfg(feature = "serde")]
    pub use serde;
    #[cfg(feature = "system")]
    pub use sys_locale;

    // One closure definition for all static keys. Passing the function item
    // generically keeps the iterator lazy without a function pointer or a table.
    #[inline]
    pub fn static_messages<L: Copy + 'static>(
        locales: &'static [L],
        get: impl Fn(L) -> &'static str,
    ) -> impl ExactSizeIterator<Item = (L, &'static str)> {
        locales
            .iter()
            .copied()
            .map(move |locale| (locale, get(locale)))
    }
}

// The caller supplies the configuration crate. $crate here names localnx,
// even when both packages have been renamed by their dependents.
#[cfg(feature = "macros")]
#[doc(hidden)]
#[macro_export]
macro_rules! __localnx_static {
    ($owner:ident, $name:ident, $($variant:ident $text:literal),+) => {
        pub(crate) fn $name() -> &'static str {
            $name::get($owner::locale())
        }
        pub(crate) mod $name {
            pub(crate) const fn get(locale: $owner::Locale) -> &'static str {
                match locale { $($owner::Locale::$variant => $text,)+ }
            }
            pub(crate) fn all() -> impl ::core::iter::ExactSizeIterator<Item = ($owner::Locale, &'static str)> {
                $crate::__localnx::static_messages($owner::Locale::ALL, get)
            }
        }
    };
}

/// Declare the application's locales once at the crate root.
///
/// `supported` sets the order of `Locale::ALL` and the names of the TOML files.
/// Use hyphen-separated language tags, for example `en`, `zh-CN` or `sr-Latn`.
/// The default must be one of the supported tags. `Locale::parse` accepts
/// language preferences without changing the application-wide setting.
///
/// ```standalone_crate
/// localnx::define_locales! {
///     default: "zh-CN",
///     supported: ["zh-CN", "en"],
/// }
///
/// fn main() {
///     assert_eq!(Locale::parse("en_GB.UTF-8"), Some(Locale::En));
///     set_locale(Locale::En);
///     assert_eq!(locale().as_str(), "en");
///     reset_locale();
///     assert_eq!(locale(), Locale::ZhCn);
/// }
/// ```
///
/// # Compiling and querying messages
///
/// Call `catalog!()` at the crate root to read `locales/<tag>.toml` relative to
/// the package manifest. Set `path` to change that directory or `module` to
/// rename the generated `text` module. The example below uses the bundled
/// catalog, whose English file contains these entries.
///
/// ```toml
/// [brand]
/// app = "Notes"
///
/// [account]
/// login = "Sign in to {@brand.app}"
///
/// [device]
/// battery = "Battery level: {level}%"
///
/// [transfer]
/// progress = "{@brand.app}: {percent:.1}% complete for {name}"
/// ```
///
/// `get` selects a locale without changing it globally. `all` yields pairs of
/// locales and translations in declaration order, formatting each on demand.
///
/// ```standalone_crate
/// localnx::define_locales! {
///     default: "zh-CN",
///     supported: ["zh-CN", "en"],
/// }
/// catalog! { path: "examples/basic/locales" }
///
/// fn main() {
///     const LOGIN: &str = text::account::login::get(Locale::En);
///     assert_eq!(LOGIN, "Sign in to Notes");
///     assert_eq!(text::account::login(), "登录笔记");
///     assert_eq!(text::account::login::all().next(), Some((Locale::ZhCn, "登录笔记")));
///
///     assert_eq!(text::device::battery::get(Locale::En, 85), "Battery level: 85%");
///     assert_eq!(
///         text::transfer::progress::get!(Locale::En, name = "notes.txt", percent = 65.0),
///         "Notes: 65.0% complete for notes.txt",
///     );
///     let mut labels = text::transfer::progress::all!(percent = 65.0, name = "notes.txt");
///     assert_eq!(labels.next().unwrap().1, "笔记正在传输 notes.txt，进度 65.0%");
///     assert_eq!(locale(), Locale::ZhCn);
/// }
/// ```
///
/// # References and fallback
///
/// `{@brand.app}` expands a static message from the root of the same file at
/// compile time. References may chain, but cycles and references to messages
/// with runtime arguments are errors. Write `{{@brand.app}}` for the literal
/// text `{@brand.app}`.
///
/// By default all locales must supply the same keys. Set `fallback: true` to
/// copy a missing message from the default locale after expansion. An explicit
/// reference must always resolve in the language of the containing message.
///
/// # Sharing across crates
///
/// Put this declaration in a library crate such as `language`. Add
/// `shared: "terms"` alongside `default` and `supported` to supply static terms
/// from `terms/<tag>.toml` in that package. For example, `terms/en.toml` can
/// define a term using another term in the same file.
///
/// ```toml
/// [device]
/// label = "devices"
/// connected = "connected {@device.label}"
/// ```
///
/// Each dependent crate invokes `language::catalog!()` at its own crate root.
/// Its `locales/en.toml` can combine shared terms with runtime values.
///
/// ```toml
/// title = "My {@shared::device.label}"
/// summary = "Limit: {limit}, {@shared::device.connected}: {count}"
/// ```
///
/// `{@shared.device.label}` would instead select the local `[shared.device]`
/// table. Only the configuration package needs the shared files. Include them
/// in the published package if you set `[package].include` in `Cargo.toml`.
/// Calling `language::set_locale` changes the locale in all dependent catalogs.
#[cfg(feature = "macros")]
#[macro_export]
macro_rules! define_locales {
    ($($options:tt)*) => {
        #[doc(hidden)]
        pub use $crate::__localnx;
        $crate::__localnx::__define! { $($options)* }
        $crate::__localnx_system!(Locale);
        $crate::__localnx_serde!(Locale);
    };
}

// Feature selection belongs to localnx. A cfg inside the generated code would
// instead check the features of the crate invoking define_locales!.
#[cfg(all(feature = "macros", feature = "system"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __localnx_system {
    ($locale:ident) => {
        impl $locale {
            /// Return the first supported system preference without changing the locale.
            pub fn detect() -> ::core::option::Option<Self> {
                $crate::__localnx::sys_locale::get_locales().find_map(|tag| Self::parse(&tag))
            }
        }
    };
}

#[cfg(all(feature = "macros", not(feature = "system")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __localnx_system {
    ($locale:ident) => {};
}

#[cfg(all(feature = "macros", feature = "serde"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __localnx_serde {
    ($locale:ident) => {
        const _: () = {
            use ::core::result::Result;
            use $crate::__localnx::serde;

            impl serde::Serialize for $locale {
                fn serialize<S: serde::Serializer>(
                    &self,
                    serializer: S,
                ) -> Result<S::Ok, S::Error> {
                    serializer.serialize_str(self.as_str())
                }
            }

            struct LocaleVisitor;

            impl<'de> serde::de::Visitor<'de> for LocaleVisitor {
                type Value = $locale;

                fn expecting(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    f.write_str("a supported locale tag")
                }

                fn visit_str<E: serde::de::Error>(self, tag: &str) -> Result<Self::Value, E> {
                    $locale::parse(tag)
                        .ok_or_else(|| E::invalid_value(serde::de::Unexpected::Str(tag), &self))
                }
            }

            impl<'de> serde::Deserialize<'de> for $locale {
                fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                    d.deserialize_str(LocaleVisitor)
                }
            }
        };
    };
}

#[cfg(all(feature = "macros", not(feature = "serde")))]
#[doc(hidden)]
#[macro_export]
macro_rules! __localnx_serde {
    ($locale:ident) => {};
}
