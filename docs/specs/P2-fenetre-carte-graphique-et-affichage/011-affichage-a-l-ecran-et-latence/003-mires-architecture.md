# mires — 3. Architecture … 3.13 Table des chemins (DEC-142, DEC-148) (partie 1/2)
Index : [mires.md](001-mires-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Les règles du design

| # | Règle |
|---|-------|
| R1 | **Aucune mire sans preuve, aucune preuve sans mutant.** Une mire n'entre au catalogue qu'avec sa preuve (un verdict chiffré) et au moins un mutant nommé qui la fait virer au rouge. Le mode « regarder » ne juge jamais. |
| R2 | **Un seuil a une source, jamais inventée** : un critère de la règle 05 ; une loi sans nombre libre (zéro au repos ; `travail ≤ a · contenu + b` avec `b` lu au contenu 0 et `a` lu sur le plus petit contenu non nul, la loi jugée sur au moins deux autres, §3.4.2 ; ce que le moteur déclare) ; sinon « à mesurer d'abord » : la première partie jugée fixe le seuil, plus le bruit mesuré de la mire (aucune marge choisie), et il ne fait ensuite que baisser (§3.4.4). |
| R3 | **Un niveau de qualité nommé, jamais le choix automatique.** Une mire se joue à chaque niveau où la passe jugée a un chemin propre ; avant P3, il n'y a pas de niveau, et le rapport écrit « sans objet ». |
| R4 | **Le moteur énonce, la mire vérifie.** Tout nombre propre à une passe (images d'histoire, images pour suivre, pages par image) se lit dans le moteur, jamais dans la mire. |
| R5 | **Le temps ne se mesure que sur le vrai écran.** Une preuve qui juge un coût compte le travail ; seules les mires de cadence et de latence chronomètrent (et la part chronométrée des mires de repos, au banc), sur une vraie machine avec son écran, en plein écran à la définition de l'écran, une mesure à la fois ; les chiffres publiés viennent de la machine de mesure, ceux d'une autre machine ne valent que pour elle (DEC-148, §3.12). Une mire qui chronomètre ne relit aucune image pendant sa mesure. |
| R6 | **Un défaut trouvé sans mire reçoit sa mire d'abord**, puis sa correction ; la mire est rouge avant la correction, verte après. |
| R7 | **Un système de l'image se code contre sa mire.** Le design du système nomme sa mire et le lot qui l'écrit (le premier lot du système, ou un lot juste avant) ; aucun lot qui touche ce système ne fusionne avec sa mire rouge. Pour les systèmes de P2 déjà en cours, ce design dit au §14 quelle mire arrive après quel lot, et demande au plan l'ordre qui en découle ([009](009-mires-exigences-aux-autres-specs.md)). |
| R8 | **Une mire ne vit jamais dans un jeu livré** (DEC-101) : son module porte la marque `development` par défaut, au plus `test` ; jamais en sortie « production ». |
| R9 | **Rien ne traîne** (DEC-131) : une partie verte ne garde que ses nombres ; une partie rouge garde ses images fautives jusqu'au rapport, puis elles s'effacent. |

### 3.2 Le contrat d'une mire

Une mire est une **description fixe** (des données, compilées) et **un constructeur de monde**.

| Champ | Ce qu'il dit | Règle |
|-------|--------------|-------|
| nom | stable, minuscules à tirets (`idle-core`) | jamais réemployé pour une autre scène |
| famille | `optimisation`, `motion`, `ghosting`, `direct_light`, `indirect_light`, `reflections`, `shadows`, `object_detail`, `world_detail`, `flicker`, `transparency` | une par phénomène |
| « montre » et « bonne image » | deux phrases courtes chacune, en anglais (texte de l'image) ; « montre » dit aussi ce que la mire **ne** couvre **pas** là où on le croirait | affichées en mode regarder : sur l'image quand le moteur sait y écrire du texte (exigence E-UI-1, [009](009-mires-exigences-aux-autres-specs.md)), avant cela dans le titre de la fenêtre et au journal |
| constructeur | une fonction pure de la graine et de la charge, qui peuple un monde de l'ECS : entités, composants, lumières, matières par code ; aucun fichier | même graine, même charge : même monde, octet pour octet |
| mouvements | fonctions pures du temps simulé (caméra, objets), qui finissent sur une pose ; une tournée de stations pour les mires lourdes | lus par un système ordinaire de la mire, jamais par le temps réel |
| horloge | `lockstep` de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) pour une preuve d'image ou de compte (la sortie est une fonction pure du numéro d'image) ; `as_fast_as_possible` pour un compte en temps simulé ; `realtime` pour une mire qui chronomètre | dit en première ligne du rapport |
| régimes | `proof` (petite définition fixe, hors écran) ; `screen` (plein écran sans bord, définition et cadence de l'écran lues ; plein écran exclusif en régime nommé, §3.6) ; `named` (une définition nommée, pour comparer deux machines) ; vitesses (une liste) ; plafonds de cadence (une liste) ; résolution dynamique en plein mouvement (oui ou non, et sa plage) | chaque valeur est un réglage (§9) |
| niveaux de qualité | la liste des niveaux où la passe jugée a son chemin ; jamais `auto` | R3 |
| isolement | les passes coupées pendant la preuve, et pourquoi cela ne cache aucune rencontre jugée ; la mire « rue » de chaque famille ne coupe rien | coupées par commande ([render-graph](../../P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md), demande §15) |
| mesures | les sortes de mesure (§3.4) | — |
| preuves | une ou plusieurs règles, chacune avec la source de son seuil (R2) | — |
| mutants | au moins un : le défaut volontaire, sa forme (une valeur de réglage du système qui coupe l'optimisation jugée ; sinon un système de la mire elle-même ; sinon un crochet d'essai que le design du système déclare) | R1 |
| domaines jugés (`concerns`) | les domaines de réglages des systèmes que la mire juge (le premier mot du nom d'un réglage : `task`, `frame`, `ecs`, `gpu`, `present`…), repris de la colonne « Se code contre elle » (§3.5, §3.7) | chaque domaine est déclaré par le registre (essai `every_concerned_domain_is_one_the_registry_declares`) ; lu par le calibreur (§3.14) |
| repères | la graine, l'horloge, le pas, le niveau, la définition, les réglages effectifs (REG-10), le commit, la plateforme et le backend, une ancre de l'apparence et le recensement de ce qui a été dessiné (§3.4.6) | rejouable à l'identique |

Esquisse des signatures (aucun générique dans l'API publique entre crates, D14) :

```rust
pub struct TestScene {
    pub name: &'static str,
    pub family: Family,
    pub shows: &'static str,
    pub right: &'static str,
    pub clock: ClockUse,
    pub regimes: &'static [Regime],
    pub quality_levels: QualityUse,
    pub isolation: &'static [IsolatedPass],
    pub proofs: &'static [Proof],
    pub mutants: &'static [Mutant],
    pub build: fn(&mut SceneBuilder<'_>, &SceneArgs) -> Result<(), TestSceneError>,
    pub motion: fn(&MotionContext<'_>, SimInstant) -> Poses,
    pub concerns: &'static [&'static str], // setting domains of the judged systems (§3.14)
}

pub struct Proof { pub name: &'static str, pub measure: MeasureKind, pub rule: ThresholdSource }

pub enum ThresholdSource {
    Criterion(CriterionId),            // C-2, C-3, C-5, C-6, C-7, C-S1
    Law(Law),                          // NothingAtRest, NothingOnEmptyView, BoundedByContent { work, content }
    EngineStated(StatedValue),         // read from the judged pass (R4)
    Measured(ThresholdKey),            // fixed by the first judged run, then only lowered
}

pub struct Mutant { pub name: &'static str, pub form: MutantForm, pub turns_red: &'static [&'static str] }
```

### 3.3 Mire, banc et scène de comparaison : qui fait quoi

| | **Mire** (`t3dd_test_scenes`) | **Banc** (`bench/<nom>`) | **Scène de comparaison** (`bench/cmp-*`) |
|---|---|---|---|
| sa question | « ce phénomène est-il juste ? » | « combien coûte, sur cette machine ? » | « fait-on mieux que l'app de référence ? » |
| son monde | fait par du code, un phénomène | celui qu'il mesure ; **il prend le monde d'une mire quand il en existe un** (pas de second monde du même sujet) | reconstruite à l'identique dans l'app de référence : des assets, une trajectoire, pas un monde par code |
| son verdict | vert ou rouge, avec un chiffre ; prouvé par un mutant | un résultat JSON publié, sa médiane et sa dispersion ; un seuil quand un critère en donne un | C-10 (plancher, cible), C-11 dès P3c |
| où il tourne | partout pour les comptes et les images (CI comprise, sur les backends logiciels) ; sur une vraie machine et son écran pour la cadence et la latence (chiffres publiés : la machine de mesure) | sur la machine de mesure seulement | sur la machine de mesure, avec l'app de référence |
| qui le lance | la commande `test_scenes.run` (une mire) ou `test_scenes.batch.run` (une série, §3.8), l'étape `mires` de `tools/check.sh`, ou le banc `bench/mires` (qui n'appelle que `test_scenes.batch.run`) | sa commande, un banc à la fois | sa commande |

Ce que cela donne sans doublon :

- **`bench/mires`** est le seul banc de ce design : un lanceur de `test_scenes.batch.run` sur la
  machine de mesure (verrou de la machine de `bench/shared`, première ligne du rapport, un JSON au
  format de `bench/shared`), qui publie les verdicts des mires et ce qui leur est propre : les
  exposants des lois d'échelle, et la **régularité sous charge** par paire de charges (une mesure à
  lui, jugée par la règle de C-6). **Il ne publie ni C-5, ni C-6, ni C-7** : ces critères restent aux
  bancs que leurs designs possèdent (`bench/scene-immobile-cpu` de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md),
  `bench/scene-immobile-gpu` de [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md), `bench/pacing` et `bench/latence` de [présentation](011-presentation-sommaire-et-validation.md)) ;
  deux bancs ne publient jamais le même critère.
- Ces bancs, encore à écrire, **jouent le monde de la mire du même sujet** au lieu d'en écrire un :
  `idle-core` et `idle-host` pour les scènes immobiles, le monde de `cadence-under-load` sans charge
  pour `bench/pacing`, en gardant chacun ses cas (S1 à S4 de `bench/scene-immobile-cpu`, les cas de
  C-6 de `bench/pacing`). C'est une demande à leurs designs ([009](009-mires-exigences-aux-autres-specs.md)), pas une modification. De même pour
  les bancs du premier éditeur annoncés par `bench/README.md` (`editeur-au-repos`, `editeur-vue-3d`,
  P3b) : ils jouent le monde d'`editor-cadence` (demande à [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md), [009](009-mires-exigences-aux-autres-specs.md)).
- **`latency`** n'a pas de monde à elle : c'est la scène du protocole de `bench/latence`
  ([présentation](011-presentation-sommaire-et-validation.md) §12, pas 2), c'est-à-dire `examples/p2-fenetre` à partir d'`exemple-L2` (la bande
  panoramique tournée par la souris), inscrite au catalogue par référence avec son défaut volontaire
  (§3.5). Le catalogue dit où elle vit et ce qui la juge (C-7) ; C-7 est publié par `bench/latence`.
- **C-4** reste à `bench/ecs-scaling` ([ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md), `ecs-L9`) : `scale-core` ne mesure pas l'accélération
  par worker, elle vérifie que les lignes reçues et publiées restent les mêmes quel que soit le
  nombre de workers ; les tâches lancées, elles, suivent le nombre de participants
  ([ordonnanceur](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md) §3.7).
- **`scale-render`** et `bench/rendu-1m-instances` (C-S1) partagent un monde : celui de la mire,
  pris par le banc.
- **Les `cmp-*`** ne prennent aucune mire : leurs scènes doivent exister dans l'app de référence.

### 3.4 Les mesures

Toutes les mesures vivent **à un seul endroit**, le module `measure` de `t3dd_test_scenes` ; tout
banc ou design qui en a besoin le prend là (DEC-072), y compris le banc de calibration de T-RND-28.

#### 3.4.1 La bonne image (Q-1)

| Source de vérité | Pour quoi | Disponible |
|------------------|-----------|------------|
| **valeur calculée à la main** pour un monde simple : sphère grise dans une boîte aux murs uniformément lumineux (elle doit disparaître dans son mur), plan lambertien sous une lumière connue, inverse du carré d'une source ponctuelle sur un pixel, facteur de forme d'un mur coloré pour la teinte d'un rebond | conservation d'énergie, lumière directe, teinte d'un rebond, à une tolérance tirée de l'échantillonnage | dès P3 |
| **mode de référence du moteur** : échelle 1, N échantillons décalés accumulés, aucune histoire, aucun cache (ombres, lumière indirecte, pages recalculées à neuf), déterministe ; rendu **sur le même appareil** que la partie jugée | tout ce qui garde une histoire ou un cache, l'agrandissement, le scintillement | demandé à [renderer](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md) et [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) (P3) ([009](009-mires-exigences-aux-autres-specs.md)) |
| **tracé de chemins de T-RND-18** | lumière indirecte, reflets, ombres douces | P3c (première forme), P10 |
| **le jumeau** : même mire, même mouvement, mêmes bruits, la signature de l'objet cachée jusqu'à l'arrêt | traînée d'une passe qui garde son histoire dans les boîtes de l'objet (lissage temporel, ombre de contact) | dès la passe |
| **le monde frais** : un monde construit directement à la pose lue, qui n'a jamais bougé, rendu par les mêmes passes | traînée d'une passe qui porte l'objet plus loin que ses boîtes (lumière indirecte, ombres en cache, reflets) | dès la passe |

Le rendu hors temps réel de l'app de référence (DEC-075) n'est **pas** une vérité de mire : il juge C-11 aux
`cmp-*`.

#### 3.4.2 Le travail compté, et ses trois lois

Un compte est lu dans le moteur, par image ou par pas, par passe ou par système : lignes vues et blocs
parcourus par un système de l'ECS, lignes publiées vers le rendu, tâches lancées, soumissions,
groupes de calcul envoyés, sommets, arguments de dessin indirect relus, octets copiés, pages
d'ombre redessinées, réveils, allocations. Chaque compte manquant est une demande à son design ([009](009-mires-exigences-aux-autres-specs.md)).

| Loi | Énoncé | Nombre libre |
|-----|--------|--------------|
| **L-REPOS** | là où rien n'a changé, une passe qui suit le changement ne fait rien : contenu 0, travail 0 | aucun |
| **L-VIDE** | sur une vue où aucune surface n'est vue, chaque programme envoie au plus un groupe par appel, et aucun travail par élément du monde | aucun |
| **L-CONTENU** | `travail(contenu) ≤ a · contenu + b`, où le contenu est ce qui **doit** porter le travail (ce qui bouge, ce qui est vu, les pixels, les lumières qui touchent la vue), jamais la taille du monde. **`b`** se lit sur le monde de contenu 0 (au repos, ou à vue vide : L-REPOS et L-VIDE le fixent à 0 pour une passe qui suit le changement) ; **`a`** se lit sur le plus petit contenu non nul de la série, `a = (travail − b) ÷ contenu` ; la loi se juge sur **au moins deux autres contenus** de la série | aucun : `b` et `a` sont lus sur deux points distincts, la loi se juge sur les autres, et le compte est exact (aucun bruit) |

Une loi se joue sur des **séries** de mondes de même forme : une série où le **contenu** croît (au
moins quatre points, contenu 0 compris : un pour `b`, un pour `a`, deux au moins pour juger), et,
pour montrer que la taille du monde ne compte pas, une série où le **monde** croît à contenu fixe
(par décades), où le travail doit rester celui du plus petit monde de la série, à l'unité près (un
compte exact). Un compte ne dépend pas de la vitesse de la machine : la preuve tourne partout, CI
comprise. **Une loi ne porte que sur un compte que les designs garantissent** : chaque mire nomme les
comptes jugés, et publie sans seuil ceux qui dépendent légitimement d'autre chose que du contenu (le
nombre de workers, la taille du monde à travers le découpage en lots, §3.5).

#### 3.4.3 Les images

| Mesure | Définition | Origine |
|--------|------------|---------|
| **distance FLIP** | moyenne, 95e centile et pire pixel de la distance FLIP (0 identique, 1 opposé) contre la vérité de l'instant, en LDR après la sortie, et en HDR avant elle | T-RND-28 (FLIP écrit en Rust par nous, d'après les articles ; les valeurs de l'outil d'origine, sous licence BSD-3, gardées comme étalon ; licence et brevets : §10) |
| **résidu de traînée** | sur les pixels que l'objet a quittés, la moyenne signée par bloc de l'écart au jumeau ou au monde frais, comparée au résidu admis (deux histoires chacune sous un pas d'affichage, plus un pas du stockage de l'histoire, lus dans le moteur, R4) | notion du moteur web (classe 3, du mainteneur) |
| **mémoire d'une découverte** | l'erreur dans le masque de ce que l'image a découvert, k images plus tard : zéro à tout k, une image sans mémoire ; une chute lente, un fantôme | notion du moteur web (classe 3) |
| **part qui scintille** | sur une vue immobile, la part des pixels qui varient d'une image à l'autre de plus d'un écart pris dans une liste réglée, en millièmes de l'étendue de la sortie ; l'écart se ramène aux pas de quantification de la sortie **lue** (255 pas en sortie 8 bits, 1 023 en 10 bits). **Piste à trancher à `mires-L2`** : comparer aussi chaque image à celles d'un, deux et trois pas plus tôt (réglage `test_scenes.flicker.frame_gaps`), pour voir un scintillement à plusieurs fréquences (arXiv 2510.13349, 2025) | notion du moteur web (classe 3) ; nos niveaux par réglage |
| **saut d'un niveau de détail** | la différence entre deux images consécutives d'un objet qui change de niveau, moins celle que donnerait le mouvement seul (même paire d'images, niveau gelé) | proposition de l'étude (EX-10) |
| **stabilité de C-11** | celle qu'arrêtera [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) (O-18) ; d'ici là, la part qui scintille | O-18 |

Toute image se relit **hors de l'image** : par l'anneau de lecture de [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (aucune attente), puis
la mesure tourne sur un travail de fond. En horloge `lockstep`, la relecture ne fausse rien : aucune
durée n'est mesurée (R5).

#### 3.4.4 Plancher A/A, seuils, bruit

- **Plancher A/A** : deux parties du même chemin, sur le même appareil, se comparent entre elles ;
  pour une horloge `lockstep` et un backend déterministe, on attend zéro ; ailleurs, le plancher est
  leur écart. **Une erreur sous le plancher n'est pas une mesure** : le rapport l'écrit « sous le
  plancher ».
- **Le bruit d'une mire, et rien d'autre** : aucune marge choisie (R2). Le bruit d'une mesure, sur son
  chemin, est : pour un compte, ou une image sur un chemin déterministe, **zéro** ; pour une image sur
  un chemin qui ne l'est pas, le **plancher A/A** ; pour une mesure répétée (un temps, un intervalle),
  la **règle de DEC-103**, lue dans `bench/shared` (`noise.rs`, réglage `dev.bench.noise_iqr_permille` :
  deux fois le plus grand écart interquartile des parties), jamais réécrite ici (DEC-072). La marge
  de 5 % plus 0,002 du moteur web n'est qu'un indice, publié à côté du seuil, jamais appliqué.
- **Seuil mesuré** : une mire neuve, ou un chemin neuf (backend, niveau, régime), n'a pas de fichier de
  seuils ; sa première partie jugée verte (l'agent qui conduit l'a regardée, et chaque mutant de la
  mire a viré au rouge dans la même série) le crée par **`test_scenes.threshold.write`** (§9), à la
  valeur mesurée plus le bruit de la mesure ; la commande refuse si le fichier existe, ou si un
  mutant n'a pas été joué rouge. Un fichier par mire, par chemin.
- **Ne fait que baisser** : `test_scenes.threshold.tighten` abaisse un seuil à la mesure d'une partie
  verte plus son bruit ; elle refuse si une valeur monterait.
- **Le relever revient au mainteneur.** Relever un seuil retire une promesse : DEC-264 le réserve au
  mainteneur, et DEC-080 veut qu'un défaut de performance se corrige, pas qu'il se fige dans un seuil.
  La commande `test_scenes.threshold.raise` existe donc (règle n°3), mais elle exige le numéro de la
  décision du mainteneur qui l'accorde (dans ce dépôt, une ligne de `docs/regles/13-decisions.md`) et la
  raison, porte la classe `destroy` (elle retire une promesse) et passe donc par la confirmation d'une
  personne que [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) (§3.9.2) impose par défaut sur toute surface d'agent ; elle garde la
  version d'avant (`backup.restore`). Elle écrit le fichier par un travail de fond, qui reçoit
  `JobCtx::replace_files`, offert au travail d'une commande marquée destructrice ([commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md)
  amendement 43 point 68 (a) et (c)).
- **Une mesure qui ne lit rien échoue par son nom** : un mouvement qui n'a balayé aucun sillage, une
  vue qui n'a jamais tenu, un cas lu à aucun instant, un compte resté absent.

#### 3.4.5 Ce que chaque partie vérifie en plus, gratuitement

Toute partie de mire, quelle que soit sa famille, relève et juge aussi ce que son hôte sait déjà
dire ; ce qu'il ne sait pas encore dire, le rapport l'écrit « sans objet », avec le lot qui
l'apportera, comme pour le niveau de qualité (R3) :

- **C-2** : dans un build à allocateur qui compte, les allocations en régime, après l'échauffement
  (dès `mires-L1a` : `t3dd_alloc`, option `counting`, est fusionné) ;
- **C-3** : `gpu.pipeline.status` après la fin du chargement ; un pipeline créé pendant la mire la met
  au rouge (`gpu.pipeline.created_after_load`) ; jugé dès que `gpu-L6` (pipelines natifs, qui attend
  [shaders-et-pipelines](../../P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md) validé) est fusionné ; avant, et pour les mires sans carte graphique,
  « sans objet » ;
- **la validation GPU** : `gpu.validate.status` sans erreur, dès que `gpu-L5` (le vérificateur, qui
  porte les commandes `gpu.validate.*`) est fusionné ; avant, et sans carte graphique, « sans objet » ;
- **D12** : rejouée avec l'origine déplacée (`test_scenes.origin_offset_m`, par exemple à un million de
  mètres), le résultat doit rester celui de l'origine : les mêmes comptes dès `mires-L3` ; la même
  image, sous le plancher A/A (rendu relatif à la caméra exact loin de l'origine, [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md)), dès la
  première mire d'image (P3).

#### 3.4.6 Ancre et recensement : « la mire a-t-elle changé de sujet ? »

À côté des seuils, un fichier d'ancre garde : une grille grossière de la couleur moyenne du premier,
du milieu et du dernier instant (taille réglée), et le **recensement** de ce que le moteur a dessiné
(passes, programmes par empreinte, objets, pages, ce qu'il n'a pas pu dessiner). Une partie dont
l'ancre a trop bougé (tolérances réglées) ou dont un mot du recensement a changé **s'arrête par son
nom** avant tout verdict : un seuil ne se juge que sur la même scène.

### 3.5 La famille de l'optimisation, en entier

| Mire | Scène | Ce qu'on mesure, par quoi | Seuil et sa source | Mutant | Jouable à partir de | Se code contre elle |
|------|-------|---------------------------|--------------------|--------|---------------------|---------------------|
| **`idle-core`** | un monde de l'ECS de taille réglée (`test_scenes.idle.world_size`, défaut lu sur le matériel, §9), dans plusieurs archétypes, aucune entrée, aucun mouvement. En `mires-L1a` : le monde, l'ordonnanceur et le conducteur seuls, en essai d'intégration sur les crates fusionnées, sans façade ; avec les modules du cœur au banc (`mires-L4`, après `core-L7b`). Horloge `as_fast_as_possible` sur une durée simulée réglée (`test_scenes.idle.seconds`, défaut 60 s) : une commande datée sur le pas de la fin termine la partie (la piste endormie y saute, [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) §3.11), et le pas qu'elle réveille est exclu du compte ; puis `realtime` au banc | **comptes qui existent aujourd'hui** (`mires-L1a`) : pas joués et pas sautés endormis, images, réveils du conducteur (`frame.status`, `t3dd_frame`) ; tâches lancées (`task.status`, compteurs de `t3dd_tasks`) ; allocations (l'allocateur qui compte de `t3dd_alloc`) ; **comptes demandés** (`mires-L1b`) : exécutions et lignes vues par système (statistiques de nœud, demande à [ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md), [009](009-mires-exigences-aux-autres-specs.md)) ; **au banc seulement** : réveils du processus et temps processeur par seconde | **C-5 côté processeur**, seuils de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) §3.10 (pas, images, allocations, piste endormie : 0 ; réveils ≤ 1 par seconde ; ≤ 1 ms de processeur par seconde sur la machine de mesure) | `idle_writer` : un système de la mire déclaré `always`, qui écrit par tranche brute (`write_all`) : il tourne à chaque passage, marque ses blocs et garde la piste éveillée ([ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md) §3.6) ; des pas sont joués, la preuve vire au rouge. `idle_timer` : une échéance (`WakeAt`) que la mire repose tous les `test_scenes.mutant.timer_period_steps` pas ; la piste se réveille, la preuve vire au rouge | **`mires-L1a`**, dès la validation (comptes qui existent) ; **`mires-L1b`** (comptes par système) ; **`mires-L4`** au banc (réveils, temps) | `ecs`, `ordonnanceur`, `frame`, et tout module du cœur qui s'ajoute |
| **`scale-core`** | deux séries (§3.4.2). **Série du monde** : des mondes de `test_scenes.scaling.sizes` entités (défaut 10³ à 10⁶), dont `test_scenes.scaling.movers` bougent (défaut 1 000). **Série du contenu** : un monde de `test_scenes.scaling.content_world_size` entités, dont bougent tour à tour les nombres de `test_scenes.scaling.mover_counts` (défaut 0, 10, 100, 1 000, 10 000). Deux formes : les mobiles dans leur propre archétype ; les mobiles éparpillés parmi les immobiles, leur position suivie ligne par ligne (`tracking = rows`). Un système de mouvement de la mire écrit par tranche suivie ; un système lecteur de la mire lit par `for_each_changed` (le lecteur aval jugé) ; la publication vers le rendu est celle du conducteur | **comptes par pas, qui existent aujourd'hui** (`mires-L1a`) : lignes que le lecteur de la mire reçoit (comptées par lui), tâches lancées, allocations ; les lignes reçues et publiées à 1, 2… workers jusqu'au nombre que l'ordonnanceur donne à l'image ; lignes publiées vers le rendu, sur les voies de publication de l'emplacement de frame (`t3dd_frame::publish`) **si elles se lisent depuis un essai d'une autre crate** (vérifié à l'ouverture du lot ; sinon ce compte passe à `mires-L1b`, avec la demande à [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md), [009](009-mires-exigences-aux-autres-specs.md)) ; **comptes demandés** (`mires-L1b`) : blocs lus et blocs sautés sur leur marque, lignes lues, par système (statistiques de nœud, [ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md)) ; **au banc** : temps par pas, et l'exposant ajusté sur les décades | **L-CONTENU**, contenu = mobiles. Série du contenu : lignes reçues et publiées ≤ a · mobiles + b, `b` lu à 0 mobile (0 : L-REPOS), `a` lu à 10, la loi jugée à 100, 1 000 et 10 000. Série du monde : lignes reçues et lignes publiées égales à celles du plus petit monde, exactement ; les tâches lancées sont publiées à nombre de workers fixé, sans seuil : un système sur changement reçoit ses plages dès qu'un type lu a bougé ([ecs](../../P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md) §3.6), son plan couvre tous les blocs des archétypes qu'il lit (`QueryState::plan`, `crates/t3dd_ecs/src/query/state.rs`), et le découpage en lots suit le nombre de participants ([ordonnanceur](../../P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md) §3.7) ; aucun design ne leur promet de loi, elles ne sont donc jamais jugées ici. Forme éparpillée (`mires-L1b`) : blocs lus = les blocs qui contiennent un mobile (lus sur la place des entités dans le monde), **aucune ligne lue** dans un autre bloc ; la seule lecture qui suit la taille du monde est une marque par bloc (N ÷ lignes par bloc, lues dans le monde). Workers : mêmes lignes reçues et publiées à tout nombre de workers (D2). Allocations : 0 (C-2) | `scan_all` : le lecteur de la mire lit toutes les lignes (`for_each` au lieu de `for_each_changed`) ; les lignes reçues suivent la taille du monde, la série du monde vire au rouge (et, en `mires-L1b`, les lignes lues dans les blocs inchangés) | **`mires-L1a`** (comptes qui existent) ; **`mires-L1b`** (blocs et lignes lues) ; **`mires-L4`** (temps et exposants) | `ecs` (détection de changement), `frame` (publication bornée aux entités qui ont bougé), `ordonnanceur` (découpage en lots) |
| **`idle-host`** | l'hôte complet (façade, `gpu`, `window`, `present`), fenêtre ouverte, image d'essai affichée, rien ne bouge ; puis la même avec la présentation à la cadence de l'écran | **comptes** (`mires-L5`) : images (`frame.status`) ; images rendues et présentées (`present.status` : leur différence donne les présentations sans image neuve) ; soumissions, réveils du fil de veille et réveils du fil de présentation (comptes demandés à [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) et à [présentation](011-presentation-sommaire-et-validation.md), [009](009-mires-exigences-aux-autres-specs.md) ; tant qu'ils manquent, au banc seulement) ; **au banc** (`mires-L6`) : temps GPU par seconde (`gpu.timing.get`, qui arrive avec `gpu-L7`) et réveils par seconde | **C-5 côté GPU et présentation**, seuils de [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (DEC-241 : sans redessin 0 soumission, 0 réveil, 0 µs de GPU ; avec redessin, au plus une soumission par image présentée et un temps GPU ≤ 2 % de la période) et de [présentation](011-presentation-sommaire-et-validation.md) (0 présentation, 0 réveil sauf les exceptions de la table « Les réveils au repos » de son §6) | `redraw_always` : la mire demande une image à chaque battement de l'écran ; des soumissions et des présentations apparaissent sans changement, la preuve vire au rouge | **`mires-L5`** en comptes, après `mires-L3` et `exemple-L1` ; **`mires-L6`** au banc | `gpu`, `present`, `window`, puis chaque passe du rendu ; `presentation-L2` est prié de ne fusionner qu'avec elle verte (§14, [009](009-mires-exigences-aux-autres-specs.md)) |
| **`cadence-under-load`** | plein écran sans bord (§3.6), une barre claire traverse à vitesse constante (`test_scenes.cadence.bar_screens_per_second`) une règle de tics espacés du chemin d'une période ; sa place est une fonction pure du temps simulé : une image en retard se voit comme un pas plus long ; deux charges réglables : **charge GPU** (avant le premier programme de calcul : des copies d'une image à la définition de l'écran lue, par l'encodeur de copie, [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) §3.10, leur nombre étalonné au début de la partie sur le temps GPU lu pour atteindre la fraction visée, borné par `test_scenes.cadence.gpu_copies_max` ; après P3 : un noyau de calcul de durée réglée, demandé à [shaders-et-pipelines](../../P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md), [009](009-mires-exigences-aux-autres-specs.md)) et **charge processeur** (un système de la mire qui travaille un temps réglé à chaque pas, sur les workers) | **heure d'affichage** de chaque image (`present.latency.read`) : intervalle entre images affichées (médiane, 95e et 99e centiles, maximum), images manquées et leur retard, erreur d'animation, temps GPU par image, attente du GPU par image ; **paires de charges** : chaque charge à 0, à une moitié de période, au-delà d'une période (`test_scenes.cadence.load_fractions_permille`, la période étant **lue** sur l'écran) ; à côté, une partie avec `present.late_start.mode = off`, publiée comme une mesure de ce que gagne le départ tardif | **régularité sous charge**, jugée par la règle de **C-6** (écart-type < 0,5 ms ; 1 % les plus lents ≥ 90 % du moyen) pour les paires qui tiennent dans la période : une paire tient quand la plus grande des deux charges, plus le temps d'image de base (médiane de la partie sans charge), est sous la période lue ; pour les autres paires, la règle de LAT-F16 : aucune image affichée plus d'une fois sans être comptée et dite ; l'attente du GPU sous charge GPU : **à mesurer d'abord** | `jitter_load` : la charge processeur prend, à chaque pas, une durée tirée de la graine entre 0 et `test_scenes.mutant.jitter_max_permille` de la période lue (défaut : au-delà d'une période) ; des images manquent, la preuve vire au rouge. `present.late_start.mode = off` n'est **pas** un mutant : rien ne garantit qu'il casse la régularité (il touche d'abord la latence) | **`mires-L6`**, après `presentation-L3` (marqueurs ; il amène `gpu-L7`) et `mires-L5` | `present` (rythme, départ tardif), `frame` (pipelining), `gpu` (soumission) ; puis tout le rendu |
| **`latency`** | celle du protocole de `bench/latence` ([présentation](011-presentation-sommaire-et-validation.md) §12, pas 2) : `examples/p2-fenetre` à partir d'`exemple-L2`, la bande panoramique tournée par la souris ; inscrite par référence | latence mesurée par le moteur, décomposée (marqueurs, heure d'affichage) | **C-7** : médiane ≤ 1,5 T et p99 ≤ 2,5 T, une image en vol, à la cadence de l'écran ; les autres cas du protocole se publient sans seuil (règle 05) ; C-7 est publié par `bench/latence` | `late_read` : la caméra lue `test_scenes.mutant.latency_hold_images` images plus tard que ce que fait le moteur (défaut : 3, au-delà de 2,5 T par construction) ; médiane et p99 passent leurs seuils, la preuve vire au rouge. Par le crochet d'essai de marque `test` de la présentation, `present.test.camera_hold.set` (exigence **E-PRS-1**, texte exact au fichier [009](009-mires-exigences-aux-autres-specs.md), bloquante pour `mires-L7`) ; aucun réglage ne la garantit rouge : deux images en vol n'ont pas de seuil (règle 05), et `present.late_latch.mode = off` n'ajoute pas à coup sûr plus d'une période | **`mires-L7`**, après `bancs-L1` (qui suit `exemple-L2`) et le crochet d'essai | `present`, `input`, `frame` |
| **`scale-render`** | un objet, puis 10³ à 10⁶ instances de 1 à 10⁴ maillages distincts ; une vue vide ; des écrans du quart à l'écran entier ; des lumières de 8 à 4 096 ; des distances | comptes par passe : groupes, sommets, arguments indirects relus, objets retenus par le tri de visibilité ; au banc : temps GPU par passe et par image | **L-REPOS**, **L-VIDE**, **L-CONTENU** (contenu = ce qui est vu, les pixels, les lumières qui touchent la vue) ; au banc, **C-S1** sur le monde commun avec `bench/rendu-1m-instances` | `cull_off` : le tri de visibilité coupé (réglage du rendu) ; `reselect_always` : la sélection refaite à chaque image | P3, lot nommé par [renderer](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md) | `renderer`, `render_graph`, `lighting`, puis `virtual_geometry` (P10) |
| **`gpu-memory`** | l'appareil de la carte ouvert sans fenêtre (backend de référence en CI, puis le backend natif de la machine) ; la mire charge, d'après sa graine, des textures, des tampons et des tas de tailles prises dans `test_scenes.gpu_memory.sizes`, sous son propre compte et sous le compte d'un module d'essai, par paliers de `test_scenes.gpu_memory.counts` ressources ; elle les garde immobiles `test_scenes.idle.seconds` en temps simulé, retire la moitié, puis tout, et recommence `test_scenes.gpu_memory.cycles` fois | **par catégorie** (sorte : tampon, texture, tas ; et compte du module qui l'a demandée) : octets pris par le moteur et nombre de ressources, lus par `gpu.memory.status {by: account}`, `{by: kind}` et `gpu.resource.list` (`crates/t3dd_gpu/src/commands/memory.rs`) ; l'usage que dit l'API (`used_bytes`, quand elle le dit) est publié sans seuil | **quatre lois, sans nombre libre** : (1) **tout octet a sa catégorie** : la somme des catégories égale `taken_bytes`, exactement ; (2) **L-REPOS** : au repos, aucune catégorie ne bouge ; (3) **le retour** : après chaque retrait, chaque catégorie revient à sa valeur d'avant le chargement, à l'octet près, une fois les retraits de la carte finis ; après `cycles` tours, rien n'a grandi ; (4) **L-CONTENU** : octets d'une catégorie ≤ a · octets demandés + b, `b` lu à 0 ressource, `a` lu au plus petit palier, la loi jugée sur les autres (le surcoût d'alignement et de placement reste proportionnel). Au-delà de `test_scenes.gpu_memory.max_budget_share_permille` du budget lu, refus nommé avant de commencer | `leak_on_unload` : la mire garde une texture à chaque retrait ; la loi du retour vire au rouge. `churn_at_rest` : la mire crée et retire un tampon de transfert à chaque image au repos ; L-REPOS vire au rouge | **`mires-L8`**, après `mires-L3` et l'exigence E-GPU-4 | `gpu` (mémoire, retraits), puis chaque module qui prend de la mémoire de la carte (rendu, chargement en continu, textures virtuelles) |
| **`editor-cadence`** | l'éditeur en plein écran, la vue 3D qui tourne, les panneaux ouverts ; charge comme `cadence-under-load` | comme `cadence-under-load`, plus le coût de l'interface par image | régularité jugée par la règle de C-6 ; C-5 au repos de l'éditeur | `jitter_load` (comme `cadence-under-load`) ; `redraw_always` pour le repos | P3b, lot nommé par [éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md) | `editor`, `ui` |

**Pourquoi `gpu-memory`.** L'app de référence suit la mémoire de la carte par catégorie (textures,
tampons, cibles de rendu…) dans ses statistiques et ses relevés de mémoire ; une dérive se voit si
quelqu'un regarde, mais rien n'échoue. Ici, quatre lois sans nombre libre jugent chaque catégorie à chaque
contrôle, sur toute machine : un octet sans catégorie, une catégorie qui bouge au repos, ou un octet qui
ne revient pas après un retrait mettent la mire au rouge. Les octets comptés sont ceux que le moteur prend
(`taken_bytes`), les mêmes sous Metal, Vulkan et Direct3D 12 ; l'usage que dit l'API varie d'une plateforme
à l'autre, il est seulement publié.

**Ce que les bancs existants couvrent déjà, et ce qui manque.** Les bancs écrits sont préparatoires
(`prep-ecs`, `prep-ordonnanceur`, `prep-frame-attente`, `prep-memoire`…) : ils ont choisi des formes et
des bibliothèques **avant** le code, ils ne mesurent pas le moteur fusionné. Les bancs du moteur
annoncés par les designs validés (`bench/ordonnanceur`, `bench/ecs-scaling`, `bench/alloc-frame`,
`bench/scene-immobile-cpu`, `bench/frame-pipeline`, `bench/scene-immobile-gpu`, `bench/pacing`,
`bench/latence`, `bench/gpu-enregistrement`, `bench/gpu-soumission`) **ne sont pas encore écrits**
(annoncés par leurs designs ; `bench/README.md` en liste une partie, au 2026-12-02). Il manque donc aujourd'hui toute preuve du coût **au niveau
du moteur assemblé** : c'est ce que `idle-core` et `scale-core` apportent dès `mires-L1a`, en comptes,
à chaque contrôle ; les temps viennent ensuite par `bench/mires` et par les bancs de leurs designs.

### 3.6 La présentation réelle (Q-4) et le plein écran

- **Ce qui se lit** : les enregistrements complets de marqueurs d'image de [présentation](011-presentation-sommaire-et-validation.md) §3.14
  (heure d'affichage rapportée, ou estimée avec son drapeau, ou la raison de la perte ; départs ;
  temps GPU ; numéro de l'image), par l'appel qu'enveloppe `present.latency.read`, **hors de l'image**,
  à la fin de la fenêtre de mesure. Aucune lecture pendant la mesure (R5).
- **Une heure estimée n'est pas une heure** : la part des heures estimées est publiée ; au-delà de la
  part admise (réglage, défaut 0 sous Metal avec `gpu.metal.presented_times = keep`, comme le protocole
  de `bench/latence`), la partie est refusée par son nom.
- **Plein écran** : une mire qui chronomètre ouvre sa fenêtre en plein écran sur l'écran choisi, par
  `window.set` (`mode`, [présentation](011-presentation-sommaire-et-validation.md) §9), à la définition **lue** de l'écran (sur la machine de
  mesure du moment, environ 4112 × 2658 pixels, exemple de ce que la règle donne, jamais une valeur
  supposée), cadence **lue** (fréquence variable dite). **Le plein écran qui compte est le plein écran
  sans bord** (`borderless` de [présentation](011-presentation-sommaire-et-validation.md), réglage `test_scenes.fullscreen_mode`) : il garde le
  mode de l'écran et sa cadence, donc mesure ce que voit la personne qui travaille : c'est la lecture
  que ce design fait de la règle de DEC-285 (4) ; le plein
  écran **exclusif** (`exclusive`) change le mode de l'écran, donc sa cadence ([présentation](011-presentation-sommaire-et-validation.md) §3.8) :
  il se joue en régime nommé, et son rapport le dit. Une partie en fenêtre reste possible
  (`test_scenes.display = window`), et son rapport dit « plein écran : non » : elle ne publie jamais un
  chiffre de cadence comme celui du moteur.
- **Machine pas au repos** : la charge de la machine est relevée avant et après par `bench/shared` ; au-delà
  de son seuil, la partie est dite « machine pas au repos » (DEC-103) et ne tranche rien.

