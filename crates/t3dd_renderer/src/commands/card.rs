//! The times of the graphics card of the last image of a view the card timed. They are read when a
//! command asks, never in an image, and never wait for the card.

use std::sync::Arc;

use t3dd_base::FrameIndex;
use t3dd_command::WorldRead;
use t3dd_gpu::{CardImage, GpuDevice};
use t3dd_render_graph::card::CardEntry;

use super::world_of;
use crate::state::RenderModule;
use crate::view::desc::ViewOutputId;

/// Fixed (format): why a view has no time of the card.
const VIEW_NOT_DRAWN: &str = "no image drew this view since its passes were last made";

/// The device `render` serves, held for one command; none when `world` is not that of a program or
/// opens none.
pub(crate) fn device_of(
    render: &RenderModule,
    world: Option<&dyn WorldRead>,
) -> Option<Arc<GpuDevice>> {
    let world = world_of(world?).ok()?;
    let served = render.report().device?;
    let (_, device) = t3dd_gpu::module_devices(world).find(|(id, _)| *id == served)?;
    device.upgrade()
}

/// The times of the last image of `view` the card of `device` timed: its passes and those its world
/// shares, not those of the other views.
pub(crate) fn of_view(
    render: &RenderModule,
    device: Option<&GpuDevice>,
    view: ViewOutputId,
) -> CardEntry {
    let Some(device) = device else {
        return CardEntry::without_device(None);
    };
    let views = render.views();
    let output = views
        .board()
        .with(|table| table.get(view).map(|desc| desc.output));
    let mut outputs = render.report().outputs.iter();
    let stage = outputs
        .find(|held| Ok(held.output) == output)
        .and_then(|held| held.stage);
    let drawn = views.drawn(view).zip(stage);
    let times = device.card_times(|image| {
        drawn.is_some_and(|(drawn, (stage, generation))| {
            (image.output, image.generation) == (stage.to_raw(), generation)
                && (drawn.first..=drawn.last).contains(&image.number.0)
        })
    });
    let Some((drawn, _)) = drawn else {
        return CardEntry::without(None, times.why_none().unwrap_or(VIEW_NOT_DRAWN));
    };
    let main = drawn.ranks.main_pass();
    let drew = |image: &&CardImage| {
        let mut passes = image.passes.iter();
        passes.any(|pass| pass.name.text() == main.as_str())
    };
    // An image of its output where it rested has none of its passes.
    match times
        .images
        .iter()
        .filter(drew)
        .max_by_key(|image| image.image.number)
    {
        Some(held) => CardEntry::of(held, |name| drawn.ranks.names(name)),
        None => CardEntry::not_held(Some(FrameIndex(drawn.last)), &times),
    }
}
