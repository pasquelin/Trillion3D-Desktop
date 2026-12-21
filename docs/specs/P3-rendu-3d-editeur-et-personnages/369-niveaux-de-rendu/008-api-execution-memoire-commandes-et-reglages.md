# Niveaux de rendu — 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande et réglages

Index : [Sommaire et validation](004-niveaux-de-rendu-sommaire-et-validation.md)

## 4. API publique

Esquisses. Aucune générique publique entre crates (D14). Les types de niveau et de groupe vivent dans le
socle des réglages (R-NDR-1), pour que chaque module les nomme sans dépendre de cette crate.

```rust
// In t3dd_settings (asked by R-NDR-1): closed enums every module may name.
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, SettingChoice, Reflect)]
pub enum RenderLevel { Minimal = 0, Low = 1, Medium = 2, High = 3, Unbounded = 4 }

#[derive(Copy, Clone, Eq, PartialEq, Debug, SettingChoice, Reflect)]
pub enum LevelGroup {
    Resolution, Detail, Textures, Shadows, Lighting, IndirectLight, Atmosphere, PostImage,
    Effects, VegetationTerrain, Characters, Simulation, Audio, Interface, Capture,
}

// In t3dd_render_levels.
/// Effective level of every group in one world, and the adaptation position. Read-only for games.
#[derive(Resource, Reflect)]
pub struct RenderLevels {
    pub groups: [GroupLevel; LevelGroup::COUNT],
    pub pending: Option<PendingSwitch>,
    pub power_layer: PowerLayerState,
}

#[derive(Copy, Clone, Reflect)]
pub struct GroupLevel {
    pub level: RenderLevel,
    pub source: SettingSource,        // from t3dd_settings (163 §3.7)
    pub adapt_position: u8,           // 0 ..= render.levels.adapt.steps
}

/// Pure rule: facts in, level per group out. Used by the derived default and by `render.level.explain`.
pub fn start_levels(facts: &FactView, policy: &PolicyTable, out: &mut [LevelChoice; LevelGroup::COUNT]);

/// Pure plan: reserves in, caps out, into a buffer sized at freeze.
pub fn memory_plan(budget_bytes: u64, share: f32, reserves: &[ReserveDemand], caps: &mut [u64]) -> PlanState;

/// One governor decision; no allocation; state sized at freeze.
pub fn governor_step(state: &mut GovernorState, measures: &PeriodMeasures, bounds: &AdaptBounds) -> Option<AdaptStep>;

/// The values every declared level reaches, for the pipeline inventory of 013.
pub fn reached_values(registry: &SettingsSchema, visit: &mut dyn FnMut(SettingId, &SettingValue));
```

`FactView`, `SettingsSchema`, `SettingValue`, `SettingSource` sont ceux de `163`. `PolicyTable` est la
table lue et validée (§3.9), en tableaux plats.

### 4.1 Les codes d'erreur

| Code | Quand | Ce qu'il dit |
|---|---|---|
| `render_level.policy_invalid` | chargement d'une table : fait inconnu, condition mal formée, ligne non mesurée en production | fichier, ligne, champ, raison |
| `render_level.memory_fixed_over` | un niveau dont les réserves fixes dépassent l'enveloppe | réglage, taille demandée, enveloppe, budget lu |
| `render_level.group_unknown` | un réglage déclare un groupe hors de la liste (au gel, par `163`) | réglage, groupe |
| `render_level.not_adaptable` | `adapt` sur un réglage `simulation`, `reload`, `build` ou non numérique (à la compilation) | réglage, raison |
| `render_level.reload_host_in_level` | un réglage `reload(host)` porte des valeurs de niveau | réglage |
| `render_level.proposal_unknown` | `render.level.proposal.dismiss` sur un identifiant inconnu ou expiré | identifiant |
| `render_level.measure_not_bench_host` | `render.levels.policy.measure` hors d'un hôte de banc | hôte |
| `module.absent` | toute commande `render.level.*` sans le module (`163`) | module |

## 5. Modèle d'exécution

| Travail | Où | Quand | Coût |
|---|---|---|---|
| validation de la table de politique | tâche de service | démarrage, rechargement de la table | une lecture de fichier ; hors de l'image |
| fait dérivé `policy_class` | fournisseur de faits (façade de `163`) | gel ; changement d'un fait lu | une boucle sur les lignes ; pure |
| règle de départ | registre (`163` §3.10) | à chaque réévaluation du défaut | pure ; aucune allocation |
| plan de mémoire | fournisseur de faits | gel ; changement de budget, de niveau ou d'une réserve | pure ; tampon réservé au gel |
| demande « prêt » à `013` | tâche de service | à une écriture de niveau en attente | une lecture de l'inventaire |
| écriture groupée d'un niveau | registre (`163`) | frontière d'image | celle de `163` |
| régulateur d'adaptation | tâche de service planifiée par période | une fois par `adapt.period_ms`, si actif et non figé | quelques comparaisons ; aucune allocation |
| couche d'énergie | réaction à `setting.fact.changed` sur `power.*` | au changement | quelques écritures passagères |
| commandes de lecture | file des commandes | à la demande | lecture de l'état |

**Rien sur le chemin de l'image.** Aucun nœud du graphe d'image n'appartient à ce module. Les mesures
qu'il lit sont publiées par `032` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; il les lit après coup, une fois par période.

**Ordre dans le pipeline.** Une écriture prend effet à la frontière d'image (`163`) ; la simulation N+1,
la préparation N et la carte N−1 continuent (D3). Une bascule en attente ne retarde aucune image.

**Synchronisation.** Aucun verrou sur le chemin d'une image. L'état du régulateur n'est touché que par sa
tâche. La ressource `RenderLevels` se met à jour à la frontière d'image, avec les écritures.

## 6. Mémoire

| Donnée | Taille | Durée |
|---|---|---|
| table de politique | quelques Kio (lignes × conditions), tableaux plats | vie de l'hôte ; remplacée entière au rechargement |
| profils construits | portés par `163` (cinq par groupe) | vie de l'hôte |
| plan de mémoire | une entrée par réserve déclarée (dizaines) ; tampon réservé au gel | vie de l'hôte |
| état du régulateur | par groupe : position, horloges de tenue ; par réglage adaptable : valeur de base ; anneau d'historique de `adapt.history_len` | vie du monde |
| `RenderLevels` | quinze entrées | vie du monde |

Zéro allocation par période (essai `governor_step_allocates_nothing`) et par plan
(`memory_plan_allocates_nothing`). Rien ne change : rien n'est calculé (C-5).

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. **Choisir un niveau est écrire un réglage** (`163` §3.5) :
`setting.set {name: "render.level", value: "low"}`, `setting.set {name: "render.level.shadows", value:
"high"}`, `setting.clear` pour revenir à la règle. Aucune commande à part ne double `setting.set`.

### 9.1 Lectures

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `render.level.status` | `track?` | niveau global, niveau effectif et source par groupe, bascule en attente (variantes restantes), adaptation (active, dort, bloquée et pourquoi), couche d'énergie (active, inactive, indisponible), enveloppe (état) | `observe` | non | — |
| `render.level.why` | `group?`, `track?` | par groupe : niveau, source, règle, faits lus, version de table, ajustements, valeurs masquées (§3.10) | `observe` | non | — |
| `render.level.table` | `group?`, `level?`, `setting?`, `page?` | par réglage : groupe, cinq valeurs, valeur effective, source, `masked_by`, adaptable, catégorie de mémoire | `observe` | non | — |
| `render.level.cost` | `level`, `group?` | coût publié pour la classe de la machine ; `not_measured` sinon | `observe` | non | — |
| `render.level.memory` | `adapter?` | budget lu, part, enveloppe, demandes, planchers, plafonds, réserves rognées, état (`fits`, `trimmed`, `below_floor`) | `observe` | non | — |
| `render.level.adapt.history` | `count?` | derniers pas : instant, groupe, positions, signal | `observe` | non | — |
| `render.level.groups` | — | les quinze groupes : code, libellé, goulot, rang d'impact, nombre de réglages | `observe` | non | — |
| `render.level.content` | `level?`, `group?`, `track?` | objets présents et absents par niveau (`present_from`, §3.5.1) ; matières et branches atteintes par niveau (§3.5.2) | `observe` | non | — |

### 9.2 Essais à blanc et politique

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `render.level.explain` | `facts` (chemin d'un fichier de faits) ou `facts_inline` | niveau par groupe, raisons, plan de mémoire, sans rien appliquer | `observe` | non | — |
| `render.level.policy.check` | `path` | table valide ou liste d'erreurs (`render_level.policy_invalid`) | `observe` | non | — |
| `render.level.policy.reload` | — | table relue ; la règle réévaluée ; prise d'effet selon §3.10 | `control` | non | `render.level.rechosen` si un niveau change |
| `render.level.policy.list` | — | lignes de la table effective : origine (moteur, projet), conditions, départ, mesure | `observe` | non | — |

### 9.3 Propositions

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `render.level.proposal.list` | — | propositions ouvertes : identifiant, groupe, de, vers, raison, mesure | `observe` | non | — |
| `render.level.proposal.dismiss` | `id` | la proposition tue pour `propose.dismiss_ms` | `control` | non | `render.level.proposal_dismissed` |

### 9.4 Outil de mesure de la politique (hôte de banc seulement)

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---|---|---|---|:---:|---|
| `render.levels.policy.measure` | `scene`, `levels?`, `duration_s?`, `out` (chemin) | ligne candidate : faits de la machine, part des images hors budget et minimum de cadence par niveau et par groupe, mémoire, commit | `persist` (travail de fond) | **oui** sur un fichier qui existe : la version remplacée est gardée par la règle de `persist` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `job.*` |

Déclarée `only_in = development` (DEC-144) : absente d'un jeu livré (« essais jamais dans le livré »).

### 9.5 Événements du domaine

| Événement | Charge | Quand |
|---|---|---|
| `render.level.changed` | groupes, de, vers, cause (`player`, `command`, `rule`, `film`) | après une bascule écrite |
| `render.level.pending` | groupes, variantes restantes | une fois, quand une bascule attend « prêt » |
| `render.level.rechosen` | ancien et nouveau niveau par groupe, raisons, prise d'effet | la règle donne un autre résultat |
| `render.level.adapted` | groupe, positions, signal | à chaque pas d'adaptation |
| `render.level.proposal` | identifiant, groupe, de, vers, raison, mesure | proposition ouverte |
| `render.level.proposal_dismissed` | identifiant | proposition écartée |
| `render.level.memory_trimmed` | réserves, d'avant et d'après, enveloppe | plan changé avec réserves rognées |
| `render.level.power_layer` | état (`on`, `off`), fait en cause, bandes | couche posée ou retirée |

Les valeurs elles-mêmes se suivent par `setting.changed` de `163`.

### 9.6 Deux appels, tels qu'un agent les écrit

```json
{"command": "render.level.why", "args": {"group": "shadows"}}
→ {"group": "shadows", "level": "low", "source": "default",
   "rule": {"policy_class": "laptop-integrated", "table_version": 3},
   "facts": {"gpu.memory.budget_bytes": 3221225472, "gpu.unified_memory": true, "device.class": "laptop"},
   "adjusted": ["memory_envelope"], "masked": []}

{"command": "render.level.explain", "args": {"facts": "machines/telephone-6go.toml"}}
→ {"groups": {"resolution": "low", "shadows": "minimal", "...": "..."},
   "memory": {"state": "trimmed", "envelope_bytes": 805306368, "trimmed": ["shadows.atlas.size"]}}
```

## Réglages

Règle : `docs/regles/10-tout-reglable.md`. Portées : `m` moteur, `p` projet, `pf` plateforme, `s` scène,
`u` utilisateur, `t` par monde (`scope = track`). « À mesurer » : défaut provisoire, fixé par le banc nommé.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---|---|---|---|---|---|:---:|---|
| `render.level` | choix `minimal`, `low`, `medium`, `high`, `unbounded` | règle `start_level_rule` (§3.9) ; DEC-363 | les cinq | — | p, pf, s, u, session ; t ; `writer = player` | bascule (§3.11) | — (c'est le sélecteur) |
| `render.level.<groupe>` (quinze) | choix, idem | profil du global | les cinq | — | idem | bascule | — |
| `render.levels.unknown_machine_level` | choix | `medium` ; DEC-363 | les cinq | — | p, pf | réévaluation | — |
| `render.levels.auto_start_max` | choix | `high` ; `reasoning:` colonne 4 = budgets de film (§3.3) | les cinq | — | p, pf | réévaluation | — |
| `render.levels.web_start_max` | choix | `medium` ; `002` Q-11 | les cinq | — | p | réévaluation | — |
| `render.levels.offered` | liste de choix | les cinq | 1 à 5 éléments | — | p | immédiat (menus) | — |
| `render.levels.policy.paths` | liste de chemins | table du moteur seule | 0 à 16 | — | p | rechargement (table) | — |
| `render.levels.rechoose_at` | choix `next_load`, `immediate`, `never` | `next_load` ; brief de P3 | — | — | p | immédiat | — |
| `render.levels.rechoose_on_power` | booléen | vrai ; `003` R1 (réglages propres au matériel sur batterie) | — | — | p, pf, u ; `writer = player` | réévaluation | — |
| `render.levels.memory.share` | réel | **par niveau** | 0,05 à 0,95 | part du budget | p, pf | plan refait | 0,30 / 0,35 / 0,40 / 0,45 / 0,60 ; `to_measure: bench/niveaux-memoire` |
| `render.levels.memory.cap_bytes` | `Option<u64>` | vide | 64 Mio à 1 Tio | octets | p, pf, u | plan refait | — |
| `render.levels.memory.unknown_budget_share` | réel | 0,5 ; `reasoning:` sans budget lu, moitié de la mémoire de la carte | 0,1 à 0,9 | part | p, pf | plan refait | — |
| `render.levels.adapt.enabled` | booléen | `by_host(development = true, shipped = true)` ; faux posé par film et bancs | — | — | p, pf, u, session ; t ; `writer = player` | immédiat | — |
| `render.levels.adapt.period_ms` | entier | 1 000 ; `003` R4, `002` S47 (une lecture par seconde) ; `to_measure: bench/niveaux-adaptation` | 100 à 10 000 | ms | p, pf | immédiat | — |
| `render.levels.adapt.steps` | entier | 4 ; `to_measure: bench/niveaux-adaptation` | 1 à 16 | pas | p | immédiat | — |
| `render.levels.adapt.down_after_ms` | entier | 500 ; `to_measure` | 0 à 10 000 | ms | p, pf | immédiat | — |
| `render.levels.adapt.up_after_ms` | entier | 5 000 ; `to_measure` | 500 à 120 000 | ms | p, pf | immédiat | — |
| `render.levels.adapt.headroom` | réel | 0,1 ; `reasoning:` marge comme `032` | 0 à 0,5 | part de la période | p, pf | immédiat | — |
| `render.levels.adapt.history_len` | entier | 64 | 8 à 1 024 | pas | m | gel | — |
| `render.levels.group.<groupe>.impact_rank` | entier | table du §3.4 ; `to_measure: bench/niveaux-adaptation` | 1 à 15 | rang | p | immédiat | — |
| `render.levels.power.enabled` | booléen | vrai | — | — | p, u ; `writer = player` | immédiat | — |
| `render.levels.power.warm_bands`, `.hot_bands`, `.overheat_bands`, `.low_power_bands` | entiers | 0 ; 1 ; 2 ; 1 ; `003` R4 ; `to_measure: bench/niveaux-chaleur` | 0 à 4 | niveaux | p, pf | immédiat | — |
| `render.levels.power.release_ms` | entier | 30 000 ; `to_measure: bench/niveaux-chaleur` | 0 à 600 000 | ms | p, pf | immédiat | — |
| `render.levels.propose.enabled` | booléen | vrai | — | — | p, u ; `writer = player` | immédiat | — |
| `render.levels.propose.after_ms` | entier | 10 000 ; `to_measure` | 1 000 à 600 000 | ms | p | immédiat | — |
| `render.levels.propose.window_ms` | entier | 60 000 | 10 000 à 3 600 000 | ms | p | immédiat | — |
| `render.levels.propose.dismiss_ms` | entier | 600 000 | 0 à 86 400 000 | ms | p, u | immédiat | — |
| `render.levels.film_level` | choix | `unbounded` ; DEC-146, DEC-348 | les cinq | — | p ; portée de sortie du film | au départ du travail | — |

**Ce que ce design demande aux réglages des autres** : leurs cinq valeurs dans `levels(...)`, leur
groupe, `adapt(step)` pour les réglages adaptables, `memory(category, class)` pour les réserves de la
carte. La liste par spec est au §13.3 de la partie 009.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|---|---|---|
| nombre de niveaux | 5 | DEC-363 ; toutes les tables de toutes les specs ont cinq colonnes ; un sixième changerait leur sens |
| ordre et noms de code des niveaux | `minimal` < `low` < `medium` < `high` < `unbounded` | les fichiers de profils, de politique et de joueur les nomment ; un renommage casserait les fichiers existants (même raison que l'ordre des sources de `163` §3.4) |
| liste des groupes | quinze (§3.4) | elle fixe à quel profil un réglage appartient ; un groupe ajouté passe par ce design (§3.4) |
