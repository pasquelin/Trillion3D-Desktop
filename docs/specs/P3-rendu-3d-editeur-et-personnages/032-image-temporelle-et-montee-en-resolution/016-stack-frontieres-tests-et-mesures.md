# Image temporelle — 10. Stack et dépendances, frontières non Rust, 12. Plan de tests et de mesures (partie 9/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

## 10. Stack et dépendances

**Le moteur n'ajoute aucune dépendance tierce pour l'agrandissement.** Les deux étages sont écrits par
nous, en Rust et en Slang (`docs/regles/04-stack-imposee.md` : Slang pour les shaders). Les maths
viennent de `t3dd_math` (DEC-072). Les dépendances ci-dessous sont celles des **modules de fabricant**
et de l'**outil d'entraînement**, jamais du jeu par défaut.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| appeler MetalFX (P3, lot L7) | `objc2-metal-fx` 0.3.2 : offert (liaisons générées du cadre, même famille que `objc2-metal` déjà dans le dépôt) | `mtl-fx` 1.0.1, `bevy_metalfx` 0.5.0 : liés à une autre couche ou à Bevy ; absent pour nous | écrire les liaisons à la main dans `t3dd_metal_bridge` : quelques centaines de lignes, sans gain |
| appeler DLSS (P3, lot L8) | aucune crate ne sert notre couche `gpu` (`dlss_wgpu` 7.0.0 : wgpu ; `nvidia-dlss` 0.2.0 : Vulkan seul ; `orr_dlss` 0.0.2) | — | une crate-frontière à nous (`t3dd_dlss_bridge`) : chargement de la bibliothèque, une dizaine de fonctions C |
| appeler FSR (P3, lot L9) | `fidelityfx` 0.0.0-dev : vide | `wgpu-ffx` 0.1.0 : wgpu | crate-frontière `t3dd_fsr_bridge` |
| appeler XeSS (P3, lot L10) | aucune trouvée | — | crate-frontière `t3dd_xess_bridge` |
| charger une bibliothèque à l'exécution (DLSS, FSR, XeSS) | `libloading` 0.9.1, ISC, 2026-11-13 (crates.io, lu le 2026-12-18) | appels du système écrits à la main dans la frontière | quelques dizaines de lignes par système |
| entraîner le réseau (P3, lot L12, outil) | `burn` 0.22.1, MIT OR Apache-2.0, 2026-11-30 | `candle-core` 0.11.1, MIT OR Apache-2.0, 2026-10-31 | le choix se fait au lot sur DEC-102 : entraînement conscient de la quantification offert ou non, vitesse sur la carte louée, coût d'un changement |

Versions et licences lues sur crates.io le 2026-12-18 (API publique, champ `license` de la dernière
version). **La chaîne complète, options retenues comprises, n'est pas résolue ici** : chaque lot qui
ajoute une dépendance lance `tools/check.sh deny` avec ses options **avant tout code** ; un paquet hors
de la liste blanche de `deny.toml` bloque le lot et remonte au mainteneur (DEC-061).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `objc2-metal-fx` | 0.3.2 | `std` et les classes de l'agrandisseur temporel et spatial (noms exacts au lot L7) | Zlib OR Apache-2.0 OR MIT | famille `objc2` déjà dans le dépôt (MIT, Apache-2.0, Zlib) ; à contrôler au lot | admise sous réserve du contrôle |
| `libloading` | 0.9.1 | aucune | ISC | à contrôler au lot L8 | admise sous réserve du contrôle (ISC est dans la liste blanche) |
| `burn` | 0.22.1 | le moteur CUDA et l'entraînement seulement | MIT OR Apache-2.0 | **non résolue** (chaîne longue : moteurs de calcul, CUDA) | à décider au lot L12 ; un refus de la chaîne fait prendre B, ou remonte |
| `candle-core` | 0.11.1 | CUDA | MIT OR Apache-2.0 | **non résolue** | idem |
| SDK DLSS, FSR, XeSS | versions au lot | — | licences propres, binaires | hors de `deny.toml` (aucune crate) ; lues par le projet (`upscale.vendor.licence_accepted`) | option du projet, jamais par défaut |

**Binaires fermés** (étude partie 2 §4.2, « Licences ») : DLSS, FSR ML et XeSS ne sont pas des crates ;
ils se chargent à l'exécution depuis un module éteint par défaut, leur licence lue avant toute
diffusion. Le dépôt ne contient aucun de leurs fichiers.

**Écart à « tout en Rust ».** Aucun dans le moteur. Les outils tiers de contrôle (ColorVideoVDP)
suivent la règle déjà écrite par `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` (§10 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` : programmes séparés, jamais liés,
jamais livrés, jamais dans la CI) ; ce design n'en ajoute pas d'autre.

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_metal_bridge` (**existante**, sa ligne s'étend à MetalFX) | MetalFX (cadre d'Apple), par `objc2-metal-fx` | crates.io, recherche « metalfx », 2026-12-18 : `objc2-metal-fx` 0.3.2, `mtl-fx` 1.0.1, `bevy_metalfx` 0.5.0, `orr_metalfx` 0.0.2, `apple-metal` 0.11.0, `metal-rust` 1.0.0 | MetalFX est un cadre Objective-C : tout appel passe par l'envoi de messages, que Rust marque `unsafe` ; les crates « sûres » cachent le même `unsafe` derrière une autre couche graphique que la nôtre | créer l'agrandisseur (temporel, spatial) sur un appareil ; régler ses entrées ; l'encoder dans le tampon de commandes de la passe ; le détruire |
| `t3dd_dlss_bridge` (neuve, Windows et Linux) | bibliothèque de DLSS, chargée à l'exécution | crates.io, recherche « dlss », 2026-12-18 : `dlss_wgpu` 7.0.0, `bevy_framegen` 0.1.2, `orr_dlss` 0.0.2, `nvidia-dlss` 0.2.0, `nvidia-streamline` 0.2.0, `feathrise_frame_generation` 0.2.0 | une interface C d'un binaire fermé ; aucune crate ne vise notre couche `gpu` ; les crates trouvées enveloppent le même `unsafe` pour wgpu ou Vulkan seul | charger, initialiser, créer la fonction d'agrandissement, l'évaluer dans le tampon de la passe, lire sa mémoire, la détruire |
| `t3dd_fsr_bridge` (neuve, Windows et Linux) | bibliothèques du SDK FSR | crates.io, recherche « fidelityfx », 2026-12-18 : `fidelityfx`, `fidelityfx-sys` 0.0.0-dev, `sp-fidelity` 0.3.8, `wgpu-ffx` 0.1.0 | interface C d'un binaire signé ; `sp-fidelity` est un portage non officiel en WGSL de l'ancien FSR, sans le modèle ML | idem |
| `t3dd_xess_bridge` (neuve, Windows) | bibliothèque de XeSS | crates.io, recherche « xess », 2026-12-18 : aucune crate | binaire seul, interface C | idem |

Chaque frontière : `unsafe` admis seulement dans ses appels ; une interface sûre au-dessus ; aucune
donnée du monde n'y passe ; ses préconditions écrites par appel (règle de `07-conventions-rust.md`,
« Avant tout `unsafe` »). **Seul l'agent qui conduit écrit dans `tools/frontieres-autorisees.txt`**,
dossier fait (DEC-086) ; ce design en fait la demande (§13). Aucun `unsafe` pour la vitesse : les deux
étages sont en Rust sûr et en Slang.

**Bibliothèques tierces avec `unsafe` dont ce système dépend** : `objc2` et `objc2-metal-fx` (liaisons
générées depuis les en-têtes d'Apple, déjà employées par `t3dd_metal_bridge`, même mainteneur que
`objc2-metal`) ; les SDK fermés, qui ne sont dignes de confiance que par leur fournisseur : c'est
pourquoi ils restent des options éteintes.

## 12. Plan de tests et de mesures

### Critères

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-10 | images par seconde avec notre agrandisseur contre l'app de référence avec TSR, même scène, même sortie, même fraction, son meilleur réglage raisonnable | `bench/cmp-agrandissement` (lot `image-temporelle-L15-banc-de-comparaison`) et les bancs `cmp-*` de `014` | plancher : strictement plus, en moyenne et sur le 1 % le plus lent ; cible publiée (DEC-336) : le temps de l'agrandisseur **≤ ½** du sien, à fraction égale |
| C-11 | en P3, non mesuré (DEC-074) : captures côte à côte ; mesures d'agrandissement contre le mode de référence (FLIP, part qui scintille, traînée) | B1, mires | plus proche du mode de référence que TSR à même fraction, sur chaque scène du banc |
| C-5 | vue figée | `bench/scene-immobile-gpu` de `014` ; B5 | zéro passe de `Resolve` soumise après le gel |
| C-3 | compilations après le chargement | compteur de `gpu` | zéro, changement de niveau et de méthode compris |
| C-2 | allocations dans le nœud du point de service et l'enregistrement | essais `allocations_of!` | zéro |
| C-8, C-9 | couverture des commandes et des réglages | essai de parité | 100 % |

### Les bancs

| Banc | Mesure | Compare | Lot | Fiche |
|------|--------|---------|-----|-------|
| **B1 qualité** `bench/upscale-qualite` | FLIP, part qui scintille, traînée, PSNR contre le mode de référence de `014` ; fractions 8/16, 11/16, 16/16 | étage 1 ; étage 2 S, M, L ; `simple` (deux filtres) ; `edge_antialias` (`cmaa2`, `smaa`, à 16/16, contre `off`) ; MetalFX ; suites Halton et R2 ; `mip_bias.offset` de −1 à 0 | L2, L13 | `docs/regles/gabarits/banc.md` |
| **B2 coût** `bench/upscale-cout` | ms par passe à 1080p, 1440p, 4K de sortie, fractions 8/16 et 11/16 | idem ; chaque chemin de multiplication présent | L2, L13 | idem |
| **B3 multiplication** `bench/upscale-multiplication` | ms et énergie du même réseau par `matrix`, `int8_dot`, `plain` | chemins présents sur l'appareil | L13 | idem |
| **B4 rejet** `bench/upscale-rejet` | traînée et scintillement selon `reject.strength`, `depth.tolerance`, `weight_cap`, `translucency.mode`, `keep_clip` | boîte min/max seule ; plus géométrie ; plus réseau | L2, L13 | idem |
| **B5 scène immobile** `bench/upscale-immobile` | ms et énergie de la carte, figé contre continu ; images avant le gel | `freeze.after_images` de L à 4L | L3 | idem |
| **B7 place de la profondeur de champ** (avec `024`) | ms et qualité, profondeur de champ après (défaut, DEC-331) contre avant (ancre `before_upscale`) | les deux ordres | lot de `024` ; l'ancre est au lot L2 | fiche de `024` |
| **B11 résolution dynamique** `bench/upscale-resolution-dynamique` | §3.43 bis | contre la résolution dynamique de l'app de référence | L4 | idem |
| **B12 entraînement** `bench/upscale-entrainement` | temps et mémoire d'entraînement d'un réseau S ; perte de validation selon le nombre de séquences | `burn` contre `candle` | L12 | idem |
| **B13 sans mémoire cachée** `bench/upscale-sans-etat` | qualité et stabilité de l'étage 2 sans état, `reads_weight` vrai et faux | étage 1 ; MetalFX | L13 | idem |
| **B14 enregistrement** | les quatre essais du §3.13 et l'oracle sans modèle (coût du gel sur pixels fixes) | — | L2, L3 | essais |
| **B15 enveloppe convexe** | violations sur nos scènes, par jeu de poids | — | L13 | essai |
| **B16 extrapolation sans réseau** | hors de ce design (DEC-327 : au banc seulement, après lecture du brevet de Sony) ; ce design donne `FrameGenInputs` | — | design de T-RND-11 | — |
| **B17 mémoire** `bench/upscale-memoire` | octets réels des historiques et transitoires à 1080p, 1440p, 4K | le calcul du §6 ; un fabricant mesurable | L2, L7 | idem |
| **`bench/cmp-agrandissement`** | images par seconde, temps de l'agrandisseur, mémoire de l'historique, FLIP, part qui scintille ; côte à côte | l'app de référence (TSR à son défaut Epic, et à son meilleur réglage raisonnable), lancée par le mainteneur | `image-temporelle-L15-banc-de-comparaison` | idem |

**Règles de tous les bancs** (`docs/regles/05`, `08`) : machine, commande et commit publiés ; bruit
lu selon DEC-103 ; un chiffre ne vaut que pour sa plateforme (DEC-148) ; ce qui ne tourne pas sur la
machine de mesure est « conçu sans être mesuré ». Les bancs effacent leurs sorties brutes une fois le
résultat versé (DEC-131).

### Les fiches des bancs, en résumé

Chaque fiche complète suit `docs/regles/gabarits/banc.md` et vit dans `bench/<nom>/`. Le résumé
ci-dessous fixe ce que le lot doit écrire ; les seuils marqués « proposé » se fixent avec le mainteneur.

**B1 qualité (`bench/upscale-qualite`).**

| Point | Contenu |
|-------|---------|
| scènes | `fine-detail-flicker` (cartes fines, moiré, panoramique lent) ; une scène dense de `examples/p3-scene` ; une scène à transparence (vitres, fumée en couche transparente, dès que `024` existe) ; une scène de feuillage |
| caméras | fixe ; panoramique lent (0,25 pixel de sortie par image) ; rotation ; translation rapide (16 pixels par image) ; coupure |
| vérité | le mode de référence de `014`, `N = 64` échantillons, à la définition de sortie |
| mesures | FLIP moyen et au 99ᵉ centile (module `measure` de `mires`) ; part qui scintille au-dessus de n niveaux ; résidu de traînée ; PSNR |
| variantes | méthodes, fractions, suites de gigue, `mip_bias.offset`, filtres de `simple`, algorithmes de `edge_antialias` et leur seuil |
| sortie | une table par scène et par variante, en JSON ; les captures côte à côte |
| seuil | proposé : l'étage 1 plus proche de la vérité que TSR de l'app de référence à même fraction, sur chaque scène (lu sur `bench/cmp-agrandissement`, même protocole) |

**B2 coût (`bench/upscale-cout`).**

| Point | Contenu |
|-------|---------|
| mesure | temps de carte de chaque passe (`gpu.timing.scopes = passes`), médiane sur 600 images après 120 de chauffe |
| définitions | sortie 1920 × 1080, 2560 × 1440, 3840 × 2160 ; fractions 8/16, 11/16 ; vue figée et vue en mouvement |
| variantes | étage 1 (chaque niveau) ; étage 2 S, M, L sur chaque chemin présent ; `simple` ; MetalFX |
| sortie | ms par passe, ms total, octets lus et écrits si l'outil de la plateforme les donne |
| seuil | proposé : étage 1 à 4K, fraction 0,5, ≤ ½ du temps de TSR mesuré par `bench/cmp-agrandissement` sur la même machine |

**B4 rejet (`bench/upscale-rejet`).**

| Point | Contenu |
|-------|---------|
| scènes | `ghost-resolve` ; un objet fin devant un fond contrasté ; une ombre qui bouge sur un mur fixe ; une particule en couche transparente |
| mesures | résidu de traînée (module `measure`), images d'oubli mesurées, part qui scintille |
| balayages | `reject.strength` 0,5 à 2 ; `depth.tolerance` 0,25 à 4 ; `weight_cap` 8 à 32 ; `translucency.mode` ; `keep_clip` |
| sortie | une surface de compromis traînée contre scintillement ; le défaut proposé de chaque réglage |
| interdit | aucune variante « moyenne ± écart-type » (T-NON-5) |

**B5 scène immobile (`bench/upscale-immobile`).**

| Point | Contenu |
|-------|---------|
| scène | la scène dense, caméra fixe ; puis la même avec une matière animée (le gel ne doit pas se poser) |
| mesures | temps de carte par image, énergie si la plateforme la lit, images avant le gel, écart FLIP figé contre continu |
| balayage | `freeze.after_images` de L à 4L |
| seuil | après le gel : zéro passe soumise pour la vue ; écart FLIP sous le seuil de B1 |

**B11 résolution dynamique** : §3.43 bis.

**B12 entraînement (`bench/upscale-entrainement`).**

| Point | Contenu |
|-------|---------|
| machine | une carte louée, nommée dans la fiche (DEC-165) ; jamais la machine de mesure comme référence |
| mesures | temps par itération, mémoire, perte de validation contre nombre de séquences et contre itérations |
| variantes | `burn` contre `candle` (DEC-102) ; avec et sans entraînement conscient de la quantification |
| sortie | le choix de la bibliothèque ; le volume de données nécessaire ; le coût d'un entraînement complet |

**B13 sans mémoire cachée (`bench/upscale-sans-etat`).** Mêmes scènes et mesures que B1 ; compare
l'étage 2 (`reads_weight` vrai, faux), l'étage 1 et MetalFX. Il dit ce que coûte l'absence d'état caché
(DEC-327) et si la lecture du poids accumulé apporte quelque chose.

**B17 mémoire (`bench/upscale-memoire`).** Lit `render_graph.stats` (mémoire par ressource) et
`upscale.history.list` ; publie l'écart au calcul du §6 ; mesure la mémoire de MetalFX par les trois
sources du §3.45.

**`bench/cmp-agrandissement` (contre l'app de référence).**

| Point | Contenu |
|-------|---------|
| scènes | la scène de `fine-detail-flicker` et la scène dense, reconstruites à l'identique des deux côtés (fiche sans ambiguïté, brief de P3 « Comparaison ») |
| réglages | mêmes définitions de sortie, même fraction, même cadence ; l'app de référence avec TSR à son niveau par défaut (Epic) et à son meilleur réglage raisonnable, jamais bridée ; sans ombres, ciel ni post-traitement tant que le moteur ne les a pas (brief de P3) |
| mesures | images par seconde (moyenne, 1 % le plus lent), temps de l'agrandisseur (ses statistiques de carte de son côté), mémoire de l'historique, FLIP contre une vérité commune, part qui scintille, captures |
| qui lance | le côté de l'app de référence est lancé par le mainteneur (brief de P3) |
| sortie | une table par scène ; plancher et cible dits tenus ou manqués, avec la cause (`docs/regles/05`) |
| limite | les chiffres valent pour la machine de mesure (macOS, Metal), où le backend de l'app de référence est moins complet qu'ailleurs ; le rapport le rappelle (brief de P3) |

### Ce que le premier rapport publie

| Ligne du rapport | Source |
|------------------|--------|
| C-10 de l'agrandisseur (temps, images par seconde) contre l'app de référence | `bench/cmp-agrandissement` |
| C-11 « non mesuré » (DEC-074), captures côte à côte, FLIP contre le mode de référence | B1 |
| mémoire de l'historique contre le calcul de l'app de référence (spec §7) | B17 |
| coût au repos | B5, `bench/scene-immobile-gpu` |
| couverture des commandes et des réglages | essai de parité |
| ce qui est conçu sans être mesuré | table des chemins (§3.9) |

### Les mires

| Mire | Lot qui l'écrit | Ce qu'elle juge ici |
|------|-----------------|---------------------|
| `motion-reprojection` | `mires-rendu-mouvement` (`014`) | traînée, saut non coupé, vraie coupure (§3.15) |
| `fine-detail-flicker` | `mires-rendu-scintillement` (`014`) | part qui scintille sur vue immobile, objets fins (§3.25), coupure |
| `scale-render` | `mires-rendu-echelle` (`014`) | L-REPOS sur les passes de `Resolve` (vue figée) |
| `ghost-resolve` | **`image-temporelle-L14-mire-de-traine`** (ce design, la seule qui manque) | traînée d'un objet qui glisse puis s'arrête ; résolution qui varie en plein mouvement ; images pour suivre et d'oubli déclarées (§3.20 ter) |

Chaque lot de ce design qui touche une passe fait passer ces mires, vertes, avec leur mutant rouge
(règle R7 de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`), avant sa fusion.

### Essais unitaires et d'intégration

Les essais sont nommés dans chaque partie : §3.20 quater (gigue, mouvement, historique), §3.36
quinquies (étage 2), §3.43 quater (résolution dynamique), §3.51 ter (fabricants), §4 (U4.x), table des
commandes (§9). S'y ajoutent :

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `upscale_off_costs_nothing` | module éteint : aucune passe, aucun historique, aucun système (§3.4) | L1 |
| `service_node_allocates_nothing` | C-2 | L1, L3, L4 |
| `method_is_resolved_once_per_image` | §3.6 | L1 |
| `edge_antialias_keeps_no_history`, `edge_antialias_softens_a_stair`, `edge_antialias_keeps_thin_lines`, `edge_antialias_off_costs_nothing` | §3.28 ter | L1 |
| `two_methods_never_crash_and_the_refusal_is_said` | EX-17 | L1 |
| `every_variant_is_prepared_at_load` | aucune compilation après le chargement, chaque niveau et méthode déclarés (C-3) | L2 |
| `no_mean_or_deviation_of_colour_in_the_rejection` | revue automatique : aucune variance de couleur dans les shaders de rejet (recherche de motifs dans les sources Slang, liste fermée) | L2, L13 |
| `still_view_submits_none_of_its_passes` (étendu) | `Resolve` comprise | L3 |
| `everything_is_given_back_when_turned_off` | §6 | L1 |
| `vendor_sdk_is_never_loaded_in_the_editor_process` | D11, DEC-340 : dans le processus de l'éditeur, aucune bibliothèque de fabricant n'est jamais chargée, quels que soient les réglages ; dans le processus enfant de « Jouer », elle l'est | L6 |

**Exemple exécutable.** `examples/p3-agrandissement` (lot L3, qui possède aussi sa ligne `members`) : la scène dense de `examples/p3-scene` (brief de
P3), une caméra qui se promène puis s'arrête ; le terminal choisit la méthode, la fraction, la boucle,
la vue de diagnostic ; il montre le gel (temps de carte nul) et la coupure. Lancé et piloté depuis le
terminal (règle n°3).

**Module au choix** (DEC-101) : l'essai `upscale_off_costs_nothing` prouve qu'éteint il ne coûte rien ;
le rapport de L1 publie la taille du binaire du jeu d'exemple avec et sans `upscale`, et avec et sans
`upscale_learned` (poids compris).

### Les images d'essai synthétiques

Les essais unitaires des passes tournent sur le backend de référence de `gpu` (en CI, sans carte) et
sur Metal. Ils emploient des entrées **fabriquées**, pas des scènes, pour connaître la vérité exacte :

| Image d'essai | Ce qu'elle porte | Essais qui la lisent |
|---------------|------------------|----------------------|
| damier fixe | couleur à bords nets, profondeur plane, mouvement nul | `samples_enter_at_their_true_position`, convergence, gel |
| damier en translation sous-pixel | translation connue de (0,37 ; 0,11) pixel de sortie par image | `motion_is_read_where_it_is_used`, traînée |
| marche de profondeur | un plan proche qui glisse devant un plan loin | désocclusion, `ghost-resolve` miniature |
| lignes plus fines qu'un pixel | lignes de 0,3 pixel de rendu, tampon de visibilité avec deux objets | objets fins, scintillement |
| couche transparente | une bande de transmittance 0,5 qui bouge sans mouvement | mode `separate` contre `merged` |
| saut d'exposition | pré-exposition × 2¹⁰ entre deux images | `exposure_jump_keeps_the_history_in_range` |
| caméra lointaine | coordonnées à 10⁷ m | `far_from_origin_motion_is_exact` |
| rejet massif | image N sans rapport avec N−1 | `mass_rejection_cuts_without_a_readback_wait` |

Ces images vivent dans `crates/t3dd_upscale/tests/data/` (générées par l'essai lui-même quand c'est
possible ; aucune image d'un autre jeu).

### Les revues ciblées, à chaque lot

| Revue | Ce qu'elle cherche | Qui |
|-------|--------------------|-----|
| brevets | aucune moyenne ni écart-type de couleur dans un rejet ; aucun tampon de vecteurs d'avant à plus basse définition ; aucun état caché du réseau ; aucun décalage de gigue agrandi par pixel de sortie (§3.36) | relecture complète (DEC-078) puis conformité |
| noms | aucun nom de l'app de référence dans le code, les commandes, les réglages (`tools/check.sh conformity`) | contrôle automatique |
| `unsafe` | seulement dans les crates-frontière inscrites (§10) | contrôle automatique |
| valeurs en dur | chaque nombre est un réglage ou une constante de la table du §9 | relecture complète |
| fuite de mémoire | la mémoire rendue à l'extinction, au `flush`, à la fermeture d'une vue (`everything_is_given_back_when_turned_off`) | essai |

### Ce que chaque lot fait passer avant sa fusion

| Lot | Essais | Bancs | Mires |
|-----|--------|-------|-------|
| `image-temporelle-L1-contrat` | §3.20 quater (gigue, biais), §3.43 quater (fraction fixe), `upscale_off_costs_nothing`, `method_is_resolved_once_per_image`, `two_methods_never_crash_and_the_refusal_is_said`, `off_method_renders_at_output_definition` | — | `scale-render` (rien ne change sans agrandisseur) |
| `image-temporelle-L2-accumulateur` | §3.13, §3.18, `every_variant_is_prepared_at_load`, `no_mean_or_deviation_of_colour_in_the_rejection`, `mass_rejection_cuts_without_a_readback_wait`, `debug_view_is_absent_from_production` | B1, B2, B4, B17 | `motion-reprojection`, `fine-detail-flicker`, `ghost-resolve` |
| `image-temporelle-L3-coupures-et-gel` | §3.15, §3.19, §3.20 | B5 | `motion-reprojection` (coupures), `scale-render` (repos) |
| `image-temporelle-L4-resolution-dynamique` | §3.43 quater | B11 | `ghost-resolve` en résolution variable |
| `image-temporelle-L5-editeur` | parité du panneau ; chaque mode existant de la section « Résolution » écrit les réglages de la table du §9 | — | — |
| `image-temporelle-L6-socle-des-fabricants` | §3.51 ter, sur le double de fabricant | — | — |
| `image-temporelle-L7-metalfx` | §3.51 ter, essais de frontière | B1, B2, B17 (MetalFX) | `ghost-resolve`, `fine-detail-flicker` sous MetalFX |
| `image-temporelle-L8-dlss` à `image-temporelle-L10-xess` | `adapter_conventions_match_the_sdk` sur le double ; essai de chargement sauté et dit sans la bibliothèque | conçus sans être mesurés | — |
| `image-temporelle-L11-capture-de-donnees` | `dataset_capture_runs_off_the_image`, `dataset_targets_are_the_reference_mode` | — | — |
| `image-temporelle-L12-outil-d-entrainement` | `training_uses_the_same_mix_as_the_engine` | B12 | — |
| `image-temporelle-L13-reseau` | §3.36 quinquies | B1, B2, B3, B13, B15 | les trois mires de L2 |
| `image-temporelle-L14-mire-de-traine` | la mire jouable sur `simple` et son mutant rouge, avant L2 | — | `ghost-resolve` |
| `image-temporelle-L15-banc-de-comparaison` | — | `bench/cmp-agrandissement` | — |

### Le double de fabricant, pour essayer les adaptateurs sans le matériel

DLSS, FSR et XeSS ne tournent pas sur la machine de mesure (DEC-148 : conçus sans être mesurés). Leurs
adaptateurs sont tout de même **essayés à chaque contrôle**, contre un **double** écrit en Rust sûr,
**au niveau d'un trait Rust**, jamais au niveau de l'interface C (DEC-083 : aucun `unsafe` hors d'une
crate-frontière inscrite).

| Point | Règle |
|-------|-------|
| la couture | chaque crate-frontière (`t3dd_dlss_bridge`, `t3dd_fsr_bridge`, `t3dd_xess_bridge`, la partie MetalFX de `t3dd_metal_bridge`) offre son SDK derrière un trait sûr commun, `VendorSdk` (déclaré dans `t3dd_upscale`, `src/vendor.rs`, lot L6) : créer une instance, l'évaluer dans la passe, lire la mémoire et sa source, libérer avec ou sans l'indice de libération, arrêter ; tout l'`unsafe` reste dans la frontière |
| l'adaptateur | il ne parle qu'au trait `VendorSdk` ; il ne voit jamais l'interface C |
| le double | `VendorDouble` réalise `VendorSdk` en Rust sûr, sur le backend de référence de `gpu` : il lit les entrées que la passe de conversion de l'adaptateur a préparées, applique l'agrandisseur `simple`, garde une mémoire globale et un cache réglés par l'essai (pour imiter le §3.14 de DLSS), peut échouer sur demande ; il vit dans `t3dd_upscale` (`src/vendor_double.rs`, lot L6), sous les deux barrières de `07-conventions-rust.md` (option `test-support`, `debug_assertions`) |
| ce qu'il prouve | les conventions converties (§3.50 : l'essai lit les entrées converties et les compare aux valeurs attendues pour chaque SDK), les états du graphe (§3.44 bis), le refus d'une sortie fausse, la mesure globale, le budget et sa règle (§3.45), `flush` avec et sans arrêt |
| ce qu'il ne prouve pas | la qualité, le coût et la stabilité du vrai SDK : « conçu sans être mesuré », dit dans chaque rapport |

Chaque frontière (`t3dd_dlss_bridge`, `t3dd_fsr_bridge`, `t3dd_xess_bridge`) a aussi un essai qui
**charge** la vraie bibliothèque quand elle est présente sur la machine (sinon l'essai est sauté et le
dit), pour que la première machine Windows qui la porte la vérifie sans changement de code.

### Les essais de la frontière MetalFX (dans `t3dd_metal_bridge`)

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `metalfx_temporal_scaler_is_created_and_destroyed` | création et destruction sans fuite (compte des objets Metal) |
| `metalfx_reads_its_scale_bounds_on_the_device` | bornes de fraction lues, jamais supposées |
| `metalfx_encodes_into_the_pass_command_buffer` | l'agrandisseur s'encode dans le tampon prêté par la passe ; aucun tampon de plus |
| `metalfx_reset_flag_follows_the_cut` | l'indicateur de remise à zéro suit nos coupures |
| `metalfx_reactive_mask_is_given_when_present` | le masque de réactivité est passé quand le contrat l'a |
| `metalfx_memory_is_measured` | §3.45 : taille de l'appareil avant et après la création |

Ces essais tournent sur la machine de mesure (Metal), dans le profil des essais de la frontière
(`bridge-alloc`), comme les essais existants de `t3dd_gpu_metal`.

Un essai de frontière qui échoue bloque la fusion du lot L7 ; il ne bloque aucun autre lot, puisque
MetalFX est un module éteint par défaut et que la vue garde son repli `accumulate`.
