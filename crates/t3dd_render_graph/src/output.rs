//! An output of the graph (§3.5, §3.9, §3.17, §4): what its owner gives as it opens it — its
//! name, the gate of the image of its device, its images in flight, its extent, the guard band of
//! the reprojection, its views — and the nodes of its owner placed around the graph of its image;
//! how the last image of the output ended, whatever form drew it (R5.4).

use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{NameKey, PERMILLE, pair_of_word, word_of_pair};
use t3dd_gpu::{EXTENT_AXES, ImageAccess, ImageTapesOutcome, ImageTapesReport};
use t3dd_module::ServiceRequester;
use t3dd_tasks::NodeSpec;

use crate::nodes::OutputImage;

/// Fixed (math): the sides of an image a guard band enlarges: one on each side of each axis.
const SIDES: u64 = 2;

/// The extent of an output: one atomic word, written by its owner at any time, read by the plan
/// of each image.
#[derive(Clone, Debug, Default)]
pub struct OutputExtent(Arc<AtomicU64>);

impl OutputExtent {
    /// An extent of `extent`.
    pub fn new(extent: [u32; EXTENT_AXES]) -> Self {
        Self(Arc::new(AtomicU64::new(word_of_pair(extent))))
    }

    /// Writes the extent: read at the next image.
    pub fn write(&self, extent: [u32; EXTENT_AXES]) {
        self.0.store(word_of_pair(extent), Ordering::Release);
    }

    /// The extent last written.
    pub fn read(&self) -> [u32; EXTENT_AXES] {
        pair_of_word(self.0.load(Ordering::Acquire))
    }
}

/// The extent rendered for a surface of `extent`: enlarged by `guard_band_permille` of its side
/// on each side of each axis when the reprojection is on (§3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 point 4).
pub fn rendered_extent(extent: [u32; EXTENT_AXES], guard_band_permille: u32) -> [u32; EXTENT_AXES] {
    extent.map(|side| {
        let band = (u64::from(side) * u64::from(guard_band_permille)).div_ceil(PERMILLE);
        t3dd_base::saturated_u32_of(u64::from(side) + SIDES * band)
    })
}

/// The capacity a form is compiled at for a rendered extent of `extent`: enlarged by
/// `headroom_permille` (`render_graph.extent.headroom_permille`), so that an extent that grows a
/// little does not compile again (§3.9).
pub fn capacity_for(extent: [u32; EXTENT_AXES], headroom_permille: u32) -> [u32; EXTENT_AXES] {
    extent.map(|side| {
        let grown = u64::from(side) * (PERMILLE + u64::from(headroom_permille));
        t3dd_base::saturated_u32_of(grown.div_ceil(PERMILLE)).max(1)
    })
}

/// Whether an extent fits the capacity of a form: under it, nothing is compiled again.
pub fn fits(extent: [u32; EXTENT_AXES], capacity: [u32; EXTENT_AXES]) -> bool {
    extent[0] <= capacity[0] && extent[1] <= capacity[1]
}

/// What the owner of an output gives as it opens it (§4).
#[derive(Clone, Debug)]
pub struct OutputDesc {
    /// Its name.
    pub name: NameKey,
    /// The gate of the image of its device: never the device itself.
    pub access: ImageAccess,
    /// Its images in flight.
    pub images_in_flight: u32,
    /// Its extent, read at each image through `OutputExtent`.
    pub extent: [u32; EXTENT_AXES],
    /// `present.reprojection.guard_band_permille` when the reprojection is on, else 0.
    pub guard_band_permille: u32,
    /// One, or the views of a headset (T-XR-1).
    pub views: u32,
    /// The service of its owner, asked when a graph is ready for it, when a compilation is
    /// refused, and when the form in place takes the code of a deposit (R5.5).
    pub owner: ServiceRequester,
}

/// Why an image was lost.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ImageLoss {
    /// The card had no reserve free for it: its case, or its slice of the upload ring.
    NoReserve,
    /// The device ends.
    DeviceEnded,
    /// The list of its tapes is lost: the output is to open again.
    TapesLost,
    /// The list of another output was lent already.
    LendRefused,
    /// A pass failed while the texture of a current import was replaced: the next image takes
    /// the new one.
    Retaken,
    /// It went to its end, but the card refused it or skipped a command of it whose object was
    /// destroyed after its recording: what it drew is not what its passes recorded. It proves no
    /// form and blames none.
    Incomplete,
    /// A pass at fault, on which what leaves the graph depends.
    PassFault,
    /// It began and nothing ended it: a node that failed.
    Interrupted,
}

impl ImageLoss {
    /// Whether the loss counts against the form that drew the image: a fault of its passes or of
    /// its nodes, never a reserve taken, a device that ends, nor an object gone meanwhile.
    pub const fn blames_the_form(self) -> bool {
        match self {
            Self::PassFault | Self::Interrupted => true,
            Self::NoReserve
            | Self::DeviceEnded
            | Self::TapesLost
            | Self::LendRefused
            | Self::Retaken
            | Self::Incomplete => false,
        }
    }
}

/// How the last image of an output ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageEnd {
    /// The number of the form that drew it; 0 before a first image.
    pub form: u64,
    /// Why it was lost; `None` for an image that left, and before a first image.
    pub lost: Option<ImageLoss>,
}

/// Where the last image of an output stands, as its plan and its gathering wrote it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ImageStage {
    /// No image ran yet.
    NoImageYet,
    /// Its plan began.
    Begun,
    /// Its tapes are gathered: what follows is said by the nodes of the card.
    Gathered,
    /// Lost, by the loss of the variant.
    NoReserve,
    DeviceEnded,
    TapesLost,
    Retaken,
    PassFault,
    Interrupted,
}

t3dd_base::define_choice_table!(pub(crate) ImageStage {
    NoImageYet,
    Begun,
    Gathered,
    NoReserve,
    DeviceEnded,
    TapesLost,
    Retaken,
    PassFault,
    Interrupted
} read byte);

/// The words of an outcome. One image of an output runs at a time, and a graph replaces another
/// between two images only: no word has two writers.
#[derive(Debug)]
struct OutcomeWords {
    /// The images begun.
    images: AtomicU64,
    /// The form of the last one.
    form: AtomicU64,
    /// Where it stands, by the byte of its `ImageStage`.
    stage: AtomicU8,
    /// The images in a row, before the last one, whose loss counts against its form.
    blamed: AtomicU32,
    /// `render_graph.trial.lost_images`, as last applied.
    bound: AtomicU32,
}

/// How the last image of an output ended, shared by every form of it: read by its owner when
/// the image returns. An image lost ends before the nodes of its owner that follow its
/// submission, so that they never say it. Two atomic loads.
#[derive(Clone, Debug)]
pub struct OutputOutcome {
    words: Arc<OutcomeWords>,
    tapes: ImageTapesReport,
}

impl OutputOutcome {
    /// The outcome of an output without an image, whose forms lose `bound` images in a row
    /// (`render_graph.trial.lost_images`) before they are given up.
    pub(crate) fn new(bound: u32) -> Self {
        Self {
            words: Arc::new(OutcomeWords {
                images: AtomicU64::new(0),
                form: AtomicU64::new(0),
                stage: AtomicU8::new(ImageStage::NoImageYet.byte()),
                blamed: AtomicU32::new(0),
                bound: AtomicU32::new(bound),
            }),
            tapes: ImageTapesReport::default(),
        }
    }

    /// How the last image ended, read once it returned; an image begun that nothing ended is
    /// `Interrupted`.
    pub fn last(&self) -> ImageEnd {
        ImageEnd {
            form: self.words.form.load(Ordering::Acquire),
            lost: self.ended().unwrap_or(Some(ImageLoss::Interrupted)),
        }
    }

    /// How the last image ended: why it was lost, `Some(None)` for one that left; `None` while
    /// nothing ended it.
    fn ended(&self) -> Option<Option<ImageLoss>> {
        let stage = ImageStage::from_byte(self.words.stage.load(Ordering::Acquire))
            .unwrap_or(ImageStage::NoImageYet);
        Some(match stage {
            ImageStage::NoImageYet => None,
            ImageStage::Begun => return None,
            ImageStage::Interrupted => Some(ImageLoss::Interrupted),
            ImageStage::NoReserve => Some(ImageLoss::NoReserve),
            ImageStage::DeviceEnded => Some(ImageLoss::DeviceEnded),
            ImageStage::TapesLost => Some(ImageLoss::TapesLost),
            ImageStage::Retaken => Some(ImageLoss::Retaken),
            ImageStage::PassFault => Some(ImageLoss::PassFault),
            ImageStage::Gathered => match self.tapes.last() {
                ImageTapesOutcome::TakenBack => {
                    (!self.tapes.ran_whole()).then_some(ImageLoss::Incomplete)
                }
                ImageTapesOutcome::LendRefused => Some(ImageLoss::LendRefused),
                ImageTapesOutcome::DeviceEnded => Some(ImageLoss::DeviceEnded),
                ImageTapesOutcome::NoList => Some(ImageLoss::TapesLost),
                ImageTapesOutcome::NoImageYet | ImageTapesOutcome::Lent => return None,
            },
        })
    }

    /// The images its last form lost in a row for a cause that counts against it, the last one
    /// included: a passing loss neither counts nor ends the row, an image that left ends it.
    pub fn lost_images(&self) -> u32 {
        self.row(self.last().lost)
    }

    /// `lost_images` read at any time, an image still being made left out: what the commands say.
    pub(crate) fn lost_images_ended(&self) -> u32 {
        self.ended().map_or_else(
            || self.words.blamed.load(Ordering::Acquire),
            |end| self.row(end),
        )
    }

    /// Whether its last form lost as many images in a row as `render_graph.trial.lost_images`:
    /// its owner gives it up.
    pub fn gives_up(&self) -> bool {
        self.gives_up_after(0)
    }

    /// `gives_up`, its owner having seen `failed` images in a row whose run failed: one that failed
    /// after the card took its tapes back, in a node of the owner, left the graph and is not in
    /// `lost_images`. The longer of the two rows is compared: an image in both counts once.
    pub fn gives_up_after(&self, failed: u32) -> bool {
        self.lost_images().max(failed) >= self.words.bound.load(Ordering::Relaxed)
    }

    /// The row of images lost, the last one ended as `lost` says.
    fn row(&self, lost: Option<ImageLoss>) -> u32 {
        let before = self.words.blamed.load(Ordering::Acquire);
        match lost {
            None => 0,
            Some(loss) if loss.blames_the_form() => before.saturating_add(1),
            Some(_) => before,
        }
    }

    /// The report of the tapes its forms make their cases with.
    pub(crate) fn tapes(&self) -> &ImageTapesReport {
        &self.tapes
    }

    /// Applies `render_graph.trial.lost_images`.
    pub(crate) fn set_bound(&self, bound: u32) {
        self.words.bound.store(bound, Ordering::Relaxed);
    }

    /// The number of the last image begun, among those of the output.
    pub(crate) fn image(&self) -> u64 {
        self.words.images.load(Ordering::Relaxed)
    }

    /// Begins an image of the form `form`: the first word its plan writes. How the image before
    /// ended, which this forgets, and its number.
    pub(crate) fn begin(&self, form: u64) -> (ImageEnd, u64) {
        let words = &*self.words;
        let before = self.last();
        // The row belongs to one form: another begins its own.
        let row = if before.form == form {
            self.lost_images()
        } else {
            0
        };
        let image = words.images.fetch_add(1, Ordering::Relaxed);
        words.blamed.store(row, Ordering::Relaxed);
        self.tapes.begin_image();
        words.form.store(form, Ordering::Relaxed);
        words
            .stage
            .store(ImageStage::Begun.byte(), Ordering::Release);
        (before, image)
    }

    /// Says the tapes of the image gathered.
    pub(crate) fn gathered(&self) {
        self.say(ImageStage::Gathered);
    }

    /// Says the image lost by `loss`, before its run ends.
    pub(crate) fn lose(&self, loss: ImageLoss) {
        self.say(match loss {
            ImageLoss::NoReserve => ImageStage::NoReserve,
            ImageLoss::DeviceEnded => ImageStage::DeviceEnded,
            ImageLoss::TapesLost => ImageStage::TapesLost,
            ImageLoss::Retaken => ImageStage::Retaken,
            ImageLoss::PassFault => ImageStage::PassFault,
            // Said by the nodes of the card, never here.
            ImageLoss::LendRefused | ImageLoss::Incomplete | ImageLoss::Interrupted => {
                ImageStage::Interrupted
            }
        });
    }

    /// Writes where the image stands.
    fn say(&self, stage: ImageStage) {
        self.words.stage.store(stage.byte(), Ordering::Release);
    }
}

/// The nodes of the owner of an output, placed in the graph of each of its images: its head
/// first, its node of the lock just before the submission, its notice after the taking back
/// (§3.5). Made again at each form, the nodes of a graph being owned by it
/// (`012-graphe-de-rendu`). Each receives the image of its form (R5.3): where the lock resolves
/// its block (`OutputImage::block_slot`), where the notice reads whether an import it shows holds
/// its content (`OutputImage::holds_content`).
pub trait OutputHooks: Send + Sync {
    /// The head: the nodes before the plan, the settings of the stage applied first.
    fn head(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec>;
    /// The node of the lock of the camera, just before the submission.
    fn before_submit(&self, image: &Arc<OutputImage>) -> Option<NodeSpec>;
    /// The nodes after the taking back: the notice « image submitted ».
    fn after_submit(&self, image: &Arc<OutputImage>) -> Vec<NodeSpec>;
}

#[cfg(test)]
mod tests {
    use super::{ImageLoss, OutputOutcome};

    /// An image of the form `form` that ends as `loss` says; `None`: it left.
    fn image(outcome: &OutputOutcome, form: u64, loss: Option<ImageLoss>) {
        let _ = outcome.begin(form);
        match loss {
            Some(loss) => outcome.lose(loss),
            None => {
                outcome.gathered();
                outcome.tapes().taken_back_for_tests(true);
            }
        }
    }

    /// An image begun that nothing ends reads as interrupted, even after one that left. Fault
    /// seen failing: the report of the tapes of the image before read for the one that never
    /// reached its lend.
    #[test]
    fn an_image_nothing_ends_is_interrupted() {
        let outcome = OutputOutcome::new(2);
        assert_eq!(outcome.last().lost, None, "no image yet");
        image(&outcome, 1, None);
        assert_eq!(outcome.last().lost, None);
        let _ = outcome.begin(1);
        assert_eq!(outcome.last().lost, Some(ImageLoss::Interrupted));
        outcome.gathered();
        assert_eq!(outcome.last().lost, Some(ImageLoss::Interrupted));
    }

    /// A row counts the losses that blame the form, through the passing ones, until an image
    /// leaves; another form begins its own. Fault seen failing: the row of the form before kept
    /// by the one that replaces it.
    #[test]
    fn a_row_of_losses_belongs_to_one_form() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, Some(ImageLoss::PassFault));
        image(&outcome, 1, Some(ImageLoss::NoReserve));
        assert_eq!((outcome.lost_images(), outcome.gives_up()), (1, false));
        image(&outcome, 1, Some(ImageLoss::PassFault));
        assert_eq!((outcome.lost_images(), outcome.gives_up()), (2, true));
        image(&outcome, 2, Some(ImageLoss::PassFault));
        assert_eq!(outcome.lost_images(), 1);
        image(&outcome, 2, None);
        assert_eq!(outcome.lost_images(), 0);
    }

    /// The images whose run failed, counted by the owner, give a form up at the same bound, an
    /// image in both rows counted once. Faults that turn it red: the runs of the owner ignored (a
    /// notice that always fails asks images without end); the two rows added (a form given up
    /// after its first image lost).
    #[test]
    fn a_run_that_fails_gives_the_form_up_too() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, None);
        assert!(!outcome.gives_up_after(1));
        assert!(outcome.gives_up_after(2));
        image(&outcome, 1, Some(ImageLoss::PassFault));
        assert!(!outcome.gives_up_after(1), "one image, in both rows");
    }

    /// An image the card did not run whole proves no form: it neither ends the row nor counts in
    /// it. Fault seen failing: the image taken for one that left, a form at fault proved by it.
    #[test]
    fn an_incomplete_image_proves_and_blames_nothing() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, Some(ImageLoss::PassFault));
        let _ = outcome.begin(1);
        outcome.gathered();
        outcome.tapes().taken_back_for_tests(false);
        assert_eq!(outcome.last().lost, Some(ImageLoss::Incomplete));
        assert_eq!(outcome.lost_images(), 1);
        image(&outcome, 1, None);
        assert_eq!((outcome.last().lost, outcome.lost_images()), (None, 0));
    }

    /// The commands read the row while an image is being made: that image is not lost yet. Fault
    /// seen failing: an output that draws well said to have lost an image, read at a wrong time.
    #[test]
    fn an_image_being_made_is_not_said_lost() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, Some(ImageLoss::PassFault));
        assert_eq!(outcome.lost_images_ended(), 1);
        let _ = outcome.begin(1);
        assert_eq!(outcome.lost_images_ended(), 1, "begun");
        outcome.gathered();
        assert_eq!(outcome.lost_images_ended(), 1, "gathered");
        outcome.tapes().taken_back_for_tests(true);
        assert_eq!(outcome.lost_images_ended(), 0);
    }
}
