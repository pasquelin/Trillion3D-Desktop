# code de jeu — 3.39 à 3.53 : les mécaniques prises par défaut — entrées, caméra de jeu, sauvegarde
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

Modèle de DEC-190, repris par DEC-205 : le moteur fournit le **système** (données, exécution à budget,
retour en arrière, sauvegarde, commandes, débogage) ; le jeu écrit les **comportements** ; des
comportements de base sont livrés **éteints**, en exemples à copier (`examples/p7-jeu/` et ses
variantes). Les trois mécaniques de cette partie sont prises par défaut dans un nouveau projet
(DEC-205).

## Les entrées (module `input`, P2)

### 3.39 Ce qui existe, et que ce design ne refait pas

Le module `input` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (validé) **est** le module d'entrées de DEC-352 (Q-13 : un seul
module, le remappage en est un réglage). Il porte déjà, §3.10 : la commande d'entrée comme action (pas
de second catalogue), la ligne `élément + geste + situations → commande`, le profil de source (zone
morte radiale, sensibilité, courbe, inversion par axe, lissage éteint), les situations en bits, les
gestes à durée lus sur l'heure des enregistrements (`down`, `up`, `held`, `tap`, `double`, `toggle`),
le remappage par commandes (`input.row.set`, `input.row.remove`, `input.row.clear`, `input.shape.set`,
`input.element.wait`), l'injection par le chemin réel, le rejeu. EX-25 est tenue par lui.

### 3.40 Ce que ce design ajoute aux entrées

| Ajout | Pourquoi | Où |
|-------|----------|----|
| le lien profil ↔ joueur (`game.player.profile.set`, `.get`) | P2 le renvoie au module des joueurs de P7 (`presentation.md` §3.10, §13.6 ; DEC-251) | partie 008, §3.11 ; demande D-9 |
| la mémoire d'intention (`IntentMemory`) | T-JEU-16 : tampon d'intentions, temps de grâce, mémoire de touche | partie 008, §3.13 |
| l'intention de visée datée, émise par la caméra au dernier instant | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 6 ; « la présentation tardive du jeu émet en P7 » (P2 §3.10) | §3.47 |
| quatre cartes d'exemple, éteintes : plateforme, aventure à la troisième personne, véhicule, menu | modèle de DEC-190 | `examples/p7-jeu/maps/` |
| l'essai d'acceptation du plancher XAG 107 | DEC-206, T-JEU-12 | §3.42 |

### 3.41 Le remappage durable (EX-26, EX-33)

- **Survivre à une mise à jour du jeu** : les lignes du joueur vivent dans le réglage `user`
  `input.map.player_rows` (P2), pas dans la carte du jeu. Une mise à jour qui change la carte ne touche
  pas ce réglage. Une ligne du joueur qui vise une commande **disparue** ou d'un autre genre est
  **gardée** dans le réglage, non appliquée, listée et signalée ; elle revient si la commande revient
  (demande D-9, point b, à `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` : la vérification au chargement garde la ligne au lieu de
  refuser la carte effective du joueur).
- **Même garantie que la partie** : un réglage `user` s'écrit par `persist` (fichier à côté, renommage,
  copie gardée, contrôle d'empreinte : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, partie 168). C'est l'écriture des sauvegardes
  (§3.48) : EX-33 est tenue sans mécanisme neuf.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| le choix du joueur est un objet de sauvegarde ordinaire, écrit sur place, non atomique (§17.1, `SCR-F15`) | réglage `user` écrit par `persist` ; lignes orphelines gardées | un remappage ne se perd ni par une coupure ni par une mise à jour | essais `player_rows_survive_a_map_update`, `player_rows_written_durably` (point d'échec du stockage en mémoire) |

### 3.42 Le plancher d'accessibilité XAG 107 (DEC-206, T-JEU-12)

| Point de XAG 107 (learn.microsoft.com, étude `002-…` §4.3) | Ce qui le tient | Essai (script `t3dd.script.v1`) |
|-----------------------------------------------------------|-----------------|----------------------------------|
| remappage en jeu de toute commande | `input.row.set` sur toute commande d'entrée (P2) | `xag107_every_input_command_remaps` |
| remappage d'actions, pas de boutons | la ligne vise une commande, pas un bouton (P2) | idem |
| inversion par manche | profil de source, inversion par axe (P2) | `xag107_invert_each_stick` |
| bascule et maintien automatique à la place d'un appui long | geste `toggle` sur une commande `press` (P2) | `xag107_toggle_replaces_hold` |
| sensibilité d'au moins ±50 % du défaut | profil de source ; la borne du réglage de sensibilité est **au moins** [0,5 ; 1,5] × le défaut | `xag107_sensitivity_range` |

L'essai joue les commandes par la porte, comme une personne ou une IA (PIL-13), et lit le résultat par
les commandes de jeu relevées. Il échoue si une commande d'entrée déclarée par un module n'est pas
remappable.

**Brevet de Sony (T-NON-46)** : aucune inférence de l'intention du joueur ; les bascules et le remappage
ne devinent rien.

## La caméra de jeu (module `camera`, `t3dd_camera`)

### 3.43 Le besoin, et où la caméra vit

La caméra est de la **présentation** : elle n'est pas dans l'autorité, elle ne change pas le monde, sauf
par une commande datée (la visée, §3.47). Elle se calcule **au début de chaque image** par la fonction
de présentation tardive de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12, sur le dernier état publié, puis se **relit juste avant la
soumission** (P2 §3.11, chemin `submit`) : c'est ce que voit le joueur, au plus tard. Le rendu lit la
caméra par l'entité (`CameraSource::Entity`, 014) : le module écrit la transformation affichée de
l'entité caméra active, qui porte `LatePresented` par défaut (P1).

### 3.44 Le ressort amorti, sans zone d'écran (DEC-206, DEC-353)

**Le cadrage** : la pose voulue (position, orientation, champ) vient des couches (§3.45) ; la pose
affichée la suit par un **ressort amorti critique**, forme fermée, intégré sur la durée d'image réelle :

- position : `x(t + Δt)` par la solution exacte du ressort critique (Lowe, « Critically Damped
  Ease-In/Ease-Out Smoothing », *Game Programming Gems 4*, 2004 ; Holden, « Spring-It-On: The Game
  Developer's Spring-Roll-Call », 2021, <https://theorangeduck.com/page/spring-roll-call>, lu le
  2026-12-18) ; un seul paramètre par couche, la **demi-vie** (secondes), stable pour tout Δt, sans
  dépassement ;
- orientation : le même ressort sur l'écart de rotation dans l'espace tangent (logarithme du quaternion
  d'écart, `t3dd_math`), puis exponentielle ;
- champ de vision : le même ressort, scalaire.

**Aucune zone d'écran**, ni zone morte, ni zone douce, ni zone dure : le ressort agit sur **tout**
l'écart, dans l'espace du monde ; aucune position n'est lue à l'écran ; aucune vitesse de suivi ne
dépend d'une distance à une zone. C'est la voie hors de la revendication 1 de US 11,508,116 B2 (partie
007, brevets). Essai `camera_has_no_screen_zone` : la vitesse de la caméra est la fonction du ressort de
l'écart seul, pour toute position de la cible à l'écran (mêmes sorties pour la cible au centre et au
bord, à écart égal dans le monde).

Coût : quelques dizaines d'opérations flottantes par caméra et par image, sans allocation (C-2).

### 3.45 Les couches de comportement, et leur mélange (T-JEU-14)

`CameraRig`, composant de l'entité caméra : la cible (entité), la liste des couches actives, la pose
affichée et la vitesse du ressort (état de présentation, hors photo).

| Couche (sorte) | Pose voulue | Paramètres (données, rechargeables) |
|----------------|-------------|--------------------------------------|
| `follow` | derrière la cible, à distance et hauteur | distance, hauteur, demi-vie, décalage |
| `orbit` | autour de la cible, angles de l'entrée de visée | rayon, bornes de tangage, sensibilité (du profil de source de P2) |
| `shoulder_aim` | au-dessus de l'épaule, champ resserré | décalage latéral, champ, demi-vie |
| `rail` | sur une courbe de `t3dd_scene`, paramètre par la projection de la cible | courbe, avance |
| `fixed` | une pose écrite | pose |
| `shot` | un plan du séquenceur (P6) | piste du séquenceur |
| `free` | vue libre de débogage | vitesse |

Chaque couche est une **donnée** (asset `camera.behavior`, rechargeable, §3.20 de la partie 009) avec
une **priorité**, un **poids** et une **courbe de mélange** (courbe de `t3dd_scene`) d'entrée et de
sortie. La pose voulue est le mélange pondéré des couches actives par priorité (position par moyenne
pondérée, orientation par moyenne pondérée de quaternions normalisée, champ par moyenne). Le séquenceur
est une couche comme les autres, pas un mécanisme à part.

**Changer de couche** se fait par une commande (`camera.layer.add`, `camera.layer.remove`) ou par une
règle écrite du jeu ; **jamais** par un test de recouvrement à l'écran entre le repère de visée et le
personnage (voie hors de la revendication 1 de US 9,327,191 B2). L'exemple « visée d'épaule » passe en
`shoulder_aim` sur la commande d'entrée de visée du joueur.

### 3.46 La collision de la caméra (T-JEU-14, T-JEU-15, T-PHY-10)

- **Un lancer de forme par caméra et par pas** (sphère de rayon `camera.probe.radius_m`, du pivot vers la
  position voulue), dans les requêtes en lots de la physique, sur **l'instantané publié du pas
  précédent**, dans le budget des requêtes non prédites (027 §3.8.5, ligne « caméra ») : le système
  `camera.probe` (non prédit) les pose ; le résultat (distance libre) est lu par la présentation tardive.
- **Rentrer vite, sortir doucement** : quand l'obstacle raccourcit la distance, la distance affichée prend
  la distance libre avec la demi-vie `camera.probe.pull_in_halflife_s` (courte) ; quand il se retire,
  avec `camera.probe.push_out_halflife_s` (longue). Ce sont deux ressorts, pas une zone.
- **Scénarios nommés** (T-JEU-15, d'après les cas du talk de J. Nesky, GDC 2014 — détail des 50 points
  non lu, étude `002-…` §4.1) : `tight_turn`, `wall_behind`, `low_ceiling`, `jump`, `respawn`, chacun un
  script `t3dd.script.v1` joué en rejeu ; la mesure est la **saccade de l'angle** (dérivée seconde de
  l'orientation affichée) et le nombre d'inversions de sens de la distance ; seuils au §12 de la partie
  014.

### 3.46 bis Une image de la caméra, pas à pas

| # | Où | Quoi | Coût |
|---|----|------|------|
| 1 | pas k, système `camera.probe` (non prédit) | un lancer de sphère par caméra active vers la position voulue au pas k − 1 ; résultat gardé dans `CameraRig` (champ de présentation) | une requête en lots par caméra |
| 2 | début de l'image, présentation tardive | lire l'état publié interpolé de la cible, `InputSinceBoundary` (visée) ; calculer la pose voulue de chaque couche, puis le mélange | quelques couches par caméra |
| 3 | idem | appliquer la distance libre de la sonde (deux ressorts, §3.46) | — |
| 4 | idem | ressort critique de la pose affichée vers la pose voulue, sur la durée réelle depuis l'image précédente | dizaines d'opérations |
| 5 | idem | écrire la transformation affichée de l'entité caméra (`LatePresented`) | une écriture |
| 6 | juste avant la soumission (P2 §3.11) | relire la visée, refaire 2 à 5 pour la caméra active seulement, réécrire son bloc | une caméra |
| 7 | si la visée a changé | émettre `camera.aim.set`, datée du pas montré | une commande |

**Plusieurs joueurs sur un écran** : une entité caméra par joueur local, chacune sa vue (014) ; la
caméra d'un joueur lit les commandes d'entrée de ce joueur seulement (liaisons de `play.binding.set`).
**Serveur** : le module `camera` n'a pas l'hôte `server` ; un serveur reçoit les visées datées comme
toute commande, sans caméra.

### 3.47 L'intention de visée, datée

La présentation tardive émet la commande de jeu `camera.aim.set {yaw, pitch}` (classe `play = input`,
estampillée par la porte) datée du pas que montre l'image (`tick_at`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17 point 6) : le tir
touche ce que le joueur visait, et le rejeu la retrouve. Une commande par image au plus, et seulement si
la visée a changé (D16). Essai repris de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : `aim_intent_dated_to_the_shown_step`.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| caméras de jeu en greffon expérimental, cadrage par zones d'écran dans un moteur voisin (étude `005-…` §9.1) ; sa propre caméra de marche par deux ressorts (même source) | pile de couches en données, ressort critique en forme fermée, collision en lots sur l'instantané publié, caméra relue au dernier instant | image plus stable (aucune saccade de seuil) ; latence de la caméra réduite à la soumission ; coût CPU d'une collision par caméra et par pas | `prep-camera-collision` : durée de la requête en lots pour 1, 16, 64 caméras ; saccade d'angle des cinq scénarios ; `bench/latence` de P2 avec la caméra de jeu |

## La sauvegarde (module `save`, `t3dd_save`)

### 3.48 Ce qui existe, et ce que le module ajoute (EX-23, Q-14, DEC-300)

**Existant** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6, validé) : le format `t3dd.save.v1`, restreint aux **champs `saved`** de
l'autorité (Q-14, DEC-352 : seuls les champs marqués) ; la **photo** à la frontière de la piste
d'autorité, bornée par `scene.save_game.photo_budget_fraction` du pas ; l'**écriture** par une tâche
bloquante de la bande de fond, par `persist` (fichier à côté, synchronisation, renommage, copie gardée) ;
les migrations par type et par version, les fichiers d'or, le refus d'une sauvegarde plus récente
(`scene.save_newer_than_game`). Une sauvegarde ne détruit donc jamais la précédente, et l'image n'attend
que la photo (EX-23, DEC-300 point 4).

**Ce que le module `save` ajoute** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6 : « ce qui reste à P7 ») : les emplacements, les
commandes `save.*`, l'en-tête `[save]`, le chemin de lecture qui migre, le squelette de migration, les
stockages par plateforme, la vignette.

**Le chemin d'une sauvegarde** : `save.save {slot}` (classe `persist`, portée piste) est accepté à la
frontière de la piste d'autorité ; la photo est prise par le chemin de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; un travail de fond
sérialise et écrit dans `<data_folder>/saves/<slot>.save.toml` (dossier de 023, §3.44 de sa partie
030), par `StorageBackend` ; la réponse vient à la fin de l'écriture ; sujet `save.saved {slot, step,
bytes, write_ms}`. Une seconde demande sur le même emplacement pendant une écriture attend la fin de la
première (une file par emplacement, ordre garanti).

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| sérialisation de l'objet entier **sur le fil de jeu**, écriture **sur place** par troncature, une écriture de fond à la fois, **ordre non garanti** (`SCR-F15`, §17.2 de `001-…`) | photo bornée d'un pas, sérialisation et écriture en fond, fichier à côté puis renommage, ordre garanti par emplacement | aucune partie perdue par une coupure ; aucune saccade au-delà du bruit | `prep-sauvegarde-fond` : p99 et p99,9 du temps d'image pendant l'écriture, 10⁴ et 10⁶ entités sauvées, contre une écriture synchrone ; reprise après coupure ; essais `save_photo_is_one_step`, `save_written_atomically` (repris de `scene.md`) |

### 3.49 Les emplacements

Un **emplacement** est un nom (texte borné, `save.slot.max_name_len`) et un fichier. Le module tient
l'index des emplacements (lu du stockage en tâche de fond à l'installation, puis tenu à jour), avec
l'en-tête de chacun : `save.list`, `save.get {slot}`. Emplacements, sauvegarde automatique, point de
contrôle et sauvegarde rapide sont des **règles du jeu** au-dessus des opérations (T-JEU-19) ; trois
exemples éteints : un emplacement, trois emplacements plus un automatique, points de contrôle
(`examples/p7-jeu/save/`).

### 3.50 La version et la migration (EX-24, DEC-353, T-JEU-18)

**L'en-tête `[save]`** (demande D-5 à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) : `game_version`, `game_build`, `slot`, `step`,
`play_time_ms`, `migrations`. La version du **jeu** est dans le fichier (DEC-300 point 4) ; les versions
**par type** sont celles de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.5 (`component = "mygame.health@3"`).

**Lire une sauvegarde** (`save.load {slot}`, classe `control`, appliquée au point de service) :

1. lecture et décodage en tâche de fond ; une sauvegarde d'un `game_version` plus récent que le jeu est
   refusée, nommée, sans rien écrire (`scene.save_newer_than_game`) ;
2. migration **à la lecture**, un pas à la fois, par les fonctions déclarées de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (pures) ;
3. validation (bornes des champs, références) ;
4. **seulement alors**, le monde : projection par le chemin du chargement de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.12), cellule
   par cellule pour un monde ouvert ;
5. le fichier d'origine reste intact ; une sauvegarde migrée n'est réécrite qu'à la sauvegarde suivante
   (T-JEU-18) ; `save.migrate {slot}` la réécrit sur demande, l'ancienne gardée par `persist`.

**Le squelette de migration généré** (DEC-353). À chaque production d'un jeu (`project.bundle.run`,
sortie `production`), le module écrit l'**instantané des schémas** : les descripteurs réfléchis de chaque
type `saved` (nom stable, version, champs, genres), dans `saves/schema/<game_version>.json` du projet.
`save.migration.generate {type}` (outil, hôte `tool`) compare le descripteur courant d'un type à celui de
la dernière version publiée et écrit, dans le module du jeu, `src/migrations/<type>_v<from>_to_v<to>.rs` :
le **type gelé** de la version d'avant (recopié du descripteur, champs et genres), la fonction de
migration déclarée avec la copie des champs inchangés, et, pour chaque champ ajouté, retiré ou retypé,
une ligne marquée `#[t3dd_save::review]`. Le contrôle `save.migration.check` (et le test des fichiers
d'or) refuse un fichier qui garde une marque : le corps reste écrit à la main, mais plus aucun type n'est
recopié à la main. Idée tirée d'`upsave` 0.1.0 (MIT, 2026-12-18, trop jeune pour en dépendre) et de
DataFixerUpper (MIT : un schéma par version, une correction par pas) ; étude `005-…` §8.

**L'en-tête d'un fichier de sauvegarde**, tel que l'écrit le module (le reste du fichier est la forme
canonique de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) :

```toml
format = "t3dd.save.v1"

[save]
game_version = "1.4.0"
game_build = "b3:5f1c…"
slot = "slot-2"
step = 1840221
play_time_ms = 15335175
migrations = ["1.2.0", "1.3.0"]
thumbnail = "slot-2.thumb"
```

**Les cas de lecture**, chacun avec sa règle :

| Cas | Règle | Code |
|-----|-------|------|
| fichier illisible (abîmé hors du moteur, syntaxe fausse) | refus ; la copie gardée par `persist` est proposée (`backup.list`) | `save.unreadable` |
| `game_version` plus récent que le jeu | refus, versions nommées, rien d'écrit | `scene.save_newer_than_game` |
| un type sans migration vers sa version courante | refus, le type et les deux versions nommés | `save.migration_missing` |
| un type inconnu du build (module absent) | blocs gardés, non projetés, listés ; la partie se charge | `scene.type_unknown` (de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| une reprise ou un mod disparus | entrées gardées, non armées, listées | `game.resume_orphaned`, `mods.missing` |
| un champ hors de ses bornes après migration | valeur gardée non appliquée, champ nommé (règle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : rien n'est perdu en silence) | `save.value_refused` |

**Les fichiers d'or** : un par version publiée (`tests/golden/save/<version>/`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.6) ;
`save.golden.generate` en écrit un depuis l'exemple ; l'essai `save_golden_files_open_current` (de
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ouvre chacun avec le jeu courant.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| l'en-tête porte les versions du moteur ; la version du jeu et la migration sont laissées au jeu (`SCR-F16`) | version du jeu dans l'en-tête, migrations déclarées par type, squelette généré, fichiers d'or par version | moins de code de migration à écrire ; aucune sauvegarde ancienne cassée sans essai rouge | essais `generated_skeleton_copies_unchanged_fields`, `migration_marked_for_review_is_refused`, `save_newer_than_game_refused` (repris) |

### 3.51 Les mondes ouverts

La sauvegarde d'un monde ouvert range ses **écarts de cellule** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1, T-MON-15) ; un écart
se migre **à son premier chargement** (demande D-7 au module `world` de P6), pas toutes les cellules à
l'ouverture (DataFixerUpper : morceau converti à son premier chargement, étude `005-…` §8). Banc
`prep-migration-sauvegarde` : coût par cellule migrée, 99e centile du pas, 10⁴ cellules.

### 3.52 Choisir une partie, sans vignette posée sur le jeu (US 8,517,839 B2)

À la sauvegarde, le module peut garder une **vignette** : l'image de la dernière sortie, réduite, écrite
comme asset à côté du fichier (`<slot>.thumb`), référencée par la clé `thumbnail` réservée par
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7 (`save.thumbnail.enabled`, défaut vrai). La liste des parties se montre dans un
**écran qui remplace la vue du jeu**, piste du jeu en pause ; **jamais** des vignettes posées sur l'écran
du jeu qui tourne : voie hors de la revendication 1 de US 8,517,839 B2 (partie 007). Essai
`save_menu_pauses_the_game_track`.

### 3.53 Les stockages par plateforme (T-JEU-19)

Le format d'octets est **le même partout** ; seul change le « où » (`StorageBackend`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.18.7). Réglage `save.store` (`local` par défaut ; `platform` quand le magasin l'offre).

| Plateforme | Stockage | Code | État |
|------------|----------|------|------|
| Windows, Linux, macOS | fichiers locaux, `NativeFiles` (existant) ; nuage de Steam par sa sauvegarde automatique, configurée dans le paquet (aucun code, étude `002-…` §4.5) | aucun | macOS mesuré ; Windows, Linux conçus |
| iOS, iPadOS | fichiers de l'application ; iCloud : non lu, conçu derrière `StorageBackend` | crate-frontière à demander par son lot, après lecture | conçu |
| Android | fichiers de l'application ; sauvegarde du système par le manifeste (non lu) | aucun prévu | conçu |
| Xbox | conteneurs et blobs (`XGameSave`), limites chiffrées non officielles (étude `002-…` §4.5) | dépôt privé sous accord | conçu sans être mesuré |
| PlayStation, Switch | stockage du kit | dépôt privé sous accord | conçu sans être mesuré |
| web | `WebStorage` (OPFS, IndexedDB ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7) | existant | P8 |

Brevet US 2021/0038983 A1 (Sony) : aucune prise d'état à un point non prévu d'une instance hébergée ; une
sauvegarde est la photo d'une frontière de pas.

**Le serveur** (DEC-137) écrit le même format, par le même module, sur l'hôte `server` ; le choix du
stockage côté serveur (base, objet, fichier) est à P9 et aux services de Trillion3D Server.
