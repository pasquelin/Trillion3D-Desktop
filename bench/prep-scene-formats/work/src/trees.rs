//! The candidates that build a tree of the whole document: `toml` (`toml::Table`) and `kdl`
//! (`KdlDocument`); the reference receiver's checksum taken by a walk of the tree.

use crate::checksum::{Checksum, KeyClass};
use kdl::{KdlDocument, KdlNode, KdlValue};

fn toml_value(class: KeyClass, value: &toml::Value, sum: &mut Checksum) {
    match value {
        toml::Value::Float(v) => sum.float(class, *v),
        toml::Value::Integer(v) => sum.int(class, *v),
        toml::Value::String(t) => sum.text(t),
        toml::Value::Array(items) => items.iter().for_each(|v| toml_value(class, v, sum)),
        toml::Value::Table(table) => toml_fields(table, sum),
        toml::Value::Boolean(_) | toml::Value::Datetime(_) => sum.errors += 1,
    }
}

fn toml_fields(table: &toml::Table, sum: &mut Checksum) {
    for (key, value) in table {
        toml_value(KeyClass::of(key), value, sum);
    }
}

pub fn read_toml(text: &str) -> Checksum {
    let mut sum = Checksum::default();
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(_) => {
            sum.errors += 1;
            return sum;
        }
    };
    for (key, value) in &table {
        match (key.as_str(), value) {
            ("object", toml::Value::Array(objects)) => {
                for object in objects {
                    let toml::Value::Table(fields) = object else {
                        sum.errors += 1;
                        continue;
                    };
                    sum.objects += 1;
                    for (key, value) in fields {
                        if let toml::Value::Table(block) = value {
                            sum.blocks += 1;
                            toml_fields(block, &mut sum);
                        } else {
                            toml_value(KeyClass::of(key), value, &mut sum);
                        }
                    }
                }
            }
            _ => toml_value(KeyClass::of(key), value, &mut sum),
        }
    }
    sum
}

fn kdl_value(class: KeyClass, value: &KdlValue, sum: &mut Checksum) {
    match value {
        KdlValue::Float(v) => sum.float(class, *v),
        KdlValue::Integer(v) => match i64::try_from(*v) {
            Ok(v) => sum.int(class, v),
            Err(_) => sum.errors += 1,
        },
        KdlValue::String(t) => sum.text(t),
        KdlValue::Bool(_) | KdlValue::Null => sum.errors += 1,
    }
}

/// A node's values (arguments under the node's name, properties under their own), then its
/// children.
fn kdl_node(node: &KdlNode, sum: &mut Checksum) {
    let class = KeyClass::of(node.name().value());
    for entry in node.entries() {
        let class = entry.name().map_or(class, |n| KeyClass::of(n.value()));
        kdl_value(class, entry.value(), sum);
    }
    if let Some(children) = node.children() {
        children.nodes().iter().for_each(|n| kdl_node(n, sum));
    }
}

pub fn read_kdl(text: &str) -> Checksum {
    let mut sum = Checksum::default();
    let document = match KdlDocument::parse_v2(text) {
        Ok(document) => document,
        Err(_) => {
            sum.errors += 1;
            return sum;
        }
    };
    for node in document.nodes() {
        if node.name().value() == "object" {
            sum.objects += 1;
            for entry in node.entries() {
                kdl_value(KeyClass::Other, entry.value(), &mut sum);
            }
            if let Some(blocks) = node.children() {
                for block in blocks.nodes() {
                    sum.blocks += 1;
                    if let Some(fields) = block.children() {
                        fields.nodes().iter().for_each(|n| kdl_node(n, &mut sum));
                    }
                }
            }
        } else {
            kdl_node(node, &mut sum);
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use crate::floats::StdDebug;

    #[test]
    fn both_trees_read_the_expected_checksum() {
        let scene = data::generate(300, 9);
        let expected = scene.checksum();
        let mut toml = String::new();
        data::write_toml(&scene, &scene.by_id(), None, &mut StdDebug, &mut toml);
        assert_eq!(read_toml(&toml), expected);
        let mut kdl = String::new();
        data::write_kdl(&scene, &scene.by_id(), &mut kdl);
        assert_eq!(read_kdl(&kdl), expected);
    }
}
