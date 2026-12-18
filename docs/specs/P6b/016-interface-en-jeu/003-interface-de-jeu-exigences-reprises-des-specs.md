# interface-de-jeu — 2. Exigences reprises des specs … `editeur.md` (spec) §17 : l'éditeur comme application de bureau
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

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
| `EX-11` le même placement pour le dessin, le choix sous le pointeur et la navigation ; pointeur immobile sans travail | §3.6 (rectangles placés), §3.7 (grille de choix publiée, lue par le passage de routage) |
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

### `editeur.md` (spec) §17 : l'éditeur comme application de bureau

La section 17 de la spec éditeur (ajoutée le 2026-11-30, après DEC-275) dit ce que fait l'éditeur
de l'app de référence pour ses fenêtres. Ses exigences se partagent entre trois designs : **ce socle** (la forme
de ce qui s'ouvre, la règle par racine, les zones de l'en-tête, l'origine d'une entrée), **la couche
du système** (`presentation.md` : ouvrir les fenêtres, les menus, les alertes, les notifications, le
glisser-déposer du système, plateforme par plateforme ; demandes 26 et 27 du §13.5) et **`editeur.md`**
(la disposition, les fenêtres que l'éditeur ouvre, leur mémoire).

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `EX-15` en-tête, boutons, déplacement, redimensionnement, double clic, clic droit, bords : ceux du système, identiques d'une fenêtre à l'autre | §3.15.6 (« L'en-tête des fenêtres de l'éditeur ») : une seule écriture de l'en-tête pour toutes les fenêtres (le composé de `editeur.md`), zones déclarées par `Interaction.window_part`, carte publiée par l'interface ; ce que le système fait de ces zones : `presentation.md` 14.3 |
| `EX-16` le système apprend la zone sous le pointeur, garde le déplacement, le redimensionnement, le double clic, le menu système, l'ancrage de bord et l'ancrage au survol du bouton agrandir | l'interface publie la carte des zones de chaque fenêtre (`WindowPartMap`, §3.15.6) à chaque mise en page qui la change ; la couche du système la sert au système (`presentation.md` 14.3) ; « agrandir » y est déclaré comme tel, ce qui garde le menu d'ancrage de Windows 11 |
| `EX-17` menu de l'application du système sur chaque plateforme | §3.15.6, demande 23 ; sa place sous Windows et Linux avec un en-tête à nous : question 13 de `presentation.md` |
| `EX-18` règle explicite et réglable « fenêtre du système ou couche », cas du plein écran et de la réalité virtuelle | §3.15.5 : `raised_host` par racine (éditeur `system`, jeu `layer`), lisible par `ui.root.get` ; `ui.raised.game_host` pour un jeu en fenêtre (défaut retenu, question 18) |
| `EX-19` pas de focus du clavier sauf demande ; fermeture sur Échap, perte de focus, perte d'activation, ouverture d'une boîte du système ; placement dans la zone de travail de l'écran de l'ancre, bascule de côté | §3.15.5 (`RaisedKeys`, `CloseRules` et la règle de la chaîne, placement par `place_raised`) ; ce que le système dit (perte d'activation, zone de travail) : `presentation.md` 14.5, 14.6 |
| `EX-20` alertes, boîtes de fichiers, notifications du système, avec un repli défini ; une notification ne dépend pas de la fenêtre demandeuse | §3.15.5 (alerte : celle du système, repli notre dialogue dans une fenêtre `Dialog` ; notification : celle du système, repli la ligne d'état), §3.15.7 ; `presentation.md` 14.6 |
| `EX-21` une modale n'arrête ni le moteur ni le rendu des autres fenêtres | §3.15.5 (« La modalité ») : modalité du système, aucune boucle imbriquée, l'étape continue ; essai `modal_keeps_engine_and_other_windows_running` |
| `EX-22` position, taille, état et écran de chaque fenêtre enregistrés et restaurés | `editeur.md` (la disposition) et `presentation.md` (l'identité d'un écran) ; ce socle n'enregistre rien |
| `EX-23` l'échelle d'une fenêtre suit son écran ; un surgissant tient compte de l'écran où il s'ouvre | §3.2 : une racine par fenêtre, son échelle lue de son écran ; une fenêtre de ce qui s'ouvre est une racine, avec l'échelle de **son** écran |
| `EX-24` toutes les valeurs de la section 17 en réglages | §9 « Réglages » : `ui.raised.*`, `ui.metric.*.title_bar` (hauteur de notre en-tête), `ui.tooltip.*`, `ui.notice.*` ; tolérance des bords et tailles minimales de fenêtre : `presentation.md` et `editeur.md` |
| `EX-25` comportement de fenêtre pilotable | §9 : `ui.raised.*`, `ui.notice.*`, `ui.menu.open` ; ouvrir, placer, lister les fenêtres, lire et annuler une alerte, ouvrir une boîte de fichiers : `window.*` et `system_ui.*` de `presentation.md` |
| `EX-26` Wayland sans placement absolu, ou le dire | §3.15.5 : une surface s'ouvre par une **ancre et des côtés préférés**, jamais par une position absolue ; sous Wayland natif, la voie suit la question 16 de `presentation.md`, et ce qui ne s'ouvre pas est dit, jamais dessiné flottant |
| `Q-16` à `Q-17` (en-tête dessiné, menu natif sous Windows et Linux) | la part de ce socle : §3.15.6 ; le reste est la couche du système, posé par `presentation.md` à son mainteneur |
| `Q-18` coût d'une fenêtre par ouverture | §3.15.5 « La réserve » : la réserve de `presentation.md` 14.5 (rien de créé à l'ouverture après l'échauffement, une fenêtre cachée ne présente rien, mémoire bornée par `system_ui.popup.pool_bytes`) ; côté interface, la racine vit avec sa fenêtre et rien n'est alloué à la seconde ouverture |
| `Q-19` règle dans un jeu en plein écran, sur un seul écran, en réalité virtuelle | §3.15.5 « La règle par racine » : couche de l'image ; en réalité virtuelle, la couche du panneau (P6b) |
| `Q-20` modale sans arrêter le moteur | §3.15.5 « La modalité » |
| `Q-21`, `Q-22` fenêtres flottantes sous Wayland, identité d'un écran | `presentation.md` et `editeur.md` |
| `Q-23` notifications du système, repli, ce qui reste de la pile d'avis | §3.15.5 « Les notifications » : plus aucune pile dessinée dans l'éditeur ; la ligne d'état garde le dernier avis |
| `Q-24` glisser vers l'extérieur, retour du système pendant un glisser interne | §3.15.4 : le glisser-déposer du système (question 11) |
| `Q-25` fenêtre à cheval sur deux écrans | §3.2 (une échelle par racine, celle de l'écran que le système donne à la fenêtre) ; le choix de cet écran est à `presentation.md` |

| Défaut de la spec éditeur | Réponse de ce design |
|---------------------------|----------------------|
| `EDT-F18` en-tête, boutons et menu redessinés alors que le système les offre | l'en-tête reste à nous par DEC-275, mais le système fait tout ce qu'il sait faire de ses zones (`presentation.md` 14.3) et ses propres boutons sont gardés là où il les pose (sous Windows et Linux, selon sa question 12) ; le menu est celui du système (DEC-272 ; sa place sous Windows et Linux : sa question 13) |
| `EDT-F19` trois façons de déplacer selon le système | une seule déclaration (`Interaction.window_part`), publiée dans une carte ; chaque système la lit à sa façon, au moment du clic, jamais en réglant un état à chaque mouvement (`presentation.md` 14.3) |
| `EDT-F21` une fenêtre créée à chaque ouverture | la réserve (§3.15.5) |
| `EDT-F22` avis sans lien avec le système | notifications du système (§3.15.5) |
| `EDT-F24` la modale arrête le moteur | modalité du système, sans boucle imbriquée (§3.15.5) |
| `EDT-F28` valeurs figées | toutes en réglages (§9) |
| `EDT-F31` pas de glisser vers l'extérieur | glisser-déposer du système (§3.15.4, question 11) |
| `EDT-F32` la règle fenêtre ou couche ne se règle pas | `ui.raised.host` par racine (§3.15.5) |
| `EDT-F20`, `EDT-F23`, `EDT-F25` à `EDT-F27`, `EDT-F29`, `EDT-F30` | couche du système (`presentation.md`) ou disposition (`editeur.md`) ; les libellés d'une alerte du système viennent de nos messages, dans la langue de l'éditeur (§3.15.5), contre `EDT-F30` |

