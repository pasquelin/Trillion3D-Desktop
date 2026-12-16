# P1-lots — 2. Ordre de lancement … 2.3 Ce qui débloque le plus
Index : [P1-lots.md](../P1-lots.md)

## 2. Ordre de lancement

### 2.1 Ce que chaque validation ouvre

`core-L0b` attend **les sept** validations, et tout lot qui emploie une de ses clés l'attend :
`ordonnanceur-L0` (donc tout l'ordonnanceur), `ecs-L2`, `ecs-L3` (donc `ecs-L3` à `L9`),
`commandes-L2` (donc `L3` à `L9`), `reglages-L1` et `L2`, `scene-L0` (donc toute la scène),
`core-LT4`. `commandes-L1` et `reglages-L1` demandent de plus les six autres designs
validés. Ce qui peut partir avant la septième validation :

| Designs validés | Lots qui peuvent partir |
|-----------------|-------------------------|
| `core.md` seul | rien : `core-L0`, qui précède tous les lots, attend aussi `commandes.md` |
| `core.md` et `commandes.md` | `core-L0`, puis `core-L1` à `L5`, `core-L8` ; `core-LT1` si l'amendement de `workspace.md` est validé ; `core-LT2` aussi (il n'attend plus que `prep-pistes` et `prep-commandes-recherche`, fusionnés le 2026-11-19 ; DEC-223, §4.5 point 87) |
| et `ecs.md` | `ecs-L1` |
| et `frame.md` | `frame-L0` (puis rien : `frame-L1` attend `reglages-L1`) |
| les sept | `core-L0b`, puis tout le reste |

Le parallélisme de P1 n'existe donc qu'après la septième validation ; `core-L0b` reste en
une passe, sans coût, puisque `commandes-L1` et `reglages-L1` attendent déjà les sept. Ordre de validation conseillé au mainteneur : `core.md` et
`commandes.md` ensemble (pour `core-L0`), puis `ecs.md`, `frame.md`, et les trois autres.

### 2.2 Vagues, cinq agents au plus

Calcul sur la table du §1, sept designs validés, **cinq lots au
plus en même temps** ; les lots en tête de vague ont le plus long chemin derrière eux. Un
lot part dès que ses propres dépendances sont fusionnées, sans attendre la fin de la vague.

| Vague | Lots (≤ 5) | Ce qui la débloque | Remarque |
|:---:|------------|--------------------|----------|
| V1 | `core-L0` | `core.md`, `commandes.md` validés | seul : il écrit le `Cargo.toml` racine |
| V2 | `core-L1`, `core-L0b`, `core-L2`, `core-LT1` | `core-L0` ; les sept validés pour `L0b` | `core-L0b` est le seul de la vague à écrire `[workspace.dependencies]` ; **amendement 2 de `core.md`** : `core-L2` finit après `core-L1` (`TransferCurve`) et `core-L0b` (`libm`), `core-LT1` est fusionné après `core-L0b` (retrait de `joltc-sys` et `kira`) |
| V3 | `core-L3`, `core-LT2` | `core-L1`, `core-LT1` | |
| V4 | `core-L4` | `core-L3` | goulet : un seul lot possible |
| V5 | `core-L5`, `ecs-L1`, `core-L8` | `core-L4` | |
| V6 | `ordonnanceur-L0`, `ecs-L3`, `commandes-L1`, `frame-L0`, `reglages-L1` | `core-L5`, `ecs-L1`, `core-L0b` | `ecs-L2` attend une place |
| V7 | `ordonnanceur-L1`, `ecs-L2`, `frame-L1`, `scene-L0`, `commandes-L2` | `ordonnanceur-L0`, `reglages-L1`, `commandes-L1` | `reglages-L3` attend |
| V8 | `ordonnanceur-L2`, `scene-L1`, `reglages-L2`, `core-LT3`, `commandes-L4` | `ordonnanceur-L1`, `commandes-L2`, `ecs-L2` | `commandes-L5`, `reglages-L3` attendent |
| V9 | `ordonnanceur-L3`, `ordonnanceur-L4`, `scene-L2`, `reglages-L4` (coupé le 2026-11-24 : `reglages-L4a` tout de suite, `reglages-L4b` après `commandes-L11`), `commandes-L5` | `ordonnanceur-L2`, `reglages-L2` | |
| V10 | `ecs-L4`, `frame-L2`, `scene-L3`, `ordonnanceur-L5`, `core-LT4` | `ordonnanceur-L3`, `L4` | `frame-L2` attend aussi `commandes-L1` (seconde passe), déjà fusionné |
| V11 | `ecs-L5`, `scene-L8`, `reglages-L3`, `ordonnanceur-L6` (écriture), `commandes-L10` | `ecs-L4` ; `commandes-L1` pour `commandes-L10` | `ecs-L5` attend aussi `ordonnanceur-L2` (troisième passe), déjà fusionné ; `reglages-L3` attend aussi `commandes-L1` (troisième passe), déjà fusionné ; `commandes-L10` (DEC-223) n'attend que `commandes-L1` et le gel des deux jeux d'intentions, et ne retient que `commandes-L9` : il prend la place libre de V11 |
| V12 | `ecs-L6a` (en cours), la reprise de `core-LT5`, `levee-base`, `levee-math`, `levee-ecs-a` | `ecs-L5`, `core-LT4`, `reglages-L4a` ; rien pour la reprise ; la reprise pour `levee-base`, `levee-math`, `levee-ecs-a` | refaite le 2026-11-26 (DEC-236, DEC-237) ; fusionnés à cette date : `ordonnanceur-L5`, `reglages-L4b`, `commandes-L11`, `core-LT4`. La reprise donne aux autres le contrôle juste ; `levee-base` débloque sept lots (les unités) ; `levee-ecs-a` doit finir avant `ecs-L6c` |
| V13 | `ecs-L6b` (dès `ecs-L6a` fusionné), `levee-settings`, `levee-alloc`, `levee-command`, `levee-mcp-utcp` | `ecs-L6a`, `levee-base` | `ecs-L6b` en tête : chemin critique ; `levee-settings` ouvre `levee-frame` ; `levee-mcp-utcp` ouvre la chaîne de `core-L7a` (par `commandes-L4d`) ; `levee-reflect` attend une place |
| V14 | `levee-frame`, `levee-tasks`, `levee-journal-collections-profiling`, `commandes-L4d`, `levee-reflect` | `levee-settings`, `levee-alloc`, `levee-mcp-utcp` | `levee-frame` en tête : `frame-L3` l'attend (il ajoute une vague au chemin critique) ; à la fin de la vague, tout ce que `core-L7a` attend est fusionné |
| V15 | `frame-L3`, `core-L7a`, `levee-ecs-b`, `ecs-L7`, `levee-scene` | `ecs-L6b`, `levee-frame` ; pour `core-L7a`, `commandes-L4d` et les lots de levée du socle (§1.1) | **`core-L7a` : tout réglage se lit et s'écrit par MCP, depuis `p1-settings-host`** (DEC-237 ; trois vagues avant la façade entière, qui serait en V18) ; `levee-ecs-b` finit avant `ecs-L6c` ; `levee-scene` avant `scene-L4` |
| V16 | `core-L6`, `ecs-L6c`, `scene-L4`, `frame-L4`, `frame-L5` | `frame-L3`, `levee-ecs-a`, `levee-ecs-b`, `levee-scene`, `ecs-L7` | `ecs-L6c` (le regel) n'a aucun fichier commun avec `frame-L3` ni `ecs-L7` ; `levee-project` et `commandes-L4c` attendent une place |
| V17 | `commandes-L3`, `scene-L5`, `scene-L6`, `frame-L6`, `levee-project` | `core-L6`, `scene-L4`, `frame-L5`, `levee-frame` | **à la fin de la vague, les treize lots `levee-*` sont fusionnés : l'agent qui conduit fusionne `core-LT5`**, étape `hardcoded` bloquante (DEC-236) ; dès lors, chaque lot lance `dev.hardcoded.check` sur ses fichiers |
| V18 | `core-L7b`, `scene-L10`, `levee-tooling`, `commandes-L4c` | `commandes-L3`, `scene-L5`, `scene-L8` ; `core-LT5` fusionné pour `levee-tooling` | `core-L7b` en tête : chemin critique ; `scene-L10` ouvre `scene-L7` et `commandes-L6` ; une place libre |
| V19 | `ecs-L8`, `commandes-L6`, `frame-L7`, `scene-L7` | `core-L7b`, `scene-L10`, `reglages-L3`, `levee-project`, `commandes-L4d` | trois lots dans `examples/p1-simulation`, chacun ses fichiers ; `commandes-L6` attend `scene-L10` (`t3dd merge-driver`) ; une place libre |
| V20 | `ecs-L8b` (premier temps) seul, tout de suite, puis `ecs-L10a` ; `commandes-pour-le-monde` dès que `commandes-L13` est fusionné ; `commandes-L8`, `core-LT6`, `reglages-L6`, `commandes-L7` | `ecs-L8`, `commandes-L6`, `frame-L7`, `levee-tooling` ; `ecs-L10a` après `ecs-L8b` (premier temps ; `src/commands/**`, `src/entity/world.rs` communs) ; jamais en même temps que `commandes-pour-le-monde` (la page `docs/help/en/world/world-commands.md`) ; `commandes-pour-le-monde` après la fusion de `commandes-L13` (`crates/t3dd_command/src/boundary.rs`, `envelope.rs`, `registry.rs`, `lib.rs`, `src/tests/mod.rs`), jamais en même temps que `commandes-L14` (les mêmes, plus `context.rs`) ni que `commandes-L15` (`gate.rs`, `decl.rs`, `crates/t3dd_command_macros/src/set.rs`) ; `ecs-L8b` et `commandes-pour-le-monde` n'ont aucun fichier commun (`ecs.md` amendement 76, brouillon) | `ecs-L8b` (premier temps) puis `ecs-L10a` (DEC-136) en tête : le premier temps d'`ecs-L8b` ouvre `ecs-L8c` et, avec `ecs-L10a`, `ecs-L10b`, puis `frame-L9` ; `commandes-pour-le-monde`, qui n'était dans aucune vague, ouvre `ecs-L8b-valeurs` et `frame-mondes-pretes` (`ecs.md` amendement 75, `frame.md` amendement 62, brouillons) ; `core-LT6` attend aussi `levee-tooling` (mêmes fichiers `xtask/**`) |
| V21 | d'abord `ecs-L10b` et `ecs-L8c` ensemble ; puis `frame-L9`, `ecs-L10c` et `ecs-L8b-valeurs` ensemble ; `ecs-L9`, `frame-L8` | `ecs-L10b` après `ecs-L10a` (`src/deferred/plan.rs` commun) ; `ecs-L8c` après `ecs-L8b` ; `frame-L9` après `ecs-L10a`, `ecs-L10b` et `ecs-L8c` ; `ecs-L10c` après `ecs-L10b` et `ecs-L8b` ; `ecs-L8b-valeurs` après `commandes-pour-le-monde`, `ecs-L10a` et `ecs-L10b` (`src/event/**`), jamais avec `facade-pour-le-monde` (la page, `crates/t3dd_engine/tests/world_facade.rs`) ; `frame-L7`, `ecs-L8` | `ecs-L10b` (la crate) et `ecs-L8c` (l'exemple) n'ont aucun fichier commun, ni `ecs-L10c`, `frame-L9` et `ecs-L8b-valeurs` (pages du manuel comprises : `ecs-L8b-valeurs` vit dans `src/commands/**`, `src/deferred/extract.rs`, `src/deferred/batch.rs`, `src/entity/world.rs`, `src/event/mod.rs` et `world/world-commands.md`) ; **DEC-235** : `ecs-L9` (C-4) et `frame-L8` (C-5), les deux bancs que la porte exige, écrits ici et mesurés en une série de nuit avant le rapport |
| V22 | `core-LT7`, `commandes-L10b`, `frame-etalonnage-photo` | `frame-L9`, `core-LT6`, `scene-L7`, `reglages-L6`, `commandes-L6` ; pour `commandes-L10b`, tous les lots qui déclarent des commandes (`frame-L9` le dernier) ; pour `frame-etalonnage-photo`, `ecs-L10c`, `frame-L9` et les trois lots de `frame.md` amendement 40 | les derniers lots du moteur avant la porte de P1 ; **`frame-systemes`, `frame-mondes-pretes` et `frame-regel`**, qui touchent `crates/t3dd_frame/src/conductor/cycle.rs`, sont hors des vagues, dans cet ordre (après `facade-pour-le-monde` pour `frame-regel`), **avant** `frame-etalonnage-photo` : s'ils ne sont pas fusionnés quand V22 s'ouvre, `frame-etalonnage-photo` attend le dernier d'entre eux, et ne tourne jamais en même temps qu'eux (`frame.md` amendement 62 point 2) |
| après la porte (DEC-235) | `core-L9`, `commandes-L9` (après `commandes-L10b`), `ordonnanceur-L6`, `ecs-L11`, `frame-L10`, `reglages-L7`, `scene-L9` | leurs lignes du §1 | les sept autres lots de bancs, écrits et mesurés quand la machine est libre, chacun avec sa relecture complète et sa conformité ; le rapport de P1 les dit reportés |

**Vagues refaites le 2026-11-26 (DEC-235, DEC-236, DEC-237)**, à partir de V12, sur l'état du jour
(V1 à V11 fusionnées ; `ecs-L6a` en cours ; `core-LT5` en attente sur sa branche) et sur les colonnes
« Dépend de » du §1, cinq lots au plus en comptant `ecs-L6a` ; la fusion de `core-LT5` n'occupe aucune
place (l'agent qui conduit la fait). **Vingt-deux vagues avant la porte**, au lieu de vingt : `ecs-L6a` et `ecs-L6b` se
suivent (l'ancienne V12 les mettait ensemble), et les lots de levée retiennent `frame-L3` d'une vague
(`levee-base` → `levee-settings` → `levee-frame` → `frame-L3`, quand `ecs-L6b` seul aurait permis
`frame-L3` en V14). La coupe de la façade n'ajoute aucune vague : `core-L7b` garde la place de
l'ancien `core-L7` sur le chemin. Les lots de bancs sortent des vagues, sauf `ecs-L9` et `frame-L8`
(DEC-235). Ce que le mainteneur voit plus tôt :
**en V15, `core-L7a`** (les réglages par MCP), au lieu de V18 pour la façade entière. Vérifié à la main
sur les colonnes « Dépend de », aucune boucle ; à recalculer par le script à la prochaine mise à jour.

**Vagues inchangées à `154fa75`** : les dépendances ajoutées (`scene-L0` et `reglages-L1` sur
`core-L5`, LT2 sur les bancs préparatoires) tombent sur des lots qui les attendaient déjà
(`core-L5` est en V5, `scene-L0` en V7, `reglages-L1` en V6 ; les bancs préparatoires sont
fusionnés avant les validations).

Vingt vagues depuis DEC-136, recalculées sur la table du §1 après la relecture de conformité
(placement par le plus long chemin restant, cinq lots au plus, chaque lot compté pour un temps ;
aucune boucle) (dix-neuf avant : la chaîne `ecs-L8` → `ecs-L10` → `frame-L9` →
`frame-L10` en ajoute une ; seize dans la première version : `core-L0b`, `core-L5` au manifeste
de `ordonnanceur-L0` et `commandes-L3` avant `core-L7` en avaient ajouté trois). Deux de ces
retards ne tiennent qu'à un manifeste, par la règle « une crate naît entière dans son lot » :
ils sont le prix de cette règle, accepté par les designs (`db22750`).
**Seconde passe (2026-11-18)** : toujours vingt vagues et un chemin critique de vingt lots, sur 73
lancements. Les dépendances ajoutées (`frame-L2` sur `commandes-L1` ; `frame-L4` sur `frame-L2` ;
`commandes-L6` sur `scene-L10` et `reglages-L3` ; `scene-L7` sur `scene-L10` ; `core-LT7` sur
`scene-L7`, `reglages-L6` et `commandes-L6` ; `scene-L10` sur `commandes-L1` et `commandes-L2`, relevé
par la relecture de conformité) tombent sur des lots déjà plus tôt dans l'ordre ; le lot neuf
`scene-L10` prend la place libre de V16. Seules bougent les vagues 16 à 20, sans en ajouter une. Les
sept lots qui changent de vague, tous d'une vague plus tard :

| Lot | Avant la seconde passe | Depuis | Pourquoi |
|-----|:---:|:---:|----------|
| `commandes-L6` | V16 | V17 | il attend `scene-L10` (`t3dd merge-driver`) |
| `commandes-L8` | V17 | V18 | il attend `commandes-L6` |
| `core-LT6` | V17 | V18 | il attend `commandes-L6` (`t3dd_cli`) |
| `commandes-L9` | V18 | V19 | il attend `commandes-L6` et `L8` |
| `core-L9` | V18 | V19 | une place libérée plus tard dans sa vague (cinq lots au plus) |
| `frame-L8` | V19 | V20 | idem |
| `reglages-L7` | V19 | V20 | idem |

Calcul refait par un script sur la colonne « Dépend de » du §1, après la relecture de conformité de la
seconde passe : aucune boucle ; l'ordre « avant » est celui du même calcul sans les dépendances de la
seconde passe. **Troisième passe (2026-11-18)** : aucun lot neuf ; trois dépendances nouvelles, demandées par
`ecs.md`, `commandes.md` et `reglages.md` : `commandes-L1` sur `core-L1`, `reglages-L3` sur
`commandes-L1`, `ecs-L5` sur `ordonnanceur-L2` (`scene-L4` attendait déjà `ecs-L5`) ; plus `frame-L0` sur
`core-L0b` (la clé `rustix`). Toutes tombent sur des lots déjà plus tôt dans l'ordre. `commandes-L1` n'attend pas
`ordonnanceur-L2` : `background_job_never_takes_frame_time` s'y joue avec une doublure de la bande de
fond, et pour de vrai à `commandes-L8` (`background_job_on_real_band`), qui attend les deux. Recalculé :
**aucun lot ne change de vague** par rapport à la seconde passe ; vingt vagues, cinq lots au plus, le
même chemin critique de vingt lots, aucune boucle.
**DEC-223 (2026-11-19)** : un lot neuf, `commandes-L10`, qui attend `commandes-L1` et ne retient que `commandes-L9` (le verdict
de `prep-commandes-recherche`) ; il prend la place libre de V11. Le retrait des dépendances aux bancs ne change aucune vague, puisque
les bancs n'entraient pas dans le calcul. Vingt vagues, cinq lots au plus, même chemin critique de vingt lots, 74 lancements, aucune boucle.
Mesures ensuite, une à la fois, machine au repos : `bench/ordonnanceur`,
`bench/alloc-frame`, `bench/journal`, `bench/maths-enveloppe`, `bench/demarrage`, `bench/pool`, les six de
l'ECS (C-4 en tête), `bench/scene-immobile-cpu` (C-5), `bench/frame-pipeline`,
`bench/reglages`, `bench/scene-document`, `bench/commandes-latence`, et, depuis DEC-136,
`bench/ecs-instantane`, `bench/resimulation`, `bench/session-solo`, puis les mesures du
rapport (C-1 avec du vrai code par `dev.build_time.run_series`, cache partagé, compilateur
expérimental).

### 2.3 Ce qui débloque le plus

**Chemin critique depuis le 2026-11-26** (DEC-235, DEC-236, DEC-237) : `ecs-L6a` → `ecs-L6b` →
`frame-L3` → `core-L6` → `commandes-L3` → `core-L7b` → `ecs-L8` → `ecs-L10` → `frame-L9` → `core-LT7`
(`frame-L10`, un banc, passe après la porte, DEC-235), et, à côté, la chaîne de levée `levee-base` →
`levee-settings` → `levee-frame`, qui retient `frame-L3` d'une vague. La chaîne de `core-L7a`
(`levee-base` → `levee-mcp-utcp` → `commandes-L4d` → `core-L7a`, et `levee-alloc` → `levee-tasks`) n'est
pas sur le chemin : elle finit en V15. L'ancienne écriture suit, pour l'histoire.

Chemin critique (vingt lots depuis DEC-136, **inchangé par les seconde et troisième passes**) : `core-L0` → `core-L1` → `core-L3` → `core-L4` →
`core-L5` → `ordonnanceur-L0` → `L1` → `L2` → `L3` → `ecs-L4` → `ecs-L5` → `ecs-L6a` → `ecs-L6b` → `frame-L3`
→ `core-L6` → `commandes-L3` → `core-L7` → `ecs-L8` → `ecs-L10` → `frame-L9` → `frame-L10` (depuis l'amendement 24 d'`ecs.md`, le 2026-11-26, l'ancien `ecs-L6` y compte pour deux lancements, `ecs-L6a` puis `ecs-L6b` : vingt et un lots pour le même travail ; `ecs-L6c` est hors du chemin) ; une
seconde chaîne de vingt lots partage les dix-neuf premiers et finit par `frame-L9` → `core-LT7`
(l'étape `multiplayer-options`, qui attend le code des options). Avant
DEC-136, il finissait par `ecs-L8` → `reglages-L6` → `reglages-L7` (dix-neuf lots), une vague
plus tôt. Ces lots passent en tête de leur vague ; leur relecture se demande dès leur
livraison.

| Lot | Lots qui en dépendent, directement ou non | Directement | Pourquoi il compte |
|-----|:---:|:---:|--------------------|
| `core-L0` | 73 | 10, et `core-LT2`, qui le nomme pour `serde_json` mais l'attend déjà par `core-LT1` | rien ne part sans lui |
| `core-L1` | 68 | 10 | types de base ; depuis la seconde passe, le temps rationnel, le code temporel, l'horloge murale, `AssetId` |
| `core-L3` | 67 | 5 | mémoire |
| `core-L4` | 66 | 10 | collections ; seul lot de sa vague |
| `core-L0b` | 61 | 9 | clés de cinq designs ; attend les sept validations ; depuis la seconde passe, `frame-L0` l'attend aussi (la clé `rustix`), sans changer de vague |
| `ecs-L1` | 58 | 7 | réflexion : précède `commandes-L1`, `reglages-L1` |
| `core-L5` | 55 | 8 | journal : précède l'ordonnanceur, `ecs-L3`, `frame-L0`, `reglages-L1`, `scene-L0` |
| `commandes-L1` | 46 | **22**, le plus grand nombre (seconde passe : `frame-L2` l'attend aussi, pour `TimeBase`, et `scene-L10` ; troisième passe : `reglages-L3`, pour `StorageBackend` ; DEC-223 : `commandes-L10`) | registre, frontière, historique, `BackgroundRunner`, et depuis DEC-136 les commandes de jeu (attendues aussi par `ecs-L5`, `frame-L3`, `frame-L9`, `core-LT7`) |
| `reglages-L1` | 41 | 15 | registre de réglages : attendu par la frame, l'ECS, l'ordonnanceur, les commandes |
| `ordonnanceur-L2` (troisième passe) | 39 | 4 | le noyau, la bande de fond et le « zéro fil » : `ecs-L5` l'attend ; `commandes-L8` aussi, par `commandes-L3` ; contre-relecture du 2026-11-19 : la mesure saturée du rapport entre niveaux (deux tests) |
| `ordonnanceur-L3` | 37 | 5 | graphe et nœuds exclusifs |
| `commandes-L2` | 32 | 14 | la macro des commandes ; depuis la seconde passe, `scene-L10` l'attend aussi |
| `frame-L3` | 28 | 5 | lot de service : précède `core-L6`, `core-L7b` (depuis 2026-11-26 ; plus `core-L7a`), `scene-L4` ; contre-relecture du 2026-11-19 : pause avant l'étape (f), crochet de fin d'exécution du lot de pas avec `World::abandon_step` (deux tests) ; depuis le 2026-11-27 (`frame.md` amendement 12) : `frame-L3` ne précède plus que `frame-L5` et `frame-L3b` ; c'est `frame-L3b` (après `commandes-L12` et `ecs-L8a`) qui précède `core-L6`, `core-L7b` et `scene-L4` |
| `core-L7b` (l'ancien `core-L7`, compte d'avant la coupe) | 17 | 9 | la façade, son reste, et l'exemple ; depuis la relecture, `frame-L9` l'attend aussi (tests de l'exemple) |
| `levee-base` (DEC-236) | à recalculer | 8 (`levee-alloc`, `levee-journal-collections-profiling`, `levee-settings`, `levee-command`, `levee-mcp-utcp`, `levee-tasks`, `levee-frame`, `core-L7a`) | les unités communes ; il ouvre la chaîne `levee-settings` → `levee-frame` → `frame-L3`, sur le chemin critique |
| `core-L7a` (DEC-237) | à recalculer | 2 (`core-L7b`, `core-LT6`) | rien ne l'attend sur le chemin critique : il est avancé pour ce qu'il montre (les réglages par MCP), pas pour ce qu'il débloque |
| `ecs-L8` | 8 | 4 | ouvre la chaîne du multijoueur (`ecs-L10`, puis `frame-L9`, `frame-L10`) |
| `ecs-L10` | 4 | 3 | tout le code de l'option `rollback` de l'ECS ; précède `frame-L9`, `ecs-L11`, `core-LT7` |
| `frame-L2` (seconde passe) | 30 | 3 | le conducteur ; depuis la seconde passe, `frame-L4` l'attend aussi (types du rythme des images) ; contre-relecture du 2026-11-19 : l'emplacement de `RunEndHook` (deux tests, aucune dépendance) |
| `scene-L10` (seconde passe) | 9 | 2 | la fusion des scènes ; précède `scene-L7` et `commandes-L6` (`t3dd merge-driver`) ; attend `commandes-L1` et `L2`, fusionnés bien avant |

**Comment ces comptes ont été faits.** Ils sont calculés par un script sur la colonne « Dépend de » du
§1, les sept passes de LT comptées chacune pour un lancement.

- **DEC-223 (2026-11-19)**, sur 74 lancements : `commandes-L10` dépend de `commandes-L1` seul ; il compte un dépendant de plus pour
  `commandes-L1` (direct) et pour chaque lot en amont de `commandes-L1` (`core-L0`, `L1`, `L3`, `L4`, `ecs-L1`), reportés ci-dessus ; les rangs ne
  changent pas. À recalculer par le script sur la colonne « Dépend de » à la prochaine mise à jour.
- **Contre-relecture du 2026-11-19** (`67ce740`, `40f6081`), sur 73 lancements : aucune dépendance
  ajoutée ni retirée, donc aucun compte ni rang ne change. Les contenus de `ordonnanceur-L1` et `L2`,
  `ecs-L4` et `L5`, `frame-L2` et `L3` sont complétés (§4.5, point 85).
- **Troisième passe (2026-11-18)**, sur 73 lancements : `commandes-L1` gagne un dépendant direct
  (`reglages-L3`) ; `core-L0b` comptait déjà `frame-L0` depuis la contre-relecture de la seconde passe ;
  `ordonnanceur-L2` entre dans la table. Les rangs ne changent pas.
- **Seconde passe (2026-11-18)**, sur 73 lancements, après sa relecture de conformité : `commandes-L1`
  gagne deux dépendants directs (`frame-L2`, pour `TimeBase`, et `scene-L10`) et `commandes-L2` un
  (`scene-L10`) ; les autres comptes ne changent pas, les rangs non plus.
- **Avant elle**, sur 72 lancements, après la relecture de conformité de DEC-136, puis une seconde fois
  après la deuxième relecture : seul `core-L7` avait alors changé, un dépendant direct de plus ;
  `commandes-L1` avait gagné deux dépendants directs (`frame-L9` et `core-LT7`, par les options du
  multijoueur).
- **Avant DEC-136**, les comptes étaient faits sur 67 lancements ; ils sont remplacés.

---

