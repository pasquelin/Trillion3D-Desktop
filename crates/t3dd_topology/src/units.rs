//! A set of logical processors, by the number the system gives each (its identifier for a
//! mask), or by the number a described topology gives it.

use core::fmt;

/// The bits of one word of the set.
const WORD_BITS: usize = u64::BITS as usize;

/// A set of logical processors ("units"), each named by a `u16`: the identifier the system
/// gives it where it has one (Linux, Windows: the number a mask uses), the number this
/// topology gives it elsewhere (macOS, where no number is meaningful: units are numbered in
/// the order of the levels). A bit per possible unit, grown as units are added; built off
/// the frame.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct UnitSet {
    words: Vec<u64>,
}

impl UnitSet {
    /// The empty set.
    pub const fn new() -> Self {
        Self { words: Vec::new() }
    }

    /// The set of `units`.
    pub fn of(units: impl IntoIterator<Item = u16>) -> Self {
        let mut set = Self::new();
        for unit in units {
            set.insert(unit);
        }
        set
    }

    /// The units `first`, `first + 1`, …, `first + count - 1`; held at `u16::MAX`.
    pub fn range(first: u16, count: u16) -> Self {
        let end = first.saturating_add(count);
        Self::of(first..end)
    }

    /// Adds `unit`.
    pub fn insert(&mut self, unit: u16) {
        let (word, bit) = place(unit);
        if self.words.len() <= word {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= bit;
    }

    /// Takes `unit` out.
    pub fn remove(&mut self, unit: u16) {
        let (word, bit) = place(unit);
        if let Some(bits) = self.words.get_mut(word) {
            *bits &= !bit;
        }
        self.trim();
    }

    /// Whether `unit` is in the set.
    pub fn contains(&self, unit: u16) -> bool {
        let (word, bit) = place(unit);
        self.words.get(word).is_some_and(|bits| bits & bit != 0)
    }

    /// How many units the set holds.
    pub fn len(&self) -> u32 {
        self.words.iter().map(|bits| bits.count_ones()).sum()
    }

    /// Whether the set holds no unit.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&bits| bits == 0)
    }

    /// The units, in increasing order.
    pub fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        self.words
            .iter()
            .enumerate()
            .flat_map(|(word, &bits)| BitsOf { word, bits })
    }

    /// The units of the set parted by `node_of`, the memory node of a unit: one part per
    /// node, from the lowest node.
    pub(crate) fn parts_by_node(&self, node_of: impl Fn(u16) -> u16) -> Vec<(u16, UnitSet)> {
        let mut parts: Vec<(u16, UnitSet)> = Vec::new();
        for unit in self.iter() {
            let node = node_of(unit);
            match parts.iter_mut().find(|(seen, _)| *seen == node) {
                Some((_, part)) => part.insert(unit),
                None => parts.push((node, UnitSet::of([unit]))),
            }
        }
        parts.sort_unstable_by_key(|(node, _)| *node);
        parts
    }

    /// Adds every unit of `other`, in place.
    pub fn add_all(&mut self, other: &UnitSet) {
        if self.words.len() < other.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        for (bits, &more) in self.words.iter_mut().zip(&other.words) {
            *bits |= more;
        }
    }

    /// The units in both sets.
    pub fn intersection(&self, other: &UnitSet) -> UnitSet {
        let words = self
            .words
            .iter()
            .zip(&other.words)
            .map(|(&a, &b)| a & b)
            .collect();
        let mut set = UnitSet { words };
        set.trim();
        set
    }

    /// The units of this set that are not in `other`.
    pub fn difference(&self, other: &UnitSet) -> UnitSet {
        let mut words = self.words.clone();
        for (bits, &out) in words.iter_mut().zip(&other.words) {
            *bits &= !out;
        }
        let mut set = UnitSet { words };
        set.trim();
        set
    }

    /// Whether the two sets share a unit.
    pub fn meets(&self, other: &UnitSet) -> bool {
        self.words
            .iter()
            .zip(&other.words)
            .any(|(&a, &b)| a & b != 0)
    }

    /// Drops the empty words at the end: one set, one form, so that equality and hashing
    /// read the units only.
    fn trim(&mut self) {
        while self.words.last() == Some(&0) {
            self.words.pop();
        }
    }

    /// The smallest unit of the set.
    pub fn first(&self) -> Option<u16> {
        self.iter().next()
    }
}

impl fmt::Debug for UnitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl FromIterator<u16> for UnitSet {
    fn from_iter<I: IntoIterator<Item = u16>>(units: I) -> Self {
        Self::of(units)
    }
}

/// The word and the bit of `unit`.
fn place(unit: u16) -> (usize, u64) {
    let index = usize::from(unit);
    (index / WORD_BITS, 1_u64 << (index % WORD_BITS))
}

/// The units of one word of a set.
struct BitsOf {
    word: usize,
    bits: u64,
}

impl Iterator for BitsOf {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        while self.bits != 0 {
            let bit = self.bits.trailing_zeros();
            self.bits &= self.bits - 1;
            // A word index comes from a `u16` unit: its units fit 16 bits again.
            let unit = self.word * WORD_BITS + usize::try_from(bit).unwrap_or(WORD_BITS);
            if let Ok(unit) = u16::try_from(unit) {
                return Some(unit);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_set_holds_what_it_was_given() {
        let mut set = UnitSet::of([3, 70, 1, 65_535]);
        assert_eq!(set.len(), 4);
        assert!(set.contains(70) && set.contains(65_535) && !set.contains(2));
        assert_eq!(set.iter().collect::<Vec<_>>(), [1, 3, 70, 65_535]);
        set.remove(70);
        set.remove(9_000);
        assert_eq!(set.first(), Some(1));
        assert_eq!(set.len(), 3);
        let other = UnitSet::range(2, 3);
        assert_eq!(other.iter().collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!(set.intersection(&other).iter().collect::<Vec<_>>(), [3]);
        assert_eq!(
            set.difference(&other).iter().collect::<Vec<_>>(),
            [1, 65_535]
        );
        let mut grown = set.clone();
        grown.add_all(&other);
        assert_eq!(grown.iter().collect::<Vec<_>>(), [1, 2, 3, 4, 65_535]);
        // Growing a short set by a long one takes the long one's words.
        let mut short = UnitSet::of([2]);
        short.add_all(&set);
        assert_eq!(short.iter().collect::<Vec<_>>(), [1, 2, 3, 65_535]);
        assert!(set.meets(&other) && !UnitSet::new().meets(&other));
        assert!(UnitSet::new().is_empty() && set.difference(&set).is_empty());
        assert_eq!(UnitSet::range(65_534, 9).len(), 1);
        assert_eq!(format!("{:?}", UnitSet::of([2, 1])), "{1, 2}");
        let mut grown = UnitSet::of([1, 200]);
        grown.remove(200);
        assert_eq!(grown, UnitSet::of([1]));
    }
}
