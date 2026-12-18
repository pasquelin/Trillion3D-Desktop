# trillion3d-interface — 2. Charte visuelle … 2.10 Densité visuelle, impression d'ensemble
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

## 2. Charte visuelle

Tout est en jetons dans `src/styles/index-foundation.css` (`@theme`), restatés pour le clair dans
`index-components.css`. **Aucune valeur hexadécimale ne doit vivre ailleurs** : règle du dépôt,
vérifiée par des tests (`design/tokens.test.ts`, `domainTokens.test.ts`) qui mesurent les contrastes
WCAG.

### 2.1 Couleurs de surface

| Jeton | Sombre | Clair | Rôle |
|---|---|---|---|
| `--color-chassis` | `#2b2d30` | `#dcdde1` | fond de l'application, « gouttière » entre panneaux, barre de titre |
| `--color-panel` | `#191a1c` | `#ffffff` | surface d'un panneau, corps d'onglet, fond des listes |
| `--color-surface` | `#202124` | `#f5f6f8` | champs, barres d'outils, menus, bulles, cartes ; panneau « un cran au-dessus » |
| `--color-elevated` | `#3c3f44` | `#e4e6ea` | survol d'un bouton d'outil, état enfoncé, onglet actif, filet de dialogue |
| `--color-border` | `#34363a` | `#c9cbd1` | bordures et filets |

Note : le thème daisyUI sombre met son « diviseur » (`base-300`) à `#3c3f44` (= `elevated`), parce que les
fenêtres reposent directement sur le châssis où `#34363a` ne se voyait pas (ratio 1,000).

Surfaces propres au contenu :

| Jeton | Sombre | Clair | Rôle |
|---|---|---|---|
| `--color-viewport` | `#33363b` | `#babdc4` | fond du viewport 3D : **plus clair** que les panneaux en sombre, **plus sombre** en clair (un espace de travail, pas un panneau) |
| `--color-viewport-line` | `#494d54` | `#9aa0a8` | grille du viewport |
| `--color-monitor` | `#000000` | `#000000` | moniteur de séquence, plein écran : toujours noir |
| `--color-mesh` | `#868a91` | `#6b7078` | géométrie sans texture |
| `--color-foliage` | `#6fb79b` | `#3f8a71` | cimes des arbres de l'accueil |
| `--color-scrim` | `#00000099` | `#0000004d` | voile sur ce qu'un recadrage jette |
| `--color-scrim-deep` | `#191a1ccc` | `#ffffffcc` | fond d'une conversation modale (le studio « enfoncé » derrière) |

### 2.2 Texte

| Jeton | Sombre | Clair |
|---|---|---|
| `--color-text` | `#dfe1e5` | `#1f2124` |
| `--color-muted` | `#91959b` | `#5d6168` |
| `--color-accent-ink` (accent écrit comme du texte) | `#6193f3` | `#2a5dc0` |

`muted` est relevé pour tenir 4,5:1 sur le châssis. Les libellés de champ, aides, suffixes de
ligne, sous-titres, icônes inactives sont `muted` ; ce qui est actif ou survolé passe à `text`.

### 2.3 Accent et états

| Jeton | Sombre | Clair | Usage |
|---|---|---|---|
| `--color-accent` | `#346ef2` | `#346ef2` | remplissage : bouton principal, rail actif, rail de curseur, contour de sélection 3D, filet d'insertion |
| `--color-accent-content` | `#ffffff` | `#ffffff` | texte sur l'accent |
| `--color-accent-hover` | `#2a58c2` | `#2a58c2` | survol d'un bouton principal (opaque) |
| `--color-accent-soft` | accent à 55 % | accent à 22 % | **ligne choisie** dans une liste, surlignage de recherche |
| `--color-accent-veil` | accent à 35 % | idem | voile sur du contenu qui doit rester lisible |
| `--color-danger` / daisy `error` | `#ff715b` | `#b72e27` | erreurs, refus de dépôt, texte d'alerte |
| `--color-warning` | `#e0a350` | `#885606` | avertissements, point « non enregistré » |
| daisy `success` | `#57a773` | `#296e46` | succès |
| daisy `info` | `#346ef2` | `#346ef2` | = accent |
| `--color-create` | `#12b600` | `#0b7100` | **le seul bouton qui crée** (le « + » du rail) ; hover `#0e9200` / `#095a00` ; texte dessus `#12180f` / `#ffffff` |

L'accent est **calibré** : `#346ef2` est assombri depuis `#3574f0` pour que le blanc dessus atteigne
4,508:1 tout en tenant 3:1 comme ligne (anneau de dépôt de la barre de titre). Le commentaire dit
la fenêtre étroite : le blanc exige une luminance ≤ 0,1833, l'accent-trait ≥ 0,1781. Un accent choisi
par l'utilisateur recalcule `accent-ink`, `accent-content` et `accent-hover` (`useAppearance`,
`inkFor`, `contentFor`, `hoverFor`).

Sélection : une ligne choisie est `accent-soft`, **jamais** un second bleu opaque. Un menu ou une
ligne de menu survolée est `accent` plein avec texte `accent-content`.

### 2.4 Teintes de domaine (glyphes seulement)

Une teinte par sorte de fichier, portée **par les icônes uniquement, jamais par un mot** (contrainte
de contraste WCAG 1.4.1 : la forme porte, la couleur renforce). Toutes à ≥ 57° de la teinte de
l'accent (222°) pour qu'une icône bleue ne dise pas « choisi ».

| Sorte | Sombre | Clair |
|---|---|---|
| image | `#de8cbb` | `#c42381` |
| vidéo | `#de928a` | `#c83124` |
| 3D / scène | `#ca9f47` | `#896419` |
| code | `#88b334` | `#557414` |
| audio | `#37be37` | `#167b16` |
| ciels | `#36b998` | `#157860` |
| matières | `#cb8fde` | `#a925d5` |
| modèle | `#ffb776` | `#723805` |
| interface (GUI) | `#6fecfa` | `#277296` |
| contrôles | `#65a7fd` | `#0d46b4` |
| animation | `#91f6a1` | `#12522c` |
| feuillage | `#42dbb1` | `#06372a` |
| effets | `#ffbed5` | `#921b4d` |
| données | `#a2bcd5` | `#414e67` |
| séquences | `#d4b4fd` | `#2c0066` |

### 2.5 Axes, séries, outils de dessin

- Axes X/Y/Z, **même valeur dans les deux thèmes** : `#e03131`, `#2b8a3e`, `#1971c2`. Dans les champs
  vectoriels, l'axe est une **bande de 2 px au début du champ** (`border-s-2 border-s-axis-*`) ;
  la lettre reste écrite à côté (la couleur seule n'identifie rien).
- Poignées 3D (gizmo, `engine/gizmoLook.ts`) : axes `0xff0000`, `0x00ff00`, `0x0000ff` (rouge/vert/bleu
  purs), poignée active et survolée **jaune** `0xffff00`, centre `0xe6e8ee` ; tiges fines (épaisseur
  0,55 du moteur), flèches des deux côtés d'un axe, carrés de plan aussi en mise à l'échelle.
- Contour de sélection 3D : couleur `#346ef2`, épaisseur 2 (`engine/viewport.ts`).
- Fourmis marchantes (rectangle de sélection, recadrage) : blanc `#ffffff` sous noir `#000000`
  pointillé 4/4, 0,6 s par cycle, identiques dans les deux thèmes (elles traversent le document).
- Grille de pixels `#8080808c`. Pastille de commentaire teinte 265 (oklch). Meters audio `#4caf72`
  / `#2f7d4f` ; clip audio `#264a31` / `#d5ecdb`.

### 2.6 Typographie

- **Polices** : aucune police web n'est livrée. Sans-serif `system-ui, -apple-system, sans-serif`,
  mono `ui-monospace, 'SF Mono', Menlo, monospace` (valeurs, extensions de fichier, suffixes de
  ligne, lectures de couleur hexadécimale, graduations de règle, chiffres de temps).
- **Échelle** (px × `--sc-font-scale`, réglage utilisateur de 0,85 à 1,4 par pas de 0,05) :

| Jeton | px | Emploi |
|---|---:|---|
| `text-micro` | 9 | — |
| `text-mini` | 10 | lectures du viewport, valeurs hex, axes, titre de bloc d'accueil, lecture de coin |
| `text-tiny` | 11 | **libellé de champ**, ligne de menu, titre de section (capitales), aide, bulle, barre d'état |
| `text-xs` | 12 | **titre de ligne** (arbres, listes), bouton, nom de champ, onglets, `Chip` |
| `text-body` | 13 | texte par défaut du corps, titre de panneau |
| `text-sm` | 14 | — |
| `text-base` | 16 | — |
| `text-lg` | 18 | — |

  Les gabarits (hauteur de contrôle, glyphes) restent en pixels et **ne suivent pas** l'échelle de
  texte : une cible garde sa taille quelle que soit la taille des lettres.
- **Graisses** : normal 400 par défaut ; `font-medium` (500) pour titres de section, noms de
  champ, boutons ; 600 pour le titre d'un en-tête de panneau (`.pnl-header__title`) et pour les
  titres de blocs d'accueil ; pas de gras au-delà.
- **Capitales** : seulement pour les titres de section (`uppercase tracking-wide`, 11 px, medium),
  les libellés de groupe (`PANEL_GROUP_LABEL` : muted 11 px, capitales, interlettrage large), les
  blocs d'accueil (10 px, semibold, `tracking-wider`). La marque a `--tracking-mark: 0.2em`.
- Nombres : `tabular-nums` dans les lectures qui changent (FPS, axes, pourcentage de progression).
- Troncature : `truncate` partout ; pour un chemin, `truncate-start` (ellipse au début, astuce
  `direction: rtl`) afin que le nom du fichier reste visible. Les noms tronqués donnent leur titre
  complet au survol.
- `body { user-select: none }` : aucun texte de chrome ne se sélectionne.

### 2.7 Espacements, gabarits, densité

Deux densités, `data-density` = `comfortable` (défaut) ou `compact` :

| Gabarit | Confort | Compact | Rôle |
|---|---:|---:|---|
| `--sc-control` | 28 | 24 | hauteur d'un contrôle, d'une ligne de propriété, d'un bouton de barre |
| `--sc-tick` | 16 | 14 | case à cocher, radio |
| `--sc-control-inline` | 20 | 18 | bouton dans une ligne de liste (œil, cadenas) |
| `--sc-gutter` | 6 | 4 | gouttière du châssis, poignées de redimensionnement |
| `--sc-indent` | 12 | 8 | un cran d'indentation d'arbre (= 2 × gouttière) |
| `--sc-header` | 40 | 28 | ligne de titre de panneau |
| `--sc-tab` | 40 | 32 | bande d'onglets (la pastille a 6 px d'air au-dessus et dessous) |
| `--sc-title-bar` | 40 | 40 | barre de titre de fenêtre |
| `--sc-rail` | 48 | 42 | largeur d'un rail ; `--sc-rail-button` 36 / 32 ; `--sc-rail-inset` 14 |
| `--sc-row-stacked` | 36 | 32 | ligne nom + sous-titre |
| `--sc-row-filled` | 44 | 38 | ligne dont le fond « reste » (projet ouvert sur l'accueil) |
| `--sc-row-media` | 48 | 42 | ligne à vignette (étagère d'assets) |
| `--sc-row-pad` | 4 | 4 | marge autour d'une vignette dans une ligne |
| `--sc-slider-rail` / `--sc-slider-thumb` | 4 / 14 | 3 / 12 | rail et pouce de curseur |
| `--sc-track-header` | 140 | 120 | colonne d'en-têtes de pistes |
| `--sc-label-share` / `--sc-label-max` | 30 % / 200 | 30 % / 180 | colonne de libellés d'une ligne de propriété |
| `--sc-tooltip` | 42ch | idem | largeur max d'une bulle (en `ch`, suit l'échelle de texte) |

Hauteurs de ligne de liste (`LIST_ROW_HEIGHT` etc., constantes pour le virtualiseur) : 28, 36, 44, 48.
Échelle d'écarts Tailwind en usage : `gap-0.5` (2) dans un menu, `gap-1.5` (6), `gap-2` (8, standard),
`p-1` (4) dans un menu ou une barre d'outils, `p-2` (8) = `PANEL_INSET`, `p-2.5` (10) dans un bloc de
champs, `p-3` (12) dans un bloc d'accueil. **Marges latérales de barre : 8 px.**

### 2.8 Rayons, bordures, ombres

- Rayons : `--radius-sc-sm` **4**, `--radius-sc-md` **6**, `--radius-sc-lg` **10**. Surface de panneau
  `lg` (10) ; onglet, bouton, ligne de menu, bulle, bloc de champs `md` (6) ; champ de saisie, ligne
  de liste, chip, tag, case de couleur `sm` (4). Daisy : sélecteur/champ 4, boîte 6. Cercle
  complet (`rounded-full`) : bouton de fermeture d'onglet (18 px), pouce et rail de curseur,
  boutons flottants de carrousel.
- Bordures : **1 px, `--color-border`**, utilisées avec parcimonie. Menus, barres d'outils, champs,
  bulles, blocs de champs ont une bordure. Les **boutons n'en ont pas** (`border-none`), les lignes
  de liste non plus. Un panneau n'a pas de bordure : la gouttière du châssis le sépare.
- **Filets** : un seul filet sous la barre d'un panneau de côté (`PANEL_BAR`, `PANEL_HEAD` :
  `border-b`) ; filet entre deux sections de propriétés ; `border-e` (1 px) à droite de la colonne
  de libellés d'une ligne de propriété. Jamais de filet sous le titre d'un panneau.
- Ombres : `--sc-shadow-furniture` `0 1px 2px rgb(0 0 0 / 0.25)` (barres d'outils) ;
  `--sc-shadow-floating` `0 8px 24px rgb(0 0 0 / 0.55)` (menus, bulles, toasts, onglets flottants) ;
  `shadow-2xl` Tailwind pour les fenêtres modales ; icône de rail en cours de glissement
  `0 8px 24px #00000047`.
- **Aucun anneau de focus.** `:focus`, `:focus-within`, `:open` ont `outline: none !important`
  (décision de l'auteur, test `no-focus-ring.test.ts`). Le focus clavier se voit par l'accent : une
  ligne de menu en `:focus-visible` prend le fond `accent` ; la poignée de redimensionnement en
  `:focus-visible` se remplit d'accent. `[à vérifier]` comment un champ texte focalisé se distingue
  (probablement le curseur seul).
- Voile translucide : barres posées sur le viewport `bg-panel/80` ou `/90` avec flou de 8 px
  (`.viewport-stats-theme`, `--t3s-folded-blur`).
- Mouvement : transitions de 120 ms (`ease`) sur survol/fond/couleur ; barre de progression sur
  la largeur ; réglage `reduceMotion` (toutes durées à 1 ms) distinct de `prefers-reduced-motion`.

### 2.9 Icônes

- Jeu **Material Design Icons** (`@mdi/js`), tracés en `viewBox 24`, dessinés par `UiIcon`. Style
  **contour (outline)** privilégié (`mdiFileTreeOutline`, `mdiTrashCanOutline`…).
- Tailles : **12** (coches de menu, chevron de sélecteur, icône de lien de statut, sous-icônes),
  **14** (lignes d'arbre, menus, boutons d'en-tête, chevrons de section, boutons de ligne), **16**
  (boutons de barre d'outils), **22** (icônes de rail et plein écran), **32** (`EmptyState`, en
  `muted` à 40 %).
- Couleur : `muted` au repos, `text` au survol ou actif ; l'icône d'une sorte de fichier porte la
  teinte de son domaine (§ 2.4) ; un statut porte sa teinte (`TONE_TEXT`).
- Les boutons d'icône sont **toujours** accompagnés d'une bulle (§ 4.14).

### 2.10 Densité visuelle, impression d'ensemble

Dense, calme, monochrome : gris et un seul bleu. Texte 11–13 px, lignes de 28 px, peu de bordures,
pas de dégradés, pas d'ombres portées sauf sur ce qui flotte. La couleur n'apparaît que pour
l'accent (sélection, bouton principal, focus), les statuts, les axes, et les glyphes de domaine.
Les contrôles se lisent par leur **fond `surface`** sur la surface `panel`. Aucune police
décorative, aucune animation d'entrée spectaculaire.

---

