# Image temporelle — 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots (partie 10/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Décisions du mainteneur appliquées dans ce design

| Décision | Ce qu'elle dit | Où ce design l'applique |
|----------|----------------|-------------------------|
| DEC-155 | la génération d'images ne compte jamais pour C-10 | §3.38 (la boucle ne la mesure pas), §3.51 |
| DEC-163 | étage analytique et contrat en P3 ; réseau à nous après B1 à B3 ; deux règles contre les brevets de NVIDIA ; fabricants en modules éteints, DLSS d'abord | §3.4, §3.21, §3.29, §3.36, §3.44 |
| DEC-165 | entraînement sur GPU loué ; données du moteur, scènes à nous ou à licence libre | §3.35 |
| DEC-167 | brevets : module de génération éteint, à vecteurs « vers l'arrière » et confiance continue (en P2) | §3.51 (hors de ce design) |
| DEC-313 | vérifier sur internet la meilleure technique à chaque design | §8 « État de l'art » (sources du 2026-12-18) |
| DEC-323 | Unreal est le concurrent à battre ; tout sourcé ; aucun doublon | tables « Face à Unreal » ; §3.2 ; §3.3 |
| DEC-324 | objets fins éteints aux niveaux bas ; transparence en image séparée et masque ; agrandissement simple comme les autres ; une mémoire par joueur ; téléportation par signal et détection | §3.25, §3.24, §3.28, §3.17, §3.15 |
| DEC-327 | mémoire cachée brevetée écartée, autre solution cherchée ; aucun module génératif en P3 ; ajout d'images sans réseau au banc seulement ; code fuité lu, jamais copié | §3.30, §3.29, §3.51, §3.36 |
| **DEC-331** (révise DEC-324 Q-4 et Q-8) | profondeur de champ **après** l'agrandissement par défaut, B7 compare ; mémoire des fabricants mesurée, affichée, libérée par commande, sous un budget qui baisse la qualité ou éteint ; le moteur n'impose pas leur taille | §3.7, §3.3, §3.5 ; §3.45 |
| DEC-326 Q-11 | flou de mouvement après l'agrandissement, en pleine définition | §3.3, §3.7 |

### 13.2 Écarts au brief et aux règles

| Écart | Coût | Pourquoi |
|-------|------|----------|
| Le brief de P3 nomme le design `upscaling.md` ; ce design vit dans `032-…/007-image-temporelle-sommaire-et-validation.md` | les renvois de `014` (« `upscaling.md` ») et le champ `design` de `crates/t3dd_upscale/Cargo.toml` pointent vers l'ancien nom | format des dossiers de P1 (DEC-323) ; le lot L1 repointe le manifeste ; l'agent qui conduit repointe les renvois des autres designs |
| Le brief demande « un portage de FSR vers Metal à évaluer » | aucun lot de portage | évalué ici (§3.48) : le modèle ML est fermé ; le repli analytique ne gagnerait rien sur l'étage 1 ; MetalFX couvre Apple ; rouvrable par B1 sur Windows |
| T-RND-11 (génération d'images) : SHOULD de P3 | ce design n'écrit aucun générateur | DEC-155, DEC-163 : module à part, point d'accroche à `presentation` ; ce design donne ses entrées |
| L'étage 2 est éteint par défaut en P3 | `auto` = `accumulate` tant que B1 à B3 n'ont pas parlé | DEC-163 ; règle de décision écrite d'avance (§3.36 quater) |
| La résolution dynamique attend R-U1 | sans R-U1, seuls `fixed` et `pixel_budget` | aucune recompilation dans l'image (C-3) |
| L'étage 2 suppose trois capacités absentes de la table de `gpu.md` | sans G-U1, seul le chemin `plain` en 32 bits | DEC-142 : chemins écrits, bloqués et dits |

### 13.3 Demandes aux autres designs

Ce design n'écrit que dans son dossier. Chaque demande est une **précision à écrire dans le texte du
design visé**, sur la branche du lot qui en a besoin (DEC-322) ; l'agent qui conduit la porte.

| Demande | Design visé | Contenu | Lot qui en a besoin |
|---------|-------------|---------|---------------------|
| **R-U1** | `012` graphe de rendu (§3.9) | une étendue de ressource `Extent::Scaled { cell }` : la cellule (un mot atomique, comme `OutputExtent`) porte la fraction de l'image ; capacité = capacité de sortie × fraction maximale ; `PlanImageTask` en tire l'étendue réelle ; zone de rendu, ciseau et lancements suivent | L4 |
| **R-U2** | `014` rendu de la scène (§3.9, §3.20, API) | deux étendues dans une vue : **rendu** (avant `Resolve`) et **sortie** (à partir de `Resolve`) ; deux couleurs, `scene_colour` (rendu, écrite par la lumière, l'atmosphère, la transparence) et `view_colour` (sortie, écrite par `Resolve`, lue par `Helpers` et `Export`) ; sans le module `upscale`, les deux étendues et les deux couleurs n'en font qu'une | L1 |
| **R-U3** | `014` (§3.15) | écrire dans son texte les conventions logiques du §3.5 : unités, sens, gigue retirée, delta de profondeur, disposition des bits du masque ; le format physique reste à `014` | L2 |
| **R-U4** | `014` (§3.14, `shaders/surface.slang`) | multiplier les dérivées exactes par `view.mip_bias_scale` | L1 |
| **R-U5** | `015` éclairage et matières | un fait du processeur `animated_materials_present` (une matière animée par le temps est visible) ; recopier dans la table des matières la réactivité (4 bits) et le drapeau d'animation de pixel que la passe de vitesse lit | L3 (fait), L2 (bits) |
| **R-U6** | `024` ombres, ciel et image | l'état d'exposition de 16 octets dans l'image (§3.5) ; un fait `exposure_settle_images` ; la couche transparente au format du §3.5 ; la profondeur de champ après l'agrandissement (DEC-331) et son ordre de banc « avant » sur l'ancre `before_upscale` pour B7 | L2, L3 |
| **R-U7** | `015`, `024`, P10 (historiques à la définition de rendu) | lire `upscale.fraction_changed` et `upscale.history_cut` ; ne pas redémarrer un historique sur un changement de fraction (leçon D-37 de Trillion3D) | — (à leurs designs) |
| **G-U1** | `gpu.md` (table des capacités) | trois lignes : `wave_ops` (opérations de sous-groupe, taille lue), `float16` (arithmétique 16 bits), `int8_dot` (produit scalaire entier 8 bits empaqueté) ; une colonne par API, comme les autres | L2 (`wave_ops`, `float16`), L12 (`int8_dot`) |
| **G-U2** | `gpu.md` | une passe de calcul qui **prête son encodeur natif** à une crate-frontière pour un SDK, avec les états d'entrée et de sortie déclarés | L6 |
| **F-U1** | `tools/frontieres-autorisees.txt` (agent qui conduit, DEC-086) | étendre la ligne de `t3dd_metal_bridge` à MetalFX (`objc2-metal-fx`) ; ajouter `t3dd_dlss_bridge`, `t3dd_fsr_bridge`, `t3dd_xess_bridge`, dossier fait (§10) | L6 à L9 |
| **N-U1** | `niveaux-de-rendu` | lire `fraction_pinned_low_ms` ; prendre les valeurs par niveau du §9 comme point de départ | — |
| **P-U1** | `presentation` | publier la période visée (budget) et le temps de carte avec son numéro d'image et son retard, ce que §3.12 de `presentation` promet déjà ; aucune forme neuve | L4 |

### 13.4 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| l'étage 1 n'atteint pas « ≤ ½ du temps de TSR » | la cible de C-10 de l'agrandisseur est manquée (le plancher peut tenir) | B2 tôt (lot L2) ; profils des deux passes ; variante sous-groupe ; si manqué, publié avec la cause |
| la couche transparente sans accumulation crénèle | bords des vitres et de la fumée qui scintillent | B4 compare `separate` et `merged` ; le défaut suit la mesure |
| l'étage 2 sans état caché perd contre un réseau à état | qualité moindre que la recherche publiée | B13 ; DEC-327 demande une autre solution, celle-ci est mesurée ; d'autres pistes (entrées multi-échelles calculées par l'arithmétique) restent ouvertes |
| `reads_weight` jugé trop proche d'une carte de caractéristiques par le conseil | variante à retirer | la variante « faux » est écrite et mesurée (Q-U3) |
| le gel se pose alors qu'un changement n'est connu que de la carte (une matière animée non déclarée) | image figée fausse | faits de `015` (R-U5) ; essai `frozen_view_wakes_on_each_fact` ; le réglage `upscale.freeze.enabled` coupe le gel par projet |
| les conventions d'un SDK lues de travers | fantômes sous un fabricant | §3.50 bis : lecture obligatoire ; essai `adapter_conventions_match_the_sdk` avec mutant |
| R-U1 tarde | pas de résolution dynamique | `pixel_budget` est déjà un gain (§3.37) ; la boucle est écrite et testée sans la carte (fonction pure) |
| la capture de données dépasse le disque | DEC-131 | `upscale.dataset.path` hors du dépôt ; `upscale.dataset.delete` ; volume mesuré par B12 |
| brevets non lus (US 12,711,576, US 12,749,148, US 12,749,147) | risque juridique | règles de conception du §3.36 ; conseil avant la sortie commerciale (DEC-163) |

### 13.5 Questions pour le mainteneur

- **Q-U1 — Faut-il allumer `dynamic` par défaut aux niveaux de jeu dès que R-U1 existe ?**
  A (recommandé) : oui ; `fixed` reste le défaut des films. B : `pixel_budget` partout, `dynamic` au
  choix du projet.
- **Q-U2 — La cible de C-10 pour l'agrandisseur seul : « ≤ ½ du temps de TSR » à même fraction ?**
  A (recommandé) : oui, comme cible publiée, le plancher restant « strictement moins ». B : cible
  « égal à TSR », plus prudente.
- **Q-U3 — Le réseau peut-il lire le poids accumulé (une valeur de l'arithmétique, pas du réseau) ?**
  A (recommandé) : oui par défaut, la variante sans lecture écrite et mesurée, le conseil tranche avant
  la sortie. B : non, jusqu'à l'avis du conseil.
- **Q-U4 — Un Mac à puce M5 Pro ou M5 Max prêté pour mesurer MetalFX redessiné et les tenseurs de
  Metal 4 (question Q12 de l'étude, encore ouverte) ?** A (recommandé) : oui, pour B2, B3 et MetalFX
  seulement. B : conçu sans être mesuré.

### 13.6 Ce qui n'a pas pu être vérifié

- Les conventions exactes de DLSS, FSR 4 et XeSS (signe et unité du mouvement, plage de la gigue,
  profondeur) : à lire au lot de chaque adaptateur (§3.50 bis).
- Le *DLSS Programming Guide* 310.6 §3.14 et le tableau « Post processing B » de FSR 4.1.2 : cités
  d'après DEC-331, non relus ici.
- Ce que Slang 2026.24 expose des matrices coopératives sur chaque API ; la vitesse des tenseurs de
  Metal 4 sur M2 Max.
- La licence de toute la chaîne de `burn` ou `candle` avec CUDA ; celle de `objc2-metal-fx` et de
  `libloading` sur toute leur chaîne (licences de tête lues).
- Les largeurs du réseau (S, M, L) : aucune source ; points de départ à mesurer.
- Tous les coûts en millisecondes de ce design : aucun n'est mesuré ; les chiffres de mémoire et de
  trafic sont des calculs sur les formats.
- Les chiffres de l'app de référence (mémoire, passes) viennent de la spec (lecture du source, calcul),
  jamais d'une mesure.

### 13.7 Les recommandations et les questions de l'étude, une par une

| Recommandation de l'étude | Ce que ce design en fait |
|---------------------------|--------------------------|
| R1 deux étages à nous | §3.21, §3.29 ; étage 2 avec noyau elliptique (mise à jour, T1) |
| R2 aucun écart-type, aucun tampon de vecteurs bas-rés | §3.36, revue à chaque lot ; règles 1 à 4 de la mise à jour ajoutées |
| R3 vitesse universelle et masques | reçus de `014` ; conventions au §3.5 ; quatre essais d'enregistrement (mise à jour, §2.3) |
| R4 un seul contrat | §3.5, §3.6, §3.44 |
| R5 trois variantes de multiplication | §3.33 |
| R6 entraînement et données à nous | §3.35, §3.35 bis ; perte temporelle petite (Frozen History) |
| R7 génération d'images à part | §3.51 : entrées seulement |
| R8 chaîne finale | `024` (§3.3) |
| R9 résolution dynamique à entrée dynamique | §3.37 à §3.43 |
| R10 scène immobile | §3.19 |
| T2 historique minimal | §3.14, §3.27 : couleur, poids, profondeur la plus proche |
| T3 enregistrement exact | §3.13 |
| T4 converger puis geler | §3.19 |
| T5 garantie « reconstructif » | §3.32, B15 |
| T6 extrapolation sans réseau | au banc B16 seulement, hors de ce design (DEC-327) |
| T7 mouvement sans gigue, masque de transparence | §3.5, §3.24 |
| T8 fin d'image à coût compté | `024` |

| Question de l'étude | État |
|---------------------|------|
| Q1 ordre de construction | tranchée (DEC-163) : étage 1 d'abord, réseau après B1 à B3 (lots L2 puis L12) |
| Q2 brevets | tranchée (DEC-163) : règles de conception, conseil avant la sortie |
| Q3 produits des fabricants | tranchée (DEC-163) : modules éteints, DLSS d'abord ; lots dans l'ordre de ce qui se mesure (§3.44) |
| Q4 matériel d'entraînement | tranchée (DEC-165) : GPU loué |
| Q5, Q6 tonalité, effets de caméra | `024` |
| Q7 génération d'images | tranchée (DEC-163) |
| Q8 réseau sans mémoire cachée | tranchée (DEC-327) : §3.30 |
| Q9 module génératif | tranchée (DEC-327) : aucun en P3 |
| Q10 extrapolation au banc | tranchée (DEC-327) : B16 seulement |
| Q11 code fuité | tranchée (DEC-327) : lu, jamais copié |
| Q12 Mac M5 | **ouverte** : reprise en Q-U4 |

## 14. Découpage en lots

Abréviation : `U/` = `crates/t3dd_upscale/`. Chaque lot vit dans son arbre git, sur sa branche
(DEC-062). Deux lots ne possèdent jamais le même fichier ; une ligne « touchée » d'un fichier d'un
autre lot est nommée et accordée au seul lot qui la touche.

| Lot | Contenu | Fichiers possédés | Lignes touchées ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|--------------------------|-----------|----------------|
| `upscale-L1` contrat et socle | module `upscale`, trait `Upscaler`, registre et résolution de méthode (§3.6), `ViewUpscaleFacts`, gigue (§3.11), biais (§3.12), fraction fixe et `pixel_budget` (§3.37), crochet de `Resolve`, agrandisseur `simple` (deux filtres), réglages et commandes de base, `FrameGenInputs` | `U/Cargo.toml`, `U/src/lib.rs`, `U/src/contract.rs`, `U/src/registry.rs`, `U/src/facts.rs`, `U/src/jitter.rs`, `U/src/mip_bias.rs`, `U/src/fraction.rs`, `U/src/hook.rs`, `U/src/simple.rs`, `U/src/settings.rs`, `U/src/commands/mod.rs`, `U/src/commands/status.rs`, `U/src/test_support.rs`, `U/shaders/simple.slang`, `U/tests/contract.rs`, `U/licenses/**` | `crates/t3dd_renderer` : la lecture de `view_facts` et l'écriture de la gigue (R-U2, R-U4, accordées par `014`) ; `tools/crates.tsv` (carte des crates) | `014` `rendu-L2` ; R-U2, R-U4 | essais du lot (§12) verts ; `scale-render` vert ; manifeste repointé vers ce design |
| `upscale-L2` accumulateur | étage 1 : `upscale_prepare`, `upscale_accumulate`, historiques, transparence (deux modes), objets fins, niveaux de qualité, ancre `before_upscale` | `U/src/accumulate/**`, `U/shaders/prepare.slang`, `U/shaders/accumulate.slang`, `U/shaders/common.slang`, `U/tests/accumulate.rs`, `U/tests/data/**`, `bench/upscale-qualite/**`, `bench/upscale-cout/**`, `bench/upscale-rejet/**`, `bench/upscale-memoire/**` | une ligne de `U/src/lib.rs` et de `U/src/registry.rs` (enregistrer `accumulate`) | L1 ; R-U3 ; G-U1 (sinon chemin 32 bits) ; mires de `014` | B1, B2, B4, B17 publiés ; trois mires vertes |
| `upscale-L3` coupures et gel | causes de coupure (§3.15), compteur de rejet et coupure par la carte, gel et réveil (§3.19), événements | `U/src/cuts.rs`, `U/src/freeze.rs`, `U/src/events.rs`, `U/src/commands/history.rs`, `U/tests/cuts.rs`, `U/tests/freeze.rs`, `bench/upscale-immobile/**` | une ligne de `U/src/lib.rs` ; une ligne de `U/shaders/accumulate.slang` (lecture du compteur, accordée par L2) | L2 ; R-U5, R-U6 (faits ; sans eux le gel est plus prudent, dit) | B5 publié ; `still_view_submits_none_of_its_passes` vert avec `Resolve` |
| `upscale-L4` résolution dynamique | `FractionController`, mesures, garde-fou, bornes, commandes de la boucle | `U/src/dynamic/**`, `U/src/commands/dynamic.rs`, `U/tests/dynamic.rs`, `bench/upscale-resolution-dynamique/**` | une ligne de `U/src/lib.rs` et de `U/src/fraction.rs` | L1 ; R-U1 ; P-U1 | B11 publié |
| `editeur-agrandissement` | la section « Résolution » et les vues de diagnostic du panneau « Qualité » (§9, « Dans l'éditeur ») | `crates/t3dd_editor/src/quality_upscale.rs`, `crates/t3dd_editor/tests/quality_upscale.rs`, `U/src/debug.rs`, `U/shaders/debug.slang` | une ligne de `crates/t3dd_editor/src/panels.rs` (la section) ; un libellé par ligne dans le fichier des libellés de l'éditeur | L1, L3 | parité du panneau ; aucune action sans commande |
| `upscale-L6` MetalFX | module `upscale_metalfx`, frontière MetalFX | `crates/t3dd_upscale_metalfx/**`, `crates/t3dd_metal_bridge/src/metalfx.rs` | une ligne de `crates/t3dd_metal_bridge/src/lib.rs` et de son `Cargo.toml` ; F-U1 | L2 ; G-U2 ; F-U1 | B1, B2, B17 avec MetalFX ; essais de frontière verts |
| `upscale-L7` DLSS | module `upscale_dlss`, frontière | `crates/t3dd_upscale_dlss/**`, `crates/t3dd_dlss_bridge/**` | F-U1 | L2 ; G-U2 ; F-U1 | essais sur le faux SDK ; conçu sans être mesuré |
| `upscale-L8` FSR | module `upscale_fsr`, frontière | `crates/t3dd_upscale_fsr/**`, `crates/t3dd_fsr_bridge/**` | F-U1 | L2 ; G-U2 ; F-U1 ; licence du SDK lue | idem |
| `upscale-L9` XeSS | module `upscale_xess`, frontière | `crates/t3dd_upscale_xess/**`, `crates/t3dd_xess_bridge/**` | F-U1 | L2 ; G-U2 ; F-U1 | idem |
| `upscale-L10` capture de données | `upscale.capture.inputs`, `upscale.dataset.*` | `U/src/capture.rs`, `U/src/commands/capture.rs`, `U/tests/capture.rs` | une ligne de `U/src/lib.rs` | L2 ; mode de référence de `014` | essais du lot verts |
| `upscale-L11` outil d'entraînement | `t3dd_upscale_train` (outil), protocole, export des poids | `crates/t3dd_upscale_train/**`, `bench/upscale-entrainement/**` | `Cargo.toml` du workspace (la dépendance choisie) | L10 ; licence de la chaîne contrôlée ; le protocole s'écrit dans le texte du §3.35 de ce design, sur la branche du lot | B12 publié ; un jeu de poids S entraîné |
| `upscale-L12` étage 2 | module `upscale_learned` : décideur, trois chemins, poids, calibration | `crates/t3dd_upscale_learned/**`, `bench/upscale-multiplication/**`, `bench/upscale-sans-etat/**` | une ligne de `U/shaders/accumulate.slang` (lecture des décisions, accordée par L2) | L2, L11 ; G-U1 (`int8_dot`) | B1, B2, B3, B13, B15 publiés ; défaut décidé par la règle du §3.36 quater |
| `mires-agrandissement-traine` | la mire `ghost-resolve` | fichiers de la mire dans la crate des familles de l'image de `mires.md` (nommés par l'amendement de `mires.md`, comme pour `014`) | — | `mires-L3` ; L2 | mire verte, mutant rouge |
| `bench-cmp-agrandissement` | comparaison avec l'app de référence | `bench/cmp-agrandissement/**` | — | L2, L3 ; scènes `cmp-*` de `014` | fiche, résultats publiés ; côté de l'app de référence lancé par le mainteneur |

**Ordre.** L1 → L2 → (L3, L4, L6, L10 en parallèle) → (L11, `editeur-agrandissement`,
`mires-agrandissement-traine`, `bench-cmp-agrandissement`) → L12. L7 à L9 suivent L2 et G-U2, sans
priorité sur le chemin de la machine de mesure (conçus sans être mesurés). Un lot neuf s'inscrit dans
`docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant son départ (l'agent qui conduit).

### 14.1 Le détail de chaque lot

Chaque lot reçoit dans sa consigne ce design, la spec `001-etude-reference.md` et les études `002` à
`006` (DEC-260). Son rapport dit, section par section, ce qui est suivi ou non. Il cherche l'état de
l'art de l'algorithme qu'il écrit avant de l'écrire (DEC-313) et le cite dans son rapport.

**`upscale-L1` contrat et socle.**

1. Repointer `crates/t3dd_upscale/Cargo.toml` (`design`) vers ce fichier ; déclarer le module
   (`[package.metadata.t3dd.module]` : `name = "upscale"`, hôtes jeu et éditeur, `requires` = render,
   render_graph, shader ; actif par défaut).
2. Écrire le contrat (§3.5, §4) et le registre (§3.6), avec la liste de repli et les refus dits.
3. Écrire la gigue (§3.11) : Halton (2,3) et R2, longueur impaire, indice continu, emprunt d'indice.
4. Écrire le biais (§3.12) et la fraction fixe et `pixel_budget` (§3.37) ; publier `ViewUpscaleFacts`.
5. Écrire le crochet de `Resolve` et l'agrandisseur `simple` (deux filtres) ; lire et citer la licence
   MIT du code d'AMD avant d'écrire `edge_adaptive`, garder l'avis dans `U/licenses/`.
6. Écrire les réglages du §9 qui concernent ces points, `upscale.status`, `upscale.methods.list`.
7. Essais du lot ; taille du binaire avec et sans le module.

Fin : une vue de `examples/p3-scene` rend à fraction 0,5 par `simple`, sans crénelage de plus que la
définition de rendu ; `scale-render` vert ; aucune passe quand le module est éteint.

**`upscale-L2` accumulateur.**

1. Lire Karis 2014 et Yang 2020 (§3.21) ; vérifier sur internet qu'aucune méthode publiée plus récente
   ne bat la boîte min/max avec écrêtage pour un accumulateur à règles (DEC-313), et le citer.
2. Écrire `upscale_prepare` (§3.22) et `upscale_accumulate` (§3.23), les historiques (§3.14), la
   transparence (§3.24), les objets fins (§3.25), les axes de recette (§3.26).
3. Écrire les quatre essais d'enregistrement (§3.13) **avant** les passes : ils jugent aussi `014`.
4. Poser l'ancre `before_upscale` (B7, DEC-331).
5. Bancs B1, B2, B4, B17 ; fixer les défauts marqués « à mesurer » qu'ils tranchent, dans le texte de ce
   design (§9), sur la branche du lot.
6. Faire passer `motion-reprojection`, `fine-detail-flicker`, `ghost-resolve`.

Fin : les défauts des réglages de l'étage 1 sont mesurés ; la comparaison avec TSR est prête pour
`bench-cmp-agrandissement`.

**`upscale-L3` coupures et gel.**

1. Écrire les causes de coupure (§3.15) et le compteur de rejet lu par la carte (U4.9).
2. Écrire le gel et le réveil (§3.19) à partir des faits de `014`, `015` et `024` ; sans R-U5 ou R-U6,
   le gel attend un réveil prudent (il ne se pose pas quand le module de lumière est pris), dit dans
   `upscale.status`.
3. Écrire les événements (§9) et `upscale.history.cut`, `upscale.freeze.wake`.
4. Banc B5 ; étendre `still_view_submits_none_of_its_passes` à `Resolve`.

Fin : une vue immobile ne soumet aucune passe après `after_images` ; un saut non dit se coupe au plus
une image après ; chaque coupure a sa cause et son événement.

**`upscale-L4` résolution dynamique.**

1. Vérifier que R-U1 est fusionné dans `012` ; sinon, écrire la boucle et ses essais purs, et laisser
   `dynamic` bloqué et dit.
2. Écrire `FractionController` (§3.38), sa lecture des mesures (§3.39), le garde-fou (§3.40), le partage
   entre vues (§3.42 bis).
3. Banc B11 contre la résolution dynamique de l'app de référence.

Fin : B11 publié ; les seuils proposés tenus ou dits manqués avec leur cause.

**`editeur-agrandissement`.**

1. Écrire les lignes de la section « Résolution » du panneau « Qualité » et l'entrée « Agrandissement »
   du menu de diagnostic (§9, « Dans l'éditeur ») avec les composants communs de l'éditeur (DEC-265) :
   aucun champ dessiné à la main.
2. Chaque ligne appelle une commande ou un réglage ; l'essai de parité le vérifie.
3. Les vues de diagnostic (`U/src/debug.rs`, `U/shaders/debug.slang`) : axe `debug`, absent d'une
   sortie « production ».

Fin : tout ce que le panneau montre se lit par commande ; rien de plus.

**`upscale-L6` MetalFX.**

1. Lire la documentation d'Apple (§3.50 bis) ; lever les « à vérifier » de la colonne MetalFX.
2. Écrire la frontière dans `t3dd_metal_bridge` (F-U1 fait) et l'adaptateur (§3.44, §3.46).
3. Mesure de la mémoire, `flush`, budget (§3.45).
4. B1, B2, B17 avec MetalFX ; mires sous MetalFX.

Fin : MetalFX est choisissable par `upscale.method = metalfx` ; sa table de mesure est publiée ; il
n'entre dans `auto` que s'il gagne (§3.44 ter).

**`upscale-L7`, `upscale-L8`, `upscale-L9` DLSS, FSR, XeSS.**

1. Lire le document du SDK (§3.50 bis) ; lire et citer sa licence.
2. Écrire la frontière et l'adaptateur ; le faux SDK des essais (§12).
3. Essais sur le faux SDK ; essai de chargement sauté et dit sans la bibliothèque.

Fin : conçu sans être mesuré, dit dans le rapport ; la première machine qui porte le SDK lance les
mêmes essais sans changement de code.

**`upscale-L10` capture de données.**

1. Écrire `upscale.capture.inputs` et `upscale.dataset.capture` (§3.35, §3.35 bis) sur le mode de
   référence de `014`.
2. Fiches de licence des scènes ; effacement (`upscale.dataset.delete`, essai à blanc).

Fin : une séquence capturée, relue par l'outil de L11 ; rien n'est écrit dans l'image.

**`upscale-L11` outil d'entraînement.**

1. Contrôler la chaîne de licences de `burn` et de `candle` avec leurs options (`tools/check.sh deny`)
   avant tout code ; un refus remonte au mainteneur.
2. Banc B12 ; choisir la bibliothèque (DEC-102) ; écrire le protocole dans le texte du §3.35.
3. Entraîner un réseau S sur un GPU loué (DEC-165) ; exporter les poids au format du §3.34.

Fin : un jeu de poids S, sa provenance, ses mesures de validation.

**`upscale-L12` étage 2.**

1. Vérifier sur internet l'état de l'art des réseaux à noyau pour l'agrandissement depuis le
   2026-12-18 (DEC-313) ; écrire ce qui change dans le texte de ce design.
2. Écrire `upscale_decide`, les trois chemins (§3.33), la lecture des poids (§3.34), la calibration
   (§3.36 ter).
3. Essais du §3.36 quinquies ; B1, B2, B3, B13, B15.
4. Appliquer la règle du §3.36 quater ; proposer le nouveau défaut de `auto` au mainteneur.

Fin : la table de décision publiée ; l'enveloppe convexe sans violation.

**`mires-agrandissement-traine`.** La mire `ghost-resolve` selon `mires.md` : scène, régimes (cadences
12, 30 et 120 ; résolution qui varie), mesure de la traînée, images déclarées (§3.20 ter), mutant rouge.

**`bench-cmp-agrandissement`.** La fiche, les deux scènes reconstruites, la commande du côté du moteur ;
le mainteneur lance le côté de l'app de référence ; le rapport dit le plancher et la cible de C-10, et
C-11 « non mesuré » avec les captures (DEC-074).

### 14.2 Ce que chaque lot rend au conducteur

| Lot | Rend |
|-----|------|
| tous | rapport (`docs/regles/gabarits/rapport.md`) ; `tools/check.sh` vert ; relecture complète lancée par le conducteur (DEC-078), puis conformité ; arbre, `target/` et branche locale effacés après fusion (DEC-131) |
| L1 | le repointage du manifeste ; la carte des crates à jour |
| L2, L4, L12 | les défauts mesurés écrits dans le texte de ce design (§9), sur la branche du lot |
| L6 à L9 | la levée des « à vérifier » de §3.50, écrite dans ce design |
| L11 | le protocole d'entraînement écrit au §3.35 |
| tous ceux qui touchent une passe | les mires vertes et leurs mutants rouges |

**Ce qu'aucun lot ne fait.** Aucun lot n'écrit de génération d'images, de profondeur de champ, de flou
de mouvement, de bloom, d'exposition, de tonalité, de netteté de sortie ni de grain : ce sont les
sujets de `024`, de `presentation` et de T-RND-11 (§3.3). Aucun lot ne touche `docs/specs/A-FAIRE-DANS-L-ORDRE.md`
ni `tools/frontieres-autorisees.txt` : l'agent qui conduit les tient.
Un lot qui découvre un besoin hors de ce découpage le dit au conducteur ; il ne l'écrit pas.
