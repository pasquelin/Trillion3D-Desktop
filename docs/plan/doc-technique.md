# Documentation technique (DEC-309)

> Dressé le 2026-12-08 sur `develop` (`a5229582f`), par l'agent de la documentation. Rien n'est
> supprimé : ni spec, ni étude, ni design, ni plan. Ce document tient trois choses : la liste
> des sujets (finis ou non), l'arborescence de la documentation, les écarts trouvés entre un
> design et le code.

## 1. Comment on juge « fini »

Un sujet est **fini** si tout son code est fusionné dans `develop` et si aucun lot ni aucun
amendement en brouillon ne le touche encore (consigne de DEC-309).

Preuves employées, et leurs limites :

- la table des lots de `docs/plan/P1-lots.md` (§1.1 à §1.7) et de `docs/plan/P2-lots.md` ;
- la présence des fichiers dans la crate (le code fusionné, seul juge) ;
- `git log --merges develop` : les sujets des fusions ne portent pas toujours l'identifiant du
  lot, donc l'absence d'une fusion nommée ne prouve rien seule. J'ai tenu un lot pour ouvert
  quand la table le décrit comme non fait **et** que le code qu'il promet manque (`bench/`
  absent, fichier absent) ;
- `docs/plan/ETAT.md`, section « Maintenant » : les lots « fusionnés » et « en cours ».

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
| Types de base : identifiants stables, handles, temps, erreurs, noms de module | S `core.md`, `core-modele-objet.md` ; D `core.md` §3.1 à §3.4 (lot `core-L1`) | `t3dd_base` | **fini pour le code, bancs ouverts.** `core-L1` fusionné (fusion « P1: merge lot/P1-core-L1 »). Seul `core-L9` (`docs/plan/P1-lots.md:132`) touche encore le sujet, par des bancs. |
| Maths | S `core.md` ; D `core.md` §3.11 (lot `core-L2`) | `t3dd_math` | **fini pour le code, bancs ouverts.** `core-L2` fusionné ; son banc (`bench/maths-enveloppe`) est dans `core-L9` (`docs/plan/P1-lots.md:117` et `:132`) ; `bench/maths-enveloppe` n'existe pas. |
| Mémoire : allocateur, arènes, tampons d'image, bassins, budgets, pression | S `core-memoire-conteneurs.md` ; D `core.md` §3.3 (lot `core-L3`) | `t3dd_alloc` | **fini pour le code, bancs ouverts.** `core-L3` fusionné ; `bench/pool` et `bench/alloc-frame` sont à `core-L9` (`docs/plan/P1-lots.md:118` et `:132`). Déjà une page du manuel (`allocator.md`). |
| Conteneurs : tables, noms internés, files, SPSC, vecteurs en ligne, ensembles de bits, segments | S `core-memoire-conteneurs.md` ; D `core.md` §3.4 (lot `core-L4`) | `t3dd_collections` | **fini pour le code, bancs ouverts.** `core-L4` fusionné ; banc à `core-L9`. |
| Journal | S `core.md` ; D `core.md` §3.5 (lot `core-L5`) | `t3dd_journal` | **fini pour le code, bancs ouverts.** `core-L5` fusionné (amendements 2 et 3 compris) ; `bench/journal` à `core-L9`. |
| Profilage | D `core.md` (lot `profilage-traces`) | `t3dd_profiling` | fini pour le code : page du manuel `profiling.md` déjà écrite ; aucun lot ouvert trouvé, mais je ne sais pas si un banc le touche encore. |
| Outils de l'atelier (temps de build, graphe des crates, `tools/check.sh`) | D `workspace.md` | `xtask/`, `tools/`, `bench/temps-de-build` | page du manuel `workspace-tools.md` déjà écrite ; `workspace.md` a reçu l'amendement 35 le 2026-12-08 : **je ne sais pas** s'il reste un lot, voir §2.2. |

### 2.2 Sujets pas finis

| Sujet | Documents de travail | Crates | Pourquoi |
|-------|----------------------|--------|----------|
| Hôte des modules et façade du moteur | D `core.md` §3.6 à §3.9 (lots `core-L6`, `core-L6b`, `core-L7a`, `core-L7b`) | `t3dd_module`, `t3dd_engine` | `core-L7b` : `docs/plan/ETAT.md:17-18` (« En cours »), puis codé et en relecture (`ETAT.md:27`) ; `core-L6b` (drapeau de la porte des commandes) à `docs/plan/P1-lots.md:122`. Une page du manuel existe (`modules.md`), à relire quand le lot est fini. |
| Projet (`project.*`, génération du jeu, VCS) | D `core.md` §3.10 (lot `core-L8`) | `t3dd_project` | `core-L8` : fusions de correction vues, mais `core-LT6` et `core-LT7` (`docs/plan/P1-lots.md:138-145`) restent ; je ne sais pas si tout est fusionné. |
| Commandes, MCP, UTCP, terminal (`t3dd`) | S `pilotage-et-automatisation.md` ; E `trillion3d-actions-et-mcp.md` ; D `commandes.md` | `t3dd_command`, `t3dd_command_macros`, `t3dd_mcp`, `t3dd_utcp`, `t3dd_link`, `t3dd_cli` | `commandes-L6` à `L9`, `L13` à `L15`, `L10b`, `L4f` et `commandes-plan-de-confirmation` ouverts : `docs/plan/P1-lots.md:156-175`. `t3dd_cli` ne tient qu'un `lib.rs`. |
| Réglages | S `core.md` ; E `etude-p1-commandes-reglages-scene.md` ; D `reglages.md` | `t3dd_settings`, `t3dd_settings_macros` | `reglages-L6` (intégration sur l'exemple) et `reglages-L7` (banc) ouverts : `docs/plan/P1-lots.md:269-270`. Page du manuel `settings.md` déjà écrite. |
| Ordonnanceur et tâches | S `core-taches-threads.md` ; D `ordonnanceur.md` | `t3dd_tasks`, `t3dd_topology` | `ordonnanceur-L6` (banc) ouvert, `docs/plan/P1-lots.md:189` ; `ordonnanceur.md` amendement 43 : points 5, 6, C1, C3 à trancher après mesure, `docs/plan/ETAT.md:44`. Page du manuel `scheduler.md`. |
| Monde et entités (ECS) | S `core-modele-objet.md`, `monde.md` ; D `ecs.md` | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` | `ecs-L9` à `ecs-L12`, `ecs-premiere-lecture`, `ecs-journal-sorties`, `ecs-L7c` : `docs/plan/P1-lots.md:205-216` ; branches `lot/ecs-L8` et `lot/ecs-premiere-lecture` non fusionnées (`git branch --no-merged develop`). |
| Boucle de frame | S `core-boucle-de-frame.md` ; D `frame.md` | `t3dd_frame` | `frame-L5b`, `L6b`, `L7` à `L11` : `docs/plan/P1-lots.md:244-255`. Page du manuel `frame.md`. |
| Scènes | S `monde.md` ; D `scene.md` | `t3dd_scene` | `scene-L4` à `L10` (projection, édition, enregistrement, commandes, bancs, fusion) : `docs/plan/P1-lots.md:298-304`. Le code existe (`crates/t3dd_scene/src/`) mais la table n'est pas close. |
| GPU | S `rhi.md`, `render-graph.md` ; D `gpu.md` | `t3dd_gpu`, `t3dd_gpu_module`, `t3dd_gpu_metal`, `t3dd_metal_bridge` (Vulkan : `crates/t3dd_gpu_vulkan/src/lib.rs` seul ; D3D12 : je ne sais pas) | lots `metal-L2`, `gpu-L4b`, `gpu-L4-images`, `metal-pont-image-cible` (branche non fusionnée), `bench/gpu-encodage-copies` (non fusionnée) : `docs/plan/P2-lots.md:102-119`. Pages du manuel `gpu-readback.md`, `gpu-tapes.md`, `gpu-surfaces.md`. |
| Présentation, entrées, fenêtres, latence | S `presentation-et-latence.md` ; D `presentation.md` | `t3dd_present`, `t3dd_input`, `t3dd_controls`, `t3dd_platform` | `presentation-L3` à `L5`, `entrees-L2` à `L4`, `fenetre-L2`, `exemple-L2`, `exemple-L3`, `bancs-L1` à `L3` « pas lancé » : `docs/plan/P2-lots.md:114-137`. Page du manuel `input.md`. |
| Éditeur | S `editeur.md` ; E `trillion3d-interface.md` ; D `editeur.md`, `editeur-reglages.md` | `t3dd_editor`, `t3dd_editor_protocol`, `t3dd_editor_tools`, `t3dd_ui` | E2 `editeur-entree` en relecture (`docs/plan/ETAT.md:19`) ; `editeur-reglages.md` est un BROUILLON à valider (`docs/design/editeur-reglages.md:6`). |
| Interface de jeu | S `interface-en-jeu.md` ; D `interface-de-jeu.md` | `t3dd_ui` | `crates/t3dd_ui/src/lib.rs` ne fait que 5 lignes ; je ne trouve aucun lot lancé. |
| Mires et calibreur | D `mires.md` | `t3dd_controls` | amendement 1 en brouillon, « rien ne part avant son accord » : `docs/plan/P2-lots.md:59-61`. |

Les autres designs, sujets et crates (rendu, ombres, illumination, physique, audio, réseau,
animation, assets, scripts…) n'ont pas de design ; rien n'est fini.

## 3. L'arborescence de la documentation

Voir `docs/help/README.md` et `docs/help/en/README.md`. Les pages de `docs/manual/` ont été
déplacées avec `git mv` dans `docs/help/en/` ; les autres langues auront chacune
`docs/help/<code de langue>/` (la place est réservée par `docs/help/README.md`).

(La suite de ce document est complétée par les étapes 2 et 3.)
