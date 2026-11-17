# Partie commune des bancs de `commandes.md`

Ni un banc, ni une mesure : ce que les quatre bancs préparatoires demandés par
`docs/design/commandes.md` (`docs/plan/P1-bancs-preparatoires/commandes.md`) partagent, en
plus de la partie « machine » de `bench/shared/` (verrou, refus, attente du calme,
conditions, masquage des chemins, un seul JSON), dont ils se servent sans la recopier.
Trois projets Cargo, chacun hors du workspace du moteur, chacun avec son `Cargo.lock` :

| Projet | Côté | Ce qu'il contient |
|--------|------|-------------------|
| `bench/prep-commandes-common/` (`prep-commandes-common`) | commande du banc | build `release` d'un programme mesuré au niveau de CPU de la machine (`apple-m2`), profil `release` du moteur redit par `--config`, contrôle du build par ce que le programme dit de lui (`describe`) ; refus des variables qui changeraient un build (listes tenues à côté de celles de `xtask/src/provenance.rs` par un test) ; dossier des fichiers temporaires (`T3DD_PREP_COMMANDES_TMPDIR`, hors du dépôt, retiré à la fin) ; lancement d'un programme mesuré, fusion de ses lancements par série, statistiques (médiane, quartiles, 99e et 99,9e centiles, maximum) et règle de bruit de DEC-103 ; durée d'un pas à la cadence par défaut (`T3DD_PREP_COMMANDES_SIM_RATE_HZ`, 120, DEC-116) |
| `probe/` (`prep-commandes-probe`) | programme mesuré | ligne de commande, séries d'échantillons, threads de charge de la variante « cœurs saturés », classes de threads d'`ordonnanceur.md` posées par `gdt-cpus` 0.2606.1 (interface sûre), ressources du processus (`getrusage` par `nix` 0.32.0 : temps CPU, changements de contexte), nombre de threads (`ps -M`), résolution de l'horloge, compte des allocations par `stats_alloc` 0.1.10 (MIT) dans un build à part (`count-allocations`), processus enfants tués à la fin |
| `echo/` (`prep-commandes-echo`) | côté hôte | le serveur d'écho dans les trois formes du point d'entrée (§3.1.1 du design) et le client bloquant de l'outil `t3dd` ; voir plus bas |

## Le serveur d'écho, une seule fonction pour les trois formes

Un message est sa longueur (4 octets, petit-boutiste) puis ses octets ; le serveur le
renvoie tel quel. Rien du moteur : ni JSON, ni commande, ni jeton.

- **A** (`form-a`) : bibliothèque standard seule, sockets bloquantes. Le thread appelant
  accepte ; un thread lecteur par connexion lit un message entier et le passe à l'unique
  thread écrivain par une file (`std::sync::mpsc`), puis le réveille par
  `Thread::unpark` ; l'écrivain, endormi dans `park` quand il n'a rien à écrire, renvoie le
  message et rend son tampon au lecteur : une connexion alloue son tampon une fois.
- **B** (`form-b`) : `mio` 1.2.5 seul (`os-poll`, `net`, `os-ext`), un thread, toutes les
  connexions dans un `Poll` ; chaque connexion lit tout ce que la socket contient dans son
  tampon et renvoie un message entier avant de lire le suivant.
- **C** (`form-c`) : `tokio` 1.54.1 `current_thread` (`rt`, `net`, `io-util`, `time`,
  `sync`), une tâche par connexion.

Sur une socket de domaine Unix, chaque forme vérifie l'identité du pair comme le design :
`nix` (`getpeereid`) en A et B, `tokio` (`peer_cred`, comparé au propriétaire du fichier de
la socket) en C. TCP : `TCP_NODELAY` des deux côtés. Au-delà de `--max-connections`
(défaut 4, `link.max_connections`), une connexion est fermée.

Avec l'option `report`, un message de longueur 0 reçoit les ressources du processus serveur
(temps CPU, changements de contexte) : `prep-commandes-socket` s'en sert pour les
changements de contexte par aller-retour. Les feuilles H-A, H-B, H-C de
`prep-commandes-compilation` prennent une seule forme, sans `report` ni options par défaut,
par `prep_commandes_echo::host_main()`.

Le client (`Client`) : bibliothèque standard, sockets bloquantes, comme l'outil `t3dd` vers
l'hôte. Un aller-retour n'alloue rien : message et réponse vivent dans des tampons faits une
fois. La comparaison octet par octet de la réponse se fait après la lecture de l'horloge.

## Contrôles

`tools/check.sh bench` les contrôle comme tout projet de `bench/` (format, lints, tests,
licences). Les tests du serveur font un aller-retour de 1 octet à 1 Mio dans chaque forme,
sur TCP et sur une socket de domaine Unix, et lisent la réponse de `report`.
