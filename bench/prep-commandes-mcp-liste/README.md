# Banc — prep-commandes-mcp-liste

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), banc 3 de la demande de l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il ne mesure que des
bibliothèques tierces ; aucune logique du moteur, aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; choix de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.2, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §12 : liste MCP servie par `rmcp` ou pages pré-sérialisées (plan B) ; coût de `tools/call` publié pour le budget de latence |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-commandes-mcp-liste/Cargo.toml --target-dir target/bench/prep-commandes-mcp-liste --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant |
| **Sortie** | `bench/resultats/P1/prep-commandes-mcp-liste.json` ; sorties brutes (logs des deux builds, un JSON et un log par lancement, les séries fusionnées avec leurs échantillons) dans `bench/resultats/brut/prep-commandes-mcp-liste/<date>/`, ignoré par git |
| **Durée** | d'après la mesure de `4979a19` (machine pas au repos) : 161 s de builds, de pause et d'attente, puis **environ 2 min** de mesure (119 s) (voir « Durée ») |

**Résultats : un résultat mesuré sur `4979a19` existe**
(`bench/resultats/P1/prep-commandes-mcp-liste.json`), **d'avant les corrections de l'audit**
(CO-2 : les réallocations n'y sont ni comptées ni publiées ; format ancien). Il sera remplacé
par la remesure de ce banc corrigé ; ses chiffres ne valent pas pour le banc tel qu'il est ici.
Il a aussi été écrit avant que `bench/shared/` masque le dossier temporaire du système : son
`bench_settings.temporary_folder` portait le chemin de la machine (`/private/var/folders/…/T`),
remplacé à la main par `<temp>`, comme le masquage l'écrit aujourd'hui, sans toucher à aucun
autre champ.

## Question tranchée (de la demande)

`rmcp` 3.10.0 sérialise la liste des outils à chaque `tools/list`. Pour un catalogue de
plusieurs centaines d'outils, faut-il servir des pages pré-sérialisées sous `rmcp`, ou
`rmcp` suffit-il ?

## Candidates

- **`rmcp`** : un serveur `rmcp` 3.10.0 (`server`, `transport-io`,
  `transport-streamable-http-server`, sans options par défaut) dont `list_tools` rend une
  page d'une liste **déjà construite** (clonée de la liste en mémoire : les schémas sont des
  `Arc`, la clonée copie les noms et les textes) et dont `call_tool` répond à l'outil d'écho.
- **Plan B, `bytes`** : les mêmes réponses **pré-sérialisées en octets** une fois, au
  démarrage, à partir des mêmes types que ceux que `rmcp` sérialise, page par page, chacune
  suivie de son `}` final. Il lit la requête (méthode, identifiant, curseur ou outil et
  arguments, métadonnées, en empruntant le texte de la requête là où il peut ; la première
  page à part, les autres cherchées par leur curseur sans copie) et répond l'en-tête JSON-RPC
  puis la page. En HTTP, l'en-tête et la page sont deux morceaux du corps, la page (avec son
  `}`) le dernier : rien n'est envoyé après elle, et elle n'est pas copiée. En entrée-sortie
  standard, l'en-tête, la page et le saut de ligne sont copiés dans **un tampon gardé d'une
  requête à l'autre** (vidé, jamais rendu), écrit **en une fois**, comme `rmcp` écrit sa
  réponse. Pour `tools/call`, il sérialise la réponse d'écho (même type que `rmcp`) par
  `serde_json::to_vec`, d'une petite structure qui emprunte l'identifiant et le résultat.
- **Témoin `serialize`** (« sérialisé à la requête », publié sans seuil) : un serveur à nous,
  sans `rmcp`, qui construit la page demandée depuis le catalogue (clonée, comme le fait le
  gestionnaire de `rmcp`) et la sérialise par `serde_json` **à chaque requête**, depuis les
  mêmes types, dans **un tampon neuf par réponse**, écrit en une fois ; sur les mêmes
  chemins. Il sépare ce que coûte `rmcp` de ce que coûte la sérialisation elle-même. Pour
  `tools/call`, il répond comme `bytes`.

**Ce que chacun contrôle d'une requête sans session.** `rmcp` 3.10.0 (son service HTTP,
`tower.rs`, et son traitement des messages) et les deux serveurs à nous font les contrôles
suivants à chaque requête :

| Contrôle | `rmcp` | `bytes` et `serialize` |
|----------|--------|------------------------|
| HTTP : `Host`, une autorité dont l'hôte est dans la liste des hôtes locaux (`localhost`, `127.0.0.1`, `::1`, tout port) ; refus 400 ou 403 | oui (la liste de sa configuration par défaut) | oui, la même liste, lue dans la configuration de `rmcp` au démarrage ; lu sur place, sans allocation (`rmcp` en fait plusieurs) |
| HTTP : méthode `POST` (405) | oui | oui |
| HTTP : `Accept` nomme `application/json` et `text/event-stream`, par des plages de poids non nul (406) | oui | oui, sans allocation |
| HTTP : `Content-Type` `application/json`, paramètres à part (415) | oui | oui, sans allocation |
| HTTP : `Origin` | non en pratique : la liste des origines est vide et non contrôlée, et le client n'en envoie pas | non |
| HTTP : taille du corps au plus 4 Mio | oui | non (les requêtes du banc font moins de 1 Kio) |
| version du protocole dans `_meta` | oui (en HTTP, exigée dès que `MCP-Protocol-Version` annonce `2026-07-28`) | oui, égale à `2026-07-28` |
| HTTP : `MCP-Protocol-Version` | une version connue, la même que `_meta` | égal à `2026-07-28` |
| HTTP : `Mcp-Method` présent et égal à la méthode du corps | oui | oui |
| HTTP : `Mcp-Name` présent et égal à l'outil appelé | oui, en clair ou en Base64 | oui, en clair seulement |
| HTTP : `Mcp-Param-*` | pour les arguments annotés dans le schéma de l'outil (l'outil d'écho n'en a aucun) | non |
| le nom de l'outil d'écho | oui | oui |

Les témoins restent un peu plus stricts sur `Mcp-Name` (pas de Base64),
`MCP-Protocol-Version` (une seule version), et plus stricts ou différents sur un `Host` mal
formé (port, `@`, `%` : `127.0.0.1:x` passe chez `rmcp`, les témoins le refusent par 400),
sans effet sur le banc :
le client envoie toujours ces en-têtes, en clair, à `2026-07-28` et `Host` à
`127.0.0.1:<port>`, la forme que les deux côtés acceptent. Le test
`our_servers_check_the_transport_as_rmcp_does` vérifie les contrôles de `Host`, de la méthode,
d'`Accept` et de `Content-Type` des témoins.

Les réponses sont **comparées** après coup : pour chaque transport, catalogue et type de
requête, les premières réponses chronométrées de `rmcp` (toutes les pages du premier parcours
chronométré pour `cursor`) et celles de **chaque témoin** doivent avoir le même `result`
(valeur JSON identique) ; sinon le banc échoue. Les pages portent les indications de cache du
mode `all` du design (`ttlMs` long, `cacheScope: private`), si bien que `rmcp` n'ajoute rien
qui manquerait aux témoins.

**Transports** : entrée-sortie standard (le serveur est un processus enfant dont le
programme mesuré tient l'entrée et la sortie ; `rmcp::transport::stdio`, celui de la
bibliothèque) et HTTP en flux (`hyper` 1.12.0, `hyper-util` 0.1.21, chemin `/mcp`,
`127.0.0.1`, le service de `rmcp` sans session, réponses en JSON ; les témoins sont servis par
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
1 700). Les tirages viennent de SplitMix64, le générateur commun aux bancs
(`bench/shared/src/split_mix.rs`) : chaque outil tire d'une suite à lui, sans étiquette, partie
de la graine mêlée (ou exclusif) au numéro de l'outil multiplié par `TOOL_MIX`
(`0x2545_F491_4F6C_DD1D`, `timed/src/catalog.rs` : une constante impaire qui sépare la suite de
chaque outil ; toute valeur impaire conviendrait).

## Ce que le banc mesure, face à la demande

| La demande | Ce que fait le banc |
|------------|---------------------|
| `tools/list`, une page | `page` : la première page, `T3DD_PREP_MCP_LISTE_PAGE_SIZE` outils (100) |
| `tools/list`, tout le catalogue par curseur | `cursor` : page après page jusqu'à la fin ; un échantillon = la somme des allers-retours (et des temps serveur, des octets, des allocations) des pages d'un parcours |
| la réponse unique de 2 000 outils, publiée sans seuil | `full` : un serveur dont la page tient tout le catalogue, une seule réponse |
| temps serveur (p50, p99) | chaque requête est chronométrée **côté serveur** : en entrée-sortie standard, du premier octet lu au saut de ligne de la réponse remis à la sortie ; en HTTP, de l'appel du service à la remise du dernier morceau du corps à `hyper` ; le serveur garde ses relevés dans l'ordre des requêtes et les rend à la fin (fichier en entrée-sortie standard, `GET /stats` en HTTP) |
| allocations par requête, publiées sans seuil, pour `rmcp` et les deux témoins | côté serveur, dans un **build à part** qui compte les allocations (`stats_alloc` 0.1.10) : allocations, réallocations et octets alloués par le processus serveur pendant la requête (une réallocation, d'un bloc qu'on agrandit, comme une `Vec` ou une `String` qui grossit, ou qu'on rétrécit, est un appel à l'allocateur que `stats_alloc` compte à part, jamais comme une allocation : les deux sont publiées ; les octets alloués ne comptent que ce dont une réallocation agrandit un bloc, rien quand elle le rétrécit), son seul thread de travail (`current_thread` ; en entrée-sortie standard, les threads de blocage de `tokio` qui lisent et écrivent compris, pour `rmcp` comme pour les témoins) |
| octets envoyés | octets du corps de la réponse côté serveur (`server_bytes_out`) et octets reçus par le client, en-têtes HTTP compris (`response_bytes`) |
| `tools/call` d'un outil d'écho à 200 octets d'arguments : aller-retour (p50, p99) par transport, allocations côté serveur | `call` : arguments réalistes complétés à `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` (200) octets ; aller-retour, temps serveur, allocations, contre le même appel aux témoins |
| surcoût de `tools/call` par rapport au banc 2 | publié sans seuil (`rules.call`) : quand `bench/resultats/P1/prep-commandes-socket.json` existe, l'aller-retour de 256 octets de sa forme C (TCP pour HTTP, domaine Unix pour l'entrée-sortie standard, le plus proche) et l'écart ; sinon « not measured » ; « not measured » aussi quand `call` n'est pas dans les requêtes |

**Ce qui n'est pas mesuré** : le mode de recherche du design (trois méta-outils et une
courte liste épinglée) ; la pagination de clients réels ; HTTP/2 ; la compression ; une
session `2025-11-25`.

## Protocole

- **Builds** : deux, au profil `release` du moteur redit par `--config`, au niveau de CPU de la machine, lu
  par `rustc` au départ : `native`, son nom et, s'il en diffère, l'écart d'extensions
  (`T3DD_PREP_COMMANDES_CPU` le change ; `apple-m2` sans écart sur la machine de mesure),
  contrôlés par `describe` : le build chronométré et le build qui compte les allocations.
  Toolchain : Rust 1.100.0 (DEC-118), `rust-version = "1.100"` dans les manifestes ; écart à
  la demande, qui dit 1.99.1 (écrite avant DEC-118).
- **Séries** : pour chaque transport et chaque catalogue, `rmcp` et les deux témoins (chaque
  serveur ouvre l'ordre à son tour d'un lancement à l'autre, A, B, C puis B, C, A… ; l'ordre
  des transports et des catalogues tourne de même). Chaque serveur n'ouvre l'ordre le même
  nombre de fois que si `T3DD_PREP_MCP_LISTE_RUNS` est un multiple du nombre de serveurs (3 par
  défaut) : sinon les premiers de `T3DD_PREP_MCP_LISTE_SERVERS` l'ouvrent une fois de plus (à
  `RUNS=2`, `serialize` ne l'ouvre jamais), et la commande l'écrit en avertissement ; pour
  chacun, un serveur paginé (`page`, `cursor`, `call`) puis un serveur à page entière
  (`full`), chacun dans son processus ; `T3DD_PREP_MCP_LISTE_WARMUP` échantillons (50) avant
  chaque série de chaque lancement, puis les échantillons chronométrés, l'un après l'autre sur
  une seule connexion.
- **Un aller-retour** : la requête construite d'abord, puis l'horloge, l'écriture, la lecture
  de la réponse entière (ligne, lue par 64 Kio comme en HTTP ; ou corps HTTP de longueur
  donnée ou en morceaux, lu droit dans un tampon gardé d'une requête à l'autre, les en-têtes
  lus sans copie), l'horloge. Entre deux requêtes, hors du temps, le début de la réponse
  (256 octets) est lu pour son `result` et, pour `cursor` seulement, pour le curseur suivant.
  Une réponse sans `result` (une erreur JSON-RPC), un parcours de pages qui ne finit pas au bon
  nombre de pages, un serveur qui rend plus ou moins de relevés que de requêtes, ou une réponse
  d'un témoin différente de celle de `rmcp` font échouer le banc.
- **Répétitions** : `T3DD_PREP_MCP_LISTE_RUNS` lancements (3) du build chronométré, un
  lancement du build qui compte (`T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` échantillons par série).

## Règles de décision (recopiées de la demande)

La demande citée est celle de `develop`, avec ses « Réponses à l'auteur des bancs »
(2026-11-17), qui réécrivent la règle :

**La crate MCP sert des pages pré-sérialisées (plan B, écrit au design) si, dans un catalogue
de 2 000 outils, `rmcp` sert une page de 100 outils en plus de 2 ms au p99, ou le parcours
complet par curseur en plus de 20 ms au p99, sur l'un des transports (temps serveur), et si les
pages pré-sérialisées font mieux que `rmcp` au-delà du bruit (DEC-103) sur ce même cas. Sinon,
`rmcp` sert la liste lui-même. La réponse unique de 2 000 outils est publiée sans seuil. Les
allocations sont publiées sans seuil, pour `rmcp` et pour les deux témoins. Le surcoût de
`tools/call` par rapport au banc 2 est publié, sans seuil : il entre dans le budget de latence
du design.** La page compte `T3DD_PREP_MCP_LISTE_PAGE_SIZE` outils, 100 (= `mcp.list_page_size`
du design) ; le parcours, 21 pages (2 000 outils et l'outil d'écho).

Ce que le résultat en écrit (`result.rules`) :

- `list_time` : pour chaque transport (les deux, quels que soient les réglages) et pour `page`
  puis `cursor` à 2 000 outils, la taille de page et le nombre de requêtes par échantillon de
  la série de `rmcp` (`page_size`, `requests_per_sample`), le temps serveur de `rmcp` (p50,
  p99, max) et son aller-retour, le temps serveur de `bytes` et de `serialize`, la limite,
  `rmcp_over_the_limit_at_p99`, la comparaison de `rmcp` au plan B par la règle de bruit
  (`rmcp_against_plan_b`, sur les médianes : `rmcp faster`, `plan B faster`, `in the noise`
  ou `not measured`) et `takes_plan_b` pour ce cas. Sous la limite, le cas est `false` sans
  lire le plan B. Un cas est `not measured` quand la série de `rmcp` manque ou n'est pas servie
  comme la règle le demande (des pages de 100 outils, et 21 requêtes par parcours pour
  `cursor`) — avec `T3DD_PREP_MCP_LISTE_PAGE_SIZE` autre que 100, la règle ne rend donc aucun
  verdict — ou, au-delà de la limite, quand la série du plan B manque ou est servie autrement.
  `takes_plan_b` de la règle : `true` dès qu'un cas le prend, sinon `not measured` dès qu'un
  cas l'est, sinon `false`. `full_published` : la réponse unique, sans seuil ;
- `allocation_growth` : publication sans verdict : par transport, type de requête et
  catalogue, le nombre d'allocations, de réallocations et les octets alloués par requête de
  chaque serveur (moyenne et médiane) ;
- `plan_b_pre_serialized_pages` : le `takes_plan_b` de `list_time`, le temps seul ;
- `call` : par transport et catalogue, aller-retour et temps serveur de `rmcp`, ses
  allocations et réallocations moyennes, l'aller-retour de chaque témoin, et le banc 2 à côté s'il a un
  résultat.

## Réglages

| Réglage | Défaut | Rôle |
|---------|--------|------|
| `T3DD_PREP_MCP_LISTE_SERVERS` | `rmcp,bytes,serialize` | serveurs : `rmcp`, le plan B, le témoin sérialisé à la requête ; `rmcp` et au moins un témoin. Une partie des serveurs, des transports ou des requêtes nomme le résultat d'après elle, jamais `prep-commandes-mcp-liste.json` |
| `T3DD_PREP_MCP_LISTE_TRANSPORTS` | `stdio,http` | transports |
| `T3DD_PREP_MCP_LISTE_TOOLS` | `50,500,2000` | outils des catalogues (plus l'outil d'écho) |
| `T3DD_PREP_MCP_LISTE_KINDS` | `page,cursor,full,call` | requêtes |
| `T3DD_PREP_MCP_LISTE_REQUESTS` | `1000` | échantillons chronométrés par série, sur tous les lancements ; au moins 100 hors essai |
| `T3DD_PREP_MCP_LISTE_WARMUP` | `50` | échantillons non chronométrés avant chaque série de chaque lancement |
| `T3DD_PREP_MCP_LISTE_PAGE_SIZE` | `100` | outils par page de `page` et `cursor` (`mcp.list_page_size` du design ; la demande le garde à 100) |
| `T3DD_PREP_MCP_LISTE_TTL_MS` | `3600000` | `ttlMs` d'une liste (le design : long) |
| `T3DD_PREP_MCP_LISTE_ARGUMENTS_BYTES` | `200` | arguments de `tools/call`, sérialisés |
| `T3DD_PREP_MCP_LISTE_RUNS` | `3` | lancements du build chronométré ; un multiple du nombre de serveurs pour que chacun ouvre l'ordre autant de fois (sinon, un avertissement) |
| `T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS` | `200` | échantillons par série du build qui compte |
| `T3DD_PREP_MCP_LISTE_SEED` | `20261117` | graine du catalogue ; tirages par SplitMix64, le générateur commun aux bancs (`bench/shared/src/split_mix.rs`), une suite par outil (la graine, ou exclusif, le numéro de l'outil fois `TOOL_MIX` ; voir le paragraphe des catalogues synthétiques) |
| `T3DD_PREP_COMMANDES_TMPDIR` | `$TMPDIR`, sinon `/tmp` | dossier des relevés des serveurs en entrée-sortie standard, hors du dépôt, retiré à la fin |
| `T3DD_PREP_COMMANDES_CPU` | celui de la machine | niveau de CPU des builds `release` ; non posé ou vide : celui que `rustc --print target-cpus` nomme pour la machine ; écrit dans `bench_settings.cpu_level` ; un niveau donné est refusé s'il est inconnu de `rustc`, s'il vaut `native`, ou s'il active une extension que la machine n'a pas (`bench/prep-commandes-common/README.md`) |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

## Métriques

| Métrique | Unité | Définition |
|----------|-------|------------|
| `series[].metrics.round_trip_ns` | ns | aller-retour côté client (somme des pages pour `cursor`) : `count`, `min`, `q1`, `p50`, `q3`, `iqr`, `p99`, `p999`, `max`, `mean` |
| `series[].metrics.server_ns` | ns | temps côté serveur, mêmes statistiques |
| `series[].metrics.response_bytes`, `server_bytes_out` | octets | reçus par le client (en-têtes compris), envoyés par le serveur (corps) |
| `counting_series[].metrics.server_allocations`, `server_reallocations`, `server_bytes_allocated` | nombre, octets | allocations, réallocations (toute réallocation d'un bloc, qu'elle l'agrandisse ou le rétrécisse) et octets alloués (ceux des allocations, et ce dont une réallocation agrandit un bloc), du processus serveur pendant une requête (somme des pages pour `cursor`) |

## Format du résultat

L'enveloppe de `bench/shared/`, puis `result` : `toolchain`, `resolved_versions` (`rmcp`,
`tokio`, `hyper`, `hyper-util`, `serde`, `serde_json`, `http`, `http-body`, `http-body-util`,
`bytes`, `tower-service`, `stats_alloc`, avec leur licence), `builds`, `describe`,
`noise_rule` (le texte de `bench/prep-commandes-common/`, voir sa fiche), `runs`, `counting_runs`, `rules`, `series`, `counting_series`, `raw_samples`.
Chaque lancement écrit aussi `answers_compared` dans son JSON brut : les réponses comparées
(transport, catalogue, témoin, réponse), toutes identiques à celles de `rmcp`, puisqu'un écart
arrête le banc.

## Durée

D'après la mesure de `4979a19` (`bench/resultats/P1/prep-commandes-mcp-liste.json`), faite
sur une machine qui n'était pas au repos (charge de 476 % après la mesure, au-delà de la limite
de 400 %) : **119 s de mesure** (trois lancements chronométrés de 29, 32 et 37 s, et le
lancement du build qui compte, 21 s), précédées de 161 s pour les deux builds `release` en
LTO complète de `rmcp`, la pause de 60 s et l'attente réunies ; environ 4 min 40 s en tout. Ce
qui domine : `rmcp` et `serialize` à 2 000 outils, `full` et `cursor`. Sur une machine calme,
ce peut être moins. La durée de la remesure sera dans `seconds` et `runs[].seconds`.

## Limites et choix faits sans la demande

- **La toolchain** : Rust 1.100.0 (DEC-118), et non 1.99.1 comme la demande, écrite avant.
- **Dépendances de liaison** : `http`, `http-body`, `http-body-util`, `bytes`,
  `tower-service`, que `rmcp` tire déjà, épinglées aux versions qu'il résout : il faut les
  nommer pour servir le service de `rmcp` par `hyper` (le paquet `hyper-util` aurait offert
  l'adaptateur `service`, une option que la demande ne prend pas).
- **`serde_json` avec `preserve_order`**, comme le demande la demande ; il change l'ordre
  des clés des schémas (ordre d'insertion), pour `rmcp` et pour les témoins.
- **Entrée-sortie standard** : `rmcp` lit et écrit par `tokio::io::stdin`/`stdout`, qui passent
  par les threads de blocage de `tokio` ; les témoins aussi, pour l'égalité, et comme `rmcp`
  chacun écrit sa réponse en un seul tampon (le plan B y copie sa page : c'est le seul moyen
  de l'écrire en une fois sur cette sortie). La fin d'une réponse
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
0.1.21 (MIT), `serde` 1.0.229 et `serde_json` 1.0.157 (MIT OR Apache-2.0), `stats_alloc`
0.1.10 (MIT) ; pour la liaison, `http` 1.5.0 (MIT OR Apache-2.0), `http-body` 1.1.0,
`http-body-util` 0.1.5, `bytes` 1.12.1 et `tower-service` 0.3.3 (MIT) ; par la partie
commune (`prep-commandes-probe`), `gdt-cpus` 0.2606.1 (MIT OR Apache-2.0) et `nix` 0.32.0
(MIT). Le résultat écrit la licence de chaque paquet nommé.

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Pièges connus

- La machine qui travaille à côté (DEC-103) : les grandes réponses (environ 1,5 Kio par
  outil d'après le catalogue, quelques Mo à 2 000 outils) sont sensibles à la charge ; à
  l'essai, sur une machine chargée, leur queue s'est allongée bien au-delà de la médiane.
- `cursor` somme 21 allers-retours à 2 000 outils (pages de 100) : ses variations s'ajoutent.

## Essai à blanc

Le 2026-11-18, après la correction de l'audit (CO-2), sur la machine de mesure occupée par
d'autres travaux, lancé depuis une session d'agent, sur le commit `b2ed962` de
`lot/P1-audit-commandes`, en Rust 1.100.0, arbre propre, avec les mêmes réglages que l'essai
ci-dessous, `--trial`, résultat hors du dépôt, sorties brutes effacées ensuite (DEC-131). Ce
n'est pas une mesure. Il a montré que chaque série du build qui compte a désormais
`server_reallocations` à côté de `server_allocations`, et que `rules.allocation_growth` et
`rules.call` les publient pour les trois serveurs : des réallocations que le compte n'avait
pas vues jusqu'ici apparaissent, dans les réponses de `tools/call` des trois serveurs et dans
les pages de `serialize` (et de `rmcp` en HTTP) ; et que les règles sortent comme avant. La
machine n'était pas au repos : aucun chiffre n'est une mesure, aucun n'est publié.

Depuis, le code du banc et de son module commun a changé par :
- **le comptage et la règle du bruit** : `6b356df` (une réallocation comptée quelle qu'elle soit,
  ses octets seulement ceux qu'elle ajoute), `eb6f5eb` (les mots d'un verdict de bruit écrits
  d'une seule façon, `Gap::words`), `de77aa6`, `0ebc50c` et `14617a3` (le pas de l'horloge mesuré
  une seule fois, par `bench_runner::clock_step_ns`, comme la moyenne des changements d'un pas,
  et lu par la règle du bruit), `f727f3f` (le module commun : les lancements appariés, deux
  réglages lancés tour à tour, `run_and_merge_paired`, pour `prep-commandes-reveil`) et
  `65ad52b` (le module commun : les lancements appariés, en nombre pair, pour
  `prep-commandes-reveil`) ;
- **le niveau de CPU** (DEC-148) : `05cfd39` (lu sur la machine au lieu de `apple-m2` écrit dans
  le banc, avec le réglage `T3DD_PREP_COMMANDES_CPU`), `d0ff6d8` (le `CpuLevel` de
  `bench/shared/`, l'architecture et les extensions de la sonde contrôlées, jamais à vide),
  `fb60826` (la liste unique `TARGET_FEATURES` de la sonde), `165c2c7` (les extensions de
  `native` et l'écart à son nom) ;
- **le refus d'un niveau donné** : `fb60826` (`native`), `e24158b` (un niveau qui active une
  extension absente de la machine) ;
- **les verdicts typés** : `e24158b` (la comparaison de `rmcp` au plan B lit un `Gap` au lieu de
  mots), `e299945` et `d7bcef5` (les mots écrits par `verdict_words`, puis `named_verdict`,
  mêmes mots) ; `0a372c3` et `7dc7703` ne touchent que les tests.

Ce banc n'a pas de règle à seuil relatif : DEC-130 ne l'a pas changé. Rien n'a été relancé
depuis : d'après le code, les mots publiés sont les mêmes, et l'écart lu sur la machine de mesure
est vide (essai de `prep-commandes-socket` sur `165c2c7`).

Le 2026-11-18, avant cette correction, sur la machine de mesure occupée par d'autres travaux
(compilateurs en marche), lancé depuis une session d'agent, sur le commit `3131ab5` de ce lot (les corrections
de la conformité), en Rust 1.100.0 (DEC-118 ; `result.toolchain` le dit), arbre propre :
`T3DD_PREP_MCP_LISTE_REQUESTS=40 T3DD_PREP_MCP_LISTE_WARMUP=3 T3DD_PREP_MCP_LISTE_RUNS=3
T3DD_PREP_MCP_LISTE_ALLOC_REQUESTS=10 T3DD_BENCH_COOLDOWN_SECONDS=0
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0`, `--trial`, résultat hors de
`bench/resultats/` (les sorties brutes restent dans le dossier brut, ignoré par git). Ce n'est
pas une mesure. Il a montré que les deux builds ont le niveau demandé ; que `rmcp` répond sans
session en `2026-07-28` sur les deux transports, sans initialisation ; que les témoins
acceptent toutes les requêtes du client avec leurs contrôles (`Host`, `POST`, `Accept`,
`Content-Type`) et que leurs réponses sont identiques à celles de `rmcp` pour chaque type de
requête et chaque page du parcours (un écart aurait arrêté le banc) ; que les allocations des
trois serveurs se comptent ; que la règle lit, sur les deux transports, des séries de pages
de 100 outils (une requête pour `page`, 21 pour `cursor`) et compare `rmcp` au plan B par la
règle de bruit, sous les noms `rmcp faster`, `plan B faster` ou `in the noise` ; et que les
coûts de `tools/call` sortent. Avec `RUNS=3`, aucun avertissement d'ordre.

Le 2026-11-17, sur `ffcca39`, en Rust 1.99.1 : avec `RUNS=2`, la commande avait averti que 2
n'est pas un multiple des 3 serveurs ; et un essai `T3DD_PREP_MCP_LISTE_PAGE_SIZE=50`,
`T3DD_PREP_MCP_LISTE_TOOLS=2000`, `T3DD_PREP_MCP_LISTE_KINDS=page,cursor`, `RUNS=3` avait rendu
les quatre cas et la règle `not measured` hors de la taille de page de la demande. Ces deux
essais n'ont pas été refaits en 1.100.0.

La machine n'était pas au repos : aucun chiffre n'est une mesure, aucun n'est publié.
