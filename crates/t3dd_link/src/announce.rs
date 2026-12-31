//! The announcement of a host (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.1): a file of the private folder
//! that says how to reach it — its kind, its project, its process, its socket or its port, the
//! version of the wire, where its token is — so that a tool finds it (`t3dd mcp --attach`,
//! `host.list`). It holds no token: only the path of the file that does.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::error::LinkError;
use crate::token::SessionToken;
use crate::wire::WIRE;

/// Fixed (format): the name of the transport of a socket of the Unix domain in an
/// announcement.
const UNIX_TRANSPORT: &str = "unix";
/// Fixed (format): the name of the transport of the loopback of TCP in an announcement.
const TCP_TRANSPORT: &str = "tcp";

/// How a host is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnnouncedTransport {
    /// A socket of the Unix domain, at this path.
    Unix(PathBuf),
    /// The loopback of TCP, at this port.
    Tcp(u16),
}

/// The announcement of a host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostAnnouncement {
    /// The version of the wire the host speaks.
    pub wire: String,
    /// The number of its process.
    pub pid: u32,
    /// Its kind (`game`, `editor`, `server`…).
    pub host: String,
    /// Its project.
    pub project: String,
    /// The absolute path of the folder of its project, which tells it from another of the same name;
    /// empty when the host says none.
    pub project_folder: String,
    /// How it is reached.
    pub transport: AnnouncedTransport,
    /// The file of its token.
    pub token_file: PathBuf,
    /// The longest message it reads, and writes (`link.max_message_bytes`).
    pub max_message_bytes: u64,
}

/// A path as the text of an announcement: the private folder is a text setting, and its
/// fallback is made of text, so every path of a host is one.
fn path_text(path: &Path) -> Result<&str, LinkError> {
    path.to_str().ok_or(LinkError::Malformed {
        why: "a path of the host is not text (UTF-8)",
    })
}

impl HostAnnouncement {
    /// The announcement as JSON.
    pub(crate) fn to_json(&self) -> Result<Vec<u8>, LinkError> {
        let mut map = Map::new();
        map.insert("wire".into(), self.wire.clone().into());
        map.insert("pid".into(), self.pid.into());
        map.insert("host".into(), self.host.clone().into());
        map.insert("project".into(), self.project.clone().into());
        map.insert("project_folder".into(), self.project_folder.clone().into());
        match &self.transport {
            AnnouncedTransport::Unix(path) => {
                map.insert("transport".into(), UNIX_TRANSPORT.into());
                map.insert("socket".into(), path_text(path)?.into());
            }
            AnnouncedTransport::Tcp(port) => {
                map.insert("transport".into(), TCP_TRANSPORT.into());
                map.insert("port".into(), (*port).into());
            }
        }
        map.insert("token_file".into(), path_text(&self.token_file)?.into());
        map.insert("max_message_bytes".into(), self.max_message_bytes.into());
        serde_json::to_vec(&Value::Object(map)).map_err(|_| LinkError::Malformed {
            why: "the announcement could not be written",
        })
    }

    /// The announcement in `bytes`.
    pub fn from_json(bytes: &[u8]) -> Result<Self, LinkError> {
        let malformed = |why| LinkError::Malformed { why };
        let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(bytes) else {
            return Err(malformed("the announcement is not an object of JSON"));
        };
        let text = |key: &'static str| map.get(key).and_then(Value::as_str).ok_or(malformed(key));
        let number = |key: &'static str| map.get(key).and_then(Value::as_u64).ok_or(malformed(key));
        let transport = match text("transport")? {
            UNIX_TRANSPORT => AnnouncedTransport::Unix(PathBuf::from(text("socket")?)),
            TCP_TRANSPORT => AnnouncedTransport::Tcp(
                u16::try_from(number("port")?).map_err(|_| malformed("port"))?,
            ),
            _ => return Err(malformed("transport")),
        };
        Ok(Self {
            wire: text("wire")?.to_owned(),
            pid: u32::try_from(number("pid")?).map_err(|_| malformed("pid"))?,
            host: text("host")?.to_owned(),
            project: text("project")?.to_owned(),
            // A host of before says none.
            project_folder: text("project_folder").unwrap_or_default().to_owned(),
            transport,
            token_file: PathBuf::from(text("token_file")?),
            max_message_bytes: number("max_message_bytes")?,
        })
    }

    /// The announcement in the file `path`.
    pub fn read(path: &Path) -> Result<Self, LinkError> {
        let bytes = std::fs::read(path).map_err(LinkError::io("reading an announcement"))?;
        Self::from_json(&bytes)
    }

    /// The token of the host, read from its file; never written anywhere else.
    pub fn read_token(&self) -> Result<SessionToken, LinkError> {
        let text = std::fs::read_to_string(&self.token_file)
            .map_err(LinkError::io("reading the token of a host"))?;
        SessionToken::from_text(text.trim()).ok_or(LinkError::Malformed {
            why: "the file of the token holds no token",
        })
    }

    /// Whether the host speaks the wire of this crate.
    pub fn speaks_our_wire(&self) -> bool {
        self.wire == WIRE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_announcement_reads_back() -> Result<(), LinkError> {
        for transport in [
            AnnouncedTransport::Unix(PathBuf::from("/run/user/1/t3dd/h7.sock")),
            AnnouncedTransport::Tcp(40_000),
        ] {
            let announcement = HostAnnouncement {
                wire: WIRE.to_owned(),
                pid: 7,
                host: "game".to_owned(),
                project: "demo".to_owned(),
                project_folder: "/work/demo".to_owned(),
                transport,
                token_file: PathBuf::from("/run/user/1/t3dd/h7.token"),
                max_message_bytes: 65_536,
            };
            let read = HostAnnouncement::from_json(&announcement.to_json()?)?;
            assert_eq!(read, announcement);
            assert!(read.speaks_our_wire());
        }
        assert!(HostAnnouncement::from_json(b"[1]").is_err());
        assert!(HostAnnouncement::from_json(br#"{"transport":"pigeon"}"#).is_err());
        Ok(())
    }
}
