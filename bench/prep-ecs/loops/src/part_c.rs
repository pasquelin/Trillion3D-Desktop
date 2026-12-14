//! Part C: world positions in double precision, one column of `glam::DVec3` (one record per
//! row) or three columns of `f64` (one per coordinate), and `glam::Vec3` in single precision
//! for comparison. One thread. The conversion relative to the camera is `prep-maths` M9's, not
//! measured here.

use crate::components::step_of_pass;
use crate::data::Population;
use crate::fields;
use crate::kernel::{Case, Metric, sampled_ranks, simple};
use glam::{DVec3, Vec3};
use serde_json::json;
use std::hint::black_box;

/// The forms of the positions.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layout {
    /// One column of `DVec3`: x, y, z of a row together.
    OneColumn,
    /// Three columns of `f64`.
    ThreeColumns,
    /// One column of `Vec3`, single precision.
    SingleF32,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::OneColumn, Layout::ThreeColumns, Layout::SingleF32];

    fn name(self) -> &'static str {
        match self {
            Layout::OneColumn => fields::DVEC3_ONE_COLUMN,
            Layout::ThreeColumns => fields::F64_THREE_COLUMNS,
            Layout::SingleF32 => fields::VEC3_F32,
        }
    }
}

/// The positions of a load in one form, and the velocities in single precision.
struct Positions {
    one: Vec<DVec3>,
    x: Vec<f64>,
    y: Vec<f64>,
    z: Vec<f64>,
    single: Vec<Vec3>,
    velocities: Vec<Vec3>,
    out: Vec<f64>,
    count: usize,
}

impl Positions {
    fn new(pop: &Population, layout: Layout, with_out: bool) -> Positions {
        let (ps, n) = (&pop.positions, pop.len());
        let (mut one, mut x, mut y, mut z, mut single) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        match layout {
            Layout::OneColumn => {
                one = ps
                    .iter()
                    .map(|p| DVec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)))
                    .collect()
            }
            Layout::ThreeColumns => {
                x = ps.iter().map(|p| f64::from(p.x)).collect();
                y = ps.iter().map(|p| f64::from(p.y)).collect();
                z = ps.iter().map(|p| f64::from(p.z)).collect();
            }
            Layout::SingleF32 => single = ps.iter().map(|p| Vec3::new(p.x, p.y, p.z)).collect(),
        }
        Positions {
            one,
            x,
            y,
            z,
            single,
            velocities: pop
                .velocities
                .iter()
                .map(|v| Vec3::new(v.x, v.y, v.z))
                .collect(),
            out: if with_out {
                vec![f64::NAN; 3 * n]
            } else {
                Vec::new()
            },
            count: 0,
        }
    }

    /// The position of row `i`, widened.
    fn at(&self, layout: Layout, i: usize) -> Option<DVec3> {
        Some(match layout {
            Layout::OneColumn => *self.one.get(i)?,
            Layout::ThreeColumns => DVec3::new(*self.x.get(i)?, *self.y.get(i)?, *self.z.get(i)?),
            Layout::SingleF32 => self.single.get(i)?.as_dvec3(),
        })
    }
}

/// The point of C2, and the distance under which a position counts (settings of the command).
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub point: [f64; 3],
    pub radius: f64,
}

impl Near {
    fn radius_squared(self) -> f64 {
        self.radius * self.radius
    }

    /// The positions of `pop` near the point, counted from the drawn positions directly, in
    /// the precision of `layout`: what C2 must find, known without its loops.
    fn expected(self, pop: &Population, layout: Layout) -> usize {
        let [cx, cy, cz] = self.point;
        let r2 = self.radius_squared();
        pop.positions
            .iter()
            .filter(|p| {
                if layout == Layout::SingleF32 {
                    // Narrowed on purpose: the comparison in single precision.
                    let (dx, dy, dz) = (p.x - cx as f32, p.y - cy as f32, p.z - cz as f32);
                    dx * dx + dy * dy + dz * dz < r2 as f32
                } else {
                    let (dx, dy, dz) = (
                        f64::from(p.x) - cx,
                        f64::from(p.y) - cy,
                        f64::from(p.z) - cz,
                    );
                    dx * dx + dy * dy + dz * dz < r2
                }
            })
            .count()
    }
}

fn integrate(s: &mut Positions, layout: Layout, dt: f32) {
    match layout {
        Layout::OneColumn => {
            let dt = f64::from(dt);
            for (p, v) in s.one.iter_mut().zip(&s.velocities) {
                *p += v.as_dvec3() * dt;
            }
        }
        Layout::ThreeColumns => {
            let dt = f64::from(dt);
            for (((x, y), z), v) in
                s.x.iter_mut()
                    .zip(s.y.iter_mut())
                    .zip(s.z.iter_mut())
                    .zip(&s.velocities)
            {
                *x += f64::from(v.x) * dt;
                *y += f64::from(v.y) * dt;
                *z += f64::from(v.z) * dt;
            }
        }
        Layout::SingleF32 => {
            for (p, v) in s.single.iter_mut().zip(&s.velocities) {
                *p += *v * dt;
            }
        }
    }
}

fn count_near(s: &Positions, layout: Layout, near: Near) -> usize {
    let (c, r2) = (DVec3::from_array(near.point), near.radius_squared());
    match layout {
        Layout::OneColumn => s
            .one
            .iter()
            .filter(|p| (**p - c).length_squared() < r2)
            .count(),
        Layout::ThreeColumns => {
            s.x.iter()
                .zip(&s.y)
                .zip(&s.z)
                .filter(|((x, y), z)| {
                    let (dx, dy, dz) = (**x - c.x, **y - c.y, **z - c.z);
                    dx * dx + dy * dy + dz * dz < r2
                })
                .count()
        }
        Layout::SingleF32 => {
            // Narrowed on purpose: the comparison in single precision.
            let (c, r) = (c.as_vec3(), r2 as f32);
            s.single
                .iter()
                .filter(|p| (**p - c).length_squared() < r)
                .count()
        }
    }
}

fn extract(s: &mut Positions, layout: Layout) {
    match layout {
        Layout::OneColumn => {
            for (o, p) in s.out.as_chunks_mut::<3>().0.iter_mut().zip(&s.one) {
                o.copy_from_slice(&p.to_array());
            }
        }
        Layout::ThreeColumns => {
            for (((o, x), y), z) in s
                .out
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(&s.x)
                .zip(&s.y)
                .zip(&s.z)
            {
                o[0] = *x;
                o[1] = *y;
                o[2] = *z;
            }
        }
        Layout::SingleF32 => {
            for (o, p) in s.out.as_chunks_mut::<3>().0.iter_mut().zip(&s.single) {
                o.copy_from_slice(&p.as_dvec3().to_array());
            }
        }
    }
}

/// The cases of loop `op` (`C1`, `C2` or `C3`) at `n` positions; `near`, the point and the
/// distance of C2.
pub fn cases(op: &'static str, n: usize, seed: u64, near: Near) -> Result<Vec<Case>, String> {
    let pop = Population::draw(n, seed, fields::C);
    let mut cases = Vec::new();
    for layout in Layout::ALL {
        let state = Positions::new(&pop, layout, op == fields::C3);
        let kernel = match op {
            fields::C1 => {
                let start: Vec<(usize, DVec3, Vec3)> = sampled_ranks(n)
                    .filter_map(|i| Some((i, state.at(layout, i)?, *state.velocities.get(i)?)))
                    .collect();
                simple(
                    state,
                    Metric::new(fields::PASS, "position", n),
                    move |s, dt| {
                        integrate(s, layout, dt);
                        black_box(&mut *s);
                        true
                    },
                    move |s, passes| {
                        for &(i, p0, v) in &start {
                            let mut e = p0;
                            let mut e32 = p0.as_vec3();
                            for pass in 0..passes {
                                let dt = step_of_pass(pass);
                                e += v.as_dvec3() * f64::from(dt);
                                e32 += v * dt;
                            }
                            let expected = if layout == Layout::SingleF32 {
                                e32.as_dvec3()
                            } else {
                                e
                            };
                            if s.at(layout, i) != Some(expected) {
                                return Err(format!(
                                    "position {i}: {:?}, expected {expected:?}",
                                    s.at(layout, i)
                                ));
                            }
                        }
                        Ok(())
                    },
                )
            }
            fields::C2 => {
                let expected = near.expected(&pop, layout);
                simple(
                    state,
                    Metric::new(fields::PASS, "position", n),
                    move |s, _| {
                        s.count = black_box(count_near(black_box(&*s), layout, near));
                        true
                    },
                    move |s, _| {
                        if s.count == expected {
                            Ok(())
                        } else {
                            Err(format!("{} counted, expected {expected}", s.count))
                        }
                    },
                )
            }
            fields::C3 => simple(
                state,
                Metric::new(fields::PASS, "position", n),
                move |s, _| {
                    extract(s, layout);
                    black_box(&mut s.out);
                    true
                },
                move |s, _| {
                    for (i, row) in s.out.as_chunks::<3>().0.iter().enumerate() {
                        if Some(DVec3::from_array(*row)) != s.at(layout, i) {
                            return Err(format!("row {i} not extracted"));
                        }
                    }
                    Ok(())
                },
            ),
            other => return Err(format!("part C has no loop {other}")),
        };
        cases.push(Case {
            part: fields::C,
            op,
            n,
            candidate: fields::GLAM,
            form: layout.name().to_owned(),
            how: "reference loop with glam 0.34.3 types (or plain f64 for the three columns)",
            config: json!({
                "layout": layout.name(),
                "velocity": "glam::Vec3, single precision",
                fields::C2_POINT: near.point,
                fields::C2_RADIUS: near.radius,
            }),
            kernel,
            classes: None,
        });
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_loop_and_layout_checks() {
        let near = Near {
            point: [100.0, -200.0, 300.0],
            radius: 800.0,
        };
        for op in ["C1", "C2", "C3"] {
            let cases = cases(op, 640, 3, near);
            assert!(cases.is_ok());
            for mut case in cases.unwrap_or_default() {
                let mut times = [Duration::ZERO];
                case.kernel.run(3, &mut times);
                let checked = case.kernel.check();
                assert!(checked.is_ok(), "{}: {checked:?}", case.id());
            }
        }
    }
}
