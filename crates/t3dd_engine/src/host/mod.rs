//! What a server of a host without a track receives, and the state of the host. The facade does not
//! link a server of MCP (a crate of a tool never enters a game): it gives the program of the host
//! what it serves with ([`ServedBy`]), and counts what its loop and its server do ([`HostState`],
//! read by the command `engine.host.status`).

mod serve;
mod status;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use t3dd_command::{AuthorKind, CallOrigin, CallSource, Effect, Grants, Registry};
use t3dd_reflect::Reflect;
use t3dd_settings::SettingSetDecl;
use t3dd_tasks::{DedicatedSpec, DedicatedThread, Scheduler};

pub use serve::Serve;
pub use status::{HOST_SET, HostStatus};

/// The counters a server of the host reads of itself: its gate and its router.
pub trait ServerCounters: Send + Sync {
    /// The envelopes no call waited for, left with the registry.
    fn unclaimed_envelopes(&self) -> u64;
    /// The rounds of the router.
    fn router_rounds(&self) -> u64;
    /// The times the router fell asleep.
    fn router_sleeps(&self) -> u64;
    /// The calls asleep until a place of the table is given back.
    fn calls_waiting_for_a_place(&self) -> u64;
}

/// What follows a set the program passed: called on the thread of the facade, at the lot that
/// changed the set, with its new values.
pub type SetFollower = Box<dyn Fn(&dyn Reflect) + Send + Sync>;

/// The state of the host, counted by its loop and read without a lock by `engine.host.status`;
/// published with the registry of commands. It holds nothing that holds the registry: the
/// counters of the server by a weak reference, the wakes by their counter alone.
pub struct HostState {
    /// The service lots run.
    pub(crate) lots: AtomicU64,
    /// The lots that applied a change of a set of settings.
    pub(crate) changed_lots: AtomicU64,
    /// The times the loop slept, counted once it woke to work: a return of its park that
    /// finds nothing to do is no sleep.
    pub(crate) sleeps: AtomicU64,
    /// The wakes given by the journal: a writer, the end of a thread or a request of the file
    /// that took the armed wake, a wake given again for a rest missed, one given before the loop
    /// first ran. Such a wake runs no lot and counts no sleep: the loop posts the drain where it
    /// decides to sleep. Shared with the waker of the journal, which holds nothing else of this
    /// state.
    pub(crate) journal_wakes: Arc<AtomicU64>,
    /// The drains of the journal the loop posted.
    pub(crate) drains_posted: AtomicU64,
    /// The wakes given by an emitter of events on another thread than the loop's, the first
    /// since the last pass of the sorter: none of them runs a lot. Shared with what wakes the
    /// loop, which holds nothing else of this state.
    pub(crate) event_wakes: Arc<AtomicU64>,
    /// The passes of the sorter the loop made at rest, without a lot, for events another thread
    /// emitted.
    pub(crate) event_sorts: AtomicU64,
    /// Whether the loop is parked, or about to be, nothing to do.
    pub(crate) asleep: AtomicBool,
    /// The times the registry called the wake of the loop, those that found it awake already
    /// included: shared with what wakes the loop, which holds nothing else of this state.
    pub(crate) wakes: Arc<AtomicU64>,
    /// Whether the server of the host serves.
    pub(crate) serving: AtomicBool,
    /// The counters of the server, once it gave them: a weak reference, the server holding
    /// them while it serves (they hold the registry, which holds this state).
    pub(crate) server: OnceLock<Weak<dyn ServerCounters>>,
    /// The followers of the sets the program passed, by their rank in the launch.
    pub(crate) followers: Box<[OnceLock<SetFollower>]>,
}

impl HostState {
    /// A state for a host that passes `sets`.
    pub(crate) fn new(sets: usize) -> Self {
        Self {
            lots: AtomicU64::new(0),
            changed_lots: AtomicU64::new(0),
            sleeps: AtomicU64::new(0),
            journal_wakes: Arc::new(AtomicU64::new(0)),
            drains_posted: AtomicU64::new(0),
            event_wakes: Arc::new(AtomicU64::new(0)),
            event_sorts: AtomicU64::new(0),
            asleep: AtomicBool::new(false),
            wakes: Arc::new(AtomicU64::new(0)),
            serving: AtomicBool::new(false),
            server: OnceLock::new(),
            followers: (0..sets).map(|_| OnceLock::new()).collect(),
        }
    }

    /// The service lots run so far.
    pub fn lots(&self) -> u64 {
        self.lots.load(Ordering::Acquire)
    }

    /// The times the loop slept so far, each counted once it woke to work.
    pub fn sleeps(&self) -> u64 {
        self.sleeps.load(Ordering::Acquire)
    }

    /// The wakes given by the journal so far: none of them ran a lot.
    pub fn journal_wakes(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.journal_wakes.load(Ordering::Relaxed)
    }

    /// The drains of the journal the loop posted so far.
    pub fn drains_posted(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.drains_posted.load(Ordering::Relaxed)
    }

    /// The wakes given by emitters of events on other threads so far: none of them ran a lot.
    pub(crate) fn event_wakes(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.event_wakes.load(Ordering::Relaxed)
    }

    /// The passes of the sorter the loop made at rest so far, without a lot.
    pub(crate) fn event_sorts(&self) -> u64 {
        // Relaxed: a count, ordering nothing.
        self.event_sorts.load(Ordering::Relaxed)
    }

    /// Whether the loop is parked, or about to be, nothing to do.
    pub fn asleep(&self) -> bool {
        self.asleep.load(Ordering::Acquire)
    }
}

/// The state of the host, as the registry of commands holds it.
pub struct HostStateHandle(pub(crate) Arc<HostState>);

/// The scopes a launch grants (`--grant`), never `approve`: a set of scopes of the commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchGrants(Grants);

impl Default for LaunchGrants {
    fn default() -> Self {
        Self(Grants::NONE)
    }
}

impl LaunchGrants {
    /// These scopes and `scopes` read from the launch: classes of effect by their names, and
    /// `admin`, separated by commas; `approve` is refused, with every unknown name.
    pub(crate) fn read(self, scopes: &str) -> Result<Self, String> {
        let mut grants = self.0;
        for scope in scopes
            .split(',')
            .map(str::trim)
            .filter(|scope| !scope.is_empty())
        {
            grants = match Effect::parse(scope) {
                Some(effect) => grants.grant(effect),
                None if scope == ADMIN_SCOPE => grants.grant_admin(),
                None => {
                    return Err(format!(
                        "`{scope}` is no scope a launch grants: the classes of effect and `{ADMIN_SCOPE}`, never `approve`"
                    ));
                }
            };
        }
        Ok(Self(grants))
    }

    /// `base` with these scopes granted on top: a class granted here is out of confirmation.
    pub fn over(self, base: Grants) -> Grants {
        let granted = Effect::ALL
            .into_iter()
            .filter(|effect| self.0.grants(*effect))
            .fold(base, Grants::grant);
        if self.0.admin() {
            granted.grant_admin().without_approve()
        } else {
            granted.without_approve()
        }
    }
}

/// The name of the scope `admin`, as `--grant` takes it.
const ADMIN_SCOPE: &str = "admin";

/// What a server of the host receives: the frozen
/// registry, the source of calls of an agent, dedicated threads, and the resolved values of
/// the sets the program passed.
pub struct ServedBy {
    pub(crate) commands: Arc<Registry>,
    /// The number of the source of calls of the agent, taken from the registry after its freeze.
    pub(crate) agent: u32,
    pub(crate) scheduler: Weak<Scheduler>,
    pub(crate) grants: LaunchGrants,
    pub(crate) sets: &'static [&'static SettingSetDecl],
    pub(crate) resolved: Vec<Box<dyn Reflect>>,
    pub(crate) state: Arc<HostState>,
    pub(crate) threads: Arc<Mutex<Vec<DedicatedThread>>>,
}

impl ServedBy {
    /// The registry of commands, frozen.
    pub fn commands(&self) -> Arc<Registry> {
        Arc::clone(&self.commands)
    }

    /// The source of calls of an agent: of the origin `link`, made by an agent, with the
    /// scopes `settings` gives (`mcp.grants` and `mcp.confirm_classes`) and those of `--grant`
    /// on top; never `approve`.
    pub fn agent_source(&self, settings: Grants) -> CallSource {
        CallSource::new(
            self.agent,
            CallOrigin::Link,
            self.grants.over(settings),
            (AuthorKind::Agent, self.agent),
            false,
        )
    }

    /// Runs `body` on a dedicated thread of the scheduler, of the role `Service`: its class is
    /// `task.dedicated_class.link`, its stack `task.stack_bytes.dedicated.link`. Returns once it
    /// started.
    ///
    /// # Errors
    ///
    /// The thread did not start, or the scheduler stops.
    pub fn spawn_dedicated(
        &self,
        name: &'static str,
        body: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<()> {
        let scheduler = self.scheduler.upgrade().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the scheduler stopped")
        })?;
        let thread = scheduler
            .spawn_dedicated(
                DedicatedSpec::sleeping_service(name),
                Box::new(move |_context| body()),
            )
            .map_err(|refused| std::io::Error::other(refused.to_string()))?;
        self.threads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(thread);
        Ok(())
    }

    /// The resolved values of `set`, one of the sets the program passed, as the start resolved
    /// them; `None` for another set.
    pub fn resolved(&self, set: &'static SettingSetDecl) -> Option<&dyn Reflect> {
        rank_of(self.sets, set)
            .and_then(|rank| self.resolved.get(rank))
            .map(|values| &**values)
    }

    /// Follows `set`, one of the sets the program passed: `follower` is called with its new
    /// values at each lot that changes it. Once per set; `false` for another set, or when it
    /// is followed already.
    pub fn follow(&self, set: &'static SettingSetDecl, follower: SetFollower) -> bool {
        rank_of(self.sets, set)
            .and_then(|rank| self.state.followers.get(rank))
            .is_some_and(|slot| slot.set(follower).is_ok())
    }

    /// Gives the host the counters of its server, which `engine.host.status` reads while the
    /// server holds them: the host keeps a weak reference, never the counters themselves. Once.
    pub fn count_server(&self, counters: &Arc<dyn ServerCounters>) -> bool {
        self.state.server.set(Arc::downgrade(counters)).is_ok()
    }
}

/// The rank of `set` among `sets`, the sets the program passed: by its declaration, not its
/// name.
pub(crate) fn rank_of(sets: &[&'static SettingSetDecl], set: &SettingSetDecl) -> Option<usize> {
    sets.iter().position(|held| core::ptr::eq(*held, set))
}
