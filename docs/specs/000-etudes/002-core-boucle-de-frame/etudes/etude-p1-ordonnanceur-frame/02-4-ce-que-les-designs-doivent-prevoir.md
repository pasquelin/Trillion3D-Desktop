# Étude de la répartition du travail et de la boucle de frame (état de l'art au 18 novembre 2026) — partie 2/2
Index : [etude-p1-ordonnanceur-frame.md](../etude-p1-ordonnanceur-frame.md)

## 4. Ce que les designs doivent prévoir dès maintenant, lot par lot

Pour chaque lot : **ce qu'il fait**, **ce que l'état de l'art ferait mieux**, **le changement
proposé**, **sa preuve**. Les lots d'`ordonnanceur.md` §14 et de `frame.md` §14 sont repris tels
que `docs/specs/P1/000-chantier/P1-lots.md` les nomme. Je ne touche à aucun design ; c'est à l'architecte de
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

Tous suivent `bench/README.md` et `docs/specs/P1/000-chantier/P1-bancs-preparatoires/` : projet autonome,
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
