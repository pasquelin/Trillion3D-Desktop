//! Which device of Metal drives a display (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): asked display by
//! display, by the identifier Core Graphics gives the display, the one a window reads of its
//! display. Under macOS, the one safe question of Core Graphics,
//! `CGDirectDisplayCopyCurrentMetalDevice`, whose device is compared by the identifier of its
//! registry; the displays are never listed (`CGGetOnlineDisplayList` and its kin take raw
//! pointers: not safe). The other systems of Apple have no such question. No `unsafe`: both calls
//! are safe in their bindings. Off the image: when a surface is made.

/// Whether the device of Metal of the registry identifier `registry` drives the display `display`
/// (an identifier of Core Graphics, widened) now; `None` where the system has no such question.
/// A display the system does not know, a key wider than an identifier of Core Graphics, and the
/// null display are driven by none. One call to the system, no allocation of Rust.
#[cfg(target_os = "macos")]
pub fn drives_display(registry: u64, display: u64) -> Option<bool> {
    use objc2_core_graphics::{CGDirectDisplayCopyCurrentMetalDevice, kCGNullDirectDisplay};
    use objc2_metal::MTLDevice as _;
    // An identifier of Core Graphics is 32 bits wide: a wider key names no display of it. The
    // null display names none either, though the question answers it with the device of the main
    // display.
    let Ok(display) = u32::try_from(display) else {
        return Some(false);
    };
    if display == kCGNullDirectDisplay {
        return Some(false);
    }
    Some(crate::autorelease::per_call(|| {
        CGDirectDisplayCopyCurrentMetalDevice(display)
            .is_some_and(|device| device.registryID() == registry)
    }))
}

/// Under the other systems of Apple: no question of the system ties a display to a device.
#[cfg(not(target_os = "macos"))]
pub fn drives_display(_registry: u64, _display: u64) -> Option<bool> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2_core_graphics::{CGMainDisplayID, kCGNullDirectDisplay};

    use super::drives_display;

    /// `one_adapter_drives_the_main_display` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): of the adapters
    /// the boundary lists, exactly one is said to drive the main display; a key past 32 bits and
    /// the null display are driven by none. Skipped without a display. Faults seen failing: the
    /// registry compared to something else (none drives it); the null display asked of the system
    /// (the device of the main display answers it).
    #[test]
    fn one_adapter_drives_the_main_display() {
        let main = CGMainDisplayID();
        if main == kCGNullDirectDisplay {
            eprintln!("skipped: no display");
            return;
        }
        let adapters = crate::adapters();
        let driving = adapters
            .iter()
            .filter(|adapter| drives_display(adapter.registry_id, u64::from(main)) == Some(true))
            .count();
        assert_eq!(driving, 1, "one adapter drives the main display");
        for adapter in &adapters {
            assert_eq!(drives_display(adapter.registry_id, u64::MAX), Some(false));
            assert_eq!(
                drives_display(adapter.registry_id, u64::from(kCGNullDirectDisplay)),
                Some(false)
            );
        }
    }
}
