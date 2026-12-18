# commandes — 9. Surface de commande … Dans l'éditeur (partie 4/5)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

**Pas de `link.enabled`.** L'état du module au lancement est le réglage de `core.md`,
`module.link.initial_state`, dont le défaut est `by_host(development = on, shipped = off)`
(`reglages.md` §3.3) ; une option de lancement (`--link`) le pose en source session. Un seul
réglage, comme `reglages.md` le demande. **Deux réglages du salut** (amendement 43 points 1 et 2), dans la table de cette section après `link.write_timeout_ms` : `link.greeting_timeout_ms`, entier, défaut 1 000 ms, bornes 10 à 60 000, `machine = none`, raison écrite au point 2, portée `global`, sources projet, utilisateur, session, auteur `author`, prise d'effet aux connexions suivantes ; `link.greeting_max_bytes`, entier, défaut 4 Kio, bornes 256 octets à 64 Kio, `machine = none`, raison écrite au point 2, portée `global`, source projet, auteur `author`, prise d'effet aux connexions suivantes.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| formats `t3dd.result.v1`, `t3dd.catalog.v1`, `t3dd.script.v1`, `t3dd.link.v1` | — | identifiants de format et de protocole |
| version MCP visée, versions acceptées | `2026-07-28` ; `2025-11-25` | fixées par la norme et le SDK épinglé |
| version UTCP déclarée | `1.1.0` | fixée par la spécification visée |
| jeton de session exigé | toujours | EX-9 : aucune restriction ne dépend d'une case à cocher |
| longueur du jeton ; comparaison | 32 octets ; en temps constant | sécurité ; une valeur plus courte serait un défaut |
| liaison HTTP en P1 | boucle locale littérale seulement | distant refusé tant que TLS et les jetons à portées n'existent pas (§3.9.1) |
| `approve` jamais accordé à MCP, à HTTP, à une socket hors terminal, ni par `--grant` ou `link.connection.set_grants` | — | un agent qui n'a que des outils ne confirme pas ce qui demande une personne (§3.9.2) |
| longueur de `summary` | 100 caractères au plus | contrat du catalogue : l'index compact (≤ 96 octets par commande en moyenne) et l'appel initial du mode `search` (≤ 8 Kio) en dépendent ; un réglage ferait varier ce contrat d'un projet à l'autre pour le même moteur |
| droits du dossier privé ; de la socket et du fichier du jeton | 0700 ; 0600 | sécurité : réservés à l'utilisateur ; un réglage permettrait de les ouvrir |
| nom de la socket | `h<pid>.sock` | court, pour tenir dans `sun_path` (104 octets sous macOS) |
| `PLAY_ARGS_MAX_BYTES` : taille au plus des arguments d'une commande `input` (§3.3, §3.16) | 64 octets | une borne de format, vérifiée à la compilation. Le compte : une entrée riche — manche analogique (2 × `f32`, 8 octets), boutons (4), visée en position du monde (3 × `f64`, 24) — tient en 36 octets ; 64 est la puissance de deux au-dessus, qui laisse la place à un champ de plus ; une puissance de deux garde aussi les places des voies typées alignées sur toute taille de ligne de cache, 64 octets (x86-64, la plupart des ARM) comme 128 (Apple), sans rien supposer de la machine (DEC-148). Au quota par défaut (600 actions par seconde), 64 octets bornent un joueur à 38,4 Ko/s avant toute compression de P9. Une action plus grosse est une donnée du monde, pas une entrée |
| `REQUEST_KEY_MAX_BYTES` : taille au plus de la clé d'un appel (§3.9.3, amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 37) | 128 octets | une borne de format, la même sur toute route et sur tout hôte : la clé est un champ que le client fabrique sans lire les réglages de l'hôte ; une borne qui changerait d'un projet à l'autre rendrait une même clé valide ici et refusée là, et rappeler ne serait plus sûr. 128 octets tiennent un identifiant universel (36) ou une empreinte en hexadécimal (64), avec de la marge |
| fenêtre des doublons d'un couple (joueur, source) (§3.16) | 64 numéros | le format : un mot de 64 bits par couple, une seule lecture et une seule écriture au nœud 1 ; un numéro plus ancien que la fenêtre est un doublon par construction |
| `FIXED_BLOCKING_THREADS` : threads de blocage de `tokio` dans l'outil (amendement [`029-le-second-tour-de-relecture-de-commandes-l4`](amendements/029-le-second-tour-de-relecture-de-commandes-l4.md) point 10 ; `Fixed (structure)`) | 2 | un pour l'entrée standard, un pour la sortie : `tokio` les lit et les écrit par un thread de blocage sur tous les systèmes ; l'outil ne fait aucune autre opération bloquante sous `tokio` (ses fichiers s'écrivent dans le travail qui les produit) |
| grammaire des noms, longueur maximale 64, liste des verbes | — | contrat de nommage, vérifié par test ; la changer est un amendement |
| liste des codes d'erreur généraux | §3.5.3 | contrat stable ; un code ne change jamais de sens |
| préfixe de longueur des messages du fil | 4 octets | invariant de format |
| cellule de chacun des deux réglages chemins (`persist.backup_dir`, `session.calls_file`) que `Registry::apply_settings` transmet (§4 ; amendement [`003-ce-que-commandes-l1-a-precise`](amendements/003-ce-que-commandes-l1-a-precise.md) point 5 et 6 point 2, qui remplacent l'anneau `PATH_SETTING_SLOTS`) | 32 Kio | une structure, pas un comportement : la plus longue forme d'un chemin sur les systèmes visés ; la dernière valeur l'emporte et le consommateur ne lit que la plus récente |
| forme du point d'entrée (§3.1.1) | celle que la mesure retient | un choix de construction, pas de fonctionnement : garder les trois formes pour les choisir par réglage ferait peser les trois dans chaque jeu, contre le but même du choix |

Les constantes que le amendement [`031-l-audit-tout-est-reglable-du-groupe-des-commandes`](amendements/031-l-audit-tout-est-reglable-du-groupe-des-commandes.md) point 11 fait entrer à ce tableau (`EVENT_PAYLOAD_WORDS`,
`COPY_DIGITS`, `TRACK_ID_RANGE`, `SCRIPT_RUN_BASE`, `SCHEMA_DEPTH_MAX`, `PATH_SEARCH_DEPTH_MAX`) se
lisent dans le code, chacune avec sa sorte et sa raison : leur valeur n'est pas recopiée ici.

