# ecs — 9. Surface de commande … Dans l'éditeur
Index : [ecs.md](001-ecs-sommaire-et-validation.md)

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3 ; domaines du socle `entity`, `component`,
`world`, `system`. Classe d'effet selon `commandes.md` §3.4 : ces commandes agissent sur le
**monde vivant** (`control`) ou le lisent (`observe`) ; modifier le document passe par
`scene.*` (§3.16). Toutes s'appliquent à la frontière de commandes et rendent l'enveloppe
`t3dd.result.v1`. Une référence d'entité s'écrit comme `commandes.md` le prévoit
(`ObjectRef` : identifiant stable, chemin de document résolu par `scene.md`, ou handle de
session `17v3`) ; un handle périmé rend `stale_reference`, jamais une autre entité.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `entity.create` | `components` (liste `{type, value?}`, valeur par défaut du type si absente), `parent?`, `count?` (1 par défaut), `dry_run` | handles créés (et identité stable si demandée), archétype | `control` : crée au point d'application de la frontière | non | `entity.created` |
| `entity.destroy` | `entities`, `recursive?` (enfants compris), `dry_run` | entités détruites, enfants détachés ou détruits | `control` | non (monde vivant : la scène, elle, n'est pas touchée) | `entity.destroyed` |
| `entity.get` | `entity`, `types?` | tous les composants (ou ceux demandés), chacun par la réflexion ; archétype ; identités ; commutateurs | `observe` | non | — |
| `entity.list` | `with?`, `without?`, `changed_since?` (version), `enabled?`, `limit`, `cursor` | page d'entités qui correspondent, avec le nombre total | `observe` | non | — |
| `entity.search` | `stable_id?`, `name?`, `net_id?` | entités trouvées | `observe` | non | — |
| `entity.set_parent` | `entity`, `parent` (ou rien pour détacher), `position?` (rang parmi les enfants), `keep_global?` | lien posé, placement local recalculé si `keep_global` | `control` | non | `entity.reparented` |
| `component.get` | `entity`, `type`, `field?` (chemin) | valeur, ou valeur du champ | `observe` | non | — |
| `component.set` | `entity`, `type`, `value` ou `field` + `value`, `dry_run` | valeur effective relue après application ; bornes de la réflexion vérifiées (`invalid_arguments` avec le champ et la plage) | `control` | non | — |
| `component.add` | `entity`, `type`, `value?`, `dry_run` | archétype de destination | `control` | non | — |
| `component.remove` | `entity`, `type`, `dry_run` | archétype de destination ; valeur retirée | `control` | non | — |
| `component.enable` / `component.disable` | `entity` ou `with` (filtre), `type` (commutateur), `dry_run` | nombre de lignes basculées | `control` | non | — |
| `component.list` | `module?` | types déclarés : nom stable, module, stockage, marquage, rôle, commutateur, réplication, version | `observe` | non | — |
| `component.describe` | `type` | descripteur complet de la réflexion (champs, genres, bornes, unités, défaut, version, alias ; textes si le build les a) | `observe` | non | — |
| `world.status` | — | entités vivantes, réservées ; archétypes ; blocs ; octets par étiquette ; version courante ; plus haut niveau des tampons ; **compteurs** : groupes de chargement trop gros (`oversized_groups`), lignes cisaillées publiées par décomposition (`sheared_rows`), identités refusées (`identities_refused`), trous du journal de structure vus par un lecteur (`log_gaps`), pertes d'événements (somme, le détail par `world.event.list`) ; possessions partagées du stockage tenues par des nœuds (`storage_shares`, §3.9) et liaison ouverte (`storage_binding_open`) | `observe` | non | — |
| `world.event.list` | `module?`, `cursor?` | types d'événements : nom stable, module, taille, pas gardés, longueur de chaque file, lecteurs (systèmes) et leurs pertes | `observe` | non | — |
| `world.event.read` | `type`, `cursor?` (rendu par l'appel précédent), `limit` | événements gardés après le curseur, chacun par la réflexion, avec son pas et son rang ; curseur suivant ; nombre perdus depuis le curseur | `observe` | non | — |
| `world.event.add` | `type`, `value`, `dry_run` | rang de l'événement dans la file du pas ; valeur effective, bornes vérifiées | `control` | non | — |
| `world.archetype.list` | `cursor?` | archétypes : types, lignes, blocs, lignes par bloc | `observe` | non | — |
| `world.change.list` | `after` (version), `kinds?`, `types?`, `limit` | enregistrements du journal de structure, trous signalés | `observe` | non | — |
| `world.get_fingerprint` | `form` (`layout` ou `content`) ; depuis DEC-136 : `by_component?` et `components?` (filtre), `keys?` (`layout` ou `identity`, §3.17) | empreinte, nombre d'entités couvertes ; par composant : `(nom stable, empreinte)` | `observe` | non | — |
| `world.hierarchy.status` (amendement 53 point 6) | — | arbres, nœuds, profondeur la plus grande, pages de la table de la hiérarchie ; depuis la création du monde : applications qui ont changé la table, exécutions de la propagation et forme de chacune (`dirty_tree_runs`, `level_runs`), nœuds et entités seules calculés, lignes de `GlobalPlacement` écrites, lignes marquées, passes par profondeurs planifiées, parents lus, cases déplacées et lignes écrites par le gardien, liens refusés (`HierarchyStatus`, `world.hierarchy_status_result`) ; sur le monde comme sur une part | `observe` | non | — |
| `world.rollback.status` (option `rollback`) | — | fenêtre, plancher et sa raison (fenêtre, borne de mémoire, dernier lot de création : codes `ecs.rollback_too_old`, `ecs.rollback_before_load`), pas le plus récent, octets de l'ombre et des segments, retours faits, profondeur et durée du dernier, segments rendus par la borne | `observe` | non | — |
| `world.resource.list` | `module?` | ressources : type, module, version | `observe` | non | — |
| `world.resource.get` | `type`, `field?` | valeur par la réflexion | `observe` | non | — |
| `world.resource.set` | `type`, `value` ou `field` + `value`, `dry_run` | valeur effective | `control` | non | — |
| `system.list` | `module?`, `phase?` | systèmes : module, phase, accès, politique, état (allumé, éteint), dernière version, exécutions, sauts, temps cumulé ; depuis DEC-136 : `predicted`, `authority_only` (absent du graphe d'un monde en `remote`, §3.17) | `observe` | non | — |
| `system.describe` | `name` | déclaration complète, contraintes d'ordre, conflits avec les autres systèmes de sa phase | `observe` | non | — |
| `system.enable` / `system.disable` | `name`, `dry_run` | état effectif ; les systèmes qui dépendaient de son ordre | `control` | non | `system.enabled`, `system.disabled` |
| `entity.destroy`, `component.add`, `component.remove` : **forme par filtre** (seconde passe, §3.19) | en plus de `entities` ou `entity` : `with`, `without` (et pour `component.add`, la même `value` pour toutes) ; `limit?` pour l'essai à blanc | nombre d'entités touchées ; par archétype, le chemin pris (blocs entiers ou lignes) | `control` ; une opération en masse, appliquée au point de la frontière | non | `entity.destroyed` (une liste par frontière) |
| `entity.relation.add` / `entity.relation.remove` (§3.18) | `type` (un type de lien), `source`, `target`, `payload?`, `dry_run` | paire posée ou retirée ; pour `targets = "one"`, la paire remplacée | `control` | non | `entity.related`, `entity.unrelated` (une liste par frontière) |
| `entity.relation.list` | `entity`, `side` (`source` ou `target`), `type?`, `cursor?`, `limit` | paires : type, autre entité, charge par la réflexion ; la hiérarchie comprise, en lecture, comme `spatial.parent` | `observe` | non | — |
| `entity.move` (§3.19) | `entities` ou `with` + `without`, `from_track`, `to_track`, `mode` (`move`, `copy`), `follow?` (types de lien), `dry_run` | entités arrivées et leurs nouveaux handles, identités gardées, références pendantes et types absents comptés | `control`, portée `global` (nœud S2 du lot de service, les deux mondes prêtés) ; refusée vers ou depuis une paire en marche (`world.pair_running`) | non | `entity.moved {from, to, count}` |
| `world.rollback.photo.create` / `world.rollback.photo.list` / `world.rollback.photo.remove` (option `rollback`, §3.17.2) | `track?` ; `photo` pour `remove` | photo complète prise (pas, octets) ; photos gardées ; place rendue | `control` / `observe` / `control` | non | — |
| `world.rollback.photo.restore` (option `rollback`) | `photo`, `track?`, `dry_run` | pas remis, lignes remises, handles gardés ; refusée sur un monde qui fait foi d'une paire en marche | `control` | non | `world.rolled_back` |
| (réservé, troisième passe) `world.cell.*`, `world.source.*`, `world.layer.*`, `world.seed.*`, `world.delta.*` | — | sous-domaines du domaine `world` cédés au module `world` de P6 (`commandes.md` §3.18.1) ; P1 n'en déclare aucune | — | — | — |

Le graphe d'ordonnancement d'une frame se lit par `task.graph.get` (`ordonnanceur.md`) ;
les phases par les commandes de `frame.md`.

Sujets d'événements de ce design : `entity.created`, `entity.destroyed`, `entity.reparented`
(regroupés par point d'application : une liste par frontière, pas un événement par entité),
`component.changed` (sur abonnement explicite, par type : la tâche de service ne lit les
marques de ce type que s'il a un abonné), `system.enabled`, `system.disabled`,
`world.identity_refused` (entité, entité qui tient déjà l'identité, système auteur ; §3.3) ;
sous l'option `rollback`, `world.rolled_back {from, to, changes}` (§3.17).
Les verbes `list`, `read`, `add` sont dans la liste fermée de `commandes.md` §9.3 (`add` :
« appartenance à une collection », ici la file du pas) ; aucun verbe n'est demandé en plus. Sans abonné,
aucun ne coûte rien (`commandes.md` §3.7.3).

Ce qui ne peut pas être exposé : rien. Le stockage d'un type (dense ou par clé), son
marquage et son rôle sont des choix de compilation : ils se **lisent** par
`component.describe`.

**Texte non fiable, nombres de 64 bits** (seconde passe, DEC-152, T-PIL-5, T-PIL-8). Les valeurs
que rendent `entity.get`, `component.get`, `world.resource.get` et `world.event.read` sont lues
dans le monde par la réflexion : tout texte qui s'y trouve (un `Name`, un champ de texte d'un
composant) vient de données d'auteur, d'un document ou d'un joueur, et le rédacteur de schémas le
marque `untrusted` (`commandes.md` §3.9.4) ; aucune description de ces commandes n'en contient. Les
entiers de 64 bits dont la plage dépasse 2⁵³ (versions du monde, identités réseau, graines, octets)
circulent en texte décimal selon la règle de `commandes.md` §3.3.1. Le verbe `move` est ajouté à
la liste de `commandes.md` §9.3 pour `entity.move` ; les autres verbes ci-dessus y sont déjà.

**Codes d'erreur ajoutés par la troisième passe** (domaine `ecs`, forme de `commandes.md` §3.5.3) :
`ecs.cell_key_out_of_range` (une coordonnée ou un niveau hors des bits de la `CellKey`, §3.22.1 ; avec
la coordonnée et sa borne), `ecs.rollback_cell_unavailable` (un retour en arrière qui demanderait une
cellule que le service ne peut plus redonner, §3.22.2 ; avec la cellule et sa version),
`ecs.ui_type_predicted` (compilation refusée d'un type d'interface déclaré `predicted`, §3.22.3).

### Réglages

Déclarés par le mécanisme de `reglages.md` (§3.3) : chaque réglage dit s'il dépend du matériel
(tour d'accord, point 8). **Machine** : `none` — la bonne valeur ne dépend pas de la machine, avec
la raison — ou `derived(fonction, reads = [faits])`, une règle sur les faits lus (DEC-105), qui
accepte `auto` dans toute source. Aucun budget n'est une durée fixe : il est en fraction du pas.
Les réglages `none` dont le défaut sort d'une mesure sur la machine de mesure sont marqués
« à mesurer » : C-9 les liste à part, et la raison écrite ici dit pourquoi le résultat vaut sur
une autre machine.

**Les marques `to_measure`, « à mesurer » et `[à mesurer : …]` se lisent « à trancher par la
mesure »** (préparation de la validation, DEC-223) : la valeur écrite est le défaut que le code prend
en attendant ; le banc nommé tranche après la validation ; la règle est DEC-103 et DEC-130 (l'option
plus rapide au-delà du bruit l'emporte, sans seuil relatif ; dans le bruit, le défaut reste), sauf là
où la ligne nomme un budget absolu ; changer d'option est un changement de valeur, par amendement.
Les points qui pèsent plus qu'une valeur sont repris au §13 (« Points à trancher par la mesure »).

| Réglage | Type | Défaut, et d'où il vient | Machine | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|---------|--------|-------|--------|:---:|----------------------------|
| `ecs.chunk.target_bytes` | entier | la règle de §3.5 : plus grande puissance de deux sous `l1_fraction` × le plus petit cache L1 de données des niveaux qui portent des workers de frame, bornée entre une page et 1 Mio ; 64 Kio sur la machine de mesure, 16 Kio avec un cache de 32 Kio | `derived(chunk_target_bytes, reads = ["cpu.levels", "memory.page_bytes"])` | 1 page à 1 Mio | octets | moteur, projet | archétypes créés ensuite | — |
| `ecs.chunk.l1_fraction` | réel | 0,5, par repli : `prep-ecs` Q-ECS2 (`bench/resultats/P1/prep-ecs.json`, B1) n'a lu aucun écart hors du bruit entre 1/8 et 2, machine pas au repos ; `to_measure` (second tour de `prep-ecs`, B1 ; question 7) | `none` : une part du cache, pas une taille ; elle laisse la place aux autres colonnes et à la pile du système dans **ce** cache, quelle que soit sa taille | 0,125 à 4 | fraction du cache L1 | moteur | archétypes créés ensuite | — |
| `ecs.chunk.min_rows` | entier | 64 : un bloc contient au moins un mot entier de 64 bits de commutateurs, que le parcours des suites allumées lit d'un coup (§3.6) ; et l'en-tête de 40 octets y pèse environ 2 % pour des lignes de 32 octets (40 / 2 048), moins de 1 % dès 128 lignes | `none` : un rapport de tailles de format | 1 à 65 536 | lignes | moteur | archétypes créés ensuite | — |
| `ecs.chunk.max_rows` | entier | 16 384 : au-delà, un bloc d'un archétype aux composants minuscules devient une unité de travail trop grosse pour se partager | `none` : une borne en lignes, que la règle d'octets ci-dessus atteint rarement | 64 à 1 048 576 | lignes | moteur | archétypes créés ensuite | — |
| `ecs.chunk.spare_per_column` | entier | 1 : une population qui oscille autour d'une frontière de bloc n'alloue rien ; les blocs vidés au-delà ne sont rendus qu'à l'étape `trim` (§3.5, §6.2). Le témoin du banc préparatoire, qui les rendait tout de suite, allouait en régime établi (A5 : 235 à 240 allocations par passe de 100 000 créations et destructions ; A4 : 0 à 2 340 par passe selon la taille ; comptes exacts, indépendants de la charge) : c'est ce que la règle de `trim` évite, et ce que vérifie C-2 | `none` : un compte de blocs | 0 à 64 | blocs | moteur, projet | immédiat | — |
| `ecs.change.default_tracking` | choix : `rows`, `chunks` | `chunks`, `measure: bench/resultats/P1/prep-ecs.json` (Q-ECS3, partie 2 : l'écriture ligne par ligne coûte 3,11 fois l'écriture sans marques à 10 % de lignes changées, au-delà du bruit, pour un seuil de 1,10 ; réponse (b) de la question 3, DEC-108) ; sans effet sur un type `replicated` ou `authored` ni sur les types spatiaux, suivis par ligne d'office (§3.6) | `none` : ce que voient les lecteurs en aval ne dépend pas de la machine | — | — | projet | build (la déclaration d'un type) | — |
| `ecs.apply.batch_budget_fraction` | réel | pour les lots d'origine `Service` seulement (§3.8) : 0,125 de la durée nominale du pas que donne `frame.md` (à 120 pas par seconde, le défaut d'un nouveau jeu (DEC-116), environ 1 ms ; à 60, environ 2 ms ; à 240, environ 0,5 ms), à mesurer avec `scene.md` | `none` : une fraction du pas | 0,01 à 1 | fraction du pas | projet, scène | immédiat | — |
| `ecs.apply.world_batch_rows_per_step` | entier | 16 384 lignes ; `reasoning:` une borne qui ne dépend que du monde, avec sa voisine en octets (la plus petite s'applique), pour qu'un lot du jeu se coupe aux mêmes pas sur toute machine, dans une paire et dans une rafale (§3.8) ; hypothèse, non mesurée : à quelques nanosecondes par ligne déplacée par tranches, 16 384 lignes tiendraient sous le huitième d'un pas à 120 pas par seconde, avec de la marge ; ce n'est **pas** une valeur de la machine (DEC-148) : une machine plus lente garde la même valeur, un jeu qui crée de grosses vagues la règle ; `to_measure: bench/ecs-structure` ; **`simulation`** | `none` : une propriété du jeu | 1 à 1 048 576 | lignes par pas | piste (`track`) ; projet, scène | `next_boundary` | — |
| `ecs.apply.world_batch_bytes_per_step` | entier | 2 Mio ; `reasoning:` le compte de lignes ne borne pas un pas quand les lignes sont lourdes (à 200 ns par ligne, 16 384 lignes font 3,3 ms, 40 % d'un pas à 120 pas par seconde) ; une borne en octets copiés (lignes × taille des types du lot, connue sans la machine) les borne aussi ; hypothèse, non mesurée : 2 Mio déplacés par tranches tiennent sous le huitième d'un pas à 120 pas par seconde ; ce n'est pas une valeur de la machine (DEC-148) ; `to_measure: bench/ecs-structure` (lignes de 16 octets à plusieurs centaines) ; **`simulation`** | `none` : une propriété du jeu | 4 Kio à 1 Gio | octets par pas | piste (`track`) ; projet, scène | `next_boundary` | — |
| `ecs.log.max_bytes` | entier | règle : 1/1 024 de la mémoire permise au processus, bornée entre 1 Mio et 256 Mio (16 Mio pour 16 Gio permis, soit un million d'enregistrements) ; la part qu'un historique peut prendre sans peser sur le jeu, et assez pour garder cinq pas du banc `bench/ecs-structure` (200 000 enregistrements, 3,2 Mio par pas) sur une machine de 16 Gio ; le pas en cours n'est jamais coupé (§3.6) | `derived(log_max_bytes, reads = ["memory.allowed_bytes"])` | 1 Mio à 4 Gio | octets | moteur, projet | immédiat | — |
| `ecs.log.retained_ticks` | entier ou `auto` | `auto` = 2 × `frame.sim.max_backlog_ticks` : un lecteur hors du pas (la scène au lot de service, `world.change.list`) passe au moins une fois par lot, un lot ne joue jamais plus de `max_backlog_ticks` pas, et la marge double couvre un lot en retard ; P9 y ajoutera sa fenêtre d'acquittement. Borné par `ecs.log.max_bytes`. **À 120 pas par seconde** (défaut d'un nouveau jeu, DEC-116), `max_backlog_ticks` = `auto` vaut 16 pas (`frame.md` §9), donc **32 pas retenus** (16 à 60) : la même durée qu'avant, environ 267 ms, en deux fois plus de segments. Effet sur le plafond `ecs.log.max_bytes` : pour un jeu dont les changements de structure suivent le temps (tant de créations par seconde), chaque pas en porte deux fois moins, les octets retenus ne changent pas, et le plafond n'est **pas** atteint plus souvent ; pour un jeu qui en fait autant à chaque pas, les octets retenus doublent et le plafond est atteint **deux fois plus tôt** — c'est le cas de `bench/ecs-structure` (3,2 Mio par pas : 102 Mio pour 32 pas, 51 Mio pour 16, au-dessus des 16 Mio d'une machine de 16 Gio dans les deux cas) ; le plafond retire alors les plus vieux segments, jamais celui du pas en cours (§3.6) | `none` : un nombre de pas, tiré d'un réglage de `frame.md`, pas de la machine | 2 à 65 536 | pas | projet | immédiat | — |
| `ecs.entity.max` | entier | 16 777 216 (2²⁴) : réserve la table des blocs (8 octets par bloc), pas les entités | `none` : un choix du projet | 2¹⁰ à 2³² − 1 − 2¹⁶ (amendement 23 point 13) | entités | projet | rechargement | — |
| `ecs.entity.block_entries` | entier | 16 384 (192 Kio par bloc de 12 octets par entrée) : à `ecs.entity.max` = 2²⁴, la table des blocs fait 1 024 entrées (8 Kio, réservée d'un coup) ; et un bloc de 192 Kio reste petit devant les composants des 16 384 entités qu'il sert (au moins 16 octets chacune, donc au moins 256 Kio) | `none` : une granularité d'allocation, sans lien avec un cache | 1 024 à 2²⁰ | entrées | moteur | rechargement | — |
| `ecs.archetype.warn_tail_fraction` | réel | 0,25 : un avertissement au journal, en une ligne (amendement 25 point 31 (h) ; le détail par archétype se lit par `world.archetype.list`), quand les lignes **vides** des derniers blocs d'archétypes dépassent un quart de la mémoire des blocs : la fragmentation coûte alors autant qu'un quart de mémoire en plus à parcourir. Remplace le nombre fixe d'archétypes de la passe précédente, qui ne disait rien de ce qu'ils coûtent | `none` : un rapport de mémoires | 0,05 à 1 | part de la mémoire des blocs | projet | immédiat | — |
| `ecs.archetype.warn_tail_min_bytes` (amendement 25 point 31 (g)) | entier | 1 Mio ; `reasoning:` sous un mébioctet de lignes vides, le monde tient dans les caches d'un cœur des machines visées : sa fragmentation ne coûte ni mémoire qui compte ni défaut de cache, et la part seule ferait avertir tout monde de quelques entités | `none` : une quantité de mémoire que le monde compte lui-même | 0 à 1 Gio ; 0 : la part seule juge | octets | projet | immédiat | — |
| `ecs.spatial.level_pass_margin` | réel | 1 : prendre la forme la moins chère prévue, sans biais ; vérifié par `bench/ecs-hierarchie` (le choix n'est battu par aucune forme au-delà du bruit, DEC-130) | `none` : un multiple de deux coûts **étalonnés au démarrage sur la machine où l'on tourne** (§3.12), sans unité de machine | 0,25 à 4 | multiple du coût prévu | moteur | immédiat | — |
| `ecs.spatial.shear_tolerance` | réel | 1e-5 sur le produit scalaire des colonnes normées, à mesurer contre l'image | `none` : une tolérance numérique | 0 à 1e-2 | — | moteur | immédiat | — |
| `ecs.events.retention_steps` | entier | 2 : le pas de l'émission et le suivant (Q-7) | `none` | 1 à 16 | pas | moteur | rechargement | — |
| `reflect.descriptions` | booléen (feature `descriptions`) | vrai pour l'éditeur, les outils et les hôtes de développement ; faux pour un jeu livré, sauf choix du projet | `none` | — | — | projet | build | — |
| `ecs.rollback.window_ticks` (option `rollback`) | entier ou `auto` | `auto` = 0 pour un monde qui ne prédit pas (le monde qui fait foi : solo, serveur, autorité d'une paire ; et la piste miroir de P1, qui rejoue tout en marche liée) ; pour un monde qui prédit, ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ : 30 pas à 120 pas par seconde pour 250 ms ; un seul réglage donne l'avance permise d'une action et la profondeur de retour (`commandes.md` §9.4) ; `reasoning:` couvrir l'aller-retour le plus long qu'on corrige, d'après l'étude (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Coût d'une mauvaise prédiction » : 24 pas à 200 ms) ; le plus grand `auto` possible (2 000 ms à 1 000 pas par seconde) vaut 2 000, sous la borne | `none` : dérivé de deux réglages | 0 à 4 096 | pas | piste (`track`) ; projet, session | `reload(resource("rollback_ring"), reason = "shadow columns and segments are reserved for the window")` | — |
| `ecs.rollback.max_bytes` (option `rollback`) | entier | règle : 1/256 de la mémoire permise au processus, bornée entre 1 Mio et 1 Gio (64 Mio pour 16 Gio permis : huit fois l'estimation de l'étude pour 64 pas de 2 000 entités) ; **pour tout le processus**, partagée à parts égales entre les mondes qui prédisent (un processus qui en tient huit — des joueurs sans fenêtre de P9b, ou des tests — donne 8 Mio à chacun) ; quand un monde se met à prédire ou cesse de le faire, les parts sont recalculées au lot de service de chaque piste qui prédit, jamais dans un pas ; un monde dont la part baisse rend ses segments les plus anciens à son nœud de photo suivant, et son plancher monte ; au-delà de sa part, de même ; `to_measure: bench/ecs-instantane` | `derived(rollback_max_bytes, reads = ["memory.allowed_bytes"])` | 1 Mio à 4 Gio | octets | moteur (`global`) ; projet, session | immédiat | — |
| `ecs.authority.check` | choix : `off`, `remote` | `off` ; `reasoning:` un monde qui fait foi n'a rien à refuser ; P9 passe en `remote` un monde dont l'autorité est sur une autre machine (§3.17) | `none` | — | — | piste (`track`) ; session (posé par P9 ou par un test) | `reload(resource("step_graph"), reason = "authority-only systems leave or enter the graph")` | — |
| `ecs.relation.on_target_destroyed` (seconde passe, §3.18) | réglage à clé (un par type de lien, `keys = "relation_types"`), choix : `remove`, `destroy_source`, `keep_dangling` | la règle que le type déclare (`reasoning:` c'est l'auteur du type qui sait ce que veut dire la mort de la cible ; le réglage la rend changeable sans toucher au code) ; **`simulation`** : elle change le monde | `none` : une règle du jeu | — | — | piste (`track`) ; projet, scène, session | `next_boundary` | — |
| `ecs.rollback.block_copy_margin` (option `rollback`, seconde passe, §3.17.2) | réel | 1 : prendre la forme la moins chère prévue, sans biais ; vérifié par `prep-ecs-photo-grain` et `bench/ecs-instantane` (l'hybride n'est battu par aucune forme au-delà du bruit, DEC-130) | `none` : un multiple de deux coûts **étalonnés au démarrage sur la machine où l'on tourne** | 0,25 à 4 | multiple du coût prévu | moteur | immédiat | — |
| `ecs.borrow.per_task` (seconde passe, §3.9) | booléen (réglage de build : option Cargo `borrow-per-task` de `t3dd_ecs`) | faux : l'emprunt du magasin se prend une fois par nœud (T-ECS-1) ; `reasoning:` moins d'écritures partagées, ce qui compte d'autant plus que la machine a de cœurs ; la forme par tâche reste en repli ; `to_measure: prep-ecs-contention` | `none` : un choix de forme, que le banc tranche | — | — | build | build (`reason = "the borrow form is compiled into the generated system code"`) | — |

Retirés depuis la première passe : `ecs.parallel.min_rows_per_task` et
`ecs.parallel.max_tasks_per_worker` (le découpage est à l'ordonnanceur : `task.min_blocks_per_batch`,
`task.batches_per_participant`, §3.7) ; `ecs.apply.batch_budget_us` et
`ecs.log.retained_versions`, qui supposaient une cadence de 60 Hz (`ecs.log.retained_sim_ms`, de
la première écriture de la seconde passe, devient `ecs.log.retained_ticks`, en pas, comme
`frame.md` le demande) ; `ecs.spatial.min_rows_per_task`
(découpage de l'ordonnanceur aussi). Aucun réglage de ce design ne suppose plus une cadence :
le défaut d'un nouveau jeu est passé de 60 à 120 pas par seconde (DEC-116) sans qu'aucune
règle ici ne change ; ce que la règle `auto` de `ecs.log.retained_ticks` donne, lui, passe de
16 à 32 pas (même durée), avec l'effet sur `ecs.log.max_bytes` écrit dans sa ligne. Retirés à
la relecture de conformité :
`ecs.log.capacity_records` (un anneau fixe qui débordait dans un seul pas ; remplacé par des
segments par pas et `ecs.log.max_bytes`), `ecs.apply.parallel_min_moves` (l'ordonnanceur décide,
sur l'estimation du plan), `ecs.spatial.level_pass_ratio` (remplacé par un choix étalonné et
`ecs.spatial.level_pass_margin`), `ecs.archetype.warn_count` (remplacé par
`ecs.archetype.warn_tail_fraction`).

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| découpage d'`EntityHandle` | 32 bits d'index, 32 de génération | `core.md` (`define_handle!`) |
| largeur d'une clé de type | 16 bits (65 535 types) | format des clés dans les ensembles de bits ; locale au processus (§3.4) ; le registre refuse au-delà en nommant le module |
| largeur d'une version | 64 bits ; marque de ligne : 32 bits depuis l'époque du bloc ; rebasage à 2³² avec époque à `version − 2³¹` | format des marques (§3.6) ; c'est ce qui exclut tout rebouclage et toute passe périodique |
| lignes par bloc | une puissance de deux | le bloc et la ligne se tirent d'une ligne d'archétype par décalage et masque |
| arbre des réductions en flottants | par paires alignées sur le rang de ligne dans l'archétype, puis archétypes dans leur ordre (§3.8) | il fixe l'ordre des additions, donc le résultat au bit près ; le changer changerait le résultat de toute réduction, comme un changement de format. Il ne dépend d'aucune taille (ni bloc, ni lot), d'où l'absence de constante de paquet |
| taille d'un enregistrement du journal de structure | 16 octets : entité 8, type 2, sorte 1, réserve 1, rang du nœud 4 (la version se déduit de la base du pas) | format des segments |
| n-uplets de `RowAccess` | jusqu'à 8 éléments | borne du code généré (§6.6) ; au-delà, un regroupement (`#[derive(SystemNeeds)]`) |

La page d'index du magasin par clé n'est plus une constante : elle suit la page mémoire lue au
démarrage (§3.5).

Le repli de la règle des blocs quand le cache L1 de données n'est pas lu n'est plus une constante
non plus : c'est le réglage `ecs.chunk.unread_l1d_bytes` (amendement 25, points 4 et 11).

### Dans l'éditeur

Sans objet : P1 précède le premier éditeur (P3b, DEC-063). L'inspecteur de P3b lira la
réflexion (champs, bornes, unités, catégories) et n'appellera que les commandes ci-dessus
et `scene.*`.

