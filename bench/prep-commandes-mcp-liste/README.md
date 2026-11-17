# Banc — prep-commandes-mcp-liste

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la
porte »), banc 3 de la demande de l'architecte de `docs/design/commandes.md`
(`docs/plan/P1-bancs-preparatoires/commandes.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces ; aucune logique du moteur, aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `commandes.md` §3.12.2 et §12 : liste MCP servie par `rmcp` ou pages pré-sérialisées (plan B) ; coût de `tools/call` publié pour le budget de latence |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --manifest-path bench/prep-commandes-mcp-liste/Cargo.toml --target-dir target/bench/prep-commandes-mcp-liste --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant |
| **Sortie** | `bench/resultats/P1/prep-commandes-mcp-liste.json` ; sorties brutes (logs des deux builds, un JSON et un log par lancement, les séries fusionnées avec leurs échantillons) dans `bench/resultats/brut/prep-commandes-mcp-liste/<date>/`, ignoré par git |
| **Durée** | estimée, pas mesurée : 2 à 4 min de builds (deux builds `release` en LTO complète de `rmcp`), 1 min de pause, l'attente réglée, puis **environ 2 à 3 min** de mesure (voir « Durée ») |

**Résultats : pas encore mesurés.** Aucun chiffre de ce banc n'est publié avant la mesure
réelle, lancée après la relecture complète du code (DEC-078).

## Question tranchée (de la demande)

`rmcp` 3.10.0 sérialise la liste des outils à chaque `tools/list`. Pour un catalogue de
plusieurs centaines d'outils, faut-il servir des pages pré-sérialisées sous `rmcp`, ou
`rmcp` suffit-il ?

## Candidates

- **`rmcp`** : un serveur `rmcp` 3.10.0 (`server`, `transport-io`,
  `transport-streamable-http-server`, sans options par défaut) dont `list_tools` rend une
  page d'une liste **déjà construite** (clonée de la liste en mémoire : les schémas sont des
  `Arc`, la clonée copie les noms et les textes) et dont `call_tool` répond à l'outil d'écho.
- **Témoin `bytes`** : les mêmes réponses **pré-sérialisées en octets** une fois, au
  démarrage, à partir des mêmes types que ceux que `rmcp` sérialise, page par page. Il lit
  la requête (méthode, identifiant, curseur ou arguments, en empruntant le texte de la
  requête là où il peut) et écrit l'en-tête JSON-RPC, la page sans la copier, puis la fin.
  Pour `tools/call`, il sérialise la réponse d'écho (même type que `rmcp`).

Les deux réponses sont **comparées** après coup : pour chaque transport, catalogue et type de
requête, la première réponse chronométrée de `rmcp` et celle du témoin doivent avoir le même
`result` (valeur JSON identique) ; sinon le banc échoue. Les pages portent les indications de
cache du mode `all` du design (`ttlMs` long, `cacheScope: private`), si bien que `rmcp`
n'ajoute rien qui manquerait au témoin.

**Transports** : entrée-sortie standard (le serveur est un processus enfant dont le
programme mesuré tient l'entrée et la sortie ; `rmcp::transport::stdio`, celui de la
bibliothèque) et HTTP en flux (`hyper` 1.12.0, `hyper-util` 0.1.21, chemin `/mcp`,
`127.0.0.1`, le service de `rmcp` sans session, réponses en JSON ; le témoin est servi par
`hyper` sur le même chemin). Version de protocole `2026-07-28`, sans session : chaque requête
porte ses métadonnées (`_meta` : version et capacités du client) et, en HTTP, les en-têtes
`MCP-Protocol-Version`, `Mcp-Method` et, pour un appel, `Mcp-Name`. Chaque serveur tourne
dans un runtime `tokio` `current_thread` ; le client (bibliothèque standard, bloquant) est le
programme mesuré lui-même.

**Catalogues synthétiques** de 50, 500 et 2 000 outils, plus l'outil d'écho, tirés d'une
graine, triés par nom : schéma d'entrée (objet, 1 ou 2 chaînes à motif et bornes de longueur,
une énumération de 2 à 5 modes avec défaut, un entier borné, un objet d'options imbriqué :
booléen, tableau borné de chaînes bornées, objet `range` à propriétés requises) et schéma de
sortie (objet, booléen, énumération de 3 à 7 codes, entier borné, objet imbriqué). **1 600
octets par outil** en moyenne une fois sérialisé, à la graine par défaut (environ 1,5 Kio ;
le résultat écrit la moyenne, `info.mean_tool_bytes` ; un test la borne entre 1 400 et
1 700).

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| `tools/list`, une page | `page` : la première page, `T3DD_PREP_MCP_LISTE_PAGE_SIZE` outils (100) |
| `tools/list`, tout le catalogue par curseur | `cursor` : page après page jusqu'à la fin ; un échantillon = la somme des allers-retours (et des temps serveur, des octets, des allocations) des pages d'un parcours |
| (lecture de la règle « `tools/list` de 2 000 outils ») | `full` : un serveur dont la page tient tout le catalogue, une seule réponse |
| temps serveur (p50, p99) | chaque requête est chronométrée **côté serveur** : en entrée-sortie standard, du premier octet lu au saut de ligne de la réponse remis à la sortie ; en HTTP, de l'appel du service à la remise du dernier morceau du corps à `hyper` ; le serveur garde ses relevés dans l'ordre des requêtes et les rend à la fin (fichier en entrée-sortie standard, `GET /stats` en HTTP) |
| allocations par requête | côté serveur, dans un **build à part** qui compte les allocations (`stats_alloc` 0.1.10) : allocations du processus serveur pendant la requête, son seul thread de travail (`current_thread` ; en entrée-sortie standard, les threads de blocage de `tokio` qui lisent et écrivent compris, pour `rmcp` comme pour le témoin) |
| octets envoyés | octets du corps de la réponse côté serveur (`server_bytes_out`) et octets reçus par le client, en-têtes HTTP compris (`response_bytes`) |
| `tools/call` d'un outil d'écho à 200 octets d'arguments : aller-retour (p50, p99) par transport, allocations côté serveur | `call` : arguments réalistes complétés à `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` (200) octets ; aller-retour, temps serveur, allocations, contre le même appel au témoin |
| surcoût de `tools/call` par rapport au banc 2 | publié sans seuil (`rules.call`) : quand `bench/resultats/P1/prep-commandes-socket.json` existe, l'aller-retour de 256 octets de sa forme C (TCP pour HTTP, domaine Unix pour l'entrée-sortie standard, le plus proche) et l'écart ; sinon « not measured » |

**Ce qui n'est pas mesuré** : le mode de recherche du design (trois méta-outils et une
courte liste épinglée) ; la pagination de clients réels ; HTTP/2 ; la compression ; une
session `2025-11-25`.

## Protocole

- **Builds** : deux, au profil `release` du moteur redit par `--config`, niveau `apple-m2`,
  contrôlés par `describe` : le build chronométré et le build qui compte les allocations.
- **Séries** : pour chaque transport et chaque catalogue, `rmcp` puis le témoin (l'ordre
  alterne d'un lancement à l'autre, comme l'ordre des transports et des catalogues) ; pour
  chacun, un serveur paginé (`page`, `cursor`, `call`) puis un serveur à page entière
  (`full`), chacun dans son processus ; `T3DD_PREP_MCP_LISTE_WARMUP` échantillons (50) avant
  chaque série de chaque lancement, puis les échantillons chronométrés, l'un après l'autre sur
  une seule connexion.
- **Un aller-retour** : la requête construite d'abord, puis l'horloge, l'écriture, la lecture
  de la réponse entière (ligne, ou corps HTTP de longueur donnée ou en morceaux), l'horloge.
  Une réponse d'erreur JSON-RPC, un parcours de pages qui ne finit pas au bon nombre de pages,
  un serveur qui rend plus ou moins de relevés que de requêtes, ou deux réponses différentes
  entre `rmcp` et le témoin font échouer le banc.
- **Répétitions** : `T3DD_PREP_MCP_LISTE_RUNS` lancements (3) du build chronométré, un
  lancement du build qui compte (`T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` échantillons par série).

## Règles de décision (recopiées de la demande)

**Si `tools/list` de 2 000 outils prend plus de 2 ms au p99, ou si ses allocations croissent
avec le nombre d'outils plus de 2 fois plus vite que le témoin pré-sérialisé, la crate MCP sert
des pages pré-sérialisées (plan B, écrit au design). Sinon, `rmcp` sert la liste lui-même. Le
surcoût de `tools/call` par rapport au banc 2 est publié, sans seuil : il entre dans le budget
de latence du design.**

Ce que le résultat en écrit (`result.rules`) :

- `list_time` : pour chaque transport, le temps serveur (p50, p99, max) et l'aller-retour de
  `rmcp` à 2 000 outils, `full` (lu par la règle), `cursor` et `page` (publiés), à côté du
  temps serveur du témoin ; `takes_plan_b` si `full` dépasse 2 ms au p99 sur un transport.
  **Lecture choisie** : la demande ne dit pas si « `tools/list` de 2 000 outils » est une
  réponse ou un parcours de pages ; la règle lit la réponse unique (`full`), le cas le plus
  lourd d'une requête, et le parcours est publié à côté ;
- `allocation_growth` : pour chaque transport, les allocations moyennes par requête de
  `rmcp` et du témoin à 50, 500 et 2 000 outils, la pente de chacun par moindres carrés
  (allocations par outil), leur rapport, et `grows_more_than_twice_as_fast` ; lu sur `full`,
  `cursor` publié. **Lecture choisie** : une pente du témoin nulle ou négative (ses
  allocations ne dépendent pas du nombre d'outils) fait lire toute croissance de `rmcp` comme
  plus de deux fois plus rapide ;
- `plan_b_pre_serialized_pages` : l'une ou l'autre règle ;
- `call` : par transport et catalogue, aller-retour et temps serveur de `rmcp`, ses
  allocations moyennes, l'aller-retour du témoin, et le banc 2 à côté s'il a un résultat.

## Réglages

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MCP_LISTE_TRANSPORTS` | `stdio,http` | transports |
| `T3DD_PREP_MCP_LISTE_TOOLS` | `50,500,2000` | outils des catalogues (plus l'outil d'écho) |
| `T3DD_PREP_MCP_LISTE_KINDS` | `page,cursor,full,call` | requêtes |
| `T3DD_PREP_MCP_LISTE_REQUESTS` | `1000` | échantillons chronométrés par série, sur tous les lancements ; au moins 100 hors essai |
| `T3DD_PREP_MCP_LISTE_WARMUP` | `50` | échantillons non chronométrés avant chaque série de chaque lancement |
| `T3DD_PREP_MCP_LISTE_PAGE_SIZE` | `100` | outils par page de `page` et `cursor` (le design dit « paginé » sans taille) |
| `T3DD_PREP_MCP_LISTE_TTL_MS` | `3600000` | `ttlMs` d'une liste (le design : long) |
| `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` | `200` | arguments de `tools/call`, sérialisés |
| `T3DD_PREP_MCP_LISTE_RUNS` | `3` | lancements du build chronométré |
| `T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` | `200` | échantillons par série du build qui compte |
| `T3DD_PREP_MCP_LISTE_SEED` | `20261117` | graine du catalogue |
| `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR`, sinon `/tmp` | dossier des relevés des serveurs en entrée-sortie standard, hors du dépôt, retiré à la fin |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `series[].metrics.round_trip_ns` | ns | aller-retour côté client (somme des pages pour `cursor`) : `count`, `min`, `q1`, `p50`, `q3`, `iqr`, `p99`, `p999`, `max`, `mean` |
| `series[].metrics.server_ns` | ns | temps côté serveur, mêmes statistiques |
| `series[].metrics.response_bytes`, `server_bytes_out` | octets | reçus par le client (en-têtes compris), envoyés par le serveur (corps) |
| `counting_series[].metrics.server_allocations`, `server_bytes_allocated` | nombre, octets | allocations du processus serveur pendant une requête (somme des pages pour `cursor`) |

## Format du résultat

L'enveloppe de `bench/shared/`, puis `result` : `toolchain`, `resolved_versions` (`rmcp`,
`tokio`, `hyper`, `hyper-util`, `serde`, `serde_json`, `http`, `http-body`, `http-body-util`,
`bytes`, `tower-service`, `stats_alloc`, avec leur licence), `builds`, `describe`,
`noise_rule`, `runs`, `counting_runs`, `rules`, `series`, `counting_series`, `raw_samples`.
Chaque lancement écrit aussi `answers_compared` dans son JSON brut.

## Durée

Estimée sur l'essai à blanc et un essai de mise au point (machine occupée), pas mesurée. Ce
qui domine : `rmcp` à 2 000 outils, `full` et `cursor`, 6 à 14 ms par échantillon, soit
environ 20 s par transport pour 1 000 échantillons ; le reste, une dizaine de secondes par
transport. **Mesure : environ 2 à 3 min** ; avant, deux builds (2 à 4 min), la pause de 60 s
et l'attente réglée. La durée réelle sera dans `seconds` et `runs[].seconds`.

## Limites et choix faits sans la demande

- **Dépendances de liaison** : `http`, `http-body`, `http-body-util`, `bytes`,
  `tower-service`, que `rmcp` tire déjà, épinglées aux versions qu'il résout : il faut les
  nommer pour servir le service de `rmcp` par `hyper` (le paquet `hyper-util` aurait offert
  l'adaptateur `service`, une option que la demande ne prend pas).
- **`serde_json` avec `preserve_order`**, comme le demande la demande ; il change l'ordre
  des clés des schémas (ordre d'insertion), pour `rmcp` et pour le témoin.
- **Entrée-sortie standard** : `rmcp` lit et écrit par `tokio::io::stdin`/`stdout`, qui passent
  par les threads de blocage de `tokio` ; le témoin aussi, pour l'égalité. La fin d'une réponse
  est notée quand son saut de ligne est remis à la sortie, pas à la vidange qui suit : le
  client peut déjà avoir la ligne et envoyer la requête suivante.
- **Classe des threads** : aucune n'est posée (les serveurs MCP vivent dans l'outil `t3dd`,
  pas dans l'hôte).
- **Le contrôle de conformité** refuse le suffixe `_unchecked` et prend `&'static mut` pour
  un `static mut` : aucun des deux n'est employé ; rien n'a dû être contourné.
- Aucun `unsafe` dans le banc.

## Licences

`cargo deny` avec le `deny.toml` de la racine, sans exclusion (`tools/check.sh bench`).
`rmcp` 3.10.0 (Apache-2.0), `tokio` 1.54.1 (MIT), `hyper` 1.12.0 (MIT), `hyper-util`
0.1.21 (MIT), `serde` 1.0.229 et `serde_json` 1.0.154 (MIT OR Apache-2.0), `stats_alloc`
0.1.10 (MIT) ; le résultat écrit la licence de chaque paquet nommé.

## Comparaison avec Unreal

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- La machine qui travaille à côté (DEC-103) : les grandes réponses (3,4 Mo à 2 000 outils)
  sont sensibles à la charge ; à l'essai, sur une machine chargée à 900 %, le p99 était
  plusieurs fois la médiane.
- `cursor` somme 21 allers-retours à 2 000 outils (pages de 100) : ses variations s'ajoutent.

## Essai à blanc

Le 2026-11-17, sur la machine de référence chargée par d'autres compilations, d'abord sur le
code de ce lot avant son commit (charge 1 073 % au départ ; 19 s de mesure après 51 s de
builds), puis sur le commit `9335cd2`, arbre propre, après la dernière retouche du catalogue
(1 599 octets par outil en moyenne ; 10 s de mesure) : `T3DD_PREP_MCP_LISTE_REQUESTS=40
T3DD_PREP_MCP_LISTE_WARMUP=3 T3DD_PREP_MCP_LISTE_RUNS=2 T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS=10`,
`--trial`. Il a montré que les deux builds ont le niveau
demandé ; que `rmcp` répond sans session en `2026-07-28` sur les deux transports, sans
initialisation ; que ses réponses sont identiques à celles du témoin pour chaque type de
requête ; que les relevés du serveur s'alignent sur les requêtes ; que les allocations se
comptent ; que les deux règles et les coûts de `tools/call` sortent. La machine n'était pas
au repos : aucun chiffre n'est une mesure, aucun n'est publié.
