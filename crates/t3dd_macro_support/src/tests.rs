//! The helpers read the keys of an attribute as `syn` hands them to a macro: each list below
//! is the inside of `#[attribute(…)]`, read by `syn::meta::parser`.

use super::*;
use syn::parse::Parser;
use syn::{LitInt, LitStr};

/// The messages of every error `list` gives when each key is read by `read`.
fn refusals(list: &str, read: impl FnMut(ParseNestedMeta) -> syn::Result<()>) -> Vec<String> {
    match syn::meta::parser(read).parse_str(list) {
        Ok(()) => Vec::new(),
        Err(error) => error.into_iter().map(|one| one.to_string()).collect(),
    }
}

#[test]
fn a_key_given_twice_is_refused_once() {
    let mut slot: Option<LitInt> = None;
    let refused = refusals("count = 1, count = 2", |meta| {
        set_once(&mut slot, meta.value()?.parse()?, &meta)
    });
    assert_eq!(refused, ["this key is given twice"]);
    // The first value is the one kept.
    assert_eq!(slot.map(|value| value.to_string()).as_deref(), Some("1"));
}

#[test]
fn a_flag_with_a_value_names_its_key() {
    let expected = "`admin` takes no value: write `admin` alone";
    for list in ["admin = true", "admin(\"yes\")", "admin true"] {
        let mut seen = false;
        assert_eq!(refusals(list, |meta| flag(&mut seen, &meta)), [expected]);
        let mut at = None;
        assert_eq!(refusals(list, |meta| flag_at(&mut at, &meta)), [expected]);
    }
    // Alone, it is read once, and refused a second time.
    let mut seen = false;
    assert!(refusals("admin", |meta| flag(&mut seen, &meta)).is_empty());
    assert!(seen);
    let mut at = None;
    assert_eq!(
        refusals("admin, admin", |meta| flag_at(&mut at, &meta)),
        ["this key is given twice"]
    );
    assert!(at.is_some());
}

#[test]
fn doc_lines_keep_their_inner_spaces() -> syn::Result<()> {
    let attrs = Attribute::parse_outer.parse_str(
        "/// The summary.\n///\n///     indented(code);\n#[inline]\n#[doc = \"no space\"]",
    )?;
    assert_eq!(
        doc_of(&attrs),
        "The summary.\n\n    indented(code);\nno space"
    );
    // A line as written, its first space kept; any other attribute is no line.
    assert_eq!(doc_line(&attrs[0]).as_deref(), Some(" The summary."));
    assert_eq!(doc_line(&attrs[3]), None);
    Ok(())
}

#[test]
fn pass_over_skips_a_value_and_a_list() {
    let mut keys = Vec::new();
    let refused = refusals(
        "range = 1 + 2, editor(title = \"x\", hidden), skip",
        |meta| {
            keys.push(meta.path.require_ident()?.to_string());
            pass_over(&meta)
        },
    );
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(keys, ["range", "editor", "skip"]);
}

/// What another macro reads is passed over without a word, whatever its form: that macro
/// refuses it once, in its own words. The commas of an expression do not end its key.
#[test]
fn pass_over_is_silent_up_to_the_next_key() {
    let mut keys = Vec::new();
    let refused = refusals(
        "skip true, default = Map::<u8, u8>::new(), range = , unit = \"m\" \"s\", next",
        |meta| {
            keys.push(meta.path.require_ident()?.to_string());
            pass_over(&meta)
        },
    );
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(keys, ["skip", "default", "range", "unit", "next"]);
}

const SIDES: Words<i8> = &[("left", -1), ("right", 1)];

#[test]
fn a_word_names_its_value_among_its_list() {
    assert_eq!(word_named(SIDES, "right"), Some(1));
    assert_eq!(word_named(SIDES, "up"), None);
    assert_eq!(word_of(SIDES, -1), "left");
    assert_eq!(word_of(SIDES, 0), "");
}

#[test]
fn a_word_value_is_read_among_its_list() {
    let mut read = None;
    let refused = refusals("side = right", |meta| {
        read = Some(word_value(&meta, SIDES, "")?.0);
        Ok(())
    });
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(read, Some(1));
    assert_eq!(
        refusals("side = up", |meta| word_value(&meta, SIDES, "").map(|_| ())),
        ["`up` is not `left` or `right`"]
    );
}

/// The refusal of an unknown word names it and lists every word, read from the list itself,
/// after what the words are when the macro says it.
#[test]
fn an_unknown_word_is_named_with_the_words_of_its_list() {
    const PHASES: Words<u8> = &[("now", 0), ("boundary", 1), ("later", 2)];
    assert_eq!(
        refusals("phase = soon", |meta| word_value(&meta, PHASES, "a phase")
            .map(|_| ())),
        ["`soon` is not a phase: `now`, `boundary` or `later`"]
    );
    const ONE: Words<u8> = &[("only", 0)];
    assert_eq!(
        refusals("side = other", |meta| word_value(&meta, ONE, "")
            .map(|_| ())),
        ["`other` is not `only`"]
    );
}

/// A word between quotes is refused in the words of a bare one.
#[test]
fn a_quoted_word_is_refused_as_a_bare_one() -> syn::Result<()> {
    let written: LitStr = syn::parse_str("\"right\"")?;
    assert_eq!(quoted_word(&written, SIDES, "")?, 1);
    let unknown: LitStr = syn::parse_str("\"up\"")?;
    let refused = quoted_word(&unknown, SIDES, "").map_err(|error| error.to_string());
    assert_eq!(refused, Err("`up` is not `left` or `right`".to_owned()));
    Ok(())
}
