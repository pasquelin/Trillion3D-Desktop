//! The wire `t3dd.link.v1` (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md §3.1, §3.9.4, §9.4): the one language
//! between a host and a tool, whatever the transport.
//!
//! A message is a prefix of 4 bytes, its length in the order of the network, then that many
//! bytes: a header, one line of JSON, and, after a line break, a body when the message has one
//! (the arguments of a call as JSON, the envelope `t3dd.result.v1` of an answer). The body is
//! never parsed by the wire: the arguments go to the gate as they came, the envelope is written
//! straight after its header. Every message is refused by its code when it cannot be read:
//! nothing here panics, whatever the bytes.
//!
//! | Header | Way | Body |
//! |--------|-----|------|
//! | `{"kind":"hello","wire":"t3dd.link.v1","token":"…","client":"…","terminal":false,"resume":7,"session":"…","scopes":{"grants":["…"],"confirm":["…"]}}` | to the host | — |
//! | `{"kind":"welcome","wire":"t3dd.link.v1","source":7,"resumed":false,"generation":1,"confirm_ms":60000}` | to the tool | — |
//! | `{"kind":"call","id":1,"name":"…","track":0,"dry_run":false,"wait_ms":0,"request_key":"…","client":"…","session":"…"}` | to the host | the arguments |
//! | `{"kind":"answer","id":1}` | to the tool | the envelope |
//! | `{"kind":"refused","id":1,"code":"…","message":"…"}` | to the tool | — |
//!
//! `resume`, `session`, `scopes`, `confirm_ms`, `track`, `dry_run`, `wait_ms`, `request_key`, the
//! `client` of a call and the `id` of a refusal are optional. `session` is the secret that names
//! one client over its connections; a call says its own when its connection carries the calls of
//! several clients; `scopes` those it asks to be held to, `confirm_ms` how long a
//! call may wait for the person in front of the host.

use serde_json::{Map, Value};

use t3dd_command::{ClientSession, Grants};

use crate::client::ClientCall;

/// Fixed (format): the identifier of the wire.
pub const WIRE: &str = "t3dd.link.v1";

/// Fixed (format): the bytes of the prefix of the length of a message (§9.4).
pub const LENGTH_PREFIX_BYTES: usize = 4;

/// Fixed (format): what ends the header of a message that has a body.
const HEADER_END: u8 = b'\n';

/// Fixed (format): the header of an answer before its number, as JSON writes the keys `kind`
/// then `id`: written straight, so that an answer costs no allocation.
const ANSWER_HEADER_OPEN: &[u8] = br#"{"kind":"answer","id":"#;

/// Fixed (format): what closes an object of JSON.
const OBJECT_CLOSE: u8 = b'}';

/// Fixed (format): the header of a call before its number, written straight like the one of an
/// answer, so that a call costs one allocation, its own room.
const CALL_HEADER_OPEN: &[u8] = br#"{"kind":"call","id":"#;
/// Fixed (format): the key of the name of a call, before its text.
const CALL_NAME: &[u8] = br#","name":"#;
/// Fixed (format): the key of the track of a call, before its number.
const CALL_TRACK: &[u8] = br#","track":"#;
/// Fixed (format): a call that is a dry run.
const CALL_DRY_RUN: &[u8] = br#","dry_run":true"#;
/// Fixed (format): the key of the wait of a call, before its number.
const CALL_WAIT: &[u8] = br#","wait_ms":"#;
/// Fixed (format): the key of the key of request of a call, before its text.
const CALL_KEY: &[u8] = br#","request_key":"#;
/// Fixed (format): the key of the name of the program a call comes from, before its text.
const CALL_CLIENT: &[u8] = br#","client":"#;
/// Fixed (format): the key of the secret of the client a call comes from, before its text.
const CALL_SESSION: &[u8] = br#","session":"#;
/// Fixed (format): the numbers a header of a call holds at most: its id, its track, its wait.
const CALL_NUMBERS: usize = 3;
/// Fixed (format): the texts a header of a call holds at most: its name, its key of request,
/// the name of its program, the secret of its client.
const CALL_TEXTS: usize = 4;
/// Fixed (format): the two quotes around a text of JSON.
const TEXT_QUOTES: usize = 2;
/// Fixed (format): the room of a header of a call but its texts: its prefix, its keys, its
/// numbers at their widest (a `u64` as JSON writes it), the quotes of its texts, what closes it
/// and the line break before its arguments.
const CALL_HEADER_ROOM: usize = LENGTH_PREFIX_BYTES
    + CALL_HEADER_OPEN.len()
    + CALL_NAME.len()
    + CALL_TRACK.len()
    + CALL_DRY_RUN.len()
    + CALL_WAIT.len()
    + CALL_KEY.len()
    + CALL_CLIENT.len()
    + CALL_SESSION.len()
    + CALL_NUMBERS * (u64::MAX.ilog10() as usize + 1)
    + CALL_TEXTS * TEXT_QUOTES
    + size_of::<u8>()
    + size_of::<u8>();

/// What a message is, by the key `kind` of its header.
mod kind {
    /// Fixed (format): a client greets the host.
    pub const HELLO: &str = "hello";
    /// Fixed (format): the host takes the client.
    pub const WELCOME: &str = "welcome";
    /// Fixed (format): a client calls a command; `CALL_HEADER_OPEN` writes it too.
    pub const CALL: &str = "call";
    /// Fixed (format): a client gives up a call that may still wait for a person.
    pub const GIVE_UP: &str = "give_up";
    /// Fixed (format): the host answers a call; `ANSWER_HEADER_OPEN` writes it too.
    pub const ANSWER: &str = "answer";
    /// Fixed (format): the host refuses a message.
    pub const REFUSED: &str = "refused";
    /// Fixed (format): the host shows a person a request, while a call waits for her.
    pub const ON_SCREEN: &str = "on_screen";
}

/// Fixed (format): the key of a greeting whose client reads [`ToClient::OnScreen`].
const HEARS_ON_SCREEN: &str = "hears_on_screen";

/// Why a message cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireFault {
    /// Its length passes the most admitted.
    TooLarge {
        /// Its length.
        bytes: u64,
    },
    /// Its header is not one line of JSON holding an object.
    NotAnObject,
    /// A key is missing, or its value is not of its type.
    BadField(&'static str),
    /// Its kind is not one this side reads.
    UnknownKind,
    /// Its body is not text.
    BodyNotText,
}

impl WireFault {
    /// What is wrong, for a refusal.
    pub fn why(self) -> &'static str {
        match self {
            Self::TooLarge { .. } => t3dd_base::joined_text!(
                "the message is longer than ",
                crate::settings::LinkSettings::MAX_MESSAGE_BYTES_NAME
            ),
            Self::NotAnObject => "the header is not one line of JSON holding an object",
            Self::BadField(field) => field,
            Self::UnknownKind => "the kind of the message is not one of the wire t3dd.link.v1",
            Self::BodyNotText => "the body is not text (UTF-8)",
        }
    }
}

impl std::fmt::Display for WireFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.why())
    }
}

impl std::error::Error for WireFault {}

/// The span of a whole message at the start of `bytes`: `None` while it is not whole yet.
/// `Some(Err)` when its prefix announces more than `most` bytes, before they are read.
pub fn whole_message(
    bytes: &[u8],
    most: u64,
) -> Option<Result<core::ops::Range<usize>, WireFault>> {
    let prefix: [u8; LENGTH_PREFIX_BYTES] = bytes.get(..LENGTH_PREFIX_BYTES)?.try_into().ok()?;
    let length = u32::from_be_bytes(prefix);
    if u64::from(length) > most {
        return Some(Err(WireFault::TooLarge {
            bytes: u64::from(length),
        }));
    }
    let end = LENGTH_PREFIX_BYTES.checked_add(usize::try_from(length).ok()?)?;
    (bytes.len() >= end).then_some(Ok(LENGTH_PREFIX_BYTES..end))
}

/// The header and the body of a message, its prefix removed.
fn split(message: &[u8]) -> (&[u8], &[u8]) {
    match message.iter().position(|byte| *byte == HEADER_END) {
        Some(at) => (&message[..at], &message[at + 1..]),
        None => (message, &[]),
    }
}

/// The header of `message` as an object of JSON, and its body.
fn header(message: &[u8]) -> Result<(Map<String, Value>, &[u8]), WireFault> {
    let (header, body) = split(message);
    match serde_json::from_slice::<Value>(header) {
        Ok(Value::Object(map)) => Ok((map, body)),
        _ => Err(WireFault::NotAnObject),
    }
}

/// The text of `key`, when it is one.
fn text<'m>(map: &'m Map<String, Value>, key: &'static str) -> Result<&'m str, WireFault> {
    map.get(key)
        .and_then(Value::as_str)
        .ok_or(WireFault::BadField(key))
}

/// The optional text of `key`.
fn optional_text(map: &Map<String, Value>, key: &'static str) -> Result<Option<String>, WireFault> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(WireFault::BadField(key)),
    }
}

/// The optional whole number of `key`, within `T`.
fn optional_number<T: TryFrom<u64>>(
    map: &Map<String, Value>,
    key: &'static str,
) -> Result<Option<T>, WireFault> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .and_then(|number| T::try_from(number).ok())
            .map(Some)
            .ok_or(WireFault::BadField(key)),
    }
}

/// The whole number of `key`, within `T`.
fn number<T: TryFrom<u64>>(map: &Map<String, Value>, key: &'static str) -> Result<T, WireFault> {
    optional_number(map, key)?.ok_or(WireFault::BadField(key))
}

/// The optional truth of `key`; absent, false.
fn flag(map: &Map<String, Value>, key: &'static str) -> Result<bool, WireFault> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(_) => Err(WireFault::BadField(key)),
    }
}

/// The scopes a greeting asks, `{"grants": […], "confirm": […]}`; absent, none asked.
fn scopes(map: &Map<String, Value>) -> Result<Option<Grants>, WireFault> {
    let fault = WireFault::BadField("scopes");
    let asked = match map.get("scopes") {
        None | Some(Value::Null) => return Ok(None),
        Some(asked) => asked,
    };
    let words = |key: &str| -> Option<Vec<&str>> {
        asked
            .get(key)?
            .as_array()?
            .iter()
            .map(Value::as_str)
            .collect()
    };
    match (words("grants"), words("confirm")) {
        (Some(granted), Some(confirmed)) => Grants::from_words(granted, confirmed)
            .map(Some)
            .ok_or(fault),
        _ => Err(fault),
    }
}

/// What a client greets the host with. Its `Debug` says nothing of the token.
#[derive(Clone, PartialEq, Eq)]
pub struct Hello {
    /// The wire the client speaks.
    pub wire: String,
    /// The text of the token it read.
    pub token: String,
    /// The name it gives: written in the journal, never taken as an identity.
    pub client: String,
    /// Whether its input and output are a terminal: a person at the keyboard, presumed.
    pub terminal: bool,
    /// The number of a source it held before a cut, to take its keys of request back.
    pub resume: Option<u32>,
    /// What tells the client from another, the same on each of its connections: a secret it drew.
    pub session: Option<String>,
    /// The scopes it asks to be held to, never wider than those the host gives.
    pub scopes: Option<Grants>,
    /// Whether it reads [`ToClient::OnScreen`]: a client that does not say so is never sent one.
    pub hears_on_screen: bool,
}

impl std::fmt::Debug for Hello {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hello")
            .field("wire", &self.wire)
            .field("token", &"…")
            .field("client", &self.client)
            .field("terminal", &self.terminal)
            .field("resume", &self.resume)
            .field("session", &self.session.as_ref().map(|_| "…"))
            .field("scopes", &self.scopes)
            .field("hears_on_screen", &self.hears_on_screen)
            .finish()
    }
}

/// A call, as its header gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallHeader {
    /// The number the client gave the call: its answer carries it.
    pub id: u64,
    /// The name of the command.
    pub name: String,
    /// The track; the main track when absent.
    pub track: Option<u16>,
    /// Whether it is a dry run.
    pub dry_run: bool,
    /// How long the caller waits for a job, in milliseconds.
    pub wait_ms: u32,
    /// The key of request.
    pub request_key: Option<String>,
    /// The name of the program the call comes from, for the person asked to confirm it; never an
    /// identity.
    pub client: Option<String>,
    /// What tells the client the call comes from; that of the greeting when absent.
    pub session: Option<ClientSession>,
}

/// A message a host reads.
#[derive(Debug, PartialEq, Eq)]
pub enum ToHost<'m> {
    /// A greeting.
    Hello(Hello),
    /// A call and its arguments.
    Call(CallHeader, &'m str),
    /// The call of this number is given up: what it still asks a person is taken away from her, and
    /// it is answered `command.cancelled`; one she accepted already goes on to its answer.
    GiveUp(u64),
}

/// A message a host reads, from the bytes of `message`, its prefix removed. The id of a call
/// whose header names one is given with a fault, so that its refusal reaches its caller.
pub fn read_to_host(message: &[u8]) -> Result<ToHost<'_>, (WireFault, Option<u64>)> {
    let (map, body) = header(message).map_err(|fault| (fault, None))?;
    let id = map.get("id").and_then(Value::as_u64);
    let fault = |fault| (fault, id);
    match text(&map, "kind").map_err(fault)? {
        kind::HELLO => Ok(ToHost::Hello(Hello {
            wire: text(&map, "wire").map_err(fault)?.to_owned(),
            token: text(&map, "token").map_err(fault)?.to_owned(),
            client: optional_text(&map, "client")
                .map_err(fault)?
                .unwrap_or_default(),
            terminal: flag(&map, "terminal").map_err(fault)?,
            resume: optional_number(&map, "resume").map_err(fault)?,
            session: optional_text(&map, "session").map_err(fault)?,
            scopes: scopes(&map).map_err(fault)?,
            hears_on_screen: flag(&map, HEARS_ON_SCREEN).map_err(fault)?,
        })),
        kind::CALL => {
            let call = CallHeader {
                id: id.ok_or(WireFault::BadField("id")).map_err(fault)?,
                name: text(&map, "name").map_err(fault)?.to_owned(),
                track: optional_number(&map, "track").map_err(fault)?,
                dry_run: flag(&map, "dry_run").map_err(fault)?,
                wait_ms: optional_number(&map, "wait_ms")
                    .map_err(fault)?
                    .unwrap_or_default(),
                request_key: optional_text(&map, "request_key").map_err(fault)?,
                client: optional_text(&map, "client").map_err(fault)?,
                session: optional_text(&map, "session")
                    .map_err(fault)?
                    .map(|key| ClientSession { key: key.into() }),
            };
            let args =
                core::str::from_utf8(body).map_err(|_| (WireFault::BodyNotText, Some(call.id)))?;
            Ok(ToHost::Call(call, args))
        }
        kind::GIVE_UP => id
            .map(ToHost::GiveUp)
            .ok_or((WireFault::BadField("id"), None)),
        _ => Err((WireFault::UnknownKind, id)),
    }
}

/// What a host said to a client.
#[derive(Debug, PartialEq, Eq)]
pub enum ToClient<'m> {
    /// The host took the client.
    Welcome {
        /// The number of the source of the connection.
        source: u32,
        /// Whether it is a source held before a cut.
        resumed: bool,
        /// The generation of the catalogue of the host.
        generation: u64,
        /// How long a call may wait for the person in front of the host, in milliseconds, when the
        /// host holds the client to the scopes it asked and shows a person its confirmations.
        confirm_ms: Option<u32>,
    },
    /// The answer to the call `id`: the envelope `t3dd.result.v1`.
    Answer {
        /// The number of the call.
        id: u64,
        /// The envelope, as JSON.
        envelope: &'m [u8],
    },
    /// A refusal, of the call `id` when it names one.
    Refused {
        /// The call refused, when the refusal names one.
        id: Option<u64>,
        /// The stable code.
        code: String,
        /// The message.
        message: String,
    },
    /// A person has a request in front of her while the call `id` waits for her: its answer may take
    /// as long as she may ([`ToClient::Welcome`]).
    OnScreen {
        /// The number of the call.
        id: u64,
    },
}

/// A message a client reads, from the bytes of `message`, its prefix removed.
pub fn read_to_client(message: &[u8]) -> Result<ToClient<'_>, WireFault> {
    let (map, body) = header(message)?;
    match text(&map, "kind")? {
        kind::WELCOME => {
            if text(&map, "wire")? != WIRE {
                return Err(WireFault::BadField("wire"));
            }
            Ok(ToClient::Welcome {
                source: number(&map, "source")?,
                resumed: flag(&map, "resumed")?,
                generation: number(&map, "generation")?,
                confirm_ms: optional_number(&map, "confirm_ms")?,
            })
        }
        kind::ANSWER => Ok(ToClient::Answer {
            id: number(&map, "id")?,
            envelope: body,
        }),
        kind::REFUSED => Ok(ToClient::Refused {
            id: optional_number(&map, "id")?,
            code: text(&map, "code")?.to_owned(),
            message: text(&map, "message")?.to_owned(),
        }),
        kind::ON_SCREEN => Ok(ToClient::OnScreen {
            id: number(&map, "id")?,
        }),
        _ => Err(WireFault::UnknownKind),
    }
}

/// A message being written at the end of `out`: its prefix is set when it ends.
pub struct MessageWriter<'o> {
    out: &'o mut Vec<u8>,
    start: usize,
    /// The bytes of the prefix, of the header and of its line break once written.
    head: usize,
    /// Whether the line break of the header is written.
    body_open: bool,
}

impl<'o> MessageWriter<'o> {
    /// Starts a message at the end of `out` with `header`, one line of JSON.
    fn start(out: &'o mut Vec<u8>, header: &Value) -> Self {
        Self::open(out, |out| {
            // Writing a value of JSON into a vector cannot fail.
            let _written = serde_json::to_writer(out, header);
        })
    }

    /// Starts a message at the end of `out`, its header, one line of JSON, written by
    /// `write_header`.
    fn open(out: &'o mut Vec<u8>, write_header: impl FnOnce(&mut Vec<u8>)) -> Self {
        let start = out.len();
        out.extend_from_slice(&[0; LENGTH_PREFIX_BYTES]);
        write_header(&mut *out);
        let head = out.len() - start;
        Self {
            out,
            start,
            head,
            body_open: false,
        }
    }

    /// The vector the body is written into, after the line break of the header.
    pub fn body(&mut self) -> &mut Vec<u8> {
        if !self.body_open {
            self.out.push(HEADER_END);
            self.head += 1;
            self.body_open = true;
        }
        self.out
    }

    /// The bytes of the message before its body: its prefix and its header.
    pub fn head_bytes(&self) -> usize {
        self.head
    }

    /// The length of the message so far, its prefix aside: what its prefix will say.
    pub fn length(&self) -> usize {
        self.out.len() - self.start - LENGTH_PREFIX_BYTES
    }

    /// Takes the message back: nothing of it stays in the vector.
    pub fn abandon(self) {
        self.out.truncate(self.start);
    }

    /// Ends the message: its prefix set to its length. A message longer than `most` is taken
    /// back and `false` comes back.
    pub fn end(self, most: u64) -> bool {
        match u32::try_from(self.length()) {
            Ok(length) if u64::from(length) <= most => {
                self.out[self.start..self.start + LENGTH_PREFIX_BYTES]
                    .copy_from_slice(&length.to_be_bytes());
                true
            }
            _ => {
                self.out.truncate(self.start);
                false
            }
        }
    }
}

/// Writes a greeting at the end of `out`.
pub fn write_hello(out: &mut Vec<u8>, hello: &Hello, most: u64) -> bool {
    let mut header = Map::new();
    header.insert("kind".into(), kind::HELLO.into());
    header.insert("wire".into(), hello.wire.clone().into());
    header.insert("token".into(), hello.token.clone().into());
    header.insert("client".into(), hello.client.clone().into());
    header.insert("terminal".into(), hello.terminal.into());
    if let Some(resume) = hello.resume {
        header.insert("resume".into(), resume.into());
    }
    if let Some(session) = &hello.session {
        header.insert("session".into(), session.clone().into());
    }
    if let Some(scopes) = hello.scopes {
        let (granted, confirmed) = scopes.words();
        header.insert(
            "scopes".into(),
            serde_json::json!({ "grants": granted, "confirm": confirmed }),
        );
    }
    if hello.hears_on_screen {
        header.insert(HEARS_ON_SCREEN.into(), true.into());
    }
    MessageWriter::start(out, &Value::Object(header)).end(most)
}

/// Writes the call `id` at the end of `out`, its header straight, borrowing its texts, then its
/// arguments. A call longer than `most` is taken back, and its length comes back; one whose
/// arguments alone pass `most` is refused before anything is written, the length of its
/// arguments coming back.
pub fn write_call(
    out: &mut Vec<u8>,
    id: u64,
    call: &ClientCall<'_>,
    most: u64,
) -> Result<(), usize> {
    if !u64::try_from(call.args.len()).is_ok_and(|args| args <= most) {
        return Err(call.args.len());
    }
    let key = call.request_key.unwrap_or_default();
    // Its whole room asked once: the texts as they are, their quotes, the numbers at their
    // widest; only a text that JSON escapes asks more.
    out.reserve(
        CALL_HEADER_ROOM
            + call.name.len()
            + key.len()
            + call.client.map_or(0, str::len)
            + call.session.map_or(0, |session| session.key.len())
            + call.args.len(),
    );
    let mut message = MessageWriter::open(out, |out| {
        // Writing a number or a text of JSON into a vector cannot fail.
        out.extend_from_slice(CALL_HEADER_OPEN);
        let _id = serde_json::to_writer(&mut *out, &id);
        out.extend_from_slice(CALL_NAME);
        let _name = serde_json::to_writer(&mut *out, call.name);
        if let Some(track) = call.track {
            out.extend_from_slice(CALL_TRACK);
            let _track = serde_json::to_writer(&mut *out, &track);
        }
        if call.dry_run {
            out.extend_from_slice(CALL_DRY_RUN);
        }
        if call.wait_ms != 0 {
            out.extend_from_slice(CALL_WAIT);
            let _wait = serde_json::to_writer(&mut *out, &call.wait_ms);
        }
        if let Some(key) = call.request_key {
            out.extend_from_slice(CALL_KEY);
            let _key = serde_json::to_writer(&mut *out, key);
        }
        if let Some(client) = call.client {
            out.extend_from_slice(CALL_CLIENT);
            let _client = serde_json::to_writer(&mut *out, client);
        }
        if let Some(session) = call.session {
            out.extend_from_slice(CALL_SESSION);
            let _session = serde_json::to_writer(&mut *out, &*session.key);
        }
        out.push(OBJECT_CLOSE);
    });
    message.body().extend_from_slice(call.args.as_bytes());
    let length = message.length();
    if message.end(most) {
        Ok(())
    } else {
        Err(length)
    }
}

/// Writes a welcome at the end of `out`; `confirm_ms` as [`ToClient::Welcome`] says it.
pub fn write_welcome(
    out: &mut Vec<u8>,
    source: u32,
    resumed: bool,
    generation: u64,
    confirm_ms: Option<u32>,
) {
    let mut header = Map::new();
    header.insert("kind".into(), kind::WELCOME.into());
    header.insert("wire".into(), WIRE.into());
    header.insert("source".into(), source.into());
    header.insert("resumed".into(), resumed.into());
    header.insert("generation".into(), generation.into());
    if let Some(confirm_ms) = confirm_ms {
        header.insert("confirm_ms".into(), confirm_ms.into());
    }
    // A welcome is a few tens of bytes: under any bound the setting admits.
    let _whole = MessageWriter::start(out, &Value::Object(header)).end(u64::MAX);
}

/// Starts an answer to the call `id` at the end of `out`: its envelope is written in its body.
pub fn start_answer(out: &mut Vec<u8>, id: u64) -> MessageWriter<'_> {
    MessageWriter::open(out, |out| {
        out.extend_from_slice(ANSWER_HEADER_OPEN);
        // Writing a number of JSON into a vector cannot fail.
        let _written = serde_json::to_writer(&mut *out, &id);
        out.push(OBJECT_CLOSE);
    })
}

/// The bytes of the head of an answer past its prefix, for the widest number of a call: what
/// a measure of an answer adds to the length of its envelope, never short of the message
/// written.
pub fn widest_answer_head() -> u64 {
    let digits = u64::from(u64::MAX.ilog10()) + 1;
    let marks = [OBJECT_CLOSE, HEADER_END];
    u64::try_from(ANSWER_HEADER_OPEN.len() + marks.len())
        .unwrap_or(u64::MAX)
        .saturating_add(digits)
}

/// Writes a refusal at the end of `out`, of the call `id` when it names one.
pub fn write_refused(out: &mut Vec<u8>, id: Option<u64>, code: &str, message: &str) {
    let mut header = Map::new();
    header.insert("kind".into(), kind::REFUSED.into());
    if let Some(id) = id {
        header.insert("id".into(), id.into());
    }
    header.insert("code".into(), code.into());
    header.insert("message".into(), message.into());
    // A refusal is one short sentence: under any bound the setting admits.
    let _whole = MessageWriter::start(out, &Value::Object(header)).end(u64::MAX);
}

/// Writes at the end of `out` that a person has a request in front of her, for the call `id`.
pub fn write_on_screen(out: &mut Vec<u8>, id: u64) {
    write_of_call(out, kind::ON_SCREEN, id);
}

/// Writes at the end of `out` that the client gives up the call `id`.
pub fn write_give_up(out: &mut Vec<u8>, id: u64) {
    write_of_call(out, kind::GIVE_UP, id);
}

/// Writes a message of the kind `kind` that says the call `id` alone.
fn write_of_call(out: &mut Vec<u8>, kind: &str, id: u64) {
    let header = serde_json::json!({ "kind": kind, "id": id });
    // A few tens of bytes: under any bound the setting admits.
    let _whole = MessageWriter::start(out, &header).end(u64::MAX);
}

/// Writes the prefix of a length into `out`, for the tests that build a message by hand.
#[cfg(all(test, unix))]
pub fn prefix(out: &mut Vec<u8>, length: u32) {
    out.extend_from_slice(&length.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use t3dd_command::Effect;

    use super::*;

    #[test]
    fn the_widest_head_of_an_answer_is_the_head_of_the_widest_number() {
        for id in [0, 7, u64::MAX] {
            let mut out = Vec::new();
            let mut answer = start_answer(&mut out, id);
            answer.body();
            let head = u64::try_from(answer.length()).unwrap_or(u64::MAX);
            assert!(head <= widest_answer_head(), "{id}");
            assert_eq!(head == widest_answer_head(), id == u64::MAX, "{id}");
        }
    }

    #[test]
    fn a_call_reads_back_as_written() -> Result<(), WireFault> {
        // Every field, and texts that JSON escapes.
        let session = ClientSession {
            key: "s \"1\"".into(),
        };
        let call = ClientCall {
            track: Some(2),
            dry_run: true,
            wait_ms: 40,
            request_key: Some("k \"1\"\n"),
            client: Some("a \"client\""),
            session: Some(&session),
            ..ClientCall::new("probe.\"text\".get", r#"{"bytes":1}"#)
        };
        let mut out = Vec::new();
        assert_eq!(write_call(&mut out, u64::MAX, &call, u64::MAX), Ok(()));
        let read = read_to_host(out.get(LENGTH_PREFIX_BYTES..).unwrap_or_default())
            .map_err(|(fault, _)| fault)?;
        let header = CallHeader {
            id: u64::MAX,
            name: call.name.to_owned(),
            track: call.track,
            dry_run: call.dry_run,
            wait_ms: call.wait_ms,
            request_key: call.request_key.map(str::to_owned),
            client: call.client.map(str::to_owned),
            session: call.session.cloned(),
        };
        assert_eq!(read, ToHost::Call(header, call.args));
        // Nothing asked but the name: the header holds the name alone.
        let mut bare = Vec::new();
        assert_eq!(
            write_call(
                &mut bare,
                0,
                &ClientCall::new("command.status", "{}"),
                u64::MAX
            ),
            Ok(())
        );
        assert!(bare.ends_with(
            br#"{"kind":"call","id":0,"name":"command.status"}
{}"#
        ));
        // Past the bound: taken back, its length said.
        let mut long = Vec::new();
        let length = write_call(&mut long, 0, &call, 8).err();
        assert!(long.is_empty() && length.is_some_and(|length| length > 8));
        Ok(())
    }

    #[test]
    fn a_call_past_the_bound_is_refused_before_it_is_copied() {
        // Arguments twice as long as the bound: refused, nothing reserved for them.
        let most = 1 << 16;
        let args = " ".repeat(2 * most);
        let mut out = Vec::new();
        let refused = write_call(
            &mut out,
            0,
            &ClientCall::new("command.status", &args),
            u64::try_from(most).unwrap_or(u64::MAX),
        );
        assert_eq!(refused, Err(args.len()));
        assert!(out.capacity() < args.len(), "{} reserved", out.capacity());
    }

    /// A greeting that asks scopes reads back as written, `approve` never among them; a scope no
    /// host knows is a fault.
    #[test]
    fn the_scopes_asked_read_back_as_written() -> Result<(), WireFault> {
        let asked = Grants::NONE
            .grant(Effect::Observe)
            .grant_admin()
            .under_confirmation(Effect::Edit);
        let hello = Hello {
            wire: WIRE.to_owned(),
            token: "00".repeat(32),
            client: "a".to_owned(),
            terminal: false,
            resume: None,
            session: Some("s".to_owned()),
            scopes: Some(asked.grant_approve()),
            hears_on_screen: true,
        };
        let mut out = Vec::new();
        assert!(write_hello(&mut out, &hello, u64::MAX));
        let written = out.get(LENGTH_PREFIX_BYTES..).unwrap_or_default();
        let expected = Hello {
            scopes: Some(asked),
            ..hello
        };
        assert_eq!(
            read_to_host(written).map_err(|(fault, _)| fault)?,
            ToHost::Hello(expected)
        );
        let unknown = String::from_utf8_lossy(written).replace("admin", "approve");
        assert!(matches!(
            read_to_host(unknown.as_bytes()),
            Err((WireFault::BadField("scopes"), None))
        ));
        Ok(())
    }

    #[test]
    fn a_greeting_hides_its_token_in_debug() {
        // Neither its `Debug` nor the one of the message that holds it says the token.
        let hello = Hello {
            wire: WIRE.to_owned(),
            token: "0123456789abcdef".repeat(4),
            client: String::new(),
            terminal: false,
            resume: None,
            session: Some("fedcba9876543210".repeat(4)),
            scopes: None,
            hears_on_screen: false,
        };
        assert!(!format!("{hello:?}").contains("fedcba9876543210"));
        assert!(!format!("{hello:?}").contains(&hello.token));
        assert!(!format!("{:?}", ToHost::Hello(hello.clone())).contains(&hello.token));
    }
}
