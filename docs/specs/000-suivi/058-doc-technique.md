# Documentation technique (DEC-309)

> Dressé le 2026-12-08 sur `develop` (`a5229582f`), par l'agent de la documentation. Rien n'est
> supprimé : ni spec, ni étude, ni design, ni plan. Ce document tient trois choses : la liste
> des sujets (finis ou non), l'arborescence de la documentation, les écarts trouvés entre un
> design et le code.

## 1. Comment on juge « fini »

Un sujet est **fini** si tout son code est fusionné dans `develop` et si aucun lot ni aucun
amendement en brouillon ne le touche encore (consigne de DEC-309).

Preuves employées, et leurs limites :

- la table des lots de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` (§1.1 à §1.7) et de `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-lots.md` ;
- la présence des fichiers dans la crate (le code fusionné, seul juge) ;
- `git log --merges develop` : les sujets des fusions ne portent pas toujours l'identifiant du
  lot, donc l'absence d'une fusion nommée ne prouve rien seule. J'ai tenu un lot pour ouvert
  quand la table le décrit comme non fait **et** que le code qu'il promet manque (`bench/`
  absent, fichier absent) ;
- `docs/specs/000-suivi/032-etat.md`, section « Maintenant » : les lots « fusionnés » et « en cours ».

**Choix que je signale au mainteneur.** Les lots de bancs (`core-L9`, `ecs-L9`, `reglages-L7`,
`ordonnanceur-L6`, `commandes-L9`…) mesurent un sujet, ils ne sont pas le sujet. Un sujet dont
tout le code livré est fusionné, et dont seuls les bancs restent à écrire ou à jouer, est noté
**« fini pour le code, bancs ouverts »**. Je documente ces sujets-là (ils sont marqués), mais
rien n'est supprimé avant que le mainteneur ait validé la première documentation. Si le
mainteneur veut une règle plus stricte (« aucun banc ouvert »), aucun sujet n'est fini
aujourd'hui, et la documentation écrite ici reste valable.

## 2. Les sujets

Légende : S = spec (`docs/specs/`), E = étude (`docs/references/`), D = design (`docs/design/`).

### 2.1 Sujets finis (pour le code)

| Sujet | Documents de travail | Crates | Verdict |
|-------|----------------------|--------|---------|
| Types de base : identifiants stables, handles, temps, erreurs, noms de module | S `core.md`, `core-modele-objet.md` ; D `core.md` §3.1 à §3.4 (lot `core-L1`) | `t3dd_base` | **fini pour le code, bancs ouverts.** `core-L1` fusionné (fusion « P1: merge lot/P1-core-L1 »). Seul `core-L9` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:132`) touche encore le sujet, par des bancs. |
| Maths | S `core.md` ; D `core.md` §3.11 (lot `core-L2`) | `t3dd_math` | **fini pour le code, bancs ouverts.** `core-L2` fusionné ; son banc (`bench/maths-enveloppe`) est dans `core-L9` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:117` et `:132`) ; `bench/maths-enveloppe` n'existe pas. |
| Mémoire : allocateur, arènes, tampons d'image, bassins, budgets, pression | S `core-memoire-conteneurs.md` ; D `core.md` §3.3 (lot `core-L3`) | `t3dd_alloc` | **fini pour le code, bancs ouverts.** `core-L3` fusionné ; `bench/pool` et `bench/alloc-frame` sont à `core-L9` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:118` et `:132`). Déjà une page du manuel (`allocator.md`). |
| Conteneurs : tables, noms internés, files, SPSC, vecteurs en ligne, ensembles de bits, segments | S `core-memoire-conteneurs.md` ; D `core.md` §3.4 (lot `core-L4`) | `t3dd_collections` | **fini pour le code, bancs ouverts.** `core-L4` fusionné ; banc à `core-L9`. |
| Journal | S `core.md` ; D `core.md` §3.5 (lot `core-L5`) | `t3dd_journal` | **fini pour le code, bancs ouverts.** `core-L5` fusionné (amendements 2 et 3 compris) ; `bench/journal` à `core-L9`. |
| Profilage | D `core.md` (lot `profilage-traces`) | `t3dd_profiling` | fini pour le code : page du manuel `profiling.md` déjà écrite ; aucun lot ouvert trouvé, mais je ne sais pas si un banc le touche encore. |
| Outils de l'atelier (temps de build, graphe des crates, `tools/check.sh`) | D `workspace.md` | `xtask/`, `tools/`, `bench/temps-de-build` | page du manuel `workspace-tools.md` déjà écrite ; `workspace.md` a reçu l'amendement 35 le 2026-12-08 : **je ne sais pas** s'il reste un lot, voir §2.2. |

### 2.2 Sujets pas finis

| Sujet | Documents de travail | Crates | Pourquoi |
|-------|----------------------|--------|----------|
| Hôte des modules et façade du moteur | D `core.md` §3.6 à §3.9 (lots `core-L6`, `core-L6b`, `core-L7a`, `core-L7b`) | `t3dd_module`, `t3dd_engine` | `core-L7b` : `docs/specs/000-suivi/032-etat.md:17-18` (« En cours »), puis codé et en relecture (`ETAT.md:27`) ; `core-L6b` (drapeau de la porte des commandes) à `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:122`. Une page du manuel existe (`modules.md`), à relire quand le lot est fini. |
| Projet (`project.*`, génération du jeu, VCS) | D `core.md` §3.10 (lot `core-L8`) | `t3dd_project` | `core-L8` : fusions de correction vues, mais `core-LT6` et `core-LT7` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:138-145`) restent ; je ne sais pas si tout est fusionné. |
| Commandes, MCP, UTCP, terminal (`t3dd`) | S `pilotage-et-automatisation.md` ; E `trillion3d-actions-et-mcp.md` ; D `commandes.md` | `t3dd_command`, `t3dd_command_macros`, `t3dd_mcp`, `t3dd_utcp`, `t3dd_link`, `t3dd_cli` | `commandes-L6` à `L9`, `L13` à `L15`, `L10b`, `L4f` et `commandes-plan-de-confirmation` ouverts : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:156-175`. `t3dd_cli` ne tient qu'un `lib.rs`. |
| Réglages | S `core.md` ; E `etude-p1-commandes-reglages-scene.md` ; D `reglages.md` | `t3dd_settings`, `t3dd_settings_macros` | `reglages-L6` (intégration sur l'exemple) et `reglages-L7` (banc) ouverts : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:269-270`. Page du manuel `settings.md` déjà écrite. |
| Ordonnanceur et tâches | S `core-taches-threads.md` ; D `ordonnanceur.md` | `t3dd_tasks`, `t3dd_topology` | `ordonnanceur-L6` (banc) ouvert, `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:189` ; `ordonnanceur.md` amendement 43 : points 5, 6, C1, C3 à trancher après mesure, `docs/specs/000-suivi/032-etat.md:44`. Page du manuel `scheduler.md`. |
| Monde et entités (ECS) | S `core-modele-objet.md`, `monde.md` ; D `ecs.md` | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | `ecs-L9` à `ecs-L12`, `ecs-premiere-lecture`, `ecs-journal-sorties`, `ecs-L7c` : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:205-216` ; branches `lot/ecs-L8` et `lot/ecs-premiere-lecture` non fusionnées (`git branch --no-merged develop`). |
| Boucle de frame | S `core-boucle-de-frame.md` ; D `frame.md` | `t3dd_frame` | `frame-L5b`, `L6b`, `L7` à `L11` : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:244-255`. Page du manuel `frame.md`. |
| Scènes | S `monde.md` ; D `scene.md` | `t3dd_scene` | `scene-L4` à `L10` (projection, édition, enregistrement, commandes, bancs, fusion) : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md:298-304`. Le code existe (`crates/t3dd_scene/src/`) mais la table n'est pas close. |
| GPU | S `rhi.md`, `render-graph.md` ; D `gpu.md` | `t3dd_gpu`, `t3dd_gpu_module`, `t3dd_gpu_metal`, `t3dd_metal_bridge` (Vulkan : `crates/t3dd_gpu_vulkan/src/lib.rs` seul ; D3D12 : je ne sais pas) | lots `metal-L2`, `gpu-L4b`, `gpu-L4-images`, `metal-pont-image-cible` (branche non fusionnée), `bench/gpu-encodage-copies` (non fusionnée) : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-lots.md:102-119`. Pages du manuel `gpu-readback.md`, `gpu-tapes.md`, `gpu-surfaces.md`. |
| Présentation, entrées, fenêtres, latence | S `presentation-et-latence.md` ; D `presentation.md` | `t3dd_present`, `t3dd_input`, `t3dd_controls`, `t3dd_platform` | `presentation-L3` à `L5`, `entrees-L2` à `L4`, `fenetre-L2`, `exemple-L2`, `exemple-L3`, `bancs-L1` à `L3` « pas lancé » : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-lots.md:114-137`. Page du manuel `input.md`. |
| Éditeur | S `editeur.md` ; E `trillion3d-interface.md` ; D `editeur.md`, `editeur-reglages.md` | `t3dd_editor`, `t3dd_editor_protocol`, `t3dd_editor_tools`, `t3dd_ui` | E2 `editeur-entree` en relecture (`docs/specs/000-suivi/032-etat.md:19`) ; `editeur-reglages.md` est un BROUILLON à valider (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/001-editeur-reglages-sommaire-et-validation.md:6`). |
| Interface de jeu | S `interface-en-jeu.md` ; D `interface-de-jeu.md` | `t3dd_ui` | `crates/t3dd_ui/src/lib.rs` ne fait que 5 lignes ; je ne trouve aucun lot lancé. |
| Mires et calibreur | D `mires.md` | `t3dd_controls` | amendement 1 en brouillon, « rien ne part avant son accord » : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-lots.md:59-61`. |

Les autres designs, sujets et crates (rendu, ombres, illumination, physique, audio, réseau,
animation, assets, scripts…) n'ont pas de design ; rien n'est fini.

## 3. L'arborescence de la documentation

```
docs/help/
  README.md                 les règles d'un dossier de langue ; la place des autres langues
  en/                       l'anglais, la référence (écrit d'abord)
    README.md               l'index, par section
    tools/                  profiling.md, workspace-tools.md
    engine-core/            foundation-types.md*, math.md*, journal.md*, reflection.md, modules.md
    memory/                 allocator.md, arenas-and-pools.md*, collections.md*
    scheduler/              scheduler.md
    frame/                  frame.md
    world/                  systems.md, placement.md, world-commands.md, queries.md,
                            deferred-changes.md, scene-loading.md
    commands-and-automation/ commands.md, link.md, mcp.md, session-scripts.md, settings-host.md
    settings/               settings.md
    gpu-and-display/        gpu.md, gpu-readback.md, gpu-tapes.md, gpu-surfaces.md, input.md,
                            window.md, present.md
    rendering/              render-graph.md, geometry.md
    editor/                 editor.md
  <code de langue>/         réservé : fr/, de/, ja/… mêmes sections et mêmes noms de fichiers
```

`*` : page écrite pour DEC-309 (les autres sont les pages de l'ancien `docs/manual/`, déplacées
avec `git mv`, leurs liens relatifs corrigés).

Sections annoncées dans l'index, sans page : démarrer, scènes et projet, le reste du rendu,
physique, son, réseau. Elles viendront quand le travail sera fini.

Ce qui lisait `docs/manual/` et a été suivi :

| Lecteur | Ce qui a changé |
|---------|-----------------|
| `crates/t3dd_mcp/tests/surface.rs:4453` | `include_str!` vers la page `mcp.md` à son nouveau chemin |
| `crates/t3dd_settings/tests/commands_schema.rs:659` | le chemin de `settings.md`, dont l'essai `manual_matches_schema` relit le bloc généré |
| `crates/t3dd_settings/src/commands/catalog.rs:845` | commentaire : le chemin de `settings.md` |
| `tools/conformity/src/sections/vocabulary.rs:34` | `MANUAL` vaut `docs/help` : toutes les langues sont lues par le contrôle du vocabulaire (aucun nom du moteur étudié) |
| `tools/conformity/tests/corpus/6-vocabulary.case:172` | le cas d'essai « racine dans la documentation d'utilisation » écrit `docs/help/en/a.md` |
| `tools/conformity/src/lib.rs:134` | commentaire |
| `bench/README.md`, `bench/shared/README.md`, `bench/temps-de-build/README.md` | renvois à `workspace-tools.md` |
| `AGENTS.md`, `README.md`, `docs/README.md`, `.claude/agents/implementeur.md`, `docs/regles/01…`, `docs/regles/07…` | `docs/manual/` devient `docs/help/` |

Les renvois des designs, du plan et de l'état à une page **déjà déplacée** ont été suivis. Restent
tels quels, parce qu'ils nomment une page qui n'existe pas encore (ils ne sont donc pas cassés) :
`docs/manual/rewind.md`, `presentation.md`, `gamepads.md`, `render.md`, `scene-format.md`,
`shader.md`, `test-scenes.md` (designs et plan des lots).

À la fusion de `develop` du 2026-12-15, les pages que `develop` avait ajoutées sous `docs/manual/`
(`commands.md`, `geometry.md`, `gpu.md`, `placement.md`, `present.md`, `render-graph.md`,
`scene-loading.md`, `session-scripts.md`, `window.md`, `world-commands.md`) sont passées à leur
section, inscrites dans l'index, et les renvois des designs, du plan et des exemples les suivent.
Quand ces pages s'écriront, elles iront dans `docs/help/en/<section>/`.

Vérifié : `tools/check.sh conformity` passe ; l'essai de la crate `conformity-check` passe. Non
lancés (consigne : pas de build complet) : `tools/check.sh doc`, l'essai `manual_matches_schema`
(il demande l'option `author-files`), l'essai `the_manual_table_matches_the_declarations`.

## 4. Les pages écrites (étape 3)

| Page | Sujet | Écrite d'après |
|------|-------|----------------|
| `docs/help/en/engine-core/foundation-types.md` | types de base | `crates/t3dd_base/src/*` |
| `docs/help/en/engine-core/math.md` | maths | `crates/t3dd_math/src/*` |
| `docs/help/en/engine-core/journal.md` | journal | `crates/t3dd_journal/src/*`, `crates/t3dd_engine/src/{settings/foundation.rs, engine_commands/mod.rs}` |
| `docs/help/en/memory/arenas-and-pools.md` | arènes, tampons, bassins, étiquettes, pression | `crates/t3dd_alloc/src/*`, `crates/t3dd_engine/src/settings/memory.rs`, `engine_commands/mod.rs` |
| `docs/help/en/memory/collections.md` | conteneurs, noms internés | `crates/t3dd_collections/src/*`, mêmes fichiers du moteur |

Corrigé au passage : `memory/allocator.md` disait que la commande `memory.info` n'était pas servie ;
elle l'est (`crates/t3dd_engine/src/engine_commands/mod.rs:620`).

## 5. Écarts entre le design (`core.md`) et le code

Rien de ce qui suit n'est écrit dans la documentation comme existant.

| Le design dit | Le code |
|---------------|---------|
| `core.md:85` (EX-8) : `memory.arena.list` et `memory.pool.list` | aucune commande de ce nom. `PoolStats` (`crates/t3dd_alloc/src/pool/mod.rs`) cite `memory.pool.list` dans un commentaire ; seules `memory.status`, `memory.info`, `memory.tag.list`, `memory.pressure.get` sont déclarées |
| `core.md:1153`, `:2315` : `memory.trim` (commande, portée) | pas de commande ; `request_trim` n'est qu'une fonction Rust (`crates/t3dd_alloc/src/trim.rs:91`), appelée par la pression |
| `core.md:2915` : l'événement `memory.trimmed` | je n'ai trouvé aucun sujet d'événement de ce nom |
| `core.md:86` : l'événement `memory.pressure.changed` | je n'ai trouvé aucun sujet de ce nom ; `memory.pressure.get` existe |
| `memory.pressure.simulate` (design) | `simulate_pressure` n'est qu'une fonction Rust (`crates/t3dd_alloc/src/pressure.rs:113`), pas une commande |
| `journal.cleared`, `journal.max_writer_threads`, `journal.idle_drain_interval_ms` (cités par `core.md`) | aucun réglage ni événement de ce nom dans `crates/t3dd_engine/src/settings/foundation.rs` ; je ne sais pas s'ils ont été retirés par un amendement |
| `journal.level.task`, `journal.record` | `journal.level.<canal>` existe pour chaque canal déclaré ; je n'ai pas cherché si un canal `task` est déclaré |

Ces écarts sont ceux que je n'ai pas pu rapprocher d'un amendement. Un amendement postérieur a
pu les retirer : le mainteneur ou l'architecte tranche. Rien n'est supprimé.

## 6. Ce qui reste à faire

- Les sujets « pas finis » (§2.2) : écrire leur page quand leurs lots seront fusionnés. Pour
  ceux qui ont déjà une page (`settings`, `scheduler`, `frame`, `modules`, `input`, `gpu-*`,
  `editor`), la relire alors contre le code final.
- Les pages déplacées de l'ancien manuel n'ont pas été relues ici contre le code (seule
  `allocator.md` l'a été, sur un point).
- Le contrôle automatique « un design `VALIDÉ` pour coder dans une crate » : DEC-309 demande de
  lui faire accepter « documentation faite » à la place d'un design supprimé. Je n'y ai pas
  touché (`tools/conformity/`, section 5).
- `docs/regles/` et `AGENTS.md` : la mention de `docs/manual/` est suivie, la règle « où est quoi »
  attend la décision du mainteneur sur la suppression des specs.
- Les pages de `tools/` (`workspace-tools.md`, 1 749 lignes) sont très longues : à couper en
  plusieurs pages à la relecture.
- Les autres langues : `docs/help/<code>/` à remplir après validation de l'anglais.
- Pas de suppression avant la validation du mainteneur (DEC-309).
