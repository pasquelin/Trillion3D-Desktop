//! The tests of the commands of the domain `render_graph` on the reference backend
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/006-surface-de-commande.md` §9), one per command, each named by the fault it catches.

use std::sync::Arc;

use t3dd_base::FrameIndex;
use t3dd_command::test_support::{CommandGate, ResourceList, test_registry};
use t3dd_gpu::test_support::time_image;
use t3dd_gpu::{GpuDevice, NumberedImage};

use super::set::{
    GraphResult, MemoryResult, OutputList, PassEntry, PassList, PolicyList, ResourceEntry,
    ResourceList as ResourceListResult, StatsResult, StatusResult, Switched, TimingResult, Trimmed,
};
use crate::compile_work::CompileEnd;
use crate::compile_work::fake::FakePoster;
use crate::graphs_tests::{Opened, at_fault, contribution, with_glow};
use crate::module::RenderGraphState;
use crate::nodes_tests::{Log, play, play_as};
use crate::settings::RenderGraphSettings;

/// The commands of the tests: a gate, and the world it reads, holding the state of the module.
struct Rig {
    gate: CommandGate,
    world: ResourceList,
    output: String,
    // Dropped last: the device outlives the state that holds its objects.
    device: Arc<GpuDevice>,
    scheduler: t3dd_tasks::Scheduler,
}

impl Rig {
    /// An output `window` on the reference device, its form compiled from the scene of the
    /// tests (a transient drawn, copied into the window), or the clear and its optional glow
    /// when `glow`, and `images` images played.
    fn new(glow: bool, images: u32) -> Self {
        Self::of(images, |opened| {
            if glow {
                with_glow(&opened.device, &opened.log, 1)
            } else {
                opened.scene(1_000)
            }
        })
    }

    /// An output `window` on the reference device, its form compiled from the set `declare` makes
    /// for it, and `images` images played.
    fn of(images: u32, declare: impl FnOnce(&Opened) -> crate::declare::PassSet) -> Self {
        let mut opened = Opened::new(4);
        let set = declare(&opened);
        opened.deposit_set(opened.id, set);
        opened.compile_once();
        let Opened {
            mut graphs,
            id,
            device,
            scheduler,
            ..
        } = opened;
        // As its owner answers: exchanged, then its first image left.
        let _ = graphs.take_ready_graph(id);
        if let Some(image) = graphs.image(id) {
            assert_eq!(graphs.graph_in_force(id), Ok(()));
            assert_eq!(graphs.form_proved(id, image.number()), Ok(()));
            for _ in 0..images {
                let _ = play(&image, &device, false);
            }
        }
        let registry = test_registry(&[&super::SET], Vec::new())
            .unwrap_or_else(|error| panic!("the registry: {error}"));
        let gate = CommandGate::open(&Arc::new(registry))
            .unwrap_or_else(|error| panic!("the gate: {error}"));
        let state = RenderGraphState {
            graphs,
            settings: RenderGraphSettings::default(),
            clock: t3dd_base::MonotonicClock::start(),
        };
        Self {
            gate,
            world: ResourceList::new(vec![Box::new(state)]),
            output: id.to_text(),
            device,
            scheduler,
        }
    }

    /// The result of `name` called with `args`.
    fn call<T: t3dd_reflect::Reflect + Clone>(&mut self, name: &str, args: &str) -> T {
        self.gate
            .result(&mut self.world, name, args)
            .unwrap_or_else(|error| panic!("{name} {args}: {error}"))
    }

    /// The code of the refusal of `name` called with `args`.
    fn refusal(&mut self, name: &str, args: &str) -> Option<t3dd_base::ErrorCode> {
        self.gate
            .answer(&mut self.world, t3dd_command::CallRequest::json(name, args))
            .unwrap_or_else(|error| panic!("{name} {args}: {error}"))
            .error_code()
    }

    /// Deposits the scene of the tests at `permille` on the output, then serves the state with
    /// `poster`: the works it posted.
    fn demand(&mut self, permille: u32, poster: &mut FakePoster) -> u32 {
        let log: Log = Arc::default();
        let set = contribution(&self.device, &log, permille);
        let compiler = self.scheduler.graph_compiler();
        let state = self.state();
        let id = state
            .graphs
            .outputs()
            .next()
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("the output"));
        assert!(state.graphs.sink().deposit(id, set).is_ok());
        state.graphs.serve(&compiler, 0, poster).posted
    }

    /// The state of the module in the world of the rig.
    fn state(&mut self) -> &mut RenderGraphState {
        self.world
            .resource::<RenderGraphState>()
            .unwrap_or_else(|| panic!("the state"))
    }

    /// `{"output":"<the output>"}` and `more`.
    fn args(&self, more: &str) -> String {
        format!("{{\"output\":\"{}\"{more}}}", self.output)
    }
}

/// `render_graph.status` says each device and its arena, each output with its shape key, its
/// extent, its capacity and its counts, and the paths blocked by what they wait for, the footprints
/// no longer among them. Faults seen failing: a status of counts only, the devices, the shape keys
/// and the extents missing; the footprints said blocked while the card gives them.
#[test]
fn status_says_devices_outputs_and_blocked_paths() {
    let mut rig = Rig::new(false, 2);
    let status: StatusResult = rig.call("render_graph.status", "{}");
    assert_eq!(status.devices.len(), 1);
    assert!(status.devices.iter().all(|device| device.arena_bytes > 0));
    let [output] = status.outputs.as_slice() else {
        panic!("one output: {status:?}");
    };
    assert_eq!(output.name, "window");
    assert_eq!(output.shape_key.len(), 16);
    assert_eq!(output.extent, [16, 16]);
    assert_eq!(output.counts.images, 2);
    assert_eq!(output.counts.compiled, 1);
    assert!(output.failed_code.is_empty());
    assert!(
        status
            .blocked
            .iter()
            .all(|path| !path.capability.is_empty() && !path.capability.contains("footprint"))
    );
}

/// `render_graph.status` says where the forms of an output stand, how many it holds and the images
/// lost in a row; `render_graph.stats.read` counts the forms rejected. Fault seen failing: a new
/// graph that waits for its exchange said as the one in force.
#[test]
fn status_says_the_trial_of_a_new_form() {
    let mut rig = Rig::new(false, 1);
    let said = |rig: &mut Rig| {
        let status: StatusResult = rig.call("render_graph.status", "{}");
        let output = &status.outputs[0];
        (output.trial.clone(), output.forms_held, output.lost_images)
    };
    assert_eq!(said(&mut rig), ("proved".to_owned(), 1, 0));
    let mut poster = FakePoster::default();
    assert_eq!(rig.demand(500, &mut poster), 1);
    let (ticket, end) = poster.play_first().unwrap_or_else(|| panic!("a work"));
    let compiler = rig.scheduler.graph_compiler();
    let graphs = &mut rig.state().graphs;
    let id = graphs
        .outputs()
        .next()
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("the output"));
    let _ = graphs.compile_ended(ticket, end, &compiler, 0);
    assert!(graphs.take_ready_graph(id).is_some());
    assert_eq!(said(&mut rig), ("waiting".to_owned(), 2, 0));
    assert_eq!(rig.state().graphs.graph_in_force(id), Ok(()));
    assert_eq!(said(&mut rig), ("on_trial".to_owned(), 2, 0));
    let before = rig
        .state()
        .graphs
        .outcome_handle(id)
        .map(|outcome| outcome.has_form_before());
    assert_eq!(before, Ok(true), "the one proved is kept behind");
    let form = rig
        .state()
        .graphs
        .image(id)
        .map_or(0, |image| image.number());
    let before = rig.state().graphs.graph_before(id, form, &compiler);
    assert!(matches!(before, Ok(crate::graphs::GraphBefore::Graph(_))));
    let stats: StatsResult = rig.call("render_graph.stats.read", &rig.args(""));
    assert_eq!(stats.counts.forms_rejected, 1);
}

/// `render_graph.status` says how many images in a row an output lost for want of room in the upload
/// ring, and the pass without room; the module says it in the journal once per row. An image that leaves
/// ends the row. Fault to see failing: a window still for ever, and nothing that says why.
#[test]
fn status_names_the_pass_without_room() {
    let mut rig = Rig::new(false, 1);
    let mut poster = FakePoster::default();
    let compiler = rig.scheduler.graph_compiler();
    let graphs = &rig.state().graphs;
    let (id, output) = graphs
        .outputs()
        .next()
        .unwrap_or_else(|| panic!("the output"));
    let form = graphs.image(id).map_or(0, |image| image.number());
    let outcome = graphs
        .outcome_handle(id)
        .unwrap_or_else(|error| panic!("its outcome: {error}"));
    let pass = t3dd_base::test_support::name_key("draws");
    let said = |rig: &mut Rig| {
        let status: StatusResult = rig.call("render_graph.status", "{}");
        let output = &status.outputs[0];
        (output.images_without_room, output.pass_without_room.clone())
    };
    let bound = outcome.bound();
    for lost in 1..=bound + 1 {
        let _ = outcome.begin(form, || false);
        outcome.note_without_room(pass);
        outcome.lose(crate::output::ImageLoss::NoReserve);
        let graphs = &mut rig.state().graphs;
        let _ = graphs.serve(&compiler, 0, &mut poster);
        let told: Vec<_> = graphs.take_without_room().collect();
        let expected = (lost == bound).then_some(crate::graphs::OutputWithoutRoom {
            output,
            pass,
            images: bound,
        });
        assert_eq!(told, expected.into_iter().collect::<Vec<_>>(), "{lost}");
        assert_eq!(said(&mut rig), (lost, "draws".to_owned()));
    }
    let _ = outcome.begin(form, || false);
    outcome.gathered();
    outcome.tapes().taken_back_for_tests(None);
    assert_eq!(said(&mut rig), (0, String::new()), "an image left");
}

/// `render_graph.output.list` says the device and the contributions of each output. Fault seen
/// failing: the device of an output and its contributions missing from the list.
#[test]
fn output_list_says_device_and_contributions() {
    let mut rig = Rig::new(false, 0);
    let list: OutputList = rig.call("render_graph.output.list", "{}");
    let [entry] = list.outputs.as_slice() else {
        panic!("one output: {list:?}");
    };
    assert_eq!(entry.contributions, 1);
    assert_eq!(entry.passes, 2);
    assert_eq!(entry.shape_key.len(), 16);
}

/// `render_graph.graph.get` says as much as `detail` asks: the summary alone by default, the
/// passes with `passes`, their cuts and the resources with `full`. Fault seen failing: one
/// answer whatever the detail, the resources of a form never said.
#[test]
fn graph_get_follows_its_detail() {
    let mut rig = Rig::new(false, 0);
    let summary: GraphResult = rig.call("render_graph.graph.get", &rig.args(""));
    assert_eq!((summary.pass_count, summary.passes.len()), (2, 0));
    assert!(summary.memory.region_arena_bytes > 0);
    let passes: GraphResult = rig.call(
        "render_graph.graph.get",
        &rig.args(",\"detail\":\"passes\""),
    );
    assert_eq!(passes.passes.len(), 2);
    assert!(passes.passes.iter().all(|pass| pass.cuts.is_empty()));
    assert!(
        passes.passes.iter().all(|pass| !pass.uses.is_empty()),
        "the uses of each pass, as the detail `passes` says"
    );
    assert!(passes.resources.is_empty());
    let full: GraphResult = rig.call("render_graph.graph.get", &rig.args(",\"detail\":\"full\""));
    assert!(full.passes.iter().any(|pass| !pass.cuts.is_empty()));
    assert_eq!(full.resources.len(), 2);
}

/// `render_graph.graph.check` replays the form in place: a right form finds nothing; an unknown
/// output is refused by its code. Fault seen failing: the replay of another output's form.
#[test]
fn graph_check_replays_the_form_in_place() {
    let mut rig = Rig::new(false, 0);
    let checked: super::set::CheckResult = rig.call("render_graph.graph.check", &rig.args(""));
    assert!(checked.findings.is_empty(), "{checked:?}");
    assert_eq!(
        rig.refusal("render_graph.graph.check", "{\"output\":\"9v9\"}"),
        Some(crate::codes::UNKNOWN_OUTPUT)
    );
}

/// `render_graph.pass.list` says each pass, its contribution, queue, units, what the last image
/// did with it and the words of its tape, without its details. Fault seen failing: the words of
/// the tape and the contribution missing; the details of every pass in a list.
#[test]
fn pass_list_says_what_each_pass_did() {
    let mut rig = Rig::new(false, 1);
    let list: PassList = rig.call("render_graph.pass.list", &rig.args(""));
    assert_eq!(list.passes.len(), 2);
    for pass in &list.passes {
        assert_eq!((pass.contribution, pass.queue.as_str()), (1, "main"));
        assert_eq!(pass.last, "recorded");
        assert!(pass.tape_words > 0, "{pass:?}");
        assert!(pass.uses.is_empty() && pass.stamp.is_empty());
    }
}

/// `render_graph.pass.get` names its pass by `pass` and says its uses, its cuts, its group and
/// its stamp; an unknown pass is refused. Fault seen failing: the argument named `name`, the
/// stamp and the group missing.
#[test]
fn pass_get_says_uses_cuts_group_and_stamp() {
    let mut rig = Rig::new(true, 1);
    let glow: PassEntry = rig.call("render_graph.pass.get", &rig.args(",\"pass\":\"glow\""));
    assert_eq!(glow.name, "glow");
    assert_eq!(glow.uses.len(), 1);
    assert_eq!(glow.group, ["glow"]);
    assert_eq!(glow.stamp, format!("{:016x}", 1));
    assert_eq!(
        rig.refusal("render_graph.pass.get", &rig.args(",\"pass\":\"none\"")),
        Some(crate::codes::UNKNOWN_RESOURCE)
    );
}

/// `render_graph.pass.disable` and `render_graph.pass.enable` switch an optional pass by
/// `pass`, and refuse one that is not optional. Fault seen failing: a pass not optional
/// switched off, the output losing its image.
#[test]
fn pass_enable_and_disable_switch_an_optional_pass() {
    let mut rig = Rig::new(true, 0);
    let off: Switched = rig.call("render_graph.pass.disable", &rig.args(",\"pass\":\"glow\""));
    assert!(off.off);
    let on: Switched = rig.call("render_graph.pass.enable", &rig.args(",\"pass\":\"glow\""));
    assert!(!on.off);
    assert_eq!(
        rig.refusal(
            "render_graph.pass.disable",
            &rig.args(",\"pass\":\"clear\"")
        ),
        Some(crate::codes::NOT_OPTIONAL)
    );
}

/// `render_graph.resource.list` says each resource's kind, description, life and place;
/// `render_graph.resource.get`, by `resource`, its uses. Fault seen failing: the description
/// and the uses of a resource missing; the argument named `name`.
#[test]
fn resource_list_and_get_say_kind_description_and_uses() {
    let mut rig = Rig::new(false, 0);
    let list: ResourceListResult = rig.call("render_graph.resource.list", &rig.args(""));
    let scene = list
        .resources
        .iter()
        .find(|resource| resource.name == "scene")
        .unwrap_or_else(|| panic!("the scene: {list:?}"));
    assert_eq!(scene.kind, "transient");
    assert!(scene.description.starts_with("texture"));
    assert!(scene.place.is_some());
    let window: ResourceEntry = rig.call(
        "render_graph.resource.get",
        &rig.args(",\"resource\":\"window\""),
    );
    assert_eq!(window.kind, "imported");
    assert_eq!(window.uses.len(), 1, "{window:?}");
}

/// `render_graph.memory.get` without an output says every device and every output; with one,
/// that output alone, its transients by range. Fault seen failing: an output required, the
/// arena of the device never said.
#[test]
fn memory_get_says_devices_or_one_output() {
    let mut rig = Rig::new(false, 0);
    let all: MemoryResult = rig.call("render_graph.memory.get", "{}");
    assert_eq!((all.devices.len(), all.outputs.len()), (1, 1));
    let one: MemoryResult = rig.call("render_graph.memory.get", &rig.args(""));
    assert!(one.devices.is_empty());
    let [output] = one.outputs.as_slice() else {
        panic!("one output: {one:?}");
    };
    assert_eq!(output.ranges.len(), 1, "the scene");
    assert!(output.lower_bound > 0);
}

/// `render_graph.timing.read` says the times of the processor of the three nodes of each image
/// played, the newest first, at most `images`. Fault seen failing: no time at all until the
/// times of the card are read back.
#[test]
fn timing_read_says_the_times_of_the_three_nodes() {
    let mut rig = Rig::new(false, 3);
    let all: TimingResult = rig.call("render_graph.timing.read", &rig.args(""));
    assert_eq!(all.images.len(), 3);
    assert!(
        all.images
            .windows(2)
            .all(|pair| pair[0].image > pair[1].image)
    );
    assert!(
        all.images
            .iter()
            .all(|image| image.plan_ns > 0 || image.gather_ns > 0)
    );
    // Played by hand, no conductor numbered them.
    for image in &all.images {
        assert!(image.card.image.is_none() && image.card.card_why.is_some());
    }
    let two: TimingResult = rig.call("render_graph.timing.read", &rig.args(",\"images\":2"));
    assert_eq!(two.images.len(), 2);
}

/// `render_graph.timing.read` and `render_graph.pass.get` give the times of the card of the images, each
/// joined to its own by the number the conductor gave it, and say why one has none. Faults to see
/// failing: no time ever; the times of one image given to another; an absent time without a reason.
#[test]
fn the_times_of_the_card_come_with_their_image() {
    let mut rig = Rig::new(false, 0);
    let numbered = |number| NumberedImage {
        output: 2,
        generation: 1,
        number: FrameIndex(number),
    };
    let device = Arc::clone(&rig.device);
    let state = rig.state();
    let id = state.graphs.outputs().next().map(|(id, _)| id);
    let image = id
        .and_then(|id| state.graphs.image(id))
        .unwrap_or_else(|| panic!("the image of the output"));
    let names: Vec<String> = image
        .form()
        .pass_names()
        .map(|name| name.as_str().to_owned())
        .collect();
    let labels: Vec<_> = names
        .iter()
        .map(|name| t3dd_collections::intern(name).unwrap_or_else(|error| panic!("{error:?}")))
        .collect();
    for number in [40, 41, 42] {
        let _ = play_as(&image, Some(numbered(number)), &device, false);
    }
    drop(image);
    let time = |number, ran: &[t3dd_collections::NameId]| {
        time_image(&device, numbered(number), ran)
            .unwrap_or_else(|error| panic!("the times: {error}"));
    };
    // The first image ran its first pass alone; the last is still on the card.
    time(40, &labels[..1]);
    let args = rig.args(&format!(",\"pass\":\"{}\"", names[1]));
    let pass: PassEntry = rig.call("render_graph.pass.get", &args);
    assert_eq!(pass.card_why.as_deref(), Some(crate::commands::NOT_RUN));
    time(41, &labels);
    let read: TimingResult = rig.call("render_graph.timing.read", &rig.args(""));
    let [late, second, first] = &read.images[..] else {
        panic!("three images: {read:?}");
    };
    let passes = |entry: &crate::card::CardEntry| -> Vec<String> {
        entry.passes.iter().map(|held| held.pass.clone()).collect()
    };
    assert_eq!((late.image, late.card.image), (42, Some(42)));
    assert!(late.card.passes.is_empty() && late.card.card_why.is_some());
    assert_eq!(passes(&second.card), names);
    assert_eq!(passes(&first.card), names[..1]);
    for timed in [first, second] {
        assert_eq!(timed.card.image, Some(timed.image));
        assert!(timed.card.card_ns.is_some() && timed.card.card_why.is_none());
    }
    let mut times = |name: &str| {
        let args = rig.args(&format!(",\"pass\":\"{name}\""));
        let pass: PassEntry = rig.call("render_graph.pass.get", &args);
        assert_eq!(pass.card_ns.is_empty(), pass.card_why.is_some(), "{pass:?}");
        pass.card_ns.len()
    };
    assert_eq!((times(&names[0]), times(&names[1])), (2, 1));
}

/// A pass without a time says why: the reason of the image that ran it, before that of a newer image;
/// not run when the images timed ran without it, even while the newest is still on the card; else the
/// reason of the newest image. Fault seen failing: the reason of the newest image given each time.
#[test]
fn a_pass_without_a_time_says_its_own_reason() {
    use crate::card::{CardEntry, CardPassEntry};
    use t3dd_gpu::Untimed;
    let image = |passes: &[(&str, Option<u64>)], why: Option<&str>| CardEntry {
        passes: passes
            .iter()
            .map(|&(pass, card_ns)| CardPassEntry {
                pass: pass.to_owned(),
                card_ns,
                untimed: card_ns.is_none().then_some(Untimed::InsideRenderPass),
            })
            .collect(),
        card_why: why.map(str::to_owned),
        ..CardEntry::default()
    };
    let late = || image(&[], Some("late"));
    let without = || image(&[("other", Some(3))], None);
    let untimed = || image(&[("other", Some(3)), ("draw", None)], None);
    let read = |cards: &[CardEntry]| {
        let (times, why) = crate::commands::pass_times(cards, "draw");
        assert!(times.is_empty());
        why.unwrap_or_default()
    };
    assert_eq!(read(&[late(), without()]), crate::commands::NOT_RUN);
    assert_eq!(
        read(&[late(), without(), untimed()]),
        Untimed::InsideRenderPass.why()
    );
    assert_eq!(read(&[late(), image(&[], Some("lost"))]), "late");
    assert_eq!(read(&[]), crate::commands::NOT_RUN);
}

/// An image says the reason the card gave for the passes it did not time, each with its word: that of the
/// passes asked first, that of another pass only when the image has no time. Fault seen failing: one
/// sentence for both reasons, which tells neither.
#[test]
fn an_image_says_why_the_card_did_not_time_its_passes() {
    use crate::card::CardEntry;
    use t3dd_gpu::{CardImage, CardPass, Untimed};
    let image = |gpu_ns, passes: &[(&str, Option<Untimed>)]| CardImage {
        image: t3dd_gpu::NumberedImage {
            output: 1,
            generation: 1,
            number: FrameIndex(7),
        },
        gpu_ns,
        passes: passes
            .iter()
            .map(|&(name, untimed)| CardPass {
                name: t3dd_collections::intern(name).unwrap_or_else(|error| panic!("{error:?}")),
                gpu_ns: untimed.is_none().then_some(3),
                untimed,
            })
            .collect(),
    };
    let (inside, whole) = (Untimed::InsideRenderPass, Untimed::WholeSubmission);
    let held = image(Some(3), &[("first", None), ("second", Some(inside))]);
    let entry = CardEntry::of(&held, |_| true);
    let said: Vec<_> = entry.passes.iter().map(|pass| pass.untimed).collect();
    assert_eq!(said, [None, Some(inside)]);
    assert_eq!(entry.card_why.as_deref(), Some(inside.why()));
    assert_eq!(CardEntry::of(&held, |name| name == "first").card_why, None);
    let lost = image(None, &[("first", None), ("second", Some(whole))]);
    let entry = CardEntry::of(&lost, |name| name == "first");
    assert_eq!(entry.card_why.as_deref(), Some(whole.why()));
}

/// `render_graph.stats.read` names each count, those of the compilations with them. Fault seen
/// failing: the counts a list of numbers in an order the caller had to know.
#[test]
fn stats_read_names_each_count() {
    let mut rig = Rig::new(false, 2);
    let stats: StatsResult = rig.call("render_graph.stats.read", &rig.args(""));
    assert_eq!(stats.counts.images, 2);
    assert_eq!(
        stats.counts.recorded + stats.counts.kept,
        4,
        "two passes at each image, recorded or taken back"
    );
    assert_eq!(stats.counts.compiled, 1);
}

/// `render_graph.stats.read` names the last pass at fault and why, and counts it; both words are
/// empty while none failed. Fault seen failing: the fault counted, its pass or its code left empty.
#[test]
fn stats_read_names_the_last_pass_at_fault() {
    let mut rig = Rig::new(false, 1);
    let stats: StatsResult = rig.call("render_graph.stats.read", &rig.args(""));
    let counts = &stats.counts;
    assert_eq!(
        (
            counts.last_fault_pass.as_str(),
            counts.last_fault_code.as_str()
        ),
        ("", "")
    );
    let mut rig = Rig::of(1, |opened| {
        let window = crate::nodes_tests::target(&opened.device).0;
        at_fault(window, &crate::version::VersionCell::new())
    });
    let compiler = rig.scheduler.graph_compiler();
    let _ = rig
        .state()
        .graphs
        .serve(&compiler, 0, &mut FakePoster::default());
    let stats: StatsResult = rig.call("render_graph.stats.read", &rig.args(""));
    let counts = &stats.counts;
    assert_eq!(counts.faults, 1);
    assert_eq!(counts.last_fault_pass, "clear");
    assert_eq!(counts.last_fault_code, "render_graph.unknown_resource");
}

/// `render_graph.policy.list` says each line as fields, the device filtered by `device`;
/// `render_graph.policy.set` forces a line and refuses a key on a kind of one line. Fault seen
/// failing: a line a text to cut; a key taken and ignored.
#[test]
fn policy_list_and_set_say_and_force_a_line() {
    let mut rig = Rig::new(false, 0);
    let list: PolicyList = rig.call("render_graph.policy.list", "{}");
    let device = list
        .lines
        .first()
        .map_or_else(|| panic!("a line"), |line| line.device);
    assert!(list.lines.iter().all(|line| line.how == "unmeasured"));
    let none: PolicyList = rig.call(
        "render_graph.policy.list",
        &format!("{{\"device\":{}}}", device + 1),
    );
    assert!(none.lines.is_empty());
    let forced: PolicyList = rig.call(
        "render_graph.policy.set",
        &format!("{{\"device\":{device},\"kind\":\"cuts\",\"choice\":\"coarse\"}}"),
    );
    assert_eq!(
        forced.lines.first().map(|line| line.how.as_str()),
        Some("forced")
    );
    assert_eq!(
        rig.refusal(
            "render_graph.policy.set",
            &format!(
                "{{\"device\":{device},\"kind\":\"cuts\",\"key\":\"a\",\"choice\":\"coarse\"}}"
            ),
        ),
        Some(t3dd_command::codes::INVALID_ARGUMENTS)
    );
}

/// `render_graph.memory.trim` gives back what the forms in place do not need: nothing, when
/// the arena is the size of its form. Fault seen failing: an arena given back under its form.
#[test]
fn memory_trim_gives_back_only_what_no_form_needs() {
    let mut rig = Rig::new(false, 0);
    let trimmed: Trimmed = rig.call("render_graph.memory.trim", "{}");
    assert_eq!(trimmed.bytes, 0);
}

/// `render_graph.status` says the compilation in flight of an output: its state, its priority, its
/// ticket as `module.background.list` shows it, and an age that grows. Fault seen failing: the
/// status of the form in place alone, the work in flight unsaid.
#[test]
fn status_says_the_compilation_in_flight() {
    let mut rig = Rig::new(false, 0);
    let at_rest: StatusResult = rig.call("render_graph.status", "{}");
    assert_eq!(at_rest.outputs[0].compilation.state, "idle");
    let mut poster = FakePoster::default();
    assert_eq!(rig.demand(500, &mut poster), 1);
    let ticket = poster.posted[0].ticket;
    let first: StatusResult = rig.call("render_graph.status", "{}");
    let compilation = &first.outputs[0].compilation;
    assert_eq!(compilation.state, "in_flight");
    assert_eq!(compilation.priority, "interactive");
    assert_eq!(
        (compilation.ticket_case, compilation.ticket_sequence),
        (ticket.case(), ticket.sequence())
    );
    assert!(!compilation.waiting && !compilation.cancel_asked);
    let grown = t3dd_base::test_support::until_within(
        t3dd_base::test_support::TEST_RUN_LIMIT,
        t3dd_base::test_support::TEST_PAUSE,
        &mut || {
            let later: StatusResult = rig.call("render_graph.status", "{}");
            later.outputs[0].compilation.age_ms > compilation.age_ms
        },
    );
    assert!(grown, "its age grows");
}

/// `render_graph.stats.read` counts the compilations posted, cancelled, interrupted and refused,
/// and the time of the last one. Fault seen failing: a count never raised.
#[test]
fn stats_read_counts_posted_cancelled_interrupted_and_refused() {
    let mut rig = Rig::new(false, 0);
    let compiler = rig.scheduler.graph_compiler();
    let mut poster = FakePoster::default();
    // Posted, then cancelled at rest by a newer demand.
    assert_eq!(rig.demand(500, &mut poster), 1);
    assert_eq!(rig.demand(600, &mut poster), 0);
    let (ticket, work) = poster
        .cancelled
        .pop()
        .unwrap_or_else(|| panic!("the work cancelled"));
    let _ = rig
        .state()
        .graphs
        .compile_ended(ticket, CompileEnd::Cancelled(work), &compiler, 0);
    // Posted again, then interrupted.
    let id = rig
        .state()
        .graphs
        .outputs()
        .next()
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("the output"));
    assert_eq!(
        rig.state().graphs.serve(&compiler, 0, &mut poster).posted,
        1
    );
    let ticket = poster.posted[0].ticket;
    let _ = rig
        .state()
        .graphs
        .compile_ended(ticket, CompileEnd::Interrupted, &compiler, 0);
    // A demand refused, twice tried, counted once.
    poster.posted.clear();
    poster.refuse = Some(t3dd_tasks::codes::JOB_TABLE_FULL);
    assert_eq!(rig.demand(700, &mut poster), 0);
    let due = rig
        .state()
        .graphs
        .next_due()
        .unwrap_or_else(|| panic!("a delay"));
    let _ = rig.state().graphs.serve(&compiler, due, &mut poster);
    assert_eq!(poster.asked, 4);
    let facts = rig
        .state()
        .graphs
        .output_facts(id)
        .unwrap_or_else(|| panic!("the output"));
    assert!(facts.last_compile_ns > 0, "the time of the first form");
    let stats: StatsResult = rig.call("render_graph.stats.read", &rig.args(""));
    let counts = &stats.counts;
    assert_eq!(counts.compilations_posted, 3, "{counts:?}");
    assert_eq!(counts.compilations_cancelled, 1);
    assert_eq!(counts.compilations_interrupted, 1);
    assert_eq!(counts.compilations_refused_to_post, 1);
}
