//! The identities a call carries: its source and number, its origin, its author, the
//! document and step it touches, the job it starts (docs/design/commandes.md §3.8, §3.15,
//! §3.16, §3.18.6). No counter is shared: each source numbers its own calls.

use core::fmt;

use t3dd_base::{TickIndex, TrackId};

t3dd_base::define_handle! {
    /// An open document, by its session handle: what the history keeps a stack for.
    pub struct DocumentId;
}

t3dd_base::define_handle! {
    /// A background job: a slot of the table of jobs and its generation.
    pub struct JobId;
}

/// Where a suite of numbers comes from: a connection, the interface, a script, a track (the
/// commands of its systems), or a replay of a recorded source. Eight bytes, ordered
/// `(run, number)`, so a derived source of a replay stays ordered after its run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SourceId {
    /// The replay this source belongs to; 0 for a live source.
    pub run: u32,
    /// The number of the source.
    pub number: u32,
}

impl SourceId {
    /// The reserved source of the commands sent by systems.
    pub const SYSTEM: Self = Self {
        run: 0,
        number: u32::MAX,
    };

    /// The source given to calls made by the engine itself (the internal continuations of
    /// a job, the replay of the history).
    pub const ENGINE: Self = Self {
        run: 0,
        number: u32::MAX - 1,
    };

    /// The place of a local source this number names, when it is the number of a live source
    /// in the range of the local sources (docs/design/commandes.md, §3.5.1): one
    /// comparison and one subtraction, never a walk.
    pub(crate) const fn local_place(self) -> Option<usize> {
        if self.run == 0 && self.number >= LOCAL_SOURCE_FIRST && self.number < Self::ENGINE.number {
            Some((self.number - LOCAL_SOURCE_FIRST) as usize)
        } else {
            None
        }
    }

    /// A live source.
    pub const fn live(number: u32) -> Self {
        Self { run: 0, number }
    }

    /// The source derived for the replay `run` of the recorded source `recorded`: two
    /// replays of one script never take each other for duplicates.
    pub const fn replay(run: u32, recorded: SourceId) -> Self {
        Self {
            run,
            number: recorded.number,
        }
    }

    /// The source as one word, for fixed records.
    pub const fn to_word(self) -> u64 {
        t3dd_base::word_of_halves(self.number, self.run)
    }

    /// The source from one word.
    pub const fn from_word(word: u64) -> Self {
        Self {
            run: t3dd_base::high_half(word),
            number: t3dd_base::low_half(word),
        }
    }
}

impl SourceId {
    /// Reads the text `Display` writes: `number`, or `number` `r` `run`. `None` for any
    /// other text: an unreadable source is never taken for another.
    pub fn parse(text: &str) -> Option<Self> {
        let (number, run) = match text.split_once('r') {
            Some((number, run)) => (number, run.parse().ok()?),
            None => (text, 0),
        };
        Some(Self {
            run,
            number: number.parse().ok()?,
        })
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.run == 0 {
            write!(f, "{}", self.number)
        } else {
            write!(f, "{}r{}", self.number, self.run)
        }
    }
}

/// Fixed (structure): the first number of the range of the local sources, just under the
/// reserved sources (`SourceId::ENGINE`, `SourceId::SYSTEM`): the number of a local source is
/// this plus its place (docs/design/commandes.md, §3.5.1). The range holds the
/// upper bound of `command.local.sources_max`, so that it never moves with the setting; the
/// numbers `Registry::take_source_number` gives stop below it.
pub(crate) const LOCAL_SOURCE_FIRST: u32 =
    SourceId::ENGINE.number - crate::settings::bounds::LOCAL_SOURCES_MAX_MOST;

/// Fixed (structure): the numbers of the live sources a registry gives stop here; those from
/// here to `LOCAL_SOURCE_FIRST` are left to the calls of a replay in `InvocationId::number`.
pub(crate) const LIVE_SOURCES_END: u32 = 1 << (u32::BITS - 1);

/// Fixed (structure): how many numbers a call of a replay takes for its source.
const REPLAYED_NUMBERS: u32 = LOCAL_SOURCE_FIRST - LIVE_SOURCES_END;

/// Fixed (structure): what spreads the turns of replay over these numbers, 2^32 over the golden
/// ratio, odd (multiplicative hashing, Knuth, The Art of Computer Programming, vol. 3, §6.4).
const RUN_SPREAD: u32 = 0x9E37_79B1;

/// The number of the local source of the place `place`, the inverse of `SourceId::local_place`.
pub(crate) fn local_source_number(place: usize) -> u32 {
    LOCAL_SOURCE_FIRST.saturating_add(t3dd_base::saturated_u32(place))
}

/// The number of a call: its source and its rank in that source.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct InvocationId {
    /// The source that accepted the call.
    pub source: SourceId,
    /// Its rank in the source.
    pub seq: u32,
}

impl InvocationId {
    /// No call: a frame of the engine's own.
    pub const NONE: Self = Self {
        source: SourceId::ENGINE,
        seq: 0,
    };

    /// The call as one number, the number of its source above its rank: what a command that
    /// reads the outcome of a call again takes (`module.get_switch_outcome`), and what the help
    /// of its `pending` names. The source of a replay, two numbers, takes one no live source
    /// has: a call replayed is never taken for a live one, nor for that of another source of
    /// its turn; two turns may meet, once in two billion.
    pub const fn number(self) -> u64 {
        let SourceId { run, number } = self.source;
        let source = if run == 0 {
            number
        } else {
            let spread = run.wrapping_mul(RUN_SPREAD).wrapping_add(number);
            LIVE_SOURCES_END + spread % REPLAYED_NUMBERS
        };
        t3dd_base::word_of_halves(self.seq, source)
    }
}

impl fmt::Display for InvocationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.source, self.seq)
    }
}

/// Where a call comes from, set by the gate from the transport, never by the caller.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum CallOrigin {
    /// The interface, an internal call.
    Local,
    /// The `t3dd` tool, an agent.
    Link,
    /// A replayed script.
    Script,
    /// Sent by a system.
    System,
    /// A copy from a paired track of the same process.
    PairCopy,
    /// Another machine: reserved to P9, no producer in P1.
    Network,
    /// A peer of a shared editing session: reserved to P8, no producer in P1.
    Peer,
}

t3dd_base::define_choice_table!(CallOrigin {
    Local,
    Link,
    Script,
    System,
    PairCopy,
    Network,
    Peer
} read byte);

impl CallOrigin {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Link => "link",
            Self::Script => "script",
            Self::System => "system",
            Self::PairCopy => "pair_copy",
            Self::Network => "network",
            Self::Peer => "peer",
        }
    }

    /// Whether this origin may send an action again, so that duplicates are looked for.
    pub const fn may_resend(self) -> bool {
        matches!(self, Self::Network | Self::Script)
    }
}

/// Who made a call: a person, an agent or an extension (docs/design/commandes.md §3.18.6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AuthorKind {
    /// A person at the interface or a terminal.
    Person,
    /// An agent connected through MCP.
    Agent,
    /// An extension of the editor.
    Extension,
}

impl AuthorKind {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Agent => "agent",
            Self::Extension => "extension",
        }
    }
}

/// The rank of an author in the table of authors of the session, which keeps its stable
/// name; the record and the journal write the name, never the rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AuthorId(pub u32);

/// The author of a call, set by the gate from the connection.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Author {
    /// What kind of author.
    pub kind: AuthorKind,
    /// The rank in the table of authors.
    pub id: AuthorId,
}

impl Author {
    /// The first person of the session, rank 0: who the engine names when no caller made
    /// a call (the mark of a source that ended).
    pub const FIRST_PERSON: Self = Self {
        kind: AuthorKind::Person,
        id: AuthorId(0),
    };
}

/// The revision of a document.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Revision(pub u64);

/// The number of a step in the history of a document: growing, the same on replay.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct StepNumber(pub u64);

/// The number of a batch of commands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BatchId(pub u64);

/// The number of an open gesture.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GestureId(pub u64);

/// What a step of undo is grouped by: never a key drawn from the content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StepGroup {
    /// One call.
    Call,
    /// A batch: one step in each document it touches, undone together.
    Batch(BatchId),
    /// A gesture: several calls of an interface, one step.
    Gesture(GestureId),
}

/// The scope of a step: the call, its group, the name of the outermost command, its author.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StepScope {
    /// The call.
    pub invocation: InvocationId,
    /// What groups the step.
    pub group: StepGroup,
    /// The name of the outermost command.
    pub label: &'static str,
    /// Who made it.
    pub author: Author,
}

/// The place of an applied command in the total order of its track: the step and its rank.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct AppliedAt {
    /// The track.
    pub track: TrackId,
    /// The step before which it was applied.
    pub tick: TickIndex,
    /// Its rank among the commands applied at that step.
    pub rank: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_round_trip_and_order() {
        let live = SourceId::live(7);
        assert_eq!(SourceId::from_word(live.to_word()), live);
        let replayed = SourceId::replay(3, live);
        assert_eq!(SourceId::from_word(replayed.to_word()), replayed);
        assert!(live < replayed && replayed < SourceId::replay(4, SourceId::live(1)));
        assert!(CallOrigin::Script.may_resend() && !CallOrigin::Local.may_resend());
        for origin in CallOrigin::ALL {
            assert_eq!(CallOrigin::from_rank(origin.rank()), Some(origin));
        }
    }

    /// The number of a call of a replay is that of no live call, nor of another source of its
    /// turn, nor of the same source at the turns around it.
    #[test]
    fn a_call_replayed_has_no_number_of_a_live_one() {
        let number = |source: SourceId| InvocationId { source, seq: 9 }.number();
        let live = SourceId::live(5);
        assert_eq!(number(live), t3dd_base::word_of_halves(9, 5));
        let mut given = std::collections::BTreeSet::new();
        for run in [1, 2, 3, 1 << 31, (1 << 31) + 1, u32::MAX] {
            for recorded in [1, 2, 5, SourceId::ENGINE.number, SourceId::SYSTEM.number] {
                let word = number(SourceId::replay(run, SourceId::live(recorded)));
                let source = t3dd_base::high_half(word);
                assert!((LIVE_SOURCES_END..LOCAL_SOURCE_FIRST).contains(&source));
                assert_eq!(t3dd_base::low_half(word), 9);
                assert!(given.insert(word), "{run} {recorded}");
            }
        }
    }
}
