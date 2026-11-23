//! The four bands of priority, the same for every queue of the engine (§3.6).

/// A band of priority. Every participant takes the highest band that has work first: the
/// priority before the locality.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Band {
    /// On the path from the input to the image: steps marked urgent.
    Urgent,
    /// The other nodes of the graphs of a frame.
    Frame,
    /// Service without a world: the journal, the pressure, the topology, the timers.
    Service,
    /// Background work: commands, tools, loading.
    Deferred,
}

impl Band {
    /// The bands, from the highest to the lowest: the order a participant takes them in.
    pub const ALL: [Band; 4] = [Self::Urgent, Self::Frame, Self::Service, Self::Deferred];

    /// The number of bands: an invariant of the structure of the masks and of the order of
    /// taking (§9, constants).
    pub const COUNT: usize = Self::ALL.len();

    /// The place of the band in `ALL`.
    #[inline]
    pub const fn index(self) -> usize {
        match self {
            Self::Urgent => 0,
            Self::Frame => 1,
            Self::Service => 2,
            Self::Deferred => 3,
        }
    }

    /// Whether the band holds the work of a frame (`Urgent` or `Frame`).
    #[inline]
    pub const fn is_frame(self) -> bool {
        matches!(self, Self::Urgent | Self::Frame)
    }

    /// The name of the band, as the commands write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Urgent => "urgent",
            Self::Frame => "frame",
            Self::Service => "service",
            Self::Deferred => "deferred",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Band;

    #[test]
    fn bands_are_ordered_by_priority() {
        for (at, band) in Band::ALL.iter().enumerate() {
            assert_eq!(band.index(), at);
        }
        assert!(Band::Urgent.is_frame() && Band::Frame.is_frame());
        assert!(!Band::Service.is_frame() && !Band::Deferred.is_frame());
        assert_eq!(Band::Deferred.name(), "deferred");
    }
}
