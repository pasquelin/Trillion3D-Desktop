//! The times of the graphics card as the commands give them
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/006-surface-de-commande.md`
//! §9): those of an image, by pass, joined by the number the conductor gave it. They are read when a
//! command asks, never in an image, and never wait for the card.

use std::collections::HashSet;

use t3dd_base::FrameIndex;
use t3dd_gpu::{CardImage, CardTimes, GpuDevice, NumberedImage, Untimed};

/// Fixed (format): why an image has no time of the card.
const NO_DEVICE: &str = "no graphics card is open in this world: `gpu.status` says why";
const NO_STAGE: &str =
    "the graph of the frame did not number this image: only its images are timed one by one";
const NOT_HELD: &str = "no time of this image: the graphics card has not ended it yet, it left the \
    history (`gpu.timing.history_images`), or its passes are not timed (`render_graph.timing.per_pass`)";
const NOT_ON_MAIN: &str = "no pass of this image ran on the main queue of the graphics card";

/// The time of the graphics card of a pass.
#[t3dd_command::command_result]
#[reflect(name = "render_graph.card_pass", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardPassEntry {
    /// Its name in the graph of rendering.
    #[reflect(trusted)]
    pub pass: String,
    /// Its nanoseconds; absent when the graphics card did not time it apart (`untimed`).
    pub card_ns: Option<u64>,
    /// Why it has no time, by the word `gpu.timing.get` says it with; absent when it has one.
    pub untimed: Option<Untimed>,
}

/// The times of the graphics card of an image.
#[t3dd_command::command_result]
#[reflect(name = "render_graph.card_times", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardEntry {
    /// The number of the image as `gpu.timing.get` and `frame.status` give it; absent when it has none.
    pub image: Option<u64>,
    /// The nanoseconds of the whole image on the main queue, every view of its output included.
    pub card_ns: Option<u64>,
    /// Its passes, in the order the graphics card ended them.
    pub passes: Vec<CardPassEntry>,
    /// Why a time is absent; absent when each one is there.
    #[reflect(trusted)]
    pub card_why: Option<String>,
}

impl CardEntry {
    /// The image `number`, without a time, for the reason `why`.
    pub fn without(number: Option<FrameIndex>, why: &str) -> Self {
        Self {
            image: number.map(|number| number.0),
            card_why: Some(why.to_owned()),
            ..Self::default()
        }
    }

    /// The image `number`, that no card open could time.
    pub fn without_device(number: Option<FrameIndex>) -> Self {
        Self::without(number, NO_DEVICE)
    }

    /// The image `number`, of which `times` hold nothing.
    pub fn not_held(number: Option<FrameIndex>, times: &CardTimes) -> Self {
        Self::without(number, times.why_none().unwrap_or(NOT_HELD))
    }

    /// The times `held` of an image, its passes `kept` alone.
    pub fn of(held: &CardImage, kept: impl Fn(&str) -> bool) -> Self {
        let passes: Vec<CardPassEntry> = held
            .passes
            .iter()
            .filter(|pass| kept(pass.name.text()))
            .map(|pass| CardPassEntry {
                pass: pass.name.text().to_owned(),
                card_ns: pass.gpu_ns,
                untimed: pass.untimed,
            })
            .collect();
        // The reason of its passes first; that of another pass when the whole image has no time.
        let untimed = passes.iter().find_map(|pass| pass.untimed);
        let why = match (untimed, held.gpu_ns) {
            (Some(untimed), _) => Some(untimed.why()),
            (None, Some(_)) => None,
            (None, None) => {
                let other = held.passes.iter().find_map(|pass| pass.untimed);
                Some(other.map_or(NOT_ON_MAIN, Untimed::why))
            }
        };
        Self {
            image: Some(held.image.number.0),
            card_ns: held.gpu_ns,
            passes,
            card_why: why.map(str::to_owned),
        }
    }
}

/// The times of `images`, in their order, each as the conductor numbered it, read together on
/// `device`. Off the image.
pub fn of_images(device: Option<&GpuDevice>, images: &[Option<NumberedImage>]) -> Vec<CardEntry> {
    let asked: HashSet<NumberedImage> = images.iter().copied().flatten().collect();
    let times = device.map(|device| device.card_times(|image| asked.contains(&image)));
    let entry = |image: &Option<NumberedImage>| {
        let number = image.map(|image| image.number);
        let Some(times) = &times else {
            return CardEntry::without_device(number);
        };
        let Some(image) = image else {
            return CardEntry::without(number, times.why_none().unwrap_or(NO_STAGE));
        };
        match times.image(*image) {
            Some(held) => CardEntry::of(held, |_| true),
            None => CardEntry::not_held(number, times),
        }
    };
    images.iter().map(entry).collect()
}
