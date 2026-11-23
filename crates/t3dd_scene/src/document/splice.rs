//! A field a type does not know, found inside a value (not at the top of its block): put back
//! into the canonical text of that value, in the inline table its path names. The path is in
//! ranks, as the reader of values gives it: the rank of a field, of a variant, of an item; an
//! optional value takes no step. The value is read by the one reader of the format
//! (`ValueTree`), the field added to its table, the value written again in canonical text.

use crate::document::values::{Level, ValueReader};
use crate::format::syntax::value::NodeKind;

/// Writes into `out` the text `value` (the canonical text of a field, of `level`) with the
/// entry `name = text` added to the inline table that `steps` names inside it; `false`, `out`
/// untouched, when the steps name no table of the value.
pub(crate) fn splice_unknown(
    reader: &mut ValueReader,
    value: &str,
    level: Level,
    steps: impl Iterator<Item = u32>,
    (name, text): (&str, &str),
    out: &mut String,
) -> bool {
    let Some(top) = reader.read_value(value) else {
        return false;
    };
    let mut node = top;
    let mut level = level;
    for step in steps {
        level = ValueReader::skip_optional(level);
        let Some((next, next_level)) = reader.enter(node, level, step) else {
            return false;
        };
        node = next;
        level = next_level;
    }
    if reader.tree.kind(node) != NodeKind::Table || !reader.add_entry(node, name, text) {
        return false;
    }
    reader.write(top, out);
    true
}

#[cfg(test)]
mod tests {
    use t3dd_reflect::{FieldDesc, Reflected};

    use super::*;

    /// A point of a path.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.point")]
    struct Point {
        x: f32,
    }

    /// Points, and one optional.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.points")]
    struct Points {
        all: Vec<Point>,
        maybe: Option<Point>,
    }

    fn spliced(value: &str, field: &FieldDesc, steps: &[u32]) -> Option<String> {
        let mut out = String::new();
        let mut reader = ValueReader::default();
        splice_unknown(
            &mut reader,
            value,
            Level::of_field(field),
            steps.iter().copied(),
            ("extra", "1"),
            &mut out,
        )
        .then_some(out)
    }

    #[test]
    fn an_unknown_field_goes_into_the_table_its_path_names() {
        let desc = Points::TYPE_DESC;
        let list = "[\n  { x = 1.0 },\n  { x = \"]\" },\n]";
        let field = |name: &str| desc.fields.iter().find(|field| field.name == name);
        let all = field("all");
        let maybe = field("maybe");
        assert_eq!(
            all.and_then(|all| spliced(list, all, &[1])).as_deref(),
            Some("[\n  { x = 1.0 },\n  { x = \"]\", extra = 1 },\n]")
        );
        assert_eq!(
            maybe.and_then(|maybe| spliced("{}", maybe, &[])).as_deref(),
            Some("{ extra = 1 }"),
            "an optional value takes no step"
        );
        assert_eq!(
            all.and_then(|all| spliced(list, all, &[2])),
            None,
            "no third item"
        );
        assert_eq!(
            all.and_then(|all| spliced("1.0", all, &[0])),
            None,
            "not a list"
        );
    }
}
