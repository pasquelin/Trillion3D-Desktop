//! The phases of a step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.15): their names, which the
//! declarations of the systems give (`t3dd_ecs::PhaseName`), and their order.

/// A phase of the step, in the order the template plays them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum PhaseName {
    /// The boundary: node 1 alone, the nodes of the template.
    Boundary,
    /// The systems of the simulation, then their point of application.
    Simulate,
    /// The reactions to the structure of the step, then their point of application.
    React,
    /// What the step publishes for the output.
    Publish,
    /// What a module of the network sends; without one, no node (§3.15).
    Send,
}

impl PhaseName {
    /// Fixed (structure): every phase, in the order the template plays them.
    pub const ALL: [PhaseName; 5] = [
        PhaseName::Boundary,
        PhaseName::Simulate,
        PhaseName::React,
        PhaseName::Publish,
        PhaseName::Send,
    ];

    /// Fixed (format): the name of the phase, as a system declares it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Boundary => "boundary",
            Self::Simulate => "simulate",
            Self::React => "react",
            Self::Publish => "publish",
            Self::Send => "send",
        }
    }

    /// The phase of the name `name`, if the template has one.
    fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|phase| phase.name() == name)
    }

    /// The phase a system declared in: `simulate` when it declares none; `None` for a phase
    /// the template does not have, or for `boundary`, which only the template's nodes hold.
    pub fn of_system(declared: Option<t3dd_ecs::PhaseName>) -> Option<Self> {
        match declared {
            None => Some(Self::Simulate),
            Some(declared) => Self::of_name(declared.0).filter(|phase| *phase != Self::Boundary),
        }
    }
}
