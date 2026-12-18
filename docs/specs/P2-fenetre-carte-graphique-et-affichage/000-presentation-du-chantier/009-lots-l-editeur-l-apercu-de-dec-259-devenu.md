# P2 — Lots de code : conduite — partie 7/11
Index : [P2-lots.md](002-lots.md)

## L'éditeur (l'aperçu de DEC-259, devenu l'éditeur le 2026-12-03)

**Le 2026-12-03 (décision du mainteneur, questionnaire du 2026-12-03 : « on le jete pas on a travailler dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step », puis « Oui, mets le plan à jour ») : l'aperçu n'est plus jetable, il devient l'éditeur du moteur.** La description de l'aperçu jetable (« jamais fusionné, retiré quand `exemple-L1` fusionne ») est retirée du plan, à sa demande (« vire les spec de l'apercu ») : l'éditeur finit sa relecture complète, reçoit son design (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/014-editeur-sommaire-et-validation.md`, écrit d'après ce qui existe, la spec `editeur.md` et l'éditeur web, pas une réécriture), puis se fusionne dans `develop` par lots relus comme le reste. `exemple-L1` ne le retire plus. **L'ordre :** la base du moteur d'abord (la fin de P1 et le chemin de la première fenêtre), puis les mires dans l'éditeur au plus vite (le calibreur, avec toutes ses étapes), puis les modules un par un. La question A1.13 de `mires.md` amendement 1 est tranchée : l'éditeur est gardé.


### Lots du moteur que l'éditeur attend (validés le 2026-12-12, DEC-233)

| Lot | Design | Débloque | Fusionnés d'abord | Jamais en même temps que | État |
|---|---|---|---|---|---|
| `commandes-appel-local` | `commandes.md` amendement 82, partie A | le pas 1b d'`editeur.md` (`editeur-geste-sans-allocation`) | `lot/commandes-reprise-une-place`, `lot/conducteur-rangeur` (tous deux retenus pour le mainteneur), `lot/doublons-22-drapeaux`, `lot/doublons-23-aides-essai` | `commandes-source-locale` (mêmes fichiers) | attend ses dépendances |
| `commandes-source-locale` | `commandes.md` amendement 82, partie B | `core-piste-du-programme` | `commandes-appel-local`, et les mêmes branches | `commandes-appel-local` | attend ses dépendances |
| `core-piste-du-programme` | `core.md` amendement 68 | le pas 3 d'`editeur.md` (`editeur-lien`) | `commandes-source-locale` ; `lot/conducteur-rangeur`, `lot/doublons-23-aides-essai`, `lot/doublons-28-petits` | le pas 1b (`engine_host.rs`) | attend ses dépendances |

## Le calibreur de mires (brouillon, à valider par le mainteneur : capacité neuve)

Demande du mainteneur du 2026-12-03 ; design : `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`, amendement 1 (écrit par l'architecte en brouillon, à valider par le mainteneur ; repris après sa conformité). **Rien ne part avant son accord.** Aucun de ces travaux ne prend la place d'un lot du chemin de la première fenêtre (DEC-258). Côté aperçu, un seul lot, `calibreur-apercu`, en temps successifs, par l'agent de l'éditeur, sur sa branche, après ses suites en cours (DEC-266) ; ses trois composants manquants (volets, image reçue, courbe d'un compte) sont demandés à l'agent des composants avant le temps 0 (DEC-265, DEC-267). **La question au mainteneur** (amendement 1, A1.13) est tranchée le 2026-12-03 : l'aperçu devient l'éditeur et reste ; les temps 3 et 4 existent (voir « L'aperçu, devenu l'éditeur »).

| Travail | Ce que le mainteneur voit | Attend | État |
|---|---|---|---|
| `calibreur-apercu`, temps 0 | le sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, toutes les mires grisées, un volet vide qui décrit la mire choisie ; **rien ne joue** | l'accord du mainteneur ; les trois composants ; une place | pas lancé |
| `calibreur-temps-0b` (report suivi du temps 0, décidé le 2026-12-14, DEC-090 ; rien n'est retiré) | la fenêtre Réglages qui applique chaque valeur aussitôt (A1.2 F de `mires.md`) : plus d'Appliquer, Annuler rejoue la valeur d'avant | la fusion de `calibreur-apercu` ; avant le temps 3 | pas lancé |
| `calibreur-apercu`, temps 1 | l'image d'essai du moteur (backend de référence) dans un volet ; ce n'est pas une mire ; les ensembles `gpu.*`, `input.*`, `link.*` dans la fenêtre Réglages ; tout réglage écrit depuis la fenêtre | le temps 0 ; la fusion de `gpu-L3` | pas lancé |
| `calibreur-apercu`, temps 2 | la même image rendue par Metal, à côté de la référence | le temps 1 ; `metal-L1` | pas lancé |
| `calibreur-apercu`, temps 3 et 4 (l'éditeur est gardé, décision du 2026-12-03) | les premières vraies mires (comptes) dans l'éditeur, puis les mires de la fenêtre lancées dans leur fenêtre | `mires-L3` et le second temps de `commandes-L3` ; puis `mires-L5` à `mires-L7` | pas lancé |
| ajouts à `mires-L1a` et `mires-L3` | le champ `concerns`, `show` avec un défaut volontaire, `test_scenes.readings`, `t3dd-test-scenes --show`, l'arrêt quand le lien de l'éditeur se ferme | ces lots (`P1-lots.md`, à y inscrire avec le design des mires) | dans ces lots |
| la suite du calibreur dans l'éditeur | les mires de l'image dans l'éditeur, quand sa vue 3D est branchée sur le rendu | `editeur.md` (design de l'éditeur, en cours d'écriture) | à concevoir dans `editeur.md` |

## Ce qui peut partir, et quand

- **Depuis le 2026-11-29 (DEC-258)** : les lots du chemin de la première fenêtre (table ci-dessus) partent avant la porte de P1, dès que ce qu'ils emploient est fusionné dans `develop` ; un lot du chemin peut aussi partir de la branche du lot dont il dépend, une fois ce lot passé par un tour de relecture complète, et ne fusionne qu'après lui. Un lot de P2 du chemin qui n'est pas une crate-frontière prend une des huit places de DEC-238. Ce qui suit vaut pour tout le reste.
- **Avant la porte de P1 (DEC-242)** : le code des seules crates-frontière de `gpu.md`,
  sur deux places de plus (un auteur, ou une relecture, qui compte pour deux) :
  `metal-pont-L1` d'abord (la seule que la machine de mesure exécute), puis
  `metal-pont-L2` (avec, par exception, `src/encode.rs` pour la copie d'une texture de profondeur, `gpu.md` amendement 21 ligne 6), `vulkan-pont-L1`, `vulkan-pont-L2`, `d3d12-pont-L1`, `d3d12-pont-L2`.
  Ces crates n'emploient rien du moteur.
- **Tout le reste du code de P2** (`gpu-L1` et la suite, les réalisations, les modules)
  attend la porte de P1, et la fusion dans `develop` de ce que chaque lot emploie de P1
  (table du §14 de `gpu.md`).
- Une crate-frontière est inscrite dans `tools/frontieres-autorisees.txt` par l'agent qui
  conduit, le dossier fait (DEC-086) ; le rapport de chantier le dit. Le contrôle refuse une
  frontière dont le dossier n'existe pas : l'inscription se fait donc **sur la branche du
  lot**, par l'agent qui conduit, juste après le commit de l'auteur qui crée la crate (son
  squelette, sans aucun `unsafe`) ; l'auteur ne code qu'ensuite.
- Chaque lot suit la procédure entière : auteur, conformité courte, relecture complète
  jusqu'à un tour propre, conformité finale, contrôles, fusion dans `develop`.
- Une dépendance externe qui n'est pas déjà sur la machine ne se télécharge qu'avec l'accord
  du mainteneur : l'auteur travaille hors ligne et s'arrête s'il en manque une.
- **À écrire par l'agent qui conduit, avant le premier lot de `t3dd_gpu` qui encode** (`gpu.md` §13.6, amendement 1 ligne 28) : l'amendement d'`ordonnanceur.md` « une tâche d'amorçage par worker » (lancer une fois, hors image, une tâche donnée sur chaque worker de frame et de service, et sur tout worker ajouté en marche avant qu'il reçoive du travail). La crate-frontière Metal n'en dépend pas : elle offre la fonction d'amorçage, que son appelant lance. **Écrit le 2026-11-29** : `ordonnanceur.md` amendement 29 et `core.md` amendement 25 point 54 ; lots `tasks-amorcage` et `modules-amorcage` ; dit dans `gpu.md` (amendement 8 ligne 40) ; la conformité de l'amendement 29 a demandé des retouches, versées le même jour (`ordonnanceur.md` amendement 31 ; `gpu.md` amendement 8 ligne 42 ; `presentation.md` amendement 6).
- **Reste à écrire par l'agent qui conduit** (`gpu.md` §13.6), chacun avant le lot qui en dépend : l'amendement « choix de la version d'un nœud » d'`ordonnanceur.md` (avant `offload-L1`) ; l'entrée de `deny.toml` qui refuse `ash` tant que `tracel-ash` sert (au premier lot de `t3dd_vulkan_bridge`). Fait le 2026-11-27 : la ligne `offload` de la table des modules (`core.md` amendement 26). Fait le 2026-11-29 : l'amendement « réouverture en cascade » (`core.md` amendement 25 point 27, lot `modules-reouverture`).
- **Versé le 2026-11-29, à la validation de `presentation.md`** (DEC-251 ; son §13.6) : `frame.md` amendement 13 points 111 à 114 ; `core.md` amendement 25 points 23 à 27 ; `reglages.md` amendement 20 point 12 ; `commandes.md` amendement 37 point 34 ; le seuil de C-7 dans `docs/regles/05-criteres-chiffres.md` ; la liaison d'OpenXR est à l'amendement 7 de `gpu.md`. `libudev` (LGPL, bibliothèque du système liée au lancement par gilrs sous Linux), admise par DEC-251, se dit au rapport de P2.
- **À porter aux designs de P2 pas encore écrits** (`presentation.md` §13.6), chacun avant son premier lot : `render-graph.md` : nommer le bloc de la caméra **par son adresse** dans l'anneau d'envoi, jamais par une copie faite à l'enregistrement ; poser dans le graphe de l'image le nœud du verrou juste avant `SubmitTask` et le nœud de l'avis juste après ; la marge de bord de la reprojection agrandit l'image rendue. `renderer.md` : lire la caméra par cette adresse, dans toute passe qui la lit. `shaders-et-pipelines.md` : compiler au chargement les variantes de la passe finale (une par profil de sortie) et le noyau du verrou par la carte graphique (C-3).
- **Renvoyés par `frame.md` amendement 17 point 165, à dire au départ de chaque lot receveur** (une phrase à son contenu) : `xr-L1` (`frame.clock_source.list`, `frame.clock.external_source`, dans `t3dd_frame`, exceptions de fichiers dites à son départ) ; `presentation-L2` (`frame.output.redraw`, `frame.output.background_rate_hz`, `frame.background.sim`) ; `basse-latence-L1` (`frame.pacing.vendor_sleep`) ; `exemple-L2` (`aim_intent_dated_to_the_shown_step`) ; au plan de P3b quand il s'écrit : `frame.ui.*`, `frame.ui_over_budget`, et le retrait d'une piste par S2 avec la commande qui ferme un document ; au plan de P6b : `frame.effects.*`.

