# core — 3.11 `t3dd_math` : ce dont le moteur a besoin, l'interface commune, ce qu'il y a dessous … 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136) (partie 3/3)
Index : [core.md](001-core-sommaire-et-validation.md)

### 3.12 Le multijoueur par défaut : compositions, rôles d'un même programme, calcul identique (DEC-136)

**La règle.** Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules
du réseau et du serveur, et ne paie alors rien pour eux (DEC-136 et sa précision du
2026-11-18 : « qui peut le plus peut le moins »). Le socle porte trois choses pour cela : les
**compositions** de modules qu'un projet produit, les **rôles** qu'un même programme sait
prendre, et la place exacte de **`math.deterministic`**.

**Trois compositions, un seul code de jeu** (DEC-101 : un programme est un choix de modules, pas
une autre base de code).

| Composition | Hôte (`HostKind`) | Modules | Ce qui n'y est pas |
|-------------|-------------------|---------|--------------------|
| **jeu solo** | `Game` | les modules choisis par le projet, **sans** `net` (P9) ni `server` (P9b) | rien du multijoueur : ni les options `rollback`, `paired-tracks`, `replication` des crates du socle (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15), ni transport ; un seul monde, qui fait foi |
| **jeu en réseau** (rejoindre une partie, en héberger une) | `Game` | les mêmes, plus `net`, qui active ces trois options | — |
| **serveur dédié** (P9b) | `Server` | les seuls modules dont les métadonnées nomment l'hôte `server` (`hosts`, §3.6), plus `net` et `server` | fenêtre, entrées, carte graphique, rendu, son, interface du jeu : leurs modules ne nomment pas `server` |

Ce que P1 en pose : l'hôte `Server` existe déjà (§4) ; chaque design de module dit, dans ses
métadonnées, s'il vit sur un serveur (`hosts`), et l'annuaire porte ces hôtes
(`KnownModule::hosts`, §3.6) ; le contrôle `dev.crate_graph.check` refuse, dans le graphe d'un
programme construit pour l'hôte `server`, un module qui ne le nomme pas (§3.6, ligne ajoutée,
passe LT1, test `server_graph_refuses_client_module`) ; la **marque de construction** (§3.6) dit
en plus si les options `rollback`, `paired-tracks` et `replication` sont là, et
`project.module.check_presence` le rend : c'est la preuve, sur le binaire livré, qu'un jeu solo
n'embarque rien du multijoueur. La commande qui produit le programme serveur d'un projet est à
P9b.

**Le réseau, pris par défaut** (DEC-147, qui ferme la question 13 du §13). Un nouveau projet
prend `net` (P9), pas `server` (P9b), qui ne sert qu'aux projets qui livrent un serveur dédié ;
`project.module.suggest` dit à l'auteur d'un jeu qui n'emploie aucune commande ni aucun type du
réseau qu'il peut retirer `net`. D'ici P9, le module n'existe pas ; la table du §3.2 le nomme,
comme la lumière indirecte d'ici P10.

**Les rôles d'un même programme** (`engine.role`, réglage de la façade, lu au démarrage, posé par
le projet ou par la ligne de commande `--role`). Le rôle décide des pistes que la façade crée ;
il ne change pas le code du jeu. Les noms disent ce que fait la machine du joueur ; ils
remplacent ceux du métier (« listen », « dedicated », « bot »), moins clairs pour l'auteur, et ne
reprennent ni les rôles des pistes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) ni les origines d'une action
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) :

| Rôle | Pistes au démarrage | Il faut | Sans ce qu'il faut |
|------|---------------------|---------|--------------------|
| `solo` (défaut) | une piste `authority` | un programme `Game` ou `Editor` (l'ancien texte `031-l-arret-2-de-core-l7b-le-role-juge-au-demarrage` (archive)) | `engine.role_needs_host {host: "game"}` dans un programme `Server` ou `Tool` |
| `local_pair` | une `authority` et un `mirror`, appariés (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) : le test local à plusieurs, la preuve de l'accord | l'option `paired-tracks` | démarrage refusé : `engine.role_needs_option {option}` |
| `host` (le joueur héberge) | une paire, plus un transport ouvert aux autres joueurs ; DEC-168 : deux ordinateurs jouent ainsi ensemble sans serveur externe, en réseau local ou en connexion directe | le module `net` (P9), qui prend `paired-tracks` : l'option sert donc aussi un jeu livré qui héberge, pas seulement le test | `engine.role_needs_module {module: "net"}`, avec la commande qui l'ajoute |
| `join` (le joueur rejoint une partie distante) | une piste `predicting`, son autorité est distante | `net` (P9) | idem |
| `server` | une piste `authority` par canal, aucun étage de sortie | un programme construit pour l'hôte `Server`, avec `net` et `server` (P9b) | `engine.role_needs_host {host: "server"}` dans un autre programme |
| `scripted_player` | un joueur sans fenêtre qui joue par commandes (DEC-132), branché par `join` | `net` (P9) ; P9b pour en lancer beaucoup | idem |

**Hôte, profil de lancement, rôle.** `HostKind` dit **pour quoi le programme est construit**
(`Game`, `Editor`, `Tool`, `Server`) ; `HostProfile` dit **comment il est lancé** (`Development`,
`ShippedGame`, `Headless`) ; le rôle dit **ce qu'il joue**. Un programme `Server` se lance
toujours en `Headless` et n'admet que le rôle `server` ; un programme `Game` lancé en `Headless`
(la CI, un banc) admet `solo`, `local_pair` et `scripted_player`.

**Comment la façade crée les pistes d'un rôle, sans dépendre des options.** Pour tout rôle qui
joue sur la machine (`solo`, `local_pair`, `host`), la façade crée d'abord la piste principale
**comme en solo** : la première piste créée, donc la même `WorldSeed` (tirée de la graine de
session et du rang de création, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) qu'un monde solo de la même session — l'égalité de
`solo_matches_paired` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12) en dépend. Pour `local_pair`, la piste est créée en pause ;
la façade envoie alors, avant de lancer le conducteur, la commande `frame.pairing.create` (par son
nom, au registre), qui s'exécute au nœud S2 de la première frontière de cette piste : elle lui
adjoint un miroir neuf (rang 1, qui reçoit la graine de l'autorité) et fait du miroir la piste
principale ; aucune piste n'est créée puis retirée. Puis la façade reprend la paire. Si l'option
manque, la commande n'existe pas, et le démarrage est refusé avec `engine.role_needs_option`. La
façade ne nomme ainsi aucun type de l'option, et aucun lot n'attend un lot qui naît après lui (le
test du rôle `local_pair` avec l'option est à `frame-L9`, dans un fichier de test de l'exemple ;
celui des refus à `core-L7`). Les autres rôles passent de même par les commandes de leurs modules
(P9, P9b).

**`math.deterministic` : où il est exigé, ce qu'il garantit, ce qu'il ne garantit pas.** DEC-136
garde le calcul identique d'une machine à l'autre comme **option du projet**, pas comme défaut :
le monde qui fait foi corrige les clients, qui n'ont donc pas à calculer au bit près comme lui.

| Usage | `math.deterministic` exigé ? | Pourquoi |
|-------|:---:|----------|
| jeu solo, serveur qui fait foi et ses clients (le défaut) | non | la correction rattrape les écarts (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) |
| rejeu, tests, accord solo contre pistes appariées, sur **le même binaire et la même plateforme** | non | la même suite d'opérations donne le même résultat sur la même cible (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11) |
| rejouer sur une autre architecture une partie enregistrée ailleurs (un rapport de bug d'un joueur, x86-64, rejoué sur un Mac) | **oui** | sinon les fonctions transcendantes et la fusion multiplication-addition diffèrent au dernier bit |
| jeu entre pairs sans serveur qui fait foi (marche liée ou retour en arrière entre pairs : combat, stratégie), si un projet le choisit (P9) | **oui** | chacun calcule la vérité ; un bit d'écart est une partie différente |
| comparer au bit près, entre deux architectures, les empreintes d'un client et du serveur (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17) | **oui** | sans l'option, P9 compare avec une tolérance, ou seulement sur la même famille de machines |

Ce que l'option **garantit**, pour tout ce qui passe par `t3dd_math` : les fonctions
transcendantes (sinus, cosinus, tangente, arc sinus, arc cosinus, arc tangente et `atan2`,
exponentielle, logarithme, puissance…) par une implémentation portable, **la crate `libm`**
(l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive) ; la voie `libm` de §3.11.1, ligne « mêmes résultats d'une machine à l'autre »),
jamais celle du système : glam la prend par son option `libm` (qui tire `libm` sans ses options,
donc sans le chemin propre à une architecture), et `t3dd_math` l'appelle en direct pour ses
fonctions à lui. Ses seules routines propres à une architecture (`sqrt`, `fma`, `rint`) rendent
le résultat exact de la norme IEEE 754, le même que la voie logicielle ; la clé du workspace la
prend sans options de toute façon. **Précision publiée** : le test
`deterministic_transcendentals_error_published` mesure, fonction par fonction, l'écart le plus
grand en unités du dernier chiffre (ulp) contre une référence calculée en `f64` puis arrondie,
sur le jeu d'entrées de `deterministic_values_match_fixture` et un balayage régulier de chaque
domaine ; seuil : 1 ulp pour les fonctions `f32` ; une fonction au-delà est publiée et revient
par amendement. Les versions écrites par `core-L2` avant cet amendement (sin, cos, exp, ln,
atan, asin, acos, atan2, tan, pow, de 1 à 3 ulp) sont retirées : moins précises, et une surface
de calcul à prouver seuls (§11). Aucune fusion multiplication-addition implicite (une seule opération arrondie deux
fois, partout) ; un ordre fixe dans les réductions des séries (`lanes`), indépendant de la
largeur des registres. **Seconde passe (T-CPU-13, DEC-154)** : la largeur des lots est fixée à
la compilation, la même sur toutes les cibles (quatre `f32`, deux `f64`), jamais « la plus large
disponible » ; le `mul_add` de `wide`, qui arrondit une fois avec une instruction fusionnée et
deux fois sans (documentation de `wide`, `f32x8::mul_add`), est interdit sous l'option et remplacé par une
multiplication puis une addition ; un choix du jeu d'instructions à l'exécution (si
`fearless_simd` est adopté, T-CPU-12) ne bascule jamais, sous l'option, entre un chemin avec et
un chemin sans fusion. Un test de la crate refuse, sous l'option, tout appel à `mul_add` des
séries (lecture du texte, comme `dev.math_api.check`). **Ce qui le prouve** : un test (`deterministic_values_match_fixture`) compare
à des valeurs figées dans le dépôt les résultats d'un jeu d'entrées choisies (bornes,
sous-normaux, grands arguments des fonctions trigonométriques), au bit près ; la CI le joue sur les
trois systèmes, donc en x86-64 et en aarch64. wasm32 est conçu sans être prouvé en P1 : le même
test entre dans la sortie web à P8b (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`). Ce qu'elle **ne garantit pas** : l'ordre
d'une réduction écrite par le jeu (une somme sur des lignes passe par `ReduceInOrder` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
§3.8, qui la fixe) ; le parcours d'une table de hachage (aucune donnée du monde ne se calcule en
parcourant une `FastMap`, ce que la relecture vérifie) ; les bibliothèques tierces (la physique,
P5, dit ce que Jolt garantit) ; la carte graphique. Les empreintes ramènent toujours les NaN à un
seul motif (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17), avec ou sans l'option. Son coût se mesure par `bench/maths-enveloppe`
avec l'option allumée `[à mesurer : bench/maths-enveloppe, option deterministic]`.

**Des joueurs, et plusieurs mondes, dès le socle.** `PlayerId` (32 bits) vit dans `t3dd_base`,
avec deux valeurs réservées, `PlayerId::WORLD` (une commande envoyée par un système) et
`PlayerId::FIRST_LOCAL` (0, le joueur d'un jeu solo) ; les commandes de jeu en portent un
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16). Rien dans le socle ne suppose un seul monde ni un seul joueur : les
compteurs du processus (`WorldId`, sources d'identifiants) sont des identifiants, jamais un état
de jeu ; la graine d'un monde se tire de la graine de session et de son rang de création
(`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17), donc la même au rejeu. La fonction à compteur que `Random` emploie (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
§3.17) est une des « suites à graine » de `t3dd_math` (§3.8).

**Le serveur sans fenêtre, dès P1.** Un hôte `Headless` tourne déjà sans fenêtre (`T-PIL-2`),
son journal se lit par commande (`journal.read`, §3.5) et il s'arrête dans l'ordre par
`engine.stop` (§9). Ce que P9b ajoute, et pourquoi pas ici : le programme serveur et sa
commande de construction, la sortie de son journal dans un format que lit un orchestrateur, et
l'arrêt avec délai sur un signal du système — ils n'ont de sens qu'avec un programme déployé.

