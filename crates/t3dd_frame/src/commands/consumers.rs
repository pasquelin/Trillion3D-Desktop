//! What `frame.consumer.list` and `frame.channel.list` answer (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 55
//! point 9): the consumers of the slots of each stage and the channels of the registry, read on
//! the caller's thread from the board of the outputs, never in a frame.

use crate::conductor::{CaseView, ConsumerListed, OutputBoard, OutputId};
use crate::publish::{ChannelRank, ChannelRegistry, ConsumerTracks};

/// One channel a consumer takes, as `frame.consumer.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.consumer_channel_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsumerChannelEntry {
    /// Its rank.
    pub rank: u32,
    /// Its name; empty for a rank not declared.
    #[reflect(untrusted)]
    pub name: String,
    /// The type of its values.
    #[reflect(untrusted)]
    pub value_type: String,
}

/// One consumer, as `frame.consumer.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.consumer_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsumerListEntry {
    /// Its place among the consumers.
    pub consumer: u32,
    /// Its module.
    #[reflect(untrusted)]
    pub module: String,
    /// Its key: the scene it feeds.
    #[reflect(untrusted)]
    pub key: String,
    /// The track it follows; every track when absent.
    pub track: Option<u32>,
    /// Whether it takes the lanes of the transforms.
    pub placements: bool,
    /// The channels it takes.
    pub channels: Vec<ConsumerChannelEntry>,
    /// The images it was fed.
    pub images: u64,
    /// The steps given to it.
    pub steps: u64,
    /// The packages it holds, until it gives them back.
    pub packages: u64,
    /// The bytes its reserve holds, its packages held and empty: counted at the image of its
    /// stage after the consumer was inscribed or after the last listing.
    pub bytes: u64,
    /// The images a slot was lent to it, its reserve short.
    pub lent: u64,
}

/// The consumers of one stage, as `frame.consumer.list` gives them.
#[t3dd_command::command_result]
#[reflect(name = "frame.consumer_stage_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsumerStageEntry {
    /// The stage, by its number.
    pub output: u32,
    /// Its consumers, in the order of their places.
    pub consumers: Vec<ConsumerListEntry>,
}

/// What `frame.consumer.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "frame.consumer_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsumerList {
    /// The stages that hold consumers, in the order of their numbers.
    pub outputs: Vec<ConsumerStageEntry>,
    /// The requests of inscription whose answer is not read yet: deposited, waiting for the
    /// conductor, or answered and not read by their module.
    pub requests_in_flight: u32,
    /// The bound of those requests (`frame.consumers.requests_max`).
    pub requests_max: u32,
    /// The requests refused: given back to their module, or answered refused.
    pub requests_refused: u64,
    /// The requests whose lease dropped while they waited.
    pub requests_cancelled: u64,
    /// The packages thrown because a consumer panicked in its call: they never reached its
    /// reserve.
    pub packages_thrown: u64,
    /// The calls of a consumer that panicked: the journal says the first of each series, the
    /// others are counted here.
    pub consumer_panics: u64,
    /// Each request of inscription whose answer is not read yet: the state of each lease that
    /// waits.
    pub waiting: Vec<WaitingLeaseEntry>,
}

/// A request of inscription whose answer is not read yet, as `frame.consumer.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.consumer_waiting_lease", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaitingLeaseEntry {
    /// The rank of its case of answer.
    pub case: u32,
    /// The stage it names, by its number.
    pub output: u32,
    /// The generation of that stage it names.
    pub generation: u32,
    /// `waiting` (the conductor has not applied it), `added_unread`, `refused_unread` (its
    /// module has not read the answer), or `cancelled` (its lease dropped while it waited).
    #[reflect(trusted)]
    pub state: String,
    /// The place of the consumer added, when it was.
    pub consumer: Option<u32>,
    /// The code that refused it, when it was.
    #[reflect(trusted)]
    pub code: Option<String>,
}

/// One channel of the registry, as `frame.channel.list` gives it.
#[t3dd_command::command_result]
#[reflect(name = "frame.channel_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelListEntry {
    /// Its rank.
    pub rank: u32,
    /// Its name.
    #[reflect(untrusted)]
    pub name: String,
    /// The type of its values.
    #[reflect(untrusted)]
    pub value_type: String,
    /// The module that declared it (`ChannelRegistry::declare`).
    #[reflect(untrusted)]
    pub module: String,
    /// The consumers that take it, by their places.
    pub consumers: Vec<u32>,
    /// Whether no consumer takes it: what its module writes is thrown when its slot is free
    /// again.
    pub without_consumer: bool,
    /// The values it received at the last step handed over that wrote it.
    pub values_last_step: u64,
    /// The values its writers lost for want of room, each repaired by a complete publication at
    /// the next step.
    pub values_lost: u64,
    /// The reserves of the cases of its writers, made at their plans.
    pub cases_grown: u64,
    /// The times its writers had to run again: a resume that went back, a round never handed
    /// over, a loss.
    pub rounds_redone: u64,
}

/// What `frame.channel.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "frame.channel_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelList {
    /// The channels, in the order of their ranks.
    pub channels: Vec<ChannelListEntry>,
}

/// The channel of `rank` of `registry`, as a consumer's entry names it.
fn channel_of(registry: &ChannelRegistry, rank: u16) -> ConsumerChannelEntry {
    let view = registry.view(rank);
    ConsumerChannelEntry {
        rank: u32::from(rank),
        name: view.map_or_else(String::new, |view| view.name.as_str().to_owned()),
        value_type: view.map_or_else(String::new, |view| view.type_name.to_owned()),
    }
}

/// The entry of a consumer listed.
fn consumer_of(registry: &ChannelRegistry, listed: &ConsumerListed) -> ConsumerListEntry {
    let view = &listed.view;
    ConsumerListEntry {
        consumer: u32::from(listed.place),
        module: view.module.to_owned(),
        key: view.key.as_str().to_owned(),
        track: match view.tracks {
            ConsumerTracks::All => None,
            ConsumerTracks::One(track) => Some(u32::from(track.to_raw())),
        },
        placements: view.placements,
        channels: view
            .channels
            .as_slice()
            .iter()
            .map(|rank| channel_of(registry, rank.raw()))
            .collect(),
        images: listed.images,
        steps: listed.steps,
        packages: listed.held,
        bytes: listed.bytes,
        lent: listed.lent,
    }
}

/// What `frame.consumer.list` answers of `board`, the stage `output` alone when given.
pub(crate) fn consumer_list(board: &OutputBoard, output: Option<OutputId>) -> ConsumerList {
    let registry = board.channels();
    let desk = board.consumers();
    let mut outputs: Vec<ConsumerStageEntry> = Vec::new();
    let mut listed = desk.list(output);
    listed.sort_by_key(|listed| (listed.view.stage, listed.place));
    for consumer in &listed {
        let stage = u32::from(consumer.view.stage);
        let entry = consumer_of(registry, consumer);
        match outputs.last_mut() {
            Some(last) if last.output == stage => last.consumers.push(entry),
            _ => outputs.push(ConsumerStageEntry {
                output: stage,
                consumers: vec![entry],
            }),
        }
    }
    let counts = desk.desk.counts();
    ConsumerList {
        outputs,
        requests_in_flight: counts.in_flight,
        requests_max: counts.bound,
        requests_refused: counts.refused,
        requests_cancelled: counts.cancelled,
        packages_thrown: desk.thrown(),
        consumer_panics: desk.panics(),
        waiting: desk
            .waiting_leases()
            .filter(|lease| output.is_none_or(|output| output.to_raw() == lease.output))
            .map(|lease| {
                let (state, consumer, code) = match lease.state {
                    CaseView::Waiting => ("waiting", None, None),
                    CaseView::Added { place, .. } => ("added_unread", Some(u32::from(place)), None),
                    CaseView::Refused(code) => {
                        ("refused_unread", None, Some(code.as_str().to_owned()))
                    }
                    CaseView::Cancelled => ("cancelled", None, None),
                };
                WaitingLeaseEntry {
                    case: u32::from(lease.case),
                    output: u32::from(lease.output),
                    generation: lease.generation,
                    state: state.to_owned(),
                    consumer,
                    code,
                }
            })
            .collect(),
    }
}

/// What `frame.channel.list` answers of `board`.
pub(crate) fn channel_list(board: &OutputBoard) -> ChannelList {
    let registry = board.channels();
    let consumers = board.consumers().list(None);
    let channels = (0..registry.len())
        .filter_map(|rank| u16::try_from(rank).ok())
        .filter_map(|rank| registry.view(rank))
        .map(|view| {
            let takers: Vec<u32> = consumers
                .iter()
                .filter(|listed| listed.view.channels.contains(ChannelRank::of(view.rank)))
                .map(|listed| u32::from(listed.place))
                .collect();
            let tally = registry.tally(view.rank);
            ChannelListEntry {
                rank: u32::from(view.rank),
                name: view.name.as_str().to_owned(),
                value_type: view.type_name.to_owned(),
                module: view.module.0.to_owned(),
                without_consumer: takers.is_empty(),
                consumers: takers,
                values_last_step: tally.values_last_step,
                values_lost: tally.values_lost,
                cases_grown: tally.cases_grown,
                rounds_redone: tally.rounds_redone,
            }
        })
        .collect();
    ChannelList { channels }
}

#[cfg(test)]
mod tests {
    use t3dd_alloc::declare_account;
    use t3dd_base::test_support::name_key;

    use super::channel_list;
    use crate::conductor::{OutputBoard, WakeHandle};
    use crate::settings::OutputBoardSettings;

    /// `frame.channel.list` says, for each channel, the values of its last step handed over, the
    /// values its writers lost, the reserves of their cases and the rounds they ran again.
    #[test]
    fn the_channel_list_says_the_values_of_the_last_step() {
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            t3dd_base::MonotonicClock::start(),
            0,
            &OutputBoardSettings::default(),
        );
        let Ok(account) = declare_account("test.frame.channel_list") else {
            panic!("an account");
        };
        let registry = board.channels();
        let module = t3dd_base::ModuleName("frame_test");
        let (Ok(quiet), Ok(busy)) = (
            registry.declare::<u32>(name_key("quiet"), module, account),
            registry.declare::<u32>(name_key("busy"), module, account),
        ) else {
            panic!("two channels");
        };
        let rank = busy.rank().raw();
        registry.note_values_last_step(rank, 12);
        registry.note_values_last_step(rank, 7);
        registry.note_lost(rank, 3);
        registry.note_grown(rank, 2);
        registry.note_redone(rank);
        let list = channel_list(&board);
        let columns: Vec<(u32, u64, u64, u64, u64)> = list
            .channels
            .iter()
            .map(|entry| {
                (
                    entry.rank,
                    entry.values_last_step,
                    entry.values_lost,
                    entry.cases_grown,
                    entry.rounds_redone,
                )
            })
            .collect();
        assert_eq!(
            columns,
            [
                (u32::from(quiet.rank().raw()), 0, 0, 0, 0),
                (u32::from(rank), 7, 3, 2, 1)
            ]
        );
    }
}
