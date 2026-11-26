//! A global command of another module, to prove that the commands `setting.*` keep the order of
//! the main track among the global commands.

use t3dd_base::{HostKind, HostSet, KnownModule, ModuleName};

/// The modules of the tests: `order`, whose command turns the module of the settings off.
pub static DIRECTORY: &[KnownModule] = &[KnownModule {
    name: ModuleName("order"),
    extra_domains: &[],
    hosts: HostSet::of(&HostKind::ALL),
}];

/// The set of the module `order`.
pub use toggle::SET as ORDER_SET;

#[t3dd_command::command_set(module = "order")]
mod toggle {
    use t3dd_command::{CommandError, ControlCtx, NoArgs, NoResult, ObserveCtx, Plan};
    use t3dd_settings::commands::SettingsService;

    /// Turn the module of the settings of the tests off, at node S2.
    #[command(name = "order.module.disable", effect = control, scope = global,
              example(args = "{}"))]
    fn disable(_args: &NoArgs, ctx: &mut ControlCtx<'_>) -> Result<NoResult, CommandError> {
        ctx.with_module_state::<SettingsService, _>(|service| {
            service
                .registry_mut()
                .set_module_on(crate::host::CALLS_MODULE, false);
        })?;
        Ok(NoResult::default())
    }

    /// The module turned off.
    #[plan]
    fn disable_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan {
            summary: String::from("turns the module calls off"),
            ..Plan::default()
        })
    }
}
