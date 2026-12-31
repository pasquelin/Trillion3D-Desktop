//! An output of the graph (§3.5, §3.9, §3.17, §4): what its owner gives as it opens it — its
//! name, the gate of the image of its device, its images in flight, its extent, the guard band of
//! the reprojection, its views — and the nodes of its owner placed around the graph of its image;
//! how the last image of the output ended, whatever form drew it (R5.4).

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_base::{ErrorCode, NameKey, PERMILLE, pair_of_word, word_of_pair};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{EXTENT_AXES, ImageAccess, ImageShortfall, ImageTapesOutcome, ImageTapesReport};
use t3dd_module::ServiceRequester;
use t3dd_tasks::NodeSpec;

use crate::nodes::OutputImage;

/// Fixed (math): the sides of an image a guard band enlarges: one on each side of each axis.
const SIDES: u64 = 2;

/// The extent of an output: one atomic word, written by its owner at any time, read by the plan
/// of each image.
#[derive(Clone, Debug, Default)]
pub struct OutputExtent {
    word: Arc<AtomicU64>,
    /// The service of the module, once it is known.
    service: Arc<OnceLock<ServiceRequester>>,
}

impl OutputExtent {
    /// An extent of `extent`, that asks `service` as it changes.
    pub fn new(extent: [u32; EXTENT_AXES], service: Arc<OnceLock<ServiceRequester>>) -> Self {
        Self {
            word: Arc::new(AtomicU64::new(word_of_pair(extent))),
            service,
        }
    }

    /// Writes the extent: read at the next image. Another extent asks the point of service of the
    /// module, which compiles a form past its capacity: nothing else would ask it for a window
    /// that grows. Two atomic operations, never a wait.
    pub fn write(&self, extent: [u32; EXTENT_AXES]) {
        let extent = word_of_pair(extent);
        if self.word.swap(extent, Ordering::AcqRel) != extent
            && let Some(service) = self.service.get()
        {
            service.request();
        }
    }

    /// The extent last written.
    pub fn read(&self) -> [u32; EXTENT_AXES] {
        pair_of_word(self.word.load(Ordering::Acquire))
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
    /// The card had no reserve free for it: its case, its region of the upload ring,
    /// or its slice of it; or a pass, for its uploads or its pushed data, was refused room in that
    /// region while the ring is to grow (`UploadRing::makes_room`).
    NoReserve,
    /// The device ends.
    DeviceEnded,
    /// The list of its tapes is lost: the output is to open again.
    TapesLost,
    /// The list of another output was lent already.
    LendRefused,
    /// A pass failed while the texture of a current import was replaced, or for what it says is not
    /// there yet (`PassRecord::blames`): a later image takes it.
    Retaken,
    /// It went to its end, but the card refused it or skipped a command of it whose object was
    /// destroyed after its recording: what it drew is not what its passes recorded. It proves no
    /// form and blames none by itself; a form on trial whose images name an object gone one after
    /// the other is given up (`OutputOutcome::names_gone_objects`).
    Incomplete,
    /// It went to its end, but the card skipped a command its passes recorded wrong: skipped again
    /// each time, it counts as a fault of a pass.
    CommandFault,
    /// It went to its end, but the card skipped a command on a resource not resident yet: it
    /// proves no form and blames none.
    NotResidentYet,
    /// It went to its end, but the card skipped a command it does not encode: it proves no form
    /// and blames none.
    PathBlocked,
    /// A pass at fault, on which what leaves the graph depends.
    PassFault,
    /// It began and nothing ended it: a node that failed. Or a node of the card failed as it sent the
    /// image that held its region of the upload ring, and the end of that one is not proved yet.
    Interrupted,
}

t3dd_base::define_choice_table!(pub(crate) ImageLoss {
    NoReserve,
    DeviceEnded,
    TapesLost,
    LendRefused,
    Retaken,
    Incomplete,
    CommandFault,
    NotResidentYet,
    PathBlocked,
    PassFault,
    Interrupted
} read byte);

/// Fixed (format): the byte of an image that lost nothing, past those of `ImageLoss`.
const NO_LOSS: u8 = u8::MAX;

impl ImageLoss {
    /// Whether the loss counts against the form that drew the image: a fault of its passes or of
    /// its nodes, never a reserve taken, a device that ends, nor an object gone meanwhile.
    pub const fn blames_the_form(self) -> bool {
        match self {
            Self::PassFault | Self::Interrupted | Self::CommandFault => true,
            Self::NoReserve
            | Self::DeviceEnded
            | Self::TapesLost
            | Self::LendRefused
            | Self::Retaken
            | Self::Incomplete
            | Self::NotResidentYet
            | Self::PathBlocked => false,
        }
    }

    /// Whether the image went to its end all the same: its notice left, and its output shows it,
    /// without the commands the card skipped.
    pub const fn went_to_its_end(self) -> bool {
        match self {
            Self::Incomplete | Self::CommandFault | Self::NotResidentYet | Self::PathBlocked => {
                true
            }
            Self::NoReserve
            | Self::DeviceEnded
            | Self::TapesLost
            | Self::LendRefused
            | Self::Retaken
            | Self::PassFault
            | Self::Interrupted => false,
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
    /// How many images of the output began, this one included: the same at two readings when no
    /// image began between them, one that ended before its plan leaving no word.
    pub begun: u64,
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
    /// The images in a row, before the last one, that named an object gone, none of them its
    /// owner replaced meanwhile.
    gone: AtomicU32,
    /// Whether a pass of the last image was refused room in the upload ring.
    short_of_room: AtomicBool,
    /// Whether the ring can grow no more for that pass, which is not at fault.
    without_room: AtomicBool,
    /// The images in a row, before the last one, lost so.
    without_room_before: AtomicU32,
    /// The first pass so refused since the point of service took it: one place.
    pass_without_room: BoundedQueue<NameKey>,
    /// Whether one that sends by parts can send less at the next image, until the passes are gathered.
    can_send_less: AtomicBool,
    /// Whether the form that draws is on trial with the one proved before it kept behind.
    form_before: AtomicBool,
    /// `render_graph.trial.lost_images`, as last applied.
    bound: AtomicU32,
    /// Whether the form that was to follow is refused, written at the point of service.
    next_refused: AtomicBool,
    /// The form its owner gave up last; 0 before one.
    given_up: AtomicU64,
    /// Whether an image drew since: the next loss that gives a form up is a new one.
    drew_since: AtomicBool,
    /// Why it lost the image it was given up by, by the byte of its `ImageLoss`, or `NO_LOSS`.
    given_up_by: AtomicU8,
    /// The code of the first command the card skipped of that image, until it is asked: one place.
    given_up_code: BoundedQueue<ErrorCode>,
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
                gone: AtomicU32::new(0),
                short_of_room: AtomicBool::new(false),
                without_room: AtomicBool::new(false),
                without_room_before: AtomicU32::new(0),
                pass_without_room: BoundedQueue::new(NonZeroUsize::MIN),
                can_send_less: AtomicBool::new(false),
                form_before: AtomicBool::new(false),
                bound: AtomicU32::new(bound),
                next_refused: AtomicBool::new(false),
                given_up: AtomicU64::new(0),
                drew_since: AtomicBool::new(false),
                given_up_by: AtomicU8::new(NO_LOSS),
                given_up_code: BoundedQueue::new(NonZeroUsize::MIN),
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
            begun: self.words.images.load(Ordering::Acquire),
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
                ImageTapesOutcome::TakenBack => self.tapes.shortfall().map(|short| match short {
                    ImageShortfall::Refused | ImageShortfall::ObjectGone => ImageLoss::Incomplete,
                    ImageShortfall::Faulty => ImageLoss::CommandFault,
                    ImageShortfall::NotResidentYet => ImageLoss::NotResidentYet,
                    ImageShortfall::PathBlocked => ImageLoss::PathBlocked,
                }),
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
        self.lost_images() >= self.bound()
    }

    /// Whether the form `form` is given up, its owner having seen `failed` images of it in a row
    /// whose run failed: one that failed before its plan, or after the card took its tapes back, in
    /// a node of the owner, is not in `lost_images`. The longer of the two rows is compared: an
    /// image in both counts once. The row of another form, the last whose plan ran, counts nothing.
    pub fn gives_up_after(&self, form: u64, failed: u32) -> bool {
        let lost = if self.last().form == form {
            self.lost_images()
        } else {
            0
        };
        lost.max(failed) >= self.bound()
    }

    /// Whether a pass of the last image found no room in the upload ring for what it sends: who sends
    /// by parts sends less in the next one. Read in the head of an image, before its plan.
    pub fn lacked_room(&self) -> bool {
        // Relaxed: the nodes of an image order its gathering and the head of the next one.
        self.words.short_of_room.load(Ordering::Relaxed)
    }

    /// Says that a pass of the image found no room in the upload ring.
    pub(crate) fn note_short_of_room(&self) {
        self.words.short_of_room.store(true, Ordering::Relaxed);
    }

    /// Says that the pass `pass` of the image found no room in an upload ring that can grow no more,
    /// and is not at fault.
    pub(crate) fn note_without_room(&self, pass: NameKey) {
        self.words.without_room.store(true, Ordering::Relaxed);
        // The first one stays until the point of service reads it.
        let _ = self.words.pass_without_room.push(pass);
    }

    /// The first pass noted by `note_without_room` since the last call, taken at the point of service.
    pub(crate) fn take_pass_without_room(&self) -> Option<NameKey> {
        self.words.pass_without_room.pop()
    }

    /// The images lost in a row because the upload ring, which can grow no more, had no room for one of
    /// their passes, at fault for nothing: the last image that left stays in place meanwhile. Read at any
    /// time, an image still being made left out.
    pub fn images_without_room(&self) -> u32 {
        self.ended().map_or_else(
            || self.words.without_room_before.load(Ordering::Acquire),
            |end| self.row_without_room(end),
        )
    }

    /// The row of images lost for want of room, the last one ended as `lost` says.
    fn row_without_room(&self, lost: Option<ImageLoss>) -> u32 {
        let before = self.words.without_room_before.load(Ordering::Acquire);
        match lost {
            None => 0,
            Some(ImageLoss::NoReserve) if self.words.without_room.load(Ordering::Relaxed) => {
                before.saturating_add(1)
            }
            Some(loss) if loss.went_to_its_end() => 0,
            Some(_) => before,
        }
    }

    /// Says that one that sends by parts in this image can send less in the next one: refused room, it
    /// makes some. Said in the head of an image, before its plan, by each that can: one is enough.
    pub fn note_can_send_less(&self) {
        // Relaxed: the nodes of an image order its head and its gathering.
        self.words.can_send_less.store(true, Ordering::Relaxed);
    }

    /// Whether one said `note_can_send_less` for this image, taken as its passes are gathered: the next
    /// image says it again.
    pub(crate) fn take_can_send_less(&self) -> bool {
        self.words.can_send_less.swap(false, Ordering::Relaxed)
    }

    /// Whether the form that draws is on trial with the one proved before it kept behind: given up, that
    /// one draws again.
    pub(crate) fn has_form_before(&self) -> bool {
        // Relaxed: written between two images, as the forms change.
        self.words.form_before.load(Ordering::Relaxed)
    }

    /// Says whether a form proved is kept behind the one on trial.
    pub(crate) fn set_form_before(&self, kept: bool) {
        self.words.form_before.store(kept, Ordering::Relaxed);
    }

    /// Whether as many images in a row of its last form as `render_graph.trial.lost_images` named an
    /// object gone, and the last one again: a form on trial that names it for ever is given up. An
    /// image whose texture is gone for its owner replaced it counts nothing (a window being resized).
    /// Each image is judged as the next one begins, against what its cells hold then: the answer
    /// comes one image after the row reached the bound.
    pub fn names_gone_objects(&self) -> bool {
        self.last().lost == Some(ImageLoss::Incomplete)
            && self.tapes.shortfall() == Some(ImageShortfall::ObjectGone)
            && self.words.gone.load(Ordering::Acquire) >= self.bound()
    }

    /// `render_graph.trial.lost_images`, as last applied.
    pub fn bound(&self) -> u32 {
        self.words.bound.load(Ordering::Relaxed)
    }

    /// Whether the form that was to follow the one that draws is refused, and none compiles nor
    /// waits to: only another contribution brings one. One atomic load.
    pub fn next_form_refused(&self) -> bool {
        self.words.next_refused.load(Ordering::Relaxed)
    }

    /// Says whether the form that was to follow is refused, and none on its way.
    pub(crate) fn set_next_refused(&self, refused: bool) {
        self.words.next_refused.store(refused, Ordering::Relaxed);
    }

    /// Notes that its owner gives up the form of `end`, by the image that ended so: another image of
    /// that form may begin before the point of service (the system asks one), and its end, or its
    /// making, says nothing of why. The code of the command the card skipped is taken here, as the
    /// image returned and before another runs. Said again before an image draws (`drew`), it changes nothing:
    /// the first loss says why. Said before the owner's own word.
    pub fn give_up(&self, end: ImageEnd) {
        let drew = self.words.drew_since.swap(false, Ordering::Relaxed);
        if !drew && self.words.given_up.load(Ordering::Relaxed) == end.form {
            return;
        }
        let by = end.lost.map_or(NO_LOSS, ImageLoss::byte);
        self.words.given_up_by.store(by, Ordering::Relaxed);
        let _never_asked = self.words.given_up_code.pop();
        if let Some(ImageLoss::CommandFault | ImageLoss::Incomplete) = end.lost
            && let Some(code) = self.tapes.take_code()
        {
            let _ = self.words.given_up_code.push(code);
        }
        self.words.given_up.store(end.form, Ordering::Release);
    }

    /// Notes that an image drew, its run whole: the next loss that gives a form up is a new one. The
    /// one noted stays read until then, by a point of service that took the form given up already. Its
    /// owner alone knows that the run did not fail. Read first: no write at each image.
    pub fn drew(&self) {
        if !self.words.drew_since.load(Ordering::Relaxed) {
            self.words.drew_since.store(true, Ordering::Relaxed);
        }
    }

    /// Why the form `form` lost the image it was given up by; `None` for a form not given up last,
    /// and for an image that lost nothing.
    pub fn given_up_by(&self, form: u64) -> Option<ImageLoss> {
        if self.words.given_up.load(Ordering::Acquire) != form {
            return None;
        }
        ImageLoss::from_byte(self.words.given_up_by.load(Ordering::Relaxed))
    }

    /// The code of the first command the card skipped of the image the last form was given up by,
    /// taken; `None` without one.
    pub(crate) fn take_given_up_code(&self) -> Option<ErrorCode> {
        self.words.given_up_code.pop()
    }

    /// The images its last form lost before it was given up, whatever for.
    pub(crate) fn given_up_after(&self) -> u32 {
        self.lost_images()
            .max(self.words.gone.load(Ordering::Acquire))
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
    /// ended, which this forgets, and its number. `replaced`: whether a texture of the image before
    /// is gone, its owner having published another since its plan read it, asked for an image of the
    /// same form that named an object gone.
    pub(crate) fn begin(&self, form: u64, replaced: impl FnOnce() -> bool) -> (ImageEnd, u64) {
        let words = &*self.words;
        let before = self.last();
        // The rows belong to one form: another begins its own.
        let (row, gone) = if before.form == form {
            let gone = words.gone.load(Ordering::Relaxed);
            let gone = match before.lost {
                None => 0,
                Some(ImageLoss::Incomplete)
                    if self.tapes.shortfall() == Some(ImageShortfall::ObjectGone)
                        && !replaced() =>
                {
                    gone.saturating_add(1)
                }
                Some(_) => gone,
            };
            (self.lost_images(), gone)
        } else {
            (0, 0)
        };
        // A row of the output, not of a form: the upload ring is the same for all.
        let without_room = self.row_without_room(before.lost);
        let image = words.images.fetch_add(1, Ordering::Relaxed);
        words.blamed.store(row, Ordering::Relaxed);
        words.gone.store(gone, Ordering::Relaxed);
        words.short_of_room.store(false, Ordering::Relaxed);
        words
            .without_room_before
            .store(without_room, Ordering::Relaxed);
        words.without_room.store(false, Ordering::Relaxed);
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
            ImageLoss::LendRefused
            | ImageLoss::Incomplete
            | ImageLoss::CommandFault
            | ImageLoss::NotResidentYet
            | ImageLoss::PathBlocked
            | ImageLoss::Interrupted => ImageStage::Interrupted,
        });
    }

    /// Plays an image of the form `form` to the gathering of its tapes, and gives the report its
    /// taking back is then said in: for the tests of the owners of outputs.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub fn gathered_for_tests(&self, form: u64) -> &ImageTapesReport {
        let _ = self.begin(form, || false);
        self.gathered();
        &self.tapes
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
    use t3dd_gpu::ImageShortfall;

    use super::{ImageLoss, OutputOutcome};

    /// An image of the form `form` that ends as `loss` says; `None`: it left.
    fn image(outcome: &OutputOutcome, form: u64, loss: Option<ImageLoss>) {
        let _ = outcome.begin(form, || false);
        match loss {
            Some(loss) => outcome.lose(loss),
            None => {
                outcome.gathered();
                outcome.tapes().taken_back_for_tests(None);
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
        let _ = outcome.begin(1, || false);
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
        assert!(!outcome.gives_up_after(1, 1));
        assert!(outcome.gives_up_after(1, 2));
        image(&outcome, 1, Some(ImageLoss::PassFault));
        assert!(!outcome.gives_up_after(1, 1), "one image, in both rows");
    }

    /// An image the card did not run whole proves no form: it neither ends the row nor counts in
    /// it. Fault seen failing: the image taken for one that left, a form at fault proved by it.
    #[test]
    fn an_incomplete_image_proves_and_blames_nothing() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, Some(ImageLoss::PassFault));
        let _ = outcome.begin(1, || false);
        outcome.gathered();
        outcome
            .tapes()
            .taken_back_for_tests(Some(ImageShortfall::ObjectGone));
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
        let _ = outcome.begin(1, || false);
        assert_eq!(outcome.lost_images_ended(), 1, "begun");
        outcome.gathered();
        assert_eq!(outcome.lost_images_ended(), 1, "gathered");
        outcome.tapes().taken_back_for_tests(None);
        assert_eq!(outcome.lost_images_ended(), 0);
    }

    /// A form that names an object gone at each of its images is told so once the images before
    /// the last one reach the bound, never while its owner replaces its textures; a whole image
    /// ends the row. Faults that turn it red: the images whose texture was replaced counted (a window
    /// being resized rejects a form that is right); none counted (a form on trial records everything
    /// again for ever, and nothing says it).
    #[test]
    fn a_form_that_names_an_object_gone_for_ever_is_told() {
        let outcome = OutputOutcome::new(2);
        let gone = |replaced: bool| {
            let _ = outcome.begin(1, || replaced);
            outcome.gathered();
            outcome
                .tapes()
                .taken_back_for_tests(Some(ImageShortfall::ObjectGone));
            outcome.names_gone_objects()
        };
        assert!(!gone(false), "the first");
        assert!(!gone(true) && !gone(true) && !gone(true), "replaced");
        assert!(!gone(false), "one before it");
        assert!(gone(false), "two before it");
        assert_eq!(outcome.lost_images(), 0, "no pass at fault");
        image(&outcome, 1, None);
        assert!(!gone(false) && !gone(false) && gone(false), "a new row");
        let _ = outcome.begin(2, || false);
        outcome.gathered();
        outcome
            .tapes()
            .taken_back_for_tests(Some(ImageShortfall::ObjectGone));
        assert!(!outcome.names_gone_objects(), "another form");
    }

    /// What the card skipped says whether the image counts against its form: a command recorded
    /// wrong does, a resource not resident yet or a command this card does not encode does not, and
    /// none of them proves it. Fault that turns it red: a command at fault let through as an image that
    /// left (the form proved by commands no card ran).
    #[test]
    fn a_command_at_fault_blames_the_form_and_a_passing_skip_does_not() {
        for (short, lost, row) in [
            (ImageShortfall::Faulty, ImageLoss::CommandFault, 2),
            (ImageShortfall::NotResidentYet, ImageLoss::NotResidentYet, 0),
            (ImageShortfall::PathBlocked, ImageLoss::PathBlocked, 0),
            (ImageShortfall::Refused, ImageLoss::Incomplete, 0),
        ] {
            let outcome = OutputOutcome::new(2);
            for _ in 0..2 {
                let _ = outcome.begin(1, || false);
                outcome.gathered();
                outcome.tapes().taken_back_for_tests(Some(short));
            }
            assert_eq!(outcome.last().lost, Some(lost));
            assert!(lost.went_to_its_end());
            assert_eq!(outcome.lost_images(), row, "{short:?}");
        }
    }

    /// An image that went to its end, some of its commands skipped, is shown: it ends the row of the
    /// images lost for want of room. One lost for another passing reason does not. Fault to see failing:
    /// an output that draws said without room for ever.
    #[test]
    fn an_image_shown_ends_the_row_without_room() {
        let outcome = OutputOutcome::new(2);
        let _ = outcome.begin(1, || false);
        outcome.note_without_room(t3dd_base::test_support::name_key("draws"));
        outcome.lose(ImageLoss::NoReserve);
        image(&outcome, 1, Some(ImageLoss::Retaken));
        assert_eq!(outcome.images_without_room(), 1, "still lost");
        let _ = outcome.begin(1, || false);
        outcome.gathered();
        let short = Some(ImageShortfall::NotResidentYet);
        outcome.tapes().taken_back_for_tests(short);
        assert_eq!(outcome.images_without_room(), 0, "shown");
    }

    /// A form is given up by its first loss since an image drew. Faults that turn it red: each loss
    /// noted (an image asked by the system hides the fault); the first kept for ever; the loss erased by the
    /// image that drew (a point of service that took the form just before reads no cause).
    #[test]
    fn a_form_is_given_up_by_its_first_loss_since_an_image_drew() {
        let outcome = OutputOutcome::new(2);
        let gives_up = |loss| {
            image(&outcome, 1, Some(loss));
            outcome.give_up(outcome.last());
            outcome.given_up_by(1)
        };
        assert_eq!(gives_up(ImageLoss::PassFault), Some(ImageLoss::PassFault));
        assert_eq!(gives_up(ImageLoss::NoReserve), Some(ImageLoss::PassFault));
        image(&outcome, 1, None);
        // Its tapes left, its run failed: nothing drew.
        assert_eq!(gives_up(ImageLoss::NoReserve), Some(ImageLoss::PassFault));
        outcome.drew();
        assert_eq!(
            outcome.given_up_by(1),
            Some(ImageLoss::PassFault),
            "read still, by who took the form before"
        );
        assert_eq!(
            gives_up(ImageLoss::Interrupted),
            Some(ImageLoss::Interrupted)
        );
        assert_eq!(outcome.given_up_by(2), None, "another form");
    }

    /// The row of the last form whose plan ran counts nothing for another whose images fail before
    /// their plan. Fault that turns it red: the row read whatever form lost it (the form drawn again
    /// after a rejection given up at its first failure).
    #[test]
    fn the_row_of_another_form_gives_nothing_up() {
        let outcome = OutputOutcome::new(2);
        image(&outcome, 1, Some(ImageLoss::PassFault));
        image(&outcome, 1, Some(ImageLoss::PassFault));
        assert!(outcome.gives_up_after(1, 0));
        assert!(!outcome.gives_up_after(2, 1));
        assert!(outcome.gives_up_after(2, 2));
    }
}
