# P8 — Éditeur

| | |
|---|---|
| **But** | Un éditeur 100 % Rust, dans le style de Trillion3D, qui ne redessine que ce qui change, dont le mode Play tourne dans un process enfant, et dont chaque action est une commande. |
| **Specs d'entrée** | `editeur.md`, `pilotage-et-automatisation.md` |
| **Références Trillion3D** | `trillion3d-interface.md` (37 exigences, 27 questions), `trillion3d-actions-et-mcp.md` |
| **Designs à produire** | `editeur.md`, `mode-play.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P7 validé ; s'appuie sur P1 (commandes, réglages, réflexion), P2 (device partagé), P4 (assets), P6b (interface) |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `editeur.md` | Interface bâtie sur `t3dd_ui` dans le style de Trillion3D, composants de l'éditeur, panneaux ancrables, vues 3D du moteur sans copie, redessin à la demande, édition de propriétés depuis la réflexion, transactions et annulation, sélection et outils, menus et dialogues natifs, mode sans fenêtre | `t3dd_editor` |
| `mode-play.md` | Process de jeu enfant, protocole éditeur ↔ jeu, synchronisation de l'état, affichage de l'image du jeu dans l'éditeur, reprise après crash du jeu | `t3dd_editor_protocol`, `t3dd_player` |

## Contraintes

- L'interface est bâtie sur le système d'interface du moteur, `t3dd_ui` (DEC-040) ; le
  brief imposait egui et egui_dock, le mainteneur les a retirés.
- Menus natifs via muda, dialogues via rfd.
- La vue 3D est rendue par le moteur et affichée **sans copie**, sur le **même device
  GPU**. L'éditeur autour ne lui coûte rien de mesurable (DEC-039).
- Plusieurs vues possibles ; résolution de la vue indépendante de celle de l'interface.
- Redessin à la demande : rien n'est rendu si rien ne change.
- Le mode Play tourne dans un process enfant, connecté par protocole.

## Le style de Trillion3D (DEC-019)

L'interface de Trillion3D Desktop suit celle de l'éditeur de Trillion3D. L'étude
`docs/references/trillion3d-interface.md` en donne la charte, avec ses valeurs.

| Trait | Ce que l'étude relève |
|-------|-----------------------|
| Surfaces | un châssis gris moyen portant des panneaux arrondis plus sombres ; un thème clair en miroir |
| Accent | une seule couleur d'accent, calibrée par contraste |
| Densité | texte de 11 à 13 px, lignes de 28 px, peu de bordures, une bulle d'aide par contrôle |
| Règles | tout vient de jetons de design et de douze règles de panneau ; une option grisée dit dans sa bulle quoi activer |
| Formulaires | générés depuis un schéma, jamais écrits à la main |
| Textes | aucun texte en dur ; quinze langues, dont une écrite de droite à gauche |
| Actions | un bouton appelle une action du registre ; une action est un pas d'annulation |

Toutes ces valeurs sont des **réglages** (règle n°4) : couleurs, tailles, rayons, délais.
Le style de Trillion3D est le défaut, pas une constante.

**Un seul système d'interface (DEC-040).** L'éditeur est bâti sur `t3dd_ui`, le système
d'interface des jeux livré en P6b. Trois raisons : reproduire exactement le style de
Trillion3D, ne rien recalculer quand rien ne change, et ne rien coûter à la vue 3D.

Ce que `editeur.md` doit établir :

- les composants de l'éditeur à construire sur `t3dd_ui`, à partir de l'inventaire de
  l'étude : boutons, champs, champ numérique glissable à un seul pas d'annulation,
  sections repliables, arbres, listes virtualisées, onglets, panneaux ancrables et rails
  d'icônes, menus, dialogues, bulles, notifications, éditeur de graphe de matière
  (DEC-052) ;
- où vivent ces composants : dans `t3dd_editor`, ou dans une crate à part si un jeu peut
  s'en servir ;
- ce qu'il demande au socle de P6b : texte dans les quinze langues, dont une écrite de
  droite à gauche ; couche d'interface gardée en mémoire ; entrées et focus ;
- comment la vue 3D est composée avec l'interface sans copie ni attente, et comment le
  banc `bench/editeur-vue-3d` le prouve.

**Le même agent pour les deux éditeurs (T3D-7).** Les actions communes portent les
mêmes noms que dans Trillion3D ; la correspondance est tenue dans `commandes.md` (DEC-054).

## Défauts visés

| Défaut | Ce que P8 doit montrer |
|--------|------------------------|
| D11 | Tuer le process de jeu pendant un Play laisse l'éditeur intact et l'état récupérable. |
| D16 | Éditeur au repos : aucun rendu, coût CPU quasi nul. |
| D5 | Le panneau de propriétés vient de la réflexion à la compilation ; aucune édition par texte intermédiaire. |
| D1 | Les transactions n'enregistrent pas l'état complet des objets et ne dépendent d'aucun ramasse-miettes. |
| D10 | Assets et code de jeu se rechargent à chaud depuis l'éditeur. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-GPU-4 (un seul device pour la scène et l'interface), T-PIL-1, T-PIL-2, T-PIL-3 | — |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-5 éditeur immobile | `bench/editeur-au-repos` | CPU et GPU, projet ouvert, rien ne bouge |
| Coût de l'éditeur sur la vue 3D (DEC-039) | `bench/editeur-vue-3d` | la même scène animée, seule puis dans la vue de l'éditeur ; l'écart de temps de frame est publié et doit rester dans le bruit de mesure |
| C-8 couverture de commande | test de parité étendu | chaque action de l'interface reliée à une commande |
| C-9 couverture des réglages | test dédié | les formulaires de l'éditeur sont tirés du schéma des réglages |
| Survie à un crash du jeu | test dédié | le process enfant est tué, l'éditeur continue |
| C-7 latence en mode Play | `bench/latence` | à travers le protocole |
| C-1, C-2 | — | toujours mesurés |

Exemple : `examples/p8-editeur-sans-fenetre` — ouvrir un projet, modifier une scène,
annuler, lancer un Play, récupérer une capture, le tout par commandes, sans fenêtre.

## Surface de commande

C'est le chantier où la règle n°3 pèse le plus. Tout ce que l'interface permet existe
comme commande :

- projet et scènes : ouvrir, enregistrer, créer, fermer ;
- entités : créer, supprimer, dupliquer, sélectionner, parenter, renommer ;
- propriétés : lire et écrire toute propriété exposée ;
- transactions : ouvrir, valider, annuler, rétablir, lire l'historique ;
- vues : créer, fermer, placer la caméra, capturer l'image ;
- Play : lancer, arrêter, mettre en pause, avancer d'un pas, lire l'état du process ;
- disposition de l'interface : lire et appliquer une disposition de panneaux ;
- session : exporter la session comme script de commandes rejouable (PIL-8).

Le test de parité échoue si un bouton, un menu ou un raccourci n'est relié à aucune
commande.

## Points d'attention tirés des specs

- Dans Unreal, le Play par défaut tourne dans le process et sur le thread de l'éditeur.
  Le mode « nouveau process » n'est qu'un lancement détaché, sans protocole : le
  protocole éditeur ↔ jeu n'a **aucun équivalent à lire** et se conçoit entièrement.
- Une seule vue en temps réel fait repeindre toute l'interface à chaque frame.
- L'édition de propriétés passe par du texte, y compris pour la propagation aux
  instances.
- Les transactions copient l'état complet des objets ; beaucoup d'opérations vident
  l'historique d'annulation sans prévenir.
- Plusieurs centaines de commandes de l'éditeur de niveau n'existent que comme rappels
  d'interface, sans nom ni arguments appelables de l'extérieur.
- Unreal 5.8 contient des greffons expérimentaux pour assistants IA, dont un qui simule
  des clics dans l'interface : l'aveu que les commandes sont fermées.
- Bien fait chez Unreal, donc barre à dépasser : le rejet automatique des transactions sans effet ; un historique
  d'annulation unique et cohérent.

## Déroulé

1. Relire les specs ; lever les `[à vérifier]` décisifs.
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/rapports/RAPPORT-P8.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] Le test de crash passe ; l'éditeur au repos est mesuré.
- [ ] La vue 3D dans l'éditeur ne coûte pas plus que la même scène seule, mesure à l'appui.
- [ ] Le test de parité couvre toute l'interface.
- [ ] L'interface suit la charte de Trillion3D ; les écarts sont listés dans le rapport.
- [ ] L'exemple sans fenêtre déroule une session complète ; le rapport est déposé.
