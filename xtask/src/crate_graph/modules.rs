//! What the manifests of the members declare about modules and the foundation
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6): the foundation never depends on a module, a module requires only
//! modules it depends on, a domain has one owner and a reserved domain is its module's, a
//! public dependency is a dependency, a
//! build script is justified, a mark and a fact are well formed, a mechanic is a module.

use std::collections::BTreeMap;

use t3dd_command::grammar;

use crate::workspace::{DependencyKind, Workspace, reached};

use super::justification::Sections;
use super::maintainer_rules::MECHANIC_CRATES;
use super::manifest::{BUILD_SCRIPT_KEY, KIND_MODULE, KIND_SOCLE, Package};
use super::violation::{FOUNDATION_OWNER, Violation};

/// Fixed (format): the marks a module may take in a project (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2), from the widest
/// to the narrowest: present in every output, in the outputs for development and for test only,
/// in the output for development only; three, as the format of the manifest names them.
pub const MARKS: [&str; 3] = ["all", "test", "development"];

/// What joins the segments of the name of a fact.
pub const FACT_SEPARATOR: char = '.';

/// The fewest segments of the name of a fact, a domain then a name (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.6): those
/// of a dotted name of the engine, read from its one copy.
pub const FACT_LEAST_SEGMENTS: usize = t3dd_base::DOTTED_NAME_MIN_SEGMENTS;

/// The longest name of a fact, in bytes, by the grammar of names (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3), read
/// from its one copy.
pub const FACT_LONGEST_NAME: usize = t3dd_base::NAME_MAX_BYTES;

/// Adds what the manifests of the members break to `violations`.
///
/// `packages` are the members, as their manifests declare them; `sections` finds the sections
/// the justifications name. The domains of the foundation, of the tool `t3dd` and of the
/// tooling, and the domains reserved for a module, are those the command registry publishes
/// (`t3dd_command::grammar`, request D4 of docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.16): one list, no
/// copy.
pub fn check(
    workspace: &Workspace,
    packages: &[Package],
    sections: &mut Sections<'_>,
    violations: &mut Vec<Violation>,
) {
    // The crate of each module, by module name.
    let module_crates: BTreeMap<&str, &str> = packages
        .iter()
        .filter_map(|package| {
            let name = package.module.as_ref()?.name.as_deref()?;
            Some((name, package.name.as_str()))
        })
        .collect();

    for package in packages {
        for malformed in &package.malformed {
            violations.push(Violation::MalformedMetadata {
                name: package.name.clone(),
                key: malformed.key.clone(),
                written: malformed.written.clone(),
            });
        }
        check_public_deps(package, violations);
        check_build_script(package, sections, violations);
        if let Some(module) = &package.module {
            for required in &module.requires {
                match module_crates.get(required.as_str()) {
                    None => violations.push(Violation::RequiresUnknownModule {
                        name: package.name.clone(),
                        module: required.clone(),
                    }),
                    Some(crate_name) => {
                        let depends = package.dependencies.iter().any(|dependency| {
                            dependency.kind == DependencyKind::Normal
                                && dependency.name == *crate_name
                        });
                        if !depends {
                            violations.push(Violation::RequiresNotADependency {
                                name: package.name.clone(),
                                module: required.clone(),
                            });
                        }
                    }
                }
            }
            if let Some(written) = &module.default_only_in
                && !MARKS.contains(&written.as_str())
            {
                violations.push(Violation::DefaultOnlyInInvalid {
                    name: package.name.clone(),
                    written: written.clone(),
                });
            }
            for fact in module.needs.iter().filter(|fact| !is_fact_name(fact)) {
                violations.push(Violation::NeedsNotAFact {
                    name: package.name.clone(),
                    fact: fact.clone(),
                });
            }
        }
        let is_mechanic = MECHANIC_CRATES.contains(&package.name.as_str());
        if is_mechanic && (package.module.is_none() || !package.is_kind(KIND_MODULE)) {
            violations.push(Violation::MechanicWithoutModule {
                name: package.name.clone(),
            });
        }
    }

    check_domains(packages, &foundation_domains(), violations);
    check_reserved_domains(packages, violations);
    check_socle(workspace, packages, violations);
}

/// A public dependency must be a dependency the crate links (EX-2).
fn check_public_deps(package: &Package, violations: &mut Vec<Violation>) {
    for public in &package.public_deps {
        let depends = package.dependencies.iter().any(|dependency| {
            dependency.kind == DependencyKind::Normal
                && (dependency.name == *public || dependency.local_name() == public)
        });
        if !depends {
            violations.push(Violation::PublicDepNotADependency {
                name: package.name.clone(),
                dependency: public.clone(),
            });
        }
    }
}

/// A build script of ours is justified by a section of a design (DEC-094).
fn check_build_script(
    package: &Package,
    sections: &mut Sections<'_>,
    violations: &mut Vec<Violation>,
) {
    match &package.build_script {
        None if package.has_build_script => {
            violations.push(Violation::BuildScriptUnjustified {
                name: package.name.clone(),
            });
        }
        Some(reference) if !sections.exists(reference) => {
            violations.push(Violation::JustificationNotFound {
                name: package.name.clone(),
                key: BUILD_SCRIPT_KEY.to_owned(),
                reference: Some(reference.clone()),
            });
        }
        _ => {}
    }
}

/// The domains no module may take: those of the foundation, of the tool `t3dd`, and of the
/// tooling of the repository.
fn foundation_domains() -> Vec<&'static str> {
    grammar::CORE_DOMAINS
        .iter()
        .chain(grammar::TOOL_DOMAINS)
        .copied()
        .chain([grammar::DEV_DOMAIN])
        .collect()
}

/// A domain reserved for a module (`grammar::reserved_owner`) is taken by that module only: by
/// its name or among its `extra-domains`.
fn check_reserved_domains(packages: &[Package], violations: &mut Vec<Violation>) {
    for package in packages {
        let Some(module) = &package.module else {
            continue;
        };
        let own = module.name.as_deref();
        for domain in module.domains() {
            if let Some(owner) = grammar::reserved_owner(domain)
                && own != Some(owner)
            {
                violations.push(Violation::DomainReserved {
                    name: package.name.clone(),
                    domain: domain.to_owned(),
                    owner: owner.to_owned(),
                });
            }
        }
    }
}

/// A domain belongs to one module, or to the foundation and the tools.
fn check_domains(packages: &[Package], socle_domains: &[&str], violations: &mut Vec<Violation>) {
    let mut owners: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for domain in socle_domains {
        owners
            .entry(*domain)
            .or_default()
            .push(FOUNDATION_OWNER.to_owned());
    }
    for package in packages {
        let Some(module) = &package.module else {
            continue;
        };
        for domain in module.domains() {
            owners.entry(domain).or_default().push(package.name.clone());
        }
    }
    for (domain, owners) in owners {
        if owners.len() > 1 {
            violations.push(Violation::DomainOwnedTwice {
                domain: domain.to_owned(),
                owners,
            });
        }
    }
}

/// No crate of the foundation reaches a module through its normal dependencies on other
/// members, directly or through other members.
fn check_socle(workspace: &Workspace, packages: &[Package], violations: &mut Vec<Violation>) {
    let members = workspace.members();
    let by_name: BTreeMap<&str, &Package> = packages
        .iter()
        .map(|package| (package.name.as_str(), package))
        .collect();
    // The kind of each member, by index, looked up once.
    let kinds: Vec<Option<&str>> = members
        .iter()
        .map(|member| by_name.get(member.name.as_str())?.kind.as_deref())
        .collect();
    let kind_of = |index: usize, kind: &str| kinds[index] == Some(kind);
    let mut next = vec![Vec::new(); members.len()];
    for edge in workspace.edges() {
        if edge.kind == DependencyKind::Normal {
            next[edge.from].push(edge.to);
        }
    }
    for start in (0..members.len()).filter(|&index| kind_of(index, KIND_SOCLE)) {
        let reached = reached(&next, &[start]);
        for (index, module) in members.iter().enumerate() {
            if reached[index] && kind_of(index, KIND_MODULE) {
                violations.push(Violation::SocleDependsOnModule {
                    name: members[start].name.clone(),
                    module: module.name.clone(),
                });
            }
        }
    }
}

/// Whether `name` has the grammar of the name of a fact: lowercase ASCII letters, digits
/// and `_`, in at least [`FACT_LEAST_SEGMENTS`] segments joined by `.`, none empty,
/// [`FACT_LONGEST_NAME`] bytes at most.
fn is_fact_name(name: &str) -> bool {
    name.len() <= FACT_LONGEST_NAME
        && name.split(FACT_SEPARATOR).count() >= FACT_LEAST_SEGMENTS
        && name.split(FACT_SEPARATOR).all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_grammar_of_a_fact() {
        for fact in [
            "xr.runtime",
            "gpu.compute_queue",
            "cpu.level_2.cores",
            "a.b",
        ] {
            assert!(is_fact_name(fact), "{fact}");
        }
        let too_long = format!("a.{}", "b".repeat(FACT_LONGEST_NAME));
        for wrong in [
            "xr",
            "",
            "xr.",
            ".runtime",
            "xr..runtime",
            "XR.runtime",
            "xr.run-time",
            "xr.run time",
            "xr.é",
            too_long.as_str(),
        ] {
            assert!(!is_fact_name(wrong), "{wrong}");
        }
    }
}
