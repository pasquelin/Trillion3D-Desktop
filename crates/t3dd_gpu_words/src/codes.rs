//! The codes of the refusals of the domain `gpu`, each with what to do: written once, for the
//! layer that declares them to the registry of codes (`t3dd_gpu`, its module `gpu`) and for the
//! boundaries under it that give them (`t3dd_metal_bridge`), which see the same constant.

t3dd_base::error_codes! {
    /// An adapter under the floor of its API: listed with what it misses, never chosen.
    /// What to do: choose an adapter whose verdict is `meets` (`gpu.adapter.list`).
    pub ADAPTER_BELOW_FLOOR = "gpu.adapter_below_floor";
    /// The adapter asked for is not in the list (an identifier absent, a rank past its
    /// end). What to do: read the adapters again (`gpu.adapter.reread`) and choose one of
    /// the list.
    pub ADAPTER_NOT_FOUND = "gpu.adapter_not_found";
    /// No adapter of the list meets the floor, or the only ones run on the processor and
    /// `gpu.adapter.allow_software` refuses them. What to do: read the verdict of each
    /// adapter in the journal, channel gpu (`journal.read`), written as the module blocks;
    /// on a machine of tests, allow the adapters that run on the processor; once an adapter
    /// is there, turn the module off and on.
    pub NO_USABLE_ADAPTER = "gpu.no_usable_adapter";
    /// A path the device does not carry, or that a setting turned off. What to do: read
    /// its reason (`gpu.capability.get`), and change the setting that forces it.
    pub PATH_BLOCKED = "gpu.path_blocked";
    /// The API refused to make an object. What to do: read the journal of the device.
    pub NATIVE_REFUSED = "gpu.native_refused";
    /// A table of the device is full: its cases, or its handles of one kind. It never
    /// grows while the device runs. What to do: give objects back, or raise the setting it
    /// names, which takes effect at the next opening.
    pub TABLE_FULL = "gpu.table_full";
    /// A resource not resident yet: a buffer view asked on a buffer that awaits its
    /// residency. Nothing was taken. What to do: make the view again once `buffer_state`
    /// says `Ready`, an image later.
    pub NOT_RESIDENT_YET = "gpu.not_resident_yet";
    /// A handle whose object is gone: given back, its slot taken again, or of another
    /// device. What to do: drop the handle.
    pub STALE_HANDLE = "gpu.stale_handle";
    /// An object destroyed twice. What to do: destroy it once.
    pub ALREADY_RETIRING = "gpu.already_retiring";
    /// An object named after its destruction. What to do: name a live object.
    pub USE_AFTER_DESTROY = "gpu.use_after_destroy";
    /// A range, an index of a case or a placement outside its resource, its table or its
    /// heap. What to do: keep it inside.
    pub OUT_OF_BOUNDS = "gpu.out_of_bounds";
    /// A description refused for another reason than its bounds: a size of zero, a kind
    /// of memory that does not fit. What to do: read the reason and correct the
    /// description.
    pub INVALID_DESCRIPTION = "gpu.invalid_description";
    /// A resource asked for a use it was not made for. What to do: make it with that use.
    pub USAGE_MISMATCH = "gpu.usage_mismatch";
    /// The case asked for a view or a sampler holds one already. What to do: take a free
    /// case.
    pub CASE_TAKEN = "gpu.case_taken";
    /// The region of the upload ring of this image is full: it never grows while the
    /// device runs. What to do: send less in this image, or raise
    /// `gpu.upload.bytes_per_image`, which takes effect when the ring is made again.
    pub UPLOAD_FULL = "gpu.upload_full";
    /// A region of the upload ring written again after its image was submitted: the GPU
    /// may read it already, nothing is written. What to do: write into the region of the
    /// image in progress.
    pub REGION_SUBMITTED = "gpu.region_submitted";
    /// The queue of retirements, or its second queue, is full: every place of
    /// `gpu.retire.capacity` is taken, the destruction was refused, nothing marked. What to
    /// do: destroy it again after the next service point, or raise
    /// `gpu.retire.capacity`.
    pub RETIRE_FULL = "gpu.retire_full";
    /// The realization `gpu.backend` names is not in this binary, or the binary holds no
    /// realization of its platform for `auto`. What to do: choose a realization the binary
    /// holds, as the refusal lists them (`gpu.backend`), or a binary that holds the one
    /// asked; `auto` takes only the realizations of the platform, never `reference`.
    pub BACKEND_ABSENT = "gpu.backend_absent";
    /// A name of the layer (an adapter's, an extension's, that of a part of the device that
    /// takes memory of its own) the table of interned names refused; the API refused
    /// nothing. What to do: read the code of the table it carries (`name.table_full`,
    /// `name.too_long`); for a name too long, raise `name.max_bytes`.
    pub NAME_REFUSED = "gpu.name_refused";
    /// An account of the memory a part of the device asks (the blocks of its heaps, its
    /// upload ring) could not be declared: the table of the accounts of the process is
    /// full (`memory.accounts_full`); off the frame, when the part is made. What to do:
    /// declare fewer accounts in the modules of the project.
    pub ACCOUNT_REFUSED = "gpu.account_refused";
    /// The system refused the processor memory a part of the device keeps for itself; the
    /// API refused nothing, and nothing was made on the card. What to do: free processor
    /// memory, or ask for a smaller object; the error of the system is in the journal,
    /// channel gpu.
    pub PROCESSOR_MEMORY_REFUSED = "gpu.processor_memory_refused";
    /// A size of the device set outside the range of its setting by a code that does not
    /// go through the registry (the options of the objects filled by hand): never brought
    /// back in silence. What to do: set it inside the range the message gives
    /// (`setting.out_of_range` for the registry).
    pub SETTING_OUT_OF_RANGE = "gpu.setting_out_of_range";
    /// The reservoir of chunks of the tapes was empty while a pass recorded: the whole pass
    /// is refused, never half of it, and the commands it lost are counted. What to do:
    /// skip the pass for this image, and raise `gpu.tape.chunks`, which takes effect at the
    /// next opening.
    pub TAPE_FULL = "gpu.tape_full";
    /// The submission token of the queue is held: nothing was submitted, the batches are
    /// left as they were. What to do: submit them again once the token is given back.
    pub QUEUE_BUSY = "gpu.queue_busy";
    /// A batch, a kept form or a ring of another device. What to do: give it to the device
    /// that made it.
    pub WRONG_DEVICE = "gpu.wrong_device";
    /// Every case of the ring of reading back is taken, each by a ticket not read nor
    /// abandoned yet; counted, nothing recorded. What to do: read or abandon the tickets
    /// already given, or make the ring with more cases.
    pub READBACK_FULL = "gpu.readback_full";
    /// A case of a ring of reading back that a writer or a reader holds: written by a batch
    /// not finished, borrowed, or abandoned while its copy runs on the card. The command
    /// that would write it is skipped; the ring is not given back. What to do: read or
    /// abandon its ticket, then try again after the next service point.
    pub READBACK_IN_USE = "gpu.readback_in_use";
    /// A case of a ring of reading back that nothing was asked of: no copy written there,
    /// or its bytes read already. What to do: read a ticket once, the one `read_back` gave.
    pub READBACK_NOT_REQUESTED = "gpu.readback_not_requested";
    /// A case of a ring of reading back abandoned by its ticket: nothing is to read. What
    /// to do: drop the ticket.
    pub READBACK_ABANDONED = "gpu.readback_abandoned";
    /// A tape that writes a case of a ring of reading back is never kept: each submission
    /// again would write the case without asking it. What to do: record that pass anew at
    /// each image, or keep it without its reading back.
    pub KEPT_TAPE_WRITES_READBACK = "gpu.kept_tape_writes_readback";
    /// A reservoir the image needs is empty: the image is skipped before anything is
    /// recorded or submitted, and no image of the chain is taken. What to do: nothing for an
    /// image; the refusal names the reservoir and the settings that size it.
    pub POOL_EXHAUSTED = "gpu.pool_exhausted";
    /// A tape that reads the upload ring is never kept: each submission again would read
    /// bytes the ring gave to another image since. The tape is given back, nothing kept.
    /// What to do: send the lasting bytes once into a buffer of your own and keep the tape
    /// that reads that buffer.
    pub KEPT_TAPE_NAMES_UPLOAD_RING = "gpu.kept_tape_names_upload_ring";
    /// A wait for the card asked on a thread of the image: a frame worker, the conductor,
    /// or a thread that runs a task of the frame bands; nothing waited for. What to do: ask
    /// it from a background job or a tool.
    pub WAIT_IN_FRAME = "gpu.wait_in_frame";
    /// A submission outside an image, a lease of a background region or a reread after a
    /// call that held a token, asked on a thread of the image; nothing encoded. What to do:
    /// make it from a background job or a tool.
    pub BACKGROUND_IN_FRAME = "gpu.background_in_frame";
    /// The value waited for is not reached at the deadline. It is not a hang, which
    /// `gpu.watch.hang_ms` says. What to do: wait again, or ask a longer delay, up to
    /// `gpu.wait.max_ms`.
    pub WAIT_TIMED_OUT = "gpu.wait_timed_out";
    /// A rank of queue the device has not. What to do: name a queue of the device
    /// (`gpu.queue.list`).
    pub UNKNOWN_QUEUE = "gpu.unknown_queue";
    /// A wait for a value not submitted yet on its queue: it would never come. What to do:
    /// wait for a value the queue was given (`gpu.queue.list` says the last).
    pub WAIT_NOT_SUBMITTED = "gpu.wait_not_submitted";
    /// Every background region of the upload ring is leased or waits for its value; nothing
    /// taken, counted. What to do: try again after the next service point, or raise
    /// `gpu.upload.background_regions`.
    pub UPLOAD_REGION_BUSY = "gpu.upload_region_busy";
    /// A call that touches the display layer, made off the main thread; nothing done. What
    /// to do: call it from the main thread, with its `MainThreadToken`.
    pub NOT_MAIN_THREAD = "gpu.not_main_thread";
    /// The window of the surface is unavailable: the system took the native window back (an
    /// application sent to the background); nothing executed. What to do: destroy the
    /// surface, and make it again when the window comes back.
    pub SURFACE_WINDOW_UNAVAILABLE = "gpu.surface.window_unavailable";
    /// A window of a kind the realization does not take; nothing made. What to do: give the
    /// window of the platform (AppKit under macOS, UIKit under the other systems of Apple).
    pub SURFACE_WINDOW_KIND_UNSUPPORTED = "gpu.surface.window_kind_unsupported";
    /// The surface refuses the path `copy`, and no other path is left; nothing made nor
    /// changed. What to do: read the paths tried and the refusal of each in the message;
    /// choose a path the surface takes in `gpu.surface.final_copy`.
    pub SURFACE_COPY_UNSUPPORTED = "gpu.surface.copy_unsupported";
    /// An image whose size, format or path are no longer those of its chain: let go, never
    /// held.
    /// What to do: acquire again; after a change of size, once the chain is recreated.
    pub SURFACE_IMAGE_STALE = "gpu.surface.image_stale";
    /// A target time, or a least duration, given to a present while the surface has a live
    /// display link, or a display link asked while a present at a time waits; nothing
    /// presented. What to do: present without a time under a link, or end the link.
    pub SURFACE_TARGET_TIME_WITH_LINK = "gpu.surface.target_time_with_link";
    /// A control of a display link whose surface is destroyed or whose link was replaced;
    /// nothing done. What to do: drop the control, and use the one of the live link.
    pub SURFACE_LINK_ENDED = "gpu.surface.link_ended";
    /// A latency or a range of rates of a display link outside what the API takes; nothing
    /// changed. What to do: give a value within the bounds the message names.
    pub SURFACE_LINK_OUT_OF_BOUNDS = "gpu.surface.link_out_of_bounds";
    /// A gate of the image asked of a device whose watcher does not run (never started, or
    /// ended as the device closes); nothing given. What to do: for a device opened outside
    /// the module, start its watcher (`GpuDevice::start_watch_on`); for the device of the
    /// module, ask again once `module_device` gives another device.
    pub DEVICE_UNWATCHED = "gpu.device_unwatched";
    /// Bytes or a table of shaders outside their seal: a signature that does not verify under
    /// the key of the build (or no key in the build), a table of another form, an artifact whose
    /// bytes are not those its table names, or a proof of another realization. Nothing reached
    /// the driver. What to do: seal the shaders again with the key of the build.
    pub ARTIFACT_UNSEALED = "gpu.artifact_unsealed";
    /// An artifact of shaders needs what the device does not carry, or carries without having
    /// turned it on at its opening; the refusal names each. Nothing reached the driver. What to
    /// do: build the artifact without the capability named, run on a device that carries it, or,
    /// for one only turned off, force it (`gpu.path.force`) and open the device again.
    pub ARTIFACT_NEEDS_UNSUPPORTED = "gpu.artifact_needs_unsupported";
    /// A stencil, or more than one sample per pixel, asked of a realization that makes neither
    /// yet; refused before any native call. What to do: draw without a stencil and with one
    /// sample per pixel until the realization makes them.
    pub STENCIL_OR_SAMPLES_UNSUPPORTED = "gpu.stencil_or_samples_unsupported";
    /// A pipeline recorded while it is not ready: its creation still runs, or failed. Nothing
    /// was recorded and nothing waits. What to do: skip the draw, or bind its fallback
    /// (`pipeline_fallbacks`); read its state (`gpu.pipeline.list`).
    pub PIPELINE_NOT_READY = "gpu.pipeline_not_ready";
    /// A pipeline that writes more targets of color than the device carries; refused before any
    /// native call. What to do: write at most the targets the refusal names, or split the pass.
    pub TARGETS_BEYOND_LIMIT = "gpu.targets_beyond_limit";
    /// An access declared by a pass that neither the cut at the border of its pass nor a wait of
    /// its submission orders after the last access of its resource; the submission is refused
    /// whole, before any native call. What to do: read the pass, the access and the last access
    /// the refusal names, and declare the cut (or the wait, across queues) that orders them.
    pub CUT_MISSING = "gpu.cut_missing";
    /// A command names a resource its pass did not declare with a compatible access (a target
    /// not declared written, a buffer of indirect arguments, of vertices or of indices not
    /// declared read, the source or the destination of a copy); the command is skipped and said.
    /// What to do: declare the access of the resource in the header of its pass.
    pub ACCESS_UNDECLARED = "gpu.access_undeclared";
    /// The table of the records of the check of the declared accesses is full: the buffer or the
    /// texture is not made. What to do: give resources back, or raise
    /// `gpu.validate.access_memory_permille`, the share of the memory budget given to the
    /// records, which takes effect at the next opening.
    pub ACCESS_RECORDS_FULL = "gpu.access_records_full";
    /// A pass uses a subresource of an image in another layout than the one it has, or a cut
    /// `Layout` names a layout the image does not have; the submission is refused whole, before
    /// any native call, by the strict verifier where the API has no layouts. What to do: read the
    /// pass and the image the refusal names, and declare the cut `Layout` that brings it.
    pub LAYOUT_MISMATCH = "gpu.layout_mismatch";
    /// Two resources placed on one range of a heap: one accessed after the other without a cut
    /// `Alias`; said by the strict verifier, never refused (what the card does). What to do:
    /// declare the cut `Alias` at the border of the pass that takes the range.
    pub ALIAS_STILL_LIVE = "gpu.alias_still_live";
    /// A resource read before anything wrote it since its making or since a cut `Discard`; said by
    /// the strict verifier, never refused. What to do: write it first, or read it in a later pass.
    pub READ_BEFORE_WRITTEN = "gpu.read_before_written";
    /// A pass declares a resource destroyed already; said by the strict verifier, never refused
    /// (no command can name it live). What to do: take it out of the declaration of the pass.
    pub RETIRED_STILL_DECLARED = "gpu.retired_still_declared";
    /// A resource used on another logical queue than its last access without a cut `Handoff`;
    /// said by the strict verifier, never refused (its content is undefined, not an invalid call).
    /// What to do: declare the cut `Handoff` from the queue it leaves to the one it goes to.
    pub HANDOFF_MISSING = "gpu.handoff_missing";
    /// A pipeline given back while it is still needed: its creation runs, or a live pipeline
    /// names it as its fallback. Nothing was given back. What to do: give it back once its
    /// creation ended (`gpu.pipeline.list`), after the pipelines that fall back on it.
    pub PIPELINE_IN_USE = "gpu.pipeline_in_use";
    /// The work of a node of the card panicked during an image (the lend of its tapes, their
    /// encoding, their submission, their taking back): the image is lost and its run failed; the
    /// next one runs. What to do: read the text of the panic in the journal, channel `task`.
    pub NODE_PANICKED = "gpu.node_panicked";
}

// The codes a boundary gives that the layer does not declare (yet): each written once, here, in
// their own list `BRIDGE_CODES`, outside `ALL` and `LIST`, so that the registry of the codes of
// the layer stays the one its design declares (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4). The
// realization turns each into a refusal of the layer; `gpu-L5` and `metal-dessin` move theirs into
// the list above, with what to do, when they declare them (`gpu-L6` moved those of the seal and of
// the stencil, which the reference backend gives too; `gpu-L5` those of the check of the declared
// accesses).
t3dd_base::error_codes! {
    list BRIDGE_CODES;
    /// The process opened as many devices as a device tag of a boundary can tell apart. What to
    /// do: keep a device open rather than open and close it again; a new process counts anew.
    pub DEVICE_OPENS_EXHAUSTED = "gpu.device_opens_exhausted";
    /// The readback slots of a boundary have no memory: of another device, or given back. What to
    /// do: read back through the device that made the slots, while it is open.
    pub READBACK_UNAVAILABLE = "gpu.readback_unavailable";
    /// A view a shader writes, on memory the processor sees. What to do: write through a view of
    /// a resource of the device's own memory.
    pub VIEW_NOT_ALLOWED = "gpu.view_not_allowed";
    /// A batch of a command pool is out, or its last one is not done on the GPU. What to do: take
    /// a spare pool, without waiting.
    pub POOL_BUSY = "gpu.pool_busy";
    /// The watcher of a boundary called from another thread than the one bound to it. What to do:
    /// call it from its own thread.
    pub NOT_WATCH_THREAD = "gpu.not_watch_thread";
    /// A batch given back to another command pool than its own. What to do: give it back to the
    /// pool that gave it.
    pub POOL_MISMATCH = "gpu.pool_mismatch";
    /// The row of the buttons of the system refused by the plan of the caller, a value to write
    /// that is not finite, or a plan that keeps the buttons a call just made. What to do: give a
    /// plan of finite values that the row can hold.
    pub SURFACE_BUTTON_ROW_INVALID = "gpu.surface.button_row_invalid";
}

#[cfg(test)]
mod tests {
    use super::{ALL, BRIDGE_CODES};

    /// The codes of the boundary alone stay out of the registry of the layer, and none is written
    /// twice.
    #[test]
    fn the_bridge_codes_stay_outside_the_registry() {
        for code in BRIDGE_CODES.codes {
            assert!(
                ALL.iter()
                    .all(|declared| declared.as_str() != code.as_str()),
                "{code:?}"
            );
        }
        for (index, code) in BRIDGE_CODES.codes.iter().enumerate() {
            assert!(
                BRIDGE_CODES.codes[index + 1..]
                    .iter()
                    .all(|other| other.as_str() != code.as_str()),
                "{code:?}"
            );
        }
    }

    /// The texts of the codes, written out here a second time on purpose: a code is a stable
    /// promise (a person, a script, the export read it), and the checks elsewhere compare a code
    /// with the very constant it gives, which a slip of a letter would pass.
    #[test]
    fn the_texts_of_the_codes_stay_as_promised() {
        let texts = |codes: &[&t3dd_base::ErrorCode]| -> Vec<&'static str> {
            codes.iter().map(|code| code.as_str()).collect()
        };
        let layer = [
            "gpu.adapter_below_floor",
            "gpu.adapter_not_found",
            "gpu.no_usable_adapter",
            "gpu.path_blocked",
            "gpu.native_refused",
            "gpu.table_full",
            "gpu.not_resident_yet",
            "gpu.stale_handle",
            "gpu.already_retiring",
            "gpu.use_after_destroy",
            "gpu.out_of_bounds",
            "gpu.invalid_description",
            "gpu.usage_mismatch",
            "gpu.case_taken",
            "gpu.upload_full",
            "gpu.region_submitted",
            "gpu.retire_full",
            "gpu.backend_absent",
            "gpu.name_refused",
            "gpu.account_refused",
            "gpu.processor_memory_refused",
            "gpu.setting_out_of_range",
            "gpu.tape_full",
            "gpu.queue_busy",
            "gpu.wrong_device",
            "gpu.readback_full",
            "gpu.readback_in_use",
            "gpu.readback_not_requested",
            "gpu.readback_abandoned",
            "gpu.kept_tape_writes_readback",
            "gpu.pool_exhausted",
            "gpu.kept_tape_names_upload_ring",
            "gpu.wait_in_frame",
            "gpu.background_in_frame",
            "gpu.wait_timed_out",
            "gpu.unknown_queue",
            "gpu.wait_not_submitted",
            "gpu.upload_region_busy",
            "gpu.not_main_thread",
            "gpu.surface.window_unavailable",
            "gpu.surface.window_kind_unsupported",
            "gpu.surface.copy_unsupported",
            "gpu.surface.image_stale",
            "gpu.surface.target_time_with_link",
            "gpu.surface.link_ended",
            "gpu.surface.link_out_of_bounds",
            "gpu.device_unwatched",
            "gpu.artifact_unsealed",
            "gpu.artifact_needs_unsupported",
            "gpu.stencil_or_samples_unsupported",
            "gpu.pipeline_not_ready",
            "gpu.targets_beyond_limit",
            "gpu.cut_missing",
            "gpu.access_undeclared",
            "gpu.access_records_full",
            "gpu.layout_mismatch",
            "gpu.alias_still_live",
            "gpu.read_before_written",
            "gpu.retired_still_declared",
            "gpu.handoff_missing",
            "gpu.pipeline_in_use",
            "gpu.node_panicked",
        ];
        assert_eq!(texts(ALL), layer);
        let bridge = [
            "gpu.device_opens_exhausted",
            "gpu.readback_unavailable",
            "gpu.view_not_allowed",
            "gpu.pool_busy",
            "gpu.not_watch_thread",
            "gpu.pool_mismatch",
            "gpu.surface.button_row_invalid",
        ];
        assert_eq!(texts(BRIDGE_CODES.codes), bridge);
    }
}
