# interface-de-jeu — 3.15 Ce qu'il faut aux grands composants (partie 3/3)
Index : [interface-de-jeu.md](001-interface-de-jeu-sommaire-et-validation.md)

#### 3.15.6 Le menu de l'application est celui du système ; l'en-tête des fenêtres de l'éditeur

**La règle** (consigne du mainteneur, dite deux fois le 2026-11-30 : « attention on a un menu de
l'OS », « attention au header de l'app le menu doit etre native ») : le menu de l'application est
**le menu natif du système**, et **ce système d'interface ne dessine jamais de barre de menus** ;
« sur chaque système » est la **lecture de l'agent qui conduit, consignée en DEC-272, à confirmer par
le mainteneur** (DEC-272 : « que le mainteneur corrigera s'il voulait moins »), et elle remplace la
phrase de `P3b-premier-editeur.md` qui laissait les menus « dans la ligne haute de la fenêtre » sous
Windows et Linux. Le registre des rôles n'a pas de rôle « barre de menus » : aucun composant ne peut en
dessiner une. Le menu du clic droit et les menus sous un bouton sont aussi ceux du système (DEC-275,
§3.15.5), sur le même modèle.

**Ce que fait ce design : il déclare.** Le menu de l'application est un `MenuModel` de portée
« application » : des titres (Fichier, Édition…, par clés de texte), leurs rangées (commande, coche,
choix exclusif, un niveau de sous-menu, séparateur, titre de groupe), le raccourci de chaque rangée
(lu de la table des raccourcis, §3.7), et son état (coché, grisé avec sa raison, caché quand son
module est éteint). Chaque rangée a un **identifiant stable** et est liée à une **commande** (parité :
`app_menu_rows_resolve_commands`). Quand l'état change (une commande devient disponible, une coche
bascule, la langue change, un module s'éteint), l'étape calcule une **différence** (rangées changées
seulement) et la remet au pont par une file sans attente ; aucune reconstruction du menu entier, aucune
écriture quand rien ne change. Quand la personne choisit une rangée, le pont écrit un enregistrement
« rangée de menu choisie » (identifiant) dans l'anneau du fil principal, que le passage de routage donne toujours à l'interface ; l'étape le résout en **la même
commande** qu'un raccourci, un bouton ou un agent : un seul chemin.

**Où vit le pont : `presentation.md`** (module `window`, qui possède le fil principal, les fenêtres
natives et les crates-frontière de chaque système). Ce n'est ni ce design (qui ne nomme aucun type
natif) ni `editeur.md` (qui écrit seulement **le contenu** des menus de l'éditeur, en données). Un jeu
peut déclarer un menu d'application de la même façon (rare : un jeu en plein écran n'en a pas). La
demande exacte est la 23 du §13.5, acceptée par `presentation.md` 14.4, qui **possède** ce pont, plateforme
par plateforme (la table ci-dessous est l'état de la passe précédente, gardé pour ce que l'interface en
attend ; ce qui y est dit des bibliothèques et des appels natifs relève de `presentation.md` 14.4 et
14.10, et l'emporte) :

| Système | Menu natif | Ce que le pont fait | Ce qui reste à vérifier ou à mesurer |
|---------|------------|---------------------|--------------------------------------|
| macOS | la barre de menus du système (`NSMenu` de l'application) | crée et met à jour les menus et rangées sur le fil principal ; le **menu de l'application** (À propos, Réglages, Masquer, Quitter) et les menus Fenêtre et Aide aux places que le système attend ; chaque rangée porte son équivalent clavier, et **l'accord d'une rangée du menu est servi par le menu** (la table des raccourcis le marque « servi par le système » pour qu'il ne parte pas deux fois) ; l'aide d'une rangée devient sa bulle du système | `[à vérifier]` : l'ordre dans lequel AppKit sert un équivalent clavier avant que la vue de winit reçoive la touche |
| Windows | **sous un en-tête à nous, la barre de menus de la fenêtre n'a plus de place native** (`presentation.md` 14.4) : la forme retenue suit sa question 13 (où se fondent les questions 3 et 10 de ce design) | celui de `presentation.md` 14.4 | la barre de menus de Win32, si la réponse la garde, ne suit pas le thème sombre par une interface documentée : le défaut est de la laisser claire (question 3, fondue) ; les menus de Win32 n'ont pas de bulle pour une rangée grisée : sa raison se lit par `ui.menu.get` ; les touches d'accès (Alt + lettre soulignée) sont à décider par `editeur.md` |
| Linux | le menu global du bureau là où il existe (KDE Plasma), selon la question 13 de `presentation.md` | celui de `presentation.md` 14.4 | **GNOME n'a pas de menu global** : sa question 13 (et 19) traite ce cas ; la capacité `[app_menu]` est dite bloquée tant qu'aucune voie n'est prise |
| iOS, iPadOS | menu du système d'iPadOS (barre de menus avec clavier, `UIMenuBuilder`) | même modèle | `[à vérifier]` ; P8 au plus tôt |
| Android, consoles | aucun menu d'application | — | sans objet |
| sans fenêtre | aucun | le modèle se lit et se joue par commandes (`ui.menu.get`, `ui.menu.choose`) | — |

**La bibliothèque des menus** (`muda`, et ses appels marqués `unsafe` pour un menu ouvert en un point)
est choisie et justifiée par `presentation.md` (14.6, 14.10, 14.11) ; ce design n'en dit rien de plus.

**L'en-tête des fenêtres de l'éditeur** (DEC-275 : « pour les window on gere nous meme le header je
veux pas la barre de header native idem que l'app principal »). **Chaque** fenêtre de l'éditeur, la
principale comprise (réglages, dialogue, fenêtre flottante, panneau détaché), est une fenêtre du
système **sans bande de titre du système**, dont l'en-tête est dessiné par nous avec l'apparence de
l'éditeur web, et qu'on déplace en tirant cet en-tête. La passe précédente gardait la barre de titre
du système sous Windows et Linux : c'était contraire à DEC-275, c'est retiré. Ce que fait ce socle :

- **une seule écriture de l'en-tête** : le genre `window.header` (un composé de `editeur.md`), le même
  pour toutes les fenêtres d'une plateforme (EX-15) ; sa hauteur est le jeton `ui.metric.<densité>.title_bar`
  (40 points en densité confortable, charte §2.7), qui sert donc à toutes les fenêtres de l'éditeur ;
- **des zones déclarées, une carte publiée** (accord, `presentation.md` 14.3 et 14.16 (4)) :
  `Interaction.window_part` dit qu'un élément est une zone que l'on tire (`Drag` : le titre, les vides
  de l'en-tête, la bande d'onglets d'un panneau détaché), un bouton réduire, agrandir ou fermer
  (`Minimize`, `Maximize`, `Close`), ou la zone qui ouvre le menu de la fenêtre (`SystemMenu`) ; un
  bouton, un onglet, un champ posés dans l'en-tête restent `Content`. **À chaque mise en page qui
  change ces zones** (et seulement alors : rien au repos), l'interface **publie** la carte de la
  fenêtre (`WindowPartMap`, une liste bornée de rectangles en pixels et de leur genre) dans sa case
  (`WindowPartWriter::publish`, qui remplit en place une des `system_ui.header.map_slots` cartes
  réservées à la création de la fenêtre : aucune allocation en régime établi, redimensionnement
  compris, `presentation.md` 14.3) ; elle en est **le seul écrivain**, le fil principal le seul lecteur,
  et c'est la couche du système qui la sert au système, au moment où il la demande (`presentation.md`
  14.3 : déplacer, agrandir au double clic selon la préférence de la personne, ouvrir le menu de la
  fenêtre, ancrer aux bords, et sous Windows 11 montrer les dispositions au survol du bouton agrandir,
  EX-16). Aucune commande n'écrit la carte (`system_ui.header.get` la lit) ; aucun état n'est réglé à
  chaque mouvement de souris (contre `EDT-F19`). Le trait `WindowPartSource` et sa fonction `part_at`
  des passes d'avant sont retirés : la carte découple le fil principal de la grille de choix. Une carte
  plus longue que `system_ui.header.zones_max` est refusée à la publication (la précédente reste) et
  l'interface le dit (`ui.header_map_too_long`) ;
- **les boutons de fenêtre** : sous macOS, ce sont ceux du système, posés par lui dans notre en-tête ;
  leur rectangle se lit par `window.get` (`system_buttons_px`) pour que notre mise en page les évite.
  **Sous Windows et sous Linux, qui les dessine dépend de la question 12 de `presentation.md`** (les
  vrais boutons de Windows à travers une zone transparente de notre image ; nos boutons à l'image de
  ceux du système ; nos boutons à l'image de l'éditeur web ; sous Linux, la boîte à outils du bureau,
  sa question 19) : là où nous les dessinons, c'est le genre `window.button`, dans l'ordre et avec la
  présence que règle le bureau, et sa zone est déclarée dans la carte, ce qui garde au système le sens
  de chaque bouton. Où va la barre de menus de Windows et de Linux sous un en-tête à nous est la
  question 13 de `presentation.md` (où les questions 3 et 10 de ce design se fondent) : ce design la
  suit, et si la réponse pose des mots de menu dans l'en-tête, il lui faut un rôle de plus, par
  amendement (la conformité l'a relevé).

Ce que l'en-tête place à côté du titre (projet, scène, lecture du moteur) est à `editeur.md`. Un jeu
en fenêtre garde le cadre du système par défaut ; un jeu en plein écran n'a pas d'en-tête. Essais
`header_map_published_only_on_change` (au repos, aucune publication ; un redimensionnement, au plus
une par image de l'interface), `window_header_drags_and_keeps_system_buttons` (une fois par plateforme
de bureau, avec la couche de `presentation.md`, qui tient aussi `window_part_map_never_reads_torn`).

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
Quand ce choix s'ouvre par-dessus le contenu (depuis un champ de fichier), il s'ouvre dans une
fenêtre du système sans bordure (§3.15.5, ligne 2), jamais dessiné flottant dans la fenêtre.
Un jeu n'ouvre pas de boîte de fichiers : ses parties enregistrées se choisissent dans ses propres
écrans.

**Ce que fait ce design : il demande, et garde l'action à jouer.** La boîte est à la couche du système
(`presentation.md` 14.6 et 14.7, demande 24 acceptée) : sa demande `FileDialogRequest`, ses commandes
`system_ui.file_dialog.create`, `.wait`, `.destroy`. **`ui.file_dialog.open` est retirée** (accord,
14.16 (2)). Quand un élément de l'interface ouvre une boîte (la rangée « Ouvrir… » d'un menu, un
bouton « Importer »), l'interface appelle `system_ui.file_dialog.create` (genre, fenêtre parente, titre
déjà dans la langue, filtres, dossier de départ, nom proposé) et garde, **par l'identifiant de la
demande**, l'action à jouer à la réponse (par exemple `project.open` avec le chemin) et **la session
qui l'a ouverte** (un mot) ; la boîte s'ouvre ; **l'image continue** (aucune attente sur le fil de
l'image, D13) ; la réponse revient comme un enregistrement de l'interface (`FilesChosen`, les chemins
dans son anneau de texte ; `FileDialogCancelled`), et l'étape joue l'action **sous la session qui a
ouvert la boîte** : son auteur, ses portées (§3.7, règle 2). Si la personne l'a ouverte (un menu, un
bouton), l'action joue sous la session de l'interface ; si une session l'a ouverte (un agent qui a
cliqué « Importer » par `ui.element.activate`), sous ses droits à elle, même si c'est une personne qui
a choisi le fichier : un agent ne gagne aucun droit par ce chemin. Essai
`file_dialog_reply_keeps_caller_author`. Un agent qui veut seulement un chemin appelle
`system_ui.file_dialog.create` et `.wait` lui-même ; aucune action de l'interface n'est alors jouée. Un
agent n'a pas besoin de la boîte pour ouvrir un projet : il appelle `project.open` avec un chemin.

**Comment la couche l'ouvre** (`presentation.md` 14.6, 14.7 ; ce design n'en décide rien) : sous macOS,
le panneau d'AppKit en feuille de la fenêtre, par `rfd` ; sous Windows, la boîte commune du système par
`rfd`, **sur le fil `t3dd-os-dialog` de la couche** (créé par l'ordonnanceur, une boîte à la fois par
parente) ; sous Linux, **le portail du bureau par `ashpd`, sans `libdbus-1`**, et `zenity` lancé comme
programme en repli. Les affirmations des passes d'avant (le fil propre de `rfd` sous Windows, `rfd` et
la bibliothèque D-Bus du système sous Linux « rangée » par analogie avec `libudev`) sont **retirées** :
étendre l'exception de licence de DEC-251 n'appartient pas à un agent, et la voie en Rust pur existe.
iPadOS, iOS et Android : le sélecteur de documents du système, plus tard (P8). Consoles et hôte sans
fenêtre : la capacité `[file_dialog]` est absente et dite ; un chemin se donne par commande.

**Aucune question au mainteneur sur ce point** : il a déjà tranché (ce que le système offre ne se
redessine pas) ; ce qui reste est technique et appartient à `presentation.md`.

