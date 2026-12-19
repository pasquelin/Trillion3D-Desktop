# Tissu et vêtements — 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

## 10. Stack et dépendances

| Élément | Choix | Raison |
|---|---|---|
| dépendances tierces | **aucune nouvelle** | les méthodes publiées se réécrivent ; NvCloth est propriétaire ; Newton et Warp exigent CUDA |
| oracles de banc, jamais liés | Newton (`SolverVBD` : VBD et OGC, Apache-2.0), Gaia (VBD, XPBD, OGC, Apache-2.0), `avbd-demo2d` et `avbd-demo3d` (AVBD, MIT), `ltc-sheen` (Apache-2.0) ; licences lues par l'API GitHub le 2026-12-19 ; `TinyVBD` n'a pas de licence : écarté | comparer nos résultats à ceux des auteurs, même scène ; le code reste écrit par nous |
| crates-frontière | **aucune** | aucun `unsafe` : tout passe par la carte graphique de P2 et le graphe de `012` |
| shaders | Slang, compilés par `013` | règle du dépôt |
| cuisson | `t3dd_cloth_cook` dans le programme de cuisson de `018` | DEC-332 |
| lecteur de patrons GarmentCode | écrit par nous, format JSON lu par la crate JSON déjà admise | aucun code Python lié |
| dépendances internes | `t3dd_gpu`, `t3dd_render_graph`, `t3dd_assets`, `t3dd_anim` (peau, table des sommets déformés, codec, décomposition), `t3dd_physics` (liste des collisionneurs d'effets, champs, lecture), `t3dd_render_levels`, crate de la météo de `024` (lecture du vent), `t3dd_material` (déclaration de classe, pour `t3dd_material_fuzz`) | sans cycle ; noms exacts à aligner sur `tools/crates.tsv` au lot |

## 12. Plan de tests et de mesures

### 12.1 Essais

| Essai | Vérifie |
|---|---|
| `cloth_instance_is_plain_data` | D1 |
| `cloth_systems_run_in_parallel` | D2 |
| `cloth_never_reads_back` | D3 |
| `cloth_frame_allocates_nothing` | D4, C-2 |
| `cloth_level_switch_compiles_nothing` | D6, C-3 |
| `cloth_dispatch_count_is_constant` | D7 : même nombre de lancements pour 1 et 50 personnages habillés |
| `cloth_paint_recooks_only_masks` | D10 |
| `cloth_sim_is_seeded_per_entity` | D12 |
| `cloth_pages_are_zero_copy` | D13 |
| `idle_cloth_costs_nothing`, `cloth_off_costs_nothing` | D16, C-5 |
| `drape_is_independent_of_frame_rate` | `TIS-F4` |
| `cloth_step_is_deterministic_on_one_device` | `TIS-F13` : deux exécutions, mêmes octets |
| `cloth_cook_is_byte_identical` | cuisson reproductible sur un même appareil |
| `vertex_colouring_is_valid` | aucun couple de sommets voisins dans une même couleur |
| `max_distance_zero_follows_skin` | un sommet de distance maximale nulle reste à sa cible animée, au bit près (`001` §8) |
| `backstop_keeps_cloth_outside` | aucun sommet dans la sphère d'arrière-butée après le pas |
| `exact_contact_never_crosses` | aux niveaux hauts : aucune paire sommet-face ni arête-arête ne se croise (scène tordue de `002` §3.2) |
| `layers_never_cross` | trois vêtements superposés, 10 s de danse : aucune intersection entre rangs voisins |
| `lower_layer_is_never_pushed` | une couche haute ne déplace jamais la couche du dessous |
| `lod_switch_keeps_shape` | `TIS-F9` |
| `skin_blend_has_no_seam` | aucune marche entre zone simulée et zone en peau |
| `teleport_resets_without_blur` | après une téléportation : vitesse de rendu nulle |
| `long_frame_never_teleports` | une image de 200 ms ne remet rien à zéro |
| `non_finite_resets_one_garment` | une valeur non finie remet ce vêtement seul à zéro |
| `cloth_world_colliders_are_read` | `TIS-F7` |
| `wind_gust_moves_only_touched_panels` | `TIS-F8` : une rafale locale ne bouge que les sommets dans sa zone |
| `crowd_bones_match_sim_cache` | écart entre os cuits et cache simulé sous la tolérance de `019` |
| `continuous_size_matches_direct_drape` | `TIS-F16` |
| `film_does_not_scan_world_for_cloth` | `TIS-F12` |
| `cloth_memory_follows_the_envelope` | §6 |
| `cloth_paths_are_declared`, `cloth_web_path_is_declared` | DEC-142 |
| `fuzz_conserves_energy` | four blanc : aucune énergie créée par le duvet |
| `closed_garment_keeps_volume` | un coussin fermé à pression garde son volume à `cloth.test.volume_tolerance` près sous une charge |
| `outfit_attachment_holds` | une poche attachée reste à sa place sur une chemise qui bouge ; l'attache à double sens entre deux rangs ne casse pas le sens unique des autres paires |
| `buckling_folds_sharply` | au-delà de `buckling_ratio`, l'angle de pli dépasse celui sans flambage |
| `tapered_capsule_keeps_cloth_outside` | aucun sommet dans une capsule effilée après le pas |
| `texture_mask_matches_painted_mask` | un masque lu dans une texture donne les mêmes valeurs qu'un masque peint aux mêmes UV |
| `instance_overrides_need_no_recook` | `cloth.instance.set` de la raideur, de l'amortissement et de la collision n'appelle aucune cuisson |
| `shared_colouring_has_no_rank_factor` | le nombre de lancements de `cloth_solve` ne dépend pas du nombre de rangs |
| `level_values_match_the_spec_table` | §9.7 contre les déclarations (`369`) |

### 12.2 Bancs

Un banc à la fois, jamais l'app de référence pendant un banc. Chaque banc publie machine, commande,
commit, et le chiffre d'Unreal sur la même machine quand il existe (DEC-069).

| Banc | Mesure | Cible |
|---|---|---|
| `bench/tissu-solveur` | ms par pas pour 1, 10 et 50 personnages habillés ; convergence à rapport de raideur 1 pour 10 000 : VBD avec pénalité raide, VBD avec départ multirésolution, AVBD (si le conseil l'accorde), JGS2 ; coût d'un lancement vide et d'un lancement par couleur sur Metal, Vulkan, D3D12 et un appareil mobile ; chemins `gpu`, `gpu_workgroup`, noyau persistant ; à 30, 60 et 144 images par seconde ; écart de positions à Newton et Gaia, même scène | au plus la moitié du temps d'Unreal (DEC-069) ; même drapé à toute cadence |
| `bench/tissu-contact` | pénétration maximale, ms par pas, sous-pas et itérations nécessaires, 50 couches et tissu tordu ; écart à Newton et Gaia | aucune pénétration ; ordre de grandeur publié par OGC sur notre machine |
| `bench/tissu-corps` | capsules contre volume de distance cuit : ms, mémoire, pénétrations aux aisselles | trancher l'option |
| `bench/tissu-autocollision` | ms avec contact contre soi allumé et éteint | coût dit par vêtement |
| `bench/tissu-couches` | intersections entre couches, 3 vêtements, 10 s de danse | zéro au niveau `high` |
| `bench/tissu-niveaux` | travelling de 1 m à 50 m : FLIP entre images voisines, ms par distance ; coût au repos ; FLIP de la liaison simple et de la liaison à trois triangles face au maillage de rendu simulé directement | aucun saut au-dessus du bruit ; coût nul au repos |
| `bench/tissu-memoire` | octets par sommet de rendu (liaison), par sommet de simulation | liaison au plus le quart d'Unreal |
| `bench/tissu-vent` | ms ajoutées par le vent ; réponse à une rafale locale | — |
| `bench/tissu-foule` | 1 000 et 10 000 figurants : ms, mémoire, durée de cuisson, écart au simulé | coût d'une peau |
| `bench/tissu-cuisson` | durée du drapé, reproductibilité | mêmes octets sur un appareil |
| `bench/tissu-tailles` | écart entre forme continue et drapé direct | sous la tolérance de la recette |
| `bench/tissu-matieres` | préréglages contre mesures publiées de tissus réels | réglage des préréglages |
| `bench/tissu-duvet` | ms de la classe `fuzz`, FLIP face à la référence volumique ; écart de nos tables à celles de `ltc-sheen` | au plus l'erreur d'Unreal |
| `bench/tissu-hetero` | gain du partage processeur et carte, mémoire unifiée | trancher le chemin `hetero` |
| `bench/tissu-apparition` | temps d'image à l'apparition de 20 personnages habillés | aucune image hors budget |
| `bench/tissu-face-a-unreal` | C-10 et C-11 : même scène, même machine | plus d'images par seconde, image plus belle |

### 12.3 Scènes de test

Corps et vêtements publics sous licence admise : chemise ajustée, robe longue, cape, manteau sur
chemise sur sous-vêtement, drapeau, rideau, jupe en tulle. Patrons de GarmentCode (MIT) pour le
drapé. Corpus nommé au lot des bancs.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief

| Écart | Raison |
|---|---|
| Le brief de P3d prévoyait un design `cheveux-et-tissu.md` ; le tissu a ici sa spec | autre solveur, autres bancs ; choix inscrit par le conducteur (`371` §13.5, C) |
| Le dossier est rangé en P6, pas en P3d | rangement des specs restantes (DEC-323) |
| Le brief de P3d ne donnait au tissu que le duvet ; cette spec ajoute la simulation | la relecture de `371` a vu que personne ne portait le vêtement simulé |

### 13.2 Risques

| # | Risque | Parade |
|---|---|---|
| R-1 | VBD converge mal sur un tissu quasi inextensible | attaches longue portée, sous-pas ajouté au-delà de `cloth.sim.max_stretch`, AVBD après le conseil ; mesuré par `bench/tissu-solveur` |
| R-2 | trop de lancements par couleur sur certaines cartes | chemin `gpu_workgroup` ; mesuré |
| R-3 | OGC demande peut-être beaucoup de sous-pas (relevé arXiv 2610.09822) ; notre code réécrit peut s'écarter de celui des auteurs | écrit par nous depuis le papier ; Newton et Gaia (Apache-2.0) servent d'oracles au banc ; essai `exact_contact_never_crosses` ; si le coût est trop haut, contact exact au seul niveau `unbounded` ; repli capsules |
| R-4 | brevets mal évités (XPBD, collisionneur enveloppant) ; licence de brevet d'Apache-2.0 qui ne couvre pas un code réécrit | le conseil relit avant les lots `-solveur`, `-contact`, `-couches` (DEC-332, R-TIS-14) |
| R-8 | trop de lancements par pas | coloration commune à tous les rangs ; chemin `gpu_workgroup` ; noyau persistant mesuré (§3.10.1) |
| R-5 | couches : aucun procédé temps réel publié | règles à sens unique écrites ici ; mesurées par `bench/tissu-couches` |
| R-6 | os cuits de foule raides sous le vent | clip de foule « vent » ; montée au niveau 1 pour les figurants proches |
| R-7 | drapé de cuisson long | recuisson incrémentale ; bornes de la recette ; mesuré par `bench/tissu-cuisson` |

### 13.3 Demandes aux autres specs

| # | À | Demande |
|---|---|---|
| R-TIS-1 | `019` | le maillage de simulation d'un vêtement passe par la peau comme un maillage **non dessiné** du personnage ; ses sommets déformés (courants et précédents) vont dans la table, lus par `cloth_gather` |
| R-TIS-2 | `019` | `anim_deform` saute les plages de rendu d'un vêtement qui n'est pas en `skin_only` ; `cloth_write` est le second écrivain déclaré de ces plages (ce que `019` partie 017 prévoit déjà en mots) |
| R-TIS-3 | `019` | la décomposition au cuiseur (§3.30) accepte un cache de tissu par clip et rend des pistes d'os ajoutées pour les clips de foule (§3.24) |
| R-TIS-4 | `367` | une piste `cloth_cache` ; le régime `checkpointed` du tissu avec `ClothFilmCheckpoint` ; les champs d'instance animables par la piste de propriétés |
| R-TIS-5 | `015` | la classe `fuzz` entre dans la table des classes, déclarée par `material_fuzz` |
| R-TIS-6 | `027` | ajouter US 11,270,041 et US 7,616,204 à la liste des brevets écartés du §3.17 (`002` R14) |
| R-TIS-7 | `369` | le groupe `characters` reçoit les réglages du §9.7 ; la catégorie de mémoire `cloth` |
| R-TIS-8 | eau de P6 | publier la surface d'eau pour les effets (hauteur et vitesse locales), lue par le tissu (§3.18) et, au besoin, par les particules |
| R-TIS-9 | `371` | au niveau `high` et au-dessus, une chevelure peut lire la surface d'un vêtement simulé du même personnage comme collisionneur (cheveux longs sur une cape) ; sans cela, elle ne lit que les capsules |
| R-TIS-10 | `018` | les attributs de sommet nommés des fichiers importés (couleurs de sommet, attributs USD) restent dans la sorte `mesh` pour le cuiseur du tissu |
| R-TIS-11 | conducteur | inscrire `t3dd_cloth`, `t3dd_cloth_cook`, `t3dd_material_fuzz` dans `tools/crates.tsv` et `16-decoupage-en-crates.md` |
| R-TIS-13 | `027` | ajouter la **capsule effilée** (deux sphères de rayons différents) à la liste des collisionneurs d'effets du §3.17 ; sans elle, le cuiseur l'approche par deux capsules |
| R-TIS-14 | conseil (DEC-332) | avant le lot `-solveur` : avis sur AVBD (variables duales et brevet US 11,270,041) ; avant le lot `-contact` : recherche d'un brevet sur OGC ; dans les deux cas, dire si la licence de brevet d'Apache-2.0 donnée par NVIDIA avec Newton (et par les auteurs avec Gaia) couvre une implémentation réécrite par nous, ou seulement leur code |
| R-TIS-12 | `019` (demande commune avec `027` et `371`) | le codec de l'animation encode les pistes de position des sommets de simulation du tissu (R-CHV-11) ; aucun second codec |

### 13.4 Ce qui n'a pas pu être vérifié

- Le contenu du code de Newton, Gaia et des démonstrations d'AVBD : seules leurs licences et les références de `SolverVBD` sont lues. JGS2 : seul le résumé est lu ; aucun code ni licence.
- Un brevet sur VBD, AVBD, OGC ou IPC : aucun trouvé, sans base de brevets filtrée.
- Le texte du brevet US 12,530,858 (titre seul).
- Les chiffres de VBD ou d'OGC hors CUDA ; le coût d'un lancement par couleur sur Metal.
- Les valeurs mesurées de tissus réels pour les préréglages (Wang et coll. 2011 : à lire au lot).
- Le format DXF-AAMA des patrons ; la licence de Marvelous Designer.
- Côté Unreal (`001` §15) : l'ordre des tâches de l'image, le vent par champ ou par vecteur, le
  sommeil d'un vêtement immobile, les tailles exactes en mémoire ; aucune mesure.
- Les chiffres des papiers : leur machine, pas la nôtre.

### 13.5 Questions pour le mainteneur

| # | Question | Options | Recommandation | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| A | Un **déformeur appris** pour le tissu | (1) aucun ici : la foule prend les os cuits ; le déformeur appris reste le module éteint de `019` (T-ANI-10, après P8) ; (2) un module de déformeur appris de tissu dès ce chantier | **(1)** : entraînement de 2 à 20 h par vêtement, robes et capes mal servies, brevet US 11,957,976 ; les os cuits donnent la foule sans entraînement | option 1, aucun déformeur appris ici |
| B | **Contact sans interpénétration** : à quels niveaux par défaut | (1) `high` et `unbounded` ; (2) tous les niveaux à partir de `medium` | **(1)** : premier poste de coût ; capsules et arrière-butée suffisent de loin ; `bench/tissu-contact` confirmera | option 1, `high` et `unbounded` |
| C | **Tailles continues** par défaut quand le corps a des poids de morphologie | (1) oui, à la cuisson ; (2) tailles nommées seulement | **(1)** : une tenue pour toute morphologie, coût en jeu d'un morph | option 1, tailles continues à la cuisson |
| D | **Contraintes dures** (coutures, épinglage, tissu quasi inextensible) | (1) pénalité raide, départ multirésolution et sous-pas d'abord ; AVBD dès l'avis favorable du conseil, demandé avant le lot `-solveur` (R-TIS-14), puis tranché par `bench/tissu-solveur` (avec JGS2) ; (2) AVBD tout de suite | **(1)** : la pénalité raide dérive sur un tissu quasi inextensible, donc AVBD sera sans doute utile ; mais il ajoute des variables duales proches du brevet XPBD, et la licence de brevet d'Apache-2.0 ne couvre peut-être pas notre code réécrit (la démonstration d'AVBD est sous MIT, sans licence de brevet) | option 1, pénalité raide d'abord ; AVBD après l'avis du conseil en brevets |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec. Ordre :

| # | Lot | Contenu | Dépend de |
|---|---|---|---|
| 1 | `tissu-et-vetements-donnees` | sortes `garment` et `outfit`, cuiseur de base (§3.6 étapes 1 à 6, 8, 9, 12), matière (§3.4), masques (§3.5), liaison (§3.7), attache (§3.8), assistant d'import | `018`, `019` validés ; R-TIS-1, R-TIS-10 accordées |
| 2 | `tissu-et-vetements-solveur` | passes du §3.10 et coloration commune (§3.10.1), pas fixe (§3.11), VBD et départ multirésolution (§3.12), énergies dont flambage, pression et attaches entre pièces (§3.13), capsules et capsules effilées (§3.14), inertie et téléportation (§3.19), écriture (§3.27), états `simulated`, `skin_only`, `asleep` (§3.20, §3.23), repli `cpu`, chemins (§3.9) | 1 ; `012`, `027` ; avis du conseil (R-TIS-14) |
| 3 | `tissu-et-vetements-contact` | contact exact (§3.15), contre soi (§3.16), dégagement | 2 ; avis du conseil (R-TIS-14) |
| 4 | `tissu-et-vetements-couches` | rangs, épaisseur cumulée, sens unique, tenue (§3.17) | 2, 3 |
| 5 | `tissu-et-vetements-vent-et-champs` | vent par sommet, traînée et portance, rafales, champs, eau (§3.18) | 2 ; `024`, `027` |
| 6 | `tissu-et-vetements-niveaux` | niveaux de simulation, transfert d'état, budget, coupure, valeurs par niveau (§3.21, §3.22, §9.7) | 2 ; `369`, `017` |
| 7 | `tissu-et-vetements-patrons` | format de patrons, lecteur GarmentCode, drapé, tailles nommées et continues (§3.25) | 3 ; `019` §3.32 |
| 8 | `tissu-et-vetements-duvet` | classe `fuzz`, tables refaites, énergie (§3.28) | `015` ; indépendant du solveur |
| 9 | `tissu-et-vetements-cache-et-film` | sorte `cloth_cache`, enregistrement, lecture, piste, régime du film (§3.26) | 2 ; `367` ; R-TIS-4, R-TIS-12 accordées |
| 10 | `tissu-et-vetements-foule` | cuisson de foule, état `baked_bones` (§3.24) | 9 ; R-TIS-3 accordée |
| 11 | `tissu-et-vetements-editeur` | panneaux du §9 « Dans l'éditeur » | 2 à 7 |
| 12 | `tissu-et-vetements-bancs` | bancs du §12.2, corpus | 2 à 10 |
| 13 | `tissu-et-vetements-rayons` | politique de réajustement (§3.29) | 2 ; tracé de rayons de P10 |

### 14.3 Lignes partagées

| Fichier | Ligne | Lot |
|---|---|---|
| `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | trois crates neuves | conducteur, avant le lot 1 |
| liste des maillages non dessinés de la peau de `019` | maillage de simulation | 1 |
| liste des écrivains de la table des sommets déformés de `019` | `cloth_write` | 2 |
| table des classes de `015` | `fuzz` | 8 |
| groupe `characters` de `369` | réglages du §9.7 | 6 |
| pistes de `367` | `cloth_cache` | 9 |
| liste des brevets de `027` §3.17 | US 11,270,041, US 7,616,204 | conducteur, à la relecture |
| liste des collisionneurs d'effets de `027` §3.17 | capsule effilée (R-TIS-13) | 2 |
