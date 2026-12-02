# Design — Les mires du moteur

| | |
|---|---|
| **Chantier** | transverse (DEC-285) : la famille de l'optimisation part dès P1 et P2 ; les familles de l'image arrivent avec P3, P3c, P4, P6 et P10 |
| **Statut** | BROUILLON |
| **Date** | 2026-12-02 |
| **Specs d'entrée** | aucune spec propre (une mire n'est pas un système étudié) ; tient lieu d'entrée : `docs/regles/05-criteres-chiffres.md` et l'étude `docs/references/trillion3d-mires-et-niveaux-de-detail.md` ; specs des systèmes jugés : `upscaling-temporel.md`, `illumination-globale.md`, `ombres-virtuelles.md`, `geometrie-virtualisee.md`, `texturing-virtuel.md`, `monde.md`, `presentation-et-latence.md`, `renderer-scene-et-culling.md`, `renderer-shading-et-eclairage.md` |
| **Crates concernées** | `t3dd_test_scenes` (neuve, couche 5, outil) ; le banc `bench/mires` (neuf) ; plus tard, une crate de mires par famille de l'image, créée par le design de son chantier (§3.9) |
| **Designs dont celui-ci dépend** | `core.md` (modules, façade), `ecs.md`, `ordonnanceur.md`, `frame.md` (modes d'horloge, `frame.status`), `commandes.md` (registre, terminal, MCP, UTCP, marques `test` et `development`), `reglages.md`, `gpu.md` (compteurs, `gpu.timing.get`, lectures, backend de référence), `presentation.md` (marqueurs d'image, heure d'affichage, `bench/latence`, `bench/pacing`) |

---

## 0. En mots de tous les jours

**Ce qu'est une mire.** Une mire est une petite scène d'essai, fabriquée par le programme
lui-même (aucun fichier à charger), faite pour montrer **un seul** phénomène : une traînée
derrière un objet qui bouge, une ombre qui tremble, un objet qui « saute » quand il change de
niveau de détail, une image qui arrive en retard. On sait d'avance à quoi doit ressembler la
bonne image. La mire a deux usages :

- **on la regarde** : elle se joue à l'écran en boucle, avec deux phrases écrites sur l'image,
  « ce qu'elle montre » et « à quoi ressemble une bonne image » ;
- **elle juge** : elle mesure le phénomène et rend un verdict, vert ou rouge, avec un chiffre.
  Si le défaut revient un jour, elle vire au rouge. Et pour être sûr qu'elle sait voir le défaut,
  chaque mire a un **défaut volontaire** que l'on peut allumer : avec lui, elle doit virer au
  rouge ; sinon c'est la mire qui est fausse.

Chaque système du rendu se code **contre sa mire, dès son premier lot** : la mire existe avant
ou avec le système, et un lot ne fusionne pas tant que sa mire est rouge. On ne découvre plus une
lenteur ou un défaut d'image après coup.

**Trois façons de juger**, selon ce que l'on veut savoir :

1. **compter le travail** (combien d'objets parcourus, combien d'envois à la carte graphique,
   combien de réveils) : le compte est le même sur toutes les machines, il se vérifie à chaque
   contrôle, sans dépendre de la vitesse de la machine ;
2. **comparer des images** à une image juste, calculée à la main ou rendue par le moteur dans un
   mode de référence lent mais exact ;
3. **chronométrer sur le vrai écran**, en plein écran, à la vraie cadence de l'écran : la cadence,
   la régularité, le retard entre le geste et l'image. Cela ne se fait que sur la machine de
   mesure, une mesure à la fois.

**Les mires, et à partir de quand elles tournent.**

| La mire | Ce qu'elle montre | Ce qu'on mesure | À partir de quand |
|---------|-------------------|-----------------|-------------------|
| Repos du cœur | un monde où rien ne bouge | aucun calcul, aucun réveil, aucune mémoire prise | **dès la validation de ce design** (lot `mires-L1`) |
| Lois d'échelle du cœur | un monde de mille à un million d'objets dont mille seulement bougent | le travail suit ce qui bouge, jamais la taille du monde | **dès la validation** (`mires-L1`) |
| Repos d'une fenêtre | la fenêtre ouverte, rien ne bouge | aucune image refaite, aucun envoi à la carte | dès la première fenêtre (`exemple-L1`) |
| Cadence sous charge | une barre qui traverse une règle graduée, plein écran | images à l'heure, régularité, images perdues, sous charge de la carte et du processeur | dès la première fenêtre et ses marqueurs (`presentation-L3`) |
| Latence | une bande que la souris fait tourner | le temps entre le geste et l'image affichée | avec le banc `bench/latence` de la présentation (`bancs-L1`) |
| Lois d'échelle du rendu | d'un objet à un million, une vue vide, de petits et de grands écrans | le travail de la carte suit ce que l'on voit, pas le monde | P3 (le premier rendu) |
| Mouvement | un objet et la caméra qui bougent à quatre vitesses, une coupure de plan | aucune traînée, aucun bord déchiré | P3 |
| Images fantômes | un objet coloré qui glisse puis s'arrête, une mire par mémoire d'image | aucune couleur laissée là où l'objet n'est plus | P3 (lissage), P3c (lumière, ombres, reflets, brouillard) |
| Lumière directe | une salle à lumières de toutes tailles ; le « four » de matières | énergie conservée, reflets de lampes jamais écrêtés | P3 |
| Lumière indirecte | des pièces colorées, des pièces fermées, un couloir à deux rebonds | la bonne teinte, aucune fuite, aucun retard | P3c, puis P10 |
| Reflets | un hall à miroirs et métaux de toutes rugosités | un reflet ne disparaît pas quand l'objet sort de l'écran | P3c, puis P10 |
| Ombres | une cour au soleil bas, fils, grillages, objets qui bougent | ni trous, ni tremblements, ni fuites ; peu de pages refaites | P3c, puis P10 |
| Niveaux de détail d'un objet | une avenue d'objets de 2 m à 5 km | pas de saut visible, pas de trou, rien de fin qui disparaît | P3 et P4, puis P10 |
| Niveaux de détail du monde (« HLOD ») | un quartier de plusieurs kilomètres, une traversée rapide | pas de saut ni de trou à la bascule, tout arrive à temps | P6 |
| Scintillement | un mur de cartes d'essai plus fines qu'un pixel | la part des pixels qui scintillent sur une vue immobile | P3 |

**Ce qui tourne dès maintenant** (c'est la demande première : « optimisé dès le départ ») : le
repos du cœur et les lois d'échelle du cœur, sur ce qui est déjà fusionné (le monde d'objets,
l'ordonnanceur, la boucle de la simulation) ; et les outils de comparaison d'images, écrits
d'avance pour que le premier rendu ait ses mires le jour où il arrive. Ensuite, dès la première
fenêtre, la cadence en plein écran et le repos de la fenêtre.

**L'aperçu de l'éditeur** (le programme provisoire qui montre déjà une fenêtre) n'a **pas** de mire
ici : il ne fait pas partie du moteur, il sera retiré quand la vraie fenêtre arrivera, et une mire
doit durer plus longtemps que le code qu'elle juge. Sa chute de cadence en plein écran reste un
défaut ouvert, à corriger dans l'aperçu lui-même. La mire de la cadence de l'éditeur arrive avec
le vrai éditeur (P3b), en plein écran, sur le même modèle que « cadence sous charge ».

**Trois questions pour vous**, en fin de document (§13.4) : quand les mires peuvent occuper
votre machine et votre écran ; si chaque mire doit aussi être refaite dans Unreal pour comparer ;
qui peut relever un seuil.

---

## 1. Objectifs et non-objectifs

**Objectifs.**

1. Donner à tout le moteur **un seul contrat de mire** : un monde fait par du code et sa graine,
   la bonne image connue, ce qu'elle mesure, une preuve chiffrée qui passe ou échoue, le défaut
   volontaire qui la fait virer au rouge, le niveau de qualité nommé, la résolution, l'horloge, ce
   qui la rend reproductible (§3.2).
2. Dire **comment s'articulent** une mire, un banc de `bench/` et une scène de comparaison
   `cmp-*`, sans doublon (§3.3).
3. Dresser **la liste des mires, une par phénomène**, avec pour chacune la scène, la mesure, la
   source du seuil, le chantier et le lot où elle devient jouable, et le système qui se code contre
   elle (§3.5 à §3.7).
4. Écrire **en entier la famille de l'optimisation** (repos, cadence et temps d'image, latence, lois
   d'échelle) et ce qui en tourne dès maintenant (§3.5, §3.6, §14).
5. Dire **par quoi une mire connaît la bonne image** (Q-1) et **comment elle lit la présentation
   réelle** à l'écran sans navigateur (Q-4) (§3.4, §3.6).
6. Dire **comment elles se lancent, où elles vivent, ce qu'un rapport dit en première ligne, ce qui
   s'efface** (§3.8 à §3.10).

**Non-objectifs.**

- **Les détails de chaque mire de l'image** (la géométrie exacte de chaque scène, les poses, les
  cas) : ils s'écrivent dans le design du système jugé, qui nomme sa mire et son lot (§3.7, règle
  R7). Ce design donne leur cadre, leur mesure et leur place ; leurs scènes y sont **esquissées**
  et dites « à détailler » (§13.3).
- **La comparaison avec Unreal** : elle reste aux bancs `cmp-*` (C-10, C-11) ; une mire n'est pas
  une scène de comparaison (§3.3).
- **La mesure d'écart et de stabilité de C-11** (question O-18) : elle se tranche dans
  `image-finale.md` (P3c) ; les mires la prennent le jour où elle est arrêtée (§3.4).
- **Le nombre de niveaux de qualité** (Q-2) : `niveaux-de-rendu.md` (P3).
- **La règle de bascule des niveaux de détail du monde** (Q-3) : `monde.md` (P6) ; la mire du monde
  doit pouvoir la juger (§3.7).
- **L'aperçu provisoire `examples/p2-apercu`** : aucune mire (§3.11).

**En quoi ce système fait mieux que le moteur étudié.** Le moteur étudié a des essais qui comparent
des captures à des images gardées, et des relevés de performance séparés de ces essais ; sa latence
ne se mesure que par un outil d'un fabricant de cartes, absent sous Metal (LAT-F8).

| Ce que le système fait mieux | Par rapport à quel constat | Mesure qui le montrera |
|------------------------------|----------------------------|------------------------|
| **Chaque phénomène a une preuve qui échoue, et la preuve est prouvée** : un défaut volontaire nommé la fait virer au rouge ; une preuve qui n'a rien lu échoue par son nom | essais par captures gardées, qui passent si la capture a dérivé avec le défaut ; mires du moteur web jugées à l'œil, faute de preuve (étude 3.c, point 8) | l'essai `every_scene_turns_red_under_its_mutant` (§12) : chaque mire du catalogue rouge sous chacun de ses mutants, verte sans |
| **Le coût se prouve en travail compté**, identique sur toute machine, à chaque contrôle, au lieu d'un temps relevé sur une seule machine | relevés de temps séparés des essais ; TSR-F2, LUM-F1, VSM-F4, NAN-F4, VTX-F1, WLD-F7 (travail refait quand rien ne change) | les preuves `idle-core`, `scale-core`, puis `scale-render` : `travail ≤ a · contenu + b`, 0 au repos, à l'étape `mires` de `tools/check.sh` (§12) |
| **La cadence et la latence se jugent sur l'heure d'affichage réelle**, sur chaque plateforme, Metal compris, en plein écran à la définition de l'écran | LAT-F8, LAT-F14, LAT-F16 | `cadence-under-load` et `latency` : C-6 et C-7 publiés avec la machine, la commande, le commit, « plein écran : oui » |
| **Les preuves d'image sont relatives** (le jumeau, le monde frais, le mode de référence rendu sur le même appareil), donc valables d'un pilote et d'un backend à l'autre | captures gardées qui changent avec le pilote | le plancher A/A de chaque mire (deux parties du même chemin : écart nul ou sous le plancher), publié à côté de chaque chiffre |
| **Le moteur énonce, la mire vérifie** : les longueurs d'histoire, le nombre d'images pour suivre un mobile et pour oublier sont lus dans le moteur, jamais fixés dans la mire | TSR-F7, LUM-F14 (retard non borné de façon lisible) | les mires d'images fantômes lisent la valeur déclarée par chaque passe et échouent si le moteur ne la tient pas |

**C-10 et C-11.** Ce design ne rend rien : il n'apporte pas d'image par seconde. Il rend **visibles
tôt**, phénomène par phénomène, les deux critères qui ne se mesurent qu'aux bancs `cmp-*` : une
lenteur (`scale-render`, `cadence-under-load`) ou une image moins belle (familles de l'image) se voit
dans le lot qui la cause, pas au rapport de chantier. C-10 et C-11 restent mesurés par les `cmp-*`.

---

## 2. Exigences reprises

Ce design n'a pas de spec propre. Ses exigences sont celles de l'étude (propositions `EX-#` de
`trillion3d-mires-et-niveaux-de-detail.md`, partie 4) et des critères de `05-criteres-chiffres.md`.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` un petit monde fait par du code, la bonne image connue, deux phrases, une preuve qui échoue ; un défaut trouvé sans mire reçoit sa mire d'abord | étude | **retenu** : §3.2 (contrat), règle R6 (§3.1) |
| `EX-2` la même mire à l'œil et par la preuve, même code | étude | **retenu** : un seul monde, deux modes (`show` et `run`), §3.8 |
| `EX-3` une mire de traînée par histoire gardée, plus une qui les mêle | étude | **retenu** : famille « images fantômes », §3.7 |
| `EX-4` zéro image de retard pour suivre un mobile ; images d'oubli lues dans le moteur | étude (ordre du mainteneur au moteur web) | **retenu en partie** : la mire lit la valeur que chaque passe déclare et vérifie qu'elle est tenue (règle R4) ; la valeur elle-même est un choix du design de la passe (`upscaling.md` et suivants), avec la recommandation « zéro pour suivre » (§13.3) |
| `EX-5` plusieurs cadences, vitesses, résolution qui varie en plein mouvement | étude | **retenu** : régimes de §3.2 (vitesses, plafonds de cadence, résolution dynamique) |
| `EX-6` niveau de qualité nommé, jamais automatique, dit en première ligne | étude | **retenu** : règle R3 ; première ligne du rapport, §3.10 |
| `EX-7` plancher A/A ; seuils qui ne font que baisser | étude | **retenu** : §3.4.4 ; relever un seuil revient au mainteneur (§13.4, question 3) |
| `EX-8` preuve de coût qui compte le travail ; rien au repos, rien sur une vue vide, rien qui grandisse plus vite que le contenu | étude | **retenu** : lois L-REPOS, L-VIDE, L-CONTENU (§3.4.2) |
| `EX-9` cadence sur la présentation réelle, paires de charges | étude | **retenu** : `cadence-under-load`, §3.6 |
| `EX-10` saut d'un niveau de détail mesuré | étude | **retenu** : `object-detail`, §3.7 |
| `EX-11` quartier à cellules colorées, coutures, intérieurs, conduite rapide | étude | **retenu** comme esquisse de `world-detail`, détaillée par `monde.md` |
| `EX-12` aucune mire sans sa preuve | étude | **retenu** : règle R1 ; une mire n'entre au catalogue qu'avec sa preuve et son mutant |
| `EX-13` construction des niveaux du monde à partir des objets d'origine, clé par contenu | étude | **hors de ce design** : à `monde.md` et `assets.md` ; transmis en §15 « Demandes » |
| `EX-14` limites du navigateur réduites à l'export seulement | étude | **retenu** : les mires ne bornent rien ; aucune limite du web ici |
| `EX-15` mire de la cadence de l'aperçu de l'éditeur en plein écran | étude | **retenu pour le vrai éditeur** (`editor-cadence`, P3b) ; **rejeté pour l'aperçu provisoire** (§3.11) |
| `EX-16` lancer le compilateur du moteur web pour donner un niveau de détail du monde à une mire | étude | **rejeté** (§11) : la mire jugerait son compilateur, pas le nôtre ; licence hors liste |
| C-2, C-3 | règle 05 | chaque partie de mire relève les allocations en régime et les pipelines créés après le chargement (§3.4.5) |
| C-5 | règle 05 | `idle-core`, `idle-host` ; seuils de `frame.md`, `gpu.md` (DEC-241) et `presentation.md` |
| C-6, C-7 | règle 05 | `cadence-under-load`, `latency` ; seuils de la règle 05 et de `presentation.md` §12 |
| C-S1 | règle 05 | `scale-render` partage le monde du banc `bench/rendu-1m-instances` (§3.3) ; le seuil reste celui de C-S1 |
| C-10, C-11 | règle 05 | aux bancs `cmp-*` ; les mires ne les mesurent pas (§3.3) |

**Questions de l'étude.**

| Question | Réponse |
|----------|---------|
| `Q-1` un mode de rendu de référence ? | **Oui**, trois sources de vérité, dans cet ordre : la valeur calculée à la main pour un monde simple ; le mode de référence du moteur, demandé à `renderer.md` et `upscaling.md` (P3), puis le tracé de chemins de T-RND-18 (P3c) pour la lumière ; le monde frais et le jumeau pour ce qui bouge. Le rendu hors temps réel d'Unreal (DEC-075) reste à C-11 (§3.4.1) |
| `Q-2` combien de niveaux de qualité ? | à `niveaux-de-rendu.md` (P3). Ce design exige seulement qu'ils se listent par commande et que la mire refuse le choix automatique (règle R3) |
| `Q-3` bascule du monde par distance ou par erreur projetée ? | à `monde.md` (P6). La mire `world-detail` mesure le saut à la bascule en pixels, quelle que soit la règle, et peut donc les départager ; recommandation transmise : une seule règle d'erreur projetée pour tout (§15) |
| `Q-4` mesurer le temps de présentation à l'écran sans navigateur ? | **Oui, déjà conçu** : marqueurs d'image et heure d'affichage rapportée de `presentation.md` §3.14 (Metal : heure de présentation du drawable ; Windows : statistiques de DXGI ; Vulkan : `present_timing`), lus par `present.latency.read` (§3.6) |
| `Q-5` qui écrit les mires dures avant leur preuve ? | personne : une mire n'existe dans le code qu'avec sa preuve (R1). Le design du système jugé nomme sa mire et son lot ; l'implémenteur écrit le monde et la preuve ; le mode « regarder » ne rend jamais un verdict (§3.7) |
| `Q-6` interroger l'autre session du moteur web ? | **Non** : ses seuils et ses chemins sont des indices (T3D-9), le moteur natif mesure les siens ; rien ici n'en dépend |
| `Q-7` licences des dépendances du compilateur web ? | **Sans objet** : ce design n'emploie pas ce compilateur (EX-16 rejeté) |

---

## 3. Architecture

### 3.1 Les règles du design

| # | Règle |
|---|-------|
| R1 | **Aucune mire sans preuve, aucune preuve sans mutant.** Une mire n'entre au catalogue qu'avec sa preuve (un verdict chiffré) et au moins un mutant nommé qui la fait virer au rouge. Le mode « regarder » ne juge jamais. |
| R2 | **Un seuil a une source, jamais inventée** : un critère de la règle 05 ; une loi sans nombre libre (zéro au repos ; `travail ≤ a · contenu + b` avec `a` et `b` mesurés sur le plus petit monde ; ce que le moteur déclare) ; sinon « à mesurer d'abord » : la première partie jugée fixe le seuil, avec la marge réglée, et il ne fait ensuite que baisser (§3.4.4). |
| R3 | **Un niveau de qualité nommé, jamais le choix automatique.** Une mire se joue à chaque niveau où la passe jugée a un chemin propre ; avant P3, il n'y a pas de niveau, et le rapport écrit « sans objet ». |
| R4 | **Le moteur énonce, la mire vérifie.** Tout nombre propre à une passe (images d'histoire, images pour suivre, pages par image) se lit dans le moteur, jamais dans la mire. |
| R5 | **Le temps ne se mesure que sur le vrai écran.** Une preuve qui juge un coût compte le travail ; seules les mires de cadence et de latence chronomètrent, et seulement sur la machine de mesure, en plein écran à la définition de l'écran, une mesure à la fois. Une mire qui chronomètre ne relit aucune image pendant sa mesure. |
| R6 | **Un défaut trouvé sans mire reçoit sa mire d'abord**, puis sa correction ; la mire est rouge avant la correction, verte après. |
| R7 | **Un système de l'image se code contre sa mire.** Le design du système nomme sa mire et le lot qui l'écrit (le premier lot du système, ou un lot juste avant) ; aucun lot qui touche ce système ne fusionne avec sa mire rouge. |
| R8 | **Une mire ne vit jamais dans un jeu livré** (DEC-101) : son module porte la marque `development` par défaut, au plus `test` ; jamais en sortie « production ». |
| R9 | **Rien ne traîne** (DEC-131) : une partie verte ne garde que ses nombres ; une partie rouge garde ses images fautives jusqu'au rapport, puis elles s'effacent. |

### 3.2 Le contrat d'une mire

Une mire est une **description fixe** (des données, compilées) et **un constructeur de monde**.

| Champ | Ce qu'il dit | Règle |
|-------|--------------|-------|
| nom | stable, minuscules à tirets (`idle-core`) | jamais réemployé pour une autre scène |
| famille | `optimisation`, `motion`, `ghosting`, `direct_light`, `indirect_light`, `reflections`, `shadows`, `object_detail`, `world_detail`, `flicker`, `transparency` | une par phénomène |
| « montre » et « bonne image » | deux phrases courtes chacune, en anglais (texte de l'image) ; « montre » dit aussi ce que la mire **ne** couvre **pas** là où on le croirait | affichées en mode regarder |
| constructeur | une fonction pure de la graine et de la charge, qui peuple un monde de l'ECS : entités, composants, lumières, matières par code ; aucun fichier | même graine, même charge : même monde, octet pour octet |
| mouvements | fonctions pures du temps simulé (caméra, objets), qui finissent sur une pose ; une tournée de stations pour les mires lourdes | lus par un système ordinaire de la mire, jamais par le temps réel |
| horloge | `lockstep` de `frame.md` pour une preuve d'image ou de compte (la sortie est une fonction pure du numéro d'image) ; `as_fast_as_possible` pour un compte en temps simulé ; `realtime` pour une mire qui chronomètre | dit en première ligne du rapport |
| régimes | `proof` (petite définition fixe, hors écran) ; `screen` (plein écran, définition et cadence de l'écran lues) ; `named` (une définition nommée, pour comparer deux machines) ; vitesses (une liste) ; plafonds de cadence (une liste) ; résolution dynamique en plein mouvement (oui ou non) | chaque valeur est un réglage (§9) |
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
| où il tourne | partout pour les comptes et les images (CI comprise, sur les backends logiciels) ; sur la machine de mesure pour la cadence et la latence | sur la machine de mesure seulement | sur la machine de mesure, avec Unreal |
| qui le lance | la commande `test_scenes.run`, l'étape `mires` de `tools/check.sh`, ou le banc `bench/mires` | sa commande, un banc à la fois | sa commande |

Ce que cela donne sans doublon :

- **`bench/mires`** est le seul banc de ce design : il joue les mires sur la machine de mesure
  (processus neuf par mire, verrou de la machine de `bench/shared`, première ligne du rapport), et
  publie leurs verdicts et ce qui leur est propre (les exposants des lois d'échelle, la cadence par
  paire de charges). **Il ne publie pas C-5, C-6 ni C-7** : ces critères restent aux bancs que leurs
  designs possèdent (`bench/scene-immobile-cpu` de `frame.md`, `bench/scene-immobile-gpu` de
  `gpu.md`, `bench/pacing` et `bench/latence` de `presentation.md`).
- Ces bancs, encore à écrire, **jouent le monde de la mire du même sujet** au lieu d'en écrire un :
  `idle-core` et `idle-host` pour les scènes immobiles, le monde de `cadence-under-load` sans charge
  pour `bench/pacing`. C'est une demande à leurs designs (§15), pas une modification.
- **`latency`** n'a pas de monde à elle : c'est la scène du protocole de `bench/latence`
  (`presentation.md` §12, la bande panoramique tournée par la souris), inscrite au catalogue par
  référence ; le monde reste dans `bench/latence`. Le catalogue dit seulement où elle vit et ce qui
  la juge (C-7).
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
| **L-CONTENU** | `travail(contenu) ≤ a · contenu + b`, où le contenu est ce qui **doit** porter le travail (ce qui bouge, ce qui est vu, les pixels), jamais la taille du monde ; `a` et `b` lus sur le plus petit monde de la série | aucun : `a` et `b` sont mesurés, et le compte est exact (aucun bruit) |

Une loi se joue sur des mondes de même forme et de tailles croissantes (par décades). Un compte ne
dépend pas de la vitesse de la machine : la preuve tourne partout, CI comprise.

#### 3.4.3 Les images

| Mesure | Définition | Origine |
|--------|------------|---------|
| **distance FLIP** | moyenne, 95e centile et pire pixel de la distance FLIP (0 identique, 1 opposé) contre la vérité de l'instant, en LDR après la sortie, et en HDR avant elle | T-RND-28 (FLIP écrit en Rust par nous, l'outil d'origine gardé en contrôle, BSD-3) |
| **résidu de traînée** | sur les pixels que l'objet a quittés, la moyenne signée par bloc de l'écart au jumeau ou au monde frais, comparée au résidu admis (deux histoires chacune sous un pas d'affichage, plus un pas du stockage de l'histoire, lus dans le moteur, R4) | notion du moteur web (classe 3, du mainteneur) |
| **mémoire d'une découverte** | l'erreur dans le masque de ce que l'image a découvert, k images plus tard : zéro à tout k, une image sans mémoire ; une chute lente, un fantôme | notion du moteur web (classe 3) |
| **part qui scintille** | sur une vue immobile, la part des pixels qui varient de plus de n niveaux sur 255 d'une image à l'autre, n pris dans une liste réglée | notion du moteur web (classe 3) ; nos niveaux par réglage |
| **saut d'un niveau de détail** | la différence entre deux images consécutives d'un objet qui change de niveau, moins celle que donnerait le mouvement seul (même paire d'images, niveau gelé) | proposition de l'étude (EX-10) |
| **stabilité de C-11** | celle qu'arrêtera `image-finale.md` (O-18) ; d'ici là, la part qui scintille | O-18 |

Toute image se relit **hors de l'image** : par l'anneau de lecture de `gpu.md` (aucune attente), puis
la mesure tourne sur un travail de fond. En horloge `lockstep`, la relecture ne fausse rien : aucune
durée n'est mesurée (R5).

#### 3.4.4 Plancher A/A, seuils, marge

- **Plancher A/A** : deux parties du même chemin, sur le même appareil, se comparent entre elles ;
  pour une horloge `lockstep` et un backend déterministe, on attend zéro ; ailleurs, le plancher est
  leur écart. **Une erreur sous le plancher n'est pas une mesure** : le rapport l'écrit « sous le
  plancher ».
- **Seuil mesuré** : fixé par la première partie jugée (l'agent qui conduit la juge verte après l'avoir
  regardée et vu le mutant virer au rouge), à la valeur mesurée plus la marge réglée
  (`test_scenes.threshold.margin_relative_permille` et `…margin_absolute_micro`, défauts : indices du
  moteur web, **à mesurer**) ; un fichier par mire, par chemin (backend, niveau, régime).
- **Ne fait que baisser** : la commande `test_scenes.threshold.tighten` abaisse un seuil à la mesure
  d'une partie verte plus la marge ; **aucune commande ne le relève**. Le relever est un retrait de
  promesse : il revient au mainteneur (DEC-264, §13.4 question 3), par une modification du fichier
  écrite dans un commit qu'il accepte.
- **Une mesure qui ne lit rien échoue par son nom** : un mouvement qui n'a balayé aucun sillage, une
  vue qui n'a jamais tenu, un cas lu à aucun instant, un compte resté absent.

#### 3.4.5 Ce que chaque partie vérifie en plus, gratuitement

Toute partie de mire, quelle que soit sa famille, relève et juge aussi :

- **C-3** : `gpu.pipeline.status` après la fin du chargement ; un pipeline créé pendant la mire la met
  au rouge (`gpu.pipeline.created_after_load`) ;
- **C-2** : dans un build à allocateur qui compte, les allocations en régime, après l'échauffement ;
- **D12** : rejouée avec l'origine déplacée (`test_scenes.origin_offset_m`, par exemple à un million de
  mètres), l'image doit rester celle de l'origine, sous le plancher A/A (rendu relatif à la caméra
  exact loin de l'origine, `frame.md`) ;
- **la validation GPU** : `gpu.validate.status` sans erreur.

#### 3.4.6 Ancre et recensement : « la mire a-t-elle changé de sujet ? »

À côté des seuils, un fichier d'ancre garde : une grille grossière de la couleur moyenne du premier,
du milieu et du dernier instant (taille réglée), et le **recensement** de ce que le moteur a dessiné
(passes, programmes par empreinte, objets, pages, ce qu'il n'a pas pu dessiner). Une partie dont
l'ancre a trop bougé (tolérances réglées) ou dont un mot du recensement a changé **s'arrête par son
nom** avant tout verdict : un seuil ne se juge que sur la même scène.

### 3.5 La famille de l'optimisation, en entier

| Mire | Scène | Ce qu'on mesure, par quoi | Seuil et sa source | Mutant | Jouable à partir de | Se code contre elle |
|------|-------|---------------------------|--------------------|--------|---------------------|---------------------|
| **`idle-core`** | un monde de l'ECS de taille réglée (défaut : 10⁵ entités dans plusieurs archétypes), tous les modules du cœur pris, aucune entrée, aucun mouvement ; horloge `as_fast_as_possible` sur une durée simulée réglée (défaut 60 s), puis `realtime` au banc | **comptes** : pas joués, images produites, tâches lancées, lignes vues, allocations, piste endormie (`frame.status`) ; **au banc seulement** : réveils du processus et temps processeur par seconde | **C-5 côté processeur**, seuils de `frame.md` (pas, images, allocations : 0 ; réveils ≤ 1 par seconde ; ≤ 1 ms de processeur par seconde sur la machine de mesure) | `idle_writer` : un système de la mire qui réécrit la même valeur à chaque pas (la piste ne doit plus dormir : la preuve vire au rouge) ; `idle_timer` : une échéance périodique posée par la mire | **`mires-L1`**, dès la validation (comptes, en essai d'intégration sur les crates fusionnées) ; **`mires-L4`** au banc (réveils, temps) | `ecs`, `ordonnanceur`, `frame`, et tout module du cœur qui s'ajoute |
| **`scale-core`** | des mondes de 10³, 10⁴, 10⁵ et 10⁶ entités dont un nombre fixe bouge (défaut : 1 000) ; deux formes : les mobiles dans leur propre archétype, et les mobiles éparpillés parmi les immobiles | **comptes par pas** : lignes vues et blocs parcourus par le système de mouvement et par la publication vers le rendu, tâches lancées, lignes publiées ; **au banc** : temps par pas, et l'exposant ajusté sur les décades | **L-CONTENU** avec contenu = mobiles : forme groupée, travail constant en N ; forme éparpillée, lecture des marques de bloc en N ÷ lignes par bloc et **aucune ligne lue** dans un bloc inchangé ; allocations : 0 (C-2) | `scan_all` : `ecs.change.default_tracking` forcé à la lecture de tout le monde, ou un système de la mire qui lit chaque ligne (si `ecs.md` n'offre pas ce réglage) | **`mires-L1`** (comptes) ; **`mires-L4`** (temps et exposants) | `ecs` (détection de changement), `frame` (publication bornée aux entités qui ont bougé), `ordonnanceur` (découpage en lots) |
| **`idle-host`** | l'hôte complet, fenêtre ouverte, image affichée, rien ne bouge ; puis la même avec la présentation à la cadence de l'écran | comptes : images, soumissions, présentations sans image neuve, réveils du fil de veille et du fil de présentation ; temps GPU par seconde (`gpu.timing.get`) | **C-5 côté GPU et présentation**, seuils de `gpu.md` (DEC-241 : sans redessin 0 soumission, 0 réveil, 0 µs de GPU ; avec redessin, au plus une soumission par image présentée et un temps GPU ≤ 2 % de la période) et de `presentation.md` (0 présentation, 0 réveil sauf les exceptions de son §6) | `redraw_always` : la mire demande une image à chaque battement de l'écran | **`mires-L5`**, après `exemple-L1` | `gpu`, `present`, `window`, puis chaque passe du rendu |
| **`cadence-under-load`** | plein écran, une barre claire traverse à vitesse constante une règle de tics ; sa place est une fonction pure du temps simulé : une image en retard se voit comme un pas plus long ; deux charges réglables : **charge GPU** (avant le premier programme de calcul : N copies d'une grande image par l'encodeur de copie, `gpu.md` §3.10 ; après P3 : un noyau de calcul de durée réglée) et **charge processeur** (un système de la mire qui travaille un temps réglé à chaque pas, sur les workers) | **heure d'affichage** de chaque image (`present.latency.read`) : intervalle entre images affichées (médiane, 95e et 99e centiles, maximum), images manquées et leur retard, erreur d'animation, temps GPU par image, attente du GPU par image ; **paires de charges** : chaque charge à 0, à une moitié de période, au-delà d'une période (fractions réglées, la période étant **lue** sur l'écran) | **C-6** (écart-type < 0,5 ms ; 1 % les plus lents ≥ 90 % du moyen) pour les paires qui tiennent dans la période ; pour les autres, la règle « aucune image affichée plus d'une fois sans être comptée et dite » (LAT-F16) ; l'attente du GPU sous charge GPU : **à mesurer d'abord** | `sleep_wait` : le départ d'image forcé au sommeil simple au lieu du départ tardif de `presentation.md` (un réglage de la présentation, `present.wait.method`, si sa valeur le permet ; sinon un crochet d'essai demandé) | **`mires-L6`**, après `presentation-L3` (marqueurs) et `exemple-L1` | `present` (rythme, départ tardif), `frame` (pipelining), `gpu` (soumission) ; puis tout le rendu |
| **`latency`** | celle du protocole de `bench/latence` (`presentation.md` §12) | latence mesurée par le moteur, décomposée | **C-7** : médiane ≤ 1,5 T et p99 ≤ 2,5 T | ceux du protocole (une et deux images en vol) | `bancs-L1` de `presentation.md` ; inscrite au catalogue par `mires-L3` | `present`, `input`, `frame` |
| **`scale-render`** | un objet, puis 10³ à 10⁶ instances de 1 à 10⁴ maillages distincts ; une vue vide ; des écrans du quart à l'écran entier ; des lumières de 8 à 4 096 ; des distances | comptes par passe : groupes, sommets, arguments indirects relus, objets retenus par le tri de visibilité ; au banc : temps GPU par passe et par image | **L-REPOS**, **L-VIDE**, **L-CONTENU** (contenu = ce qui est vu, les pixels, les lumières qui touchent la vue) ; au banc, **C-S1** sur le monde commun avec `bench/rendu-1m-instances` | `cull_off` : le tri de visibilité coupé (réglage du rendu) ; `reselect_always` : la sélection refaite à chaque image | P3, lot nommé par `renderer.md` | `renderer`, `render_graph`, `lighting`, puis `virtual_geometry` (P10) |
| **`editor-cadence`** | l'éditeur en plein écran, la vue 3D qui tourne, les panneaux ouverts ; charge comme `cadence-under-load` | comme `cadence-under-load`, plus le coût de l'interface par image | C-6 ; C-5 au repos de l'éditeur | ceux de `cadence-under-load` | P3b, lot nommé par `editeur.md` | `editor`, `ui` |

**Ce que les bancs existants couvrent déjà, et ce qui manque.** Les bancs écrits sont préparatoires
(`prep-ecs`, `prep-ordonnanceur`, `prep-frame-attente`, `prep-memoire`…) : ils ont choisi des formes et
des bibliothèques **avant** le code, ils ne mesurent pas le moteur fusionné. Les bancs du moteur
annoncés par les designs validés (`bench/ordonnanceur`, `bench/ecs-scaling`, `bench/alloc-frame`,
`bench/scene-immobile-cpu`, `bench/frame-pipeline`, `bench/scene-immobile-gpu`, `bench/pacing`,
`bench/latence`, `bench/gpu-enregistrement`, `bench/gpu-soumission`) **ne sont pas encore écrits**
(`bench/README.md`, liste au 2026-12-02). Il manque donc aujourd'hui toute preuve du coût **au niveau
du moteur assemblé** : c'est ce que `idle-core` et `scale-core` apportent dès `mires-L1`, en comptes,
à chaque contrôle ; les temps viennent ensuite par `bench/mires` et par les bancs de leurs designs.

### 3.6 La présentation réelle (Q-4) et le plein écran

- **Ce qui se lit** : les enregistrements complets de marqueurs d'image de `presentation.md` §3.14
  (heure d'affichage rapportée, ou estimée avec son drapeau, ou la raison de la perte ; départs ;
  temps GPU ; numéro de l'image), par l'appel qu'enveloppe `present.latency.read`, **hors de l'image**,
  à la fin de la fenêtre de mesure. Aucune lecture pendant la mesure (R5).
- **Une heure estimée n'est pas une heure** : la part des heures estimées est publiée ; au-delà de la
  part admise (réglage, défaut 0 sous Metal avec `gpu.metal.presented_times = keep`, comme le protocole
  de `bench/latence`), la partie est refusée par son nom.
- **Plein écran** : une mire qui chronomètre ouvre sa fenêtre en plein écran sur l'écran choisi, à la
  définition **lue** de l'écran (sur la machine du moment, environ 4112 × 2658 pixels, exemple de ce que
  la règle donne, jamais une valeur supposée), cadence **lue** (fréquence variable dite). Une partie
  en fenêtre reste possible (`test_scenes.display = window`), et son rapport dit « plein écran : non » :
  elle ne publie jamais un chiffre de cadence comme celui du moteur.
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
| `world-detail` | un quartier de plusieurs kilomètres, chaque cellule d'une couleur forte (une cellule manquante ou un mauvais remplaçant se voit), coutures qui traversent les bordures, intérieurs éclairés derrière des fenêtres, choses fines qu'un remplaçant perd d'abord, une conduite rapide ; une mire de réglage au fond (barres, étoile) | saut à la bascule (même mesure que `object-detail`), cellules voulues non arrivées (compte), fuite de lumière par un intérieur fusionné, temps jusqu'à la première image complète, images d'attente pendant la conduite (aucun gel : WLD-F3) | trous à la bascule : 0 ; cellules en retard : un compte publié, son seuil à mesurer ; gel : la règle de C-6 tenue pendant la conduite | P6, `monde.md` ; P4, `io-et-streaming.md` | `world`, `streaming` |
| `texture-detail` | un sol et des murs à textures très fines vus de près puis de loin, une caméra qui file | pages floues en images après l'arrivée d'une vue (VTX-F6), balayages (comptes, VTX-F2), scintillement du choix de niveau (VTX-F13) | L-REPOS ; le reste à mesurer | P10, `texturing-virtuel.md` | `virtual_texture` |
| `fine-detail-flicker` | un mur de cartes d'essai plus fines qu'un pixel : étoile de secteurs, plaque de zone, barres dont le pas diminue, fils, perles brillantes sous un spot ; une voie de lignes à angle rasant (moiré) ; panoramique lent ; une coupure de caméra | part qui scintille au-dessus de n niveaux sur une vue immobile ; faux anneaux et franges contre le mode de référence ; ce qui revient juste après la coupure | à mesurer d'abord | P3, `upscaling.md` ; P3c, `image-finale.md` | `upscale`, `final_image` |
| `transparency` | piles de vitres, surfaces qui se croisent, verre dépoli, ombres colorées, une chose dans une autre | distance FLIP contre le mode de référence ; ordre juste par pixel | à mesurer d'abord | P3c, `image-finale.md` | `final_image` |

Ce tableau répond à la demande du mainteneur (« le mouvement, la lumière directe et indirecte, le
ghosting, les reflets, les ombres… bref tout », « LOD - HLOD - lumière indirecte ») ; les mires des
domaines qui n'y sont pas encore (eau, terrain et végétation, particules, personnages) s'écrivent par
les designs de P6b, P6c et P3d, sur ce contrat.

### 3.8 Comment elles se lancent

- **Par commande, partout** (règle n°3) : le module `test_scenes` inscrit ses commandes au registre ;
  elles se jouent depuis le terminal (`t3dd`), par MCP et par UTCP, comme toute commande (§9).
- **Deux modes, un seul monde** (EX-2) : `test_scenes.show` (regarder : la mire en boucle, joue le
  mouvement, tient l'arrêt un temps réglé, recommence ; les deux phrases affichées sur l'image quand le
  texte existe (P3b), au journal et dans le titre de la fenêtre avant ; charges, vitesse, isolement et
  passes se changent par commande) ; `test_scenes.run` (juger : une partie, son verdict, son rapport).
  `show` ne rend jamais de verdict (R1).
- **Une à la fois** : une partie qui chronomètre prend le verrou de la machine de `bench/shared`
  (`t3dd-bench.flock`) ; une partie de comptes ou d'images sur la machine de mesure le prend aussi (elle
  charge la carte) ; refus nommé `test_scenes.machine_locked` si un banc tient le verrou.
- **En lot** : `bench/mires` joue une liste de mires, **un processus neuf par mire** (un plantage ne
  coûte qu'une mire : D11), dans l'ordre donné, **une d'abord puis au plus `test_scenes.batch.max`**,
  et **s'arrête à la première rouge** (sauf `--keep-going`) ; chaque mire répétée
  `test_scenes.repeat` fois, la médiane retenue, une partie lente (au-delà de
  `test_scenes.slow_run_factor` fois la médiane) rejouée deux fois au plus puis nommée.
- **Au contrôle** : une étape nommée `mires` de `tools/check.sh` joue les preuves de comptes et
  d'images sur le backend de référence et, sur la machine de mesure, sur Metal ; la CI la joue aux
  portes, sur ses backends logiciels (lavapipe, WARP, le backend de référence). Elle ne tourne que
  nommée (comme `bench`), et l'agent qui conduit la nomme pour tout lot qui touche un système jugé
  (R7). Demande à `workspace.md` (§15).

### 3.9 Où elles vivent

| Chemin | Ce qu'il porte | Couche, sorte |
|--------|----------------|---------------|
| `crates/t3dd_test_scenes/` | le contrat (§3.2), le catalogue, le module `test_scenes` (commandes, réglages, résultats, seuils), les mesures (`measure` : comptes, FLIP, résidu, scintillement, saut, ancre, recensement, intervalles d'affichage), les mondes de la famille de l'optimisation, le programme hôte `t3dd-test-scenes` (la façade, les modules du cœur, `test_scenes`, fenêtre ou sans fenêtre) | couche 5 (outils) ; module au choix, `default-only-in = "development"` |
| `crates/t3dd_test_scenes/thresholds/<mire>/<chemin>.ron` | les seuils et les ancres, un fichier par chemin (backend, niveau, régime) | données relues ; jamais écrites par une partie rouge |
| `bench/mires/` | le banc qui joue les mires sur la machine de mesure (`bench-runner` de `bench/shared` : verrou, machine calme, un seul JSON) ; sa fiche selon `docs/gabarits/banc.md` | hors du workspace, comme les autres bancs |
| une crate par famille de l'image (noms proposés : `t3dd_test_scenes_image` pour P3 et P3c, `t3dd_test_scenes_world` pour P4 et P6) | les mondes et les preuves des mires de la famille, sur le contrat de `t3dd_test_scenes` | créée par le design du chantier, par amendement de `tools/crates.tsv` ; une crate par famille plutôt qu'une seule : une crate qui dépendrait de tout le rendu se reconstruirait à chaque changement de chacun (D14) |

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
horloge · profil de build (release, sans instrumentation, DEC-094) · commande exacte · commit · date.

Puis, par mire : verdict (vert, rouge, refusé et pourquoi) ; chaque mesure avec sa valeur, son seuil et
sa source, son plancher A/A, son écart entre parties ; les mutants joués et leur résultat ; « machine pas
au repos » s'il y a lieu. Le JSON suit le format de `bench/shared` ; le résultat d'une partie hors banc
se lit par `test_scenes.result.get`.

**Ce qui s'efface (DEC-131).** Une partie verte ne garde que ses nombres (le JSON). Une partie rouge garde
ses images fautives (la vérité, l'image jugée, la carte d'écart) sous `bench/resultats/brut/mires/`
(ignoré par git), le temps d'écrire le rapport ; `test_scenes.result.clear` les retire ensuite, et
l'agent qui conduit le fait à la fin de l'étape. Un résultat remplacé par une nouvelle mesure s'efface.

### 3.11 L'aperçu provisoire de l'éditeur : pourquoi pas de mire ici

`examples/p2-apercu` n'est pas dans `develop`, n'est pas relu, et sera **retiré** à la fusion
d'`exemple-L1` (`docs/plan/P2-lots.md`). Une mire du catalogue qui le jugerait viserait du code destiné à
disparaître, et deviendrait du code mort à sa suppression (DEC-131). Sa chute de cadence en plein écran
(ETAT du 2026-12-02, 13 h 40) **reste un défaut ouvert de l'aperçu**, mesuré par l'option de mesure en
plein écran prévue par sa suite 34, à la taille de référence de l'écran du mainteneur. Ce que ce design
en garde : **la règle du plein écran** devient celle de toute mire qui chronomètre (R5, §3.6), et la
mire `editor-cadence` juge le vrai éditeur dès P3b.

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

## 4. API publique

Esquisses ; noms à nous ; aucun générique entre crates.

```rust
// t3dd_test_scenes
pub fn catalogue() -> &'static [&'static TestScene];
pub fn find(name: &str) -> Option<&'static TestScene>;

pub struct RunRequest { pub scene: SceneName, pub regime: RegimeChoice, pub quality: QualityChoice,
                        pub display: DisplayChoice, pub seed: Option<u64>, pub mutant: Option<MutantName>,
                        pub repeat: u32 }
pub struct RunReport { pub head: ReportHead, pub verdict: Verdict, pub measures: Vec<MeasuredValue>,
                       pub mutants: Vec<MutantOutcome>, pub floor: Vec<FloorValue> }

pub mod measure {
    pub fn flip(reference: ImageView<'_>, test: ImageView<'_>, viewing: &Viewing) -> FlipStats;
    pub fn trail_residual(moved: ImageView<'_>, truth: ImageView<'_>, left: MaskView<'_>, block: u32) -> TrailStats;
    pub fn flicker_share(frames: &[ImageView<'_>], levels: &[u8]) -> FlickerStats;
    pub fn display_intervals(records: &[ImageRecord]) -> IntervalStats;
    pub fn law_bounded_by_content(series: &[(u64, u64)]) -> LawOutcome;
}
```

Le module `test_scenes` suit le contrat de module de `core.md` (déclare ses commandes, ses réglages, ses
ressources ; servi au point de service ; éteint, il ne coûte rien).

---

## 5. Modèle d'exécution

- **Les systèmes d'une mire** (mouvements, charge processeur, mutants de la mire) sont des systèmes
  ordinaires de l'ECS dans la piste de simulation ; leurs accès sont déclarés ; ils lisent le temps
  simulé, jamais le temps réel (rejeu exact, `frame.md`).
- **La partie** est un travail de fond du registre (`job`), jamais un travail de l'image : il charge le
  monde, attend la fin du chargement (`GpuDevice::mark_loading_done`), échauffe (`test_scenes.warmup_images`),
  joue les instants, demande les lectures, puis évalue.
- **Les mesures d'image** tournent sur un travail de fond, après la relecture par l'anneau (aucune
  attente sur un fil de l'image) ; en `lockstep`, l'image suivante attend la fin de la précédente, pas
  la mesure.
- **Les mires qui chronomètrent** en `realtime` ne lisent rien pendant la fenêtre de mesure ; elles
  relisent les marqueurs à la fin (R5).
- Aucun point de synchronisation de plus que ceux de `frame.md` et `presentation.md`.

## 6. Mémoire

- Le monde d'une mire est réservé au chargement ; **zéro allocation par pas et par image** dans les
  systèmes de la mire (C-2, essai `test_scene_systems_allocate_nothing`).
- Les images relues et les résultats vivent hors de l'image ; leur mémoire se réserve au début de la
  partie selon la définition et le nombre d'instants lus, bornée par `test_scenes.max_read_bytes` ; au-delà,
  refus nommé avant de commencer.
- Les seuils et ancres se lisent une fois par partie ; rien n'est recalculé quand rien ne change : le
  module au repos ne fait rien.

---

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | les mondes des mires sont des entités de l'ECS, aucun graphe d'objets, aucun `Rc`/`Arc` dans les données de la mire | relecture ; `idle-core` compte les lignes de l'ECS |
| D2 | oui | `scale-core` juge le découpage en lots et le parallélisme du cœur ; les mesures tournent en travaux de fond | `scale-core` (comptes et exposants par nombre de workers) |
| D3 | oui | `cadence-under-load` juge le recouvrement des étages sous charge ; une mire ne synchronise rien de plus | C-6 sous les paires de charges ; erreur d'animation publiée |
| D4 | oui | zéro allocation dans les systèmes de la mire ; chaque partie relève C-2 en régime | `test_scene_systems_allocate_nothing` ; §3.4.5 |
| D5 | non | sans objet : les descriptions de mire sont des données constantes, aucune réflexion à l'exécution | — |
| D6 | oui | chaque partie juge C-3 (aucun pipeline créé après le chargement) | §3.4.5 ; un pipeline créé pendant une mire la met au rouge |
| D7 | oui | `scale-render` juge le rendu piloté par la carte (L-CONTENU, L-VIDE) | `scale-render` (P3) |
| D8 | oui | les comptes par passe et l'isolement passent par le graphe de rendu, jamais par des synchronisations à la main ; la validation GPU est jugée à chaque partie | `gpu.validate.status` sans erreur (§3.4.5) |
| D9 | oui | aucune mire scriptée : les mires sont du Rust compilé | relecture |
| D10 | oui | les mires se compilent par crate de famille ; une mire se rejoue par commande sans relancer le moteur (`show`) | C-1 publié pour `t3dd_test_scenes` (crate feuille) |
| D11 | oui | un processus neuf par mire dans `bench/mires` : un plantage ne coûte qu'une mire, nommée | essai du banc `a_crashed_scene_is_named_and_the_batch_goes_on` |
| D12 | oui | toute mire se rejoue loin de l'origine ; l'image doit rester sous le plancher A/A (§3.4.5) | partie à `test_scenes.origin_offset_m` ; `world-detail` (P6) |
| D13 | oui | `world-detail` juge le chargement sans blocage pendant une traversée ; les mondes par code ne se désérialisent pas | `world-detail` (P6) ; temps jusqu'à la première image complète |
| D14 | oui | une crate par famille, aucun générique dans l'API publique entre crates | carte des crates ; C-1 |
| D15 | oui | `cadence-under-load` et `latency` jugent la régularité et la latence sur l'heure d'affichage réelle, en plein écran | C-6, C-7, publiés avec « plein écran : oui » |
| D16 | oui | `idle-core`, `idle-host` et la loi L-REPOS pour chaque passe ; le module `test_scenes` au repos ne fait rien | `idle-core` dès `mires-L1` ; `test_scenes_off_costs_nothing` |

**Défauts locaux des specs jugés par une mire** (ce design ne les corrige pas : il les rend visibles,
et le design de chaque système y répond) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSR-F2` travail intégral quand rien ne change | L-REPOS sur les passes de l'agrandisseur | `scale-render`, `fine-detail-flicker` vue immobile |
| `TSR-F7` invalidation de l'histoire par plusieurs signaux | une coupure lue, un saut non lu comme coupure, chacun jugé | `motion-reprojection`, `fine-detail-flicker` |
| `LUM-F1` coût de fond constant sur scène immobile | L-REPOS sur la lumière indirecte | `idle-host` étendue aux passes, `indirect-light` immobile |
| `LUM-F14` retard d'éclairage non borné de façon lisible | retard déclaré par la passe (R4), mesuré en images | `indirect-light`, `ghost-indirect` |
| `VSM-F2`, `VSM-F4` marquage et invalidation refaits à chaque image | L-REPOS et L-CONTENU sur les pages d'ombre | `shadows`, `ghost-shadow-cache` |
| `VSM-F7` dépassement de réserve sans priorité | le compte de ce qui n'a pas pu être dessiné, publié et jugé | `shadows` (charge haute) |
| `NAN-F4` aucun travail évité quand rien ne change | L-REPOS sur la sélection de la géométrie | `object-detail`, `scale-render` |
| `NAN-F8` qualité dépendante de la charge de la réserve, sans signal | recensement : ce qui n'a pas pu être dessiné, compté | `object-detail` charge haute |
| `SCN-F10` niveaux de détail sans hystérésis | allers-retours d'un niveau sur caméra immobile : 0 | `object-detail` |
| `VTX-F1`, `VTX-F2` chaîne et balayage refaits à chaque image | L-REPOS sur la texture virtuelle | `texture-detail` |
| `VTX-F6` latence de rétroaction et pages floues | images floues après l'arrivée d'une vue, comptées | `texture-detail` |
| `WLD-F3` le rattrapage du streaming gèle le jeu | C-6 tenu pendant la conduite rapide | `world-detail` |
| `WLD-F7` travail refait chaque image sans changement | L-REPOS sur le monde | `world-detail` immobile |
| `SHG-F3` rien n'est conservé d'une image à l'autre pour les lumières | L-REPOS sur la grille de lumières | `direct-light` immobile |
| `LAT-F11` image complète exécutée sans changement | `idle-host` | `idle-host` |
| `LAT-F14` cadence d'écran supposée à 60 Hz | la cadence lue figure en première ligne et pilote la mire | `cadence-under-load` sur un écran à 120 Hz |
| `LAT-F16` aucune image perdue signalée sous Metal | une image affichée deux fois sans être comptée met la mire au rouge | `cadence-under-load` |

---

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-RND-28` banc de calibration permanent (FLIP en Rust, four, tracé de chemins) | MUST | oui | le FLIP du module `measure` est celui du banc de calibration (un seul endroit) ; le four est un cas de `direct-light` | conçu sans être mesuré |
| `T-RND-18` rendu de référence par tracé de chemins | SHOULD | plus tard (P3c) | source de vérité de la lumière (§3.4.1) | conçu sans être mesuré |
| `T-RND-41` agrandisseur, étage 1 | MUST | sa mesure | B1 de l'étude (FLIP, stabilité) se joue sur `fine-detail-flicker` et `motion-reprojection` | plus tard (P3) |
| techniques de latence et de régularité de `presentation.md` (marqueurs, heure d'affichage, erreur d'animation) | MUST (P2) | leur mesure | lues par `cadence-under-load` | à mesurer ici |

### État de l'art

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------|
| distance FLIP, perceptuelle, LDR et HDR, licence BSD-3 | NVIDIA, FLIP v1.x, S44 de `etude-image-temporelle.md` (https://github.com/NVlabs/flip) | une mesure d'écart à la vérité lisible et déjà retenue par T-RND-28 | **oui** : écrite en Rust par nous, l'outil d'origine lancé à part comme contrôle | essai `flip_matches_the_original_tool` sur des paires d'images d'essai |
| ColorVideoVDP : différence visible prédite dans le temps et la couleur, tenant compte de l'écran ; seule avec FovVideoVDP à prédire la sensibilité au scintillement dans une étude de 2025 | Mantiuk et al., SIGGRAPH 2024, licence MIT (https://arxiv.org/abs/2401.11485) ; étude des métriques par mesures psychophysiques, 2025 (https://arxiv.org/pdf/2503.16264) | une mesure de stabilité plus fidèle à l'œil que la part qui scintille | **plus tard** : candidate de O-18 à `image-finale.md` (P3c) ; d'ici là, outil de contrôle lancé à part, jamais lié | B1 de l'étude de l'image temporelle |
| CGVQM : mesure apprise des défauts du rendu temps réel (crénelage, fantômes, scintillement), avec cartes d'erreur par pixel | Intel, High-Performance Graphics 2025 (https://arxiv.org/abs/2506.11546 ; https://www.intel.com/content/www/us/en/developer/articles/technical/cgvqm-d-computer-graphics-video-quality.html) | un juge proche de l'œil pour les mires de fantômes et de scintillement | **plus tard** : licence et chaîne de dépendances non vérifiées ; réseau à poids extérieurs ; outil de contrôle au mieux, jamais une preuve (une preuve doit être explicable et déterministe) | à peser par `image-finale.md` |
| juger la régularité sur l'**heure d'affichage** et l'**erreur d'animation** plutôt que sur l'intervalle entre soumissions | PresentMon 2.0, colonnes d'intervalle entre changements d'affichage et erreur d'animation (https://github.com/GameTechDev/PresentMon/releases ; analyse publique : https://gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion) | une cadence jugée telle que le spectateur la voit | **oui**, déjà conçu par `presentation.md` §3.14, sur toutes les plateformes, Metal compris | `cadence-under-load` |
| mires faites par code, preuve qui échoue, mutant, plancher A/A, seuils qui ne font que baisser, compte du travail | le moteur web du mainteneur (étude du 2026-12-02, classe 3) | la forme des preuves | **oui**, comme notions ; ses valeurs restent des indices (T3D-9) | essai `every_scene_turns_red_under_its_mutant` |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| une traînée ne se trouve pas dans une scène lourde : isolement, plus une mire « rue » | **retenu** | `ghost-*` isolées, `ghost-street` |
| les mouvements ne sont pas les mêmes à 12, 30 et 120 images par seconde ; jouer avec la résolution qui varie | **retenu** : vitesses, plafonds, résolution dynamique sont des régimes réglés | régimes des mires `ghost-*` |
| une preuve peut ne rien lire et passer | **retenu** : échec par son nom (§3.4.4) | essai `a_proof_that_read_nothing_fails_by_name` |
| une erreur sous le plancher A/A n'est pas une mesure | **retenu** | plancher publié à chaque chiffre |
| le temps d'image ne se somme pas passe par passe | **retenu** : les totaux d'image se comparent ; le temps par passe dit où, jamais combien | rapport de `bench/mires` |
| la cadence ne se mesure pas avec une horloge virtuelle | **retenu**, et **dépassé** : le natif lit l'heure d'affichage sans navigateur, en lot, sur la machine de mesure | `cadence-under-load` |
| une preuve de coût compte le travail, pas le temps | **retenu** | lois L-REPOS, L-VIDE, L-CONTENU |
| les mires dures du web n'ont pas de preuve | **dépassé** : aucune mire sans preuve (R1) | `every_scene_turns_red_under_its_mutant` |
| les teintes de rebond estimées à la main, preuve due | **dépassé** : la valeur à la main est une vérité de premier rang, le tracé de chemins la confirme | `indirect-light` |
| un niveau `auto` ne donne pas les mêmes niveaux d'un hôte à l'autre | **retenu** : jamais `auto` (R3) | refus `test_scenes.quality_auto_refused` |
| ancre de l'apparence et recensement | **retenu** | §3.4.6 |
| un seul banc à la fois, preuves comprises ; au plus cinq scènes par suite ; arrêt à la première mauvaise | **retenu** ; le « cinq » devient un réglage, indice | `bench/mires` |
| valeurs de cadence du moteur web (21 à 55 ms de GPU sur la même carte) | **sans objet en natif** : ni cible ni plafond ; le natif doit les battre | — |
| noms, valeurs et forme des niveaux de détail du monde que le web tient du moteur étudié (étude, partie 3.e) | **non repris** | — |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| le module `test_scenes`, ses mondes, ses preuves | perdue | un module de marque `development` n'entre dans aucun export ; l'export le dit s'il est pris par le projet |

---

## 9. Surface de commande

Domaine `test_scenes` (le nom du module). Classes d'effet de `commandes.md`.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `test_scenes.list` | `family?` | les mires : nom, famille, deux phrases, régimes, niveaux, mutants, état (jouable ou bloquée, et pourquoi) | `observe` | non | — |
| `test_scenes.describe` | `name` | la description complète : preuves et source de chaque seuil, isolement, mesures, chemins des seuils | `observe` | non | — |
| `test_scenes.run` | `name`, `regime?`, `quality?`, `display?`, `seed?`, `mutant?`, `repeat?`, `dry_run?` | un travail ; à sa fin, le rapport (§3.10) ; l'essai à blanc dit ce qui serait joué, la durée estimée et le verrou à prendre | `control` (prend la machine) | non | `test_scenes.run_started`, `test_scenes.run_finished` (verdict) |
| `test_scenes.show` | `name`, `regime?`, `quality?`, `display?` | la mire chargée en mode regarder, en boucle | `control` | non | `test_scenes.shown` |
| `test_scenes.stop` | — | la partie ou le mode regarder arrêtés ; le monde de la mire retiré | `control` | non | `test_scenes.stopped` |
| `test_scenes.load.set` | `gpu?`, `cpu?` (en fractions de la période lue, ou en valeurs) | les charges de la mire chargée, et celles d'avant | `control` | non | — |
| `test_scenes.speed.set` | `factor` | la vitesse des mouvements de la mire chargée | `control` | non | — |
| `test_scenes.isolation.set` | `isolated` | passes coupées ou toutes allumées (mire chargée) | `control` | non | — |
| `test_scenes.status` | — | mire chargée, mode, instant, charges, verrou tenu ou non, partie en cours et son avancement | `observe` | non | — |
| `test_scenes.result.list` | `cursor?` | les résultats gardés : mire, date, verdict, chemin | `observe` | non | — |
| `test_scenes.result.get` | `id` | le rapport complet | `observe` | non | — |
| `test_scenes.result.clear` | `id?`, `dry_run?` | résultats et images fautives retirés (copie dans la réserve commune, `backup.restore`) | `destroy`, `undo = recoverable` | **oui** | — |
| `test_scenes.threshold.get` | `name`, `path?` | les seuils d'une mire par chemin, leur source et leur date | `observe` | non | — |
| `test_scenes.threshold.tighten` | `name`, `run`, `dry_run?` | les seuils abaissés à la partie verte donnée plus la marge ; refus nommé si une valeur monterait | `persist` | oui (le fichier change ; version d'avant gardée, `backup.restore`) | `test_scenes.threshold_tightened` |
| `test_scenes.anchor.write` | `name`, `run`, `dry_run?` | l'ancre et le recensement d'une mire neuve ou d'une mire dont le sujet a changé par un amendement | `persist` | oui (version d'avant gardée) | — |

Aucune commande ne relève un seuil (§3.4.4). Le banc `bench/mires` n'appelle que ces commandes, par le
lien de l'hôte (`t3dd_link`). Rien n'est accessible uniquement par une interface.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `test_scenes.proof.width`, `.height` | entier | 320 × 180 (Trillion3D, indice : son régime « petit ») ; à mesurer | 64 à la définition de l'écran | pixels | moteur | immédiat (prochaine partie) | — |
| `test_scenes.display` | choix : `fullscreen`, `window`, `offscreen` | `fullscreen` pour une mire qui chronomètre, `offscreen` pour une preuve (règle du mainteneur, DEC-285) | — | — | utilisateur | immédiat | — |
| `test_scenes.window.width`, `.height` | entier | la moitié de l'écran lu (règle) | 64 à l'écran | pixels | utilisateur | immédiat | — |
| `test_scenes.named_resolution` | choix | 3840 × 2160 (règle : une définition courante pour comparer deux machines) | liste | pixels | projet | immédiat | — |
| `test_scenes.quality` | choix : un niveau nommé, `each` | `each` (R3) ; `auto` refusé | niveaux listés par `niveaux-de-rendu.md` | — | utilisateur | immédiat | — |
| `test_scenes.repeat` | entier | 3 (Trillion3D, indice) ; à mesurer | 1 à 20 | parties | utilisateur | immédiat | — |
| `test_scenes.slow_run_factor_permille` | entier | 1 500 (Trillion3D, indice) | 1 100 à 5 000 | ‰ de la médiane | moteur | immédiat | — |
| `test_scenes.batch.max` | entier | 5 (Trillion3D, indice) | 1 à 100 | mires | utilisateur | immédiat | — |
| `test_scenes.max_run_minutes` | entier | 60 (Trillion3D, indice) | 1 à 600 | minutes | moteur | immédiat | — |
| `test_scenes.warmup_images` | entier | 120 ; à mesurer (assez pour que les histoires et les réserves se stabilisent) | 0 à 10 000 | images | moteur | immédiat | — |
| `test_scenes.measure_seconds` | entier | 10 (Trillion3D, indice) ; à mesurer | 1 à 600 | s | utilisateur | immédiat | — |
| `test_scenes.idle.seconds` | entier | 60 (la fenêtre de C-5 de `frame.md`) | 1 à 3 600 | s | moteur | immédiat | — |
| `test_scenes.hold_ms` | entier | 2 500 (Trillion3D, indice) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `test_scenes.speed_factors` | liste de rationnels | 1/4, 1, 4, 16 (Trillion3D, indice) | 1/64 à 64 | — | moteur | immédiat | — |
| `test_scenes.rate_caps` | liste | cadence de l'écran, 60, 30 (règle : la cadence lue et deux plafonds courants) | 1 à la cadence lue | images par seconde | moteur | immédiat | — |
| `test_scenes.cadence.load_fractions_permille` | liste | 0, 500, 1 250 (règle : rien, une demi-période, au-delà d'une période) | 0 à 10 000 | ‰ de la période lue | moteur | immédiat | — |
| `test_scenes.scaling.sizes` | liste | 10³, 10⁴, 10⁵, 10⁶ (règle : quatre décades) | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.scaling.movers` | entier | 1 000 (règle : sous la plus petite taille) | 1 à la plus petite taille | entités | moteur | immédiat | — |
| `test_scenes.idle.world_size` | entier | 10⁵ (règle : un monde qui dépasse les caches) | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.flicker.levels` | liste | 3, 10, 25 (Trillion3D, indice) | 1 à 255 | niveaux sur 255 | moteur | immédiat | — |
| `test_scenes.threshold.margin_relative_permille` | entier | 50 (Trillion3D, indice) ; à mesurer | 0 à 500 | ‰ | projet | immédiat | — |
| `test_scenes.threshold.margin_absolute_micro` | entier | 2 000 (soit 0,002 ; Trillion3D, indice) ; à mesurer | 0 à 100 000 | millionièmes | projet | immédiat | — |
| `test_scenes.anchor.grid` | paire d'entiers | 48 × 32 (Trillion3D, indice) | 4 à 512 | cellules | moteur | immédiat | — |
| `test_scenes.anchor.cell_moved_permille`, `.level_moved`, `.mean_moved_permille` | entiers | 20 ‰, 8 niveaux, 25 ‰ (Trillion3D, indices) ; à mesurer | 0 à 1 000 ; 0 à 255 | ‰, niveaux | moteur | immédiat | — |
| `test_scenes.estimated_share_permille` | entier | 0 sous Metal avec heures gardées (règle de `bench/latence`) ; ailleurs à mesurer | 0 à 1 000 | ‰ des images | plateforme | immédiat | — |
| `test_scenes.origin_offset_m` | réel double | 0 ; la partie D12 joue 10⁶ (règle : au-delà de la précision des flottants simples) | 0 à 10¹² | m | utilisateur | immédiat | — |
| `test_scenes.max_read_bytes` | entier | 1/16 de la mémoire permise au processus (règle lue sur le matériel) | 1 Mio à la mémoire permise | octets | moteur | immédiat | — |
| `test_scenes.keep_images` | choix : `on_failure`, `never`, `always` | `on_failure` (DEC-131) | — | — | utilisateur | immédiat | — |
| `test_scenes.output_dir` | chemin | `bench/resultats/brut/mires/` (règle de `bench/README.md`) | sous le projet | — | projet | immédiat | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format du rapport | 1 | identifie le format ; un changement est une nouvelle version, pas un réglage |
| `auto` refusé comme niveau de qualité | — | une règle (R3), pas une valeur |

### Dans l'éditeur

Sans objet dans ce design : l'éditeur n'existe pas avant P3b. **Demande à `editeur.md`** (§15) : un panneau
des mires (la liste, « regarder », « juger », le dernier verdict et ses chiffres, les images fautives
d'une partie rouge) qui n'appelle que les commandes du §9, et la mire `editor-cadence` jouée dans l'hôte de
l'éditeur, en plein écran.

---

## 10. Stack et dépendances

Aucune dépendance neuve. Le module `measure` écrit FLIP en Rust (T-RND-28) et lit les images relues ; les
outils de contrôle (FLIP d'origine, plus tard ColorVideoVDP) sont des **programmes lancés à part**, jamais
liés (DEC-077), sur la seule machine de mesure, par `bench/mires`.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `serde_json` (déjà au workspace) | celle du workspace | celles du workspace | MIT OR Apache-2.0 | déjà contrôlées par `deny` | admise |
| `bench-runner` (`bench/shared`, du dépôt) | — | — | celle du projet | — | admise |

### Frontières non Rust

Aucune.

---

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| des mires en fichiers d'assets (scènes importées) | des scènes riches tout de suite | l'import et la cuisson n'arrivent qu'en P4 ; un fichier dérive sans que le code le voie ; un monde par code est exact, à graine, relu comme du code |
| juger les mires lourdes à l'œil, preuve plus tard | plus rapide à écrire | c'est le retard du moteur web (étude 3.c, point 8) : une mire sans preuve ne casse aucun contrôle (R1, EX-12) |
| prouver un coût par un temps en millisecondes, en CI | le chiffre parle | un temps dépend de la machine (DEC-148) et du bruit ; un compte est exact partout : les comptes en CI, les temps au banc (R5) |
| comparer à des images gardées pixel pour pixel | simple | elles changent avec le pilote et le backend ; nos preuves sont relatives (jumeau, monde frais, référence rendue sur le même appareil) ; l'ancre ne garde qu'une grille grossière, contre le changement de sujet |
| reprendre le banc, les seuils ou les scènes du moteur web | gagner du temps | ses valeurs sont des indices (T3D-9), une part de ses noms et de ses niveaux de détail du monde vient du moteur étudié (T3D-10) ; on reprend des notions, pas du code |
| lancer le compilateur du moteur web pour donner des niveaux du monde aux mires (EX-16) | une mire du monde avant P6 | la mire jugerait son compilateur, pas le nôtre ; sa licence n'est pas dans la liste blanche ; la mire du monde attend `monde.md` |
| mettre les mires dans la crate de chaque système (`#[cfg(test)]`) | près du code | une mire a besoin du moteur assemblé ; les mires « rue » croisent plusieurs systèmes ; le contrat, les mesures et le banc seraient écrits plusieurs fois |
| une seule crate pour toutes les mires | simple | elle dépendrait de tout le rendu et se reconstruirait à chaque changement (D14) |
| mesurer la cadence dans une petite fenêtre | plus commode pendant le travail | règle du mainteneur (DEC-285) ; une petite fenêtre coûte moins en pixels et passe par un autre chemin de composition : le chiffre ne vaut pas pour le plein écran |
| prendre le rendu hors temps réel d'Unreal comme vérité des mires | une seule référence | il faudrait refaire chaque mire dans Unreal ; DEC-075 le réserve à C-11 ; une mire doit tourner en CI |
| une horloge virtuelle pour juger la cadence | rejouable | une cadence n'existe que sur un écran (étude 3.c, point 6) ; l'horloge virtuelle sert aux preuves d'image et de compte |
| un script extérieur pour enchaîner les mires | rapide à écrire | tout en Rust ; tout passe par des commandes (règles n°1 et n°3) |

---

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 côté processeur (comptes) | `idle-core`, temps simulé | essai `idle_core_proof` (étape `mires`) | 0 pas, 0 image, 0 allocation (`frame.md`) |
| C-5 (réveils, temps) | `idle-core` et `idle-host` en temps réel | `bench/mires` ; publiés par `bench/scene-immobile-cpu` et `-gpu` de leurs designs | seuils de `frame.md`, `gpu.md` (DEC-241), `presentation.md` |
| lois du cœur | `scale-core`, quatre décades | essai `scale_core_proof` ; `bench/mires` (exposants) | L-CONTENU |
| C-6 sous charge | `cadence-under-load`, plein écran | `bench/mires` | règle 05 pour les paires qui tiennent ; le reste à mesurer |
| C-7 | `latency` | `bench/latence` (`presentation.md`) | règle 05 |
| C-2, C-3 | à chaque partie | §3.4.5 | 0 |
| C-1 | build incrémental de `t3dd_test_scenes` | `bench/temps-de-build` | < 5 s |
| C-8, C-9 | parité des commandes `test_scenes.*`, couverture des réglages | essais du socle | 100 % |
| C-10, C-11 | aux `cmp-*` | — | — |

**Essais.**

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `scene_world_is_a_pure_function_of_seed_and_load` | même graine, même charge : même monde, octet pour octet | `mires-L1` |
| `motion_is_a_pure_function_of_sim_time` | les poses ne lisent que le temps simulé | `mires-L1` |
| `idle_core_proof`, `idle_core_red_under_idle_writer`, `idle_core_red_under_idle_timer` | la preuve du repos du cœur, et ses deux mutants | `mires-L1` |
| `scale_core_proof`, `scale_core_red_under_scan_all` | la loi du cœur, et son mutant | `mires-L1` |
| `law_bounded_by_content_reads_a_and_b_on_the_smallest_world` | la loi n'a aucun nombre libre | `mires-L1` |
| `a_proof_that_read_nothing_fails_by_name` | une preuve sans lecture échoue | `mires-L1` |
| `test_scene_systems_allocate_nothing` | zéro allocation dans les systèmes de la mire | `mires-L1` |
| `flip_matches_the_original_tool` | notre FLIP rend les valeurs de l'outil d'origine sur des paires d'essai (tolérance de l'arrondi, dite) | `mires-L2` |
| `trail_residual_sees_a_painted_trail`, `flicker_share_counts_a_blinking_pixel`, `detail_jump_ignores_pure_motion` | les mesures d'image, sur des images synthétiques | `mires-L2` |
| `anchor_stops_a_changed_subject` | une ancre qui a bougé arrête la partie par son nom | `mires-L2` |
| `every_scene_turns_red_under_its_mutant` | chaque mire du catalogue rouge sous chacun de ses mutants, verte sans | `mires-L3`, puis chaque lot qui ajoute une mire |
| `tighten_never_raises`, `quality_auto_is_refused`, `test_scenes_off_costs_nothing` | les règles R2, R3, DEC-101 | `mires-L3` |
| `a_crashed_scene_is_named_and_the_batch_goes_on` | un processus par mire | `mires-L4` |
| `report_head_says_fullscreen_and_the_display_read` | la première ligne | `mires-L4` |
| `idle_host_proof`, `idle_host_red_under_redraw_always` | le repos de l'hôte fenêtré | `mires-L5` |
| `cadence_reads_display_times_not_submit_times`, `cadence_red_under_sleep_wait` | la cadence lue sur l'écran, et son mutant | `mires-L6` |

**Le module au choix** : `test_scenes_off_costs_nothing` (éteint, rien) ; ce qu'il pèse dans un jeu livré :
rien, il n'y entre pas (preuve de présence de `project.module.check_presence` en sortie « production »).

---

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

- **Le mot « mire » a deux sens dans le dépôt** : `gpu.md` et `presentation.md` appellent « mire » l'image
  d'essai fixe de `p2-image-d-essai` et de `p2-fenetre`. Dans ce design, « mire » est une scène d'essai ;
  dans le code, le nom est `test_scene`. Aucun autre design n'est modifié ; le plan peut dire « image
  d'essai » pour celle de `gpu-L3`.
- **La mesure de stabilité de C-11 attend O-18** (`image-finale.md`) : jusque-là, les mires prennent la
  part qui scintille.

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| les compteurs dont les mires ont besoin manquent aux designs (§15) | demandes écrites ; `mires-L1` vérifie à son ouverture ce que `ecs.md` et `frame.md` exposent, et s'arrête sur un manque plutôt que de le contourner |
| les images de lavapipe, WARP et Metal diffèrent | preuves relatives, seuils par chemin, plancher A/A par chemin |
| la machine de mesure sert au mainteneur | les mires qui chronomètrent ne tournent qu'avec son accord de moment (question 1) ; refus « machine pas au repos » |
| les mires se multiplient et coûtent trop de temps de contrôle | une par phénomène ; la CI aux portes seulement ; `test_scenes.batch.max` |
| un seuil « à mesurer d'abord » fixé sur un moteur encore lent fige la lenteur | il ne fait que baisser ; la règle 05 et C-10 restent au-dessus ; un défaut de performance se corrige (DEC-080), il ne se fige pas dans un seuil |

### 13.3 Ce qui reste à détailler

- **Les scènes exactes des familles de l'image** (§3.7) : par le design de chaque système, sur ce contrat
  (R7).
- **La valeur « images pour suivre un mobile »** de chaque passe qui garde une histoire : choix du design de
  la passe ; recommandation de ce design : zéro, comme le mainteneur l'a ordonné au moteur web ; la mire
  vérifie la valeur déclarée.
- **La charge GPU après P3** (le noyau de calcul de durée réglée) : à `mires-L6` puis au premier lot de
  calcul de `shaders-et-pipelines.md`.

### 13.4 Questions pour le mainteneur

1. **Quand les mires peuvent-elles prendre votre machine et votre écran ?** Une mire de cadence se joue en
   plein écran, de quelques minutes à une demi-heure pour une série, et rien d'autre ne doit tourner.
   *Recommandation* : (a) l'agent qui conduit les lance quand vous n'êtes pas sur la machine, après vous
   avoir prévenu, et jamais pendant que vous l'utilisez. Autres choix : (b) seulement la nuit ; (c) seulement
   à la fin d'un chantier.
2. **Faut-il refaire chaque mire dans Unreal pour comparer phénomène par phénomène ?** *Recommandation* :
   (a) non : la comparaison avec Unreal reste aux trois scènes de comparaison prévues (objets en mouvement,
   géométrie massive, traversée du monde) ; les mires jugent notre image contre la bonne image. Autre choix :
   (b) oui pour quelques mires choisies (par exemple les ombres et la lumière indirecte), ce qui demande de
   reconstruire ces scènes dans Unreal et de les y mesurer.
3. **Qui peut relever un seuil quand une mire devient plus sévère que nécessaire ?** *Recommandation* :
   (a) vous seul : un seuil ne fait que baisser, et le relever est un recul que vous acceptez. Autre choix :
   (b) l'agent qui conduit, avec la raison écrite au rapport.

---

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `mires-L1` **le contrat et le cœur** (part dès la validation) | la crate `t3dd_test_scenes` (ligne de `tools/crates.tsv` écrite par l'agent qui conduit) ; le contrat (§3.2) ; le constructeur de monde ; les comptes du cœur et la loi L-CONTENU ; les mires `idle-core` et `scale-core` en temps simulé, jouées en essais d'intégration sur les crates fusionnées (ECS, ordonnanceur, boucle), sans module ni hôte | `crates/t3dd_test_scenes/{Cargo.toml,src/lib.rs,src/contract.rs,src/builder.rs,src/laws.rs,src/core_scenes/**}`, `crates/t3dd_test_scenes/tests/core_scenes.rs` | ce design validé ; les compteurs de `ecs.md` et `frame.md` (vérifiés à l'ouverture, §15) | les essais de `mires-L1` (§12) verts, chacun vu rouge sous son mutant ; `tools/check.sh` passé |
| `mires-L2` **les mesures d'image** | FLIP en Rust, résidu de traînée, mémoire d'une découverte, part qui scintille, saut d'un niveau, ancre, recensement ; essais sur images synthétiques ; l'outil FLIP d'origine comme contrôle, lancé à part | `crates/t3dd_test_scenes/src/measure/**`, `crates/t3dd_test_scenes/tests/measure.rs` ; la ligne `pub mod measure` de `src/lib.rs` (accordée à ce lot) | `mires-L1` fusionné | les essais de `mires-L2` verts |
| `mires-L3` **le module et l'hôte** | le module `test_scenes` (commandes du §9, réglages, résultats, seuils qui ne font que baisser, plancher A/A), le programme `t3dd-test-scenes` sans fenêtre, l'étape `mires` de `tools/check.sh` (après l'amendement de `workspace.md`), `latency` inscrite par référence ; le manuel `docs/manual/test-scenes.md` | `crates/t3dd_test_scenes/src/{module.rs,commands/**,settings.rs,results.rs,thresholds.rs,catalogue.rs}`, `src/bin/t3dd-test-scenes.rs`, `crates/t3dd_test_scenes/thresholds/**`, `docs/manual/test-scenes.md` | `mires-L2` fusionné ; `core-L7b` (la façade) ; la marque bornée de `core.md` (§15) | `every_scene_turns_red_under_its_mutant`, `tighten_never_raises`, `quality_auto_is_refused`, `test_scenes_off_costs_nothing` verts ; parité C-8, couverture C-9 |
| `mires-L4` **le banc** | `bench/mires` : verrou, processus neuf par mire, une puis au plus `batch.max`, arrêt à la première rouge, première ligne, effacement ; `idle-core` et `scale-core` en temps réel (réveils, temps, exposants) ; sa fiche | `bench/mires/**` | `mires-L3` fusionné | le banc lancé sur la machine de mesure ; son JSON versé ; la fiche selon le gabarit |
| `mires-L5` **le repos de la fenêtre** | `idle-host` (comptes de la carte et de la présentation, puis temps au banc) | `crates/t3dd_test_scenes/src/host_scenes/idle.rs`, `tests/host_scenes.rs` | `mires-L4` ; `exemple-L1` | `idle_host_proof` et son mutant verts ; mesure au banc publiée |
| `mires-L6` **la cadence en plein écran** | `cadence-under-load` : la barre et la règle, la charge processeur, la charge GPU par copies, la lecture des marqueurs, le plein écran lu | `crates/t3dd_test_scenes/src/host_scenes/cadence.rs`, et ses lignes de `tests/host_scenes.rs` (accordées à ce lot) | `mires-L5` ; `presentation-L3`, `exemple-L1` | `cadence_*` verts ; la série des paires de charges jouée en plein écran sur la machine de mesure, publiée avec « plein écran : oui » |
| les lots des familles de l'image | une crate par famille, un lot par mire | nommés par `renderer.md`, `eclairage.md`, `upscaling.md` (P3), `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c), `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6), les designs de P10, `editeur.md` (P3b) | `mires-L3` et le premier lot du système jugé | la mire verte, son mutant rouge, avant la fusion de tout lot qui touche ce système (R7) |

`mires-L1` et `mires-L2` ne demandent ni fenêtre ni rendu : ils partent dès la validation de ce design,
dans l'ordre que l'agent qui conduit tient (DEC-266, DEC-285 : la place de l'optimisation du moteur déjà
écrit). Les autres attendent leurs dépendances ; aucun ne possède le fichier d'un autre.

---

## 15. Amendements

Aucun.

### Demandes aux autres designs

Ce design ne modifie aucun autre design. Ce qu'il leur demande, à trancher par un amendement de chacun :

| Design | Demande |
|--------|---------|
| `ecs.md` | les statistiques de nœud par système et par pas (lignes vues, blocs parcourus, blocs sautés, lignes écrites) lisibles par une commande ou dans `world.status`, sans coût quand personne ne les lit (§3.5) ; dire si un réglage existant fait lire tout le monde (mutant `scan_all`) `[à vérifier à l'ouverture de mires-L1]` |
| `frame.md` | le compte des lignes publiées vers le rendu par pas ; confirmer que `lockstep` rend la sortie fonction pure du numéro d'image pour une mire ; que `bench/scene-immobile-cpu` joue le monde d'`idle-core` |
| `gpu.md` | des comptes de travail par portée et par image (soumissions, groupes, sommets, arguments indirects relus, octets copiés), lisibles comme `gpu.timing.get` ; que `bench/scene-immobile-gpu` joue le monde d'`idle-host` |
| `presentation.md` | la fenêtre en plein écran à la définition native, demandée par commande `[à vérifier dans §9 de presentation.md]` ; la lecture des marqueurs depuis un module du même processus, sans passer par une commande ; que `bench/pacing` joue le monde de `cadence-under-load` sans charge |
| `render-graph.md` (P2, à écrire) | les comptes par passe ; couper et rallumer une passe par commande (l'isolement), sans compiler de pipeline (C-3) |
| `renderer.md`, `upscaling.md` (P3, à écrire) | le **mode de référence** (échelle 1, N échantillons, aucune histoire, aucun cache, déterministe) ; chaque passe qui garde une histoire **déclare** ses images d'histoire, ses images pour suivre un mobile et ses images d'oubli ; le recensement d'une image ; nommer `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots |
| `eclairage.md` (P3) | le banc de calibration de T-RND-28 prend FLIP dans `t3dd_test_scenes::measure` (un seul endroit) ; nommer `direct-light` et son lot |
| `niveaux-de-rendu.md` (P3) | les niveaux nommés listables par commande ; aucune mire ne se joue en `auto` |
| `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c) | nommer leurs mires du §3.7 et leurs lots ; `image-finale.md` : sa mesure de stabilité (O-18) se range dans `measure` |
| `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6) | nommer `object-detail` (fabrication des niveaux) et `world-detail` ; compter les cellules voulues non arrivées ; pour la bascule, la recommandation d'une seule règle d'erreur projetée (Q-3 de l'étude), que la mire départage ; EX-13 de l'étude (construction de chaque niveau à partir des objets d'origine, clé par contenu) |
| designs de P10 | nommer leurs mires (`texture-detail`, et les mires de P3c qu'ils étendent) |
| `editeur.md` (P3b) | le panneau des mires (§9, « Dans l'éditeur ») ; `editor-cadence` en plein écran |
| `core.md` | une clé du manifeste qui borne la marque d'un module (`development` ou `test` au plus) : `test_scenes` ne doit jamais pouvoir être `all` |
| `workspace.md` | l'étape nommée `mires` de `tools/check.sh`, jouée par la CI aux portes sur ses backends logiciels |

---

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
