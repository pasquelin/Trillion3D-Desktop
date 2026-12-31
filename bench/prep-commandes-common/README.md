# Partie commune des bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

Ni un banc, ni une mesure : ce que les cinq bancs préparatoires demandés par
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`) partagent (le
cinquième, `bench/prep-commandes-recherche/`, n'y prend que le build de son programme mesuré, ses
lancements et ses statistiques), en
plus de la partie « machine » de `bench/shared/` (verrou, refus, attente du calme,
conditions, masquage des chemins, un seul JSON), dont ils se servent sans la recopier.
Trois projets Cargo, chacun hors du workspace du moteur, chacun avec son `Cargo.lock` :

| Projet | Côté | Ce qu'il contient |
|--------|------|-------------------|
| `bench/prep-commandes-common/` (`prep-commandes-common`) | commande du banc | build `release` d'un programme mesuré au niveau de CPU de la machine, lu une fois avec les réglages, avant tout build (`Level` : le `CpuLevel` de `bench_runner::machine_cpu`, c'est-à-dire `native` : l'hôte, le nom du niveau, l'architecture, les extensions de `native` qui font foi, et l'écart entre `native` et son nom, construit par `CpuLevel::rustflags_config`, le niveau puis `-C target-feature=<écart>` quand il y en a un ; ou, si `T3DD_PREP_COMMANDES_CPU` est posé, le même hôte et la même architecture au niveau donné, refusé si le compilateur ne le connaît pas (ni listé par `rustc --print target-cpus`, ni lu sans qu'il le nomme : il prend sans les lister `apple-m1` à `apple-m3`, que l'ancien contrôle refusait), s'il vaut `native`, ou s'il active une extension que `native` n'a pas (le message nomme celles qui manquent à la machine), par `CpuLevel::named`, le seul refus des bancs, ses extensions lues par `rustc --print cfg -C target-cpu=<niveau>` (`bench_runner::at_level`, la même lecture que celle du niveau de la machine par son nom ; depuis le lot de nettoyage du 2026-11-19, une sortie de `rustc --print cfg` sans ligne `target_arch` y est refusée, ce qu'aucun `rustc` ne donne pour un niveau qu'il connaît), sans écart ; DEC-105, DEC-148 : rien de la machine n'est écrit dans le banc ; `apple-m2` sur la machine de mesure ; écrit dans `bench_settings`), profil `release` du moteur redit par `--config`, contrôle du build par ce que le programme dit de lui (`describe`), dont la partie commune est `CpuLevel::check_described` de `bench/shared/` : l'architecture du niveau, chacune des extensions qu'il décrit (celles de la description commune, `build_description` de `bench/shared/`, sur laquelle la sonde bâtit la sienne : `neon`, `bf16`, `i8mm`, `sse2`, `sse4.2`, `avx2`, `fma`, `avx512f`) active exactement quand elle est parmi les extensions du niveau (celles de `native` pour le niveau lu sur la machine, celles du niveau donné sinon), et au moins une active (une liste qui ne vérifierait rien est refusée : sur une autre architecture, un niveau jamais appliqué serait publié), puis, propres à ces bancs, pas d'assertions de débogage et le compte des allocations tel que demandé ; refus des variables qui changeraient un build (les listes de `bench-runner`, les seules, que `xtask` prend aussi ; les variables relevées écrites triées par nom) ; dossier des fichiers temporaires (`T3DD_PREP_COMMANDES_TMPDIR`, hors du dépôt, retiré à la fin ; posé vide, il compte comme absent, comme `TMPDIR` ; le chemin d'une socket y est compté en entier, dossier du lancement `t3dd-<banc>-<processus>` compris, avant les builds) ; listes de réglages, vides seulement là où le banc le permet (sa table le dit) ; lancement d'un programme mesuré, fusion de ses lancements par série (l'info du premier lancement gardée ; `info_by_run`, l'info de chaque lancement, quand l'un l'écrit autrement), statistiques (médiane, quartiles, 99e et 99,9e centiles, maximum) et règle de bruit de DEC-103 (son texte, `noise_rule()`, commence par le texte commun de `bench/shared/`, `noise_rule_text_with_the_clock`) ; durée d'un pas à la cadence par défaut (`T3DD_PREP_COMMANDES_SIM_RATE_HZ`, 120, DEC-116) |
| `probe/` (`prep-commandes-probe`) | programme mesuré | ligne de commande, séries d'échantillons, threads de charge de la variante « cœurs saturés », classes de threads d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` posées par `gdt-cpus` 0.2606.1 (interface sûre), ressources du processus (`getrusage` par `nix` 0.32.0 : temps CPU, changements de contexte), nombre de threads (`ps -M`), résolution de l'horloge (`clock_step_ns` de `bench/shared/`), compte des allocations par `stats_alloc` 0.1.10 (MIT) dans un build à part (`count-allocations`), processus enfants tués à la fin |
| `echo/` (`prep-commandes-echo`) | côté hôte | le serveur d'écho dans les trois formes du point d'entrée (§3.1.1 du design) et le client bloquant de l'outil `t3dd` ; voir plus bas |

## Le serveur d'écho, une seule fonction pour les trois formes

Un message est sa longueur (4 octets, petit-boutiste) puis ses octets ; le serveur le
renvoie tel quel. Rien du moteur : ni JSON, ni commande, ni jeton.

- **A** (`form-a`) : bibliothèque standard seule, sockets bloquantes. Le thread appelant
  accepte ; un thread lecteur par connexion lit un message entier et le passe à l'unique
  thread écrivain par une file bornée (`std::sync::mpsc::sync_channel`, faite une fois : un
  message envoyé n'alloue rien), puis le réveille par `Thread::unpark` ; l'écrivain, endormi
  dans `park` quand il n'a rien à écrire, renvoie le message et rend son tampon au lecteur.
  Une connexion a deux tampons dès son ouverture : le lecteur remplit l'un pendant que
  l'écrivain envoie l'autre, il n'en crée jamais un neuf.
- **B** (`form-b`) : `mio` 1.2.5 seul (`os-poll`, `net`, `os-ext`), un thread, toutes les
  connexions dans un `Poll` ; chaque connexion lit tout ce que la socket contient dans son
  tampon et renvoie un message entier avant de lire le suivant. Une connexion n'attend que la
  lecture ; elle n'attend l'écriture que lorsqu'un envoi bloquerait (`WouldBlock`), et cesse
  une fois le message parti : aucun réveil pour une socket prête à écrire quand rien n'est à
  envoyer.
- **C** (`form-c`) : `tokio` 1.54.1 `current_thread` (`rt`, `net`, `io-util`, `time`,
  `sync`), une tâche par connexion ; le runtime n'active que les sockets (`enable_io`) : la
  minuterie, inutilisée, n'est pas démarrée (l'option `time` reste, pour le poids de
  compilation que fixe la demande). `tokio` inscrit chaque socket en lecture et en écriture à
  la fois : c'est sa forme ordinaire, gardée telle quelle.

Dans les trois formes, le tampon d'une connexion grandit jusqu'à son plus gros message, une
fois, et ne rétrécit jamais ; la longueur du message en cours est tenue à part : aucun octet
n'est remis à zéro à chaque aller-retour.

Sur une socket de domaine Unix, chaque forme vérifie l'identité du pair comme le design :
`nix` (`getpeereid`) en A et B, `tokio` (`peer_cred`, comparé au propriétaire du fichier de
la socket) en C. TCP : `TCP_NODELAY` des deux côtés. Au-delà de `--max-connections`
(défaut 4, `link.max_connections`), une connexion est fermée.

Avec l'option `report`, un message de longueur 0 reçoit les ressources du processus serveur
(temps CPU, changements de contexte) et, en forme B seulement, le nombre de retours de
`Poll::poll` (les réveils de son attente, à la place `REPORT_POLL_WAKES` des valeurs, celui
qui lit le message compris ; `u64::MAX` en A et C, qui ne les comptent pas) :
`prep-commandes-socket` s'en sert pour les changements de contexte et les réveils par
aller-retour. La réponse est écrite depuis un tableau de taille fixe, sans allocation, à la
place du message dans le tampon de la connexion, qui n'en rétrécit pas. Les feuilles H-A, H-B, H-C de
`prep-commandes-compilation` prennent une seule forme, sans `report` ni options par défaut,
par `prep_commandes_echo::host_main()`.

Le client (`Client`) : bibliothèque standard, sockets bloquantes, comme l'outil `t3dd` vers
l'hôte. Un aller-retour n'alloue rien : message et réponse vivent dans des tampons faits une
fois. La comparaison octet par octet de la réponse se fait après la lecture de l'horloge.

## Ce qui n'est pas un réglage

- Le coût de la lecture de l'horloge (`CLOCK_READ_TRIES`, 10 000 paires, médiane), dans
  `describe` : il décrit l'horloge. Les lectures par lesquelles un programme mesuré décrit sa
  résolution sont, elles, un réglage : le réglage commun `T3DD_BENCH_CLOCK_STEP_CHANGES`
  (`dev.bench.clock_step_changes`, 1 000 par défaut, de 1 à 1 000 000,
  `bench/shared/README.md`), que la sonde lit de sa variable, et dont la fonction commune
  `clock_step_ns` de `bench/shared/` fait la moyenne des pas d'un seul cran. Aucun chiffre n'en
  dépend ; seule la règle du bruit des séries de contrôle de
  `prep-commandes-reveil` lit le pas, pour ne pas départager deux médianes à un pas l'une de
  l'autre (à moins de 1,5 pas, la règle de `bench/shared/`). `describe.clock_resolution_ns`
  change de sens avec ce lot : c'était le plus petit changement vu, un nombre entier de
  nanosecondes (41 sur la machine de mesure du moment) ; c'est maintenant la moyenne des
  changements d'un seul pas, un réel (41,67). Un résultat publié avant ce lot porte l'ancien
  sens ; sur une horloge plus fine que sa lecture, l'un et l'autre sont l'intervalle entre deux
  lectures distinctes.
- La forme A : deux tampons par connexion, et une file de quatre places par connexion servie
  (son ouverture, un message dans chacun de ses tampons, sa fermeture) : c'est ce que le
  protocole peut y mettre à la fois, pas un choix de réglage.
- La forme B : place pour deux événements par connexion (lecture et écriture, deux
  événements sous kqueue) et un pour l'écoute, à chaque attente.

## Le texte de la règle du bruit

Les quatre premiers bancs (socket, réveil, liste MCP, compilation) écrivent dans leur résultat
(`noise_rule`) le texte de `noise_rule()` d'ici :
le texte commun de `bench/shared/` (`noise_rule_text_with_the_clock` : « DEC-103, the noise
rule of bench_runner between two medians (noise_gap), the step of the clock given: a gap is
read only past 2 times the larger interquartile range of the two; otherwise: in the noise; both
ranges zero and the gap under 1.5 steps of the clock: below the clock's resolution »), suivi de
« ; the step is describe.clock_resolution_ns, read, among the verdicts, only by those of the
control series of prep-commandes-reveil (the dec_130 of each rate, by class_beyond_noise), and
by its share_of_blocks_under_one_clock_step; the verdicts of noise_verdict and noise_gap_of read
no step of the clock: no clock's case ». Avant le lot de
nettoyage du 2026-11-19, c'était une constante (`NOISE_RULE`) au texte écrit à la main : « a gap between two
medians is read only past twice the larger interquartile range of the two; otherwise: in the
noise; where a verdict reads the step of the clock (describe.clock_resolution_ns), never when
both ranges are zero and the medians under 1.5 steps apart: below the clock's resolution ». Les
mêmes règles : aucun verdict ne change ; les résultats versés gardent l'ancien texte.

## Les fichiers temporaires d'un lancement

`Scratch::create` fait `t3dd-<banc>-<numéro du processus>` dans le dossier temporaire et y met une
marque, `.t3dd-<banc>-run`. Il retire d'abord les dossiers de ce nom qui portent la marque : un
lancement interrompu (Ctrl-C, arrêt forcé) les a laissés. Le banc tient alors le verrou de la
machine : aucun autre lancement ne s'en sert. Un dossier sans la marque reste.

## Ce que le contrôle du niveau de CPU ne voit pas

Le banc compare les extensions que le compilateur donne à un nom de niveau. `rustc 1.100.0 --print
cfg` donne les mêmes à `apple-m2`, `apple-m3` et `apple-m4` : un niveau `apple-m4` demandé sur un M2
passe le contrôle. Pourtant `apple-m4` permet des instructions que le M2 n'a pas (`sme`, `sme2`,
`wfxt`) : le compilateur stable ne dit pas ces extensions, encore instables. Aucun chiffre faux n'en
sort : une instruction absente arrête le programme mesuré, à `describe` ou plus tard dans la mesure,
et le lancement échoue. Le résultat écrit le nom demandé. Pour éviter cet arrêt, demander un niveau
que la machine a.

## Les messages du contrôle du build

La partie commune du contrôle (`CpuLevel::check_described` de `bench/shared/`, le même que
celui de `prep-frame-attente`) écrit, depuis le lot de nettoyage du 2026-11-19 :
« built for the architecture <lue>, not … » (avant : l'architecture lue entre guillemets dans
un `Some(…)`, ou `None`) ; « these features are not as the level <nom> with its gap [<écart>]
sets them: … » (avant, sans l'écart) ; « none of the features the program describes (<liste>)
is on at the level <nom> with its gap: … » (avant, sans la liste). Les refus sont les mêmes ;
seuls ces messages d'erreur changent, aucun n'est écrit dans un résultat versé.

## Contrôles

`tools/check.sh bench` les contrôle comme tout projet de `bench/` (format, lints, tests,
licences). Les tests du serveur font un aller-retour de 1 octet à 1 Mio dans chaque forme,
sur TCP et sur une socket de domaine Unix, lisent la réponse de `report` (les réveils comptés
en B seulement), puis refont un aller-retour de 1 Mio ; un test vérifie que la réponse à un
message vide prend sa place sans rétrécir le tampon.
