//! The centre of notifications of macOS.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use objc2::MainThreadMarker;
use t3dd_metal_bridge::{
    NotificationCenter, NotificationInFront, NotificationPermission, NotificationPress,
    NotificationWords,
};

use super::NotificationBridge;
use crate::asked::AnswerOrigin;
use crate::notification::{
    NotificationAuthorization, NotificationEnd, NotificationRefusal, NotificationRequest,
    NotificationShared, NotificationState,
};
use crate::settings::NotificationSettings;
use crate::state::Shared;

/// The names of the notifications of one run of the program: the centre keeps those of the runs
/// before, whose numbers are the same.
#[derive(Clone, Debug)]
pub(crate) struct Names(String);

impl Names {
    /// Those of this run, by its process and the time of the clock.
    pub(crate) fn of_this_run() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_nanos());
        Self(format!("t3dd.{}.{now}.", std::process::id()))
    }

    pub(crate) fn name(&self, request: u64) -> String {
        format!("{}{request}", self.0)
    }

    /// The request `name` names; none for one of another run.
    pub(crate) fn request(&self, name: &str) -> Option<u64> {
        name.strip_prefix(&self.0)?.parse().ok()
    }
}

/// The end the act of a person gives.
fn end_of(press: NotificationPress) -> NotificationEnd {
    match press {
        NotificationPress::Body => NotificationEnd::Activated { by_action: false },
        NotificationPress::Action => NotificationEnd::Activated { by_action: true },
        NotificationPress::Dismissed => NotificationEnd::Dismissed,
    }
}

/// The centre, reached at its first need.
pub(crate) struct SystemCenter {
    notifications: Arc<NotificationShared>,
    shared: Arc<Shared>,
    names: Names,
    center: Option<NotificationCenter>,
}

impl SystemCenter {
    pub(crate) fn new(notifications: Arc<NotificationShared>, shared: Arc<Shared>) -> Self {
        Self {
            notifications,
            shared,
            names: Names::of_this_run(),
            center: None,
        }
    }
}

impl NotificationBridge for SystemCenter {
    fn open(&mut self) -> bool {
        let Some(main) = MainThreadMarker::new() else {
            return false;
        };
        let (notifications, names) = (Arc::clone(&self.notifications), self.names.clone());
        let shared = Arc::clone(&self.shared);
        self.center = NotificationCenter::install(
            main,
            Box::new(move |name, press| {
                if let Some(request) = names.request(name) {
                    let end = Some(end_of(press));
                    notifications
                        .asked
                        .answer(request, end, AnswerOrigin::Person);
                }
            }),
            Box::new(move || {
                let values = shared.values.load();
                NotificationInFront {
                    shown: values.notification.while_in_front,
                    sound: values.notification.sound,
                }
            }),
        );
        self.center.is_some()
    }

    fn read_authorization(&mut self) {
        let notifications = Arc::clone(&self.notifications);
        if let Some(center) = &self.center {
            center.read_permission(Box::new(move |said| {
                notifications.say_authorization(match said {
                    NotificationPermission::NotAsked => NotificationAuthorization::NotAsked,
                    NotificationPermission::Granted => NotificationAuthorization::Granted,
                    NotificationPermission::Denied => NotificationAuthorization::Denied,
                });
            }));
        }
    }

    fn ask(&mut self, request: u64, settings: &NotificationSettings) {
        let notifications = Arc::clone(&self.notifications);
        if let Some(center) = &self.center {
            center.ask_permission(
                settings.sound,
                Box::new(move |allowed| notifications.say_allowed(request, allowed)),
            );
        }
    }

    fn post(
        &mut self,
        request: u64,
        notification: &NotificationRequest,
        settings: &NotificationSettings,
    ) {
        let notifications = Arc::clone(&self.notifications);
        if let Some(center) = &self.center {
            let words = NotificationWords {
                title: &notification.title,
                body: &notification.body,
                action: notification.action.as_deref(),
                sound: settings.sound,
            };
            center.post(
                &self.names.name(request),
                &words,
                Box::new(move |taken| {
                    if taken {
                        notifications.asked.say(request, NotificationState::Shown);
                    } else {
                        notifications.refuse(request, NotificationRefusal::Failed);
                    }
                }),
            );
        }
    }

    fn withdraw(&mut self, request: u64) {
        if let Some(center) = &self.center {
            center.withdraw(&self.names.name(request));
        }
    }
}
