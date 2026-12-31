# P6b — Animation, audio, interface des jeux

| | |
|---|---|
| **But** | Des personnages animés, des particules, du son et une interface de jeu, pour que le premier vrai jeu d'exemple (P7) ait le tout. |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` — **à écrire** au début du chantier (DEC-139) ; pour les lots d'interface : `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` |
| **Références Trillion3D** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/005-trillion3d-particules.md` (entrée du design `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`), l'interface de Trillion3D (§8, interface en jeu), l'export web de Trillion3D (son, séquenceur, ce que le web accepte) |
| **Designs à produire** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` est validé depuis P3b : ce chantier en livre les lots propres aux jeux |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P6c validé ; s'appuie sur P1 (ECS, tâches, réglages), P3 (rendu), P3b (socle d'interface, éditeur), P4 (assets), P5 (physique, pour le ragdoll, les collisions et les forces des particules), P6 (monde), P6c (terrain, vent et végétation) |

## Exigences d'entrée obligatoires (DEC-150)

Ces exigences sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| Matières et éclairage | simulation des cheveux et animation de l'œil (T-RND-23, T-RND-24) |
| Ombres | ombres des PNJ nombreux et des cheveux (T-RND-38) |
| Pnj et navigation | interface d'intentions IA vers animation, continuum héros-foule, sauts à cible, graphe de zones partagé avec l'audio (T-IA-7) |
| Chargement des assets | décodeur audio sous licence admise, sans exception à DEC-061 (T-NON-9) |
| Animation | chantier principal : `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` à trois étages (autorité, héros, foule), codec de clips, évaluation par lots, motion matching, cinématique inverse, visages, déformation, skinning GPU, classes A et B ; bases de mouvement libres seulement ; brevets de l'animation relus avant le design (T-ANI-1 à T-ANI-16, T-NON-16 à T-NON-18 ; DEC-178 à DEC-180) |
| Physique | ragdoll actif, tissu, cheveux, débris et fluides d'effet sur GPU (T-PHY-9, T-PHY-15) |
| Audio | chantier principal : `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` complet (mélangeur sur `cpal`, rappel et fond, commandes datées, Opus, spatial hybride, propagation, voix et niveaux de détail, mixage en données), bancs B-AUD, dossier d'`unsafe` de la priorité temps réel (T-AUD-1 à T-AUD-18, T-NON-22 à T-NON-24 ; DEC-185 à DEC-187) |
| Interface de jeu | lots propres aux jeux : panneaux du monde à trois modes, liaison HUD par abonnements, lecteur d'écran intégré console, sous-titres, contrôles XAG (T-UI-7, T-UI-8, T-UI-11 ; DEC-192) |
| Effets visuels | chantier principal pour les effets : la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` (DEC-139) et son design couvrent les points suivants (moteur de particules GPU et processeur, événements, contrat de collision, éclairage par la grille partagée, fumée en grille 3D creuse allouée par le GPU, décalques UV sur personnages, rubans, météo, outil d'auteur, budget en ms, brevets évités jusqu'à l'avis du conseil) et les bancs `prep-particules-*`, `prep-fumee-grille`, `prep-decalques` avant le design (T-EFX-1 à T-EFX-29 ; DEC-199 à DEC-202) |
| Code de jeu | intentions et cartes d'entrées, accessibilité des entrées (plancher XAG 107), événements de présentation à clé stable, aucune dépendance de dialogue à un langage embarqué (T-JEU-11, T-JEU-12, T-JEU-23 ; DEC-205, DEC-206) |
| Export web | chemin 2 : audio sur AudioWorklet de 128, tampon circulaire, manette par interrogation avant la simulation, vibration détectée ; chemin 1 : demandes à Trillion3D, arbre d'interface converti en éléments de page (T-WEB-17, T-UI-12 ; DEC-215) |

## Pourquoi ce chantier

DEC-139 y ajoute les particules (troisième design, `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`), que DEC-051 laissait sans chantier. Le chantier P6c (terrain et végétation) passe avant lui.

Le brief ne donnait aucun chantier à ces trois sujets, alors qu'il en citait deux
(skinning en compute, thread audio à faible latence). Le mainteneur l'a placé ici
(DEC-022) : entre le monde (P6) et le code de jeu (P7).

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` | Squelettes, clips et leur compression, évaluation de pose en parallèle, mélange, machines d'état décrites en données, événements d'animation, cinématique inverse, reciblage entre squelettes, animation procédurale, ragdoll couplé à la physique, inerte et actif (DEC-133), avec pour défauts les réglages du ragdoll de Trillion3D au moment du chantier et un banc qui rejoue les mêmes scènes dans Trillion3D et dans ce moteur (DEC-134), visages, skinning calculé sur GPU, vecteurs de mouvement, niveaux de détail des personnages animés (DEC-138 : ce que la géométrie virtualisée de P10 ne prend pas ; maillages simplifiés au cook de P4, réduction du nombre d'os et de la fréquence d'évaluation avec la distance, sans saut visible). Le squelette et les poids de peau automatiques partent d'un algorithme ; un modèle de P8c ne le remplace qu'à la mesure (DEC-135) | `t3dd_animation` |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` (DEC-139) | Émetteurs et simulation des particules sur GPU, rendu en peu de lots (billboards, maillages, rubans), tri et transparence raccordés à `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (P3c), collisions et forces (physique de P5, vent de P6c), éclairage par la lumière de P3c, événements vers le son et le jeu, budgets par niveau de rendu ; ce que le web accepte à l'export. Entrée : le relevé `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/005-trillion3d-particules.md` ; la spec d'entrée `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` est à écrire au début du chantier | `t3dd_particles` |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` | Lecture de sons et de musiques, mixage par bus, spatialisation 3D, streaming des fichiers longs, thread dédié à faible latence, contrat entre le jeu et l'audio | `t3dd_audio` |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (validé en P3b) | Les lots propres aux jeux, que P3b a laissés : menus et HUD d'un jeu, liaison avec le code de jeu, interface placée dans le monde, modèle convertible vers le web à l'export. Si ces lots demandent de modifier le design, c'est par amendement validé. | `t3dd_ui` |

## Périmètres fixés par le mainteneur

| Sujet | Périmètre | Décision |
|-------|-----------|----------|
| Audio | **Essentiel** : lecture, mixage par bus, son spatialisé en 3D, streaming, thread dédié à faible latence, en Rust (avec kira selon DEC-023 : ce choix est remis en jeu par DEC-064, voir plus bas). Pas d'acoustique calculée depuis la géométrie, pas de moteur audio propriétaire. | DEC-023 |
| Animation | **Complet et avancé** : squelettes, skinning GPU, mélange, machines d'état en données, événements, cinématique inverse, reciblage, animation procédurale, ragdoll inerte et actif (équilibre, réflexes, se relever, viser, s'accrocher, réaction aux chocs et aux balles), visages. | DEC-024, DEC-133, DEC-134 |
| Interface en jeu | **Le plus performant et le moins gourmand sur un ordinateur.** Le web ne contraint pas ce choix : la conversion se fait à l'export. | DEC-025 |

### Audio : kira ou mixage maison (DEC-064, question O-17)

Le brief et DEC-023 imposaient kira. Le mainteneur refuse les licences MPL-2.0
(DEC-061), et kira dépend obligatoirement de `triple_buffer`, sous MPL-2.0 ; ses
décodeurs par défaut et l'option temps réel de sa couche de sortie en tirent aussi.
`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` instruit donc les deux voies, sur les versions du moment, et le mainteneur
tranche à la porte du design :

| Voie | Ce qu'elle demande | Ce qu'elle coûte |
|------|--------------------|------------------|
| Une exception nommée pour `triple_buffer` | une décision du mainteneur, inscrite dans `deny.toml` ; les décodeurs de kira restent coupés et sont remplacés par des décodeurs sous licence admise | une licence MPL-2.0 dans le moteur, limitée à une petite crate |
| Un mixage écrit sur `cpal` | lecture, bus, spatialisation, streaming et thread à faible latence écrits par nous | plus de travail ; aucune dépendance refusée ; le thread et les buffers sont les nôtres, ce que T-LAT-7 demande de toute façon |

Dans les deux cas le design vérifie les licences de toute la chaîne, décodeurs compris.
Si les dépendances de kira ont changé d'ici là, la question se repose.

### Interface des jeux : ce que « le plus performant » impose

Le socle a été conçu et mesuré en P3b (DEC-063) ; le raisonnement qui suit y a été
tranché. Il est gardé ici pour mémoire : les lots de jeu tiennent les mêmes garanties.

Le critère du mainteneur écarte deux familles de solutions.

| Approche | Coût quand rien ne change | Verdict |
|----------|---------------------------|---------|
| Interface web embarquée (un navigateur dans le jeu) | élevé : un moteur de page complet en mémoire | écartée |
| Mode immédiat (toute l'interface reconstruite à chaque frame) | proportionnel à la taille de l'interface, à chaque frame | écartée pour le jeu |
| **Mode retenu, dessiné par le moteur** | quasi nul : rien n'est recalculé ni redessiné | **direction de départ** (DEC-030, à confirmer) |

La direction de départ : les éléments d'interface sont des données de l'ECS ; la mise en
page n'est recalculée que pour ce qui a changé ; le dessin passe par le renderer du
moteur, en très peu de lots ; une interface immobile ne coûte rien. Le design doit le
**prouver par des mesures**, pas le supposer, et dire ce qu'il gagne face aux deux autres
approches.

**Ce système sert aussi l'éditeur (DEC-040).** Le premier éditeur est bâti dessus depuis
P3b : le socle porte déjà le texte dans les quinze langues, des milliers d'éléments sans
coût au repos, et une couche d'interface composée avec la vue 3D sans copie.

Le modèle d'éléments de Trillion3D (treize types, mise en page par un solveur pur,
liaisons avec le jeu) est une notion à lire, et la cible de la conversion à l'export. Les
noms des éléments sont à nous (DEC-060) : l'export tient la correspondance. Il n'impose
ni vocabulaire ni implémentation.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : l'aperçu et l'édition des machines d'état d'animation, le mixage par bus et l'écoute dans la vue 3D, l'édition d'une interface de jeu. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P6b doit montrer |
|--------|-------------------------|
| D2 | L'évaluation des poses tourne en parallèle sur les workers ; la logique de voix ne tourne pas dans la frame de jeu. |
| D4 | Zéro allocation par personnage, par voix et par élément d'interface dans une frame. |
| D7 | Le skinning est calculé sur GPU ; aucun draw call par personnage ; l'interface tient en quelques lots. |
| D15 | Le son suit l'événement de jeu avec un retard mesuré et court ; le rendu audio n'attend jamais le jeu. |
| D16 | Personnage hors champ ou immobile, émetteur éteint ou invisible, silence, interface immobile : coût quasi nul dans les cas. |
| D13 | Le décodage et le streaming audio ne bloquent ni le jeu ni le rendu audio. |
| D9 | Les enchaînements d'animations et les interfaces se décrivent en données et en Rust, sans langage interprété. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-RND-12 (animation et skinning en compute sur GPU), T-LAT-7 (thread audio dédié, buffers courts), T-CPU-2 (SIMD sur l'animation) | — |

Le brief classe T-RND-12 et T-LAT-7 en SHOULD. Ils deviennent le cœur de ce chantier.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Coût par personnage animé | `bench/animation-foule` | CPU et GPU, en fonction du nombre de personnages ; chiffre publié ; avec et sans niveaux de détail |
| Coût par particule | `bench/particules` | temps GPU et CPU en fonction du nombre de particules et d'émetteurs, simulation et rendu séparés ; émetteur immobile ou invisible à coût nul ; chiffre publié, par niveau de rendu |
| Retard événement → son | `bench/audio-latence` | de la commande de jeu à l'échantillon remis au périphérique ; chiffre publié |
| C-5 interface immobile | `bench/interface-au-repos` | banc de P3b, remesuré avec une interface de jeu |
| Coût d'un changement local d'interface | `bench/interface-charge` | banc de P3b, remesuré avec des valeurs liées au jeu |
| C-1, C-2, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p6b-personnage` — un personnage animé qui marche, des particules, des sons
spatialisés, un menu et un HUD, le tout piloté par commandes.

## Surface de commande minimale

- animation : lister les squelettes et les clips, jouer un clip, lire l'état d'une
  machine d'état, forcer une transition, lire la pose d'un os ;
- particules : lister les émetteurs, les lancer, les arrêter, lire le nombre de particules vivantes et le coût, régler un émetteur ;
- audio : jouer et arrêter un son, lire les voix actives, régler un bus, lire le retard
  mesuré, lister les périphériques ;
- interface : lire l'arbre d'éléments, modifier un élément, simuler une entrée sur un
  élément, capturer l'image de l'interface seule ;
- événements : fin de clip, événement d'animation, voix volée, élément activé.

## Réglages attendus

Chaque design liste les siens (règle n°4). Au minimum : taille du bloc audio, nombre de
voix, distances d'atténuation ; fréquence de mise à jour des personnages lointains,
nombre d'influences par sommet ; échelle de l'interface, délais et durées d'animation
d'interface.

## Points d'attention tirés des specs

**Audio** (`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md`)

- Aucune plateforme ne fige la taille du bloc de rendu : le réglage du projet s'applique (règle n°4, T-LAT-7).
- Le rendu audio n'attend aucune tâche du jeu : un décodage en retard ne fait taire que sa voix.
- Au repos, le rendu audio ne se réveille pas pour rien.
- La spec pose la question de rendre dans le rappel du périphérique plutôt que dans un
  thread séparé : au design de trancher, mesure à l'appui.

**Animation** (`docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md`)

- Le fil de jeu ne garde pas de travail par personnage.
- Une pose inchangée n'est ni recopiée ni renvoyée à la carte.
- Les économies sont actives par défaut : réduction de fréquence, personnage invisible non évalué.
- La carte graphique anime aussi les personnages complexes. Le design dit où passe la frontière avec le
  processeur, sans jamais attendre une lecture de la carte (T-RND-12).
- Un seul chemin de peau ; la foule et les personnages principaux le partagent.

**Interface des jeux** (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, déjà traitée par le socle de P3b)

- Un écran immobile ne refait rien : ni tailles, ni dessin, ni test de pointeur, ni sommets, ni envoi à la carte.
- L'interface ne tourne pas sur le seul fil de jeu.
- Une liaison est un abonnement, pas une fonction du jeu lue à chaque image.
- Aucune allocation à chaque image.
- Une interface placée dans le monde ne se redessine que si elle change.

Ces points donnent la règle : une interface immobile ne coûte rien, et un
changement local ne doit recalculer que lui.

## Hors périmètre

Navigation et IA : chantier P6d, juste après celui-ci (question O-3, tranchée par DEC-170) ; séquenceur : toujours sans chantier. Les particules sont
ici (DEC-139), le terrain et la végétation en P6c. **Le mainteneur décide de la place du
séquenceur en arrivant à ce chantier**.

## Déroulé

1. Écrire la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` (selon le gabarit) ; relire les specs et les références ; lever les `[à vérifier]` décisifs. La spec
   `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` n'a lu qu'en surface la cinématique inverse, le reciblage et les
   visages, que DEC-024 demande : sa section 15 dit quoi compléter.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. Le rapport du chantier P6b (à écrire), puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ` ; l'audio est tranché (O-17).
- [ ] Les lots de jeu de l'interface sont livrés.
- [ ] Les cinq bancs publient leurs chiffres ; l'interface immobile est remesurée.
- [ ] L'exemple tourne et se pilote par commandes.
- [ ] Le rapport est déposé.
