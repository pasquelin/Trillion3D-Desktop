# frame — 3.8 Le point de service : un lot, pas le conducteur … 3.14 Ce que le design ne suppose pas de la machine (DEC-105) (partie 2/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

### 3.10 La scène immobile : la simulation s'endort et le dit

**Activation des systèmes** (déduite des accès, `ecs.md` §3.6) :

| Activation | Comment | Effet sur le sommeil |
|------------|---------|----------------------|
| sur changement (défaut, « réactif ») | le système ne lit que des données suivies | ne garde pas la piste éveillée |
| à chaque pas | il lit `SimClock`, qui change à chaque pas ; ou il est déclaré `always` | garde la piste éveillée |
| à une échéance | paramètre `WakeAt` : le pas où il veut être rappelé, ou une durée simulée après laquelle il veut l'être (ci-dessous) | la piste dort jusqu'à la plus proche échéance |

**Une échéance en durée, pour ne pas dépendre de la cadence (DEC-116).** `WakeAt::after(ticks)`
compte des pas : écrit pour 60 pas par seconde, « dans 60 pas » ne vaut plus qu'une demi-seconde à
120. `WakeAt::after_duration(duration_ns)` reçoit une durée **simulée** et la change en numéro de
pas au moment de l'appel, par l'ancre de cadence en cours (§3.3) : le premier pas dont le début
est au moins à l'instant demandé. Le calcul est en entiers, le même à chaque partie : le rejeu
reste exact. Une échéance déjà posée garde son numéro de pas si la cadence change ensuite ; le
manuel conseille la durée à tout code de jeu qui pense en secondes, et l'export web signale le
code qui compte en pas (§13).

Au nœud 10, la piste **s'endort** si : le pas n'a rien écrit, aucun système « à chaque pas » n'est
actif, aucune commande n'a été appliquée, et `frame.idle.sleep` est vrai. « Le pas n'a rien écrit »
se lit par `World::written_in(step: VersionRange, executed: &NodeSet) -> bool` de `ecs.md` (§3.6,
`5734fe3`), que le nœud de bilan appelle avec la plage de versions du pas et les nœuds exécutés :
O(types écrits par les nœuds exécutés), sans compteur partagé pendant les tâches. La version d'un
type n'est écrite que si une ligne a vraiment changé (une lecture à travers `TrackedMut`,
`set_if_changed` d'une valeur égale, une tranche récrite avec les mêmes valeurs n'écrivent rien) et
`SimClock` n'est pas comptée : un système « réactif » qui tourne sans rien changer n'empêche donc
pas la piste de s'endormir.

**Deux échéances au même pas** (CL-11). La file des `WakeAt` ne garde qu'un numéro de pas par
système, et le nœud de bilan n'en tire que le plus petit : elle ne décide d'aucun ordre. Deux
systèmes rappelés au même pas tournent dans ce pas, dans l'ordre que fixe le graphe (leurs accès,
puis leur rang dans le graphe), le même à chaque partie, quel que soit l'ordre où les échéances
ont été posées. Une échéance au pas d tourne au pas d, pas au suivant.

Sauter les pas k+1 … d-1 revient à les jouer : sans entrée changée, sans commande et sans système
qui dépende du temps, ils ne changent rien. Le numéro de pas saute, le temps simulé avance comme
s'ils avaient été joués, le rejeu donne le même monde. Une déclaration fausse se révèle par
`frame.idle.verify` (les pas sautés sont joués et toute écriture est signalée, avec les systèmes
qui ont écrit) et par `frame.idle.check`.

**Ce qui tourne, ce qui dort, ce qui réveille.**

| État | Ce qui tourne | Ce qui dort | Ce qui réveille |
|------|---------------|-------------|-----------------|
| piste **endormie** | rien de la simulation ; aucun lot ; aucune image | le conducteur ; les workers ; les threads de `link` | une commande (`WakeHandle`) ; l'échéance d ; la fin d'un travail de fond qui écrit (par une commande) ; en P2, une entrée ou une demande d'image du système |
| piste **en pause** | une commande lance un lot à zéro pas | idem | une commande ; `frame.step` |
| piste **éveillée sans rien changer** | un lot par pas, systèmes sautés par leurs plans ; **aucune image** : seul un pas publié qui a changé quelque chose fait dessiner (amendement 22 point 10 (b)) | les étages de sortie qui la montrent, mis au repos (amendement 22 point 10 (a)) | — |

**Ce qui tourne pendant une pause, et les trois horloges de la spec.** La spec décrit trois horloges
par monde (réelle, de jeu, hors pause) pour qu'un menu ou une caméra libre avancent pendant que le
jeu est en pause. Ici, une piste en pause ne joue **aucun** pas : son monde ne change que par une
commande. Ce qui doit bouger pendant la pause vit ailleurs, où il n'est pas en pause : un menu ou
une interface dans une autre piste ou dans l'interface (P3b), qui a son propre `SimClock` ; une
caméra libre dans l'étage de sortie, qui avance à chaque image par la présentation tardive (§3.12),
sans toucher au monde en pause. Le temps « hors pause » d'un monde est donc le `SimClock` d'une
autre piste, et le temps réel n'est jamais offert aux systèmes de simulation. Raison : un monde en
pause qui changerait quand même par des systèmes « hors pause » ne se rejouerait qu'en relevant
ces pas ; ici, une pause ne change rien, et le rejeu n'a rien à relever.

**Le journal sans interrogation (B6), retenu par `core.md` (`428e254`, §3.5).** Plus aucun
minuteur de vidage : celui qui écrit dans un anneau **vide** réveille le conducteur par
`WakeHandle`, et le conducteur poste la tâche de vidage. La condition du réveil est **tranchée**
(point 4 du tour d'accord) : pas « le conducteur dort », puisqu'il dort entre chaque réveil,
pendant le jeu aussi (§3.5) — la première écriture après chaque vidage le réveillerait, jusqu'à
une fois par pas et par thread écrivain —, mais **« la boucle est au repos »** : une valeur atomique « réveil armé », alignée, posée par le
conducteur quand plus aucun lot n'est en vol (toutes les pistes dorment ou sont en pause) et
retirée quand il en lance un ; l'écrivain qui voit son anneau passer de vide à non vide la lit
(une lecture relâchée) et, si elle est posée, l'échange contre « non armé » avant de réveiller.
**La forme, chez `core.md` (`ee9006c`)** : le journal, en couche 0, ne connaît pas `t3dd_frame` ;
il garde la valeur « réveil armé » et un `std::task::Waker` que chaque hôte lui pose à son lancement et retire à son arrêt (`core.md` amendement 25 point 205), posé au
démarrage (`hold_idle_waker`, puis `IdleWakerHold::set_waker`), construit depuis le `WakeHandle` de ce design (le réveil du
`Waker` appelle `WakeHandle::wake`) ; le conducteur arme et désarme par les crochets de service
de la façade, qui appellent `arm_idle_wake` et `disarm_idle_wake`. Pendant le jeu, une lecture de plus à la première écriture après un vidage, et aucun
réveil ; au repos, un seul réveil pour une rafale d'écritures.

**Réveils restants quand une piste dort** : la lecture de la pression mémoire, que `core.md` espace
jusqu'à 10 s au repos (`memory.pressure.idle_poll_max_ms`) : **0,1 réveil par seconde** venu du
socle ; rien d'autre de la part du moteur — le gardien du temps de l'ordonnanceur ne dort avec
échéance que pour un minuteur armé (`ordonnanceur.md` §3.9), et la topologie n'est pas relue au
repos (§3.8).

| Seuils proposés pour C-5 côté CPU (build sans instrumentation, `link` éteint) | Toute machine | Machine de mesure |
|----------------------------------------------------------------------------------|---------------|----------------------|
| pas joués, images produites, allocations, piste endormie ou en pause | **0** | 0 |
| réveils du processus vus du système, sur 60 s | **≤ 1 par seconde** en moyenne (0,1 attendu du socle ; la marge couvre ce que le système fait de son côté dans le processus) | idem |
| temps CPU du processus | publié | **≤ 1 ms par seconde** (0,1 % d'un cœur) |
| piste éveillée sans rien changer : CPU de tous les threads par pas | publié | ≤ 25 µs (3 ms par seconde à 120 pas par seconde, 0,3 % d'un cœur ; le double de 60 : c'est ce que le sommeil évite) |

Les seuils en **comptes** valent sur toute machine (DEC-105) ; celui en temps CPU vaut sur la machine
de mesure, et se vérifie contre le coût d'un réveil mesuré (Q-W5, ci-dessous), puis par
`bench/scene-immobile-cpu`. Règle de Q-W5 : si le réveil mesuré rend le seuil
en temps intenable au nombre de réveils permis, ce seuil en temps est revu au rapport de P1 ; les
seuils en comptes ne bougent pas. **Mesuré (Q-W5), sur la machine de mesure seulement : le seuil de C-5
est tenable** ; à un réveil par seconde, le processus consomme 12,1 µs de CPU par seconde (1,2 % du seuil
de 1 ms par seconde), un réveil coûte de 5,8 à 11,3 µs de CPU. Les autres plateformes restent à mesurer
par `bench/scene-immobile-cpu`.

**La boucle le dit.** `frame.status` rend, par piste, l'état, depuis quel pas, la prochaine échéance
et ce qui l'a posée, **les systèmes qui gardent la piste éveillée**, les pas sautés ; pour le
conducteur, ses réveils par seconde et leurs motifs. `frame.slept` et `frame.woke` le portent au
moment où l'état change.

### 3.11 Le rejeu exact

| Doit être identique | Pourquoi c'est le cas ici |
|---------------------|---------------------------|
| le document de départ et les sources d'identifiants | `core.md`, `scene.md` |
| la cadence et ses changements | réglage changé par commande, relevé avec son numéro de pas |
| les commandes des surfaces, chacune à son pas, dans son rang | nœud 1 ; ordre total `(piste, pas, rang)` ; celles des systèmes sont recalculées |
| les entrées, chacune à son pas (P2) | même mécanisme |
| en mode variable, la durée de chaque pas | relevée |
| des systèmes déterministes | aucun système de simulation ne lit le temps réel ; ordre fixé par les accès et par la clé des tampons différés (`ecs.md`) ; d'une machine à l'autre, `math.deterministic` |
| l'aléa | rangé dans le monde, sans état (`WorldSeed`, `Random`, `ecs.md` §3.17) |
| les actions de jeu, avec leur estampille | relevées une fois, à leur pas, avec joueur, numéro et origine (`commandes.md` §3.16) ; réimposées par le rejeu |

**Le périmètre de l'exactitude, écrit pour ne pas promettre trop** (DEC-136). « Exact » veut
dire au bit près **sur le même binaire et la même plateforme** : c'est ce que tiennent le rejeu,
les tests et l'accord solo contre pistes appariées (§3.15). D'une architecture à l'autre, le
bit près ne vaut qu'avec `math.deterministic` (`core.md` §3.12, qui dit ce que l'option garantit
et ce qu'elle ne garantit pas). Le multijoueur par défaut n'en a pas besoin : le monde qui fait
foi corrige les clients (DEC-136).

**Ne doivent pas** être identiques : l'écran, la cadence des images, le verrouillage de phase, D,
l'échelle de temps, le mode d'horloge, le nombre de workers, l'heure, le sommeil. Le test
`replay_is_exact_across_rates` (§12) le vérifie. Un script rejoué porte le numéro de pas de chaque
appel ; en `as_fast_as_possible`, une piste endormie saute au pas de la prochaine commande datée.

### 3.12 La latence, de l'entrée à l'image (B3)

**La chaîne, étape par étape.** Notations : T_s le pas nominal (8,3 ms à 120 Hz, la cadence par
défaut ; 16,7 ms à 60 Hz), T_i l'intervalle
entre deux images, d_s le retard de publication d'un pas (de son échéance à sa publication), D le
retard d'affichage, L_r le rendu complet (préparation, GPU, attente de présentation, balayage :
P2). « Premier effet visible » : la première image où l'entrée change quelque chose.

| Étape | `interpolate` à un pas de retard (première passe, à la Gaffer) | **`auto`, D mesuré** (défaut) | `latest` | `extrapolate` |
|-------|---|---|---|---|
| 1. attendre la frontière du pas suivant | 0 à T_s, moyenne T_s/2 | idem ; **verrouillé**, la frontière est placée D avant l'image | idem | idem |
| 2. calculer et publier le pas | d_s | d_s | d_s | d_s |
| 3. retard d'affichage | T_s | **D ≈ d_s + marge** (D ≥ d_s par construction) | 0 | 0 |
| 4. attendre le début de l'image | 0 à T_i | ≈ 0 verrouillé ; 0 à T_i sinon | 0 à T_i | 0 à T_i |
| 5. rendu complet | L_r | L_r | L_r | L_r |
| défaut visible | aucun | aucun | saccades quand R_i n'est pas un multiple de R_s | dépassements aux changements de direction |
| moyenne, 120 pas et 120 images par seconde (défaut), sans le rendu | 4,2 + d_s + 8,3 + 4,2 ms | 4,2 + 2 d_s + marge + ≈ 0 ms (verrouillé, α = 1) | 4,2 + d_s + 4,2 ms | idem |

À 120 pas et 120 images par seconde, avec un pas publié en 2 ms et la marge par défaut (1/16 de
pas, 0,52 ms) : `auto` ≈ 4,2 + 2 + 2,5 + 0 ≈ 8,7 ms avant le rendu, contre ≈ 4,2 + 2 + 8,3 + 4,2 ≈
18,7 ms pour l'interpolation à un pas de retard de la première passe, soit environ 10 ms plus tôt.
À 60 pas par seconde, la cadence que la passe précédente conseillait, `auto` donnait ≈ 8,3 + 2 + 3
≈ 13,3 ms : 120 pas par seconde retirent environ 4,6 ms, surtout sur l'attente de la frontière
(T_s/2). Ces chiffres sont des sommes de termes, pas des mesures ; d_s lui-même est mesuré.

**Face à l'app de référence, d'après la spec** (`core-boucle-de-frame.md`, sections 4 et 6, CL-9 ; rien n'est
mesuré) : les entrées sont pompées au début de la frame (attente moyenne d'une demi-frame), la
caméra est mise à jour à la fin du tick du monde, le rendu de cette frame se fait pendant que le jeu
calcule la suivante (le jeu peut avoir une frame d'avance sur le rendu), et la soumission au GPU
peut avoir deux frames de recouvrement dans le mode par défaut ; la spec conclut à une latence
d'entrée de plus d'une frame, non mesurée. L'app de référence n'a pas le pas de retard de l'interpolation, mais
il a ces frames de recouvrement ; ce design n'en ajoute aucune côté simulation (les étages se
recouvrent sans que l'image attende une frame de plus).

**Ce que le joueur pilote ne paie pas le pas fixe.** Trois moyens, du plus général au plus ciblé :

1. **le verrouillage de phase** (§3.9) : quand les cadences s'accordent, le pas qui lit l'entrée
   part juste avant l'image qui le montre ;
2. **le mode `latest`**, choisi par `auto` quand les pas sont au moins aussi fréquents que les
   images et verrouillés : aucun retard d'interpolation ; à 120 pas par seconde, c'est le cas
   de tout écran à 60 ou 120 Hz ;
3. **la présentation tardive** (`LatePresentation`), plus que la caméra : le jeu marque les entités
   que le joueur pilote (son personnage, l'arme qu'il tient, un objet qu'il traîne). Au début de
   chaque image, l'étage de sortie appelle une fonction **d'affichage seulement**, écrite par le
   jeu (P7), qui reçoit le dernier état publié et les entrées arrivées depuis la dernière frontière,
   et rend la transformation affichée. La simulation reste seule à décider (pas fixe, rejeu
   exact) ; l'écart entre ce qui est montré et ce que le pas suivant calcule se résorbe en
   `frame.late.blend_ticks` pas (par défaut `auto` : 33 ms, `frame.late.blend_span_ms`, convertis en
   pas à la cadence de la piste, DEC-224 ; §3.14). Pour ces entités, les étapes 1 à 3 disparaissent : il reste
   l'attente du début de l'image et le rendu. La caméra en est le premier cas (T-LAT-3).

**Comment on marque, comment on lit (règle n°3).** Les deux ensembles que l'étage de sortie
traite à part sont des **commutateurs** de l'ECS (un bit par ligne, `ecs.md` §3.5), déclarés par
`t3dd_frame` : `LatePresented` (présentation tardive) et `CpuInterpolated` (l'ensemble que
l'interpolateur du processeur suit, §3.9). Basculer un commutateur ne déplace aucune entité. Un
système les bascule par une écriture ; un agent ou un terminal par les commandes de l'ECS,
sans commande de plus ici : `component.enable` / `component.disable` (`type` = `LatePresented` ou
`CpuInterpolated`, `entity` ou un filtre `with`) pour changer l'ensemble, `entity.list` avec
`with` et `enabled` pour le lire, `component.describe` pour le décrire. Basculer l'un de ces commutateurs
marque la ligne à la version du nœud, et un basculement qui ne change rien ne marque rien
(confirmé par `ecs.md` §3.5, §3.7, `15dd586`) : une ligne qui bascule est donc publiée au pas par
le filtre de l'extraction (§3.9), même immobile, avec un bit d'entrée ou de sortie
d'ensemble dans les drapeaux de son enregistrement ; l'étage de sortie tient ses ensembles à jour
à partir de ces seuls enregistrements, en temps proportionnel aux bascules. `frame.status` donne
la taille de chaque ensemble. Défaut d'un projet : la caméra active porte `LatePresented`.

**Ce qui tranchera, en P2.** Depuis la seconde passe (étude `etude-affichage-latence.md` §7) : D se
mesure à partir de l'horloge de présentation (`PresentationClock`, §3.16), sur les vraies heures
d'affichage et de fin GPU, et non plus sur la sortie d'essai ; **l'entrée est datée par le système**,
pas au moment où le moteur la lit ; l'interface de la présentation tardive reçoit en plus **l'heure
d'affichage visée** de l'image (`LatePresentation::present`, §4). `presentation.md` définit le protocole de C-7 (marqueurs du moteur :
horodatage de l'entrée par le système, horodatage de la présentation) et le banc
`bench/latence`. Seuil proposé : **sur la même scène et à la même cadence d'images, latence
médiane et p99 de l'entrée au premier effet visible plus faibles que celles de l'app de référence**, pour la
caméra et pour le personnage du joueur, avec les réglages par défaut. Si le seuil est manqué,
l'ordre des remèdes est écrit : marge de D, puis présentation tardive par défaut pour le
personnage. La cadence par défaut des pas n'est plus un remède : elle est déjà de 120 (DEC-116) ;
un projet peut la monter encore, à ses frais de calcul.

**Ce que P1 fige, ce qu'il ne fige pas.** Figé : le pas dû au début de son intervalle, la mesure de
D, le mode `auto` et ses quatre cas, le format de publication, l'interface de la présentation
tardive (un canal de l'emplacement que la sortie remplit avant d'interpoler), la cadence par
défaut des pas (120, décidée par le mainteneur, DEC-116 ; réglable). Non figé : la marge de D,
les entités en présentation tardive par défaut, la place des entrées par rapport au nœud de
frontière ; P2 les tranche par la mesure.

### 3.13 Ce que P1 livre et mesure, ce qui est prévu pour P2

| | P1 livre et mesure sur `examples/p1-simulation` | P2 (`presentation.md`, `gpu.md`), P3 (`renderer.md`) |
|---|---|---|
| étages | la simulation et un **étage de sortie d'essai** à `frame.output.rate_hz` : il applique les emplacements, interpole sur le processeur l'ensemble inscrit et calcule une empreinte, comme le ferait la préparation d'une image ; `auto` y joue avec cette cadence | la préparation réelle, l'étage GPU, ses fins au port, la borne d'images en vol ; l'interpolation sur la carte graphique (P3) |
| cadence | pas en `realtime` ou `as_fast_as_possible` ; verrouillage de phase sur la sortie d'essai | cadence de l'écran, verrouillage sur l'instant de présentation, démarrage tardif d'une image |
| attente du conducteur | `ParkWaiter` ; depuis la seconde passe, `HelperSleepWaiter`, le repli sûr de Windows, écrit et testé par la CI (§3.16) | `ParkWaiter` sur un thread dédié (recommandé) ou la boucle d'événements du système ; sous Windows, l'attente à minuteur haute résolution réveillable, par la crate-frontière de la plateforme, dossier préparé ici (§10, DEC-154) ; **l'attente du système avant la lecture de l'entrée** (objet d'attente de DXGI, `present_wait`, lien d'affichage de Metal, bibliothèque de rythme d'Android) |
| entrées | aucune (des commandes) | lecture au plus tard, datation par numéro de pas au nœud 1, présentation tardive |
| mesures | C-2, C-5 côté CPU, recouvrement des étages, retard des pas sur leur échéance, D et ses images affamées, coût de la boucle, rejeu exact, extraction à 10³ … 10⁶ | P2 : C-5 côté GPU, C-6, C-7 face à l'app de référence, à la cadence par défaut de 120 pas par seconde (DEC-116) ; P3 : C-6 face à l'app de référence et C-10 sur CMP-1 (`bench/cmp-objets-dynamiques`) |

**Instrumentation (reçu de P0, DEC-093).** Dans un build instrumenté, le conducteur est le seul à
poser la marque de fin de frame du profileur : une par image quand un étage de sortie existe, une
par pas de la piste principale sinon, une marque nommée par piste pour les autres. Chaque lot,
chaque nœud exclusif et le cycle du conducteur ouvrent une zone. Les exceptions de DEC-093 valent
telles quelles ; les threads du client du profileur réveillent le processus pendant que la scène
dort : **C-5 se mesure sans instrumentation** (`05-criteres-chiffres.md`, règle 8).

### 3.14 Ce que le design ne suppose pas de la machine (DEC-105)

**Aucun défaut n'est une durée calculée à une cadence donnée ni un nombre de cœurs** : les bornes
de la boucle sont en pas, en fractions du pas, ou des règles sur `frame.sim.rate_hz` (§9). La
règle de forme, depuis DEC-116 : un **coût de calcul par pas** (budget de frontière, de service,
de projection) se dit en fraction du pas, et suit donc la cadence ; le **retard rattrapable**
avant l'abandon de temps, du temps réel perdu, se dit en durée, et ne bouge pas quand la cadence
change (§3.6). Les **fondus** de l'image (`frame.interpolation.blend_ticks`, `frame.late.blend_ticks`)
se disent aussi **en durée** depuis DEC-224 (question 5, option (a)) : un fondu est ce qu'une personne
voit passer dans le temps, il dure donc le même temps à l'écran à toute cadence. Les deux réglages
valent `auto`, déduit de `frame.interpolation.blend_span_ms` (67) et `frame.late.blend_span_ms` (33)
et de la cadence de la piste, arrondi à l'entier le plus proche, au moins 1 pas : 8 et 4 pas à 120
pas par seconde (rien ne change à la cadence par défaut), 4 et 2 à 60, 16 et 8 à 240 ; l'auteur peut
toujours poser un nombre de pas. Le code qui fond (`frame-L4`) lit un nombre de pas et ne change pas ;
la règle `auto` est à `frame-L6`. La fenêtre de mesure de D reste en pas, mesurée à plusieurs
cadences ; §9 dit sa durée à 120, et §13 ce qui reste à trancher par la mesure (TM-F5 pour la
valeur des fondus). La cadence des pas est un choix de gameplay, pas une donnée de la machine ;
la cadence de l'écran est lue (P2) et suivie (§3.9).

**La cadence n'est jamais baissée par le moteur.** Elle change ce que calcule la simulation (réglage
`simulation`) : le moteur ne la baisse pas de lui-même sur une machine qui ne tient pas 120 pas par
seconde. Il rattrape, puis abandonne du temps, et le dit (`frame.time_dropped`, `frame.status`) ;
c'est au projet (ou à une sortie, §13) de choisir une cadence plus basse.

**Sur une très petite machine** (un ou deux cœurs, un seul niveau ; la règle de `ordonnanceur.md` donne
alors un worker de frame et un worker de service, le conducteur à côté) :

- le cycle ne change pas : même nombre de réveils du conducteur par pas, mêmes lots ;
- le **recouvrement des étages devient logique, plus physique** : le lot de pas et le lot d'image
  tombent dans les files du même worker et s'exécutent l'un après l'autre ; aucun n'attend l'autre,
  ils se partagent le cœur. D s'allonge d'autant, mesuré, et l'image reste juste ;
- avec un seul worker de frame, le conducteur **enchaîne** le lot d'image derrière le lot de pas
  par `run_graph_after` quand les deux sont dus ensemble : un réveil de moins par image ;
- si le pas et l'image ne tiennent plus dans le pas nominal, le rattrapage puis l'abandon de temps
  s'appliquent, comptés et dits ; la simulation ralentit sur le temps réel au lieu de s'emballer.
  À 120 pas par seconde, le pas nominal n'a que 8,3 ms : une très petite machine y arrive plus tôt
  qu'à 60, et le moteur ne baisse pas la cadence pour autant (ci-dessus) ;
- **C-5 sans cœur libre** : une piste endormie ne lance rien, donc ses seuils en comptes tiennent
  tels quels (0 pas, 0 image, ≤ 1 réveil par seconde) ; quand le processeur est pris par d'autres
  programmes, les réveils du moteur restent ceux-là, seul leur délai grandit ;
- **quand le matériel change en marche** (mode basse consommation, cœurs retirés) : rien ici ne
  dépend du nombre de workers ; D suit la mesure ; l'ordonnanceur suit la topologie.

**Sur une machine de quatre cœurs d'un seul niveau** (la règle de `ordonnanceur.md` donne trois
workers de frame et un de service, le conducteur à côté, déclaré `Sleeping`) : c'est le cas
ordinaire en plus étroit. Le lot de pas et le lot d'image tournent en même temps sur des workers
différents ; un lot de service prend un worker de frame le temps de son budget, et les autres
pistes gardent les deux autres ; d_s et donc D s'allongent, mesurés. Rien ne change dans la
structure ni dans les défauts, qui sont en pas. Le banc `bench/frame-pipeline` passe aussi sous
ce profil (ordonnanceur réglé à trois workers de frame et un de service, §12).

**Sur un écran très rapide** (seconde passe, étude `etude-affichage-latence.md` §7) : la cadence de
l'écran suit l'écran, 240 ou 480 Hz, lue, sans plafond en dur (`frame.output.rate_hz` va jusqu'à
1 000, `frame.history.image_rate_ceiling_hz` jusqu'à 4 000) ; une image à 480 Hz dure 2,08 ms, et
l'attente du conducteur reste valable : elle règle l'heure de départ, sa précision se mesure et se
dit (§3.16) ; le banc `bench/frame-pipeline` a un cas à 480 Hz (sortie et pas, §12).

**Sur une très grosse machine** : plus de workers raccourcissent d_s et donc D ; rien d'autre ne
change. Le seul coût qui croît avec la population et pas avec les cœurs est la publication, bornée
aux entités qui ont bougé.

