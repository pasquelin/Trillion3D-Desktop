//! The samplers of the device and their cases in the table of samplers
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7; F7).
//!
//! A sampler is made from its description, its identifier written in its case, and a shader reads
//! it through that case only. Metal never changes it once made (page `MTLSamplerState`, read on
//! 2026-12-22): any thread may hold it, which the binding of the library says itself (`Send` and
//! `Sync`), so it needs no mark of ours. Two equal descriptions make two samplers of the engine,
//! each with its case and its life; Metal shares what is under them (page
//! `supportArgumentBuffers`, read on 2026-12-22).

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLDevice, MTLSamplerAddressMode, MTLSamplerDescriptor, MTLSamplerMinMagFilter,
    MTLSamplerMipFilter, MTLSamplerState,
};
use t3dd_gpu_words::{SamplerAddress, SamplerDesc, SamplerFilter};

use crate::device::BridgeDevice;
use crate::memory::NativeObject;
use crate::table::NativeSlot;
use crate::{BridgeError, keep_forever};

/// A sampler of Metal, named by its identifier in a case.
#[derive(Debug)]
pub(crate) struct SamplerObject(Retained<ProtocolObject<dyn MTLSamplerState>>);

impl SamplerObject {
    /// Makes the sampler of `desc` (`gpu.native_refused` if Metal makes none).
    pub(crate) fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        desc: &SamplerDesc,
    ) -> Result<Self, BridgeError> {
        device
            .newSamplerStateWithDescriptor(&native_description(desc))
            .map(Self)
            .ok_or(BridgeError::NativeRefused)
    }

    /// Its identifier, what its case holds.
    pub(crate) fn identifier(&self) -> u64 {
        self.0.gpuResourceID().to_raw()
    }

    /// Keeps it until the end of the process (P4).
    pub(crate) fn keep(&self) {
        keep_forever(&self.0);
    }
}

/// The description of Metal for `desc`: every field said, and the sampler one a shader reads
/// through a buffer of identifiers (`supportArgumentBuffers`).
fn native_description(desc: &SamplerDesc) -> Retained<MTLSamplerDescriptor> {
    let native = MTLSamplerDescriptor::new();
    native.setMagFilter(filter(desc.magnify));
    native.setMinFilter(filter(desc.minify));
    native.setMipFilter(match desc.between_levels {
        SamplerFilter::Nearest => MTLSamplerMipFilter::Nearest,
        SamplerFilter::Linear => MTLSamplerMipFilter::Linear,
    });
    native.setSAddressMode(address(desc.address_u));
    native.setTAddressMode(address(desc.address_v));
    native.setRAddressMode(address(desc.address_w));
    native.setSupportArgumentBuffers(true);
    native
}

/// The filter of Metal inside a level.
fn filter(filter: SamplerFilter) -> MTLSamplerMinMagFilter {
    match filter {
        SamplerFilter::Nearest => MTLSamplerMinMagFilter::Nearest,
        SamplerFilter::Linear => MTLSamplerMinMagFilter::Linear,
    }
}

/// What a sampler of Metal does past the edge.
fn address(address: SamplerAddress) -> MTLSamplerAddressMode {
    match address {
        SamplerAddress::Clamp => MTLSamplerAddressMode::ClampToEdge,
        SamplerAddress::Repeat => MTLSamplerAddressMode::Repeat,
        SamplerAddress::Mirror => MTLSamplerAddressMode::MirrorRepeat,
    }
}

impl BridgeDevice {
    /// Creates the sampler of `desc` and writes its identifier in the case `case` of the table of
    /// samplers (F7): refused past the table (`gpu.invalid_description`), or if a sampler holds the
    /// case, before any native call; the case is given back if Metal makes none
    /// (`gpu.native_refused`). Off the image. Released in two steps, as a view: its case holds the
    /// neutral sampler first.
    pub fn create_sampler(&self, desc: &SamplerDesc, case: u32) -> Result<NativeSlot, BridgeError> {
        let cases = &self.bind_table().samplers;
        crate::autorelease::per_call(|| {
            self.publish_sampler(|| {
                let index = cases.take(case)?;
                let made = SamplerObject::new(self.native(), desc).and_then(|sampler| {
                    cases.write(index, sampler.identifier())?;
                    Ok(sampler)
                });
                if made.is_err() {
                    cases.give_back(case);
                }
                Ok(NativeObject::Sampler {
                    _sampler: made?,
                    case,
                })
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{allocations, options, paths};
    use crate::device::{OpenedDevice, open};
    use crate::table::{NotYet, ReleaseRefusal};
    use crate::test_support::Must;

    /// Fixed (test): the service points after which the epoch of a retirement is reached, nothing
    /// in flight.
    const SETTLING: usize = 4;

    /// Service points until nothing retired before is still named.
    fn settle(opened: &mut OpenedDevice) {
        for _ in 0..SETTLING {
            opened.service.service(&opened.device).must();
        }
    }

    /// `every_field_of_a_sampler_is_said_to_metal`: each of the 216 descriptions gives a
    /// description of Metal whose every field is the one asked, read back from it, and that a
    /// buffer of identifiers may name. Fault seen failing: the addresses down and in depth
    /// exchanged.
    #[test]
    fn every_field_of_a_sampler_is_said_to_metal() {
        use objc2_metal::{
            MTLSamplerAddressMode as Mode, MTLSamplerMinMagFilter as Inside,
            MTLSamplerMipFilter as Between,
        };
        let filters = [
            (SamplerFilter::Nearest, Inside::Nearest, Between::Nearest),
            (SamplerFilter::Linear, Inside::Linear, Between::Linear),
        ];
        let addresses = [
            (SamplerAddress::Clamp, Mode::ClampToEdge),
            (SamplerAddress::Repeat, Mode::Repeat),
            (SamplerAddress::Mirror, Mode::MirrorRepeat),
        ];
        // The digits of the rank of a description: a filter each for the first three, an address
        // each for the last three.
        let count = filters.len().pow(3) * addresses.len().pow(3);
        for rank in 0..count {
            let mut left = rank;
            let mut digit = |base: usize| {
                let digit = left % base;
                left /= base;
                digit
            };
            let [magnify, minify, between] = [(); 3].map(|()| filters[digit(filters.len())]);
            let [across, down, deep] = [(); 3].map(|()| addresses[digit(addresses.len())]);
            let native = native_description(&SamplerDesc {
                magnify: magnify.0,
                minify: minify.0,
                between_levels: between.0,
                address_u: across.0,
                address_v: down.0,
                address_w: deep.0,
            });
            assert_eq!(native.magFilter(), magnify.1, "{rank}");
            assert_eq!(native.minFilter(), minify.1, "{rank}");
            assert_eq!(native.mipFilter(), between.2, "{rank}");
            assert_eq!(native.sAddressMode(), across.1, "{rank}");
            assert_eq!(native.tAddressMode(), down.1, "{rank}");
            assert_eq!(native.rAddressMode(), deep.1, "{rank}");
            assert!(native.supportArgumentBuffers(), "{rank}");
        }
    }

    /// `a_case_holds_its_sampler_then_the_neutral_one` (§3.7; the two steps of a view): the case of
    /// a sampler holds its identifier; a case held, or past the table, is refused, nothing counted;
    /// two equal descriptions have a case and a life each. Retired, a sampler keeps its case until
    /// the epoch; the first step writes the neutral identifier in it, and
    /// the case is free only once the sampler is given back. A table whose every case is held
    /// refuses one more (`gpu.table_full`). On each path. Faults seen failing: the neutral
    /// identifier not written; the case not given back.
    #[test]
    fn a_case_holds_its_sampler_then_the_neutral_one() {
        /// The cases of the two samplers.
        const CASES: [u32; 2] = [3, 5];
        for (adapter, api) in paths() {
            let asked = options(api);
            let cases = u32::try_from(asked.sampler_cases).must();
            let mut opened = open(adapter, &asked).must();
            let device = &opened.device;
            let linear = SamplerDesc {
                magnify: SamplerFilter::Linear,
                ..SamplerDesc::default()
            };
            let held = |opened: &OpenedDevice, case: u32| {
                opened
                    .device
                    .bind_table()
                    .samplers
                    .read(case as usize)
                    .must()
            };
            let neutral = device.bind_table().neutral_sampler();
            let [first, second] = CASES.map(|case| device.create_sampler(&linear, case).must());
            for case in 0..cases {
                assert_eq!(
                    held(&opened, case) != neutral,
                    CASES.contains(&case),
                    "{api:?}: {case}"
                );
            }
            let refused = |case| device.create_sampler(&linear, case).err();
            assert_eq!(refused(CASES[0]), Some(BridgeError::CaseTaken));
            assert_eq!(refused(cases), Some(BridgeError::InvalidDescription));
            device.retire(first).must();
            assert_eq!(refused(CASES[0]), Some(BridgeError::CaseTaken));
            settle(&mut opened);
            assert_ne!(held(&opened, CASES[0]), neutral, "{api:?}: still its own");
            assert_eq!(
                opened.service.release(&opened.device, first),
                Err(ReleaseRefusal::NotYet(NotYet::StepPoint)),
                "{api:?}"
            );
            assert_eq!(held(&opened, CASES[0]), neutral, "{api:?}: emptied first");
            assert_ne!(held(&opened, CASES[1]), neutral, "{api:?}: its own life");
            let refused = opened.device.create_sampler(&linear, CASES[0]).err();
            assert_eq!(refused, Some(BridgeError::CaseTaken), "{api:?}");
            settle(&mut opened);
            opened.service.release(&opened.device, first).must();
            // Every case but the second's is free, and none is lost by a refusal.
            for case in (0..cases).filter(|case| *case != CASES[1]) {
                opened.device.create_sampler(&linear, case).must();
            }
            let refused = opened.device.create_sampler(&linear, CASES[1]).err();
            assert_eq!(refused, Some(BridgeError::TableFull), "{api:?}");
            opened.device.retire(second).must();
        }
    }

    /// `releasing_a_sampler_allocates_nothing`: the two steps of the release of a sampler, played at
    /// the service point of an image, allocate nothing, on each path. Without the debug assertions:
    /// with them, `objc2` checks each message, and allocates. Fault seen failing: a list
    /// made in the first step.
    #[test]
    #[ignore = "run by the step bridge-alloc of tools/check.sh, without debug assertions"]
    fn releasing_a_sampler_allocates_nothing() {
        for (adapter, api) in paths() {
            let mut opened = open(adapter, &options(api)).must();
            let sampler = opened
                .device
                .create_sampler(&SamplerDesc::default(), 0)
                .must();
            opened.device.retire(sampler).must();
            settle(&mut opened);
            // What a thread reserves once, at its first reading of the table.
            crate::prime_this_thread();
            let (counted, step) = allocations(|| opened.service.release(&opened.device, sampler));
            assert_eq!(step, Err(ReleaseRefusal::NotYet(NotYet::StepPoint)));
            assert_eq!(counted, 0, "{api:?}: the first step");
            settle(&mut opened);
            let (counted, step) = allocations(|| opened.service.release(&opened.device, sampler));
            assert_eq!(step, Ok(()));
            assert_eq!(counted, 0, "{api:?}: the second step");
        }
    }
}
