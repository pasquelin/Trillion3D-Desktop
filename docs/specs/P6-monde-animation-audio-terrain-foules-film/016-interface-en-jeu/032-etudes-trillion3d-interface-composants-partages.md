# trillion3d-interface — 4. Composants partagés … 4.15 Autres
Index : [trillion3d-interface.md](028-etudes-trillion3d-interface.md)

## 4. Composants partagés

Inventaire. Pour chacun : apparence (valeurs) et comportement. Les noms sont ceux de
`src/components/`.

### 4.1 Boutons

- **`Button`** (`Button.tsx`) : hauteur `--sc-control`, `px-3` (12), texte 12 px medium, rayon 6, pas
  de bordure, transition 120 ms. Variante `neutral` (défaut) : fond `surface`, texte `text`, survol
  `elevated`. Variante `primary` : fond `accent`, texte `accent-content`, survol `accent-hover`.
  Refusé : `aria-disabled`, `opacity-40`, curseur interdit, clic et touches bloqués, **le fond
  de survol ne change pas**, la bulle reste ouverte.
- **`ToolButton`** (`ToolButton.tsx`) : bouton carré à icône. Trois hôtes : `bar` (28 px, glyphe
  16), `header` (28 px, glyphe 14), `row` (20 px, glyphe 14, dans une ligne de liste). Fond
  transparent, texte `muted`, survol fond `elevated` + texte `text` ; **actif** (`active`) fond
  `elevated` + texte `text` ; **accentué** (`accented`) fond `accent` + texte `accent-content` ; un `tone`
  (statut) colore le glyphe. Toujours un `label`, une `description`, un `tooltip` (placement) et le
  raccourci affiché dans la bulle. `acts` : action sans état (pas enfoncé).
- **`MenuButton`**, **`WindowButton`**, **`WindowIconButton`** : variantes pour menus et fenêtres,
  mêmes règles de grisé que `Button`.
- **Bouton « Créer »** du rail (`RailNewButton`) : le seul en `--color-create` (vert).
- **Lien** (`INLINE_LINK`) : `accent-ink`, souligné, sans fond.
- Bouton de barre de titre (`TITLE_BAR_GHOST`) : transparent, `muted`, survol `elevated/60` + `text`.
- **Statut** (`STATUS_BUTTON`) : hauteur `--sc-control` centré dans la barre d'état (marge négative
  de gouttière), survol `text`.

### 4.2 Champs de saisie

- **`Input`/`TextField`** : daisyUI `input input-sm w-full min-w-0` ; hauteur = `--sc-control`
  (via `--size-field = control/8`), rayon 4, bordure 1 px, fond `surface`. Taille de texte forcée
  à l'échelle du studio (`--font-size-min: text-tiny`).
- **`TextArea`**, **`SearchField`**, **`WindowSearch`** : même famille.
- **`FIELD`** (constante) : `bg-surface border-border text-text h-(--sc-control) rounded-sm border px-2`.
- **`ColorField`/`ColorSwatch`** : pastille `input[type=color]` large de 32 px (`w-8`), hauteur
  contrôle, bordure 1 px, `p-0.5`, rayon 4 (intérieur 2), survol de bordure `accent` ; lecture hex
  en mono 10 px capitales (`COLOR_READOUT`).
- **`Select`/`SelectField`** : daisyUI `select select-sm`, flèche `mdiChevronDown` 12 px `muted`
  posée à `end-3` ; liste native des choix qui ne sont pas des fichiers ; options regroupables.
- **`Checkbox`**, **`Radio`**, **`Toggle`** : daisyUI `-sm` ; case de `--sc-tick` (16/14 px).
  `ToggleField` : libellé + interrupteur, interrupteur à la fin.
- **`VectorField`** : une ligne de N `NumberField` en grille `repeat(N, minmax(0, 1fr))`, `gap 8`,
  bande d'axe de 2 px ; optionnellement un **cadenas** (`mdiLock` / `mdiLockOpenVariantOutline`) qui
  verrouille les proportions ; ligne « empilée » possible.
- **`SpanField`** : un intervalle sur une ligne, « de [256] m à [512] m », bout sans fin = mot grisé.
- **`CurveField`**, **`RangeField`**, **`JsonField`**, **`DynamicForm`** : champs composés.

### 4.3 Champ numérique (`NumberField`) — le composant le plus caractéristique

- Un champ texte `role="spinbutton"`, aspect d'`Input`, curseur **`ew-resize`** au repos,
  `text` au focus.
- **On glisse sur le champ lui-même, pas sur son libellé** (décision d'auteur du 6 novembre 2026).
  Seuil de 4 px avant que le glisser commence (sous ce seuil, un clic place le caret). Débit :
  `step × distance en px` ; **Maj = × 10** (changer de touche en cours de glisser rebase la valeur).
- Clavier : flèches ↑/↓ = ± `step` (0,1 par défaut). Taper une valeur l'émet à chaque frappe non
  vide ; les bornes (`min`/`max`) et le pas s'appliquent (sauf `exactTyping`).
- Décimale locale (`formatDecimal`/`parseDecimal` : virgule en français). Nombres écrits avec leur
  unité dans le libellé (« Position (m) ») ; un angle en radians est montré et pris en degrés.
- États : `mixed` (valeurs multiples), `unset` (aucune valeur), `follows` (valeur héritée en
  `muted`), `disabled` (grisé), `axis` (bande colorée).
- Un geste commence au premier pixel de glisser (`onGestureStart`) et finit au relâcher
  (`onGestureEnd`) ; tous les pas sont **un** pas d'annulation.

### 4.4 Sections (`PropertySection`, `PropertySectionHead`)

- **Titre** : bouton pleine largeur de hauteur `--sc-control`, `gap 8`, chevron (`mdiChevronDown`
  ouvert / `mdiChevronRight` fermé, 14 px), texte **11 px medium capitales `tracking-wide`**, couleur
  `text`, `px-2`, fond transparent. Bulle « Replier » / « Déplier ».
- **Corps** (`PROPERTY_BODY`) : `flex-col gap-2 px-2 pt-1 pb-2`. Une section **imbriquée** n'ajoute
  aucun retrait (alignement sur la section parente à toute profondeur).
- **Séparation** : `border-b` entre deux sections (pas après la dernière) ; variante `plate` :
  fond `panel`, rayon 6, bordure.
- **Options** : `description` (aide sous le titre), `actions` (boutons dans le titre), `aside`
  (courte valeur au bout du titre, « 100 m », visible repliée), `enable` (**interrupteur dans la ligne
  de titre**, visible plié ou non ; un clic l'allume sans plier ni déplier ; ses lignes ne s'affichent
  que s'il est allumé ; une section dépliée et éteinte dit pourquoi elle est vide, en ligne d'aide).
- `defaultOpen` (vrai par défaut).

### 4.5 Curseur (`SliderField`, `Slider*`)

Rail `bg-surface`, hauteur `--sc-slider-rail` (4 px), arrondi complet ; partie pleine `bg-accent`
jusqu'au pouce ; pouce rond `--sc-slider-thumb` (14 px) `accent`, sans bordure. Chaque curseur est
accompagné d'une **lecture numérique** de 56 px à droite (tapable). Le natif du navigateur est
écarté (`slider-handle` + rail dessiné à part) pour qu'un jeu de valeurs serve tous les curseurs.
Un champ numérique borné a un curseur tant que `(max − min) / step` reste sous un seuil ; au-delà,
c'est un champ numérique tapé (`schemaControl.ts`).

### 4.6 Sélecteurs et chips

- **`Chip`/`chipSkin`** : bouton de filtre : hauteur contrôle, `px-2`, 12 px, rayon 4, sans bordure ;
  actif = fond `elevated` + `text` ; inactif = transparent, `muted`, survol `text`.
- **`Tag`/`WindowTag`** : étiquette `surface`, 11 px, `px-2 py-1`, rayon 4, texte `muted` ou teinté.
- **`ValueGrid`** : menu de valeurs numériques en grille de 4 colonnes de 11 `ch` (pas d'aimantation,
  divisions, vitesses de vol).
- **`ViewSwitch`** : bascule Icônes / Liste. **`ToggleMenu`**, **`TitleBarSelect`**.

### 4.7 Arbres et listes

- **`Tree`/`TreeView`** (virtualisé) : lignes `ROW_LINE` (`h-full px-1`), rayon 4, **sélection =
  fond `accent-soft`, pas de survol** sur une ligne de liste (un défaut corrigé : « a list that
  quietly took a hover back »). `RowChevron` de 12 px de large (`w-3`), indent `--sc-indent` (12 px) par
  niveau. Colonnes de fin (`TreeColumns` : Nom, Type, Taille, Modifié, Dossier, Sorte,
  Identifiant) sous une tête qui trie (clic = croissant, 2e clic = décroissant, 3e = ordre
  d'origine pour l'Outliner) ; la tête reste hors du défilement et garde la gouttière de la liste ;
  une liste étroite lâche des colonnes dans un ordre fixe (Modifié, Dossier, Type, Taille ; le nom
  reste).
- **`Row`** : média (icône 14 px teintée ou vignette carrée = hauteur de ligne − 2 × 4 px), titre 12
  px (`text`, `truncate`), suffixe mono `muted`, sous-titre optionnel (`muted`, remonte à `text` quand la
  ligne est choisie car `muted` sur `accent-soft` ne tient que 3,25:1), actions de fin ; `muted`
  (barré `line-through` pour « masqué »), `quiet`, `clip: 'start'` pour un chemin. Titre tronqué =
  bulle au survol.
- **Clavier d'une liste** : flèches, Entrée (ouvrir), F2 (renommer), Suppr, ⌘A, ⌘D.
- **`Collection`** : grille ou liste de vignettes ; taille de vignette réglable de 64 px à
  `THUMBNAIL_SIZE` ; `CollectionBar` en tête.
- **`Table`** : tableau avec marge de cellule, ligne choisissable (`rowSkin`), `TableCell`.
- **`Crumbs`/`FolderCrumbs`** : fil d'Ariane, chaque élément est un bouton souligné au survol.
- **`GreyedGroup`** : groupe en attente (vignette + boutons) : `aria-disabled`, dépôt refusé.

### 4.8 Onglets de documents (Dockview)

Bande de hauteur `--sc-tab` (40) sur `panel`, `padding-left: --sc-gutter`. **Seul l'onglet visible a
un fond** : `elevated` dans le groupe actif, `surface` dans un groupe inactif ; les autres sont
transparents. Texte `text` pour l'actif, `muted` sinon, 12 px. Onglet : flex, **rayon 6**, **marge `6px 2px`**,
`padding 0 4px` ; survol fond `surface`. Bouton de fermeture : disque de 18 px (`rounded-full`),
visible… au survol seulement (« une zone permanente concurrence le nom de l'onglet ») ; survol du disque :
fond `elevated`. Cible de dépôt : fond `rgb(53 116 240 / 0.18)`, bordure `accent`. Onglet **flottant** :
fenêtre de bordure 1 px `border`, rayon 10, ombre flottante, tête `chassis` ; seul dans son groupe,
l'onglet est le titre et déplace la fenêtre ; renommage possible dans le titre. Un point `●`
signale un document non enregistré. Menu de l'onglet (clic droit), débordement (`DocumentOverflow`).

### 4.9 Champ de fichier (`AssetField`)

Ligne de propriété standard dont le contrôle est : **aperçu** du fichier (vignette, ou glyphe de sa
sorte `KIND_ICON`) → **nom** tel que le Navigateur de contenu l'écrit (un modèle compilé = « Hero »,
pas `manifest.json`) → ▾. Puis boutons de fin : **←** (prend le fichier sélectionné dans le
Navigateur), **🔍** (le montre dans le Navigateur), **↗** (l'ouvre dans un onglet), **↺**. Toujours
dessinés, grisés avec leur raison. Vide : « Aucun » ou le mot de l'hôte ; fichier disparu :
« Nom (introuvable) », jamais remplacé en silence. Un appui ouvre une liste avec **recherche active**
en tête ; ordre : fichiers utilisés par la scène, derniers choisis, autres ; ↑ ↓ Entrée Échap ; liste
virtualisée ; au pied les créations propres au champ et « Parcourir… » (fenêtre `AssetPicker` :
dossiers en colonne, recherche, sortes, vignettes/liste, double-clic pour choisir). Dépôt depuis le
Navigateur ; double-clic sur l'aperçu = ouvre ; clic droit = mêmes commandes ; vignette agrandie au
survol.

### 4.10 Menus, menus contextuels, volets

- **`MENU_SURFACE`** : `border-border bg-surface flex-col gap-0.5 rounded-lg(10) border p-1` ;
  `MENU_RAISED` ajoute `shadow-floating` ; `MENU_FLOATING` `fixed z-70`. Largeur min d'un menu
  contextuel 176 px (`min-w-44`).
- **`MenuRow`** : bouton `h --sc-control`, `px-2`, `gap-2`, rayon 6, 11 px. De gauche à droite :
  **colonne coche** (14 px, `mdiCheck` 12), **colonne icône** (14 px, glyphe 14 teinté), libellé,
  **raccourci** (à droite), note. **Survol = fond `accent` plein, texte `accent-content`** (y compris
  l'icône) ; le focus clavier fait pareil ; désactivée : `opacity-40`, pas de survol. Rôles
  `menuitem`/`menuitemradio` (un-parmi)/`menuitemcheckbox` (marche/arrêt). Une colonne (coche ou
  icône) **se ferme dans un menu où aucune ligne ne l'utilise** (par menu, jamais par ligne, car des
  libellés qui entrent et sortent sont illisibles). Chaque ligne de menu **a une bulle** (`menus.test.ts`).
- **`MenuHeading`** (titre de groupe), **`Separator`** (`bg-border`, 1 px ; vertical `mx-1 h-4 w-px`,
  horizontal `my-1 h-px w-4/5`), **`SubmenuRow`** (un niveau de sous-menu seulement).
- **`Flyout`** : volet posé sous / sur / à côté d'un élément (`under`, `below`, `below-left`, `above`,
  `right`) ; s'ouvre de l'autre côté quand la place manque ; hauteur bornée à la place restante,
  défile au lieu de sortir de la fenêtre ; empilement géré (`flyoutStack`).
- **`ContextMenu`** : mêmes surfaces ; **`StatusFlyout`** (`max-h-80 w-80`) pour la barre d'état.
- **`FLYOUT_FORM`** : formulaire dans un menu de barre (`gap-2 p-1 pe-2`).

### 4.11 Barres d'outils (`Toolbar`)

`bg-surface`, bordure 1 px, rayon 10, `p-1`, `gap-0.5`, ombre « furniture », verticale ou horizontale ;
élément = `ToolbarTool` (`ToolButton` `bar`, 28 px) ; **séparateur** (`separatorBefore`) entre
familles. Un outil peut porter des **modes** (un sous-menu de variantes) ; l'outil armé est
`active`. La barre est une **donnée** (`ToolbarItem` : `id`, `labelKey`, `descriptionKey`, `icon`,
`acts`, `modes`, `pressed`, `separatorBefore`) ; plusieurs registres (viewport, GUI, image) alimentent
le même composant. Position dans un volet : `PANE_TOOLBAR` `absolute top-2 start-2` ; colonne
(`PANE_TOOLBAR_COLUMN`, 80 % de la largeur de bouton par séparateur) ; barre « d'à côté »
(`PANE_TOOLBAR_ASIDE`) calée après la colonne d'outils ; pied (`bottom-2`).

### 4.12 Boîtes de dialogue (`ModalWindow`, `WindowShell`)

Fenêtres modales dessinées avec daisyUI : fond `chassis`, texte `base-content`, bordure `base-300`,
**rayon 10**, `shadow-2xl`, **redimensionnables** (`resize`), maximisables, taille min/défaut par
fenêtre (`WindowSize`). Barre de titre de `--sc-title-bar` (40 px) ; piège de focus (Tab cycle), le
focus revient à l'ouvrant à la fermeture. Gabarit à deux colonnes : navigation `w-56`, `border-e`, `p-2`,
`gap 2` (`WindowNav`) et contenu `px-6 py-4`. Ligne de réglage (`WINDOW_ROW`) : `border-b py-3`, `gap 2`.
Libellés de groupe : `base-content/70` 11 px capitales. Légende : `base-content/70` 12 px, max `lg`. Un choix
de fenêtre (`windowChoice`) : actif = `bg-primary text-primary-content`, sinon survol `base-200`.
Dialogues de confirmation (`Dialog.tsx`, `dialogStore`) : titre, message, bouton de confirmation
(ex. « Éteindre le module ? » avec la liste de ce qui l'utilise). Fenêtres principales : Réglages,
Modules, Raccourcis, Nouveau document, Licences, Informations d'un fichier, Renommage en masse,
Import ZIP, `AssetPicker`.

### 4.13 Notifications et progression

- **`Toast`** : `MENU_RAISED` (surface + bordure + ombre flottante) en rangée : icône 14 px teintée
  par statut (`muted | accent | success | warning | danger`, via `TONE_TEXT`, qui n'emploie que
  l'encre, jamais le remplissage), contenu, `ToolButton` ✕ en variante `header`. Empilés
  (`ToastStack`, `ActivityToasts`). Les erreurs de fichier importé passent par une notification.
- **`ProgressBar`** : rail `surface`, h 4 px, rayon 4, remplissage `accent`, `transition width`.
  `ProgressRow`, `ImportProgressRow`, `StatusProgressFace`, **`Spinner`**.
- **Barre d'état** : points d'accès à l'activité, aux tâches, aux travaux de compilation (peuvent
  durer une demi-heure), à l'état du pont MCP.
- **Journal de sortie** : messages de l'éditeur, des scripts et des IA ; niveaux (`warn`, erreur) ; l'IA
  y a son activité propre.

### 4.14 Bulles (`TooltipHost`)

Une seule bulle globale (react-tooltip, `id = sc-tooltip`) pour tout le studio. **Délai
d'ouverture 1000 ms**, fermeture immédiate, `offset 8`, **sans flèche**, `clickable` (le pointeur peut
traverser l'écart de 8 px, 100 ms de grâce, WCAG 1.4.13), se ferme à Échap, au défilement, et dès que
la souris atteint un autre élément à bulle. Apparence : `bg-surface`, bordure 1 px `border`, rayon 6,
`px-2 py-1`, 11 px `text`, largeur max 42 ch, `break-words`, ombre flottante, opacité 1 (jamais
translucide : la bordure se noierait). Placements `TIP_TOP/RIGHT/LEFT/BOTTOM` (un champ de ligne :
gauche ; ligne de menu : droite ; barre horizontale : haut ; barre verticale : droite). La bulle d'un
bouton d'icône est **le seul nom à l'écran** ; elle contient le nom, une description qui **explique**,
et le raccourci. Les bulles des contrôles grisés disent pourquoi (`tipOf`).

### 4.15 Autres

`EmptyState` (§ 3.1) ; `Failure`, `WindowFailure`, `ErrorBoundary` ; `QuietNote`, `WindowNote` ;
`Readout`/`CanvasReadout`/`ZoomBar` (barre de zoom d'un canevas avec ⌘= ⌘- ⌘0 ⌘1) ; `MonitorFrame` ;
`AssetBadge`, `MediaTile`, `IconTile`, `LoadableImage` (vignette qui se charge) ; `InlineRename`
(renommage sur place, caret placé) ; `DraftNameField`, `UnsavedName` ; `PropertyClipboard`
(copier-coller d'un réglage) ; `VisibilityToggle` (œil) ; `FoldRule`.

---

