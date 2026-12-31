//! The server of X11, as the hand of a person and as the eye that looks at the screen: shared by the
//! tests of real windows.

use std::error::Error;

use t3dd_math::PAIR_PARTS;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ClientMessageEvent, ConnectionExt as _,
    EventMask, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

pub(crate) type Done<T> = Result<T, Box<dyn Error + Send + Sync>>;

/// Fixed (test): the main button of the pointer.
pub(crate) const MAIN_BUTTON: u8 = 1;

pub(crate) struct Server {
    pub(crate) x11: RustConnection,
    pub(crate) root: u32,
}

impl Server {
    pub(crate) fn new() -> Done<Self> {
        let (x11, screen) = x11rb::connect(None)?;
        let root = x11.setup().roots[screen].root;
        Ok(Self { x11, root })
    }

    /// An event of the hand, made by the server itself.
    pub(crate) fn fake(&self, kind: u8, detail: u8, [x, y]: [i16; PAIR_PARTS]) -> Done<()> {
        self.x11
            .xtest_fake_input(kind, detail, 0, self.root, x, y, 0)?
            .check()?;
        Ok(())
    }

    /// Puts the pointer at `at` of the screen.
    pub(crate) fn points_at(&self, at: [i16; PAIR_PARTS]) -> Done<()> {
        self.fake(MOTION_NOTIFY_EVENT, 0, at)
    }

    pub(crate) fn button(&self, button: u8, down: bool) -> Done<()> {
        let kind = if down {
            BUTTON_PRESS_EVENT
        } else {
            BUTTON_RELEASE_EVENT
        };
        self.fake(kind, button, [0, 0])
    }

    /// The number of the name `name`.
    pub(crate) fn atom(&self, name: &str) -> Done<u32> {
        Ok(self.x11.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    /// The words of the property `name` of `window`.
    pub(crate) fn words(&self, window: u32, name: u32) -> Option<Vec<u32>> {
        let read = self
            .x11
            .get_property(false, window, name, AtomEnum::ANY, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        read.value32().map(Iterator::collect)
    }

    /// The windows the manager lists.
    pub(crate) fn clients(&self) -> Done<Vec<u32>> {
        let list = self.atom("_NET_CLIENT_LIST")?;
        Ok(self.words(self.root, list).unwrap_or_default())
    }

    /// Asks the manager of the windows `name` with `words`, about `window`, as a bar of the desktop does.
    pub(crate) fn asks_manager(&self, window: u32, name: &str, words: [u32; 5]) -> Done<()> {
        let event = ClientMessageEvent::new(32, window, self.atom(name)?, words);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.x11
            .send_event(false, self.root, mask, event)?
            .check()?;
        Ok(())
    }

    /// The corner of `window` on the screen, and its size.
    pub(crate) fn frame_of(&self, window: u32) -> Done<([i16; PAIR_PARTS], [u16; PAIR_PARTS])> {
        let size = self.x11.get_geometry(window)?.reply()?;
        let at = self
            .x11
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        Ok(([at.dst_x, at.dst_y], [size.width, size.height]))
    }
}
