#![cfg(feature = "macros")]

localnx::define_locales! {
    default: "en",
    supported: ["zh-CN", "zh-TW", "en", "ja"],
}

#[test]
fn regional_preferences_preserve_chinese_script() {
    for (tag, expected) in [
        ("zh_CN.UTF-8", Locale::ZhCn),
        ("zh-Hans-CN", Locale::ZhCn),
        ("zh-Hant-TW", Locale::ZhTw),
        ("ZH_tw", Locale::ZhTw),
        ("en_GB.UTF-8", Locale::En),
        ("ja-JP", Locale::Ja),
    ] {
        assert_eq!(Locale::parse(tag), Some(expected), "{tag}");
    }
    for tag in ["", "english", "fr-CA", "C.UTF-8"] {
        assert_eq!(Locale::parse(tag), None, "{tag}");
    }
    for &language in Locale::ALL {
        assert_eq!(Locale::parse(language.as_str()), Some(language));
    }
}

#[test]
fn switch_is_shared_across_threads_and_reset_uses_declared_default() {
    assert_eq!(locale(), Locale::En);
    set_locale(Locale::Ja);
    assert_eq!(std::thread::spawn(locale).join().unwrap(), Locale::Ja);
    reset_locale();
    assert_eq!(locale(), Locale::En);
}
