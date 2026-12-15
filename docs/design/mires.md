# Design — Les mires du moteur

| | |
|---|---|
| **Chantier** | P1 pour la crate `t3dd_test_scenes` et les lots du cœur (DEC-285 (1) : l'optimisation du moteur déjà écrit) ; P2 pour les mires de la fenêtre ; les familles de l'image arrivent avec P3, P3b, P3c, P4, P6 et P10, par le design de leur chantier (§3.9, §14) |
| **Statut** | BROUILLON |
| **Date** | 2026-12-02 |
| **Specs d'entrée** | aucune spec propre (une mire n'est pas un système étudié) ; tient lieu d'entrée : `docs/regles/05-criteres-chiffres.md` et l'étude `docs/references/trillion3d-mires-et-niveaux-de-detail.md` ; specs des systèmes jugés : `upscaling-temporel.md`, `illumination-globale.md`, `ombres-virtuelles.md`, `geometrie-virtualisee.md`, `texturing-virtuel.md`, `monde.md`, `presentation-et-latence.md`, `renderer-scene-et-culling.md`, `renderer-shading-et-eclairage.md` |
| **Crates concernées** | `t3dd_test_scenes` (neuve, couche 5, outil ; sa ligne de `tools/crates.tsv` au chantier P1, §3.9) ; le banc `bench/mires` (neuf) ; plus tard, les crates de mires des familles de l'image, créées par le design de leur chantier (§3.9) |
| **Designs dont celui-ci dépend** | `core.md` (modules, façade), `ecs.md`, `ordonnanceur.md`, `frame.md` (modes d'horloge, commandes datées, `frame.status`), `commandes.md` (registre, terminal, MCP, UTCP, marques `test` et `development`, classes d'effet, confirmation), `reglages.md`, `workspace.md` (étapes de `tools/check.sh`, commandes `dev.*`, `bench/shared`), `gpu.md` (compteurs, `gpu.timing.get`, lectures, backend de référence), `presentation.md` (fenêtres et leurs modes, marqueurs d'image, heure d'affichage, `bench/latence`, `bench/pacing`) |

---

## 0. En mots de tous les jours

**Ce qu'est une mire.** Une mire est une petite scène d'essai, fabriquée par le programme
lui-même (aucun fichier à charger), faite pour montrer **un seul** phénomène : une traînée
derrière un objet qui bouge, une ombre qui tremble, un objet qui « saute » quand il change de
niveau de détail, une image qui arrive en retard. On sait d'avance à quoi doit ressembler la
bonne image. La mire a deux usages :

- **on la regarde** : elle se joue à l'écran en boucle, avec deux phrases, « ce qu'elle montre »
  et « à quoi ressemble une bonne image » ; tant que le moteur ne sait pas écrire du texte sur
  l'image (il l'apprend avec le premier éditeur), les deux phrases s'écrivent dans le titre de la
  fenêtre et au journal ;
- **elle juge** : elle mesure le phénomène et rend un verdict, vert ou rouge, avec un chiffre.
  Si le défaut revient un jour, elle vire au rouge. Et pour être sûr qu'elle sait voir le défaut,
  chaque mire a un **défaut volontaire** que l'on peut allumer : avec lui, elle doit virer au
  rouge ; sinon c'est la mire qui est fausse. Une mire n'entre dans la liste qu'avec ce défaut.

Dans le reste du dépôt, **l'image fixe que montre la première fenêtre** s'appelait aussi « mire » :
ce design l'appelle **« image d'essai »**, et demande aux autres documents d'en faire autant
(§15). Une mire, ici, est toujours une scène d'essai qui juge.

Chaque système du rendu se code **contre sa mire, dès son premier lot** : la mire existe avant
ou avec le système, et un lot ne fusionne pas tant que sa mire est rouge. On ne découvre plus une
lenteur ou un défaut d'image après coup.

**Trois façons de juger**, selon ce que l'on veut savoir :

1. **compter le travail** (combien d'objets parcourus, combien d'envois à la carte graphique,
   combien de réveils) : le compte jugé est le même sur toutes les machines, il se vérifie à chaque
   contrôle, sans dépendre de la vitesse de la machine ;
2. **comparer des images** à une image juste, calculée à la main ou rendue par le moteur dans un
   mode de référence lent mais exact ;
3. **chronométrer sur un vrai écran**, en plein écran, à la vraie cadence de l'écran : la cadence,
   la régularité, le retard entre le geste et l'image. Les chiffres publiés viennent de la machine
   de mesure, une mesure à la fois ; une autre machine peut se chronométrer aussi, et ses chiffres
   ne valent que pour elle.

**Les mires, et à partir de quand elles tournent.**

| La mire | Ce qu'elle montre | Ce qu'on mesure | À partir de quand |
|---------|-------------------|-----------------|-------------------|
| Repos du cœur | un monde où rien ne bouge | aucun calcul, aucun réveil, aucune mémoire prise | **dès la validation de ce design**, sur ce que le moteur compte déjà |
| Lois d'échelle du cœur | des mondes de mille à un million d'objets, dont peu bougent | les objets relus suivent ce qui bouge, jamais la taille du monde | **dès la validation**, pour ce que le moteur compte déjà ; la preuve complète quand le monde d'objets saura dire ce qu'il a lu (une demande faite à son design) |
| Repos d'une fenêtre | la fenêtre ouverte, rien ne bouge | aucune image refaite, aucun envoi à la carte | dès la première fenêtre, après la porte de P1 |
| Cadence sous charge | une barre qui traverse une règle graduée, plein écran | images à l'heure, régularité, images perdues, sous charge de la carte et du processeur | dès que la fenêtre sait dater ses images |
| Latence | une bande que la souris fait tourner | le temps entre le geste et l'image affichée | dès que la fenêtre suit la souris, que son banc de latence existe, et que la fenêtre accepte un petit crochet d'essai pour son défaut volontaire (une demande faite à son design) |
| Lois d'échelle du rendu | d'un objet à un million, une vue vide, de petits et de grands écrans | le travail de la carte suit ce que l'on voit, pas le monde | avec le premier rendu (P3) |
| Mouvement | un objet et la caméra qui bougent à quatre vitesses, une coupure de plan | aucune traînée, aucun bord déchiré | P3 |
| Images fantômes | un objet coloré qui glisse puis s'arrête, une mire par mémoire d'image | aucune couleur laissée là où l'objet n'est plus | P3 (lissage), P3c (lumière, ombres, reflets, brouillard) |
| Lumière directe | une salle à lumières de toutes tailles ; le « four » de matières | énergie conservée, reflets de lampes jamais écrêtés | P3 |
| Lumière indirecte | des pièces colorées, des pièces fermées, un couloir à deux rebonds | la bonne teinte, aucune fuite, aucun retard | P3c, puis P10 |
| Reflets | un hall à miroirs et métaux de toutes rugosités | un reflet ne disparaît pas quand l'objet sort de l'écran | P3c, puis P10 |
| Ombres | une cour au soleil bas, fils, grillages, objets qui bougent | ni trous, ni tremblements, ni fuites ; peu de pages refaites | P3c, puis P10 |
| Niveaux de détail d'un objet | une avenue d'objets de 2 m à 5 km | pas de saut visible, pas de trou, rien de fin qui disparaît | P3 et P4, puis P10 |
| Niveaux de détail du monde (« HLOD ») | un quartier de plusieurs kilomètres, une traversée rapide | pas de saut ni de trou à la bascule, tout arrive à temps | P6 |
| Scintillement | un mur de cartes d'essai plus fines qu'un pixel | la part des pixels qui scintillent sur une vue immobile | P3 |
| Cadence de l'éditeur | l'éditeur en plein écran, la vue 3D qui tourne | images à l'heure, coût de l'interface | avec le premier éditeur (P3b) |

**Ce qui tourne tout de suite, et ce qui attend quoi** (c'est la demande première : « optimisé dès
le départ ») :

- **tout de suite, dès la validation** : le repos du cœur et les lois d'échelle du cœur, sur ce qui
  est déjà fusionné (le monde d'objets, l'ordonnanceur, la boucle de la simulation, le compteur de
  mémoire) : pas joués et pas endormis, images, réveils, tâches lancées, mémoire prise, lignes que
  le système de la mire reçoit. Puis les outils de comparaison d'images, écrits d'avance pour que le
  premier rendu ait ses mires le jour où il arrive, après une recherche des brevets sur l'une des
  mesures ;
- **quand le monde d'objets saura dire ce qu'il a lu** (une demande faite à son design, qui la place
  dans un de ses lots) : la preuve qu'un bloc d'objets où rien n'a bougé n'est jamais relu ;
- **quand la façade du moteur sera fusionnée** : les commandes des mires, leur programme, la série
  de mires, et le contrôle automatique de chaque lot qui touche un système jugé, une fois acceptées
  deux petites demandes à d'autres documents (la marque qui tient les mires hors d'un jeu livré,
  l'étape du contrôle) ;
- **dès la première fenêtre, après la porte de P1** (comme tout le code de la carte graphique et de la
  fenêtre qui n'est pas sur le chemin de la première fenêtre) : le repos de la fenêtre, compté sur les
  images ; les envois à la carte et les réveils se chronomètrent d'abord, et se comptent quand la carte
  et la fenêtre sauront les compter (une demande faite à leurs designs) ; le lot du rythme de la
  présentation est prié de ne fusionner qu'avec cette mire verte ;
- **dès que la fenêtre sait dater ses images**, puis suivre la souris : la cadence en plein écran ;
  la latence attend en plus le petit crochet d'essai demandé à la fenêtre pour son défaut volontaire.

Les lots de la carte graphique et de la fenêtre qui avancent en ce moment n'ont pas encore de mire
qui les juge : la première arrive avec la première fenêtre, et chaque lot suivant de ces systèmes se
juge contre elle.

**L'éditeur** (le programme qui montre déjà une fenêtre, appelé « aperçu » jusqu'au 2026-12-03 et
devenu ce jour-là l'éditeur du moteur, avec son design `editeur.md`) n'a pas de mire écrite par ce
design : sa mire est celle de la cadence de l'éditeur, en plein écran, sur le même modèle que
« cadence sous charge » ; elle juge sa vue 3D qui tourne, qui attend le rendu du moteur (P3b), et son
lot est nommé par `editeur.md`. Sa chute de cadence en plein écran reste un défaut ouvert, à corriger
dans l'éditeur lui-même. *(Accord du 2026-12-03, §15.)*

**Une question pour vous**, en fin de document (§13.4) : à quel moment une série de mires peut
occuper votre écran en plein écran. Les autres choix sont tranchés par les règles déjà écrites :
la comparaison avec Unreal reste aux trois scènes de comparaison prévues, et relever un seuil
reste votre décision.

---

## 1. Objectifs et non-objectifs

**Objectifs.**

1. Donner à tout le moteur **un seul contrat de mire** : un monde fait par du code et sa graine,
   la bonne image connue, ce qu'elle mesure, une preuve chiffrée qui passe ou échoue, le défaut
   volontaire qui la fait virer au rouge, le niveau de qualité nommé, la résolution, l'horloge, ce
   qui la rend reproductible (§3.2).
2. Dire **comment s'articulent** une mire, un banc de `bench/` et une scène de comparaison
   `cmp-*`, sans doublon (§3.3).
3. Dresser **la liste des mires, une par phénomène**, avec pour chacune la scène, la mesure, la
   source du seuil, le chantier et le lot où elle devient jouable, et le système qui se code contre
   elle (§3.5 à §3.7).
4. Écrire **en entier la famille de l'optimisation** (repos, cadence et temps d'image, latence, lois
   d'échelle) et ce qui en tourne dès maintenant (§3.5, §3.6, §14).
5. Dire **par quoi une mire connaît la bonne image** (Q-1) et **comment elle lit la présentation
   réelle** à l'écran sans navigateur (Q-4) (§3.4, §3.6).
6. Dire **comment elles se lancent, où elles vivent, ce qu'un rapport dit en première ligne, ce qui
   s'efface** (§3.8 à §3.10).

**Non-objectifs.**

- **Les détails de chaque mire de l'image** (la géométrie exacte de chaque scène, les poses, les
  cas) : ils s'écrivent dans le design du système jugé, qui nomme sa mire et son lot (§3.7, règle
  R7). Ce design donne leur cadre, leur mesure et leur place ; leurs scènes y sont **esquissées**
  et dites « à détailler » (§13.3).
- **La comparaison avec Unreal** : elle reste aux bancs `cmp-*` (C-10, C-11) ; une mire n'est pas
  une scène de comparaison (§3.3).
- **La mesure d'écart et de stabilité de C-11** (question O-18) : elle se tranche dans
  `image-finale.md` (P3c) ; les mires la prennent le jour où elle est arrêtée (§3.4).
- **Le nombre de niveaux de qualité** (Q-2) : `niveaux-de-rendu.md` (P3).
- **La règle de bascule des niveaux de détail du monde** (Q-3) : `monde.md` (P6) ; la mire du monde
  doit pouvoir la juger (§3.7).
- **Une mire propre au code de l'éditeur** : sa mire, `editor-cadence`, et son lot sont demandés à
  `editeur.md` (§3.11 ; accord du 2026-12-03, §15).

**En quoi ce système fait mieux que le moteur étudié.** Le moteur étudié a des essais qui comparent
des captures à des images gardées, et des relevés de performance séparés de ces essais ; sa latence
ne se mesure que par un outil d'un fabricant de cartes, absent sous Metal (LAT-F8).

| Ce que le système fait mieux | Par rapport à quel constat | Mesure qui le montrera |
|------------------------------|----------------------------|------------------------|
| **Chaque phénomène a une preuve qui échoue, et la preuve est prouvée** : un défaut volontaire nommé la fait virer au rouge ; une preuve qui n'a rien lu échoue par son nom | essais par captures gardées, qui passent si la capture a dérivé avec le défaut ; mires du moteur web jugées à l'œil, faute de preuve (étude 3.c, point 8) | l'essai `every_scene_turns_red_under_its_mutant` (§12) : chaque mire de comptes et d'images du catalogue rouge sous chacun de ses mutants, verte sans ; les mires qui chronomètrent jouent leurs mutants dans `test_scenes.batch.run`, sur la machine de mesure |
| **Le coût se prouve en travail compté**, identique sur toute machine, à chaque contrôle, au lieu d'un temps relevé sur une seule machine | relevés de temps séparés des essais ; TSR-F2, LUM-F1, VSM-F4, NAN-F4, VTX-F1, WLD-F7 (travail refait quand rien ne change) | les preuves `idle-core`, `scale-core`, puis `scale-render` : `travail ≤ a · contenu + b`, 0 au repos, à l'étape `mires` de `tools/check.sh` (§12) |
| **La cadence et la latence se jugent sur l'heure d'affichage réelle**, sur chaque plateforme, Metal compris, en plein écran à la définition de l'écran | LAT-F8, LAT-F14, LAT-F16 | `cadence-under-load` : la régularité sous charge, publiée par `bench/mires` et jugée par la règle de C-6 ; `latency` : C-7, publié par `bench/latence` ; tous deux avec la machine, la commande, le commit, « plein écran : oui » |
| **Les preuves d'image sont relatives** (le jumeau, le monde frais, le mode de référence rendu sur le même appareil), donc valables d'un pilote et d'un backend à l'autre | captures gardées qui changent avec le pilote | le plancher A/A de chaque mire (deux parties du même chemin : écart nul ou sous le plancher), publié à côté de chaque chiffre |
| **Le moteur énonce, la mire vérifie** : les longueurs d'histoire, le nombre d'images pour suivre un mobile et pour oublier sont lus dans le moteur, jamais fixés dans la mire | TSR-F7, LUM-F14 (retard non borné de façon lisible) | les mires d'images fantômes lisent la valeur déclarée par chaque passe et échouent si le moteur ne la tient pas |

**C-10 et C-11.** Ce design ne rend rien : il n'apporte pas d'image par seconde. Il rend **visibles
tôt**, phénomène par phénomène, les deux critères qui ne se mesurent qu'aux bancs `cmp-*` : une
lenteur (`scale-render`, `cadence-under-load`) ou une image moins belle (familles de l'image) se voit
dans le lot qui la cause, pas au rapport de chantier. C-10 et C-11 restent mesurés par les `cmp-*`.

---

## 2. Exigences reprises

Ce design n'a pas de spec propre. Ses exigences sont celles de l'étude (propositions `EX-#` de
`trillion3d-mires-et-niveaux-de-detail.md`, partie 4) et des critères de `05-criteres-chiffres.md`.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` un petit monde fait par du code, la bonne image connue, deux phrases, une preuve qui échoue ; un défaut trouvé sans mire reçoit sa mire d'abord | étude | **retenu** : §3.2 (contrat), règle R6 (§3.1) |
| `EX-2` la même mire à l'œil et par la preuve, même code | étude | **retenu** : un seul monde, deux modes (`show` et `run`), §3.8 |
| `EX-3` une mire de traînée par histoire gardée, plus une qui les mêle | étude | **retenu** : famille « images fantômes », §3.7 |
| `EX-4` zéro image de retard pour suivre un mobile ; images d'oubli lues dans le moteur | étude (ordre du mainteneur au moteur web) | **retenu en partie** : la mire lit la valeur que chaque passe déclare et vérifie qu'elle est tenue (règle R4) ; la valeur elle-même est un choix du design de la passe (`upscaling.md` et suivants), avec la recommandation « zéro pour suivre » (§13.3) |
| `EX-5` plusieurs cadences, vitesses, résolution qui varie en plein mouvement | étude | **retenu** : régimes de §3.2 (vitesses, plafonds de cadence, résolution dynamique) |
| `EX-6` niveau de qualité nommé, jamais automatique, dit en première ligne | étude | **retenu** : règle R3 ; première ligne du rapport, §3.10 |
| `EX-7` plancher A/A ; seuils qui ne font que baisser | étude | **retenu** : §3.4.4 ; la marge de départ n'est pas celle du moteur web (5 % + 0,002) mais le bruit mesuré de la mire (DEC-103) ; relever un seuil revient au mainteneur (DEC-264), par une commande qui demande son accord (§9) |
| `EX-8` preuve de coût qui compte le travail ; rien au repos, rien sur une vue vide, rien qui grandisse plus vite que le contenu | étude | **retenu** : lois L-REPOS, L-VIDE, L-CONTENU (§3.4.2) |
| `EX-9` cadence sur la présentation réelle, paires de charges | étude | **retenu** : `cadence-under-load`, §3.6 |
| `EX-10` saut d'un niveau de détail mesuré | étude | **retenu** : `object-detail`, §3.7 |
| `EX-11` quartier à cellules colorées, coutures, intérieurs, conduite rapide | étude | **retenu** comme esquisse de `world-detail`, détaillée par `monde.md` |
| `EX-12` aucune mire sans sa preuve | étude | **retenu** : règle R1 ; une mire n'entre au catalogue qu'avec sa preuve et son mutant |
| `EX-13` construction des niveaux du monde à partir des objets d'origine, clé par contenu | étude | **hors de ce design** : à `monde.md` et `assets.md` ; transmis en §15 « Demandes » |
| `EX-14` limites du navigateur réduites à l'export seulement | étude | **retenu** : les mires ne bornent rien ; aucune limite du web ici |
| `EX-15` mire de la cadence de l'aperçu de l'éditeur en plein écran | étude | **retenu** : `editor-cadence` juge l'éditeur (l'aperçu d'alors, devenu l'éditeur le 2026-12-03), en plein écran, la vue 3D qui tourne (P3b), à son lot nommé par `editeur.md` (§3.11 ; accord du 2026-12-03, §15) |
| `EX-16` lancer le compilateur du moteur web pour donner un niveau de détail du monde à une mire | étude | **rejeté** (§11) : la mire jugerait le compilateur du moteur web, pas le nôtre ; et ses niveaux de détail du monde reprennent des noms et des valeurs que le web tient du moteur étudié (étude, partie 3.e). DEC-285 (3) en tire des notions, par lecture |
| C-2, C-3 | règle 05 | chaque partie de mire relève les allocations en régime ; les pipelines créés après le chargement, dès que `gpu-L6` est fusionné (§3.4.5) |
| C-4 | règle 05 | **non publié ici** : il reste à `bench/ecs-scaling` (`ecs-L9`) ; `scale-core` vérifie seulement que les lignes reçues et publiées ne changent pas avec le nombre de workers ; les tâches lancées en dépendent, le découpage en lots suivant le nombre de participants (`ordonnanceur.md` §3.7) (§3.5, D2) |
| C-5 | règle 05 | `idle-core`, `idle-host` ; seuils de `frame.md`, `gpu.md` (DEC-241) et `presentation.md` ; publié par `bench/scene-immobile-cpu` et `bench/scene-immobile-gpu` (§3.3) |
| C-6, C-7 | règle 05 | **C-6** reste publié par `bench/pacing` ; `cadence-under-load` publie la **régularité sous charge**, une mesure à elle, jugée par la règle de C-6 (§3.3). **C-7** : `latency`, publiée par `bench/latence` ; seuils de la règle 05 et de `presentation.md` §12 |
| C-S1 | règle 05 | `scale-render` partage le monde du banc `bench/rendu-1m-instances` (§3.3) ; le seuil reste celui de C-S1 |
| C-10, C-11 | règle 05 | aux bancs `cmp-*` ; les mires ne les mesurent pas (§3.3) |

**Questions de l'étude.**

| Question | Réponse |
|----------|---------|
| `Q-1` un mode de rendu de référence ? | **Oui**, trois sources de vérité, dans cet ordre : la valeur calculée à la main pour un monde simple ; le mode de référence du moteur, demandé à `renderer.md` et `upscaling.md` (P3), puis le tracé de chemins de T-RND-18 (P3c) pour la lumière ; le monde frais et le jumeau pour ce qui bouge. Le rendu hors temps réel d'Unreal (DEC-075) reste à C-11 (§3.4.1) |
| `Q-2` combien de niveaux de qualité ? | à `niveaux-de-rendu.md` (P3). Ce design exige seulement qu'ils se listent par commande et que la mire refuse le choix automatique (règle R3) |
| `Q-3` bascule du monde par distance ou par erreur projetée ? | à `monde.md` (P6). La mire `world-detail` mesure le saut à la bascule en pixels, quelle que soit la règle, et peut donc les départager ; recommandation transmise : une seule règle d'erreur projetée pour tout (§15) |
| `Q-4` mesurer le temps de présentation à l'écran sans navigateur ? | **Oui, déjà conçu** : marqueurs d'image et heure d'affichage rapportée de `presentation.md` §3.14 (Metal : heure de présentation du drawable ; Windows : statistiques de DXGI ; Vulkan : `present_timing`), lus par `present.latency.read` (§3.6) |
| `Q-5` qui écrit les mires dures avant leur preuve ? | personne : une mire n'existe dans le code qu'avec sa preuve (R1). Le design du système jugé nomme sa mire et son lot ; l'implémenteur écrit le monde et la preuve ; le mode « regarder » ne rend jamais un verdict (§3.7) |
| `Q-6` interroger l'autre session du moteur web ? | **Non** : ses seuils et ses chemins sont des indices (T3D-9), le moteur natif mesure les siens ; rien ici n'en dépend |
| `Q-7` licences des dépendances du compilateur web ? | **Sans objet** : ce design n'emploie pas ce compilateur (EX-16 rejeté) |

---

## 3. Architecture

### 3.1 Les règles du design

| # | Règle |
|---|-------|
| R1 | **Aucune mire sans preuve, aucune preuve sans mutant.** Une mire n'entre au catalogue qu'avec sa preuve (un verdict chiffré) et au moins un mutant nommé qui la fait virer au rouge. Le mode « regarder » ne juge jamais. |
| R2 | **Un seuil a une source, jamais inventée** : un critère de la règle 05 ; une loi sans nombre libre (zéro au repos ; `travail ≤ a · contenu + b` avec `b` lu au contenu 0 et `a` lu sur le plus petit contenu non nul, la loi jugée sur au moins deux autres, §3.4.2 ; ce que le moteur déclare) ; sinon « à mesurer d'abord » : la première partie jugée fixe le seuil, plus le bruit mesuré de la mire (aucune marge choisie), et il ne fait ensuite que baisser (§3.4.4). |
| R3 | **Un niveau de qualité nommé, jamais le choix automatique.** Une mire se joue à chaque niveau où la passe jugée a un chemin propre ; avant P3, il n'y a pas de niveau, et le rapport écrit « sans objet ». |
| R4 | **Le moteur énonce, la mire vérifie.** Tout nombre propre à une passe (images d'histoire, images pour suivre, pages par image) se lit dans le moteur, jamais dans la mire. |
| R5 | **Le temps ne se mesure que sur le vrai écran.** Une preuve qui juge un coût compte le travail ; seules les mires de cadence et de latence chronomètrent (et la part chronométrée des mires de repos, au banc), sur une vraie machine avec son écran, en plein écran à la définition de l'écran, une mesure à la fois ; les chiffres publiés viennent de la machine de mesure, ceux d'une autre machine ne valent que pour elle (DEC-148, §3.12). Une mire qui chronomètre ne relit aucune image pendant sa mesure. |
| R6 | **Un défaut trouvé sans mire reçoit sa mire d'abord**, puis sa correction ; la mire est rouge avant la correction, verte après. |
| R7 | **Un système de l'image se code contre sa mire.** Le design du système nomme sa mire et le lot qui l'écrit (le premier lot du système, ou un lot juste avant) ; aucun lot qui touche ce système ne fusionne avec sa mire rouge. Pour les systèmes de P2 déjà en cours, ce design dit au §14 quelle mire arrive après quel lot, et demande au plan l'ordre qui en découle (§15). |
| R8 | **Une mire ne vit jamais dans un jeu livré** (DEC-101) : son module porte la marque `development` par défaut, au plus `test` ; jamais en sortie « production ». |
| R9 | **Rien ne traîne** (DEC-131) : une partie verte ne garde que ses nombres ; une partie rouge garde ses images fautives jusqu'au rapport, puis elles s'effacent. |

### 3.2 Le contrat d'une mire

Une mire est une **description fixe** (des données, compilées) et **un constructeur de monde**.

| Champ | Ce qu'il dit | Règle |
|-------|--------------|-------|
| nom | stable, minuscules à tirets (`idle-core`) | jamais réemployé pour une autre scène |
| famille | `optimisation`, `motion`, `ghosting`, `direct_light`, `indirect_light`, `reflections`, `shadows`, `object_detail`, `world_detail`, `flicker`, `transparency` | une par phénomène |
| « montre » et « bonne image » | deux phrases courtes chacune, en anglais (texte de l'image) ; « montre » dit aussi ce que la mire **ne** couvre **pas** là où on le croirait | affichées en mode regarder : sur l'image quand le moteur sait y écrire du texte (demande au §15), avant cela dans le titre de la fenêtre et au journal |
| constructeur | une fonction pure de la graine et de la charge, qui peuple un monde de l'ECS : entités, composants, lumières, matières par code ; aucun fichier | même graine, même charge : même monde, octet pour octet |
| mouvements | fonctions pures du temps simulé (caméra, objets), qui finissent sur une pose ; une tournée de stations pour les mires lourdes | lus par un système ordinaire de la mire, jamais par le temps réel |
| horloge | `lockstep` de `frame.md` pour une preuve d'image ou de compte (la sortie est une fonction pure du numéro d'image) ; `as_fast_as_possible` pour un compte en temps simulé ; `realtime` pour une mire qui chronomètre | dit en première ligne du rapport |
| régimes | `proof` (petite définition fixe, hors écran) ; `screen` (plein écran sans bord, définition et cadence de l'écran lues ; plein écran exclusif en régime nommé, §3.6) ; `named` (une définition nommée, pour comparer deux machines) ; vitesses (une liste) ; plafonds de cadence (une liste) ; résolution dynamique en plein mouvement (oui ou non, et sa plage) | chaque valeur est un réglage (§9) |
| niveaux de qualité | la liste des niveaux où la passe jugée a son chemin ; jamais `auto` | R3 |
| isolement | les passes coupées pendant la preuve, et pourquoi cela ne cache aucune rencontre jugée ; la mire « rue » de chaque famille ne coupe rien | coupées par commande (`render-graph.md`, demande §15) |
| mesures | les sortes de mesure (§3.4) | — |
| preuves | une ou plusieurs règles, chacune avec la source de son seuil (R2) | — |
| mutants | au moins un : le défaut volontaire, sa forme (une valeur de réglage du système qui coupe l'optimisation jugée ; sinon un système de la mire elle-même ; sinon un crochet d'essai que le design du système déclare) | R1 |
| repères | la graine, l'horloge, le pas, le niveau, la définition, les réglages effectifs (REG-10), le commit, la plateforme et le backend, une ancre de l'apparence et le recensement de ce qui a été dessiné (§3.4.6) | rejouable à l'identique |

Esquisse des signatures (aucun générique dans l'API publique entre crates, D14) :

```rust
pub struct TestScene {
    pub name: &'static str,
    pub family: Family,
    pub shows: &'static str,
    pub right: &'static str,
    pub clock: ClockUse,
    pub regimes: &'static [Regime],
    pub quality_levels: QualityUse,
    pub isolation: &'static [IsolatedPass],
    pub proofs: &'static [Proof],
    pub mutants: &'static [Mutant],
    pub build: fn(&mut SceneBuilder<'_>, &SceneArgs) -> Result<(), TestSceneError>,
    pub motion: fn(&MotionContext<'_>, SimInstant) -> Poses,
}

pub struct Proof { pub name: &'static str, pub measure: MeasureKind, pub rule: ThresholdSource }

pub enum ThresholdSource {
    Criterion(CriterionId),            // C-2, C-3, C-5, C-6, C-7, C-S1
    Law(Law),                          // NothingAtRest, NothingOnEmptyView, BoundedByContent { work, content }
    EngineStated(StatedValue),         // read from the judged pass (R4)
    Measured(ThresholdKey),            // fixed by the first judged run, then only lowered
}

pub struct Mutant { pub name: &'static str, pub form: MutantForm, pub turns_red: &'static [&'static str] }
```

### 3.3 Mire, banc et scène de comparaison : qui fait quoi

| | **Mire** (`t3dd_test_scenes`) | **Banc** (`bench/<nom>`) | **Scène de comparaison** (`bench/cmp-*`) |
|---|---|---|---|
| sa question | « ce phénomène est-il juste ? » | « combien coûte, sur cette machine ? » | « fait-on mieux qu'Unreal ? » |
| son monde | fait par du code, un phénomène | celui qu'il mesure ; **il prend le monde d'une mire quand il en existe un** (pas de second monde du même sujet) | reconstruite à l'identique dans Unreal 5.8 : des assets, une trajectoire, pas un monde par code |
| son verdict | vert ou rouge, avec un chiffre ; prouvé par un mutant | un résultat JSON publié, sa médiane et sa dispersion ; un seuil quand un critère en donne un | C-10 (plancher, cible), C-11 dès P3c |
| où il tourne | partout pour les comptes et les images (CI comprise, sur les backends logiciels) ; sur une vraie machine et son écran pour la cadence et la latence (chiffres publiés : la machine de mesure) | sur la machine de mesure seulement | sur la machine de mesure, avec Unreal |
| qui le lance | la commande `test_scenes.run` (une mire) ou `test_scenes.batch.run` (une série, §3.8), l'étape `mires` de `tools/check.sh`, ou le banc `bench/mires` (qui n'appelle que `test_scenes.batch.run`) | sa commande, un banc à la fois | sa commande |

Ce que cela donne sans doublon :

- **`bench/mires`** est le seul banc de ce design : un lanceur de `test_scenes.batch.run` sur la
  machine de mesure (verrou de la machine de `bench/shared`, première ligne du rapport, un JSON au
  format de `bench/shared`), qui publie les verdicts des mires et ce qui leur est propre : les
  exposants des lois d'échelle, et la **régularité sous charge** par paire de charges (une mesure à
  lui, jugée par la règle de C-6). **Il ne publie ni C-5, ni C-6, ni C-7** : ces critères restent aux
  bancs que leurs designs possèdent (`bench/scene-immobile-cpu` de `frame.md`,
  `bench/scene-immobile-gpu` de `gpu.md`, `bench/pacing` et `bench/latence` de `presentation.md`) ;
  deux bancs ne publient jamais le même critère.
- Ces bancs, encore à écrire, **jouent le monde de la mire du même sujet** au lieu d'en écrire un :
  `idle-core` et `idle-host` pour les scènes immobiles, le monde de `cadence-under-load` sans charge
  pour `bench/pacing`, en gardant chacun ses cas (S1 à S4 de `bench/scene-immobile-cpu`, les cas de
  C-6 de `bench/pacing`). C'est une demande à leurs designs (§15), pas une modification. De même pour
  les bancs du premier éditeur annoncés par `bench/README.md` (`editeur-au-repos`, `editeur-vue-3d`,
  P3b) : ils jouent le monde d'`editor-cadence` (demande à `editeur.md`, §15).
- **`latency`** n'a pas de monde à elle : c'est la scène du protocole de `bench/latence`
  (`presentation.md` §12, pas 2), c'est-à-dire `examples/p2-fenetre` à partir d'`exemple-L2` (la bande
  panoramique tournée par la souris), inscrite au catalogue par référence avec son défaut volontaire
  (§3.5). Le catalogue dit où elle vit et ce qui la juge (C-7) ; C-7 est publié par `bench/latence`.
- **C-4** reste à `bench/ecs-scaling` (`ecs.md`, `ecs-L9`) : `scale-core` ne mesure pas l'accélération
  par worker, elle vérifie que les lignes reçues et publiées restent les mêmes quel que soit le
  nombre de workers ; les tâches lancées, elles, suivent le nombre de participants
  (`ordonnanceur.md` §3.7).
- **`scale-render`** et `bench/rendu-1m-instances` (C-S1) partagent un monde : celui de la mire,
  pris par le banc.
- **Les `cmp-*`** ne prennent aucune mire : leurs scènes doivent exister dans Unreal.

### 3.4 Les mesures

Toutes les mesures vivent **à un seul endroit**, le module `measure` de `t3dd_test_scenes` ; tout
banc ou design qui en a besoin le prend là (DEC-072), y compris le banc de calibration de T-RND-28.

#### 3.4.1 La bonne image (Q-1)

| Source de vérité | Pour quoi | Disponible |
|------------------|-----------|------------|
| **valeur calculée à la main** pour un monde simple : sphère grise dans une boîte aux murs uniformément lumineux (elle doit disparaître dans son mur), plan lambertien sous une lumière connue, inverse du carré d'une source ponctuelle sur un pixel, facteur de forme d'un mur coloré pour la teinte d'un rebond | conservation d'énergie, lumière directe, teinte d'un rebond, à une tolérance tirée de l'échantillonnage | dès P3 |
| **mode de référence du moteur** : échelle 1, N échantillons décalés accumulés, aucune histoire, aucun cache (ombres, lumière indirecte, pages recalculées à neuf), déterministe ; rendu **sur le même appareil** que la partie jugée | tout ce qui garde une histoire ou un cache, l'agrandissement, le scintillement | demandé à `renderer.md` et `upscaling.md` (P3) (§15) |
| **tracé de chemins de T-RND-18** | lumière indirecte, reflets, ombres douces | P3c (première forme), P10 |
| **le jumeau** : même mire, même mouvement, mêmes bruits, la signature de l'objet cachée jusqu'à l'arrêt | traînée d'une passe qui garde son histoire dans les boîtes de l'objet (lissage temporel, ombre de contact) | dès la passe |
| **le monde frais** : un monde construit directement à la pose lue, qui n'a jamais bougé, rendu par les mêmes passes | traînée d'une passe qui porte l'objet plus loin que ses boîtes (lumière indirecte, ombres en cache, reflets) | dès la passe |

Le rendu hors temps réel d'Unreal (DEC-075) n'est **pas** une vérité de mire : il juge C-11 aux
`cmp-*`.

#### 3.4.2 Le travail compté, et ses trois lois

Un compte est lu dans le moteur, par image ou par pas, par passe ou par système : lignes vues et blocs
parcourus par un système de l'ECS, lignes publiées vers le rendu, tâches lancées, soumissions,
groupes de calcul envoyés, sommets, arguments de dessin indirect relus, octets copiés, pages
d'ombre redessinées, réveils, allocations. Chaque compte manquant est une demande à son design (§15).

| Loi | Énoncé | Nombre libre |
|-----|--------|--------------|
| **L-REPOS** | là où rien n'a changé, une passe qui suit le changement ne fait rien : contenu 0, travail 0 | aucun |
| **L-VIDE** | sur une vue où aucune surface n'est vue, chaque programme envoie au plus un groupe par appel, et aucun travail par élément du monde | aucun |
| **L-CONTENU** | `travail(contenu) ≤ a · contenu + b`, où le contenu est ce qui **doit** porter le travail (ce qui bouge, ce qui est vu, les pixels, les lumières qui touchent la vue), jamais la taille du monde. **`b`** se lit sur le monde de contenu 0 (au repos, ou à vue vide : L-REPOS et L-VIDE le fixent à 0 pour une passe qui suit le changement) ; **`a`** se lit sur le plus petit contenu non nul de la série, `a = (travail − b) ÷ contenu` ; la loi se juge sur **au moins deux autres contenus** de la série | aucun : `b` et `a` sont lus sur deux points distincts, la loi se juge sur les autres, et le compte est exact (aucun bruit) |

Une loi se joue sur des **séries** de mondes de même forme : une série où le **contenu** croît (au
moins quatre points, contenu 0 compris : un pour `b`, un pour `a`, deux au moins pour juger), et,
pour montrer que la taille du monde ne compte pas, une série où le **monde** croît à contenu fixe
(par décades), où le travail doit rester celui du plus petit monde de la série, à l'unité près (un
compte exact). Un compte ne dépend pas de la vitesse de la machine : la preuve tourne partout, CI
comprise. **Une loi ne porte que sur un compte que les designs garantissent** : chaque mire nomme les
comptes jugés, et publie sans seuil ceux qui dépendent légitimement d'autre chose que du contenu (le
nombre de workers, la taille du monde à travers le découpage en lots, §3.5).

#### 3.4.3 Les images

| Mesure | Définition | Origine |
|--------|------------|---------|
| **distance FLIP** | moyenne, 95e centile et pire pixel de la distance FLIP (0 identique, 1 opposé) contre la vérité de l'instant, en LDR après la sortie, et en HDR avant elle | T-RND-28 (FLIP écrit en Rust par nous, d'après les articles ; les valeurs de l'outil d'origine, sous licence BSD-3, gardées comme étalon ; licence et brevets : §10) |
| **résidu de traînée** | sur les pixels que l'objet a quittés, la moyenne signée par bloc de l'écart au jumeau ou au monde frais, comparée au résidu admis (deux histoires chacune sous un pas d'affichage, plus un pas du stockage de l'histoire, lus dans le moteur, R4) | notion du moteur web (classe 3, du mainteneur) |
| **mémoire d'une découverte** | l'erreur dans le masque de ce que l'image a découvert, k images plus tard : zéro à tout k, une image sans mémoire ; une chute lente, un fantôme | notion du moteur web (classe 3) |
| **part qui scintille** | sur une vue immobile, la part des pixels qui varient d'une image à l'autre de plus d'un écart pris dans une liste réglée, en millièmes de l'étendue de la sortie ; l'écart se ramène aux pas de quantification de la sortie **lue** (255 pas en sortie 8 bits, 1 023 en 10 bits) | notion du moteur web (classe 3) ; nos niveaux par réglage |
| **saut d'un niveau de détail** | la différence entre deux images consécutives d'un objet qui change de niveau, moins celle que donnerait le mouvement seul (même paire d'images, niveau gelé) | proposition de l'étude (EX-10) |
| **stabilité de C-11** | celle qu'arrêtera `image-finale.md` (O-18) ; d'ici là, la part qui scintille | O-18 |

Toute image se relit **hors de l'image** : par l'anneau de lecture de `gpu.md` (aucune attente), puis
la mesure tourne sur un travail de fond. En horloge `lockstep`, la relecture ne fausse rien : aucune
durée n'est mesurée (R5).

#### 3.4.4 Plancher A/A, seuils, bruit

- **Plancher A/A** : deux parties du même chemin, sur le même appareil, se comparent entre elles ;
  pour une horloge `lockstep` et un backend déterministe, on attend zéro ; ailleurs, le plancher est
  leur écart. **Une erreur sous le plancher n'est pas une mesure** : le rapport l'écrit « sous le
  plancher ».
- **Le bruit d'une mire, et rien d'autre** : aucune marge choisie (R2). Le bruit d'une mesure, sur son
  chemin, est : pour un compte, ou une image sur un chemin déterministe, **zéro** ; pour une image sur
  un chemin qui ne l'est pas, le **plancher A/A** ; pour une mesure répétée (un temps, un intervalle),
  la **règle de DEC-103**, lue dans `bench/shared` (`noise.rs`, réglage `dev.bench.noise_iqr_permille` :
  deux fois le plus grand écart interquartile des parties), jamais réécrite ici (DEC-072). La marge
  de 5 % plus 0,002 du moteur web n'est qu'un indice, publié à côté du seuil, jamais appliqué.
- **Seuil mesuré** : une mire neuve, ou un chemin neuf (backend, niveau, régime), n'a pas de fichier de
  seuils ; sa première partie jugée verte (l'agent qui conduit l'a regardée, et chaque mutant de la
  mire a viré au rouge dans la même série) le crée par **`test_scenes.threshold.write`** (§9), à la
  valeur mesurée plus le bruit de la mesure ; la commande refuse si le fichier existe, ou si un
  mutant n'a pas été joué rouge. Un fichier par mire, par chemin.
- **Ne fait que baisser** : `test_scenes.threshold.tighten` abaisse un seuil à la mesure d'une partie
  verte plus son bruit ; elle refuse si une valeur monterait.
- **Le relever revient au mainteneur.** Relever un seuil retire une promesse : DEC-264 le réserve au
  mainteneur, et DEC-080 veut qu'un défaut de performance se corrige, pas qu'il se fige dans un seuil.
  La commande `test_scenes.threshold.raise` existe donc (règle n°3), mais elle exige le numéro de la
  décision du mainteneur qui l'accorde (dans ce dépôt, une ligne de `docs/plan/decisions.md`) et la
  raison, porte la classe `destroy` (elle retire une promesse) et passe donc par la confirmation d'une
  personne que `commandes.md` (§3.9.2) impose par défaut sur toute surface d'agent ; elle garde la
  version d'avant (`backup.restore`). Elle écrit le fichier par un travail de fond, qui reçoit
  `JobCtx::replace_files`, offert au travail d'une commande marquée destructrice (`commandes.md`
  amendement 43 point 68 (a) et (c)).
- **Une mesure qui ne lit rien échoue par son nom** : un mouvement qui n'a balayé aucun sillage, une
  vue qui n'a jamais tenu, un cas lu à aucun instant, un compte resté absent.

#### 3.4.5 Ce que chaque partie vérifie en plus, gratuitement

Toute partie de mire, quelle que soit sa famille, relève et juge aussi ce que son hôte sait déjà
dire ; ce qu'il ne sait pas encore dire, le rapport l'écrit « sans objet », avec le lot qui
l'apportera, comme pour le niveau de qualité (R3) :

- **C-2** : dans un build à allocateur qui compte, les allocations en régime, après l'échauffement
  (dès `mires-L1a` : `t3dd_alloc`, option `counting`, est fusionné) ;
- **C-3** : `gpu.pipeline.status` après la fin du chargement ; un pipeline créé pendant la mire la met
  au rouge (`gpu.pipeline.created_after_load`) ; jugé dès que `gpu-L6` (pipelines natifs, qui attend
  `shaders-et-pipelines.md` validé) est fusionné ; avant, et pour les mires sans carte graphique,
  « sans objet » ;
- **la validation GPU** : `gpu.validate.status` sans erreur, dès que `gpu-L5` (le vérificateur, qui
  porte les commandes `gpu.validate.*`) est fusionné ; avant, et sans carte graphique, « sans objet » ;
- **D12** : rejouée avec l'origine déplacée (`test_scenes.origin_offset_m`, par exemple à un million de
  mètres), le résultat doit rester celui de l'origine : les mêmes comptes dès `mires-L3` ; la même
  image, sous le plancher A/A (rendu relatif à la caméra exact loin de l'origine, `frame.md`), dès la
  première mire d'image (P3).

#### 3.4.6 Ancre et recensement : « la mire a-t-elle changé de sujet ? »

À côté des seuils, un fichier d'ancre garde : une grille grossière de la couleur moyenne du premier,
du milieu et du dernier instant (taille réglée), et le **recensement** de ce que le moteur a dessiné
(passes, programmes par empreinte, objets, pages, ce qu'il n'a pas pu dessiner). Une partie dont
l'ancre a trop bougé (tolérances réglées) ou dont un mot du recensement a changé **s'arrête par son
nom** avant tout verdict : un seuil ne se juge que sur la même scène.

### 3.5 La famille de l'optimisation, en entier

| Mire | Scène | Ce qu'on mesure, par quoi | Seuil et sa source | Mutant | Jouable à partir de | Se code contre elle |
|------|-------|---------------------------|--------------------|--------|---------------------|---------------------|
| **`idle-core`** | un monde de l'ECS de taille réglée (`test_scenes.idle.world_size`, défaut lu sur le matériel, §9), dans plusieurs archétypes, aucune entrée, aucun mouvement. En `mires-L1a` : le monde, l'ordonnanceur et le conducteur seuls, en essai d'intégration sur les crates fusionnées, sans façade ; avec les modules du cœur au banc (`mires-L4`, après `core-L7b`). Horloge `as_fast_as_possible` sur une durée simulée réglée (`test_scenes.idle.seconds`, défaut 60 s) : une commande datée sur le pas de la fin termine la partie (la piste endormie y saute, `frame.md` §3.11), et le pas qu'elle réveille est exclu du compte ; puis `realtime` au banc | **comptes qui existent aujourd'hui** (`mires-L1a`) : pas joués et pas sautés endormis, images, réveils du conducteur (`frame.status`, `t3dd_frame`) ; tâches lancées (`task.status`, compteurs de `t3dd_tasks`) ; allocations (l'allocateur qui compte de `t3dd_alloc`) ; **comptes demandés** (`mires-L1b`) : exécutions et lignes vues par système (statistiques de nœud, demande à `ecs.md`, §15) ; **au banc seulement** : réveils du processus et temps processeur par seconde | **C-5 côté processeur**, seuils de `frame.md` §3.10 (pas, images, allocations, piste endormie : 0 ; réveils ≤ 1 par seconde ; ≤ 1 ms de processeur par seconde sur la machine de mesure) | `idle_writer` : un système de la mire déclaré `always`, qui écrit par tranche brute (`write_all`) : il tourne à chaque passage, marque ses blocs et garde la piste éveillée (`ecs.md` §3.6) ; des pas sont joués, la preuve vire au rouge. `idle_timer` : une échéance (`WakeAt`) que la mire repose tous les `test_scenes.mutant.timer_period_steps` pas ; la piste se réveille, la preuve vire au rouge | **`mires-L1a`**, dès la validation (comptes qui existent) ; **`mires-L1b`** (comptes par système) ; **`mires-L4`** au banc (réveils, temps) | `ecs`, `ordonnanceur`, `frame`, et tout module du cœur qui s'ajoute |
| **`scale-core`** | deux séries (§3.4.2). **Série du monde** : des mondes de `test_scenes.scaling.sizes` entités (défaut 10³ à 10⁶), dont `test_scenes.scaling.movers` bougent (défaut 1 000). **Série du contenu** : un monde de `test_scenes.scaling.content_world_size` entités, dont bougent tour à tour les nombres de `test_scenes.scaling.mover_counts` (défaut 0, 10, 100, 1 000, 10 000). Deux formes : les mobiles dans leur propre archétype ; les mobiles éparpillés parmi les immobiles, leur position suivie ligne par ligne (`tracking = rows`). Un système de mouvement de la mire écrit par tranche suivie ; un système lecteur de la mire lit par `for_each_changed` (le lecteur aval jugé) ; la publication vers le rendu est celle du conducteur | **comptes par pas, qui existent aujourd'hui** (`mires-L1a`) : lignes que le lecteur de la mire reçoit (comptées par lui), tâches lancées, allocations ; les lignes reçues et publiées à 1, 2… workers jusqu'au nombre que l'ordonnanceur donne à l'image ; lignes publiées vers le rendu, sur les voies de publication de l'emplacement de frame (`t3dd_frame::publish`) **si elles se lisent depuis un essai d'une autre crate** (vérifié à l'ouverture du lot ; sinon ce compte passe à `mires-L1b`, avec la demande à `frame.md`, §15) ; **comptes demandés** (`mires-L1b`) : blocs lus et blocs sautés sur leur marque, lignes lues, par système (statistiques de nœud, `ecs.md`) ; **au banc** : temps par pas, et l'exposant ajusté sur les décades | **L-CONTENU**, contenu = mobiles. Série du contenu : lignes reçues et publiées ≤ a · mobiles + b, `b` lu à 0 mobile (0 : L-REPOS), `a` lu à 10, la loi jugée à 100, 1 000 et 10 000. Série du monde : lignes reçues et lignes publiées égales à celles du plus petit monde, exactement ; les tâches lancées sont publiées à nombre de workers fixé, sans seuil : un système sur changement reçoit ses plages dès qu'un type lu a bougé (`ecs.md` §3.6), son plan couvre tous les blocs des archétypes qu'il lit (`QueryState::plan`, `crates/t3dd_ecs/src/query/state.rs`), et le découpage en lots suit le nombre de participants (`ordonnanceur.md` §3.7) ; aucun design ne leur promet de loi, elles ne sont donc jamais jugées ici. Forme éparpillée (`mires-L1b`) : blocs lus = les blocs qui contiennent un mobile (lus sur la place des entités dans le monde), **aucune ligne lue** dans un autre bloc ; la seule lecture qui suit la taille du monde est une marque par bloc (N ÷ lignes par bloc, lues dans le monde). Workers : mêmes lignes reçues et publiées à tout nombre de workers (D2). Allocations : 0 (C-2) | `scan_all` : le lecteur de la mire lit toutes les lignes (`for_each` au lieu de `for_each_changed`) ; les lignes reçues suivent la taille du monde, la série du monde vire au rouge (et, en `mires-L1b`, les lignes lues dans les blocs inchangés) | **`mires-L1a`** (comptes qui existent) ; **`mires-L1b`** (blocs et lignes lues) ; **`mires-L4`** (temps et exposants) | `ecs` (détection de changement), `frame` (publication bornée aux entités qui ont bougé), `ordonnanceur` (découpage en lots) |
| **`idle-host`** | l'hôte complet (façade, `gpu`, `window`, `present`), fenêtre ouverte, image d'essai affichée, rien ne bouge ; puis la même avec la présentation à la cadence de l'écran | **comptes** (`mires-L5`) : images (`frame.status`) ; images rendues et présentées (`present.status` : leur différence donne les présentations sans image neuve) ; soumissions, réveils du fil de veille et réveils du fil de présentation (comptes demandés à `gpu.md` et à `presentation.md`, §15 ; tant qu'ils manquent, au banc seulement) ; **au banc** (`mires-L6`) : temps GPU par seconde (`gpu.timing.get`, qui arrive avec `gpu-L7`) et réveils par seconde | **C-5 côté GPU et présentation**, seuils de `gpu.md` (DEC-241 : sans redessin 0 soumission, 0 réveil, 0 µs de GPU ; avec redessin, au plus une soumission par image présentée et un temps GPU ≤ 2 % de la période) et de `presentation.md` (0 présentation, 0 réveil sauf les exceptions de la table « Les réveils au repos » de son §6) | `redraw_always` : la mire demande une image à chaque battement de l'écran ; des soumissions et des présentations apparaissent sans changement, la preuve vire au rouge | **`mires-L5`** en comptes, après `mires-L3` et `exemple-L1` ; **`mires-L6`** au banc | `gpu`, `present`, `window`, puis chaque passe du rendu ; `presentation-L2` est prié de ne fusionner qu'avec elle verte (§14, §15) |
| **`cadence-under-load`** | plein écran sans bord (§3.6), une barre claire traverse à vitesse constante (`test_scenes.cadence.bar_screens_per_second`) une règle de tics espacés du chemin d'une période ; sa place est une fonction pure du temps simulé : une image en retard se voit comme un pas plus long ; deux charges réglables : **charge GPU** (avant le premier programme de calcul : des copies d'une image à la définition de l'écran lue, par l'encodeur de copie, `gpu.md` §3.10, leur nombre étalonné au début de la partie sur le temps GPU lu pour atteindre la fraction visée, borné par `test_scenes.cadence.gpu_copies_max` ; après P3 : un noyau de calcul de durée réglée, demandé à `shaders-et-pipelines.md`, §15) et **charge processeur** (un système de la mire qui travaille un temps réglé à chaque pas, sur les workers) | **heure d'affichage** de chaque image (`present.latency.read`) : intervalle entre images affichées (médiane, 95e et 99e centiles, maximum), images manquées et leur retard, erreur d'animation, temps GPU par image, attente du GPU par image ; **paires de charges** : chaque charge à 0, à une moitié de période, au-delà d'une période (`test_scenes.cadence.load_fractions_permille`, la période étant **lue** sur l'écran) ; à côté, une partie avec `present.late_start.mode = off`, publiée comme une mesure de ce que gagne le départ tardif | **régularité sous charge**, jugée par la règle de **C-6** (écart-type < 0,5 ms ; 1 % les plus lents ≥ 90 % du moyen) pour les paires qui tiennent dans la période : une paire tient quand la plus grande des deux charges, plus le temps d'image de base (médiane de la partie sans charge), est sous la période lue ; pour les autres paires, la règle de LAT-F16 : aucune image affichée plus d'une fois sans être comptée et dite ; l'attente du GPU sous charge GPU : **à mesurer d'abord** | `jitter_load` : la charge processeur prend, à chaque pas, une durée tirée de la graine entre 0 et `test_scenes.mutant.jitter_max_permille` de la période lue (défaut : au-delà d'une période) ; des images manquent, la preuve vire au rouge. `present.late_start.mode = off` n'est **pas** un mutant : rien ne garantit qu'il casse la régularité (il touche d'abord la latence) | **`mires-L6`**, après `presentation-L3` (marqueurs ; il amène `gpu-L7`) et `mires-L5` | `present` (rythme, départ tardif), `frame` (pipelining), `gpu` (soumission) ; puis tout le rendu |
| **`latency`** | celle du protocole de `bench/latence` (`presentation.md` §12, pas 2) : `examples/p2-fenetre` à partir d'`exemple-L2`, la bande panoramique tournée par la souris ; inscrite par référence | latence mesurée par le moteur, décomposée (marqueurs, heure d'affichage) | **C-7** : médiane ≤ 1,5 T et p99 ≤ 2,5 T, une image en vol, à la cadence de l'écran ; les autres cas du protocole se publient sans seuil (règle 05) ; C-7 est publié par `bench/latence` | `late_read` : la caméra lue `test_scenes.mutant.latency_hold_images` images plus tard que ce que fait le moteur (défaut : 3, au-delà de 2,5 T par construction) ; médiane et p99 passent leurs seuils, la preuve vire au rouge. Par un crochet d'essai de marque `test`, demandé à `presentation.md` (§15) ; aucun réglage ne la garantit rouge : deux images en vol n'ont pas de seuil (règle 05), et `present.late_latch.mode = off` n'ajoute pas à coup sûr plus d'une période | **`mires-L7`**, après `bancs-L1` (qui suit `exemple-L2`) et le crochet d'essai | `present`, `input`, `frame` |
| **`scale-render`** | un objet, puis 10³ à 10⁶ instances de 1 à 10⁴ maillages distincts ; une vue vide ; des écrans du quart à l'écran entier ; des lumières de 8 à 4 096 ; des distances | comptes par passe : groupes, sommets, arguments indirects relus, objets retenus par le tri de visibilité ; au banc : temps GPU par passe et par image | **L-REPOS**, **L-VIDE**, **L-CONTENU** (contenu = ce qui est vu, les pixels, les lumières qui touchent la vue) ; au banc, **C-S1** sur le monde commun avec `bench/rendu-1m-instances` | `cull_off` : le tri de visibilité coupé (réglage du rendu) ; `reselect_always` : la sélection refaite à chaque image | P3, lot nommé par `renderer.md` | `renderer`, `render_graph`, `lighting`, puis `virtual_geometry` (P10) |
| **`editor-cadence`** | l'éditeur en plein écran, la vue 3D qui tourne, les panneaux ouverts ; charge comme `cadence-under-load` | comme `cadence-under-load`, plus le coût de l'interface par image | régularité jugée par la règle de C-6 ; C-5 au repos de l'éditeur | `jitter_load` (comme `cadence-under-load`) ; `redraw_always` pour le repos | P3b, lot nommé par `editeur.md` | `editor`, `ui` |

**Ce que les bancs existants couvrent déjà, et ce qui manque.** Les bancs écrits sont préparatoires
(`prep-ecs`, `prep-ordonnanceur`, `prep-frame-attente`, `prep-memoire`…) : ils ont choisi des formes et
des bibliothèques **avant** le code, ils ne mesurent pas le moteur fusionné. Les bancs du moteur
annoncés par les designs validés (`bench/ordonnanceur`, `bench/ecs-scaling`, `bench/alloc-frame`,
`bench/scene-immobile-cpu`, `bench/frame-pipeline`, `bench/scene-immobile-gpu`, `bench/pacing`,
`bench/latence`, `bench/gpu-enregistrement`, `bench/gpu-soumission`) **ne sont pas encore écrits**
(annoncés par leurs designs ; `bench/README.md` en liste une partie, au 2026-12-02). Il manque donc aujourd'hui toute preuve du coût **au niveau
du moteur assemblé** : c'est ce que `idle-core` et `scale-core` apportent dès `mires-L1a`, en comptes,
à chaque contrôle ; les temps viennent ensuite par `bench/mires` et par les bancs de leurs designs.

### 3.6 La présentation réelle (Q-4) et le plein écran

- **Ce qui se lit** : les enregistrements complets de marqueurs d'image de `presentation.md` §3.14
  (heure d'affichage rapportée, ou estimée avec son drapeau, ou la raison de la perte ; départs ;
  temps GPU ; numéro de l'image), par l'appel qu'enveloppe `present.latency.read`, **hors de l'image**,
  à la fin de la fenêtre de mesure. Aucune lecture pendant la mesure (R5).
- **Une heure estimée n'est pas une heure** : la part des heures estimées est publiée ; au-delà de la
  part admise (réglage, défaut 0 sous Metal avec `gpu.metal.presented_times = keep`, comme le protocole
  de `bench/latence`), la partie est refusée par son nom.
- **Plein écran** : une mire qui chronomètre ouvre sa fenêtre en plein écran sur l'écran choisi, par
  `window.set` (`mode`, `presentation.md` §9), à la définition **lue** de l'écran (sur la machine de
  mesure du moment, environ 4112 × 2658 pixels, exemple de ce que la règle donne, jamais une valeur
  supposée), cadence **lue** (fréquence variable dite). **Le plein écran qui compte est le plein écran
  sans bord** (`borderless` de `presentation.md`, réglage `test_scenes.fullscreen_mode`) : il garde le
  mode de l'écran et sa cadence, donc mesure ce que voit la personne qui travaille : c'est la lecture
  que ce design fait de la règle de DEC-285 (4) ; le plein
  écran **exclusif** (`exclusive`) change le mode de l'écran, donc sa cadence (`presentation.md` §3.8) :
  il se joue en régime nommé, et son rapport le dit. Une partie en fenêtre reste possible
  (`test_scenes.display = window`), et son rapport dit « plein écran : non » : elle ne publie jamais un
  chiffre de cadence comme celui du moteur.
- **Machine pas au repos** : la charge de la machine est relevée avant et après par `bench/shared` ; au-delà
  de son seuil, la partie est dite « machine pas au repos » (DEC-103) et ne tranche rien.

### 3.7 Les familles de l'image : le cadre, le tableau complet

Chaque mire de l'image se **détaille dans le design de son système** (R7). Ce tableau fixe sa forme,
sa mesure, la source de son seuil, son chantier et le design qui nomme son lot.

| Mire | Scène (esquisse) | Ce qu'on mesure, par quoi | Seuil | Chantier, design qui nomme le lot | Se code contre elle |
|------|------------------|---------------------------|-------|-----------------------------------|---------------------|
| `motion-reprojection` | un mobile coloré traverse une pièce neutre à 0,25, 1, 4 et 16 fois la vitesse normale (de moins d'un pixel par image à plus que l'objet) ; la caméra tourne avec un pilier devant ; un saut de caméra que le moteur ne doit **pas** lire comme une coupure ; une vraie coupure | résidu de traînée (jumeau), mémoire d'une découverte à k images, retard de pose d'un objet transmis de la simulation à l'image, en images | résidu admis (R4) ; retard de pose : la valeur que `frame.md` énonce (D mesuré) ; reste **à mesurer d'abord** | P3, `upscaling.md` (lot de l'étage 1) | `upscale`, vecteurs de mouvement de `renderer` |
| `ghost-resolve`, `ghost-contact-shadow` | un objet porteur d'une signature (une teinte, une obscurité) glisse puis s'arrête dans une pièce sans couleur ; isolement : seule la passe jugée garde une histoire | résidu de traînée contre le jumeau, à plusieurs plafonds de cadence et avec la résolution qui varie en plein mouvement | résidu admis (R4) ; images pour suivre et images d'oubli : **déclarées par la passe** | P3 (`upscaling.md`), P3c (`ombres.md`) | `upscale`, `shadows` |
| `ghost-indirect`, `ghost-shadow-cache`, `ghost-reflection`, `ghost-fog` | même forme, la signature portée au-delà des boîtes de l'objet (une teinte sur le sol, une ombre en cache, un reflet, un rayon dans le brouillard) | résidu contre le **monde frais**, sur les pixels où la vérité est lisse | résidu admis (R4) | P3c : `lumiere-indirecte.md`, `ombres.md`, `ciel-et-atmosphere.md` ; P10 : `illumination-globale.md`, `ombres-virtuelles.md` | `indirect`, `shadows`, `sky`, puis `gi`, `virtual_shadows` |
| `ghost-street` | une voiture de blocs roule dans une rue au soleil, un bâtiment la met à l'ombre la moitié du chemin, un mur clair prend sa teinte ; **aucun isolement** | résidus de toutes les passes ensemble | les seuils des mires isolées, aucun nouveau | P3c, `image-finale.md` | toute l'image |
| `direct-light` | une salle noire, des lumières de portée minuscule à énorme, rectangles, motifs, couleurs qui se mêlent au blanc ; quatre plaques du miroir au mat sous quatre sources de tailles diverses ; le **four** : sphères du miroir au mat dans une boîte aux murs lumineux | distance FLIP contre la valeur à la main (four) et contre le mode de référence ; énergie perdue ou créée ; forme d'un reflet de source jamais écrêtée ; comptes de la grille de lumières (L-CONTENU : travail ≤ a · lumières qui touchent la vue + b) | four : la sphère disparaît dans son mur à la tolérance de l'échantillonnage ; le reste **à mesurer d'abord** | P3, `eclairage.md` (T-RND-21, T-RND-28) | `lighting`, `material` |
| `indirect-light` | pièce blanche aux murs rouge et vert, colonne qui glisse ; panneaux colorés au soleil ; pièces scellées (murs plus minces qu'une cellule, porte entrouverte, pièce éclairée par une perle) ; couloir en S à deux rebonds ; grand mur blanc sous lumière faible | teinte d'un pixel contre la valeur à la main (facteur de forme × albédo × lumière) puis contre le tracé de chemins ; fuite dans la pièce noire ; retard de la teinte qui suit un mobile, en images ; bruit sur le mur blanc (part qui scintille) | teinte : tolérance de la valeur à la main ; fuite : 0 au-dessus du plancher A/A ; retard : celui que la passe déclare (LUM-F14) ; le reste à mesurer | P3c, `lumiere-indirecte.md` ; P10, `illumination-globale.md` | `indirect`, puis `gi` |
| `reflections` | un hall fermé : ce qui sort de l'écran (colonnes, anneaux), ce qui est caché derrière un pilier mais visible dans un miroir, le dessous jamais vu d'un bloc, bandes de métal de rugosité 0 à 1, miroir face à miroir, réflecteurs courbes, lointain | distance FLIP contre le tracé de chemins ; un reflet présent quand son objet est hors de l'écran ; élargissement avec la rugosité et la distance | à mesurer d'abord ; « présent hors écran » : une loi (un masque qui doit être non vide) | P3c, `lumiere-indirecte.md` ; P10, `illumination-globale.md` | `indirect`, `gi` |
| `shadows` | une cour d'un kilomètre sous un soleil à 10° : fils, grillages, tiges de 2 cm à 2 mm, feuilles ; contacts au pied de colonnes ; terminateur, acné, ombres détachées ; mobiles sur sol immobile ; pénombre d'une lumière rectangle ; charge de 4 à 48 lumières qui projettent | distance FLIP contre le tracé de chemins sur un masque ; trous et tirets (comptes de pixels) ; pages redessinées par image (L-REPOS sur le sol immobile, L-CONTENU : pages ≤ a · pages traversées par les mobiles + b) | à mesurer d'abord ; pages : les lois | P3c, `ombres.md` ; P10, `ombres-virtuelles.md` | `shadows`, `virtual_shadows` |
| `object-detail` | une avenue de 31 arrêts de 2 m à 5 km portant les mêmes objets ; une nappe ondulée et une sphère de bruit (fissures) ; un nœud qui tourne et dont la caméra s'approche et s'éloigne (sauts) ; arêtes vives à deux matières (coutures) ; arbre de feuilles libres, brindilles, parois de 1 cm (minces) ; une sphère posée en 8 000 instances ; le niveau choisi loin, **gelé**, regardé de près | saut d'un niveau (§3.4.3) ; trous (pixels du fond vus à travers une surface fermée) ; couverture de ce qui est mince ; allers-retours d'un niveau à l'autre sur une caméra immobile (SCN-F10) ; comptes de groupes et de triangles ; le gel : l'objet gelé doit **paraître grossier** de près (la preuve que le gel marche) | trous : 0 ; allers-retours sur caméra immobile : 0 ; saut : à mesurer d'abord | P3, `renderer.md` ; P4, `assets.md` (fabrication des niveaux) ; P10, `geometrie-virtualisee.md` | `renderer`, `geometry`, `cook`, puis `virtual_geometry` |
| `world-detail` | un quartier de plusieurs kilomètres, chaque cellule d'une couleur forte (une cellule manquante ou un mauvais remplaçant se voit), coutures qui traversent les bordures, intérieurs éclairés derrière des fenêtres, choses fines qu'un remplaçant perd d'abord, une conduite rapide ; une carte de réglage au fond (barres, étoile) | saut à la bascule (même mesure que `object-detail`), cellules voulues non arrivées (compte), fuite de lumière par un intérieur fusionné, temps jusqu'à la première image complète, images d'attente pendant la conduite (aucun gel : WLD-F3) | trous à la bascule : 0 ; cellules en retard : un compte publié, son seuil à mesurer ; gel : la règle de C-6 tenue pendant la conduite | P6, `monde.md` ; P4, `io-et-streaming.md` | `world`, `streaming` |
| `texture-detail` | un sol et des murs à textures très fines vus de près puis de loin, une caméra qui file | pages floues en images après l'arrivée d'une vue (VTX-F6), balayages (comptes, VTX-F2), scintillement du choix de niveau (VTX-F13) | L-REPOS ; le reste à mesurer | P10, `texturing-virtuel.md` | `virtual_texture` |
| `fine-detail-flicker` | un mur de cartes d'essai plus fines qu'un pixel : étoile de secteurs, plaque de zone, barres dont le pas diminue, fils, perles brillantes sous un spot ; une voie de lignes à angle rasant (moiré) ; panoramique lent ; une coupure de caméra | part qui scintille au-dessus de n niveaux sur une vue immobile ; faux anneaux et franges contre le mode de référence ; ce qui revient juste après la coupure | à mesurer d'abord | P3, `upscaling.md` ; P3c, `image-finale.md` | `upscale`, `final_image` |
| `transparency` | piles de vitres, surfaces qui se croisent, verre dépoli, ombres colorées, une chose dans une autre | distance FLIP contre le mode de référence ; ordre juste par pixel | à mesurer d'abord | P3c, `image-finale.md` | `final_image` |

Ce tableau répond à la demande du mainteneur (« le mouvement, la lumière directe et indirecte, le
ghosting, les reflets, les ombres… bref tout », « LOD - HLOD - lumière indirecte ») ; les mires des
domaines qui n'y sont pas encore s'écrivent par les designs de leur chantier, sur ce contrat (demandes
au §15) : l'eau, le terrain et la végétation par `terrain.md` et `vegetation.md` (P6c) ; les particules
par `particules.md` (P6b) ; les personnages par `peau-et-yeux.md` et `cheveux-et-tissu.md` (P3d).

### 3.8 Comment elles se lancent

- **Par commande, partout** (règle n°3) : le module `test_scenes` inscrit ses commandes au registre ;
  elles se jouent depuis le terminal (`t3dd`), par MCP et par UTCP, comme toute commande (§9).
- **Deux modes, un seul monde** (EX-2) : `test_scenes.show` (regarder : la mire en boucle, joue le
  mouvement, tient l'arrêt un temps réglé, recommence ; les deux phrases affichées sur l'image quand le
  moteur sait y écrire du texte (demande au §15), au journal et dans le titre de la fenêtre avant ;
  charges, vitesse, isolement et passes se changent par commande) ; `test_scenes.run` (juger : une
  partie, son verdict, son rapport). `show` ne rend jamais de verdict (R1).
- **Une à la fois** : une partie qui chronomètre prend le verrou de la machine de `bench/shared`
  (`t3dd-bench.flock`) ; une partie de comptes ou d'images sur la machine de mesure le prend aussi (elle
  charge la carte) ; refus nommé `test_scenes.machine_locked` si un banc tient le verrou.
- **En série** : la commande **`test_scenes.batch.run`** (§9) joue une liste de mires dans l'hôte
  `t3dd-test-scenes`, **un processus neuf par mire** (le même programme, lancé pour une seule mire, lu
  par son lien : un plantage ne coûte qu'une mire, D11), dans l'ordre donné, **une d'abord puis au plus
  `test_scenes.batch.max`**, et **s'arrête à la première rouge** (sauf `keep_going`) ; chaque mire
  répétée `test_scenes.repeat` fois, la médiane retenue, une partie lente (au-delà de
  `test_scenes.slow_run_factor_permille` de la médiane) rejouée au plus `test_scenes.slow_run.replays`
  fois, puis nommée. `test_scenes.stop` arrête la série ; `test_scenes.status` dit où elle en est.
  **`bench/mires` n'est qu'un lanceur de `test_scenes.batch.run`** sur la machine de mesure (§3.3).
- **Au contrôle** : une étape nommée `mires` de `tools/check.sh` joue les preuves de comptes et
  d'images sur le backend de référence et, sur une machine qui a une carte, sur son backend natif
  (Metal sur la machine de mesure du moment) ; la CI la joue aux portes, sur ses backends logiciels
  (lavapipe, WARP, le backend de référence). Derrière l'étape, une commande `dev.*` (nom demandé à
  `workspace.md`, proposé : `dev.test_scenes.check`), qui appelle `test_scenes.batch.run` sur les mires
  de comptes et d'images. Elle ne tourne que nommée (comme `bench`), et l'agent qui conduit la nomme pour
  tout lot qui touche un système jugé (R7). Demande à `workspace.md` (§15).

### 3.9 Où elles vivent

| Chemin | Ce qu'il porte | Couche, sorte |
|--------|----------------|---------------|
| `crates/t3dd_test_scenes/` | le contrat (§3.2), le catalogue, le module `test_scenes` (commandes, réglages, résultats, seuils), les mesures (`measure` : comptes, FLIP, résidu, scintillement, saut, ancre, recensement, intervalles d'affichage), les mondes de la famille de l'optimisation, le programme hôte `crates/t3dd_test_scenes/src/bin/t3dd-test-scenes.rs` (la façade, les modules du cœur, `test_scenes`, fenêtre ou sans fenêtre) | couche 5 (outils) ; module au choix, `default-only-in = "development"` ; sa ligne de `tools/crates.tsv` (chantier P1, couche 5, ce design) est écrite par l'agent qui conduit à la validation, et `docs/architecture/crates.md` est refait par `dev.crate_map.generate` |
| `crates/t3dd_test_scenes/thresholds/<mire>/<chemin>.ron` | les seuils et les ancres, un fichier par chemin (backend, niveau, régime) | données relues ; jamais écrites par une partie rouge |
| `bench/mires/` | le banc qui joue les mires sur la machine de mesure (`bench-runner` de `bench/shared` : verrou, machine calme, un seul JSON) ; sa fiche selon `docs/gabarits/banc.md` | hors du workspace, comme les autres bancs |
| les crates de mires des familles de l'image (une par famille, ou par groupe de familles qui jugent les mêmes systèmes ; exemples de noms : `t3dd_test_scenes_motion`, `t3dd_test_scenes_lighting`, `t3dd_test_scenes_world`) | les mondes et les preuves des mires de la famille, sur le contrat de `t3dd_test_scenes` | créées par le design du chantier qui écrit la première mire de la famille, par amendement de `tools/crates.tsv`. **Règle** : une crate de mires ne dépend que des crates des systèmes qu'elle juge, jamais de tout le rendu ; une crate unique, ou une crate « image » qui couvrirait P3 et P3c, dépendrait de presque tout le rendu et se reconstruirait à chaque changement de chacun (D14). Comme `t3dd_test_scenes`, ce sont des modules de marque `development` (au plus `test`) : **jamais une dépendance d'un hôte livré** (DEC-101, §3.9 « Module au choix ») |

**Rien dans `bench/shared` n'est refait** : `bench/mires` s'en sert (verrou, conditions, bruit de DEC-103,
résultat). Le module `measure` n'en duplique rien : il mesure des images et des comptes, que
`bench/shared` ne mesure pas.

**Module au choix (DEC-101).** `test_scenes` est un module que le projet ne prend pas : il n'est pas
actif par défaut dans un nouveau projet ; il ne sert que les hôtes de développement (`t3dd-test-scenes`,
l'éditeur) ; sa marque est `development` par défaut, `test` au plus, pour mesurer sur un appareil cible
(un téléphone, une console) avec une sortie « test » ; **jamais `all`**, donc jamais dans une sortie
« production » (demande à `core.md` : une clé qui borne la marque d'un module, §15). Non pris, ses
commandes et réglages n'existent pas ; aucun composant d'un jeu ne le nomme. Pris mais éteint, il ne
coûte rien : aucun fil, aucune allocation, aucun système inscrit (essai `test_scenes_off_costs_nothing`).

### 3.10 Le rapport d'une partie

**Première ligne**, toujours, dans cet ordre : machine (modèle, processeur, carte graphique) · système et
version · écran (modèle, définition native, cadence lue, fréquence variable) · **plein écran : oui ou
non** · définition de rendu et de sortie · niveau de qualité (ou « sans objet ») · backend et chemin ·
horloge · profil de build (release, sans instrumentation, DEC-094) · les valeurs lues sur la machine (nombre de
workers, taille du monde au repos, mémoire permise) · commande exacte · commit · date.

Puis, par mire : verdict (vert, rouge, refusé et pourquoi) ; chaque mesure avec sa valeur, son seuil et
sa source, son plancher A/A, son écart entre parties ; les mutants joués et leur résultat ; « machine pas
au repos » s'il y a lieu. Le JSON suit le format de `bench/shared` ; le résultat d'une partie hors banc
se lit par `test_scenes.result.get`.

**Ce qui s'efface (DEC-131).** Une partie verte ne garde que ses nombres (le JSON). Une partie rouge garde
ses images fautives (la vérité, l'image jugée, la carte d'écart) sous `bench/resultats/brut/mires/`
(ignoré par git), le temps d'écrire le rapport ; `test_scenes.result.clear` les retire ensuite, et
l'agent qui conduit le fait à la fin de l'étape, sans attendre personne (la commande est `persist`,
accordée sans confirmation au lien local, §9). **Rien ne part sans copie** (`commandes.md` amendement 43
point 71). Le JSON et les images vont dans la réserve commune, qui garde `persist.backups_kept` versions
**par chemin**. Pour que cette réserve reste bornée (DEC-131), le JSON et les images d'une partie
s'écrivent à un chemin stable par mire et par chemin de rendu (`<test_scenes.output_dir>/<mire>/<chemin>/`,
sous des noms de fichier fixes), que la partie suivante de la même mire et du même chemin remplace (une
partie verte y retire, par `remove_files`, les images qu'une rouge d'avant y a laissées) : un
résultat remplacé par une nouvelle mesure s'efface ainsi, sa version d'avant gardée dans la réserve
bornée ; le JSON d'une série (`test_scenes.batch.run`) a de même un chemin stable
(`<test_scenes.output_dir>/batch.json`). L'essai à blanc de la commande liste ce qui part et sa taille.

### 3.11 L'éditeur : sa mire vient avec son design

*(Réécrit par l'accord du 2026-12-03, §15 : décision du mainteneur, questionnaire du 2026-12-03.)*
Le programme `examples/p2-apercu` n'est plus un aperçu jetable : il devient l'éditeur du moteur, reçoit
son design `editeur.md`, écrit d'après ce qui existe, et se fusionne dans `develop` par lots relus
(`docs/plan/P2-lots.md`, « L'éditeur »). Ce design ne lui écrit pas de mire à part : sa mire est
`editor-cadence` (§3.5), qui juge l'éditeur en plein écran, la vue 3D qui tourne (P3b), et dont le lot est
demandé à `editeur.md` (§15). Sa chute de cadence en plein écran (ETAT du 2026-12-02, 13 h 40) **reste un
défaut ouvert de l'éditeur**, mesuré par l'option de mesure en plein écran prévue par sa suite 34, à la
définition lue de l'écran où il tourne, et corrigé dans l'éditeur (DEC-080). Ce que ce design en garde :
**la règle du plein écran** devient celle de toute mire qui chronomètre (R5, §3.6), et la mire
`editor-cadence` juge l'éditeur dès qu'il a sa vue 3D (P3b).

### 3.12 Très petite et très grosse machine (DEC-105, DEC-141)

Rien n'est supposé : la définition et la cadence de l'écran, le nombre de workers, les backends présents
se **lisent**. Sur une très petite machine (deux cœurs, un écran à 60 Hz, une carte intégrée), les
preuves de comptes donnent les **mêmes** verdicts (un compte ne dépend pas de la vitesse) ; les mires qui
chronomètrent publient leurs chiffres pour cette machine seulement (DEC-148). Sur une très grosse (beaucoup
de cœurs, écran à 240 ou 480 Hz, plusieurs cartes), `scale-core` balaie les workers de 1 au nombre que
l'ordonnanceur donne à l'image, `cadence-under-load` suit la cadence lue (480 Hz compris), et une mire à
deux cartes reste **bloquée et dite** tant qu'aucune machine n'en a (B-GPU-10).

### 3.13 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| heure d'affichage réelle (`presentation.md` §3.14) | statistiques de DXGI | `present_timing` ; sinon fin de l'attente de présentation, dite estimée | heure de présentation du drawable | kit, non vérifié | — | heure estimée, drapeau, part publiée ; partie refusée au-delà de la part admise | Metal : à mesurer ici ; ailleurs conçu sans être mesuré |
| plein écran à la définition native | winit | winit (X11, Wayland), Android plein écran par l'activité | winit (AppKit) ; iOS toujours plein écran | kit | — | fenêtre à la taille de l'écran, dite « plein écran : non » | conçu ; à vérifier au lot `mires-L6` |
| relecture d'image sans attente | anneau de lecture de `gpu.md` | idem | idem | idem | backend de référence | — | conçu sans être mesuré |
| preuves sur backend logiciel | WARP (CI) | lavapipe (CI) | — | — | backend de référence (partout) | — | à vérifier en CI à la première porte |
| temps GPU par portée | horodatages de `gpu.md` (`gpu.timing.get`) | idem | idem | idem | — | sans temps GPU : la mire le dit et ne juge que l'heure d'affichage | conçu |

---

## 4. API publique

Esquisses ; noms à nous ; aucun générique entre crates.

```rust
// t3dd_test_scenes
pub fn catalogue() -> &'static [&'static TestScene];
pub fn find(name: &str) -> Option<&'static TestScene>;

pub struct RunRequest { pub scene: SceneName, pub regime: RegimeChoice, pub quality: QualityChoice,
                        pub display: DisplayChoice, pub seed: Option<u64>, pub mutant: Option<MutantName>,
                        pub repeat: u32 }
pub struct RunReport { pub head: ReportHead, pub verdict: Verdict, pub measures: Vec<MeasuredValue>,
                       pub mutants: Vec<MutantOutcome>, pub floor: Vec<FloorValue> }
pub struct BatchRequest { pub scenes: Vec<SceneName>, pub keep_going: bool, pub repeat: Option<u32> }

pub mod measure {
    pub fn flip(reference: ImageView<'_>, test: ImageView<'_>, viewing: &Viewing) -> FlipStats;
    pub fn trail_residual(moved: ImageView<'_>, truth: ImageView<'_>, left: MaskView<'_>, block: u32) -> TrailStats;
    pub fn flicker_share(frames: &[ImageView<'_>], gaps_permille: &[u16], output_steps: u32) -> FlickerStats;
    pub fn display_intervals(records: &[ImageRecord]) -> IntervalStats;
    // series: (content, work), content 0 included; b read at 0, a at the smallest non-zero content,
    // judged on the others; refused by name if fewer than two points are left to judge
    pub fn law_bounded_by_content(series: &[(u64, u64)]) -> LawOutcome;
    // series: (world size, work) at fixed content; every work equal to the smallest world's
    pub fn law_independent_of_size(series: &[(u64, u64)]) -> LawOutcome;
}
```

Le module `test_scenes` suit le contrat de module de `core.md` (déclare ses commandes, ses réglages, ses
ressources ; servi au point de service ; éteint, il ne coûte rien).

---

## 5. Modèle d'exécution

- **Les systèmes d'une mire** (mouvements, charge processeur, mutants de la mire) sont des systèmes
  ordinaires de l'ECS dans la piste de simulation ; leurs accès sont déclarés ; ils lisent le temps
  simulé, jamais le temps réel (rejeu exact, `frame.md`).
- **La partie** est un travail de fond du registre (`job`), jamais un travail de l'image : il charge le
  monde, attend la fin du chargement (`GpuDevice::mark_loading_done`), échauffe (`test_scenes.warmup_images`),
  joue les instants, demande les lectures, puis évalue.
- **Les mesures d'image** tournent sur un travail de fond, après la relecture par l'anneau (aucune
  attente sur un fil de l'image) ; en `lockstep`, l'image suivante attend la fin de la précédente, pas
  la mesure.
- **Les mires qui chronomètrent** en `realtime` ne lisent rien pendant la fenêtre de mesure ; elles
  relisent les marqueurs à la fin (R5).
- Aucun point de synchronisation de plus que ceux de `frame.md` et `presentation.md`.

## 6. Mémoire

- Le monde d'une mire est réservé au chargement ; **zéro allocation par pas et par image** dans les
  systèmes de la mire (C-2, essai `test_scene_systems_allocate_nothing`).
- Les images relues et les résultats vivent hors de l'image ; leur mémoire se réserve au début de la
  partie selon la définition et le nombre d'instants lus, bornée par `test_scenes.max_read_share_permille` de la mémoire permise au processus, lue au démarrage ; au-delà,
  refus nommé avant de commencer.
- Les seuils et ancres se lisent une fois par partie ; rien n'est recalculé quand rien ne change : le
  module au repos ne fait rien.

---

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | les mondes des mires sont des entités de l'ECS, aucun graphe d'objets, aucun `Rc`/`Arc` dans les données de la mire | relecture ; `idle-core` compte les lignes de l'ECS |
| D2 | oui | `scale-core` juge le découpage en lots du cœur : les lignes reçues et publiées ne changent pas avec le nombre de workers ; les mesures tournent en travaux de fond ; l'accélération par worker (C-4) reste à `bench/ecs-scaling` | `scale-core` (mêmes lignes reçues et publiées de 1 worker au nombre que l'ordonnanceur donne à l'image) ; C-4 par `bench/ecs-scaling` (`ecs-L9`) |
| D3 | oui | `cadence-under-load` juge le recouvrement des étages sous charge ; une mire ne synchronise rien de plus | C-6 sous les paires de charges ; erreur d'animation publiée |
| D4 | oui | zéro allocation dans les systèmes de la mire ; chaque partie relève C-2 en régime | `test_scene_systems_allocate_nothing` ; §3.4.5 |
| D5 | non | sans objet : les descriptions de mire sont des données constantes, aucune réflexion à l'exécution | — |
| D6 | oui | chaque partie juge C-3 (aucun pipeline créé après le chargement) | §3.4.5 ; un pipeline créé pendant une mire la met au rouge |
| D7 | oui | `scale-render` juge le rendu piloté par la carte (L-CONTENU, L-VIDE) | `scale-render` (P3) |
| D8 | oui | les comptes par passe et l'isolement passent par le graphe de rendu, jamais par des synchronisations à la main ; la validation GPU est jugée à chaque partie | `gpu.validate.status` sans erreur (§3.4.5) |
| D9 | oui | aucune mire scriptée : les mires sont du Rust compilé | relecture |
| D10 | oui | les mires se compilent par crate de famille ; une mire se rejoue par commande sans relancer le moteur (`show`) | C-1 publié pour `t3dd_test_scenes` (crate feuille) |
| D11 | oui | un processus neuf par mire dans `test_scenes.batch.run` (que `bench/mires` lance) : un plantage ne coûte qu'une mire, nommée | essai `a_crashed_scene_is_named_and_the_batch_goes_on` (`mires-L3`) |
| D12 | oui | toute mire se rejoue loin de l'origine ; les comptes restent les mêmes, l'image reste sous le plancher A/A (§3.4.5) | `origin_offset_keeps_the_counts` (`mires-L3`) ; la même partie en image dès la première mire d'image (P3) ; `world-detail` (P6) |
| D13 | oui | `world-detail` juge le chargement sans blocage pendant une traversée ; les mondes par code ne se désérialisent pas | `world-detail` (P6) ; temps jusqu'à la première image complète |
| D14 | oui | une crate par famille, aucun générique dans l'API publique entre crates | carte des crates ; C-1 |
| D15 | oui | `cadence-under-load` et `latency` jugent la régularité et la latence sur l'heure d'affichage réelle, en plein écran | C-6, C-7, publiés avec « plein écran : oui » |
| D16 | oui | `idle-core`, `idle-host` et la loi L-REPOS pour chaque passe ; le module `test_scenes` au repos ne fait rien | `idle-core` dès `mires-L1a` ; `test_scenes_off_costs_nothing` |

**Défauts locaux des specs jugés par une mire** (ce design ne les corrige pas : il les rend visibles,
et le design de chaque système y répond) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSR-F2` travail intégral quand rien ne change | L-REPOS sur les passes de l'agrandisseur | `scale-render`, `fine-detail-flicker` vue immobile |
| `TSR-F7` invalidation de l'histoire par plusieurs signaux | une coupure lue, un saut non lu comme coupure, chacun jugé | `motion-reprojection`, `fine-detail-flicker` |
| `LUM-F1` coût de fond constant sur scène immobile | L-REPOS sur la lumière indirecte | `idle-host` étendue aux passes, `indirect-light` immobile |
| `LUM-F14` retard d'éclairage non borné de façon lisible | retard déclaré par la passe (R4), mesuré en images | `indirect-light`, `ghost-indirect` |
| `VSM-F2`, `VSM-F4` marquage et invalidation refaits à chaque image | L-REPOS et L-CONTENU sur les pages d'ombre | `shadows`, `ghost-shadow-cache` |
| `VSM-F7` dépassement de réserve sans priorité | le compte de ce qui n'a pas pu être dessiné, publié et jugé | `shadows` (charge haute) |
| `NAN-F4` aucun travail évité quand rien ne change | L-REPOS sur la sélection de la géométrie | `object-detail`, `scale-render` |
| `NAN-F8` qualité dépendante de la charge de la réserve, sans signal | recensement : ce qui n'a pas pu être dessiné, compté | `object-detail` charge haute |
| `SCN-F10` niveaux de détail sans hystérésis | allers-retours d'un niveau sur caméra immobile : 0 | `object-detail` |
| `VTX-F1`, `VTX-F2` chaîne et balayage refaits à chaque image | L-REPOS sur la texture virtuelle | `texture-detail` |
| `VTX-F6` latence de rétroaction et pages floues | images floues après l'arrivée d'une vue, comptées | `texture-detail` |
| `WLD-F3` le rattrapage du streaming gèle le jeu | C-6 tenu pendant la conduite rapide | `world-detail` |
| `WLD-F7` travail refait chaque image sans changement | L-REPOS sur le monde | `world-detail` immobile |
| `SHG-F3` rien n'est conservé d'une image à l'autre pour les lumières | L-REPOS sur la grille de lumières | `direct-light` immobile |
| `LAT-F11` image complète exécutée sans changement | `idle-host` | `idle-host` |
| `LAT-F14` cadence d'écran supposée à 60 Hz | la cadence lue figure en première ligne et pilote la mire | `cadence-under-load` sur un écran à 120 Hz |
| `LAT-F16` aucune image perdue signalée sous Metal | une image affichée deux fois sans être comptée met la mire au rouge | `cadence-under-load` |

---

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-28` banc de calibration permanent (FLIP en Rust, four, tracé de chemins) | MUST | oui | le FLIP du module `measure` est celui du banc de calibration (un seul endroit) ; le four est un cas de `direct-light` | conçu sans être mesuré |
| `T-RND-18` rendu de référence par tracé de chemins | SHOULD | plus tard (P3c) | source de vérité de la lumière (§3.4.1) | conçu sans être mesuré |
| `T-RND-41` agrandisseur, étage 1 | MUST | sa mesure | B1 de l'étude (FLIP, stabilité) se joue sur `fine-detail-flicker` et `motion-reprojection` | plus tard (P3) |
| techniques de latence et de régularité de `presentation.md` (marqueurs, heure d'affichage, erreur d'animation) | MUST (P2) | leur mesure | lues par `cadence-under-load` | à mesurer ici |

### État de l'art

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------|
| distance FLIP, perceptuelle, LDR et HDR | NVIDIA, FLIP v1.7 (dépôt consulté le 2026-12-02, licence BSD-3-Clause, copyright 2020-2025 : https://github.com/NVlabs/flip et son fichier `LICENSE`) ; articles : FLIP (2020, https://research.nvidia.com/publication/flip) et HDR-FLIP (2021, https://research.nvidia.com/publication/2021-05_HDR-FLIP) ; S44 de `etude-image-temporelle.md` | une mesure d'écart à la vérité lisible et déjà retenue par T-RND-28 | **oui** : écrite en Rust par nous **d'après les articles** ; les valeurs de l'outil d'origine sur des paires d'essai sont gardées comme étalon ; brevets à lire avant `mires-L2` (§10) | essai `flip_matches_the_reference_values` sur des paires d'images d'essai |
| ColorVideoVDP : différence visible prédite dans le temps et la couleur, tenant compte de l'écran ; seule avec FovVideoVDP à prédire la sensibilité au scintillement dans une étude de 2025 | Mantiuk et al., SIGGRAPH 2024 (https://arxiv.org/abs/2401.11485) ; code v0.5.7 du 2026-08-02, licence **MIT** lue sur le fichier `LICENSE` du dépôt le 2026-12-02 (https://github.com/gfxdisp/ColorVideoVDP), comme S45 de `etude-image-temporelle.md` ; étude des métriques par mesures psychophysiques, 2025 (https://arxiv.org/pdf/2503.16264) | une mesure de stabilité plus fidèle à l'œil que la part qui scintille | **plus tard** : candidate de O-18 à `image-finale.md` (P3c) ; d'ici là, outil de contrôle lancé à part, jamais lié (§10) | B1 de l'étude de l'image temporelle |
| CGVQM : mesure apprise des défauts du rendu temps réel (crénelage, fantômes, scintillement), avec cartes d'erreur par pixel | Intel, High-Performance Graphics 2025 (https://arxiv.org/abs/2506.11546 ; https://www.intel.com/content/www/us/en/developer/articles/technical/cgvqm-d-computer-graphics-video-quality.html) ; code sous licence **Apache-2.0** (https://github.com/IntelLabs/CGVQM, lu le 2026-12-02) ; licence des poids appris et de la chaîne (PyTorch et suivants) **non vérifiée** | un juge proche de l'œil pour les mires de fantômes et de scintillement | **plus tard** : réseau à poids extérieurs, licence des poids non vérifiée ; outil de contrôle au mieux, jamais une preuve (une preuve doit être explicable et déterministe) | à peser par `image-finale.md` |
| juger la régularité sur l'**heure d'affichage** et l'**erreur d'animation** plutôt que sur l'intervalle entre soumissions | PresentMon (Intel, licence MIT) : version 2.0 du 2024-04-03, erreur d'animation ajoutée en 2.1.0 (https://github.com/GameTechDev/PresentMon/releases ; https://game.intel.com/intel-presentmon/ ; analyse publique : https://gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion) ; outil de Windows seulement | une cadence jugée telle que le spectateur la voit | **oui**, l'idée, déjà conçue par `presentation.md` §3.14 sur toutes les plateformes, Metal compris ; l'outil lui-même n'est pas employé | `cadence-under-load` |
| mires faites par code, preuve qui échoue, mutant, plancher A/A, seuils qui ne font que baisser, compte du travail | le moteur web du mainteneur (étude du 2026-12-02, classe 3) | la forme des preuves | **oui**, comme notions ; ses valeurs restent des indices (T3D-9) | essai `every_scene_turns_red_under_its_mutant` |
| compter le travail en CI par le nombre d'instructions exécutées, sous un simulateur de processeur (la famille d'`iai-callgrind`, devenu `gungraun`, sur Valgrind) | `iai-callgrind` 0.16.1 (2025-07-30, Apache-2.0 OR MIT, https://crates.io/crates/iai-callgrind) ; son successeur `gungraun` 0.19 (https://docs.rs/crate/gungraun/) | un temps « sans bruit » en CI | **non** pour les preuves : un compte d'instructions dépend du compilateur, de l'architecture et des options ; Valgrind ne tourne pas sur toutes nos plateformes (ni sous Windows, ni sur les Mac ARM) ; nos comptes de travail (lignes, blocs, soumissions) sont les mêmes partout et disent **quoi** est refait. Les temps restent au banc (R5) | — |
| essais par mutation automatique : un outil change le code (une condition, un retour) et vérifie qu'un essai casse (`cargo-mutants`) | `cargo-mutants` 27.1.0 (2026-06-02, MIT, https://crates.io/crates/cargo-mutants) | savoir si les essais d'une crate voient un défaut | **plus tard, et pas ici** : il juge la force des essais d'une crate, pas un phénomène ; nos mutants (R1) sont des défauts nommés, choisis pour le phénomène, que l'outil ne produit pas. Proposé à `workspace.md` comme contrôle des essais du moteur (§15), programme lancé à part, jamais livré | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| une traînée ne se trouve pas dans une scène lourde : isolement, plus une mire « rue » | **retenu** | `ghost-*` isolées, `ghost-street` |
| les mouvements ne sont pas les mêmes à 12, 30 et 120 images par seconde ; jouer avec la résolution qui varie | **retenu** : vitesses, plafonds (12, 30 et 120 compris, sous la cadence lue), résolution dynamique et sa plage sont des régimes réglés | régimes des mires `ghost-*` |
| une preuve peut ne rien lire et passer | **retenu** : échec par son nom (§3.4.4) | essai `a_proof_that_read_nothing_fails_by_name` |
| une erreur sous le plancher A/A n'est pas une mesure | **retenu** | plancher publié à chaque chiffre |
| le temps d'image ne se somme pas passe par passe | **retenu** : les totaux d'image se comparent ; le temps par passe dit où, jamais combien | rapport de `bench/mires` |
| la cadence ne se mesure pas avec une horloge virtuelle | **retenu**, et **dépassé** : le natif lit l'heure d'affichage sans navigateur, en lot, sur la machine de mesure | `cadence-under-load` |
| une preuve de coût compte le travail, pas le temps | **retenu** | lois L-REPOS, L-VIDE, L-CONTENU |
| les mires dures du web n'ont pas de preuve | **dépassé** : aucune mire sans preuve (R1) | `every_scene_turns_red_under_its_mutant` |
| les teintes de rebond estimées à la main, preuve due | **dépassé** : la valeur à la main est une vérité de premier rang, le tracé de chemins la confirme | `indirect-light` |
| un niveau `auto` ne donne pas les mêmes niveaux d'un hôte à l'autre | **retenu** : jamais `auto` (R3) | refus `test_scenes.quality_auto_refused` |
| ancre de l'apparence et recensement | **retenu** | §3.4.6 |
| un seul banc à la fois, preuves comprises ; au plus cinq scènes par suite ; arrêt à la première mauvaise | **retenu** ; le « cinq » devient un réglage, indice | `test_scenes.batch.run`, `bench/mires` |
| seuils fixés avec une marge de 5 % relatifs plus 0,002 absolu | **non repris** : une marge choisie laisse passer en silence une régression plus petite qu'elle ; la marge est le bruit mesuré de la mire (§3.4.4, DEC-103) ; les 5 % + 0,002 ne sont publiés qu'en indice | `tighten_never_raises`, `threshold_margin_is_the_measured_noise` |
| valeurs de cadence du moteur web (21 à 55 ms de GPU sur la même carte) | **sans objet en natif** : ni cible ni plafond ; le natif doit les battre | — |
| noms, valeurs et forme des niveaux de détail du monde que le web tient du moteur étudié (étude, partie 3.e) | **non repris** | — |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| le module `test_scenes`, ses mondes, ses preuves | perdue | un module de marque `development` n'entre dans aucun export ; l'export le dit s'il est pris par le projet |

---

## 9. Surface de commande

Domaine `test_scenes` (le nom du module). Classes d'effet de `commandes.md`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `test_scenes.list` | `family?` | les mires : nom, famille, deux phrases, régimes, niveaux, mutants, état (jouable ou bloquée, et pourquoi) | `observe` | non | — |
| `test_scenes.describe` | `name` | la description complète : preuves et source de chaque seuil, isolement, mesures, chemins des seuils | `observe` | non | — |
| `test_scenes.run` | `name`, `regime?`, `quality?`, `display?`, `seed?`, `mutant?`, `repeat?`, `dry_run?` | un travail ; à sa fin, le rapport (§3.10) ; l'essai à blanc dit ce qui serait joué, la durée estimée et le verrou à prendre | `persist` (prend la machine ; écrit son résultat sous `test_scenes.output_dir`, et les images d'une partie rouge à leur chemin stable par `replace_files`, la version d'avant gardée ; `commandes.md` §3.4) | oui : `undone_by = "backup.restore"` (le résultat et les images de la partie précédente, même mire et même chemin) | `test_scenes.run_started`, `test_scenes.run_finished` (verdict) |
| `test_scenes.batch.run` | `names` (ou `family?`), `keep_going?`, `repeat?`, `mutants?` (joue aussi chaque mutant), `dry_run?` | un travail : la série du §3.8, un processus neuf par mire ; à sa fin, un rapport par mire et un JSON au format de `bench/shared` ; l'essai à blanc dit l'ordre, la durée estimée et le verrou | `persist` (prend la machine ; écrit son résultat sous `test_scenes.output_dir`, et les images d'une partie rouge à leur chemin stable par `replace_files`, la version d'avant gardée ; `commandes.md` §3.4) | oui : `undone_by = "backup.restore"` (le résultat et les images de la partie précédente, même mire et même chemin) | `test_scenes.batch_started`, `test_scenes.batch_finished` (verdicts) |
| `test_scenes.show` | `name`, `regime?`, `quality?`, `display?` | la mire chargée en mode regarder, en boucle | `control` | non | `test_scenes.shown` |
| `test_scenes.stop` | — | la partie, la série ou le mode regarder arrêtés ; le monde de la mire retiré | `control` | non | `test_scenes.stopped` |
| `test_scenes.load.set` | `gpu?`, `cpu?` (en fractions de la période lue, ou en valeurs) | les charges de la mire chargée, et celles d'avant | `control` | non | — |
| `test_scenes.speed.set` | `factor` | la vitesse des mouvements de la mire chargée | `control` | non | — |
| `test_scenes.isolation.set` | `isolated` | passes coupées ou toutes allumées (mire chargée) | `control` | non | — |
| `test_scenes.status` | — | mire chargée, mode, instant, charges, verrou tenu ou non, partie ou série en cours et son avancement | `observe` | non | — |
| `test_scenes.result.list` | `cursor?` | les résultats gardés : mire, date, verdict, chemin | `observe` | non | — |
| `test_scenes.result.get` | `id` | le rapport complet | `observe` | non | — |
| `test_scenes.result.clear` | `id?`, `dry_run?` | résultats retirés, le JSON et les images fautives, par `remove_files` dans son travail de fond (`JobCtx::remove_files`, au code de `t3dd_command` ; `PersistCtx` le porte aussi, `commandes.md` §3.4) : une copie de chacun dans la réserve commune, un groupe par appel, rendu par le résultat ; l'essai à blanc liste ce qui part et sa taille (§3.10) | `persist`, déclarée `destructive`, `undo = recoverable`, `undone_by = "backup.restore"` (`commandes.md` §3.4, amendement 43 points 61, 69 et 71) : des sorties de l'outil, pas « ce qu'une personne a fait ou gardé » ; accordée sans confirmation au lien local (`commandes.md` §3.9.2), l'agent qui conduit nettoie donc à chaque étape (DEC-131) | **oui** : `backup.restore {group}` remet ce qui est parti ensemble | — |
| `test_scenes.threshold.get` | `name`, `path?` | les seuils d'une mire par chemin, leur source, leur bruit et leur date | `observe` | non | — |
| `test_scenes.threshold.write` | `name`, `run`, `dry_run?` | le premier fichier de seuils d'une mire neuve ou d'un chemin neuf, à la partie verte donnée plus son bruit (§3.4.4) ; refus nommés si le fichier existe (`test_scenes.threshold_exists`) ou si un mutant de la mire n'a pas été joué rouge dans la même série (`test_scenes.threshold_needs_red_mutants`) | `persist` | non (crée un fichier, n'en remplace aucun) | `test_scenes.threshold_written` |
| `test_scenes.threshold.tighten` | `name`, `run`, `dry_run?` | les seuils abaissés à la partie verte donnée plus son bruit ; refus nommé si une valeur monterait | `persist` | oui : le fichier change ; version d'avant gardée, `undone_by = "backup.restore"` | `test_scenes.threshold_tightened` |
| `test_scenes.threshold.raise` | `name`, `path`, `values`, `reason`, `decision` (la référence de l'accord du mainteneur ; dans ce dépôt, un numéro de `docs/plan/decisions.md`), `dry_run?` | les seuils relevés aux valeurs données, la raison et la décision écrites dans le fichier ; refus nommé sans numéro de décision (`test_scenes.raise_needs_decision`) | `destroy` (retire une promesse, DEC-264) : confirmation d'une personne par défaut sur toute surface d'agent (`commandes.md` §3.9.2) ; un travail de fond qui écrit par `JobCtx::replace_files` (§3.4.4) ; `undo = recoverable`, `undone_by = "backup.restore"` (version d'avant gardée) | **oui** | `test_scenes.threshold_raised` |
| `test_scenes.anchor.write` | `name`, `run`, `dry_run?` | l'ancre et le recensement d'une mire neuve ou d'une mire dont le sujet a changé par un amendement | `persist` | oui : version d'avant gardée, `undone_by = "backup.restore"` | — |

Le banc `bench/mires` n'appelle que ces commandes (`test_scenes.batch.run` d'abord), par le lien de
l'hôte (`t3dd_link`). Rien n'est accessible uniquement par une interface.

### Réglages

Les défauts disent leur origine dans les mots du gabarit et de `reglages.md` : mesure, règle lue sur
le matériel, Trillion3D (indice, T3D-9), à mesurer, ou `reasoning:` avec la raison d'un choix.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `test_scenes.proof.width`, `.height` | entier | 320 × 180 (Trillion3D, indice : son régime « petit ») ; à mesurer | 64 à la définition de l'écran | pixels | moteur | immédiat (prochaine partie) | — |
| `test_scenes.display` | choix : `fullscreen`, `window`, `offscreen` | `fullscreen` pour une mire qui chronomètre (DEC-285 (4)), `offscreen` pour une preuve | — | — | utilisateur | immédiat | — |
| `test_scenes.fullscreen_mode` | choix : `borderless`, `exclusive` | `borderless` (`reasoning:` garde le mode et la cadence de l'écran, §3.6) ; `exclusive` en régime nommé | — | — | utilisateur | immédiat | — |
| `test_scenes.window.width`, `.height` | entier | la moitié de l'écran lu (`reasoning:` une fenêtre qui laisse voir le reste du bureau) | 64 à l'écran | pixels | utilisateur | immédiat | — |
| `test_scenes.named_resolution` | choix | 3840 × 2160 (`reasoning:` une définition que la plupart des écrans récents affichent, pour comparer deux machines sur la même ; à revoir quand un banc compare deux machines) | liste | pixels | projet | immédiat | — |
| `test_scenes.quality` | choix : un niveau nommé, `each` | `each` (R3) ; `auto` refusé | niveaux listés par `niveaux-de-rendu.md` | — | utilisateur | immédiat | — |
| `test_scenes.repeat` | entier | 3 (Trillion3D, indice) ; à mesurer | 1 à 20 | parties | utilisateur | immédiat | — |
| `test_scenes.slow_run_factor_permille` | entier | 1 500 (Trillion3D, indice) | 1 100 à 5 000 | ‰ de la médiane | moteur | immédiat | — |
| `test_scenes.slow_run.replays` | entier | 2 (Trillion3D, indice) | 0 à 10 | parties | moteur | immédiat | — |
| `test_scenes.batch.max` | entier | 5 (Trillion3D, indice) | 1 à 100 | mires | utilisateur | immédiat | — |
| `test_scenes.max_run_minutes` | entier | 60 (Trillion3D, indice) | 1 à 600 | minutes | moteur | immédiat | — |
| `test_scenes.warmup_images` | entier | 120 ; à mesurer (assez pour que les histoires et les réserves se stabilisent) | 0 à 10 000 | images | moteur | immédiat | — |
| `test_scenes.measure_seconds` | entier | 10 (Trillion3D, indice) ; à mesurer | 1 à 600 | s | utilisateur | immédiat | — |
| `test_scenes.idle.seconds` | entier | 60 (la fenêtre de C-5 de `frame.md` §3.10) | 1 à 3 600 | s | moteur | immédiat | — |
| `test_scenes.hold_ms` | entier | 2 500 (Trillion3D, indice) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `test_scenes.speed_factors` | liste de rationnels | 1/4, 1, 4, 16 (Trillion3D, indice) | 1/64 à 64 | — | moteur | immédiat | — |
| `test_scenes.rate_caps` | liste | la cadence lue de l'écran, 120, 30, 12 (Trillion3D, indice : ses régimes à 12, 30 et 120) ; un plafond au-dessus de la cadence lue est retiré et dit | 1 à la cadence lue | images par seconde | moteur | immédiat | — |
| `test_scenes.dynamic_resolution` | choix : `off`, `on`, `both` | `both` (EX-5 : jouer aussi la résolution qui varie en plein mouvement) | — | — | moteur | immédiat | — |
| `test_scenes.dynamic_resolution.range_permille` | paire d'entiers | 500 à 1 000 (`reasoning:` de la moitié à la pleine définition, l'écart que l'agrandisseur doit tenir) ; à mesurer | 100 à 1 000 | ‰ de la définition de sortie | moteur | immédiat | — |
| `test_scenes.dynamic_resolution.period_images` | entier | 60 (`reasoning:` un aller-retour par seconde à 60 images, assez lent pour que chaque échelle tienne plusieurs images) ; à mesurer | 2 à 10 000 | images | moteur | immédiat | — |
| `test_scenes.cadence.load_fractions_permille` | liste | 0, 500, 1 250 (`reasoning:` rien, une demi-période, au-delà d'une période) | 0 à 10 000 | ‰ de la période lue | moteur | immédiat | — |
| `test_scenes.cadence.bar_screens_per_second` | entier | 500 (`reasoning:` la barre traverse l'écran en deux secondes ; un pas plus long se voit à l'œil) | 1 à 10 000 | ‰ de la largeur de l'écran par seconde | utilisateur | immédiat | — |
| `test_scenes.cadence.ticks_per_period` | entier | 1 (`reasoning:` un tic par image à la cadence de l'écran : une image en retard saute un tic) | 1 à 16 | tics | utilisateur | immédiat | — |
| `test_scenes.cadence.gpu_copies_max` | entier | 256 ; à mesurer (borne l'étalonnage de la charge GPU, §3.5) | 1 à 65 536 | copies par image | moteur | immédiat | — |
| `test_scenes.mutant.timer_period_steps` | entier | 1 (`reasoning:` le pire cas, un réveil à chaque pas) | 1 à 10 000 | pas | moteur | immédiat | — |
| `test_scenes.mutant.jitter_max_permille` | entier | 1 500 (`reasoning:` au-delà d'une période, une image manque à coup sûr) | 1 001 à 10 000 | ‰ de la période lue | moteur | immédiat | — |
| `test_scenes.mutant.latency_hold_images` | entier | 3 (`reasoning:` 3 T dépasse 2,5 T, le seuil du p99 de C-7, par construction) | 3 à 60 | images | moteur | immédiat | — |
| `test_scenes.scaling.sizes` | liste | 10³, 10⁴, 10⁵, 10⁶ (`reasoning:` quatre décades : assez de points pour un exposant, le plus grand reste court en CI) | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.scaling.movers` | entier | 1 000 (`reasoning:` sous la plus petite taille de la série) | 1 à la plus petite taille | entités | moteur | immédiat | — |
| `test_scenes.scaling.content_world_size` | entier | 10⁵ (`reasoning:` dix fois le plus grand nombre de mobiles de la série du contenu) | le plus grand de `mover_counts` à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.scaling.mover_counts` | liste | 0, 10, 100, 1 000, 10 000 (`reasoning:` 0 pour `b`, le plus petit pour `a`, au moins deux pour juger, par décades, §3.4.2) | au moins quatre valeurs, 0 compris | entités | moteur | immédiat | — |
| `test_scenes.idle.world_size` | entier | règle lue sur le matériel : la plus petite puissance de dix d'entités dont les blocs dépassent `test_scenes.idle.cache_multiple` fois le plus grand cache lu (`cpu.levels`) ; la valeur prise est dite en première ligne du rapport. Les comptes n'en dépendent pas ; la taille ne sert qu'à rendre visible au banc un parcours inutile | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.idle.cache_multiple` | entier | 4 (`reasoning:` un monde plusieurs fois plus grand que le plus grand cache ne tient dans aucun) ; à mesurer | 1 à 64 | — | moteur | immédiat | — |
| `test_scenes.flicker.gaps_permille` | liste | 12, 39, 98 (Trillion3D, indice : 3, 10 et 25 pas d'une sortie 8 bits, ramenés à l'étendue) | 1 à 1 000 | ‰ de l'étendue de la sortie | moteur | immédiat | — |
| `test_scenes.anchor.grid` | paire d'entiers | 48 × 32 (Trillion3D, indice) | 4 à 512 | cellules | moteur | immédiat | — |
| `test_scenes.anchor.cell_moved_permille`, `.level_moved_permille`, `.mean_moved_permille` | entiers | 20 ‰, 31 ‰, 25 ‰ (Trillion3D, indices ; 31 ‰ = ses 8 pas sur 255) ; à mesurer | 0 à 1 000 | ‰ | moteur | immédiat | — |
| `test_scenes.estimated_share_permille` | entier | 0 sous Metal avec heures gardées (`reasoning:` Metal rapporte l'heure de chaque image gardée ; c'est aussi le protocole de `bench/latence`) ; ailleurs à mesurer | 0 à 1 000 | ‰ des images | plateforme | immédiat | — |
| `test_scenes.origin_offset_m` | réel double | 0 ; la partie D12 joue 10⁶ (`reasoning:` à un million de mètres, un flottant simple ne garde plus que des pas de plusieurs centimètres) | 0 à 10¹² | m | utilisateur | immédiat | — |
| `test_scenes.max_read_share_permille` | entier | 62 (`reasoning:` environ 1/16 de la mémoire permise au processus, **lue** au démarrage, pour laisser l'essentiel au moteur jugé) ; à mesurer | 1 à 500 | ‰ de la mémoire permise | moteur | immédiat | — |
| `test_scenes.keep_images` | choix : `on_failure`, `never`, `always` | `on_failure` (DEC-131) | — | — | utilisateur | immédiat | — |
| `test_scenes.output_dir` | chemin | `bench/resultats/brut/mires/` (`bench/README.md` : les sorties brutes, ignorées par git) ; sous lui, un chemin stable par mire et par chemin de rendu (§3.10) | sous le projet | — | projet | immédiat | — |

Aucun réglage de marge : la marge d'un seuil est le bruit mesuré (§3.4.4), lu dans `bench/shared`.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format du rapport | 1 | identifie le format ; un changement est une nouvelle version, pas un réglage |
| `auto` refusé comme niveau de qualité | — | une règle (R3), pas une valeur |
| au moins deux contenus jugés par une loi L-CONTENU, au moins quatre points par série | 2, 4 | une règle (R2, §3.4.2) : avec moins, `a` et `b` seraient libres |

### Dans l'éditeur

Ce design n'écrit pas le panneau : l'éditeur existe (l'aperçu d'alors, devenu l'éditeur le 2026-12-03 ; accord
du 2026-12-03, §15), et son design `editeur.md` en possède le code. **Demande à `editeur.md`** (§15) : un panneau
des mires (la liste, « regarder », « juger », le dernier verdict et ses chiffres, les images fautives
d'une partie rouge) qui n'appelle que les commandes du §9, et la mire `editor-cadence` jouée dans l'hôte de
l'éditeur, en plein écran. **Amendement 1 (2026-12-03, validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315))** : ce
panneau prend la forme du **calibreur de mires** (§15, amendement 1) : un sous-menu `Outils › Débogage`, un
onglet où plusieurs mires jouent côte à côte, chacune dans son programme, et qui suivent en direct tout réglage
du moteur changé dans la fenêtre Réglages ; ses temps 0 à 4 vivent dans l'éditeur tel qu'il est, le temps 5
attend la surface partagée de P3b (accord du 2026-12-03, §15) ; le panneau garde le dernier
verdict, ses chiffres et les images fautives d'une partie rouge (A1.2 H).

---

## 10. Stack et dépendances

Aucune dépendance tierce neuve. Les crates du moteur (`t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`,
`t3dd_alloc` avec son option `counting` pour les essais, `t3dd_settings`, `t3dd_topology`, puis `t3dd_engine`,
`t3dd_command`, `t3dd_link`, et en P2 `t3dd_gpu`, `t3dd_present`, `t3dd_input`) entrent lot par lot
(§14), chacune avec sa ligne de `Cargo.toml` accordée au lot qui s'en sert.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (déjà au workspace) | celle du workspace | celles du workspace | MIT OR Apache-2.0 | déjà contrôlées par `deny` | admise |
| `bench-runner` (`bench/shared`, du dépôt, membre hors couches du workspace) | — | — | celle du projet | celles du workspace | admise, **sous réserve** que `dev.crate_graph.check` admette qu'une crate de couche 5, de marque `development`, dépende de cet outil hors couches (demande à `workspace.md`, §15) ; prise à `mires-L3` (règle du bruit, verrou, format du résultat) |

**FLIP écrit en Rust : licence, notice, brevets.**

- **Licence** : le code de référence de NVIDIA est sous BSD-3-Clause (v1.7, « Copyright (c) 2020-2025,
  NVIDIA CORPORATION & AFFILIATES », fichier `LICENSE` lu le 2026-12-02 :
  https://github.com/NVlabs/flip/blob/main/LICENSE ; S44 de `etude-image-temporelle.md`). BSD-3-Clause
  est dans la liste blanche de `deny.toml`. La licence ne contient aucune clause de brevet.
- **D'après les articles** : `mires-L2` écrit FLIP d'après les articles publiés (FLIP 2020, HDR-FLIP
  2021 ; §8), sans traduire le code de référence. **Si l'implémenteur en reprend quoi que ce soit** (une
  table, une constante, une suite d'étapes recopiée), il joint la notice BSD-3 de NVIDIA à la crate
  (`crates/t3dd_test_scenes/licenses/flip-BSD-3-Clause.txt`, son texte entier, avec la ligne de
  copyright) et la cite en tête du fichier qui reprend ; son compte rendu le dit. BSD-3 l'exige pour
  toute redistribution d'un code dérivé, source ou binaire.
- **Brevets** : une recherche générale sur le web le 2026-12-02 (le nom de la mesure, ses auteurs, son
  titulaire ; voir le compte rendu) n'a trouvé **aucun brevet** sur FLIP ; cela ne prouve rien. DEC-146
  demande de lire les brevets avant de reprendre une technique de rendu ; une mesure n'est pas une
  technique de rendu, mais elle est écrite et employée par nous, et un outil de développement jamais
  livré n'est pas pour autant hors d'un brevet (l'usage compte aussi). **À vérifier avant `mires-L2`** :
  une recherche dans les bases de brevets (titulaire NVIDIA, inventeurs des deux articles, mots « carte
  d'erreur perçue », « images alternées »), écrite par un agent de recherche dans
  `docs/references/etude-brevets-rendu.md` ; `mires-L2` en dépend (§14). Si un brevet couvre la mesure,
  `mires-L2` écrit une mesure à nous qui l'évite, et le dit.
- **L'étalon sans l'outil en CI** : les valeurs de l'outil d'origine (v1.7) sur les paires d'essai sont
  gardées dans la crate (`crates/t3dd_test_scenes/tests/data/flip_reference.ron`), avec la version de
  l'outil et la commande qui les a produites ; l'essai `flip_matches_the_reference_values` les lit et
  tourne partout, CI comprise. L'outil ne tourne que pour refaire ces valeurs, à la main.

**Les outils tiers de contrôle** (FLIP d'origine pour l'étalon ; plus tard, peut-être ColorVideoVDP,
licence MIT lue le 2026-12-02 ; CGVQM, code Apache-2.0, poids non vérifiés ; §8) suivent **une règle
propre à ce design** : des programmes tiers lancés comme programmes séparés, jamais liés, jamais livrés,
jamais dans la CI, sur la machine de mesure, pour produire ou recouper un étalon. Ce n'est pas DEC-077
(qui ne parle que du compilateur du moteur web lancé par l'export) : c'est un écart à « tout en Rust »,
qui couvre aussi les outils, porté au §13.1. Avant le lot qui lance l'un d'eux, sa licence et celle de
ce qu'il tire (pour CGVQM : ses poids et sa chaîne) sont relues ; ce lot en dépend.

### Frontières non Rust

Aucune.

---

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| des mires en fichiers d'assets (scènes importées) | des scènes riches tout de suite | l'import et la cuisson n'arrivent qu'en P4 ; un fichier dérive sans que le code le voie ; un monde par code est exact, à graine, relu comme du code |
| juger les mires lourdes à l'œil, preuve plus tard | plus rapide à écrire | c'est le retard du moteur web (étude 3.c, point 8) : une mire sans preuve ne casse aucun contrôle (R1, EX-12) |
| prouver un coût par un temps en millisecondes, en CI | le chiffre parle | un temps dépend de la machine (DEC-148) et du bruit ; un compte est exact partout : les comptes en CI, les temps au banc (R5) |
| comparer à des images gardées pixel pour pixel | simple | elles changent avec le pilote et le backend ; nos preuves sont relatives (jumeau, monde frais, référence rendue sur le même appareil) ; l'ancre ne garde qu'une grille grossière, contre le changement de sujet |
| reprendre le banc, les seuils ou les scènes du moteur web | gagner du temps | ses valeurs sont des indices (T3D-9), une part de ses noms et de ses niveaux de détail du monde vient du moteur étudié (T3D-10) ; on reprend des notions, pas du code |
| lancer le compilateur du moteur web pour donner des niveaux du monde aux mires (EX-16) | une mire du monde avant P6 | la mire jugerait le compilateur du moteur web, pas le nôtre ; et ses niveaux de détail du monde reprennent des noms et des valeurs que le web tient du moteur étudié (étude, partie 3.e ; T3D-10). DEC-285 (3) en tire des notions, par lecture ; la mire du monde attend `monde.md`. (Sa licence, PolyForm Noncommercial, ne serait pas la raison : lancé comme programme séparé, il ne change rien, DEC-077, étude §2.6.) |
| mettre les mires dans la crate de chaque système (`#[cfg(test)]`) | près du code | une mire a besoin du moteur assemblé ; les mires « rue » croisent plusieurs systèmes ; le contrat, les mesures et le banc seraient écrits plusieurs fois |
| une seule crate pour toutes les mires | simple | elle dépendrait de tout le rendu et se reconstruirait à chaque changement (D14) |
| mesurer la cadence dans une petite fenêtre | plus commode pendant le travail | règle du mainteneur (DEC-285) ; une petite fenêtre coûte moins en pixels et passe par un autre chemin de composition : le chiffre ne vaut pas pour le plein écran |
| prendre le rendu hors temps réel d'Unreal comme vérité des mires | une seule référence | il faudrait refaire chaque mire dans Unreal ; DEC-075 le réserve à C-11 ; une mire doit tourner en CI |
| une horloge virtuelle pour juger la cadence | rejouable | une cadence n'existe que sur un écran (étude 3.c, point 6) ; l'horloge virtuelle sert aux preuves d'image et de compte |
| un script extérieur pour enchaîner les mires | rapide à écrire | tout en Rust ; tout passe par des commandes (règles n°1 et n°3) : la série est `test_scenes.batch.run` |
| une marge fixe pour les seuils mesurés (les 5 % plus 0,002 du moteur web) | simple, déjà éprouvée sur le web | un nombre choisi, qui laisse passer en silence une régression plus petite que lui (R2) ; le bruit mesuré de la mire (A/A, DEC-103) suffit, et il est nul pour un compte (§3.4.4) |
| laisser l'agent qui conduit relever un seuil, raison écrite | plus rapide | relever un seuil retire une promesse : DEC-264 le réserve au mainteneur ; DEC-080 : un défaut de performance se corrige, il ne se fige pas ; la commande exige donc sa décision (§9) |
| refaire chaque mire dans Unreal pour comparer phénomène par phénomène | une comparaison plus fine que trois scènes | la règle 05 fixe la comparaison aux trois scènes `cmp-*` (CMP-1 à CMP-3), avec C-10 et C-11 (DEC-069, DEC-074, DEC-075) ; un coût que personne n'a demandé ; une mire juge notre image contre la bonne image, pas contre Unreal |

---

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 côté processeur (comptes) | `idle-core`, temps simulé | essai `idle_core_proof` (étape `mires`) | 0 pas, 0 image, 0 allocation (`frame.md` §3.10) |
| C-5 (réveils, temps) | `idle-core` et `idle-host` en temps réel | `bench/mires` les juge ; C-5 est **publié** par `bench/scene-immobile-cpu` et `bench/scene-immobile-gpu` de leurs designs, sur le monde de la mire | seuils de `frame.md`, `gpu.md` (DEC-241), `presentation.md` |
| lois du cœur | `scale-core`, série du monde et série du contenu | essai `scale_core_proof` ; `bench/mires` (exposants, publiés par lui) | L-CONTENU ; lignes reçues et publiées égales à celles du plus petit monde ; tâches lancées publiées sans seuil |
| C-4 | — | `bench/ecs-scaling` (`ecs-L9`), pas ici | celui de la règle 05 |
| régularité sous charge | `cadence-under-load`, plein écran sans bord | `bench/mires` la publie (une mesure à lui) | la règle de C-6 pour les paires qui tiennent dans la période ; LAT-F16 pour les autres ; l'attente du GPU à mesurer |
| C-6 | le monde de `cadence-under-load` sans charge | `bench/pacing` (`presentation.md`), qui le publie | règle 05 |
| C-7 | `latency` | `bench/latence` (`presentation.md`), qui le publie | règle 05 |
| C-2 | à chaque partie, allocateur qui compte | §3.4.5 | 0 |
| C-3 | à chaque partie, dès `gpu-L6` | §3.4.5 | 0 |
| C-1 | build incrémental de `t3dd_test_scenes` | `bench/temps-de-build` | < 5 s |
| C-8, C-9 | parité des commandes `test_scenes.*`, couverture des réglages | essais du socle | 100 % |
| C-10, C-11 | aux `cmp-*` | — | — |

**Essais.**

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `scene_world_is_a_pure_function_of_seed_and_load` | même graine, même charge : même monde, octet pour octet | `mires-L1a` |
| `motion_is_a_pure_function_of_sim_time` | les poses ne lisent que le temps simulé | `mires-L1a` |
| `idle_core_proof`, `idle_core_red_under_idle_writer`, `idle_core_red_under_idle_timer` | la preuve du repos du cœur sur les comptes qui existent, et ses deux mutants | `mires-L1a` |
| `idle_core_ends_on_its_dated_step` | la partie en `as_fast_as_possible` finit sur sa commande datée, le pas qu'elle réveille hors du compte | `mires-L1a` |
| `scale_core_proof`, `scale_core_red_under_scan_all` | les deux séries de `scale-core` sur les comptes qui existent, et son mutant | `mires-L1a` |
| `scale_core_rows_do_not_change_with_workers` | mêmes lignes reçues et publiées de 1 worker au nombre que l'ordonnanceur donne à l'image ; les tâches lancées publiées par nombre de workers (D2) | `mires-L1a` |
| `law_bounded_by_content_reads_b_at_rest_and_a_on_the_smallest_content`, `law_needs_two_contents_to_judge`, `law_independent_of_size_holds_exactly` | les lois n'ont aucun nombre libre ; une série trop courte est refusée par son nom | `mires-L1a` |
| `a_proof_that_read_nothing_fails_by_name` | une preuve sans lecture échoue | `mires-L1a` |
| `test_scene_systems_allocate_nothing` | zéro allocation dans les systèmes de la mire | `mires-L1a` |
| `scale_core_reads_no_row_in_an_unchanged_block`, `idle_core_runs_no_system` | les comptes par système de l'ECS (statistiques de nœud) : aucune ligne lue hors des blocs qui ont changé ; aucun système exécuté au repos | `mires-L1b` |
| `flip_matches_the_reference_values` | notre FLIP rend les valeurs gardées de l'outil d'origine sur des paires d'essai (tolérance de l'arrondi, dite) ; tourne en CI, sans l'outil | `mires-L2` |
| `trail_residual_sees_a_painted_trail`, `discovery_memory_sees_a_slow_fade`, `flicker_share_counts_a_blinking_pixel`, `detail_jump_ignores_pure_motion` | les mesures d'image, sur des images synthétiques | `mires-L2` |
| `anchor_stops_a_changed_subject`, `census_change_stops_the_run` | une ancre qui a bougé, ou un mot du recensement qui a changé, arrête la partie par son nom (sur des recensements synthétiques ; le vrai recensement vient avec le rendu) | `mires-L2` |
| `every_scene_turns_red_under_its_mutant` | chaque mire de comptes et d'images du catalogue, rouge sous chacun de ses mutants, verte sans ; les mires qui chronomètrent jouent leurs mutants dans `test_scenes.batch.run` (`mutants`), sur la machine de mesure | `mires-L3`, puis chaque lot qui ajoute une mire |
| `tighten_never_raises`, `threshold_write_refuses_an_existing_file`, `threshold_write_needs_red_mutants`, `threshold_raise_needs_a_decision`, `threshold_margin_is_the_measured_noise` | les règles des seuils (R2, §3.4.4) | `mires-L3` |
| `quality_auto_is_refused`, `test_scenes_off_costs_nothing`, `test_scenes_absent_from_a_production_output` | R3 ; DEC-101 : éteint, rien ; absent d'une sortie « production » (`project.module.check_presence`) | `mires-L3` |
| `a_crashed_scene_is_named_and_the_batch_goes_on`, `batch_stops_at_the_first_red` | un processus par mire ; l'arrêt à la première rouge, sauf `keep_going` | `mires-L3` |
| `origin_offset_keeps_the_counts` | D12 : les mêmes comptes loin de l'origine | `mires-L3` |
| `result_clear_keeps_a_copy_and_restores_by_group` | DEC-131, R9 ; rien ne part sans copie, `backup.restore {group}` remet ce qui est parti ensemble | `mires-L3` |
| `a_scene_writes_at_its_stable_path` | deux parties de la même mire et du même chemin : la seconde remplace la première ; après plus de `persist.backups_kept` parties, la réserve n'en garde que `persist.backups_kept` versions par chemin (elle reste bornée) | `mires-L3` |
| `report_head_says_fullscreen_and_the_display_read` | la première ligne | `mires-L4` |
| `idle_host_proof`, `idle_host_red_under_redraw_always` | le repos de l'hôte fenêtré, en comptes | `mires-L5` |
| `cadence_reads_display_times_not_submit_times`, `cadence_red_under_jitter_load`, `fullscreen_is_borderless_by_default` | la cadence lue sur l'écran, son mutant, le plein écran qui compte | `mires-L6` |
| `latency_red_under_late_read` | le défaut volontaire de `latency` la met au rouge | `mires-L7` |

**Le module au choix** : `test_scenes_off_costs_nothing` (éteint, rien) ; ce qu'il pèse dans un jeu livré :
rien, il n'y entre pas (`test_scenes_absent_from_a_production_output`, par `project.module.check_presence`
en sortie « production »).

**Exemple exécutable dans `examples/`** : sans objet ; le programme `t3dd-test-scenes` de la crate en
tient lieu (il se lance seul, sans fenêtre, et chaque commande du §9 s'y joue).

---

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

- **Le mot « mire » avait deux sens dans le dépôt** : `gpu.md`, `presentation.md` et le plan appelaient
  « mire » l'image fixe de `p2-image-d-essai` et de `p2-fenetre`. **Ce design règle le mot** : « mire »
  désigne toujours une scène d'essai qui juge (le mot de DEC-285) ; l'image fixe de la première fenêtre
  s'appelle **« image d'essai »** ; une image de calibration (le blanc de papier) s'appelle **« image de
  réglage »**. Dans le code, rien ne change : les noms sont en anglais (`test_scene`), et ne se
  confondent pas avec l'image d'essai. Ce design ne modifie aucun autre document : l'amendement de
  vocabulaire est demandé, ligne par ligne, au §15 ; il ne retire aucune promesse (DEC-264).
- **La mesure de stabilité de C-11 attend O-18** (`image-finale.md`) : jusque-là, les mires prennent la
  part qui scintille.
- **Des outils tiers qui ne sont pas en Rust** (l'outil FLIP d'origine pour refaire l'étalon ; plus
  tard, peut-être ColorVideoVDP) : écart à « tout en Rust », qui couvre les outils. Coût : aucun dans le
  moteur ni dans la CI ; ces programmes sont lancés à part, à la main, sur la machine de mesure, pour
  produire ou recouper un étalon, jamais liés ni livrés (§10).
- **Les lots de P2 en cours n'ont pas de mire avant la première fenêtre** (DEC-285 (2)) : de `gpu-L3` à
  `exemple-L1`, aucun ne peut être jugé par une mire du catalogue, puisque la première mire de la carte et
  de la fenêtre (`idle-host`) a besoin de la fenêtre que livre `exemple-L1`. Ils tiennent leurs essais
  bloquants (repos de la carte de DEC-241, C-2, C-3). Ce qui suit est jugé (§14).
- **`presentation-L3` ne peut pas être jugé par `cadence-under-load`**, ni `bancs-L1` par `latency` :
  ces mires lisent ce que ces lots écrivent (les marqueurs, le banc de latence). Elles arrivent dans le
  lot qui suit (`mires-L6`, `mires-L7`), et tout lot qui touche ensuite ces systèmes fusionne avec elles
  vertes. Coût : un lot de chaque système passe sans sa mire ; le mainteneur le voit à la porte.
- **`latency` attend un crochet d'essai de `presentation.md`** pour son défaut volontaire : sans lui, elle
  n'entre pas au catalogue (R1).
- **`idle-host` juge en comptes ce que le moteur compte déjà** (images, images rendues et présentées) ;
  les soumissions et les réveils des fils de veille et de présentation sont demandés à `gpu.md` et à
  `presentation.md` (§15) ; tant qu'ils manquent, ils ne se jugent qu'au banc (`mires-L6`).

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| les comptes dont les mires ont besoin manquent aux designs (§15) | l'état est écrit dès maintenant (§3.5) : `mires-L1a` n'emploie que ce qui existe ; ce qui manque (statistiques de nœud de l'ECS, peut-être les voies de publication) passe à `mires-L1b`, qui attend son lot ; un lot qui trouve un manque s'arrête plutôt que de le contourner |
| les images de lavapipe, WARP et Metal diffèrent | preuves relatives, seuils par chemin, plancher A/A par chemin |
| la machine de mesure sert au mainteneur | les mires qui chronomètrent ne tournent qu'au moment qu'il choisit (question du §13.4) ; refus « machine pas au repos » |
| un plancher A/A grand sur un chemin non déterministe rend un seuil lâche | les preuves d'image se jouent en `lockstep` et, d'abord, sur le backend de référence (plancher nul) ; le plancher est publié à côté de chaque chiffre |
| les mires se multiplient et coûtent trop de temps de contrôle | une par phénomène ; la CI aux portes seulement ; `test_scenes.batch.max` |
| un seuil « à mesurer d'abord » fixé sur un moteur encore lent fige la lenteur | il ne fait que baisser ; la règle 05 et C-10 restent au-dessus ; un défaut de performance se corrige (DEC-080), il ne se fige pas dans un seuil |

### 13.3 Ce qui reste à détailler

- **Les scènes exactes des familles de l'image** (§3.7) : par le design de chaque système, sur ce contrat
  (R7).
- **La valeur « images pour suivre un mobile »** de chaque passe qui garde une histoire : choix du design de
  la passe ; recommandation de ce design : zéro, comme le mainteneur l'a ordonné au moteur web ; la mire
  vérifie la valeur déclarée.
- **La charge GPU après P3** (le noyau de calcul de durée réglée) : demandée à `shaders-et-pipelines.md`
  (§15) ; d'ici là, les copies de `mires-L6`.
- **Le lot de l'ECS qui livre les statistiques de nœud** : à nommer par l'amendement de `ecs.md` (§15).
- **Les lots qui livrent les soumissions par file et les réveils des fils de veille et de présentation** :
  à nommer par les amendements de `gpu.md` et de `presentation.md` (§15) ; `mires-L5` les juge en comptes
  s'ils sont fusionnés à son ouverture ; sinon le banc (`mires-L6`) les mesure, et la preuve en comptes
  d'`idle-host` les prend au premier lot de mire qui suit leur fusion (les lignes de
  `src/host_scenes/idle.rs` qui les lisent lui sont accordées).
- **Les brevets de FLIP** : à lire avant `mires-L2` (§10).

### 13.4 Questions pour le mainteneur

1. **À quel moment une série de mires peut-elle occuper votre écran en plein écran ?** Vous avez déjà dit
   que les bancs se mesurent quand la machine est libre (DEC-235) ; ce qui est neuf, c'est qu'une série de
   mires prend aussi votre écran entier, de quelques minutes à une demi-heure.
   *Recommandation* : (a) à la fin d'une étape, seulement quand vous avez dit que vous vous absentez, ou
   la nuit ; sinon la série attend. Autres choix : (b) seulement à la fin d'un chantier, avant le rapport ;
   (c) à tout moment où l'agent qui conduit la juge utile.

**Tranché par les règles déjà écrites, sans question** :

- **Refaire chaque mire dans Unreal ?** Non. La règle 05 fixe la comparaison avec Unreal aux trois scènes
  `cmp-*` (CMP-1 à CMP-3), avec C-10 et C-11 (DEC-069, DEC-074) ; l'image de référence de C-11 est le
  rendu hors temps réel d'Unreal, aux `cmp-*` seulement (DEC-075). Une mire juge notre image contre la
  bonne image (§3.4.1) ; ajouter des scènes de comparaison serait un coût que personne n'a demandé (§11).
- **Qui relève un seuil ?** Le mainteneur seul : relever un seuil retire une promesse, ce que DEC-264
  réserve au mainteneur ; DEC-080 veut qu'un défaut de performance se corrige. La commande
  `test_scenes.threshold.raise` exige le numéro de sa décision et passe par la confirmation d'une
  personne (§3.4.4, §9).

---

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `mires-L1a` **le contrat et le cœur, sur ce qui existe** (part dès la validation) | la crate `t3dd_test_scenes` (sa ligne de `tools/crates.tsv`, chantier P1, écrite par l'agent qui conduit) ; le contrat (§3.2) ; le constructeur de monde ; la déclaration des réglages `test_scenes.*` et de leurs défauts (inscrits au registre par `mires-L3`) ; les lois (§3.4.2) ; `idle-core` et `scale-core` sur les comptes qui existent (les comptes que rendront `frame.status` et `task.status`, lus par l'API publique, `Conductor::status` et `Conductor::tracks` de `t3dd_frame` (avec `track_steps`, `steps_slept` et `output_images`, `crates/t3dd_frame/src/conductor/cycle.rs`), les compteurs de `t3dd_tasks` (`Scheduler::counter`) ; allocateur qui compte, lignes reçues par le lecteur de la mire ; les voies de publication si elles se lisent, vérifié à l'ouverture), en essais d'intégration sur `t3dd_ecs`, `t3dd_tasks`, `t3dd_frame` et `t3dd_alloc`, sans façade ni module ; le constructeur prend le décalage d'origine (`test_scenes.origin_offset_m`), joué par `mires-L3` | `crates/t3dd_test_scenes/{Cargo.toml,src/lib.rs,src/contract.rs,src/builder.rs,src/laws.rs,src/settings.rs,src/core_scenes/{mod.rs,idle.rs,scale.rs}}`, `crates/t3dd_test_scenes/tests/core_scenes.rs` | ce design validé ; rien d'autre (`t3dd_ecs`, `t3dd_tasks`, `t3dd_frame`, `t3dd_alloc`, `t3dd_settings` et `t3dd_topology`, qui donne `cpu.levels` sans façade, sont fusionnées) | les essais `mires-L1a` du §12 verts, chacun vu rouge sous son mutant ; `tools/check.sh` passé |
| `mires-L1b` **ce que le monde a lu** | les comptes par système de `idle-core` et `scale-core` ; la preuve « aucune ligne lue dans un bloc inchangé » ; les lignes publiées si `mires-L1a` n'a pas pu les lire | `crates/t3dd_test_scenes/src/core_scenes/node_counts.rs`, `crates/t3dd_test_scenes/tests/core_scenes_nodes.rs` ; la ligne `mod node_counts` de `src/core_scenes/mod.rs` (accordée à ce lot) | `mires-L1a` ; l'amendement de `ecs.md` et le lot de l'ECS qui livre les statistiques de nœud (§15) ; s'il le faut, celui de `frame.md` pour les voies de publication | `scale_core_reads_no_row_in_an_unchanged_block`, `idle_core_runs_no_system` verts, rouges sous `scan_all` et `idle_writer` |
| `mires-L2` **les mesures d'image** | FLIP en Rust d'après les articles, résidu de traînée, mémoire d'une découverte, part qui scintille, saut d'un niveau, ancre, comparaison de recensements ; essais sur images synthétiques ; les valeurs gardées de l'outil d'origine | `crates/t3dd_test_scenes/src/measure/**`, `crates/t3dd_test_scenes/tests/measure.rs`, `crates/t3dd_test_scenes/tests/data/**`, `crates/t3dd_test_scenes/licenses/**` (seulement si un morceau du code de référence est repris, §10) ; la ligne `pub mod measure` de `src/lib.rs` (accordée à ce lot) | `mires-L1a` ; la lecture des brevets de FLIP et celle des licences de ce que tire l'outil d'origine pour refaire l'étalon (§10) | les essais `mires-L2` verts, en CI sans l'outil d'origine |
| `mires-L3` **le module, l'hôte, la série, le contrôle** | le module `test_scenes` (commandes du §9, inscription des réglages, résultats, seuils écrits, abaissés et relevés, plancher A/A, bruit lu dans `bench/shared`), `test_scenes.batch.run` et ses processus neufs, le programme `t3dd-test-scenes` sans fenêtre, la partie loin de l'origine en comptes, le manuel ; l'étape `mires` de `tools/check.sh` et son passage en CI | `crates/t3dd_test_scenes/src/{module.rs,commands/**,results.rs,thresholds.rs,catalogue.rs,batch.rs}`, `crates/t3dd_test_scenes/src/bin/t3dd-test-scenes.rs`, `crates/t3dd_test_scenes/thresholds/` (le dossier ; les seuils d'une mire appartiennent au lot qui l'ajoute), `crates/t3dd_test_scenes/tests/module.rs`, `docs/manual/test-scenes.md` ; accordées à ce lot : la ligne de `docs/manual/test-scenes.md` dans `docs/help/en/README.md` ; ses lignes de `Cargo.toml` (`t3dd_engine`, `t3dd_command`, `t3dd_link`, `bench-runner`, `serde_json`, la clé `default-only-in` du module, le binaire) et de `src/lib.rs` (ses modules) ; les lignes de l'étape `mires` dans `tools/check.sh` et dans `.github/workflows/ci.yml`, et la commande `dev.*` dans `xtask`, si l'amendement de `workspace.md` les lui accorde (sinon au lot que cet amendement nomme) | `mires-L1a` ; `core-L7b` (la façade) ; la marque bornée de `core.md` ; l'amendement de `workspace.md` (§15) | `every_scene_turns_red_under_its_mutant` et les essais `mires-L3` du §12 verts ; parité C-8, couverture C-9 |
| `mires-L4` **le banc** | `bench/mires` : un lanceur de `test_scenes.batch.run` sur la machine de mesure (verrou, première ligne, JSON) ; `idle-core` et `scale-core` en temps réel (réveils, temps, exposants) ; sa fiche | `bench/mires/**` ; la ligne `mires` des « Bancs prévus » de `bench/README.md` (accordée à ce lot) | `mires-L3` | le banc lancé sur la machine de mesure ; son JSON versé ; la fiche selon le gabarit |
| `mires-L5` **le repos de la fenêtre, en comptes** | `idle-host` en comptes | `crates/t3dd_test_scenes/src/host_scenes/{mod.rs,idle.rs}`, `crates/t3dd_test_scenes/tests/host_scenes_idle.rs` ; accordées à ce lot : la ligne `mod host_scenes` de `src/lib.rs`, ses lignes de `Cargo.toml` (`t3dd_gpu`, `t3dd_present`, `t3dd_input`) et les lignes du programme qui ouvrent l'hôte fenêtré, sa ligne de `src/catalogue.rs` et `thresholds/idle-host/**` (hors des fichiers du régime chronométré, accordés à `mires-L6`) | `mires-L3` ; `exemple-L1` | `idle_host_proof` vert, rouge sous `redraw_always` |
| `mires-L6` **la cadence en plein écran, et le repos chronométré** | `cadence-under-load` : la barre et la règle, la charge processeur, la charge GPU par copies étalonnées, la lecture des marqueurs, le plein écran sans bord ; la part chronométrée d'`idle-host` (temps GPU et réveils par seconde) | `crates/t3dd_test_scenes/src/host_scenes/{cadence.rs,idle_timed.rs}`, `crates/t3dd_test_scenes/tests/host_scenes_cadence.rs` ; leurs lignes de `src/host_scenes/mod.rs` (accordées à ce lot) ; sa ligne de `src/catalogue.rs` et `thresholds/cadence-under-load/**` (accordées à ce lot) ; les fichiers de seuils du régime chronométré d'`idle-host`, sous `thresholds/idle-host/` (accordés à ce lot) | `mires-L4`, `mires-L5` ; `presentation-L3` (marqueurs ; il amène `gpu-L7` et `gpu.timing.get`) | les essais `mires-L6` verts ; la série des paires de charges jouée en plein écran sur la machine de mesure, publiée avec « plein écran : oui » |
| `mires-L7` **la latence** | `latency` inscrite par référence, son défaut volontaire `late_read` par le crochet d'essai | `crates/t3dd_test_scenes/src/host_scenes/latency.rs`, `crates/t3dd_test_scenes/tests/host_scenes_latency.rs` ; sa ligne de `src/host_scenes/mod.rs` (accordée à ce lot) ; sa ligne de `src/catalogue.rs` et `thresholds/latency/**` (accordées à ce lot) | `mires-L3`, `mires-L5` ; `bancs-L1` (qui suit `exemple-L2` et `presentation-L3`) ; le crochet d'essai de `presentation.md` (§15) | `latency_red_under_late_read` ; `latency` au catalogue |
| les lots des familles de l'image | une crate par famille (ou groupe de familles), un lot par mire | nommés par `renderer.md`, `eclairage.md`, `upscaling.md` (P3), `editeur.md` (P3b), `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c), `peau-et-yeux.md`, `cheveux-et-tissu.md` (P3d), `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6), `particules.md` (P6b), `terrain.md`, `vegetation.md` (P6c), les designs de P10 | `mires-L3` et le premier lot du système jugé | la mire verte, son mutant rouge, avant la fusion de tout lot qui touche ce système (R7) |

**Ce qui part, et dans quel ordre.** `mires-L1a` part dès la validation : il n'emploie que des crates
déjà fusionnées. Il prend la place de l'optimisation du moteur déjà écrit (DEC-285 (1)) ; l'ordre entre
lui et les autres travaux de cette place est celui que tient l'agent qui conduit (DEC-266, DEC-285).
Ensuite, chaque lot part dès que ses dépendances sont fusionnées. `mires-L2` et `mires-L3` ne dépendent
que de `mires-L1a` (et `mires-L3` aussi de `core-L7b` et des deux amendements) et ne possèdent aucun
fichier commun, hors des lignes accordées de `Cargo.toml` et `src/lib.rs` : ils peuvent avancer en
parallèle si des places le permettent (DEC-238, DEC-285 (1)) ; `mires-L1b` attend le lot de l'ECS et peut
avancer à côté d'eux ; `mires-L4` suit `mires-L3` ; `mires-L5` attend la première fenêtre et, comme tout
le code de P2 hors du chemin de la première fenêtre, la porte de P1 (`P2-lots.md`, « Ce qui peut partir,
et quand ») ; `mires-L6` et `mires-L7` suivent `mires-L5`, et attendent les marqueurs, et pour
`mires-L7` le banc de latence et le crochet d'essai. Ce paragraphe n'ajoute aucune règle au plan :
les places et l'ordre restent ceux du plan, où les lots sont à inscrire (§15).

**Les lots de P2 en cours et leurs mires** (DEC-285 (2)). Les lots du chemin de la première fenêtre en
cours (`gpu-L3` à `exemple-L1`, `docs/plan/P2-lots.md`) passent sans mire, faute de fenêtre (§13.1).
Ensuite : `idle-host` (`mires-L5`) part dès `exemple-L1` ; ce design demande au plan et à
`presentation.md` (§15) que `presentation-L2` (le rythme) ne fusionne qu'avec `idle-host` vert, et que
tout lot qui touche le rythme, la présentation ou la soumission après `presentation-L3` ne fusionne qu'avec
`cadence-under-load` verte, puis, après `bancs-L1`, avec `latency` verte (R7).

---

## 15. Amendements

### Amendement 1 — Le calibreur de mires dans l'éditeur (2026-12-03, repris après sa conformité)

> **Écrit par l'architecte (capacité neuve) ; validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315).** Aucun bloc
> « Validation » n'est touché. Cet amendement se valide à part du reste de ce design : le mainteneur
> peut valider les mires sans le calibreur, ou le calibreur avec elles. **Sa seule question (A1.13), garder
> l'aperçu de l'éditeur ou non, est tranchée le 2026-12-03** : l'aperçu devient l'éditeur et reste ; les
> temps 3 et 4 existent (accord du 2026-12-03, à la fin du §15). Repris le 2026-12-03 après sa
> lecture de conformité (`.claude/worktrees/comptes-rendus/conformite/calibreur-de-mires-conformite-2026-12-03.md` :
> M1 à M10, m1 à m13, tous versés) et les consignes de l'agent qui conduit du même jour.

**La demande.** Le mainteneur, le 2026-12-03, dans ses mots : « je veux voir les mire dans un menu debug de
l'editeur pour les jouer une sorte de qualibrateur. en gros pouvoir ouvrir une ou plusieur mires dans
l'editeur et comme on peut tout parametrer sans exceptions on pourra faire des ajustement en temps réel ».
Précisions transmises le même jour par l'agent qui conduit, sur sa parole : (1) « tout paramétrer » est la
règle n°4 déjà tenue : **le calibreur n'écrit aucun réglage neuf** ; (2) les réglages se changent **dans la
fenêtre Réglages qui existe déjà** (dans l'éditeur : `examples/p2-apercu/src/config.rs` et `src/engine_settings.rs`,
qui lisent le vrai registre `t3dd_settings` et écrivent par `preview.setting.set` et
`preview.setting.clear`) : **le calibreur ne crée ni réglages ni panneau de réglages** ; (3) confirmé par
le mainteneur : « l'editeur doit pouvoir modifier tous les reglages du moteurs en temps reel ».

**Pourquoi dans ce design.** Quand cet amendement s'écrit, aucun design ne gouverne encore l'éditeur :
`editeur.md` s'écrit d'après l'éditeur qui existe (accord du 2026-12-03, ci-dessous) ; la part éditeur du
calibreur lui est demandée (« Demandes aux autres designs »). Ce design possède les mires, leur mode
« regarder » (`test_scenes.show`, §3.8) et la demande d'un panneau des mires à l'éditeur (§9 « Dans
l'éditeur », §15) : le calibreur en est la forme ; `presentation.md` ne possède que la fenêtre et sa
présentation, pas ce qu'on y montre.

#### A1.1 En mots de tous les jours

- Dans la barre de menus du système, le menu **Outils** gagne un sous-menu **Débogage**. Il liste chaque mire
  du moteur, rangée par famille, puis l'image d'essai de la carte graphique. Une mire que le moteur ne sait
  pas encore jouer y est grisée, et dit ce qu'elle attend.
- Un clic ouvre la mire dans un onglet **Calibreur** au centre de l'éditeur. Un second clic ouvre une
  seconde mire **à côté** de la première ; jusqu'à quatre côte à côte ; chacune peut aussi partir dans sa
  propre fenêtre. La même mire peut s'ouvrir deux fois.
- Chaque mire tourne **dans son propre petit programme du moteur**, lancé par l'éditeur : si elle plante,
  l'éditeur reste ouvert et le volet le dit ; si l'éditeur s'arrête ou plante, ses mires s'arrêtent avec lui.
- **Tout réglage du moteur se change depuis la fenêtre Réglages (celle qui existe), et les mires ouvertes le
  suivent en direct** : la valeur part à la mire pendant que vous tirez le curseur. Un réglage que le moteur
  ne prend qu'en se rechargeant (une ressource, le monde, un module, le programme) s'applique une fois le
  curseur relâché, en rechargeant juste ce qu'il faut dans la mire. Seule exception, par nature : un réglage
  de **compilation**, qui demande de recompiler le moteur ; la fenêtre le dit.
- La fenêtre Réglages applique chaque valeur **dès qu'elle change**, toujours, comme l'éditeur d'Unreal ;
  **Annuler** remet tout comme avant l'ouverture de la fenêtre, **OK** garde.
- Chaque volet a un bouton **Réglages qu'elle juge** : il ouvre la fenêtre Réglages à la page des réglages
  des systèmes que la mire juge ; Détails donne aussi le lien vers les réglages de la mire elle-même. Aucune
  liste de réglages n'est écrite à la main.
- Fermé, le calibreur ne coûte rien : aucun programme, aucun fil, aucune image.
- **Ce que vous verrez, et quand** (A1.3, sans rien promettre de plus que le plan) : dès son premier temps, le
  menu et l'onglet, **sans rien qui joue** ; après la fusion de `gpu-L3`, **l'image d'essai du moteur** dans un
  volet ; après `metal-L1`, la même rendue par la carte, à côté. **L'image d'essai n'est pas une mire** : elle
  ne juge rien (§13.1). Après `mires-L1a` et `mires-L3`, les premières vraies mires (des comptes, pas d'image)
  se jouent **au terminal** (`t3dd-test-scenes --show`) **et dans l'éditeur** (temps 3), leurs chiffres qui
  bougent quand vous changez un réglage ; puis les mires de la fenêtre (cadence, latence), lancées depuis le
  menu dans leur propre fenêtre (temps 4). Les mires d'image dans des volets attendent le rendu et la vue 3D
  de l'éditeur (temps 5, P3 et P3b). *(Accord du 2026-12-03 : l'aperçu est devenu l'éditeur et reste ; A1.13
  tranchée.)*

#### A1.2 Les décisions, et pourquoi

| # | Décision | Pourquoi |
|---|----------|----------|
| A | **Le menu : un sous-menu `Outils › Débogage`**, commande `preview.calibrator.menu` (éditeur, sous le préfixe que portent aujourd'hui ses commandes ; `editeur.md` leur donne leurs noms). Ses lignes, dans l'ordre : « Calibreur de mires » (ouvre l'onglet vide) ; une règle ; un titre par famille du §3.2 (`optimisation`, `motion`, `ghosting`…), sous lui une ligne par mire du catalogue ; un titre « Images d'essai », sous lui « Image d'essai — référence » et « Image d'essai — Metal » (et une ligne par backend que le binaire tient) ; une règle ; « Fermer toutes les mires ». Un seul niveau de sous-menu, comme les menus de l'éditeur web (`trillion3d-interface.md` §7.1). Les titres de famille sont des lignes inertes, comme ceux du menu Acteur de l'éditeur. La ligne « Débogage » du menu Outils est un **écart voulu au web**, écrit dans la table du web de l'essai de `sysmenu.rs` | **DEC-277** : l'éditeur étudié range ses outils de débogage et d'essai dans un sous-menu « Débogage » de son menu Outils, en deux groupes (débogage, essais) ; lu dans son source le 2026-12-03, reporté en mots propres dans `docs/specs/editeur.md` §17.11. Les mots du mainteneur (« un menu debug ») s'y lisent. La barre de menus garde l'ordre du web, sans menu de plus. Un menu « Débogage » en tête de barre (Godot, Xcode) s'écarterait de la référence de DEC-277 sans raison qui le demande |
| B | **Une ligne grisée dit pourquoi** : une mire que le moteur ne sait pas encore jouer, ou que cet hôte n'a pas (module `test_scenes` non pris, backend absent), reste dans la liste, grisée, et sa raison se lit dans la bulle de la ligne là où le menu du système en montre une, et toujours dans l'onglet Calibreur (la liste de son état vide). Une ligne grisée ne s'ouvre pas depuis le menu ; dans la liste de l'onglet, la choisir place un **volet vide qui décrit la mire**, sans lancer de programme | la règle de l'éditeur web : « une ligne sans effet sur cet onglet est grisée en disant pourquoi » (`trillion3d-interface.md` §7.1) ; le guide d'Apple : une ligne qui ne peut pas agir se grise plutôt que de disparaître ; le volet vide qui décrit est ce qui rend le temps 0 utile et essayable (A1.3) |
| C | **Où la mire s'ouvre : un onglet de document « Calibreur »**, au centre, parmi les documents. Il se partage en volets : un, deux côte à côte, deux l'un sur l'autre, trois, quatre (la liste des dispositions de la vue de scène du web, « jusqu'à quatre volets », `trillion3d-interface.md` §7.3) ; une mire ouverte va dans le volet libre suivant et l'onglet passe à la disposition qui le loge. Au-delà de quatre, ou à la demande (« Détacher dans une fenêtre »), une mire part dans **une fenêtre du système** à elle, avec l'en-tête de l'éditeur, et revient par « Rattacher » (le mécanisme des panneaux détachés de l'éditeur, `src/panel_menu.rs`). **Les mires qui chronomètrent** (`cadence-under-load`, `latency`, et la part chronométrée d'`idle-host`) ne s'ouvrent jamais dans un volet : toujours dans la fenêtre de leur propre programme, en plein écran sans bord, à la définition et à la cadence lues de l'écran (R5, §3.6), le volet disant « jouée dans sa fenêtre » | un document au centre est la place d'un sujet qu'on regarde (DEC-081, la disposition du web) ; plusieurs volets d'un même onglet, c'est « côte à côte » sans glisser d'onglets ; la fenêtre du système à part est la logique d'une application de bureau (DEC-275). R5 interdit de chronométrer dans une petite fenêtre partagée |
| D | **Chaque mire ouverte tourne dans son propre programme du moteur**, enfant de l'éditeur : l'hôte `t3dd-test-scenes` en mode regarder (`--show <mire>`, A1.5) pour une mire ; l'exemple `p2-image-d-essai` pour l'image d'essai. L'éditeur le lance, **le pilote en direct par le lien du moteur** (`t3dd_link`) quand l'enfant en ouvre un (l'hôte `t3dd-test-scenes`), et l'arrête à la fermeture du volet ; l'exemple `p2-image-d-essai`, qui fait une image et s'arrête (`gpu.md` §12, « Exemple »), n'est que relancé. **Un enfant s'arrête seul quand son lien avec l'éditeur se ferme**, que l'éditeur ait fermé le volet, se soit arrêté ou ait planté (le système ferme le lien d'un processus mort) : **aucun enfant ne survit à l'éditeur** ; l'exemple, sans lien, finit de lui-même à la fin de son image. L'image d'une mire revient à l'éditeur par la surface partagée entre processus que T-EDI-1 impose déjà au mode Jouer (P3b) ; avant elle, seule l'image d'essai s'affiche, par le fichier PNG qu'écrit l'exemple, décodé hors de la boucle de l'éditeur | **D11** : un plantage ne coûte qu'une mire, jamais l'éditeur (la même règle que `test_scenes.batch.run`, §3.8, et que T-EDI-1 pour le jeu) ; **chaque mire a son propre registre de réglages**, ce qui ouvre la porte à deux valeurs comparées côte à côte (A1.10) ; l'éditeur n'a pas à porter la façade du moteur pour jouer une mire, il n'en est que le client. **DEC-131, D16** : rien ne reste sur la machine après l'éditeur |
| E | **Tout réglage du moteur se change en direct depuis l'éditeur** (la demande confirmée du mainteneur). La règle, en trois parts. **(1) Où la fenêtre écrit** : chaque valeur va dans la source la plus forte que le réglage admet (`reglages.md` §3.4), dans cet ordre : la **séance** (`setting.set`) ; sinon le **fichier de l'utilisateur** (`setting.user.set`) ; sinon le **fichier du projet** (`setting.project.set`) ; écrire un fichier passe par la commande `persist` du registre, sa copie d'avant gardée ; ainsi tout réglage déclaré se change depuis la fenêtre, sauf un réglage de **compilation** (`build`, `reglages.md` §3.10), que seul un nouveau build change, ce que la ligne dit. Les valeurs posées avec le cadre « pour cette scène » de la fenêtre vont à la scène de l'éditeur, pas aux mires (chaque mire a son monde). **(2) Comment la valeur atteint chaque mire** : une valeur de séance part à chaque enfant vivant par `setting.set` (ou `setting.clear`), à chaque changement, même pendant qu'un curseur bouge (une commande du lien, sans relance) ; une valeur écrite dans un fichier atteint l'enfant par `setting.file.reload {path}`, une fois le fichier écrit (fin du geste, `setting.user_save_delay_ms`) ; à l'ouverture d'une mire, l'éditeur passe à l'enfant ses entrées de séance (`--set nom=valeur`, `reglages.md` §3.12), et l'enfant lit lui-même les fichiers de l'utilisateur et du projet. **(3) Quand la mire la prend**, selon la prise d'effet déclarée (`reglages.md` §3.10) : `next_boundary` (« immédiat ») à la prochaine frontière de l'enfant, sans rien de plus ; `reload(module)` par `module.disable` puis `module.enable` sur l'enfant ; `reload(scène)` en rejouant `test_scenes.show` (le monde de la mire refait) ; `reload(hôte)` ou `reload(ressource)`, en relançant l'enfant avec les valeurs du moment. **Un rechargement ne part jamais à chaque valeur** : tant que la valeur bouge (curseur tiré, saisie en cours), l'éditeur attend ; il recharge une fois, avec la dernière valeur, quand elle ne bouge plus (curseur relâché, saisie validée) ou quand le rechargement en cours a fini. L'image d'essai suit de même, par une relance de l'exemple, tout réglage d'un domaine qu'elle déclare (`gpu`), une fois la valeur arrêtée. Un réglage que l'enfant ne connaît pas (son module n'y est pas) lui est refusé par `setting.unknown` : rien ne casse, ce réglage ne le touche pas | la demande : « l'editeur doit pouvoir modifier tous les reglages du moteurs en temps reel » ; un réglage n'a qu'une source de vérité, le registre, et un seul chemin d'écriture, ses commandes (DEC-072) ; aucun réglage neuf ; une relance par pas de curseur serait un défaut de performance (DEC-080) |
| F | **La fenêtre Réglages applique chaque valeur dès qu'elle change, toujours, qu'une mire soit ouverte ou non** : le bouton Appliquer disparaît ; le pied garde **Annuler**, qui rejoue pour chaque ligne changée depuis l'ouverture de la fenêtre la valeur d'avant, dans la même source (ou l'en retire si elle n'y était pas), et la renvoie aux mires selon E ; et **OK**, qui garde et ferme. Le bouton de fin de ligne rend toujours le défaut | **DEC-275** prend l'éditeur étudié pour référence du comportement des fenêtres, le web ne donnant que l'apparence ; l'éditeur étudié écrit chaque valeur de sa fenêtre de réglages dès qu'elle change, sans Appliquer (lu dans son source, `editeur.md` §17.11) ; DEC-277 ; une même fenêtre ne se conduit pas de deux façons. Le pied garde l'apparence du web (DEC-081) moins un bouton : un **écart voulu au web**, à inscrire comme tel |
| G | **Le lien entre une mire et ses réglages : le champ `concerns` du contrat** (A1.5), la liste des **domaines** de réglages des systèmes que la mire juge (le premier mot du nom d'un réglage : `task`, `frame`, `ecs`, `gpu`, `present`, `window`, puis ceux du rendu). Elle reprend, en domaines de réglages, les systèmes de la colonne « Se code contre elle » (§3.5, §3.7) : `ordonnanceur` s'y écrit `task` ; « toute l'image » s'y écrit domaine par domaine. Le bouton « Réglages qu'elle juge » ouvre la fenêtre Réglages à la page qui range le premier de ces domaines (la fenêtre range ses sections par premier mot du nom, `config.rs`) ; Détails donne un lien par domaine, plus le lien vers le domaine `test_scenes`, les réglages de la mire elle-même. Les réglages eux-mêmes viennent du registre, jamais d'une liste | « sans liste écrite à la main » ; un domaine nommé que le registre ne déclare pas est refusé par un essai (A1.12) |
| H | **Ce que montre un volet** : l'image de la mire (quand elle en a une) ou ses **comptes en direct** (une mire de la famille de l'optimisation n'a pas d'image : `idle-core` et `scale-core` montrent les pas joués et endormis, les réveils, les tâches lancées, les lignes reçues, les allocations, en chiffres et en courbe sur la durée du volet) ; ses deux phrases au pied ; une barre : Pause, Reprendre, Un pas (`frame.pause`, `frame.resume`, `frame.step` de l'enfant), Recommencer (`test_scenes.show` rejoué), **Montrer le défaut** (la mire jouée avec un de ses mutants, pour voir la mauvaise image à côté de la bonne ; au-delà de la lettre de la demande, retenu parce que c'est ce qui fait voir à quoi sert la mire), **Juger** (l'enfant joue `test_scenes.run` avec ses réglages du moment ; le verdict et ses chiffres s'affichent dans le volet ; une partie rouge montre aussi ses images fautives dans le volet, jusqu'à leur effacement, §3.10), Réglages qu'elle juge, Détacher, Fermer | les comptes sont lus, jamais jugés, en mode regarder : **R1 tient** (une lecture n'est pas un verdict ; seul Juger rend un verdict, par la commande qui le fait déjà) ; le panneau des mires demandé au §9 garde ainsi le dernier verdict, ses chiffres et ses images fautives |
| I | **Rien ne se défait par l'historique d'édition** : `setting.set` est de classe `control` (`commandes.md` §3.4 : aucun pas ; « une autre commande le défait »). Les voies de retour sont celles qui existent : Annuler de la fenêtre (F), le bouton de fin de ligne (`preview.setting.clear`), `setting.clear` au terminal, et la copie gardée d'un fichier (`backup.restore`) ; Commande-Z dans la fenêtre Réglages ne change pas de sens | une règle écrite (`commandes.md`) passe avant une habitude ; mêler des réglages à l'historique d'un document ferait défaire un changement de scène par un réglage, et l'inverse |
| J | **Combien à la fois** : au plus `test_scenes.batch.max` mires jouées ensemble (réglage existant, défaut 5 ; sa description s'élargit : « mires jouées en même temps, en série comme dans le calibreur ») ; une série et le calibreur se comptent ensemble ; le défaut 5 vaut pour les deux, à remesurer à `mires-L3` avec la mémoire d'un enfant (A1.14) ; au-delà, refus nommé `test_scenes.too_many_shown`, qui dit le réglage à changer | aucun réglage neuf ; c'est le même sens (combien de programmes de mire la machine porte à la fois) |

#### A1.3 Ce que le mainteneur verra, et quand

| Temps | Ce que la personne voit | Où | Ce qu'il attend |
|-------|-------------------------|----|-----------------|
| **0** | le sous-menu `Outils › Débogage` avec toutes les mires du catalogue, **toutes grisées**, chacune avec ce qu'elle attend ; l'onglet Calibreur et ses dispositions ; choisir une mire dans la liste de l'onglet place un **volet vide qui la décrit** (ses deux phrases, sa famille, ce qu'elle mesure, quand elle arrivera), sans lancer de programme : c'est sur ces volets vides que jouent les essais des dispositions ; Détails décrit la mire choisie. **Rien ne joue** : le catalogue n'existe pas encore en code (ce design n'est pas validé) ; l'éditeur le lit dans une table d'exemple tirée des §3.5 et §3.7 (DEC-266 : un onglet peut être placé avec des données d'exemple). La fenêtre Réglages applique aussitôt (F) | l'éditeur | l'accord du mainteneur ; les trois composants demandés (A1.12) ; une place de l'agent de l'éditeur, après ses suites en cours (DEC-266) |
| **1** | **l'image d'essai du moteur**, rendue par le backend de référence, dans un volet ; les ensembles de réglages déjà dans `develop` et absents de la fenêtre y entrent (A1.4) ; changer un réglage `gpu.*` relance l'exemple, une fois la valeur arrêtée, et montre la nouvelle image. **Honnêtement** : cette image est fixe (envoyée, effacée, copiée : `gpu.md` §12 « Exemple ») et peu de réglages en changent le dessin ; ce temps montre surtout que le chemin marche, du menu à l'image du moteur ; **ce n'est pas une mire** | l'éditeur, qui lance `p2-image-d-essai` et lit le PNG qu'il écrit | la fusion de `gpu-L3` (sa R10 écrit l'exemple) ; que l'exemple accepte `--set` et un chemin de sortie (demande à `gpu.md`, §15 ; sinon le volet montre l'image par défaut et dit « ne suit pas encore les réglages ») ; l'éditeur qui reprend `develop` |
| **2** | la même image **rendue par la carte (Metal)**, dans un volet à côté de la référence : deux backends comparés d'un regard | l'éditeur | la fusion de `metal-L1`, qui précède `exemple-L1` (`P2-lots.md`) |
| **3** | **les premières vraies mires** : `idle-core` et `scale-core`, leurs comptes en direct ; elles suivent les réglages `task.*`, `frame.*`, `ecs.*` (changer le nombre de workers, la cadence de la simulation, et voir que le repos reste à zéro) ; Juger rend leur verdict | **au terminal** (`t3dd-test-scenes --show idle-core`, lectures par `test_scenes.readings`) ; **et dans l'éditeur** : temps 3 du lot `calibreur-apercu` (accord du 2026-12-03 : l'éditeur reste) | la validation de ce design ; `mires-L1a`, puis `mires-L3` (qui attend `core-L7b`) ; le premier temps de `commandes-L3` est fusionné (la crate du lien), le second (ce que l'éditeur emploie pour piloter l'enfant) attendu |
| **4** | les mires de la fenêtre : `idle-host`, `cadence-under-load` et `latency`, chacune dans la fenêtre de son programme, en plein écran pour celles qui chronomètrent ; les réglages `present.*` et `window.*` entrent dans la fenêtre Réglages | l'hôte `t3dd-test-scenes` lancé au terminal, ou depuis l'éditeur, qui ne fait que lancer et piloter le programme : temps 4 du lot `calibreur-apercu` (accord du 2026-12-03 : l'éditeur reste) | `exemple-L1`, `mires-L5` ; `presentation-L3` et `mires-L6` ; `bancs-L1` et `mires-L7` |
| **5** | les mires d'image (§3.7) dans des volets, leur image renvoyée par la surface partagée ; les réglages du rendu dans la fenêtre | l'éditeur, avec sa vue 3D sur le rendu du moteur | P3 (le rendu et les lots de mire que ses designs nomment, R7) ; P3b (`editeur.md` : l'éditeur, la surface partagée de T-EDI-1) |

#### A1.4 Les ensembles de réglages qui manquent à la fenêtre Réglages, et quand ils y entrent

**La règle** : la fenêtre inscrit **chaque ensemble que déclare une crate ou un module que l'éditeur lie**,
comme le moteur les inscrit à son démarrage, jamais une liste choisie crate par crate ; un essai le garde
(`the_settings_window_shows_every_set_its_modules_declare`).

La fenêtre de l'éditeur (`engine_settings.rs`, branche `apercu/relecture`, lue à `f3bd71eb`) inscrit
aujourd'hui : le registre lui-même (`setting.*`), l'ordonnanceur (`task.*`), la façade (mémoire, fondations,
build, commandes), le monde (`ecs.*`), le conducteur (ses ensembles `CONDUCTOR_SETS`), le projet et la scène.
Ce qui lui manque :

| Domaine | Déclaré par | Dans `develop` ? | Entre dans la fenêtre |
|---------|-------------|:---:|------------------------|
| `gpu.*` (dix-huit ensembles : appareil, adaptateur, Metal, Vulkan, files, tuiles, maillages, rayons, indirect, chemins, images en vol, tables, tas, envoi, retrait, liaison, mémoire, poignées) | le module `gpu` (`crates/t3dd_gpu/src/module.rs`), par sa déclaration | **oui** (`gpu-L1`, `gpu-L2`) | au temps 1, quand l'éditeur reprend `develop` et inscrit les ensembles que la déclaration du module donne (`ModuleDefinition::declare`, puis `ModuleDeclarations::setting_sets`) ; ceux que `gpu-L3` ajoute (bandes, lectures, bandes gardées), à sa fusion ; page « Rendu », qui n'a aujourd'hui aucun domaine du moteur |
| `input.*` (six ensembles : base, appareils, tactile, horodatage, perte du focus, injection) | le module `input` (`crates/t3dd_input/src/module.rs`) | **oui** (`entrees-L1`) | même voie, au temps 1 ; page « Entrées » ; ceux d'`entrees-L2` et suivants à leurs fusions |
| `link.*` | `t3dd_link` (`src/settings.rs`) | **oui** (premier temps de `commandes-L3`) | au temps 1, quand l'éditeur reprend `develop` et inscrit ses ensembles ; page « MCP » |
| `frame.*` hors du conducteur (publication, historique) | `t3dd_frame` (`PUBLISH_SETS`, `settings/history.rs`) | oui | au temps 1, par la règle ci-dessus |
| `window.*`, `present.*` | `t3dd_platform`, `t3dd_present` | non | à `fenetre-L1`, puis `presentation-L1` et suivants ; dans l'éditeur par la même règle, à leurs fusions (accord du 2026-12-03 : l'éditeur reste) |
| `test_scenes.*` | `t3dd_test_scenes` | non | déclarés par `mires-L1a`, inscrits par `mires-L3` ; dans la fenêtre quand l'éditeur prend le module |
| les domaines du rendu (`render`, `upscale`, `shadow`, …) | les designs de P3 | non | à leurs lots (P3, P3c, P10), dans l'éditeur, par la même règle |

Un réglage absent de la fenêtre se change au terminal, sur l'enfant (`setting.set` par le lien), en attendant.

#### A1.5 Ce que l'amendement ajoute au reste de ce design

Rien de neuf dans les lots déjà écrits, sauf ces lignes, chacune dans les fichiers que son lot possède déjà :

1. **Le contrat (§3.2)** gagne le champ `concerns: &'static [&'static str]`, les domaines de réglages des
   systèmes que la mire juge ; écrit par `mires-L1a` (`src/contract.rs`) ; rendu par `test_scenes.describe`
   et `test_scenes.list` (`mires-L3`).
2. **`test_scenes.show`** (§9) gagne l'argument `mutant?` : la mire jouée avec son défaut volontaire, pour le
   voir ; jamais de verdict (R1) ; `mires-L3`.
3. **La requête `test_scenes.readings`** (`observe`) : les comptes de la mire chargée depuis le début du mode
   regarder (ceux de §3.5 que l'hôte tient déjà), sans seuil ni couleur de verdict ; rien n'est compté de plus
   quand personne ne lit ; `mires-L3`.
4. **L'hôte `t3dd-test-scenes` accepte `--show <mire>`** (et `--mutant <nom>`) : il ouvre la mire en mode
   regarder au démarrage, sans fenêtre (`mires-L3`) ou dans sa fenêtre (`mires-L5`). **Lancé par un éditeur, il
   s'arrête seul quand le lien de celui-ci se ferme** (`mires-L3`). À partir de P3b, il remet son image à
   l'éditeur par la surface partagée de T-EDI-1 (demande à `editeur.md`, ci-dessous).
5. **`test_scenes.batch.max`** : sa description s'élargit (A1.2, J) ; son nom, son défaut et ses bornes ne
   changent pas ; écrit par `mires-L1a` (`src/settings.rs`).

Esquisse (aucun générique entre crates) :

```rust
pub struct TestScene {
    // … the fields of §3.2 …
    pub concerns: &'static [&'static str], // setting domains of the judged systems, e.g. ["task", "frame", "ecs"]
}
pub struct Readings { pub since_show: SimDuration, pub values: Vec<ReadValue> } // read, never judged (R1)
```

#### A1.6 Surface de commande

Toutes les actions du calibreur sont des commandes ; rien n'est accessible par l'interface seule.

| Commande | Arguments | Effet | Où |
|----------|-----------|-------|----|
| `test_scenes.list`, `test_scenes.describe` | (§9) | les lignes du menu et la description de Détails ; `concerns` en plus | moteur, `mires-L3` |
| `test_scenes.show` | (§9) plus `mutant?` | `control` ; la mire en mode regarder dans l'hôte qui la reçoit | moteur, `mires-L3` |
| `test_scenes.readings` | — | `observe` ; les comptes lus | moteur, `mires-L3` |
| `test_scenes.run`, `test_scenes.stop`, `test_scenes.status` | (§9) | Juger, arrêter, l'état | moteur |
| `frame.pause`, `frame.resume`, `frame.step` | (`frame.md`) | Pause, Reprendre, Un pas, envoyés à l'enfant | moteur |
| `module.disable`, `module.enable` | (`core.md`) | le rechargement d'un module dans l'enfant (A1.2 E (3)) | moteur |
| `setting.set`, `setting.clear`, `setting.user.set`, `setting.project.set`, `setting.file.reload` | (`reglages.md` §9) | ce que la fenêtre écrit, et ce que l'éditeur envoie à chaque enfant (A1.2 E) | moteur |
| `preview.calibrator.menu` | — | `observe` ; les lignes du sous-menu et la raison de chaque ligne grisée | éditeur |
| `preview.test_scene.open` | `name`, `backend?` (image d'essai), `mutant?`, `place?` (`pane`, `window`) | `control` ; lance l'enfant (ou, pour une mire grisée, place son volet vide), ouvre le volet ; rend `view` | éditeur |
| `preview.test_scene.close` | `view` ou `all` | `control` ; arrête l'enfant, ferme le volet, retire son fichier d'image | éditeur |
| `preview.test_scene.restart` | `view` | `control` ; relance l'enfant avec les valeurs du moment | éditeur |
| `preview.test_scene.detach`, `.attach` | `view` | `control` ; le volet part dans sa fenêtre du système, ou revient | éditeur |
| `preview.test_scene.settings` | `view`, `own?` | `control` ; ouvre la fenêtre Réglages à la page du premier domaine de `concerns` (avec `own`, à celle de `test_scenes`) | éditeur |
| `preview.calibrator.layout.set` | `layout` (`one`, `two_across`, `two_down`, `three`, `four`) | `control` | éditeur |
| `preview.calibrator.status` | — | `observe` ; les volets, leur mire, leur enfant, **l'adresse de son lien**, son état, ce qu'il attend : un terminal ou un agent rejoint ainsi l'enfant d'un volet et y joue les commandes du moteur | éditeur |
| `preview.setting.set`, `preview.setting.clear` | (éditeur, existantes) | écrivent dans la source que dit A1.2 E (1), aussitôt (F), et envoient aux enfants (E (2)) | éditeur |

`editeur.md` donne aux commandes de l'éditeur leurs noms, sur cette liste ; celles qui portent ici le préfixe
`preview.` sont celles de son code d'aujourd'hui (accord du 2026-12-03). **Terminal, MCP, UTCP** : les
commandes du moteur s'y jouent dès que l'hôte ouvre son lien (`commandes-L3`) et ses serveurs (lots de
`commandes.md`) ; celles de l'éditeur restent aujourd'hui dans son registre, qu'il n'ouvre pas encore au-dehors
(son `README.md`) ; les ouvrir au terminal, à MCP et à UTCP est la règle n°3 pour tout ce qui entre dans le
moteur : quand et par quel lot, `editeur.md` le dit (accord du 2026-12-03).

#### A1.7 Coûts

- **Fermé** : aucun enfant, aucun fil, aucune allocation, aucune image ; le sous-menu est une table fixe.
- **Ouvert** : chaque mire coûte ce qu'elle coûte jouée seule (son programme, son monde, sa carte), plus
  l'éditeur. **Dessiner un volet n'alloue rien.** Les comptes se lisent **hors de la boucle de l'éditeur**, au
  plus une fois par image de l'enfant, par abonnement à un événement de l'enfant (PIL-12) ou par requête, au
  choix d'`editeur.md`, avec son essai d'allocation ; aucune lecture en pause ni au repos. L'image reçue : aux
  temps 1 et 2, un fichier décodé sur un fil à part, une fois par image neuve ; au temps 5, la surface
  partagée, sans copie par le processeur. Un rechargement (A1.2 E (3)) part une fois par geste, jamais par
  valeur. La cadence de l'éditeur baisse pendant que des mires jouent : son compteur le montre, c'est voulu.
- **Mémoire** : bornée par `test_scenes.batch.max` programmes ; chaque mire réserve la sienne (§6).
- **Fichiers** : aux temps 1 et 2, l'image d'essai s'écrit à un chemin fixe par volet, sous un dossier propre
  à l'éditeur, hors du dépôt, remplacé à chaque image et vidé à la fermeture du volet et de l'éditeur ; à partir
  de `mires-L3`, sous `test_scenes.output_dir` (DEC-131).

#### A1.8 Défauts évités

| # | S'applique ? | Réponse | Vérification |
|---|:---:|---------|--------------|
| D1 | oui | l'éditeur ne tient que des numéros de volets et d'enfants, aucun objet partagé avec le monde d'une mire | relecture |
| D2 | oui | chaque mire tourne dans son programme, sur ses workers ; l'éditeur ne l'attend jamais | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D3 | oui | aucune attente de l'éditeur sur un enfant : les lectures, les images et les relances arrivent hors de sa boucle | `the_editor_never_waits_on_a_child` (`calibreur-apercu`, temps 1) |
| D4 | oui | dessiner un volet n'alloue rien ; la lecture des comptes se fait hors de la boucle de l'éditeur, au plus une fois par image de l'enfant (A1.7) ; ouvrir et fermer allouent | `showing_a_test_image_allocates_nothing_per_image` (`calibreur-apercu`, temps 1) ; la lecture des comptes : essai demandé à `editeur.md` (et au temps 3 du lot) |
| D5 | non | sans objet : aucune réflexion à l'exécution dans le calibreur | — |
| D6 | oui | un rechargement d'enfant ne compile rien dans l'éditeur ; dans l'enfant, C-3 reste jugé par Juger (§3.4.5) | §3.4.5 |
| D7 | non | sans objet : le calibreur ne rend rien lui-même | — |
| D8 | oui | aucune ressource de la carte partagée à la main avant la surface de T-EDI-1 | relecture |
| D9 | oui | aucun script : tout est commande | `every_row_of_the_debug_menu_plays_a_command` |
| D10 | oui | changer un réglage ne recompile rien ; la mire se recharge sans relancer l'éditeur | `dragging_a_setting_relaunches_once_with_the_last_value` |
| D11 | oui | un programme par mire : un plantage ne coûte qu'une mire | `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| D12 | oui | les mires gardent leur partie loin de l'origine ; le calibreur n'ajoute aucune coordonnée | §3.4.5 |
| D13 | oui | aucun fichier lu sur la boucle de l'éditeur : l'image d'essai se décode sur un fil à part | `the_editor_never_waits_on_a_child` (l'image décodée pendant une image de l'éditeur plus longue que sa période) |
| D14 | oui | le calibreur ne dépend que des commandes de `test_scenes` et du lien, jamais des crates d'une mire | carte des crates |
| D15 | oui | les mires qui chronomètrent ne se jouent jamais dans un volet (R5) | `a_timed_test_scene_never_opens_in_a_pane` |
| D16 | oui | fermé, rien ne tourne ; une mire en pause ne demande aucune image à l'éditeur ; aucun enfant ne survit à l'éditeur | `the_calibrator_closed_leaves_nothing_running`, `no_child_outlives_the_editor` |

#### A1.9 Techniques et état de l'art

T-EDI-1 (un programme à part, image par surface partagée), T-EDI-3 (toute action est une commande), T-PIL-1
(un registre, trois surfaces), T-REG-1 (un registre de réglages, lu sans coût) : appliquées. Ce qu'on a regardé
le 2026-12-03 :

| Où | Ce qui s'y fait | Ce qu'on en prend |
|----|-----------------|-------------------|
| l'éditeur étudié (son source, lu le 2026-12-03) | un sous-menu « Débogage » dans Outils, groupes débogage et essais ; une fenêtre de réglages sans Appliquer ; un seul jeu de variables de réglage par processus | la place du menu et l'écriture aussitôt (DEC-277, DEC-275) ; on fait mieux sur le dernier point : un programme par mire (A1.10) |
| Unity, « Rendering Debugger » ([docs.unity3d.com](https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/Rendering-Debugger.html)) | une fenêtre (Window › Analysis) de réglages de débogage du rendu, réservée aux builds de développement, qui agit quand une valeur change | une valeur se voit quand elle change ; l'outil n'entre pas dans un jeu livré (DEC-101, R8) |
| Godot, menu « Debug » en tête de barre ([docs.godotengine.org](https://docs.godotengine.org/en/4.0/tutorials/scripting/debug/overview_of_debugging_tools.html)) | des cases de débogage qui valent pour le jeu lancé depuis l'éditeur | regardé, non retenu (A1.11) |
| le guide d'Apple sur la barre de menus ([developer.apple.com](https://developer.apple.com/design/human-interface-guidelines/the-menu-bar)) | un menu propre à l'application se range entre Présentation et Fenêtre ; une ligne qui ne peut pas agir se grise plutôt que de disparaître | la ligne grisée (B) |

#### A1.10 Mieux que l'éditeur étudié, et C-10, C-11

| Ce qui est mieux | Mesure qui le montre |
|------------------|----------------------|
| **Plusieurs mires côte à côte, chacune dans son programme** : un plantage ne coûte qu'une mire ; et, parce que chacune a son registre, deux valeurs d'un même réglage pourront se comparer côte à côte, même un réglage de tout le processus (le nombre de workers, l'appareil), ce que l'éditeur étudié ne peut pas dans un même processus (un seul jeu de variables). Viser une seule mire depuis la fenêtre Réglages n'est pas dans cet amendement : une possibilité pour plus tard | `a_second_test_scene_opens_beside_the_first`, `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` |
| **Chaque geste est une commande** que le terminal, MCP et UTCP jouent aussi ; les menus de l'éditeur étudié n'ont aucun appel par nom depuis l'extérieur (`docs/specs/editeur.md` §16) | parité des surfaces (T-PIL-3) sur les commandes du moteur d'A1.6 |
| **Tout réglage du moteur se voit en marche**, même un réglage lu au démarrage (la mire se recharge, une fois par geste) ; l'éditeur étudié dit seulement qu'il faut redémarrer | `a_setting_changed_with_a_scene_open_reaches_it_once`, `dragging_a_setting_relaunches_once_with_the_last_value` |
| **Le défaut volontaire se montre à côté de la bonne image** | `show_with_a_mutant_shows_the_defect_and_never_judges` |

**C-10 et C-11** : le calibreur ne rend rien et ne change aucun temps d'image du moteur ; il rend visibles, en
direct, l'effet d'un réglage sur la cadence (les comptes, puis la cadence chronométrée en plein écran) et sur
l'image (les mires de §3.7), donc aide à trouver les valeurs qui servent les deux. C-10 et C-11 restent
mesurés aux bancs `cmp-*`.

#### A1.11 Alternatives rejetées

| Alternative | Pourquoi non |
|-------------|--------------|
| un panneau de réglages propre au calibreur, avec la liste des réglages de chaque mire | rejeté par le mainteneur : la fenêtre Réglages existe ; une seconde écriture des mêmes lignes est un doublon (DEC-265) ; une liste à la main vieillit à chaque réglage neuf |
| les mires dans le processus de l'éditeur, chacune sur sa piste | moins de mémoire et pas de surface partagée ; mais un plantage d'une mire ferme l'éditeur (D11), et toutes partagent le même registre : jamais deux valeurs d'un réglage global côte à côte ; et l'éditeur devrait porter la façade du moteur |
| un menu « Débogage » en tête de barre (Godot, Xcode) | s'écarte de la référence de DEC-277 sans raison qui le demande ; la barre garde l'ordre du web |
| garder Appliquer, ou n'appliquer aussitôt que si une mire est ouverte | DEC-275 prend l'éditeur étudié pour référence du comportement des fenêtres, et il écrit aussitôt ; une fenêtre qui se conduit de deux façons surprend ; avec Appliquer, un curseur tiré ne se voit pas dans une mire |
| ne suivre en direct que les réglages qui admettent la séance | contraire à la demande confirmée (« tous les reglages du moteurs en temps reel ») ; la règle de A1.2 E les couvre tous, sauf ceux de compilation |
| relancer le programme de la mire à chaque changement | une relance par pas de curseur (DEC-080) ; le lien porte la valeur en direct, et un rechargement part une fois par geste |
| des pas d'annulation pour les réglages | contraire à la classe `control` (`commandes.md` §3.4) ; Annuler de la fenêtre, le retour par ligne et la copie gardée d'un fichier suffisent |
| écrire des mires propres à l'éditeur (sa vue dessinée par le processeur) pour avoir tout de suite quelque chose qui joue | ce serait faux : la mire jugerait le dessin de l'éditeur, pas le moteur ; la mire de l'éditeur est `editor-cadence` (§3.11) |
| montrer l'image d'essai rendue dans le processus de l'éditeur (lier `t3dd_gpu`) | une seconde façon de jouer une mire, à côté du programme à part de D, sans son isolement (D11) ; l'exemple que `gpu-L3` écrit sait déjà la produire, lancé à part |

#### A1.12 Les lots

**Ordre et place dans le plan.** Rien ne part avant l'accord du mainteneur sur cet amendement. Aucun de ces
travaux ne prend la place d'un lot du chemin de la première fenêtre (DEC-258). Côté éditeur, **un seul lot,
`calibreur-apercu` (le nom que lui donne le plan), en temps successifs**, par l'agent de l'éditeur, sur sa branche,
après ses suites en cours (DEC-266) et dans l'ordre du plan (la base du moteur d'abord, puis les mires dans
l'éditeur : `P2-lots.md`, « L'éditeur ») : il est le seul à posséder ses fichiers. Ses chemins sont ceux de
l'éditeur aujourd'hui (`examples/p2-apercu`) ; si `editeur.md` lui donne une autre place, ils la suivent. Côté
moteur, des lignes de plus dans `mires-L1a` et `mires-L3`, dans leurs fichiers. Le reste est demandé à
`editeur.md`. *(Accord du 2026-12-03.)*

**Composants (DEC-265, DEC-267).** Le calibreur n'emploie que ceux de `widgets/` : bouton, barre d'outils,
onglets, état vide, poignée de partage, liste. Il lui en manque trois, **demandés à l'agent des composants
avant le temps 0** : la **division d'un onglet en un à quatre volets** (les dispositions de A1.2 C), le **volet
qui montre une image reçue**, la **courbe d'un compte sur la durée** (H). `calibrator.rs` ne dessine rien
lui-même (`no_file_outside_the_components_draws_anything_itself`).

| Lot, temps | Contenu | Fichiers | Attend | Essais nommés, et la faute que chacun voit |
|------------|---------|----------|--------|---------------------------------------------|
| `calibreur-apercu`, temps 0 | le sous-menu, l'onglet Calibreur et ses dispositions, les volets vides qui décrivent, Détails d'une mire ; une table d'exemple tirée des §3.5 et §3.7 ; les mots en quinze langues ; la ligne « Débogage » du menu Outils dans la table du web de l'essai de `sysmenu.rs`, marquée écart voulu au web ; la fenêtre Réglages qui applique aussitôt (F) | `examples/p2-apercu/src/{shell.rs,sysmenu.rs,calibrator.rs (neuf),sample_data.rs,labels.rs,command.rs,documents.rs,panels.rs,config.rs}` | l'accord du mainteneur ; les trois composants ; une place (DEC-266) | `the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family` (une mire absente, ou sous une autre famille) ; `a_test_scene_not_yet_playable_is_greyed_and_says_what_it_waits_for` (ligne active, ou sans raison) ; `a_greyed_test_scene_chosen_in_the_list_places_a_pane_that_describes_it` (un programme lancé, ou rien de placé) ; `a_second_test_scene_opens_beside_the_first` (la seconde remplace la première) ; `a_fifth_test_scene_opens_in_a_window_of_its_own` (un cinquième volet, ou un refus) ; `a_timed_test_scene_never_opens_in_a_pane` (`cadence-under-load` mise dans un volet) ; `the_settings_link_of_a_test_scene_opens_the_window_on_its_domains` (page fausse) ; `every_row_of_the_debug_menu_plays_a_command` (une ligne qui agit hors du registre) ; `the_settings_window_applies_each_value_at_once_and_cancel_puts_back_the_values_from_before` (une valeur qui attend, ou Annuler qui ne rend pas tout) ; `the_calibrator_closed_leaves_nothing_running` (un minuteur, un fil ou une image demandée au repos) ; l'essai existant `each_menu_lists_the_rows_of_the_editor_of_the_style` (la ligne « Débogage » absente de sa table, ou non marquée) ; et `no_file_outside_the_components_draws_anything_itself` (DEC-265) |
| `calibreur-apercu`, temps 1 | l'enfant `p2-image-d-essai` lancé, relancé une fois par geste, arrêté ; son PNG décodé hors de la boucle et montré ; les ensembles inscrits par la règle de A1.4 ; l'écriture de chaque réglage dans la source que dit A1.2 E (1), les fichiers par les commandes `persist` du registre | les mêmes, plus `examples/p2-apercu/src/{child.rs (neuf),engine_settings.rs}`, `examples/p2-apercu/Cargo.toml` | le temps 0 ; la fusion de `gpu-L3` ; l'éditeur qui reprend `develop` | `the_test_image_shown_is_the_file_the_example_wrote` (une ligne décalée, une couleur permutée) ; `a_setting_changed_with_a_scene_open_reaches_it_once` (la mire ne le reçoit pas, ou deux fois) ; `dragging_a_setting_relaunches_once_with_the_last_value` (une relance par pas du curseur, ou une valeur d'avant) ; `every_setting_but_a_build_one_is_written_by_the_window` (un réglage qui n'admet ni la séance ni l'utilisateur, laissé sans écriture) ; `cancel_in_the_settings_window_puts_back_what_the_open_scenes_ran_with` (Annuler ne rend qu'à l'éditeur) ; `the_settings_window_shows_every_set_its_modules_declare` (un ensemble de `gpu`, d'`input` ou de `link` oublié) ; `closing_the_test_image_removes_its_file` (fichier laissé) ; `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` (l'éditeur s'arrête, ou le volet reste muet) ; `no_child_outlives_the_editor` (un enfant encore vivant après l'arrêt forcé de l'éditeur) ; `the_editor_never_waits_on_a_child` (une image de l'éditeur plus longue que sa période pendant une relance ou un décodage) ; `showing_a_test_image_allocates_nothing_per_image` (une allocation par image de l'éditeur avec un volet ouvert) |
| `calibreur-apercu`, temps 2 | une ligne par backend que le binaire tient ; la référence et Metal côte à côte | les mêmes | le temps 1 ; `metal-L1` | `the_reference_and_metal_test_images_open_side_by_side` (deux fois le même backend) ; `a_backend_absent_greys_its_row_with_the_reason` (ligne active sans backend) |
| `calibreur-apercu`, temps 3 et 4 (l'éditeur reste : A1.13 tranchée le 2026-12-03) | temps 3 : la liste lue par `test_scenes.list` au lieu de la table d'exemple, les enfants `t3dd-test-scenes --show` pilotés par le lien, les comptes en direct (lecture hors de la boucle), Pause, Un pas, Recommencer, Montrer le défaut, Juger, les envois de réglages de A1.2 E (2) et (3) ; temps 4 : les mires de la fenêtre lancées dans la fenêtre de leur programme | les mêmes | temps 3 : le temps 2, `mires-L3`, le second temps de `commandes-L3` ; temps 4 : `mires-L5`, puis `mires-L6`, `mires-L7` | `the_counts_of_a_scene_follow_a_setting_at_its_next_boundary` (un compte qui ne bouge pas) ; `reading_the_counts_allocates_nothing_in_the_editor_loop` (une allocation, ou une lecture sur la boucle) ; `a_module_setting_reloads_the_module_not_the_program` (une relance du programme pour un `reload(module)`) ; `a_window_test_scene_opens_in_the_window_of_its_program` (dans un volet) |
| ajouts à `mires-L1a` | le champ `concerns` ; la description élargie de `test_scenes.batch.max` | `crates/t3dd_test_scenes/src/{contract.rs,settings.rs}` (déjà à lui) | ce design validé | `every_scene_names_what_it_concerns` (une mire sans domaine) |
| ajouts à `mires-L3` | `mutant?` de `show`, `test_scenes.readings`, `--show` et `--mutant` de l'hôte, l'arrêt quand le lien de l'éditeur se ferme | `crates/t3dd_test_scenes/src/{commands/**,bin/t3dd-test-scenes.rs}`, `tests/module.rs` (déjà à lui) | comme `mires-L3` | `every_concerned_domain_is_one_the_registry_declares` (un domaine que le registre ignore) ; `show_with_a_mutant_shows_the_defect_and_never_judges` (verdict en mode regarder, ou mutant ignoré) ; `readings_cost_nothing_when_nobody_reads` (un compte tenu ou une allocation sans lecteur) ; `a_setting_set_on_a_showing_host_reaches_the_scene_at_its_boundary` (monde construit sur une copie figée) ; `show_from_the_command_line_opens_the_named_scene` (`--show` ignoré) ; `a_shown_scene_stops_when_its_link_closes` (l'hôte qui joue encore après la fermeture du lien de l'éditeur) |
| le calibreur de l'éditeur, temps 5 (les mires d'image dans des volets, par la surface partagée) | demandé à `editeur.md`, ci-dessous | nommés par `editeur.md` | P3b | nommés par `editeur.md` |

#### A1.13 La question qui restait au mainteneur, tranchée le 2026-12-03

Tout le reste est tranché par les règles écrites (DEC-275, DEC-277, DEC-265, DEC-131) et la demande. La seule
question de cet amendement était : **garder l'aperçu de l'éditeur jusqu'au vrai éditeur (P3b), ou le retirer
comme prévu à la première fenêtre (`exemple-L1`, DEC-259) ?** Elle est **tranchée** par la décision du
mainteneur du 2026-12-03 (accord du 2026-12-03, ci-dessous) : l'aperçu n'est plus jetable, il devient l'éditeur
du moteur et reste ; `exemple-L1` ne le retire plus. **Les temps 3 et 4 du lot `calibreur-apercu` existent**,
sans condition. Les deux réponses offertes et leurs coûts, qui supposaient un aperçu retiré ou remplacé en P3b,
sont retirés. Cet amendement n'a plus de question ouverte ; il attend toujours la validation du mainteneur
(capacité neuve).

#### A1.14 Ce qui n'est pas vérifié

- que `p2-image-d-essai` accepte `--set` et un chemin de sortie : l'exemple n'est pas encore écrit (R10 de
  `gpu-L3`) ; demandé à `gpu.md` (§15), à relire à sa fusion ;
- que l'éditeur peut inscrire les ensembles d'un module par sa seule déclaration, sans faire tourner le module ;
- que l'éditeur peut écrire les fichiers de l'utilisateur et du projet par les commandes `persist` du registre
  (sa fenêtre écrit aujourd'hui dans le registre en mémoire, sans fichier, lu dans `engine_settings.rs`) : c'est
  le travail du temps 1 ;
- que la bibliothèque des menus de l'éditeur (`muda`) montre une bulle sur une ligne de la barre de menus du
  système ; sinon la raison se lit dans l'onglet seulement ;
- qu'aucun composant de courbe ou de volets n'existe déjà sous un autre nom dans `widgets/` ;
- le coût en mémoire d'un enfant `t3dd-test-scenes` : à mesurer à `mires-L3`.

### Demandes aux autres designs

Ce design ne modifie aucun autre design. Ce qu'il leur demande, à trancher par un amendement de chacun
(aucune demande ne retire une promesse, DEC-264) :

| Design | Demande |
|--------|---------|
| `ecs.md` | **les statistiques de nœud** (§3.9, tableau des nœuds, ligne « statistiques de nœud (lignes vues, blocs sautés) », en `WorkerLocal<u64>`), aujourd'hui sans commande, sans lot et absentes de `WorldStatus` : (1) les définir, par système et par pas : exécutions, blocs lus, blocs sautés sur leur marque, lignes lues, lignes écrites (marquées) ; (2) les rendre lisibles depuis un essai d'une autre crate (une lecture du monde par système) et par commande (`system.list` ou une commande à part) ; (3) sans coût quand personne ne les lit, aucune allocation ; (4) nommer le lot qui les livre (proposition : `ecs-L8`, qui porte déjà `system.list` et `world.status`). `mires-L1b` en dépend |
| `frame.md` | le compte des lignes publiées vers le rendu par pas, lisible depuis un essai d'une autre crate et dans `frame.status` (seulement si `mires-L1a` trouve que les voies de publication ne se lisent pas) ; confirmer que `lockstep` rend la sortie fonction pure du numéro d'image pour une mire ; que `bench/scene-immobile-cpu` joue le monde d'`idle-core`, en gardant ses cas S1 à S4 |
| `gpu.md` | des comptes de travail par portée et par image (soumissions, groupes, sommets, arguments indirects relus, octets copiés), lisibles comme `gpu.timing.get` ; que `bench/scene-immobile-gpu` joue le monde d'`idle-host`, en gardant ses cas ; le nombre de soumissions par file et le nombre de réveils du fil de veille (`t3dd-gpu-watch-<n>`), lisibles comme `gpu.queue.list`, pour `idle-host` en comptes (`mires-L5`, §13.3) ; nommer le lot qui les livre |
| `presentation.md` | (1) un **crochet d'essai** de marque `test` qui retarde de k images la lecture de la caméra (`test_scenes.mutant.latency_hold_images`), pour le défaut volontaire de `latency` ; (2) la lecture des marqueurs depuis un module du même processus, sans passer par une commande ; (3) que `bench/pacing` joue le monde de `cadence-under-load` sans charge, en gardant ses cas de C-6 ; (4) avec le plan : `presentation-L2` ne fusionne qu'avec `idle-host` vert, et les lots qui touchent le rythme ou la présentation après `presentation-L3` avec `cadence-under-load` verte ; (5) le nombre de réveils du fil de présentation, dans `present.status`, pour `idle-host` en comptes (`mires-L5`, §13.3), et nommer le lot qui le livre. Le plein écran est déjà servi par `window.set` (`mode`) : rien à demander |
| `render-graph.md` (P2, à écrire) | les comptes par passe ; couper et rallumer une passe par commande (l'isolement), sans compiler de pipeline (C-3) |
| `shaders-et-pipelines.md` (P2, à écrire) | un noyau de calcul de durée réglée, de marque `development`, pour la charge GPU de `cadence-under-load` après P3 |
| `renderer.md`, `upscaling.md` (P3, à écrire) | le **mode de référence** (échelle 1, N échantillons, aucune histoire, aucun cache, déterministe) ; chaque passe qui garde une histoire **déclare** ses images d'histoire, ses images pour suivre un mobile et ses images d'oubli ; le recensement d'une image ; nommer `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; la partie loin de l'origine en image (D12) dans le premier lot de mire d'image |
| `eclairage.md` (P3) | le banc de calibration de T-RND-28 prend FLIP dans `t3dd_test_scenes::measure` (un seul endroit) ; nommer `direct-light` et son lot |
| `niveaux-de-rendu.md` (P3) | les niveaux nommés listables par commande ; aucune mire ne se joue en `auto` |
| `interface-de-jeu.md` (P3b) | écrire deux courtes lignes de texte sur l'image d'un hôte de développement qui n'est pas l'éditeur, pour les deux phrases d'une mire en mode regarder |
| `editeur.md` | le panneau des mires (§9, « Dans l'éditeur ») : **le calibreur de l'amendement 1** (validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315)) ; la part éditeur de ses temps 0 à 4 (lot `calibreur-apercu`, ses commandes `preview.*` d'aujourd'hui et ses fichiers), à reprendre sous les noms et à la place que `editeur.md` donne à l'éditeur (accord du 2026-12-03) ; et, pour le temps 5 et la forme définitive : le sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme par mire, son image renvoyée par la surface partagée de T-EDI-1, aucun programme de mire qui survive à l'éditeur, la règle de A1.2 E (tout réglage du moteur changé en direct depuis la fenêtre Réglages, qui écrit aussitôt), la lecture des comptes hors de la boucle de l'éditeur (abonnement ou requête) et son essai d'allocation, d'où viennent les lignes du sous-menu sans programme lancé quand le calibreur est fermé, ses commandes et ses lots ; `editor-cadence` en plein écran et son lot ; que `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` |
| `gpu.md` (amendement 1) | que l'exemple `p2-image-d-essai` accepte `--set nom=valeur` (`reglages.md` §3.12) et le chemin de son fichier de sortie, pour qu'une image d'essai ouverte dans le calibreur suive les réglages de la carte ; à relire à la fusion de `gpu-L3`, qui écrit l'exemple |
| `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c) | nommer leurs mires du §3.7 et leurs lots ; `image-finale.md` : sa mesure de stabilité (O-18) se range dans `measure` |
| `peau-et-yeux.md`, `cheveux-et-tissu.md` (P3d) | nommer les mires des personnages (peau, yeux, cheveux, tissu) et leurs lots, sur ce contrat |
| `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6) | nommer `object-detail` (fabrication des niveaux) et `world-detail` ; compter les cellules voulues non arrivées ; pour la bascule, la recommandation d'une seule règle d'erreur projetée (Q-3 de l'étude), que la mire départage ; EX-13 de l'étude (construction de chaque niveau à partir des objets d'origine, clé par contenu) |
| `particules.md` (P6b), `terrain.md`, `vegetation.md` (P6c) | nommer les mires des particules, de l'eau, du terrain et de la végétation, et leurs lots, sur ce contrat |
| designs de P10 | nommer leurs mires (`texture-detail`, et les mires de P3c qu'ils étendent) |
| `core.md` | une clé du manifeste qui borne la marque d'un module (`development` ou `test` au plus) : `test_scenes`, et les crates de mires des familles, ne doivent jamais pouvoir être `all` |
| `workspace.md` | (1) l'étape nommée `mires` de `tools/check.sh`, jouée par la CI aux portes sur ses backends logiciels, et la commande `dev.*` derrière elle (proposée : `dev.test_scenes.check`) ; dire quel lot écrit la commande dans `xtask` et les lignes de `tools/check.sh` et de `.github/workflows/ci.yml` (proposé : `mires-L3`) ; (2) admettre dans `dev.crate_graph.check` qu'une crate de couche 5 de marque `development` dépende de `bench-runner` ; (3) à peser : les essais par mutation automatique (`cargo-mutants`, §8) comme contrôle de la force des essais du moteur, programme lancé à part |
| le plan (`P1-lots.md`, `P2-lots.md`, `ETAT.md`) | inscrire `mires-L1a`, `mires-L1b`, `mires-L2`, `mires-L3`, `mires-L4` dans `P1-lots.md` (la place de l'optimisation du moteur déjà écrit, DEC-285 (1)), et `mires-L5`, `mires-L6`, `mires-L7` dans `P2-lots.md`, dans l'ordre de DEC-266 et de DEC-285 (1) ; l'ordre de `presentation-L2` après `mires-L5` (ligne de `presentation.md` ci-dessus) |

**L'amendement de vocabulaire** (§13.1), demandé à `gpu.md`, à `presentation.md` et au plan. Lignes lues au
commit `7f9f744f` (d'autres agents modifient en ce moment `gpu.md` et `presentation.md` : les numéros sont à
relire à l'amendement). Remplacer « mire » par « image d'essai » (et « sa mire » par « son image
d'essai ») :

- `gpu.md` : lignes 2856, 5822, 6641, 6723, 6729 et 6730 ; dans les amendements déjà validés (lignes
  7334 et 7344), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit « image
  d'essai » ;
- `presentation.md` : lignes 3606, 3610 (« l'image de la mire » : « l'image d'essai »), 3872, 3875 (« la
  mire en bande panoramique » : « l'image d'essai en bande panoramique »), 4835, 4840 et 4879 ; et, pour
  le blanc de papier, lignes 80 et 2057 : « mire » devient « image de réglage » ; dans l'amendement déjà
  validé (ligne 5615), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit
  « image d'essai » ;
- `docs/plan/P2-lots.md` : lignes 37, 41, 43 (« `exemple-L1` (la fenêtre qui montre l'image d'essai) »)
  et 45 ; la ligne 49 d'alors, compte rendu de l'aperçu, a été retirée du plan le 2026-12-03 (décision du
  mainteneur, accord du 2026-12-03 ci-dessous) : rien n'y reste à remplacer ;
- `docs/plan/ETAT.md` : les entrées neuves suivent le même mot ; les entrées passées et `decisions.md`
  restent telles quelles (ce sont des comptes rendus).

### Accord du 2026-12-03 — l'aperçu devient l'éditeur (décision du mainteneur, questionnaire du 2026-12-03)

> Écrit par l'architecte pour accorder ce design (en brouillon) à une décision du mainteneur ; aucun bloc
> « Validation » n'est touché. La décision, dans ses mots : « on le jete pas on a travailler dessus et il est
> en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et
> place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step »,
> puis « et vire les spec de l'apercu vu qu'on a remplacé l'apercu directement par l'interface editor ». Elle
> est écrite au plan (`P2-lots.md`, « L'éditeur » ; `P3b-premier-editeur.md`, « L'éditeur existe déjà » ;
> `plan-action.md` ; `ETAT.md`, entrée du 2026-12-03).

**Ce qui change.** `examples/p2-apercu` n'est plus un aperçu jetable, jamais fusionné et retiré à `exemple-L1` :
c'est l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus. Ce design en tire :

1. **§0, §1, §2 (`EX-15`), §3.11** : l'éditeur n'a pas de mire écrite ici parce que sa mire est
   `editor-cadence`, demandée à `editeur.md`, et non plus parce qu'il serait retiré ; le rejet de `EX-15`
   « pour l'aperçu provisoire » part (il ne tenait qu'à ce retrait) ; sa chute de cadence en plein écran reste
   un défaut ouvert de l'éditeur ; `editor-cadence` garde sa forme (la vue 3D qui tourne) et sa place (P3b, lot
   nommé par `editeur.md`).
2. **§9, « Dans l'éditeur »** : l'éditeur existe ; « il n'existe pas avant P3b » part ; ses temps 0 à 4 du
   calibreur vivent dans l'éditeur tel qu'il est.
3. **Amendement 1** : A1.13 est **tranchée** (l'éditeur reste ; les temps 3 et 4 existent, sans condition) ; la
   ligne « fin de l'aperçu » d'A1.3 part ; les temps 3 et 4 se jouent dans l'éditeur ; « l'aperçu » se lit
   « l'éditeur » dans A1.1 à A1.14 ; les commandes `preview.*` sont celles du code de l'éditeur aujourd'hui,
   `editeur.md` leur donne leurs noms ; ce que l'éditeur ouvre au terminal, à MCP et à UTCP n'est plus « dit, pas
   promis » : c'est la règle n°3, à tenir par `editeur.md` ; le point non vérifié « l'ordre réel d'`exemple-L1`
   et de `mires-L3` » part (il ne servait que la question tranchée) ; la demande à `editeur.md` reprend la part
   éditeur des temps 0 à 4.
4. **Rien d'autre n'est retiré** (DEC-264) : les mires, leurs lots, leurs essais, le temps 5 et ses
   dépendances (la surface partagée, P3b), les composants demandés et l'attente de la validation du mainteneur
   sur l'amendement 1 restent tels quels.

---

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
