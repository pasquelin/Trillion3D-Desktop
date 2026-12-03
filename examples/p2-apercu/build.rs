//! Declares to macOS the languages the editor speaks (presentation.md 17.4, D4).
//!
//! A bare program carries no property list: AppKit then knows no language of it and draws its own
//! texts (the menu of the green button, the items of the window menu) in English, in their old
//! form. Two keys in the `__TEXT,__info_plist` section suffice (LS22): the language of
//! development and the list of languages. The list is read from the one table of the editor,
//! `src/labels.rs`, so that it is never written twice.

use std::{env, error::Error, fs, path::PathBuf};

/// The table of the languages of the editor, the one source of the list.
const LABELS: &str = "src/labels.rs";

/// The head of each line of that table: `(Language::French, "fr"),`.
const ROW_HEAD: &str = "(Language::";

/// The language of development: the editor's fallback, English (`labels.rs`, `FALLBACK`).
const DEVELOPMENT_LANGUAGE: &str = "en";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={LABELS}");
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return Ok(());
    }
    let table = fs::read_to_string(LABELS)?;
    let codes: Vec<&str> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix(ROW_HEAD))
        .filter_map(|rest| rest.split('"').nth(1))
        .collect();
    if !codes.contains(&DEVELOPMENT_LANGUAGE) {
        return Err(format!("{LABELS}: no row for the language {DEVELOPMENT_LANGUAGE}").into());
    }
    let entries: String = codes
        .iter()
        .map(|code| format!("\t\t<string>{code}</string>\n"))
        .collect();
    let list = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>CFBundleDevelopmentRegion</key>\n\
         \t<string>{DEVELOPMENT_LANGUAGE}</string>\n\
         \t<key>CFBundleLocalizations</key>\n\
         \t<array>\n\
         {entries}\
         \t</array>\n\
         </dict>\n\
         </plist>\n"
    );
    let path = PathBuf::from(env::var("OUT_DIR")?).join("Info.plist");
    fs::write(&path, list)?;
    // Each piece of `-sectcreate` passed alone, so that a comma in the path never cuts it.
    for piece in [
        "-sectcreate",
        "__TEXT",
        "__info_plist",
        path.to_str()
            .ok_or("the path of the property list is not text")?,
    ] {
        println!("cargo::rustc-link-arg-bins=-Xlinker");
        println!("cargo::rustc-link-arg-bins={piece}");
    }
    Ok(())
}
