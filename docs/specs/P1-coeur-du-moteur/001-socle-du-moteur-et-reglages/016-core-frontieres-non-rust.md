# core — Frontières non Rust
Index : [core.md](001-core-sommaire-et-validation.md)

### Frontières non Rust

**Troisième passe (DEC-203, DEC-086).** La crate-frontière du rechargement du code de jeu n'est pas
inscrite dans `tools/frontieres-autorisees.txt` avant son dossier, qui ne se fait qu'après le banc
`prep-recharge-code` (P7) ; si le correctif binaire (`subsecond`) gagne, son `unsafe` reste dans la
dépendance publiée et aucune crate-frontière à nous n'est créée (T-JEU-2). Rien de cela n'entre en P1.

**Remplacé en partie par le amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md) (DEC-311)** : ce design demande désormais une
crate-frontière, `t3dd_apple_pressure_signal`, pour la source d'événements de pression mémoire
des systèmes d'Apple ; son dossier (DEC-083, DEC-086) est au amendement [`045-la-pression-des-systemes-d-apple-sans-allocation-le-signal`](amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md). La phrase qui suit
vaut pour tout le reste.

**Remplacé en partie par le amendement [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md)** : ce design demande aussi une crate-frontière,
`t3dd_unix_signal_disposition`, qui lit la disposition d'un signal sous les systèmes de la famille
Unix (`sigaction` sans action neuve) ; son dossier (DEC-083, DEC-086) est au amendement [`051-l-arret-sur-un-signal-du-systeme`](amendements/051-l-arret-sur-un-signal-du-systeme.md),
point 12. La phrase qui suit vaut pour tout le reste.

**Aucune crate-frontière demandée par ce design.** La mesure en a fait naître une
possible, sans la demander : forcer mimalloc à rendre la mémoire (question 11 du §13). La
recherche d'une voie sûre est faite (§6.4, DEC-083, 2026-11-18) et en a trouvé deux, sans
`unsafe` ni dépendance nouvelle : le délai de purge à zéro, posé avant le lancement, et le
« coup de pouce » ; le mainteneur les a retenues (question 11 (a), DEC-129) et elles se
mesurent (complément 2). Une crate-frontière d'une ligne (`mi_collect`) ne viendrait, dossier
DEC-083 à l'appui, que si les deux échouent et que la question revient ; `brk_alloc`, qui
l'enveloppe, n'a pas été retenue.

**Les lectures de la machine sous Linux et Windows (DEC-083).** Recherche du 2026-11-17 : pour
chaque grandeur, une bibliothèque à interface sûre ou un fichier du noyau lu par la
bibliothèque standard (§6.3). Les appels directs du système sont `unsafe` (`sysconf`,
`GetSystemInfo`, `GlobalMemoryStatusEx`, `QueryInformationJobObject`,
`CreateMemoryResourceNotification`) ; les bibliothèques retenues les enveloppent derrière une
interface sûre. Deux grandeurs restent sans lecture sûre, et le design s'en passe au lieu de
demander une crate-frontière : la limite d'un objet de tâche sous Windows (mémoire permise
prise égale à la physique, et `memory.status` le dit) et la ligne de cache sous Windows sur
ARM (constante de la cible, 128, la plus grande connue). Le premier design qui ouvrira une
crate-frontière des appels de Windows y ajoutera ces lectures, après sa propre recherche.

**L'allocateur de test (DEC-076, DEC-083).** Recherche faite le 2026-11-17 : une bibliothèque
éprouvée qui compte les allocations derrière une interface sûre.

| Piste | Source | Ce qu'elle fait | Verdict |
|-------|--------|-----------------|---------|
| `stats_alloc` 0.1.10 (MIT, 2022) | https://crates.io/crates/stats_alloc ; source lue | compte allocations, libérations, réallocations et octets, sur tous les threads ; constructeur `const` seulement autour de l'allocateur du système en stable | convient ; **écartée par Q-E1** : exacte comme `cap` (`prep-memoire` E), mais n'enveloppe pas mimalloc |
| `cap` 0.1.2 (MIT OR Apache-2.0, 2023) | https://crates.io/crates/cap ; source lue | enveloppe n'importe quel allocateur global, constructeur `const` ; avec `stats`, compte les octets alloués au total (donc toute allocation non vide) | **retenue par Q-E1** : exacte sur un travail connu (allocations et réallocations, trois relevés sur trois), enveloppe mimalloc 3 ; elle compte tout le processus, donc pas un thread seul quand d'autres allouent, comme attendu |
| `allocation-counter` 0.8.1 (MIT/Apache-2.0) | https://docs.rs/crate/allocation-counter/latest ; source lue | compte **par thread et par portée** (`measure(|| …)`, `opt_out`) ; déclare lui-même l'allocateur global du programme (autour de l'allocateur du système) | **convient pour compter par thread** : dans un binaire de test à lui seul, où l'ordonnanceur enveloppe chaque tâche de la frame dans une portée (les threads hors de la frame, comme le point d'entrée de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, ne sont pas comptés). Essai du 2026-11-17, `unsafe_code = "forbid"` : une allocation comptée, mille d'un autre thread ignorées ; licences contrôlées : ok. **Retenue par Q-E2** : exacte aussi quand 7 autres threads allouent sans pause (`prep-memoire` E, trois relevés sur trois) ; coût, sans seuil : 1,1 à 1,5 fois l'allocateur du système sur un thread, dans le bruit à 8 threads sauf à 16 octets (1,45 fois) |
| `assert_no_alloc` 1.1.2 | https://crates.io/crates/assert_no_alloc | interdit l'allocation dans une portée, par thread | licence BSD-1-Clause absente de la liste blanche ; par thread |
| `tracking-allocator` 0.4.0 | https://crates.io/crates/tracking-allocator | groupes d'allocation | MPL-2.0, refusée |
| `dhat` 0.3.3 | https://crates.io/crates/dhat | profilage du tas, mode test | lourd ; outil de diagnostic, pas de garde |

**Où s'écrirait le mot `unsafe`, et par qui.** Installer un allocateur global se fait par le
trait `GlobalAlloc`, que Rust marque `unsafe` à implémenter. Le mot est écrit **par la
bibliothèque** : `mimalloc` (`unsafe impl GlobalAlloc for MiMalloc`), `stats_alloc` et `cap`
(même chose pour leurs enveloppes). Notre code n'écrit qu'une déclaration :
`#[global_allocator] static …: … = …;`, dans le binaire (par `install_engine_allocator!`)
ou dans le binaire de test (par `install_counting_allocator!`). **Vérifié le 2026-11-17**
dans un projet d'essai, édition 2024, toolchain 1.99.1, `unsafe_code = "forbid"` : la
déclaration se compile pour `mimalloc::MiMalloc`, `cap::Cap<System>` et
`&stats_alloc::StatsAlloc<System>`, et le test qui attend une allocation exacte passe. La
plus petite frontière possible est donc **aucune** : le `unsafe` reste chez des
bibliothèques citées ci-dessous.

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `mimalloc` / `libmimalloc-sys` | allocateur de Microsoft, en production dans de nombreux projets ; 27 millions de téléchargements récents de la crate |
| `bumpalo` | arène la plus utilisée de l'écosystème (206 millions de téléchargements récents), testée sous Miri par ses auteurs |
| `hashbrown` | la table de la bibliothèque standard |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `boxcar`, `arrayvec`, `rtrb`, `memory-stats`, `sysctl`, `page_size`, `sysinfo`, `raw-cpuid`, `getrandom`, `blake3`, `quanta` | crates largement employées, interfaces sûres ; leur `unsafe` enveloppe des appels au système, une instruction du processeur (pour `quanta`, la lecture du registre du compteur, `src/clocks/counter.rs`) ou de la mémoire non initialisée |
| `loom` | tests seulement ; l'outil de référence de l'écosystème pour explorer les entrelacements (projet tokio) |
| `cap`, `allocation-counter` | tests seulement ; petites, lisibles en entier (lues le 2026-11-17) |

