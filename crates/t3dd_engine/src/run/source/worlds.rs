//! The facade's side of the graphs of steps of the worlds other than the main one
//! (`docs/design/core.md` amendment 52 point 3): a recipe of a world node S3 built is taken
//! once the host is home and compiled off the frame, one at a time; its end is taken by the lot
//! of the main track, which the bit `WORLD_COMPILED` asks; its graphs are carried to the lot of
//! their own track, and their fate — in force, refused, dropped — is told to the host when it is
//! home, kept until then.

use std::sync::Arc;

use t3dd_base::{ErrorCode, TrackId};
use t3dd_collections::BoundedQueue;
use t3dd_frame::conductor::{ServiceBundle, ServiceDemand};
use t3dd_frame::service::CompiledTrackGraphs;
use t3dd_module::{ModuleBoard, ModuleDemand, ModuleHost, RecipeId, WorldRecipe};
use t3dd_tasks::TaskTraits;

use super::{BINDING_REFUSED, FacadeServices, ONE_PLACE, RecipeCompiler, Refusal};

/// How a compilation of the graph of steps of a world ended: always one of these.
enum WorldEnd {
    /// Its graphs.
    Graphs(CompiledTrackGraphs),
    /// The compilation was refused, or panicked (`task.job_panicked`).
    Refused(ErrorCode),
    /// Nothing to compile: no recipe was waiting.
    Nothing,
}

/// The end of a compilation of the graph of steps of a world, with its recipe, given back to
/// the host.
pub(super) struct WorldCompiled {
    recipe: Option<WorldRecipe>,
    end: WorldEnd,
}

/// What the host is told of the graphs of a world, kept while it is lent.
#[derive(Clone, Copy, Debug)]
enum WorldFate {
    InForce(RecipeId),
    Refused(RecipeId, ErrorCode),
    Dropped(RecipeId),
}

/// The graphs of a world, waiting for a lot of its track, or carried by its lot out.
struct WorldGraphs {
    track: TrackId,
    recipe: RecipeId,
    /// The graphs to carry; `None` while the lot of the track carries them.
    graphs: Option<Box<CompiledTrackGraphs>>,
    /// Carried again after a binding refused: a second refusal is a failure.
    again: bool,
    /// Back with their mode of authority, unbound: carried again at each lot of the track, never
    /// asking one (the conductor tries the track again).
    mode_kept: bool,
}

/// What the facade holds of the graphs of the worlds other than the main one.
pub(super) struct WorldCarry {
    /// The recipe taken from the host, waiting for its compilation: a post refused leaves it
    /// here, posted again at a later return.
    next: Arc<BoundedQueue<WorldRecipe>>,
    /// The end of the compilation in flight, posted by its job.
    compiled: Arc<BoundedQueue<WorldCompiled>>,
    /// A compilation is in flight, until its end is taken.
    compiling: bool,
    /// The graphs to carry or carried, by track.
    graphs: Vec<WorldGraphs>,
    /// What the host is to be told once home.
    fates: Vec<WorldFate>,
}

impl WorldCarry {
    pub(super) fn new() -> Self {
        Self {
            next: Arc::new(BoundedQueue::new(ONE_PLACE)),
            compiled: Arc::new(BoundedQueue::new(ONE_PLACE)),
            compiling: false,
            graphs: Vec::new(),
            fates: Vec::new(),
        }
    }

    /// What a lot of `track`, a track other than the main one, is asked for: `GRAPHS` when
    /// graphs wait for it, except those kept for a mode of authority. A test of a list, empty
    /// at rest.
    pub(super) fn pending(&self, track: TrackId) -> ServiceDemand {
        if self
            .graphs
            .iter()
            .any(|held| held.track == track && held.graphs.is_some() && !held.mode_kept)
        {
            ServiceDemand::GRAPHS
        } else {
            ServiceDemand::NONE
        }
    }

    /// The lot of `track`, a track other than the main one, carries the graphs that wait for it.
    pub(super) fn take(&mut self, bundle: &mut ServiceBundle) {
        if let Some(held) = self
            .graphs
            .iter_mut()
            .find(|held| held.track == bundle.track && held.graphs.is_some())
        {
            bundle.graphs = held.graphs.take();
        }
    }
}

/// The compilation of a recipe of a world, posted as a job of the background: it takes the
/// recipe from its place, so that a post refused leaves it there.
struct WorldJob {
    recipes: Arc<RecipeCompiler>,
    next: Arc<BoundedQueue<WorldRecipe>>,
    out: Arc<BoundedQueue<WorldCompiled>>,
    board: Arc<ModuleBoard>,
}

/// What a compilation of a world holds while it runs: at whatever end — its end, or a panic
/// that unwinds —, the end is posted with the recipe (a recipe taken and no end written:
/// `task.job_panicked`), and `WORLD_COMPILED` is raised.
struct WorldHold<'a> {
    job: &'a WorldJob,
    recipe: Option<WorldRecipe>,
    end: Option<WorldEnd>,
}

impl Drop for WorldHold<'_> {
    fn drop(&mut self) {
        let end = self.end.take().unwrap_or(match self.recipe {
            Some(_) => WorldEnd::Refused(t3dd_tasks::codes::JOB_PANICKED),
            None => WorldEnd::Nothing,
        });
        let compiled = WorldCompiled {
            recipe: self.recipe.take(),
            end,
        };
        // One compilation in flight: its place is free. Were it not, the last end wins.
        crate::run::put_last(&self.job.out, compiled);
        self.job.board.raise(ModuleDemand::WORLD_COMPILED);
    }
}

/// The body of a compilation of a world: the recipe taken, compiled, posted back with its end.
fn world_body(job: &WorldJob) {
    let mut hold = WorldHold {
        job,
        recipe: job.next.pop(),
        end: None,
    };
    let Some(recipe) = hold.recipe.as_ref() else {
        hold.end = Some(WorldEnd::Nothing);
        return;
    };
    let end = match job.recipes.compile_world(recipe) {
        Ok(graphs) => WorldEnd::Graphs(graphs),
        Err(refused) => WorldEnd::Refused(refused.code),
    };
    hold.end = Some(end);
}

impl FacadeServices {
    /// Posts the compilation of the recipe of a world node S3 built, when none is in flight,
    /// never once the stop began: the recipe that waits after a post refused first, else one
    /// the host, at home, gives.
    pub(super) fn post_world_recipe(&mut self) {
        if self.stopping || self.worlds.compiling {
            return;
        }
        if self.worlds.next.is_empty() {
            let Some(recipe) = self
                .host
                .as_deref_mut()
                .and_then(ModuleHost::take_world_recipe)
            else {
                return;
            };
            // The place is empty: the push is taken.
            let _ = self.worlds.next.push(recipe);
        }
        let job = WorldJob {
            recipes: Arc::clone(&self.recipes),
            next: Arc::clone(&self.worlds.next),
            out: Arc::clone(&self.worlds.compiled),
            board: Arc::clone(&self.board),
        };
        // A person waits for the value written: the waited workers, as the graphs of the modules.
        let posted = self.post(
            TaskTraits {
                waited: true,
                ..TaskTraits::default()
            },
            Box::new(move |_context| world_body(&job)),
        );
        match posted {
            Ok(_) => {
                self.worlds.compiling = true;
                self.timers_refused = 0;
            }
            Err(refused) => self.after_refusal(
                Refusal::of(&refused),
                &refused,
                "the compilation of the graph of steps of a world",
            ),
        }
    }

    /// The lot of the main track takes the end of a compilation of a world, the host at home:
    /// the recipe goes back to the host; graphs wait for the lot of their track, replacing
    /// graphs of that track still waiting, which are dropped; a refusal is told.
    pub(super) fn take_world_compiled(&mut self) {
        let Some(compiled) = self.worlds.compiled.pop() else {
            return;
        };
        self.worlds.compiling = false;
        let Some(recipe) = compiled.recipe else {
            return;
        };
        let (track, id) = (recipe.track(), recipe.id());
        if let Some(host) = self.host.as_deref_mut() {
            host.world_recipe_back(recipe);
        }
        match compiled.end {
            WorldEnd::Graphs(graphs) => {
                let waiting = self
                    .worlds
                    .graphs
                    .iter_mut()
                    .find(|held| held.track == track && held.graphs.is_some());
                let fresh = WorldGraphs {
                    track,
                    recipe: id,
                    graphs: Some(Box::new(graphs)),
                    again: false,
                    mode_kept: false,
                };
                match waiting {
                    Some(older) => {
                        let dropped = older.recipe;
                        *older = fresh;
                        self.tell_world(WorldFate::Dropped(dropped));
                    }
                    None => self.worlds.graphs.push(fresh),
                }
            }
            WorldEnd::Refused(code) => self.tell_world(WorldFate::Refused(id, code)),
            WorldEnd::Nothing => {}
        }
    }

    /// The graph of steps the lot of `track`, a track other than the main one, carried is
    /// installed: in force.
    pub(super) fn world_installed(&mut self, track: TrackId) {
        if let Some(at) = self.carried_world(track) {
            let held = self.worlds.graphs.swap_remove(at);
            self.tell_world(WorldFate::InForce(held.recipe));
        }
    }

    /// Takes back what the lot of `bundle`, of a track other than the main one, left of the
    /// graphs it carried: an installation refused is a failure; graphs back with their mode
    /// of authority were not bound, carried again at each lot of the track; others back were
    /// refused at their binding, carried again once, then said refused. Graphs left behind
    /// newer graphs of the track are dropped.
    pub(super) fn world_back(&mut self, bundle: &mut ServiceBundle) {
        let Some(at) = self.carried_world(bundle.track) else {
            return;
        };
        let refused_install = bundle.step_graph_refused.take().map(|refused| refused.code);
        let left = bundle.graphs.take().filter(|graphs| !graphs.is_empty());
        let recipe = self.worlds.graphs[at].recipe;
        let track = bundle.track;
        let newer = |graphs: &[WorldGraphs]| {
            graphs
                .iter()
                .any(|held| held.track == track && held.graphs.is_some())
        };
        let fate = match (refused_install, left) {
            (Some(code), _) => Some(WorldFate::Refused(recipe, code)),
            (None, None) => None,
            (None, Some(_)) if newer(&self.worlds.graphs) => Some(WorldFate::Dropped(recipe)),
            (None, Some(left)) => {
                let held = &mut self.worlds.graphs[at];
                if left.authority.is_some() {
                    held.mode_kept = true;
                    held.graphs = Some(left);
                    return;
                }
                if !held.again {
                    held.again = true;
                    held.graphs = Some(left);
                    return;
                }
                Some(WorldFate::Refused(recipe, BINDING_REFUSED))
            }
        };
        self.worlds.graphs.swap_remove(at);
        if let Some(fate) = fate {
            self.tell_world(fate);
        }
    }

    /// The host is back: what it was to be told of the graphs of the worlds, in order.
    pub(super) fn tell_world_fates(&mut self) {
        let Some(host) = self.host.as_deref_mut() else {
            return;
        };
        for fate in self.worlds.fates.drain(..) {
            apply_fate(host, fate);
        }
    }

    /// Tells the host `fate` when it is home; kept for its return otherwise.
    fn tell_world(&mut self, fate: WorldFate) {
        match self.host.as_deref_mut() {
            Some(host) => apply_fate(host, fate),
            None => self.worlds.fates.push(fate),
        }
    }

    /// The place of the graphs the lot of `track` carries.
    fn carried_world(&self, track: TrackId) -> Option<usize> {
        self.worlds
            .graphs
            .iter()
            .position(|held| held.track == track && held.graphs.is_none())
    }
}

/// What `fate` tells the host.
fn apply_fate(host: &mut ModuleHost, fate: WorldFate) {
    match fate {
        WorldFate::InForce(recipe) => host.world_recipe_in_force(recipe),
        WorldFate::Refused(recipe, code) => host.world_recipe_refused(recipe, code),
        WorldFate::Dropped(recipe) => host.world_recipe_dropped(recipe),
    }
}
