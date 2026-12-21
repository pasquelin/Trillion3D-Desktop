# Image temporelle — 3.44 à 3.51 Les agrandisseurs des fabricants, et les entrées de la génération d'images (partie 6/10)
Index : [Sommaire et validation](007-image-temporelle-sommaire-et-validation.md)

### 3.44 Le modèle : un adaptateur par fabricant, derrière le contrat (T-RND-44, Q-10)

**Principe** (DEC-146, DEC-163) : notre agrandisseur existe partout ; ceux des fabricants sont des
**options**, en modules éteints par défaut, choisies quand elles gagnent à la mesure (DEC-130). Ordre
d'écriture : DLSS d'abord (DEC-163), puis FSR, MetalFX, XeSS ; **MetalFX est le seul mesurable sur la
machine de mesure** (brief de P3 : « l'upscaler maison et MetalFX sont mesurés ; DLSS et XeSS sont
conçus sans être mesurés »). L'ordre des **lots** suit donc ce qui se mesure : MetalFX (L7) avant DLSS
(L8), FSR (L9), XeSS (L10) ; l'ordre de DEC-163 vaut pour la priorité parmi les adaptateurs non mesurés.

**Un adaptateur** est une crate de module qui réalise le trait `Upscaler` (§4) pour un SDK. Il fait
quatre choses, et rien d'autre :

1. **déclarer** son identité d'historique, ses bornes de fraction (lues sur l'appareil quand le SDK les
   donne), les entrées qu'il lit, sa capacité requise ;
2. **convertir** les entrées du contrat vers les conventions du SDK (§3.50) dans une passe de calcul à
   lui, si une conversion est nécessaire ;
3. **appeler** le SDK dans une passe du graphe (une passe de calcul « opaque » : le SDK enregistre ses
   commandes dans le tampon que la passe lui prête, par sa crate-frontière) ;
4. **rendre** la couleur de vue à l'étendue de sortie, ou un refus.

**Le renderer vérifie la sortie** : une sortie d'une autre étendue, un format autre que RGBA16F, ou un
appel qui échoue est un **refus**, compté, dit (`upscale.vendor_contract_broken`) ; la vue prend la
méthode suivante de sa liste de repli dès l'image suivante. Jamais un plantage (contre la spec
TSR-F10).

**Ce qu'un fabricant reçoit de plus que chez l'app de référence** (TSR-F1) : la réactivité (matière et
transmittance), le masque de transparence, l'animation de pixel, le mouvement inconnu.

**Pourquoi un fabricant reste une option, jamais le chemin unique** (étude partie 2 §4.2, « Honnêteté ») :
les agrandisseurs à réseau des fabricants sont plus nets que les analytiques, surtout sur la géométrie
fine ; mais ils sont fermés, liés à un matériel, et ils changent avec les pilotes et les systèmes, sans
que le jeu le choisisse. Un gros réseau se paie aussi en millisecondes : DLSS 4.5 serait 19 à 26 % plus
lent que DLSS 4 sur une RTX 3090 à 4K, au point que le mode Qualité devient plus lent que le rendu natif
(étude partie 2 §4.2, [S12], article de presse, non mesuré ici). Notre étage 2 vise la même idée à un
coût borné et mesuré, sur tous les matériels.

### 3.44 bis La passe d'un SDK dans le graphe

Un SDK de fabricant enregistre ses propres commandes. Le graphe de `012` doit rester maître des
barrières, de l'alias et de l'ordre (D8). La règle :

| Point | Règle |
|-------|-------|
| déclaration | une passe de calcul de l'adaptateur, `optional`, qui déclare en lecture toutes les entrées du contrat qu'elle donne au SDK et en écriture la couleur de vue ; aucune ressource du SDK n'est vue par le graphe |
| états | avant la passe, le graphe pose les entrées dans l'usage « lu par le calcul » et la sortie dans « écrit par le calcul » ; le SDK ne change aucun état sans le rendre ; l'adaptateur déclare dans sa ligne de politique les états que le SDK exige (lus dans sa documentation) |
| enregistrement | la passe prête au SDK le tampon de commandes natif de la passe, par la crate-frontière (forme demandée à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, G-U2, §13 : « une passe qui prête son encodeur natif ») |
| alias | les entrées et la sortie de la passe ne sont jamais aliasées pendant la passe (règle ordinaire du graphe) ; les ressources internes du SDK sont hors du graphe, donc jamais aliasées |
| calcul asynchrone | jamais : la passe n'est pas `async_candidate` (le SDK ne dit pas ce qu'il fait des files) |
| échec | le SDK rend une erreur : la passe écrit la couleur de vue par l'agrandisseur simple dans la même image (repli de passe, déclaré), compte l'échec, et la vue change de méthode à l'image suivante |
| perte de l'appareil | l'objet du SDK est détruit avec l'appareil, recréé hors de l'image |

L'essai `vendor_pass_leaves_the_graph_states_as_declared` relit, sur le backend de référence avec un
double de fabricant (`VendorDouble`, §12), les états de chaque ressource après la passe.

### 3.44 ter Choisir un fabricant à la mesure (DEC-130)

Un fabricant entre dans `auto` d'un palier de capacités seulement si, sur ce palier, il bat notre
agrandisseur aux mêmes seuils que ceux qui décident l'étage 2 (§3.36 quater) : plus beau (FLIP), plus
stable (part qui scintille), sans traînée de plus (`ghost-resolve`), et **pas plus lent** à même
fraction. Le rapport du lot de l'adaptateur publie la table ; le mainteneur valide. Sans machine pour
le mesurer (DLSS, FSR, XeSS sur la machine du moment), un fabricant **ne peut pas** entrer dans `auto` :
il reste au choix explicite du projet.

### 3.44 quater La licence d'un SDK, avant la diffusion

`upscale.vendor.licence_accepted` (une valeur par méthode, portée projet, défaut faux) dit que l'auteur
du jeu a lu et accepté la licence du SDK. Faux : la méthode est bloquée et dite
(`licence_not_accepted`) ; le build qui livre le jeu ne copie pas la bibliothèque du SDK. Vrai : le
build la copie dans le dossier du jeu, avec son avis. La commande `upscale.methods.list` donne, par
méthode, l'adresse de la licence et la version du SDK attendue. Rien n'est téléchargé par le moteur.

### 3.45 La mémoire des fabricants : mesurée, affichée, libérée, sous un budget (Q-8, DEC-331)

**Décision du mainteneur** (DEC-331, 2026-12-18, qui révise DEC-324 Q-8) : la mémoire d'un
agrandisseur de fabricant est **mesurée, affichée, libérée par commande**, sous un **budget** qui
**baisse la qualité ou éteint l'agrandisseur**. Le moteur **n'impose pas** la taille. Preuve citée par
DEC-331 : NVIDIA, *DLSS Programming Guide* 310.6, 2026-03, §3.14.

**Ce que dit le guide de DLSS** (*DLSS Programming Guide* 310.6, §3.14, cité par DEC-331 et relu
par la relecture de conformité du 2026-12-18) : la requête de mémoire du SDK rend **le total de
toutes les instances**, **cache compris**, pas la part d'une instance ; libérer une instance
(`ReleaseFeature`) **garde le cache**, sauf si l'indice `FreeMemOnReleaseFeature` est posé ; le cache
ne part qu'à l'arrêt du SDK (`Shutdown`). La mesure est donc **globale** par SDK, et la libération a
deux degrés.

**Mesurée.** Quatre sources ; chaque mesure porte sa source :

| Source (`measure_source`) | Quand | Ce qu'elle vaut |
|---------------------------|-------|-----------------|
| `global` : la requête du SDK, total de ses instances et de son cache (DLSS) | à chaque création, libération et au point de service suivant, hors de l'image | exacte pour le SDK entier ; **non attribuable** à une vue ; montrée une fois par SDK |
| `sdk_query` : une taille par instance, si le SDK en donne une | à la création, hors de l'image | exacte pour l'instance |
| `device_delta` : l'écart de mémoire de l'appareil autour de la création (Vulkan : budget de mémoire de l'appareil ; D3D12 : information de mémoire vidéo de l'adaptateur ; Metal : taille allouée de l'appareil) | à la création et à la libération, hors de l'image | une borne, à l'erreur des autres allocations près, dite |
| `graph` : les ressources que l'adaptateur crée lui-même dans le graphe (historiques en « ping-pong » quand le SDK le permet, comme NSS d'Arm : étude partie 4 §2.2) | toujours | exacte |

Chaque adaptateur déclare la source que son SDK permet (DLSS : `global` ; les autres : à lire au lot,
§3.50 bis ; à défaut, `device_delta`).

**Affichée.** `upscale.status` et `upscale.history.list` donnent, par SDK, la mesure globale et sa
source ; par vue, ce qui est attribuable (`sdk_query`, `device_delta`, `graph`). Le panneau « Qualité »
de l'éditeur les montre (§9).

**Libérée par commande.** `upscale.vendor.flush { method, shutdown? }`, hors de l'image, au point de
service :

1. **sans `shutdown`** : détruit chaque instance du SDK **avec l'indice de libération de la mémoire
   posé** quand le SDK en a un (DLSS : `FreeMemOnReleaseFeature`) ; le cache que l'indice ne couvre pas
   reste ; la mesure globale est relue et rendue ;
2. **avec `shutdown`** (permis seulement quand aucune vue n'emploie ce SDK) : arrête le SDK ; tout part,
   cache compris ; la prochaine demande le réinitialise hors de l'image.

La vue qui employait le fabricant prend la méthode suivante de sa liste jusqu'à ce qu'elle le
redemande ; l'objet est alors recréé hors de l'image (coupure `method_changed`). Événement
`upscale.vendor_flushed { method, bytes_before, bytes_after, source }`. Essai
`vendor_flush_gives_the_memory_back` : (1) après `flush` sans arrêt, l'indice de libération est posé et la mesure globale baisse au moins de la part de l'instance, à la tolérance de mesure près (un cache que l'indice ne couvre pas peut rester) ; (2) après `flush` avec `shutdown`, la mesure globale vaut zéro et l'écart de l'appareil revient à sa valeur d'avant l'initialisation du SDK, à la tolérance de mesure près.

**Sous un budget.** `upscale.vendor.memory_budget_mib` (défaut `0` : aucun budget ; par plateforme et
par niveau), comparé à la **mesure globale** du SDK. Chaque adaptateur déclare si la mémoire de son SDK
**dépend du mode de qualité** (`memory_follows_quality`), d'après la documentation du SDK ou une
mesure au lot. Quand la mesure dépasse le budget :

1. si la mémoire suit le mode : l'adaptateur descend d'un mode, recrée l'objet hors de l'image avec
   l'indice de libération posé, remesure ; une descente qui ne fait pas baisser la mesure arrête les
   descentes ;
2. sinon, ou au mode le plus bas, toujours au-dessus : la méthode est **éteinte** pour cette vue
   (`upscale.method_refused`, raison `vendor_over_budget`) ; la vue prend son repli ; une libération
   avec `shutdown` suit quand plus aucune vue n'emploie le SDK.

La pression mémoire de l'appareil (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, « pression mémoire ») déclenche la même règle quand le
module de mémoire la signale. **Aucune taille n'est imposée** au SDK : il alloue ce qu'il veut ; le
moteur mesure, montre et réagit.

**Un exemple de la règle.** AMD publie pour l'agrandisseur ML de FSR une mémoire de travail d'environ
**318 Mo à 4K** et **81 Mo à 1080p** (étude partie 2 §4.2, [S13]) ; cette mémoire **ne dépend pas du
mode** (relecture de conformité du 2026-12-18) : l'adaptateur FSR déclare
`memory_follows_quality = faux`. Avec un budget de 256 Mio à 4K, la mesure dépasse : aucune descente
n'est essayée ; la méthode s'éteint pour la vue, dit `vendor_over_budget`, et la vue prend `accumulate`
(environ 50 à 57 Mo pour le même écran, §3.27, calcul). Le chiffre d'AMD n'est pas une mesure de ce
moteur.

**Ce que la commande rend** (`upscale.history.list`, extrait) :

| Champ | Exemple |
|-------|---------|
| `sdk` | `fsr` |
| `bytes_measured` | 333 447 168 |
| `measure_source` | `global` · `sdk_query` · `device_delta` · `graph` |
| `memory_follows_quality` | faux |
| `budget_bytes` | 268 435 456 |
| `state` | `over_budget_turned_off` |
| `views` | `[main]` |

**Jamais dans l'éditeur (DEC-340).** Aucun SDK d'agrandisseur d'un fabricant n'est chargé dans le
processus de l'éditeur ; il ne tourne que dans le processus enfant lancé par « Jouer ». Les vues de
l'éditeur prennent la méthode suivante de leur liste de repli, refus dit (`editor_process`).

**Le gel.** Les adaptateurs n'admettent pas le gel en P3 : un SDK peut garder un état que le moteur ne
voit pas, et sauter ses appels pourrait le désynchroniser. Une vue sur un fabricant tourne donc à
chaque image demandée. Le redessin à la demande de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` reste vrai : une sortie qui ne demande
pas d'image ne coûte rien.

### 3.46 MetalFX (Apple)

| Point | Choix | Source |
|-------|-------|--------|
| ce qui est appelé | l'agrandisseur temporel de MetalFX ; l'agrandisseur spatial en méthode `metalfx_spatial` ; l'agrandisseur débruitant reste hors de P3 (T-RND-19, P10) | étude partie 2 §4.2 [S9, S15] ; DEC-146 (4) |
| liaison | `objc2-metal-fx` 0.3.2 (licence Zlib OR Apache-2.0 OR MIT, lue sur crates.io le 2026-12-18), même famille que `objc2-metal` déjà employé | crates.io |
| où vit le code non Rust | dans la crate-frontière **existante** `t3dd_metal_bridge` (sa ligne de `tools/frontieres-autorisees.txt` s'étend à MetalFX : demande à l'agent qui conduit, §10) | DEC-086 |
| entrées | couleur avec gigue, profondeur, mouvement, exposition ou pré-exposition, masque de réactivité, indicateur de remise à zéro, indicateur de profondeur inversée, taille d'entrée variable entre une échelle minimale et maximale lues sur l'appareil | spec §15 (en-têtes C++ de MetalFX, Apache-2.0) ; étude [S15] |
| historique | tenu par l'objet du système | spec §15 |
| bornes de fraction | lues sur l'appareil (échelle minimale et maximale) | spec §15 |
| version redessinée (moteur neuronal des M5 Pro et M5 Max) | prise si le système la donne ; conçue sans être mesurée (DEC-332 : pas de poste de mesure M5) ; non mesurable sur M2 Max (accélérateurs absents, inférence de l'étude) | étude partie 4 §2.5 [S29] |
| état | **mesuré ici** (B1, B2, mires) | brief de P3 |

### 3.47 DLSS (NVIDIA)

| Point | Choix | Source |
|-------|-------|--------|
| ce qui est appelé | l'agrandisseur de DLSS (super résolution) ; DLSS 5 (rendu neuronal génératif) **exclu en P3** (DEC-327) ; la génération d'images hors de ce design (§3.51) | étude partie 4 §2.4 ; DEC-327 |
| SDK | bibliothèque binaire fermée, chargée à l'exécution depuis le dossier du jeu ; licence du SDK lue et acceptée par le projet avant toute diffusion (DEC-061 ne s'applique pas à un binaire chargé, la règle du projet si) | étude partie 2 §4.2 (« Licences ») |
| liaison | crate-frontière neuve `t3dd_dlss_bridge` (chargement de la bibliothèque, appels C) ; crates existantes lues le 2026-12-18 (`dlss_wgpu` 7.0.0, `nvidia-dlss` 0.2.0, `orr_dlss` 0.0.2) : toutes liées à une autre couche graphique (wgpu, ou Vulkan seul) ; aucune ne sert notre couche `gpu` | crates.io, recherche du 2026-12-18 |
| API graphiques | D3D12 et Vulkan | étude [S16, S17] |
| mémoire | §3.45 : la requête du SDK rend le total de ses instances, cache compris (source `global`) ; `flush` pose `FreeMemOnReleaseFeature` ; le cache part à `Shutdown` (*DLSS Programming Guide* 310.6 §3.14, cité par DEC-331) | DEC-331 |
| état | **conçu sans être mesuré** (aucune carte NVIDIA sur la machine de mesure) | DEC-148 |

### 3.48 FSR (AMD)

| Point | Choix | Source |
|-------|-------|--------|
| ce qui est appelé | l'agrandisseur de FSR : modèle ML (FSR 4.1.x) sur les cartes qui le portent, repli analytique (FSR 3.1) ailleurs, choisi par le SDK | étude partie 2 §4.2 [S13] ; partie 4 §2.6 [S63] |
| SDK | bibliothèques précompilées signées pour le ML ; exemples sous MIT ; licence du SDK hors exemples **non vérifiée** (étude partie 4 §2.6, [S65]) : à lire au lot L9 avant tout code | étude |
| liaison | crate-frontière neuve `t3dd_fsr_bridge` ; crates lues le 2026-12-18 : `fidelityfx` 0.0.0-dev (vide), `wgpu-ffx` 0.1.0 (wgpu), `sp-fidelity` 0.3.8 (portage non officiel en WGSL) : aucune ne sert notre couche | crates.io |
| portage vers Metal | **non** : le brief de P3 le dit « à évaluer » ; le modèle ML est un binaire fermé, et le repli analytique ne gagnerait rien sur notre étage 1 sous Metal (même famille d'algorithme) ; MetalFX couvre Apple | inférence ; à rouvrir si B1 sur Windows montre FSR analytique au-dessus de notre étage 1 |
| code fuité de FSR 4 | lisible pour comprendre un principe, jamais copié (DEC-327) ; aucun lot n'en a besoin | DEC-327 |
| état | **conçu sans être mesuré** | DEC-148 |

### 3.49 XeSS (Intel)

| Point | Choix | Source |
|-------|-------|--------|
| ce qui est appelé | l'agrandisseur de XeSS 3 ; génération d'images et réduction de latence hors de ce design | étude partie 2 §4.2 [S46] |
| SDK | binaire seul, « Intel Simplified Software License » : ni modification, ni rétro-ingénierie, aucun brevet concédé | étude [S46] |
| liaison | crate-frontière neuve `t3dd_xess_bridge` ; aucune crate trouvée le 2026-12-18 | crates.io |
| matériel | cartes Intel Arc ; tout GPU au modèle de shader 6.4 (produit scalaire empaqueté) | étude [S46] |
| état | **conçu sans être mesuré** | DEC-148 |

### 3.50 Les conventions, adaptateur par adaptateur (Q-10)

Le contrat a **une** convention (§3.5). Chaque adaptateur la convertit vers la sienne, dans sa passe de
conversion. Sources lues le 2026-12-18 : AMD, *FSR Upscaling 4.1.2* (manuel du SDK 2.4.0,
https://gpuopen.com/manuals/fsr_sdk/techniques/super-resolution-ml/, sections « Input resources »,
« Depth buffer configurations », « Providing motion vectors », « Optional resources », « Exposure »,
« Camera jitter », « Memory requirements ») ; NVIDIA, *DLSS Super Resolution Programming Guide* 310.6.0,
mars 2026 (§3.6 à §3.9, §3.14, §3.15 ; https://github.com/NVIDIA/DLSS, dossier `doc`). Ce qui n'est pas lu
porte « à vérifier » : l'adaptateur ne s'écrit pas avant de l'avoir lu.

| Convention | Notre contrat | MetalFX | DLSS (guide 310.6) | FSR 4.1.2 | XeSS |
|------------|---------------|---------|--------------------|-----------|------|
| unité du mouvement | UV de la vue | pixels de rendu, avec une échelle de mouvement en x et y (spec §15) | pixels de rendu, origine en haut à gauche, RG16F ou RG32F ; échelle `InMVScaleX`, `InMVScaleY` (§3.6.1, §3.6.3) | pixels de rendu, plage [−largeur, −hauteur] à [largeur, hauteur] ; échelle `motionVectorScale` (« Providing motion vectors ») | à vérifier |
| conversion par l'adaptateur | — | UV × étendue de rendu | UV × étendue de rendu (échelle = étendue) | UV × étendue de rendu (échelle = étendue) | à vérifier |
| sens du mouvement | de l'image courante vers l'image d'avant | vers la position d'avant (étude [S9]) | de l'image courante vers l'image d'avant (§3.6) | de l'image courante vers l'image d'avant | à vérifier |
| gigue dans le mouvement | retirée | retirée ; erreur jusqu'à un pixel sinon (étude partie 4 §2.3, [S52]) | retirée, drapeau `MVJittered` à 0 (§3.6.2) | retirée ; le drapeau d'annulation de gigue reste éteint (« Input resources ») | à vérifier |
| plage et signe de la gigue | [−0,5 ; 0,5[, pixels de rendu | [−0,5 ; 0,5] (étude [S15]) ; signe **à vérifier** (spec §15 : absent des en-têtes) | [−0,5 ; 0,5], pixels de rendu, même repère que le mouvement (§3.7.3) | pixels de rendu ; jamais le vecteur nul (« Camera jitter ») : notre indice `i + 1` l'évite | à vérifier |
| longueur de suite conseillée | `L(f)` impair ≥ 8 / f² (§3.11) | — | 8 à 1×, 18 à 1,5×, 24 à 1,724×, 32 à 2× (§3.7.1) | `ceil(8 × n²)` (« Camera jitter ») | à vérifier |
| profondeur | inversée, flottant 32 bits, plan lointain infini | indicateur « profondeur inversée » (spec §15) | drapeau `DepthInverted` (§3.8.1) | drapeaux `FFX_UPSCALE_ENABLE_DEPTH_INVERTED` **et** `FFX_UPSCALE_ENABLE_DEPTH_INFINITE` | à vérifier |
| exposition | pré-exposition et tampon d'exposition | pré-exposition en nombre, exposition automatique ou texture (spec §15) | texture 1 × 1, premier canal lu, réglages J et K seulement ; le réglage L calcule la sienne ; pré-exposition en flottant côté processeur, `InPreExposure` (§3.9, §3.9.2) | texture 1 × 1 `R32_FLOAT` facultative, ou drapeau d'exposition automatique ; pré-exposition en nombre (« Exposure ») | à vérifier |
| réactivité et transparence | bits 0 à 3 + couche séparée | masque de réactivité facultatif (spec §15) | masque de transparence (`pInTransparencyMask`) ; masque binaire « biaiser l'image courante » déconseillé pour les modèles récents (§3.15) | masques de réactivité et « transparence et composition » **facultatifs** ; une requête du SDK dit lesquels il prend (« Optional resources ») | à vérifier |
| couche transparente | séparée | composée avant l'appel | composée avant l'appel | composée avant l'appel | composée avant l'appel |
| mémoire | — | à vérifier | globale, cache compris (§3.14) | par contexte, requête après création ; ne dépend que de la définition (« Memory requirements ») | à vérifier |

**L'essai de chaque adaptateur** `adapter_conventions_match_the_sdk` : une scène d'essai de mouvement
connu (translation, rotation de caméra, objet seul) ; la sortie du SDK, comparée au mode de référence,
doit être sous le seuil de B1 ; un mutant qui inverse le signe du mouvement doit échouer.

### 3.50 bis Ce que chaque adaptateur doit lire avant d'écrire une ligne

| Adaptateur | Document à lire et à citer dans le rapport du lot | Points « à vérifier » du §3.50 qu'il lève |
|------------|---------------------------------------------------|-------------------------------------------|
| MetalFX | documentation d'Apple de l'agrandisseur temporel (pages du cadre, et sessions WWDC 2022 10103, 2025 211, 2026 359) | signe de la gigue ; échelle du mouvement ; forme de la réactivité |
| DLSS | *DLSS Programming Guide* de la version retenue (310.6 lu le 2026-12-18) | ce qui change d'une version à l'autre (réglages J, K, L ; exposition) |
| FSR | manuel de FSR de la version retenue (4.1.2 lu le 2026-12-18) | ce qui change d'une version à l'autre ; la liste des masques que rend la requête des ressources |
| XeSS | guide du développeur de XeSS 3 | toutes les conventions |

Une convention non trouvée dans le document est mesurée par l'essai `adapter_conventions_match_the_sdk`
(signe inversé : l'essai échoue) et écrite dans le texte de ce design, sur la branche du lot.

### 3.50 ter Les modes des fabricants et notre fraction

Les SDK nomment leurs modes par un rapport d'agrandissement fixe. Ces rapports **existent déjà** dans
l'éditeur : les six modes de résolution du panneau « Qualité » (`ModeStandard`, `ModeNative`, `ModeSharp`,
`ModeMixed`, `ModeFast`, `ModeTurbo` ; parts 100, 67, 59, 50 et 33 %, `crates/t3dd_editor/src/panels.rs`,
`RESOLUTION_MODES` et `RESOLUTION_SHARES`). Ce design ne les redéfinit pas : la table qui relie chaque
mode à `upscale.fraction.*` et à `upscale.vendor.quality` est au §3.2 bis. L'adaptateur lit
`upscale.vendor.quality` et le traduit dans le nom de mode de son SDK, jamais la vue.

**Règle.** Le mode du SDK sert à deux choses seulement : borner la fraction (`f_min`, `f_max` publiés
par l'adaptateur) et régler la mémoire (§3.45). La fraction effective reste celle de ce design (§3.37) :
fixe, par budget de pixels ou dynamique. Un SDK qui accepte une taille d'entrée variable sous une
taille maximale (MetalFX en Metal 4 : étude [S15] ; FSR : résolution dynamique documentée) reçoit la
fraction de chaque image. Un SDK qui ne l'accepte pas publie `f_min = f_max` : la résolution dynamique
est alors **sans effet et dite** pour cette vue (`upscale.dynamic.status`, `blocked: fixed_by_method`).

**La gigue des fabricants.** La plupart des SDK donnent une fonction de suite de gigue et une longueur
conseillée (FSR 2 : longueur tirée du rapport d'agrandissement). L'adaptateur peut **remplacer** notre
suite par celle du SDK (`JitterPlan::override_sequence`, §4) : le contrat ne change pas (même unité,
même plage, même indice remis à zéro aux coupures). Défaut : la suite du SDK quand il en donne une.

### 3.50 quater Ce que chaque plateforme offre, en une ligne

| Plateforme | Fabricants possibles | Le nôtre |
|------------|----------------------|----------|
| macOS, iOS, iPadOS (Metal) | MetalFX | étage 1 partout ; étage 2 si `simdgroup_matrix` ou `tensor` est lu, ou en `plain` |
| Windows (D3D12) | DLSS (RTX), FSR, XeSS | étage 1 ; étage 2 par `shader_model_matrix`, `int8_dot` ou `plain` |
| Linux (Vulkan) | DLSS (RTX), FSR (agrandisseur) ; XeSS non vérifié | étage 1 ; étage 2 par `cooperative_matrix`, `int8_dot` ou `plain` |
| Android (Vulkan) | aucun dans ce design ; les SDK mobiles d'Arm et de Qualcomm (ASR, SGSR, NSS) sont des pistes, pas des lots (licences des poids d'Arm propres : étude partie 4 §2.7) | étage 1 ; étage 2 si une capacité est lue |
| Xbox, PlayStation | par les kits des constructeurs, dépôt à part sous licence (DEC-148 (4)) | étage 1, étage 2 |
| Web (export) | aucun | voir « Export web » (§8) |

### 3.51 Les entrées de la génération d'images (Q-7)

**Tranché ailleurs** (DEC-155, DEC-163, DEC-167) : la génération d'images est un **module éteint**,
**compté à part**, avec un point d'accroche **après la tonalité**, et elle ne compte **jamais** pour
C-10. Le point d'accroche et le rythme appartiennent à `presentation` (P2, §3.12 : `frame_generation()`
faux en P2, la génération arrive en P3, T-RND-11). Ce design n'écrit ni point d'accroche, ni rythme, ni
générateur.

**Ce que ce design donne au module de génération** : une poignée par image, `FrameGenInputs` (§4),
qui ne crée rien de neuf :

| Entrée | D'où | Définition |
|--------|------|------------|
| couleur de vue avant tonalité, et sa couche d'avant | `view_colour`, `previous_resolved` (§3.14) | sortie |
| profondeur | `014` | rendu |
| mouvement dilaté | `upscale.dilated_motion` (§3.22) | rendu |
| gigue de l'image, fraction, étendues | ce design | — |
| coupure de l'image | ce design (§3.15) | — |
| pas de temps de la simulation et de l'image | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | — |

Un générateur de fabricant (DLSS, FSR, MetalFX) lit ces entrées par son adaptateur de génération, au
design de T-RND-11. Aucune génération d'images à nous avant les bancs et la lecture des brevets
(DEC-163) ; l'extrapolation sans réseau n'est essayée qu'au banc B16, après lecture du brevet de Sony
(DEC-327). Les images rendues et affichées sont comptées séparément (DEC-155).

### 3.51 bis Face à Unreal, pour cette partie

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| DLSS, FSR, XeSS et NSS par greffons C++ séparés, chacun posé par une extension de vue (étude partie 4 §2.2, spec §16) | un contrat, un adaptateur par module, une règle de choix, un repli dit | changer de fabricant est un réglage ; aucun plantage | `two_methods_never_crash_and_the_refusal_is_said` |
| l'historique d'un tiers est un objet compté en références, de taille déclarée, sans commande (spec §7, Q-8) | mémoire mesurée, affichée, libérée par commande, sous un budget qui baisse la qualité ou éteint (DEC-331) | la mémoire se voit et se rend | `vendor_flush_gives_the_memory_back` ; `vendor_over_budget_turns_off_or_steps_down` |
| les entrées d'un tiers sans masque | tous les masques, ignorables | moins de traînée sous un fabricant | mire `ghost-resolve` sous MetalFX |
| aucune interface lue pour la génération d'images ; un greffon se déguise en upscaler pour s'accrocher (spec TSR-F11) | entrées publiées par une poignée ; point d'accroche à `presentation`, compté à part | aucun détournement | design de T-RND-11 |
| installer un upscaler tiers n'existe que par code (spec §16) | `upscale.method` est un réglage, donc une commande | pilotable par terminal, MCP, UTCP | parité des commandes (PIL-11) |

### 3.51 ter Les essais et les réglages de cette partie

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `vendor_ignores_unknown_inputs` | un adaptateur qui ne lit pas un masque ne casse rien | L6 (double), L7 |
| `vendor_output_of_another_extent_is_refused` | refus compté, vue sur son repli à l'image suivante | L6 |
| `vendor_flush_gives_the_memory_back` | §3.45 : (1) après `flush` sans arrêt, l'indice de libération est posé et la mesure globale baisse au moins de la part de l'instance, à la tolérance de mesure près (un cache que l'indice ne couvre pas peut rester) ; (2) après `flush` avec `shutdown`, la mesure globale vaut zéro et l'écart de l'appareil revient à sa valeur d'avant l'initialisation du SDK, à la tolérance de mesure près | L6 (double), L7 (MetalFX), L8 à L10 conçus |
| `vendor_over_budget_turns_off_or_steps_down` | §3.45, budget bas posé par commande | L6 |
| `vendor_memory_is_shown_with_its_source` | `upscale.history.list` donne la source de la mesure, dont `global` | L6 |
| `adapter_conventions_match_the_sdk` | §3.50 | L7 à L10 |
| `vendor_pass_leaves_the_graph_states_as_declared` | §3.44 bis | L6 |
| `vendor_module_absent_is_blocked_and_said` | module non pris : refus `module_not_chosen` | L1 |
| `frame_gen_inputs_create_nothing` | la poignée n'ajoute aucune ressource ni passe | L1 |

Réglages (§9) : `upscale.vendor.memory_budget_mib`, `upscale.vendor.quality` (par méthode),
`upscale.vendor.licence_accepted` (par méthode, portée projet), `upscale.fallback`.

Aucun réglage de cette partie ne change le contrat : un projet qui passe d'un fabricant à un autre ne touche
que `upscale.method`, `upscale.fallback`, la licence acceptée et, au besoin, le budget de mémoire. Les
scènes, les matières et le jeu ne changent pas.
