# Design — Particules et effets visuels : un langage d'effet en données, 36 octets par particule, un ordre stable sans atomiques, une transparence sans tri

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (DEC-162, DEC-173, DEC-174, DEC-199 à DEC-202, DEC-297, DEC-313, DEC-323 à DEC-352, DEC-354, DEC-358, DEC-360 appliquées ; reprise après relecture le même jour : DEC-346, DEC-349, DEC-350, DEC-351, têtes voisines à jour ; puis après le validateur global : DEC-354, DEC-360, classes d'état du film de `367`) |
| **Specs d'entrée** | `001-etude-reference.md` de ce dossier (Unreal 5.8 lu dans son source, §1 à §16) ; études `002-` à `004-` (2026-11-18) et `008-` à `010-` (mise à jour du 2026-12-18) ; études de Trillion3D `005-` à `007-` (lues en entier) ; brief `../000-presentation-du-chantier/002-chantier-animation-audio-interface.md` (ligne `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`) et `001-chantier-monde.md` |
| **Crates concernées** | neuves, toutes demandées ici : `t3dd_effects_lang` (couche 3), `t3dd_effects` (couche 4, module `effects`), `t3dd_effects_render` (couche 4, module `effects_render`), `t3dd_effects_grid` (couche 4, sous-module `effects_grid`), `t3dd_effects_fluid` (couche 4, sous-module `effects_fluid`), `t3dd_effects_cache` (couche 3), `t3dd_effects_tools` (couche 5, module `effects_tools`) ; touchées par des lots nommés, fichiers neufs seulement : `t3dd_transparency` (méthode `extinction_grid`), `t3dd_editor` (panneau « Effets »), `t3dd_export_web` (correspondance d'export) |
| **Designs dont celui-ci dépend** | validés : P1 (`core`, `ecs`, `frame`, `ordonnanceur`, `commandes`, `reglages`, `scene`), `010-carte-graphique` (P2), `012-graphe-de-rendu`, `013-shaders-et-pipelines`, `014-rendu-de-la-scene` ; brouillons voisins lus, sans recouvrement : `015-eclairage-et-matieres`, `024-ombres-ciel-et-image`, `032-image-temporelle-et-montee-en-resolution`, `017-chargement-des-assets-en-continu`, `018-registre-et-preparation-des-assets`, `P5-physique/027-physique` (tête `009`), `019-animation` (tête `009`), `020-audio` (tête `010`), `030-terrain-et-vegetation` (tête `020`) |

Sources de ce design, lues le 2026-12-18 : la spec `001` en entier (§14 à §16 compris) ; les études `002`
à `010` de ce dossier en entier ; les règles `02` à `05`, `07` à `11` ; les décisions citées ; les
designs validés de P1, `010-carte-graphique` (§3.13, §3.15, §3.16, §3.21, §3.22), `012`, `013`, `014`
(§3.9, §3.17, API) ; les brouillons `015` (parties 016 à 023), `024` (parties 008 à 019), `032` (parties 007,
008), `017` (partie 007), `018` (partie 008), `027` (parties 009, 010, 012, 016), `019` (parties 009, 016, 018,
020), `020` (parties 010, 011, 016), `030` (parties 020, 021, 027, 029) ; le dépôt `crates/` (recherche des noms `particle`,
`effect`, `effects` le 2026-12-18 : aucune crate d'effets, seulement deux libellés inertes de l'éditeur et
un essai de format de scène). Sur internet, pour ce design (DEC-313), le 2026-12-18 : Mueller, « Smolder »,
SIGGRAPH 2026 Advances (https://advances.realtimerendering.com/s2026/content/AlexanderMueller_Smolder_Siggraph26.pdf) ;
PlayStation Blog, « The VFX tech behind Saros », 2026-06-17 (https://blog.playstation.com/2026/06/17/the-vfx-tech-behind-saros-from-ngp-to-graphite/) ;
Smith et al., « Decoupled Fallback: A Portable Single-Pass GPU Scan », SPAA 2025 (https://doi.org/10.1145/3694906.3743326) ;
« WebSplatter », arXiv 2602.03207, 2026-02-03 (https://arxiv.org/abs/2602.03207 ; tri par chiffres sans
attente active). Chaque autre source porte son lien et sa date là où elle sert, ou renvoie à l'étude qui la
cite. Rien ne vient du source d'Unreal : les constats sur lui sont ceux de la spec `001`.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, le résumé, §1, les
sections tenues par les contrôles (§7, §8, §9 et « Dans l'éditeur », §11, §16) et le lien vers chaque
partie.

| Partie | Contenu |
|---|---|
| [012-exigences-existant-et-frontieres.md](012-exigences-existant-et-frontieres.md) | 2. Exigences (EX-1 à EX-28, Q-1 à Q-16, propositions de Trillion3D, décisions) ; 3.1 ce qui existe et que ce design réutilise ; 3.2 qui possède quoi ; 3.3 modules et crates ; 3.4 machines ; 3.5 table des chemins ; 3.6 face à Unreal |
| [013-langage-d-effet-et-compilation.md](013-langage-d-effet-et-compilation.md) | 3.7 le modèle d'auteur ; 3.8 modules et graphe de valeurs ; 3.9 compilation en tables ; 3.10 programmes par famille ; 3.10 bis étapes de l'auteur et grilles de voisinage ; 3.11 sans état et avec état ; 3.12 format de l'asset, validation, repli |
| [014-simulation-memoire-et-ordre.md](014-simulation-memoire-et-ordre.md) | 3.13 état de 28 octets ; 3.14 réserve et capacité calculée ; 3.15 naissance ; 3.16 pas de temps ; 3.17 compactage stable ; 3.18 bornes et comptes ; 3.19 version processeur par tranches ; 3.20 répartiteur ; 3.21 déterminisme |
| [015-evenements-collision-et-champs-du-monde.md](015-evenements-collision-et-champs-du-monde.md) | 3.22 événements sur la carte ; 3.23 retours vers le jeu et le son ; 3.23 bis canaux de données ; 3.24 contrat de collision ; 3.25 forces et champs du monde ; 3.26 éclats de la physique ; 3.27 météo proche et éclairs |
| [016-rendu-transparence-et-lumiere.md](016-rendu-transparence-et-lumiere.md) | 3.28 rendeurs ; 3.29 place dans l'image ; 3.30 transparence par grille d'extinction ; 3.31 tri seulement si demandé ; 3.32 moins de pixels ; 3.33 mouvement ; 3.34 éclairage des particules ; 3.35 lumières de particules ; 3.36 distorsion et décalques d'impact |
| [017-fumee-feu-fluides-et-caches.md](017-fumee-feu-fluides-et-caches.md) | 3.37 trois paliers de fumée ; 3.38 grilles emboîtées ; 3.39 briques décidées par la carte ; 3.40 combustion ; 3.41 rendu des volumes ; 3.42 version processeur ; 3.43 fluides d'effet ; 3.44 caches de simulation ; 3.45 planches cuites et import de volumes |
| [018-budgets-api-execution-et-memoire.md](018-budgets-api-execution-et-memoire.md) | 3.46 budget en millisecondes ; 3.47 échelle de dégradation ; 3.48 profils de mise à l'échelle ; 3.49 coût nul ; 3.50 plafonds dits ; 3.51 pas de réserve de composants ; 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire |
| [019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md) | 9. Surface de commande (détail, événements) ; Réglages ; Constantes ; 10. Stack, frontières non Rust, brevets et autres voies ; 12. Plan de tests et de mesures ; 13. Écarts, risques, demandes, questions ; 14. Découpage en lots |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Le moteur des effets : il fait naître, bouger, éclairer et dessiner des particules
(étincelles, fumée, pluie, débris, magie), simule la fumée et le feu dans des grilles, des fluides
d'effet, et rejoue des effets cuits. Tout tourne sur la carte graphique, avec une version processeur de
même résultat.

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal compile **un programme par émetteur** et exécute ses scripts par **deux moteurs qui
   divergent**. Ici, un effet est **une donnée** : quelques noyaux par famille de modules lisent ses
   tables. Le nombre de pipelines ne dépend pas du nombre d'effets. Aucun effet ne compile en jeu.
2. Unreal garde **128 à 192 octets** par particule (deux ou trois tampons, champs de 4 octets,
   mouvement stocké, copie pour le rendu). Ici, **36 octets** listes comprises, **0 octet** pour un
   effet sans état. Visé : 3 à 5 fois plus de particules à mémoire égale (banc `prep-particules-memoire`).
3. Unreal range les survivantes **au hasard** (un ajout atomique par groupe) et ne connaît leur nombre
   que par un majorant. Ici, l'ordre est **stable par construction** (sommes préfixes) : même image à
   chaque exécution, rubans sans tri, comptes et boîtes exacts calculés par la carte.
4. Unreal **trie** chaque rendeur à part, éteint par défaut, et laisse la transparence fausse entre
   effets. Ici, une **transparence sans ordre par grille d'extinction**, à nous, est active par défaut
   pour tous les effets ; aucun tri sauf demande.
5. Unreal n'a **aucun budget actif** par défaut et ne mesure pas la carte. Ici, un budget en
   millisecondes **processeur et carte**, actif, qui dégrade en quatre niveaux avant de couper, et le dit.

**Ce qui est tranché par vos réponses.** Transparence à nous inspirée d'AVBOIT, WBOIT en repli ; grilles
emboîtées, briques décidées par la carte seule, grille réduite sur processeur ; programmes par famille,
réglages en données ; 32 à 40 octets ; cache à nous sans réseau ; travail processeur par tranches ;
bornes et comptes par la carte ; contrat de collision unique ; lumières fusionnées au-delà du plafond ;
export web par dégradation et rapport (DEC-341). Ordre stable, rapide en jeu seulement s'il gagne ;
champ de distance par P10 ; `t3dd_effects*` ; positions 16 et 32 bits ; décalques sur personnages dans
`019` ; courbes de `t3dd_scene` (DEC-349). Éclairage par l'arbre de lumières de `015` (DEC-350). Aucune
technique brevetée (DEC-332).

**Ce que vous avez tranché** : les cinq questions de la première version (DEC-349) ; le partage des
lumières d'effets avec le mode exact de `015` (DEC-354). **Ce qui reste à vous** : aucune question.

## 1. Objectifs et non-objectifs

**Objectifs dans P6.**

- **Un seul langage d'effet** (modules plus graphe de valeurs, DEC-202), compilé en tables, joué par
  la carte et par le processeur avec le même résultat (DEC-297 (1), EX-1).
- **La simulation** : naissance, mouvement, forces, collision, mort, événements, retours vers le jeu
  et le son, sur la carte et par tranches sur le processeur, sous le répartiteur (DEC-173, DEC-174).
- **Le rendu** : sprites, maillages, rubans, lumières de particules, volumes ; transparence sans tri ;
  éclairage par l'arbre de lumières de `015` (`sample_lights`, DEC-350) ; mouvement et réactivité pour
  l'agrandisseur ; effets d'écran à l'ancre `screen_effects` que `024` accorde (T-EFX-22, §3.36 bis).
- **Fumée et feu en grilles** (DEC-200, DEC-341), **fluides d'effet** en sous-module éteint (DEC-202),
  **caches de simulation** à nous (DEC-341), planches cuites.
- **Budgets** actifs, quatre niveaux de détail, coût nul hors champ et à l'arrêt (DEC-297 (2), DEC-202).
- **Météo proche et éclairs** : les particules de pluie, de neige, d'éclaboussure et le ruban de
  l'éclair, que `024` laisse à ce design (`024` §3.4).
- Tout pilotable (`effects.*`), tout réglable, export web avec rapport (DEC-341, T3D-8).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| Champ météo, vent, humidité, carte du dessus, volume de cases (froxels), méthodes de transparence existantes, couche transparente, copie de la couleur de scène | `024-ombres-ciel-et-image` : ce design lit (§3.2) |
| Arbre de lumières, `sample_lights` (`shaders/lighting_sample.slang`), table des lumières, table des décalcomanies | `015-eclairage-et-matieres` : ce design y écrit ses lumières et ses décalcomanies par la carte, dans des places prises par `reserve_gpu_written` (R-PTC-3, accordée ; DEC-354) |
| Tramage de la visibilité, sections de l'image, interrupteur de vue | `014-rendu-de-la-scene` |
| Agrandisseur, réactivité tirée de la couche transparente | `032-image-temporelle-et-montee-en-resolution` |
| Noyaux de somme préfixe, de tri, de compaction ; lot indirect ; anneau de lecture ; temps de la carte ; répartiteur | `010-carte-graphique` (`t3dd_gpu_kernels`, `offload`) |
| Horloge des effets, budget de famille processeur, composant `effects.instance`, événement de présentation daté, tirage Philox | P1 (`frame` §3.17 point 3, `ecs` §3.22.5, `core` §3.16 point 2) |
| Décalques sur personnages en espace UV (T-EFX-17) | `019-animation` (DEC-349) : ce design envoie un `DecalRequest` ou `anim.decal.add` (`019` §3.35.7) |
| Physique de jeu, corps rigides, liste des collisionneurs d'effets (`physics.effects_colliders`), liste d'éclats (`destruction.fracture`) | `027-physique` (P5) ; ce design les lit (§3.24, §3.26) |
| Champ de distance de la scène | l'éclairage global de P10 (DEC-349) ; d'ici là, la profondeur à l'écran ; la source est écrite et bloquée |
| Lancer de rayons sur les effets, volumes de cinéma (T-EFX-30) | P10 |
| Réplication : seul l'événement d'effet voyage (T-EFX-27) | P9 ; ce design garantit l'effet rejoué par graine |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais un
modèle (DEC-323). Chaque choix a sa ligne « Unreal fait, nous faisons, gain, banc » au §3.6.

| Ce que le système fait mieux | Constat de la spec | Mesure qui le montrera |
|------------------------------|--------------------|------------------------|
| **36 octets par particule** listes comprises (0 sans état), contre 128 à 192 : 3 à 5 fois plus de particules à mémoire égale | PTC-F16, §7 | `prep-particules-memoire` ; `bench/particules` (particules par image à budget fixé) |
| **Pipelines indépendants du nombre d'effets** : au plus 48 pipelines d'effets (simulation et rendu) pour tout le projet ; zéro compilation en jeu | PTC-F9, PTC-F10 | `prep-effets-pipelines` ; C-3 |
| **Même image à chaque exécution**, par défaut, sans atomiques ordonnés ; rubans sans tri | PTC-F3, PTC-F11, CL-14 | `prep-compactage-stable` ; `film_run_twice_same_bits` |
| **Transparence juste entre tous les effets**, sans tri, active par défaut, sur toutes les plateformes | PTC-F7, CL-4, CL-5 | `prep-oit-particules` (erreur FLIP-image, ms) ; **C-11** |
| **Budget carte et processeur actif**, dégradation en quatre niveaux, coût nul hors champ | PTC-F6, EX-8, EX-9 | `prep-budget-effets` ; `bench/particules` ; **C-5**, **C-10** |
| **Fumée éclairée et auto-ombrée, feu en grille en jeu**, sans coupure d'éclairage à 5 000 unités | CL-17, PTC-F18 | `prep-fumee-clipmap-briques`, `prep-lumiere-particules-grille` ; **C-11** |

**C-10 et C-11 ensemble (DEC-069).** **C-10** : moins de mémoire lue par particule, aucun tri,
aucune copie pour le rendu, des lots par famille au lieu de lancements par émetteur, la simulation sur
la file asynchrone, des pixels réduits par l'aire estimée. **C-11** : transparence juste entre effets,
fumée éclairée par l'arbre de lumières de `015` et auto-ombrée, feu par combustion, mouvement écrit pour l'agrandisseur,
aucune lumière ni ombre coupée à distance. Un gain d'images obtenu en dessinant moins bien n'est pas un
gain : chaque banc de vitesse se lit avec son erreur FLIP-image.

## 2. Exigences reprises des specs

[012-exigences-existant-et-frontieres.md](012-exigences-existant-et-frontieres.md)

## 3. Architecture

[012-exigences-existant-et-frontieres.md](012-exigences-existant-et-frontieres.md) (3.1 à 3.6),
[013-langage-d-effet-et-compilation.md](013-langage-d-effet-et-compilation.md) (3.7 à 3.12),
[014-simulation-memoire-et-ordre.md](014-simulation-memoire-et-ordre.md) (3.13 à 3.21),
[015-evenements-collision-et-champs-du-monde.md](015-evenements-collision-et-champs-du-monde.md) (3.22 à 3.27),
[016-rendu-transparence-et-lumiere.md](016-rendu-transparence-et-lumiere.md) (3.28 à 3.36),
[017-fumee-feu-fluides-et-caches.md](017-fumee-feu-fluides-et-caches.md) (3.37 à 3.45),
[018-budgets-api-execution-et-memoire.md](018-budgets-api-execution-et-memoire.md) (3.46 à 3.51).

## 4. API publique

[018-budgets-api-execution-et-memoire.md](018-budgets-api-execution-et-memoire.md)

## 5. Modèle d'exécution

[018-budgets-api-execution-et-memoire.md](018-budgets-api-execution-et-memoire.md)

## 6. Mémoire

[018-budgets-api-execution-et-memoire.md](018-budgets-api-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune particule dans l'ECS ni dans la photo (T-EFX-2, `ecs` §3.22.5) ; un effet est une entité à composant `effects.instance` ; instances et réserves par poignées générationnelles ; aucun `Rc` ni `Arc` | `save_holds_no_particle` ; revue de l'API (partie 018) |
| D2 | oui | Simulation processeur par tranches de 64 particules sur les workers, vol de tâches, aucun lot fixe d'instances ; finalisation sur les workers ; pas fixe et préchauffage sur les workers (§3.19) | `cpu_slices_scale` (C-4 sur la famille `effects_sim`) ; `warmup_never_runs_on_the_conductor` |
| D3 | oui | Simulation de l'image N dans la contribution de l'image N, sur la file asynchrone quand la politique mesurée le dit ; le processeur ne prépare que des fiches de naissance ; aucune relecture de la carte dans la même image (DEC-173) | `effects_never_read_gpu_same_image` ; capture du profileur (`bench/particules`) |
| D4 | oui | Capacité calculée à la déclaration, réserve prise au chargement, aucune croissance en jeu, aucune estimation apprise (§3.14) ; arènes de tâche pour le processeur | `effects_step_allocates_nothing` (allocateur qui compte, `core`) ; `capacity_is_known_before_first_step` |
| D5 | oui | Description d'effet lue par `t3dd_reflect` à la compilation ; aucune réflexion à l'exécution sur le chemin chaud | revue ; `effect_tables_are_plain_data` |
| D6 | oui | Un effet est une donnée : noyaux par famille, préparés au chargement (`Need::ForLoad`) ; un effet neuf n'ajoute aucun pipeline (§3.10) ; les étapes de l'auteur aussi : tables jouées par deux noyaux fixes, variantes chaudes préparées au chargement (§3.10 bis) | C-3 ; `new_effect_adds_no_pipeline` ; `prep-effets-pipelines` |
| D7 | oui | Tout est piloté par la carte : naissance, simulation, compaction, arguments de dessin écrits par la carte ; un lancement par famille et par pas pour toutes les instances ; lumières et décalcomanies sans objet de scène | `draws_do_not_follow_instance_count` ; `bench/particules` (1 contre 1 000 instances) |
| D8 | oui | Toutes les passes déclarées au graphe de `012` par des crochets de section ; aucune barrière écrite à la main | revue des déclarations ; vérificateur strict de `010` en essai |
| D9 | oui | Aucun script interprété de jeu : le petit programme à pile d'une expression est une donnée d'apparence, borné et sans branche arbitraire ; aucune logique de jeu dans un effet (T-NON-40) | `expression_program_is_bounded` ; revue du jeu d'instructions (§3.9) |
| D10 | oui | Un effet modifié se recompile en tables en moins d'une image de travail, en fond, sans pipeline neuf ; rechargé à chaud par la poignée de `018` | `edit_effect_reloads_without_pipeline` ; mesure du délai dans `prep-effets-pipelines` |
| D11 | non | Sans objet : un effet ne charge aucun code tiers dans l'éditeur ; la cuisson et l'import de volumes tournent dans les processus de `018` | — |
| D12 | oui | Positions relatives à une ancre en deux flottants, rendue relative à la caméra (T-MON-2) ; ré-ancrage par une passe bornée ; seul l'événement d'effet voyage sur le réseau (T-EFX-27) | `particle_far_from_origin_moves_right` (10⁷ m) ; `effect_message_size` |
| D13 | oui | Caches et volumes lus par blocs par le chargement de `017`, décodés en fond ; aucun chargement bloquant | `cache_play_never_blocks_image` |
| D14 | oui | Sept petites crates, API sans générique, traits objets aux frontières froides | C-1 ; revue |
| D15 | oui | Rien n'attend dans une image ; retours vers le jeu à retard borné, mesuré et publié ; sons d'effets triés et plafonnés (§3.23) | `feedback_latency_is_published` ; C-6 sur `bench/particules` |
| D16 | oui | Effet sans naissance ni vivante, en pause, hors champ ou sans état figé : aucun lancement, aucun envoi ; fait `effects_version` à l'interrupteur de vue (§3.49) | `still_effect_submits_nothing` ; C-5 |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `PTC-F1` parallélisme limité à l'instance | tranches de 64 particules, vol de tâches ; un gros émetteur prend tous les cœurs (§3.19) | `one_big_emitter_uses_all_workers` |
| `PTC-F2` copie et tri processeur pour le rendu | aucune copie : le rendu lit l'état ; tri seulement si demandé, toujours sur la carte (§3.31) | `cpu_effect_draws_without_copy` |
| `PTC-F3` majorant et relecture unique | comptes et boîtes exacts par la carte, retard borné et affiché ; majorant analytique côté processeur (§3.18) | `count_lag_is_bounded_and_shown` |
| `PTC-F4` trois points fixes | passes placées par leurs usages dans les sections de `014` ; aucun point fixe (§3.29) | revue du graphe compilé |
| `PTC-F5` estimation apprise, réallocations | capacité calculée, aucune réallocation en jeu (§3.14) | `capacity_is_known_before_first_step` |
| `PTC-F6` mise à l'échelle sans effet par défaut | profil par défaut actif, budget actif, vérification à chaque image par la carte (§3.46, §3.48) | `default_profile_culls_hidden_effect` |
| `PTC-F7` tri local, éteint | grille d'extinction pour tous les effets, active par défaut (§3.30) | `prep-oit-particules` |
| `PTC-F8` collisions sans contrat commun | contrat « distance et normale », quatre sources, même retard nul, hors écran jamais menteur (§3.24) | `collision_same_result_any_source` |
| `PTC-F9` un traducteur, deux exécuteurs | un jeu d'instructions, deux interprètes vérifiés égaux (§3.9) | `cpu_gpu_same_within_ulps` |
| `PTC-F10` pipelines par émetteur, attente sans délai | noyaux par famille prêts au chargement ; un effet n'attend jamais un pipeline (§3.10, §3.12) | C-3 ; `effect_never_waits_a_pipeline` |
| `PTC-F11` déterminisme partiel | ordre stable partout, tirage Philox, pas fixe ; sons triés (§3.21) | `film_run_twice_same_bits` |
| `PTC-F12` trois moteurs | un seul moteur ; le sans état est un mode du même langage (§3.11) | revue |
| `PTC-F13` retours fixes perdus sans erreur | capacité réglable, ordre défini, pertes comptées et dites (§3.23) | `feedback_overflow_is_counted` |
| `PTC-F14` gestionnaire événements × particules | gestionnaire par événement, en lot indexé (§3.22) | `event_handler_cost_is_linear` |
| `PTC-F15` un objet par particule | lumières et décalcomanies passagères dans les tables de `015` ; maillages instanciés (§3.28, §3.35, §3.36) | `particle_lights_draw_nothing` |
| `PTC-F16` mémoire gonflée | 36 octets, un seul tampon d'état, mouvement déduit (§3.13) | `prep-particules-memoire` |
| `PTC-F17` temps perdu au-delà de 0,125 s | sous-pas jusqu'à `frame.effects.max_steps_per_image`, perte dite ; sans état : aucune perte (§3.16) | `long_image_catches_up_or_says` |
| `PTC-F18` grilles denses | grilles emboîtées et briques creuses (§3.38, §3.39) | `prep-fumee-clipmap-briques` |
| `PTC-F19` sans état limité | même langage ; un effet sans état garde événements de naissance, collision analytique et courbes (§3.11) | `stateless_and_stateful_same_author_model` |
| `PTC-F20` lancer synchrone dans un script | aucune requête de scène physique depuis une particule ; collision par champs de la carte (§3.24) | revue |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.5, partie 012).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-EFX-1 moteur unique sur la carte, listes, indirect, version processeur | MUST | oui | §3.13 à §3.19 ; liste partitionnée unique (vivantes devant, libres derrière) | à mesurer ici (`prep-particules-gpu`) |
| T-EFX-2 particules hors de l'ECS | MUST | oui | §3.13 ; composant `effects.instance` de `ecs` | revue et essai |
| T-EFX-3 particule de jeu simulée deux fois | MUST | oui | §3.26 : version de jeu dans le code du jeu, version visuelle ici | conçu |
| T-EFX-4 contrat de collision unique | MUST | oui | §3.24 | à mesurer ici (`prep-collision-effets`) ; rayons conçus |
| T-EFX-5 trois chemins de rendu | MUST | oui | §3.32 : sprites tramés, calcul pour l'infime, résolution choisie par l'aire | à mesurer ici (`prep-rendu-adaptatif`) |
| T-EFX-6 transparence sans ordre | MUST | oui | §3.30 : grille d'extinction à nous (DEC-341), WBOIT en repli | à mesurer ici (`prep-oit-particules`) |
| T-EFX-7 masque et vecteur de mouvement | MUST | oui | §3.33 | à mesurer (B1 de `032`) |
| T-EFX-8 distorsion | SHOULD | oui | §3.36 | conçu, à mesurer |
| T-EFX-9 éclairage des particules par l'éclairage commun | MUST | oui | §3.34 : `sample_lights` sur l'arbre de `015` (DEC-350), la grille n'existant plus | à mesurer ici (`prep-lumiere-particules-grille`) |
| T-EFX-10 lumières d'effets fusionnées | SHOULD | oui | §3.35 | à mesurer ici |
| T-EFX-11, T-EFX-12 fumée en trois paliers, grille creuse décidée par la carte | MUST | oui | §3.37 à §3.42 | à mesurer ici (`prep-fumee-clipmap-briques`) |
| T-EFX-13 explosions héros précalculées | SHOULD | oui | §3.44 (caches) | conçu |
| T-EFX-14 fluides MLS-MPM éteints | SHOULD | oui | §3.43 | à mesurer ici (`prep-fluide-mpm`, `prep-mpm-virgule-fixe`) |
| T-EFX-15 éclairage neuronal | NICE | non | piste hors chemin principal (DEC-202, T-NON-39) | — |
| T-EFX-16, T-EFX-17 décalques | MUST | pour sa part | décalques d'impact dans la table des décalcomanies de `015` (§3.36) ; UV sur personnages : `019` (DEC-349) | conçu |
| T-EFX-18 rubans en calcul | SHOULD | oui | §3.28 : ordre stable, aucun tri ; transport parallèle | à mesurer (mire de ruban) |
| T-EFX-19 éclats de destruction | MUST | oui | §3.26 | conçu (attend `027`) |
| T-EFX-20 météo en trois étages | MUST | pour sa part | §3.27 : étages 2 et 3 (particules) ; étage 1 et carte du dessus : `024` | à mesurer (`prep-meteo`) |
| T-EFX-21 éclairs | SHOULD | oui | §3.27 | conçu |
| T-EFX-22 effets d'écran | SHOULD | oui | §3.36 bis : passes à l'ancre `screen_effects` de `024` (accordée) | conçu |
| T-EFX-23 modules plus graphe de valeurs | MUST | oui | §3.7, §3.8 ; compilés en tables, jamais en image | essai C-3 |
| T-EFX-24 budget en ms, quatre niveaux | MUST | oui | §3.46, §3.47 | à mesurer ici (`prep-budget-effets`) |
| T-EFX-25 déterminisme, graine, pas fixe | MUST | oui | §3.21 ; `t3dd_math::draw` | essai |
| T-EFX-26 film identique au bit près | MUST | oui | §3.21 : ordre stable par défaut | essai |
| T-EFX-27 réseau par événement | MUST | oui | §3.21 ; module absent du serveur | essai de build |
| T-EFX-28 table des chemins par effet | MUST | oui | §3.5 | essai `every_path_has_a_state` |
| T-EFX-29 effets de fond | SHOULD | oui | §3.20 : `GpuJob` de `offload` | conçu |
| T-EFX-30 rayons sur les effets | NICE | plus tard (P10) | source « rayons » du contrat écrite et bloquée (§3.24) | conçu |
| T-PHY-9 physique d'effets sur la carte | MUST | oui | §3.20, §3.43 | à mesurer |
| T-RND-4, T-RND-17, T-RND-27 | MUST, SHOULD | lus | arbre de lumières de `015`, transparence de `024`, décalcomanies de `015` | chez eux |
| T-MON-2, T-MON-13 | MUST | oui | ancre en deux flottants ; vent et météo lus | essai |

### État de l'art

Règle : DEC-070, DEC-313. Les études `008` à `010` ont fait la recherche le 2026-12-18 ; ce design la
reprend et l'a complétée le même jour (lignes marquées ★).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Transparence voxélisée par extinction, sortie anticipée « transmittance nulle » | Drobot, AVBOIT, SIGGRAPH 2025 ; chiffres lus dans `010` §22 : 4,967 ms contre 4,4 ms sans transparence sans ordre (PS5, 4K) | +13 % au plus du coût des dessins translucides pour une transparence juste | oui, voie à nous (§3.30, DEC-341) | `prep-oit-particules` |
| Simulation de particules sur la file asynchrone | Hammer et Lazarek, GDC 2026, `008` §15 | recouvrement avec la géométrie : la simulation sort du chemin critique | oui (§3.29) | `bench/particules` (avec et sans asynchrone) |
| Programmes par famille, expressions en données | Feller, GPC 2025 : 6 787 pipelines, 761 Mo, 30 min, `009` §17 | zéro compilation en jeu ; démarrage plus court | oui (§3.10) | `prep-effets-pipelines` |
| Tri par chiffres sans attente active entre blocs | `009` §16.2 ; ★ « WebSplatter », arXiv 2602.03207, 2026-02-03 | portable sur Apple, Mali, Adreno, web | oui, quand un tri est demandé (§3.31) | `prep-tri-gpu-apple` |
| ★ Somme préfixe en une passe sans garantie de progression | ★ « Decoupled Fallback », SPAA 2025, https://doi.org/10.1145/3694906.3743326 : au moins 30 % plus rapide que « réduire puis sommer » sur M1 Max et M3 | compaction stable moins chère | demandé à `010` (R-PTC-5) | `prep-compactage-stable` |
| Grilles emboîtées, nombre de Courant entier, multigrille | Lewin, Vaporwave, GPC 2025 : 1 ms pour 64×64×32×3, `009` §18 | fumée autour du joueur en jeu | oui (§3.38) | `prep-fumee-clipmap-briques` |
| Combustion à oxygène et suie, corps noir | EmberGen 2 alpha, 2026-11-25, `009` §18.1 | feu plus réaliste | oui, quatre grandeurs (§3.40) | mire « feu » contre rendu de référence (C-11) |
| ★ Éclairage du volume à cadence réduite partagée dans la vague, avec bruit bleu | ★ Mueller, « Smolder », SIGGRAPH 2026 Advances (lien en tête) : environ 50 % gagnés sur une fumée dense, Xbox Series S | marche de rayon moins chère à qualité proche | oui (§3.41) | `prep-fumee-clipmap-briques` (rendu) |
| ★ Volume nourri par rastérisation de nuages de points | ★ PlayStation Blog, Saros, 2026-06-17 | particules qui suivent un maillage animé et remplissent un volume | oui : densité des particules écrite dans une grille (§3.34, §3.41) | `prep-lumiere-particules-grille` |
| Occlusion volumétrique en forme fermée | Lewin, Vaporwave, `010` §24.5 | fumée auto-ombrée sans marche de rayon | oui (§3.34) | `prep-lumiere-particules-grille` |
| Grille de lumières en cascades du monde, ambiance lue dans le volume du brouillard | Sousa, SIGGRAPH 2025, `010` §24.1, §24.2 | aucune coupure d'éclairage à distance | non pour la grille : `015` prend l'arbre (DEC-350) ; oui pour l'ambiance, lue chez `024` (§3.34) | même banc |
| Rastérisation en calcul des particules d'un pixel | blog 2020-02-11, `010` §23.2 (ancien, non vérifié sur Apple) | 31 à 350 % sur NVIDIA et AMD | oui, chemin « infime » (§3.32) | `prep-rendu-adaptatif` |
| Résolution choisie par l'aire estimée en écrans | petit moteur ouvert, `010` §23.1 | moins de pixels sur les nappes larges | oui (§3.32) | `prep-rendu-adaptatif` |
| MLS-MPM, transfert en virgule fixe | Hu et al., « A Moving Least Squares Material Point Method », ACM TOG 37(4), 2018 ; bancs publics `009` §19 | fluide d'effet déterministe | oui, sous-module éteint (§3.43) | `prep-fluide-mpm`, `prep-mpm-virgule-fixe` |
| Arrondi stochastique pour un état quantifié | Croci, Fasi, Higham et al., « Stochastic rounding: implementation, error analysis and applications », R. Soc. Open Sci. 9:211631, 2022 | positions en 16 bits sans gel des particules lentes | oui (§3.13), à mesurer | `prep-particules-memoire` |
| Compression neuronale de volumes (NeuralVDB) | ACM TOG 2024, `009` §20 | 140 fois sur des densités | non : entraînement par image (DEC-341) | — |
| Éclairage neuronal de la fumée | arXiv 2604.03748, `003` §3.7 | inconnu, chiffres contradictoires | non (DEC-202) | — |
| Graphes de travail de la carte pour les particules | ACM 2024, `009` §16.1 : aucune source pour les particules | — | non : absent de Metal, aucune preuve | — |

### Notions tirées de Trillion3D

Règle : `11-trillion3d.md`. Études `005` à `007`, lues en entier. Ce qui vient du moteur tiers (`007`
§9.2) n'est pas repris : pas de 1/15 s, table de 128 échantillons, bornes de 5 m, restitution 0,5,
réaction par défaut des effets cachés, découpage en dix-huit modules.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Naissance tirée par la carte d'un hachage, aucune donnée par particule venue du processeur (§1.1) | retenu ; dépassé : Philox du socle, identique processeur et carte | `gpu_draw_matches_cpu_draw` |
| D-1, D-2 traînée exacte en 32 bits | retenu : intégration exacte, série sous k·dt = 0,1 | `drag_reaches_terminal_speed` (lignes k·dt de D-2 contre `f64`) |
| D-3 demi-terme de la position | retenu : intégration exacte sous accélération constante | `free_fall_two_seconds_exact` |
| D-4 précision à 10 km | dépassé : ancre en deux flottants plus position quantifiée relative | `particle_far_from_origin_moves_right` |
| D-5, D-6 avance rapide, naissances sautées | retenu ; dépassé : un effet sans état saute à coût nul | `skip_leaves_no_stale_particle`, `skip_counts_births_as_steps` |
| D-7, D-31 émetteur déplacé, rafales étalées | retenu : naissances le long du chemin ; saut sans vitesse prêtée | `teleport_lends_no_speed`, `burst_spreads_along_path` |
| D-8 séquence qui pilote l'âge | retenu : compte des remises à zéro par instance | `sequence_age_survives_restart` |
| D-9 effet à l'arrêt qui ne prend pas les changements | retenu : version de paramètres lue à chaque image | `paused_effect_takes_edit` |
| D-10 effet seul qui n'ouvre pas le monde | retenu : un geste sur un effet demande une image | `effect_command_requests_image` |
| D-11 aspect qui change caméra en marche | dépassé : vecteurs de mouvement écrits (§3.33) | mire `ghost-resolve` de `032` sur fumée |
| D-12 deux dessins qui lisent les mêmes mots | retenu : constantes par dessin | `effect_drawn_twice_reads_its_own_words` |
| D-14 ordre selon la création | dépassé : aucun tri entre effets (§3.30) | `order_independent_of_creation` |
| D-15 collision sur la taille allouée | retenu : étendue dessinée lue | `depth_collision_reads_drawn_extent` |
| D-17 vortex avant collision | retenu : ordre des familles fixé (§3.10) | `vortex_turns_velocity_before_collision` |
| D-22 intervalles mal formés | retenu : refus par nom à la validation | `malformed_range_refused_by_name` |
| D-23 listes d'ordre qui gardent leur longueur | sans objet : aucune liste d'ordre | — |
| D-24, D-25 tampons détruits sous une image ouverte | porté par `010` (retrait après le compteur) | essais de `010` |
| D-26 coût qui suit le nombre de pools | dépassé : un lancement par famille et par pas | `draws_do_not_follow_instance_count` |
| D-27, D-28 points et débits qui créent des pools | retenu : une instance garde sa réserve, capacité changée en place | `rate_edit_keeps_instance` |
| D-29 aucune lumière d'effet | dépassé (§3.35) | `particle_lights_draw_nothing` |
| D-30 maillage pris d'un modèle chargé | retenu : `MeshId` de `014` | `mesh_particle_uses_asset_mesh` |
| D-32 horloges divergentes en ralenti | retenu : l'horloge d'effet suit l'échelle du monde | `effect_clock_follows_world_scale` |
| Compte de vivantes sans attente (§5.3) | retenu ; dépassé : exact, retard borné et affiché | `count_lag_is_bounded_and_shown` |
| Un module absent ne coûte aucun travail de shader (§2.1) | retenu : un module non pris n'entre dans aucune table | `absent_module_costs_nothing` |
| Champ grisé avec sa raison (§7) | retenu dans le panneau (§9) | essai du panneau |
| Valeurs d'origine à établir (`007` §9.3) : taille 0,1 m, vie 1 s, vitesse 1 m/s | indices pour les défauts des modules neufs, à mesurer | revue des défauts au lot `particules-langage` |

### Export web

DEC-341 : dégradation automatique, plus une commande qui dit ce que l'export perd.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Sprites, sprites alignés sur la vitesse, planches, rubans, maillages | gardée | traduits vers les rendus de Trillion3D (table de `t3dd_export_web`) |
| Formes de naissance, courbes, forces | gardée | courbes à clés traduites ; un module sans équivalent est retiré et dit |
| Effets sans état | gardée | joués comme pools ordinaires |
| Événements et émetteurs enfants | perdue | enfants cuits en émetteurs à décalage de temps si la graine le permet ; sinon retirés et dits |
| Collision par champ de distance, carte du dessus, rayons | réduite | profondeur de la vue seule |
| Transparence par grille d'extinction | réduite | mélange trié de Trillion3D |
| Éclairage des particules, lumières de particules | perdue | aucune ; une lumière simple suit l'effet si l'auteur l'accepte |
| Fumée en grille, fluides | réduite | planche cuite (palier bas), ou retrait dit |
| Caches de simulation | réduite | planche cuite ou retrait |
| Budget et quatre niveaux | réduite | parts de débit par niveau de Trillion3D |
| Retours vers le jeu | perdue | dits |

La commande `effects.export.report` liste, pour chaque effet, ce qui est gardé, réduit ou perdu (partie 019).

## 9. Surface de commande

Détail, arguments, codes et événements : [019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `effects.status` | — | modules, instances par état, vivantes (exact et majorant, retard), mémoire, budget, niveaux | lecture | non | — |
| `effects.list` | filtre (asset, état, niveau) | instances | lecture | non | — |
| `effects.get` | instance | paramètres, compte, boîte, coût, niveau, source de collision | lecture | non | — |
| `effects.spawn` | asset, place, graine ?, paramètres ?, `dry_run` | instance | crée l'entité d'effet | non | `effects.instance_born` |
| `effects.stop` | instance, `finish` ou `clear` | — | arrête l'émission ; `clear` efface | oui (`clear`) | `effects.instance_finished` |
| `effects.pause`, `effects.resume` | instance | — | horloge de l'instance | non | — |
| `effects.restart`, `effects.advance` | instance ; secondes | — | remise à zéro ; avance | non | — |
| `effects.param.set`, `effects.param.get` | instance, nom, valeur | — ; valeur | paramètre | non | — |
| `effects.burst` | instance, émetteur ?, nombre | — | rafale | non | — |
| `effects.screen.play`, `effects.screen.stop` | effet d'écran, durée, force ; — | instance ; — | effet d'écran (§3.36 bis) | non | `effects.instance_born` |
| `effects.asset.compile`, `effects.asset.validate` | asset | rapport (tables, familles, erreurs nommées) | compile en fond | non | `effects.asset_compiled` |
| `effects.cost.read` | instance ou asset | µs processeur, µs carte par famille, octets | lecture | non | — |
| `effects.budget.status`, `effects.lod.force` | — ; instance, niveau ou `auto` | état ; — | force un niveau | non | `effects.budget_degraded` |
| `effects.cache.capture`, `effects.cache.play`, `effects.cache.list` | instance, intervalle, cadence ; cache | travail ; instance | capture ou rejoue | non | `effects.cache_written` |
| `effects.bake.flipbook` | asset, réglages de cuisson | travail | cuit une planche | non | `effects.bake_done` |
| `effects.collision.status` | instance ? | sources prises, bloquées, comptes | lecture | non | — |
| `effects.debug.view` | mode | — | vue de diagnostic | non | — |
| `effects.determinism.check` | instance, pas | empreintes par pas | lecture | non | — |
| `effects.export.report` | asset ou projet | gardé, réduit, perdu par effet | lecture | non | — |
| `effects.offload.status` | — | version prise par groupe d'effets | lecture | non | `effects.offload_moved` |
| `effects.channel.list`, `effects.channel.status` | — ; canal | canaux ; fiches écrites, éliminées, perdues | lecture | non | — |
| `effects.channel.write`, `effects.channel.clear` | canal, fiches ; canal | acceptées, perdues | écrit ou vide les fiches de l'image (§3.23 bis) | oui (`clear`) | `effects.channel_overflow` |
| `effects.channel.reader` | canal, asset | instance | crée l'effet lecteur d'un canal | non | `effects.instance_born` |
| `effects.stages.status` | instance | étapes, coût, voisins ignorés, octets des grilles | lecture | non | `effects.neighbors_capped` |

Rien n'est accessible seulement par le panneau. Les événements typés d'un effet vers le jeu
(`effects.event`) passent par l'abonnement de PIL-12.

### Réglages

[019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md) : environ cent
réglages `effects.*`, `transparency.extinction.*`, défauts et provenance, bornes, portée, prise d'effet
et valeur par niveau ; constantes gardées en dur et leur raison.

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Le document d'effet : émetteurs, pile de modules par étape, graphe de valeurs d'un module, courbes et dégradés, paramètres ; champ grisé avec sa raison | panneau (onglet par effet) | `t3dd_editor` (fichiers neufs) sur `t3dd_controls` | `particules-outils-et-editeur` | `effects.asset.*`, commandes d'édition de `018` |
| L'aperçu en direct : monde d'aperçu, relancer, rafale, pause, avance, graine | outil de la vue 3D | `t3dd_effects_tools` | même lot | `effects.spawn`, `effects.restart`, `effects.burst`, `effects.advance` |
| Le coût en direct par émetteur et par famille, la mémoire, le niveau, le retard des comptes | lignes d'inspecteur | `t3dd_editor` | même lot | `effects.cost.read`, `effects.get` |
| Vues de diagnostic : boîtes, comptes, niveau, source de collision, cadence d'éclairage, transmittance | vue de diagnostic | `t3dd_effects_render` | `particules-rendu` | `effects.debug.view` |
| Les canaux de données : fiches écrites, éliminées, perdues, lecteurs ; écriture d'essai | lignes d'inspecteur | `t3dd_editor` | `particules-outils-et-editeur` | `effects.channel.*` |
| Les étapes de l'auteur : domaine, itérations, corps, rayon ; coût et voisins ignorés en direct | onglet du document d'effet | `t3dd_editor` | `particules-outils-et-editeur` | commandes d'édition de `018`, `effects.stages.status` |
| Captures de cache et cuisson de planches | panneau (travaux) | `t3dd_effects_tools` | `particules-outils-et-editeur` | `effects.cache.capture`, `effects.bake.flipbook` |
| Rapport d'export web d'un effet | lignes d'inspecteur | `t3dd_editor` | `particules-export-web` | `effects.export.report` |

Le panneau ne dessine aucun champ à la main : il prend les composants de `t3dd_controls` (DEC-265).

## 10. Stack et dépendances

[019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Un programme de calcul par effet (forme d'Unreal et d'Enshrouded) | code le plus rapide par effet | 6 787 pipelines et 30 minutes de compilation dans un jeu livré (`009` §17) ; contraire à D6 et C-3 ; DEC-341 |
| Machine virtuelle générale sur la carte | un seul noyau | « trop générale » selon Enshrouded (`009` §17) ; nos familles fixes plus un petit programme à pile borné gardent la vitesse |
| Compaction par ajout atomique par groupe | une passe de moins | ordre au hasard : pas de film identique, rubans à trier ; gardée seulement si le banc montre un gain hors du bruit, en jeu, jamais en film (DEC-349) |
| Deux ou trois tampons d'état | lecture et écriture séparées | deux fois la mémoire ; la mise à jour en place par indice suffit (`009` §16.1) |
| Estimation apprise de la capacité | aucun calcul à la déclaration | pics d'allocation, avertissement tardif (PTC-F5) ; la borne se calcule |
| Tri par rendeur et par vue | ordre exact par rendeur | faux entre effets (PTC-F7) ; coûteux ; la grille d'extinction est juste sans tri |
| Liste des k fragments les plus proches par pixel, transparence par pointillé | transparence exacte en mémoire de tuile | US 9,646,412, US 2010/0188416 (DEC-341, `008` §14.3) |
| Rendu de volume par seaux de profondeur | sortie anticipée | US 10,580,198 ; notre sortie anticipée est une profondeur calculée avant le dessin (§3.41) |
| Grille creuse décidée par le processeur, ressources en tuiles | mémoire proportionnelle à la matière | US 9,940,689 ; nos briques sont décidées par la carte dans une table logicielle (§3.39) |
| FLIP ou MPM sur arbre de briques à sous-cellules | grands volumes | US 12,651,098 et US 2026/0397691 ; nous restons sur grille plate (§3.43) |
| Un composant de jeu par particule (rendeur de composants) | logique de jeu par particule | contraire à D1, D7 ; le jeu lit les retours et crée lui-même ce qu'il veut (§3.51) |
| Réserve de composants d'effet | évite de créer et détruire | sans objet : un effet est une entité et une réserve de mémoire ; rien n'est détruit en jeu (§3.51) |
| Lumière individuelle par particule sans plafond | simple | coût linéaire en nombre et en rayon (CL-16) ; fusion au-delà du plafond (DEC-341) |
| NanoVDB à l'exécution | format connu | pression de registres trop forte selon Smolder (SIGGRAPH 2026) ; lecteur en Rust sous MPL-2.0 refusé ; notre format est plus compact |
| Compression neuronale des caches | 140 fois | entraînement par image ; DEC-341 demande un format sans réseau |
| Une instance d'effet par îlot du monde pour lire un canal (forme d'Unreal) | lecture locale | instances créées et jetées en jeu ; un lecteur unique avec élimination par les vues coûte un test par fiche (§3.23 bis) |
| Listes de voisins stockées par particule | lecture plus rapide au second passage | mémoire par particule et par voisin ; la grille refaite à chaque pas suffit (§3.10 bis) |
| Étape de l'auteur compilée en programme de calcul par effet | code le plus rapide par étape | un pipeline par effet : contraire à D6 et DEC-341 ; les variantes chaudes donnent ce gain sans explosion (§3.10 bis) |
| Garder `t3dd_particles` (nom du brief) | nom du brief | le socle réserve déjà les modules `effects`, `effects_render`, `effects_tools` (`core` §3.16 point 3) ; DEC-349 retient `t3dd_effects*` |

## 12. Plan de tests et de mesures

[019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md)

## 13. Écarts, risques, questions ouvertes

[019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md)

## 14. Découpage en lots

[019-commandes-reglages-stack-tests-et-lots.md](019-commandes-reglages-stack-tests-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
