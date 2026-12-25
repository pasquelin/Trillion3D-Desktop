//! The thread that follows the choices of the desktop: it reads them by the portal of the settings, on
//! the bus of the session, then waits for each change. It sleeps the rest of the time, and ends when
//! the module stops.

use core::future::{Future, poll_fn};
use core::pin::{Pin, pin};
use core::sync::atomic::Ordering;
use core::task::Poll;
use core::time::Duration;

use zbus::export::futures_core::Stream;
use zbus::proxy::{OwnerChangedStream, SignalStream};
use zbus::{Error, Message, OwnedVariant, Proxy, Variant, connection::Builder, fdo};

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
    let said = zbus::block_on(until_stopped(shared, watch(shared, answer_within, changed)));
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
    let mut services = pin!(portal.receive_owner_changed().await?);
    let mut changes = pin!(portal.receive_signal(CHANGED).await?);
    let (mut said, _) = read_all(&portal).await;
    shared.desktop.say(said.clone());
    changed();
    while let Some(heard) = heard(services.as_mut(), changes.as_mut()).await {
        let before = said.clone();
        // A portal that came after its first silence, or another one: what it says is read whole.
        let silent = matches!(said.source, DesktopSource::Refused(_));
        if silent || matches!(heard, Heard::Service) {
            let (read, whole) = read_all(&portal).await;
            // One that comes back and cannot answer yet changes nothing of what was said.
            if silent || whole {
                said = read;
            }
        }
        if let Heard::Change(message) = heard
            && let Ok((group, name, value)) = message
                .body()
                .deserialize::<(String, String, OwnedVariant)>()
            && let Some(key) = DesktopKey::of_names(&group, &name)
        {
            said.take(key, value_of(&value).as_ref());
        }
        if said != before {
            shared.desktop.say(said.clone());
            changed();
        }
    }
    Ok(())
}

/// What the bus says after the first read.
enum Heard {
    /// The portal came, or came back.
    Service,
    /// A choice changed: the message that says it.
    Change(Message),
}

/// The next word of the bus: from `services` who serves the portal, from `changes` what it says; none
/// once the connection ended.
async fn heard(
    mut services: Pin<&mut OwnerChangedStream<'_>>,
    mut changes: Pin<&mut SignalStream<'_>>,
) -> Option<Heard> {
    poll_fn(|context| {
        while let Poll::Ready(owner) = services.as_mut().poll_next(context) {
            match owner {
                Some(Some(_)) => return Poll::Ready(Some(Heard::Service)),
                // Gone: what it said last holds until another one comes.
                Some(None) => {}
                None => return Poll::Ready(None),
            }
        }
        changes
            .as_mut()
            .poll_next(context)
            .map(|message| message.map(Heard::Change))
    })
    .await
}

/// Every choice followed, as the desktop says it now, and whether each key had its answer.
async fn read_all(portal: &Proxy<'_>) -> (DesktopChoices, bool) {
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
    let whole = refusal.is_none();
    said.source = match refusal {
        Some(why) if !answered => DesktopSource::Refused(why),
        _ => DesktopSource::Followed,
    };
    (said, whole)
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
