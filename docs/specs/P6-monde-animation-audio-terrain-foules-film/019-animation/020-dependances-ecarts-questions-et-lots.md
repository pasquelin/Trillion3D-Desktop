# Animation — 10. Stack et dépendances … 13. Écarts, risques, questions … 14. Découpage en lots
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

## 10. Stack et dépendances

**Aucune dépendance tierce nouvelle dans le jeu livré.** Le moteur d'animation est écrit en Rust sûr,
sur les crates du socle ; les bibliothèques citées sont des **étalons de banc** ou des **outils du
cuiseur**, jamais liées au jeu (DEC-179, DEC-332).

| Besoin du moteur (et le chantier où il arrive) | Notre code (retenu) | ACL 2.2 (C++, MIT) | ozz-animation (C++ MIT ; portage Rust MPL-2.0) | marrow (C11, MIT) | Si cela manque : ce que coûte de le compléter |
|------------------------------------------------|---------------------|--------------------|-----------------------------------------------|-------------------|-----------------------------------------------|
| codec de clips à accès direct (P6) | **écrit** (DEC-179) | offert ; étalon | offert | offert (format propre) | — |
| décodeur sur la carte, même format (P6) | **écrit** (Slang) | absent (« décompression CUDA » en souhait du jalon 3.0, étude 006 §14.3) | absent | absent (cuit en textures) | un décodeur de plus pour ACL ; impossible pour les autres |
| lots SIMD de personnages (P6) | **écrit** sur `t3dd_math` | absent (un clip à la fois) | partiel (SoA par 4) | offert | — |
| programme compilé, transitions, événements, courbes (P6) | **écrit** | absent | partiel | partiel | — |
| solveurs, visage, recherche (P6) | **écrits** | absent | deux os et visée | IK simple | — |
| licence admise, Rust sûr | **oui** | C++ : crate-frontière (DEC-083) | portage MPL-2.0 : **refusé** (DEC-061, T-NON-18) | C : crate-frontière | — |

**Retenu : notre code.** Ce que changer toucherait : le contenu de `t3dd_animation` et de
`t3dd_animation_cook` ; les formats sont à nous et versionnés.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| aucune dépendance tierce directe dans `t3dd_animation*` | — | — | — | celles du socle déjà admises (`t3dd_math` enveloppe ses bibliothèques ; `t3dd_collections` porte `blake3` et `hashbrown`) | admise |
| zstd (décodeur, archive des clips) | celui que choisit `017` par banc (DEC-329, DEC-336) | — | selon le choix de `017` | contrôlées par `017` | admise par `017` |
| ACL | 2.2.0 (2026-12-10) | — | MIT | RTM 2.4.0 (MIT), sjson-cpp (MIT), notes de version lues le 2026-12-18 | **banc seulement** (`bench/prep-anim-codec`), jamais dans le jeu |
| OpenRigLogic | dépôt créé le 2026-06-05 | — | MIT (étude 007 §15.2), **à relire avant l'importeur** (DEC-339) | à relire | outil du cuiseur, option éteinte ; comparateur de banc |
| Rhubarb Lip Sync | dernière publiée | — | MIT (étude 004 §3.7) | à relire | comparateur du cuiseur |
| Dem Bones | 2019 | — | BSD-3 (étude 006 §14.9) | Eigen (MPL-2.0 : **refusé** en dépendance) | comparateur seulement, hors du dépôt du moteur ; notre décomposition est écrite à nous |

Chaque banc qui emploie une bibliothèque tierce contrôle sa chaîne (DEC-061) ; un comparateur dont la
chaîne tire une licence hors liste blanche reste hors du banc versé (règle de DEC-338 pour petunia-zstd).

### Frontières non Rust

**Aucune crate-frontière demandée.** Aucun `unsafe` n'est prévu dans les crates de l'animation : les
séries SIMD passent par `t3dd_math` (qui enveloppe sa bibliothèque), les tampons de la carte par
`t3dd_gpu` et ses crates-frontière existantes, les shaders par la chaîne Slang de
`013-shaders-et-pipelines`. Recherche faite le 2026-12-18 (DEC-083) : un décodeur de clips, un mélange
par lots et une cinématique directe n'exigent que des tranches de flottants et des entiers : rien qui
demande `unsafe` ; un comparateur C ou C++ (ACL, marrow, OpenRigLogic, Dem Bones) reste dans un banc ou
un outil hors du jeu, lié par le pont natif du cuiseur s'il le faut (DEC-332), avec son dossier au lot
qui l'emploierait. Bibliothèques à `unsafe` interne dont ce design dépend : celles du socle (`blake3`,
`hashbrown`, la bibliothèque SIMD de `t3dd_math`), déjà admises par leurs designs.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | À quoi | Coût | Pourquoi |
|-------|--------|------|----------|
| les recherches de mouvement « à plusieurs rôles » ne sont pas dans la première version | EX-50, Q-31 | les poussées et plaquages à deux personnages attendent | DEC-335 ; la forme (lot à part, messages) est réservée |
| les modèles appris (contrôleurs, déformeur, voix vers visage) ne sont pas livrés | T-ANI-5, T-ANI-9 | seules l'interface et son repli existent | DEC-180, DEC-339 : modèles avec P8 |
| un pas de retard pour le sol des objets (pas pour le terrain) | EX-46 | erreur de hauteur du pied **à mesurer** (`prep-ik-sol`) | DEC-339 : sol lu avant le calcul |
| la foule n'a pas d'inertialisation (fondu court) | EX-19 (continuité) | un saut léger possible pour un figurant qui change vite d'allure | aucun état par os sur la carte ; un figurant proche monte au niveau 1 |
| le document de séquence et son outillage ne sont pas ici | EX-37 à EX-39, EX-43 à EX-45 | rien en P6 de ce côté tant que le séquenceur n'est pas conçu | DEC-182 ; aucun doublon (DEC-323) |
| `T-RND-12` (animation et peau en calcul sur GPU) est appliquée pour la foule, la pose affichée et la peau, pas pour la pose des héros | brief du chantier | la pose des héros reste sur le CPU | DEC-173 (aucune relecture) ; solveurs, physique et jeu ont besoin d'elle |
| `T-ANI-13` (reciblage fait au cook) : les héros reciblent aussi à l'exécution | T-ANI-13 | le coût d'un reciblage par héros reciblé | DEC-335 : reciblage mixte |

Aucune technique MUST du chantier n'est en écart du fait de ce design, hors des deux lignes `T-RND-12` et
`T-ANI-13` ci-dessus, chacune tranchée par une décision du mainteneur.

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| notre codec n'atteint pas ACL 2.2 en octets | clips plus gros | `prep-anim-codec` avant le lot du codec ; reprendre l'idée d'ACL qui manque (règle « combiner », DEC-130) |
| l'archive prédictive ne gagne pas sur zstd seul | aucun gain disque | `anim.codec.archive = auto` : elle n'est écrite que si elle gagne |
| le masque de voies coûte plus qu'un tri des lots | perte en lots hétérogènes | `prep-anim-eval-lots` ; tri des voies par état écrit comme repli |
| interpolation de 30 ou 60 Hz visible sur des gestes rapides | pose molle au combat | clips marqués « rapides » à 120 Hz (§3.7) ; `prep-anim-interp-rendu` |
| la tolérance en pixels change la pose avec la caméra | une pose de pied qui bouge quand la caméra s'éloigne | plancher en mm pour les pieds posés ; essai visuel ; la classe B seule en dépend |
| écart entre décodeur CPU et décodeur de carte | saut au passage de niveau | `cpu_gpu_decode_agree` ; inertialisation au passage |
| les brevets relevés couvrent plus que leur revendication 1 | technique à changer | le conseil de DEC-172 lit toutes les revendications avant le code des lots concernés |
| le séquenceur choisit un document qui ne reçoit pas le genre de section | double travail | demande écrite (§13.3) ; le genre de section est petit et se raccorde |
| une plateforme n'offre pas assez de mémoire partagée par groupe pour les préfixes | chemin lent | remontée par fil comme repli ; limites lues |
| la porte de requêtes de `027` ou la requête de sol de `030` arrivent après nos lots | pieds sans sol | pose animée sans correction de sol, signalée, jusqu'à leurs lots |

### 13.3 Ce que ce design demande aux autres designs

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `027-physique` (brouillon du 2026-12-18) | **toutes accordées** (sa partie 018, « Demandes de l'animation ») : (a) `RagdollBlendedPose`, écrit par `physics.collect`, lu seulement par l'animation ; (b) colonne `part_profile` de `RagdollTargets` ; (c) corps cinématiques de combat depuis `CombatBones`, composant défini par `t3dd_physics` et écrit par l'animation (DEC-360) ; (d) impulsions dans `ContactBegan`, `ContactPersisted`, `ContactHit` ; (e) la mesure de `prep-anim-physique-retard` remplace le défaut de `physics.ragdoll.near_distance_m` au lot `physique-poupees` ; le mot « ragdoll » de la ligne `t3dd_animation` de `tools/crates.tsv` est retiré par le lot `physique-squelettes` | §3.4, §3.25 |
| `015-eclairage-et-matieres` | une couche « décalque de personnage » dans la matière d'un personnage | **accordée** (sa partie 019, « La couche décalque de personnage », et partie 023) : ce design déclare la fonction Slang `character_decal_sample(instance, uv) -> DecalSample` et sa variante neutre (axe `constant` de `013`, choisie sans le module) ; `015` la lit quand le bit « reçoit les décalques de personnage » du mot 2 est levé | §3.35.7 |
| `018-registre-et-preparation-des-assets` (brouillon du 2026-12-18) | les cuiseurs de §3.11 s'inscrivent par `CookKind` dans `KindTable` ; la charge « autorité » des clips (racine, événements de classe A, os de combat) est déclarée `keep_on_platform_without(animation)` ; le cuiseur garde les pistes de racine, les tables d'événements de classe A et les os de combat dans les paquets d'un serveur (EX-24 de sa spec) ; le graphe neutre d'import porte squelette, clip, peau, formes | §3.11, §3.40, §3.45 |
| `017-chargement-des-assets-en-continu` (brouillon) | les types d'animation inscrits comme `RuntimeKind` ; un clip `prepare` par segments bornés (transcodage) | §3.44 |
| `014-rendu-de-la-scene` (validé) | rien de neuf hors de sa réserve §3.21 : la table creuse des plages de sommets déformés, le drapeau « déformé après coup », la borne de déplacement ; une ligne dans `SceneIntake` pour prendre `PoseSampleChannel` (couture) | §3.31 |
| `032-image-temporelle-et-montee-en-resolution` (brouillon) | les trois chemins de produit de matrices (§3.33 de ce design-là) rangés dans un module de shaders commun, appelable par l'inférence par lots de l'animation | **accordée** par `032` (§13.3 bis de sa partie 017 : module commun `t3dd_matmul.slang`, lot L13). **Repli écrit** : tant que ce lot n'est pas fusionné, l'inférence par lots tourne par son chemin CPU SIMD (§3.29) ; le chemin GPU est déclaré, **bloqué et visible** (`anim.status` : `learned_gpu_path = waiting_for_032`), jamais écrit en double ; les modèles n'arrivent qu'en P8, la perte en P6 est nulle | §3.29 |
| design du séquenceur (`367`, à écrire) | un registre de genres de section où l'animation inscrit « clip de squelette » ; la copie de scène d'évaluation (DEC-335) ; l'interface `RecordingSource` pour l'enregistrement de plusieurs sources ; la tête qui saute n'émet pas d'événements | §3.36, §3.37, §3.41 |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (validé) | l'évaluateur des courbes à clés, écrit une fois dans `t3dd_scene` (DEC-349) | §3.41 |
| `367-sequenceur-et-navigation` (brouillon, sa partie 012 §13.3, demande à 019) | réponse : (a) **accordée** : `t3dd_scene::curve_eval` reçoit un tick entier et une part dans `[0, 1)` (§4.10) ; (b) **accordée** : une seule réduction de clés, fonction commune de `t3dd_scene` (`reduce_keys`, métrique passée par l'appelant), écrite par le lot `animation-evaluateur-de-courbes` ; l'enregistrement des os l'appelle avec la métrique de coque (§3.37), celui des propriétés avec une métrique de valeur ; (c) **accordée** : chaque système à état de l'animation déclare sa classe : classe A `checkpointed` (`anim_authority`, `anim_combat_bones`, déformation de racine) ; classe B à état (ressorts, départs à chaud, transitions) `cosmetic`, hors photo | §3.37, §3.41, §4.10 |
| design du terrain (`030`, brouillon du 2026-12-18) | rien de neuf : `GroundQuery` en lot, un pas de retard, est déjà sa ligne `R-TV-12` ; la normale du sol dans `GroundSample` (la pente y est) | §3.21 |
| chantier P6 des PNJ et foules (à écrire) | les quatre niveaux d'IA alignés sur les quatre niveaux d'animation ; l'interface d'intentions vers `CrowdClipTable` | §3.7, §3.35.6 |
| `t3dd_math` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, validé) | le module de séries `pose_lanes` (§3.9), écrit par le lot `animation-series-de-maths` dans la crate des maths, seule source des maths | §3.9 |
| outillage de P8 | squelette et poids de peau automatiques (DEC-135) ; entraînement des modèles | §3.40, §3.29 |

### 13.4 Questions pour le mainteneur

Aucune. Les quatre questions de la passe précédente sont tranchées par DEC-349 et écrites à leur place :
courbes à clés évaluées dans `t3dd_scene` par un lot de ce design (§3.41, lot
`animation-evaluateur-de-courbes`) ; quaternions duaux actifs par défaut sur les régions détectées,
réglage pour les éteindre (§3.30, `anim.skin.dual_quat_regions`) ; pose partagée des figurants éteinte
(§3.18, `anim.crowd.phase_buckets = 0`) ; pas lointains remplacés par une ambiance de foule, proches
gardés (§3.14, §3.35.6, `anim.crowd.far_footsteps_ambience`). DEC-349 met aussi les décalques sur
personnages dans ce design (§3.35.7).

### 13.5 Ce qui n'a pas pu être vérifié

- Les chiffres d'Unreal sur ses contrôleurs appris (1 ms, 200 µs, 15 à 20 Mo) : lus par l'étude 006 en
  traduction automatique, page anglaise non relue.
- Le coût d'un humain numérique chez Unreal (700 à 800 os, 3 à 6 ms de GPU) : source secondaire.
- CurveCodec 2 : préimpression, matériel et reproduction non lus ; son gain disque n'est pas repris
  comme promesse.
- La présentation de Remedy (GDC 2024) : compte rendu tiers seulement.
- Les licences de QMF (code), ReConForM (code) et des comparateurs non lus en détail : aucun code n'en
  est pris.
- Les revendications 2 et suivantes des brevets relevés : non lues (conseil, DEC-172).
- Le guide d'AnimForge (2026-11-10) mesure sur des courbes synthétiques avec sa propre implémentation :
  ses écarts ne valent pas mesure.
- Aucun chiffre de ce design n'est une mesure de notre moteur ; chaque cible porte son banc.
- Le comportement exact des consoles (kits) : conçu sans être mesuré.
- La borne `anim.gpu.max_bones_cook` (1 024) par plateforme : à relire dans la documentation de chaque
  API avant le lot de la foule.
- La documentation d'Unreal lue le 2026-12-18 porte des pages marquées « 5.9 » (nœuds d'inertialisation
  et de « dead blending ») alors que l'étude 006 dit 5.8 « dernière version majeure de la génération 5 » :
  la numérotation exacte n'a pas été tirée au clair ; elle ne change aucun choix.

### 13.6 Réponses à ce que les designs validés attendent de l'animation

| Design | Ce qu'il attend | Réponse | Section |
|--------|-----------------|---------|---------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 (partie 009) | une classe A en colonne compacte `predicted`, temps en entiers, aucune pose complète dans la photo ; la classe B en `cosmetic` | `AnimAuthority` (128 o), `AnimParams` (80 o), `RootTravel` ; `CombatBones` (défini par `t3dd_physics`, écrit ici, DEC-360) ; tout le reste `cosmetic` | §3.4, §4.2 |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 | un PNJ de foule n'a pas d'entités attachées ; ses os vivent dans des colonnes ou des lots | niveau 2 sans entité attachée, pose sur la carte ; attaches seulement aux niveaux 0 et 1 | §3.26, §3.33 |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9 | familles à cadence et à budget, nom en un segment, budget sous `frame.family.<famille>.budget_permille`, quota relevé | `anim_authority`, `anim_levels`, `anim_pose`, `anim_solve`, `anim_match`, `anim_crowd` ; défauts posés en §3.17 | §3.6, §3.17 |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9 et A57 | publication par canal de module, interpolation à l'instant affiché | `PoseSampleChannel` ; interpolation de la pose locale à τ sur la carte | §3.31 |
| `ordonnanceur.md` §3.23 point 9 | lots de personnages : plan par groupe, version GPU déclarée | `group_by` (squelette, niveau, programme), `gpu_variant` pour le niveau 1 et la foule | §3.5, §3.17 |
| `reglages.md` §3.3 | domaine `anim.*` : classe A `simulation` et `scope = track`, classe B locale ; ni cadence ni budget de famille | table des réglages de §9 | §9 |
| `commandes.md` §9.3 | domaine réservé `anim`, forme courte | toutes les commandes sous `anim.*` | §9 |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20 | évaluateur des courbes en ticks, conversion une fois par cadence et par image ; décalage de 32 bits sur une carte sans entiers de 64 bits | évaluateur écrit une fois (question 1) ; décalage de 32 bits pour la foule | §3.41, §3.33 |
| `014-rendu-de-la-scene` §3.21 | une passe de peau déclarée au graphe avant `Geometry` ; la table creuse des plages de sommets déformés, actuels et précédents | passes de §3.31 ; plages écrites par `anim_deform` | §3.31 |
| `014-rendu-de-la-scene` §3.5 | un consommateur par appareil, nourri une fois par pas, idempotent | `PoseSampleChannel` pris par `SceneIntake`, idempotent par le numéro de pas | §3.31 |
| `020-audio` (brouillon) | un événement de pas porte le point de contact et le matériau du sol lu avant le calcul | `AnimContactRecord` après l'événement de pas | §3.14 |
| `026-particules` (brouillon, R-PTC-9) | lire l'échantillonnage d'un maillage animé et ses UV pour les naissances ; porter les décalques sur personnages (T-EFX-17, DEC-349) | sommets déformés de la table du rendu, lus sur la carte, borne cuite publiée ; décalques en espace UV par `DecalRequest` et `anim.decal.add` | §3.31, §3.35.7 |

### 13.7 Propositions à verser aux règles, après décision du mainteneur

Ce design ne touche pas les règles ; il propose, pour `docs/regles/03-techniques-de-pointe/` :

| Proposition | Contenu | Source |
|-------------|---------|--------|
| ligne `T-ANI` « courbes en trois niveaux » | nom pour les outils, identifiant de 32 bits vérifié à la cuisson, case dense par squelette | DEC-339 ; §3.13 |
| ligne `T-ANI` « événements par intervalle de pas » | messages triés, aucun perdu, fenêtres de classe A en table par tick | DEC-339 ; §3.14 |
| ligne `T-ANI` « tolérance en pixels des solveurs » | un pixel par défaut, plancher en mm, arrêt anticipé | DEC-339 ; §3.20 |
| ligne `T-ANI` « sol lu avant le calcul » | colonnes de sol, champ de hauteurs, sondes groupées | DEC-339 ; §3.21 |
| ligne `T-NON` « décodeur à sous-réseaux sélectionnés » | demande Tencent US 2026/0260388 A1 | étude 007 §15.1 |
| ligne `T-NON` « coupure de collisions d'une branche pour sortir d'une pénétration » | Lucasfilm US 8,228,336 B2 | étude 007 §15.1 |
| ligne `T-NON` « règles à poids de tenue et d'animation de foule » | Electronic Arts US 10,403,018 B1 | étude 007 §15.1 |
| ligne `T-NON` « projection puis fonction de déplacement dans un espace de mélange » | NaturalMotion US 9,652,879 B2 | étude 007 §15.1 |


### 13.8 Points à trancher par la mesure (défaut, banc, règle)

Chaque point garde son défaut jusqu'à sa mesure (règle de DEC-223). La règle dit comment la mesure
tranche ; un écart dans le bruit garde le défaut (DEC-103).

| Point | Défaut | Banc | Règle |
|-------|--------|------|-------|
| TM-A1 largeur des segments du codec | 16 échantillons | `prep-anim-codec` | la plus petite taille de corpus à erreur égale, puis le décodage le plus rapide |
| TM-A2 archive des clips | `auto` | `prep-anim-codec-disque` | écrite si elle gagne au-delà du bruit sur le corpus du projet |
| TM-A3 genre de transition par défaut | `inertial` | `prep-anim-melange` | le plus petit saut des pieds à coût comparable ; à égalité, le moins cher |
| TM-A4 tri des voies actives | masque sans tri | `prep-anim-eval-lots` | trier si le tri gagne au-delà du bruit sur des lots hétérogènes |
| TM-A5 seuils de niveau | 200, 60, 4 px | `bench/animation-foule` | erreur de pose vue sous un pixel au passage |
| TM-A6 erreur d'interpolation admise | 0,005 m | `prep-anim-interp-rendu` | la plus grande erreur invisible au test de regard ; les clips au-delà forcent 120 Hz |
| TM-A7 budgets de famille | 120, 60, 30, 60 ‰ | `prep-anim-budget` | tenir C-6 avec 1 000 personnages sur la machine de mesure ; le défaut se dit en fraction du pas, jamais d'après la machine (DEC-148) |
| TM-A8 plancher des pieds posés | 0,002 m | `prep-ik-sol` | le plus grand plancher sans glissement visible sur sol quadrillé |
| TM-A9 itérations par niveau | 12 et 4 ; corps entier 16 | `prep-ik-solveurs` | la plus petite valeur dont le résidu reste sous la tolérance dans 99 % des cas |
| TM-A10 sondes par pas | 512 | `prep-ik-sol` | assez pour que l'âge médian d'une sonde de pied posé reste d'un pas à 1 000 personnages |
| TM-A11 profondeur de bascule vers les préfixes | 30 | `prep-anim-gpu-arbre` | le croisement mesuré sur la machine ; conçu ailleurs |
| TM-A12 seaux de phase de la foule | 0, éteint (DEC-349) | `bench/animation-foule` | allumé seulement si le banc montre qu'il ne se voit pas |
| TM-A13 distance « proche » des poupées (`physics.ragdoll.near_distance_m`, réglage de `027`) | 20 m (défaut de `027`) | `prep-anim-physique-retard` | la mesure est versée à `027`, qui tranche |
| TM-A14 marge des bornes | 50 ‰ | essai des bornes | la plus petite marge sans sommet hors borne sur le corpus |
| TM-A15 seuil de poids nul | `auto` : erreur du codec / (π × portée) (§3.15) | `prep-anim-eval-lots` | la règle tient si aucun écart n'est visible ; sinon le diviseur grandit |
| TM-A16 forme des formes de visage | QMF si elle gagne | `prep-face-qmf` | octets et µs ; formes creuses simples sinon |
| TM-A17 régions de quaternions duaux détectées | actives par défaut (DEC-349) ; `anim.skin.dual_quat_regions` les éteint | `prep-skin-qualite` | seuil de torsion de la détection : la plus petite liste de régions qui garde l'écart au maillage de référence sous la tolérance |
| TM-A18 méthode de recherche | boîtes à deux niveaux | `prep-mm-recherche` | la plus rapide parmi les méthodes **exactes** |
| TM-A19 biais de continuation | 0,01 | `prep-mm-recherche` | sauts par seconde contre glissement |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062) ; deux lots ne possèdent jamais le
même fichier. Les noms commencent par `animation-` (lots de code) ou `bench-` (bancs, par l'agent de
mesures). Abréviations des chemins : `A/` = `crates/t3dd_animation/`, `S/` = `crates/t3dd_animation_solve/`,
`F/` = `crates/t3dd_animation_face/`, `M/` = `crates/t3dd_animation_match/`, `L/` =
`crates/t3dd_animation_learned/`, `C/` = `crates/t3dd_animation_cook/`, `H/` = `docs/help/en/animation/`.

**La porte du code** : aucun lot ne part avant que la tête de ce design porte `Statut : VALIDÉ` (le
contrôle de conformité refuse du code dans `t3dd_animation` avant). Chaque lot qui écrit un algorithme
refait sa recherche de l'état de l'art (DEC-313) et l'écrit dans son rapport.

### 14.1 Les coutures

Un lot n'écrit dans un fichier d'un autre lot que les **lignes nommées ici**, dites à son départ ; le
second de deux lots qui fusionnent reprend `develop` et accorde ces lignes.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules de la crate | `A/src/lib.rs` (`animation-socle`) | la ligne `mod` de ses modules |
| systèmes et familles du module | `A/src/module.rs` (`animation-socle`) | une ligne par système ou famille déclaré |
| réglages, commandes | `A/src/settings/mod.rs`, `A/src/commands/mod.rs` (`animation-socle`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers neufs |
| opérations du programme | `A/src/program/ops.rs` (`animation-programme-et-etats`) | une variante d'`AnimOpKind` et sa ligne de table |
| recettes des shaders | `A/shaders/manifest.toml` (`animation-gpu-pose-et-peau`) | ses entrées |
| contributions de passes | `A/src/gpu/passes.rs` (`animation-gpu-pose-et-peau`) | une ligne par passe ajoutée |
| cuisson par type | `C/src/lib.rs` (`animation-cuisson-codec`) | la ligne `mod` et l'inscription de son type |
| manifeste du cuiseur | `C/Cargo.toml` (`animation-cuisson-codec`) | l'option `import_openriglogic` (`animation-import-openriglogic`) |
| modules de la crate des solveurs | `S/src/lib.rs` (`animation-solveurs`) | la ligne `mod` de ses modules (`animation-sol`, `animation-reciblage`, `animation-physique-et-poupee`) |
| modules de la crate des scènes | `crates/t3dd_scene/src/lib.rs` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) | la ligne `pub mod curve_eval;` (`animation-evaluateur-de-courbes`) |
| séries des maths | `crates/t3dd_math/src/lib.rs` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | la ligne `pub mod pose_lanes;` (`animation-series-de-maths`) |
| table des crates | `tools/crates.tsv` (outillage) | la ligne de chaque crate neuve, par le lot qui la crée ; la ligne de `t3dd_animation` pointe vers la tête de ce design (`animation-socle`) |
| manifeste de l'espace de travail | `Cargo.toml` (racine) | le membre de chaque crate neuve |
| manifeste de `t3dd_animation` | `A/Cargo.toml` (`animation-socle`) | les options de compilation `crowd` (`animation-foule`) |
| prise des changements du rendu | `crates/t3dd_renderer/src/scene/intake.rs` (`rendu-L1`, couture de `014`) | une ligne d'appel : prendre `PoseSampleChannel` (`animation-gpu-pose-et-peau`) |
| section des passes du rendu | `crates/t3dd_renderer/src/view/sections.rs` (`rendu-L1`, couture de `014`) | une ligne : rang des passes de l'animation avant `Geometry`, si la contribution ne suffit pas à l'ordre (`animation-gpu-pose-et-peau`) |
| panneaux de l'éditeur | `crates/t3dd_editor/src/panels/mod.rs` (lot de l'éditeur qui le possède) | une ligne par panneau (`animation-outils-et-editeur`) |
| manuel | `H/index.md` (`animation-socle`) | un lien par page neuve |

`animation-socle` ne pose **aucun point d'accroche vide** : sans les lots suivants, le module n'a que ce
qu'il sait faire ; c'est une forme juste, pas un manque.

### 14.2 Les lots

| Lot | Contenu | Fichiers possédés | Lignes partagées (coutures) | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------------------------|-----------|----------------|
| `animation-series-de-maths` | module `pose_lanes` de `t3dd_math` (§3.9), avec l'option `deterministic` | `crates/t3dd_math/src/pose_lanes.rs`, `crates/t3dd_math/tests/pose_lanes.rs` | `crates/t3dd_math/src/lib.rs` (une ligne) | design validé | `pose_lanes_same_bits_at_any_place`, `fk_matches_scalar_reference`, `deterministic_pose_lanes_same_bits_across_architectures` ; `tools/check.sh` ; zéro valeur en dur |
| `animation-socle` | module `anim` : manifeste et bloc de module, `id`, composants de classe A et B (§4.2), `AnimViewers`, requêtes, codes d'erreur, réglages du socle, `anim.status`, `anim.character.list`, `anim.character.get` | `A/Cargo.toml`, `A/src/lib.rs`, `A/src/module.rs`, `A/src/id.rs`, `A/src/component/**`, `A/src/request.rs`, `A/src/codes.rs`, `A/src/settings/mod.rs`, `A/src/settings/core.rs`, `A/src/commands/mod.rs`, `A/src/commands/read.rs`, `A/tests/socle.rs`, `H/index.md`, `H/overview.md` | `tools/crates.tsv` (ligne de `t3dd_animation`) | design validé | `off_module_declares_nothing` (anim) ; `cosmetic_never_reaches_predicted` sur nos types ; C-8, C-9 |
| `animation-squelette-et-clip` | `SkeletonAsset`, `ClipAsset`, décodeur Rust, `PoseBatch`, `BatchStore`, `RuntimeKind` des deux types, résidence des clips | `A/src/asset/skeleton.rs`, `A/src/asset/clip.rs`, `A/src/clip/**`, `A/src/pose/**`, `A/src/store/**`, `A/src/residency.rs`, `A/tests/clip.rs` | `A/src/lib.rs` | `animation-socle`, `animation-series-de-maths` | `lod_change_rebuilds_nothing`, `clip_bounds_enclose_every_sample` (avec le lot de cuisson), décodage sélectif ; C-2 |
| `animation-cuisson-codec` | crate `t3dd_animation_cook` : encodeur du codec, archive (§3.11), bornes, contacts, os virtuels, cuisson du squelette, lecteurs du graphe neutre (§3.40), rapport d'erreur | `C/**` sauf les fichiers neufs des autres lots (`C/src/program/**`, `C/src/skin/**`, `C/src/face/**`, `C/src/match_db/**`, `C/src/retarget/**`, `C/src/record/**`, `C/src/import/openriglogic.rs`, `C/tests/openriglogic.rs`) | `tools/crates.tsv`, `Cargo.toml` (racine) | `animation-squelette-et-clip` | `cook_is_byte_identical`, `archive_round_trip_bytes`, `virtual_bones_stale_refused` |
| `animation-programme-et-etats` | programme compilé, opérations, registres, champs de mélange, états, transitions (`Inertial`, `DeadBlend`, `Crossfade`, `Custom`), actions, liens de phase, miroir, `ProgramBuilder`, lecteur TOML, cuisson des programmes | `A/src/program/**`, `A/src/transition/**`, `A/tests/program.rs`, `C/src/program/**` | `A/src/lib.rs`, `C/src/lib.rs` | `animation-cuisson-codec` | essais de §3.18.5 ; `toml_and_rust_programs_cook_alike` |
| `animation-pas-et-familles` | systèmes `anim_requests`, `anim_authority`, `anim_combat_bones`, `anim_levels`, `anim_pose`, `anim_publish` ; familles et défauts de budget ; courbes (§3.13) ; événements (§3.14) ; niveaux (§3.7) ; partage de pose ; commandes de §9.2 (hors poupée, visage) | `A/src/systems/**`, `A/src/curves/**`, `A/src/event/**`, `A/src/levels/**`, `A/src/budget/**`, `A/src/leader.rs`, `A/src/commands/act.rs`, `A/src/settings/levels.rs`, `A/tests/step.rs` | `A/src/lib.rs`, `A/src/module.rs`, `A/src/settings/mod.rs`, `A/src/commands/mod.rs` | `animation-programme-et-etats` | `class_a_identical_across_architectures`, `no_task_per_character`, `events_never_mutate_during_step`, `budget_lowers_levels_never_slows`, `anim_pose_allocates_nothing` |
| `animation-gpu-pose-et-peau` | `SkinAsset` et sa cuisson ; `PoseSampleChannel` ; passes `anim_pose_upload`, `anim_pose_resolve`, `anim_deform` ; shaders `pose`, `skeleton`, `clip_decode`, `deform` ; peau CPU de repli | `A/src/gpu/**`, `A/shaders/pose.slang`, `A/shaders/skeleton.slang`, `A/shaders/clip_decode.slang`, `A/shaders/deform.slang`, `A/shaders/manifest.toml`, `A/src/asset/skin.rs`, `A/src/skin_cpu.rs`, `C/src/skin/**`, `A/tests/gpu_skin.rs` | `crates/t3dd_renderer/src/scene/intake.rs`, `crates/t3dd_renderer/src/view/sections.rs`, `A/src/lib.rs`, `C/src/lib.rs` | `animation-pas-et-familles` ; `rendu-L1` fusionné | essais de §3.35.4 (peau) ; C-3 |
| `animation-morphs` | passe `anim_morph`, poids creux, fondu des poids | `A/src/gpu_morph/**`, `A/shaders/morph.slang`, `A/tests/morph.rs` | `A/src/gpu/passes.rs`, `A/shaders/manifest.toml` | `animation-gpu-pose-et-peau` | `morph_pass_skipped_when_weights_still`, `morph_weight_fades_out` |
| `animation-decalques` | décalques sur personnages (§3.35.7) : `DecalRequest`, passe `anim_decal`, réserve de rendus-cibles, commandes `anim.decal.*`, réglages | `A/src/decal/**`, `A/shaders/decal.slang`, `A/tests/decal.rs` | `A/src/lib.rs`, `A/src/gpu/passes.rs`, `A/shaders/manifest.toml`, `A/src/commands/mod.rs`, `A/src/settings/mod.rs` | `animation-gpu-pose-et-peau` ; la couche de matière de `015` | essais de §3.35.7 ; `prep-decalques` (partie « personnages ») |
| `animation-foule` | niveau 2 : `anim_crowd_sample`, `CrowdClipTable`, classe A de la foule, variété par graine, repli par textures cuites | `A/src/crowd/**`, `A/shaders/crowd.slang`, `A/shaders/crowd_texture.slang`, `A/tests/crowd.rs` | `A/Cargo.toml` (option `crowd`), `A/src/gpu/passes.rs`, `A/shaders/manifest.toml`, `A/src/module.rs` | `animation-gpu-pose-et-peau` | `crowd_seed_gives_same_crowd`, `crowd_never_marches_in_step`, `texture_fallback_builds_and_draws`, `gpu_limits_checked_at_cook` |
| `animation-solveurs` | crate `t3dd_animation_solve` : modèle d'objectifs, solveurs, tolérance en pixels, rig cuit, déformation de racine, retouches | `S/**` sauf `S/src/ground/**`, `S/src/retarget/**`, `S/src/ragdoll/**`, `S/src/attach.rs` | `tools/crates.tsv`, `Cargo.toml` (racine) | `animation-pas-et-familles` | essais de §3.26.1 (solveurs, rig, racine) |
| `animation-sol` | `anim_ground`, `GroundColumns`, verrouillage d'orteil | `S/src/ground/**`, `S/tests/ground.rs` | `S/src/lib.rs` | `animation-solveurs` ; les lots de `QueryGate` (`027`) et de `GroundQuery` (`030`) | `solvers_issue_no_query`, `ground_probe_budget_keeps_last_value`, `foot_lock_holds_contact_point` |
| `animation-reciblage` | `RetargetMap`, exécution, cuisson, appariement et confiance, optimisation de contacts | `S/src/retarget/**`, `C/src/retarget/**`, `S/tests/retarget.rs` | `S/src/lib.rs`, `C/src/lib.rs` | `animation-solveurs`, `animation-cuisson-codec` | `retarget_runtime_equals_cooked`, `retarget_has_no_order_coupling`, `low_confidence_chain_is_flagged` |
| `animation-physique-et-poupee` | `anim_physics_targets`, `anim_after_physics`, poupée active, attaches | `S/src/ragdoll/**`, `S/src/attach.rs`, `S/tests/ragdoll.rs` | `S/src/lib.rs`, `A/src/module.rs` | `animation-solveurs` ; les lots de poupée de `027` (`RagdollTargets`) | `near_character_sees_same_step_physics`, `far_character_sees_previous_step_physics`, `attachments_written_in_batches`, `reflexes_never_toggle_collisions` |
| `animation-visage` | crate `t3dd_animation_face` ; cuisson du visage (factorisation, quantification) ; visèmes cuits | `F/**`, `C/src/face/**` | `tools/crates.tsv`, `Cargo.toml` (racine), `C/src/lib.rs` | `animation-morphs` | essais de visage de §3.29.1 |
| `animation-import-openriglogic` | importeur facultatif (DEC-339), après relecture de la licence | `C/src/import/openriglogic.rs`, `C/tests/openriglogic.rs` | `C/Cargo.toml` (option), `C/src/lib.rs` | `animation-visage` | `openriglogic_import_off_by_default` ; avis de licence gardé |
| `animation-recherche` | crate `t3dd_animation_match` ; cuisson de la base ; version GPU déclarée | `M/**`, `C/src/match_db/**` | `tools/crates.tsv`, `Cargo.toml` (racine), `C/src/lib.rs` | `animation-pas-et-familles` | essais de recherche de §3.29.1 |
| `animation-inference-par-lots` | crate `t3dd_animation_learned` : `BatchedNetwork`, chemin CPU ; chemin GPU déclaré, bloqué et visible tant que la demande à `032` est ouverte | `L/**` | `tools/crates.tsv`, `Cargo.toml` (racine) | `animation-pas-et-familles` ; pour le chemin GPU, le lot de `032` qui range ses noyaux | `learned_batch_equals_single`, `learned_falls_back_when_module_off` |
| `animation-evaluateur-de-courbes` | l'évaluateur des courbes à clés de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, dans `t3dd_scene` (DEC-349), au tick entier et à la part dans `[0, 1)` ; la réduction de clés commune (`reduce_keys`, métrique de l'appelant), demandée par `367` | `crates/t3dd_scene/src/curve_eval/**`, `crates/t3dd_scene/tests/curve_eval.rs` | `crates/t3dd_scene/src/lib.rs` (une ligne) | — (design validé) | évaluation des genres `step`, `linear`, `hermite`, `bezier` et des bords ; ticks entiers ; banc `prep-pistes` relu |
| `animation-sequence-et-enregistrement` | genre de section « clip de squelette », opération `KeyedLayer`, compilation d'une piste (§3.41), couches, aplatir, enregistrement et réduction des clés | `A/src/sequence/**`, `A/src/record/**`, `C/src/record/**`, `A/tests/sequence.rs` | `A/src/program/ops.rs`, `A/src/commands/mod.rs`, `C/src/lib.rs` | `animation-evaluateur-de-courbes`, `animation-programme-et-etats` ; design du séquenceur validé | essais de §3.40.2 |
| `animation-outils-et-editeur` | trace, diagnostic, anneau de classe A, vues de diagnostic, panneaux de §3.42 | `A/src/debug/**`, `crates/t3dd_editor/src/panels/animation/**` | registre des panneaux de l'éditeur, `A/src/commands/mod.rs` | `animation-pas-et-familles` (et chaque lot dont il montre les données) | `debug_tools_change_nothing` ; parité des panneaux (PIL-11) |
| `animation-exemple` | `examples/p6-personnage` | `examples/p6-personnage/**` | — | lots de code de P6 qui le servent | l'exemple tourne et se pilote par le terminal |
| `bench-prep-anim-codec` | `prep-anim-codec`, `prep-anim-codec-disque` | `bench/prep-anim-codec/**` | — | `animation-cuisson-codec` | fiche, commande, résultat versé |
| `bench-prep-anim-cpu` | `prep-anim-eval-lots`, `prep-anim-melange`, `prep-anim-courbes`, `prep-anim-evenements`, `prep-anim-budget`, `prep-anim-identite` | `bench/prep-anim-cpu/**` | — | `animation-pas-et-familles` | idem |
| `bench-prep-anim-gpu` | `prep-skin-gpu`, `prep-skin-qualite`, `prep-anim-gpu-arbre`, `prep-foule-vs-textures`, `prep-anim-interp-rendu`, `prep-decalques` (partie « personnages ») | `bench/prep-anim-gpu/**` | — | `animation-foule`, `animation-decalques` | idem |
| `bench-prep-anim-solveurs` | `prep-ik-solveurs`, `prep-ik-sol`, `prep-anim-physique-retard`, `prep-poupee-trillion3d`, `prep-anim-reciblage-contacts` | `bench/prep-anim-solveurs/**` | — | `animation-sol`, `animation-reciblage`, `animation-physique-et-poupee` | idem |
| `bench-prep-anim-modules` | `prep-mm-recherche`, `prep-anim-appris-lot`, `prep-face-qmf` | `bench/prep-anim-modules/**` | — | `animation-recherche`, `animation-inference-par-lots`, `animation-visage` | idem |
| `bench-animation-foule` | banc du brief (coût par personnage, avec et sans niveaux, poids des modules) | `bench/animation-foule/**` | — | `animation-foule` | idem |
| `bench-cmp-personnages` | scène de comparaison avec Unreal (§12.5) | `bench/cmp-personnages/**` | — | `animation-foule`, `animation-sol` ; un build d'Unreal sur la machine de mesure | idem ; C-10 et C-11 publiés |

### 14.3 L'ordre

```text
animation-series-de-maths ─┐
animation-socle ───────────┴─► animation-squelette-et-clip ─► animation-cuisson-codec ─► animation-programme-et-etats
   ─► animation-pas-et-familles ─┬─► animation-gpu-pose-et-peau ─┬─► animation-morphs ─► animation-visage ─► animation-import-openriglogic
                                 │                               ├─► animation-foule
                                 │                               └─► animation-decalques
                                 ├─► animation-solveurs ─┬─► animation-sol
                                 │                       ├─► animation-reciblage
                                 │                       └─► animation-physique-et-poupee
                                 ├─► animation-recherche
                                 ├─► animation-inference-par-lots
                                 └─► animation-outils-et-editeur
animation-evaluateur-de-courbes ─► animation-sequence-et-enregistrement
```

Les lots d'une même ligne après `animation-pas-et-familles` partent **en parallèle** : leurs fichiers sont
disjoints, leurs coutures nommées. Chaque lot de code passe par la relecture complète, lancée par l'agent
qui conduit, puis par la conformité (DEC-078) ; `tools/check.sh` passe avant de rendre la main.

### 14.4 Ce que chaque lot rend

- son code, ses essais, son manuel (`H/`), en anglais (code) et en français provisoire (documentation de
  développement) ;
- son rapport : ce qui est suivi du design section par section (DEC-260), ce qui ne l'est pas et
  pourquoi, sa recherche de l'état de l'art s'il écrit un algorithme (DEC-313), ses mesures ou
  « non mesuré » ;
- pour un lot qui précise le design : la précision **écrite dans le texte de ce design**, sur sa
  branche (DEC-322) ; aucune promesse retirée sans le mainteneur (DEC-264) ;
- rien qui traîne : code mort retiré, essais finis effacés, `target/` du lot retiré après fusion
  (DEC-131).

### 14.5 Le chemin du premier personnage animé à l'écran

Le plus court chemin vers un personnage qui marche dans l'éditeur, pour montrer tôt le travail au
mainteneur : `animation-series-de-maths` et `animation-socle` (en parallèle), puis
`animation-squelette-et-clip`, `animation-cuisson-codec`, `animation-programme-et-etats`,
`animation-pas-et-familles`, `animation-gpu-pose-et-peau`. À ce point, un clip importé joue sur un
personnage, en lots, peau sur la carte, piloté par `anim.play`. Les pieds au sol (`animation-solveurs`,
`animation-sol`) et la foule (`animation-foule`) suivent en parallèle ; le visage, la recherche, la
poupée et l'inférence ensuite. Ce chemin ne saute aucune porte : il ordonne seulement les lots.
