# reglages — 3. Architecture … 3.8 Écrire : validation, droits, réponses (partie 2/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

### 3.6 Faits, machines inconnues et limites (DEC-105)

**Le moteur ne suppose jamais la machine.** Tout ce qui dépend du matériel se tire de
**faits** lus sur la machine au démarrage et relus quand ils changent ; un nombre relevé
sur la machine de mesure n'est qu'un exemple de ce qu'une règle donne.

**Les faits** sont des valeurs lues, jamais écrites par un auteur. Chacun a un nom, un
type, un fournisseur, et dit s'il peut changer en marche. La liste suit la topologie de
`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.3, **par niveaux de cœurs, quel qu'en soit le nombre** (un, deux,
trois ou plus), jamais « performance » et « efficacité » comme deux cases fixes :

| Fait | Type | Fournisseur | Change en marche ? |
|------|------|-------------|:---:|
| `os`, `os.version`, `arch` | texte, version, texte | façade (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | non |
| `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` | chemin, ou absent : les dossiers de l'utilisateur que le système définit — configuration (macOS : `~/Library/Application Support` ; Windows : `%APPDATA%` ; Linux : `$XDG_CONFIG_HOME`, sinon `$HOME/.config`), données (`~/Library/Application Support` ; `%LOCALAPPDATA%` ; `$XDG_DATA_HOME`, sinon `$HOME/.local/share`), cache (`~/Library/Caches` ; `%LOCALAPPDATA%` ; `$XDG_CACHE_HOME`, sinon `$HOME/.cache`), exécution (`$TMPDIR` ; `%LOCALAPPDATA%` ; `$XDG_RUNTIME_DIR`). Lus une fois au démarrage, par la bibliothèque standard (variables d'environnement et dossier personnel), sans `unsafe`. **Absent** quand le système n'en donne aucun : une règle qui le lit rend alors un chemin vide, et chaque consommateur refuse d'écrire avec son propre code (`persist.no_data_dir` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; pour `setting.user_file`, le fichier utilisateur n'est ni lu ni écrit, et `setting.file.list` le montre sans chemin | façade (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | non |
| `cpu.model` | texte | `t3dd_topology` | non |
| `cpu.levels` | liste, du niveau le plus rapide au plus lent : pour chacun, `name`, `available` (unités que le processus a le droit d'utiliser : mode d'énergie, masque d'affinité, quota), `max`, `l1d_bytes`, `l2_bytes`, `cores_per_l2`, et, facultatifs, `threads_per_core` (fils matériels par cœur ; chaque niveau dit le sien), `available_cores` (cœurs qui portent les unités de `available`) et `frame_workers`. Un champ facultatif absent vaut 0, « non dit » : un fait écrit avant lui reste lisible. Sans `threads_per_core`, une unité compte pour un cœur ; sans `available_cores`, le compte est le plus petit nombre de cœurs qui portent les unités. Un niveau fermé au processus (`available` à 0) reste décrit et ne compte aucun cœur | `t3dd_topology` (`CpuTopology`) | oui (`available`) |
| `cpu.allowed_units`, `cpu.quota` | entier ; part, entre 0 et 1, du temps processeur des unités de `cpu.available_total` accordée au processus (conteneur, système), jamais un nombre de processeurs : un demi-processeur sur quatre unités vaut 0,125 ; à partir de 1, rien n'est borné | idem | oui |
| `cpu.occupied_units` | entier : unités que des threads du moteur attachés ou dédiés occupent pendant une frame (`DuringFrame`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.19) ; **0 en P1** (aucun thread ne le déclare), à partir de P2 selon les threads de la présentation | `t3dd_tasks` (accepté, demande d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` `13a337d`) | oui (un thread attaché qui arrive ou part) |
| `cpu.available_total` | entier : somme des `available` | idem | oui |
| `cpu.throttled` (troisième passe ; **fait dérivé**, ci-dessous) | booléen : vrai quand la boucle témoin de la sonde de vitesse est plus lente que sa **référence** d'un facteur au moins égal à `task.throttle.slowdown_factor`, pendant `task.throttle.confirmations` sondes de suite, ou, quand `task.throttle.confined_probes` vaut N > 0 (coupé par défaut, §3.20), quand les N dernières sondes sont toutes plus lentes que `task.throttle.release_factor` fois la référence ; il redevient faux après autant de sondes sous le seuil de retour distinct `task.throttle.release_factor` ; la référence est **la meilleure durée vue**, qui ne remonte jamais ; la sonde (`task.throttle.probe_iterations` tours) tourne sur **un worker de frame au repos, juste avant qu'il ne s'endorme**, jamais chez le conducteur, et **jamais quand une exécution est ouverte** (un pas, une image ou un lot de service lancé et pas fini) ; le fait devient **absent dès que la dernière sonde est plus vieille que `task.throttle.max_probe_age_ms`** ; **bloquée et dite** là où l'horloge est trop grossière (`clock.resolution_ns`) et dans le navigateur ; avec `task.throttle.probe = off`, le fait est absent et la sonde ne coûte rien ; événements `task.throttled` et `task.unthrottled` (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25, point 3) | la **façade** (`core-L7`), lue depuis `t3dd_tasks` (`ordonnanceur-L2`) : `t3dd_tasks` garde l'état de la sonde (hystérésis, confirmations, âge) dans une **valeur atomique** ; la façade la lit à son point de service et n'écrit le fait dérivé au registre **que lorsqu'il change** (§3.10) ; le registre ne recalcule que les défauts `derived(…)` qui le lisent | oui |
| `cpu.level_ratio` (passe de cohérence du 2026-11-19, demande d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3) | réel, ou **absent** : le rapport de vitesse entre le niveau de cœurs le plus rapide et le plus lent, **mesuré au démarrage** là où le système ne donne pas la capacité des niveaux (macOS, iOS, iPadOS), par la **méthode saturée avec la boucle de la sonde**, **la même que celle du banc** `prep-ordonnanceur` (partie Aprobe, `threshold.level_ratio_measure` de sa fiche ; préparation de la validation, DEC-223) : hors de toute frame, **un participant par cœur physique permis** quand la topologie distingue cœurs et fils matériels (`cpu.levels`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.3 : deux fils d'un même cœur se ralentiraient l'un l'autre et formeraient un groupe qui n'est pas un niveau), sinon un par processeur logique permis, et `task.topology.get` le dit (`level_ratio_hardware_threads_not_told`) ; partis ensemble, ils rejouent la boucle témoin entière jusqu'à une **échéance commune**, `task.throttle.level_calibration_ms` après que tous sont prêts (la place de leurs durées est réservée avant le départ : rien n'est alloué pendant que tous les cœurs tournent, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3). Puis, **dans cet ordre** : (1) **les boucles interrompues sont retirées d'abord** : la durée attendue d'une boucle est **la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées** ; une durée au-delà de `task.throttle.level_interrupt_factor` fois cette durée attendue est une interruption (le fil a perdu son cœur des millisecondes, quand la boucle dure quelques microsecondes), retirée et comptée ; prendre la plus grande de ces médianes laisse à un niveau lent toutes ses durées, si lent soit-il, même visité par un fil que le système déplace d'un cœur rapide vers un cœur lent, et un participant qui n'a rendu qu'une ou deux longues durées ne fixe pas la limite de tous ; sans ce retrait, une traîne de boucles interrompues (une machine chargée) capterait la coupure ; (2) les durées restantes se coupent en **autant de groupes que de niveaux lus** (`cpu.levels`), deux quand les niveaux ne sont pas lus, par la coupure qui laisse le moins de dispersion dans chacun, sur le logarithme (un partage optimal sur une dimension, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3) ; (3) le rapport est celui de la médiane du groupe le plus lent à celle du groupe le plus rapide. **Absent**, chaque raison dite et gardée : si **aucun participant n'a gardé `level_least_durations` durées** (pas de durée attendue, donc pas de rapport : raison `no_participant_at_least_durations`) ; si le groupe le plus lent et le plus rapide ne se séparent pas au-delà du bruit (la règle commune de DEC-103 sur leurs médianes et leurs écarts interquartiles, et le cas de l'horloge ; deux niveaux voisins presque égaux n'empêchent pas la mesure) ; si un participant n'a gardé aucune durée (les participants ne couvrent plus tous les cœurs permis, ou tous les processeurs logiques quand cœurs et fils ne se distinguent pas) ; si **la mesure a été coupée** (un lot posé pendant qu'elle tournait) ; ou si la sonde est éteinte ; **son absence se voit** : `setting.fact.list` le montre absent avec sa raison, et, tant que `task.throttle.level_ratio` n'est pas posé par l'auteur, la sonde de bridage est bloquée (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`), sans repli chiffré ; jamais lu là où la capacité est donnée ; mesuré au démarrage, hors de toute frame, après l'étalonnage de la rotation et jamais avec lui ; après une relecture de la topologie qui change un fait, **remesuré seulement quand rien n'est en vol**, et **coupé dès qu'un lot est posé** (le fait n'est alors pas changé, la mesure se retente à l'intervalle de relecture suivant) : en jeu, la remesure n'aboutit donc pas, elle aboutit **en pratique au chargement suivant** (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3, §9) ; d'ici là, l'ancien fait reste | `t3dd_tasks` le mesure et en tient la valeur ; la **façade** (`core-L7`) l'écrit au registre, comme `cpu.throttled` ; ce n'est **pas** un fait dérivé : il n'est pas recalculé quand un réglage change ; `level_calibration_ms`, `level_interrupt_factor` et `level_least_durations` disent comment la mesure se fait, et un changement de l'un d'eux vaut à la **prochaine mesure** | oui (remesuré quand rien n'est en vol, après une relecture de la topologie qui change un fait) |
| `clock.resolution_ns` (troisième passe) | entier : la résolution de l'horloge monotone (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), lue au démarrage ; la sonde de bridage est bloquée là où elle est trop grossière pour mesurer sa boucle témoin (le navigateur, où l'horloge est volontairement arrondie) | façade (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | non |
| `cpu.cache_line_bytes`, `memory.page_bytes` | entiers | `t3dd_alloc` (une seule lecture, `001-core-sommaire-et-validation.md` §6.3) | non |
| `memory.total_bytes` | entier : mémoire physique de la machine | `t3dd_alloc` (`read_machine_memory_facts`, `001-core-sommaire-et-validation.md` §3.7) | non |
| `memory.allowed_bytes` | entier : mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et d'une limite posée au processus (limite de mémoire du groupe de contrôle sous Linux, limite d'un objet de tâche sous Windows, non lue en P1 faute d'interface sûre : la mémoire physique, et `memory.status` le dit ; sous macOS, aucune limite par processus n'est exposée : la mémoire physique) ; **c'est ce fait, jamais `memory.total_bytes`, que lit une règle « par Gio »** | `t3dd_alloc` (accordé, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `ee9006c` §6.3), relu à l'intervalle de la pression | oui (une limite de conteneur peut changer) |
| `memory.pressure` | choix (`normal`, `warning`, `critical`) : la pression mémoire que le système annonce | `t3dd_alloc` (la lecture de `001-core-sommaire-et-validation.md` §6.4 : `pressure()`, événement `memory.pressure.changed`), relu à son intervalle `memory.pressure.poll_interval_ms` | oui |
| `power.low_power_mode`, `power.thermal_state` | booléen, choix (`cool`, `warm`, `hot`, `overheat`) : l'échelle thermique à nous (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.23), sur laquelle chaque plateforme range ses propres niveaux | `t3dd_topology` | oui |
| `host.kind`, `host.profile` | choix | façade | non |
| `host.caller_may_wait` (troisième passe, DEC-215) | booléen : le fil qui appelle le moteur peut-il attendre ? Faux sur le fil principal d'un navigateur (les deux chemins de l'export web) ; vrai partout ailleurs (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.8) | façade | non |
| `memory.returns_to_system` (troisième passe, DEC-215) | booléen : la mémoire rendue revient-elle au système ? Faux pour la mémoire de WebAssembly, qui ne rétrécit jamais ; `World::trim` le lit (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.8) | `t3dd_alloc` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | non |
| `device.class` (troisième passe, DEC-215) | choix : `desktop`, `laptop`, `console`, `handheld`, `tablet`, `phone`, `browser` ; il fixe le plafond du budget mémoire (`memory.budget_bytes`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; la ligne par plateforme est au §3.19 | façade, ou donné par l'hôte (un kit de console, la page d'un navigateur) | non |
| `memory.copy_saturation_threads` (troisième passe) | entier, ou **absent** avant sa mesure : le nombre de fils au-delà duquel une copie en mémoire n'accélère plus (la bande passante sature) ; la règle du défaut de `frame.publish.threads` le lit avec `task.frame_workers` et `cpu.levels`, et prend tant qu'il manque les unités disponibles du niveau le plus rapide, bornées par les workers de frame | mesuré par une **tâche de fond** de la boucle au **premier démarrage** sur une machine, publié par la façade ; c'est une mesure, pas un réglage : rangé **par machine** dans le dossier de cache de l'utilisateur (`os.user_cache_dir`), **jamais** dans le cache du projet ni dans un fichier versionné ; sans ce dossier, la valeur ne vit que le temps du processus et se remesure au lancement suivant ; un changement de topologie (`task.topology.changed`) rend le fait absent et relance la mesure | oui (il apparaît quand la mesure finit, disparaît quand la topologie change) |
| `gpu.*`, `display.*` (P2), `machine.index` (mesure de la machine, P3) | — | leurs designs | oui |

La façade réunit les faits du socle avant le gel ; un fournisseur qui relit un fait qui a
changé (relecture de la topologie en tâche de service, toutes les 2 s par défaut,
`task.topology.changed`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.3 et §3.15 ; la mémoire permise et la
pression mémoire relues par `t3dd_alloc` à l'intervalle de `001-core-sommaire-et-validation.md` §6.4 ; en P2
un écran débranché ; en P3 une mesure qui arrive) le pousse au registre comme un
changement (§3.10) ; accordé avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (la relecture est une tâche
de service, jamais faite par le conducteur, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8).

**Un fait dérivé** (troisième passe, forme choisie pour `cpu.throttled`). Un fait reste une valeur
**lue, jamais écrite par un auteur** : aucun fichier, aucune commande `setting.*` ne le pose. Mais un
fournisseur peut **classer** sa mesure par des seuils qui sont des réglages à lui : c'est un **fait
dérivé**, déclaré comme tel, avec la liste des réglages qu'il lit (`cpu.throttled`, tenu par
`t3dd_tasks` et écrit au registre par la façade, lit les réglages `task.throttle.*`), comme `memory.pressure` est un classement que le système fait de sa propre
mesure. Deux règles le tiennent : (1) le fournisseur seul l'écrit, d'après sa mesure et ces
réglages, et `setting.fact.list` dit lesquels ; (2) au gel, le registre **refuse un cycle** : un
réglage dont la règle dérivée lit un fait dérivé ne peut pas être l'un des réglages que ce fait lit
(`setting.fact_cycle`, avec le chemin). Publier le rapport de vitesse brut comme fait et faire de
`cpu.throttled` une règle a été écarté : le passage au vrai demande `k` sondes de suite et un seuil de
retour distinct, donc un état gardé entre deux relectures, qu'une règle dérivée, fonction pure des
faits, ne porte pas. Test `derived_fact_cycle_refused` (L1).

**Une machine forcée : un seul mécanisme.** Pour jouer sur la machine de mesure ce que
les règles donneraient sur une autre (un cœur, trois niveaux, 256 participants), il y a
**un** moyen : des **faits donnés**. Au lancement, `setting.facts_override` (un fichier de
description de faits, au format des machines synthétiques ; `writer = author`, sources
projet et session, `reload(host)`) ou `--fact` ; en marche, `setting.fact.simulate`. La
façade construit alors la topologie de l'ordonnanceur à partir des faits donnés
(`CpuTopology::from_description`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.21) au lieu de la lire. Le réglage
`task.topology.override` que proposait `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` devient ce réglage-là : il ne
faut pas deux façons de mentir au moteur sur la machine, dont l'une échapperait aux
réglages dérivés (tranché par l'accord final, point 7). `setting.fact.list` et
`task.topology.get` disent si les faits sont lus ou donnés.

**Les défauts dérivés suivent les faits.** Un défaut `derived(f, reads = [...])` est
calculé au gel, puis **recalculé chaque fois qu'un des faits qu'il lit change** : seuls les
réglages qui lisent ce fait sont recalculés, et les consommateurs sont prévenus comme pour
une écriture. C'est ainsi que le nombre de workers suit un mode basse consommation sans
redémarrer : le fait `cpu.levels[i].available` baisse, `task.frame_workers = auto` donne
moins, la façade le passe à `Scheduler::apply` (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.15), qui retire des
workers sans immobiliser les autres. Une fonction dérivée est pure, totale (elle rend une
valeur pour tout jeu de faits, y compris un niveau vide ou un fait absent) et ne lit que les
faits qu'elle déclare (vérifié dans les builds de test). Si elle rend une valeur hors des
bornes, la valeur est ramenée dans les bornes, l'erreur `setting.derived_out_of_bounds` part
au journal, et le test des machines synthétiques échoue.

**Un fichier de plateforme** porte ses conditions sur les faits, des valeurs, des choix de
profil et des **limites**. Les conditions portent **de préférence sur des capacités**
(cœurs disponibles, mémoire, niveaux, indice mesuré, en P2 la carte graphique et ses
fonctions), qui reconnaissent une machine sortie après le jeu, plutôt que sur des noms :

```toml
format = "t3dd.settings.v1"

[match]                                     # every condition must hold
os = "macos"
"memory.allowed_bytes" = { max = 17179869184 }
"cpu.available_total" = { max = 8 }

[values]
"shadow.cascades" = 3

[select]
"example_level" = "light"                   # names of the real selectors belong to 369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md

[limits]
"shadow.atlas_size" = { max = 4096 }        # bounds every source on this device
```

**Une machine qu'aucun fichier ne reconnaît** (une puce sortie après le jeu, un système
inconnu) ne reçoit pas un profil vide
(CL-32) : elle reçoit le **projet** et les **défauts**, dont les défauts dérivés calculés
sur **ses** faits. Pour qu'un jeu choisisse seul un niveau de rendu sur une machine jamais
vue, un **sélecteur peut avoir un défaut dérivé** : `example_level` de `default =
derived(level_from_capabilities, reads = ["cpu.levels", "memory.allowed_bytes", "gpu.*",
"machine.index"])` ; la règle est à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3), le mécanisme est ici.
`setting.profile.check` dit d'un projet :

- quels fichiers de plateforme ne portent des conditions que sur des noms (`cpu.model`,
  `os.version` exacte) : avertissement « un appareil sorti après le jeu ne sera pas
  reconnu ; préférez une condition sur ses capacités » ;
- quels sélecteurs ont un défaut fixe sans fichier de plateforme qui le complète pour
  toutes les machines synthétiques : avertissement ;
- pour chaque machine synthétique ci-dessous, quels fichiers de plateforme s'appliquent et
  quels réglages en sortent (`setting.machine.check`, la même table pour un projet).

**Les machines synthétiques (la preuve).** Le test `resolves_on_synthetic_machines` résout
**tous** les réglages de toutes les crates du moteur, pour les trois compositions de modules
du test de parité, sur chacun de ces jeux de faits, et aux deux profils d'hôte :

| Machine synthétique | Faits posés |
|---------------------|-------------|
| un cœur | un niveau, 1 cœur disponible, 1 Gio |
| deux cœurs | un niveau, 2 cœurs, 2 Gio |
| quatre cœurs, un niveau | un niveau, 4 cœurs, 4 Gio |
| la machine de mesure | deux niveaux (8 et 4), 96 Go (`docs/regles/08-machine-de-reference.md`) : un exemple, pas une cible |
| trois niveaux | 2 + 4 + 4 cœurs, caches différents par niveau |
| 64 cœurs | un niveau, 64 cœurs, 256 Gio |
| 192 cœurs, deux niveaux | 128 + 64 cœurs, 1 Tio |
| peu de mémoire | quatre cœurs, 512 Mio |
| conteneur étroit | hôte de 64 cœurs et 256 Gio ; le processus n'a droit qu'à 2 unités (`cpu.allowed_units`), un quota de 0,5, et 512 Mio (`memory.allowed_bytes`) : toute règle « par cœur » ou « par Gio » doit donner la petite machine, pas l'hôte |
| pression critique | la référence, `memory.pressure = critical` ; puis retour à `normal` en marche |
| basse consommation | deux niveaux dont le plus rapide n'a que 2 cœurs disponibles sur 8 |
| surchauffe | la référence, `power.thermal_state = overheat` |
| puce inconnue | `cpu.model` jamais vu, capacités ordinaires |
| système inconnu | `os` jamais vu, aucun fait facultatif (ni GPU, ni écran, ni indice) |
| niveau vide | un niveau dont `available` vaut 0 |

Pour chacun : toute résolution réussit ; chaque valeur tient dans ses bornes et dans les
limites qui s'appliquent ; aucun défaut dérivé ne sort de ses bornes ; aucun contrôle de
combinaison n'échoue sur les seuls défauts ; le passage d'une machine à une autre en marche
(fait qui change) donne le même résultat qu'un démarrage direct sur la seconde. La table
est une donnée du test, que chaque design complète quand il ajoute un fait (P2 : GPU sans
mémoire dédiée, écran à 360 Hz…).

- **Ordre** : le projet écrit la liste ordonnée de ses plateformes (`[platforms] order =
  […]`) ; un fichier de plateforme absent de la liste est une erreur. Tous les fichiers
  dont les conditions tiennent s'appliquent, dans cet ordre : sur un même réglage, le
  dernier de la liste l'emporte, et la provenance montre les deux. Jamais l'ordre de
  découverte sur le disque. Créer, retirer, ordonner un fichier de plateforme et écrire ses
  conditions passent par `setting.platform.create`, `remove`, `order.set`, `match.set` et
  `match.clear` (§9).
- **Limites** : une limite resserre les bornes déclarées d'un réglage sur cet appareil.
  Elle vient d'une ligne `[limits]` d'un fichier de plateforme qui s'applique, ou **d'un
  fait** que la déclaration nomme (`fact_limit`, §3.3 : la mémoire permise), lu sur cette
  machine ; plusieurs limites se fondent côté par côté, la plus étroite gagne, et chaque
  côté garde son origine. Elle s'applique à **toutes** les sources. Une écriture directe
  au-delà est refusée (`setting.beyond_device_limit`, avec la valeur, et le fichier et la
  ligne de la limite ou le fait et sa valeur ici) ; une valeur lue au-delà (un fichier,
  une scène, un import de session) est gardée dans sa source et ramenée à la limite, avec
  l'avertissement `setting.clamped` ; la valeur d'un profil au-delà suit
  `setting.profile_limit_policy` (§9). Quand une limite se resserre en marche (un fait qui
  baisse, une plateforme qui commence à s'appliquer), la valeur rangée reste, la valeur
  effective est ramenée, et la série le dit par une note `setting.clamped` ; quand elle se
  relâche, la valeur rangée revient d'elle-même. Un fait absent ne borne rien. Ce qui
  protège la machine ne masque donc plus le choix du joueur : il le borne, et le dit
  (la décision 20 (`198-reglages-decision-020-validation.md`) point 13).
- **Faits qui changent** (cœurs disponibles, mode d'énergie, état thermique, mémoire permise,
  pression mémoire ; en P2 un écran
  débranché ; en P3 une mesure qui arrive) : les conditions des fichiers de plateforme et
  les défauts dérivés qui lisent ces faits sont réévalués ; seuls les réglages touchés sont
  recalculés, et les consommateurs sont prévenus comme pour une écriture
  (`setting.fact.changed`, puis `setting.changed` par réglage). Le manque de
  Trillion3D (un monde ouvert ne relit pas une nouvelle mesure) n'existe pas ici.
  **Une baisse s'applique tout de suite, une hausse attend.** Un fait qui retire des moyens
  (cœurs disponibles en baisse, état thermique qui s'aggrave, mémoire permise en baisse,
  pression qui monte) est appliqué dès sa relecture : la machine ne doit pas porter plus de
  workers ou de mémoire qu'elle n'en a. Un fait qui en rend (cœurs qui reviennent, état
  thermique qui s'améliore, pression qui retombe) doit rester stable `setting.fact_settle_ms`
  avant d'être appliqué : un état qui va et vient ne fait pas osciller les réglages, et
  l'oscillation ne coûte que des moyens rendus un peu plus tard.
- **Aperçu d'un autre appareil** : `setting.get {facts: {...}}` résout sans rien appliquer
  (lecture seule) ; `setting.fact.simulate` remplace des faits pour la session, en mode
  développement, et `setting.fact.clear` les rend. Aucune source de plus.
- **Une cause déjà dite** (un quota de processeur inconnu) ne se redit que si elle change, même
  quand le lancement donne `cpu.levels` : les niveaux donnés gardent la cause lue au départ.
- **Une relecture de la machine** dit aussi le quota lu (`cpu.quota`) : les réglages qui en
  dérivent suivent un conteneur dont le quota change. Un fait donné par la personne gagne sur
  toute relecture, même sur une relecture qui ne connaît plus ce fait.

### 3.7 Résolution et provenance

La **valeur effective** d'un réglage est la première trouvée en parcourant les douze
positions (§3.4) de la plus forte à la plus faible, puis bornée par les limites de
l'appareil (§3.6). Un réglage en attente de rechargement a en plus une **valeur qui tourne**
(§3.10).

La **provenance** se calcule à la demande, jamais à l'écriture (rien n'est fait pour la
préparer) :

| Champ rendu par `setting.source.list` | Sens |
|--------------------------------------|------|
| `effective` | la valeur effective, sa position (source, directe ou profil, et lequel par quel sélecteur), son fichier et sa ligne, ou l'invocation de commande qui l'a posée |
| `running`, `pending` | la valeur qui tourne et la cible du rechargement attendu, si elles diffèrent (§3.10) |
| `candidates` | chaque position qui a une valeur, de la plus forte à la plus faible, avec son origine et `masked: true` pour celles qui ne gagnent pas |
| `would_return` | la valeur qui reviendrait si l'on retirait la valeur gagnante (EX-21) |
| `limits` | les limites qui s'appliquent, côté par côté, chacune avec son origine (son fichier et sa ligne, ou le fait et sa valeur sur cette machine), et si la valeur effective a été ramenée |
| `module_state` | absent, éteint, allumé |
| `derived` | pour un défaut dérivé : la règle, les faits lus et leurs valeurs |
| `track` | pour un réglage `scope = track` : la piste demandée (`nom@piste`) ; sans piste, la réponse donne une ligne par piste vivante |

**Déterminisme.** Mêmes déclarations, mêmes fichiers, mêmes faits, même suite de commandes
→ même résultat, quel que soit l'ordre de découverte des fichiers, de démarrage des
modules ou de fin des tâches de fond. Le test `same_inputs_same_result` mélange ces
ordres. **Retirer** une valeur ne restaure rien : comme chaque source garde ses entrées à
part, la valeur suivante reparaît d'elle-même, et rien de ce qu'une source plus forte a
posé entre-temps n'est touché (Q-15).

### 3.8 Écrire : validation, droits, réponses

Tous les chemins d'écriture passent par **une seule fonction** : une commande, une ligne
d'un fichier, la ligne de commande, la valeur d'un profil. Dans l'ordre :

1. **Nom** : connu ? sinon `setting.unknown` (avec au plus `setting.suggestions` noms
   proches, à `setting.suggestion_max_distance` modifications au plus, jamais une variable
   fantôme, `AUT-R20`) ou `command.module_absent` (domaine d'un module que le projet ne
   prend pas, même annuaire que `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.2.1).
2. **Source** : le réglage admet-il cette source (`sources`) ? sinon
   `setting.source_not_allowed`, avec les sources admises.
3. **Droits** : dans un jeu livré, seules les sources utilisateur et session existent en
   écriture, et seulement pour les réglages `writer = player` ; sinon
   `setting.not_writable_by_player`. Dans un hôte de développement, tout est inscriptible
   dans les sources admises (**accord en place du 2026-12-01**, écrit par l'architecte, validé par DEC-233 après sa conformité : sauf, par une commande, un réglage marqué `admin` pour qui n'a pas cette portée, dont l'écriture attend une personne ; la décision 24 (`202-reglages-decision-024-validation.md`) point 3). Une adresse `nom@piste` n'est admise que pour un réglage
   `scope = track` et une piste vivante (`setting.not_per_track`, `setting.unknown_track`) ; de
   même, une adresse `nom@output:<étage>` pour un réglage `scope = output` et un étage vivant
   (`setting.not_per_output`, `setting.unknown_output`, seconde passe), et une adresse
   `nom@user:<profil>` pour un réglage `scope = user` et un profil vivant (`setting.not_per_user`,
   `setting.unknown_user`, troisième passe).
4. **Type** : la valeur est lue dans le type déclaré, **sans conversion** : `"abc"`, `2.7`
   pour un entier, `"On"` pour un booléen sont refusés (`setting.wrong_type`) ; jamais
   remplacés par zéro (`AUT-R21`, CL-29 ; essai en §3.11).
5. **Bornes** : hors des bornes déclarées → `setting.out_of_range`, avec la plage ;
   au-delà d'une limite d'appareil, d'un fichier de plateforme ou d'un fait →
   `setting.beyond_device_limit` (§3.6), avec la valeur, la limite et son origine. Un
   choix hors de ses variantes → `setting.not_in_choices`, avec la liste.
6. **Réglage de build** : `setting.build_time`, avec la commande qui change la
   configuration du build (§3.13).
7. **Combinaison** : la fonction `check` de l'ensemble, appliquée à la structure résolue
   telle qu'elle serait après l'écriture ; échec → `setting.invalid_combination`, qui
   nomme les autres réglages en cause et leurs sources (REG-6).
8. **Pose** dans la source, puis résolution du seul réglage écrit (§3.7). Selon le
   résultat, l'enveloppe de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.5.2 rend :

| Cas | `status` | `result` | `warnings` |
|-----|----------|----------|------------|
| la valeur effective change | `done` | l'état effectif relu : valeur effective et qui tourne, source gagnante | `setting.pending_reload` (avec la cible) si le moment est un rechargement ; `setting.module_off` si le module est éteint ; `setting.lost_at_close` si c'est une valeur de session d'un réglage qui ne prend effet qu'au redémarrage de l'hôte (elle disparaîtra avant d'agir : la réponse dit d'utiliser `setting.save` ou la ligne de commande) |
| la valeur effective était déjà celle-là | `unchanged` | l'état effectif relu | — ; personne n'est prévenu, aucun événement, aucun pas d'annulation |
| la valeur est posée mais **masquée** par une source plus forte | `done` (la source a bien reçu la valeur) | l'état effectif relu, inchangé | **`setting.masked`**, qui nomme la source et la position qui l'emportent, et sa valeur (REG-14) |
| refus (étapes 1 à 7) | `failed` | — | — ; le code d'erreur dit ce qui a bloqué, avec la plage, la limite ou les réglages en cause |

**Renvoi de la décision 45 (`223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`)** (deux lignes de plus à cette table) : la valeur posée est
**emportée par un autre réglage** de son ensemble (un plancher, un plafond) : `done` ou
`unchanged`, l'état relu avec `outweighed_by`, avertissement `setting.masked` ; la valeur posée
**emporte celle d'un autre réglage** : `done`, l'état relu avec `outweighs`, avertissement
`setting.outweighs`.

Une source plus forte ne provoque jamais de refus : l'écriture plus faible est posée dans
sa source, masquée, et la réponse le dit (ligne « masquée »). Elle reprendra effet d'elle-même
quand la source plus forte sera retirée. Rien n'est jeté en silence (INV-2,
CL-28) : un refus par priorité écrit au seul journal ne se voit pas.

L'**essai à blanc** (`dry_run`, exigé par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.6) rend le plan : valeur
effective avant et après, consommateurs prévenus (ensembles et champs), ce qu'ils
refont (`rebuilds`), rechargement attendu.

