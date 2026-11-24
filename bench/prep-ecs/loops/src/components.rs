//! The components of the loads, the same types for every candidate: `Position`, `Velocity`,
//! `Health`, `Mass` (the demand also names `Flags`, which no load of the bench reads: left
//! out), and the 64 empty tags of the fragmentation (`Tag0` … `Tag63`).
//! Each derives the component trait of `bevy_ecs`; `hecs` takes any `Send + Sync + 'static`
//! type; the witnesses know them by their key ([`crate::t1::Stored`]).

use bevy_ecs::prelude::Component;

/// The step of the loops that integrate (`p += v * dt`). Its sign alternates from one pass to
/// the next, so that positions stay near their start however many passes run (see
/// [`step_of_pass`]).
pub const STEP: f32 = 1.0 / 60.0;

/// The step of pass `pass`: [`STEP`], then its opposite, in turn.
pub fn step_of_pass(pass: u64) -> f32 {
    if pass.is_multiple_of(2) { STEP } else { -STEP }
}

#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Position {
    /// `self + v * dt`, in this order of operations for every candidate: the results are the
    /// same bit for bit whatever the candidate (no operation is fused: Rust does not contract
    /// a multiplication and an addition on its own).
    #[inline(always)]
    pub fn integrated(self, v: &Velocity, dt: f32) -> Position {
        Position {
            x: self.x + v.x * dt,
            y: self.y + v.y * dt,
            z: self.z + v.z * dt,
        }
    }
}

#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct Velocity {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct Health(pub f32);

/// `Health` with the summary tick of `bevy_ecs` 0.20 (a change tick per column), for the
/// reader of A6 that skips unchanged columns; the same value as `Health`.
#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
#[component(summary_tick)]
pub struct HealthSummarised(pub f32);

#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct Mass(pub f32);

/// A world position in double precision with a rotation, the second form of B2 (`f64` × 3
/// and a quaternion), written by the witness T1 only.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PoseF64 {
    pub position: [f64; 3],
    pub rotation: [f32; 4],
}

/// An empty component of the fragmentation.
pub trait Tag: Component + Copy + Default + Send + Sync + 'static {}

/// Something done with the tag of rank `k`, typed.
pub trait TagVisitor {
    type Out;
    fn visit<T: Tag>(self, tag: T) -> Self::Out;
}

/// The number of tags.
pub const TAGS: usize = 64;

macro_rules! tags {
    ($($rank:literal => $name:ident),* $(,)?) => {
        $(
            #[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
            pub struct $name;
            impl Tag for $name {}
        )*

        /// Calls `visitor` with the tag of rank `k` (below [`TAGS`]); `None` past them.
        pub fn with_tag<V: TagVisitor>(k: usize, visitor: V) -> Option<V::Out> {
            match k {
                $($rank => Some(visitor.visit($name)),)*
                _ => None,
            }
        }
    };
}

tags!(
    0 => Tag0, 1 => Tag1, 2 => Tag2, 3 => Tag3, 4 => Tag4, 5 => Tag5, 6 => Tag6, 7 => Tag7,
    8 => Tag8, 9 => Tag9, 10 => Tag10, 11 => Tag11, 12 => Tag12, 13 => Tag13, 14 => Tag14,
    15 => Tag15, 16 => Tag16, 17 => Tag17, 18 => Tag18, 19 => Tag19, 20 => Tag20, 21 => Tag21,
    22 => Tag22, 23 => Tag23, 24 => Tag24, 25 => Tag25, 26 => Tag26, 27 => Tag27, 28 => Tag28,
    29 => Tag29, 30 => Tag30, 31 => Tag31, 32 => Tag32, 33 => Tag33, 34 => Tag34, 35 => Tag35,
    36 => Tag36, 37 => Tag37, 38 => Tag38, 39 => Tag39, 40 => Tag40, 41 => Tag41, 42 => Tag42,
    43 => Tag43, 44 => Tag44, 45 => Tag45, 46 => Tag46, 47 => Tag47, 48 => Tag48, 49 => Tag49,
    50 => Tag50, 51 => Tag51, 52 => Tag52, 53 => Tag53, 54 => Tag54, 55 => Tag55, 56 => Tag56,
    57 => Tag57, 58 => Tag58, 59 => Tag59, 60 => Tag60, 61 => Tag61, 62 => Tag62, 63 => Tag63,
);

#[cfg(test)]
mod tests {
    use super::*;

    struct Size;
    impl TagVisitor for Size {
        type Out = usize;
        fn visit<T: Tag>(self, _: T) -> usize {
            size_of::<T>()
        }
    }

    #[test]
    fn every_tag_is_empty_and_reachable() {
        for k in 0..TAGS {
            assert_eq!(with_tag(k, Size), Some(0), "tag {k}");
        }
        assert_eq!(with_tag(TAGS, Size), None);
    }

    #[test]
    fn the_step_alternates() {
        assert_eq!(step_of_pass(0), STEP);
        assert_eq!(step_of_pass(1), -STEP);
        assert_eq!(step_of_pass(2), STEP);
    }
}
