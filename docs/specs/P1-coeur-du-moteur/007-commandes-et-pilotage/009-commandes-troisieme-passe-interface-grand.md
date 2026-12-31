# commandes — 3.12 Les trois surfaces … 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210) (partie 3/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 3.18 Troisième passe : interface, grands mondes, son, effets, code de jeu, éditeur (DEC-185 à DEC-210)

P1 réserve des noms, pose des champs et des règles ; les commandes elles-mêmes sont déclarées par
les modules de P3b, P6, P6b, P7 et P8. Chaque ligne dit ce qu'elle coûte éteinte (DEC-101).

#### 3.18.1 Domaines et sous-domaines réservés

- **Domaines réservés, mot pour mot et dans l'ordre de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2** (accord de la troisième passe) :
  `anim`, `audio`, `npc`, `nav`, `crowd`, `debug` (avec `inspect`, `trace`, `replay`), `console`,
  `render`, `net`, `ui`, `effects`, `input`, `water`, `traffic`, `editor`. Les six derniers sont neufs :
  `ui` (module `ui`, P3b : l'arbre d'interface, la navigation, le focus ; ses voisins `ui_text`,
  `ui_access`, `ui_debug`, `ui_vector` ont pour domaine leur nom, comme tout module), `effects`
  (P6b), `input` (les entrées, P2), `water` (l'eau, P6c), `traffic` (la circulation, P6d), `editor`
  (l'éditeur, hôte `editor` seulement). Les modules pris par défaut de P7 (`camera`, `save`) ont leur
  domaine par la règle ordinaire (le domaine d'un module est son nom).
- **`world` reste au socle, avec cinq sous-domaines cédés (DEC-218).** Le domaine `world` est celui du socle (§9.3 :
  `world.status`, `world.rollback.*`, `world.get_fingerprint`, possédés par `t3dd_command` et
  l'ECS). Le module `world` ne prend donc pas le domaine entier : le socle lui **cède** ses
  sous-domaines `world.cell`, `world.source`, `world.layer`, `world.seed` et `world.delta`, par une
  table publiée par `t3dd_command` à côté de `RESERVED_DOMAINS` (`CEDED_SUBDOMAINS`, couples
  sous-domaine → module) ; au gel, une commande d'un sous-domaine cédé n'est admise que de son module
  (`command.subdomain_ceded`, avec le module prévu), et aucune commande du socle ne la prend ; une
  commande `world.<autre>` du module `world` est refusée (`command.domain_reserved`). C'est la seule
  exception à « le domaine d'un module est son nom », écrite ici et dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Test
  `reserved_subdomain_refused` (L1).
- **Les commandes prévues** (déclarées en P6, citées ici pour que les noms tiennent la grammaire) :
  `world.cell.load`, `world.cell.unload`, `world.cell.status` (jamais `state`, qui n'est
  pas un verbe de §9.3), `world.source.add`, `world.source.remove`, `world.source.list`,
  `world.layer.enable`, `world.layer.disable`, `world.layer.list`, `world.seed.get`,
  `world.seed.set`, `world.delta.save`, `world.delta.load`. **Deux verbes entrent dans la liste
  fermée** : `load` (faire entrer dans la mémoire d'une piste une donnée qui a déjà une identité :
  une cellule, un écart) et `unload` (l'en faire sortir sans la détruire ni l'écrire). `open` et
  `close` restent pour un document qu'on édite.
- **Effets** (`effects.*`, P6b, règle 3) : `effects.instance.create` (lancer), `effects.instance.stop`,
  `effects.instance.set`, `effects.instance.list`, `effects.get_cost` (coût par effet et par niveau
  de détail).
- **Coût éteint** : des constantes dans deux tables ; un module absent rend « module absent »
  (§3.2).

#### 3.18.2 L'interface pilotable (T-UI-9)

- **Chaque élément a un chemin stable** : la suite des identités stables de la racine de son écran à
  lui (`<écran>/<id>/<id>`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.2), un argument de genre `ui_path` ; il ne change ni
  quand on réordonne ni quand on traduit.
- **Toute action d'interface est une commande `ui.*`**, aide technique comprise : activer, donner le
  focus, poser une valeur, faire défiler, ouvrir un menu (`ui.element.activate`, `ui.element.focus`,
  `ui.element.set`, `ui.element.scroll`, `ui.focus.next {player}`, `ui.tree.get`), déclarées par le
  module `ui` (P3b). Une action d'une technologie d'assistance (AccessKit) se traduit en **la même**
  commande, jamais un second chemin ; le test de parité vérifie qu'à chaque action d'assistance
  correspond une commande et une seule (`ui_assistive_actions_are_commands`, P3b), et que chaque
  bouton de l'éditeur est une `CommandRef` (§3.10, `parity_ui_bindings`, étendu à l'éditeur en P3b
  et P8 : `editor_buttons_are_commands`).
- **Focus par joueur** : `ui.focus.*` prend un `player` (`PlayerId`), si bien que deux joueurs sur un
  même écran ont chacun le leur.
- **Coût éteint** : rien sans module `ui`.

#### 3.18.3 Le son daté et la durée d'un bloc (T-AUD-4, DEC-185)

Les dates en échantillons et sur le temps d'une séquence sont posées (§3.16). La **durée d'un bloc**
audio s'écrit aussi en `RationalTime` à la cadence de l'appareil (`128` à `48000/1`), et la
correspondance entre pas et échantillons vient du produit croisé exact de `RationalTime` : à 30000/1001
images par seconde et 48 kHz, les pas couvrent 1602, 1601, 1602, 1601, 1602 échantillons, sans
dérive. Test `audio_span_sequence_at_30000_1001` (L1, avec une base de temps audio de test : les
intervalles `[début, fin)` de cinq pas valent cette suite, et la somme sur 10⁵ pas est exacte).

#### 3.18.4 Le code de jeu rechargé, et les intentions (T-JEU-6, T-JEU-11, DEC-203)

- **Les commandes d'un module rechargé** sont **retirées** à son étape `stop` (avec ses abonnements,
  §3.7.3) puis **reposées sous le même nom** à son `declare` rejoué ; le catalogue change de
  génération (`command.catalog_changed`) ; aucune autre commande ne bouge. Pendant l'échange (entre
  deux pas, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), un appel à une commande retirée attend dans la file de sa piste et
  s'applique après, ou rend `module_absent` si le module ne revient pas.
- **Une `CommandRef` se résout par nom** au gel, à chaque génération : une référence à une commande
  qui a disparu est dite (`command.ref_dangling`, avec son nom) et redevient valide quand la
  commande revient. Test `command_ref_survives_reload` (L1 : un module de test retiré puis reposé ;
  ses `CommandRef` gardées par l'interface sont de nouveau résolues, et leur appel passe).
- **Une intention est une commande** : la carte d'entrées de P2, P6b et P7 change des valeurs de
  matériel en **intentions nommées**, qui sont des commandes `play = input` des modules du jeu, datées
  par pas et attribuées au joueur (§3.16) ; il n'y a pas d'autre chemin pour qu'une entrée change le
  monde.
- Test `reload_rereg_commands_same_names` (L2 : un module de test, trois rechargements ; même
  catalogue, aucune commande ni abonnement de trop).
- **Coût éteint** : sans rechargeur (le jeu livré n'en a pas, DEC-203), le gel n'a lieu qu'une fois.

#### 3.18.5 Un seul format de test de jeu (T-JEU-25)

Le script `t3dd.script.v1` (§3.8.3) est **le** format de test de jeu : des commandes datées, plus des
**points de contrôle** (`{ "checkpoint": { "at": <pas>, "fingerprint": { "form": "content",
"components": […], "value": "<empreinte>" } } }`, l'empreinte de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.16). Au rejeu, une
empreinte qui diffère arrête le script et dit le pas, le composant et les deux empreintes
(`script.checkpoint_mismatch`). Quatre usages, un format : non-régression d'une mécanique, preuve
« solo = deux pistes reliées » (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), rejeu d'un bogue venu du terrain, fichier d'or d'une
sauvegarde. Test `script_checkpoint_mismatch_reported` (L1). Banc `prep-rejeu-jeu` (P7).

#### 3.18.6 Ce que l'éditeur demande au registre (DEC-207 à DEC-210)

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| **une commande « geste »** : début, mises à jour, fin, un seul pas | une commande `edit` peut se déclarer `gesture = "drag"` : son argument `phase` (`begin`, `update`, `end`) ouvre, nourrit et ferme le geste de §3.8.1 sans `gesture.open` à part ; les mises à jour se fondent par `absorb` ; `gesture.list {document?}` (`observe`) dit les gestes en cours, par piste et par connexion | un champ de déclaration | `gesture_command_is_one_step` (L1) |
| **une entrée d'annulation par différences de tuiles** | `UndoEntry` peut porter un **tampon de différences par tuile** (données lourdes hors du texte, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7), compté dans `history.max_bytes` ; `revert` et `reapply` vont tuile par tuile, en suites internes sous le budget (`Continue`) ; le pas est **atomique sur toutes ses tuiles** : si une tuile échoue, celles déjà remises reviennent à l'état d'avant et le pas rend `history.step_failed` | rien | `tile_diff_entry_all_or_none` (L1, document de test à tuiles) |
| **un auteur dans le contexte** | `StepScope` porte un **auteur** (`Author { kind: person \| agent \| extension, id: AuthorId }`, défini **ici**) : `AuthorId(u32)` est le rang dans la table des auteurs de la session, que la porte tient, chacun avec son **nom stable** (le profil de la personne, le nom du client MCP, le nom de l'extension) ; il est posé par la porte d'après la connexion (une connexion MCP est `agent`, une extension de P8 est `extension`), jamais par l'appelant ; le relevé et le journal écrivent le nom, jamais le rang ; l'argument `author` de `history.undo` (défaire ses propres pas, T-EDI-14) est un point d'accroche **bloqué** comme l'annulation sélective (§3.8.2 : `history.selective_undo_blocked`, levé en P8) | un champ de 8 octets dans la portée (sorte et rang) | `author_set_by_gate`, `selective_undo_blocked_until_patent_reading` (L1) |
| **un niveau d'accès par classe d'effet, lisible** | les portées de §3.9.2 sont ce niveau, **la seule échelle de droits du moteur** : une session, un agent d'IA et une extension s'y rangent tous ; une extension `ExtensionTrust::IsolatedWasm` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.16, point 6, avec `ExtensionApiVersion` et `ExtensionApiRange`) demande ses droits sur cette échelle et reçoit au plus le défaut d'un agent, une extension `TrustedRust` ceux de l'appel interne ; aucun troisième système de droits ; `session.info` et `command.describe` les rendent par classe (accordée, sous confirmation, refusée). **Défaut pour tout agent d'IA connecté par MCP (DEC-210, étendu à toute connexion MCP par DEC-216) : lecture seule, chaque modification confirmée** : `mcp.grants` vaut `observe` et `mcp.confirm_classes` vaut `control`, `edit`, `persist`, `destroy`, `external` (§9.4) ; une personne qui veut un agent autonome l'accorde par `--grant` ou par les réglages | rien | `mcp_default_is_read_only` (L4) |
| **un rang de priorité et une file de fond pour les travaux longs** | la déclaration d'une commande `background` prend `priority` (`interactive`, `normal`, `background`) ; un travail `background` (import, cuisson, vignettes, indexation, rendu) va dans la **bande de fond** de l'ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, DEC-173 ; demande à l'autre architecte), sans jamais prendre le temps d'une image ; un travail annulé laisse un état valide (§3.7.1) | un champ | `background_job_never_takes_frame_time` (L1, avec une **doublure de la bande de fond** : un exécuteur de test qui note dans quelle bande chaque travail est remis ; `commandes-L1` n'attend donc pas l'ordonnanceur) ; le même test sur la **vraie** bande, `background_job_on_real_band`, se joue à l'intégration, au lot `commandes-L8` (bout en bout sur l'exemple), qui attend déjà `commandes-L1` et, par `commandes-L3`, `ordonnanceur-L2` |
| **un hôte distant qui ordonne et peut refuser** (DEC-208) | dans une session d'édition à plusieurs (P8), **un hôte ordonne** les commandes de tous : la frontière de sa piste d'édition reste le seul écrivain (§3.15) ; le dernier arrivé gagne champ par champ (pas de verrou ; `expect_revision` reste facultatif) ; l'hôte peut **refuser** une commande d'un pair avec sa raison (cycle de parenté, objet supprimé) : code `command.refused_by_host {reason}` ; l'origine `peer` est réservée dans `CallOrigin`, sans producteur en P1 ; la présence ne bloque personne ; la **reprise d'un pair après une coupure** se fait par le journal ordonné de l'hôte (le pair relit les commandes appliquées depuis son dernier numéro reçu, T-EDI-12), **renvoyée à P8** avec la session elle-même | une variante d'énumération | `refused_by_host_reaches_envelope` (L1, hôte de test) |
| **l'annulation sélective par clés** | **bloquée** (T-NON-55, T-EDI-14) : le point d'accroche reste dans l'API (`UndoEntry::keys`, arguments `step` et `author` de `history.undo`), le chemin n'est pas écrit et rend `history.selective_undo_blocked` avec sa raison ; seule l'annulation linéaire est écrite en P1 ; levée en P8 après la lecture des brevets par le conseil (DEC-208, DEC-210) | rien | `selective_undo_blocked_until_patent_reading` (L1) |
| **la parité couvre chaque bouton** | chaque bouton, menu et raccourci de l'éditeur se déclare par une `CommandRef` (§3.10) ; `editor_buttons_are_commands` (P3b, P8) étend `parity_ui_bindings` | — | P3b |

Les structures persistantes `rpds` et `imbl` (MPL-2.0) sont refusées (DEC-061) ; le registre n'en a
pas besoin.

#### 3.18.7 Une interface de stockage asynchrone (DEC-215, T-WEB-5, les deux chemins de l'export web, P1-5)

L'export web a deux chemins (DEC-215) : le principal (**chemin 1**) passe par Trillion3D, où seule la
logique de jeu est compilée en WebAssembly, et où ce qu'elle lit ou sauve passe par le stockage de
Trillion3D ; le second (**chemin 2**, plus tard, P8b, `374-export-web/003-export-web-sommaire-et-validation.md`) fait tourner **notre
moteur** dans le navigateur. Dans les deux, il n'y a ni `std::fs` ni système de fichiers synchrone.
P1 prépare les deux chemins ainsi :

- **Le trait `StorageBackend`**, dans `t3dd_command` (à côté de `persist`), est le seul chemin d'un
  fichier : lire, écrire de façon atomique, lister, mettre à la corbeille. Chaque opération
  **commence** et rend un ticket ; sa fin arrive par un réveil (`WakeHandle`) et se relève comme une
  **suite interne** dans la file de la piste (§3.7.1) ; aucune ne bloque un fil d'image. Un chemin y est
  **logique** (`StoragePath { root, relative }`, racines `project`, `user`, `local`, `backup`,
  `checkpoint`), jamais un chemin absolu du système.
- **Les réalisations** :

| Réalisation | Où | Ce qu'elle fait |
|-------------|----|-----------------|
| `NativeFiles` | toutes les plateformes natives, dès P1 | ce que fait P1 aujourd'hui : `std::fs` dans une tâche bloquante de la famille de service (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), la synchronisation de `persist.sync` telle que §3.4.1 la décrit, par plateforme (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21) |
| `MemoryStorage` | les tests et l'hôte de test, dès P1 | des fichiers en mémoire, avec un point d'échec de test, pour prouver la promesse de `persist` sans disque |
| le stockage de Trillion3D | chemin 1 du web (la logique de jeu dans le moteur web), demandé à l'export (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, P8b) | une réalisation que l'export fournit au module de jeu, sur les primitives de stockage de Trillion3D |
| `WebStorage` | chemin 2 du web, **P8b** | OPFS dans un Worker (poignées d'accès synchrones dans le Worker seulement) pour les fichiers, IndexedDB pour les petits ; persistance demandée au navigateur au démarrage (`navigator.storage.persist()`), son refus dit ; non vérifié en P1 |

- **La promesse de `persist` ne change pas** (§3.4.1) : après un échec, l'ancienne ou la nouvelle
  version, jamais un fichier coupé. `PersistCtx::replace_files` la tient en appelant le backend
  (temporaires, synchronisation, remplacement, fiche de reprise) ; chaque réalisation dit comment elle la
  tient sur sa plateforme, et `persist.sync` (`full`, `once`, `none`) se traduit par réalisation (pour
  le web : vidage des poignées OPFS puis déplacement, à vérifier en P8b).
- **Qui s'en sert** : la scène (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.8), les réglages (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.20), les points de
  reprise des travaux (§3.7.1), la réserve de copies, le relevé et les scripts. Aucune de ces crates
  n'appelle `std::fs` : c'est l'**analyse statique** de l'étape `web-target` qui le prouve (`core-LT1`,
  clippy `disallowed_methods`, `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §15) ; la compilation pour `wasm32-unknown-unknown`
  l'accompagne seulement ; l'outil `t3dd` (qui ne part jamais dans un navigateur) garde ses entrées et sorties à lui.
- **Ce que ça coûte à un jeu natif : rien** (DEC-101) : un appel par trait par opération de fichier,
  hors de toute image ; `WebStorage` n'est pas compilé hors de la cible web.

Tests (L1) : `memory_storage_matches_native` (les mêmes opérations sur les deux réalisations donnent les
mêmes fichiers), `persist_promise_holds_on_every_backend` (le point d'échec de test sur `MemoryStorage`
et `NativeFiles` : ancienne ou nouvelle version, jamais coupée), `storage_never_blocks_a_frame_thread`
(une lecture lente du faux backend ne retarde aucun pas).

- **Chemins de réglages** (`persist.backup_dir`, `session.calls_file`, `job.checkpoint_dir`) : chacun vit dans une `PathCell` (mots atomiques à verrou de séquence, jusqu'à 96 Kio : les 32 768 unités de 16 bits d'un chemin long de Windows, de trois octets au plus en UTF-8). La dernière valeur l'emporte, une lecture déchirée est refaite, rien n'est alloué sur la frame.
- Un chemin logique refuse `\`, `:` et les caractères de contrôle dans un nom. Un chemin qui n'est pas en UTF-8 est refusé à l'écriture du réglage, avec le code `command.path_not_text`. `Registry::apply_settings` rend les chemins refusés (`CommandSettingsChanged`) ; la façade appelle `settings::PathRefusal::check` à l'écriture.

#### 3.18.8 Le canal des commandes sur le web (DEC-215, T-WEB-7, les deux chemins, P1-8)

- **Le canal est déjà asynchrone et sans verrou** : une surface dépose un appel dans la file datée
  d'une piste et reçoit son enveloppe plus tard (§3.5, §3.15) ; c'est ce que le web demande. P1 le
  garantit pour tout hôte dont le fil appelant **ne doit jamais attendre**, au chemin 1 (le module de
  jeu appelé par la page de Trillion3D) comme au chemin 2 : le fait de l'hôte
  `host.caller_may_wait` (faux sur le fil principal d'un navigateur ; publié par la façade, `core-L7`,
  d'après le `ThreadProvider`), **injecté à la construction du registre** (`t3dd_command` ne dépend pas
  de `t3dd_settings` : la façade lui passe la valeur, une doublure la donne dans les tests), fait de toute attente
  bornée une attente nulle : `job.wait {wait_ms}` rend aussitôt `running` avec sa progression, et
  aucune réponse n'est attendue par une attente de fil (`Atomics.wait` est interdit sur ce fil). Test
  `no_wait_when_caller_may_not_wait` (L1).
- **Pas de socket d'écoute dans une page** : le module `link` n'y est pas ; MCP et UTCP passent par un
  **pont de l'hôte** (la page, ou le serveur de développement de l'outil d'export) qui porte le même fil
  `t3dd.link.v1` (§3.9.4), indépendant du transport ; les appels entrent avec l'origine `link` et les
  portées de leur surface (§3.9.2), comme en natif. **P8b écrit le pont** ; P1 garde le fil et
  l'origine.
- **Ce que ça coûte à un jeu natif : rien** : le chemin est celui d'aujourd'hui ; le fait vaut vrai.

