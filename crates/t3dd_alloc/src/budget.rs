//! The class of the device, which caps the memory budget (the rule is in `rules`).

use core::fmt;

use t3dd_base::BaseError;

/// The class of the device the engine runs on: the fact `device.class`, read by the facade
/// at start or given by the host. It caps the memory budget (`memory_budget_rule`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DeviceClass {
    /// A desktop computer.
    Desktop,
    /// A laptop computer.
    Laptop,
    /// A games console.
    Console,
    /// A handheld games machine.
    Handheld,
    /// A tablet.
    Tablet,
    /// A phone.
    Phone,
    /// A web browser, on any device.
    Browser,
}

/// The form named by `base.text_invalid` when a device class cannot be read.
const DEVICE_CLASS_TEXT_FORM: &str =
    "one of `desktop`, `laptop`, `console`, `handheld`, `tablet`, `phone`, `browser`";

impl DeviceClass {
    /// Fixed (structure): every class, in the order of the text form list and of the
    /// variants.
    pub const ALL: [DeviceClass; 7] = [
        Self::Desktop,
        Self::Laptop,
        Self::Console,
        Self::Handheld,
        Self::Tablet,
        Self::Phone,
        Self::Browser,
    ];

    /// The text form, stable from one version to the next.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Laptop => "laptop",
            Self::Console => "console",
            Self::Handheld => "handheld",
            Self::Tablet => "tablet",
            Self::Phone => "phone",
            Self::Browser => "browser",
        }
    }

    /// Reads the text form; only the canonical text is accepted.
    pub fn parse(text: &str) -> Result<Self, BaseError> {
        Self::ALL
            .into_iter()
            .find(|class| class.as_str() == text)
            .ok_or(BaseError::TextInvalid {
                expected: DEVICE_CLASS_TEXT_FORM,
            })
    }
}

impl fmt::Display for DeviceClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{DEVICE_CLASS_TEXT_FORM, DeviceClass};

    #[test]
    fn device_class_text_is_stable() {
        for (at, class) in DeviceClass::ALL.into_iter().enumerate() {
            // A `match` without a wildcard: a class added to the type does not compile until
            // it has its place in `ALL`.
            let rank = match class {
                DeviceClass::Desktop => 0,
                DeviceClass::Laptop => 1,
                DeviceClass::Console => 2,
                DeviceClass::Handheld => 3,
                DeviceClass::Tablet => 4,
                DeviceClass::Phone => 5,
                DeviceClass::Browser => 6,
            };
            assert_eq!(rank, at);
            assert_eq!(DeviceClass::parse(class.as_str()), Ok(class));
            assert!(DEVICE_CLASS_TEXT_FORM.contains(&format!("`{class}`")));
        }
        assert!(DeviceClass::parse("Desktop").is_err());
        assert!(DeviceClass::parse("").is_err());
    }
}
