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

**Ce que ça change pour l'éditeur.** Chaque champ, bouton, liste ou ligne a **une seule écriture**
(DEC-265) : ce design fixe la forme commune d'un « composant » et l'impose par le code (un panneau
n'a tout simplement pas l'outil qui dessine ; il ne peut qu'assembler des composants déclarés). Il
fournit aussi ce dont les grands composants ont besoin : des listes et des arbres de cent mille
lignes où seules les lignes visibles coûtent ; une surface qu'on fait glisser et qu'on zoome (courbes,
ligne de temps, graphe de nœuds) ; le texte sur plusieurs lignes avec sélection, saisie du chinois ou
du japonais et écriture de droite à gauche ; le glisser-déposer entre panneaux, entre fenêtres et
depuis le bureau ; les menus, bulles et fenêtres qui s'empilent. La vue 3D placée dans l'éditeur ne
fait jamais redessiner l'interface autour d'elle (DEC-039).

**Ce que ça change pour un jeu.** Le même système, sans rien de l'éditeur : un écran de jeu immobile
ne coûte rien, une barre de vie qui bouge ne coûte que sa barre, et un jeu qui ne prend pas le module
`ui` ne l'embarque pas.

**Ce que devient l'aperçu.** Son comportement est gardé : chaque petit composant de l'aperçu
(reçoit un événement, rend une intention, garde son état) entre presque tel quel dans la forme
commune. Ce qui est réécrit, c'est le dessin : l'aperçu peint chaque pixel sur le processeur (13,0 ms
par image en moyenne, 18,0 au pire, à 3 400 × 2 080 pixels) ; ici la carte graphique dessine, et
seulement ce qui a changé. Le code de dessin de l'aperçu n'est pas jeté : il devient le **dessin de
référence** qui sert aux essais et aux captures sans carte graphique. La table complète est au §3.16.

**Ce qui n'est pas mesuré.** Rien de ce design n'est mesuré : aucun banc n'a été écrit ni lancé (consigne
du mainteneur). Les huit bancs `prep-ui-*` que l'étude demandait avant la porte sont décrits au
§13.2 avec ce que chacun tranche et le choix que le design prend sans lui. Le plus important : le
texte à deux chemins (atlas net pour le texte courant, courbes exactes pour le reste) et la façon de
garder l'image de l'interface (des tuiles gardées, plus une couche « vivante » pour ce qui bouge).

**Ce que le design promet, en chiffres à vérifier par les bancs** : au repos, zéro travail et zéro
image ; un changement local coûte autant avec 1 000 éléments qu'avec 100 000 ; le nombre de dessins
envoyés à la carte ne dépend ni du nombre d'éléments ni du nombre d'images ; aucun accroc quand un
texte neuf apparaît ou quand l'atlas des lettres est plein.

**Les questions qui sont à vous** (§13.4, chacune avec ma recommandation en premier) :
1. Où vivent les composants (une crate à eux pour l'éditeur et les jeux, ou ailleurs) ?
2. Valider ce design sans attendre ses bancs (comme pour P1), ou lancer les bancs d'abord ?
3. Tant que la compilation de nos shaders n'existe pas, montrer l'éditeur par le dessin de référence
   sur le processeur, ou attendre ?
4. Les couleurs se mélangent-elles comme dans l'éditeur web (même rendu à l'œil) ou en lumière
   linéaire ?
5. Le repère du focus au clavier et à la manette, que la charte n'a pas.
6. Les polices livrées avec un jeu (leurs licences sont à vous).
7. Le glisser-déposer vers le bureau et le copier-coller d'images : maintenant ou en P8.
8. Sous Linux, sur un bureau sans menu global (GNOME), où mettre les menus de l'application, puisqu'ils
   ne se dessinent jamais dans l'en-tête ?

**Le menu de l'application est toujours celui du système** (votre consigne) : barre de menus du
système sous macOS, barre native de la fenêtre sous Windows, menu global du bureau sous Linux. Ce
système ne dessine jamais de barre de menus ni de boutons de fenêtre ; il déclare les menus, et un pont
de la couche des fenêtres (`presentation.md`) les donne au système (§3.15.6).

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
| **Le menu de l'application, toujours natif** (consigne du mainteneur, 2026-11-30 : « le menu doit être natif ») : la barre de menus du système sous macOS, la barre de menus native de la fenêtre sous Windows, le menu natif du bureau sous Linux ; **jamais une barre dessinée dans l'en-tête de la fenêtre** ; et rien de ce que la fenêtre du système offre déjà (boutons de fenêtre, plein écran) n'est redessiné | ce design **déclare** les menus (le modèle de menu, §3.15.6) et ne dessine pas de barre de menus ; le **pont** qui les donne au système est à `presentation.md` (module `window`, ses crates-frontière), demande 23 du §13.5 ; les menus de l'éditeur (leur contenu) sont à `editeur.md` |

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
§10 : prepass, peinture, regroupement, envoi des sommets, chaque image) est rendue au jeu. **Contre
l'aperçu** (13,0 ms en moyenne par image, 18,0 au pire, à 3 400 × 2 080, dessin sur le processeur) :
au repos 0 ms ; seuils proposés pour une interaction courante (survol qui change, frappe dans un
champ, menu qui s'ouvre) à la même taille : au plus 0,5 ms de processeur et 0,5 ms de carte
(médiane, `bench/interface-charge`, machine de mesure).

## 2. Exigences reprises des specs

### `interface-en-jeu.md` : les seize exigences

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` écran immobile : aucun temps de processeur | §3.12 (aucune image demandée sans changement), §5 (l'étape n'a pas de nœud sans demande) ; essai `ui_at_rest_runs_nothing` ; C-5 |
| `EX-2` coût proportionnel au changement | §3.3 (aspects sales), §3.6 (murs de recalcul), §3.10 (instances écrites par plages, tuiles abîmées seules) ; `bench/interface-charge` |
| `EX-3` détection exacte et locale, aucun sondage | §3.4 (abonnements sur `changed_rows`, événements de commandes, réglages) ; essai `feed_reads_nothing_when_unchanged` |
| `EX-4` aucune allocation sur le chemin chaud | §6 (réserves à la création, arènes de worker) ; essai `ui_stage_allocates_nothing` (C-2) |
| `EX-5` sans bloquer la simulation ; parallèle | §5 : étape d'interface sur les workers de l'image, sous-arbres en parallèle, formage et tracé des lettres en tâches de fond |
| `EX-6` dessins par combinaisons d'état ; écran statique : dessin sauté | §3.10, §3.11 : une seule pipeline d'instances, liaison unique ; tuiles gardées ; rien envoyé au repos |
| `EX-7` écrans en données et en Rust, événements typés | §3.5 (contrat de composant), §3.7 (intentions → commandes typées) ; aucun script |
| `EX-8` création peu coûteuse | §3.2 : un écran est un document compilé, projeté en un lot de création (`ecs.md` §3.8) ; `prep-ecs-masse` cas 10 000 éléments |
| `EX-9` texte formé et gardé par contenu ; lettre neuve sans blocage ; atlas plein sans invalidation globale | §3.8 |
| `EX-10` zone sûre, échelle, direction d'écriture : entrées de la mise en page, changement localisé | §3.6 (entrées de la racine ; directions début et fin) |
| `EX-11` le même placement pour le dessin, le choix sous le pointeur et la navigation ; pointeur immobile sans travail | §3.6 (rectangles placés), §3.7 (grille de choix publiée, porte au producteur) |
| `EX-12` interface dans le monde : coût nul sans changement | point d'accroche §3.14 ; lots P6b |
| `EX-13` focus, capture, navigation par données ; ordre déterministe ; plusieurs joueurs | §3.7 (focus par joueur, arêtes explicites puis recherche spatiale) ; essai `spatial_navigation_is_deterministic` |
| `EX-14` arbre, état, compteurs lisibles par commande, sans fenêtre | §9 (`ui.tree.get`, `ui.element.get`, `ui.stats`) |
| `EX-15` tout écran testable sans fenêtre | §3.10 (dessin de référence sur le processeur), §3.7 (entrées simulées par le même chemin) ; `ui.capture` |
| `EX-16` le socle sert l'éditeur sans que le jeu en paie le coût | §3.13 (le jeu ne paie que ce qu'il prend : listes, surface libre, glisser-déposer sont des parties sans coût tant qu'aucun élément ne les emploie) |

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
| Pas de fusion des gestes ici | charte Q-19 | `commandes.md` (classe « geste ») ; ce design émet le début, les mises à jour et la fin (§3.7) |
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
| `t3dd_ui` | `ui` | monde d'interface, éléments, contrat de composant et registre, écrans, abonnements, aspects, mise en page (adaptateur Taffy), entrées et focus, surcouches, rangées virtuelles, surface libre, édition de texte, glisser-déposer, animations, peinture en instances, tuiles côté processeur, dessin de référence, commandes et réglages `ui.*` | `t3dd_ui_text`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_scene`, `t3dd_frame`, `t3dd_command`, `t3dd_settings`, `t3dd_tasks`, `t3dd_input`, `t3dd_platform`, `t3dd_math`, `t3dd_collections`, `t3dd_alloc`, `t3dd_module` ; `taffy` |
| `t3dd_ui_macros` | — | la dérivation `#[derive(Control)]` qui écrit la table de fonctions d'un composant (§3.5) | `syn`, `quote` (déjà au plan des crates de macros) |
| `t3dd_ui_text` | `ui_text` | polices (système et livrées), repli par écriture, formage et mise en lignes (Parley), cache par contenu, tâches de formage, mesure, tracé des glyphes calés sur la grille, extraction des contours, messages (clés, pluriels), pseudo-langue | `parley` (avec `fontique`, `harfrust`, `skrifa`, ICU4X), `t3dd_tasks`, `t3dd_settings`, `t3dd_collections` |
| `t3dd_ui_draw` | `ui` (sa partie carte) | instances sur la carte, atlas en pages, courbes des glyphes (méthode Slug), tuiles, couche vivante, liste de composition, palette des jetons, shaders | `t3dd_ui`, `t3dd_gpu`, `t3dd_shader` |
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
la changer ne salit que ce qui en dépend (EX-10).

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
| `Interaction` | prend le pointeur, prend le focus, portée de focus, arêtes de navigation, curseur, raccourcis locaux, zone de dépôt | choix |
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
(charte §5.6, Q-19). L'interface n'a pas d'autre voie d'écriture (PIL-3).

**Composer, jamais redessiner.** Un composant composé (une ligne de propriété, un champ vecteur fait
de trois champs numériques, un panneau) reçoit un `Composer`, qui ne sait que créer des enfants
**par genre inscrit** et poser leurs règles, jetons, textes, alimentations et intentions. Il n'a pas
de `Painter`. Un panneau de l'éditeur est un composé, ou un document d'écran : **il ne peut donc pas
dessiner un champ à la main**, faute de l'outil qui dessine.

**Comment le design impose « une seule écriture par sorte » :**

1. **Le registre des rôles** (`ControlRegistry`). Chaque genre déclare un rôle (`field.text`,
   `field.number`, `field.vector`, `field.color`, `field.file`, `button`, `button.tool`, `toggle`,
   `choice.list`, `choice.segmented`, `list.row`, `tree.row`, `table`, `menu`, `tooltip`, `dialog`,
   `toast`, `tabs`, `section`, `slider`, `scroll`, `text.multiline`, `surface.curve`, `surface.graph`,
   `surface.timeline`…). Le registre refuse au démarrage un second genre qui prend un rôle déjà pris
   (`ui.control_role_taken`, avec les deux genres), et la liste des rôles est lisible par commande
   (`ui.control.list`). Une **variante** (un champ de recherche, un nombre à bande d'axe) est un
   paramètre du genre, jamais un second genre.
2. **Le peintre n'est donné qu'aux feuilles inscrites.** `Painter` n'a pas de constructeur public ;
   l'étape le prête à `paint` d'un genre `Leaf` inscrit, et à lui seul.
3. **Un contrôle automatique** (`dev.ui.single_writing`, étape de `tools/check.sh`, à écrire au lot
   `ui-modele`) : il liste toutes les dérivations `Control` du dépôt et échoue si deux déclarent le
   même rôle, ou si un type d'un dossier de panneaux (`crates/t3dd_editor/src/panels/**`, et ce que
   `editeur.md` nommera) dérive un `Leaf`. Un composant qui manque se demande : il ne se réécrit pas
   dans un panneau.
4. **Le test de parité** (`commandes.md` §3.10) : chaque intention qu'un élément déclare résout une
   commande inscrite (`ui_intents_resolve_commands`).

**Ce qui est permis à un jeu.** Un jeu peut écrire ses propres composants (une mini-carte, une
boussole) : il les inscrit avec un rôle à lui (`game.<nom>`) ; la règle est la même.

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
(`frame.md`) ; ce qui ne tient pas reste à l'image suivante, l'élément garde son ancien rectangle,
et une image de plus est demandée : **l'étape n'attend jamais** (`frame.ui_over_budget`). Les
rectangles sont arrondis au pixel physique au placement (fonction d'arrondi de Taffy), une fois.

**Le texte dans la mise en page.** La mesure d'un texte vient du cache de formage (§3.8) ; un texte
pas encore formé prend une **taille provisoire** (largeur en caractères moyens de sa police, hauteur
d'une ligne) et sera remesuré quand sa forme arrive : pas d'attente, et un saut de taille d'une image
au plus, dit par `ui.text_late` (compté).

### 3.7 Les entrées, le focus, la navigation

**La porte d'interface, au producteur** (demande à `presentation.md`, §13.5). Les anneaux d'entrée
n'ont qu'un lecteur, la frontière du pas (`presentation.md` §3.10) ; attendre cette frontière
ajouterait jusqu'à un pas de retard à chaque clic de l'interface, et ne marcherait pas sur un hôte
sans piste. Ce design demande donc que **chaque producteur** (le fil principal de winit, le fil des
entrées brutes, les gestionnaires de GameController, le fil des manettes, l'injection) passe chaque
enregistrement à une **porte** (`UiInputGate`, trait objet installé par le module `ui`) qui répond
« interface », « jeu » ou « les deux », et l'écrive dans l'anneau correspondant (l'anneau de
l'interface a ce producteur pour seul écrivain et l'étape d'interface pour seul lecteur). La porte
décide en lisant, sans verrou, l'**instantané de choix** que l'étape publie à chaque mise en page :

| Ce que la porte lit | Ce qu'elle en fait |
|---------------------|--------------------|
| la **grille de choix** de la fenêtre (cellules de `ui.hit.cell_px`, chacune la liste des éléments qui prennent le pointeur, dans l'ordre du dessin) | un appui, un relâché, une molette, un toucher sur un élément qui prend le pointeur → interface ; ailleurs → jeu |
| l'élément sous le pointeur au dernier passage | un mouvement qui reste sur le même élément, sans capture ni glisser → **rien** pour l'interface (aucune écriture, aucune image) ; qui change d'élément → interface, et demande d'image de la fenêtre |
| la capture du pointeur, la session de glisser, la surcouche modale | tout le pointeur → interface |
| le focus clavier de chaque joueur (un champ, un menu ouvert, une portée qui prend le clavier) | touches et texte de ce joueur → interface ; sinon → jeu |
| la portée de manette d'un joueur (un menu de jeu ouvert) | ses boutons de navigation → interface |

Le pointeur immobile ne produit rien ; un pointeur qui traverse une zone sans effet coûte **une
lecture de cellule par événement**, sur le fil du producteur, sans image (EX-11, contre `GUI-F6` et
CL-14). La cible d'un appui est l'élément **affiché** sous le pointeur, donc celui de la dernière
image présentée, ce qui est ce que voit la personne (INV-4 de la spec, assumé). Une entrée simulée
(`input.event.simulate`, `ui.input.simulate`) passe par la même porte (PIL-13).

**Le routage, dans l'étape.** Les événements de l'anneau de l'interface sont lus dans l'ordre, puis
routés : capture d'abord, puis surcouche modale, puis le chemin sous le pointeur (de la feuille vers
la racine, chaque composant pouvant répondre « pris » par son intention) ; touches et texte au
focus du joueur, puis aux raccourcis de la portée (ci-dessous), puis rendus au jeu s'il ne les prend
pas (une touche non prise est réécrite dans l'anneau du jeu par l'étape, datée de son heure
d'origine). Les rappels des composants tournent ici, jamais dans la peinture (INV-9).

**Le focus, par joueur** (`commandes.md` §3.18.2) : chaque joueur local a son élément focalisé, sa
portée et son historique (retour au précédent à la fermeture d'un menu). L'ordre de tabulation est
l'ordre du lien ordonné dans la portée, déterministe ; une portée modale le garde en boucle (piège
de focus d'un dialogue, charte §4.12).

**La navigation à la manette et aux flèches** (T-UI-9, EX-13, Q-11) : d'abord les **arêtes
explicites** de l'élément (`nav.up`, `nav.down`, `nav.start`, `nav.end`, par chemin stable), puis la
**recherche spatiale** sur les rectangles placés de la portée : candidats dans le demi-plan de la
direction, score = distance sur l'axe + `ui.nav.cross_axis_weight` × écart sur l'autre axe, égalité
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
copié) passent en interne sans le système ; le format du système pour eux est la question 7.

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
Android ; étude §2.3) : son choix et ses licences sont la question 6. Une écriture qui n'a pas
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
| **courbes exactes** (méthode Slug : brevet US 10,373,352 versé au domaine public le 2026-03-17, shaders de référence publiés sous licence MIT ; nos shaders écrits d'après l'algorithme) | grandes tailles, texte tourné, en perspective, zoomé (surface libre, §3.15.2), panneaux du monde (P6b), animation d'échelle ; **et tout glyphe pas encore dans l'atlas** | contours en courbes du second degré (une cubique se coupe en quadratiques à la tolérance `ui.curves.cubic_tolerance`), rangés en **bandes** horizontales et verticales (`ui.curves.bands`) dans un tampon de la carte ; le shader de fragments compte la couverture exacte par les courbes de sa bande ; **dilatation dynamique** d'un demi-pixel dans le shader de sommets (petites tailles, perspective) ; emoji en couleur par couches empilées (étude §2.4) |

La frontière entre les deux chemins (`ui.text.atlas_max_px`) et le gain réel de l'atlas sur les
courbes aux petites tailles se tranchent par `prep-ui-texte` (§13.2) ; si les courbes seules suffisent,
un seul chemin reste et l'atlas sort (DEC-191).

**L'atlas en pages, jamais vidé d'un coup** (contre `GUI-F9`, CL-8). L'atlas est un tableau de pages
(`ui.atlas.page_px`, règle lue sur la carte : la plus grande taille de texture admise, bornée ;
`ui.atlas.pages_max`) ; un glyphe y prend une place par un rangement en étagères. Chaque page note la
dernière image où l'un de ses glyphes a servi. Pleine, la page la **moins récemment servie** et non
servie depuis `ui.atlas.keep_images` images est rendue et réemployée ; ses glyphes encore demandés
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

**Les animations de peinture** (étude §2.6) : couleur, opacité, décalage, échelle, entre deux
valeurs, depuis une heure, sur une durée, selon une courbe à nous ; évaluées **dans le shader** à
partir de l'heure de l'image. Le processeur ne travaille qu'au début et à la fin ; pendant
l'animation, l'élément est dans la couche vivante et sa racine tient une activité de sortie (des
images, sans calcul). `ui_access.reduce_motion` ramène toute durée à zéro. Les animations de mise en
page sont rares, bornées, comptées au budget de l'étape.

**L'opacité d'un groupe.** Une opacité posée sur un élément multiplie celle de ses descendants (exact
quand ils ne se chevauchent pas) ; un élément marqué `opacity_group` se trace dans une couche à lui,
composée avec son opacité (exact toujours, une couche de plus).

**Le dessinateur de référence, sur le processeur** (EX-15). Les mêmes huit genres, tracés en pixels
par le processeur à partir des mêmes enregistrements : le code de dessin de l'aperçu (formes par
distance signée, couverture des glyphes, ombres) en devient la base (§3.16). Il sert : aux captures
sans carte graphique (`ui.capture`, CI, agents) ; aux essais d'or, qui comparent la carte au
dessinateur de référence à une tolérance près (`gpu_matches_reference_within_tolerance`) ; et, si le
mainteneur le choisit (question 3), à montrer l'éditeur avant que nos shaders se compilent. Il ne
trace, lui aussi, que les tuiles abîmées.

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
fois dans ses tuiles. Ce qui bouge sans arrêt ne coûte donc jamais deux tracés, et ce qui ne bouge
plus ne coûte plus rien.

**La composition.** L'interface donne à la passe finale de la fenêtre une **liste de composition**
(`UiComposeList`) : dans l'ordre, les vues (genre `View` : l'image d'une vue 3D, dans son rectangle,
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

Les grands composants de l'éditeur (inventaire du 2026-11-30 : G1 texte sur plusieurs lignes, G2
sélecteur de fichiers, G3 grille de valeurs, G4 éditeur de courbes, G5 ligne de temps, G6 graphe de
nœuds, G7 éditeur de code) s'écrivent dans `editeur.md`. Ils reposent sur **cinq mécanismes communs**
de `t3dd_ui`, écrits une fois ; aucun grand composant ne réécrit le sien.

| Mécanisme | Sert à |
|-----------|--------|
| rangées virtuelles (§3.15.1) | G2, G3, G7 ; arbre de scène, navigateur, listes, tables, menus longs |
| surface libre (§3.15.2) | G4, G5, G6 ; page zoomable de l'éditeur d'interface (charte Q-23) |
| texte en plusieurs lignes (§3.15.3) | G1, G7 ; champs JSON, messages |
| glisser-déposer (§3.15.4) | arbre de scène, navigateur, champ de fichier, vue 3D, onglets, rail de panneaux, G5, G6 |
| surcouches et leur pile (§3.15.5) ; menu de l'application déclaré au système (§3.15.6) | menus, bulles, dialogues, notifications, sélecteurs, G2 |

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
  un composant d'édition posé dessus pendant l'édition (G3) ;
- le conteneur est une **couche** à tuiles dans l'espace de son contenu (§3.11) : défiler change un
  décalage, trace seulement les tuiles qui entrent ;
- le **défilement** : molette, barre (le composant de barre de défilement de l'aperçu), doigt avec
  inertie, glisser près d'un bord pendant un glisser-déposer, « amener en vue » une clé
  (`ui.element.scroll`), têtes collantes de sections.

Mémoire : O(rangées en vue) éléments, plus 4 octets par rangée pour les hauteurs variables ; cent
mille lignes coûtent 400 Kio de hauteurs et le prix d'une vue. Filtrer et trier sont l'affaire de la
source, hors de l'image si c'est long (un travail de fond, puis un nouveau compte).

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
  `drag.ghost_opacity`, charte §5.5), ou un composant fantôme que la source déclare ;
- une **zone de dépôt** est une donnée de l'élément (`Interaction.drop_zone` : sortes acceptées,
  zones « avant, dans, après » d'une rangée) ; au survol, l'élément reçoit l'intention de survol et
  montre l'acceptation (contour accent), le refus (contour danger) ou rien, et le filet d'insertion
  de 2 px dans un arbre (charte §5.5) ; un dossier replié survolé `ui.drag.open_delay_ms` s'ouvre
  (demande d'image datée) ; près du bord d'un conteneur qui défile, la liste défile
  (`ui.drag.edge_px`, `ui.drag.edge_speed`) ;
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
question 7 (P3b ou P8) ; d'ici là, bloqué et visible.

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
  table des raccourcis) et la **grisure avec sa raison** (lue de la disponibilité de la commande,
  `commandes.md` §3.10) viennent du registre ; les menus contextuels et les listes dessinés dans la
  fenêtre, et le menu de l'application donné au système (§3.15.6), lisent le même modèle : une seule
  définition (charte EX-31).
- **Les notifications** s'empilent (une pile par racine, `ui.toast.max`), chacune avec sa durée
  (`ui.toast.duration_ms`, demande datée) et son statut (jetons de statut, l'encre seule).

#### 3.15.6 Le menu de l'application est le menu du système

**La règle** (consigne du mainteneur, dite deux fois le 2026-11-30 : « attention on a un menu de
l'OS », « attention au header de l'app le menu doit être native » ; lecture de l'agent qui conduit,
consignée en décision, qui remplace la phrase de `P3b-premier-editeur.md` laissant les menus « dans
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
| Windows | la barre de menus native de la fenêtre (menus de Win32 posés sur la fenêtre) | crée les menus, les pose sur chaque fenêtre qui en a, met à jour coches et grisures, reçoit le choix d'une rangée par le crochet de messages de la boucle de winit (`with_msg_hook` sous Windows) sans sous-classer la fenêtre ; le raccourci s'écrit à droite du libellé ; aucune table d'accélérateurs du système (nos raccourcis passent par la porte) | `[à vérifier]` : la barre de menus de Win32 ne suit pas le thème sombre par une interface documentée (seulement des appels non documentés du thème) : elle peut rester claire sur un éditeur sombre ; les menus de Win32 n'ont pas de bulle pour une rangée grisée : sa raison se lit par `ui.menu.get` ; les touches d'accès (Alt + lettre soulignée) sont à décider par `editeur.md` |
| Linux | le menu global du bureau là où il existe (protocole de menus par D-Bus, exporté en Rust sûr par `zbus` : KDE Plasma et les bureaux qui le portent) | exporte le modèle et ses différences sur le bus, reçoit les choix | **GNOME n'a pas de menu global** : là, aucune barre native n'existe ; la capacité `[app_menu]` est **bloquée et visible** ; que faire alors est la **question 8** ; `[à vérifier]` : le protocole lu par chaque bureau, sous X11 et Wayland |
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
de titre et ses boutons sont ceux du système, la barre de menus native dessous. Ce que l'en-tête de
l'éditeur place à côté (projet, scène, lecture du moteur) est à `editeur.md` ; la façon d'étendre le
contenu sous la barre de titre est à `presentation.md` (même demande 23).

### 3.16 La frontière avec `editeur.md`, et ce que devient le code de l'aperçu

**Ce que ce design fixe, ce qu'il laisse.**

| Ce design (`interface-de-jeu.md`, `t3dd_ui*`) | `editeur.md` (`t3dd_editor`, et la crate des composants : question 1) |
|-----------------------------------------------|------------------------------------------------------------------------|
| le contrat d'un composant, le registre des rôles, le contrôle « une seule écriture » | chaque composant : bouton, champ de texte, champ numérique, vecteur, couleur, fichier, curseur, choix, menu dessiné, onglets, sections, ligne de propriété, ligne d'arbre, table, barre d'outils, état vide, notification, bulle, dialogue, fenêtre de réglages ; et les grands G1 à G7 |
| les cinq mécanismes des grands (§3.15) | l'usage qu'en fait chaque grand ; la coloration du code, l'évaluation des courbes, le modèle du graphe |
| le modèle d'écran, la mise en page, le texte, les entrées, le focus, les raccourcis (le mécanisme), le dessin, la couche gardée, les surcouches, l'accessibilité, les jetons (le mécanisme et les défauts de la charte) | les panneaux, la disposition ancrable et sa mémoire, les rails, les zones, les fenêtres détachées, les raccourcis par défaut, le contenu des menus de l'application (en données ; le pont natif est à `presentation.md`), les menus de l'éditeur, le jeu d'icônes, les thèmes à fort contraste (valeurs), les formulaires tirés des schémas (réflexion, réglages) |
| les commandes `ui.*` et les réglages `ui.*` | les commandes de l'éditeur (`editor.*`) et ses réglages |

**Ce que devient le code de l'aperçu** (arbre `.claude/worktrees/apercu-texte`, branche `apercu/texte`,
`examples/p2-apercu`, tête `7e7b5478`). « Gardé » : la logique passe telle quelle, sous nos types ;
« adapté » : la logique reste, son branchement change ; « réécrit » : la fonction reste, le code
change.

| Code de l'aperçu | Devient | Où | Pourquoi |
|------------------|---------|----|----------|
| la forme commune d'un composant (`widgets.rs` : état dans le composant, `event` → intention, `draw`) | **gardée**, c'est le contrat du §3.5 ; `draw(rect)` devient `paint(Painter)` et `measure` | `t3dd_ui::control` | la forme a été éprouvée par 39 composants et 134 essais |
| `Intent`, `Cursor`, `Mods`, `Key` | **gardés** (`Intent` gagne `Paste`, `DragStarted`, `Dropped`, les intentions propres) | `t3dd_ui::control`, `t3dd_ui::input` | mêmes notions |
| `Event` (pixels, clavier, texte, `Tick`) | **adapté** : `UiEvent` lu de l'anneau de l'interface, positions en points de la racine, joueur, appareil, heure ; `Tick` remplacé par les minuteries datées | `t3dd_ui::input` | l'heure vient des enregistrements ; aucune image pour le temps qui passe |
| `Rect` | **adapté** : le rectangle de `t3dd_math` (s'il manque, demandé à `core.md`, §13.5) | — | les maths viennent de `t3dd_math` (DEC-072) |
| `Look` (une structure de 80 valeurs passée à chaque dessin) | **réécrit** : les jetons du §3.9 (réglages), résolus en palette et en gabarits ; **ses valeurs restent les défauts** | `t3dd_ui::theme`, réglages `ui.theme.*`, `ui.metric.*` | rien en dur ; un thème change sans repeindre |
| `theme.rs`, et les constantes « Default (setting) » des composants | **réécrit en réglages**, valeurs gardées | idem | DEC-236 |
| `Small` (texte sur la pile pour un nombre) | **gardé** | `t3dd_ui_text` | aucune allocation pour un nombre affiché |
| comportements des petits et moyens composants : `button`, `chip`, `tick`, `choice`, `palette`, `crumbs`, `progress`, `empty`, `section`, `property`, `setting`, `select`, `menu_button`, `combo`, `asset`, `color`, `number`, `vector`, `slider`, `tabs`, `sash`, `toolbar`, `tile`, `tree` (la rangée), `field` | **gardés** pour leur `event` et leur état ; **dessin réécrit** en appels au `Painter` (boîtes, texte, icônes, traits) ; **placement réécrit** : le rectangle donné à la main devient des `LayoutRules` et une `measure` | crate des composants (question 1), par `editeur.md` | la logique est juste et essayée ; le dessin par pixels et la place à la main ne le sont plus |
| `menu.rs` (la liste flottante) | **adapté** : ses rangées, ses colonnes de coche et d'icône, son clavier gardés ; son ouverture et son placement passent par la pile de surcouches et `place_floating` | `t3dd_ui::overlay` + composant menu | une pile et un placement communs à toute surcouche |
| `tooltip.rs`, `toast.rs`, `dialog.rs`, `window.rs` (fenêtre flottante) | **adaptés** : surcouches, demandes datées pour les délais, voile et piège de focus de la pile | idem | même raison |
| `scroll.rs` (`Rows` : lignes d'une hauteur, en vue) et le calcul « lignes en vue » de `table.rs` et `tree.rs` | **réécrit** en rangées virtuelles (§3.15.1 : hauteurs variables, recyclage, sélection par clés, couche à tuiles) ; **la barre de défilement gardée** comme composant | `t3dd_ui::rows` | des hauteurs fixes et un tracé de toutes les lignes en vue à chaque image ne tiennent pas cent mille lignes au repos |
| `edit.rs` (une ligne éditée dans une mémoire réservée) | **réécrit** sur le brouillon de Parley (§3.15.3 : saisie composée, droite à gauche, plusieurs lignes) ; **ses essais gardés** comme essais d'acceptation | `t3dd_ui::edit` | la saisie composée et l'ordre visuel manquent |
| `paint.rs` (formes par distance signée, ombres, sur le processeur) | **gardé comme dessinateur de référence** (§3.10) ; ses formules **réécrites** en shader | `t3dd_ui::paint::reference` ; shaders de `t3dd_ui_draw` | un seul jeu de formules, deux exécutants |
| `icons.rs` (icônes en formes tracées par distance) | **données gardées** (les dessins des icônes deviennent un jeu d'icônes en contours) ; leur tracé passe par les deux chemins des glyphes | jeu d'icônes : `editeur.md` | « icônes comme glyphes » (T-UI-5) |
| `text.rs`, `text/layouts.rs` (Parley, styles de la charte, cache des lignes par contenu, comparaison entière sans allocation) | **adaptés** : la même pile et le même cache, derrière `TextService`, formage sur tâches de fond, clé de forme complète (§3.8) | `t3dd_ui_text` | c'est déjà la pile décidée (DEC-192, DEC-262) |
| `text/glyphs.rs` (tracé calé sur la grille au quart de pixel ; cache vidé d'un coup quand il est plein) | **adapté** : le tracé est gardé, sur tâche de fond, vers les pages de l'atlas ; le **vidage d'un coup est remplacé** par le rendu d'une page à la fois | `t3dd_ui_text`, `t3dd_ui_draw` | le vidage global est `GUI-F9` |
| `text/direct.rs` (ligne directe des lectures qui changent : chiffres tabulaires sans nouvelle mise en lignes) | **adapté** à l'intérieur du service de texte (un raccourci du cache pour les textes faits de caractères simples), invisible des composants | `t3dd_ui_text` | pas de second chemin de texte (contre `GUI-F14`) |
| `canvas.rs`, `presenter.rs`, `snapshot.rs` (image composée sur le processeur, recopiée chaque image) | **réécrits** : dessin par la carte, tuiles, composition ; la capture devient `ui.capture` | `t3dd_ui_draw` | c'est la cause des 13,0 ms par image |
| `font.rs` (police de points) | **retiré** | — | la pile de texte la remplace |
| `editor.rs`, `panel.rs`, `browser.rs`, `status.rs`, `toolbar.rs` (haut de fenêtre), `app.rs`, `press.rs`, `input.rs` | **hors de ce design** : panneaux et disposition à `editeur.md`, boucle et fenêtre à `presentation.md` | — | — |
| `command.rs`, `history.rs` | **remplacés** par le registre de commandes et les transactions | `commandes.md`, `editeur.md` | une seule table d'actions |
| `space.rs`, `swarm.rs` | **remplacés** par le moteur de rendu (P3) et la scène | `renderer.md` | — |
| `selftest.rs` (l'aperçu se pilote lui-même) | **adapté** : essais sans fenêtre par `ui.input.simulate` et `ui.capture` | essais de `t3dd_ui` et de `examples/p3b-editeur` | même idée, par les commandes |
| essais : `chart_tests.rs` (valeurs de la charte), `tests.rs`, `composed_tests.rs` (comportements), essais de dessin au pixel | **gardés** pour les valeurs (essais des jetons) et les comportements (rejoués sur `UiEvent`) ; **réécrits** pour le dessin (essais d'or par le dessinateur de référence) | idem | — |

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
pointeur ; ce qu'il dessine est un style d'état (§3.9). Le choix du dessin est la question 5.

**Réglages d'utilisateur lus de la plateforme** : la famille `ui_access.*` de `reglages.md` (taille de
texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) prend ses défauts des faits
`platform.a11y.*` que `presentation.md` publie (§3.18) ; ce design les **lit** et les applique
(échelle de texte de la racine, thème à fort contraste, durées à zéro). Minimums XAG et Game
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

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| `[draw]` instances, liaison unique, tuiles, composition | D3D12, modèle de shader 6.6 (`gpu.md` plancher) | Vulkan 1.3 | Metal 4, chemin Metal 3 écrit | interface du kit (`gpu.md` §3.23) | WebGPU au chemin 2 de l'export (P8b) | dessinateur de référence sur le processeur (essais, sans carte) | Metal : à mesurer ici ; D3D12, Vulkan : conçus sans être mesurés (vérifiés en CI par pilotes logiciels, DEC-148) |
| `[curves]` glyphes en courbes exactes | shader de fragments, aucune extension | idem | idem | idem | idem | atlas à la taille la plus proche (flou à l'échelle) | conçu ; Metal à mesurer (`prep-ui-texte`) |
| `[fonts]` polices du système | DirectWrite (Fontique) | fontconfig (Linux) ; dossier du système (Android, peu fiable : jeu livré) | CoreText (Fontique) | jeu livré seulement | — | jeu de polices livré | macOS : lu par l'aperçu ; ailleurs conçu sans être mesuré |
| `[ime]` texte et méthode de saisie | winit | winit sous X11 et Wayland ; Android : lot `ui-plateforme-saisie-mobile` (connexion de saisie de la vue, par `t3dd_android_bridge`) | winit sous macOS ; iOS : même lot (protocole de saisie de la vue d'UIKit, par `t3dd_apple_bridge`) | clavier du kit | P8b | touches seules, la capacité dite absente | macOS : à mesurer ; iOS et Android : écrits, bloqués jusqu'au lot |
| `[clipboard]` presse-papiers texte | `arboard` (Win32) | `arboard` (X11, Wayland) ; Android : même lot mobile | `arboard` (AppKit) ; iOS : même lot mobile | aucun : bloqué, visible | — | presse-papiers interne au processus | conçu sans être mesuré |
| `[a11y]` adaptateur d'assistance | AccessKit (UI Automation) | AccessKit (AT-SPI) ; Android : AccessKit Android | AccessKit macOS ; iOS : AccessKit iOS | lecteur intégré (T-UI-8, P6b) | — | aucun arbre, dit par `ui.status` | conçu ; macOS à mesurer (`prep-ui-a11y`) |
| `[a11y_facts]` réglages d'accessibilité du système | `presentation.md` | Linux, Android : lot `ui-plateforme-a11y-faits` (portail du bureau par D-Bus ; réglages d'Android par `t3dd_android_bridge`) | `presentation.md` | kit | — | défauts déclarés de `ui_access.*` | Linux, Android : écrits, bloqués jusqu'au lot |
| `[pen]` stylet (pression, inclinaison) | lot `ui-plateforme-stylet` (messages de pointeur, `t3dd_win32_bridge`) | evdev (Linux), genre d'outil (Android), même lot | tablette d'AppKit, crayon d'UIKit, même lot | — | — | un stylet est un pointeur sans pression | écrit, bloqué jusqu'au lot |
| `[os_drop]` fichiers déposés depuis le système | winit | winit sous X11 ; Wayland : `[à vérifier]` dans winit 0.30 | winit | — | — | aucun dépôt, dit | conçu sans être mesuré |
| `[os_drag_out]` glisser vers le système | à écrire (`t3dd_win32_bridge`) | à écrire | à écrire (`t3dd_apple_bridge`) | — | — | bloqué, visible | question 7 |
| `[cross_window_drag]` glisser entre fenêtres | positions d'écran | X11 : positions ; Wayland : aucune position globale | positions d'écran | — | — | bloqué, visible | conçu |
| `[cursor]` forme du curseur | `presentation.md` (`window.set`) | idem | idem ; iOS, Android : aucun curseur | — | — | — | — |
| `[app_menu]` menu de l'application, natif | barre de menus native de la fenêtre (menus de Win32) ; Xbox : aucun | Linux : menu global du bureau par D-Bus (KDE Plasma et ceux qui le portent) ; **GNOME : aucun** ; Android : aucun | barre de menus du système (macOS) ; iPadOS : menu du système `[à vérifier]`, P8 | aucun | sans fenêtre : par commandes | **jamais une barre dessinée** ; sans menu natif : bloqué et visible, question 8 | conçu ; macOS à vérifier à l'écran ici ; Windows, Linux conçus sans être mesurés |

### 3.20 Ce qui dépend de designs pas encore écrits

| Design manquant | Ce que ce design en attend | Sur quoi il s'appuie d'ici là | Lots qui l'attendent |
|-----------------|----------------------------|-------------------------------|----------------------|
| `shaders-et-pipelines.md` (P2) | compiler nos shaders (Slang) en paquets signés pour les trois API, au chargement (C-3) : la pipeline des instances (une, avec ses variantes par format de cible), celle des courbes, leur part de la passe finale | `gpu.md` (`create_pipeline` sur des artefacts scellés) ; le dessinateur de référence | `ui-dessin-carte` |
| `render-graph.md` (P2) | placer les barrières entre le tracé des tuiles et leur lecture à la composition | les accès déclarés dans l'en-tête de chaque bande (`gpu.md` §3.10) ; une passe de tracé et une lecture, dans cet ordre, sur la file principale | `ui-dessin-carte` |
| `renderer.md` (P3) | l'image d'une vue 3D, lisible sans copie par la composition, avec son point de la chronologie, à une résolution à elle (DEC-039) | une texture de `gpu.md` nommée par son indice de liaison ; un essai avec une image de vue de test | `ui-dessin-carte` (le genre `View`) |
| `image-finale.md` (P3c) | la passe finale qui compose la liste de composition au blanc de papier | le contrat de `presentation.md` §3.13 ; en P2-P3b la passe `compose` minimale de `presentation.md` (SDR) | `ui-dessin-carte` |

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
    pub fn open_root(&mut self, target: RootTarget, inputs: &RootInputs) -> Result<RootId, UiError>;   // off-image or at a service point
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
pub struct ControlRole(pub NameId);                           // "field.number": one kind per role, checked at registration
pub struct ControlSpec {                                      // written by #[derive(Control)]
    pub kind: NameId, pub role: ControlRole, pub shape: ControlShape,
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
    pub fn register(&mut self, spec: &'static ControlSpec) -> Result<(), UiError>;  // ui.control_role_taken, ui.control_shape_mismatch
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
    pub fn on(&mut self, element: ElementId, intent: IntentCode, command: CommandRef, args: &ArgsTemplate);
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

// t3dd_ui — input (the gate is installed into presentation's producers, see §13.5)
pub enum GateRoute { Ui, Game, Both, Drop }
pub trait UiInputGate: Send + Sync { fn route(&self, record: &InputRecord) -> GateRoute; } // lock-free read of the published hit snapshot; never allocates
pub struct UiEvent { pub at: Nanos, pub root: RootId, pub player: PlayerId, pub device: InputDeviceId, pub kind: UiEventKind }
pub struct ShortcutTable { /* chord -> command, per scope; conflicts refused at load */ }

// t3dd_ui — large-component mechanisms
pub trait RowSource: Send { fn count(&self) -> u64; fn key(&self, row: u64) -> RowKey; fn height(&self, row: u64) -> RowHeight;
                            fn fill(&self, row: u64, into: &mut RowBinder<'_>); }
pub struct FreeSurfaceView { pub offset: [f64; 2], pub zoom: [f32; 2] }
pub struct TextDraft { /* parley PlainEditor + reserved storage + local undo */ }
pub struct TextDocument { /* paragraphs, each its parley layout, virtualised like rows; external style runs */ }
pub struct DragSession { /* per pointer: payload, ghost, current target, allowed operations */ }
pub fn place_floating(anchor: RectF, size: Size, sides: &[Side], align: Align, room: RectF) -> Placement;
pub struct MenuModel { /* rows read by the drawn menu and by the system menu bar */ }

// t3dd_ui — drawing contract towards t3dd_ui_draw (trait object, registered at installation)
pub const UI_INSTANCE_BYTES: usize = 64;                       // Fixed (format): the instance record, read by the shaders
pub struct InstanceRecord([u8; UI_INSTANCE_BYTES]);
pub struct UiFrameWork<'a> { pub roots: &'a [RootWork<'a>] }    // changed instance ranges, damaged tiles, live ranges, palette, compose list
pub trait UiDrawer: Send { fn prepare(&mut self, work: &UiFrameWork<'_>) -> Result<UiComposeList, UiError>; }
pub struct UiComposeList { /* ordered: views, layers (tiles), live ranges, backdrops; read by the final pass */ }
pub struct ReferenceDrawer;                                    // CPU drawer of the same records: tests, headless captures
impl UiDrawer for ReferenceDrawer { /* ... */ }

// t3dd_ui_text
pub struct TextService { /* fonts, fallbacks, shape cache, shaping tasks, glyph raster tasks, messages */ }
pub struct ShapeKey { /* digest of bytes + resolved style + locale + width bucket */ }
impl TextService {
    pub fn shape_or_queue(&mut self, key: &ShapeKey, text: &str) -> ShapeState;   // Ready(ShapedRef) | Pending(provisional size)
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
| porte d'interface | le fil de chaque producteur d'entrées (fil principal de winit, entrées brutes, gestionnaires de GameController, manettes, injection) | à chaque enregistrement | lecture atomique de l'instantané de choix publié (double tampon, numéro de version) ; aucune allocation, aucun verrou ; écriture dans l'anneau de l'interface (un écrivain par producteur) ; demande d'image de la fenêtre |
| étape « interface » | les workers de l'image (`frame.md` §3.17 point 2), après la prise des emplacements publiés, avant la préparation du rendu ; dans le monde d'interface | à une image demandée, pour les racines qui ont du travail (§3.12) | sous-étapes en ordre : (1) événements → intentions → commandes ; (2) alimentations ; (3) ouvertures, fermetures, rangées recyclées ; (4) styles ; (5) texte (résultats des tâches, formage immédiat sous budget, tâches neuves) ; (6) mise en page, **un nœud par mur sali, en parallèle**, et par racine ; (7) grille de choix et instantané publié ; (8) peinture des éléments au dessin sale, **par plages, en parallèle** (chaque élément écrit sa plage) ; (9) régions abîmées, répartition par tuile ; (10) sens (si un client est branché) |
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
| grille de choix, instantané publié | deux tampons par fenêtre, réservés à la taille de la fenêtre | celle de la racine | une liste courte par cellule de `ui.hit.cell_px` |
| cache de formes | table bornée, clés comparées en entier | jusqu'à éviction (jamais une forme tenue) | `ui.text.cache_bytes` |
| atlas | pages de texture (8 bits ; une page RVBA pour la couleur) | page rendue entière quand elle est la moins servie | `ui.atlas.page_px`² × `ui.atlas.pages_max` |
| magasin de courbes | un tampon de la carte, contours en bandes | par glyphe, rendu avec sa page de courbes | `ui.curves.budget_bytes` |
| tuiles | pages de la carte (sRVBA 8 bits) ; tuiles pleines sans pixels | jusqu'à éviction (hors de vue, budget) | `ui.tiles.budget_bytes` ; une fenêtre pleine de 3 400 × 2 080 pixels ≈ 28 Mio |
| palette | un tampon de la carte, une entrée par jeton | celle du thème | quelques Kio |
| mémoire de travail d'une étape | arènes des workers (`core.md` §3.16), remises à zéro à la fin de l'étape | une étape | — |

**Allocations par image : zéro** après l'échauffement (C-2, EX-4) : tout est réservé à l'ouverture
d'une racine, d'un écran ou d'un champ, ou pris dans les arènes. Les exceptions sont des événements, pas
des images, et sont comptées : un champ qui dépasse sa réserve (`ui.edit_grow`), un cache ou une page
qui grandit jusqu'à son plafond (`ui.cache_grow`). Essai `ui_stage_allocates_nothing` (allocateur qui
compte, `t3dd_alloc`) sur une étape qui survole, frappe dans un champ réservé, défile une liste de
cent mille rangées et ouvre un menu déjà ouvert une fois. **Rien ne change → rien n'est touché** :
aucune page, aucune ligne, aucun tampon relu ni écrit.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Les éléments sont des entités de l'ECS, reliées par le lien ordonné et des poignées générationnelles ; l'état d'un composant est un composant de l'ECS ; aucun `Rc`, aucun `Arc`, aucun ramasse-miettes ; un écran est un document projeté, jamais un graphe d'objets dupliqué ; aucun second ou troisième arbre (contre `GUI-F11`) | essai `ui_types_hold_no_shared_pointer` (lecture des types d'état par la réflexion : aucun champ de pointeur partagé) ; relecture de conformité |
| D2 | oui | L'étape tourne sur les workers de l'image, hors de la simulation ; murs et racines en parallèle ; formage, glyphes, polices, presse-papiers en tâches de fond ; peinture par plages en parallèle | essai `ui_stage_parallel_walls` (deux murs salis tournent sur deux workers à 2 workers) ; profil de `bench/interface-charge` |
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
| D14 | oui | Six petites crates ; aucun générique public entre crates : tables de fonctions de composants, traits objets aux frontières froides (`UiDrawer`, `UiInputGate`, `RowSource`) | `dev.crate_graph.check` ; temps de build C-1 |
| D15 | oui | Porte au producteur : un clic de l'interface n'attend pas la frontière du pas ; l'interface réagit à l'image suivante ; curseur du système, jamais dessiné ; aucun lissage des entrées | `bench/latence` étendu à un clic sur un bouton (§12) ; C-7 |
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
| `T-UI-3` pile Parley, formage en tâche de fond, cache par contenu, jeu minimal de polices | MUST | oui | §3.8 ; polices livrées : question 6 | à mesurer (`prep-ui-ecritures`) |
| `T-UI-4` texte à deux chemins (atlas calé, courbes Slug), frontière par banc | MUST | oui | §3.8 | à mesurer (`prep-ui-texte`) |
| `T-UI-5` formes par instances, icônes comme glyphes, composition à la résolution de l'écran au blanc de papier, couche gardée tranchée par banc | MUST | oui, la couche gardée en **hypothèse** (tuiles + couche vivante), tranchée par le banc | §3.10, §3.11, §3.8 | à mesurer (`prep-ui-couche`) |
| `T-UI-6` Vello en module, jamais sur le chemin du jeu | SHOULD | plus tard (P8, `ui_vector`) | le dessinateur de référence sert les captures sans carte en P3b | conçu |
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
| `T-LAT-6`, `T-CPU-5` rien de bloquant, pas de verrou | MUST | oui | §5 | essais |

Aucune technique MUST du chantier n'est en écart : T-UI-5 prend une hypothèse pour sa couche gardée,
que le banc tranche (§13.2), et T-UI-11 n'a ici que sa part (le reste est à P6b, comme le brief le
dit).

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
| Aucun anneau de focus | **à décider** (question 5) : l'état « focus visible » existe ; le mainteneur choisit ce qu'il dessine | `focus_visible_only_after_keys` |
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
l'utilisateur). Aucune commande de ce domaine ne détruit une donnée de document : celles qui changent
un document le font par la commande que l'élément déclare (§3.5), qui porte sa propre classe.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `ui.status` | — | modules pris, chemins pris et bloqués (§3.19) avec leur raison, dessinateur (carte ou référence), client d'assistance branché | `observe` | non | — |
| `ui.stats` | `root?`, `window_images?` | passages de l'étape, aspects salis par sorte, éléments, primitives, plages envoyées, tuiles vivantes et retracées, éléments vivants, dessins, formes en attente, glyphes en courbes faute d'atlas, dépassements de budget, croissances comptées, temps processeur de l'étape et temps de carte | `observe` | non | — |
| `ui.root.list`, `ui.root.get` | `root?` | racines, leur cible, leurs entrées (taille, échelle, zone sûre, direction, langue, densité, thème) | `observe` | non | — |
| `ui.screen.list` | `root?` | écrans ouverts et leur document | `observe` | non | — |
| `ui.screen.open` | `root`, `screen` (document), `under?` | chemin de la racine de l'écran | `control` : un lot de création | non | `ui.screen.opened` |
| `ui.screen.close` | `path` | — | `control` : une destruction de l'arbre ; un brouillon en cours rend `Cancelled` | non (état d'interface seulement) | `ui.screen.closed` |
| `ui.tree.get` | `path` ou `root`, `depth?`, `fields?` (règles, rectangle, état, disponibilité, sens, alimentations, intentions) | l'arbre, en JSON | `observe` | non | — |
| `ui.element.get` | `path` | propriétés, rectangle placé, état du composant, disponibilité, sens, plage de peinture | `observe` | non | — |
| `ui.element.set` | `path`, `value`, `player?` | réponse de la commande déclarée | **comme l'utilisateur** : la valeur passe par l'intention de l'élément, donc par sa commande et l'annulation (l'action d'assistance « poser une valeur ») | selon la commande déclarée | ceux de la commande ; `ui.value.committed` |
| `ui.element.prop.set` | `path`, `prop` (visible, disponibilité et raison, jeton de style, clé de texte, règle de place), `value` | — | `control` : propriété d'interface, hors document | non | — |
| `ui.element.activate` | `path`, `player?` | réponse de la commande déclarée | comme un appui | selon la commande | `ui.element.activated` |
| `ui.element.focus` | `path`, `player` | — | `control` | non | `ui.focus.changed` |
| `ui.element.scroll` | `path` (le conteneur), `to` (clé de rangée, décalage, ou l'élément à amener en vue) | — | `control` | non | — |
| `ui.focus.get`, `ui.focus.next`, `ui.focus.prev`, `ui.focus.move` | `player`, `direction?` | l'élément focalisé | `observe` ; `control` pour les trois derniers (navigation, §3.7) | non | `ui.focus.changed` |
| `ui.input.simulate` | `root` ou `path`, une suite d'événements (pointeur, touche, texte, préédition, molette, toucher, geste) datés ou non, `player?` | ce que la porte a routé, élément par élément | `control` : **par la même porte** que l'entrée réelle (PIL-13) | non | ceux des composants touchés |
| `ui.drag.simulate` | `from` (chemin), `to` (chemin), `zone?` (avant, dans, après), `operation?` | la réponse de la commande du dépôt | `control` : une session complète, par la porte | selon la commande du dépôt | `ui.drop` |
| `ui.overlay.list`, `ui.overlay.close` | `root`, `which?` (une surcouche, la plus haute, toutes) | la pile | `observe` ; `control` | non | `ui.overlay.closed` |
| `ui.menu.get` | `model` (un modèle de menu) | les rangées résolues : libellé, raccourci, coche, grisure et raison | `observe` | non | — |
| `ui.menu.choose` | `model`, `row` (identifiant stable) | la réponse de la commande de la rangée | comme un choix dans le menu natif ou dessiné : la même commande ; refusé si la rangée est grisée, avec sa raison | selon la commande | ceux de la commande |
| `ui.shortcut.list` | `scope?` | liaisons effectives et leur origine | `observe` | non | — |
| `ui.shortcut.set`, `ui.shortcut.reset` | `scope`, `chord`, `command?` | conflits refusés en les nommant (`ui.shortcut_conflict`) | `persist` (portée `user`) ; essai à blanc | non | `setting.changed` |
| `ui.clipboard.get`, `ui.clipboard.set` | `text?` | le texte | `observe` (droit à part : refusé par défaut à un agent MCP, PIL-9, le presse-papiers contient des données de la personne) ; `control` | non | — |
| `ui.control.list` | — | genres inscrits, leur rôle et leur forme (feuille, composé) : la liste « une seule écriture » | `observe` | non | — |
| `ui.capture` | `root` ou `path`, `scale?`, `background?` | une image PNG (chemin d'un fichier ou octets), l'interface seule | `observe` ; par la carte, ou le dessinateur de référence sans carte | non | — |
| `ui.layer.get` | `root` | couches, tuiles (vivantes, pleines, vides), éléments vivants, dernières régions abîmées | `observe` | non | — |
| `ui.text.get` | — | polices chargées et replis par écriture, cache de formes (taille, éléments tenus), atlas (pages, pression), magasin de courbes | `observe` | non | — |
| `ui.cache.trim` | `which` (formes, atlas, tuiles, courbes) | ce qui a été rendu | `control` (pour les bancs et les essais ; jamais rien d'affiché n'est perdu : le prochain usage refait) | non | — |
| `ui.locale.check` | `locale`, `root?` | clés absentes, textes coupés, textes restés en dur, sous la pseudo-langue si demandé | `observe` | non | — |
| `ui.check.access` | `root`, `profile?` (famille d'appareil) | textes sous le minimum, contrastes insuffisants, focalisables sans nom, ordre de focus rompu | `observe` | non | — |
| `ui.a11y.tree.get` | `root` | l'arbre accessible tel qu'un client le recevrait (construit pour la réponse, rendu après) | `observe` | non | — |
| `ui.feed.list` | `path` | alimentations de l'élément, leur source, leur dernière valeur | `observe` | non | — |
| `ui.calibration.open` | `root`, `player?` | — | `control` : ouvre l'écran de calibration du blanc de papier, qui écrit `present.hdr.paper_white_nits` par `setting.user.set` | non | `ui.screen.opened` |
| `ui.remap.open` | `root`, `player` | — | `control` : ouvre le menu de remappage, bâti sur `input.command.list`, `input.row.*`, `input.shape.set`, `input.element.wait` (`presentation.md`) | non | `ui.screen.opened` |

Sujets d'événements (PIL-12), émis seulement quand la chose arrive : `ui.element.activated`,
`ui.value.committed`, `ui.focus.changed`, `ui.screen.opened`, `ui.screen.closed`, `ui.overlay.opened`,
`ui.overlay.closed`, `ui.drop`, `ui.paste_dropped` (collage arrivé après la perte du focus),
`ui.over_budget` (étape reportée, regroupé par `ui.report_interval_ms`), `ui.text_late`,
`ui.atlas_pressure`, `ui.edit_grow`, `ui.cache_grow`, `ui.a11y.client` (branché, débranché),
`ui.control_role_taken` (au démarrage), `ui.shortcut_conflict` (au chargement).

**Rien n'est accessible uniquement par l'interface graphique** : chaque bouton, menu et raccourci de
l'éditeur est une `CommandRef` (`editor_buttons_are_commands`, `parity_ui_bindings`) ; chaque intention
d'élément résout une commande (`ui_intents_resolve_commands`) ; chaque action d'assistance a sa
commande (`ui_assistive_actions_are_commands`). Ce qui ne peut pas être exposé : **rien** ; la lecture
du presse-papiers est exposée sous un droit à part.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Le type `couleur` est une couleur sRVBA écrite en
hexadécimal (demandé à `reglages.md` s'il manque, §13.5). « Charte » : la valeur de
`trillion3d-interface.md`, provenance Trillion3D (T3D-9), point de départ à juger par le mainteneur.
« À mesurer » : le banc nommé tranchera ; la valeur est l'hypothèse prise.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `ui.theme.active` | choix `dark`, `light`, `system`, `contrast_dark`, `contrast_light` | `dark` ; charte (thème de référence) ; `system` suit le fait d'apparence du système, demandé à `presentation.md` (§13.5) | — | — | utilisateur | immédiat (palette, tuiles) | — |
| `ui.theme.<thème>.color.<jeton>` (jetons : `chassis`, `panel`, `surface`, `elevated`, `border`, `viewport`, `viewport_line`, `monitor`, `mesh`, `scrim`, `scrim_deep`, `text`, `muted`, `accent_ink`, `accent`, `accent_content`, `accent_hover`, `accent_soft`, `accent_veil`, `danger`, `warning`, `success`, `info`, `create`, `create_hover`, `create_content`, `domain.<sorte>` pour les quinze sortes, `axis.x`, `axis.y`, `axis.z`, `selection_outline`, `drop_accept`, `drop_refuse`) | couleur | charte §2.1 à §2.5, une valeur par thème ; thèmes à fort contraste : à `editeur.md` | toute couleur ; les paires déclarées doivent tenir leur contraste (refus nommé sinon) | sRVBA | projet | immédiat (palette) | — |
| `ui.accent.custom` | couleur ou vide | vide : l'accent du thème | contraste du blanc dessus ≥ 4,5:1 après dérivation, sinon refus | sRVBA | utilisateur | immédiat | — |
| `ui.density.active` | choix `comfortable`, `compact` | `comfortable` ; charte §2.7 | — | — | utilisateur | étalé (mise en page des racines) | — |
| `ui.metric.<densité>.<gabarit>` (`control`, `tick`, `control_inline`, `gutter`, `indent`, `header`, `tab`, `title_bar`, `rail`, `rail_button`, `rail_inset`, `row_stacked`, `row_filled`, `row_media`, `row_pad`, `slider_rail`, `slider_thumb`, `track_header`, `label_share_permille`, `label_max`) | entier | charte §2.7 (confort 28, 16, 20, 6, 12, 40, 40, 40, 48, 36, 14, 36, 44, 48, 4, 4, 14, 140, 300 ‰, 200 ; compact 24, 14, 18, 4, 8, 28, 32, 40, 42, 32, 14, 32, 38, 42, 4, 3, 12, 120, 300 ‰, 180) | 0 à 1 024 | points (‰ pour la part) | projet | étalé | — |
| `ui.radius.small`, `ui.radius.middle`, `ui.radius.large` | entier | 4, 6, 10 ; charte §2.8 | 0 à 64 | points | projet | immédiat (dessin) | — |
| `ui.border.width` | entier | 1 ; charte §2.8 | 0 à 8 | points | projet | immédiat | — |
| `ui.shadow.furniture`, `ui.shadow.floating` | (décalage, flou, opacité) | (1, 2, 25 %), (8, 24, 55 %) ; charte §2.8 | décalage 0 à 64, flou 0 à 128, opacité 0 à 100 % | points, % | projet | immédiat | — |
| `ui.type.<style>.size`, `.weight`, `.family`, `.case`, `.tracking_permille`, `.tabular` (styles `micro`, `mini`, `tiny`, `xs`, `body`, `sm`, `base`, `lg`, `section`, `group`, `block`, `value`, `readout`) | entier, entier, choix, choix, entier, booléen | charte §2.6 (9, 10, 11, 12, 13, 14, 16, 18 ; graisses 400, 500, 600 ; capitales des titres de section ; chiffres tabulaires des lectures) | taille 6 à 96 ; graisse 100 à 900 ; interlettrage −200 à 500 ‰ | points, ‰ d'em | projet | étalé (texte) | — |
| `ui.text.line_height_permille` | entier | 1 250 ; indice de l'interface de jeu de Trillion3D (origine non établie) ; à mesurer | 800 à 3 000 | ‰ de la taille | projet | étalé | — |
| `ui.motion.duration_ms` | entier | 120 ; charte §2.8 | 0 à 2 000 | ms | projet | immédiat | — |
| `ui.blend_space` | choix `srgb`, `linear` | `srgb` : le rendu à l'œil de l'éditeur web, que le mainteneur compare (DEC-081) ; question 4 | — | — | projet | immédiat (tuiles retracées) | — |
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
| `ui.clipboard.max_bytes` | entier | 1 Mio ; raison : un collage plus grand est refusé et dit, jamais coupé en silence | 1 Kio à 256 Mio | octets | projet | immédiat | — |
| `ui.locale` | identifiant de langue | règle : la langue du système, sinon `fr` (référence de la charte) | les langues livrées | — | utilisateur | étalé | — |
| `ui.locale.pseudo`, `ui.locale.pseudo_growth_permille` | booléen ; entier | `false` ; 400 (étude §2.9 : 30 à 50 %) | — ; 0 à 2 000 | — ; ‰ | session | étalé | — |
| `ui.instances.initial` | entier | 16 384 ; raison : un écran d'éditeur courant sans croissance | 256 à 16 777 216 | primitives par racine | moteur | à l'ouverture d'une racine | — |
| `ui.report_interval_ms` | entier | 1 000 ; même règle que `present.report_interval_ms` | 100 à 60 000 | ms | moteur | immédiat | — |
| `ui_access.min_text_px.<famille>` (`console`, `desktop`, `mobile`, `xr`) | entier | 26, 18, 18, 18 ; XAG 101 (à 1080p ; mobile à 100 ppp, proportionnel) | 6 à 200 | pixels de référence | projet | immédiat | — |
| `ui_access.min_contrast_permille`, `ui_access.min_contrast_large_permille`, `ui_access.min_contrast_high_permille` | entier | 4 500, 3 000, 7 000 ; XAG 102 | 1 000 à 21 000 | ‰ de rapport | projet | immédiat | — |
| `ui_debug.show.damage`, `.tiles`, `.live`, `.walls`, `.hit` | booléen | `false` | — | — | session | immédiat | — |

`frame.ui.budget_permille` (budget de l'étape) appartient à `frame.md` ; la famille `ui_access.*`
(taille de texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) appartient à
`reglages.md` §3.18 : ce design la lit et y ajoute les minimums ci-dessus, dans le domaine du module
`ui_access`.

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
| presse-papiers texte de bureau (P3b) ; images (question 7) ; mobiles (P3b, lot mobile) | **arboard 3.7.0** : bureau offert ; mobiles absents | appels natifs à nous dans les crates-frontière de `presentation.md` | les mobiles passent par le lot `ui-plateforme-saisie-mobile` dans tous les cas |
| messages, pluriels, genres (P3b, P4) | **fluent-bundle** 0.16 `[à vérifier : dernière version]` et ICU4X pour les pluriels | un format de messages à nous | B : réécrire pluriels et sélecteurs ; MessageFormat 2 remplacera A derrière nos types |
| glyphes en courbes exactes (P3b) | **nos shaders**, d'après l'algorithme publié (DEC-191) | `wgpu-font-renderer` 0.1.0 (« instable », lié à wgpu : étude §2.4) | A : à écrire, c'est la décision |
| dessin vectoriel général (P8) | `vello_hybrid`, `vello_cpu` (module `ui_vector`) | — | plus tard |
| menu natif de l'application (P3b), **dépendance de `presentation.md`, pas de ce design** | `muda` (MIT OR Apache-2.0) : Windows et macOS offerts ; Linux par GTK, inutilisable avec winit `[à vérifier : version, `unsafe` à la pose sur une fenêtre Windows]` | appels natifs dans `t3dd_win32_bridge` et `t3dd_apple_bridge` ; menu global de Linux par D-Bus en Rust sûr (`zbus`) | Linux reste à nous dans les deux cas ; le choix et son dossier DEC-083 sont au lot du pont (§3.15.6, demande 23) |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). **Rien n'est
téléchargé par ce design** ; la colonne « Verdict » dit ce que le mainteneur doit accorder.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `taffy` | 0.16.1 (2026-11-30) | `default-features = false` ; `std`, `flexbox`, `grid`, `block_layout`, `content_size` ; **jamais** `parse` ni `parse_faster` (elles tirent `cssparser`, MPL-2.0, refusée) ; **pas** `taffy_tree` (pas d'arbre tenu par Taffy, donc ni `slotmap` ni `rustc-hash`) | MIT | `smallvec` (MIT OR Apache-2.0, déjà dans `Cargo.lock` en 1.16.5) par `grid` ; aucune autre dépendance normale avec ces options (docs.rs, page des options, lue le 2026-11-30) | admise ; **pas dans `Cargo.lock` : téléchargement à accorder** |
| `parley` | 0.13.0 (2026-11-12) | celles de l'aperçu (système de polices par Fontique) | Apache-2.0 OR MIT | `fontique` 0.13.0, `harfrust` 0.15.0, `skrifa` 0.49.0, `read-fonts` 0.46.0, `font-types` 0.12.7, `icu_*` 2.3 et 2.4 (Unicode-3.0), `linebender_resource_handle`, `hashbrown`, `smallvec`, `unicode-segmentation` : relevés dans le verrou de l'aperçu et comparés à la liste de `deny.toml` sous DEC-262 | admise ; **déjà sur la machine** (accord DEC-262, donné pour l'aperçu seulement) : son entrée dans les crates du moteur se valide avec ce design |
| `accesskit` | 0.25.2 (2026-10-25) | par défaut | MIT OR Apache-2.0 | chaîne non résolue ici `[à vérifier par cargo deny au départ du lot]` | **téléchargement à accorder** |
| `accesskit_winit` | 0.34.2 (2026-10-25) | `rwh_06` ; adaptateurs : `accesskit_windows` 0.35.2, `accesskit_macos` 0.27.2, `accesskit_unix` 0.24.1, `accesskit_android` 0.9.1, `accesskit_ios` 0.2.2 ; demande `winit` ^0.30.5, compatible avec 0.30.13 de `presentation.md` | Apache-2.0 | `windows` (MIT OR Apache-2.0, déjà demandé par `presentation.md`), `objc2*` (MIT), `zbus` et sa pile asynchrone sous Linux `[à vérifier : toute la chaîne]` | **téléchargement à accorder** ; la chaîne de Linux à contrôler avant |
| `arboard` | 3.7.0 (2026-10-15) | `default-features = false` (sans `image-data`, qui tire `image`) ; `wayland-data-control` sous Linux `[à vérifier : licence de wl-clipboard-rs]` | MIT OR Apache-2.0 | `clipboard-win` (BSL-1.0, admise), `objc2*` (MIT), `x11rb` `[à vérifier]` | **téléchargement à accorder** |
| `fluent-bundle` (avec `fluent-syntax`, `unic-langid`, `intl-memoizer`) | 0.16 `[à vérifier]` | par défaut | Apache-2.0 OR MIT | `self_cell` (Apache-2.0 OR GPL-2.0 : la branche permissive passe, étude §2.3) `[à vérifier : reste de la chaîne]` | **téléchargement à accorder** (T-UI-10, SHOULD : peut attendre P4) |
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
| Des contrôles natifs du système (boutons, champs du système) | accessibilité et saisie gratuites | aucun style commun, rien de pilotable, coût d'une vue native par contrôle, aucune console ; DEC-081 veut le style de l'éditeur web |
| Vello comme moteur de dessin de toute l'interface | un seul moteur de chemins | bêta, compute exigé par la variante principale ; jamais sur le chemin du jeu (DEC-192) |
| Un composant qui dessine pour un panneau, faute du composant voulu | rapide sur le moment | c'est le doublon que DEC-265 interdit ; le composant se demande |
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
| C-11 contribution | netteté du texte contre un rendu de référence ; capture HDR au blanc de papier | `prep-ui-texte` ; capture de `examples/p3b-editeur` en HDR | erreur moyenne sous celle du chemin le plus net d'Unreal mesuré dans la même fiche (proposé) |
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
| **Les bancs `prep-ui-*` ne sont pas faits avant la porte**, contrairement à l'étude (§7) et au brief de P3b (consigne du mainteneur pour ce design ; DEC-223 l'a fait pour P1) | six choix reposent sur une hypothèse (§13.2) | la question 2 ; les bancs avec les premiers lots ; un amendement après chaque mesure |
| **Deux fils créés par des bibliothèques sous Linux** (`arboard` sous X11, `accesskit_unix`) `[à vérifier]` | deux fils hors de l'ordonnanceur, nés hors de l'image, jamais sur son chemin | la validation de ce design les liste ; plus tard, un client du bus d'accessibilité sur notre ordonnanceur |
| **Le glisser vers le système, les images au presse-papiers, les menus hors de la fenêtre** ne sont pas en P3b | bloqués et visibles (DEC-142) | question 7 ; P8 |
| **Le glisser entre fenêtres sous Wayland** | bloqué et visible (aucune position globale) | une version de Wayland ou de winit qui le permette |
| **Pas de menu d'application sur un bureau Linux sans menu global** (GNOME) | les menus restent jouables par raccourcis, menus contextuels et commandes, mais aucune barre ne les montre | question 8 |
| **La phrase de `P3b-premier-editeur.md` sur les menus « dans la ligne haute » sous Windows et Linux** est remplacée par la consigne du menu natif | le brief est à corriger par l'agent qui conduit | la décision qu'il a consignée |
| **Le lot GPU attend deux designs non écrits** (`shaders-et-pipelines.md`, `render-graph.md`) et la vue attend `renderer.md` | le dessin par la carte arrive après eux | question 3 (le dessinateur de référence d'ici là) |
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
| La porte au producteur n'est pas acceptée par `presentation.md` | repli écrit : l'interface lit ce que la frontière lui remet (un pas de retard au plus, dit dans `ui.status`), et un hôte sans piste fait tourner l'échantillonnage à l'image |
| L'éditeur de texte de Parley (avant sa version 1) change d'une version à l'autre | tout passe par `TextDraft` ; les essais d'acceptation tirés de l'aperçu gardent le comportement |
| La chaîne de dépendances d'`accesskit_unix` et d'`arboard` sous Linux porte une licence refusée | `cargo deny` au départ du lot ; à défaut, Linux sans adaptateur (bloqué, visible) le temps d'écrire le client du bus |
| Les designs de shaders, de graphe de rendu, de rendu et d'image finale arrivent tard | le dessinateur de référence (question 3) ; le contrat de composition est écrit ici et demandé dès maintenant (§13.5) |
| Le mélange en sRVB et le mélange linéaire ne donnent pas le même texte que l'éditeur web | question 4 ; capture côte à côte avec l'éditeur web |
| La barre de menus de Win32 reste claire sur un éditeur sombre (le thème sombre des menus n'a pas d'interface documentée) ; une rangée grisée n'y a pas de bulle | à vérifier au lot du pont ; la raison d'une grisure se lit toujours par `ui.menu.get` ; si le mainteneur refuse une barre claire, la question lui revient |
| AppKit sert l'équivalent clavier d'une rangée avant que winit voie la touche : un raccourci partirait deux fois | la table des raccourcis marque « servi par le système » les accords du menu de l'application sous macOS (§3.15.6) ; essai `app_menu_chord_fires_once` au lot du pont |
| Un composant de l'aperçu cache une hypothèse de dessin par pixels (un pixel de bordure compté à la main) | essais d'or par le dessinateur de référence, et comparaison au pixel avec les captures de l'aperçu pendant le passage |

### 13.4 Questions pour le mainteneur

Chaque question : ma recommandation en premier, le coût de chaque option en une ligne. Rien de ce
design ne les tranche à votre place.

**Question 1. Où vivent les composants (boutons, champs, listes, menus, et les grands : courbes,
ligne de temps, graphe) ?**
1. **(recommandé)** Une crate à eux, `t3dd_ui_kit`, que l'éditeur et les jeux emploient ; ce qui ne sert
   qu'à l'éditeur reste dans `t3dd_editor`. Coût : une crate de plus ; un jeu a les mêmes boutons que
   l'éditeur, sans rien de l'éditeur.
2. Dans `t3dd_ui` même. Coût : une crate plus grosse et plus lente à recompiler ; tout jeu embarque tous
   les composants.
3. Dans `t3dd_editor` seulement. Coût : un jeu réécrit ses boutons et ses champs, le doublon que
   DEC-265 interdit.

**Question 2. Valider ce design sans attendre ses bancs ?**
1. **(recommandé)** Oui, comme pour P1 (DEC-223) : chaque choix qui dépend d'un banc garde son
   hypothèse (§13.2) et se corrige par amendement ; les bancs passent avec les premiers lots. Coût : un
   choix peut changer après le code ; chaque changement reste dans une seule crate.
2. Lancer les huit bancs avant la porte. Coût : plusieurs jours sans code d'interface, et du code
   d'essai écrit puis jeté.
3. Lancer seulement les deux plus lourds (`prep-ui-texte`, `prep-ui-couche`) avant la porte. Coût :
   un à deux jours.

**Question 3. Tant que nos shaders ne se compilent pas (leur design n'est pas écrit), que montre
l'éditeur ?**
1. **(recommandé)** Le dessin de référence sur le processeur : le même code que les essais, qui ne
   retrace que les tuiles changées ; la carte prend la suite dès que les shaders existent. Coût : plus
   lent pendant cette période, rien au repos ; aucun code jeté.
2. Attendre le dessin par la carte. Coût : l'éditeur visible plus tard.
3. Garder l'aperçu jusque-là. Coût : deux interfaces en même temps ; l'aperçu n'est pas relu
   (DEC-259).

**Question 4. Comment les couleurs se mélangent-elles au bord des formes et du texte ?**
1. **(recommandé)** Comme l'éditeur web (dans l'espace sRVB) par défaut, la lumière linéaire en
   réglage. Coût : ombres et bords doux un peu plus sombres qu'en lumière linéaire ; même rendu à l'œil
   que ce que vous comparez.
2. En lumière linéaire (le conseil de l'étude). Coût : texte un peu plus fin et ombres plus claires que
   dans l'éditeur web.

**Question 5. Montrer où est le focus au clavier et à la manette (la charte n'a aucun anneau) ?**
1. **(recommandé)** Rien à la souris ; un repère à l'accent dès que le clavier ou la manette déplace le
   focus, comme la charte le fait déjà pour les menus, retiré au premier clic. Coût : un style d'état de
   plus par composant ; tient la règle d'accessibilité de navigation (XAG 112).
2. Aucun repère, la charte telle quelle. Coût : à la manette on ne voit pas où l'on est ; un jeu n'est
   pas jouable ainsi.
3. Un anneau toujours visible. Coût : contraire à la charte.

**Question 6. Quelles polices un jeu livre-t-il ?**
1. **(recommandé)** L'éditeur prend celles du système, comme l'éditeur web ; un jeu livre un petit jeu
   de polices ouvertes (famille Noto, licence SIL OFL 1.1, que vous devez accepter : ce n'est pas une
   licence de crate) pour les écritures que le système ne garantit pas. Coût : quelques mégaoctets par
   jeu, selon les écritures prises.
2. Toujours celles du système. Coût : chinois, japonais ou emoji peuvent manquer sur console et
   Android.
3. Toujours livrer, l'éditeur compris. Coût : l'éditeur ne ressemble plus tout à fait à l'éditeur web.

**Question 7. Glisser un asset vers le bureau, copier-coller des images : quand ?**
1. **(recommandé)** En P8, avec l'éditeur complet ; chemins écrits et bloqués visibles d'ici là. Coût :
   en P3b on dépose bien des fichiers depuis le bureau, mais on n'en glisse pas vers lui.
2. Dès P3b. Coût : trois chemins natifs de plus (Windows, macOS, Linux), chacun avec son dossier
   `unsafe`, avant le premier éditeur.

**Question 8. Sous Linux, sur un bureau qui n'a pas de menu global (GNOME), où vont les menus de
l'application, puisqu'ils ne se dessinent jamais dans l'en-tête ?**
1. **(recommandé)** Nulle part de plus : la barre est dite absente (bloquée et visible), et tout reste
   jouable par les raccourcis, les menus contextuels et la recherche de commandes. Coût : sous GNOME,
   aucune barre de menus visible.
2. Ouvrir la fenêtre de l'éditeur dans une fenêtre GTK pour avoir sa barre native. Coût : une seconde
   couche de fenêtres à côté de winit, et GTK (bibliothèque du système sous LGPL, comme `libudev`
   admis par DEC-251).
3. Permettre, sur ces seuls bureaux, un menu dessiné par nous. Coût : contraire à votre consigne ;
   seulement si vous le voulez.

### 13.5 Ce que ce design demande aux autres designs

Texte à reprendre tel quel dans l'amendement de chaque design ; aucun de ces designs n'est modifié par
ce brouillon.

**`presentation.md`** (`VALIDÉ`) :

1. « **La porte d'interface, au producteur.** Quand le module `ui` est installé, il remet au module
   `input` un trait objet `UiInputGate` (`fn route(&self, record: &InputRecord) -> GateRoute`, `Send + Sync`,
   sans allocation ni attente). Chaque producteur (fil principal de winit, `t3dd-input-raw`,
   gestionnaires de GameController, fil des manettes, injection) l'appelle pour chaque enregistrement,
   avant de l'écrire, et l'écrit dans l'anneau du jeu (`Game`), dans l'**anneau de l'interface** de ce
   producteur (`Ui`), dans les deux (`Both`), ou nulle part (`Drop`, un mouvement sur le même élément
   que l'interface n'a pas à voir). L'anneau de l'interface d'un producteur a ce producteur pour seul
   écrivain et l'étape d'interface pour seul lecteur ; sa taille est `input.ui_ring_records`. Sans module
   `ui`, aucun appel (un test de pointeur nul) et aucun anneau. Les sommes et les boutons tenus de
   `InputStateBoard` sont écrits comme aujourd'hui, quel que soit le routage. Un enregistrement routé
   `Ui` demande une image de la sortie de sa fenêtre (`ImageRequestHandle::request`). »
2. « **Le texte en composition.** Un enregistrement de genre « texte » dit s'il est **validé** ou en
   **préédition** ; une préédition porte la plage de son curseur (deux entiers, en octets du texte) ;
   une préédition vide dit la fin de la composition. »
3. « **La zone du curseur de saisie.** `window.set` prend `ime: on | off` et `ime_area` (un rectangle en
   points de la fenêtre) ; l'interface les envoie par la file des demandes du fil principal, sans
   attendre ; le fil principal les applique (`set_ime_allowed`, `set_ime_cursor_area` de winit). »
4. « **Les fichiers déposés depuis le système** : les événements de winit (fichier survolé, déposé,
   survol abandonné) s'écrivent comme enregistrements, le chemin dans l'anneau de texte ; là où winit
   ne les donne pas, la capacité `[os_drop]` est dite absente. »
5. « **L'adaptateur d'accessibilité** : à la création d'une fenêtre, avant qu'elle soit visible, le module
   `window` appelle, si le module `ui_access` est installé, un crochet qui crée l'adaptateur
   d'AccessKit sur le fil principal (`accesskit_winit`) ; chaque événement de fenêtre de winit lui est
   passé (`process_event`) sur le fil principal ; ses demandes (arbre initial, actions) sont écrites
   dans l'anneau de l'interface, jamais traitées sur le fil principal. »
6. « **Le fait d'apparence du système** : `platform.appearance.dark` (le système est en thème sombre),
   relu sur l'avis du système comme les faits `platform.a11y.*`, absent avec sa raison là où il ne se
   lit pas. »
7. « **La position des fenêtres sur l'écran**, publiée par fenêtre (deux mots atomiques, mis à jour au
   déplacement), pour le glisser entre fenêtres ; absente sous Wayland. »
8. « **Le contrat de la passe finale lit une liste de composition** (`UiComposeList` de `t3dd_ui`) au
   lieu d'une seule image d'interface : dans l'ordre, des images de vues (rectangle, découpe, numéro de
   vue), des couches de tuiles (décalage, découpe, opacité), des plages d'instances de la couche vivante,
   des flous de fond ; tout en sRVB converti en lumière linéaire et posé au blanc de papier ; le mélange
   suit `ui.blend_space`. » (Le même texte va à `image-finale.md`.)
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
s'ils n'y sont pas ; la liste des fils de bibliothèques du §10. »

**`commandes.md`** : 19. « La classe d'effet « geste » (début, mises à jour, fin fusionnées en un pas),
si elle n'y est pas encore ; un **droit à part** pour une lecture qui livre des données de la personne
(le presse-papiers), refusé par défaut à un agent MCP. »

**`scene.md`** : 20. « Un élément d'un document `ui_screen` porte le genre de son composant (`NameId`),
ses règles de place, ses jetons, ses alimentations et ses intentions vers des `CommandRef` ; la
compilation d'un écran (`compile_screen`) se garde par l'empreinte du document ; une édition du document
émet l'événement que la recharge à chaud écoute. »

**`ecs.md`** : 21. « `changed_rows` sur la copie **publiée** d'un monde, lue par un monde d'un autre
hôte de systèmes (le monde d'interface), sans verrou. »

**`presentation.md`**, encore : 23. « **Le pont du menu de l'application** (module `window`) : il reçoit
de l'interface un `MenuModel` de portée « application » et ses différences (rangées changées
seulement, par une file sans attente vers le fil principal) ; il les donne au menu natif du système :
barre de menus du système sous macOS (menu de l'application, Fenêtre et Aide aux places attendues,
équivalents clavier sur les rangées) ; barre de menus native de chaque fenêtre qui en a sous Windows
(choix reçu par le crochet de messages de la boucle de winit, aucune table d'accélérateurs) ; menu
global du bureau par D-Bus sous Linux là où le bureau le porte, capacité `[app_menu]` bloquée et dite
ailleurs ; le choix d'une rangée s'écrit comme un enregistrement « rangée de menu choisie »
(identifiant stable) dans l'anneau de l'interface. **Aucune barre de menus ni bouton de fenêtre n'est
dessiné par le moteur** ; le plein écran et les boutons sont ceux du système ; sous macOS le contenu
peut s'étendre sous une barre de titre transparente qui garde les boutons du système. Avant d'écrire
des appels natifs, le lot compare `muda` (MIT OR Apache-2.0) aux appels dans `t3dd_win32_bridge` et
`t3dd_apple_bridge`, dossier DEC-083 à l'appui. »

**`editeur.md`** (à écrire) : 22. bâtir chaque composant sur le contrat du §3.5, un rôle par sorte ;
dire la crate (question 1) ; écrire le **contenu** des menus de l'application, en données (jamais une barre dessinée) ; écrire le jeu d'icônes, les thèmes à fort contraste, les raccourcis par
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

## 14. Découpage en lots

**Règles de ce découpage.** Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux
lots ne possèdent jamais le même fichier, à une exception dite : `crates/t3dd_ui/Cargo.toml` et
`crates/t3dd_ui/src/lib.rs` appartiennent à `ui-modele` ; chaque lot suivant de `t3dd_ui` y **ajoute**
ses lignes (sa dépendance, sa déclaration de module), sans en changer aucune, et tous ces lots partent
après la fusion de `ui-modele` (la manière de `presentation.md` §14 pour `src/module.rs`). Les
commandes et réglages d'un lot vivent dans ses fichiers à lui (`src/commands/<lot>.rs`,
`src/settings/<lot>.rs`). Chaque consigne d'agent nomme la spec `interface-en-jeu.md`, l'étude
`etude-interface-jeu.md`, la charte `trillion3d-interface.md` et ce design (DEC-260).

**L'ordre est celui dont l'éditeur a besoin** : le modèle et le texte, la place, un premier dessin et
les entrées (de quoi écrire les petits composants de `editeur.md`), puis les mécanismes des grands
composants, puis le dessin par la carte dès que les shaders se compilent, puis le reste.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `ui-modele` | module `ui` (déclaration, préparation, installation, arrêt) ; monde d'interface, racines, éléments sur le lien ordonné, composants de l'ECS du §3.2, aspects (§3.3) ; contrat de composant, `ControlSpec`, registre des rôles, `Painter` prêté aux seules feuilles, `Composer` ; dérivation `#[derive(Control)]` ; écrans : compilation par empreinte, ouverture en un lot de création, fermeture ; alimentations (index par type, sources réglage, document, champ publié, requête, compte à rebours) ; jetons, palette côté processeur, `derive_accent` ; ossature de l'étape (sous-étapes appelées dans l'ordre du §5) ; commandes `ui.status`, `ui.root.*`, `ui.screen.*`, `ui.tree.get`, `ui.element.get`, `ui.element.prop.set`, `ui.control.list`, `ui.feed.list` ; réglages des jetons ; le contrôle `dev.ui.single_writing` | `crates/t3dd_ui/{Cargo.toml,src/lib.rs,src/module.rs,src/world.rs,src/element.rs,src/aspects.rs,src/stage.rs,src/control/**,src/template/**,src/feed/**,src/theme/**,src/commands/model.rs,src/settings/model.rs,tests/model.rs}` ; `crates/t3dd_ui_macros/**` ; le fichier du contrôle `dev.ui.single_writing` dans l'outillage des contrôles (emplacement fixé au départ avec `workspace.md`) | ce design `VALIDÉ` ; la porte de P1 ; `ecs.md` (lien ordonné, `changed_rows`, création en masse), `scene.md` (`ui_screen`), `commandes.md`, `reglages.md`, `core.md` (modules) et `frame.md` (`frame-L4` : l'étape d'interface) fusionnés ; demandes 17, 18, 20, 21 du §13.5 tenues | `control_role_taken_refused`, `painter_only_for_registered_leaves`, `screen_open_is_one_batch`, `screen_open_does_no_name_lookup`, `ui_types_hold_no_shared_pointer`, `feed_reads_nothing_when_unchanged`, `theme_contrasts_meet_minimums`, `accent_derivation_keeps_contrast`, `theme_change_rewrites_palette_only`, `ui_intents_resolve_commands`, `ui_module_idle_costs_nothing` ; `dev.ui.single_writing` passe sur le dépôt et échoue sur un doublon d'essai ; `tools/check.sh` passe |
| `ui-texte` | crate `t3dd_ui_text` : module `ui_text` ; polices du système (Fontique) et livrées, chargement en tâche de fond, repli par écriture ; formage et mise en lignes (Parley), clé de forme, cache par contenu borné, formage immédiat sous budget, tâches de formage ; mesure ; tracé calé des glyphes en couverture vers des pages du processeur ; extraction des contours en quadratiques ; messages (clés, pluriels, quinze langues, chargement par langue), pseudo-langue ; commandes `ui.text.get`, `ui.locale.check` ; réglages `ui.text.*`, `ui.locale*` | `crates/t3dd_ui_text/**` | ce design `VALIDÉ` ; `core.md`, `ordonnanceur.md` (bande `Deferred`), `reglages.md` ; téléchargements accordés (Parley déjà là ; `fluent-bundle`, `icu_plurals`) ; **parallèle à `ui-modele`** | `text_shaped_once_per_content`, `shape_cache_never_evicts_held`, `shaping_never_blocks`, `fifteen_languages_shape` (les langues de la charte, droite à gauche comprise), `glyph_raster_on_background`, `outline_to_quadratics_within_tolerance`, `pseudo_locale_grows_and_mirrors`, `message_plurals_per_locale` |
| `ui-mise-en-page` | adaptateur Taffy (traits de bas niveau sur nos colonnes, `Cache` par élément), conversion de `LayoutRules`, directions début et fin, ancrage libre, murs, nœuds par mur en parallèle, budget et report, arrondi au pixel, taille provisoire d'un texte pas encore formé ; réglages de mise en page | `crates/t3dd_ui/src/layout/**`, `src/settings/layout.rs`, `tests/layout.rs` | `ui-modele`, `ui-texte` ; `taffy` accordé | `layout_stops_at_wall`, `rtl_mirrors_without_touching_rules`, `layout_over_budget_reports_and_keeps_old_rects`, `root_resize_does_not_rebuild`, `ui_stage_parallel_walls`, `hover_dirties_paint_only` ; zéro allocation sur une mise en page de 10⁴ éléments à 1 % |
| `ui-dessin-reference` | enregistrements d'instance, les huit genres, `Painter` complet, plages par élément, table des découpes, animations de peinture (table et évaluation de référence), régions abîmées, couches et tuiles côté processeur, répartition des instances par tuile, couche vivante (règle de passage), liste de composition ; **dessinateur de référence** (formes, ombres, glyphes de l'atlas et en courbes, images, traits) repris de `paint.rs` et de `text/glyphs.rs` de l'aperçu ; `ui.capture`, `ui.layer.get`, `ui.stats`, `ui.cache.trim` ; réglages `ui.layer.*`, `ui.tiles.*`, `ui.live.*`, `ui.blend_space`, `ui.instances.initial` | `crates/t3dd_ui/src/paint/**`, `src/commands/paint.rs`, `src/settings/paint.rs`, `tests/paint.rs`, `tests/golden/**` | `ui-mise-en-page` | `only_damaged_tiles_retraced`, `solid_tile_has_no_pixels`, `promote_and_demote_live`, `capture_headless_matches_golden`, `ui_at_rest_runs_nothing`, `ui_stage_allocates_nothing` (sans entrées) |
| `ui-entrees` | `UiInputGate` et l'instantané de choix publié ; anneaux de l'interface lus par l'étape ; `UiEvent` ; routage (capture, modal, chemin, focus, raccourcis, retour au jeu) ; focus par joueur, portées, tabulation ; navigation à arêtes puis spatiale ; gestes (clic, double, long, glisser, molette, doigt avec inertie, pincement) ; table des raccourcis ; saisie de texte allumée par champ, zone du curseur ; service du presse-papiers (bureau, par `arboard`) ; curseur ; minuteries par demandes datées ; commandes `ui.element.activate`, `ui.element.set`, `ui.element.focus`, `ui.element.scroll`, `ui.focus.*`, `ui.input.simulate`, `ui.shortcut.*`, `ui.clipboard.*` ; réglages `ui.pointer.*`, `ui.caret.*`, `ui.scroll.*`, `ui.nav.*`, `ui.hit.cell_px`, `ui.clipboard.max_bytes` | `crates/t3dd_ui/src/input/**`, `src/commands/input.rs`, `src/settings/input.rs`, `tests/input.rs` | `ui-dessin-reference` ; `presentation.md` amendé (demandes 1 à 3) et ses lots `entrees-L1`, `fenetre-L1` fusionnés ; demande 11 de `frame.md` ; `arboard` accordé | `gate_routes_by_published_hits`, `pointer_over_dead_zone_requests_nothing`, `relayout_under_still_pointer_updates_hover_once`, `spatial_navigation_is_deterministic`, `two_players_have_two_focuses`, `shortcut_conflict_refused_at_load`, `paste_arrives_next_image`, `ime_preedit_then_commit`, `caret_stops_blinking_after_idle`, `tooltip_opens_after_delay_without_images_before`, `injected_and_real_events_take_one_path` |
| `ui-surcouches` | pile de surcouches par racine, `place_floating` (retournement, glissement, hauteur bornée, défilement), fermeture légère, Échap, voile et piège de focus, retour du focus, bulle unique (délai, grâce, fermeture), `MenuModel` (libellé, raccourci, grisure et raison lus du registre), menu de l'application déclaré au pont du système par différences (§3.15.6), pile de notifications ; `ui.overlay.*`, `ui.menu.get`, `ui.menu.choose` ; réglages `ui.tooltip.*`, `ui.menu.*`, `ui.toast.*`, `ui.overlay.max_depth` | `crates/t3dd_ui/src/overlay/**`, `src/commands/overlay.rs`, `src/settings/overlay.rs`, `tests/overlay.rs` | `ui-entrees` | `overlay_flips_when_no_room`, `overlay_scrolls_when_too_tall`, `escape_closes_topmost_overlay`, `modal_traps_focus_and_returns_it`, `refused_control_keeps_its_tooltip`, `menu_model_reads_availability`, `app_menu_rows_resolve_commands`, `app_menu_sends_only_changed_rows`, `no_control_role_draws_a_menu_bar` |
| `ui-rangees` | `RowWindow`, `CellWindow`, `RowSource`, réservoir de rangées recyclées par clé, hauteurs fixes et variables (arbre de Fenwick), ancre de défilement, sélection par clés et clavier, arbre aplati par clés dépliées, grille à colonnes et en-têtes figés, couche de défilement à tuiles, têtes collantes ; réglages `ui.rows.*` | `crates/t3dd_ui/src/rows/**`, `src/settings/rows.rs`, `tests/rows.rs` | `ui-entrees` | `rows_scroll_100k_allocates_nothing`, `variable_heights_find_row_in_log_n`, `estimated_heights_corrected_without_jump`, `selection_survives_sort_and_filter`, `tree_unfold_inserts_only_children`, `grid_virtualises_both_axes`, `scroll_traces_only_entering_tiles` |
| `ui-saisie-texte` | `TextDraft` sur l'éditeur de Parley (une ligne, plusieurs lignes, sélection, mots, lignes, ordre visuel, préédition, collage, champ secret, annulation locale, un pas à la validation, réserve) ; `TextDocument` (paragraphes, mise en lignes virtualisée, plages de style du dehors, gouttière, sélection à travers les paragraphes) ; réglages `ui.edit.*` | `crates/t3dd_ui/src/edit/**`, `src/settings/edit.rs`, `tests/edit.rs` | `ui-entrees` ; `ui-texte` | essais d'acceptation de `edit.rs` de l'aperçu portés ; `rtl_caret_moves_visually`, `ime_preedit_then_commit`, `edit_session_is_one_undo_step`, `text_document_edit_relayouts_one_paragraph`, `secret_field_refuses_copy`, `edit_grow_counted_never_per_image` |
| `ui-dessin-carte` | crate `t3dd_ui_draw` : `UiDrawer` par la carte ; plages envoyées par `RangeBuffer` ; atlas en pages (étagères, éviction d'une page) et envoi des glyphes tracés ; magasin de courbes en bandes ; shaders (instances, courbes exactes avec dilatation dynamique, part de la passe finale) en Slang ; tracé des tuiles abîmées (un dessin par page touchée), bandes gardées ; couche vivante et animations évaluées dans le shader ; palette ; liste de composition remise à la passe finale ; genre `View` (avec une image de vue d'essai) | `crates/t3dd_ui_draw/**` (shaders compris) | `ui-dessin-reference` ; `gpu.md` (`gpu-L1` à `gpu-L4`, `metal-L1`, `metal-L2`) ; **`shaders-et-pipelines.md` validé et son lot de compilation** ; demande 8 tenue par `presentation.md` ; `render-graph.md` (sinon accès déclarés, §3.20) | `gpu_matches_reference_within_tolerance`, `draws_do_not_grow_with_elements`, `atlas_full_evicts_one_page`, `missing_glyph_drawn_as_curves_then_atlas`, `view_only_change_runs_no_ui_stage`, `no_pipeline_created_after_load` (C-3) ; une capture de `examples/p3b-interface` à l'écran de la machine de mesure |
| `ui-glisser-deposer` | `DragSession`, charge typée, fantôme dans la couche vivante, zones de dépôt et retours (contour, filet), ouverture au survol, défilement au bord, dépôt en un pas, dépôt sur cible disparue refusé, glisser entre fenêtres (positions d'écran ; bloqué sous Wayland), fichiers déposés depuis le système ; `ui.drag.simulate` ; réglages `ui.drag.*` | `crates/t3dd_ui/src/drag/**`, `src/commands/drag.rs`, `src/settings/drag.rs`, `tests/drag.rs` | `ui-surcouches`, `ui-rangees` ; demandes 4 et 7 de `presentation.md` | `drop_is_one_undo_step`, `drop_on_vanished_target_refused`, `drag_between_windows`, `os_files_drop_opens_session`, `cross_window_blocked_visibly_on_wayland` |
| `ui-surface-libre` | `FreeSurface` : transformation de vue (`f64`), zoom par axe, molette, pincement, touches, barre de zoom commune ; sous-arbres posés dans le contenu ; traits ; index spatial, choix, sélection par rectangle ; transformation en constante du shader pendant le geste, tuiles au repos ; mini-carte ; niveau de détail du texte ; réglages `ui.surface.*` | `crates/t3dd_ui/src/surface/**`, `src/settings/surface.rs`, `tests/surface.rs` | `ui-entrees`, `ui-dessin-reference` | `surface_pan_writes_one_constant`, `surface_draws_only_visible_items` (10⁴ objets), `rubber_band_selects_by_index`, `zoom_keeps_point_under_pointer`, `minimap_adds_no_memory` |
| `ui-accessibilite` | crate `t3dd_ui_access` : module `ui_access` ; adaptateurs par `accesskit_winit` (crochet de création de fenêtre), arbre construit à la demande, mises à jour par aspect « sens », actions traduites en commandes `ui.*`, état « focus visible », lecture des faits `platform.a11y.*` vers la racine, `ui.check.access`, `ui.a11y.tree.get` ; réglages `ui_access.min_*` | `crates/t3dd_ui_access/**` | `ui-entrees` ; demande 5 de `presentation.md` ; `accesskit`, `accesskit_winit` accordés | `a11y_tree_built_only_on_client`, `ui_assistive_actions_are_commands`, `focus_visible_only_after_keys`, `access_check_every_example_screen` |
| `ui-debogage` | crate `t3dd_ui_debug` : module `ui_debug` (marque `test`) ; petite surcouche immédiate de compteurs ; vues des régions abîmées, tuiles, couche vivante, murs, grille ; réglages `ui_debug.show.*` | `crates/t3dd_ui_debug/**` | `ui-dessin-reference` | `debug_module_absent_from_production`, `debug_views_read_commands_only` |
| `ui-exemple` | `examples/p3b-interface` (§12), avec et sans fenêtre, piloté par `ui.*` | `examples/p3b-interface/**` | `ui-surcouches`, `ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-glisser-deposer` (et `ui-dessin-carte` pour la fenêtre par la carte) | l'exemple se lance, se pilote par le terminal, passe `pseudo_locale_every_screen` et `access_check_every_example_screen` |
| `ui-plateforme-saisie-mobile` | saisie de texte et méthode de saisie sous iOS (protocole de saisie d'UIKit) et Android (connexion de saisie de la vue) ; presse-papiers d'iOS et d'Android ; dossiers DEC-083 de chaque fonction native | fichiers neufs de `t3dd_apple_bridge` et `t3dd_android_bridge`, et de `t3dd_platform` pour leur branchement (noms fixés au départ avec `presentation.md`) | `ui-saisie-texte` ; les lots de frontière Apple et Android de `presentation.md` ; demande 9 | `ime_preedit_then_commit` rejoué sous iOS et Android (simulateurs) ; capacité `[ime]` passée de bloquée à prise |
| `ui-plateforme-stylet` | pression, inclinaison, genre d'outil : messages de pointeur de Windows, evdev, Android, AppKit, UIKit ; enregistrements de stylet ; dossiers DEC-083 | fichiers neufs des trois crates-frontière et de `t3dd_input` | `ui-entrees` ; demande 9 | `pen_pressure_reaches_control` (injection), capacité `[pen]` prise là où le lot l'écrit |
| `ui-plateforme-a11y-faits` | faits `platform.a11y.*` sous Linux (portail du bureau par D-Bus, Rust sûr) et Android | fichiers neufs de `t3dd_platform` et `t3dd_android_bridge` | `ui-accessibilite` ; demande 9 | faits lus et relus sur l'avis du système ; capacité `[a11y_facts]` prise |
| `ui-ecrans-moteur` | l'écran de calibration du blanc de papier (écrit `present.hdr.paper_white_nits`), le menu de remappage (sur les commandes `input.*`) ; `ui.calibration.open`, `ui.remap.open` | les deux documents d'écran (emplacement fixé avec `editeur.md`) ; `crates/t3dd_ui/src/commands/screens.rs` | les composants de `editeur.md` (crate de la question 1) ; `ui-exemple` | les deux écrans s'ouvrent et se pilotent par commandes, sans fenêtre ; la calibration écrit le réglage |
| `ui-bancs` (agent de mesures) | `bench/interface-au-repos`, `bench/interface-charge`, `bench/cmp-interface`, scénario de clic de `bench/latence` ; et les `prep-ui-*` que la question 2 retient | `bench/interface-au-repos/**`, `bench/interface-charge/**`, `bench/cmp-interface/**`, `bench/prep-ui-*/**` | `ui-dessin-carte`, `ui-exemple` (les `prep-ui-*` de bibliothèques seules peuvent partir plus tôt) | fiches de banc, résultats JSON avec machine, commande et commit |

**Parallélisme possible.** `ui-modele` et `ui-texte` ensemble ; après `ui-entrees`, `ui-surcouches`,
`ui-rangees`, `ui-saisie-texte`, `ui-surface-libre`, `ui-accessibilite` ensemble ; `ui-dessin-carte`
dès que ses designs amont existent, en parallèle de tout ce qui suit `ui-dessin-reference`.
**Le premier visible** : après `ui-dessin-reference` et `ui-entrees`, `editeur.md` peut écrire ses
petits composants et les montrer (question 3).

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
