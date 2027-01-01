//! A document read, resolved and planned for a world, as a loading hands it to its track.
//! Taken by its path by each test file that projects a document.

use std::sync::Arc;

use t3dd_base::test_support::Outcome;
use t3dd_ecs::World;
use t3dd_scene::compose::{Resolution, ResolveContext, ResolveLimits, Resolver};
use t3dd_scene::load::LoadReport;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::project::{
    FillOrder, FillStep, PlanOptions, PreparedProjection, ProjectionOptions, ProjectionPlan,
    ProjectionSources, TrackWork,
};

use t3dd_scene::test_support::open_document;

/// `text` read, resolved and planned for `world`, without a job: what a loading gives its
/// track.
pub fn prepared(
    text: &str,
    world: &World,
    options: ProjectionOptions,
) -> Outcome<Box<PreparedProjection>> {
    let types = world.types().clone();
    let migrations = MigrationRegistry::new();
    let (document, _) = open_document(text, &types, &migrations)?;
    let key = document.key().ok_or("a document without identity")?;
    let sources = ProjectionSources::new(document);
    let mut resolution = Resolution::new();
    Resolver::new().resolve(
        key,
        &ResolveContext {
            sources: &sources,
            types: &types,
            migrations: &migrations,
            limits: ResolveLimits::default(),
            expanded: &[],
            delta: None,
        },
        &mut resolution,
    )?;
    let mut plan = ProjectionPlan::new();
    plan.prepare(
        &resolution,
        &sources,
        &types,
        PlanOptions {
            identities: options.identities,
            roots: None,
            projected: None,
        },
    )?;
    Ok(Box::new(PreparedProjection {
        document: key,
        sources: Arc::new(sources),
        resolution,
        plan,
        types: Arc::new(types),
        options,
        roots: Vec::new(),
        projected: None,
        revision: None,
        report: LoadReport::default(),
    }))
}

/// `order` filled on the thread of the test as far as its handles go, as the job of the filling
/// would: the work its track receives; `None` while it waits for more handles.
#[must_use]
pub fn filled(order: FillOrder) -> Option<TrackWork> {
    match order.advance(&mut || false) {
        FillStep::Ended(work) => Some(work),
        FillStep::Yielded(_) | FillStep::Parked => None,
    }
}
