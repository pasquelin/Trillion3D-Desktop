//! The rule of the numbers of workers played on the thirty topologies of the design
//! (docs/design/ordonnanceur.md §3.3, its table of twenty-two machines, and §3.23 point 1,
//! eight more), then on topologies drawn at random: the numbers expected, at least one worker
//! per family, no permitted unit without work, the frame family at least half of the units
//! past one; each worker in a domain, no domain with permitted units without a worker; the
//! cores of the sound kept free of frame workers.

use t3dd_topology::{
    AbsentFact, CpuQuota, CpuTopology, DomainDescription, LevelDescription, Placement, SystemKind,
    TopologyDescription, TopologyFact, UnitSet, WorkerPlan, WorkerRules, placement_rule,
    plan_workers,
};

/// The cache line and the page of every described machine: the rule reads neither.
const LINE: u32 = 64;
const PAGE: u32 = 4096;

/// The values of the rule the design declares (`task.rule.*`).
const RULES: WorkerRules = WorkerRules {
    frame_min_share: 0.5,
    service_min_share: 1.0 / 16.0,
    fast_level_min_capacity: 0.6,
    blocking_share: 0.5,
    count_hardware_threads: false,
};

/// One level: label, cores, threads per core, capacity.
type Level = (&'static str, u16, u8, Option<f32>);

/// A machine of these levels.
fn machine(levels: &[Level]) -> TopologyDescription {
    let levels = levels
        .iter()
        .map(|&(label, cores, threads, capacity)| {
            let mut level = LevelDescription::cores(label, cores).with_threads(threads);
            level.capacity = capacity;
            level
        })
        .collect();
    TopologyDescription::of_levels(levels, LINE, PAGE)
}

/// Domains of `size` consecutive units each, `per_node` domains to a memory node.
fn domains(units: u16, size: u16, per_node: u16, bytes: Option<u64>) -> Vec<DomainDescription> {
    (0..units / size)
        .map(|at| DomainDescription {
            units: UnitSet::range(at * size, size),
            last_level_bytes: bytes,
            memory_node: at / per_node,
        })
        .collect()
}

/// The topology a description gives.
fn built(description: &TopologyDescription) -> CpuTopology {
    match CpuTopology::from_description(description) {
        Ok(topology) => topology,
        Err(error) => panic!("{error}"),
    }
}

/// The rules that count hardware threads.
fn threads_counted() -> WorkerRules {
    WorkerRules {
        count_hardware_threads: true,
        ..RULES
    }
}

/// One machine of the table: what it is, its description, the threads occupying a core,
/// the rules, and the frame, service and blocking numbers expected.
struct Row {
    name: &'static str,
    description: TopologyDescription,
    occupying: u32,
    rules: WorkerRules,
    expected: (u32, u32, u32),
}

/// A row with the default rules.
fn row(
    name: &'static str,
    description: TopologyDescription,
    occupying: u32,
    expected: (u32, u32, u32),
) -> Row {
    Row {
        name,
        description,
        occupying,
        rules: RULES,
        expected,
    }
}

/// The thirty topologies: the twenty-two of §3.3, then the eight of §3.23 point 1.
fn thirty() -> Vec<Row> {
    let fast_slow = |fast, slow| {
        machine(&[
            ("performance", fast, 1, None),
            ("efficiency", slow, 1, None),
        ])
    };
    let mut rows = vec![
        row("1 core", machine(&[("all", 1, 1, None)]), 0, (1, 1, 1)),
        row(
            "2 cores, one level",
            machine(&[("all", 2, 1, None)]),
            0,
            (1, 1, 1),
        ),
        row(
            "4 cores, one level",
            machine(&[("all", 4, 1, None)]),
            0,
            (3, 1, 1),
        ),
        row("2 fast + 8 slow, names only", fast_slow(2, 8), 0, (5, 5, 2)),
        row("4 + 4", fast_slow(4, 4), 0, (4, 4, 2)),
        row("6 + 6", fast_slow(6, 6), 0, (6, 6, 3)),
        row("4 + 6", fast_slow(4, 6), 0, (5, 5, 2)),
        row(
            "8 + 4 (the measuring machine)",
            fast_slow(8, 4),
            0,
            (8, 4, 2),
        ),
        row(
            "8 + 4, a GPU submission thread occupying",
            fast_slow(8, 4),
            1,
            (7, 4, 2),
        ),
        row(
            "1 + 3 + 4, capacities 1 / 0.85 / 0.4",
            machine(&[
                ("prime", 1, 1, Some(1.0)),
                ("mid", 3, 1, Some(0.85)),
                ("little", 4, 1, Some(0.4)),
            ]),
            0,
            (4, 4, 2),
        ),
        row(
            "1 + 3 + 4, names only",
            machine(&[
                ("prime", 1, 1, None),
                ("mid", 3, 1, None),
                ("little", 4, 1, None),
            ]),
            0,
            (4, 4, 2),
        ),
        row(
            "8 cores / 16 threads, cores counted",
            machine(&[("all", 8, 2, None)]),
            0,
            (7, 1, 1),
        ),
    ];
    rows.push(Row {
        rules: threads_counted(),
        ..row(
            "8 cores / 16 threads, threads counted",
            machine(&[("all", 8, 2, None)]),
            0,
            (15, 1, 1),
        )
    });
    rows.push(row(
        "16 cores / 32 threads, cores counted",
        machine(&[("all", 16, 2, None)]),
        0,
        (15, 1, 1),
    ));
    rows.push(Row {
        rules: threads_counted(),
        ..row(
            "16 cores / 32 threads, threads counted",
            machine(&[("all", 16, 2, None)]),
            0,
            (30, 2, 1),
        )
    });
    let hybrid = || {
        machine(&[
            ("performance", 8, 2, Some(1.0)),
            ("efficiency", 16, 1, Some(0.45)),
        ])
    };
    rows.push(row(
        "8 fast (2 threads) + 16 slow (0.45), cores counted",
        hybrid(),
        0,
        (12, 12, 6),
    ));
    rows.push(Row {
        rules: threads_counted(),
        ..row(
            "8 fast (2 threads) + 16 slow (0.45), threads counted",
            hybrid(),
            0,
            (16, 16, 8),
        )
    });
    rows.push(row(
        "64 cores",
        machine(&[("all", 64, 1, None)]),
        0,
        (60, 4, 2),
    ));
    rows.push(row(
        "128 cores",
        machine(&[("all", 128, 1, None)]),
        0,
        (120, 8, 4),
    ));
    let mut container = machine(&[("all", 16, 1, None)]);
    container.quota = Some(CpuQuota {
        runtime_us: 250_000,
        period_us: 100_000,
    });
    rows.push(row(
        "16-core host, container of 2.5 processors",
        container,
        0,
        (2, 1, 1),
    ));
    let mut masked = fast_slow(8, 4);
    masked.allowed = Some(UnitSet::range(0, 4));
    rows.push(row(
        "12-core host, mask of 4 fast cores",
        masked,
        0,
        (3, 1, 1),
    ));
    rows.push(row(
        "virtual machine, 2 processors, one level",
        machine(&[("all", 2, 1, None)]),
        0,
        (1, 1, 1),
    ));
    // The second pass (§3.23 point 1).
    let mut two_caches = machine(&[("all", 16, 1, None)]);
    two_caches.domains = vec![
        DomainDescription {
            units: UnitSet::range(0, 8),
            last_level_bytes: Some(96 << 20),
            memory_node: 0,
        },
        DomainDescription {
            units: UnitSet::range(8, 8),
            last_level_bytes: Some(32 << 20),
            memory_node: 0,
        },
    ];
    rows.push(row(
        "two cache domains, one larger",
        two_caches,
        0,
        (15, 1, 1),
    ));
    let mut two_nodes = machine(&[("all", 16, 1, None)]);
    two_nodes.domains = domains(16, 8, 1, Some(32 << 20));
    rows.push(row("two memory nodes", two_nodes, 0, (15, 1, 1)));
    rows.push(row(
        "phone, three levels (1 + 3 + 4)",
        machine(&[
            ("prime", 1, 1, Some(1024.0)),
            ("mid", 3, 1, Some(870.0)),
            ("little", 4, 1, Some(410.0)),
        ]),
        0,
        (4, 4, 2),
    ));
    let mut windows = fast_slow(8, 4);
    windows.units_allocated_elsewhere = Some(UnitSet::of([6, 7]));
    rows.push(row(
        "Windows, two units allocated to another process",
        windows,
        0,
        (6, 4, 2),
    ));
    let mut sixty_four = machine(&[("all", 64, 1, None)]);
    sixty_four.domains = domains(64, 32, 1, Some(64 << 20));
    rows.push(row("64 cores on two nodes", sixty_four, 0, (60, 4, 2)));
    let mut big = machine(&[("all", 256, 1, None)]);
    big.domains = domains(256, 32, 2, Some(128 << 20));
    rows.push(row("256 cores on four nodes", big, 0, (240, 16, 8)));
    let mut one_node = machine(&[("all", 32, 1, None)]);
    one_node.domains = domains(32, 16, 1, Some(64 << 20));
    one_node.allowed = Some(UnitSet::range(0, 16));
    rows.push(row("container that sees one node", one_node, 0, (15, 1, 1)));
    let mut bare = machine(&[("all", 4, 1, None)]);
    bare.absent.push(AbsentFact {
        fact: TopologyFact::CacheDomains,
        reason: "no cache announced",
    });
    rows.push(row(
        "virtual machine without cache announced",
        bare,
        0,
        (3, 1, 1),
    ));
    rows
}

/// The invariants of a plan on `topology`, whatever the machine.
fn check_invariants(name: &str, topology: &CpuTopology, occupying: u32, plan: &WorkerPlan) {
    let available = plan.units.saturating_sub(occupying).max(1);
    assert!(
        plan.frame >= 1 && plan.service >= 1 && plan.blocking >= 1,
        "{name}: {plan:?}"
    );
    if available == 1 {
        assert_eq!((plan.frame, plan.service), (1, 1), "{name}");
        assert!(plan.oversubscribed, "{name}");
    } else {
        assert_eq!(
            plan.frame + plan.service,
            available,
            "{name}: a unit without work"
        );
        assert!(
            plan.frame >= available.div_ceil(2),
            "{name}: frame under half"
        );
        assert!(!plan.oversubscribed, "{name}");
    }
    assert!(plan.blocking <= plan.service.max(1), "{name}");
    assert!(
        plan.frame_units
            .difference(topology.permitted_units())
            .is_empty(),
        "{name}"
    );
    assert!(!plan.frame_units.meets(&plan.kept_free), "{name}");
    // Each worker in a domain.
    assert_eq!(
        plan.frame_domains.len(),
        usize::try_from(plan.frame).unwrap_or(usize::MAX),
        "{name}"
    );
    assert_eq!(
        plan.service_domains.len(),
        usize::try_from(plan.service).unwrap_or(usize::MAX),
        "{name}"
    );
    let domain_count = topology.domains().len();
    assert!(
        plan.frame_domains
            .iter()
            .chain(&plan.service_domains)
            .all(|&d| usize::from(d) < domain_count),
        "{name}"
    );
    // No domain with permitted units without a worker, when there are enough workers.
    let usable = topology.permitted_units().difference(&plan.kept_free);
    let with_units: Vec<usize> = topology
        .domains()
        .iter()
        .enumerate()
        .filter(|(_, domain)| domain.units.meets(&usable))
        .map(|(at, _)| at)
        .collect();
    let workers = usize::try_from(plan.frame + plan.service).unwrap_or(usize::MAX);
    if workers >= with_units.len() {
        for domain in with_units {
            let served = plan
                .frame_domains
                .iter()
                .chain(&plan.service_domains)
                .any(|&d| usize::from(d) == domain);
            assert!(served, "{name}: domain {domain} without a worker");
        }
    }
}

#[test]
fn the_thirty_topologies_give_the_numbers_of_the_table() {
    let rows = thirty();
    assert_eq!(rows.len(), 30);
    for row in &rows {
        let topology = built(&row.description);
        let plan = plan_workers(&topology, row.occupying, &row.rules);
        assert_eq!(
            (plan.frame, plan.service, plan.blocking),
            row.expected,
            "{}",
            row.name
        );
        check_invariants(row.name, &topology, row.occupying, &plan);
    }
}

#[test]
fn plan_workers_assigns_domains() {
    for row in thirty() {
        let topology = built(&row.description);
        let plan = plan_workers(&topology, row.occupying, &row.rules);
        assert_eq!(
            plan,
            plan_workers(&topology, row.occupying, &row.rules),
            "{}: same each call",
            row.name
        );
        check_invariants(row.name, &topology, row.occupying, &plan);
    }
    // The measuring machine's shape: two groups of four fast cores sharing a cache, one
    // group of four slow ones; the frame family on the two fast groups, the service on the
    // slow one.
    let mut apple = machine(&[("performance", 8, 1, None), ("efficiency", 4, 1, None)]);
    apple.domains = domains(12, 4, 3, Some(16 << 20));
    let plan = plan_workers(&built(&apple), 0, &RULES);
    assert_eq!(plan.frame_domains, [0, 0, 0, 0, 1, 1, 1, 1]);
    assert_eq!(plan.service_domains, [2, 2, 2, 2]);
    // Two domains of one speed, one with a larger cache: the frame family on both.
    let rows = thirty();
    let Some(two_caches) = rows
        .iter()
        .find(|row| row.name == "two cache domains, one larger")
    else {
        panic!("the row is in the table");
    };
    let plan = plan_workers(&built(&two_caches.description), 0, &RULES);
    assert!(plan.frame_domains.contains(&0) && plan.frame_domains.contains(&1));
    // A container that sees one node: the workers all go to its domain.
    let Some(one_node) = rows
        .iter()
        .find(|row| row.name == "container that sees one node")
    else {
        panic!("the row is in the table");
    };
    let plan = plan_workers(&built(&one_node.description), 0, &RULES);
    assert!(
        plan.frame_domains
            .iter()
            .chain(&plan.service_domains)
            .all(|&d| d == 0)
    );
    let nodes_of = |name: &str| {
        let Some(row) = rows.iter().find(|row| row.name == name) else {
            panic!("{name} is in the table");
        };
        built(&row.description).memory_nodes()
    };
    assert_eq!(nodes_of("64 cores on two nodes"), 2);
    assert_eq!(nodes_of("256 cores on four nodes"), 4);
}

/// A generator of numbers for the drawn topologies: the same sequence on every run.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        // xorshift64*: a small generator of the literature, enough to draw shapes.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number in `low..=high`.
    fn within(&mut self, low: u64, high: u64) -> u64 {
        low + self.next() % (high - low + 1)
    }
}

/// The topologies drawn: their count, and the seed of the draw.
const DRAWN: usize = 2_000;
const SEED: u64 = 0x5EED_0F70_9010_6170;

#[test]
fn drawn_topologies_keep_the_rule() {
    let mut draw = Draw(SEED);
    for case in 0..DRAWN {
        let level_count = draw.within(1, 4);
        let with_capacity = draw.within(0, 1) == 1;
        let mut levels = Vec::new();
        let mut capacity = 1.0_f32;
        let mut units: u16 = 0;
        for rank in 0..level_count {
            let cores = u16::try_from(draw.within(1, 128)).unwrap_or(1);
            let threads = u8::try_from(draw.within(1, 2)).unwrap_or(1);
            if units + cores * u16::from(threads) > 512 {
                break;
            }
            units += cores * u16::from(threads);
            let mut level = LevelDescription::cores(if rank == 0 { "fast" } else { "slow" }, cores)
                .with_threads(threads);
            if with_capacity {
                level.capacity = Some(capacity);
                capacity *=
                    0.3 + 0.7 * f32::from(u16::try_from(draw.within(0, 100)).unwrap_or(0)) / 100.0;
                capacity = capacity.max(0.01);
            }
            levels.push(level);
        }
        let mut description = TopologyDescription::of_levels(levels, LINE, PAGE);
        if draw.within(0, 3) == 0 {
            description.quota = Some(CpuQuota {
                runtime_us: draw.within(10_000, 6_400_000),
                period_us: 100_000,
            });
        }
        if draw.within(0, 3) == 0 {
            let first = u16::try_from(draw.within(0, u64::from(units - 1))).unwrap_or(0);
            let count = u16::try_from(draw.within(1, u64::from(units - first))).unwrap_or(1);
            description.allowed = Some(UnitSet::range(first, count));
        }
        if draw.within(0, 1) == 0 {
            let size = u16::try_from(draw.within(1, u64::from(units))).unwrap_or(1);
            description.domains = (0..units.div_ceil(size))
                .map(|at| DomainDescription {
                    units: UnitSet::range(at * size, size.min(units - at * size)),
                    last_level_bytes: None,
                    memory_node: at % 2,
                })
                .collect();
        }
        let occupying = u32::try_from(draw.within(0, 3)).unwrap_or(0);
        let rules = if draw.within(0, 1) == 0 {
            RULES
        } else {
            threads_counted()
        };
        let topology = built(&description);
        let plan = plan_workers(&topology, occupying, &rules);
        check_invariants(
            &format!("drawn topology {case}"),
            &topology,
            occupying,
            &plan,
        );
    }
}

#[test]
fn audio_core_kept_free_of_frame_workers() {
    // A Linux machine of two levels of known capacity, the fast cores with two threads.
    let linux = machine(&[
        ("performance", 8, 2, Some(1.0)),
        ("efficiency", 4, 1, Some(0.45)),
    ]);
    let topology = built(&linux);
    let rules = RULES;
    let without = plan_workers(&topology, 0, &rules);
    let with = plan_workers(&topology, 1, &rules);
    assert!(without.kept_free.is_empty());
    assert_eq!(without.frame, 8);
    // Where threads are placed, the core of the sound leaves the mask of the frame workers,
    // both its threads.
    assert_eq!(
        placement_rule(SystemKind::Linux, &topology),
        Placement::Level
    );
    assert_eq!(with.kept_free.len(), 2);
    assert!(!with.frame_units.meets(&with.kept_free));
    assert_eq!(with.frame_units.len(), 14);
    assert_eq!(with.frame, 7);
    assert_eq!(
        placement_rule(SystemKind::Windows, &topology),
        Placement::LevelSoft
    );
    // Where they are not (macOS, Android), only the count of frame workers drops by one.
    let names_only = built(&machine(&[
        ("performance", 8, 1, None),
        ("efficiency", 4, 1, None),
    ]));
    assert_eq!(
        placement_rule(SystemKind::MacOs, &names_only),
        Placement::Off
    );
    assert_eq!(
        placement_rule(SystemKind::Android, &topology),
        Placement::Off
    );
    assert_eq!(plan_workers(&names_only, 1, &rules).frame, 7);
    assert_eq!(plan_workers(&names_only, 0, &rules).frame, 8);
    // Never every core kept: a frame worker always has somewhere to go.
    let one = built(&machine(&[("all", 1, 1, None)]));
    let crowded = plan_workers(&one, 3, &rules);
    assert!(crowded.kept_free.is_empty() && !crowded.frame_units.is_empty());
}

#[test]
fn fast_is_read_against_the_fastest_level_in_use() {
    // Three levels of capacities 1, 0.5 and 0.25, the process kept to the last two.
    let mut description = machine(&[
        ("prime", 2, 1, Some(1.0)),
        ("mid", 4, 1, Some(0.5)),
        ("little", 4, 1, Some(0.25)),
    ]);
    description.allowed = Some(UnitSet::range(2, 8));
    let topology = built(&description);
    // The capacities are relative to the fastest level in use, the middle one.
    assert_eq!(topology.levels()[1].capacity, Some(1.0));
    assert_eq!(topology.levels()[2].capacity, Some(0.5));
    // The middle level is the fast one, not the closed fastest, and the little one, at half
    // of it, is not: the frame takes the four cores of the middle level.
    let plan = plan_workers(&topology, 0, &RULES);
    assert_eq!(plan.fast_units, 4, "{plan:?}");
    assert_eq!(plan.frame, 4, "{plan:?}");
}

#[test]
fn placement_follows_the_system_and_the_levels() {
    let one_level = built(&machine(&[("all", 8, 1, None)]));
    for system in [SystemKind::Linux, SystemKind::Windows, SystemKind::MacOs] {
        assert_eq!(placement_rule(system, &one_level), Placement::Off);
    }
    let names_only = built(&machine(&[
        ("performance", 8, 1, None),
        ("efficiency", 4, 1, None),
    ]));
    assert_eq!(
        placement_rule(SystemKind::Linux, &names_only),
        Placement::Off
    );
    assert_eq!(
        placement_rule(SystemKind::AppleMobile, &names_only),
        Placement::Off
    );
    assert_eq!(placement_rule(SystemKind::Web, &names_only), Placement::Off);
    assert_eq!(Placement::Core.name(), "core");
    let _ = SystemKind::current();
}
