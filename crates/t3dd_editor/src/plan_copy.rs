//! The copies between the bridge's readings and steps (F35, F36) and the types of the plans of
//! `t3dd_platform` (`docs/design/presentation.md` 16.16 (c), 16.17 (d)): field for field, nothing
//! computed, nothing allocated.
//!
//! Written once: the plans the editor hands to the bridge (`system_buttons.rs`) use them, and the
//! test binary of the buttons of the bridge, which drives the bridge with the same real plans,
//! takes this file as a module of its own (`#[path]` in `crates/t3dd_metal_bridge/tests/
//! window_buttons.rs`, `docs/design/gpu.md` amendment 53). It therefore names only the bridge and
//! `t3dd_platform`, never the editor.

use t3dd_metal_bridge::{
    BarRead, BarValues, ContentIn, GiveBackRead, HeadBack, HeadRead, HeadStep, HeadWrite,
    HeldBarRead, PlaceNumbers, TitleBarRead, TitleBarStep, TitleBarWrite, UnheldWhy,
};
use t3dd_platform::{
    BarWindowReading, ContentPlace, DetachedBarReading, DetachedBarValues, GiveBackReading,
    HeadDecision, HeadReadBack, HeadReading, HeldBarReading, TitleBarDecision, TitleBarReading,
    TitleBarWriting,
};

/// The bridge's reading of a title bar, copied for the plan.
pub(crate) fn title_bar_reading(read: &TitleBarRead) -> TitleBarReading {
    TitleBarReading {
        window_pt: read.window_pt,
        container_pt: read.container_pt,
        container_in_frame_pt: read.container_in_frame_pt,
        buttons_pt: read.buttons_pt,
    }
}

/// The plan's writing of a title bar, copied for the bridge.
pub(crate) fn title_bar_write(write: TitleBarWriting) -> TitleBarWrite {
    TitleBarWrite {
        container_pt: write.container_pt,
        origins_pt: write.origins_pt,
    }
}

/// The plan's decision on the first reading of a title bar, copied for the bridge.
pub(crate) fn title_bar_step(decision: TitleBarDecision) -> TitleBarStep {
    match decision {
        TitleBarDecision::Refused => TitleBarStep::Refused,
        TitleBarDecision::OtherForm => TitleBarStep::OtherForm,
        TitleBarDecision::Keep => TitleBarStep::Keep,
        TitleBarDecision::Write { write, before } => TitleBarStep::Write {
            write: title_bar_write(write),
            before: PlaceNumbers {
                height_pt: before.height_pt,
                from_right: before.from_right,
                offsets_pt: before.offsets_pt,
            },
        },
    }
}

/// The bridge's values of the detached bar, copied for the plan.
fn bar_values(values: BarValues) -> DetachedBarValues {
    DetachedBarValues {
        hidden: values.hidden,
        ignores_mouse: values.ignores_mouse,
    }
}

/// The plan's values of the detached bar, copied for the bridge.
fn bar_values_back(values: DetachedBarValues) -> BarValues {
    BarValues {
        hidden: values.hidden,
        ignores_mouse: values.ignores_mouse,
    }
}

/// The bridge's reading of the head in full screen, copied for the plan.
pub(crate) fn head_reading(read: &HeadRead) -> HeadReading {
    HeadReading {
        window_pt: read.window_pt,
        system_buttons_pt: read.system_buttons_pt,
        buttons_pt: read.buttons_pt,
        made: read.made,
        minimise_enabled: read.minimise_enabled,
        covered: read.covered,
        bar: match read.bar {
            BarRead::Guarded(values) => DetachedBarReading::Guarded(bar_values(values)),
            BarRead::NotFound => DetachedBarReading::NotFound,
            BarRead::InWindow => DetachedBarReading::InWindow,
        },
        held_bar: match read.held_bar {
            HeldBarRead::None => HeldBarReading::None,
            HeldBarRead::Held {
                same_window,
                same_content,
                kept,
            } => HeldBarReading::Held {
                same_window,
                same_content,
                kept: bar_values(kept),
            },
        },
    }
}

/// The plan's decision on the first reading of the head, copied for the bridge.
pub(crate) fn head_step(decision: HeadDecision) -> HeadStep {
    match decision {
        HeadDecision::Refused => HeadStep::Refused,
        HeadDecision::NoSystemGap => HeadStep::Unheld(UnheldWhy::NoSystemGap),
        HeadDecision::Keep => HeadStep::Keep,
        HeadDecision::Write(write) => HeadStep::Write(HeadWrite {
            origins_pt: write.origins_pt,
            raise: write.raise,
            grey_minimise: write.grey_minimise,
            hide_bar: write.hide_bar,
            keep_bar: write.keep_bar.map(bar_values_back),
            give_back_held: write.give_back_held,
        }),
    }
}

/// The bridge's reading back of the head, copied for the plan.
pub(crate) fn head_read_back(back: &HeadBack) -> HeadReadBack {
    HeadReadBack {
        buttons_pt: back.buttons_pt,
        covered: back.covered,
    }
}

/// The bridge's reading at the giving back, copied for the plan's choice.
pub(crate) fn give_back_reading(read: &GiveBackRead) -> GiveBackReading {
    GiveBackReading {
        our_window: read.our_window,
        full_screen: read.full_screen,
        bar_window: BarWindowReading {
            exists: read.bar_window.exists,
            ours: read.bar_window.ours,
            on_screen: read.bar_window.on_screen,
        },
        content_in: match read.content_in {
            ContentIn::Gone => ContentPlace::Gone,
            ContentIn::OurWindow => ContentPlace::OurWindow,
            ContentIn::BarWindow => ContentPlace::BarWindow,
            ContentIn::Another { on_screen } => ContentPlace::Another { on_screen },
        },
    }
}
