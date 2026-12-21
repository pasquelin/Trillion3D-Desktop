//! The plain light as its image block holds it: written once an image, read at its address, so
//! that a setting changed records no pass again.

use t3dd_math::Vec3;
use t3dd_settings::SettingList;

use crate::settings::RenderPlainLightSettings;
use crate::shaders::generated::PlainLight;

/// Fixed (math): the base of the exposure: one step doubles the light.
const EXPOSURE_BASE: f32 = 2.0;

/// The block of the light under `settings`. A sun without a direction comes from above.
pub fn plain_light(settings: &RenderPlainLightSettings) -> PlainLight {
    let three = |list: &SettingList<f64>| {
        let mut parts = [0.0_f32; t3dd_math::AXES];
        for (part, value) in parts.iter_mut().zip(list.iter()) {
            *part = value as f32;
        }
        parts
    };
    let towards = Vec3::from_array(three(&settings.sun_direction));
    PlainLight {
        sun_direction: towards.try_normalize().unwrap_or(Vec3::Y).to_array(),
        exposure: t3dd_math::transcendental::pow_f32(EXPOSURE_BASE, settings.exposure_ev),
        sun_color: three(&settings.sun_color),
        sky_color: three(&settings.sky_color),
        ground_color: three(&settings.ground_color),
        ..PlainLight::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By default, a white face towards the sun is near 0.95, and the light doubles with each step
    /// of exposure. Fault to see failing: the exposure added instead of raised.
    #[test]
    fn the_default_light_shows_a_white_face_under_one() {
        let mut settings = RenderPlainLightSettings::default();
        let light = plain_light(&settings);
        let towards = Vec3::from_array(light.sun_direction);
        assert!((towards.length() - 1.0).abs() < 1.0e-6);
        for channel in light.sun_color {
            let shown = channel * core::f32::consts::FRAC_1_PI * light.exposure;
            assert!((shown - 0.955).abs() < 0.001);
        }
        settings.exposure_ev = 3.0;
        assert_eq!(plain_light(&settings).exposure, 8.0);
        settings.sun_direction = SettingList::of(&[0.0, 0.0, 0.0]);
        assert_eq!(plain_light(&settings).sun_direction, [0.0, 1.0, 0.0]);
    }
}
