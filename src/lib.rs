//! Compile-time localization with a shared, application-defined set of locales.

#[cfg(feature = "macros")]
mod locale;

// Reexport this module from the configuration crate so `catalog!` can reach
// the proc macro even when the caller depends only on that crate.
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod __localnx {
    pub use crate::locale::lookup;
    pub use localnx_macros::{__catalog, __define};
    #[cfg(feature = "serde")]
    pub use serde;
    #[cfg(feature = "system")]
    pub use sys_locale;
}

/// Declare the application's locales once at the crate root.
///
/// `supported` sets the order of `Locale::ALL` and the names of the TOML files.
/// Use hyphen-separated language tags, for example `en`, `zh-CN` or `sr-Latn`.
/// The default must be one of the supported tags. Set `fallback: true` to fill
/// missing translations from the default locale at compile time.
///
/// ```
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
/// Invoke `catalog!()` in the same crate or `config_crate::catalog!()` in
/// downstream crates to compile their own translations against this definition.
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
