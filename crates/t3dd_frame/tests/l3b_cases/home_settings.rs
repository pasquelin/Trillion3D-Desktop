//! The settings service of the main track at home, read once by the programs that watch it
//! (the cases of l3b and the idle service), which take this file by its path.

use t3dd_settings::commands::SettingsService;

use crate::l2_common::Rig;

/// The settings service of the main track of `rig`, at home: the test fails here when it is
/// out.
pub fn home_settings(rig: &mut Rig) -> &mut SettingsService {
    match rig
        .conductor
        .main_service_load()
        .and_then(|load| load.settings.as_deref_mut())
    {
        Some(service) => service,
        None => panic!("the settings service is home"),
    }
}
