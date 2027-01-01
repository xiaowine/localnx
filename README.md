# localnx

[![crates.io version](https://img.shields.io/crates/v/localnx)](https://crates.io/crates/localnx)
[![Tests](https://github.com/xiaowine/localnx/actions/workflows/test.yml/badge.svg)](https://github.com/xiaowine/localnx/actions/workflows/test.yml)
[![Release](https://github.com/xiaowine/localnx/actions/workflows/release.yml/badge.svg)](https://github.com/xiaowine/localnx/actions/workflows/release.yml)
[![Total downloads](https://img.shields.io/crates/d/localnx?color=blue)](https://crates.io/crates/localnx)

English · [简体中文](https://github.com/xiaowine/localnx/blob/main/README.zh-CN.md) · [API](https://docs.rs/localnx) · [References and fallback](https://github.com/xiaowine/localnx/blob/main/docs/references.md) · [Apache-2.0](https://github.com/xiaowine/localnx/blob/main/LICENSE)

`localnx` compiles TOML translations into typed Rust functions and macros. It checks keys, placeholders and references at compile time. Static messages return `&'static str` without allocation. Messages with arguments format a `String` on demand. You can ship the executable without the TOML files.

## Installation

Requires **Rust 1.88.0 or newer**. Add [localnx](https://crates.io/crates/localnx) to your `Cargo.toml`.

```toml
[dependencies]
localnx = "0.1"
```

The default `macros` feature provides `define_locales!`. Enable `system` for `Locale::detect()` or `serde` to serialize and deserialize locale tags.

## Write translations

Create a `locales` directory next to your application's `Cargo.toml`. Each file is named after a supported locale. `{@brand.app}` inserts a static message from the same file. `{level}` and `{name}` take values from the caller.

**`locales/en.toml`**

```toml
[brand]
app = "Notes"

[account]
login = "Sign in to {@brand.app}"

[device]
battery = "Battery level: {level}%"

[transfer]
progress = "{@brand.app}: {percent:.1}% complete for {name}"
```

**`locales/zh-CN.toml`**

```toml
[brand]
app = "笔记"

[account]
login = "登录{@brand.app}"

[device]
battery = "剩余电量 {level}%"

[transfer]
progress = "{@brand.app}正在传输 {name}，进度 {percent:.1}%"
```

## Query messages

Declare the locales once at the crate root in `src/main.rs`. `catalog!()` generates the crate-visible `text` module.

```rust
localnx::define_locales! {
    default: "en",
    supported: ["en", "zh-CN"],
}
catalog!();

fn main() {
    const LOGIN: &str = text::account::login::get(Locale::En);
    assert_eq!(LOGIN, "Sign in to Notes");
    assert_eq!(text::device::battery(85), "Battery level: 85%");

    set_locale(Locale::ZhCn);
    assert_eq!(text::account::login(), "登录笔记");
    assert_eq!(
        text::transfer::progress!(name = "notes.txt", percent = 65.0),
        "笔记正在传输 notes.txt，进度 65.0%",
    );

    for (language, label) in text::account::login::all() {
        println!("{}: {label}", language.as_str());
    }
}
```

The number of distinct placeholders determines how to call a message. The examples below omit the `text` module and group prefixes.

| Arguments | Current locale | Explicit locale | All locales |
| --- | --- | --- | --- |
| None | `login()` | `login::get(lang)` | `login::all()` |
| One | `battery(85)` | `battery::get(lang, 85)` | `battery::all(85)` |
| Multiple | `progress!(name = f, percent = p)` | `progress::get!(lang, name = f, percent = p)` | `progress::all!(name = f, percent = p)` |

`locale()` reads the current locale and `reset_locale()` restores the default. `get` and `all` leave that setting unchanged. `all` yields translations lazily in `supported` order.

## Catalog rules

- Use non-keyword Rust identifiers for key segments and placeholder names. Languages can reorder or repeat the same named arguments. Fixed formats such as `{id:08X}` are supported.
- References can chain and point forward. Cycles, missing targets and references to messages with arguments fail compilation. Write `{{@brand.app}}` to display `{@brand.app}` literally.
- By default every language must have the same keys. Add `fallback: true` to `define_locales!` to inherit a missing message in full from the default locale. Explicit references must still resolve in the message's own language.
- Use `catalog! { path: "translations", module: tr }` to customize the resource directory and module name. Paths are relative to the package manifest.

## Share a language across crates

Put `define_locales!` in a library crate such as `language`. Each consumer depends on `language`, calls `language::catalog!()` at its crate root and keeps its own `locales/`. Calling `language::set_locale` switches all of these catalogs together.

To share terms, add `shared: "terms"` to the declaration and put static messages in `language/terms/<tag>.toml`. A consumer can use `title = "About {@shared::brand.app}"`. A dot in `{@shared.brand.app}` refers to a local key. Include each package's TOML files when publishing. No `build.rs` is required.

## Examples

Run these commands from the [repository root](https://github.com/xiaowine/localnx).

- [Single crate](https://github.com/xiaowine/localnx/tree/main/examples/basic) · `cargo run --example basic`
- [Shared locales and terms](https://github.com/xiaowine/localnx/tree/main/examples/shared) · `cargo run -p shared-client`
- API documentation · `cargo doc -p localnx --all-features --open`
