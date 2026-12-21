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
| **DEC-331** (révise DEC-324 Q-4 et Q-8 ; sources relues le 2026-12-18 : DLSS 310.6.0 §3.14, FSR 4.1.2) | profondeur de champ **après** l'agrandissement par défaut, B7 compare ; mémoire des fabricants mesurée, affichée, libérée par commande, sous un budget qui baisse la qualité ou éteint ; le moteur n'impose pas leur taille | §3.7, §3.3, §3.5 ; §3.45 |
| DEC-326 Q-11 | flou de mouvement après l'agrandissement, en pleine définition | §3.3, §3.7 |
| **DEC-332** | brevets : on n'emploie jamais une technique brevetée ; on peut s'en inspirer pour faire mieux par une autre voie ; pas de second poste de mesure M5 | §3.36 (une colonne « autre voie » par brevet) ; §3.30 ; §3.9 et §3.46 (chemins M5 conçus sans être mesurés) ; question Q12 de l'étude tranchée « non » |
| **DEC-340** | aucun SDK d'agrandisseur d'un fabricant dans le processus de l'éditeur ; seulement dans le processus enfant de « Jouer » | §7 D11 ; §3.45 ; essai `vendor_sdk_is_never_loaded_in_the_editor_process` (lot L6) |
| **DEC-348** | cinq niveaux de rendu dans toutes les specs (T-RND-40), le niveau sans plafond du film reste | §3.26 ; table des réglages (§9) |
| **DEC-360** | transparence fusionnée aux deux niveaux de rendu les plus bas, image séparée aux autres (précise DEC-324) | §3.24 ; table des niveaux (§3.26, §9) |
| **DEC-349** | `014` dessine chaque vue à une taille de rendu et à une taille de sortie (R-U2 accordée) ; une précision s'écrit au texte de `014` | §13.3 R-U2 ; lot `rendu-deux-tailles` de `014` |
| **DEC-336** | résolution dynamique active par défaut en jeu, fixe pour les films ; cible publiée : au plus la moitié du temps de l'agrandisseur d'Unreal, à fraction égale ; réseau en deux variantes, avec et sans lecture du poids accumulé, mesurées, on garde la meilleure qui évite les brevets | §3.37 et §9 (`upscale.fraction.mode = dynamic`) ; §1 et §12 (cible C-10) ; §3.30, §3.36, §9 (`upscale.learned.reads_weight`) |

### 13.2 Écarts au brief et aux règles

| Écart | Coût | Pourquoi |
|-------|------|----------|
| Le brief de P3 nomme le design `upscaling.md` ; ce design vit dans `032-…/007-image-temporelle-sommaire-et-validation.md` | les renvois de `014` (« `upscaling.md` ») et le champ `design` de `crates/t3dd_upscale/Cargo.toml` pointent vers l'ancien nom | format des dossiers de P1 (DEC-323) ; le lot L1 repointe le manifeste ; l'agent qui conduit repointe les renvois des autres designs |
| Le brief demande « un portage de FSR vers Metal à évaluer » | aucun lot de portage | évalué ici (§3.48) : le modèle ML est fermé ; le repli analytique ne gagnerait rien sur l'étage 1 ; MetalFX couvre Apple ; rouvrable par B1 sur Windows |
| T-RND-11 (génération d'images) : SHOULD de P3 | ce design n'écrit aucun générateur | DEC-155, DEC-163 : module à part, point d'accroche à `presentation` ; ce design donne ses entrées |
| L'étage 2 est éteint par défaut en P3 | `auto` = `accumulate` tant que B1 à B3 n'ont pas parlé | DEC-163 ; règle de décision écrite d'avance (§3.36 quater) |
| La résolution dynamique attend R-U1 | sans R-U1, seuls `fixed` et `pixel_budget` | aucune recompilation dans l'image (C-3) |
| L'étage 2 suppose trois capacités absentes de la table de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | sans G-U1, seul le chemin `plain` en 32 bits | DEC-142 : chemins écrits, bloqués et dits |

### 13.3 Demandes aux autres designs

Ce design n'écrit que dans son dossier. Chaque demande est une **précision à écrire dans le texte du
design visé**, sur la branche du lot qui en a besoin (DEC-322) ; l'agent qui conduit la porte.

| Demande | Design visé | Contenu | Lot qui en a besoin |
|---------|-------------|---------|---------------------|
| **R-U1** | `012` graphe de rendu (§3.9) | une étendue de ressource `Extent::Scaled { cell }` : la cellule (un mot atomique, comme `OutputExtent`) porte la fraction de l'image ; capacité = capacité de sortie × fraction maximale ; `PlanImageTask` en tire l'étendue réelle ; zone de rendu, ciseau et lancements suivent | L4 |
| **R-U2** | `014` rendu de la scène (§3.9, §3.20, API) | deux étendues dans une vue : **rendu** (avant `Resolve`) et **sortie** (à partir de `Resolve`) ; deux couleurs, `scene_colour` (rendu, écrite par la lumière, l'atmosphère, la transparence) et `view_colour` (sortie, écrite par `Resolve`, lue par `Helpers` et `Export`) ; sans le module `upscale`, les deux étendues et les deux couleurs n'en font qu'une. **Accordée par le mainteneur (DEC-349)** : le lot `rendu-deux-tailles` de `014` écrit le code et la précision au texte de `014` (§3.9, §3.20, API), sur sa branche, sans retirer aucune promesse (DEC-264) | `rendu-deux-tailles`, puis L1 |
| **R-U3** | `014` (§3.15) | écrire dans son texte les conventions logiques du §3.5 : unités, sens, gigue retirée, delta de profondeur, disposition des bits du masque ; le format physique reste à `014` | L2 |
| **R-U4** | `014` (§3.14, `shaders/surface.slang`) | multiplier les dérivées exactes par `view.mip_bias_scale` | L1 |
| **R-U5** (accordée par `015`) | `015` éclairage et matières | un fait du processeur `animated_materials_present` ; le bit 5 « mouvement inconnu » écrit par `material_classify`, seul écrivain de l'octet de masques (il écrit les bits 0 à 4, `015-…/018-…` §3.8). **Repli tant que `015` ne l'a pas accordée** : le bit 5 vaut zéro (aucun pixel « mouvement inconnu »), le gel ne se pose pas quand le module de lumière est pris ; les deux sont dits par `upscale.status` | L3 (fait), L2 (lecture des bits) |
| **R-U6** | `024` ombres, ciel et image | l'état d'exposition de 16 octets dans l'image (§3.5) ; un fait `exposure_settle_images` ; la couche transparente au format du §3.5 ; la profondeur de champ après l'agrandissement (DEC-331) et son ordre de banc « avant » sur l'ancre `before_upscale` pour B7 | L2, L3 |
| **R-U7** | `015`, `024`, P10 (historiques à la définition de rendu) | lire `upscale.fraction_changed` et `upscale.history_cut` ; ne pas redémarrer un historique sur un changement de fraction (leçon D-37 de Trillion3D) | — (à leurs designs) |
| **G-U1** | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (table des capacités) | trois lignes : `wave_ops` (opérations de sous-groupe, taille lue), `float16` (arithmétique 16 bits), `int8_dot` (produit scalaire entier 8 bits empaqueté) ; une colonne par API, comme les autres | L2 (`wave_ops`, `float16`), L13 (`int8_dot`) |
| **G-U2** | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | une passe de calcul qui **prête son encodeur natif** à une crate-frontière pour un SDK, avec les états d'entrée et de sortie déclarés | L7 |
| **F-U1** | `tools/frontieres-autorisees.txt` (agent qui conduit, DEC-086) | étendre la ligne de `t3dd_metal_bridge` à MetalFX (`objc2-metal-fx`) ; ajouter `t3dd_dlss_bridge`, `t3dd_fsr_bridge`, `t3dd_xess_bridge`, dossier fait (§10) | L7 à L10 |
| **N-U1** | `niveaux-de-rendu` | lire `fraction_pinned_low_ms` ; prendre les valeurs par niveau du §9 comme point de départ | — |
| **P-U1** | `presentation` | publier la période visée (budget) et le temps de carte avec son numéro d'image et son retard, ce que §3.12 de `presentation` promet déjà ; aucune forme neuve | L4 |
| **réponse à R-OCI-12** | `024` | oui : ce design lit la vitesse de la couche transparente (RG16F, facultative, conventions du §3.5) ; elle sert en mode `merged` et pour les fabricants (§3.24) ; aucune passe neuve | L2 |

### 13.3 bis Réponses aux demandes des autres designs

| Demande | De | Réponse |
|---------|----|---------|
| ranger les trois chemins de produit de matrices dans un module de shaders commun, appelable par l'inférence par lots de l'animation (`019-animation/020-…`, §13.3) | `019` | **accordée.** Les noyaux de produit de matrices et de convolution (chemins `matrix`, `int8_dot`, `plain`, §3.33) sont écrits **une fois** dans un module Slang du moteur, `t3dd_matmul.slang`, rangé avec `t3dd_binding.slang` dans `crates/t3dd_shader_build/shaders/` (le chemin d'import de chaque compilation, `013-…/002-architecture.md`, « convention de liaison »). Interface : entrées et sorties par indices de liaison, formes (lignes, colonnes, lots) en constantes de spécialisation, poids entiers 8 bits et échelles par canal, choix du chemin par la capacité lue ; aucun type propre à l'agrandisseur. Le fichier est **possédé par le lot L13** ; `019` l'importe sans le copier. Le choix du chemin et la calibration (§3.36 ter) restent à chaque appelant |
| la gigue du mode de référence tirée d'une clé d'échantillon pure (`SampleKey`) et de la graine du travail, sans compteur propre (`367-…/012-…` §13.3 (a)) | `367` (adressée à `014`, qui appelle notre suite, §3.28, U4.4) | **accordée pour ce qui nous touche** : `JitterPlan` offre une fonction **pure** `offset_for_key(sequence, key, seed)` (§3.11, §4), sans état ni compteur ; le mode de référence de `014` l'appelle en film ; l'indice par vue du jeu reste inchangé |
| l'accumulateur exposé en somme et poids, repris depuis une somme et un poids lus (`367-…/012-…` §13.3 (b)) | `367` (adressée à `014`) | **sans objet pour ce design** : l'accumulation du film est le mode de référence de `014` (flottants 32 bits), pas notre accumulateur. Le nôtre garde une couleur normalisée et un poids sur 8 bits, plafonné à `w_cap` : il ne peut pas rendre une somme exacte ni être repris par affinage. Aucune promesse de ce design ne change |

### 13.4 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| l'étage 1 n'atteint pas « ≤ ½ du temps de TSR » | la cible de C-10 de l'agrandisseur est manquée (le plancher peut tenir) | B2 tôt (lot L2) ; profils des deux passes ; variante sous-groupe ; si manqué, publié avec la cause |
| la couche transparente sans accumulation crénèle | bords des vitres et de la fumée qui scintillent | DEC-360 : `merged` aux niveaux 0 et 1, `separate` aux niveaux 2 à 4 ; B4 publie les deux modes, un changement revient au mainteneur |
| l'étage 2 sans état caché perd contre un réseau à état | qualité moindre que la recherche publiée | B13 ; DEC-327 demande une autre solution, celle-ci est mesurée ; d'autres pistes (entrées multi-échelles calculées par l'arithmétique) restent ouvertes |
| `reads_weight` jugé trop proche d'une carte de caractéristiques par le conseil | variante à retirer | les deux variantes sont écrites et mesurées (DEC-336) ; la variante « faux » est gardée si le conseil le demande (DEC-332) |
| un SDK de fabricant fermé plante | le processus qui l'a chargé tombe | jamais dans l'éditeur (DEC-340) ; dans un jeu livré, aucune isolation : un processus à part coûterait un partage de textures et une synchronisation par image, et au moins une image de latence ; le fabricant reste une option éteinte par défaut |
| le gel se pose alors qu'un changement n'est connu que de la carte (une matière animée non déclarée) | image figée fausse | faits de `015` (R-U5) ; essai `frozen_view_wakes_on_each_fact` ; le réglage `upscale.freeze.enabled` coupe le gel par projet |
| les conventions d'un SDK lues de travers | fantômes sous un fabricant | §3.50 bis : lecture obligatoire ; essai `adapter_conventions_match_the_sdk` avec mutant |
| R-U1 tarde | pas de résolution dynamique | `pixel_budget` est déjà un gain (§3.37) ; la boucle est écrite et testée sans la carte (fonction pure) |
| la capture de données dépasse le disque | DEC-131 | `upscale.dataset.path` hors du dépôt ; `upscale.dataset.delete` ; volume mesuré par B12 |
| brevets d'Arm US 12,711,576 et US 12,749,148 | risque juridique | revendication 1 de chacun lue le 2026-12-18 ; voie hors de chacune écrite au §3.36 (collecte par noyau sans placement ni vecteur gardé ; aucune composante de lumière débruitée avec sa gigue) ; DEC-332 : aucune attente du conseil |
| brevet de Sony US 12,749,147 | risque juridique | hors de ce design : aucune génération d'images ici (§3.51) ; règle du §3.36 |

### 13.5 Questions pour le mainteneur

**Tranchées.** Q-U1 (résolution dynamique par défaut en jeu, fixe pour les films), Q-U2 (cible publiée :
au plus la moitié du temps de TSR à fraction égale) et Q-U3 (deux variantes de lecture du poids,
mesurées) : DEC-336. L'ancienne question du Mac M5 (Q12 de l'étude) : DEC-332, « non » ; MetalFX
redessiné et les tenseurs de Metal 4 restent conçus sans être mesurés.

L'ancienne question Q-U4 (SDK de fabricant dans l'éditeur) est tranchée par DEC-340 : jamais dans
l'éditeur. **Aucune question ne reste ouverte.**

### 13.6 Ce qui n'a pas pu être vérifié

- Les conventions de XeSS, et le signe de la gigue de MetalFX : à lire au lot de chaque adaptateur
  (§3.50 bis). Celles de DLSS (guide 310.6.0) et de FSR (manuel 4.1.2) sont lues le 2026-12-18 et
  écrites au §3.50 ; une autre version du SDK se relit à son lot.
- La mémoire de MetalFX et de XeSS : source de mesure à lire au lot (§3.45).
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
| Q1 ordre de construction | tranchée (DEC-163) : étage 1 d'abord, réseau après B1 à B3 (lots L2 puis L13) |
| Q2 brevets | tranchée (DEC-163) : règles de conception, conseil avant la sortie |
| Q3 produits des fabricants | tranchée (DEC-163) : modules éteints, DLSS d'abord ; lots dans l'ordre de ce qui se mesure (§3.44) |
| Q4 matériel d'entraînement | tranchée (DEC-165) : GPU loué |
| Q5, Q6 tonalité, effets de caméra | `024` |
| Q7 génération d'images | tranchée (DEC-163) |
| Q8 réseau sans mémoire cachée | tranchée (DEC-327) : §3.30 |
| Q9 module génératif | tranchée (DEC-327) : aucun en P3 |
| Q10 extrapolation au banc | tranchée (DEC-327) : B16 seulement |
| Q11 code fuité | tranchée (DEC-327) : lu, jamais copié |
| Q12 Mac M5 | tranchée (DEC-332) : non ; ces chemins restent conçus sans être mesurés |

## 14. Découpage en lots

Abréviation : `U/` = `crates/t3dd_upscale/`. Les lots portent le nom court de la spec,
`image-temporelle`, puis un numéro sans trou et un nom en français ; dans le texte, « L7 » veut dire
`image-temporelle-L7-metalfx`, et ainsi de suite. Chaque lot vit dans son arbre git, sur sa branche
(DEC-062). **Chaque fichier a un seul propriétaire.** La seule exception, écrite ligne par ligne
ci-dessous, est une **ligne de déclaration** (`mod …;`, l'enregistrement d'un agrandisseur, d'une
commande ou d'un groupe de réglages, une ligne de `tools/crates.tsv` ou de `members`) dans un fichier
d'un autre lot, nommée et accordée au seul lot qui l'ajoute, comme le font les lots de `014`. Les
réglages et les commandes de chaque lot vivent dans **ses propres fichiers** (`U/src/settings/<lot>.rs`,
`U/src/commands/<lot>.rs`) ; `U/src/settings/mod.rs` et `U/src/commands/mod.rs` (lot L1) ne reçoivent
d'eux qu'une ligne de déclaration.

| Lot | Contenu | Fichiers possédés | Lignes de déclaration ajoutées ailleurs | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------------------------------|-----------|----------------|
| `rendu-deux-tailles` (lot de `014`, accordé par DEC-349) | les deux tailles d'une vue (rendu avant `Resolve`, sortie après) et les deux couleurs `scene_colour` et `view_colour` (R-U2) ; la précision au texte de `014` (§3.9, §3.20, API), sur la branche du lot, sans retirer de promesse (DEC-264) | les fichiers de `014` qui portent les ressources et les étendues d'une vue (`crates/t3dd_renderer/src/view/resources.rs` et ce que le découpage de `014` y rattache) ; le texte de `014` | — | `014` `rendu-L1` | essais de `014` verts ; une vue sans `upscale` garde une seule taille et une seule couleur |
| `image-temporelle-L1-contrat` | module `upscale`, trait `Upscaler`, registre et règle de choix (§3.6, méthode `off` comprise), `ViewUpscaleFacts`, gigue (§3.11), biais (§3.12), fraction fixe et `pixel_budget` (§3.37), crochet de `Resolve`, agrandisseur `simple` (deux filtres), méthode `edge_antialias` (`cmaa2`, `smaa`, §3.28 ter), trait `FractionPolicy` et son enregistrement (§4), réglages et commandes de base, `FrameGenInputs` | `U/Cargo.toml`, `U/src/lib.rs`, `U/src/contract.rs`, `U/src/registry.rs`, `U/src/facts.rs`, `U/src/jitter.rs`, `U/src/mip_bias.rs`, `U/src/fraction.rs`, `U/src/fraction_policy.rs`, `U/src/hook.rs`, `U/src/simple.rs`, `U/src/edge_antialias.rs`, `U/shaders/edge_antialias_cmaa2.slang`, `U/shaders/edge_antialias_smaa.slang`, `U/tables/smaa/**`, `U/tests/edge_antialias.rs`, `U/src/settings/mod.rs`, `U/src/settings/base.rs`, `U/src/commands/mod.rs`, `U/src/commands/status.rs`, `U/src/test_support.rs`, `U/shaders/simple.slang`, `U/tests/contract.rs`, `U/licenses/**` | dans `crates/t3dd_renderer`, rien d'autre que ces lignes accordées : `mod upscale_link;` dans `crates/t3dd_renderer/src/view/mod.rs`, l'appel de `upscale_link::apply` dans le nœud du point de service de la vue (une ligne), la multiplication des dérivées par `view.mip_bias_scale` dans `crates/t3dd_renderer/shaders/surface.slang` (R-U4, une ligne) ; le fichier neuf `crates/t3dd_renderer/src/view/upscale_link.rs` (lecture de `view_facts`, gigue copiée dans le bloc de caméra, fait `jitter_frozen`) est **possédé par L1** ; la ligne de `t3dd_upscale` dans `tools/crates.tsv` | `014` `rendu-L2` ; `rendu-deux-tailles` (lot de `014`, ci-dessous) ; R-U4 | essais du lot (§12) verts ; `scale-render` vert ; manifeste repointé vers ce design |
| `image-temporelle-L2-accumulateur` | étage 1 : `upscale_prepare`, `upscale_accumulate` (avec la coupure par la carte, l'axe `decider` qui lit `upscale.decisions` au format du §3.31, l'axe `debug` et ses modes), historiques, transparence (deux modes), objets fins, niveaux, ancre `before_upscale`, commande `upscale.debug.view` | `U/src/accumulate/**`, `U/src/debug.rs`, `U/src/settings/accumulate.rs`, `U/src/commands/debug.rs`, `U/shaders/prepare.slang`, `U/shaders/accumulate.slang`, `U/shaders/debug.slang`, `U/shaders/common.slang`, `U/tests/accumulate.rs`, `U/tests/data/**`, `bench/upscale-qualite/**`, `bench/upscale-cout/**`, `bench/upscale-rejet/**`, `bench/upscale-memoire/**` | `mod accumulate; mod debug;` dans `U/src/lib.rs` ; l'enregistrement de `accumulate` dans `U/src/registry.rs` ; une ligne dans `U/src/settings/mod.rs` et `U/src/commands/mod.rs` (fichiers `settings/accumulate.rs`, `commands/debug.rs`, possédés) | L1, L14 ; R-U3 ; G-U1 (sinon chemin 32 bits) ; mires de `014` | B1, B2, B4, B17 publiés ; trois mires vertes |
| `image-temporelle-L3-coupures-et-gel` | causes de coupure (§3.15) côté processeur, relecture du compteur de rejet, gel et réveil (§3.19), événements | `U/src/cuts.rs`, `U/src/freeze.rs`, `U/src/events.rs`, `U/src/settings/cuts.rs`, `U/src/commands/history.rs`, `U/tests/cuts.rs`, `U/tests/freeze.rs`, `bench/upscale-immobile/**`, `examples/p3-agrandissement/**` (l'exemple du §12) | `mod cuts; mod freeze; mod events;` dans `U/src/lib.rs` ; une ligne dans `U/src/settings/mod.rs` et `U/src/commands/mod.rs` ; la ligne de l'exemple dans `members` du `Cargo.toml` du workspace | L2 ; R-U5, R-U6 (sans eux le gel est plus prudent, dit) | B5 publié ; `still_view_submits_none_of_its_passes` vert avec `Resolve` |
| `image-temporelle-L4-resolution-dynamique` | `FractionController` (la politique par défaut du trait `FractionPolicy`), mesures, garde-fou, borne de variation, commandes de la boucle | `U/src/dynamic/**`, `U/src/settings/dynamic.rs`, `U/src/commands/dynamic.rs`, `U/tests/dynamic.rs`, `bench/upscale-resolution-dynamique/**` | `mod dynamic;` dans `U/src/lib.rs` ; l'enregistrement de la politique dans `U/src/fraction_policy.rs` ; une ligne dans `U/src/settings/mod.rs` et `U/src/commands/mod.rs` | L1, L14 ; R-U1 ; P-U1 | B11 publié |
| `image-temporelle-L5-editeur` | les lignes de la section « Résolution » (reliées aux six modes et aux champs existants, §9 « Dans l'éditeur »), l'entrée de diagnostic, les lignes de l'étage 2 (bloquées et dites tant que L13 n'est pas fusionné) | `crates/t3dd_editor/src/quality_upscale.rs`, `crates/t3dd_editor/tests/quality_upscale.rs` | l'appel de la section dans `crates/t3dd_editor/src/panels.rs` ; les libellés neufs dans le fichier des libellés de l'éditeur | L1, L3 | parité du panneau ; aucune action sans commande |
| `image-temporelle-L6-socle-des-fabricants` | ce qui est commun aux adaptateurs : passe qui prête son encodeur (côté `upscale`, G-U2), mesure de mémoire globale, budget et descente, `upscale.vendor.flush`, `upscale.vendor.licence_accepted`, double de fabricant au niveau du trait Rust pour les essais (§12) | `U/src/vendor.rs`, `U/src/vendor_pass.rs`, `U/src/vendor_double.rs`, `U/src/settings/vendor.rs`, `U/src/commands/vendor.rs`, `U/tests/vendor.rs` | `mod vendor; mod vendor_pass; mod vendor_double;` dans `U/src/lib.rs` ; une ligne dans `U/src/settings/mod.rs` et `U/src/commands/mod.rs` | L2 ; G-U2 | essais du §3.51 ter sur le double |
| `image-temporelle-L7-metalfx` | module `upscale_metalfx`, frontière MetalFX | `crates/t3dd_upscale_metalfx/**`, `crates/t3dd_metal_bridge/src/metalfx.rs` | `mod metalfx;` dans `crates/t3dd_metal_bridge/src/lib.rs` et sa dépendance dans son `Cargo.toml` ; la ligne de `t3dd_upscale_metalfx` dans `tools/crates.tsv` ; F-U1 | L6 ; F-U1 | B1, B2, B17 avec MetalFX ; essais de frontière verts |
| `image-temporelle-L8-dlss` | module `upscale_dlss`, frontière | `crates/t3dd_upscale_dlss/**`, `crates/t3dd_dlss_bridge/**` | les lignes de `t3dd_upscale_dlss` et `t3dd_dlss_bridge` dans `tools/crates.tsv` ; F-U1 | L6 ; F-U1 ; licence du SDK lue | essais sur le double ; conçu sans être mesuré |
| `image-temporelle-L9-fsr` | module `upscale_fsr`, frontière | `crates/t3dd_upscale_fsr/**`, `crates/t3dd_fsr_bridge/**` | les lignes de `t3dd_upscale_fsr` et `t3dd_fsr_bridge` dans `tools/crates.tsv` ; F-U1 | L6 ; F-U1 ; licence du SDK lue | idem |
| `image-temporelle-L10-xess` | module `upscale_xess`, frontière | `crates/t3dd_upscale_xess/**`, `crates/t3dd_xess_bridge/**` | les lignes de `t3dd_upscale_xess` et `t3dd_xess_bridge` dans `tools/crates.tsv` ; F-U1 | L6 ; F-U1 ; licence du SDK lue | idem |
| `image-temporelle-L11-capture-de-donnees` | `upscale.capture.inputs`, `upscale.dataset.*` | `U/src/capture.rs`, `U/src/settings/capture.rs`, `U/src/commands/capture.rs`, `U/tests/capture.rs` | `mod capture;` dans `U/src/lib.rs` ; une ligne dans `U/src/settings/mod.rs` et `U/src/commands/mod.rs` | L2 ; `render.reference.render` de `014` | essais du lot verts |
| `image-temporelle-L12-outil-d-entrainement` | `t3dd_upscale_train` (outil), protocole, export des poids | `crates/t3dd_upscale_train/**`, `bench/upscale-entrainement/**` | la dépendance choisie et la ligne de l'outil dans `members` du `Cargo.toml` du workspace ; la ligne de `t3dd_upscale_train` dans `tools/crates.tsv` | L11 ; licence de la chaîne contrôlée ; le protocole s'écrit dans le texte du §3.35 de ce design, sur la branche du lot | B12 publié ; un jeu de poids S entraîné |
| `image-temporelle-L13-reseau` | module `upscale_learned` : décideur (deux variantes de lecture du poids, DEC-336), trois chemins, poids, calibration | `crates/t3dd_upscale_learned/**`, `crates/t3dd_shader_build/shaders/t3dd_matmul.slang` (module commun, importé aussi par `019`), `bench/upscale-multiplication/**`, `bench/upscale-sans-etat/**` | la ligne de `t3dd_upscale_learned` dans `tools/crates.tsv` | L2, L12 ; G-U1 (`int8_dot`) | B1, B2, B3, B13, B15 publiés ; variante gardée et défaut décidés par la règle du §3.36 quater |
| `image-temporelle-L14-mire-de-traine` | la mire `ghost-resolve`, dans une crate de famille neuve, `t3dd_test_scenes_upscale` (famille « agrandissement » ; règle de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` `004-…` : une crate par famille, qui ne dépend que des crates qu'elle juge, ici `t3dd_upscale` et `t3dd_test_scenes`) ; écrite sur le contrat de L1 (l'agrandisseur `simple` la joue d'abord), avant L2 | `crates/t3dd_test_scenes_upscale/**` (manifeste, `src/lib.rs`, `src/ghost_resolve.rs`, `tests/ghost_resolve.rs`, `thresholds/ghost-resolve/**`) | la ligne de `t3dd_test_scenes_upscale` dans `tools/crates.tsv` (couche 5, outil, module marqué `development`, ce design) ; sa ligne dans `members` du `Cargo.toml` du workspace | `mires-L3` ; L1 | mire jouable sur `simple`, mutant rouge ; L2 et L4 la font passer verte |
| `image-temporelle-L15-banc-de-comparaison` | comparaison avec l'app de référence | `bench/cmp-agrandissement/**` | — | L2, L3 ; scènes `cmp-*` de `014` | fiche, résultats publiés ; côté de l'app de référence lancé par le mainteneur |

**Ordre.** `rendu-deux-tailles` (lot de `014`, inscrit par l'agent qui conduit dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant L1) → L1 → L14 → L2 → (L3, L4, L6, L11 en parallèle) → (L5, L7, L12, L15) → L13. L8 à L10 suivent
L6, sans priorité sur le chemin de la machine de mesure (conçus sans être mesurés). Un lot neuf
s'inscrit dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` avant son départ (l'agent qui conduit).

### 14.1 Le détail de chaque lot

Chaque lot reçoit dans sa consigne ce design, la spec `001-etude-reference.md` et les études `002` à
`006` (DEC-260). Son rapport dit, section par section, ce qui est suivi ou non. Il cherche l'état de
l'art de l'algorithme qu'il écrit avant de l'écrire (DEC-313) et le cite dans son rapport.

**`image-temporelle-L1-contrat` contrat et socle.**

1. Vérifier que `rendu-deux-tailles` (lot de `014`, R-U2, DEC-349) est fusionné ; écrire
   `crates/t3dd_renderer/src/view/upscale_link.rs` et ses trois lignes accordées. Repointer `crates/t3dd_upscale/Cargo.toml` (`design`) vers ce fichier ; déclarer le module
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

**`image-temporelle-L2-accumulateur` accumulateur.**

1. Lire Karis 2014 et Yang 2020 (§3.21) ; vérifier sur internet qu'aucune méthode publiée plus récente
   ne bat la boîte min/max avec écrêtage pour un accumulateur à règles (DEC-313), et le citer.
2. Écrire `upscale_prepare` (§3.22) et `upscale_accumulate` (§3.23), les historiques (§3.14), la
   transparence (§3.24), les objets fins (§3.25), les axes de recette (§3.26).
3. Écrire les quatre essais d'enregistrement (§3.13) **avant** les passes : ils jugent aussi `014`.
4. Poser l'ancre `before_upscale` (B7, DEC-331) ; écrire l'axe `debug` et ses modes (`U/src/debug.rs`,
   `U/shaders/debug.slang`, `upscale.debug.view`), absents d'une sortie « production ».
5. Bancs B1, B2, B4, B17 ; fixer les défauts marqués « à mesurer » qu'ils tranchent, dans le texte de ce
   design (§9), sur la branche du lot.
6. Faire passer `motion-reprojection`, `fine-detail-flicker`, `ghost-resolve`.

Fin : les défauts des réglages de l'étage 1 sont mesurés ; la comparaison avec TSR est prête pour
`image-temporelle-L15-banc-de-comparaison`.

**`image-temporelle-L3-coupures-et-gel` coupures et gel.**

1. Écrire les causes de coupure (§3.15) et le compteur de rejet lu par la carte (U4.9).
2. Écrire le gel et le réveil (§3.19) à partir des faits de `014`, `015` et `024` ; sans R-U5 ou R-U6,
   le gel attend un réveil prudent (il ne se pose pas quand le module de lumière est pris), dit dans
   `upscale.status`.
3. Écrire les événements (§9) et `upscale.history.cut`, `upscale.freeze.wake`.
4. Banc B5 ; étendre `still_view_submits_none_of_its_passes` à `Resolve`.

Fin : une vue immobile ne soumet aucune passe après `after_images` ; un saut non dit se coupe au plus
une image après ; chaque coupure a sa cause et son événement.

**`image-temporelle-L4-resolution-dynamique` résolution dynamique.**

1. Vérifier que R-U1 est fusionné dans `012` ; sinon, écrire la boucle et ses essais purs, et laisser
   `dynamic` bloqué et dit.
2. Écrire `FractionController` (§3.38), sa lecture des mesures (§3.39), le garde-fou (§3.40), le partage
   entre vues (§3.42 bis).
3. Banc B11 contre la résolution dynamique de l'app de référence.

Fin : B11 publié ; les seuils proposés tenus ou dits manqués avec leur cause.

**`image-temporelle-L5-editeur`.**

1. Brancher les six modes et les champs « Échelle » et « Adaptative » **existants** de la section
   « Résolution » sur les réglages, selon la table du §3.2 bis ; ne créer aucun mode ni champ neuf.
2. Ajouter les lignes qui manquent (méthode, bornes, historique, gel, mémoire des fabricants, étage 2)
   et l'entrée de la section de diagnostic existante, avec les composants communs de l'éditeur
   (DEC-265) : aucun champ dessiné à la main. Les modes de diagnostic eux-mêmes sont au lot L2.
3. Chaque ligne appelle une commande ou un réglage ; l'essai de parité le vérifie.

Fin : tout ce que le panneau montre se lit par commande ; rien de plus.

**`image-temporelle-L6-socle-des-fabricants`.**

1. Écrire le trait `VendorSdk` (§4), la passe qui prête son encodeur (§3.44 bis, avec G-U2), la mesure
   de mémoire à quatre sources dont `global`, la règle du budget (§3.45), `upscale.vendor.flush` (avec
   l'indice de libération, et l'arrêt), `upscale.vendor.licence_accepted`, et le refus de charger un SDK dans
   le processus de l'éditeur (D11, DEC-340 : jamais, aucun réglage ne l'ouvre).
2. Écrire le double `VendorDouble` en Rust sûr (§12) et les essais du §3.51 ter sur lui.

Fin : un adaptateur neuf n'a plus qu'à réaliser `VendorSdk` dans sa frontière et à convertir ses
conventions.

**`image-temporelle-L7-metalfx` MetalFX.**

1. Lire la documentation d'Apple (§3.50 bis) ; lever les « à vérifier » de la colonne MetalFX.
2. Écrire la frontière dans `t3dd_metal_bridge` (F-U1 fait) et l'adaptateur (§3.44, §3.46).
3. Mesure de la mémoire, `flush`, budget (§3.45).
4. B1, B2, B17 avec MetalFX ; mires sous MetalFX.

Fin : MetalFX est choisissable par `upscale.method = metalfx` ; sa table de mesure est publiée ; il
n'entre dans `auto` que s'il gagne (§3.44 ter).

**`image-temporelle-L8-dlss`, `image-temporelle-L9-fsr`, `image-temporelle-L10-xess` DLSS, FSR, XeSS.**

1. Lire le document du SDK (§3.50 bis) ; lire et citer sa licence.
2. Écrire la frontière (le trait `VendorSdk` réalisé sur le SDK) et l'adaptateur, qui ne parle qu'au
   trait ; aucun fichier de `t3dd_upscale` n'est touché (le double est au lot L6).
3. Essais sur le double (`VendorDouble`) ; essai de chargement sauté et dit sans la bibliothèque.

Fin : conçu sans être mesuré, dit dans le rapport ; la première machine qui porte le SDK lance les
mêmes essais sans changement de code.

**`image-temporelle-L11-capture-de-donnees` capture de données.**

1. Écrire `upscale.capture.inputs` et `upscale.dataset.capture` (§3.35, §3.35 bis) sur le mode de
   référence de `014`.
2. Fiches de licence des scènes ; effacement (`upscale.dataset.delete`, essai à blanc).

Fin : une séquence capturée, relue par l'outil de L12 ; rien n'est écrit dans l'image.

**`image-temporelle-L12-outil-d-entrainement` outil d'entraînement.**

1. Contrôler la chaîne de licences de `burn` et de `candle` avec leurs options (`tools/check.sh deny`)
   avant tout code ; un refus remonte au mainteneur.
2. Banc B12 ; choisir la bibliothèque (DEC-102) ; écrire le protocole dans le texte du §3.35.
3. Entraîner un réseau S sur un GPU loué (DEC-165) ; exporter les poids au format du §3.34.

Fin : un jeu de poids S, sa provenance, ses mesures de validation.

**`image-temporelle-L13-reseau` étage 2.**

1. Vérifier sur internet l'état de l'art des réseaux à noyau pour l'agrandissement depuis le
   2026-12-18 (DEC-313) ; écrire ce qui change dans le texte de ce design.
2. Écrire `upscale_decide`, les trois chemins (§3.33), la lecture des poids (§3.34), la calibration
   (§3.36 ter).
3. Essais du §3.36 quinquies ; B1, B2, B3, B13, B15.
4. Appliquer la règle du §3.36 quater ; proposer le nouveau défaut de `auto` au mainteneur.

Fin : la table de décision publiée ; l'enveloppe convexe sans violation.

**`image-temporelle-L14-mire-de-traine`.** La crate de famille `t3dd_test_scenes_upscale` et la mire
`ghost-resolve` selon `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` : scène, régimes (cadences 12, 30 et 120 ; résolution qui varie),
mesure de la traînée par le module `measure`, images déclarées (§3.20 ter), mutant rouge. Elle part
après L1 et se joue d'abord sur `simple` ; L2 et L4 la rendent verte. Sa ligne de `tools/crates.tsv`
(couche 5, outil, ce design) est du lot.

**`image-temporelle-L15-banc-de-comparaison`.** La fiche, les deux scènes reconstruites, la commande du côté du moteur ;
le mainteneur lance le côté de l'app de référence ; le rapport dit le plancher et la cible de C-10, et
C-11 « non mesuré » avec les captures (DEC-074).

### 14.2 Ce que chaque lot rend au conducteur

| Lot | Rend |
|-----|------|
| tous | rapport (`docs/regles/gabarits/rapport.md`) ; `tools/check.sh` vert ; relecture complète lancée par le conducteur (DEC-078), puis conformité ; arbre, `target/` et branche locale effacés après fusion (DEC-131) |
| L1 | le repointage du manifeste ; la carte des crates à jour |
| L2, L4, L13 | les défauts mesurés écrits dans le texte de ce design (§9), sur la branche du lot |
| L7 à L10 | la levée des « à vérifier » de §3.50, écrite dans ce design |
| L12 | le protocole d'entraînement écrit au §3.35 |
| tous ceux qui touchent une passe | les mires vertes et leurs mutants rouges |

**Ce qu'aucun lot ne fait.** Aucun lot n'écrit de génération d'images, de profondeur de champ, de flou
de mouvement, de bloom, d'exposition, de tonalité, de netteté de sortie ni de grain : ce sont les
sujets de `024`, de `presentation` et de T-RND-11 (§3.3). Aucun lot ne touche `docs/specs/A-FAIRE-DANS-L-ORDRE.md`
ni `tools/frontieres-autorisees.txt` : l'agent qui conduit les tient.
Un lot qui découvre un besoin hors de ce découpage le dit au conducteur ; il ne l'écrit pas.
