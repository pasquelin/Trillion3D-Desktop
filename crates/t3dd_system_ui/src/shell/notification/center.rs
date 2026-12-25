//! The centre of notifications of macOS.

use std::sync::Arc;

use objc2::MainThreadMarker;
use t3dd_metal_bridge::{
    NotificationCenter, NotificationInFront, NotificationPermission, NotificationPress,
    NotificationWords,
};

use super::NotificationBridge;
use super::names::Names;
use crate::asked::AnswerOrigin;
use crate::notification::{
    NotificationAuthorization, NotificationEnd, NotificationRefusal, NotificationRequest,
    NotificationShared,
};
use crate::settings::NotificationSettings;
use crate::state::Shared;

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
    fn open(&mut self) -> Result<(), NotificationRefusal> {
        let Some(main) = MainThreadMarker::new() else {
            return Err(NotificationRefusal::Failed);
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
                    banner: values.notification.while_in_front,
                    sound: values.notification.sound,
                }
            }),
        );
        match self.center {
            Some(_) => Ok(()),
            None => Err(NotificationRefusal::NoBundle),
        }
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

    fn ask(&mut self, request: u64) {
        let notifications = Arc::clone(&self.notifications);
        if let Some(center) = &self.center {
            center.ask_permission(Box::new(move |allowed| {
                notifications.say_allowed(request, allowed);
            }));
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
                        notifications.say_shown(request);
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
