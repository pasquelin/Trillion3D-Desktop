//! The notifications handed to the system, at each turn of the main thread.
//!
//! At rest a turn reads three flags: no call to the system, no allocation, no wake asked. The centre of the
//! system is reached at the first notification, or the first reading of what the person said, never before.

#[cfg(target_os = "macos")]
pub(crate) mod center;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_platform::{HeaderWindows, WindowId};

use super::SystemPart;
use crate::notification::{
    NotificationAuthorization, NotificationRefusal, NotificationRequest, NotificationShared,
    NotificationState,
};
use crate::settings::NotificationSettings;
use crate::state::Shared;

/// The calls to the centre of notifications, on the main thread. The answers come on any thread, to the
/// notifications shared.
pub(crate) trait NotificationBridge {
    /// Reaches the centre: whether it may be called. Shows nothing.
    fn open(&mut self) -> bool;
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
            ended: false,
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

impl SystemPart for NotificationsLine {
    fn closing(&mut self, _window: WindowId) {}

    fn serve(&mut self, _windows: &mut dyn HeaderWindows, _now: Nanos) {
        if self.notifications.asked.ended() {
            // All of them, one still being answered included: this line is not called again.
            for request in self.posted.drain(..) {
                self.bridge.withdraw(request);
            }
            self.ended = true;
            return;
        }
        let read = self.notifications.take_read();
        if !self.notifications.asked.take_changed() && !read {
            return;
        }
        self.withdraw_ended();
        let pending = self.notifications.asked.pending();
        if !self.opened && (read || !pending.is_empty()) {
            self.opened = self.bridge.open();
        }
        if !self.opened {
            for kept in pending {
                self.notifications
                    .refuse(kept.request, NotificationRefusal::NoBundle);
            }
            return;
        }
        if read {
            self.bridge.read_authorization();
        }
        let settings = self.shared.values.load().notification.clone();
        let mut unasked = false;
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
                    if self.notifications.may_ask(settings.kept) {
                        self.asked.push(request);
                        self.bridge.ask(request);
                    } else {
                        unasked = true;
                        if self.notifications.authorization() == NotificationAuthorization::Denied {
                            self.notifications
                                .refuse(request, NotificationRefusal::Denied);
                        }
                    }
                }
                NotificationState::Allowed if !self.posted.contains(&request) => {
                    self.posted.push(request);
                    self.bridge.post(request, &kept.asked, &settings);
                }
                _ => {}
            }
        }
        // The person may have answered elsewhere, in the settings of the system.
        if unasked {
            self.bridge.read_authorization();
        }
    }

    fn due(&self) -> Option<Nanos> {
        None
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
