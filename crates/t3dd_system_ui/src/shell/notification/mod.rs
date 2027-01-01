//! The notifications handed to the system, at each turn of the main thread.
//!
//! At rest a turn reads three flags: no call to the system, no allocation, no wake asked. The centre of the
//! system is reached at the first notification, or the first reading of what the person said, never before.

#[cfg(any(target_os = "linux", windows))]
pub(crate) mod asker;
#[cfg(target_os = "macos")]
pub(crate) mod center;
#[cfg(target_os = "linux")]
pub(crate) mod desktop;
#[cfg(any(target_os = "linux", windows, test))]
mod markup;
mod names;
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) mod program;
#[cfg(test)]
mod tests;
#[cfg(any(windows, test))]
mod toast;
#[cfg(windows)]
pub(crate) mod win32;

use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_platform::HeaderWindows;

use super::SystemPart;
use crate::notification::{
    NotificationRefusal, NotificationRequest, NotificationShared, NotificationState,
};
use crate::settings::NotificationSettings;
use crate::state::Shared;

/// The calls to the centre of notifications, on the main thread. The answers come on any thread, to the
/// notifications shared.
pub(crate) trait NotificationBridge {
    /// Reaches the centre, or says why it may not be called. Shows nothing.
    fn open(&mut self) -> Result<(), NotificationRefusal>;
    /// Reads what the person said, asking them nothing.
    fn read_authorization(&mut self);
    /// Has the person asked, once by the system, whether they allow `request`.
    fn ask(&mut self, request: u64);
    /// Hands `request` to the system.
    fn post(
        &mut self,
        request: u64,
        notification: &NotificationRequest,
        settings: &NotificationSettings,
    );
    /// Takes `request` away.
    fn withdraw(&mut self, request: u64);
    /// Takes off what the system keeps of the program: nothing where it registers none.
    fn clear(&mut self) {}
    /// Asks nothing more, without waiting: whether those withdrawn are gone, or are waited for no longer.
    /// Asked again until then.
    fn finish(&mut self, _now: Nanos) -> bool {
        true
    }
}

/// The notifications, on the main thread.
pub(crate) struct NotificationsLine {
    notifications: Arc<NotificationShared>,
    shared: Arc<Shared>,
    bridge: Box<dyn NotificationBridge>,
    opened: bool,
    /// Those the person was asked about.
    asked: Vec<u64>,
    /// Those handed to the system.
    posted: Vec<u64>,
    /// When the end of the last ones is looked at again.
    again: Option<Nanos>,
    ended: bool,
}

impl NotificationsLine {
    pub(crate) fn new(
        notifications: Arc<NotificationShared>,
        shared: Arc<Shared>,
        bridge: Box<dyn NotificationBridge>,
    ) -> Self {
        Self {
            notifications,
            shared,
            bridge,
            opened: false,
            asked: Vec::new(),
            posted: Vec::new(),
            again: None,
            ended: false,
        }
    }

    /// Takes all of them away, one still being answered included.
    fn withdraw_all(&mut self) {
        for request in self.posted.drain(..) {
            self.bridge.withdraw(request);
        }
    }

    /// Takes away those that wait no more.
    fn withdraw_ended(&mut self) {
        let (kept, bridge) = (&self.notifications.asked, &mut self.bridge);
        self.asked.retain(|&request| kept.waits(request));
        self.posted.retain(|&request| {
            let waits = kept.waits(request);
            if !waits {
                bridge.withdraw(request);
            }
            waits
        });
    }
}

impl Drop for NotificationsLine {
    /// The loop of the windows may leave before the module stops: nobody else takes them away then.
    fn drop(&mut self) {
        self.withdraw_all();
    }
}

impl SystemPart for NotificationsLine {
    fn serve(&mut self, _windows: &mut dyn HeaderWindows, now: Nanos) {
        if self.notifications.asked.ended() {
            self.withdraw_all();
            self.ended = self.bridge.finish(now);
            self.again = (!self.ended).then(|| self.shared.next_look(now));
            return;
        }
        let read = self.notifications.take_read();
        let clear = self.notifications.take_clear();
        if !self.notifications.asked.take_changed() && !read && !clear {
            return;
        }
        self.withdraw_ended();
        let pending = self.notifications.asked.pending();
        if !self.opened && (read || clear || !pending.is_empty()) {
            if let Err(why) = self.bridge.open() {
                for kept in pending {
                    self.notifications.refuse(kept.request, why);
                }
                return;
            }
            self.opened = true;
        }
        if clear {
            // Before the next ones, which register the program again.
            self.bridge.clear();
        }
        if read {
            self.bridge.read_authorization();
        }
        let settings = self.shared.values.load().notification.clone();
        for kept in pending {
            let request = kept.request;
            match kept.state {
                // Switched off while the person was asked: never shown.
                NotificationState::Asked | NotificationState::Allowed
                    if !settings.enabled && !self.posted.contains(&request) =>
                {
                    self.notifications
                        .refuse(request, NotificationRefusal::Disabled);
                }
                NotificationState::Asked if !self.asked.contains(&request) => {
                    self.asked.push(request);
                    self.bridge.ask(request);
                }
                NotificationState::Allowed if !self.posted.contains(&request) => {
                    self.posted.push(request);
                    self.bridge.post(request, &kept.asked, &settings);
                }
                _ => {}
            }
        }
    }

    fn due(&self) -> Option<Nanos> {
        self.again
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
