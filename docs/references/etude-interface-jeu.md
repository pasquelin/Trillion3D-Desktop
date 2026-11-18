# Étude R&D — L'interface d'un jeu et de l'éditeur : architecture, texte, dessin, accessibilité

| | |
|---|---|
| **Sujet** | `docs/specs/interface-en-jeu.md` ; toute l'interface d'un jeu et de l'éditeur |
| **Chantiers** | P1 (réserves), P2 (entrées, HDR), P3 (passe d'interface), P3b (socle), P4 (polices, textes), P6b (lots de jeu), P8, P8b |
| **Décision d'origine** | DEC-150 (tour de recherche, vague 3) |
| **Date** | 2026-11-18 |
| **Statut** | écrite, à relire ; aucune recommandation n'est encore dans `03-techniques-de-pointe.md` |

**Marques.** Chaque affirmation porte [source] (page nommée, avec sa date quand on la
connaît), [inférence] (mon raisonnement pour notre moteur) ou [non vérifié] (résumé, page
inaccessible, mémoire). Aucun chiffre ne vient d'une mesure de notre moteur.

**Méthode.** Une cinquantaine de recherches web (la limite de l'outil), puis la lecture
directe de pages (blog de Linebender, dépôts d'AccessKit, de Parley, de Masonry, de Clay,
registre des crates : versions, dates et licences du 2026-11-18, dépendances directes
comprises). Les chiffres cités sont ceux des projets, sur leur matériel, pas les nôtres.

---

## 1. Ce que le mainteneur a décidé, et la question

**Décisions qui cadrent l'étude** [source : `docs/plan/decisions.md`] :

- DEC-025 et DEC-030 : l'interface en jeu est « le plus performant et le moins gourmand » ;
  un système à nous, en mode retenu, éléments dans l'ECS, dessin par le renderer du moteur,
  « rien de recalculé ni de redessiné quand rien ne change » (crate `t3dd_ui`).
- DEC-040 : l'éditeur est bâti sur ce même système, pas sur egui.
- DEC-019 et DEC-081 : l'éditeur reprend les panneaux et le style de l'éditeur web.
- DEC-101 : chaque fonction est un module. DEC-136 : rien de l'interface n'entre dans la
  simulation. DEC-142 : un chemin bloqué reste visible. DEC-148 : toutes les plateformes à
  égalité. DEC-061 : licences permissives de `deny.toml` seulement ; ni MPL, ni LGPL, ni GPL.
- T-GPU-4 : un seul device GPU pour la scène et l'interface. T-LAT-12 : l'interface est
  composée « au blanc de papier » en HDR [source : `03-techniques-de-pointe.md`].

**But posé** : une interface d'une qualité de rendu parfaite et un coût presque nul à 120
images par seconde, soit 8,33 ms par image [inférence : 1000 / 120].

**Ce qu'Unreal fait mal, pour la barre à dépasser** [source : notre spec, lecture du source
d'Unreal, pas une mesure] : aucun cache par défaut, tout l'écran repeint à chaque image
même immobile, liaisons relues à chaque image, allocations dans la boucle chaude, tout sur
le thread de jeu, texte recalculé à chaque passe, widget placé dans le monde redessiné à
chaque tick (`GUI-F1` à `GUI-F15`). Ce qu'il fait bien : suivi d'invalidation exact,
navigation configurable, listes virtualisées, texte bidirectionnel complet (spec §13).

**Les questions que l'étude tranche** (Q-1 à Q-13 de la spec, regroupées) :

1. Quelle architecture tient « rien ne coûte au repos » et reste agréable à écrire ?
2. Quelle mise en page, et la fait-on nous-mêmes ?
3. Quel rendu du texte donne une netteté parfaite à toutes les tailles, sur tous les écrans ?
4. Quel dessin des formes et des icônes ?
5. Comment tenir l'accessibilité, les entrées et la localisation sur toutes les plateformes ?
6. Comment placer l'interface dans le monde 3D et en réalité virtuelle ?

---

## 2. L'état de l'art, technique par technique

### 2.1 Architecture : mode immédiat, retenu, réactif, déclaratif

**Ce que c'est, en mots simples.** *Mode immédiat* : le code de jeu décrit l'écran entier à
chaque image, la bibliothèque le dessine aussitôt et ne garde presque rien. *Mode retenu* :
la bibliothèque garde un arbre d'éléments en mémoire ; on ne le modifie que si quelque chose
change. *Réactif* : on déclare qu'une valeur d'écran dépend d'une donnée ; quand la donnée
change, seul ce qui en dépend est mis à jour (signaux, liaisons). *Déclaratif* : on décrit
ce qu'on veut voir, un moteur compare à l'arbre précédent et applique la différence.

| Projet | Famille | Licence (registre, 2026-11-18) | Ce qui compte pour nous |
|--------|---------|-------------------------------|-------------------------|
| Dear ImGui | immédiat | MIT [non vérifié, de mémoire] | outil de débogage très répandu ; navigation clavier et manette documentée dans sa FAQ [source : FAQ du dépôt] |
| egui 0.37 (oct. 2026) | immédiat | MIT OU Apache-2.0 | ne repeint que sur entrée ou animation [source : notes de version egui, anciennes] ; mais un billet de 2026 d'une équipe qui l'a quittée dit que redessiner une interface complexe à chaque image « peut devenir un gouffre à CPU » en mode immédiat pur [source : tritium.legal/blog/desktop] ; un banc de 2024 trouve les interfaces immédiates « dans le même ordre de grandeur » que les retenues quand l'optimisation d'inactivité est coupée [source : forrestthewoods.com, « Proving Immediate Mode GUIs are Performant »] |
| Iced 0.14 (déc. 2025) | déclaratif, style Elm | MIT | pas de version depuis près d'un an ; accessibilité [non vérifié] |
| Slint 1.19 (nov. 2026) | retenu, liaisons réactives, langage à part | **GPL-3.0 OU licence « Royalty-free » maison OU commerciale** | **exclu** : la GPL est refusée et la licence maison n'est pas dans la liste blanche ; en plus, un langage de description à part s'écarte de « tout en Rust » [source : registre ; README du dépôt] |
| Xilem / Masonry 0.4 (oct. 2025) | Xilem : réactif déclaratif ; Masonry : arbre retenu, passes séparées | Apache-2.0 | Masonry a un nouveau système de mise en page, s'appuie sur Parley, AccessKit, `imaging` (Vello GPU ou CPU) [source : Linebender 2026 Q1 ; README de Masonry] |
| Taffy 0.15 | moteur de mise en page seul | MIT | voir §2.2 |
| Clay | mise en page déclarative, sans dessin | zlib [non vérifié] ; C | « mise en page en microsecondes », arène statique, environ 3,5 Mo pour 8 192 éléments [source : README de Clay ; sans matériel donné, donc non reproductible] |
| Unity UI Toolkit | retenu | propriétaire | un seul tampon de sommets réservé par panneau ; le traitement par lots casse au-delà de 8 textures ou quand le masque change [source : doc Unity 6, « Optimizing performance »] |
| Godot (Control) | retenu | MIT [non vérifié] | texte MSDF optionnel, accessibilité par AccessKit depuis la 4.5 (§2.7) |
| Bevy UI 0.20 | retenu dans l'ECS | MIT OU Apache-2.0 | utilise Taffy, Parley et AccessKit [source : registre, dépendances directes] ; a quitté son ancien texte pour Parley [source : Linebender 2026 Q1] |
| Noesis, Coherent Gameface | retenu, XAML ou HTML | propriétaires, C++ | **exclus** (fermé, pas en Rust) [source : docs de chaque produit] |
| RmlUi | retenu, HTML/CSS simplifié | MIT [non vérifié] ; C++ | exclu : pas en Rust |
| Blitz (HTML/CSS en Rust) | retenu, moteur de page | MIT OU Apache-2.0, **mais dépend de `stylo`, `cssparser`, `selectors`, `app_units`, tous MPL-2.0** | **exclu par DEC-061** : la dépendance indirecte MPL [source : registre, dépendances de `blitz-dom`] |
| Unreal UMG/Slate (comparaison seulement) | retenu, deux arbres | propriétaire | défauts `GUI-F1` à `GUI-F15` de notre spec |

**Ce qu'il faut en retenir.**

- Le mode immédiat est honnête sur un petit écran, mais il refait tout par construction : il
  ne peut pas garantir un coût nul au repos, sauf à ajouter après coup un cache que le
  mode retenu a déjà [inférence]. Il garde une vraie place : un module de **débogage**
  (compteurs, courbes), éteint par défaut, qui répond à la question Q-9 de la spec
  [inférence].
- Le consensus récent en Rust est un **arbre retenu avec passes séparées** (mesure, placement,
  dessin, accessibilité, entrées) et un étage réactif au-dessus : Masonry le fait [source :
  README de Masonry], Bevy aussi dans son ECS. Notre ECS donne déjà la détection de
  changement : on n'a pas besoin d'un moteur de signaux à part, seulement d'**abonnements
  explicites** qui posent un drapeau « sale » sur l'élément concerné (EX-3 de la spec)
  [inférence].
- **Ne pas lire de valeur chaque image** : c'est la faute centrale d'Unreal (`GUI-F5`). Une
  liaison est un abonnement à un changement, jamais un sondage.

**Piège.** Les moteurs « réactifs » à signaux ajoutent un graphe de dépendances à garder
cohérent sous plusieurs threads ; avec le multijoueur par défaut (DEC-136), la valeur liée
vient d'un état répliqué ou prédit : le branchement doit rester **en lecture seule** sur
une copie, pas sur le monde vivant (§2.12) [inférence].

### 2.2 Mise en page

**Ce que c'est.** Calculer la taille et la place de chaque élément : *flexbox* (une ligne
ou une colonne qui se répartit l'espace), *grille* (lignes et colonnes), *bloc*, ou par
contraintes (ancres).

**Taffy** (MIT, version 0.15.1 du 2026-10-25) implémente bloc, flexbox et grille CSS ;
utilisé par Servo, Blitz, Bevy, Slint, Zed (via GPUI), Floem [source : README du dépôt ;
registre]. Son banc publié, sur un MacBook Pro M1 Pro de 2021, compare le calcul de mise en
page seul à Yoga : Taffy gagne presque partout ; à 4 000 nœuds et profondeur 12 : Yoga 1,7937 ms,
Taffy 1,8160 ms [source : README de Taffy]. Son README ne parle ni de mise en cache ni
de recalcul partiel.

**Ce qu'on en tire** [inférence] : une mise en page *complète* de 4 000 éléments coûte
environ 1,8 ms sur un portable de 2021, soit un cinquième d'une image à 120 Hz. L'objectif
« rien ne coûte quand rien ne change » exige donc **de ne pas relancer la mise en page**
pour un écran immobile, et de ne relancer que le sous-arbre touché quand un texte change.
Cela passe par des **frontières de recalcul** : un conteneur de taille fixe arrête la
propagation vers le haut (la règle « on ne remonte au parent que si la taille souhaitée
change », que notre spec relève comme la bonne idée d'Unreal, §13) [source : spec §13 ;
inférence pour la frontière].

**Clay** montre l'autre voie : une arène statique, aucun malloc, une liste triée de
primitives en sortie [source : README]. Son « microseconde » n'est pas daté ni mesuré sur un
matériel nommé : [non vérifié].

**Recommandation.** Taffy derrière **nos types** (DEC-102 : capable d'abord, puis rapide),
avec nos drapeaux sales et nos frontières de recalcul par-dessus ; banc `prep-ui-mise-en-page`
contre une mise en page maison à arène. Les directions « début/fin » (et non
gauche/droite) dès le départ, pour l'écriture de droite à gauche (§2.3).

### 2.3 Texte : mise en forme, polices, écritures

**Ce que c'est.** *Mise en forme* (shaping) : transformer une suite de lettres Unicode en
glyphes placés (ligatures, accents, lettres arabes qui changent de forme). *Bidirectionnel* :
mélanger gauche-droite et droite-gauche dans une ligne. *Police variable* : un fichier de
police dont le poids ou la largeur se règle par un curseur.

**La pile Rust actuelle** [source : README de Parley ; registre au 2026-11-18] :

| Brique | Rôle | Version, date | Licence |
|--------|------|---------------|---------|
| Parley | mise en page du texte (lignes, bidi, sélection, édition) | 0.13.0, 2026-11-12 | Apache-2.0 OU MIT |
| Fontique | liste des polices du système, repli de police | 0.13.0 | Apache-2.0 OU MIT |
| HarfRust | port Rust de HarfBuzz, mise en forme | 0.16.0, 2026-11-12 | MIT |
| Skrifa | lecture des polices, contours mis à l'échelle et « hintés » | 0.50.0, 2026-11-10 | MIT OU Apache-2.0 |
| ICU4X (`icu` 2.4) | segmentation, bidi, locales, pluriels | 2026-10-22 | Unicode-3.0 |
| cosmic-text 0.19 | alternative tout-en-un (utilise HarfRust, Skrifa) | 2026-04-22 | MIT OU Apache-2.0 ; dépend de `self_cell` (Apache-2.0 OU GPL-2.0 : la branche permissive passe) |
| swash 0.2.10 | ancien rasteriseur et mise en forme | 2026-07-17 | Apache-2.0 OU MIT |
| rustybuzz 0.20.1 | ancien port de HarfBuzz | 2024-11-12 | MIT, remplacé par HarfRust |

Toutes passent la liste blanche, dépendances directes comprises [source : registre, relevé
du 2026-11-18 ; je n'ai pas relu l'arbre transitif complet : `cargo deny` le fera au design].

- **Qui l'adopte.** Bevy a changé pour Parley ; Masonry, Blitz, Gosub, Takumi l'utilisent
  [source : Linebender 2026 Q1, 2026-04-19]. Parley est passé à ICU4X pour l'analyse de
  texte [source : Linebender décembre 2025].
- **Vitesse.** HarfRust dit rester « à moins de 25 % de HarfBuzz » sur la plupart des
  polices ; les anciens chiffres de rustybuzz étaient de 1,5 à 2 fois plus lent
  [source : README de HarfRust et de rustybuzz, chiffres des auteurs, tableur non relu].
- **Écritures complexes.** HarfBuzz est la référence mondiale de la mise en forme ; son
  port couvre l'arabe, les écritures indiennes, le thaï (même moteur de règles) [inférence,
  [non vérifié] écriture par écriture : le banc `prep-ui-ecritures` le fera].
- **Polices variables et couleur.** Skrifa gère les variations de police ; les emoji
  couleur passent par le crate `glifo` (nouveau, regroupe le dessin des glyphes colorés)
  [source : Linebender 2026 Q1 ; registre]. Godot confirme l'usage : poids de 100 à 950 sur
  un seul fichier [source : doc Godot, polices].
- **Repli de police.** Fontique liste les polices du système et choisit la police de repli
  par morceau de texte [source : README de Parley]. **Piège** : sur les mobiles et les
  consoles, on ne peut pas supposer une police système pour le chinois, le japonais, le coréen
  ou les emoji ; Godot avertit que le repli système est « peu fiable » sur Android et que les
  mesures diffèrent d'une plateforme à l'autre [source : doc Godot, polices]. Il faut donc
  **livrer un jeu de polices minimal** (le reste en repli) [inférence].
- **Texte formé une fois.** La mise en forme est la partie coûteuse, pas le dessin : elle
  est mise en cache par (texte, style, largeur disponible, langue) et calculée sur une tâche
  de fond, jamais sur le fil de l'image (EX-9, `GUI-F13`) [inférence].

**Les règles de lisibilité à tenir par défaut** [source : Xbox Accessibility Guideline 101,
page Microsoft Learn mise à jour le 2026-11-13] : hauteur de texte minimale de 26 px à
1080p (52 px en 4K) sur console, 18 px à 1080p (36 px en 4K) sur PC et en réalité virtuelle,
18 px à 100 ppp sur mobile (proportionnel ensuite) ; agrandissement possible jusqu'à
200 % sans perte de contenu ; interligne d'au moins 1,5, espacement de lettres d'au moins
0,12 de la taille, de mots 0,16 ; lignes de 80 caractères au plus (40 en chinois, japonais,
coréen) ; une police sans empattement au moins ; une police non décorée proposée ; texte
jamais dans une image. Les valeurs sont **des réglages** (règle 4).

### 2.4 Rendu des glyphes : la décision la plus lourde

Quatre familles existent. **Brevets d'abord.**

**(a) Atlas de glyphes déjà tracés (bitmap).** On trace chaque glyphe à sa taille une fois
(avec « hinting », qui cale les contours sur la grille de pixels), on le range dans une
texture-atlas, on le colle. C'est le chemin de Dear ImGui, egui, `glyphon`, du texte de
Godot par défaut, de Unreal. Netteté maximale aux petites tailles, avec hinting [source :
doc Godot : « Light » cale en Y, « Full » en X et Y]. Défaut : chaque taille et chaque
position sous-pixel est un nouveau glyphe ; un atlas qui déborde coûte cher (`GUI-F9`) ;
un texte qui tourne ou se déforme en 3D devient flou [inférence].
Brevets : aucun connu sur ce principe. **Le sous-pixel de type LCD** (ClearType) est libre
depuis août 2019 : « tous les brevets du filtrage de couleur ClearType ont expiré dans le
monde » [source : freetype.org/patents.html] ; FreeType a préféré une méthode équivalente
dès la 2.8.1 [source : même page].

**(b) Champs de distance signée, simples ou multicanaux (SDF, MSDF).** On stocke dans
l'atlas la distance au bord, le shader reconstruit le contour à toute échelle. Corrige les
coins arrondis du SDF simple [source : Chlumský, « Improved Corners with Multi-Channel
Signed Distance Fields », Computer Graphics Forum 2018]. Limites que Godot publie pour son
MSDF : pas de hinting donc moins net en petit, antialiasing toujours en niveaux de gris
(pas de LCD), « les polices dont les contours s'auto-intersectent s'affichent mal », coût de
base plus élevé [source : doc Godot, polices]. Licence de l'outil de référence : MIT
[non vérifié]. **Verdict** : bon pour du texte de grande taille, des titres, des étiquettes
dans le monde ; **pas le défaut** pour un corps de texte parfait.

**(c) Rendu exact des courbes sur GPU : la famille « Slug ».** Chaque pixel calcule, dans le
shader, combien il est couvert par les courbes du glyphe ; les contours sont lus directement
dans des tampons, sans échantillonnage préalable [source : Lengyel, « GPU-Centered Font
Rendering Directly from Glyph Outlines », JCGT vol. 6 n° 2, 2017].

- **Brevet.** US 10 373 352, qui courait jusqu'en 2038, a été **versé au domaine public le
  17 mars 2026**, de façon « permanente et irrévocable » ; les shaders de référence
  (sommets et pixels, avec « dilatation dynamique ») sont publiés sous licence MIT sur
  GitHub [source : terathon.com, « A Decade of Slug », 2026-03-17 ; hackaday.com, 2026-03-20].
  C'est le fait le plus important de cette étude pour le texte.
- **Brevet Loop-Blinn** (courbes de Bézier cubiques, US 7 564 459, Microsoft) : le brevet
  expirait le 25 mars 2026 selon un commentateur [source : fil Hacker News cité par un
  blog de 2026-03-18 ; [non vérifié] aucun registre officiel relu] ; à confirmer avant de
  s'en servir.
- **Ce que Lengyel a retiré.** La découpe en bandes (peu utile, nuisible aux petits glyphes)
  et le sur-échantillonnage adaptatif ; la dilatation dynamique (agrandir le polygone du
  glyphe d'un demi-pixel, calculée dans le shader de sommets, y compris en perspective) règle
  le crénelage des petites tailles [source : « A Decade of Slug »].
- **Implémentations ouvertes.** HarfBuzz a fusionné le module `hb-gpu` le 2026-03-28 : il
  encode les contours en blocs compacts et fournit les shaders en GLSL 3.30 / ES 3.00 ; un
  commit annonce 17 % de gain sur son banc d'encodage (police Noto CJK) [source : PR n° 5878
  de HarfBuzz] ; la licence n'y est pas lue [non vérifié]. Il est en C : on ne le prend pas,
  on lit l'algorithme. Côté Rust : `wgpu-font-renderer` (0.1.0, mai 2024, « version instable »)
  et une démonstration « non prête pour la production » [source : lib.rs ; article
  de gabdube] ; aucune bibliothèque mûre n'existe [source : recherche]. **Nous l'écririons
  nous-mêmes** : le principe est libre, nos shaders seraient en Slang ou en Rust.
- **Limites connues.** Pas de hinting : à 12 px sur un écran à faible densité, le texte
  est un peu plus mou qu'un bitmap « hinté » [inférence, cohérente avec la limite du
  MSDF ; à mesurer]. Les polygones englobants de petits glyphes donnent de minuscules
  triangles, qui occupent mal le GPU : c'est l'objection faite à Loop-Blinn [source :
  résumé de recherche sur le JCGT 2017].
- **Les emoji couleur** : Lengyel les rend en empilant des glyphes séparés, chacun avec son
  polygone, plus vite que sa boucle d'origine [source : « A Decade of Slug »].

**(d) Chemins vectoriels génériques sur GPU (Vello).** Le texte devient un chemin parmi
d'autres : Vello encode les contours, les découpe en tuiles, calcule la couverture
analytique ; `glifo` (0.5.0) apporte le cache de glyphes et les emoji couleur aux trois
variantes de Vello ; un « premier cache de glyphes, plus de travail nécessaire » [source :
Linebender 2026 Q1]. Intéressant pour un éditeur, trop jeune pour être la voie unique du jeu
(§2.5).

**Sous-pixel et écrans.** Les sources du moteur de l'éditeur web fixent des tailles de 11 à
13 px sur écran dense (P3b). Un écran OLED ou un téléphone n'a pas la même grille de
sous-pixels qu'un LCD RVB : le LCD ne doit pas être un défaut caché mais un réglage, avec
repli en niveaux de gris [inférence ; [non vérifié] aucune source lue sur les écrans OLED].

**Combinaison recommandée pour le texte** [inférence, à trancher par banc `prep-ui-texte`] :

1. **Corps de texte aux tailles courantes, échelle entière** : atlas de glyphes « hintés »
   en niveaux de gris par défaut (LCD en option), construits sur une tâche de fond, avec des
   positions sous-pixel quantifiées. Aucune texture ne bloque l'image : un glyphe absent
   s'affiche d'abord en courbes (chemin c), puis l'atlas se remplit.
2. **Grandes tailles, échelles quelconques, texte tourné ou en perspective, panneaux dans le
   monde, animations d'échelle, texte de la réalité virtuelle** : rendu exact des courbes,
   famille Slug, sans atlas.
3. **Icônes** : traitées comme des glyphes de police (mêmes courbes), donc nettes à toute taille.
4. Le MSDF reste hors du chemin principal.

Le pari : que le chemin (1) batte vraiment le chemin (2) en netteté à 12-16 px sur les
écrans de 100 à 140 ppp, sinon on garde un seul chemin et le moteur est plus simple.

### 2.5 Dessin des formes : rectangles, bords, ombres, dégradés, icônes, tracés

**Ce qu'il faut dessiner** : surtout des rectangles à coins arrondis, des bords, des ombres,
des dégradés, des images étirées en neuf parties, des clips. Le reste (courbes d'un éditeur
de matière, graphiques, icônes SVG) est minoritaire en jeu.

- **Formes par instances.** Un seul tirage instancié où chaque rectangle est un enregistrement
  (position, taille, rayons, couleurs, bord) et où le shader calcule la forme par distance
  signée : pas de maillage à générer, pas de recopie de sommets. C'est ce que notre spec
  demande à sa question Q-5 ; Unity fait un tampon de sommets par panneau
  [source : doc Unity] ; Unreal génère 4 à 16 sommets par rectangle sur le CPU (spec §10).
  [inférence] : 10 000 rectangles tiennent dans un tampon de quelques centaines de ko
  que l'on ne réécrit que pour les éléments sales.
- **Vello**, le moteur 2D de Linebender (Apache-2.0 OU MIT). Trois variantes [source : README
  de Vello ; Linebender 2026 Q1 ; registre] :
  - `vello` 0.12.0 (2026-11-11), « compute », expérimentale, exige un GPU capable de
    compute ;
  - `vello_cpu` 0.4.0 : la plus mûre, multi-fil et SIMD ; sur un M1 Pro, elle prend souvent
    la deuxième place derrière Blend2D, devant Skia et Cairo [source : banc de Linebender
    cité dans « Linebender in July 2025 » ; détail non relu] ;
  - `vello_gpu` 0.4.0 (et `vello_hybrid` 0.2.0, août 2026) : prépare les chemins sur le
    CPU, peint sur le GPU ; **n'exige pas de compute**, a un chemin WebGL2 natif, et vise à
    devenir le moteur principal ; « à peu près de qualité bêta » en avril 2026 [source : README ;
    Linebender 2026 Q1].
  - Optimisations récentes : chemins rapides pour les rectangles, premier cache de glyphes,
    meilleures couches [source : Linebender 2026 Q1]. Version minimale de Rust : 1.89.
  - Dépendances directes relevées : `peniko`, `skrifa`, `bytemuck` (Zlib OU Apache OU MIT),
    `fearless_simd` : toutes permissives [source : registre].
- **Forma** (autre rasteriseur GPU en Rust) : dernière version en juin 2020 : **abandonné**
  [source : registre].
- **Rive** : un rendu GPU de vecteurs sous licence MIT, avec « pixel local storage » sur
  les GPU Apple et mobiles et repli par interlock ou textures en lecture-écriture ailleurs ;
  en C++, donc une source d'idées, pas une dépendance [source : rive.app/renderer et docs
  d'exécution Rive ; aucune version Rust vérifiée].
- **Rasterisation de chemins sur GPU, état de l'art** : l'approche « pochoir puis
  remplissage » de NVIDIA (SIGGRAPH Asia 2012) reste la base de comparaison ; une thèse
  de Chalmers de 2025 traite le rendu de chemins sur GPU intégrés ; je n'ai pas pu en
  lire les résultats [source : titres de pages ; [non vérifié]].
- **Tessellation** : `lyon` 1.0.19 (MIT OU Apache-2.0) : maillages triangulés des chemins,
  qu'on peut **mettre en cache** pour les tracés stables [source : registre].
- `tiny-skia` (BSD-3-Clause) et `resvg` (Apache-2.0 OU MIT) : rasteriseur CPU et rendu SVG,
  utiles à l'import et aux tests hors fenêtre [source : registre].

**Recommandation.** Formes de base par instances (chemin principal, tout le jeu). Courbes et
icônes par le même moteur que le texte (§2.4, chemin c). **Vello en module facultatif** :
`vello_cpu` pour les captures sans fenêtre (EX-15) et les graphes de l'éditeur,
`vello_gpu` pour les panneaux vectoriels lourds de l'éditeur, quand il aura passé la bêta.
Raison : une dépendance bêta ne doit pas porter le chemin qui doit rester presque gratuit à
120 Hz ; le coût et la qualité se tranchent par banc `prep-ui-vecteurs` [inférence].

### 2.6 Animations et transitions

- **État de l'art.** Les animations d'interface sont des courbes (lissage, ressort) sur des
  propriétés (position, opacité, taille). Clay propose une API de transitions de mise en page
  [source : README de Clay]. Unreal évalue ses animations dans un système commun avec le
  séquenceur et réécrit les propriétés par appels (spec §10).
- **Piège de coût** : animer la taille ou la position d'un élément dans une pile redéclenche la
  mise en page à chaque image. Animer seulement des propriétés « de dessin » (transformation,
  opacité, couleur), qui ne touchent pas à la mise en page, évite ce coût [inférence].
- **Recommandation** : deux classes. *Animations de dessin* : évaluées dans le shader à partir
  de deux valeurs et d'une heure (aucune réécriture du tampon par image : le CPU ne travaille
  que quand une animation démarre ou finit). *Animations de mise en page* : rares, bornées,
  comptées dans le budget. Courbes et ressorts à nous ; l'horloge de l'interface est la
  sienne (`frame.md`, horloge d'interface), le temps ne vient pas de la simulation
  (DEC-136). Un réglage **réduit les mouvements**, lu au démarrage depuis la plateforme
  [inférence ; [non vérifié] détail des réglages de chaque système].

### 2.7 Entrées : clavier, souris, manette, tactile, focus, saisie de texte

- **Navigation à la manette.** Principe retenu partout : *arêtes explicites d'abord*, puis
  *recherche spatiale* par quadrants et distance pondérée, déterministe [source : bibliothèque
  Rust `ftui-widgets`, doc de `focus::spatial` ; brouillon W3C « CSS Spatial Navigation » ;
  Gameface documente la même chose]. Règles de lisibilité : ordre de focus logique et
  constant dans tout le jeu, retour de la fin au début d'une liste, bouton « retour » et
  épaules cohérents, sélection initiale à l'ouverture d'un menu [source : Xbox Accessibility
  Guideline 112 ; guide Android pour les manettes ; Microsoft, manette et télécommande].
  Le curseur virtuel à la manette est jugé mauvais (long, peu découvrable) [source : notes
  de la communauté Bevy ; avis, pas une mesure]. Chaque joueur local a son propre focus
  (EX-13).
- **Tactile.** Gestes, cibles assez grandes, zone sûre (encoches, coins arrondis) : valeurs
  lues de la plateforme [inférence ; [non vérifié] valeurs précises Android et iOS].
- **Événements d'entrée.** Linebender publie `ui-events` (0.3.0, Apache-2.0 OU MIT), que Masonry
  utilise pour « plus d'intégration système, y compris l'IME » [source : Linebender 2026 Q1 ;
  registre]. `gilrs` (manettes, MIT/Apache, 0.11.2, mai 2026) et `arboard` (presse-papiers,
  3.7.0, oct. 2026) sont permissifs [source : registre].
- **Méthodes de saisie (IME).** Indispensable pour le chinois, le japonais, le coréen. winit
  0.31 (bêta 4, oct. 2026, Apache-2.0) gère le texte en cours de composition ; l'IME Android
  ne fonctionne qu'avec le backend « GameActivity » ; le support d'iOS pour la saisie à
  plusieurs étapes n'est qu'une proposition [source : notes de winit 0.31 ; PR 4595 : non
  fusionnée à ma connaissance, [non vérifié]]. **Piège** : sur mobile, l'IME passera peut-être
  par un code de plateforme à nous (frontière `unsafe` possible, DEC-083 : à chercher d'abord).
- **Interdit** : un curseur logiciel quand le système offre un curseur matériel (latence) [inférence].

### 2.8 Accessibilité

**Lecteurs d'écran.** Chaque plateforme a son API ; AccessKit en est l'abstraction en Rust.

- **AccessKit** 0.25.2 (2026-10-25, Apache-2.0 OU MIT) : un schéma d'arbre accessible
  (rôle, nom, état, actions) et des adaptateurs : **Windows** (UI Automation, 0.35.2),
  **macOS** (0.27.2), **Unix** (AT-SPI, 0.24.1), **Android** (0.9.1), **iOS** (0.2.2) ;
  **web prévu**, non livré ; adaptateur winit 0.34.2 [source : README du dépôt ;
  registre]. L'arbre est **poussé** de l'application vers l'adaptateur, d'abord en entier
  puis par mises à jour incrémentales : « adapté même aux interfaces en mode immédiat »
  pourvu que chaque élément ait un identifiant stable [source : README]. Les adaptateurs ne
  gèrent pas encore tout le texte riche ; Parley a ajouté « toutes les propriétés de texte
  d'AccessKit » en 2026 [source : README ; Linebender 2026 Q1].
- **Consoles** : aucune API de lecteur d'écran dans AccessKit ; son crate `accesskit_consumer`
  est prévu pour « un lecteur d'écran intégré à l'application, pour les appareils sans support
  d'accessibilité de la plateforme, comme les consoles » [source : README]. Les kits
  console sont sous accord de confidentialité : [non vérifié] ce que leurs API de synthèse
  vocale offrent.
- **Synthèse vocale** : le crate `tts` (MIT) n'a pas eu de version depuis juillet 2024
  [source : registre] : risque de maintenance.
- **Concurrents** : Godot 4.5 (septembre 2025) a un lecteur d'écran « partiel et
  expérimental » par AccessKit, pour les nœuds d'interface ; le responsable dit « on ne peut pas
  encore dire que Godot est accessible » [source : godotengine.org/releases/4.5 ; heise.de ;
  entretien rapporté]. Unity a un module Accessibility : arbre de nœuds séparé des objets,
  indépendant du système d'interface ; Windows (Narrator) et macOS (VoiceOver) depuis Unity
  6000.3 ; activé par défaut dans les nouveaux projets en 6.6 [source : docs Unity 6.x]. Unreal :
  pas de lecteur d'écran « clé en main » selon un seul billet [source : bugnet.io ;
  [non vérifié]]. **Marge pour nous** : un moteur qui livre un arbre accessible pour tout
  son interface, partout, par défaut, est en avance.
- **Coût** [inférence] : l'arbre accessible ne se construit **que lorsqu'une technologie
  d'assistance se connecte** ; sinon, aucun travail, aucune mémoire. Banc `prep-ui-a11y`.

**Normes et droit** (à citer pour dire « ce qu'un jeu doit à ses joueurs »).

- Directive européenne sur l'accessibilité (EAA), applicable depuis le 2025-06-28 : pour les
  jeux, surtout les services de discussion et d'achat ; la norme de mesure est EN 301 549, qui
  reprend WCAG 2.1 niveau AA ; les produits déjà en service ont jusqu'en 2030 [source :
  explicatifs IGDA GA SIG, Deque, Travers Smith ; commentaire de juristes, [non vérifié] :
  lire le texte officiel avant de s'engager].
- **Xbox Accessibility Guidelines** (version 3.2 de juin 2023, pages mises à jour fin 2026) :
  101 texte, 102 contraste, 106 narration, 112 navigation, 114 contexte de l'interface.
  Contrastes : **4,5:1** pour le texte courant, **3:1** pour le grand texte et les éléments
  inactifs, **7:1** en mode haut contraste ; lire le réglage haut contraste de la plateforme au
  lancement ; couleur jamais seule ; couleurs réglables ; jamais de texte dans une image
  [source : XAG 102]. Grand texte : 52 px à 1080p sur console, 36 px sur PC.
- **Game Accessibility Guidelines** (trois niveaux) : base : taille par défaut lisible, haut
  contraste texte et fond, sous-titres pour toute parole importante, commandes remappables,
  chaque zone d'interface utilisable avec la même entrée que le jeu [source : gameaccessibilityguidelines.com/basic].
 
- **Daltonisme** : simulation et correction par matrices appliquées en lumière linéaire (pas en
  sRGB codé) [source : Machado, Oliveira, Fernandes, IEEE TVCG 2009 ; doc `colorspace`] ;
  la tritanopie est le point faible du modèle [source : doc `colour`]. Un filtre est un
  réglage de dernière passe ; il ne remplace pas de ne pas coder une information par la
  seule couleur.
- **Sous-titres** : taille, fond, couleur, locuteur réglables [source : XAG 101, 102].

**Recommandation** : l'accessibilité est dans le **modèle de données dès le premier jour**
(chaque élément a rôle, nom, état, valeur) ; l'arbre AccessKit est une **vue** dérivée,
construite à la demande ; les réglages de lisibilité sont des réglages d'**utilisateur**
(pas de projet), lus de la plateforme au démarrage ; une page de **contrôle automatique** teste
les minimums XAG sur chaque écran (taille, contraste, ordre de focus, nom manquant) en mode
sans fenêtre [inférence].

### 2.9 Localisation

- **Fluent** (Mozilla, `fluent` 0.17, mai 2025, Apache-2.0 OU MIT ; `fluent-bundle` 0.16,
  `fluent-langneg` 0.13.1, `fluent-templates` 0.15.1) : messages avec variantes de pluriel et de
  genre choisies par la langue ; maturité éprouvée [source : registre ; [non vérifié] pour
  l'usage chez Mozilla, de mémoire].
- **ICU4X** (`icu` 2.4.0, 2026-10-22, Unicode-3.0) : règles de pluriel (`icu_plurals`), formats
  de nombre, de date, de liste, collation, segmentation ; données compilables dans le binaire
  [source : registre]. Parley s'y appuie déjà.
- **MessageFormat 2 (MF2)** : le format de messages du consortium Unicode ; spécification
  « stable » selon un blog d'éditeur (mai 2026), après le statut de « candidat final » de mars 2025
  [source : locize.com ; unicode.org]. Je n'ai trouvé **aucune** source sur un MF2 prêt dans
  ICU4X : [non vérifié].
- **Recommandation** : Fluent derrière **notre** interface de messages (clé, arguments,
  langue), pluriels et formats par ICU4X ; MF2 pourra la remplacer sans toucher au jeu.
  Aucun texte en dur (déjà acquis par P3b : quinze langues, dont une de droite à gauche).
  Tests : pseudo-localisation (textes plus longs de 30 à 50 %, accents, droite à gauche) en
  contrôle automatique [inférence ; l'allongement est une règle empirique : [non vérifié]].
- **Droite à gauche** : miroir de la mise en page par les directions « début/fin »,
  icônes de direction à miroiter (flèches), pas les chiffres ni les logos [inférence].

### 2.10 HDR, couleur et composition

- **Blanc de papier.** L'interface est une image SDR : en HDR, ses blancs se posent au niveau
  du « blanc de papier » (réglable par l'utilisateur), pas au pic de l'écran [source : doc
  Unity URP, sortie HDR ; NVIDIA, « Rendering a Game for HDR Display »]. NVIDIA conseille de
  composer toute l'interface dans une cible sRGB hors écran puis de la mêler dans une passe, pour que
  les données HDR restent sous le niveau de l'interface. Une proposition de forum fixe 300 nits
  [avis non officiel]. Notre T-LAT-12 retient déjà ce principe : l'interface s'y rattache.
- **Après la mise à l'échelle temporelle** : l'interface est dessinée à la résolution de
  l'écran, jamais à la résolution interne du rendu, pour une netteté parfaite [inférence ;
  [non vérifié] aucune source lue sur le DLSS ou le FSR et l'interface].
- **Mélange en lumière linéaire** pour les bords doux et les ombres ; chaque couleur
  d'interface a un espace déclaré (sRGB par défaut) [inférence].

### 2.11 Interface dans le monde 3D et en réalité virtuelle

- **Principe**. Un panneau dans le monde est un arbre d'interface comme un autre, dont la
  sortie est soit une texture posée sur un maillage, soit des courbes tracées directement
  dans la scène. Le défaut d'Unreal est de le repeindre chaque tick (spec `GUI-F8`).
- **Texte sur surface oblique ou lointaine** : l'atlas à taille fixe flou ou scintille ;
  le rendu de courbes avec dilatation dynamique en perspective a été fait pour cela
  [source : « A Decade of Slug »] ; une question de forum Unreal décrit du texte de
  plans 3D qui scintille ou devient mou avec TSR comme avec MSAA [source : forums Unreal,
  un fil sans réponse acceptée ; anecdote].
- **Réalité virtuelle.** Si la vue du panneau passe par l'image d'œil, le runtime la
  rééchantillonne pour corriger les lentilles et le texte perd en lisibilité ; les
  **couches de composition d'OpenXR** (quad, cylindre) sont présentées après la
  distorsion, donc plus nettes [source : doc Godot, couches de composition OpenXR]. Meta
  indique qu'une texture « mipmappée » et le mode de distorsion de haute qualité aident
  beaucoup [source : forums développeurs Meta ; message d'un employé relayé]. Le facteur
  d'échelle de rendu **ne s'applique pas aux couches quad** : leur résolution se règle sur la
  couche [source : même forum]. Je n'ai trouvé aucune consigne officielle récente de Meta sur
  la taille de texte minimale : [non vérifié].
- **Recommandation.** Un panneau du monde a trois modes, au choix par panneau : *texture
  rafraîchie seulement quand l'arbre est sale* (par défaut), *courbes directes* (texte et
  icônes, pour les grandes distances et la perspective), *couche de compositeur* (réalité
  virtuelle). Coût nul tant que rien ne change. Banc `prep-ui-monde` [inférence]. Les
  jumeaux numériques et configurateurs de P11 et la production virtuelle de P9c s'appuient
  dessus (T-XR, T-PV-10).

### 2.12 Coût mesuré, rien recalculé, pilotage et multijoueur

**Coût.** Les seuls chiffres publiés lus ici : mise en page complète de 4 000 nœuds, environ
1,8 ms (M1 Pro 2021) ; texte de 49 000 caractères formé et empaqueté à froid en 9,5 ms
(Ryzen 9 9900X, démonstration Slug de gabdube.github.io) ; arène de 3,5 Mo pour 8 192 éléments (Clay, sans matériel). Aucun banc
public ne mesure une interface de jeu complète à 120 Hz : **c'est le vide que nos bancs
remplissent** [inférence]. Les bancs `bench/interface-au-repos` et `bench/interface-charge`
(P3b) existent déjà dans le plan [source : P6b, tableau des critères].

**Le mécanisme « rien ne coûte au repos », en cinq niveaux** [inférence] :

1. aucun changement : aucun parcours, aucune relecture, aucune écriture GPU, **aucune soumission
   d'interface** si l'image de l'interface est inchangée et sa composition avec la scène est
   déjà couverte par le passage final ;
2. un changement de valeur : un drapeau sale sur un élément, une mise à jour locale ;
3. un changement de taille : mise en page du sous-arbre jusqu'à la première frontière de recalcul ;
4. un changement de texte : mise en forme sur tâche de fond, dessin dès qu'elle est prête ;
5. un changement de style global (langue, échelle de texte, mode contraste) : reconstruction
   étalée sur plusieurs images, jamais en un bloc.

**La couche gardée** (P3b : « couche gardée en mémoire »). Deux voies à comparer : (a) des
tampons d'instances conservés, qu'on retrace chaque image par-dessus la scène (le coût GPU est
proportionnel aux pixels des éléments, pas de l'écran) ; (b) une **texture de l'interface**
rafraîchie seulement quand elle change, composée à chaque image (une lecture de l'écran
entier : 33 Mo par image en 4K RGBA8 [inférence : 3840 × 2160 × 4 octets], donc de l'ordre de
4 Go/s de lecture à 120 Hz, sans compter l'écriture). Pour un HUD clairsemé, (a) gagne ; pour un
menu plein écran quasi statique, (b) peut gagner. Le banc `prep-ui-couche` tranche, avec
l'énergie par image (T-CPU-22) comme troisième mesure.

**Pilotage (règle 3).** Toute action d'interface est une commande enregistrée ; l'arbre
d'interface, l'état (visible, taille, focus) et les compteurs sont lisibles ; une entrée simulée
sur un élément identifié (par chemin stable, qui sert aussi à l'accessibilité et à la
localisation) ; une capture de l'interface seule [source : EX-14, EX-15 de la spec ;
`commandes.md` §3.10, parité dans les deux sens]. **Les éléments ont un identifiant stable**,
condition commune de l'accessibilité, de la capture, du pilotage et de la liaison [inférence].

**Multijoueur (DEC-136).** L'interface lit des **vues en lecture seule** de l'état répliqué ou
prédit, et n'agit que par des commandes datées et attribuées comme les autres entrées du
joueur. Aucun temps, aucun état d'élément, aucun focus n'entre dans la photo du monde ni dans
le retour en arrière (`frame.md`, ce qui est local et ne revient pas) [source : `etude-multijoueur.md`
§ « hors de la photo : interface »]. Les valeurs prédites peuvent s'afficher marquées
comme telles (une barre de vie prédite, corrigée plus tard) [inférence]. Écran partagé :
plusieurs racines d'interface, un focus par joueur, des réglages d'accessibilité par profil.

---

## 3. Ce qui fera de nous les meilleurs

**La combinaison** [inférence, sauf mention] :

1. Arbre **retenu dans l'ECS**, drapeaux sales par aspect (style, mise en page, texte, dessin,
   accessibilité), **abonnements** au lieu de sondages, un module de **débogage** immédiat éteint.
2. **Taffy** derrière nos types, nos frontières de recalcul, **mise en page coupée au repos**.
3. **Pile de texte Parley** (Fontique, HarfRust, Skrifa, ICU4X), mise en forme **sur tâche de
   fond** et mise en cache par contenu.
4. **Glyphes à deux chemins** : atlas « hinté » pour le corps de texte, **courbes exactes de la
   famille Slug** (brevet public depuis le 2026-03-17) pour tout le reste.
5. **Formes par instances** (une passe), courbes par le chemin des glyphes, **Vello en module**.
6. **Accessibilité d'origine** : modèle de données sémantique, arbre AccessKit à la demande,
   lecteur intégré sur console, réglages d'utilisateur lus de la plateforme, minimums XAG par
   défaut, contrôle automatique.
7. **Entrées** : navigation à arêtes explicites puis spatiale, focus par joueur, IME, tout en
   commandes.
8. **Localisation** : Fluent + ICU4X derrière nos types, droite à gauche par « début/fin ».
9. **Composition** : interface à la résolution de l'écran, au blanc de papier, après la mise à
   l'échelle.

**Pourquoi cela bat ce qui existe.** Unreal refait tout chaque image ; Unity retient mais
compose ses lots avec des limites de textures et de masques ; Godot a un texte en MSDF ou en
bitmap sans bascule intelligente, un lecteur d'écran expérimental ; les bibliothèques Rust
(egui, Iced, Masonry) n'ont ni notre multijoueur, ni notre pilotage, ni un budget d'image écrit.
Aucune ne combine les cinq : coût nul au repos prouvé, texte exact à toute échelle, arbre
accessible par défaut, interface dans le monde presque gratuite, interface pilotable
[inférence].

**Ce qui reste un pari, à mesurer** :

| Pari | Banc |
|------|------|
| un rendu hybride (atlas + courbes) bat chaque chemin seul en netteté et en coût | `prep-ui-texte` |
| Taffy plus drapeaux sales tient le budget de 1 ms pour 10 000 éléments avec 1 % de changement | `prep-ui-mise-en-page` |
| la couche en texture ou les instances conservées coûtent moins en énergie à 4K, 120 Hz | `prep-ui-couche` |
| `vello_gpu` assez stable pour les panneaux vectoriels de l'éditeur | `prep-ui-vecteurs` |
| un arbre accessible à la demande coûte zéro quand aucune technologie d'assistance n'est connectée | `prep-ui-a11y` |

---

## 4. Par plateforme

| Plateforme | Ce qui change pour l'interface | État |
|------------|-------------------------------|------|
| **macOS** (Metal) | VoiceOver par AccessKit ; polices système riches (Fontique l'énumère par CoreText depuis 2026) ; écrans denses, souvent 2× [source : Linebender 2026 Q1, `parley#536`] | seule plateforme mesurable ici |
| **iOS** | adaptateur AccessKit iOS 0.2.2 (jeune) ; clavier logiciel et IME : winit incomplet ; zones sûres | conçu sans être mesuré ; IME à vérifier |
| **Windows** | Narrator par UI Automation (adaptateur 0.35.2) ; lecture du réglage haut contraste et de l'échelle de texte du système ; ClearType libre de brevets | conçu sans être mesuré |
| **Linux** | AT-SPI (adaptateur 0.24.1), Orca ; polices selon la distribution (repli incertain) ; Wayland et X11 | conçu sans être mesuré |
| **Android** | adaptateur 0.9.1 (TalkBack) ; IME seulement avec GameActivity (winit) ; ppp de 100 à 600 : tailles en dp, échelle linéaire (XAG 101) ; polices système peu fiables | conçu sans être mesuré |
| **Web (export)** | pas d'arbre accessible AccessKit (« prévu »). L'export convertit l'arbre en éléments de page avec ARIA : c'est la voie de l'export (P8b), sans HTML dans le moteur natif | à étudier en P8b [non vérifié] |
| **Xbox, PlayStation, Switch** | manette seule, distance de salon (26 px à 1080p, XAG 101), zones sûres de télévision, lecteur d'écran **intégré** : AccessKit n'a pas d'adaptateur console ; les API de voix des kits sont confidentielles | chemin écrit, **bloqué visible** jusqu'au kit (DEC-142) |
| **Réalité virtuelle** (OpenXR, visionOS, Quest) | couches de compositeur, texte en courbes ou en texture mipmappée ; entrées par rayon, main, regard | module `xr` (T-XR) ; non mesuré |
| **Écrans** | 60 à 240 Hz et fréquence variable ; SDR, HDR10, scRGB ; densité de 1× à 3× ; échelle entière ou fractionnaire | l'atlas dépend de l'échelle : chemin courbes pour les échelles fractionnaires (§2.4) |
| **Sans carte graphique, tests** | `vello_cpu` + rendu CPU des courbes pour les captures et la CI | sans fenêtre (EX-15) |

---

## 5. Ce que les designs déjà écrits doivent prévoir, maintenant

Les designs de P1 sont dans `docs/design/`. Les sections ci-dessous sont celles que je
propose d'amender **avant leur validation** ; chaque point est une réserve, pas du code de
l'interface.

| Design | Section | Réserve proposée |
|--------|---------|------------------|
| `ecs.md` | relations et suivi des changements | l'arbre d'interface est une relation parent-enfant de première classe (T-ECS-2) avec index inverse ; le suivi de changement est **par composant**, pour que l'interface s'abonne à un champ sans lire tout |
| `ecs.md` | opérations en masse | créer et détruire des écrans entiers depuis un modèle (T-ECS-3) : EX-8 de la spec |
| `frame.md` | §3.12, horloge de l'interface ; ordre de la frame | une étape « interface » après la simulation, avant la présentation, avec un **budget en temps** réglable ; les tâches de mise en forme et de mise en page sont de fond ; **jamais** dans la photo du monde |
| `commandes.md` | §3.10 « L'interface est un client » | espace de noms `ui.*` réservé ; chaque élément a un **chemin stable** ; les actions d'assistance (activer, cocher, saisir) passent par les mêmes commandes ; test de parité |
| `reglages.md` | portées | une **portée « utilisateur »** (profil) distincte du projet, pour taille de texte, contraste, filtre de daltonisme, réduction de mouvement, sous-titres ; lue de la plateforme au premier lancement |
| `core.md` | modules (§3), mémoire | modules `ui`, `ui-texte`, `ui-accessibilite`, `ui-debogage`, `ui-vecteurs` ; une arène d'interface réinitialisée par étape (EX-4) |
| `scene.md` | document de scène | un écran d'interface est un **document** à identifiants stables (liaison, accessibilité, localisation) ; clés de texte, jamais de chaîne en dur |

---

## 6. Où le reste se range, chantier par chantier

Le détail en une ligne par chantier est en §9 ; ici, ce qui n'y tient pas.

- **P1** : les sept réserves de la §5 ; famille d'identifiants `T-UI` à ouvrir.
- **P2** : lecture des réglages système (échelle de texte, haut contraste, réduction de
  mouvement, lecteur d'écran actif, zones sûres) ; manette (`gilrs`), tactile, IME,
  presse-papiers ; HDR et blanc de papier (T-LAT-12) ; curseur matériel.
- **P3b** (cœur de l'étude) : le design `interface-de-jeu.md` reprend la §3 ; les bancs
  `prep-ui-*` passent avant la validation (DEC-107).
- **P6b** : panneaux du monde (trois modes), liaison HUD par abonnements, lecteur intégré sur
  console, sous-titres, contrôles XAG automatiques.
- **P8b** : l'arbre devient des éléments de page avec ARIA ; polices, emoji, texte tracé.

---

## 7. Bancs de préparation à écrire avant de choisir (machine de mesure : M2 Max, Metal)

Chaque banc publie matériel, commande et commit (règle d'or DEC-148). Un seul à la fois.

| Banc | Question | Mesures |
|------|----------|---------|
| `prep-ui-mise-en-page` | Taffy plus drapeaux sales contre une mise en page maison à arène | 1 000, 10 000, 50 000 éléments ; 0 %, 1 %, 10 % modifiés ; µs par image ; allocations (zéro attendu) |
| `prep-ui-texte` | atlas « hinté » contre courbes exactes contre MSDF contre chemin Vello | netteté à 12, 14, 16, 24, 48 px et à 100 %, 150 %, 200 % d'échelle, comparée à un rendu de référence (erreur moyenne) ; ms GPU pour 5 000 glyphes à 1080p et 4K ; mémoire ; première apparition d'un glyphe |
| `prep-ui-ecritures` | mise en forme des écritures complexes | arabe, hébreu, hindi, thaï, chinois, japonais, coréen, emoji ; µs par 1 000 caractères ; exactitude contre une référence ; texte mélangé gauche-droite et droite-gauche |
| `prep-ui-couche` | instances conservées contre texture d'interface rafraîchie contre redessin complet | 1080p et 4K ; HUD clairsemé, menu plein ; énergie par image ; GPU ms ; écriture de mémoire |
| `prep-ui-vecteurs` | `vello_gpu`, `vello_cpu`, maillage `lyon` en cache, courbes exactes | 100 à 10 000 chemins ; stabilité et coût ; empreinte mémoire |
| `prep-ui-reactivite` | abonnements sur suivi de changement de l'ECS contre signaux | 10 000 liaisons, 1 % changent ; µs de propagation ; zéro lecture à vide |
| `prep-ui-a11y` | coût de l'arbre accessible, technologie connectée ou non | 10 000 éléments ; poussée complète, poussée incrémentale, aucun client |
| `prep-ui-monde` | panneaux du monde : texture sale seulement, courbes directes | 1, 16, 64 panneaux ; immobiles et animés ; scintillement en mouvement (variation image à image) |

Les bancs de plateforme absente (Windows, Linux, Android, iOS, consoles, XR) sont « conçus sans
être mesurés » jusqu'à une machine qui les porte. **Test, pas banc** : déterminisme de la
navigation spatiale, ordre de focus, contrôles de contraste et de taille XAG sur chaque écran.

---

## 8. Les dix recommandations

1. **Arbre retenu dans l'ECS, abonnements, jamais de sondage**, drapeaux sales par aspect ;
   mode immédiat seulement comme module de débogage éteint (DEC-030 confirmé).
2. **Taffy derrière nos types**, avec frontières de recalcul ; banc contre une mise en page maison
   avant de figer.
3. **Pile de texte Parley** (Fontique, HarfRust, Skrifa, ICU4X), toutes permissives, mise en forme
   sur tâche de fond, mise en cache par contenu.
4. **Glyphes à deux chemins** : atlas « hinté » pour le corps de texte, courbes exactes de
   la famille Slug pour le reste, depuis que son brevet est public (2026-03-17) ; MSDF écarté
   comme défaut.
5. **Formes par instances en une passe** ; icônes comme glyphes ; **Vello en module** facultatif
   (CPU pour les captures et les tests, GPU pour les panneaux vectoriels de l'éditeur).
6. **Accessibilité dans le modèle de données** : arbre AccessKit à la demande, lecteur intégré
   pour les consoles, réglages d'utilisateur, minimums XAG par défaut, contrôles automatiques.
7. **Navigation à arêtes explicites puis spatiale**, un focus par joueur, IME, tactile ; toute
   action est une commande à chemin stable.
8. **Localisation** par Fluent et ICU4X derrière nos types ; mise en page « début/fin » ;
   pseudo-localisation en contrôle.
9. **Interface composée à la résolution de l'écran, au blanc de papier, après la mise à
   l'échelle** ; couche gardée tranchée par banc (instances ou texture).
10. **Panneaux du monde à trois modes** (texture sale seulement, courbes directes, couche de
    compositeur en réalité virtuelle), coût nul au repos ; interface hors de la simulation.

---

## 9. Changements proposés, chantier par chantier

| Chantier | Changement en une ligne |
|----------|------------------------|
| **P1** `ecs.md` | arbre d'interface en relation de première classe, suivi de changement par composant |
| **P1** `frame.md` | étape « interface » avec budget réglable, tâches de fond, hors de la photo |
| **P1** `commandes.md` | espace `ui.*`, chemins stables, actions d'assistance par commandes |
| **P1** `reglages.md` | portée « utilisateur » pour les réglages d'accessibilité |
| **P1** `core.md`, `scene.md` | modules `ui*`, arène d'interface, documents d'écran à identifiants stables |
| **P2** | réglages système, manette, tactile, IME, HDR et blanc de papier |
| **P3** | passe d'interface instanciée après la mise à l'échelle, shader de courbes réservé |
| **P3b** | design `interface-de-jeu.md` : §3 et les huit bancs `prep-ui-*` avant la porte |
| **P4** | polices, icônes, courbes de glyphes cuites, tables de messages |
| **P6b** | panneaux du monde, HUD, lecteur sur console, sous-titres, contrôles XAG |
| **P7** | liaisons typées, sans script |
| **P8**, **P8b**, **P9**, **P9c**, **P11** | Vello en module ; conversion ARIA ; vues répliquées ; diffusion et XR |

---

## 10. Questions pour le mainteneur (recommandation en premier)

1. **Texte : un rendu à deux chemins (atlas net pour le corps de texte, courbes exactes pour le
   reste) ?** *Recommandé : oui, décidé par le banc `prep-ui-texte` ;* si le banc montre que les
   courbes seules suffisent, on garde un seul chemin. Autre option : tout en MSDF (plus simple,
   moins net).
2. **Mise en page : Taffy derrière nos types d'abord ?** *Recommandé : oui.* Autre : une mise en page
   écrite par nous dès le départ (plus de travail, gain à prouver).
3. **Vello comme module facultatif ?** *Recommandé : oui, jamais sur le chemin du jeu.* Autre :
   l'écarter, tout tracer nous-mêmes.
4. **Lecteur d'écran intégré pour les consoles ?** *Recommandé : oui, écrit, bloqué visible
   jusqu'aux kits.* Autre : attendre les kits.
5. **Localisation : Fluent d'abord, MF2 plus tard ?** *Recommandé : oui.*
6. **Polices : un jeu minimal livré avec le jeu, le reste en repli système ?** *Recommandé :
   oui.* La licence des polices livrées (les licences de polices ouvertes ne sont pas dans la liste
   de `deny.toml`, qui ne regarde que les crates) est à valider par vous : [non vérifié] pour
   chaque police.
7. **Minimums d'accessibilité (XAG 101 et 102, GAG de base) comme valeurs par défaut ?**
   *Recommandé : oui.* Autre : tout en option.
8. **Un petit mode immédiat de débogage, éteint par défaut ?** *Recommandé : oui* (module).

---

## 11. Ce qui n'est pas vérifié

- **Aucun chiffre du moteur** : aucun banc n'a été lancé ; tous les chiffres sont ceux des
  projets cités, sur leur matériel.
- Brevet Loop-Blinn : date d'expiration lue seulement dans un fil de discussion.
- Brevets sur le sous-pixel hors ClearType, sur l'encodage de glyphes, sur la navigation spatiale,
  sur les cartes de distance : aucune recherche d'antériorité faite ; à faire relire avec
  `etude-brevets-rendu.md`.
- Licence de `hb-gpu`, de RmlUi, de Dear ImGui, de Godot, de Clay, de msdfgen : de mémoire.
- Arbre transitif complet des dépendances (seules les dépendances directes ont été relevées).
- État de MF2 dans ICU4X ; maintenance de Fluent depuis mai 2025 ; état de `tts`.
- Support des écritures complexes écriture par écriture ; qualité de HarfRust sur arabe, hindi.
- Tailles de texte minimales en réalité virtuelle (aucune consigne Meta ou OpenXR lue).
- API de synthèse vocale et de zone sûre des kits console (confidentielles).
- Valeurs des réglages système d'accessibilité (échelle de texte, réduction de mouvement) par
  plateforme.
- Interaction de l'interface avec le DLSS, le FSR et le XeSS.
- Réalité des performances de `vello_gpu` face à Skia sur GPU : aucun banc public lu.
- Droit : application exacte de l'EAA aux jeux, à lire dans le texte officiel.
- Quel pourcentage du texte d'un jeu type tient au corps de texte, base du pari de la §2.4.

---

## Sources principales (consultées le 2026-11-18)

Brevet et rendu de courbes : terathon.com « A Decade of Slug » (2026-03-17), hackaday.com
(2026-03-20), PR 5878 de HarfBuzz, Lengyel JCGT 6(2) 2017, gabdube.github.io, Chlumský CGF
2018, doc Godot « Using fonts », freetype.org/patents.html, patents.google.com US7564459B2.
Pile Rust : linebender.org/blog (2026 Q1, décembre 2025), README de Vello, Parley, Masonry,
Taffy, AccessKit, Clay, versions et licences de crates.io. Accessibilité : learn.microsoft.com
(XAG 101, 102, 112), gameaccessibilityguidelines.com, godotengine.org/releases/4.5, docs
Unity 6.x, igda-gasig.org, Machado et al. IEEE TVCG 2009. HDR et VR : doc Unity URP,
developer.nvidia.com, doc Godot OpenXR, forums Meta. Navigation : brouillon W3C, docs Gameface.
