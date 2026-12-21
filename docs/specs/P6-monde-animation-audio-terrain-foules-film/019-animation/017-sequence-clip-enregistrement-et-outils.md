# Animation — 3.36 Un seul outil de séquence et de clip … 3.46 Le film image par image (partie 7)
Index : [Sommaire et validation](009-animation-sommaire-et-validation.md)

Ce qui suit ne réécrit pas le séquenceur : son document, son transport, son éditeur de courbes, ses
plans et son rendu sont à son design (`367-sequenceur-et-navigation`, à écrire ; DEC-182). Ce design dit
**ce que l'animation lui apporte** et ce qu'elle lui demande (§13.3).

### 3.36 Un seul outil de séquence et de clip (EX-34 à EX-36, EX-40, EX-41, Q-22, Q-24, Q-27, DEC-335)

Unreal a deux outils et deux modèles : l'éditeur de clip écrit une clé d'os comme une **couche
additive** relative à un contrôleur d'aperçu, sans éditeur de clés d'os en courbes ; l'animation à la
main passe par le séquenceur avec un rig procédural (ANI-F23, spec §17.5). Son évaluation de séquence
écrit dans le monde vivant (ANI-F24).

**Un clip est une section de séquence** (DEC-335). L'animation enregistre auprès du séquenceur **un
genre de section** : « clip de squelette » (`SkeletalClipSection`), sur une piste d'animation de
squelette liée à un personnage. Une section porte : le clip (asset), début, durée, décalage dans le
clip, vitesse, boucle, entrée et sortie (durées, en ticks), sens, poids animable (une courbe du
document), masque d'os facultatif, mode de mélange (remplacement ou additif).

**Un clip importé apparaît comme un bloc source** (réponse à Q-22) : ses clés brutes d'os ne sont **pas**
dépliées en un canal par os (des centaines de courbes illisibles) ; elles restent dans l'asset du clip,
montrées comme une bande sur la piste. **Au-dessus, des couches** :

| Couche | Effet | Contenu |
|--------|-------|---------|
| additive | s'ajoute à ce qui est dessous | clés d'os en courbes du document (`[[object.track]]` de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, cible = le personnage, champ = l'os par son `bone_key`, courbe `hermite` ou `bezier`) |
| forçage | remplace, sur son masque | idem |
| poids | une courbe du document par couche | — |

**Poser une clé d'os** (`anim.edit.key_bone`) : l'outil de la vue déplace un os ; la commande écrit, dans
la **couche active**, la différence entre la pose voulue et la pose des couches de dessous **à ce tick**
(une clé de rotation, translation ou échelle, au choix), par une transaction nommée (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; un
os sélectionné et non déplacé donne une clé d'identité, comme le geste attendu. **Fusionner** des
couches, poser une **clé de passage** (valeur de la couche du dessous ; zéro pour une additive), et
**aplatir** (`anim.edit.flatten`) : le bloc source et ses couches deviennent un **nouveau clip** brut,
puis cuit par le codec (tâche de fond, commande longue, progression, annulable) ; le clip d'origine n'est
jamais écrasé sans confirmation (commande destructrice, essai à blanc).

**Cuire un clip en clés de contrôles** (EX-40) : la commande `anim.edit.bake_to_layer` échantillonne un
clip (ou une section mélangée) à sa cadence, puis **réduit les clés** sous la tolérance de coque
(§3.37), en tâche de fond.

**L'évaluation dans l'éditeur se fait sur une copie de la scène** (DEC-335, Q-24) : le séquenceur la
possède ; l'animation y joue comme dans un jeu, avec le même chemin : la piste d'animation de squelette
d'une séquence se **compile en un programme** (opérations `Sample`, `MaskBlend`, `AddLocal`, poids par
courbes) que `anim_pose` exécute **par lots** comme tout programme (EX-35 : « évalué en parallèle par
lots »). Le document du niveau ne reçoit jamais l'état animé (EX-36).

**Priorité entre sections** (Q-27, DEC-335) : par l'**ordre des pistes** (la plus basse l'emporte
pour un forçage ; les additives s'ajoutent dans l'ordre) ; pas de biais hiérarchique entier.

**Le même clip dans le jeu et dans la séquence** : une séquence jouée en jeu (cinématique) évalue sa
piste de squelette par le même programme compilé ; un personnage passe du programme de jeu à la séquence
par une inertialisation (`anim.sequence.blend_in_ms`, défaut 200 ms) et en revient de même.

### 3.37 L'enregistrement (EX-42, EX-49, Q-25, DEC-335)

Unreal échantillonne à 30 images par seconde, clés linéaires, codec ancien (ANI-F29, ANI-F32).

**À la cadence du moteur, puis réduction** (DEC-335) : `anim.record.start` réserve, **hors du pas**,
un tampon pour `anim.record.max_seconds` (défaut 60 s ; 0 = jusqu'à l'arrêt, par blocs ajoutés au point
de service) ; à chaque pas, `anim_publish` copie la pose locale publiée du personnage dans le tampon (la
pose existe déjà : aucun calcul de plus). À l'arrêt, en tâche de fond :

1. **Réduction des clés** : pour chaque piste, on retire les clés tant que la courbe d'interpolation
   des clés gardées reste sous la tolérance **sur la coque virtuelle** (§3.10), mesurée avec la même
   cinématique que le codec (la tolérance de l'enregistrement est celle du clip :
   `anim.record.tolerance_m`, défaut 0,0001 m) ; l'algorithme est une simplification gloutonne qui
   retire d'abord la clé dont le retrait coûte le moins, avec réévaluation locale (calcul en O(n log n)
   par une file de priorité). C'est **la fonction commune** `reduce_keys` de `t3dd_scene`, partagée avec
   l'enregistrement des propriétés du séquenceur (demande de `367`) ; l'animation lui passe la métrique de
   coque.
2. **Codec** : le résultat est cuit par **le même codec** et le même critère que tout clip (EX-49).
3. **Écriture** : nouvel asset, ou **réécriture** d'un clip existant qui **garde par défaut ses
   événements, courbes et marques** et ne remplace que les pistes d'os
   (`anim.record.keep_events = true`) ; une transaction ; commande destructrice quand elle écrase.

**Ce qui est enregistré** : pose locale, déplacement de racine, cases de courbes (morphs, matières),
au choix en espace du monde ou de la racine (`anim.record.space`). **Quand le jeu hache** : la cadence
du moteur est fixe (pas fixes, DEC-116) : un à-coup de l'image ne crée pas de clé fausse ; un pas
abandonné par le rattrapage (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) est noté dans le relevé et laissé interpolé.

**Enregistrer plusieurs sources** (acteur, caméra, micro, visibilité) dans une séquence, compte à
rebours, prises (versions d'une sous-séquence, DEC-335 Q-28) : **au séquenceur** ; l'animation lui offre
la source « personnage » par l'interface `RecordingSource`.

### 3.38 Les outils de débogage (R10, T-ANI-16)

Tous sont des commandes (règle n°3), lisibles sans fenêtre ; l'éditeur les montre.

| Outil | Ce qu'il montre | Coût quand il est éteint |
|-------|-----------------|--------------------------|
| trace d'un personnage (`anim.character.trace`) | par pas : niveau, état, transition, lecteurs et poids, durée par étage (autorité, pose, solveurs, visage), résidus des solveurs, sondes de sol et leur âge | nul : un drapeau par voie lu au début du lot |
| diagnostic de la recherche (`anim.match.explain`) | requête, coût de chaque trait pour le gagnant et les trois suivants, échantillon choisi, raison du saut | nul |
| anneau de classe A (`anim.authority.history`) | les `N` derniers états de classe A d'un personnage (`anim.debug.authority_history_steps`, défaut 240) | l'anneau n'existe que si la commande l'a demandé |
| vue d'erreur du codec | erreur sur la coque par os et par échantillon, pour un clip (`anim.clip.error_report`) | outil du cuiseur |
| vue du glissement des pieds | vitesse de l'orteil pendant un contact annoté, par personnage | nul |
| vue des niveaux | couleur par niveau d'animation et cadence, dans la vue 3D (mode de diagnostic du rendu) | mode éteint |
| vue des bornes | bornes cuites unies, contre la boîte des sommets déformés (lecture de carte différée, hors du jeu) | mode éteint |

**Le débogage ne change jamais la simulation** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 10) : aucun réglage `anim.debug.*`
n'est `simulation` ; essai `debug_tools_change_nothing` étendu aux outils de ce tableau.

### 3.39 Les commandes longues

Cuisson d'un clip, reciblage d'un lot de clips (`anim.retarget.cook`), aplatissement, réduction d'un
enregistrement, construction d'une base de recherche, factorisation d'un visage : ce sont des
**commandes longues** de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (DEC-181) : elles rendent un identifiant de travail, publient
leur progression (`job.progress`), s'annulent (`job.cancel`) et se reprennent. Aucune ne tourne dans un
pas ; toutes passent par le cuiseur ou par une tâche de fond de la famille `Deferred` de l'ordonnanceur.

### 3.40 L'import

Un seul chemin d'import (DEC-328) : le traducteur du format (FBX, glTF, BVH pour la capture) produit le
graphe neutre de `018` ; l'animation fournit les **lecteurs du graphe neutre** pour squelette, clip, peau
et formes (dans `t3dd_animation_cook`). Le traducteur FBX en Rust pur est à `018` (étude 005 de `018` :
`fbx-rs`, octobre 2026, dit « bit à bit identique à ufbx » sur 340 fichiers) ; ce design ne le choisit
pas. Les noms de contrôles de visage venus d'une capture passent par la table de correspondance de
§3.27. Le **squelette et les poids de peau automatiques** partent d'un algorithme écrit à nous ; un
modèle de P8 ne le remplace qu'à la mesure (DEC-135, brief du chantier) ; leur design n'est pas ici :
c'est un outil d'éditeur de P8, demandé (§13.3).

### 3.40.1 Ce que voit et fait la personne, de bout en bout

1. **Importer** un fichier : le squelette, ses clips et sa peau apparaissent dans le navigateur ; la
   cuisson part en fond, sa progression se lit (`job.progress`).
2. **Ouvrir un clip** : il s'ouvre dans l'outil de séquence, sur une séquence d'aperçu à lui (la
   séquence est un document du séquenceur ; une séquence d'aperçu n'est jamais enregistrée tant que la
   personne n'y a rien changé) ; le bloc source est visible, ses événements et ses marques sur leur
   piste.
3. **Poser des événements** : sur la piste d'événements du clip ; chaque pose est une commande
   (`anim.clip.event.add`), avec son `ClipEventId` vérifié (collision refusée avec les deux noms).
4. **Corriger un mouvement** : ajouter une couche additive, déplacer un os dans la vue, poser une clé ;
   les clés sont des courbes du document, éditées par l'éditeur de courbes du séquenceur.
5. **Aplatir** : nouveau clip, cuit ; l'aperçu passe au nouveau clip.
6. **Recibler** : ouvrir la carte de reciblage (deux squelettes côte à côte, chaînes colorées par
   confiance), corriger une paire, lancer la cuisson du lot de clips.
7. **Écrire un programme** : en données (`.anim.toml`) ou en Rust ; l'éditeur montre la table d'états
   comme un graphe (vue de lecture), la pose de chaque état en aperçu, les transitions et leurs genres.
8. **Jouer** : en mode Play (processus enfant, D11), un panneau montre la trace du personnage choisi ;
   forcer une transition, jouer une action, changer un paramètre : des commandes.

### 3.40.2 Essais de cette partie

| Essai | Ce qu'il vérifie |
|-------|------------------|
| `clip_is_a_sequence_section` | un clip ouvert dans l'outil est une section ; ses clés sont dans le document de la séquence |
| `key_bone_writes_layer_difference` | la clé d'une couche additive est la différence avec la pose de dessous au tick |
| `flatten_makes_new_clip_never_overwrites` | aplatir crée un clip ; écraser demande la confirmation |
| `sequence_track_runs_through_batches` | une piste de séquence passe par `anim_pose` en lots |
| `editor_never_writes_animated_state` | après évaluation, le document du niveau est inchangé (avec le séquenceur) |
| `recording_keeps_fast_motion` | un geste rapide enregistré reste sous la tolérance de coque après réduction |
| `recorded_clip_uses_the_clip_codec` | les octets d'un clip enregistré égalent ceux du même mouvement importé |
| `recording_rewrite_keeps_events` | réécrire garde événements, courbes et marques |
| `debug_tools_change_nothing` | mêmes empreintes de monde, outils allumés ou éteints |
| `long_commands_report_progress_and_cancel` | chaque commande longue publie sa progression et s'annule |

### 3.41 La piste de squelette compilée en programme

Une piste d'animation de squelette du séquenceur se compile, à chaque édition (hors du pas, par la
commande d'édition qui l'a changée), en un **programme de séquence** (`AnimProgram` ordinaire, marqué
`origin = sequence`) :

| Élément de la piste | Opérations produites |
|---------------------|----------------------|
| section de remplacement | `Sample { player }` (lecteur `k` de la classe A de la copie), puis `MaskBlend` si masque |
| section additive | `Sample`, puis `AddLocal` avec le poids de la section |
| entrée et sortie d'une section | poids de la section multiplié par la courbe d'entrée ou de sortie (évaluée par l'évaluateur des courbes à clés, DEC-349) |
| deux sections qui se recouvrent | `Blend2` pondéré par leurs poids ; ordre des pistes pour les forçages (Q-27) |
| couche additive de clés d'os | une opération `KeyedLayer` : les courbes de la couche, évaluées au tick, ajoutées par os |
| couche de forçage | `KeyedLayer` en remplacement, sur son masque |

Le temps de la séquence (`RationalTime`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) est converti en ticks de chaque clip **une fois par
cadence et par image** (règle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20) ; la copie de la scène porte la classe A de chaque
personnage lié, que le séquenceur écrit à partir de sa tête de lecture : jouer, sauter, revenir en
arrière, aller image par image ne font qu'écrire des ticks. Un saut de la tête n'émet pas les événements
de l'intervalle sauté (règle : la tête qui **saute** émet `anim.sequence_jump`, la tête qui **joue**
émet ses événements), et le jeu de la séquence en mode Play les émet comme en jeu.

**L'opération `KeyedLayer`** lit des courbes à clés du document : `step`, `linear`, `hermite`, `bezier`
(résolu par quatre pas de Newton, défaut de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.20, réglage de l'évaluateur), bords `hold`,
`repeat`, `extend`. Elle n'existe que dans un programme de séquence ou dans un clip non encore aplati :
un clip cuit pour le jeu n'a plus de courbes à clés, seulement des pistes du codec.

### 3.42 Les panneaux de l'éditeur

Le premier éditeur existe depuis P3 ; ce design y apporte ses panneaux (DEC-063), écrits avec les
composants communs de l'interface (DEC-265 : aucune ligne, aucun champ dessiné à la main), qui
n'appellent **que** des commandes de §9 (règle n°3, PIL-3).

| Panneau | Ce qu'il montre | Gestes, et la commande de chacun |
|---------|-----------------|----------------------------------|
| **Squelette** | arbre des os (ordre cuit, niveaux en couleurs), os virtuels, os de combat, modèle d'objectifs, miroir | sélectionner un os (`anim.skeleton.get`), voir un niveau (`anim.preview.set_level`), marquer un os de combat (`anim.skeleton.set_combat_bone`, recuit) |
| **Clip** (dans l'outil de séquence) | bloc source, couches, événements, marques, fenêtres, courbes, contacts annotés, bornes cuites | §3.40.1 ; `anim.clip.event.add`, `anim.edit.key_bone`, `anim.edit.flatten`, `anim.clip.recook` |
| **Codec** | taille, rapport, erreur maximale et au 99e centile sur la coque, os qui coûtent le plus de bits, comparaison avec la version précédente | `anim.clip.error_report`, `anim.clip.recook` avec réglages |
| **Programme** | table d'états montrée comme un graphe (lecture), transitions et genres, champs de mélange (triangulation visible, point courant), couches et masques, appels de solveurs | ouvrir le fichier source ; `anim.program.compile`, `anim.preview.set_param`, `anim.state.force` |
| **Personnage en jeu** | trace d'un personnage (§3.38) : niveau, état, poids, durées par étage, résidus, sondes | `anim.character.trace`, `anim.state.force`, `anim.action.play`, `anim.level.force` |
| **Reciblage** | deux squelettes côte à côte en pose de reciblage, chaînes colorées par confiance, paires douteuses en orange, résultat sur un clip d'essai | `anim.retarget.pair`, `anim.retarget.set_pose`, `anim.retarget.preview`, `anim.retarget.cook` |
| **Visage** | contrôles actifs, correctifs, os, formes, cartes ; curseurs de contrôles | `anim.face.set_control`, `anim.face.stats` |
| **Recherche de mouvement** | base (traits, taille), dernière requête et coût par trait, échantillon choisi, trajectoire voulue dans la vue | `anim.match.explain`, `anim.match.build` |
| **Foule** | nombre de figurants par niveau, coût de la carte, seaux de phase, replis | `anim.crowd.stats`, `anim.level.thresholds` (réglages) |
| **Budget** | durée et quota de chaque famille, personnages descendus de niveau | `anim.stats`, réglages `frame.family.anim_*.budget_permille` |

**Les outils de la vue 3D** : manipulateur d'os (pose d'une clé dans la couche active), cibles
d'objectifs (déplacer une cible de pied ou de main en aperçu), dessin des bornes, des contacts, des
sondes de sol et des trajectoires, par les modes de diagnostic du rendu (`014-rendu-de-la-scene` §3.19).

### 3.43 Le format de la trace d'un personnage

`anim.character.trace { entity, steps }` rend, pour les `steps` derniers pas (au plus
`anim.debug.trace_steps`, défaut 120), une liste d'enregistrements JSON (PIL-6), un par pas :

```json
{
  "step": 128934,
  "level": 0,
  "cadence_steps": 1,
  "state": { "machine": 0, "state": "ground", "transition": null },
  "players": [ { "clip": "walk_fwd", "tick": 4521, "speed": 1.0, "weight": 0.71 },
               { "clip": "run_fwd",  "tick": 3310, "speed": 1.0, "weight": 0.29 } ],
  "action": null,
  "root_travel": { "translation_m": [0.0, 0.0, 0.0287], "yaw_deg": 0.12 },
  "solvers": [ { "solver": "leg_hinge", "chain": "leg_l", "iterations": 0, "residual_m": 0.0 } ],
  "ground": [ { "foot": "foot_l", "height_m": -0.012, "age_steps": 1, "source": "heightfield" } ],
  "events": [ { "event": "foot_l_down", "tick": 4520, "class": "B" } ],
  "cost_ns": { "authority": 310, "pose": 4120, "solve": 1860, "face": 0, "match": 0 },
  "published": true
}
```

Les noms sont rendus par la table nom → identifiant des outils ; ils sont marqués « non fiables » quand
ils viennent d'un document (PIL-9). L'enregistrement de la trace ne coûte rien tant qu'aucun client ne la
demande (drapeau par voie) ; demandée, elle écrit dans un anneau réservé à la demande, hors du chemin
d'un personnage non tracé.

### 3.44 Le chargement, la résidence et le rechargement des assets d'animation

Chaque type d'animation fournit sa **moitié d'exécution** du contrat par type (`RuntimeKind`,
`017-chargement-des-assets-en-continu` §4) ; le chargement, la résidence et la poignée (`AssetHandle`,
DEC-338) sont à `017` et `018`.

| Type | `prepare` (par pas, en tâche de fond, jamais bloquant) | `install` (lot de service, budgeté) | `swap` (rechargement à chaud) |
|------|-------------------------------------------------------|-------------------------------------|-------------------------------|
| squelette | vérifier la version et l'empreinte ; préparer `SkeletonGpu` | créer les magasins de lots de ce squelette (capacité réservée) ; envoyer `SkeletonGpu` | refusé si `shape_hash` change pendant qu'un personnage l'emploie (`anim.swap_shape_changed`) ; sinon remplacement entre deux pas |
| clip | **transcoder** l'archive vers le format d'exécution (§3.11), par segments, un nombre borné de segments par appel | enregistrer dans la table des clips de la piste ; si un figurant l'emploie, envoyer ses octets dans la table des clips résidents de la carte | le tick de chaque lecteur est gardé (ramené à la nouvelle durée si besoin) ; la pose passe par une inertialisation |
| peau | aucun calcul : octets d'exécution | envoyer les flux de peau dans des plages (`RangeBuffer`) ; réserver les plages de sommets déformés | entre deux images, plages échangées |
| visage | vérifier ; préparer les CSR | envoyer `B`, `C` si des formes sont sur la carte | entre deux pas ; contrôles gardés |
| base de recherche | vérifier ; pas de transformation | aucune copie : lue en place | la recherche suivante emploie la nouvelle base |
| programme | vérifier les références (clips, solveurs, modules pris) | relier aux magasins (un magasin par clé (squelette, niveau, programme)) | la classe A garde son état par **nom d'état** (table de correspondance cuite) ; un état disparu passe à l'état d'entrée, par inertialisation |
| carte de reciblage | vérifier | — | entre deux pas |

**Résidence** : un clip qui n'est employé par aucun personnage depuis `anim.residency.idle_release_s`
(défaut 30 s) se déclare **libérable** au client de résidence de `017` (`ResidencyClient`) ; la
décision de le décharger est celle du budget de mémoire de `017`, jamais de l'animation. Un programme
déclare ses clips « préchargés » (tous ses clips) ou « à la demande » (les grosses bibliothèques
d'actions) ; un clip à la demande pas encore résident fait jouer la **pose de repos** du lecteur, sans
attendre, et compte `anim.clip_not_resident` ; une demande de chargement de classe `Visible` part au
pas de la requête (`017`).

**Aucun chargement dans un pas** (D13) : `prepare` et `install` sont des étapes de `017` ; un pas lit
seulement la table des clips publiée.

### 3.45 Les sorties « jeu livré », « test » et « serveur »

| Sortie | Ce qui est dans l'animation livrée |
|--------|------------------------------------|
| production | modules pris par le projet ; commandes de lecture et de pilotage de jeu ; **ni** trace, ni diagnostic, ni anneau de classe A (marque `test`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) |
| test | tout, dont les outils de §3.38 (PIL-13 : une IA joue, lit l'état, rejoue) |
| serveur | classe A seule : `anim_authority`, `anim_combat_bones`, événements de classe A ; aucun magasin de pose, aucune passe, aucun visage, aucune recherche (sauf `anim.match.authoritative`) ; les paquets d'un serveur n'ont pas les données de pose ni de peau (`018`, EX-24 de sa spec), mais gardent **les pistes de racine, les tables d'événements de classe A et les os de combat** des clips : le cuiseur des clips les sort dans une charge à part, déclarée `keep_on_platform_without(animation)` (`CookKind` de `018`) |

L'essai `server_build_has_class_a_only` construit la sortie serveur et vérifie qu'aucun système de
classe B n'est dans le graphe, et que les pistes de racine et les os de combat sont dans ses paquets.

### 3.46 Le film image par image et le rejeu exact (DEC-181)

- **Mode `lockstep`** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, points 2 et 4) : N pas puis une image, sans interpolation
  devinée ; l'animation y est une **fonction du numéro d'image** : la classe A avance par pas entiers,
  la pose affichée est celle du dernier pas (τ tombe sur un pas), la foule est échantillonnée au tick
  exact. Deux rendus du même plan donnent les mêmes poses au bit près sur la même machine
  (`lockstep_animation_is_a_function_of_image_number`).
- **Extraction à un instant** (`sample_at`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : la carte résout la pose à l'instant demandé
  depuis les deux échantillons qui l'encadrent ; un rendu à flou de mouvement par sous-images
  (accumulation temporelle du séquenceur, DEC-182) demande plusieurs instants dans l'image
  (`anim.gpu.max_instants_per_image` s'élève pour ce rendu, réglage de session).
- **Rejeu** : la classe A se rejoue à l'identique (commandes et quotas relevés) ; la classe B se
  recalcule et donne la même pose sur la même machine et la même sortie (pas d'état caché, départs à
  chaud compris : l'état est dans le magasin, rejoué depuis le début du relevé) ; entre machines, seule
  la classe A est promise identique.
- **Code temporel** : un clip enregistré garde le code temporel de sa source quand elle en a un
  (`RationalTime` et `TimecodeFormat`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; la capture en direct (P9) entre par
  `LivePoseSource` (§3.24) datée par l'horloge extérieure de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.

### 3.46.1 Ce que ce design ne fait pas ici, et où

| Sujet | Où |
|-------|----|
| document de séquence, transport, auto-clé, éditeur de courbes, plans, prises, rendu de séquence | design du séquenceur (`367`) |
| capture en direct d'un acteur (réseau, appareils) | P9 (production virtuelle) ; l'entrée `LivePoseSource` est réservée ici |
| squelette et poids de peau automatiques | outil d'éditeur de P8 (DEC-135) |
| modèles appris entraînés | P8 (DEC-180) ; l'interface est ici |
| simulation des vêtements et des cheveux | rendu des personnages (P3) et physique (P5) ; la peau de ce design déforme le maillage de base ; un vêtement simulé écrit ses sommets dans la même table de sommets déformés |
