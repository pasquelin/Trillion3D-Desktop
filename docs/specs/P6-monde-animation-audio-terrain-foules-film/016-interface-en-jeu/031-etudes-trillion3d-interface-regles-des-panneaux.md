# trillion3d-interface — 3. Règles des panneaux … 3.4 Comportements communs
Index : [trillion3d-interface.md](028-etudes-trillion3d-interface.md)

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

