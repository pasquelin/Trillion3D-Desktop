//! The program of a test image of the calibrator, launched beside the editor
//! (docs/design/mires.md, amendment 1, A1.2 D, A1.7; docs/design/editeur.md §3.12, step 7).
//!
//! A view of a test image runs the engine's example `p2-image-d-essai` as a child of the editor,
//! one program per launch: a crash costs that view alone (D11). The program makes one image,
//! writes it to a PNG file and ends by itself; it holds no link, so nothing is sent to it while it
//! runs.
//!
//! **The editor never waits on a child** (D3, D13). [`Children::launch`] spawns the program and a
//! thread of its own, `t3dd-test-image`, and returns: the thread reads the end of the program
//! (the end of its standard output, without polling), reaps it, reads its file, decodes the PNG,
//! puts the image in a pane and scales it to the size its pane was last laid at
//! (`ImagePane::prepare`), then hands the pane to the loop and wakes it. The loop takes what
//! came ([`Children::take`]) with no wait and no allocation, and moves the pane in.
//!
//! **Nothing outlives it.** Each launch writes in a folder of its own under a folder of the
//! editor in the temporary folder of the system, out of the repository; the thread removes it
//! once the image is read, or once the program is stopped. Closing a view, launching it again or
//! closing the editor stops its program: killed while it is not reaped (a lock that the stop and
//! the reaping take in turn: the number of a process reaped, which the system may give again, is
//! never signalled); the editor does not wait for its end. A program left by an editor that
//! crashed ends by itself at the end of its one image: it is never launched with a window.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_controls::widgets::{ImagePane, Look, Rect};
use t3dd_gpu::BackendChoice;

/// Fixed (format): the name of the program of the test image, beside the editor's (both built
/// in the same folder: `cargo build -p p2-image-d-essai`).
pub(crate) const PROGRAM: &str = "p2-image-d-essai";

/// Fixed (format): the name of the file of the test image in the folder of a launch.
const IMAGE_FILE: &str = "test-image.png";

/// Fixed (format): the name of the file the program writes what it says to, in the folder of a
/// launch: the end of it says why it failed.
const SAID_FILE: &str = "program.log";

/// Fixed (format): the name of the thread that waits for a program and reads its image.
const THREAD: &str = "t3dd-test-image";

/// Fixed (format): the folder of the editor's images of test in the temporary folder of the
/// system, followed by the number of its process: two editors never share one.
const FOLDER_PREFIX: &str = "t3dd-editor-test-images-";

/// Fixed (format): the channels of a pixel of grey with its alpha, as a PNG file holds it.
const GREY_ALPHA_CHANNELS: usize = 2;

/// Fixed (structure): the bytes of the end of what a program said that a failure quotes: the
/// last lines of an error, never a whole journal in a pane.
const SAID_TAIL: usize = 600;

/// Where the program of the test image is, and the folder its launches write in.
#[derive(Debug, Clone)]
pub(crate) struct ChildSetup {
    pub(crate) program: PathBuf,
    pub(crate) folder: PathBuf,
}

impl ChildSetup {
    /// The program beside the editor's, and a folder of this process in the temporary folder.
    pub(crate) fn beside_the_editor() -> Self {
        let program = std::env::current_exe()
            .ok()
            .and_then(|editor| editor.parent().map(|folder| folder.join(PROGRAM)))
            .unwrap_or_else(|| PathBuf::from(PROGRAM));
        let folder = std::env::temp_dir().join(format!("{FOLDER_PREFIX}{}", std::process::id()));
        Self { program, folder }
    }
}

/// What a launch gives the loop: the view, the launch, and the pane of its image, or why there
/// is none.
pub(crate) struct Delivered {
    pub(crate) view: u32,
    pub(crate) launch: u32,
    pub(crate) image: Result<ImagePane, String>,
}

/// A program running for a view: its view and its launch, the program until it is reaped (taken
/// under the lock by the stop, or by the thread to reap it), and whether it is stopped.
struct Run {
    view: u32,
    launch: u32,
    child: Arc<Mutex<Option<Child>>>,
    stopped: Arc<AtomicBool>,
    room: Arc<AtomicU64>,
}

/// The size of a room, its width and its height, in one word: written by the loop, read by the
/// thread of a launch without a lock.
fn packed(room: Rect) -> u64 {
    let side = |length: i64| u64::from(u32::try_from(length.max(0)).unwrap_or(u32::MAX));
    (side(room.w) << u32::BITS) | side(room.h)
}

/// The room of the size `word` holds ([`packed`]), at the corner.
fn unpacked(word: u64) -> Rect {
    let height = word & u64::from(u32::MAX);
    let width = word >> u32::BITS;
    Rect::new(0, 0, width.cast_signed(), height.cast_signed())
}

impl Run {
    /// Stops it: killed if it is not reaped yet; the thread then removes its folder. Never waits.
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(child) = child.as_mut() {
            // A program that ended already is not reaped: killing it does nothing.
            let _ = child.kill();
        }
    }
}

/// The programs of the test images running, and where their images come back.
pub(crate) struct Children {
    setup: ChildSetup,
    runs: Vec<Run>,
    sent: Sender<Delivered>,
    came: Receiver<Delivered>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Children {
    /// None running; `wake` wakes the loop once an image came.
    pub(crate) fn new(setup: ChildSetup, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (sent, came) = channel();
        Self {
            setup,
            runs: Vec::new(),
            sent,
            came,
            wake,
        }
    }

    /// Whether the launch `launch` of the view `view` runs or ran.
    pub(crate) fn launched(&self, view: u32, launch: u32) -> bool {
        self.runs
            .iter()
            .any(|run| run.view == view && run.launch == launch)
    }

    /// The views that have a program, each once.
    pub(crate) fn views(&self) -> impl Iterator<Item = u32> + '_ {
        self.runs.iter().map(|run| run.view)
    }

    /// The image of the view `view` is shown in a room of the size of `room` now: the program of
    /// the view scales its image to it. A word written, no lock, no allocation.
    pub(crate) fn set_room(&self, view: u32, room: Rect) {
        for run in self.runs.iter().filter(|run| run.view == view) {
            run.room.store(packed(room), Ordering::Relaxed);
        }
    }

    /// Launches the program of the test image on `backend` for the launch `launch` of the view
    /// `view`, its image to be scaled for a pane of the size of `pane` (as laid last, or as
    /// [`Self::set_room`] says by then) with `look`; a program of the view still running is
    /// stopped first. Returns at once: the program and its image are read on a
    /// thread of their own. Why it could not start, if it could not.
    pub(crate) fn launch(
        &mut self,
        (view, launch): (u32, u32),
        backend: BackendChoice,
        (look, pane): (Look, Rect),
    ) -> Result<(), String> {
        self.stop(view);
        let folder = self.setup.folder.join(format!("{view}-{launch}"));
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("its folder {}: {error}", folder.display()))?;
        let said = std::fs::File::create(folder.join(SAID_FILE))
            .map_err(|error| format!("its journal: {error}"))?;
        let spawned = Command::new(&self.setup.program)
            .arg("--project")
            .arg(&folder)
            .args(["--file", IMAGE_FILE, "--backend", backend.as_str()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(said))
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(format!(
                    "the program {} did not start ({error}): build it beside the editor, \
                     cargo build -p {PROGRAM}",
                    self.setup.program.display()
                ));
            }
        };
        let output = child.stdout.take();
        let child = Arc::new(Mutex::new(Some(child)));
        let stopped = Arc::new(AtomicBool::new(false));
        let room = Arc::new(AtomicU64::new(packed(pane)));
        let waited = Waited {
            view,
            launch,
            child: Arc::clone(&child),
            stopped: Arc::clone(&stopped),
            room: Arc::clone(&room),
            folder,
            sent: self.sent.clone(),
            wake: Arc::clone(&self.wake),
        };
        let thread = std::thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || waited.run(output, look));
        let run = Run {
            view,
            launch,
            child,
            stopped,
            room,
        };
        if let Err(error) = thread {
            run.stop();
            return Err(format!("its thread did not start: {error}"));
        }
        // The thread is never joined: it ends with its program, the editor never waits for it.
        self.runs.push(run);
        Ok(())
    }

    /// Stops the program of the view `view`, if one runs: it is killed, its folder removed by its
    /// thread. Never waits.
    pub(crate) fn stop(&mut self, view: u32) {
        self.runs.retain(|run| {
            if run.view == view {
                run.stop();
                false
            } else {
                true
            }
        });
    }

    /// Gives `take` each image or failure that came since, without waiting and without
    /// allocating.
    pub(crate) fn take(&mut self, mut take: impl FnMut(Delivered)) {
        loop {
            match self.came.try_recv() {
                Ok(delivered) => take(delivered),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }
}

impl Drop for Children {
    /// The editor closes: every program it launched is stopped, and the folder of its images
    /// removed (the closing of the editor, not an image).
    fn drop(&mut self) {
        for run in &self.runs {
            run.stop();
        }
        let _ = std::fs::remove_dir_all(&self.setup.folder);
    }
}

/// What the thread of a launch holds.
struct Waited {
    view: u32,
    launch: u32,
    child: Arc<Mutex<Option<Child>>>,
    stopped: Arc<AtomicBool>,
    room: Arc<AtomicU64>,
    folder: PathBuf,
    sent: Sender<Delivered>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Waited {
    /// Waits for the end of the program (the end of its standard output), reaps it, then, unless
    /// it was stopped, reads its image into a pane scaled with `look` for the room of its view as
    /// the loop last laid it, and hands it to the loop; its folder is removed in every case.
    fn run(self, output: Option<std::process::ChildStdout>, look: Look) {
        // The answer of the program, read to its end: the end of the stream is the end of the
        // program, waited for without polling.
        let mut answer = Vec::new();
        if let Some(mut output) = output {
            let _ = output.read_to_end(&mut answer);
        }
        // Taken under the lock: from now on the stop never signals it, so its number, reaped
        // below, is never signalled again.
        let child = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let status = child.map(|mut child| child.wait());
        if self.stopped.load(Ordering::Acquire) {
            let _ = std::fs::remove_dir_all(&self.folder);
            return;
        }
        let image = match status {
            Some(Ok(status)) if status.success() => read_image(&self.folder.join(IMAGE_FILE))
                .and_then(|(size, rgba)| {
                    let mut image = ImagePane::new();
                    image
                        .show(size, &rgba)
                        .map_err(|error| format!("its image: {error}"))?;
                    image.prepare(&look, unpacked(self.room.load(Ordering::Relaxed)));
                    Ok(image)
                }),
            Some(Ok(status)) => Err(format!(
                "the program ended with {status}: {}",
                said_tail(&self.folder.join(SAID_FILE))
            )),
            Some(Err(error)) => Err(format!("its end could not be read: {error}")),
            None => Err("it was stopped".to_owned()),
        };
        let _ = std::fs::remove_dir_all(&self.folder);
        let delivered = Delivered {
            view: self.view,
            launch: self.launch,
            image,
        };
        if self.sent.send(delivered).is_ok() {
            (self.wake)();
        }
    }
}

/// The end of what the program said in `path`, at most [`SAID_TAIL`] bytes, cut at a boundary of
/// a character.
fn said_tail(path: &Path) -> String {
    let said = std::fs::read(path).unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    let said = said.trim_end();
    let mut start = said.len().saturating_sub(SAID_TAIL);
    while !said.is_char_boundary(start) {
        start += 1;
    }
    said[start..].to_owned()
}

/// The image of the PNG file at `path`: its width and its height, and its pixels, red, green,
/// blue, alpha, rows packed top to bottom. Every colour type of the format is read: a palette, a
/// grey and sixteen bits are made eight-bit colours, an image without alpha opaque.
pub(crate) fn read_image(path: &Path) -> Result<((u32, u32), Vec<u8>), String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("its file {}: {error}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("its file is no PNG: {error}"))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "its image is too large".to_owned())?;
    let mut read = vec![0; size];
    let frame = reader
        .next_frame(&mut read)
        .map_err(|error| format!("its image: {error}"))?;
    read.truncate(frame.buffer_size());
    let (width, height) = (frame.width, frame.height);
    let rgba = match frame.color_type {
        png::ColorType::Rgba => read,
        png::ColorType::Rgb => read
            .as_chunks::<{ crate::numbers::RGB_CHANNELS }>()
            .0
            .iter()
            .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
            .collect(),
        png::ColorType::GrayscaleAlpha => read
            .as_chunks::<GREY_ALPHA_CHANNELS>()
            .0
            .iter()
            .flat_map(|[grey, alpha]| [*grey, *grey, *grey, *alpha])
            .collect(),
        png::ColorType::Grayscale => read
            .iter()
            .flat_map(|grey| [*grey, *grey, *grey, u8::MAX])
            .collect(),
        png::ColorType::Indexed => {
            return Err("its palette was not expanded".to_owned());
        }
    };
    Ok(((width, height), rgba))
}

#[cfg(test)]
mod tests;
