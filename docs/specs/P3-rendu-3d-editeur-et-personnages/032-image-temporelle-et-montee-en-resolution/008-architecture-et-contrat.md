# Image temporelle — 3. Architecture et contrat unique (partie 1/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Ce design livre **l'agrandissement d'image** d'une vue : rendre moins de pixels que la sortie, puis
reconstruire une image nette et stable à la définition de la sortie. Il livre aussi tout ce qui
l'entoure : la gigue, le biais de détail des textures, l'historique et ses coupures, la scène qui se
fige, la résolution dynamique et le contrat unique des agrandisseurs, les nôtres comme ceux des
fabricants.

Trois décisions portent tout le reste :

1. **Un seul contrat pour tout agrandisseur** (T-RND-44). Le nôtre, l'agrandisseur simple et ceux des
   fabricants reçoivent les mêmes entrées, rendent la même sortie et suivent la même règle de choix.
   Aucun arrêt brutal : un agrandisseur qui manque est refusé avec sa raison, et la vue prend le
   suivant de sa liste (§3.6).
2. **Un accumulateur normalisé à la définition de la sortie, en deux passes** (T-RND-41). L'historique
   tient une couleur et un poids. Deux « décideurs » règlent ce poids : des règles écrites (étage 1,
   partout) ou un petit réseau sans mémoire cachée (étage 2, T-RND-42, DEC-327). Ils partagent la
   même mémoire : passer de l'un à l'autre ne coupe rien (§3.21, §3.29).
3. **Rien ne tourne quand rien ne change** (T-RND-50, D16). La vue converge, puis sa gigue se fige ;
   l'interrupteur de vue de `014` éteint alors toutes ses passes (§3.19).

La frise d'une image, pour une vue qui agrandit (les sections sont celles de
`014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md` §3.9) :

```text
processeur (avant PlanImageTask)       carte, sections de la vue, dans l'ordre fixe
───────────────────────────────        ─────────────────────────────────────────────────────────────
fraction de la vue (§3.37)             Setup ─ Geometry ─ AfterGeometry ─ Lighting ─ Shadows
gigue, biais de détail (§3.11, §3.12)     (définition de rendu : f × sortie)
coupure ? gel ? (§3.15, §3.19)          ─ Atmosphere ─ Translucent
choix de l'agrandisseur (§3.6)         Resolve  ◀── ce design : préparer, (décider), accumuler
                                           (définition de sortie)
                                        ─ Helpers ─ Export ─ [profondeur de champ, flou de mouvement,
                                           bloom, exposition, tonalité : 024] ─ passe finale (present)
```

Ce design remplit **la seule section `Resolve`**. Il ne déclare aucune passe ailleurs. Il donne aux
autres sections des **valeurs** (gigue, biais de détail, fraction, faits de gel) et des **règles**
(conventions du mouvement, des masques, de la couche transparente), jamais des passes.

### 3.2 Ce qui existe déjà et que ce design réutilise

Règle de DEC-323 : ce qui existe se référence, ne se réécrit pas. Chaque ligne ci-dessous est
**reprise telle quelle**. Ce design n'en écrit aucune autre version.

| Ce qui existe | Où (fichier et section) | Ce que ce design en prend |
|---------------|-------------------------|---------------------------|
| La section `Resolve` d'une vue, et les crochets de section | `014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md` §3.9 ; API `SectionHook`, `ViewResources`, `ViewFacts` : `014-rendu-de-la-scene/007-api-publique.md` | ses passes y sont déclarées par un `SectionHook` ; ses ressources d'entrée sont les poignées de `ViewResources` |
| La vitesse universelle et ses masques réservés | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.15 | l'entrée de mouvement ; ce design en fixe seulement les conventions (§3.5, §3.13) |
| L'interrupteur de vue et le fait `jitter_frozen` | même fichier, §3.17 | le gel de la vue : ce design pose le fait, `014` éteint les passes |
| La profondeur inversée en flottant 32 bits, plan lointain infini | `014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md` §3.8 | la convention de profondeur du contrat |
| Le bloc de caméra, qui porte la gigue | même fichier, §3.8 | ce design calcule la gigue ; le renderer l'écrit dans le bloc |
| Les dérivées exactes reconstruites depuis les sommets | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.14 | le biais de détail s'applique en multipliant ces dérivées : aucun état d'échantillonneur (§3.12) |
| Le rendu relatif à la caméra en deux flottants | `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` §1 et §3.5 | aucun réancrage d'origine à suivre (§3.16) |
| Le mode de référence (`render.reference.render`) | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.19 | la vérité des mires et la cible des données d'entraînement (§3.35) |
| La vue exportée, linéaire en demi-flottants | même fichier, §3.20 | le format de la sortie de `Resolve` |
| Les historiques possédés par le graphe, à deux couches | `012-graphe-de-rendu/002-architecture.md` §3.6 ; `005-api-publique.md` (`history`, `previous`, `current`) | tout historique de ce design est un historique du graphe |
| L'alias des historiques dans le temps | `012-graphe-de-rendu/003-memoire-des-transitoires.md` (« L'alias des historiques dans le temps ») | une seule couche reste vivante entre deux images (§6) |
| L'étendue lue à chaque image, sous une capacité | `012-graphe-de-rendu/002-architecture.md` §3.9 | la résolution fixe ; la résolution dynamique demande une forme de plus (R-U1, §13) |
| Le calcul asynchrone mesuré (`async_candidate`, politique mesurée) | `012-graphe-de-rendu/005-api-publique.md` ; `MeasuredPolicy` | la passe de préparation est candidate ; le graphe décide par la mesure |
| Les recettes de shaders à axes, la porte de chargement | `013-shaders-et-pipelines/005-api-publique.md` (`RecipeDecl`, `AxisKind`, `LoadGate`) | toutes les variantes de ce design sont des axes `Constant`, préparées au chargement (EX-15) |
| Le temps de la carte par sortie, l'étalonnage des horloges | `P2-…/010-carte-graphique/amendements/074-le-temps-de-la-carte-contrat-etalonnage-appariement.md` lignes 1, 9 (c) | la mesure de la résolution dynamique (§3.39) |
| Le temps de la carte publié avec son image et son retard | `P2-…/011-affichage-a-l-ecran-et-latence/022-presentation-le-rythme-des-images.md` §3.12 (« La résolution dynamique et la boucle de mesure ») | le retard de la mesure est connu, en images |
| La table des capacités (`cooperative_matrix`, `async_compute`, `timing`) | `P2-…/010-carte-graphique/amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md` | les chemins de l'étage 2 et de la mesure (§3.9) |
| Les mesures d'image (FLIP en Rust, résidu de traînée, part qui scintille) | `P2-…/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (lot `mires-L2`, module `measure`) | les juges des bancs B1, B4, B5 |
| Les mires `motion-reprojection` et `fine-detail-flicker`, et leurs lots | `014-rendu-de-la-scene/011-decoupage-en-lots.md` (`mires-rendu-mouvement`, `mires-rendu-scintillement`) | les juges des lots de ce design ; ce design n'écrit que la mire qui manque (`ghost-resolve`) |
| La passe finale et sa courbe `neutral` | `014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md` §3.20 | rien : la tonalité n'est pas de ce design |
| Le panneau « Qualité » de l'éditeur et sa section « Résolution » | `crates/t3dd_editor/src/panels.rs` (`QUALITY_SECTIONS`) | ses lignes d'agrandissement y vont (§9, « Dans l'éditeur ») |
| La crate vide `t3dd_upscale`, son manifeste | `crates/t3dd_upscale/Cargo.toml` | la crate de ce design ; le lot L1 repointe son champ `design` vers ce fichier |

### 3.2 bis Ce que l'éditeur a déjà : six modes et deux champs, reliés aux réglages

Le panneau « Qualité » de l'éditeur a **déjà** une section « Résolution » : six modes
(`crates/t3dd_editor/src/panels.rs`, `RESOLUTION_MODES` et `RESOLUTION_SHARES`, lignes 1254 à 1268 ;
parts par côté : aucune pour le mode du moteur, puis 100, 67, 59, 50 et 33 %, les fractions 1, 1/1,5,
1/1,7, 1/2 et 1/3 de l'éditeur web) et deux champs, « Échelle » (33 à 100 %) et « Adaptative »
(interrupteur, éteint) (`crates/t3dd_editor/src/sample_data.rs`, `RESOLUTION_FIELDS`, ligne 955). Ce
design **ne crée ni mode ni champ**. Il dit quel réglage chacun écrit ; le lot L5 branche ces lignes
existantes sur les réglages (aujourd'hui, ce sont des données d'exemple).

| Ligne existante de l'éditeur | Part par côté | Réglages écrits |
|------------------------------|---------------|-----------------|
| `ModeStandard` (celui du moteur) | aucune | `upscale.fraction.mode` revient à son défaut (DEC-336 : `dynamic` aux niveaux de jeu, `fixed` pour les films) ; `upscale.method = auto` |
| `ModeNative` | 100 % | `upscale.fraction.mode = fixed`, `upscale.fraction = 16/16` ; `upscale.vendor.quality = quality` |
| `ModeSharp` | 67 % | `fixed`, `11/16` (0,6875 : le plus petit pas `k/16` au moins égal à la part) ; `upscale.vendor.quality = quality` |
| `ModeMixed` | 59 % | `fixed`, `10/16` (0,625) ; `upscale.vendor.quality = balanced` |
| `ModeFast` | 50 % | `fixed`, `8/16` ; `upscale.vendor.quality = performance` |
| `ModeTurbo` | 33 % | `fixed`, `6/16` (0,375) ; `upscale.vendor.quality = ultra_performance` |
| champ `QualityScale` (« Échelle ») | 33 à 100 % | `upscale.fraction` (le plus petit pas `k/D` au moins égal à la valeur) ; le mode passe à « personnalisé » dans la ligne affichée, sans mode neuf : seule la valeur se lit |
| champ `QualityDynamic` (« Adaptative ») | — | `upscale.fraction.mode = dynamic` (allumé) ou `fixed` (éteint) |

**Les bornes** (REG-6). Le défaut de `upscale.fraction.min` vaut 6/16 à tous les niveaux : chaque mode
et toute valeur du champ « Échelle » (33 % donne 6/16) s'écrivent donc sans refus. Un projet qui relève
`upscale.fraction.min` au-dessus d'un mode voit ce mode **bloqué et dit** dans le panneau (la ligne
nomme le réglage qui le bloque) ; l'écriture par commande est refusée avec la plage admise.

Les rapports 1, 1,5, 1,7, 2 et 3 sont aussi ceux que publie FSR 4.1.2 pour ses modes (« Scaling modes » :
NativeAA, Quality, Balanced, Performance, Ultra performance ; manuel lu le 2026-12-18) : la
correspondance avec `upscale.vendor.quality` en découle. Les
réglages restent la seule source : un projet qui écrit `upscale.fraction` par commande voit la ligne
du panneau suivre.

### 3.3 Qui possède quoi : les frontières avec les sujets voisins

Aucun recouvrement. Une ligne par chose ; une seule colonne « possède » par ligne.

| Chose | Possédée par | Ce que ce design en fait |
|-------|--------------|--------------------------|
| La passe de vitesse, le format physique de sa cible | `014` (§3.15) | il lit ; il fixe les conventions logiques (§3.5) et demande leur écriture dans le texte de `014` (R-U3) |
| Le masque d'animation de pixel et la réactivité d'une matière (valeurs par matière) | `015` éclairage et matières : la table GPU unique des matières (DEC-325, Q-7) | un seul écrivain des bits du masque : la passe `material_classify` de `015` (`015-…/018-structure-de-l-image-apres-la-geometrie.md` §3.8 ; `019-…` « Les masques pour l'agrandisseur ») ; ce design les **lit**, n'écrit rien |
| La couche transparente (couleur prémultipliée et transmittance), l'ordre de la transparence | `024` ombres, ciel et image (EX-13 de sa spec) | il lit cette couche ; il en tire la réactivité (§3.24) |
| L'exposition, la pré-exposition dans l'image, sans copie vers le processeur | `024` (EX-15 de sa spec) | il lit le tampon d'état d'exposition ; absent, il lie une constante neutre (§3.18) |
| La profondeur de champ (**après** l'agrandissement par défaut) | `024` (DEC-331, qui révise DEC-324 Q-4) | elle lit la couleur de vue à la définition de sortie ; ce design n'en sait rien ; l'ordre « avant » reste possible par un réglage de `024`, seulement pour le banc B7, qui compare les deux ordres |
| Le flou de mouvement (après l'agrandissement, pleine définition) | `024` (DEC-326 Q-11) | il peut lire la vitesse dilatée de ce design (§3.22) ; il n'est pas lancé ici |
| Le bloom, l'exposition automatique, leurs copies réduites | `024` | aucune copie réduite produite ici (EX-12, §2) |
| La netteté de sortie, le grain, le bruit de lissage de sortie | `024` | rien ici ; aucun effet de style n'entre dans l'historique (T-RND-48) |
| La tonalité et la fonction de transfert de l'écran | `present` (passe finale) et `024` | rien ici |
| Le point d'accroche de la génération d'images, le rythme | `presentation` (P2, §3.12 : `frame_generation()`) et le module de T-RND-11 | ce design ne fait que donner ses entrées (§3.51) |
| Les niveaux de rendu, leur choix selon l'appareil | `niveaux-de-rendu` (P3, `t3dd_render_levels`, design à écrire) | il déclare une valeur par niveau pour chacun de ses réglages (§9) ; il émet un fait de saturation de la résolution dynamique (§3.42) |
| La résolution dynamique (fraction d'une vue, sa boucle) | **ce design** (`t3dd_upscale`) | §3.37 à §3.43 |
| La gigue, le biais de détail, l'historique, ses coupures, le gel | **ce design** | §3.11 à §3.20 |
| Les agrandisseurs (le nôtre, l'agrandisseur simple, ceux des fabricants) | **ce design** | §3.21 à §3.36, §3.44 à §3.50 |
| Le mode de référence (accumulation sans historique) | `014` (§3.19) | il le prend comme vérité et comme cible d'entraînement |
| Les mesures d'image (FLIP, traînée, scintillement) | `mires` (P2, module `measure`) | il les appelle dans ses bancs |

### 3.4 Module au choix ou socle (DEC-101)

L'agrandissement est **un ensemble de modules au choix**. Aucun n'est du socle : un outil qui rend une
vignette, un configurateur en définition native ou un projet qui ne veut pas d'agrandissement s'en
passe.

| Module (crate) | Rôle | Actif par défaut dans un projet neuf ? | Requiert | Pourquoi ce défaut |
|----------------|------|:---:|----------|---------------------|
| `upscale` (`t3dd_upscale`) | contrat, gigue, biais de détail, historique, coupures, gel, résolution fixe et dynamique, étage 1, agrandisseur simple | oui | `render` (`014`), `render_graph`, `shader` | sans lui, l'image est crénelée : l'anticrénelage du moteur vient de l'agrandisseur temporel (`014` §3.14, « pas d'anticrénelage par échantillons multiples ») |
| `upscale_learned` (`t3dd_upscale_learned`) | étage 2 : le décideur appris et ses poids | **non, tant que B1 à B3 n'ont pas parlé** ; le défaut se fixe par la mesure (REG-3) | `upscale` | DEC-163 : le réseau vient « après les bancs B1 à B3 » |
| `upscale_metalfx` (`t3dd_upscale_metalfx`) | adaptateur de MetalFX | non | `upscale` ; plateforme Apple | DEC-163, T-RND-44 : modules éteints, choisis à la mesure |
| `upscale_dlss` (`t3dd_upscale_dlss`) | adaptateur de DLSS | non | `upscale` ; Windows ou Linux, carte RTX | idem |
| `upscale_fsr` (`t3dd_upscale_fsr`) | adaptateur de FSR | non | `upscale` ; Windows ou Linux | idem |
| `upscale_xess` (`t3dd_upscale_xess`) | adaptateur de XeSS | non | `upscale` ; Windows | idem |
| outil `t3dd_upscale_train` | entraîne les poids hors du moteur | — (un outil, jamais dans un jeu) | — | DEC-165 |

**Module non pris.** Sans `upscale`, la section `Resolve` est vide (aucune passe, aucun coût) ; la
vue rend à la définition de sa sortie (fraction 1) ; aucune gigue n'est posée (le bloc de caméra la
porte à zéro) ; le fait `jitter_frozen` vaut « pas d'agrandisseur temporel », que `014` §3.17 accepte
déjà. Ses commandes et ses réglages n'existent pas. Une scène qui nomme un réglage `upscale.*` se
charge : la valeur est gardée telle quelle et dite « sans module » par `settings.get`, comme pour tout
module absent (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`). Sans `upscale_learned`, le choix `learned` est **bloqué et dit**
(`upscale.method_refused`, raison `module_not_chosen`) et la vue prend `accumulate`. Sans un module de
fabricant, son choix est bloqué de même.

**Module pris mais éteint pendant le jeu** (`module.disable upscale`) : la section est retirée de la
contribution, hors de l'image (`014` §3.9 : le renderer refait la contribution) ; aucune passe, aucune
mémoire de carte (les historiques sont rendus au graphe), aucun système ordonnancé. Essai
`upscale_off_costs_nothing` (§12).

**Ce qu'il pèse dans un jeu livré.** Mesuré par le lot L1 puis à chaque lot : taille du binaire avec et
sans le module (cible : moins de 1 % du binaire du jeu d'exemple, à mesurer), nombre de pipelines
ajoutés à l'inventaire (§3.26), mémoire de carte par vue (§6).

### 3.5 Le contrat unique d'un agrandisseur

Tout agrandisseur reçoit **les mêmes entrées**, déclarées une fois. Celui qui n'en lit pas une
l'ignore ; le renderer ne casse pas (EX-3). Les entrées sont à la **définition de rendu** (fraction
`f` de la sortie, §3.37), sauf mention.

| Entrée | Format | Produite par | Convention fixée par ce design |
|--------|--------|--------------|--------------------------------|
| couleur de scène | RGBA16F, linéaire, espace de travail `render.working_color_space` (`014` §3.20) | lumière (`015`, ou `shade_plain` de `014`), atmosphère (`024`) | **pré-exposée** (multipliée par la pré-exposition courante) ; avant profondeur de champ (DEC-331), flou de mouvement, bloom, exposition et tonalité (EX-11, INV-8 de la spec) ; sous l'ordre de banc « avant » de B7 seulement : après la profondeur de champ |
| couche transparente | RGBA16F : couleur prémultipliée, transmittance dans A | `024` | facultative ; absente : aucune transparence ; pré-exposée comme la couleur |
| vitesse de la couche transparente (réponse à R-OCI-12 de `024`) | RG16F, définition de rendu | `024` | facultative ; mêmes conventions que le mouvement (UV, vers la position d'avant, sans gigue) ; lue en mode `merged` et pour les fabricants (§3.24) ; absente : le mouvement de l'opaque sert partout |
| profondeur | D32F inversée, plan lointain infini (`014` §3.8) | `014` | tramée **avec** la gigue ; un point se reconstruit avec l'inverse de la projection **avec** gigue (test 3 de §3.13) |
| mouvement | deux demi-flottants (`014` §3.15) | `014`, passe `velocity` | en unités de la vue (UV dans [0, 1]), **vers la position d'avant** (uv d'avant − uv courante), **sans gigue** : les deux gigues sont retirées (tests 1 et 2 de §3.13) |
| delta de profondeur | un demi-flottant (`014` §3.15) | `014` | profondeur inversée de ce point dans l'image d'avant, moins sa profondeur courante |
| masques | un octet par pixel (`014` §3.15) | **un seul écrivain** : la passe `material_classify` de `015`, qui lit la table des matières (`015-…/018-…` §3.8) | bits 0 à 3 : réactivité de la matière (0 à 15, lue `/15`) ; bit 4 : animation de pixel ; bit 5 : mouvement inconnu (« pas de vitesse », INV-10), demande **ouverte** à `015` (R-U5, non prise à ce jour) : à zéro tant que `015` ne l'a pas accordée ; bits 6 et 7 : réservés, à zéro ; ce design ne fait que lire |
| tampon de visibilité | deux plans (`014` §3.14) | `014` | lu seulement pour le masque des objets fins (§3.25), aux niveaux moyens et hauts (DEC-324 Q-1) |
| état d'exposition | 16 octets : pré-exposition courante, pré-exposition d'avant, exposition, version | `024` | absent : une constante (1, 1, 1, 0) que ce design lie lui-même (§3.18) |
| constantes de vue | bloc de `view_setup` (`014` §3.8) | `014` | portent la gigue (pixels de rendu), les matrices courantes et d'avant, avec et sans gigue |
| gigue, indice, longueur | trois nombres par vue et par image | **ce design** (§3.11) | pixels de rendu, dans [−0,5 ; 0,5[ |
| coupure | un drapeau et sa cause par vue et par image | **ce design** (§3.15) | causes uniques et observables (EX-7) |
| rectangles de rendu et de sortie | deux étendues | **ce design** (§3.37) | origine (0, 0) ; une vue a ses propres textures |

**Sorties.** Une seule obligation :

| Sortie | Format | Règle |
|--------|--------|-------|
| couleur de la vue | RGBA16F, linéaire, pré-exposée, **à l'étendue de la sortie** | écrite dans la couleur de vue que lisent `Helpers` et `Export` (`014` §3.18, §3.20) ; une sortie d'une autre étendue est un **refus** (`upscale.vendor_contract_broken`), jamais une image fausse |
| historique de couleur (lisible à l'image suivante) | celui de l'agrandisseur | lu à l'image suivante par les reflets d'écran de `lumiere-indirecte` (P10), seul lecteur (la passe `shading_rate` de `015` ne lit jamais l'image d'avant) (EX-13) par une poignée `previous_resolved` (§3.14) |
| compteurs | part de pixels rejetés, part sans historique | lus par le gel et la détection de coupure (§3.15, §3.19) |

**Bornes publiées.** Chaque agrandisseur déclare sa plage de fraction (`f_min`, `f_max`), lue sur
l'appareil quand elle en dépend (MetalFX annonce une échelle minimale et maximale : spec §15). La
résolution dynamique ne sort jamais de l'intersection de cette plage et des réglages (EX-9, INV-4).

**Identité de l'historique.** Chaque agrandisseur a une **identité d'historique** : un nom et une
version de format. Un historique n'est jamais donné à une identité différente (INV-7). L'étage 1 et
l'étage 2 partagent la même identité (`accumulator`, version 1) : passer de l'un à l'autre garde
l'historique (§3.29).

**Ce que le contrat donne de plus que celui de l'app de référence** (TSR-F1) : les masques de
réactivité et d'animation de pixel, la couche transparente séparée et sa réactivité tirée, le masque
des objets fins, le fait « mouvement inconnu », et le tampon d'exposition ; tous ignorables.

### 3.6 Choisir l'agrandisseur d'une vue : une règle, jamais un arrêt (EX-17)

**La règle.** Chaque vue a une **méthode voulue** (`upscale.method`, réglage de portée projet,
plateforme, scène ou utilisateur) et une **liste de repli** (`upscale.fallback`). Au point de service
qui précède l'image, le module résout la méthode **effective** :

1. la méthode voulue, si son module est pris, si sa capacité est présente (§3.9), si sa licence est
   acceptée par le projet (modules de fabricant), si la vue l'admet (une vue `Capture` sans historique
   n'admet qu'un agrandisseur sans historique) et si la fraction voulue est dans ses bornes ;
2. sinon le premier de la liste de repli qui passe les mêmes tests ;
3. sinon `simple` (l'agrandisseur sans historique), qui passe toujours.

Chaque refus est **dit** : l'événement `upscale.method_refused` porte la méthode, la vue et la raison
(`module_not_chosen`, `capability_missing`, `licence_not_accepted`, `view_kind`, `out_of_bounds`,
`vendor_failed`, `editor_process` : un fabricant n'est jamais chargé dans le processus de l'éditeur,
DEC-340). Le résultat se lit par `upscale.status`. **Il n'existe ni assertion ni arrêt**
quand deux agrandisseurs se disputent une vue : il n'y en a jamais deux, la règle en choisit un.

**Une seule méthode par vue et par image.** Changer de méthode est une opération hors de l'image :
le renderer refait la contribution de la sortie (`014` §3.9), le graphe la recompile en fond ; la vue
garde l'ancienne méthode jusqu'à l'échange. Le changement coupe l'historique **seulement si
l'identité change** (cause `method_changed`, EX-6).

**`off`.** La méthode `off` veut dire « aucun agrandissement » : la vue rend à la définition de sa
sortie (fraction 16/16 forcée, `upscale.fraction.*` sans effet et dit), sans gigue, sans historique ;
la section `Resolve` ne déclare qu'une copie de la couleur de scène vers la couleur de vue (aucune
passe si R-U2 fait des deux une seule texture quand les étendues sont égales). `off` ne passe jamais
par la liste de repli : il est toujours admis. Les vues `Capture` et les reflets plans prennent `off`,
`simple` ou `edge_antialias` selon leur fraction et leur réglage. Essai `off_method_renders_at_output_definition`.

**`metalfx_spatial`.** L'agrandisseur spatial de MetalFX, sans historique, derrière le même contrat
(§3.46) ; admis seulement sur Metal, comme `simple` ailleurs.

**`edge_antialias`.** L'anticrénelage sans historique à pleine définition (CMAA2 ou SMAA, §3.28 ter),
derrière le même contrat : fraction 16/16 forcée, sans gigue, sans historique. Admis sur toutes les
plateformes ; c'est la méthode des captures, des reflets plans et des vues techniques qui veulent des
bords doux sans historique.

**`auto`.** La méthode `auto` vaut `accumulate` en P3. Elle vaudra `learned` sur les appareils où B1
à B3 montrent un gain, par une règle sur les capacités lues, jamais par un nom de machine (DEC-148).
Un fabricant n'entre dans `auto` que s'il gagne à la mesure (DEC-130, T-RND-44).

### 3.7 L'ordre dans une image, et ce qui dépend de lui

| Étape | Section (`014` §3.9) | Définition | Écrit par | Lit |
|-------|----------------------|------------|-----------|-----|
| gigue, fraction, coupure, gel, méthode | processeur, au point de service | — | ce design | réglages, caméras, temps de carte |
| tramage, vitesse et masques | `Geometry`, `AfterGeometry` | rendu | `014` | gigue (bloc de caméra) |
| lumière, ombres, atmosphère | `Lighting` … `Atmosphere` | rendu | `015`, `024` | biais de détail (constantes de vue) |
| couche transparente | `Translucent` | rendu | `024` | — |
| profondeur de champ, ordre de banc « avant » seulement (B7) | ancre `before_upscale` au début de `Resolve`, rang réservé à `024` | rendu | `024` | — |
| préparer (`upscale_prepare`) | `Resolve` | rendu | ce design | profondeur, mouvement, masques, visibilité, historique de profondeur |
| décider (`upscale_decide`, étage 2 seulement) | `Resolve` | rendu, puis ½ et ¼ | ce design | sorties de préparer, historique de couleur |
| accumuler (`upscale_accumulate`) | `Resolve` | sortie | ce design | tout ce qui précède |
| aides, sortie | `Helpers`, `Export` | sortie | `014` | couleur de vue |
| profondeur de champ (défaut, DEC-331), flou de mouvement (DEC-326), bloom, exposition, tonalité | après `Export`, dans la chaîne de `024` | sortie | `024`, `present` | couleur de vue ; profondeur et vitesse dilatée (facultatif) |

**Le rang de la profondeur de champ.** DEC-331 (2026-12-18) révise DEC-324 Q-4 : la profondeur de
champ vient **après** l'agrandissement, par défaut. Source : AMD, FSR 4.1.2, tableau « Post processing
B » (https://gpuopen.com/manuals/fsr_sdk/techniques/super-resolution-ml/, cité par DEC-331). Deux
autres avis vont dans le même sens : Arm déclare l'ordre « profondeur de champ puis agrandisseur »
**expérimental** (étude, partie 4, §5, [S53]) ; Sony note que les effets faits avant l'agrandisseur
rendent la reconstruction plus dure (même endroit, [S48]). Ce design ne la voit donc pas : elle lit la
couleur de vue de sortie, comme le flou de mouvement (DEC-326).

**Le banc B7 compare les deux ordres.** Pour cela seulement, ce design réserve dans la section
`Resolve` une **ancre** `before_upscale` (`anchor_after` de `012`). `024` y pose sa passe quand son
réglage de banc demande l'ordre « avant ». Hors de ce réglage, l'ancre est vide et ne coûte rien. B7
mesure le temps de carte des deux ordres et la qualité (FLIP contre le mode de référence, stabilité
sur `fine-detail-flicker`). Le défaut ne change que si B7 montre un gain au-delà du bruit, et le
mainteneur tranche.

### 3.8 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé de la machine. Tout se lit au démarrage : capacités de la carte (§3.9), étendue de
la sortie, cadence de l'écran, temps de la carte mesuré.

| Machine | Ce que la règle du design donne |
|---------|----------------------------------|
| GPU intégré modeste, un ou deux cœurs, mémoire partagée | étage 1 seul ; deux passes de calcul par vue ; historique de 5 octets par pixel de sortie ; fraction fixée par un budget de pixels (`upscale.fraction.mode = pixel_budget`) ; la résolution dynamique tourne si la mesure du temps de carte existe, sinon elle est bloquée et dite (`timing` absent) |
| mobile à mémoire en tuiles | mêmes deux passes ; la passe d'accumulation lit son voisinage en mémoire partagée de groupe, jamais deux fois en mémoire vidéo ; aucune passe en plus à basse définition |
| carte de bureau moyenne | étage 1, ou étage 2 taille S par produit scalaire entier 8 bits si la capacité est lue et si B3 la trouve gagnante |
| carte à unités matricielles | étage 2, taille M ou L, chemin `cooperative_matrix` (§3.33) |
| plusieurs vues (écran partagé, éditeur à quatre vues) | un historique par vue (DEC-324 Q-11) ; aucun partage ; le coût monte avec les pixels de sortie de chaque vue |
| écran à haute cadence (240 Hz et plus) | le budget de la résolution dynamique suit la période lue de l'écran (§3.38) ; la longueur de gigue ne dépend pas de la cadence |
| plusieurs cartes | une vue est servie par une carte ; ses historiques y vivent ; aucune copie entre cartes (le graphe le garantit, `012`) |
| écran très large (8K et plus) | l'historique de 5 octets par pixel reste sous la taille maximale d'une ressource lue sur l'appareil ; au-delà, la vue est refusée avec sa raison et prend `simple` (jamais un plantage) |

Les chiffres de la machine de mesure ne paraissent qu'en exemple (§6).

### 3.9 Table des chemins (DEC-142, DEC-148)

Une colonne par plateforme ; aucun chemin remis à plus tard. Un chemin sans son matériel est **écrit,
bloqué et dit** (`gpu.path_blocked`, `upscale.methods.list`).

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|-----------------|-----------------|------|
| étage 1 : calcul ordinaire, mémoire partagée de groupe | calcul | calcul | calcul | kit du constructeur | calcul | — (plancher) | mesuré ici (M2 Max) ; ailleurs conçu sans être mesuré |
| opérations de sous-groupe (réduction du min et du max d'une tuile) | opérations d'onde | `subgroup` | `simdgroup` | kit | `subgroups` | mémoire partagée de groupe | demande G-U1 (§13) : capacité `wave_ops` à ajouter à la table de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| arithmétique 16 bits dans les shaders | modèle 6.2 et plus | `shaderFloat16` | `half` natif | kit | `shader-f16` | 32 bits | demande G-U1 : capacité `float16` |
| étage 2, produit scalaire entier 8 bits empaqueté | modèle 6.4 (`dot4add`) | produit scalaire entier (noyau 1.3) | aucune instruction : chemin bloqué | kit | non | `cooperative_matrix` ou calcul 16 bits | demande G-U1 : capacité `int8_dot` ; conçu sans être mesuré sauf Metal (bloqué) |
| étage 2, matrices coopératives | `shader_model_matrix` | `cooperative_matrix` | `tensor` (Metal 4), puis `simdgroup_matrix` | kit | — | calcul 16 bits, puis 32 bits | ligne existante de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; Metal mesuré ici si le M2 Max porte `simdgroup_matrix` (lu au démarrage) |
| temps de carte par sortie | `timestamp_query` | `timestamp_query` | `counter_heap` (M4), puis échantillons aux frontières | kit | `timestamp_query` | début et fin du command buffer | ligne existante ; sans elle la résolution dynamique est bloquée et dite |
| calcul asynchrone (préparation pendant `Translucent`) | `compute_queue` | `compute_family` | `second_queue` | kit | — | file principale | ligne existante ; jamais présumé (`gpu.md`, ligne `async_compute` de la table des capacités) |
| MetalFX temporel | — | — | cadre système | — | — | `accumulate` | module éteint ; mesuré ici |
| DLSS | SDK de NVIDIA | SDK de NVIDIA | — | — | — | `accumulate` | module éteint ; conçu sans être mesuré |
| FSR (analytique 3.1 ou ML 4) | SDK d'AMD | SDK d'AMD (agrandisseur) | — | — | — | `accumulate` | module éteint ; conçu sans être mesuré ; portage vers Metal : non (§3.48) |
| XeSS | SDK d'Intel | non vérifié | — | — | — | `accumulate` | module éteint ; conçu sans être mesuré |
| PSSR | — | — | — | interface de Sony, sous licence | — | `accumulate` | hors de ce dépôt (DEC-148 (4)) |

### 3.10 Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai qui le prouve |
|-------------|--------------|--------------|------------------------------|
| un upscaler tiers reçoit couleur, profondeur, vitesse, exposition, gigue et historique, sans masque (spec TSR-F1) | le contrat donne à tous les masques, la couche transparente, le fait « mouvement inconnu » et l'exposition, tous ignorables | un fabricant voit la transparence et les matières animées : moins de traînée | mire `ghost-resolve` avec MetalFX (lot L7) ; `vendor_ignores_unknown_inputs` |
| deux upscalers posés ensemble ou trop tôt : assertion et arrêt (spec TSR-F10) | une règle de choix et une liste de repli, chaque refus dit | aucun plantage ; le choix se lit | `two_methods_never_crash_and_the_refusal_is_said` |
| la méthode d'anticrénelage est redécidée dans trois fichiers (spec §12) | une seule résolution, au point de service, lisible par commande | un seul endroit où lire le choix | `upscale.status` ; `method_is_resolved_once_per_image` |
| un upscaler tiers doit produire les copies réduites, sinon le chemin général les refait (spec §5) | aucune copie réduite ici ; un seul chemin, dans `024`, pour tous | aucun agrandisseur n'est pénalisé | B6 de `024` |
| translucidité d'après profondeur de champ fusionnée pour un tiers, séparée pour TSR | une couche séparée pour le nôtre, composée avec un masque pour un fabricant (DEC-324 Q-2) | même information pour tous, forme adaptée | `ghost-resolve` |
| l'heuristique de résolution dynamique et l'upscaler sont reliés par des bornes lues au thread de rendu | bornes publiées par l'agrandisseur, intersectées avec les réglages, lues au point de service | aucune fraction hors bornes, jamais | `fraction_never_leaves_the_published_bounds` |

### 3.10 bis Ce que les autres designs reçoivent de ce design

Ce design ne déclare aucune passe hors de `Resolve`. Il donne des **valeurs**, lues sans attente, et des
**faits** du processeur. La table dit qui lit quoi, et par quel chemin.

| Valeur ou fait | Forme | Écrit par | Lu par | Quand |
|----------------|-------|-----------|--------|-------|
| gigue de la vue (pixels de rendu) | deux flottants dans le bloc de caméra | le renderer, à partir de `JitterPlan::offset` (§4) | `view_setup` de `014` | avant `PlanImageTask` |
| échelle du biais de détail `2^biais` | un flottant dans les constantes de vue | `view_setup` de `014`, à partir de `MipBias::scale` | bibliothèque de reconstruction des surfaces (`015`, `014`) | chaque image |
| fraction de rendu, étendues de rendu et de sortie | deux étendues par vue | ce design, au point de service | `014` (étendue des ressources d'avant `Resolve`, demande R-U2), `024` (définition de ses passes) | chaque image |
| fait `jitter_frozen` | booléen par vue | ce design | interrupteur de vue de `014` §3.17 | avant `PlanImageTask` |
| événement et compteur de coupure | `upscale.history_cut`, `cut_serial` par vue | ce design | nuages, brouillard, lumière indirecte, flou de mouvement (`024`, P10) | événement ; compteur lu au point de service |
| couleur résolue d'avant | poignée `previous_resolved` (historique du graphe) | ce design, ou l'adaptateur d'un fabricant | les reflets d'écran de `lumiere-indirecte` (P10), seul lecteur (la passe `shading_rate` de `015` ne lit jamais l'image d'avant) | dans l'image suivante |
| vitesse dilatée (mouvement de l'avant-plan, 3×3) | transitoire RG16F, définition de rendu | passe `upscale_prepare` | flou de mouvement (`024`, facultatif) | dans la même image |
| fait de saturation de la résolution dynamique | `fraction_pinned_low_ms` par vue | ce design | `niveaux-de-rendu` | au point de service |
| entrées de la génération d'images | `FrameGenInputs` (§3.51) | ce design | module de T-RND-11, `presentation` | dans la même image |

**Ce que ce design attend des autres** (détail et forme des demandes : §13) :

| Demande | À qui | Pourquoi | Sans elle |
|---------|-------|----------|-----------|
| R-U1 : une étendue de ressource mise à l'échelle par une cellule lue à chaque image | `012` | la résolution dynamique sans recompiler | la fraction ne change qu'aux changements de réglage, hors de l'image ; la résolution dynamique est bloquée et dite |
| R-U2 : deux étendues dans une vue (rendu avant `Resolve`, sortie après) et deux couleurs (`scene_colour`, `view_colour`) ; **accordée par DEC-349**, code et précision au texte de `014` par le lot `rendu-deux-tailles` de `014` | `014` | l'agrandissement lui-même | aucune fraction < 1 |
| R-U3 : les conventions du mouvement et la disposition des bits du masque écrites dans le texte de `014` §3.15 (l'écrivain des bits reste `material_classify` de `015`) | `014` | un contrat écrit une fois | ce design les tient seul ; risque d'écart |
| R-U4 : `mip_bias_scale` lu par la bibliothèque de reconstruction | `014` | biais de détail sans état | textures floues aux fractions < 1 |
| R-U5 (accordée par `015`, DEC-350 : bit 5 écrit par `material_classify`) : fait `animated_materials_present` ; bit 5 « mouvement inconnu » écrit par `material_classify` | `015` | le gel ne fige pas une matière animée ; un seul écrivain du masque | le gel est éteint quand le module de lumière est pris (juste, plus coûteux, compté) ; bit 5 à zéro |
| R-U6 : fait `exposure_settle_images` et l'état d'exposition dans l'image | `024` | le gel attend la pose de l'exposition | gel après la règle du §3.19 seule ; état d'exposition constant |
| G-U1 : capacités `wave_ops`, `float16`, `int8_dot` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | chemins de l'étage 2 et des réductions | calcul ordinaire en 32 bits, dit |
