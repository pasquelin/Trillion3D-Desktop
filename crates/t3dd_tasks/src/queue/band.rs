//! The four bands of priority, the same for every queue of the engine (§3.6).

/// Fixed (structure): a band of priority, numbered by its place in every table kept per band.
/// Every participant takes the highest band that has work first: the priority before the
/// locality.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum Band {
    /// On the path from the input to the image: steps marked urgent.
    Urgent = 0,
    /// The other nodes of the graphs of a frame.
    Frame = 1,
    /// Service without a world: the journal, the pressure, the topology, the timers.
    Service = 2,
    /// Background work: commands, tools, loading.
    Deferred = 3,
}

impl Band {
    /// Fixed (structure): the bands, from the highest to the lowest: the order a participant
    /// takes them in.
    pub const ALL: [Band; 4] = [Self::Urgent, Self::Frame, Self::Service, Self::Deferred];

    /// The number of bands: an invariant of the structure of the masks and of the order of
    /// taking (§9, constants).
    pub const COUNT: usize = Self::ALL.len();

    /// The place of the band in `ALL`: its number.
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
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
        t3dd_base::test_support::lists_every_variant(Band::Urgent, &Band::ALL, |band| match band {
            Band::Urgent => Some(Band::Frame),
            Band::Frame => Some(Band::Service),
            Band::Service => Some(Band::Deferred),
            Band::Deferred => None,
        });
        // The chain says the list is whole; its place is the number `index` reads.
        for (at, band) in Band::ALL.iter().enumerate() {
            assert_eq!(band.index(), at);
        }
        assert!(Band::Urgent.is_frame() && Band::Frame.is_frame());
        assert!(!Band::Service.is_frame() && !Band::Deferred.is_frame());
        assert_eq!(Band::Deferred.name(), "deferred");
    }
}
