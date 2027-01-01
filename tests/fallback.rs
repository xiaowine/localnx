#![cfg(feature = "macros")]

localnx::define_locales! {
    default: "en",
    supported: ["ja", "en", "zh-CN"],
    fallback: true,
}

catalog! { path: "tests/fallback" }

#[test]
fn absent_files_and_keys_inherit_only_missing_values() {
    assert_eq!(text::login::get(Locale::Ja), "Sign in");
    assert_eq!(text::login::get(Locale::ZhCn), "登录");
    assert_eq!(text::welcome::get(Locale::ZhCn, "Sue"), "Welcome, Sue!");
    assert_eq!(text::welcome::get(Locale::Ja, "Sue"), "Welcome, Sue!");
    assert_eq!(text::greeting::get(Locale::ZhCn), "欢迎");
    assert_eq!(
        text::login::all().map(|(_, v)| v).collect::<Vec<_>>(),
        ["Sign in", "Sign in", "登录"]
    );
}
