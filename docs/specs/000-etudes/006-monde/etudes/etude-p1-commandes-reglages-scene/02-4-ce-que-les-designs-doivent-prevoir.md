# Étude : commandes, réglages et document de scène, avant de coder P1 — partie 2/2
Index : [etude-p1-commandes-reglages-scene.md](../etude-p1-commandes-reglages-scene.md)

## 4. Ce que les designs doivent prévoir dès maintenant

### 4.1 Par design, section nommée

| Design et section | À prévoir | Recommandation |
|-------------------|-----------|:---:|
| `commandes.md` §3.12.2 (MCP) | épingler la version exacte de `rmcp` ; un trait d'adaptateur à nous ; relire la ligne « Tier 1 » du tableau d'état de l'art et la corriger si le classement dit autre chose ; ne rien bâtir sur Roots, Sampling, Logging (dépréciés) ; accepter `traceparent` dans `_meta` | 1 |
| `commandes.md` §3.9.2 (portées, confirmation) | une propriété `untrusted` (ou `x-t3dd-untrusted`) sur les champs texte venus du document ; une approbation pour les outils nouveaux | 2 |
| `commandes.md` §3.3.1 (réflexion) | une convention pour les entiers de 64 bits dans les schémas : nombre sûr jusqu'à 2⁵³, au-delà un texte décimal | 5 |
| `commandes.md` §3.12.1 (terminal) | `t3dd completions <shell>` et la complétion dynamique, tirées du catalogue | 4 |
| `commandes.md` §3.12.3 (UTCP) et §9.1 | `utcp.get_manual` a un frère `catalog.get_openapi` | 4 |
| `reglages.md` §3.14 (schéma) et §3.11 (fichiers) | une commande qui écrit le schéma dans le projet ; la ligne `#:schema` dans les gabarits de fichiers | 6 |
| `reglages.md` §12 (mesures) | une comparaison publiée de la lecture contre trois rivales | 10 |
| `scene.md` §3.4 (format), §3.5 (migrations), §12 | les fichiers d'or ; le test de validité TOML 1.0 | 8 |
| `scene.md` §3.8, §3.15 (fusion, un écrivain) et §9 (`scene.diff`) | une fonction `merge3` au même endroit que `diff` ; une commande `scene.merge3 {base, ours, theirs, out}` ; un pilote git fourni par `project.vcs.setup` (demandé par `etude-equipe.md`) | 7 |
| `scene.md` §3.17 (format cuit) | rien de plus : la liste des garanties est complète ; ajouter la phrase « le format cuit se choisit par banc en P4 » | 9 |

### 4.2 Ce qui est déjà au meilleur niveau, et ne doit pas bouger

- **Pile MCP** : stateless 2026-07-28, `search` par défaut, `outputSchema`, `ttlMs`, tâches et abonnements, indices d'effet posés explicitement, jeton obligatoire. **source**.
- **Registre de commandes** : porte unique qui ne lève jamais, codes stables, clé de requête, essai à blanc, historique générique à un pas par appel. **source**.
- **Registre de réglages** : six sources, profils, faits, limites, trois moments, copie publiée par monde, valeurs imposées. **source**.
- **Document de scène** : TOML canonique mesuré (163 Mo/s sur un thread, 0,69 s pour 10⁶ objets sur 8 threads, banc du dépôt), identités, surcharges orphelines gardées, valeurs gravées, projection par ensemble de changements. **source**.
- **Écriture des flottants** : `zmij`, plus rapide que la bibliothèque standard au-delà du bruit sur la machine de référence. **source** (banc du dépôt).
- **Écriture durable** : `full` par défaut, dossier synchronisé. **source**.

### 4.3 Lot par lot

**Commandes (9 lots).**

| Lot | Ce que fait le lot | Ce que l'état de l'art ferait mieux | Changement proposé | Preuve |
|-----|--------------------|-------------------------------------|--------------------|--------|
| `commandes-L1` | registre, porte, files, travaux, événements, relevé, scripts, historique, estampille de jeu (DEC-136) | MCP 2026 traite les valeurs d'outils comme non fiables ; JSON perd la précision au-delà de 2⁵³ ; Bevy publie un schéma de découverte standard | (a) champ `untrusted` dans la déclaration des types de résultat ; (b) convention des entiers 64 bits ; (c) fonction pure `catalog_to_openapi` | `untrusted_text_never_in_descriptions` ; `u64_roundtrip_on_all_surfaces` ; sortie validée par un validateur OpenAPI externe, hors dépôt |
| `commandes-L2` | macros de commande et `play = input` | rien : au meilleur niveau | un test que chaque `example` s'exécute **et** que son résultat valide `outputSchema` (déjà : `schemas_validate_examples`) ; ajouter `example` ≥ 1 par **commande à effet** | `schemas_validate_examples` étendu |
| `commandes-L3` | `t3dd_link` : prise locale, réglages `link.*` | sous Windows, AF_UNIX existe depuis Windows 10 build 17063 : le design prévoit une boucle TCP avec jeton et sans contrôle du pair | noter dans le design que la prise de domaine Unix devient l'option Windows à mesurer (partie 8) ; laisser TCP comme repli | bancs 2 sur Windows quand la machine existe |
| `commandes-L4` | `t3dd_mcp` | version et rang de `rmcp` incertains ; versions hebdomadaires ; `x-mcp-header` et `traceparent` disponibles | version exacte ; trait `McpHost` à nous ; test de conformité officiel lancé **à la fin du lot**, pas seulement du chantier ; accepter `traceparent` et le recopier dans l'événement de profilage | `parity_mcp_schemas` ; rapport de la suite officielle ; `trace_context_reaches_profiler_zone` |
| `commandes-L5` | `t3dd_utcp` | rien : un manuel est une fonction pure | aucun | `utcp_manual_conforms` |
| `commandes-L6` | `t3dd_cli` (`t3dd`), manuel | complétions par shell depuis le catalogue ; sortie lisible par machine | sous-commande `completions` ; `--format` (json, lignes json, table) si absent ; codes de sortie déjà prévus | `parity_terminal_to_catalog` ; test de complétion sur zsh, bash, fish (version de clap : `unstable-dynamic`, épingler) |
| `commandes-L7` | parité de l'outillage fédéré (`dev.*`) | rien | aucun | `dev.*` dans les trois surfaces |
| `commandes-L8` | bout en bout sur l'exemple | transcription d'agent réelle comme test | ajouter une transcription d'agent (suite de 20 appels) au script `commandes-demo.jsonl`, rejouée sur les trois surfaces | rejeu identique octet pour octet |
| `commandes-L9` | banc de latence | mesurer ce qui compte pour un agent : justesse de la recherche, taille en octets | ajouter le banc de recherche (partie 6) ; publier les octets des trois premières réponses d'un client froid | budgets de §6 publiés ; taux de succès top-3 |

**Réglages (6 lots ; `reglages-L5` n'est pas un lot).**

| Lot | Ce que fait le lot | Ce que l'état de l'art ferait mieux | Changement proposé | Preuve |
|-----|--------------------|-------------------------------------|--------------------|--------|
| `reglages-L1` | `t3dd_settings` : registre, résolution, provenance, profils, limites, valeurs imposées, empreinte | rien trouvé au-dessus | aucun | tests du lot |
| `reglages-L2` | macros `Settings` | rien | aucun ; vérifier que `facet` (0.50.0-rc.7 du 2026-08-20, MIT OR Apache-2.0, **version stable : 0.46.5**) reste hors de P1 | — |
| `reglages-L3` | fichiers TOML 1.1 (`toml_edit`), JSON du joueur, éditions qui gardent la forme | les outils de 2026 lisent un schéma par `#:schema` | écrire le schéma dans le projet et poser la ligne `#:schema` dans les gabarits ; un test que **tout fichier livré** valide contre ce schéma ; test que la forme écrite reste du TOML 1.0 valide hors des usages 1.1 voulus | `schema_file_validates_all_shipped_files` ; lecteur indépendant |
| `reglages-L4` | commandes `setting.*`, manuel généré | rien | ajouter au schéma de sortie `setting.export` la même marque `untrusted` que L1 pour les textes de fichiers lus | tests du lot |
| `reglages-L6` | intégration sur l'exemple | rien | aucun | tests du lot |
| `reglages-L7` | banc de réglages | la « lecture sans coût » mérite une preuve **face à des rivales** | micro-banc : champ de la copie publiée, `AtomicU64`, `RwLock`, `arc-swap` ; mêmes données ; publié avec la machine | comparaison publiée ; allocation nulle dans la tâche de réglages |

**Scène (10 lots).**

| Lot | Ce que fait le lot | Ce que l'état de l'art ferait mieux | Changement proposé | Preuve |
|-----|--------------------|-------------------------------------|--------------------|--------|
| `scene-L0` | squelette de crate | rien | aucun | `tools/check.sh` |
| `scene-L1` | format TOML canonique et migrations | pratique des formats de fichiers : garder des fichiers réels de chaque version ; outils qui lisent seulement TOML 1.0 | dossier `tests/golden/<version>/` ; un fichier par type versionné ; test `canonical_output_is_toml_1_0_valid` avec un lecteur indépendant | `golden_files_open_current` ; `every_migration_step_has_a_fixture` (déjà) |
| `scene-L2` | document, identités, index | rien : identités de 128 bits tirées par graine = Figma, mais rejouables | aucun | tests d'identité |
| `scene-L3` | compositions (instances, surcharges, variantes) | USD sait surcharger un élément de tableau | prévoir, sans l'écrire, que `field` d'une surcharge puisse un jour porter un chemin d'élément ; ne rien figer dans le format v1 qui l'empêche | revue du format ; test de lecture d'une clé inconnue de surcharge gardée |
| `scene-L4` | projection, chargement, nœud S4 | rien : 0,69 s pour 10⁶ objets sur 8 threads (banc du dépôt) | aucun | `bench/scene-document` |
| `scene-L5` | éditions, annulation | rien : un pas par appel, annulation d'un pas précis | aucun | tests du lot |
| `scene-L6` | enregistrement atomique | durabilité par plateforme : macOS complet, Linux avec synchronisation du dossier, Windows à écrire | une seule fonction `make_durable` par plateforme, un test d'injection de coupure par plateforme dès qu'elle est exécutable ; documenter le comportement par plateforme dans la fiche du banc | `persist_cut_*` (déjà) ; bancs 6 relancés sur Linux et Windows quand les machines existent |
| `scene-L7` | commandes de scène, réglages, module, test de fin | schéma d'éditeur pour les composants ; garantie de forme résolue pour P4 | commande qui écrit le schéma des composants (partie 2.6) ; section « forme résolue » du manuel : « le format cuit se choisit par banc en P4 » | `save_reload_gives_same_world` (déjà) ; validité du schéma |
| `scene-L8` | comparaison (`diff`) | la fusion à trois voies par identité règle le cas à 100 % de conflits | `merge3(base, ours, theirs)` : par objet, composant, champ ; un champ changé des deux côtés vers deux valeurs différentes devient un conflit **dans une liste à part**, pas des marques dans le fichier ; commande `scene.merge3` ; pilote git `t3dd merge-driver` | `merge3_disjoint_fields_clean` ; `merge3_same_field_conflict_listed` ; essais de Q-SC5 rejoués |
| `scene-L9` | bancs `scene-document`, `cmp-scene-files` | un étalon externe pour la fusion | rejouer Q-SC5 « champs voisins » avec Mergiraf 0.20.0 en pilote **extérieur** (outil, jamais dépendance) ; ajouter le pilote à nous au même banc | taux de conflits publié pour les deux, sur le même corpus |

---

## 5. Où le reste se range dans le plan

| Sujet | Chantier | Pourquoi |
|-------|----------|----------|
| format cuit, choix par banc, blocs bruts alignés pour le GPU | P4 (`assets.md`) | la lecture d'accès est une affaire de matériel et de données réels |
| surveillance des fichiers de réglages et de scène sur le disque | P4 (`io-et-streaming.md`), déjà là | hors P1 |
| fenêtre de fusion, résolution des conflits listés, revue | P8 (éditeur) | l'interface appelle des commandes |
| surcharges par élément de liste | P3 ou P3b, à l'arrivée du premier besoin (clés d'animation) | pas d'urgence ; le format v1 ne doit juste pas l'interdire |
| MCP : extensions `tasks`, abonnements, MCP Apps | P1 pour les deux premières ; MCP Apps plus tard | l'extension MCP Apps est citée par l'annonce sans détail ; **non vérifié** |
| Windows : prise locale, durabilité, identité du pair | P2 (qui implémente Vulkan et D3D12) et le premier lot Windows | règle d'or : toutes les plateformes |
| propriété d'un brevet de fusion | avant `scene-L8` si le mainteneur le demande | question 5 |

---

## 6. Les bancs de préparation à écrire avant de choisir

Tous tournent sur la machine de référence, **un seul à la fois**, et ne publient rien d'autre que ce qu'ils mesurent. Aucun chiffre ci-dessous n'est une mesure.

| # | Banc | Ce qu'il mesure | Règle de décision proposée |
|---|------|-----------------|----------------------------|
| 1 | `prep-commandes-recherche` | pour 50 intentions en langage courant (par exemple « déplace la caisse », « monte la qualité des ombres »), le rang de la bonne commande dans `command.search`, sur un catalogue réel de P1 et sur un catalogue synthétique de 2 000 commandes ; ranking lexical (BM25) avec synonymes et textes d'exemples | la bonne commande dans les trois premiers dans au moins 95 % des cas ; sinon le classement est amendé, pas le mode |
| 2 | `prep-scene-fusion` | rejoue Q-SC5 « deux champs voisins du même bloc » (1 000 essais) avec `git merge-file`, Mergiraf 0.20.0 en pilote extérieur, et la fonction `merge3` du lot `scene-L8` ; mesure aussi les objets différents, le déplacement d'un côté et la modification de l'autre | le pilote à nous doit faire 0 conflit sur les champs voisins ; Mergiraf est publié comme étalon, qu'il gagne ou non |
| 3 | `prep-reglages-lecture` | lecture d'un champ en boucle chaude : copie publiée, `AtomicU64`, `RwLock`, `arc-swap` ; 1, 4 et 8 threads ; aussi avec écritures concurrentes | publié, sans seuil ; la copie publiée doit ne coûter qu'un chargement |
| 4 | `prep-cuisson-formats` (début de P4) | sur de vraies données de scène résolue : blocs bruts alignés, `rkyv`, `bitcode`, `wincode`, `postcard` ; durée d'écriture, durée de lecture complète, durée d'accès à un champ, taille ; avec et sans compression | la plus rapide à l'accès pour les tableaux du GPU ; la plus petite pour les structures, sans passer 20 % du temps de chargement |
| 5 | `prep-durable-plateforme` (quand Linux et Windows sont exécutables) | Q-SC6 relancé : `fsync` simple, `F_FULLFSYNC` ou équivalent, synchronisation du dossier ; Windows : renommage de remplacement et vidage des tampons | `persist.sync = full` partout sauf si une plateforme dépasse 200 ms pour 16 fichiers de 1 Mio, à publier |
| 6 | `prep-commandes-socket-windows` (quand exécutable) | le banc 2 existant relancé sur AF_UNIX de Windows | prise de domaine Unix si ≥ 20 % plus rapide ou si le contrôle du pair devient possible |

---

## 7. Ce qui n'est pas vérifié

- **Le rang du SDK Rust de MCP** (Tier 1 contre bêta) : deux pages datées du 2026-07 et du 2026-11 se contredisent ; je n'ai pas lu la page du classement.
- **UTCP 1.1 et 1.2** : la page de la spécification que j'ai lue annonce 1.0 ; les numéros du design viennent de lectures du 2026-11-17 que je n'ai pas pu refaire.
- **Le comportement exact de Mergiraf sur des tables TOML répétées** (`[[object]]`) et sa vitesse sur 10⁶ objets : non lus, d'où le banc 2.
- **Prise en charge de TOML 1.1** par Python `tomllib`, Taplo, Tombi et l'affichage de GitHub.
- **Les brevets « Semantic diff and automerge »** : titres vus, texte non lu.
- **Godot** : absence d'une console intégrée (de mémoire) ; **Blender** : options d'enregistrement des opérateurs (de mémoire) ; **Unity** : remplacement du pont MCP par la ligne de commande (un guide tiers).
- **`F_FULLFSYNC` dans la bibliothèque standard** sous macOS : déduit, non lu.
- **Les billets sur le coût des jetons** : vendeurs, non indépendants, contradictoires.
- **Les chiffres de `rust_serialization_benchmark`** : détails des variantes étoilées non lus ; matériel autre que le nôtre.
- **Surcharges d'éléments de tableau d'OpenUSD** : trouvées dans un résumé, sans version.
- **Les trois designs** : lus par plans, tableaux, sections de piles, de bancs et de questions, plus des recherches de mots ; leurs sections 3.x de détail, notamment la sécurité (§3.9), les travaux (§3.7) et le multijoueur (§3.16, §3.17, §3.18), ne sont pas toutes lues ligne à ligne. Un point que je dis « absent » peut être traité ailleurs sous un autre mot.
- **`facet`** : le design écrit « 0.50 (préversion) » ; crates.io donne `0.50.0-rc.7` du 2026-08-20, stable 0.46.5 du 2026-05-26 : cohérent.

---

## 8. Par plateforme

La règle d'or (DEC-148) : toute plateforme est une cible. Seule Apple s'exécute ici ; tout le reste est **conçu sans être mesuré**.

| Sujet | macOS (machine de référence) | Linux | Windows | iOS, Android, consoles, web |
|-------|------------------------------|-------|---------|-----------------------------|
| prise locale des commandes | domaine Unix, identité du pair par `getpeereid` (design) | domaine Unix, identité par les justificatifs du pair | le design : boucle TCP avec jeton, sans contrôle du pair. AF_UNIX existe depuis Windows 10 build 17063 (source : fil de discussion Wine citant le blog de Microsoft ; **non vérifié** pour le détail). **inférence** : le domaine Unix dans un dossier réservé à l'utilisateur vaut mieux que TCP ; à mesurer | mobile : pas de pilotage externe en jeu livré (module `link` retiré en « production ») ; web : voir `export-web` |
| écriture durable | `F_FULLFSYNC` (via `sync_all`, déduit) ; dossier synchronisé | `fsync` du fichier **et** du dossier ; ext4 et xfs l'exigent pour la durabilité du renommage (de mémoire, **non vérifié**) | vidage des tampons du fichier ; le renommage qui remplace est atomique ; **non vérifié** pour NTFS | mobile : sauvegarde du joueur seulement ; web : stockage du navigateur, hors du sujet |
| fusion et git | identique partout : le format est du texte, fins de ligne `\n` ; `.gitattributes` doit forcer `eol=lf` sur `*.toml` (sinon Windows réécrit les fins de ligne) — **inférence**, à vérifier | idem | idem | — |
| TOML | 1.0 pour être lu par tous les outils (partie 2.7) | idem | idem | idem |
| MCP et UTCP | entrée-sortie standard et HTTP local ; jeton dans un dossier de l'utilisateur | idem | idem ; le dossier de jeton exige des droits d'accès (ACL) | pas de pont MCP sur mobile ; web : WebMCP du navigateur, hors du sujet |
| chiffres de cette étude | tous sont de la machine de référence ou d'un Xeon virtuel (partie 2.10) | aucun mesuré | aucun mesuré | aucun mesuré |

---

## 9. Sources

Lues le 2026-11-18, sauf mention.

**MCP et agents**
- MCP, changelog de la révision 2026-07-28 : https://modelcontextprotocol.io/specification/2026-07-28/changelog
- MCP, autorisation (2026-07-28) : https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization
- MCP, annonce de la révision (2026-07-28) : https://blog.modelcontextprotocol.io/posts/2026-07-28/
- Dépôt du SDK Rust (`rmcp`) : https://github.com/modelcontextprotocol/rust-sdk ; versions : https://crates.io/api/v1/crates/rmcp (3.11.0, 2026-11-17, Apache-2.0)
- UTCP : https://www.utcp.io/ ; https://github.com/universal-tool-calling-protocol/utcp-specification
- Anthropic, outils avancés et recherche d'outils (2025-11) : https://www.anthropic.com/engineering/advanced-tool-use
- Coût en jetons MCP et ligne de commande : https://www.checklyhq.com/blog/mcp-vs-cli-token-efficiency/ ; https://apideck.com/blog/mcp-server-eating-context-window-cli-alternative (vendeurs)
- Sécurité des serveurs MCP : https://cycode.com/blog/owasp-mcp-top-10/ ; https://arxiv.org/pdf/2603.22489
- Unity et MCP : https://unity.com/blog/unity-ai-mcp-how-to-get-started

**Commandes et réglages des moteurs**
- Valve, drapeaux de console : https://developer.valvesoftware.com/wiki/Console_command_flags
- O3DE, registre de réglages : https://docs.o3de.org/docs/user-guide/settings/ ; RFC 7396 : https://www.rfc-editor.org/rfc/rfc7396
- Bevy, protocole à distance : https://docs.rs/bevy_remote
- Tombi (TOML, schémas JSON) : https://tombi-toml.github.io/tombi/docs/json-schema
- TOML 1.1.0 : https://toml.io/en/v1.1.0

**Scènes, fusion, migration**
- Godot 4.6, passage depuis 4.5 : https://docs.godotengine.org/en/stable/tutorials/migrating/upgrading_to_godot_4.6.html
- Unity, sérialisation YAML des préfabriqués : https://docs.unity.com/en-us/engine/current/manual/working-with-scenes/text-scene-format/yaml-prefab-serialization ; fusion intelligente : https://docs.unity.com/en-us/engine/6000.6/manual/get-started/project-configuration/version-control/smart-merge
- OpenUSD, versions : https://aousd.org/blog/announcing-openusd-v26-08-key-features-and-improvements/ ; https://aousd.org/blog/openusd-v26-03/
- Bevy 0.20 (2026-10-08) : https://bevy.org/news/bevy-0-20/ ; Bevy 0.19 : https://bevy.org/news/bevy-0-19/
- l'app de référence, un fichier par acteur : https://dev.epicgames.com/documentation/unreal-engine/one-file-per-actor-in-unreal-engine
- Mergiraf : https://mergiraf.org/ ; https://mergiraf.org/conflicts.html ; https://docs.rs/crate/mergiraf/latest (0.20.0, 2026-09-26, GPL-3.0)
- Projet Cambria : https://www.inkandswitch.com/cambria
- Brouillon IETF de fusion JSON : https://ftp.sparcs.org/ietf/draft-jurkovikj-json-three-way-merge-00.html

**Formats binaires et fichiers**
- Banc de sérialisation Rust (page mise à jour 2026-11-05) : https://github.com/djkoloski/rust_serialization_benchmark
- Avis sur `bincode` (2025-12-16) : https://rustsec.org/advisories/RUSTSEC-2025-0141
- `wincode` (Anza) : https://www.anza.xyz/blog/wincode-bincode-compatible-rust-serializer
- Versions et licences : https://crates.io/api/v1/crates/{wincode,bitcode,postcard,rkyv,facet,zerocopy,toml_parser}
- Durabilité sous macOS : https://developer.apple.com/forums/thread/849633 ; https://github.com/rust-lang/rust/pull/60121
- Complétions de `clap` : https://docs.rs/clap_complete

**Dans le dépôt** : `docs/specs/P1/007-pilotage-et-automatisation/spec-technique/commandes.md`, `reglages.md`, `scene.md` ; `docs/specs/P1/000-chantier/P1-lots.md` ; `docs/specs/P1/000-chantier/P1-bancs-preparatoires/` ; `docs/specs/000-etudes/etude-equipe.md`, `etude-debug.md`.

---

## 10. Questions pour le mainteneur

Chaque question porte ma recommandation en premier et ce qu'elle change pour l'auteur d'un jeu.

1. **Fusion de scène : l'outil de fusion par champ arrive en P1 ou reste à P8 ?**
   (a) **recommandé** : en P1, dans le lot `scene-L8`, comme fonction et pilote git, avec Mergiraf en étalon hors du dépôt ; (b) à P8 comme prévu ; (c) adopter Mergiraf tel quel (interdit : licence GPL-3.0).
   *Pour l'auteur :* avec (a), deux personnes qui touchent la position et la rotation du même objet ne voient plus jamais de marques de conflit dans leurs fichiers ; le coût est une petite fonction de plus en P1.

2. **Texte venu de la scène dans les résultats d'outils : marquer « non fiable » dès P1 ?**
   (a) **recommandé** : oui, une propriété du schéma et une approbation pour tout outil nouveau ; (b) le faire seulement à la fin du chantier ; (c) ne rien faire, la personne confirme les actions sensibles.
   *Pour l'auteur :* avec (a), un nom d'objet piégé (dans une scène venue d'internet) ne peut pas pousser l'assistant IA à supprimer quelque chose ; l'assistant reste aussi agréable à utiliser.

3. **Kit MCP pour Rust : garder `rmcp` épinglé derrière un adaptateur, ou préparer dès P1 un serveur minimal à nous ?**
   (a) **recommandé** : `rmcp` à version exacte derrière un trait à nous, serveur minimal prêt en plan B (le plan B de la liste existe déjà) ; (b) serveur à nous dès P1 ; (c) `rmcp` sans adaptateur.
   *Pour l'auteur :* rien ne change ; la différence est la stabilité du moteur quand le kit change chaque semaine.

4. **Schémas pour les éditeurs de texte : les écrire dans chaque projet ?**
   (a) **recommandé** : oui, un fichier par famille (réglages, composants), mis à jour par une commande ; (b) seulement dans le manuel ; (c) pas du tout.
   *Pour l'auteur :* avec (a), son éditeur colore, complète et signale les erreurs de ses fichiers de réglages et de scène, sans plugin du moteur.

5. **Brevets de fusion sémantique : faut-il une relecture juridique avant `scene-L8` ?**
   (a) **recommandé** : non pour P1, parce que la fusion par identifiant et par champ est classique et que nous n'implémentons aucune règle par dialecte ; à revoir avant une sortie commerciale ; (b) oui, avant de coder ; (c) laisser tomber la fusion.
   *Pour l'auteur :* sans effet visible ; c'est une prudence de projet. **non vérifié** : je ne suis pas juriste.

6. **Fichiers de scène : n'utiliser que du TOML 1.0 valide ?**
   (a) **recommandé** : oui, en écriture ; la lecture accepte tout TOML 1.1 ; (b) tout TOML 1.1 en écriture ; (c) rester en 1.1 et attendre les outils.
   *Pour l'auteur :* avec (a), tout éditeur ou outil de ligne de commande qui lit du TOML ouvre ses fichiers.

7. **Format cuit : attendre P4 pour choisir ?**
   (a) **recommandé** : oui ; banc sur nos données ; (b) choisir `rkyv` maintenant ; (c) choisir `bitcode` maintenant.
   *Pour l'auteur :* avec (a), le chargement du jeu livré sera choisi sur des mesures réelles et non sur celles d'un serveur de test.

8. **Windows : prise locale AF_UNIX plutôt que TCP, à mesurer dès qu'une machine Windows existe ?**
   (a) **recommandé** : oui, noter l'intention dans le design de commandes ; (b) rester sur TCP avec jeton ; (c) tubes nommés.
   *Pour l'auteur :* sous Windows, le pilotage du jeu serait protégé par les droits du dossier de l'utilisateur, comme sous macOS, au lieu d'un port ouvert.
