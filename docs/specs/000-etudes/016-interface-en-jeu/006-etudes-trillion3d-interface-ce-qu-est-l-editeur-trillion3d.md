# trillion3d-interface — 1. Ce qu'est l'éditeur Trillion3D … 1.3 Organisation générale de l'écran
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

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

Cette disposition et ces noms viennent de l'app de référence (l'éditeur le demande dans son `AGENTS.md` et le vérifie dans ses audits, § 9.3). **Pour l'éditeur de Trillion3D Desktop, DEC-081 tranche** : l'éditeur reprend les panneaux, la disposition et les libellés de l'éditeur web tels qu'ils sont le jour du design ; le mainteneur renomme lui-même dans l'éditeur web ce qui venait de l'app de référence, et un libellé qui en viendrait encore est signalé à la porte du design ; les identifiants du code restent à nous. Sous macOS les menus vont dans la barre du système.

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

**Modes de l'éditeur** (noms et partage en modes repris de l'app de référence ; sélecteur de mode de la barre du viewport) : Sélection, Paysage, Feuillage,
Maillage, Squelette, Animation, Sculpture. Le mode choisit la colonne d'outils du viewport et les
panneaux offerts ; un mode et ses panneaux sont « un seul fait » (`followModes`).

---

