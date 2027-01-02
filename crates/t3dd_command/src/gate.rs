//! The one gate (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): `Registry::call`, for every origin. It
//! never panics and always gives an envelope. In order: the name, the scopes, the
//! availability, the arguments (read and bounded in one pass by the reflection), the key of
//! request, the stamp of a game action, the confirmation, then the queue of the phase. The
//! context of a handler carries neither the surface nor the client.

use core::fmt::Write as _;
use core::ops::ControlFlow;
use core::sync::atomic::{Ordering, fence};

use serde::de::DeserializeSeed;
use t3dd_base::{
    BuiltDetail, MessageTemplate, NS_PER_MS, PlayerId, RationalTime, TickIndex, TrackId,
};
use t3dd_reflect::{NameRule, Reflect, ReflectSeed, UnknownFields, ValueToSerde};

use crate::codes;
use crate::context::{CallSite, ControlCtx, ObserveCtx};
use crate::decl::{
    Applied, CommandDecl, CommandId, Entry, Phase, Plan, PlayKind, Scope, WayBack, WhenModuleOff,
};
use crate::endpoint::{CallSource, Grants, KeyLookup};
use crate::envelope::{Envelope, Status, Warnings};
use crate::error::{BUILT, CommandError, built};
use crate::ids::{CallOrigin, InvocationId, SourceId, StepGroup};
use crate::play::{DateKind, DateTarget, PlayStamp, StampTarget, TimeBaseIndex};
use crate::registry::{Registry, Standing, TrackInbound};
use crate::settings::LiveSettings;
use crate::value::ValueSlots;

/// The template of the refusal of a class of effect the session is not granted: what to call.
static NOT_GRANTED: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "this session is not granted a class of effect that this call needs",
    &[],
    None,
    Some(crate::SESSION_INFO),
);

/// The template of the end of a confirmation nobody gave in time: what to call.
static CONFIRMATION_EXPIRED: t3dd_base::MessageTemplate = t3dd_base::MessageTemplate::checked(
    "no person confirmed the call in time",
    &[],
    None,
    Some(crate::CONFIRMATION_LIST),
);

/// The arguments of a call: JSON read by the reflection, or a value already typed (the
/// interface, the code of the game), given or lent.
pub enum CallArgs<'a> {
    /// A JSON text.
    Json(&'a str),
    /// A value of the type of the arguments.
    Value(Box<dyn Reflect>),
    /// A value of the type of the arguments, lent by its caller, which keeps it from one call
    /// to the next: the gate copies it into a box its source keeps (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.5.1).
    Lent(&'a dyn Reflect),
}

/// The stamp a script line or a remote client brings: reimposed by the gate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordedStamp {
    /// The player recorded.
    pub player: PlayerId,
    /// The source recorded.
    pub source: SourceId,
    /// The number recorded.
    pub seq: u32,
    /// Whether the action was sampled from the inputs ([`PlayStamp::sampled`]).
    pub sampled: bool,
    /// How many steps after the one it aimed at it played ([`crate::ScriptCall::late`]): it plays again
    /// as it did, whatever `command.play.late_policy` says.
    pub late: u64,
}

/// One call, as a surface gives it.
pub struct CallRequest<'a> {
    /// The name of the command.
    pub name: &'a str,
    /// The arguments.
    pub args: CallArgs<'a>,
    /// The track; the main track when absent.
    pub track: Option<TrackId>,
    /// Whether it is a dry run.
    pub dry_run: bool,
    /// How long the caller waits for a job, in milliseconds.
    pub wait_ms: u32,
    /// The key of request: calling again with it gives the kept result.
    pub request_key: Option<&'a str>,
    /// The date of a game action or of a dated command.
    pub at: Option<DateTarget>,
    /// The stamp reimposed by a script or brought by a remote client.
    pub recorded: Option<RecordedStamp>,
    /// What groups the step (a batch, a gesture).
    pub group: StepGroup,
}

impl<'a> CallRequest<'a> {
    /// A call of `name` with JSON arguments.
    pub fn json(name: &'a str, args: &'a str) -> Self {
        Self {
            name,
            args: CallArgs::Json(args),
            track: None,
            dry_run: false,
            wait_ms: 0,
            request_key: None,
            at: None,
            recorded: None,
            group: StepGroup::Call,
        }
    }

    /// A call of `name` with typed arguments.
    pub fn value(name: &'a str, args: Box<dyn Reflect>) -> Self {
        Self {
            args: CallArgs::Value(args),
            ..Self::json(name, "")
        }
    }

    /// A call of `name` with typed arguments its caller lends: with a source that gives its
    /// envelopes back, a call that allocates nothing once its command has its envelope kept.
    pub fn lent(name: &'a str, args: &'a dyn Reflect) -> Self {
        Self {
            args: CallArgs::Lent(args),
            ..Self::json(name, "")
        }
    }

    /// On `track`.
    #[must_use]
    pub fn on(mut self, track: TrackId) -> Self {
        self.track = Some(track);
        self
    }

    /// As a dry run.
    #[must_use]
    pub fn dry_run(mut self) -> Self {
        self.dry_run = true;
        self
    }

    /// With a key of request.
    #[must_use]
    pub fn key(mut self, key: &'a str) -> Self {
        self.request_key = Some(key);
        self
    }

    /// Dated.
    #[must_use]
    pub fn at(mut self, date: DateTarget) -> Self {
        self.at = Some(date);
        self
    }

    /// Waiting up to `wait_ms` for a job.
    #[must_use]
    pub fn wait(mut self, wait_ms: u32) -> Self {
        self.wait_ms = wait_ms;
        self
    }
}

/// What the gate gives back: the envelope now, or the number of a call whose envelope comes
/// through the outbound queue.
pub enum CallTicket {
    /// The envelope.
    Ready(Box<Envelope>),
    /// Queued for the boundary of its track, or a call again with a key still in flight: the
    /// invocation of the first call, whose envelope answers both, later.
    Queued(InvocationId),
}

impl CallTicket {
    /// The envelope, when ready.
    pub fn ready(self) -> Option<Box<Envelope>> {
        match self {
            Self::Ready(envelope) => Some(envelope),
            Self::Queued(_) => None,
        }
    }
}

/// What the checks of the gate decided.
enum Checked {
    /// Run the command.
    Run(&'static CommandDecl),
    /// Give back the result kept for the key of request.
    Kept(Box<Envelope>),
    /// The key of request is in flight: the call joins this first call, and runs nothing.
    Joined(InvocationId),
}

/// What the reading of a key of request gives: the call runs, with its key and the hash to note
/// it in flight under (`Continue`), or is answered by its first call (`Break`).
type KeyRead<'r> = ControlFlow<Checked, Option<(u64, &'r str)>>;

/// Fixed (format): the longest key of request, in bytes, on every route. A field of the
/// format a client makes without reading the settings of its host: a bound that changed from
/// one project to another would make a key good here and refused there, and calling again
/// would no longer be safe. It holds a UUID (36) or a hash in hexadecimal (64), with room.
pub const REQUEST_KEY_MAX_BYTES: u32 = 128;

/// The confirmations that wait for a person: fixed places, each a box of one call.
pub(crate) struct Confirmations {
    /// The places, as many as `confirmation.max_pending`; taken and given back under the
    /// lock, by the gate and the endpoints only, never by a frame.
    table: std::sync::Mutex<ConfirmTable>,
    /// The size the table has: read in one atomic word by the service lot, which takes the
    /// lock only when `confirmation.max_pending` differs.
    size: core::sync::atomic::AtomicU32,
    /// The calls of a live source a person approved that their source has not taken again yet:
    /// written under the lock of the table, read without it by an endpoint
    /// (`Registry::approved_calls_to_take`), which serves its sources only when this or a wait
    /// says there is something to serve.
    approved: core::sync::atomic::AtomicU32,
    /// The calls of a replay a person approved that the replay has not taken again yet: apart
    /// from `approved`, since no endpoint serves the source of a replay, which takes them
    /// itself. Written under the lock of the table, read without it at the end of a replay
    /// (`withdraw`).
    replay_approved: core::sync::atomic::AtomicU32,
    /// The nearest time, on the clock of the registry, a call still waiting for a person
    /// expires at; [`NO_EXPIRY`] when none waits (an approved call never expires). Written under
    /// the lock of the table, read without it by an endpoint, which wakes at that time
    /// (`Registry::confirmations_time_left`) so that an expiry is told at its hour.
    nearest_expiry: core::sync::atomic::AtomicU64,
}

/// Fixed (structure): no call waits for a person: the word of the nearest expiry says so.
const NO_EXPIRY: u64 = u64::MAX;

/// Fixed (format): what `confirmation.resolved` says of a call a person refused.
const RESOLVED_REFUSED: u64 = 0;
/// Fixed (format): what `confirmation.resolved` says of a call a person approved.
const RESOLVED_APPROVED: u64 = 1;
/// Fixed (format): what `confirmation.resolved` says of a call no person confirmed in time.
const RESOLVED_EXPIRED: u64 = 2;
/// Fixed (format): what `confirmation.resolved` says of a call still waiting for a person that
/// the end of its replay took out of the table, that its caller gave up, or made again once the
/// work it forgets had changed.
const RESOLVED_WITHDRAWN: u64 = 3;

/// A call of a replay that still waited for a person when the end of the replay took it out
/// of the table: `confirmation.resolved` says it, by its token.
pub(crate) struct Withdrawn {
    pub(crate) token: u64,
    pub(crate) track: TrackId,
    pub(crate) invocation: InvocationId,
    expires_ns: u64,
}

impl Withdrawn {
    /// What `confirmation.resolved` says of it at `now_ns`: withdrawn, or expired when its
    /// time had passed already.
    pub(crate) fn outcome(&self, now_ns: u64) -> u64 {
        if self.expires_ns > now_ns {
            RESOLVED_WITHDRAWN
        } else {
            RESOLVED_EXPIRED
        }
    }
}

/// A call no person confirmed in time, let go by a smaller table or asked anew: its caller is told,
/// and `confirmation.resolved` says it, by its token, when it still waited for a person.
pub(crate) struct Expired {
    token: u64,
    call: Box<Envelope>,
    why: Left,
}

/// Why a call is not approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NotApproved {
    /// It waits no more.
    WaitsNoMore,
    /// The work it would lose is not the one the person agreed to lose: it waits still.
    WorkChanged,
}

/// Why a call left the table with no answer of a person to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Left {
    /// No person confirmed it in time.
    Unanswered,
    /// A person approved it before a smaller table let it go: its resolution was said already.
    Approved,
    /// Its caller made it again, and the work it forgets had changed: she is asked anew.
    AskedAnew,
    /// Its caller gave it up before she answered.
    GivenUp,
}

#[derive(Default)]
struct ConfirmTable {
    places: Vec<Option<Parked>>,
    /// The number of the next token.
    next: u32,
}

impl ConfirmTable {
    /// The nearest time a call of the table still waiting for a person expires at;
    /// [`NO_EXPIRY`] when none does. One pass over the places.
    fn nearest_expiry(&self) -> u64 {
        self.places
            .iter()
            .flatten()
            .filter(|parked| !parked.approved)
            .map(|parked| parked.expires_ns)
            .min()
            .unwrap_or(NO_EXPIRY)
    }
}

/// A call waiting for a person.
struct Parked {
    token: u64,
    call: Box<Envelope>,
    expires_ns: u64,
    /// What the call would do, said with the request.
    plan: String,
    /// A person approved: its source takes it again, with itself (`service_waits`).
    approved: bool,
    asker: Asker,
    /// For a call that forgets work not saved, the state of that work when it was asked
    /// (`Registry::work_forgotten`).
    work: Option<u64>,
}

/// A call to park: itself, what it would do, who asks, and the work it forgets ([`Parked::work`]).
type ToPark = (Box<Envelope>, String, Asker, Option<u64>);

/// Who asks for a call parked, as the person reads it.
#[derive(Clone, Default)]
pub(crate) struct Asker {
    /// The name its client gives itself.
    client: String,
    /// Its client, when an accord for the session would cover the call.
    session: Option<crate::consent::ClientSession>,
}

impl Parked {
    /// Still waiting for a person: neither approved nor past its time.
    fn waits(&self, now_ns: u64) -> bool {
        self.expires_ns > now_ns && !self.approved
    }

    /// It leaves the table, its answer not given: `why`.
    fn left(self, why: Left) -> Expired {
        Expired {
            token: self.token,
            call: self.call,
            why,
        }
    }

    /// Whether `call`, of the arguments `args`, is this call made again by its source. One with a key
    /// of request is told from any other by its key alone.
    fn is_again(&self, call: &Envelope, args: &str) -> bool {
        self.call.invocation.source == call.invocation.source
            && self.call.command == call.command
            && self.call.track == call.track
            && self.call.request_key.is_none()
            && call.request_key.is_none()
            && written_args(&self.call).is_some_and(|held| held == args)
    }
}

/// The arguments of `call`, as JSON.
fn written_args(call: &Envelope) -> Option<String> {
    serde_json::to_string(&ValueToSerde(call.args.as_deref()?)).ok()
}

/// A call parked, as `confirmation.list` reads it.
pub(crate) struct ParkedView {
    pub(crate) token: u64,
    pub(crate) command: Option<CommandId>,
    pub(crate) plan: String,
    /// The source of the call: a replay names its job.
    pub(crate) source: SourceId,
    /// The name its client gives itself.
    pub(crate) client: String,
    /// Its arguments, as JSON.
    pub(crate) args: String,
    /// Whether an accord for the session would cover it.
    pub(crate) coverable: bool,
    /// Whether it forgets work not saved.
    pub(crate) forgets_work: bool,
}

impl Confirmations {
    pub(crate) fn new(count: u32) -> Self {
        let mut table = ConfirmTable::default();
        table
            .places
            .resize_with(usize::try_from(count).unwrap_or(usize::MAX), || None);
        Self {
            table: std::sync::Mutex::new(table),
            size: core::sync::atomic::AtomicU32::new(count),
            approved: core::sync::atomic::AtomicU32::new(0),
            replay_approved: core::sync::atomic::AtomicU32::new(0),
            nearest_expiry: core::sync::atomic::AtomicU64::new(NO_EXPIRY),
        }
    }

    /// The word of the nearest expiry set again from `table`, after calls left it or changed:
    /// under its lock.
    fn set_nearest(&self, table: &ConfirmTable) {
        self.nearest_expiry
            .store(table.nearest_expiry(), Ordering::Release);
    }

    /// The word of the nearest expiry, for the tests that follow it.
    #[cfg(test)]
    pub(crate) fn nearest_expiry_ns(&self) -> u64 {
        self.nearest_expiry.load(Ordering::Acquire)
    }

    /// The count of the approved calls of replays, for the tests that follow it.
    #[cfg(test)]
    pub(crate) fn replay_approved_count(&self) -> u32 {
        self.replay_approved.load(Ordering::SeqCst)
    }

    /// The word that counts the approved calls of `source`: those of a replay apart, since no
    /// endpoint serves them.
    fn approved_word(&self, source: SourceId) -> &core::sync::atomic::AtomicU32 {
        if source.run == 0 {
            &self.approved
        } else {
            &self.replay_approved
        }
    }

    /// `count` approved calls of `source` left the table, taken by their source or dropped:
    /// under its lock. Each was counted once by its approval, under the same lock.
    fn approved_gone(&self, source: SourceId, count: u32) {
        if count > 0 {
            self.approved_word(source)
                .fetch_sub(count, Ordering::SeqCst);
        }
    }

    /// Whether the table must take the size `count`: one atomic read.
    pub(crate) fn needs_size(&self, count: u32) -> bool {
        self.size.load(Ordering::Acquire) != count
    }

    /// Takes the expired calls out, for their callers to be told: whether one was.
    fn expire(table: &mut ConfirmTable, now_ns: u64, out: &mut Vec<Expired>) -> bool {
        let held = out.len();
        for place in &mut table.places {
            // An approved call waits for its source, past its time too: a person said yes.
            if place
                .as_ref()
                .is_some_and(|parked| !parked.approved && parked.expires_ns <= now_ns)
                && let Some(parked) = place.take()
            {
                out.push(parked.left(Left::Unanswered));
            }
        }
        out.len() != held
    }

    /// Parks a call until a person approves: its token, and whether its expiry is now the
    /// nearest of the table; or the call back when every place is taken. The calls past their
    /// time are given back in `expired`.
    fn park(
        &self,
        (call, plan, asker, work): ToPark,
        now_ns: u64,
        ttl_ns: u64,
        expired: &mut Vec<Expired>,
    ) -> Result<(u64, bool), Box<Envelope>> {
        let Ok(mut table) = self.table.lock() else {
            return Err(call);
        };
        if Self::expire(&mut table, now_ns, expired) {
            self.set_nearest(&table);
        }
        let Some(rank) = table.places.iter().position(Option::is_none) else {
            return Err(call);
        };
        table.next = table.next.wrapping_add(1).max(1);
        let token = (u64::try_from(rank).unwrap_or(u64::MAX) << 32) | u64::from(table.next);
        let expires_ns = now_ns.saturating_add(ttl_ns);
        table.places[rank] = Some(Parked {
            token,
            call,
            expires_ns,
            plan,
            approved: false,
            asker,
            work,
        });
        let nearer = self.nearest_expiry.fetch_min(expires_ns, Ordering::AcqRel) > expires_ns;
        Ok((token, nearer))
    }

    /// The request `call` made already, when its source makes the same call again while a person has
    /// not answered: its token, its invocation and its plan. Asked over another state of the work it
    /// forgets than `work`, that request goes in `left` and none is given: she is asked anew.
    fn asked_already(
        &self,
        (call, work): (&Envelope, u64),
        now_ns: u64,
        left: &mut Vec<Expired>,
    ) -> Option<(u64, InvocationId, String)> {
        let args = written_args(call)?;
        let mut table = self.table.lock().ok()?;
        let place = table.places.iter_mut().find(|place| {
            place.as_ref().is_some_and(|parked| {
                parked.work.is_some() && parked.waits(now_ns) && parked.is_again(call, &args)
            })
        })?;
        if let Some(parked) = place.as_ref().filter(|parked| parked.work == Some(work)) {
            return Some((parked.token, parked.call.invocation, parked.plan.clone()));
        }
        left.extend(place.take().map(|parked| parked.left(Left::AskedAnew)));
        self.set_nearest(&table);
        None
    }

    /// Takes out the call `invocation` its caller gives up, when a person has not answered.
    fn give_up(&self, invocation: InvocationId, now_ns: u64) -> Option<Expired> {
        let mut table = self.table.lock().ok()?;
        let parked = table.places.iter_mut().find_map(|place| {
            place.take_if(|parked| parked.waits(now_ns) && parked.call.invocation == invocation)
        })?;
        self.set_nearest(&table);
        Some(parked.left(Left::GivenUp))
    }

    /// Takes the call of `token`, when it still waits.
    pub(crate) fn take(&self, token: u64, now_ns: u64) -> Option<Box<Envelope>> {
        let mut table = self.table.lock().ok()?;
        let place = table
            .places
            .iter_mut()
            .find(|place| place.as_ref().is_some_and(|parked| parked.token == token))?;
        // Past its time, or approved already (its source takes it): not to be taken.
        if place
            .as_ref()
            .is_some_and(|parked| parked.approved || parked.expires_ns <= now_ns)
        {
            return None;
        }
        let taken = place.take().map(|parked| parked.call);
        self.set_nearest(&table);
        taken
    }

    /// Who asks for the call of `token`, while it still waits.
    fn asker(&self, token: u64, now_ns: u64) -> Option<Asker> {
        let table = self.table.lock().ok()?;
        table
            .places
            .iter()
            .flatten()
            .find(|parked| parked.token == token && parked.waits(now_ns))
            .map(|parked| parked.asker.clone())
    }

    /// The calls still waiting that the accord of the client `session` covers.
    fn covered_by(&self, session: &crate::consent::ClientSession, now_ns: u64) -> Vec<u64> {
        self.table.lock().map_or_else(
            |_| Vec::new(),
            |table| {
                table
                    .places
                    .iter()
                    .flatten()
                    .filter(|parked| {
                        parked.waits(now_ns) && parked.asker.session.as_ref() == Some(session)
                    })
                    .map(|parked| parked.token)
                    .collect()
            },
        )
    }

    /// Marks the call of `token` approved: its source takes it again. Its source. A call that would
    /// lose the work `now` and was agreed to over another (`told`, else the one when it was asked)
    /// waits still, asked over the work of now.
    fn approve(
        &self,
        token: u64,
        now_ns: u64,
        (told, now): (Option<u64>, Option<u64>),
    ) -> Result<SourceId, NotApproved> {
        let mut table = self.table.lock().map_err(|_| NotApproved::WaitsNoMore)?;
        let parked = table
            .places
            .iter_mut()
            .flatten()
            .find(|parked| parked.token == token && parked.waits(now_ns))
            .ok_or(NotApproved::WaitsNoMore)?;
        if let (Some(asked), Some(now)) = (parked.work.as_mut(), now)
            && told.unwrap_or(*asked) != now
        {
            *asked = now;
            return Err(NotApproved::WorkChanged);
        }
        parked.approved = true;
        let source = parked.call.invocation.source;
        // Before the wake of the endpoint that follows: an endpoint that read no approved call
        // reads its wake flag after, and sees the wake (`Registry::approved_calls_to_take`).
        // Before the word of the nearest expiry too: the end of a replay that reads that word
        // written sees this count (`withdraw`).
        self.approved_word(source).fetch_add(1, Ordering::SeqCst);
        // Approved, it expires no more.
        self.set_nearest(&table);
        Ok(source)
    }

    /// The calls of `source` a person approved, and those past their time.
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    fn take_settled(
        &self,
        source: crate::ids::SourceId,
        now_ns: u64,
    ) -> (Vec<Box<Envelope>>, Vec<Expired>) {
        let (mut approved, mut expired) = (Vec::new(), Vec::new());
        if let Ok(mut table) = self.table.lock() {
            if Self::expire(&mut table, now_ns, &mut expired) {
                self.set_nearest(&table);
            }
            let mut taken = 0;
            for place in &mut table.places {
                if place.as_ref().is_some_and(|parked| {
                    parked.approved && parked.call.invocation.source == source
                }) && let Some(parked) = place.take()
                {
                    approved.push(parked.call);
                    taken += 1;
                }
            }
            self.approved_gone(source, taken);
        }
        (approved, expired)
    }

    /// Takes every call of `source` out of the table, approved ones included: its
    /// connection ended, no one is left to take them again nor to be told. The invocations
    /// dropped, whose keys of request no answer will free, go in `dropped` when given: only a
    /// source that holds a key in flight asks for them.
    pub(crate) fn drop_source(
        &self,
        source: crate::ids::SourceId,
        mut dropped: Option<&mut Vec<InvocationId>>,
    ) {
        let Ok(mut table) = self.table.lock() else {
            return;
        };
        let mut approved = 0;
        for place in &mut table.places {
            if let Some(parked) = place.take_if(|parked| parked.call.invocation.source == source) {
                approved += u32::from(parked.approved);
                if let Some(dropped) = dropped.as_deref_mut() {
                    dropped.push(parked.call.invocation);
                }
            }
        }
        self.approved_gone(source, approved);
        self.set_nearest(&table);
    }

    /// Takes every call of the replay `source` out of the table, at the end of the replay,
    /// approved ones included: no one takes them again. Those that still waited for a person
    /// go in `withdrawn`, for `confirmation.resolved` to say it. The table is taken only when a
    /// call may be in it: first the word of the nearest expiry, then the count of the approved
    /// calls of replays; an approval that wrote the first counted the second before. The
    /// approved calls taken out.
    pub(crate) fn withdraw(&self, source: SourceId, withdrawn: &mut Vec<Withdrawn>) -> u32 {
        if self.nearest_expiry.load(Ordering::Acquire) == NO_EXPIRY
            && self.replay_approved.load(Ordering::SeqCst) == 0
        {
            return 0;
        }
        let Ok(mut table) = self.table.lock() else {
            return 0;
        };
        let mut approved = 0;
        for place in &mut table.places {
            if let Some(parked) = place.take_if(|parked| parked.call.invocation.source == source) {
                if parked.approved {
                    approved += 1;
                } else {
                    withdrawn.push(Withdrawn {
                        token: parked.token,
                        track: parked.call.track,
                        invocation: parked.call.invocation,
                        expires_ns: parked.expires_ns,
                    });
                }
            }
        }
        self.approved_gone(source, approved);
        self.set_nearest(&table);
        approved
    }

    /// Takes the size of `confirmation.max_pending`: the calls past a smaller table are
    /// given back, for their callers to be told.
    pub(crate) fn resize(&self, count: u32, out: &mut Vec<Expired>) {
        let Ok(mut table) = self.table.lock() else {
            return;
        };
        self.size.store(count, Ordering::Release);
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        if table.places.len() == count {
            return;
        }
        if table.places.len() > count {
            out.extend(
                table
                    .places
                    .drain(count..)
                    .flatten()
                    .inspect(|parked| {
                        self.approved_gone(
                            parked.call.invocation.source,
                            u32::from(parked.approved),
                        );
                    })
                    .map(|parked| {
                        let why = if parked.approved {
                            Left::Approved
                        } else {
                            Left::Unanswered
                        };
                        parked.left(why)
                    }),
            );
            self.set_nearest(&table);
        } else {
            table.places.resize_with(count, || None);
        }
    }

    /// How many calls wait for a person: counted in place.
    pub(crate) fn count(&self, now_ns: u64) -> usize {
        self.table.lock().map_or(0, |table| {
            table
                .places
                .iter()
                .flatten()
                .filter(|parked| parked.waits(now_ns))
                .count()
        })
    }

    /// The calls waiting, with their commands and plans.
    pub(crate) fn waiting(&self, now_ns: u64) -> Vec<ParkedView> {
        self.table
            .lock()
            .map(|table| {
                table
                    .places
                    .iter()
                    .flatten()
                    .filter(|parked| parked.waits(now_ns))
                    .map(|parked| ParkedView {
                        token: parked.token,
                        command: parked.call.command,
                        plan: parked.plan.clone(),
                        source: parked.call.invocation.source,
                        client: parked.asker.client.clone(),
                        args: written_args(&parked.call).unwrap_or_default(),
                        coverable: parked.asker.session.is_some(),
                        forgets_work: parked.work.is_some(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The template of a confirmation asked: its token in the details.
static NEEDS_CONFIRMATION: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("a person approves it at the interface or by `t3dd confirm <token>`"),
    Some("confirmation.approve"),
);

/// The template of `busy`, with the delay advised.
static BUSY: MessageTemplate = MessageTemplate::checked(
    "the queue of the track is full; retry in {retry_after_ms} ms",
    &["retry_after_ms"],
    None,
    None,
);

/// `busy`, the delay advised `retry_after_ms`.
fn busy_after(retry_after_ms: u64) -> CommandError {
    busy_as(&BUSY, retry_after_ms)
}

/// `busy` said by `template`, whose one value is the delay advised `retry_after_ms`.
fn busy_as(template: &'static MessageTemplate, retry_after_ms: u64) -> CommandError {
    CommandError::new(
        codes::BUSY,
        t3dd_base::ErrorMessage::Encoded {
            template,
            args: {
                let mut args = t3dd_base::MessageArgs::EMPTY;
                args.writer().write_all(&[&retry_after_ms]);
                args
            },
        },
    )
    .worth_retrying()
}

/// The template of `busy` for a call that would wait for a long undo, with the delay advised.
static UNDO_LINE_FULL: MessageTemplate = MessageTemplate::checked(
    "a long undo or redo holds a document this call touches, or that a call before it touches, and the calls that wait for it fill their share of the queue (`command.undo_wait_permille`); calls on other documents pass; retry in {retry_after_ms} ms",
    &["retry_after_ms"],
    None,
    Some("history.list"),
);

/// `busy` for a call that touches a document another call undoes or redoes over several
/// boundaries, the calls that wait for its end filling their share of the queue of the track: not
/// applied, the delay of `budget` advised.
pub(crate) fn undo_line_full(budget: crate::settings::BoundaryBudget) -> CommandError {
    busy_as(&UNDO_LINE_FULL, budget.retry_after_ms())
}

/// `busy` for a key of request when every place of keys of its source holds a call still in
/// flight: nothing was done, nothing is kept.
fn keys_in_flight() -> CommandError {
    CommandError::new(
        codes::BUSY,
        t3dd_base::message!("every key of request this source holds is a call still in flight; call again once one is answered"),
    )
    .worth_retrying()
}

/// Whether `key` holds in the bounds of a key of request: 1 to `REQUEST_KEY_MAX_BYTES` bytes,
/// counted in bytes on every route.
pub(crate) fn key_in_bounds(key: &str) -> bool {
    !key.is_empty() && u32::try_from(key.len()).is_ok_and(|bytes| bytes <= REQUEST_KEY_MAX_BYTES)
}

/// The refusal of a key of request out of its bounds: nothing was done, nothing is kept.
pub(crate) fn key_out_of_bounds() -> CommandError {
    CommandError::new(
        codes::INVALID_ARGUMENTS,
        t3dd_base::message!("the key of request is empty or longer than {most} bytes", most = REQUEST_KEY_MAX_BYTES; hint = "a key of request holds 1 to {most} bytes: a UUID fits"),
    )
}

/// Fixed (structure): the commands by which a person answers for a program: refused at once to any
/// source without the scope `approve`, whatever its classes, never shown to a person as a request.
pub const PERSON_COMMANDS: [&str; 3] = [
    crate::CONFIRMATION_APPROVE,
    crate::CONFIRMATION_REJECT,
    crate::CONFIRMATION_SESSION_REMOVE,
];

/// The refusal of a command reserved to the scope `approve`.
pub(crate) fn not_a_person() -> CommandError {
    CommandError::new(
        codes::PERMISSION_DENIED,
        t3dd_base::message!(
            "the scope approve is reserved to a person at the interface or a terminal"
        ),
    )
}

/// The template of a refused argument.
pub(crate) static INVALID_ARGUMENTS: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("read the schema of the arguments"),
    Some("command.describe"),
);

/// The plan `summary` a person decides on, followed, for a command that nothing undoes, by that mark
/// and what is lost.
fn with_what_is_lost(decl: &CommandDecl, summary: &str) -> String {
    let mut text = summary.to_owned();
    if let Some(WayBack::Never { reason, .. }) = decl.way_back {
        if !text.is_empty() {
            text.push_str(". ");
        }
        crate::decl::write_cannot_be_undone(reason, &mut text);
    }
    text
}

impl Registry {
    /// The one gate. Never panics; always an envelope, now or through the outbound queue.
    pub fn call(&self, source: &mut CallSource, request: CallRequest<'_>) -> CallTicket {
        // The waits of an end gone without the registry at hand: their modules told first; one
        // atomic read when none is owed.
        self.end_owed_endings();
        if request.name == crate::batch::CALL_BY_NAME {
            return self.call_by_name(source, &request);
        }
        let invocation = source.next_invocation();
        // 1. The name, looked up in the index before the envelope is born: an envelope its
        // source keeps for that command, made new, or a new one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
        let found = self.find(request.name);
        let track = self.track_of_call(request.track, found);
        // A name the host does not know, looked up among the commands its providers inscribed,
        // under the option and once a provider is declared only: a call of a command of the host
        // reads nothing more (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1).
        #[cfg(feature = "federation")]
        if found.is_none()
            && let Some(federated) = self.find_federated_call(request.name)
        {
            return self.call_federated(source, &request, invocation, track, federated);
        }
        let mut envelope = self.reserved_envelope(source, found, invocation, track);
        // Its command from the start: whatever refuses the call, the envelope given back is
        // kept for that command, with its boxes.
        envelope.command = found;
        // A key out of its bounds is refused before it is copied, noted or kept anywhere.
        if request.request_key.is_some_and(|key| !key_in_bounds(key)) {
            envelope.fail(key_out_of_bounds());
            return CallTicket::Ready(envelope);
        }
        envelope.write_request_key(request.request_key);
        envelope.dry_run = request.dry_run;
        envelope.group = request.group;
        match self.check(source, &request, found, &mut envelope) {
            Ok(Checked::Run(decl)) => self.dispatch(envelope, decl, Some(source), request.wait_ms),
            Ok(Checked::Kept(kept)) => {
                give_back_unused(source, envelope);
                CallTicket::Ready(kept)
            }
            Ok(Checked::Joined(first)) => {
                give_back_unused(source, envelope);
                CallTicket::Queued(first)
            }
            Err(error) => {
                // Refused once its arguments were read: their box goes back to the boxes the
                // envelope keeps, for the next call of its command (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
                if let Some(boxes) = envelope.kept.as_deref_mut()
                    && let Some(args) = envelope.args.take()
                {
                    boxes.args = Some(args);
                }
                envelope.fail(error);
                CallTicket::Ready(envelope)
            }
        }
    }

    /// The steps 1 to 6 of the gate, the command `found` by its name already.
    fn check(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
        found: Option<CommandId>,
        envelope: &mut Envelope,
    ) -> Result<Checked, CommandError> {
        // 1. The name.
        let id = found.ok_or_else(|| self.unknown(request.name))?;
        let decl = self.decl(id).ok_or_else(|| self.unknown(request.name))?;
        // 2. The scopes, 3. the availability; a command whose class follows from its
        // arguments (a batch, a script) checks its scopes once they are read.
        if source.origin == CallOrigin::Network && decl.play != PlayKind::Input {
            return Err(CommandError::new(
                codes::NOT_FROM_REMOTE,
                t3dd_base::message!("a remote origin sends game actions only"),
            ));
        }
        if PERSON_COMMANDS.contains(&decl.name) && !source.grants.approve() {
            return Err(not_a_person());
        }
        let mut confirm = self.admit(id, decl, source.grants, decl.gate_check.is_none())?;
        self.check_available(decl, envelope.track, envelope.invocation)?;
        // 4. The arguments, then the stamp of a game action. Read from JSON, they go into the
        // envelope; given typed, they are checked in place, and copied only once the key of
        // request is read (`finish_check`): a call answered by its key copies nothing.
        let bounded = self.commands[id.index()].args_bounded;
        let typed = match &request.args {
            CallArgs::Json(text) => {
                // In the envelope from here: a call that stops before it runs gives its box
                // back with the envelope; a refusal moves it to its kept boxes.
                envelope.args = Some(self.read_call_args(id, decl, text)?);
                None
            }
            CallArgs::Value(value) => Some(checked_args(decl, bounded, value.as_ref())?),
            CallArgs::Lent(value) => Some(checked_args(decl, bounded, *value)?),
        };
        let args = match typed {
            Some(value) => value,
            None => envelope.args.as_deref().ok_or_else(internal)?,
        };
        if !decl.lends_tracks.is_empty() {
            self.check_lent_tracks(id, args)?;
        }
        if let Some(check) = decl.gate_check {
            confirm = check(self, args, source.grants)?;
            // The steps of a batch are available or not on its own track, which no check of a
            // declaration is given.
            if decl.name == crate::batch::RUN_BATCH {
                // A batch applies on one track, whole: that of the program when it holds one of
                // its commands.
                if let Some(program) = self.program_track
                    && envelope.track == TrackId::MAIN
                    && crate::batch::holds_a_program_step(self, args)?
                {
                    envelope.track = program;
                }
                crate::batch::check_steps_available(self, args, envelope.track)?;
            }
        }
        if let Some(field) = decl.switches_module {
            self.admit_switch(decl, field, args, source.grants)?;
        }
        // The client that stops the work it started loses nothing of anyone's: no person is asked.
        // The class is granted or under confirmation here: one refused was refused above.
        if confirm && decl.name == crate::commands::JOB_CANCEL {
            confirm =
                !crate::commands::job_named(args).is_some_and(|id| self.started_by(id, source));
        }
        // Work not saved it would lose: a person agrees, always. The window of the host, granted
        // everything, asked her its own question.
        let window = source.origin == CallOrigin::Local
            && source.grants.grants(crate::decl::Effect::Destroy);
        let loses = !window && self.admit_loss(decl, args, source.grants)?;
        confirm |= loses;
        // Asked of a person: whether her accord for the session covers it, or would.
        let under = confirm
            .then(|| self.grants_under_accord(source, decl, request))
            .flatten()
            .filter(|under| {
                let admitted = match decl.gate_check {
                    Some(check) => check(self, args, *under),
                    None => Self::admit_scopes(decl, *under, true),
                };
                admitted.is_ok_and(|waits| !waits)
                    && decl
                        .switches_module
                        .is_none_or(|field| self.admit_switch(decl, field, args, *under).is_ok())
            });
        let mut grants = source.grants;
        if let Some(under) = under
            && self.has_accord(source)
        {
            (confirm, grants) = (false, under);
        }
        if window || loses {
            // Parked until a person agrees to the loss: its handler reads that she did.
            grants = grants.with_loss_agreed();
        }
        self.finish_check(
            source,
            request,
            envelope,
            decl,
            id,
            typed,
            (confirm, under.is_some(), grants),
        )
    }

    /// The envelope of a call of the command `command`: one its source keeps for that command,
    /// made new, or a new one (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1). A source that gives nothing back reads one
    /// word here, the capacity of its reserve; one that keeps envelopes reads the setting too
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1, line D16).
    #[inline]
    fn reserved_envelope(
        &self,
        source: &mut CallSource,
        command: Option<CommandId>,
        invocation: InvocationId,
        track: TrackId,
    ) -> Box<Envelope> {
        if source.reserve.is_made() {
            source.reserve.follow(self.envelope_reserve());
        }
        let mut envelope = match source.reserve.take(command) {
            Some(mut kept) => {
                kept.renew(invocation, track, source.origin, source.author);
                kept
            }
            None => Box::new(Envelope::new(
                invocation,
                track,
                source.origin,
                source.author,
            )),
        };
        envelope.client = crate::consent::client_word(source);
        envelope
    }

    /// The gate of a command a provider inscribed (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1), the same steps: its class and `admin` from its entry of the catalogue; no
    /// module; its arguments passed in JSON as given, never read here (the gate of the provider
    /// reads them, and its refusal is relayed); the key of request; the approval of a person for
    /// a tool newer than what the connection saw, by the generation of the name; the places of a
    /// local source; then a job of the federation, whatever its class.
    #[cfg(feature = "federation")]
    fn call_federated(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
        invocation: InvocationId,
        track: TrackId,
        federated: crate::federation::FederatedCall,
    ) -> CallTicket {
        // An envelope its source keeps for that command, as for any command: the envelopes of
        // the commands of the providers never chase those of the host from the reserve.
        let mut envelope = self.reserved_envelope(source, Some(federated.id), invocation, track);
        envelope.command = Some(federated.id);
        if request.request_key.is_some_and(|key| !key_in_bounds(key)) {
            envelope.fail(key_out_of_bounds());
            return CallTicket::Ready(envelope);
        }
        envelope.write_request_key(request.request_key);
        envelope.dry_run = request.dry_run;
        envelope.group = request.group;
        match self.check_federated(source, request, &federated, &mut envelope) {
            Ok(Checked::Run(decl)) => self.dispatch(envelope, decl, Some(source), request.wait_ms),
            Ok(Checked::Kept(kept)) => {
                give_back_unused(source, envelope);
                CallTicket::Ready(kept)
            }
            Ok(Checked::Joined(first)) => {
                give_back_unused(source, envelope);
                CallTicket::Queued(first)
            }
            Err(error) => {
                envelope.fail(error);
                CallTicket::Ready(envelope)
            }
        }
    }

    /// The steps 1 to 6 of the gate for a command a provider inscribed.
    #[cfg(feature = "federation")]
    fn check_federated(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
        federated: &crate::federation::FederatedCall,
        envelope: &mut Envelope,
    ) -> Result<Checked, CommandError> {
        // 2. The scopes: a remote origin sends game actions only, and a command of a provider is
        // none; then its class and `admin`, as its entry says them.
        if source.origin == CallOrigin::Network {
            return Err(CommandError::new(
                codes::NOT_FROM_REMOTE,
                t3dd_base::message!("a remote origin sends game actions only"),
            ));
        }
        let confirm = admit_named(
            federated.name,
            federated.effect,
            federated.admin,
            source.grants,
            true,
        )?;
        // 4. The arguments, in JSON, as given: no type of the host describes them.
        let CallArgs::Json(text) = &request.args else {
            return Err(invalid(
                "a federated command takes its arguments as JSON".to_owned(),
                None,
            ));
        };
        let text = if text.trim().is_empty() { "{}" } else { text };
        envelope.args = Some(Box::new(crate::federation::FederatedArgs {
            command: federated.name.to_owned(),
            args: text.to_owned(),
            provider: federated.provider,
            epoch: federated.epoch,
        }));
        // 6. The key of request, read before the confirmation.
        let noted = match self.read_request_key(source, request, federated.id)? {
            ControlFlow::Continue(noted) => noted,
            ControlFlow::Break(answered) => return Ok(answered),
        };
        envelope.grants = source.grants;
        // The new tool: a connection that saw a generation older than that of the name, its
        // entry new or changed since, asks a person first.
        let seen = *source
            .seen_generation
            .get_or_insert_with(|| self.generation());
        let new_tool = federated.generation > seen && !source.approved.contains(&federated.name);
        // Work of a person it would lose, as its entry says: she agrees to each call.
        let asks_person = (confirm || new_tool || federated.loses_work) && !request.dry_run;
        let decl = federated.carrier();
        if let Some(local) = source.local {
            self.reserve_local_places(local, envelope, decl, asks_person)?;
        }
        // The journal keeps the call with its arguments as given.
        envelope.args_ref = source
            .args_log
            .write(text.as_bytes(), self.args_log_bytes());
        envelope.result = Some(result_box(decl, envelope)?);
        if let Some(noted) = noted {
            source.note_running(noted, federated.id, envelope.invocation);
        }
        // 5. The confirmation, once the key of request is read.
        if asks_person {
            // The command of a provider leaves the project: no accord covers it.
            let asker = Asker {
                client: source.client.clone(),
                session: None,
            };
            return Err(self.park_for_confirmation(envelope, decl, asker));
        }
        Ok(Checked::Run(decl))
    }

    /// The one scope that follows from an argument (§3.5.1, step 4; docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.7.3): a
    /// command that switches a module on or off, for a module whose switch needs the scope
    /// `admin` (`RegistryBuilder::admin_switched`), is refused to a caller without it. Read for
    /// these commands only: the argument `field` names the module.
    fn admit_switch(
        &self,
        decl: &'static CommandDecl,
        field: &str,
        args: &dyn Reflect,
        grants: Grants,
    ) -> Result<(), CommandError> {
        if grants.admin() || self.admin_switched.is_empty() {
            return Ok(());
        }
        let module = decl
            .args
            .field_rank(field)
            .and_then(|rank| args.field(rank))
            .and_then(t3dd_reflect::value_as::<String>)
            .ok_or_else(internal)?;
        if self
            .admin_switched
            .iter()
            .any(|known| known.0 == module.as_str())
        {
            return Err(permission_denied(decl.name, "admin"));
        }
        Ok(())
    }

    /// The dynamic condition of `decl`, when it declares one.
    pub(crate) fn check_available(
        &self,
        decl: &'static CommandDecl,
        track: TrackId,
        invocation: InvocationId,
    ) -> Result<(), CommandError> {
        let Some(available) = decl.available else {
            return Ok(());
        };
        let mut warnings = Warnings::default();
        let ctx = ObserveCtx {
            site: CallSite::plain(
                self,
                track,
                TickIndex(0),
                &mut warnings,
                invocation,
                crate::endpoint::Grants::NONE,
            ),
            world: None,
        };
        available(&ctx)
    }

    /// Whether `grants` hold the class `effect`: `true` when it waits for a person.
    pub(crate) fn admit_class(
        &self,
        effect: crate::decl::Effect,
        grants: Grants,
    ) -> Result<bool, CommandError> {
        grants.admits(effect).ok_or_else(|| {
            CommandError::new(
                codes::PERMISSION_DENIED,
                t3dd_base::ErrorMessage::Encoded {
                    template: &NOT_GRANTED,
                    args: t3dd_base::MessageArgs::EMPTY,
                },
            )
        })
    }

    /// The scopes alone of `decl` for `grants` (its class, `admin`): whether it waits for a
    /// person. What a line of a script is checked against before the script runs: the
    /// availability is the gate's, when the line is called (a module the script switches
    /// on is off before it starts).
    pub(crate) fn admit_scopes(
        decl: &'static CommandDecl,
        grants: Grants,
        scopes: bool,
    ) -> Result<bool, CommandError> {
        admit_named(decl.name, decl.effect(), decl.admin, grants, scopes)
    }

    /// The scopes and the availability of `decl` for `grants`: whether it waits for a
    /// person. `scopes`: whether its class is checked here (not for a command whose class
    /// follows from its arguments).
    pub(crate) fn admit(
        &self,
        id: crate::decl::CommandId,
        decl: &'static CommandDecl,
        grants: Grants,
        scopes: bool,
    ) -> Result<bool, CommandError> {
        let confirm = Self::admit_scopes(decl, grants, scopes)?;
        if let Some(refusal) = self.refusal_of(id, decl) {
            return Err(refusal.error(decl));
        }
        Ok(confirm)
    }

    /// The key of request of `request`, a call of the command `id`, a dry run aside: the call
    /// runs (`Continue`, its key and the hash to note it in flight under, when its table has a
    /// place), or is answered by its first call (`Break`). The one reading of a key, for a
    /// command of the host and for a command a provider inscribed.
    fn read_request_key<'r>(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'r>,
        id: CommandId,
    ) -> Result<KeyRead<'r>, CommandError> {
        let Some(key) = request.request_key.filter(|_| !request.dry_run) else {
            return Ok(ControlFlow::Continue(None));
        };
        // The bounds of its table as the settings stand, read for a call with a key alone.
        source.follow_request_keys(self.request_keys_bounds());
        match source.look_up_key(key, id) {
            KeyLookup::Unknown(hash) => Ok(ControlFlow::Continue(hash.map(|hash| (hash, key)))),
            KeyLookup::Kept(kept) => Ok(ControlFlow::Break(Checked::Kept(kept))),
            KeyLookup::Running(first) => Ok(ControlFlow::Break(Checked::Joined(first))),
            KeyLookup::Full => Err(keys_in_flight()),
            KeyLookup::OtherCommand => Err(invalid(
                "the key of request is taken by another call: give each call a key of its own"
                    .to_owned(),
                None,
            )),
        }
    }

    /// The end of the gate: the key of request, then the copy of typed arguments (`typed`),
    /// the journal of arguments, the stamp, the confirmation. The key is read first, a dry run
    /// aside: a call again whose first call ran or runs still is never copied, logged, stamped
    /// nor asked of a person again. An unknown key is noted in flight just before the call is
    /// parked for a person or dispatched.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of a call checked so far, each borrowed apart"
    )]
    fn finish_check(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        id: crate::decl::CommandId,
        typed: Option<&dyn Reflect>,
        (confirm, coverable, grants): (bool, bool, Grants),
    ) -> Result<Checked, CommandError> {
        // 6. The key of request, read before the confirmation, the step 5 below
        // (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): a call again is never asked of a person twice.
        let noted = match self.read_request_key(source, request, id)? {
            ControlFlow::Continue(noted) => noted,
            ControlFlow::Break(answered) => return Ok(answered),
        };
        // The typed arguments, checked already, copied now that the call runs: into the box
        // the envelope keeps, or a new one.
        if let Some(value) = typed {
            envelope.args = Some(copied_args(decl, envelope, value)?);
        }
        envelope.grants = grants;
        // The new tool: a connection that saw an older catalogue asks a person first.
        let seen = *source
            .seen_generation
            .get_or_insert_with(|| self.generation());
        let generation = self.commands[id.index()].generation;
        let new_tool = generation > seen && !source.approved.contains(&decl.name);
        let asks_person = (confirm || new_tool) && !request.dry_run;
        // The places of the answers of a local source, before anything is noted, logged or
        // stamped: refused, the call ran nothing (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
        if let Some(local) = source.local {
            self.reserve_local_places(local, envelope, decl, asks_person)?;
        }
        // A game action of a solo world (one player, a local origin) skips the copy in JSON
        // and the place in the journal; its confirmation and its key of request stay.
        let solo_play = decl.play == PlayKind::Input
            && source.origin != CallOrigin::Network
            && self
                .track(envelope.track)
                .is_some_and(|inbound| inbound.players.issued() <= 1);
        let args = envelope.args.as_deref().ok_or_else(internal)?;
        if !solo_play {
            let log_bytes = self.args_log_bytes();
            let places = &self.commands[id.index()].places;
            envelope.args_ref = if !places.is_empty() {
                // A command with places (a batch, a call by name, a value of a type the call
                // names): the one call that keeps its pass through a value of JSON, its places
                // kept as the objects the client wrote.
                let mut value = serde_json::to_value(ValueToSerde(args)).unwrap_or_default();
                places.as_objects(&mut value);
                let canonical = serde_json::to_vec(&value).unwrap_or_default();
                source.args_log.write(&canonical, log_bytes)
            } else {
                source.args_log.write_with(log_bytes, args)
            };
        }
        envelope.result = Some(result_box(decl, envelope)?);
        if decl.play == PlayKind::Input {
            envelope.stamp = Some(self.stamp(source, request, envelope.track)?);
            envelope.late_by = request.recorded.map_or(0, |recorded| recorded.late);
        } else if source.id().run != 0
            && let Some(DateTarget::Tick(step)) = request.at
        {
            envelope.not_before = Some(step);
        }
        // The key in flight from here: the call is parked or dispatched, its answer to come.
        if let Some(noted) = noted {
            source.note_running(noted, id, envelope.invocation);
        }
        // 5. The confirmation, once the key of request is read.
        if asks_person {
            let asker = Asker {
                client: source.client.clone(),
                session: source.session.clone().filter(|_| coverable && !new_tool),
            };
            return Err(self.park_for_confirmation(envelope, decl, asker));
        }
        Ok(Checked::Run(decl))
    }

    /// Parks the call and answers `needs_confirmation` with its token. A call that forgets work not
    /// saved, made again by its source before a person answers, asks her nothing more: accepted
    /// later, a second request would lose what was done since. It is answered as the first one.
    fn park_for_confirmation(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        asker: Asker,
    ) -> CommandError {
        let now = self.clock.now().0;
        let mut left = Vec::new();
        let args = envelope.args.as_deref();
        let work = args.and_then(|args| self.work_forgotten(decl, args));
        if let Some(state) = work
            && let Some((token, first, plan)) =
                self.confirmations
                    .asked_already((&*envelope, state), now, &mut left)
        {
            // The answer of the person comes to the first call.
            envelope.invocation = first;
            return self.needs_confirmation(envelope, decl, (token, plan));
        }
        let ttl = u64::from(LiveSettings::get(&self.live.confirmation_ttl_ms)) * NS_PER_MS;
        // The plan goes with the request: a person decides on what the call would do.
        let plan = {
            let mut probe = Envelope::new(
                envelope.invocation,
                envelope.track,
                envelope.origin,
                envelope.author,
            );
            probe.args = envelope.args.as_deref().and_then(|args| {
                let mut copy = (decl.args.default_value?)();
                t3dd_reflect::copy_value(copy.as_mut(), args).ok()?;
                Some(copy)
            });
            // Those of the caller, and whether the call loses work not saved.
            probe.grants = envelope.grants;
            self.plan_now(&mut probe, decl, None, None);
            probe
                .result_as::<crate::decl::Plan>()
                .map(|plan| with_what_is_lost(decl, &plan.summary))
                .unwrap_or_else(|| with_what_is_lost(decl, ""))
        };
        let parked = envelope.hand_over();
        let parked =
            self.confirmations
                .park((parked, plan.clone(), asker, work), now, ttl, &mut left);
        self.tell_expired(left);
        match parked {
            Ok((token, nearer)) => {
                // An expiry nearer than any the endpoint sleeps until: it wakes to wait for it.
                if nearer {
                    self.wake();
                }
                self.emit_core(
                    crate::events::CoreTopic::ConfirmationRequested,
                    envelope.track,
                    TickIndex(0),
                    envelope.invocation,
                    [
                        token,
                        envelope.command.map_or(u64::MAX, |id| u64::from(id.0)),
                        0,
                    ],
                );
                self.ring_person();
                self.needs_confirmation(envelope, decl, (token, plan))
            }
            Err(back) => {
                // Not parked: the places of a local source it took come back to the answer
                // given now, which gives them all back.
                envelope.local_promised =
                    envelope.local_promised.saturating_add(back.local_promised);
                CommandError::built(
                    codes::BUSY,
                    &BUILT,
                    "too many confirmations wait already".to_owned(),
                    Vec::new(),
                )
                .worth_retrying()
            }
        }
    }

    /// The answer of the call `envelope` of `decl`, parked under `token`, whose plan is `plan`.
    fn needs_confirmation(
        &self,
        envelope: &Envelope,
        decl: &'static CommandDecl,
        (token, plan): (u64, String),
    ) -> CommandError {
        CommandError::built(
            codes::NEEDS_CONFIRMATION,
            &NEEDS_CONFIRMATION,
            format!(
                "{} waits for a person to confirm it",
                envelope
                    .command
                    .and_then(|id| self.command_name(id))
                    .unwrap_or(decl.name)
            ),
            vec![
                ("token", BuiltDetail::Text(format!("{token:x}"))),
                ("plan", BuiltDetail::Text(plan)),
            ],
        )
    }

    /// Tells the callers of the calls a person did not confirm in time, and says each resolved
    /// as expired (`confirmation.resolved`). A call a person approved, let go by a smaller table
    /// before its source took it, keeps the resolution said at its approval: its caller is told
    /// that nothing ran, worth calling again. One asked anew or given up is said withdrawn.
    pub(crate) fn tell_expired(&self, expired: Vec<Expired>) {
        for Expired {
            token,
            mut call,
            why,
        } in expired
        {
            let resolved = |outcome: u64| {
                self.emit_core(
                    crate::events::CoreTopic::ConfirmationResolved,
                    call.track,
                    TickIndex(0),
                    call.invocation,
                    [token, outcome, 0],
                );
                self.ring_person();
            };
            let error = match why {
                Left::Approved => CommandError::new(
                    codes::UNAVAILABLE,
                    t3dd_base::message!("the call was approved, but the table of confirmations shrank before it ran: nothing ran; call it again"),
                )
                .worth_retrying(),
                Left::AskedAnew => {
                    resolved(RESOLVED_WITHDRAWN);
                    CommandError::new(
                        codes::CONFIRMATION_EXPIRED,
                        t3dd_base::message!("the same call was made again after the work not saved had changed: the person is asked anew for that one, and nothing ran for this one"),
                    )
                }
                Left::GivenUp => {
                    resolved(RESOLVED_WITHDRAWN);
                    CommandError::new(
                        codes::CANCELLED,
                        t3dd_base::message!("its caller gave the call up before a person answered: nothing ran"),
                    )
                    // Made again under its key, it asks her: only her own refusal is kept.
                    .worth_retrying()
                }
                Left::Unanswered => {
                    resolved(RESOLVED_EXPIRED);
                    CommandError::new(
                        codes::CONFIRMATION_EXPIRED,
                        t3dd_base::ErrorMessage::Encoded {
                            template: &CONFIRMATION_EXPIRED,
                            args: t3dd_base::MessageArgs::EMPTY,
                        },
                    )
                }
            };
            call.fail(error);
            self.send_out(call);
        }
    }

    /// `confirmation.ttl_ms`, as it stands.
    pub(crate) fn confirmation_ttl_ms(&self) -> u32 {
        LiveSettings::get(&self.live.confirmation_ttl_ms)
    }

    /// Approves the parked call of `token`, and gives its client the accord of the session: its
    /// other calls that wait and that the accord covers are approved with it.
    ///
    /// # Errors
    ///
    /// `command.not_found` when it waits no more; `command.invalid_arguments` for a call no accord
    /// covers, which still waits.
    pub(crate) fn approve_for_session(&self, token: u64) -> Result<InvocationId, CommandError> {
        let now = self.clock.now().0;
        let Some(asker) = self.confirmations.asker(token, now) else {
            return Err(built(
                codes::NOT_FOUND,
                format!("no confirmation {token:x} waits"),
            ));
        };
        let Some(session) = &asker.session else {
            return Err(built(
                codes::INVALID_ARGUMENTS,
                "this command asks a person each time: approve it alone".to_owned(),
            ));
        };
        let approved = self.approve(token)?;
        self.accords.give(session, &asker.client);
        for other in self.confirmations.covered_by(session, now) {
            // One that ended meanwhile was told already.
            let _ended = self.approve(other);
        }
        self.ring_person();
        Ok(approved)
    }

    /// The time from now until the nearest expiry of a call waiting for a person, on the clock
    /// of the registry, zero once it passed; `None` when no call waits. One atomic read, and a
    /// read of the clock only when a call waits. An endpoint wakes at that time and calls
    /// [`Registry::expire_confirmations`].
    pub fn confirmations_time_left(&self) -> Option<core::time::Duration> {
        let nearest = self.confirmations.nearest_expiry.load(Ordering::Acquire);
        (nearest != NO_EXPIRY)
            .then(|| core::time::Duration::from_nanos(nearest.saturating_sub(self.clock.now().0)))
    }

    /// Lets the calls no person confirmed in time go: their callers told through the outbound
    /// queue, each said resolved as expired. Off the frame: under the lock of the table, which
    /// no frame takes.
    pub fn expire_confirmations(&self) {
        let mut expired = Vec::new();
        match self.confirmations.table.lock() {
            Ok(mut table) => {
                Confirmations::expire(&mut table, self.clock.now().0, &mut expired);
                self.confirmations.set_nearest(&table);
            }
            // A table a thread panicked under ends no call any more: no expiry to wait for.
            Err(_) => self
                .confirmations
                .nearest_expiry
                .store(NO_EXPIRY, Ordering::Release),
        }
        self.tell_expired(expired);
    }

    /// Approves a parked call: its source takes it again and dispatches it with itself, at
    /// its next service (`service_waits`), or at the next step of its replay, which the
    /// approval wakes; the command approved joins what it may call.
    pub(crate) fn approve(&self, token: u64) -> Result<InvocationId, CommandError> {
        self.approve_over(token, None)
    }

    /// [`Self::approve`], the person told of the state `told` of the work not saved
    /// (`ConfirmationEntry::work`); without it, the state when the call was made. The one rule of
    /// every way to agree: over another work, nothing is approved, and she is asked again.
    pub(crate) fn approve_over(
        &self,
        token: u64,
        told: Option<u64>,
    ) -> Result<InvocationId, CommandError> {
        let now = self.clock.now().0;
        let waits_no_more = || built(codes::NOT_FOUND, format!("no confirmation {token:x} waits"));
        let source = self
            .confirmations
            .approve(token, now, (told, self.unsaved_work()))
            .map_err(|why| match why {
                NotApproved::WaitsNoMore => waits_no_more(),
                NotApproved::WorkChanged => CommandError::new(
                    codes::CONFLICT,
                    t3dd_base::message!("the work not saved changed since the person was asked, and this call would lose it: nothing is done; confirm it again to lose the work as it is now"),
                ),
            })?;
        // The stop of a replay wins over an approval that comes before its last step: the call
        // taken back out, said withdrawn, refused as a request that waits no more. A call its
        // replay already took again plays: the approval stands.
        let withdrawn = self.replay_cancel_asked(source) && self.withdraw_replay(source) > 0;
        let outcome = if withdrawn {
            RESOLVED_WITHDRAWN
        } else {
            RESOLVED_APPROVED
        };
        self.emit_core(
            crate::events::CoreTopic::ConfirmationResolved,
            TrackId::MAIN,
            TickIndex(0),
            InvocationId::NONE,
            [token, outcome, 0],
        );
        // The endpoint carries the event; a local source takes its call again at its next read.
        self.wake();
        self.wake_local_source(source);
        if withdrawn {
            return Err(waits_no_more());
        }
        self.wake_replay(source);
        self.ring_person();
        Ok(InvocationId::NONE)
    }

    /// The calls of a live source a person approved that their source has not taken again yet:
    /// those of a replay are counted apart, their replay takes them itself. One atomic read, no
    /// lock. An endpoint whose sources hold no wait serves them only
    /// when it is not 0 (a call approved waits for the next service of its source). Read after
    /// the endpoint lowered its wake flag: an approval it does not see here is counted after
    /// this read, and its wake (`confirmation.approve` wakes the endpoint) comes after that.
    pub fn approved_calls_to_take(&self) -> u32 {
        self.confirmations.approved.load(Ordering::SeqCst)
    }

    /// The calls of `source` a person approved, dispatched with it; the calls past their
    /// time told. What `service_waits` does first. Whether it took an approved call: one
    /// given to its queue answers later.
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    pub(crate) fn service_confirmations(
        &self,
        source: &mut CallSource,
        answered: &mut Vec<Box<Envelope>>,
    ) -> bool {
        self.take_confirmed(source, answered, || {})
    }

    /// `service_confirmations`, which calls `before` once when it took an approved call, before it
    /// gives any.
    #[expect(
        clippy::vec_box,
        reason = "the box of a call moves between the queues and tables, never copied nor freed on the frame"
    )]
    pub(crate) fn take_confirmed(
        &self,
        source: &mut CallSource,
        answered: &mut Vec<Box<Envelope>>,
        before: impl FnOnce(),
    ) -> bool {
        let (approved, expired) = self
            .confirmations
            .take_settled(source.id(), self.clock.now().0);
        self.tell_expired(expired);
        let took = !approved.is_empty();
        if took {
            before();
        }
        for mut call in approved {
            let Some((decl, name)) = call.command.and_then(|id| self.call_decl(id)) else {
                // Never dropped in silence: its caller hears it, and its key keeps the refusal.
                call.fail(internal());
                answered.push(call);
                continue;
            };
            if !source.approved.contains(&name) {
                source.approved.push(name);
            }
            if let CallTicket::Ready(done) = self.dispatch(call, decl, Some(&mut *source), 0) {
                answered.push(done);
            }
        }
        took
    }

    /// The caller of `invocation` gives it up: while a person has not answered, her question is taken
    /// away and the call is answered `cancelled`. One she accepted goes on, and says its job.
    pub fn give_up(&self, invocation: InvocationId) {
        let given_up = self.confirmations.give_up(invocation, self.clock.now().0);
        self.tell_expired(given_up.into_iter().collect());
    }

    /// Rejects a parked call: its caller gets `cancelled`.
    pub(crate) fn reject(&self, token: u64) -> Result<InvocationId, CommandError> {
        let mut envelope = self.take_confirmation(token)?;
        let invocation = envelope.invocation;
        self.emit_core(
            crate::events::CoreTopic::ConfirmationResolved,
            envelope.track,
            TickIndex(0),
            invocation,
            [token, RESOLVED_REFUSED, 0],
        );
        envelope.fail(CommandError::new(
            codes::CANCELLED,
            t3dd_base::message!("a person refused the command"),
        ));
        self.send_out(envelope);
        self.ring_person();
        Ok(invocation)
    }

    /// The parked call of `token`, when it still waits.
    fn take_confirmation(&self, token: u64) -> Result<Box<Envelope>, CommandError> {
        self.confirmations
            .take(token, self.clock.now().0)
            .ok_or_else(|| built(codes::NOT_FOUND, format!("no confirmation {token:x} waits")))
    }

    /// The one place an answer is sent from off the frame, in constant time
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1): to the queue of its local source, by
    /// the number of the source; any other answer, an answer of a replay first, to the outbound
    /// queue, or past it, its overflow, read after it, never lost; the endpoint is woken. Off the
    /// frame: the overflow is under a lock. While the overflow holds anything, an answer goes
    /// behind it, never into the queue ahead of it: the endpoint reads them in the order they
    /// were sent (one atomic read). A boundary, node 2 and node S2 never come here: they put out
    /// through `send_local` then `push_out`, lock-free, their own table keeping what finds no
    /// room. The job a `pending` carries (`Envelope::launch`) is spawned once it is out.
    pub(crate) fn send_out(&self, envelope: Box<Envelope>) {
        let Err(mut envelope) = self.send_local(envelope) else {
            return;
        };
        let launch = envelope.launch.take();
        let queued = if self.overflowed.load(Ordering::Acquire) > 0 {
            Err(envelope)
        } else {
            self.outbound.push(envelope)
        };
        if let Err(envelope) = queued {
            // Off the frame: a slow endpoint finds it after the queue, never lost.
            self.push_overflow(envelope);
        }
        if let Some(job) = launch {
            self.launch_continued(*job);
        }
        self.wake();
    }

    /// Puts an answer of a frame that is not a local source's in the outbound queue, lock-free:
    /// given back when the queue is full, or while its overflow holds anything, as if it were
    /// full, so that none passes what went there. A boundary, node 2 and node S2 keep what comes
    /// back in their table, which waits for room (`has_out_room`): the back-pressure stays
    /// bounded (`command.outbound_capacity`, then the full table of a track and `busy` at
    /// admission), and the frame never takes the lock of the overflow. The job a `pending` carries
    /// (`Envelope::launch`) is spawned once that `pending` is in the queue; given back, the
    /// `pending` keeps it. The endpoint is not woken here.
    pub(crate) fn push_out(&self, mut envelope: Box<Envelope>) -> Result<(), Box<Envelope>> {
        if self.overflowed.load(Ordering::Acquire) > 0 {
            return Err(envelope);
        }
        let launch = envelope.launch.take();
        self.after_send(self.outbound.push(envelope), launch)
    }

    /// What follows a send of an answer whose job (`Envelope::launch`) was set aside: sent, the
    /// job is spawned, after its `pending`; given back, the `pending` keeps it.
    #[inline]
    fn after_send(
        &self,
        sent: Result<(), Box<Envelope>>,
        launch: Option<Box<crate::jobs::ContinuedJob>>,
    ) -> Result<(), Box<Envelope>> {
        match sent {
            Ok(()) => {
                if let Some(job) = launch {
                    self.launch_continued(*job);
                }
                Ok(())
            }
            Err(mut envelope) => {
                envelope.launch = launch;
                Err(envelope)
            }
        }
    }

    /// Whether an answer of a frame finds room out (`push_out`): the outbound queue not full,
    /// and its overflow empty. Two atomic reads.
    pub(crate) fn has_out_room(&self) -> bool {
        !self.outbound.is_full() && self.overflowed.load(Ordering::Acquire) == 0
    }

    /// Puts an answer at the end of the overflow, read after the queue, never lost: off the
    /// frame only.
    fn push_overflow(&self, envelope: Box<Envelope>) {
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::OverflowLock);
        let mut overflow = self
            .overflow
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        overflow.push_back(envelope);
        self.overflowed.fetch_add(1, Ordering::AcqRel);
    }

    /// Sends `envelope` to the queue of its local source, when it is the answer of one: the
    /// envelope back otherwise, an answer of a replay first (`run` read before the range of the
    /// number), which goes to its script through the outbound queue. The place is found by a
    /// subtraction, its state read once, no walk (DEC-080), its queues by one load, no lock. An
    /// answer of a generation the place no longer holds is let go and counted, the places it
    /// held given back while that generation holds the count still: never given to the next
    /// holder of the place. An answer of no known generation (no place ever taken for its call)
    /// is taken by the generation open. One that holds a place takes it in the queue and gives
    /// back the places it holds past its own: whoever carries the call on took its share when it
    /// was handed over (`Envelope::hand_over`). One without a place goes to the overflow of the
    /// place, counted (`LocalPlace::unplaced`); the overflow full, it is let go and counted, the
    /// end of a job kept for `job.status` all the same. The source is woken through its mark:
    /// one wake at most between two of its reads, none on the thread that reads it.
    /// The job a `pending` carries (`Envelope::launch`) is spawned once that `pending` is in the
    /// queue of its source, or let go with its generation; given back, the `pending` keeps it.
    pub(crate) fn send_local(&self, mut envelope: Box<Envelope>) -> Result<(), Box<Envelope>> {
        let Some(place) = envelope.invocation.source.local_place() else {
            return Err(envelope);
        };
        let launch = envelope.launch.take();
        self.after_send(self.send_to_its_source(envelope, place), launch)
    }

    /// `send_local`, for an answer of the local source at `place`, its job aside.
    fn send_to_its_source(
        &self,
        mut envelope: Box<Envelope>,
        place: usize,
    ) -> Result<(), Box<Envelope>> {
        let promised = core::mem::take(&mut envelope.local_promised);
        let generation = envelope.local_generation;
        let Some(slot) = self.local_places.get(place) else {
            self.local_answer_late(envelope);
            return Ok(());
        };
        #[cfg(test)]
        slot.state_reads.fetch_add(1, Ordering::Relaxed);
        let state = slot.state.load(Ordering::Acquire);
        let current = if generation != 0 {
            state == crate::registry::place_state(generation, true)
        } else {
            state & crate::registry::PLACE_OPEN != 0
        };
        // For the tests: a close, or a close and an opening, between the read of the state and
        // the read of the queues.
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::BEFORE_LOCAL_FILES);
        let guard = slot.files.load();
        let (true, Some(files)) = (current, guard.as_deref()) else {
            drop(guard);
            slot.give_places_back(generation, u32::from(promised));
            self.local_answer_late(envelope);
            return Ok(());
        };
        if promised > 0 {
            let Err(back) = files.answers.push(envelope) else {
                // The queues let go at once: a close or an opening that waits for them waits one
                // push at most.
                drop(guard);
                slot.give_places_back(generation, u32::from(promised - 1));
                self.wake_local(slot);
                return Ok(());
            };
            // Never but for an answer of an ended generation pushed late: its places all go
            // back, and it waits in the overflow as an answer without a place.
            slot.give_places_back(generation, u32::from(promised));
            envelope = back;
        }
        // The overflow follows `command.local.answers_capacity` as its opening read it, whatever
        // the capacity of its queue made for a larger one.
        let room = files.overflow.len()
            < usize::try_from(slot.capacity.load(Ordering::Relaxed)).unwrap_or(usize::MAX);
        let pushed = if room {
            files.overflow.push(envelope)
        } else {
            Err(envelope)
        };
        // The queues it was pushed in, known by their address once let go.
        let pushed_in = core::ptr::from_ref(files);
        drop(guard);
        match pushed {
            // Counted and woken while a source holds the place and its queues are still those it
            // was pushed in: their reader reads it, and lets it go if it is not its own. Counted
            // for the generation it was pushed for, or for the generation open when it is of none
            // (it is that source's to read).
            Ok(()) => {
                let now = slot.state.load(Ordering::Acquire);
                let same_queues = slot
                    .files
                    .load()
                    .as_deref()
                    .is_some_and(|files| core::ptr::eq(files, pushed_in));
                if now & crate::registry::PLACE_OPEN != 0 && same_queues {
                    if now == state || generation == 0 {
                        slot.unplaced.fetch_add(1, Ordering::Relaxed);
                    }
                    self.wake_local(slot);
                }
            }
            Err(lost) => {
                self.counters
                    .local_answers_dropped
                    .fetch_add(1, Ordering::Relaxed);
                // The end of a job stays readable by `job.status` and `job.wait`.
                drop(self.taken(lost));
            }
        }
        Ok(())
    }

    /// An answer to a local source whose generation ended: let go and counted, the end of a job
    /// kept for `job.status` all the same.
    pub(crate) fn local_answer_late(&self, envelope: Box<Envelope>) {
        self.counters
            .local_answers_late
            .fetch_add(1, Ordering::Relaxed);
        drop(self.taken(envelope));
    }

    /// Wakes the local source of `slot` through its mark: none on the thread that reads it, one
    /// at most between two of its reads, none once it closed (its wake taken away).
    pub(crate) fn wake_local(&self, slot: &crate::registry::LocalPlace) {
        if slot.reader.load(Ordering::Relaxed) == crate::events::thread_number() {
            return;
        }
        // The barrier, then one read, then one exchange acquire-release: against the opening,
        // which sets the wake then lowers the mark, a mark raised here sees the wake set.
        fence(Ordering::SeqCst);
        let raised = !(slot.wake_asked.load(Ordering::Acquire)
            || slot.wake_asked.swap(true, Ordering::AcqRel));
        if raised && let Some(waker) = slot.waker.load().as_deref() {
            waker.wake();
        }
    }

    /// The place of the local source `source`, when it is the number of one: one subtraction.
    pub(crate) fn local_place_of(&self, source: SourceId) -> Option<&crate::registry::LocalPlace> {
        source
            .local_place()
            .and_then(|place| self.local_places.get(place))
    }

    /// Wakes the local source of `source`, when it is one and its place is open: a person
    /// approved one of its calls, which it takes again at its next read; or a topic it follows
    /// has events.
    pub(crate) fn wake_local_source(&self, source: SourceId) {
        if let Some(place) = source.local_place() {
            self.wake_local_place(place);
        }
    }

    /// Wakes the local source of the place `place`, when a source holds it.
    pub(crate) fn wake_local_place(&self, place: usize) {
        if let Some(slot) = self.local_places.get(place)
            && slot.is_held()
        {
            self.wake_local(slot);
        }
    }

    /// Takes the places of the answers a call of the local source `local` may give, at the gate,
    /// before its deposit (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): its answer; one more when it waits for a
    /// person; one more when its declaration may start a job; one more when it may end on an
    /// event. Refused `busy`, with the delay advised on its track, when they do not hold under
    /// `command.local.answers_capacity`: nothing is deposited.
    fn reserve_local_places(
        &self,
        (place, generation): (usize, u64),
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        asks_person: bool,
    ) -> Result<(), CommandError> {
        let may_job = may_start_a_job(decl, envelope.dry_run);
        let promised =
            1 + u8::from(asks_person) + u8::from(may_job) + u8::from(decl.ending.is_some());
        let Some(slot) = self.local_places.get(place) else {
            return Err(internal());
        };
        if !slot.reserve_places(generation, u32::from(promised)) {
            self.counters.busy_refusals.fetch_add(1, Ordering::Relaxed);
            return Err(self.busy(envelope.track));
        }
        envelope.local_promised = promised;
        envelope.local_generation = generation;
        Ok(())
    }

    /// Gives back the places of answers `envelope` still holds in the queue of its local source:
    /// an answer given now, at the gate, that takes no place (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1).
    /// Nothing once the generation of its place changed: the count is the next generation's.
    pub(crate) fn release_local(&self, envelope: &mut Envelope) {
        let promised = core::mem::take(&mut envelope.local_promised);
        if promised > 0
            && let Some(slot) = self.local_place_of(envelope.invocation.source)
        {
            slot.give_places_back(envelope.local_generation, u32::from(promised));
        }
    }

    /// One more place of answer for `envelope` of a local source, when its place holds it in the
    /// generation of the call: a call that goes on as a job its declaration did not announce (its
    /// handler reached files on a thread of a frame). Without a place, its end comes to the
    /// overflow of the place.
    pub(crate) fn promise_one_more(&self, envelope: &mut Envelope, decl: &'static CommandDecl) {
        if may_start_a_job(decl, envelope.dry_run) {
            return;
        }
        self.one_more_answer_place(envelope);
    }

    /// One more place of answer for `envelope` of a local source, when its place holds it in the
    /// generation of the call: a call whose end comes after a `pending` its declaration did not
    /// announce (a job its handler started, a call held by the boundary for its change of
    /// players dated for a group). Nothing for a call of another source. Without a place, its
    /// end comes to the overflow of the place.
    pub(crate) fn one_more_answer_place(&self, envelope: &mut Envelope) {
        if envelope.local_promised == 0 {
            return;
        }
        if let Some(slot) = self.local_place_of(envelope.invocation.source)
            && slot.reserve_places(envelope.local_generation, 1)
        {
            envelope.local_promised = envelope.local_promised.saturating_add(1);
        }
    }

    /// The stamp of a game action, set by the gate, never by the caller.
    fn stamp(
        &self,
        source: &mut CallSource,
        request: &CallRequest<'_>,
        track: TrackId,
    ) -> Result<PlayStamp, CommandError> {
        let inbound = self.track(track).ok_or_else(|| unknown_track(track))?;
        let target = match request.at {
            None => StampTarget::tick(TickIndex(inbound.next_tick.load(Ordering::Acquire))),
            Some(date) => self.resolve_date(date)?,
        };
        let (player, stamp_source, seq) = match request.recorded {
            // A recorded stamp comes from a replay of a script only: a call never names
            // the author of another; and never the world as a player.
            Some(_) if source.id.run == 0 => {
                return Err(built(
                    codes::PERMISSION_DENIED,
                    "only a replay of a script gives a recorded stamp".to_owned(),
                ));
            }
            Some(recorded) if recorded.player == PlayerId::WORLD => {
                return Err(crate::boundary::play_error(
                    crate::play::Admission::UnknownPlayer,
                ));
            }
            Some(recorded) => (recorded.player, recorded.source, recorded.seq),
            None => (
                source.bindings.player(track),
                source.id,
                source.next_play_seq(),
            ),
        };
        source.stamped_play = true;
        if source.id.run == 0
            && let Some(generation) = self.track_generation(track)
            && !source.played_on.contains(&(track, generation))
        {
            source.played_on.retain(|(played, _)| *played != track);
            source.played_on.push((track, generation));
        }
        Ok(PlayStamp {
            player,
            source: stamp_source,
            seq,
            target,
            origin: source.origin,
            sub_step: 0,
            sampled: request.recorded.is_some_and(|recorded| recorded.sampled),
            source_left: false,
        })
    }

    /// Resolves a date into its stored form: a time base by its name, a time code into an
    /// index of images by its source's format, after checking it.
    pub(crate) fn resolve_date(&self, date: DateTarget) -> Result<StampTarget, CommandError> {
        match date {
            DateTarget::Tick(tick) => Ok(StampTarget::tick(tick)),
            DateTarget::SequenceTime { sequence, at } => {
                let (base, _) = self
                    .time_bases
                    .iter()
                    .enumerate()
                    .find(|(_, base)| base.sequence() == Some(sequence))
                    .ok_or_else(no_time_base)?;
                Ok(StampTarget {
                    kind: DateKind::SequenceTime,
                    base: TimeBaseIndex(u16::try_from(base).map_err(|_| internal())?),
                    value: at.value,
                    rate: at.rate,
                })
            }
            DateTarget::AudioSample { clock, at } => {
                let (index, base) = self.time_base(clock).ok_or_else(no_time_base)?;
                if base.rate() != at.rate {
                    return Err(CommandError::new(
                        codes::SAMPLE_RATE_MISMATCH,
                        t3dd_base::message!("the sample is counted at another rate than its clock"; hint_command = "command.time_base.list"),
                    ));
                }
                Ok(StampTarget {
                    kind: DateKind::AudioSample,
                    base: index,
                    value: at.value,
                    rate: at.rate,
                })
            }
            DateTarget::Timecode { source, at, format } => {
                let (index, base) = self.time_base(source).ok_or_else(no_time_base)?;
                let source_format = base.timecode_format().ok_or_else(no_time_base)?;
                if format.is_some_and(|given| given != source_format) {
                    return Err(CommandError::new(
                        codes::TIMECODE_FORMAT_MISMATCH,
                        t3dd_base::message!("the format given is not the format of the source of time codes"; hint_command = "command.time_base.list"),
                    ));
                }
                let frame = at.to_index(source_format).map_err(|error| {
                    built(
                        codes::INVALID_ARGUMENTS,
                        format!("the time code is not valid: {error}"),
                    )
                })?;
                Ok(StampTarget {
                    kind: DateKind::Timecode,
                    base: index,
                    value: i64::try_from(frame).unwrap_or(i64::MAX),
                    rate: source_format.rate,
                })
            }
        }
    }

    /// The step 7: the queue of the phase.
    pub(crate) fn dispatch(
        &self,
        mut envelope: Box<Envelope>,
        decl: &'static CommandDecl,
        mut source: Option<&mut CallSource>,
        wait_ms: u32,
    ) -> CallTicket {
        // A dry run is planned at once when the call itself would run at once or as a job of
        // its track; a global one is planned at node S2, in its rank, with what the lot lends.
        let plan_at_once = decl.phase == Phase::Immediate
            || (decl.phase == Phase::Background && decl.scope == Scope::Track);
        if envelope.dry_run && plan_at_once {
            self.plan_now(&mut envelope, decl, None, None);
            return CallTicket::Ready(envelope);
        }
        // A prepared command does not start its job here: node S2 prepares it first, in the
        // order of the main track, with what the lot lends.
        let to_job = decl.prepare.is_none()
            && (decl.phase == Phase::Background
                || matches!(decl.entry, Entry::Persist(_) | Entry::Background { .. }));
        // A command a provider inscribed is a job in a dry run too: the provider answers the
        // dry run itself (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1). Read for a dry run
        // of a job only.
        if to_job && (!envelope.dry_run || is_federation_carrier(decl)) {
            self.start_recorded(&mut envelope, decl, source.as_deref_mut(), Self::start_job);
            // A caller that waits gets one answer: the final envelope when the job ends in
            // time, its `pending` at the deadline otherwise.
            if let (Some(job), Some(deadline), Some(source)) =
                (envelope.job, self.wait_deadline(wait_ms), source)
                && envelope.status == Status::Pending
                && self.register_wait(
                    source,
                    envelope.invocation,
                    deadline,
                    crate::jobs::WaitOn::Job { job, report: false },
                )
            {
                return CallTicket::Queued(envelope.invocation);
            }
            return CallTicket::Ready(envelope);
        }
        if decl.phase == Phase::Immediate {
            self.run_immediate(&mut envelope, decl, source, wait_ms);
            return CallTicket::Ready(envelope);
        }
        let waits = decl.prepare.is_some()
            && match (self.wait_deadline(wait_ms), source.as_deref_mut()) {
                (Some(deadline), Some(source)) => {
                    self.wait_for_prepared(&mut envelope, source, deadline)
                }
                _ => false,
            };
        let track = if decl.scope == Scope::Global {
            TrackId::MAIN
        } else {
            envelope.track
        };
        let refused = match self.track_open(track) {
            None => match self.stop_without_its_track(envelope, track) {
                Ok(invocation) => return CallTicket::Queued(invocation),
                Err(back) => {
                    envelope = back;
                    unknown_track(track)
                }
            },
            Some((inbound, state)) => {
                let invocation = envelope.invocation;
                envelope = match self.stop_in_its_place(envelope, inbound) {
                    Ok(()) => return CallTicket::Queued(invocation),
                    Err(back) => back,
                };
                // Admitted for the generation the table was found open in: never played by
                // another (`deposit`).
                let generation = crate::registry::generation_of(state);
                // A spare for the answer its boundary may hold, made here, off the frame.
                inbound.top_up_spares(source.as_deref_mut(), envelope.command);
                match self.deposit(inbound, track, generation, envelope) {
                    Ok(()) => {
                        // A host at rest answers now, not at its next deadline; the call is
                        // in the queue before the wake goes, one wake between two reads, none
                        // while the table of the track is full of answers waiting for room.
                        self.wake_for_deposit(inbound);
                        return CallTicket::Queued(invocation);
                    }
                    Err(crate::boundary::Deposit::Full(back)) => {
                        envelope = back;
                        self.counters.busy_refusals.fetch_add(1, Ordering::Relaxed);
                        busy_after(inbound.retry_after_ms.load(Ordering::Relaxed))
                    }
                    // Closed, or born again at its place, since it was found open.
                    Err(crate::boundary::Deposit::Gone(back)) => {
                        envelope = back;
                        unknown_track(track)
                    }
                }
            }
        };
        // Refused at the gate: the caller hears it now, its wait goes at once, and its key of
        // request, which nothing ran, too.
        envelope.fail(refused);
        envelope.release_prepared();
        if let Some(source) = source {
            if waits {
                source.drop_wait(envelope.invocation);
            }
            if let Some(key) = envelope.request_key.as_deref() {
                source.drop_key(key, envelope.invocation);
            }
        }
        CallTicket::Ready(envelope)
    }

    /// The call of the stop of the host (`RegistryBuilder::stop_command`), not a dry run, goes
    /// to its own place, held there until a boundary of the main track has read the calls
    /// deposited before it, then run by node S2 after the global ones among them: no queue a
    /// caller that never reads its answers fills holds it back, and a source's calls before
    /// its stop are served before it. The main track is woken for that read. Any other call, a
    /// dry run of the stop, or a stop while another holds the place, comes back: it goes the
    /// way of any call. One comparison for any other call.
    fn stop_in_its_place(
        &self,
        envelope: Box<Envelope>,
        main: &TrackInbound,
    ) -> Result<(), Box<Envelope>> {
        if envelope.dry_run || self.stop_command.is_none() || envelope.command != self.stop_command
        {
            return Err(envelope);
        }
        // For the tests: the closing of the main track between the read of its state by the
        // dispatch and the exchange below.
        #[cfg(test)]
        crate::boundary::test_pause(&crate::boundary::BEFORE_STOP_PLACE);
        // The place is taken in one exchange, before the deposit: of two stops at once, one
        // takes it, the other goes the way of any call. Why the place is never lost: only the
        // gate that wins this exchange pushes to the lane, and node S2 frees the place
        // (`STOP_NONE`) only after it took the stop out of the lane (`run_the_stop`); so the
        // lane is empty whenever the place is free, the push below finds its one place, and a
        // stop in the lane always has its place taken. The boundary may release the place
        // before the push: the barrier after the push answers it (see below). Acquire-release:
        // the calls of this source deposited before are seen by the boundary that reads
        // `STOP_HELD`.
        if self
            .stop_state
            .compare_exchange(
                crate::registry::STOP_NONE,
                crate::registry::STOP_HELD,
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_err()
        {
            return Err(envelope);
        }
        if let Err(back) = self.stop_lane.push(envelope) {
            // Not reached (the lane is empty while the place is free): the place is given back
            // all the same, and the stop goes the way of any call.
            self.stop_state
                .store(crate::registry::STOP_NONE, Ordering::Release);
            return Err(back);
        }
        // Against the release of the boundary, which writes the state then passes a barrier
        // before any lot reads the lane (`Registry::release_stop`): one of the two sees the
        // other. Released already: node S2 may have found the lane empty, and is woken for the
        // stop now. Held: the boundary that releases it later, or node S2 after it, finds it
        // in the lane.
        fence(Ordering::SeqCst);
        if self.stop_state.load(Ordering::Relaxed) == crate::registry::STOP_RELEASED {
            self.wake_service();
        } else if self.main_held_by_program().is_some() && !self.track_ready(TrackId::MAIN) {
            // A host whose program holds the main track (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1), the track not
            // ready after the barrier: no boundary will release the stop, node S2 does, at the
            // head of its next pass (`release_stop_without_main_track`). Against the
            // closing, which makes its exchange, passes a sequentially consistent barrier,
            // answers the calls, then wakes the service: of two threads that each write then read
            // what the other wrote across such barriers, one at least sees the other's write;
            // either this read sees the track closed and wakes the service, or the closing comes
            // after it, and its own wake comes after this deposit.
            self.wake_service();
        } else {
            // Against the boundary, which lowers the mark then reads the state: one of the two
            // sees the other (`wake_service_for`).
            self.wake_service_for(main);
        }
        Ok(())
    }

    /// The stop of the host when the main track is not open, in a host whose program holds it
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.5.1): it takes its place all the same, never refused for want of a
    /// track; node S2 releases it at the head of its next pass. Any other call, or in any other
    /// host, comes back, refused as before.
    fn stop_without_its_track(
        &self,
        envelope: Box<Envelope>,
        track: TrackId,
    ) -> Result<InvocationId, Box<Envelope>> {
        if track != TrackId::MAIN {
            return Err(envelope);
        }
        let Some(main) = self.main_held_by_program() else {
            return Err(envelope);
        };
        let invocation = envelope.invocation;
        self.stop_in_its_place(envelope, main).map(|()| invocation)
    }

    /// A caller waits for the final answer of a prepared command, on its invocation: no place
    /// of job is taken here, node S2 takes one in the order of arrival when the job starts,
    /// and the wait follows the job from then. `false` when its source holds no more waits:
    /// the caller then hears `pending` when the job starts, then its end.
    fn wait_for_prepared(
        &self,
        envelope: &mut Envelope,
        source: &mut CallSource,
        deadline: u64,
    ) -> bool {
        let wait = crate::jobs::PreparedWait::new();
        let on = crate::jobs::WaitOn::Prepared(wait.clone());
        if !self.register_wait(source, envelope.invocation, deadline, on) {
            return false;
        }
        let mut prepared = crate::envelope::PreparedCall::new();
        prepared.wait = Some(wait);
        envelope.prepared = Some(Box::new(prepared));
        true
    }

    /// `busy` for a call of `track`, with the delay its last boundary published: the
    /// `command.busy_retry_permille` of the version of settings applied to its world, at its
    /// rate. One atomic read, no lock, no search by name. A track that has passed no boundary
    /// yet has the delay of a new track.
    pub(crate) fn busy(&self, track: TrackId) -> CommandError {
        busy_after(self.retry_after_ms(track))
    }

    /// `busy` at the boundary of a track, with the delay of the budget it holds.
    pub(crate) fn busy_at(budget: crate::settings::BoundaryBudget) -> CommandError {
        busy_after(budget.retry_after_ms())
    }

    /// The delay advised with `busy` on a track that has passed no boundary: the default of
    /// `command.busy_retry_permille`, at the rate of a new track.
    pub(crate) fn new_track_retry_after_ms(&self) -> u64 {
        crate::settings::BoundaryBudget::of_new_track(self.host.steps_per_second).retry_after_ms()
    }

    /// Runs the plan of a dry run, now, on `world` when it reads one, its plan lent
    /// `owner_state` when the holder of a boundary lends it (`ObserveCtx::owner_state`).
    pub(crate) fn plan_now(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        world: Option<&dyn crate::context::WorldRead>,
        owner_state: Option<&mut (dyn core::any::Any + Send)>,
    ) {
        let Some(args) = envelope.args.take() else {
            envelope.fail(internal());
            return;
        };
        let (outcome, warnings) = self.plan_of(
            decl,
            args.as_ref(),
            (envelope.track, envelope.invocation, envelope.grants),
            world,
            owner_state,
        );
        envelope.warnings = warnings;
        match outcome {
            Ok(plan) => {
                envelope.status = Status::Done;
                envelope.result = Some(Box::new(plan));
            }
            Err(error) => envelope.fail(error),
        }
    }

    /// The plan of a dry run of `decl` with `args`, for the call `(track, invocation)` of a
    /// caller of `grants`, on `world` when it reads one, lent `owner_state` at the boundary of
    /// a track whose holder lends it; and the warnings it said.
    pub(crate) fn plan_of(
        &self,
        decl: &'static CommandDecl,
        args: &dyn Reflect,
        (track, invocation, grants): (TrackId, InvocationId, crate::endpoint::Grants),
        world: Option<&dyn crate::context::WorldRead>,
        owner_state: Option<&mut (dyn core::any::Any + Send)>,
    ) -> (Result<Plan, CommandError>, Warnings) {
        let mut warnings = Warnings::default();
        let outcome = {
            let mut ctx = ObserveCtx {
                site: CallSite {
                    dry_run: true,
                    owner_state,
                    ..CallSite::plain(self, track, TickIndex(0), &mut warnings, invocation, grants)
                },
                world,
            };
            match decl.plan {
                Some(plan) => plan(args, &mut ctx),
                None => Ok(Plan {
                    summary: format!("{} changes nothing", decl.name),
                    ..Plan::default()
                }),
            }
        };
        (outcome, warnings)
    }

    /// Runs an `immediate` command on the caller's thread. A command whose end is an event, its
    /// end noted by its handler, is then waited for up to `wait_ms` (`wait_for_ending`).
    fn run_immediate(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        mut source: Option<&mut CallSource>,
        wait_ms: u32,
    ) {
        let Some((args, mut result)) = envelope.take_call_parts() else {
            return;
        };
        let mut warnings = Warnings::default();
        // The caller of a job the handler starts, lent to the handler and read when the call
        // goes on as a job.
        let mut spawned = None;
        let site = CallSite {
            // Lent to the handler: the source is the gate's again after it, for a call that
            // goes on as a job.
            source: source.as_deref_mut(),
            spawned: Some(&mut spawned),
            ending: if decl.ending.is_some() {
                crate::context::EndingSlot::Open
            } else {
                crate::context::EndingSlot::Closed
            },
            ..CallSite::plain(
                self,
                envelope.track,
                TickIndex(0),
                &mut warnings,
                envelope.invocation,
                envelope.grants,
            )
        };
        // Whether the handler answered `pending` and left a wait that answers this call later
        // (`job.wait`, `event.read` with a duration): its `pending` then announces a second
        // answer. The waits of the source are read for a `pending` only: any other answer pays
        // one comparison.
        let follows = |outcome: &Result<Applied, CommandError>, site: &CallSite<'_>| {
            matches!(outcome, Ok(Applied::Pending))
                && site
                    .source
                    .as_deref()
                    .is_some_and(|source| source.answers_later(site.invocation))
        };
        let mut answer_follows = false;
        // What the gate does with the end a handler noted.
        let mut ending_start = None;
        let (command, track) = (envelope.command, envelope.track);
        let outcome = match decl.entry {
            Entry::Observe(handler) => {
                let mut ctx = ObserveCtx { site, world: None };
                let outcome = handler(args.as_ref(), result.as_mut(), &mut ctx);
                answer_follows = follows(&outcome, &ctx.site);
                outcome
            }
            Entry::Control(handler) => {
                let mut ctx = ControlCtx { site, world: None };
                let outcome = handler(args.as_ref(), result.as_mut(), &mut ctx);
                answer_follows = follows(&outcome, &ctx.site);
                if let crate::context::EndingSlot::Noted(ending) = ctx.site.ending {
                    ending_start = self.start_ending(
                        (command, decl, track),
                        ending,
                        &outcome,
                        ctx.site.source.as_deref_mut(),
                        wait_ms,
                    );
                }
                outcome
            }
            _ => Err(built(
                codes::INTERNAL,
                format!(
                    "{} is immediate but of a class that needs a boundary",
                    decl.name
                ),
            )),
        };
        envelope.warnings = warnings;
        if crate::boundary::is_files_in_job(&outcome) {
            envelope.args = Some(args);
            envelope.spawned = spawned;
            // A job started at the gate: it enters the record of its source at its start.
            self.start_recorded(envelope, decl, source, Self::continue_as_job);
            return;
        }
        envelope.result = Some(result);
        match ending_start {
            Some(crate::jobs::EndingStart::Answered(outcome, result)) => {
                envelope.result = result;
                finish(envelope, outcome);
            }
            Some(crate::jobs::EndingStart::Waits) => {
                envelope.status = Status::Pending;
                envelope.answer_follows = true;
            }
            Some(crate::jobs::EndingStart::Pending(reader)) => {
                envelope.status = Status::Pending;
                envelope.after_pending = Some(reader);
            }
            None => {
                finish(envelope, outcome);
                envelope.answer_follows = answer_follows;
            }
        }
    }

    /// What the gate does with the end `ending` a handler of the command `command` noted, its
    /// handler having answered `outcome`: `pending`, the end waited for (`wait_for_ending`);
    /// any other answer, the module told at once that nothing waits (`None`).
    fn start_ending(
        &self,
        (command, decl, track): (
            Option<crate::decl::CommandId>,
            &'static CommandDecl,
            TrackId,
        ),
        ending: crate::decl::Ending,
        outcome: &Result<Applied, CommandError>,
        source: Option<&mut CallSource>,
        wait_ms: u32,
    ) -> Option<crate::jobs::EndingStart> {
        if let (Ok(Applied::Pending), Some(command)) = (outcome, command) {
            return Some(self.wait_for_ending((command, decl, track), ending, source, wait_ms));
        }
        if let Some(ending_decl) = decl.ending {
            ending_decl.answer.ended(self, &ending);
        }
        None
    }
}

impl Registry {
    /// Starts the job of `envelope` by `launch` and writes its start in the ring of `source`
    /// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.8.3): the date read before the launch, the
    /// start written after it (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md §3.8.3), the one order for every start at the gate.
    pub(crate) fn start_recorded(
        &self,
        envelope: &mut Envelope,
        decl: &'static CommandDecl,
        mut source: Option<&mut CallSource>,
        launch: fn(&Self, &mut Envelope, &'static CommandDecl),
    ) {
        let date = source
            .as_deref_mut()
            .and_then(|source| self.start_date(envelope, decl, source));
        launch(self, envelope, decl);
        if let (Some(date), Some(source)) = (date, source) {
            note_start(date, envelope, source);
        }
    }

    /// The date of a job about to start at the gate for `source` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
    /// §3.8.3), its ring of starts following `session.starts_capacity`:
    /// read before the job is launched, so that its end, applied at a boundary however soon,
    /// never ranks before its start. Nothing for a dry run, which writes nothing, nor for a
    /// source that keeps no start.
    fn start_date(
        &self,
        envelope: &Envelope,
        decl: &'static CommandDecl,
        source: &mut CallSource,
    ) -> Option<crate::record::JobStart> {
        // A job started at the gate is the call of a command found by its name: never none.
        debug_assert!(
            envelope.command.is_some(),
            "a job started at the gate names its command"
        );
        let command = envelope.command?;
        if envelope.dry_run {
            return None;
        }
        source.starts.follow(self.starts_capacity());
        if !source.starts.keeps() {
            return None;
        }
        // A global command applies on the main track: its start is dated there.
        let track = if decl.scope == Scope::Global {
            TrackId::MAIN
        } else {
            envelope.track
        };
        let mut start = crate::record::JobStart {
            seq: envelope.invocation.seq,
            command: command.0,
            track: track.to_raw(),
            origin: envelope.origin.byte(),
            args_len: envelope.args_ref.len,
            args_at: envelope.args_ref.at,
            ..crate::record::JobStart::default()
        };
        self.date_start(track, &mut start);
        Some(start)
    }
}

/// Writes the start `date` of the job of `envelope` in the ring of `source`, once the job has
/// started: a copy of nine words. Nothing for a job refused (`busy`, no runner): nothing left.
fn note_start(mut date: crate::record::JobStart, envelope: &Envelope, source: &mut CallSource) {
    if let Some(job) = envelope.job {
        date.job = job.raw().to_word();
        source.starts.note(date);
    }
}

/// Whether `decl` is the declaration the jobs of the commands a provider inscribed run under
/// (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md, §3.14.1): never without the option `federation`.
pub(crate) fn is_federation_carrier(decl: &CommandDecl) -> bool {
    #[cfg(feature = "federation")]
    {
        crate::federation::is_carrier(decl)
    }
    #[cfg(not(feature = "federation"))]
    {
        let _ = decl;
        false
    }
}

/// Whether a call of `decl` may start a job, as its declaration says: a prepared command, whose
/// job runs in a dry run too, as the job of a command a provider inscribed; or, but in a dry
/// run, a command of the phase of jobs or of a class that runs as one.
fn may_start_a_job(decl: &'static CommandDecl, dry_run: bool) -> bool {
    decl.prepare.is_some()
        || (dry_run && is_federation_carrier(decl))
        || (!dry_run
            && (decl.phase == Phase::Background
                || matches!(decl.entry, Entry::Persist(_) | Entry::Background { .. })))
}

/// Marks an envelope from the outcome of its handler.
pub(crate) fn finish(envelope: &mut Envelope, outcome: Result<Applied, CommandError>) {
    match outcome {
        Ok(Applied::Done) => envelope.status = Status::Done,
        Ok(Applied::Unchanged) => envelope.status = Status::Unchanged,
        Ok(Applied::Pending) => envelope.status = Status::Pending,
        Ok(Applied::ReadLater(reader)) => {
            envelope.status = Status::Pending;
            envelope.after_pending = Some(reader);
        }
        Err(error) => envelope.fail(error),
    }
}

/// The scopes of the command `name`, of class `effect`, which needs the scope `admin` when
/// `admin` says so, for `grants`: whether it waits for a person. `scopes`: whether its class is
/// checked here. The one rule, for a command of the host and for a command a provider
/// inscribed, whose class and `admin` come from its entry of the catalogue.
fn admit_named(
    name: &str,
    effect: crate::decl::Effect,
    admin: bool,
    grants: Grants,
    scopes: bool,
) -> Result<bool, CommandError> {
    let confirm = scopes && grants.confirms(effect);
    if scopes && !grants.grants(effect) && !confirm {
        return Err(permission_denied(name, effect.as_str()));
    }
    if admin && !grants.admin() {
        return Err(permission_denied(name, "admin"));
    }
    Ok(confirm)
}

/// Gives back to the reserve of `source` an envelope the gate did not use (a call answered by
/// its key of request): kept with its boxes when the source keeps envelopes, let go otherwise.
fn give_back_unused(source: &mut CallSource, envelope: Box<Envelope>) {
    if source.keeps_envelopes() {
        source.give_back(envelope);
    }
}

#[cfg(test)]
std::thread_local! {
    /// The walks of typed arguments against their bounds on this thread, for the tests that
    /// prove a type without bounds is not walked.
    pub(crate) static ARGS_WALKS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    /// The copies of typed arguments on this thread, for the tests that prove a call answered
    /// by its key copies nothing.
    pub(crate) static ARGS_COPIES: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

/// The refusal of typed arguments of another type than those of `decl`.
fn not_of_its_type(decl: &'static CommandDecl) -> CommandError {
    built(
        codes::INVALID_ARGUMENTS,
        format!("the arguments are not of the type of {}", decl.name),
    )
}

/// Typed arguments `value` of `decl`, checked in place (§3.5.1, step 4): of its type, and
/// against their bounds, as arguments read from JSON are; a value out of its range, or a float
/// that is not finite, is refused with the path of its field and what the field admits, as
/// the reader gives it for JSON. The check allocates nothing, and is skipped for a type that
/// bears no bound (`bounded`, read at the freeze).
fn checked_args<'v>(
    decl: &'static CommandDecl,
    bounded: bool,
    value: &'v dyn Reflect,
) -> Result<&'v dyn Reflect, CommandError> {
    if !decl.args.same_type(value.type_desc()) {
        return Err(not_of_its_type(decl));
    }
    // A type that bears no bound anywhere (read once, at the freeze) is not walked.
    if bounded {
        #[cfg(test)]
        ARGS_WALKS.with(|walks| walks.set(walks.get() + 1));
        if let Err(read) = t3dd_reflect::check_fields_bounds(value) {
            return Err(invalid(refused_text(decl, &read, &read), Some(read.path)));
        }
    }
    Ok(value)
}

/// Typed arguments `value` of `decl`, checked already (`checked_args`), copied into the box of
/// arguments `envelope` keeps, or into a new box when it keeps none (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md,
/// §3.5.1): a copy that takes again the room of the box, a text growing only
/// past its longest value seen.
fn copied_args(
    decl: &'static CommandDecl,
    envelope: &mut Envelope,
    value: &dyn Reflect,
) -> Result<Box<dyn Reflect>, CommandError> {
    #[cfg(test)]
    ARGS_COPIES.with(|copies| copies.set(copies.get() + 1));
    // A kept box that takes no copy stays kept: a new box is tried, which replaces it when the
    // envelope comes back.
    if let Some(boxes) = envelope.kept.as_deref_mut()
        && boxes
            .args
            .as_deref_mut()
            .is_some_and(|spare| t3dd_reflect::copy_value(spare, value).is_ok())
        && let Some(spare) = boxes.args.take()
    {
        return Ok(spare);
    }
    let mut copy = (decl.args.default_value.ok_or_else(internal)?)();
    t3dd_reflect::copy_value(copy.as_mut(), value).map_err(|_| not_of_its_type(decl))?;
    Ok(copy)
}

/// The box of the result of a call of `decl`, at its default: the box `envelope` keeps, set
/// back by a copy of the default it keeps, made once (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md, §3.5.1); a new box when it keeps none, or one of another type (the plan of a dry run).
fn result_box(
    decl: &'static CommandDecl,
    envelope: &mut Envelope,
) -> Result<Box<dyn Reflect>, CommandError> {
    let make = decl.result.default_value.ok_or_else(internal)?;
    if let Some(boxes) = envelope.kept.as_deref_mut() {
        let default = boxes.result_default.get_or_insert_with(make);
        if let Some(mut result) = boxes.result.take()
            && t3dd_reflect::copy_value(result.as_mut(), default.as_ref()).is_ok()
        {
            return Ok(result);
        }
    }
    Ok(make())
}

/// Reads the arguments of `decl` from JSON, in one pass, bounds checked as they are read; each
/// place of a value whose type the call names taken as its text, unbounded: the bound
/// `command.value_max_bytes` is the gate's (`Registry::read_call_args`).
pub(crate) fn read_args(
    decl: &'static CommandDecl,
    text: &str,
) -> Result<Box<dyn Reflect>, CommandError> {
    // Places out of reach are refused when the set is registered.
    let places = ValueSlots::of(decl.args).unwrap_or_default();
    read_placed_args(decl, &places, text, None)
}

/// Reads the arguments of `decl`, whose places are `places`, from JSON: each place turned into
/// its text first, at most `max_bytes` long when given.
fn read_placed_args(
    decl: &'static CommandDecl,
    places: &ValueSlots,
    text: &str,
    max_bytes: Option<u64>,
) -> Result<Box<dyn Reflect>, CommandError> {
    match places.as_texts(text, max_bytes)? {
        Some(text) => read_reflected_args(decl, &text),
        None => read_reflected_args(decl, text),
    }
}

impl Registry {
    /// Reads the arguments of the command `id` at the gate: a command without a place reads
    /// them as they are, after a look at its empty list of places; one with places takes each
    /// as its text, bounded by `command.value_max_bytes` (one atomic read).
    pub(crate) fn read_call_args(
        &self,
        id: CommandId,
        decl: &'static CommandDecl,
        text: &str,
    ) -> Result<Box<dyn Reflect>, CommandError> {
        let places = &self.commands[id.index()].places;
        if places.is_empty() {
            return read_reflected_args(decl, text);
        }
        let most = self.live.value_max_bytes.load(Ordering::Relaxed);
        read_placed_args(decl, places, text, Some(most))
    }

    /// Reads the arguments of `decl` off the gate (a step of a batch, a line of a script, a
    /// checkpoint), with the places its registration computed: a command without a place pays
    /// a look at its empty list; places are unbounded there. A declaration the host did not
    /// register has its places found again.
    pub(crate) fn read_registered_args(
        &self,
        decl: &'static CommandDecl,
        text: &str,
    ) -> Result<Box<dyn Reflect>, CommandError> {
        match self
            .find(decl.name)
            .and_then(|id| self.commands.get(id.index()))
            .filter(|command| core::ptr::eq(command.decl, decl))
        {
            Some(command) => read_placed_args(decl, &command.places, text, None),
            None => read_args(decl, text),
        }
    }

    /// The tracks a call of the command `id` needs the worlds of, at its acceptance: each open
    /// (else `not_found`, as an unknown track), and two distinct ones (else
    /// `invalid_arguments`). Nothing is kept: node S2 reads them again when it serves the call.
    fn check_lent_tracks(&self, id: CommandId, args: &dyn Reflect) -> Result<(), CommandError> {
        let tracks = self.open_lent_tracks(&self.commands[id.index()], args)?;
        for (rank, track) in tracks.iter().enumerate() {
            let Some(track) = *track else {
                break;
            };
            if tracks[..rank].contains(&Some(track)) {
                return Err(invalid(
                    format!(
                        "the call needs the worlds of two distinct tracks; both name track {}",
                        track.to_raw()
                    ),
                    None,
                ));
            }
        }
        Ok(())
    }

    /// The tracks the arguments `args` of `command` name in its `lends_tracks`, each open (else
    /// `not_found`, as an unknown track): read at the gate and again at node S2.
    pub(crate) fn open_lent_tracks(
        &self,
        command: &crate::registry::Command,
        args: &dyn Reflect,
    ) -> Result<[Option<TrackId>; crate::decl::LENT_TRACKS_MOST], CommandError> {
        let tracks = command.lent_tracks(args)?;
        match tracks
            .iter()
            .flatten()
            .find(|track| self.track_open(**track).is_none())
        {
            Some(closed) => Err(unknown_track(*closed)),
            None => Ok(tracks),
        }
    }
}

/// Reads arguments already in the form of their reflection.
pub(crate) fn read_reflected_args(
    decl: &'static CommandDecl,
    text: &str,
) -> Result<Box<dyn Reflect>, CommandError> {
    let mut target = (decl.args.default_value.ok_or_else(internal)?)();
    let text = if text.trim().is_empty() { "{}" } else { text };
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let outcome = {
        let mut seed =
            ReflectSeed::new(target.as_mut(), UnknownFields::Refuse, NameRule::LookupOnly);
        let read = (&mut seed).deserialize(&mut deserializer);
        (read, seed.error, seed.key)
    };
    match outcome {
        (Ok(()), _, _) => {
            deserializer
                .end()
                .map_err(|error| invalid(format!("{error}"), None))?;
            Ok(target)
        }
        (Err(error), Some(read), key) => {
            let mut text = refused_text(decl, &read, &error);
            if !key.is_empty() {
                let _ = write!(text, " (key `{key}`)");
            }
            Err(invalid(text, Some(read.path)))
        }
        (Err(error), None, _) => Err(invalid(error.to_string(), None)),
    }
}

/// The text of arguments of `decl` refused by `read`, its fields named; `fallback` when they
/// cannot be: the same words for arguments read from JSON and given typed.
fn refused_text(
    decl: &'static CommandDecl,
    read: &t3dd_reflect::ReadError,
    fallback: &dyn core::fmt::Display,
) -> String {
    let mut text = String::new();
    if read.write_with_names(decl.args, &mut text).is_err() {
        text = fallback.to_string();
    }
    text
}

pub(crate) fn invalid(text: String, field: Option<t3dd_base::FieldPath>) -> CommandError {
    let error = CommandError::built(
        codes::INVALID_ARGUMENTS,
        &INVALID_ARGUMENTS,
        text,
        Vec::new(),
    );
    match field {
        Some(field) => error.at_field(field),
        None => error,
    }
}

/// `permission_denied`, naming the scope missing.
fn permission_denied(name: &str, scope: &str) -> CommandError {
    built(
        codes::PERMISSION_DENIED,
        format!("this session is not granted the scope {scope} that {name} needs"),
    )
}

/// Why the gate refuses a command by the state of its module or by the capabilities in force,
/// read without building the error (`Registry::refusal_of`): what `command.list` filters on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Refusal {
    /// The module, off.
    ModuleOff(&'static str),
    /// The module, asked on, starts.
    ModuleStarting(&'static str),
    /// The module, asked on, waits blocked, missing what is named when the name is known.
    ModuleBlocked(&'static str, Option<&'static str>),
    /// The capabilities the host lacks.
    Lacks(crate::decl::Capabilities),
}

impl Registry {
    /// Why the gate refuses `decl`, of the command `id`, now: by the state of its module — off,
    /// starting, blocked; a command allowed off goes on to the capabilities; one that answers
    /// the block itself, its module blocked, goes, its capability given by no module while
    /// blocked —, then by the capabilities in force it requires. The one rule the gate and
    /// `command.list` read; one or two atomic loads, nothing built.
    pub(crate) fn refusal_of(
        &self,
        id: crate::decl::CommandId,
        decl: &CommandDecl,
    ) -> Option<Refusal> {
        // The capabilities its own module gives, for a command allowed while the module is not
        // on: the module answers for its state, never the gate for what it would give.
        let mut own = crate::decl::Capabilities::NONE;
        if let Some(state) = self.module_state(id) {
            let module = state.name;
            match (state.standing(), decl.when_module_off) {
                (Standing::On, _) => {}
                (_, WhenModuleOff::Allow) => own = state.gives(),
                (Standing::Blocked(_), WhenModuleOff::AnswersBlocked) => return None,
                (Standing::Blocked(missing), WhenModuleOff::Refuse) => {
                    return Some(Refusal::ModuleBlocked(module, missing));
                }
                (Standing::Starting, _) => return Some(Refusal::ModuleStarting(module)),
                (Standing::Off, _) => return Some(Refusal::ModuleOff(module)),
            }
        }
        // The capabilities in force are read for a command that requires one, and for no
        // other: one atomic read then.
        if decl.requires.is_empty() {
            return None;
        }
        let missing = decl.requires.without(self.capabilities().with(own));
        (!missing.is_empty()).then_some(Refusal::Lacks(missing))
    }
}

impl Refusal {
    /// The error the gate answers `decl` with: built only for a call refused, or a line of
    /// `command.list` that says why.
    pub(crate) fn error(self, decl: &CommandDecl) -> CommandError {
        match self {
            Self::ModuleBlocked(module, missing) => {
                let missing = missing.unwrap_or("what it misses, whose name was not kept");
                CommandError::built(
                    codes::MODULE_BLOCKED,
                    &MODULE_BLOCKED,
                    format!(
                        "the module {module} is asked on and waits, blocked: it misses {missing}; module.status says what each module misses, the journal why"
                    ),
                    vec![
                        ("module", BuiltDetail::Text(module.to_owned())),
                        ("missing", BuiltDetail::Text(missing.to_owned())),
                    ],
                )
            }
            Self::ModuleStarting(module) => CommandError::built(
                codes::MODULE_STARTING,
                &MODULE_STARTING,
                format!(
                    "the module {module} is asked on and starts: its state is not there yet; call again once module.started says it"
                ),
                vec![("module", BuiltDetail::Text(module.to_owned()))],
            )
            .worth_retrying(),
            Self::ModuleOff(module) => CommandError::built(
                codes::MODULE_OFF,
                &MODULE_OFF,
                format!(
                    "the module {module} is off; module.enable {{\"name\":\"{module}\"}} switches it on"
                ),
                vec![("module", BuiltDetail::Text(module.to_owned()))],
            ),
            Self::Lacks(missing) => {
                let names: Vec<&str> = missing.words().collect();
                built(
                    codes::UNSUPPORTED_IN_MODE,
                    format!(
                        "this host lacks {}; relaunch it with them to call {}",
                        names.join(", "),
                        decl.name
                    ),
                )
            }
        }
    }
}

/// The template of `module.starting` at the gate.
static MODULE_STARTING: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("call again once the module is started"),
    Some("module.status"),
);

/// The template of `module.blocked` at the gate.
static MODULE_BLOCKED: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("it starts by itself once what it misses comes"),
    Some("module.status"),
);

/// The template of `module_off`.
static MODULE_OFF: MessageTemplate = MessageTemplate::checked(
    "{what}",
    &["what"],
    Some("switch the module on"),
    Some("module.enable"),
);

/// A defect of the engine.
pub(crate) fn internal() -> CommandError {
    CommandError::new(
        codes::INTERNAL,
        t3dd_base::message!("a defect of the engine"),
    )
}

/// A track that does not exist.
pub(crate) fn unknown_track(track: TrackId) -> CommandError {
    CommandError::new(
        codes::NOT_FOUND,
        t3dd_base::message!("no track {track} is open", track = u32::from(track.to_raw()); hint_command = "frame.track.list"),
    )
}

/// A call still in the queue of a track when its table closed: never played
/// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2).
pub(crate) fn track_closed(track: TrackId) -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        t3dd_base::message!("track {track} closed before the call was played", track = u32::from(track.to_raw()); hint_command = "frame.track.list"),
    )
}

/// A date on a base nobody registered.
fn no_time_base() -> CommandError {
    CommandError::new(
        codes::NO_TIME_BASE,
        t3dd_base::message!("no time base of that name is registered"; hint_command = "command.time_base.list"),
    )
}

/// The instant of a stored date, as a rational time.
pub(crate) fn instant(target: &StampTarget) -> RationalTime {
    RationalTime::new(target.value, target.rate)
}
