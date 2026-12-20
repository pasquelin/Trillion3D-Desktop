//! The reader against a plain model of its rule of refusal, on every combination of lists,
//! arrays and optional values up to three deep, of time codes and of names, and of tuples and
//! enumerations among them, a wrong item at any place: a refused item leaves its list, refuses
//! its array whole, a refused field of a tuple stays as it was, and so does a value refused
//! whole, a tuple of another count or an enumeration of more than one key among them. The model
//! reads a whole document at once, its format known: what the reader, which meets the format
//! last, must come to. A document cut anywhere, or closed wrongly there, leaves the value whole.

use core::any::TypeId;
use t3dd_base::{Timecode, TimecodeFormat};
use t3dd_collections::{NameId, intern, name_max_bytes, name_text};
use t3dd_reflect::{
    FieldDesc, LengthRange, Reflect, ReflectError, Reflected, TimecodeFormatSource, TypeDesc,
    TypeKind, ValueEvent as E, ValueKind, ValueVisitor, VariantDesc, boxed_default, copy_value,
    value_as, visit_composite,
};

use crate::Outcome;
use crate::frames::ntsc;
use crate::reader::{path, read_into};
use crate::refusals::{NTSC_EVENTS, one_field};
use crate::types::{FILM, TimecodePair};

/// The length of a bounded value.
const LENGTH: LengthRange = LengthRange { min: 2, max: 3 };
/// The documents read into each type.
const DOCUMENTS: u32 = 300;

/// A value `T`, of time codes in the format beside it (`CODES`) or not, its length bounded
/// (`BOUNDED`) or not.
struct Held<T, const CODES: bool, const BOUNDED: bool> {
    format: TimecodeFormat,
    value: T,
}

impl<T: Reflected, const CODES: bool, const BOUNDED: bool> Held<T, CODES, BOUNDED> {
    const FIELDS: &'static [FieldDesc] = &[
        FieldDesc::of::<TimecodeFormat>("format"),
        Self::value_field(),
    ];

    const fn value_field() -> FieldDesc {
        let mut field = FieldDesc::of::<T>("value");
        if CODES {
            field = field.with_value_kind(ValueKind::Timecode {
                format: TimecodeFormatSource::Field("format"),
            });
        }
        if BOUNDED {
            field = field.with_length(LENGTH.min, LENGTH.max);
        }
        field
    }
}

impl<T: Reflected, const CODES: bool, const BOUNDED: bool> Default for Held<T, CODES, BOUNDED> {
    fn default() -> Self {
        let Some(value) = T::starting() else {
            panic!("{} starts at a value", T::TYPE_DESC.stable_name);
        };
        Self {
            format: FILM,
            value,
        }
    }
}

impl<T: Reflected, const CODES: bool, const BOUNDED: bool> Reflected for Held<T, CODES, BOUNDED> {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::structure(
        TypeId::of::<Self>(),
        "test.held",
        1,
        Self::FIELDS,
        Some(boxed_default::<Self>),
    );
}

impl<T: Reflected, const CODES: bool, const BOUNDED: bool> Reflect for Held<T, CODES, BOUNDED> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.format),
            1 => Some(&self.value),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.format),
            1 => Some(&mut self.value),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// A tuple of two `T`.
#[derive(Default)]
struct Two<T>(T, T);

impl<T: Reflected + Default> Two<T> {
    const FIELDS: &'static [FieldDesc] = &[FieldDesc::of::<T>("0"), FieldDesc::of::<T>("1")];
}

impl<T: Reflected + Default> Reflected for Two<T> {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::tuple(
        TypeId::of::<Self>(),
        "test.two",
        1,
        Self::FIELDS,
        Some(boxed_default::<Self>),
    );
}

impl<T: Reflected + Default> Reflect for Two<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match index {
            0 => Some(&self.0),
            1 => Some(&self.1),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match index {
            0 => Some(&mut self.0),
            1 => Some(&mut self.1),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }
}

/// An enumeration of a variant without data, one of a `T` and one of a tuple of two.
#[derive(Default)]
enum Pick<T> {
    #[default]
    Nothing,
    One(T),
    Both(T, T),
}

impl<T: Reflected + Default> Pick<T> {
    const VARIANTS: &'static [VariantDesc] = &[
        VariantDesc::unit("nothing"),
        VariantDesc::with_ranked("one", &[FieldDesc::of::<T>("0")]),
        VariantDesc::with_ranked("both", Two::<T>::FIELDS),
    ];
}

impl<T: Reflected + Default> Reflected for Pick<T> {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        TypeId::of::<Self>(),
        "test.pick",
        1,
        Self::VARIANTS,
        Some(boxed_default::<Self>),
    );

    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl<T: Reflected + Default> Reflect for Pick<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::One(value) | Self::Both(value, _), 0) | (Self::Both(_, value), 1) => Some(value),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::One(value) | Self::Both(value, _), 0) | (Self::Both(_, value), 1) => Some(value),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        copy_value(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Nothing => 0,
            Self::One(_) => 1,
            Self::Both(..) => 2,
        })
    }

    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        if self.variant_rank() == Some(rank) {
            return Ok(());
        }
        *self = match rank {
            0 => Self::Nothing,
            1 => Self::One(T::default()),
            2 => Self::Both(T::default(), T::default()),
            _ => return Err(ReflectError::NoSuchField),
        };
        Ok(())
    }
}

/// A document, and the value read from one: a leaf is its text.
#[derive(Clone, Debug, PartialEq)]
enum Tree {
    Null,
    Number,
    Text(&'static str),
    List(Vec<Tree>),
    Table(Vec<(&'static str, Tree)>),
}

/// Time codes, whole, past a dropped image or malformed: no two formats admit the same.
const TEXTS: [&str; 5] = [
    "00:01:00;02",
    "00:01:00:00",
    "00:01:00:02",
    "00:01:00;00",
    "late",
];

/// The time code of a text of `TEXTS` as a value tells it, without its separator, and
/// whether each format takes the text: 24 images per second, then the drop-frame NTSC.
fn code_of(text: &str) -> Option<(&'static str, [bool; 2])> {
    match text {
        "00:01:00;02" => Some(("two", [false, true])),
        "00:01:00:00" => Some(("zero", [true, false])),
        "00:01:00:02" => Some(("two", [true, false])),
        "00:01:00;00" => Some(("zero", [false, false])),
        _ => None,
    }
}

/// Whether every time code of `value` names an image of the drop-frame NTSC.
fn all_in_ntsc(value: &Tree) -> bool {
    match value {
        Tree::List(items) => items.iter().all(all_in_ntsc),
        value => *value != Tree::Text("zero"),
    }
}

/// How the model reads: the leaves are time codes in the format of this rank, or names.
#[derive(Clone, Copy)]
struct Model {
    codes: bool,
    format: usize,
}

impl Model {
    /// The value `document` gives a value of `desc` that is `before`, or a fresh one without;
    /// `None` when it is refused. Its time codes are all taken as of the format when `early`,
    /// as before it is known.
    fn read(
        self,
        desc: &TypeDesc,
        document: &Tree,
        before: Option<&Tree>,
        early: bool,
    ) -> Option<Tree> {
        // What the field or the item `rank` is before.
        let inside = |rank: usize| match before {
            Some(Tree::List(items)) => items.get(rank),
            _ => None,
        };
        match desc.kind {
            TypeKind::Tuple => return self.read_tuple(desc.fields, document, before, early),
            TypeKind::Enum => {
                return match document {
                    Tree::Text("nothing") => Some(Tree::Text("nothing")),
                    Tree::Table(entries) => {
                        let [(key, given)] = &entries[..] else {
                            return None;
                        };
                        let fields = desc.variants.get(desc.variant_rank(key)?)?.fields;
                        // The fields of the variant there before, another one starts anew.
                        let before = match before {
                            Some(Tree::Table(entries)) => entries
                                .iter()
                                .find(|(there, _)| there == key)
                                .map(|(_, value)| value),
                            _ => None,
                        };
                        let value = match fields {
                            [] => None,
                            [field] => self.read(field.type_desc(), given, before, early),
                            fields => self.read_tuple(fields, given, before, early),
                        };
                        value.map(|value| Tree::Table(vec![(*key, value)]))
                    }
                    _ => None,
                };
            }
            TypeKind::Struct | TypeKind::Opaque => {}
        }
        match (desc.value_kind, document, desc.item()) {
            (ValueKind::Optional, Tree::Null, _) => Some(Tree::Null),
            // A full optional value reads as a list of its one value.
            (ValueKind::Optional, _, Some(item)) => self
                .read(item.type_desc(), document, inside(0), early)
                .map(|value| Tree::List(vec![value])),
            (ValueKind::List { fixed }, Tree::List(items), Some(item)) => {
                let read: Vec<Tree> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(rank, given)| {
                        // An item of a list that grows is made anew.
                        let before = inside(rank).filter(|_| fixed.is_some());
                        self.read(item.type_desc(), given, before, early)
                    })
                    .collect();
                let whole = fixed.is_none_or(|count| {
                    read.len() == items.len() && u32::try_from(items.len()) == Ok(count)
                });
                whole.then_some(Tree::List(read))
            }
            (ValueKind::Timecode { .. }, Tree::Text(text), _) if self.codes => code_of(text)
                .filter(|(_, fits)| early || fits[self.format])
                .map(|(code, _)| Tree::Text(code)),
            (ValueKind::Name, Tree::Text(text), _) => Some(Tree::Text(text)),
            _ => None,
        }
    }

    /// The tuple of `fields` that `document` gives: as many as the fields, or refused whole; a
    /// field refused stays as it was.
    fn read_tuple(
        self,
        fields: &[FieldDesc],
        document: &Tree,
        before: Option<&Tree>,
        early: bool,
    ) -> Option<Tree> {
        let Tree::List(items) = document else {
            return None;
        };
        if items.len() != fields.len() {
            return None;
        }
        let read = fields
            .iter()
            .zip(items)
            .enumerate()
            .map(|(rank, (field, given))| {
                let before = match before {
                    Some(Tree::List(items)) => items.get(rank),
                    _ => None,
                };
                let desc = field.type_desc();
                self.read(desc, given, before, early)
                    .unwrap_or_else(|| before.map_or_else(|| start_of(desc), Tree::clone))
            });
        Some(Tree::List(read.collect()))
    }

    /// Whether a list that grows, bounded and inside optional values at most, takes
    /// `document`: an item past its most refuses it, whatever it is; those taken before their
    /// format is known count, and those left after it are enough. A name alone has a length too,
    /// that of its text, and every text of `TEXTS` is too long.
    fn length_holds(self, desc: &TypeDesc, document: &Tree) -> bool {
        match (desc.value_kind, document, desc.item()) {
            (ValueKind::Optional, Tree::List(_), Some(item)) => {
                self.length_holds(item.type_desc(), document)
            }
            (ValueKind::List { fixed: None }, Tree::List(items), Some(item)) => {
                let taken = |given: &&Tree, early| self.read(item.type_desc(), given, None, early);
                let mut count = 0;
                for given in items {
                    if count == LENGTH.max {
                        return false;
                    }
                    count += u32::from(taken(&given, true).is_some());
                }
                let left = items.iter().filter(|given| taken(given, false).is_some());
                left.count() >= LENGTH.min as usize
            }
            (ValueKind::Name, Tree::Text(_), _) => false,
            (ValueKind::Optional, Tree::Text(_), Some(item)) => {
                self.length_holds(item.type_desc(), document)
            }
            _ => true,
        }
    }

    /// What `before`, of `desc`, becomes.
    fn after(self, desc: &TypeDesc, bounded: bool, document: &Tree, before: &Tree) -> Tree {
        self.read(desc, document, Some(before), false)
            .filter(|_| !bounded || self.length_holds(desc, document))
            .unwrap_or_else(|| before.clone())
    }
}

/// The starting value of `desc`.
fn start_of(desc: &TypeDesc) -> Tree {
    let Some(make) = desc.default_value else {
        panic!("{} starts at a value", desc.stable_name);
    };
    tree_of(&*make())
}

/// The value the reflection holds.
fn tree_of(value: &dyn Reflect) -> Tree {
    let desc = value.type_desc();
    let fields = |count: usize| {
        let fields = (0..count).filter_map(|rank| value.field(rank));
        Tree::List(fields.map(tree_of).collect())
    };
    if matches!(desc.kind, TypeKind::Tuple) {
        return fields(desc.fields.len());
    }
    if let Some(variant) = value
        .variant_rank()
        .and_then(|rank| desc.variants.get(rank))
    {
        return match (variant.fields.len(), value.field(0)) {
            (1, Some(field)) => Tree::Table(vec![(variant.name, tree_of(field))]),
            (0, _) => Tree::Text(variant.name),
            (count, _) => Tree::Table(vec![(variant.name, fields(count))]),
        };
    }
    match desc.value_kind {
        ValueKind::Optional if value.item_count() == 0 => Tree::Null,
        ValueKind::Optional | ValueKind::List { .. } => Tree::List(
            (0..value.item_count())
                .filter_map(|rank| value.field(rank))
                .map(tree_of)
                .collect(),
        ),
        _ => {
            if let Some(name) = value_as::<NameId>(value) {
                let text = name_text(*name);
                return Tree::Text(
                    TEXTS
                        .into_iter()
                        .find(|known| *known == &*text)
                        .unwrap_or("another name"),
                );
            }
            match value_as::<Timecode>(value).map(|code| (code.minutes, code.frames)) {
                Some((1, 2)) => Tree::Text("two"),
                Some((1, 0)) => Tree::Text("zero"),
                // The starting value of an array.
                _ => Tree::Text("start"),
            }
        }
    }
}

/// Draws the same documents at each run.
struct Draw(u64);

impl Draw {
    /// A number below `count`.
    fn below(&mut self, count: u64) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % count
    }

    fn text(&mut self) -> Tree {
        let rank = usize::try_from(self.below(8)).unwrap_or_default();
        // The first, which the new format takes, the most often.
        Tree::Text(TEXTS.get(rank).copied().unwrap_or(TEXTS[0]))
    }

    /// A list for `fields`, one short or one too many now and then.
    fn ranked(&mut self, fields: &[FieldDesc]) -> Tree {
        let count = match self.below(6) {
            0 => fields.len() - 1,
            1 => fields.len() + 1,
            _ => fields.len(),
        };
        let last = fields.len() - 1;
        Tree::List(
            (0..count)
                .map(|rank| self.document(fields[rank.min(last)].type_desc()))
                .collect(),
        )
    }

    /// A document for `desc`, wrong now and then at any place.
    fn document(&mut self, desc: &TypeDesc) -> Tree {
        match self.below(24) {
            0 => return Tree::Null,
            1 => return Tree::Number,
            2 => return self.text(),
            3 => return Tree::List(vec![self.text()]),
            _ => {}
        }
        match desc.kind {
            TypeKind::Tuple => return self.ranked(desc.fields),
            TypeKind::Enum => {
                if self.below(5) == 0 {
                    return Tree::Text("nothing");
                }
                // One key, or none, or one too many, now and then, before or after.
                let count = match self.below(8) {
                    0 => 0,
                    1 | 2 => 2,
                    _ => 1,
                };
                return Tree::Table(
                    (0..count)
                        .map(|_| match self.below(9) {
                            0 => ("other", self.text()),
                            1 => ("nothing", self.text()),
                            2..5 => ("one", self.document(desc.variants[1].fields[0].type_desc())),
                            _ => ("both", self.ranked(desc.variants[2].fields)),
                        })
                        .collect(),
                );
            }
            TypeKind::Struct | TypeKind::Opaque => {}
        }
        match (desc.value_kind, desc.item()) {
            (ValueKind::Optional, Some(item)) => self.document(item.type_desc()),
            (ValueKind::List { fixed }, Some(item)) => {
                let count = match fixed {
                    Some(count) if self.below(12) > 0 => u64::from(count),
                    _ => self.below(5),
                };
                Tree::List(
                    (0..count)
                        .map(|_| self.document(item.type_desc()))
                        .collect(),
                )
            }
            _ => self.text(),
        }
    }
}

fn push_events(document: &Tree, events: &mut Vec<E<'static>>) {
    match document {
        Tree::Null => events.push(E::Null),
        Tree::Number => events.push(E::Int(5)),
        Tree::Text(text) => events.push(E::Text(text)),
        Tree::List(items) => {
            events.push(E::ListStart);
            for item in items {
                push_events(item, events);
            }
            events.push(E::ListEnd);
        }
        Tree::Table(entries) => {
            events.push(E::TableStart);
            for (key, value) in entries {
                events.push(E::Key(key));
                push_events(value, events);
            }
            events.push(E::TableEnd);
        }
    }
}

/// Reads documents drawn into a `T`, in the two orders of the format and the value, then
/// without a format, and compares each with the model.
fn check<T: Reflected, const CODES: bool, const BOUNDED: bool>(draw: &mut Draw) -> Outcome {
    let desc = T::TYPE_DESC;
    let ntsc = ntsc()?;
    for round in 0..DOCUMENTS {
        let mut held = Held::<T, CODES, BOUNDED>::default();
        // The value there before: what a first document gave, in the first format.
        let mut first = vec![E::TableStart, E::Key("value")];
        push_events(&draw.document(desc), &mut first);
        first.push(E::TableEnd);
        read_into(&mut held, &first);
        let before = tree_of(&held.value);

        let document = draw.document(desc);
        let mut value = vec![E::Key("value")];
        push_events(&document, &mut value);
        let mut format = vec![E::Key("format")];
        format.extend_from_slice(&NTSC_EVENTS);
        let parts = match round % 3 {
            0 => [&value[..], &format],
            1 => [&format[..], &value],
            _ => [&value[..], &[]],
        };
        let events = [&[E::TableStart], parts[0], parts[1], &[E::TableEnd]].concat();
        let errors = read_into(&mut held, &events);

        let after = |format| {
            let model = Model {
                codes: CODES,
                format,
            };
            model.after(desc, BOUNDED, &document, &before)
        };
        // The new format is taken when every time code, as it will stand, is in it.
        let taken = round % 3 != 2 && (!CODES || all_in_ntsc(&after(1)));
        let expected = after(usize::from(taken));
        let context = || {
            format!(
                "{desc:?} (bounded: {BOUNDED}), {before:?} then {document:?}: {errors:?}",
                desc = desc.value_kind
            )
        };
        assert_eq!(tree_of(&held.value), expected, "{}", context());
        assert_eq!(held.format == ntsc, taken, "{}", context());
        if expected != before {
            continue;
        }
        // Kept as it was: refused, unless the document gives that value.
        let model = Model {
            codes: CODES,
            format: usize::from(taken),
        };
        let given = model.read(desc, &document, Some(&before), false);
        assert!(
            !errors.is_empty() || given.as_ref() == Some(&before),
            "{}",
            context()
        );
    }
    Ok(())
}

/// The three containers of a `T`, bounded or not.
fn around<T: Reflected + Default, const CODES: bool>(draw: &mut Draw) -> Outcome {
    check::<Option<T>, CODES, false>(draw)?;
    check::<Option<T>, CODES, true>(draw)?;
    check::<Vec<T>, CODES, false>(draw)?;
    check::<Vec<T>, CODES, true>(draw)?;
    check::<[T; 2], CODES, false>(draw)?;
    check::<[T; 2], CODES, true>(draw)
}

/// Two containers around a `T`.
fn twice_around<T: Reflected + Default, const CODES: bool>(draw: &mut Draw) -> Outcome {
    around::<Option<T>, CODES>(draw)?;
    around::<Vec<T>, CODES>(draw)?;
    around::<[T; 2], CODES>(draw)
}

#[test]
fn time_codes_in_every_combination_read_as_the_model() -> Outcome {
    // A time code has no `Default`: `TimecodePair` is the array of them.
    let mut draw = Draw(1);
    check::<Option<Timecode>, true, true>(&mut draw)?;
    check::<Vec<Timecode>, true, false>(&mut draw)?;
    check::<Vec<Timecode>, true, true>(&mut draw)?;
    check::<TimecodePair, true, true>(&mut draw)?;
    around::<Option<Timecode>, true>(&mut draw)?;
    around::<Vec<Timecode>, true>(&mut draw)?;
    around::<TimecodePair, true>(&mut draw)?;
    twice_around::<Option<Timecode>, true>(&mut draw)?;
    twice_around::<Vec<Timecode>, true>(&mut draw)?;
    twice_around::<TimecodePair, true>(&mut draw)
}

#[test]
fn names_in_every_combination_read_as_the_model() -> Outcome {
    // A name has no starting value: an array of them is made of optional ones.
    let mut draw = Draw(2);
    check::<Vec<NameId>, false, true>(&mut draw)?;
    around::<Option<NameId>, false>(&mut draw)?;
    around::<Vec<NameId>, false>(&mut draw)?;
    twice_around::<Option<NameId>, false>(&mut draw)?;
    twice_around::<Vec<NameId>, false>(&mut draw)
}

#[test]
fn tuples_in_every_combination_read_as_the_model() -> Outcome {
    type Names = Two<Option<NameId>>;
    let mut draw = Draw(3);
    check::<Names, false, false>(&mut draw)?;
    check::<Two<Names>, false, false>(&mut draw)?;
    around::<Names, false>(&mut draw)?;
    twice_around::<Names, false>(&mut draw)?;
    // Containers and tuples in a tuple.
    check::<Two<Vec<Names>>, false, false>(&mut draw)?;
    check::<Two<Option<Names>>, false, false>(&mut draw)?;
    check::<Two<[Names; 2]>, false, false>(&mut draw)?;
    twice_around::<Two<Names>, false>(&mut draw)
}

#[test]
fn enumerations_in_every_combination_read_as_the_model() -> Outcome {
    type Names = Pick<Option<NameId>>;
    let mut draw = Draw(4);
    check::<Names, false, false>(&mut draw)?;
    around::<Names, false>(&mut draw)?;
    twice_around::<Names, false>(&mut draw)?;
    // An enumeration in an enumeration or a tuple, and containers in one.
    twice_around::<Pick<Names>, false>(&mut draw)?;
    check::<Two<Names>, false, false>(&mut draw)?;
    check::<Pick<Two<Names>>, false, false>(&mut draw)?;
    check::<Pick<Vec<Names>>, false, false>(&mut draw)?;
    check::<Pick<Option<Names>>, false, false>(&mut draw)?;
    check::<Pick<[Names; 2]>, false, false>(&mut draw)
}

/// Reads documents drawn into a `T`, a value refused whole when it is left open, each cut at
/// every place inside it: where the document stops, then where every table and list open is
/// closed as the other kind. The value stays as it was, and the field after it is read.
fn check_cut<T: Reflected>(draw: &mut Draw) -> Outcome {
    let desc = T::TYPE_DESC;
    let ntsc = ntsc()?;
    for _ in 0..DOCUMENTS {
        let mut held = Held::<T, false, false>::default();
        let mut first = Vec::new();
        push_events(&draw.document(desc), &mut first);
        read_into(&mut held, &one_field("value", &first));
        let before = tree_of(&held.value);

        let mut value = Vec::new();
        push_events(&draw.document(desc), &mut value);
        let mut events = vec![E::TableStart, E::Key("value")];
        // What closes wrongly each table and list open, the outermost first.
        let mut closers = Vec::new();
        for event in value {
            events.push(event);
            match event {
                E::TableStart => closers.push(E::ListEnd),
                E::ListStart => closers.push(E::TableEnd),
                event if event.closes() => {
                    closers.pop();
                }
                _ => {}
            }
            if closers.is_empty() {
                break;
            }
            held.format = FILM;
            let errors = read_into(&mut held, &events);
            assert!(!errors.is_empty(), "{events:?}");
            assert_eq!(tree_of(&held.value), before, "{events:?}: {errors:?}");

            let mut closed = events.clone();
            closed.extend(closers.iter().rev());
            closed.push(E::Key("format"));
            closed.extend_from_slice(&NTSC_EVENTS);
            closed.push(E::TableEnd);
            let errors = read_into(&mut held, &closed);
            assert!(!errors.is_empty(), "{closed:?}");
            assert_eq!(tree_of(&held.value), before, "{closed:?}: {errors:?}");
            assert!(held.format == ntsc, "{closed:?}: {errors:?}");
        }
    }
    Ok(())
}

#[test]
fn a_document_cut_or_closed_wrongly_anywhere_leaves_the_value_whole() -> Outcome {
    type Names = Two<Option<NameId>>;
    type Choice = Pick<Option<NameId>>;
    let mut draw = Draw(5);
    check_cut::<Two<Names>>(&mut draw)?;
    check_cut::<Two<Option<Choice>>>(&mut draw)?;
    check_cut::<Two<Vec<Choice>>>(&mut draw)?;
    check_cut::<Pick<Names>>(&mut draw)?;
    check_cut::<Pick<Choice>>(&mut draw)?;
    check_cut::<Pick<Vec<Names>>>(&mut draw)?;
    check_cut::<Pick<Option<[Names; 2]>>>(&mut draw)?;
    check_cut::<[Choice; 2]>(&mut draw)?;
    // An enumeration in a tuple in an array in an optional value.
    check_cut::<Pick<Option<[Two<Choice>; 2]>>>(&mut draw)
}

/// What reading `value` then the NTSC format leaves, with the errors.
fn read_codes<T: Reflected, const BOUNDED: bool>(
    value: &[E<'static>],
) -> (Tree, Vec<t3dd_reflect::ReadError>) {
    let mut held = Held::<T, true, BOUNDED>::default();
    let events = [
        &[E::TableStart, E::Key("value")],
        value,
        &[E::Key("format")],
        &NTSC_EVENTS,
        &[E::TableEnd],
    ]
    .concat();
    let errors = read_into(&mut held, &events);
    (tree_of(&held.value), errors)
}

#[test]
fn the_minimum_of_a_list_counts_the_items_already_there() {
    let (value, errors) = read_codes::<Vec<Option<Timecode>>, true>(&[
        E::ListStart,
        E::Null,
        E::Text("00:01:00;02"),
        E::ListEnd,
    ]);
    assert!(errors.is_empty(), "{errors:?}");
    let full = Tree::List(vec![Tree::Text("two")]);
    assert_eq!(value, Tree::List(vec![Tree::Null, full]));
}

#[test]
fn a_time_code_meets_its_format_at_any_depth() -> Outcome {
    let (value, errors) = read_codes::<Vec<Vec<Timecode>>, false>(&[
        E::ListStart,
        E::ListStart,
        E::Text("00:01:00;00"),
        E::Text("00:01:00;02"),
        E::ListEnd,
        E::ListEnd,
    ]);
    assert_eq!(
        errors
            .iter()
            .map(|error| (error.error, error.path))
            .collect::<Vec<_>>(),
        [(ReflectError::TextInvalid, path(&[1, 0, 0])?)]
    );
    assert_eq!(value, Tree::List(vec![Tree::List(vec![Tree::Text("two")])]));
    Ok(())
}

#[test]
fn a_refused_item_leaves_its_list() {
    let pair = |items: &[i64]| {
        let mut events = vec![E::ListStart];
        events.extend(items.iter().map(|&item| E::Int(item)));
        events.push(E::ListEnd);
        events
    };
    let list = |items: &[&[i64]]| {
        let mut events = vec![E::ListStart];
        events.extend(items.iter().flat_map(|items| pair(items)));
        events.push(E::ListEnd);
        events
    };
    let mut pairs: Vec<[u8; 2]> = Vec::new();
    let errors = read_into(&mut pairs, &list(&[&[1, 2], &[3, 300], &[5, 6]]));
    assert_eq!((errors.len(), &pairs[..]), (1, &[[1, 2], [5, 6]][..]));
    let errors = read_into(&mut pairs, &list(&[&[1]]));
    assert_eq!((errors.len(), pairs.len()), (1, 0));
    let mut optional: Vec<Option<[u8; 2]>> = Vec::new();
    let errors = read_into(&mut optional, &list(&[&[1, 300]]));
    assert_eq!((errors.len(), optional.len()), (1, 0));
}

#[test]
fn a_name_too_long_is_refused_as_its_item_is() -> Outcome {
    let known = intern("reflect_test_name_before")?;
    let long = "n".repeat(name_max_bytes() as usize + 1);
    let events = [E::ListStart, E::Text("late"), E::Text(&long), E::ListEnd];
    // The list would keep one name, below its minimum of two: it stays as it was.
    let before = vec![known; 3];
    let mut held = Held::<Vec<NameId>, false, true> {
        format: FILM,
        value: before.clone(),
    };
    let errors = read_into(&mut held, &one_field("value", &events));
    let refused: Vec<_> = errors.iter().map(|error| error.error).collect();
    assert_eq!(refused, [ReflectError::TooLong, ReflectError::TooShort]);
    assert_eq!(held.value, before);
    // Without a minimum, the other names stay; an array is refused whole.
    let mut names: Vec<NameId> = Vec::new();
    assert_eq!(read_into(&mut names, &events).len(), 1);
    assert_eq!(names.len(), 1);
    let mut pair: [Option<NameId>; 2] = [None, Some(known)];
    assert_eq!(read_into(&mut pair, &events).len(), 1);
    assert_eq!(pair, [None, Some(known)]);
    Ok(())
}
