//! How an entity stands in the scene: where, how it is turned, its scale; what the tools that move,
//! turn and scale make of it, and of the others chosen with it (issue 277).

use t3dd_math::transcendental::atan2_f32;
use t3dd_math::{Quat, Vec3};

use crate::numbers::AXES;
use crate::space::AXIS_DIRECTIONS;

/// Fixed (math): the smallest scale of an entity on an axis: under it, a box is too thin for its
/// faces to be told apart.
pub(crate) const SCALE_LEAST: f32 = 0.001;

/// Fixed (math): the largest scale of an entity on an axis: past it, single precision loses the
/// millimetre of a box of the scene.
pub(crate) const SCALE_MOST: f32 = 10_000.0;

/// Fixed (math): the cosine under which a turn about the axis y is a right angle (within three
/// hundredths of a degree): the turns about x and z are then one and the same.
const UPRIGHT: f32 = 5e-4;

/// What a tool, a field or a gesture changes of how an entity stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PoseWay {
    /// Where it is.
    Move,
    /// How it is turned.
    Turn,
    /// Its scale.
    Scale,
}

t3dd_base::define_choice_table!(pub(crate) PoseWay { Move, Turn, Scale });

/// How an entity stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pose {
    /// Its centre, in metres.
    pub(crate) at: Vec3,
    /// Its rotation, a unit quaternion.
    pub(crate) turn: Quat,
    /// Its scale on each of its own axes.
    pub(crate) scale: Vec3,
}

impl Pose {
    /// What `way` changes of it, as three numbers: its place in metres, its angles in degrees, its
    /// scale.
    pub(crate) fn value(self, way: PoseWay) -> Vec3 {
        match way {
            PoseWay::Move => self.at,
            PoseWay::Turn => angles_of(self.turn),
            PoseWay::Scale => self.scale,
        }
    }

    /// It, `value` given to what `way` changes ([`Self::value`]): the same exactly when `value` is
    /// what it has already.
    pub(crate) fn with(self, way: PoseWay, value: Vec3) -> Self {
        if value == self.value(way) {
            return self;
        }
        match way {
            PoseWay::Move => Self { at: value, ..self },
            PoseWay::Turn => Self {
                turn: turn_of(value),
                ..self
            },
            PoseWay::Scale => Self {
                scale: value,
                ..self
            },
        }
    }

    /// It, which stood as `from` and may have moved on by itself since, made to stand as `to`: its
    /// place goes as far as from the one to the other.
    pub(crate) fn taken(self, from: Self, to: Self) -> Self {
        let at = if self.at == from.at {
            to.at
        } else {
            self.at + (to.at - from.at)
        };
        Self { at, ..to }
    }

    /// Where this one, which stands so as the one that leads stands at `from`, goes with it `to`:
    /// as far as it, around it, or scaled about it (its own scale by as much on its own axes).
    pub(crate) fn following(self, way: PoseWay, from: Self, to: Self) -> Self {
        // Exactly where it stood once the one that leads is back: no step of undo is left.
        if from == to {
            return self;
        }
        let away = self.at - from.at;
        match way {
            PoseWay::Move => Self {
                at: self.at + (to.at - from.at),
                ..self
            },
            PoseWay::Turn => {
                let by = to.turn.mul_quat(from.turn.conjugate());
                Self {
                    at: from.at + by.rotate(away),
                    turn: by.mul_quat(self.turn).normalize(),
                    ..self
                }
            }
            PoseWay::Scale => {
                let [x, y, z] = [
                    to.scale.x / from.scale.x,
                    to.scale.y / from.scale.y,
                    to.scale.z / from.scale.z,
                ];
                let by = Vec3::new(x, y, z);
                let own = from.turn.conjugate().rotate(away);
                Self {
                    at: from.at + from.turn.rotate(own * by),
                    scale: grown(self.scale, by),
                    ..self
                }
            }
        }
    }
}

/// How a handle of the view is dragged, `way` what it changes: `slid` metres along the handle,
/// `reach` metres long (or the radius of its ring).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dragged {
    pub(crate) way: PoseWay,
    /// The axis of the handle: of the world to move or turn, of the entity to scale.
    pub(crate) axis: usize,
    pub(crate) slid: f32,
    pub(crate) reach: f32,
    /// Whether the three axes are scaled by as much.
    pub(crate) uniform: bool,
    /// What it goes by: metres, radians or a scale; freely without one.
    pub(crate) step: Option<f32>,
}

impl Pose {
    /// It, taken by a handle and dragged so. With a step, a place and a scale land on a multiple of
    /// it, a turn goes by whole steps from where it began.
    pub(crate) fn dragged(self, by: Dragged) -> Self {
        let direction = AXIS_DIRECTIONS.get(by.axis).copied();
        let (Some(direction), true) = (direction, by.slid != 0.0) else {
            return self;
        };
        let stepped = |value: f32| match by.step {
            Some(step) if step > 0.0 => (value / step).round() * step,
            _ => value,
        };
        let given = |from: Vec3, axis_to: f32| {
            let mut axes = from.to_array();
            if let Some(axis) = axes.get_mut(by.axis) {
                *axis = axis_to;
            }
            Vec3::from_array(axes)
        };
        match by.way {
            PoseWay::Move => Self {
                at: given(self.at, stepped(self.at.dot(direction) + by.slid)),
                ..self
            },
            PoseWay::Turn => {
                let angle = stepped(by.slid / by.reach);
                if angle == 0.0 {
                    return self;
                }
                Self {
                    turn: (Quat::from_axis_angle(direction, angle))
                        .mul_quat(self.turn)
                        .normalize(),
                    ..self
                }
            }
            PoseWay::Scale => {
                let was = self.scale.dot(direction);
                let least = by.step.unwrap_or(SCALE_LEAST);
                let to = stepped(was * (1.0 + by.slid / by.reach)).max(least);
                let scale = if by.uniform {
                    grown(self.scale, Vec3::splat(to / was))
                } else {
                    kept_scale(given(self.scale, to))
                };
                Self { scale, ..self }
            }
        }
    }
}

/// `scale` within what an entity may have; its own size on an axis where it is no number, as a
/// damaged file may say.
pub(crate) fn kept_scale(scale: Vec3) -> Vec3 {
    Vec3::from_array(scale.to_array().map(|by| {
        if by.is_nan() {
            1.0
        } else {
            by.clamp(SCALE_LEAST, SCALE_MOST)
        }
    }))
}

/// Fixed (math): how far from one the length of a rotation read may be, by the rounding of its
/// numbers alone.
const UNIT_SLACK: f32 = 1e-3;

/// `turn`, made of length one when a file written by hand has it otherwise; no rotation when it is
/// none.
pub(crate) fn kept_turn(turn: Quat) -> Quat {
    let length = turn.length();
    if (length - 1.0).abs() <= UNIT_SLACK {
        turn
    } else if length.is_finite() && length > UNIT_SLACK {
        turn.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// The rotation of these angles, in degrees: about the axis x of the world, then y, then z.
pub(crate) fn turn_of(degrees: Vec3) -> Quat {
    let [x, y, z] = AXIS_DIRECTIONS;
    let about = |axis: Vec3, degrees: f32| Quat::from_axis_angle(axis, degrees.to_radians());
    let turn = about(z, degrees.z)
        .mul_quat(about(y, degrees.y))
        .mul_quat(about(x, degrees.x));
    // An angle too large for its number, as a program may send one, turns nothing.
    kept_turn(turn.normalize())
}

/// The angles of the rotation `turn`, in degrees, which [`turn_of`] turns back into it.
pub(crate) fn angles_of(turn: Quat) -> Vec3 {
    let [x, y, z] = AXIS_DIRECTIONS.map(|axis| turn.rotate(axis));
    let cosine = Vec3::new(x.x, x.y, 0.0).length();
    let about_y = atan2_f32(-x.z, cosine);
    let radians = if cosine < UPRIGHT {
        // One and the same turn about x and z: told about x.
        Vec3::new(atan2_f32(-z.y, y.y), about_y, 0.0)
    } else {
        Vec3::new(atan2_f32(y.z, z.z), about_y, atan2_f32(x.y, x.x))
    };
    // Never « -0 » degrees in a field.
    Vec3::from_array(radians.to_array().map(|angle| angle.to_degrees() + 0.0))
}

/// `value`, zero on an axis where it is no number or has no end, as a damaged file or a program may
/// say.
pub(crate) fn kept_place(value: Vec3) -> Vec3 {
    Vec3::from_array(
        value
            .to_array()
            .map(|at| if at.is_finite() { at } else { 0.0 }),
    )
}

/// `scale`, each axis multiplied by that of `by`: the first axis at a bound stops them all, as far
/// on their way as it is, so that an entity scaled whole keeps its proportions.
fn grown(scale: Vec3, by: Vec3) -> Vec3 {
    let share = (scale.to_array().into_iter())
        .zip(by.to_array())
        .map(|(was, by)| {
            let asked = was * by;
            let kept = asked.clamp(SCALE_LEAST, SCALE_MOST);
            if kept == asked || by == 1.0 {
                1.0
            } else {
                (kept / was - 1.0) / (by - 1.0)
            }
        })
        .fold(1.0, f32::min);
    kept_scale(scale * (Vec3::ONE + (by - Vec3::ONE) * share))
}

/// The box of an entity as it stands in the world: its centre, half its size along its own axes,
/// and how it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Solid {
    pub(crate) at: Vec3,
    pub(crate) half: Vec3,
    pub(crate) turn: Quat,
}

impl Solid {
    /// The box of centre `at` and of half size `half`, not turned.
    #[cfg(test)]
    pub(crate) fn still(at: Vec3, half: Vec3) -> Self {
        Self {
            at,
            half,
            turn: Quat::IDENTITY,
        }
    }

    /// The directions of its own axes in the world, of length one.
    pub(crate) fn axes(self) -> [Vec3; AXES] {
        AXIS_DIRECTIONS.map(|axis| self.turn.rotate(axis))
    }

    /// Its point `share` of the way from its centre to its faces on each axis: a corner for one of
    /// its signs.
    pub(crate) fn point(self, share: Vec3) -> Vec3 {
        self.at + self.turn.rotate(share * self.half)
    }

    /// Half the size of the box along the axes of the world that holds it whole.
    pub(crate) fn reach(self) -> Vec3 {
        let [x, y, z] = self.axes();
        x.abs() * self.half.x + y.abs() * self.half.y + z.abs() * self.half.z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How an entity stands at `at`, not turned, at its size.
    fn standing(at: Vec3) -> Pose {
        Pose {
            at,
            turn: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }

    fn near(one: Vec3, other: Vec3) -> bool {
        (one - other).length() < 1e-3
    }

    /// The handle x or y of `way`, dragged by `slid` metres of 2.
    fn slid(way: PoseWay, axis: usize, slid: f32, step: Option<f32>) -> Dragged {
        Dragged {
            way,
            axis,
            slid,
            reach: 2.0,
            uniform: false,
            step,
        }
    }

    /// The angles shown make the rotation again, y upright too; the axes turn as a person reads
    /// them: 90 degrees about y take x to -z. Fault posed: the turns made in the other order.
    #[test]
    fn the_angles_of_a_rotation_make_it_again() {
        for degrees in [
            Vec3::new(30.0, -40.0, 120.0),
            Vec3::new(-170.0, 10.0, -5.0),
            Vec3::new(25.0, 90.0, 0.0),
            Vec3::new(15.0, -90.0, 40.0),
            Vec3::ZERO,
        ] {
            let turn = turn_of(degrees);
            let again = turn_of(angles_of(turn));
            for axis in AXIS_DIRECTIONS {
                let (one, other) = (turn.rotate(axis), again.rotate(axis));
                assert!(near(one, other), "{degrees:?}: {one:?} {other:?}");
            }
        }
        assert!(near(
            angles_of(turn_of(Vec3::new(30.0, -40.0, 120.0))),
            Vec3::new(30.0, -40.0, 120.0)
        ));
        assert!(near(
            turn_of(Vec3::new(0.0, 90.0, 0.0)).rotate(Vec3::X),
            -Vec3::Z
        ));
        // Near a right angle about y, each angle is still told.
        let steep = Vec3::new(10.0, 89.95, 20.0);
        let told = angles_of(turn_of(steep));
        assert!((told - steep).length() < 0.02, "{told:?}");
        // About x first, then about z: y goes to z, which z leaves.
        let both = turn_of(Vec3::new(90.0, 0.0, 90.0));
        assert!(near(both.rotate(Vec3::Y), Vec3::Z));
    }

    /// Another goes around the one that leads, or away from it, along its own axes; exactly where
    /// it stood once the one that leads is back. Fault posed: each turned about its own centre.
    #[test]
    fn another_follows_the_one_that_leads() {
        let from = standing(Vec3::X);
        let other = standing(Vec3::new(3.0, 0.0, 0.0));
        let turned = from.with(PoseWay::Turn, Vec3::new(0.0, 90.0, 0.0));
        let goes = other.following(PoseWay::Turn, from, turned);
        assert!(near(goes.at, Vec3::new(1.0, 0.0, -2.0)), "{goes:?}");
        assert!(near(goes.turn.rotate(Vec3::X), -Vec3::Z));
        let scaled = from.with(PoseWay::Scale, Vec3::new(2.0, 1.0, 1.0));
        let goes = other.following(PoseWay::Scale, from, scaled);
        assert!(near(goes.at, Vec3::new(5.0, 0.0, 0.0)), "{goes:?}");
        assert_eq!(goes.scale, Vec3::new(2.0, 1.0, 1.0));
        // A flat one that meets a bound on its way stays as flat. Fault posed: each axis stopped
        // alone.
        let flat = Pose {
            scale: Vec3::new(1.0, 0.01, 1.0),
            ..other
        };
        let small = from.with(PoseWay::Scale, Vec3::splat(0.01));
        let goes = flat.following(PoseWay::Scale, from, small);
        assert!(
            near(goes.scale * 100.0, Vec3::new(10.0, 0.1, 10.0)),
            "{goes:?}"
        );
        // Turned a quarter, its own x is along -z: what is along x of the world stays.
        let scaled = turned.with(PoseWay::Scale, Vec3::new(2.0, 1.0, 1.0));
        let goes = other.following(PoseWay::Scale, turned, scaled);
        assert!(near(goes.at, other.at), "{goes:?}");
        let odd = Pose {
            turn: turn_of(Vec3::new(11.0, 23.0, 37.0)),
            ..other
        };
        for way in PoseWay::ALL {
            assert_eq!(odd.following(way, turned, turned), odd, "{way:?}");
        }
    }

    /// A handle dragged: freely, or by steps. Fault posed: the place counted in steps from where it
    /// began, which leaves it off the grid.
    #[test]
    fn a_handle_goes_freely_or_by_steps() {
        let at = standing(Vec3::new(0.3, 1.0, 0.0));
        let to = |by: Dragged| at.dragged(by).value(by.way);
        assert!(near(
            to(slid(PoseWay::Move, 0, 0.4, None)),
            Vec3::new(0.7, 1.0, 0.0)
        ));
        assert!(near(
            to(slid(PoseWay::Move, 0, 0.4, Some(0.5))),
            Vec3::new(0.5, 1.0, 0.0)
        ));
        // One metre along a ring of radius two: half a radian.
        let free = to(slid(PoseWay::Turn, 1, 1.0, None));
        assert!(near(free, Vec3::Y * 0.5_f32.to_degrees()), "{free:?}");
        let step = 15.0_f32.to_radians();
        let stepped = to(slid(PoseWay::Turn, 1, 1.0, Some(step)));
        assert!(near(stepped, Vec3::Y * 30.0), "{stepped:?}");
        assert!(near(
            to(slid(PoseWay::Scale, 1, 1.1, None)),
            Vec3::new(1.0, 1.55, 1.0)
        ));
        assert!(near(
            to(slid(PoseWay::Scale, 1, 1.1, Some(0.25))),
            Vec3::new(1.0, 1.5, 1.0)
        ));
        // Past its centre, it keeps the least a scale may be, or one step.
        assert_eq!(to(slid(PoseWay::Scale, 0, -9.0, None)).x, SCALE_LEAST);
        assert_eq!(to(slid(PoseWay::Scale, 0, -9.0, Some(0.25))).x, 0.25);
        let whole = Dragged {
            uniform: true,
            ..slid(PoseWay::Scale, 1, 2.0, None)
        };
        assert_eq!(to(whole), Vec3::splat(2.0));
        // A flat box made as small as it may be stays flat. Fault posed: each axis stopped alone.
        let flat = Pose {
            scale: Vec3::new(1.0, 0.01, 1.0),
            ..at
        };
        let least = flat.dragged(Dragged {
            axis: 0,
            slid: -9.0,
            ..whole
        });
        assert!(
            near(least.scale * 100.0, Vec3::new(10.0, 0.1, 10.0)),
            "{least:?}"
        );
        for way in PoseWay::ALL {
            assert_eq!(
                at.dragged(slid(way, 0, 0.0, Some(0.5))),
                at,
                "not moved: as it was"
            );
        }
    }

    /// A scale of a damaged file is one an entity may have: its own size where it is no number.
    /// Fault posed: no number read as the least, which hides the entity.
    #[test]
    fn a_scale_read_is_one_an_entity_may_have() {
        let read = kept_scale(Vec3::new(f32::NAN, f32::INFINITY, -2.0));
        assert_eq!(read, Vec3::new(1.0, SCALE_MOST, SCALE_LEAST));
    }

    /// A rotation of a file written by hand is made one, or none.
    #[test]
    fn a_rotation_read_is_made_a_rotation() {
        let turn = turn_of(Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(kept_turn(turn), turn, "exactly as it was written");
        let long = Quat::from_xyzw(0.0, 3.0, 0.0, 0.0);
        assert_eq!(kept_turn(long), Quat::from_xyzw(0.0, 1.0, 0.0, 0.0));
        assert_eq!(
            kept_turn(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0)),
            Quat::IDENTITY
        );
        assert_eq!(turn_of(Vec3::splat(f32::INFINITY)), Quat::IDENTITY);
        assert_eq!(
            kept_turn(Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0)),
            Quat::IDENTITY
        );
    }
}
