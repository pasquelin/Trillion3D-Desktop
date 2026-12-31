//! F3: each candidate writes the user file whole, from the table the registry would hold (the
//! items of a load): it builds its own document from it, then produces the text.

use crate::data::{Item, Load, Node, Val};
use crate::fields;

/// A writer of the bench.
pub type Writer = fn(&Load) -> Result<String, String>;

/// The writers of a build, by name, beside the reader of the same candidate (which checks the
/// text written, outside the timed region).
pub fn candidates() -> Vec<(&'static str, Writer)> {
    let mut all: Vec<(&'static str, Writer)> =
        vec![(fields::TOML_EDIT, toml_edit), (crate::read::KDL, kdl)];
    if !cfg!(feature = "kdl-span") {
        all.extend([
            (fields::TOML, toml_serde as Writer),
            (fields::SERDE_JSON, json),
            (fields::RON, ron_serde),
        ]);
    }
    all
}

/// A value of `toml_edit`.
pub fn toml_edit_value(value: &Val) -> toml_edit::Value {
    match value {
        Val::Int(i) => toml_edit::Value::from(*i),
        Val::Float(f) => toml_edit::Value::from(*f),
        Val::Bool(b) => toml_edit::Value::from(*b),
        Val::Text(s) => toml_edit::Value::from(s.as_str()),
    }
}

/// `toml_edit`: a `DocumentMut`, tables and values inserted in the order of the load.
pub fn toml_edit(load: &Load) -> Result<String, String> {
    fn fill(table: &mut toml_edit::Table, items: &[Item]) {
        for item in items {
            let node = match &item.node {
                Node::Leaf(v) => toml_edit::Item::Value(toml_edit_value(v)),
                Node::Branch(children) => {
                    let mut sub = toml_edit::Table::new();
                    fill(&mut sub, children);
                    toml_edit::Item::Table(sub)
                }
            };
            table.insert(&item.key, node);
        }
    }
    let mut doc = toml_edit::DocumentMut::new();
    fill(doc.as_table_mut(), &load.root);
    Ok(doc.to_string())
}

/// `toml` (witness): a `toml::Table`, then `toml::to_string`.
pub fn toml_serde(load: &Load) -> Result<String, String> {
    fn table(items: &[Item]) -> toml::Table {
        items
            .iter()
            .map(|item| {
                let value = match &item.node {
                    Node::Leaf(Val::Int(i)) => toml::Value::Integer(*i),
                    Node::Leaf(Val::Float(f)) => toml::Value::Float(*f),
                    Node::Leaf(Val::Bool(b)) => toml::Value::Boolean(*b),
                    Node::Leaf(Val::Text(s)) => toml::Value::String(s.clone()),
                    Node::Branch(children) => toml::Value::Table(table(children)),
                };
                (item.key.clone(), value)
            })
            .collect()
    }
    toml::to_string(&table(&load.root)).map_err(|e| e.to_string())
}

/// `serde_json` (witness): a map, then `to_string_pretty` (one value per line).
pub fn json(load: &Load) -> Result<String, String> {
    fn map(items: &[Item]) -> serde_json::Map<String, serde_json::Value> {
        items
            .iter()
            .map(|item| {
                let value = match &item.node {
                    Node::Leaf(Val::Int(i)) => serde_json::Value::from(*i),
                    Node::Leaf(Val::Float(f)) => serde_json::Value::from(*f),
                    Node::Leaf(Val::Bool(b)) => serde_json::Value::Bool(*b),
                    Node::Leaf(Val::Text(s)) => serde_json::Value::String(s.clone()),
                    Node::Branch(children) => serde_json::Value::Object(map(children)),
                };
                (item.key.clone(), value)
            })
            .collect()
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(map(&load.root)))
        .map_err(|e| e.to_string())
}

/// `ron` (witness): a map value, then `to_string_pretty` with its default configuration.
pub fn ron_serde(load: &Load) -> Result<String, String> {
    fn map(items: &[Item]) -> ron::Value {
        let mut entries = ron::Map::new();
        for item in items {
            let value = match &item.node {
                Node::Leaf(Val::Int(i)) => ron::Value::Number(ron::value::Number::from(*i)),
                Node::Leaf(Val::Float(f)) => ron::Value::Number(ron::value::Number::from(*f)),
                Node::Leaf(Val::Bool(b)) => ron::Value::Bool(*b),
                Node::Leaf(Val::Text(s)) => ron::Value::String(s.clone()),
                Node::Branch(children) => map(children),
            };
            entries.insert(ron::Value::String(item.key.clone()), value);
        }
        ron::Value::Map(entries)
    }
    ron::ser::to_string_pretty(&map(&load.root), ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())
}

/// A value of `kdl`.
pub fn kdl_value(value: &Val) -> kdl::KdlValue {
    match value {
        Val::Int(i) => kdl::KdlValue::Integer(i128::from(*i)),
        Val::Float(f) => kdl::KdlValue::Float(*f),
        Val::Bool(b) => kdl::KdlValue::Bool(*b),
        Val::Text(s) => kdl::KdlValue::String(s.clone()),
    }
}

/// `kdl`: a `KdlDocument` of nodes, laid out by `autoformat` (built without a layout, kdl
/// writes a whole table on one line), then displayed.
pub fn kdl(load: &Load) -> Result<String, String> {
    fn document(items: &[Item]) -> kdl::KdlDocument {
        let mut doc = kdl::KdlDocument::new();
        for item in items {
            let mut node = kdl::KdlNode::new(item.key.as_str());
            match &item.node {
                Node::Leaf(v) => node.push(kdl::KdlEntry::new(kdl_value(v))),
                Node::Branch(children) => node.set_children(document(children)),
            }
            doc.nodes_mut().push(node);
        }
        doc
    }
    let mut doc = document(&load.root);
    doc.autoformat();
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::user;
    use crate::tally::Tally;

    #[test]
    fn every_writer_writes_what_its_reader_reads_back() {
        let load = user(13, 50);
        let readers = crate::read::candidates();
        for (name, writer) in candidates() {
            let text = writer(&load);
            assert!(text.is_ok(), "{name}: {text:?}");
            let text = text.unwrap_or_default();
            assert!(
                text.lines().count() > 50,
                "{name}: one value per line\n{text}"
            );
            let reader = readers.iter().find(|r| r.0 == name).map(|r| r.1);
            let mut tally = Tally::default();
            assert_eq!(reader.map(|r| r(&text, &mut tally)), Some(Ok(())), "{name}");
            assert_eq!(tally.without_positions(), load.tally(), "{name}\n{text}");
        }
    }
}
