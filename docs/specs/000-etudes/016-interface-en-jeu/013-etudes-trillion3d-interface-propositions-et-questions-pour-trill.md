# trillion3d-interface — 9. Propositions et questions pour Trillion3D Desktop … 9.3 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

## 9. Propositions et questions pour Trillion3D Desktop

### 9.1 Exigences

Chaque `EX-#` est une proposition de l'agent lecteur, que le design pèse ; aucune n'est un ordre. Les valeurs de la charte (EX-1 à EX-8) sont celles du mainteneur : des notions à peser (T3D-2), le style étant voulu par DEC-019 ; les noms de panneaux, de modes et de profils sont à Desktop.

**Identité visuelle**

- **EX-1.** Proposition : l'interface de Trillion3D Desktop pourrait reposer sur un **châssis gris** (`#2b2d30` sombre, `#dcdde1`
  clair) sur lequel les panneaux sont des **surfaces arrondies de rayon 10 px**, plus sombres en thème sombre,
  plus claires (blanches) en thème clair, séparées par une gouttière de 6 px (4 compact), sans bordure de panneau.
- **EX-2.** Proposition : elle pourrait offrir les **deux thèmes** (sombre, clair) et le choix « système », avec les valeurs
  exactes du § 2 (surface, panneau, élevé, bordure, texte, muted, accent, statuts, domaines, axes), tenues
  par des jetons uniques ; aucune couleur écrite hors de la table de jetons. Les teintes de domaine, de
  statut et d'accent pourraient respecter les contrastes mesurés (texte 4,5:1, glyphe/trait 3:1).
- **EX-3.** Proposition : l'accent pourrait être **`#346ef2`**, avec dérivés (survol `#2a58c2`, encre `#6193f3`/`#2a5dc0`, ligne choisie à
  55 % / 22 %, voile à 35 %) recalculés quand l'utilisateur choisit un autre accent.
- **EX-4.** Proposition : elle pourrait suivre l'échelle typographique 9/10/11/12/13/14/16/18 px, texte courant 13 px, libellés de champ et
  lignes de menu 11 px, titres de ligne 12 px, titres de section en capitales 11 px medium, titre de panneau 600,
  police système sans-serif et monospace pour les valeurs ; avec un **réglage d'échelle de texte** (0,85–1,4) qui
  n'agrandit pas les cibles.
- **EX-5.** Proposition : elle pourrait offrir deux **densités** (confortable/compacte) avec les gabarits du § 2.7 (contrôle 28/24,
  gouttière 6/4, en-tête 40/28, rail 48/42, etc.), pilotés par des variables et non par des constantes dispersées.
- **EX-6.** Proposition : retenir les rayons 4 / 6 / 10 selon le § 2.8 ; bordures 1 px `border` seulement sur champs, menus, barres d'outils,
  bulles ; boutons et lignes sans bordure ; ombres « furniture » et « floating » aux valeurs du § 2.8 ; **aucun
  anneau de focus** (le focus se lit par le fond accent pour les menus, le caret pour les champs).
- **EX-7.** Proposition : les icônes pourraient venir d'un jeu **contour de type Material Design Icons**, en tailles 12/14/16/22/32,
  muted au repos, `text` actif, teintées par domaine pour les sortes de fichier.
- **EX-8.** Proposition : transitions de 120 ms, désactivables par un réglage « réduire le mouvement ».

**Disposition**

- **EX-9.** Proposition : elle pourrait offrir l'**en-tête d'une ligne** (menus, lecture du moteur, projet, scène avec pastille non
  enregistré, réglages, plein écran), la **barre d'état** (tiroirs, chemin, compteurs, états), des **rails d'icônes
  de 48 px** (boutons de 36 px, glyphes 22) sur les bords gauche et droit, et cinq zones (gauche, droite, haut, bas-gauche,
  bas-droite) à **deux moitiés** dont les panneaux se relaient par le rail, avec poignées de redimensionnement bornées
  (centre jamais écrasé).
- **EX-10.** Proposition : la disposition par défaut d'une scène telle que Trillion3D la fait (outil de placement à gauche ; arbre des acteurs en haut à droite et détails en dessous ; navigateur de contenu en bas à gauche ; vue 3D au centre ; zone du bas à droite déclarée mais fermée) vient de l'app de référence et **ne se reprend pas** (§ 9.3) : le design décide la sienne. Deux éléments ne viennent pas de là : Jouer et Arrêter au bout de la barre d'aimantation est une règle du mainteneur (`AGENTS.md` de l'éditeur), une notion à peser ; les largeurs d'ouverture 260 / 460 / 380 et le minimum 140 sont d'origine à établir, des indices à mesurer. Les panneaux de Desktop portent des noms à nous.
- **EX-11.** Proposition : la disposition pourrait être **persistée, par vue** (par type de document), avec « Réinitialiser la
  disposition », panneaux déplaçables par le rail, et panneaux **absents** (pas seulement grisés) quand l'onglet ne les
  utilise pas.
- **EX-12.** Proposition : le centre pourrait être une zone d'**onglets de documents** (le style du § 4.8 : seul l'onglet visible a un
  fond, rayon 6, bouton de fermeture au survol, pastille non enregistré, onglets flottants détachables, menu d'onglet,
  débordement).
- **EX-13.** Proposition : le découpage de Trillion3D en sept modes (sélection, paysage, feuillage, maillage, squelette, animation, sculpture), qui pilotent la colonne d'outils de la vue et les panneaux offerts, vient de l'app de référence pour ses noms et son partage : il **ne se reprend pas** (§ 9.3). Seul le mécanisme (un mode choisit la colonne d'outils et les panneaux offerts, « un seul fait ») est une notion que le design peut peser ; ses modes portent des noms à nous et se découpent comme le design le décide.

**Panneaux et composants**

- **EX-14.** Proposition : chaque panneau pourrait suivre les 12 règles du § 3.1, notamment : ligne de titre sans filet,
  **une seule** barre de recherche/filtres/tri sur une ligne, un seul filet sous la barre d'un panneau de côté,
  `EmptyState` pour tout panneau vide, bouton principal au pied d'un formulaire, aucune apparence écrite à la main dans un
  panneau.
- **EX-15.** Proposition : un jeu de **composants partagés** unique pourrait couvrir l'inventaire du § 4 (boutons, bouton d'outil,
  champs, champ numérique à glisser, curseur, sélecteur, case, interrupteur, vecteur à bande d'axe, couleur, champ de
  fichier, section pliable, ligne de propriété, arbre virtualisé, liste/grille de vignettes, tableau, menu, menu
  contextuel, volet, barre d'outils, dialogue, toast, barre de progression, bulle, état vide).
- **EX-16.** Proposition : la **ligne de propriété** pourrait avoir la colonne de libellés (30 %, max 200/180 px, filet `border-e`,
  `muted`, tronquée avec bulle), le contrôle, une colonne d'actions de fin de 2 contrôles (↺ remise au défaut,
  cadenas…), et les états valeur multiple, valeur suivie, grisé.
- **EX-17.** Proposition : le **champ numérique** pourrait se glisser sur le champ lui-même (seuil 4 px, débit = pas × px, Maj ×10),
  se taper, se stepper par ↑/↓, afficher la décimale locale et l'unité, porter une bande d'axe X/Y/Z, et ne produire qu'**un** pas d'annulation par
  geste. Le glisser sur le champ lui-même est un geste qu'ADS rapporte à l'app de référence (§ 9.3) : il ne se reprend pas tel quel, le design décide du sien ; seuil, débit et pas d'annulation sont des indices.
- **EX-18.** Proposition : la **section pliable** pourrait avoir titre en capitales, chevron, filet entre sections, repli par panneau,
  bouton « tout replier/déplier » (grisé avec raison), recherche qui déplie tout, interrupteur de section dans le
  titre, section imbriquée sans retrait, corps non monté quand replié.
- **EX-19.** Proposition : **dépendances** : toute option dépendant d'une chose inactive pourrait être grisée (opacité 40 %), refuser tout
  changement et **dire dans sa bulle quoi activer** — y compris sur un widget grisé ; une option sans sens est cachée.
- **EX-20.** Proposition : les **bulles** pourraient s'ouvrir après 1 s, rester ouvertes quand le pointeur les traverse, se fermer à Échap/
  défilement/changement de cible, n'avoir ni flèche ni transparence, être de largeur ≤ 42 caractères, **expliquer** le
  contrôle (nom + description + raccourci) ; **tout bouton d'icône, toute ligne de menu et toute ligne de réglage en a
  une**.
- **EX-21.** Proposition : les **menus** pourraient avoir la surface du § 4.10 (rayon 10, `p-1`, `gap 2`), des lignes de 28 px avec colonnes
  coche/icône/libellé/raccourci, **survol en fond accent plein**, colonnes qui se ferment quand aucune ligne ne les
  utilise, un seul niveau de sous-menu, repli sur l'autre côté quand la place manque, défilement dans la place restante.
- **EX-22.** Proposition : les **listes et arbres** pourraient être virtualisés, sélection = `accent-soft` (pas de survol sur une ligne de
  liste), indentation de 12 px, colonnes triables sous une tête qui lâche des colonnes quand elle rétrécit, renommage sur
  place (F2), clavier (flèches, Entrée, Suppr, ⌘A, ⌘D).
- **EX-23.** Proposition : les **dépôts** pourraient montrer un contour accent (accepté) ou danger (refusé) de 1 px, un filet d'insertion
  de 2 px dans les arbres, l'ouverture d'un dossier après 600 ms, une opacité 40 % de la ligne glissée.
- **EX-24.** Proposition : le **sélecteur de fichier** pourrait avoir les quatre boutons (←, 🔍, ↗, ↺), la liste avec recherche active, l'ordre
  scène/derniers/autres, la fenêtre « Parcourir… », le dépôt et le clic droit. Le bouton de parcours est un geste qu'ADS rapporte à l'app de référence (§ 9.3) : le design décide du sien.

**Interaction**

- **EX-25.** Proposition : la vue 3D pourrait offrir plusieurs **profils de navigation** avec leurs gestes (§ 5.1), le vol clavier, quatre vues, vues orthographiques, signets, l'aide de navigation de 6 s, les axes de la vue. Les profils de Trillion3D sont nommés d'après d'autres logiciels (dont de l'app de référence) ; Desktop nomme les siens et décide quels gestes il propose, sans nom de l'app de référence.
- **EX-26.** Proposition : la sélection pourrait se faire par clic, Maj/⌘ + clic, rectangle, dans la vue et dans l'Outliner de façon
  synchrone, avec un contour de 2 px d'accent dans le viewport ; les manipulateurs (déplacer, pivoter, échelle ; monde/local ;
  aimantation à pas réglables) pourraient suivre le § 5.3 avec les couleurs d'axe du § 2.5.
- **EX-27.** Proposition : tout raccourci pourrait venir d'un **registre unique** de commandes (portée, titre, aide, liaison), être affiché
  dans les bulles et menus depuis ce registre, être **personnalisable**, avec détection des conflits.
- **EX-28.** Proposition : toute modification pourrait être une **action nommée** donnant un pas d'annulation nommé ; un geste continu = un pas ;
  un historique **par document** et un panneau Historique cliquable. (Cohérent avec la règle 3 de Trillion3D Desktop : une action
  par bouton, pilotable par terminal, MCP et UTCP.)

**Textes et langues**

- **EX-29.** Proposition : aucun texte d'interface ne pourrait être écrit en dur : tout passe par des clés de traduction, **15 langues**
  (ar de en es fr hi id it ja ko pt ru tr vi zh), français comme référence, chargement paresseux, arabe en
  **droite-à-gauche** avec début/fin logiques, et un garde automatique qui échoue sur un littéral.
- **EX-30.** Proposition : les formulaires de réglages du moteur pourraient être **générés depuis un schéma** exposé par le moteur (type,
  format, unité, bornes, pas, énumération, défaut, section), avec la règle de contrôle du § 6.4 ; libellés et aides
  tirés d'un bundle indexé par la position du champ dans le schéma ; un champ nouveau pourrait apparaître avec son nom épelé
  à défaut de traduction.

**Organisation**

- **EX-31.** Proposition : les **menus** pourraient être de la donnée (action, commande, panneau, interrupteur, sous-menu), filtrés par
  l'onglet (`requires`) et le module (`module`), grisés avec raison quand sans effet, avec la structure du § 7.1.
- **EX-32.** Proposition : le **Navigateur de contenu** pourrait avoir l'arbre de dossiers (Collections, Favoris, projet), les vues Icônes
  (64 px → max) et Liste (Nom, Type, Taille, Modifié, Dossier), des **vignettes dessinées**, les sortes de fichier du § 7.4
  avec leurs icônes et teintes, le menu « + » de création depuis modèle, l'import.
- **EX-33.** Proposition : le **mode Jouer** pourrait jouer la scène courante non enregistrée sur le viewport, avec Arrêter qui revient à
  l'état d'avant, pause, aide de touches, journal.
- **EX-34.** Proposition : les **modules** pourraient exister comme mécanisme unique (champ `module` sur toute surface), listés par le moteur,
  allumés/éteints par projet, avec dépendances, confirmation chiffrée à l'extinction, sans rien supprimer, non annulables.
- **EX-35.** Proposition : les **réglages** pourraient exposer thème, densité, accent, échelle de texte, réduction du mouvement, langue, profil
  de navigation et raccourcis ; ils sont mémorisés pour la personne, pas pour le projet.

**Interface de jeu**

- **EX-36.** Proposition : l'éditeur pourrait permettre de créer des interfaces de jeu dont le **modèle de données** couvre les 13 types
  d'éléments, le placement (ancre, pivot, décalage, tailles fixe/pourcentage/auto/stretch, min/max, aspect, marge, part),
  le style, le texte, l'interaction, les liaisons, les résolutions de composition ; avec **solveur de mise en page pur**,
  éditeur à page zoomable, Outliner et Détails du § 8.3, modèles de départ.
- **EX-37.** Proposition : en jeu, l'interface pourrait se superposer à la vue, se résoudre contre la fenêtre réelle, relire ses liaisons
  à chaque image, répondre au pointeur par un test de sélection du solveur (pas par un toolkit d'interface), émettre
  `UiOpened/UiClosed/UiAction`, être pilotable par script (`ui.open/close/set`) et vérifiée par un contrôle de scène.

### 9.2 Questions pour le design

**Disposition, rendu, texte, interaction**

Ces questions ont été écrites pour une bibliothèque d'interface tierce que le mainteneur a écartée (DEC-040) ; l'éditeur est bâti sur le système d'interface du moteur. Relues une à une, la plupart sont closes ; les autres restent posées, sans la bibliothèque écartée.

- **Q-1** : close par DEC-040 (châssis de zones, moitiés et rails au-dessus d'une bibliothèque de docking tierce, ou extension de celle-ci). Le comportement à obtenir reste décrit par EX-9 et EX-11.
- **Q-2** : close par DEC-040 (onglets flottants détachables, avec la même apparence et la persistance par vue). Voir EX-12.
- **Q-3** : close par DEC-040 (persister la disposition par vue, avec des tailles de zone partagées). Voir EX-11.
- **Q-4** : close par DEC-040 (rayon de 10 px, gouttière, absence de bordure de panneau et barre de défilement flottante, posés contre les réglages de la bibliothèque écartée). Voir EX-1 et EX-6.
- **Q-5** : close par DEC-040 (champ numérique à glisser : seuil 4 px, Maj ×10, ↑/↓, bande d'axe, un seul pas d'annulation par geste). Voir EX-17.
- **Q-6** : close par DEC-040 (bulles : délai de 1 s, bulle traversable, largeur maximale, bulle sur un contrôle désactivé). Voir EX-20.
- **Q-7** : close par DEC-040 (menus : survol en fond accent, colonnes qui se ferment, un niveau de sous-menu, repli de placement). Voir EX-21.
- **Q-8** : close par DEC-040 (ombres et flou d'arrière-plan des barres posées sur la vue). Voir EX-6.

Pour ces huit questions, reste à savoir si le système d'interface du moteur offre les comportements ci-dessus `[à vérifier au design]`.
- **Q-9** reste posée : sous quelle forme les icônes d'un jeu contour sont-elles embarquées (tracés, atlas, police), avec teinte par état et par domaine, cinq tailles, et à quel coût ?
- **Q-10** reste posée : comment tenir des listes de 20 000 éléments, des grilles de vignettes dessinées par le GPU, des arbres à indentation, des colonnes triables, et le dépôt de fichiers depuis le bureau ?
- **Q-11** reste posée : l'absence d'anneau de focus est-elle acceptable pour l'accessibilité et la navigation au clavier ? `[à vérifier]` comment Trillion3D marque le focus d'un champ texte.
- **Q-12** : close par DEC-040 (transitions de 120 ms et réglage de réduction du mouvement : EX-8).
- **Q-13** reste posée : langues à écriture de droite à gauche, jonction des lettres, conjoints, polices de repli et saisie composée ; faut-il un moteur de texte complexe, et la disposition en début/fin logiques de toute l'interface est-elle réalisable ?
- **Q-14** reste posée : quelle police, embarquée ou système, avec quelle licence et quel poids, pour 15 langues ; comment l'échelle de texte de 0,85 à 1,4 s'applique-t-elle ?
- **Q-15** reste posée : format et chargement des traductions (clés, pluriels, trous), garde « aucun texte en dur » en Rust, pseudo-locale.
- **Q-16** reste posée : où vit le schéma des réglages du moteur et comment en générer les contrôles et la table des mots (≈ 1,4 Mo par langue) ?
- **Q-17** : close par DEC-040 (la vue 3D et l'interface relèvent du même système d'interface du moteur) ; ses effets sur les barres posées sur la vue, le rectangle de sélection et les curseurs verrouillés sont à traiter au design.
- **Q-18** reste posée : registre de commandes et raccourcis : touche Méta, portées (global, scène, explorateur, canevas, interface de jeu), conflits, personnalisation, champ de saisie focalisé qui absorbe les touches sauf les globales.
- **Q-19** reste posée : le magasin d'actions fusionne-t-il les pas qui portent le même jeton de geste ? Un agent (terminal, MCP, UTCP) qui agit pendant un geste doit-il attendre ?
- **Q-20** : close par DEC-040 pour sa partie « glisser-déposer interne de la bibliothèque écartée » ; le retour visuel (EX-23) et le dépôt depuis le bureau (Q-10) restent à traiter.

- **Q-21.** Close par DEC-040 (la question portait sur une bibliothèque écartée). Reste le comportement : les contrôles « désactivés mais cliquables pour la bulle » (`aria-disabled`) gardent le survol et la bulle (EX-19, EX-20), à vérifier au design contre le système d'interface du moteur `[à vérifier au design]`.

Note : Q-21, Q-22 et Q-23 citaient la bibliothèque écartée ; leur partie qui la concerne est close par DEC-040. Le comportement à obtenir (garder le survol et la bulle sur un contrôle désactivé ; une page zoomable avec damier, cadre de sélection et guides ; un rendu de l'interface de jeu partagé avec l'éditeur) reste à vérifier au design.

**GUI de jeu**

- **Q-22.** Close par DEC-040 pour le rendu (l'interface de jeu et l'éditeur relèvent du même système d'interface du moteur) ; le reste reste posé au design : le solveur pur de mise
  en page, la mesure du texte et `pickAt` vivent-ils dans une crate indépendante, utilisée par l'éditeur (aperçu), le jeu et l'export ?
  Quelles polices embarquées pour le jeu ?
- **Q-23.** Close par DEC-040 pour le moyen de peinture (le moteur, pas une bibliothèque tierce) ; reste posé : l'éditeur d'interface de Trillion3D a une **page zoomable** (molette, pincement) avec damier, cadre de sélection, guides ; est-elle compatible avec le même solveur de mise en page ?
- **Q-24.** Liaisons à `game.state` : quel équivalent en Rust (état du jeu typé, chemin à points, ou registre de valeurs) et
  quelle API de script puisque Trillion3D Desktop interdit le script visuel ?
- **Q-25.** Compatibilité de format : reprend-on `.ui.json` à l'identique (zod → serde) ou le redéfinit-on ?

**Process**

- **Q-26.** Où fixer les valeurs de ce document (une table de jetons Rust, un fichier de thème) et comment les **tester** (tests de
  contraste comme `tokens.test.ts`, test de capture, garde sur les littéraux de couleur) ?
- **Q-27.** Portée du premier jalon visuel : quelles exigences sont indispensables à une première fenêtre crédible (thème,
  disposition, composants de ligne de propriété) et lesquelles peuvent suivre (RTL, flou, onglets flottants) ?

### 9.3 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)

Trillion3D tient de l'app de référence une part de l'interface de son éditeur. Rien de cela ne se reprend (DEC-037, DEC-071, T3D-10) ; Trillion3D est d'ailleurs en train de renommer ce vocabulaire. Ce qui l'établit : l'`AGENTS.md` de l'éditeur demande une disposition et des motifs d'éditeur professionnel, « mêmes panneaux aux mêmes endroits, mêmes noms, mêmes raccourcis » ; ses audits comparent chaque panneau et chaque mode à l'éditeur de l'app de référence, dossiers du source à l'appui ; un garde interdit le mot de l'app de référence partout sauf pour le profil de navigation.

- **Disposition par défaut** : outil de placement à gauche, arbre des acteurs et détails à droite, navigateur de contenu en bas à gauche, vue au centre, zone du bas à droite offerte aux journaux mais fermée au départ.
- **Noms de panneaux** : Place Actors, Outliner, Details, Content Browser, Output Log ; et les modes Landscape, Foliage, Sequencer, ainsi que leur partage en sept modes (EX-13) ; les réglages et valeurs par défaut du mode Landscape (audit de l'éditeur, valeurs converties des centimètres en mètres).
- **Profil de navigation** nommé d'après de l'app de référence, avec ses gestes et touches ; les profils Unity, Blender et Roblox reprennent de même ceux d'autres logiciels.
- **Raccourcis d'outils** : le défaut W/E/R des profils `unity`/`l'app de référence` (classe 1) ; origine à établir pour le reste du registre (≈ 1 300 lignes, non relu) : des indices.
- **Menus** : la structure du § 7.1 (Fichier, Édition, Fenêtre, etc.) est classique ; l'origine exacte de chaque entrée est à établir : un indice, à décider par le design.
- **Comportements de composants qu'ADS rapporte lui-même à l'app de référence** (commentaires d'ADS) : glisser un nombre sur le champ lui-même (EX-17), bouton de parcours du sélecteur de fichier (EX-24), barre d'aimantation (EX-26), contenu navigable distant « là où se tiendrait un navigateur de contenu de l'app de référence » ; ils ne se reprennent pas, et le design décide ses gestes.
- **Origine à établir** : la palette « accordée à l'interface de référence » (feuille de base d'ADS, interface non nommée) : un indice, à mesurer et à juger par le design.
- **Ce qui n'est pas de l'app de référence** : les jetons, couleurs, rayons et gabarits de la charte, venus d'une autre application du mainteneur (ADS, voir la provenance en tête), et la mécanique d'actions. Ce sont des notions du mainteneur ; le style en est voulu par DEC-019, et le design le pèse (T3D-2).

---

