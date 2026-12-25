//! The thread that follows the choices of the desktop: it reads them by the portal of the settings, on
//! the bus of the session, then waits for each change. It sleeps the rest of the time, and ends when
//! the module stops.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::sync::atomic::Ordering;
use core::task::Poll;
use core::time::Duration;

use zbus::export::futures_core::Stream;
use zbus::{Error, OwnedVariant, Proxy, Variant, connection::Builder, fdo};

use crate::desktop::{DesktopChoices, DesktopKey, DesktopSource, DesktopValue};
use crate::state::Shared;

/// Fixed (format): the service, the object and the interface of the portal of the settings.
const SERVICE: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";

/// Fixed (format): the read of one key, the older one a portal may have alone, the word of a change,
/// and the refusal of a key the desktop does not say.
const READ: &str = "ReadOne";
const OLDER_READ: &str = "Read";
const CHANGED: &str = "SettingChanged";
const NOT_SAID: &str = "org.freedesktop.portal.Error.NotFound";

/// Follows the desktop until the module stops; `changed` is called after each change written.
pub(crate) fn follow(shared: &Shared, answer_within: Duration, changed: &dyn Fn()) {
    let said = zbus::block_on(until_stopped(shared, async {
        watch(shared, answer_within, changed).await
    }));
    // The desktop left, or there is no bus: what it said last does not hold any more.
    if let Some(why) = said {
        shared.desktop.say(DesktopChoices {
            source: DesktopSource::Refused(why),
            ..DesktopChoices::default()
        });
        changed();
    }
}

/// What `work` ends with; none when the module stopped before.
async fn until_stopped<T>(shared: &Shared, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    poll_fn(|context| {
        shared.desktop.follower_waits(context.waker());
        if shared.stopping.load(Ordering::SeqCst) {
            return Poll::Ready(None);
        }
        work.as_mut().poll(context).map(Some)
    })
    .await
}

/// Reads every choice, then each change: why it ended.
async fn watch(shared: &Shared, answer_within: Duration, changed: &dyn Fn()) -> String {
    match watched(shared, answer_within, changed).await {
        Ok(()) => "the connection to the desktop ended".to_owned(),
        Err(error) => error.to_string(),
    }
}

/// As [`watch`].
async fn watched(
    shared: &Shared,
    answer_within: Duration,
    changed: &dyn Fn(),
) -> Result<(), Error> {
    let connection = Builder::session()
        .method_timeout(answer_within)
        .build()
        .await?;
    let portal = Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).await?;
    // Heard before the first read, so that no change is lost between the two.
    let mut changes = pin!(portal.receive_signal(CHANGED).await?);
    let mut said = read_all(&portal).await;
    shared.desktop.say(said.clone());
    changed();
    while let Some(message) = poll_fn(|context| changes.as_mut().poll_next(context)).await {
        let body = message.body();
        let Ok((group, name, value)) = body.deserialize::<(String, String, OwnedVariant)>() else {
            continue;
        };
        let Some(key) = DesktopKey::of_names(&group, &name) else {
            continue;
        };
        let before = said.clone();
        if matches!(said.source, DesktopSource::Refused(_)) {
            // The portal came after its first silence.
            said = read_all(&portal).await;
        }
        said.take(key, value_of(&value).as_ref());
        if said != before {
            shared.desktop.say(said.clone());
            changed();
        }
    }
    Ok(())
}

/// Every choice followed, as the desktop says it now.
async fn read_all(portal: &Proxy<'_>) -> DesktopChoices {
    let mut said = DesktopChoices::default();
    let mut refusal = None;
    let mut answered = false;
    for &key in DesktopKey::ALL {
        match read(portal, key).await {
            Ok(value) => {
                answered = true;
                said.take(key, value.as_deref().and_then(value_of).as_ref());
            }
            Err(error) => {
                refusal = Some(error.to_string());
                // Without its service, each other key would wait as long for the same answer.
                break;
            }
        }
    }
    said.source = match refusal {
        Some(why) if !answered => DesktopSource::Refused(why),
        _ => DesktopSource::Followed,
    };
    said
}

/// The value of `key`; none when the desktop does not say it.
async fn read(portal: &Proxy<'_>, key: DesktopKey) -> Result<Option<OwnedVariant>, Error> {
    let [group, name] = key.names();
    let first = portal.call(READ, &(group, name)).await;
    let answer = match first {
        Err(Error::FDO(refusal)) if matches!(*refusal, fdo::Error::UnknownMethod(_)) => {
            portal.call(OLDER_READ, &(group, name)).await
        }
        answer => answer,
    };
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(Error::MethodError(refusal, ..)) if refusal.as_str() == NOT_SAID => Ok(None),
        Err(error) => Err(error),
    }
}

/// `value` out of the format of the bus; none for a form no key has.
fn value_of(value: &Variant<'_>) -> Option<DesktopValue> {
    match value {
        // The older read wraps its answer once more.
        Variant::Variant(inner) => value_of(inner),
        Variant::Str(text) => Some(DesktopValue::Text(text.as_str().to_owned())),
        Variant::U32(number) => Some(DesktopValue::Number(*number)),
        Variant::Structure(ends) => match ends.fields() {
            [left, right] => Some(DesktopValue::Ends(names(left)?, names(right)?)),
            _ => None,
        },
        _ => None,
    }
}

/// The names of a list of names.
fn names(value: &Variant<'_>) -> Option<Vec<String>> {
    let Variant::Array(names) = value else {
        return None;
    };
    names
        .inner()
        .iter()
        .map(|name| match name {
            Variant::Str(name) => Some(name.as_str().to_owned()),
            _ => None,
        })
        .collect()
}
