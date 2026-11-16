# État du projet

> À lire avant toute action. À mettre à jour à la fin de chaque étape, par un seul agent à
> la fois. Dernière mise à jour : 2026-11-16 (fin de la préparation, seconde passe).

## Où on en est

**La préparation est terminée. Aucun chantier n'a commencé.**

Prochaine action possible : **P0**, dès que le mainteneur le lance
(`docs/plan/P0-squelette.md`). Les designs de P1 ne démarrent qu'après la validation de
P0.

## Portes

| Porte | État | Ouverte par |
|-------|------|-------------|
| Lancement de P0 | **en attente du mainteneur** | — |
| STOP-P0 | fermée | rapport P0 à produire |
| STOP-design P1 | fermée | six designs à produire |
| toutes les suivantes | fermées | — |

## Chantiers

Légende : `—` pas commencé · `B` brouillon · `S` soumis · `V` validé · `●` fait.

| # | Chantier | Specs | Références Trillion3D | Designs | Validation designs | Code | Mesures | Rapport | Validation chantier |
|:---:|----------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| P0 | Squelette | B (1) | — | — | sans objet | squelette vide livré | — | — | — |
| P1 | Cœur | B (5) | 2 | — (0/6) | — | — | — | — | — |
| P2 | Couche GPU et présentation | B (4) | — | — (0/4) | — | — | — | — | — |
| P3 | Renderer et niveaux de rendu | B (3) | 3 | — (0/4) | — | — | — | — | — |
| P4 | Assets | B (2) | 2 | — (0/2) | — | — | — | — | — |
| P5 | Physique | B (1) | — | — (0/1) | — | — | — | — | — |
| P6 | Monde | B (1) | 1 | — (0/1) | — | — | — | — | — |
| P6b | Animation, audio, interface en jeu | B (3) | 2 | — (0/3) | — | — | — | — | — |
| P7 | Code de jeu et application native | B (1) | 1 | — (0/2) | — | — | — | — | — |
| P8 | Éditeur | B (1) | 2 | — (0/2) | — | — | — | — | — |
| P8b | Export web | sans objet | 1 | — (0/1) | — | — | — | — | — |
| P9 | Réseau | B (1) | — | — (0/1) | — | — | — | — | — |
| P10 | Rendu avancé | B (4) | 3 | — (0/4) | — | — | — | — | — |

Les 27 specs sont au statut BROUILLON : rédigées par des agents lecteurs, passées au
contrôle automatique, jamais relues par un humain. Index : `docs/specs/README.md`.

Les 9 études de Trillion3D (`docs/references/`) sont dans le même état : lues par des
agents, non relues. Elles donnent des notions ; elles ne fixent aucun plafond (DEC-057).

## Designs

Trente-deux designs à produire.

| Design | Chantier | Statut | Crates qu'il débloque |
|--------|:---:|:---:|-----------------------|
| `workspace.md` | P0 | — | `t3dd_profiling` (dispensée de la porte, DEC-013) |
| `core.md` | P1 | — | `t3dd_base`, `t3dd_alloc`, `t3dd_engine` |
| `ordonnanceur.md` | P1 | — | `t3dd_topology`, `t3dd_tasks` |
| `ecs.md` | P1 | — | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| `frame.md` | P1 | — | `t3dd_frame` |
| `commandes.md` | P1 | — | `t3dd_command`, `t3dd_command_macros`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` |
| `reglages.md` | P1 | — | `t3dd_settings` |
| `gpu.md` | P2 | — | `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` |
| `render-graph.md` | P2 | — | `t3dd_render_graph` |
| `shaders-et-pipelines.md` | P2 | — | `t3dd_shader` |
| `presentation.md` | P2 | — | `t3dd_platform`, `t3dd_input`, `t3dd_present` |
| `renderer.md` | P3 | — | `t3dd_renderer`, `t3dd_geometry` |
| `eclairage.md` | P3 | — | `t3dd_material`, `t3dd_lighting` |
| `upscaling.md` | P3 | — | `t3dd_upscale` |
| `niveaux-de-rendu.md` | P3 | — | `t3dd_render_levels` |
| `assets.md` | P4 | — | `t3dd_asset`, `t3dd_import`, `t3dd_cook` |
| `io-et-streaming.md` | P4 | — | `t3dd_io`, `t3dd_streaming` |
| `physique.md` | P5 | — | `t3dd_physics` |
| `monde.md` | P6 | — | `t3dd_world` |
| `animation.md` | P6b | — | `t3dd_animation` |
| `audio.md` | P6b | — | `t3dd_audio` |
| `interface-de-jeu.md` | P6b | — | `t3dd_ui` |
| `code-de-jeu.md` | P7 | — | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host` |
| `application-native.md` | P7 | — | `t3dd_bundle` |
| `editeur.md` | P8 | — | `t3dd_editor` |
| `mode-play.md` | P8 | — | `t3dd_editor_protocol`, `t3dd_player` |
| `export-web.md` | P8b | — | `t3dd_export_web` |
| `reseau.md` | P9 | — | `t3dd_net`, `t3dd_replication` |
| `geometrie-virtualisee.md` | P10 | — | `t3dd_virtual_geometry` |
| `ombres-virtuelles.md` | P10 | — | `t3dd_virtual_shadows` |
| `illumination-globale.md` | P10 | — | `t3dd_gi` |
| `texturing-virtuel.md` | P10 | — | `t3dd_virtual_texture` |

Chaque crate a un chantier et un design : le contrôle de conformité refuse tout code
dans une crate dont le design n'est pas validé.

## Critères

Aucun critère n'a encore été mesuré.

| Critère | Dernier relevé | Rapport |
|---------|----------------|---------|
| C-1 build incrémental | non mesuré | — |
| C-2 zéro allocation par frame | non mesuré | — |
| C-3 zéro compilation de pipeline | non mesuré | — |
| C-4 scaling de l'ordonnanceur | non mesuré | — |
| C-5 scène immobile | non mesuré | — |
| C-6 régularité | non mesuré | — |
| C-7 latence | non mesuré | — |
| C-8 couverture de commande | non mesuré | — |
| C-9 couverture des réglages | non mesuré | — |
| C-S1 1 M d'instances | non mesuré | — |
| C-S2 chargement du niveau | non mesuré | — |

## Vérifications de la préparation

Relevées le 2026-11-16 sur la machine de référence.

| Vérification | Résultat |
|--------------|----------|
| `cargo check --workspace --all-targets` | passe (56 crates vides) |
| `cargo fmt --all --check` | passe |
| `cargo clippy --workspace --all-targets`, avertissements refusés | passe |
| `tools/check-conformite.sh` | 0 erreur ; sept contrôles, dont les noms d'Unreal et le code propre |
| Contrôle des licences (`cargo deny`) | **non exécuté** : l'outil n'est pas installé sur la machine ; aucune dépendance externe n'est encore utilisée |
| CI | **jamais exécutée** : GitHub Actions est retenu (DEC-043), le dépôt distant n'existe pas encore |
| Git | premier commit fait ; dépôt privé `Trillion3D-Desktop` sur GitHub (DEC-043, DEC-044) |

## En attente du mainteneur

- Lancer P0.
- Dans Trillion3D : terminer la correction de ce qu'il tient d'Unreal, puis le signaler
  pour que les études de rendu soient relues (T3D-11).
- Renommer le dossier local en `Trillion3D-Desktop`, s'il le souhaite.
- Plus tard : la question O-3, à trancher en arrivant à P6b.

## Journal

| Date | Événement |
|------|-----------|
| 2026-11-16 | Préparation : règles, gabarits, plan, briefs de chantier, rôles d'agents, squelette Cargo, CI, contrôle de conformité. |
| 2026-11-16 | 24 specs de lecture d'Unreal 5.8 rédigées (P0 à P10) ; seconde passe sur les 8 specs de P1 et P2. |
| 2026-11-16 | Décisions du mainteneur : machine de référence (DEC-001), règle n°3 « tout pilotable » (DEC-005), tout en Rust (DEC-010). |
| 2026-11-16 | Décisions du mainteneur : Unreal base d'étude seulement, lisible par tout agent (DEC-017) ; aucun nom d'Unreal dans le moteur (DEC-018), avec contrôle automatique ; la couche GPU renommée `gpu` (DEC-027). |
| 2026-11-16 | Décisions du mainteneur : chantier P6b animation, audio, interface en jeu (DEC-022 à DEC-025) ; trois specs rédigées. Deux langages de shader (DEC-026). |
| 2026-11-16 | Décisions du mainteneur : Trillion3D base à nous (DEC-019, DEC-028), six études rédigées ; export natif et export web (DEC-020, DEC-021), chantier P8b. |
| 2026-11-16 | Décision du mainteneur : règle n°4 « tout est réglable » (DEC-029) ; critère C-9 ; designs `reglages.md` et `niveaux-de-rendu.md`. |
| 2026-11-16 | Décision du mainteneur : Unreal reste une référence, pas un projet à copier, y compris à travers Trillion3D (DEC-037) ; les études de rendu sont à relire avant P3 et P10. |
| 2026-11-16 | Décisions du mainteneur : éditeur bâti sur notre système d'interface, egui retiré (DEC-040) ; la vue 3D ne perd rien dans l'éditeur (DEC-039) ; logique de jeu compilée en WebAssembly pour le web (DEC-041) ; licence de Trillion3D non bloquante (DEC-038) ; « cook » gardé (DEC-035). |
| 2026-11-16 | Questionnaires : toutes les questions ouvertes sont tranchées sauf O-3 (DEC-043 à DEC-056). Agents architecte, implémenteur et conformité sur le modèle le plus capable. |
| 2026-11-16 | Décisions du mainteneur : du Rust propre, aucun `unsafe` hors crates-frontière autorisées (DEC-042), avec contrôle automatique ; Trillion3D sert au web et donne des notions, le natif vise plus haut et ne se bride qu'à l'export (DEC-057). Trois études de plus : particules, terrain et végétation, séquenceur et navigation. |
| 2026-11-16 | Le moteur s'appelle Trillion3D Desktop, préfixe `t3dd_` (DEC-058). Documentation de développement en français et provisoire ; documentation d'utilisation en anglais, dans `docs/manual/` (DEC-059). Choix de préparation confirmés en bloc. Premier commit et dépôt privé. La préparation s'arrête ici, à la demande du mainteneur. |
