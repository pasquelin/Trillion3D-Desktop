# Ombres détaillées — 10. Stack, 12. Tests et bancs, 13. Écarts et questions, 14. Lots (partie 5/5)
Index : [Sommaire et validation](006-ombres-detaillees-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance tierce de plus** dans le moteur livré. Les shaders sont en Slang, compilés par la
chaîne de `013`. Les tris et sommes préfixes viennent des noyaux de `P2/010` (`333`).

| Besoin du moteur (et le chantier où il arrive) | Candidate A : écrire le nôtre | Candidate B : bibliothèque | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------------|----------------------------|-----------------------------------------------|
| débruitage de l'ombre (P10) | refusé : DEC-303 (4), un seul cadre | mode `shadows` de `t3dd_denoise` (`022`, même dépôt) : retenu | rien : `022` le porte (R-OM-9) |
| étalons du débruitage | — | débruiteur d'ombre de FidelityFX (MIT, SDK 1.1.4, obsolète depuis le SDK 2.0.0) ; FSR Ray Regeneration (AMD ; licence à lire) ; débruiteur du système (`022` §3.33) | étalons de banc seulement, hors du moteur livré |
| débruiteur d'ombre de référence | — | SIGMA (licence NVIDIA RTX SDKs) : refusé (`003` §2.6) | étalon local, hors du dépôt |
| bruit bleu | texture de `024` (CC0) | — | rien |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| FidelityFX Denoiser (dans `bench/` seulement) | celle du SDK lu au lot L13 | shaders d'ombre seulement | MIT | aucune (shaders) | admise comme étalon de banc ; jamais dans le moteur livré |
| bruit bleu de Christoph Peters | celui de `024` | — | CC0 | — | admise (déjà admise par `024`) |

### Frontières non Rust

Aucune. Les capacités de la carte (atomiques, éparse, mémoire de tuile, rayons) passent par la couche
`gpu` de `P2/010` et ses crates-frontière existantes. Ce design ne demande aucun `unsafe`.

## 12. Plan de tests et de mesures

### 12.1 Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| **C-5** scène immobile | passes d'ombre enregistrées et temps de carte et de processeur des modules, scène, caméra et lumières immobiles, 1, 8 et 64 lumières à pages | B-om-1, `bench/scene-immobile-gpu` | passes = 0 ; temps processeur du module sous 0,05 ms (à fixer par B-om-1) |
| **C-10** avance sur Unreal | temps de carte des passes d'ombre, caméra en mouvement, même scène, même netteté (texels par pixel), niveau égal | `bench/cmp-ombres` | plancher : moins qu'Unreal ; cible : 50 % (§1) ; même comparaison contre le système de lumières nombreuses d'Unreal (MegaLights), soleil compris |
| **C-11** qualité | FLIP du masque de visibilité par lumière contre la référence, moyenne et 99e centile ; part qui scintille | B-om-11 | écart plus faible que celui d'Unreal sur la même scène |
| **C-3** zéro compilation | compilations après chargement, bascules de barreau et de niveau comprises | tous les bancs ; `rung_change_compiles_nothing` | 0 |
| **C-1** temps de compilation | crate seule | carte des crates | règle de `P0` |
| D4 | allocations dans l'image | `page_frame_allocates_nothing` | 0 |

**La référence de B-om-11.** Le masque de référence d'une lumière se calcule hors du temps réel :
`shadows.reference.rays` rayons par pixel vers des points de la source, dans la structure de `022`
(1 024 par défaut). Il ne demande pas le futur rendu par tracé de chemins (sujet `trace-de-chemins`) ;
quand celui-ci existera, B-om-11 comparera aussi l'image entière (T-RND-28).

### 12.2 Les bancs de ce design

Chaque banc dit sa machine, sa commande, son commit (DEC-148). Un chiffre d'ici ne vaut que pour sa
plateforme.

| Banc | Dossier | Question | Mesure | Décision |
|------|---------|----------|--------|----------|
| B-om-1 « gel » | `bench/ombres-pages-gel` | que coûte une image immobile ? | passes, ms carte et processeur ; 1, 8, 64 lumières à pages | `shadows.pages.sun` par niveau ; seuil C-5 |
| B-om-2 « 32 bits » | `bench/ombres-pages-32bits` | `compute_min32` est-il exact et rapide ? | ms, texels différents d'un rendu matériel | `compute_triangle_px` ; chemin de base |
| B-om-3 « éparse » | `bench/ombres-pages-eparse` | texture éparse contre table dans le shader | ms de lecture, coût d'un changement de liaison | `raster_path` par plateforme |
| B-om-4 « pages » | `bench/ombres-pages-gestion` | taille de page, blocs, réserve, part mobile | ms de gestion contre nombre de cartes à occupation égale ; octets par page servie ; débordement forcé | `page_texels`, `virtual_texels`, `memory_mib`, `dynamic_share` |
| B-om-5 « loin » | `bench/ombres-loin` | champ de distance contre niveau grossier de pages et carte `far` | ms, FLIP, scintillement, 1 à 40 km | `shadows.sun.far.method`, `far_field.*` |
| B-om-6 « foule » | `bench/ombres-foule` (partagé avec `024`) | 100 à 2 000 lumières : atlas, rayons, pages héros ; face au système de lumières nombreuses d'Unreal (MegaLights allumé, soleil compris par `r.MegaLights.DirectionalLights 1`), à niveau égal | ms, FLIP contre référence, mémoire, temps processeur | `pages.max_lights`, `rays.per_pixel`, `rays.pixel_rate`, `rays.sun` |
| B-om-7 « pénombre » | `bench/ombres-penombre` | étages 0, a, b, c | ms, FLIP sur le masque, part qui scintille à l'arrêt | `penumbra.*` |
| B-om-9 « loin de l'origine » | `bench/ombres-pages-origine` | dérive du bord d'ombre | texels de dérive à 0, 10, 100, 1 000 km | règle de précision (§3.20) |
| B-om-10 « soleil mobile » | `bench/ombres-soleil-mobile` | cycle jour-nuit : pas et roulement | ms moyen et au 1 % le plus lent ; images avec niveau en attente | `sun.refresh_pages_max`, `rotation_reserve_share` |
| B-om-11 « référence » | `bench/ombres-reference` | erreur du masque par lumière | FLIP, centiles, stabilité | critère C-11 d'ombre |
| B-om-12 « étalons » | `bench/ombres-debruiteur` | mode `shadows` de `022` sur nos masques, contre le débruiteur d'ombre de FidelityFX, FSR Ray Regeneration et le débruiteur du système | ms, FLIP, netteté au bord des pénombres larges | valeurs par niveau demandées à `022` (R-OM-9) ; base de Q-OM-2 |
| B-om-13 « mémoire de tuile » | `bench/ombres-pages-tuiles` | `tile_memory` contre `compute_min32` sur GPU à tuiles | ms, octets écrits | `raster_path` sur Apple et mobiles |
| B-om-14 « ponctuelles » | `bench/ombres-ponctuelles` | octaèdre contre cube | ms, pages par lumière, coutures (FLIP au bord des faces) | `point_layout` |
| B-om-15 « feuillage tracé » | `bench/ombres-feuillage-trace` | feuillage à test alpha tracé : `omm`, `any_hit`, `opaque` | ms des rayons, FLIP contre référence, octets des micromaps | `rays.alpha_test` |
| B-om-16 « translucides profonds » | `bench/ombres-translucides` | case de transmittance de `024` contre carte d'ombre profonde par importance | ms, mémoire, FLIP sur fumée dense et vitres | piste du §3.29 |
| `cmp-ombres` | `bench/cmp-ombres` | face à Unreal | ms et FLIP, mêmes scènes, réglages équitables : (1) cartes virtuelles d'Unreal actives, même netteté ; (2) système de lumières nombreuses (MegaLights) allumé, soleil compris, à niveau égal | C-10, C-11 |

B-om-8 (cheveux) appartient à `371` ; le numéro n'est pas repris ici.

### 12.3 Essais nommés

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `still_scene_records_no_page_pass` | D16 : aucune passe des modules quand aucune version ne bouge |
| `unchanged_tiles_are_not_marked` | §3.13 : seules les tuiles changées se remarquent |
| `management_threads_follow_changed_pages` | EX-2 : fils de gestion ∝ pages changées |
| `finest_present_level_in_one_read` | §3.10 : une lecture donne la page présente la plus fine |
| `overflow_serves_by_priority` | EX-5 : grossier d'abord, puis couverture × importance ; même résultat sur deux appareils |
| `bias_is_decided_on_the_gpu` | EX-6 : le biais change sans aucune lecture par le processeur |
| `pool_resize_keeps_pages` | EX-9 : une page présente le reste après agrandissement |
| `verify_finds_a_missed_invalidation` | EX-8 |
| `receiver_mask_does_not_dirty_still_pages` | VSM-F3 |
| `pages_run_without_atomic64` | T-RND-32 |
| `small_light_hears_nearby_motion` | EX-10 |
| `far_from_origin_page_edges_do_not_drift` | D12 |
| `lod_change_invalidates_without_wait` | D13 |
| `rays_rung_answers_without_pixel` | R-LI-7 de `370` |
| `still_penumbra_stops_tracing` | EX-11 : aucun rayon après l'accumulation |
| `penumbra_has_no_4bit_banding` | VSM-F10 |
| `denoiser_gets_only_ray_results` | garde du brevet US 11,004,254 (§3.22) |
| `no_occluder_distance_sent_to_denoiser` | garde du brevet US 10,740,954 côté de ce design : aucune distance à l'occulteur dans le signal (§3.27) ; l'essai du noyau vit dans `022` |
| `backlit_transmission_pixels_are_marked` | §3.13 : un pixel dos à la lumière à transmission, sous-surface ou deux faces demande sa page |
| `foliage_is_traced_with_omm_when_present` | §3.29 : feuillage présent dans les rayons, micromaps prises si la capacité existe |
| `rung_change_compiles_nothing` | D6, C-3 |
| `disabled_module_costs_nothing` | DEC-101 |
| `page_frame_allocates_nothing` | D4 |
| `no_readback_wait_in_pages` | D3 |
| `page_buffers_sized_by_pool` | VSM-F6 |
| `page_setup_runs_on_workers` | D2 |
| `no_shared_pointer_in_page_state` | D1 |

### 12.4 Mires

Dans la famille « ombres » de `024`, mêmes règles ; ajoutées par le lot L13 dans la crate neuve
`t3dd_test_scenes_shadow_pages` (scènes de mesure, jamais dans le jeu livré) :
`page-seams` (bord de page sous filtre), `point-light-seams` (octaèdre), `sun-rotation` (pas du
soleil), `thin-casters-far` (fils et grilles à 1 km), `penumbra-contact-hardening` (pénombre qui
s'élargit), `shadow-acne-grazing` (de `024`, avec pages).

### 12.5 L'exemple livré

`examples/p10-rendu-avance` (brief) : une commande allume les pages, une autre les rayons, une autre
le champ lointain ; `shadows.pages.status` et `shadows.rays.status` s'affichent.

### 12.6 Ce que pèse chaque module dans un jeu livré

Mesuré par le lot L13 : octets de code et de shaders des trois modules, pris et non pris. Non pris :
zéro octet de plus (essai de `P1` sur les modules).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Coût | Pourquoi |
|-------|------|----------|
| Le brief de P10 place le seuil des ombres virtuelles à « M2 et macOS 15 » | aucun | ce seuil vient de l'app de référence ; DEC-162 le remplace par l'atomique 32 bits (T-RND-7 amendée) |
| Les rayons d'ombre matériels ne se mesurent pas sur la machine de mesure (M2 Max, famille 8, sans unité dédiée) | chemin `hardware` « conçu sans être mesuré » ici | DEC-148 : le chemin est écrit ; une machine avec unité le mesure |
| Les lots L4, L9 et L10 attendent l'avis écrit du conseil en brevets : **porte fermée** à leur code | délai | DEC-161 ; L4 pour US 12,675,946 ; L9 et L10 pour les brevets de NVIDIA ; les autres lots n'en dépendent pas |
| Aucune page aux niveaux `minimal` et `low` | aucun | l'atlas et les tranches de `024` suffisent ; le module pris et éteint ne coûte rien |

### 13.2 Ce que ce design demande aux autres designs

Chaque demande est une précision au texte du design visé, portée par un lot de raccord inscrit au plan
avant les lots qui en dépendent (DEC-322 : aucune promesse retirée).

| Demande | Design visé | Contenu | Section d'ici | Lot d'ici qui en dépend |
|---------|-------------|---------|---------------|-------------------------|
| R-OM-1 | `024` | ajouter `Rays` à `ShadowRungKind` (8 valeurs, champ de 3 bits plein) ; `ShadowLadder` à 8 places ; `BlockedRung::RaysNotInThisBuild` ; pour le barreau `pages`, `map_origin` porte l'indice de la carte à pages | §3.4 | L8 |
| R-OM-2 | `024` | le budget de mémoire compte la réserve de pages et les masques ; le budget de temps compte pages rendues, rayons et le débruitage du mode `shadows` ; dans `pages`, un pas de descente = un niveau de biais de la lumière | §3.4, §3.15 | L8 |
| R-OM-3 | `024` | composant `ShadowCasterMode { auto, moving, still, rigid }` sur un casseur, lu par tranches, atlas et pages | §3.12 | L4 |
| R-OM-4 | `024` | `shadow_visibility` appelle `pages_visibility` au barreau `pages`, `ray_mask_visibility` au segment 3, `far_field_visibility` pour la méthode `field` de la tranche `far` ; variantes neutres | §4.1, §3.22 | L8 |
| R-OM-5 | `024` | `shadows.cache.freeze` et `shadows.cache.invalidate` (et `InvalidateScope`) couvrent les pages ; `shadows.status` renvoie à `shadows.pages.status` | §9 | L1 |
| R-OM-6 | `024` | modes neufs de `shadows.debug.view` : `pages_virtual`, `pages_cache`, `pages_dirty`, `pages_level`, `pages_overflow`, `pages_path`, `pages_verify`, `ray_mask`, `uncertain_tiles`, `denoise_history`, `far_field` | §9, « Dans l'éditeur » | L12 |
| R-OM-7 | `P2/010` | lignes de la table des chemins : `[atomic32_image]` (`min` atomique 32 bits sur image) et `[tile_memory]` (mémoire de tuile) ; `[opacity_micromap]` (DXR palier 1.2, `VK_KHR_opacity_micromap`) ; l'unité de rayons dédiée lue comme fait séparé | §3.7 | L4, L5, L9 |
| R-OM-8 | `369` | l'enveloppe mémoire du groupe `shadows` compte la réserve de pages et les masques ; la table mesurée désigne `raster_path` et `rays.path` par niveau | §3.7, §3.11 | L13 |
| R-OM-9 | `022` | (a) le mode `shadows` de `t3dd_denoise` reçoit les entrées du §3.27 et prend les valeurs par niveau du §3.27, historique en ms ; (b) il porte les règles de brevets : noyau isotrope sans distance à l'occulteur ni forme de la source (US 10,740,954), borne par minimum et maximum (US 11,600,036) ; (c) la structure partagée garde **tous** ses objets et porte des bits de masque par instance et par sorte de rayon ; le bit « ombre » suit la sorte d'ombre de `024` §3.19 ; (d) elle construit les opacity micromaps des matières à test alpha quand la capacité existe ; (e) elle a un compteur de version | §3.21, §3.27, §3.29 | L9, L10 |
| R-OM-10 | `022` | le champ de distance global se lit par les ombres (barreau `rays` chemin `field`, champ lointain), avec sa version et ses versions par région | §3.21, §3.28 | L9, L11 |
| R-OM-11 | `021` | vues d'ombre « profondeur seule » par lots de pages ; seuil d'erreur des grappes de la vue d'ombre lu dans `shadows.pages.lod_bias` ; un changement de grappes laisse une boîte dans le journal de `014` | §3.16, §3.17 | L4 |
| R-OM-12 | `024` et conseil | lecture de US 12,675,946 (Tencent) pour les tranches de `024` et les niveaux du soleil d'ici, avant L4 | §3.30 | L4, L6 |
| R-OM-13 | `014`, `372` | le journal des changements porte aussi les arrivées et départs de cellules du monde et les changements de niveau de détail chargés en flux | §3.16, §3.20 | L4 |

### 13.3 Risques

| Risque | Moyen de le lever | Repli |
|--------|-------------------|-------|
| contention des atomiques 32 bits sur de grands triangles | `auto` envoie les grands triangles au chemin `hardware_views` ; B-om-2 | `hardware_views` seul |
| le marquage temporel rate un objet fin révélé sans changement de profondeur | règle 3 du §3.13 (découverte) ; mire `thin-casters-far` | `shadows.pages.mark_depth_epsilon = 0` remarque toute tuile |
| la réserve de rotation manque quand le soleil va vite | B-om-10 ; un niveau en attente se lit avec son ancienne direction, dit | pas plus grand (`direction_step_deg`) |
| netteté du mode `shadows` sans noyau guidé par la pénombre | B-om-12 ; Q-OM-2 | plus d'échantillons accumulés à l'arrêt |
| coût des micromaps (mémoire, construction) sur les grandes forêts | B-om-15 | `any_hit` ou `opaque` par niveau |
| mémoire des masques en 4K | `penumbra.max_lights` par niveau ; masque à la définition de rendu | moins de lumières à masque |
| chemin `field` qui rate les objets plus fins que le pas du champ | B-om-6, FLIP contre référence | `contact` seul pour la lumière |

### 13.4 Questions au mainteneur (recommandation en premier)

**Q-OM-1. Sans unité de rayons, une lumière au barreau `rays` peut-elle tracer dans le champ de
distance de `022` ?**
- **Recommandé** : oui. Toute lumière garde une ombre douce approchée, même sur M1, M2 et les mobiles.
  Les objets plus fins que le champ ne portent pas d'ombre par ce chemin ; le contact de `024` les
  rattrape près des surfaces.
- Autre : non. Sans unité de rayons, la lumière passe au contact seul.
Tranché le 2026-12-19 (DEC-367) : oui, tracer dans le champ de distance de 022 sans unité de rayons.

**Q-OM-2. Forme du filtre du mode `shadows` (débruiteur commun de `022`) avant l'avis du conseil
sur les brevets de NVIDIA ?** Question posée une seule fois, pour `022` et pour ce design.
- **Recommandé** : garder le filtre isotrope de `022` §3.31, sans distance à l'occulteur ; rouvrir la
  forme si le conseil autorise un noyau guidé par la pénombre et si B-om-12 montre un gain.
- Autre : attendre l'avis du conseil avant tout code du mode `shadows`.
Tranché le 2026-12-19 (DEC-367) : le filtre isotrope de 022 dès maintenant.

**Q-OM-3. À quel niveau les pages du soleil s'ouvrent-elles par défaut ?**
- **Recommandé** : dès `medium`, si B-om-1 et B-om-4 montrent un coût en mouvement au plus égal à
  celui des tranches de `024` à même netteté ; sinon dès `high`.
- Autre : dès `high` seulement, quel que soit le banc.
Tranché le 2026-12-19 (DEC-367) : dès `medium` si les bancs le permettent, sinon dès `high`.

### 13.5 Ce qui n'est pas vérifié

Repris de l'étude `005` §4 : aucun coût publié de cartes à pages ; la voie par mémoire de tuile de
Blender (page refusée) ; la revendication 1 complète de US 12,675,946 ; la PlayStation (kit non lu) ;
les ombres sur plusieurs GPU (aucune source).

## 14. Découpage en lots

`V` = `crates/t3dd_virtual_shadows`. Chaque lot vit dans son arbre de travail, sur sa branche
(DEC-062). Chaque lot qui écrit un algorithme vérifie l'état de l'art sur internet (DEC-313).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `ombres-virtuelles-L1-socle` | crate, trois modules, réglages déclarés (§9), commandes d'état, compteurs (§3.6), modes de diagnostic ; ligne de `tools/crates.tsv` pointée vers ce dossier | `V/Cargo.toml`, `V/src/lib.rs`, `V/src/settings/*.rs`, `V/src/commands.rs`, `V/src/status.rs`, `V/src/versions.rs`, `V/src/debug.rs`, ligne `t3dd_virtual_shadows` de `tools/crates.tsv` | lots de `024` qui créent la table des ombres ; `369` ; R-OM-5 | `disabled_module_costs_nothing`, `still_scene_records_no_page_pass` (à vide) |
| `ombres-virtuelles-L2-tables` | répertoires, blocs de feuilles, réserve, listes, priorité, biais sur la carte, propagation, agrandissement | `V/src/pool.rs`, `V/src/table.rs`, `V/src/priority.rs`, `V/shaders/page_table.slang`, `V/shaders/allocate.slang` | L1 | `finest_present_level_in_one_read`, `overflow_serves_by_priority`, `bias_is_decided_on_the_gpu`, `pool_resize_keeps_pages` |
| `ombres-virtuelles-L3-marquage` | marquage temporel, niveau grossier, entrées translucides, eau, froxels, premier plan, masque de récepteurs, pixels éclairés de dos à transmission | `V/src/mark.rs`, `V/shaders/mark.slang` | L2 | `unchanged_tiles_are_not_marked`, `backlit_transmission_pixels_are_marked` |
| `ombres-virtuelles-L4-rendu` | sélection des casseurs, `compute_min32`, couches, invalidation, pyramides, vérification | `V/src/render/select.rs`, `V/src/render/compute.rs`, `V/src/layers.rs`, `V/src/invalidate.rs`, `V/src/pyramid.rs`, `V/src/verify.rs`, `V/shaders/raster_min32.slang`, `V/shaders/select.slang` | L3 ; R-OM-3, R-OM-7, R-OM-11, R-OM-13 ; avis du conseil sur US 12,675,946 (R-OM-12) | `pages_run_without_atomic64`, `verify_finds_a_missed_invalidation`, `receiver_mask_does_not_dirty_still_pages`, B-om-2 |
| `ombres-virtuelles-L5-chemins` | `hardware_views`, `sparse`, `tile_memory`, choix `auto` | `V/src/render/hardware.rs`, `V/src/render/sparse.rs`, `V/src/render/tile_memory.rs`, `V/src/render/path.rs` | L4 ; R-OM-7 | B-om-3, B-om-13 lancés ; chaque chemin bloqué est dit |
| `ombres-virtuelles-L6-soleil` | niveaux emboîtés, défilement, profondeur fixe, roulement du pas, grands mondes | `V/src/sun.rs`, `V/shaders/sun_levels.slang` | L4 ; R-OM-12 | `far_from_origin_page_edges_do_not_drift`, B-om-10 |
| `ombres-virtuelles-L7-locales` | projecteurs, octaèdre et cube, rectangulaires, descente des petites lumières | `V/src/local.rs`, `V/shaders/octahedral_pages.slang` | L4 | `small_light_hears_nearby_motion`, B-om-14 |
| `ombres-virtuelles-L8-raccord` | lecture `pages_visibility`, étage a de la pénombre ; précisions R-OM-1, R-OM-2, R-OM-4 au texte de `024` et lignes accordées dans `t3dd_shadows` | `V/shaders/pages_visibility.slang`, `V/shaders/blocker_search.slang` ; dans `t3dd_shadows` : seulement les lignes accordées par R-OM-1, R-OM-2, R-OM-4 | L6, L7 ; lots de `024` fusionnés | `rung_change_compiles_nothing`, mire `page-seams` |
| `ombres-virtuelles-L9-rayons` | barreau `rays` (soleil compris en option), chemins `hardware` et `field`, segment 3, feuillage tracé | `V/src/rays.rs`, `V/shaders/shadow_rays.slang` | L8 ; R-OM-7, R-OM-9, R-OM-10 ; avis du conseil (DEC-161) | `rays_rung_answers_without_pixel`, `foliage_is_traced_with_omm_when_present`, B-om-6, B-om-15 |
| `ombres-virtuelles-L10-penombre` | classement des tuiles, étages b et c, masque, envoi au mode `shadows` de `022`, gel | `V/src/penumbra.rs`, `V/shaders/classify.slang`, `V/shaders/map_rays.slang` | L9 ; `032` ; lot du débruiteur de `022` (`eclairage-global-L6-debruiteur`) ; avis du conseil ; Q-OM-2 | `still_penumbra_stops_tracing`, `denoiser_gets_only_ray_results`, `no_occluder_distance_sent_to_denoiser`, B-om-7, B-om-12 |
| `ombres-virtuelles-L11-loin` | méthode `field` de la tranche `far` | `V/src/far_field.rs`, `V/shaders/far_field.slang` | L8 ; R-OM-10 | B-om-5 |
| `ombres-virtuelles-L12-editeur` | sous-section « Ombres détaillées », lignes d'inspecteur, vérification, modes de diagnostic | `crates/t3dd_editor/src/quality_shadow_pages.rs` | L1 à L11 ; R-OM-6 | chaque bouton appelle une commande du §9 |
| `ombres-virtuelles-L13-bancs` | bancs du §12.2, mires, crate `t3dd_test_scenes_shadow_pages`, référence de B-om-11, mesure des modules ; valeurs « à mesurer » écrites dans la table des réglages | `bench/ombres-*`, `bench/cmp-ombres`, `crates/t3dd_test_scenes_shadow_pages/**` | L1 à L11 ; R-OM-8 | rapports de bancs publiés ; table des réglages à jour |

**Porte des brevets (DEC-161).** L4, L9 et L10 ne démarrent pas sans l'avis écrit du conseil en
brevets, même après la validation de ce design.

Deux lots ne possèdent jamais le même fichier. Les lignes accordées de `t3dd_shadows` (L8) ne
s'écrivent qu'après la fusion des lots de `024` qui possèdent ces fichiers.
