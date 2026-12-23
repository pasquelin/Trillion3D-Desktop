//! The variants of a recipe, their count before anything is compiled, and what an axis costs
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.5).
//!
//! **The word of the values.** Each axis takes the bits its values need, from the lowest, in the
//! order of the manifest. A recipe that has an axis `program` or `constant` which does not change
//! the interface gets one axis more, [`BRANCHING_AXIS`], last: 0 for the specialized variants, 1
//! for the variant with branches. The two so never share one word of values, and a caller who packs
//! only its own axes always names a specialized variant.
//!
//! **The variants**: every value of the axes `program` and `constant`, one program each (a
//! `constant` is developed as a `program` until the lot of the constants by API); an axis `branch`
//! makes none, its value is read when the shader runs. Then one variant with branches per value of
//! the axes that change the interface.

use std::collections::BTreeMap;

use t3dd_shader_package::format::{AXIS_VALUE_BITS, Axis, AxisKindRecord};

use crate::BuildError;
use crate::codes::{BUDGET_EXCEEDED, MANIFEST_INVALID};
use crate::manifest::{AxisDecl, Manifest, RecipeSource};

/// Fixed (math): the values of an axis at the least, those of a yes or no.
pub(crate) const LEAST_VALUES: u32 = 2;

/// Fixed (format): the name of the axis the build adds to a recipe that has a variant with
/// branches beside specialized ones.
pub const BRANCHING_AXIS: &str = "with_branches";

/// Whether a shipped game may draw the variant `variant` of `recipe`: a value left out leaves out
/// each variant developed for it, never the one with branches, which serves the others too.
pub(crate) fn is_shipped(recipe: &RecipeSource, variant: &VariantPlan) -> bool {
    let left_out = |(axis, used): (&AxisDecl, &AxisUse)| match used {
        AxisUse::Value(value) => axis.development_only.contains(value),
        AxisUse::Runtime => false,
    };
    !recipe.development_only && !recipe.axes.iter().zip(&variant.axes).any(left_out)
}

/// How an axis is given to the compiler, for one variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AxisUse {
    /// Developed: this value.
    Value(u32),
    /// Read when the shader runs, in the field of the pushed data that has the name of the axis.
    Runtime,
}

/// A variant to compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantPlan {
    /// Its values, packed.
    pub values: u64,
    /// How each axis of the recipe is given, in the order of the manifest.
    pub axes: Vec<AxisUse>,
    /// Whether it is a variant with branches.
    pub branching: bool,
}

/// The variants of a recipe, in ascending order of their values.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipePlan {
    /// Its axes as the package writes them, the one the build adds last.
    pub axes: Vec<Axis>,
    /// Its variants.
    pub variants: Vec<VariantPlan>,
    /// The rank of the variant the others fall back on: the first a shipped game draws, among those
    /// with branches when there are some; the first of these when none is shipped.
    pub branching: usize,
}

/// The bits the values of an axis need: one at least.
fn bits_of(values: u32) -> u32 {
    (u32::BITS - values.saturating_sub(1).leading_zeros()).max(1)
}

/// The count of the variants the axes `kept` make, each value of each: the product of their
/// values, capped.
fn product(axes: &[AxisDecl], kept: impl Fn(&AxisDecl) -> bool) -> u64 {
    axes.iter()
        .filter(|axis| kept(axis))
        .fold(1, |count: u64, axis| {
            count.saturating_mul(u64::from(axis.values))
        })
}

/// Whether the axis is developed, one program per value.
fn developed(axis: &AxisDecl) -> bool {
    axis.kind != AxisKindRecord::Branch
}

/// Whether the recipe has a variant with branches beside its specialized ones.
fn has_branching(axes: &[AxisDecl]) -> bool {
    axes.iter()
        .any(|axis| developed(axis) && !axis.changes_interface)
}

/// The count of the pipelines of `recipe`, reckoned before any of them is made.
pub fn pipeline_count(axes: &[AxisDecl]) -> u64 {
    let specialized = product(axes, developed);
    if has_branching(axes) {
        specialized.saturating_add(product(axes, |axis| axis.changes_interface))
    } else {
        specialized
    }
}

/// The variants of `recipe`, of the manifest said `shown`. Their count is that of
/// [`pipeline_count`], which the budget bounds first ([`check_budgets`]).
///
/// # Errors
///
/// `shader_build.manifest_invalid` when its axes need more than the word of the values holds.
pub fn plan(recipe: &RecipeSource, shown: &str) -> Result<RecipePlan, BuildError> {
    let branching_axis = has_branching(&recipe.axes).then(|| AxisDecl {
        name: BRANCHING_AXIS.to_owned(),
        values: LEAST_VALUES,
        kind: AxisKindRecord::Program,
        changes_interface: false,
        development_only: Vec::new(),
    });
    let mut first_bit = 0_u32;
    let mut axes = Vec::with_capacity(recipe.axes.len() + 1);
    for axis in recipe.axes.iter().chain(&branching_axis) {
        let bits = bits_of(axis.values);
        if first_bit + bits > AXIS_VALUE_BITS {
            return Err(BuildError::new(
                MANIFEST_INVALID,
                format!(
                    "the axes of the recipe `{}` need more than the {AXIS_VALUE_BITS} bits of the \
                     values of a variant",
                    recipe.name
                ),
            )
            .at(shown, recipe.line));
        }
        axes.push(Axis {
            name: axis.name.clone(),
            values: axis.values,
            kind: axis.kind,
            first_bit: u8::try_from(first_bit).unwrap_or(u8::MAX),
            bits: u8::try_from(bits).unwrap_or(u8::MAX),
            changes_interface: axis.changes_interface,
        });
        first_bit += bits;
    }
    let mut variants = walk(&recipe.axes, &axes, false);
    if let Some(added) = branching_axis.as_ref().and(axes.last()) {
        let with_branches = 1_u64 << added.first_bit;
        variants.extend(
            walk(&recipe.axes, &axes, true)
                .into_iter()
                .map(|variant| VariantPlan {
                    values: variant.values | with_branches,
                    ..variant
                }),
        );
    }
    variants.sort_unstable_by_key(|variant| variant.values);
    // Every variant falls back on this one: a shipped game creates it with the first it draws.
    let fallback = |shipped: bool| {
        variants.iter().position(|variant| {
            variant.branching == branching_axis.is_some()
                && (!shipped || is_shipped(recipe, variant))
        })
    };
    let branching = fallback(true).or_else(|| fallback(false)).unwrap_or(0);
    Ok(RecipePlan {
        axes,
        variants,
        branching,
    })
}

/// Every variant of `declared`, whose bits are those of `packed`: with `branching`, only the axes
/// that change the interface are developed, the others read when the shader runs.
fn walk(declared: &[AxisDecl], packed: &[Axis], branching: bool) -> Vec<VariantPlan> {
    let mut variants = vec![VariantPlan {
        values: 0,
        axes: Vec::with_capacity(declared.len()),
        branching,
    }];
    for (axis, place) in declared.iter().zip(packed) {
        if !developed(axis) || (branching && !axis.changes_interface) {
            for variant in &mut variants {
                variant.axes.push(AxisUse::Runtime);
            }
            continue;
        }
        variants = variants
            .iter()
            .flat_map(|before| {
                (0..axis.values).map(|value| {
                    let mut variant = before.clone();
                    variant.values |= u64::from(value) << place.first_bit;
                    variant.axes.push(AxisUse::Value(value));
                    variant
                })
            })
            .collect();
    }
    variants
}

/// The most programs of a source and pipelines of a recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budgets {
    /// `shader_build.budget.programs_per_source`.
    pub programs_per_source: u32,
    /// `shader_build.budget.pipelines_per_recipe`.
    pub pipelines_per_recipe: u32,
}

/// The programs each source of `manifest` makes: one per entry point and variant of the recipes
/// that take it, reckoned before any is compiled.
pub fn programs_per_source(manifest: &Manifest) -> BTreeMap<&str, u64> {
    let mut programs = BTreeMap::new();
    for recipe in &manifest.recipes {
        let pipelines = pipeline_count(&recipe.axes);
        for entry in &recipe.entries {
            let count: &mut u64 = programs.entry(entry.source.as_str()).or_default();
            *count = count.saturating_add(pipelines);
        }
    }
    programs
}

/// Refuses, before anything is compiled, a recipe of more pipelines or a source of more programs
/// than its budget, naming the axis of the largest factor.
///
/// # Errors
///
/// `shader_build.budget_exceeded`.
pub fn check_budgets(manifest: &Manifest, budgets: Budgets) -> Result<(), BuildError> {
    for recipe in &manifest.recipes {
        let pipelines = pipeline_count(&recipe.axes);
        if pipelines > u64::from(budgets.pipelines_per_recipe) {
            return Err(BuildError::new(
                BUDGET_EXCEEDED,
                format!(
                    "the recipe `{}` makes {pipelines} pipelines, past the {} of \
                     `shader_build.budget.pipelines_per_recipe`{}",
                    recipe.name,
                    budgets.pipelines_per_recipe,
                    largest_factor([recipe])
                ),
            )
            .at(&*manifest.shown, recipe.line));
        }
    }
    for (source, programs) in programs_per_source(manifest) {
        if programs > u64::from(budgets.programs_per_source) {
            let owners = manifest
                .recipes
                .iter()
                .filter(|recipe| recipe.takes(source));
            return Err(BuildError::new(
                BUDGET_EXCEEDED,
                format!(
                    "the source `{source}` makes {programs} programs, past the {} of \
                     `shader_build.budget.programs_per_source`{}",
                    budgets.programs_per_source,
                    largest_factor(owners)
                ),
            )
            .at(&*manifest.shown, 0));
        }
    }
    Ok(())
}

/// What names the axis of the largest factor of `recipes`; empty when none is developed.
fn largest_factor<'r>(recipes: impl IntoIterator<Item = &'r RecipeSource>) -> String {
    recipes
        .into_iter()
        .flat_map(|recipe| recipe.axes.iter().map(move |axis| (recipe, axis)))
        .filter(|(_, axis)| developed(axis))
        .max_by_key(|(_, axis)| axis.values)
        .map(|(recipe, axis)| {
            format!(
                "; its largest factor is the axis `{}` of `{}`, x {}",
                axis.name, recipe.name, axis.values
            )
        })
        .unwrap_or_default()
}

/// What an axis costs a recipe: the programs and the pipelines without it, and with it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct AxisCost {
    /// The recipe.
    pub recipe: String,
    /// The axis.
    pub axis: String,
    /// Its kind.
    pub kind: &'static str,
    /// Whether the last package did not have it.
    pub added: bool,
    /// The programs of the recipe without the axis.
    pub programs_before: u64,
    /// Its programs with it.
    pub programs: u64,
    /// The pipelines of the recipe without the axis.
    pub pipelines_before: u64,
    /// Its pipelines with it.
    pub pipelines: u64,
}

impl AxisCost {
    /// The cost in one line: `axis x: programs x 2 (8 to 16), bounded pipelines x 2 (8 to 16)`. A
    /// factor that is not whole, that of an axis whose variants with branches count too, is said
    /// by its two counts alone.
    pub fn said(&self) -> String {
        let part = |what: &str, before: u64, after: u64| {
            if before > 0 && after.is_multiple_of(before) {
                format!("{what} x {} ({before} to {after})", after / before)
            } else {
                format!("{what} {before} to {after}")
            }
        };
        format!(
            "axis {}: {}, {}",
            self.axis,
            part("programs", self.programs_before, self.programs),
            part("bounded pipelines", self.pipelines_before, self.pipelines)
        )
    }
}

/// The word of a kind of axis.
pub(crate) fn kind_word(kind: AxisKindRecord) -> &'static str {
    match kind {
        AxisKindRecord::Program => "program",
        AxisKindRecord::Constant => "constant",
        AxisKindRecord::Branch => "branch",
    }
}

/// What each axis of `recipe` costs, against the axes `last` its recipe had in the last package
/// (`None`: the recipe was not in it).
pub fn axis_costs(recipe: &RecipeSource, last: Option<&[String]>) -> Vec<AxisCost> {
    let entries = u64::try_from(recipe.entries.len()).unwrap_or(u64::MAX);
    let pipelines = pipeline_count(&recipe.axes);
    recipe
        .axes
        .iter()
        .enumerate()
        .map(|(rank, axis)| {
            let mut without = recipe.axes.clone();
            without.remove(rank);
            let before = pipeline_count(&without);
            AxisCost {
                recipe: recipe.name.clone(),
                axis: axis.name.clone(),
                kind: kind_word(axis.kind),
                added: last.is_none_or(|names| !names.contains(&axis.name)),
                programs_before: before.saturating_mul(entries),
                programs: pipelines.saturating_mul(entries),
                pipelines_before: before,
                pipelines,
            }
        })
        .collect()
}
