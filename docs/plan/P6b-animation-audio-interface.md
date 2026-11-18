# P6b — Animation, audio, interface des jeux

| | |
|---|---|
| **But** | Des personnages animés, du son et une interface de jeu, pour que le premier vrai jeu d'exemple (P7) ait les trois. |
| **Specs d'entrée** | `animation.md`, `audio.md` ; pour les lots d'interface : `interface-en-jeu.md` |
| **Références Trillion3D** | `trillion3d-interface.md` (§8, interface en jeu), `trillion3d-export-web.md` (son, séquenceur, ce que le web accepte) |
| **Designs à produire** | `animation.md`, `audio.md` ; `interface-de-jeu.md` est validé depuis P3b : ce chantier en livre les lots propres aux jeux |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P6 validé ; s'appuie sur P1 (ECS, tâches, réglages), P3 (rendu), P3b (socle d'interface, éditeur), P4 (assets), P5 (physique, pour le ragdoll) |

## Pourquoi ce chantier

Le brief ne donnait aucun chantier à ces trois sujets, alors qu'il en citait deux
(skinning en compute, thread audio à faible latence). Le mainteneur l'a placé ici
(DEC-022) : entre le monde (P6) et le code de jeu (P7).

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `animation.md` | Squelettes, clips et leur compression, évaluation de pose en parallèle, mélange, machines d'état décrites en données, événements d'animation, cinématique inverse, reciblage entre squelettes, animation procédurale, ragdoll couplé à la physique, inerte et actif (DEC-133), avec pour défauts les réglages du ragdoll de Trillion3D au moment du chantier et un banc qui rejoue les mêmes scènes dans les deux moteurs (DEC-134), visages, skinning calculé sur GPU, vecteurs de mouvement. Le squelette et les poids de peau automatiques partent d'un algorithme ; un modèle de P8c ne le remplace qu'à la mesure (DEC-135) | `t3dd_animation` |
| `audio.md` | Lecture de sons et de musiques, mixage par bus, spatialisation 3D, streaming des fichiers longs, thread dédié à faible latence, contrat entre le jeu et l'audio | `t3dd_audio` |
| `interface-de-jeu.md` (validé en P3b) | Les lots propres aux jeux, que P3b a laissés : menus et HUD d'un jeu, liaison avec le code de jeu, interface placée dans le monde, modèle convertible vers le web à l'export. Si ces lots demandent de modifier le design, c'est par amendement validé. | `t3dd_ui` |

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
`audio.md` instruit donc les deux voies, sur les versions du moment, et le mainteneur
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
| D16 | Personnage hors champ ou immobile, silence, interface immobile : coût quasi nul dans les trois cas. |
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
| Coût par personnage animé | `bench/animation-foule` | CPU et GPU, en fonction du nombre de personnages ; chiffre publié |
| Retard événement → son | `bench/audio-latence` | de la commande de jeu à l'échantillon remis au périphérique ; chiffre publié |
| C-5 interface immobile | `bench/interface-au-repos` | banc de P3b, remesuré avec une interface de jeu |
| Coût d'un changement local d'interface | `bench/interface-charge` | banc de P3b, remesuré avec des valeurs liées au jeu |
| C-1, C-2, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p6b-personnage` — un personnage animé qui marche, des sons
spatialisés, un menu et un HUD, le tout piloté par commandes.

## Surface de commande minimale

- animation : lister les squelettes et les clips, jouer un clip, lire l'état d'une
  machine d'état, forcer une transition, lire la pose d'un os ;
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

**Audio** (`audio.md`)

- Sur macOS, Unreal fige en dur la taille du bloc de rendu et ignore le réglage du
  projet ; le retard minimal est de plusieurs blocs. C'est exactement ce que la règle n°4
  interdit et ce que T-LAT-7 doit corriger.
- Le rendu audio d'Unreal lance ses tâches sur le pool partagé du jeu et les attend ; un
  décodage en retard fait manquer le bloc à toutes les voix.
- Le « thread audio » d'Unreal est actif par défaut dans un jeu et coupé dans l'éditeur :
  la configuration livrée l'active, le code seul le laisse coupé (`specs/audio.md`). Ce
  n'est pas un thread dédié mais une chaîne de tâches sur le pool partagé : la comparaison
  se fait contre cet Unreal-là.
- Au repos, le rendu audio se réveille des dizaines de fois par seconde.
- La spec pose la question de rendre dans le rappel du périphérique plutôt que dans un
  thread séparé : au design de trancher, mesure à l'appui.

**Animation** (`animation.md`)

- Le thread de jeu reste le goulot : chaque personnage y garde une part de son travail
  (finalisation, bornes, points d'attache, déplacement issu de l'animation).
- Les poses sont copiées plusieurs fois, et les matrices d'os sont recalculées puis
  renvoyées au GPU à chaque frame, sans détecter qu'une pose n'a pas changé.
- Les économies existent mais sont mal réglées par défaut : la réduction de fréquence
  est désactivée, un personnage invisible est quand même évalué.
- Unreal 5.8 sait animer sur GPU, mais seulement pour la lecture de séquences et les
  mélanges simples : machines d'état, cinématique inverse, physique et gameplay exigent
  une pose sur CPU. C'est la tension centrale avec T-RND-12, et le design doit dire où
  passe la frontière sans jamais attendre une lecture GPU.
- Plusieurs chemins de skinning coexistent, et l'animation de foule est séparée de
  celle des personnages principaux.

**Interface des jeux** (`interface-en-jeu.md`, déjà traitée par le socle de P3b)

- En jeu, l'interface d'Unreal refait tout à chaque frame, même écran immobile : calcul
  des tailles, dessin, test de pointeur, sommets, envoi au GPU. Le mécanisme qui
  l'éviterait est désactivé par défaut, et même actif il renvoie tous les sommets.
- Toute l'interface tourne sur le thread de jeu.
- Les propriétés liées sont des fonctions du jeu appelées par leur nom à chaque frame.
- Des allocations ont lieu à chaque frame : chaînes de texte, tableaux de sommets.
- Une interface placée dans le monde se redessine à chaque frame par défaut.

Ces constats donnent la barre : une interface immobile ne doit rien coûter, et un
changement local ne doit recalculer que lui.

## Hors périmètre

Particules, navigation et IA, séquenceur, terrain, végétation : toujours sans chantier
(question O-3). Trillion3D est étudié d'abord (DEC-051) ; **le mainteneur décide de leur
place en arrivant à ce chantier**, études en main.

## Déroulé

1. Relire les specs et les références ; lever les `[à vérifier]` décisifs. La spec
   `animation.md` n'a lu qu'en surface la cinématique inverse, le reciblage et les
   visages, que DEC-024 demande : sa section 15 dit quoi compléter.
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/rapports/RAPPORT-P6b.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ` ; l'audio est tranché (O-17).
- [ ] Les lots de jeu de l'interface sont livrés.
- [ ] Les quatre bancs publient leurs chiffres ; l'interface immobile est remesurée.
- [ ] L'exemple tourne et se pilote par commandes.
- [ ] Le rapport est déposé.
