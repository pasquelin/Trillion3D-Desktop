//! The notifications of the desktop of Linux, on their thread (`asker`), by `zbus`: its service of
//! notifications shows them (`service`), or its portal (`portal`), by the choice of
//! `system_ui.notification.linux_way`.
//!
//! The thread sleeps on the calls of the main thread and on the words of the desktop at once. Each question
//! has a bounded time. The bus gives the messages in the order the desktop sent them: a word heard before
//! the answer that gave a notification its number speaks of another one.

#[cfg(test)]
mod tests;

use core::cell::Cell;
use core::future::{pending, poll_fn};
use core::pin::Pin;
use core::task::Poll;
use core::time::Duration;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use zbus::connection::Builder;
use zbus::export::futures_core::Stream as _;
use zbus::fdo::DBusProxy;
use zbus::message::Sequence;
use zbus::names::BusName;
use zbus::proxy::{self, CacheProperties, OwnerChangedStream, SignalStream};
use zbus::{Connection, Message, OwnedVariant, Proxy, Variant};

use super::asker::{Call, Posted, Serve, Waking};
use super::markup::push_escaped;
use super::names::{BODY, BUTTON, Names};
use crate::asked::AnswerOrigin;
use crate::bus::{BusRefusal, connection, is_named, refusal_of};
use crate::drawn::portal;
use crate::notification::{
    NotificationAuthorization, NotificationEnd, NotificationRefusal, NotificationShared,
};
use crate::settings::LinuxNotifier;
use crate::state::Shared;

/// Fixed (format): the service of notifications of a desktop, and its object.
const SERVICE: &str = "org.freedesktop.Notifications";
const SERVICE_OBJECT: &str = "/org/freedesktop/Notifications";
/// Fixed (format): the part of the portal that shows notifications.
const PORTAL_PART: &str = "org.freedesktop.portal.Notification";
/// Fixed (format): how the portal says that the person refuses the notifications of the program.
const NOT_ALLOWED: &str = "org.freedesktop.portal.Error.NotAllowed";

/// Fixed (format): a press, told by both; the end of a notification, told by the service alone.
const PRESSED: &str = "ActionInvoked";
const CLOSED: &str = "NotificationClosed";
/// Fixed (format): the name of a press on the body, for the service.
const SERVICE_BODY: &str = "default";
/// Fixed (format): why the service closed a notification: the person did. Its time passed, a call closed
/// it, or nothing is said: nobody did.
const CLOSED_BY_THE_PERSON: u32 = 2;
/// Fixed (format): what a service may be able to do: read the body as markup, show a button.
const READS_MARKUP: &str = "body-markup";
const SHOWS_ACTIONS: &str = "actions";
/// Fixed (format): the urgency of a notification: one a desktop may keep off the screen.
const LOW: u8 = 0;
/// Fixed (format): the urgency of any other.
const NORMAL: u8 = 1;
/// Fixed (format): the sound of a message, by its name in the themes of sounds of the desktops.
const SOUND: &str = "message-new-instant";
/// Fixed (format): the time the desktop gives a notification itself.
const TIME_OF_THE_DESKTOP: i32 = -1;
/// Fixed (format): the first version of the portal that is told the sound and the place.
const SOUND_AND_PLACE_SINCE: u32 = 2;

/// What the thread of the notifications serves for the program `identity`, shown under `name`.
pub(crate) fn server(
    notifications: Arc<NotificationShared>,
    shared: Arc<Shared>,
    identity: String,
    name: String,
) -> Serve {
    Arc::new(move |calls, waking| {
        let mut desktop = Desktop {
            notifications: &notifications,
            shared: &shared,
            waking,
            identity: &identity,
            name: &name,
            names: Names::of_this_run(),
            bus: None,
            way: LinuxNotifier::Service,
        };
        desktop.serve(calls);
    })
}

/// What the desktop is asked of by the choice `chosen`, in the order it is. In a sandbox the portal comes
/// first; out of one it does not know the program, and may take a notification it never shows.
const fn ways(chosen: LinuxNotifier, sandboxed: bool) -> &'static [LinuxNotifier] {
    match chosen {
        LinuxNotifier::Auto if sandboxed => &[LinuxNotifier::Portal, LinuxNotifier::Service],
        LinuxNotifier::Auto | LinuxNotifier::Service => &[LinuxNotifier::Service],
        LinuxNotifier::Portal => &[LinuxNotifier::Portal],
    }
}

/// Where a way is, on the bus.
struct Address {
    service: &'static str,
    object: &'static str,
    /// The interface that shows notifications.
    part: &'static str,
}

/// Where `way` is.
const fn address(way: LinuxNotifier) -> Address {
    match way {
        LinuxNotifier::Portal => Address {
            service: portal::SERVICE,
            object: portal::OBJECT,
            part: PORTAL_PART,
        },
        LinuxNotifier::Auto | LinuxNotifier::Service => Address {
            service: SERVICE,
            object: SERVICE_OBJECT,
            part: SERVICE,
        },
    }
}

/// Why the desktop shows no notification, by the error it gave.
fn why(error: &zbus::Error) -> NotificationRefusal {
    if let zbus::Error::MethodError(name, ..) = error
        && name.as_str() == NOT_ALLOWED
    {
        return NotificationRefusal::Denied;
    }
    match refusal_of(error) {
        BusRefusal::Absent => NotificationRefusal::NoService,
        BusRefusal::Silent => NotificationRefusal::Silent,
        BusRefusal::Refused => NotificationRefusal::Failed,
    }
}

/// `words` without the characters no desktop shows; the bus carries no zero.
fn plain(words: &str) -> String {
    let shown = |one: &char| !one.is_control() || matches!(one, '\n' | '\t');
    words.chars().filter(shown).collect()
}

/// `words` as a service that reads markup shows them: words, never a part of the format.
fn marked(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    push_escaped(&mut out, &plain(words));
    out
}

/// A way to the desktop, and what it says.
struct Way {
    of: LinuxNotifier,
    proxy: Proxy<'static>,
    /// Its words, in the order it sent them.
    said: Pin<Box<SignalStream<'static>>>,
    /// Who serves it, at each change.
    owners: Pin<Box<OwnerChangedStream<'static>>>,
}

impl Way {
    async fn new(connection: &Connection, of: LinuxNotifier) -> zbus::Result<Self> {
        let to = address(of);
        let proxy: Proxy<'static> = proxy::Builder::new(connection)
            .destination(to.service)
            .path(to.object)
            .interface(to.part)
            // Read again each time: the desktop may start another service meanwhile.
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        // Heard before the first question: no word is lost between the two.
        let owners = Box::pin(proxy.receive_owner_changed().await?);
        let said = Box::pin(proxy.receive_all_signals().await?);
        Ok(Self {
            of,
            proxy,
            said,
            owners,
        })
    }

    /// What the service can do; an error where it does not answer.
    /// With it, who answered on the bus.
    async fn abilities(&self) -> zbus::Result<(Vec<String>, String)> {
        let answer = self.proxy.call_method("GetCapabilities", &()).await?;
        let by = answer.header().sender().map(ToString::to_string);
        Ok((answer.body().deserialize()?, by.unwrap_or_default()))
    }

    /// The version of the portal; an error where it does not answer, or shows no notification.
    async fn version(&self) -> zbus::Result<u32> {
        self.proxy.get_property("version").await
    }
}

/// A notification the desktop took.
struct Shown {
    way: LinuxNotifier,
    /// Its number for the service; none for the portal, which has a name of ours.
    id: u32,
    /// Where the answer that gave this number came: what was said before speaks of another one.
    since: Sequence,
    /// Who took it, on the bus: it is lost when this one leaves, and no other one speaks of it.
    owner: String,
}

/// The connection to the bus, and what is followed there.
struct Bus {
    connection: Connection,
    ways: Vec<Way>,
    shown: BTreeMap<u64, Shown>,
}

/// What the desktop says.
enum Heard {
    /// A word of the way.
    Said(LinuxNotifier, Message),
    /// The way is served by this one now; by nobody with none.
    Served(LinuxNotifier, Option<String>),
    /// The bus is gone.
    Gone,
}

/// What wakes the thread.
enum Turn {
    Call(Call),
    Heard(Heard),
    /// Nobody asks any more.
    Over,
}

impl Bus {
    /// `of`, followed from its first need.
    async fn way(&mut self, of: LinuxNotifier) -> zbus::Result<&Way> {
        let at = match self.ways.iter().position(|way| way.of == of) {
            Some(at) => at,
            None => {
                self.ways.push(Way::new(&self.connection, of).await?);
                self.ways.len() - 1
            }
        };
        Ok(&self.ways[at])
    }

    /// Whether `of` answers.
    async fn answers(&mut self, of: LinuxNotifier) -> zbus::Result<()> {
        let way = self.way(of).await?;
        if of == LinuxNotifier::Portal {
            way.version().await.map(drop)
        } else {
            way.abilities().await.map(drop)
        }
    }

    /// The next word of the desktop.
    async fn heard(&mut self) -> Heard {
        poll_fn(|context| {
            for way in &mut self.ways {
                match way.said.as_mut().poll_next(context) {
                    Poll::Ready(Some(said)) => return Poll::Ready(Heard::Said(way.of, said)),
                    Poll::Ready(None) => return Poll::Ready(Heard::Gone),
                    Poll::Pending => {}
                }
                // The last change alone: one may have left, and another come, before this is read.
                let mut last = None;
                while let Poll::Ready(change) = way.owners.as_mut().poll_next(context) {
                    match change {
                        Some(owner) => last = Some(owner),
                        None => return Poll::Ready(Heard::Gone),
                    }
                }
                if let Some(owner) = last {
                    let owner = owner.map(|owner| owner.to_string());
                    return Poll::Ready(Heard::Served(way.of, owner));
                }
            }
            Poll::Pending
        })
        .await
    }

    /// Asks the service to show `posted`, in the place of the one it replaces, without a flicker.
    async fn shown_by_the_service(
        &mut self,
        posted: &Posted,
        identity: &str,
        name: &str,
    ) -> zbus::Result<()> {
        let asked = &posted.notification;
        let before = asked.replaces.and_then(|of| self.shown.get(&of));
        let before = before.filter(|shown| shown.way == LinuxNotifier::Service);
        let before = before.map(|shown| (shown.id, shown.owner.clone()));
        let way = self.way(LinuxNotifier::Service).await?;
        let (abilities, by) = way.abilities().await?;
        // Another service gives the same numbers to notifications that are not ours.
        let before = before.filter(|(_, owner)| *owner == by);
        let before = before.map_or(0, |(id, _)| id);
        let can = |ability| abilities.iter().any(|one| one == ability);
        let body = if can(READS_MARKUP) {
            marked(&asked.body)
        } else {
            plain(&asked.body)
        };
        // One that shows no button may open a box in its place when it is asked one.
        let mut actions = Vec::new();
        let button = plain(asked.action.as_deref().unwrap_or_default());
        if can(SHOWS_ACTIONS) {
            // Some desktops show the words of a press on the body: the name of the program.
            actions.extend([SERVICE_BODY, name]);
            if !button.is_empty() {
                actions.extend([BUTTON, &*button]);
            }
        }
        let mut hints = HashMap::from([
            (
                "urgency",
                Variant::from(if posted.quiet { LOW } else { NORMAL }),
            ),
            ("desktop-entry", Variant::from(identity)),
            ("suppress-sound", Variant::from(!posted.sound)),
        ]);
        if posted.sound {
            hints.insert("sound-name", Variant::from(SOUND));
        }
        let title = plain(&asked.title);
        let icon = "";
        let words = (
            name,
            before,
            icon,
            &*title,
            &*body,
            actions,
            hints,
            TIME_OF_THE_DESKTOP,
        );
        let answer = way.proxy.call_method("Notify", &words).await?;
        let id: u32 = answer.body().deserialize()?;
        let owner = answer.header().sender().map(ToString::to_string);
        // One the service did not put in the same place stays to be closed.
        if let Some(replaced) = asked.replaces.filter(|_| id == before) {
            self.shown.remove(&replaced);
        }
        let shown = Shown {
            way: LinuxNotifier::Service,
            id,
            since: answer.recv_position(),
            owner: owner.unwrap_or_default(),
        };
        self.shown.insert(posted.request, shown);
        Ok(())
    }

    /// Asks the portal to show `posted` under the name `called`.
    async fn shown_by_the_portal(&mut self, posted: &Posted, called: &str) -> zbus::Result<()> {
        let bus = DBusProxy::new(&self.connection).await?;
        let way = self.way(LinuxNotifier::Portal).await?;
        let version = way.version().await?;
        let asked = &posted.notification;
        let urgency = if posted.quiet { "low" } else { "normal" };
        let mut words = HashMap::from([
            ("title", Variant::from(plain(&asked.title))),
            ("body", Variant::from(plain(&asked.body))),
            ("priority", Variant::from(urgency)),
            ("default-action", Variant::from(BODY)),
        ]);
        if let Some(button) = &asked.action {
            let button = HashMap::from([
                ("label", Variant::from(plain(button))),
                ("action", Variant::from(BUTTON)),
            ]);
            words.insert("buttons", Variant::from(vec![button]));
        }
        if version >= SOUND_AND_PLACE_SINCE {
            let sound = if posted.sound { "default" } else { "silent" };
            words.insert("sound", Variant::from(sound));
            if posted.quiet {
                words.insert("display-hint", Variant::from(vec!["tray"]));
            }
        }
        // Read first: one that leaves meanwhile is then heard to leave.
        let owner = bus.get_name_owner(BusName::try_from(portal::SERVICE)?);
        let owner = owner
            .await
            .map_err(|error| zbus::Error::FDO(Box::new(error)))?;
        let shown = Shown {
            way: LinuxNotifier::Portal,
            id: 0,
            since: Sequence::default(),
            owner: owner.to_string(),
        };
        let answer = way
            .proxy
            .call_method("AddNotification", &(called, words))
            .await;
        // One the portal was slow to take may show later: it is withdrawn by its name, which is ours.
        if let Err(error) = &answer
            && refusal_of(error) != BusRefusal::Silent
        {
            return answer.map(drop);
        }
        self.shown.insert(posted.request, shown);
        answer.map(drop)
    }

    /// Takes `request`, called `called`, off the screen. What the desktop refuses is gone already.
    async fn withdraw(&mut self, request: u64, called: &str) {
        let Some(shown) = self.shown.remove(&request) else {
            return;
        };
        let to = address(shown.way);
        let (object, part) = (to.object, Some(to.part));
        let bus = &self.connection;
        let _gone = if shown.way == LinuxNotifier::Portal {
            bus.call_method(
                Some(to.service),
                object,
                part,
                "RemoveNotification",
                &(called,),
            )
            .await
        } else {
            // To the one that took it alone: another service gives its number to another program.
            let owner = Some(&*shown.owner);
            bus.call_method(owner, object, part, "CloseNotification", &(shown.id,))
                .await
        };
    }

    /// The request the service numbers `id` in the word `said`. Another service gives the same numbers
    /// again: it speaks of its own.
    fn numbered(&self, id: u32, said: &Message) -> Option<u64> {
        let (header, at) = (said.header(), said.recv_position());
        let by = header.sender()?.as_str();
        let of = |shown: &Shown| {
            shown.way == LinuxNotifier::Service
                && shown.id == id
                && shown.owner == by
                && shown.since < at
        };
        let mut shown = self.shown.iter();
        shown
            .find(|(_, shown)| of(shown))
            .map(|(&request, _)| request)
    }
}

/// The notifications of the program, on their thread.
struct Desktop<'a> {
    notifications: &'a NotificationShared,
    shared: &'a Shared,
    waking: &'a Waking,
    identity: &'a str,
    name: &'a str,
    names: Names,
    /// None before the first need, and once the bus left.
    bus: Option<Bus>,
    /// The last way that answered: the one asked to show.
    way: LinuxNotifier,
}

impl Desktop<'_> {
    fn serve(&mut self, calls: &Receiver<Call>) {
        loop {
            match self.turn(calls) {
                Turn::Call(Call::Read) => {
                    // The portal refused, and the person chose the other way since.
                    let denied = NotificationAuthorization::Denied;
                    if self.notifications.authorization() == denied
                        && !self.ways().contains(&self.way)
                    {
                        self.notifications
                            .say_authorization(NotificationAuthorization::Unknown);
                    }
                    let lack = self.lack();
                    self.notifications.say_lack(lack);
                }
                Turn::Call(Call::Ask(request)) => self.ask(request),
                Turn::Call(Call::Post(posted)) => self.post(&posted),
                Turn::Call(Call::Withdraw(request)) => self.withdraw(request),
                // A desktop of Linux registers no program.
                Turn::Call(Call::Clear) => {}
                Turn::Heard(heard) => self.hear(heard),
                Turn::Over => break,
            }
        }
        self.leave();
    }

    /// Leaves the bus, if it was reached.
    fn leave(&mut self) {
        if let Some(bus) = self.bus.take() {
            let _closed = self.answered(bus.connection.close());
        }
    }

    /// What `question` ends with; none once the end waits no longer.
    fn answered<T>(&self, question: impl Future<Output = T>) -> Option<T> {
        let over = || self.waking.given_up();
        zbus::block_on(self.waking.sleeper.unless(over, question))
    }

    /// The next call, or the next word of the desktop; the thread sleeps meanwhile.
    fn turn(&mut self, calls: &Receiver<Call>) -> Turn {
        let called = Cell::new(None);
        let over = || match calls.try_recv() {
            Ok(call) => {
                called.set(Some(call));
                true
            }
            Err(TryRecvError::Disconnected) => true,
            Err(TryRecvError::Empty) => false,
        };
        let bus = self.bus.as_mut();
        let heard = async {
            match bus {
                Some(bus) => bus.heard().await,
                None => pending().await,
            }
        };
        let heard = zbus::block_on(self.waking.sleeper.unless(over, heard));
        match (heard, called.take()) {
            (Some(heard), _) => Turn::Heard(heard),
            (None, Some(call)) => Turn::Call(call),
            (None, None) => Turn::Over,
        }
    }

    /// The ways the settings let take now.
    fn ways(&self) -> &'static [LinuxNotifier] {
        let chosen = self.shared.values.load().notification.linux_way;
        ways(chosen, ashpd::is_sandboxed())
    }

    /// The bus, reached at its first need, and again for another delay: a connection keeps its own. Not
    /// while the desktop shows a notification, whose end is said there alone.
    fn reached(&mut self) -> Result<&mut Bus, NotificationRefusal> {
        let within = self.shared.values.load().os_dialog.portal_answer_ms;
        let within = Duration::from_millis(u64::from(within));
        let kept =
            |bus: &Bus| !bus.shown.is_empty() || bus.connection.method_timeout() == Some(within);
        if !self.bus.as_ref().is_none_or(kept) {
            self.leave();
        }
        if self.bus.is_none() {
            let over = || self.waking.given_up();
            let made = connection(Builder::session(), &self.waking.sleeper, over, within);
            let connection = match made {
                Some(Ok(connection)) => connection,
                Some(Err(error)) if refusal_of(&error) == BusRefusal::Silent => {
                    return Err(NotificationRefusal::Silent);
                }
                // Without a bus of the session, no desktop to ask.
                Some(Err(_)) | None => return Err(NotificationRefusal::NoService),
            };
            self.bus = Some(Bus {
                connection,
                ways: Vec::new(),
                shown: BTreeMap::new(),
            });
        }
        self.bus.as_mut().ok_or(NotificationRefusal::NoService)
    }

    /// Why the desktop would show nothing, asking its services nothing and starting none.
    fn lack(&mut self) -> Option<NotificationRefusal> {
        let ways = self.ways();
        let connection = match self.reached() {
            Ok(bus) => bus.connection.clone(),
            Err(why) => return Some(why),
        };
        let here = self.answered(async {
            for &way in ways {
                // A bus that does not say it leaves the service to be asked.
                if is_named(&connection, address(way).service)
                    .await
                    .unwrap_or(true)
                {
                    return true;
                }
            }
            false
        });
        (here == Some(false)).then_some(NotificationRefusal::NoService)
    }

    /// Finds the way `request` is shown by: the first that answers.
    fn ask(&mut self, request: u64) {
        let mut lack = NotificationRefusal::NoService;
        for &way in self.ways() {
            self.notifications.say_way(request, way.name());
            let waking = self.waking;
            let answers = self.reached().map(|bus| {
                let over = || waking.given_up();
                zbus::block_on(waking.sleeper.unless(over, bus.answers(way)))
            });
            match answers {
                Ok(Some(Ok(()))) => {
                    self.way = way;
                    self.notifications.say_lack(None);
                    // The desktop does not say what the person chose, which is not an agreement.
                    self.notifications
                        .say_authorization(NotificationAuthorization::Unknown);
                    self.notifications.say_allowed(request, true);
                    return;
                }
                Ok(Some(Err(error))) => {
                    // One that is not here says less than the way before it did.
                    let said = why(&error);
                    if said != NotificationRefusal::NoService {
                        lack = said;
                    }
                }
                Ok(None) => {}
                Err(why) => lack = why,
            }
        }
        // The bus left before anything was followed there: the next one is reached again.
        self.bus.take_if(|bus| bus.ways.is_empty());
        self.notifications.say_lack(Some(lack));
        self.notifications.refuse(request, lack);
    }

    fn post(&mut self, posted: &Posted) {
        let request = posted.request;
        // Closed since it was asked.
        if !self.notifications.asked.waits(request) {
            return;
        }
        let (waking, way) = (self.waking, self.way);
        let (identity, name) = (self.identity, self.name);
        let called = self.names.name(request);
        let on_screen =
            |bus: Option<&Bus>, of: &u64| bus.is_some_and(|bus| bus.shown.contains_key(of));
        let replaced = posted.notification.replaces;
        let replaced = replaced.filter(|of| on_screen(self.bus.as_ref(), of));
        let shown = self.reached().map(|bus| {
            let over = || waking.given_up();
            let question = async {
                if way == LinuxNotifier::Portal {
                    bus.shown_by_the_portal(posted, &called).await
                } else {
                    bus.shown_by_the_service(posted, identity, name).await
                }
            };
            zbus::block_on(waking.sleeper.unless(over, question))
        });
        let refusal = match shown {
            Ok(Some(Ok(()))) => {
                self.notifications.say_shown(request);
                // The new one took its place on the screen, even if it was closed meanwhile.
                if let Some(replaced) = replaced.filter(|of| !on_screen(self.bus.as_ref(), of)) {
                    self.notifications.asked.close(replaced);
                }
                return;
            }
            Ok(Some(Err(error))) => why(&error),
            Ok(None) => NotificationRefusal::Silent,
            Err(why) => why,
        };
        if refusal == NotificationRefusal::Denied {
            self.notifications
                .say_authorization(NotificationAuthorization::Denied);
        }
        self.notifications.refuse(request, refusal);
    }

    fn withdraw(&mut self, request: u64) {
        let called = self.names.name(request);
        let waking = self.waking;
        if let Some(bus) = &mut self.bus {
            let over = || waking.given_up();
            let withdrawn = bus.withdraw(request, &called);
            let _gone = zbus::block_on(waking.sleeper.unless(over, withdrawn));
        }
    }

    /// Ends the notifications the desktop says ended.
    fn hear(&mut self, heard: Heard) {
        let Some(bus) = &mut self.bus else {
            return;
        };
        let asked = &self.notifications.asked;
        match heard {
            Heard::Said(way, said) => {
                let Some((request, end, origin)) = ended(bus, &self.names, way, &said) else {
                    return;
                };
                // Its number is dead once the service closed it: nothing is left to withdraw.
                if end == NotificationEnd::Dismissed {
                    bus.shown.remove(&request);
                }
                asked.answer(request, Some(end), origin);
            }
            Heard::Served(way, owner) => {
                let left = |shown: &Shown| shown.way == way && Some(&shown.owner) != owner.as_ref();
                let lost = bus.shown.iter().filter(|(_, shown)| left(shown));
                let lost: Vec<u64> = lost.map(|(&request, _)| request).collect();
                for request in lost {
                    // The service took its notifications along. Those of the portal may stay on the screen:
                    // they are withdrawn, by the one that comes next.
                    if way != LinuxNotifier::Portal {
                        bus.shown.remove(&request);
                    }
                    asked.answer(request, None, AnswerOrigin::System);
                }
            }
            Heard::Gone => {
                let lost: Vec<u64> = bus.shown.keys().copied().collect();
                self.bus = None;
                for request in lost {
                    asked.answer(request, None, AnswerOrigin::System);
                }
            }
        }
    }
}

/// The notification `said` ends, how, and by whom; none for a word that ends none of ours.
fn ended(
    bus: &Bus,
    names: &Names,
    way: LinuxNotifier,
    said: &Message,
) -> Option<(u64, NotificationEnd, AnswerOrigin)> {
    let header = said.header();
    let (word, body) = (header.member()?.as_str(), said.body());
    if way == LinuxNotifier::Portal {
        let (called, pressed, _): (String, String, Vec<OwnedVariant>) =
            body.deserialize().ok().filter(|_| word == PRESSED)?;
        let request = names.request(&called)?;
        let end = pressed_end(&pressed)?;
        return bus
            .shown
            .contains_key(&request)
            .then_some((request, end, AnswerOrigin::Person));
    }
    let of = |id| bus.numbered(id, said);
    match word {
        PRESSED => {
            let (id, pressed): (u32, String) = body.deserialize().ok()?;
            Some((of(id)?, pressed_end(&pressed)?, AnswerOrigin::Person))
        }
        CLOSED => {
            let (id, why): (u32, u32) = body.deserialize().ok()?;
            Some((of(id)?, NotificationEnd::Dismissed, closed_by(why)))
        }
        _ => None,
    }
}

/// The end a press named `pressed` gives; none for a name that is not ours.
fn pressed_end(pressed: &str) -> Option<NotificationEnd> {
    let by_action = match pressed {
        BUTTON => true,
        BODY | SERVICE_BODY => false,
        _ => return None,
    };
    Some(NotificationEnd::Activated { by_action })
}

/// Who closed a notification, by the reason of the service.
const fn closed_by(why: u32) -> AnswerOrigin {
    if why == CLOSED_BY_THE_PERSON {
        AnswerOrigin::Person
    } else {
        AnswerOrigin::System
    }
}
