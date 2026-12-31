//! What depends on the graphics card — the way a triangle is given to it, the storage of the
//! visibility, the form of the occlusion, the elimination of the triangles — decided by a measure of
//! that card, never presumed
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.12, §3.13). A card never measured takes the safe default, and its line says `unmeasured`. The
//! shape is that of the table of the graph (`t3dd_render_graph::MeasuredPolicy`).

use t3dd_render_graph::PolicyChoice;

/// Declares the choices of a line, each with its word.
macro_rules! choices {
    ($(#[$doc:meta])* $name:ident { $($(#[$each:meta])* $choice:ident = $word:literal,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum $name {
            $($(#[$each])* $choice,)+
        }

        impl $name {
            /// Its word, for the commands.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$choice => $word,)+
                }
            }

            /// The choice of the word `text`.
            fn of(text: &str) -> Option<Self> {
                match text {
                    $($word => Some(Self::$choice),)+
                    _ => None,
                }
            }
        }
    };
}

choices! {
    /// How the triangles of the visible meshlets reach the card.
    RasterPath {
        /// One instance per meshlet: every card has it.
        Instances = "instances",
        /// A list of indices written by the card.
        Indices = "indices",
        /// Mesh shaders.
        Mesh = "mesh",
    }
}

choices! {
    /// Where the visibility of a view is kept.
    VisibilityStorage {
        /// A plane of depth and a plane of identifiers: every card has it.
        TwoPlanes = "two_planes",
        /// One word of 64 bits per pixel, written by atomics.
        Packed64 = "packed64",
    }
}

choices! {
    /// Whether the card leaves triangles out one by one before it draws them.
    TriangleCull {
        /// It does not.
        Off = "off",
        /// It does.
        On = "on",
    }
}

choices! {
    /// The form of the elimination of what is hidden.
    OcclusionShape {
        /// What was seen first, then what appeared.
        TwoPhase = "two_phase",
        /// One phase, on the depth of the image before.
        Single = "single",
    }
}

/// The lines of a table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PolicyKey {
    /// `raster_path`.
    RasterPath,
    /// `visibility_storage`.
    VisibilityStorage,
    /// `triangle_cull`.
    TriangleCull,
    /// `occlusion_shape`.
    OcclusionShape,
}

impl PolicyKey {
    /// Fixed (structure): every line, in the order the commands give them.
    pub const ALL: [Self; 4] = [
        Self::RasterPath,
        Self::VisibilityStorage,
        Self::TriangleCull,
        Self::OcclusionShape,
    ];

    /// Its word, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RasterPath => "raster_path",
            Self::VisibilityStorage => "visibility_storage",
            Self::TriangleCull => "triangle_cull",
            Self::OcclusionShape => "occlusion_shape",
        }
    }

    /// The line of the word `text`.
    pub fn of(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.as_str() == text)
    }

    /// What this build draws with, whatever the table says: the only choice of the line it can be
    /// forced to; `None` for a line nothing of this build reads yet.
    pub const fn drawn_with(self) -> Option<&'static str> {
        match self {
            Self::RasterPath => Some(RasterPath::Instances.as_str()),
            Self::VisibilityStorage => Some(VisibilityStorage::TwoPlanes.as_str()),
            Self::TriangleCull => Some(TriangleCull::Off.as_str()),
            // It leaves nothing out for being hidden.
            Self::OcclusionShape => None,
        }
    }
}

/// Why a line is not forced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PolicyRefused {
    /// The line has no such choice.
    UnknownChoice,
    /// This build does not draw that way.
    NotInThisBuild,
}

/// The table of one device: each line its choice, and how it was decided.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct RenderPolicy {
    /// `raster_path`.
    pub raster: (RasterPath, PolicyChoice),
    /// `visibility_storage`.
    pub visibility: (VisibilityStorage, PolicyChoice),
    /// `triangle_cull`.
    pub triangle_cull: (TriangleCull, PolicyChoice),
    /// `occlusion_shape`.
    pub occlusion: (OcclusionShape, PolicyChoice),
}

impl RenderPolicy {
    /// The table of a card never measured, one that draws by tiles when `tile_based`: such a card
    /// pays the reading of the triangles by a pass of computation without gaining on their raster.
    pub const fn unmeasured(tile_based: bool) -> Self {
        let triangle_cull = if tile_based {
            TriangleCull::Off
        } else {
            TriangleCull::On
        };
        Self {
            raster: (RasterPath::Instances, PolicyChoice::Unmeasured),
            visibility: (VisibilityStorage::TwoPlanes, PolicyChoice::Unmeasured),
            triangle_cull: (triangle_cull, PolicyChoice::Unmeasured),
            occlusion: (OcclusionShape::TwoPhase, PolicyChoice::Unmeasured),
        }
    }

    /// The line `key`: the word of its choice, and how it was decided.
    pub const fn line(&self, key: PolicyKey) -> (&'static str, PolicyChoice) {
        match key {
            PolicyKey::RasterPath => (self.raster.0.as_str(), self.raster.1),
            PolicyKey::VisibilityStorage => (self.visibility.0.as_str(), self.visibility.1),
            PolicyKey::TriangleCull => (self.triangle_cull.0.as_str(), self.triangle_cull.1),
            PolicyKey::OcclusionShape => (self.occlusion.0.as_str(), self.occlusion.1),
        }
    }

    /// Forces the line `key` to the choice of the word `text`.
    ///
    /// # Errors
    ///
    /// A word the line does not have; a way this build does not draw. The line then stays.
    pub fn force(&mut self, key: PolicyKey, text: &str) -> Result<(), PolicyRefused> {
        let mut next = *self;
        let is_known = match key {
            PolicyKey::RasterPath => take(&mut next.raster, RasterPath::of(text)),
            PolicyKey::VisibilityStorage => take(&mut next.visibility, VisibilityStorage::of(text)),
            PolicyKey::TriangleCull => take(&mut next.triangle_cull, TriangleCull::of(text)),
            PolicyKey::OcclusionShape => take(&mut next.occlusion, OcclusionShape::of(text)),
        };
        if !is_known {
            return Err(PolicyRefused::UnknownChoice);
        }
        if key.drawn_with() != Some(text) {
            return Err(PolicyRefused::NotInThisBuild);
        }
        *self = next;
        Ok(())
    }

    /// Gives the line `key` back to what `measured` says of it.
    pub fn give_back(&mut self, key: PolicyKey, measured: &Self) {
        match key {
            PolicyKey::RasterPath => self.raster = measured.raster,
            PolicyKey::VisibilityStorage => self.visibility = measured.visibility,
            PolicyKey::TriangleCull => self.triangle_cull = measured.triangle_cull,
            PolicyKey::OcclusionShape => self.occlusion = measured.occlusion,
        }
    }
}

/// Puts `choice`, forced, in `line`. Whether there is one.
fn take<C>(line: &mut (C, PolicyChoice), choice: Option<C>) -> bool {
    match choice {
        Some(choice) => {
            *line = (choice, PolicyChoice::Forced);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No line of a card nobody measured pretends to a measure, on a card that draws by tiles or
    /// not; a line forced says so, and says « unmeasured » again once given back. Fault to see
    /// failing: a default line that says « measured ».
    #[test]
    fn unmeasured_policy_row_says_so() {
        for tile_based in [false, true] {
            let measured = RenderPolicy::unmeasured(tile_based);
            let mut policy = measured;
            for key in PolicyKey::ALL {
                assert_eq!(policy.line(key).1.as_str(), "unmeasured", "{key:?}");
                let Some(there) = key.drawn_with() else {
                    continue;
                };
                assert_eq!(policy.force(key, there), Ok(()));
                assert_eq!(policy.line(key), (there, PolicyChoice::Forced));
                policy.give_back(key, &measured);
                assert_eq!(policy, measured);
            }
        }
    }

    /// A line is never forced to a way this build does not draw, nor to a word of another line: it
    /// stays as it was. Fault to see failing: the table says « mesh » while the card draws instances.
    #[test]
    fn a_line_is_forced_only_to_what_is_drawn() {
        let mut policy = RenderPolicy::unmeasured(true);
        let before = policy;
        for (key, text, refused) in [
            (PolicyKey::RasterPath, "mesh", PolicyRefused::NotInThisBuild),
            (
                PolicyKey::OcclusionShape,
                "two_phase",
                PolicyRefused::NotInThisBuild,
            ),
            (
                PolicyKey::TriangleCull,
                "mesh",
                PolicyRefused::UnknownChoice,
            ),
        ] {
            assert_eq!(policy.force(key, text), Err(refused));
        }
        assert_eq!(policy, before);
    }

    /// Each line is found by its word. Fault to see failing: two lines of one word.
    #[test]
    fn each_line_has_its_word() {
        for key in PolicyKey::ALL {
            assert_eq!(PolicyKey::of(key.as_str()), Some(key));
        }
    }
}
