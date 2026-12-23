//! The commands of the surfaces: `gpu.surface.list`, which reads the table of the surfaces of
//! the device, and `gpu.surface.export`, which writes the output a surface presented last into
//! a PNG file, as `gpu.texture.export` writes a texture. A record reads whole, never a mix of
//! two writes of its surface; its counts may come from two turns side by side.

use t3dd_base::RawHandle;
use t3dd_command::{CommandError, ControlCtx, JobCtx, Prepared};

use crate::backend::surface::PresentModes;
use crate::commands::read::{
    ReadPart, deadline_of, device_of_job, gpu_refusal, hand_the_device, png_of, reduced,
    texture_rgba,
};
use crate::device::GpuDevice;
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::model::handles::TextureId;
use crate::surface::table::SurfaceSnapshot;
use crate::tape::format::EXTENT_AXES;

/// Fixed (format): the sort of a handle of a surface, before its rank and generation.
const SURFACE_SORT: &str = "surface";
/// Fixed (format): the state of a record a live surface holds.
const LIVE: &str = "live";

/// The handle of the surface of `snapshot`: `surface:<rank>v<generation>`.
fn handle_of(snapshot: &SurfaceSnapshot) -> String {
    format!("{SURFACE_SORT}:{}v{}", snapshot.rank, snapshot.generation)
}

/// The rank and the generation a handle of a surface names, as a raw handle; `None` for any
/// other text.
fn surface_named(text: &str) -> Option<RawHandle> {
    let rest = text.strip_prefix(SURFACE_SORT)?.strip_prefix(':')?;
    RawHandle::parse(rest).ok()
}

/// The output the surface `handle` presented last, read from its record now.
///
/// # Errors
///
/// `command.invalid_arguments` for a text that names no surface; `gpu.stale_handle` for a
/// surface given back or taken again since, one that presented nothing yet, or one whose output
/// was destroyed since, each said by its message.
fn last_output(device: &GpuDevice, handle: &str) -> Result<TextureId, CommandError> {
    let named = surface_named(handle).ok_or_else(|| {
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
        .read(named.index())
        .filter(|snapshot| snapshot.generation == named.generation().get())
        .ok_or_else(|| {
            gpu_refusal(&GpuError::StaleHandle {
                object: "surface (given back, or its record taken again)",
            })
        })?;
    let output = snapshot.output.ok_or_else(|| {
        gpu_refusal(&GpuError::StaleHandle {
            object: "output of a surface that presented no image yet",
        })
    })?;
    let output = TextureId::from_raw(output);
    if !matches!(
        device.described(DeviceObject::Texture(output)),
        Some((_, Some(_), _))
    ) {
        return Err(gpu_refusal(&GpuError::StaleHandle {
            object: "output the surface presented last, destroyed since",
        }));
    }
    Ok(output)
}

/// The last image the device showed, as a PNG file: what [`last_image`] answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastImage {
    /// The PNG file, of eight bits per channel.
    pub png: Vec<u8>,
    /// Its width, in pixels.
    pub width: u32,
    /// Its height, in pixels.
    pub height: u32,
}

/// The last image the first live surface of the device presented, as `gpu.surface.export` reads
/// it: the part of it `area` keeps (its corner, then its width and height, cut at its edges), the
/// whole without one, made smaller until its longest side holds `side_most` pixels at most. For
/// the job of another module, prepared by [`prepare_last_image`]; it waits for the copy on the
/// thread of the job, never on one of the image.
///
/// # Errors
///
/// `gpu.stale_handle` when no surface presented an image yet, or for an area outside the image;
/// the refusals of a read (`gpu.wait_timed_out`, `gpu.out_of_bounds` past `gpu.read.max_bytes`).
pub fn last_image(
    ctx: &mut JobCtx<'_>,
    area: Option<([u32; EXTENT_AXES], [u32; EXTENT_AXES])>,
    side_most: u32,
) -> Result<LastImage, CommandError> {
    let device = device_of_job(ctx)?;
    let snapshot = device
        .surfaces
        .live()
        .find(|snapshot| snapshot.output.is_some())
        .ok_or_else(|| {
            gpu_refusal(&GpuError::StaleHandle {
                object: "output of a surface that presented no image yet",
            })
        })?;
    let output = last_output(&device, &handle_of(&snapshot))?;
    let part = match area {
        None => ReadPart::FIRST_LEVEL,
        Some((corner, extent)) => ReadPart::Region {
            mip: 0,
            layer: 0,
            corner,
            extent: [0, 1].map(|axis: usize| {
                extent[axis].min(snapshot.extent[axis].saturating_sub(corner[axis]))
            }),
        },
    };
    let (rgba, extent, _) = texture_rgba(&device, output, part, deadline_of(&device))?;
    let (rgba, [width, height]) = reduced(rgba, extent, side_most);
    Ok(LastImage {
        png: png_of([width, height], &rgba)?,
        width,
        height,
    })
}

/// The preparation, at node S2, of a job that calls [`last_image`]: the device of the module.
///
/// # Errors
///
/// The refusal of a call without the module or without a device.
pub fn prepare_last_image(ctx: &mut ControlCtx<'_>) -> Result<Prepared, CommandError> {
    hand_the_device(ctx)
}

/// The names of the modes of `modes`.
fn mode_names(modes: PresentModes) -> Vec<String> {
    modes
        .members()
        .map(|mode| mode.as_str().to_owned())
        .collect()
}

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        CommandError, ControlCtx, JobCtx, JobStep, NoArgs, ObserveCtx, Plan, Prepared,
    };

    use super::{LIVE, SurfaceSnapshot, handle_of, last_output, mode_names};
    use crate::commands::memory::{ResourceSort, handle_text, observe_device};
    use crate::commands::read::{
        HANDLE_ARG_MAX_BYTES, PATH_ARG_MAX_BYTES, PngExported, ReadPart, device_of_job,
        export_path, export_png, hand_the_device, png_export_plan,
    };
    use crate::surface::table::AcquireBound;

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
        /// The images in service, which a configuration lowers or raises within the images of
        /// the creation under Metal and on the reference.
        pub(crate) images: u32,
        /// The bound of the cases of its images, fixed for its life.
        pub(crate) cases: u32,
        /// The modes it announces.
        #[reflect(trusted)]
        pub(crate) modes: Vec<String>,
        /// The mode in service, as the realization says it.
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
        /// Updates the display link deposited.
        pub(crate) link_deposits: u64,
        /// Updates of the display link replaced.
        pub(crate) link_replaced: u64,
        /// Calls of the delegate off the main thread.
        pub(crate) delegate_off_main: u64,
        /// Held images replaced.
        pub(crate) replaced_images: u64,
        /// Times replaced in the full history.
        pub(crate) overwritten_times: u64,
        /// Times lost before the realization took them.
        pub(crate) lost_times: u64,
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
    /// `direct`), its images in service and the bound of its cases, the modes it announces and
    /// the one in service, the bound of its last acquisition (or that the layer of the API
    /// bounds it), the output it presented last and its counts. Each entry reads whole; its
    /// counts may come from two turns side by side.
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
        observe_device(ctx, |device| {
            Ok(SurfaceListResult {
                surfaces: device.surfaces.live().map(line_of).collect(),
            })
        })
    }

    /// The line `gpu.surface.list` writes for the record `snapshot`.
    pub(super) fn line_of(snapshot: SurfaceSnapshot) -> SurfaceLine {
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
            images: snapshot.images,
            cases: snapshot.cases,
            modes: mode_names(snapshot.modes),
            mode: snapshot.mode.as_str().to_owned(),
            acquire_bound_ns: snapshot.acquire_bound.given_ns(),
            acquire_bound_of_the_layer: snapshot.acquire_bound == AcquireBound::OfTheLayer,
            frame: snapshot.frame.0,
            output: snapshot
                .output
                .map(|output| handle_text(ResourceSort::Texture, output))
                .unwrap_or_default(),
            missed_acquisitions: counters.missed_acquisitions,
            expired_acquisitions: counters.expired_acquisitions,
            last_acquire_wait_ns: counters.last_acquire_wait.0,
            rejected_presents: counters.rejected_presents,
            skipped_presents: counters.skipped_presents,
            lost: counters.lost,
            past_target_times: counters.past_target_times,
            link_deposits: counters.link_deposits,
            link_replaced: counters.link_replaced,
            delegate_off_main: counters.delegate_off_main,
            replaced_images: counters.replaced_images,
            overwritten_times: counters.overwritten_times,
            lost_times: counters.lost_times,
            estimated_times: counters.estimated_times,
            occluded: counters.occluded,
            fresh_images: counters.fresh_images,
        }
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
        /// The pixels of an output of half floats a channel of which was bounded between 0 and 1,
        /// as `gpu.texture.export` counts them; 0 for the other formats.
        pub(crate) clamped: u64,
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
        let PngExported {
            path,
            width,
            height,
            bytes,
            hash,
            clamped,
        } = export_png(device, output, ReadPart::FIRST_LEVEL, &path, ctx)?;
        *result = SurfaceExported {
            path,
            width,
            height,
            bytes,
            hash,
            clamped,
        };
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
        png_export_plan(
            format_args!("the last image {} presented", args.surface),
            &args.path,
        )
    }
}

pub(crate) use set::SET;

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::surface::{PresentMode, SurfaceDesc};
    use crate::commands::read::{ReadPart, deadline_of, texture_png};
    use crate::memory::kinds::DeviceObject;
    use crate::model::error::codes;
    use crate::retire::tests::device;
    use crate::submit::tests::service_point;
    use crate::surface::tests::{acquired, desc, output, presented, surface, surface_of};

    #[test]
    fn the_list_says_the_images_in_service_and_the_cases() {
        let device = device(&DeviceOptions::default());
        let mut made = surface_of(&device, 3);
        let fewer = SurfaceDesc {
            images: NonZeroU32::new(2),
            ..desc()
        };
        assert_eq!(made.configure(&device, &fewer), Ok(()));
        let line = device.surfaces.live().next().map(set::line_of);
        assert_eq!(
            line.map(|line| (line.images, line.cases)),
            Some((2, 3)),
            "the images in service, then the bound of the cases"
        );
    }

    /// The list says the updates a display link deposited, as the realization counts them at the
    /// last present, apart from those replaced. Faults this test is made to see: the count left
    /// out of the words of the record, or read in the place of another.
    #[test]
    fn the_list_says_the_updates_the_link_deposited() {
        use crate::retire::tests::{
            LINK_DEPOSITS, LINK_REPLACED, SurfaceProbe, device_probing_surfaces,
        };

        let (device, _calls) =
            device_probing_surfaces(SurfaceProbe::LinkCounted, &DeviceOptions::default());
        let mut made = surface(&device);
        let counted = || {
            let line = device.surfaces.live().next().map(set::line_of);
            line.map(|line| (line.link_deposits, line.link_replaced))
        };
        assert_eq!(counted(), Some((0, 0)), "nothing before a present");
        let target = output(&device, 1);
        let image = acquired(&mut made, &device);
        presented(&mut made, &device, 1, target, image);
        assert_eq!(counted(), Some((LINK_DEPOSITS, LINK_REPLACED)));
    }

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
        let file = texture_png(&device, one, ReadPart::FIRST_LEVEL, deadline_of(&device));
        assert!(file.is_ok_and(|(bytes, extent, _)| !bytes.is_empty() && extent == [4, 4]));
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
        // An output destroyed since: refused, the message naming the output of the surface.
        let second_handle = handles.get(1).cloned().unwrap_or_default();
        assert!(last_output(&device, &second_handle).is_ok());
        assert!(device.destroy(DeviceObject::Texture(two)).is_ok());
        service_point(&device);
        let refused = last_output(&device, &second_handle);
        assert_eq!(code_of(refused.clone()), Some(codes::STALE_HANDLE));
        let said = refused
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(said.contains("output the surface presented last"), "{said}");
        // A text that names no surface.
        assert_eq!(
            code_of(last_output(&device, "texture:0v1")),
            Some(t3dd_command::codes::INVALID_ARGUMENTS)
        );
        assert_eq!(
            mode_names(PresentModes::of(&[
                PresentMode::Immediate,
                PresentMode::Fifo
            ])),
            ["fifo", "immediate"]
        );
    }
}
