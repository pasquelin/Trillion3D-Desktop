# commandes — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié
Index : [commandes.md](../commandes.md)

## 13. Écarts, risques, questions ouvertes

### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où

Le design reste `SOUMIS`. Seules ces retouches ; rien d'autre n'est réécrit.

| Retouche | Où |
|----------|----|
| les points qui attendaient une mesure ont chacun un défaut, un banc et une règle (M1 à M9) ; les questions 7 à 10 en deviennent M1 à M4 | §3.1.1, §5, §6, §12, §13 (« À trancher par la mesure », « Questions pour le mainteneur ») |
| tampons de la socket agrandis par défaut : réglage neuf `link.socket_buffer_bytes` (256 Kio), borné par le maximum du système lu au démarrage | §3.1.1, §9.4, §14 (`commandes-L3`) |
| le classement de `command.search` écrit avant que la mesure le juge : BM25F, pluriel ramené au singulier, mots écartés, table qui élargit la requête ; cinq réglages neufs `command.search.*` | §3.12.2, §9.4, §14 |
| les six questions du banc `prep-commandes-recherche` tranchées ; lot neuf `commandes-L10` (la table de synonymes, par un agent neuf) | §13, §14 |
| la végétation de P6c prend le domaine `vegetation`, jamais le mot que Trillion3D tient d'Unreal ; domaines réservés sous leur forme courte | §9.3 |
| « machine de référence » remplacé par « machine de mesure » (DEC-148) | en-tête des sources, §3.4.1, §3.9.1, §5, §8, §13 |
| une seule question reste au mainteneur : la lecture de « module par module » (question A) ; tranchée le même jour par DEC-224, option (a) | §13 |

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis, et résultats des quatre bancs
préparatoires de ce design reportés à leur place. Le design reste `SOUMIS`.

| Écart ou résultat | Où | Ce qui change |
|-------------------|----|---------------|
| boucle `t3dd_command` ↔ `t3dd_module` (l'annuaire et `HostProfile` venaient de `t3dd_module` et de la façade) | §3.2.1, §4 | `RegistryBuilder::new` prend `&'static [KnownModule]`, `freeze` prend `HostProfile` : formes de donnée de `t3dd_base` (`core.md` §4) ; `ModuleDirectory` retiré, un seul nom pour l'annuaire |
| tailles des formes inversées (A donnée à 17 Kio, B à 68) | §3.1.1, §13 (point 2 ci-dessous), demande | B +17 472 octets, A +67 808, C +101 008 (`rules.c_host_forms`) ; la règle commune donne **B** |
| `prep-commandes-socket`, `prep-commandes-reveil`, `prep-commandes-compilation` | §3.1, §3.1.1, §5, §6, §10, §11, §12, §14 | forme **B** retenue ; relais gardé ; réveil : budget manqué partout (question 7), latence de B à remesurer (question 8) ; Unix gardé, combinaison proposée (question 9) ; `link.thread_class` (question 10) ; temps de build de chaque dépendance publiés |
| `prep-commandes-compilation` (a) | §3.3.1, §10, §12 | `schemars` hors du moteur justifié aussi par la compilation (+3,33 s à froid, +35 % à l'incrémental) ; « seuil du banc » retiré |
| `prep-commandes-mcp-liste` | §3.12.2, §9.4, §12, §14 (L4) | pages pré-sérialisées retenues (parcours stdio de `rmcp` à 20,01 ms au p99, et plus rapides au-delà du bruit dans les quatre cas) |
| transport sous Windows : §3.1.1 et §3.9.1 disaient la boucle TCP, §3.9.1 et §3.17 la socket de domaine Unix | §3.1.1, §3.9.1 | socket de domaine Unix par `uds_windows` par défaut, TCP en repli (DEC-154, DEC-189), partout ; le choix, que L3 disait « par réglage » sans le déclarer, est le réglage `link.local_transport` (§9.4) |
| domaines : `task`/`tasks`, `setting`/`settings`, `math`, `ecs`, `base` absents | §9.3 | un seul espace de domaines, au singulier ; `base`, `math`, `ecs` ajoutés à `CORE_DOMAINS` ; `ordonnanceur.md` (`tasks.*` → `task.*`) et `reglages.md` (`settings.*` → `setting.*`) suivent |
| `history.get` citée par `scene.md`, absente d'ici ; arguments de `history.list` et `history.undo` différents | §9.1 | `history.get {document, step}` déclarée ; `history.list` prend `limit?` ; `scene.md` renvoie à cette table, la seule |
| `ReflectSeed` et `ValueToSerde` dits servis aux réglages et à la scène | §3.3.1 | adaptateurs `serde` des seules commandes ; réglages et scène lisent par `ReflectReader`, sans `serde` |
| « machine de référence » | §6 | « machine de mesure » (DEC-148, point 3), et ce que devient le budget sur une autre machine de mesure |
| annuaire « environ soixante » modules | §3.2.1 | environ soixante-dix (`core.md` §3.2) ; le test de `core-L7` tranche |
| contre-relecture de la passe : la règle « A, puis B, puis C » démentie par la mesure, et un réveil ≤ 5 µs qu'aucune forme ne tient | §3.1.1, §12 | règle écrite telle qu'appliquée : aller-retour et relais tenus, puis taille, puis build à froid ; le réveil hors de la règle (question 7) |
| contre-relecture : Unix gardé aussi pour « le meilleur p99 » | §3.1.1, §13 (question 9) | Unix gardé pour la seule sécurité (contrôle du pair) ; les p99 publiés sans verdict |
| contre-relecture : le contrôle « `link.max_connections` + 2 » pensé pour la forme A | §13 (réponses à `ordonnanceur.md`, point 2) | le contrôle suit la forme retenue : un thread avec B |
| contre-relecture : « 45 à 82 ms » | §12, §13 | 45 à 83 ms (le témoin atteint 83,2 ms à 1 000 réveils par seconde, `prep-commandes-reveil.json`) |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-210 ; les familles T-AUD, T-UI, T-MON,
T-EFX, T-JEU, T-EDI et T-WEB de `docs/regles/03-techniques-de-pointe.md`, et les lignes T-NON qui
les bordent (T-NON-55, T-NON-63) ; DEC-215 à DEC-218 ; les études de l'audio, de l'interface, des
grands mondes, des effets, du code de jeu, de l'éditeur et de l'export web.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-192, T-UI-9 : interface pilotable | §3.18.1, §3.18.2, §9.3 | domaine `ui` ; chemin stable par élément ; toute action, aide technique comprise, est une commande `ui.*` ; focus par joueur | `ui_assistive_actions_are_commands`, `editor_buttons_are_commands` (P3b) |
| DEC-195, T-MON-5 : commandes du monde ouvert | §3.18.1, §9.3 | domaines `ui`, `effects`, `input`, `water`, `traffic`, `editor` réservés ; `world` au socle, cinq sous-domaines cédés au module `world` (DEC-218) ; verbes `load` et `unload` ; `state` devient `status` | `reserved_subdomain_refused` (L1) |
| DEC-185, T-AUD-4 : durée d'un bloc | §3.18.3 | bloc en `RationalTime` ; suite 1602, 1601, 1602, 1601, 1602 à 30000/1001 | `audio_span_sequence_at_30000_1001` (L1) |
| T-EFX : commandes des effets | §3.18.1 | `effects.instance.*`, `effects.get_cost` réservées | P6b |
| DEC-203, T-JEU-6, T-JEU-11 : rechargement et intentions | §3.18.4 | commandes retirées puis reposées sous le même nom ; `CommandRef` résolues par nom ; une intention est une commande | `command_ref_survives_reload` (L1), `reload_rereg_commands_same_names` (L2) |
| T-JEU-25 : un format de test de jeu | §3.18.5 | points de contrôle d'empreinte dans `t3dd.script.v1` | `script_checkpoint_mismatch_reported` (L1) |
| DEC-207 à DEC-210, `etude-editeur.md` §5 : éditeur | §3.9.2, §3.18.6, §9 | commande « geste » à phases ; entrée d'annulation à tuiles atomique ; auteur posé par la porte (`AuthorId`, défini ici) ; une seule échelle de droits pour les sessions, les agents et les extensions isolées (`ExtensionTrust::IsolatedWasm`) ; agent d'IA en lecture seule, chaque modification confirmée (défauts de `mcp.grants` et `mcp.confirm_classes`) ; priorité et bande de fond des travaux ; hôte qui ordonne et refuse ; annulation sélective « à faire lire » ; parité par bouton | `gesture_command_is_one_step`, `tile_diff_entry_all_or_none`, `author_set_by_gate`, `selective_undo_blocked_until_patent_reading`, `background_job_never_takes_frame_time`, `refused_by_host_reaches_envelope` (L1), `mcp_default_is_read_only` (L4) |
| **limite déclarée pour le mainteneur** — T-NON-55, T-EDI-14 : annulation sélective par clés | §3.8.1, §3.8.2, §3.18.6, §9 | l'annulation est **linéaire** en P1 ; défaire un pas qui n'est pas le dernier, ou les pas d'un auteur, rend `history.selective_undo_blocked` avec sa raison (lecture des brevets d'édition collaborative en attente) ; le point d'accroche reste dans l'API (`keys`, arguments `step` et `author`) ; **P8 lève le blocage** par amendement de ce design, après la lecture par le conseil, avant son propre design | `selective_undo_blocked_until_patent_reading` (L1) |
| DEC-215, T-WEB-5, T-WEB-7 : les deux chemins de l'export web (chemin 1 : Trillion3D ; chemin 2 : notre moteur dans le navigateur, P8b) | §3.17, §3.18.7, §3.18.8, Export web | `StorageBackend` asynchrone (`NativeFiles`, `MemoryStorage` dès P1 ; `WebStorage` OPFS et IndexedDB en P8b), promesse de `persist` inchangée ; aucune attente d'un fil qui ne doit pas attendre ; pas de socket d'écoute, pont de l'hôte sur `t3dd.link.v1` (P8b) ; rien de cela ne coûte à un jeu natif | `memory_storage_matches_native`, `persist_promise_holds_on_every_backend`, `storage_never_blocks_a_frame_thread`, `no_wait_when_caller_may_not_wait` (L1) |

**Coût éteint, en un mot.** Des constantes de noms, trois champs de déclaration, un champ d'auteur de
8 octets dans la portée d'un pas ; aucun module de P3b, P6, P6b, P7 ni P8 n'est présent dans un jeu
solo livré qui ne les prend pas.

**Ce que les mesures ont tranché, et ce qu'elles laissent ouvert** (fiche
`docs/plan/P1-bancs-preparatoires/commandes.md`, « Dépouillement des bancs 1 et 2 » ; résultats
`bench/resultats/P1/prep-commandes-*.json`, reportés à leur place à la passe de cohérence du
2026-11-19). Les chiffres valent **pour la machine de mesure seulement** (M2 Max, macOS ; DEC-148) ;
les bancs 1, 3 et 4 ont tourné sur une machine qui n'était pas au repos :

1. **Le budget « réveil côté frame ≤ 5 µs au p99 »** (§5, §6, §12) n'est tenu par **aucun moyen sûr
   mesuré** : le coût de l'appel au p99 va de 6,7 à 29 µs selon le moyen et la cadence (`unpark` :
   12,0 / 11,3 / 6,8 µs à 60 / 120 / 1 000 réveils par seconde ; `mio::Waker` : 12,8 / 11,8 / 6,9 ;
   octet sur socket : 29,1 / 25,0 / 10,4). **À trancher par la mesure** (DEC-223, point M1
   ci-dessous) : le budget absolu reste 5 µs, écrit « manqué » avec son chiffre ; s'il l'est encore
   au calme, il revient au mainteneur avec la mesure.
2. **Le choix de forme** (§3.1.1) : la règle commune donne **B**. Les trois formes tiennent
   l'aller-retour et toutes leurs comparaisons sont dans le bruit ; la taille de l'exécutable
   départage : **B ajoute 17 472 octets** (17,1 Kio), A 67 808 (66,2 Kio), C 101 008 (98,6 Kio),
   sur un témoin de 302 432 octets (`prep-commandes-compilation`, `rules.c_host_forms`) ; le build
   `release` à froid de B est aussi le plus court (3,34 s, contre 4,04 s pour A et 5,96 s pour C).
   B **tient le relais** (+10 µs au p99 à 256 octets, pour 200 µs permis) ; A le manque (+560 µs, la
   queue de son écrivain). **Retenue : B** ; la latence de son réveil est à trancher par la
   mesure (point M2). (La version précédente de ce point inversait les tailles de A et de B.)
3. **Domaine Unix ou TCP** (§3.1.1, §3.9.1) : lue avec DEC-130 sur les médianes, la règle donne
   Unix pour A et C ; **pour B, TCP** (à 64 Kio, au-delà du bruit). Le design garde Unix pour la
   sécurité (pair vérifié) et le dit ; la combinaison que DEC-130 demande de chercher est prise par
   défaut : tampons agrandis, `link.socket_buffer_bytes` = 256 Kio (point M3).
4. **Sous Windows, le défaut est la prise de domaine Unix par `uds_windows`, TCP en repli** (§3.1.1,
   §3.9.1, §3.17, T-PIL-9, DEC-189). Le repli TCP, mesuré ici, ne vaut pas mesure sous Windows :
   cœurs saturés, TCP a sur cette machine un p99 de 14,4 à 24,0 ms à 256 octets, au-dessus d'un
   pas ; `uds_windows` et TCP restent à mesurer **sous Windows** ; aucun verdict d'après cette
   machine.
5. **`link.thread_class = economy`** (§9.4) : cœurs saturés, toutes les formes dépassent un pas au
   banc 1 (45 à 83 ms au p99, témoin compris), le réveillé en `economy` affamé ; le défaut reste
   `economy` jusqu'à la mesure en `standard` sous cœurs saturés (point M4).
6. **Pages MCP pré-sérialisées** (§3.12.2) : **retenues** ; `schemars` hors du moteur : **justifié
   aussi par la compilation** (§3.3.1, §10). Plus rien n'attend sur ces deux points.


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-144, DEC-145, DEC-148,
DEC-150, DEC-152, DEC-154, DEC-170, DEC-180, DEC-181 ; les lignes T-PIL-4 à T-PIL-9 et T-DOC-5
(sa part) de `docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » de
`etude-p1-commandes-reglages-scene.md`, `etude-debug.md`, `etude-equipe.md`,
`etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-audio.md`. Le
design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-154, T-PIL-4 : `rmcp` | §3.12.2, §8 | épinglé `=3.11.0` ; trait `McpHost` ; serveur minimal en plan B ; correction de la ligne « premier rang » ; conformité à la fin de L4 ; contexte de trace | `parity_mcp_schemas` (deux serveurs), `trace_context_reaches_profiler_zone` |
| DEC-152, T-PIL-5 : texte non fiable, outil nouveau | §3.9.4 (nouvelle), §8 | `x-t3dd-untrusted` sur tout texte de données ; aucun dans une description ; un outil apparu depuis la génération vue par la connexion demande une personne | `every_text_result_field_classified`, `untrusted_text_never_in_descriptions`, `new_tool_needs_approval`, `untrusted_marked_on_all_surfaces` |
| T-PIL-6 : qualité de la recherche | §3.12.2, §9.4 | BM25 et table de synonymes réglable | `prep-commandes-recherche` |
| T-PIL-7 : OpenAPI 3.1 et complétion | §3.12.1, §3.12.3, §9.1 | `catalog_to_openapi`, `http.get_openapi`, `http.export_openapi`, `GET /openapi.json` ; `cli.get_completions`, complétion dynamique | `openapi_covers_catalog`, `completions_cover_catalog` |
| T-PIL-8 : nombres de 64 bits | §3.3.1 | texte décimal au-delà d'une plage de ±2⁵³, sur les trois surfaces | `u64_roundtrip_on_all_surfaces` |
| T-PIL-9, DEC-154, DEC-148, DEC-189 : AF_UNIX sous Windows | §3.9.1, §3.17 (nouvelle) | domaine Unix par `uds_windows` (MIT), mesuré contre TCP, TCP en repli, comme DEC-189 l'a retenu ; pair non lu (pas d'`unsafe`) | `prep-commandes-socket-windows` (conçu sans être mesuré) |
| DEC-143 : fusion | §3.12.1, §9.3 | verbe `merge` ; point d'entrée `t3dd merge-driver` ; l'outil lie `t3dd_scene` sans son option `engine` et `t3dd_settings` | `merge_driver_entry_point` ; tests de `scene.md` |
| DEC-151 (pour `ecs.md`) | §9.3 | verbe `move` (`entity.move`) | parité |
| DEC-144, DEC-170, DEC-180 et l'étude audio : domaines réservés | §9.3 | `anim`, `audio`, `npc`, `nav`, `crowd`, `debug` (avec `inspect`, `trace`, `replay`, tous au module `debug`), `console`, `render`, `net` (DEC-147) ; `RESERVED_DOMAINS` avec leur propriétaire, mot pour mot la liste des modules de `core.md` §3.2 ; noms anglais pour P6d | `reserved_domain_refused`, `extra_domain_owned_by_its_module` |
| DEC-188, accord avec `core.md` §3.15 : `project.validate` | §9.2, §12, §14 (L6) | la commande est définie ici : elle refuse un projet qui garde une table `[[merge_conflict]]`, des marques de conflit textuelles ou un fichier illisible ; outil sans hôte, `observe`, statut de sortie non nul ; `scene.md` §3.19 renvoie ici | `project_validate_refuses_merge_conflict`, `project_validate_refuses_text_marks` |
| DEC-144 : un seul fil | §3.9.4 | l'accès distant de plus tard est le même fil `t3dd.link.v1` | — |
| DEC-181 : travaux longs, reprenables | §3.7.1, §9.1, §9.4 | `resumable` (`none`, `in_process`, `checkpoint`), `job.pause`, `job.resume`, points de reprise | `job_*` |
| DEC-181 et l'étude audio : dates sur une autre base | §3.16, §9.1 | `target` à quatre formes (pas, temps d'une séquence, échantillon audio, code temporel) ; l'échantillon est un `RationalTime` à la cadence de l'appareil (vocabulaire définitif de `core.md`), plus de `u64` provisoire ; trait `TimeBase` ; `command.time_base.list` | `sequence_dated_command_applied_at_its_step`, `sample_dated_command_applied_at_its_step`, `undeclared_time_base_refused`, `sample_rate_mismatch_refused`, `timecode_format_mismatch_refused` |
| étude audio : un son par événement nommé | §3.16 | aucun chemin de fichier en argument d'une commande de jeu ; domaine `audio` réservé | `play_input_refuses_path_argument` |
| DEC-142, DEC-148 : chemins par plateforme | §3.17 (nouvelle) | table capacité, chemin, repli, état | — |
| techniques | §8 | lignes T-PIL-4 à T-PIL-9, T-DOC-5 | — |

**Ce qui n'est pas repris, et pourquoi.** « Cibler un ensemble de machines » (une commande, N nœuds,
le même pas) reste à P9 et P9c (`etude-usages-hors-jeu.md` §9.5 : plus tard). Le texte recopié
borné par `«untrusted:…»` est une aide pour un client qui ne lit pas le schéma, pas une garantie :
la vraie défense reste la confirmation des classes `destroy` et `external` et l'accord pour un
outil nouveau.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux ; la marche à deux pistes appariées sert l'hébergement par un joueur, le
test local à plusieurs et les tests qui prouvent que solo et multijoueur s'accordent, pas le
jeu solo livré. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md` (« Un seul
serveur, trois tailles »), l'étude `docs/references/etude-multijoueur.md` (techniques, et
bibliothèques Rust). Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| commande de jeu | champ de déclaration `play` (`none`, `input`) et ses contraintes (`track`, `control`, `alloc_free`, arguments `Copy` de 64 octets au plus, compte écrit) | §3.3 (table) ; §9.4 (constantes) |
| estampille | `player` posé par la porte d'après la liaison de la source, jamais par l'appelant ; `source` (gardée telle quelle dans une copie appariée ; dérivée `(rejeu, source relevée)` dans un rejeu) ; `seq` toujours présent, posé à l'acceptation par le propriétaire de la source ou donné par l'émetteur ; `target_tick`, `origin` ; `sub_step` réservé ; le couple `(source, seq)` unique de bout en bout | §3.5.1 (fin de l'étape 4), §3.5.2 (`stamp`), §3.16, §4 |
| une place par contrôle | l'origine `network` à l'étape 2 ; l'estampille à la fin de l'étape 4 ; joueur, doublon `(player, source, seq)`, quota, pas visé au nœud 1 seulement | §3.5.1, §3.16 |
| une porte | l'origine `network` passe par `Registry::call` et toutes ses étapes ; la copie appariée est un raccourci intérieur au processus (`PairQueue`, voies `SpscRing`, place réservée avant d'appliquer, estampille copiée sans changement, option `paired-tracks`), dont l'autorité refait les contrôles du nœud 1 ; `PlayInput` n'est pas scellable, la table des voies garde le raccourci | §3.5.1, §3.16, §4, §7 (D12) |
| joueurs | `PlayerId` du socle, jamais réutilisé dans un monde ; table des joueurs par monde (un écrivain : le nœud 1) ; liaisons par source (un écrivain : le thread de la source) ; joueur 0 créé à la naissance d'un monde où l'on joue sur la machine ; domaine `play` du socle et cinq commandes | §3.16, §9.1, §9.3, codes et sujets |
| bornes | `command.play.max_players`, `pending_capacity`, `seq_sources_per_player` (places rendues quand la source finit), `pair_queue_capacity`, `log_capacity` ; travail du nœud 1 borné ; tri sur place sans allocation, sur une clé unique ; bornes lues dans les réglages de la piste (`BoundaryInput::play_limits`) ; doublon plus ancien que la fenêtre refusé | §3.16, §9.4 |
| quotas | `command.play.max_per_second` (hypothèses écrites), `max_per_tick` (`auto`), `max_lead_ms` (qui donne aussi la profondeur de retour, REG-6), `late_policy` ; `simulation` | §9.4 |
| systèmes | une commande `input` d'un système n'est ni copiée ni journalisée ; la rafale la rejoue par l'étape (a) | §3.16 |
| file appariée | capacité dérivée de deux lots du miroir (`frame.sim.max_ticks_per_job`), rattrapage compris ; réservation après les contrôles du miroir, place rendue si le gestionnaire échoue (`cancel`) ; partage de `command.play.log_capacity` entre les voies écrit ; relevé à trop de sources dit avant le rejeu ; `play.player.add` en attente dans une paire jusqu'à l'application | §3.16, §4, §9.1, §9.4, §12 |
| rejeu et resimulation | le relevé et les scripts portent l'estampille entière, `source` et `seq` compris ; un rejeu prend des sources dérivées `(rejeu, source relevée)` ; journal des actions (`PlayLog`, option `rollback`, tenu par `frame-L9`) ; distinction avec `history.undo` | §3.16, §4 |
| codes | domaine `play` : `play.rate_limited`, `play.too_early`, `play.too_many_pending`, `play.duplicate`, `play.unknown_player`, `play.too_many_sources`, `play.too_many_players`, `play.pair_queue_full`, `play.not_an_input` ; `command.not_from_remote` | §9.1 |
| serveur pilotable | `link` nomme l'hôte `server` (PIL-5) ; l'exploitation à distance à P9b et au module `console` (DEC-144) | §3.16 |
| preuves | vingt tests, et la partie « porte » de `bench/session-solo` (`frame.md`) pour le coût nul en solo | §12 |
| techniques, état de l'art, export, alternatives | `T-NET-1` (préparé) ; une ligne d'état de l'art ; les actions de jeu à l'export ; quatre alternatives rejetées | §8, §11 |
| lots | aucun lot nouveau : `commandes-L1` (tout le code des options `rollback` et `paired-tracks` de la crate y est) et `commandes-L2` ; les réglages `command.play.*` sont déclarés par la façade (`core-L7`, `CommandCoreSettings`) | §14 |

**Demande à P9 (`reseau.md`), écrite ici pour qu'elle ne se perde pas.** Le brief de P9 nomme
une surface « session : héberger, rejoindre, quitter ». Le domaine `session` est déjà au socle
(la session de pilotage : `session.info`, `session.export_script`) : P9 prendra le domaine de
son module (`net.*`) et les verbes de la liste fermée de §9.3 (par exemple
`net.session.open` pour héberger, `net.connection.open` pour rejoindre, `net.session.close`
pour quitter), ou demandera un verbe de plus par amendement de ce design.

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les réponses sont écrites sous chaque question (« Questions pour le mainteneur », plus bas).
Ce design reste soumis : les bancs préparatoires passent avant la porte (DEC-107), et
aucun `[à mesurer]` n'est levé ici.

| Réponse | Ce qui change | Sections touchées |
|---------|---------------|-------------------|
| Q1, conseil suivi (DEC-108) : outils de référence MCP et UTCP lancés hors du dépôt à chaque fin de chantier | l'essai d'interopérabilité devient une étape de fin de chantier, publiée au rapport | §3.12.3, §12, §13 (Écarts) |
| Q2 et Q6 (DEC-113) : deux sorties à la préparation d'un jeu livré, « test » et « production » | `link` pris par défaut avec la marque `test` de `core.md` ; « test » le garde, éteint au lancement, avec les explications ; « production » retire `link` et les explications ; la sortie se choisit à chaque préparation ; « ajuster module par module » est lu comme changer la marque d'un module dans le projet (`project.module.set`), `link` gardé en « production » par la marque `all` et sans textes (test `kept_link_without_texts_is_typed`) : **lecture de l'architecte, à confirmer par le mainteneur** (confirmée depuis : DEC-224, question A (a)) ; les explications suivent l'option `t3dd-test` ; demande à `editeur.md`, exigence pour `application-native.md` | §2 (`Q-8`), §3.1.1, §3.2, §3.2.3 (nouvelle), §3.3.1, §7 (`AUT-F14`), §9.1 (`session.info`, `command.get_catalog`), §9.2, « Dans l'éditeur », §12, §13 (demandes), §14 (L1, L8) |
| Q3, Q4, Q5, conseil suivi (DEC-108) | rien dans le corps : il appliquait déjà le conseil | §13 (Écarts : Windows) |
| DEC-110 : fenêtre des modules dans l'éditeur, chaque clic une commande `project.module.*` | la surface est vérifiée geste par geste ; la liste, la description et le changement de marque d'un module pris, qui manquaient, sont ajoutés par `core.md` (`project.module.list`, `describe`, `set`) ; l'éditeur fédère les commandes de l'outil `t3dd` | §3.2.2 (nouvelle), §9.2, « Dans l'éditeur », §12, §13 (demandes) |
| DEC-116 : un nouveau jeu avance à 120 pas par seconde | la règle « cœurs saturés » est exprimée en durée d'un pas à la cadence par défaut (8,3 ms, et non plus 16,7 ms) ; les exemples chiffrés le sont à 120 ; les réglages restaient en fractions du pas | §5, §6, §9.4, §12 |
| `docs/plan/P1-lots.md` (§3.3, §4 points 5, 6, 10, 11, 13, 18, 20) et décisions de l'agent qui conduit le chantier | §14 réécrit avec les identifiants de lots (`commandes-L1`…, `core-L6`, `ecs-L1`, `ordonnanceur-L2`, `reglages-L1`…) ; chaîne sans boucle `commandes-L2` → `core-L6` → `commandes-L3` ; `core-L8` sans dépendance vers l'outil, branchement des `project.*` à `commandes-L6` ; `core-L0` (et `core-L0b`) seuls auteurs de `[workspace.dependencies]` ; l'exemple à `core-L7`, qui crée vides les trois fichiers de `commandes-L8` (dont le script `commandes-demo.jsonl`) ; les réglages de `t3dd_command` déclarés par la façade (`CommandCoreSettings`) et passés en valeurs (`CommandSettingsValues`, `apply_settings`), ceux de `link` et de l'outil par leur crate | §4 (`RegistryBuilder::new`, `apply_settings`), §9.4 (qui déclare), §13 (demandes à `core.md`, `reglages.md`, `frame.md`), §14 |
| Décision de l'agent qui conduit, après `frame.md` : au nœud 1, l'étape 1c (nouvelle version de réglages appliquée au monde) vient après `apply_surface_writes` | une version appliquée au pas k règle `BoundaryInput::budget` à la frontière du pas k+1, comme le dit `settings_applied_next_boundary` | §9.4 (qui déclare), §13 (demande à `frame.md`) |
| Demandes D2 et D4 de `workspace.md` §15.16 (amendement du lot d'outillage LT) | tests de parité et `dev_federation` marqués `#[ignore = "run by the command-parity step"]`, lancés par l'étape `command-parity` ; domaines du socle, de l'outil et `dev` publiés comme constantes de `t3dd_command`, lues par `dev.crate_graph.check` | §9.3, §12, §14 (`commandes-L1`, `L6`, `L7`) |
| `docs/plan/P1-lots.md` §4, points 27 et 33 | `commandes-L7` attend `core-LT3` (LT en six passes à cette date ; sept depuis DEC-136) ; `commandes-L2` attend `core-L0b` (`syn`) ; le nom `CommandCoreSettings`, ses deux points d'entrée et les trois fichiers de `commandes-L8` sont écrits dans `core.md` : demandes passées à « fait » | §13 (demandes à `core.md`), §14 |
| Lecture de conformité courte (trois mineurs) | `core-L0` et `core-L0b` nommés seuls auteurs de `[workspace.dependencies]` ; la capacité de l'anneau des deux réglages chemins devient la constante `PATH_SETTING_SLOTS` (4, la dernière valeur l'emporte) ; une parenthèse fermée | §4 (`apply_settings`), §9.4 (constantes), §13 |
| Résultats de `prep-scene-formats` (`bench/resultats/P1/prep-scene-formats.json`, `6515a8d`, DEC-124), demande de `scene.md` §13 | `persist.sync` : défaut `full`, origine la mesure (16 fichiers de 1 Mio en 77,2 ms, EIQ 6,6, sous 200 ms), plus `[à mesurer]` ; `rustix` sort des dépendances, et `once` du réglage ; coût de la synchronisation des dossiers publié (dans le bruit à 16 et 256 fichiers, +4,9 ms pour un fichier) | §3.4.1, §9.4, §10, §11, §12, §13 (ce qui n'a pas pu être vérifié) |
| `scene.md` Q1 et `reglages.md` Q6, conseil suivi (DEC-108) | le module `scene` et le refus d'une écriture de réglage par un système ne sont plus « sous réserve » | §9.2, §9.3, §13 (ce qui reste à accorder, réponses à `scene.md`) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_link` (couche 5, un module : `link`) | une crate de plus au squelette (DEC-015 le permet) | le point d'entrée de l'hôte et son client ne doivent tirer ni `clap` ni `rmcp`, et l'hôte ne doit pas dépendre du terminal ; sans elle, chaque hôte lierait la pile MCP |
| `schemars` non retenue pour nos crates | §10 | une seule réflexion |
| Accès hors de la machine non livré en P1 | aucun usage en P1 | PIL-9 est tenu en le refusant tant que TLS et les jetons à portées n'existent pas |
| La ligne de commande de `cargo xtask` change ; les commandes de modules que `core.md` plaçait dans `cargo xtask` passent à l'outil `t3dd` (`project.module.*`) | les documents et la CI qui l'appellent | un vrai jeu vit hors du dépôt du moteur, où `cargo xtask` n'existe pas ; amendement de `workspace.md`, lot d'outillage de P1 |
| Le schéma du manuel UTCP est écrit par nous | il peut s'écarter de la spécification | la spécification n'en publie pas ; l'écart se voit à chaque fin de chantier, quand la bibliothèque de référence est lancée hors du dépôt (question 1, DEC-108) |
| **Fermé le 2026-11-30 par DEC-270** (ce n'est plus un écart : une exception écrite à PIL-9, décidée par le mainteneur, question 11). L'écart déclaré par l'amendement 43 points 63 et 66 (« des commandes sans retour par nature ») est levé : chaque commande sans retour est nommée, design par design, au recensement de la fin du §15 (amendement 43, point 73), porte la marque `no_way_back` que `check_decl` exige, et celle qui fait perdre le travail d'une personne attend son accord (§3.9.2) | une marque déclarée, un contrôle au gel, une confirmation forcée pour `loses_work` ; un peu de mémoire pour le retour du rembobinage (`frame.md` amendement 24) | la réponse du mainteneur : « Oui, avec avertissement et accord » (DEC-270) |
| Sous Windows, aucune identité du pair sur la connexion locale | le jeton seul protège | un tube nommé réservé à l'utilisateur demande un appel non sûr (§3.9.1) ; accepté par le mainteneur (question 5, DEC-108) |
| Conventions des arguments (Q-3 de l'étude) choisies par ce design : angles en degrés, unités déclarées par champ | une conversion à la lecture | ce qu'écrivent une personne et un agent ; aucune spec ne le fixait (DEC-090 : pratique des éditeurs 3D) |

### Risques

- `rmcp` publie souvent (3.7 à 3.11 en quatre semaines) : version épinglée exactement (`=3.11.0`),
  montée de version dans un lot à part, conformité relancée.
- La spécification UTCP est marquée brouillon et son écosystème est petit : le manuel
  reste généré, donc il suit une nouvelle version par un changement de la génération.
- Ce design dépend de cinq designs écrits en même temps (attentes ci-dessous) : un
  désaccord se règle par amendement avant validation.
- Windows (socket de domaine Unix par `uds_windows`, boucle locale TCP en repli, jeton, dossier
  `%LOCALAPPDATA%`, qualité de service) et Linux (`$XDG_RUNTIME_DIR` et son repli) : spécifiés,
  vérifiés seulement par la CI.
- La forme B retenue sert toutes les connexions sur un seul thread : une connexion qui envoie
  beaucoup retarde les autres d'autant ; `link.max_connections` le borne, et l'outil `t3dd`
  rassemble les agents sur une seule connexion.

### Seconde lecture de conformité (`1b13345`)

Les quatorze écarts de la première lecture sont confirmés corrigés. Restaient §3.4.1 et
quatre phrases, corrigés ici : (A) avec `full` et `once`, la fiche de reprise, les copies
gardées et les temporaires sont rendus durables avec leurs dossiers **avant** le premier
renommage (macOS, Linux), et `none` n'a plus qu'une promesse, la même partout ; (B) la réserve
et les fiches vivent dans un dossier de données de l'utilisateur, plus dans un cache ; (C)
`persist.backups_kept` va de 1 à 100 ; (D) la synchronisation des dossiers est dite « avec
`full` et `once`, sous macOS et Linux », la scène n'a plus de fiche à elle, P1 a une commande
`destroy` (`scene.changes.clear`), et l'écrivain réfléchi de `t3dd_reflect` porte le nom `ValueToSerde`.

### Modèle de menace

Ce que les protections de §3.9 arrêtent : sur la prise de domaine Unix, un autre utilisateur de la machine (dossier privé
en 0700, pair vérifié, jeton) ; une page web (boucle locale littérale, `Host`, `Origin`,
jeton) ; un agent qui n'a que des outils MCP, HTTP ou UTCP (portées, confirmation,
`approve` jamais accordé à ces surfaces) ; une erreur (essai à blanc, annulation, copies
gardées, clé de requête). Ce qu'elles n'arrêtent pas : **un agent qui a un shell sous le
compte de l'utilisateur vaut l'utilisateur** — il lit le jeton, ouvre un pseudo-terminal
pour `t3dd confirm`, ou efface des fichiers sans passer par le moteur. Contre lui, seule une
protection hors du moteur vaut : le bac à sable de l'agent. Le moteur le dit au lieu de
promettre plus : la confirmation au terminal protège contre l'erreur, pas contre la
malveillance d'un processus de l'utilisateur. **La boucle locale TCP** (sous Windows toujours, d'ici la réponse du mainteneur sur DEC-189 ; sous les autres systèmes en repli de `unix_then_tcp` ou par `link.local_transport = tcp`) n'a pas ces protections : tout processus de la machine, de tout utilisateur, peut se connecter. Sans le jeton, il n'appelle rien. Il peut **empêcher** une attache tant qu'il ouvre des connexions plus vite qu'un client ne salue ; le salut lu dès l'acceptation (amendement 43 point 14) rétrécit cette fenêtre sans la fermer. S'il prend le port avant le client, il reçoit le jeton de ce client ; avec lui, il appelle comme l'utilisateur, avec les portées d'un terminal s'il se dit terminal, `approve` compris. La protection du dossier du jeton sous Windows (le code ne la lit pas) et la sécurité de liaison du système sont `[à vérifier : machine Windows]`. La prise de domaine Unix n'a aucun de ces risques pour un autre utilisateur : le dossier en 0700 et le pair vérifié avant toute place les arrêtent. **Un agent qui n'a que des outils ne se donne pas de droits par un réglage ni par un fichier de réglages** (renvoi du 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité ; amendement 43 point 88) : l'écriture d'un réglage marqué `admin`, une écriture par chemin vers un fichier gardé (le fichier du joueur, les fichiers de l'auteur où s'écrit un réglage marqué, `backup:`, `checkpoint:`, les fichiers que nomme `--settings-file`) et la reprise d'un lot interrompu attendent une personne pour qui n'a pas `admin` ; une relecture refusée laisse au fichier du joueur ce que la personne y a écrit. Ce que la règle ne voit pas, que pose la personne ou le système, jamais un agent qui n'a que des outils : un lien de dossier qu'une personne a posé sous le projet ou le dossier de travail vers un dossier gardé (aucune commande ne crée de lien symbolique ni de jonction ; les copies gardées sont des liens durs, faits par le moteur sous `backup:`), un dossier atteint par deux chemins sans lien (montage lié, firmlink de macOS), un nom court posé à la main sous Windows, les liens d'un dépôt cloné, et un nom court sans `~` d'un système de fichiers qui ne suit pas la convention de Windows (`[à vérifier : machine Windows]`).

### Accord avec `core.md`

Relu le 2026-11-17 dans sa seconde passe (sa table « Accord avec `commandes.md` », §13) :
`core.md` a repris les dix points demandés par la passe précédente de ce design — surfaces
en outils et `link` seul module, noms et sujets, classes d'effet, outillage des modules
dans l'outil `t3dd` (logique dans `t3dd_project`), métadonnées (`extra-domains`, état
initial par profil) et annuaire, `IdSource` et `id.session_seed`, `UtcTime`, journal
(numéro au rangement, lecture sans verrou partagé avec la frame, crochet du service),
`ErrorCode` et message sans allocation, comptage par thread (`allocation-counter`),
`ModuleDeclarations::commands`. Le seul point qu'il laissait ouvert, **où vivent les
arguments des commandes envoyées par les systèmes**, est tranché au tour d'accord final
(point 5) : dans `DeferredWriter` d'`ecs.md`, avec la clé d'ordre des changements différés,
lus par `World::drain_sent_commands` (§4, §6) ; plus aucune arène de frame.

Ce que ce design attend encore du socle : `SequencedRing` (un écrivain, lecteurs sans
verrou) pour les anneaux des sujets et le relevé des appels ; `BoundedQueue` pour les
files ; `SessionCounter` pour les compteurs d'invocation par source (§3.15) ;
`ContentHash` pour l'empreinte du catalogue. Et, à la suite de cette passe, les demandes
listées plus bas (« Demandes aux autres designs »).

### Réponses aux « Attendu de `commandes.md` » des autres designs

**`frame.md` (§13, huit points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | frontière = étape 1 du pas, dans le lot ; en pause, lot à zéro pas | acceptée (§5) : nœud exclusif « frontière et horloge », puis nœud parallèle « lectures de la frontière », dans le graphe du pas fixé au tour d'accord final |
| 2 | `WakeHandle::wake()` comme poignée de réveil | acceptée |
| 3 | `applied_at_tick`, `BoundaryInput { tick, track }` | acceptée (§3.5.2, §4) |
| 4 | budget pour les seules commandes des surfaces | acceptée (§5) ; le budget devient une fraction du pas (DEC-105) |
| 5 | les commandes des systèmes = paramètre de système avec un `FrameBuffer` par système et par voie | acceptée dans la forme du tour final : `DeferredWriter` d'`ecs.md`, lu par `World::drain_sent_commands` au nœud 1 du pas suivant (§4, §6) |
| 6 | une commande nomme sa piste ; les globales acceptées à la piste principale, exécutées au point de service | acceptée (§3.15), dans la forme du tour d'accord final : exécutées dans le lot de service, sur les workers |
| 7 | un script rejoué remet chaque appel à son pas | acceptée (§3.8.3) |
| 8 | `frame.set_fixed_step` remplacé par `frame.sim.rate_hz` | acceptée (§9.2) |

**`ordonnanceur.md` (§13, six points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `BackgroundRunner` implémenté par `JobRunner` ; `JobTask` porte la fermeture, l'annulation, la progression ; `should_yield` | acceptée (§5) |
| 2 | threads `t3dd-link-*` par `spawn_dedicated` (`Economy`, pile), un par connexion en forme A, bornés par `task.max_dedicated_threads` | acceptée (§5, §9.4 `link.thread_class`, `link.thread_stack_bytes`) ; le contrôle au démarrage du module suit la forme retenue : avec B, le point d'entrée a **un** thread dédié, qui doit rester sous `task.max_dedicated_threads` (la forme A en aurait demandé `link.max_connections` + 2 ; passe de cohérence) |
| 3 | réveil de la boucle en pause par `WakeHandle` | acceptée |
| 4 | les commandes des systèmes dans un `FrameBuffer` (`WorkerLocal` proposé) | tranché au tour final : `DeferredWriter` d'`ecs.md`, une voie par participant et une case par bloc, avec une clé d'ordre déterministe ; `WorkerLocal` n'est pas employé ici |
| 5 | `t3dd_tasks` dépend de `t3dd_command` pour déclarer `task.*` | acceptée (§9.2) : `t3dd_command` ne dépend d'aucune crate de couche 1 qui déclare des commandes, donc pas de cycle |
| 6 | ses codes du domaine `task` dans la liste fermée | acceptée : déclarés par `t3dd_tasks` avec ses commandes |
| — | la frontière en nœud exclusif, les lectures en nœud parallèle | acceptée : `NodeKind::Exclusive` (`ExclusiveTask`, `&mut` sur l'entrée) puis `NodeKind::Parallel` (`FrameTask`, une `StorageShare` tenue depuis la construction) (§5), construits par `t3dd_frame` ; le coût de la barrière attend sa mesure (`bench/ordonnanceur`) |

**`ecs.md` (§13, six points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `WorldAccess` défini dans `t3dd_command`, conversion vers `Any` ; lectures parallèles, écritures en série ; accès aux ressources par fermeture (`with_resource`, `with_resource_mut`) | acceptée (§4), avec les deux signatures d'`ecs.md` §3.16 ; le trait se scinde en `WorldRead` (`with_resource`, `as_any`) et `WorldAccess: WorldRead` (`with_resource_mut`, `as_any_mut`), pour que le nœud de lecture, qui tient une `StorageShare`, présente aux lectures un `&dyn WorldRead` (demande ci-dessous) |
| 2 | le rédacteur de schémas lit `TypeDesc` et `FieldDesc` ; documentation au niveau « textes » seulement | acceptée (§3.3.1) |
| 3 | une seule source des noms : lecture par la réflexion (voie a) ou `serde` à côté (voie b) | tranché au tour final (point 6) : `ReflectSeed` et `ValueToSerde` dans `t3dd_reflect`, `serde_json` dessous ; `TypeDesc::default_value` exigée, refus à l'enregistrement (§3.3.1) |
| 4 | niveau « textes » dans un jeu livré : choix du projet, le catalogue le dit | acceptée (§3.3.1) ; tranché par le mainteneur (question 6, DEC-113) : les textes suivent la sortie de la préparation, inclus en « test », retirés en « production », ajustables à chaque préparation (§3.2.3) |
| 5 | `control` pour le monde vivant, `edit` pour `scene.*` ; `ObjectRef` résolu par `World::find_stable` ou par `scene.md` | acceptée ; formes d'`ObjectRef` de `scene.md` §3.8, reprises en §3.8.4 |
| 6 | commandes `alloc_free` de l'ECS : `system.enable`, `system.disable`, `component.enable`, `component.disable` sur une entité | acceptée : elles entrent dans `boundary_allocates_nothing` |

**`reglages.md` (§13, huit points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | domaine `setting` du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans `scene` | acceptée (§9.3) |
| 2 | un gestionnaire `control` ou `persist` atteint `&mut SettingsRegistry` et le publieur | acceptée dans la forme du tour final : les écritures de réglages sont `scope = global`, exécutées par le nœud S1 du lot de service, seul à écrire le registre (§3.15) ; un système ne peut pas en envoyer une (refus à la compilation, et `not_sendable_from_system` sur les chemins dynamiques, §3.5.3, §4) ; l'enveloppe d'une écriture de réglage porte le numéro de version du registre (champ `warnings`/`result` défini par `reglages.md`) |
| 3 | verbe `reload` | accepté (§9.3) |
| 4 | avertissements typés `setting.masked`, `setting.clamped`, `setting.module_off`, `setting.pending_reload`, `setting.lost_at_close`, `setting.module_absent_kept`, `setting.profile_replaced` | acceptée : `warnings` de l'enveloppe porte des codes `domaine.raison`, déclarés comme les codes d'erreur, dans la même liste fermée |
| 5 | mots-clés `x-t3dd-*` au rédacteur de schémas ; schéma des réglages construit une fois, en cache par empreinte | acceptée (§3.3.1) |
| 6 | le banc de parité permet d'appeler une commande par chacune des trois surfaces dans un test | acceptée : `t3dd_cli` expose aux tests un appel par surface (terminal, MCP, UTCP) sur un hôte de test ; il sert C-8 et l'aller-retour de C-9 |
| 7 | table des réglages : sources et écrivain, prises d'effet dans ses mots, `link.enabled` en double, domaine `surface` absent, un `writer` pour chacun | acceptée (§9.4) : table refaite, `link.enabled` retiré (`module.link.initial_state` avec `by_host`), `surface.*` devient `link.confirm_classes`, `http.confirm_classes`, `mcp.confirm_classes` |
| 8 | l'outil `t3dd` lie `t3dd_settings` avec ses propres sources | acceptée (§9.4) |

**`core.md`.** Tout est accordé (ci-dessus).

**`scene.md` (§13, sept points).**

| # | Demande | Réponse |
|:---:|---------|---------|
| 1 | `StepSink`, `UndoEntry`, la pile par document générique et `history.*` dans `t3dd_command` | acceptée (§3.8.2, tour final point 10) : la forme d'`UndoEntry` est la sienne (§4 de `scene.md`), plus `DocumentAccess`, `RecordedStep` et `NoDocuments` |
| 2 | le domaine `scene` au module `scene` | acceptée ; le mainteneur a suivi le conseil de la question 1 de `scene.md` (module au choix pris par défaut, DEC-108) (§9.2, §9.3) |
| 3 | les verbes `undo`, `redo` | acceptée (§9.3) |
| 4 | `EditCtx` : source d'identifiants du contexte, état du module, monde de la piste visée, geste ouvert | acceptée (§3.8.1) ; l'état du module est une ressource du monde de la piste |
| 5 | une commande de fond dont la fin passe par la frontière et le lot de service avant de répondre | acceptée (§3.7.1, « suite interne ») |
| 6 | un `StepSink` vide sans module de documents | acceptée : `NoDocuments` (§3.8.2) |
| 7 | `expect_revision` et `expect_objects`, généraux pour toute commande `edit` | acceptée : champs de l'enveloppe d'appel, vérifiés par `DocumentAccess::check_expectations` (§3.8.2) |
| — | formes textuelles d'`ObjectRef` | acceptées telles quelles (§3.8.4) |

### Ce qui reste `[à accorder]`, et ce que chacun attend

| Point | Attend |
|-------|--------|
| la forme du point d'entrée de l'hôte (§3.1.1) | **mesurée** (bancs `prep-commandes-reveil`, `prep-commandes-socket`, `prep-commandes-compilation`) : la règle commune donne B, retenue ; le budget du réveil, la latence du réveil de B, les tampons de la socket et la classe du point d'entrée (anciennes questions 7 à 10) sont **à trancher par la mesure**, chacun avec son défaut (points M1 à M4, §13, DEC-223) ; plus rien n'attend le mainteneur |
| le coût de la barrière du nœud exclusif et du nœud de lecture (§5) | une **mesure** : `bench/ordonnanceur` (« barrière ») et `bench/commandes-latence` (« frontière ») |
| la latence de la lecture des arguments par la réflexion (§3.3.1) | une **mesure** : `bench/commandes-latence` (« lecture »), banc annoncé |
| le domaine `scene` au module `scene` (§9.2, §9.3) | **tranché** : question 1 de `scene.md`, conseil suivi (DEC-108) ; plus rien n'attend |
| un système ne peut pas écrire un réglage (§4, §3.5.3) | **tranché** : question 6 de `reglages.md`, conseil suivi (DEC-108) ; le refus que ce design applique est confirmé |
| l'option `t3dd-test` du jeu qui active `descriptions` de `t3dd_reflect` (§3.2.3) | **fait** (`core.md`, cinquième passe : §3.2, §9) |
| la lecture de « ajuster module par module » (§3.2.3) | **tranché** : question A, (a), DEC-224 ; la lecture que le design code est retenue ; plus rien n'attend |
| la commande de préparation d'un jeu livré et ses deux sorties (§3.2.3) | `application-native.md` (P7) |
| la fenêtre des modules et la fédération de l'outil `t3dd` par l'éditeur (§3.2.2) | `editeur.md` (P3b) |
| les nœuds de la frontière construits par `t3dd_frame`, la table d'attente des enveloppes par piste | le texte de `frame.md` §3.7 (demande ci-dessous) |
| `WorldRead` sur la vue du nœud de lecture ; la ressource `BoundaryReads` | le texte d'`ecs.md` (demande ci-dessous) |

### Demandes aux autres designs, à la suite de cette passe

| Design | Demande | Pourquoi |
|--------|---------|----------|
| `frame.md` (`425f3ad`, §3.7) | `t3dd_frame` construit les deux nœuds de la frontière : le nœud exclusif « frontière et horloge » appelle `World::drain_sent_commands` puis `t3dd_command::apply_surface_writes` ; le nœud parallèle « lectures de la frontière » tient la `StorageShare` et appelle `boundary_read_count` (plan) et `play_boundary_reads` (exécution, avec l'échéance du budget) ; les types de ces nœuds sont à lui | sans boucle entre crates (§4) : `t3dd_command` ne nomme ni `FrameTask` ni `StorageShare` |
| `frame.md` | une table d'attente des enveloppes par piste, réservée à la création de la piste (capacité `command.inbound_capacity`) | sortie pleine (§5) : c'est `t3dd_command` qui la tient, mais sa réservation suit la vie de la piste |
| `core.md` | `TrackId(u16)` défini au socle (`t3dd_base`, avec `TickIndex`) — **accepté** (`core.md` `ee9006c`) | `BoundaryInput` nomme la piste sans dépendre de `t3dd_frame` |
| `core.md` | `journal.clear` en `control` : une marque de lecture, rien d'effacé — **accepté** | §3.4.1 : `journal.clear` ne détruit rien |
| `core.md` | le domaine `id` au singulier : `id.session_seed` — **accepté** | domaine au singulier (§9.3) |
| `core.md` | une métadonnée de module, « allumer ou éteindre exige `admin` », que `link` déclare — **accepté** : clé de manifeste `switch-scope = "admin"`, champ `switch_needs_admin` | §3.5.1, étape 4 ; §9.1 |
| `core.md`, lot L0 | la ligne `t3dd_link` de `tools/crates.tsv`, la carte régénérée, et une section « Commands » de `[workspace.dependencies]` du `Cargo.toml` racine avec les versions de §10 — **accepté** | un seul propriétaire par fichier (§14) |
| `core.md`, lot d'outillage | dans `xtask/**` : les commandes `dev.*` déclarées avec la macro, `cargo xtask catalog` et `cargo xtask call`, le portage de `bench/temps-de-build/measure.sh` (DEC-100) en `dev.build_time.run_series`, avec `bench/temps-de-build/**` ; dans `tools/check.sh` : l'étape `command-parity` ; la page `docs/help/en/tools/workspace-tools.md` mise à jour — **accepté** (son lot LT) | `xtask/**` et `tools/check.sh` sont à lui seul (§14) |
| `ecs.md` (`15dd586`, §3.16) | `World` implémente `WorldRead` et `WorldAccess` ; la vue que le nœud de lecture construit sur sa `StorageShare` implémente `WorldRead` ; la ressource `BoundaryReads` (table de lectures, état de chaque lecture en mot atomique) est rangée dans le monde de chaque piste | §4, §5 |
| `reglages.md` (`0ccf7b2`) | rien à changer : ses noms suivent la grammaire avec les deux ajouts de §9.3 (verbe `restore`, deux sous-domaines) ; pour information, `backup.restore` étend sa règle de copie gardée à tout fichier écrit par une commande | §3.4.1 |
| `reglages.md` | déclarer le fait `os.user_data_dir` (le dossier de données de l'utilisateur, §3.4.1), à côté de `os.user_cache_dir` et `os.user_runtime_dir` — **accepté** (`reglages.md` §3.6 : faits `os.user_*_dir`, fournis par la façade, `core.md` §3.7). Le repli que `t3dd_command` gardait en attendant (calculer lui-même le dossier) tombe au lot L7 de `core.md`, qui fournit le fait ; un dossier absent reste absent, et `t3dd_command` refuse alors d'écrire (`persist.no_data_dir`) | `persist.backup_dir` ne doit pas dériver d'un cache |
| `scene.md` (`35b7bf8`) | rien à changer : §3.15 reprend son texte ; `EditCtx::with_module_state` remplace `module_state` (fermeture) | §3.8.1 |
| `core.md` (DEC-110, DEC-113) | **fait** (`core.md`, cinquième passe : §3.2, §3.6, §9, table de son §13) : `project.module.list`, `project.module.describe`, `project.module.set` ; la marque à trois valeurs (`all`, `test`, `development`) ; les options `t3dd-development` et `t3dd-test` ; la clé `default-only-in`, `link` pris avec `test` ; les explications des commandes rattachées à `t3dd-test`, et dites par `check_presence` (« textes présents ou absents ») ; `check`, `check_presence` et `suggest` en `control`, puisqu'elles lancent `cargo` | §3.2.3, §3.2.2 |
| `core.md` (`core-L7`, `P1-lots.md` §4 point 20) | **accepté** (`core.md` §3.7, étape 2 ; §9, « Les réglages de `t3dd_command` » ; contenu de L7) : la façade déclare les réglages de §9.4 des domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist` dans un ensemble à côté d'`EngineCoreSettings`, les passe à `t3dd_command` à sa construction et en marche par son `settings_changed`. **Fait** aussi : le nom de l'ensemble, `CommandCoreSettings`, et les deux points d'entrée de ce design, `CommandSettingsValues` passée à `RegistryBuilder::new` et `Registry::apply_settings` (§4), sont écrits dans `core.md` §3.7 et §9 | `t3dd_settings` dépend de `t3dd_command` : le registre ne peut pas déclarer ses réglages lui-même (§9.4) |
| `core.md` (`core-L7`, `P1-lots.md` §3.3) | créer vides, dans `examples/p1-simulation`, les fichiers de `commandes-L8` : `tests/commands_end_to_end.rs` et `tests/shipped_outputs.rs` et `scripts/commandes-demo.jsonl` : **fait**, les trois sont dans la table de L7 de `core.md` (§14) | `core-L7` possède l'exemple (§14) |
| `reglages.md` | nommer `CommandCoreSettings` à côté d'`EngineCoreSettings` dans « Qui peut déclarer » (§3.3) et dans les tests de C-9 qui parcourent les ensembles de la façade | §9.4 |
| `frame.md` (`frame-L3`) | le nœud 1 remplit `BoundaryInput::budget` (budget de la frontière, délai de `busy`) depuis la dernière version de réglages appliquée au monde de la piste : l’étape 1c vient après `apply_surface_writes`, donc une version appliquée au pas k vaut pour la frontière du pas k+1 | les deux réglages `track` de §9.4 |
| `editeur.md` (P3b) | la fenêtre des modules (DEC-110) avec les gestes de §3.2.2 ; la fédération de l'outil `t3dd` dans le registre de l'éditeur (catalogue de l'outil, exécution en processus enfant, en travail de fond) ; le choix de la sortie à la préparation d'un jeu livré, qui appelle la commande de P7 | §3.2.2, §3.2.3 ; l'interface n'appelle que des commandes (§3.10) |
| `application-native.md` (P7) | exigence : la commande de préparation d'un jeu livré propose les deux sorties « test » et « production », argument `output` sans défaut, avec essai à blanc (modules présents, textes, poids publié) ; elle construit le jeu seul, au profil « jeu livré », avec `t3dd-test` seule en « test » et sans option en « production » (§3.2.3) ; elle lance `project.module.check_presence` sur le binaire produit et rend son verdict | DEC-113 |

**Les trois demandes de `scene.md` (`379ff38`, §13).**

| # | Demande | Réponse |
|:---:|---------|---------|
| a | un pas d'annulation peut répondre « à suivre » pour défaire une très grosse édition en plusieurs fois | **accepté** : `UndoProgress::Continue`, suite interne à la frontière suivante, un seul pas (§3.8.2) |
| b | une borne totale de l'historique dérivée de `memory.allowed_bytes` | **accepté** : `history.max_total_bytes`, tenue par le nœud S5 de chaque piste (§3.8.2, §9.4) |
| c | une suite interne porte un tampon par déplacement, sans copie ni allocation | **accepté** : valeur possédée de taille fixe rangée dans l'entrée de la file (§3.7.1) |

### À trancher par la mesure (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures (DEC-223). Chaque point qui dépend d'une
mesure a ici **le défaut que le design prend en attendant** — l'option la plus probable d'après
les mesures et les essais déjà faits —, **le banc qui tranchera** et **la règle qui choisira** :
l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; un écart dans le bruit garde
le défaut et se remesure ; quand chaque option gagne sur un point, on les combine (DEC-103,
DEC-130). Un p99 ne se juge pas par la règle du bruit, qui se calcule sur des médianes : il se juge
contre un budget absolu (§6). Une mesure faite sur la machine du moment ne vaut que pour elle
(DEC-148). Partout où c'était possible, le défaut est un **réglage déclaré** (DEC-105) : changer
d'option sera un changement de valeur, par amendement, pas une réécriture. Aucun point ne retient un
lot : chaque lot code le défaut.

| # | Point | Défaut pris en attendant | Banc qui tranchera | Règle qui choisira | Ce que coûte un changement |
|---|-------|--------------------------|--------------------|--------------------|----------------------------|
| M1 | coût du réveil côté frame (ancienne question 7 ; §5, §6) | `mio::Waker::wake` appelé par la frontière, une fois par pas au plus et seulement quand une réponse attend ; budget absolu **5 µs au p99**, aujourd'hui **manqué** (11,8 µs à 120 réveils par seconde, machine chargée) | `prep-commandes-reveil` remesuré au calme (la série de nuit déjà prête, DEC-223) ; puis `bench/commandes-latence`, partie « réveil », sur le vrai code (`commandes-L9`) | budget absolu, comme `ordonnanceur.md` TM-5 : tenu ou **manqué**, écrit avec son chiffre ; un budget manqué au calme revient au mainteneur avec la mesure ; entre moyens sûrs, sans verrou ni allocation, le plus rapide au-delà du bruit sur les médianes l'emporte (DEC-103, DEC-130) ; dans le bruit, `mio::Waker` reste ; un `unsafe` n'est jamais pris sans dossier ni mainteneur (DEC-083, DEC-086) | un autre moyen : la seule `OutboundWaker` de `t3dd_link` |
| M2 | latence du réveil de la forme B au-delà de 100 µs au p99 (ancienne question 8 ; §3.1.1) | **forme B** ; l'aller-retour d'une commande `frame_boundary` (≤ un pas plus 500 µs au p99, §6) se mesure à côté | `prep-commandes-reveil` remesuré au calme ; `bench/commandes-latence`, aller-retour `frame_boundary` (`commandes-L9`) | budget absolu de **100 µs au p99** pour la latence du réveil, aujourd'hui **manqué** par B (214 / 311 / 123 µs à 60 / 120 / 1 000 réveils par seconde, machine chargée) : tenu ou manqué, écrit avec son chiffre ; manqué au calme, il revient au mainteneur avec la mesure ; entre formes qui tiennent l'aller-retour `frame_boundary` (≤ un pas plus 500 µs au p99), la plus rapide au-delà du bruit sur les médianes l'emporte (DEC-130) ; dans le bruit, B reste | un lot de `t3dd_link` seul : la frame ne voit que deux files et `OutboundWaker` (§5) |
| M3 | tampons de la socket de domaine Unix à 64 Kio (ancienne question 9 ; §3.1.1, §3.9.1) | socket de domaine Unix (le pair vérifié, §3.9.1), **tampons agrandis** à l'ouverture : `link.socket_buffer_bytes` = 256 Kio (§9.4), borné par le maximum du système lu au démarrage | `prep-commandes-socket` (b), forme B, 64 Kio, remesuré avec le réglage à 0 (tampons du système), 64 Kio, 256 Kio et 1 Mio, TCP publié à côté | la valeur la plus rapide au-delà du bruit sur les médianes ; dans le bruit, 256 Kio reste ; Unix reste quel que soit l'écart avec TCP, publié (la sécurité le demande, §11) | une valeur de réglage |
| M4 | classe du fil du point d'entrée quand tous les cœurs sont pris (ancienne question 10 ; §5, §9.4) | `link.thread_class = economy` (sur cœurs libres, `standard` a réveillé B plus lentement : 681 à 1 772 µs au p99 contre 123 à 311) | `prep-commandes-reveil`, série « cœurs saturés » avec le réveillé en `standard` (réglage du banc déjà écrit), au calme | la classe dont le p99 cœurs saturés tient un pas (8,3 ms au défaut de 120 pas par seconde) ; si les deux le tiennent ou le manquent, la plus rapide au-delà du bruit sur les médianes ; dans le bruit, `economy` reste | une valeur de réglage |
| M5 | classement de `command.search` (T-PIL-6 ; §3.12.2 ; questions du banc `prep-commandes-recherche`) | BM25F (nom 2, `summary` 1,5, `details` 1, exemples 1 ; `k1` 1,2, `b` 0,75), pluriel ramené au singulier, courte liste de mots écartés, table de synonymes qui élargit la requête ; tout en réglages (`command.search.*`, §9.4) | `prep-commandes-recherche` : avant la porte, BM25 seul sur le catalogue tiré des designs (publié, ne tranche rien) ; **après `commandes-L9`**, le vrai `command.search` sur le vrai registre, premier jeu puis **second jeu** d'intentions | verdict : la bonne commande dans les trois premiers pour au moins 48 intentions sur 50, sur le catalogue réel et sur le synthétique ; sinon le classement est amendé, jamais le mode `search` ; chaque choix contre son autre option, jugé sur le **premier** jeu (le second ne sert qu'au verdict final, jamais au réglage) : les rangs sont déterministes (aucun bruit), l'option qui place plus d'intentions dans les trois premiers l'emporte, l'égalité garde le défaut | des valeurs de réglages (la table livrée n'est jamais réglée sur les intentions) |
| M6 | prise de domaine Unix ou TCP sous Windows (§3.1.1, §3.17) | `link.local_transport = unix_then_tcp` : `uds_windows`, TCP en repli | `prep-commandes-socket-windows`, quand une machine Windows existe (conçu, non mesuré) | celle de `prep-commandes-socket` (b), sur les médianes ; la sécurité départage à égalité | un fichier de plateforme (valeur du réglage) |
| M7 | les budgets de §6 et du code du moteur : frontière vide (≤ 50 ns), routage (≤ 2 µs), `describe` (≤ 5 µs), gel du catalogue de 1 000 commandes (≤ 20 ms), index (≤ 96 octets par commande), allers-retours `immediate` et `frame_boundary`, lecture des arguments par la réflexion (≤ 20 µs pour 1 Kio, §3.3.1), plan nul du nœud de lecture (§5), coût de la porte en solo (§3.16), barrière (`ordonnanceur.md`) | le code tel qu'écrit, sous ces budgets proposés | `bench/commandes-latence` (`commandes-L9`), `bench/session-solo` (`frame.md` §12), `bench/ordonnanceur` | un budget manqué est un défaut, corrigé avant de rendre le lot (DEC-080) ; une autre forme plus rapide au-delà du bruit remplace celle en place | selon le défaut ; jamais le format ni l'API |
| M8 | les réglages marqués `to_measure` au §9.4 : `command.boundary_budget_permille`, `command.inbound_capacity`, `command.outbound_capacity`, `command.play.max_per_second`, `command.play.max_lead_ms`, `event.ring_capacity`, `history.max_bytes`, `history.max_total_bytes`, `link.thread_stack_bytes`, `cli.timeout_margin_ms`, `command.search.synonyms` | la valeur écrite au §9.4, avec sa raison | le banc que nomme chaque ligne (`bench/commandes-latence`, `bench/scene-document`, `prep-commandes-recherche`) | la valeur que la règle de la ligne donne ; sinon celle en place | une valeur de réglage |
| M9 | l'éditeur pilote un jeu lancé, flux d'état à la cadence du jeu (P8, §3.1.1) | forme B | le banc du design de l'éditeur complet, en P8 | si B ne tient pas son débit, la forme C | un lot de `t3dd_link` seul |

**Ce que la mesure ne retient pas.** La forme B et les pages MCP pré-sérialisées sont **retenues**
par leurs bancs (§3.1.1, §3.12.2) ; `schemars` hors du moteur aussi (§3.3.1). Ils ne sont pas à
trancher.

**Les questions du banc `prep-commandes-recherche`, tranchées** (sa fiche,
`bench/prep-commandes-recherche/README.md`, « Questions pour l'architecte » ; le banc est écrit, pas
mesuré) :

| # | Question du banc | Réponse |
|---|------------------|---------|
| 1 | les résumés anglais écrits par l'auteur des intentions : les garder avant la porte, les faire réécrire par un autre agent ? | **gardés tels quels**, publiés avec leur réserve (le banc l'écrit déjà) ; ils ne sont pas réécrits : la lecture d'avant la porte ne tranche rien ; le verdict se lit après `commandes-L9`, sur les vrais `summary` du registre, écrits par les implémenteurs des lots qui déclarent les commandes, à qui l'on dit de ne pas lire `bench/prep-commandes-recherche/data/` |
| 2 | le second jeu de 50 intentions : qui l'écrit, où le garder hors de la vue de l'auteur de la table ? | **un agent neuf**, qui n'écrit ni la table, ni le classement, ni le premier jeu ; il le committe seul sur une branche à lui (`lot/P1-recherche-second-jeu`), que personne d'autre ne lit, et seule son **empreinte** entre dans `develop` avant que la table soit écrite ; la branche est fusionnée après le gel de la table, empreinte vérifiée ; il ne sert qu'à la vérification finale, jamais au réglage |
| 3 | qui écrit la table de synonymes, et quand ? | **un agent neuf** qui n'a écrit ni les intentions ni le classement, dans le lot `commandes-L10` (§14), après la fusion de `commandes-L1` et après le gel des deux jeux d'intentions ; il lit le vrai catalogue, jamais les intentions ; d'ici là, la table livrée est vide et les parties du banc qui en dépendent restent bloquées |
| 4 | racine, mots écartés, BM25F, sens de la table | **écrits** au §3.12.2 et au §9.4, chacun réglable, à trancher par la mesure (M5) |
| 5 | `project.validate` et les commandes `dev.*` dans le catalogue réel ? | **`project.validate` oui** : c'est une commande de l'outil `t3dd` (DEC-188), que l'agent d'un auteur de jeu voit dans le catalogue fédéré ; **`dev.*` non** pour le verdict : elles n'existent que dans le dépôt du moteur (outillage du dépôt, §9.3), pas dans un projet de jeu ; une lecture avec elles se publie à part, pour information. Après `commandes-L9`, le vrai registre fédéré tranche de lui-même |
| 6 | le classement de référence écrit par l'auteur des intentions | **accepté** avant la porte : formule publique, paramètres usuels, et ce n'est pas le classement jugé ; le verdict porte sur `command.search`, écrit par l'implémenteur de `commandes-L1`, un autre agent |

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que le choix change pour
l'auteur d'un jeu.

**Ce qui reste au mainteneur** : rien (la question 11 est tranchée par DEC-270, la question 12
par DEC-274, le 2026-11-30). Depuis DEC-224, la question A, la seule confirmation qui
restait depuis DEC-223, est **tranchée le 2026-11-19 par DEC-224, option (a)** (recommandation
suivie) ; son texte reste ci-dessous pour mémoire. Les questions 1 à 6 sont **tranchées** (DEC-108, DEC-113) : leur réponse est écrite sous chacune,
pour mémoire. Les questions 7 à 10 sont **devenues des points à trancher par la mesure**
(M1 à M4 ci-dessus), chacune avec son défaut : elles ne demandent plus le mainteneur, sauf un
budget absolu encore manqué au calme (M1, M2), qui lui revient alors avec la mesure.

A. **« Ajuster module par module » (DEC-113) : comment l'auteur garde ou retire un module à la
   préparation d'un jeu livré.** **Tranchée : (a), DEC-224** — un module se garde ou se retire
   par sa marque dans le projet du jeu ; le design le code ainsi (§3.2.3).
   (a) **recommandé** — par la marque du module dans le projet (`project.module.set`) : par
   exemple `link` gardé en « production » par la marque `all`, sans les textes ; un seul endroit
   pour ce choix, versionné avec le projet ;
   (b) par une option de la commande de préparation, à chaque préparation.
   *Pour l'auteur d'un jeu :* avec (a), son choix est écrit une fois dans le projet et vaut pour
   toutes ses préparations ; avec (b), il le redit à chaque fois, et deux personnes de l'équipe
   peuvent préparer deux jeux différents sans le voir.

**Les questions déjà tranchées, avec leur réponse** (1 à 6 tranchées, 7 à 10 devenues M1 à M4).
Deux réponses attendues par ce design étaient posées ailleurs : le module `scene` (question
1 de `scene.md`) et le refus d'une écriture de réglage par un système (question 6 de
`reglages.md`) ; les deux suivent le conseil (DEC-108).

1. **Vérifier que nos serveurs MCP et UTCP s'entendent avec les outils de référence**,
   qui ne sont pas en Rust (suite de conformité MCP en TypeScript, bibliothèque UTCP de
   référence en Python sous MPL-2.0) :
   (a) **recommandé** — un agent les lance hors du dépôt, contre l'outil `t3dd`, à chaque
   porte de chantier, et le rapport publie le résultat ; rien n'entre dans le dépôt ;
   (b) les lancer dans la CI comme outils externes ;
   (c) s'en tenir à nos tests en Rust (schémas écrits par nous).
   *Pour l'auteur d'un jeu :* plus on vérifie avec les outils de référence, plus il est
   sûr que son assistant IA, quel qu'il soit, sait piloter le moteur ; rien ne change dans
   son jeu.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un agent lance les
   outils de référence MCP et UTCP hors du dépôt à chaque fin de chantier, et le rapport
   publie le résultat (§3.12.3, §12).
2. **Le module `link` dans un jeu livré** :
   (a) **recommandé** — pris par défaut dans un nouveau projet, éteint au lancement d'un
   jeu livré, allumé par une option de lancement explicite, local seulement ;
   (b) non pris par défaut : l'auteur l'ajoute pour piloter son jeu ;
   (c) pris et allumé par défaut.
   *Pour l'auteur d'un jeu :* avec (a), il peut faire tester et piloter son jeu livré par
   un script ou une IA en ajoutant une option au lancement, sans que ses joueurs en
   paient le moindre coût ; avec (b), son jeu est un peu plus léger mais il doit penser à
   ajouter ce module pour ses tests ; avec (c), le jeu s'ouvre au pilotage dès qu'il est
   lancé.

   **Réponse du mainteneur (2026-11-17, DEC-113)** : ni (a) ni (b) tels quels. La
   préparation d'un jeu livré propose deux sorties : « test » garde `link`, éteint au
   lancement ; « production » le retire, pour ne pas charger le jeu pour rien. L'auteur
   choisit à chaque préparation et peut ajuster module par module (§3.2, §3.2.3). Que cet
   ajustement soit la marque d'un module dans le projet (`project.module.set`), `link`
   gardé en « production » par la marque `all` et sans textes, est une lecture de
   l'architecte, confirmée par le mainteneur (DEC-224, question A (a)).
3. **Ce que voit un assistant IA quand il se connecte** :
   (a) **recommandé** — une recherche dans le catalogue et une courte liste d'outils
   épinglés, moins de 8 Kio ;
   (b) tout le catalogue d'un coup.
   *Pour l'auteur d'un jeu :* avec (a), son assistant reste rapide et précis même quand le
   moteur a des centaines de commandes ; avec (b), certains assistants voient tout tout de
   suite, mais remplissent leur mémoire de travail et se trompent plus souvent.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Au premier appel,
   une recherche dans le catalogue et une courte liste épinglée (§3.12.2).
4. **Une commande qui efface pour de bon, demandée par une IA** :
   (a) **recommandé** — une personne confirme, dans l'assistant, dans l'éditeur ou au
   terminal ; un lancement de test automatique peut l'autoriser d'avance ;
   (b) une personne confirme, mais seulement dans l'assistant ou dans l'éditeur, jamais au
   terminal ;
   (c) l'IA confirme elle-même.
   *Pour l'auteur d'un jeu :* avec (a), une IA qui ne parle au moteur que par ses outils ne
   peut pas supprimer son travail sans qu'il ait dit oui ; mais une IA à qui il a aussi
   donné un terminal sous son compte peut tout faire à sa place, y compris répondre « oui »
   au terminal ou effacer les fichiers à la main : contre elle, seul un bac à sable de l'IA
   protège, et le moteur le dit franchement. (b) ferme la porte du terminal à cette IA,
   mais un moteur lancé sans fenêtre ne peut alors plus rien confirmer : il faut l'autoriser
   d'avance au lancement. (c) va plus vite mais laisse l'IA détruire sans demander.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un effacement
   demandé par une IA est confirmé par une personne, dans l'assistant, l'éditeur ou au
   terminal (§3.9.2).
5. **Sous Windows, le pilotage local n'a pas de contrôle de l'utilisateur à l'autre bout
   de la connexion**, quelle que soit la forme du point d'entrée (qui, elle, se tranche
   par la mesure) ; le secret de session reste exigé :
   (a) **recommandé** — l'accepter : la connexion passe par la boucle locale, protégée par
   le secret que seul l'utilisateur peut lire ;
   (b) ajouter ce contrôle par un canal propre à Windows, ce qui demande un appel « non
   sûr » au système (une exception aux règles du code, avec son dossier) ;
   (c) ne pas offrir le pilotage local sous Windows tant qu'il n'est pas mesuré.
   *Pour l'auteur d'un jeu :* avec (a), son jeu se pilote sous Windows comme ailleurs,
   protégé une fois au lieu de deux ; avec (b), protégé deux fois, au prix d'une exception
   dans le code ; avec (c), il ne peut pas piloter son jeu sous Windows.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Sous Windows, pas
   de contrôle de l'utilisateur à l'autre bout : le secret de session suffit (§3.9.1).
   Depuis (DEC-154, DEC-189), la connexion passe par défaut par une socket de domaine Unix dans
   le dossier de l'utilisateur, la boucle locale restant le repli ; la réponse ne change pas :
   le pair n'est pas lu, le secret reste exigé.

6. **Un jeu livré qu'on pilote : avec ou sans les explications des commandes**
   (§3.3.1) :
   (a) **recommandé** — sans, par défaut : le jeu livré garde les noms, les types et les
   limites de chaque commande, et l'outil `t3dd` retrouve les explications dans le
   catalogue de la même version du moteur qu'il a avec lui ;
   (b) avec, toujours, dès que le jeu prend `link` ;
   (c) le projet choisit, sans défaut.
   *Pour l'auteur d'un jeu :* avec (a), son jeu livré est un peu plus léger et un peu
   moins facile à décortiquer, et son assistant IA a quand même les explications tant
   qu'il passe par l'outil du moteur ; avec (b), l'IA les a même sans cet outil, au prix
   de quelques dizaines de kilo-octets.

   **Réponse du mainteneur (2026-11-17, DEC-113)** : les explications suivent la sortie de
   la préparation. Incluses en « test », retirées avec `link` en « production », et
   l'auteur choisit la sortie à chaque préparation (§3.3.1, §3.2.3).

**Questions nées des mesures** (passe de cohérence du 2026-11-19), **devenues des points à trancher
par la mesure** (DEC-223) : elles ne demandent plus le mainteneur. Chacune garde ici sa
recommandation d'alors, qui est devenue le défaut ; le banc et la règle sont au tableau « À trancher
par la mesure » ci-dessus.

7. **Ce que coûte au jeu le réveil de l'outil** (point M1) : recommandation d'alors, (a) remesurer
   au calme et fixer le budget au coût mesuré s'il reste au-dessus de 5 µs ; **corrigé** : le
   budget reste 5 µs, budget absolu ; manqué au calme, il revient au mainteneur avec la mesure.
   **Défaut** : `mio::Waker` ; les options (b) (l'appel sorti du thread du jeu, qui ajoute jusqu'à
   une milliseconde de latence ou un sondage de 0,21 % d'un cœur) et (c) (`unsafe`, écarté par
   DEC-083 tant qu'une voie sûre existe) restent écartées.
8. **La latence du réveil de la forme B** (point M2) : recommandation d'alors, (a) garder B et
   juger l'aller-retour `frame_boundary` ; **corrigé** : le budget de 100 µs reste, budget absolu ;
   manqué au calme, il revient au mainteneur avec la mesure. **Défaut** : B.
9. **Socket de domaine Unix ou TCP pour B** (point M3) : recommandation d'alors, (a) combiner, Unix
   avec des tampons agrandis. **Défaut** : `link.socket_buffer_bytes` = 256 Kio (§9.4) ; la limite
   de macOS, qui était `[à vérifier : commandes-L3]`, est lue au démarrage (`kern.ipc.maxsockbuf`,
   8 Mio sur la machine de mesure, relevé le 2026-11-19), jamais supposée.
10. **La classe du fil du point d'entrée** (point M4) : recommandation d'alors, (a) garder `economy`
   et mesurer `standard` cœurs saturés. **Défaut** : `economy`.
11. **Une action qui ne peut pas se défaire par nature : le moteur l'offre-t-il, et comment ?**
   (amendement 43, points 63 et 66 ; posée le 2026-11-30, reprise le même jour avec ses
   exemples). La règle demande que toute commande qui efface ou remplace puisse s'annuler.
   Certaines ne le peuvent pas, quoi qu'on garde. Celles qui sont déjà prévues :
   - **rembobiner une partie de test** (`frame.rollback.restore`, pour une IA qui veut essayer
     autre chose) : ce qui a été joué après le point de retour est perdu ;
   - **retirer le « miroir » d'un essai à deux mondes** (`frame.pairing.destroy`) : rien n'est
     perdu si les deux mondes sont restés égaux ; s'ils ont divergé (justement le défaut qu'on
     cherchait), le monde du miroir est perdu ;
   - **provoquer une panne de la carte graphique pour un essai** (`gpu.crash.simulate`) : le
     moteur s'en remet seul, mais l'image en cours et ce qui n'existait que sur la carte sont
     perdus ;
   - **changer une partie en cours** (retirer un joueur, retirer une entité du monde en jeu) :
     une partie n'a pas d'annulation, comme dans tout jeu ;
   - plus tard : **vider la corbeille** (P4), **effacer sur un service en ligne**.

   Options :
   1. **Recommandé** : oui, comme une exception écrite à la règle, avec une marque « ne se défait
      pas », que l'essai à blanc et le résultat affichent ; ce qui perd le travail d'une personne
      (la corbeille, un effacement en ligne) attend en plus l'accord d'une personne, qu'un agent
      n'obtient que par une option de lancement explicite ; ce qui ne touche qu'une partie en
      cours ou un outil d'essai garde les droits d'aujourd'hui, pour qu'une IA puisse jouer et
      tester. Et là où un retour coûte peu, on le donne quand même : rembobiner garde ce qui a
      été joué après le point de retour (quelques kilo-octets d'actions) et le rejoue à
      l'identique sur demande. Coût : une ligne de règle, une marque, un contrôle ; une
      commande et un peu de mémoire de plus pour le rembobinage.
   2. Oui, comme une exception écrite et marquée, sans retour neuf. Coût : une ligne de règle,
      une marque, un contrôle ; rembobiner reste sans retour.
   3. Non, jamais : ces commandes sont retirées ou refusées. Coût : une IA ne peut plus
      rembobiner une partie, ni provoquer une panne pour éprouver la reprise, ni retirer un
      miroir qui a divergé, ni retirer un joueur ou une entité en jeu ; la corbeille ne se vide
      que d'elle-même, sous des bornes réglables.
   4. Une perte différée : la commande attend un délai réglable, pendant lequel on peut
      l'annuler. Coût : un état de plus à montrer et à rejouer ; rien ne se défait après le
      délai ; une panne ou une partie en cours ne peut pas attendre.

   **Réponse du mainteneur (2026-11-30, DEC-270)** : « Oui, avec avertissement et accord »
   (option 1, posée en mots simples : l'action existe et affiche clairement « ne peut pas être
   annulée » ; si elle fait perdre le travail de quelqu'un, elle demande d'abord son accord, et
   une IA ne peut pas le donner à sa place ; quand garder de quoi revenir coûte peu, le moteur
   le garde quand même). Écrit en règle à l'amendement 43, points 67 à 70 ; §3.3 (`way_back`),
   §3.5.2, §3.9.2 ; l'écart daté du §13 est fermé ; recensement, point 73. Ce que la réponse ne
   tranchait pas a été posé à la question 12, tranchée par DEC-274.

12. **Une commande qui fait perdre le travail d'une personne, lancée par un script ou une IA
   sans personne devant (une intégration continue, une nuit d'essais)** (amendement 43,
   point 67 (e) ; posée le 2026-11-30). DEC-270 dit qu'une IA ne peut pas donner l'accord ;
   elle ne dit pas si la personne peut le donner **à l'avance**, au lancement. Une commande
   de ce genre existe déjà : `engine.stop {discard_unsaved: true}`, l'arrêt du moteur qui
   abandonne les changements non enregistrés (amendement 43 point 72 (d)) ; d'autres
   viendront avec la corbeille (P4) et l'effacement en ligne.
   Options posées : (1) oui, par une option que la personne tape elle-même au lancement,
   commande par commande ; (2) non, jamais à l'avance ; (3) oui, par la classe entière.

   **Réponse du mainteneur (2026-11-30, vers 15 h 55, DEC-274)** : « Jamais à l'avance »
   (option 2 ; ce qui lui a été dit : une seule action est dans ce cas aujourd'hui, arrêter le
   moteur en jetant les changements non enregistrés ; l'arrêt normal garde toujours une copie
   et reste libre ; le coût : un script ou une IA sans personne devant l'écran ne peut pas
   jeter des changements non enregistrés). **L'accord se donne toujours sur le moment, par une
   personne** ; aucune option de lancement n'est conçue pour le donner, et aucun réglage, aucun
   droit, aucune commande ne le donne d'avance (§3.9.2 ; amendement 43, point 77).

### Ce qui n'a pas pu être vérifié

- La conformité du manuel à UTCP n'est vérifiée que contre notre lecture des pages de la
  spécification ; aucun client UTCP n'a été lancé.
- L'API de `rmcp` (lue sur 3.10.0 ; retenue : `=3.11.0`) n'a été lue qu'en partie (méthodes du gestionnaire, configuration
  du serveur HTTP, transport standard) ; la façon dont un outil émet une progression et
  dont l'extension des travaux se branche est à confirmer au premier lot de `t3dd_mcp`.
- Les chiffres de §6 sont des budgets proposés ; seuls l'aller-retour (sur un serveur d'écho)
  et le réveil ont été mesurés par les bancs préparatoires ; ils ne valent que sur la machine de
  mesure (DEC-105, DEC-148).
- Le coût du plan nul du nœud de lecture n'est pas mesuré (`bench/commandes-latence`).
- La lecture des arguments par `ReflectSeed` (dans `t3dd_reflect`) n'a pas été essayée.
- La forme d'`ExclusiveTask` et de `FrameTask` est lue dans `ordonnanceur.md` (`13a337d`),
  non essayée avec une frontière de commandes.
- Que `nix::unistd::getpeereid` (ou `peer_cred` de `tokio`) rende l'identifiant
  d'utilisateur du pair sous macOS 27 : documenté, non essayé.
- Le source de `Thread::unpark` a été lu au commit de la toolchain 1.99.1 ; son coût a été
  mesuré depuis (`prep-commandes-reveil`, machine pas au repos), comme celui de `mio::Waker` de
  la forme retenue. Le tube nommé de `mio` sous Windows n'a pas été lu ; si `mio` 1.2.5 offre une
  socket de domaine Unix sous Windows non plus (§3.1.1).
- Les droits par défaut de `%LOCALAPPDATA%` sous Windows : aucune source lue. Les droits
  0700 de `$TMPDIR` sous macOS : relevés sur la machine de mesure seulement.
- Les comptes de paquets de §3.1.1 viennent de `cargo tree` sur un projet d'essai ; le
  temps de build de chacun est mesuré depuis (`prep-commandes-compilation`, partie D, machine
  pas au repos).
- Écriture de fichiers (§3.4.1) : la durabilité d'un renommage sous macOS quand la commande
  répond (documentation d'Apple non trouvée) ; le remplacement atomique de `MoveFileExW` et
  l'absence de synchronisation de dossier sous Windows (documentation de Microsoft non lue sur
  ce point) ; le verrou de `File::try_lock` n'a été essayé que sous macOS, et le fait qu'un
  verrou soit rendu à la mort du processus n'a pas été essayé (documenté pour `flock`) ; un
  lien dur suivi d'un renommage sur APFS n'a pas été essayé.
- Que `sync_all` d'un dossier rende ses entrées durables sous APFS : aucune documentation
  d'Apple trouvée. Qu'aucun nettoyage de Windows ne vide `%LOCALAPPDATA%` : non sourcé.

