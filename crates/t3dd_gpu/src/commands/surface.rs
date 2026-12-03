//! The commands of the surfaces: `gpu.surface.list`, which reads the table of the surfaces of
//! the device, and `gpu.surface.export`, which writes the output a surface presented last into
//! a PNG file, as `gpu.texture.export` writes a texture. A record reads whole, never a mix of
//! two writes of its surface; its counts may come from two turns side by side.

use core::num::NonZeroU32;
use std::time::Instant;

use t3dd_base::{ErrorMessage, HasErrorCode, MessageTemplate, RawHandle, read_unsigned_decimal};
use t3dd_command::{CommandError, ObserveCtx};

use crate::backend::surface::PresentMode;
use crate::commands::memory::refusal_without_device;
use crate::commands::refusal_without_state;
use crate::commands::status::GpuState;
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::model::handles::TextureId;
use crate::surface::table::SurfaceSnapshot;

/// Fixed (format): the sort of a handle of a surface, before its rank and generation.
const SURFACE_SORT: &str = "surface";
/// Fixed (format): the state of a record a live surface holds.
const LIVE: &str = "live";
/// Fixed (format): the mode in service written while the realization chose it.
const MODE_CHOSEN: &str = "chosen by the realization";

/// A refusal of the layer, as a command of the surfaces answers it: its code, and its text.
static SURFACE_REFUSAL: MessageTemplate =
    MessageTemplate::checked("{refusal}", &["refusal"], None, None);

/// `error` as the answer of a command, its code kept.
fn refusal(error: &GpuError) -> CommandError {
    CommandError::new(
        error.code(),
        ErrorMessage::built(&SURFACE_REFUSAL, error.to_string(), Vec::new()),
    )
}

/// The handle of the surface of `snapshot`: `surface:<rank>v<generation>`.
fn handle_of(snapshot: &SurfaceSnapshot) -> String {
    format!("{SURFACE_SORT}:{}v{}", snapshot.rank, snapshot.generation)
}

/// The rank and the generation a handle of a surface names; `None` for any other text.
fn surface_named(text: &str) -> Option<(u32, u32)> {
    let rest = text.strip_prefix(SURFACE_SORT)?.strip_prefix(':')?;
    let (rank, generation) = rest.split_once('v')?;
    let number = |text: &str| u32::try_from(read_unsigned_decimal(text)?).ok();
    Some((number(rank)?, number(generation)?))
}

/// Runs `read` on the device of the module from a command that observes it: without a state of
/// the module, or without a device, the refusal of the call.
fn observe_surfaces<R>(
    ctx: &ObserveCtx<'_>,
    read: impl FnOnce(&GpuDevice) -> R,
) -> Result<R, CommandError> {
    ctx.with_module_state::<GpuState, _>(|state| {
        state
            .device()
            .map(|device| read(&device))
            .map_err(|missing| refusal_without_device(missing, state))
    })
    .map_err(|missing| refusal_without_state(ctx.registry(), missing))?
}

/// The output the surface `handle` presented last, read from its record now.
///
/// # Errors
///
/// `command.invalid_arguments` for a text that names no surface; `gpu.stale_handle` for a
/// surface given back or taken again since, or one that presented nothing yet.
fn last_output(device: &GpuDevice, handle: &str) -> Result<TextureId, CommandError> {
    let (rank, generation) = surface_named(handle).ok_or_else(|| {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!(
                "{handle} names no surface: surface:<rank>v<generation>, as gpu.surface.list writes it",
                handle = handle
            ),
        )
    })?;
    let snapshot = device
        .surfaces
        .read(rank)
        .filter(|snapshot| snapshot.generation == generation)
        .ok_or_else(|| {
            refusal(&GpuError::StaleHandle {
                object: "surface (given back, or its record taken again)",
            })
        })?;
    let (index, generation) = snapshot.output.ok_or_else(|| {
        refusal(&GpuError::StaleHandle {
            object: "output of a surface that presented no image yet",
        })
    })?;
    let generation = NonZeroU32::new(generation).ok_or_else(|| {
        refusal(&GpuError::StaleHandle {
            object: "output of a surface",
        })
    })?;
    Ok(TextureId::from_raw(RawHandle::new(index, generation)))
}

/// The deadline of the wait of a copy of `device`, `gpu.wait.max_ms` from now.
fn deadline_of(device: &GpuDevice) -> Instant {
    let now = Instant::now();
    now.checked_add(core::time::Duration::from_nanos(device.watch.wait_max().0))
        .unwrap_or(now)
}

/// The names of the modes of the mask `modes`.
fn mode_names(modes: u8) -> Vec<String> {
    PresentMode::ALL
        .iter()
        .filter(|mode| modes & mode.bit() != 0)
        .map(|mode| mode.as_str().to_owned())
        .collect()
}

#[t3dd_command::command_set(module = "gpu")]
mod set {
    use t3dd_command::{
        CommandError, ControlCtx, FileWrite, JobCtx, JobStep, NoArgs, ObserveCtx, Plan, Prepared,
    };

    use super::{
        LIVE, MODE_CHOSEN, deadline_of, handle_of, last_output, mode_names, observe_surfaces,
    };
    use crate::backend::surface::PresentMode;
    use crate::commands::read::{device_of_job, export_path, hand_the_device, texture_png};
    use crate::surface::table::AcquireBound;

    /// Fixed (format): the longest handle of a surface named in an argument, in bytes:
    /// `surface:<rank>v<generation>`, its two numbers of 32 bits, holds under it.
    const HANDLE_ARG_MAX_BYTES: u32 = 64;

    /// Fixed (format): the longest path of a file named in an argument, in bytes, the bound the
    /// commands of the base give their paths.
    const PATH_ARG_MAX_BYTES: u32 = 4096;

    /// One surface, as `gpu.surface.list` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.surface_line", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SurfaceLine {
        /// Its handle: `surface:<rank>v<generation>`.
        #[reflect(trusted)]
        pub(crate) handle: String,
        /// The name its caller gave.
        #[reflect(trusted)]
        pub(crate) name: String,
        /// `live`.
        #[reflect(trusted)]
        pub(crate) state: String,
        /// `window`, `runtime` or `offscreen`.
        #[reflect(trusted)]
        pub(crate) target: String,
        /// The kind of its window, in lower case.
        #[reflect(trusted)]
        pub(crate) window: String,
        /// Its width, in pixels.
        pub(crate) width: u32,
        /// Its height, in pixels.
        pub(crate) height: u32,
        /// The format of its images.
        #[reflect(trusted)]
        pub(crate) format: String,
        /// Their colour space.
        #[reflect(trusted)]
        pub(crate) color_space: String,
        /// Whether its range is extended.
        pub(crate) extended_range: bool,
        /// Whether its images are opaque.
        pub(crate) opaque: bool,
        /// The path taken: `compose`, `copy` or `direct`.
        #[reflect(trusted)]
        pub(crate) path: String,
        /// The images of its chain, the bound of its cases.
        pub(crate) images: u32,
        /// The modes it announces.
        #[reflect(trusted)]
        pub(crate) modes: Vec<String>,
        /// The mode in service; `chosen by the realization` while the realization chose it.
        #[reflect(trusted)]
        pub(crate) mode: String,
        /// The bound of its last acquisition, in nanoseconds; absent before any acquisition, or
        /// where the layer of the API bounds it (`acquire_bound_of_the_layer`).
        pub(crate) acquire_bound_ns: Option<u64>,
        /// Whether the layer of the API bounds its acquisitions itself.
        pub(crate) acquire_bound_of_the_layer: bool,
        /// The number of the image of its last present.
        pub(crate) frame: u64,
        /// The handle of the output it presented last; empty before any present.
        #[reflect(trusted)]
        pub(crate) output: String,
        /// Acquisitions that found no image free.
        pub(crate) missed_acquisitions: u64,
        /// Acquisitions that waited past their bound.
        pub(crate) expired_acquisitions: u64,
        /// The wait of the last acquisition, in nanoseconds.
        pub(crate) last_acquire_wait_ns: u64,
        /// Presents refused by the API after the native call.
        pub(crate) rejected_presents: u64,
        /// Presents skipped during a recreation.
        pub(crate) skipped_presents: u64,
        /// Images lost.
        pub(crate) lost: u64,
        /// Target times already passed when presented.
        pub(crate) past_target_times: u64,
        /// Updates of the display link replaced.
        pub(crate) link_replaced: u64,
        /// Calls of the delegate off the main thread.
        pub(crate) delegate_off_main: u64,
        /// Held images replaced.
        pub(crate) replaced_images: u64,
        /// Times replaced in the full history.
        pub(crate) overwritten_times: u64,
        /// Times said estimated.
        pub(crate) estimated_times: u64,
        /// Presents of an occluded window.
        pub(crate) occluded: u64,
        /// Inscriptions of acquired images anew.
        pub(crate) fresh_images: u64,
    }

    /// What `gpu.surface.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.surface_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SurfaceListResult {
        /// The surfaces, in the order of their records.
        pub(crate) surfaces: Vec<SurfaceLine>,
    }

    /// The surfaces of presentation of the device: window, size, format, path, modes, counts.
    ///
    /// One entry per surface alive: its handle, its name and the kind of its window, its size,
    /// format, colour space, range and opacity, the path its output takes (`compose`, `copy`,
    /// `direct`), its images, the modes it announces and the one in service, the bound of its
    /// last acquisition (or that the layer of the API bounds it), the output it presented last
    /// and its counts. Each entry reads whole; its counts may come from two turns side by side.
    #[command(
        name = "gpu.surface.list",
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        example(args = "{}"),
    )]
    fn gpu_surface_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SurfaceListResult, CommandError> {
        observe_surfaces(ctx, |device| SurfaceListResult {
            surfaces: device
                .surfaces
                .live()
                .map(|snapshot| {
                    let counters = snapshot.counters;
                    SurfaceLine {
                        handle: handle_of(&snapshot),
                        name: snapshot
                            .name
                            .map(|name| name.text().to_owned())
                            .unwrap_or_default(),
                        state: LIVE.to_owned(),
                        target: snapshot.target.as_str().to_owned(),
                        window: snapshot.window.as_str().to_owned(),
                        width: snapshot.extent[0],
                        height: snapshot.extent[1],
                        format: snapshot.format.as_str().to_owned(),
                        color_space: snapshot.color_space.as_str().to_owned(),
                        extended_range: snapshot.extended_range,
                        opaque: snapshot.opaque,
                        path: snapshot.path.as_str().to_owned(),
                        images: snapshot.cases,
                        modes: mode_names(snapshot.modes),
                        mode: snapshot
                            .mode
                            .map_or(MODE_CHOSEN, PresentMode::as_str)
                            .to_owned(),
                        acquire_bound_ns: snapshot.acquire_bound.given_ns(),
                        acquire_bound_of_the_layer: snapshot.acquire_bound
                            == AcquireBound::OfTheLayer,
                        frame: snapshot.frame.0,
                        output: snapshot
                            .output
                            .map(|(index, generation)| format!("texture:{index}v{generation}"))
                            .unwrap_or_default(),
                        missed_acquisitions: counters.missed_acquisitions,
                        expired_acquisitions: counters.expired_acquisitions,
                        last_acquire_wait_ns: counters.last_acquire_wait.0,
                        rejected_presents: counters.rejected_presents,
                        skipped_presents: counters.skipped_presents,
                        lost: counters.lost,
                        past_target_times: counters.past_target_times,
                        link_replaced: counters.link_replaced,
                        delegate_off_main: counters.delegate_off_main,
                        replaced_images: counters.replaced_images,
                        overwritten_times: counters.overwritten_times,
                        estimated_times: counters.estimated_times,
                        occluded: counters.occluded,
                        fresh_images: counters.fresh_images,
                    }
                })
                .collect(),
        })
    }

    /// The format of the file `gpu.surface.export` writes.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.surface_export_format", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum SurfaceExportFormat {
        /// A PNG file of eight bits per channel.
        #[default]
        Png,
    }

    /// The arguments of `gpu.surface.export`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.surface_export_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SurfaceExportArgs {
        /// The surface, as `gpu.surface.list` writes its handle.
        #[reflect(length(1..=HANDLE_ARG_MAX_BYTES))]
        pub(crate) surface: String,
        /// Where the file is written: `<root>:<path>`, or a path in the project.
        #[reflect(length(1..=PATH_ARG_MAX_BYTES))]
        pub(crate) path: String,
        /// The format of the file.
        pub(crate) format: SurfaceExportFormat,
    }

    /// What `gpu.surface.export` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.surface_exported", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct SurfaceExported {
        /// The path written; empty in a dry run.
        pub(crate) path: String,
        /// The width of the image, in pixels.
        pub(crate) width: u32,
        /// The height of the image, in pixels.
        pub(crate) height: u32,
        /// The bytes of the file.
        pub(crate) bytes: u64,
        /// The hash of the content of the file.
        pub(crate) hash: String,
    }

    /// Write the last image a surface presented into a PNG file: the capture of an image.
    ///
    /// A background job, never on a thread of the image: the record of the surface read, then
    /// the work of `gpu.texture.export` on the output it presented last, copied after what every
    /// queue submitted before; if the next image wrote the same output already, that one is
    /// written. A surface given back or taken again, one that presented nothing yet, or an output
    /// destroyed since, is refused (`gpu.stale_handle`). A file present at the path is kept in
    /// the common store of copies.
    #[command(
        name = "gpu.surface.export",
        effect = persist,
        phase = background,
        scope = global,
        priority = background,
        requires(gpu),
        prepared_at_boundary = surface_export_prepare,
        example(args = "{\"surface\":\"surface:0v1\",\"path\":\"project:capture.png\"}"),
    )]
    fn gpu_surface_export(
        args: &SurfaceExportArgs,
        result: &mut SurfaceExported,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let path = export_path(&args.path)?;
        let device = device_of_job(ctx)?;
        let output = last_output(&device, &args.surface)?;
        let (file, extent) = texture_png(&device, output, (0, 0), deadline_of(&device))?;
        // The device let go before the file is written: a write never holds it.
        drop(device);
        let written = ctx.replace_files(&[FileWrite {
            path: &path,
            bytes: &file,
        }])?;
        result.path = if written.dry_run {
            String::new()
        } else {
            path.to_text()
        };
        [result.width, result.height] = extent;
        if let Some(file) = written.files.first() {
            result.bytes = file.bytes;
            result.hash = file.hash.to_string();
        }
        Ok(JobStep::Done)
    }

    fn surface_export_prepare(
        args: &SurfaceExportArgs,
        _result: &mut SurfaceExported,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        export_path(&args.path)?;
        hand_the_device(ctx)
    }

    /// What `gpu.surface.export` would write: the path; the surface is read only by the call.
    #[plan]
    fn gpu_surface_export_plan(
        args: &SurfaceExportArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let path = export_path(&args.path)?;
        Ok(Plan {
            summary: format!(
                "the last image {} presented would be written as a PNG file at {}; a file present there kept in the common store of copies",
                args.surface,
                path.to_text()
            ),
            ..Plan::default()
        })
    }
}

pub(crate) use set::SET;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::commands::read::texture_png;
    use crate::memory::kinds::DeviceObject;
    use crate::model::error::codes;
    use crate::retire::tests::device;
    use crate::submit::tests::service_point;
    use crate::surface::tests::{acquired, output, presented, surface};

    /// The code of the refusal of a command.
    fn code_of<T>(answered: Result<T, CommandError>) -> Option<t3dd_base::ErrorCode> {
        answered.err().map(|error| error.code())
    }

    #[test]
    fn the_surface_commands_read_the_table() {
        // Two records: the third surface takes the record the first gave back.
        let mut options = DeviceOptions::default();
        options.surfaces.surface.max = 2;
        let device = device(&options);
        let (mut first, mut second) = (surface(&device), surface(&device));
        let (one, two) = (output(&device, 1), output(&device, 2));
        let image = acquired(&mut first, &device);
        presented(&mut first, &device, 1, one, image);
        let image = acquired(&mut second, &device);
        presented(&mut second, &device, 2, two, image);
        // The list: both surfaces, each its output and its counts.
        let listed: Vec<_> = device.surfaces.live().collect();
        assert_eq!(listed.len(), 2);
        let handles: Vec<String> = listed.iter().map(handle_of).collect();
        assert!(listed.iter().all(|record| record.frame.0 > 0));
        // The export reads the output the surface presented last.
        let first_handle = handles.first().cloned().unwrap_or_default();
        let read = last_output(&device, &first_handle);
        assert_eq!(read.as_ref().ok(), Some(&one));
        let file = texture_png(&device, one, (0, 0), deadline_of(&device));
        assert!(file.is_ok_and(|(bytes, extent)| !bytes.is_empty() && extent == [4, 4]));
        // A surface given back, then its record taken again by a surface that presented: the
        // old handle is refused, never read as the new one.
        drop(first);
        assert_eq!(
            code_of(last_output(&device, &first_handle)),
            Some(codes::STALE_HANDLE)
        );
        let mut again = surface(&device);
        let image = acquired(&mut again, &device);
        presented(&mut again, &device, 3, two, image);
        assert_eq!(
            code_of(last_output(&device, &first_handle)),
            Some(codes::STALE_HANDLE)
        );
        // An output destroyed since: refused by the export.
        assert!(device.destroy(DeviceObject::Texture(two)).is_ok());
        service_point(&device);
        let second_handle = handles.get(1).cloned().unwrap_or_default();
        let output = last_output(&device, &second_handle);
        assert!(output.is_ok());
        let refused =
            output.map(|output| texture_png(&device, output, (0, 0), deadline_of(&device)));
        assert!(matches!(refused, Ok(Err(_))));
        // A text that names no surface.
        assert_eq!(
            code_of(last_output(&device, "texture:0v1")),
            Some(t3dd_command::codes::INVALID_ARGUMENTS)
        );
        assert_eq!(mode_names(0b1001), ["fifo", "immediate"]);
    }
}
