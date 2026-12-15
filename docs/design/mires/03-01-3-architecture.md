# mires — 3. Architecture … 3.13 Table des chemins (DEC-142, DEC-148)
Index : [mires.md](../mires.md)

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
| R7 | **Un système de l'image se code contre sa mire.** Le design du système nomme sa mire et le lot qui l'écrit (le premier lot du système, ou un lot juste avant) ; aucun lot qui touche ce système ne fusionne avec sa mire rouge. Pour les systèmes de P2 déjà en cours, ce design dit au §14 quelle mire arrive après quel lot, et demande au plan l'ordre qui en découle (§15). |
| R8 | **Une mire ne vit jamais dans un jeu livré** (DEC-101) : son module porte la marque `development` par défaut, au plus `test` ; jamais en sortie « production ». |
| R9 | **Rien ne traîne** (DEC-131) : une partie verte ne garde que ses nombres ; une partie rouge garde ses images fautives jusqu'au rapport, puis elles s'effacent. |

### 3.2 Le contrat d'une mire

Une mire est une **description fixe** (des données, compilées) et **un constructeur de monde**.

| Champ | Ce qu'il dit | Règle |
|-------|--------------|-------|
| nom | stable, minuscules à tirets (`idle-core`) | jamais réemployé pour une autre scène |
| famille | `optimisation`, `motion`, `ghosting`, `direct_light`, `indirect_light`, `reflections`, `shadows`, `object_detail`, `world_detail`, `flicker`, `transparency` | une par phénomène |
| « montre » et « bonne image » | deux phrases courtes chacune, en anglais (texte de l'image) ; « montre » dit aussi ce que la mire **ne** couvre **pas** là où on le croirait | affichées en mode regarder : sur l'image quand le moteur sait y écrire du texte (demande au §15), avant cela dans le titre de la fenêtre et au journal |
| constructeur | une fonction pure de la graine et de la charge, qui peuple un monde de l'ECS : entités, composants, lumières, matières par code ; aucun fichier | même graine, même charge : même monde, octet pour octet |
| mouvements | fonctions pures du temps simulé (caméra, objets), qui finissent sur une pose ; une tournée de stations pour les mires lourdes | lus par un système ordinaire de la mire, jamais par le temps réel |
| horloge | `lockstep` de `frame.md` pour une preuve d'image ou de compte (la sortie est une fonction pure du numéro d'image) ; `as_fast_as_possible` pour un compte en temps simulé ; `realtime` pour une mire qui chronomètre | dit en première ligne du rapport |
| régimes | `proof` (petite définition fixe, hors écran) ; `screen` (plein écran sans bord, définition et cadence de l'écran lues ; plein écran exclusif en régime nommé, §3.6) ; `named` (une définition nommée, pour comparer deux machines) ; vitesses (une liste) ; plafonds de cadence (une liste) ; résolution dynamique en plein mouvement (oui ou non, et sa plage) | chaque valeur est un réglage (§9) |
| niveaux de qualité | la liste des niveaux où la passe jugée a son chemin ; jamais `auto` | R3 |
| isolement | les passes coupées pendant la preuve, et pourquoi cela ne cache aucune rencontre jugée ; la mire « rue » de chaque famille ne coupe rien | coupées par commande (`render-graph.md`, demande §15) |
| mesures | les sortes de mesure (§3.4) | — |
| preuves | une ou plusieurs règles, chacune avec la source de son seuil (R2) | — |
| mutants | au moins un : le défaut volontaire, sa forme (une valeur de réglage du système qui coupe l'optimisation jugée ; sinon un système de la mire elle-même ; sinon un crochet d'essai que le design du système déclare) | R1 |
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
| sa question | « ce phénomène est-il juste ? » | « combien coûte, sur cette machine ? » | « fait-on mieux qu'Unreal ? » |
| son monde | fait par du code, un phénomène | celui qu'il mesure ; **il prend le monde d'une mire quand il en existe un** (pas de second monde du même sujet) | reconstruite à l'identique dans Unreal 5.8 : des assets, une trajectoire, pas un monde par code |
| son verdict | vert ou rouge, avec un chiffre ; prouvé par un mutant | un résultat JSON publié, sa médiane et sa dispersion ; un seuil quand un critère en donne un | C-10 (plancher, cible), C-11 dès P3c |
| où il tourne | partout pour les comptes et les images (CI comprise, sur les backends logiciels) ; sur une vraie machine et son écran pour la cadence et la latence (chiffres publiés : la machine de mesure) | sur la machine de mesure seulement | sur la machine de mesure, avec Unreal |
| qui le lance | la commande `test_scenes.run` (une mire) ou `test_scenes.batch.run` (une série, §3.8), l'étape `mires` de `tools/check.sh`, ou le banc `bench/mires` (qui n'appelle que `test_scenes.batch.run`) | sa commande, un banc à la fois | sa commande |

Ce que cela donne sans doublon :

- **`bench/mires`** est le seul banc de ce design : un lanceur de `test_scenes.batch.run` sur la
  machine de mesure (verrou de la machine de `bench/shared`, première ligne du rapport, un JSON au
  format de `bench/shared`), qui publie les verdicts des mires et ce qui leur est propre : les
  exposants des lois d'échelle, et la **régularité sous charge** par paire de charges (une mesure à
  lui, jugée par la règle de C-6). **Il ne publie ni C-5, ni C-6, ni C-7** : ces critères restent aux
  bancs que leurs designs possèdent (`bench/scene-immobile-cpu` de `frame.md`,
  `bench/scene-immobile-gpu` de `gpu.md`, `bench/pacing` et `bench/latence` de `presentation.md`) ;
  deux bancs ne publient jamais le même critère.
- Ces bancs, encore à écrire, **jouent le monde de la mire du même sujet** au lieu d'en écrire un :
  `idle-core` et `idle-host` pour les scènes immobiles, le monde de `cadence-under-load` sans charge
  pour `bench/pacing`, en gardant chacun ses cas (S1 à S4 de `bench/scene-immobile-cpu`, les cas de
  C-6 de `bench/pacing`). C'est une demande à leurs designs (§15), pas une modification. De même pour
  les bancs du premier éditeur annoncés par `bench/README.md` (`editeur-au-repos`, `editeur-vue-3d`,
  P3b) : ils jouent le monde d'`editor-cadence` (demande à `editeur.md`, §15).
- **`latency`** n'a pas de monde à elle : c'est la scène du protocole de `bench/latence`
  (`presentation.md` §12, pas 2), c'est-à-dire `examples/p2-fenetre` à partir d'`exemple-L2` (la bande
  panoramique tournée par la souris), inscrite au catalogue par référence avec son défaut volontaire
  (§3.5). Le catalogue dit où elle vit et ce qui la juge (C-7) ; C-7 est publié par `bench/latence`.
- **C-4** reste à `bench/ecs-scaling` (`ecs.md`, `ecs-L9`) : `scale-core` ne mesure pas l'accélération
  par worker, elle vérifie que les lignes reçues et publiées restent les mêmes quel que soit le
  nombre de workers ; les tâches lancées, elles, suivent le nombre de participants
  (`ordonnanceur.md` §3.7).
- **`scale-render`** et `bench/rendu-1m-instances` (C-S1) partagent un monde : celui de la mire,
  pris par le banc.
- **Les `cmp-*`** ne prennent aucune mire : leurs scènes doivent exister dans Unreal.

### 3.4 Les mesures

Toutes les mesures vivent **à un seul endroit**, le module `measure` de `t3dd_test_scenes` ; tout
banc ou design qui en a besoin le prend là (DEC-072), y compris le banc de calibration de T-RND-28.

#### 3.4.1 La bonne image (Q-1)

| Source de vérité | Pour quoi | Disponible |
|------------------|-----------|------------|
| **valeur calculée à la main** pour un monde simple : sphère grise dans une boîte aux murs uniformément lumineux (elle doit disparaître dans son mur), plan lambertien sous une lumière connue, inverse du carré d'une source ponctuelle sur un pixel, facteur de forme d'un mur coloré pour la teinte d'un rebond | conservation d'énergie, lumière directe, teinte d'un rebond, à une tolérance tirée de l'échantillonnage | dès P3 |
| **mode de référence du moteur** : échelle 1, N échantillons décalés accumulés, aucune histoire, aucun cache (ombres, lumière indirecte, pages recalculées à neuf), déterministe ; rendu **sur le même appareil** que la partie jugée | tout ce qui garde une histoire ou un cache, l'agrandissement, le scintillement | demandé à `renderer.md` et `upscaling.md` (P3) (§15) |
| **tracé de chemins de T-RND-18** | lumière indirecte, reflets, ombres douces | P3c (première forme), P10 |
| **le jumeau** : même mire, même mouvement, mêmes bruits, la signature de l'objet cachée jusqu'à l'arrêt | traînée d'une passe qui garde son histoire dans les boîtes de l'objet (lissage temporel, ombre de contact) | dès la passe |
| **le monde frais** : un monde construit directement à la pose lue, qui n'a jamais bougé, rendu par les mêmes passes | traînée d'une passe qui porte l'objet plus loin que ses boîtes (lumière indirecte, ombres en cache, reflets) | dès la passe |

Le rendu hors temps réel d'Unreal (DEC-075) n'est **pas** une vérité de mire : il juge C-11 aux
`cmp-*`.

#### 3.4.2 Le travail compté, et ses trois lois

Un compte est lu dans le moteur, par image ou par pas, par passe ou par système : lignes vues et blocs
parcourus par un système de l'ECS, lignes publiées vers le rendu, tâches lancées, soumissions,
groupes de calcul envoyés, sommets, arguments de dessin indirect relus, octets copiés, pages
d'ombre redessinées, réveils, allocations. Chaque compte manquant est une demande à son design (§15).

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
| **part qui scintille** | sur une vue immobile, la part des pixels qui varient d'une image à l'autre de plus d'un écart pris dans une liste réglée, en millièmes de l'étendue de la sortie ; l'écart se ramène aux pas de quantification de la sortie **lue** (255 pas en sortie 8 bits, 1 023 en 10 bits) | notion du moteur web (classe 3) ; nos niveaux par réglage |
| **saut d'un niveau de détail** | la différence entre deux images consécutives d'un objet qui change de niveau, moins celle que donnerait le mouvement seul (même paire d'images, niveau gelé) | proposition de l'étude (EX-10) |
| **stabilité de C-11** | celle qu'arrêtera `image-finale.md` (O-18) ; d'ici là, la part qui scintille | O-18 |

Toute image se relit **hors de l'image** : par l'anneau de lecture de `gpu.md` (aucune attente), puis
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
  décision du mainteneur qui l'accorde (dans ce dépôt, une ligne de `docs/plan/decisions.md`) et la
  raison, porte la classe `destroy` (elle retire une promesse) et passe donc par la confirmation d'une
  personne que `commandes.md` (§3.9.2) impose par défaut sur toute surface d'agent ; elle garde la
  version d'avant (`backup.restore`). Elle écrit le fichier par un travail de fond, qui reçoit
  `JobCtx::replace_files`, offert au travail d'une commande marquée destructrice (`commandes.md`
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
  `shaders-et-pipelines.md` validé) est fusionné ; avant, et pour les mires sans carte graphique,
  « sans objet » ;
- **la validation GPU** : `gpu.validate.status` sans erreur, dès que `gpu-L5` (le vérificateur, qui
  porte les commandes `gpu.validate.*`) est fusionné ; avant, et sans carte graphique, « sans objet » ;
- **D12** : rejouée avec l'origine déplacée (`test_scenes.origin_offset_m`, par exemple à un million de
  mètres), le résultat doit rester celui de l'origine : les mêmes comptes dès `mires-L3` ; la même
  image, sous le plancher A/A (rendu relatif à la caméra exact loin de l'origine, `frame.md`), dès la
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
| **`idle-core`** | un monde de l'ECS de taille réglée (`test_scenes.idle.world_size`, défaut lu sur le matériel, §9), dans plusieurs archétypes, aucune entrée, aucun mouvement. En `mires-L1a` : le monde, l'ordonnanceur et le conducteur seuls, en essai d'intégration sur les crates fusionnées, sans façade ; avec les modules du cœur au banc (`mires-L4`, après `core-L7b`). Horloge `as_fast_as_possible` sur une durée simulée réglée (`test_scenes.idle.seconds`, défaut 60 s) : une commande datée sur le pas de la fin termine la partie (la piste endormie y saute, `frame.md` §3.11), et le pas qu'elle réveille est exclu du compte ; puis `realtime` au banc | **comptes qui existent aujourd'hui** (`mires-L1a`) : pas joués et pas sautés endormis, images, réveils du conducteur (`frame.status`, `t3dd_frame`) ; tâches lancées (`task.status`, compteurs de `t3dd_tasks`) ; allocations (l'allocateur qui compte de `t3dd_alloc`) ; **comptes demandés** (`mires-L1b`) : exécutions et lignes vues par système (statistiques de nœud, demande à `ecs.md`, §15) ; **au banc seulement** : réveils du processus et temps processeur par seconde | **C-5 côté processeur**, seuils de `frame.md` §3.10 (pas, images, allocations, piste endormie : 0 ; réveils ≤ 1 par seconde ; ≤ 1 ms de processeur par seconde sur la machine de mesure) | `idle_writer` : un système de la mire déclaré `always`, qui écrit par tranche brute (`write_all`) : il tourne à chaque passage, marque ses blocs et garde la piste éveillée (`ecs.md` §3.6) ; des pas sont joués, la preuve vire au rouge. `idle_timer` : une échéance (`WakeAt`) que la mire repose tous les `test_scenes.mutant.timer_period_steps` pas ; la piste se réveille, la preuve vire au rouge | **`mires-L1a`**, dès la validation (comptes qui existent) ; **`mires-L1b`** (comptes par système) ; **`mires-L4`** au banc (réveils, temps) | `ecs`, `ordonnanceur`, `frame`, et tout module du cœur qui s'ajoute |
| **`scale-core`** | deux séries (§3.4.2). **Série du monde** : des mondes de `test_scenes.scaling.sizes` entités (défaut 10³ à 10⁶), dont `test_scenes.scaling.movers` bougent (défaut 1 000). **Série du contenu** : un monde de `test_scenes.scaling.content_world_size` entités, dont bougent tour à tour les nombres de `test_scenes.scaling.mover_counts` (défaut 0, 10, 100, 1 000, 10 000). Deux formes : les mobiles dans leur propre archétype ; les mobiles éparpillés parmi les immobiles, leur position suivie ligne par ligne (`tracking = rows`). Un système de mouvement de la mire écrit par tranche suivie ; un système lecteur de la mire lit par `for_each_changed` (le lecteur aval jugé) ; la publication vers le rendu est celle du conducteur | **comptes par pas, qui existent aujourd'hui** (`mires-L1a`) : lignes que le lecteur de la mire reçoit (comptées par lui), tâches lancées, allocations ; les lignes reçues et publiées à 1, 2… workers jusqu'au nombre que l'ordonnanceur donne à l'image ; lignes publiées vers le rendu, sur les voies de publication de l'emplacement de frame (`t3dd_frame::publish`) **si elles se lisent depuis un essai d'une autre crate** (vérifié à l'ouverture du lot ; sinon ce compte passe à `mires-L1b`, avec la demande à `frame.md`, §15) ; **comptes demandés** (`mires-L1b`) : blocs lus et blocs sautés sur leur marque, lignes lues, par système (statistiques de nœud, `ecs.md`) ; **au banc** : temps par pas, et l'exposant ajusté sur les décades | **L-CONTENU**, contenu = mobiles. Série du contenu : lignes reçues et publiées ≤ a · mobiles + b, `b` lu à 0 mobile (0 : L-REPOS), `a` lu à 10, la loi jugée à 100, 1 000 et 10 000. Série du monde : lignes reçues et lignes publiées égales à celles du plus petit monde, exactement ; les tâches lancées sont publiées à nombre de workers fixé, sans seuil : un système sur changement reçoit ses plages dès qu'un type lu a bougé (`ecs.md` §3.6), son plan couvre tous les blocs des archétypes qu'il lit (`QueryState::plan`, `crates/t3dd_ecs/src/query/state.rs`), et le découpage en lots suit le nombre de participants (`ordonnanceur.md` §3.7) ; aucun design ne leur promet de loi, elles ne sont donc jamais jugées ici. Forme éparpillée (`mires-L1b`) : blocs lus = les blocs qui contiennent un mobile (lus sur la place des entités dans le monde), **aucune ligne lue** dans un autre bloc ; la seule lecture qui suit la taille du monde est une marque par bloc (N ÷ lignes par bloc, lues dans le monde). Workers : mêmes lignes reçues et publiées à tout nombre de workers (D2). Allocations : 0 (C-2) | `scan_all` : le lecteur de la mire lit toutes les lignes (`for_each` au lieu de `for_each_changed`) ; les lignes reçues suivent la taille du monde, la série du monde vire au rouge (et, en `mires-L1b`, les lignes lues dans les blocs inchangés) | **`mires-L1a`** (comptes qui existent) ; **`mires-L1b`** (blocs et lignes lues) ; **`mires-L4`** (temps et exposants) | `ecs` (détection de changement), `frame` (publication bornée aux entités qui ont bougé), `ordonnanceur` (découpage en lots) |
| **`idle-host`** | l'hôte complet (façade, `gpu`, `window`, `present`), fenêtre ouverte, image d'essai affichée, rien ne bouge ; puis la même avec la présentation à la cadence de l'écran | **comptes** (`mires-L5`) : images (`frame.status`) ; images rendues et présentées (`present.status` : leur différence donne les présentations sans image neuve) ; soumissions, réveils du fil de veille et réveils du fil de présentation (comptes demandés à `gpu.md` et à `presentation.md`, §15 ; tant qu'ils manquent, au banc seulement) ; **au banc** (`mires-L6`) : temps GPU par seconde (`gpu.timing.get`, qui arrive avec `gpu-L7`) et réveils par seconde | **C-5 côté GPU et présentation**, seuils de `gpu.md` (DEC-241 : sans redessin 0 soumission, 0 réveil, 0 µs de GPU ; avec redessin, au plus une soumission par image présentée et un temps GPU ≤ 2 % de la période) et de `presentation.md` (0 présentation, 0 réveil sauf les exceptions de la table « Les réveils au repos » de son §6) | `redraw_always` : la mire demande une image à chaque battement de l'écran ; des soumissions et des présentations apparaissent sans changement, la preuve vire au rouge | **`mires-L5`** en comptes, après `mires-L3` et `exemple-L1` ; **`mires-L6`** au banc | `gpu`, `present`, `window`, puis chaque passe du rendu ; `presentation-L2` est prié de ne fusionner qu'avec elle verte (§14, §15) |
| **`cadence-under-load`** | plein écran sans bord (§3.6), une barre claire traverse à vitesse constante (`test_scenes.cadence.bar_screens_per_second`) une règle de tics espacés du chemin d'une période ; sa place est une fonction pure du temps simulé : une image en retard se voit comme un pas plus long ; deux charges réglables : **charge GPU** (avant le premier programme de calcul : des copies d'une image à la définition de l'écran lue, par l'encodeur de copie, `gpu.md` §3.10, leur nombre étalonné au début de la partie sur le temps GPU lu pour atteindre la fraction visée, borné par `test_scenes.cadence.gpu_copies_max` ; après P3 : un noyau de calcul de durée réglée, demandé à `shaders-et-pipelines.md`, §15) et **charge processeur** (un système de la mire qui travaille un temps réglé à chaque pas, sur les workers) | **heure d'affichage** de chaque image (`present.latency.read`) : intervalle entre images affichées (médiane, 95e et 99e centiles, maximum), images manquées et leur retard, erreur d'animation, temps GPU par image, attente du GPU par image ; **paires de charges** : chaque charge à 0, à une moitié de période, au-delà d'une période (`test_scenes.cadence.load_fractions_permille`, la période étant **lue** sur l'écran) ; à côté, une partie avec `present.late_start.mode = off`, publiée comme une mesure de ce que gagne le départ tardif | **régularité sous charge**, jugée par la règle de **C-6** (écart-type < 0,5 ms ; 1 % les plus lents ≥ 90 % du moyen) pour les paires qui tiennent dans la période : une paire tient quand la plus grande des deux charges, plus le temps d'image de base (médiane de la partie sans charge), est sous la période lue ; pour les autres paires, la règle de LAT-F16 : aucune image affichée plus d'une fois sans être comptée et dite ; l'attente du GPU sous charge GPU : **à mesurer d'abord** | `jitter_load` : la charge processeur prend, à chaque pas, une durée tirée de la graine entre 0 et `test_scenes.mutant.jitter_max_permille` de la période lue (défaut : au-delà d'une période) ; des images manquent, la preuve vire au rouge. `present.late_start.mode = off` n'est **pas** un mutant : rien ne garantit qu'il casse la régularité (il touche d'abord la latence) | **`mires-L6`**, après `presentation-L3` (marqueurs ; il amène `gpu-L7`) et `mires-L5` | `present` (rythme, départ tardif), `frame` (pipelining), `gpu` (soumission) ; puis tout le rendu |
| **`latency`** | celle du protocole de `bench/latence` (`presentation.md` §12, pas 2) : `examples/p2-fenetre` à partir d'`exemple-L2`, la bande panoramique tournée par la souris ; inscrite par référence | latence mesurée par le moteur, décomposée (marqueurs, heure d'affichage) | **C-7** : médiane ≤ 1,5 T et p99 ≤ 2,5 T, une image en vol, à la cadence de l'écran ; les autres cas du protocole se publient sans seuil (règle 05) ; C-7 est publié par `bench/latence` | `late_read` : la caméra lue `test_scenes.mutant.latency_hold_images` images plus tard que ce que fait le moteur (défaut : 3, au-delà de 2,5 T par construction) ; médiane et p99 passent leurs seuils, la preuve vire au rouge. Par un crochet d'essai de marque `test`, demandé à `presentation.md` (§15) ; aucun réglage ne la garantit rouge : deux images en vol n'ont pas de seuil (règle 05), et `present.late_latch.mode = off` n'ajoute pas à coup sûr plus d'une période | **`mires-L7`**, après `bancs-L1` (qui suit `exemple-L2`) et le crochet d'essai | `present`, `input`, `frame` |
| **`scale-render`** | un objet, puis 10³ à 10⁶ instances de 1 à 10⁴ maillages distincts ; une vue vide ; des écrans du quart à l'écran entier ; des lumières de 8 à 4 096 ; des distances | comptes par passe : groupes, sommets, arguments indirects relus, objets retenus par le tri de visibilité ; au banc : temps GPU par passe et par image | **L-REPOS**, **L-VIDE**, **L-CONTENU** (contenu = ce qui est vu, les pixels, les lumières qui touchent la vue) ; au banc, **C-S1** sur le monde commun avec `bench/rendu-1m-instances` | `cull_off` : le tri de visibilité coupé (réglage du rendu) ; `reselect_always` : la sélection refaite à chaque image | P3, lot nommé par `renderer.md` | `renderer`, `render_graph`, `lighting`, puis `virtual_geometry` (P10) |
| **`editor-cadence`** | l'éditeur en plein écran, la vue 3D qui tourne, les panneaux ouverts ; charge comme `cadence-under-load` | comme `cadence-under-load`, plus le coût de l'interface par image | régularité jugée par la règle de C-6 ; C-5 au repos de l'éditeur | `jitter_load` (comme `cadence-under-load`) ; `redraw_always` pour le repos | P3b, lot nommé par `editeur.md` | `editor`, `ui` |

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

- **Ce qui se lit** : les enregistrements complets de marqueurs d'image de `presentation.md` §3.14
  (heure d'affichage rapportée, ou estimée avec son drapeau, ou la raison de la perte ; départs ;
  temps GPU ; numéro de l'image), par l'appel qu'enveloppe `present.latency.read`, **hors de l'image**,
  à la fin de la fenêtre de mesure. Aucune lecture pendant la mesure (R5).
- **Une heure estimée n'est pas une heure** : la part des heures estimées est publiée ; au-delà de la
  part admise (réglage, défaut 0 sous Metal avec `gpu.metal.presented_times = keep`, comme le protocole
  de `bench/latence`), la partie est refusée par son nom.
- **Plein écran** : une mire qui chronomètre ouvre sa fenêtre en plein écran sur l'écran choisi, par
  `window.set` (`mode`, `presentation.md` §9), à la définition **lue** de l'écran (sur la machine de
  mesure du moment, environ 4112 × 2658 pixels, exemple de ce que la règle donne, jamais une valeur
  supposée), cadence **lue** (fréquence variable dite). **Le plein écran qui compte est le plein écran
  sans bord** (`borderless` de `presentation.md`, réglage `test_scenes.fullscreen_mode`) : il garde le
  mode de l'écran et sa cadence, donc mesure ce que voit la personne qui travaille : c'est la lecture
  que ce design fait de la règle de DEC-285 (4) ; le plein
  écran **exclusif** (`exclusive`) change le mode de l'écran, donc sa cadence (`presentation.md` §3.8) :
  il se joue en régime nommé, et son rapport le dit. Une partie en fenêtre reste possible
  (`test_scenes.display = window`), et son rapport dit « plein écran : non » : elle ne publie jamais un
  chiffre de cadence comme celui du moteur.
- **Machine pas au repos** : la charge de la machine est relevée avant et après par `bench/shared` ; au-delà
  de son seuil, la partie est dite « machine pas au repos » (DEC-103) et ne tranche rien.

### 3.7 Les familles de l'image : le cadre, le tableau complet

Chaque mire de l'image se **détaille dans le design de son système** (R7). Ce tableau fixe sa forme,
sa mesure, la source de son seuil, son chantier et le design qui nomme son lot.

| Mire | Scène (esquisse) | Ce qu'on mesure, par quoi | Seuil | Chantier, design qui nomme le lot | Se code contre elle |
|------|------------------|---------------------------|-------|-----------------------------------|---------------------|
| `motion-reprojection` | un mobile coloré traverse une pièce neutre à 0,25, 1, 4 et 16 fois la vitesse normale (de moins d'un pixel par image à plus que l'objet) ; la caméra tourne avec un pilier devant ; un saut de caméra que le moteur ne doit **pas** lire comme une coupure ; une vraie coupure | résidu de traînée (jumeau), mémoire d'une découverte à k images, retard de pose d'un objet transmis de la simulation à l'image, en images | résidu admis (R4) ; retard de pose : la valeur que `frame.md` énonce (D mesuré) ; reste **à mesurer d'abord** | P3, `upscaling.md` (lot de l'étage 1) | `upscale`, vecteurs de mouvement de `renderer` |
| `ghost-resolve`, `ghost-contact-shadow` | un objet porteur d'une signature (une teinte, une obscurité) glisse puis s'arrête dans une pièce sans couleur ; isolement : seule la passe jugée garde une histoire | résidu de traînée contre le jumeau, à plusieurs plafonds de cadence et avec la résolution qui varie en plein mouvement | résidu admis (R4) ; images pour suivre et images d'oubli : **déclarées par la passe** | P3 (`upscaling.md`), P3c (`ombres.md`) | `upscale`, `shadows` |
| `ghost-indirect`, `ghost-shadow-cache`, `ghost-reflection`, `ghost-fog` | même forme, la signature portée au-delà des boîtes de l'objet (une teinte sur le sol, une ombre en cache, un reflet, un rayon dans le brouillard) | résidu contre le **monde frais**, sur les pixels où la vérité est lisse | résidu admis (R4) | P3c : `lumiere-indirecte.md`, `ombres.md`, `ciel-et-atmosphere.md` ; P10 : `illumination-globale.md`, `ombres-virtuelles.md` | `indirect`, `shadows`, `sky`, puis `gi`, `virtual_shadows` |
| `ghost-street` | une voiture de blocs roule dans une rue au soleil, un bâtiment la met à l'ombre la moitié du chemin, un mur clair prend sa teinte ; **aucun isolement** | résidus de toutes les passes ensemble | les seuils des mires isolées, aucun nouveau | P3c, `image-finale.md` | toute l'image |
| `direct-light` | une salle noire, des lumières de portée minuscule à énorme, rectangles, motifs, couleurs qui se mêlent au blanc ; quatre plaques du miroir au mat sous quatre sources de tailles diverses ; le **four** : sphères du miroir au mat dans une boîte aux murs lumineux | distance FLIP contre la valeur à la main (four) et contre le mode de référence ; énergie perdue ou créée ; forme d'un reflet de source jamais écrêtée ; comptes de la grille de lumières (L-CONTENU : travail ≤ a · lumières qui touchent la vue + b) | four : la sphère disparaît dans son mur à la tolérance de l'échantillonnage ; le reste **à mesurer d'abord** | P3, `eclairage.md` (T-RND-21, T-RND-28) | `lighting`, `material` |
| `indirect-light` | pièce blanche aux murs rouge et vert, colonne qui glisse ; panneaux colorés au soleil ; pièces scellées (murs plus minces qu'une cellule, porte entrouverte, pièce éclairée par une perle) ; couloir en S à deux rebonds ; grand mur blanc sous lumière faible | teinte d'un pixel contre la valeur à la main (facteur de forme × albédo × lumière) puis contre le tracé de chemins ; fuite dans la pièce noire ; retard de la teinte qui suit un mobile, en images ; bruit sur le mur blanc (part qui scintille) | teinte : tolérance de la valeur à la main ; fuite : 0 au-dessus du plancher A/A ; retard : celui que la passe déclare (LUM-F14) ; le reste à mesurer | P3c, `lumiere-indirecte.md` ; P10, `illumination-globale.md` | `indirect`, puis `gi` |
| `reflections` | un hall fermé : ce qui sort de l'écran (colonnes, anneaux), ce qui est caché derrière un pilier mais visible dans un miroir, le dessous jamais vu d'un bloc, bandes de métal de rugosité 0 à 1, miroir face à miroir, réflecteurs courbes, lointain | distance FLIP contre le tracé de chemins ; un reflet présent quand son objet est hors de l'écran ; élargissement avec la rugosité et la distance | à mesurer d'abord ; « présent hors écran » : une loi (un masque qui doit être non vide) | P3c, `lumiere-indirecte.md` ; P10, `illumination-globale.md` | `indirect`, `gi` |
| `shadows` | une cour d'un kilomètre sous un soleil à 10° : fils, grillages, tiges de 2 cm à 2 mm, feuilles ; contacts au pied de colonnes ; terminateur, acné, ombres détachées ; mobiles sur sol immobile ; pénombre d'une lumière rectangle ; charge de 4 à 48 lumières qui projettent | distance FLIP contre le tracé de chemins sur un masque ; trous et tirets (comptes de pixels) ; pages redessinées par image (L-REPOS sur le sol immobile, L-CONTENU : pages ≤ a · pages traversées par les mobiles + b) | à mesurer d'abord ; pages : les lois | P3c, `ombres.md` ; P10, `ombres-virtuelles.md` | `shadows`, `virtual_shadows` |
| `object-detail` | une avenue de 31 arrêts de 2 m à 5 km portant les mêmes objets ; une nappe ondulée et une sphère de bruit (fissures) ; un nœud qui tourne et dont la caméra s'approche et s'éloigne (sauts) ; arêtes vives à deux matières (coutures) ; arbre de feuilles libres, brindilles, parois de 1 cm (minces) ; une sphère posée en 8 000 instances ; le niveau choisi loin, **gelé**, regardé de près | saut d'un niveau (§3.4.3) ; trous (pixels du fond vus à travers une surface fermée) ; couverture de ce qui est mince ; allers-retours d'un niveau à l'autre sur une caméra immobile (SCN-F10) ; comptes de groupes et de triangles ; le gel : l'objet gelé doit **paraître grossier** de près (la preuve que le gel marche) | trous : 0 ; allers-retours sur caméra immobile : 0 ; saut : à mesurer d'abord | P3, `renderer.md` ; P4, `assets.md` (fabrication des niveaux) ; P10, `geometrie-virtualisee.md` | `renderer`, `geometry`, `cook`, puis `virtual_geometry` |
| `world-detail` | un quartier de plusieurs kilomètres, chaque cellule d'une couleur forte (une cellule manquante ou un mauvais remplaçant se voit), coutures qui traversent les bordures, intérieurs éclairés derrière des fenêtres, choses fines qu'un remplaçant perd d'abord, une conduite rapide ; une carte de réglage au fond (barres, étoile) | saut à la bascule (même mesure que `object-detail`), cellules voulues non arrivées (compte), fuite de lumière par un intérieur fusionné, temps jusqu'à la première image complète, images d'attente pendant la conduite (aucun gel : WLD-F3) | trous à la bascule : 0 ; cellules en retard : un compte publié, son seuil à mesurer ; gel : la règle de C-6 tenue pendant la conduite | P6, `monde.md` ; P4, `io-et-streaming.md` | `world`, `streaming` |
| `texture-detail` | un sol et des murs à textures très fines vus de près puis de loin, une caméra qui file | pages floues en images après l'arrivée d'une vue (VTX-F6), balayages (comptes, VTX-F2), scintillement du choix de niveau (VTX-F13) | L-REPOS ; le reste à mesurer | P10, `texturing-virtuel.md` | `virtual_texture` |
| `fine-detail-flicker` | un mur de cartes d'essai plus fines qu'un pixel : étoile de secteurs, plaque de zone, barres dont le pas diminue, fils, perles brillantes sous un spot ; une voie de lignes à angle rasant (moiré) ; panoramique lent ; une coupure de caméra | part qui scintille au-dessus de n niveaux sur une vue immobile ; faux anneaux et franges contre le mode de référence ; ce qui revient juste après la coupure | à mesurer d'abord | P3, `upscaling.md` ; P3c, `image-finale.md` | `upscale`, `final_image` |
| `transparency` | piles de vitres, surfaces qui se croisent, verre dépoli, ombres colorées, une chose dans une autre | distance FLIP contre le mode de référence ; ordre juste par pixel | à mesurer d'abord | P3c, `image-finale.md` | `final_image` |

Ce tableau répond à la demande du mainteneur (« le mouvement, la lumière directe et indirecte, le
ghosting, les reflets, les ombres… bref tout », « LOD - HLOD - lumière indirecte ») ; les mires des
domaines qui n'y sont pas encore s'écrivent par les designs de leur chantier, sur ce contrat (demandes
au §15) : l'eau, le terrain et la végétation par `terrain.md` et `vegetation.md` (P6c) ; les particules
par `particules.md` (P6b) ; les personnages par `peau-et-yeux.md` et `cheveux-et-tissu.md` (P3d).

### 3.8 Comment elles se lancent

- **Par commande, partout** (règle n°3) : le module `test_scenes` inscrit ses commandes au registre ;
  elles se jouent depuis le terminal (`t3dd`), par MCP et par UTCP, comme toute commande (§9).
- **Deux modes, un seul monde** (EX-2) : `test_scenes.show` (regarder : la mire en boucle, joue le
  mouvement, tient l'arrêt un temps réglé, recommence ; les deux phrases affichées sur l'image quand le
  moteur sait y écrire du texte (demande au §15), au journal et dans le titre de la fenêtre avant ;
  charges, vitesse, isolement et passes se changent par commande) ; `test_scenes.run` (juger : une
  partie, son verdict, son rapport). `show` ne rend jamais de verdict (R1).
- **Une à la fois** : une partie qui chronomètre prend le verrou de la machine de `bench/shared`
  (`t3dd-bench.flock`) ; une partie de comptes ou d'images sur la machine de mesure le prend aussi (elle
  charge la carte) ; refus nommé `test_scenes.machine_locked` si un banc tient le verrou.
- **En série** : la commande **`test_scenes.batch.run`** (§9) joue une liste de mires dans l'hôte
  `t3dd-test-scenes`, **un processus neuf par mire** (le même programme, lancé pour une seule mire, lu
  par son lien : un plantage ne coûte qu'une mire, D11), dans l'ordre donné, **une d'abord puis au plus
  `test_scenes.batch.max`**, et **s'arrête à la première rouge** (sauf `keep_going`) ; chaque mire
  répétée `test_scenes.repeat` fois, la médiane retenue, une partie lente (au-delà de
  `test_scenes.slow_run_factor_permille` de la médiane) rejouée au plus `test_scenes.slow_run.replays`
  fois, puis nommée. `test_scenes.stop` arrête la série ; `test_scenes.status` dit où elle en est.
  **`bench/mires` n'est qu'un lanceur de `test_scenes.batch.run`** sur la machine de mesure (§3.3).
- **Au contrôle** : une étape nommée `mires` de `tools/check.sh` joue les preuves de comptes et
  d'images sur le backend de référence et, sur une machine qui a une carte, sur son backend natif
  (Metal sur la machine de mesure du moment) ; la CI la joue aux portes, sur ses backends logiciels
  (lavapipe, WARP, le backend de référence). Derrière l'étape, une commande `dev.*` (nom demandé à
  `workspace.md`, proposé : `dev.test_scenes.check`), qui appelle `test_scenes.batch.run` sur les mires
  de comptes et d'images. Elle ne tourne que nommée (comme `bench`), et l'agent qui conduit la nomme pour
  tout lot qui touche un système jugé (R7). Demande à `workspace.md` (§15).

### 3.9 Où elles vivent

| Chemin | Ce qu'il porte | Couche, sorte |
|--------|----------------|---------------|
| `crates/t3dd_test_scenes/` | le contrat (§3.2), le catalogue, le module `test_scenes` (commandes, réglages, résultats, seuils), les mesures (`measure` : comptes, FLIP, résidu, scintillement, saut, ancre, recensement, intervalles d'affichage), les mondes de la famille de l'optimisation, le programme hôte `crates/t3dd_test_scenes/src/bin/t3dd-test-scenes.rs` (la façade, les modules du cœur, `test_scenes`, fenêtre ou sans fenêtre) | couche 5 (outils) ; module au choix, `default-only-in = "development"` ; sa ligne de `tools/crates.tsv` (chantier P1, couche 5, ce design) est écrite par l'agent qui conduit à la validation, et `docs/architecture/crates.md` est refait par `dev.crate_map.generate` |
| `crates/t3dd_test_scenes/thresholds/<mire>/<chemin>.ron` | les seuils et les ancres, un fichier par chemin (backend, niveau, régime) | données relues ; jamais écrites par une partie rouge |
| `bench/mires/` | le banc qui joue les mires sur la machine de mesure (`bench-runner` de `bench/shared` : verrou, machine calme, un seul JSON) ; sa fiche selon `docs/gabarits/banc.md` | hors du workspace, comme les autres bancs |
| les crates de mires des familles de l'image (une par famille, ou par groupe de familles qui jugent les mêmes systèmes ; exemples de noms : `t3dd_test_scenes_motion`, `t3dd_test_scenes_lighting`, `t3dd_test_scenes_world`) | les mondes et les preuves des mires de la famille, sur le contrat de `t3dd_test_scenes` | créées par le design du chantier qui écrit la première mire de la famille, par amendement de `tools/crates.tsv`. **Règle** : une crate de mires ne dépend que des crates des systèmes qu'elle juge, jamais de tout le rendu ; une crate unique, ou une crate « image » qui couvrirait P3 et P3c, dépendrait de presque tout le rendu et se reconstruirait à chaque changement de chacun (D14). Comme `t3dd_test_scenes`, ce sont des modules de marque `development` (au plus `test`) : **jamais une dépendance d'un hôte livré** (DEC-101, §3.9 « Module au choix ») |

**Rien dans `bench/shared` n'est refait** : `bench/mires` s'en sert (verrou, conditions, bruit de DEC-103,
résultat). Le module `measure` n'en duplique rien : il mesure des images et des comptes, que
`bench/shared` ne mesure pas.

**Module au choix (DEC-101).** `test_scenes` est un module que le projet ne prend pas : il n'est pas
actif par défaut dans un nouveau projet ; il ne sert que les hôtes de développement (`t3dd-test-scenes`,
l'éditeur) ; sa marque est `development` par défaut, `test` au plus, pour mesurer sur un appareil cible
(un téléphone, une console) avec une sortie « test » ; **jamais `all`**, donc jamais dans une sortie
« production » (demande à `core.md` : une clé qui borne la marque d'un module, §15). Non pris, ses
commandes et réglages n'existent pas ; aucun composant d'un jeu ne le nomme. Pris mais éteint, il ne
coûte rien : aucun fil, aucune allocation, aucun système inscrit (essai `test_scenes_off_costs_nothing`).

### 3.10 Le rapport d'une partie

**Première ligne**, toujours, dans cet ordre : machine (modèle, processeur, carte graphique) · système et
version · écran (modèle, définition native, cadence lue, fréquence variable) · **plein écran : oui ou
non** · définition de rendu et de sortie · niveau de qualité (ou « sans objet ») · backend et chemin ·
horloge · profil de build (release, sans instrumentation, DEC-094) · les valeurs lues sur la machine (nombre de
workers, taille du monde au repos, mémoire permise) · commande exacte · commit · date.

Puis, par mire : verdict (vert, rouge, refusé et pourquoi) ; chaque mesure avec sa valeur, son seuil et
sa source, son plancher A/A, son écart entre parties ; les mutants joués et leur résultat ; « machine pas
au repos » s'il y a lieu. Le JSON suit le format de `bench/shared` ; le résultat d'une partie hors banc
se lit par `test_scenes.result.get`.

**Ce qui s'efface (DEC-131).** Une partie verte ne garde que ses nombres (le JSON). Une partie rouge garde
ses images fautives (la vérité, l'image jugée, la carte d'écart) sous `bench/resultats/brut/mires/`
(ignoré par git), le temps d'écrire le rapport ; `test_scenes.result.clear` les retire ensuite, et
l'agent qui conduit le fait à la fin de l'étape, sans attendre personne (la commande est `persist`,
accordée sans confirmation au lien local, §9). **Rien ne part sans copie** (`commandes.md` amendement 43
point 71). Le JSON et les images vont dans la réserve commune, qui garde `persist.backups_kept` versions
**par chemin**. Pour que cette réserve reste bornée (DEC-131), le JSON et les images d'une partie
s'écrivent à un chemin stable par mire et par chemin de rendu (`<test_scenes.output_dir>/<mire>/<chemin>/`,
sous des noms de fichier fixes), que la partie suivante de la même mire et du même chemin remplace (une
partie verte y retire, par `remove_files`, les images qu'une rouge d'avant y a laissées) : un
résultat remplacé par une nouvelle mesure s'efface ainsi, sa version d'avant gardée dans la réserve
bornée ; le JSON d'une série (`test_scenes.batch.run`) a de même un chemin stable
(`<test_scenes.output_dir>/batch.json`). L'essai à blanc de la commande liste ce qui part et sa taille.

### 3.11 L'éditeur : sa mire vient avec son design

*(Réécrit par l'accord du 2026-12-03, §15 : décision du mainteneur, questionnaire du 2026-12-03.)*
Le programme `examples/p2-apercu` n'est plus un aperçu jetable : il devient l'éditeur du moteur, reçoit
son design `editeur.md`, écrit d'après ce qui existe, et se fusionne dans `develop` par lots relus
(`docs/plan/P2-lots.md`, « L'éditeur »). Ce design ne lui écrit pas de mire à part : sa mire est
`editor-cadence` (§3.5), qui juge l'éditeur en plein écran, la vue 3D qui tourne (P3b), et dont le lot est
demandé à `editeur.md` (§15). Sa chute de cadence en plein écran (ETAT du 2026-12-02, 13 h 40) **reste un
défaut ouvert de l'éditeur**, mesuré par l'option de mesure en plein écran prévue par sa suite 34, à la
définition lue de l'écran où il tourne, et corrigé dans l'éditeur (DEC-080). Ce que ce design en garde :
**la règle du plein écran** devient celle de toute mire qui chronomètre (R5, §3.6), et la mire
`editor-cadence` juge l'éditeur dès qu'il a sa vue 3D (P3b).

### 3.12 Très petite et très grosse machine (DEC-105, DEC-141)

Rien n'est supposé : la définition et la cadence de l'écran, le nombre de workers, les backends présents
se **lisent**. Sur une très petite machine (deux cœurs, un écran à 60 Hz, une carte intégrée), les
preuves de comptes donnent les **mêmes** verdicts (un compte ne dépend pas de la vitesse) ; les mires qui
chronomètrent publient leurs chiffres pour cette machine seulement (DEC-148). Sur une très grosse (beaucoup
de cœurs, écran à 240 ou 480 Hz, plusieurs cartes), `scale-core` balaie les workers de 1 au nombre que
l'ordonnanceur donne à l'image, `cadence-under-load` suit la cadence lue (480 Hz compris), et une mire à
deux cartes reste **bloquée et dite** tant qu'aucune machine n'en a (B-GPU-10).

### 3.13 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| heure d'affichage réelle (`presentation.md` §3.14) | statistiques de DXGI | `present_timing` ; sinon fin de l'attente de présentation, dite estimée | heure de présentation du drawable | kit, non vérifié | — | heure estimée, drapeau, part publiée ; partie refusée au-delà de la part admise | Metal : à mesurer ici ; ailleurs conçu sans être mesuré |
| plein écran à la définition native | winit | winit (X11, Wayland), Android plein écran par l'activité | winit (AppKit) ; iOS toujours plein écran | kit | — | fenêtre à la taille de l'écran, dite « plein écran : non » | conçu ; à vérifier au lot `mires-L6` |
| relecture d'image sans attente | anneau de lecture de `gpu.md` | idem | idem | idem | backend de référence | — | conçu sans être mesuré |
| preuves sur backend logiciel | WARP (CI) | lavapipe (CI) | — | — | backend de référence (partout) | — | à vérifier en CI à la première porte |
| temps GPU par portée | horodatages de `gpu.md` (`gpu.timing.get`) | idem | idem | idem | — | sans temps GPU : la mire le dit et ne juge que l'heure d'affichage | conçu |

---

