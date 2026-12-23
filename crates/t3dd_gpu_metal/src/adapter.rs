//! The adapters of Metal and their capabilities, by family (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.5, §3.6,
//! F1): what the boundary reads of each, turned into the identity and the profile of the layer.

use core::any::Any;

use t3dd_gpu::{
    AdapterId, AdapterKind, AdapterMemory, ApiFamily, BackendOptions, CapabilityProfile,
    DeviceBackend, DeviceOptions, DriverIdentity, DynamicStates, FloorVerdict, GpuAdapterInfo,
    GpuApiLevel, GpuBackend, GpuCapabilities, GpuError, GpuLimits, LinkSet, Technique,
    intern_adapter_name,
};
use t3dd_metal_bridge as bridge;

/// The realization of Metal: the adapters the boundary listed, and their identities.
#[derive(Debug)]
pub(crate) struct MetalBackend {
    /// What the boundary read of each adapter, in the order of the layer's list.
    read: Vec<bridge::AdapterInfo>,
}

/// Makes the realization: its adapters listed once (F1). Off the image.
///
/// # Errors
///
/// None today: a system without an adapter lists none, and the layer says so by name.
pub(crate) fn make(_options: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
    Ok(Box::new(MetalBackend {
        read: bridge::adapters(),
    }))
}

impl GpuBackend for MetalBackend {
    fn adapters(&mut self) -> Result<Vec<GpuAdapterInfo>, GpuError> {
        self.read = bridge::adapters();
        self.read.iter().map(adapter_info).collect()
    }

    fn open(
        &mut self,
        adapter: AdapterId,
        capabilities: &GpuCapabilities,
        options: &DeviceOptions,
    ) -> Result<Box<dyn DeviceBackend>, GpuError> {
        let read = self
            .read
            .iter()
            .find(|read| read.registry_id == adapter.0)
            .ok_or(GpuError::AdapterNotFound {
                asked: t3dd_gpu::AdapterAsked::Id(adapter),
            })?;
        let device = crate::device::open(read.registry_id, capabilities, options)?;
        Ok(Box::new(device))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The identity and the profile of an adapter the boundary read. A name longer than
/// `name.max_bytes` is cut and marked before it is interned, the adapter kept
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): only a full table of names refuses it.
fn adapter_info(read: &bridge::AdapterInfo) -> Result<GpuAdapterInfo, GpuError> {
    let name = intern_adapter_name(&read.name).map_err(|error| GpuError::NameRefused {
        what: "the name of an adapter",
        error,
    })?;
    Ok(GpuAdapterInfo {
        id: AdapterId(read.registry_id),
        kind: if read.unified_memory {
            AdapterKind::Integrated
        } else {
            AdapterKind::Discrete
        },
        name,
        driver: DriverIdentity {
            vendor: 0,
            device: 0,
            driver_version: 0,
            // The layer puts the version of the system in it as it lists (§3.6).
            os_version: 0,
            api: if read.metal4 {
                GpuApiLevel::Metal4
            } else {
                GpuApiLevel::Metal3
            },
        },
        unified_memory: read.unified_memory,
        floor: floor_of(read),
        displays: Box::default(),
        profile: profile_of(read),
    })
}

/// What an adapter without an Apple family is, by the system of the target.
struct WithoutAppleFamily {
    /// The name of its family, as `gpu.family` publishes it.
    name: &'static str,
    /// Why it is under the floor.
    reason: &'static str,
    /// Whether it renders by tiles.
    tiles: bool,
}

/// Under macOS, a Mac with an Intel processor (family Mac2), its card of Intel or of AMD: every
/// Mac with an Apple GPU has an Apple family from the floor up.
#[cfg(target_os = "macos")]
const WITHOUT_APPLE_FAMILY: WithoutAppleFamily = WithoutAppleFamily {
    name: "mac2",
    reason: "Mac with an Intel processor (family Mac2)",
    // A card of Intel or of AMD renders at once.
    tiles: false,
};

/// Under the other systems of Apple, whose GPUs are all of Apple: a family under the floor.
#[cfg(not(target_os = "macos"))]
const WITHOUT_APPLE_FAMILY: WithoutAppleFamily = WithoutAppleFamily {
    name: "apple_under_apple7",
    reason: "an Apple family under Apple7",
    tiles: true,
};

/// Fixed (format): why an adapter with an Apple family is under the floor of the system.
const SYSTEM_UNDER_FLOOR: &str = "the version of the system is under its floor";
/// Fixed (format): why an adapter with an Apple family is under the floor of its argument
/// buffers.
const ARGUMENT_BUFFERS_UNDER_FLOOR: &str = "argument buffers under the second tier";
/// Fixed (format): why an adapter with an Apple family misses what the boundary names, when it
/// names something else.
const UNDER_FLOOR: &str = "under the floor of the realization";

/// The verdict of an adapter against the floor, by name (§3.6): an adapter without an Apple
/// family, from the floor up, is refused by the family it misses, with its reason; one with a
/// family, by what it misses, with the reason of that.
fn floor_of(read: &bridge::AdapterInfo) -> FloorVerdict {
    match (read.floor, read.family) {
        (bridge::FloorVerdict::Meets, _) => FloorVerdict::Meets,
        (bridge::FloorVerdict::Below { missing }, None) => FloorVerdict::Below {
            missing,
            reason: WITHOUT_APPLE_FAMILY.reason,
        },
        (bridge::FloorVerdict::Below { missing }, Some(_)) => FloorVerdict::Below {
            missing,
            reason: match missing {
                bridge::MISSING_SYSTEM_VERSION => SYSTEM_UNDER_FLOOR,
                bridge::MISSING_ARGUMENT_BUFFERS => ARGUMENT_BUFFERS_UNDER_FLOOR,
                _ => UNDER_FLOOR,
            },
        },
    }
}

/// The name of a family, as `gpu.family` publishes it.
fn family_name(family: Option<bridge::AppleFamily>) -> &'static str {
    match family {
        Some(bridge::AppleFamily::Apple7) => "apple7",
        Some(bridge::AppleFamily::Apple8) => "apple8",
        Some(bridge::AppleFamily::Apple9) => "apple9",
        Some(bridge::AppleFamily::Apple10) => "apple10",
        None => WITHOUT_APPLE_FAMILY.name,
    }
}

/// The links of the Metal column an adapter carries, technique by technique: every link of
/// its cell, the links of Metal 4 only on an adapter that takes Metal 4, but for what its family
/// lacks: the 64-bit atomics, whole from Apple9 on (§3.5, table of paths); the session of a
/// headset, whose option the realization does not take; the copies into and out of a texture of
/// depth, which the boundary does not carry before its states of depth (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6), until `metal-L2` opens them;
/// and the samples of the times of the card at the borders of the stages, the path of Metal 3.
fn links_of(read: &bridge::AdapterInfo) -> [LinkSet; Technique::COUNT] {
    Technique::ALL.map(|technique| {
        let lacks = match technique {
            Technique::Atomic64 => read
                .family
                .is_none_or(|family| family < bridge::AppleFamily::Apple9),
            Technique::XrSession | Technique::DepthTextureCopy | Technique::DepthTextureRead => {
                true
            }
            _ => false,
        };
        if lacks {
            return LinkSet::NONE;
        }
        technique
            .row()
            .cell(ApiFamily::Metal)
            .iter()
            .enumerate()
            .filter(|(_, link)| read.metal4 || !link.metal4_only)
            // The samples at the borders of the stages, the path of Metal 3, are not carried yet.
            .filter(|(_, link)| technique != Technique::Timing || link.metal4_only)
            .fold(LinkSet::NONE, |links, (rank, _)| links.with(rank))
    })
}

/// The step of the offset in the buffer of a copy from a texture to a buffer, the one the
/// boundary checks (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
const TEXTURE_TO_BUFFER_STEP: u32 =
    t3dd_base::exact_u32_of_u64(bridge::APPLE_TEXTURE_TO_BUFFER_ALIGNMENT);

/// The targets of color of a pass of Metal, the boundary's own (*Metal Feature Set Tables*).
const COLOR_TARGETS: u32 = {
    let targets = bridge::APPLE_COLOR_TARGETS_PER_PASS;
    assert!(targets <= u32::MAX as usize);
    targets as u32
};

/// Fixed (standard): the step of the offset of a copy from a buffer to a texture and of its
/// rows, under Metal: the texel alone, which the format gives (*Metal Feature Set Tables*;
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
const TEXEL_STEP_ALONE: u32 = 1;

/// The profile of an adapter: the Metal column, its family, its links, its memory and the
/// limits the boundary reads (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8). A GPU of Apple renders
/// by tiles; one without an Apple family is a card of a Mac with an Intel processor under macOS,
/// which renders at once, and a GPU of Apple under its floor elsewhere. Metal has no heap of
/// descriptors: its size is none.
fn profile_of(read: &bridge::AdapterInfo) -> CapabilityProfile {
    CapabilityProfile {
        column: ApiFamily::Metal,
        family: family_name(read.family),
        links: links_of(read),
        tile_based: read.family.is_some() || WITHOUT_APPLE_FAMILY.tiles,
        render_pass_tier: None,
        memory: AdapterMemory {
            device_bytes: read.recommended_working_set_bytes,
            budget_bytes: read.recommended_working_set_bytes,
        },
        limits: GpuLimits {
            resource_slots: read.resource_slots,
            sampler_slots: read.sampler_slots,
            max_buffer_bytes: read.max_buffer_bytes,
            max_texture_2d_side: read.max_texture_2d_side,
            max_group_threads: read.max_group_threads,
            descriptor_bytes: 0,
            upload_align_bytes: bridge::upload_slice_alignment(),
            texture_to_buffer_align_bytes: TEXTURE_TO_BUFFER_STEP,
            buffer_to_texture_align_bytes: TEXEL_STEP_ALONE,
            copy_row_pitch_align_bytes: TEXEL_STEP_ALONE,
            // A view of a buffer is its address: it names as much as a buffer holds.
            buffer_view_bytes: read.max_buffer_bytes,
            buffer_view_align_bytes: bridge::APPLE_BUFFER_VIEW_ALIGNMENT,
            color_targets: COLOR_TARGETS,
            // The encoder of a pass sets the depth, the faces and the bias, but no command of a
            // tape carries them yet: none is folded out of the key of a pipeline
            // (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (c)).
            dynamic_states: DynamicStates::NONE,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An adapter as the boundary would read it.
    fn read(family: Option<bridge::AppleFamily>, metal4: bool) -> bridge::AdapterInfo {
        bridge::AdapterInfo {
            registry_id: 7,
            name: "an adapter".into(),
            unified_memory: true,
            low_power: false,
            removable: false,
            headless: false,
            family,
            metal4,
            max_buffer_bytes: 1 << 30,
            max_texture_2d_side: 16_384,
            max_group_threads: 1_024,
            sampler_slots: 1_024,
            resource_slots: 1_000_000,
            recommended_working_set_bytes: 1 << 32,
            floor: match family {
                Some(_) => bridge::FloorVerdict::Meets,
                None => bridge::FloorVerdict::Below {
                    missing: bridge::MISSING_APPLE_FAMILY,
                },
            },
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn mac_with_intel_processor_is_refused_by_name() {
        let intel = read(None, false);
        let listed = adapter_info(&intel);
        let Ok(listed) = listed else {
            panic!("the adapter is listed: {listed:?}");
        };
        assert_eq!(
            listed.floor,
            FloorVerdict::Below {
                missing: bridge::MISSING_APPLE_FAMILY,
                reason: "Mac with an Intel processor (family Mac2)",
            }
        );
        assert_eq!(listed.profile.family, "mac2");
    }

    /// `the_profile_says_the_steps_of_the_copies_of_texels` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
    /// line 2): the offset of a copy from a texture on the step the boundary checks, the other
    /// offset and the rows on the texel alone; the step of a slice of the upload ring a multiple of
    /// the offset of a copy to a texture, a slice being its source. Fault seen failing: the step
    /// from a texture left at 1, a copy at one texel passes the layer and the boundary refuses it.
    #[test]
    fn the_profile_says_the_steps_of_the_copies_of_texels() {
        let limits = profile_of(&read(Some(bridge::AppleFamily::Apple7), true)).limits;
        assert_eq!(
            u64::from(limits.texture_to_buffer_align_bytes),
            bridge::APPLE_TEXTURE_TO_BUFFER_ALIGNMENT
        );
        assert_eq!(limits.buffer_to_texture_align_bytes, 1);
        assert_eq!(limits.copy_row_pitch_align_bytes, 1);
        assert!(
            limits
                .upload_align_bytes
                .is_multiple_of(limits.buffer_to_texture_align_bytes)
        );
    }

    #[test]
    fn an_adapter_without_an_apple_family_is_named_by_its_system() {
        let listed = adapter_info(&read(None, false));
        let Ok(listed) = listed else {
            panic!("the adapter is listed: {listed:?}");
        };
        let FloorVerdict::Below { reason, .. } = listed.floor else {
            panic!("the adapter is below the floor: {:?}", listed.floor);
        };
        // A Mac is named only under macOS.
        let macos = cfg!(target_os = "macos");
        assert_eq!(reason.contains("Mac"), macos, "{reason}");
        assert_eq!(listed.profile.family == "mac2", macos);
    }

    /// `only_a_gpu_of_apple_renders_by_tiles` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.6, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9
    /// (a)): an adapter of an Apple family renders by tiles; one without, under macOS a card of
    /// Intel or AMD, at once. Fault posed: every adapter of Metal said to render by tiles, the
    /// test falls under macOS.
    #[test]
    fn only_a_gpu_of_apple_renders_by_tiles() {
        assert!(profile_of(&read(Some(bridge::AppleFamily::Apple8), true)).tile_based);
        // Under macOS, an adapter without an Apple family is a card of Intel or AMD, which
        // renders at once; elsewhere, every GPU is of Apple.
        let without = profile_of(&read(None, false));
        assert_eq!(without.tile_based, !cfg!(target_os = "macos"));
    }

    /// An adapter with a family under the floor is refused with the reason of what the boundary
    /// says it misses, read from the names the boundary exports. Fault posed, seen failing: a
    /// name of the boundary changed, the copies of the realization left behind.
    #[test]
    fn a_reason_follows_what_the_boundary_says_missing() {
        let below = |missing| {
            let mut adapter = read(Some(bridge::AppleFamily::Apple8), true);
            adapter.floor = bridge::FloorVerdict::Below { missing };
            floor_of(&adapter)
        };
        for (missing, reason) in [
            (bridge::MISSING_SYSTEM_VERSION, SYSTEM_UNDER_FLOOR),
            (
                bridge::MISSING_ARGUMENT_BUFFERS,
                ARGUMENT_BUFFERS_UNDER_FLOOR,
            ),
            (bridge::MISSING_APPLE_FAMILY, UNDER_FLOOR),
        ] {
            assert_eq!(below(missing), FloorVerdict::Below { missing, reason });
        }
    }

    #[test]
    fn metal4_links_follow_the_adapter() {
        let binding = Technique::Binding.rank();
        let cell = Technique::Binding.row().cell(ApiFamily::Metal);
        let metal4 = links_of(&read(Some(bridge::AppleFamily::Apple8), true));
        let metal3 = links_of(&read(Some(bridge::AppleFamily::Apple8), false));
        for (rank, link) in cell.iter().enumerate() {
            assert!(metal4[binding].carries(rank));
            assert_eq!(metal3[binding].carries(rank), !link.metal4_only);
        }
        let timing = Technique::Timing.rank();
        assert_ne!(metal4[timing], LinkSet::NONE);
        assert_eq!(
            metal3[timing],
            LinkSet::NONE,
            "no time of the card under Metal 3"
        );
        let atomic = Technique::Atomic64.rank();
        assert_eq!(
            metal4[atomic],
            LinkSet::NONE,
            "Apple8 lacks the 64-bit atomics"
        );
        let apple9 = links_of(&read(Some(bridge::AppleFamily::Apple9), true));
        assert_ne!(apple9[atomic], LinkSet::NONE);
    }

    /// Fixed (test): the two templates of the records of a refusal of an adapter, as the layer
    /// writes them (`say_refused_adapter`): the records of this test, told by their site.
    const REFUSAL_TEMPLATES: [&str; 2] = [
        "the realization {} did not take the adapter rank:{}: it misses {} ({})",
        "the realization {} names the adapter rank:{} {}",
    ];

    /// The records of the journal a refusal wrote: per record, whether a
    /// value was dropped, and its values, each text with whether it was cut.
    struct Records {
        /// The text that tells the records of a refusal of this test: its realization, in a
        /// record of one of the templates of a refusal.
        realization: &'static str,
        /// The records that hold it.
        found: Vec<(bool, Vec<(String, bool)>)>,
    }

    impl t3dd_journal::JournalSink for Records {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            let args = entry.message_args();
            let view = args.view();
            let values: Vec<(String, bool)> = view
                .values()
                .map(|value| match value {
                    t3dd_base::ArgValue::Text { text, truncated } => (text.to_owned(), truncated),
                    t3dd_base::ArgValue::Unsigned(number) => (number.to_string(), false),
                    t3dd_base::ArgValue::Name(raw) => (
                        t3dd_collections::NameId::from_raw(raw)
                            .map_or("", t3dd_collections::NameId::text)
                            .to_owned(),
                        false,
                    ),
                    other => (format!("{other:?}"), false),
                })
                .collect();
            let of_a_refusal = entry
                .site()
                .is_some_and(|site| REFUSAL_TEMPLATES.contains(&site.format()));
            if of_a_refusal
                && values
                    .first()
                    .is_some_and(|(text, _)| text == self.realization)
            {
                self.found.push((view.dropped(), values));
            }
        }

        fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
    }

    /// `the_floor_line_holds_every_metal_verdict` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (e),
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` and `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2): for each pair (`missing`, `reason`) an adapter of Metal may
    /// be refused with, the record of the verdict `say_refused_adapter` writes, read in the
    /// history of the journal, is whole (no value cut, none dropped); a name of 256 bytes goes in
    /// its own record, interned cut at a character and marked; a record of another site that
    /// names the realization first is not taken for one of them. Faults seen failing: a reason of
    /// a refusal past what a text of a record holds; the records told by their realization alone.
    #[test]
    fn the_floor_line_holds_every_metal_verdict() {
        // The realization as the module names it, the value `metal` of `gpu.backend`: its
        // records are this test's, no other test of this program refusing an adapter.
        let realization = "metal";
        /// The bytes of the longest name Vulkan writes, its closing zero included.
        const NAME_BYTES: usize = 256;
        /// The rounds of draining the journal before its history is read. Written here rather
        /// than taken from `t3dd_journal::test_support::settle`: the tests of this crate also
        /// build under the profile `bridge-alloc`, without debug assertions, where the aids of
        /// the journal are not compiled (two barriers, `docs/regles/07-conventions-rust.md`).
        const DRAINS: u32 = 2;
        let below = |family, missing| bridge::AdapterInfo {
            floor: bridge::FloorVerdict::Below { missing },
            ..read(family, false)
        };
        let family = Some(bridge::AppleFamily::Apple8);
        let verdicts: Vec<(&str, &str)> = [
            read(None, false),
            below(family, bridge::MISSING_SYSTEM_VERSION),
            below(family, bridge::MISSING_ARGUMENT_BUFFERS),
        ]
        .iter()
        .filter_map(|adapter| match floor_of(adapter) {
            FloorVerdict::Below { missing, reason } => Some((missing, reason)),
            FloorVerdict::Meets => None,
        })
        .collect();
        assert_eq!(verdicts.len(), 3, "every refusal is below the floor");
        let name = "\u{e9}".repeat(NAME_BYTES / 2);
        let interned = intern_adapter_name(&name)
            .unwrap_or_else(|error| panic!("the name is interned: {error:?}"));
        assert!(interned.text().len() < name.len(), "the name is cut");
        assert!(interned.text().ends_with('\u{2026}'), "the cut is marked");
        let before = t3dd_journal::newest_sequence();
        // A record of another site that names the realization first, as another test of this
        // program may write meanwhile: never one of this test's.
        t3dd_journal::journal!(
            warn,
            t3dd_gpu::GPU_CHANNEL,
            "the realization {} reads its adapters",
            realization
        );
        for (rank, (missing, reason)) in verdicts.iter().enumerate() {
            t3dd_gpu::say_refused_adapter(
                realization,
                rank,
                interned,
                t3dd_gpu::RefusedWhy::Below { missing, reason },
            );
        }
        let mut drained = 0;
        while drained < DRAINS {
            if t3dd_journal::drain().busy {
                std::thread::yield_now();
            } else {
                drained += 1;
            }
        }
        let mut records = Records {
            realization,
            found: Vec::new(),
        };
        // Every channel: the realization named tells the records of this test.
        t3dd_journal::read_after(before, &t3dd_journal::JournalFilter::ALL, &mut records);
        let whole = |text: &str| (text.to_owned(), false);
        let expected: Vec<(bool, Vec<(String, bool)>)> = verdicts
            .iter()
            .enumerate()
            .flat_map(|(rank, (missing, reason))| {
                let rank = rank.to_string();
                [
                    (
                        false,
                        vec![
                            whole(realization),
                            whole(&rank),
                            whole(missing),
                            whole(reason),
                        ],
                    ),
                    (
                        false,
                        vec![whole(realization), whole(&rank), whole(interned.text())],
                    ),
                ]
            })
            .collect();
        assert_eq!(records.found, expected);
    }

    #[test]
    fn the_adapters_of_the_machine_are_listed() {
        let mut backend = MetalBackend { read: Vec::new() };
        let listed = backend.adapters();
        let Ok(listed) = listed else {
            panic!("the adapters are listed: {listed:?}");
        };
        assert!(
            listed
                .iter()
                .all(|adapter| adapter.profile.column == ApiFamily::Metal)
        );
    }
}
