# Textures virtuelles — 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots

Index : [003-textures-virtuelles-sommaire-et-validation.md](003-textures-virtuelles-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance tierce neuve.**

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|---|---|---|---|
| liaison éparse, mise à jour des correspondances (P2, P4) | `t3dd_gpu` et ses backends (010) : offert | — | rien : 010 publie déjà `[sparse]` ; demande `R-VT-3` pour deux capacités de plus |
| encodeur BC7, BC5, BC4, ASTC 4×4 en calcul (P10) | encodeur à nous en Slang : à écrire | Betsy, `astc_encoder`, `gputex` : licences non lues, aucun ne couvre les quatre formats | quatre noyaux Slang ; étalon de qualité hors ligne de 018 (déjà présent) |
| tri, sélection, somme de préfixe sur la carte (P3) | noyaux de 333 : offerts | — | rien |
| bruit déterministe (P1) | Philox du socle, miroir Slang (lot `socle-philox-slang`) | — | rien |

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|---|---|---|---|---|---|
| aucune | — | — | — | — | — |

### Frontières non Rust

Aucune. Tout appel natif (Metal, Direct3D 12, Vulkan, file d'E/S) passe par les crates-frontière déjà
inscrites de 010 et de 017. Ce design n'écrit aucun `unsafe`.

## 12. Plan de tests et de mesures

### 12.1 Essais (unitaires et d'intégration)

| Essai | Ce qu'il prouve | Lot |
|---|---|---|
| `vt_idle_costs_nothing` | 1 000 images immobiles : zéro passe, zéro copie, zéro tâche ; reprise au mouvement (§3.19) | `textures-virtuelles-besoin` |
| `vt_off_costs_nothing` | module pris sans texture virtuelle, ou `vt.enabled = false` : aucune passe, aucune réserve | `textures-virtuelles-socle` |
| `vt_service_allocates_nothing` | aucune allocation au point de service, demandes pleines comprises (C-2) | `textures-virtuelles-residence` |
| `vt_sampling_adds_no_variant` | la recette de matière a les mêmes axes avec et sans texture virtuelle (C-3) | `textures-virtuelles-table` |
| `vt_request_answered_next_frame` | une page carte demandée à N est lue nette à N+1 | `textures-virtuelles-production-carte` |
| `vt_gpu_pages_touch_no_cpu` | aucune tâche du processeur par page produite par la carte | `textures-virtuelles-production-carte` |
| `vt_never_blocks_a_frame` | lecture lente simulée, clôture en retard : aucune attente sur un fil d'image, éditeur compris | `textures-virtuelles-disque` |
| `vt_feedback_overflow_is_reported` | capacité saturée : compteur, événement, capacité doublée, pages servies ensuite | `textures-virtuelles-besoin` |
| `vt_new_texture_never_samples_garbage` | une texture neuve n'est lue qu'après sa racine et sa table | `textures-virtuelles-socle` |
| `vt_table_fill_keeps_best_ancestor` | après liaisons et retraits au hasard (graine fixe), chaque entrée sert le meilleur ancêtre résident (INV-4) | `textures-virtuelles-table` |
| `vt_parent_never_before_child` | l'éviction ne rend jamais un parent dont un enfant est résident (INV-5) | `textures-virtuelles-residence` |
| `vt_bias_is_per_class` | une texture de classe 2 garde sa netteté quand la classe 1 sature | `textures-virtuelles-residence` |
| `vt_no_pool_scan` | aucun parcours de la réserve par image (compte des accès) | `textures-virtuelles-residence` |
| `vt_unchanged_page_not_reproduced` | sans invalidation ni période, aucune page n'est refaite ; deux exécutions donnent les mêmes octets | `textures-virtuelles-production-carte` |
| `vt_pool_resize_recreates_nothing` | changer `vt.pool.max_mib` ne recrée aucune texture ni table | `textures-virtuelles-residence` |
| `vt_hot_reload_keeps_pages` | une recette recuite remplace ses pages au fil des demandes, sans retrait global | `textures-virtuelles-disque` |
| `vt_no_space_limit` | 10 000 textures virtuelles enregistrées, toutes servies | `textures-virtuelles-socle` |
| `vt_zone_precision_at_100_km` | erreur de position de texel < 1/256 de texel à 100 km de l'origine | `textures-virtuelles-adaptative` |
| `vt_handle_reuse_is_detected` | une demande d'une génération ancienne est jetée et comptée | `textures-virtuelles-socle` |
| `vt_sparse_and_table_agree` | même texture par les deux chemins : écart FLIP sous `0,01` (hors bordure) | `textures-virtuelles-eparse` |
| `vt_adaptive_no_ping_pong` | caméra qui oscille près du seuil : aucune zone ne grandit puis ne recule plus d'une fois par `release_hold_ms` | `textures-virtuelles-adaptative` |
| `vt_settle_only_offline` | `vt.settle` dans une boucle temps réel répond `not_offline` | `textures-virtuelles-disque` |
| `vt_moving_object_fixed_camera_sharpens` | caméra fixe, objet qui approche : l'époque « transformées et déformations » bouge, les pages plus fines arrivent, l'objet devient net (§3.19) | `textures-virtuelles-besoin` |
| `vt_sparse_tile_edge_no_wrong_texels` | au bord de deux tuiles de niveaux résidents différents, aucun texel faux : la carte porte le niveau le plus grossier du voisinage (§3.7.2) | `textures-virtuelles-eparse` |
| `vt_udim_tiles_map_to_zones` | un groupe UDIM de tuiles de tailles différentes : chaque tuile est sa zone, une tuile absente sert sa couleur de repli (§3.4.1) | `textures-virtuelles-socle` |
| `vt_writer_blends_into_ground` | une primitive écrit dans le sol par son emprise ; `main_pass = never` respecté ; un écrivain qui bouge refait seulement les pages vues (§3.12.7) | `textures-virtuelles-production-carte` |
| `vt_ground_reads_count` | compte des lectures d'un pixel de sol par chemin et par filtrage, forme tassée à deux couches, contre le tableau du §3.8.5 | `textures-virtuelles-table` |

### 12.2 Bancs

Un seul banc à la fois ; jamais l'app de référence pendant un banc. Chaque chiffre publié porte
machine, commande et commit.

| Banc | Mesure | Décide ou montre | Seuil |
|---|---|---|---|
| `prep-eparse-contre-table` (T-IO-9) | ms par pixel à 120 Hz, mémoire, lectures ; textures 8K, pages de 16, 64 et 256 Kio | règle `auto` du chemin, par plateforme | le chemin éparse est pris s'il gagne en temps à mémoire égale ou moindre |
| `prep-retroaction` (T-IO-10) | coût carte et processeur du besoin, au repos et en mouvement ; images de retard ; pas `s` ; compteurs de Metal contre shader | `vt.feedback.stride_px`, `vt.feedback.source` | au repos : 0 passe, 0 octet copié ; en mouvement : ≤ 2 % du temps de la passe de matière |
| `prep-vt-reaction` | images entre le besoin et la page nette, par famille ; trajet de caméra scripté | `vt.request.max_jump` ; promesse « N+1 » | carte : 1 image ; disque : 1 image + latence de lecture de 017 ; Unreal mesuré sur le même trajet |
| `prep-vt-filtrage` | FLIP contre une image tout résident filtrée en trilinéaire ; scintillement ; ms | `vt.filter.mode` par niveau | `trilinear` : FLIP ≤ celui d'Unreal sur la même scène, sans bruit en pause |
| `prep-vt-production` | ms par page par producteur ; pages par seconde ; coût de `vt_table_update` | `vt.table.fill_max_levels`, budgets | aucune image au-delà de la cible à cause de la production |
| `prep-vt-compression` | FLIP et ms par page, par format et qualité, contre l'encodeur hors ligne de 018 | `vt.encode.quality` | `balanced` : FLIP ≤ 1,1 × l'encodeur hors ligne |
| `prep-vt-eviction` | coût de `vt_evict_select` ; pages refaites par seconde sur un trajet | `vt.pool.free_reserve_fraction`, `vt.evict.min_age_ms` | aucune page vue évincée puis redemandée dans la même seconde |
| `prep-vt-adaptative` | temps de passage d'une zone de la basse à la haute résolution en déplacement rapide ; va-et-vient | `vt.adaptive.*` | plus rapide qu'Unreal sur le même trajet |
| `prep-terrain-matiere` (030) | chemin direct contre texture virtuelle sur le sol ; lectures par pixel comptées par chemin, filtrage et niveau de rendu ; part des pixels dans la bande trilinéaire ; part des vagues incohérentes | promesse de 030 ; `vt.filter.trilinear_band` | deux à trois lectures par pixel de sol, en moyenne sur l'image, à chaque niveau de rendu ; écart du §3.8.5 chiffré |
| `prep-streaming-coupure` (017) | 99,9e centile du temps d'image à 120 Hz, module allumé et éteint | D15 | allumé ≤ éteint × 1,05 |
| `bench/scene-immobile-gpu` | C-5 avec le module actif | D16 | coût de ce module sous la résolution de l'horloge |
| `bench/rendu-avance` | temps par passe (`vt_produce`, `vt_table_update`, `vt_compact`, `vt_evict_select`) | publication du coût | — |
| `bench/cmp-textures-virtuelles` (neuf) | même scène des deux côtés (sol virtuel de 16 km², décors à textures 16K, trajet rapide) : images par seconde moyenne et 1 % le plus lent ; pixels flous par image (écart à l'image tout résident) ; mémoire de la réserve | C-10, C-11 | plancher : plus d'images par seconde qu'Unreal ; cible : le double (DEC-069) ; moins de pixels flous |

### 12.3 Mire et exemple

- **Mire `texture-detail`** (011) : sol et murs à textures très fines vus de près puis de loin ; caméra
  qui file. Elle lit `vt.stats` (pages en retard, demandes, coûts) et le scintillement du choix de
  niveau. Défauts suivis : `VTX-F1`, `VTX-F2`, `VTX-F6`, `VTX-F13b`.
- **Exemple** `examples/p10-rendu-avance` (brief) : une scène qui active le module par commande, avec
  une texture du disque de 64K × 64K, un sol produit par la carte, une couche écrite.

### 12.4 Module au choix

`vt_off_costs_nothing` prouve le coût nul. Le poids du module dans un jeu livré se mesure par le banc
de poids de 023, avec et sans lui.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief et aux règles

| Écart | Raison | Coût |
|---|---|---|
| le brief nomme le design `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` et la crate pointe `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` | les specs vivent dans `docs/specs/` | précision de la ligne de `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` et `crates/t3dd_virtual_texture/Cargo.toml` (§14.3) |
| au chemin à table, niveaux `haut` et `sans plafond`, les pixels de la bande trilinéaire lisent 4 texels de sol, au-delà des « deux à trois lectures » de 030 | filtrage exact demandé à ces niveaux (§3.8.2) | promesse de 030 gardée (DEC-264) ; part mesurée par `prep-terrain-matiere` ; question Q-VT-6 ; écart borné accepté par le mainteneur le 2026-12-19 (DEC-367, Q-VT-6) : 4 lectures sur la bande de transition du filtrage trilinéaire, niveaux `haut` et `sans plafond`, chemin à table ; la promesse de 030 reste partout ailleurs |
| la description de la crate dit encore « and sparse texture streaming » | le chemin éparse des mips entiers vit dans `t3dd_streaming` (DEC-336) ; 017 a déjà demandé ce retrait | même lot (§14.3) |

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|---|---|---|
| les compteurs de Metal ne voient pas les tuiles non liées | source `hardware` inutile sous Metal | `prep-retroaction` ; défaut `shader` |
| course rare entre liaison éparse et lecture | un second échantillon par pixel touché | carte de niveau écrite après la liaison (§3.7.2) ; compteur `sparse_retry` |
| encodeur à nous moins bon que l'hors ligne | pages produites moins fines | `prep-vt-compression` ; qualité par niveau |
| sous-groupes absents sur un appareil | plus d'écritures atomiques | repli compté ; `vt.feedback.stride_px` plus grand |
| brevets du retour d'échantillonnage (Intel) et de la carte de résidence (Microsoft) | procédé à revoir | carte entière, aucun fondu par la carte ; écriture par shader ; relecture par le conseil avant la sortie (DEC-167) |
| dilatation entière de la carte de niveau au bord des tuiles (§3.7.2) face à US 10 388 058 | procédé à revoir | le conseil en brevets relit ce point avant la sortie (DEC-167) ; la carte reste entière, sans fondu ni filtre à la lecture ; repli : chemin à table, sans carte de niveau |
| bande trilinéaire mal réglée | un saut de netteté visible entre deux niveaux | `prep-vt-filtrage` ; capture exacte en trilinéaire entier |

### 13.3 Demandes aux autres designs

Chaque demande se porte dans le texte du design visé, sur la branche du lot nommé (DEC-322).

| Demande | Design visé | Contenu | Lot qui la porte |
|---|---|---|---|
| `R-VT-1` | 017 (§3.29, partie 014) | la liaison de tuiles de `t3dd_streaming` accepte une région de tuiles d'un mip, pas seulement le mip entier ; `apply` d'un client peut enregistrer une copie vers une tuile liée dans la même soumission | `textures-virtuelles-raccords` |
| `R-VT-2` | 018 (§3.43.1, partie 015) | contenu de `vt_pages` pour les profils sans `[sparse]` (pages avec bordure) ; bit « page uniforme » et sa couleur dans l'index ; réglages `cook.texture.vt_page_texels`, `cook.texture.vt_border_texels`, `cook.texture.vt_max_size` ; une recette virtuelle n'est pas bornée par `cook.texture.max_size` ; recette « couche écrite » | `textures-virtuelles-raccords` |
| `R-VT-3` | 010 (§3.17, table des chemins) | deux capacités publiées de plus : palier des compteurs d'accès de Metal ; présence des opérations de vague ou de sous-groupe | `textures-virtuelles-raccords` |
| `R-VT-4` | 015 (§3.19) | `sample_material_texture` appelle `vt_sample` de ce design (et non « la fonction de résidence du module de P4 ») | `textures-virtuelles-raccords` |
| `R-VT-5` | 014 | une primitive peut porter le composant `VtWriter` (§3.12.7) ; `main_pass` la retire de la passe principale ; le tri de 014 accepte une liste de vues orthographiques de pages ; le journal des changements de la scène publie, pour les primitives visibles qui portent le bit « lit une texture virtuelle », le mouvement, la déformation et l'animation de sommets (époque « transformées et déformations », §3.19) | `textures-virtuelles-production-carte` |
| `R-VT-6` | 030 (§3.26) | aucune promesse changée ; le point d'entrée de composition prend la signature de §3.12.2 | `textures-virtuelles-production-carte` |
| `R-VT-7` | 365 | les vues `vt.debug.view` entrent dans la liste des surimpressions | `textures-virtuelles-editeur` |
| `R-VT-8` | 015 | nœuds du graphe de matière : « écrire dans la texture virtuelle » (normale en espace monde), « remplacer à l'écriture », « niveau écrit », « taille d'un texel écrit », « nombre de niveaux », « lire la texture virtuelle » par position du monde (§3.12.7) ; une matière qui écrit peut lire d'autres textures virtuelles | `textures-virtuelles-raccords` |
| `R-VT-9` | 018 | import d'un groupe UDIM (`nom.<1001 + u + 10 v>.ext`) en un seul asset de texture virtuelle, tuiles de tailles différentes admises, tuiles absentes permises (§3.4.1) | `textures-virtuelles-raccords` |

### 13.4 Ce qui n'a pas pu être vérifié

- La forme exacte des fonctions éparses du langage de Metal et de leur borne de niveau (étude `002`
  §8) : le lot `textures-virtuelles-eparse` la lit avant son code.
- Le comportement des compteurs d'accès de Metal sur une tuile non liée.
- Les chemins de PlayStation : non lus.
- Les licences de Betsy, `astc_encoder` et `gputex` : sans effet, aucun code n'en est repris.
- Les brevets NVIDIA de 2012 (titulaire, état) et le texte du brevet Intel US 12 412 332.
- Deux fonctions d'Unreal, non lues dans son source ni dans sa documentation publique : le cache de
  matière récent (« material cache ») et les collections de textures virtuelles. L'étude `001` ne les
  couvre pas (§15 de `001`). Le lot `textures-virtuelles-raccords` les lit ; une fonction qui manque
  ici devient une demande ou une question, jamais un retrait.
- Le palier exact des textures éparses « à placement » sous Metal 4 : la table d'Apple dit Apple8 ;
  sa note de bas de page n'a pas été lue. Le palier se lit au démarrage, donc rien ne se suppose.
- Aucun chiffre de ce design n'est une mesure de notre moteur : les seuils se confirment par les bancs
  du §12.2.

### 13.5 Questions pour le mainteneur

Chaque question a une recommandation, en premier. Le travail qui n'en dépend pas continue.

| N° | Question | Recommandation | Autres options | Tranché le 2026-12-19 (DEC-367) |
|---|---|---|---|---|
| Q-VT-1 | Une page qui arrive doit-elle se **fondre** visiblement dans l'image, sachant qu'un brevet de Microsoft (US 10 388 058, actif jusqu'en 2037) couvre le fondu porté par une carte de résidence ? | **Pas de fondu par la carte** ; l'image temporelle (032) adoucit déjà l'arrivée ; le conseil en brevets relit avant la sortie | fondu par une autre voie (horodatage d'arrivée lu par la matière), après avis du conseil | non, pas de fondu à l'arrivée d'une page |
| Q-VT-2 | Au chemin à table, quel **filtrage par défaut** aux niveaux bas ? | **stochastique avec réemploi** aux niveaux `minimal`, `bas`, `moyen` (une lecture de moins) ; trilinéaire exact au-dessus et en capture | trilinéaire exact partout (image plus stable, plus coûteux) | stochastique avec réemploi aux niveaux bas |
| Q-VT-3 | Sous Metal, employer les **compteurs d'accès** du matériel comme source du besoin ? | **non par défaut** ; le banc `prep-retroaction` décide par plateforme | oui dès qu'ils sont présents | non par défaut ; le banc décide |
| Q-VT-4 | Le module `virtual_texture` est-il **actif par défaut** dans un nouveau projet ? | **oui** : sans texture virtuelle il ne coûte rien ; avec, le sol lit trois fois moins | non : le projet le choisit | oui, module actif par défaut |
| Q-VT-5 | L'encodeur des pages produites : **le nôtre** ou un encodeur tiers après lecture de sa licence ? | **le nôtre** (quatre noyaux Slang), mesuré contre l'encodeur hors ligne | reprendre Betsy ou un autre, licence lue, comme crate tierce | l'encodeur est le nôtre, en Slang |
| Q-VT-6 | Au chemin à table, niveaux `haut` et `sans plafond`, les pixels de sol de la bande trilinéaire lisent 4 texels, pas 2 à 3 (promesse de 030, §3.8.5). Que faire ? | **Garder la bande trilinéaire étroite** (`vt.filter.trilinear_band` = 0,25) : 2 lectures hors bande, 4 dans la bande ; la moyenne de l'image se mesure par `prep-terrain-matiere` et se publie ; la promesse se lit « en moyenne par pixel » | (a) mode `stochastic` au sol à tous les niveaux : 2 lectures partout, un léger bruit en mouvement ; (b) trilinéaire entier : 4 lectures, image la plus stable, promesse non tenue à ces niveaux | écart borné accepté : 4 lectures sur la bande de transition du filtrage trilinéaire, niveaux haut et sans plafond, chemin à table ; la promesse de 030 reste partout ailleurs |

### 13.6 Décisions prises en l'absence du mainteneur (DEC-090)

Aucune : les choix qui dépendent de lui sont posés au §13.5, avec la recommandation que ce design
suit en attendant.

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec, `textures-virtuelles`. Chaque lot vit dans son arbre
de travail, sur sa branche (DEC-062).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|---|---|---|---|---|
| `textures-virtuelles-raccords` | précisions `R-VT-1` à `R-VT-4`, `R-VT-8` et `R-VT-9` dans les textes de 017, 018, 010, 015 ; lecture du cache de matière et des collections d'Unreal (§13.4) ; ligne de la crate (§14.3) | textes de ces designs ; `tools/crates.tsv` (ligne de la crate) ; `docs/regles/16-decoupage-en-crates.md` (ligne) ; `crates/t3dd_virtual_texture/Cargo.toml` | — | conformité ; relecture |
| `textures-virtuelles-socle` | module, registre, descripteurs, zones, indirection, réglages et commandes de lecture, publication à la racine | `crates/t3dd_virtual_texture/src/{lib,module,registry,zones,settings,commands}.rs` | raccords | `vt_off_costs_nothing`, `vt_no_space_limit`, `vt_new_texture_never_samples_garbage`, `vt_handle_reuse_is_detected`, `vt_udim_tiles_map_to_zones` |
| `textures-virtuelles-table` | réserves à table, atlas, table de pages, `vt_table_update`, `vt_sample` (table), filtrage | `src/table/`, `shaders/virtual_texture.slang`, `shaders/vt_table_update.slang` | socle | `vt_table_fill_keeps_best_ancestor`, `vt_sampling_adds_no_variant`, `vt_ground_reads_count`, `prep-vt-filtrage` lancé |
| `textures-virtuelles-eparse` | chemin éparse : tas, liaisons par tuile, carte de niveau, branche éparse de `vt_sample` | `src/sparse/`, `shaders/vt_sparse.slang` | table, `R-VT-1` | `vt_sparse_and_table_agree`, `vt_sparse_tile_edge_no_wrong_texels` ; `prep-eparse-contre-table` lancé |
| `textures-virtuelles-besoin` | écriture conditionnelle, vague, `vt_compact`, anneau, époques, saturation, retour matériel | `src/feedback/`, `shaders/vt_compact.slang` | table | `vt_idle_costs_nothing`, `vt_moving_object_fixed_camera_sharpens`, `vt_feedback_overflow_is_reported` ; `prep-retroaction` lancé |
| `textures-virtuelles-residence` | client de 017, marques, comptes d'enfants, liste libre, `vt_evict_select`, biais par classe | `src/residency/`, `shaders/vt_evict.slang` | besoin | `vt_service_allocates_nothing`, `vt_parent_never_before_child`, `vt_bias_is_per_class`, `vt_no_pool_scan`, `vt_pool_resize_recreates_nothing` |
| `textures-virtuelles-disque` | producteur disque, pages uniformes, erreurs, traces, `vt.settle` | `src/producers/disk.rs`, `src/trace.rs` | residence, `R-VT-2` | `vt_never_blocks_a_frame`, `vt_hot_reload_keeps_pages`, `vt_settle_only_offline` |
| `textures-virtuelles-production-carte` | `vt_produce`, producteurs calcul, dessin, procédural, couche écrite, redirection, emprises et options par primitive, invalidation par versions, encodeur | `src/producers/{gpu,draw,procedural,written,ranges}.rs`, `src/footprint.rs`, `src/invalidate.rs`, `shaders/vt_produce.slang`, `shaders/vt_encode.slang` ; précisions `R-VT-5`, `R-VT-6` | residence | `vt_request_answered_next_frame`, `vt_gpu_pages_touch_no_cpu`, `vt_unchanged_page_not_reproduced`, `vt_writer_blends_into_ground` ; `prep-vt-compression`, `prep-vt-production` lancés |
| `textures-virtuelles-adaptative` | zones à résolution variable, remappage, libération à deux seuils | `src/adaptive.rs`, `shaders/vt_remap.slang` | production-carte | `vt_adaptive_no_ping_pong`, `vt_zone_precision_at_100_km` ; `prep-vt-adaptative` lancé |
| `textures-virtuelles-editeur` | panneau, inspecteur, vues de diagnostic, remplacement de la ligne d'essai `world.texture_pool` ; précision `R-VT-7` | fichiers du panneau dans `t3dd_editor` ; `sample_data.rs` (la ligne) | socle, besoin | essais de l'éditeur (DEC-265) ; réglages suivis par l'éditeur |
| `textures-virtuelles-bancs` | bancs du §12.2 neufs, mire `texture-detail`, exemple | `bench/prep-vt-*`, `bench/cmp-textures-virtuelles`, partie de `examples/p10-rendu-avance` | tous | bancs lancés, rapport de mesures |

### 14.1 Ordre

`raccords` → `socle` → `table` → (`eparse` ‖ `besoin`) → `residence` → (`disque` ‖
`production-carte`) → `adaptative` → `bancs` ; `editeur` dès `besoin` fusionné.

### 14.2 Ce que les lots ne font pas

Aucun lot ne touche la composition du sol (030), la lecture des blocs (017) ni le format du conteneur
(018) au-delà des précisions demandées.

### 14.3 Lignes partagées

| Fichier | Ligne | Changement |
|---|---|---|
| `tools/crates.tsv` | `t3dd_virtual_texture` | colonne design : `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` ; description : « Virtual texturing: sparse and page-table paths, zones, GPU page production. » |
| `docs/regles/16-decoupage-en-crates.md` | `t3dd_virtual_texture` | même design, même description |
| `crates/t3dd_virtual_texture/Cargo.toml` | `design =`, `description =` | idem |
