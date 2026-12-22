//! The limits put on the process that a reading of the machine could not know, said in the journal
//! with their cause: what the engine takes in their place may be past what the system gives the
//! process. Said at the start, then only when a later reading knows a limit no more, or no more
//! for another cause.

use t3dd_alloc::{FactOrigin, MachineMemoryFacts, PressurePoll, PressureWatcher};
use t3dd_settings::fact_names::{CPU_QUOTA, MEMORY_ALLOWED_BYTES};
use t3dd_settings::{FactSet, FactValue};
use t3dd_topology::{CpuTopology, TopologyFact};

/// Says each limit not known at the start of the host: a warning when its reading failed; an
/// information, said here only, when no reading of it exists on this system.
pub(super) fn say_at_start(memory: &MachineMemoryFacts, topology: &CpuTopology) {
    match memory.how_read.allowed {
        FactOrigin::NoReading { reason } => t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            t3dd_journal::joined_text!(MEMORY_ALLOWED_BYTES, ": {}"),
            reason
        ),
        allowed => say_memory(None, cause_of(allowed)),
    }
    say_quota_unknown(None, topology.absent_reason(TopologyFact::Quota));
}

/// Says the quota of the processor time `read` does not know, unless `before`, the topology read
/// before it, did not know it for the same cause.
pub(crate) fn say_quota(before: &CpuTopology, read: &CpuTopology) {
    say_quota_unknown(
        before.absent_reason(TopologyFact::Quota),
        read.absent_reason(TopologyFact::Quota),
    );
}

/// Says the quota not known for the cause `now`, unless `before` is the same cause. The name of
/// the fact is in the text of the record, not among its values: a cause takes all their room.
fn say_quota_unknown(before: Option<&'static str>, now: Option<&'static str>) {
    if let Some(cause) = now.filter(|_| before != now) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_journal::joined_text!(CPU_QUOTA, ": {}"),
            cause
        );
    }
}

/// Says the limit of the memory not known, as `say_quota_unknown` says the quota.
fn say_memory(before: Option<&'static str>, now: Option<&'static str>) {
    if let Some(cause) = now.filter(|_| before != now) {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            t3dd_journal::joined_text!(MEMORY_ALLOWED_BYTES, ": {}"),
            cause
        );
    }
}

/// Why the reading of the limit of the memory failed, if it did: a system without such a reading
/// is no failure.
fn cause_of(allowed: FactOrigin) -> Option<&'static str> {
    match allowed {
        FactOrigin::Fallback { reason } => Some(reason),
        FactOrigin::Read | FactOrigin::Given | FactOrigin::NoReading { .. } => None,
    }
}

/// The watcher of the memory of a host, which says when the limit of the memory is known no more.
pub(crate) struct MemoryWatcher {
    /// The watcher, for its settings.
    pub(crate) watcher: PressureWatcher,
    /// Why the last reading did not know the limit; `None`: it did.
    unknown: Option<&'static str>,
    /// The allowed memory given at the launch (`--fact`, `setting.facts_override`): it wins over
    /// every reading, those of the run included.
    given_allowed: Option<u64>,
}

impl MemoryWatcher {
    /// `watcher`, after the reading of the start, `memory`, whose limit not known was said.
    pub(super) fn new(watcher: PressureWatcher, memory: &MachineMemoryFacts) -> Self {
        Self {
            watcher,
            unknown: cause_of(memory.how_read.allowed),
            given_allowed: None,
        }
    }

    /// Keeps the allowed memory `given` at the launch, when the facts given hold it.
    pub(super) fn keeping_given(mut self, given: &FactSet) -> Self {
        self.given_allowed = match given.get(MEMORY_ALLOWED_BYTES) {
            FactValue::Unsigned(bytes) => Some(*bytes),
            _ => None,
        };
        self
    }

    /// Reads the pressure and the allowed memory (`PressureWatcher::poll`).
    pub(crate) fn poll(&mut self, at_rest: bool) -> PressurePoll {
        let mut poll = self.watcher.poll(at_rest);
        self.follow(poll.allowed_origin);
        if let Some(given) = self.given_allowed {
            poll.allowed_bytes = given;
            poll.allowed_changed = false;
        }
        poll
    }

    /// Takes how the last reading knows the limit, and says it when it is known no more.
    fn follow(&mut self, allowed: FactOrigin) {
        let now = cause_of(allowed);
        say_memory(self.unknown, now);
        self.unknown = now;
    }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::own_groups::GroupUnproven;
    use t3dd_alloc::{DeviceClass, MemoryRuleFacts, MemorySettingsValues};
    use t3dd_journal::test_support::{count_after, settle};
    use t3dd_journal::{JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSink};
    use t3dd_topology::{AbsentFact, LevelDescription, TopologyDescription};

    use super::*;

    /// A machine of four cores, its quota not known for `cause`.
    fn topology(cause: Option<&'static str>) -> CpuTopology {
        let mut described =
            TopologyDescription::of_levels(vec![LevelDescription::cores("one", 4)], 128, 16_384);
        described.absent.extend(cause.map(|reason| AbsentFact {
            fact: TopologyFact::Quota,
            reason,
        }));
        CpuTopology::from_description(&described)
            .unwrap_or_else(|refused| panic!("the machine of the test: {refused}"))
    }

    /// The defaults of the memory settings on the machine `memory`.
    fn values_for(memory: &MachineMemoryFacts) -> MemorySettingsValues {
        MemorySettingsValues::with_rules(&MemoryRuleFacts {
            page_bytes: memory.page_bytes,
            allowed_bytes: memory.allowed_bytes,
            device_class: DeviceClass::Desktop,
            os: std::env::consts::OS,
        })
    }

    /// How many times the channel of the engine said `cause` past `after`.
    fn said(after: u64, cause: &str) -> usize {
        settle();
        count_after(after, Some(crate::CHANNEL), cause).0
    }

    /// A limit its reading could not know is said in the journal, once, with why; a limit known
    /// is not.
    #[test]
    fn a_limit_not_known_is_said_with_its_cause() {
        const MEMORY_CAUSE: &str = "the test proves no group for the memory";
        const QUOTA_CAUSE: &str = "the test proves no group for the processors";
        let mut memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1 << 34);
        let before = t3dd_journal::newest_sequence();
        let both = || (said(before, MEMORY_CAUSE), said(before, QUOTA_CAUSE));
        say_at_start(&memory, &topology(None));
        assert_eq!(both(), (0, 0));
        memory.how_read.allowed = FactOrigin::Fallback {
            reason: MEMORY_CAUSE,
        };
        say_at_start(&memory, &topology(Some(QUOTA_CAUSE)));
        assert_eq!(both(), (1, 1));
    }

    /// The levels of the records that hold a text.
    struct LevelsOf<'a> {
        text: &'a str,
        levels: Vec<JournalLevel>,
    }

    impl JournalSink for LevelsOf<'_> {
        fn record(&mut self, entry: &JournalEntry<'_>) {
            let mut message = String::new();
            if entry.write_message(&mut message).is_ok() && message.contains(self.text) {
                self.levels.push(entry.level());
            }
        }

        fn gap(&mut self, _gap: &JournalGap) {}
    }

    /// A system without a reading of the limit is no failure: an information, whole, at the start
    /// alone; a reading that fails there later is a warning.
    #[test]
    fn a_limit_this_system_has_no_reading_of_is_an_information_said_once() {
        const NONE: &str =
            "the test has no safe reading: the physical memory of its machine is taken, all";
        const FAILED: &str = "the test fails a reading of its system";
        let mut memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1 << 34);
        let none = FactOrigin::NoReading { reason: NONE };
        memory.how_read.allowed = none;
        let before = t3dd_journal::newest_sequence();
        say_at_start(&memory, &topology(None));
        let values = values_for(&memory);
        let watcher = PressureWatcher::new(&values, memory.total_bytes, memory.allowed_bytes)
            .unwrap_or_else(|refused| panic!("the defaults are taken: {refused}"));
        let mut watcher = MemoryWatcher::new(watcher, &memory);
        for allowed in [none, FactOrigin::Fallback { reason: FAILED }, none] {
            watcher.follow(allowed);
        }
        settle();
        for (text, level) in [(NONE, JournalLevel::Info), (FAILED, JournalLevel::Warning)] {
            let mut said = LevelsOf {
                text,
                levels: Vec::new(),
            };
            let _read = t3dd_journal::read_after(before, &JournalFilter::ALL, &mut said);
            assert_eq!(said.levels, [level], "{text}");
        }
    }

    /// Windows: the one information of the start says, whole, that neither limit of a job object is
    /// read, that of the memory and that of the processor time.
    #[cfg(target_os = "windows")]
    #[test]
    fn windows_says_both_limits_of_a_job_object_whole() {
        let memory =
            t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
        let FactOrigin::NoReading { reason } = memory.how_read.allowed else {
            panic!("no reading of the limits exists: {memory:?}");
        };
        assert!(reason.contains("memory and processor limits of a job object"));
        let before = t3dd_journal::newest_sequence();
        say_at_start(&memory, &topology(None));
        assert_eq!(said(before, reason), 1);
    }

    /// The causes of a group not proven come whole in the journal, for either limit.
    #[test]
    fn a_cause_is_said_whole() {
        for unproven in [GroupUnproven::NoMount, GroupUnproven::NotFound] {
            let mut memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1 << 34);
            memory.how_read.allowed = FactOrigin::Fallback {
                reason: unproven.reason(),
            };
            let before = t3dd_journal::newest_sequence();
            say_at_start(&memory, &topology(Some(unproven.reason())));
            assert_eq!(said(before, unproven.reason()), 2);
        }
    }

    /// A limit known at the start, then no more, is said at that reading, not at each one after
    /// it; known again, then no more, it is said again.
    #[test]
    fn a_limit_known_no_more_is_said_once_a_change() {
        const MEMORY_CAUSE: &str = "the test lost the group of the memory";
        const QUOTA_CAUSE: &str = "the test lost the group of the processors";
        let memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1 << 34);
        let values = values_for(&memory);
        let watcher = PressureWatcher::new(&values, memory.total_bytes, memory.allowed_bytes)
            .unwrap_or_else(|refused| panic!("the defaults are taken: {refused}"));
        let mut watcher = MemoryWatcher::new(watcher, &memory);
        let before = t3dd_journal::newest_sequence();
        let lost = FactOrigin::Fallback {
            reason: MEMORY_CAUSE,
        };
        for (allowed, count) in [
            (FactOrigin::Read, 0),
            (lost, 1),
            (lost, 1),
            (FactOrigin::Read, 1),
            (lost, 2),
        ] {
            watcher.follow(allowed);
            assert_eq!(said(before, MEMORY_CAUSE), count);
        }
        let (known, unknown) = (topology(None), topology(Some(QUOTA_CAUSE)));
        for (read_before, read, count) in [
            (&known, &known, 0),
            (&known, &unknown, 1),
            (&unknown, &unknown, 1),
            (&unknown, &known, 1),
        ] {
            say_quota(read_before, read);
            assert_eq!(said(before, QUOTA_CAUSE), count);
        }
    }

    /// The allowed memory given at the launch wins over the readings of the run: the machine that
    /// runs the test never allows the one byte read at the start here, so each poll reads another
    /// value. The fault: the first poll put the memory of the machine in place of the fact given.
    #[test]
    fn a_poll_keeps_the_allowed_memory_given_at_the_launch() {
        const GIVEN: u64 = 64 * t3dd_base::GIB;
        let memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1);
        let given = FactSet::new().with(MEMORY_ALLOWED_BYTES, FactValue::Unsigned(GIVEN));
        let poll_with = |given: &FactSet| {
            let watcher = PressureWatcher::new(
                &values_for(&memory),
                memory.total_bytes,
                memory.allowed_bytes,
            )
            .unwrap_or_else(|refused| panic!("the defaults are taken: {refused}"));
            MemoryWatcher::new(watcher, &memory)
                .keeping_given(given)
                .poll(false)
        };
        let read = poll_with(&FactSet::new());
        assert!(read.allowed_changed, "{read:?}");
        let kept = poll_with(&given);
        assert_eq!((kept.allowed_changed, kept.allowed_bytes), (false, GIVEN));
    }

    /// The poll of a host says the limit its reading does not know: here the physical memory is
    /// absent since the start, and no limit is under a memory of one byte.
    #[test]
    fn a_poll_says_the_limit_its_reading_does_not_know() {
        let memory = MachineMemoryFacts::given(16_384, 128, 1 << 34, 1 << 34);
        let mut values = values_for(&memory);
        values.unread_total_bytes = 1;
        let watcher = PressureWatcher::new(&values, None, memory.allowed_bytes)
            .unwrap_or_else(|refused| panic!("the defaults are taken: {refused}"));
        let mut watcher = MemoryWatcher::new(watcher, &memory);
        let before = t3dd_journal::newest_sequence();
        for _ in 0..2 {
            let poll = watcher.poll(false);
            let Some(cause) = cause_of(poll.allowed_origin) else {
                panic!("the limit is not known: {poll:?}");
            };
            assert_eq!(said(before, cause), 1);
        }
    }
}
