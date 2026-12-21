# P3b — Premier éditeur

| | |
|---|---|
| **But** | Un éditeur utilisable dès que le renderer existe : le socle d'interface du moteur, une vue 3D, l'arbre de scène, l'inspecteur et l'annulation. Tous les chantiers suivants y ajoutent leur panneau. |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` ; à connaître : `pilotage-et-automatisation.md` |
| **Références Trillion3D** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` (charte, composants), `trillion3d-actions-et-mcp.md` (mécanisme d'actions et d'annulation) |
| **Designs à produire** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P3 validé ; s'appuie sur P1 (ECS, réflexion, document de scène, commandes, réglages), P2 (device partagé, fenêtre, entrées), P3 (renderer) |

## L'éditeur existe déjà (2026-12-03)

Décision du mainteneur, questionnaire du 2026-12-03 : « on le jete pas on a travailler dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step », puis « Oui, mets le plan à jour ». L'éditeur n'est plus bâti ici de zéro : celui qui s'écrivait comme aperçu (`examples/p2-apercu`) devient l'éditeur du moteur, reçoit son design `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` d'après ce qui existe, et se fusionne avant ce chantier. P3b y branche la vue 3D sur le rendu du moteur et le fait grandir (arbre de scène, inspecteur, manipulateurs, annulation…). Le rapport entre ses composants et `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` (`t3dd_ui`, encore en brouillon) est à trancher par l'architecte de `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` : partir des composants relus de l'éditeur plutôt que de les refaire.

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | aperçu de matière et import OpenPBR (T-RND-21) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | visualisations des pages, cases et cascades d'ombre (T-RND-29) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | affichage de débogage physique (formes, contacts, îlots, « endormi ») dans la vue 3D, pause et pas à pas (T-PHY-16) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | chantier principal de l'étude : design `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` d'après sa §3, texte à deux chemins, Taffy, Parley, accessibilité d'origine, et les bancs `prep-ui-*` avant la porte (T-UI-1 à T-UI-7, T-UI-9 à T-UI-11 ; DEC-191, DEC-192) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | aperçu d'effets et scène d'essai, outil d'auteur à modules et graphe de valeurs compilé hors image (T-EFX-23 ; DEC-202) |
| `etude-editeur.md` | architecture à deux processus et fenêtres détachables, viewport, manipulateurs écrits par nous et sélection par tampon de visibilité, inspecteur multi-objets, historique avec fusion des gestes, test de parité des commandes, extension Rust de confiance ; brevets des manipulateurs lus avant le design (T-EDI-1 à T-EDI-11 ; DEC-207, DEC-210) |

## Pourquoi ce chantier

Décision du mainteneur (DEC-063). Dans le plan d'origine, l'éditeur arrivait au dixième
chantier : rien d'utilisable comme éditeur n'existait avant, et l'interface de l'éditeur
dépendait d'un socle livré très tard. Ici, l'éditeur naît avec le renderer et grandit
avec le moteur. P8 l'achève et lui donne le mode Play.

Ce que P3b **ne** fait **pas** : le mode Play et son process enfant, le navigateur
d'assets, l'éditeur de graphe de matière, les éditeurs spécialisés. Ils arrivent avec
leur chantier (P4 pour les assets) ou en P8.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | Le système d'interface du moteur, pour les jeux et pour l'éditeur (DEC-040) : modèle d'éléments dans l'ECS, mise en page, texte dans toutes les écritures, saisie de texte et méthodes de saisie, dessin par le moteur en peu de lots, couche gardée en mémoire, entrées, focus, glisser-déposer, menus et fenêtres surgissantes, styles par jetons. Le design découpe ses lots : ceux dont l'éditeur a besoin sont livrés ici, ceux propres aux jeux (interface placée dans le monde, liaison avec le code de jeu, conversion vers le web) en P6b. | `t3dd_ui` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | Le premier éditeur : composants bâtis sur `t3dd_ui`, panneaux ancrables et disposition enregistrée, vue 3D du moteur sans copie, navigation de caméra, sélection, manipulateurs de déplacement, de rotation et d'échelle, arbre de scène, inspecteur tiré de la réflexion, transactions et annulation, ouverture et enregistrement d'une scène, menus et dialogues natifs, redessin à la demande, mode sans fenêtre, et les points d'accroche par lesquels un chantier ultérieur ajoute son panneau. | `t3dd_editor` |

Ordre : `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` d'abord, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` en dépend.

## Avant les designs : compléter la lecture

Les deux specs sont les plus incomplètes du dépôt : la relecture du 2026-11-16 l'a
établi. Leur section 15 porte une liste « à lire d'abord pour P3b ». Première étape du
chantier, par des agents lecteur-spec :

| Spec | À lire avant le design |
|------|------------------------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` | saisie de texte et méthodes de saisie, curseur et presse-papiers, menus et fenêtres surgissantes, glisser-déposer, arbres et tableaux, styles et thèmes, texte bidirectionnel et mise en forme des écritures complexes, accessibilité |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | panneaux ancrables et disposition persistée, arbre de scène, manipulateurs (accrochage, espaces de coordonnées, sélection du manipulateur), navigation de caméra et vues multiples, raccourcis et leurs contextes, points d'accroche des panneaux (l'extensibilité complète se lit pour P8) |

Lancer de l'app de référence est permis pour saisir le fonctionnement d'ensemble d'un outil de l'éditeur
quand le source ne suffit pas (DEC-068, `docs/regles/06-methode-de-lecture-de-l-app-de-reference.md`). Ce qu'on
y voit se décrit en mots propres ; aucun nom de panneau ou d'outil n'en sort.

## L'interface de Trillion3D (DEC-019, DEC-060, DEC-081)

L'interface suit la **charte visuelle** de l'éditeur de Trillion3D : surfaces, accent,
densité, jetons de design, règles de panneau, comportement des composants. L'étude
`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` en donne les valeurs. Toutes sont des
**réglages** (règle n°4) : le style de Trillion3D est le défaut, pas une constante.

**On ne réinvente pas l'interface (DEC-081).** L'éditeur reprend les panneaux, la
disposition et les composants de l'éditeur web de Trillion3D, tels qu'ils sont le jour du
design. `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` part de l'éditeur web lancé et de son source, pas de l'étude seule,
et ne propose un panneau ou une disposition à lui que là où le natif l'exige. Les menus sont ceux du système, sur chaque système (DEC-272) : sous macOS, la barre de menus
du système ; sous Windows, la barre de menus native de la fenêtre ; sous Linux, le menu natif du
bureau. L'en-tête de la fenêtre ne dessine jamais de menu, et ce que la fenêtre du système offre
déjà (plein écran, boutons de fenêtre) ne se redessine pas. Les fenêtres de l'éditeur (les réglages, une boîte de dialogue, une fenêtre flottante, un panneau détaché) sont de vraies fenêtres du système ; le menu du clic droit, les notifications, les boîtes de fichiers et les alertes sont ceux du système ; ce que le système n'a pas mais qui s'ouvre par-dessus le contenu (liste déroulante, sélecteur de couleur) s'ouvre dans une fenêtre du système ; rien n'est jamais dessiné flottant dans la fenêtre principale : l'éditeur est une application native qui utilise le système, pas une page web (DEC-275).

Les **identifiants du code** restent à nous (DEC-018). L'étude signale ce que l'éditeur
web tenait de l'app de référence dans sa disposition et ses libellés ; le mainteneur le renomme dans
Trillion3D (T3D-11). Un libellé qui en viendrait encore le jour du design est signalé à
la porte du design, pas renommé d'office.

### La gestion des panneaux à reprendre

Le châssis de l'éditeur web est la bibliothèque du mainteneur, `@pasquelin/panels`. Son
modèle est celui des fenêtres d'outils de WebStorm, thème « Islands », que le mainteneur a
montré en captures le 2026-11-16. La palette sombre de l'éditeur web en reprend les
valeurs, relevées dans WebStorm 2025.3.6 : fond `#2B2D30`, surface `#191A1C`, texte
`#DFE1E5`, accent `#3574F0`, arrondi de 10, écart de 6. `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` reprend ces
comportements, lus dans la bibliothèque et dans les captures :

| Comportement | Détail |
|--------------|--------|
| Deux bandes d'icônes | à gauche et à droite, toujours visibles : un panneau fermé est à un clic |
| Deux groupes par bande | en haut, les panneaux de la colonne ; en bas, ceux de la zone basse, côté gauche ou côté droit |
| Deux moitiés par colonne | un trait sur la bande sépare les panneaux de la moitié haute de ceux de la moitié basse ; dans une moitié, les panneaux se relaient |
| Zone basse | sur toute la largeur entre les bandes ; fermée, les colonnes reprennent toute la hauteur |
| État d'une icône | accent quand son panneau a le focus, fond relevé quand il est ouvert sans focus, neutre quand il est fermé |
| En-tête d'un panneau | un titre ou des onglets ; au survol, deux actions : options, réduire |
| Menu d'un panneau | afficher sa barre d'outils, mode d'affichage, déplacer vers une zone, redimensionner, retirer de la bande |
| Bouton « … » de la bande | liste les panneaux absents de la bande, avec leur raccourci |
| Glisser une icône | déplace le panneau vers une autre zone ; la disposition est mémorisée |
| Ligne choisie d'une liste | accent adouci quand la liste a le focus, gris sinon |
| Ligne haute sous macOS | boutons de fenêtre à gauche, aucun menu : les menus sont dans la barre du système |

La bibliothèque du mainteneur a en plus une zone haute sur toute la largeur. WebStorm
permet en plus de détacher un panneau en fenêtre flottante : à décider dans le design.

`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` établit aussi la liste des **composants** qu'il bâtit sur `t3dd_ui`, à partir
de l'inventaire de l'étude : boutons, champs de texte et de nombre, sections repliables,
arbres, listes qui ne dessinent que ce qui se voit, onglets, panneaux ancrables, menus,
dialogues, bulles, notifications. Il dit où chacun vit : dans `t3dd_editor`, ou dans
`t3dd_ui` quand un jeu peut s'en servir. L'étude dit, composant par composant, ce qui est
du mainteneur et ce qui ne se reprend pas.

| Trait de la charte | Ce que l'étude relève |
|--------------------|-----------------------|
| Surfaces | un châssis gris moyen portant des panneaux arrondis plus sombres ; un thème clair en miroir |
| Accent | une seule couleur d'accent, calibrée par contraste |
| Densité | texte de 11 à 13 px, lignes de 28 px, peu de bordures, une bulle d'aide par contrôle |
| Règles | tout vient de jetons de design et de douze règles de panneau ; une option grisée dit dans sa bulle quoi activer |
| Formulaires | générés depuis un schéma, jamais écrits à la main |
| Textes | aucun texte en dur ; quinze langues, dont une écrite de droite à gauche |
| Actions | un bouton appelle une commande du registre ; une commande est un pas d'annulation |

## Ce que « le plus performant » impose à l'interface (DEC-025, DEC-030)

| Approche | Coût quand rien ne change | Verdict |
|----------|---------------------------|---------|
| Interface web embarquée | élevé : un moteur de page complet en mémoire | écartée |
| Mode immédiat, tout reconstruit à chaque frame | proportionnel à la taille de l'interface, à chaque frame | écartée |
| **Mode retenu, dessiné par le moteur** | quasi nul : rien n'est recalculé ni redessiné | **direction de départ** (à confirmer par la mesure) |

Les éléments d'interface sont des données de l'ECS ; la mise en page n'est recalculée que
pour ce qui a changé ; le dessin passe par le renderer du moteur, en très peu de lots ;
une interface immobile ne coûte rien. Le design le **prouve par des mesures**.

Un éditeur exige en plus : des milliers d'éléments sans coût au repos, du texte dans les
quinze langues, et une couche d'interface composée avec la vue 3D sans copie ni attente.

## Ce que ce chantier précède

P3b arrive avant les assets (P4), avant l'image complète (P3c) et avant le code de jeu
(P7). Conséquences à écrire dans les designs :

| Ce qui n'existe pas encore | Ce que P3b fait |
|----------------------------|-----------------|
| Le pipeline d'assets | Le socle charge ses polices et ses images sans lui ; le raccord se fait en P4, et le design dit où. L'éditeur édite des scènes de formes simples et de lumières. |
| Les ombres, le ciel, le post-traitement | La vue 3D montre ce que P3 sait rendre. |
| Le code de jeu, le mode Play | L'éditeur édite ; il ne lance pas le jeu. |
| Les panneaux des systèmes suivants | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` définit comment un chantier ajoute un panneau, des lignes d'inspecteur et des outils, sans modifier le cœur de l'éditeur. |

## Défauts visés

| Défaut | Ce que P3b doit montrer |
|--------|-------------------------|
| D16 | Interface immobile, éditeur au repos : aucun rendu, coût CPU quasi nul. Une seule vue 3D animée ne fait pas repeindre l'interface. |
| D7 | L'interface tient en quelques lots ; aucun draw call par élément. |
| D4 | Zéro allocation par élément d'interface dans une frame. |
| D5 | L'inspecteur vient de la réflexion à la compilation ; aucune édition par texte intermédiaire. |
| D1 | Les transactions n'enregistrent pas l'état complet des objets et ne dépendent d'aucun ramasse-miettes. |
| D2 | La mise en page et la préparation du dessin tournent sur les workers, pas sur un thread unique. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-GPU-4 (un seul device pour la scène et l'interface), T-PIL-1, T-PIL-2, T-PIL-3, T-REG-1 | — |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-5 interface immobile | `bench/interface-au-repos` | une interface affichée, rien ne change |
| Coût d'un changement local d'interface | `bench/interface-charge` | un texte change parmi N éléments |
| C-5 éditeur immobile | `bench/editeur-au-repos` | CPU et GPU, scène ouverte, rien ne bouge |
| Coût de l'éditeur sur la vue 3D (DEC-039) | `bench/editeur-vue-3d` | la même scène animée, seule puis dans la vue de l'éditeur ; l'écart de temps de frame est publié et doit rester dans le bruit de mesure |
| C-8 couverture de commande | test de parité étendu | chaque bouton, menu et raccourci relié à une commande |
| C-9 couverture des réglages | test dédié | les formulaires de l'éditeur sont tirés du schéma des réglages ; chaque valeur d'aspect est un réglage |
| C-1, C-2, C-3, C-6 | — | toujours mesurés |

Exemple : `examples/p3b-editeur` — ouvrir une scène, créer et déplacer des entités,
modifier une propriété, annuler, enregistrer ; le tout par commandes, avec et sans
fenêtre.

## Surface de commande minimale

- interface : lire l'arbre d'éléments, modifier un élément, simuler une entrée sur un
  élément, capturer l'image de l'interface seule ;
- scènes : ouvrir, enregistrer, créer, fermer ;
- entités : créer, supprimer, dupliquer, sélectionner, parenter, renommer ;
- propriétés : lire et écrire toute propriété exposée ;
- transactions : ouvrir, valider, annuler, rétablir, lire l'historique ;
- vues : créer, fermer, placer la caméra, capturer l'image ;
- disposition : lire et appliquer une disposition de panneaux ;
- session : exporter la session comme script de commandes rejouable (PIL-8).

Le test de parité échoue si un bouton, un menu ou un raccourci n'est relié à aucune
commande.

## Points d'attention tirés des specs

**Interface** (`docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`)

- En jeu, l'interface de l'app de référence refait tout à chaque frame, même écran immobile. Le
  mécanisme qui l'éviterait est désactivé par défaut, et même actif il renvoie tous les
  sommets.
- Toute l'interface tourne sur le thread de jeu ; les propriétés liées sont des fonctions
  appelées par leur nom à chaque frame ; des allocations ont lieu à chaque frame.

**Éditeur** (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`)

- Une seule vue en temps réel fait repeindre toute l'interface à chaque frame.
- L'édition de propriétés passe par du texte, y compris pour la propagation aux instances.
- Les transactions copient l'état complet des objets ; beaucoup d'opérations vident
  l'historique d'annulation sans prévenir.
- Plusieurs centaines de commandes de l'éditeur de niveau n'existent que comme rappels
  d'interface, sans nom ni arguments appelables de l'extérieur.
- Bien fait chez l'app de référence, donc barre à dépasser : le rejet automatique des transactions
  sans effet ; un historique d'annulation unique et cohérent.

## Demandé par le design de la fenêtre (`presentation.md` §13.6, DEC-251)

À `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` : le presse-papiers ; l'allumage de la saisie de texte par champ ; la lecture des faits `platform.a11y.*` et de la zone sûre ; **l'écran de calibration du blanc de papier** (DEC-158, T-LAT-12), qui écrit `present.hdr.paper_white_nits` ; le menu de remappage (sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait`) ; **trois lots écrits dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` et sans lot en P2** : le stylet, la saisie de texte sous iOS et Android, l'accessibilité sous Linux et Android (table des chemins, `presentation.md` §13.1).

## Déroulé

1. Compléter la lecture des deux specs (tableau ci-dessus), puis les relire ; remettre à
   jour l'étude `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` (T3D-11).
2. Rédiger `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, relecture de conformité, **STOP-design**.
3. Rédiger `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, relecture de conformité, **STOP-design**.
4. Après validation : implémenter par lots, mesurer.
5. `docs/specs/000-suivi/RAPPORT-P3b.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] L'interface immobile et l'éditeur au repos sont mesurés.
- [ ] La vue 3D dans l'éditeur ne coûte pas plus que la même scène seule, mesure à l'appui.
- [ ] Le test de parité couvre toute l'interface.
- [ ] Une scène s'ouvre, se modifie, s'annule et s'enregistre, avec et sans fenêtre.
- [ ] Le rapport dit comment un chantier suivant ajoute son panneau ; il est déposé.
