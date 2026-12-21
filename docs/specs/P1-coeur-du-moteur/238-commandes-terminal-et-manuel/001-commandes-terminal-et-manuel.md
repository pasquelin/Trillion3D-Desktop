# 238 — `commandes-L6`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_cli, réglages de l'outil, branchement des project., manuel ; seconde passe : compléti

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L6`
- **Contenu** : `t3dd_cli`, réglages de l'outil, branchement des `project.*`, manuel ; seconde passe : complétions, OpenAPI, `t3dd merge-driver` ; `project.validate` (refuse une table `merge_conflict` et les marques `<<<<<<<`) ; **`007-commandes-les-trois-surfaces.md` §3.12.2** : échanges HTTP de `answer_http` servis sans verrou tenu pendant une attente ; `McpHost` (`&self`, `Send + Sync`) implémenté sur le lien de l'hôte ; **`007-commandes-les-trois-surfaces.md` §3.12.2** : la page du manuel dit la borne `mcp.max_message_bytes` sur les deux transports, la lecture du corps HTTP est bornée, l'exécuteur de `t3dd mcp` en `current_thread` avec `max_blocking_threads(McpSettings::blocking_threads())` ; **DEC-236 (`013-commandes-reglages.md` §9.4, `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md` point 8)** : il **inscrit** `mcp.*` (déclaré par `t3dd_mcp`, `levee-mcp-utcp`) et `project.*` (déclaré par `t3dd_project`, `levee-project`) au lieu de les déclarer ; il déclare `utcp.templates`, `utcp.cli.program` et `utcp.cli.inherited_variables` dans `t3dd_utcp` (exception : le fichier des réglages de `t3dd_utcp`) et inscrit l'ensemble ; `t3dd_mcp` pris avec son option `rmcp` par défaut et `serve_lines` à entrée en propriété (`007-commandes-les-trois-surfaces.md` §3.12.2) ; aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **`007-commandes-les-trois-surfaces.md` §3.12.2** : l'outil qui sert MCP prend la boîte `SettingsInbox` de son serveur et y poste les copies neuves de `mcp.*` de son registre, avec un test ; `001-socle-du-moteur-et-reglages/221-reglages-decision-043-le-service-des-reglages-des-essais-ecrit-une.md` point 9 : la borne de l'hôte comparée à l'attache, refus avant l'envoi ; **`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`006-commandes-securite.md` §3.9.2](../007-commandes-et-pilotage/006-commandes-securite.md) (troisième lecture)** : `mcp.approve_new_tools` se déclare marqué `admin` (`#[setting(…, admin)]`, §9.4), avec un essai de sa marque (faute posée : la marque retirée) ; `cli.catalog_cache_dir` est revu face à la marque (un dossier que l'outil relit) : marqué, ou nommé au point 88 (a) avec sa raison ; chaque commande `project.*` qui écrit un fichier à un chemin que donne l'appelant reçoit la vérification de la garde des fichiers (iii)
- **Fichiers possédés** : `crates/t3dd_cli/**` sauf `tests/dev_federation.rs` ; `docs/help/en/commands-and-automation/commands.md` ; exception (`013-commandes-reglages.md` §9.4 : dans `crates/t3dd_utcp`, `src/settings.rs` (neuf, `utcp.*`), `src/lib.rs`, `src/endpoints.rs`, `Cargo.toml`, et la ligne de `Cargo.lock`
- **Dépend de** : `commandes-L3`, `L4`, `L5` ; `core-L8` ; `reglages-L1`, `L2` ; `scene-L10`, `reglages-L3` (seconde passe) ; `levee-mcp-utcp`, `levee-project`, `commandes-L4d` (DEC-236, DEC-237) ; `reglages-ecriture-admin` fusionné, ses deux temps (la marque, la garde des fichiers, et les trois programmes de `project.*` marqués avant que l'outil les inscrive)
- **Critère de fin** : C-8 sur trois compositions ; `parity_terminal_to_catalog`, `http_rejects_*` ; `project_validate_refuses_merge_conflict`, `project_validate_refuses_text_marks`
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
