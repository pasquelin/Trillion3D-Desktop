# Image temporelle — 3.37 à 3.43 La fraction de rendu et la résolution dynamique (partie 5/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

### 3.37 La fraction de rendu et les deux étendues (EX-9)

**La fraction** `f` d'une vue est le rapport entre la définition de rendu et celle de sortie, **par
axe**. Elle est un **rationnel** `k / D` : `D = upscale.fraction.step_denominator` (défaut 16 : la
notion de Trillion3D, « baisse par seizièmes », étude Trillion3D de `015`, §« Résolution dynamique » ;
point de départ, T3D-9, à mesurer sur B11). Un rationnel donne des étendues exactes et reproductibles.

```text
étendue de rendu (par axe) = ceil( étendue de sortie × k / D ) , au moins 1
fraction effective          = étendue de rendu / étendue de sortie
```

**Exemples d'étendues** (calcul de la règle ci-dessus ; gigue avec `s = 8` ; biais avec `offset = −1`,
`min = −3`) :

| Fraction | Rendu pour une sortie 3840 × 2160 | Rendu pour une sortie 1920 × 1080 | Longueur de gigue `L(f)` | Biais de détail |
|----------|------------------------------------|------------------------------------|--------------------------|-----------------|
| 16/16 = 1,000 | 3840 × 2160 (8,29 M) | 1920 × 1080 (2,07 M) | 9 | -1,00 |
| 14/16 = 0,875 | 3360 × 1890 (6,35 M) | 1680 × 945 (1,59 M) | 11 | -1,19 |
| 12/16 = 0,750 | 2880 × 1620 (4,67 M) | 1440 × 810 (1,17 M) | 15 | -1,42 |
| 11/16 = 0,688 | 2640 × 1485 (3,92 M) | 1320 × 743 (0,98 M) | 17 | -1,54 |
| 10/16 = 0,625 | 2400 × 1350 (3,24 M) | 1200 × 675 (0,81 M) | 21 | -1,68 |
| 9/16 = 0,562 | 2160 × 1215 (2,62 M) | 1080 × 608 (0,66 M) | 27 | -1,83 |
| 8/16 = 0,500 | 1920 × 1080 (2,07 M) | 960 × 540 (0,52 M) | 33 | -2,00 |
| 6/16 = 0,375 | 1440 × 810 (1,17 M) | 720 × 405 (0,29 M) | 57 | -2,42 |

Aucun alignement de l'origine n'est nécessaire : chaque vue a ses textures (`014` §3.9) ; les passes
de calcul testent leurs bords. L'app de référence aligne l'origine sur 8 pixels parce que ses vues
partagent une cible (spec INV-2).

**Trois modes** (`upscale.fraction.mode`) :

| Mode | Fraction | Pour qui |
|------|----------|----------|
| `fixed` | `upscale.fraction` | les films (rendu image par image vers des fichiers : la sortie de film pose `fixed`, DEC-336), les bancs, un projet qui veut une fraction connue |
| `pixel_budget` | la plus grande fraction `k / D` telle que les pixels de rendu ne dépassent pas `upscale.fraction.render_megapixels` (valeur par niveau), bornée par `[f_min, f_max]` | une règle qui suit l'écran lu, sans mesure de temps (DEC-105) |
| `dynamic` (**défaut**, DEC-336) | décidée chaque image par la boucle de §3.38, dans `[f_min, f_max]` | le jeu, à cadence tenue ; sans mesure de temps ou sans R-U1, la vue tombe sur `pixel_budget`, dit (`upscale.dynamic.status`, `blocked`) |

**Défaut de `render_megapixels`**, par niveau : à mesurer (B11 et `bench/cmp-agrandissement`). Point
de départ, une notion de Trillion3D : fraction 0,5 à partir de 4K, environ 0,73 en 1080p, 1 à 720 px
de haut (étude Trillion3D de `015`, même paragraphe). Pour 4K à 0,5, cela fait 2,07 Mpx de rendu.

**Les bornes** (EX-9, INV-4) : `f_min = max(upscale.fraction.min, borne basse de l'agrandisseur)`,
`f_max = min(upscale.fraction.max, borne haute de l'agrandisseur)`. `upscale.fraction.max` peut
dépasser 1 (jusqu'à 2) : la vue rend alors **plus** de pixels que la sortie, et l'accumulateur filtre
(suréchantillonnage, palier « sans plafond »). Une fraction hors bornes est refusée
(`upscale.fraction_out_of_bounds`), jamais rendue.

**La capacité.** Les ressources d'avant `Resolve` sont créées à la capacité
`ceil(capacité de sortie × f_max)` ; l'étendue réelle de chaque image est dessous (`012` §3.9 : « une
étendue qui baisse ou remonte sous la capacité ne recompile rien »). Ce que `012` offre aujourd'hui
(`Extent::OutputScaled { permille }`) suffit aux modes `fixed` et `pixel_budget` : un changement de
fraction y est un changement de réglage, hors de l'image, qui refait la contribution. Le mode
`dynamic` demande une forme de plus : **R-U1** (§13), une étendue mise à l'échelle par une cellule lue à
chaque image, comme `OutputExtent`. Sans R-U1, `dynamic` est **bloqué et dit**
(`upscale.dynamic.status` rend `blocked: graph_scaled_extent`) et la vue reste en `pixel_budget`.

### 3.38 La boucle de résolution dynamique (EX-10, TSR-F3, T-RND-49)

**Ce qu'elle règle.** Une seule chose : la fraction de chaque vue en mode `dynamic`. Elle ne touche ni
aux niveaux de rendu (`niveaux-de-rendu`, §3.42) ni au rythme (`presentation`).

**Le budget.** `budget = période de l'écran × (1 − upscale.dynamic.headroom)`. La période vient du
rythme publié par `presentation` (`PacingClock`, §3.12 de `presentation`) : 8,33 ms à 120 Hz,
4,17 ms à 240 Hz. `upscale.dynamic.budget_ms` peut l'imposer (un jeu qui vise 60 sur un écran à
120). `headroom` : défaut 0,10 (notion de Trillion3D, « marge 10 % » ; à mesurer sur B11).

**Le modèle de coût, avec sa part fixe.** L'app de référence estime un coût proportionnel aux pixels
et son code le reconnaît faux à cause des coûts fixes (spec TSR-F3). Ici :

```text
t(f) = a + b × P(f)          P(f) = pixels de rendu à la fraction f (somme des vues de la sortie)
a, b estimés par moindres carrés récursifs, avec oubli λ = upscale.dynamic.forgetting (défaut 0,95)
sur les couples (P de l'image mesurée, temps de carte de cette image)
```

`a` porte ce qui ne dépend pas de la définition de rendu : l'accumulation à la définition de sortie,
l'interface, la chaîne de `024`, la scène (`scene_upload`, élimination des instances). `b` porte le
reste. Deux paramètres, une mise à jour de quelques multiplications par image, sans allocation.

**La décision, à chaque image, au point de service :**

```text
1. prendre les mesures arrivées depuis la dernière image (temps de carte et numéro d'image : §3.39)
2. jeter une mesure dont l'image a été rendue avant le dernier changement de fraction appliqué
   (elle mesure l'ancienne fraction : elle mettrait le modèle en faute)
3. mettre à jour a et b
4. P* = (budget − a) / b ; f* = plus grande fraction k/D dont P(f) ≤ P*, bornée par [f_min, f_max]
5. baisser : si f* < f, prendre f* tout de suite
   monter  : si f* > f, monter d'un seul pas, et seulement si la prédiction t(f + 1/D) reste sous
             budget × (1 − upscale.dynamic.up_margin) depuis upscale.dynamic.up_hold_ms
6. garde-fou : si deux images mesurées de suite dépassent le budget (upscale.dynamic.panic_images),
   baisser de upscale.dynamic.panic_steps pas sans attendre le modèle ; le modèle n'est pas remis à
   zéro, l'historique de l'image non plus (T-RND-49 : « sans remise à zéro de l'historique »)
7. borne de fréquence (EX-9, promesse de la spec gardée, DEC-264) : au plus
   upscale.dynamic.max_changes_per_second changements par seconde de temps réel (défaut 30, à mesurer
   B11 ; bornes 1 à 120) ; le garde-fou de l'étape 6 a droit à un changement de plus dans la fenêtre ;
   un changement refusé par la borne est compté et repris à la première place libre
```

**Pourquoi une montée lente et une baisse rapide.** Une image hors budget se voit (saccade) ; une
image un peu moins nette ne se voit presque pas. L'hystérésis (`up_margin`, défaut 0,05 ; `up_hold_ms`,
défaut 500, à mesurer) empêche l'oscillation. Notion de Trillion3D : « remonte en un coup 4 s après » ;
ici la montée est par pas et plus tôt, parce que la mesure est exacte (§3.39).

**Une politique remplaçable** (EX-10). La décision des étapes 1 à 6 est la politique `measured`
(`FractionController`), une réalisation du trait `FractionPolicy` (§4). Un jeu ou un module peut
enregistrer la sienne (`register_fraction_policy`) et la choisir par `upscale.dynamic.policy`. Le
module, pas la politique, garde les bornes de fraction (INV-4) et la borne de fréquence (étape 7) : une
politique ne peut pas les franchir. Essai `a_registered_policy_cannot_break_the_bounds`.

**Ce que la boucle ne fait pas.** Elle ne compte jamais une image générée (DEC-155) : le temps mesuré
est celui des images rendues. Elle ne monte pas la fraction au-delà de ce que l'agrandisseur publie.

### 3.38 bis Un exemple chiffré de la boucle

Exemple **calculé**, pour lire la règle ; aucun chiffre n'est une mesure. Écran à 120 Hz, une vue de
sortie 3840 × 2160, `D = 16`, `headroom = 0,10`, donc budget = 8,33 × 0,9 = 7,5 ms. Le modèle a appris
`a = 2,0 ms` et `b = 2,5 ms par million de pixels de rendu`.

| Image | Fraction | Pixels de rendu | Temps mesuré | Ce que fait la boucle |
|-------|----------|-----------------|--------------|------------------------|
| n | 10/16 | 3,24 M | 10,1 ms (mesure de n − 2) | P* = (7,5 − 2,0) / 2,5 = 2,2 M ; f* = 8/16 (2,07 M ; 9/16 donnerait 2,62 M, au-dessus) ; baisse immédiate à 8/16 |
| n + 1 | 8/16 | 2,07 M | 9,9 ms (mesure de n − 1, encore à 10/16) | mesure jetée : son image a été rendue avant le changement (étape 2) |
| n + 2 | 8/16 | 2,07 M | 7,2 ms (mesure de n) | sous le budget ; f* = 8/16 ; rien |
| n + 3 … | 8/16 | 2,07 M | 6,9 ms | la charge baisse ; le modèle suit ; f* = 9/16 ; t(9/16) prédit 8,6 ms > 7,5 × 0,95 : pas de montée |
| plus tard | 8/16 | 2,07 M | 5,5 ms, tenu 500 ms | t(9/16) prédit 7,0 ms < 7,1 ms : montée d'un pas |

Le même exemple chez l'app de référence (règle lue dans la spec TSR-F3) : estimation proportionnelle
aux pixels, donc `f_est = racine(budget / temps)` = racine(7,5 / 10,1) × 10/16 ≈ 0,54, puis au plus un
changement toutes les huit images. Elle baisse moins juste et plus tard ; B11 le chiffre.

### 3.38 ter L'état de la boucle : petit, fixe, sans allocation

| Champ | Taille | Rôle |
|-------|--------|------|
| `a`, `b` | 2 × f64 | le modèle |
| matrice de covariance des moindres carrés | 3 × f64 (symétrique 2 × 2) | la mise à jour récursive |
| dernière fraction appliquée et son numéro d'image | u16 + u64 | l'étape 2 |
| compteur de dépassements consécutifs | u8 | le garde-fou |
| instant de début de la tenue sous la marge | u64 (ns) | la montée |
| compteurs de `upscale.dynamic.status` | 8 × u64 | la lecture |

Un état par vue en mode `dynamic`, dans le module, créé à l'ouverture de la vue (hors de l'image).
La décision est une fonction pure de l'état et des mesures : essai `controller_step_is_pure_and_allocates_nothing`.
La boucle tourne dans le nœud du point de service qui précède `PlanImageTask` ; elle coûte quelques
dizaines de multiplications par vue et par image.

### 3.39 La mesure : le temps de carte de chaque image, avec son numéro (Q-5)

**La source.** Les horodatages de carte par sortie, étalonnés sur l'horloge du moteur (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`,
décision 075, ligne 1 : `calibrate_clocks`, `take_timestamps`, sans attente ni allocation) ; la lecture
par sortie bornée (ligne 9 (c) : « le temps de la carte de la dernière image de leur sortie par une
lecture par sortie bornée »). `presentation` publie ce temps **avec le numéro de l'image** et son
retard en images (§3.12 de `presentation`).

**Le retard.** Une image est mesurée quand son lot est fini sur la carte, soit en pratique une à deux
images plus tard (images en vol de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). La boucle le **connaît** par le numéro ; l'étape 2 de
§3.38 en tient compte. Le retard acceptable se chiffre par B11 : la boucle tient-elle le budget avec
2, 3, 4 images de retard simulé ?

**Par plateforme.** Requêtes d'horodatage sous D3D12 et Vulkan ; tas de compteurs (Metal 4) ou
échantillons aux frontières d'étage (Metal 3) ; repli au début et à la fin du command buffer, moins
précis (il compte les bulles) : sur ce repli, la boucle marche, avec `headroom` relevé de
`upscale.dynamic.coarse_timing_headroom` (défaut 0,05 de plus, à mesurer). Sans aucune mesure
(`timing` absent), le mode `dynamic` est bloqué et dit ; la vue reste en `pixel_budget`.

**Les bulles.** Une carte qui attend (l'écran, une autre application) ne compte pas : la mesure est la
somme des portées de l'image (`TimedRange`), pas l'écart entre deux fins d'image. L'app de référence
exige que la plateforme retire elle-même ces bulles (spec TSR-F3).

### 3.40 Le garde-fou de 120 images par seconde

Le but du mainteneur est 120 images **rendues** par seconde (C-10, étude §1). Le garde-fou (§3.38,
étape 6) réagit en **une image de mesure** après le deuxième dépassement ; il a droit à un changement
de plus que la borne de fréquence (§3.38, étape 7).
L'app de référence attend deux images hors budget puis vide l'historique de son heuristique et change
sans période minimale (spec TSR-F3) ; ici, le modèle est gardé (il sait déjà la part fixe) et seule la
fraction baisse : la remontée suivante n'a pas à réapprendre.

**Ce qui est compté** (`upscale.dynamic.status`) : images hors budget, garde-fous déclenchés, pas
montés et descendus, fraction moyenne, temps passé à `f_min` (« saturé »), retard moyen de la mesure.

### 3.40 bis L'amorce, et les cas limites de la boucle

**L'amorce.** À l'ouverture d'une vue en mode `dynamic`, le modèle est vide. La vue part à la fraction
que donnerait `pixel_budget`. Les deux premières mesures fixent `b = t / P` et `a = 0` ; la covariance
part large (`upscale.dynamic.prior_variance`, défaut 10⁴, sans unité) pour que les mesures suivantes
corrigent vite. Pendant les `upscale.dynamic.warmup_images` premières images (défaut 8), la boucle ne
monte jamais ; elle peut baisser (garde-fou compris).

| Cas | Ce que fait la boucle | Pourquoi |
|-----|-----------------------|----------|
| la fenêtre change de taille | la fraction est gardée ; `P(f)` change ; le modèle est gardé (il est en pixels de rendu) | aucune règle de plus |
| l'application passe en arrière-plan, la sortie ne demande plus d'image | rien n'est mesuré, rien n'est décidé ; au retour, les mesures reprennent | aucune mesure d'une image qui n'existe pas |
| une image redessinée sans nouveauté (redessin à la demande) | sa mesure entre dans le modèle comme les autres ; une vue figée n'a pas de passe, donc presque pas de temps | le modèle reste juste |
| cadence variable de l'écran (VRR) | le budget suit la période visée par `presentation`, pas la période courante | une cible fixe ; le rythme est à `presentation` |
| synchronisation éteinte | budget = `upscale.dynamic.budget_ms` s'il est posé ; sinon la période de l'écran | même règle |
| appareil perdu, recréé | modèle remis à zéro (une seule fois, compté) ; amorce | les temps d'avant ne valent plus |
| changement de niveau de rendu | modèle gardé, mais covariance réélargie | la part fixe `a` change avec les autres effets |
| `upscale.fraction.force` posé | boucle suspendue pour la vue ; reprise à la fraction forcée quand on l'enlève | les bancs et les mires rejouent à l'identique |

### 3.40 ter Ce que la boucle ne suppose pas (DEC-105, DEC-148)

Aucun chiffre de la machine de mesure n'entre dans la boucle. La période vient de l'écran lu ; la
part fixe et la part par pixel viennent des mesures ; les bornes viennent de l'agrandisseur et des
réglages. Sur une carte très lente, la boucle sature à `f_min` et le dit (`fraction_pinned_low_ms`) ;
sur une carte très rapide, elle monte jusqu'à `f_max`, au-delà de 1 si le palier le permet
(suréchantillonnage). Sur plusieurs cartes, chaque sortie mesure la sienne.

### 3.41 La gigue, le biais et l'historique pendant un changement

| Chose | Effet d'un changement de fraction |
|-------|-----------------------------------|
| gigue | l'indice continue ; seule la longueur `L(f)` change (§3.11) |
| biais de détail | nouvelle valeur dans les constantes de vue, sans état (§3.12) |
| historique de sortie | gardé : il est à la définition de sortie |
| `nearest_depth` (définition de rendu) | lu en coordonnées normalisées par la désocclusion : gardé |
| ressources d'avant `Resolve` | sous la capacité : aucune recompilation (`012` §3.9) |
| autres historiques à la définition de rendu (sondes, nuages, brouillard : autres designs) | leur affaire ; ils lisent l'événement `upscale.fraction_changed` ; la leçon D-37 de Trillion3D (« quelques images de grain » quand les sondes redémarrent) leur est rappelée par la demande R-U7 (§13) |

Événement `upscale.fraction_changed { view, from, to, reason }` (raison : `dynamic`, `panic`,
`setting`, `forced`, `bounds`).

### 3.42 Avec les niveaux de rendu et la présentation

| Sujet | Qui décide | Comment ils se parlent |
|-------|------------|------------------------|
| la fraction, image par image | ce design | — |
| le niveau de rendu (jeu de valeurs) | `niveaux-de-rendu` | « en cours de jeu, les niveaux ne changent pas ; seules la résolution dynamique et la pression mémoire s'adaptent » (brief de P3, `001-chantier-renderer.md`) |
| un niveau trop haut pour l'appareil | `niveaux-de-rendu`, hors du jeu ou au prochain chargement | ce design publie `fraction_pinned_low_ms` (temps passé à `f_min` en dépassant le budget) ; `niveaux-de-rendu` le lit pour proposer un niveau plus bas, jamais en pleine partie |
| le rythme, la cadence visée | `presentation` | ce design lit la période ; il ne règle aucun rythme |
| la génération d'images | module de T-RND-11 | la boucle ne la compte pas (DEC-155) |

### 3.42 bis Plusieurs vues sur une sortie : un budget partagé

Le temps mesuré est celui de **l'image de la sortie**, toutes vues comprises. Quand plusieurs vues d'une
sortie sont en mode `dynamic` (écran partagé), la boucle règle **une fraction commune**, appliquée à
chaque vue : `P(f)` est la somme de leurs pixels de rendu. Une vue figée (§3.19) ne coûte rien et sort
de la somme. Un réglage de vue (`upscale.view.fraction_weight`, défaut 1) permet de donner plus de
pixels à une vue (le joueur 1 d'un jeu à deux écrans) : `f_vue = f × poids`, borné. Les vues de deux
sorties différentes (deux fenêtres) ont deux boucles : chaque sortie a son temps de carte
(`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, une lecture par sortie).

### 3.43 Ce que l'éditeur et les bancs en voient

- La vue de l'éditeur suit la même règle, avec son propre budget (`upscale.dynamic.budget_ms` de
  portée utilisateur) : un éditeur au repos fige sa vue (§3.19) et ne mesure rien.
- `upscale.fraction.force` (développement) pose une fraction exacte pour un banc ou une mire ; la
  boucle est alors suspendue pour la vue et le dit dans `upscale.status`.
- Les mires `ghost-*` jouent « la résolution qui varie en plein mouvement » (régime de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`
  §3.2) : la variation se commande par `upscale.fraction.force` à chaque image, rejouée à l'identique.

**Ce que la boucle publie pour les mires et les bancs.** Chaque changement de fraction entre dans le
recensement de l'image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`, « recensement d'une image ») : numéro d'image, vue, fraction
d'avant et d'après, raison. Une mire rejouée avec `upscale.fraction.force` relit ce recensement et
vérifie qu'aucun changement non demandé n'a eu lieu. Le banc B11 lit les mêmes lignes par
`upscale.dynamic.status`, en JSON, avec les réglages en vigueur (REG-10).

### 3.43 bis Le banc B11 (résolution dynamique)

| Mesure | Scénario | Seuil de succès |
|--------|----------|-----------------|
| images hors budget | charge en marches (scène qui double de coût d'un coup), 120 Hz | au plus 2 images hors budget par marche montante |
| oscillation | charge constante juste au bord du budget, 60 s | au plus 1 changement de fraction par seconde en moyenne, aucun aller-retour plus court que `up_hold_ms` |
| sur-baisse | charge qui baisse d'un coup | fraction revenue à son niveau d'équilibre en moins de 2 s |
| retard simulé | 1 à 4 images de retard de mesure | seuils ci-dessus tenus jusqu'à 3 images |
| mesure grossière | repli au début et à la fin du command buffer | seuils tenus avec la marge relevée |
| contre l'app de référence | même scène et même charge, sa résolution dynamique à son défaut, budget égal | moins d'images hors budget, moins de changements, fraction moyenne au moins égale |

Ces seuils sont des **propositions** ; la fiche du banc les fixe avec le mainteneur (`docs/regles/05`).


### 3.43 quater Les essais et les réglages de cette partie

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `fraction_is_an_exact_rational_and_extents_are_reproducible` | même sortie, même `k/D` : mêmes étendues sur toute machine | L1 |
| `pixel_budget_picks_the_largest_fraction_under_the_budget` | §3.37 | L1 |
| `fraction_never_leaves_the_published_bounds` | INV-4 : aucune image hors de `[f_min, f_max]`, même sous `force` | L1, L4 |
| `controller_step_is_pure_and_allocates_nothing` | §3.38 ter ; sous `allocations_of!` | L4 |
| `stale_measures_are_dropped` | une mesure d'une ancienne fraction ne change pas le modèle | L4 |
| `panic_lowers_without_resetting_the_model` | §3.38 étape 6 | L4 |
| `generated_images_are_never_measured` | DEC-155 | L4 |
| `dynamic_is_blocked_and_said_without_timing` | §3.39 | L4 |
| `fraction_changes_respect_the_frequency_bound` | §3.38, étape 7 : jamais plus de `max_changes_per_second` dans une fenêtre d'une seconde, garde-fou compris à un près | L4 |
| `a_registered_policy_cannot_break_the_bounds` | EX-10 : une politique enregistrée qui demande une fraction hors bornes ou trop souvent est bornée par le module | L4 |
| `dynamic_without_scaled_extent_stays_on_pixel_budget` | §3.37, sans R-U1 | L4 |
| `fraction_change_recompiles_nothing` | sous la capacité, aucune compilation (compte de `render_graph.stats`) | L4 |

Réglages de cette partie (table complète au §9) : `upscale.fraction.mode`, `upscale.fraction`,
`upscale.fraction.min`, `upscale.fraction.max`, `upscale.fraction.step_denominator`,
`upscale.fraction.render_megapixels`, `upscale.dynamic.budget_ms`, `upscale.dynamic.headroom`,
`upscale.dynamic.forgetting`, `upscale.dynamic.up_margin`, `upscale.dynamic.up_hold_ms`,
`upscale.dynamic.panic_images`, `upscale.dynamic.panic_steps`,
`upscale.dynamic.coarse_timing_headroom`, `upscale.dynamic.max_changes_per_second`,
`upscale.dynamic.policy`, `upscale.view.fraction_weight`.

### 3.43 ter Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| coût proportionnel aux pixels, que le code dit faux (TSR-F3) | coût = part fixe + part par pixel, estimées en continu | prédiction juste : moins de sur-baisse | B11 « sur-baisse » |
| changement au plus toutes les huit images (INV-12) | borne de fréquence réglable, `max_changes_per_second` (défaut 30 : à 120 Hz, au plus un changement toutes les quatre images, deux fois plus vif) ; la gigue et l'historique ne l'exigent plus | réaction plus rapide, stabilité gardée | B11 « images hors budget » |
| décision avec au moins une image de retard, sans savoir laquelle | chaque mesure porte son numéro ; les mesures d'une ancienne fraction sont jetées | aucune erreur d'attribution | B11 « retard simulé » |
| seuil de changement de 2 %, montée amortie à 90 % du chemin | montée d'un pas après une tenue mesurée, baisse immédiate | aucune oscillation | B11 « oscillation » |
| panique : vidage de l'historique de mesure | garde-fou sans vidage : le modèle est gardé | remontée sans réapprentissage | B11 « marches » |
| budget de 33,3 ms par défaut (30 images par seconde) | budget tiré de la période de l'écran lue (8,33 ms à 120 Hz) | vise C-10 | B11, `bench/cmp-agrandissement` |
| la plateforme doit retirer les bulles de temps | somme des portées de l'image | mesure juste sur tous les chemins | B11 |
| la résolution dynamique est « non supportée » sans mesure fiable | `pixel_budget` en repli, dit | une fraction juste partout | `dynamic_is_blocked_and_said_without_timing` |

DEC-336 : le mode `dynamic` est le défaut aux niveaux de jeu ; la sortie de film pose `fixed` pour des
images reproductibles. Un seul défaut, `dynamic`, dans la table des réglages (§9).
