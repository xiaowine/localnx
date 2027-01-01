use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn decodes_only_static_escapes() {
    let plain = Template::parse("{{{{值}}}} {{name}}".into()).unwrap();
    assert_eq!(plain.text, "{{值}} {name}");
    assert!(plain.params.is_empty());

    let formatted = "{{{n:*>+#08.2X}}} {n:界^8} {n:x?} {n:?}";
    let template = Template::parse(formatted.into()).unwrap();
    assert_eq!(template.text, formatted);
    assert_eq!(
        template.params["n"],
        BTreeSet::from(["Debug".into(), "Display".into(), "UpperHex".into(),])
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
    let errors = parse(path, source).err().unwrap();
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
    assert!(parse(path, "a.b = 'one'\n[a]\nb = 'two'").is_err());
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
    assert!(load(&dir.0, &tags, 1, true).is_err());
    fs::write(&en, "account.login = '{user} {n}'\nhelp = '{{help}}'").unwrap();
    let catalog = load(&dir.0, &tags, 1, true).unwrap();
    let [login, help] = catalog.messages.as_slice() else {
        panic!()
    };
    assert_eq!(login.key, "account.login");
    assert_eq!(
        login.translations,
        ["{n:08x} {user} {n:b}", "{user} {n}", "{user} {n}"]
    );
    assert_eq!(
        login.params["n"],
        BTreeSet::from(["Binary".into(), "Display".into(), "LowerHex".into(),])
    );
    assert_eq!(help.translations, ["{help}"; 3]);
    assert_eq!(
        catalog.files.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([de, en])
    );
    let errors = load(&dir.0, &tags, 1, false)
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
    fs::write(dir.0.join("fr.toml"), "hello = '{usr}'\nby = 'salut'").unwrap();
    let tags = ["en".into(), "fr".into()];
    let errors = load(&dir.0, &tags, 0, true)
        .err()
        .unwrap()
        .into_compile_error()
        .to_string();
    assert!(errors.contains("hello") && errors.contains("usr") && errors.contains("user"));
    assert!(errors.contains("extra translation `by`"));
}
