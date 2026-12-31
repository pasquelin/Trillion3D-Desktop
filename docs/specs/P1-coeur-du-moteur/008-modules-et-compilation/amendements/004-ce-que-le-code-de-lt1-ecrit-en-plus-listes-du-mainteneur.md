# Ce que le code de LT1 écrit en plus : listes du mainteneur, identifiants, fichiers

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · texte n° 4 de cette spec.

Ce que la conformité de `core-LT1` a trouvé dans le code sans le trouver dans le design. Le code est déjà fusionné ; cette section écrit ce que le code fait.

1. **Listes du mainteneur (§15.12).**
   - `MECHANIC_CRATES` : les crates de mécanique de jeu, qui doivent être des modules (`mechanic-without-module`). `t3dd_camera` et `t3dd_save` viennent de §15.18 ; `t3dd_inventory`, `t3dd_dialogue`, `t3dd_quest` et `t3dd_ability` ont été choisies par le lot, en attendant que le design de P7 (la spec des mécaniques de jeu (à écrire)) fixe la liste.
   - `EFFECT_CRATES` : `t3dd_effects`, `t3dd_effects_render` et `t3dd_effects_tools`, refusées sur un serveur (`effects-on-server`).
   - `TOOLCHAIN_FILES` : le seul `rust-toolchain.toml` de la racine (DEC-118). L'outil d'export web y ajoutera le sien en P8b (DEC-212).
2. **Identifiants de violation (§15.2)** : `module-not-on-server`, `effects-on-server`, `needs-not-a-fact`, `mechanic-without-module`, `second-toolchain-file`, `unstable-feature-attribute` et `malformed-metadata`, chacun décrit dans `docs/help/en/tools/workspace-tools.md`.
3. **Fichiers du lot LT1 (§14).** La ligne LT1 compte aussi `xtask/src/cli.rs`, `xtask/src/workspace.rs`, `xtask/src/build_time/layout.rs` et `docs/help/en/tools/profiling.md`. Le premier se partage avec LT2, sans conflit, puisque les passes se suivent.
4. **L'étape `profiler-capture` (§15.9).** Une étape nommée de `tools/check.sh`, hors CI, puisque la CI n'a pas les outils de Tracy. Elle prouve qu'une capture lancée après le démarrage, en mode « à la demande », reçoit des zones, et que ce qui précède la connexion n'est pas gardé.
5. **Report à LT3.** `run_ignored_test`, qui cherche dans la sortie de `cargo test` qu'un test nommé a bien tourné, reste en bash dans `tools/check.sh` jusqu'à ce que LT3 le porte dans `xtask` (DEC-224, A1 : le script reste une liste d'étapes).

Aucun `unsafe`, aucune dépendance nouvelle.
