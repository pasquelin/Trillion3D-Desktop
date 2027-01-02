//! What a call replaces or removes in the session and in the player's file, and the call that gives
//! it back (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md`,
//! points 1 to 3): the values are read where the call changes them, then compared to what the source
//! holds once it is done, so that the way back names only what changed, a line the judgment of the
//! change took out included.
//!
//! The player's file is written later, by `setting.user.save`, which keeps its former version: no
//! copy exists yet when a write of the user source answers. Its way back is then the values, as for
//! the session.

use std::collections::HashSet;

use t3dd_command::CallSite;

use crate::address::Address;
use crate::commands::answer::ValueTexts;
use crate::commands::forms::{
    FactArg, FactClearArgs, FactSimulateArgs, ImportArgs, ImportTarget, NamedValue, NamesArgs,
    SessionValue, SetArgs,
};
use crate::commands::observe::target_of;
use crate::commands::service::SettingsService;
use crate::commands::set::commands::{
    ClearCommand, FactClearCommand, FactSimulateCommand, ImportCommand, SetCommand,
    UserClearCommand, UserSetCommand,
};
use crate::decl::Source;
use crate::index::SettingKey;
use crate::registry::SettingsRegistry;
use crate::source::EntryValue;

/// The entries of the session or of the player's file before a call changes them.
pub(crate) struct Former {
    target: ImportTarget,
    held: Vec<(SettingKey, Address, Option<EntryValue>)>,
    seen: HashSet<(SettingKey, Address)>,
}

impl Former {
    /// Nothing read yet of `target`.
    pub(crate) fn of(target: ImportTarget) -> Self {
        Self {
            target,
            held: Vec::new(),
            seen: HashSet::new(),
        }
    }

    /// The source read.
    pub(crate) fn source(&self) -> Source {
        self.target.source()
    }

    /// Reads the entry of `key` at `address`, before the call changes it; the first reading holds.
    pub(crate) fn keep(&mut self, registry: &SettingsRegistry, key: SettingKey, address: Address) {
        if self.seen.insert((key, address)) {
            let held = self.entry(registry, key, address).cloned();
            self.held.push((key, address, held));
        }
    }

    /// Reads the entry of the setting a call names; a wrong name is the call's to refuse.
    pub(crate) fn keep_named(&mut self, registry: &SettingsRegistry, name: &str) {
        if let Ok((key, address)) = target_of(registry, name) {
            self.keep(registry, key, address);
        }
    }

    fn entry<'r>(
        &self,
        registry: &'r SettingsRegistry,
        key: SettingKey,
        address: Address,
    ) -> Option<&'r EntryValue> {
        let ctx = registry.context_of(address)?;
        registry
            .entry_at(key, ctx, self.source())
            .map(|entry| &entry.value)
    }

    /// The call that gives back what changed since, if anything did: the last changed first, so that
    /// a value the check of a set ties to another meets the states the call went through.
    pub(crate) fn way_back(self, registry: &SettingsRegistry) -> Option<WayBackCall> {
        let mut texts = ValueTexts::new(registry.decl_index());
        let mut values = Vec::new();
        let mut clear = Vec::new();
        // The value of before that a write of this machine refuses: a file or a larger device gave it.
        let mut past = None;
        for (key, address, former) in self.held.iter().rev() {
            if self.entry(registry, *key, *address) == former.as_ref() {
                continue;
            }
            let name = format!("{}{address}", registry.name(*key));
            match former {
                Some(former) => {
                    if let EntryValue::Value(held) = former
                        && let Some(limit) = registry.limit_of(*key)
                        && limit.crossed(held).is_some()
                    {
                        past = Some(format!(
                            "{name} = {}: this machine refuses it (setting.describe gives its limit)",
                            texts.entry(*key, former)
                        ));
                    }
                    values.push(NamedValue {
                        name,
                        value: texts.entry(*key, former),
                    });
                }
                None => clear.push(name),
            }
        }
        let to = self.target;
        Some(match (values.len(), clear.len()) {
            (0, 0) => return None,
            (1, 0) if past.is_some() => WayBackCall::Refused(past.unwrap_or_default()),
            (1, 0) => {
                let NamedValue { name, value } = values.remove(0);
                WayBackCall::Set(to, SetArgs { name, value })
            }
            (0, _) => WayBackCall::Clear(
                to,
                NamesArgs {
                    names: clear,
                    ..NamesArgs::default()
                },
            ),
            _ => WayBackCall::Import {
                args: ImportArgs {
                    values,
                    clear,
                    to,
                    ..ImportArgs::default()
                },
                whole: past.is_none(),
            },
        })
    }
}

/// The value `value` the setting `name` had in the session, as `setting.save` answers it once it
/// took it out.
pub(crate) fn session_value(
    registry: &SettingsRegistry,
    name: &str,
    value: &EntryValue,
) -> Option<SessionValue> {
    let (key, _) = target_of(registry, name).ok()?;
    Some(SessionValue {
        name: name.to_owned(),
        value: ValueTexts::new(registry.decl_index()).entry(key, value),
    })
}

/// The simulated facts a call is about to change, each with its simulated value, if any.
pub(crate) fn facts_before<'n>(
    service: &SettingsService,
    names: impl IntoIterator<Item = &'n str>,
) -> Vec<(String, Option<String>)> {
    let mut before: Vec<(String, Option<String>)> = Vec::new();
    for name in names {
        if before.iter().all(|(seen, _)| seen != name) {
            before.push((
                name.to_owned(),
                service.simulated_value(name).map(crate::file::fact_text),
            ));
        }
    }
    before
}

/// The call that gives back the simulation `before` of facts (`facts_before`).
pub(crate) fn facts_way_back(
    service: &SettingsService,
    before: Vec<(String, Option<String>)>,
) -> Option<WayBackCall> {
    let mut facts = Vec::new();
    let mut clear = Vec::new();
    for (name, former) in before {
        let now = service.simulated_value(&name).map(crate::file::fact_text);
        match former {
            former if former == now => {}
            Some(value) => facts.push(FactArg { name, value }),
            None => clear.push(name),
        }
    }
    match (facts.is_empty(), clear.is_empty()) {
        (true, true) => None,
        (true, false) => Some(WayBackCall::FactClear(FactClearArgs { names: clear })),
        _ => Some(WayBackCall::FactSimulate(FactSimulateArgs { facts, clear })),
    }
}

/// The call that undoes another, its arguments made.
pub(crate) enum WayBackCall {
    /// One value posed again.
    Set(ImportTarget, SetArgs),
    /// Values removed, which were absent.
    Clear(ImportTarget, NamesArgs),
    /// Values posed again and removed, in one call; not `whole`, it is refused one of them, which
    /// this machine does not admit.
    Import { args: ImportArgs, whole: bool },
    /// None: the value of before, which a write is refused.
    Refused(String),
    /// Facts simulated again.
    FactSimulate(FactSimulateArgs),
    /// Facts given back to the machine.
    FactClear(FactClearArgs),
}

/// Names `way_back` in the answer of the call `site`; none, the call took nothing away.
pub(crate) fn say_way_back(way_back: Option<WayBackCall>, site: &mut CallSite<'_>) {
    match way_back {
        Some(way_back) => way_back.say(site),
        None => site.took_nothing(),
    }
}

impl WayBackCall {
    /// Names it in the answer of the call `site`.
    fn say(&self, site: &mut CallSite<'_>) {
        match self {
            Self::Set(ImportTarget::Session, args) => site.undone_by(SetCommand::NAME, args),
            Self::Set(ImportTarget::User, args) => site.undone_by(UserSetCommand::NAME, args),
            Self::Clear(ImportTarget::Session, args) => site.undone_by(ClearCommand::NAME, args),
            Self::Clear(ImportTarget::User, args) => site.undone_by(UserClearCommand::NAME, args),
            Self::Import { args, whole } => {
                if !whole {
                    site.warn(crate::codes::BEYOND_DEVICE_LIMIT);
                }
                site.undone_by(ImportCommand::NAME, args);
            }
            Self::Refused(past) => site.not_undone(past.clone(), false),
            Self::FactSimulate(args) => site.undone_by(FactSimulateCommand::NAME, args),
            Self::FactClear(args) => site.undone_by(FactClearCommand::NAME, args),
        }
    }
}
