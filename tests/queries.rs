#![cfg(feature = "macros")]

use std::{cell::Cell, fmt};

localnx::define_locales! {
    default: "zh-CN",
    supported: ["en", "zh-CN"],
}

catalog! {
    path: "tests/locales",
    module: tr,
    #[cfg(debug_assertions)] group development;
}

#[test]
fn static_get_is_const_and_queries_follow_declared_order() {
    const LABEL: &str = tr::ui::confirm::get(Locale::En);
    assert_eq!(LABEL, "OK");
    assert_eq!(tr::ui::literal(), "{确定}");
    assert_eq!(
        tr::ui::confirm::all().collect::<Vec<_>>(),
        [(Locale::En, "OK"), (Locale::ZhCn, "确定")]
    );
    assert_eq!(locale(), Locale::ZhCn);
    #[cfg(debug_assertions)]
    assert_eq!(tr::development::trace(), "报告");
}

#[test]
fn nested_references_keep_literal_braces_and_per_locale_formats() {
    const CAPTION: &str = tr::ui::caption::get(Locale::En);
    assert_eq!(CAPTION, "Choose {ok} / OK / Choose {ok}");
    assert_eq!(tr::ui::caption(), "选择{确定}");
    assert_eq!(
        tr::ui_extra::label::all().collect::<Vec<_>>(),
        [(Locale::En, "{{ok}}"), (Locale::ZhCn, "{确定}")]
    );
    assert_eq!(tr::ui::sample(255), "255：选择{确定}");
    assert_eq!(
        tr::ui::sample::all(255_u16).collect::<Vec<_>>(),
        [
            (
                Locale::En,
                "Choose {ok} / OK / Choose {ok} {@ui.confirm} 000000FF".into()
            ),
            (Locale::ZhCn, "255：选择{确定}".into()),
        ]
    );
}

#[test]
fn distinct_formats_share_one_argument() {
    assert_eq!(tr::ui::number::get(Locale::En, 255_u16), "#000000FF / 255");
    assert_eq!(tr::ui::number(255), "编号 255");
    assert_eq!(
        tr::ui::usage::all(1.25).next(),
        Some((Locale::En, "1.25 MB".into()))
    );
}

#[test]
fn expressions_run_once_in_call_order_even_when_reordered_or_repeated() {
    let mut order = String::new();
    let result = tr::ui::nested::repeat::get!(
        {
            order.push('L');
            Locale::En
        },
        b = {
            order.push('B');
            "second"
        },
        a = {
            order.push('A');
            String::from("first")
        },
    );
    assert_eq!(order, "LBA");
    assert_eq!(result, "second and first / first");
    assert_eq!(
        tr::ui::nested::progress!(percent = 20, name = "file"),
        "file（20%）"
    );
}

struct Counted<'a>(&'a Cell<usize>);
impl fmt::Display for Counted<'_> {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.set(self.0.get() + 1);
        output.write_str("file")
    }
}

#[test]
fn all_formats_only_consumed_items_and_keeps_borrowed_values() {
    let count = Cell::new(0);
    let mut results = tr::ui::nested::progress::all!(name = Counted(&count), percent = 38);
    assert_eq!(count.get(), 0);
    assert_eq!(results.next(), Some((Locale::En, "38%: file".into())));
    assert_eq!(count.get(), 1);
    assert_eq!(results.next(), Some((Locale::ZhCn, "file（38%）".into())));
    assert_eq!(count.get(), 2);
    assert_eq!(results.next(), None);
}

#[cfg(feature = "serde")]
#[test]
fn preferences_round_trip_by_language_tag() {
    assert_eq!(serde_json::to_string(&Locale::ZhCn).unwrap(), r#""zh-CN""#);
    assert_eq!(
        serde_json::from_str::<Locale>(r#""en""#).unwrap(),
        Locale::En
    );
    assert!(serde_json::from_str::<Locale>(r#""unknown""#).is_err());
}

#[cfg(feature = "system")]
#[test]
fn detection_does_not_override_the_current_preference() {
    let before = locale();
    if let Some(detected) = Locale::detect() {
        assert!(Locale::ALL.contains(&detected));
    }
    assert_eq!(locale(), before);
}
