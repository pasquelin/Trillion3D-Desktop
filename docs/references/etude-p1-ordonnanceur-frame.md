# Étude de la répartition du travail et de la boucle de frame (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140), écrite avant les 66 lots de P1. Elle relit
`docs/design/ordonnanceur.md` et `docs/design/frame.md` (états soumis, non validés) à la
lumière de ce qui se fait de mieux en 2026, et elle dit ce que chaque lot `ordonnanceur-*` et
`frame-*` doit prévoir dès maintenant. Elle n'écrit ni design, ni spec, ni code.

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, une publication ou un fichier du dépôt, dont le lien ou le
  titre est donné ;
- **inférence** : mon raisonnement pour notre moteur, à confirmer par un banc ;
- **non vérifié** : lu dans un résumé, de mémoire, ou page inaccessible. À traiter comme une
  piste.

**Aucun chiffre ci-dessous n'a été mesuré sur notre moteur.** Les chiffres publiés viennent
d'autres machines, nommées chaque fois quand la source les donne. Les chiffres d'un design du
dépôt sont ceux de ce design, qui les a lui-même marqués. Unreal n'est nommé que pour comparer.
Les requêtes envoyées sur internet ne portaient que le sujet technique. Date de la recherche :
2026-11-18. Beaucoup de pages d'éditeurs m'ont été rendues par un outil qui les résume : quand
c'est le cas et que le détail compte, je le marque « non vérifié ».

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

Décisions qui bornent le sujet (`docs/plan/decisions.md`) :

- **DEC-105** : le moteur ne suppose jamais la machine ; les nombres de workers sont une règle
  rejouée en marche. **DEC-141, DEC-142, DEC-148** : la machine du mainteneur n'est pas une
  référence ; Windows, Xbox, Linux, Android, macOS, iOS, PlayStation, ARM et x86-64, cœurs
  hétérogènes ou non, NUMA, plusieurs GPU sont des cibles à égalité ; aucun chemin n'est
  absent parce qu'on ne peut pas le mesurer ici.
- **DEC-101** : chaque fonction est un module ; éteint, il ne coûte rien.
- **DEC-108** : la classe de qualité de service du système est gardée pour les workers de frame
  (la politique à tourniquet reste un réglage, jamais le défaut). **DEC-116** : le monde avance
  à 120 pas par seconde par défaut. **DEC-130** : tout gain au-delà du bruit compte.
- **DEC-136** : tout est multijoueur par défaut ; la resimulation se joue en rafales de pas.

**La question.** Les deux designs répartissent le travail et conduisent la frame avec des
choix déjà poussés (files de vol fixes, graphe compilé, sommeil sans interrogation, pas dû au
début de son intervalle, retard d'affichage mesuré). Reprennent-ils les meilleures techniques
connues en 2026 ? Et, puisque la règle d'or (DEC-148) vise toutes les plateformes, que
manque-t-il hors de macOS ?

**Réponse courte.** Sur le cœur de l'ordonnanceur (files, vol, réveil, graphe) et sur la logique
du pas fixe (phase verrouillée, retard mesuré, présentation tardive), les designs sont au
niveau le plus haut que j'aie trouvé, et sur plusieurs points au-delà de ce que les moteurs
publient. Ce qui manque est **autour** : la précision de l'attente sous Windows, les
« conseils de performance » des systèmes mobiles, les domaines de cache et de mémoire,
l'allure d'image (frame pacing) multi-plateforme, les SDK de faible latence des fabricants,
et quelques mesures. Ce sont tous des points qu'un design écrit pour macOS laisse naturellement
de côté ; aucun ne demande de défaire une décision.

---

## 2. L'état de l'art, technique par technique

### 2.1 Les systèmes de tâches des moteurs

**Fibres (Naughty Dog, 2015).** Une fibre est un petit fil d'exécution que le programme
commute lui-même : un travail peut s'arrêter au milieu, attendre un compteur, et reprendre
sur un autre thread. Naughty Dog a refait son moteur autour d'un système de travaux à fibres
pour tenir 60 images par seconde sur PS4 (« Parallelizing the Naughty Dog Engine Using
Fibers », GDC 2015, Christian Gyrling ; résumé sur la page de la GDC Vault,
https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin) [source : page de
session]. Le moteur y est « centré sur la frame » (une frame = un groupe de travaux avec ses
mémoires) [source : même résumé]. **Notre cas** : les designs refusent les fibres, car changer
de pile exige du `unsafe` et lie mal l'arène de tâche et le journal au thread
(`ordonnanceur.md` §11). Le gain des fibres, attendre dans un travail sans bloquer, est repris
par le graphe (les dépendances sont des arêtes), les jalons et les enfants comptés.
[inférence] Pour un moteur dont les dépendances sont connues à l'avance (un pas = un graphe),
c'est suffisant ; la décision tient. Elle se rouvrirait seulement si du code de jeu
(P7) devait attendre un résultat au milieu d'une fonction ; Rust y répond par l'asynchrone sans
pile, déjà écarté pour son allocation par tâche.

**Graphes de travaux (Destiny, Frostbite, Cyberpunk).** Bungie a fait de presque chaque
système du moteur un graphe de travaux (GDC 2015, Barry Genova ; Tatarchuk, « Destiny's
Multithreaded Rendering Architecture ») [non vérifié : page de la GDC Vault et un site de fans,
slides non lues]. Le « FrameGraph » de Frostbite (GDC 2017, Yuriy O'Donnell,
https://www.gdcvault.com/play/1024612) est un graphe de **passes de rendu** avec ressources
transitoires [source : titre et plan de la session] : c'est une idée pour P3, pas pour
l'ordonnanceur. Une session de la GDC 2024 sur le système de travaux de Cyberpunk 2077
(https://schedule.gdconf.com/session/the-job-system-in-cyberpunk-2077-scaling-night-city-on-the-cpu/899530)
existe ; un résumé indique des compteurs comme dépendances [non vérifié : la page m'a été
refusée]. **Notre cas** : le graphe compilé une fois, réarmé sans allocation, avec des nœuds
exclusifs qui s'enchaînent sans réveil, est dans la même famille et va plus loin sur
l'allocation et les réveils (voir §2.5). [inférence]

**Sans thread principal (id Tech).** Des déclarations de développeurs d'id Software, rapportées
par la presse en 2020, disent que Doom Eternal n'a ni thread principal ni thread de rendu :
des travaux, un worker par cœur, et aucun cœur dédié à l'ordonnancement [non vérifié : presse,
second main, la page n'a pas pu être relue]. C'est la direction des designs (le conducteur de
frame « décide et dort », ne calcule pas).

**Files par worker, réveils entre workers (Unity).** Unity a remplacé en 2022.2 sa file
globale par une file par worker avec sémaphore (futex quand c'est possible) ; les workers
réveillent d'autres workers au lieu que le thread principal signale un sémaphore global ; chaque
worker prend d'abord dans sa file puis vole [source : Unity, « Improving job system performance
scaling in 2022.2 – part 2: Overhead », mars 2023,
https://unity.com/blog/engine-platform/improving-job-system-performance-2022-2-part-2]. Le même
billet donne, sur Windows 11 avec un AMD Ryzen 9 3950X : avec des travaux de 0,5 µs, la mise à
jour ne rejoignait le cas sans système de travaux qu'à 20 workers, et avec tous les cœurs elle
était presque deux fois plus lente ; à 1 µs, utiliser les 31 workers ne donnait presque aucun
gain [source : billet ; non vérifié : si ces courbes mesurent l'ancien ordonnanceur ou le
nouveau, le résumé que j'ai lu est ambigu]. **Leçon** : sous la microseconde, c'est la
granularité qui décide, pas la file. Les designs le savent déjà : plage coupée à la demande,
coût par ligne appris, « réveiller ou garder pour soi » (`ordonnanceur.md` §3.7, §3.20).

**ECS et graphes de systèmes (Bevy, Flecs).** Bevy 0.17 (2025) a rendu plus **prudent** le calcul
des conflits entre systèmes : il se fait sur la signature des fonctions, plus sur les
archétypes présents, parce que le coût de l'analyse dépassait le gain de parallélisme
[source : guide de migration 0.16 → 0.17, https://bevy.org/learn/migration-guides/0-16-to-0-17/].
Flecs insère des points de synchronisation d'après l'analyse des lectures et écritures
[non vérifié : documentation résumée]. **Notre cas** : le graphe de P1 calcule ses arêtes à la
compilation depuis les ensembles d'accès, hors frame, donc au même niveau que Bevy 0.17 sur ce
choix, sans payer l'analyse à chaque pas.

### 2.2 Les bibliothèques de tâches en Rust

| Bibliothèque | Ce qu'elle apporte | Réserves | Licence | Version lue |
|--------------|-------------------|----------|---------|-------------|
| `rayon` / `rayon-core` | la référence, portée `scope`, 662 millions de téléchargements (chiffre du design) | verrou et condition pour dormir, allocation par `scope.spawn`, pas de bandes de priorité, 32 cessions du cœur avant sommeil (lus par l'architecte, 1.13.0) | MIT/Apache | 1.13.0 |
| `chili` | ordonnancement par battement (Spice en Rust), fork-join | verrou global pour partager, thread de battement (lus par l'architecte) ; sur une somme d'arbre équilibré : AMD Ryzen 7 4800HS (8 cœurs), 1 023 nœuds : chili 3,4 µs contre rayon 51,1 µs ; 16,7 millions de nœuds : 13,6 ms contre 58,1 ms ; Apple M1 (8 cœurs), 16,7 millions : 11,2 ms contre 40,5 ms. **Une seule charge, deux machines** [source : README de `chili`, https://github.com/dragostis/chili] | Apache-2.0 ou MIT [source : même page] | 0.2.1 (design) |
| `forte` | battement, reprend l'API de rayon, asynchrone natif, né des besoins de Bevy | docs.rs affiche 1.0.0-alpha.4 du 2025-07-09 ; le design lit 1.0.0-beta.2 : écart de version à vérifier [non vérifié] ; l'auteur dit avoir réglé pour battre rayon sur les petites et moyennes charges et rester un peu derrière sur les grandes (billet de l'auteur, résumé) ; aucun banc indépendant trouvé | MIT/Apache | alpha/bêta |
| `bevy_tasks` | exécuteur asynchrone | une tâche allouée par lancement (lu par l'architecte, 0.20.1) | MIT/Apache | 0.20.1 |
| `crossbeam-deque` | file de vol, `Injector` | tampon qui grandit et rétrécit, bloc alloué tous les 63 éléments (lu par l'architecte) | MIT/Apache | 0.8.8 |
| `tokio` (contraste) | asynchrone, 10× plus rapide en 2019 par file locale fixe, emplacement « tâche suivante », au plus la moitié des workers qui cherchent | pensé pour des tâches d'entrées-sorties, pas pour des lots de calcul | MIT | — |

Toutes sont dans la liste blanche de `deny.toml` (MIT, Apache-2.0, BSD, ISC, Zlib, BSL-1.0,
CC0, Unicode-3.0) [source : `deny.toml` du dépôt]. Le choix du design (notre boucle, la
bibliothèque standard pour `park`/`unpark`, `crossbeam-queue` pour la file globale, `rayon-core`
et `chili` comme barres de vitesse) suit DEC-102 et je n'ai rien trouvé de mieux : aucune
bibliothèque publique ne cumule arène prêtée à chaque tâche, bandes de priorité, classes
relues, graphe compilé et zéro allocation. [inférence]

**Taskflow (C++)** est la référence des graphes de tâches : article « Taskflow: A Lightweight
Parallel and Heterogeneous Task Graph Computing System », IEEE TPDS, vol. 33 n° 6, juin 2022
(https://taskflow.github.io/papers/tpds21-taskflow.pdf) ; il présente un vol de travail qui
adapte le nombre de workers actifs au parallélisme généré [source : résumé de l'article].
Notre règle « au plus la moitié des participants cherchent » poursuit le même but.
Taskflow sert de repère publié, pas de dépendance (C++). Licence non relue [non vérifié].

### 2.3 Le vol de travail récent

- **Chase–Lev pour mémoires faibles** (Lê, Pop, Cohen, Zappa Nardelli, PPoPP 2013) : toujours
  la forme de référence sur ARM ; les designs l'emploient avec des emplacements `AtomicU64`
  (cité par le design, article non relu ici). Je n'ai trouvé aucune publication 2023-2026 qui la
  remplace pour des tâches **grosses** comme les nôtres (plages coupées en deux).
- **BWoS** (OSDI 2023, et non ATC : Wang et coll., « BWoS: Formally Verified Block-based Work
  Stealing for Parallel Processing ») coupe la file de chaque cœur en blocs : voleurs et
  propriétaire travaillent rarement sur le même bloc, ce qui allège les barrières du
  propriétaire ; le vol est probabiliste, proportionnel à la longueur des files ; la preuve
  est faite pour les mémoires faibles. Gains annoncés : 8 à 11× sur des micro-bancs, 1,25×
  sur un banc de ramasse-miettes Java, 1,26× sur du JSON en Go, 1,12× de débit pour un serveur
  HTTP sur Tokio [source : https://www.usenix.org/conference/osdi23/presentation/wang-jiawei ;
  le résumé ne donne pas le matériel]. [inférence] Notre charge pose **peu** de tâches (une
  plage de blocs se coupe en ⌈log₂ k⌉ moitiés) : le coût d'une file n'est pas ce qui limite
  un pas. BWoS vise des millions de petites tâches par seconde. **Non retenu pour P1** ;
  à mettre en concurrence dans le banc C (§6). Code et licence : non vérifiés.
- **Battement** (Heartbeat Scheduling, PLDI 2018) : créer du parallélisme seulement à
  intervalle. Le design prend la moitié de l'idée (couper à la demande). `forte` fixe le
  battement par défaut à 100 µs [source : docs.rs `forte`]. Ne pas ajouter le temps de
  battement : il demande un thread qui se réveille toutes les 100 µs, contraire à C-5
  (au plus un réveil par seconde au repos). [inférence]
- **File à opérations groupées** (arXiv 2603.05766, mars 2026, Kataru, Davarnia, Jannesari) : file
  pour un seul propriétaire et un seul voleur, dans un solveur ; sans rapport avec un
  ordonnanceur de frame [source : résumé arXiv].
- **Cœurs asymétriques** : le « work-mugging » (Torng et coll., ISCA 2016) laisse un gros cœur
  libre reprendre la tâche d'un petit cœur en cours, par interruption en espace utilisateur ;
  évalué en **simulation** sur 8 cœurs gros/petits ; l'article note que presque tous les
  ordonnanceurs réels ignorent l'asymétrie [source : https://www.csl.cornell.edu/~cbatten/pdfs/torng-aaws-isca2016.pdf].
  Impossible tel quel dans un programme normal ; l'idée utile est le **problème** : la fin d'un
  nœud attend le lot le plus lent, donc le lot qui a atterri sur un petit cœur. Voir §3, point 8.
  Je n'ai trouvé aucune publication 2023-2026 qui traite ce problème pour des cœurs gros/petits
  de PC ou de téléphone [non vérifié : recherche limitée].

### 2.4 Cœurs hétérogènes : ce que chaque système offre

| Système | Ce qu'il offre | Ce qu'il conseille | Source |
|---------|----------------|--------------------|--------|
| **Apple (macOS, iOS)** | cinq classes de qualité de service, `hw.perflevelN.*`, pas d'épinglage | classes plutôt que priorités POSIX ; réveiller seulement autant de workers que de travail ; pas d'attente active (elle occupe un gros cœur et bloque sa promotion) ; `yield` peut durer jusqu'à 10 ms ; un thread avec priorité brute sort de la qualité de service pour toujours ; cache de 128 octets | Apple Tech Talk 110147 (2021), https://developer.apple.com/videos/play/tech-talks/110147/ |
| **Android** | « Performance Hint » : une session par groupe de threads, avec durée visée et durée de travail réelle ; API thermique ; mode jeu | **ne pas poser d'affinité** : le système déplace les threads selon la charge récente ; le conseil évite la lenteur de montée en fréquence (environ 200 ms pour un gouverneur, d'après la page) ; session disponible Android 12 (Java) et 13 (NDK), préférence d'économie d'énergie Android 15 ; sur beaucoup d'appareils la création de session rend « rien » | https://developer.android.com/games/optimize/adpf ; .../performance-hint-api ; .../thermal ; en-tête C du NDK pour la session de conseil ; remarque d'un code de Firefox (résumé de recherche) |
| **Windows** | priorités de thread, **CPU Sets** (affinité « souple », compatible avec la gestion d'énergie, avec classe d'efficacité de chaque cœur, cœurs réservés à d'autres processus, valeur par défaut du processus), EcoQoS (opt-in, par thread ou processus) | Intel (guide Alder Lake, 2022) : l'affinité dure est rarement conseillée, lister tous les processeurs logiques, déplacer IA, physique, son vers les petits cœurs ; Microsoft : EcoQoS pour le travail de fond (le billet de 2021 annonce jusqu'à 90 % de puissance en moins, matériel non précisé) | Microsoft Learn « CPU Sets » (mis à jour 2025-07-14) ; Intel « Game Dev Guide for 12th Gen » ; billet Microsoft « Introducing EcoQoS » |
| **Linux** | gentillesse, affinité, `cpu_capacity` (ARM depuis longtemps ; **Intel hybride depuis le noyau 6.16**, patch d'avril 2025, fusionné dans la préparation 6.16), `sched_ext` (dans le noyau depuis 6.12) | `scx_lavd` crée des domaines par cache partagé, par type de cœur et par nœud mémoire ; il vise surtout les machines à un seul complexe | liste du noyau (patchew, avril 2025) ; docs.rs `scx_lavd` 1.1.0 ; exposé de C. Min, 2026-04-27 (résumé) |
| **Consoles** | topologie fixe, cœurs réservés au système | documentation sous accord de confidentialité | Xbox : pages publiques du GDK sur l'usage des cœurs ; PlayStation : rien de public [non vérifié] |
| **AMD à deux complexes (cache 3D)** | le pilote du fabricant « parque » un complexe quand Windows est en mode jeu | pas de guide public pour les développeurs trouvé | presse et forums, secondaire [non vérifié] |

[inférence] Deux conséquences. **Un**, sur mobile et sur PC hybride, le conseil du système
(session, qualité de service, CPU Sets) vaut mieux qu'un épinglage ; les designs le disent
déjà pour macOS (`tasks.pin_workers = off`), et le défaut `level` sous Linux est un
**ensemble** de cœurs, pas un cœur : cela reste compatible avec ce que dit Intel. **Deux**, ce
que les designs n'ont pas, c'est la **session de conseil** d'Android (aucune ligne ne la
mentionne) et la lecture des CPU Sets sous Windows (état des cœurs « alloués »).

### 2.5 Sommeil, réveil, énergie

- Les designs dorment avec `park`/`unpark` (futex sous Linux, `WaitOnAddress` sous Windows,
  sémaphore de libdispatch sous macOS d'après le design ; seul le dernier est vérifié par
  l'architecte dans le source de la bibliothèque standard ; Linux et Windows [non vérifié : je
  n'ai pas pu relire ces fichiers]).
- **Rotation avant sommeil, bornée en temps et étalonnée sur le coût d'un réveil de la machine** :
  conforme à Apple (attente active déconseillée, courte rotation si besoin) et plus fine que
  `rayon-core` (32 cessions du cœur). Aucun moteur public ne l'étalonne au démarrage à ma
  connaissance [non vérifié : absence de preuve].
- **Au repos** : aucun réveil périodique, 0,1 réveil par seconde avec les modules par défaut.
  C'est le style « sans tic » du noyau Linux (https://docs.kernel.org/timers/no_hz.html) étendu
  à la simulation (le moteur dort quand rien ne change) ; Bevy « réactif » et Unity
  `OnDemandRendering` ne coupent que le rendu [source : le design, tableau « État de l'art »
  de `frame.md`].
- **Minuteurs** : Apple recommande de donner une **tolérance** aux minuteurs pour que le
  système regroupe les réveils (guide d'efficacité énergétique, cité par `frame.md`, non relu
  ici) ; Linux a une « marge de minuterie » par thread dont la valeur du processus d'initialisation
  est de 50 µs [source : man `PR_SET_TIMERSLACK` ; la valeur par défaut d'un thread ordinaire est
  héritée : non vérifié]. Les designs n'ont pas de tolérance sur leurs minuteurs.
- **Montée en fréquence** : la page d'ADPF dit que les gouverneurs mettent de l'ordre de 200 ms
  à changer la fréquence (« DVFS »). Un travail de 2 à 3 ms toutes les 8,33 ms, après un repos,
  peut tourner longtemps à fréquence basse [inférence ; non mesuré chez nous]. Le « réveil
  d'avance » (`prewake`) du design réveille des workers, il n'agit pas sur la fréquence.

### 2.6 L'allure des images et la présentation

« Frame pacing » veut dire : les images arrivent à l'écran à intervalles réguliers. Ce que
chaque plateforme offre pour cela, tous les chiffres ou dates étant ceux des sources :

| Plateforme | Outil | Ce qu'il fait | Source |
|------------|-------|---------------|--------|
| Apple | `CAMetalDisplayLink` (macOS 14, iOS 17) | rythme par plage de cadence, latence d'image choisie (`preferredFrameLatency`), estimation de l'heure d'affichage ; Apple le conseille plutôt que `CADisplayLink` ; deux drawables acceptables sur macOS, pas sur iOS | page Apple + forums (résumé) |
| Windows | file d'attente d'images « attendable » de DXGI (`GetFrameLatencyWaitableObject`, latence maximale réglable, 1 dans l'exemple) | l'application attend un signal avant de rendre ; sans elle, la latence maximale effective est de 3 (exemple Intel) ; des fils rapportent des bogues avec le plein écran exclusif | Microsoft Learn ; exemple Intel (résumé) |
| Vulkan | `VK_EXT_present_timing` | l'application **demande** une heure de présentation cible et **reçoit** les heures réelles ; billet Khronos du 2025-12-04 : pilotes NVIDIA de développement disponibles, Mesa et Android 17 à venir ; remplace `VK_GOOGLE_display_timing` | Khronos ; Android (résumé) |
| Android | Swappy (bibliothèque de frame pacing), `Choreographer` | synchronise sur l'écran, utilise l'heure de présentation et des barrières pour éviter une file d'images | developer.android.com/games/sdk/frame-pacing |
| Faible latence, fabricants | NVIDIA Reflex (Streamline, ou extension Vulkan `VK_NV_low_latency2`), AMD Anti-Lag 2, Intel XeLL | un appel de **sommeil** placé avant la lecture des entrées, plus des **marqueurs** (début de simulation, début de soumission, présentation) ; la spec Vulkan dit : début de simulation **après** le sommeil | Vulkan registry ; GPUOpen |

Licences : le SDK Anti-Lag 2 est sous MIT [source : GPUOpen]. XeLL est livré dans XeSS 2.1, qui
dit fonctionner sur cartes NVIDIA et AMD seulement avec la génération d'images [source : presse] ;
sa licence est non vérifiée. Licence de Streamline/Reflex : non vérifiée. Ce sont des SDK
en C : `deny.toml` ne s'y applique pas ; ils entreraient par des crates-frontières ou des
modules à choisir (DEC-101, DEC-083).

**NVIDIA Reflex 2 (« Frame Warp »)**, annoncé au CES 2025 avec une baisse de latence promise
« jusqu'à 75 % » par NVIDIA, n'était toujours pas livré dans un jeu mi-2026 d'après la presse
spécialisée [source : NVIDIA ; hwbusters, overclock3d, rapportés par le moteur de recherche] :
ne pas en dépendre.

### 2.7 La latence d'entrée à l'image

La technique de fond est plus ancienne que les SDK : **échantillonner l'entrée le plus tard
possible** et **déformer l'image déjà rendue** d'après l'entrée la plus récente (John Carmack,
« Latency Mitigation Strategies », #AltDevBlog, février 2013 ; la presse en retient l'objectif
« moins de 20 ms » pour la réalité virtuelle) [source : copies de l'article ; je n'ai lu qu'un
résumé]. La « présentation tardive » du design (une fonction d'affichage seulement, qui reçoit
l'entrée la plus récente et rend la transformation montrée ; la simulation reste seule à
décider) est cette idée, sans l'artefact de déformation. Reflex 2 en est la version GPU
(§2.6). [inférence] Le design est donc au niveau de ce qui se fait de plus avancé ; le travail
GPU (déformer l'image rendue) est celui de P3.

### 2.8 Le pas fixe et l'interpolation

- **Référence ancienne** : « Fix Your Timestep! » (Gaffer On Games, 2004) : accumulateur et
  interpolation avec un pas de retard. Le design la dépasse : pas dû au début de son
  intervalle, retard d'affichage = retard de publication mesuré, verrouillage de phase quand
  les cadences s'accordent (§3.9, §3.12 de `frame.md`) [source : le design].
- **Moteurs actuels** : Godot 4 interpole la physique en gardant l'état précédent de chaque
  objet ; Bevy extrait vers un monde de rendu [source : design, tableau « État de l'art »].
  Le design ne garde rien pour un objet immobile et publie la téléportation avec le pas.
- **Fréquence élevée** : Riot (Valorant) tient 128 pas par seconde sur ses serveurs, et dit que
  sa contrainte la plus forte est le processeur : le travail d'un pas doit tenir en
  7,8125 ms, un jeu occuperait sinon un cœur entier ; un résumé secondaire parle d'une
  baisse du temps de pas de serveur de 50 ms à moins de 2 ms par refonte [source : Riot,
  « VALORANT's 128-Tick Servers », https://technology.riotgames.com/node/112 ; le chiffre
  50 → 2 ms est secondaire]. Leçon : une cadence haute est un choix payé en processeur ;
  DEC-116 l'a fait en connaissance de cause pour le bureau, la question reste ouverte pour les
  machines étroites (§9, question 3).
- **Écrans à cadence variable** : le design traite le cas « sans rapport simple » par
  interpolation avec D mesuré, **sans verrouillage**. [inférence] Sur un écran à cadence
  variable, on peut mieux faire : présenter **quand le pas vient d'être publié** (l'image suit la
  simulation, α toujours égal à 1), la limite haute étant celle de l'écran. Les API de
  rythme (Apple, Vulkan `present_timing`) sont faites pour cela ; je n'ai pas trouvé de moteur
  qui le publie comme mode. C'est un pari, voir §3, point 6.

### 2.9 Mesurer la régularité (la gigue)

Les mesures du design sont : retard des pas sur leur échéance (p99 ≤ 0,5 ms), images
affamées, histogramme des durées de pas, écart-type et 1 % le plus lent de l'intervalle entre
présentations (C-6). C'est solide. L'état de l'art ajoute :

- **PresentMon 2.x (Intel)** : le temps de **CPU occupé** et d'**attente CPU**, le temps de GPU
  occupé et d'attente, et une mesure d'« **erreur d'animation** » qui compare l'intervalle entre
  images affichées à l'intervalle de temps **simulé** que chacune représente ; cela dit si
  un mouvement est saccadé même quand le temps d'image est régulier [source : entretien
  GamersNexus avec Tom Petersen, https://www.gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion ;
  bêta d'août 2023 selon ComputerBase ; le nom exact des colonnes n'est pas vérifié]. Notre
  moteur connaît le temps simulé de chaque image affichée (c'est α et τ) : l'erreur d'animation
  se calcule **chez nous** sans l'outil d'Intel, sur toute plateforme. [inférence]
- **Génération d'images** (DLSS, FSR, XeSS) : l'image montrée n'est plus une image du moteur ;
  intervalle de présentation et intervalle d'affichage diffèrent. À prévoir pour P2. [inférence]
- Les bancs devraient aussi prendre : le **temps du premier pas après un repos** (§2.5), et
  l'**énergie par image**.

---

## 3. Ce qui fera de nous les meilleurs : la combinaison recommandée

### Ce qui est déjà au meilleur niveau (ne pas y toucher)

1. **Files de vol à capacité fixe** (Chase–Lev pour mémoires faibles), emplacement « tâche
   suivante » non volable, au plus la moitié des participants qui cherchent, masque
   « file peut-être non vide » : on retrouve et on dépasse Tokio (allocation nulle, bandes de
   priorité) ; BWoS et le battement ne résolvent pas un problème que nous avons.
2. **Réveiller seulement ce qu'il faut, en chaîne**, rotation étalonnée et bornée en temps,
   sommeil sans interrogation : en accord avec Apple et Unity 2022.2, et plus fin.
3. **Classes de qualité de service posées puis relues** (jamais en silence) : je n'ai trouvé
   aucun moteur ou bibliothèque qui relise ce que le système a pris.
4. **Graphe compilé une fois, réarmé sans allocation**, nœuds exclusifs enchaînés sur un même
   worker pour un seul réveil par lot de pas, fin anticipée, base de versions : plus loin que
   ce que publient Bevy ou Flecs sur le coût d'un pas vide.
5. **Coût par ligne appris, « réveiller ou garder pour soi »** : répond au constat d'Unity et
   d'Apple (sous la microseconde, la granularité décide) sans seuil en dur.
6. **Pas dû au début de son intervalle, retard d'affichage mesuré, verrouillage de phase,
   présentation tardive** : au-delà de « Fix Your Timestep! », dans la ligne de Carmack 2013.
7. **Une simulation qui dort quand rien ne change** : plus loin que le rendu « réactif » de Bevy
   ou d'Unity.
8. **Publication par pas des seules entités changées, interpolation sur la carte graphique à
   partir de deux états**, positions haute et basse pour les mondes loin de l'origine.
9. **Aucune dépendance à `unsafe`** pour tout cela, vérifiée sous `loom` : rare.

### Les dix recommandations (de la plus importante à la moins importante)

| N° | Recommandation | Gain attendu | Mesure |
|---:|----------------|--------------|--------|
| 1 | **Prévoir dès `frame-L2` une attente précise propre à Windows** : le conducteur qui dort 8,33 ms par `park_timeout` dépend de la résolution du minuteur système | pas à l'heure sous Windows, sans attente active | `prep-frame-attente` étendu |
| 2 | **Ajouter une cale « conseil de performance »** au planificateur (session de conseil d'Android, durée visée et durée réelle de travail), vide ailleurs | cœurs et fréquence bien choisis sur téléphone et tablette, sans épinglage | banc sur Android quand une machine existe |
| 3 | **Domaines de cache et de mémoire** dans la topologie (CCD, L3, nœuds NUMA), vol « domaine d'abord », groupes de workers par affinité souple | moins de trafic entre complexes sur AMD, Threadripper, EPYC, serveurs à deux sockets | règle pure testée sur topologies injectées ; banc `bench/ordonnanceur` « domaines » plus tard |
| 4 | **Lire les CPU Sets sous Windows** (classe d'efficacité, cœurs alloués) et donner une chaîne de repli à la capacité sous Linux (noyau 6.16 pour Intel hybride) | topologie juste sur PC hybride | test de lecture ; banc |
| 5 | **Crochets d'allure d'image communs** : une « horloge de présentation » (cadence, plage variable, heure prévue, heure réelle) pour Apple, DXGI, `present_timing`, Android, plus des **marqueurs** pour Reflex, Anti-Lag 2 et XeLL, optionnels | P2 n'aura pas à amender `frame.md` ; latence plus faible sur NVIDIA, AMD, Intel | `bench/latence-entree` (P2) |
| 6 | **Un cas « écran à cadence variable : suivre la simulation »** dans le mode `auto` | α = 1, latence minimale sur écran variable | `bench/frame-pipeline` à cadence variable (la machine de référence en a un) |
| 7 | **Élargir les bancs** : « erreur d'animation », temps du premier pas après repos, énergie par image, profils à 2, 4 et beaucoup de cœurs | trouver les défauts que la moyenne cache | bancs `frame-L8`, `ordonnanceur-L6` |
| 8 | **Règle de fin de nœud pour les machines à cœurs inégaux** : les derniers lots d'un nœud ne vont qu'aux workers de la famille rapide, quand la famille de service aide | fin d'étape plus courte sur PC hybride | banc « queue » à mesurer ; sinon retirer |
| 9 | **Tolérance sur les minuteurs de service** (regroupement des réveils) et **pause du travail de fond** quand l'énergie ou la température le demandent, sur toutes les plateformes qui les donnent | énergie, chaleur | banc « repos » ; test de pause |
| 10 | **Ne pas changer** : Chase–Lev, plage coupée, pas de fibres, pas de BWoS ni de battement à thread, hors décision d'un banc élargi (C et D) | éviter de la complexité sans gain | bancs C et D élargis |

**Pourquoi cette combinaison bat ce qui existe.** Unreal fixe ses nombres de workers par une
formule figée, plafonnée sous macOS, et lit ses réglages de threads au démarrage (constats
`TSK-F6`, `TSK-F7`, `TSK-F18` de la spec du dépôt). Unity, Bevy et les bibliothèques Rust
traitent bien l'un ou l'autre : files par worker, graphe, sommeil. Aucun, à ma connaissance,
ne cumule : règle de workers rejouée en marche, classes relues, graphe sans allocation avec
enchaînement sans réveil, **et** un pas fixe à retard mesuré avec phase verrouillée.
[inférence : absence de preuve du contraire, pas preuve d'absence]. Les recommandations ci-dessus
ajoutent ce qui rend cette combinaison **portable** : l'attente juste sous Windows, les conseils
de performance mobiles, les domaines de cache, les crochets d'allure.

**Ce qui reste un pari, à mesurer avant de choisir** : le placement réel par classe sous macOS
(partie A), le défaut `COUNT_HARDWARE_THREADS`, la règle de queue (rec. 8), le cas « suivre la
simulation » (rec. 6), l'effet du conseil de performance sur Android (rec. 2), la valeur de
l'attente active sous Windows.

---

## 4. Ce que les designs doivent prévoir dès maintenant, lot par lot

Pour chaque lot : **ce qu'il fait**, **ce que l'état de l'art ferait mieux**, **le changement
proposé**, **sa preuve**. Les lots d'`ordonnanceur.md` §14 et de `frame.md` §14 sont repris tels
que `docs/plan/P1-lots.md` les nomme. Je ne touche à aucun design ; c'est à l'architecte de
choisir.

### Lots de l'ordonnanceur

**`ordonnanceur-L0` (manifestes).** *Fait* : manifestes des deux crates, toutes les dépendances
(`gdt-cpus` 0.2606.1, `objc2`, `objc2-foundation`, `atomic_refcell`, `loom`…). *Mieux* :
`gdt-cpus` est jeune (créée en mai 2025 d'après le design) et c'est la seule voie sûre pour la
topologie sur trois systèmes. *Changement* : aucun ; ajouter au dossier de risque que ses
interfaces Windows ne lisent pas l'état « alloué » des CPU Sets (voir L1). *Preuve* :
`tools/check.sh` et `cargo deny`. **Au meilleur niveau.**

**`ordonnanceur-L1` (topologie, classes).** *Fait* : `read_topology`, `plan_workers` (fonction
pure), classes posées puis relues, lecture de l'énergie. *Mieux* :
(a) **domaines** : la topologie range par niveau de cœur, pas par groupe de cache ni par nœud
mémoire. Sur un processeur à deux complexes (cache 3D sur un seul, chez AMD) ou un serveur à
deux sockets, « le niveau » ne dit pas quels cœurs partagent un cache [inférence ; Linux
`scx_lavd` sépare justement par cache partagé, type de cœur et nœud mémoire : docs.rs] ;
(b) **Windows** : lire `GetSystemCpuSetInformation` (classe d'efficacité de chaque cœur, drapeau
« alloué à un autre processus », « alloué au processus ») au lieu de supposer que tous les
processeurs listés sont à nous [source : Microsoft Learn, « CPU Sets »] ; un processus qui
demande un CPU Set exclusivement alloué à un autre est ignoré en silence selon la même page :
c'est exactement le « refus en silence » (CL-15) que le design combat ; (c) **Linux** : la
capacité relative de chaque cœur n'est exposée sur Intel hybride que depuis le noyau 6.16
(patch d'avril 2025) [source : liste du noyau] ; sur un noyau plus ancien le design tombe
déjà sur « noms seulement » : l'écrire comme chaîne de repli explicite (capacité, puis
fréquence maximale, puis type de cœur, puis noms) [inférence] ; (d) **Android** : la topologie
des téléphones est asymétrique à trois niveaux fréquents ; le conseil de Google est de ne pas
poser d'affinité (§2.4). *Changement* : `CpuTopology` porte des **domaines** (groupe de cache,
nœud mémoire) ; `plan_workers` rend en plus une **affectation de workers à des domaines** (pure,
sans matériel) ; les 22 topologies injectées passent à une trentaine, dont : deux domaines de
cache dont un plus gros ; deux nœuds mémoire ; trois niveaux sur téléphone ; Windows avec cœurs
« alloués ailleurs ». *Preuve* : test de la règle sur la table étendue et sur tirages
aléatoires (déjà prévu) ; aucun matériel requis.

**`ordonnanceur-L2` (noyau d'exécution).** *Fait* : files fixes, files globales, masques,
participants, vol, sommeil, étalonnage de la rotation, threads attachés, `WorkerLocal`.
*Mieux* : (a) **ordre de vol** : aujourd'hui départ au hasard parmi les files non vides ; avec
des domaines, voler **d'abord dans son domaine** puis ailleurs après `tasks.steal_retries`
échecs (technique standard de localité) [inférence] ; (b) **cale de conseil** (rec. 2) : le
planificateur reçoit déjà la période d'image visée (`set_target_frame_period`) ; il lui manque
le chemin retour de la **durée de travail réelle** d'une frame ; (c) **attente du gardien du
temps** : sur Windows, `park_timeout` a une précision de la milliseconde au mieux (la fonction
`WaitOnAddress` prend des millisecondes entières [source : Microsoft Learn]) ; pour des minuteurs de
service c'est suffisant, à écrire ; (d) **file** : garder Chase–Lev (§2.3). *Changement* :
un champ « domaine » par participant (lu de L1), l'ordre de vol « domaine d'abord » sous
réglage `tasks.steal.domain_first` (`auto` : actif quand la topologie a deux domaines ou plus
**et** que les workers sont groupés par affinité souple) ; un trait `PerfHintSink` (créer,
rapporter une durée, fermer), vide par défaut ; la phrase sur la précision. *Preuve* : tests
sous `loom` déjà prévus, plus `domain_first_steals_local_then_remote` sur topologie injectée ;
banc `prep-ordonnanceur` C élargi (§6).

**`ordonnanceur-L3` (graphe).** *Fait* : compilation, liaison, installation sans verrou,
nœuds exclusifs, enchaînement sans réveil, `EndRun`, plage coupée à la demande. *Mieux* :
**l'ordre des nœuds prêts** est l'ordre de déclaration (rang topologique stable) ; une liste
d'ordonnancement classique prend d'abord le nœud dont le **chemin restant le plus long** est le
plus long, avec les coûts appris (le design les a déjà : coût par ligne) [inférence : technique
classique d'ordonnancement de graphes, non sourcée ici]. Le gain n'existe que si un pas a
des branches de durées très inégales ; sur une chaîne de cinq nœuds exclusifs séparés de
phases larges, il est faible. *Changement* : **aucun en P1** ; noter l'idée comme piste dans
« non figé » ; la mesurer dans `bench/ordonnanceur` « équilibrage » une fois les coûts appris
disponibles. *Preuve* : banc ; à garder seulement si l'écart dépasse le bruit (DEC-130).
**Au meilleur niveau pour le reste** (fin anticipée, base de versions, installation).

**`ordonnanceur-L4` (voies, minuteurs, travaux de fond).** *Fait* : séquenceur/limiteur,
minuteurs, `JobRunner`, tâches bloquantes plafonnées. *Mieux* : (a) **tolérance des minuteurs**
(§2.5) : chaque minuteur a une période ou une échéance exacte ; Apple conseille de déclarer
une tolérance pour que le système regroupe les réveils ; le gardien du temps peut regrouper les
minuteurs proches ; (b) **travail de fond et énergie** : le design lit le mode basse consommation
et l'état thermique sous macOS, mais ne dit pas que le travail de fond (bande `Deferred`)
**ralentit ou s'arrête** quand le système est chaud ou en économie d'énergie ; Android a une
API de « marge thermique » (valeur ≥ 1,0 = limitation sévère, appel limité à environ un par
seconde, prévision possible) [source : developer.android.com/games/optimize/adpf/thermal].
*Changement* : champ `tolerance` d'un minuteur (défaut : une fraction de sa période, réglage) ;
règle « le travail de fond cède quand l'état d'énergie dit `pressé` », sous réglage
`tasks.background.respect_energy` (défaut oui) ; l'état d'énergie devient un **fait**
multi-plateforme (`power.thermal_state` existe ; ajouter l'alimentation de téléphone et
l'état Android). *Preuve* : test `timers_coalesce_within_tolerance` (nombre de réveils),
`background_yields_when_hot` ; banc « repos » avec modules par défaut.

**`ordonnanceur-L5` (commandes, diagnostics, sonde).** *Fait* : `task.*`, durée par nœud,
sonde d'allocation. *Mieux* : rendre visibles les domaines, la session de conseil et la
précision de l'attente. *Changement* : `task.worker.list` ajoute le domaine ; `task.status`
ajoute l'état de la session de conseil (absente, active, refusée) ; `task.topology.get` ajoute
la chaîne de repli de la capacité (laquelle a servi). *Preuve* : test de parité des commandes
(déjà prévu).

**`ordonnanceur-L6` (banc annoncé).** *Fait* : `bench/ordonnanceur`, harnais de D, partie
« canaux ». *Mieux* : voir §6. *Changement* : ajouter les parties « queue » (rec. 8),
« domaines » (rec. 3, conçu, non mesuré sans machine), et intégrer `forte` et `bevy_tasks` à la
barre de D. *Preuve* : fiche de banc publiée avec la machine et le commit.

### Lots de la boucle de frame

**`frame-L0` (squelette).** *Fait* : modules déclarés, fichiers vides, options `paired-tracks` et
`rollback`. *Mieux* : prévoir un module `pacing` (horloge de présentation, marqueurs), pour que
P2 ne rouvre pas la crate. *Changement* : un répertoire `src/pacing/` créé vide, décrit en une
ligne dans `frame.md` §3.13. *Preuve* : `tools/check.sh`.

**`frame-L1` (temps et pistes).** *Fait* : temps entiers, ancre, rattrapage, abandon, pistes.
**Au meilleur niveau** : le temps simulé en entiers de 128 bits, aucune dérive, rattrapage en
durée. *Changement* : aucun. Une remarque : le rattrapage `catchup_span_ms` (67 ms) est
borné en durée ; sur un téléphone qui sort d'une mise en veille de plusieurs secondes,
l'abandon est le bon comportement [inférence].

**`frame-L2` (conducteur).** *Fait* : cycle, `ConductorWaiter`, `ParkWaiter`, port de fin, lots.
*Mieux* : (a) **attente sous Windows** : la fenêtre de 8,33 ms (120 Hz) est du même ordre que la
résolution par défaut du minuteur (15,6 ms selon un site de la communauté, PCGamingWiki ;
Microsoft dit seulement « résolution par défaut du système ») ; depuis Windows 10 version 2004
la demande de résolution est **par processus** et, depuis Windows 11, n'est plus garantie quand
la fenêtre est masquée ou invisible [source : Microsoft Learn, `timeBeginPeriod`]. La bibliothèque
standard de Rust a adopté pour `thread::sleep` sous Windows un **minuteur haute résolution** (Windows 10
1803 et après), avec repli sur `Sleep` [source : source de la bibliothèque standard, via
googlesource] ; le projet `winit` a quitté `SetTimer` pour la même raison (« retard jusqu'à 15 à
16 ms », demande de fusion n° 3950) ; en revanche, rien ne dit que `park_timeout` en profite
[non vérifié : fichier de la bibliothèque standard non relu]. Le design écrit déjà « minuterie à
haute résolution `[à vérifier en P2]` » (§3.13) : **il vaut mieux l'écrire maintenant dans le
contrat** ; (b) **réveil par un autre thread** : un minuteur haute résolution de Windows ne
se réveille pas par `unpark` ; il faut attendre **deux** objets (le minuteur et un événement),
ce qui demande un appel système (pas de bibliothèque sûre trouvée qui le fasse : `spin_sleep`
dort sans pouvoir être réveillé [source : docs.rs ; licence non vérifiée]), donc un dossier
d'`unsafe` (DEC-083) ; (c) **marqueurs** : points où Reflex, Anti-Lag 2 et XeLL veulent un
appel (§2.6). *Changement* : `ConductorWaiter` doit dire sa **précision mesurée**
(`frame.status`), et le design écrit « Windows : implémentation propre, minuteur haute
résolution plus événement, dossier en P2 » ; un trait `PacingMarkers` (vide) appelé aux points
« début de simulation », « fin de simulation », « début de préparation du rendu », « fin »,
« présentation » ; aucune dépendance. *Preuve* : `prep-frame-attente` étendu à Windows et
Linux (précision de `park_timeout`, de `sleep`, du minuteur haute résolution) dès qu'une
machine existe ; test `waiter_precision_is_reported`.

**`frame-L3` (gabarit du pas, service).** *Fait* : nœuds exclusifs du pas, lot de service
S1 à S6, budget. **Au meilleur niveau.** *Changement* : aucun. Point à noter : le lot de service
est le bon endroit pour lire l'état d'énergie et le conseil thermique (il tourne hors des pas,
sans coût au repos).

**`frame-L4` (publication, interpolation, cadence).** *Fait* : enregistrement de 64 octets,
interpolation, D par centile, `auto`, verrouillage de phase, présentation tardive. *Mieux* :
(a) **cinquième cas de `auto`** : écran à cadence variable, suivre la simulation (§2.8) ;
(b) **entrée d'une horloge de présentation** commune plutôt que la seule interface Apple citée
(§3.9 du design) ; (c) **génération d'images** : l'image affichée n'est plus celle du moteur,
D et α doivent savoir que l'affichage final est plus fréquent que la présentation [inférence].
*Changement* : le design écrit l'entrée `PresentationClock` (cadence nominale, plage variable,
heure prévue de présentation, heure réelle rapportée, état de la génération d'images) comme
**contrat** ; `auto` gagne le cas variable « suivre la simulation », actif seulement si
l'horloge de présentation le permet ; `frame.interpolation.mode` gagne `follow_sim`. *Preuve* :
`interpolation_*` sur horloge simulée à cadence variable ; `bench/frame-pipeline` partie
« variable » (déjà prévue, à cadence variable simulée).

**`frame-L5` (sommeil).** *Fait* : bilan, activations, `WakeAt`, sommeil, réveil. **Au meilleur
niveau**. *Changement* : une remarque, `WakeAt::after_duration` en temps réel peut utiliser la
tolérance des minuteurs (L4 de l'ordonnanceur) quand la piste dort longtemps.

**`frame-L6` (commandes, réglages, historique).** *Fait* : §9. *Changement* : réglages
`frame.pacing.vendor_sleep` (`off`, `auto`), `frame.pacing.markers` ; `frame.status` donne la
précision de l'attente et l'état de l'horloge de présentation ; le manuel dit les défauts par
plateforme. *Preuve* : `frame_settings_declared`, `frame_commands_reachable`.

**`frame-L7` (exemple et rejeu).** *Fait* : piste principale, sortie d'essai, rejeu exact.
*Changement* : ajouter à l'exemple un mode « repos puis reprise » (une seconde de repos, puis
120 pas) pour le banc « après repos » ; sinon aucun. *Preuve* : `replay_is_exact_across_rates`
inchangé.

**`frame-L8` (bancs).** *Fait* : C-5 CPU, `bench/frame-pipeline`. *Mieux* : voir §6 ; ajouter
l'**erreur d'animation**, le CPU occupé et l'attente, le temps du premier pas après repos,
l'énergie par image, des profils « un cœur », « quatre cœurs » (déjà prévus) et « beaucoup de
cœurs ». *Preuve* : fiche de banc, avec machine et commit.

**`frame-L9` et `frame-L10` (multijoueur).** *Fait* : pistes appariées, rafales de resimulation,
bancs. Hors de mon sujet central ; deux notes. (1) Une rafale de 24 pas à 120 pas par seconde
est un pic de travail de 4,2 ms visé par le design : c'est le cas où la **session de
conseil** d'Android servirait le plus (annoncer la durée avant la rafale) [inférence].
(2) La rafale va en bande `Urgent`, ce qui est cohérent avec la règle « la priorité avant la
localité » ; rien à changer.

**Autres lots touchés.** `core-L7` (la façade crée le planificateur) : y brancher la cale de
conseil quand elle existe. `core-L3` (`t3dd_alloc`) : sur une machine à plusieurs nœuds
mémoire, l'arène de chaque participant doit être **première touchée** par son propre thread
(Linux et Windows le font par défaut à la première écriture ; à vérifier au banc) [non vérifié].

---

## 5. Où le reste se range dans le plan

| Sujet | Chantier | Pourquoi là |
|-------|----------|-------------|
| Attente propre à Windows (minuteur haute résolution plus événement) | **P2**, `presentation.md`, avec un dossier d'`unsafe` (DEC-083) | demande un appel système ; le contrat se pose en P1 |
| Session de conseil d'Android, API thermique | **P2/P7** : `application-native.md` ; dossier d'`unsafe` pour l'API native (aucune crate Rust dédiée trouvée) | demande l'API native d'Android |
| Horloge de présentation de chaque plateforme (Apple, DXGI, `present_timing`, Android) | **P2**, `presentation.md` | c'est là que vit l'écran |
| SDK Reflex, Anti-Lag 2, XeLL | **P2**, modules au choix (DEC-101), après vérification des licences | SDK en C, hors de la liste blanche des crates |
| Mode `follow_sim` : décision de défaut | **P2**, après mesure sur un écran à cadence variable | dépend de l'écran |
| Domaines, NUMA, CCD : la règle pure | **P1** (`ordonnanceur-L1`/`L2`) | testable sans matériel |
| Domaines : mesure | plus tard, quand une machine Linux ou Windows à plusieurs domaines existe | DEC-148 : conçu, non mesuré |
| Déformation d'image tardive côté GPU | **P3**, `renderer.md` | travail de rendu |
| Interpolation GPU de seuil | **P3** (déjà prévu par `frame.md`) | — |
| Énergie par image, mesure de gigue complète | **P2** et **P3** (C-6, C-7, C-10) | demandent l'écran |
| Cadence de simulation par plateforme | **P2/P7**, couche « plateforme » des réglages, après le banc d'énergie | question 3 |

---

## 6. Les bancs de préparation à écrire avant de choisir

Tous suivent `bench/README.md` et `docs/plan/P1-bancs-preparatoires/` : projet autonome,
`unsafe_code = "forbid"`, machine, commande et commit publiés. **Un seul banc à la fois.**
Aucun n'est lancé par cette étude.

| N° | Banc | Question | Sur la machine de référence ? | Règle de décision proposée |
|---:|------|----------|-------------------------------|----------------------------|
| B1 | `prep-frame-attente`, partie « Windows et Linux » | précision de `park_timeout`, de `sleep` et d'un minuteur haute résolution à 120 Hz ; marge de minuterie par défaut sous Linux | **non** : Windows et Linux sont absents ; écrit maintenant, joué dès qu'une machine existe (conçu, non mesuré) | si p99 du retard ≤ 250 µs sans dérive, l'attente seule suffit ; sinon l'attente propre à la plateforme est obligatoire |
| B2 | `prep-ordonnanceur` D élargi | `forte` et `bevy_tasks` ajoutés à `rayon` et `chili` sur les quatre charges | oui | les chiffres deviennent la barre de `bench/ordonnanceur` (déjà prévu) |
| B3 | `prep-ordonnanceur` C élargi | file de type BWoS (blocs) contre Chase–Lev contre `crossbeam-deque`, **sur une charge à peu de tâches (plages coupées)** et sur une charge à millions de petites tâches | oui | si l'écart est dans le bruit sur la charge réelle, garder Chase–Lev (DEC-130) |
| B4 | `bench/ordonnanceur`, partie « queue » | durée de fin de nœud quand la famille de service (cœurs lents) aide la frame ; avec et sans la règle « derniers lots aux workers rapides » | oui (8 + 4) et plus tard sur un PC hybride | adopter la règle si elle raccourcit la fin de nœud au-delà du bruit |
| B5 | `bench/ordonnanceur`, partie « domaines » | vol « domaine d'abord » contre vol au hasard sur deux complexes ou deux sockets | **non** : conçu, non mesuré | garder si l'écart dépasse le bruit |
| B6 | `bench/frame-pipeline`, partie « après repos » | durée du premier pas, puis des suivants, après 0,2, 1 et 5 s de repos, à 120 pas par seconde, avec et sans réveil d'avance | oui | si le premier pas dépasse deux fois le suivant, étudier un maintien de fréquence (conseil du système) |
| B7 | `bench/frame-pipeline`, partie « allure » | écart-type et centiles de l'intervalle entre présentations, **erreur d'animation** calculée chez nous (temps simulé contre temps affiché), à 60, 120, 240 Hz et sur écran à cadence variable, `auto` contre `follow_sim` | oui (écran de la machine) | adopter `follow_sim` par défaut sur écran variable s'il fait mieux |
| B8 | `bench/frame-pipeline`, partie « énergie » | énergie par image à 120 pas par seconde, rotation étalonnée contre rotation nulle contre rotation fixe ; au repos | oui (l'énergie se lit avec les outils du système ; je n'ai pas vérifié lesquels demandent des droits) | garder l'étalonnage s'il est au moins aussi bon sur l'énergie ET sur le temps |
| B9 | `bench/latence-entree` (P2) | latence d'entrée à l'image avec et sans Reflex ou Anti-Lag 2 | **non** pour les cartes NVIDIA ou AMD ; conçu, non mesuré | à P2 |
| B10 | Android, session de conseil | écart de temps de pas avec et sans session | **non** | à P2/P7 |

---

## 7. Ce qui n'est pas vérifié

- **Précision de `park_timeout` sous Windows** : je n'ai pas pu lire le fichier de la
  bibliothèque standard (page non trouvée). Ce que je sais : `WaitOnAddress` prend des
  millisecondes entières (Microsoft), `thread::sleep` utilise un minuteur haute résolution
  (lu). Que `park_timeout` hérite de la résolution système est **inférence**.
- **Linux** : valeur par défaut de la marge de minuterie d'un thread ordinaire (la page
  donne 50 µs pour le processus d'initialisation, l'héritage est supposé) ; `park` par futex.
- **Docs.rs `forte`** : version « alpha.4, 2025-07-09 » vue par le moteur de recherche ; le design
  lit « 1.0.0-beta.2 ». Écart non résolu ; le design date de la lecture directe, donc le sien
  est probablement le plus récent.
- **Pages non relues en entier** : Naughty Dog (slides), Destiny, Cyberpunk 2077 (refusée),
  id Tech (presse), Taskflow (licence), BWoS (code et licence), Flecs (documentation), Bevy
  0.17 (la deuxième moitié du guide), Streamline et Reflex (licence), XeLL (licence),
  `spin_sleep` (licence), `ndk` (existence d'une liaison de session de conseil : **aucune
  trouvée**), la page « Performance Hint API » d'Android (code 404 à la première tentative,
  contenu repris d'un résumé de recherche et de la page ADPF), les pages d'Apple sur
  `CAMetalDisplayLink` (résumé).
- **Chiffres d'Unity** : si les courbes du billet mesurent l'ancien ou le nouvel
  ordonnanceur.
- **Chiffres de `chili`** : une seule charge (somme d'un arbre) ; ils prouvent le coût par
  fork, pas la vitesse d'un pas de jeu.
- **Consoles** : rien de public sur PlayStation ; Xbox, seules les pages du GDK existent
  publiquement, l'essentiel est sous accord de confidentialité.
- **AMD à deux complexes** : le comportement de « parcage » vient de presse et de forums.
- **Génération d'images et mesure** : le nom exact des colonnes de PresentMon n'est pas
  vérifié.
- **Aucun chiffre n'est une mesure de notre moteur.**

---

## 8. Par plateforme

| Plateforme | Ce que les designs font déjà | Ce qui manque ou à écrire | Marque |
|------------|------------------------------|---------------------------|--------|
| **macOS (machine de référence)** | classes posées puis relues, `hw.perflevel*`, attente par sémaphore, pas d'épinglage | horloge de présentation (`CAMetalDisplayLink`) en P2 ; bancs A à E ; énergie par image ; état thermique lu sans réveil | mesurable |
| **iOS, iPadOS** | mêmes API qu'Apple | pas de `hw.perflevel*` garanti [non vérifié] ; état thermique et économie d'énergie plus fréquents ; deux drawables déconseillés (Apple) ; cadence par défaut à discuter (question 3) | conçu |
| **Windows** | priorités de thread, affinité souple (CPU Sets) pour les niveaux | **attente propre au conducteur** (rec. 1) ; lecture de l'état « alloué » (CPU Sets) ; EcoQoS pour le service (chemin `win32-ecoqos` cité, non employé) ; file DXGI attendable et marqueurs de faible latence (P2) ; groupes de 64 processeurs | conçu, non mesuré |
| **Xbox** | topologie injectable, règle pure | topologie fixe, priorités et affinité dure sont la norme [non vérifié : documentation sous accord] ; la classe de thread doit avoir une implémentation « console » ; aucune qualité de service | non vérifié |
| **Linux (bureau, Steam Deck)** | gentillesse, affinité par niveau (ensemble), `available_parallelism` pour les quotas | capacité relative selon la version du noyau (chaîne de repli) ; marge de minuterie ; ne pas compter sur `sched_ext` (c'est le système qui le choisit) | conçu, non mesuré |
| **Android** | rien de propre | **session de conseil** (durée visée et réelle) ; API thermique ; ne pas épingler ; `Choreographer` et Swappy ou `present_timing` (Android 17) ; topologie à trois niveaux | conçu, non mesuré |
| **PlayStation** | règle pure, topologie injectable | tout est sous accord de confidentialité ; même remarque que la Xbox | non vérifié |
| **x86-64 à beaucoup de cœurs, NUMA, deux complexes** | règle sur les cœurs permis (65 → 128 cœurs simulés) | **domaines de cache et de mémoire** (rec. 3) ; première touche des arènes par nœud ; ne pas dépendre du « parcage » d'un pilote | conçu, non mesuré |
| **ARM (Windows, Linux, serveur)** | idem x86 | cache de 64 ou 128 octets lu une fois par `t3dd_alloc` ; mémoire faible déjà couverte par `loom` | conçu |
| **Plusieurs GPU** | hors de mon sujet | le thread de soumission au GPU est déclaré `occupant` (déjà prévu) : chaque GPU de plus en ajoute un | conçu |

---

## 9. Questions pour le mainteneur

Format de questionnaire (DEC-088), recommandation en premier. Le travail qui n'en dépend pas
continue.

**Question 1 — L'attente du conducteur sous Windows.** Faut-il préparer dès maintenant, pour P2,
un dossier d'`unsafe` (DEC-083) pour une attente réveillable à haute résolution sous Windows,
plutôt que d'attendre qu'une machine Windows existe ?
- **Recommandé : oui, dossier préparé en P1, appel écrit en P2.** Raison : à 120 pas par seconde
  un pas dure 8,33 ms, du même ordre que la résolution par défaut du minuteur ; aucune
  bibliothèque sûre trouvée ne fait attente réveillable plus minuteur précis.
- Non, on attend la machine.

**Question 2 — Conseil de performance d'Android.** Même question pour la session de conseil et
l'API thermique d'Android (aucune bibliothèque Rust dédiée trouvée).
- **Recommandé : oui, la cale (`PerfHintSink`) en P1, vide ; l'appel en P2/P7.** Raison : Google
  conseille ce chemin plutôt que l'affinité ; l'écrire plus tard obligerait à amender
  `ordonnanceur.md`.
- Non, tout en P7.

**Question 3 — Cadence de simulation sur machines étroites.** DEC-116 donne 120 pas par seconde
partout par défaut ; sur un téléphone, une tablette ou une console portable, c'est du
processeur et de la chaleur en plus (Riot dit que le processeur est sa contrainte la plus forte
à 128 pas par seconde, sur serveur).
- **Recommandé : garder 120 partout pour l'instant ; ajouter dans la couche « plateforme » des
  réglages un défaut propre aux machines étroites, décidé après le banc d'énergie par image
  (B8) ; le moteur ne baisse jamais la cadence de lui-même (déjà le cas).**
- Mettre 60 sur mobile dès maintenant.
- Laisser le choix au projet sans défaut par plateforme.

**Question 4 — SDK de faible latence des fabricants (Reflex, Anti-Lag 2, XeLL).** Les accepter
comme **modules au choix** (DEC-101) en P2, éteints ou allumés selon la carte ?
- **Recommandé : oui, modules au choix en P2, licences à vérifier à ce moment (Anti-Lag 2 est sous
  MIT ; Reflex et XeLL non vérifiés) ; en P1 on ne pose que les crochets (marqueurs).**
- Non, on s'en tient à notre propre allure d'image, sans SDK.

**Question 5 — Domaines de cache et de mémoire en P1.** Les ajouter à la topologie et à la règle
des workers dès P1, bien qu'aucune machine à plusieurs domaines ne soit disponible pour mesurer ?
- **Recommandé : oui, règle pure et tests sur topologies injectées ; la mesure plus tard.**
  Raison : DEC-142 et DEC-148 demandent tous les chemins écrits, et la règle pure ne coûte rien
  au repos.
- Non, plus tard.

**Question 6 — Mode « suivre la simulation » sur écran à cadence variable.** L'ajouter à `auto`
dans `frame.md` ?
- **Recommandé : oui, ajouté et actif seulement quand l'horloge de présentation le permet ; le
  défaut final se décide à P2 d'après B7.**
- Non, garder l'interpolation à retard mesuré.

---

## Sources principales

- Naughty Dog, GDC 2015 : https://gdcvault.com/play/1022187/Parallelizing-the-Naughty-Dog-Engin
- Frostbite FrameGraph, GDC 2017 : https://www.gdcvault.com/play/1024612
- Unity, 2023-03 : https://unity.com/blog/engine-platform/improving-job-system-performance-2022-2-part-2
- Apple Tech Talk 110147 : https://developer.apple.com/videos/play/tech-talks/110147/
- Android ADPF : https://developer.android.com/games/optimize/adpf (et sous-pages thermique et conseil de performance)
- Microsoft, CPU Sets : https://learn.microsoft.com/en-us/windows/win32/procthread/cpu-sets
- Microsoft, `timeBeginPeriod` : https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod
- Microsoft, `WaitOnAddress` : https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitonaddress
- Rust, `sleep` sous Windows : https://rust.googlesource.com/rust/+/HEAD/library/std/src/sys/thread/windows.rs
- Khronos, `VK_EXT_present_timing` (2025-12-04) : https://www.khronos.org/blog/vk-ext-present-timing-the-journey-to-state-of-the-art-frame-pacing-in-vulkan
- BWoS, OSDI 2023 : https://www.usenix.org/conference/osdi23/presentation/wang-jiawei
- Torng et coll., ISCA 2016 : https://www.csl.cornell.edu/~cbatten/pdfs/torng-aaws-isca2016.pdf
- Taskflow, TPDS 2022 : https://taskflow.github.io/papers/tpds21-taskflow.pdf
- `chili` : https://github.com/dragostis/chili ; `forte` : https://docs.rs/crate/forte/latest
- Bevy 0.17 : https://bevy.org/learn/migration-guides/0-16-to-0-17/
- Riot, 128 pas par seconde : https://technology.riotgames.com/node/112
- GPUOpen, Anti-Lag 2 : https://gpuopen.com/anti-lag-2/
- Intel, guide 12ᵉ génération : https://www.intel.com/content/www/us/en/developer/articles/guide/12th-gen-intel-core-processor-gamedev-guide.html
- PresentMon 2 (entretien) : https://www.gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion
- Linux, `cpu_capacity` Intel hybride : https://patchew.org/linux/20250419025504.9760-1-ricardo.neri-calderon@linux.intel.com
