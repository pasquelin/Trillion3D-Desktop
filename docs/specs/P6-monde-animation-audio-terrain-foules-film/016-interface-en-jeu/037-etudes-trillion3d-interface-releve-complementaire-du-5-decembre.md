# trillion3d-interface — 12. Relevé complémentaire du 5 décembre 2026 : états des composants, icônes, mouvement, captures (DEC-290) … 12.7 Ce qui vient de l'app de référence (rappel pour cette partie)
Index : [trillion3d-interface.md](028-etudes-trillion3d-interface.md)

## 12. Relevé complémentaire du 5 décembre 2026 : états des composants, icônes, mouvement, captures (DEC-290)

Complète la liste de la section 10 (« ce qui manque pour reconstruire le style »). Lu dans l'état de `Trillion3D-Editor` au commit `7a9fe9d0` du 3 décembre 2026 (plus récent que celui de la lecture d'origine). Lecture seule ; l'éditeur n'a pas été lancé. Les chemins sont relatifs à `Trillion3D-Editor/`.

### 12.1 Un fait d'ensemble : l'éditeur ne dessine aucun anneau de focus

Depuis le 15 août 2026, **aucun contour de focus n'est dessiné** par l'éditeur : la feuille `src/styles/index-extras.css` retire le contour pour tout élément qui a le focus, le contient, ou est « ouvert » (trois règles, ajoutées l'une après l'autre parce que la bibliothèque de composants le rétablissait chaque fois) ; un test le garde. Conséquences relevées, à ne pas perdre :
- **Dans un menu**, la ligne qui a le focus clavier est dessinée **comme une ligne survolée** : fond `accent`, texte `accent-content` (`MenuRow`). Une ligne armée par la souris dans un menu à recherche porte le même remplissage ; le survol propre est alors coupé pour qu'une seule ligne soit allumée.
- **Les boutons de barre d'outils et les boutons ordinaires n'ont aucun signe de focus propre** : seul leur survol (fond `elevated`) existe ; un bouton atteint par la touche Tab ne se distingue pas `[à vérifier : aucune règle dédiée trouvée dans la feuille ; l'effet du navigateur par défaut est annulé]`.
- **La pastille de couleur** (`ColorSwatch`) est la **seule** à garder un anneau (2 px, `accent`) sur `focus-visible`.
- **Les champs de texte** (daisyUI) : la bordure s'allume au focus par la règle du thème de la bibliothèque, pas par un anneau ; la couleur et l'épaisseur exactes ne sont pas écrites dans le code de l'éditeur `[à vérifier]`.
- **Le glisseur** (`SliderBox`) porte le focus sur la boîte entière, sans anneau écrit `[à vérifier]`.
- Le texte de la feuille dit que l'accent est calibré **pour le texte blanc dessus et pour le trait à 3:1**, l'anneau de focus étant « l'autre côté de cette borne » avant sa suppression : la borne de contraste de l'accent n'a pas bougé.

### 12.2 États par composant

Légende : repos / survol / appui (clic maintenu) / actif ou choisi / refusé / focus. « — » : rien de propre n'est écrit.

| Composant | Repos | Survol | Appui | Actif ou choisi | Refusé | Focus |
|---|---|---|---|---|---|---|
| Bouton neutre (`Button`) | fond `surface`, texte `text` | fond `elevated` | l'effet d'appui de daisyUI (léger enfoncement) `[à vérifier]` | — | `opacity-40`, curseur interdit ; **le fond de survol ne change pas**, **l'appui est annulé** (règle de feuille) | — |
| Bouton principal | fond `accent`, texte `accent-content` | fond `accent-hover` | idem | — | idem, fond `accent` figé | — |
| Bouton d'outil (`ToolButton`) | fond transparent, texte `muted` | fond `elevated`, texte `text` | — | **actif** : fond `elevated` + texte `text` ; **accentué** : fond `accent` + texte `accent-content` | `opacity-40`, curseur interdit, survol annulé | — |
| Bouton de barre de titre | transparent, `muted` | fond `elevated` à 60 %, texte `text` | — | selon l'appelant | — | — |
| Bouton de statut (barre d'état) | `muted` | texte `text` | — | — | — | — |
| Lien en ligne | `accent-ink`, souligné | — (le soulignement est permanent) | — | — | — | — |
| Puce (`Chip`) | transparente, texte `muted` | texte `text` | — | **choisie** : fond `elevated`, texte `text` ; `aria-pressed` | — | — |
| Ligne d'une liste ou d'un arbre | sans fond | **aucun remplissage** (volontaire, voir ci-dessous) | — | **choisie** : fond `accent-soft` ; sous-titre relevé de `muted` à `text` | `opacity-40`, curseur interdit, aucun survol | — |
| Tuile (accueil, canal de texture) | sans fond | fond `elevated` | — | fond `accent-soft` | idem | — |
| Cible de dépôt (ligne d'arbre) | — | — | — | contour `accent` (dépôt autorisé) ou `danger` (refusé) en retrait de 1 px ; « neutre » : aucun contour ; ligne **tirée** : `opacity-40` | — | — |
| Ligne de menu (`MenuRow`) | texte `text`, fond nul | fond `accent`, texte `accent-content` (sauf menu à recherche) | — | **coche** (✓) = ce qui est armé, distincte de l'accent (ce que le pointeur vise) | `opacity-40`, curseur interdit, pas de survol | fond `accent` + texte `accent-content` (comme au survol) |
| Onglet de document (Dockview) | fond `surface` (visible d'un groupe inactif), transparent (caché), texte `muted` | fond `surface` | — | groupe actif, onglet visible : fond `elevated`, texte `text` | — | — |
| Croix d'onglet | disque de 18 px transparent | disque `elevated`, texte `text` (la croix n'est cliquable que sous le pointeur : pas de zone permanente) | — | — | — | — |
| Cible de dépôt d'onglet | — | voile `accent` à 18 %, bord `accent` | — | — | — | — |
| Champ de texte | fond `surface`, bordure 1 px `border`, rayon 4 | — | — | — | grisé | bordure allumée par le thème `[à vérifier]` |
| Champ numérique | comme un champ ; curseur `ew-resize` | idem | seuil de 4 px avant le glisser | texte au caret : curseur `text` | grisé | curseur `text` ; **aucun anneau** |
| Pastille de couleur | bordure 1 px | bordure `accent` | — | — | curseur interdit | **anneau `accent` de 2 px** |
| Sélecteur, case, bouton radio, interrupteur | formes daisyUI en petite taille ; case de 16 ou 14 px | — | — | selon daisyUI | grisé | — |
| Glisseur | rail 4 px (`surface`), remplissage `accent`, pouce de 14 px | — | — | — | — | — |
| Bulle (`TooltipHost`) | fond `surface`, bordure `border`, rayon 6, ombre flottante, sans flèche | — | — | — | — | — |
| Barre de progression | rail `surface` de 4 px, remplissage `accent` | — | — | largeur animée | — | — |
| Pastille de badge d'actif occupé | — | — | — | clignote (`animate-pulse`) | — | — |

**Pourquoi une ligne de liste ne s'éclaire pas au survol.** Décision écrite dans la feuille de styles des composants : des lignes côte à côte remplies sous le pointeur donnent l'impression d'un **bloc qui glisse sur la liste**, et en passant sur une ligne choisie il prend presque le poids de la sélection ; **ce qui dit où est le pointeur dans une liste, c'est le pointeur**. Une tuile (accueil, canal de texture), dont rien d'autre ne dit qu'elle est un contrôle, s'éclaire. La même ligne de liste a donc **une seule apparence de survol quel que soit le composant** qui la tient (arbre ou collection). Un `Chip` qui s'éclairait en `accent-soft` a été ramené à `elevated`, le jeton de survol.

**Bulle (délais).** 1 000 ms avant l'apparition (« assez long pour que traverser un panneau dense ne lève rien ») ; fermeture 100 ms après la sortie ; elle reste affichée tant que le pointeur la survole (accessibilité WCAG 1.4.13) ; **Échap** ou un défilement la ferme ; elle disparaît dès que le pointeur est sur une **autre ancre** (sans attendre le délai de la suivante). Opaque (une couche de transparence faisait traîner la bulle de fermeture).

### 12.3 Mouvement et courbes d'animation

- **Transition générale** : 120 ms, courbe `ease` (la courbe par défaut du navigateur), sur la couleur de fond et la couleur du texte ; utilisée dans les boutons, lignes de menu et onglets (une dizaine d'endroits) ; les lignes de liste et mots de ligne ont une transition de couleur sans durée propre (celle du navigateur, 150 ms par défaut de Tailwind `[à vérifier]`).
- **Aucune autre durée ni courbe écrite** dans les composants : la lecture n'a trouvé ni courbe de Bézier, ni ressort, ni durée d'ouverture de menu ou de bulle dans le code de l'éditeur ; les ouvertures de menu et de panneau sont **sans animation d'entrée** `[à vérifier : peut venir des bibliothèques de menus et de panneaux]`.
- **Animations répétées** : le **tour de la sélection par rectangle** (« fourmis qui marchent » : tirets de 4 px, décalage de 8 px par tour, 0,6 s linéaire, répété) ; un **cercle tournant** (`Spinner`) ; une **pulsation** pour un actif occupé. Les trois sont coupées par le réglage de réduction du mouvement de l'éditeur ; le tour l'est aussi par la préférence du système.
- **Réduction du mouvement** : un réglage de l'éditeur (`data-reduce-motion`) ramène **toute** durée d'animation et de transition à **1 ms**, pas à zéro (une transition de durée nulle ne déclenche jamais l'évènement de fin, et un composant qui l'attend ne disparaîtrait plus) ; indépendant du réglage du système, volontairement : on peut vouloir un studio immobile quand le système anime partout ailleurs.
- **Dockview** : `0,12 s` `ease` sur le fond des onglets ; les bibliothèques gèrent le reste.
- **Aucune animation sur la vue 3D** n'est écrite dans cette partie ; le cadrage de caméra, l'inertie et l'amortissement relèvent du moteur `[à vérifier]`.

### 12.4 Icônes

- Jeu unique : **Material Design Icons**, chemins en `viewBox 24`, dessinés par `UiIcon` ; il y a **plus de mille** icônes distinctes référencées dans `src/` (relevé : 1 105 noms, dont près de la moitié employés une seule fois, surtout des icônes de domaines et de types de fichiers).
- **Les plus employées** (nombre d'emplois) : corbeille en contour (62), plus (38), croix (31), chevron bas (26), cube en contour (25), alerte ronde en contour (23), pinceau (22), dossier ouvert en contour (21), poubelle en contour (20), œil en contour (19), copier (19), cadenas en contour (18), nouveau dossier (18), baguette (création) (18), forme (17), dossier (17), terrain (16), pousse (16), cadenas ouvert (16), grille (16), fichier (16), œil barré (16), trois points (16), chevron droit (16).
- **Outils de la vue** : sélection = curseur en contour ; navigation = caméra 3D ; déplacer = flèches dans toutes les directions ; **tourner = axe fléché** ; mettre à l'échelle = « redimensionner » ; aimantation = **aimant** ; repère (monde ou local) = **axe fléché verrouillé** ; grille = grille ; angle = angle aigu ; éclairage = ampoule. Menus : enregistrer = disquette, annuler et rétablir = flèches courbes, jouer et arrêter = triangle et carré.
- Tailles et couleurs : celles de § 2.9 (inchangées).
- **Aucune icône n'est dessinée à la main pour la vue** (tripode d'axes, curseur en ciseaux : SVG en ligne) en dehors de ceux déjà cités en § 5.7.
- Les icônes de **sorte de fichier** portent la teinte de leur domaine (§ 2.4) ; la **liste complète n'est pas reproduite** ici : le fichier de correspondance `src/features/content/kindStyle.ts` en est la source, à relire au moment du design.

### 12.5 Captures de référence

**Aucune capture n'a été prise.** Lancer l'éditeur n'est pas permis depuis ce dépôt sans le construire et le servir, et l'étude reste une lecture. À prendre sur une machine qui exécute l'éditeur, une fois, avant le design de l'interface (chaque capture en thème sombre et en thème clair, densité normale, puis compacte) :
1. l'écran entier avec la disposition par défaut et un niveau chargé ;
2. un menu ouvert avec une ligne survolée, une ligne cochée et une ligne grisée ;
3. le panneau de détails avec une section ouverte, une section fermée, un champ numérique en cours de glisser, un champ « valeurs multiples » ;
4. l'arbre de la scène avec une ligne choisie, une ligne survolée, une cible de dépôt autorisée et une refusée ;
5. une barre d'outils avec un outil actif, un outil accentué et un outil grisé ;
6. les onglets de documents : actif, survolé, avec la croix visible, pendant un glisser avec le voile de dépôt ;
7. la bulle ouverte sur un bouton d'icône ;
8. une boîte de dialogue modale et une notification ;
9. la vue 3D avec le manipulateur, la sélection par rectangle, les axes de coin et la barre de statistiques.
Chaque capture porte la version, la date, le thème et la densité dans son nom ; elles se rangent hors de git (elles ne sont pas du texte) `[à vérifier : où le mainteneur veut les ranger]`.

### 12.6 Propositions et questions pour Trillion3D Desktop (suite)

- **EX-38.** Proposition : une ligne de liste ne se remplit pas au survol (le pointeur suffit) ; seule la sélection la remplit ; une tuile qui n'a aucun autre signe de contrôle se remplit. À peser contre le comportement d'une application de bureau, où l'on s'attend souvent à un survol de ligne.
- **EX-39.** Proposition : un **signe de focus au clavier** existe pour **tout** contrôle, et il est écrit une seule fois. Le choix de l'éditeur web (aucun anneau) est un écart voulu qui laisse des contrôles sans signe de focus : à ne pas reprendre tel quel pour une application de bureau, où l'on navigue au clavier (à peser avec l'accessibilité, § 17.7 de la spec de l'interface).
- **EX-40.** Proposition : la ligne de menu qui a le focus clavier et la ligne survolée ont **la même** apparence ; la coche (ce qui est armé) reste distincte de l'accent (ce que le pointeur vise).
- **EX-41.** Proposition : durée de transition de 120 ms, courbe d'accélération douce, sur la couleur uniquement ; une valeur de départ à mesurer, pas une exigence. Les ouvertures de menu, de bulle et de panneau n'ont pas d'animation d'entrée : à décider.
- **EX-42.** Proposition : la réduction du mouvement ramène les durées à une **valeur très courte non nulle** (1 ms dans l'éditeur web) et non à zéro, tant qu'un composant attend la fin d'une transition pour se retirer ; en natif, un état « terminé » explicite rend cette précaution inutile `[origine : limite du navigateur, voir ci-dessous]`.
- **EX-43.** Proposition : une bulle apparaît après un **long délai** (1 s dans l'éditeur web) et disparaît dès que le pointeur est sur une autre ancre ; elle reste ouverte sous le pointeur, se ferme à Échap et au défilement.
- **EX-44.** Proposition : une liste d'icônes unique par **fonction** (outil, domaine, sorte de fichier), plutôt qu'un jeu de mille noms ; mille icônes ont été référencées parce que chaque domaine a la sienne, et près de la moitié ne servent qu'une fois.
- **Q-28** : le moteur natif garde-t-il l'absence d'anneau de focus, ou donne-t-il à chaque contrôle un signe de focus (couleur, fond, trait) ? Valeur par défaut à décider avant le premier panneau.
  Tranchée : DEC-292 — chaque contrôle montre le focus clavier, écrit une seule fois (écart voulu au web).
- **Q-29** : les lignes de liste s'éclairent-elles au survol dans le natif (comportement d'une application de bureau) malgré le choix du web ?
  Tranchée : DEC-292 — les lignes de liste s'éclairent au survol, comme une application de bureau (écart voulu au web).
- **Q-30** : où range-t-on les captures de référence (§ 12.5), et qui les prend ?

**À l'export web** (limites du navigateur, pas des exigences du moteur) : la valeur de réduction du mouvement à 1 ms vient de la nécessité de l'évènement de fin de transition ; la règle de focus vient de la bibliothèque de composants web ; la bulle est un composant tiers (`react-tooltip`) dont le comportement par défaut a été corrigé trois fois (opacité, fermeture, survol d'une autre ancre).

### 12.7 Ce qui vient de l'app de référence (rappel pour cette partie)

Rien de nouveau n'est signalé ici : les états de composants, les icônes, les durées et la réduction du mouvement viennent de la charte d'ADS (§ 2) ; l'**absence de survol de ligne**, l'**absence d'anneau de focus** et la **bulle à 1 s** sont des choix de l'éditeur, origine **à établir** pour la bulle à 1 s (une bulle différée est aussi la logique de l'app de référence, mais rien ne dit qu'elle en vient).
