//! What the commands of the tables of policy take and give.

use t3dd_command::CommandError;
use t3dd_gpu::DeviceId;
use t3dd_render_graph::PolicyChoice;

use crate::codes::{CAPABILITY_MISSING, UNKNOWN_DEVICE};
use crate::policy::{PolicyKey, PolicyRefused, RenderPolicy};
use crate::state::RenderModule;

/// Fixed (format): the word that gives a line back to the measure.
const AUTO: &str = "auto";

/// The arguments of `render.policy.list`.
#[t3dd_command::command_args]
#[reflect(name = "render.policy_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PolicyListArgs {
    /// The device, by its group; every device when absent.
    pub device: Option<u32>,
}

/// The arguments of `render.policy.set`.
#[t3dd_command::command_args]
#[reflect(name = "render.policy_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PolicySetArgs {
    /// The device, by its group, as `render.policy.list` writes it.
    pub device: u32,
    /// The line, as `render.policy.list` writes it.
    #[reflect(pattern = "^(raster_path|visibility_storage|triangle_cull|occlusion_shape)$")]
    pub key: String,
    /// The choice of the line, or `auto` to give it back to the measure.
    #[reflect(
        pattern = "^(auto|instances|indices|mesh|two_planes|packed64|off|on|two_phase|single)$"
    )]
    pub value: String,
}

/// A line of the table of policy of a device.
#[t3dd_command::command_result]
#[reflect(name = "render.policy_line", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PolicyEntry {
    /// The device, by its group.
    pub device: u32,
    /// What is chosen: `raster_path`, `visibility_storage`, `triangle_cull` or `occlusion_shape`.
    pub key: String,
    /// The choice of the table.
    pub value: String,
    /// How it was decided: `measured`, `forced`, or `unmeasured`, no time of this graphics card
    /// compared yet.
    pub how: String,
    /// For a measured line, the gain of its choice, in thousandths.
    pub gain_permille: Option<i32>,
    /// What this build draws with, the only choice it can be forced to; absent for a line nothing
    /// of this build reads yet.
    pub drawn_with: Option<String>,
}

/// The tables of policy.
#[t3dd_command::command_result]
#[reflect(name = "render.policy_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PolicyList {
    /// The lines, device by device.
    pub lines: Vec<PolicyEntry>,
}

impl PolicyEntry {
    fn of(device: DeviceId, policy: &RenderPolicy, key: PolicyKey) -> Self {
        let (value, how) = policy.line(key);
        Self {
            device: device.0,
            key: key.as_str().to_owned(),
            value: value.to_owned(),
            how: how.as_str().to_owned(),
            gain_permille: match how {
                PolicyChoice::Measured { gain_permille } => Some(gain_permille),
                PolicyChoice::Forced | PolicyChoice::Unmeasured => None,
            },
            drawn_with: key.drawn_with().map(str::to_owned),
        }
    }
}

/// The lines of the device `device`, or of each one.
pub(crate) fn lines_of(render: &RenderModule, device: Option<u32>) -> PolicyList {
    let lines = render
        .policies()
        .filter(|(held, _)| device.is_none_or(|device| device == held.0))
        .flat_map(|(held, policy)| PolicyKey::ALL.map(|key| PolicyEntry::of(held, policy, key)))
        .collect();
    PolicyList { lines }
}

/// The line `args` asks and the choice it takes; no choice gives it back to the measure.
fn asked(args: &PolicySetArgs) -> Result<(PolicyKey, Option<&str>), CommandError> {
    let key = PolicyKey::of(&args.key).ok_or_else(|| wrong_choice(args))?;
    let choice = (args.value != AUTO).then_some(args.value.as_str());
    Ok((key, choice))
}

/// The refusal of a choice of another line.
fn wrong_choice(args: &PolicySetArgs) -> CommandError {
    CommandError::new(
        t3dd_command::codes::INVALID_ARGUMENTS,
        t3dd_base::message!("the line {key} has no choice {value}", key = args.key.as_str(), value = args.value.as_str(); hint = "render.policy.list gives the lines; auto gives one back to the measure"),
    )
}

/// The refusal of a device that is not served.
pub(crate) fn unknown_device(device: u32) -> CommandError {
    CommandError::new(
        UNKNOWN_DEVICE,
        t3dd_base::message!("the render serves no device {device}", device = device; hint = "render.status gives the device served"),
    )
}

/// Checks that `args` may be played on a table like that of its device.
pub(crate) fn check(render: &RenderModule, args: &PolicySetArgs) -> Result<(), CommandError> {
    let (key, choice) = asked(args)?;
    let mut held = render.policies().filter(|(held, _)| held.0 == args.device);
    let (_, policy) = held.next().ok_or_else(|| unknown_device(args.device))?;
    let mut tried = *policy;
    choice.map_or(Ok(()), |choice| {
        tried.force(key, choice).map_err(|why| refused(args, why))
    })
}

/// Plays `args`: the line as it is after.
pub(crate) fn set(
    render: &mut RenderModule,
    args: &PolicySetArgs,
) -> Result<PolicyList, CommandError> {
    let (key, choice) = asked(args)?;
    render
        .force_policy(DeviceId(args.device), key, choice)
        .ok_or_else(|| unknown_device(args.device))?
        .map_err(|why| refused(args, why))?;
    let mut list = lines_of(render, Some(args.device));
    list.lines.retain(|line| line.key == args.key);
    Ok(list)
}

/// The refusal `why` of a choice.
fn refused(args: &PolicySetArgs, why: PolicyRefused) -> CommandError {
    match why {
        PolicyRefused::UnknownChoice => wrong_choice(args),
        PolicyRefused::NotInThisBuild => CommandError::new(
            CAPABILITY_MISSING,
            t3dd_base::message!("this build of the render does not draw with {value} yet", value = args.value.as_str(); hint = "drawn_with of render.policy.list says what it draws with"),
        ),
    }
}
