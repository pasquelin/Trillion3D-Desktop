//! The image a command answers (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/002-commandes-exigences-reprises-des-specs.md
//! `EX-10`): one type for every command that answers one, which each surface shows as an image —
//! a block `image` in MCP.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Fixed (standard): the type of media of a PNG file (RFC 2083, registered by the IANA).
const PNG_MEDIA_TYPE: &str = "image/png";

/// An image, as a command answers it.
#[crate::command_result]
#[reflect(name = "command.image", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageAnswer {
    /// The type of media of the file: `image/png`.
    #[reflect(trusted)]
    pub media_type: String,
    /// The bytes of the file, in base 64.
    #[reflect(trusted)]
    pub data: String,
    /// Its width, in pixels.
    pub width: u32,
    /// Its height, in pixels.
    pub height: u32,
}

impl ImageAnswer {
    /// The name of the field that holds the type of media, in the result as JSON.
    pub const MEDIA_TYPE_KEY: &str = "media_type";
    /// The name of the field that holds the bytes, in the result as JSON.
    pub const DATA_KEY: &str = "data";

    /// The PNG file `file`, of `width` by `height` pixels.
    pub fn png(file: &[u8], width: u32, height: u32) -> Self {
        Self {
            media_type: PNG_MEDIA_TYPE.to_owned(),
            data: STANDARD.encode(file),
            width,
            height,
        }
    }
}
