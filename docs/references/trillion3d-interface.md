# L'interface de Trillion3D Editor — référence pour Trillion3D Desktop

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **Depuis cette étude**, le mainteneur a décidé que l'éditeur serait bâti sur le système
> d'interface du moteur, et non sur egui (DEC-040). Les questions de la section 9 qui
> portent sur egui (Q-1 à Q-8, Q-12, Q-17, Q-20 en partie, Q-21, Q-22 et Q-23) sont closes par DEC-040 ;
> la charte, les règles et l'inventaire des composants restent la référence.

> **Date de lecture (T3D-11).** Lu le 2026-11-16, dans l'état de `Trillion3D-Editor` au dernier commit
> `c44c2e38` du 16 novembre 2026 (relevé par `git log -1`, lecture seule). L'éditeur épingle un commit du
> moteur plus ancien que celui de l'étude du moteur (voir l'étude de l'export web). Relire avant de s'en
> servir si l'éditeur a avancé.

Document de référence, rédigé par lecture seule de `Trillion3D-Editor/`.
Le mainteneur veut que l'interface de Trillion3D Desktop garde le **style visuel** de celle de Trillion3D (charte, jetons, composants : DEC-019). Ce document décrit ce style assez précisément pour qu'on le reproduise
sans rouvrir Trillion3D. Il ne propose aucune architecture : il formule des propositions d'exigences (§ 9) et pose des
questions (§ 9) que le design tranchera.

> **Provenance (DEC-060, T3D-10).** La charte visuelle (couleurs, gabarits, rayons, comportements des composants) vient d'une autre application du mainteneur, « AI Desktop Studio » (ADS) : l'éditeur est né comme son portage, et ses feuilles de style de base en étaient des copies octet pour octet (§ 1.1) ; l'éditeur la fait évoluer seul depuis le 7 novembre 2026, et `editor.css` y ajoute son propre. Ses jetons, rayons et gabarits sont donc **du mainteneur** (classe 3 de `docs/regles/11-trillion3d.md`) : relu le 2026-11-16, ni l'`AGENTS.md` de l'éditeur ni celui d'ADS, ni les feuilles de style d'ADS, ne les rapportent à Unreal, et un test d'ADS en mesure les contrastes. Deux nuances, établies dans ADS : la feuille de base dit la palette « accordée à l'interface de référence » sans nommer celle-ci (**origine à établir**, un indice) ; et des commentaires d'ADS rapportent à Unreal quelques comportements de composants (le glisser sur le champ numérique lui-même, le bouton de parcours du sélecteur de fichier, la barre d'aimantation, les profils de navigation) : **établi du tiers**, voir § 9.3. Ce qu'ADS tenait avant l'éditeur n'a pas été lu plus loin. En revanche, la **disposition par défaut** des panneaux, leurs **noms** (Place Actors, Outliner, Details, Content Browser, Output Log), ceux des modes (Landscape, Foliage, Sequencer), les réglages et valeurs par défaut du mode Landscape, ainsi que le profil de navigation nommé d'après Unreal, **viennent d'Unreal Engine** (classe 1) : l'`AGENTS.md` de l'éditeur demande « a professional editor's layout… same panels in the same places… same names, same shortcuts », et ses audits (`audit-vue-organiseur`, `audit-contenu-outils`, `audit-paysage`, `audit-vegetation`, `audit-sequencer`) comparent chaque panneau et chaque mode, fonction par fonction, à « l'éditeur de référence » dont ils citent les dossiers du source d'Unreal. Cela ne se reprend pas (DEC-037, DEC-071) ; Trillion3D Desktop choisit ses propres noms et sa propre disposition dans le design. Voir « Ce qui vient d'Unreal » au § 9.3.

Conventions : les chemins sont relatifs à `Trillion3D-Editor/` ; les noms de jetons CSS
(`--color-panel`), de composants (`PropertySection`) et de constantes (`PANEL_HEAD`) sont ceux du
code de Trillion3D et servent de repères. `[à vérifier]` marque ce que je n'ai pas pu établir.

---

## 1. Ce qu'est l'éditeur Trillion3D

### 1.1 Rôle

Trillion3D Editor est un éditeur de jeu qui tourne dans une page web (React, TypeScript strict, pas
d'Electron) sur le moteur WebGPU Trillion3D. Une personne, ou une IA, y fabrique un jeu : niveaux,
terrain, modèles 3D, matières, lumières, ciel, physique, scripts, interfaces de jeu (GUI), mode
Jeu, export. Trois principes pèsent sur l'interface :

- **Le document est la vérité.** La scène est un fichier JSON ; la scène du moteur n'en est que la
  projection. Toute modification passe par une **action** nommée (`runAction`), qui est un pas
  d'annulation ; un bouton, un raccourci, un menu ou une IA (MCP) appellent la même action.
- **IA d'abord.** Rien de ce que l'interface sait faire n'échappe à un agent. (Cela rejoint la règle 3
  de Trillion3D Desktop, « tout est pilotable ».)
- **Un modèle visuel unique.** Tous les panneaux se dessinent avec les mêmes composants partagés et
  les mêmes constantes (`src/components/panelStyles.ts`). `docs/fr/regles-panneaux.md` interdit les
  bordures, marges, couleurs, libellés écrits à la main dans un panneau. Ce qu'un composant partagé
  ne sait pas faire « se demande à l'auteur avant d'être écrit ».

L'éditeur est né comme un portage d'« AI Desktop Studio » (ADS), autre application du mainteneur.
Il suit sa propre voie depuis le 7 novembre 2026 (`AGENTS.md`) ; la charte visuelle reste celle
d'ADS (les feuilles `index*.css` en étaient des copies octet pour octet, `editor.css` ajoute le
propre de l'éditeur). Les commentaires du code parlent d'« ADS » partout : c'est la même famille de
styles.

### 1.2 Pile technique de l'interface

- **React + Tailwind CSS v4 + daisyUI v5**, `themes: false` : daisyUI ne sert que pour les
  champs natifs (`input`, `select`, `checkbox`, `radio`, `toggle`, `btn`) et les fenêtres de
  dialogue ; deux thèmes daisyUI maison (`aidesktopstudio-dark`, `aidesktopstudio-light`) sont
  alimentés par les jetons du studio.
- **`@pasquelin/panels`** (paquet du mainteneur, MIT) : le « châssis » des panneaux — rails
  d'icônes, zones redimensionnables, persistance. Voir § 1.3.
- **Dockview** pour les onglets de documents du centre (scène, matière, script, image, interface…).
- **Icônes `@mdi/js`** (Material Design Icons, tracés SVG), variantes « outline » en majorité.
- **react-tooltip** pour les bulles, **React Flow** pour le graphe de matière, **zustand** pour
  l'état, **i18next** pour les textes.
- Moteur 3D dans un `<canvas>` WebGPU ; l'éditeur ne dessine que le cadre, les barres d'outils
  posées par-dessus et les superpositions (axes, marquee, aide de navigation).

### 1.3 Organisation générale de l'écran

L'écran est un **châssis gris moyen** sur lequel reposent des **surfaces arrondies plus sombres**
(thème sombre) : l'inverse de la convention web, et c'est ce qui donne la lecture « panneaux
flottants » d'un IDE (commentaire de `index-foundation.css`). Dans le thème clair c'est le
miroir : châssis gris clair, surfaces blanches.

De haut en bas :

1. **En-tête, une seule ligne** (`features/shell/Header.tsx`), hauteur `--sc-title-bar + --sc-gutter`
   = 46 px : barre de menus à gauche ; à droite, la lecture du moteur (`EngineReadout`), le sélecteur
   de projet, le nom de la scène ouverte avec une pastille `●` couleur `warning` si non enregistrée,
   le bouton Réglages (engrenage), puis, dans une cellule large comme le rail, le bouton plein
   écran. Pas de bouton Jouer dans l'en-tête : **Jouer et Arrêter sont au bout de la barre
   d'aimantation du viewport** (règle d'`AGENTS.md`).
2. **Zone médiane** (`.pnl-middle`) : un **rail d'icônes à gauche**, des colonnes, le centre, des
   colonnes, un **rail d'icônes à droite**.
3. **Barre d'état** (`StatusBar`/`Footer`) : texte `muted` 11 px ; à gauche les boutons-tiroirs
   (Navigateur de contenu, Journal de sortie), puis le stockage du projet et le chemin de la scène ;
   à droite le nombre d'acteurs (« n acteurs, m sélectionnés »), l'état du pont IA, les tâches, les
   travaux, l'activité.

Le châssis (`@pasquelin/panels`) définit **cinq zones** : `left`, `right`, `top` (bande sur toute la
largeur, sans rail), `bottomLeft`, `bottomRight`. Chaque zone a **deux moitiés** (`primary` près du
bord, `secondary`), séparées par une poignée ; les panneaux d'une même moitié **se relaient** et le
rail choisit lequel est visible. Une zone que personne n'occupe ne prend aucune place. Les rails
restent en place quand une zone se ferme : un panneau fermé est à un clic. Les panneaux du rail
sont déplaçables par glisser-déposer (`draggablePanels`) ; l'emplacement choisi est mémorisé. La
disposition est persistée (`localStorage`, clé `t3d-editor:layout`), **par vue** (`default`,
`material`, `gui`, `image`, `particle`, `physics`, `dataTable`, `skybox`…) : chaque type de document
garde ses panneaux ouverts, les largeurs sont partagées.

Disposition par défaut de l'éditeur de scène (`DEFAULT_OPEN` dans `features/shell/panels.ts`, qui ne déclare ouverts que gauche, droite et bas-gauche) :

| Zone | Moitié | Panneau |
|---|---|---|
| gauche | primaire | **Placer des acteurs** (formes, lumières, caméra, départ du joueur, déclencheur, modèle) |
| droite | primaire | **Outliner** (arbre des acteurs) |
| droite | secondaire | **Détails** (réglages de la sélection ; de la scène sinon) |
| bas-gauche | primaire | **Navigateur de contenu** (fichiers du projet) |
| bas-droite | — | **rien d'ouvert par défaut** : la zone est déclarée (Journal de sortie, Problèmes, Historique d'annulation, Statistiques y sont offerts) et se remplit à la demande ; seule la disposition de l'éditeur de matières y ouvre les Statistiques |
| centre | — | onglets de documents (Dockview) ; le **viewport 3D** pour la scène |

Cette disposition et ces noms viennent d'Unreal (l'éditeur le demande dans son `AGENTS.md` et le vérifie dans ses audits, § 9.3). **Pour l'éditeur de Trillion3D Desktop, DEC-081 tranche** : l'éditeur reprend les panneaux, la disposition et les libellés de l'éditeur web tels qu'ils sont le jour du design ; le mainteneur renomme lui-même dans l'éditeur web ce qui venait d'Unreal, et un libellé qui en viendrait encore est signalé à la porte du design ; les identifiants du code restent à nous. Sous macOS les menus vont dans la barre du système.

Autres panneaux déclarés : Paysage, Feuillage, Mouvements (selon le mode), Aperçu, Palette, Calques,
Texte (éditeur d'image), Qualité du rendu, Mode de jeu, Sequencer, Bibliothèque de modèles,
Génération (IA cloud). Au total 20 identifiants (`PanelIdSchema`). Un panneau que l'onglet devant
n'utilise pas **n'est pas déclaré** : son icône quitte le rail et le menu Fenêtre (`requires`,
`modes`, `module` dans `panels.ts`). Un même panneau peut être placé à deux endroits selon
l'onglet (Détails est à droite sous l'Outliner pour une scène, à gauche sous l'Aperçu pour une
matière).

Largeurs d'ouverture (en px) : colonne par défaut du châssis 260 ; colonne droite d'une scène ou
d'une interface 460 (`OUTLINED_WIDTH`) ; colonne Détails d'une matière, d'une image, de particules,
de tables de données 380 (`DETAILS_WIDTH`) ; une colonne tirée à son minimum touche 140. L'ensemble
a un plancher de fenêtre : `#root { min-width: 1280px; min-height: 720px }`.

**Modes de l'éditeur** (noms et partage en modes repris d'Unreal ; sélecteur de mode de la barre du viewport) : Sélection, Paysage, Feuillage,
Maillage, Squelette, Animation, Sculpture. Le mode choisit la colonne d'outils du viewport et les
panneaux offerts ; un mode et ses panneaux sont « un seul fait » (`followModes`).

---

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

## 3. Règles des panneaux

Source : `docs/fr/regles-panneaux.md` (12 règles) et ce que le code en fait. Je reprends chaque
règle avec les valeurs.

### 3.1 Structure d'un panneau

```
┌ ligne de titre ───────────────────────────────┐  40 px (28 compact)
│ Nom (600, 13px)   [boutons header]   [✕]       │  pas de filet dessous
├ barre (CollectionBar inline, 1 ligne) ─────────┤  filet unique, border-b, p-2
│ [🔍 recherche ………… ][filtre][tri]              │
├ corps ─────────────────────────────────────────┤
│ sections / liste / formulaire (scroll, pe-2)    │
├ pied (PANEL_FOOT, sticky, bg-panel, p-2) ───────┤  bouton principal d'un formulaire
└────────────────────────────────────────────────┘
```

1. **Ligne de titre.** Nom du panneau, quelques `ToolButton` en variante `header`, puis ✕
   (`PanelHeader`). `.pnl-header` : hauteur 40, `gap 8`, `padding-inline: 12px 6px`, titre en 600
   avec ellipse. **Jamais de filet sous le titre.**
2. **Barre de recherche et filtres : toujours `CollectionBar`.** Recherche, filtres et tri **sur une
   seule ligne, jamais empilés**.
   - Panneau de côté : la barre est une ligne à elle sous le titre (`layout="inline"`), la recherche
     prend la place restante (`growSearch`).
   - Panneau de la bande du bas : la barre est **dans** la ligne de titre (`layout="header"`), dans un
     ordre fixe : outils du panneau (`start`), recherche, facettes, puis en fin de ligne autres
     outils (`end`), tri, bascule Icônes/Liste, taille des vignettes (cachée en vue Liste).
   - Dans une ligne de titre la recherche a une largeur confortable fixe (`HEADER_SEARCH`) qui
     **rétrécit jusqu'à un minimum**, jamais étirée. Quand la place manque, les commandes passent
     dans un menu « ⋯ » dans l'ordre de leur `folds` : tri et taille d'abord, Icônes/Liste en dernier.
   - La bulle de la recherche dit **ce qu'elle filtre** (`hints.search`), jamais « Filtrer la
     collection ».
   - Marges : 8 px à gauche et à droite.
3. **Filet.** Un seul, sous la barre d'un panneau de côté (sans lui, la première ligne de la liste
   passerait pour un filtre). Un panneau sans barre n'a pas de filet.
4. **Sections.** Un corps découpé en groupes utilise `PropertySection` (§ 4.4). Un panneau en
   sections a un bouton « Tout replier / Tout déplier » (`TreeFoldButton`) dans son titre, qui ne
   replie que ce panneau (`SectionFoldScope`). Un panneau à arbre ou à catégories a le même
   (`PanelFoldButton`) ; sa bulle nomme ce qu'il replie (dossiers, catégories, groupes…) ; il est
   **grisé avec sa raison** tant qu'aucun arbre n'est dessiné ou qu'aucun n'a de branche.
5. **Listes.** `Collection` et `Row` ; liste à colonnes : `Tree` sous `TreeColumnHead`. Les panneaux
   « choisir un élément à ajouter par catégorie » (Placer des acteurs, Palette) sont **uniquement**
   `CategoryPanel` : barre, sections pliables, lignes pastille + nom + explication.
6. **Panneau vide.** `EmptyState` : icône 32 px muted 40 %, phrase `muted` 12 px (max 14 rem), bouton
   éventuel. **Jamais une phrase libre en haut à gauche.** Une attente mesurable ajoute sous la
   phrase une `ProgressBar` (h 4 px, 160 px de large) et le pourcentage dessous (rien ne bouge de
   côté en grandissant).
7. **Boutons d'un panneau du bas** : en fin de ligne, juste avant ✕ ; la barre prend la place entre le
   titre et eux. Le bouton principal d'un formulaire qui défile reste au **pied** (`PANEL_FOOT`).
8. **Défilement.** Sur Mac la barre est dessinée par-dessus le contenu : tout ce qui défile garde sa
   place (`PANEL_SCROLL = … overflow-y-auto pe-2` ; marge d'au moins 8 px pour une liste ;
   `SCROLL_ROOM = data-scrolls:pe-2` pour un menu, qui ne la réserve que s'il défile). Un test
   (`scroll-room.test.ts`) le vérifie.
9. **Dépendances.** Ce qui dépend d'une chose inactive est **grisé** (`aria-disabled`, jamais
   `disabled`), ne prend aucun changement, et **sa bulle dit quoi activer**. Une option sans sens
   pour l'objet est **cachée** (comme les champs sous un interrupteur éteint de leur section).
   Aspect grisé : `opacity-40` + `cursor-not-allowed` (`FIELD_DISABLED`). Pourquoi `aria-disabled` :
   un bouton `disabled` n'ouvre aucune bulle, donc ne peut pas dire pourquoi. Voir
   `docs/fr/dependances.md` (liste des surfaces concernées ; ~78 lignes de ciel sur 226 sont
   conditionnelles).
10. **Zoom.** Le pincement du trackpad ne zoome jamais la page : il zoome la surface qui sait zoomer, à
    la même vitesse partout (`WHEEL_PER_DOUBLING`). ⌘+ et ⌘- restent au navigateur.
11. **Champ de fichier.** Tout champ qui désigne un fichier du projet est un `AssetField` et rien
    d'autre (§ 4.9).
12. **Modules.** Toute surface propre à un module du moteur porte son `module` ; elle disparaît quand
    le projet éteint le module (§ 7.6).

Règles voisines relevées dans `AGENTS.md` : **chaque bulle EXPLIQUE son contrôle** (une bulle qui
répète le libellé est un défaut) ; toute chaîne d'écran passe par i18n ; aucune action en double (un
point d'entrée par action, le reste sont des raccourcis).

### 3.2 Écarts encore ouverts (au moment de la lecture)

Feuillage (phrase libre sous la barre, boutons empilés) ; Journal de sortie (filtres faits à la
main dans le titre) ; Éditeur d'interface (outils de zoom dans sa barre au lieu du `ZoomBar`
partagé). Cela montre que le mainteneur traite un écart au modèle comme un défaut.

### 3.3 Alignements et lecture

- **Ligne de propriété** (`PropertyLine`, `FIELD_ROW`) : `flex`, hauteur min `--sc-control`, `gap 8`,
  texte 11 px. De gauche à droite : **colonne du nom** (`FIELD_LABEL` : `muted`, largeur 30 % de la
  ligne, max 200 px, **`border-e` 1 px + `pe-2`**, nom tronqué avec ellipse, icône éventuelle avant),
  **contrôle** (flex-1, `min-w-0`), **colonne d'actions de fin** (`FieldActions`, largeur réservée
  `2 × --sc-control` pour deux boutons : cadenas + reset, ou parcourir + effacer ; elle mord sur la marge de
  fin, `-me-` de `--sc-row-action-bleed`, pour que le glyphe tombe dans la colonne où finissent tous les
  champs).
- **Alerte de champ** (`FieldAlert`) : sous la ligne, `danger` 11 px, `role="alert"`.
- **Aide de champ** (`FIELD_HELP`) : `muted` 11 px.
- **Lecture de valeur** (`FIELD_READOUT`) : `muted`, largeur 56 px (`w-14`), alignée à la fin, chiffres
  tabulaires.
- **Bloc de champs** (`FIELD_BLOCK`) : `surface`, bordure 1 px, rayon 6, `p-2.5`, `gap-2.5` ;
  imbriqué, fond `panel`. **Bloc de lecture** (`READING_BLOCK`) : `p-2`, `gap-1.5`.
- Pas de rayure zébrée (la parité compterait les enfants du DOM, pas les lignes).
- Valeur par défaut : bouton ↺ (`mdiBackupRestore`) en fin de ligne quand l'hôte fournit
  `resettable` ; actif seulement si la valeur diffère du défaut.
- Valeur « multiple » (plusieurs acteurs sélectionnés avec valeurs différentes) : champ vide avec
  placeholder « Valeurs multiples » ; un champ qu'un des acteurs n'a pas n'est pas dessiné.
- Valeur « suivie » (un défaut qui bouge avec un autre champ) : écrite en `muted` (pas l'opacité du
  désactivé) ; tapée ou glissée, elle devient propre et passe en `text`.
- Droite à gauche : début/fin logiques partout (`ps/pe/ms/me/start/end`) ; exceptions déclarées
  (graphe de matière, page de l'éditeur d'interface) en `dir="ltr"`.

### 3.4 Comportements communs

- **Recherche de Détails** : une ligne dont le nom ne contient pas les mots n'est pas dessinée, sauf
  sous une section dont le titre les contient ; toute section s'ouvre pendant la recherche, et les
  plis reviennent à leur défaut une fois la recherche effacée.
- **Repli par panneau** : chaque panneau a son propre ordre de repli (`SectionFoldScope`).
- **Sections démontées quand repliées** (aucun champ monté : un corps avec six sections repliées ne
  coûte rien).
- **Virtualisation** des listes (20 000 fichiers s'ouvrent aussi vite que 20).
- **Gestes** : un glisser de curseur ou de champ est **une** étape d'annulation (§ 5.6).
- **Menu contextuel** (clic droit) offrant les mêmes commandes que les boutons de la ligne.
- **Dépôt** : voir § 5.5.

---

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

## 5. Interaction

### 5.1 Vue 3D : navigation

- **Profils de navigation** (`shared/domain/navigationPreset.ts` ; le profil `unreal` porte le nom d'Unreal et en reprend les gestes et touches, comme `unity`, `blender` et `roblox` reprennent ceux de leurs logiciels) : `studio` (défaut), `unreal`,
  `unity`, `blender`, `roblox`, `custom`. Geste = (bouton, touche tenue : Alt/Maj/Ctrl).
  Profil `studio` : **orbite = Alt + glisser gauche** ; **panoramique = bouton milieu** ou Maj + Alt +
  gauche ; **zoom (dolly) = Alt + glisser droit** ; **marche/vol = glisser gauche simple** (la souris
  avance/recule au ras du sol, gauche-droite tourne la tête) ; **rectangle de sélection = Ctrl + Alt + glisser
  gauche** (Maj = ajouter) ; vol libre « sur n'importe quel bouton ». Les profils Unity/Blender/Roblox
  gardent le rectangle sur le glisser gauche. Les vues orthographiques (dessus, face, côté) tracent
  toujours le rectangle au glisser gauche. Le profil `custom` laisse choisir orbite/pan/dolly/glisser gauche.
- Vol clavier (touches de mouvement avancer/gauche/arrière/droite/monter/descendre/accélérer ; vitesse
  de vol dans `[0,5 … 200]`) ; **aide de navigation** (`ViewportNavigationHint`) : une capsule
  `bg-panel/80`, 10 px, au centre bas, des touches `<kbd>` puis leur action, qui reste **6 s** puis disparaît
  tant que la vitesse de vol n'est pas affichée.
- Un clic pendant lequel la caméra bouge (vol bouton tenu) déplace la vue sans sélectionner.
- Quatre vues (`quad`, ⇧Q), vues de face/dos/droite/gauche/dessus/dessous, projection (O), « Vue jeu »
  (⇧G), cadrer (F), cadrer en suivant (⇧F), plein-cadre « immersif » (F11), agrandir (⇧Espace).
- Signets de caméra : chiffres (`Digit1…9` aller, `Ctrl+Digit` placer ; `⌘+chiffre` sur d'autres plates-formes).

### 5.2 Sélection

- **Clic** = sélectionner (remplacer). **Maj ou ⌘ + clic** = ajouter / basculer. Clic dans le vide = désélectionner (Échap aussi).
  Le rectangle de sélection prend ce qu'il touche. ⌘A tout, ⇧⌘A même sorte, ⇧⌘D descendants, ⌥⌘D enfants.
- La sélection est la même dans l'Outliner et dans le viewport ; sélectionner dans l'un surligne
  dans l'autre ; la **dernière** sélection est « l'ancre » : Détails écrit sur l'ancre et sur les acteurs
  sélectionnés de son genre en **une** étape.
- Retour visuel : **contour accent de 2 px** autour des objets sélectionnés (effet de contour du moteur) ; ligne
  `accent-soft` dans les listes. Isoler (/), masquer (H), tout montrer (⌥H).

### 5.3 Manipulateurs

- Outils (`scene.select/translate/rotate/scale`) : V sélectionner ; **G déplacer, R pivoter, S échelle** par
  défaut du profil `studio`, **W/E/R** dans les profils `unity`/`unreal` (`UNITY_TOOLS`) ; T/K/⇧U si le vol est
  permanent (Roblox). Le guide en français dit W/E/R : `[à vérifier]` (le registre `commandRegistry.ts`
  donne G/R/S ; le guide est probablement antérieur).
- Repère monde / local (L), **aimantation** (M) avec pas réglables : déplacement
  `0.001 … 10` (défaut 0,5), rotation `1° … 90°` (défaut 15°), échelle ratios `1 … 0.015625` (défaut 0,1),
  plus l'aimantation à la surface (décalage 0–1 m). Barre d'aimantation du viewport : bascule maître, une
  bascule par sorte, menus de valeurs (`ValueGrid`), **Jouer / Arrêter**.
- Les poignées sont proportionnelles à l'écran (`gizmoSize` 0,75 – 2, réglage). Le gizmo est celui du
  moteur, habillé « à la manière de three » (§ 2.5). Une multi-sélection a son pivot (`pivot.ts`).
- Peinture de terrain et de feuillage : pinceaux avec `[` `]` (taille), ⌘`[` `]` (force), ⇧⌘`[` `]` (chute).

### 5.4 Raccourcis

Un registre unique de commandes (`shared/domain/commandRegistry.ts`, ~1 300 lignes) : `scope`
(`global`, `scene`, `explorer`, `canvas`, `gui`, `sequencer`, `skybox`), `titleKey`, `helpKey`,
`defaultBinding`. Les **signatures** s'écrivent `Meta+KeyS`, `Shift+Meta+KeyZ`, `Alt+KeyH`. Détail
important : `Meta` est ⌘ sur Mac et Ctrl ailleurs (le code les traite comme une seule touche modificatrice).

Raccourcis principaux (défaut) : ⌘O ouvrir, ⌘S enregistrer, ⇧⌘S enregistrer sous, ⌘I importer, ⌘, réglages,
⌘↩ jouer, ⇧⌘E exporter, ⌘Z / ⇧⌘Z annuler / rétablir, ⌘C/X/V, ⌘D dupliquer, ⌘G grouper, ⇧⌘G dégrouper,
Suppr, F2 renommer, ⌘A, Échap, ⌘B « montrer dans le Navigateur de contenu », ⌥B attacher, Fin
« poser au sol », ` (accent grave) naviguer. Dans l'éditeur d'image : B pinceau, E gomme, M/L/W
sélections, C recadrer, T texte, X échanger les couleurs, D couleurs par défaut, ⌘= ⌘- ⌘0 ⌘1 zoom,
⌘R règles, ⌘; repères, etc.

Principes : une touche **s'affiche dans la bulle et dans le menu** à partir du registre, jamais
écrite à la main ; les **conflits** sont détectés (`conflicts()`, y compris avec les raccourcis
réservés de la plate-forme) ; les raccourcis sont **personnalisables** (`BindingOverrides`, fenêtre
Raccourcis) ; ils ne touchent pas un champ de saisie sauf ceux marqués `global` ou `fromField`.
Un navigateur ne reçoit pas ⌘N : le menu et le « + » du rail en sont l'accès.

### 5.5 Glisser-déposer

- **Depuis le Navigateur de contenu** : un fichier se dépose sur un champ (`AssetField`), sur le viewport
  (pose un acteur à l'endroit visé, en une étape d'annulation), sur l'Outliner. Depuis **Placer des
  acteurs** : un clic place, un glisser pose à l'endroit voulu. Depuis le **bureau** (fichiers
  importés) et depuis la **bibliothèque de modèles**.
- **Retour visuel de dépôt** : cible acceptée = **contour 1 px `accent`** décalé vers l'intérieur
  (`outline -outline-offset-1`, sur une zone de liste `outline-2`) ; cible **refusée** = même contour
  en `danger` ; ton « neutre » = rien. Une ligne qu'on glisse passe à `opacity-40`. Dans un arbre, un
  **filet d'insertion `accent` de 2 px** (`border-b-2`, indenté au niveau visé) montre la position entre
  deux lignes ; **survoler un dossier replié 600 ms l'ouvre**. Zones de dépôt d'une ligne :
  « avant / dans / après ».
- Le réordonnancement des acteurs dans l'Outliner n'est possible que dans l'ordre de la scène (pas
  quand l'arbre est trié).
- Un dépôt dont la cible a disparu se pose en une étape d'annulation à lui, sinon le journal dit qu'il n'a
  pas été posé (`DropAimContext`, `landAimed`). Le rail de panneaux se glisse aussi (placeholder en
  pointillé `accent` 1 px, fond accent à 14 %).

### 5.6 Annulation et historique

- Toute modification est une **action** → un pas d'historique ; chaque pas est **nommé d'après l'action**
  qui l'a poussé (« Déplacer »…). Un glisser de gizmo, un glisser de curseur, une frappe prolongée dans
  un champ = **un** pas : chaque pas de geste porte le même identifiant (`beginEditGesture`/`endEditGesture`),
  que le magasin fusionne ; une action d'agent demandée en plein geste **attend** (≤ 3 s) la fin du
  geste pour garder le pas entier.
- **Un historique par document** : scène, matière, interface, particules, séquence, carte de commandes,
  graphe d'animation, son (`features/history/historySources.ts`). Le panneau **Historique** (bande
  basse droite) liste chaque pas du document au premier plan ; un clic y revient (`history.undoTo`,
  un seul passage dans le magasin).
- ⌘Z / ⇧⌘Z agissent sur l'onglet au premier plan. Le choix des modules **n'est pas annulable** (dit dans le
  guide).

### 5.7 Retours visuels

- État actif d'un outil : bouton `elevated` + `text`. Désactivé : `opacity-40`.
- **Point `●` warning** sur un document non enregistré (en-tête et onglet).
- Curseurs : `ew-resize` sur un champ numérique, `not-allowed` sur un grisé, `col-resize`/`row-resize`
  sur les poignées, ciseaux (SVG en curseur) pendant ⌥ + clic qui coupe un fil de matière,
  `crosshair` ; curseurs de GUI (`default | pointer | text | notAllowed`).
- Axes de la vue en bas à droite de chaque vue (tripode SVG 24 px de demi-taille, bras 16, bille 5,5,
  lettres 7 px, + position caméra en mètres, lacet et tangage, 10 px blanc à 90 %) ; lectures de
  coin (`VIEWPORT_READOUT` : `muted` sur `panel/80`, 10 px, rayon 6, `px-2 py-1`).
- Barre de **statistiques** du moteur repliée : même apparence que les barres du viewport (`panel/90`,
  flou 8 px, `shadow-lg`, rayon 10).
- Surlignage de recherche d'Outliner : mots trouvés en `accent-soft` sur `text`.
- Mode Jouer : voir § 7.5.
- Le canevas de la vue 3D est vide quelques secondes au premier lancement (benchmark GPU) ; message
  « Première ouverture : le moteur mesure le GPU » dans un `EmptyState`.

---

## 6. Texte et langues

### 6.1 Les 15 langues

`fr` (référence, **seule langue dans le paquet de départ**), `en`, `de`, `es`, `hi`, `id`, `it`,
`ja`, `ko`, `pt`, `ru`, `tr`, `vi`, `zh` et `ar` (**droite à gauche**, `dir="rtl"` sur `<html>` ;
`lang` suit). Les 14 autres sont chargées à la demande, une par bloc. Le réglage est `system`
(langue du navigateur) ou une langue choisie, mémorisé. Il existe une pseudo-locale (développement
seulement) qui rend le français accentué pour détecter les chaînes oubliées.

### 6.2 Organisation

Textes dans `src/i18n/<langue>/<section>.json`, **une racine par section** (`menus`, `gui`, `viewport`,
`inspector`, `details`, `commands`, `shortcuts`, `settings`, `engineFields`, …, ~35 fichiers par
langue). Clés **anglaises**, un seul espace de noms. Le français et l'anglais s'écrivent à la main ; **les
13 autres sont construites** (`pnpm i18n:assemble`) à partir d'une mémoire de traduction (empreintes de
6 caractères du SHA-256 de l'anglais et du français de chaque ligne) : une ligne dont le français ou
l'anglais change retombe seule en anglais dans les 13 langues, sa traduction est mise de côté (`stale`),
et la passe suivante la retraduit. Traduction par sous-agents (« une langue, une partie »), glossaire
(`scripts/i18n/glossary.json`), `TRANSLATOR.md`, vérifieur (`check.ts`).

### 6.3 La règle « aucun texte en dur »

Garde automatique `src/no-hardcoded-text.test.ts` : tout composant et tout module est lu en texte ; les
attributs « dits » (`alt`, `aria-label`, `placeholder`, `title`, `label`, `description`, `hint`,
`heading`, `message`, `summary`, `tooltip`, `caption`, `aria-valuetext`…) ne peuvent pas porter un
littéral. À cela s'ajoutent `known-keys.i18n.test.ts` (toute clé utilisée existe), `dynamic-keys`,
`allLanguages.test.ts` (aucune ligne restée en anglais, mêmes `{{trous}}`, toutes les formes de pluriel,
pas de guillemet ASCII), `no-unreal.test.ts` (le mot « Unreal » est interdit dans l'interface). Les
guillemets sont ramenés au style de la langue à l'application.

### 6.4 Libellés générés depuis le schéma du moteur

- `public/engine/schema.json` (≈ 577 Ko) est **généré depuis les tables du moteur** (`pnpm engine:schema`) : 52 familles, > 1 800
  réglages, qualité, 83 vues de diagnostic, champs de matières, lumières, objets, corps physiques,
  parties du ciel, options du compilateur. Chaque champ a `type`, `format` (`color`, `linear-rgb`),
  `unit`, `description` (anglais), `default`, `minimum/maximum`, `step`, `enum`, `readOnly`, `nullable`,
  `properties`, `items`. Les formulaires **ne se dessinent jamais depuis une liste écrite à la main.**
- **Contrôle déduit du schéma** (`features/settings/schemaControl.ts`) : `object` avec propriétés →
  **section** ; `enum` → **choix** ; `boolean` → **interrupteur** ; nombre avec deux bornes et peu de
  crans → **curseur** ; nombre ouvert ou trop de crans → **champ numérique** ; liste de nombres de
  taille fixe → **vecteur** (couleur linéaire : triplet) ; `format: color` → **sélecteur de couleur
  hex** ; texte → **champ texte** ; sinon → **JSON**. Le pas est celui du schéma, entier pour un
  entier, sinon 0,01 / 0,1 / 1 selon l'étendue. Chaque nombre porte l'unité du moteur ; un angle en
  radians est montré et pris en degrés. Deux formulaires l'emploient (`SchemaForm` pour Détails,
  `SettingSchemaList` pour la fenêtre Réglages).
- **Les mots** (nom et phrase d'aide) vivent à part dans `engineFields.json` (0,7 à 1,4 Mo par langue,
  les quatre cinquièmes du total, chargés seulement quand un formulaire de champs moteur s'ouvre). Clé =
  position du champ dans le schéma : `engineFields.labels.<scope>.<champ>` pour le nom,
  `engineFields.<scope>.<champ>` pour l'aide, `<valuePrefix>.<champ>.<valeur>` pour chaque choix d'un
  menu, `<channelPrefix>.<champ>.<index>` pour chaque composante d'un vecteur ; la portée est
  `families.<famille>`, `world`, `objects.<classe>`, `compiler`, `sky.<partie>` ; un champ imbriqué
  vit sous `<scope>.<champ>Fields`. **Un champ ajouté par le moteur reçoit une clé** ; en attendant
  une traduction, `labelOf` épelle le nom de la propriété (`bloomScreenPercentage` → « Bloom screen percentage »).
  Tests : `engine-fields.i18n.test.ts` vérifie que chaque champ du schéma a ses mots dans chaque langue.
- Les **phrases d'aide anglaises** du schéma (`schema-descriptions.json`) sont séparées (3/4 du
  poids) ; les agents lisent l'anglais.
- Les **menus** sont de la donnée (`menus.ts`) : chaque ligne est une action, une commande, un
  « créer », un panneau, ou un interrupteur ; son nom et son aide viennent soit de sa commande de
  clavier (`commandTitleKey`/`commandHelpKey`), soit de `label`/`help` ; **chaque ligne a une bulle**.

---

## 7. Organisation de l'éditeur

### 7.1 Menus

Barre de menus (`menus.ts`, `MenuBar`) : **Trillion3D** (À propos, Raccourcis) · **Fichier** (Nouveau…,
Nouveau projet…, Nouveau fichier ▸ [une entrée par sorte de document], Ouvrir un projet, Ouvrir un
dossier du disque, Importer/Exporter un projet (.zip), Fermer, Enregistrer, Enregistrer sous,
Importer des fichiers, Exporter le jeu…) · **Édition** (Annuler, Rétablir, Couper/Copier/Coller,
Dupliquer, Supprimer, Tout sélectionner, Grouper, Séparer en morceaux, Modules…) · **Acteur** (Formes,
Lumières, Jeu, Sélectionner ▸, Attacher…) · **Fenêtre** (une ligne par panneau, grisée avec sa raison si
l'onglet ne l'offre pas ; Afficher ▸ : Icônes, Volumes, Boîtes englobantes, Brouillard, Post-traitement,
Axes de la vue, Statistiques ; Signets ; Réinitialiser la disposition) · **Outils** · **Construire**
(Vérifier les scripts, Exporter le jeu) · **Aide** (Apprendre, Référence de l'API, Exemples, Bac à sable,
Connecter une IA (MCP), Copier la liste des actions, Licences). Un menu ou une ligne n'est affiché que
si l'onglet au premier plan le permet (`requires`) et si son module est allumé (`module`) ; **une ligne
sans effet sur cet onglet est grisée en disant pourquoi** (`menuRefusals`). Les menus ont un seul niveau
de sous-menu.

### 7.2 Barres d'outils

Colonne d'outils verticale **posée sur le viewport** en haut à gauche (`PANE_TOOLBAR_COLUMN`), qui suit le
mode (sélectionner / déplacer / pivoter / échelle / cadrer / isoler / perspective / modes d'affichage :
éclairé, fil de fer, rayons X, éclairage seul, ombres, matériaux, clusters, LOD…) ; **barre d'aimantation**
(§ 5.3) au-dessus avec Jouer/Arrêter ; sélecteur de mode (§ 1.3) ; menus propres au mode
(Paysage, Feuillage). Mêmes barres dans l'éditeur d'image, l'éditeur d'interface, le graphe de matière.

### 7.3 Vues et documents

Le centre est une zone d'**onglets de documents** (Dockview) ; chaque sorte de fichier a son éditeur :
scène (viewport 3D, jusqu'à quatre volets), matière (graphe nodal React Flow + aperçu ; arêtes
pointillées de 3 px `border`, accent quand choisies), instance de matière, système de particules, ressource
physique, table de données, ciel, image (éditeur de pixels à calques), interface (GUI), carte de contrôles,
graphe d'animation, son, séquence (Sequencer), script (éditeur de code, Problèmes, compilation), modèle
ouvert comme scène. Aucun document ouvert : l'**accueil** (bibliothèque de modèles, projets,
`--sc-home-width: 1100px`). Chaque onglet n'a que les panneaux qui lui servent (§ 1.3) ; « Réinitialiser la
disposition » revient à l'ouverture de la vue.

### 7.4 Navigateur de contenu et bibliothèque

- **Navigateur de contenu** (bande basse gauche) : barre `CollectionBar` dans la ligne de titre ; trois
  colonnes : **arbre de dossiers** (la ligne « Ma bibliothèque », puis « Collections » repliable
  avec un « + » qui crée une collection, puis « Favoris », puis le projet et ses dossiers en retrait ; une ligne
  vide est grisée avec la raison), **fichiers** (vue Icônes : vignettes 64 px → `THUMBNAIL_SIZE`, ou
  vue Liste détaillée : Nom, Type, Taille, Modifié, Dossier en recherche), **aperçu/informations**. Vignettes
  **dessinées** pour les images, vidéos (≤ 512 Mo), sons, modèles, matières, ciels (mises en cache dans un dossier
  caché du projet). Sortes de fichier : scène, script, texture, modèle, audio, vidéo, données, texte,
  interface, carte de contrôles, graphe d'animation, séquence, type de feuillage, matière, particules,
  table de données, ciel, couche HLOD, ressource physique, pion, autre (chacune : icône MDI + teinte de domaine).
  Menu `+` : crée un fichier depuis un modèle. Renommage sur place (F2), duplication, suppression,
  renommage en masse, import de fichiers/ZIP.
- **Bibliothèque de modèles** (bande basse) : 1 453 modèles au 8 novembre 2026 (particules 758, matières
  273, séquences 156, interfaces 85, scènes 51…) ; trois colonnes comme le Navigateur ; « aucune apparence
  nouvelle ».

### 7.5 Mode Jouer

Bouton **Jouer** au bout de la barre d'aimantation (⌘↩), pas dans l'en-tête. Le jeu se construit **sur
la scène telle qu'elle est maintenant, modifications non enregistrées comprises**, dans un `<canvas>` posé
**sur le viewport** (`PlayOverlay`, `bg-viewport`, `z-30`, `inset-0`), avec un calque DOM pour l'interface
de jeu et un panneau `PlayDebug`. Pendant le jeu la colonne d'outils est inerte (`inert`). Au démarrage :
`EmptyState` « Démarrage… » (échec : « Le jeu n'a pas pu démarrer »). Une **aide de touches** (6 s) dit comment
prendre et quitter la souris. **Arrêter** revient à la scène telle qu'avant. Pause, dilatation du temps,
journal de la partie dans le Journal de sortie. Réglages de jeu par le panneau **Mode de jeu** (scène de
départ, pion joué, vue première/troisième personne/dessus, interface affichée au départ, carte de touches,
réglages du personnage par sections Marche, Saut et chute, Corps, Vue, Accroupi, Nage et vol, Simulation ;
« Cette scène » surcharge le projet, ↺ rend au projet).

### 7.6 Modules activables

Les fonctions du moteur sont des **modules**, allumés ou éteints **pour tout un projet**
(Édition › Modules…). La liste vient du moteur (`schema.modules` : nom, phrase, `requires`, parties,
allumé par défaut ou non). Au commit lu de l'éditeur (`c44c2e38`, 16 novembre 2026), le schéma généré en
liste **dix** : ciel, statistiques, physique, paysage, particules, audio, animation, effets d'image,
mesure de la machine et repères de travail. Le feuillage est suivi par l'éditeur par son nom, avec le
paysage pour l'herbe, mais **n'est pas dans cette liste du schéma** `[à vérifier : si le moteur le déclare
ailleurs]`. Le commit `c44c2e38` fait suivre à l'éditeur l'audio, l'animation, les effets d'image et le
feuillage ; à l'export, le dossier moteur du jeu laisse de côté les fichiers que seuls les modules éteints
du projet demandent. La vue d'édition garde toujours les repères et la mesure de la machine, quoi qu'en dise
le projet : ce sont les outils de l'éditeur. L'état vit dans `Project.modules` (un nom à `false` =
éteint ; absent = allumé). La fenêtre Modules liste chaque module avec sa phrase, ce qu'il demande, ce qui
le demande, un interrupteur et une recherche. Allumer un module allume ses dépendances ; l'éteindre éteint
ses dépendants **après une question** qui dit ce que le projet en utilise (« 3 corps, 1 contrainte »)
et enregistre les onglets touchés. **Rien n'est supprimé** des fichiers. Un module éteint fait disparaître :
ses panneaux, lignes de menu, sections de Détails, éléments de Placer des acteurs, pages de réglages,
documents de sorte, actions (refusées). Mécanisme unique : champ `module` sur chaque surface, lu par
`moduleOn` ; **jamais un second mécanisme**. Le choix est enregistré dans le projet et **non annulable**.

### 7.6bis Autres surfaces

Réglages (fenêtre : Apparence — thème sombre/clair/système, densité confortable/compacte, accent
personnalisé, échelle de texte 0,85–1,4, réduction de mouvement —, Navigation, Raccourcis, Rendu, Moteur,
Compte, MCP) ; Qualité du rendu (préréglage + groupes) ; Statistiques ; Génération par IA cloud ;
Sequencer (pistes de `--sc-track-header` 140 px) ; éditeur de code.

---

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
- **EX-10.** Proposition : la disposition par défaut d'une scène telle que Trillion3D la fait (outil de placement à gauche ; arbre des acteurs en haut à droite et détails en dessous ; navigateur de contenu en bas à gauche ; vue 3D au centre ; zone du bas à droite déclarée mais fermée) vient d'Unreal et **ne se reprend pas** (§ 9.3) : le design décide la sienne. Deux éléments ne viennent pas de là : Jouer et Arrêter au bout de la barre d'aimantation est une règle du mainteneur (`AGENTS.md` de l'éditeur), une notion à peser ; les largeurs d'ouverture 260 / 460 / 380 et le minimum 140 sont d'origine à établir, des indices à mesurer. Les panneaux de Desktop portent des noms à nous.
- **EX-11.** Proposition : la disposition pourrait être **persistée, par vue** (par type de document), avec « Réinitialiser la
  disposition », panneaux déplaçables par le rail, et panneaux **absents** (pas seulement grisés) quand l'onglet ne les
  utilise pas.
- **EX-12.** Proposition : le centre pourrait être une zone d'**onglets de documents** (le style du § 4.8 : seul l'onglet visible a un
  fond, rayon 6, bouton de fermeture au survol, pastille non enregistré, onglets flottants détachables, menu d'onglet,
  débordement).
- **EX-13.** Proposition : le découpage de Trillion3D en sept modes (sélection, paysage, feuillage, maillage, squelette, animation, sculpture), qui pilotent la colonne d'outils de la vue et les panneaux offerts, vient d'Unreal pour ses noms et son partage : il **ne se reprend pas** (§ 9.3). Seul le mécanisme (un mode choisit la colonne d'outils et les panneaux offerts, « un seul fait ») est une notion que le design peut peser ; ses modes portent des noms à nous et se découpent comme le design le décide.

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
  geste. Le glisser sur le champ lui-même est un geste qu'ADS rapporte à Unreal (§ 9.3) : il ne se reprend pas tel quel, le design décide du sien ; seuil, débit et pas d'annulation sont des indices.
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
  scène/derniers/autres, la fenêtre « Parcourir… », le dépôt et le clic droit. Le bouton de parcours est un geste qu'ADS rapporte à Unreal (§ 9.3) : le design décide du sien.

**Interaction**

- **EX-25.** Proposition : la vue 3D pourrait offrir plusieurs **profils de navigation** avec leurs gestes (§ 5.1), le vol clavier, quatre vues, vues orthographiques, signets, l'aide de navigation de 6 s, les axes de la vue. Les profils de Trillion3D sont nommés d'après d'autres logiciels (dont Unreal) ; Desktop nomme les siens et décide quels gestes il propose, sans nom d'Unreal.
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

### 9.3 Ce qui vient d'Unreal : ne se reprend pas (T3D-10)

Trillion3D tient d'Unreal Engine une part de l'interface de son éditeur. Rien de cela ne se reprend (DEC-037, DEC-071, T3D-10) ; Trillion3D est d'ailleurs en train de renommer ce vocabulaire. Ce qui l'établit : l'`AGENTS.md` de l'éditeur demande une disposition et des motifs d'éditeur professionnel, « mêmes panneaux aux mêmes endroits, mêmes noms, mêmes raccourcis » ; ses audits comparent chaque panneau et chaque mode à l'éditeur d'Unreal, dossiers du source à l'appui ; un garde interdit le mot Unreal partout sauf pour le profil de navigation.

- **Disposition par défaut** : outil de placement à gauche, arbre des acteurs et détails à droite, navigateur de contenu en bas à gauche, vue au centre, zone du bas à droite offerte aux journaux mais fermée au départ.
- **Noms de panneaux** : Place Actors, Outliner, Details, Content Browser, Output Log ; et les modes Landscape, Foliage, Sequencer, ainsi que leur partage en sept modes (EX-13) ; les réglages et valeurs par défaut du mode Landscape (audit de l'éditeur, valeurs converties des centimètres en mètres).
- **Profil de navigation** nommé d'après Unreal, avec ses gestes et touches ; les profils Unity, Blender et Roblox reprennent de même ceux d'autres logiciels.
- **Raccourcis d'outils** : le défaut W/E/R des profils `unity`/`unreal` (classe 1) ; origine à établir pour le reste du registre (≈ 1 300 lignes, non relu) : des indices.
- **Menus** : la structure du § 7.1 (Fichier, Édition, Fenêtre, etc.) est classique ; l'origine exacte de chaque entrée est à établir : un indice, à décider par le design.
- **Comportements de composants qu'ADS rapporte lui-même à Unreal** (commentaires d'ADS) : glisser un nombre sur le champ lui-même (EX-17), bouton de parcours du sélecteur de fichier (EX-24), barre d'aimantation (EX-26), contenu navigable distant « là où se tiendrait un navigateur de contenu d'Unreal » ; ils ne se reprennent pas, et le design décide ses gestes.
- **Origine à établir** : la palette « accordée à l'interface de référence » (feuille de base d'ADS, interface non nommée) : un indice, à mesurer et à juger par le design.
- **Ce qui n'est pas d'Unreal** : les jetons, couleurs, rayons et gabarits de la charte, venus d'une autre application du mainteneur (ADS, voir la provenance en tête), et la mécanique d'actions. Ce sont des notions du mainteneur ; le style en est voulu par DEC-019, et le design le pèse (T3D-2).

---

## 10. Limites de l'étude

**Ce qui manquait pour reconstruire le style** a été relevé le 5 décembre 2026 (§ 12) : les états de survol, d'appui et de focus composant par composant, les icônes les plus employées et celles des outils, les durées et courbes d'animation, la réduction du mouvement. **Reste** : les captures de référence (§ 12.5 : aucune n'a été prise, la liste à prendre est donnée), la liste complète des icônes de sorte de fichier, et le reste de la liste ci-dessous, à lire au moment du design `[à vérifier]`.

- les états survol, enfoncé et focus, composant par composant : relevés en § 12.2 (l'appui des boutons daisyUI et le focus des champs de texte restent `[à vérifier]`) ;
- le focus d'un champ texte sans anneau : l'éditeur ne dessine **aucun** anneau depuis le 15 août 2026 (§ 12.1) ; la couleur de bordure exacte reste `[à vérifier]` ;
- la liste complète des icônes employées : les plus employées et celles des outils en § 12.4 ; le reste est dans le fichier de correspondance des sortes de fichier ;
- les courbes d'animation : une seule (120 ms, `ease`) plus trois animations répétées (§ 12.3) ;
- des valeurs héritées du thème (daisyUI, châssis) plutôt que relevées dans le code de l'éditeur ;
- aucune capture de référence (§ 12.5 : liste des neuf à prendre).

**Autres limites.**

- **Aucune capture, aucune exécution.** Je n'ai pas lancé l'éditeur ; toutes les valeurs viennent du code et des
  feuilles de style, pas d'une mesure à l'écran. Les rendus réels (poids visuel des bordures, rythme, interlignes) ne sont pas vérifiés.
- **Tailwind en classes** : certaines valeurs (`p-2` = 8 px, `gap-2` = 8, `px-3` = 12, `p-2.5` = 10, `gap-0.5` = 2, `h-4` = 16)
  sont déduites de l'échelle Tailwind par défaut (4 px par pas), non d'une feuille compilée.
- **Daisy UI** : les dimensions internes des champs natifs (`input-sm`, `toggle-sm`, `select-sm`, `checkbox-sm`) viennent des
  formules du plugin (`--size-field × 8`, `--size-selector × 5`) ; l'apparence interne (marge du texte, forme du toggle) n'a pas été lue
  dans le plugin. `[à vérifier]`.
- **`@pasquelin/panels`** : lu par son README, ses types et son `styles.css` compilé (une ligne) ; ses réglages
  internes (largeur minimale d'une zone, taille de poignée réelle, ordre exact du rail) ne sont pas tous établis. Largeur par défaut de
  260 px et minimum de 140 px proviennent de commentaires du code de l'éditeur, non du code du paquet. `[à vérifier]`.
- **Raccourcis** : le registre donne G/R/S pour déplacer/pivoter/échelle et le guide dit W/E/R, ce dernier correspond au
  profil `unity`/`unreal` : à confirmer. Pas relevé : la liste complète des ~1 300 lignes du registre (j'ai relevé les principaux).
- **Non lu** (ou survolé) : Sequencer/timeline, éditeur de matières (graphe), éditeur d'image (outils, calques), éditeur
  de code, Paysage/Feuillage, particules, physique, personnages et animation, Génération IA, fenêtre Réglages (contenu),
  Journal de sortie, Historique, Qualité du rendu, accueil et bibliothèque (rendu), `ActivityToasts` (empilement exact),
  `CollectionBar` (code interne), `AssetField` (code), `SchemaForm` (code), tests de contraste (`design/tokens.test.ts`), le
  bridge MCP, les 12 `docs/fr/audit-*.md`, `docs/en/`, `couverture-exemples.md`, `scripts.md`, `mcp.md`.
- **Positionnement exact** des barres posées sur le viewport (marges, ordre des groupes) : tiré de constantes (`top-2 start-2`)
  et non d'un rendu.
- **Non établi** : comment un champ texte focalisé se signale sans anneau ; si les modales ont un voile (`scrim`) derrière
  elles autre que `scrim-deep` ; la hauteur exacte de la barre de statut ; les marges internes de la fenêtre Réglages.
- **Le tracé du gizmo** (épaisseur, tailles de pointe) est celui du moteur, paramétré par `GIZMO_STYLE` ; pas relu dans
  le moteur lui-même (`Trillion3D-Motor`).
- Le dépôt Trillion3D a un `node_modules` local : `@pasquelin/panels` (v lue dans `node_modules`) peut avoir évolué depuis.

---

## 11. Sources lues

Toutes sous `Trillion3D-Editor/` sauf mention.

Documentation
- `README.md` : définition, principes (IA d'abord, modules, 15 langues), commandes.
- `AGENTS.md` : contrat d'agent ; ordres de l'auteur sur l'interface, bulles, i18n, conventions.
- `docs/fr/regles-panneaux.md` : les 12 règles de panneau et l'historique des écarts (lu en entier).
- `docs/fr/architecture.md` : principe, panneaux, actions, Détails/annulation, moteur, modules, interfaces (GUI), langues (parties lues).
- `docs/fr/guide.md` : écran, viewport, choix d'un fichier, modules, mode de jeu, éditeur d'interface (parties lues).
- `docs/fr/bibliotheque.md` : totaux de la bibliothèque (début).
- `docs/fr/dependances.md` : surfaces grisées et pourquoi (début).

Styles et jetons
- `src/styles/index.css`, `index-foundation.css` (jetons sombres, échelle de texte, thème daisyUI sombre), `index-components.css` (thème clair, gabarits `--sc-*`, densité compacte), `index-extras.css` (jauges du châssis, React Flow, bulle, curseur, absence d'anneau de focus, utilitaires), `editor.css` (teintes de domaine propres, fourmis, plancher de fenêtre, menus), `dockview-theme.css` (onglets de documents).
- `src/shared/i18n/languages.ts`, `src/shared/domain/settings.ts` (thème, densité, échelle, gizmo).
- `node_modules/@pasquelin/panels/README.md`, `dist/styles.css` : châssis (zones, rail, poignées, en-tête, icône-bouton).

Composants
- `src/components/panelStyles.ts`, `styles.ts`, `windowStyles.ts` : constantes de classes (lecture intégrale).
- `Button.tsx`, `ToolButton.tsx`, `Input.tsx`, `Select.tsx`, `Toggle.tsx`, `Checkbox.tsx`, `Radio.tsx` : boutons et champs natifs.
- `NumberField.tsx`, `VectorField.tsx`, `SliderField.tsx`, `SliderRail.tsx`, `ColorField.tsx`, `ColorSwatch.tsx`, `ToggleField.tsx`, `SelectField.tsx` : champs.
- `PropertySection.tsx`, `PropertySectionHead.tsx`, `PropertyLine.tsx`, `PropertyLabel.tsx`, `fieldDisabled.ts`, `ResetButton.tsx`, `FieldAlert.tsx` : lignes et sections.
- `Row.tsx`, `Tree.tsx`, `TreeView.tsx`, `TreeViewRow.tsx`, `MenuRow.tsx`, `ContextMenu.tsx`, `Flyout.tsx`, `Toolbar/Toolbar.tsx` : listes, arbres, menus, barres (lecture partielle, signatures et classes).
- `TooltipHost.tsx`, `Toast/Toast.tsx`, `ModalWindow.tsx`, `WindowShell.tsx`, `EmptyState.tsx`, `ProgressBar.tsx`, `Separator.tsx`, `Chip.tsx`, `Tag.tsx`, `CollectionBar/CollectionBar.tsx` (survol), `CategoryPanel/CategoryRows.tsx` (survol).
- `src/helpers/tooltip.ts`, `src/helpers/scrollRoom.ts` : placements de bulle, réserve de défilement.

Éditeur
- `src/App.tsx`, `src/features/shell/Shell.tsx`, `Header.tsx`, `StatusBar.tsx`, `Footer.tsx`, `panels.ts`, `menus.ts` : écran, disposition, menus.
- `src/features/viewport/ViewportToolbar.tsx`, `ViewportAxes.tsx`, `ViewportNavigationHint.tsx`, `LevelDocument.tsx`, `snapping.ts` : viewport.
- `src/features/play/PlayOverlay.tsx`, `play.ts` (commentaires) ; `src/features/modules/ModulesWindow.tsx`, `moduleSwitch.ts` (commentaires).
- `src/features/outliner/OutlinerRow.tsx`, `src/features/content/kindStyle.ts`, `EntryCard.tsx` : icônes de sorte, retours de dépôt.
- `src/features/details/TransformSection.tsx`, `src/features/settings/schemaControl.ts`, `fieldWords.ts` : Détails et génération depuis le schéma.
- `src/hooks/useAppearance.ts` : thème, densité, accent dérivé, échelle.
- `src/core/gesture.ts` : jetons de geste d'annulation.
- `src/engine/gizmoLook.ts`, `engineSchema.ts` (types) ; `public/engine/schema.json` (taille seulement).
- `src/shared/domain/navigationPreset.ts`, `command.ts`, `commandRegistry.ts` (liaisons) : navigation et raccourcis.

Interface en jeu
- `src/shared/domain/ui.ts` (modèle), `uiResolution.ts`, `uiTemplates.ts` (ids) ; `src/runtime/ui/uiLayout.ts`, `guiLayer.ts` (commentaires) ; `src/features/gui/guiTools.ts`, `GuiStage.tsx`.
- `src/i18n/fr/gui.json` (libellés et aides des champs) ; `fr/menus.json`, `fr/viewport.json`, `fr/engineFields.json` (début).

Tests et i18n
- `src/i18n/i18n.ts`, `src/no-hardcoded-text.test.ts` (début), `src/engine-fields.i18n.test.ts` (début).

---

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

### 12.7 Ce qui vient d'Unreal (rappel pour cette partie)

Rien de nouveau n'est signalé ici : les états de composants, les icônes, les durées et la réduction du mouvement viennent de la charte d'ADS (§ 2) ; l'**absence de survol de ligne**, l'**absence d'anneau de focus** et la **bulle à 1 s** sont des choix de l'éditeur, origine **à établir** pour la bulle à 1 s (une bulle différée est aussi la logique d'Unreal, mais rien ne dit qu'elle en vient).
