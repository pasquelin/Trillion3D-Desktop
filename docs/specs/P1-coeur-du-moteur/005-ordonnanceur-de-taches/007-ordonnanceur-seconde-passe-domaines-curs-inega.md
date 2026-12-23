# ordonnanceur — 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU … 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204)
Index : [ordonnanceur.md](001-ordonnanceur-sommaire-et-validation.md)

### 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU

Ce que la seconde passe d'amendement (2026-11-18) ajoute, sur l'étude verrouillée
`docs/specs/000-etudes/002-core-boucle-de-frame/etudes/etude-p1-ordonnanceur-frame.md` (§4, lots de l'ordonnanceur), DEC-154, la règle
d'or (DEC-142, DEC-148), DEC-173, DEC-181 et ce que demandent les études du son, des PNJ, de la
physique, de l'animation et des usages hors jeu. Ce qui est déjà au meilleur niveau ne change
pas (étude, §3 : files de Chase et Lev, plage coupée, pas de fibres, pas de files à blocs ni de
battement par thread, T-NON-11).

**1. Domaines de cache et de mémoire (T-CPU-19, DEC-154 : la règle en P1, la mesure plus tard).**
Le « niveau » d'un cœur ne dit pas quels cœurs partagent un cache : un processeur à deux complexes
dont un seul porte un grand cache, ou un serveur à deux sockets, en a deux, et voler d'un complexe
à l'autre fait voyager les lignes de cache. `CpuTopology` porte donc des **domaines de cache** (les
unités qui partagent le dernier niveau de cache) et des **nœuds mémoire**, et `plan_workers` rend en
plus une **affectation des workers aux domaines**, fonction pure, sans matériel. Lecture : Linux,
`/sys/devices/system/cpu/cpu*/cache/index*/shared_cpu_list` et `/sys/devices/system/node/node*/cpulist`,
par la bibliothèque standard ; macOS, les groupes de cœurs d'un niveau qui partagent un cache
de second niveau (clés par niveau, spec 6.9 : 4 cœurs performance par cache sur la machine de
mesure), un seul nœud ; Windows, les caches par `gdt-cpus`, les nœuds **non lus en P1** (une seule
voie trouvée, `windows-topology-sys` 0.2.0, MIT, interface sûre, ne marche qu'à partir de
Windows 11 et Windows Server 2025 et fait échouer le chargement ailleurs, d'après sa documentation
lue le 2026-11-18 : écartée comme défaut, gardée pour la crate-frontière de Windows de P2) ; un seul
nœud supposé, et `task.topology.get` le dit. **Vol « domaine d'abord »** : un participant qui connaît
son domaine vole d'abord dans les files de son domaine, puis ailleurs après `task.steal_retries`
échecs ; réglage `task.steal.domain_first` (`auto` : actif quand la topologie a deux domaines ou
plus **et** que les workers sont placés par affinité, `task.pin_workers` différent de `off`, sans
quoi un worker ne sait pas où il tourne ; sous macOS, donc jamais par défaut). L'arène d'un worker
est créée et touchée par son propre thread, donc sur son nœud (`core.md` §6.7). Les topologies
injectées passent de 22 à 30 : deux domaines de cache dont un plus gros ; deux nœuds mémoire ; trois
niveaux de téléphone (1 + 3 + 4) ; Windows avec des unités allouées à un autre processus ; 64
cœurs sur deux nœuds ; 256 cœurs sur quatre nœuds ; un conteneur qui ne voit qu'un nœud ; une
machine virtuelle sans cache annoncé. Tests : `plan_workers_assigns_domains`,
`domain_first_steals_local_then_remote`, `domains_read_from_sample_sysfs` (§12). Banc :
`bench/ordonnanceur`, partie « domaines » (B5), **conçue sans être mesurée** tant qu'aucune machine
à plusieurs domaines n'existe.

**2. Cœurs inégaux sous Windows et Linux (T-CPU-20).** Sous Windows, la classe d'efficacité de
chaque cœur vient de `gdt-cpus` (déjà) ; ce qui manque, ce sont les drapeaux des ensembles de
processeurs qui disent qu'un cœur est **alloué à un autre processus** ou réservé au nôtre : un
processus qui demande un ensemble alloué ailleurs est ignoré en silence par le système (étude,
§4, d'après Microsoft Learn), le défaut que ce design combat (CL-15). Recherche du 2026-11-18
(DEC-083) : `windows` et `windows-sys` n'offrent l'appel que `unsafe` ; `windows-topology-sys` 0.2.0
ne rend pas ces drapeaux ; aucune autre bibliothèque trouvée. Le fait `cpu.units_allocated_elsewhere`
est donc **absent** en P1, et `task.topology.get` le dit avec sa raison ; la règle le prend quand il
est fourni (topologie injectée, `--fact`) ; la première crate-frontière des appels de Windows (P2)
le lira, comme la limite de l'objet de tâche de `core.md` §6.3. Sous Linux, la capacité de chaque
cœur suit une **chaîne de repli écrite** : `cpu_capacity` (Intel hybride depuis le noyau 6.16,
d'après l'étude), puis la fréquence maximale (`cpufreq/cpuinfo_max_freq`), puis le type de cœur
(les listes de cœurs des deux familles d'un processeur hybride, `/sys/devices/cpu_core/cpus` et
`/sys/devices/cpu_atom/cpus`), puis les noms seuls ; `task.topology.get` dit laquelle a servi. Test :
`capacity_fallback_chain_on_sample_sysfs`, sur des textes d'exemple, dans la CI des trois systèmes.
**Android** : la règle de Google est de ne poser aucune affinité, le système déplace les threads
selon la charge (étude, §2.4) : `task.pin_workers` vaut `off` sous Android par sa règle dérivée.

**3. Le conseil de performance au système (T-CPU-18, DEC-154 : la cale en P1, vide).** Android
donne une « session de conseil » par groupe de threads : la durée visée d'un cycle et la durée
réelle de chacun, pour que le système monte la fréquence à temps au lieu de l'apprendre en environ
200 ms (étude, §2.4). Le trait `PerfHintSink` (créer une session pour une liste de threads et une
durée visée, rapporter une durée réelle, changer la durée visée, fermer) est appelé par
l'ordonnanceur : session créée pour la famille de frame et le conducteur, durée visée = la période
d'image visée (`set_target_frame_period`, déjà), durée réelle = la durée de chaque lot de pas et
d'image que le port de fin rapporte. **Par défaut, une cale vide** sur toutes les plateformes
(`NoPerfHint`, un test de pointeur nul par lot). Le chemin d'Android, P2 ou P7 : aucune liaison sûre
trouvée le 2026-11-18 (`ndk` 0.9.0, MIT OR Apache-2.0, n'a pas de module de conseil de performance,
https://docs.rs/ndk/latest/ndk/ ; l'interface est celle de l'en-tête C du NDK,
https://developer.android.com/ndk/reference/group/a-performance-hint), donc un dossier DEC-083 à
ce moment. Avant une rafale de resimulation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15), le conducteur annonce sa durée par
le même trait. Réglage `task.perf_hint` (`auto`, `off`). `task.status` dit l'état de la session
(absente, active, refusée). Tests : `perf_hint_receives_targets_and_actuals` (cale d'essai),
`perf_hint_empty_costs_nothing`. Banc B10 sur Android : conçu sans être mesuré.

**4. La fin d'un nœud sur cœurs inégaux (T-CPU-23, NICE).** Quand la famille lente aide la frame
(`task.service_helps_frame = steal`), les derniers lots d'un nœud ne vont qu'aux workers de la
famille rapide, pour que la fin de l'étape n'attende pas un cœur lent. Réglage `task.tail_fast_only`
(`auto` : actif seulement quand les deux familles volent dans la frame et que leurs niveaux
diffèrent ; `off`). Mesure : `bench/ordonnanceur`, partie « queue » (B4 : 8 + 4 cœurs ici, PC
hybride plus tard) ; **retirée** (code et réglage, DEC-131) si elle ne raccourcit pas la fin de nœud
au-delà du bruit.

**5. Minuteurs regroupés et travail de fond qui cède à l'énergie (T-CPU-24).** Chaque minuteur a une
**tolérance** (`TimerSpec::tolerance`, par défaut la fraction `task.timer.tolerance_fraction` de sa
période) : le gardien du temps fait partir ensemble les minuteurs dont les fenêtres se recouvrent,
donc moins de réveils, sans changer leur ordre. C'est fait chez nous, sur toutes les plateformes ; le
système n'en sait rien sauf sous Linux, où les threads de service reçoivent en plus une marge de
minuterie (`rustix::thread::set_current_timer_slack`, fonction sûre, rustix 1.1.6, option `thread`,
licence Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT, docs.rs lu le 2026-11-18 ;
`task.service.timer_slack_us`). Sous macOS et Windows, la tolérance du système ne se pose que par
des appels `unsafe` (`dispatch2`, `SetWaitableTimerEx`) : non retenue, le regroupement à nous
suffit. Sous Windows, l'attente d'un minuteur de service par `park_timeout` se fait en millisecondes
entières (dans la bibliothèque standard de Rust 1.100.0, `park_timeout` passe par
`futex_wait`, qui appelle `WaitOnAddress` avec un délai arrondi au-dessus en millisecondes par
`dur2timeout` :
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/thread_parking/futex.rs,
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/sync/futex/windows.rs et
https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/pal/windows/mod.rs, lus le 2026-11-18) :
assez pour un service, jamais pour le conducteur, dont l'attente précise est à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16.
**Le travail de fond cède quand l'énergie ou la chaleur le demandent** : quand le fait
`power.thermal_state` atteint `task.background.pause_at_thermal` ou que le mode d'économie
d'énergie est actif, les pas de la bande `Deferred` ne sont plus pris (les travaux en cours finissent
leur pas, rien n'est perdu) jusqu'au retour, ou jusqu'à l'arrêt de l'hôte, qui lève la pause ; réglage `task.background.respect_energy` (vrai). Le
fait se lit sous macOS et iOS (`NSProcessInfo`, déjà) ; sous Linux, l'alimentation et la
température par `/sys/class/power_supply` et `/sys/class/thermal` (conçu) ; sous Windows et Android,
**absent en P1** (appels `unsafe` ou API native, P2 et P7), dit par `task.topology.get`. **Le seuil se lit sur une échelle à nous**, de quatre niveaux nommés
par ce qu'ils disent de la machine : `cool` (rien ne bride), `warm` (le système peut commencer à
brider, sans gêne visible), `hot` (le système bride, le jeu doit alléger), `overheat` (le système fait
tout pour refroidir). Chaque plateforme y range ses propres niveaux ; un niveau que la plateforme ne
donne pas se lit comme le niveau inférieur. Le fait `power.thermal_state` de `reglages.md` §3 prend ces
quatre noms (demande à l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) :

| Plateforme | Source | `warm` | `hot` | `overheat` | État |
|------------|--------|--------|-------|------------|------|
| macOS, iOS, iPadOS | `NSProcessInfo.thermalState` | `fair` | `serious` | `critical` | lu en P1 |
| Android | `PowerManager.getCurrentThermalStatus` (https://developer.android.com/reference/android/os/PowerManager, lue le 2026-11-18) | `LIGHT` | `MODERATE` et `SEVERE` | `CRITICAL`, `EMERGENCY`, `SHUTDOWN` | P7, absent en P1 |
| Linux | zones de `/sys/class/thermal` et leurs points de déclenchement (https://docs.kernel.org/driver-api/thermal/sysfs-api.html) | — | un point `passive` atteint dans une zone | un point `hot` ou `critical` atteint | conçu |
| Windows, Xbox | aucun état thermique public pour une application ; seul le mode d'économie d'énergie du système (mode d'alimentation effectif) se lit | — | — | — | P2 ; le fait reste absent, `respect_energy` agit seul |
| consoles, web | le kit ; la page | — | — | — | non vérifié ; P8b |

Tests :
`timers_coalesce_within_tolerance`, `background_yields_when_hot` (§12 ; écrit avec un double des
faits, voir §12) ; banc « repos ».

**6. Le fil « périphérique » (DEC-181, `core.md` §3.13).** `spawn_dedicated` reçoit le rôle
`DedicatedRole::Peripheral { clock }` : un thread qui attend un appareil (carte de capture, paquet du
réseau, code temporel, casque). Il ne prend aucune tâche, se déclare `Sleeping`, rend ce qu'il lit par
un `SpscRing` et un réveil. Sa classe est un réglage : `task.dedicated_class.peripheral` (`prompt`)
et, pour une horloge extérieure qui dirige la boucle (`clock: true`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16),
`task.dedicated_class.peripheral_clock` (`critical`) : un retard de ce fil est un retard de chaque
image. Test : `peripheral_thread_declared_and_listed`.

**7. Le fil temps réel du son (étude `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` §2.1 et §4).** Le son demande
un bloc toutes les quelques millisecondes (128 échantillons à 48 kHz : 2,67 ms) ; un seul retard
s'entend. Une classe de plus, **`ThreadClass::RealtimeAudio`**, que pose le module du son (P6b) sur
le thread que lui donne la bibliothèque de l'appareil (le rappel de l'appareil tourne sur un thread
créé par le système ou par la bibliothèque, que le module attache en rôle `Peripheral`, §3.11). Ce
thread **occupe un cœur pendant la frame** (`CoreOccupancy::DuringFrame`, §3.19), donc aucun worker
de frame n'est prévu sur son cœur. Ce que la classe demande, par plateforme :

| Plateforme | Ce qui est demandé | Voie | Repli quand c'est refusé | État en P1 |
|------------|--------------------|------|--------------------------|------------|
| macOS, iOS, iPadOS | rejoindre le **groupe de travail** du fil d'entrée-sortie de l'appareil, avec sa politique à contrainte de temps | appels du système, `unsafe` (aucune voie sûre trouvée, §10) | `Critical` | écrit en interface ; posé en P6b, dossier DEC-083 dans `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` |
| Windows | la tâche de classe « Pro Audio » du service multimédia du système (MMCSS), ou sa file de travail temps réel (étude, d'après Microsoft Learn) | appels du système, `unsafe` | `FixedRealtime` si le réglage le permet, sinon `Critical` | idem |
| Linux | priorité temps réel par le service du bureau (rtkit) ou ordonnancement FIFO si le processus en a le droit | bus du bureau, ou appel du système `unsafe` | `Critical` | idem |
| Android | le rappel à haute priorité que l'audio à faible latence du NDK donne lui-même | rien à poser : le système le fait | — | le module le constate et le relit |
| Web | le fil du processeur audio du navigateur | rien à poser | — | P8b |
| consoles | celle du kit | sous accord | `Critical` | non vérifié |

Comme toute classe, elle est **posée puis relue** (§3.4) : refusée (pas de droit, rtkit absent,
système plus ancien), le thread passe en état `refused` avec la raison, `task.thread.class_refused`
est émis, le repli (`task.realtime_audio_fallback_class`, défaut `critical`) est pris et
`task.thread.list` le dit : **bloqué et visible, jamais retiré en silence** (DEC-142). En P1, aucune
voie n'est écrite : la pose rend « non disponible sur cette plateforme » partout, ce que le test
`realtime_audio_refusal_is_visible` vérifie. `audio_thread_priority`, que l'étude a trouvée derrière
l'option `realtime` de `cpal`, est sous MPL-2.0, refusée (DEC-061) ; `thread-priority` (MIT, 3.1.1)
sera essayée par `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` avant tout `unsafe`.

**8. Une tâche qui a une version GPU (DEC-173 : la place en P1, le répartiteur en P2).** Un
`NodeSpec` et un travail de fond peuvent **déclarer une version GPU** (`gpu_variant`, un identifiant
que le module enregistre) et le **déterminisme** qu'ils exigent (`Determinism::Required` ou `Free`,
donné par leur propriétaire). En P1, la version GPU n'est **jamais choisie** (il n'y a pas de carte
graphique) : la déclaration est gardée, compilée, et se lit par `task.graph.get`. La compilation d'un
graphe **refuse** une version GPU sur un nœud dont le déterminisme est exigé
(`task.gpu_variant_on_deterministic_node`) : la simulation qui doit être identique d'une machine à
l'autre reste sur le processeur (DEC-173, DEC-174). Ce que P2 en fera : son répartiteur lit le temps
du GPU (que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` reçoit, §3.16) et déplace un nœud libre vers sa version GPU, sans jamais
relire son résultat dans la même image. Tests : `gpu_variant_declared_never_chosen_in_p1`,
`gpu_variant_refused_on_deterministic_node`.

**9. Ce que l'existant couvre déjà, et pourquoi rien de plus.**

- **Écriture d'une suite d'images dans l'ordre** (film, P6e) : une voie (§3.14) de capacité bornée
  écrit les fichiers dans l'ordre des numéros d'image, avec contre-pression (la voie pleine refuse,
  l'étage attend son tour au lieu d'allouer) (étude `etude-usages-hors-jeu.md` §9.7).
- **Rendu par accumulation qui se coupe et se reprend** : un travail de fond écrit en pas, reprenable
  et annulable (§3.13).
- **Tuiles de navigation et chemins des PNJ** (étude `etude-pnj-navigation.md` §8) : la bande
  `Deferred`, une voie pour borner leur nombre, l'annulation entre deux pas, le résultat rendu par une
  file de fin et lu à un pas suivant. **Pas de cinquième bande** : chaque bande coûte une lecture de
  masque à chaque recherche (§3.6), et l'ordre dans une voie suffit à faire passer un chemin urgent.
- **Physique** (étude `etude-physique.md` §6) : les tâches qu'un moteur physique sait découper
  deviennent des **enfants** du nœud qui l'appelle (l'imbrication, §3.7), par un adaptateur que P5
  écrira ; plusieurs mondes en parallèle sont plusieurs pistes ; le regroupement par cache est le
  point 1.
- **Lots de personnages** (étude `etude-animation.md` §6) : un nœud dont le plan découpe par groupe
  (`group_by` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), avec une version GPU déclarée (point 8) ; son budget est celui de la
  famille de systèmes à budget de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16.

**10. Les chemins de l'ordonnanceur, par plateforme (DEC-142, DEC-148).** Rien ne suppose la
machine de mesure ; ce qui ne s'y exécute pas est compilé et testé en CI par des topologies et des
textes d'exemple, et « conçu sans être mesuré ».

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| niveaux de cœurs | classe d'efficacité (`gdt-cpus`) | kit, non vérifié | capacité, puis fréquence, puis type, puis noms (point 2) | idem Linux | `hw.perflevel*` | `hw.perflevel*` | kit, non vérifié | aucun : les workers de la page (P8b) | un seul niveau | macOS mesuré ; le reste conçu |
| cœurs alloués ailleurs | **absent en P1** (point 2), crate-frontière de P2 | kit, non vérifié | masque et quota | masque et quota | — | — | kit, non vérifié | — | tous les cœurs listés, dit | conçu |
| domaines de cache | `gdt-cpus` | kit, non vérifié | `sysfs` | `sysfs` | groupes par cache de second niveau | idem macOS | kit, non vérifié | un domaine | un domaine | conçu ; macOS lu sans vol par domaine |
| nœuds mémoire | **un seul en P1**, dit | un seul | `sysfs` | `sysfs` | un seul | un seul | kit, non vérifié | un seul | un seul | conçu |
| placement | affinité souple par niveau | kit, non vérifié | masque par niveau | **aucun** (Google) | aucun (classes seules) | aucun (classes seules) | kit, non vérifié | aucun | aucun | conçu ; macOS mesuré |
| classes | priorité (`gdt-cpus`) ; mode « Eco » non retenu (§10) | kit, non vérifié | gentillesse ; marge de minuterie pour le service | gentillesse | classes de qualité de service, relues | idem macOS | kit, non vérifié | aucune | la classe du thread qui crée | macOS mesuré |
| classe temps réel du son | MMCSS (P6b) | kit, non vérifié | rtkit ou FIFO (P6b) | rappel de l'audio du NDK | groupe de travail (P6b) | groupe de travail (P6b) | kit, non vérifié | le fil audio de la page (P8b) | `critical`, dit (point 7) | refus visible en P1 |
| conseil de performance | — | kit, non vérifié | — | session de conseil (P2/P7) | — | — | kit, non vérifié | — | cale vide | conçu |
| énergie et chaleur | **absent en P1** (mode d'alimentation effectif, P2) | kit, non vérifié | `sysfs` | **absent en P1** (P7) | `NSProcessInfo` | `NSProcessInfo` | kit, non vérifié | — | aucun arrêt du fond, dit | macOS mesuré |
| attente d'un minuteur de service | millisecondes entières | non vérifié | futex | futex | sémaphore | sémaphore | kit, non vérifié | la page (P8b) | — | macOS mesuré |

### 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204)

Sources : les études verrouillées de l'audio, des effets visuels et du code de jeu ; DEC-185, DEC-202,
DEC-204 ; T-AUD-3, T-EFX-1, T-EFX-29, T-JEU-8, T-JEU-17, T-BUILD-1 amendé. P1 prévoit, il ne code pas
les chantiers suivants.

**1. Une panique dans un système est attrapée à la frontière du système (DEC-204, T-JEU-8).** Dans un
jeu livré, un système fautif ne doit pas arrêter le jeu :
- **où** : chaque exécution d'un lot d'un nœud de système (les nœuds que les modules déclarent par
  `SystemDecl`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) passe par `std::panic::catch_unwind`, en code sûr (`AssertUnwindSafe` autour
  de l'appel : les données du monde ne sont touchées que par les emprunts du nœud, rendus par `Drop`
  pendant le déroulement) ;
- **ce qui se passe** : le lot rend « paniqué » au lieu de « fini » ; les lots du même nœud qui n'ont pas
  commencé ne sont pas pris (plan nul), ceux qui tournent finissent ; le nœud est **fini** pour le
  graphe, ses suivants tournent comme d'habitude. Ce que le système a déjà écrit au pas reste écrit
  (rien n'est défait : le monde reste sûr, il peut être faux pour ce système). À partir du pas
  suivant, le nœud est **suspendu** : son plan est nul, comme celui d'un module arrêté
  (`stopped_module_node_plans_nothing`, §3.13). Le sujet `task.system_suspended` (système, module,
  pas, message de la panique) est émis une fois, le journal l'écrit au niveau `error`, `task.status`
  liste les systèmes suspendus, et `task.system.resume` en relance un (sur le poste ; sous la portée
  `admin` dans un jeu livré). La reprise réveille l'hôte au repos (`HostWake::SystemResumed`), et un
  compte par place de graphe dit qu'une suspension a changé (`TaskContext::suspensions`,
  `Scheduler::suspensions_moved`) : la boucle d'image y lit le sommeil de la piste
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A40.1, issue #95).
  Un système en plusieurs passages se reprend entier (issue #124). Un appel vise tous ses passages
  suspendus du graphe, et `task.system_resumed` part une fois par graphe. La reprise porte un numéro,
  publié d'un coup. Chaque pas lit ce numéro à son début et ne suit que les reprises d'avant lui. Un
  pas en cours ne relance donc aucun passage, et tous repartent au pas suivant. Ce que ce pas lit des
  suspensions est aussi d'avant la reprise : une piste qui s'endort après lui voit la reprise et se réveille
  (`a_resume_during_a_step_reaches_every_pass_from_the_next`, `graph_resume_reaches_every_pass_at_once`).
  Une piste éveillée au pas variable demande l'image suivante à son maître au cycle qui voit la reprise :
  son pas s'y joue, même si la sortie ne dessine qu'à la demande
  (`a_resume_at_a_variable_step_asks_for_its_image`).
  Le chemin de la panique peut allouer (le message en alloue déjà) : il
  n'est pas le chemin chaud ;
- **ce qui n'est pas suspendu** : les nœuds du gabarit du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7 : nœuds 1, 2, 9, 10) et
  les nœuds exclusifs du lot de service ne sont pas des systèmes du jeu ; une panique là arrête le
  moteur dans l'ordre, avec son rapport (`engine.stopped_on_panic`) ;
- **le réglage** `task.panic.on_system` (`suspend`, défaut ; `stop`, qui arrête le moteur dans l'ordre
  à la première panique d'un système, pour un banc ou une intégration continue qui veut échouer net) ;
- **le profil** : la récupération n'existe que si le binaire déroule. Le jeu livré est compilé avec le
  profil `game-release` (`panic = "unwind"`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) ; les outils et les bancs gardent
  `panic = "abort"` (T-BUILD-1 amendé), où une panique arrête le processus, comme avant. La bibliothèque
  de tests de Rust déroule toujours : les tests de ce point tournent dans tous les profils. Sous
  WebAssembly, le profil `web-release` (`panic = "abort"`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) ne déroule pas : la
  panique arrête la page (chemin 2) ou le module de jeu (chemin 1), et c'est dit ; rien du moteur ne
  dépend de la reprise, les erreurs restent des valeurs, la reprise n'est qu'un filet du jeu natif ;
- **le multijoueur** : un système `predicted` ou d'autorité suspendu sur une seule machine fait
  diverger ses mondes ; le contrôle d'empreintes de la paire le voit (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) et le dit ; la
  réponse du réseau (resynchroniser, quitter) est à P9 ;
- **le coût** : aucun travail de plus sur le chemin heureux ; le prix est la taille de l'exécutable et
  ce que le déroulement empêche d'optimiser. Le banc `prep-panne-systeme` mesure la taille, la vitesse
  d'un graphe de systèmes et la durée de la récupération ; si le surcoût sort du bruit, le choix revient
  au mainteneur avec la mesure (DEC-204, DEC-130).
Tests : `panicking_system_is_suspended_others_run` (L3 : trois systèmes, l'un panique au pas 5 ; les
deux autres tournent 100 pas, le sujet est émis une fois, les emprunts sont rendus),
`panic_in_template_node_stops_in_order` (L3), `suspended_system_listed_and_resumed` (L5).

**1 bis. Une tâche de la réserve qui panique hors d'un nœud, et le worker qui la joue (amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](001-ordonnanceur-sommaire-et-validation.md)).** La
fin d'une tâche de la réserve est un garde : quelle que soit sa sortie (retour, panique attrapée, panique qui
traverse), sa place revient dans sa liste libre, qui l'attend est réveillé et reçoit `task.task_panicked`, sa
place bloquante est rendue, sa marque `running` remise ; sans allocation, sans verrou, et sans une instruction
de plus pour une tâche qui ne panique pas. Sur un fil attaché, la panique continue vers l'appelant de `pump`,
`wait_task`, `wait` ou `run_here`, le fil sain (ses comptes de recherche rendus). Le joueur d'une boucle (`LoopPlayer`)
est un tel appelant : il a la frontière d'un worker (`002-architecture-conducteur-et-lots.md` §3.5). Sur un worker, **le worker
survit** : une frontière par worker, autour de sa boucle de tours, écrit la panique au journal (`error`, avec
la pile selon `task.panic.capture_backtrace`) et reprend au début d'un tour ; rien n'est payé par tâche.
Elle ne reprend que la panique d'un appel au code de l'application qu'un garde a rendu ; une panique du code de
la crate, ou d'un site non couvert, n'est pas reprise (le worker rend sa place et finit), et
`task.panic.on_system = stop` ne reprend rien ; `worker_panics` et `task.worker_panicked` les montrent
(amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](001-ordonnanceur-sommaire-et-validation.md) points 21 et 22).
**Le dernier worker perdu d'une famille est remplacé** (issues #125 et #137). Une panique non reprise peut faire partir
le dernier worker de service ou de frame ; le travail de sa famille en attente n'aurait alors plus de fil. L'arrêt
attendrait en vain le fichier du joueur, et la boucle d'image un lot en vol. Le service ne remplace pas la frame : il
peut ne jamais l'aider (`task.service_helps_frame = never`), et la règle de la queue lui fait laisser la dernière tâche.
Le fil qui part rend sa place, puis fait naître un worker neuf de sa famille dans une place libre. Il ne le fait que si
aucun autre worker de sa famille ne reste, si le nombre demandé pour elle n'est pas 0, et si
l'ordonnanceur ne s'arrête pas. Un worker qui n'a joué ni tâche ni échéance depuis sa naissance n'est pas remplacé
: le suivant rencontrerait la même panique du moteur, et les naissances n'auraient pas de fin. Chaque naissance
suit donc un travail joué. Aucun worker ne naît derrière un arrêt : la naissance prend la place, puis relit l'arrêt
; l'arrêt voit la place prise, ou la naissance voit l'arrêt et ne crée pas de fil. La panique n'est pas reprise
pour autant : elle est comptée, dite, et arrête le moteur sous `stop`. Le remplacement est écrit au journal ; un
fil refusé et un worker non remplacé y sont écrits en erreur. Aucun coût par tâche. Essais :
`the_last_worker_of_service_lost_to_a_panic_is_replaced`, `the_last_worker_of_frame_lost_to_a_panic_is_replaced`,
`a_worker_of_service_that_played_nothing_is_not_replaced`,
`a_replacement_of_service_refused_by_the_system_leaves_a_clean_stop`, `no_worker_is_born_behind_a_stop`
(`t3dd_tasks`), `a_panic_during_the_stop_of_a_host_without_a_track_fails_the_exit` (`t3dd_engine`, avec
`task.service_workers=1`), `a_lot_in_flight_comes_back_after_the_one_worker_of_the_frame_panics` (`t3dd_engine`).
Essais : ceux du amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](001-ordonnanceur-sommaire-et-validation.md) point 13 (lot `tasks-fin-sans-blocage`).

**Ce que ce design tranche pour le banc `prep-panne-systeme`** (fiche `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/P1-bancs-preparatoires/
ordonnanceur.md`, « Troisième passe », questions 1 à 5, tranchées avant la mesure) :
1. **La taille.** La lecture stricte de DEC-204 reste : **tout écart de taille va au mainteneur**, sans
   seuil ni catégorie (DEC-130 : tout gain au-delà du bruit compte), et toujours présenté de la même
   façon : l'écart en Kio et en % de l'exécutable témoin, sur la masse de code (C contre A) ; le détail,
   sections de code et tables de déroulement ; les chiffres de vitesse (F, G) et de récupération (R) ; le
   repli par nœud de la règle 2, comme option. L'écart de D sur A sur la maquette se publie en Kio, pour
   information : la maquette est trop petite pour une part qui veuille dire quelque chose.
2. **La masse de code.** Les charges chronométrées de `prep-ecs` (bibliothèques tierces seulement, avec
   des génériques et des destructeurs comme notre code) **conviennent sans le code du moteur** (depuis DEC-223, mesurées après la validation, TM-12). Après les lots,
   l'étape `game-release` de LT6 (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) construit `p1-simulation` dans les deux profils
   et publie l'écart de taille réel, qui va au mainteneur, présenté comme au point 1.
3. **La récupération** : publiée **sans seuil**. Le chemin de la panique n'est pas le chemin chaud ; une
   panique est rare et coupe déjà un système : un pas long ce pas-là est acceptable. Les contrôles de la
   partie R (un événement par panique, tous les gardes rendus, les autres systèmes ont tourné) restent
   obligatoires.
4. **La frontière par nœud**, la combinaison prête pour la règle 2 : elle tient les promesses de ce point
   **à deux conditions**, écrites ici avant la mesure. Une frontière par nœud est un `catch_unwind` par
   worker autour de la suite des lots d'un même nœud qu'il prend (un seul nœud n'est jamais attrapé d'un
   seul tenant, ses lots tournant sur plusieurs workers). (a) **Les lots qu'un worker a déjà réservés et
   que la panique abandonne comptent comme finis** dans le compteur de fin du nœud ; sinon le nœud ne
   finit jamais et le graphe s'arrête. (b) **L'événement n'est émis qu'une fois par nœud et par pas**
   (un drapeau échangé atomiquement), puisque deux workers peuvent paniquer dans le même nœud ; c'est
   déjà vrai par lot. Les autres promesses tiennent telles quelles : les lots non pris ne le sont plus,
   ceux qui tournent sur d'autres workers finissent, les emprunts sont rendus par `Drop`.
5. **La pile d'appels : oui.** Le crochet de panique du jeu livré **capture la pile d'appels** par
   `std::backtrace::Backtrace::force_capture`, sans la résoudre : la bibliothèque standard de Rust 1.100.0
   ne résout les symboles que plus tard, à l'affichage (`library/std/src/backtrace.rs`, lu le
   2026-11-18). Les adresses partent dans le journal avec le message ; elles se résolvent hors du jeu,
   avec le fichier de symboles que la construction garde (le jeu livré est sans symboles, T-BUILD-1).
   Réglage `task.panic.capture_backtrace` (vrai). La mesure « avec capture » de la partie R devient donc
   **la mesure principale**, et « sans capture » l'information.
**Aucun lot n'attend ce banc** : il précède la porte de ce design. Le code qu'il confirme est dans
`ordonnanceur-L3`, `ordonnanceur-L5` et `core-L0` (le profil `game-release`), avec l'étape `game-release`
de LT6 ; si le mainteneur choisit autrement après une mesure hors du bruit, ces lots changent par
amendement avant leur lancement.

**2. Le cœur du fil du son reste au son (T-AUD-3).** C'est déjà la règle du §3.23, point 7 : le fil
`RealtimeAudio` occupe un cœur pendant la frame (`CoreOccupancy::DuringFrame`), et `plan_workers` ne
prévoit aucun worker de frame sur ce cœur. Là où la plateforme laisse placer un thread (Linux,
Windows : masque et affinité souple), le cœur gardé est retiré du masque des workers de frame ; là où
elle ne le laisse pas (macOS, iOS, Android), seul le compte des workers de frame baisse d'un. Rien
n'est gardé quand le module du son est absent : aucun fil de cette classe n'existe. Le dossier
d'`unsafe` de la priorité temps réel est à P6b (`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md`, DEC-083) ; `audio_thread_priority` reste
refusée (MPL-2.0, DEC-061). Test `audio_core_kept_free_of_frame_workers` (L1, sur topologies
injectées : avec et sans placement).

**3. L'écriture de fond ne touche jamais l'image (T-JEU-17, DEC-205).** Une écriture de sauvegarde
(la photo de l'autorité, prise à la frontière du pas par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, puis écrite par `persist`) est une
**tâche déclarée bloquante** (`TaskFlags::BLOCKING`, §3.13) : seule la famille de service la prend, au
plus `task.service.max_blocking` à la fois, jamais un worker de frame, et elle ne compte dans aucun
budget de l'image. Rien de neuf : la règle existe ; la troisième passe la nomme pour la sauvegarde.
**La bande de fond est `Deferred`** (§3.6) : elle sert les travaux de `JobPriority::Background` de
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (import, cuisson, vignettes, indexation) et, par la famille de service, l'écriture des
sauvegardes ; elle ne prend jamais une tranche d'une étape de frame. **Le lot qui la porte est
`ordonnanceur-L2`** (les bandes et les files), qui porte aussi le cas « zéro fil de travail » (point 6) :
`ecs-L5` en dépend, ainsi que `commandes-L8`, qui joue `background_job_on_real_band` sur la vraie
bande (`commandes-L1` joue d'abord `background_job_never_takes_frame_time` avec une doublure de la bande).
Test `blocking_write_never_runs_on_a_frame_worker` (L4).

**4. L'éditeur et son interface : aucune classe de plus (étude `etude-editeur.md` §5, DEC-207).** L'étude
demande une classe « éditeur / interface » à priorité propre, qui ne prenne jamais le temps de la frame
du jeu. **Ce n'est pas la bande de fond** de la sauvegarde (point 3), et il n'y a pas besoin d'une
bande de plus :
- **le jeu ne tourne pas dans l'éditeur** : « Jouer » lance un processus enfant (DEC-207). L'éditeur et
  le jeu ont chacun leur ordonnanceur ; aucun worker n'est partagé, donc aucune tâche de l'éditeur ne
  peut prendre une tranche de la frame du jeu dans le même processus ;
- **dans l'éditeur, son interface est sa frame** : elle passe par les bandes `Urgent` et `Frame` de
  son propre graphe d'image (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17, point 8), et ses travaux longs (import, cuisson,
  vignettes, indexation) par `Deferred`, annulables (§3.13) ;
- **entre les deux processus**, c'est le système qui partage les cœurs : pendant que le jeu enfant
  tourne au premier plan, l'éditeur pose sur ses propres workers de frame la classe
  `task.editor.class_while_playing` (défaut `standard`, sous la classe `critical` du conducteur du jeu),
  et la reprend à la fin du jeu. Le réglage n'a d'effet que dans l'hôte `editor`.
Test `editor_lowers_its_class_while_child_plays` (L5, sur un hôte `editor` témoin qui reçoit le début
et la fin d'un jeu enfant par commande). Coût dans un jeu : aucun, le réglage n'y est pas lu.

**5. Les effets : deux versions d'une tâche et un budget à eux (T-EFX-1, T-EFX-29, DEC-173).** La
simulation des effets est la tâche type de DEC-173 : son nœud déclare une version GPU (`gpu_variant`)
et la version processeur à grille réduite, avec `Determinism::Free` (un effet est de la présentation,
jamais de l'autorité, T-EFX-27). Son budget est celui d'une famille de la boucle,
`frame.family.effects_sim.budget_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 9), et son pas est l'horloge des
effets (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17, point 3). Les effets de fond quand la carte graphique a du temps libre sont au
répartiteur de P2. Rien ne s'ajoute à l'ordonnanceur ; rien ne coûte sans le module `effects`.

**6. Les fils viennent d'un fournisseur ; zéro fil de travail est un cas normal (DEC-211, DEC-215,
étude `etude-export-web.md` §6).** Pour le **chemin 2** de l'export web (notre moteur dans le
navigateur, `export-web-webgpu.md`, P8b) et pour le module WebAssembly d'un jeu du **chemin 1** (par
Trillion3D) s'il calcule, l'ordonnanceur ne crée plus ses threads lui-même : il les demande à un
**fournisseur de fils** (`ThreadProvider`), choisi une fois au démarrage par la façade :
- **natif** (`NativeThreads`) : `std::thread`, ce que fait le moteur aujourd'hui, inchangé ;
- **aucun** (`NoThreads`) : **zéro fil de travail**. Le thread qui appelle (le conducteur, attaché en
  `Participant`) est le seul participant : les graphes tournent sur lui, par tranches, et les tâches de
  service passent entre deux images, sous le budget du lot de service. Une tâche déclarée bloquante y
  est refusée (`task.blocking_without_worker`) : là où il n'y a pas de fil, il n'y a pas d'entrée-sortie
  synchrone non plus (le stockage asynchrone de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ;
- **réserve de Workers du navigateur** (P8b) : des fils qui partagent la mémoire quand la page est
  isolée ; la variante à un seul fil de DEC-211 prend `NoThreads`.
**Le fil principal du navigateur n'attend jamais** : `Atomics.wait` y est interdit. Le fournisseur dit
si le fil appelant peut attendre (`caller_may_block`) ; s'il ne le peut pas, aucune attente bloquante
n'y est faite : une attente coopérative exécute des tâches ou rend « pas encore » à l'hôte, et le
conducteur n'y dort jamais (la boucle est conduite par l'hôte, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17, point 9). Les réglages
`task.frame_workers` et `task.service_workers` admettent **0** (le seul appelant). Tests
`zero_worker_threads_run_everything_on_caller` (L2 : les graphes de frame et de service, un double de
l'attente qui compte les attentes bloquantes, toutes à zéro) et `caller_that_may_not_block_never_waits`
(L2). **Coût pour un jeu natif** : aucun ; le fournisseur natif fait ce que faisait l'ordonnanceur, et il
n'est appelé qu'à la création d'un fil, jamais sur le chemin d'une tâche.

