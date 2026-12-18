# trillion3d-interface — 8. Interface en jeu (GUI) … 8.4 Liaison avec le jeu
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

## 8. Interface en jeu (GUI)

L'éditeur crée des **interfaces de jeu** (HUD, menu principal, pause). Format, mise en page et rendu
sont ceux d'ADS « portés à l'identique ».

### 8.1 Modèle de données

Un fichier `.ui.json` (dossier `GUI/`), schéma zod publié (`gui.schema`, `UI_VERSION = 1`) :

```
UiDocument { version, mode: 'screen' | 'world', design: {width,height}, root: UiScreen, bindings[] }
```

- **Éléments** (`UiElementType`, 13) : `screen` (racine), `panel`, `stack`, `grid`, `scroll`, `spacer`,
  `text`, `image`, `button`, `progress`, `slider`, `input`, `checkbox`. Conteneurs (portent des enfants) :
  screen, panel, stack, grid, scroll, **button**. Feuilles : spacer, text, image, progress, slider, input,
  checkbox.
- **Base commune** : `id`, `name`, `visible`, `enabled`, `locked` (éditeur seulement), `place`,
  `style`, `interaction`.
- **Placement** (`UiPlacement`) : `anchor` et `pivot` (9 points : topLeft… bottomRight), `offset` (px,
  X → droite, Y ↓), `size` (largeur et hauteur chacune `fixed {px | percent}`, `auto` « selon son contenu », ou
  `stretch` « remplir le parent »), `min`/`max` (0 = aucune limite), `aspect` (largeur/hauteur, 0 = libre),
  `margin` (4 côtés, négatif permis), `grow` (part de l'espace libre d'une pile).
- **Style** : `background` (`none` | `color` | `image` + `fit`), `border` (`width`, `color`, `radius`), `opacity`,
  `padding`. **Texte** : `value`, `font` (polices fournies, embarquées à l'export), `size` (px de la
  fenêtre, ne suit pas l'écran, une ligne = 1,25 × taille), `weight` (les polices fournies n'ont qu'une
  graisse), `align`, `color`, `wrap`. **Image** : `assetId`, `fit` (`contain | cover | fill | none`),
  `tint`. **Pile** : `direction`, `gap` (8 par défaut), `align`, `justify` (`start | center | end | between | around`),
  `wrap`. **Grille** : `columns` (4), `gap`, `align`. **Défilement** : axe. **Jauge** :
  `value/min/max/fill/track` (défauts `#4aa3ff` / `#2a2a2a`). **Glissière** : `value/min/max/step`.
  **Saisie** : `value`, `placeholder`, `maxLength`, `secret`. **Case** : `checked`.
- **Interaction** : `action` (le mot reçu par `onUiAction`), `focusable`, `cursor`.
  `onClick` d'un bouton, **sans script** : `openScene` (avec trajet) ou `playSequence` (avec réglages et scène
  de fin), plus `closeInterface`.
- **Liaisons** (`UiBinding`) : `element`, `property` ∈ `value | visible | enabled`, `source` =
  composant d'entité (`entity.component.field`) ou **chemin de `game.state`** (point = niveau : `player.health`),
  `fallback`. Relues **à chaque image** en jeu.
- **Résolutions de composition** (`UiResolutionId`) : `desktopHd` 1920×1080 (défaut, `DESIGN_RESOLUTION`),
  `desktop720` 1280×720, `phonePortrait` 390×844, `phoneLandscape` 844×390, `free`. C'est une **référence
  d'édition**, jamais un facteur : en jeu l'interface est résolue contre la fenêtre réelle, les ancres
  absorbent la différence.
- **Modèles** : `empty` (défaut), `hud`, `mainMenu`, `pause`, `mainMenuControls`, `pauseControls` ; la bibliothèque en
  propose 85.

### 8.2 Mise en page

Un **solveur pur** (`runtime/ui/uiLayout.ts` : `layoutOf(root, viewport, measure)`) rend les boîtes de
chaque élément sans toucher au DOM ; tout rendu pose ces boîtes sans en calculer. Règles : un élément est
**accroché librement** (ancre du parent + pivot de lui-même + décalage ; les deux sont nécessaires pour qu'un badge garde
son bord droit en grandissant) sauf dans une **pile** (ligne ou colonne ; `grow` partage ce qui reste après les
fixes ; semantique flexbox) ou une **grille** (cases égales) qui placent leurs enfants (alors ancre/pivot/
décalage sont sans effet et grisés avec une explication). `padding` retire de la place intérieure ; `margin`
d'abord. La mesure du texte est injectée (`canvasUiMeasure`). Sélection sous le pointeur par `pickAt`
(`uiPick`), jamais par le DOM.

### 8.3 Éditeur d'interface (mode GUI)

- Onglet ouvert par double-clic sur un `.ui.json` ou **Nouveau › interface** depuis un modèle.
- **Colonne d'outils à gauche** (`GUI_TOOLS`) : Ajouter (modes : un par type d'élément, icônes
  `mdiRectangleOutline`, `mdiViewAgendaOutline`, `mdiGrid`…), Dupliquer, Grouper, Supprimer, Verrouiller
  (séparé), Résolution (modes : les cinq).
- **Page** (`GuiStage`) : fond `panel`, damier de transparence `repeating-conic-gradient(chassis/panel)` de 16 px,
  clic = sélectionner (⇧/⌘ comme l'Outliner), glisser = déplacer un élément libre, molette = défiler, ⌘ + molette ou
  pincement = zoom (écouteur natif non passif), barre de zoom en bas à droite (⌘= ⌘- ⌘0 ⌘1), cadre de
  sélection (`GuiSelectionFrame`). L'éditeur est dessiné en `dir="ltr"` même en arabe.
- **Outliner** montre l'arbre de l'interface (glisser pour ranger, œil pour cacher, cadenas) ; **Détails**
  montre ses sections : Élément, Placement, Limites de taille, Style, Interaction, propriétés propres au type,
  **Liaisons** ; sans sélection : « Interface » (résolution, « Ouverte au départ »). Champs : Nom, Visible, Actif,
  Verrouillé, Ancre, Pivot, Décalage (px), Largeur, Hauteur (sélecteur d'unité Pixels / Pourcentage du parent /
  Selon son contenu / Remplir le parent), Taille min/max, Proportions, Marge (H D B G), Part de l'espace, Fond,
  Bordure, Arrondi, Opacité, Marge int., Action, Curseur, Texte, Police, Taille, Graisse, Alignement…,
  Clé de `game.state`. Ce sont les règles du § 3 : chaque champ a une bulle qui explique, les dépendances
  sont grisées avec la raison (`gui.needs.*` : « Sans effet à taille fixe : mettez d'abord Largeur ou Hauteur sur
  Selon son contenu »).
- Historique **par interface**, à part de celui de la scène ; ⌘Z/⇧⌘Z, ⌘S, ⌘D, Suppr.

### 8.4 Liaison avec le jeu

`runtime/ui/guiLayer.ts` : en jeu (et dans le jeu exporté), charge toutes les interfaces, **ouvre celles de la
scène** (`settings.gui`, sinon celles du projet, panneau Mode de jeu), et se **superpose à la vue** (calque DOM à
plat, `pointer-events` géré). La dernière ouverte est au-dessus. Les gestes passent par `pickAt` ; un menu
(interface qui contient quelque chose à presser) prend le pointeur au jeu ; un champ focalisé prend le clavier
jusqu'à Échap, Tab ou un appui ailleurs. Évènements `UiOpened`, `UiClosed`, `UiAction` et crochet `onUiAction` ;
API de script `game.ui.open('PauseMenu')`, `game.ui.close`, `game.ui.set`. Valeurs vivantes
(`UiValues`) gardées quand l'interface est fermée. L'export ajoute `game/gui.json` (liste) et `fonts/`.
Map Check (`level.check`, panneau Problèmes) lit les clics (un clic qui ne nomme rien = avertissement, une
scène introuvable = erreur).

---

