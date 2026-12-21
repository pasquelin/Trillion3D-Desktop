# Séquenceur et film — 2. Exigences, réponses, existant, face à Unreal, brevets, défauts locaux (partie 1)
Index : [Sommaire et validation](006-sequenceur-et-film-sommaire-et-validation.md)

Conventions de cette partie. « `004` » désigne la spec de lecture d'Unreal de ce dossier
(`004-etude-reference.md`) ; « `005` » l'étude du 2026-12-18 (`005-etudes-etude-sequenceur-et-film.md`) ;
« T3D » l'étude de Trillion3D (`001-…` à `003-…`). Les exigences d'une autre source portent son préfixe :
« T3D EX-4 », « 019 EX-44 ». « Unreal » nomme l'app de référence : le concurrent à battre, jamais un modèle
(DEC-323). La navigation n'est pas ici (DEC-357) : EX-17 à EX-23 de `004` et T3D EX-24 à EX-31 vont à la
spec de navigation du chantier des PNJ.

## 2. Exigences reprises des specs

### 2.1 Exigences de la spec `004` (§14)

| Exigence | Prise en compte | Section |
|----------|-----------------|---------|
| `EX-1` temps exact à 23,976, 24, 25, 29,97, 30, 48, 50, 59,94, 60, 120 sur 24 h | instants en `RationalTime` (`core.md` §3.13, déjà validé) ; aucune image perdue ni déplacée, prouvé sur une journée par `rate_instants_exact_over_a_day` (P1) ; ce design ajoute les instants d'obturateur à une cadence fille exacte | §3.4, §3.12 |
| `EX-2` pas de débordement à 24,8 h ; plage dite | ticks en `i64` : à 24000/1001, 2⁶³ ticks valent environ 3,8 × 10¹⁷ s **[calcul]** ; la plage admise d'une séquence est bornée par `sequence.range.max_hours` (défaut 48 h) pour garder les produits croisés sous 64 bits dans le cas courant | §3.4 |
| `EX-3` point d'écriture déclaré ; une écriture tardive ne l'écrase pas en silence | système `sequence.write` placé **avant** `anim` et `physics` (DEC-357) par les contraintes d'ordre de module de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (A13.88) ; une écriture plus tardive sur un champ piloté se voit par `sequence.verify_writes` | §3.5 |
| `EX-4` événements triés, ordre stable, deux sens, aucun doublon au saut, aucun perdu à la boucle | clé d'ordre totale (instant, rang de piste aplatie, rang de clé) ; intervalle semi-ouvert ; saut muet ; boucles franchies comptées et toutes émises | §3.6 |
| `EX-5` état d'avant rendu à l'arrêt, par propriété, sans écrire le document | tampon `PriorValues` par canal piloté, rempli à la première écriture ; mode de fin `keep` ou `restore` par lecteur ; le document n'est jamais écrit (019 EX-36) | §3.5 |
| `EX-6` profondeur et cycles des sous-séquences | profondeur bornée par `sequence.subsequence.max_depth` (défaut 16) ; cycle refusé à l'édition **et** au chargement par un parcours en profondeur | §3.4 |
| `EX-7` règle de priorité mère et fille en une phrase, testée | « Pour un même champ, la piste la plus haute de la liste aplatie l'emporte en remplacement ; les additives s'ajoutent dans l'ordre de la liste » ; la liste aplatie met une sous-séquence à la place de sa section (DEC-335 Q-27) | §3.3 |
| `EX-8` chaque forme de fondu tenue ou refusée avec un message | le fondu d'un plan est une courbe de `t3dd_scene` (genres `step`, `linear`, `hermite`, `bezier`) ; un genre inconnu est refusé par `sequence.blend_kind_unknown` ; rien n'est ramené au linéaire | §3.8 |
| `EX-9` vue d'un joueur local nommé ; plusieurs vues | un plan vise une vue réglable, la première par défaut (DEC-357) ; une table des plans à l'antenne par vue | §3.8 |
| `EX-10` séquence du serveur rejouée chez les clients au même temps ; écart toléré en réglage | l'état de transport est une donnée prédite du monde (DEC-136) ; le temps de séquence est une fonction pure de cet état et du pas ; `sequence.net.max_correction_ms` borne le recalage d'un client arrivé en retard | §3.7 |
| `EX-11` rien en pause ou arrêtée ; zéro allocation | aucun système dans le graphe sans lecteur actif ; en pause, une comparaison par lecteur ; tampons réservés à la lecture | §3.5, §6 |
| `EX-12` phases coûteuses sous budget, défaut déclaré | la compilation se fait hors du pas, par la commande d'édition ; l'arrivée d'objets apportés passe par la projection de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` sous `sequence.spawn.budget_per_step_us` | §3.3, §3.5 |
| `EX-13` film sans l'historique du jeu ; même instant, même image ; effets à état préchauffés dans un historique propre | évaluation pure à l'instant sur un monde isolé (DEC-357) ; régimes d'état déclarées (DEC-358) ; passe d'état qui écrit des points de contrôle | §3.10, §3.11 |
| `EX-14` reprise sans refaire les images écrites, vérifiée | manifeste d'images, écriture par `persist` (P1), recette dans l'en-tête ; reprise à l'image (DEC-357) | §3.14 |
| `EX-15` aucun réglage forcé par variable globale ; profil de qualité propre | le travail porte ses réglages à la portée `output` de son étage (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 5) et le niveau de rendu du film (DEC-348) ; rien n'est écrit dans les réglages globaux | §3.10 |
| `EX-16` toutes les plateformes à carte graphique ; chaque sortie vidéo dit sa plateforme ; repli visible ; un chemin lancé sans fenêtre | un seul chemin : un processus de film sans fenêtre ; suites d'images partout ; vidéo par l'encodeur du système ; repli dit par `film.encoders.list` et dans le résultat du travail | §3.16 |
| `EX-24` modules au choix ; tout est commande | modules `sequence` et `film` (DEC-101) ; surface complète | §3.1, §9 |

### 2.2 Questions de la spec `004` (§14)

| Question | Réponse | Section |
|----------|---------|---------|
| `Q-1` portée | tranchée par DEC-357 : la navigation sort du dossier ; ce design couvre séquenceur et film | — |
| `Q-2` étage d'écriture | DEC-357 : avant l'animation et la physique, à un point déclaré ; après elle écrivent seulement les systèmes qui lisent ses sorties (animation, physique, caméra) | §3.5 |
| `Q-3` copie ou scène vivante | DEC-357 et DEC-335 : une copie d'évaluation ; dans l'éditeur, un monde secondaire projeté ; en jeu, le monde du jeu, jamais le document ; à l'arrêt, le mode de fin décide | §3.5 |
| `Q-4` pistes de la première version | quatre genres de piste à courbe, déjà au format de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (propriété, événement, commande datée, son) et trois genres de section (clip de squelette de 019, plan, sous-séquence) ; les objets apportés par la séquence sont des objets du document | §3.2 |
| `Q-5` profondeur et cycles | 16 par défaut, réglable ; refus à l'édition et au chargement ; coût d'exécution indépendant de la profondeur (une transformation affine par section, composée à la compilation) | §3.4 |
| `Q-6` vue d'un plan | DEC-357 : vue réglable, la première par défaut | §3.8 |
| `Q-7` ordre à instant égal | (instant, rang de piste aplatie, rang de clé) ; en arrière, l'ordre exactement inverse | §3.6 |
| `Q-8` monde isolé ; effet à état | DEC-357 : monde isolé ; DEC-358 : trois régimes (pure, à points de contrôle, en cache), un effet sans régime est refusé en film | §3.11 |
| `Q-9` reprise | DEC-357 : à l'image écrite ; mécanisme : écriture `persist`, manifeste, recette | §3.14 |
| `Q-10`, `Q-11` | navigation : hors de ce dossier (DEC-357) | — |

### 2.3 Exigences de l'étude de Trillion3D (notions, T3D §12)

| Exigence | Prise en compte | Section |
|----------|-----------------|---------|
| T3D EX-1 une horloge, pistes, plans, événements, sons, sous-séquences, squelette | une tête par lecteur ; sept genres (§3.2) | §3.2 |
| T3D EX-2 film à part, façon de le jouer à part | le document ne porte aucun réglage de lecture ; le composant `SequencePlayer` d'un objet de la scène les porte | §3.2, §3.7 |
| T3D EX-3 temps entier ; la cadence ne déplace aucune clé | ticks entiers d'une `Rate` par courbe (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) ; changer la cadence d'affichage ne touche aucune clé | §3.4 |
| T3D EX-4 saut muet ; balayage sans doublon ; règle de départ | §3.6 : la tête qui saute n'émet rien (019 §3.41) ; l'instant de départ est inclus seulement au départ, après un saut ou au tour | §3.6 |
| T3D EX-5 fin à la demande, aussi en pause | `sequence.finish` : la tête va à la fin, émet les événements du chemin, puis tient ou rend | §3.7 |
| T3D EX-6 remplacer les pistes en gardant la tête | un plan recompilé s'échange entre deux pas ; la tête reste ; aucun événement redit à l'instant courant | §3.3 |
| T3D EX-7 piste dans une fenêtre | une section a un début et une longueur ; hors de sa fenêtre elle n'écrit rien | §3.2 |
| T3D EX-8 espace de couleur explicite ; bornes à chaque image ; clé refusée sans détruire la séquence | la réflexion porte l'espace (`ColorSpace`) et les bornes ; la valeur évaluée est bornée à l'écriture ; une clé hors bornes est refusée seule à l'édition | §3.5 |
| T3D EX-10 fondu intégré ; la vue a un propriétaire ; plusieurs séquences sans se battre | table des plans par vue, priorité de lecteur, fondu par courbe | §3.8 |
| T3D EX-11 le plan ne déplace pas le contrôleur du joueur | le plan écrit la caméra de la vue, jamais le contrôleur | §3.8 |
| T3D EX-12 liaison « Joueur » sans clé par image | liaison à un rôle (`player:<n>`) résolue au départ ; les clés restent relatives au repère choisi par la liaison | §3.2 |
| T3D EX-13 corps physique cinématique le temps d'une séquence | l'écriture d'une pose sur un corps passe par la cible cinématique datée de 027 (`target_pose`) ; le type est rendu à l'arrêt | §3.5 |
| T3D EX-14 interrupteur des seules commandes du joueur | réglage du lecteur `blocks_player_input` ; il passe par le module d'entrées (une couche d'entrée suspendue), le contrôleur continue | §3.7 |
| T3D EX-15 son sur une horloge commune, sans dérive confondue | le son est daté `SequenceTime` et part à l'échantillon (020 §3.47) ; aucune resynchronisation à corriger | §3.7 |
| T3D EX-16 matière animée propre à l'objet | une piste de propriété de matière écrit la surcharge de matière de l'objet (`015`), jamais la matière partagée | §3.5 |
| T3D EX-17 démarrage après la scène montrée ; pas de second changement | `autoplay = on_world_shown` par défaut ; un changement de scène en cours refuse un lancement de plus (`sequence.scene_change_pending`) | §3.7 |
| T3D EX-18 sous-séquences, objets apportés, visée, suivi, mise au point | sous-séquences et objets apportés : oui ; visée, suivi, mise au point : contraintes de caméra du plan (§3.8), évaluées après l'écriture, dans le même système | §3.2, §3.8 |
| T3D EX-19 rien sans lecture ; zéro allocation ; banc de 200 pistes | §3.5 ; banc `bench/sequenceur-pistes` reprend le cas de 200 pistes en natif | §3.5, §12 |
| T3D EX-20 une scène ou un essai par difficulté S1 à S19 et S22 | essais nommés `t3d_s<n>_…` (§12.3) | §12 |
| T3D EX-21 tout geste est une commande ; historique borné | l'historique est celui de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`history.max_bytes`, en octets) ; un glissement fusionne (`absorb`) | §9 |
| T3D EX-22 schéma publié | les champs animables viennent de la réflexion ; `sequence.fields {entity}` les liste avec type, défaut, bornes, sens | §9 |

Questions de T3D : `Q-1` (compiler à chaque modification ou modifier en place) : compilation **par piste
touchée**, hors du pas, la tête gardée (§3.3) ; les difficultés S1, S2 et S6 disparaissent (essais
`t3d_s1_…`, `t3d_s2_…`, `t3d_s6_…`). `Q-2` (unité de temps) : rationnelle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). `Q-3` (place dans
l'ordre) : avant l'animation et la physique (DEC-357). `Q-4` (qui possède la vue) : la table des plans
par vue (§3.8). `Q-5` (corps simulé) : cible cinématique datée de 027. `Q-6` (biais) : ordre des pistes,
aucun biais entier (DEC-335 Q-27) ; profondeur 16. `Q-8` (horloge audio) : aucune correction de dérive,
le son est daté (020). `Q-9` (liaison à un acteur futur) : la liaison nomme un rôle ou un objet du
document ; elle se résout au départ de la lecture, et un rôle vide rend `sequence.binding_unresolved`
sans arrêter les autres pistes. `Q-10` (export web) : §8, « Export web ».

### 2.4 Ce que la spec d'animation (019) a laissé au séquenceur

La spec 019 dit (`010-…` §2.2) que le document de séquence, le transport, l'auto-clé, l'éditeur de
courbes, les plans et le rendu d'une séquence sont à ce design. Elle a déjà tranché le reste : un seul
outil, le clip est une section, l'évaluation se fait sur une copie, la priorité suit l'ordre des pistes
(DEC-335). Ce design ne refait rien de cela.

| Exigence de 019 | Prise en compte | Section |
|-----------------|-----------------|---------|
| 019 EX-37 transport, commandes nommées, état lisible | `sequence.play`, `pause`, `seek`, `step`, `shuttle`, `finish`, `range.set`, `marker.*` ; `sequence.status` | §3.7, §9 |
| 019 EX-38 auto-clé, portées, défauts en un seul endroit | `sequence.autokey.mode` (`off`, `key`, `track`, `all`) et `sequence.autokey.scope` (`field`, `component`, `object`) : réglages d'**utilisateur**, jamais dans le document (019 ANI-F26) | §3.9, §9 |
| 019 EX-39 interpolations, extrapolations, outils, un seul éditeur de courbes | genres et bords de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, évalués par `t3dd_scene::evaluate_curve` (DEC-349) ; outils de courbes en commandes (§9) ; **un** panneau de courbes pour tous les documents | §3.9 |
| 019 EX-43 plans en sous-séquences, échelle, boucle, coupures | genre de section `subsequence` et genre `shot` ; « plan suivant » est `sequence.shot.next` | §3.2, §3.8 |
| 019 EX-44 rendu de séquence, un seul chemin, sans fenêtre, scène non enregistrée | §3.10 : un chemin, un processus sans fenêtre ; le document non enregistré part en octets par le transport de processus, sans disque | §3.10 |
| 019 EX-45 toute action est une commande | §9 | §9 |
| 019 Q-26 rendu de séquence | au film (§3.10) | §3.10 |
| 019 Q-28 prises | une prise est une version d'une sous-séquence (DEC-335) : `sequence.take.*` choisit la version active d'une section `subsequence` | §3.2 |
| demande de 019 (§13.3) : registre de genres de section | `SectionGenreTable` : 019 y inscrit `skeletal_clip` | §3.2 |
| demande de 019 : copie de scène d'évaluation | le monde d'évaluation de l'éditeur (§3.5) | §3.5 |
| demande de 019 : `RecordingSource` | interface tenue ici ; l'enregistrement de plusieurs sources passe par elle | §3.9 |
| demande de 019 : la tête qui saute n'émet pas d'événement | règle de §3.6 | §3.6 |

### 2.5 Décisions du mainteneur reprises

| Décision | Ce qu'elle impose | Section |
|----------|-------------------|---------|
| DEC-181 | cadence rationnelle, code temporel, image par image, horloge extérieure, commandes longues reprenables : réutilisés de P1 | §3.4, §3.10 |
| DEC-182 | séquenceur et film en P6 | §1 |
| DEC-201 | identique au bit près sur une machine ; tolérance FLIP bornée entre cartes ; chemin sans atomiques ordonnés | §3.13 |
| DEC-313 | état de l'art vérifié à la date du design | §8 |
| DEC-323 | tout est sourcé ; aucun doublon ; Unreal à battre | §2.6, §2.7, §2.8 |
| DEC-332 | aucune technique brevetée ; une autre voie | §2.9 |
| DEC-335 | un outil de séquence et de clip ; clip = section ; copie d'évaluation ; priorité par ordre des pistes ; prises = versions de sous-séquence | §3.2, §3.3, §3.5 |
| DEC-339 | événements en messages triés par intervalle de pas | §3.6 |
| DEC-349 | courbes à clés évaluées dans `t3dd_scene` ; ordre stable des particules en film | §3.5, §3.11 |
| DEC-357 | navigation hors du dossier ; écriture avant animation et physique ; copie ; vue réglable, la première par défaut ; film sur monde isolé, reprise à l'image | §3.5, §3.8, §3.10, §3.14 |
| DEC-358 | aucun encodeur AV1 dans le moteur ; effet sans régime d'état refusé en film ; OpenAPV en module éteint ; EXR en ZIP, DWAB pour les aperçus | §3.11, §3.16 |
| DEC-360 | séquenceur actif par défaut dans un nouveau projet ; Vulkan Video seul sous Linux ; film permis sur iOS et Android, la perte de protection dite ; commandes sous `render.job.*`, sous-domaine cédé | §3.1, §3.17, §3.15.2, §9 |

### 2.6 Ce qui existe déjà et que ce design réutilise

Chaque ligne est lue dans le design ou dans la crate cités. Ce design ne la réécrit pas.

| Chose | Où elle est | Ce que ce design en fait |
|-------|-------------|--------------------------|
| `Rate`, `RationalTime`, `Rounding`, `Timecode`, `TimecodeFormat` | `t3dd_base` (`crates/t3dd_base/src/rate.rs`) ; `core.md` §3.13 | tous les instants ; une cadence fille se fait par `Rate::new(num × m, den)`, refusée si elle déborde |
| l'horloge `lockstep`, `sample_at`, `sample_many`, plusieurs étages de sortie, horloge extérieure | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 points 2 à 5 (`002-boucle-d-image/007-…`) | les pas de la passe d'état ; les instants d'obturateur entre deux pas gardés ; un étage de sortie par travail |
| `TimeBase`, `DateTarget::SequenceTime` | `t3dd_command` (`crates/t3dd_command/src/play.rs`) ; `commandes.md` §3.16 | une base de temps par lecteur actif ; pistes de commandes datées |
| travaux de fond, `resumable = checkpoint`, `job.progress`, `job.cancel`, `job.pause`, `job.resume` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1 (`007-commandes-et-pilotage/005-…`) | le travail de film ; aucun verbe d'annulation ni de pause à nous |
| écriture sûre `persist` (temporaire, synchronisation `full`, renommage ; `File::sync_all` fait `F_FULLFSYNC` sur Apple) | `commandes.md` §3.4.1 (`004-…`) ; `crates/t3dd_command/src/persist.rs` | chaque image et chaque ligne du manifeste ; aucune écriture de fichier à nous |
| la piste `[[object.track]]`, genres de courbe ouverts, `event`, `time_offset` et `time_scale` réservés, `load = "deferred"` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, §3.22.3 (`006-scenes-et-sauvegarde/007-…`) | le format du document de séquence, sans clé neuve |
| l'évaluateur des courbes à clés | `t3dd_scene::evaluate_curve`, lot `animation-evaluateur-de-courbes` de 019 (DEC-349) | toute évaluation de courbe ; aucun second évaluateur |
| la projection d'un document dans un monde, partielle | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15, §3.20 (`scene.projection.add`) | le monde d'évaluation de l'éditeur ; le monde isolé du film |
| les mondes secondaires et leurs pistes de simulation | lots `mondes-graphe-de-pas`, `mondes-naissances` (P1, fusionnés) | monde d'évaluation ; monde du film |
| la photo complète d'un monde, `capture_full`, `restore_full` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2 (option `full-photo`) | points de contrôle du régime `checkpointed` pour l'état rangé dans l'ECS |
| le tirage unique Philox, `t3dd_math::draw` | `core.md` §3.16 point 2 | graine du travail ; point de pupille (par 024) ; jamais la gigue, qui est à 032 |
| `ContentHash` (BLAKE3) | `t3dd_collections` | empreintes du manifeste et de la recette |
| le genre de section « clip de squelette », la piste de squelette compilée, `KeyedLayer`, l'inertialisation d'entrée | 019 §3.36 à §3.41, §3.46 (`017-…`) | inscrit dans le registre ; ce design ne l'évalue pas |
| le son daté `SequenceTime`, le rendu hors temps réel, WAV et BW64 | 020 §3.47 à §3.49 (`015-…`) | la piste de son ; la sortie son du film ; aucun code son ici |
| passes d'identifiants, élimination ordonnée, mode de référence (accumulation 32 bits sans historique), `wait_offline` | `014-rendu-de-la-scene` §3.19 (`005-…`) | le rendu de chaque sous-image du film |
| `JitterSequence`, `JitterPlan::offset_for_key` (forme pure, accordée à ce design) | `032` partie 014 (API « jitter »), partie 009 §3.11 | la gigue sous le pixel de chaque échantillon du film ; aucune suite propre au film |
| `CameraLens` (focale, ouverture, mise au point, capteur, lames, obturateur), flou et profondeur exacts en accumulation (`R-OCI-16`) | `024-ombres-ciel-et-image` §3.66, §3.67 ; API §4.6 | la caméra de cinéma : ce design n'ajoute pas de composant de caméra |
| `capture(view, stage, path)` et `ImageStage` | `024` API §4.6 | la lecture de l'image d'une vue à l'étage voulu |
| résolution fixe en film | `032` (DEC-336), `upscale.fraction.mode = fixed` | posé par le travail de film |
| niveau de rendu sans plafond du film | DEC-348 ; `032` | le profil de qualité du travail |
| ordre stable et cache des effets, `film` comme mode | `026-particules` §3.17, §3.20, §3.21 ; `018-…` table des modes | régimes `pure` et `cached` des particules |
| cible cinématique datée `target_pose` | `027-physique` (`011-…`, table des types de corps) | écriture d'une pose sur un corps simulé |
| la couche `shot` de la caméra de jeu, sans zone d'écran | `029` §3.44, §3.45 (`011-…`) | quand le module `camera` est pris, un plan est cette couche |
| chargement bloquant permis hors temps réel, `stream.unit.explain` | `017-chargement` (`014-…`) | l'attente de la résidence avant une image de film |

### 2.7 Qui possède quoi

| Sujet | Propriétaire | Ce que ce design y ajoute |
|-------|--------------|---------------------------|
| format d'une piste et d'une courbe | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (P1) | rien ; deux genres de courbe nommés (`section`), lus comme texte ouvert |
| évaluation d'une courbe | `t3dd_scene::evaluate_curve` (019) | rien |
| un outil de séquence et de clip ; clip = section | 019 (DEC-335) | le registre où le genre s'inscrit |
| genre de section « clip de squelette », son programme | 019 | rien |
| document de séquence (composants de la frise, liaisons, lecteur) | **ce design** | tout |
| compilation d'une séquence, transport, tête, ordre des événements | **ce design** | tout |
| monde d'évaluation de l'éditeur, monde isolé du film | **ce design** (sur les mondes secondaires de P1) | tout |
| plans, table des plans par vue | **ce design** | tout |
| caméra physique et ses grandeurs | 024 (`CameraLens`) | une demande : obturateur en fraction rationnelle (§13) |
| couche de caméra de jeu | 029 | rien ; le plan s'y branche quand `camera` est pris |
| son de séquence, rendu son hors temps réel | 020 | rien |
| gigue sous le pixel | 032 (`JitterPlan::offset_for_key`) | rien ; le film passe la clé et la graine |
| rendu de chaque sous-image, passes, accumulation par vue | 014, 024 | demandes (§13) : clé d'échantillon pure, accumulateur somme et poids |
| ordre stable, cache des particules | 026 | déclaration de régime (§3.11) |
| régimes d'état, passe d'état, points de contrôle du film | **ce design** | tout |
| travail de film, manifeste, recette, reprise, affinage, vérification | **ce design** | tout |
| écriture sûre d'un fichier | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`persist`) | rien |
| écrivain EXR, PNG ; conteneur Matroska ; encodeurs du système | **ce design** | tout |
| échange OpenTimelineIO | **ce design** (`T-EDI-17`) | tout |
| export USD de l'animation | P4 (import et export, DEC-328) | rien |
| gestion des couleurs (OpenColorIO, ACES) | `024` §3.63 et le design de sorties et couleur du chantier | rien ; le film écrit l'espace de travail déclaré dans l'en-tête |
| ferme de calcul | P9 | le partage en plages (§3.15) |

### 2.8 Face à Unreal, choix par choix

Format : Unreal fait X (source) ; nous faisons Y ; gain ; banc ou essai.

| Unreal fait | Nous faisons | Gain | Banc ou essai |
|-------------|--------------|------|---------------|
| 24 000 pas par seconde ; une image à 29,97 vaut 800,8 pas ; limite de 24,8 h (`004` CL-1, CL-2) | `RationalTime` en `i64` à la cadence de chaque courbe | aucune image déplacée ; limite de l'ordre de 10¹⁰ ans | `prep-temps-rationnel` (P1), `prep-film-temps-sous-echantillons` |
| sous-trame en flottant de 32 bits (`004` CL-2) | instant d'obturateur à une cadence fille exacte | aucun arrondi caché ; un plan qui commence entre deux images ne perd rien | `prep-film-temps-sous-echantillons` |
| le film rejoue le jeu : réchauffe, jusqu'à 32 images de rendu jetées, saut, pas en avant seulement (`004` §4.2, `SEQ-F1`) | évaluation pure à l'instant sur un monde isolé ; passe d'état pour les seuls effets à état | image N refaite seule ; zéro image jetée ; plages en parallèle | `prep-film-evaluation-pure`, `bench/film-reprise` |
| chaque sous-échantillon temporel est un pas complet du monde (`004` §4.2 point 4) | seuls les systèmes à état avancent ; le reste s'évalue à l'instant | coût d'un échantillon = coût de son rendu | `bench/film-accumulation` |
| accumulation sur le processeur après lecture de chaque sous-image (`004` §4.2 point 5) | accumulation sur la carte, somme et poids en 32 bits, une lecture par image | aucune lecture par échantillon ; affinage possible | `bench/film-accumulation` |
| environ 35 réglages de console forcés puis rendus (`004` §4.2, `SEQ-F2`) | réglages du travail à la portée de son étage de sortie ; niveau de rendu du film | aucun état global touché ; deux travaux différents en même temps | `film_job_touches_no_global_setting` |
| aucune reprise lue (`004` §4.2) | manifeste par image, écriture `persist`, recette dans l'en-tête | reprise sûre ; une image se vérifie en la refaisant | `bench/film-reprise` |
| MP4 intégré seulement sous Windows ; un greffon par codec (`004` `SEQ-F9`) | encodeur du système sur chaque plateforme ; suites d'images partout ; repli dit | même film partout ; aucun codec à brevet dans le moteur | `bench/film-export` |
| tri d'événements non stable (`004` CL-5) | clé d'ordre totale | ordre identique à chaque lecture, dans les deux sens | `prep-film-ordre-evenements` |
| cycle de sous-séquences refusé seulement à l'édition ; aucune profondeur lue (`004` CL-7) | refus à l'édition et au chargement ; profondeur réglable ; affine composée | aucune pile à l'exécution | `subsequence_cycle_refused_on_load` |
| fondu de caméra : quatre formes tombent en linéaire sans message (`004` CL-8) | toute courbe du document ; genre inconnu refusé | aucune forme perdue | `shot_blend_keeps_its_curve` |
| un seul joueur local pour la vue (`004` CL-9) | table des plans par vue | écran partagé tenu | `two_views_two_shots` |
| son corrigé au-delà de 0,5 s, ignoré sous dilatation (`004` CL-10) | son daté à l'échantillon (020) | aucune dérive à corriger | essais de 020 |
| évaluation répartie seulement au-delà de 256 entités ; import et apparitions sur le fil de jeu (`004` §6, `SEQ-F4`) | écritures typées par lots parallèles ; apparitions par la projection sous budget | aucune phase sur un seul fil | `bench/sequenceur-pistes` |
| séquence mise à jour avant les acteurs, sans point déclaré (`004` `SEQ-F5`) | système `sequence.write` déclaré avant `anim` et `physics` ; écrasement vu | ordre écrit et vérifié | `sequence_write_precedes_anim_and_physics` |

### 2.9 Brevets lus, et la voie prise

Revendication 1 seule, lue par `005` §2.12 sur Google Patents le 2026-12-18. Ce texte n'est pas un avis
juridique ; DEC-332 : on prend une voie hors de la revendication, sans attendre un conseil.

| Brevet | Ce que dit la revendication 1 | Notre voie |
|--------|-------------------------------|------------|
| US 6,686,918 B1 (Avid ; déposé le 1998-03-27) | montage non linéaire d'animation 3D par clips sur des pistes, rendu selon l'étendue d'une modification | expiré, vingt ans après le dépôt **[inférence, `005` §2.12]** ; aucune contrainte |
| US 8,134,558 B1 (Adobe ; échéance estimée 2030-12-20) | paires de clés « non errantes », chaque clé porte **une image** de l'objet ; une unité éditable en temps ; changer sa durée repositionne les clés en proportion | nos clés portent des **valeurs de propriété**, jamais une image ; l'échelle d'une sélection de clés est un geste qui réécrit des instants (`sequence.keys.scale`) ; **aucune unité persistante** ne se forme ; aucune édition par paires de clés (`T-NON-21`) |
| US 7,805,678 B1 (Apple ; déposé le 2004-04-16, accordé le 2010-09-28, durée allongée de 863 jours : fin vers le 2026-08-27 **[calcul ; maintien non lu]**) | revendication 1 (lue le 2026-12-18 dans la copie du brevet publiée par Google Patents, `https://patentimages.storage.googleapis.com/pdfs/US7805678.pdf`, texte relu par reconnaissance de caractères) : système d'édition d'un projet de clips ; un canevas montre des représentations **déplaçables dans l'espace** des clips ; une ligne de temps montre, **pour chaque représentation choisie dans le canevas**, sa représentation dans le temps, **absente** quand elle n'est pas choisie | la frise montre **toutes** les liaisons et pistes de la séquence, quelle que soit la sélection dans la vue 3D ; la sélection d'un objet dans la vue ne fait ni apparaître ni disparaître une piste (aucun filtre par sélection) ; essai `timeline_never_follows_viewport_selection` |
| US 11,508,116 B2 (Unity) | caméra qui garde le sujet dans une zone cible entourée d'une zone de bord douce | aucune zone d'écran : visée et suivi d'un plan agissent sur l'écart dans le monde, par le ressort de 029 (même voie que `camera_has_no_screen_zone`) |
| US 11,539,979 B2 (B1 Institute, pool AV1 ; échéance 2037-10-13) | décodage par un indice unique de division de bloc | aucun codeur ni décodeur vidéo dans le moteur (DEC-358) ; la vidéo vient de l'encodeur du système |
| pools AV1 (Sisvel, 1 941 brevets) et AVC/HEVC (Via LA) (`005` §2.9) | redevances sur les produits | encodeur du système seul, dont le fabricant tient la licence **[inférence]** ; ni `rav1e` ni SVT-AV1 livrés |
| OpenAPV (ASWF, BSD-3-Clause) | brevets non lus (`005` §2.9) | module `film_apv` **éteint** (DEC-358), écrit seulement après la lecture de ses brevets |

### 2.10 Défauts locaux de la spec

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `SEQ-F1` le film avance le jeu, image N non refaisable | évaluation pure à l'instant ; passe d'état ; points de contrôle | `film_frame_n_alone_equals_frame_n_in_order` |
| `SEQ-F2` réglages forcés, aucune reproductibilité | réglages du travail à sa portée ; graines pures ; élimination ordonnée (014) | `film_job_touches_no_global_setting`, `film_run_twice_same_bits` |
| `SEQ-F3` temps inexact et borné | `RationalTime` | `prep-temps-rationnel` |
| `SEQ-F4` seule l'évaluation est répartie | écritures en lots parallèles ; compilation hors du pas | `bench/sequenceur-pistes` (C-4) |
| `SEQ-F5` ordre subi | point d'écriture déclaré ; vérification d'écrasement | `sequence_write_precedes_anim_and_physics` |
| `SEQ-F6` événements sur le fil de jeu, tri non stable | messages triés (DEC-339) lus par les systèmes ; clé totale | `prep-film-ordre-evenements` |
| `SEQ-F7` vue d'un seul joueur local, fondus perdus | table par vue ; courbe gardée | `two_views_two_shots` |
| `SEQ-F8` son corrigé tard | son daté (020) | essais de 020 |
| `SEQ-F9` film sur ordinateurs de bureau seulement ; MP4 sous Windows seulement | un chemin sur toute plateforme à carte graphique ; encodeur du système partout ; repli dit | `bench/film-export` ; `encoder_fallback_is_reported` |

Les défauts `NAV-F1` à `NAV-F6` vont à la spec de navigation (DEC-357).

### 2.11 Les difficultés de Trillion3D, une par une (T3D §7, T3D EX-20)

Chaque difficulté qui touche le natif devient un essai (T3D-4). S23 et S24 tiennent au navigateur :
sans objet ici (T3D §11). Les noms d'essai sont ceux de §12.

| Difficulté | Ce que fait ce design | Essai |
|------------|-----------------------|-------|
| S1 recompilation entière, tête remise à la main | compilation par piste touchée, hors du pas ; échange du plan entre deux pas, tête gardée | `t3d_s1_edit_keeps_head` |
| S2 piste sans fenêtre | une section a début et longueur ; hors de sa fenêtre, rien n'est écrit | `t3d_s2_section_writes_only_in_its_window` |
| S3 couleur sRGB jouée en linéaire | la clé porte l'espace du champ (`ColorSpace`, réflexion) ; l'interpolation se fait dans l'espace linéaire du champ ; la conversion est écrite une fois, à l'édition | `t3d_s3_color_key_space_kept` |
| S4 dépassement d'une cubique ; une clé refusée tue la séquence | valeur bornée à l'écriture par les bornes réfléchies ; un entier s'arrondit par la règle déclarée du champ ; une clé refusée est refusée seule | `t3d_s4_overshoot_clamped_each_image` |
| S5 pas de piste de vecteur | une piste vise un champ réfléchi entier : vecteur, quaternion, couleur ; aucune limite de genre | `t3d_s5_vector_track` |
| S6 scripts et rig écrasent la séquence | écriture avant l'animation et la physique ; vérification d'écrasement | `t3d_s6_late_write_reported` |
| S7 le plan remet le personnage à la caméra | le plan écrit la caméra de la vue, jamais le contrôleur | `t3d_s7_shot_leaves_controller` |
| S8 pas de fondu entre caméras | fondu par courbe, sur la pose et les grandeurs de l'objectif | `shot_blend_keeps_its_curve` |
| S9 orbite perdue sous un fondu | la caméra de jeu garde sa couche et son ressort pendant le fondu (029) ; le plan est une couche de plus | `t3d_s9_game_camera_keeps_state_under_blend` |
| S10 deux séquences se battent pour la vue | table des plans par vue : la priorité du lecteur décide, puis l'ordre de départ | `t3d_s10_two_players_one_view` |
| S11 liaison « Joueur » recomposée par clés | liaison à un rôle, résolue au départ ; repère de la liaison choisi (monde, parent, rôle) | `t3d_s11_player_binding_without_keys` |
| S12 corps dynamique téléporté à chaque image | cible cinématique datée de 027 ; type rendu à l'arrêt ; véhicule gardé | `t3d_s12_body_kinematic_during_sequence` |
| S13 pas de fin à la demande | `sequence.finish`, aussi en pause | `t3d_s13_finish_while_paused` |
| S14 pas d'interrupteur des seules commandes | `blocks_player_input` suspend une couche d'entrée, rien d'autre | `t3d_s14_input_only_blocked` |
| S15 séquence refaite qui redit ses événements | l'échange du plan ne rejoue aucun intervalle ; les sons déjà partis continuent (020) | `t3d_s15_swap_emits_nothing` |
| S16 dérive du son | son daté à l'échantillon (020) | essais de 020 |
| S17 matière partagée changée | la piste écrit la surcharge de matière de l'objet | `t3d_s17_material_track_touches_one_object` |
| S18 début mangé pendant le chargement | `autoplay = on_world_shown` | `t3d_s18_autoplay_waits_world_shown` |
| S19 second changement de scène | lancement refusé pendant un changement | `t3d_s19_no_launch_during_scene_change` |
| S22 réglage de lecture perdu à la version 1 | aucun réglage de lecture dans le document | `t3d_s22_document_has_no_playback_setting` |

### 2.12 Ce qu'Unreal fait bien, et que nous tenons (`004` §13)

| Ce qu'Unreal fait bien | Où nous le tenons |
|------------------------|-------------------|
| état d'avant et mode de fin par section | `PriorValues` et mode de fin par lecteur et par piste (§3.5) |
| courbes en cache par plage, lues en temps constant | le plan compilé garde, par canal, le dernier segment lu ; recherche par dichotomie seulement après un saut (§3.3) |
| regroupement par intervalle de tick, budget | la cadence d'un lecteur est une `FamilyCadence` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 9 (`sequence_secondary`) |
| sens du temps, sauts, masque d'événements jusqu'à un instant | §3.6, `sequence.events.mute_until` |
| sous-séquences avec décalage, échelle, déformation du temps | décalage et échelle rationnels ; déformation du temps par une courbe de temps (§3.4) |
| autorité du serveur, recalage, lissage | état de transport prédit, temps pur (§3.7) |
| préchargement des cinématiques | demande de chargement des assets d'un plan avant sa fenêtre, `sequence.preload.lead_s` (§3.7) |
| caméra de cinéma en grandeurs réelles | `CameraLens` de 024, animé par des pistes de propriété |
| travail par plan, nommage par jetons, versions, métadonnées | §3.10, §3.16 |
| EXR multicouche, couches par masque, toutes les caméras du plan | §3.16 ; passes de 014 |
| validation avant lancement, avertissements lisibles | `render.job.plan` (essai à blanc) |
| son hors ligne déterministe | 020 §3.48 |

### 2.13 Ce que ce design ne fait pas, et où cela se fait

| Sujet | Où |
|-------|----|
| navigation, maillage, foules | spec de navigation du chantier des PNJ (DEC-357) |
| évaluation d'une courbe, genres de courbe | `t3dd_scene::evaluate_curve` (019, DEC-349) |
| programme de squelette, couches d'os, enregistrement d'un personnage | 019 §3.36 à §3.41 |
| caméra physique, flou de mouvement, profondeur de champ, grain | 024 §3.66 à §3.68 |
| passes de composition, identifiants, mode de référence | 014 §3.19 |
| gestion des couleurs, OpenColorIO, ACES | 024 §3.63 et le design « sorties et couleur » du chantier |
| débruitage de film (`T-FILM-6`) | plus tard (P10) ; l'accumulation pure converge sans lui |
| ferme de calcul, distribution sur des machines | P9 ; ce design donne le partage en plages et la reprise |
| suivi de caméra en direct, mur de LED, synchronisation de machines | P9 (`023-…/013` §4) |
| export USD de l'animation | P4 (un seul chemin d'import et d'export, DEC-328) |
| piste LTC du film | P9 (régie) ; 020 §3.49 l'y range |

### 2.14 Ce que cette partie a relu, et quand

Relu le 2026-12-18 pour ce design :

- `004-etude-reference.md` en entier, §14 à §16 compris ; `005-…` en entier ; `001-…` à `003-…` (T3D) en entier.
- `019-animation/010-…` (§2.2), `017-…` (§3.36 à §3.46), `020-…` (§13.3, lots) ; `020-audio/015-…` (§3.47 à §3.50).
- `P1-coeur-du-moteur/001-…/010-…` (§3.13), `002-boucle-d-image/007-…` (§3.16), `006-scenes-et-sauvegarde/007-…`
  (§3.20, §3.22.3), `007-commandes-et-pilotage/004-…` (§3.4.1), `005-…` (§3.7.1), `008-…` (dates).
- `014-rendu-de-la-scene/005-…` (§3.19) ; `024-ombres-ciel-et-image/015-…` (§3.63 à §3.67), `016-…` (§4.6),
  `019-…` (`R-OCI-16`, lot L19) ; `032-…/012-…` (mode `fixed`).
- `026-particules/014-…` (§3.16, §3.21), `017-…` (§3.20), `018-…` (modes) ; `027-physique/010-…`, `011-…`.
- `029-script-et-code-de-jeu/011-…` (§3.43 à §3.46).
- Le code : `crates/t3dd_base/src/rate.rs` (constructeurs de `Rate`), `crates/t3dd_command/src/play.rs`
  (`TimeBase`), `crates/t3dd_command/src/persist.rs` (écriture sûre), `crates/t3dd_ecs/src/entity/world.rs`
  (`insert_reflected`, `read_reflected`), `crates/t3dd_reflect/src/reflect.rs` (`field_mut`).
- Aucun nom neuf de ce design n'existe dans `crates/` ni dans les autres specs (recherche du 2026-12-18 :
  `SequencePlan`, `SequencePlayer`, `SequenceTimeline`, `SequenceBinding`, `SectionGenre`, `TimeMap`,
  `PriorValues`, `ShotSection`, `ViewClaim`, `FilmJob`, `FilmRecipe`, `FrameManifest`, `SampleKey`,
  `ShutterProfile`, `FilmStateRegime`, `FilmCheckpoint`, `StatePass`, `AccumulationPlanes`, `ImageWriter`,
  `VideoEncoder`, `EncoderInfo`, `MatroskaWriter`, `OtioReader`, `SequenceHead`, `FieldWriter`).
  `RecordingSource` est le nom que 019 réserve pour ce design : il est repris tel quel.
