# localnx

[![crates.io 版本](https://img.shields.io/crates/v/localnx)](https://crates.io/crates/localnx)
[![测试状态](https://github.com/xiaowine/localnx/actions/workflows/test.yml/badge.svg)](https://github.com/xiaowine/localnx/actions/workflows/test.yml)
[![发布状态](https://github.com/xiaowine/localnx/actions/workflows/release.yml/badge.svg)](https://github.com/xiaowine/localnx/actions/workflows/release.yml)
[![累计下载量](https://img.shields.io/crates/d/localnx?color=blue)](https://crates.io/crates/localnx)

[English](README.md) · 简体中文 · [API 文档](https://docs.rs/localnx) · [引用语法与语言回退（英文）](docs/references.md) · [Apache-2.0](LICENSE)

`localnx` 将 TOML 翻译编译成带类型检查的 Rust 函数和宏，在编译时校验翻译键、参数和文案引用。静态文案直接返回 `&'static str`，无需堆分配。带参数的文案在调用时格式化为 `String`。发布应用时无需附带 TOML 文件。

## 安装

需要 **Rust 1.88.0 或更高版本**。在项目的 `Cargo.toml` 中添加 [localnx](https://crates.io/crates/localnx) 依赖。

```toml
[dependencies]
localnx = "0.1"
```

默认启用的 `macros` 功能提供 `define_locales!`。启用 `system` 后可用 `Locale::detect()` 检测系统语言，启用 `serde` 后可按语言标签序列化和反序列化 `Locale`。

## 编写翻译

在应用的 `Cargo.toml` 旁创建 `locales` 目录，按语言标签命名文件。`{@brand.app}` 引用同一文件中的静态文案。`{level}` 和 `{name}` 的值由调用方传入。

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

## 查询文案

在 crate 根文件 `src/main.rs` 中声明一次支持的语言。`catalog!()` 会生成当前 crate 内可见的 `text` 模块。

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

调用方式由不同参数名的数量决定。下表省略了 `text` 模块和分组前缀。

| 参数数量 | 当前语言 | 指定语言 | 全部语言 |
| --- | --- | --- | --- |
| 无参数 | `login()` | `login::get(lang)` | `login::all()` |
| 单参数 | `battery(85)` | `battery::get(lang, 85)` | `battery::all(85)` |
| 多参数 | `progress!(name = f, percent = p)` | `progress::get!(lang, name = f, percent = p)` | `progress::all!(name = f, percent = p)` |

`locale()` 读取当前语言，`reset_locale()` 恢复默认语言。`get` 和 `all` 都不会切换当前语言。`all` 按 `supported` 的声明顺序迭代，取到某一项时才生成对应译文。

## 文案规则

- 翻译键的每一段及参数名都要使用合法的 Rust 标识符，并避开关键字。不同语言可以调整参数顺序或重复使用同一参数，支持 `{id:08X}` 等固定格式。
- 静态文案支持前向引用和多层引用。循环引用、目标不存在或目标带有动态参数时，编译会报错。要显示字面量 `{@brand.app}`，写成 `{{@brand.app}}`。
- 各语言默认必须提供相同的翻译键。在 `define_locales!` 中添加 `fallback: true` 后，缺失的文案整条使用默认语言的译文。已有文案中的显式引用仍须在本语言内解析成功。
- 使用 `catalog! { path: "translations", module: tr }` 可以自定义翻译目录和模块名称。目录相对于当前包的 `Cargo.toml`。

## 多个 crate 共享语言

将 `define_locales!` 放在一个公共库中，例如 `language`。各业务 crate 依赖 `language`，在 crate 根文件中调用 `language::catalog!()`，各自维护 `locales/`。调用 `language::set_locale` 即可统一切换语言。

需要共享术语时，在语言声明中添加 `shared: "terms"`，把静态文案放入 `language/terms/<语言标签>.toml`。业务文案可写成 `title = "关于{@shared::brand.app}"`。使用点号的 `{@shared.brand.app}` 仍然引用本地翻译键。发布各个包时需要包含各自的 TOML 文件，无需编写 `build.rs`。

## 运行示例

在 [localnx 仓库](https://github.com/xiaowine/localnx)根目录执行以下命令。

- [单 crate 示例](examples/basic) · `cargo run --example basic`
- [跨 crate 共享语言和术语](examples/shared) · `cargo run -p shared-client`
- API 文档 · `cargo doc -p localnx --all-features --open`
