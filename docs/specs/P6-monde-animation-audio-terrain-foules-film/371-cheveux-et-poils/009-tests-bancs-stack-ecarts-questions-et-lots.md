# Cheveux et poils — 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

## 10. Stack et dépendances

| Élément | Choix | Raison |
|---|---|---|
| dépendances tierces | **aucune nouvelle** | les méthodes publiées se réécrivent ; aucune bibliothèque de cheveux ne tient la liste blanche et nos bornes |
| crates-frontière | **aucune** | aucun `unsafe` : tout passe par la carte graphique de P2 et le graphe de `012` |
| shaders | Slang, compilés par `013` | règle du dépôt |
| cuisson | `t3dd_hair_cook` dans le programme de cuisson de `018` | DEC-332 |
| outil de test externe | la bibliothèque Alembic en C++, comme oracle de `018`, jamais liée | `018` §3.39.1 |
| dépendances internes | `t3dd_gpu`, `t3dd_render_graph`, `t3dd_assets`, `t3dd_anim` (sommets déformés), `t3dd_physics` (liste des collisionneurs d'effets, lecture), `t3dd_render_levels`, crate de la météo de `024` (lecture du vent) | sans cycle ; noms exacts à aligner sur `tools/crates.tsv` au lot |

## 12. Plan de tests et de mesures

### 12.1 Essais

| Essai | Vérifie |
|---|---|
| `hair_instance_is_plain_data` | D1 |
| `hair_frame_allocates_nothing` | D4, C-2 |
| `hair_level_switch_compiles_nothing` | D6, C-3 |
| `hair_dispatch_count_is_constant` | D7 : même nombre de lancements pour 1 et 50 chevelures |
| `idle_hair_costs_nothing`, `hair_off_costs_nothing` | D16, C-5 |
| `hair_never_reads_back` | D3 |
| `hair_sim_is_seeded_per_entity` | D12 : deux mondes, même pas, mêmes positions au bit |
| `hair_pages_are_zero_copy` | D13 |
| `prefix_is_spatially_uniform` | tout préfixe couvre le cuir chevelu (écart de densité borné par la recette) |
| `width_compensation_keeps_projected_area` | aire projetée stable entre deux préfixes, à 2 % près |
| `binding_is_rebuilt_when_mesh_changes` | `CHV-F8` |
| `hair_geometry_mode_switches_without_restart` | `CHV-F6` |
| `cards_cook_is_byte_identical` | `CHV-F9`, une fois l'identité prouvée |
| `hair_behind_glass_is_ordered` | `CHV-F11` |
| `hair_memory_follows_the_envelope` | §6 |
| `hair_visibility_memory_matches_plan` | `CHV-F3` |
| `hair_ray_paths_are_declared`, `hair_web_path_is_declared` | DEC-142 |
| `fiber_model_conserves_energy` | four blanc : aucune énergie créée |
| `cards_follow_guides_without_pop` | cartes et maillage suivent les mêmes guides que les brins ; aucun saut au passage brins → cartes (§3.8, §3.14) |
| `aggregated_fiber_matches_single_fiber_at_k1` | la fibre agrégée vaut la fibre seule pour un brin non épaissi (§3.15) |
| `bone_guides_follow_the_rig` | un guide tiré d'os suit la pose de `019` au bit près ; `rig_blend` mélange rig et simulation (§3.6) |
| `local_bone_scales_cut_inherited_motion` | à échelle 0, une course ou un demi-tour de l'os ne bouge pas les guides (§3.6) |
| `level_values_match_the_spec_table` | §9.7 contre les déclarations (`369`) |

### 12.2 Bancs

Un banc à la fois, jamais l'app de référence pendant un banc. Chaque banc publie machine, commande,
commit, et le chiffre d'Unreal sur la même machine quand il existe (DEC-069).

| Banc | Mesure | Cible |
|---|---|---|
| `bench/cheveux-rasterisation` | ms de visibilité et de composition, mémoire ; chemins 64 bits, 32 bits, lignes ; un échantillon contre trois couches ; même chevelure face à Unreal ; il **refait le gain de Lipp et coll. sur nos brins explicites** (le chiffre publié vient de brins tirés d'une cage) | au plus la moitié du temps d'Unreal (DEC-069) ; FLIP au plus celui d'Unreal |
| `bench/cheveux-niveaux` | travelling de 1 m à 50 m : ms par distance, FLIP entre images voisines (saut), brins épais elliptiques en option | aucun saut au-dessus du bruit ; au loin, au moins 5× moins cher que le préfixe complet |
| `bench/cheveux-foule` | 50 personnages chevelus : mémoire de la carte, ms | au plus le quart de la mémoire d'Unreal |
| `bench/cheveux-teinte` | préfixe épaissi contre mèche pleine : ΔE de teinte, luminance moyenne, largeur et place des reflets, FLIP ; fibre agrégée contre fibre seule (§3.15) | aucun écart visible entre préfixes |
| `bench/cheveux-memoire` | octets par point, erreur en microns | au plus 5 octets par point en moyenne |
| `bench/cheveux-ombres` (B-om-8) | ms pour 1, 8 et 64 lumières ; erreur face à l'opacité profonde | coût plat face au nombre de lumières |
| `bench/cheveux-lumiere` (T-RND-28) | FLIP en HDR face au rendu de référence ; four blanc | au plus l'erreur d'Unreal |
| `bench/cheveux-simulation` | ms pour 1, 10 et 50 chevelures ; stabilité à grand pas | coût par chevelure ajoutée au plus la moitié d'Unreal |
| `bench/cheveux-cartes` | temps de cuisson ; octets à la recuisson ; FLIP cartes contre brins | aucun outil externe ; identité |
| `bench/cheveux-fourrure` | animal entier : ms, mémoire, FLIP | à fixer au premier passage |
| `bench/cheveux-apparition` | temps d'image à l'apparition de 20 personnages | aucune image hors budget |
| `bench/cheveux-face-a-unreal` | C-10 et C-11 : même scène, même machine | plus d'images par seconde, image plus belle |
| `bench/cheveux-rayons` (P10) | rayon primaire, construction de l'arbre, mémoire | conçu sans être mesuré hors de la machine |

### 12.3 Scènes de test

Chevelures publiques sous licence admise (la même que le banc `bench/import-alembic` de `018`) :
longue et lisse, bouclée, crépue, barbe, fourrure d'un animal. Corpus nommé au lot des bancs.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief

| Écart | Raison |
|---|---|
| Le brief de P3d prévoyait un design `cheveux-et-tissu.md` ; ce design ne traite que les cheveux et poils | la spec est née à la relecture de `018` pour les cheveux seuls ; le tissu a sa spec à venir, `tissu-et-vetements`, inscrite par le conducteur |
| Le dossier est rangé en P6, pas en P3d | rangement choisi par le conducteur avec les specs restantes (DEC-323) ; le brief de P3d le cite |

### 13.2 Risques

| # | Risque | Parade |
|---|---|---|
| R-1 | contention des atomiques au loin (4,5 ms publié sans niveau) | niveau continu obligatoire ; borne par tuile |
| R-2 | brevet EA mal évité | conseil avant le lot du rastériseur (DEC-332) |
| R-3 | visibilité cuite fausse en mouvement fort | bascule vers le volume (§3.16), mesurée par `bench/cheveux-ombres` |
| R-4 | générateur de cartes long à cuire | cuisson incrémentale ; bornes de la recette ; mesure au banc |
| R-5 | Metal sans atomique 64 bits complet avant Apple9 | chemin 32 bits mesuré sur la machine |
| R-6 | Cosserat stable mal adapté aux chevelures très bouclées | banc de stabilité ; repli `hair.sim.interpolation = linear` |

### 13.3 Demandes aux autres designs

| # | À | Demande |
|---|---|---|
| R-CHV-1 | `018` | la sorte `hair_curves` porte les images d'une courbe animée (§3.26) ; le cuiseur des cheveux est celui de ce design |
| R-CHV-2 | `015` | la classe `hair_cards` entre dans la table (§3.8) ; `material_classify` lit l'image de couverture des cheveux pour la réactivité (§3.18) |
| R-CHV-3 | `024` | le tri de la couche transparente lit la profondeur des cheveux composés (§3.18) ; le proxy d'ombre `proxy` se dessine dans les pages d'ombre (§3.17) |
| R-CHV-4 | `014` | `hair_compose` écrit profondeur et vitesse dans l'image des surfaces, dans les pixels de cheveux (second écrivain déclaré au graphe) |
| R-CHV-5 | `027` | les collisionneurs d'effets portent l'os auquel ils sont attachés (repère des collisions de la tête) |
| R-CHV-6 | `369` | le groupe `characters` reçoit les réglages du §9.7 |
| R-CHV-7 | `367` | une piste `hair_cache` (§3.26) ; le monde du film prend la simulation à pas fixe |
| R-CHV-8 | conducteur | inscrire `t3dd_hair`, `t3dd_hair_sim`, `t3dd_hair_cook` dans `tools/crates.tsv` et `16-decoupage-en-crates.md` (la spec du tissu, `tissu-et-vetements`, est inscrite par le conducteur) |
| R-CHV-9 | `019` | `hair_roots` devient consommateur des matrices d'os courantes et précédentes (§3.31 de `019`) pour les guides tirés d'os et la simulation locale à un os (§3.6) |
| R-CHV-10 | `019` | prendre la propriété du cache de géométrie : cuiseur compressé (que `018` §3.39.1 lui renvoie) et lecture, avec ses triangles déformés publiés comme les sommets déformés de la peau ; sans lui, l'attache à un cache reste bloquée (§3.7) |
| R-CHV-11 | `019` (demande commune avec `027` §3.16.2) | un seul codec : le codec de l'animation (§3.10 de `019`) encode les pistes de position des sommets de `027` et des points de `hair_cache` (§3.26) ; ordre des pistes par page, pour un flux par préfixe ; aucun second codec |

### 13.4 Ce qui n'a pas pu être vérifié

- Les shaders de rendu des cheveux d'Unreal (seuls réglages et défauts lus, `001` §15).
- Les numéros des brevets des « hair meshes ».
- Un brevet sur le modèle de fibre de Chiang et coll. (non cherché).
- La primitive de sphères balayées hors de NVIDIA (aucune source pour D3D12 natif).
- Les chiffres en millisecondes des papiers : leur machine, pas la nôtre.

### 13.5 Questions pour le mainteneur

| # | Question | Options | Recommandation | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| A | Défaut de la fourrure pour une **foule** d'animaux | (1) brins courts jusqu'au loin, coques au très loin ; (2) coques seules pour la foule, brins pour l'animal proche | **(1)** : le préfixe rend les brins peu coûteux au loin ; le banc `bench/cheveux-fourrure` confirmera | option 1, brins courts jusqu'au loin, coques au très loin |
| B | Cartes **générées par défaut** pour toute chevelure sans cartes | (1) oui, à la cuisson ; (2) seulement sur demande | **(1)** : le repli `minimal` et le proxy d'ombre en ont besoin ; coût de cuisson seulement | option 1, cartes faites à la cuisson |
| C | Tissu (duvet et simulation) | (1) spec à part, neuve ; (2) l'ajouter ici | **(1)** : autre solveur, autres bancs. **Inscrite** par le conducteur : `tissu-et-vetements` | option 1, spec à part (376) |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec. Ordre :

| # | Lot | Contenu | Dépend de |
|---|---|---|---|
| 1 | `cheveux-et-poils-donnees` | sorte `hair`, données cuites (§3.4), ordre et préfixe (§3.5), guides (§3.6), attache (§3.7), cuiseur de base | `018` validé |
| 2 | `cheveux-et-poils-rasteriseur` | passes `hair_roots` à `hair_compose`, chemins 64 bits, 32 bits, lignes ; un échantillon et filtre ; trois couches (après avis du conseil) | 1 ; `014`, `012` |
| 3 | `cheveux-et-poils-lumiere` | modèle de fibre, table cuite, visibilité cuite, volume de densité, proxy d'ombre | 2 ; `015`, `024` |
| 4 | `cheveux-et-poils-niveaux` | niveau continu, flux par préfixe, valeurs par niveau | 2 ; `017`, `369` |
| 5 | `cheveux-et-poils-cartes` | générateur de cartes, maillage lointain, textures dérivées, masque de follicules | 1 |
| 6 | `cheveux-et-poils-simulation` | solveur, collisions, vent, interpolation, sommeil | 2 ; `027`, `024`, `019` |
| 7 | `cheveux-et-poils-fourrure` | peinture, génération, coques, oscillation | 2, 4 |
| 8 | `cheveux-et-poils-cache-anime` | sorte `hair_cache` par le codec de l'animation, piste | 1 ; `367` ; R-CHV-11 accordée |
| 9 | `cheveux-et-poils-editeur` | panneaux du §9 « Dans l'éditeur » | 2 à 6 |
| 10 | `cheveux-et-poils-bancs` | bancs du §12.2, corpus | 2 à 7 |
| 11 | `cheveux-et-poils-rayons` | trois chemins de rayons (P10) | 2 ; tracé de rayons de P10 |

### 14.3 Lignes partagées

| Fichier | Ligne | Lot |
|---|---|---|
| `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | trois crates neuves | conducteur, avant le lot 1 |
| table des classes de `015` | `hair_cards` | 3 |
| liste des consommateurs des sommets déformés de `019` | `hair_roots` | 2 |
| groupe `characters` de `369` | réglages du §9.7 | 4 |
| pistes de `367` | `hair_cache` | 8 |
