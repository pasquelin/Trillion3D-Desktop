//! Declares to macOS the languages the editor speaks (docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md 17.4, D4).
//!
//! A bare program carries no property list: AppKit then knows no language of it and draws its own
//! texts (the menu of the green button, the items of the window menu) in English, in their old
//! form. Two keys in the `__TEXT,__info_plist` section suffice (LS22): the language of
//! development and the list of languages. The list is read from the one table of the editor,
//! `src/labels.rs`, so that it is never written twice.

use std::{env, error::Error, fs, path::PathBuf};

/// The table of the languages of the editor, the one source of the list.
const LABELS: &str = "src/labels.rs";

/// The line that opens the code of each language, `Language::code`, in the order of the
/// languages.
const CODES_HEAD: &str = "pub(crate) const fn code(self) -> &'static str {";

/// The head of each arm of it: `Self::French => "fr",`.
const ROW_HEAD: &str = "Self::";

/// The head of the table of the languages, `define_choice_table!`, whose lines up to its closing
/// brace name the languages, separated by commas: what the codes read are counted against.
const TABLE_HEAD: &str = "t3dd_base::define_choice_table!(pub(crate) Language {";

/// The head of the line of the editor's fallback, the language of development:
/// `const FALLBACK: Language = Language::English;`.
const FALLBACK_HEAD: &str = "const FALLBACK: Language = Language::";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={LABELS}");
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return Ok(());
    }
    let table = fs::read_to_string(LABELS)?;
    // Each row: its language's name and its code.
    let rows: Vec<(&str, &str)> = table
        .lines()
        .skip_while(|line| line.trim() != CODES_HEAD)
        .skip_while(|line| !line.trim().starts_with(ROW_HEAD))
        .map_while(|line| line.trim().strip_prefix(ROW_HEAD))
        .filter_map(|rest| Some((rest.split(' ').next()?, rest.split('"').nth(1)?)))
        .collect();
    // An arm the reading above does not take ends it in silence: the codes read are counted
    // against the languages of the table, their names alone (neither an empty line nor a
    // comment), and a difference stops the build.
    let languages = table
        .lines()
        .skip_while(|line| line.trim() != TABLE_HEAD)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('}'))
        .flat_map(|line| line.split("//").next().unwrap_or_default().split(','))
        .filter(|name| !name.trim().is_empty())
        .count();
    if languages == 0 || rows.len() != languages {
        return Err(format!(
            "{LABELS}: {} codes read in `Language::code` for {languages} languages in its table",
            rows.len()
        )
        .into());
    }
    let fallback = table
        .lines()
        .find_map(|line| line.trim().strip_prefix(FALLBACK_HEAD))
        .and_then(|rest| rest.split(';').next().map(str::trim))
        .ok_or_else(|| format!("{LABELS}: no line `{FALLBACK_HEAD}…;`"))?;
    let development_language = rows
        .iter()
        .find(|(name, _)| *name == fallback)
        .map(|(_, code)| *code)
        .ok_or_else(|| format!("{LABELS}: no row for the fallback {fallback}"))?;
    let entries: String = rows
        .iter()
        .map(|(_, code)| format!("\t\t<string>{code}</string>\n"))
        .collect();
    let list = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>CFBundleDevelopmentRegion</key>\n\
         \t<string>{development_language}</string>\n\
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
