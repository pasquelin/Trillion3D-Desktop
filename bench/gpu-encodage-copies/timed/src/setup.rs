//! The settings of a launch, read from `--params` (the bench's command owns their defaults and
//! their bounds, `src/settings.rs` of the bench), and the shapes the program plays with the path
//! each gives.

use bench_runner::ParamsReader;

/// A shape the program plays (README.md of the bench, « Ce que le banc mesure »).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// Every band a pass of N copies between two buffers.
    Buffer,
    /// Every band a pass of N copies of one row of a buffer into a texture.
    Rows,
    /// A turn of a surface on a window: its acquisition, then its present.
    Surface,
}

impl Shape {
    /// Fixed (structure): every shape, in the order a launch plays them: the encoding shapes on
    /// the main thread first, then the surface, whose window keeps the main thread to its end.
    pub const ALL: [Shape; 3] = [Shape::Buffer, Shape::Rows, Shape::Surface];

    /// Its name, as the settings write it.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Buffer => "buffer",
            Shape::Rows => "rows",
            Shape::Surface => "surface",
        }
    }

    /// The path it gives, as the result writes it.
    pub fn path(self) -> &'static str {
        match self {
            Shape::Buffer => "buffer-encode",
            Shape::Rows => "rows-encode",
            Shape::Surface => "surface-turn",
        }
    }

    fn named(name: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.name() == name)
    }
}

/// The settings of a launch.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The shapes played, in the order of [`Shape::ALL`].
    pub shapes: Vec<Shape>,
    /// The bands of an image.
    pub bands: u32,
    /// N, the copies of a band.
    pub copies: u32,
    /// The parts an image is encoded in.
    pub parts: u32,
    /// The bytes of a copy of buffer.
    pub copy_bytes: u64,
    /// The texels of a row copied.
    pub row_texels: u32,
    /// R, the images of a lot of an encoding shape.
    pub images: u64,
    /// The turns of a lot of the surface.
    pub turns: u64,
    /// The lots kept.
    pub lots: u64,
    /// The lots of warm-up.
    pub warmup_lots: u64,
    /// The most the wait for a value lasts, in milliseconds.
    pub wait_limit_ms: u64,
    /// The side of the window, in pixels.
    pub side: u32,
    /// The rate asked of the display link, in hertz.
    pub rate_hz: u32,
    /// The latency of the display link, in images.
    pub link_latency: u8,
    /// The most the wait for an update of the display link lasts, in milliseconds.
    pub update_limit_ms: u64,
    /// The most calls of `link_update` a turn may make before its lot is refused.
    pub most_link_calls: u64,
    /// The changes of the clock read to find its step.
    pub clock_step_changes: u64,
}

/// The whole number `key` of `params`, within 32 bits.
fn narrow(params: &ParamsReader, key: &str) -> Result<u32, String> {
    u32::try_from(params.whole(key)?).map_err(|_| format!("--params: '{key}' is past 32 bits"))
}

impl Setup {
    /// The settings `params` gives, checked as the program needs them.
    pub fn read(params: &ParamsReader) -> Result<Setup, String> {
        let mut named = Vec::new();
        for name in params.texts("shapes")? {
            named.push(Shape::named(&name).ok_or_else(|| format!("unknown shape '{name}'"))?);
        }
        let link_latency = params.whole("link_latency")?;
        let setup = Setup {
            shapes: Shape::ALL
                .into_iter()
                .filter(|s| named.contains(s))
                .collect(),
            bands: narrow(params, "bands")?,
            copies: narrow(params, "copies")?,
            parts: narrow(params, "parts")?,
            copy_bytes: params.whole("copy_bytes")?,
            row_texels: narrow(params, "row_texels")?,
            images: params.whole("images")?,
            turns: params.whole("turns")?,
            lots: params.whole("lots")?,
            warmup_lots: params.whole("warmup_lots")?,
            wait_limit_ms: params.whole("wait_limit_ms")?,
            side: narrow(params, "side")?,
            rate_hz: narrow(params, "rate_hz")?,
            link_latency: u8::try_from(link_latency)
                .map_err(|_| format!("--params: 'link_latency' ({link_latency}) is past a byte"))?,
            update_limit_ms: params.whole("update_limit_ms")?,
            most_link_calls: params.whole("most_link_calls")?,
            clock_step_changes: params.whole("clock_step_changes")?,
        };
        let none = [
            ("a shape", setup.shapes.len() as u64),
            ("a band", u64::from(setup.bands)),
            ("a copy", u64::from(setup.copies)),
            ("a part", u64::from(setup.parts)),
            ("a row texel", u64::from(setup.row_texels)),
            ("an image", setup.images),
            ("a turn", setup.turns),
            ("a pixel of side", u64::from(setup.side)),
            ("a hertz", u64::from(setup.rate_hz)),
            ("an image of latency", u64::from(setup.link_latency)),
            ("a call of link_update", setup.most_link_calls),
        ];
        if let Some((what, _)) = none.iter().find(|(_, count)| *count == 0) {
            return Err(format!("--params: {what} at least"));
        }
        if !setup.bands.is_multiple_of(setup.parts) {
            return Err(format!(
                "--params: the parts ({}) must divide the bands ({}): the plan shares equal bands \
                 in as many blocks as parts only then",
                setup.parts, setup.bands
            ));
        }
        Ok(setup)
    }

    /// The commands of an image of an encoding shape: the bands times the copies.
    pub fn commands_per_image(&self) -> u64 {
        u64::from(self.bands) * u64::from(self.copies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn params() -> serde_json::Value {
        json!({
            "shapes": ["surface", "buffer"], "bands": 8, "copies": 64, "parts": 1,
            "copy_bytes": 256, "row_texels": 64, "images": 16, "turns": 2, "lots": 1,
            "warmup_lots": 0, "wait_limit_ms": 1, "side": 256, "rate_hz": 60, "link_latency": 2,
            "update_limit_ms": 1, "most_link_calls": 4, "clock_step_changes": 1,
        })
    }

    #[test]
    fn the_shapes_are_read_by_their_names_in_their_order() {
        let setup = Setup::read(&ParamsReader(&params())).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(setup.shapes, vec![Shape::Buffer, Shape::Surface]);
        assert_eq!(setup.commands_per_image(), 512);
        for shape in Shape::ALL {
            assert_eq!(Shape::named(shape.name()), Some(shape));
            assert!(shape.path().starts_with(shape.name()));
        }
        let mut unknown = params();
        unknown["shapes"] = json!(["plain"]);
        assert!(Setup::read(&ParamsReader(&unknown)).is_err());
    }

    #[test]
    fn a_count_of_zero_or_uneven_parts_is_refused() {
        for key in [
            "bands",
            "copies",
            "parts",
            "images",
            "turns",
            "side",
            "link_latency",
        ] {
            let mut none = params();
            none[key] = json!(0);
            assert!(Setup::read(&ParamsReader(&none)).is_err(), "{key}");
        }
        let mut uneven = params();
        uneven["parts"] = json!(3);
        assert!(Setup::read(&ParamsReader(&uneven)).is_err());
        let mut past = params();
        past["link_latency"] = json!(256);
        assert!(Setup::read(&ParamsReader(&past)).is_err());
    }
}
