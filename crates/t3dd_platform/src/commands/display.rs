//! What the commands `window.display.*` answer: the displays as the main thread last read them,
//! read without a lock.

use t3dd_collections::name_text;

use crate::display::DisplayInfo;

/// One display, as `window.display.list` and `window.display.get` say it.
#[t3dd_command::command_result]
#[reflect(name = "window.display_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DisplayEntry {
    /// Its identity, as the system gives it.
    pub key: u64,
    /// Its name, as the system gives it.
    #[reflect(untrusted)]
    pub name: String,
    /// Its position on the desktop, in pixels.
    pub position_px: Vec<i32>,
    /// Its size, in pixels.
    pub size_px: Vec<u32>,
    /// Its scale.
    pub scale: f64,
    /// Its nominal cadence as a ratio, `<numerator>/<denominator>`; empty when the system does
    /// not say it.
    #[reflect(trusted)]
    pub nominal: String,
    /// The least and the most interval between two refreshes of a variable refresh, in
    /// nanoseconds; empty when not read.
    pub variable_range_ns: Vec<u64>,
    /// The headroom above the white of the standard range now; absent when not read.
    pub current_headroom: Option<f32>,
    /// The headroom the display can reach; absent when not read.
    pub potential_headroom: Option<f32>,
    /// The peak luminance, in candelas per square metre; absent when not read.
    pub peak_nits: Option<f32>,
}

impl DisplayEntry {
    /// The entry of `display`.
    pub(crate) fn of(display: &DisplayInfo) -> Self {
        Self {
            key: display.key.0,
            name: display.name.map(name_text).unwrap_or_default().to_owned(),
            position_px: display.position_px.to_vec(),
            size_px: display.size_px.to_vec(),
            scale: display.scale,
            nominal: display
                .nominal
                .map(|rate| format!("{}/{}", rate.num(), rate.den()))
                .unwrap_or_default(),
            variable_range_ns: display
                .variable_range
                .map(|(least, most)| vec![least.0, most.0])
                .unwrap_or_default(),
            current_headroom: display.hdr.current_headroom,
            potential_headroom: display.hdr.potential_headroom,
            peak_nits: display.hdr.peak_nits,
        }
    }
}

/// What `window.display.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "window.display_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DisplayList {
    /// The displays, the first being the one a new window takes its size from.
    pub displays: Vec<DisplayEntry>,
    /// Whether the list given is the previous one: a read crossed the writes of the main thread
    /// `window.display.read_retries` times.
    pub previous: bool,
}
