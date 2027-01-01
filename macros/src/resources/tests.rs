use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn decodes_only_static_escapes() {
    let mut plain = Template::parse("{{{{值}}}} {{name}}".into()).unwrap();
    assert!(plain.params.is_empty());
    plain.finish();
    assert_eq!(plain.text, "{{值}} {name}");

    let formatted = "{{{n:*>+#08.2X}}} {n:界^8} {n:x?} {n:?}";
    let template = Template::parse(formatted.into()).unwrap();
    assert_eq!(template.text, formatted);
    assert_eq!(
        template.params["n"],
        BTreeSet::from(["Debug", "Display", "UpperHex"])
    );
}

#[test]
fn rejects_invalid_placeholders_before_code_generation() {
    for text in [
        "{",
        "}",
        "{{}",
        "{}",
        "{0}",
        "{:?}",
        "{a.b}",
        "{type}",
        "{gen}",
        "{_}",
        "{r#fn}",
        "{x /*comment*/}",
        "{v:width$}",
        "{v:0$}",
        "{v:.*}",
        "{v:.precision$}",
        "{v:.}",
        "{v:.65536}",
        "{v:65536}",
        "{v:8#X}",
        "{v:{<8}",
        "{v:p}",
        "{v:zz}",
    ] {
        assert!(Template::parse(text.into()).is_err(), "accepted {text:?}");
    }
}

#[test]
fn reports_invalid_keys_and_leaves_together() {
    let path = Path::new("de.toml");
    let source = r#"
        [account]
        gen = 'x'
        'bad-key' = 'x'
        'a.b' = 'x'
        '' = 'x'
        empty = ''
        number = 1
        list = ['x']
        [account.blank]
    "#;
    let errors = parse(path, source, None).err().unwrap();
    let reasons: Vec<_> = errors.into_iter().map(|e| e.to_string()).collect();
    for name in [
        "gen", "bad-key", "a.b", "", "empty", "number", "list", "blank",
    ] {
        let key = format!("`account.{name}`");
        assert!(
            reasons
                .iter()
                .any(|e| e.contains("de.toml") && e.contains(&key)),
            "{reasons:?}"
        );
    }
    assert!(parse(path, "a.b = 'one'\n[a]\nb = 'two'", None).is_err());
}

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("localnx-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fallback_keeps_locale_order_and_unions_bounds() {
    let dir = Directory::new();
    let tags = ["de".into(), "en".into(), "fr".into()];
    let en = dir.0.join("en.toml");
    let de = dir.0.join("de.toml");
    fs::write(&de, "account.login = '{n:08x} {user} {n:b}'").unwrap();
    assert!(load(&dir.0, &tags, 1, true, Scope::Local(None)).is_err());
    fs::write(&en, "account.login = '{user} {n}'\nhelp = '{{help}}'").unwrap();
    let catalog = load(&dir.0, &tags, 1, true, Scope::Local(None)).unwrap();
    let [login, help] = catalog.messages.as_slice() else {
        panic!()
    };
    assert_eq!(login.key, "account.login");
    assert_eq!(
        login.texts(1).collect::<Vec<_>>(),
        ["{n:08x} {user} {n:b}", "{user} {n}", "{user} {n}"]
    );
    assert_eq!(
        login.params["n"],
        BTreeSet::from(["Binary", "Display", "LowerHex"])
    );
    assert_eq!(help.texts(1).collect::<Vec<_>>(), ["{help}"; 3]);
    assert_eq!(
        catalog.files.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([de, en])
    );
    let errors = load(&dir.0, &tags, 1, false, Scope::Local(None))
        .err()
        .unwrap()
        .into_compile_error()
        .to_string();
    assert!(errors.contains("help") && errors.contains("fr.toml"));
}

#[test]
fn fallback_rejects_misspelled_keys_and_parameters() {
    let dir = Directory::new();
    fs::write(dir.0.join("en.toml"), "hello = '{user}'\nbye = 'bye'").unwrap();
    fs::write(
        dir.0.join("fr.toml"),
        "hello = '{usr}'\nby = 'salut'\nz = 'fin'",
    )
    .unwrap();
    let tags = ["en".into(), "fr".into()];
    let errors = load(&dir.0, &tags, 0, true, Scope::Local(None))
        .err()
        .unwrap()
        .into_compile_error()
        .to_string();
    assert!(errors.contains("hello") && errors.contains("usr") && errors.contains("user"));
    assert!(errors.contains("extra translation `by`"));
    assert!(errors.contains("extra translation `z`"));
}

fn reference_error(source: &str) -> String {
    let errors = parse(Path::new("fr.toml"), source, None)
        .err()
        .expect("invalid graph");
    errors
        .into_iter()
        .map(|e| e.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn invalid_targets_report_the_locale_and_chain() {
    for (source, reason, chain) in [
        ("a = '{@a}'", "self reference", "a -> a"),
        ("a = '{@b}'\nb = '{@a}'", "circular", "a -> b -> a"),
        (
            "a = '{@b}'\nb = '{@c}'\nc = '{@a}'",
            "circular",
            "a -> b -> c -> a",
        ),
        (
            "z = '{@a}'\na = '{@b}'",
            "missing translation",
            "z -> a -> b",
        ),
        ("a = '{@b}'\nb.c = 'C'", "non-string", "a -> b"),
        ("a = '{@b}'\nb = 42", "non-string", "a -> b"),
        (
            "a = '{@b}'\nb = '{@c}'\nc = '{id:08X}'",
            "dynamic parameters",
            "a -> b -> c",
        ),
        (
            "a = '{@shared::brand}'",
            "no shared catalog",
            "a -> shared::brand",
        ),
    ] {
        let error = reference_error(source);
        assert!(
            error.contains("fr.toml") && error.contains(reason) && error.contains(chain),
            "{error}"
        );
    }
}

#[test]
fn references_require_valid_segments_without_format_specifiers() {
    for bad in [
        "", "a.", ".a", "a..b", "a.b:08X", "a::b", "shared::", "type", "a b", "a ", "a-b",
    ] {
        let error = reference_error(&format!("msg = '{{@{bad}}}'"));
        assert!(
            error.contains("`msg`") && error.contains("invalid static reference"),
            "{error}"
        );
    }
    assert!(reference_error("msg = '{@a'").contains("unclosed"));
}

#[test]
fn fallback_cannot_supply_a_term_to_an_existing_translation() {
    let dir = Directory::new();
    let tags = ["en".into(), "fr".into()];
    fs::write(
        dir.0.join("en.toml"),
        "name = 'Notes'\ntitle = 'About {@name}'",
    )
    .unwrap();
    fs::write(dir.0.join("fr.toml"), "title = 'À propos de {@name}'").unwrap();
    let error = load(&dir.0, &tags, 0, true, Scope::Local(None))
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("fr.toml") && error.contains("title -> name"),
        "{error}"
    );
    fs::write(dir.0.join("en.toml"), "name = 'Notes {id}'").unwrap();
    let error = load(&dir.0, &tags, 0, true, Scope::Terms)
        .err()
        .unwrap()
        .to_string();
    assert!(
        error.contains("shared term `name` contains dynamic parameters"),
        "{error}"
    );
}

#[test]
fn depth_limit_includes_already_resolved_dependencies() {
    let mut source = String::from("n0 = 'ok'\n");
    for n in 1..=63 {
        source.push_str(&format!("n{n} = '{{@n{}}}'\n", n - 1));
    }
    // Both roots depend on n62. The shorter path is visited first.
    source.push_str("a = '{@n62}'\n");
    let entries = parse(Path::new("fr.toml"), &source, None).unwrap();
    assert_eq!(entries["n63"].text, "ok");
    source.push_str("z = '{@n63}'\n");
    let error = reference_error(&source);
    assert!(
        error.contains("depth exceeds 64: z -> n63 -> n62") && error.ends_with(" -> n0"),
        "{error}"
    );
}

#[test]
fn repeated_references_are_bounded_before_materialization() {
    let mut source = String::from("n0 = 'x'\n");
    for n in 1..=20 {
        source.push_str(&format!(
            "n{n} = '{{@n{prev}}}{{@n{prev}}}'\n",
            prev = n - 1
        ));
    }
    let error = reference_error(&format!("{source}oversize = '{{@n20}}!'"));
    assert!(error.contains("exceeds 1 MiB: oversize -> n20"), "{error}");
    for i in 0..16 {
        source.push_str(&format!("copy{i} = '{{@n20}}'\n"));
    }
    let error = reference_error(&source);
    assert!(error.contains("exceed 16 MiB per locale"), "{error}");
}
