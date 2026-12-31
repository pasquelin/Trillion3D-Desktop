//! The measures the debugging shows, one line each, by section: what a line is called, the name it
//! has for a command, what it says, the command it is read by and the setting it hangs on. The one
//! table: the panel, the search, the commands and the reading all go through it.

use serde_json::{Value, json};

use crate::labels::Label;

/// How the number of a line is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Images a second.
    ImagesPerSecond,
    /// Times a second.
    Hertz,
    /// A time, its number in milliseconds.
    Millis,
    /// A size, its number in bytes.
    Bytes,
    /// A count.
    Count,
    /// Words, as the engine gives them.
    Words,
}

/// A section of the panel, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Section {
    Image,
    Work,
    Steps,
    Memory,
    Scene,
    Threads,
    Device,
}

impl Section {
    /// Fixed (structure): every section, in the order of the panel.
    pub(crate) const ALL: [Self; 7] = [
        Self::Image,
        Self::Work,
        Self::Steps,
        Self::Memory,
        Self::Scene,
        Self::Threads,
        Self::Device,
    ];

    /// Its title.
    pub(crate) const fn title(self) -> Label {
        match self {
            Self::Image => Label::DebugSectionImage,
            Self::Work => Label::DebugSectionWork,
            Self::Steps => Label::DebugSectionSteps,
            Self::Memory => Label::DebugSectionMemory,
            Self::Scene => Label::DebugSectionScene,
            Self::Threads => Label::DebugSectionThreads,
            Self::Device => Label::DebugSectionDevice,
        }
    }

    /// Its name for a command.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Work => "work",
            Self::Steps => "steps",
            Self::Memory => "memory",
            Self::Scene => "scene",
            Self::Threads => "threads",
            Self::Device => "device",
        }
    }
}

/// A line of the panel, its rank its place in [`ROWS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Row {
    Rate,
    ScreenRate,
    ImageTime,
    WorstTime,
    Delay,
    Lost,
    InFlight,
    View,
    Processor,
    ProcessorWait,
    Card,
    SlowestStep,
    ProcessMemory,
    CardMemory,
    CardBudget,
    Textures,
    Buffers,
    Objects,
    Triangles,
    Building,
    DrawCalls,
    Lights,
    Shadows,
    GeometryPool,
    TexturePool,
    Workers,
    Asleep,
    CardName,
    Api,
    Mode,
    Size,
    Fault,
    OwnCost,
}

/// Fixed (structure): the lines of the panel.
pub(crate) const ROW_COUNT: usize = Row::OwnCost as usize + 1;

/// What a line is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowSpec {
    pub(crate) row: Row,
    pub(crate) section: Section,
    /// Its name for a command and for a search by the technical name.
    pub(crate) key: &'static str,
    pub(crate) unit: Unit,
    /// Its name in plain words, and the sentence of its bubble.
    pub(crate) name: Label,
    pub(crate) says: Label,
    /// The command that reads its detail, played by a click on it: observing commands alone.
    pub(crate) command: &'static str,
    /// The setting it hangs on, opened by its button.
    pub(crate) setting: Option<&'static str>,
    /// Whether the engine publishes it: else it reads « -- » and its bubble says so.
    pub(crate) published: bool,
}

/// A line the engine publishes.
const fn row(
    (row, section, key): (Row, Section, &'static str),
    unit: Unit,
    (name, says): (Label, Label),
    command: &'static str,
    setting: Option<&'static str>,
) -> RowSpec {
    RowSpec {
        row,
        section,
        key,
        unit,
        name,
        says,
        command,
        setting,
        published: true,
    }
}

/// A line the engine does not publish yet: its place, held.
const fn awaited(
    id: (Row, Section, &'static str),
    unit: Unit,
    words: (Label, Label),
    command: &'static str,
) -> RowSpec {
    RowSpec {
        published: false,
        ..row(id, unit, words, command, None)
    }
}

/// Fixed (format): the commands the lines are read by, as the engine names them.
pub(crate) const MEASURES: &str = "debug_panel.status";
/// Fixed (format): as [`MEASURES`]: the history of the images.
pub(crate) const HISTORY: &str = "frame.history.read";
/// Fixed (format): as [`MEASURES`]: the times of the steps on the graphics card.
pub(crate) const TIMING: &str = "gpu.timing.get";
/// Fixed (format): as [`MEASURES`]: the display of the images.
pub(crate) const PRESENT: &str = "present.status";
/// Fixed (format): as [`MEASURES`]: the memory of the graphics card.
pub(crate) const CARD_MEMORY: &str = "gpu.memory.status";
/// Fixed (format): as [`MEASURES`]: the scene of the renderer.
pub(crate) const RENDER: &str = "render.status";
/// Fixed (format): as [`MEASURES`]: the meshes of the scene.
pub(crate) const MESHES: &str = "render.mesh.list";
/// Fixed (format): as [`MEASURES`]: the graph of the steps of an image.
pub(crate) const GRAPH: &str = "render_graph.status";
/// Fixed (format): as [`MEASURES`]: the threads of the engine.
pub(crate) const TASKS: &str = "task.status";
/// Fixed (format): as [`MEASURES`]: the graphics cards of the machine.
pub(crate) const ADAPTERS: &str = "gpu.adapter.list";
/// Fixed (format): as [`MEASURES`]: the windows of the graphics card, one of which is captured.
pub(crate) const SURFACES: &str = "gpu.surface.list";
/// Fixed (format): the command that writes the last image of a window in a file.
pub(crate) const CAPTURE: &str = "gpu.surface.export";
/// Fixed (format): the command that gives the lines of the panel, the cost of its own included.
const OWN: &str = "editor.debug.get";

/// Fixed (structure): every line, in the order of the panel, that of [`Row`].
pub(crate) const ROWS: [RowSpec; ROW_COUNT] = {
    use Label as L;
    use Section as S;
    use Unit as U;
    [
        row(
            (Row::Rate, S::Image, "images_per_second"),
            U::ImagesPerSecond,
            (L::DebugRate, L::DebugRateHelp),
            MEASURES,
            Some("editor.debug.image_unit"),
        ),
        row(
            (Row::ScreenRate, S::Image, "screen_hz"),
            U::Hertz,
            (L::DebugScreenRate, L::DebugScreenRateHelp),
            PRESENT,
            None,
        ),
        row(
            (Row::ImageTime, S::Image, "image_ms"),
            U::Millis,
            (L::DebugImageTime, L::DebugImageTimeHelp),
            HISTORY,
            Some("editor.chart.readout_late_periods"),
        ),
        row(
            (Row::WorstTime, S::Image, "worst_ms"),
            U::Millis,
            (L::DebugWorstTime, L::DebugWorstTimeHelp),
            HISTORY,
            None,
        ),
        row(
            (Row::Delay, S::Image, "delay_ms"),
            U::Millis,
            (L::DebugDelay, L::DebugDelayHelp),
            HISTORY,
            Some("present.images_in_flight"),
        ),
        row(
            (Row::Lost, S::Image, "images_lost"),
            U::Count,
            (L::DebugLost, L::DebugLostHelp),
            PRESENT,
            None,
        ),
        row(
            (Row::InFlight, S::Image, "images_in_flight"),
            U::Count,
            (L::DebugInFlight, L::DebugInFlightHelp),
            PRESENT,
            Some("present.images_in_flight"),
        ),
        row(
            (Row::View, S::Image, "view"),
            U::Words,
            (L::DebugView, L::DebugViewHelp),
            MEASURES,
            None,
        ),
        row(
            (Row::Processor, S::Work, "cpu_ms"),
            U::Millis,
            (L::DebugProcessor, L::DebugProcessorHelp),
            HISTORY,
            Some("editor.chart.readout_near_budget"),
        ),
        row(
            (Row::ProcessorWait, S::Work, "cpu_wait_ms"),
            U::Millis,
            (L::DebugProcessorWait, L::DebugProcessorWaitHelp),
            HISTORY,
            None,
        ),
        row(
            (Row::Card, S::Work, "gpu_ms"),
            U::Millis,
            (L::DebugCard, L::DebugCardHelp),
            TIMING,
            Some("editor.chart.readout_near_budget"),
        ),
        row(
            (Row::SlowestStep, S::Steps, "slowest_step"),
            U::Words,
            (L::DebugSlowest, L::DebugSlowestHelp),
            TIMING,
            Some("gpu.timing.scopes"),
        ),
        row(
            (Row::ProcessMemory, S::Memory, "ram_bytes"),
            U::Bytes,
            (L::DebugRam, L::DebugRamHelp),
            "memory.status",
            None,
        ),
        row(
            (Row::CardMemory, S::Memory, "gpu_bytes"),
            U::Bytes,
            (L::DebugCardMemory, L::DebugCardMemoryHelp),
            CARD_MEMORY,
            Some("gpu.memory.warning_permille"),
        ),
        row(
            (Row::CardBudget, S::Memory, "gpu_budget_bytes"),
            U::Bytes,
            (L::DebugCardBudget, L::DebugCardBudgetHelp),
            CARD_MEMORY,
            None,
        ),
        row(
            (Row::Textures, S::Memory, "textures"),
            U::Count,
            (L::DebugTextures, L::DebugTexturesHelp),
            CARD_MEMORY,
            None,
        ),
        row(
            (Row::Buffers, S::Memory, "buffers"),
            U::Count,
            (L::DebugBuffers, L::DebugBuffersHelp),
            CARD_MEMORY,
            None,
        ),
        row(
            (Row::Objects, S::Scene, "objects"),
            U::Count,
            (L::DebugObjects, L::DebugObjectsHelp),
            RENDER,
            None,
        ),
        row(
            (Row::Triangles, S::Scene, "triangles"),
            U::Count,
            (L::DebugTriangles, L::DebugTrianglesHelp),
            MESHES,
            None,
        ),
        row(
            (Row::Building, S::Scene, "meshes_waiting"),
            U::Count,
            (L::DebugBuilding, L::DebugBuildingHelp),
            RENDER,
            None,
        ),
        awaited(
            (Row::DrawCalls, S::Scene, "draw_calls"),
            U::Count,
            (L::DebugDrawCalls, L::DebugDrawCallsHelp),
            RENDER,
        ),
        awaited(
            (Row::Lights, S::Scene, "lights"),
            U::Count,
            (L::DebugLights, L::DebugLightsHelp),
            RENDER,
        ),
        awaited(
            (Row::Shadows, S::Scene, "shadow_pages"),
            U::Count,
            (L::DebugShadows, L::DebugShadowsHelp),
            RENDER,
        ),
        awaited(
            (Row::GeometryPool, S::Scene, "geometry_pool_bytes"),
            U::Bytes,
            (L::DebugGeometryPool, L::DebugGeometryPoolHelp),
            RENDER,
        ),
        awaited(
            (Row::TexturePool, S::Scene, "texture_pool_bytes"),
            U::Bytes,
            (L::DebugTexturePool, L::DebugTexturePoolHelp),
            RENDER,
        ),
        row(
            (Row::Workers, S::Threads, "threads"),
            U::Count,
            (L::DebugWorkers, L::DebugWorkersHelp),
            TASKS,
            None,
        ),
        row(
            (Row::Asleep, S::Threads, "threads_asleep"),
            U::Count,
            (L::DebugAsleep, L::DebugAsleepHelp),
            TASKS,
            None,
        ),
        row(
            (Row::CardName, S::Device, "gpu_name"),
            U::Words,
            (L::DebugCardName, L::DebugCardNameHelp),
            ADAPTERS,
            None,
        ),
        row(
            (Row::Api, S::Device, "gpu_api"),
            U::Words,
            (L::DebugApi, L::DebugApiHelp),
            ADAPTERS,
            None,
        ),
        row(
            (Row::Mode, S::Device, "present_mode"),
            U::Words,
            (L::DebugMode, L::DebugModeHelp),
            PRESENT,
            Some("present.mode"),
        ),
        row(
            (Row::Size, S::Device, "image_size"),
            U::Words,
            (L::DebugSize, L::DebugSizeHelp),
            MEASURES,
            None,
        ),
        row(
            (Row::Fault, S::Device, "last_fault"),
            U::Words,
            (L::DebugFault, L::DebugFaultHelp),
            GRAPH,
            None,
        ),
        row(
            (Row::OwnCost, S::Device, "own_ms"),
            U::Millis,
            (L::DebugOwnCost, L::DebugOwnCostHelp),
            OWN,
            Some("editor.debug.refresh_ms"),
        ),
    ]
};

/// The arguments that give the detail of a line by its command `command`, in JSON: the last image
/// for those that read images, `last` the number of the last record of their history, of the stage
/// `output` once it is known.
pub(crate) fn args_of(command: &str, last: Option<u64>, output: Option<u64>) -> String {
    match command {
        HISTORY => history_args(last.map(|last| last.saturating_sub(1)), output),
        TIMING => timing_args(1, output).to_string(),
        _ => String::from("{}"),
    }
}

/// The arguments that read the images of the stage `output` past the record `after` of their
/// history; of the stage that sets the phase while none is known.
pub(crate) fn history_args(after: Option<u64>, output: Option<u64>) -> String {
    let mut args = json!({"kind": "image"});
    if let Some(after) = after {
        args["after"] = after.into();
    }
    if let Some(output) = output {
        // By its number in words: a stage is asked there by its name too.
        args["output"] = output.to_string().into();
    }
    args.to_string()
}

/// The arguments that read the times of the card of the last `images` images of the stage `output`;
/// of every stage while none is known.
pub(crate) fn timing_args(images: u32, output: Option<u64>) -> Value {
    let mut args = json!({"images": images});
    if let Some(output) = output {
        args["output"] = output.into();
    }
    args
}

impl Row {
    /// The line of rank `rank`.
    pub(crate) fn of_rank(rank: u8) -> Option<&'static RowSpec> {
        ROWS.get(usize::from(rank))
    }

    /// Its rank.
    pub(crate) const fn rank(self) -> usize {
        self as usize
    }
}
