# commandes — 13. Écarts, risques, questions ouvertes … Ce qui n'a pas pu être vérifié (partie 1/3)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où

Le design reste `SOUMIS`. Seules ces retouches ; rien d'autre n'est réécrit.

| Retouche | Où |
|----------|----|
| les points qui attendaient une mesure ont chacun un défaut, un banc et une règle (M1 à M9) ; les questions 7 à 10 en deviennent M1 à M4 | §3.1.1, §5, §6, §12, §13 (« À trancher par la mesure », « Questions pour le mainteneur ») |
| tampons de la socket agrandis par défaut : réglage neuf `link.socket_buffer_bytes` (256 Kio), borné par le maximum du système lu au démarrage | §3.1.1, §9.4, §14 (`commandes-L3`) |
| le classement de `command.search` écrit avant que la mesure le juge : BM25F, pluriel ramené au singulier, mots écartés, table qui élargit la requête ; cinq réglages neufs `command.search.*` | §3.12.2, §9.4, §14 |
| les six questions du banc `prep-commandes-recherche` tranchées ; lot neuf `commandes-L10` (la table de synonymes, par un agent neuf) | §13, §14 |
| la végétation de P6c prend le domaine `vegetation`, jamais le mot que Trillion3D tient de l'app de référence ; domaines réservés sous leur forme courte | §9.3 |
| « machine de référence » remplacé par « machine de mesure » (DEC-148) | en-tête des sources, §3.4.1, §3.9.1, §5, §8, §13 |
| une seule question reste au mainteneur : la lecture de « module par module » (question A) ; tranchée le même jour par DEC-224, option (a) | §13 |

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis, et résultats des quatre bancs
préparatoires de ce design reportés à leur place. Le design reste `SOUMIS`.

| Écart ou résultat | Où | Ce qui change |
|-------------------|----|---------------|
| boucle `t3dd_command` ↔ `t3dd_module` (l'annuaire et `HostProfile` venaient de `t3dd_module` et de la façade) | §3.2.1, §4 | `RegistryBuilder::new` prend `&'static [KnownModule]`, `freeze` prend `HostProfile` : formes de donnée de `t3dd_base` (`core.md` §4) ; `ModuleDirectory` retiré, un seul nom pour l'annuaire |
| tailles des formes inversées (A donnée à 17 Kio, B à 68) | §3.1.1, §13 (point 2 ci-dessous), demande | B +17 472 octets, A +67 808, C +101 008 (`rules.c_host_forms`) ; la règle commune donne **B** |
| `prep-commandes-socket`, `prep-commandes-reveil`, `prep-commandes-compilation` | §3.1, §3.1.1, §5, §6, §10, §11, §12, §14 | forme **B** retenue ; relais gardé ; réveil : budget manqué partout (question 7), latence de B à remesurer (question 8) ; Unix gardé, combinaison proposée (question 9) ; `task.dedicated_class.link` (question 10) ; temps de build de chaque dépendance publiés |
| `prep-commandes-compilation` (a) | §3.3.1, §10, §12 | `schemars` hors du moteur justifié aussi par la compilation (+3,33 s à froid, +35 % à l'incrémental) ; « seuil du banc » retiré |
| `prep-commandes-mcp-liste` | §3.12.2, §9.4, §12, §14 (L4) | pages pré-sérialisées retenues (parcours stdio de `rmcp` à 20,01 ms au p99, et plus rapides au-delà du bruit dans les quatre cas) |
| transport sous Windows : §3.1.1 et §3.9.1 disaient la boucle TCP, §3.9.1 et §3.17 la socket de domaine Unix | §3.1.1, §3.9.1 | socket de domaine Unix par `uds_windows` par défaut, TCP en repli (DEC-154, DEC-189), partout ; le choix, que L3 disait « par réglage » sans le déclarer, est le réglage `link.local_transport` (§9.4) |
| domaines : `task`/`tasks`, `setting`/`settings`, `math`, `ecs`, `base` absents | §9.3 | un seul espace de domaines, au singulier ; `base`, `math`, `ecs` ajoutés à `CORE_DOMAINS` ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`tasks.*` → `task.*`) et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`settings.*` → `setting.*`) suivent |
| `history.get` citée par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, absente d'ici ; arguments de `history.list` et `history.undo` différents | §9.1 | `history.get {document, step}` déclarée ; `history.list` prend `limit?` ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` renvoie à cette table, la seule |
| `ReflectSeed` et `ValueToSerde` dits servis aux réglages et à la scène | §3.3.1 | adaptateurs `serde` des seules commandes ; réglages et scène lisent par `ReflectReader`, sans `serde` |
| « machine de référence » | §6 | « machine de mesure » (DEC-148, point 3), et ce que devient le budget sur une autre machine de mesure |
| annuaire « environ soixante » modules | §3.2.1 | environ soixante-dix (`core.md` §3.2) ; le test de `core-L7` tranche |
| contre-relecture de la passe : la règle « A, puis B, puis C » démentie par la mesure, et un réveil ≤ 5 µs qu'aucune forme ne tient | §3.1.1, §12 | règle écrite telle qu'appliquée : aller-retour et relais tenus, puis taille, puis build à froid ; le réveil hors de la règle (question 7) |
| contre-relecture : Unix gardé aussi pour « le meilleur p99 » | §3.1.1, §13 (question 9) | Unix gardé pour la seule sécurité (contrôle du pair) ; les p99 publiés sans verdict |
| contre-relecture : le contrôle « `link.max_connections` + 2 » pensé pour la forme A | §13 (réponses à `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, point 2) | le contrôle suit la forme retenue : un thread avec B |
| contre-relecture : « 45 à 82 ms » | §12, §13 | 45 à 83 ms (le témoin atteint 83,2 ms à 1 000 réveils par seconde, `prep-commandes-reveil.json`) |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-210 ; les familles T-AUD, T-UI, T-MON,
T-EFX, T-JEU, T-EDI et T-WEB de `docs/regles/03-techniques-de-pointe/00-sommaire.md`, et les lignes T-NON qui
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
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Dépouillement des bancs 1 et 2 » ; résultats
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
5. **`task.dedicated_class.link = economy`** (§9.4 ; `prompt` sous Windows, `ordonnanceur.md` §3.4) : cœurs saturés, toutes les formes dépassent un pas au
   banc 1 (45 à 83 ms au p99, témoin compris), le réveillé en `economy` affamé ; le défaut reste
   `economy` jusqu'à la mesure en `standard` sous cœurs saturés (point M4).
6. **Pages MCP pré-sérialisées** (§3.12.2) : **retenues** ; `schemars` hors du moteur : **justifié
   aussi par la compilation** (§3.3.1, §10). Plus rien n'attend sur ces deux points.


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-144, DEC-145, DEC-148,
DEC-150, DEC-152, DEC-154, DEC-170, DEC-180, DEC-181 ; les lignes T-PIL-4 à T-PIL-9 et T-DOC-5
(sa part) de `docs/regles/03-techniques-de-pointe/00-sommaire.md` ; les parties « P1 » de
`etude-p1-commandes-reglages-scene.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/001-etude-debug.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/366-travail-en-equipe/001-etude-equipe.md`,
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md`. Le
design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-154, T-PIL-4 : `rmcp` | §3.12.2, §8 | épinglé `=3.11.0` ; trait `McpHost` ; serveur minimal en plan B ; correction de la ligne « premier rang » ; conformité à la fin de L4 ; contexte de trace | `parity_mcp_schemas` (deux serveurs), `trace_context_reaches_profiler_zone` |
| DEC-152, T-PIL-5 : texte non fiable, outil nouveau | §3.9.4 (nouvelle), §8 | `x-t3dd-untrusted` sur tout texte de données ; aucun dans une description ; un outil apparu depuis la génération vue par la connexion demande une personne | `every_text_result_field_classified`, `untrusted_text_never_in_descriptions`, `new_tool_needs_approval`, `untrusted_marked_on_all_surfaces` |
| T-PIL-6 : qualité de la recherche | §3.12.2, §9.4 | BM25 et table de synonymes réglable | `prep-commandes-recherche` |
| T-PIL-7 : OpenAPI 3.1 et complétion | §3.12.1, §3.12.3, §9.1 | `catalog_to_openapi`, `http.get_openapi`, `http.export_openapi`, `GET /openapi.json` ; `cli.get_completions`, complétion dynamique | `openapi_covers_catalog`, `completions_cover_catalog` |
| T-PIL-8 : nombres de 64 bits | §3.3.1 | texte décimal au-delà d'une plage de ±2⁵³, sur les trois surfaces | `u64_roundtrip_on_all_surfaces` |
| T-PIL-9, DEC-154, DEC-148, DEC-189 : AF_UNIX sous Windows | §3.9.1, §3.17 (nouvelle) | domaine Unix par `uds_windows` (MIT), mesuré contre TCP, TCP en repli, comme DEC-189 l'a retenu ; pair non lu (pas d'`unsafe`) | `prep-commandes-socket-windows` (conçu sans être mesuré) |
| DEC-143 : fusion | §3.12.1, §9.3 | verbe `merge` ; point d'entrée `t3dd merge-driver` ; l'outil lie `t3dd_scene` sans son option `engine` et `t3dd_settings` | `merge_driver_entry_point` ; tests de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| DEC-151 (pour `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | §9.3 | verbe `move` (`entity.move`) | parité |
| DEC-144, DEC-170, DEC-180 et l'étude audio : domaines réservés | §9.3 | `anim`, `audio`, `npc`, `nav`, `crowd`, `debug` (avec `inspect`, `trace`, `replay`, tous au module `debug`), `console`, `render`, `net` (DEC-147) ; `RESERVED_DOMAINS` avec leur propriétaire, mot pour mot la liste des modules de `core.md` §3.2 ; noms anglais pour P6d | `reserved_domain_refused`, `extra_domain_owned_by_its_module` |
| DEC-188, accord avec `core.md` §3.15 : `project.validate` | §9.2, §12, §14 (L6) | la commande est définie ici : elle refuse un projet qui garde une table `[[merge_conflict]]`, des marques de conflit textuelles ou un fichier illisible ; outil sans hôte, `observe`, statut de sortie non nul ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 renvoie ici | `project_validate_refuses_merge_conflict`, `project_validate_refuses_text_marks` |
| DEC-144 : un seul fil | §3.9.4 | l'accès distant de plus tard est le même fil `t3dd.link.v1` | — |
| DEC-181 : travaux longs, reprenables | §3.7.1, §9.1, §9.4 | `resumable` (`none`, `in_process`, `checkpoint`), `job.pause`, `job.resume`, points de reprise | `job_*` |
| DEC-181 et l'étude audio : dates sur une autre base | §3.16, §9.1 | `target` à quatre formes (pas, temps d'une séquence, échantillon audio, code temporel) ; l'échantillon est un `RationalTime` à la cadence de l'appareil (vocabulaire définitif de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), plus de `u64` provisoire ; trait `TimeBase` ; `command.time_base.list` | `sequence_dated_command_applied_at_its_step`, `sample_dated_command_applied_at_its_step`, `undeclared_time_base_refused`, `sample_rate_mismatch_refused`, `timecode_format_mismatch_refused` |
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
jeu solo livré. Sources : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md` (« Un seul
serveur, trois tailles »), l'étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` (techniques, et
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
| preuves | vingt tests, et la partie « porte » de `bench/session-solo` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) pour le coût nul en solo | §12 |
| techniques, état de l'art, export, alternatives | `T-NET-1` (préparé) ; une ligne d'état de l'art ; les actions de jeu à l'export ; quatre alternatives rejetées | §8, §11 |
| lots | aucun lot nouveau : `commandes-L1` (tout le code des options `rollback` et `paired-tracks` de la crate y est) et `commandes-L2` ; les réglages `command.play.*` sont déclarés par la façade (`core-L7`, `CommandCoreSettings`) | §14 |

**Demande à P9 (`docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`), écrite ici pour qu'elle ne se perde pas.** Le brief de P9 nomme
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
| Q2 et Q6 (DEC-113) : deux sorties à la préparation d'un jeu livré, « test » et « production » | `link` pris par défaut avec la marque `test` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; « test » le garde, éteint au lancement, avec les explications ; « production » retire `link` et les explications ; la sortie se choisit à chaque préparation ; « ajuster module par module » est lu comme changer la marque d'un module dans le projet (`project.module.set`), `link` gardé en « production » par la marque `all` et sans textes (test `kept_link_without_texts_is_typed`) : **lecture de l'architecte, à confirmer par le mainteneur** (confirmée depuis : DEC-224, question A (a)) ; les explications suivent l'option `t3dd-test` ; demande à `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, exigence pour `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` | §2 (`Q-8`), §3.1.1, §3.2, §3.2.3 (nouvelle), §3.3.1, §7 (`AUT-F14`), §9.1 (`session.info`, `command.get_catalog`), §9.2, « Dans l'éditeur », §12, §13 (demandes), §14 (L1, L8) |
| Q3, Q4, Q5, conseil suivi (DEC-108) | rien dans le corps : il appliquait déjà le conseil | §13 (Écarts : Windows) |
| DEC-110 : fenêtre des modules dans l'éditeur, chaque clic une commande `project.module.*` | la surface est vérifiée geste par geste ; la liste, la description et le changement de marque d'un module pris, qui manquaient, sont ajoutés par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`project.module.list`, `describe`, `set`) ; l'éditeur fédère les commandes de l'outil `t3dd` | §3.2.2 (nouvelle), §9.2, « Dans l'éditeur », §12, §13 (demandes) |
| DEC-116 : un nouveau jeu avance à 120 pas par seconde | la règle « cœurs saturés » est exprimée en durée d'un pas à la cadence par défaut (8,3 ms, et non plus 16,7 ms) ; les exemples chiffrés le sont à 120 ; les réglages restaient en fractions du pas | §5, §6, §9.4, §12 |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` (§3.3, §4 points 5, 6, 10, 11, 13, 18, 20) et décisions de l'agent qui conduit le chantier | §14 réécrit avec les identifiants de lots (`commandes-L1`…, `core-L6`, `ecs-L1`, `ordonnanceur-L2`, `reglages-L1`…) ; chaîne sans boucle `commandes-L2` → `core-L6` → `commandes-L3` ; `core-L8` sans dépendance vers l'outil, branchement des `project.*` à `commandes-L6` ; `core-L0` (et `core-L0b`) seuls auteurs de `[workspace.dependencies]` ; l'exemple à `core-L7`, qui crée vides les trois fichiers de `commandes-L8` (dont le script `commandes-demo.jsonl`) ; les réglages de `t3dd_command` déclarés par la façade (`CommandCoreSettings`) et passés en valeurs (`CommandSettingsValues`, `apply_settings`), ceux de `link` et de l'outil par leur crate | §4 (`RegistryBuilder::new`, `apply_settings`), §9.4 (qui déclare), §13 (demandes à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), §14 |
| Décision de l'agent qui conduit, après `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : au nœud 1, l'étape 1c (nouvelle version de réglages appliquée au monde) vient après `apply_surface_writes` | une version appliquée au pas k règle `BoundaryInput::budget` à la frontière du pas k+1, comme le dit `settings_applied_next_boundary` | §9.4 (qui déclare), §13 (demande à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| Demandes D2 et D4 de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.16 (amendement du lot d'outillage LT) | tests de parité et `dev_federation` marqués `#[ignore = "run by the command-parity step"]`, lancés par l'étape `command-parity` ; domaines du socle, de l'outil et `dev` publiés comme constantes de `t3dd_command`, lues par `dev.crate_graph.check` | §9.3, §12, §14 (`commandes-L1`, `L6`, `L7`) |
| `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4, points 27 et 33 | `commandes-L7` attend `core-LT3` (LT en six passes à cette date ; sept depuis DEC-136) ; `commandes-L2` attend `core-L0b` (`syn`) ; le nom `CommandCoreSettings`, ses deux points d'entrée et les trois fichiers de `commandes-L8` sont écrits dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : demandes passées à « fait » | §13 (demandes à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), §14 |
| Lecture de conformité courte (trois mineurs) | `core-L0` et `core-L0b` nommés seuls auteurs de `[workspace.dependencies]` ; la capacité de l'anneau des deux réglages chemins devient la constante `PATH_SETTING_SLOTS` (4, la dernière valeur l'emporte) ; une parenthèse fermée | §4 (`apply_settings`), §9.4 (constantes), §13 |
| Résultats de `prep-scene-formats` (`bench/resultats/P1/prep-scene-formats.json`, `6515a8d`, DEC-124), demande de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13 | `persist.sync` : défaut `full`, origine la mesure (16 fichiers de 1 Mio en 77,2 ms, EIQ 6,6, sous 200 ms), plus `[à mesurer]` ; `rustix` sort des dépendances, et `once` du réglage ; coût de la synchronisation des dossiers publié (dans le bruit à 16 et 256 fichiers, +4,9 ms pour un fichier) | §3.4.1, §9.4, §10, §11, §12, §13 (ce qui n'a pas pu être vérifié) |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` Q1 et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` Q6, conseil suivi (DEC-108) | le module `scene` et le refus d'une écriture de réglage par un système ne sont plus « sous réserve » | §9.2, §9.3, §13 (ce qui reste à accorder, réponses à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_link` (couche 5, un module : `link`) | une crate de plus au squelette (DEC-015 le permet) | le point d'entrée de l'hôte et son client ne doivent tirer ni `clap` ni `rmcp`, et l'hôte ne doit pas dépendre du terminal ; sans elle, chaque hôte lierait la pile MCP |
| `schemars` non retenue pour nos crates | §10 | une seule réflexion |
| Accès hors de la machine non livré en P1 | aucun usage en P1 | PIL-9 est tenu en le refusant tant que TLS et les jetons à portées n'existent pas |
| La ligne de commande de `cargo xtask` change ; les commandes de modules que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` plaçait dans `cargo xtask` passent à l'outil `t3dd` (`project.module.*`) | les documents et la CI qui l'appellent | un vrai jeu vit hors du dépôt du moteur, où `cargo xtask` n'existe pas ; amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, lot d'outillage de P1 |
| Le schéma du manuel UTCP est écrit par nous | il peut s'écarter de la spécification | la spécification n'en publie pas ; l'écart se voit à chaque fin de chantier, quand la bibliothèque de référence est lancée hors du dépôt (question 1, DEC-108) |
| **Fermé le 2026-11-30 par DEC-270** (ce n'est plus un écart : une exception écrite à PIL-9, décidée par le mainteneur, question 11). L'écart des commandes sans retour par nature est levé : chaque commande sans retour est nommée au recensement du §3.4.1, porte la marque `no_way_back` que `check_decl` exige, et celle qui fait perdre le travail d'une personne attend son accord (§3.9.2) | une marque déclarée, un contrôle au gel, une confirmation forcée pour `loses_work` ; un peu de mémoire pour le retour du rembobinage (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A24) | la réponse du mainteneur : « Oui, avec avertissement et accord » (DEC-270) |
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
malveillance d'un processus de l'utilisateur. **La boucle locale TCP** (sous Windows toujours, d'ici la réponse du mainteneur sur DEC-189 ; sous les autres systèmes en repli de `unix_then_tcp` ou par `link.local_transport = tcp`) n'a pas ces protections : tout processus de la machine, de tout utilisateur, peut se connecter. Sans le jeton, il n'appelle rien. Il peut **empêcher** une attache tant qu'il ouvre des connexions plus vite qu'un client ne salue ; le salut lu dès l'acceptation rétrécit cette fenêtre sans la fermer. S'il prend le port avant le client, il reçoit le jeton de ce client ; avec lui, il appelle comme l'utilisateur, avec les portées d'un terminal s'il se dit terminal, `approve` compris. La protection du dossier du jeton sous Windows (le code ne la lit pas) et la sécurité de liaison du système sont `[à vérifier : machine Windows]`. La prise de domaine Unix n'a aucun de ces risques pour un autre utilisateur : le dossier en 0700 et le pair vérifié avant toute place les arrêtent. **Un agent qui n'a que des outils ne se donne pas de droits par un réglage ni par un fichier de réglages** (renvoi du 2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité) : l'écriture d'un réglage marqué `admin`, une écriture par chemin vers un fichier gardé (le fichier du joueur, les fichiers de l'auteur où s'écrit un réglage marqué, `backup:`, `checkpoint:`, les fichiers que nomme `--settings-file`) et la reprise d'un lot interrompu attendent une personne pour qui n'a pas `admin` ; une relecture refusée laisse au fichier du joueur ce que la personne y a écrit. Ce que la règle ne voit pas, que pose la personne ou le système, jamais un agent qui n'a que des outils : un lien de dossier qu'une personne a posé sous le projet ou le dossier de travail vers un dossier gardé (aucune commande ne crée de lien symbolique ni de jonction ; les copies gardées sont des liens durs, faits par le moteur sous `backup:`), un dossier atteint par deux chemins sans lien (montage lié, firmlink de macOS), un nom court posé à la main sous Windows, les liens d'un dépôt cloné, et un nom court sans `~` d'un système de fichiers qui ne suit pas la convention de Windows (`[à vérifier : machine Windows]`).

### Accord avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`

Relu le 2026-11-17 dans sa seconde passe (sa table « Accord avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` », §13) :
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` a repris les dix points demandés par la passe précédente de ce design — surfaces
en outils et `link` seul module, noms et sujets, classes d'effet, outillage des modules
dans l'outil `t3dd` (logique dans `t3dd_project`), métadonnées (`extra-domains`, état
initial par profil) et annuaire, `IdSource` et `id.session_seed`, `UtcTime`, journal
(numéro au rangement, lecture sans verrou partagé avec la frame, crochet du service),
`ErrorCode` et message sans allocation, comptage par thread (`allocation-counter`),
`ModuleDeclarations::commands`. Le seul point qu'il laissait ouvert, **où vivent les
arguments des commandes envoyées par les systèmes**, est tranché au tour d'accord final
(point 5) : dans `DeferredWriter` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, avec la clé d'ordre des changements différés,
lus par `World::drain_sent_commands` (§4, §6) ; plus aucune arène de frame.

Ce que ce design attend encore du socle : `SequencedRing` (un écrivain, lecteurs sans
verrou) pour les anneaux des sujets et le relevé des appels ; `BoundedQueue` pour les
files ; `SessionCounter` pour les compteurs d'invocation par source (§3.15) ;
`ContentHash` pour l'empreinte du catalogue. Et, à la suite de cette passe, les demandes
listées plus bas (« Demandes aux autres designs »).

