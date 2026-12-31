# Graphe de rendu — 9. Surface de commande … Dans l'éditeur
Index : [Sommaire et validation](001-render-graph-sommaire-et-validation.md)

## 9. Surface de commande

Domaine `render_graph` (le nom du module). Tous les verbes sont de la liste fermée de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§9.3. Toute commande se joue au terminal, par MCP et par UTCP.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `render_graph.status` | — | état du module ; par appareil, le réservoir de transitoires (taille, pic, formes) ; par sortie, la clé de forme, l'étendue et la capacité, la compilation en cours ou échouée (code, passe, ressource), les compteurs de la dernière image, `passes_without_stamp`, les chemins bloqués (capacité, raison) | lecture | non | — |
| `render_graph.output.list` | — | les sorties : identifiant, nom, appareil, contributions, version de forme | lecture | non | — |
| `render_graph.graph.get` | `output`, `detail?` (`summary`, `passes`, `full`) | la forme compilée : ordre, file, chaîne, unités, coupures par frontière, ressources, vies, placement | lecture | non | — |
| `render_graph.graph.export` | `output`, `path`, `format` (`json`, `dot`) | le chemin écrit | écrit un fichier, en travail de fond | non (un fichier neuf ; refus si le fichier existe sans `replace`) | `job.*` |
| `render_graph.graph.check` | `output` | les constats de la validation et du rejeu strict, rejoués sur la forme en place | lecture, hors image | non | — |
| `render_graph.pass.list` | `output` | les passes : nom, contribution, nature déduite, file, chaîne, état de la dernière image (enregistrée, gardée, sautée et pourquoi), mots de sa bande | lecture | non | — |
| `render_graph.pass.get` | `output`, `pass` | une passe : ses usages, ses coupures d'entrée, son groupe de saut, son empreinte, ses temps | lecture | non | — |
| `render_graph.pass.enable`, `render_graph.pass.disable` | `output`, `pass` | — | allume ou éteint une passe `optional` (son groupe avec elle) ; refus `render_graph.not_optional` pour une autre | non (réversible par l'autre commande ; `undo` par l'historique générique) | `render_graph.pass_state_changed` |
| `render_graph.resource.list` | `output` | les ressources : nom, sorte (transitoire, gardée, importée, exportée), description, vie, placement, alias | lecture | non | — |
| `render_graph.resource.get` | `output`, `resource` | une ressource et ses usages | lecture | non | — |
| `render_graph.resource.export` | `output`, `resource`, `path`, `format` (`png`, `exr`, `raw`) | le chemin écrit | compile en fond une **variante de capture** de la forme en place : une passe de copie vers l'anneau de lecture de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, juste après le dernier écrivain de la ressource (sa vie s'étend jusqu'à elle dans cette variante seulement) ; la variante sert à une image, la lecture se fait sans attente, le fichier s'écrit en travail de fond, puis la forme d'avant revient (variante gardée, sans recompiler) ; les bandes gardées repartent à chaque changement de forme (§3.7) : deux images enregistrées en entier, comptées | non (un fichier neuf) | `job.*` |
| `render_graph.memory.get` | `output?` | le réservoir et ses classes de tas : taille, pic, borne basse, ressources par plage | lecture | non | — |
| `render_graph.timing.read` | `output`, `images?` (défaut : toutes celles de l'anneau) | temps de la carte par passe et temps processeur des trois nœuds, par image | lecture | non | — |
| `render_graph.stats.read` | `output` | compteurs par image et par compilation (§3.15) ; la dernière passe en faute et son code | lecture | non | — |
| `render_graph.policy.list` | `device?` | la table de politique de chaque appareil : coupures, fusion par forme de chaîne, paires asynchrones, portée du réservoir ; pour chaque ligne le choix, le gain ou la perte, la date, « non mesuré » | lecture | non | — |
| `render_graph.async.measure` | `output`, `pass_a`, `pass_b`, `images?` | gain ou perte mesuré | joue la paire ensemble et séparée en travail de fond, écrit le résultat dans la table | non (une ligne de table ; l'ancienne gardée par `undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.cuts.measure` | `output`, `images?` | gain ou perte de `precise` contre `coarse` | joue la forme en place sous les deux, en travail de fond, et écrit la table | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.fusion.measure` | `output`, `chain?`, `images?` | gain ou perte de chaque chaîne fusionnée contre ses passes séparées | idem | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.arena.measure` | `device`, `images?` | temps de la carte et pic de mémoire d'un réservoir par appareil contre un par image en vol | idem | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.policy.set` | `device`, `kind` (`cuts`, `fusion`, `async`, `arena`), `key?` (paire de passes, forme de chaîne), `choice` (`measured` ou la valeur forcée) | — | force une ligne de la table (le choix de la mesure revient par `measured`) | non (`undo`) | `render_graph.compiled` (la forme change) |
| `render_graph.cache.clear` | `output?` | les variantes rendues | lâche les variantes gardées (et leurs tas) | oui, mémoire gardée seulement, aucune donnée : marque « ne peut pas être annulée » de DEC-270, rien à défaire (une variante se recompile au besoin) | — |
| `render_graph.memory.trim` | — | octets rendus | rend les tas de transitoires au-delà du pic en place | non | — |

**États lus sans commande propre** : les réglages par `setting.get` ; les événements par
`event.subscribe` (`render_graph.compiled`, `compile_failed`, `pass_skipped`, `variant_reused`,
`declared_unused`, `pass_state_changed`, `policy_measured`, `import_lost`).

**Ce qui n'est pas une commande, et pourquoi** : déclarer une passe ou une contribution est du code
d'un module (un objet `PassRecord`), comme un étage de `002-boucle-d-image/009-surface-de-commande.md` A39.10) ; une
commande porte des données, pas du code. La règle 09 est tenue par les commandes des modules qui
contribuent (`window.create`, `renderer.view.*`, `module.enable`) et par toute la lecture ci-dessus.
**Une IA peut lire le graphe entier, l'exporter, mesurer, et voir chaque ressource** (exportation dans
un fichier) sans interface.

### Réglages

Ensemble `render_graph` (déclaré par la crate, entré dans `SETTING_SETS` : l'éditeur les montre sans
rien écrire). Sources `project, platform, user, session` sauf dit ; `writer = author`.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `render_graph.order` | choix `memory`, `declared` | `memory` ; raisonnement (§3.8) ; à mesurer (`bench/graphe-rendu`) : `declared` devient le défaut s'il gagne au-delà du bruit (DEC-130) | — | — | projet | immédiat (recompilation lancée aussitôt) | — |
| `render_graph.alias.mode` | choix `auto`, `off` | `auto` : actif là où les tas de placement sont lus ; règle lue sur le matériel | — | — | global | immédiat (recompilation) | — |
| `render_graph.fusion.mode` | choix `auto`, `on`, `off` | `auto` : actif si `tile_based` est lu (`gpu.tile.mode`) ; règle lue sur le matériel | — | — | global | immédiat (recompilation) | — |
| `render_graph.async.mode` | choix `auto`, `off`, `candidates` | `auto` : la table de politique ; `candidates` met toute passe candidate en asynchrone (essai) ; raisonnement (R3) | — | — | global | immédiat (recompilation) | — |
| `render_graph.cuts.mode` | choix `auto`, `precise`, `coarse` | `auto` : la table de politique ; une carte non mesurée prend `precise` ; *Blade* 2026 (gain sur deux cartes séparées, perte sur une intégrée) | — | — | global | immédiat (recompilation) | — |
| `render_graph.arena.scope` | choix `auto`, `device`, `image` | `auto` : la table de politique ; non mesuré, `device` ; raisonnement (§3.10), à mesurer | — | — | global | au point de service suivant (le réservoir est refait, les bandes gardées de ses formes repartent) | — |
| `render_graph.policy.measure_on_first_open` | booléen | `false` ; raisonnement : une mesure de fond ne part pas sans qu'on la demande ; l'éditeur la propose à l'ouverture d'une carte jamais mesurée | — | — | utilisateur | immédiat | — |
| `render_graph.extent.headroom_permille` | entier | 125 ; raisonnement : une fenêtre qu'on agrandit d'un huitième ne recompile pas ; à mesurer (`bench/graphe-rendu`, recompilations sur un glissé) | 0 à 1 000 | ‰ | projet, utilisateur | à la compilation suivante | — |
| `render_graph.extent.shrink_after_ms` | entier | 2 000 ; raisonnement : au-delà d'un geste de redimensionnement | 0 à 600 000 | ms | utilisateur | immédiat | — |
| `render_graph.cache.variants` | entier | 4 ; raisonnement : un niveau, une vue, un débogage, une capture ; à mesurer (`bench/graphe-rendu`, scénario « allers et retours de niveaux » : compilations évitées contre mémoire tenue) | 0 à 64 | nombre | global | immédiat | — |
| `render_graph.memory.warn_permille` | entier | 250 ; raisonnement : des transitoires au-delà du quart du budget lu laissent peu à la scène | 1 à 1 000 | ‰ du budget de la carte | global | à la compilation suivante | — |
| `render_graph.memory.release_after_ms` | entier | 5 000 ; raisonnement : éviter de rendre puis recréer un tas pendant un changement de vue | 0 à 600 000 | ms | global | immédiat | — |
| `render_graph.kept.enabled` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.skip_unchanged` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.record.split` | booléen | `true` ; raisonnement (§3.13) | — | — | global | immédiat | — |
| `render_graph.unused.window_ms` | entier | 2 000 ; raisonnement : au-delà d'un geste et d'un changement de vue ; une durée, quelle que soit la cadence de l'écran | 100 à 600 000 | ms | global | immédiat | — |
| `render_graph.stats.history_ms` | entier | 2 000 ; raisonnement : deux secondes de temps par passe ; le nombre de places de l'anneau est cette durée divisée par la période de la plus rapide des sorties, lue (§3.15) | 100 à 60 000 | ms | global | au point de service suivant (anneau refait hors image) | — |
| `render_graph.timing.per_pass` | booléen | `true` ; T-EFX-24 ; coût mesuré par B-GPU-11 | — | — | global | à la compilation suivante | — |
| `render_graph.events.per_pass` | booléen | `false` ; raisonnement : un événement regroupé par point de service suffit | — | — | session | immédiat | — |
| `render_graph.contribution_queue` | entier | 64 ; raisonnement : un éditeur qui rouvre sa disposition dépose une demi-douzaine de contributions par fenêtre | 4 à 4 096 | places | global | rechargement (module) | — |
| `render_graph.compile.retry_after_ms` | entier | 20 ; raisonnement : une place de la réserve des travaux, ou une case d'une vie finie, se libère à la fin d'un travail ; au pire une à deux images de 60 Hz de plus avec l'ancienne forme ; à mesurer si un banc remplit la réserve | 1 à 10 000 | ms | global | immédiat (la prochaine échéance) | — |
| `render_graph.limits.passes` | entier | 4 096 ; raisonnement : dix fois un graphe de rendu complet | 16 à 65 535 | passes | global | à la compilation suivante | — |
| `render_graph.limits.resources` | entier | 16 384 ; raisonnement | 16 à 1 048 575 | ressources | global | à la compilation suivante | — |
| `render_graph.debug.serial` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.no_alias` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.extend` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill_value` | entier | `0xFF00FF00` ; raisonnement : un magenta opaque reconnaissable | 0 à 2³² − 1 | motif | session | immédiat | — |

Aucune valeur n'est par niveau de rendu : les niveaux changent les passes (leurs contributions), non
le graphe. `render_graph.async.min_gain_permille` n'existe pas : un gain au-delà du bruit suffit
(DEC-130), et le bruit est la règle commune des bancs (DEC-103).

**Le lot qui déclare chaque réglage** (chaque réglage naît dans le lot qui le lit) :

| Lot | Réglages |
|-----|----------|
| `graphe-L1` | `order`, `alias.mode`, `cuts.mode`, `arena.scope`, `policy.measure_on_first_open`, `extent.headroom_permille`, `extent.shrink_after_ms`, `memory.warn_permille`, `memory.release_after_ms`, `kept.enabled`, `skip_unchanged`, `record.split`, `unused.window_ms`, `stats.history_ms`, `timing.per_pass`, `contribution_queue`, `limits.passes`, `limits.resources` |
| `graphe-tuiles` | `fusion.mode` |
| `graphe-politiques` | `async.mode` |
| `graphe-diagnostic` | `events.per_pass`, `debug.serial`, `debug.no_alias`, `debug.extend`, `debug.fill`, `debug.fill_value` |
| `graphe-variantes` | `cache.variants` |
| `graphe-compilation-de-fond` | `compile.retry_after_ms` |

**Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage.**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille d'une empreinte et d'une version | 64 bits | forme des tables ; un réglage changerait le format, pas un comportement |
| taille d'un jeton | 32 bits (rang de passe sur 16, rang d'usage sur 16) | forme du type, bornée par `render_graph.limits.passes` |
| ordre des nœuds de la carte dans le graphe de l'image | prêt, encodage, verrou, soumission, reprise, avis | contrat de `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) et de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 |

### Dans l'éditeur

Le premier éditeur existe (DEC-063) ; chaque réglage de l'ensemble `render_graph` y a sa ligne par la
règle « l'éditeur suit les réglages du moteur » (`009-editeur`).

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Les réglages `render_graph.*` | lignes de la fenêtre Réglages | `t3dd_editor` (déjà générique) | `graphe-L1` (déclaration dans `SETTING_SETS`) | `setting.get`, `setting.set` |
| Le graphe compilé d'une sortie : passes dans l'ordre, files, chaînes, coupures, sautées et gardées en couleur | vue de diagnostic | `t3dd_editor` | `editeur-graphe-rendu` (§14, file unique de l'éditeur, après P3b) | `render_graph.graph.get`, `render_graph.pass.list`, `render_graph.output.list` |
| La mémoire des transitoires : plages du tas dans le temps des passes | vue de diagnostic | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.memory.get`, `render_graph.resource.list` |
| Les temps par passe | vue de diagnostic (courbes) | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.timing.read` |
| Voir une ressource du graphe | outil de la vue 3D (choisir une ressource, l'afficher dans le trou) | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.resource.list`, `render_graph.resource.export` |

Rien n'est accessible uniquement par ces vues : elles n'appellent que des commandes de la table.


#### Règles de réalisation

Chaque règle porte un identifiant stable `R1.n`, cité par les autres parties.

**R1.18** **`render_graph.policy_measured`** n'est pas déclaré : il dit une mesure de la table, et les
    mesures sont au lot `graphe-politiques`, qui le déclare avec elles.

**R1.19** **`render_graph.pass_skipped` compte** les passes sautées depuis le point de service d'avant,
    puis les passes en faute ;
    **`render_graph.import_lost`** se dit une fois, puis de nouveau quand une perte suit un retour ;
    **`render_graph.pass_state_changed`** se dit au point de service qui suit la commande.

**R1.32** **Les réglages et leur lecteur** : `render_graph.unused.window_ms` est lu par l'observation des
    usages jamais liés (§3.6), écrite dans ce lot avec l'événement `render_graph.declared_unused` (une
    cible, posée par le graphe lui-même, n'est jamais dite ; la fenêtre d'une passe part de son premier
    enregistrement) ; `render_graph.timing.per_pass` pose une
    portée de temps par unité enregistrée, nommée par la passe (`begin_timing`) ; **la lecture de ces
    temps et l'anneau de `render_graph.stats.history_ms`** attendent la lecture des horodatages de la
    couche (`gpu-L7`) : leur lecteur est ce lot-là, ou un lot de ce design qui le suit ;
    **`render_graph.policy.measure_on_first_open`** est lu par la mesure de la table de politique, au
    lot `graphe-politiques`. Aucun n'est retiré. `kept.enabled`, `skip_unchanged` et `record.split`
    sont lus par chaque image sans recompiler ; la clé de forme ne tient que ce qui change une forme
    (le **contenu** des contributions, R1.48, capacité, images en vol, ordre, alias, coupures et portée résolues par la table de
    l'appareil, seuil d'avertissement, limites, portées de temps) : un réglage ou une ligne de la table
    ne recompile que les sorties qu'il touche.

**R1.36** **Codes** : `render_graph.device_ended` (la porte de l'appareil fermée) ; `RenderGraphError::Refused`
    porte le code de la couche qui a refusé (la carte, l'ordonnanceur) ; `render_graph.unknown_anchor`
    dit aussi une déclaration d'écritures concurrentes qui ne nomme aucune passe.
    `render_graph.policy.set` refuse un appareil sans sortie ou un choix d'une autre sorte ;
    `render_graph.policy.list` écrit chaque ligne `appareil sorte choix comment`, dans les mots que
    `policy.set` lit.

**R1.45** **Un réglage sans lecteur encore** (`render_graph.policy.measure_on_first_open` ;
    `render_graph.stats.history_ms` est lu depuis le R1.54) le dit dans sa description (« not read yet: it
    arrives with … ») ; l'avertissement de `setting.set` qu'exige REG-14 n'a pas de voie dans le
    registre des réglages : **demande R1 à `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** — une déclaration « pas encore lu » d'un
    réglage, que `setting.set` rend en avertissement.

**R1.52** **Les réglages dans l'éditeur** : ils sont déclarés et listés par `setting.list` ; ils n'entrent
    dans la fenêtre des réglages de l'éditeur qu'avec le module dans l'hôte du moteur de l'éditeur :
    **`graphe-sortie` les y fait entrer** (`crates/t3dd_editor/src/engine_host.rs`, sa liste `MODULES`),
    avec le module lui-même. Le manuel le dit.

**R1.54** **Les commandes du §9 que ce lot écrit**, complétées telles que la table les promet (conformité du
    2026-12-14, G3) : `status` (par appareil, son réservoir, sa taille et son pic ; par sortie, sa clé de
    forme, son étendue, sa capacité, son dernier refus avec son code, sa passe et sa ressource, ses
    compteurs ; les chemins bloqués, chacun ce qui manque et pourquoi) ; `output.list` (appareil,
    contributions, version de forme par sa clé) ; `graph.get` (`detail?` : `summary`, `passes`,
    `full`) ; `pass.list` (contribution, nature, file, chaîne, unités, état de la dernière image, mots
    de sa bande) ; `pass.get` (argument `pass` ; usages, coupures, groupe de saut, empreinte) ;
    `pass.enable` et `pass.disable` (argument `pass`) ; `resource.list` (sorte, description, vie,
    place, alias) ; `resource.get` (argument `resource` ; ses usages) ; `memory.get` (`output?` :
    sans lui, chaque appareil, ses tas par classe, son pic, sa génération, et chaque sortie ; ses
    ressources par plage) ; `timing.read` (`images?` ; **le temps processeur des trois nœuds par
    image**, mesuré par nœud au chronomètre de son fil, gardé dans un anneau fait avec la forme,
    sans allocation à l'image, rendu dans la fenêtre de `render_graph.stats.history_ms`) ;
    `stats.read` (chaque compte nommé, ceux des compilations avec eux) ; `policy.list` (`device?` ;
    chaque ligne en champs : sorte, choix, décision, gain mesuré) ; `policy.set` (`key?`, refusé sur
    `cuts` et `arena`, qui n'ont qu'une ligne). Un essai par commande sur le backend de référence
    (`commands_tests.rs`). **Le nombre d'images de l'anneau** est un réglage déclaré,
    `render_graph.stats.history_images` (256), et non la durée divisée par la période de la sortie la
    plus rapide (§9) : le graphe ne lit aucune période de sortie ; `history_ms` borne ce que rend la
    lecture. **La promesse du §3.15 et du §9 n'est pas retirée** (décision de l'agent qui conduit,
    DEC-264) : la taille de l'anneau égale à `history_ms` divisé par la période de la sortie la plus
    rapide, relue quand elle change, est **reportée au lot `graphe-sortie`**, qui branche les sorties
    et lira leur période dès que `present` la donne ; d'ici là, `history_images` est un **plancher
    provisoire**. **Ce que le moteur renvoie ne nomme ni lot ni demande du plan** : les chemins
    bloqués de `status`, `card_why` et les descriptions des champs disent ce qui manque en mots
    d'utilisation, en anglais. Le résumé du plan de `memory.trim` dit ce qu'il fait : le réservoir
    d'un appareil tenu au-delà de ce que ses formes demandent est lâché, refait à leur taille au point
    de service suivant, ses sorties liées de nouveau ; les réservoirs d'une sortie par image en vol
    n'y sont pas. Il prend effet au **rechargement du module** (le plus simple : l'anneau est fait avec
    l'image de chaque forme, jamais sur le chemin d'une image). `status` dit aussi la phrase d'un refus
    (`failed_message`) ; `graph.get` avec `passes` donne les usages de chaque passe ; `pass.get` ne
    donne pas d'empreinte pour une passe qui n'en a pas à elle (`Stamp::ALWAYS`) ; `resource.get` écrit
    ses usages comme `pass.get` (`passe:disposition`, puis `:kept`). **Les temps de la carte par passe sont rendus, 2026-12-29 (demande 319)** :
    `timing.read` donne dans chaque image un champ `card`, avec le temps de l'image entière et celui de
    chaque passe. `pass.get` donne dans `card_ns` les temps de la passe aux dernières images, la plus
    récente d'abord. `card_why` dit pourquoi un temps manque. Une passe que la
    carte n'a pas datée à part le dit dans `untimed`, par le mot de `gpu.timing.get` (demande 210). Une image dont l'historique de la carte a
    perdu une partie n'a pas de temps. Une mesure réécrite pendant la lecture écarte l'image d'avant et
    celle d'après, sur chaque file. Une passe absente des images mesurées dit qu'aucune image ne l'a
    jouée. **Limite connue** : avec une file asynchrone, les mesures de deux images se mêlent. L'image
    coupée par le début de l'historique peut alors ne pas être la plus ancienne. Le lot qui ouvre cette
    file traite ce cas. **Reporté par écrit, avec le lot qui le porte** : la date d'une mesure de la
    table (`policy.list`) — `graphe-politiques`, qui écrit les mesures ; la file et la chaîne (`pass.list`) disent `main` et rien tant que
    `graphe-politiques` et `graphe-tuiles` ne sont pas là. **Les mots des événements** restent les six
    mots que la couche des événements émet (`TopicEmitter::emit`) : leur donner des noms change le
    format des événements de tous les modules, non quelques lignes — reporté au lot
    **`commandes-evenements-nommes`**, par un amendement de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (un événement porte des
    champs nommés ; demande inscrite au §13.6). Un tampon de l'anneau d'envoi demandé par `buffer` pour
    une copie est refusé et compté, comme un jeton refusé.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rendu sur plusieurs fils** `render_graph.record.split` | éteindre ou forcer le travail en parallèle du rendu | auto | personne | non : lu au lancement | éteindre marche ; il manque forcer | spec 012 (issue 340) |
| **Graphe de l'image contrôlé** `gpu.validate.tracking` | suivre chaque étape de l'image et ses ressources | non | personne | non : lu au lancement | allumé en développement ; « non » est exigé | spec 012 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Effacement de l'image** | choisir la façon d'effacer avant de dessiner | auto | projet | oui | tout | spec 012 (issue 341) |
| **Graphe de rendu, valeurs avancées** `render_graph.record.split` | choisir passes retirées, fusion, parallèle et contrôle | auto | plateforme | oui | il manque la fusion | spec 012 (issue 341) |
