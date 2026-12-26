//! The notifications of Windows, by the safe projections of `windows`, on their thread (`asker`).
//!
//! Windows shows the notifications of a program it knows by its identity, written in the registry of the
//! person at the first notification.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastActivatedEventArgs, ToastDismissalReason, ToastNotification,
    ToastNotificationManager, ToastNotifier,
};
use windows::core::{HSTRING, Interface as _};

use super::asker::{Call, Serve};
use super::names::{BUTTON, Names};
use super::toast::{registered_at, toast};
use crate::asked::AnswerOrigin;
use crate::notification::{
    NotificationAuthorization, NotificationEnd, NotificationRefusal, NotificationShared,
};

/// Fixed (format): the group of the notifications of the program, in the centre.
const GROUP: &str = "t3dd";

/// What the thread of the notifications serves for the program `identity`, shown under `name`.
pub(crate) fn server(
    notifications: Arc<NotificationShared>,
    identity: String,
    name: String,
) -> Serve {
    Arc::new(move |calls, _| serve(calls, &notifications, &identity, &name))
}

/// Serves the calls until nobody asks any more, then takes away what is left. The first notification
/// registers the program; one Windows did not register shows nothing, and the next one tries again.
fn serve(
    calls: &Receiver<Call>,
    notifications: &Arc<NotificationShared>,
    identity: &str,
    name: &str,
) {
    let mut toasts: Option<Toasts> = None;
    for call in calls {
        match call {
            Call::Read => notifications.say_authorization(match &toasts {
                Some(toasts) => authorization(&toasts.notifier),
                None => chosen(identity),
            }),
            Call::Ask(request) => {
                if toasts.is_none() {
                    toasts = Toasts::registered(identity, name);
                }
                let Some(toasts) = &toasts else {
                    notifications.refuse(request, NotificationRefusal::Failed);
                    continue;
                };
                let said = authorization(&toasts.notifier);
                notifications.say_allowed(request, said != NotificationAuthorization::Denied);
                // Windows may say nothing yet, which is not an agreement.
                notifications.say_authorization(said);
            }
            Call::Post(posted) => {
                let request = posted.request;
                let written = toast(&posted.notification, posted.sound);
                match toasts
                    .as_mut()
                    .map(|toasts| toasts.show(request, &written, posted.quiet, notifications))
                {
                    Some(Ok(())) => notifications.say_shown(request),
                    Some(Err(_)) | None => {
                        notifications.refuse(request, NotificationRefusal::Failed);
                    }
                }
            }
            Call::Withdraw(request) => {
                if let Some(toasts) = &mut toasts {
                    toasts.withdraw(request);
                }
            }
        }
    }
    // The loop of the windows may end before the module: nobody then withdrew them.
    if let Some(mut toasts) = toasts {
        let left: Vec<u64> = toasts.shown.keys().copied().collect();
        for request in left {
            toasts.withdraw(request);
        }
    }
}

/// What the person chose for the program `identity`, read without registering it: nothing is known of
/// one that never notified.
fn chosen(identity: &str) -> NotificationAuthorization {
    let known = windows_registry::CURRENT_USER.open(registered_at(identity));
    let notifier = known.ok().and_then(|_registered| {
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(identity)).ok()
    });
    notifier
        .as_ref()
        .map_or(NotificationAuthorization::Unknown, authorization)
}

/// What the person chose, as `notifier` says it; Windows may give no answer before the first
/// notification.
fn authorization(notifier: &ToastNotifier) -> NotificationAuthorization {
    match notifier.Setting() {
        Ok(NotificationSetting::Enabled) => NotificationAuthorization::Granted,
        Ok(_) => NotificationAuthorization::Denied,
        Err(_) => NotificationAuthorization::Unknown,
    }
}

/// Writes in the registry of the person the name Windows shows for `identity`.
fn register(identity: &str, name: &str) -> windows_registry::Result<()> {
    windows_registry::CURRENT_USER
        .create(registered_at(identity))?
        .set_string("DisplayName", name)
}

/// The notifications of the program, on their thread.
struct Toasts {
    notifier: ToastNotifier,
    identity: HSTRING,
    names: Names,
    /// Those the system took: it tells their ends as long as they are held.
    shown: BTreeMap<u64, ToastNotification>,
}

impl Toasts {
    /// Those of the program `identity`, once Windows knows it; none when it does not register it.
    fn registered(identity: &str, name: &str) -> Option<Self> {
        register(identity, name).ok()?;
        let identity = HSTRING::from(identity);
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&identity).ok()?;
        Some(Self {
            notifier,
            identity,
            names: Names::of_this_run(),
            shown: BTreeMap::new(),
        })
    }

    /// Hands `written` to the system; its end comes later, on a thread of the system.
    fn show(
        &mut self,
        request: u64,
        written: &str,
        quiet: bool,
        notifications: &Arc<NotificationShared>,
    ) -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(written))?;
        let made = ToastNotification::CreateToastNotification(&document)?;
        made.SetTag(&HSTRING::from(self.names.name(request)))?;
        made.SetGroup(&HSTRING::from(GROUP))?;
        made.SetSuppressPopup(quiet)?;
        let end = move |notifications: &Arc<NotificationShared>, end| {
            notifications
                .asked
                .answer(request, Some(end), AnswerOrigin::Person);
        };
        let told = Arc::clone(notifications);
        made.Activated(&TypedEventHandler::new(move |_, pressed| {
            let pressed: windows::core::Ref<'_, windows::core::IInspectable> = pressed;
            let pressed = pressed.ok()?.cast::<ToastActivatedEventArgs>()?;
            let by_action = pressed.Arguments()? == BUTTON;
            end(&told, NotificationEnd::Activated { by_action });
            Ok(())
        }))?;
        let told = Arc::clone(notifications);
        made.Dismissed(&TypedEventHandler::new(move |_, why| {
            let why: windows::core::Ref<'_, windows::UI::Notifications::ToastDismissedEventArgs> =
                why;
            // One whose time passed goes to the centre, where the person still finds it.
            if why.ok()?.Reason()? == ToastDismissalReason::UserCanceled {
                end(&told, NotificationEnd::Dismissed);
            }
            Ok(())
        }))?;
        let told = Arc::clone(notifications);
        made.Failed(&TypedEventHandler::new(move |_, _| {
            told.refuse(request, NotificationRefusal::Failed);
            Ok(())
        }))?;
        self.notifier.Show(&made)?;
        self.shown.insert(request, made);
        Ok(())
    }

    /// Takes `request` off the screen and out of the centre. What the system refuses is gone already.
    fn withdraw(&mut self, request: u64) {
        if let Some(shown) = self.shown.remove(&request) {
            let _gone = self.notifier.Hide(&shown);
            let tag = HSTRING::from(self.names.name(request));
            let _gone = ToastNotificationManager::History().and_then(|past| {
                past.RemoveGroupedTagWithId(&tag, &HSTRING::from(GROUP), &self.identity)
            });
        }
    }
}
