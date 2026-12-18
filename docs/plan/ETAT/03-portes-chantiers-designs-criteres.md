# État du projet — Portes, chantiers, designs, critères
Index : [ETAT.md](../ETAT.md)

## Portes
## Portes


| Porte | État | Ouverte par |
|-------|------|-------------|
| Lancement de P0 | **franchie** le 2026-11-16 | le mainteneur |
| STOP-P0 | **franchie** le 2026-11-17 | le mainteneur, par sa réponse au questionnaire (DEC-091) |
| STOP-design P1 | **franchie** le 2026-11-19 : les huit designs portent `Statut : VALIDÉ` | le mainteneur, par questionnaire (DEC-225) |
| toutes les suivantes | fermées | — |

## Chantiers
## Chantiers


Légende : `—` pas commencé · `B` brouillon · `S` soumis · `V` validé · `●` fait.

| # | Chantier | Specs | Références Trillion3D | Designs | Validation designs | Code | Mesures | Rapport | Validation chantier |
|:---:|----------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| P0 | Squelette | B (1) | — | 1, SOUMIS (`workspace.md`, dont l'amendement 1 attend le mainteneur) | sans objet (DEC-013) | les 4 lots fusionnés dans `develop` | C-1 publié (`bench/resultats/P0/`) | déposé (`RAPPORT-P0.md`) | accord du mainteneur le 2026-11-17 (DEC-091) |
| P1 | Cœur | B (11 en entrée, dont 8 relues et corrigées pour P1 : étape 1 faite) | 2 | S (7/7 soumis le 2026-11-17, relus deux fois par la conformité et corrigés, amendés trois fois depuis ; `scene.md` repasse devant le mainteneur, DEC-219) | aucun validé | — | 13 bancs préparatoires mesurés | — | — |
| P2 | Couche GPU et présentation | B (4) ; relecture avant design lancée le 2026-11-27 | — | 2/4 (`gpu.md` validé le 2026-11-27, DEC-241 ; `presentation.md` **validé le 2026-11-29**, DEC-251, ses huit réponses à porter au corps par un amendement ; aucun code de ses crates avant la porte de P1) ; **ouverts pendant la fin de P1 sur décision du mainteneur (DEC-240, neuvième place)** : `gpu.md` d'abord, puis `presentation.md`, `render-graph.md`, `shaders-et-pipelines.md` | — | — (aucun code avant la validation de chaque design ; avant ou après la porte de P1 : à demander au mainteneur à la première porte STOP-design) | — | — | — |
| P3 | Renderer et niveaux de rendu | B (3) | 3 | — (0/4) | — | — | — | — | — |
| P3b | Premier éditeur | B (2), lecture à compléter | 2 | — (0/2) | — | — | — | — | — |
| P3c | Image complète | — (1 à écrire, plus l'étude `etude-rendu.md`) | 2 | — (0/4) | — | — | — | — | — |
| P3d | Personnages (DEC-159) | — (études d'entrée) | 2 | — (0/2) | — | — | — | — | — |
| P4 | Assets | B (2) | 2 | — (0/2) | — | — | — | — | — |
| P5 | Physique | B (1) | — | — (0/1) | — | — | — | — | — |
| P6 | Monde | B (1) | 1 | — (0/1) | — | — | — | — | — |
| P6c | Terrain et végétation (DEC-139) | — (1 à écrire) | 1 | — (0/2) | — | — | — | — | — |
| P6b | Animation, particules, audio, interface des jeux | B (2), plus 1 à écrire (particules) | 3 | — (0/3) | — | — | — | — | — |
| P6d | PNJ, navigation et foules (DEC-170) | — (étude d'entrée) | 4 | — (0/4) | — | — | — | — | — |
| P6e | Séquenceur et film (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |
| P7 | Code de jeu et application native | B (1) | 1 | — (0/3) | — | — | — | — | — |
| P8 | Éditeur complet et mode Play | B (1, partagée avec P3b) | 2 | — (0/2) | — | — | — | — | — |
| P8b | Export web | sans objet | 2 | — (0/2) | — | — | — | — | — |
| P9 | Réseau | B (1) | — | — (0/1) | — | — | — | — | — |
| P9b | Serveur de simulation et protocole | étude à écrire | — | — (0/1) | — | — | — | — | — |
| P9c | Production virtuelle et grappes synchronisées (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |
| P10 | Rendu avancé | B (4) | 3 | — (0/4) | — | — | — | — | — |
| P11 | Configurateurs, jumeaux numériques et revue (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |

Les 31 specs (les 27 d'origine, plus `ombres-ciel-et-image`, `particules`, `terrain-et-vegetation` et `jeu-livre`) sont au statut BROUILLON : rédigées par des agents lecteurs, passées au
contrôle automatique, **relues trois fois par des agents le 2026-11-16** (deux fois face
au source, une fois en conformité), jamais relues par un humain. Index : `docs/specs/000-etudes-generales/index-des-etudes.md`.

Les 9 études de Trillion3D (`docs/references/`) sont dans le même état. Elles donnent des
notions ; elles ne fixent aucun plafond (DEC-057) et leurs noms n'engagent pas le moteur
(DEC-060).

## Designs
## Designs


Soixante designs : les trente-sept d'avant, plus deux en P3d, quatre en P6d, trois en P6e, trois en P9c et trois en P11, plus `lumiere-indirecte.md` (P3c), `terrain.md` et `vegetation.md` (P6c), `particules.md` (P6b), `modeles-ia.md` (P8c), `serveurs.md` (P9b) `mecaniques-de-jeu.md` (P7) et `export-web-webgpu.md` (P8b, DEC-215).

| Design | Chantier | Statut | Crates qu'il débloque |
|--------|:---:|:---:|-----------------------|
| `workspace.md` | P0 | S (amendement 1) | `t3dd_profiling` (dispensée de la porte, DEC-013) |
| `core.md` | P1 | S | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` ; demandées par le design : `t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project` |
| `ordonnanceur.md` | P1 | S | `t3dd_topology`, `t3dd_tasks` |
| `ecs.md` | P1 | S | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| `scene.md` | P1 | S (repasse devant le mainteneur, DEC-219) | `t3dd_scene` |
| `frame.md` | P1 | S | `t3dd_frame` |
| `commandes.md` | P1 | S | `t3dd_command`, `t3dd_command_macros`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` ; demandée par le design : `t3dd_link` |
| `reglages.md` | P1 | S | `t3dd_settings` ; demandée par le design : `t3dd_settings_macros` (`reglages-L2`) |
| `gpu.md` | P2 | VALIDÉ le 2026-11-27 (DEC-241) | `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` |
| `render-graph.md` | P2 | — | `t3dd_render_graph` |
| `shaders-et-pipelines.md` | P2 | — | `t3dd_shader` |
| `presentation.md` | P2 | VALIDÉ le 2026-11-29 (DEC-251) | `t3dd_platform`, `t3dd_input`, `t3dd_present` |
| `renderer.md` | P3 | — | `t3dd_renderer`, `t3dd_geometry` |
| `eclairage.md` | P3 | — | `t3dd_material`, `t3dd_lighting` |
| `upscaling.md` | P3 | — | `t3dd_upscale` |
| `niveaux-de-rendu.md` | P3 | — | `t3dd_render_levels` |
| `interface-de-jeu.md` | P3b | — | `t3dd_ui` |
| `editeur.md` | P3b | — | `t3dd_editor` |
| `ombres.md` | P3c | — | `t3dd_shadows` |
| `lumiere-indirecte.md` | P3c | — | `t3dd_indirect` (DEC-138) |
| `ciel-et-atmosphere.md` | P3c | — | `t3dd_sky` |
| `image-finale.md` | P3c | — | `t3dd_final_image` |
| `peau-et-yeux.md` | P3d | — | `t3dd_skin` (DEC-159) |
| `cheveux-et-tissu.md` | P3d | — | `t3dd_hair` (DEC-159) |
| `assets.md` | P4 | — | `t3dd_asset`, `t3dd_import`, `t3dd_cook` |
| `io-et-streaming.md` | P4 | — | `t3dd_io`, `t3dd_streaming` |
| `physique.md` | P5 | — | `t3dd_physics` |
| `monde.md` | P6 | — | `t3dd_world` |
| `terrain.md` | P6c | — | `t3dd_terrain` (DEC-139) |
| `vegetation.md` | P6c | — | `t3dd_vegetation` (DEC-139) |
| `animation.md` | P6b | — | `t3dd_animation` |
| `audio.md` | P6b | — | `t3dd_audio` |
| `particules.md` | P6b | — | `t3dd_particles` (DEC-139) |
| `navigation.md` | P6d | — | `t3dd_nav` (DEC-170) |
| `foules-et-detail-ia.md` | P6d | — | `t3dd_crowd` (DEC-170) |
| `decision-et-perception.md` | P6d | — | `t3dd_ai` (DEC-170) |
| `pnj-langage.md` | P6d | — | `t3dd_npc_language` (DEC-170 ; code après P8c) |
| `sequenceur.md` | P6e | — | `t3dd_sequencer` (DEC-182) |
| `rendu-film.md` | P6e | — | `t3dd_film` (DEC-182) |
| `sorties-et-couleur.md` | P6e | — | `t3dd_film_output` (DEC-182) |
| `code-de-jeu.md` | P7 | — | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host` |
| `application-native.md` | P7 | — | `t3dd_bundle` |
| `mecaniques-de-jeu.md` | P7 | — | une crate par mécanique, à fixer par le design (DEC-205) |
| `editeur-complet.md` | P8 | — | `t3dd_editor_tools` |
| `mode-play.md` | P8 | — | `t3dd_editor_protocol`, `t3dd_player` |
| `export-web.md` | P8b | — | `t3dd_export_web` |
| `export-web-webgpu.md` | P8b | — | `t3dd_export_webgpu` |
| `modeles-ia.md` | P8c | — | à fixer par le design |
| `reseau.md` | P9 | — | `t3dd_net`, `t3dd_replication` |
| `serveurs.md` | P9b | — | à fixer par le design (serveur de simulation, protocole avec Trillion3D Server, DEC-137) |
| `grappes.md` | P9c | — | `t3dd_cluster` (DEC-182) |
| `suivi-et-temps.md` | P9c | — | `t3dd_tracking` (DEC-182) |
| `video-professionnelle.md` | P9c | — | `t3dd_video_io` (DEC-182) |
| `geometrie-virtualisee.md` | P10 | — | `t3dd_virtual_geometry` |
| `ombres-virtuelles.md` | P10 | — | `t3dd_virtual_shadows` |
| `illumination-globale.md` | P10 | — | `t3dd_gi` |
| `texturing-virtuel.md` | P10 | — | `t3dd_virtual_texture` |
| `configurateurs.md` | P11 | — | `t3dd_configurator` (DEC-182) |
| `jumeaux-numeriques.md` | P11 | — | `t3dd_twin` (DEC-182) |
| `revue-et-maquettes.md` | P11 | — | `t3dd_review` (DEC-182) |

Chaque crate a un chantier et un design : le contrôle de conformité refuse tout code
dans une crate dont le design n'est pas validé. Soixante-deux crates, toutes vides (`tools/crates.tsv`). Les designs en demandent vingt-six de plus, qui s'y ajouteront quand leur design sera rédigé ou validé : six demandées par les designs de P1 (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`, `t3dd_settings_macros` par `reglages-L2`) et vingt par les chantiers suivants (`t3dd_indirect`, `t3dd_particles`, `t3dd_terrain`, `t3dd_vegetation`, `t3dd_skin`, `t3dd_hair`, `t3dd_nav`, `t3dd_crowd`, `t3dd_ai`, `t3dd_npc_language`, `t3dd_sequencer`, `t3dd_film`, `t3dd_film_output`, `t3dd_export_webgpu`, `t3dd_cluster`, `t3dd_tracking`, `t3dd_video_io`, `t3dd_configurator`, `t3dd_twin`, `t3dd_review`).

## Critères
## Critères


Un seul critère a un relevé : C-1, sur le squelette vide de P0 (une ligne de base).

| Critère | Dernier relevé | Rapport |
|---------|----------------|---------|
| C-1 build incrémental | 0,110 s (seuil : 5 s), médiane de 5 essais sur le squelette, commit `25c918e` (`bench/resultats/P0/build-time-moteur-incremental.json`) ; bruit de 21 % entre séries identiques | `RAPPORT-P0.md` |
| C-2 zéro allocation par frame | non mesuré | — |
| C-3 zéro compilation de pipeline | non mesuré | — |
| C-4 scaling de l'ordonnanceur | non mesuré | — |
| C-5 scène immobile | non mesuré | — |
| C-6 régularité | non mesuré | — |
| C-7 latence | non mesuré | — |
| C-8 couverture de commande | non mesuré | — |
| C-9 couverture des réglages | non mesuré | — |
| C-10 avance sur l'app de référence (plancher : plus que lui ; cible : le double) | non mesuré | — |
| C-11 qualité d'image (mesuré en P3c, P6 et P10) | non mesuré | — |
| C-S1 1 M d'instances | non mesuré | — |
| C-S2 chargement du niveau | non mesuré | — |
