//! The data set of the demand (README.md, « Jeu de données »): generated from a seed, the same
//! content written in each form (TOML, JSON Lines, RON, KDL), and the checksum a right reading
//! gives.

use crate::checksum::Checksum;
use crate::floats::FloatText;
use std::collections::HashMap;
use std::fmt::Write as _;

/// The format named in the head of a scene file (design §3.4).
pub const FORMAT: &str = "t3dd.scene.v1";
/// Session seeds the identifiers are drawn among.
const SESSIONS: usize = 8;
/// One object in this many has no parent.
const ROOT_EVERY: u64 = 100;
/// One object in this many has a one-line comment before it.
const COMMENT_EVERY: u64 = 100;
/// The number of words of a comment, least and most.
const COMMENT_LENGTHS: (usize, usize) = (2, 5);
/// The characters of a name, least and most (the demand).
const NAME_LENGTHS: (usize, usize) = (6, 24);
/// The characters of an order key, least and most (the demand).
const ORDER_LENGTHS: (usize, usize) = (2, 6);
/// At most this many blocks besides the placement.
const MOST_EXTRA_BLOCKS: usize = 3;
/// The materials of a mesh reference, least and most (the demand).
const MATERIALS: (usize, usize) = (1, 4);
/// The `{ t, v }` pairs of a curve, least and most (the demand).
const CURVE_KEYS: (usize, usize) = (4, 16);
/// Half the side of the cube positions are drawn in, in metres.
pub const POSITION_RANGE: f64 = 5000.0;
/// The range the four components of a rotation are drawn in, before the quaternion is normed.
pub const ROTATION_RANGE: (f64, f64) = (-1.0, 1.0);
/// A drawn quaternion shorter than this is drawn again: normed, it would magnify the rounding.
const SHORTEST_QUATERNION: f64 = 1e-3;
/// The range of each scale component, [low, high].
pub const SCALE_RANGE: (f32, f32) = (0.1, 10.0);
/// The ranges of the numbers of the other blocks, [low, high]: mass in kilograms, friction,
/// health points, and the value of a curve key (its time is its rank).
const MASS_RANGE: (f32, f32) = (0.1, 1000.0);
const FRICTION_RANGE: (f32, f32) = (0.0, 1.0);
const POINTS_RANGE: (f32, f32) = (0.0, 500.0);
const CURVE_VALUE_RANGE: (f32, f32) = (-1.0, 1.0);
/// The characters of an identifier as written: two 16-digit hexadecimal numbers and a `-`.
const ID_TEXT_LENGTH: usize = 33;
const BODY_KINDS: [&str; 4] = ["static", "dynamic", "kinematic", "trigger"];
/// The alphabet of the order keys, in byte order (design §3.8).
pub const ORDER_ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// The alphabet of the names: no character that a form would have to escape.
const NAME_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 -_";
const COMMENT_WORDS: [&str; 8] = [
    "crate", "on", "the", "floor", "light", "near", "door", "tree",
];

/// The names of the blocks, sorted (the canonical form sorts the blocks by type name).
pub const CURVE: &str = "anim.curve@2";
pub const HEALTH: &str = "game.health@1";
pub const BODY: &str = "physics.body@1";
pub const MESH: &str = "render.mesh_ref@4";
pub const PLACEMENT: &str = "spatial.placement@1";

/// A small, fast generator (SplitMix64), seeded from a seed and a label so that each use draws
/// its own sequence.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64, label: &str) -> Self {
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        for byte in label.bytes() {
            state = (state ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
        }
        Rng(state)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number below `n` (at least 1); the bias of the modulo is below 2^-40 for the
    /// counts of this bench.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn between(&mut self, (low, high): (usize, usize)) -> usize {
        low + self.below(high - low + 1)
    }

    pub fn one_in(&mut self, n: u64) -> bool {
        self.next_u64().is_multiple_of(n)
    }

    /// A float in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// An f32 in [low, high] (the rounding to f32 can reach `high`) whose shortest text, read
    /// as f64 then rounded to f32, gives it back: every candidate reads it the same.
    pub fn robust_f32(&mut self, (low, high): (f32, f32)) -> f32 {
        loop {
            let value = self.range(f64::from(low), f64::from(high)) as f32;
            if robust_f32(value) {
                return value;
            }
        }
    }
}

/// Whether the shortest text of `value`, read as f64 then rounded to f32, is `value` (true for
/// nearly every value; a decimal text very near a midpoint between two f32 can round twice).
pub fn robust_f32(value: f32) -> bool {
    format!("{value:?}")
        .parse::<f64>()
        .is_ok_and(|wide| (wide as f32).to_bits() == value.to_bits())
}

/// A 128-bit identifier: a session seed and a counter for that seed (design §3.8).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Id {
    pub session: u64,
    pub counter: u64,
}

impl Id {
    pub fn write(&self, out: &mut String) {
        // Writing to a String does not fail.
        let _ = write!(out, "{:016x}-{:016x}", self.session, self.counter);
    }
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub asset: Id,
    pub materials: Vec<Id>,
}

#[derive(Clone, Debug)]
pub struct Body {
    pub mass: f32,
    pub friction: f32,
    pub flags: u32,
    pub kind: &'static str,
}

#[derive(Clone, Debug)]
pub struct Health {
    pub points: f32,
    pub lives: i32,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub id: Id,
    pub name: String,
    pub parent: Option<Id>,
    pub order: String,
    pub comment: Option<String>,
    pub position: [f64; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub mesh: Option<Mesh>,
    pub body: Option<Body>,
    pub health: Option<Health>,
    pub curve: Option<Vec<(f32, f32)>>,
}

/// A scene, its objects in creation order.
#[derive(Clone)]
pub struct Scene {
    pub id: Id,
    pub objects: Vec<Object>,
}

/// A name as the data set draws them.
pub fn name(rng: &mut Rng) -> String {
    text(rng, NAME_ALPHABET, NAME_LENGTHS)
}

fn text(rng: &mut Rng, alphabet: &[u8], lengths: (usize, usize)) -> String {
    let length = rng.between(lengths);
    (0..length)
        .map(|_| char::from(alphabet[rng.below(alphabet.len())]))
        .collect()
}

/// A free identifier of `session`: counters per session.
pub struct Ids {
    pub sessions: Vec<u64>,
    counters: Vec<u64>,
}

impl Ids {
    pub fn new(rng: &mut Rng, count: usize) -> Self {
        let sessions = (0..count).map(|_| rng.next_u64()).collect();
        Ids {
            sessions,
            counters: vec![0; count],
        }
    }

    pub fn next(&mut self, which: usize) -> Id {
        self.counters[which] += 1;
        Id {
            session: self.sessions[which],
            counter: self.counters[which],
        }
    }
}

pub fn placement(rng: &mut Rng) -> ([f64; 3], [f32; 4], [f32; 3]) {
    let position = [0; 3].map(|_| rng.range(-POSITION_RANGE, POSITION_RANGE));
    let rotation = loop {
        let raw = [0; 4].map(|_| rng.range(ROTATION_RANGE.0, ROTATION_RANGE.1));
        let norm = raw.iter().map(|c| c * c).sum::<f64>().sqrt();
        if norm < SHORTEST_QUATERNION {
            continue;
        }
        let unit = raw.map(|c| (c / norm) as f32);
        if unit.iter().all(|&c| robust_f32(c)) {
            break unit;
        }
    };
    let scale = [0; 3].map(|_| rng.robust_f32(SCALE_RANGE));
    (position, rotation, scale)
}

/// A new object of `ids`' session `which`, its parent drawn among `parents` (or none).
pub fn object(rng: &mut Rng, ids: &mut Ids, which: usize, parents: &[Id]) -> Object {
    let id = ids.next(which);
    let parent = if parents.is_empty() || rng.one_in(ROOT_EVERY) {
        None
    } else {
        Some(parents[rng.below(parents.len())])
    };
    let comment = rng.one_in(COMMENT_EVERY).then(|| {
        let words = rng.between(COMMENT_LENGTHS);
        (0..words)
            .map(|_| COMMENT_WORDS[rng.below(COMMENT_WORDS.len())])
            .collect::<Vec<_>>()
            .join(" ")
    });
    let (position, rotation, scale) = placement(rng);
    let mut object = Object {
        id,
        name: name(rng),
        parent,
        order: text(rng, ORDER_ALPHABET, ORDER_LENGTHS),
        comment,
        position,
        rotation,
        scale,
        mesh: None,
        body: None,
        health: None,
        curve: None,
    };
    // 0 to 3 distinct blocks among 4, each count equally likely.
    let extra = rng.below(MOST_EXTRA_BLOCKS + 1);
    let mut kinds = [0usize, 1, 2, 3];
    for k in 0..extra {
        let pick = k + rng.below(kinds.len() - k);
        kinds.swap(k, pick);
        match kinds[k] {
            0 => {
                let materials = rng.between(MATERIALS);
                object.mesh = Some(Mesh {
                    asset: ids.next(rng.below(ids.sessions.len())),
                    materials: (0..materials)
                        .map(|_| ids.next(rng.below(ids.sessions.len())))
                        .collect(),
                });
            }
            1 => {
                object.body = Some(Body {
                    mass: rng.robust_f32(MASS_RANGE),
                    friction: rng.robust_f32(FRICTION_RANGE),
                    flags: (rng.next_u64() >> 32) as u32,
                    kind: BODY_KINDS[rng.below(BODY_KINDS.len())],
                });
            }
            2 => {
                object.health = Some(Health {
                    points: rng.robust_f32(POINTS_RANGE),
                    lives: (rng.next_u64() >> 32) as u32 as i32,
                });
            }
            _ => {
                let keys = rng.between(CURVE_KEYS);
                object.curve = Some(
                    (0..keys)
                        .map(|k| (k as f32, rng.robust_f32(CURVE_VALUE_RANGE)))
                        .collect(),
                );
            }
        }
    }
    object
}

/// The scene of `count` objects drawn from `seed`.
pub fn generate(count: usize, seed: u64) -> Scene {
    let mut rng = Rng::new(seed, &format!("scene {count}"));
    let mut ids = Ids::new(&mut rng, SESSIONS + 1);
    // The last session is the document's own.
    let id = ids.next(SESSIONS);
    let mut objects: Vec<Object> = Vec::with_capacity(count);
    let mut created: Vec<Id> = Vec::with_capacity(count);
    for _ in 0..count {
        let which = rng.below(SESSIONS);
        let object = object(&mut rng, &mut ids, which, &created);
        created.push(object.id);
        objects.push(object);
    }
    Scene { id, objects }
}

impl Scene {
    /// The checksum every right reading of this scene gives.
    pub fn checksum(&self) -> Checksum {
        let mut sum = Checksum::default();
        let id = |sum: &mut Checksum| sum.text_of_length(ID_TEXT_LENGTH);
        sum.text(FORMAT);
        id(&mut sum);
        for o in &self.objects {
            sum.objects += 1;
            id(&mut sum);
            sum.text(&o.name);
            if o.parent.is_some() {
                id(&mut sum);
            }
            sum.text(&o.order);
            sum.blocks += 1;
            o.position.iter().for_each(|&v| sum.f64(v));
            o.rotation.iter().chain(&o.scale).for_each(|&v| sum.f32(v));
            if let Some(m) = &o.mesh {
                sum.blocks += 1;
                id(&mut sum);
                m.materials.iter().for_each(|_| id(&mut sum));
            }
            if let Some(b) = &o.body {
                sum.blocks += 1;
                sum.f32(b.mass);
                sum.f32(b.friction);
                sum.u32(b.flags);
                sum.text(b.kind);
            }
            if let Some(h) = &o.health {
                sum.blocks += 1;
                sum.f32(h.points);
                sum.i32(h.lives);
            }
            if let Some(keys) = &o.curve {
                sum.blocks += 1;
                for &(t, v) in keys {
                    sum.f32(t);
                    sum.f32(v);
                }
            }
        }
        sum
    }

    /// The indices of the objects sorted by identifier: the canonical order (design §3.4).
    pub fn by_id(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.objects.len()).collect();
        order.sort_by_key(|&i| self.objects[i].id);
        order
    }
}

/// The children of each object and the roots, siblings sorted by (order key, identifier).
pub struct Tree {
    pub roots: Vec<usize>,
    pub children: HashMap<Id, Vec<usize>>,
}

impl Tree {
    pub fn of(scene: &Scene) -> Self {
        let mut roots = Vec::new();
        let mut children: HashMap<Id, Vec<usize>> = HashMap::new();
        for (i, o) in scene.objects.iter().enumerate() {
            match o.parent {
                Some(p) => children.entry(p).or_default().push(i),
                None => roots.push(i),
            }
        }
        let by_key = |a: &usize, b: &usize| {
            let (a, b) = (&scene.objects[*a], &scene.objects[*b]);
            (a.order.as_str(), a.id).cmp(&(b.order.as_str(), b.id))
        };
        roots.sort_by(by_key);
        for list in children.values_mut() {
            list.sort_by(by_key);
        }
        Tree { roots, children }
    }

    /// Parent before children, siblings by order key: depth first.
    pub fn hierarchy_order(&self, scene: &Scene) -> Vec<usize> {
        let mut out = Vec::with_capacity(scene.objects.len());
        let mut stack: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(i) = stack.pop() {
            out.push(i);
            if let Some(list) = self.children.get(&scene.objects[i].id) {
                stack.extend(list.iter().rev());
            }
        }
        out
    }
}

/// A key strictly between `low` and `high` on [`ORDER_ALPHABET`] (`""` below everything, `None`
/// above everything); `low` again when there is none (siblings then tie, and the identifier
/// orders them).
pub fn key_between(low: &str, high: Option<&str>) -> String {
    let rank = |c: &u8| ORDER_ALPHABET.iter().position(|a| a == c).unwrap_or(0);
    let top = ORDER_ALPHABET.len();
    let (a, b) = (low.as_bytes(), high.map(str::as_bytes));
    let mut out = Vec::new();
    // Digit by digit: `low`'s digit (0 past its end) and `high`'s (the top once the key is
    // already below `high`); a digit strictly between them ends the key.
    let mut below_high = b.is_none();
    for i in 0..(a.len().max(b.map_or(0, <[u8]>::len)) + 2) {
        let lo = a.get(i).map_or(0, rank);
        let hi = if below_high {
            top
        } else {
            b.and_then(|b| b.get(i)).map_or(0, rank)
        };
        if hi > lo + 1 {
            out.push(ORDER_ALPHABET[(lo + hi) / 2]);
            break;
        }
        out.push(ORDER_ALPHABET[lo]);
        if hi > lo {
            below_high = true;
        }
    }
    let key = String::from_utf8(out).unwrap_or_default();
    if key.as_str() > low && high.is_none_or(|h| key.as_str() < h) {
        key
    } else {
        low.to_owned()
    }
}

/// How siblings are ordered in a file: a key per child (the design's form) or a list of the
/// children in the parent (Q-SC5 (d) and (e)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Siblings {
    Key,
    List,
}

fn quoted(out: &mut String, text: &str) {
    out.push('"');
    out.push_str(text);
    out.push('"');
}

fn quoted_id(out: &mut String, id: &Id) {
    out.push('"');
    id.write(out);
    out.push('"');
}

/// The quoted identifiers of `ids`, `separator` between two.
fn quoted_ids(out: &mut String, ids: &[Id], separator: &str) {
    for (k, id) in ids.iter().enumerate() {
        if k > 0 {
            out.push_str(separator);
        }
        quoted_id(out, id);
    }
}

/// A TOML list of `values`, each written by `write`, and the line end.
fn toml_list<T: Copy>(out: &mut String, values: &[T], mut write: impl FnMut(&mut String, T)) {
    out.push('[');
    for (k, &v) in values.iter().enumerate() {
        if k > 0 {
            out.push_str(", ");
        }
        write(out, v);
    }
    out.push_str("]\n");
}

fn id_lines(out: &mut String, key: &str, ids: &[usize], scene: &Scene) {
    if ids.is_empty() {
        return;
    }
    out.push_str(key);
    out.push_str(" = [\n");
    for &i in ids {
        out.push_str("  ");
        quoted_id(out, &scene.objects[i].id);
        out.push_str(",\n");
    }
    out.push_str("]\n");
}

/// The scene in the canonical TOML form of the design (§3.4), objects in `order`; with
/// [`Siblings::List`], `tree` gives the children lists and no order key is written.
pub fn write_toml(
    scene: &Scene,
    order: &[usize],
    tree: Option<&Tree>,
    floats: &mut dyn FloatText,
    out: &mut String,
) {
    out.push_str("format = ");
    quoted(out, FORMAT);
    out.push_str("\nid = ");
    quoted_id(out, &scene.id);
    out.push('\n');
    if let Some(tree) = tree {
        id_lines(out, "roots", &tree.roots, scene);
    }
    for &i in order {
        let o = &scene.objects[i];
        out.push('\n');
        if let Some(comment) = &o.comment {
            out.push_str("# ");
            out.push_str(comment);
            out.push('\n');
        }
        out.push_str("[[object]]\nid = ");
        quoted_id(out, &o.id);
        out.push_str("\nname = ");
        quoted(out, &o.name);
        out.push('\n');
        if let Some(parent) = &o.parent {
            out.push_str("parent = ");
            quoted_id(out, parent);
            out.push('\n');
        }
        match tree {
            None => {
                out.push_str("order = ");
                quoted(out, &o.order);
                out.push('\n');
            }
            Some(tree) => {
                if let Some(list) = tree.children.get(&o.id) {
                    id_lines(out, "children", list, scene);
                }
            }
        }
        if let Some(keys) = &o.curve {
            out.push_str("\n[object.\"");
            out.push_str(CURVE);
            out.push_str("\"]\nkeys = [\n");
            for &(t, v) in keys {
                out.push_str("  { t = ");
                floats.f32(out, t);
                out.push_str(", v = ");
                floats.f32(out, v);
                out.push_str(" },\n");
            }
            out.push_str("]\n");
        }
        if let Some(h) = &o.health {
            out.push_str("\n[object.\"");
            out.push_str(HEALTH);
            out.push_str("\"]\npoints = ");
            floats.f32(out, h.points);
            let _ = write!(out, "\nlives = {}\n", h.lives);
        }
        if let Some(b) = &o.body {
            out.push_str("\n[object.\"");
            out.push_str(BODY);
            out.push_str("\"]\nmass = ");
            floats.f32(out, b.mass);
            out.push_str("\nfriction = ");
            floats.f32(out, b.friction);
            let _ = write!(out, "\nflags = {}\nkind = ", b.flags);
            quoted(out, b.kind);
            out.push('\n');
        }
        if let Some(m) = &o.mesh {
            out.push_str("\n[object.\"");
            out.push_str(MESH);
            out.push_str("\"]\nasset = ");
            quoted_id(out, &m.asset);
            out.push_str("\nmaterials = [");
            quoted_ids(out, &m.materials, ", ");
            out.push_str("]\n");
        }
        out.push_str("\n[object.\"");
        out.push_str(PLACEMENT);
        out.push_str("\"]\nposition = ");
        toml_list(out, &o.position, |out, v| floats.f64(out, v));
        out.push_str("rotation = ");
        toml_list(out, &o.rotation, |out, v| floats.f32(out, v));
        out.push_str("scale = ");
        toml_list(out, &o.scale, |out, v| floats.f32(out, v));
    }
}

/// Floats as Rust's shortest form writes them (`{:?}`): always a decimal point or an exponent,
/// valid in JSON, RON and KDL for the finite values of the data set.
fn number_list<T: std::fmt::Debug>(out: &mut String, open: &str, values: &[T], close: &str) {
    out.push_str(open);
    for (k, v) in values.iter().enumerate() {
        if k > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "{v:?}");
    }
    out.push_str(close);
}

/// The scene in JSON Lines, objects in `order`: a head line, then one object per line. JSON has
/// no comments: the comments of the data set are not written (a loss of the form, said in
/// README.md).
pub fn write_jsonl(scene: &Scene, order: &[usize], out: &mut String) {
    out.push_str("{\"format\":");
    quoted(out, FORMAT);
    out.push_str(",\"id\":");
    quoted_id(out, &scene.id);
    out.push_str("}\n");
    for &i in order {
        let o = &scene.objects[i];
        out.push_str("{\"id\":");
        quoted_id(out, &o.id);
        out.push_str(",\"name\":");
        quoted(out, &o.name);
        if let Some(parent) = &o.parent {
            out.push_str(",\"parent\":");
            quoted_id(out, parent);
        }
        out.push_str(",\"order\":");
        quoted(out, &o.order);
        if let Some(keys) = &o.curve {
            let _ = write!(out, ",\"{CURVE}\":{{\"keys\":[");
            for (k, (t, v)) in keys.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{{\"t\":{t:?},\"v\":{v:?}}}");
            }
            out.push_str("]}");
        }
        if let Some(h) = &o.health {
            let _ = write!(
                out,
                ",\"{HEALTH}\":{{\"points\":{:?},\"lives\":{}}}",
                h.points, h.lives
            );
        }
        if let Some(b) = &o.body {
            let _ = write!(
                out,
                ",\"{BODY}\":{{\"mass\":{:?},\"friction\":{:?},\"flags\":{},\"kind\":\"{}\"}}",
                b.mass, b.friction, b.flags, b.kind
            );
        }
        if let Some(m) = &o.mesh {
            let _ = write!(out, ",\"{MESH}\":{{\"asset\":");
            quoted_id(out, &m.asset);
            out.push_str(",\"materials\":[");
            quoted_ids(out, &m.materials, ",");
            out.push_str("]}");
        }
        let _ = write!(out, ",\"{PLACEMENT}\":{{");
        number_list(out, "\"position\":[", &o.position, "]");
        number_list(out, ",\"rotation\":[", &o.rotation, "]");
        number_list(out, ",\"scale\":[", &o.scale, "]");
        out.push_str("}}\n");
    }
}

/// The RON names of the blocks: a RON identifier cannot hold `@` (README.md, « Formes »).
pub const RON_CURVE: &str = "anim_curve_v2";
pub const RON_HEALTH: &str = "game_health_v1";
pub const RON_BODY: &str = "physics_body_v1";
pub const RON_MESH: &str = "render_mesh_ref_v4";
pub const RON_PLACEMENT: &str = "spatial_placement_v1";

/// The scene in RON, objects in `order`: one structure, its objects in a list, one field per
/// line.
pub fn write_ron(scene: &Scene, order: &[usize], out: &mut String) {
    out.push_str("(\n  format: ");
    quoted(out, FORMAT);
    out.push_str(",\n  id: ");
    quoted_id(out, &scene.id);
    out.push_str(",\n  objects: [\n");
    for &i in order {
        let o = &scene.objects[i];
        if let Some(comment) = &o.comment {
            out.push_str("    // ");
            out.push_str(comment);
            out.push('\n');
        }
        out.push_str("    (\n      id: ");
        quoted_id(out, &o.id);
        out.push_str(",\n      name: ");
        quoted(out, &o.name);
        out.push_str(",\n");
        if let Some(parent) = &o.parent {
            out.push_str("      parent: Some(");
            quoted_id(out, parent);
            out.push_str("),\n");
        }
        out.push_str("      order: ");
        quoted(out, &o.order);
        out.push_str(",\n");
        if let Some(keys) = &o.curve {
            let _ = writeln!(out, "      {RON_CURVE}: Some((\n        keys: [");
            for (t, v) in keys {
                let _ = writeln!(out, "          (t: {t:?}, v: {v:?}),");
            }
            out.push_str("        ],\n      )),\n");
        }
        if let Some(h) = &o.health {
            let _ = writeln!(
                out,
                "      {RON_HEALTH}: Some((\n        points: {:?},\n        lives: {},\n      )),",
                h.points, h.lives
            );
        }
        if let Some(b) = &o.body {
            let _ = writeln!(
                out,
                "      {RON_BODY}: Some((\n        mass: {:?},\n        friction: {:?},\n        \
                 flags: {},\n        kind: \"{}\",\n      )),",
                b.mass, b.friction, b.flags, b.kind
            );
        }
        if let Some(m) = &o.mesh {
            let _ = write!(out, "      {RON_MESH}: Some((\n        asset: ");
            quoted_id(out, &m.asset);
            out.push_str(",\n        materials: [");
            quoted_ids(out, &m.materials, ", ");
            out.push_str("],\n      )),\n");
        }
        let _ = writeln!(out, "      {RON_PLACEMENT}: (");
        number_list(out, "        position: (", &o.position, "),\n");
        number_list(out, "        rotation: (", &o.rotation, "),\n");
        number_list(out, "        scale: (", &o.scale, "),\n");
        out.push_str("      ),\n    ),\n");
    }
    out.push_str("  ],\n)\n");
}

fn kdl_args<T: std::fmt::Debug>(out: &mut String, name: &str, values: &[T]) {
    out.push_str("    ");
    out.push_str(name);
    for v in values {
        let _ = write!(out, " {v:?}");
    }
    out.push('\n');
}

/// The scene in KDL 2, objects in `order`: an `object` node per object, its own fields as
/// properties, a child node per block.
pub fn write_kdl(scene: &Scene, order: &[usize], out: &mut String) {
    out.push_str("format ");
    quoted(out, FORMAT);
    out.push_str("\nid ");
    quoted_id(out, &scene.id);
    out.push('\n');
    for &i in order {
        let o = &scene.objects[i];
        if let Some(comment) = &o.comment {
            out.push_str("// ");
            out.push_str(comment);
            out.push('\n');
        }
        out.push_str("object id=");
        quoted_id(out, &o.id);
        out.push_str(" name=");
        quoted(out, &o.name);
        if let Some(parent) = &o.parent {
            out.push_str(" parent=");
            quoted_id(out, parent);
        }
        out.push_str(" order=");
        quoted(out, &o.order);
        out.push_str(" {\n");
        if let Some(keys) = &o.curve {
            let _ = writeln!(out, "  \"{CURVE}\" {{\n    keys {{");
            for (t, v) in keys {
                let _ = writeln!(out, "      key t={t:?} v={v:?}");
            }
            out.push_str("    }\n  }\n");
        }
        if let Some(h) = &o.health {
            let _ = writeln!(
                out,
                "  \"{HEALTH}\" {{\n    points {:?}\n    lives {}\n  }}",
                h.points, h.lives
            );
        }
        if let Some(b) = &o.body {
            let _ = writeln!(
                out,
                "  \"{BODY}\" {{\n    mass {:?}\n    friction {:?}\n    flags {}\n    kind \"{}\"\n  }}",
                b.mass, b.friction, b.flags, b.kind
            );
        }
        if let Some(m) = &o.mesh {
            let _ = write!(out, "  \"{MESH}\" {{\n    asset ");
            quoted_id(out, &m.asset);
            out.push_str("\n    materials");
            for id in &m.materials {
                out.push(' ');
                quoted_id(out, id);
            }
            out.push_str("\n  }\n");
        }
        let _ = writeln!(out, "  \"{PLACEMENT}\" {{");
        kdl_args(out, "position", &o.position);
        kdl_args(out, "rotation", &o.rotation);
        kdl_args(out, "scale", &o.scale);
        out.push_str("  }\n}\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_between_are_between() {
        let cases: [(&str, Option<&str>); 6] = [
            ("", None),
            ("a", None),
            ("az", Some("b")),
            ("", Some("1")),
            ("a0V", Some("a0W")),
            ("zz", None),
        ];
        for (low, high) in cases {
            let key = key_between(low, high);
            assert!(key.as_str() > low, "{low:?} {high:?} -> {key}");
            assert!(
                high.is_none_or(|h| key.as_str() < h),
                "{low:?} {high:?} -> {key}"
            );
        }
        // No key fits between "a" and "a0": the low key again.
        assert_eq!(key_between("a", Some("a0")), "a");
    }

    #[test]
    fn the_scene_is_the_same_for_a_seed() {
        let a = generate(500, 7);
        let b = generate(500, 7);
        assert_eq!(a.checksum(), b.checksum());
        assert_ne!(a.checksum(), generate(500, 8).checksum());
        assert_eq!(a.checksum().objects, 500);
        let roots = a.objects.iter().filter(|o| o.parent.is_none()).count();
        assert!(roots >= 1);
        let tree = Tree::of(&a);
        assert_eq!(tree.hierarchy_order(&a).len(), 500);
    }
}
