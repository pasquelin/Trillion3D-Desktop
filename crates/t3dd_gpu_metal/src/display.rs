//! Which device of Metal drives a display (`docs/design/gpu.md` amendment 50; `presentation.md`
//! §3.8, amendment 24): asked display by display, by the identifier the system gives the display,
//! the one a window reads of its display. Under macOS, the one safe question of Core Graphics,
//! `CGDirectDisplayCopyCurrentMetalDevice`, whose device is compared by the identifier of its
//! registry; the displays are never listed (`CGGetOnlineDisplayList` and its kin take raw
//! pointers: not safe). The other systems of Apple have no such question: the realization cannot
//! say. Off the image: when a surface is made.

use t3dd_base::DisplayKey;

/// Whether the device of Metal of the registry identifier `registry` drives `display` now; `None`
/// where the system has no such question. A display the system does not know, and the null
/// display, are driven by none.
#[cfg(target_os = "macos")]
pub(crate) fn drives(registry: u64, display: DisplayKey) -> Option<bool> {
    use objc2_metal::MTLDevice as _;
    // An identifier of Core Graphics is 32 bits wide: a wider key names no display of it. The
    // null display names none either, though the question answers it with the device of the main
    // display.
    let Ok(display) = u32::try_from(display.0) else {
        return Some(false);
    };
    if display == objc2_core_graphics::kCGNullDirectDisplay {
        return Some(false);
    }
    Some(
        objc2_core_graphics::CGDirectDisplayCopyCurrentMetalDevice(display)
            .is_some_and(|device| device.registryID() == registry),
    )
}

/// Under the other systems of Apple: no question of the system ties a display to a device.
#[cfg(not(target_os = "macos"))]
pub(crate) fn drives(_registry: u64, _display: DisplayKey) -> Option<bool> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_core_graphics::{
        CGDirectDisplayCopyCurrentMetalDevice, CGMainDisplayID, kCGNullDirectDisplay,
    };
    use objc2_metal::MTLDevice as _;
    use t3dd_base::DisplayKey;
    use t3dd_gpu::{AdapterChoice, AdapterId, BackendOptions, DeviceOptions, GpuSystem};

    /// `the_device_of_the_main_display_says_it_drives_it` (`docs/design/gpu.md` amendment 50):
    /// the device opened on the adapter the system names for its main display says, through the
    /// layer, that it drives that display, by the identifier a window reads of it; a key no
    /// display of the system has, and the null display, are driven by none. Skipped without a
    /// display, or when the adapter of the main display is under the floor. Faults seen failing:
    /// the realization that says nothing (`None`: the layer reads the displays of the listing,
    /// empty under Metal); the registry compared to the rank of the adapter.
    #[test]
    fn the_device_of_the_main_display_says_it_drives_it() {
        let main = CGMainDisplayID();
        if main == kCGNullDirectDisplay {
            eprintln!("skipped: no display");
            return;
        }
        let Some(registry) =
            CGDirectDisplayCopyCurrentMetalDevice(main).map(|device| device.registryID())
        else {
            eprintln!("skipped: no device of Metal drives the main display");
            return;
        };
        let mut system = (crate::REALIZATION.make)(&BackendOptions::default())
            .and_then(|backend| GpuSystem::new(backend, None))
            .unwrap_or_else(|error| panic!("the adapters of Metal are listed: {error:?}"));
        let Ok(adapter) = system.choose(AdapterChoice::Id(AdapterId(registry)), false, None) else {
            eprintln!("skipped: the adapter of the main display is under the floor");
            return;
        };
        let device = system
            .open(adapter, &DeviceOptions::default())
            .unwrap_or_else(|error| panic!("a device of Metal opens: {error:?}"));
        assert_eq!(
            device.drives_display(DisplayKey(u64::from(main))),
            Some(true),
            "the device drives the main display"
        );
        assert_eq!(device.drives_display(DisplayKey(u64::MAX)), Some(false));
        assert_eq!(
            device.drives_display(DisplayKey(u64::from(kCGNullDirectDisplay))),
            Some(false)
        );
    }
}
