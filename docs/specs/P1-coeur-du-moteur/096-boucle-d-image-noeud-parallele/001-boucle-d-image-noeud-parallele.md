# 096 — `frame-L11`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un nœud de famille redevient parallèle : la part d'un nœud est une fenêtre de rangs de sa 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `frame-L11` (`002-boucle-d-image/007-temps-du-film-et-horloges.md` A13.73, 2026-11-27)
- **Contenu** : **un nœud de famille redevient parallèle** : la part d'un nœud est une fenêtre de rangs de sa première requête, avec un curseur par membre tenu par `FamilySteps` et avancé par le nœud 1 seul ; `StepQuota` planifie la fenêtre et `single_task` part ; le même monde sur toute machine et à tout nombre de participants ; « un pas sur n » reste par index (le passage aux rangs se tranche à P6d avec le banc des PNJ) ; signatures par amendement à son départ
- **Fichiers possédés** : à fixer à son départ (`src/family/**`, `src/step/boundary.rs`, `tests/l11_*.rs`)
- **Dépend de** : `frame-L3b` ; `ecs-L12` ; avant `frame-L9` (la remise du curseur au retour en arrière)
- **Critère de fin** : ses tests ; aucune allocation dans un pas ; `tools/check.sh`
- **Tests et bancs portés** : `family_window_same_rows_any_cut_and_workers`, `family_share_served_once_whatever_the_cut` (repris)

## Précision (2026-12-21, vue à la relecture de `ecs-L12`)

À écrire au départ de ce lot, avec les signatures :

- **Le curseur.** Il reste réduit au nombre de lignes de la requête. Le plan ne donne pas encore ce nombre au paramètre : ce lot le lui donne.
- **La prédiction.** Un système `predicted` qui écrit ne compte pas les mêmes rangs sur un client et sur l'autorité. Ce lot dit si une famille peut être `predicted`, et refuse le cas sinon.
- **Les changements.** Un changement hors de la fenêtre n'est plus vu ensuite, sauf avec `read_changes_since`. Une famille qui filtre les changements emploie cette lecture.
- **Les canaux.** Aucun changement : A57.9 interdit déjà `ChannelOut` dans une famille.

## Signatures et précisions (départ du lot, 2026-12-31)

**Les signatures.** Dans `t3dd_ecs` :

| Nom | Rôle |
|-----|------|
| `SystemNeed::plan_rows(state, plan)` | appelé après le plan de tous les paramètres, avant la recherche de la fenêtre ; ne fait rien par défaut ; `#[system]` et `#[derive(SystemNeeds)]` écrivent l'appel |
| `NeedPlan::rows() -> Option<u32>` | le nombre de lignes que comptent les rangs d'une fenêtre ; `None` pour un nœud qui ne se restreint pas |
| `NeedPlan::filters_changes() -> bool` | la première requête filtre les changements |
| `NeedBuild::want_row_laps()` | le paramètre sert les lignes tour par tour ; décidé quand tous les paramètres sont construits, quel que soit leur ordre |

`StepQuota` garde ses fonctions publiques. Aucun réglage neuf : le lot n'ajoute aucune valeur de comportement.

**Le curseur.** `FamilySteps` tient un curseur par membre. Le plan du premier passage note trois
nombres : les lignes de la requête, la longueur de la fenêtre, la version de la course. Le nœud 1
avance le curseur au pas suivant, et le garde sous le nombre de lignes. Une porte fermée ne note
rien : le curseur ne bouge pas. Un pas rejoué au même rang sert les mêmes lignes.

**Les sous-pas.** Tous les passages d'un pas servent la même fenêtre : une ligne servie joue tout le
pas. La longueur est la part du dernier passage, la plus petite. Elle est inférieure d'une unité au
plus à celle du premier. Écarté : une fenêtre par passage, car une ligne n'avancerait que de `dt / n`.

**« Un pas sur n ».** Il reste par index. Le nœud devient parallèle et parcourt toutes ses lignes,
sans fenêtre. Les lignes dues sont partout dans la requête, et une fenêtre en laisserait de côté à
chaque tour. Le quota compte les entités servies, comme avant ; il ne borne pas cette cadence.

**La prédiction.** Une famille peut être `predicted`.

| Première requête du système `predicted` | Règle |
|------------------------------------------|-------|
| aucune | permis ; une seule tâche |
| elle lit | permis ; une seule tâche, toutes les lignes ; le curseur reste dans une ressource `predicted` du module (`004-monde-entites-et-composants` §3.9), qu'un retour en arrière remet |
| elle écrit | refusé à la construction, `ecs.declaration_refused`, avec la raison ; le refus lit les classes déclarées, donc le même projet est refusé partout |

Un système `predicted` et `derived` garde toutes ses lignes : il suit la règle ordinaire.

**Les changements.** Quand la première requête filtre les changements, `StepQuota` emploie
`read_changes_since` avec la version du début du tour d'avant. Un changement n'est pas perdu ; il
peut être vu à deux tours. Limite : une création ou une destruction déplace des rangs. Une ligne
déplacée derrière le curseur saute un tour, et un changement plus ancien que le tour d'avant n'y est
plus vu. Un système qui doit voir chaque changement emploie « un pas sur n » sans filtre, ou une marque
qu'il efface. Écartés : garder une version plus ancienne tant qu'une ligne a bougé, car dans un monde
où des entités naissent et meurent à chaque tour le filtre ne retiendrait plus rien ; une version par
ligne et par système, pour sa mémoire.

**Le temps mesuré.** Chaque tâche compte sa durée et ses unités ; le nœud 1 lit leur somme. Le budget
reste donc un temps de travail, le même calcul à tout nombre de participants.

**État de l'art (DEC-313, vérifié le 2026-12-31).** Le tour de rôle à quota, à coût constant par
élément : Shreedhar et Varghese, « Efficient Fair Queuing Using Deficit Round-Robin », 1996
(cs.bu.edu/faculty/matta/Teaching/cs655-papers/DRR.pdf). Écarté : une prise de travail par compteur
partagé, dont l'ordre d'arrivée des participants déciderait des lignes.

**Fichiers du lot.** `crates/t3dd_ecs/src/stage/need.rs`, `src/stage/node.rs`, `src/query/state.rs`,
`tests/l12_window.rs` ; `crates/t3dd_ecs_macros/src/needs.rs`, `src/system.rs` ;
`crates/t3dd_frame/src/family/mod.rs`, `src/family/quota.rs`, `src/step/tests.rs`,
`tests/l3_cases/family.rs`, `tests/l3_cases/family_window.rs` (neuf) ;
`docs/help/en/world/systems.md`. `src/step/boundary.rs` ne change pas : le nœud 1 appelle déjà
l'ouverture du pas des familles.

**Essais.** `family_window_same_rows_any_cut_and_workers`,
`family_share_served_once_whatever_the_cut` (repris), `passes_of_a_step_serve_the_same_rows`,
`a_change_out_of_the_window_waits_for_its_window`,
`a_predicted_family_keeps_every_row_and_never_writes_by_rank`,
`the_window_of_a_family_allocates_nothing`, `the_cursor_moves_past_what_was_planned_only`,
`laps_are_planned_once_every_parameter_is`, `rows_destroyed_leave_the_same_windows_on_any_machine`,
`the_tasks_of_a_node_add_their_units_and_their_time`.

## Rapport

**Relecture complète (2027-01-01, un tour).** Aucun défaut réel dans le code du moteur. La relecture a
ajouté deux essais, complété `laps_are_planned_once_every_parameter_is` par un paramètre tenu dans un
groupe, précisé deux commentaires de `StepQuota`, et écrit dans la spec 094 la remise des curseurs.

**Contrôles sur GitHub (`tools/check.sh --lot`, macOS et Linux).** Verts : 53054167844 (code de
l'auteur, `ca47334`), 53071470109 (après la relecture, `develop` réuni, `675509f`).

**Fautes vues rouges.** L'auteur : passage 53062946215. La relecture, travail Linux des passages
53075093422 (fautes 1, 4 et 6) et 53076988281 (fautes 2, 3 et 5), sur une branche jetable supprimée :

| Faute | Essai rouge |
|-------|-------------|
| 1. un groupe de paramètres n'appelle plus `plan_rows` | `laps_are_planned_once_every_parameter_is` |
| 2. `plan_rows` appelé avant les plans | `laps_are_planned_once_every_parameter_is`, et cinq essais de `family_window.rs` |
| 3. le curseur n'est plus réduit quand des lignes partent | `the_cursor_moves_past_what_was_planned_only` |
| 4. la durée de la dernière tâche remplace la somme | `the_tasks_of_a_node_add_their_units_and_their_time` |
| 5. les unités de la dernière tâche remplacent la somme | `the_tasks_of_a_node_add_their_units_and_their_time` |
| 6. le départ de la fenêtre est borné au lieu d'être réduit | `rows_destroyed_leave_the_same_windows_on_any_machine` |

**Limites.**

- Un changement peut être perdu quand une ligne passe derrière le curseur (« Les changements »).
- Un système qui panique perd la fenêtre de ce pas : le curseur avance quand même.
- Le retour en arrière n'existe pas encore : `frame-L9` remet les curseurs (spec 094).
- Un système `predicted` et `derived` garde sa fenêtre : lu dans le code, sans essai dédié.
- Aucun gain de vitesse n'est mesuré.

**Conformité** : le relecteur a comparé la spec et le code point par point. Chaque promesse est tenue, avec les limites écrites ci-dessus. Le contrôle automatique de conformité est vert sur la branche.
