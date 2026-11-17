//! What every reader hands its values to: a typed scalar, the hash of its key path, and its
//! position when the reader has one. The same receiver for every candidate, behind `&mut dyn`.

/// A scalar as the format typed it: nothing is converted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scalar<'a> {
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text.
    Text(&'a str),
}

impl Scalar<'_> {
    /// The kind of the value, as a word.
    pub fn kind(&self) -> &'static str {
        match self {
            Scalar::Int(_) => "integer",
            Scalar::Float(_) => "float",
            Scalar::Bool(_) => "boolean",
            Scalar::Text(_) => "text",
        }
    }
}

/// A position in a text, both counted from 1; the column in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// The line.
    pub line: usize,
    /// The column, in bytes.
    pub column: usize,
}

/// The receiver of the values: the trial reader of the bench, in the shape of an event reader
/// (one call per value, with its path and its position).
pub trait Sink {
    /// One value, its key path hashed by [`extend`] from [`ROOT`].
    fn value(&mut self, path: u64, value: Scalar<'_>, at: Option<Position>);
}

/// The hash of the empty key path.
pub const ROOT: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
/// The separator between two segments of a path, outside UTF-8.
const SEGMENT_SEPARATOR: u64 = 0xff;
/// The weight of a line in the sum of the positions.
const LINE_WEIGHT: u64 = 1_000_003;

/// The hash of `path` followed by `segment` (FNV-1a, a separator before each segment).
pub fn extend(path: u64, segment: &str) -> u64 {
    let mut h = (path ^ SEGMENT_SEPARATOR).wrapping_mul(FNV_PRIME);
    for b in segment.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    h
}

/// The step of SplitMix64.
pub const SPLITMIX_GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// The finaliser of SplitMix64.
pub fn finalise(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The finaliser of SplitMix64 over two words.
fn mix(a: u64, b: u64) -> u64 {
    finalise(a.wrapping_mul(SPLITMIX_GAMMA) ^ b)
}

/// The hash of one value at one path: its kind and its bits, never a conversion.
pub fn entry_hash(path: u64, value: Scalar<'_>) -> u64 {
    let of_value = match value {
        Scalar::Int(i) => mix(1, i as u64),
        Scalar::Float(f) => mix(2, f.to_bits()),
        Scalar::Bool(b) => mix(3, u64::from(b)),
        Scalar::Text(s) => mix(4, extend(ROOT, s)),
    };
    mix(path, of_value)
}

/// What a reading gave: the count of values, the sum of their hashes, and the sum of their
/// positions. Sums, so that the order of the values does not count: the serde witnesses read
/// into sorted maps, the tree readers keep the order of the file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Values received.
    pub values: u64,
    /// Sum of their hashes.
    pub sum: u64,
    /// Values received with a position.
    pub positioned: u64,
    /// Sum of `line * LINE_WEIGHT + column` over them.
    pub positions: u64,
}

impl Tally {
    /// Adds a position to the sums.
    fn add_position(&mut self, at: Position) {
        self.positioned += 1;
        self.positions = self
            .positions
            .wrapping_add((at.line as u64).wrapping_mul(LINE_WEIGHT))
            .wrapping_add(at.column as u64);
    }

    /// The same values, positions left out: what a reader without positions gives.
    pub fn without_positions(self) -> Tally {
        Tally {
            positioned: 0,
            positions: 0,
            ..self
        }
    }
}

impl Sink for Tally {
    fn value(&mut self, path: u64, value: Scalar<'_>, at: Option<Position>) {
        self.values += 1;
        self.sum = self.sum.wrapping_add(entry_hash(path, value));
        if let Some(at) = at {
            self.add_position(at);
        }
    }
}

/// The starts of the lines of a text, to turn a byte offset into a line and a column.
pub struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    /// The lines of `text`.
    pub fn new(text: &str) -> Lines {
        // The line ends counted first, so that the table is reserved once, to its exact
        // length (the compiler counts many bytes at a time); `match_indices` on a char then
        // finds them with `memchr`. A `\n` byte is always a line end in UTF-8.
        let ends = text.bytes().filter(|&b| b == b'\n').count();
        let mut starts = Vec::with_capacity(ends + 1);
        starts.push(0);
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Lines { starts }
    }

    /// The position of byte `offset`.
    pub fn at(&self, offset: usize) -> Position {
        let line = self.starts.partition_point(|&s| s <= offset);
        let start = self.starts[line.saturating_sub(1)];
        Position {
            line,
            column: offset - start + 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_become_lines_and_columns() {
        let lines = Lines::new("ab\ncde\n\nf");
        assert_eq!(lines.at(0), Position { line: 1, column: 1 });
        assert_eq!(lines.at(1), Position { line: 1, column: 2 });
        assert_eq!(lines.at(3), Position { line: 2, column: 1 });
        assert_eq!(lines.at(5), Position { line: 2, column: 3 });
        assert_eq!(lines.at(7), Position { line: 3, column: 1 });
        assert_eq!(lines.at(8), Position { line: 4, column: 1 });
    }

    #[test]
    fn the_kind_counts_in_the_hash() {
        let p = extend(ROOT, "k");
        assert_ne!(
            entry_hash(p, Scalar::Int(1)),
            entry_hash(p, Scalar::Float(1.0))
        );
        assert_ne!(
            entry_hash(p, Scalar::Text("1")),
            entry_hash(p, Scalar::Int(1))
        );
        assert_ne!(extend(extend(ROOT, "a"), "b"), extend(ROOT, "a.b"));
    }

    #[test]
    fn the_order_of_values_does_not_count() {
        let (a, b) = (extend(ROOT, "a"), extend(ROOT, "b"));
        let mut one = Tally::default();
        one.value(a, Scalar::Int(1), None);
        one.value(b, Scalar::Bool(true), None);
        let mut two = Tally::default();
        two.value(b, Scalar::Bool(true), None);
        two.value(a, Scalar::Int(1), None);
        assert_eq!(one, two);
    }
}
