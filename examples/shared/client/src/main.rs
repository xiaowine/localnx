use shared_language::{Locale, reset_locale, set_locale};

shared_language::catalog!();

fn status() -> String {
    format!("{} — {}", text::title(), shared_library::summary(2))
}

fn main() {
    for &language in Locale::ALL {
        set_locale(language);
        println!("{}", status());
    }
    reset_locale();
}

#[test]
fn a_switch_is_visible_in_both_crates() {
    assert_eq!(status(), "设备 — 已连接 2 台设备，上限 8 台");
    set_locale(Locale::En);
    assert_eq!(status(), "Devices — Limit: 8, connected: 2");
    assert_eq!(text::title::get(Locale::ZhCn), "设备");
    assert_eq!(shared_language::locale(), Locale::En);
    reset_locale();
    assert_eq!(shared_library::summary(3), "已连接 3 台设备，上限 8 台");
}
