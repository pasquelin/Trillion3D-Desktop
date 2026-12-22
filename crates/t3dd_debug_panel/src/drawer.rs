//! The thread of the panel: it takes the notes of each window, makes the figures, draws them into a
//! small texture and gives that texture to the graph of the window. Everything the panel costs apart
//! from its copy is here, off the image: the memory asked of the system, the words, the picture.
//!
//! It lives while the panel is shown. A window that draws has its figures changed every
//! `debug_panel.refresh_ms`; once a whole period passed without an image, the thread sleeps until the
//! next one shows. It asks an image of a window only as its panel appears or as its output is made
//! again: never for a figure that changed, so that a still window stays at rest.

use core::time::Duration;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread::Thread;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{HasErrorCode, MonotonicClock, NanoDuration, Nanos};
use t3dd_gpu::{
    BackgroundState, BackgroundSubmit, DeviceObject, EXTENT_AXES, GpuDevice, GpuError, PassHeader,
    QueueRole, TextureDesc, TextureFormat, TextureId, TextureUsage, TimelinePoint,
};
use t3dd_platform::WindowId;
use t3dd_present::{OutputCounters, OutputShared};
use t3dd_render_graph::{CurrentTexture, TextureCell};
use t3dd_tasks::DedicatedContext;

use crate::CHANNEL;
use crate::lines::{Figures, lines_of};
use crate::meter::{Meter, MeterRules};
use crate::picture::{draws_in, extent_of, texels_of};

/// Fixed (format): the account of the memory of the pictures.
pub(crate) const ACCOUNT: &str = "debug_panel.pictures";
/// Fixed (format): the name of the pictures.
const PICTURE_NAME: &str = "debug_panel.picture";
/// Fixed (format): the number of the one pass that sends a picture to the card.
const SEND_PASS: u32 = 1;

/// Fixed (structure): the slice of a wait for the card, between two looks at a stop asked.
const LOOK: Duration = Duration::from_millis(1);
/// Fixed (structure): the longest the thread waits, as it ends, for the images that may still read
/// its pictures.
const END_WAIT: Duration = Duration::from_secs(1);

/// The panel of one window: where its picture goes, and how large its dots are.
#[derive(Debug)]
pub(crate) struct Target {
    pub(crate) shared: Arc<OutputShared>,
    /// The picture, read by the pass of the panel at each image.
    pub(crate) cell: TextureCell,
    /// The side of a dot, in pixels of the window.
    pub(crate) dot: u32,
}

/// What the thread follows of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pace {
    pub(crate) refresh: NanoDuration,
    pub(crate) meter: MeterRules,
}

/// The figures of a window, as last drawn: what `debug_panel.status` says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Reading {
    pub(crate) window: WindowId,
    pub(crate) figures: Figures,
}

/// The panels to draw, and their pace.
#[derive(Debug)]
struct Orders {
    targets: Vec<Arc<Target>>,
    pace: Pace,
    /// Whether they were given since the thread last took them.
    new: bool,
}

/// What the module gives the thread. Its locks are taken by the thread and at the point of service
/// of the module, never on an image.
#[derive(Debug)]
pub(crate) struct Desk {
    orders: Mutex<Orders>,
    thread: OnceLock<Thread>,
    readings: Mutex<Vec<Reading>>,
}

impl Desk {
    /// A desk without a panel.
    pub(crate) fn new(pace: Pace) -> Self {
        Self {
            orders: Mutex::new(Orders {
                targets: Vec::new(),
                pace,
                new: false,
            }),
            thread: OnceLock::new(),
            readings: Mutex::default(),
        }
    }

    /// Gives the panels to draw: each is drawn again at once.
    pub(crate) fn give(&self, targets: Vec<Arc<Target>>, pace: Pace) {
        *self.orders.locked() = Orders {
            targets,
            pace,
            new: true,
        };
        self.wake();
    }

    /// Reads the figures last drawn.
    pub(crate) fn with_readings<R>(&self, read: impl FnOnce(&[Reading]) -> R) -> R {
        read(&self.readings.locked())
    }

    /// Wakes the thread, once it started.
    pub(crate) fn wake(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
}

/// A picture on its way to the card.
struct Sent {
    picture: CurrentTexture,
    submitted: BackgroundSubmit,
}

/// Where a picture on its way is.
enum Arrival {
    /// The card holds it.
    There,
    /// Not yet.
    OnItsWay,
    /// Never: its device ended, or refused it.
    Lost,
}

/// A window the thread follows.
struct Followed {
    target: Arc<Target>,
    meter: Meter,
    /// The picture its graph reads.
    shown: Option<TextureId>,
    sent: Option<Sent>,
}

/// A picture replaced, given back once its output returned an image since: the image that may read
/// it is recorded by then, and the card keeps what it has not run yet.
struct Replaced {
    picture: TextureId,
    shared: Arc<OutputShared>,
    rendered: u64,
}

impl Replaced {
    fn new(picture: TextureId, shared: &Arc<OutputShared>) -> Self {
        Self {
            picture,
            shared: Arc::clone(shared),
            rendered: OutputCounters::read(&shared.counters.rendered),
        }
    }

    /// Whether no image can read it any more.
    fn unread(&self) -> bool {
        OutputCounters::read(&self.shared.counters.rendered) > self.rendered || !self.shared.alive()
    }
}

/// The thread of the panel.
pub(crate) struct Drawer<'a> {
    pub(crate) context: &'a DedicatedContext,
    pub(crate) desk: &'a Desk,
    pub(crate) device: &'a Weak<GpuDevice>,
    pub(crate) clock: MonotonicClock,
}

impl Drawer<'_> {
    /// The body of the thread.
    pub(crate) fn run(&self) {
        let _ = self.desk.thread.set(std::thread::current());
        let mut pace = self.desk.orders.locked().pace;
        let mut followed: Vec<Followed> = Vec::new();
        let mut replaced: Vec<Replaced> = Vec::new();
        // Whether an image showed since the figures were last drawn, and when they are due again.
        let mut moved = false;
        let mut due = Nanos(0);
        // The code of the last refusal said: a new one is said again.
        let mut said = None;
        while !self.context.should_stop() {
            let ordered = self.take_orders(&mut pace, &mut followed, &mut replaced);
            for window in &mut followed {
                moved |= window.listen(pace.meter);
            }
            replaced.retain(|old| !(old.unread() && self.give_back(old.picture)));
            let now = self.clock.now();
            if ordered || (moved && now >= due) {
                for window in &mut followed {
                    match self.draw(window, pace, ordered) {
                        Ok(Some(before)) => {
                            replaced.push(Replaced::new(before, &window.target.shared));
                        }
                        Ok(None) => {}
                        Err(error) => say(&mut said, &error),
                    }
                }
                self.keep_readings(&followed);
                moved = false;
                due = self.clock.now().saturating_add(pace.refresh);
            } else if !moved && now >= due {
                let waits = followed.iter().any(|window| window.sent.is_some())
                    || replaced
                        .iter()
                        .any(|old| !is_followed(&followed, &old.shared));
                if waits {
                    std::thread::park_timeout(Duration::from_nanos(pace.refresh.0));
                } else {
                    for window in &followed {
                        let events = &window.target.shared.events;
                        events.wake_at_next(std::thread::current());
                    }
                    // Asked first, then looked at once more: an image shown meanwhile is taken here.
                    for window in &mut followed {
                        moved |= window.listen(pace.meter);
                    }
                    if !moved {
                        std::thread::park();
                    }
                }
                // The figures of the movement that begins are drawn once a period of it passed.
                due = self.clock.now().saturating_add(pace.refresh);
            } else {
                std::thread::park_timeout(Duration::from_nanos(due.0.saturating_sub(now.0)));
            }
        }
        self.end(followed, replaced);
    }

    /// Takes the orders given since the last look: the windows let go, those that come. Whether
    /// some were given.
    fn take_orders(
        &self,
        pace: &mut Pace,
        followed: &mut Vec<Followed>,
        replaced: &mut Vec<Replaced>,
    ) -> bool {
        let targets = {
            let mut orders = self.desk.orders.locked();
            if !core::mem::take(&mut orders.new) {
                return false;
            }
            *pace = orders.pace;
            orders.targets.clone()
        };
        followed.retain_mut(|window| {
            let kept = targets
                .iter()
                .any(|target| Arc::ptr_eq(target, &window.target));
            if !kept {
                window.leave(replaced);
            }
            kept
        });
        for target in targets {
            if !followed
                .iter()
                .any(|window| Arc::ptr_eq(&target, &window.target))
            {
                target.shared.events.follow();
                followed.push(Followed {
                    target,
                    meter: Meter::default(),
                    shown: None,
                    sent: None,
                });
            }
        }
        true
    }

    /// Draws the figures of `window` and gives their picture to its graph: the picture before it,
    /// if one was replaced. Nothing is drawn before the window has an output, nor while a picture
    /// before is still on its way. An image is asked for a window whose panel appears, and for one
    /// just made again (`ordered`).
    ///
    /// # Errors
    ///
    /// What the card refused.
    fn draw(
        &self,
        window: &mut Followed,
        pace: Pace,
        ordered: bool,
    ) -> Result<Option<TextureId>, GpuError> {
        if window.sent.is_none() {
            let shared = &window.target.shared;
            let Some(device) = self.device.upgrade() else {
                return Ok(None);
            };
            let Some(format) = shared.output_format().filter(|format| draws_in(*format)) else {
                return Ok(None);
            };
            let lines = lines_of(&figures_of(window, &device));
            let dot = window.target.dot;
            let texels = texels_of(&lines, format, dot);
            window.sent = send(&device, &texels, extent_of(dot), format)?;
        }
        let Some(sent) = window.sent.take() else {
            return Ok(None);
        };
        match self.arrival(&sent, Duration::from_nanos(pace.refresh.0)) {
            Arrival::There => {
                window.target.cell.publish(Some(sent.picture));
                let before = window.shown.replace(sent.picture.texture);
                if ordered || before.is_none() {
                    window.target.shared.ask_image();
                }
                Ok(before)
            }
            Arrival::OnItsWay => {
                window.sent = Some(sent);
                Ok(None)
            }
            Arrival::Lost => {
                self.give_back(sent.picture.texture);
                Ok(None)
            }
        }
    }

    /// Waits for the card to hold the picture `sent`, `bound` at most, the device let go between two
    /// slices.
    fn arrival(&self, sent: &Sent, bound: Duration) -> Arrival {
        let until = self
            .clock
            .now()
            .saturating_add(NanoDuration::from_duration(bound));
        loop {
            let Some(device) = self.device.upgrade() else {
                return Arrival::Lost;
            };
            match point_of(&device, &sent.submitted) {
                Ok(Some(point)) => {
                    match device.wait_until(point, NanoDuration::from_duration(LOOK)) {
                        Ok(()) => return Arrival::There,
                        Err(GpuError::WaitTimedOut { .. }) => {}
                        Err(_) => return Arrival::Lost,
                    }
                }
                Ok(None) => std::thread::sleep(LOOK),
                Err(()) => return Arrival::Lost,
            }
            drop(device);
            if self.context.should_stop() || self.clock.now() >= until {
                return Arrival::OnItsWay;
            }
        }
    }

    /// Gives `picture` back to its device: whether it was taken, or the device is gone with it. A
    /// refusal, its queue of retirements full, passes: tried again.
    fn give_back(&self, picture: TextureId) -> bool {
        self.device
            .upgrade()
            .is_none_or(|device| device.destroy(DeviceObject::Texture(picture)).is_ok())
    }

    /// Writes the figures of the windows for the commands.
    fn keep_readings(&self, followed: &[Followed]) {
        let device = self.device.upgrade();
        *self.desk.readings.locked() = followed
            .iter()
            .filter_map(|window| {
                Some(Reading {
                    window: window.target.shared.window(),
                    figures: figures_of(window, device.as_ref()?),
                })
            })
            .collect();
    }

    /// Takes the pictures off their windows and gives them back, once no image reads them or after
    /// `END_WAIT`: an image that would still read one is lost and drawn again, never wrong.
    fn end(&self, followed: Vec<Followed>, mut replaced: Vec<Replaced>) {
        for mut window in followed {
            window.leave(&mut replaced);
        }
        let until = self
            .clock
            .now()
            .saturating_add(NanoDuration::from_duration(END_WAIT));
        while !replaced.is_empty() {
            let late = self.clock.now() >= until;
            replaced.retain(|old| !((late || old.unread()) && self.give_back(old.picture)));
            if late {
                return;
            }
            std::thread::sleep(LOOK);
        }
    }
}

impl Followed {
    /// Takes the notes written since the last look. Whether an image showed.
    fn listen(&mut self, rules: MeterRules) -> bool {
        let events = &self.target.shared.events;
        let mut shown = false;
        while let Some(event) = events.next() {
            shown |= self.meter.take(event, rules);
        }
        if events.take_missed() {
            self.meter.broken();
        }
        shown
    }

    /// Lets the window go: nobody notes its images any more, its pictures wait to be given back.
    fn leave(&mut self, replaced: &mut Vec<Replaced>) {
        let shared = &self.target.shared;
        shared.events.unfollow();
        self.target.cell.publish(None);
        let sent = self.sent.take().map(|sent| sent.picture.texture);
        for picture in [self.shown.take(), sent].into_iter().flatten() {
            replaced.push(Replaced::new(picture, shared));
        }
    }
}

/// Whether the output `shared` is among the windows followed.
fn is_followed(followed: &[Followed], shared: &Arc<OutputShared>) -> bool {
    followed
        .iter()
        .any(|window| Arc::ptr_eq(&window.target.shared, shared))
}

/// Says the refusal `error` of the card in the journal, once until it changes.
fn say(said: &mut Option<t3dd_base::ErrorCode>, error: &GpuError) {
    if said.replace(error.code()) != Some(error.code()) {
        t3dd_journal::journal!(
            warn,
            CHANNEL,
            "the panel of measures keeps its last figures: {}",
            error.to_string()
        );
    }
}

/// The figures of `window` now, on `device`.
fn figures_of(window: &Followed, device: &GpuDevice) -> Figures {
    let shared = &window.target.shared;
    let memory = device.memory_status();
    let period = shared.period().0;
    Figures {
        rates: window.meter.rates(),
        screen_hz: (period > 0).then(|| t3dd_base::seconds_from_nanoseconds(period).recip()),
        ram_bytes: t3dd_alloc::resident_bytes(),
        // What the system says the program uses; where it says nothing, what the engine took.
        gpu_bytes: Some(memory.used_bytes.unwrap_or(memory.taken_bytes)),
        image: shared.output().map(|(_, extent)| extent),
    }
}

/// The point the queue of the card signals once it ran `submitted`; `None` while it waits to leave.
///
/// # Errors
///
/// The submission will never run.
fn point_of(device: &GpuDevice, submitted: &BackgroundSubmit) -> Result<Option<TimelinePoint>, ()> {
    match *submitted {
        BackgroundSubmit::Submitted(point) => Ok(Some(point)),
        BackgroundSubmit::Queued(ticket) => match device.background_state(ticket) {
            Ok(BackgroundState::Submitted(point)) => Ok(Some(point)),
            Ok(BackgroundState::Pending) => Ok(None),
            Ok(BackgroundState::Lost | BackgroundState::Refused(_)) | Err(_) => Err(()),
        },
    }
}

/// Sends `texels` into a texture of `extent` in `format`, off the image; `None` while every
/// background region of the upload ring is busy: tried again at the next figures.
///
/// # Errors
///
/// What the card refused, the texture given back.
fn send(
    device: &GpuDevice,
    texels: &[u8],
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
) -> Result<Option<Sent>, GpuError> {
    let (Ok(account), Ok(name)) = (
        t3dd_alloc::declare_account(ACCOUNT),
        t3dd_collections::intern(PICTURE_NAME),
    ) else {
        // The process holds no account or no name more: the module declared the account already.
        return Ok(None);
    };
    let mut leased = match device.begin_background_region() {
        Ok(leased) => leased,
        Err(GpuError::UploadRegionBusy { .. }) => return Ok(None),
        Err(error) => return Err(error),
    };
    let usage = TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION);
    let texture = device.create_texture(
        &TextureDesc::one_level(extent, format, usage, account, name),
        None,
    )?;
    let mut submit = || {
        let mut tape = device.begin_copy(&PassHeader {
            pass: SEND_PASS,
            queue: QueueRole::Main,
            region: leased.pass_region(),
            accesses: &[],
        })?;
        tape.upload_texels(texels, texture, extent, format)?;
        let tape = tape.finish()?;
        device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut leased))
    };
    match submit() {
        Ok(submitted) => Ok(Some(Sent {
            picture: CurrentTexture {
                texture,
                extent,
                format,
            },
            submitted,
        })),
        Err(error) => {
            let _ = device.destroy(DeviceObject::Texture(texture));
            Err(error)
        }
    }
}
