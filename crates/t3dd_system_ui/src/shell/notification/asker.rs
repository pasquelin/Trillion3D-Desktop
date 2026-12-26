//! The notifications handed to a thread of their own, where the service of the system answers each call,
//! late at times: the thread of the windows asks, and never waits but as the program ends.
//!
//! What the thread serves is the system's: `win32` under Windows, `desktop` under Linux.

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use t3dd_base::{NanoDuration, Nanos};
use t3dd_module::ModuleOpener;
use t3dd_tasks::{DedicatedClass, DedicatedContext, DedicatedSpec};

use super::NotificationBridge;
use crate::notification::{NotificationRefusal, NotificationRequest, NotificationShared};
use crate::settings::NotificationSettings;
use crate::sleeper::Sleeper;
use crate::state::Shared;

/// Fixed (format): the name of the thread, in the list of the threads.
const THREAD_NAME: &str = "t3dd-os-notifier";

/// What the thread of the windows asks.
pub(crate) enum Call {
    /// Read what the person said, and whether the system shows notifications.
    Read,
    /// Whether this request may show.
    Ask(u64),
    /// Show this request.
    Post(Posted),
    /// Take this request away.
    Withdraw(u64),
}

/// A notification to show.
pub(crate) struct Posted {
    pub(crate) request: u64,
    pub(crate) notification: NotificationRequest,
    /// Whether it plays the sound of the system.
    pub(crate) sound: bool,
    /// Whether it goes to the centre without showing on the screen.
    pub(crate) quiet: bool,
}

/// What a thread that waits for the system without holding itself is woken by. One the system holds in a
/// call reads nothing here.
#[derive(Debug, Default)]
pub(crate) struct Waking {
    /// The thread, asleep on the system: woken after each call, and at the end.
    pub(crate) sleeper: Sleeper,
    given_up: AtomicBool,
}

impl Waking {
    /// Whether the end waits no longer: a question without an answer is left there.
    #[cfg(target_os = "linux")]
    pub(crate) fn given_up(&self) -> bool {
        self.given_up.load(Ordering::SeqCst)
    }

    /// The end waits no longer.
    pub(crate) fn give_up(&self) {
        self.given_up.store(true, Ordering::SeqCst);
        self.sleeper.wake();
    }
}

/// Serves the calls until nobody asks any more, then takes away what is left.
pub(crate) type Serve = Arc<dyn Fn(&Receiver<Call>, &Waking) + Send + Sync>;

/// The notifications of the system, asked of their thread, which takes them away and ends with this value.
pub(crate) struct ThreadCenter {
    notifications: Arc<NotificationShared>,
    opener: ModuleOpener,
    class: DedicatedClass,
    /// Whether a window of the program is in front.
    in_front: Box<dyn Fn() -> bool>,
    serve: Serve,
    waking: Arc<Waking>,
    calls: Option<Sender<Call>>,
    /// Nothing is said there; it closes once the thread has taken its notifications away.
    over: Option<Receiver<()>>,
    /// When the end stops waiting for that; none before the end.
    until: Option<Nanos>,
    shared: Arc<Shared>,
}

impl Drop for ThreadCenter {
    /// The loop of the windows leaves before [`NotificationBridge::finish`] said yes: the program may end
    /// next, its threads with it. This one is given the time of its last calls.
    fn drop(&mut self) {
        self.close();
        if let Some(over) = &self.over {
            let wait = self.shared.values.load().notification.stop_wait_ms;
            let _closed = over.recv_timeout(Duration::from_millis(u64::from(wait)));
        }
        self.waking.give_up();
    }
}

impl ThreadCenter {
    pub(crate) fn new(
        notifications: Arc<NotificationShared>,
        opener: ModuleOpener,
        class: DedicatedClass,
        in_front: Box<dyn Fn() -> bool>,
        shared: Arc<Shared>,
        serve: Serve,
    ) -> Self {
        Self {
            notifications,
            opener,
            class,
            in_front,
            serve,
            waking: Arc::default(),
            calls: None,
            over: None,
            until: None,
            shared,
        }
    }

    /// Hands `call` to the thread: whether it lives.
    fn call(&self, call: Call) -> bool {
        let sent = self.calls.as_ref().map(|calls| calls.send(call));
        self.waking.sleeper.wake();
        matches!(sent, Some(Ok(())))
    }

    /// Hands `call`, that of `request`, which is refused when no thread takes it.
    fn call_of(&self, request: u64, call: Call) {
        if !self.call(call) {
            self.notifications
                .refuse(request, NotificationRefusal::Failed);
        }
    }

    /// Nobody asks any more.
    fn close(&mut self) {
        self.calls = None;
        self.waking.sleeper.wake();
    }
}

impl NotificationBridge for ThreadCenter {
    fn open(&mut self) -> Result<(), NotificationRefusal> {
        if self.notifications.identity.is_none() {
            return Err(NotificationRefusal::Failed);
        }
        let (calls, received) = channel();
        let (ends, over) = channel::<()>();
        let (serve, waking) = (Arc::clone(&self.serve), Arc::clone(&self.waking));
        let spec = DedicatedSpec {
            class: Some(self.class.class()),
            ..DedicatedSpec::sleeping_service(THREAD_NAME)
        };
        let body = move |_: &DedicatedContext| {
            serve(&received, &waking);
            drop(ends);
        };
        self.opener
            .spawn_dedicated(spec, Box::new(body))
            .map_err(|_| NotificationRefusal::Failed)?;
        self.calls = Some(calls);
        self.over = Some(over);
        Ok(())
    }

    fn read_authorization(&mut self) {
        let _heard = self.call(Call::Read);
    }

    /// Neither Windows nor a desktop of Linux asks the person: they follow what they chose in their
    /// settings.
    fn ask(&mut self, request: u64) {
        self.call_of(request, Call::Ask(request));
    }

    fn post(
        &mut self,
        request: u64,
        notification: &NotificationRequest,
        settings: &NotificationSettings,
    ) {
        let quiet = !settings.while_in_front && (self.in_front)();
        let posted = Posted {
            request,
            notification: notification.clone(),
            sound: settings.sound && !quiet,
            quiet,
        };
        self.call_of(request, Call::Post(posted));
    }

    fn withdraw(&mut self, request: u64) {
        let _heard = self.call(Call::Withdraw(request));
    }

    fn finish(&mut self, now: Nanos) -> bool {
        self.close();
        let wait = self.shared.values.load().notification.stop_wait_ms;
        let until = *self
            .until
            .get_or_insert(now.saturating_add(NanoDuration::from_millis(u64::from(wait))));
        self.over
            .take_if(|over| now >= until || over.try_recv() == Err(TryRecvError::Disconnected));
        let ended = self.over.is_none();
        if ended {
            self.waking.give_up();
        }
        ended
    }
}
