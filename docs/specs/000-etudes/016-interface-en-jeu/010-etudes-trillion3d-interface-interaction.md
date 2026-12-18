# trillion3d-interface — 5. Interaction … 5.7 Retours visuels
Index : [trillion3d-interface.md](005-etudes-trillion3d-interface.md)

## 5. Interaction

### 5.1 Vue 3D : navigation

- **Profils de navigation** (`shared/domain/navigationPreset.ts` ; le profil `l'app de référence` porte le nom de l'app de référence et en reprend les gestes et touches, comme `unity`, `blender` et `roblox` reprennent ceux de leurs logiciels) : `studio` (défaut), `l'app de référence`,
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
  défaut du profil `studio`, **W/E/R** dans les profils `unity`/`l'app de référence` (`UNITY_TOOLS`) ; T/K/⇧U si le vol est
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

