# Design — L'interface du moteur : éléments retenus, mise en page, texte, entrées, dessin par la carte

| | |
|---|---|
| **Chantier** | P3b (premier des deux designs ; `editeur.md` en dépend) ; lots propres aux jeux en P6b |
| **Statut** | BROUILLON |
| **Date** | 2026-11-30 |
| **Specs d'entrée** | `docs/specs/interface-en-jeu.md` (toute) ; à connaître : `docs/specs/editeur.md`, `docs/specs/pilotage-et-automatisation.md` |
| **Études d'entrée** | `docs/references/etude-interface-jeu.md` (verrouillée, DEC-150 : ce design suit sa §3) ; `docs/references/etude-editeur.md` ; `docs/references/trillion3d-interface.md` (charte : ses valeurs sont des défauts de réglages, jamais des constantes) |
| **Crates concernées** | `t3dd_ui` (couche 4, déjà au plan) ; demandées par ce design, couche 4 : `t3dd_ui_macros`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`, `t3dd_ui_debug` ; plus tard (P8) : `t3dd_ui_vector` |
| **Designs dont celui-ci dépend** | `core.md` (modules `ui`, `ui_text`, `ui_access`, `ui_debug`, `ui_vector` déjà réservés ; arènes de worker), `ordonnanceur.md` (bandes, tâches de fond), `ecs.md` (§3.22.3 : lien ordonné, aspects, `changed_rows`, création en masse), `scene.md` (§3.22.2 : l'écran est un document), `frame.md` (§3.17 point 2 : l'étape « interface » ; §3.17 point 8 et amendement 22 : dessin à la demande, `ImageRequestHandle`, `OutputActivity`), `commandes.md` (§3.10, §3.18.2 : l'interface est un client, domaine `ui`), `reglages.md` (portée `user`, famille `ui_access.*`), `gpu.md` (`VALIDÉ`, DEC-241 : bandes gardées, `RangeBuffer`, liaison unique, surfaces, chemin `compose`), `presentation.md` (`VALIDÉ`, DEC-251 : enregistrements d'entrée, anneaux, texte et méthode de saisie, faits `platform.a11y.*`, passe finale au blanc de papier) |
| **Designs pas encore écrits dont un lot dépend** | `shaders-et-pipelines.md` (P2 : compiler nos shaders), `render-graph.md` (P2), `renderer.md` (P3 : l'image d'une vue 3D), `image-finale.md` (P3c : la passe finale) ; ce qui en dépend est dit lot par lot (§14) |

## Résumé pour le mainteneur (une page)

**Ce que fait ce système.** C'est la boîte à outils dont toute l'interface est faite, celle de
l'éditeur comme celle d'un jeu (menus, barres de vie, fenêtres de réglages). Il garde en mémoire
l'arbre des éléments affichés (un bouton, un texte, une liste), calcule leur place, écrit le texte
dans toutes les langues, reçoit la souris, le clavier, la manette et le toucher, et dessine le tout
par la carte graphique. Sa règle de base : **quand rien ne change, il ne fait rien du tout**, ni
calcul, ni dessin, ni image envoyée à l'écran ; quand une chose change, il ne refait que cette
chose.

**Ce que ça change pour l'éditeur.** Chaque champ, bouton, liste ou ligne n'est écrit **qu'une fois**
(DEC-265), et le moteur le vérifie à chaque contrôle du dépôt : la liste des sortes de champs est
fermée, seuls deux endroits du code ont le droit de dessiner, un panneau ne peut qu'assembler des
champs existants, et un faux bouton fait d'un cadre et d'un texte ne peut pas réagir au clic. Le
système fournit aussi ce dont les grands outils ont besoin : des listes et des arbres de cent mille
lignes où seules les lignes visibles coûtent, et qui ne relisent que ce qui a changé ; une surface
qu'on fait glisser et qu'on zoome (courbes, ligne de temps, graphe de nœuds) ; le texte sur plusieurs
lignes, la saisie du chinois ou du japonais, l'écriture de droite à gauche ; le glisser-déposer entre
panneaux, entre fenêtres et depuis le bureau ; les menus, bulles et fenêtres qui s'empilent. La vue
3D placée dans l'éditeur ne fait jamais redessiner l'interface autour d'elle (DEC-039).

**Ce que ça change pour un jeu.** Le même système, sans rien de l'éditeur : un écran de jeu immobile
ne coûte rien, une barre de vie qui bouge ne coûte que sa barre, et un jeu qui ne prend pas
l'interface ne l'embarque pas. Ce que l'interface prend ne va jamais au jeu : faire glisser un curseur
du menu ne fait pas tourner la caméra, un clic sur un bouton du HUD ne tire pas. La taille de
l'interface suit celle de l'écran (un menu garde ses proportions en 4K comme en 1080p), et la
personne règle la taille du texte, le contraste, les couleurs pour un daltonien et le mouvement.

**Ce qui vient du système, jamais redessiné.** Le menu de l'application est celui du système, sur
chaque système : c'est votre consigne (« le menu doit etre native »), et « sur chaque système » est
la lecture de l'agent qui conduit, que vous n'avez pas contredite quand elle vous a été dite (DEC-272).
De même, ouvrir, enregistrer, importer et choisir un dossier passent par la boîte de fichiers du
système. Ce qui reste dessiné par nous : choisir un fichier **dans le projet** (le navigateur de
contenu), que la boîte du système ne sait pas montrer. Deux limites, dites franchement : sous
Windows, la barre de menus du système reste claire sur un éditeur sombre (question 3) ; sous Linux
avec GNOME, il n'y a pas de barre de menus du système du tout (question 10).

**Ce que devient l'aperçu.** Pour chaque petit composant de l'aperçu, ce qu'il fait (ce qu'il répond
à un clic ou à une touche, ce qu'il retient, ses essais) passe tel quel ; **son dessin et sa place sont
réécrits** : ici la carte graphique dessine, et seulement ce qui a changé. Le code de dessin de
l'aperçu n'est pas jeté : il devient le dessin de référence qui sert aux essais et aux captures sans
carte graphique. Les quinze langues de l'aperçu sont gardées et deviennent des fichiers de textes. Le
menu du système de l'aperçu devient le pont du menu. La table complète, fichier par fichier, est au
§3.16.

**Ce qui n'est pas mesuré, ni lu.** Rien de ce design n'est mesuré : aucun banc n'a été écrit ni lancé
(votre consigne). Chaque choix qui attend une mesure garde un défaut écrit, et la mesure le corrigera.
Un chiffre de l'aperçu (environ 13 ms par image) n'est qu'un relevé de son journal, pas une mesure. Et
la lecture du moteur étudié n'a pas été complétée avant ce design (DEC-269 : « d'après ce qui est
écrit ») : sur neuf sujets (saisie de texte, presse-papiers, mode d'entrée, menus, glisser-déposer,
arbres, styles, écritures de droite à gauche, accessibilité), le design suit l'état de l'art, et « mieux
qu'Unreal » n'y est pas encore montré (question 12).

**Ce qui attend d'autres plans.** Le dessin par la carte graphique attend deux plans pas encore
écrits (la compilation de nos programmes de carte graphique, et l'ordre des passes de dessin) ;
d'ici là, l'éditeur peut se montrer par le dessin de référence (question 4).

**Ce que le design promet, en chiffres à vérifier par les bancs** : au repos, zéro travail et zéro
image ; un changement local coûte autant avec 1 000 éléments qu'avec 100 000 ; le nombre de dessins
envoyés à la carte ne dépend ni du nombre d'éléments ni du nombre d'images ; aucun accroc quand un
texte neuf apparaît ou quand la réserve des lettres est pleine.

**Les douze questions qui sont à vous**, de la plus importante à la moins importante (§13.4, chacune
avec ma recommandation en premier) :
1. Valider ce plan sans ses mesures préalables, comme pour P1.
2. Accorder six téléchargements de bibliothèques (mise en page, accessibilité, presse-papiers, textes
   traduits).
3. Sous Windows, la barre de menus claire sur un éditeur sombre.
4. Montrer l'éditeur dessiné par le processeur, en attendant la carte graphique.
5. Où rangent les boutons, champs et listes que l'éditeur et les jeux partagent.
6. Deux gestes venus du moteur étudié : glisser sur un champ de nombre, « prendre le fichier choisi ».
7. Le mélange des couleurs au bord des lettres : comme l'éditeur web, ou plus juste.
8. Le repère du focus au clavier et à la manette.
9. Les polices livrées avec un jeu.
10. Sous Linux avec GNOME, où mettre les menus.
11. Glisser un fichier vers le bureau, copier des images : maintenant ou plus tard.
12. Faire lire après la validation les neuf sujets restés non lus.

## 1. Objectifs et non-objectifs

**Ce que ce système fait en P3b.** Il est le socle d'interface du moteur (DEC-025, DEC-030, DEC-040,
DEC-063) : un arbre d'éléments **retenu dans l'ECS**, dans un monde à part, hors de la photo du
monde simulé (T-UI-1, `ecs.md` §3.22.3, `frame.md` §3.17 point 2) ; une mise en page par Taffy
derrière nos types, coupée au repos (T-UI-2) ; le texte par la pile de Parley, formé sur des tâches
de fond et gardé par contenu (T-UI-3) ; deux chemins de rendu des lettres (T-UI-4, DEC-191) ; des
formes dessinées par instances, en très peu de dessins, avec une image d'interface gardée en tuiles
et une couche vivante (T-UI-5) ; les entrées (pointeur, clavier, texte et méthodes de saisie,
manette, toucher, stylet), le focus par joueur, la navigation à arêtes puis spatiale (T-UI-9) ;
les menus, bulles, dialogues et notifications, et leur pile ; le glisser-déposer ; les styles par
jetons, qui sont des réglages ; l'accessibilité d'origine, arbre construit à la demande (T-UI-7) ;
la localisation par clés de texte (T-UI-10) ; et, pour les grands composants de l'éditeur, quatre
mécanismes communs : les rangées virtuelles, la surface libre, l'édition de texte riche en
plusieurs lignes, la session de glisser-déposer.

**Ce qu'il ne fait pas ici, et où c'est traité.**

| Hors de ce design | Où |
|-------------------|----|
| Les composants eux-mêmes (bouton, champ numérique, arbre de scène, champ de fichier, éditeur de courbes, ligne de temps, graphe de nœuds, éditeur de code…), les panneaux, la disposition, les menus de l'éditeur, les raccourcis par défaut | `editeur.md` (P3b), sur le contrat du §3.5 ; la crate où vivent les composants est la question 1 (§13.4) |
| Les panneaux placés dans le monde 3D (trois modes, T-UI-11), la liaison typée avec l'état d'un jeu (barre de vie liée à un composant répliqué), le lecteur d'écran intégré des consoles (T-UI-8), les sous-titres, les contrôles automatiques XAG sur chaque écran de jeu | P6b, lots `ui-monde-*` et `ui-jeu-*` (§14, seconde table) ; ce design pose leurs points d'accroche |
| La conversion vers le web (T-UI-12) | `export-web.md` (P8b) ; table « Export web » (§8) |
| Le dessin vectoriel général (Vello, T-UI-6) | module `ui_vector`, P8 ; rien de ce design n'en dépend |
| Le rendu de la vue 3D, sa tonalité | `renderer.md` (P3), `image-finale.md` (P3c) ; ce design en reçoit une image (§3.11) |
| **Le menu de l'application, toujours natif** (consigne du mainteneur, 2026-11-30 : « le menu doit etre native » ; « sur chaque système » est la lecture de l'agent qui conduit, consignée en DEC-272, que le mainteneur n'a pas contredite quand elle lui a été dite) : la barre de menus du système sous macOS, la barre de menus native de la fenêtre sous Windows, le menu natif du bureau sous Linux ; **jamais une barre dessinée dans l'en-tête de la fenêtre** ; et rien de ce que le système offre déjà (boutons de fenêtre, plein écran, **boîtes de fichiers**) n'est redessiné | ce design **déclare** les menus (le modèle de menu, §3.15.6) et **demande** les boîtes de fichiers (§3.15.7) ; il ne dessine ni barre de menus ni sélecteur de fichiers du disque ; les **ponts** qui les donnent au système sont à `presentation.md` (module `window`, ses crates-frontière), demandes 23 et 24 du §13.5 ; les menus de l'éditeur (leur contenu) sont à `editeur.md` |

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069). Les chiffres
ci-dessous sont des **seuils proposés**, à mesurer (§12) ; aucun n'est encore mesuré (§13.2).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Au repos, rien** : aucune étape d'interface, aucune lecture de liaison, aucun sommet, aucun envoi à la carte, **aucune image présentée** ; un pointeur immobile ou qui bouge sur une zone sans effet ne réveille rien | `GUI-F1`, `GUI-F2`, `GUI-F6`, `GUI-F7`, Flux A (§4 de la spec : dix étapes refaites chaque image, même immobile) ; EX-1, EX-11 | C-5 : `bench/interface-au-repos` et `bench/editeur-au-repos` : 0 passage de l'étape, 0 image, temps processeur du processus sous le bruit de l'inactivité ; `bench/cmp-interface` (§12) contre Unreal **dans son meilleur réglage** (invalidation globale allumée) |
| **Un changement coûte ce qui change** : un texte modifié parmi N éléments coûte le même temps pour N = 10³ et N = 10⁵ (pente sous le bruit) ; ni tri, ni recopie, ni envoi des éléments inchangés | `GUI-F2` (même en mode global, recopie et envoi de tout), `GUI-F13` ; EX-2 | `bench/interface-charge` : temps processeur et carte par image en fonction de N, 1 % et 10 % modifiés |
| **Peu de dessins, fixes** : le nombre d'appels de dessin dépend des pages de tuiles touchées et des couches, jamais du nombre d'éléments, de textures ni de découpes (liaison unique, découpe dans le shader) | `GUI-F10`, CL-11, CL-12, CL-13 ; EX-6 | compteur `ui.stats` (`draws`, `instances`) ; `bench/interface-charge` ; `bench/cmp-interface` |
| **Aucun accroc dû au texte** : une lettre neuve se dessine d'abord en courbes exactes pendant que l'atlas se remplit en tâche de fond ; un atlas plein rend ses pages les moins servies, jamais toutes | `GUI-F9`, CL-7, CL-8 ; EX-9 | `bench/interface-charge`, scénario « langue » : passage à des écritures chinoise, japonaise, arabe à cinq tailles ; pire image et écart-type (C-6) |
| **L'éditeur ne coûte rien à la vue 3D** : la vue est lue sans copie à la composition ; quand seule la vue bouge, l'étape d'interface ne tourne pas et aucune tuile n'est redessinée | `EDT-F3` (une vue temps réel fait repeindre tous les panneaux) ; DEC-039 | `bench/editeur-vue-3d` : écart de temps d'image dans le bruit ; compteur `ui.stats.stage_runs` = 0 pendant l'animation seule de la vue |
| **Une image plus belle (C-11)** : texte calé sur la grille de pixels aux tailles courantes, exact à toute échelle, en perspective et zoomé ; interface composée à la résolution de l'écran, après la mise à l'échelle, au blanc de papier en HDR | spec §13 (texte bien fait) à dépasser ; T-UI-4, T-UI-5, T-LAT-12 | `prep-ui-texte` (erreur contre un rendu de référence, à 12, 14, 16, 24, 48 px et 100, 150, 200 %) ; capture HDR de `examples/p3b-editeur` |

**Ce que cela apporte à C-10.** L'interface n'emprunte plus de temps à l'image du jeu : au repos rien,
en jeu le coût d'un HUD est celui de ce qui bouge dedans, et l'étape tourne sur les workers, hors
de la simulation (D2, D3). Chaque milliseconde que l'interface d'Unreal prend à chaque image (spec
§10 : prepass, peinture, regroupement, envoi des sommets, chaque image) est rendue au jeu. **Seuils
proposés**, à la taille d'une fenêtre d'éditeur plein écran sur la machine de mesure (3 400 × 2 080
pixels) : au repos 0 ms ; pour une interaction courante (survol qui change, frappe dans un champ, menu
qui s'ouvre), au plus 0,5 ms de processeur et 0,5 ms de carte (médiane, `bench/interface-charge`).
Pour ordre de grandeur seulement, et **sans valeur de mesure** : le journal de l'aperçu, pendant les
deux minutes où le mainteneur l'a eu en main (commit `6097f23a`), a relevé environ 13 ms par image en
moyenne et 18 ms au pire à cette taille, l'image entière composée sur le processeur ; ce relevé n'est
pas un banc de `bench/` (ni commande rejouable, ni état de la machine, 05 « Règles de mesure »), et ce
qui en est la cause n'a pas été profilé.

## 2. Exigences reprises des specs

### `interface-en-jeu.md` : les seize exigences

| Exigence (source de chaque ligne : la spec `interface-en-jeu.md`, §14) | Prise en compte |
|----------|-----------------|
| `EX-1` écran immobile : aucun temps de processeur | §3.12 (aucune image demandée sans changement), §5 (l'étape n'a pas de nœud sans demande) ; essai `ui_at_rest_runs_nothing` ; C-5 |
| `EX-2` coût proportionnel au changement | §3.3 (aspects sales), §3.6 (murs de recalcul), §3.10 (instances écrites par plages, tuiles abîmées seules) ; `bench/interface-charge` |
| `EX-3` détection exacte et locale, aucun sondage | §3.4 (abonnements sur `changed_rows`, événements de commandes, réglages) ; §3.15.1 (une liste apprend ses changements par `RowChange`, jamais par relecture) ; essais `feed_reads_nothing_when_unchanged`, `row_source_change_reads_only_changed_rows` |
| `EX-4` aucune allocation sur le chemin chaud | §6 (réserves à la création, arènes de worker) ; essai `ui_stage_allocates_nothing` (C-2) |
| `EX-5` sans bloquer la simulation ; parallèle | §5 : étape d'interface sur les workers de l'image, sous-arbres en parallèle, formage et tracé des lettres en tâches de fond |
| `EX-6` dessins par combinaisons d'état ; écran statique : dessin sauté | §3.10, §3.11 : une seule pipeline d'instances, liaison unique ; tuiles gardées ; rien envoyé au repos |
| `EX-7` écrans en données et en Rust, événements typés | §3.5 (contrat de composant), §3.7 (intentions → commandes typées) ; aucun script |
| `EX-8` création peu coûteuse | §3.2 : un écran est un document compilé, projeté en un lot de création (`ecs.md` §3.8) ; `prep-ecs-masse` cas 10 000 éléments |
| `EX-9` texte formé et gardé par contenu ; lettre neuve sans blocage ; atlas plein sans invalidation globale | §3.8 |
| `EX-10` zone sûre, échelle, direction d'écriture : entrées de la mise en page, changement localisé | §3.2 (entrées de la racine, **règle d'échelle selon la taille**, simulation par `ui.root.set`) ; §3.6 (directions début et fin) |
| `EX-11` le même placement pour le dessin, le choix sous le pointeur et la navigation ; pointeur immobile sans travail | §3.6 (rectangles placés), §3.7 (grille de choix publiée, porte au producteur) |
| `EX-12` interface dans le monde : coût nul sans changement | point d'accroche §3.14 ; lots P6b |
| `EX-13` focus, capture, navigation par données ; ordre déterministe ; plusieurs joueurs | §3.7 (focus par joueur, arêtes explicites puis recherche spatiale) ; essai `spatial_navigation_is_deterministic` |
| `EX-14` arbre, état, compteurs lisibles par commande, sans fenêtre | §9 (`ui.tree.get`, `ui.element.get`, `ui.stats`) |
| `EX-15` tout écran testable sans fenêtre | §3.10 (dessin de référence sur le processeur), §3.7 (entrées simulées par le même chemin) ; `ui.root.open` sur une cible hors écran, `ui.screen.open`, `ui.capture`, `ui.hit.get` |
| `EX-16` le socle sert l'éditeur sans que le jeu en paie le coût | §3.13 (le jeu ne paie que ce qu'il prend : listes, surface libre, glisser-déposer sont des parties sans coût tant qu'aucun élément ne les emploie) ; la lecture préalable que l'exigence demande n'est pas faite : écart au §13.1, question 12 |

### Les treize questions

| Question | Réponse |
|----------|---------|
| `Q-1` composer par-dessus la scène chaque image, ou garder une texture ? | Les deux, chacun là où il gagne (DEC-102) : **tuiles gardées** pour ce qui ne bouge pas, **couche vivante** redessinée chaque image pour ce qui bouge, choix par règle (§3.11) ; la règle par défaut se tranche par `prep-ui-couche` (§13.2) |
| `Q-2` passes séparées, positions gardées ? | Oui : mise en page à part, rectangles gardés (`Placed`), lus par le dessin, le choix sous le pointeur, la navigation et l'accessibilité (§3.6) |
| `Q-3` liaison sans sondage, contrat des listes | Abonnements (`Feed`) sur `changed_rows` et sur les événements ; listes par une source de rangées (`RowSource`) : compte, clé, hauteur, remplissage d'une rangée recyclée (§3.4, §3.15.1) |
| `Q-4` granularité | Par **aspect** d'un élément (style, mise en page, texte, dessin, sens, choix) ; une taille ne remonte qu'au premier **mur** (§3.3, §3.6) |
| `Q-5` primitives | Huit genres d'instances, toutes calculées dans le shader (§3.10) ; aucun sommet généré sur le processeur |
| `Q-6` texte : distance signée, glyphes tracés, les deux ? | Atlas calé sur la grille pour le texte courant, courbes exactes (méthode Slug) pour le reste ; pas de MSDF par défaut (DEC-191) ; pages rendues une à une, jamais de vidage global (§3.8) |
| `Q-7` description des écrans | Documents de scène (`scene.md` §3.22.2) ; composants en Rust ; styles par jetons ; aucune logique dans les données (§3.2) |
| `Q-8` lien avec les commandes | Chaque intention déclarée par l'élément devient une commande `CommandRef` ; toute action d'interface est une commande `ui.*` (§3.7, §9) |
| `Q-9` mode immédiat de débogage | Oui, module `ui_debug`, éteint par défaut, marque `test` (`core.md`) ; il écrit dans une couche vivante à part, jamais dans l'arbre retenu (§3.13) |
| `Q-10` interface dans le monde : même dessin ? | Le même format d'instances et les mêmes shaders, une autre cible (texture gardée, courbes directes, couche du compositeur) : P6b (§3.14) |
| `Q-11` navigation à la manette | Arêtes explicites dans les données d'abord, puis recherche spatiale déterministe sur les rectangles placés, par portée de focus (§3.7) |
| `Q-12` quelle part en parallèle | Les sous-arbres de murs différents, les racines (fenêtres) différentes, le formage du texte, le tracé des lettres, l'écriture des instances par plages (§5) ; le seuil qui vaut un découpage se mesure (`prep-ui-mise-en-page`) |
| `Q-13` un socle pour l'éditeur et le jeu sans coût croisé | Mécanismes de l'éditeur dans des parties qu'aucun élément de jeu ne touche, sans système ordonnancé tant qu'aucun élément ne les emploie ; aucune option globale qui change le comportement selon l'hôte (§3.13) |

### Défauts locaux de la spec

Traités un par un au §7, seconde table (`GUI-F1` à `GUI-F15`).

### Ce que `editeur.md` (spec), `etude-editeur.md` et la charte demandent à ce socle

| Demande | Source | Prise en compte |
|---------|--------|-----------------|
| Éditeur au repos sans processeur ni carte | spec éditeur `EX-2`, `EDT-F3`, `EDT-F4` | §3.12 ; aucun panneau ne relit son objet : il est abonné (§3.4) |
| Rendu de l'interface retenu à coût quasi nul avec animations locales | spec éditeur `Q-6`, `Q-7` | §3.11 (couche vivante), §3.12 (réveil par demande d'image, par racine) |
| Vue 3D composée sans copie, à sa propre résolution | spec éditeur `Q-8` ; DEC-039 | §3.11 (genre `View`, lu à la composition) |
| Fenêtres détachables, une échelle et un rythme par fenêtre | étude éditeur §2.2 (1), (4) ; T-EDI-6 | §3.1 (une racine par fenêtre, un seul monde d'interface) |
| Milliers de lignes, ne dessiner que ce qui se voit | étude éditeur §2.2 (2) ; charte §3.4, Q-10 | §3.15.1 |
| Glisser-déposer entre fenêtres, formats du système | étude éditeur §2.2 (3) ; charte §5.5, Q-20 | §3.15.4 |
| Un seul composant de graphe, un seul de courbes, ne dessinant que ce qui se voit | étude éditeur §2.11, §2.12 ; T-EDI-9 | §3.15.2 (la surface libre commune ; les composants : `editeur.md`) |
| Bulle sur un contrôle grisé, survol gardé | charte §3.1 règle 9, Q-21, EX-19 | §3.5 : l'état « refusé avec sa raison » est une donnée de l'élément, distinct de « inerte » |
| Icônes nettes, teintes par état et par domaine, cinq tailles | charte §2.9, Q-9 | §3.8 (les icônes sont des glyphes de notre jeu d'icônes, mêmes deux chemins) |
| Écritures de droite à gauche, saisie composée, polices de repli | charte Q-13, Q-14 | §3.8, §3.15.3 |
| Clés de texte, pluriels, pseudo-langue, aucun texte en dur | charte Q-15, EX-29 | §3.8 (messages) ; `scene.md` refuse déjà une chaîne littérale dans un champ `text_key` |
| Jetons et contrastes testés, aucune couleur hors table | charte Q-26, EX-2 | §3.9 (jetons = réglages) ; essai `theme_contrasts_meet_minimums` |
| Page zoomable de l'éditeur d'interface de jeu avec le même solveur | charte Q-23 | §3.15.2 (une surface libre peut porter une racine d'interface entière, mise en page par le même solveur) |
| Pas de fusion des gestes ici | charte Q-19 | `commandes.md` (une commande `edit` déclarée `gesture = "drag"`, son argument `phase` ; `gesture.open`, `gesture.close`) ; ce design émet le début, les mises à jour et la fin (§3.5) |
| Le presse-papiers, la saisie par champ, les faits d'accessibilité, la zone sûre, l'écran de calibration du blanc, le menu de remappage, trois lots de plateforme | `presentation.md` §13.6 | §3.7, §3.17, §14 (lots `ui-plateforme-*`, `ui-ecrans-moteur`) |

## 3. Architecture

### 3.1 Vue d'ensemble

```
   producteurs d'entrées (presentation.md §3.9)          documents d'écran (scene.md §3.22.2)
   winit, entrées brutes, GameController, injection       réglages, événements de commandes,
        │  porte d'interface (§3.7), sur le producteur    lignes changées du monde publié
        │  ├─ vers l'anneau de l'interface ──┐                     │ abonnements (§3.4)
        │  └─ vers l'anneau du jeu (frontière du pas)              │
        ▼                                     ▼                     ▼
   ┌────────────── étape « interface » (frame.md §3.17 point 2), sur les workers de l'image ──────────────┐
   │ monde d'interface (un par hôte, hors de la photo) : racines (une par fenêtre, par joueur, par panneau │
   │ du monde), éléments (lien ordonné de ecs.md), aspects sales, état des composants                     │
   │ 1 événements → composants → intentions → commandes      4 texte : cache par contenu ; manque → tâche │
   │ 2 abonnements → propriétés                               5 mise en page (Taffy), jusqu'aux murs       │
   │ 3 ouvertures et fermetures d'écrans, rangées recyclées   6 grille de choix publiée ; sens (a11y)      │
   │ 7 peinture des éléments « dessin sale » → plages d'instances ; régions abîmées                       │
   └──────────────────────────────────────┬───────────────────────────────────────────────────────────────┘
                                          ▼ (rien si aucun aspect n'est sale)
   ┌──────────── t3dd_ui_draw, préparation du rendu et carte ────────────┐       sans carte graphique :
   │ plages d'instances envoyées (RangeBuffer) ; atlas ; courbes         │       dessin de référence sur
   │ tuiles abîmées retracées (une passe par page touchée)               │       le processeur (essais,
   │ liste de composition : vues 3D, tuiles, couche vivante → passe     │       captures, CI)
   │ finale (presentation.md §3.13, chemin compose), au blanc de papier │
   └─────────────────────────────────────────────────────────────────────┘
```

**Les crates** (toutes en couche 4, sans cycle ; D14 : petites, une responsabilité chacune) :

| Crate | Module (`core.md`) | Rôle | Dépend de |
|-------|--------------------|------|-----------|
| `t3dd_ui` | `ui` | monde d'interface, éléments, contrat de composant et registre, écrans, abonnements, aspects, mise en page (adaptateur Taffy), entrées et focus (la réalisation de la porte, §3.21), surcouches, rangées virtuelles, surface libre, édition de texte, glisser-déposer, animations, peinture en instances, tuiles côté processeur, dessin de référence, commandes et réglages `ui.*` | `t3dd_ui_text`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_scene`, `t3dd_frame`, `t3dd_command`, `t3dd_settings`, `t3dd_tasks`, `t3dd_input`, `t3dd_platform`, `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_module` ; `taffy` (toutes plus bas que lui, ou de sa couche) |
| `t3dd_ui_macros` | — | la dérivation `#[derive(Control)]` qui écrit la table de fonctions d'un composant (§3.5) | `syn`, `quote` (déjà au plan des crates de macros) |
| `t3dd_ui_text` | `ui_text` | polices (système et livrées), repli par écriture, formage et mise en lignes (Parley), cache par contenu, tâches de formage, mesure, tracé des glyphes calés sur la grille, extraction des contours, messages (clés, pluriels), pseudo-langue | `parley` (avec `fontique`, `harfrust`, `skrifa`, ICU4X), `t3dd_tasks`, `t3dd_settings`, `t3dd_collections` |
| `t3dd_ui_draw` | `ui` (sa partie carte) | instances sur la carte, atlas en pages, courbes des glyphes (méthode Slug), tuiles, couche vivante, remplissage de la liste de composition déclarée par `t3dd_present` (§3.21), palette des jetons, shaders | `t3dd_ui`, `t3dd_gpu`, `t3dd_shader`, `t3dd_present` |
| `t3dd_ui_access` | `ui_access` | arbre accessible à la demande (AccessKit), adaptateurs du système, actions d'assistance traduites en commandes `ui.*`, réglages `ui_access.*`, contrôle des minimums | `t3dd_ui`, `accesskit`, `accesskit_winit`, `t3dd_platform` |
| `t3dd_ui_debug` | `ui_debug` | le petit mode immédiat de débogage (compteurs, courbes) et les vues de diagnostic (régions abîmées, tuiles, couche vivante, murs) | `t3dd_ui` |
| `t3dd_ui_vector` (P8) | `ui_vector` | Vello pour les panneaux vectoriels lourds de l'éditeur et les captures, jamais sur le chemin du jeu (T-UI-6) | plus tard |

`t3dd_ui` ne nomme aucun type de la carte graphique : il écrit des **enregistrements d'instance**
(§3.10) dans des tableaux à lui ; `t3dd_ui_draw` les porte sur la carte et s'inscrit auprès du
module `ui` par un trait objet (`UiDrawer`, §4) à l'installation. Sans carte (hôte sans fenêtre
et sans appareil), le **dessinateur de référence** de `t3dd_ui` sert (§3.10).

### 3.2 Le modèle : monde d'interface, racines, éléments, écrans

**Un monde d'interface par hôte**, à part du monde simulé (`frame.md` §3.17 point 2 : « un monde à
part, hors de la photo ») : ni prédit, ni répliqué, ni rembobiné ; la dérivation refuse `predicted`
sur un type du module `ui` (`ecs.md` §3.22.3). Un seul monde pour toutes les fenêtres : un glisser
d'une fenêtre à l'autre, un focus qui passe d'une fenêtre détachée à la principale, ne traversent
aucune frontière de monde.

**Une racine** (`UiRoot`) est un arbre complet avec sa surface de sortie : une fenêtre du système
(une par fenêtre, détachée ou non), la part d'écran d'un joueur en écran partagé, un panneau placé
dans le monde (P6b), une capture hors écran. Une racine porte ses **entrées de mise en page** :
taille en pixels physiques, échelle (pixels par point, lue de l'écran de la fenêtre, `presentation.md`
§3.8), zone sûre, direction d'écriture, langue, densité, thème. Chacune est une valeur de la racine :
la changer ne salit que ce qui en dépend (EX-10). Chacune peut être posée par commande par-dessus
la valeur de la plateforme (`ui.root.set`, §9), pour simuler une zone sûre ou une échelle sans
changer d'écran.

**L'échelle d'une racine : la densité de l'écran, puis une règle selon la taille** (EX-10, spec §13
« Mise à l'échelle »). L'échelle effective, en pixels par point, est le produit de trois facteurs,
calculé **seulement quand une entrée change** (taille, écran, réglage), jamais à chaque image
(contre CL-18) :

1. la **densité** de l'écran de la fenêtre (`presentation.md` §3.8) ;
2. le **facteur de taille**, selon la règle de la racine (`ui.scale.rule`) : `density` (aucun : l'éditeur,
   et toute fenêtre d'outil, dont la taille des choses ne dépend que de la densité, comme une
   application du système) ; `shorter_side` (le plus petit côté de la racine, en points, divisé par
   celui de la **taille de référence** `ui.scale.reference_w` × `ui.scale.reference_h`) ; `width`,
   `height` (un seul côté) ; `fit` (le plus petit des deux rapports : tout l'écran de référence tient) ;
   `fill` (le plus grand) ; `steps` (une table de paliers en données, taille de racine → facteur, avec
   interpolation linéaire entre deux paliers, pour qui veut une courbe) ; le facteur est borné par
   `ui.scale.min` et `ui.scale.max` ;
3. l'**échelle de texte de la personne** (`ui_access.text_scale_permille`), qui ne multiplie que les
   tailles de texte et ce qui en dépend, jamais les marges fixes.

Le défaut d'une racine de **jeu** est `shorter_side` sur une référence de 1 920 × 1 080 points (la
résolution à laquelle XAG 101 donne ses tailles minimales de texte, étude §2.8) ; celui de l'éditeur
est `density`. Un jeu en 4K sur une console à densité 1 a donc une interface deux fois plus grande
qu'en 1080p, et un HUD de téléphone reste lisible. **Mieux que la règle d'un seul facteur** : quand
`ui.scale.snap_steps` vaut plus de 0, l'échelle effective est arrondie au plus proche multiple de
1 / `ui.scale.snap_steps`, pour que les traits d'un pixel et le texte de l'atlas calé restent sur la
grille de pixels (un texte plus net, C-11) ; le changement d'échelle est une entrée de racine comme
une autre : il salit la mise en page des racines, étalée sur plusieurs images (§3.3), et ne reconstruit
aucun écran (EX-10). Une racine par joueur en écran partagé a sa propre taille, donc son propre
facteur.

**Un élément** est une entité du monde d'interface, reliée à son parent par le **lien ordonné** de
`ecs.md` §3.22.3 (l'ordre des frères est celui du lien ; l'index inverse donne les enfants sans
parcours). Ses données sont des composants de l'ECS, en colonnes :

| Composant de l'ECS | Ce qu'il porte | Aspect qu'il pose |
|--------------------|----------------|-------------------|
| `ElementKey` | identité stable dans son écran (`scene.md` §3.22.2), qui donne le **chemin stable** `<écran>/<id>/…` des commandes `ui.*` | — |
| `ControlOf` | le genre du composant (§3.5) et son rôle | — |
| `LayoutRules` | les règles de place (§3.6), en types à nous | mise en page |
| `StyleRefs` | jetons de couleur, de forme, de texte (§3.9) ; états (survol, appui, refusé, choisi) | style |
| `TextBlock` | clé de texte ou texte de données, style de texte, retour à la ligne, coupe | texte |
| `Placed` | rectangle calculé, dans l'espace de la racine (points et pixels), découpe héritée | (écrit par la mise en page) |
| `PaintRange` | la plage de ses enregistrements d'instance, sa couche, sa boîte englobante | (écrit par la peinture) |
| `Interaction` | prend le pointeur, sensible au pointeur (survol, bulle, curseur), demande des mouvements (`moves`, §3.7), propriétaire des entrées d'une vue (`input_owner`), prend le focus, portée de focus et table des touches qu'elle prend, arêtes de navigation, curseur, raccourcis locaux, zone de dépôt | choix |
| `Semantics` | rôle, nom (clé de texte), état, valeur, actions offertes (T-UI-7) | sens |
| `Availability` | `Live`, `Refused { reason }` (grisé, la bulle dit pourquoi, charte règle 9), `Inert` (sans aucune réponse) | style, sens |
| état du composant | le type d'état que le composant déclare (§3.5) | selon le composant |

**Un écran est un document** (`scene.md` §3.22.2) : arbre d'éléments à identités stables, textes par
clés (une chaîne littérale est refusée à l'ouverture), règles et jetons par valeurs. Ouvrir un écran,
c'est **projeter** son document compilé en **un** lot de création (`ecs.md` §3.8, EX-8) : aucune
duplication d'objets, aucune recherche de champ par nom ; le fermer est **une** destruction de sa
racine, propagée à l'arbre au même point d'application. Le modèle compilé d'un écran (le document
converti en colonnes prêtes à copier) se garde par empreinte du document : rouvrir un écran ne
recompile rien.

**Un panneau de l'éditeur** est aussi un document d'écran (ou un modèle écrit en Rust par un
constructeur, §4 `UiBuilder`, qui rend la même chose) : les deux voies donnent le même lot de
création. La disposition, les panneaux ancrables et leurs points d'accroche sont à `editeur.md`.

### 3.3 Les aspects sales, et la règle « rien n'est recalculé »

Un **aspect** est un composant de l'ECS à lui (`ecs.md` §3.22.3 : « la version par type et les
marques de ligne sont alors les drapeaux sales par aspect, sans rien de plus ») : style, mise en
page, texte, dessin, sens, choix. Écrire une propriété marque la ligne de son aspect ; chaque
système de l'étape (§5) ne lit **que** les lignes marquées depuis sa dernière version
(`World::changed_rows`). Les règles de propagation, toutes locales :

| Ce qui change | Ce qui est sali | Jusqu'où |
|---------------|-----------------|----------|
| une couleur, un état de survol ou d'appui, une opacité | le dessin de l'élément | lui seul ; jamais sa mise en page (contre CL-2 : un survol ne remesure rien, les états ne changent pas les marges, règle imposée aux styles, §3.9) |
| un texte, une clé, la langue | le texte de l'élément | son formage (tâche, §3.8) ; sa mise en page seulement si la taille formée change |
| une règle de place, une taille de contenu | la mise en page de l'élément | ses ancêtres jusqu'au premier **mur** (§3.6), et ses frères dans le même conteneur |
| un rectangle placé | le dessin, le choix, le sens de l'élément et de ses descendants déplacés | leurs plages d'instances, la grille de choix, l'arbre accessible s'il est construit |
| le thème, l'accent | la palette (§3.9) | une écriture de palette et le retracé des tuiles ; aucun élément relu |
| la densité, l'échelle du texte | la mise en page des racines | étalée sur plusieurs images (étude §2.12, niveau 5) |

**La fin d'une étape** (INV-5 de la spec). Les sous-étapes tournent une fois chacune, dans l'ordre du
§5 ; un aspect sali **après** la sous-étape qui le lit (un rappel de composant qui change un style
pendant la peinture, une forme arrivée pendant la mise en page) n'est pas repris dans la même étape :
il attend l'étape suivante, et une image est demandée pour elle. L'étape ne boucle jamais jusqu'à
stabilité ; ce qui se salit en chaîne avance d'une image à la fois, et se compte
(`ui.stats.late_dirty`). Essai `dirty_after_its_substep_waits_next_image`.

Il n'y a **aucun** autre mécanisme de réduction du travail : ni mode global, ni boîte locale, ni
volatilité, ni second chemin de texte « simple » (contre `GUI-F14`). Un composant animé n'est pas
« volatil » : son animation est évaluée dans le shader (§3.10), le processeur ne travaille qu'au
début et à la fin.

### 3.4 Les abonnements : la liaison sans sondage

Une **alimentation** (`Feed`) relie une **source** à une propriété d'un élément :

| Source | Comment le changement arrive | Coût sans changement |
|--------|------------------------------|----------------------|
| un champ d'un composant d'une entité d'un monde **publié** (le monde simulé tel que la piste le publie, en lecture seule, `frame.md` §3.9 ; l'état prédit marqué comme tel, étude §2.12) | `changed_rows(type, version)` sur la copie publiée ; seules les lignes qui ont une alimentation sont lues (index par type, `ecs.md` §3.22.3) | zéro lecture |
| un réglage | l'événement `setting.changed` (`commandes.md` §3.11), émis seulement si la valeur effective change | zéro lecture |
| un document (scène, écran, matière…) | les événements d'édition du document (`scene.md`) | zéro lecture |
| le résultat d'une requête de commande (une liste d'entités, un état de module) | l'abonnement à un sujet d'événements (PIL-12), puis la requête rejouée **à l'événement seulement** | zéro lecture |
| l'horloge de l'interface (un compte à rebours) | une demande d'image datée (`request_at`, `frame.md` amendement 22 point 10) | aucune image avant l'heure |

Une alimentation compare la valeur lue à sa dernière copie et ne salit l'élément que si elle
diffère. **Jamais** une propriété n'est lue chaque image pour savoir si elle a changé (contre
`GUI-F5`, `CL-5`, `CL-6`). La liaison typée avec l'état d'un jeu (barre de vie, munitions), et sa
forme dans le code de jeu, sont à P6b et P7 (`code-de-jeu.md`) : ce design en fixe la mécanique.

### 3.5 Le contrat d'un composant (DEC-265)

Un **composant** est un genre d'élément interactif ou visible écrit **une fois** : un champ de
texte, un champ numérique, un interrupteur, une ligne d'arbre, une liste, un menu. Dans le code, un
composant s'appelle un **contrôle** (`Control`), pour ne pas le confondre avec un composant de l'ECS.
Le contrat reprend la forme que l'aperçu a éprouvée (son en-tête : « `event` rend une intention,
`draw` dessine, l'état vit dans le composant »), en la rendant retenue, mise en page par le moteur
et dessinée par la carte.

**Ce qu'un composant déclare** (une table statique de fonctions, `ControlSpec`, écrite par la
dérivation `#[derive(Control)]` de `t3dd_ui_macros` : aucun générique public entre crates, D14) :

| Partie | Ce qu'elle reçoit | Ce qu'elle rend | Quand elle tourne |
|--------|-------------------|-----------------|-------------------|
| `kind` et `role` | — | un nom stable (`number_field`) et un **rôle** (`field.number`) | une fois, à l'inscription |
| `shape` | — | `Leaf` (il peint) ou `Composite` (il assemble d'autres composants et ne peint rien de lui-même) | une fois |
| état | — | un type d'état, composant de l'ECS sur l'élément (sa valeur, son brouillon, son curseur, son survol) ; jamais de `Rc`, jamais d'`Arc`, des poignées seulement (D1) | créé avec l'élément, en mémoire réservée |
| `measure` (feuille) | les contraintes de la mise en page, ses données, le service de texte | sa taille de contenu | quand son aspect mise en page ou texte est sale |
| `paint` (feuille) | son état, son rectangle placé, ses jetons résolus, un **`Painter`** | des enregistrements d'instance (§3.10) | quand son aspect dessin est sale |
| `compose` (composé) | ses données, un **`Composer`** | ses enfants, par genres de composants inscrits | à la création, et quand ses données structurelles changent |
| `event` | un événement d'interface (§3.7), son état, son rectangle | une **intention** (`Intent`) | à chaque événement routé vers lui |
| `semantics` | son état | rôle, nom, valeur, actions (§3.17) | quand son aspect sens est sale et qu'un client d'assistance est branché |
| `apply` | une valeur venue d'une commande (annuler, rétablir, `ui.element.set`, une alimentation) | — (son état change, ses aspects se salissent) | à l'application |

**L'intention et la commande.** Le composant ne connaît pas la commande : il rend une intention
générique (`Changed`, `Committed`, `Cancelled`, `Pressed`, `Toggled`, `Chosen`, `Opened`,
`Closed`, `Scrolled`, `Edited`, `Submitted`, `Reverted`, `Copy`, `Cut`, `Paste`, `DragStarted`,
`Dropped`) ou une intention propre, numérotée dans sa table. **L'élément** porte, en données, ce que
chaque intention devient : une `CommandRef` (`commandes.md` §3.10 : une constante générée, forcément
inscrite) et un gabarit d'arguments. Un geste continu (glisser un nombre, déplacer un nœud) émet le
début, les mises à jour et la fin d'un **geste** que `commandes.md` fusionne en un pas d'annulation
(charte §5.6, Q-19) : c'est le mécanisme de `commandes.md` (une commande `edit` déclarée
`gesture = "drag"`, son argument `phase` ouvrant, nourrissant et fermant le geste ; `gesture.open` et
`gesture.close` pour un geste fait de plusieurs commandes). L'interface n'a pas d'autre voie
d'écriture (PIL-3).

**La marque avant d'agir** (DEC-270, DEC-274 ; `commandes.md` amendement 43, points 67 et 69). Le
contrôle qui lance une commande lit sa déclaration (`way_back`) dans le registre, comme il lit sa
disponibilité : une commande marquée « ne peut pas être annulée » le montre **avant** d'agir, sur le
contrôle même (son libellé porte la marque, sa bulle dit la raison ; une rangée de menu dessiné ou
natif de même), et le résultat le redit après. Une commande qui fait perdre le travail d'une personne
(`loses_work`) ouvre d'abord la **boîte de confirmation** de `commandes.md` §3.9.2, une surcouche
modale de ce design (§3.15.5), que seule une personne approuve, sur le moment : jamais un agent, jamais
un accord donné à l'avance (DEC-274). Le libellé de la marque est une clé de texte, traduite dans les
quinze langues. Essai `no_way_back_mark_shown_before_acting`.

**Composer, jamais redessiner.** Un composant composé (une ligne de propriété, un champ vecteur fait
de trois champs numériques, un panneau) reçoit un `Composer`, qui ne sait que créer des enfants
**par genre inscrit** et poser leurs règles, jetons, textes, alimentations et intentions. Il n'a pas
de `Painter`. Un panneau de l'éditeur est un composé, ou un document d'écran : **il ne peut donc pas
dessiner un champ à la main**, faute de l'outil qui dessine.

**Comment le design impose « une seule écriture par sorte ».** Six voies permettraient d'écrire une
seconde fois un champ, un bouton, une liste ou une ligne ; chacune est fermée par le code ou par un
contrôle qui fait échouer `tools/check.sh`, et chacune a son essai :

| Voie ouverte | Ce qui la ferme | Essai |
|--------------|-----------------|-------|
| deux genres pour un même rôle, ou un même rôle sous un autre nom (`editor.number_input` à côté de `field.number`) | **une liste fermée des rôles**, déclarée dans un seul fichier (`crates/t3dd_ui/src/control/roles.rs`, une énumération) : `field.text`, `field.number`, `field.vector`, `field.color`, `field.file`, `field.key_capture`, `button`, `button.tool`, `toggle`, `choice.list`, `choice.segmented`, `choice.menu_button`, `choice.combo`, `list.row`, `tree.row`, `table`, `table.head`, `menu`, `tooltip`, `dialog`, `window.floating`, `toast`, `tabs`, `nav.pages`, `section`, `slider`, `slider.span`, `scroll`, `sash`, `progress`, `chip`, `crumbs`, `text.multiline`, `surface.curve`, `surface.graph`, `surface.timeline`, `view`, et les genres primitifs (`text.label`, `box`, `image`, `icon`, `rule`, `spacer`) ; le registre refuse un rôle hors de la liste (`ui.control_role_unknown`) et un second genre sur un rôle pris (`ui.control_role_taken`, avec les deux genres) ; un rôle neuf s'ajoute à cette liste par un amendement de ce design ou de `editeur.md`, donc par une relecture ; une **variante** (un champ de recherche, un nombre à bande d'axe) est un paramètre déclaré du genre (`ControlSpec::variants`), jamais un rôle | `control_role_unknown_refused`, `control_role_taken_refused` |
| une feuille (`Leaf`, qui peint) écrite hors de la crate des composants : dans `t3dd_editor/src/widgets/`, dans un panneau, n'importe où | le contrôle `dev.ui.single_writing` (étape de `tools/check.sh`, lot `ui-modele`) liste toutes les dérivations `Control` du dépôt et **refuse tout `Leaf` hors de deux crates** : `t3dd_ui` (ses genres primitifs et les feuilles des mécanismes du §3.15) et la crate des composants (question 1) ; la liste de ces crates est un seul fichier, lu par le contrôle (`tools/ui-leaf-crates.txt`) ; pour un projet de jeu, l'outil du projet (`project.module.check`) applique la même règle à ses crates, qui ne peuvent inscrire que des rôles `game.*` | `dev.ui.single_writing` échoue sur un `Leaf` d'essai posé dans `t3dd_editor` |
| le préfixe `game.<nom>` pris par une crate du moteur | la dérivation inscrit l'origine du genre (le nom de sa crate, `ControlSpec::origin`) ; le registre refuse `game.*` à un genre venu d'une crate du moteur (préfixe `t3dd_`), et refuse à un genre de jeu tout rôle qui n'est pas `game.*` (`ui.control_role_reserved`) | `game_role_refused_to_engine_crate` |
| un faux bouton ou un faux champ assemblé de primitives (une boîte et un libellé auxquels on lie `Pressed` ou `Changed`), par un composé ou par un document d'écran | les **genres primitifs ne rendent aucune intention** (leur table d'intentions est vide) ; `Composer::on` et la compilation d'un écran refusent de lier une intention qu'un genre ne déclare pas (`ui.intent_not_declared`) ; un composé ne reçoit jamais le pointeur ni une touche brute : son `event` ne voit que les intentions de ses enfants (le pointeur et les touches ne vont qu'aux feuilles) | `primitive_kinds_bind_no_intent`, `composite_gets_no_raw_pointer` |
| le mode immédiat de débogage employé par l'éditeur pour dessiner à la main | `ui_debug` porte la marque `test` (`core.md`) et sa crate est **interdite** comme dépendance de `t3dd_editor` et de la crate des composants : `dev.crate_graph.check` lit une liste d'arêtes refusées (`tools/crates.tsv`, demande 18 à `core.md`) ; le mode immédiat n'écrit que dans sa couche de débogage, jamais dans une racine d'éditeur | `dev.crate_graph.check` échoue sur une dépendance d'essai |
| les traits d'une surface libre dessinés hors du peintre | la surface libre est une **feuille** de `t3dd_ui` (rôles `surface.*`) : ses traits sont des **données** (`StrokeItem` : genre, points, épaisseur, jeton, motif) que le composant lui donne ; seule sa `paint` les trace, par son `Painter` ; aucune autre fonction ne trace un trait | `surface_strokes_only_through_painter` |

Deux règles de plus : `Painter` n'a pas de constructeur public, l'étape le prête à `paint` d'un genre
`Leaf` inscrit et à lui seul (`painter_only_for_registered_leaves`) ; et chaque intention qu'un élément
déclare résout une commande inscrite (`ui_intents_resolve_commands`, le test de parité de
`commandes.md` §3.10). Un composant qui manque se demande : il ne se réécrit pas dans un panneau.

**Ce qui est permis à un jeu.** Un jeu peut écrire ses propres composants (une mini-carte, une
boussole) : il les inscrit avec un rôle à lui (`game.<nom>`), dans ses crates ; les mêmes règles
valent, contrôlées par l'outil du projet.

### 3.6 La mise en page

**Taffy derrière nos types** (T-UI-2, DEC-192). `LayoutRules` est à nous : direction de pile,
retour à la ligne, grille (lignes, colonnes, aires), écarts, alignements, tailles (`Fixed(points)`,
`Share(‰ du parent)`, `Content`, `Fill`), minimum et maximum, rapport, marges et retraits en
**début, fin, haut, bas** (jamais gauche et droite : l'écriture de droite à gauche retourne la
racine sans toucher aux règles, charte §3.3), ancrage libre (ancre du parent, pivot, décalage :
la notion de l'éditeur web, charte §8.1), superposition, défilement, découpe. Une conversion
sans allocation donne le style de Taffy ; changer de bibliothèque ne toucherait que l'adaptateur
(DEC-102, critère réversible).

**Notre stockage, le cache de Taffy.** Taffy est employé par son interface de bas niveau, sur nos
colonnes : les traits de parcours et de mise en page partielle, et le trait de cache, implémentés
sur le monde d'interface ; chaque élément garde son `Cache` de Taffy dans une colonne à lui ; le calcul
passe par `compute_cached_layout` et les fonctions de flexbox, de grille et de bloc (documentation
de `taffy` 0.16.1, lue le 2026-11-30, §8 « État de l'art »). Aucun arbre tenu par Taffy : pas de
second arbre à garder d'accord.

**Les murs de recalcul.** Un élément dont la taille ne dépend pas de son contenu (taille fixe, part
du parent, remplissage d'un conteneur fixe, défilement) est un **mur** : un changement en dessous ne
remonte pas au-dessus. C'est la règle « on ne remonte au parent que si la taille souhaitée change »
(spec §13), rendue **structurelle** : la remontée s'arrête au mur sans même comparer, et une taille
qui ne change pas arrête la remontée avant lui. Une racine entière ne repasse jamais d'un bloc pour
un changement local (contre CL-1).

**En parallèle, et sous budget.** Les murs salis d'une image sont des tâches indépendantes, réparties
sur les workers de l'image (D2) ; deux racines aussi. L'étape a le budget `frame.ui.budget_permille`
(`frame.md`) ; ce qui ne tient pas est repris en tête de l'étape suivante, l'élément garde son ancien
rectangle, et une image de plus est demandée : **l'étape n'attend jamais** (`frame.ui_over_budget`).
`frame.md` §3.17 point 2 envoie ce reste « en tâches de fond » : pour la mise en page, ce serait un
second écrivain du monde d'interface ; l'écart et la précision demandée sont au §13.1 et au §13.5
(demande 25). Les
rectangles sont arrondis au pixel physique au placement (fonction d'arrondi de Taffy), une fois.

**Le texte dans la mise en page.** La mesure d'un texte vient du cache de formage (§3.8) ; un texte
pas encore formé prend une **taille provisoire** (largeur en caractères moyens de sa police, hauteur
d'une ligne) et sera remesuré quand sa forme arrive : pas d'attente, et un saut de taille d'une image
au plus, dit par `ui.text_late` (compté).

### 3.7 Les entrées, le focus, la navigation

**La porte d'interface, au producteur** (demande 1 à `presentation.md`, §13.5). Les anneaux d'entrée
n'ont qu'un lecteur, la frontière du pas (`presentation.md` §3.10) ; attendre cette frontière
ajouterait jusqu'à un pas de retard à chaque clic de l'interface, et ne marcherait pas sur un hôte
sans piste. Ce design demande donc que **chaque producteur** (le fil principal de winit, le fil des
entrées brutes, les gestionnaires de GameController, le fil des manettes, l'injection) **décide avant
d'écrire**, par une **porte**, à qui va chaque enregistrement. La porte est un contrat que déclare
`t3dd_input` (le trait `InputGate`, couche 2) et que le module `ui` réalise et installe (§3.21 : aucune
dépendance vers le haut). Elle ne fait qu'**aiguiller** : c'est toujours le producteur qui écrit, au
moment où il écrit, et rien n'est jamais réécrit, déplacé ni retiré après coup. Ce qu'elle garde de
`presentation.md` (`VALIDÉ`), sans en retirer aucune promesse (DEC-264) :

| Ce que `presentation.md` garantit | Comment cela reste vrai avec la porte |
|-----------------------------------|----------------------------------------|
| un anneau, un écrivain : son producteur (§3.9, `SpscRing`) | le producteur écrit dans l'anneau du jeu, comme aujourd'hui, **ou** dans **son** anneau de l'interface (un `SpscRing` à lui, de `input.ui_ring_records`, que seule l'étape d'interface lit), **ou** dans les deux ; l'étape n'écrit jamais dans un anneau du jeu |
| l'ordre des enregistrements, et la fusion de la frontière (heure, producteur, numéro d'ordre) | chaque enregistrement part d'un seul coup vers sa destination, dans l'ordre où le producteur les écrit ; l'anneau du jeu garde l'ordre des siens ; l'étape fusionne ses propres anneaux par la même règle que la frontière |
| l'injection, à plusieurs écrivains (`BoundedQueue`) | l'injection a deux files : celle du jeu, inchangée, et une **file d'injection de l'interface**, à plusieurs écrivains elle aussi, de la même taille ; le fil qui sert `input.event.simulate` ou `ui.input.simulate` passe par la même porte et pousse dans l'une, l'autre ou les deux (PIL-13) |
| le texte voyage dans un anneau d'octets à part (`input.text_ring_bytes`) | chaque producteur de texte (le fil principal ; l'injection ; les ponts mobiles du lot `ui-plateforme-saisie-mobile`) a aussi un **anneau de texte de l'interface** (`input.ui_text_ring_bytes`) ; un texte routé vers l'interface y est copié, et jamais dans l'anneau de texte du jeu |
| un appui donne un front, jamais deux ; aucune touche ne reste enfoncée (EX-3, EX-14) | **un relâché suit son appui** : la porte envoie le relâché d'une touche, d'un bouton ou d'un doigt là où est allé son appui, lu sur les boutons tenus du jeu (ligne suivante), jamais d'après la prise du moment ; une touche appuyée pendant que l'interface la prenait reste à l'interface jusqu'à son relâché : le jeu ne la voit jamais, même si un menu se ferme entre-temps (aucune touche qui « fuit » vers le jeu quand on valide un dialogue par Entrée) |
| `InputStateBoard` : la lecture du début de l'image et la frontière lisent sans consommer les sommes et les boutons tenus | le tableau gagne, par appareil, les **sommes du jeu** et les **boutons tenus du jeu** : le producteur les avance pour les seuls enregistrements routés vers le jeu, par les mêmes opérations atomiques et la même règle d'écrivain que les sommes et les boutons d'origine (un écrivain pour un appareil réel ; additions et « ou » atomiques pour un appareil injecté) ; la lecture du début de l'image, la frontière et sa resynchronisation après débordement lisent ceux du jeu ; les sommes et les boutons d'origine restent l'état vrai de l'appareil. Glisser un curseur d'interface n'avance donc pas les sommes du jeu, et un appui sur un bouton du HUD n'est pas un bouton tenu pour le jeu (§3.7, « Ce que le jeu ne voit pas ») |
| le rejeu exact (`input_replay_is_exact`), PIL-13 | un rejeu rejoue des **commandes** : celles que la frontière émet pour le jeu, et celles que l'interface émet par les intentions de ses éléments ; les unes et les autres sont relevées et rejouées à l'identique, quel que soit le routage d'origine, et en rejeu les appareils se taisent pour l'interface comme pour le jeu ; aucun enregistrement d'avant la porte n'est relevé. Une suite d'entrées brutes injectée par `ui.input.simulate` passe par la porte : elle est routée de même tant que l'interface affichée est la même, et son option `settle` attend la publication de l'instantané avant chaque événement (essai `simulated_input_routes_like_real`) |
| sans module `ui`, rien ne change | sans `ui`, aucune porte n'est installée : un test de pointeur nul par enregistrement, aucun anneau de plus, et les sommes et boutons du jeu sont ceux de l'appareil (le producteur n'écrit pas deux fois : la lecture du jeu se rabat sur les mots d'origine) |

**Ce que lit la porte : l'instantané de choix**, que l'étape publie (sa forme et son partage sans
verrou ni `unsafe` : §3.22). Pour chaque fenêtre :

| Ce que la porte lit | Ce qu'elle en fait |
|---------------------|--------------------|
| la cellule de la **grille de choix** sous le point (cellules de `ui.hit.cell_px`, chacune la courte liste des éléments qui prennent le pointeur : rectangle, drapeaux, numéro, le plus haut dessiné d'abord) | le premier rectangle qui contient le point est l'**élément sous le pointeur** ; un appui, un relâché, une molette, un toucher sur un élément qui prend le pointeur → interface ; aucun élément, ou une vue dont le propriétaire est le jeu (ci-dessous) → jeu ; une cellule pleine (§3.22) → interface, qui fait le choix exact elle-même |
| l'élément sous le pointeur au dernier mouvement (gardé dans la **mémoire de porte** du producteur, à lui seul) | un mouvement qui reste sur le même élément → rien pour l'interface, **sauf** si cet élément demande les mouvements (`moves = over`, ci-dessous) ; un mouvement qui change d'élément → interface **seulement si l'un des deux est sensible au pointeur** (un style de survol, une bulle, une forme de curseur à lui, ou la demande des mouvements), et alors une demande d'image ; sinon rien, et aucune image (une rangée de liste n'a pas de survol) |
| la **prise du pointeur** (capture d'un glisser de curseur ou de nombre, session de glisser, surcouche modale) | tout le pointeur → interface, mouvements relatifs compris ; les sommes du jeu n'avancent pas |
| la **prise du clavier** de chaque joueur : la table des touches que prend la portée focalisée (toutes, pour un champ de texte ou une surcouche modale ; ses raccourcis et ses touches de navigation, pour une autre portée), plus les raccourcis marqués `global` | une touche prise → interface ; une touche que la portée ne prend pas → jeu, **décidé à l'écriture** et jamais rendu plus tard ; le texte suit la même règle |
| la portée de manette d'un joueur (un menu de jeu ouvert) | ses boutons de navigation → interface ; les autres → jeu |
| la dernière position du curseur de la fenêtre, publiée par le fil principal (un mot atomique par fenêtre, deux `f32`, demande 1) | la position d'un appui venu d'un autre producteur que la position : sous Windows et Apple, les boutons viennent des entrées brutes ou de GameController et la position de winit (`presentation.md` §3.9) ; la porte de ces producteurs lit ce mot, jamais une position qu'elle déduirait |

Le pointeur immobile ne produit rien ; un pointeur qui traverse une zone sans effet coûte **une
lecture de cellule par événement**, sur le fil du producteur, sans écriture ni image (EX-11, contre
`GUI-F6` et CL-14). La cible d'un appui est l'élément **affiché** sous le pointeur, donc celui de la
dernière image présentée, ce qui est ce que voit la personne (INV-4 de la spec, assumé). Une entrée
simulée (`input.event.simulate`, `ui.input.simulate`) passe par la même porte (PIL-13).

**La course, et ce qu'elle coûte.** L'instantané est celui de la dernière publication. Un événement qui
change une prise (Échap ferme un menu, Tab déplace le focus, un relâché finit une capture) ne la
change pour la porte qu'à la publication suivante : l'étape la publie **dès la sous-étape 1** (§5),
sans attendre la mise en page, donc au plus une image plus tard. Un enregistrement écrit dans cet
intervalle va où disait l'instantané. Une touche ainsi donnée à l'interface, que l'interface ne prend
plus, **n'est pas rendue au jeu** (ce serait un second écrivain de l'anneau du jeu, ou un ordre
brisé) : elle est abandonnée et comptée (`ui.input_unclaimed`) ; et parce qu'un relâché suit son appui,
aucune touche ne reste enfoncée, d'un côté ni de l'autre. C'est un écart déclaré (§13.1) : borné aux
entrées d'une image au plus, compté, jamais un front double ni une touche collée.

**Ce que le jeu ne voit pas, et les vues 3D.** La règle, écrite une fois :
ce que la porte donne à l'interface n'atteint jamais le jeu, ni par son anneau, ni par ses sommes, ni
par ses boutons tenus ; essais `ui_drag_does_not_move_game_camera` (un glisser de curseur d'interface
pendant qu'une commande de caméra lit le mouvement de la souris : la caméra ne bouge pas) et
`hud_press_is_not_a_game_press`. `Interaction` porte deux réglages d'entrée par élément :

- `moves` : `none` (défaut : l'interface ne voit que l'entrée et la sortie du pointeur), `over` (chaque
  mouvement sur l'élément va à l'interface, avec une demande d'image : une surface libre dont les
  câbles, les clés de courbe et les ports se survolent, alors que ce sont des traits et non des
  éléments ; une ligne de temps dont la tête suit le pointeur ; une vue de l'éditeur dont les poignées
  d'un manipulateur s'allument au survol, T-EDI-7), `captured` (seulement pendant une prise). Une
  surface libre qui demande `over` fait son propre choix sous le pointeur par son index spatial
  (§3.15.2) ; l'étape ne lit, pour le survol, que le dernier mouvement de chaque pointeur d'une image
  (les mouvements intermédiaires ne servent qu'au glisser), et les demandes d'image se fondent en une
  par image (`ImageRequestHandle`) : une souris à 8 000 Hz sur une surface ne coûte qu'une image par
  image affichée ;
- pour un élément `View` (une vue 3D posée dans l'interface), `input_owner` : `ui` (la vue de
  l'éditeur : caméra, sélection et manipulateurs sont des outils de l'éditeur, joués par ses commandes ;
  défaut d'une vue posée par un composant de l'éditeur) ou `game` (l'image d'un jeu montrée dans
  l'interface, et toute vue d'un jeu : sous elle, le pointeur va au jeu comme hors de l'interface ;
  défaut d'une vue d'un jeu) ; une vue `game` qui a le focus (on a cliqué dedans) laisse le clavier au
  jeu : sa table de touches prises est vide. Le propriétaire se change par `ui.element.prop.set`
  (`input_owner`). Les entrées de l'éditeur vers sa vue suivent ainsi le même chemin que tout autre
  élément ; ce que l'éditeur en fait (navigation, manipulateurs, choix par le tampon de visibilité)
  est à `editeur.md`.

**Le routage, dans l'étape.** Les événements des anneaux de l'interface sont lus dans l'ordre de la
fusion, puis routés : capture d'abord, puis surcouche modale, puis le chemin sous le pointeur (de la
feuille vers la racine, chaque composant pouvant répondre « pris » par son intention) ; touches et
texte au focus du joueur, puis aux raccourcis de la portée (ci-dessous). Une touche que ni le focus ni
la portée n'emploient (la course ci-dessus) est abandonnée et comptée, jamais réécrite pour le jeu.
Les rappels des composants tournent ici, jamais dans la peinture (INV-9). La capture et le chemin sous
le pointeur sont écrits au lot `ui-entrees` ; la surcouche modale et la session de glisser s'y
branchent par deux points d'accroche du routage, remplis par leurs lots (§14).

**Le focus, par joueur** (`commandes.md` §3.18.2) : chaque joueur local a son élément focalisé, sa
portée et son historique (retour au précédent à la fermeture d'un menu). L'ordre de tabulation est
l'ordre du lien ordonné dans la portée, déterministe ; une portée modale le garde en boucle (piège
de focus d'un dialogue, charte §4.12).

**La navigation à la manette et aux flèches** (T-UI-9, EX-13, Q-11) : d'abord les **arêtes
explicites** de l'élément (`nav.up`, `nav.down`, `nav.start`, `nav.end`, par chemin stable), puis la
**recherche spatiale** sur les rectangles placés de la portée : candidats dans le demi-plan de la
direction, score = distance sur l'axe + `ui.nav.cross_axis_weight_permille` / 1 000 × écart sur l'autre axe, égalité
départagée par l'ordre du lien ; retour au début en fin de liste si la portée le dit. Même placement
que le dessin, aucun arrangement refait (EX-11). Répétition à la tenue : `ui.nav.repeat_delay_ms`,
`ui.nav.repeat_ms`. Sélection initiale à l'ouverture d'un menu (XAG 112).

**Les gestes**, reconnus dans l'étape à partir de l'heure des enregistrements : clic, double clic
(`ui.pointer.double_ms`, lu du système quand il le donne), appui long (menu contextuel au toucher),
glisser après `ui.pointer.drag_threshold_px`, défilement par la molette (lignes ou pixels selon
l'appareil), défilement au doigt avec inertie (`ui.scroll.inertia_*`), pincement (zoom d'une surface
libre), pivot. Une inertie en cours tient une **activité de sortie** (`OutputActivity`, `frame.md`
amendement 22 point 3) jusqu'à l'arrêt, puis la rend : aucune image après.

**Les raccourcis** (charte §5.4, Q-18) : une table de données (`ShortcutTable`), chord → commande,
avec une **portée** (globale, une sorte de panneau, un champ de saisie), chargée et vérifiée hors de
l'image : deux liaisons en conflit dans une même portée sont refusées au chargement en nommant les
deux (`ui.shortcut_conflict`), comme les lignes de la carte d'entrées (`presentation.md` §3.10), et
un raccourci réservé par le système est signalé. `Mod` vaut ⌘ sous Apple et Ctrl ailleurs, une seule
touche logique. Un champ de saisie focalisé absorbe les touches, sauf les liaisons marquées
`global` ou `from_field`. La touche affichée dans une bulle ou un menu est lue de cette table,
jamais écrite à la main. Les liaisons par défaut de l'éditeur sont à `editeur.md` ; la
personnalisation passe par `ui.shortcut.set` (portée `user`).

**Le texte et la méthode de saisie.** Quand un champ de texte prend le focus, l'étape demande à la
fenêtre d'allumer la saisie de texte et lui donne la **zone du curseur** (le rectangle du caret, pour
placer la fenêtre de candidats) ; elle l'éteint quand il le perd (`window.ime_default` éteint par
défaut dans un jeu, `presentation.md` §3.9). Le texte en composition (préédition) arrive avec sa
plage de curseur et s'affiche souligné dans le champ ; le texte validé remplace la sélection (§3.15.3).
Sous iOS et Android, ces deux voies passent par le lot `ui-plateforme-saisie-mobile` (§14), qui écrit
les chemins natifs que `presentation.md` a laissés à P3b.

**Le presse-papiers** (demandé par `presentation.md` §13.6). Jamais sur le fil de l'image : lire ou
écrire le presse-papiers peut attendre le système (sous X11, le propriétaire de la sélection répond
quand il veut). Un **service du presse-papiers** tourne sur une tâche de fond (bande `Deferred`) :
« copier » lui remet le texte (copié dans un tampon réservé) et l'étape continue ; « coller » lui
demande le texte, qui revient **une image plus tard** comme un événement de l'anneau de l'interface,
adressé au champ qui l'a demandé (s'il a perdu le focus entre-temps, le collage est abandonné et
compté). Formats : texte en P3b ; les images et les formats propres au moteur (un nœud de graphe
copié) passent en interne sans le système ; le format du système pour eux est la question 11.

**Le curseur** est celui du système (`presentation.md` §3.18 : aucune image de retard) : l'élément
sous le pointeur dit sa forme (`Interaction.cursor`), l'étape la pose par `window.set` seulement
quand elle change.

**Les minuteries** (délai d'une bulle, clignotement du caret, survol qui ouvre un dossier après
600 ms, notification qui se ferme) sont des **demandes d'image datées** (`request_at`) : aucune image
avant l'heure, une image à l'heure, rien si la minuterie est annulée avant. Le caret clignote à
`ui.caret.blink_ms` (lu du système ; 0 = fixe ; fixe aussi quand `ui_access.reduce_motion` est vrai)
et seul son enregistrement change, dans la couche vivante (§3.11).

### 3.8 Le texte, les polices, les glyphes, les icônes, les messages

**La pile** (T-UI-3, DEC-192) : Parley pour la mise en lignes, le bidirectionnel, la sélection et
l'édition ; Fontique pour les polices du système et le repli écriture par écriture ; HarfRust pour
la mise en forme (ligatures, arabe lié, signes de la dévanagari) ; Skrifa pour les contours, calés
sur la grille ; ICU4X pour la segmentation, le bidirectionnel et les pluriels. Tout cela vit dans
`t3dd_ui_text`, derrière nos types (`TextService`, `ShapeKey`, `ShapedText`, `GlyphKey`) : le reste du
moteur ne nomme aucun type de Parley (DEC-102, réversible).

**Les polices.** Chargées hors de l'image, à la préparation du module et à la demande d'un repli :
la lecture d'un fichier de police est une tâche de fond (D13). Deux sources : les polices du
**système** (Fontique les énumère par CoreText, DirectWrite, fontconfig, le dossier du système
d'Android ; l'éditeur ne livre aucune police, comme l'éditeur web, charte §2.6) et un **jeu minimal
livré** avec un jeu, pour les plateformes où le repli du système manque ou trompe (consoles,
Android ; étude §2.3) : son choix et ses licences sont la question 9. Une écriture qui n'a pas
encore sa police chargée se forme avec ce qui est là, puis se reforme quand la police arrive
(`ui.text_late`, compté) : jamais d'attente.

**Formé une fois, gardé par contenu** (EX-9, contre `GUI-F13`). La clé de forme (`ShapeKey`) est
l'empreinte du texte (comparé ensuite en entier, sans allocation, comme l'aperçu le fait déjà), du
style résolu (police, taille en pixels physiques, graisse, axes de variation, chasse, chiffres
tabulaires, casse), de la langue, et, pour un texte qui revient à la ligne, de la largeur offerte
arrondie au pixel. Un texte sur une ligne se forme **sans** largeur : sa coupe avec points de
suspension se fait à la peinture, entre deux grappes de caractères (au début pour un chemin, charte
§2.6). Le cache est borné en octets (`ui.text.cache_bytes`) ; une entrée tenue par un élément vivant
(un compte par entrée, tenu à la création et à la destruction des éléments, sans `Rc`) n'est jamais
rendue ; les autres partent par ancienneté.

**Le formage sur tâches de fond.** À chaque étape, un petit budget de formage immédiat
(`ui.text.sync_budget_us`) sert les textes neufs et courts, pour qu'un libellé qui apparaît soit lisible
à la même image ; le reste part en tâches de la bande `Deferred` (`ordonnanceur.md`), dont l'étape
suivante prend les résultats. Un changement de langue ou d'échelle de texte reforme **en étalant**
sur plusieurs images (étude §2.12, niveau 5) : l'ancien texte reste affiché jusque-là (contre CL-9).

**Les glyphes : deux chemins** (T-UI-4, DEC-191).

| Chemin | Quand | Comment |
|--------|-------|---------|
| **atlas calé sur la grille** | un texte droit (ni tourné, ni en perspective, ni zoomé en continu) dont la taille en pixels physiques est au plus `ui.text.atlas_max_px` | contours de Skrifa calés sur la grille de pixels (léger : hauteurs et fûts verticaux sur la grille, chasse inchangée, le réglage que l'aperçu emploie déjà), tracés en couverture sur 8 bits **sur une tâche de fond**, à `ui.text.subpixel_steps` positions horizontales par pixel ; niveaux de gris par défaut, sous-pixels LCD en option (`ui.text.lcd`, brevets ClearType échus, étude §2.4) ; emoji en couleur dans une page RVBA |
| **courbes exactes** (méthode Slug : brevet US 10,373,352 versé au domaine public le 2026-03-17, shaders de référence publiés sous licence MIT ; nos shaders écrits d'après l'algorithme) | grandes tailles, texte tourné, en perspective, zoomé (surface libre, §3.15.2), panneaux du monde (P6b), animation d'échelle ; **et tout glyphe pas encore dans l'atlas** | contours en courbes du second degré (une cubique se coupe en quadratiques à la tolérance `ui.curves.cubic_tolerance_units`), rangés en **bandes** horizontales et verticales (au plus `ui.curves.max_bands`) dans un tampon de la carte ; le shader de fragments compte la couverture exacte par les courbes de sa bande ; **dilatation dynamique** d'un demi-pixel dans le shader de sommets (petites tailles, perspective) ; emoji en couleur par couches empilées (étude §2.4) |

La frontière entre les deux chemins (`ui.text.atlas_max_px`) et le gain réel de l'atlas sur les
courbes aux petites tailles se tranchent par `prep-ui-texte` (§13.2) ; si les courbes seules suffisent,
un seul chemin reste et l'atlas sort (DEC-191).

**L'atlas en pages, jamais vidé d'un coup** (contre `GUI-F9`, CL-8). L'atlas est un tableau de pages
(`ui.atlas.page_px`, règle lue sur la carte : la plus grande taille de texture admise, bornée ;
`ui.atlas.pages_max`) ; un glyphe y prend une place par un rangement en étagères. Chaque page note la
dernière image où l'un de ses glyphes a servi. Pleine, la page la **moins récemment servie** et non
servie depuis `ui.atlas.keep_ms` millisecondes est rendue et réemployée ; ses glyphes encore demandés
plus tard se retracent en tâche de fond et se dessinent en courbes d'ici là. Aucun élément n'est
invalidé : les tuiles déjà tracées gardent leurs pixels (§3.11). Une pression sur l'atlas
(`ui.atlas_pressure`) se compte et se dit.

**Les icônes sont des glyphes** (T-UI-5, charte §2.9, Q-9) : un jeu d'icônes est une table de
contours (tracés pleins à partir de données de chemin, ou faits de nos formes : traits, arcs,
anneaux, boîtes, comme les icônes de l'aperçu), rangés dans le même magasin de courbes que les
lettres ; une icône prend les deux mêmes chemins (atlas net aux cinq tailles de la charte à l'échelle
de l'écran, courbes exactes au-delà). Sa teinte (repos, survol, domaine, statut) est un jeton,
appliqué dans le shader : une icône n'est tracée qu'une fois quelle que soit sa couleur. Le jeu
d'icônes lui-même (ses dessins, leur licence) est à `editeur.md`.

**Les messages** (T-UI-10, charte §6, Q-15). Aucun texte d'interface en dur : un élément porte une
clé (`text_key`, `scene.md` §3.22.2), résolue par le service de messages (Fluent derrière nos types,
pluriels et formats par ICU4X ; MessageFormat 2 plus tard sans toucher aux écrans) dans la langue de
la racine. Les quinze langues de la charte, l'arabe de droite à gauche, la langue de référence
française, un chargement par langue à la demande (hors de l'image). Une **pseudo-langue** (textes
allongés de `ui.locale.pseudo_growth_permille`, accents, droite à gauche forcée) sert le contrôle
automatique : chaque écran d'exemple passe sans texte coupé ni texte resté en dur (essai
`pseudo_locale_every_screen`). Un texte qui vient des données (un nom d'entité) n'est pas une clé : il
est marqué comme donnée, jamais traduit.

### 3.9 Les styles par jetons, les thèmes, les densités

**Un jeton est un réglage** (règle n°4, DEC-019, DEC-081). Chaque valeur de la charte devient un
réglage déclaré, dont le **défaut est la valeur de la charte** (sa provenance : Trillion3D, T3D-9) :
les couleurs de surface, de texte, d'accent et d'états, les teintes de domaine, les axes, par thème
(`ui.theme.dark.*`, `ui.theme.light.*`) ; les gabarits par densité (`ui.metric.comfortable.*`,
`ui.metric.compact.*`) ; les rayons, les bordures, les ombres ; les styles de texte (taille, graisse,
famille, casse, interlettrage, chiffres tabulaires) ; les durées de mouvement. Le thème actif, la
densité, l'accent personnel et l'échelle de texte sont de portée **utilisateur** (EX-35 de la
charte ; `reglages.md`), le reste de portée projet. Le détail est au §9, « Réglages ».

**Les éléments nomment des jetons, jamais des valeurs.** Un élément porte des numéros de jetons
(`TokenId`, 16 bits) ; les couleurs résolues vivent dans une **palette** (un petit tampon de la carte,
une entrée par jeton) que le shader lit. Changer de thème ou d'accent, c'est réécrire la palette
(quelques kilo-octets) et retracer les tuiles : **aucun élément n'est relu ni repeint sur le
processeur**. Un accent choisi par l'utilisateur recalcule ses dérivés (encre, contenu, survol) par
la règle de contraste de la charte §2.3 (blanc dessus au moins 4,5:1, trait au moins 3:1), écrite une
fois (`derive_accent`). Une densité change les gabarits, donc la mise en page des racines, étalée.

**Les états ne bougent rien.** Le style d'un état (repos, survol, appui, focus visible, choisi,
refusé) ne porte que des jetons de **peinture** (couleur, opacité, teinte d'icône) : le type
`StateStyle` n'a aucun champ de taille, de marge ni de police. Un survol ne peut donc salir que le
dessin (contre CL-2).

**Contrastes contrôlés.** Les paires que la charte mesure (texte sur panneau, `muted` sur châssis,
blanc sur accent, glyphe de domaine sur panneau…) se déclarent avec leur minimum ; l'essai
`theme_contrasts_meet_minimums` les vérifie pour chaque thème, et `ui.check.access` (§9) les revérifie
sur la palette effective, accent personnel compris (charte Q-26). Deux thèmes à fort contraste
(`contrast_dark`, `contrast_light`, au moins 7:1 pour le texte, XAG 102) existent comme mécanisme ;
leurs valeurs sont à `editeur.md` (la charte n'en a pas).

### 3.10 Le dessin : des instances calculées dans le shader

**Un enregistrement d'instance par primitive**, de 64 octets (`UI_INSTANCE_BYTES`, constante de
format), écrit par `paint` dans la plage de l'élément (`PaintRange`), sans sommet généré sur le
processeur (Q-5, contre spec §10 : 4 à 16 sommets par rectangle) :

| Champ | Octets | Contenu |
|-------|-------:|---------|
| rectangle | 16 | position et taille, en pixels de la couche |
| genre, drapeaux, découpe | 4 | le genre (8 bits), des drapeaux (8 bits), l'indice de découpe (16 bits) |
| peinture A, B | 8 | deux couleurs : numéro de jeton de la palette, ou couleur sRVBA directe (drapeau) |
| rayons | 8 | quatre rayons d'angle, en seizièmes de pixel |
| paramètres | 16 | propres au genre (ci-dessous) |
| animation | 4 | indice dans la table des animations de peinture, 0 sans animation |
| réserve | 8 | genre étendu, numéro d'image d'une vue |

| Genre | Ce que calcule le shader | Paramètres |
|-------|--------------------------|------------|
| `Box` | rectangle arrondi plein, bordure, dégradé, par distance signée, couverture analytique d'un pixel | épaisseur de bordure, indice de dégradé |
| `Shadow` | ombre d'un rectangle arrondi, flou gaussien approché sous forme close (pas de passe de flou) | rayon de flou, décalage |
| `AtlasGlyph` | un glyphe de l'atlas, teinté | page, coin et taille dans la page |
| `CurveGlyph` | un glyphe en courbes exactes (§3.8) | décalage de ses bandes dans le magasin de courbes, échelle |
| `Image` | une image, avec étirement en neuf parties, ajustement, teinte | **indice de liaison** de la texture (`gpu.md` §3.7 : liaison unique), coins de texture, encarts |
| `Stroke` | segment, courbe du second degré, arc, avec épaisseur, extrémités et pointillé (les « fourmis » de sélection, les câbles d'un graphe, une courbe d'animation) | points de contrôle (demi-flottants), épaisseur, motif du pointillé |
| `View` | l'image d'une vue 3D ou d'une surface partagée, **lue à la composition** (§3.11), jamais tracée dans une tuile | numéro de vue |
| `Backdrop` | le flou de ce qui est dessous (les barres posées sur la vue, charte §2.8), **à la composition** | rayon de flou |

**Aucun lot cassé par une texture ou une découpe** (contre `GUI-F10`, CL-11 à CL-13). Les images se
nomment par leur indice de liaison : deux images différentes voisines sont dans le même dessin. La
découpe est un **rectangle arrondi** évalué dans le shader de fragments (la table des découpes d'une
couche, l'indice dans l'instance ; deux découpes arrondies imbriquées au plus, `UI_CLIP_CHAIN_MAX`,
les autres réduites à leur intersection au placement) : ni ciseau qui casse le lot, ni pochoir, ni
passe de plus. Il n'y a pas de couches de dessin numérotées : l'ordre est celui de la plage, dans
l'ordre du lien ordonné.

**Les images de l'interface, et leur raccord en P4** (brief de P3b : « le socle charge ses polices et
ses images sans [le pipeline d'assets] ; le raccord se fait en P4, et le design dit où »). Un élément
nomme une image par un `ImageRef`, que résout le module `t3dd_ui::image`, et le genre `Image` reçoit
son indice de liaison :

| Source | En P3b | En P4 |
|--------|--------|-------|
| une texture du moteur déjà faite (l'image d'une vue, une texture de `gpu.md`) | `ImageRef::Bound(BindIndex)` | inchangé |
| des pixels donnés par le code ou par un outil (une vignette faite par l'éditeur, une capture, un dégradé d'un sélecteur de couleur) | `ImageRef::Pixels(UiImageId)` : `UiImages::register` reçoit des pixels déjà décodés (RVBA 8 bits, sa taille), les copie hors de l'image dans une texture par `t3dd_ui_draw` ; **aucun décodage de fichier dans ce design**, donc aucune bibliothèque d'images à télécharger | inchangé |
| un asset du projet (l'image d'un menu de jeu, la vignette d'un asset) | absent : un document d'écran qui nomme un asset est gardé, l'élément montre sa couleur de jeton de repli (`image_missing`) et `ui.status` le dit | **le raccord** : `ImageRef::Asset(AssetId)`, résolu par une demande de résidence au système d'assets (couche 3, sous `t3dd_ui` : une dépendance vers le bas), **sans attendre** : tant que l'image n'est pas là, l'élément montre son repli, puis l'arrivée salit son seul dessin ; le module d'assets de P4 n'a rien à connaître de l'interface |

**La durée de vie d'une image** (INV-10 de la spec). Une texture nommée par l'interface est tenue par
un compte : un par élément qui la nomme, tenu à la création et à la destruction (sans `Rc`). Une tuile
déjà tracée garde ses pixels et ne tient pas l'image ; la couche vivante, qui retrace à chaque image,
la tient par ses éléments. Quand le compte tombe à zéro, l'image est rendue **après le compteur** de
`gpu.md` §3.12 : la carte ne la libère qu'une fois finie la dernière image en vol qui la lisait. Essai
`image_freed_after_last_image_in_flight`.

**Les animations de peinture** (étude §2.6) : couleur, opacité, décalage, échelle, entre deux
valeurs, depuis une heure, sur une durée, selon une courbe à nous ; évaluées **dans le shader** à
partir de l'heure de l'image. Le processeur ne travaille qu'au début et à la fin ; pendant
l'animation, l'élément est dans la couche vivante et sa racine tient une activité de sortie (des
images, sans calcul). `ui_access.reduce_motion` ramène toute durée à zéro. Les animations de mise en
page sont rares, bornées, comptées au budget de l'étape. Une animation naît de trois façons, et
toutes passent par la même table : posée par la peinture d'un composant (`Painter::animate`, un
survol qui fond) ; **déclarée en données** sur l'élément, dans son document d'écran (`Animations` :
propriété, valeurs, durée, courbe, et son déclencheur, l'ouverture de l'écran, un état, ou une
commande) ; ou **jouée par commande** (`ui.animation.play`, `ui.animation.stop`). Toute animation en
cours se lit par `ui.animation.list` (§9).

**L'opacité d'un groupe.** Une opacité posée sur un élément multiplie celle de ses descendants (exact
quand ils ne se chevauchent pas) ; un élément marqué `opacity_group` se trace dans une couche à lui,
composée avec son opacité (exact toujours, une couche de plus).

**Le dessinateur de référence, sur le processeur** (EX-15). Les mêmes huit genres, tracés en pixels
par le processeur à partir des mêmes enregistrements : le code de dessin de l'aperçu (formes par
distance signée, couverture des glyphes, ombres) en devient la base (§3.16). Il sert : aux captures
sans carte graphique (`ui.capture`, CI, agents) ; aux essais d'or, qui comparent la carte au
dessinateur de référence à une tolérance près (`gpu_matches_reference_within_tolerance`) ; et, si le
mainteneur le choisit (question 4), à montrer l'éditeur avant que nos shaders se compilent. Il ne
trace, lui aussi, que les tuiles abîmées. Dans ce dernier cas, son image arrive à l'écran par le
chemin `copy` de `presentation.md` (le chemin `compose` attend `shaders-et-pipelines.md`), et aucune
vue 3D ne se compose d'ici là.

### 3.11 La couche gardée : tuiles, couche vivante, composition

C'est le point que l'étude laissait au banc `prep-ui-couche` (instances retracées chaque image contre
texture d'interface gardée). Ce design prend **les deux, chacun là où il gagne** (DEC-102), et fait
de la règle de choix un réglage (`ui.layer.mode`) que le banc fixera (§13.2).

**Des couches.** Chaque racine a une couche de base ; chaque conteneur qui défile et dont le contenu
dépasse sa vue a **sa couche**, dans l'espace de son contenu ; chaque surcouche (menu, bulle,
dialogue) a la sienne ; un élément marqué `opacity_group` aussi ; et chaque racine a une **couche
vivante**.

**Des tuiles gardées.** Une couche est découpée en tuiles carrées (`ui.tiles.px`), allouées à la
demande dans des pages de la carte (sRVBA sur 8 bits, alpha prémultiplié ; `ui.tiles.format` permet
un format flottant pour une interface qui montre des couleurs hors du sRVB). Une tuile vide n'a pas
de mémoire ; une tuile entièrement couverte d'une seule couleur opaque est une **tuile pleine** : une
couleur, sans pixels (l'idée des « tuiles claires » de WebRender, §8). Quand un élément change, sa
**région abîmée** (ancienne boîte ∪ nouvelle boîte) marque les tuiles touchées ; seules celles-là se
retracent, avec les instances qui les touchent (une grille de répartition des instances par tuile,
tenue au placement), **un dessin par page de tuiles touchée**. Un défilement change le décalage de la
couche à la composition et ne trace que les tuiles qui entrent en vue (les rangées liées au passage,
§3.15.1) : défiler une liste de cent mille lignes ne retrace pas la liste. Les tuiles hors de vue
au-delà de `ui.tiles.keep_margin` sont rendues ; la mémoire des tuiles a un plafond
(`ui.tiles.budget_bytes`, règle sur la taille des fenêtres), au-delà les moins récemment vues partent.

**La couche vivante.** Un élément qui change à `ui.live.promote_images` images de suite, qui est
animé, qui suit le pointeur (fantôme d'un glisser, caret, rectangle de sélection), ou qu'on fait
glisser et zoomer (surface libre pendant le geste, §3.15.2) passe dans la couche vivante : ses
instances sont tracées **directement à la composition**, à chaque image tant qu'il y est, sans passer
par une tuile. Immobile depuis `ui.live.demote_images` images, il retourne dans sa couche, tracé une
fois dans ses tuiles. Ce retour **ne demande aucune image** : il se fait dans une image qui a lieu
pour une autre raison ; au repos, rien n'a lieu, et l'élément attend dans la couche vivante sans rien
coûter. Ce qui bouge sans arrêt ne coûte donc jamais deux tracés, et ce qui ne bouge
plus ne coûte plus rien.

**La composition.** L'interface donne à la passe finale de la fenêtre une **liste de composition**
(`FinalComposeList`, un contrat que déclare `t3dd_present`, §3.21, et que `t3dd_ui_draw` remplit) :
dans l'ordre, les vues (genre `View` : l'image d'une vue 3D, dans son rectangle,
avec sa découpe), les couches (leurs tuiles non vides, avec décalage, découpe et opacité), la couche
vivante (ses plages d'instances), les flous de fond. La passe finale (`presentation.md` §3.13, chemin
`compose` de `gpu.md` §3.20) les compose **à la résolution de l'écran, après la mise à l'échelle de la
scène**, en convertissant le sRVB de l'interface en lumière linéaire et en le posant au **blanc de
papier** en HDR (T-UI-5, T-LAT-12 ; contre une interface rendue à la résolution interne). Ce que la
passe finale doit accepter pour cela est demandé à `presentation.md` et à `image-finale.md` (§13.5).

**La vue 3D ne fait rien redessiner** (DEC-039, `EDT-F3`). Les tuiles ont un trou transparent là où
est une vue ; quand seule la vue change, le moteur de rendu demande une image de la fenêtre,
l'**étape d'interface ne tourne pas** (aucun aspect sale), aucune tuile n'est retracée, et la
composition relit les tuiles et la nouvelle image de la vue, sans copie. Le coût de l'interface
pendant ce temps est la lecture de ses tuiles non vides par la passe finale, que celle-ci fait de
toute façon pour présenter.

**La règle par défaut** (`ui.layer.mode = auto`, hypothèse prise sans le banc) : tuiles pour tout ce
qui est immobile, couche vivante pour ce qui bouge, comme ci-dessus. `tiles` garde tout en tuiles,
même ce qui bouge ; `live` n'a aucune tuile et retrace toutes les instances à chaque image où quelque
chose change (rien au repos) : c'est le repli pour une machine à très peu de mémoire. Le banc
`prep-ui-couche` mesure les trois sur un HUD clairsemé, un menu plein, l'éditeur, en 1080p et en 4K,
temps de carte, écriture mémoire et énergie par image (T-CPU-22).

### 3.12 Le repos et le réveil

L'étape d'interface d'une racine ne tourne qu'à une image demandée, et seulement si elle a du
travail : un événement dans l'anneau de l'interface (la porte a demandé l'image), une alimentation
dont la source a émis (un réglage, un document, une publication du monde où un type alimenté a
changé : un test de version par type alimenté, jamais une lecture de ligne), une minuterie échue
(demande datée), une animation ou une inertie en cours (activité tenue), une entrée de racine
changée (taille, échelle, écran, thème, langue), une forme de texte ou un glyphe arrivé d'une tâche.
Sans rien de cela : **aucun nœud de l'étape n'est lancé, aucune image n'est demandée** par
l'interface, et la sortie reste au repos (`frame.output.redraw = on_demand`, défaut de tout hôte,
`frame.md` amendement 22). Pour une racine qui a du travail, seuls les aspects marqués sont relus.
Essais : `ui_at_rest_runs_nothing` (dix secondes, aucune image, aucun passage de l'étape),
`pointer_over_dead_zone_requests_nothing`, `view_only_change_runs_no_ui_stage`.

### 3.13 Module au choix ou socle (DEC-101)

| Module | Crates | Pris par défaut dans un nouveau projet ? | Pris mais éteint | Non pris |
|--------|--------|:---:|-------------------|----------|
| `ui` | `t3dd_ui`, `t3dd_ui_draw`, `t3dd_ui_macros` (construction) | **oui** : presque tout jeu a un menu, et l'éditeur en est fait ; un jeu sans interface le retire (`project.module.suggest` le dit quand aucune scène n'ouvre d'écran) | aucun écran ouvert : aucun nœud lancé, aucune mémoire de carte (les pages, palettes et tampons naissent à la première racine), un test atomique par image | ses commandes `ui.*` et ses réglages n'existent pas (`module_absent`) ; un écran nommé par une scène est gardé et non projeté (`scene.md`) |
| `ui_text` | `t3dd_ui_text` | oui, avec `ui`, qui le demande | aucun formage, aucune police chargée tant qu'aucun texte n'est affiché | `ui` ne se prend pas sans lui |
| `ui_access` | `t3dd_ui_access` | **oui** (DEC-192 : accessibilité par défaut ; XAG ; la directive européenne pour les services d'achat et de discussion d'un jeu, étude §2.8) | aucun arbre accessible tant qu'aucune technologie d'assistance n'est branchée ; l'adaptateur du système existe (un objet par fenêtre) ; `prep-ui-a11y` mesure ce coût | aucun arbre ; les réglages `ui_access.*` gardent leur défaut |
| `ui_debug` | `t3dd_ui_debug` | non : marque `test` (`core.md`) | rien | absent du jeu livré en production |
| `ui_vector` | `t3dd_ui_vector` | non, P8 | — | — |

Les parties que surtout l'éditeur emploie (rangées virtuelles, surface libre, édition en plusieurs
lignes, glisser-déposer) sont dans `t3dd_ui` mais **sans système ordonnancé** tant qu'aucun élément ne
les emploie (EX-16, Q-13) ; leur poids dans un jeu livré se mesure par `bench/build-application`,
avec et sans (§12) ; s'il compte, elles passent derrière des options de la crate, sans toucher au
contrat.

### 3.14 L'interface dans le monde et le multijoueur : les points d'accroche (P6b)

Une racine peut avoir pour sortie un **panneau du monde** (T-UI-11) : même arbre, mêmes instances,
mêmes shaders ; trois modes au choix par panneau, que P6b écrit : texture rafraîchie seulement quand
une tuile de sa couche est abîmée (c'est le mécanisme du §3.11, la texture du panneau étant sa couche
de base), courbes exactes directes dans la scène (texte et icônes en perspective, dilatation
dynamique), couche du compositeur en réalité virtuelle. Coût nul tant que rien ne change (EX-12,
contre `GUI-F8` et CL-16). Les entrées d'un panneau du monde (visée, rayon, main) arrivent par la même
porte avec une position dans l'espace du panneau (P6b).

Le multijoueur (DEC-136) : l'interface lit des vues **en lecture seule** de l'état publié ou prédit
(§3.4) et n'agit que par des commandes datées et attribuées au joueur, comme toute entrée ; aucun
élément, focus ni minuterie n'entre dans la photo du monde ni dans le retour en arrière. Écran
partagé : une racine par joueur, un focus par joueur, des réglages `ui_access.*` par profil.

### 3.15 Ce qu'il faut aux grands composants

Les grands composants de l'éditeur (inventaire du 2026-11-30, branche `apercu/texte` à `dfc3c7a9` :
G1 texte sur plusieurs lignes, G2 sélecteur de fichiers et de dossiers, G3 menu de valeurs en grille,
G4 éditeur de courbes, G5 ligne de temps, G6 graphe de nœuds, G7 éditeur de code) s'écrivent dans
`editeur.md`. Deux corrections à l'inventaire : **G3** est, d'après la charte (§4.6) et l'éditeur web,
un **menu** de valeurs numériques rangées en grille (pas d'aimantation, divisions, vitesses), pas une
table éditable ; la **table de données éditable** reste un composant à nommer par `editeur.md`. **G2**
ne choisit plus sur le disque : ce choix-là est la boîte de fichiers du système (§3.15.7) ; il reste un
**choix dans le projet** (un asset, un dossier du projet), dessiné par nous. Ils reposent sur **six
mécanismes communs** de `t3dd_ui`, écrits une fois ; aucun grand composant ne réécrit le sien.

| Mécanisme | Sert à |
|-----------|--------|
| rangées virtuelles (§3.15.1) | G2, G7, la table de données ; arbre de scène, navigateur, listes, tables, menus longs |
| surface libre (§3.15.2) | G4, G5, G6 ; page zoomable de l'éditeur d'interface (charte Q-23) |
| texte en plusieurs lignes (§3.15.3) | G1, G7 ; champs JSON, messages |
| glisser-déposer (§3.15.4) | arbre de scène, navigateur, champ de fichier, vue 3D, onglets, rail de panneaux, G5, G6 |
| surcouches et leur pile (§3.15.5) ; menu de l'application déclaré au système (§3.15.6) | menus, bulles, dialogues, notifications, sélecteurs, G2, G3 (un menu dont les rangées sont posées en grille par la mise en page) |
| boîtes de fichiers du système (§3.15.7) | ouvrir et enregistrer un projet, importer, exporter, choisir un dossier sur le disque |

#### 3.15.1 Les rangées virtuelles : seules les lignes en vue coûtent

Un élément `RowWindow` (une dimension) ou `CellWindow` (deux dimensions) est un conteneur qui
défile, alimenté par une **source de rangées** (`RowSource`, trait objet fourni par le composant) :
le nombre de rangées, la clé stable de la rangée i, sa hauteur (fixe, ou mesurée), et le
**remplissage** d'une rangée recyclée par les données de la rangée i (un appel qui pose valeurs,
textes et états sur des éléments déjà créés). Ce qui en découle :

- **seules les rangées en vue, plus `ui.rows.overscan` de chaque côté, ont des éléments** ; ces
  éléments sont créés une fois (un réservoir à la taille de la vue) et **recyclés** par clé au
  défilement : aucune création, aucune destruction, aucune allocation en défilant (contre CL-15, qui
  régénère sur drapeau et taille) ;
- hauteurs fixes : position d'une rangée en O(1) ; hauteurs variables : un **arbre de sommes
  préfixes** (arbre de Fenwick) de flottants, mis à jour en O(log n) quand une rangée est mesurée, et
  qui trouve la rangée d'un décalage en O(log n) ; une rangée pas encore mesurée prend une hauteur
  estimée (`ui.rows.estimate`), corrigée sans saut visible (l'ancre de défilement est la première
  rangée en vue, pas un nombre de pixels) ;
- la **sélection** se tient par clés (stable quand on trie ou filtre), avec ancre, plage, ajout
  (Maj, `Mod`), et clavier (flèches, page, début, fin, recherche en tapant les premières lettres) ;
  la ligne choisie est le jeton `accent_soft` quand la liste a le focus, gris sinon (charte, P3b
  « ligne choisie ») ; une ligne de liste n'a pas de survol (charte §4.7) ;
- un **arbre** est une source dont les rangées sont les nœuds dépliés, aplatis par la source à partir
  d'un ensemble de clés dépliées : déplier un nœud insère ses enfants sans toucher aux autres ;
- une **grille** (`CellWindow`) virtualise lignes et colonnes, avec largeurs de colonnes par sommes
  préfixes, en-têtes de lignes et de colonnes figés, cellule courante, et l'édition d'une cellule par
  un composant d'édition posé dessus pendant l'édition (la table de données éditable, que
  `editeur.md` nommera ; ce n'est pas G3, voir §3.15) ;
- le conteneur est une **couche** à tuiles dans l'espace de son contenu (§3.11) : défiler change un
  décalage, trace seulement les tuiles qui entrent ;
- le **défilement** : molette, barre (le composant de barre de défilement de l'aperçu), doigt avec
  inertie, glisser près d'un bord pendant un glisser-déposer, « amener en vue » une clé
  (`ui.element.scroll`), têtes collantes de sections.

**Comment la liste apprend que ses données changent, sans jamais les relire.** La source ne se
sonde pas : `RowWindow` ne relit `count()` ni aucune rangée à chaque image. Le composant qui tient la
source pose sur l'élément une **alimentation** (§3.4 : un sujet d'événements, un document, un réglage,
un champ publié) ; quand elle émet, le composant traduit l'événement en **changement de rangées**
(`RowChange`) qu'il remet à la liste, à la sous-étape 2 : `Count(n)` (le compte seul), `Changed(clés)`
(ces rangées seules sont à remplir de nouveau), `Inserted { at, n }`, `Removed { at, n }`, `Moved
{ from, to, n }`, `Reset` (tout, après un tri ou un filtre). La liste ne relit alors que ce que le
changement nomme et qui est en vue : une rangée changée hors de vue ne coûte rien (sa hauteur seule
est marquée à remesurer si elle est variable) ; une insertion décale l'arbre des sommes préfixes en
O(log n) et garde l'ancre de défilement. Un tri ou un filtre long se fait dans un travail de fond de
la source, qui finit par un `Reset` et le nouveau compte. Essais
`row_source_change_reads_only_changed_rows` (une source de 10⁵ rangées dont 3 changent, dont une en
vue : un seul remplissage) et `row_window_reads_nothing_without_change`.

Mémoire : O(rangées en vue) éléments, plus 4 octets par rangée pour les hauteurs variables ; cent
mille lignes coûtent 400 Kio de hauteurs et le prix d'une vue.

#### 3.15.2 La surface libre : zoom, défilement, dessin libre

Un élément `FreeSurface` porte un **espace de contenu** et une **transformation de vue** (décalage en
`f64`, zoom borné par `ui.surface.zoom_min` et `ui.surface.zoom_max`, zoom séparé par axe pour une
ligne de temps), réglée par la molette, le pincement, le glisser du bouton du milieu ou de la barre
d'espace tenue, et les touches de zoom de la charte (⌘= ⌘- ⌘0 ⌘1, une barre de zoom commune, charte
§4.15 ; le pincement zoome la surface sous le pointeur, à la même vitesse partout, charte règle 10).
Son contenu est fait de deux sortes d'objets :

- des **sous-arbres d'interface** placés dans l'espace du contenu (un nœud de graphe est un composant
  composé, mis en page par Taffy dans son repère à lui, posé par la surface) : tout ce que sait faire
  l'interface (texte, champs, ports, survol) marche dans un nœud ;
- des **traits** (genre `Stroke` : câbles en courbes, courbes d'animation, grille, tête de lecture,
  rectangle de sélection en pointillé).

Un **index spatial** (grille de cellules de l'espace du contenu, `ui.surface.cell`) sert à ne
dessiner que ce qui est en vue, à choisir sous le pointeur et à sélectionner par rectangle : 10⁴
nœuds ne coûtent que ceux qu'on voit (étude éditeur, `prep-editeur-graphe`). Le texte d'une surface
zoomée passe par les **courbes exactes** (§3.8) ; sous `ui.surface.text_min_px`, un composant peut
dire de remplacer son texte par une barre (niveau de détail du composant). **Pendant un geste**
(défiler, zoomer), la surface est dans la couche vivante et la transformation est **une constante du
shader** : déplacer la vue coûte une écriture par image, aucun calcul par objet. **Au repos**, elle
est retracée dans ses tuiles à son zoom final. Une **mini-carte** est une seconde vue des mêmes
instances avec une autre transformation : aucune mémoire de plus. Une surface peut porter une
racine d'interface entière (la page zoomable de l'éditeur d'interface de jeu, charte Q-23), mise en
page par le même solveur que le jeu. L'évaluation d'une courbe affichée est la fonction du moteur
(étude éditeur §2.12) : c'est au composant de courbes de l'appeler ; la surface ne fait que tracer.

#### 3.15.3 Le texte en plusieurs lignes, la sélection, la saisie composée, la droite à gauche

**Un champ** (une ligne ou un petit texte en plusieurs lignes) tient un **brouillon** (`TextDraft`)
bâti sur l'éditeur de texte simple de Parley (`PlainEditor`, lu le 2026-11-30 sur `parley` 0.13.0) :
déplacements par grappe en ordre **visuel** (droite à gauche compris), par mot, par ligne visuelle et
par ligne dure, sélection au clic, double clic (mot), triple clic (ligne), Maj + clic, sélection
tout, suppression par grappe et par mot, **texte en composition** de la méthode de saisie (début,
mise à jour avec sa plage de curseur, validation, abandon), insertion qui remplace la sélection.
L'annulation des frappes reste **locale au champ** pendant l'édition ; la validation (Entrée, perte
du focus) émet **une** commande, donc un seul pas d'annulation (charte §5.6 : une frappe prolongée =
un pas). Le texte vit dans une mémoire réservée à la création du champ (`ui.edit.reserve_bytes`) ;
la dépasser double la réserve, compte (`ui.edit_grow`) et ne se produit qu'à une frappe, jamais à une
image sans frappe (C-2). Un champ secret dessine des points et refuse la copie.

**Un grand texte** (G7 éditeur de code, un JSON de plusieurs milliers de lignes) tient un **document
de texte** (`TextDocument`) : un tableau de paragraphes (lignes dures), chacun sa mise en lignes par
Parley, **virtualisé comme des rangées** (§3.15.1 : seuls les paragraphes en vue sont mis en lignes et
peints), avec des **plages de style** fournies du dehors (une coloration syntaxique écrite par
l'éditeur de code, jamais par ce socle), une gouttière (numéros de ligne) et une sélection qui
traverse les paragraphes (curseur de Parley dans un paragraphe, position de paragraphe au-dessus).
Une frappe ne remet en lignes que son paragraphe.

Le texte édité se lit et s'écrit par commande (`ui.element.get`, `ui.element.set`), et ses propriétés
d'accessibilité (valeur, sélection, plages) passent à l'arbre accessible quand il est construit
(§3.17).

#### 3.15.4 Le glisser-déposer : entre panneaux, entre fenêtres, depuis le système

Une **session de glisser** (`DragSession`, une par pointeur) naît d'une intention `DragStarted` d'un
composant, après le seuil `ui.pointer.drag_threshold_px` :

- sa **charge** est typée : une sorte (`NameId` : `asset`, `entity`, `tree.rows`, `panel`, `os.files`…)
  et une petite liste de poignées, de clés ou de chemins, dans un tampon réservé ; les opérations
  permises (déplacer, copier, lier) ;
- son **fantôme** est une copie, dans la couche vivante, des instances de la source à 40 % (le jeton
  réglage `ui.drag.ghost_opacity_permille`, charte §5.5), ou un composant fantôme que la source déclare ;
- une **zone de dépôt** est une donnée de l'élément (`Interaction.drop_zone` : sortes acceptées,
  zones « avant, dans, après » d'une rangée) ; au survol, l'élément reçoit l'intention de survol et
  montre l'acceptation (contour accent), le refus (contour danger) ou rien, et le filet d'insertion
  de 2 px dans un arbre (charte §5.5) ; un dossier replié survolé `ui.drag.open_delay_ms` s'ouvre
  (demande d'image datée) ; près du bord d'un conteneur qui défile, la liste défile
  (`ui.drag.edge`, `ui.drag.edge_speed`) ;
- le dépôt est une intention `Dropped` sur la cible, qui devient **une** commande, donc un pas
  d'annulation ; si la cible a disparu entre-temps, le dépôt est refusé et le journal le dit
  (charte §5.5).

**Entre fenêtres** : la session vit dans le monde d'interface, qui couvre toutes les fenêtres ; quand
le pointeur quitte une fenêtre pendant un glisser, ses positions sont ramenées à l'espace de l'écran
puis à la racine de la fenêtre survolée, par les positions des fenêtres que `presentation.md` tient.
Là où le système ne donne pas de positions globales (Wayland), le glisser entre fenêtres est **bloqué
et visible** (DEC-142), dit par `ui.drag.cross_window` dans `ui.status`.

**Depuis le système** (fichiers déposés depuis le bureau, charte §5.5, Q-10) : winit donne les
fichiers survolés et déposés ; ce design demande à `presentation.md` de les écrire comme
enregistrements (le chemin dans l'anneau de texte, §13.5) ; la porte les donne à l'interface, qui
ouvre une session de sorte `os.files` et la dépose sur l'élément sous la dernière position connue du
pointeur. **Vers le système** (glisser un asset sur le bureau) : winit ne le porte pas ; le chemin
natif de chaque plateforme est à écrire dans les crates-frontière de `presentation.md` ; c'est la
question 11 (P3b ou P8) ; d'ici là, bloqué et visible.

#### 3.15.5 Les surcouches : menus, bulles, dialogues, notifications, et leur pile

Chaque racine a une **pile de surcouches** (`OverlayStack`) : menus et sous-menus (un niveau, charte
§4.10), volets posés à côté d'un élément, bulles d'aide, dialogues modaux, notifications, fantôme de
glisser. Chaque surcouche est une sous-racine avec sa couche, au-dessus de l'arbre principal, dans
l'ordre de la pile.

- **Placement** (`place_floating`) : un rectangle d'ancrage, des côtés préférés et un alignement ; le
  solveur retourne la surcouche de l'autre côté quand la place manque, la glisse pour qu'elle reste
  dans la fenêtre, borne sa hauteur à la place restante et la fait défiler dedans (charte : volet qui
  « s'ouvre de l'autre côté », « défile au lieu de sortir de la fenêtre ») ; calculé à la mise en page,
  sans allocation. Un menu reste dans sa fenêtre en P3b : une surcouche qui déborde de la fenêtre
  comme un menu du système demande une fenêtre du système à elle, plus tard (P8), bloqué d'ici là.
- **Fermeture légère** : un appui hors des surcouches non modales les ferme (de la plus haute à celle
  qui contient l'appui) ; Échap ferme la plus haute ; un défilement ferme les bulles ; un dialogue
  modal garde le focus en boucle et pose un voile (jeton `scrim`).
- **Focus** : un menu prend le focus du joueur qui l'a ouvert et le rend à l'ouvrant à la fermeture
  (charte §4.12).
- **La bulle d'aide** : une seule par fenêtre (charte §4.14) ; elle s'ouvre après `ui.tooltip.delay_ms`
  (demande d'image datée, aucune image avant), laisse `ui.tooltip.grace_ms` au pointeur pour la
  traverser, se ferme à Échap, au défilement, et dès qu'une autre cible à bulle est atteinte ; un
  élément **refusé** garde sa bulle (`Availability::Refused`, qui dit quoi activer, charte règle 9 et
  Q-21) ; un élément **inerte** n'en a pas.
- **Le modèle de menu unique** (`MenuModel`) : des rangées en données (commande, coche, choix
  exclusif, sous-menu, titre de groupe, séparateur), dont le libellé, l'aide, le raccourci (lu de la
  table des raccourcis), la **grisure avec sa raison** (lue de la disponibilité de la commande,
  `commandes.md` §3.10) et la **marque « ne peut pas être annulée »** de sa commande (§3.5) viennent
  du registre ; les menus contextuels et les listes dessinés dans la
  fenêtre, et le menu de l'application donné au système (§3.15.6), lisent le même modèle : une seule
  définition (charte EX-31).
- **Les notifications** s'empilent (une pile par racine, `ui.toast.max`), chacune avec sa durée
  (`ui.toast.duration_ms`, demande datée) et son statut (jetons de statut, l'encre seule).

#### 3.15.6 Le menu de l'application est le menu du système

**La règle** (consigne du mainteneur, dite deux fois le 2026-11-30 : « attention on a un menu de
l'OS », « attention au header de l'app le menu doit etre native » ; « sur chaque système » est la
**lecture de l'agent qui conduit**, consignée en DEC-272, que le mainteneur n'a pas contredite quand
elle lui a été dite, et qui remplace la phrase de `P3b-premier-editeur.md` laissant les menus « dans
la ligne haute de la fenêtre » sous Windows et Linux) : le menu de l'application est **le menu natif
du système, sur chaque système**, et **ce système d'interface ne dessine jamais de barre de menus**.
De la même veine : ce que la fenêtre du système offre déjà (boutons de fenêtre, plein écran,
déplacement et redimensionnement par le cadre) ne se redessine pas ; `t3dd_ui` n'a ni composant ni
rôle pour cela (le registre des rôles n'a pas de rôle « barre de menus » ni « boutons de fenêtre »,
donc aucun composant ne peut le prendre). Les **menus contextuels**, les menus sous un bouton, les
listes surgissantes et les menus de panneau restent dessinés par nous (§3.15.5).

**Ce que fait ce design : il déclare.** Le menu de l'application est un `MenuModel` de portée
« application » : des titres (Fichier, Édition…, par clés de texte), leurs rangées (commande, coche,
choix exclusif, un niveau de sous-menu, séparateur, titre de groupe), le raccourci de chaque rangée
(lu de la table des raccourcis, §3.7), et son état (coché, grisé avec sa raison, caché quand son
module est éteint). Chaque rangée a un **identifiant stable** et est liée à une **commande** (parité :
`app_menu_rows_resolve_commands`). Quand l'état change (une commande devient disponible, une coche
bascule, la langue change, un module s'éteint), l'étape calcule une **différence** (rangées changées
seulement) et la remet au pont par une file sans attente ; aucune reconstruction du menu entier, aucune
écriture quand rien ne change. Quand la personne choisit une rangée, le pont écrit un enregistrement
« rangée de menu choisie » (identifiant) dans l'anneau de l'interface ; l'étape le résout en **la même
commande** qu'un raccourci, un bouton ou un agent : un seul chemin.

**Où vit le pont : `presentation.md`** (module `window`, qui possède le fil principal, les fenêtres
natives et les crates-frontière de chaque système). Ce n'est ni ce design (qui ne nomme aucun type
natif) ni `editeur.md` (qui écrit seulement **le contenu** des menus de l'éditeur, en données). Un jeu
peut déclarer un menu d'application de la même façon (rare : un jeu en plein écran n'en a pas). La
demande exacte est la 23 du §13.5. Ce que le pont demande, plateforme par plateforme :

| Système | Menu natif | Ce que le pont fait | Ce qui reste à vérifier ou à mesurer |
|---------|------------|---------------------|--------------------------------------|
| macOS | la barre de menus du système (`NSMenu` de l'application) | crée et met à jour les menus et rangées sur le fil principal ; le **menu de l'application** (À propos, Réglages, Masquer, Quitter) et les menus Fenêtre et Aide aux places que le système attend ; chaque rangée porte son équivalent clavier, et **l'accord d'une rangée du menu est servi par le menu** (la table des raccourcis le marque « servi par le système » pour qu'il ne parte pas deux fois) ; l'aide d'une rangée devient sa bulle du système | `[à vérifier]` : l'ordre dans lequel AppKit sert un équivalent clavier avant que la vue de winit reçoive la touche ; l'appel par `objc2-app-kit` (frontière Apple existante, ou une bibliothèque sûre, ci-dessous) |
| Windows | la barre de menus native de la fenêtre (menus de Win32 posés sur la fenêtre) | crée les menus, les pose sur chaque fenêtre qui en a, met à jour coches et grisures, reçoit le choix d'une rangée par le crochet de messages de la boucle de winit (`with_msg_hook` sous Windows) sans sous-classer la fenêtre ; le raccourci s'écrit à droite du libellé ; aucune table d'accélérateurs du système (nos raccourcis passent par la porte) | la barre de menus de Win32 **ne suit pas le thème sombre par une interface documentée** : Microsoft documente la barre de titre sombre (l'attribut de fenêtre du gestionnaire de fenêtres de bureau, page « Support Dark and Light themes in Win32 apps », Microsoft Learn, consultée le 2026-11-30), pas la barre de menus ; les applications qui l'assombrissent passent par des fonctions non documentées de la bibliothèque des thèmes, appelées par leur numéro (wxWidgets, contribution de 2025 sur le rendu sombre des menus ; la bibliothèque `darkmodelib`) : elle reste donc **claire sur un éditeur sombre**, sauf choix contraire du mainteneur (**question 3**) ; `[à vérifier]` : qu'une version de Windows 11 de 2026 l'assombrisse d'elle-même ; les menus de Win32 n'ont pas de bulle pour une rangée grisée : sa raison se lit par `ui.menu.get` ; les touches d'accès (Alt + lettre soulignée) sont à décider par `editeur.md` |
| Linux | le menu global du bureau là où il existe (protocole de menus par D-Bus, exporté en Rust sûr par `zbus` : KDE Plasma et les bureaux qui le portent) | exporte le modèle et ses différences sur le bus, reçoit les choix | **GNOME n'a pas de menu global** : là, aucune barre native n'existe ; la capacité `[app_menu]` est **bloquée et visible** ; que faire alors est la **question 10** ; `[à vérifier]` : le protocole lu par chaque bureau, sous X11 et Wayland |
| iOS, iPadOS | menu du système d'iPadOS (barre de menus avec clavier, `UIMenuBuilder`) | même modèle | `[à vérifier]` ; P8 au plus tôt |
| Android, consoles | aucun menu d'application | — | sans objet |
| sans fenêtre | aucun | le modèle se lit et se joue par commandes (`ui.menu.get`, `ui.menu.choose`) | — |

**Une bibliothèque à chercher d'abord** (DEC-083, avant d'écrire des appels natifs) : `muda`
(MIT OR Apache-2.0, employée avec winit par Tauri) fait des menus natifs sous Windows et macOS ;
`[à vérifier]` : sa version, si sa pose sur une fenêtre Windows est elle-même marquée `unsafe`, et sa
voie Linux, qui demande une fenêtre GTK (inutilisable avec une fenêtre de winit). Le lot du pont
(`presentation.md`) la compare aux appels dans `t3dd_win32_bridge` et `t3dd_apple_bridge`, et écrit
le dossier.

**L'en-tête de la fenêtre de l'éditeur** : sous macOS, le contenu peut s'étendre sous la barre de
titre transparente en gardant les boutons de fenêtre du système (la ligne haute de la charte, P3b
« Ligne haute sous macOS : boutons de fenêtre à gauche, aucun menu ») ; sous Windows et Linux, la barre
de titre et ses boutons sont ceux du système, la barre de menus native dessous. **Une exception, dite
et non cachée** : sous Wayland, un serveur qui ne dessine pas les cadres des fenêtres (GNOME, qui
n'offre pas le protocole des décorations côté serveur) laisse au programme le dessin de sa barre de
titre ; winit la dessine alors lui-même, par une petite bibliothèque, `[à vérifier : dans winit 0.30.13,
le nom de cette bibliothèque, son allure et ses réglages]`. Ce n'est pas un dessin de ce système
d'interface, ni un menu : c'est la barre du système de fenêtres là où le système n'en fournit pas ; la
capacité `[os_decorations]` le dit dans `ui.status`. Ce que l'en-tête de l'éditeur place à côté
(projet, scène, lecture du moteur) est à `editeur.md` ; la façon d'étendre le contenu sous la barre de
titre est à `presentation.md` (même demande 23).

#### 3.15.7 Les boîtes de fichiers du système : ouvrir, enregistrer, choisir un dossier

**La règle** (le mainteneur, le 2026-11-30 : ce que le système offre déjà ne se redessine pas ; la
même veine que DEC-272) : ouvrir un projet ou un fichier, enregistrer sous un nom, importer, exporter,
choisir un dossier **sur le disque**, c'est la **boîte de fichiers du système**, jamais une boîte
dessinée par nous. Le sélecteur de dossiers en colonnes de l'éditeur web existe parce qu'un navigateur
n'en offre pas (une limite du web, T3D-3) : il ne se transpose pas.

**Ce qui reste dessiné par nous**, parce que ce n'est pas une boîte du système : choisir **dans le
projet** (un asset pour un champ de fichier, un dossier du projet pour y ranger), c'est le navigateur
de contenu et le champ de fichier, qui montrent les assets du projet avec leurs vignettes, leurs
sortes et leurs filtres, ce que la boîte du système ne sait pas faire ; c'est ce que G2 devient (§3.15).
Un jeu n'ouvre pas de boîte de fichiers : ses parties enregistrées se choisissent dans ses propres
écrans.

**Ce que fait ce design : il demande.** Une boîte de fichiers est une commande
(`ui.file_dialog.open`, §9) : genre (un fichier, plusieurs, enregistrer, un dossier), fenêtre parente,
titre par clé de texte, filtres, dossier de départ, nom proposé, et surtout **la commande qui reçoit la
réponse** (par exemple `project.open` avec le chemin). La demande, traduite en `FileDialogRequest`
(§3.21), part par la file des demandes du fil principal, sans attendre ; la boîte s'ouvre ; **l'image
continue** (aucune attente sur le fil de l'image, D13) ; la réponse revient comme un enregistrement de
l'interface (« boîte répondue », les chemins dans son anneau de texte), et l'étape joue la commande de
réponse, comme si une personne l'avait tapée : une seule voie pour une personne, un agent, un essai. Un
agent n'a pas besoin de la boîte : il appelle `project.open` avec un chemin.

**Où vit le pont : `presentation.md`** (module `window`, à côté du pont du menu, demande 24), pour la
même raison que le menu : c'est lui qui tient le fil principal et les crates-frontière.

| Système | Boîte du système | Comment elle s'ouvre sans bloquer l'image | Reste à vérifier |
|---------|------------------|--------------------------------------------|------------------|
| macOS | le panneau d'ouverture et le panneau d'enregistrement d'AppKit, en feuille attachée à la fenêtre | sur le fil principal, servie par la boucle du système ; le fil de présentation continue | `[à vérifier]` : que la feuille, servie par la boucle de winit, ne retient pas ses événements (lot du pont) |
| Windows | la boîte de fichiers commune du système (interfaces d'ouverture et d'enregistrement de fichiers, choix de dossier par une option de la même boîte), fenêtre parente donnée | sur un fil à elle, qui ne sert que la boîte ; la fenêtre parente reste vivante | `[à vérifier]` : que `rfd` 0.18.0 ouvre sa boîte asynchrone sur un fil à elle sous Windows |
| Linux | le portail de choix de fichiers du bureau (D-Bus), qui montre la boîte de GNOME ou de KDE selon le bureau | une demande sur le bus, une réponse plus tard | le portail doit être installé ; `rfd` le parle par la bibliothèque D-Bus du système et se rabat sur le programme `zenity` s'il manque (documentation de `rfd` 0.18.0, lue le 2026-11-30) ; un bureau sans portail : capacité bloquée et dite |
| iPadOS, iOS | le sélecteur de documents d'UIKit | le même chemin, plus tard (P8) | `[à vérifier]` |
| Android | le sélecteur du système (accès au stockage) | le même chemin, plus tard (P8) | `[à vérifier]` |
| consoles, sans fenêtre | aucune | `ui.file_dialog.open` refusé avec sa raison ; un chemin se donne par commande | — |

**Aucune question au mainteneur sur ce point** : il a déjà tranché (ce que le système offre ne se
redessine pas) ; ce qui reste est technique (la bibliothèque, choisie au lot du pont par son dossier
DEC-083).

### 3.16 La frontière avec `editeur.md`, et ce que devient le code de l'aperçu

**Ce que ce design fixe, ce qu'il laisse.**

| Ce design (`interface-de-jeu.md`, `t3dd_ui*`) | `editeur.md` (`t3dd_editor`, et la crate des composants : question 5) |
|-----------------------------------------------|------------------------------------------------------------------------|
| le contrat d'un composant, le registre des rôles, le contrôle « une seule écriture » | chaque composant : bouton, champ de texte, champ numérique, vecteur, couleur, fichier, curseur, choix, menu dessiné, onglets, sections, ligne de propriété, ligne d'arbre, table, barre d'outils, état vide, notification, bulle, dialogue, fenêtre de réglages ; et les grands G1 à G7 |
| les cinq mécanismes des grands (§3.15) | l'usage qu'en fait chaque grand ; la coloration du code, l'évaluation des courbes, le modèle du graphe |
| le modèle d'écran, la mise en page, le texte, les entrées, le focus, les raccourcis (le mécanisme), le dessin, la couche gardée, les surcouches, l'accessibilité, les jetons (le mécanisme et les défauts de la charte) | les panneaux, la disposition ancrable et sa mémoire, les rails, les zones, les fenêtres détachées, les raccourcis par défaut, le contenu des menus de l'application (en données ; le pont natif est à `presentation.md`), les menus de l'éditeur, le jeu d'icônes, les thèmes à fort contraste (valeurs), les formulaires tirés des schémas (réflexion, réglages) |
| les commandes `ui.*` et les réglages `ui.*` | les commandes de l'éditeur (`editor.*`) et ses réglages |

**Ce que devient le code de l'aperçu** (`examples/p2-apercu`, relu le 2026-11-30 sur la branche
`apercu/premiere-fenetre` à sa tête `ef428199`, celle dont le mainteneur a accepté la base (DEC-265,
au commit `6097f23a`), qui contient toute la branche des composants `apercu/texte` jusqu'à sa tête
`dfc3c7a9` ; les fichiers des composants sont sous `src/widgets/`, les autres sous `src/`). « Gardé » :
la logique passe telle quelle, sous nos types ; « adapté » : la logique reste, son branchement change ;
« réécrit » : la fonction reste, le code change ; « hors de ce design » : un autre design le reprend.
Pour chaque composant, **le dessin et la place sont réécrits** dans tous les cas : seuls son
comportement, son état et ses essais passent.

| Code de l'aperçu | Devient | Où | Pourquoi |
|------------------|---------|----|----------|
| la forme commune d'un composant (`widgets.rs` : état dans le composant, `event` → intention, `draw`) | **gardée**, c'est le contrat du §3.5 ; `draw(rect)` devient `paint(Painter)` et `measure` | `t3dd_ui::control` | la forme a été éprouvée par une cinquantaine de composants et 157 essais verts (inventaire, `dfc3c7a9`) |
| `Intent`, `Cursor`, `Mods`, `Key` | **gardés** (`Intent` gagne `Paste`, `DragStarted`, `Dropped`, les intentions propres) | `t3dd_ui::control`, `t3dd_ui::input` | mêmes notions |
| `Event` (pixels, clavier, texte, `Tick`) | **adapté** : `UiEvent` lu de l'anneau de l'interface, positions en points de la racine, joueur, appareil, heure ; `Tick` remplacé par les minuteries datées | `t3dd_ui::input` | l'heure vient des enregistrements ; aucune image pour le temps qui passe |
| `Rect` | **adapté** : le rectangle de `t3dd_math` (s'il manque, demandé à `core.md`, §13.5) | — | les maths viennent de `t3dd_math` (DEC-072) |
| `Look` (dans `widgets.rs` : une structure de valeurs de style passée à chaque dessin) | **réécrit** : les jetons du §3.9 (réglages), résolus en palette et en gabarits ; **ses valeurs restent les défauts** | `t3dd_ui::theme`, réglages `ui.theme.*`, `ui.metric.*` | rien en dur ; un thème change sans repeindre |
| `theme.rs`, et les constantes « Default (setting) » des composants | **réécrit en réglages**, valeurs gardées | idem | DEC-236 |
| `Small` (texte sur la pile pour un nombre) | **gardé** | `t3dd_ui_text` | aucune allocation pour un nombre affiché |
| comportements des petits et moyens composants, sous `widgets/` : `button`, `chip` (pastille et étiquette), `tick`, `choice`, `palette`, `crumbs`, `progress`, `empty`, `section`, `property`, `setting`, `select`, `menu_button`, `combo` (champ qui propose), `asset`, `color`, `number`, `vector`, `slider` (et sa plage à deux poignées), `tabs` (onglets, et la liste de pages à deux niveaux), `sash`, `toolbar`, `tile`, `tree` (la rangée), `field`, `capture` (capture d'un raccourci), `browser_bar` (barre d'une collection), `category` (panneau à catégories cherché), `form` (formulaire tiré d'un schéma), `model` (choix d'un modèle), `monitor` (cadre d'un moniteur), `name` (nom d'un document et sa marque « non enregistré »), `waiting` (groupe grisé avec sa raison) | **gardés** pour leur `event` et leur état ; **dessin réécrit** en appels au `Painter` (boîtes, texte, icônes, traits) ; **placement réécrit** : le rectangle donné à la main devient des `LayoutRules` et une `measure` ; deux gestes que la charte rapporte au moteur étudié sont **signalés à la porte** (question 6) : glisser la valeur sur le champ numérique lui-même (`number`) et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier (`asset`) | crate des composants (question 5), par `editeur.md` | la logique est juste et essayée ; le dessin par pixels et la place à la main ne le sont plus |
| `widgets/pointer.rs` (le pointeur sur une partie d'un contrôle : dessus, appuyé, relâché dessus) | **adapté** : devient l'aide de survol et d'appui que l'étape donne à `event` d'une feuille, écrite une fois | `t3dd_ui::input` | un seul calcul du survol, celui de la grille de choix |
| `widgets/drop.rs` (zone de dépôt : contour à l'accent ou au danger, relâché qui dépose, dossier replié qui s'ouvre après un repos, place d'un dépôt sur une rangée) | **adapté** : la zone devient une donnée de l'élément (`Interaction.drop_zone`) servie par la session de glisser (§3.15.4) ; ses retours (contour, filet, ouverture après `ui.drag.open_delay_ms`) restent ceux qu'il dessine, par le `Painter` | `t3dd_ui::drag` ; son dessin dans la crate des composants | une session commune à toute zone de dépôt, entre panneaux et entre fenêtres |
| `widgets/menu.rs` (la liste flottante) | **adapté** : ses rangées, ses colonnes de coche et d'icône, son clavier gardés ; son ouverture et son placement passent par la pile de surcouches et `place_floating` | `t3dd_ui::overlay` + composant menu | une pile et un placement communs à toute surcouche |
| `widgets/tooltip.rs`, `toast.rs`, `dialog.rs`, `window.rs` (fenêtre flottante, et la place de contrôles dans sa barre) | **adaptés** : surcouches, demandes datées pour les délais, voile et piège de focus de la pile | idem | même raison |
| `widgets/scroll.rs` (`Rows` : lignes d'une hauteur, en vue ; `Scroller`, la découpe autour d'une liste qui défile), l'arbre virtualisé de `widgets/tree.rs` (`ScrolledTree`, `Branches`) et le calcul « lignes en vue » de `widgets/table.rs` | **réécrits** en rangées virtuelles (§3.15.1 : hauteurs variables, recyclage, sélection par clés, changements annoncés, couche à tuiles) ; **la barre de défilement gardée** comme composant ; la découpe devient la découpe arrondie du shader (§3.10) | `t3dd_ui::rows` | des hauteurs fixes et un tracé de toutes les lignes en vue à chaque image ne tiennent pas cent mille lignes au repos |
| `widgets/edit.rs` (une ligne éditée dans une mémoire réservée) | **réécrit** sur le brouillon de Parley (§3.15.3 : saisie composée, droite à gauche, plusieurs lignes) ; **ses essais gardés** comme essais d'acceptation | `t3dd_ui::edit` | la saisie composée et l'ordre visuel manquent |
| `widgets/paint.rs` (formes par distance signée, ombres, voile, gris, sur le processeur) | **gardé comme dessinateur de référence** (§3.10) ; ses formules **réécrites** en shader | `t3dd_ui::paint::reference` ; shaders de `t3dd_ui_draw` | un seul jeu de formules, deux exécutants |
| `icons.rs` (icônes en formes tracées par distance) | **données gardées** (les dessins des icônes deviennent un jeu d'icônes en contours) ; leur tracé passe par les deux chemins des glyphes | jeu d'icônes : `editeur.md` | « icônes comme glyphes » (T-UI-5) |
| `text.rs`, `text/layouts.rs` (Parley, styles de la charte, cache des lignes par contenu, comparaison entière sans allocation) | **adaptés** : la même pile et le même cache, derrière `TextService`, formage sur tâches de fond, clé de forme complète (§3.8) | `t3dd_ui_text` | c'est déjà la pile décidée (DEC-192, DEC-262) |
| `text/glyphs.rs` (tracé calé sur la grille au quart de pixel ; cache vidé d'un coup quand il est plein) | **adapté** : le tracé est gardé, sur tâche de fond, vers les pages de l'atlas ; le **vidage d'un coup est remplacé** par le rendu d'une page à la fois | `t3dd_ui_text`, `t3dd_ui_draw` | le vidage global est `GUI-F9` |
| `text/direct.rs` (ligne directe des lectures qui changent : chiffres tabulaires sans nouvelle mise en lignes) | **adapté** à l'intérieur du service de texte (un raccourci du cache pour les textes faits de caractères simples), invisible des composants | `t3dd_ui_text` | pas de second chemin de texte (contre `GUI-F14`) |
| `canvas.rs`, `presenter.rs`, `snapshot.rs` (image composée sur le processeur, recopiée chaque image) | **réécrits** : dessin par la carte, tuiles, composition ; la capture devient `ui.capture` | `t3dd_ui_draw` | composer toute la fenêtre sur le processeur à chaque image qui change est, selon toute vraisemblance, la plus grande part du temps par image que le journal de l'aperçu a relevé (§1) ; **aucun profil ne l'a montré** : hypothèse |
| `font.rs` (police de points) | **retiré** | — | la pile de texte la remplace |
| `sysmenu.rs` (les menus de l'éditeur donnés à la barre de menus du système par `muda` `=0.21.2`, sous macOS seulement ; identifiant d'une rangée fait de deux nombres écrits en texte ; accélérateurs écrits à la main pour quelques rangées) | **hors de ce design, repris par le pont du menu** de `presentation.md` (demande 23) : la façon de poser les rangées et de rendre l'identifiant d'une rangée choisie est la notion ; l'identifiant devient un nombre stable (aucun texte formé à chaque rangée) ; les accélérateurs sont lus de la table des raccourcis (§3.7), et une rangée d'édition se résout selon le focus (§13.5, demande 23) ; ce que l'aperçu sait de `muda` (sa version, sa pose `unsafe` sous Windows, l'impasse de GTK sous Linux) est repris au §10 | `presentation.md` (module `window`) | un seul pont, qui ne voit que des rangées résolues (§3.21) |
| `shell.rs` (l'en-tête, les deux rails d'icônes, la barre d'état, et la **table unique des menus** `MENUS`, lue par `sysmenu.rs`) | la table des menus devient le **contenu** des menus de l'application, en données, chez `editeur.md`, lue par le `MenuModel` (§3.15.5) : une seule définition pour le menu natif et les menus dessinés ; l'en-tête, les rails et la barre d'état sont des panneaux, **hors de ce design** | `editeur.md` | une seule table de menus, déjà le choix de l'aperçu |
| `labels.rs` (chaque mot de la fenêtre dans une seule table, en quinze langues : français, anglais, allemand, espagnol, hindi, indonésien, italien, japonais, coréen, portugais, russe, turc, vietnamien, chinois, arabe ; langue par `--language` ou celle du système) | **réécrit en messages** (§3.8) : chaque libellé devient une clé de texte, chaque langue un fichier de messages chargé à la demande ; **ses traductions sont gardées** comme contenu de départ des quinze fichiers (DEC-260) ; le choix de langue devient `ui.locale` | fichiers de messages de l'éditeur, chez `editeur.md` ; service de messages de `t3dd_ui_text` | aucun texte dans le code ; une langue ajoutée sans recompiler |
| `ui.rs` (les pièces dont les panneaux sont dessinés : carte de panneau et sa ligne de titre, bouton à icône, recherche et liste au repos, tête de section, interrupteur, filet ; et `Hit`, la liste de ce que la souris peut jouer, notée au dessin) | **réécrit** : chaque pièce devient un composant, ou une variante d'un composant qui existe déjà (`button.tool`, `section`, `toggle`, `field` en recherche, `rule`), dans la crate des composants ; plusieurs de ces pièces doublent aujourd'hui un composant de `widgets/` (tête de section, interrupteur, recherche), ce que DEC-265 interdit : elles se fondent dans le composant ; `Hit` devient la grille de choix (§3.7), tirée de la mise en page et non du dessin | crate des composants (question 5) ; `t3dd_ui::input` | une seule écriture par sorte, imposée (§3.5) |
| `panels.rs` (palette, arbre de la scène, propriétés, fichiers du projet, journal), `editor.rs` (la disposition), `viewbar.rs` (le document central et sa barre), `config.rs` (la fenêtre de réglages : recherche, liste des pages, page, Annuler, Appliquer, OK), `engine_settings.rs` (les réglages du moteur que montre cette fenêtre), `sample_data.rs` (données d'exemple) | **hors de ce design** : panneaux, disposition et fenêtre de réglages à `editeur.md` (la fenêtre de réglages, bâtie sur les composants `form`, `setting` et la liste de pages, lit le schéma des réglages de `reglages.md` §3.14) ; les données d'exemple sont retirées quand les registres les donnent | `editeur.md` | — |
| `app.rs` (fenêtre et boucle d'événements), `input.rs`, `args.rs`, `main.rs` | **hors de ce design** : boucle, fenêtre et entrées à `presentation.md` ; la ligne de commande à l'outil `t3dd` (`commandes.md`) | — | — |
| `session.rs`, `command.rs`, `history.rs` | **remplacés** par le registre de commandes et les transactions | `commandes.md`, `editeur.md` | une seule table d'actions |
| `space.rs`, `swarm.rs` | **remplacés** par le moteur de rendu (P3) et la scène | `renderer.md` | — |
| `selftest.rs` (l'aperçu se pilote lui-même) | **adapté** : essais sans fenêtre par `ui.input.simulate` et `ui.capture` | essais de `t3dd_ui` et de `examples/p3b-editeur` | même idée, par les commandes |
| essais : `widgets/chart_tests.rs` (valeurs de la charte), `widgets/tests.rs`, `widgets/composed_tests.rs` (comportements), `widgets/test_kit.rs` (outils d'essai communs), `text/tests.rs`, essais de dessin au pixel | **gardés** pour les valeurs (essais des jetons) et les comportements (rejoués sur `UiEvent`) ; **réécrits** pour le dessin (essais d'or par le dessinateur de référence) | idem | — |

### 3.17 L'accessibilité d'origine

**Dans le modèle de données dès le premier jour** (T-UI-7) : chaque élément a son `Semantics` (rôle,
nom par clé de texte, description, état, valeur, actions, relations « nommé par », « décrit par »),
que chaque composant remplit par sa partie `semantics`. **L'arbre accessible est une vue dérivée,
construite à la demande** : quand l'adaptateur du système dit qu'une technologie d'assistance s'est
branchée (`accesskit_winit` 0.34.2 : la demande de l'arbre initial), l'étape construit l'arbre entier
d'après les éléments, puis ne pousse que les mises à jour des éléments dont l'aspect « sens » est
sale ; aucun client : aucun arbre, aucune mémoire, aucun travail (`prep-ui-a11y`). Les identifiants des
nœuds sont ceux des entités d'interface (stables tant que l'élément vit).

**Une action d'assistance est une commande** (`commandes.md` §3.18.2) : activer, donner le focus,
poser une valeur, faire défiler, développer ; l'adaptateur la traduit en la même commande `ui.*`
qu'un clic ou qu'un agent, jamais en un second chemin (essai `ui_assistive_actions_are_commands`).

**Le focus visible** : la charte n'a aucun anneau de focus (§2.8) ; XAG 112 et WCAG 2.4.7 demandent un
focus visible au clavier et à la manette. Le mécanisme : un état « focus visible » (`focus_visible`),
posé seulement quand le focus a bougé par le clavier ou la manette, retiré au premier appui du
pointeur ; ce qu'il dessine est un style d'état (§3.9). Le choix du dessin est la question 8.

**Réglages d'utilisateur lus de la plateforme** : la famille `ui_access.*` que réserve `reglages.md`
§3.18 (taille de texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) est
**déclarée ici**, par le module `ui_access`, avec ses défauts et ses bornes (table « Réglages » du §9,
`scope = user`, `writer = player`, comme la famille le veut) ; chaque défaut est dérivé du fait
`platform.a11y.*` que `presentation.md` publie (§3.18) quand le système le donne, sinon la valeur
déclarée, avec son origine. Ce design les **applique** :

- l'**échelle de texte** (`ui_access.text_scale_permille`, 850 à 1 400 ‰ par pas de 50, la plage de la
  charte §2.6) est le troisième facteur de l'échelle d'une racine (§3.2) ;
- le **contraste** (`ui_access.contrast` : `standard` ou `high`) choisit le thème à fort contraste du
  thème courant (`contrast_dark` ou `contrast_light`, §3.9) ;
- la **vision des couleurs** (`ui_access.color_vision` : `typical`, `protan`, `deutan`, `tritan`,
  `achromat`) est appliquée **à la palette**, une fois, quand elle change : chaque couleur de jeton
  passe par une correction (une matrice 3 × 3 en lumière linéaire, d'après le modèle physiologique de
  G. M. Machado, M. M. Oliveira et L. A. F. Fernandes, « A Physiologically-based Model for Simulation
  of Color Vision Deficiency », IEEE TVCG 15(6), 2009, pour simuler la vision de la personne, puis
  la correction courante qui reporte l'écart perdu sur les canaux qu'elle distingue ; le résultat sur
  les teintes de domaine et de statut est à juger à l'écran, `[à vérifier]`) ; aucun coût par image, aucun élément relu (§3.9 : la palette seule est réécrite) ;
  les paires de contraste déclarées sont revérifiées après correction (`ui.check.access`). Un statut
  ne se dit jamais par la couleur seule : chaque jeton de statut a son glyphe (charte §2.5), règle
  vérifiée par `ui.check.access`. La correction de l'image du jeu elle-même est à `image-finale.md` ;
  ce design ne corrige que l'interface ;
- la **réduction du mouvement** (`ui_access.reduce_motion`) ramène toute durée d'animation à zéro,
  fixe le caret et coupe l'inertie du défilement ;
- les **sous-titres** (`ui_access.subtitles`, `ui_access.subtitle_scale_permille`) sont déclarés ici ;
  leur dessin est au lot `ui-sous-titres` de P6b. Minimums XAG et Game
Accessibility Guidelines par défaut (DEC-192) : taille de texte minimale par famille d'appareil
(`ui_access.min_text_px.*`), contraste minimal (`ui_access.min_contrast_permille`) ; la commande
`ui.check.access` contrôle une racine (texte sous le minimum, contraste insuffisant, élément
focalisable sans nom, ordre de focus rompu) et l'essai `access_check_every_example_screen` la joue sur
chaque écran d'exemple sans fenêtre.

**Consoles** : aucun adaptateur d'AccessKit ; le lecteur d'écran intégré (T-UI-8) est à P6b, écrit et
bloqué visible jusqu'aux kits (DEC-142).

### 3.18 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ressource | Très petite machine | Très grosse machine | Comment le système suit |
|-----------|---------------------|---------------------|-------------------------|
| cœurs | un ou deux workers : l'étape tourne sur le worker de l'image, les tâches de formage attendent leur tour dans la bande de fond, le budget de l'étape coupe et reporte | beaucoup de workers : murs, racines, formage et tracé des glyphes en parallèle ; les fenêtres de l'éditeur se mettent en page ensemble | le découpage suit le nombre de workers que l'ordonnanceur donne à l'image (`Scheduler::worker_counts`), jamais un nombre supposé |
| mémoire | `ui.layer.mode` en `live` (aucune tuile), atlas d'une page, cache de formes petit | tuiles pour toutes les fenêtres, atlas de plusieurs pages, caches larges | `ui.tiles.budget_bytes`, `ui.atlas.pages_max`, `ui.text.cache_bytes` : règles lues sur la mémoire et la carte au démarrage |
| carte graphique | intégrée, mémoire partagée, sans calcul (compute) : rien de ce design n'en exige ; tuiles à la composition (une lecture) | séparée, plusieurs : l'interface vit sur la carte principale (T-GPU-4) ; une fenêtre sur l'écran d'une autre carte compose sur la principale et présente par la sienne (`gpu.md` §3.19) | la taille des pages d'atlas et de tuiles se lit des limites de la carte |
| écran | 60 Hz, densité 1, SDR | 240 à 480 Hz, densité 2 à 3, HDR, plusieurs écrans d'échelles différentes | une racine par fenêtre avec son échelle et son rythme ; au repos aucune image quelle que soit la cadence ; en HDR, composition au blanc de papier |
| entrées | souris à 125 Hz | souris à 8 000 Hz | la porte au producteur : un mouvement sur le même élément ne coûte qu'une lecture de cellule, sans image ; l'interface ne voit qu'un changement d'élément |

### 3.19 Table des chemins (DEC-142, DEC-148)

Une colonne par plateforme, à égalité ; aucune n'est le cas général. Xbox et PlayStation n'ont ni
winit ni les bibliothèques du bureau : leurs chemins passent par l'interface du kit que remplit le
backend de la console (`gpu.md` §3.23, `presentation.md` §3.20), écrits et bloqués jusqu'aux kits
(DEC-142). Le chemin 2 de l'export web (WebGPU, P8b) est à la table « Export web » (§8). Les noms de
capacité sont ceux de `presentation.md` quand la capacité est la sienne (`[text]`, `[accessibility]`,
`[pen]`).

| Capacité demandée | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Chemin de repli | État |
|-------------------|---------|------|-------|---------|-------|-------------|-------------|-----------------|------|
| `[draw]` instances, liaison unique, tuiles, composition | D3D12, modèle de shader 6.6 (plancher de `gpu.md`) | D3D12 du kit (`gpu.md` §3.23) | Vulkan 1.3 | Vulkan 1.3 | Metal 4, chemin Metal 3 écrit | Metal 4, chemin Metal 3 écrit | interface graphique du kit (`gpu.md` §3.23) | dessinateur de référence sur le processeur (essais, sans carte) | Metal : à mesurer ici ; D3D12, Vulkan : conçus sans être mesurés (vérifiés en CI par pilotes logiciels, DEC-148) ; consoles : écrits, bloqués jusqu'aux kits |
| `[curves]` glyphes en courbes exactes | shader de fragments, aucune extension | idem | idem | idem | idem | idem | idem | atlas à la taille la plus proche (flou à l'échelle) | conçu ; Metal à mesurer (`prep-ui-texte`) |
| `[fonts]` polices du système | DirectWrite (Fontique) | jeu livré seulement | fontconfig (Fontique) | dossier du système (peu fiable) et jeu livré | CoreText (Fontique) | CoreText (Fontique) | jeu livré seulement | jeu de polices livré (question 9) | macOS : lu par l'aperçu ; ailleurs conçu sans être mesuré |
| `[text]` texte et méthode de saisie | winit | clavier virtuel du kit, par l'interface du kit | winit sous X11 et Wayland | lot `ui-plateforme-saisie-mobile` (connexion de saisie de la vue, par `t3dd_android_bridge`) | winit | même lot (protocole de saisie de texte d'UIKit, par `t3dd_apple_bridge`) | clavier virtuel du kit | touches seules, la capacité dite absente | macOS : à mesurer ; iOS et Android : écrits, bloqués jusqu'au lot ; consoles : bloqués jusqu'aux kits |
| `[clipboard]` presse-papiers texte | `arboard` (Win32) | aucun | `arboard` (X11, Wayland) | même lot mobile | `arboard` (AppKit) | même lot mobile | aucun | presse-papiers interne au processus | conçu sans être mesuré ; consoles : sans objet (aucun presse-papiers du système), dit |
| `[a11y]` adaptateur d'assistance | AccessKit (UI Automation) | lecteur intégré (T-UI-8, P6b) et voix du kit | AccessKit (AT-SPI) | AccessKit Android | AccessKit macOS | AccessKit iOS | lecteur intégré (T-UI-8, P6b) et voix du kit | aucun arbre, dit par `ui.status` | conçu ; macOS à mesurer (`prep-ui-a11y`) ; consoles : écrits, bloqués jusqu'aux kits |
| `[accessibility]` réglages d'accessibilité du système (faits `platform.a11y.*`) | `presentation.md` | interface du kit | lot `ui-plateforme-a11y-faits` (portail du bureau, D-Bus, Rust sûr) | même lot (`t3dd_android_bridge`) | `presentation.md` | `presentation.md` | interface du kit | défauts déclarés de `ui_access.*` | Linux, Android : écrits, bloqués jusqu'au lot |
| `[pen]` stylet (pression, inclinaison) | lot `ui-plateforme-stylet` (messages de pointeur, `t3dd_win32_bridge`) | — | evdev, même lot | genre d'outil, même lot | tablette d'AppKit, même lot | crayon d'UIKit, même lot | — | un stylet est un pointeur sans pression | écrit, bloqué jusqu'au lot |
| `[os_drop]` fichiers déposés depuis le système | winit | — | winit sous X11 ; Wayland : `[à vérifier]` dans winit 0.30.13 | — | winit | — | — | aucun dépôt, dit | conçu sans être mesuré |
| `[os_drag_out]` glisser vers le système | à écrire (`t3dd_win32_bridge`) | — | à écrire | — | à écrire (`t3dd_apple_bridge`) | — | — | bloqué, visible | question 11 |
| `[cross_window_drag]` glisser entre fenêtres | positions d'écran | — | X11 : positions ; Wayland : aucune position globale | — | positions d'écran | — | — | bloqué, visible | conçu |
| `[cursor]` forme du curseur | `presentation.md` (`window.set`) | curseur du kit s'il y a une souris | `window.set` | aucun curseur | `window.set` | aucun curseur (pointeur d'iPadOS : `[à vérifier]`) | aucun | — | — |
| `[file_dialog]` boîtes de fichiers du système (§3.15.7) | boîte de fichiers commune (pont de `presentation.md`, demande 24) | aucune | portail de choix de fichiers par D-Bus ; sans portail, `zenity` s'il est là | sélecteur du système, P8 | panneaux d'AppKit en feuille | sélecteur de documents, P8 | aucune | aucune boîte dessinée : refus dit, chemin par commande | conçu ; macOS à vérifier ici ; Windows, Linux conçus sans être mesurés |
| `[os_decorations]` barre de titre et boutons de fenêtre | ceux du système | sans objet (plein écran) | ceux du système sous X11 et KDE ; sous GNOME et Wayland, dessinés par winit faute de cadres du serveur `[à vérifier]` | sans objet | ceux du système | sans objet | sans objet | — | conçu |
| `[app_menu]` menu de l'application, natif | barre de menus native de la fenêtre (menus de Win32 ; claire sur un éditeur sombre, question 3) | aucun | menu global du bureau par D-Bus (KDE Plasma et ceux qui le portent) ; **GNOME : aucun** (question 10) | aucun | barre de menus du système | iPadOS : menu du système `[à vérifier]`, P8 ; iOS : aucun | aucun | **jamais une barre dessinée** ; sans menu natif : bloqué et visible, tout reste jouable par raccourcis et par commandes (`ui.menu.choose`) | conçu ; macOS à vérifier à l'écran ici ; Windows, Linux conçus sans être mesurés |

### 3.20 Ce qui dépend de designs pas encore écrits

| Design manquant | Ce que ce design en attend | Sur quoi il s'appuie d'ici là | Lots qui l'attendent |
|-----------------|----------------------------|-------------------------------|----------------------|
| `shaders-et-pipelines.md` (P2) | compiler nos shaders (Slang) en paquets signés pour les trois API, au chargement (C-3) : la pipeline des instances (une, avec ses variantes par format de cible), celle des courbes, leur part de la passe finale | `gpu.md` (`create_pipeline` sur des artefacts scellés) ; le dessinateur de référence | `ui-dessin-carte` |
| `render-graph.md` (P2) | placer les barrières entre le tracé des tuiles et leur lecture à la composition | les accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; une passe de tracé et une lecture, dans cet ordre, sur la file principale | `ui-dessin-carte` |
| `renderer.md` (P3) | l'image d'une vue 3D, lisible sans copie par la composition, avec son point de la chronologie, à une résolution à elle (DEC-039) | une texture de `gpu.md` nommée par son indice de liaison ; un essai avec une image de vue de test | `ui-dessin-carte` (le genre `View`) |
| `image-finale.md` (P3c) | la passe finale qui compose la liste de composition au blanc de papier | le contrat de `presentation.md` §3.13 ; en P2-P3b la passe `compose` minimale de `presentation.md` (SDR) | `ui-dessin-carte` |

### 3.21 Les contrats déclarés en bas : aucune dépendance vers le haut (D14)

Les crates de ce design sont en couche 4 ; les producteurs d'entrées, la passe finale et le pont des
menus sont en couche 2 (`crates.md`). Chaque contrat que la couche 2 appelle ou lit est donc
**déclaré dans la crate de la couche 2**, en types qui ne nomment rien de l'interface ; la couche 4
le réalise ou le remplit, et le remet à un point froid (l'installation du module, un point de
service). Le graphe reste sans cycle, ce que vérifie `dev.crate_graph.check`.

| Contrat | Déclaré dans (couche) | Réalisé ou rempli par | Ce qu'il porte |
|---------|-----------------------|-----------------------|----------------|
| la porte d'interface | `t3dd_input` (2) : `InputGate`, `GateRoute`, `GateMemory`, et dans `InputStateBoard` les sommes et boutons tenus du jeu | `t3dd_ui` réalise `InputGate` (`UiGate`) et le remet au module `input` à son installation | une décision par enregistrement, lue sur l'instantané (§3.22) |
| la liste de composition | `t3dd_present` (2) : `FinalComposeList`, des entrées en termes de `gpu.md` seulement (image de vue par indice de liaison, rectangle et découpe ; couche de tuiles par ses pages, sa table de tuiles, son décalage, sa découpe, son opacité ; plage d'instances par tampon, plage et pipeline ; flou de fond) | `t3dd_ui_draw` la remplit à chaque image où quelque chose change et la **déplace** dans l'emplacement de l'image ; la passe finale la lit | la passe finale ne connaît ni éléments, ni jetons, ni tuiles au sens de l'interface : elle compose des images et trace des plages avec la pipeline qu'on lui nomme |
| le menu natif et les boîtes de fichiers | `t3dd_platform` (2) : `NativeMenuRows` (rangées **résolues** : identifiant stable, libellé dans la langue, raccourci écrit, coche, grisure, sous-menu, séparateur, place réservée par le système), leurs différences, `FileDialogRequest` ; et les genres d'enregistrement « rangée de menu choisie » et « boîte de fichiers répondue » | `t3dd_ui` traduit son `MenuModel` et ses demandes dans ces types et les pousse dans la file des demandes du fil principal | le pont ne voit ni clés de texte, ni commandes, ni registre : des rangées prêtes à montrer, et un identifiant à rendre |

Les demandes 1, 5, 8, 23 et 24 du §13.5 sont écrites dans cette forme.

### 3.22 Ce qui se partage entre fils, sans verrou, sans `unsafe`, sans allocation

Quatre données sont lues ou remplies hors du fil qui les possède. Pour chacune : un seul écrivain à
la fois, et une forme que le Rust sûr accepte (07 « Concurrence », T-CPU-5).

| Donnée | Écrivain | Lecteurs | Forme | Pourquoi c'est juste | Essai |
|--------|----------|----------|-------|----------------------|-------|
| **l'instantané de choix** d'une fenêtre | l'étape : le nœud de la racine de cette fenêtre, aux sous-étapes 1 (prises) et 7 (cellules) | les portes, sur les fils des producteurs | un tableau de mots atomiques (`AtomicU64`), réservé à l'ouverture de la racine pour le plus grand écran connu : par cellule, un **numéro de séquence** puis `ui.hit.cell_entries` entrées de deux mots (le rectangle en quatre entiers de 16 bits, en pixels physiques ; le numéro de l'élément et ses drapeaux, sur 32 bits chacun) ; à côté, les mots des prises (pointeur pris ; par joueur, la prise du clavier : un mot de mode, un champ de bits des touches physiques prises, une petite table d'accords de `ui.hit.claimed_chords` mots) | la technique de l'anneau séquencé de `core.md` §3.4 (`SequencedRing`, d'après H.-J. Boehm, « Can Seqlocks Get Along With Programming Language Memory Models? », 2012) appliquée cellule par cellule : l'écrivain pose le numéro impair, écrit les entrées, pose le numéro pair (libération) ; le lecteur lit le numéro (acquisition), copie les entrées, relit le numéro, et recommence s'il a changé, au plus `ui.hit.read_retries` fois, puis route vers l'interface (qui fait le choix exact) et compte ; une cellule n'est réécrite que si une région abîmée la touche. Tout est fait de mots atomiques : aucun verrou, aucun `unsafe`. Le tableau est une **possession partagée d'infrastructure** (DEC-115) entre le module `ui` et sa porte, une par fenêtre, prise à l'ouverture de la racine (hors de l'image), visible par `ui.root.get` ; une fenêtre qui grandit au-delà de l'écran prévu double la taille de ses cellules dans le même tableau : aucune nouvelle allocation pendant que les producteurs lisent ; à la fermeture de la racine, la porte cesse de lire sa case (un mot atomique) et le dernier porteur rend le tableau | `gate_reads_snapshot_while_published` (un écrivain publie sans arrêt pendant que quatre fils lisent : chaque lecture voit une cellule entière, ancienne ou neuve, jamais mêlée ; nombre de relectures borné), `gate_allocates_nothing` |
| **le cache de formes** | la sous-étape 5 (texte), seule, par `&mut TextService` : prise des résultats, formage immédiat sous budget, insertion, comptes des éléments qui tiennent une forme | les mesures de la mise en page, en parallèle (sous-étape 6), par `&TextService` : un emprunt partagé d'un type `Sync` sans mutabilité intérieure | une table bornée en octets, clés comparées en entier (§3.8), possédée par le module `ui_text` | le cache n'est jamais écrit pendant que les mesures le lisent : l'ordre des sous-étapes le garantit, et le compilateur le vérifie (les mesures ne reçoivent qu'un emprunt partagé). Les **tâches de formage** ne touchent pas le cache : elles reçoivent le texte et le style résolu dans un tampon à elles (ci-dessous), forment avec le contexte de leur worker (un contexte de Parley et une collection de Fontique par worker, `WorkerLocal`, `ordonnanceur.md` §3.18), et rendent leur résultat par une file de résultats (`BoundedQueue` de `core.md`, à plusieurs écrivains) que la sous-étape 5 vide ; une police chargée s'inscrit dans chaque contexte à son usage suivant, par un numéro de version, hors du chemin de l'image | `measures_share_text_service_read_only`, `shaping_never_blocks` |
| **l'atlas des glyphes et le magasin de courbes** | leur propriétaire seul : `t3dd_ui_text` côté processeur (la place d'un glyphe dans une page est donnée par lui, quand le glyphe est demandé), `t3dd_ui_draw` côté carte (l'envoi par `RangeBuffer`) | les tâches de tracé ne lisent ni n'écrivent l'atlas | une tâche de tracé reçoit la taille à tracer et un **tampon de tracé** pris dans une réserve faite à la préparation du module (`ui.text.raster_slabs` tampons, chacun à la taille de la plus grande lettre de l'atlas en couleur, (`ui.text.atlas_max_px` + 2)² × 4 octets) ; le tampon est **déplacé** dans la tâche, puis rendu par la file des résultats ; le propriétaire copie la couverture dans la page, et le tampon revient à la réserve ; aucun tampon libre : la tâche attend dans sa bande et le glyphe reste en courbes (compté) ; les courbes d'un glyphe voyagent de même | par possession, jamais par partage : un seul fil tient un tampon à un instant donné | `raster_slabs_move_never_shared` |
| **les plages d'instances** pendant la peinture parallèle (sous-étape 8) | chaque élément au dessin sale écrit **sa** plage | — | l'étape découpe le tableau d'instances de la racine en tranches disjointes (une découpe successive du tableau en tranches mutables, une par élément ou par lot d'éléments) et donne chaque tranche à une tâche | des tranches disjointes : le compilateur le garantit | `paint_ranges_are_disjoint` |

Le reste **se déplace** sans se partager : la liste de composition (dans l'emplacement de l'image), les
différences du menu et les demandes de boîte de fichiers (dans la file des demandes du fil
principal), le texte copié vers le presse-papiers (dans un tampon réservé).

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates (D14) : les composants
passent par une table statique de fonctions écrite par la dérivation ; les frontières vers les autres
crates sont des traits objets appelés à des points froids.

```rust
// t3dd_ui — the interface world, roots, elements
pub struct UiWorld { /* the ECS world of the interface: one per host, outside the world photo */ }
define_handle! { pub struct RootId; }                       // a window, a player's share, a world panel, an offscreen capture
define_handle! { pub struct ElementId; }                    // the entity of an element in the interface world
pub struct UiPath(/* <screen>/<id>/<id>, the stable path of ui.* commands */);
pub enum RootTarget { Window(WindowId), PlayerShare { window: WindowId, player: PlayerId }, WorldPanel(EntityRef), Offscreen(Extent2d) }
pub struct RootInputs { pub size_px: Extent2d, pub scale: f32, pub safe_area: Edges, pub direction: TextDirection,
                        pub locale: LocaleId, pub density: DensityId, pub theme: ThemeId }
impl UiWorld {
    pub fn open_root(&mut self, target: RootTarget, inputs: &RootInputs) -> Result<RootId, UiError>;   // off-image or at a service point; command ui.root.open
    pub fn close_root(&mut self, root: RootId) -> Result<(), UiError>;                                   // command ui.root.close
    pub fn set_root_inputs(&mut self, root: RootId, set: &RootInputsSet) -> Result<(), UiError>;        // overrides above the platform's values; ui.root.set / reset
    pub fn hit_at(&self, root: RootId, point: Vec2) -> HitAnswer;                                         // read on the published snapshot; ui.hit.get
    pub fn open_screen(&mut self, root: RootId, screen: &CompiledScreen, under: Option<ElementId>) -> Result<ElementId, UiError>; // one creation batch
    pub fn close(&mut self, element: ElementId) -> Result<(), UiError>;    // one destruction of the subtree, at the application point
    pub fn resolve(&self, path: &UiPath) -> Option<ElementId>;
}

// screens: a scene document of purpose "ui_screen", compiled once per content digest
pub struct CompiledScreen { /* columns ready to copy: keys, rules, style refs, text keys, interactions, semantics, feeds, intents */ }
pub fn compile_screen(doc: &SceneDocument, registry: &ControlRegistry) -> Result<CompiledScreen, UiError>; // off-image
pub struct UiBuilder<'a> { /* the same result as a document, written in Rust: elements by registered kind */ }

// t3dd_ui — the control contract (DEC-265)
pub enum ControlShape { Leaf, Composite }
pub enum ControlRole { FieldText, FieldNumber, /* … the closed list of src/control/roles.rs (§3.5) … */ Game(NameId) }
pub struct ControlSpec {                                      // written by #[derive(Control)]
    pub kind: NameId, pub role: ControlRole, pub shape: ControlShape,
    pub origin: &'static str,                                 // the crate that declares the kind: game.* refused to t3dd_*, the rest refused to a game
    pub variants: &'static [NameId],                          // a variant is a parameter of the kind, never a second kind
    pub intents: &'static [IntentCode],                       // empty for the primitive kinds: nothing can bind Pressed to a box
    pub state: ComponentKey,                                  // the ECS component holding the control's state
    pub measure: Option<fn(&ControlCtx<'_>, &LayoutAsk) -> Size>,
    pub paint: Option<fn(&ControlCtx<'_>, &mut Painter<'_>)>,               // Leaf only
    pub compose: Option<fn(&ControlCtx<'_>, &mut Composer<'_>) -> Result<(), UiError>>, // Composite only
    pub event: fn(&mut ControlCtxMut<'_>, &UiEvent) -> Intent,
    pub semantics: fn(&ControlCtx<'_>, &mut SemanticsOut<'_>),
    pub apply: fn(&mut ControlCtxMut<'_>, &UiValue) -> Result<(), UiError>,
}
pub struct ControlRegistry;
impl ControlRegistry {
    pub fn register(&mut self, spec: &'static ControlSpec) -> Result<(), UiError>;  // ui.control_role_taken, _unknown, _reserved, ui.control_shape_mismatch
    pub fn list(&self) -> &[&'static ControlSpec];
}
pub struct Painter<'a> { /* no public constructor: lent by the stage to a registered Leaf's paint only */ }
impl Painter<'_> {
    pub fn rect(&mut self, rect: RectF, fill: Paint, border: Option<(f32, Paint)>, radii: Radii);
    pub fn shadow(&mut self, rect: RectF, radii: Radii, blur: f32, offset: Vec2, color: Paint);
    pub fn text(&mut self, text: &ShapedRef, at: Vec2, color: Paint, cut: Cut);
    pub fn icon(&mut self, icon: IconId, size: f32, at: Vec2, tint: Paint);
    pub fn image(&mut self, image: BindIndex, rect: RectF, uv: RectF, slices: Option<Insets>, tint: Paint);
    pub fn stroke(&mut self, path: StrokePiece, width: f32, paint: Paint, dash: Option<Dash>);
    pub fn view(&mut self, view: ViewOutputId, rect: RectF);       // composed later, never in a tile
    pub fn backdrop(&mut self, rect: RectF, radii: Radii, blur: f32);
    pub fn animate(&mut self, prop: PaintProp, from: f32, to: f32, duration_ms: u32, curve: CurveId); // evaluated in the shader
}
pub struct Composer<'a> { /* creates children by registered kind only; no Painter */ }
impl Composer<'_> {
    pub fn child(&mut self, kind: NameId, key: ElementKeyId) -> Result<ElementId, UiError>;
    pub fn rules(&mut self, element: ElementId, rules: &LayoutRules);
    pub fn style(&mut self, element: ElementId, style: &StyleRefs);
    pub fn text(&mut self, element: ElementId, text: TextSource);
    pub fn on(&mut self, element: ElementId, intent: IntentCode, command: CommandRef, args: &ArgsTemplate) -> Result<(), UiError>; // ui.intent_not_declared
    pub fn feed(&mut self, element: ElementId, slot: PropSlot, source: FeedSource);
}
pub enum Intent { None, Changed(UiValue), Committed(UiValue), Cancelled(UiValue), Pressed, Toggled(bool), Chosen(u32),
                  Opened, Closed, Scrolled(f64), Edited, Submitted, Reverted, Copy, Cut, Paste,
                  DragStarted(DragPayloadRef), Dropped(DropAt), GestureBegin, GestureUpdate(UiValue), GestureEnd(UiValue),
                  Own(IntentCode, UiValue) }
pub enum Availability { Live, Refused { reason: TextKey }, Inert }

// t3dd_ui — feeds (no polling)
pub enum FeedSource { Field { world: PublishedWorldId, entity: EntityRef, path: FieldPath }, Setting(SettingId),
                      Document { doc: DocumentId, path: FieldPath }, Query { topic: TopicId, command: CommandRef, args: ArgsTemplate },
                      Countdown { until: Nanos } }

// t3dd_ui — input. The contract lives in t3dd_input (layer 2, presentation.md amendment, §13.5 request 1):
//   pub enum GateRoute { Game, Ui, Both }
//   pub trait InputGate: Send + Sync { fn route(&self, record: &InputRecord, memory: &mut GateMemory, board: &InputStateBoard) -> GateRoute; }
// t3dd_ui only implements it; the producers never name a type of t3dd_ui.
pub struct UiGate { /* the published hit snapshots of the windows (§3.22), read lock-free; never allocates */ }
impl t3dd_input::InputGate for UiGate { /* ... */ }
pub enum PointerMoves { None, Over, Captured }               // Interaction.moves
pub enum ViewInputOwner { Ui, Game }                          // Interaction.input_owner, View elements only
pub struct UiEvent { pub at: Nanos, pub root: RootId, pub player: PlayerId, pub device: InputDeviceId, pub kind: UiEventKind }
pub struct ShortcutTable { /* chord -> command, per scope; conflicts refused at load */ }

// t3dd_ui — images (§3.10): no file decoding here; the asset variant arrives in P4
pub enum ImageRef { Bound(BindIndex), Pixels(UiImageId), /* P4: */ Asset(AssetId) }
pub struct UiImages;
impl UiImages { pub fn register(&mut self, rgba8: &[u8], size: Extent2d) -> Result<UiImageId, UiError>; } // off-image copy to a texture

// t3dd_ui — large-component mechanisms
pub trait RowSource: Send { fn count(&self) -> u64; fn key(&self, row: u64) -> RowKey; fn height(&self, row: u64) -> RowHeight;
                            fn fill(&self, row: u64, into: &mut RowBinder<'_>); }   // read only when a RowChange names it, never per image
pub enum RowChange<'a> { Count(u64), Changed(&'a [RowKey]), Inserted { at: u64, n: u64 }, Removed { at: u64, n: u64 },
                         Moved { from: u64, to: u64, n: u64 }, Reset }
impl ControlCtxMut<'_> { pub fn rows_changed(&mut self, list: ElementId, change: RowChange<'_>); }   // from the component, when its feed fires
pub struct FreeSurfaceView { pub offset: [f64; 2], pub zoom: [f32; 2] }
pub struct TextDraft { /* parley PlainEditor + reserved storage + local undo */ }
pub struct TextDocument { /* paragraphs, each its parley layout, virtualised like rows; external style runs */ }
pub struct DragSession { /* per pointer: payload, ghost, current target, allowed operations */ }
pub fn place_floating(anchor: RectF, size: Size, sides: &[Side], align: Align, room: RectF) -> Placement;
pub struct MenuModel { /* rows read by the drawn menu; resolved into t3dd_platform::NativeMenuRows for the system bar (§3.21) */ }
pub struct FileDialogAsk { pub kind: FileDialogKind, pub root: RootId, pub reply: CommandRef, pub reply_args: ArgsTemplate /* … */ }
pub enum FileDialogKind { OpenFile, OpenFiles, SaveFile, PickFolder }

// t3dd_ui — drawing contract towards t3dd_ui_draw (trait object, registered at installation)
pub const UI_INSTANCE_BYTES: usize = 64;                       // Fixed (format): the instance record, read by the shaders
pub struct InstanceRecord([u8; UI_INSTANCE_BYTES]);
pub struct UiFrameWork<'a> { pub roots: &'a [RootWork<'a>] }    // changed instance ranges, damaged tiles, live ranges, palette, compose list
pub trait UiDrawer: Send { fn prepare(&mut self, work: &UiFrameWork<'_>, out: &mut t3dd_present::FinalComposeList) -> Result<(), UiError>; }
// FinalComposeList is declared by t3dd_present (layer 2, §3.21): ordered views, tile layers, live instance ranges,
// backdrops, all in gpu.md terms; filled here, moved into the image slot, read by the final pass.
pub struct ReferenceDrawer;                                    // CPU drawer of the same records: tests, headless captures
impl UiDrawer for ReferenceDrawer { /* ... */ }

// t3dd_ui_text
pub struct TextService { /* fonts, fallbacks, shape cache, shaping tasks, glyph raster tasks, messages */ }
pub struct ShapeKey { /* digest of bytes + resolved style + locale + width bucket */ }
impl TextService {
    pub fn shape_or_queue(&mut self, key: &ShapeKey, text: &str) -> ShapeState;   // sub-step 5 only: Ready(ShapedRef) | Pending(provisional size)
    pub fn measured(&self, shaped: ShapedRef) -> Size;                            // read by the parallel measures through &TextService (§3.22)
    pub fn glyph(&mut self, key: GlyphKey) -> GlyphState;                          // InAtlas(AtlasSlot) | Curves(CurveRef), never waits
    pub fn message(&self, locale: LocaleId, key: TextKey, args: &MessageArgs, out: &mut TextBuf) -> Result<(), UiError>;
}

// t3dd_ui_access
pub struct AccessBridge { /* one AccessKit adapter per window; tree built only when a client connects */ }
```

`WindowId`, `InputRecord`, `InputDeviceId` viennent de `presentation.md` ; `PlayerId`, `CommandRef`,
`ArgsTemplate`, `TopicId` de `commandes.md` ; `SettingId` de `reglages.md` ; `FieldPath`,
`ComponentKey`, `EntityRef` de `ecs.md` ; `SceneDocument`, `DocumentId` de `scene.md` ; `Nanos` de
`core.md` ; `BindIndex` de `gpu.md` ; `RectF`, `Vec2`, `Size`, `Edges` de `t3dd_math`. `ViewOutputId`
est à `renderer.md` (§3.20).

## 5. Modèle d'exécution

| Travail | Où | Quand | Dépendances, parallélisme |
|---------|----|-------|---------------------------|
| porte d'interface | le fil de chaque producteur d'entrées (fil principal de winit, entrées brutes, gestionnaires de GameController, manettes, injection) | à chaque enregistrement, avant son écriture | lecture sans verrou d'une cellule de l'instantané publié (un numéro de séquence par cellule, §3.22) et des mots de la prise ; aucune allocation ; le producteur écrit ensuite lui-même dans son anneau du jeu, son anneau de l'interface, ou les deux (un écrivain par anneau ; l'injection, à plusieurs écrivains, a sa file de l'interface) ; demande d'image de la fenêtre si l'interface reçoit |
| étape « interface » | les workers de l'image (`frame.md` §3.17 point 2), après la prise des emplacements publiés, avant la préparation du rendu ; dans le monde d'interface | à une image demandée, pour les racines qui ont du travail (§3.12) | sous-étapes en ordre : (1) événements → intentions → commandes, puis publication immédiate des prises du pointeur et du clavier qui ont changé (§3.7, « La course ») ; (2) alimentations ; (3) ouvertures, fermetures, rangées recyclées ; (4) styles ; (5) texte (résultats des tâches, formage immédiat sous budget, tâches neuves) ; (6) mise en page, **un nœud par mur sali, en parallèle**, et par racine ; (7) grille de choix et instantané publié ; (8) peinture des éléments au dessin sale, **par plages, en parallèle** (chaque élément écrit sa plage) ; (9) régions abîmées, répartition par tuile ; (10) sens (si un client est branché) |
| formage, tracé des glyphes, chargement des polices, presse-papiers | bande `Deferred` de l'ordonnanceur | à la demande | jamais attendus par l'étape ; résultats pris à l'étape suivante ; un résultat arrivé demande une image de sa racine |
| envoi des plages, tracé des tuiles, liste de composition | préparation du rendu de la sortie (`t3dd_ui_draw`), sur un worker de l'image | à une image où l'étape a produit du travail, ou où une vue a changé | une bande de copie (plages), une bande de rendu par page de tuiles touchée, gardée tant qu'elle ne change pas (`CommandTape::keep`, `gpu.md` §3.10) ; aucune lecture de la carte vers le processeur |
| composition | la passe finale de la sortie (`presentation.md` §3.13), sur le fil de présentation | à chaque image présentée | lit la liste de composition |
| adaptateur d'assistance | le fil principal (rappels du système), et, sous Linux, le fil de bus d'AccessKit (§10, fils de bibliothèques) | quand un client parle | les demandes du client deviennent des commandes `ui.*` ; l'arbre se pousse depuis l'étape |

**Pipelining** (D3) : l'interface de l'image N se prépare pendant que la simulation avance au pas
suivant et que la carte rend l'image N−1 ; elle ne lit que des copies publiées du monde simulé. Aucun
point de synchronisation avec la simulation. **Aucun verrou** sur le chemin de l'image (contre
`GUI-F12`) : la ressource de rendu n'est jamais tenue pendant la peinture (la peinture n'écrit que des
tableaux du processeur ; l'envoi suit). **Rien n'attend** : budget de l'étape avec report, tâches non
attendues, presse-papiers et polices hors de l'image, aucune lecture de la carte.

## 6. Mémoire

| Donnée | Disposition | Durée de vie | Budget |
|--------|-------------|--------------|--------|
| éléments | colonnes de l'ECS (structure de tableaux), une colonne par aspect | de l'ouverture à la fermeture de l'écran ; rangées virtuelles recyclées | quelques centaines d'octets par élément (à mesurer, `prep-ui-mise-en-page`) |
| état d'un composant | un composant de l'ECS, tailles fixes ; texte d'un champ dans une réserve faite à la création | celle de l'élément | `ui.edit.reserve_bytes` par champ |
| enregistrements d'instance | un tableau par racine, découpé en plages par élément (un allocateur de plages réservé, comme le `RangeBuffer` de la carte) | celle de l'élément ; une plage se rend à la fermeture | 64 octets par primitive ; 20 000 primitives = 1,25 Mio |
| plages sur la carte | `RangeBuffer` (`gpu.md`) : seules les plages écrites depuis le dernier envoi partent | idem | idem |
| grille de choix, instantané publié | un tableau de mots atomiques par fenêtre (§3.22), réservé à l'ouverture de la racine pour le plus grand écran connu, possession partagée d'infrastructure entre l'étape et les producteurs | celle de la racine | par cellule de `ui.hit.cell_px` : un numéro de séquence et `ui.hit.cell_entries` entrées de deux mots (16 octets) ; un écran de 3 840 × 2 160 en cellules de 64 px et 16 entrées ≈ 0,5 Mio |
| mémoire de porte | une par producteur, de taille fixe, à lui seul | celle du producteur | quelques mots par fenêtre |
| sommes et boutons tenus du jeu (`InputStateBoard`, demande 1) | à côté des mots d'origine, une case par appareil | celle de la table des appareils | deux sommes de 8 octets et les mots de bits des boutons, par appareil |
| cache de formes | table bornée, clés comparées en entier | jusqu'à éviction (jamais une forme tenue) | `ui.text.cache_bytes` |
| atlas | pages de texture (8 bits ; une page RVBA pour la couleur) | page rendue entière quand elle est la moins servie | `ui.atlas.page_px`² × `ui.atlas.pages_max` |
| magasin de courbes | un tampon de la carte, contours en bandes | par glyphe, rendu avec sa page de courbes | `ui.curves.budget_bytes` |
| tuiles | pages de la carte (sRVBA 8 bits) ; tuiles pleines sans pixels | jusqu'à éviction (hors de vue, budget) | `ui.tiles.budget_bytes` ; une fenêtre pleine de 3 400 × 2 080 pixels ≈ 28 Mio |
| palette | un tampon de la carte, une entrée par jeton | celle du thème | quelques Kio |
| mémoire de travail d'une étape | arènes des workers (`core.md` §3.16), remises à zéro à la fin de l'étape | une étape | — |

**Allocations par image : zéro** après l'échauffement (C-2, EX-4) : tout est réservé à l'ouverture
d'une racine, d'un écran ou d'un champ, ou pris dans les arènes. Les exceptions sont des événements, pas
des images, et sont comptées : un champ qui dépasse sa réserve (`ui.edit_grow`), un cache ou une page
qui grandit jusqu'à son plafond (`ui.cache_grow`), et la **première ouverture** d'un écran ou d'une
surcouche (son modèle compilé et ses colonnes, faits une fois puis gardés par empreinte, §3.2 ;
comptée par `ui.cache_grow`). Essai `ui_stage_allocates_nothing` (allocateur qui
compte, `t3dd_alloc`) sur une étape qui survole, frappe dans un champ réservé, défile une liste de
cent mille rangées et ouvre un menu déjà ouvert une fois. **Rien ne change → rien n'est touché** :
aucune page, aucune ligne, aucun tampon relu ni écrit.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Les éléments sont des entités de l'ECS, reliées par le lien ordonné et des poignées générationnelles ; l'état d'un composant est un composant de l'ECS ; aucun `Rc`, aucun `Arc`, aucun ramasse-miettes ; un écran est un document projeté, jamais un graphe d'objets dupliqué ; aucun second ou troisième arbre (contre `GUI-F11`) | essai `ui_types_hold_no_shared_pointer` (lecture des types d'état par la réflexion : aucun champ de pointeur partagé) ; relecture de conformité |
| D2 | oui | L'étape tourne sur les workers de l'image, hors de la simulation ; murs et racines en parallèle ; formage, glyphes, polices, presse-papiers en tâches de fond ; peinture par plages en parallèle ; ce qui se partage entre fils a un seul écrivain et une forme sûre (§3.22) | essais `ui_stage_parallel_walls` (deux murs salis tournent sur deux workers à 2 workers), `gate_reads_snapshot_while_published`, `paint_ranges_are_disjoint` ; profil de `bench/interface-charge` |
| D3 | oui | L'interface de l'image N se prépare pendant le pas suivant et pendant que la carte rend N−1 ; elle ne lit que des copies publiées (`frame.md` §3.9) | essai `ui_reads_only_published_state` ; `bench/editeur-vue-3d` |
| D4 | oui | Réserves à l'ouverture, arènes de worker, aucune chaîne copiée par image, aucun tableau d'enfants alloué (contre `GUI-F4`) | `ui_stage_allocates_nothing` (C-2) |
| D5 | oui | Les composants se déclarent par une dérivation qui écrit une table statique ; les écrans se lisent par la réflexion à la compilation de `ecs.md` ; aucune édition par texte intermédiaire ; aucune recherche de champ par nom à l'exécution | essai `screen_open_does_no_name_lookup` ; relecture |
| D6 | oui | Une pipeline d'instances (variantes par format de cible), une de courbes, leur part de la passe finale : toutes créées au chargement (C-3) ; aucun shader par composant | compteur de pipelines de `gpu.md` après chargement = constant pendant `bench/interface-charge` |
| D7 | oui | Aucun dessin par élément : un dessin par page de tuiles touchée, un par couche vivante, la composition ; textures par liaison unique, découpe dans le shader (contre `GUI-F10`) | compteur `ui.stats.draws` ; essai `draws_do_not_grow_with_elements` (10³ et 10⁵ éléments, un changement : même nombre de dessins) |
| D8 | oui | Accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; les barrières entre tracé des tuiles et composition viennent du graphe de rendu quand il existe (§3.20) | vérificateur strict de `gpu.md` en CI sur les bandes de l'interface |
| D9 | oui | Aucun script, aucune liaison interprétée : composants en Rust, intentions vers des commandes typées, alimentations par abonnement (contre `GUI-F5`) | relecture ; essai `ui_intents_resolve_commands` |
| D10 | oui | Un écran est un document : rechargé à chaud comme tout document (`scene.md`), recompilé par empreinte, sans redémarrer ; les jetons sont des réglages à chaud | essai `screen_hot_reload_keeps_focus_and_scroll` |
| D11 | non | sans objet : le processus enfant de « Jouer » est à P8 (`mode-play.md`) ; ce design n'y ajoute rien (l'image du jeu entre dans l'éditeur comme une vue, genre `View`) | — |
| D12 | oui | Plusieurs joueurs locaux, focus par joueur, racines par joueur ; l'interface hors de la photo, lisant l'état publié ou prédit, agissant par commandes datées (DEC-136) ; positions des panneaux du monde en `f64` côté monde (P6b) | essai `two_players_have_two_focuses` ; `ecs.ui_type_predicted` |
| D13 | oui | Polices, formes, glyphes, presse-papiers : jamais sur le fil de l'image ; une forme ou un glyphe absent se remplace (taille provisoire, courbes) sans attendre | `ui_stage_never_waits` (une police lente simulée : l'image part à l'heure) |
| D14 | oui | Six petites crates ; aucun générique public entre crates : tables de fonctions de composants, traits objets aux frontières froides (`UiDrawer`, `RowSource`) ; les contrats que lit la couche 2 (la porte, la liste de composition, le menu natif et les boîtes de fichiers) sont déclarés dans la couche 2 et réalisés ici (§3.21) : aucune dépendance vers le haut | `dev.crate_graph.check` (et ses arêtes refusées, §3.5) ; temps de build C-1 |
| D15 | oui | Porte au producteur, qui décide avant d'écrire : un clic de l'interface n'attend pas la frontière du pas ; l'interface réagit à l'image suivante ; ce que l'interface prend n'atteint jamais le jeu (anneau, sommes, boutons tenus du jeu) ; un relâché suit son appui ; curseur du système, jamais dessiné ; aucun lissage des entrées | `bench/latence` étendu à un clic sur un bouton (§12) ; C-7 ; `ui_drag_does_not_move_game_camera`, `release_follows_its_press`, `gate_keeps_one_writer_per_ring` |
| D16 | oui | Rien quand rien ne change : aucune étape, aucune lecture, aucune écriture de la carte, aucune image ; un changement ne coûte que ses aspects, sa plage et ses tuiles ; la vue 3D seule ne fait tourner aucune étape d'interface (contre `GUI-F1`, `GUI-F2`, `GUI-F6`, `GUI-F7`, `EDT-F3`, `EDT-F4`) | C-5 : `bench/interface-au-repos`, `bench/editeur-au-repos` ; `ui_at_rest_runs_nothing`, `view_only_change_runs_no_ui_stage` |

Défauts locaux de la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `GUI-F1` aucun cache par défaut | il n'y a pas de mode « sans cache » : l'arbre est retenu, les aspects sont des drapeaux exacts, les tuiles gardent l'image (§3.3, §3.11) | `ui_at_rest_runs_nothing` |
| `GUI-F2` le cache ne couvre pas la fin du pipeline | seules les plages écrites partent ; seules les tuiles abîmées se retracent ; aucun tri, aucune recopie des lots inchangés ; aucun tampon créé par image (§3.10, §3.11) | `bench/interface-charge` (pente en N) |
| `GUI-F3` tout sur le fil de jeu | étape sur les workers, tâches de fond, porte sur les producteurs (§5) | D2, D3 |
| `GUI-F4` allocations dans la boucle chaude | §6 | `ui_stage_allocates_nothing` |
| `GUI-F5` liaisons évaluées chaque image par du script | abonnements, aucun script (§3.4) | `feed_reads_nothing_when_unchanged` ; `prep-ui-reactivite` |
| `GUI-F6` choix et survol hors entrée | aucun mouvement synthétique ; la porte ne transmet qu'un changement d'élément sous le pointeur ; un changement de disposition sous un pointeur immobile se traite **une fois**, à la mise en page qui l'a causé (§3.7) | `pointer_over_dead_zone_requests_nothing` ; `relayout_under_still_pointer_updates_hover_once` |
| `GUI-F7` mise à jour permanente de la couche de jeu | les entrées de racine (taille, échelle) ne changent que sur un avis de la fenêtre (§3.2) | `ui_at_rest_runs_nothing` |
| `GUI-F8` interface du monde redessinée en permanence | point d'accroche §3.14 : texture rafraîchie seulement si une tuile est abîmée (P6b) | `prep-ui-monde` (P6b) |
| `GUI-F9` glyphes synchrones, vidage global | tracé en tâche de fond, courbes en attendant, pages rendues une à une (§3.8) | scénario « langue » de `bench/interface-charge` |
| `GUI-F10` lots fragmentés | liaison unique, découpe dans le shader, pas de couches numérotées (§3.10) | `draws_do_not_grow_with_elements` |
| `GUI-F11` triple arbre | un seul arbre, dans l'ECS ; un écran est un document compilé (§3.2) | D1 |
| `GUI-F12` verrous larges | aucun verrou sur le chemin de l'image ; aucune attente d'un tampon de dessin (§5) | relecture ; `ui_stage_never_waits` |
| `GUI-F13` texte non mémorisé | forme gardée par contenu, jamais recalculée sans changement (§3.8) | `text_shaped_once_per_content` |
| `GUI-F14` mécanismes empilés et exclusifs | un seul mécanisme, sans réglage global qui change les règles (§3.3) | relecture |
| `GUI-F15` observation limitée aux outils d'éditeur | arbre, états, compteurs, régions abîmées, tuiles par commande, sans fenêtre (§9) | test de parité ; `ui.tree.get` sur un hôte sans fenêtre |
| `EDT-F3` (spec éditeur) un viewport temps réel repeint tout | §3.11 | `bench/editeur-vue-3d` |
| `EDT-F4` (spec éditeur) panneaux qui sondent leurs objets | alimentations par événements de document (§3.4) | `feed_reads_nothing_when_unchanged` |

## 8. Techniques appliquées

Le chemin de chaque plateforme est à la table du §3.19.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-UI-1` arbre retenu dans l'ECS, aspects, abonnements, hors de la photo ; immédiat en module de débogage | MUST | oui | §3.2, §3.3, §3.4 ; `ui_debug` (§3.13) | à mesurer (`prep-ui-reactivite`) |
| `T-UI-2` Taffy derrière nos types, murs, coupée au repos, budget, tâches de fond | MUST | oui | §3.6 | à mesurer (`prep-ui-mise-en-page`) |
| `T-UI-3` pile Parley, formage en tâche de fond, cache par contenu, jeu minimal de polices | MUST | oui | §3.8 ; polices livrées : question 9 | à mesurer (`prep-ui-ecritures`) |
| `T-UI-4` texte à deux chemins (atlas calé, courbes Slug), frontière par banc | MUST | oui | §3.8 | à mesurer (`prep-ui-texte`) |
| `T-UI-5` formes par instances, icônes comme glyphes, composition à la résolution de l'écran au blanc de papier, couche gardée tranchée par banc | MUST | oui, la couche gardée en **hypothèse** (tuiles + couche vivante), tranchée par le banc | §3.10, §3.11, §3.8 | à mesurer (`prep-ui-couche`) |
| `T-UI-6` Vello en module, jamais sur le chemin du jeu ; `vello_cpu` pour les captures et la CI sans carte | SHOULD | plus tard (P8, `ui_vector`) ; **écart déclaré** pour les captures (§13.1) : le dessinateur de référence les fait en P3b, parce qu'il trace les mêmes enregistrements que la carte | §3.10 | conçu |
| `T-UI-7` accessibilité dans le modèle, arbre à la demande, portée utilisateur, minimums XAG, contrôles | MUST | oui | §3.17 | à mesurer (`prep-ui-a11y`) |
| `T-UI-8` lecteur d'écran intégré des consoles | SHOULD | plus tard (P6b) | point d'accroche : l'arbre `Semantics` | conçu sans être mesuré |
| `T-UI-9` navigation à arêtes puis spatiale, focus par joueur, IME, tactile, manette, chemins stables, actions par commandes `ui.*` | MUST | oui | §3.7, §9 ; iOS, Android : lot mobile | macOS à mesurer ; autres conçus sans être mesurés |
| `T-UI-10` localisation Fluent et ICU4X, début et fin, pseudo-langue | SHOULD | oui | §3.8, §3.6 | conçu ; essai de pseudo-langue |
| `T-UI-11` panneaux du monde à trois modes | MUST | **sa part** : le mécanisme (tuiles abîmées, courbes) ; les trois modes en P6b | §3.14 | conçu |
| `T-UI-12` conversion web | NICE | non (P8b) | table « Export web » | — |
| `T-GPU-4` un seul appareil pour la scène et l'interface | MUST | oui | l'interface vit sur l'appareil principal ; la vue 3D lue sans copie (§3.11) | à mesurer (`bench/editeur-vue-3d`) |
| `T-GPU-1` liaison unique | MUST | oui (sa part) | images nommées par indice ; aucun lot cassé par une texture (§3.10) | à mesurer |
| `T-PIL-1` registre unique | MUST | oui | commandes `ui.*` déclarées par le module `ui` (§9) | essais |
| `T-PIL-2` sans fenêtre | MUST | oui | dessinateur de référence, entrées simulées, `ui.capture` (§3.10) | essais en CI |
| `T-PIL-3` parité des surfaces | MUST | oui | parité des commandes `ui.*` ; `ui_intents_resolve_commands` ; `ui_assistive_actions_are_commands` | essais en CI |
| `T-REG-1` registre unique de réglages | MUST | oui | jetons et réglages `ui.*` déclarés une fois (§9, « Réglages ») | C-9 |
| `T-LAT-12` interface au blanc de papier ; écran de calibration | SHOULD | oui | §3.11 ; écran de calibration au lot `ui-ecrans-moteur` | conçu ; à vérifier à l'écran de la machine de mesure |
| `T-CPU-22` énergie par image | SHOULD | oui (mesure) | troisième mesure de `prep-ui-couche` | à mesurer |
| `T-ECS-2`, `T-ECS-3` relation de première classe, création en masse | MUST | employées | lien ordonné ; un écran = un lot de création | `prep-ecs-masse` (cas 10 000 éléments) |
| `T-EDI-9` un seul composant de graphe et de courbes | MUST | **sa part** : la surface libre commune (§3.15.2) ; les composants à `editeur.md` | §3.15.2 | `prep-editeur-graphe` |
| `T-EDI-6` fenêtres détachables, redessin à la demande, aucun rendu au repos | MUST | **sa part** : une racine par fenêtre, aucune image au repos | §3.2, §3.12 | `bench/editeur-au-repos` |
| `T-EDI-7` manipulateurs écrits par nous au-dessus de `t3dd_ui`, sélection par le tampon de visibilité | MUST | **sa part** : ce que ce socle leur fournit, soit le tracé par-dessus une vue (genre `Stroke` dans la couche vivante, au-dessus d'un élément `View`), le survol par `moves = over` et la vue « à l'interface » (`input_owner = ui`, §3.7), le geste (début, mises à jour, fin) ; les manipulateurs eux-mêmes et la lecture du tampon de visibilité sont à `editeur.md` | §3.7, §3.10 | conçu |
| `T-EDI-3` toute action de l'éditeur est une commande enregistrée, l'auteur inscrit | MUST | **sa part** : chaque intention d'élément devient une commande (§3.5), aucune autre voie d'écriture ; l'auteur (personne, agent) vient du contexte de commande de `commandes.md` | §3.5, §9 | `ui_intents_resolve_commands` |
| `T-EDI-19` un panneau d'extension est une donnée dessinée par l'hôte | MUST | **sa part** : un panneau est un document d'écran (§3.2), qui ne peut nommer que des genres inscrits et ne peint jamais (§3.5) ; l'extension elle-même est à P8 | §3.2, §3.5 | conçu |
| `T-EDI-1`, `T-EDI-2`, `T-EDI-4`, `T-EDI-5`, `T-EDI-8`, `T-EDI-11`, `T-EDI-15`, `T-EDI-18` (jouer dans un processus enfant ; l'éditeur absent du jeu livré ; historique et fusion des gestes ; inspecteur ; recherche ; recompilation des shaders en fond ; séquenceur sans état ; extensions) | MUST, SHOULD pour T-EDI-8 | **à `editeur.md`** ; ce socle y contribue par la vue lue sans copie (T-EDI-1), un module `ui` sans rien de l'éditeur (T-EDI-2), le geste fusionné par `commandes.md` (T-EDI-4), les formulaires tirés d'un schéma (T-EDI-5), la ligne de temps sur la surface libre (T-EDI-15) | §3.11, §3.13, §3.5, §3.15.2 | — |
| `T-RND-21`, `T-RND-29`, `T-PHY-16`, `T-EFX-23` (aperçu de matière et import, visualisations des ombres, affichage de débogage physique, outil d'auteur des effets) | MUST, SHOULD pour T-PHY-16 | **à `editeur.md`** et à leurs chantiers ; ce socle leur donne ses composants, la surface libre (graphe de valeurs des effets) et les vues | §3.15 | — |
| `T-LAT-6`, `T-CPU-5` rien de bloquant, pas de verrou | MUST | oui | §5, §3.22 | essais ; `gate_reads_snapshot_while_published` |

Aucune technique MUST du chantier n'est en écart : T-UI-5 prend une hypothèse pour sa couche gardée,
que le banc tranche (§13.2), T-UI-11 n'a ici que sa part (le reste est à P6b, comme le brief le
dit), et les T-EDI, T-RND-21, T-RND-29, T-PHY-16 et T-EFX-23 du brief de P3b sont à `editeur.md` pour
ce qui n'est pas la part de ce socle (lignes ci-dessus). Une SHOULD est en écart déclaré : T-UI-6 pour
les captures (§13.1).

### État de l'art

Recherches du 2026-11-30 (registre des crates, documentation des crates, pages des projets), en plus
des sources de l'étude, consultées le 2026-11-18. Aucun nom ni détail du projet n'a été donné aux
services interrogés.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Glyphes en courbes exactes sur la carte, avec dilatation dynamique ; brevet versé au domaine public, shaders de référence MIT | E. Lengyel, « A Decade of Slug », terathon.com, 2026-03-17 ; JCGT 6(2), 2017 (étude §2.4) | texte net à toute échelle, en perspective, zoomé ; aucun accroc au premier affichage d'un glyphe | oui (DEC-191) | `prep-ui-texte` |
| Encodage compact des contours pour la carte | HarfBuzz, module `hb-gpu`, PR n° 5878, fusionnée le 2026-03-28 (étude §2.4) | idées d'encodage des bandes | lu, pas pris (C) | — |
| Éditeur de texte de Parley : composition de la méthode de saisie, déplacements visuels, lignes dures | docs.rs, `parley` 0.13.0 (`editing::PlainEditorDriver`), publié le 2026-11-12, lu le 2026-11-30 | saisie composée et droite à gauche sans écrire un moteur d'édition | oui (§3.15.3) | essais d'acceptation de `edit.rs` de l'aperçu ; `prep-ui-ecritures` |
| Mise en page sur un stockage à soi, avec le cache de Taffy | docs.rs, `taffy` 0.16.1 (publié le 2026-11-30 ; interface de bas niveau, trait de cache, `compute_cached_layout`), lu le 2026-11-30 | aucun second arbre ; recalcul partiel | oui (§3.6) | `prep-ui-mise-en-page` |
| Arbre accessible poussé, incrémental, à la demande | crates.io, `accesskit` 0.25.2 et `accesskit_winit` 0.34.2, 2026-10-25, lus le 2026-11-30 | accessibilité par défaut à coût nul sans client | oui (§3.17) | `prep-ui-a11y` |
| Image gardée en tuiles, tuiles pleines sans pixels ; et ce qu'il ne faut pas faire : invalider en comparant les primitives à l'image d'avant (invalidations fausses d'écran entier, bogues Mozilla 1642308, 1667500, 1519667) | sources de WebRender (Firefox), `tile_cache`, et bogues Mozilla, consultés le 2026-11-30 | un écran immobile n'est plus retracé ; un défilement ne retrace que ce qui entre | oui, avec des **drapeaux exacts**, jamais de comparaison de listes | `prep-ui-couche` |
| Interface en primitives instanciées calculées dans le shader, redessinée entière à chaque changement | Zed, « Leveraging Rust and the GPU to render user interfaces at 120 FPS » (2023) ; étude éditeur §2.2 (GPUI, 2026) | la forme des primitives (rectangles arrondis, ombres, glyphes) | oui pour les primitives ; **dépassé** par les tuiles et la couche vivante (rien retracé au repos, ni hors de la région abîmée) | `bench/interface-charge` |
| Ombre de rectangle arrondi en forme close (flou gaussien approché sans passe) | E. Wallace, « Fast Rounded Rectangle Shadows », madebyevan.com (2016), pratique courante | ombres de ce qui flotte sans passe de flou | oui (genre `Shadow`) | essai d'or contre le dessinateur de référence |
| Interface dans l'ECS avec Taffy, Parley et AccessKit | Bevy 0.20, 2026-10-08 (étude éditeur §2.2) ; Linebender, bilan du premier trimestre 2026 | confirme la pile | oui (la pile) ; **dépassé** : redessin à la demande et couche gardée | — |
| Présenter seulement les régions changées ; vue 3D en couche du compositeur du système | Khronos, `VK_KHR_incremental_present` (registre, révision 2, consulté le 2026-11-30) ; DXGI `Present1` à rectangles changés ; sous-couches de Core Animation, DirectComposition, sous-surfaces de Wayland | quand seule la vue 3D bouge, l'interface n'est même plus relue par la composition | **plus tard** : demande à `presentation.md` pour P8 (§13.5) | `bench/editeur-vue-3d` (P8) |
| Vello hybride : chemins préparés sur le processeur, peints sur la carte, sans calcul | Linebender, bilan du premier trimestre 2026 ; `vello_hybrid` 0.2.0 (août 2026), « qualité bêta » (étude §2.5) | panneaux vectoriels lourds de l'éditeur | plus tard (P8, `ui_vector`) | `prep-ui-vecteurs` |
| Lots limités par le nombre de textures et les masques | documentation Unity 6, « Optimizing performance » (étude §2.1) | — | **dépassé** : liaison unique, découpe dans le shader | `draws_do_not_grow_with_elements` |
| Mise en page dans une arène sans allocation | Clay, README (étude §2.2, non daté) | la voie « maison » comparée à Taffy | à trancher | `prep-ui-mise-en-page` |
| Lisibilité et contrastes minimaux | Microsoft Learn, Xbox Accessibility Guidelines 101, 102, 112, page mise à jour le 2026-11-13 (étude §2.3, §2.8) | défauts de taille et de contraste | oui (réglages `ui_access.*`) | `access_check_every_example_screen` |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md`. L'étude `trillion3d-interface.md` a été lue en entier ; le
source de l'éditeur web n'a pas été relu pour ce design (T3D-11 : sa mise à jour est la première étape
du chantier, par un lecteur).

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Tout vient de jetons ; aucune couleur hors de la table ; contrastes mesurés par des essais | retenu : jetons = réglages, défauts de la charte ; essais de contraste (§3.9) | `theme_contrasts_meet_minimums` ; `dev.hardcoded.check` |
| Accent calibré et dérivés recalculés quand l'utilisateur change l'accent | retenu : `derive_accent`, une règle écrite une fois | `accent_derivation_keeps_contrast` |
| Le contrôle grisé garde sa bulle et dit quoi activer (`aria-disabled`, jamais `disabled`) | retenu : `Availability::Refused` distinct d'`Inert` (§3.5) | `refused_control_keeps_its_tooltip` |
| Une seule bulle globale, délai de 1 000 ms, grâce de 100 ms, fermeture à Échap et au défilement | retenu ; valeurs en réglages (indices, T3D-9) | `tooltip_opens_after_delay_without_images_before` |
| Listes virtualisées : 20 000 fichiers aussi vite que 20 | **dépassé** : 10⁵ rangées, hauteurs variables, aucune allocation au défilement (§3.15.1) | `rows_scroll_100k_allocates_nothing` ; `bench/interface-charge` |
| « Une liste qui avait repris un survol » (défaut corrigé) | retenu : une rangée de liste n'a pas de survol, règle du composant | `list_row_has_no_hover` (au lot du composant, `editeur.md`) |
| Sections repliées démontées (un corps replié ne coûte rien) | retenu : un composé ne crée les enfants d'un corps qu'ouvert | `folded_section_has_no_children` |
| Un geste continu = un seul pas d'annulation | retenu : début, mises à jour, fin d'un geste (§3.5) | `number_drag_is_one_undo_step` (avec `commandes.md`) |
| Aucun texte en dur ; quinze langues ; pseudo-langue ; garde automatique | retenu : clés de texte (`scene.md` refuse le littéral), pseudo-langue en contrôle (§3.8) | `pseudo_locale_every_screen` ; `ui_screen_literal_text_refused` |
| Solveur de mise en page pur ; choix sous le pointeur par le solveur, jamais par le système de fenêtres | retenu : mise en page à part, grille de choix tirée des mêmes rectangles (§3.6, §3.7) | `hit_uses_layout_rects` |
| Ancre, pivot, décalage ; tailles fixes, en part, selon le contenu, remplir | retenu dans `LayoutRules` (§3.6), sous nos noms | essais de mise en page |
| Les résolutions de composition sont une référence d'édition, jamais un facteur | retenu : la racine se résout contre sa vraie taille | `root_resize_does_not_rebuild` |
| En jeu, les liaisons sont relues à chaque image | **dépassé** : abonnements (§3.4) | `feed_reads_nothing_when_unchanged` |
| Format `.ui.json` à schéma | **dépassé** : un écran est un document de scène ; la conversion se fait à l'export (DEC-060) | — |
| Aucun anneau de focus | **à décider** (question 8) : l'état « focus visible » existe ; le mainteneur choisit ce qu'il dessine | `focus_visible_only_after_keys` |
| Écarts au modèle traités comme des défauts (barres refaites à la main dans des panneaux) | retenu et **imposé** : contrôle « une seule écriture » (§3.5) | `dev.ui.single_writing` |
| Hauteur de ligne de 1,25 × la taille dans l'interface de jeu | indice (origine non établie dans l'étude) : défaut de `ui.text.line_height_permille`, à mesurer | essais de mise en page du texte |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| arbre d'éléments, écrans, composants | gardée | chemin 1 (Trillion3D) : l'arbre se convertit en éléments de page avec ARIA (T-UI-12, P8b) ; chemin 2 : notre moteur dessine lui-même (DEC-215) |
| dessin par instances, tuiles, couche vivante | réduite | chemin 1 : le navigateur dessine les éléments de page ; chemin 2 : WebGPU, tuiles gardées |
| texte en courbes exactes, atlas calé | réduite | chemin 1 : polices du navigateur, polices livrées embarquées ; chemin 2 : gardé |
| saisie composée, presse-papiers | gardée | par le navigateur (presse-papiers sous permission) |
| accessibilité | gardée | chemin 1 : ARIA ; chemin 2 : à décider en P8b |
| plusieurs fenêtres, glisser entre fenêtres | perdue | une page : l'export dit ce qu'il retire |
| dépôt de fichiers depuis le système | gardée | glisser-déposer du navigateur |
| HDR, blanc de papier | réduite | selon le navigateur ; repli SDR dit |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaine `ui` (`commandes.md` §3.18.2) ; chaque élément se
nomme par son **chemin stable** (`<racine>:<écran>/<id>/…`, argument de genre `ui_path`). Toutes ces
commandes marchent **sans fenêtre** (dessinateur de référence). Classes d'effet de `commandes.md` :
`observe` (lire), `control` (changer l'état de l'interface), `persist` (écrire un fichier de
l'utilisateur). Aucune commande de ce domaine ne change un document elle-même : celles qui le font
passent par la commande que l'élément déclare (§3.5), qui porte sa propre classe et sa propre marque.

**Les commandes destructrices** (`commandes.md` amendement 43, points 60, 62, 67 et 69 ; DEC-270,
DEC-274). Chaque commande `ui.*` qui retire ou remplace quelque chose qui existe (un état de
l'interface compris : une racine, un écran et ses brouillons, une valeur posée, le focus, un
raccourci, le presse-papiers, un fichier) se déclare `destructive` et dit son **retour** (`way_back`,
colonne « Destructrice ? » : `oui :` puis le retour), ou porte la marque « ne peut pas être annulée »
(`no_way_back`). Le moteur **garde de quoi revenir là où cela coûte peu** (DEC-270) : fermer un écran
ou une racine garde ses brouillons, la place de ses défilements et son focus dans une petite réserve
(`ui.drafts.keep_closes` fermetures, au plus `ui.drafts.keep_bytes` octets), et le résultat rend l'appel
qui les remet ; changer une valeur d'interface rend l'appel qui remet l'ancienne. **Aucune commande
`ui.*` ne porte la marque** aujourd'hui, et aucune ne fait perdre le travail d'une personne sans
retour. Ce que l'interface **montre** de la marque des autres commandes : §3.5, « La marque avant
d'agir ».

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `ui.status` | — | modules pris, chemins pris et bloqués (§3.19) avec leur raison, dessinateur (carte ou référence), client d'assistance branché | `observe` | non | — |
| `ui.stats` | `root?`, `window_images?` | passages de l'étape, aspects salis par sorte, éléments, primitives, plages envoyées, tuiles vivantes et retracées, éléments vivants, dessins, formes en attente, glyphes en courbes faute d'atlas, dépassements de budget, croissances comptées, temps processeur de l'étape et temps de carte | `observe` | non | — |
| `ui.root.list`, `ui.root.get` | `root?` | racines, leur cible, leurs entrées (taille, échelle et sa règle, zone sûre, direction, langue, densité, thème), celles qui sont posées par commande et la valeur de la plateforme qu'elles cachent, l'instantané de choix (taille, cellules, cellules pleines) | `observe` | non | — |
| `ui.root.open` | `target` (`window` et sa fenêtre, `player_share` et son joueur, `offscreen` et sa taille en pixels), `inputs?` (les entrées du §3.2 à poser d'emblée) | identifiant de la racine | `control` ; ouverte à un point de service, hors de l'image ; une racine `offscreen` sert les essais, les captures et un hôte sans fenêtre (EX-15) | non (n'ajoute que ; `ui.root.close` la retire) | `ui.root.opened` |
| `ui.root.close` | `root` | `way_back` : l'appel `ui.root.open` avec la même cible, ses entrées et `restore` (l'identifiant de ce qui est gardé) | `control` ; ferme ses écrans d'une destruction ; un brouillon en cours rend `Cancelled`, **gardé** dans la réserve des brouillons avec la place des défilements et le focus ; la racine d'une fenêtre se ferme aussi avec sa fenêtre | oui : `undone_by = result` (`ui.root.open` avec `restore`, valable tant que la réserve garde cette fermeture) | `ui.root.closed` |
| `ui.root.set`, `ui.root.reset` | `root`, au moins un de `safe_area` (quatre bords en points), `scale` ou `scale_rule` (§3.2), `direction`, `locale`, `density`, `theme`, `size` (racine `offscreen` seulement) ; `reset` : `root`, `which?` | les entrées effectives ; `way_back` : l'appel qui remet les entrées d'avant | `control` : pose une entrée de racine **par-dessus** la valeur de la plateforme, pour simuler une zone sûre de téléviseur ou de téléphone, une échelle, une direction d'écriture, sans toucher à l'écran ; ne salit que ce qui dépend de l'entrée (EX-10) ; `reset` rend la valeur de la plateforme | oui : `undone_by = result` (`ui.root.set` avec les valeurs d'avant, ou `ui.root.reset` s'il n'y en avait pas) | `ui.root.changed` |
| `ui.animation.list` | `root?` ou `path?` | animations en cours : élément, propriété, valeurs de départ et d'arrivée, heure de départ, durée, courbe, origine (déclarée par l'élément, posée par son composant, jouée par commande) | `observe` | non | — |
| `ui.animation.play` | `path`, `prop` (couleur, opacité, décalage, échelle), `to`, `from?`, `duration_ms?`, `curve?` | `way_back` : l'appel qui remet la valeur et l'animation d'avant | `control` : la même animation de peinture que celle d'un composant (§3.10), évaluée dans le shader ; elle remplace celle qui courait sur la même propriété ; `ui_access.reduce_motion` la ramène à zéro | oui : `undone_by = result` | `ui.animation.ended` à sa fin |
| `ui.animation.stop` | `path`, `prop?`, `to` (`end`, `start`, `current`) | `way_back` : l'appel `ui.animation.play` qui reprend où elle en était | `control` : l'élément prend la valeur dite et quitte la couche vivante s'il n'y a plus rien à animer | oui : `undone_by = result` | `ui.animation.ended` |
| `ui.hit.get` | `root`, `point` (en points de la racine), `player?` | l'élément sous le point et sa chaîne jusqu'à la racine (chemins stables), la route que la porte donnerait à un appui et à un mouvement (`ui`, `game`, `both`), la cellule lue (pleine ou non), la prise du pointeur et du clavier du joueur | `observe` : lu sur l'instantané publié, celui que lit la porte (§3.7) | non | — |
| `ui.file_dialog.open` | `kind` (`open_file`, `open_files`, `save_file`, `pick_folder`), `root` (la fenêtre parente), `title_key?`, `filters?` (noms et extensions), `start?` (dossier), `name?` (pour `save_file`), `reply` (la commande qui reçoit le ou les chemins, et son gabarit d'arguments) | l'identifiant de la demande | `control` : la boîte du système s'ouvre sans attendre (§3.15.7) ; à la réponse, `reply` est jouée avec le chemin, comme si une personne l'avait tapée ; « Annuler » ne joue rien ; sans boîte du système (console, hôte sans fenêtre), refusé avec sa raison (`ui.file_dialog_absent`) | non (c'est `reply` qui écrit, avec sa classe) | `ui.file_dialog.answered`, `ui.file_dialog.cancelled` |
| `ui.screen.list` | `root?` | écrans ouverts et leur document | `observe` | non | — |
| `ui.screen.open` | `root`, `screen` (document), `under?`, `restore?` (ce qu'une fermeture a gardé) | chemin de la racine de l'écran | `control` : un lot de création ; avec `restore`, les brouillons, les défilements et le focus gardés sont remis | non (n'ajoute que) | `ui.screen.opened` |
| `ui.screen.close` | `path` | `way_back` : l'appel `ui.screen.open` avec le même document et `restore` | `control` : une destruction de l'arbre ; un brouillon en cours rend `Cancelled`, **gardé** dans la réserve des brouillons (DEC-270 : garder coûte peu, un texte de champ) | oui : `undone_by = result` (`ui.screen.open` avec `restore`, valable tant que la réserve garde cette fermeture) | `ui.screen.closed` |
| `ui.tree.get` | `path` ou `root`, `depth?`, `fields?` (règles, rectangle, état, disponibilité, sens, alimentations, intentions) | l'arbre, en JSON | `observe` | non | — |
| `ui.element.get` | `path` | propriétés, rectangle placé, état du composant, disponibilité, sens, plage de peinture | `observe` | non | — |
| `ui.element.set` | `path`, `value`, `player?` | réponse de la commande déclarée | **comme l'utilisateur** : la valeur passe par l'intention de l'élément, donc par sa commande et l'annulation (l'action d'assistance « poser une valeur ») | selon la commande déclarée | ceux de la commande ; `ui.value.committed` |
| `ui.element.prop.set` | `path`, `prop` (visible, disponibilité et raison, jeton de style, clé de texte, règle de place, `input_owner`, `moves`), `value` | `way_back` : l'appel qui remet la valeur d'avant | `control` : propriété d'interface, hors document | oui : `undone_by = result` | — |
| `ui.element.activate` | `path`, `player?` | réponse de la commande déclarée | comme un appui | selon la commande déclarée (sa marque et son retour) | `ui.element.activated` |
| `ui.element.focus` | `path`, `player` | `way_back` : l'appel qui rend le focus d'avant | `control` | oui : `undone_by = result` | `ui.focus.changed` |
| `ui.element.scroll` | `path` (le conteneur), `to` (clé de rangée, décalage, ou l'élément à amener en vue) | `way_back` : l'appel qui remet le défilement d'avant (la rangée d'ancre et son décalage) | `control` | oui : `undone_by = result` | — |
| `ui.focus.get`, `ui.focus.next`, `ui.focus.prev`, `ui.focus.move` | `player`, `direction?` | l'élément focalisé ; pour les trois derniers, `way_back` : `ui.element.focus` sur l'élément d'avant | `observe` ; `control` pour les trois derniers (navigation, §3.7) | `get` : non ; les trois autres : oui, `undone_by = result` | `ui.focus.changed` |
| `ui.input.simulate` | `root` ou `path`, une suite d'événements (pointeur, touche, texte, préédition, molette, toucher, geste) datés ou non, `player?`, `settle?` | ce que la porte a routé, élément par élément, et les commandes jouées avec leur `way_back` | `control` : **par la même porte** que l'entrée réelle (PIL-13) | selon les commandes que les événements font jouer (chacune sa marque et son retour, rendus dans le résultat) ; le focus et le survol déplacés se rendent par `ui.element.focus` | ceux des composants touchés |
| `ui.drag.simulate` | `from` (chemin), `to` (chemin), `zone?` (avant, dans, après), `operation?` | la réponse de la commande du dépôt | `control` : une session complète, par la porte | selon la commande du dépôt | `ui.drop` |
| `ui.overlay.list`, `ui.overlay.close` | `root`, `which?` (une surcouche, la plus haute, toutes) | la pile ; pour `close`, `way_back` : l'appel `ui.screen.open` avec `restore` pour un dialogue qui tenait un brouillon | `observe` ; `control` : un menu, une bulle ou une notification fermés n'ont rien à garder (l'élément qui les ouvre les rouvre) ; un dialogue garde ses brouillons comme un écran | `list` : non ; `close` : oui, `undone_by = result` | `ui.overlay.closed` |
| `ui.menu.get` | `model` (un modèle de menu) | les rangées résolues : libellé, raccourci, coche, grisure et raison | `observe` | non | — |
| `ui.menu.choose` | `model`, `row` (identifiant stable) | la réponse de la commande de la rangée | comme un choix dans le menu natif ou dessiné : la même commande ; refusé si la rangée est grisée, avec sa raison | selon la commande de la rangée (sa marque, montrée sur la rangée, §3.5) | ceux de la commande |
| `ui.shortcut.list` | `scope?` | liaisons effectives et leur origine | `observe` | non | — |
| `ui.shortcut.set`, `ui.shortcut.reset` | `scope`, `chord`, `command?` | conflits refusés en les nommant (`ui.shortcut_conflict`) ; `way_back` : le raccourci d'avant, rendu par le résultat | `persist` (portée `user`, par le registre des réglages) ; essai à blanc | oui : `undone_by = "ui.shortcut.set"` (le raccourci d'avant, rendu par le résultat) | `setting.changed` |
| `ui.clipboard.get`, `ui.clipboard.set` | `text?` | le texte ; pour `set`, `way_back` : l'appel qui remet le texte d'avant | `observe` (droit à part : refusé par défaut à un agent MCP, PIL-9, le presse-papiers contient des données de la personne) ; `control` (même droit à part pour un agent) : le service lit d'abord le texte que tient le presse-papiers (jusqu'à `ui.clipboard.max_bytes`) et le garde pour le retour ; s'il tient autre chose que du texte (une image, des fichiers), un agent est refusé avec la raison (`ui.clipboard_not_text`) et la copie d'une personne dans un champ (l'intention `Copy`) le remplace comme le fait toute application | `get` : non ; `set` : oui, `undone_by = result` | — |
| `ui.control.list` | — | genres inscrits, leur rôle et leur forme (feuille, composé) : la liste « une seule écriture » | `observe` | non | — |
| `ui.capture` | `root` ou `path`, `scale?`, `background?`, `to?` (un fichier) | une image PNG, l'interface seule : ses octets, ou le chemin du fichier écrit | sans `to` : `observe` (les octets dans la réponse) ; avec `to` : `persist` (un fichier écrit par `PersistCtx::replace_files`, `commandes.md` §3.4) ; par la carte, ou le dessinateur de référence sans carte | sans `to` : non ; avec `to` sur un fichier qui existe : oui, `undone_by = "backup.restore"` (la copie que garde `replace_files`) | — |
| `ui.image.register`, `ui.image.release` | `register` : `rgba8` (octets), `size` ; `release` : `image` | l'identifiant de l'image (`UiImageId`) | `control` : `register` copie les pixels dans une texture, hors de l'image, et la tient pour l'appelant ; `release` lâche cette tenue (l'image part quand plus aucun élément ne la nomme, après le compteur de la carte, §3.10) | `register` : non (n'ajoute que) ; `release` : oui, `undone_by = result` (l'appel `register` avec les pixels gardés, jusqu'à `ui.image.keep_bytes`, ou qui reprend la texture gardée) | — |
| `ui.layer.get` | `root` | couches, tuiles (vivantes, pleines, vides), éléments vivants, dernières régions abîmées | `observe` | non | — |
| `ui.text.get` | — | polices chargées et replis par écriture, cache de formes (taille, éléments tenus), atlas (pages, pression), magasin de courbes | `observe` | non | — |
| `ui.cache.trim` | `which` (formes, atlas, tuiles, courbes) | ce qui a été rendu | `control` (pour les bancs et les essais) : ne rend **que ce que rien ne tient** (formes qu'aucun élément vivant ne tient, pages d'atlas non servies depuis `ui.atlas.keep_ms`, tuiles hors de vue, courbes non tenues) ; rien d'affiché n'est retiré, le prochain usage refait | non : rien de ce qui existe pour un élément n'est retiré ni remplacé (son essai à blanc rend `bytes_removed` nul sur ce qui est tenu, `unmarked_commands_replace_nothing`) | — |
| `ui.locale.check` | `locale`, `root?` | clés absentes, textes coupés, textes restés en dur, sous la pseudo-langue si demandé | `observe` | non | — |
| `ui.check.access` | `root`, `profile?` (famille d'appareil) | textes sous le minimum, contrastes insuffisants, focalisables sans nom, ordre de focus rompu | `observe` | non | — |
| `ui.a11y.tree.get` | `root` | l'arbre accessible tel qu'un client le recevrait (construit pour la réponse, rendu après) | `observe` | non | — |
| `ui.feed.list` | `path` | alimentations de l'élément, leur source, leur dernière valeur | `observe` | non | — |
| `ui.calibration.open` | `root`, `player?` | — | `control` : ouvre l'écran de calibration du blanc de papier, qui écrit `present.hdr.paper_white_nits` par `setting.user.set` | non (n'ouvre qu'un écran ; le réglage écrit porte la marque de `setting.user.set`) | `ui.screen.opened` |
| `ui.remap.open` | `root`, `player` | — | `control` : ouvre le menu de remappage, bâti sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait` (`presentation.md`) | non (n'ouvre qu'un écran ; chaque ligne changée porte la marque de `input.row.*`) | `ui.screen.opened` |

Sujets d'événements (PIL-12), émis seulement quand la chose arrive : `ui.root.opened`,
`ui.root.closed`, `ui.root.changed`, `ui.element.activated`,
`ui.value.committed`, `ui.focus.changed`, `ui.screen.opened`, `ui.screen.closed`, `ui.overlay.opened`,
`ui.overlay.closed`, `ui.animation.ended`, `ui.drop`, `ui.paste_dropped` (collage arrivé après la
perte du focus), `ui.file_dialog.answered`, `ui.file_dialog.cancelled`,
`ui.over_budget` (étape reportée, regroupé par `ui.report_interval_ms`), `ui.text_late`,
`ui.atlas_pressure`, `ui.edit_grow`, `ui.cache_grow`, `ui.input_unclaimed` (une entrée que la porte a
donnée à l'interface et que l'interface ne prenait plus, §3.7 ; regroupé comme `ui.over_budget`),
`ui.hit_cell_full` (une cellule de la grille de choix pleine, §3.22), `ui.a11y.client` (branché,
débranché), `ui.control_role_taken` (au démarrage), `ui.shortcut_conflict` (au chargement).

**Rien n'est accessible uniquement par l'interface graphique** : chaque bouton, menu et raccourci de
l'éditeur est une `CommandRef` (`editor_buttons_are_commands`, `parity_ui_bindings`) ; chaque intention
d'élément résout une commande (`ui_intents_resolve_commands`) ; chaque action d'assistance a sa
commande (`ui_assistive_actions_are_commands`) ; ouvrir une racine, poser ses entrées, jouer une
animation, lire l'élément sous un point et ouvrir une boîte de fichiers du système ont chacun leur
commande (essai `ui_actions_have_commands`, qui parcourt l'API publique du §4 et demande une
commande pour chaque fonction qui change l'état). Ce qui ne peut pas être exposé : **rien** ; la
lecture du presse-papiers est exposée sous un droit à part.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le type `couleur` est une couleur sRVBA écrite en
hexadécimal (demandé à `reglages.md` s'il manque, §13.5). « Charte » : la valeur de
`trillion3d-interface.md`, provenance Trillion3D (T3D-9), point de départ à juger par le mainteneur.
« À mesurer » : le banc nommé tranchera ; la valeur est l'hypothèse prise.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `ui.theme.active` | choix `dark`, `light`, `system`, `contrast_dark`, `contrast_light` | `dark` ; charte (thème de référence) ; `system` suit le fait d'apparence du système, demandé à `presentation.md` (§13.5) | — | — | utilisateur | immédiat (palette, tuiles) | — |
| `ui.theme.<thème>.color.<jeton>` (jetons : `chassis`, `panel`, `surface`, `elevated`, `border`, `viewport`, `viewport_line`, `monitor`, `mesh`, `scrim`, `scrim_deep`, `text`, `muted`, `accent_ink`, `accent`, `accent_content`, `accent_hover`, `accent_soft`, `accent_veil`, `danger`, `warning`, `success`, `info`, `create`, `create_hover`, `create_content`, `domain.<sorte>` pour les quinze sortes, `axis.x`, `axis.y`, `axis.z`, `selection_outline`, `drop_accept`, `drop_refuse`) | couleur | charte §2.1 à §2.5, une valeur par thème ; thèmes à fort contraste : à `editeur.md` ; les noms des jetons de couleur sont des mots courants du métier qui disent ce qu'ils colorent (le châssis, le panneau, la surface, ce qui est élevé), gardés pour leur sens ; un jeton de repli `image_missing` (§3.10) s'ajoute | toute couleur ; les paires déclarées doivent tenir leur contraste (refus nommé sinon) | sRVBA | projet | immédiat (palette) | — |
| `ui.accent.custom` | couleur ou vide | vide : l'accent du thème | contraste du blanc dessus ≥ 4,5:1 après dérivation, sinon refus | sRVBA | utilisateur | immédiat | — |
| `ui.density.active` | choix `comfortable`, `compact` | `comfortable` ; charte §2.7 | — | — | utilisateur | étalé (mise en page des racines) | — |
| `ui.metric.<densité>.<gabarit>` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `header`, `tab`, `title_bar`, `rail`, `rail_button`, `rail_inset`, `row_stacked`, `row_filled`, `row_media`, `row_pad`, `slider_rail`, `slider_thumb`, `track_header`, `label_share_permille`, `label_max`) | entier | charte §2.7 (confort 28, 16, 20, 6, 12, 40, 40, 40, 48, 36, 14, 36, 44, 48, 4, 4, 14, 140, 300 ‰, 200 ; compact 24, 14, 18, 4, 8, 28, 32, 40, 42, 32, 14, 32, 38, 42, 4, 3, 12, 120, 300 ‰, 180) | 0 à 1 024 | points (‰ pour la part) | projet | étalé | — |
| `ui.radius.small`, `ui.radius.middle`, `ui.radius.large` | entier | 4, 6, 10 ; charte §2.8 | 0 à 64 | points | projet | immédiat (dessin) | — |
| `ui.border.width` | entier | 1 ; charte §2.8 | 0 à 8 | points | projet | immédiat | — |
| `ui.shadow.furniture`, `ui.shadow.floating` | (décalage, flou, opacité) | (1, 2, 25 %), (8, 24, 55 %) ; charte §2.8 | décalage 0 à 64, flou 0 à 128, opacité 0 à 100 % | points, % | projet | immédiat | — |
| `ui.space.<pas>` (`hair`, `tight`, `snug`, `normal`, `roomy`, `wide`) et `ui.space.bar_margin` | entier | 2, 4, 6, 8, 10, 12 ; 8 ; charte §2.7 (l'échelle des écarts et des marges, la marge d'une barre) | 0 à 256 | points | projet | étalé (mise en page) | — |
| `ui.icon.size.<taille>` (`tiny`, `small`, `normal`, `large`, `huge`) | entier | 12, 14, 16, 22, 32 ; charte §2.9 | 6 à 256 | points | projet | étalé | — |
| `ui.overlay_bar.blur`, `ui.overlay_bar.opacity_permille`, `ui.overlay_bar.opacity_hover_permille` | entier | 8 ; 800 ; 900 ; charte §2.8 (les barres posées sur la vue) | 0 à 128 ; 0 à 1 000 ; 0 à 1 000 | points ; ‰ | projet | immédiat (composition) | — |
| `ui.motion.curve` | quatre flottants (courbe de Bézier cubique, points de contrôle) | 0,25 ; 0,1 ; 0,25 ; 1 ; la courbe d'adoucissement par défaut des pages web, que la charte §2.8 nomme `ease` (valeur de la norme CSS des transitions) | chaque coordonnée 0 à 1 en abscisse, −2 à 3 en ordonnée | — | projet | immédiat | — |
| `ui.type.<style>.size`, `.weight`, `.family`, `.case`, `.tracking_permille`, `.tabular` (styles `micro`, `mini`, `tiny`, `note`, `body`, `field`, `text`, `heading`, `section`, `group`, `block`, `value`, `readout` ; nos noms, la correspondance avec les noms de la charte (`xs`, `sm`, `base`, `lg`) se fait à l'export, DEC-060) | entier, entier, choix, choix, entier, booléen | charte §2.6 (9, 10, 11, 12, 13, 14, 16, 18 ; graisses 400, 500, 600 ; capitales des titres de section ; chiffres tabulaires des lectures) | taille 6 à 96 ; graisse 100 à 900 ; interlettrage −200 à 500 ‰ | points, ‰ d'em | projet | étalé (texte) | — |
| `ui.text.line_height_permille` | entier | 1 250 ; indice de l'interface de jeu de Trillion3D (origine non établie) ; à mesurer | 800 à 3 000 | ‰ de la taille | projet | étalé | — |
| `ui.motion.duration_ms` | entier | 120 ; charte §2.8 | 0 à 2 000 | ms | projet | immédiat | — |
| `ui.blend_space` | choix `srgb`, `linear` | `srgb` : le rendu à l'œil de l'éditeur web, que le mainteneur compare (DEC-081) ; question 7 | — | — | projet | immédiat (tuiles retracées) | — |
| `ui.tooltip.delay_ms`, `ui.tooltip.grace_ms` | entier | 1 000, 100 ; charte §4.14 | 0 à 10 000 ; 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.tooltip.offset`, `ui.tooltip.max_chars` | entier | 8 points, 42 caractères ; charte §4.14 | 0 à 64 ; 10 à 200 | points, caractères | projet | immédiat | — |
| `ui.pointer.drag_threshold_px` | entier | règle : le seuil de glisser du système quand il se lit, sinon 4 (charte, l'aperçu) | 0 à 64 | pixels physiques | utilisateur | immédiat | — |
| `ui.pointer.double_ms` | entier | règle : l'intervalle de double clic du système, sinon 500 | 100 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.pointer.long_press_ms` | entier | règle : celui du système (toucher), sinon 500 | 100 à 3 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_ms` | entier | règle : la cadence du système, sinon 530 ; 0 = fixe ; fixe si `ui_access.reduce_motion` | 0 à 5 000 | ms | utilisateur | immédiat | — |
| `ui.caret.blink_stop_ms` | entier | 10 000 ; raison : un champ focalisé laissé seul ne doit pas produire d'images sans fin (D16) | 0 à 600 000 (0 : jamais d'arrêt) | ms | projet | immédiat | — |
| `ui.scroll.wheel_lines` | entier | règle : le nombre de lignes du système par cran, sinon 3 | 1 à 100 | lignes | utilisateur | immédiat | — |
| `ui.scroll.inertia_half_life_ms`, `ui.scroll.inertia_min_speed` | entier | 200 ms, 20 points/s ; à mesurer (sensation, comparée aux systèmes) | 10 à 5 000 ; 1 à 1 000 | ms, points/s | utilisateur | immédiat | — |
| `ui.nav.cross_axis_weight_permille` | entier | 3 000 ; à mesurer (essais de navigation sur les écrans d'exemple) | 0 à 100 000 | ‰ | projet | immédiat | — |
| `ui.nav.repeat_delay_ms`, `ui.nav.repeat_ms` | entier | règle : la répétition du clavier du système, sinon 400 et 100 | 50 à 2 000 ; 10 à 1 000 | ms | utilisateur | immédiat | — |
| `ui.nav.wrap` | booléen | `true` ; XAG 112 (retour au début d'une liste) | — | — | projet | immédiat | — |
| `ui.hit.cell_px` | entier | 64 ; à mesurer (`prep-ui-mise-en-page` : coût de la porte contre mémoire) | 8 à 1 024 | pixels physiques | moteur | rechargement (racine) | — |
| `ui.rows.overscan` | entier | 4 ; raison : une rangée de marge par moitié de cran de molette ; à mesurer | 0 à 256 | rangées | projet | immédiat | — |
| `ui.rows.estimate` | entier | règle : la hauteur de contrôle de la densité | 1 à 1 024 | points | projet | immédiat | — |
| `ui.surface.zoom_min`, `ui.surface.zoom_max` | flottant | 0,05 ; 8 ; raison : un graphe de 10⁴ nœuds tient à l'écran, une lettre de 12 points se lit à 96 points | 0,001 à 1 ; 1 à 1 000 | facteur | projet | immédiat | — |
| `ui.surface.cell` | entier | 256 ; à mesurer (`prep-editeur-graphe`) | 16 à 65 536 | points du contenu | projet | rechargement (surface) | — |
| `ui.surface.text_min_px` | flottant | 6 ; raison : sous six pixels une lettre ne se lit plus | 0 à 64 | pixels physiques | projet | immédiat | — |
| `ui.surface.wheel_per_doubling` | entier | 400 ; à mesurer (la notion de la charte règle 10, sa valeur `[à vérifier]` dans Trillion3D) | 10 à 10 000 | pixels de molette | utilisateur | immédiat | — |
| `ui.drag.open_delay_ms` | entier | 600 ; charte §5.5 | 0 à 10 000 | ms | utilisateur | immédiat | — |
| `ui.drag.edge`, `ui.drag.edge_speed` | entier | 24 points, 600 points/s ; à mesurer | 0 à 256 ; 10 à 10 000 | points, points/s | projet | immédiat | — |
| `ui.drag.ghost_opacity_permille` | entier | 400 ; charte §5.5 | 0 à 1 000 | ‰ | projet | immédiat | — |
| `ui.menu.submenu_delay_ms` | entier | règle : celui du système quand il se lit, sinon 200 | 0 à 2 000 | ms | utilisateur | immédiat | — |
| `ui.toast.duration_ms`, `ui.toast.max` | entier | 6 000 (l'aperçu), 5 ; à juger par le mainteneur | 500 à 600 000 ; 1 à 32 | ms, notifications | utilisateur ; projet | immédiat | — |
| `ui.overlay.max_depth` | entier | 8 ; raison : un menu, un sous-menu, un volet, une bulle, un dialogue et sa liste, avec marge | 2 à 64 | surcouches | moteur | immédiat | — |
| `ui.layer.mode` | choix `auto`, `tiles`, `live` | `auto` ; à mesurer (`prep-ui-couche`) | — | — | plateforme | rechargement (racines) | `live` au plus bas niveau si la mémoire est petite (règle) |
| `ui.live.promote_images`, `ui.live.demote_images` | entier | 3, 30 ; à mesurer (`prep-ui-couche`) | 1 à 1 000 | images | moteur | immédiat | — |
| `ui.tiles.px` | entier | 256 ; à mesurer (`prep-ui-couche`) | 32 à 2 048 | pixels physiques | plateforme | rechargement (racines) | — |
| `ui.tiles.format` | choix `rgba8_srgb`, `rgba16f` | `rgba8_srgb` ; raison : l'interface est une image sRVB (étude §2.10) | — | — | projet | rechargement | — |
| `ui.tiles.budget_bytes` | entier | règle : trois fois la somme des pixels des fenêtres ouvertes × 4 octets | 1 Mio à 4 Gio | octets | plateforme | immédiat (éviction) | plus bas aux niveaux bas (règle) |
| `ui.tiles.keep_margin` | entier | 1 ; raison : une tuile de marge rend un petit défilement gratuit | 0 à 64 | tuiles | moteur | immédiat | — |
| `ui.atlas.page_px` | entier | règle : la plus grande taille de texture de la carte, au plus 4 096 | 256 à 16 384 | pixels | plateforme | rechargement (atlas) | — |
| `ui.atlas.pages_max` | entier | règle : 8 sur une carte d'au moins 2 Gio, 2 sinon | 1 à 256 | pages | plateforme | immédiat | — |
| `ui.atlas.keep_ms` | entier | 2 000 ; raison : un glyphe vu il y a moins de deux secondes reviendra sans doute | 0 à 600 000 | ms | moteur | immédiat | — |
| `ui.text.atlas_max_px` | entier | 48 ; à mesurer (`prep-ui-texte`, DEC-191) | 0 à 512 (0 : courbes seules) | pixels physiques | projet | immédiat | — |
| `ui.text.subpixel_steps` | entier | 4 ; l'aperçu (quart de pixel) ; à mesurer | 1 à 16 | positions par pixel | projet | rechargement (atlas) | — |
| `ui.text.hinting` | choix `light`, `none`, `full` | `light` ; l'aperçu, DEC-191 | — | — | projet | rechargement (atlas) | — |
| `ui.text.lcd` | booléen | `false` ; étude §2.4 (pas un défaut caché ; repli en gris sur OLED) | — | — | utilisateur | rechargement (atlas) | — |
| `ui.text.cache_bytes` | entier | règle : 8 Mio, 32 Mio si la machine a plus de 16 Gio | 256 Kio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.text.sync_budget_us` | entier | 200 ; à mesurer (`prep-ui-ecritures`) | 0 à 10 000 | µs par étape | moteur | immédiat | — |
| `ui.curves.max_bands`, `ui.curves.cubic_tolerance_units` | entier ; flottant | 16 ; 0,5 unité de la police ; à mesurer (`prep-ui-texte`) | 1 à 64 ; 0,01 à 16 | bandes ; unités de dessin | moteur | rechargement (courbes) | — |
| `ui.curves.budget_bytes` | entier | règle : 16 Mio, 4 Mio sur une carte de moins de 2 Gio | 1 Mio à 1 Gio | octets | plateforme | immédiat | — |
| `ui.edit.reserve_bytes`, `ui.edit.multiline_reserve_bytes`, `ui.edit.undo_depth` | entier | 256, 4 096, 100 ; raison : un nom tient en 256 octets, un message court en 4 Kio | 16 à 16 Mio ; 1 à 10 000 | octets ; pas | projet | à la création d'un champ | — |
| `ui.drafts.keep_closes`, `ui.drafts.keep_bytes` | entier | 16 fermetures, 1 Mio ; raison : garder les brouillons, défilements et focus des dernières fermetures d'écran ou de racine coûte peu (des textes de champ) et rend chaque fermeture réversible (DEC-270) | 0 à 1 024 ; 0 à 256 Mio | fermetures ; octets | utilisateur | immédiat | — |
| `ui.image.keep_bytes` | entier | 16 Mio ; raison : une image lâchée par commande garde ses pixels pour son retour ; une image plus grosse se lâche quand même, et le retour garde alors la texture elle-même jusqu'à `ui.drafts.keep_closes` lâchers (aucune copie) | 0 à 1 Gio | octets | moteur | immédiat | — |
| `ui.clipboard.max_bytes` | entier | 1 Mio ; raison : un collage plus grand est refusé et dit, jamais coupé en silence | 1 Kio à 256 Mio | octets | projet | immédiat | — |
| `ui.locale` | identifiant de langue | règle : la langue du système, sinon `fr` (référence de la charte) | les langues livrées | — | utilisateur | étalé | — |
| `ui.locale.pseudo`, `ui.locale.pseudo_growth_permille` | booléen ; entier | `false` ; 400 (étude §2.9 : 30 à 50 %) | — ; 0 à 2 000 | — ; ‰ | session | étalé | — |
| `ui.instances.initial` | entier | 16 384 ; raison : un écran d'éditeur courant sans croissance | 256 à 16 777 216 | primitives par racine | moteur | à l'ouverture d'une racine | — |
| `ui.report_interval_ms` | entier | 1 000 ; même règle que `present.report_interval_ms` | 100 à 60 000 | ms | moteur | immédiat | — |
| `ui.scale.rule` | choix `density`, `shorter_side`, `width`, `height`, `fit`, `fill`, `steps` | racine de jeu : `shorter_side` ; racine d'éditeur et d'outil : `density` (§3.2) ; raison : un jeu garde ses proportions d'un écran à l'autre, un outil suit la densité comme une application du système | — | — | projet (par racine, `ui.root.set`) | étalé (mise en page des racines) | — |
| `ui.scale.reference_w`, `ui.scale.reference_h` | entier | 1 920, 1 080 ; la résolution à laquelle XAG 101 donne ses tailles minimales (étude §2.8) | 160 à 16 384 | points | projet | étalé | — |
| `ui.scale.min`, `ui.scale.max` | flottant | 0,5 ; 4 ; raison : en dessous, un texte de 12 points tombe sous 6 pixels ; au-dessus, un HUD de 1080p sur un écran de 8K | 0,1 à 1 ; 1 à 16 | facteur | projet | étalé | — |
| `ui.scale.steps` | liste de paires (taille de racine en points, facteur) | vide ; pour la règle `steps` seulement | au plus 16 paires ; tailles croissantes | points, facteur | projet | étalé | — |
| `ui.scale.snap_steps` | entier | 8 ; raison : un huitième de pixel par point garde les traits d'un pixel nets à toute échelle courante (1, 1,25, 1,5, 2) ; à juger à l'écran (C-11) | 0 à 64 (0 : aucun arrondi) | pas par unité | projet | étalé | — |
| `ui.hit.cell_entries` | entier | 16 ; raison : la profondeur d'un contrôle d'éditeur sous un point (racine, panneau, section, ligne, champ) avec marge ; à mesurer (`prep-ui-mise-en-page`) | 4 à 64 | entrées par cellule | moteur | rechargement (racine) | — |
| `ui.hit.read_retries` | entier | 4 ; même règle que `input.read_retries` (`presentation.md` §3.9) | 1 à 64 | relectures | moteur | immédiat | — |
| `ui.hit.claimed_chords` | entier | 64 ; raison : les raccourcis d'une portée de l'éditeur tiennent en quelques dizaines | 8 à 1 024 | accords | moteur | rechargement (racine) | — |
| `ui.text.raster_slabs` | entier | règle : quatre par worker de fond que l'ordonnanceur donne (`Scheduler::worker_counts`) | 1 à 1 024 | tampons | plateforme | rechargement (texte) | — |
| `ui_access.text_scale_permille` | entier | règle : le fait `platform.a11y.text_scale` quand le système le donne, sinon 1 000 ; `origin = "standard: charte §2.6, XAG 101"` | 850 à 1 400, par pas de 50 (charte §2.6) ; une famille d'appareils peut demander plus (`ui_access.min_text_px.*`) | ‰ | utilisateur (`writer = player`) | étalé (texte, mise en page) | — |
| `ui_access.contrast` | choix `standard`, `high` | règle : le fait `platform.a11y.high_contrast`, sinon `standard` ; `origin = "standard: XAG 102"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.color_vision` | choix `typical`, `protan`, `deutan`, `tritan`, `achromat` | `typical` (aucun système courant ne publie ce fait) ; `origin = "standard: Game Accessibility Guidelines, couleur"` | — | — | utilisateur (`writer = player`) | immédiat (palette) | — |
| `ui_access.reduce_motion` | booléen | règle : le fait `platform.a11y.reduce_motion`, sinon `false` ; `origin = "standard: XAG 117"` `[à vérifier : le numéro de la ligne directrice]` | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitles` | booléen | règle : le fait `platform.a11y.captions` quand le système le donne, sinon `false` ; `origin = "standard: Game Accessibility Guidelines, sous-titres"` | — | — | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.subtitle_scale_permille` | entier | 1 000 ; le dessin est à P6b | 500 à 3 000 | ‰ | utilisateur (`writer = player`) | immédiat | — |
| `ui_access.min_text_px.<famille>` (`console`, `desktop`, `mobile`, `xr`) | entier | 26, 18, 18, 18 ; XAG 101 (à 1080p ; mobile à 100 ppp, proportionnel) | 6 à 200 | pixels de référence | projet | immédiat | — |
| `ui_access.min_contrast_permille`, `ui_access.min_contrast_large_permille`, `ui_access.min_contrast_high_permille` | entier | 4 500, 3 000, 7 000 ; XAG 102 | 1 000 à 21 000 | ‰ de rapport | projet | immédiat | — |
| `ui_debug.show.damage`, `.tiles`, `.live`, `.walls`, `.hit` | booléen | `false` | — | — | session | immédiat | — |

`frame.ui.budget_permille` (budget de l'étape) appartient à `frame.md`. La famille `ui_access.*`
est **réservée** par `reglages.md` §3.18, qui n'y pose aucun nombre en P1 et renvoie à P3b : ce design
la **déclare** (lignes ci-dessus, module `ui_access`), dans la forme que la famille exige (`scope =
user`, `writer = player`, défaut dérivé des faits `platform.a11y.*`, `origin = "standard: …"`). Les
faits que ces règles lisent (`platform.a11y.text_scale`, `.high_contrast`, `.reduce_motion`,
`.captions`) sont ceux que `presentation.md` §3.18 publie, sous ces noms (relu le 2026-11-30).

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `UI_INSTANCE_BYTES` | 64 | format : la taille d'un enregistrement que les shaders lisent |
| `UI_CLIP_CHAIN_MAX` | 2 | structure : le nombre de découpes arrondies que le shader évalue par fragment |
| largeur de `TokenId` | 16 bits | structure : un champ de l'enregistrement d'instance |
| largeur d'un code d'intention propre | 16 bits | structure : la table d'un composant |

### Dans l'éditeur

Décision : DEC-063. L'obligation commence à P3c. Ici : **sans objet** pour un panneau, parce que
l'éditeur lui-même est bâti sur ce système et que ses panneaux sont à `editeur.md`. Deux outils de
diagnostic existent pourtant, utiles dès P3b :

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| régions abîmées, tuiles, couche vivante, murs, grille de choix, par-dessus l'interface | vue de diagnostic | `t3dd_ui_debug` | `ui-debogage` | réglages `ui_debug.show.*`, `ui.layer.get`, `ui.stats` |
| compteurs de l'interface (passages, dessins, temps) en petite surcouche immédiate | vue de diagnostic | `t3dd_ui_debug` | `ui-debogage` | `ui.stats` |

Rien n'est accessible uniquement par ces vues : elles lisent les commandes de la table ci-dessus.

## 10. Stack et dépendances

Le brief et `04-stack-imposee.md` donnent la pile (DEC-192) : Taffy, Parley et sa famille,
AccessKit ; egui et egui_dock sont sortis de la stack (DEC-040) ; Slint et Blitz sont écartés
(T-NON-25). Les choix suivent les trois critères de DEC-102.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| mise en page flexbox, grille, bloc, sur notre stockage, avec cache partiel (P3b) ; ancres libres (P3b) ; direction début et fin (P3b) | **Taffy 0.16.1** : offert (interface de bas niveau, trait de cache) ; ancrage libre : par la position absolue de Taffy ; direction : à porter par notre conversion (retourner début et fin selon la racine) | mise en page maison à arène (à la manière de Clay) : tout à écrire | A : la conversion de direction et les murs (quelques centaines de lignes à nous) ; B : flexbox et grille complets (des milliers de lignes). Le banc `prep-ui-mise-en-page` compare ; l'adaptateur rend le changement local (réversible) |
| mise en forme de toutes les écritures, bidirectionnel, repli de polices, édition avec saisie composée (P3b) ; propriétés de texte accessibles (P3b) ; polices variables, emoji en couleur (P3b) | **Parley 0.13.0** (Fontique, HarfRust, Skrifa, ICU4X) : offert ; déjà employé par l'aperçu (DEC-262) | cosmic-text 0.19 : offert, sans éditeur à saisie composée équivalent `[à vérifier]` | A : la coloration en plages et la virtualisation des grands textes (§3.15.3), à nous dans les deux cas |
| arbre accessible poussé, adaptateurs Windows, macOS, Linux, Android, iOS (P3b) ; lecteur intégré des consoles (P6b) | **AccessKit 0.25.2**, `accesskit_winit` 0.34.2 : offert ; consoles : `accesskit_consumer` prévu pour cela (étude §2.8) | nos propres adaptateurs par plateforme : tout à écrire, avec des frontières `unsafe` | B coûte cinq adaptateurs et leurs dossiers DEC-083 : rejeté |
| presse-papiers texte de bureau (P3b) ; images (question 11) ; mobiles (P3b, lot mobile) | **arboard 3.7.0** : bureau offert ; mobiles absents | appels natifs à nous dans les crates-frontière de `presentation.md` | les mobiles passent par le lot `ui-plateforme-saisie-mobile` dans tous les cas |
| messages, pluriels, genres (P3b, P4) | **fluent-bundle** 0.16 `[à vérifier : dernière version]` et ICU4X pour les pluriels | un format de messages à nous | B : réécrire pluriels et sélecteurs ; MessageFormat 2 remplacera A derrière nos types |
| glyphes en courbes exactes (P3b) | **nos shaders**, d'après l'algorithme publié (DEC-191) | `wgpu-font-renderer` 0.1.0 (« instable », lié à wgpu : étude §2.4) | A : à écrire, c'est la décision |
| dessin vectoriel général (P8) | `vello_hybrid`, `vello_cpu` (module `ui_vector`) | — | plus tard |
| menu natif de l'application (P3b), **dépendance de `presentation.md`, pas de ce design** | `muda` `=0.21.2` (MIT OR Apache-2.0), sans options par défaut, déjà employé par l'aperçu sous macOS (`init_for_nsapp`) : Windows et macOS offerts ; sa pose sur une fenêtre Windows est marquée `unsafe` par ses auteurs (relevé par l'aperçu, `sysmenu.rs`) ; Linux par GTK, inutilisable avec une fenêtre de winit | appels natifs dans `t3dd_win32_bridge` et `t3dd_apple_bridge` ; menu global de Linux par D-Bus en Rust sûr (`zbus`) | Linux reste à nous dans les deux cas ; le choix et son dossier DEC-083 sont au lot du pont (§3.15.6, demande 23) |
| boîtes de fichiers du système (P3b), **dépendance de `presentation.md`, pas de ce design** | `rfd` 0.18.0 (MIT, 2026-11-07), `default-features = false`, `features = ["xdg-portal"]` : boîte commune de Windows (`windows-sys`), panneaux d'AppKit (`objc2-app-kit`), portail de bureau sous Linux par la bibliothèque D-Bus du système, repli sur `zenity` ; options GTK non prises | appels natifs dans les crates-frontière de `presentation.md` ; portail en Rust sûr (`zbus`) | le choix et son dossier DEC-083 sont au lot du pont (§3.15.7, demande 24) ; la chaîne de licences de `rfd` (`windows-sys`, `objc2*`, `pollster`, MIT ou Apache-2.0 d'après leurs pages) se contrôle par `cargo deny` au départ de ce lot `[à vérifier]` |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). **Rien n'est
téléchargé par ce design** ; la colonne « Verdict » dit ce que le mainteneur doit accorder.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `taffy` | 0.16.1 (2026-11-30) | `default-features = false` ; `std`, `flexbox`, `grid`, `block_layout`, `content_size` ; **jamais** `parse` ni `parse_faster` (elles tirent `cssparser`, MPL-2.0, refusée) ; **pas** `taffy_tree` (pas d'arbre tenu par Taffy, donc ni `slotmap` ni `rustc-hash`) | MIT | `smallvec` (MIT OR Apache-2.0, déjà dans `Cargo.lock` en 1.16.5) par `grid` ; aucune autre dépendance normale avec ces options (docs.rs, page des options, lue le 2026-11-30) | admise ; **pas dans `Cargo.lock` : téléchargement à accorder** |
| `parley` | 0.13.0 (2026-11-12) | celles de l'aperçu (système de polices par Fontique) | Apache-2.0 OR MIT | `fontique` 0.13.0, `harfrust` 0.15.0, `skrifa` 0.49.0, `read-fonts` 0.46.0, `font-types` 0.12.7, `icu_*` 2.3 et 2.4 (Unicode-3.0), `linebender_resource_handle`, `hashbrown`, `smallvec`, `unicode-segmentation` : relevés dans le verrou de l'aperçu et comparés à la liste de `deny.toml` sous DEC-262 | admise ; **déjà sur la machine** (accord DEC-262, donné pour l'aperçu seulement) : son entrée dans les crates du moteur se valide avec ce design |
| `accesskit` | 0.25.2 (2026-10-25) | par défaut | MIT OR Apache-2.0 | chaîne non résolue ici `[à vérifier par cargo deny au départ du lot]` | **téléchargement à accorder** |
| `accesskit_winit` | 0.34.2 (2026-10-25) | `rwh_06` ; adaptateurs : `accesskit_windows` 0.35.2, `accesskit_macos` 0.27.2, `accesskit_unix` 0.24.1, `accesskit_android` 0.9.1, `accesskit_ios` 0.2.2 ; demande `winit` ^0.30.5, compatible avec 0.30.13 de `presentation.md` | Apache-2.0 | `windows` (MIT OR Apache-2.0, déjà demandé par `presentation.md`), `objc2*` (MIT), `zbus` et sa pile asynchrone sous Linux `[à vérifier : toute la chaîne]` | **téléchargement à accorder** ; la chaîne de Linux à contrôler avant |
| `arboard` | 3.7.0 (2026-10-15) | `default-features = false` (sans `image-data`, qui tire `image`) ; `wayland-data-control` sous Linux `[à vérifier : licence de wl-clipboard-rs]` | MIT OR Apache-2.0 | `clipboard-win` (BSL-1.0, admise), `objc2*` (MIT), `x11rb` `[à vérifier]` | **téléchargement à accorder** |
| `fluent-bundle` (avec `fluent-syntax`, `unic-langid`, `intl-memoizer`) | 0.16 `[à vérifier]` | par défaut | Apache-2.0 OR MIT | `self_cell` (Apache-2.0 OR GPL-2.0 : la branche permissive passe, étude §2.3) `[à vérifier : reste de la chaîne]` | **téléchargement à accorder**, dès P3b : les quinze langues de l'éditeur sont dues en P3b (DEC-260) et le lot `ui-texte` en dépend |
| `icu_plurals` | 2.x, la même série que les `icu_*` de Parley | données compilées | Unicode-3.0 (liste blanche) | celles d'ICU4X, déjà là | téléchargement de ce seul paquet à accorder |

**Les fils créés par des bibliothèques** (règle : « pas de thread créé hors de l'ordonnanceur, sauf
threads dédiés listés dans un design validé ») : sous X11, `arboard` sert la propriété du presse-papiers
sur un fil à lui `[à vérifier dans la version retenue]` ; sous Linux, `accesskit_unix` parle au bus
d'accessibilité depuis un exécuteur asynchrone sur un fil à lui `[à vérifier]`. Ce design les **liste**
(Linux seulement, nés à l'allumage du presse-papiers ou de l'adaptateur, jamais sur le chemin de
l'image), c'est un écart au §13.1 ; l'autre voie, écrire nous-mêmes le client du bus sur notre
ordonnanceur, est notée comme suite possible.

### Frontières non Rust

**Aucune crate-frontière nouvelle** n'est demandée par ce design. Les appels natifs qu'il fait passer
viennent de lots que `presentation.md` lui a remis (§13.6 de `presentation.md`) : saisie de texte et
presse-papiers sous iOS et Android, stylet, faits d'accessibilité sous Android ; ils s'écrivent **dans
les crates-frontière déjà prévues par `presentation.md`** (`t3dd_apple_bridge`, `t3dd_android_bridge`,
`t3dd_win32_bridge`), avec, **dans le lot**, le dossier de DEC-083 de chaque fonction (la recherche sur
le web d'une voie sans `unsafe`, ses sources datées, pourquoi rien ne convient, l'appel enveloppé), comme
l'annexe du §10 de `presentation.md` le prévoit. Pistes déjà connues, à vérifier par ces lots :
l'état de saisie de texte de GameActivity par `android-activity` (interface sûre) pour Android ; les
liaisons `objc2-ui-kit` pour le protocole de saisie de texte d'UIKit et `UIPasteboard`. Les faits
d'accessibilité de Linux passent par le portail du bureau sur D-Bus, en Rust sûr (`zbus`), sans
frontière.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| aucune | — | — | — | — |

**Bibliothèques tierces avec du `unsafe`**, et ce qui les rend dignes de confiance : Parley, Fontique,
Skrifa, HarfRust (Linebender et Google Fonts ; Fontique appelle CoreText et DirectWrite ; employés par
Bevy, Masonry, Blitz ; l'aperçu les fait tourner) ; AccessKit et ses adaptateurs (appels aux API
d'accessibilité de chaque système ; employés par egui, Bevy et Godot 4.5) ; `arboard` (appels aux
presse-papiers des systèmes ; très employé) ; Taffy (aucun `unsafe` dans le chemin employé, d'après sa
documentation `[à vérifier par lecture du source au lot]`).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Mode immédiat (egui ou un équivalent à nous) comme système principal | simple à écrire ; repeint seulement sur entrée | il refait tout par construction à chaque image qui change ; il ne peut garantir « coût d'un changement = ce qui change » ; DEC-030, DEC-040 ; il reste en module de débogage (§3.13) |
| Un moteur de page web embarqué (Blitz, Servo, une vue du système) | mise en page et texte complets | licences MPL de la chaîne (DEC-061, T-NON-25) ; un moteur de page entier en mémoire ; HTML dans le moteur natif refusé |
| Slint | retenu, liaisons réactives | GPL ou licence maison (DEC-061) ; un langage à part, contraire à « tout en Rust » |
| Un arbre retenu à part, hors de l'ECS (à la manière de Masonry) | une structure dédiée, sans le coût d'un monde | il faudrait réécrire ce que l'ECS donne déjà : suivi des changements par colonne, création en masse, réflexion, commandes, poignées ; deux mondes à tenir d'accord |
| Des liaisons réactives par signaux (graphe de dépendances) | expressif | un graphe de plus à garder cohérent entre fils ; l'ECS suit déjà les changements par ligne ; `prep-ui-reactivite` les compare, l'hypothèse est l'abonnement |
| Redessiner toutes les instances à chaque image qui change (sans tuiles) | simple ; coût de carte proportionnel aux pixels des éléments | une interface d'éditeur couvre la moitié de l'écran : la vue 3D animée la ferait retracer à chaque image ; gardé comme repli `live` |
| Une seule texture de toute l'interface, rafraîchie entière quand elle change | simple | un clic retrace tout l'écran ; un défilement aussi ; les tuiles ne retracent que l'abîmé |
| Invalider l'image en comparant la liste de dessin à celle de l'image d'avant (à la manière de WebRender) | aucun drapeau à tenir | les comparaisons donnent des invalidations fausses d'écran entier (bogues de WebRender cités au §8) ; nos aspects sont exacts |
| Sommets générés sur le processeur (quatre à seize par rectangle) | partout disponible | contraire à Q-5 et à « rien recalculé » ; les instances sont calculées dans le shader |
| Découpe par pochoir ou par ciseau | classique | casse les lots, ajoute une passe (CL-13) ; la découpe arrondie se calcule dans le shader |
| Un atlas d'images de l'interface, empaqueté à l'exécution | réduit les liaisons sur les vieilles API | la liaison unique (T-GPU-1) nomme chaque image par un indice ; l'empaquetage est un travail et un vidage de plus |
| MSDF comme chemin de texte par défaut | une texture à toutes les échelles | moins net aux petites tailles, contours qui se croisent mal rendus (étude §2.4) ; DEC-191 |
| Un cache de glyphes vidé d'un coup quand il est plein (le choix de l'aperçu) | simple | c'est `GUI-F9` : accroc et retracé global ; pages rendues une à une |
| Écrire nos propres adaptateurs d'accessibilité | aucune dépendance | cinq frontières `unsafe` de plus pour ce qu'AccessKit fait déjà (DEC-083) |
| Lire les entrées de l'interface à la frontière du pas (un seul lecteur, déjà là) | aucune demande à `presentation.md` | jusqu'à un pas de retard par clic ; un hôte sans piste n'aurait pas d'entrées ; la porte au producteur garde un seul lecteur par anneau |
| Un second lecteur des anneaux pour l'interface | entrée fraîche à l'image | un anneau à un écrivain n'a qu'un lecteur (`presentation.md` §11) |
| Rendre au jeu, après coup, une touche que l'interface ne prend pas (l'étape la réécrit dans l'anneau du jeu, ou dans la file d'injection) | le jeu ne perd jamais une touche, même dans la course | l'étape deviendrait un second écrivain de l'anneau du jeu ; la touche rendue arriverait après celles que le producteur a écrites depuis : l'ordre d'un appareil ne tiendrait plus, ni la promesse d'un front par appui (`presentation.md` §3.9, §3.10) ; la décision à l'écriture, avec la course bornée et comptée, garde tout |
| Une situation `ui_capture` de la carte d'entrées, posée tant que l'interface tient le pointeur ou le clavier | aucune somme de plus dans le tableau | les situations ne disent que « doit être vrai » (`presentation.md` §3.10) : il faudrait une ligne de plus par élément de chaque carte de jeu pour taire ce qu'on veut taire ; une situation s'applique à la frontière suivante, trop tard pour la lecture du début de l'image ; les sommes du jeu, écrites par le producteur, sont exactes dès l'enregistrement |
| Des sommes par route lues par soustraction (somme d'origine moins somme de l'interface) | un seul mot de plus | deux mots lus à deux instants ne se soustraient pas sans une relecture sous numéro ; les sommes du jeu se lisent comme les sommes d'origine, d'un seul mot |
| Des contrôles natifs du système (boutons, champs du système) | accessibilité et saisie gratuites | aucun style commun, rien de pilotable, coût d'une vue native par contrôle, aucune console ; DEC-081 veut le style de l'éditeur web |
| Vello comme moteur de dessin de toute l'interface | un seul moteur de chemins | bêta, compute exigé par la variante principale ; jamais sur le chemin du jeu (DEC-192) |
| Un composant qui dessine pour un panneau, faute du composant voulu | rapide sur le moment | c'est le doublon que DEC-265 interdit ; le composant se demande |
| Un sélecteur de fichiers et de dossiers dessiné par nous (le sélecteur en colonnes de l'éditeur web), pour ouvrir, enregistrer, importer et exporter | une seule apparence au style de la charte, sur tous les systèmes, sans pont | ce que le système offre ne se redessine pas (consigne du mainteneur, même veine que DEC-272) ; la boîte du système connaît les favoris, les disques, les services de fichiers en ligne, l'accessibilité et le bac à sable de chaque système, qu'un sélecteur dessiné referait mal ; le sélecteur en colonnes de l'éditeur web répond à une limite du navigateur (T3D-3), pas à un besoin du natif ; le choix **dans le projet** reste dessiné (§3.15.7) |
| Les menus en fenêtres du système dès P3b | un menu peut sortir de la fenêtre | une fenêtre du système par menu, sur trois systèmes, pour un gain rare ; P8 |
| Une barre de menus dessinée dans l'en-tête de la fenêtre, identique sur les trois systèmes | une seule apparence, au style de la charte ; aucun pont par système | **refusée par le mainteneur** (« le menu doit être natif ») ; un menu natif sert aussi l'accessibilité et les habitudes du système ; les boutons de fenêtre et le plein écran du système ne se redessinent pas non plus |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 interface immobile | un écran de 2 000 éléments affiché, aucune entrée, 60 s : passages de l'étape, images présentées, temps processeur du processus, temps de carte | `bench/interface-au-repos` | 0 passage, 0 image ; processeur sous le bruit d'un processus endormi (seuil proposé, à valider avec `frame.md`) |
| C-5 éditeur immobile | idem sur `examples/p3b-editeur`, scène ouverte | `bench/editeur-au-repos` (partagé avec `editeur.md`) | idem |
| coût d'un changement local | un texte change parmi N = 10³, 10⁴, 10⁵ éléments ; 1 % et 10 % changent ; survol qui balaie une liste ; défilement d'une liste de 10⁵ rangées ; changement de thème ; passage à des écritures chinoise, japonaise, arabe à cinq tailles | `bench/interface-charge` | pente en N sous le bruit ; une interaction courante ≤ 0,5 ms de processeur et ≤ 0,5 ms de carte à 3 400 × 2 080 (proposés) ; pire image du scénario « langue » sans saut au-delà de C-6 |
| coût de l'éditeur sur la vue 3D (DEC-039) | la même scène animée, seule puis dans l'éditeur | `bench/editeur-vue-3d` (avec `editeur.md`) | écart dans le bruit ; `ui.stats.stage_runs` = 0 pendant que seule la vue bouge |
| C-10 contribution, contre Unreal | les mêmes écrans dans Unreal 5.8 (interface de jeu, réglée au mieux : invalidation globale allumée, fiche du banc) et chez nous : un menu de 300 contrôles, une liste de 10⁴ rangées, un HUD de 50 éléments sur une scène animée ; au repos et avec un changement par seconde | `bench/cmp-interface` (à écrire par un agent de mesures ; Unreal lancé seulement pour lui, DEC-068) | strictement moins de temps processeur et de carte d'interface par image ; zéro au repos de notre côté |
| C-11 contribution | netteté du texte contre un rendu de référence ; capture HDR au blanc de papier | `prep-ui-texte` (nos chemins et les bibliothèques, contre un rendu de référence, sans Unreal) ; `bench/cmp-interface` (le même texte, aux mêmes tailles, capturé dans Unreal réglé au mieux et chez nous) ; capture de `examples/p3b-editeur` en HDR | erreur moyenne de nos chemins, contre le rendu de référence, sous celle du texte d'Unreal capturé par `bench/cmp-interface` (proposé) |
| C-7 pour l'interface | un clic sur un bouton jusqu'à l'image où il apparaît enfoncé, marqueurs du moteur | `bench/latence` (scénario de plus) | le seuil de C-7 (DEC-251) |
| C-2 | allocateur qui compte, sur une étape de survol, frappe, défilement de 10⁵ rangées, menu ouvert | `ui_stage_allocates_nothing` | 0 |
| C-3 | compteur de pipelines après chargement pendant `bench/interface-charge` | compteur de `gpu.md` | 0 création |
| C-6 | régularité pendant `bench/interface-charge` | idem | seuil de C-6 |
| C-8 | parité des commandes `ui.*` ; chaque intention d'élément, chaque action d'assistance, chaque bouton de l'éditeur | `parity_ui_bindings`, `ui_intents_resolve_commands`, `ui_assistive_actions_are_commands`, `editor_buttons_are_commands` | 100 % |
| C-9 | chaque réglage du §9 déclaré, borné, décrit, lisible et écrivable par les trois surfaces | test de C-9 de `reglages.md` | 100 % |
| module éteint | `ui` pris sans écran ouvert : aucun nœud lancé, aucune mémoire de carte ; non pris : poids du jeu livré avec et sans | `ui_module_idle_costs_nothing` ; `bench/build-application` | 0 nœud ; écart de poids publié |

**Essais unitaires et d'intégration**, par lot (§14) : contrat et registre (`ui.control_role_taken`,
`painter_only_for_registered_leaves`, `dev.ui.single_writing`), écrans (`screen_open_is_one_batch`,
`screen_open_does_no_name_lookup`, `screen_hot_reload_keeps_focus_and_scroll`), aspects et repos
(`ui_at_rest_runs_nothing`, `hover_dirties_paint_only`, `layout_stops_at_wall`), alimentations
(`feed_reads_nothing_when_unchanged`), texte (`text_shaped_once_per_content`,
`missing_glyph_drawn_as_curves_then_atlas`, `atlas_full_evicts_one_page`, `pseudo_locale_every_screen`),
entrées (`gate_routes_by_published_hits`, `pointer_over_dead_zone_requests_nothing`,
`relayout_under_still_pointer_updates_hover_once`, `spatial_navigation_is_deterministic`,
`two_players_have_two_focuses`, `shortcut_conflict_refused_at_load`, `paste_arrives_next_image`,
`ime_preedit_then_commit`), dessin (`draws_do_not_grow_with_elements`,
`gpu_matches_reference_within_tolerance`, `only_damaged_tiles_retraced`, `view_only_change_runs_no_ui_stage`),
grands (`rows_scroll_100k_allocates_nothing`, `variable_heights_find_row_in_log_n`,
`surface_pan_writes_one_constant`, `text_document_edit_relayouts_one_paragraph`,
`drag_between_windows`, `drop_on_vanished_target_refused`, `overlay_flips_when_no_room`,
`escape_closes_topmost_overlay`, `refused_control_keeps_its_tooltip`), accessibilité
(`a11y_tree_built_only_on_client`, `ui_assistive_actions_are_commands`,
`access_check_every_example_screen`, `focus_visible_only_after_keys`), réglages
(`theme_contrasts_meet_minimums`, `accent_derivation_keeps_contrast`, `theme_change_rewrites_palette_only`).

**Exemple exécutable** : `examples/p3b-interface` (lot `ui-exemple`) : une racine de jeu (menu, HUD qui
lit un compteur) et une racine d'outil (une liste de 10⁵ rangées, un champ en plusieurs lignes, une
surface libre de 10⁴ objets, un menu, un glisser-déposer), avec et sans fenêtre, entièrement pilotable
par `ui.*` ; `examples/p3b-editeur` (de `editeur.md`) s'appuie dessus.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Ce qui le lève |
|-------|------|----------------|
| **Les bancs `prep-ui-*` ne sont pas faits avant la porte**, contrairement à l'étude (§7), à DEC-191 et DEC-192 et au brief de P3b (consigne du mainteneur pour ce design, « aucun banc » ; DEC-223 l'a fait pour P1) | six choix reposent sur une hypothèse (§13.2) | la question 1 ; les bancs avec les premiers lots ; un amendement après chaque mesure |
| **Deux fils créés par des bibliothèques sous Linux** (`arboard` sous X11, `accesskit_unix`) `[à vérifier]` | deux fils hors de l'ordonnanceur, nés hors de l'image, jamais sur son chemin | la validation de ce design les liste ; plus tard, un client du bus d'accessibilité sur notre ordonnanceur |
| **Le glisser vers le système, les images au presse-papiers, les menus hors de la fenêtre** ne sont pas en P3b | bloqués et visibles (DEC-142) | question 7 ; P8 |
| **Le glisser entre fenêtres sous Wayland** | bloqué et visible (aucune position globale) | une version de Wayland ou de winit qui le permette |
| **La barre de menus de Windows reste claire sur un éditeur sombre** : aucune interface documentée ne l'assombrit (§3.15.6) | un écart visible à l'éditeur web (DEC-081) | **question 3** |
| **Pas de menu d'application sur un bureau Linux sans menu global** (GNOME) | les menus restent jouables par raccourcis, menus contextuels et commandes, mais aucune barre ne les montre | question 10 |
| **La lecture qui manque à la spec n'a pas été faite avant ce design**, alors que le Déroulé du brief (étape 1), l'exigence EX-16 et la §15 de la spec la demandent ; l'étude `trillion3d-interface.md` n'a pas non plus été remise à jour sur l'éditeur web (T3D-11) | sur neuf sujets (la saisie de texte et la méthode de saisie, le presse-papiers et le curseur, le mode d'entrée et la capture, les menus et surgissants, le glisser-déposer, les arbres et tables, les styles et thèmes, le texte bidirectionnel, l'accessibilité), le design est conçu sur l'état de l'art et **« mieux qu'Unreal » n'y est pas établi** par une lecture : il n'est établi que là où la spec a lu (§1) | DEC-269 (« le design avant les grands composants », « d'après ce qui est écrit, sans étude ni banc neufs ») couvre l'ordre ; la lecture se fait après la validation si le mainteneur l'accorde (**question 12**), et ce qu'elle trouve vient par amendement (§13.6) |
| **T-UI-6 et l'étude §4 (verrouillée, DEC-150) retiennent `vello_cpu` pour les captures et la CI sans carte graphique** ; ce design les fait par son **dessinateur de référence** | aucun téléchargement de Vello en P3b ; `vello_cpu` reste le moteur du module `ui_vector` (P8) | la raison : le dessinateur de référence trace **les mêmes enregistrements d'instance** que la carte, avec les mêmes formules (§3.10), ce qui fait de lui l'oracle des essais d'or ; `vello_cpu` tracerait une autre description (des chemins), avec d'autres formules : une capture sans carte ne montrerait plus ce que montre la carte. À valider avec ce design ; s'il est refusé, `vello_cpu` entre pour les captures à côté de l'oracle |
| **Une exception au partage des fichiers entre lots** (règle 07 : « deux lots ne modifient jamais le même fichier ») : `crates/t3dd_ui/Cargo.toml`, `src/lib.rs` et `src/module.rs` appartiennent à `ui-modele` ; chaque lot suivant de `t3dd_ui` y **ajoute une ligne** (sa dépendance, la déclaration de son module, l'inscription de ses sous-étapes, de ses commandes et de ses réglages), sans en changer aucune | des conflits de fusion d'une ligne, résolus en gardant les deux lignes | la même exception que `presentation.md` §14 pour `src/module.rs` (validé) ; tous ces lots partent après la fusion de `ui-modele` ; `stage.rs` n'est **pas** partagé : il tient une table de sous-étapes et de points d'accroche du routage, que chaque lot remplit par sa ligne d'inscription (§14) |
| **La course de la porte** : une entrée écrite entre un événement qui change une prise et la publication suivante va où disait l'ancien instantané ; une touche ainsi donnée à l'interface, qui ne la prend plus, est abandonnée et comptée (`ui.input_unclaimed`), jamais rendue au jeu (§3.7) | au plus les entrées d'une image, comptées ; jamais un front double ni une touche collée | la publication des prises dès la sous-étape 1 réduit la fenêtre ; la mesure de `bench/latence` (scénario de clic) dira sa fréquence |
| **L'instantané de choix est une possession partagée d'infrastructure par fenêtre** (§3.22), alors que DEC-115 dit « une par monde » | une par fenêtre ouverte, prise hors de l'image, visible par `ui.root.get` | même cas que la possession partagée de la fenêtre native de `presentation.md` (§3.7, `WindowKeepAlive`, une par fenêtre, validé) ; à confirmer avec ce design |
| **Une mise en page qui dépasse le budget est reprise en tête de l'image suivante**, alors que `frame.md` §3.17 point 2 (validé) l'envoie « en tâches de fond » | le même effet pour la personne (l'image part avec l'interface d'avant, l'étape n'attend jamais, `frame.ui_over_budget` compté) ; le formage du texte, lui, part bien en tâches de fond | une tâche de fond qui écrirait le monde d'interface entre deux étapes en serait un second écrivain ; la demande 25 du §13.5 précise la phrase de `frame.md` sans en retirer la promesse |
| **Deux gestes de composants que la charte rapporte au moteur étudié sont gardés** (charte §9.3, T3D-10) : glisser la valeur sur le champ numérique lui-même, et le bouton « prendre le fichier choisi dans le navigateur » du champ de fichier | signalés à la porte, comme DEC-081 le demande pour ce qui vient encore d'Unreal | **question 6** ; le glisser sur le champ est un geste courant ailleurs (Blender le fait sur ses champs de nombre), décidé ici pour cette raison ; le bouton est à décider par `editeur.md` |
| **Le presse-papiers qui tient autre chose que du texte** (une image, des fichiers) : `ui.clipboard.set` ne garde pour son retour que du texte ; un agent est alors refusé ; la copie d'une personne le remplace comme toute application | aucune perte que la personne n'ait faite elle-même | les formats d'image et de fichiers du presse-papiers (question 11) |
| **Deux textes du dépôt disent encore « Windows et Linux : ligne haute »** pour les menus : la règle T3D-6 de `docs/regles/11-trillion3d.md` et le texte de DEC-081 (le brief de P3b est déjà corrigé, commit `d027ac80`) | une contradiction d'écrit avec DEC-272 | l'agent qui conduit les accorde à DEC-272 |
| **Le lot GPU attend deux designs non écrits** (`shaders-et-pipelines.md`, `render-graph.md`) et la vue attend `renderer.md` | le dessin par la carte arrive après eux | question 4 (le dessinateur de référence d'ici là) |
| **Les lots `ui-plateforme-*` écrivent dans des crates de `presentation.md`** | des fichiers d'un autre design ; leurs dossiers DEC-083 sont faits dans ces lots | l'accord de `presentation.md` (§13.5, demande 9) |
| Le jeu d'icônes, les thèmes à fort contraste, les raccourcis par défaut | laissés à `editeur.md` | `editeur.md` |

### 13.2 Ce qui n'est pas mesuré

**Rien de ce design n'est mesuré.** Aucun banc n'a été écrit ni lancé (consigne du mainteneur) ; aucun
chiffre de ce design ne vient de notre moteur. Les seuils du §1 et du §12 sont proposés. Les bancs que
l'étude demandait avant la porte (DEC-191, DEC-192) :

| Banc | Ce qu'il tranche | Hypothèse prise sans lui | Si le banc dit autre chose |
|------|------------------|--------------------------|----------------------------|
| `prep-ui-mise-en-page` | Taffy avec nos murs contre une mise en page maison à arène ; 10³, 10⁴, 5·10⁴ éléments ; 0, 1, 10 % changés ; budget de 1 ms pour 10⁴ éléments à 1 % ; zéro allocation ; et la taille de cellule de la grille de choix | Taffy 0.16.1 derrière `LayoutRules`, cache par élément, murs structurels ; `ui.hit.cell_px` = 64 | l'intérieur de `t3dd_ui::layout` change ; ni les règles ni les composants ne bougent (DEC-102, réversible) |
| `prep-ui-texte` | atlas calé contre courbes exactes contre MSDF contre Vello : netteté à 12, 14, 16, 24, 48 px et 100, 150, 200 %, temps de carte pour 5 000 glyphes en 1080p et 4K, mémoire, premier affichage | deux chemins ; `ui.text.atlas_max_px` = 48 ; quart de pixel ; calage léger | si les courbes seules suffisent : l'atlas sort, un seul chemin (DEC-191) ; sinon la frontière se règle |
| `prep-ui-ecritures` | coût et exactitude de la mise en forme en arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji, texte mélangé | HarfRust par Parley suffit ; `ui.text.sync_budget_us` = 200 | une écriture fausse se signale en amont et se contourne derrière `TextService` |
| `prep-ui-couche` | tuiles et couche vivante contre instances seules contre texture entière ; HUD clairsemé, menu plein, éditeur ; 1080p et 4K ; temps de carte, écriture mémoire, énergie par image (T-CPU-22) | `ui.layer.mode = auto` (§3.11) ; tuiles de 256 px ; 3 et 30 images pour passer et quitter la couche vivante | le défaut de `ui.layer.mode` change (`live` ou `tiles`), sans toucher au reste |
| `prep-ui-reactivite` | abonnements sur `changed_rows` contre signaux ; 10⁴ liaisons, 1 % changent ; zéro lecture à vide | abonnements | l'index des alimentations change, pas leur forme |
| `prep-ui-a11y` | coût de l'arbre accessible, client branché ou non ; 10⁴ éléments ; poussée complète et incrémentale | zéro sans client | si l'adaptateur coûte au repos, il ne se crée qu'au premier signe d'un client (là où le système le dit) |
| `prep-ui-vecteurs` | Vello GPU et CPU, maillages en cache, courbes ; 10² à 10⁴ chemins | sans objet en P3b | P8 |
| `prep-ui-monde` | panneaux du monde : texture sale seulement contre courbes directes ; 1, 16, 64 panneaux | sans objet en P3b | P6b |

Ne sont pas mesurés non plus, et sont dits « à mesurer » dans la table des réglages : l'inertie du
défilement, le poids de la navigation sur l'axe croisé, la cellule de la surface libre, la vitesse du
zoom à la molette, la marge de défilement des rangées, le bord qui fait défiler pendant un glisser.

### 13.3 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le cache de Taffy recalcule plus que nos murs ne le laissent prévoir (sa clé de cache dépend des contraintes connues) | `prep-ui-mise-en-page` ; au pire, nos murs court-circuitent Taffy au-dessus d'eux (une racine partielle par mur) |
| Les courbes exactes coûtent cher sur une carte intégrée quand beaucoup de petits glyphes y passent (petits triangles) | l'atlas porte le texte courant ; les courbes ne servent qu'en attendant l'atlas et aux grandes tailles ; `prep-ui-texte` sur la machine de mesure |
| La mémoire des tuiles d'un éditeur à plusieurs fenêtres en 4K | plafond `ui.tiles.budget_bytes`, éviction hors de vue, mode `live` en repli |
| La course de la porte (§3.7) perd plus d'entrées qu'on ne le pense, par exemple au clavier rapide autour de l'ouverture d'un menu | publication des prises dès la sous-étape 1 ; le compte `ui.input_unclaimed` et le scénario de clic de `bench/latence` le disent ; au besoin, la porte publie elle-même la prise d'une touche qui ouvre ou ferme une portée déclarée (une table de plus, dans l'instantané) |
| La porte au producteur n'est pas acceptée par `presentation.md` | repli écrit : l'interface lit ce que la frontière lui remet (un pas de retard au plus, dit dans `ui.status`), et un hôte sans piste fait tourner l'échantillonnage à l'image |
| L'éditeur de texte de Parley (avant sa version 1) change d'une version à l'autre | tout passe par `TextDraft` ; les essais d'acceptation tirés de l'aperçu gardent le comportement |
| La chaîne de dépendances d'`accesskit_unix` et d'`arboard` sous Linux porte une licence refusée | `cargo deny` au départ du lot ; à défaut, Linux sans adaptateur (bloqué, visible) le temps d'écrire le client du bus |
| Les designs de shaders, de graphe de rendu, de rendu et d'image finale arrivent tard | le dessinateur de référence (question 4) ; le contrat de composition est écrit ici et demandé dès maintenant (§13.5) |
| Le mélange en sRVB et le mélange linéaire ne donnent pas le même texte que l'éditeur web | question 7 ; capture côte à côte avec l'éditeur web |
| La barre de menus de Win32 reste claire sur un éditeur sombre (le thème sombre des menus n'a pas d'interface documentée) ; une rangée grisée n'y a pas de bulle | à vérifier au lot du pont ; la raison d'une grisure se lit toujours par `ui.menu.get` ; la teinte de la barre est la question 3 |
| AppKit sert l'équivalent clavier d'une rangée avant que winit voie la touche : un raccourci partirait deux fois | la table des raccourcis marque « servi par le système » les accords du menu de l'application sous macOS (§3.15.6) ; essai `app_menu_chord_fires_once` au lot du pont |
| Un composant de l'aperçu cache une hypothèse de dessin par pixels (un pixel de bordure compté à la main) | essais d'or par le dessinateur de référence, et comparaison au pixel avec les captures de l'aperçu pendant le passage |

### 13.4 Questions pour le mainteneur

Rangées de la plus importante à la moins importante. Chacune dit en une phrase ce qu'elle change pour
vous, puis les options, ma recommandation en premier, le coût de chacune en une ligne. Ce qui n'est
qu'un choix technique n'y est pas : je l'ai fait et le design le dit (par exemple les boîtes de
fichiers du système, §3.15.7, que votre consigne tranche déjà).

**Question 1. Vous avez demandé de ne lancer aucun banc. Je l'inscris comme pour P1 : on valide ce
plan sans ses mesures préalables ?** Ce que ça change : le code de l'interface peut commencer dès la
validation ; huit choix gardent un défaut écrit, que la mesure corrigera plus tard.
1. **(recommandé)** Oui, comme pour P1 (DEC-223). Coût : un choix peut changer après le code ; chaque
   changement reste dans une seule partie du code.
2. Mesurer seulement les deux choix les plus lourds avant la validation (le dessin des lettres, la
   façon de garder l'image). Coût : un à deux jours d'attente ; les bancs restent ensuite dans le dépôt.
3. Mesurer les huit avant la validation. Coût : plusieurs jours sans code d'interface.

**Question 2. J'ai besoin de six bibliothèques qui ne sont pas encore sur la machine : la mise en page
(`taffy`), l'accessibilité (`accesskit` et `accesskit_winit`), le presse-papiers (`arboard`), les textes
traduits (`fluent-bundle` et `icu_plurals`). Je les télécharge ?** Ce que ça change : sans elles, la mise
en page, les lecteurs d'écran, le copier-coller et les quinze langues ne peuvent pas commencer. Chaque
licence est contrôlée avant d'être gardée (aucune licence interdite ; les options qui en tireraient une
ne sont pas prises, §10).
1. **(recommandé)** Oui, les six, chacune contrôlée avant d'être gardée. Coût : aucun de plus.
2. Oui, mais chacune seulement au moment où son lot commence. Coût : une question de plus à chaque
   lot.
3. Non, on les écrit nous-mêmes. Coût : plusieurs semaines, et cinq morceaux de code propres à chaque
   système, chacun avec une justification de code non vérifié par le compilateur.

**Question 3. Sous Windows, la barre de menus du système reste blanche sur l'éditeur sombre :
Windows ne permet de l'assombrir que par un moyen qu'il ne documente pas.** Ce que ça change : sous
Windows, ce qui se voit en haut de l'éditeur.
1. **(recommandé)** L'assombrir par ce moyen non documenté, que beaucoup d'applications emploient, et
   revenir tout seul à la barre claire si une mise à jour de Windows le refuse. Coût : un appel au
   système non documenté, justifié par écrit (code que le compilateur ne vérifie pas) ; une mise à jour
   de Windows peut rendre la barre claire de nouveau.
2. Garder la barre claire. Coût : aucun risque ; un écart visible avec l'éditeur web.
3. Sous Windows seulement, des menus dessinés par nous dans l'en-tête, comme le font plusieurs éditeurs
   de code. Coût : contraire à votre consigne « le menu doit etre native » ; seulement si vous le
   voulez.

**Question 4. En attendant que la carte graphique sache dessiner l'interface (deux plans ne sont pas
encore écrits), que voyez-vous ?** Ce que ça change : quand vous voyez le nouvel éditeur.
1. **(recommandé)** L'éditeur dessiné par le processeur, à peu près à la vitesse de l'aperçu, plus vite
   pour les petits changements, rien au repos, **sans vue 3D** d'ici là ; la carte graphique prend la
   suite sans rien jeter. Coût : plus lent qu'à la fin pendant cette période.
2. Attendre le dessin par la carte graphique. Coût : l'éditeur visible plus tard.
3. Garder l'aperçu jusque-là. Coût : deux interfaces à tenir en même temps.

**Question 5. Les boutons, champs et listes de l'éditeur : un jeu peut-il s'en servir tels quels, et
où les range-t-on ?** Ce que ça change : un jeu a les mêmes boutons que l'éditeur, écrits une seule
fois, sans rien de l'éditeur.
1. **(recommandé)** Oui, dans une boîte à part, partagée par l'éditeur et les jeux. Coût : une boîte de
   plus dans le code.
2. Oui, dans le cœur de l'interface, comme le prévoyait le plan de P3b. Coût : un cœur plus long à
   recompiler ; tout jeu embarque tous les composants.

**Question 6. Deux gestes de l'aperçu viennent du moteur étudié, et la règle veut que je vous les
signale** : glisser la souris sur un champ de nombre pour changer sa valeur ; le bouton « prendre le
fichier choisi dans le navigateur » d'un champ de fichier. Ce que ça change : la façon de régler un
nombre et de choisir un fichier dans l'éditeur.
1. **(recommandé)** Garder le glisser sur le champ de nombre (un geste courant, que Blender emploie
   aussi) ; laisser au plan de l'éditeur le choix d'un autre geste pour le bouton de fichier (le dépôt
   depuis le navigateur et la recherche dans le champ existent déjà). Coût : un geste de moins dans le
   champ de fichier, peut-être.
2. Garder les deux. Coût : un geste qui vient du moteur étudié reste tel quel.
3. Retirer les deux. Coût : un nombre se change en tapant ou en glissant sur son libellé ; un geste
   habituel de moins.

**Question 7. Les bords des lettres et des ombres : exactement comme l'éditeur web, ou un calcul plus
juste ?** Ce que ça change : ce que vous voyez en comparant les deux éditeurs côte à côte.
1. **(recommandé)** Comme l'éditeur web par défaut, le calcul plus juste en réglage. Coût : ombres et
   bords doux un peu plus sombres que le calcul juste ; le même rendu que ce que vous comparez.
2. Le calcul plus juste par défaut. Coût : un texte un peu plus fin et des ombres un peu plus claires que
   dans l'éditeur web.

**Question 8. Montrer où l'on est quand on navigue au clavier ou à la manette (la charte n'a aucun
repère) ?** Ce que ça change : un jeu se joue-t-il à la manette dans ses menus.
1. **(recommandé)** Rien à la souris ; un repère à la couleur d'accent dès que le clavier ou la manette
   déplace le focus, comme la charte le fait déjà pour les menus, retiré au premier clic. Coût : un état
   de plus à dessiner par composant ; tient la règle d'accessibilité de Microsoft pour les jeux.
2. Aucun repère, la charte telle quelle. Coût : à la manette on ne voit pas où l'on est.
3. Un repère toujours visible. Coût : contraire à la charte.

**Question 9. Quelles polices un jeu livre-t-il avec lui ?** Ce que ça change : le poids d'un jeu, et
une licence de police à accepter (ce n'est pas une licence de code, la vérification automatique ne la
voit pas).
1. **(recommandé)** L'éditeur prend celles du système, comme l'éditeur web ; un jeu livre seulement les
   écritures qu'il emploie et que le système ne garantit pas, dans une famille ouverte (Noto, licence
   SIL OFL 1.1). Coût, par graisse, ordre de grandeur `[à vérifier sur les fichiers]` : quelques
   centaines de kilo-octets pour le latin, l'arabe ou une écriture indienne ; de l'ordre de 10 à 20 Mo
   pour **chacune** du chinois, du japonais et du coréen ; environ 10 Mo pour les emoji en couleur.
2. Toujours celles du système. Coût : rien à livrer ; le chinois, le japonais ou les emoji peuvent
   manquer sur console et sur Android.
3. Toujours livrer, l'éditeur compris. Coût : l'éditeur ne ressemble plus tout à fait à l'éditeur web.

**Question 10. Sous Linux, le bureau GNOME n'a pas de barre de menus du système. Que faire ?** Ce que
ça change : sous GNOME seulement, comment on trouve les menus de l'éditeur.
1. **(recommandé)** Rien de plus : tout reste au clavier, dans les menus du clic droit et dans la
   recherche de commandes ; l'absence est dite. Coût : sous GNOME, aucune barre de menus visible.
2. Un bouton de menu dans l'en-tête, comme les applications de GNOME. Coût : un menu dessiné par nous
   dans l'en-tête, contraire à la lecture « natif sur chaque système » ; seulement si vous le voulez.
3. Un menu qui s'ouvre par une touche (F10) ou par un clic droit sur la barre de titre, dessiné comme
   un menu du clic droit, jamais posé dans l'en-tête. Coût : un geste à connaître ; un menu dessiné par
   nous, même s'il n'est pas dans l'en-tête.

**Question 11. Glisser un fichier de l'éditeur vers le bureau, copier-coller des images : maintenant
ou avec l'éditeur complet ?** Ce que ça change : en P3b on dépose bien des fichiers depuis le bureau ;
c'est l'autre sens qui attend.
1. **(recommandé)** Avec l'éditeur complet (P8) ; le chemin est écrit et dit absent d'ici là. Coût :
   pas de glisser vers le bureau dans le premier éditeur.
2. Dès P3b. Coût : trois morceaux de code propres à chaque système (Windows, macOS, Linux), chacun
   avec une justification écrite, avant le premier éditeur.

**Question 12. Faire lire, après la validation, ce que le moteur étudié fait sur les neuf sujets que
sa description ne couvre pas encore ?** Ce que ça change : savoir si l'on fait vraiment mieux que lui
sur la saisie de texte, le presse-papiers, les menus, le glisser-déposer, les arbres, les styles,
l'écriture de droite à gauche, l'accessibilité et le mode d'entrée.
1. **(recommandé)** Oui, par un lecteur, après la validation, pendant les premiers lots ; ce qu'il trouve
   vient par amendement. Coût : une place d'agent ; un plan qui peut bouger un peu après le début du
   code.
2. Non : le plan reste sur l'état de l'art. Coût : « mieux que lui » n'est pas montré sur ces neuf
   sujets.
3. Oui, avant la validation. Coût : la validation attend la lecture.

### 13.5 Ce que ce design demande aux autres designs

Texte à reprendre tel quel dans l'amendement de chaque design ; aucun de ces designs n'est modifié par
ce brouillon.

**`presentation.md`** (`VALIDÉ`) :

1. « **La porte d'interface, au producteur.** `t3dd_input` déclare le contrat de la porte : le trait
   `InputGate` (`Send + Sync`), `fn route(&self, record: &InputRecord, memory: &mut GateMemory, board:
   &InputStateBoard) -> GateRoute`, sans allocation ni attente ni verrou ; `GateRoute` vaut `Game`,
   `Ui` ou `Both` ; `GateMemory` est la petite mémoire de taille fixe que chaque producteur tient pour
   lui seul (l'élément sous le pointeur au dernier mouvement). Quand le module `ui` est installé, il
   remet au module `input`, à un point de service, sa réalisation du trait ; sans lui, aucun appel (un
   test de pointeur nul) et rien de ce qui suit n'existe. Chaque producteur (fil principal de winit,
   `t3dd-input-raw`, gestionnaires de GameController, fil des manettes, injection) l'appelle pour chaque
   enregistrement **avant de l'écrire**, puis l'écrit lui-même dans l'anneau du jeu (`Game`), dans son
   **anneau de l'interface** (`Ui` ; un `SpscRing` à ce producteur, de `input.ui_ring_records`, que seule
   l'étape d'interface lit), ou dans les deux (`Both`) ; rien n'est réécrit ni retiré ensuite. **Un
   relâché va où est allé son appui** : le bouton tenu du jeu (ci-dessous) le dit. L'injection a de
   même une **file d'injection de l'interface**, une `BoundedQueue` à plusieurs écrivains de la même
   taille que celle du jeu. Chaque producteur de texte a un **anneau de texte de l'interface**
   (`input.ui_text_ring_bytes`, défaut : la valeur de `input.text_ring_bytes`) où il copie le texte
   routé vers l'interface. `InputStateBoard` gagne, par appareil, les **sommes du jeu** et les
   **boutons tenus du jeu**, avancés par le producteur pour les seuls enregistrements routés `Game` ou
   `Both`, par les mêmes opérations et la même règle d'écrivain que les sommes et boutons d'origine ;
   la lecture du début de l'image (`InputGlance`), la frontière et sa resynchronisation après
   débordement lisent ceux du jeu quand une porte est installée, ceux d'origine sinon. Le fil principal
   publie la dernière position du curseur de chaque fenêtre (un mot atomique, deux `f32`), que lisent
   les portes des producteurs de boutons. Un enregistrement routé `Ui` ou `Both` demande une image de
   la sortie de sa fenêtre (`ImageRequestHandle::request`). Le relevé et le rejeu restent ceux des
   commandes (§3.10) ; en rejeu, les appareils se taisent aussi pour l'interface. Essais :
   `gate_keeps_one_writer_per_ring`, `release_follows_its_press`, `game_sums_skip_ui_routed_motion`,
   `no_gate_no_cost`. »
2. « **Le texte en composition.** Un enregistrement de genre « texte » dit s'il est **validé** ou en
   **préédition** ; une préédition porte la plage de son curseur (deux entiers, en octets du texte) ;
   une préédition vide dit la fin de la composition. »
3. « **La zone du curseur de saisie.** `window.set` prend `ime: on | off` et `ime_area` (un rectangle en
   points de la fenêtre) ; l'interface les envoie par la file des demandes du fil principal, sans
   attendre ; le fil principal les applique (`set_ime_allowed`, `set_ime_cursor_area` de winit). »
4. « **Les fichiers déposés depuis le système** : les événements de winit (fichier survolé, déposé,
   survol abandonné) s'écrivent comme enregistrements, le chemin dans l'anneau de texte ; là où winit
   ne les donne pas, la capacité `[os_drop]` est dite absente. »
5. « **L'adaptateur d'accessibilité** : `t3dd_platform` déclare un crochet de création de fenêtre
   (le trait `WindowCreationHook`, `Send`, appelé sur le fil principal, à la création d'une fenêtre,
   avant qu'elle soit visible, puis pour chaque événement de fenêtre de winit) ; le module
   `ui_access`, s'il est installé, en remet une réalisation au module `window` à son installation, qui
   crée l'adaptateur d'AccessKit (`accesskit_winit`) et lui passe chaque événement (`process_event`) ;
   ses demandes (arbre initial, actions) sont écrites dans l'anneau de l'interface du fil principal,
   jamais traitées sur le fil principal. Aucun type de `t3dd_ui_access` n'est nommé par la couche 2. »
6. « **Le fait d'apparence du système** : `platform.appearance.dark` (le système est en thème sombre),
   relu sur l'avis du système comme les faits `platform.a11y.*`, absent avec sa raison là où il ne se
   lit pas. »
7. « **La position des fenêtres sur l'écran**, publiée par fenêtre (deux mots atomiques, mis à jour au
   déplacement), pour le glisser entre fenêtres ; absente sous Wayland. »
8. « **Le contrat de la passe finale lit une liste de composition**, déclarée par `t3dd_present`
   (`FinalComposeList`) en termes de `gpu.md` seulement, au lieu d'une seule image d'interface : dans
   l'ordre, des images de vues (indice de liaison, rectangle, découpe), des couches de tuiles (pages
   par indice de liaison, table des tuiles, décalage, découpe, opacité), des plages d'instances (tampon,
   plage, pipeline nommée par celui qui remplit la liste, constantes de l'image), des flous de fond ;
   la liste d'une image est **déplacée** dans l'emplacement de l'image par qui la remplit, et lue par
   la passe finale ; tout ce qui vient de l'interface est en sRVB, converti en lumière linéaire et posé
   au blanc de papier ; le mélange suit le réglage que la liste porte (`ui.blend_space`). La passe
   finale ne nomme aucun type de l'interface. » (Le même texte va à `image-finale.md`.)
9. « **Les lots `ui-plateforme-saisie-mobile`, `ui-plateforme-stylet`, `ui-plateforme-a11y-faits`**
   de `interface-de-jeu.md` portent les chemins `[text]` (iOS, Android), `[pen]` et `[accessibility]`
   (Linux, Android) de la table des chemins de ce design : ils écrivent dans `t3dd_apple_bridge`,
   `t3dd_android_bridge`, `t3dd_win32_bridge` et `t3dd_input`, avec le dossier DEC-083 de chaque
   fonction, dans des fichiers neufs que chacun possède. »
10. (pour P8) « La présentation des seules régions changées (`VK_KHR_incremental_present`, rectangles
    changés de DXGI) et la vue 3D en couche du compositeur du système : capacités `[partial_present]`
    et `[os_layer]`, écrites et bloquées, pour qu'une fenêtre d'éditeur dont seule la vue bouge ne relise
    plus son interface. »

**`frame.md`** :

11. « **L'étape d'interface ne se lance que pour une racine qui a du travail** : le module `ui` tient, par
    sortie, un mot atomique « travail en attente », posé par la porte, par l'arrivée d'un résultat de
    tâche, par une alimentation, une minuterie, une entrée de racine ; l'étape lit ce mot et, à zéro, n'a
    aucun nœud lancé pour cette sortie. »
12. « **Une publication réveille l'interface seulement si un type alimenté a changé** : à la prise des
    emplacements publiés, l'étape compare la version de chaque type que l'interface alimente (une liste
    courte) à la sienne ; aucune ligne lue si aucune ne bouge. »
25. (§3.17 point 2, une précision qui ne retire rien) « La mise en forme du texte qui ne tient pas dans
    le budget part en tâches de fond (bande `Deferred`) ; **la mise en page** qui ne tient pas est
    reprise **en tête de l'étape suivante**, une image étant demandée pour elle, parce que le monde
    d'interface n'a qu'un écrivain, l'étape ; dans les deux cas l'image part avec l'interface d'avant,
    l'étape n'attend jamais et le dit (`frame.ui_over_budget`). »

**`image-finale.md`** (P3c) : 13. la demande 8, mot pour mot.

**`renderer.md`** (P3) : 14. « **L'image d'une vue**, à sa résolution à elle, est une texture nommée par
son indice de liaison et un point de la chronologie, que la composition d'une fenêtre lit sans copie
(genre `View` de `t3dd_ui`) ; une image neuve de la vue demande une image de la sortie qui la montre, sans
salir l'interface. »

**`shaders-et-pipelines.md`** (P2) : 15. « Compiler au chargement la pipeline des instances de
l'interface (une, variantes par format de cible), la pipeline des courbes exactes, et la part de
l'interface dans la passe finale, en Slang, pour les trois API (C-3). »

**`render-graph.md`** (P2) : 16. « Deux passes de l'interface par sortie : le tracé des tuiles abîmées
(écriture des pages de tuiles) puis la composition (lecture) ; les plages d'instances sont envoyées par
une copie avant. »

**`reglages.md`** : 17. « Un type de valeur **couleur** (sRVBA, écrit en hexadécimal), s'il n'existe
pas ; les membres neufs du domaine `ui_access` (minimums de taille et de contraste, §9) ; les
raccourcis en réglages à clé (portée `user`, clé : portée et accord). »

**`core.md`** : 18. « Les crates `t3dd_ui_macros`, `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access`,
`t3dd_ui_debug` en couche 4, et leurs modules (`ui` : `t3dd_ui`, `t3dd_ui_draw` ; `ui_text`,
`ui_access`, `ui_debug`) ; un rectangle à flottants, des bords (`Edges`) et des encarts dans `t3dd_math`
s'ils n'y sont pas ; la liste des fils de bibliothèques du §10 ; **des arêtes refusées** dans le graphe
des crates, lues par `dev.crate_graph.check` (une colonne de `tools/crates.tsv`, ou un fichier à côté) :
`t3dd_editor` et la crate des composants ne dépendent jamais de `t3dd_ui_debug` (§3.5). » (Si
`tools/crates.tsv` et son contrôle relèvent de `workspace.md`, le même texte va à lui.)

**`commandes.md`** : 19. « Un **droit à part** pour une commande qui lit ou remplace des données de
la personne hors du moteur (le presse-papiers : `ui.clipboard.get`, `ui.clipboard.set`), refusé par
défaut à un agent MCP. Les gestes de l'interface emploient le mécanisme qui existe déjà (une commande
`edit` déclarée `gesture = "drag"` et son argument `phase` ; `gesture.open` et `gesture.close`) : rien
à y ajouter. Les commandes `ui.*` destructrices suivent l'amendement 43 (points 60, 62, 67, 69) : la
colonne « Destructrice ? » de `interface-de-jeu.md` §9 les recense, chacune avec son retour ; aucune ne
porte la marque `no_way_back`. »

**`scene.md`** : 20. « Un élément d'un document `ui_screen` porte le genre de son composant (`NameId`),
ses règles de place, ses jetons, ses alimentations et ses intentions vers des `CommandRef` ; la
compilation d'un écran (`compile_screen`) se garde par l'empreinte du document ; une édition du document
émet l'événement que la recharge à chaud écoute. »

**`ecs.md`** : 21. « `changed_rows` sur la copie **publiée** d'un monde, lue par un monde d'un autre
hôte de systèmes (le monde d'interface), sans verrou. »

**`presentation.md`**, encore : 23. « **Le pont du menu de l'application** (module `window`) :
`t3dd_platform` déclare `NativeMenuRows` (des rangées **résolues** : identifiant stable, libellé déjà
dans la langue, raccourci déjà écrit, coche, grisure, sous-menu, séparateur, place réservée par le
système) et leurs différences ; le pont les reçoit de l'interface (rangées changées seulement, par la
file des demandes du fil principal, sans attente) et ne nomme aucun type de l'interface ; il les
donne au menu natif du système :
barre de menus du système sous macOS (menu de l'application, Fenêtre et Aide aux places attendues,
équivalents clavier sur les rangées) ; barre de menus native de chaque fenêtre qui en a sous Windows
(choix reçu par le crochet de messages de la boucle de winit, aucune table d'accélérateurs) ; menu
global du bureau par D-Bus sous Linux là où le bureau le porte, capacité `[app_menu]` bloquée et dite
ailleurs ; le choix d'une rangée s'écrit comme un enregistrement « rangée de menu choisie »
(identifiant stable) dans l'anneau de l'interface. **Aucune barre de menus ni bouton de fenêtre n'est
dessiné par le moteur** ; le plein écran et les boutons sont ceux du système ; sous macOS le contenu
peut s'étendre sous une barre de titre transparente qui garde les boutons du système. Une rangée
d'édition (annuler, couper, copier, coller, tout choisir) n'envoie pas sa commande elle-même : son
choix s'écrit comme les autres, et l'interface le résout **selon le focus**, comme son raccourci (dans
un champ de texte, l'annulation et le collage du champ ; ailleurs, ceux du document). Avant d'écrire
des appels natifs, le lot compare `muda` (MIT OR Apache-2.0 ; l'aperçu l'emploie déjà sous macOS,
`=0.21.2` sans options par défaut, et relève que sa pose sur une fenêtre Windows est marquée `unsafe`
par ses auteurs) aux appels dans `t3dd_win32_bridge` et `t3dd_apple_bridge`, dossier DEC-083 à
l'appui. »

**`presentation.md`**, enfin : 24. « **Les boîtes de fichiers du système** (module `window`, à côté du
pont du menu) : `t3dd_platform` déclare `FileDialogRequest` (genre : ouvrir un fichier, plusieurs,
enregistrer, choisir un dossier ; fenêtre parente ; titre déjà dans la langue ; filtres ; dossier de
départ ; nom proposé ; identifiant de la demande) et le genre d'enregistrement « boîte de fichiers
répondue » (identifiant, chemins dans l'anneau de texte de l'interface, ou annulation). La demande
passe par la file des demandes du fil principal ; la boîte s'ouvre **sans jamais bloquer une image** :
feuille de la fenêtre sous macOS, servie par la boucle du système sur le fil principal ; boîte de
fichiers de Windows sur un fil à elle, sa fenêtre parente donnée ; portail de bureau (le portail de
choix de fichiers, par D-Bus) sous Linux, en attente sans blocage. La réponse s'écrit comme un
enregistrement de l'interface. Bibliothèque à comparer d'abord (DEC-083) : `rfd` 0.18.0 (MIT, publiée
le 2026-11-07), prise sans ses options par défaut, avec `xdg-portal` seulement ; à défaut, les appels
dans `t3dd_win32_bridge` et `t3dd_apple_bridge`, et le portail en Rust sûr (`zbus`). Sans portail ni
boîte (console, hôte sans fenêtre, bureau sans portail), la capacité `[file_dialog]` est bloquée et
dite. »

**`editeur.md`** (à écrire) : 22. bâtir chaque composant sur le contrat du §3.5, un rôle par sorte ;
dire la crate (question 5) ; écrire le **contenu** des menus de l'application, en données (jamais une barre dessinée) ; écrire le jeu d'icônes, les thèmes à fort contraste, les raccourcis par
défaut, la disposition ; reprendre de l'aperçu ce que la table du §3.16 garde.

### 13.6 Ce qu'il faudrait verser à la spec `interface-en-jeu.md`

Le source d'Unreal n'a pas été relu pour ce design : chaque point ci-dessous a été conçu sur l'état
de l'art, et la spec devrait le lire pour confirmer qu'on fait mieux (sa §15 les liste comme non lus).
À confier à un lecteur de spec :

1. **La saisie de texte et la méthode de saisie** : comment la composition arrive aux champs, sur quel
   fil, avec quel coût, et ce qui bloque l'image.
2. **Le presse-papiers et le curseur** : appels synchrones ou non ; formes de curseur ; curseur logiciel
   ou du système.
3. **Le mode d'entrée** (interface seule, jeu, mixte), la capture et le verrou de la souris, le focus
   clavier, la molette : leur règle et leur coût par image.
4. **Les menus et fenêtres surgissantes** : une fenêtre du système par menu ou un dessin dans la
   fenêtre, la pile, le placement, la fermeture.
5. **Le glisser-déposer** : décorateur, fenêtres, dépôt depuis et vers le système.
6. **Les arbres et tableaux** : vues en liste, recyclage, hauteurs variables, coût d'une régénération
   (CL-15 le décrit en surface).
7. **Les styles et thèmes** : comment une couleur arrive au dessin, et ce qu'un changement de thème
   refait.
8. **Le texte bidirectionnel et les écritures complexes** : la mise en forme, le cache, la coupe des
   lignes.
9. **L'accessibilité** : ce qui est exposé aux lecteurs d'écran, quand l'arbre se construit, ce qu'il
   coûte sans client.
10. Les **manques annoncés** de sa §15 : vocabulaire des contraintes de mise en page ; primitives
    visuelles (coins, ombres, dégradés, anticrénelage, HDR) ; animations d'interface ; interface dans
    le monde et ses entrées.
11. Les `[à vérifier]` de sa §15 qui pèsent sur la comparaison du banc `bench/cmp-interface` : l'état
    par défaut de l'invalidation globale dans les modèles de projet, et le réglage au mieux à poser dans
    la fiche du banc.

### 13.7 Ce qui n'a pas pu être vérifié

- Les chaînes complètes de dépendances d'`accesskit_winit` (sous Linux surtout), d'`arboard`, de
  `fluent-bundle` : non résolues, rien n'est téléchargé ; `cargo deny` au départ des lots.
- La dernière version de `fluent-bundle` ; la licence de `wl-clipboard-rs` et de `x11rb`.
- Les fils propres d'`arboard` sous X11 et d'`accesskit_unix`.
- Le dépôt de fichiers sous Wayland dans winit 0.30 ; les positions pendant un survol de fichier venu du
  système.
- Les propriétés d'accessibilité de l'éditeur de texte de Parley 0.13 (l'étude dit que Parley a ajouté
  les propriétés de texte d'AccessKit en 2026 ; la page de l'éditeur lue ne les montre pas).
- L'absence d'`unsafe` dans le chemin de Taffy employé.
- La valeur de « vitesse du zoom à la molette » de l'éditeur web (charte règle 10), et l'éditeur web
  lui-même, pas relu pour ce design (T3D-11 : sa mise à jour est la première étape du chantier).
- Le brevet Loop-Blinn (non employé) ; aucune recherche d'antériorité sur la navigation spatiale, la
  découpe arrondie dans le shader, les tuiles (étude §11).
- `rfd` 0.18.0 : sa chaîne de licences entière, son fil de boîte sous Windows, sa feuille sous macOS
  servie par la boucle de winit ; lu le 2026-11-30 sur docs.rs (version, licence MIT, options,
  dépendances directes), pas son source.
- La barre de titre que winit 0.30.13 dessine sous GNOME et Wayland ; qu'une version de Windows 11 de
  2026 assombrisse d'elle-même la barre de menus de Win32 ; le menu du système d'iPadOS.
- La correction de la vision des couleurs sur les teintes de la charte (à juger à l'écran) ; le
  numéro de la ligne directrice de Microsoft sur le mouvement (XAG 117).
- Le poids des polices Noto par écriture (question 9), donné en ordre de grandeur.

### 13.8 Ce que la conformité du 2026-11-30 a trouvé (seconde passe, 2026-11-30)

La relecture de conformité du premier brouillon (1 bloquant, 18 majeurs, 21 mineurs) a été vérifiée
point par point sur le texte, sur les designs cités (lus sur `develop`) et sur le code de l'aperçu.
Tous les constats sont justes ; aucun n'est écarté. Ce qui a changé, et où :

| Constat | Correction | Où |
|---------|------------|----|
| B1 actions sans commande | `ui.root.open`, `ui.root.close` (cible hors écran), `ui.root.set` et `ui.root.reset` (zone sûre, échelle, direction, langue…), `ui.animation.list`, `.play`, `.stop` (et les animations déclarées en données), `ui.hit.get` ; plus `ui.file_dialog.open` et `ui.image.*` ; essai `ui_actions_have_commands` | §9, §3.10, §4 |
| M3 la demande 1 change `presentation.md` | la porte **décide avant l'écriture**, le producteur écrit lui-même ; rien n'est réécrit ; file d'injection et anneau de texte de l'interface ; un relâché suit son appui ; ce que garde le rejeu ; table des garanties tenues ; la course bornée et comptée, déclarée | §3.7, §5, §13.1, §13.5 (demande 1), §11 |
| M4 les clics et glissés passaient au jeu | sommes et boutons tenus **du jeu** dans `InputStateBoard`, lus par le jeu ; essais `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press` | §3.7, demande 1 |
| M5 les mouvements sur un même élément | `Interaction.moves` (`none`, `over`, `captured`), `input_owner` d'une vue 3D (`ui` ou `game`) | §3.2, §3.7, §4 |
| M1 « une seule écriture » mal imposée | liste fermée des rôles en un fichier ; `Leaf` permis dans deux crates seulement ; `game.*` refusé au moteur ; primitives sans intention ; composé sans pointeur brut ; `ui_debug` interdit à l'éditeur ; traits de surface en données ; un essai par voie ; résumé ramené à ce que le code impose | §3.5, §4, résumé |
| M2 dépendances vers le haut | les contrats sont déclarés en couche 2 (`InputGate` dans `t3dd_input`, `FinalComposeList` dans `t3dd_present`, `NativeMenuRows` et `FileDialogRequest` dans `t3dd_platform`) | §3.21 (neuf), §3.1, §4, demandes 1, 5, 8, 23, 24 |
| M6 partage entre fils | instantané par cellule sous numéro de séquence ; cache de formes écrit par la seule sous-étape 5, lu par emprunt partagé ; tampons de tracé déplacés ; peinture par tranches disjointes | §3.22 (neuf), §5, §6 |
| M7 les listes et leurs changements | `RowChange`, remis par le composant quand son alimentation émet | §3.15.1, §4 |
| M9 boîtes de fichiers | boîtes du système par un pont de `presentation.md` (demande 24), commande `ui.file_dialog.open`, choix dans le projet resté dessiné ; G2 et G3 corrigés | §3.15, §3.15.7 (neuf), §3.19, §10, §11 |
| M8 échelle et accessibilité | règle d'échelle d'une racine selon sa taille, avec arrondi pour la netteté ; `ui_access.*` déclarés avec défauts et bornes ; vision des couleurs appliquée à la palette | §3.2, §3.17, §9 |
| M10 table de l'aperçu | refaite sur `apercu/premiere-fenetre` à `ef428199` (qui contient `apercu/texte` à `dfc3c7a9`) : `sysmenu.rs`, `labels.rs`, `shell.rs`, `ui.rs`, `drop.rs`, `pointer.rs`, la fenêtre de réglages et tous les composants ; `muda` repris de l'aperçu | §3.16, §10 |
| M11 le chiffre de 13 ms | dit relevé du journal, pas un banc ; « la cause » devenue une hypothèse | §1, §3.16, résumé |
| M12 écarts non déclarés | lecture de la spec non faite, `vello_cpu`, fichiers partagés entre lots (et la course, la possession par fenêtre, le budget de mise en page, les gestes, le presse-papiers) | §13.1 |
| M13 techniques | T-EDI-1 à 5, 7, 8, 11, 15, 18, 19, T-RND-21, T-RND-29, T-PHY-16, T-EFX-23 ; T-UI-6 en écart | §8 |
| M14 images en P4 | `ImageRef`, `UiImages`, le raccord par `ImageRef::Asset` | §3.10, §4 |
| M15 lots qui se chevauchent | table fixe des sous-étapes et points d'accroche dans `stage.rs`, remplis par chaque lot depuis ses fichiers ; exception d'une ligne déclarée ; `ui-ecrans-moteur` sans dépendance de code | §14, §13.1 |
| M16 questions | douze questions, rangées, en mots simples, une phrase sur ce que chacune change ; téléchargements, barre de Windows, lecture de la spec ajoutées ; « votre consigne » ramené à la lecture de DEC-272 ; option interdite par DEC-265 retirée ; question de GNOME refaite sans la prémisse de GTK | §13.4, résumé |
| M17 Xbox | une colonne par plateforme | §3.19 |
| M18 gestes venus du moteur étudié | signalés à la porte (question 6) | §3.16, §13.1 |
| Mineurs 1 à 21 | noms de réglages accordés ; valeurs de la charte déclarées (écarts, icônes, barres sur la vue, courbe) ; `ui.capture` en `persist` avec un fichier ; noms de capacité de `presentation.md` ; le geste de `commandes.md` cité ; T3D-6 et DEC-081 signalés ; mise en page hors budget (demande 25 à `frame.md`) ; retour de la couche vivante sans image ; survol sans effet sans image ; première ouverture comptée ; `gate_allocates_nothing` ; INV-5 et INV-10 ; noms de styles de texte à nous ; rangée d'édition du menu selon le focus ; Fluent dû en P3b ; poids des polices chiffré ; résumé ; GNOME sous Wayland ; chemin `copy` ; seuil de C-11 ; source des exigences | passim |

**Complément du même jour** (demandé par l'architecte de `commandes.md`) : la colonne
« Destructrice ? » du §9 est accordée à `commandes.md` amendement 43 (points 60, 62, 67, 69) et à
DEC-270 et DEC-274 ; fermer un écran ou une racine garde ses brouillons (DEC-270 : garder coûte peu) ;
la marque « ne peut pas être annulée » se montre avant d'agir, sur le contrôle (§3.5).

## 14. Découpage en lots

**Règles de ce découpage.** Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux
lots ne possèdent jamais le même fichier, à une exception dite et déclarée au §13.1 :
`crates/t3dd_ui/Cargo.toml`, `src/lib.rs` et `src/module.rs` appartiennent à `ui-modele` ; chaque lot
suivant de `t3dd_ui` y **ajoute une ligne** (sa dépendance, sa déclaration de module, l'appel qui
inscrit ses sous-étapes, ses points d'accroche, ses commandes et ses réglages), sans en changer aucune,
et tous ces lots partent après la fusion de `ui-modele` (la manière de `presentation.md` §14 pour
`src/module.rs`). **Les points d'accroche** : `ui-modele` écrit dans `src/stage.rs` une table fixe des
sous-étapes du §5 et des points d'accroche du routage (surcouche modale, session de glisser), chacun
vide tant que son lot ne l'a pas rempli ; un lot remplit sa case depuis ses propres fichiers, par sa
ligne d'inscription dans `src/module.rs`, et ne touche jamais `stage.rs`. Ainsi `ui-entrees` route la
capture et le chemin sous le pointeur, et `ui-surcouches` et `ui-glisser-deposer` branchent la
surcouche modale et la session de glisser quand ils arrivent. Les
commandes et réglages d'un lot vivent dans ses fichiers à lui (`src/commands/<lot>.rs`,
`src/settings/<lot>.rs`). Chaque consigne d'agent nomme la spec `interface-en-jeu.md`, l'étude
`etude-interface-jeu.md`, la charte `trillion3d-interface.md` et ce design (DEC-260).

**L'ordre est celui dont l'éditeur a besoin** : le modèle et le texte, la place, un premier dessin et
les entrées (de quoi écrire les petits composants de `editeur.md`), puis les mécanismes des grands
composants, puis le dessin par la carte dès que les shaders se compilent, puis le reste.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `ui-modele` | module `ui` (déclaration, préparation, installation, arrêt) ; monde d'interface, racines, éléments sur le lien ordonné, composants de l'ECS du §3.2, aspects (§3.3) ; contrat de composant, `ControlSpec`, registre des rôles, `Painter` prêté aux seules feuilles, `Composer` ; dérivation `#[derive(Control)]` ; écrans : compilation par empreinte, ouverture en un lot de création, fermeture ; alimentations (index par type, sources réglage, document, champ publié, requête, compte à rebours) ; jetons, palette côté processeur, `derive_accent` ; ossature de l'étape : la table fixe des sous-étapes du §5 et des points d'accroche du routage, chaque case vide jusqu'à son lot ; liste fermée des rôles (`src/control/roles.rs`) ; règle de l'échelle d'une racine (§3.2) ; réserve des brouillons des fermetures ; images par pixels (`UiImages`) ; commandes `ui.status`, `ui.root.*` (ouvrir, fermer, poser et rendre les entrées), `ui.screen.*`, `ui.tree.get`, `ui.element.get`, `ui.element.prop.set`, `ui.control.list`, `ui.feed.list`, `ui.image.*` ; réglages des jetons, `ui.scale.*`, `ui.drafts.*`, `ui.image.keep_bytes` ; le contrôle `dev.ui.single_writing` et sa liste `tools/ui-leaf-crates.txt` | `crates/t3dd_ui/{Cargo.toml,src/lib.rs,src/module.rs,src/world.rs,src/element.rs,src/aspects.rs,src/stage.rs,src/control/**,src/template/**,src/feed/**,src/theme/**,src/commands/model.rs,src/settings/model.rs,tests/model.rs}` ; `crates/t3dd_ui_macros/**` ; le fichier du contrôle `dev.ui.single_writing` dans l'outillage des contrôles (emplacement fixé au départ avec `workspace.md`) | ce design `VALIDÉ` ; la porte de P1 ; `ecs.md` (lien ordonné, `changed_rows`, création en masse), `scene.md` (`ui_screen`), `commandes.md`, `reglages.md`, `core.md` (modules) et `frame.md` (`frame-L4` : l'étape d'interface) fusionnés ; demandes 17, 18, 20, 21 du §13.5 tenues | `control_role_taken_refused`, `control_role_unknown_refused`, `game_role_refused_to_engine_crate`, `primitive_kinds_bind_no_intent`, `composite_gets_no_raw_pointer`, `painter_only_for_registered_leaves`, `screen_open_is_one_batch`, `screen_close_keeps_drafts_and_round_trips`, `root_scale_rule_by_size`, `dirty_after_its_substep_waits_next_image`, `ui_actions_have_commands`, `screen_open_does_no_name_lookup`, `ui_types_hold_no_shared_pointer`, `feed_reads_nothing_when_unchanged`, `theme_contrasts_meet_minimums`, `accent_derivation_keeps_contrast`, `theme_change_rewrites_palette_only`, `ui_intents_resolve_commands`, `ui_module_idle_costs_nothing` ; `dev.ui.single_writing` passe sur le dépôt et échoue sur un doublon d'essai ; `tools/check.sh` passe |
| `ui-texte` | crate `t3dd_ui_text` : module `ui_text` ; polices du système (Fontique) et livrées, chargement en tâche de fond, repli par écriture ; formage et mise en lignes (Parley), clé de forme, cache par contenu borné, formage immédiat sous budget, tâches de formage (un contexte par worker, résultats par une file, §3.22) ; mesure par emprunt partagé ; réserve de tampons de tracé ; tracé calé des glyphes en couverture vers des pages du processeur ; extraction des contours en quadratiques ; messages (clés, pluriels, quinze langues, chargement par langue), pseudo-langue ; commandes `ui.text.get`, `ui.locale.check` ; réglages `ui.text.*`, `ui.locale*` | `crates/t3dd_ui_text/**` | ce design `VALIDÉ` ; `core.md`, `ordonnanceur.md` (bande `Deferred`), `reglages.md` ; téléchargements accordés (Parley déjà là ; `fluent-bundle`, `icu_plurals`) ; **parallèle à `ui-modele`** | `text_shaped_once_per_content`, `shape_cache_never_evicts_held`, `shaping_never_blocks`, `fifteen_languages_shape` (les langues de la charte, droite à gauche comprise), `glyph_raster_on_background`, `outline_to_quadratics_within_tolerance`, `pseudo_locale_grows_and_mirrors`, `message_plurals_per_locale`, `measures_share_text_service_read_only`, `raster_slabs_move_never_shared` |
| `ui-mise-en-page` | adaptateur Taffy (traits de bas niveau sur nos colonnes, `Cache` par élément), conversion de `LayoutRules`, directions début et fin, ancrage libre, murs, nœuds par mur en parallèle, budget et report, arrondi au pixel, taille provisoire d'un texte pas encore formé ; réglages de mise en page | `crates/t3dd_ui/src/layout/**`, `src/settings/layout.rs`, `tests/layout.rs` | `ui-modele`, `ui-texte` ; `taffy` accordé | `layout_stops_at_wall`, `rtl_mirrors_without_touching_rules`, `layout_over_budget_reports_and_keeps_old_rects`, `root_resize_does_not_rebuild`, `ui_stage_parallel_walls`, `hover_dirties_paint_only` ; zéro allocation sur une mise en page de 10⁴ éléments à 1 % |
| `ui-dessin-reference` | enregistrements d'instance, les huit genres, `Painter` complet, plages par élément, table des découpes, animations de peinture (table et évaluation de référence), régions abîmées, couches et tuiles côté processeur, répartition des instances par tuile, couche vivante (règle de passage), animations déclarées en données et jouées par commande, peinture parallèle par tranches disjointes, liste de composition ; **dessinateur de référence** (formes, ombres, glyphes de l'atlas et en courbes, images, traits) repris de `widgets/paint.rs` et de `text/glyphs.rs` de l'aperçu ; `ui.capture`, `ui.layer.get`, `ui.stats`, `ui.cache.trim`, `ui.animation.*` ; réglages `ui.layer.*`, `ui.tiles.*`, `ui.live.*`, `ui.blend_space`, `ui.instances.initial` | `crates/t3dd_ui/src/paint/**`, `src/commands/paint.rs`, `src/settings/paint.rs`, `tests/paint.rs`, `tests/golden/**` | `ui-mise-en-page` | `only_damaged_tiles_retraced`, `solid_tile_has_no_pixels`, `promote_and_demote_live`, `capture_headless_matches_golden`, `ui_at_rest_runs_nothing`, `ui_stage_allocates_nothing` (sans entrées), `paint_ranges_are_disjoint`, `animation_play_stop_round_trip`, `image_freed_after_last_image_in_flight` |
| `ui-entrees` | `UiGate` (la réalisation de `InputGate` de `t3dd_input`) et l'instantané de choix publié, cellule par cellule sous numéro de séquence (§3.22) ; publication des prises dès la sous-étape 1 ; `moves` et `input_owner` ; anneaux et file d'injection de l'interface lus par l'étape, fusionnés comme à la frontière ; `UiEvent` ; routage (capture, chemin sous le pointeur, focus, raccourcis ; la surcouche modale et la session de glisser par leurs points d'accroche) ; focus par joueur, portées, tabulation ; navigation à arêtes puis spatiale ; gestes (clic, double, long, glisser, molette, doigt avec inertie, pincement) ; table des raccourcis ; saisie de texte allumée par champ, zone du curseur ; service du presse-papiers (bureau, par `arboard`) ; curseur ; minuteries par demandes datées ; commandes `ui.element.activate`, `ui.element.set`, `ui.element.focus`, `ui.element.scroll`, `ui.focus.*`, `ui.input.simulate`, `ui.hit.get`, `ui.shortcut.*`, `ui.clipboard.*` ; réglages `ui.pointer.*`, `ui.caret.*`, `ui.scroll.*`, `ui.nav.*`, `ui.hit.*`, `ui.clipboard.max_bytes` | `crates/t3dd_ui/src/input/**`, `src/commands/input.rs`, `src/settings/input.rs`, `tests/input.rs` | `ui-dessin-reference` ; `presentation.md` amendé (demandes 1 à 3) et ses lots `entrees-L1`, `fenetre-L1` fusionnés ; demande 11 de `frame.md` ; `arboard` accordé | `gate_routes_by_published_hits`, `pointer_over_dead_zone_requests_nothing`, `relayout_under_still_pointer_updates_hover_once`, `spatial_navigation_is_deterministic`, `two_players_have_two_focuses`, `shortcut_conflict_refused_at_load`, `paste_arrives_next_image`, `ime_preedit_then_commit`, `caret_stops_blinking_after_idle`, `tooltip_opens_after_delay_without_images_before`, `injected_and_real_events_take_one_path`, `gate_reads_snapshot_while_published`, `gate_allocates_nothing`, `gate_keeps_one_writer_per_ring`, `release_follows_its_press`, `game_sums_skip_ui_routed_motion`, `ui_drag_does_not_move_game_camera`, `hud_press_is_not_a_game_press`, `simulated_input_routes_like_real`, `surface_over_moves_reach_ui`, `no_gate_no_cost` |
| `ui-surcouches` | pile de surcouches par racine, `place_floating` (retournement, glissement, hauteur bornée, défilement), fermeture légère, Échap, voile et piège de focus, retour du focus, bulle unique (délai, grâce, fermeture), `MenuModel` (libellé, raccourci, grisure et raison, marque « ne peut pas être annulée », lus du registre), boîte de confirmation de `commandes.md` §3.9.2, menu de l'application résolu en `NativeMenuRows` et remis au pont du système par différences (§3.15.6), demandes de boîte de fichiers (`FileDialogRequest`, §3.15.7) et leurs réponses, point d'accroche de la surcouche modale rempli, pile de notifications ; `ui.overlay.*`, `ui.menu.get`, `ui.menu.choose`, `ui.file_dialog.open` ; réglages `ui.tooltip.*`, `ui.menu.*`, `ui.toast.*`, `ui.overlay.max_depth` | `crates/t3dd_ui/src/overlay/**`, `src/commands/overlay.rs`, `src/settings/overlay.rs`, `tests/overlay.rs` | `ui-entrees` ; pour le menu et les boîtes du système : demandes 23 et 24 tenues par `presentation.md` (les types de `t3dd_platform`) ; sans elles, le reste du lot part et ces deux parties attendent | `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`, `modal_traps_focus_and_returns_it`, `refused_control_keeps_its_tooltip`, `menu_model_reads_availability`, `app_menu_rows_resolve_commands`, `app_menu_sends_only_changed_rows`, `no_control_role_draws_a_menu_bar`, `edit_menu_row_follows_focus`, `no_way_back_mark_shown_before_acting`, `file_dialog_reply_plays_its_command`, `file_dialog_never_blocks_an_image` |
| `ui-rangees` | `RowWindow`, `CellWindow`, `RowSource`, réservoir de rangées recyclées par clé, hauteurs fixes et variables (arbre de Fenwick), ancre de défilement, sélection par clés et clavier, arbre aplati par clés dépliées, grille à colonnes et en-têtes figés, couche de défilement à tuiles, têtes collantes ; réglages `ui.rows.*` | `crates/t3dd_ui/src/rows/**`, `src/settings/rows.rs`, `tests/rows.rs` | `ui-entrees` | `rows_scroll_100k_allocates_nothing`, `variable_heights_find_row_in_log_n`, `estimated_heights_corrected_without_jump`, `selection_survives_sort_and_filter`, `tree_unfold_inserts_only_children`, `grid_virtualises_both_axes`, `scroll_traces_only_entering_tiles`, `row_source_change_reads_only_changed_rows`, `row_window_reads_nothing_without_change` |
| `ui-saisie-texte` | `TextDraft` sur l'éditeur de Parley (une ligne, plusieurs lignes, sélection, mots, lignes, ordre visuel, préédition, collage, champ secret, annulation locale, un pas à la validation, réserve) ; `TextDocument` (paragraphes, mise en lignes virtualisée, plages de style du dehors, gouttière, sélection à travers les paragraphes) ; réglages `ui.edit.*` | `crates/t3dd_ui/src/edit/**`, `src/settings/edit.rs`, `tests/edit.rs` | `ui-entrees` ; `ui-texte` | essais d'acceptation de `edit.rs` de l'aperçu portés ; `rtl_caret_moves_visually`, `ime_preedit_then_commit`, `edit_session_is_one_undo_step`, `text_document_edit_relayouts_one_paragraph`, `secret_field_refuses_copy`, `edit_grow_counted_never_per_image` |
| `ui-dessin-carte` | crate `t3dd_ui_draw` : `UiDrawer` par la carte ; plages envoyées par `RangeBuffer` ; atlas en pages (étagères, éviction d'une page) et envoi des glyphes tracés ; magasin de courbes en bandes ; shaders (instances, courbes exactes avec dilatation dynamique, part de la passe finale) en Slang ; tracé des tuiles abîmées (un dessin par page touchée), bandes gardées ; couche vivante et animations évaluées dans le shader ; palette ; liste de composition remise à la passe finale ; genre `View` (avec une image de vue d'essai) | `crates/t3dd_ui_draw/**` (shaders compris) | `ui-dessin-reference` ; `gpu.md` (`gpu-L1` à `gpu-L4`, `metal-L1`, `metal-L2`) ; **`shaders-et-pipelines.md` validé et son lot de compilation** ; demande 8 tenue par `presentation.md` ; `render-graph.md` (sinon accès déclarés, §3.20) | `gpu_matches_reference_within_tolerance`, `draws_do_not_grow_with_elements`, `atlas_full_evicts_one_page`, `missing_glyph_drawn_as_curves_then_atlas`, `view_only_change_runs_no_ui_stage`, `no_pipeline_created_after_load` (C-3) ; une capture de `examples/p3b-interface` à l'écran de la machine de mesure |
| `ui-glisser-deposer` | `DragSession`, charge typée, fantôme dans la couche vivante, zones de dépôt et retours (contour, filet), ouverture au survol, défilement au bord, dépôt en un pas, dépôt sur cible disparue refusé, glisser entre fenêtres (positions d'écran ; bloqué sous Wayland), fichiers déposés depuis le système ; `ui.drag.simulate` ; réglages `ui.drag.*` | `crates/t3dd_ui/src/drag/**`, `src/commands/drag.rs`, `src/settings/drag.rs`, `tests/drag.rs` | `ui-surcouches`, `ui-rangees` ; demandes 4 et 7 de `presentation.md` | `drop_is_one_undo_step`, `drop_on_vanished_target_refused`, `drag_between_windows`, `os_files_drop_opens_session`, `cross_window_blocked_visibly_on_wayland` |
| `ui-surface-libre` | `FreeSurface` : transformation de vue (`f64`), zoom par axe, molette, pincement, touches, barre de zoom commune ; sous-arbres posés dans le contenu ; traits ; index spatial, choix, sélection par rectangle ; transformation en constante du shader pendant le geste, tuiles au repos ; mini-carte ; niveau de détail du texte ; réglages `ui.surface.*` | `crates/t3dd_ui/src/surface/**`, `src/settings/surface.rs`, `tests/surface.rs` | `ui-entrees`, `ui-dessin-reference` | `surface_pan_writes_one_constant`, `surface_draws_only_visible_items` (10⁴ objets), `rubber_band_selects_by_index`, `zoom_keeps_point_under_pointer`, `minimap_adds_no_memory`, `surface_strokes_only_through_painter` |
| `ui-accessibilite` | crate `t3dd_ui_access` : module `ui_access` ; adaptateurs par `accesskit_winit` (crochet de création de fenêtre), arbre construit à la demande, mises à jour par aspect « sens », actions traduites en commandes `ui.*`, état « focus visible », lecture des faits `platform.a11y.*` vers la racine, échelle de texte, contraste, correction de la palette pour la vision des couleurs, réduction du mouvement, `ui.check.access`, `ui.a11y.tree.get` ; réglages `ui_access.*` (§9) | `crates/t3dd_ui_access/**` | `ui-entrees` ; demande 5 de `presentation.md` ; `accesskit`, `accesskit_winit` accordés | `a11y_tree_built_only_on_client`, `ui_assistive_actions_are_commands`, `focus_visible_only_after_keys`, `access_check_every_example_screen`, `color_vision_rewrites_palette_only`, `text_scale_bounds_of_the_chart` |
| `ui-debogage` | crate `t3dd_ui_debug` : module `ui_debug` (marque `test`) ; petite surcouche immédiate de compteurs ; vues des régions abîmées, tuiles, couche vivante, murs, grille ; réglages `ui_debug.show.*` | `crates/t3dd_ui_debug/**` | `ui-dessin-reference` | `debug_module_absent_from_production`, `debug_views_read_commands_only` |
| `ui-exemple` | `examples/p3b-interface` (§12), avec et sans fenêtre, piloté par `ui.*` | `examples/p3b-interface/**` | `ui-surcouches`, `ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-glisser-deposer` (et `ui-dessin-carte` pour la fenêtre par la carte) | l'exemple se lance, se pilote par le terminal, passe `pseudo_locale_every_screen` et `access_check_every_example_screen` |
| `ui-plateforme-saisie-mobile` | saisie de texte et méthode de saisie sous iOS (protocole de saisie d'UIKit) et Android (connexion de saisie de la vue) ; presse-papiers d'iOS et d'Android ; dossiers DEC-083 de chaque fonction native | fichiers neufs de `t3dd_apple_bridge` et `t3dd_android_bridge`, et de `t3dd_platform` pour leur branchement (noms fixés au départ avec `presentation.md`) | `ui-saisie-texte` ; les lots de frontière Apple et Android de `presentation.md` ; demande 9 | `ime_preedit_then_commit` rejoué sous iOS et Android (simulateurs) ; capacité `[text]` passée de bloquée à prise |
| `ui-plateforme-stylet` | pression, inclinaison, genre d'outil : messages de pointeur de Windows, evdev, Android, AppKit, UIKit ; enregistrements de stylet ; dossiers DEC-083 | fichiers neufs des trois crates-frontière et de `t3dd_input` | `ui-entrees` ; demande 9 | `pen_pressure_reaches_control` (injection), capacité `[pen]` prise là où le lot l'écrit |
| `ui-plateforme-a11y-faits` | faits `platform.a11y.*` sous Linux (portail du bureau par D-Bus, Rust sûr) et Android | fichiers neufs de `t3dd_platform` et `t3dd_android_bridge` | `ui-accessibilite` ; demande 9 | faits lus et relus sur l'avis du système ; capacité `[accessibility]` prise |
| `ui-ecrans-moteur` | l'écran de calibration du blanc de papier (écrit `present.hdr.paper_white_nits`), le menu de remappage (sur les commandes `input.*`) ; `ui.calibration.open`, `ui.remap.open` | les deux documents d'écran (emplacement fixé avec `editeur.md`) ; `crates/t3dd_ui/src/commands/screens.rs` | `ui-exemple` ; **aucune dépendance de code** vers la crate des composants : un document d'écran nomme ses genres par leur nom, résolus à l'ouverture par le registre ; ses essais attendent seulement que les composants de `editeur.md` (question 5) soient inscrits | les deux écrans s'ouvrent et se pilotent par commandes, sans fenêtre ; la calibration écrit le réglage |
| `ui-bancs` (agent de mesures) | `bench/interface-au-repos`, `bench/interface-charge`, `bench/cmp-interface`, scénario de clic de `bench/latence` ; et les `prep-ui-*` que la question 1 retient | `bench/interface-au-repos/**`, `bench/interface-charge/**`, `bench/cmp-interface/**`, `bench/prep-ui-*/**` | `ui-dessin-carte`, `ui-exemple` (les `prep-ui-*` de bibliothèques seules peuvent partir plus tôt) | fiches de banc, résultats JSON avec machine, commande et commit |

**Parallélisme possible.** `ui-modele` et `ui-texte` ensemble ; après `ui-entrees`, `ui-surcouches`,
`ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-accessibilite` ensemble ; `ui-dessin-carte`
dès que ses designs amont existent, en parallèle de tout ce qui suit `ui-dessin-reference`.
**Le premier visible** : après `ui-dessin-reference` et `ui-entrees`, `editeur.md` peut écrire ses
petits composants et les montrer (question 4).

**Lots de P6b** (pour mémoire ; ils se découpent dans le design de P6b) : `ui-monde-texture`,
`ui-monde-courbes`, `ui-monde-compositeur` (T-UI-11) ; `ui-jeu-liaisons` (alimentations typées sur
l'état du jeu, avec `code-de-jeu.md`) ; `ui-lecteur-console` (T-UI-8) ; `ui-sous-titres` ;
`ui-controles-xag` (contrôles automatiques sur chaque écran d'un jeu, sur `ui.check.access`).
`ui-vecteurs` (module `ui_vector`) est à P8.

## 15. Amendements

Aucun : ce design est un brouillon.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
