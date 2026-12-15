//! The candidates read through `serde`: JSON Lines by serde_json's `StreamDeserializer`, RON by
//! ron, both into the same derived structure, one object at a time (no list of every object is
//! built); the reference receiver's checksum taken from each object.

use crate::checksum::Checksum;
use crate::data;
use crate::fields;
use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::borrow::Cow;
use std::fmt;

#[derive(Deserialize)]
struct Head<'a> {
    #[serde(borrow)]
    format: Cow<'a, str>,
    #[serde(borrow)]
    id: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Placement {
    position: [f64; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

#[derive(Deserialize)]
struct Mesh<'a> {
    #[serde(borrow)]
    asset: Cow<'a, str>,
    #[serde(borrow)]
    materials: Vec<Cow<'a, str>>,
}

#[derive(Deserialize)]
struct Body<'a> {
    mass: f32,
    friction: f32,
    flags: u32,
    #[serde(borrow)]
    kind: Cow<'a, str>,
}

#[derive(Deserialize)]
struct Health {
    points: f32,
    lives: i32,
}

#[derive(Deserialize)]
struct Key {
    t: f32,
    v: f32,
}

#[derive(Deserialize)]
struct Curve {
    keys: Vec<Key>,
}

/// One object. The names of the blocks are those of the design; RON writes them under the
/// aliases (a RON identifier cannot hold `@`).
#[derive(Deserialize)]
struct Object<'a> {
    #[serde(borrow)]
    id: Cow<'a, str>,
    #[serde(borrow)]
    name: Cow<'a, str>,
    #[serde(borrow, default)]
    parent: Option<Cow<'a, str>>,
    #[serde(borrow)]
    order: Cow<'a, str>,
    #[serde(rename = "anim.curve@2", alias = "anim_curve_v2", default)]
    curve: Option<Curve>,
    #[serde(rename = "game.health@1", alias = "game_health_v1", default)]
    health: Option<Health>,
    #[serde(rename = "physics.body@1", alias = "physics_body_v1", borrow, default)]
    body: Option<Body<'a>>,
    #[serde(
        rename = "render.mesh_ref@4",
        alias = "render_mesh_ref_v4",
        borrow,
        default
    )]
    mesh: Option<Mesh<'a>>,
    #[serde(rename = "spatial.placement@1", alias = "spatial_placement_v1")]
    placement: Placement,
}

// The RON names of the blocks are written by `data::write_ron` from these constants; the
// aliases above must match them (a test reads a RON file back).
const _: [&str; 5] = [
    data::RON_CURVE,
    data::RON_HEALTH,
    data::RON_BODY,
    data::RON_MESH,
    data::RON_PLACEMENT,
];

impl Object<'_> {
    fn add_to(&self, sum: &mut Checksum) {
        sum.objects += 1;
        sum.text(&self.id);
        sum.text(&self.name);
        if let Some(parent) = &self.parent {
            sum.text(parent);
        }
        sum.text(&self.order);
        sum.blocks += 1;
        self.placement.position.iter().for_each(|&v| sum.f64(v));
        self.placement
            .rotation
            .iter()
            .chain(&self.placement.scale)
            .for_each(|&v| sum.f32(v));
        if let Some(m) = &self.mesh {
            sum.blocks += 1;
            sum.text(&m.asset);
            m.materials.iter().for_each(|id| sum.text(id));
        }
        if let Some(b) = &self.body {
            sum.blocks += 1;
            sum.f32(b.mass);
            sum.f32(b.friction);
            sum.u32(b.flags);
            sum.text(&b.kind);
        }
        if let Some(h) = &self.health {
            sum.blocks += 1;
            sum.f32(h.points);
            sum.i32(h.lives);
        }
        if let Some(c) = &self.curve {
            sum.blocks += 1;
            for k in &c.keys {
                sum.f32(k.t);
                sum.f32(k.v);
            }
        }
    }
}

fn add_head(head: &Head, sum: &mut Checksum) {
    sum.text(&head.format);
    sum.text(&head.id);
}

/// The objects of a run of JSON lines, one at a time.
pub fn read_jsonl_lines(lines: &str, sum: &mut Checksum) {
    for object in serde_json::Deserializer::from_str(lines).into_iter::<Object>() {
        match object {
            Ok(object) => object.add_to(sum),
            Err(_) => {
                sum.errors += 1;
                return;
            }
        }
    }
}

/// The head line, then the objects.
pub fn read_jsonl(text: &str) -> Checksum {
    let mut sum = Checksum::default();
    let (head, rest) = text.split_once('\n').unwrap_or((text, ""));
    match serde_json::from_str::<Head>(head) {
        Ok(head) => add_head(&head, &mut sum),
        Err(_) => sum.errors += 1,
    }
    read_jsonl_lines(rest, &mut sum);
    sum
}

/// The scene structure of RON, read field by field; its list of objects is read one object at
/// a time into the sum, never kept.
struct RonScene<'s> {
    sum: &'s mut Checksum,
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum SceneField {
    Format,
    Id,
    Objects,
}

struct RonObjects<'s> {
    sum: &'s mut Checksum,
}

impl<'de> DeserializeSeed<'de> for RonObjects<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for RonObjects<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a list of objects")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(object) = seq.next_element::<Object>()? {
            object.add_to(self.sum);
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for RonScene<'_> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_struct("Scene", &["format", fields::ID, fields::OBJECTS], self)
    }
}

impl<'de> Visitor<'de> for RonScene<'_> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a scene")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(field) = map.next_key::<SceneField>()? {
            match field {
                SceneField::Format | SceneField::Id => {
                    let text: Cow<'de, str> = map.next_value()?;
                    self.sum.text(&text);
                }
                SceneField::Objects => map.next_value_seed(RonObjects { sum: self.sum })?,
            }
        }
        Ok(())
    }
}

pub fn read_ron(text: &str) -> Checksum {
    let mut sum = Checksum::default();
    // The scene, then nothing but blanks after it.
    let read = ron::Deserializer::from_str(text).is_ok_and(|mut d| {
        RonScene { sum: &mut sum }.deserialize(&mut d).is_ok() && d.end().is_ok()
    });
    if !read {
        sum.errors += 1;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_forms_read_the_expected_checksum() {
        let scene = data::generate(300, 5);
        let expected = scene.checksum();
        let mut jsonl = String::new();
        data::write_jsonl(&scene, &scene.by_id(), &mut jsonl);
        assert_eq!(read_jsonl(&jsonl), expected);
        let mut ron = String::new();
        data::write_ron(&scene, &scene.by_id(), &mut ron);
        assert_eq!(read_ron(&ron), expected);
        assert_eq!(read_ron("(format: 1)").errors, 1);
        assert_eq!(read_ron(&format!("{ron} (format: \"x\")")).errors, 1);
    }
}
