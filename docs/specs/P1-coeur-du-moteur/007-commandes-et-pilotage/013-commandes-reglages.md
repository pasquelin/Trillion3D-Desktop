# commandes — 9. Surface de commande … Dans l'éditeur (partie 2/5)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 9.4 Réglages

Déclarés par le mécanisme de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3, dans sa forme finale (tour d'accord, point
8), **mais pas tous par leur crate**. `t3dd_settings` dépend de `t3dd_command` : le registre
de commandes ne peut donc pas déclarer ses réglages lui-même. Qui déclare quoi :

| Réglages | Déclarés par | Comment la valeur arrive |
|----------|--------------|--------------------------|
| ceux de `t3dd_command` : domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist` | **la façade** (`t3dd_engine`, lot `core-L7`), dans un ensemble à elle, `CommandCoreSettings`, à côté d'`EngineCoreSettings` qu'elle déclare pour les crates de couche 0 (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.3, « Qui peut déclarer » ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7). Les noms restent ceux de leur domaine | une structure de valeurs ordinaires, `CommandSettingsValues` (§4), définie dans `t3dd_command`, **sans dépendance vers `t3dd_settings`** : passée à la construction du registre (`RegistryBuilder::new`), puis à chaque version, par le même chemin que les valeurs des crates de couche 0 (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §13, « Attendu de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` », point 2 : « valeurs passées … au démarrage et à chaque version ») : la façade appelle `Registry::apply_settings` depuis son `settings_changed`, au point de service (nœud S3 du lot de service), avec les seuls champs changés (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.7, étape 2, et §9, « Les réglages de `t3dd_command` »). Les trois réglages de portée `track` (`command.boundary_budget_permille`, `command.busy_retry_permille`, `command.undo_wait_permille`) arrivent à chaque frontière dans `BoundaryInput::budget`, lus par le nœud 1 dans la dernière version appliquée au monde de la piste ; au nœud 1, l'application d'une nouvelle version (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, étape 1c) vient après `apply_surface_writes` : une version appliquée au pas k règle le budget à la frontière du pas k+1 (même règle que le test `settings_applied_next_boundary`) |
| ceux du module `link` (domaine `link`) | `t3dd_link` lui-même : couche 5, il peut dépendre de `t3dd_settings` | `settings_changed` de son module (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, nœud S3) ; les réglages à chaud passent à la boucle du lien par des mots atomiques, sans verrou ni allocation, et rien ne sonne quand aucun ne change ; ceux du rallumage attendent la préparation suivante |
| ceux de l'outil `t3dd` (domaines `http`, `mcp`, `utcp`, `cli`) | l'outil, qui lie `t3dd_settings` avec ses propres sources | dans l'outil, hors de tout hôte |

La prise d'effet de chaque réglage reste celle de la table : `next_boundary` veut dire que la
valeur passée par `apply_settings` vaut à la frontière suivante ; `reload(resource(…))`, que
la ressource reprend la valeur à sa prochaine création. C-9 voit ces réglages comme les
autres : `settings_coverage` et `every_setting_states_machine_dependence` parcourent les
ensembles de la façade (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §12).

« Défaut » donne la valeur, puis `machine = none` (la bonne valeur ne dépend pas de la
machine, DEC-105) ou un défaut `derived(fonction, reads = [faits])` ; puis l'origine.
« Portée » donne la portée du réglage (`global`, ou `track` : une valeur par monde), les
**sources** où une valeur peut être posée (défaut, projet, plateforme, scène, utilisateur,
session) et l'**écrivain** (`author` ou `player`). « Prise d'effet » emploie ses mots
(`next_boundary`, `reload(<cible>)` avec sa raison). Les sources de l'outil `t3dd` sont
les siennes (défaut, utilisateur, session). **Aucun réglage de ce design ne
dépend du matériel** ni de la cadence des pas : le budget de la frontière et le délai
conseillé de `busy` sont des fractions du pas, qui suivent `frame.sim.rate_hz` (120 pas par
seconde par défaut dans un nouveau jeu, DEC-116), les trois dossiers par défaut sont des faits du système d'exploitation,
pas du matériel ; les durées en millisecondes sont des durées de personne ou de client
(une confirmation, un geste, un client qui ne lit plus), pas des budgets de calcul ; seuls
les quatre réglages `command.play.*` (DEC-136, §3.16) sont `simulation` : refuser ou retarder
une action de jeu change la partie, donc au rejeu leur valeur vient du relevé, et chez un
client elle vient du monde qui fait foi (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17).

**Règles des réglages de `t3dd_command` et `t3dd_mcp`.**
- `t3dd_command` est sous `t3dd_settings` : les défauts et bornes de `CommandSettingsValues` et du module `bounds` restent des constantes publiques de la crate, chacune avec la phrase `Setting default (<clé>):` ou `Setting bound (<clé>):` ; `CommandCoreSettings` les nomme dans ses attributs. Les bornes des `command.play.*` sont écrites une fois, en constantes `Setting bound`, dans `play.rs`. Une borne d'argument de commande est une constante nommée et commentée, `Fixed (format)`. Toute autre constante porte `Fixed (<sorte>):` (`math`, `format`, `standard`, `structure`). Les unités viennent de `t3dd_base` (`MIB`, `GIB`, `NS_PER_MS`, `MS_PER_SECOND`, `PERMILLE`).
- **Aucune valeur n'est ramenée en silence.** Une valeur arrive contrôlée par le registre. Les constructeurs ouverts au code sans registre (`RegistryBuilder::new` ou son gel, `PlayerTable::new`, `open_track`, `create_locked`) refusent une valeur hors plage par un `Result` qui cite la plage lue des constantes `Setting bound`. Un hôte dont `HostFacts::steps_per_second` vaut 0 est refusé à la construction. `PlayLimits::with_rules` prend un `NonZeroU32`. Une capacité se convertit une fois en un type qui exclut zéro, à la porte qui juge sa plage. « Au moins un poids non nul » de `command.search.field_weights` est jugé avec les plages, par la même fonction aux deux portes.
- **Chemins réglables** : les trois chemins sont contrôlés au gel ; un chemin trop long ou qui n'est pas de l'UTF-8 est refusé avec sa clé et la longueur la plus grande, sans laisser sa cellule vide. Un format s'écrit une fois : l'écriture et la comparaison lisent les mêmes constantes.
- **Profondeur des types** : une seule constante, 32 (`Fixed (format)`), lue par le rédacteur de schémas et par la recherche d'un chemin. Une commande `input` dont les arguments la dépassent est refusée à l'inscription.
- Le texte d'origine d'un réglage ne répète pas une borne que la déclaration porte déjà : `setting.describe` les publie côte à côte.
- `command.busy_retry_permille` est lu (§5). `persist.lock_attempts` arrive par l'appel qui verrouille : `StorageBackend::create_locked(path, attempts: u32)`, qui refuse un nombre hors plage ; le registre le lit au moment du verrou.
- `command.max_waiting_calls` borne la table des appels en attente par source (une source par connexion) ; `t3dd_link` ne déclare pas de réglage pour cela.
- **`t3dd_mcp` déclare `mcp.*` lui-même** : `McpSettings` dérive `Settings`, défauts et bornes dans les attributs, y compris `mcp.exposure`, `mcp.text_mirror` et `mcp.domains`. `t3dd_utcp` déclare `utcp.templates`, `utcp.cli.program` et `utcp.cli.inherited_variables`. `mcp.max_message_bytes` a sa propre valeur (64 Mio : le plus long message qu'un client d'agent envoie, les deux transports compris). `mcp.pipe_bytes` et `mcp.pending_lines` sont des tailles de réserve, pas un trait de la machine.
- **Listes bornées** : `mcp.grants` et `mcp.confirm_classes` par le nombre de leurs choix (`GrantedScope`, `ConfirmedClass` ; un test sur `Effect::ALL` tient la correspondance dans les deux sens) ; `mcp.pinned` par 256 noms (la liste part entière à chaque `tools/list`) ; `mcp.domains` par 64 noms (le catalogue en compte une trentaine). Chaque nom suit la grammaire du §9.3.
- **Prise d'effet de `mcp.*`** : le serveur lit `mcp.*` à son démarrage. Les réglages que le serveur peut reprendre sans fermer une session ouverte passent à chaud par `McpServer::apply_settings` ; les autres sont `reload(host)`, avec leur raison. `mcp.grants` et `mcp.confirm_classes` restent `reload(host)` : la porte applique les droits de la source donnés à l'ouverture de la connexion. L'hôte poste la copie neuve dans la boîte `SettingsInbox` (`McpServer::settings_inbox()`) ; le serveur lit un mot atomique à chaque requête qui dépend d'un réglage `mcp.*` ou du catalogue, et applique la copie quand ce mot a changé. Deux copies postées entre deux requêtes : la dernière l'emporte. Qui sert MCP (l'hôte de réglages, l'outil `t3dd`) poste dans la boîte les copies de son registre. Un `mcp.list_ttl_ms` posté marque les pages périmées ; la requête suivante les refait hors du verrou du serveur, une seule fois pour plusieurs requêtes simultanées.
- Le curseur d'une page porte le numéro de construction des pages : un curseur d'une construction d'avant est refusé au lieu de rendre une page d'une autre liste.
- **Prise d'effet de `command.inbound_capacity`** : une piste la prend à sa première ouverture ; une piste rouverte garde sa file ; une valeur neuve vaut pour toutes au redémarrage de l'hôte. `command.max_waiting_calls` : immédiat.
- **`session.calls_capacity = 0` veut dire « aucun relevé »** : aucun anneau, ni par piste ni global ; `calls.list` rend zéro appel et `session.export_script` un script sans appel. La capacité d'un anneau ne se relève jamais de 0 à 1 en silence.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Journal, console et rapports de panne

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Langage par défaut** | choisir commande ou script dans la ligne de saisie | commande | personne | oui | tout | (issue 336) |
| **Commandes propres au projet** | déclarer des réglages de débogage dans un tableau | aucun | projet | oui | tout | (issue 336) |

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Serveur pour une IA** | allumer le serveur et son départ automatique | éteint | personne | oui | `mcp.*` règle le serveur ; pas de départ automatique | spec 231, 007 (issue 339) |
| **Port et adresse du serveur pour une IA** `http.port` | choisir le port et le chemin, sur cette machine seulement | libre, choisi seul | personne | oui | réglage de l'outil du terminal, absent de l'éditeur ; aucun choix de chemin | spec 231, 007 (issue 339) |
| **Outils permis à une IA** `mcp.grants` `mcp.domains` | permettre ou bloquer chaque outil et chaque savoir-faire | lecture seule | personne, projet | oui | permet des classes, pas chaque outil ; il manque la portée projet | spec 234 ; voir demande 263 (issue 339) |
| **Contenus interdits à une IA** | bloquer des sortes d'objets et des propriétés | aucun | projet | oui | code présent selon l'issue ; tout le réglage : pas de filtre par sorte d'objet | spec 234 (issue 339) |
| **Consignes données à l'IA** | écrire les consignes de la personne et du projet | vides | personne, projet | oui | tout | (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Commandes jouées au départ** | exécuter des commandes après l'ouverture | aucune | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas de commande jouée au départ | spec 007 (issue 340) |
| **Départ avec une IA** | allumer le serveur pour une IA et choisir son port | éteint | personne | non : lu au lancement | comme « Serveur pour une IA » | spec 231 (issue 340) |
| **Pilotage par le réseau** | allumer le pilotage distant et choisir ses ports | éteint | personne | non : lu au lancement | `http.enable` et `http.port` ; pas de départ automatique | spec 232 (issue 340) |

### Réseau et sécurité

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Serveur web intégré** | choisir adresse, port et nombre de connexions | éteint | projet | oui | `http.port` et `http.max_connections` ; adresse fixe (cette machine), pas montré dans l'éditeur | spec 231 (issue 353) |
| **Pilotage par une page web** | choisir ports et départ automatique | éteint | personne | oui | comme « Serveur web intégré » | spec 232 (issue 353) |

### Plateau virtuel, diffusion et pilotage

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Pilotage à distance permis** `http.allowed_origins` | choisir adresses, machines et mots de passe | éteint | projet, personne | oui | le serveur écoute sur cette machine seulement et demande un jeton ; ni adresses, ni machines, ni mots de passe au choix | spec 232 (issue 363) |
| **Fonctions permises à distance** `mcp.grants` | permettre une liste de commandes, jamais tout | lecture seule | projet | oui | permet des classes, pas une liste de commandes ; `link.grants` sert la liaison locale et garde son défaut ; DEC-216 garde « lecture seule » ; l'issue 363 demandait « aucune » | spec 234 (issue 363) |
| **Panneau de pilotage** | choisir mode, colonnes, avis et largeur | propriétés | personne | oui | tout | (issue 363) |
| **Commandes d'une table de réglage** | choisir l'appareil et les serveurs de messages | aucun | personne | oui | tout | (issue 363) |
