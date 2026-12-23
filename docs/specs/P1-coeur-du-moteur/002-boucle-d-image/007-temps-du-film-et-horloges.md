# frame — 3.15 Le multijoueur par défaut : un pas rejouable, deux pistes, la resimulation (DEC-136) … 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant (partie 2/2)
Index : [frame.md](001-frame-sommaire-et-validation.md)

### 3.16 Seconde passe : le temps du film, les horloges dirigées, plusieurs sorties, le rythme par plateforme, les familles à budget, le débogage

Ce que la seconde passe d'amendement (2026-11-18) ajoute à la boucle : DEC-181 et l'étude
`etude-usages-hors-jeu.md` §9.3 ; l'étude verrouillée `etude-p1-ordonnanceur-frame.md` (§4, lots
de la boucle) et DEC-154 ; l'étude `etude-affichage-latence.md` §7 ; DEC-173 ; les études des PNJ,
de la physique, de l'animation, du débogage et du son ; la règle d'or (DEC-142, DEC-148).

**1. La cadence rationnelle (DEC-181).** `frame.sim.rate_hz` et `frame.output.rate_hz` prennent
une `Rate` (`core.md` §3.13) : `120` comme avant, ou `24000/1001`, `30000/1001`, `60000/1001` pour la
télévision et le film. La formule de l'instant d'un pas (§3.3) reste exacte et de même coût ; la
seule différence est un `den` qui n'est plus toujours 1. Sans cela, une séquence à 30 images par
seconde jouée contre une vidéo à 29,97 dérive d'environ 108 images par heure. Le reste suit sans
changer de forme : `SimStep` se calcule depuis la `Rate` ; les défauts `auto` qui lisent la cadence
(`max_ticks_per_job`) prennent sa valeur exacte ; le relevé d'un rejeu écrit la `Rate`. Banc
préparatoire **`prep-temps-rationnel`** (avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), test `rational_rate_never_drifts`.

**2. Le mode image par image, `lockstep` (DEC-181).** Pour rendre un film, une ferme de calcul ou
une capture, chaque image doit être la même à chaque lancement, quel que soit le temps qu'elle a mis
à se calculer. En `lockstep` : le conducteur joue **N pas par image** (`frame.lockstep.substeps`),
puis lance l'image, puis **attend la fin de l'étage de sortie** (en P1, l'étage d'essai ; en P2, la
fin GPU rapportée) avant de jouer les pas suivants. Rien n'est sauté, rien n'est rattrapé, aucun
temps n'est abandonné ; D n'est pas mesuré et l'instant de l'image k est **exact** : la fin du pas
N·k, α = 1. La sortie est une **fonction pure du numéro d'image** : ni l'horloge, ni le nombre de
workers, ni la durée d'une image n'y entrent. Pour que N soit entier, la cadence de la piste vaut
**N fois la cadence de la sortie** pendant ce mode (`auto` : l'entier le plus proche du rapport entre
la cadence du projet et celle de la sortie, au moins 1 ; une sortie à 24000/1001 avec un projet à
120 donne 5 pas par image, soit une piste à 120000/1001) ; la cadence imposée se lit dans
`frame.status` et s'écrit au relevé. Le mode exige un étage de sortie (`frame.lockstep_needs_output`
sinon). Une image qui demande plusieurs instants, pour le flou de mouvement d'un obturateur, les
prend aux fins des pas qu'elle couvre (point 4). **Le délai entre la fin de l'étage de sortie et le pas
suivant n'a pas de budget, il se publie** (`frame.status`, `prep-image-par-image`) : ce mode sert au
rendu hors temps réel, où l'exactitude passe avant la cadence (recommandation de la fiche, retenue).
Banc préparatoire **`prep-image-par-image`**
(étude, B2 ; fiche écrite, banc pas écrit), test `lockstep_output_is_a_function_of_image_number`.
**À trancher par la mesure (TM-F3, §13)** : *défaut* : le cycle `lockstep` tel qu'il est écrit ici,
codé par `frame-L2` sans attendre le banc (DEC-223) ; *banc* : `prep-image-par-image` ; *règle* : une
vérification, non une comparaison : empreintes identiques au bit près, aucune image sautée, aucun temps
abandonné, aucun instant d'obturateur sans ses deux états ; un seul écart est un défaut de la forme du
cycle, corrigé par amendement ; le délai et la mémoire gardée sont publiés sans seuil. Le test
`lockstep_output_is_a_function_of_image_number` (`frame-L7`) prouve déjà le conducteur réel.

**3. L'horloge dirigée de l'extérieur, `external` (DEC-181, étude du son).** Une carte de
synchronisation (genlock), un code temporel de diffusion, une horloge de réseau de précision, le
runtime d'un casque (qui donne l'heure d'affichage prévue de chaque image) ou l'**horloge du son**
peuvent dire quand une image ou un pas est dû. Une seule porte pour tous : le trait
`ExternalClockSource`, rempli par un module, qui tourne sur un **fil « périphérique »** de
l'ordonnanceur (`ordonnanceur.md` §3.23, point 6, classe `peripheral_clock`) et pousse chaque
battement (`ExternalTick` : l'instant monotone, et s'il les connaît, le numéro d'image, le code
temporel, une `WallTime`, l'heure d'affichage prévue) dans un anneau à un producteur, puis réveille
le conducteur. **Le format du code temporel vient de la source qui le porte** :
`ExternalClockSource::timecode_format` (la cadence et les images sautées, `TimecodeFormat` de
`core.md` §3.13) se lit une fois, à l'inscription, et s'écrit au relevé ; le `Timecode` d'un
`ExternalTick` se lit dans le format de l'`ExternalClockSource` qui l'émet. C'est la même règle que la
date de commande de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`Timecode { source: TimeBaseName, at, format }`, le format venant de
la source nommée) : la source s'inscrit comme base de temps sous son nom (`TimeBase::name`), et son
`TimeBase::timecode_format` rend ce même format. Un signal qui change de format (un code audio passé de 25 à 30 images) est une
perte de la source puis une nouvelle inscription, jamais un changement en silence. En `external`, le conducteur ne lit plus l'heure pour décider : l'ancre réelle de la
piste suit les battements (§3.3), les pas dus jusqu'au battement partent, et l'image part au
battement. **Perdre la source n'arrête rien** : sans battement pendant `frame.clock.external_timeout`
(une durée dérivée de la cadence de la source), la piste repasse en `realtime`, `frame.clock_source_lost`
est émis et `frame.status` le dit ; elle reprend la source à son retour (`frame.clock_source_restored`).
En P1, seule une source d'essai existe, poussée par les tests ; les autres viennent avec leurs
appareils (P2, P9c), **bloquées et visibles là où le matériel manque** (DEC-142). **L'horloge du
son** (étude `etude-audio.md` §4) passe par la même porte : un jeu de rythme ou un montage peut faire
diriger la boucle par elle ; dans un jeu ordinaire, elle ne dirige rien, et le module du son (P6b)
**corrige la dérive entre l'horloge du son et celle des images sur le début des sons** (il avance ou
retarde le départ d'un son), **jamais en rééchantillonnant la sortie en jeu** (banc B-AUD-10 de
l'étude). Une source qui porte un code temporel **s'inscrit aussi comme base de temps** (`TimeBase`, le trait de
`commandes.md` §3.16) : une commande datée sur le code temporel d'une séquence ou d'un plateau est
appliquée au pas où ce code tombe, le dernier pas qui commence au plus à son instant (`tick_at`, par
`Rate::index_at_ns` de `core.md` §3.13 ; §3.3). Tests : `external_clock_drives_steps`,
`clock_source_loss_falls_back_visibly`, `timecode_source_is_a_time_base`.

**4. L'extraction à un instant donné, et plusieurs instants par image (DEC-181).** L'interpolation
(§3.9) prend un **instant** exact en entrée (`CpuInterpolation::sample_at`, un `SimInstant`, ou un
`RationalTime` d'une séquence converti exactement), pas seulement α et « le dernier état » ; et une
image peut en demander plusieurs (`sample_many`, pour l'obturateur d'une caméra de cinéma ou la
profondeur de champ par accumulation). L'instant doit tomber entre deux états publiés : en
`lockstep`, la publication de **chaque** pas d'une image est gardée (l'index des segments par pas,
§3.6), donc chaque instant de l'obturateur a ses deux états voisins ; ailleurs, un instant hors des
états gardés est refusé (`frame.instant_not_kept`), jamais deviné. P3 reçoit de même une liste
d'instants pour la carte graphique. **Plusieurs vues** (deux yeux d'un casque, les tuiles d'un mur
d'images) ne relisent pas le monde : l'extraction le lit **une fois par pas**, et chaque vue rend ses
positions relatives à sa caméra à partir de la même publication (le contrat de vue d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`). Test :
`publish_reads_world_once_for_n_views`. Tests : `sample_at_instant_is_exact_between_steps`,
`shutter_instants_use_kept_steps`.

**5. Plusieurs étages de sortie (DEC-181).** Un écran à 120 Hz, un mur d'images à 60, un casque à
90, un flux vidéo à 24 : `FrameConductor::add_output_stage(name, stage)` remplace l'étage unique ;
chaque étage a sa cadence, son D, son cas `auto`, son état. Ses réglages prennent la **portée
`output`** de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` : l'adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`), et
l'étage principal `main` se lit sans adresse ; un étage applique la version de réglages de sa
portée au début de chaque image. Le verrouillage de phase (§3.9) ne se fait
que sur un étage, le **maître de phase** (`frame.output.phase_master`, réglage de portée `global` qui
contient un nom d'étage, `main` par défaut ; un nom qui ne désigne aucun étage vivant fait prendre
`main`, et `frame.status` le dit avec le sujet `frame.phase_master_fallback`) ; les autres
interpolent. La période visée donnée à l'ordonnanceur est la plus courte des étages actifs. En P1,
l'étage d'essai peut être pris deux fois, à deux cadences. Test : `two_output_stages_keep_their_rates`.

**6. Le rythme des images, par plateforme (T-LAT-8, T-CPU-21, DEC-154 ; étude
`etude-affichage-latence.md`).** Trois crochets, sans code de plateforme en P1, pour que P2
n'amende pas ce design :
- **`PresentationClock`** (§3.9, §4) : cadence et plage, heure d'affichage visée, fin GPU de l'image
  précédente, heure réelle rapportée, génération d'images en marche ou non, image prête qui peut
  partir tout de suite (`may_follow_sim`). D se mesure sur elle en P2 ; en P1, l'étage d'essai en
  donne une simulée.
- **`PacingMarkers`** : des marqueurs posés **toujours**, même éteints (un test de pointeur nul),
  au début et à la fin de la simulation, de la préparation du rendu et à la présentation ; les outils
  de faible latence des fabricants (module `vendor_latency`, P2, par le pilote seulement, DEC-156)
  et notre propre pilote de rythme s'y branchent. Réglages `frame.pacing.markers` et
  `frame.pacing.vendor_sleep` (`off`, `auto`).
- **Le cas `follow_sim`** du mode `auto` (§3.9).
Les écrans de 240 à 480 Hz sont lus, sans plafond en dur (§3.14).

**7. L'attente précise, par plateforme (T-CPU-17, DEC-154).** `ConductorWaiter` rend en plus **sa
précision mesurée** (retard p99 et p99,9 de ses réveils sur une fenêtre glissante), que
`frame.status` donne (`waiter_precision_is_reported`). Les chemins :

| Plateforme | Attente du conducteur | Repli | État |
|------------|-----------------------|-------|------|
| macOS, iOS, iPadOS | `ParkWaiter` : sémaphore de libdispatch, délai relatif (§3.5) | — | mesuré par `prep-frame-attente` (Q-W1) |
| Linux, Android | `ParkWaiter` : futex ; la marge de minuterie du thread du conducteur se règle (`frame.wait.timer_slack_ns`, posée par l'ordonnanceur, `AttachedThread::set_timer_slack`, `rustix`, sûre) | marge du système | conçu ; partie Linux de `prep-frame-attente` (B1) écrite, jouée dès qu'une machine existe |
| Windows | **minuteur haute résolution réveillable** : un minuteur à haute résolution et un événement attendus ensemble ; appels `unsafe`, dans la crate-frontière de la plateforme de P2 (dossier ci-dessous, §10) | **`HelperSleepWaiter`**, écrit en P1, sûr : deux threads d'aide, créés par l'ordonnanceur (`spawn_dedicated`, déclarés `Sleeping`), dorment par `std::thread::sleep`, qui prend un minuteur à haute résolution depuis Windows 10 1803, et réveillent le conducteur par `unpark` ; le conducteur dort par `park()` sans délai. Deux threads par défaut (`frame.wait.helper_threads`), pour qu'une échéance avancée trouve toujours une aide libre ; un réveil de plus par échéance, mesuré | repli : conçu, compilé et testé par la CI de Windows ; minuteur réveillable : P2, B1 Windows |
| Web | la page rythme (P8b) | — | P8b |
| Xbox, PlayStation | celle du kit ; sous Xbox, à défaut, comme Windows (`helper_sleep`, puis le minuteur réveillable) | `ParkWaiter` | non vérifié |

Défaut : `frame.wait.method`, dérivé du système (une seule règle, celle du §9) : `helper_sleep` sous
Windows et Xbox tant que la crate-frontière n'existe pas, `park` partout ailleurs. Règle de B1 (étude, §6) : si le retard p99 reste sous 250 µs sans
dérive, l'attente seule suffit ; sinon l'attente propre à la plateforme est obligatoire. **Sous Linux
et Android, cette attente propre** est `FutexDeadlineWaiter` : une attente sur futex avec **échéance
absolue** sur l'horloge monotone (`FUTEX_WAIT_BITSET`, dont le délai est absolu et mesuré sur
`CLOCK_MONOTONIC`, https://man7.org/linux/man-pages/man2/futex.2.html), réveillable par un
`futex::wake`, par `rustix::thread::futex::wait_bitset` (fonction sûre, rustix 1.1.6, docs.rs lu le
2026-11-18), avec la marge de minuterie du thread du conducteur à sa plus petite valeur ; ni `unsafe`
ni thread de plus ; écrite en P1 à côté de `ParkWaiter`, prise seulement si B1 Linux le demande.
**La marge de minuterie se lit avec DEC-130** : la valeur de `frame.wait.timer_slack_ns` qui gagne
au-delà du bruit, sans coût d'énergie au-delà du bruit (B8), devient le défaut de la plateforme
(recommandation de la fiche, retenue). **Qui vérifie que les parties Windows et Linux se compilent
avant qu'une machine existe** : la CI, à chaque porte, compile et teste la crate sous `windows-latest`
et `ubuntu-latest` (`.github/workflows/ci.yml`, matrice des trois systèmes) ; entre deux portes,
l'implémenteur de `frame-L2` fait une vérification croisée sans édition de liens
(`cargo check --target` pour une cible Windows et une cible Linux, sur `t3dd_frame` et
`t3dd_tasks` seulement) et retire les cibles ensuite (DEC-131) : la recommandation de la fiche,
retenue.

**8. Le temps de la carte graphique dans le budget de la boucle (DEC-173 : la place en P1, le
répartiteur en P2).** La fin d'un lot d'image rapporte, quand elle la connaît, la durée GPU de
l'image (`ImageReport::gpu_ns`, `None` en P1). Le conducteur publie à chaque image une **charge**
(`FrameLoad { cpu_ns, gpu_ns, period_ns }`, une copie atomique par étage, lue sans verrou) ;
`frame.status` dit lequel des deux limite. Le répartiteur de P2 la lit pour déplacer le travail ; la
boucle elle-même ne change pas de règle : ses budgets restent des fractions du pas.

**9. Une famille de systèmes à cadence et à budget (études des PNJ, de la physique, de l'animation).**
Décision, perception et chemins des PNJ, recherche du « motion matching » rappelée 5 à 20 fois par
seconde, sous-pas de physique : des systèmes qui ne tournent pas à chaque pas, ou pas en entier. Ils
forment une **famille** (`SystemFamily`, déclarée par le module) qui a :
- un **nom** (`NameKey` de `core.md` §3.13). Un nom de famille est **un seul segment** en `snake_case`,
  sans point (`npc_decide`, jamais `npc.decide`) : il devient le segment `<famille>` de la seule clé de
  budget, `frame.family.<famille>.budget_permille` (§9) ; le nom est un `NameKey`, et la dérivation
  le vérifie **dès la compilation** : un nom qui contient un point ou une majuscule ne compile pas, avec un
  message qui cite `base.name_key_invalid` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3, attribut `family`, lot `ecs-L6`).
  Autres exemples : `npc_perceive`, `anim_match`, `physics_solve`. Un nom déjà pris par une autre famille
  refuse la déclaration du second module (`frame.family_duplicate`) ;
- une **cadence propre** (`FamilyCadence`) : à chaque pas (`EveryStep`), **plus lente** que le pas
  (« un pas sur n », `OneIn(n)`, ou une `Rate`), et une **phase** par entité tirée de sa graine pour
  étaler la charge, hors de sa cadence le nœud a un plan nul (une comparaison) ; ou **plus rapide**,
  **n sous-pas par pas** (`SubSteps(n)`, T-PHY-2 : les sous-pas de la physique, un par défaut) : le
  nœud de la famille joue n fois de suite dans le pas, chacun sur `dt / n`, dans le même ordre à chaque
  lancement ; `n` est un réglage du module (sa valeur, sa borne), lu à la frontière, et le relevé
  l'écrit quand il change ; les sous-pas par îlot de P5 sont l'affaire de la physique, à l'intérieur
  d'un sous-pas ;
- un **budget**, une fraction du pas, sous **un seul nom** de réglage : `frame.family.<famille>.budget_permille`
  (`<famille>` est le nom ci-dessus ; les réglages d'un domaine, `anim.*`, `npc.*`, `physics.*`, ne
  le redéclarent pas : le budget de l'IA est `frame.family.npc_decide.budget_permille`, jamais
  `npc.decide.budget`) ; son défaut est déclaré par le module avec la famille : de l'ordre d'une milliseconde par pas pour l'IA, DEC-171), traduit à chaque pas en un
  **quota d'unités de travail** (entités servies) par un petit régulateur qui lit la durée par unité des
  pas précédents. **Le quota d'un pas est relevé**, comme la durée d'un pas variable (§3.11) : le rejeu
  joue le même quota, donc le même monde, quelle que soit la vitesse de la machine. Une famille dont
  les systèmes sont prédits (la physique de jeu) ne mesure pas son quota chez le client : elle prend un
  compte fixe, ou celui que l'autorité a relevé (P9). Ce qui ne tient pas dans le quota est repris au
  pas suivant (un curseur dans le monde) ou passe à un niveau de détail plus simple (P6d) : **le pas ne
  ralentit jamais** (DEC-171).
- L'IA des PNJ est un **système d'autorité** qui écrit l'état ; ses ordres, eux, sont des commandes
  (DEC-136, DEC-172) : elle ne passe pas par la frontière des commandes, et un client ne la joue pas.
Les attributs de déclaration des systèmes sont à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; le gabarit du pas (frame-L3) porte la porte
de cadence, les sous-pas et le quota. Tests : `family_cadence_spreads_by_phase`, `family_substeps_run_n_times`,
`family_never_slows_the_step`, `family_duplicate_refused` (`frame-L3`), `family_quota_is_recorded_and_replayed`
(`frame-L6`) ; le refus d'un nom hors grammaire, à la compilation, est testé à `ecs-L6`.

**10. Le débogage ne change jamais la simulation (DEC-144, étude `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/002-etude-debug-ce-que-le-mainteneur-a-decide-et-l.md` §4, point 6).**
- **Ce qu'un enregistrement contient**, écrit (§3.11) : la cadence et ses changements, la version du
  moteur, la graine et l'empreinte des réglages `simulation` de départ, chaque commande de jeu datée du
  pas et attribuée à un joueur, les commandes de débogage qui changent le monde, les quotas des
  familles (point 9), la durée des pas variables ; jamais l'image, ni les formes de débogage, ni le
  journal, qui se recalculent.
- **Une empreinte tous les M pas** au contrat du pas (`frame.fingerprint.every_ticks`), relevée,
  comparée au rejeu ; la photo du monde de DEC-136 a deux usages écrits : la prédiction et le retour
  dans le temps (P8).
- **Les tampons de débogage** (dessin, `core.md` §3.15) se publient par le même mécanisme qu'un canal
  de publication (§3.9) ; une forme porte son numéro de pas.
- **Le test** `debug_tools_change_nothing` : la même partie rejouée avec tous les outils de P1
  allumés (journal au niveau `trace`, durée par nœud, abonné à `frame.tick`, `frame.idle.verify`,
  `frame.pairing.compare`) donne les mêmes empreintes qu'éteints.

**11. Le son et les effets annulés (étude `etude-audio.md` §2.1 et §4).** `frame.effects.late_max_ms`
(100 ms) est **à mesurer en P6b** : d'après les seuils de la télévision que cite l'étude, un son en
retard sur l'image se remarque vers 125 ms (et 45 ms d'avance), une autre source dit 100 ms ; ces
seuils ne sont pas faits pour un tir de jeu, d'où une mesure d'écoute en P6b, qui baisse la valeur si
elle le demande. Un effet qu'une correction annule alors qu'il a commencé (un son lancé par la
prédiction) ne se coupe pas net, ce qui claque : il s'éteint sur `frame.effects.cancel_fade_ms`,
réglage de l'option `rollback`, que le module du son applique.

**12. Les chemins de la boucle, par plateforme (DEC-142, DEC-148).**

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS, iPadOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-------------|-------------|-----|-------|------|
| attente précise du conducteur | point 7 : `helper_sleep`, puis le minuteur réveillable (P2) | comme Windows, non vérifié | point 7 : `park`, `futex_deadline` si B1 le demande | comme Linux | point 7 : `park` | comme macOS | celle du kit, non vérifié | la page rythme (P8b) | `ParkWaiter` | macOS mesuré ; le reste conçu |
| horloge de présentation | file d'images attendable de DXGI | par le kit, non vérifié | `present_timing`, sinon `present_wait` | chorégraphe et bibliothèque de rythme | lien d'affichage de Metal | lien d'affichage de Metal | celle du kit, non vérifié | horloge de la page | la cadence nominale de l'écran, sans heure visée | P2 ; en P1, simulée par l'étage d'essai |
| cadence variable, `follow_sim` | plage lue, présentation qui arrache permise | par le kit, non vérifié | plage par `present_timing` | plage par `present_timing` | intervalles minimal et maximal de l'écran | idem macOS | par le kit, non vérifié | — | interpolation avec D mesuré | P2 décide le défaut (B7) |
| outils de faible latence des fabricants | Reflex, Anti-Lag 2, XeLL par le pilote (P2) | celui du kit, non vérifié | extensions du pilote Vulkan | extensions du pilote Vulkan | — | — | celui du kit, non vérifié | — | notre pilote de rythme | crochets en P1 |
| voies de publication lues par la carte graphique | le fait lu : mémoire séparée, copie par pas ; partagée, écriture directe | le fait lu, non vérifié | idem Windows | idem Windows | le fait lu (partagée sur les puces d'Apple) | idem macOS | le fait lu, non vérifié | — | copie par pas | P2 lit le fait (§3.9) |
| horloge extérieure | carte de synchronisation, code temporel, PTP, casque (OpenXR) | non vérifié | idem Windows | casque (OpenXR) | code temporel ; casque d'Apple par sa propre interface | code temporel | casque du kit, non vérifié | — | `realtime`, dit | P1 : source d'essai ; le reste P2, P9c, bloqué sans matériel |
| conseil de performance | — | — | — | session de conseil (`ordonnanceur.md` §3.23) | — | — | celui du kit, non vérifié | — | aucun | conçu |
| écran de 240 à 480 Hz | lu | lu | lu | lu | lu | lu | lu | lu | — | banc à 480 Hz (§12) |

#### Précisions de conception

- (A7.4) **Les tampons des étages de sortie** (`PublishTarget::Output(nom)`). Les copies d'un étage (`PublishedCopies`) sont faites par `output_born(nom)` quand l'étage s'ajoute, et rendues par `output_removed(nom)` quand il part : avant `run`, par `add_output_stage` sur le service que tient le conducteur, hors de toute frame ; pendant `run`, par une demande au tableau des sorties (`OutputBoard::add_stage`), et son retrait par le bail lâché (`StageLease`), appliqués par le conducteur quand la charge de la piste principale est chez lui, au retour de son lot de service (`002-architecture-conducteur-et-lots.md` A39.3). Elles voyagent dans l'entrée du lot d'image avec la boîte de l'étage. **Le nœud racine du graphe de l'image appelle d'abord `ImageInput::apply_settings()`** (`ImageInput` : l'entrée possédée du lot d'image, nommée ici ; la fonction vide la boîte dans les copies) : c'est le contrat d'`OutputStage` (§4), et c'est ce qui fait de la frontière d'un étage « le début de son image » (§3.16, `004-point-de-service-et-publication.md` A7.5). Les copies rentrent avec le lot ; le conducteur lit la cadence, le mode de redessin et la cadence de fond de l'étage dans ses copies rentrées. Un étage au repos (`frame.output.redraw = on_demand`) dont la boîte n'est pas vide reçoit une image : un réglage changé est une raison de redessiner

- (A8.8) réglage neuf `frame.wait.precision_window` (entier, défaut 1 024 réveils, bornes 64 à 65 536 ; la fenêtre glissante de la précision de l'attente, §3.16 point 7), déclaré par `frame-L6` ; la capacité de l'anneau de la source d'horloge suit une règle (deux fois les battements de `frame.clock.external_timeout_periods`), sans réglage

- (A8.9) en `lockstep`, `max_pending_ticks` est relevé au nombre de pas par image quand il est plus bas (au lieu d'être vérifié au chargement), et le journal le dit ; un pas variable fait un pas par image du maître de phase (un par cycle sans étage)

- (A9.2) un pas variable devient dû dès le cycle où l'image du maître de phase part, avec une échéance : pas d'image de retard en plus

- (A9.5) en `lockstep`, le nombre de pas par image est recalculé à chaque ajout ou retrait d'étage (une piste ajoutée avant son étage ne tourne pas à demi-vitesse)

- (A9.9) la source d'horloge extérieure compte son délai de perte à partir du moment où elle est posée (`ExternalClockFeed::start` lit l'horloge), jamais du dernier cycle

- (A9.10) la marge de minuterie du système (§3.16 point 7) est posée par `frame-L6b`, avec les réglages de l'attente

- (A9.13) en mode `external`, l'image du maître de phase part au dernier battement reçu (comme en `lockstep`), et son échéance n'entre plus dans celle du conducteur

- (A9.18) l'image suit les battements en mode `external` seulement quand une source est posée et pas perdue ; sinon elle suit sa cadence

- (A11.52) (a) **`HelperSleepWaiter::with_sleep` refuse une tranche sous la borne basse de `frame.wait.helper_slice_ms`** (`setting.out_of_range`, la clé et la plage lues des constantes), à côté de son refus de zéro aide ; le relèvement à une nanoseconde part : c'était une valeur ramenée en silence (`010-reglages.md` A11.51 (f)), et une aide qui dort par tranches d'une nanoseconde occupe un cœur entier. (b) `SettingsReturns::new` devient `pub(crate)`, comme `SettingsMailbox::new`, avec le même essai de compilation refusée. (c) **`FrameSettings::check` refuse `frame.tracks.initial` au-dessus de `frame.tracks.limit`**, en nommant les deux clés ; un test pose chaque champ juste sous sa borne basse et juste au-dessus de sa borne haute et attend le refus qui nomme le réglage : toutes les lignes de `check`, pas quatre. (d) **La portée `track`** de dix réglages est celle du §9, mais le conducteur lit une seule valeur pour toutes ses pistes : `frame-L3` donne à chaque piste sa lecture, et `frame-L6` n'inscrit ces ensembles qu'ensuite ; d'ici là aucun ensemble `frame.*` n'est inscrit, si bien qu'aucune valeur posée sur une piste n'est acceptée sans effet. (e) Les tests `tests/l1_*.rs` et ceux de `src/clock/track_clock.rs` lisent des constantes les défauts déclarés et l'unité du socle qu'ils recopiaient : un défaut qui change ne laisse pas un test sur l'ancienne valeur (exception de fichiers : `crates/t3dd_frame/tests/l1_*.rs`). (f) Une documentation ne recopie pas une borne en chiffres : elle renvoie à la constante. (g) `frame-L6` dit dans `frame.status` le plafond des sous-pas d'une piste en `lockstep` quand il change sa cadence (comme le `010-reglages.md` A11.39 pour `max_ticks_per_job`), et déclare `frame.wait.helper_threads`, dont le refus « aucune aide » cite alors la plage. Lot : `levee-frame` ; (d) `frame-L3` et `frame-L6` ; (g) `frame-L6`

- (A11.53) (a) **`HelperSleepWaiter::with_sleep` refuse une tranche hors de la plage de `frame.wait.helper_slice_ms`, des deux côtés**, par la fonction qui contrôle déjà les bornes du conducteur : un seul refus, écrit une fois. (b) La table du test qui essaie chaque ligne du contrôle se compare aux réglages déclarés : un contrôle ajouté sans ligne dans la table fait échouer le test. (c) Sur le chemin du registre, chaque valeur est contrôlée deux fois (à la lecture, puis à la naissance du conducteur) : c'est à la construction seulement, et rien n'est à retirer. (d) Le remplissage d'un gabarit de message à partir de ses détails est écrit dans trois crates : un constructeur partagé du socle le dira une fois (`core-LT6`). (e) **Un test ne dépend pas de la charge de la machine** : `a_slow_skipping_stage_never_starves_the_master` a échoué une fois sur `develop`, machine très chargée (son étage lent dessine sur un vrai fil, que le test n'attendait pas) ; il attend des faits au lieu du temps qu'un fil a eu (exception de fichier : `crates/t3dd_frame/tests/l2_cases/lots.rs`, pour ce test et ceux de la même forme). Lot : `levee-frame`

- (A12.67) **« un pas sur n » se répartit par entité** : pour `OneIn(n)`, la porte de `StepQuota` reste ouverte à chaque pas (sauf quota nul) et `StepQuota::is_due(entité)` dit si l'entité est due à ce pas (`(index du handle + pas) mod n == 0`), une comparaison par ligne visitée, la même au rejeu ; le diviseur est préparé une fois par pas : aucune division par ligne ; le quota compte les entités servies. `Rate(r)` garde la porte fermée hors de sa cadence (plan nul). L'étalement par rang de système est retiré. Un rangement par groupe de phase (aucune ligne non due visitée) reste une voie pour P6d, à mesurer par `bench/pnj-…`. Lot : `frame-L3` (retouche)

- (A13.73) **un nœud de famille tourne en une seule tâche** : `StepQuota::build` appelle `NeedBuild::single_task`. Avant, chaque tâche d'un nœud coupé en blocs recevait la part entière du nœud : un système servait jusqu'à k fois sa part, k dépendant de la taille des blocs et du nombre de participants, donc de la machine, et le même quota relevé ne rendait plus le même monde. Le corps sert ses lignes dans l'ordre de sa première requête, qui ne dépend ni des blocs ni de la machine (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9), à partir du curseur du module, et compte ce qu'il sert une seule fois ; le dépassement reste borné par le nombre de nœuds (70 (f)). Rien de plus par entité ; le nœud n'est plus coupé (les autres nœuds du pas restent parallèles). **Voie retenue pour rendre le parallélisme, avant le premier système de famille du moteur** : la part d'un nœud devient une fenêtre de rangs de sa première requête, que `t3dd_ecs` restreint avant de couper le nœud (`004-monde-entites-et-composants` 28.1), avec un curseur par membre tenu par `FamilySteps` et avancé par le nœud 1 seul ; le nœud redevient parallèle, et les lignes hors de la fenêtre ne sont plus visitées. Écartées : une part par tâche au prorata (les lignes servies dépendraient du découpage), un compteur partagé (l'ordre d'arrivée des workers déciderait), un test par entité sur un index haché (le plafond ne serait qu'approché). Le passage de « un pas sur n » des index aux rangs (retour sur le A12.67 : des entités créées en motif régulier tombent aujourd'hui toutes sur le même pas) se tranche avec le banc des PNJ, à P6d. Lots : `frame-L3` (la seule tâche) ; `ecs-L12` et `frame-L11` (la fenêtre, lots neufs)

- (A13.74) **une famille de plusieurs passages tient dans une seule phase** : l'assemblage refuse une famille `SubSteps` dont les membres déclarent plusieurs phases, par le code neuf `frame.family_across_phases`, qui nomme la famille et deux de ses membres (des sous-pas s'enchaînent sans point d'application entre eux, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9 ; sur deux phases il y en aurait deux). La place d'un nœud dans sa famille est `passage × membres + rang du membre`, calculée à la liaison (`FamilySteps::new`) et non par l'ordre où les rangs ont été poussés ; **le rang du membre se compte parmi les membres placés de la famille dans ce monde, à ce passage** (compté dans son unité de tri, tous les membres d'une famille d'un seul passage prenaient la place 0 et le quota était dépassé à chaque pas ; un membre écarté d'un monde laissait une place vide et un passage ne jouait pas ; tests `single_pass_family_shares_its_quota_among_its_members`, `a_member_left_out_leaves_no_empty_place`) : quand le réglage n descend, les nœuds des passages < n reçoivent toute la part, ceux des passages ≥ n rien (avant, un passage était sauté et une part perdue). Une famille d'un seul passage reste permise sur plusieurs phases. Tests `family_across_phases_refused`, `lowered_passes_share_every_pass`. Lot : `frame-L3`

- (A13.75) **le budget d'une famille se règle** : `frame` déclare l'ensemble `FrameFamilyBudgets`, un réglage à clé `frame.family.*.budget_permille` (`keys = "frame_families"`), dans `src/settings/service.rs`, avec les bornes, sources, portée et prise d'effet du §9 ; la clé de chaque famille et **son défaut** (celui que le module déclare avec la famille, DEC-171) sont donnés au gel par l'hôte (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 1) ; le nœud 1 relit la copie seulement quand les réglages du monde ont changé (A13.76), et range dans l'état de chaque famille le budget et sa valeur en nanosecondes ; sans copie, le défaut du module. Écartés : un défaut commun où 0 voudrait dire « celui du module » (`setting.get` montrerait une valeur qui ment), un réglage par module (le design veut un seul nom). `FAMILY_BUDGET_PERMILLE` devient une constante `Setting bound (frame.family.*.budget_permille):`, que lisent la déclaration et `Families::declare`. Le quota d'un pas reste relevé (`frame-L6`). le budget par défaut d'une famille se donne par un `t3dd_settings::KeyDefault` (la valeur, le module, le texte de la constante), écrit par `key_default!` : `SystemFamily::default_budget_permille`, un simple nombre, perdrait le texte, et la jointure des constantes `Setting default (frame.family.<famille>.budget_permille):` ne pourrait pas se faire ; l'ensemble de clés `frame_families` ne sert que ce réglage (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 2) ; à `frame-L3b`. Tests `family_budget_follows_its_setting`, `family_budget_default_comes_from_its_module`. Lots : `frame-L3` (la seule étiquette de la constante) ; `frame-L3b` (l'ensemble, sa lecture au nœud 1), après `reglages-defaut-par-cle` ; `core-L7b` avec `core-L6` (les clés et leurs défauts ; déplacé de `core-L7a` le 2026-11-27, qui n'attend ni `core-L6` ni `frame-L3b`)

- (A13.76) **ce que le nœud 1 paie pour les familles** : il relit les réglages des familles (`quota_weight`, les n des sous-pas, les budgets du A13.75) seulement quand la version des réglages du monde a bougé depuis sa dernière lecture (une comparaison par pas, `004-monde-entites-et-composants` 28.3 ; d'ici là, les comparaisons par ensemble d'aujourd'hui, sous un seul emprunt), et une fois à la liaison ; il garde, par famille, le budget en nanosecondes, la durée d'un sous-pas et le partage, refaits seulement quand le pas nominal, le budget, n ou le quota changent (le pas nominal comparé une fois par pas pour toutes les familles) ; la cible de `OneIn` avance d'un pas par une comparaison et une soustraction, le reste n'étant calculé qu'au premier pas d'un lot qui ne suit pas le précédent (une ancre neuve, un retour en arrière) ; `Rate` garde l'instant de sa prochaine ouverture (une division par ouverture, plus par pas) ; la moyenne et le quota ne se recalculent que pour une famille qui a rendu un compte. Un seul emprunt de l'état des familles par pas ; le nœud 1 n'ouvre les familles que si le graphe tient au moins un système d'une famille. Une lecture ratée du réglage n et une valeur hors de la borne ont chacune leur message. Rien par entité ne change. Tests `due_target_follows_consecutive_steps`, `rate_family_opens_at_its_cadence`, `family_settings_read_again_only_when_copies_change` (`frame-L3b`). Lots : `frame-L3` ; `frame-L3b` pour l'emprunt par clé (`003-graphe-d-un-pas.md` A13.80) et la comparaison unique de la version des réglages du monde le partage est refait dès que le nombre de passages change, même si la famille a servi au pas d'avant et que son quota n'a pas bougé (sinon des unités se perdent quand n descend, et le budget est dépassé quand n remonte) ; la lecture à la liaison ne lit que les copies de réglages qui existent déjà (aucun avertissement pour une copie pas encore née), et le premier pas ne relit pas ce que la liaison a lu. Tests `changed_passes_redo_the_share` (un second pas après le changement, dans les deux sens) ; **`family_never_slows_the_step` reste le nom du test de l'exigence T-ANI-15** : il compare ce que le moteur sert à un compte fait à part, jamais au calcul du système d'essai.

- (A13.88) (a) **un ensemble de systèmes nommé est un module** : une contrainte `after` ou `before` dont le nom n'a qu'un segment vise tous les systèmes de ce module **placés dans la même phase** que le système qui la déclare (« après `physics` » suit le dernier, « avant `physics` » précède le premier ; une famille de plusieurs passages reste une unité, `003-graphe-d-un-pas.md` A13.77) ; les systèmes du module qui tournent dans une autre phase sont déjà rangés par l'ordre des phases et ne sont pas visés ; un module absent du projet, ou sans système dans cette phase, ne lie rien (comme un système absent, `003-graphe-d-un-pas.md` A13.77 ; DEC-101) ; un système qui se range par rapport à son propre module est refusé par `frame.order_cycle`, comme tout cycle ; les arêtes se posent une fois, à l'assemblage du gabarit (rien par pas). Aucune déclaration neuve : le module de chaque système est déjà dans sa déclaration. Écarté : un ensemble déclaré à part par un attribut neuf (un nom de plus à tenir, sans besoin connu). Avant, la contrainte ne liait rien, sans erreur ni journal, alors que `#[system]` l'accepte et que le manuel la promet. Tests `after_a_module_follows_its_last_system`, `before_a_module_precedes_its_first_system`, `order_to_a_module_absent_or_of_another_phase_binds_nothing`, `system_ordered_against_its_own_module_is_refused`. Le manuel (`docs/help/en/world/systems.md`) dit cette règle, les phases du pas (`simulate` par défaut, `react`, `publish`, `send`), les refus (`frame.unknown_phase`, `frame.order_cycle`) et le départage par l'ordre de déclaration. (b) **mineurs** : le code `frame.returns_full` (le nœud 1 : la liste des retours est pleine alors qu'une version est due) entre au §9, qui se lit aussi avec les codes `010-reglages.md` A12.62 ; `set_settings_service` garde son `bool` dans ce lot (faux : l'état du service principal est dans un lot, rien n'est posé) et prend à `frame-L3b`, avec le A12.55, la forme du crochet (gardé, posé au retour, sans valeur rendue) ; un système qui prend `StepQuota` sans être membre d'une famille reçoit une erreur qui dit que ce paramètre veut une famille, jamais « type inconnu » ; le vidage du monde écrit au journal un texte sans nom de sujet ; le fichier du nœud 10 s'appelle `src/step/close.rs`. Le §4 porte les signatures en vigueur d'`assemble` (A12.60) et de `SystemFamily` (A12.70 (c)). **(c)** : une contrainte vers un module qui n'a **aucun** système dans la phase et dont tous les systèmes présents tournent dans une phase que la contrainte contredit (« après `net` » depuis `simulate`, quand tout `net` tourne en `send`) est refusée par `frame.order_cycle`, comme la même contrainte écrite avec un nom de système : l'auteur n'obtient jamais sans un mot l'inverse de ce qu'il a écrit ; un module absent, ou dont les systèmes des autres phases s'accordent avec l'ordre des phases, ne lie rien (inchangé). L'assemblage tient le dernier nœud placé de chaque système et ne parcourt que les systèmes de la phase : une contrainte vers un module coûte les membres visés, jamais une recherche dans tous les nœuds placés par membre. Le refus d'un système qui prend `StepQuota` hors d'une famille garde sa raison jusqu'au message de l'erreur du pas (l'auteur du jeu la lit à l'assemblage, pas seulement un code). Tests `order_to_a_module_of_a_contradicted_phase_is_refused`, `after_a_module_with_a_substep_family_follows_its_last_pass`, `quota_outside_a_family_says_why_at_assembly`. **Précisions de (c)** : le contrôle d'une contrainte vers un module se fait sur les systèmes **déclarés** du module, jamais sur ceux qu'un monde garde : le même projet est accepté ou refusé pareil sur le client et sur le serveur. Un nom de module ne vise que les systèmes de la phase (règle (a)) : un module sans système dans la phase dont un système s'accorde avec l'ordre des phases et un autre non ne lie rien et n'est pas refusé (seul le cas où **tous** contredisent l'est, comme une faute certaine) ; le manuel le dit en ces termes. Quand le module contredit sur plusieurs phases, le message nomme la plus proche et le dit (« the nearest »). Une contrainte vers un **système** d'une phase contredite rend un message du même modèle (le système, la cible, les deux phases). **Tout refus de la construction d'un système à l'assemblage garde sa raison entière** dans le message de l'erreur du pas (le texte de l'erreur de l'ECS, bâti hors du pas, pour chaque variante : pas le seul quota ; le texte du quota vit une fois). **L'assemblage est proportionnel à ce qu'il lit**, « avant » comme « après » : une liste inverse bâtie une fois (les places dont un « avant » vise ce système), une lecture par arête ; la règle « ce que vise une contrainte » vit une fois, dans l'index ; le tri du graphe prend ses unités prêtes dans une file triée par place (le même ordre qu'aujourd'hui, au bit près), jamais un parcours de toutes les unités par unité placée. Tests `order_to_a_module_contradicted_on_two_phases_names_the_nearest`, `before_a_module_with_a_substep_family_precedes_its_first_pass`, `a_refused_system_says_why_at_assembly`. Lot : `frame-L3`

- (A13.112) **Un marqueur de plus** : `PacingMarker::InputSample`, posé par l'échantillonneur de la frontière, toujours, comme les autres (§3.16 point 6) ; les outils des fabricants le demandent (T-LAT-13). L'énumération reste fermée ; les jalons propres au jeu vivent dans les marqueurs de `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`. Lot : `frame-accroche-entrees`
  - Précision du lot `frame-accroche-entrees` : le conducteur pose ce marqueur, car lui seul tient `PacingMarkers`. Il le pose après `SimStart`, une fois par lot de pas dont la piste échantillonne les entrées. Le premier nœud de ce lot fait l'échantillonnage. L'heure du marqueur est donc celle du départ du lot, à la fin des départs du cycle. L'heure exacte de l'échantillonnage est `BoundaryAt::now` ; un calcul de latence part d'elle ou de l'heure de l'entrée, jamais du marqueur.

- (A15.140) **Retouches du second tour de `frame-L3b`.** (a) L'essai de l'ordre des commandes jouées en parallèle vérifie l'ordre complet (chaque bloc envoie une valeur à lui, dans la borne déclarée) ; il ne prouve pas que plusieurs fils ont joué les blocs : rien dans l'ordonnanceur ne dit quel fil a joué une tâche, et le partage dépend de la charge, donc un essai qui l'exigerait dépendrait d'un délai. Écarté : un compte des fils d'un lot dans `RunReport`, une écriture de plus à chaque lot pour un seul essai. (b) **Le nœud S1 n'échange ses deux listes d'entrées que lorsqu'une entrée est refusée** : aucune liste de rechange à tailler d'avance, aucune allocation aux premiers lots. (c) `a_refused_reload_waits_for_the_next_lot_of_service` tourne seul parmi les essais : il compte une ligne du journal que d'autres essais écrivent aussi. (d) La fin d'une attente de rechargement se dit quelle que soit sa fin (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md` point 15). Lot : `frame-L3b`.

- (A15.141) **Une valeur redite à l'identique garde son « rechargé ».** Le « rechargé » d'une cible n'est retiré que si les attentes de cette cible ont changé (la part des sous-pas en lockstep pour l'horloge de la piste, les autres pour les emplacements d'image) ; alors l'horloge est remise à relire, recharge et le redit. Sans cette règle, une valeur remise puis redonnée dans le même lot de service retirait le « rechargé » sans rien relancer : `setting.get` disait « en attente » une valeur que l'horloge jouait déjà, jusqu'au prochain changement d'un réglage de l'horloge. Essais : `a_value_told_again_unchanged_keeps_its_reloaded` ; `a_reload_is_told_before_the_entries_of_the_facade` (la façade des essais donne une liste d'entrées de réglage ; une écriture poussée dans le service passe avant elles) ; `a_pending_clock_value_put_back_reloads_nothing` (l'anneau reste le même : `ConductorStatus::clock_reloads` ne bouge pas, A18.171). Les commentaires que le balayage des numéros a rendus faux ou vides sont retouchés. Lot : `frame-L3b`. (La retouche de performance de ce tour sur la vidange des commandes envoyées est retirée : `003-graphe-d-un-pas.md` A18.170.)

- (A18.171) **Le nombre de rechargements de l'horloge se lit** : `ConductorStatus::clock_reloads: u64`, augmenté une fois à chaque rechargement que le conducteur joue (jamais sur un pas ni sur un cycle sans rechargement : aucun coût par image). L'essai `a_pending_clock_value_put_back_reloads_nothing` attend que ce compte ne bouge pas : c'est ce qui dit « l'anneau reste le même ». `frame.status` le montre (champ `clock_reloads`, lot `frame-L6a`, une ligne de plus à ses retouches). Lot : `frame-L3b` (le compte et l'essai).

- (A14.136) **L'attente du conducteur.** `core-L7b` déclare `frame.wait.method` et `frame.wait.spin_margin_us` (défauts, bornes, sources, portées et prises d'effet du §9) et écrit leur lecteur dans la crate : `FrameWaitSettings::make_waiter(&self, os) -> Result<Box<dyn ConductorWaiter>, FrameError>` (l'horloge, l'ordonnanceur et `frame.wait.helper_*` que prennent les attentes ; le fait `os` lu par la règle dérivée ; l'attente de la cible choisie à la compilation ; une méthode que la cible ne porte pas est refusée sous le code `frame.wait_method_unavailable {method, os}`, A29.1), que l'hôte appelle quand il monte l'attente (la façade de `core-L7`) ; `frame-L6b` déclare `frame.wait.timer_slack_ns` et sa pose ; la marge de minuterie est posée sur le fil du conducteur par l'ordonnanceur (Linux, Android). Le code de Linux et d'Android est écrit derrière sa cible, **non mesuré** : la machine de mesure ne l'exécute pas (DEC-142, DEC-148). **Ce que la CI en fait** (A17.162) : Linux : le code est compilé, passé au linter et essayé par la tâche Linux de la CI (`build`, sur `ubuntu-latest`), non mesuré. Android : écrit derrière sa cible, ni compilé ni essayé par la CI aujourd'hui (l'étape `mobile-targets` ne compile pour `aarch64-linux-android` que les crates du socle, et `t3dd_frame` est de la couche 1) ; le chemin commun à Linux et à Android (`target_os = "linux"` ou `"android"`) est compilé sous Linux. Essai : `waiter_made_from_its_settings` (`make_waiter` pour chaque méthode).

- (A32.2) (**précise** la table des plateformes) Les lignes `ParkWaiter` (macOS, iOS, iPadOS ; Linux, Android ; le repli de Xbox et de PlayStation) se lisent « `ParkWaiter` sur son drapeau » (`002-architecture-conducteur-et-lots.md` A32.1) ; le moyen de dormir ne change pas (le sémaphore de libdispatch, le futex de la bibliothèque standard). **Sur toutes les plateformes, `wasm32-unknown-unknown` compris** : `WakeTarget::Flagged` et `of_flagged_thread`, exclus de cette cible tant que seule l'attente à fils d'aide les employait, y sont compilés, puisque `ParkWaiter` l'est ; aucun autre fil n'y gare celui du conducteur, la règle n'y coûte qu'un échange. `HelperSleepWaiter` et l'attente sur futex à échéance (`WakeTarget::Futex`, qui dort sur son propre mot) ne changent pas.

- (A34.7) (**précise** le point 7) **Un réveil ne fait que ce que l'attente en vigueur lit.** Sous Linux et Android, la poignée de réveil ne porte pas trois actions à chaque réveil (le drapeau, le mot du futex, le réveil du fil) : elle porte un mot de méthode, posé par chaque attente quand elle est faite (`make_waiter_over` : le parc, le parc puis la boucle, les fils d'aide le posent à « parc », l'attente futex à « futex ») ; un réveil pose le drapeau, lit ce mot, puis bouge seulement le mot du futex ou seulement le fil. **Aucun réveil perdu au remplacement** : l'attente neuve écrit sa méthode, puis lit ce sur quoi elle dort (le drapeau avant un parc ; le compte puis le drapeau pour le futex), le tout dans l'ordre unique de `SeqCst` ; un réveil qui a lu l'ancienne méthode a posé son drapeau avant, et l'attente neuve le voit. L'attente futex prend le drapeau à chaque retour, après avoir lu le compte, pour qu'un parc fait après elle ne revienne pas pour un réveil qu'elle a déjà pris. Ailleurs (macOS, Windows…), rien ne change : le drapeau et le réveil du fil, deux actions. Coût : une lecture atomique de plus par réveil sous Linux et Android, une action de moins. Essai : `a_wake_not_taken_passes_to_the_wait_made_over_its_handle`.

- (A34.8) (**corrige** A34.7) **Un réveil laissé dans le seul mot du futex n'est pas perdu au passage au parc.** L'attente futex, à chaque retour, lit le compte puis prend le drapeau : un réveil qui a posé son drapeau, que ce retour a pris, et dont le compte bouge après la lecture, ne reste que dans le mot du futex, que l'attente futex suivante aurait vu, mais qu'un parc ne lit jamais ; sous Linux et Android, le conducteur dormirait alors jusqu'à son échéance, ou pour toujours sans échéance. Règle : quand une attente parc ou à aides remplace une attente futex (`make_waiter_over`), l'échange du mot de méthode (`swap(false)`) lève le drapeau s'il valait « futex » ; une attente futex faite par-dessus une attente futex relit le compte et tiendrait pour vu un réveil dont l'ancienne a pris le drapeau avant que son compte bouge : le mot de méthode lève donc le drapeau dès que la méthode d'avant était « futex », quelle que soit la nouvelle (`008-api-publique.md` A34.15 (c)). **Ordre qui prouve qu'aucun réveil ne se perd** : l'échange se fait sur le fil du conducteur, après le dernier retour de l'attente futex ; tout réveil qui a lu l'ancienne méthode l'a lue avant l'échange dans l'ordre unique de `SeqCst`, et a posé son drapeau avant cette lecture ; le drapeau levé après l'échange le couvre, quoi que l'attente futex ait pris ; un réveil qui lit la nouvelle méthode pose le drapeau et réveille le fil. Coût : au plus un cycle à vide, au seul changement d'attente depuis le futex ; rien en régime établi. Essai : `a_wake_left_in_the_futex_word_ends_the_wait_after_it` (`src/conductor/waiter_choice.rs`, Linux et Android seulement) : un réveil posé dans le seul mot (`FutexWord::wake`), puis le parc, puis une attente futex faits par-dessus : la première attente revient aussitôt, la deuxième attend son échéance (le réveil pris n'est pas vu deux fois), un réveil donné après la finit. Pas exécuté sur la machine de mesure : vérifié par `cargo clippy --all-targets --target aarch64-unknown-linux-gnu` sur `t3dd_frame`, `t3dd_tasks`, `t3dd_gpu`, `t3dd_engine` (compilateur C et archiveur remplacés pour l'occasion, les objets C n'étant pas liés par une vérification), ce qui a aussi relevé `unavailable` jamais employée sous Linux et Android, compilée hors de ces systèmes seulement.

- (A39.1) **Le fait.** `FrameConductor::add_output_stage(&mut self, scheduler, name, stage)` (`src/conductor/cycle.rs`) ne s'appelle que par qui tient le conducteur : la façade avant `run`, les essais. Un module ne le tient jamais (le conducteur vit sur son fil, `core.md` §3.7). `ServiceContext::output` prête un `&OutputBoard` (A36.6), qui ne donne que les demandes d'image et les places d'activité. La « commande qui ajoute ou retire un étage, à S2 » n'existe pas, et ne peut pas exister telle quelle : un étage est du code (`Box<dyn OutputStage>`), une commande porte des données. Ajouter l'étage par la façade avant `run` (la proposition (b) de l'implémenteur) casse les fenêtres créées en marche, le rechargement de `present` qui garde ses fenêtres (`present_reload_recreates_surfaces_in_kept_windows`) et plusieurs fenêtres

- (A39.5) **Les places et leur génération.** Une place libérée est reprise par l'ajout suivant dont la borne d'activité (`frame.output.activity_holders_max` de sa portée) est celle de la table déjà faite pour la place ; sinon l'ajout prend une place neuve (au plus 65 536, de 0 à 65 535). Chaque place a un mot atomique : sa génération (`u32`, montée au retrait) et son bit « partant ». Au retrait, les places d'activité de l'étage sont rendues avec la cause neuve **3 `stage_removed`** de `frame.output_activity_released` ; une `OutputActivity` porte la génération de sa prise, et `register` sur une génération passée est refusé par `frame.unknown_output` (une lecture atomique de plus, hors de l'image). Une demande d'image (`ImageRequestHandle::request`) d'un `OutputId` dont la place a changé d'étage fait au plus une image de plus au nouvel étage : sans faute, dit à la documentation de la poignée. Dans le conducteur, une place libre ne garde ni boîte, ni graphe, ni copies ; l'ordre des étages (`order_stages`) ne liste que les places tenues

- (A39.7) **Les groupes d'images : jamais deux images dehors, et chacun son tour.** `OutputStage::image_group(&self) -> Option<ImageGroup>` (`ImageGroup(u32)`, `None` par défaut), lu à l'ajout. Le conducteur tient, par groupe connu, une entrée réservée à l'ajout (au plus une par étage) : un mot « une image dehors », la liste de ses étages dans l'ordre de leur ajout, et **le rang du dernier étage parti**. **La règle** : tant qu'une image du groupe est dehors, aucun étage du groupe n'est interrogé (`image_due` n'est pas appelé, son calendrier ne bouge pas), et une image menée sans `image_due` (pas à pas, battements d'une horloge externe, hôte) attend de même. **Le tour de rôle** : quand le groupe est libre, le conducteur interroge ses étages **en commençant par celui qui suit le dernier parti**, dans l'ordre circulaire du groupe ; le premier qui rend une image part. Ainsi, quand tous les étages d'un groupe sont dus à chaque retour (une image plus longue que la période de son étage), ils partent l'un après l'autre et chacun dessine ; le maître de phase n'a aucune préséance dans le groupe : il garde la phase des pistes, pas le tour de la carte. Sans cette règle d'équité, un maître dû de nouveau à chaque retour de sa propre image affamerait les autres (D15). Hors groupe, rien ne change. **Le coût de deux sorties sur une carte** : la seconde attend le retour de l'image de la première, c'est-à-dire la durée de son graphe sur le processeur (préparation, encodage, soumission ; pas le temps de la carte), au plus une image de latence de plus pour elle quand les deux sont dues au même instant ; dit au manuel. Une carte qui encoderait deux images à la fois ne gagnerait que ce temps-là, la file de la carte servant de toute façon les images l'une après l'autre (`gpu.md` amendement [`046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md) ligne 5). Compte `group_waits` (cycles où un étage a attendu son groupe) dans `frame.status`. Coût : rien pour un étage sans groupe ; une comparaison par étage groupé et par cycle ; aucune allocation. Raison de la règle : une carte n'encode et ne soumet qu'une image à la fois (`gpu.md` §13.6, A10 ligne 218 (5), `001-frame-sommaire-et-validation.md` A47) ; sans elle, deux fenêtres sur la même carte feraient refuser une image sur deux

- (A39.13) **État de l'art**. Un moteur à monde de rendu séparé reconstruit à chaque image la liste de ses fenêtres depuis le monde principal (Bevy : `extract_windows` à chaque image, une fenêtre créée en marche reçoit son entrée à la première extraction qui la voit, puis `create_surfaces` et `prepare_windows`) [Bevy, `bevy_render/src/view/window/mod.rs`, https://docs.rs/crate/bevy_render/0.17.3/source/src/view/window/mod.rs]. Ce design ne paie rien par image : la liste ne change qu'à un dépôt, et seul le cycle qui l'applique paie. Côté de l'app de référence, la spec relève un vidage complet de la file de la carte au redimensionnement d'une vue sous Metal (`docs/specs/000-etudes/011-affichage-a-l-ecran-et-latence/etude-reference.md`, CL-10, LAT-F12) : ajouter ou retirer une sortie ici n'attend ni la carte ni une image. Rien ne change à l'image : C-11 sans objet ; C-10 : aucun coût par image

- (A42.3) (précise A39.5) **La table des places vit dans le tableau des sorties** (`src/conductor/activity.rs`), à côté des tables d'activité qu'elle porte déjà par place : le mot de chaque place (sa génération sur 32 bits, un bit « tenue », un bit « partant ») est dans l'entrée d'activité de la place. Les places rendues sont tenues par le conducteur, par borne (A42.10) : aucun ajout ne parcourt les places. La borne de 65 536 est celle du type de l'identifiant (`u16`) : la 65 537e demande est refusée, faute de place représentable. **L'essai** `a_full_table_of_places_refuses_the_add` pose donc comme faute l'identifiant qui reboucle (`made as u16`) : la place 65 536 prise comme la place 0, déjà tenue (vue rouge)

- (A42.8) **Le dernier étage retiré en pas à pas.** Une piste au pas (`lockstep`) sans étage attend, comme une piste en pause : elle ne lance aucun pas et son temps de jeu ne bouge pas ; le premier étage ajouté relance le tour. `frame.lockstep_needs_output` ne reste qu'au départ, ce que le §3.16 promet (« le mode exige un étage de sortie ») : tant qu'aucun étage n'a jamais été gardé (un drapeau à part, pas le compteur de `frame.status`), une piste au pas fait échouer le cycle, **à sa fin** : les demandes d'étage du cycle appliquées (un étage déposé avant `run` passe d'abord), les lots revenus repris, le tableau d'état écrit ; ensuite, plus jamais. Le test est en O(1) : un compte des pistes au pas, tenu à l'ajout d'une piste, recompté seulement après le prêt d'une piste à un essai (`track_mut`, compilé pour les essais seulement : aucun hôte ne reçoit la table des pistes à changer, il forme et dissout un groupe par `FrameConductor::form_group` et `dissolve_group`) tant qu'aucun étage n'a été gardé ; le conducteur lui-même change le mode d'une piste entre `realtime` et `external`, et, depuis le passage de mode en cours de route, vers le mode que demande `frame.clock_mode`, dont `lockstep` (le refus de ce passage sans étage est la précision qui suit). `run` passe par `drain` même quand il sort sur une erreur : les lots en vol reviennent. Une demande déposée après la chute est appliquée : la première nouvelle des étages non lue **réveille le conducteur, au repos ou en jeu** (une piste au pas sans étage n'a aucune échéance qui amènerait le cycle suivant), un cycle de plus à une nouvelle, rare. **Essais** (`tests/stages_in_play.rs`) : `a_track_in_lockstep_waits_without_a_stage_then_plays_with_the_next` (boucle possédée : l'étage déposé avant `run`, retiré, un autre déposé plus tard ; faute : l'erreur rendue au cycle, rouge) ; `a_track_in_lockstep_led_by_its_host_waits_without_a_stage` (piloté par l'hôte : aucun pas sans étage, la chute et le nouveau dépôt appliqués à deux cycles différents ; fautes : l'erreur rendue au cycle, et la piste qui joue sans étage, rouges). **`frame.status` le dit** : l'entrée de chaque piste porte `waits_for_output`, vrai pour une piste au pas sans aucun étage tenu (lu à l'écriture de l'enregistrement de la piste, hors de l'image, aucune allocation) ; relu par `records_read_back_as_written`
- (A42.8, précision du 2026-12-19, lot de la spec 343) **Un passage à `lockstep` sans étage tenu.** Le conducteur tient un seul état vivant : `lockstep` est-il **en vigueur** ? Deux événements seulement l'écrivent, jamais le retour d'une piste. (1) Le passage de mode : vers `lockstep` avec un étage tenu, `lockstep` est en vigueur ; vers `lockstep` sans étage tenu, le passage est refusé et `lockstep` n'est pas en vigueur ; vers un autre mode, il n'est plus en vigueur. À chaque passage vers `lockstep`, le conducteur garde aussi le mode demandé juste avant. (2) L'ajout d'un étage pendant un refus : `lockstep` devient en vigueur. Le départ d'un étage ne change rien : les pistes en `lockstep` attendent alors comme en pause (A42.8). Un départ en `lockstep` met `lockstep` en vigueur dès la construction. **Pendant un refus**, une piste garde son mode, le journal écrit le refus avec le code `frame.lockstep_needs_output`, chaque cycle continue, et la piste passe en `lockstep` au premier étage ajouté. Une piste encore en `lockstep` au refus (un long lot en vol quand le mode a quitté `lockstep`, puis y revient sans étage) prend le mode demandé juste avant le passage refusé, refusée comme les autres, et joue avec ses sœurs. **L'attente est dite une fois** : quand le dernier étage part pendant un `lockstep`, ou quand des pistes entrent en `lockstep` en vigueur sans étage tenu (l'étage parti entre la lecture du passage et leur retour), le journal l'écrit avec `frame.lockstep_needs_output`, une seule fois jusqu'au prochain étage gardé. Un étage refusé à son ajout (la cadence en `lockstep` ne peut pas le suivre) ne compte pas : il ne rouvre pas l'attente et ne dit rien, ni « le dernier étage est parti ». La fermeture du conducteur ne dit pas non plus l'attente : aucune piste n'attend plus. **Une piste née**, quand le mode demandé est `lockstep` : en vigueur, elle naît en `lockstep` et, sans étage tenu, attend comme ses sœurs ; refusé, elle naît dans le mode demandé juste avant le dernier passage à `lockstep`, refusée comme les autres. Quand le mode demandé est un autre mode, elle naît dans ce mode, sans refus. Le reste de A42.8 ne change pas : un départ en `lockstep` sans étage jamais gardé fait toujours échouer le cycle ; le départ du dernier étage pendant un `lockstep` met toujours la piste en attente, comme en pause, et le journal le dit avec le même code. **Essais** (`tests/l3b_cases/clock_mode.rs`, sauf mention) : `a_switch_to_lockstep_with_no_stage_is_refused_then_taken_with_a_stage` (rouge au premier tour : le cycle échouait) ; `a_track_added_after_a_refused_lockstep_takes_the_mode_asked_before` (refus en cours ; rouge au tour d'avant : la piste née prenait le mode d'une autre piste) ; `a_track_born_after_the_last_stage_left_a_lockstep_is_born_in_lockstep_and_waits` (étage tenu au passage, puis parti ; rouge avant cette règle : la piste née prenait le mode d'avant et jouait seule) ; `a_track_born_after_a_refused_then_taken_lockstep_lost_its_stage_is_born_in_lockstep` (refus, étage ajouté, puis parti ; rouge avant, même faute) ; `a_track_born_after_two_refused_switches_takes_the_mode_before_the_last` (`realtime`, `lockstep` refusé, `external`, `lockstep` refusé : la piste née prend `external` ; `external` remplace `as_fast_as_possible`, dont les pistes ne laissent jamais revenir le service des réglages dans l'essai ; vert avant) ; `a_track_born_once_a_refused_lockstep_was_left_takes_the_mode_asked` (`lockstep` refusé puis `realtime` : la piste née reste en `realtime` même avec un étage ; vert avant) ; `tracks_that_enter_lockstep_after_the_stage_left_wait_and_the_journal_says_so` (l'étage part à chaque cycle après le passage, tour à tour ; le cas compté est celui où son départ ne dit rien, car aucune piste n'était encore en `lockstep`, et où les pistes finissent en `lockstep` : l'étage est parti avant qu'elles le prennent ; l'état ne se lit pas après le départ, car les pistes prennent `lockstep` dans le cycle même qui retire l'étage ; rouge avant : aucun mot du journal) ; `a_stage_refused_during_a_wait_says_nothing_more` (essai du module `cycle.rs` : pendant l'attente, un étage refusé à son ajout ; rouge avant : le journal répétait « le dernier étage est parti ») ; `a_track_still_in_lockstep_at_a_refused_switch_takes_the_mode_asked_before` (rouge avant : la piste restait en `lockstep` et attendait pendant que ses sœurs jouaient) ; `tests/stages_in_play.rs`, `a_track_born_in_a_lockstep_started_whose_stage_left_waits_as_the_others` (départ en `lockstep`, étage venu puis parti : la piste née naît en `lockstep` et attend ; vert avant) ; `tests/l3b_cases/birth.rs`, `a_track_born_after_a_refused_lockstep_takes_the_mode_asked_before` (naissances par le service après le passage ; vert avant aussi, il garde le chemin des naissances).

- (A42.10) (précise A39.5) **Les places rendues sont tenues par le conducteur, par borne d'activité**, jamais cherchées : un ajout prend la dernière rendue de sa borne, ou une neuve. Chaque borne garde de la place pour toutes les places faites de cette borne, réservée quand une place est faite : rendre une place n'alloue jamais, un retrait dans un cycle compris. **Un tableau ne sert qu'un conducteur** : un second conducteur fait sur un tableau déjà servi est refusé (`frame.board_served`, code neuf), le guichet du premier étant fermé pour toujours et le compilateur prêté une fois ; la relecture des places libres d'un tableau repris, sans usage, est retirée. L'essai `an_old_lease_never_removes_a_place_taken_again` passe au tableau (`src/conductor/activity.rs`) : un bail qui survit à son étage y est fait, sa place rendue puis reprise ; `a_board_serves_one_conductor` dit le refus

### 3.17 Troisième passe : l'entrée datée d'une cellule, l'étape d'interface, l'horloge des effets, l'échange du code, la visée au dernier instant

Sources : les études verrouillées de l'audio, de l'interface en jeu, des grands mondes, des effets
visuels et du code de jeu (DEC-185 à DEC-206) ; T-MON-5, T-UI-2, T-AUD-4, T-AUD-14, T-EFX-25, T-JEU-5,
T-JEU-6, T-JEU-25. **P1 prévoit, il ne code pas les chantiers suivants** : chaque point dit le crochet
que la boucle offre, ce qui reste au chantier suivant, et ce qu'il coûte quand son module est absent.

**1. Une cellule entre au pas N, comme une commande (T-MON-5, DEC-169, DEC-195).** Le module du monde
(P6) annonce « la cellule X, à la version H, entre au pas N » par une **entrée datée** sur le pas
(`Tick(N)`), rangée dans la même file que les actions de jeu datées et appliquée au nœud 1, étape (a′)
(§3.7), dans l'ordre de sa clé. Le contenu d'autorité qu'elle fait naître est un lot d'origine
`BatchOrigin::Cell { cell, version }` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.2 : fonction pure de l'empreinte de la cellule
et de son écart), appliqué au nœud 1 et **coupé par des comptes** (un nombre de lignes, jamais une
durée, donc la même coupe sur toute machine), qui **ne fait pas monter le plancher** du retour en arrière : un retour avant N défait la cellule, la
rafale la rejoue au pas N comme une commande datée. Le relevé du rejeu l'écrit comme toute entrée
datée. La présentation de la cellule (terrain visible, végétation, eau) n'entre pas dans le monde
simulé. P1 n'ajoute aucune étape : la file datée et l'étape (a′) existent ; ce que P6 apporte, ce sont
la commande, la clé de cellule et le contenu. Test `dated_cell_entry_replays_under_rewind`
(`frame-L9`, option `rollback`, avec un module témoin qui produit une cellule par une fonction pure) :
retour avant N, cellule défaite, rejouée à l'identique. Coût sans monde ouvert : aucun.

**2. L'étape « interface », après la simulation, à budget en temps (T-UI-2, T-UI-1).** Le graphe de
l'image gagne une étape **interface**, placée après la prise des emplacements publiés et avant la
préparation du rendu : elle fait tourner les systèmes du module `ui` sur l'arbre d'interface, qui vit
dans l'ECS **hors de la photo du monde** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, T-UI-1 ; il n'est ni prédit, ni répliqué, ni
rembobiné : l'étape vit dans **un monde à part, hors de la photo**). Son budget est une fraction de la période de l'image (`frame.ui.budget_permille`) ; la mise
en forme du texte et la mise en page qui ne tiennent pas dans le budget partent en tâches de fond
(bande `Deferred`), leur résultat est pris à une image suivante, et l'image part avec l'interface
d'avant : **l'étape n'attend jamais**, elle le dit (`frame.ui_over_budget`, compté dans
`frame.status`). Ses arènes sont celles des workers, remises à zéro à la fin de l'étape (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.16, point 3). Sans le module `ui`, l'étape n'a pas de nœud. Tests `ui_stage_absent_without_module`
et `ui_stage_never_waits_over_budget` (`frame-L4`).

**3. L'horloge des effets, un service de la boucle (T-EFX-25, DEC-201).** Les effets ont **leur
propre pas fixe**, séparé du pas de jeu et de l'image : `EffectClock`, un accumulateur exact (en
nanosecondes entières, rendu en `RationalTime` à 10⁹ par seconde, sans dérive, qui ne recule jamais quand la cadence change) avancé à chaque image de la durée affichée multipliée par son échelle,
qui rend le nombre de pas d'effets dus à la cadence `frame.effects.rate_hz`, et qui donne **l'âge d'un
effet** (le temps d'effet écoulé depuis sa naissance datée) : l'âge est **déduit**, jamais écrit dans le
monde ni dans une sauvegarde ; au plus
`frame.effects.max_steps_per_image` (au-delà, le temps est abandonné et dit). L'horloge offre la pause,
l'échelle, le saut d'une durée et le préchauffage (N secondes jouées avant la première image d'un
effet) ; la pause du jeu la suspend si `frame.effects.follow_game_pause` le dit. En `lockstep`, le
nombre de pas d'effets d'une image est une fonction exacte du numéro d'image (le rapport rationnel
entre les deux cadences) : le film garde des effets identiques à chaque lancement (DEC-201). La
simulation des effets elle-même, son nœud à deux versions et son budget de famille
(`frame.family.effects_sim.budget_permille`) sont à P6b (`ordonnanceur.md` §3.24, point 5). Un effet
annulé par une correction s'éteint sur `frame.effects.cancel_fade_ms` ; `frame.effects.late_max_ms`
reste à mesurer à l'écoute en P6b (§3.16, point 11 ; T-AUD-14). Tests `effect_clock_has_no_drift`,
`effect_clock_lockstep_is_a_function_of_image_number` (`frame-L4`). Sans le module `effects`, aucune
horloge n'existe.

**4. L'horloge du son, déjà une source extérieure (T-AUD-4).** C'est le point 3 du §3.16 : l'horloge du
périphérique fait foi, elle passe par `ExternalClockSource`, et la dérive avec l'horloge des images
se corrige sur le début des sons, jamais en rééchantillonnant en jeu. La durée d'un bloc en cadence
rationnelle (1602, 1601, 1602… à 30000/1001) se calcule par `Rate` (`core.md` §3.13). Rien de plus ici.

**5. L'échange du code de jeu, entre deux pas, dans le lot de service (T-JEU-5, T-JEU-6, DEC-203).** Le
rechargeur est à P7 et n'existe que sur le poste (module `code_reload`, jamais livré). La boucle lui
offre une **place** : un crochet du lot de service, `ServiceHook::CodeSwap`, pris entre deux pas,
quand aucun système ne tourne. Dans l'ordre : (a) la **photo de rechargement** des champs `saved`, par
le chemin « tout le bloc » d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (même sans l'option `rollback`) ; (b) le remplacement du code par
le rechargeur ; (c) `stop` puis `declare`, `prepare` et `install` des modules touchés (`core.md` §3.16,
point 5) ; (d) la relecture des champs par le pas de migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (le même que pour un
fichier) ; (e) la reprise. Les plafonds se disent **par rapport au pas** (T-JEU-5) : la pause entière, photo comprise, est plafonnée
par `frame.reload.max_pause_steps`, un nombre de pas nominaux, **le seul plafond** de la pause ; la photo
de rechargement (complète, option `full-photo` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, que `rollback` active) a en plus sa durée
maximale, une fraction du pas, `frame.reload.snapshot_max_permille`, que mesure `prep-etat-recharge`.
Au-delà de l'un ou de l'autre, le pas reprend en retard et le sujet `frame.reload_overran` le dit (avec
la partie qui a dépassé). Sans `code_reload`, le crochet est
vide : un test de pointeur nul par lot de service. Test `code_swap_hook_runs_between_steps` (`frame-L3`,
avec un rechargeur témoin qui arrête et réinstalle un module).

**6. La visée et la caméra relues au dernier instant (étude du code de jeu).** La caméra et la visée
se lisent sur la dernière entrée, juste avant la préparation du rendu, par le canal de présentation
tardive (§3.12, `LatePresented`) ; c'est ce que voit le joueur. La même lecture part vers la
simulation comme **intention de visée**, une commande datée sur le pas où tombe l'instant de l'image
affichée (le dernier pas qui commence au plus à cet instant, `tick_at`, §3.3) : le tir touche ce que le joueur visait, et le rejeu la retrouve. Test
`aim_intent_dated_to_the_shown_step` (`exemple-L2`, P2). Sans module d'entrées, rien n'est lu.

**7. Un seul format de test de jeu (T-JEU-25).** Le relevé du rejeu (§3.11) et les empreintes tous les
M pas (§3.16, point 10) **sont** ce format : un fichier de commandes datées et des empreintes d'état à
des points de contrôle. Ses quatre usages (non-régression d'une mécanique, preuve « solo = deux pistes
reliées », rejeu d'un bogue du terrain, fichier d'or d'une sauvegarde) n'ajoutent rien à la boucle ;
`docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (P7) en écrit l'outil.

**8. L'éditeur, un consommateur de la boucle (étude `etude-editeur.md` §5, DEC-207).** Chaque fenêtre de
l'éditeur est un **étage de sortie** à elle (§3.16, point 5), avec sa cadence, son verrouillage de phase
et ses réglages de portée `output` : **un rythme par fenêtre**. `frame.output.redraw = on_demand`, le
**défaut de tout hôte, jeu compris** (`005-scene-immobile-et-latence.md` A22.1), fait redessiner une fenêtre seulement quand quelque
chose a changé ou qu'on le demande, et **aucune image ne part au repos** (la règle du §3.10, étendue aux
étages) ; `frame.output.background_rate_hz` ralentit une
fenêtre qui n'est pas au premier plan, si l'auteur le règle. **Aucun rythme de l'éditeur n'est en
dur** : ce sont les mêmes réglages qu'un jeu, avec d'autres valeurs dans le projet de l'éditeur.
« Jouer » lance un processus enfant (DEC-207) : sa boucle est celle d'un jeu, image par image ou au
pas ; l'éditeur ne simule rien. Tests `on_demand_output_draws_nothing_at_rest` et
`background_rate_applies_per_output`, avec ceux du dessin à la demande (`presentation-L2`,
A21.28 et A22.5) ; ce qui compte comme du neuf, et
`OutputActivity` : A22.2 et A22.3 ; le repos d'un étage et ce qui l'en sort, ce qu'un pas a
changé, l'heure d'une image datée : `005-scene-immobile-et-latence.md` A22.10.

**9. Une image, à l'heure que donne l'hôte (DEC-211, DEC-215, T-WEB-4 ; les deux chemins de l'export
web).** **Chemin 2**, notre moteur dans le navigateur : c'est la page qui cadence : `requestAnimationFrame` appelle le moteur une fois par image,
avec son heure ; le moteur ne possède pas de boucle et le fil principal n'attend jamais
(`ordonnanceur.md` §3.24, point 6). **C'est une façon de conduire la boucle, pas une source d'horloge de
plus** : aucun fil de périphérique ne pousse de battement, rien n'attend un battement, et l'horloge
reste `realtime`. Le conducteur gagne un mode « conduit par l'hôte »
(`FrameConductor::run_one_image(host_time, display_at)`) : il joue les pas dus jusqu'à `host_time`, lit
les entrées que l'hôte vient de remettre (avant la simulation, au nœud 1), lance l'image, et **rend la
main** ; l'instant pris pour l'ancre est l'heure de l'hôte au lieu d'une lecture de l'horloge monotone,
et `display_at`, s'il est connu, nourrit `PresentationClock`. Le mode se choisit à la création du
conducteur (`ConductorDrive::Owned` : la boucle et son attente, comme aujourd'hui ; `ConductorDrive::Host`).
Test `host_driven_image_never_waits` (`frame-L2` : un hôte d'essai qui appelle à 60 Hz une piste à
120 pas par seconde : deux pas par image, zéro attente, aucun pas perdu). **Coût pour un jeu natif** :
un choix fait une fois à la création ; le cycle natif ne change pas.

**Chemin 1**, l'export par Trillion3D : l'hôte est **la boucle de Trillion3D**, qui appelle la logique
de jeu compilée en WebAssembly ; c'est le même mode, avec un autre appelant. Ce que P1 prépare pour lui :
le même point d'entrée `run_one_image(host_time, display_at)` ; la boucle de la simulation sans fil à
elle (`NoThreads`, `ordonnanceur.md` §3.24 point 6) ; l'entrée lue avant la simulation ; aucun appel à
l'horloge du système dans les crates que le module de jeu emploie (étape `web-target`,
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18). **Ce qui reste à lire de Trillion3D est renvoyé à `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b)** : de
quelle heure sa boucle dispose (heure de la page, heure d'affichage visée ou non), à quelle cadence elle
appelle la logique de jeu (une fois par image ou au pas fixe de son propre moteur), et par quel canal
passent les entrées. La raison : ce sont des faits de Trillion3D, qui se lisent dans son code et
s'accordent à l'export (DEC-060), et le point d'entrée de P1 n'en dépend pas, puisqu'il prend une heure
et rend la main quel que soit l'appelant. Le test `host_driven_image_never_waits` vaut pour les deux
chemins : son hôte d'essai ne connaît ni la page ni Trillion3D.

**10. Ce qui coûte, module absent.** Rien des points 1 à 9 ne pose de nœud, d'horloge ni de réservation
sans le module qui s'en sert : l'étape d'interface sans `ui`, l'horloge des effets sans `effects`, le
crochet d'échange sans `code_reload`, la lecture de la visée sans entrées. Un jeu solo livré sans ces
modules a le même graphe qu'avant la troisième passe.

#### Précisions de conception

- (A12.65) **le crochet du lot de service est un champ de l'état du service de la piste principale** (`MainServiceLoad::hook`, avec ses comptes `swaps` et `swaps_overran`, montrés par `frame.status` à `frame-L6`), jamais une ressource du monde : l'entrée d'un lot n'exige que `Send`. `set_service_hook(&mut self, hook: Option<ServiceHook>)` ne rend rien, comme le §4 : il le pose tout de suite si cet état est à la maison, sinon le garde et le pose au retour du lot (un test d'`Option` au retour) ; il ne peut plus échouer parce que la piste principale est en vol, et il suit la piste principale (l'état du service), pas un monde : changer de piste principale ne le laisse pas dans l'ancien monde. Sans crochet : un test d'`Option` par lot de service. `ServiceHooks` sort de `STEP_RESOURCES`. Lot : `frame-L3` (retouche), exception `src/conductor/lot.rs` (le champ) et `src/conductor/cycle.rs` (le crochet gardé posé au retour)

- (A12.66) `frame.family.quota_weight`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` sont déclarés par `frame-L3`, leur lecteur, dans `src/settings/service.rs` (A11.38), avec les défauts, bornes, sources (« projet » pour `quota_weight`, « utilisateur, session » pour `frame.reload.*`), provenances (`to_measure:` `bench/pnj-…` pour `quota_weight`, `prep-recharge-code` et `prep-etat-recharge` pour `frame.reload.*`) et prises d'effet du §9 : `quota_weight` lu par le nœud 1 au changement de sa copie, `frame.reload.*` lus par le nœud du crochet au moment de l'échange ; aucun ne demande de recompiler ni de relancer. `CodeSwap::swap` rend `Result<SwapReport, FrameError>` (`SwapReport { snapshot_ns }`, la durée de la photo) : la boucle compare la pause entière à `max_pause_steps` et la photo à `snapshot_max_permille`, et dit la partie qui a dépassé. Le §14 de `frame-L6` perd `frame.reload.*` ; le sujet `frame.reload_overran` reste à `frame-L6`. Lot : `frame-L3` (retouche) la prise d'effet déclarée des deux réglages `frame.reload.*` est « à la frontière suivante » (la copie du monde principal change à la frontière, et l'échange suivant la lit : c'est le « prochain échange » du §9) ; leurs unités déclarées sont `ticks` (des pas) et un compte de millièmes du pas.

- (A13.85) **`CodeSwap::swap` rend `Result<Option<SwapReport>, FrameError>`** : `Ok(None)` quand il n'y a rien à échanger (aucun compte, aucun plafond lu, l'horloge non lue) ; `swaps` compte les échanges faits, `swaps_failed` (neuf, dans `MainServiceLoad`, montré par `frame.status` à `frame-L6`) les échanges ratés, `swaps_overran` ceux qui ont passé un plafond ; les plafonds ne se lisent qu'après un échange tenté. Avant, `swaps` comptait les lots de service. Test `swap_counted_only_when_code_swapped`. Lot : `frame-L3`, exception `src/conductor/lot.rs` (le compte neuf) « échange tenté » vaut pour un échange raté aussi (il est comparé à ses plafonds), et l'horloge n'est pas lue quand il n'y a rien à échanger. **Précision** : la pause comparée aux plafonds est celle de l'échange seul, de juste avant `swap` à son retour, jamais celle du lot de service qui le précède (les réglages appliqués, les publications). `CodeSwap` gagne `has_pending(&self) -> bool`, un regard sans coût (une lecture) : faux, ni `swap` ni l'horloge ne sont appelés ; vrai, l'horloge est lue juste avant `swap`. Un échange raté n'a pas de durée de photo (l'erreur n'en porte pas) : il n'est comparé qu'au plafond de la pause ; à revoir avec le rechargeur (P7). Test : `swap_pause_leaves_out_the_work_of_the_lot_before_it`. **Précision** : l'horloge se lit quand le regard (`has_pending`) dit vrai, juste avant l'échange ; si l'échange ne trouve alors plus rien (`Ok(None)`), cette seule lecture est payée et rien n'est compté ni comparé : « l'horloge n'est pas lue quand il n'y a rien à échanger » s'entend du regard. Le §4 porte la signature à deux fonctions.

- (A22.5) Pour la règle « aucune image sans nouveauté » (§3.10, `005-scene-immobile-et-latence.md` A22.1) : l'étage de sortie d'essai de P1 n'a pas de réglage `frame.output.redraw` en P1 (le réglage arrive avec `presentation-L2`). Les essais du conducteur posent `on_demand` dans leur projet, nommément ; quand le réglage arrive, `presentation-L2` joue toute la suite de P1 sous le nouveau défaut, et chaque essai qui compte des images par période sur une piste endormie pose `continuous` dans son projet, nommément, ou est corrigé : la liste est au compte rendu du lot. L'éditeur n'existe pas en P2 : aucun essai de ce lot ne le suppose ; P3b rejoue `on_demand_output_draws_nothing_at_rest` avec ses fenêtres.
