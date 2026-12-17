//! A document read, resolved and planned for a world, as a loading hands it to its track.
//! Taken by its path by each test file that projects a document (`documents.rs` beside it).

use std::sync::Arc;

use t3dd_base::test_support::Outcome;
use t3dd_ecs::World;
use t3dd_scene::compose::{Resolution, ResolveContext, ResolveLimits, Resolver};
use t3dd_scene::load::LoadReport;
use t3dd_scene::migrate::MigrationRegistry;
use t3dd_scene::project::{
    PlanOptions, PreparedProjection, ProjectionOptions, ProjectionPlan, ProjectionSources,
};

use super::documents::open_document;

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
