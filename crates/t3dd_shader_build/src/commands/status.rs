//! What `shader_build.status` reads of the programs of the chain: each says its version, launched
//! as any compiler is, off any thread that waits.

use core::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_command::{CommandError, JobCtx};
use t3dd_process_transport::{
    RunDeadline, RunOutputs, ToolLaunch, ToolRunEnd, ToolRunId, ToolRuns,
};

use super::host::{JobWaker, refusal, serving};
use super::views::ToolRow;
use crate::job::DEADLINE_SETTING;
use crate::tools::Tool;

/// The programs asked, and those that did not answer yet.
struct Asking {
    runs: ToolRuns,
    waiting: Vec<(ToolRunId, usize)>,
    rows: Vec<ToolRow>,
    folder: PathBuf,
    woken: Arc<AtomicBool>,
    ends: Vec<(ToolRunId, ToolRunEnd)>,
}

impl Drop for Asking {
    fn drop(&mut self) {
        // One that cannot be removed now is swept by the trimming of the cache.
        let _removed = std::fs::remove_dir_all(&self.folder).is_ok();
    }
}

/// Asks each program found its version.
fn ask(ctx_job: t3dd_command::JobId) -> Result<Asking, CommandError> {
    let serving = serving().map_err(|error| refusal(&error))?;
    let options = serving.options().map_err(|error| refusal(&error))?;
    let folder = serving
        .cache()
        .and_then(|cache| cache.work_folder())
        .map_err(|error| refusal(&error))?;
    let woken = Arc::new(AtomicBool::new(false));
    // Each is asked at once: a program that says its version costs nothing.
    let asked = NonZeroU32::new(t3dd_base::saturated_u32(Tool::ALL.len()));
    let runs = ToolRuns::new(
        asked.unwrap_or(NonZeroU32::MIN),
        Box::new(JobWaker {
            registry: serving.host.registry.clone(),
            job: ctx_job,
            woken: Arc::clone(&woken),
        }),
    );
    let mut asking = Asking {
        runs,
        waiting: Vec::new(),
        rows: Vec::new(),
        folder,
        woken,
        ends: Vec::new(),
    };
    for (rank, tool) in Tool::ALL.into_iter().enumerate() {
        let mut row = ToolRow {
            name: tool.program().to_owned(),
            setting: tool.setting().to_owned(),
            ..ToolRow::default()
        };
        match tool.find(&options.root, &options.tools) {
            Err(error) => row.problem = error.to_string(),
            Ok(program) => {
                row.path = program.to_string_lossy().into_owned();
                let launched = asking.runs.start(ToolLaunch {
                    program,
                    folder: asking.folder.clone(),
                    args: tool.version_args().iter().map(Into::into).collect(),
                    env: Vec::new(),
                    outputs: RunOutputs::Files {
                        stdout: asking.folder.join(format!("out-{rank}")),
                        stderr: asking.folder.join(format!("err-{rank}")),
                    },
                    deadline: Some(RunDeadline {
                        after: options.deadline,
                        setting: DEADLINE_SETTING,
                    }),
                });
                match launched {
                    Ok(run) => asking.waiting.push((run, rank)),
                    Err(refused) => row.problem = refused.to_string(),
                }
            }
        }
        asking.rows.push(row);
    }
    Ok(asking)
}

/// One step: the programs once each answered, `None` while one runs, the command then asleep.
pub(super) fn step(ctx: &mut JobCtx<'_>) -> Result<Option<Vec<ToolRow>>, CommandError> {
    let job = ctx.job();
    let asking = ctx.state(|_| ask(job))?;
    asking.woken.store(false, Ordering::SeqCst);
    let mut ends = core::mem::take(&mut asking.ends);
    asking.runs.take_ended(&mut ends);
    for (run, end) in ends.drain(..) {
        let Some(place) = asking
            .waiting
            .iter()
            .position(|(waiting, _)| *waiting == run)
        else {
            continue;
        };
        let (_, rank) = asking.waiting.swap_remove(place);
        let text = |stream: &str| {
            std::fs::read(asking.folder.join(format!("{stream}-{rank}")))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default()
        };
        let (out, err) = (text("out"), text("err"));
        let said = crate::signing::slangc_version_of(&out)
            .or_else(|| crate::signing::slangc_version_of(&err));
        let Some(row) = asking.rows.get_mut(rank) else {
            continue;
        };
        match (end, said) {
            (ToolRunEnd::Exited { status }, Some(version)) if status.success() => {
                version.clone_into(&mut row.version);
            }
            (ToolRunEnd::Exited { status }, said) => {
                row.problem = format!("{status}: {}", said.unwrap_or("nothing said"));
            }
            (ToolRunEnd::TimedOut { waited_ms, setting }, _) => {
                row.problem = format!("stopped after {waited_ms} ms, the deadline of `{setting}`");
            }
            (ToolRunEnd::NotLaunched { reason }, _) => row.problem = reason,
            (ToolRunEnd::Cancelled, _) => "stopped".clone_into(&mut row.problem),
        }
    }
    asking.ends = ends;
    if asking.waiting.is_empty() {
        return Ok(Some(asking.rows.clone()));
    }
    // An end that came since the reading above takes the job again at once.
    if !asking.woken.load(Ordering::SeqCst) {
        ctx.sleep();
    }
    Ok(None)
}
