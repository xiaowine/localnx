localnx::define_locales! {
    default: "zh-CN",
    supported: ["zh-CN", "en"],
}

catalog! { path: "examples/basic/locales" }

fn main() {
    println!("{}", text::account::login());
    set_locale(Locale::En);
    println!("{}", text::device::battery(85));
    println!(
        "{}",
        text::transfer::progress!(name = "notes.txt", percent = 65.0)
    );
    for (language, label) in text::account::login::all() {
        println!("{}: {label}", language.as_str());
    }
}
