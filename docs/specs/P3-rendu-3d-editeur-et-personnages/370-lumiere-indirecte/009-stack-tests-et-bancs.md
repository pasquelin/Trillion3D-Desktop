# Lumière indirecte — 10. Stack et dépendances ; 12. Plan de tests et de mesures (partie 6/7)
Index : [Sommaire et validation](003-lumiere-indirecte-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance neuve.** Le design n'emploie que ce que le workspace a déjà : `glam` par
`t3dd_math` (DEC-072), `rkyv` pour les briques et captures précalculées, le compilateur de shaders de
`013` (Slang), le graphe de `012`. Les techniques publiées (masque de visibilité, ZH3, filtrage de
Manson et Sloan, reflets projetés, sphères d'occlusion) s'écrivent par nous, à partir des articles,
sans lire ni copier de code. Le code MIT de XeGTAO et de FidelityFX SSSR n'est **ni lu ni repris** :
l'article suffit, et deux codes sous licence ne s'ajoutent pas pour un gain nul.

| Besoin du moteur (et le chantier où il arrive) | Écrire nous-mêmes | Reprendre un code publié (MIT) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------|--------------------------------|-----------------------------------------------|
| occlusion par masque de visibilité (P3) | offert, d'après l'article | absent (XeGTAO fait GTAO, pas le masque ; HLSL) | — |
| reflets d'écran hiérarchiques (P3) | offert | offert en HLSL pour D3D12 et Vulkan, pas Metal | un portage vers Slang, plus long que l'écriture |
| intégration ZH3 et déringage (P3) | offert | absent | — |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `rkyv` (déjà au workspace) | celle du workspace | celles du workspace | MIT | déjà contrôlées par `deny.toml` | admise |
| `glam` par `t3dd_math` (déjà) | idem | idem | MIT ou Apache-2.0 | idem | admise |

### Frontières non Rust

Aucune. Le code de la carte est en Slang (exception permise des shaders) ; aucun `unsafe`.

## 12. Plan de tests et de mesures

### Bancs

Chaque banc vit dans `bench/` avec sa fiche (machine, commande, commit). Les scènes viennent de
`t3dd_test_scenes_indirect` (mires) et de la scène de comparaison du chantier. La référence est le
tracé de chemins de T-RND-28, avec FLIP écrit par nous.

| Banc | Dossier | Ce qu'il mesure | Seuil ou cible publiée |
|------|---------|-----------------|------------------------|
| B-li-1 | `bench/indirect-qualite` | écart (FLIP) à la référence tracée, diffus et spéculaire indirects, trois codages, cinq scènes (intérieur, vallée, rue étroite, salle émissive, extérieur à midi et au couchant), plus une scène d'architecture fixe ; les mêmes scènes dans l'app de référence avec son éclairage global logiciel (Lumen sans rayons matériels) : FLIP et temps de carte ; une passe aux niveaux `minimal` et `bas`, occlusion d'écran éteinte (critère de Q-LI-1) | ZH3 sous l'écart de l'ordre 1 ; l'ordre 2 publié ; choix du défaut de `indirect.probes.encoding` ; écart à Lumen logiciel publié, point par point (les trois retards du §1) |
| B-li-2 | `bench/indirect-cout` | temps de carte par terme et total, à 1440p et 4K, par niveau ; scène immobile | immobile : zéro passe ; total ≤ `indirect.budget_ms` du niveau ; fixe les défauts « à mesurer » du budget |
| B-li-3 | `bench/indirect-saccades` | pire image pendant 100 captures de sondes et 10 de sondes de reflets, caméra qui traverse un monde à 10 m/s | pire image ≤ budget de l'image + 0,5 ms ; fixe `captures_per_image` |
| B-li-4 | `bench/indirect-fuites` | lumière qui passe des murs de 10, 20 et 40 cm ; sondes enterrées | < 1 % de l'éclairement de la pièce éclairée pour un mur d'au moins une demi-cellule |
| B-li-5 | `bench/indirect-composition` | octets lus et écrits par image pour la composition de l'indirect, contre une composition en passes plein écran (calcul de la forme de l'app de référence) ; coût de l'image des surfaces avant la lumière | publié ; aucune passe plein écran ici |
| B-li-6 | `bench/indirect-reflets` | reflets d'écran et plans : écart à la référence, traînées en mouvement, coût par niveau | publiés ; fixent les cellules de la table du §3.25 |
| B-li-7 | `bench/indirect-sondes-de-reflets` | mémoire par sonde et par taille ; temps d'ajout de 1, 10, 100 sondes ; temps de rallumage | ajout sans copie (temps indépendant du nombre de sondes) ; mémoire publiée |
| B-li-8 | `bench/indirect-occlusion` | occlusion d'écran et des personnages : écart à la référence, coût à 1, 10 et 100 personnages | publiés |
| B-li-9 | `bench/indirect-precalcul` | durée du précalcul de la scène de comparaison sur la machine de mesure, contre le bâtisseur processeur de l'app de référence sur la même machine ; mémoire ; écart à la référence | plus court que l'app de référence ; écart publié |
| B-li-10 | `bench/indirect-suivi` | images entre un changement de lumière (lampe allumée, soleil qui passe un seuil) et 95 % de la valeur finale | ≤ `indirect.probes.relight_images` |
| B-li-11 | `bench/indirect-ombres-figees` | ombres au niveau `bas` : vive complète contre figée du décor plus vive des objets mobiles ; mémoire ; écart | coût publié ; écart FLIP sous celui d'un pas de niveau d'ombre |
| comparaison | `bench/cmp-lumiere-indirecte` | la scène de comparaison dans les deux moteurs, même niveau, en deux configurations de l'app de référence : (a) sans éclairage global (occlusion, reflets d'écran, sondes, ciel) ; (b) avec Lumen logiciel, défaut de ses modèles de projet : images par seconde, temps de carte des termes, FLIP à la référence tracée ; captures côte à côte | contre (a) : **C-10** plus d'images par seconde, termes ≤ 60 % ; **C-11** écart plus faible. Contre (b) : **C-10** plus d'images par seconde ; écart FLIP publié, retard attendu sur les trois points du §1, fermé par `P10/022` |

### Essais (dans `crates/t3dd_indirect/tests/`)

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `zero_without_provider_is_said` | sans module : zéro et statut dit (EX-11) |
| `sky_only_without_probes` | `indirect` seul : le ciel de `024`, dit |
| `occlusion_never_darkens_direct_or_emission` | EX-5 |
| `effective_quality_is_reported_per_term` | DEC-364, LIN-F4 |
| `budget_steps_are_ordered_and_said` | §3.9 |
| `still_scene_submits_no_indirect_pass` | D16, C-5 |
| `indirect_service_allocates_nothing` | D4 |
| `indirect_never_waits_for_a_readback` | D3 |
| `capture_scheduler_takes_no_lock` | D2 |
| `every_indirect_variant_is_prepared_at_load` | D6 |
| `sky_irradiance_matches_one_estimator` | EX-13 |
| `strong_sun_never_gives_negative_irradiance` | §3.15 |
| `dead_probe_weighs_zero_never_black` | leçon D-13 |
| `emissive_only_scene_bounces` | leçon D-32 |
| `fraction_change_keeps_probe_light` | leçon D-37 |
| `far_from_origin_probes_are_stable` | D12 |
| `body_and_screen_occlusion_never_double_darken` | §3.23 |
| `reflection_follows_an_exposure_jump` | EX-7 |
| `screen_history_is_cut_by_every_cut_cause` | EX-7 |
| `occlusion_without_surface_image_is_said` | §3.7 |
| `still_mirror_renders_nothing` | LIN-F8 |
| `adding_a_reflection_probe_copies_nothing` | LIN-F7 |
| `baked_bricks_load_without_copy` | D13 |
| `bake_rebuilds_only_changed_bricks` | D10 |
| `bake_crash_leaves_the_editor_alive` | D11 |
| `body_direct_shadow_only_beyond_shadow_maps` | §3.23 : l'ombre par capsules ne double pas l'ombre de `024` |
| `baked_shadow_matches_live_shadow` | §3.20 bis : l'ombre figée rend l'ombre vive du décor à un écart borné |
| `module_off_costs_nothing` | DEC-101 : chaque module éteint n'enregistre rien et n'alloue rien |

### Mires (`t3dd_test_scenes_indirect`)

`mires-indirect-fuites` (murs fins), `mires-indirect-ciel-local` (intérieur, vallée), `mires-indirect-heure`
(soleil qui tourne), `mires-indirect-reflets` (sol lisse, miroir, eau plane), `mires-indirect-personnages`
(foule sur un sol clair), `mires-indirect-echelle` (loin de l'origine). Chacune déclare ses sources et
sa référence (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`).

### Exemple

`examples/p3-lumiere-indirecte` : une pièce et une cour, une lampe qu'on allume, un soleil qui tourne,
un miroir, un personnage ; chaque terme se coupe par commande.
