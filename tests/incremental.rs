#![cfg(feature = "macros")]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::SystemTime;

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[ignore = "builds a standalone Cargo consumer from scratch and runs incremental rebuilds"]
fn shared_and_local_terms_invalidate_the_consumer() {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("localnx-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let temp = TempDir(root);
    let root = &temp.0;
    let write = |path: &str, contents: &str| {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    };
    let cargo = |dir: &str, args: &[&str]| {
        Command::new(env!("CARGO"))
            .current_dir(root.join(dir))
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env("CARGO_INCREMENTAL", "1")
            .arg("--offline")
            .args(args)
            .output()
            .unwrap()
    };

    write(
        "config/Cargo.toml",
        &format!(
            r#"[package]
name = "app-language"
version = "0.1.0"
edition = "2024"
include = ["src/**", "terms/**"]

[dependencies]
i18n = {{ package = "localnx", path = {:?}, version = "{}" }}
"#,
            env!("CARGO_MANIFEST_DIR"),
            env!("CARGO_PKG_VERSION")
        ),
    );
    write(
        "config/src/lib.rs",
        r#"i18n::define_locales! {
    default: "en",
    supported: ["en", "zh-CN"],
    fallback: true,
    shared: "terms",
}
"#,
    );
    write(
        "config/terms/en.toml",
        "brand.name = 'Cloud'\nbrand.app = '{@brand.name} {{id}} {{@missing}}'",
    );
    let shared = "brand.name = '星'\nbrand.app = '{@brand.name}云'";
    write("config/terms/zh-CN.toml", shared);
    let files = stdout(cargo("config", &["package", "--list", "--allow-dirty"]));
    for term in ["terms/en.toml", "terms/zh-CN.toml"] {
        assert!(files.lines().any(|line| line == term), "{files}");
    }

    write(
        "client/Cargo.toml",
        r#"[package]
name = "client"
version = "0.1.0"
edition = "2024"

[dependencies]
lang = { package = "app-language", path = "../config" }
"#,
    );
    write(
        "client/src/main.rs",
        r#"lang::catalog!();
fn main() {
    let mut titles = text::title::all();
    assert_eq!(titles.len(), 2);
    assert_eq!(titles.next(), Some((lang::Locale::En, text::title())));
    assert_eq!(titles.next(), Some((lang::Locale::ZhCn, text::title::get(lang::Locale::ZhCn))));
    print!("{} / {} / {}", text::title(), text::title::get(lang::Locale::ZhCn), text::label(15));
}
"#,
    );
    write(
        "client/locales/en.toml",
        "title = '{@action.open} {@shared::brand.app}'\naction.open = 'Open'\nlabel = '{@shared::brand.app} {id:02X}'",
    );
    let local = "title = '{@action.open}{@shared::brand.app}'\naction.open = '打开'";
    write("client/locales/zh-CN.toml", local);
    let run = || cargo("client", &["run", "--quiet"]);
    assert_eq!(
        stdout(run()),
        "Open Cloud {id} {@missing} / 打开星云 / Cloud {id} {@missing} 0F"
    );

    write("config/terms/zh-CN.toml", &shared.replace('星', "彩"));
    assert_eq!(
        stdout(run()),
        "Open Cloud {id} {@missing} / 打开彩云 / Cloud {id} {@missing} 0F"
    );

    write("client/locales/zh-CN.toml", &local.replace("打开", "启动"));
    assert_eq!(
        stdout(run()),
        "Open Cloud {id} {@missing} / 启动彩云 / Cloud {id} {@missing} 0F"
    );

    // An explicit reference must not inherit the English term, even with fallback enabled.
    write("config/terms/zh-CN.toml", "brand.name = '彩'");
    let failed = run();
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        !failed.status.success()
            && stderr.contains("zh-CN.toml")
            && stderr.contains("title -> shared::brand.app"),
        "{stderr}"
    );
}
