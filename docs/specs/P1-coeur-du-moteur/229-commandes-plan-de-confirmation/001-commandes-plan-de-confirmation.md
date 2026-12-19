# 229 — `commandes-plan-de-confirmation`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : le plan qu'une personne voit avant de confirmer l'appel d'une commande globale est celui d

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-plan-de-confirmation` (neuf, 2026-12-01 ; `commandes.md` [`006-commandes-securite.md` §3.9.2](../007-commandes-et-pilotage/006-commandes-securite.md), second pas, validé par DEC-233 le 2026-12-01 (`f7b64fb9`) ; l'arrêt 3 de l'auteur du premier temps de `reglages-ecriture-admin`)
- **Contenu** : **le plan qu'une personne voit avant de confirmer l'appel d'une commande globale est celui de son essai à blanc, fait au nœud S2 avec ce que le lot prête** : l'appel mis en attente suit la file de la piste principale à son rang ; au nœud S2, son plan est fait, puis l'appel est mis en attente avec lui (jeton, `confirmation.requested`) et `needs_confirmation` part avec le jeton et le plan ; un essai à blanc qui refuse rend son refus, rien n'attend ; table pleine : `busy` ; le verrou de la table pris seulement s'il est libre, sinon au passage suivant de S2 ; appels immédiats et de piste inchangés ; le repli de la porte de `t3dd_settings` retiré s'il n'est plus atteint (avec celui des plans de profil, point 90 (b))
- **Fichiers possédés** : `crates/t3dd_command/src/gate.rs` (l'étape 5 d'une commande globale), `src/boundary.rs` (au nœud S2), les lignes de `src/envelope.rs` que l'auteur nomme avant d'écrire, s'il en faut ; leurs essais ; les essais des autres crates qui attendent `needs_confirmation` d'une commande globale dès la porte, nommés par l'auteur avant d'écrire (dont `crates/t3dd_settings/tests/commands_calls/admin_writes.rs`) ; `crates/t3dd_settings/src/commands/session.rs` et `set.rs` (le repli `unlent`, retiré s'il n'est plus atteint) ; dans `crates/t3dd_settings/src/commands/admin_writes.rs`, les seules lignes de `class_admits`, qui appelle `Registry::admit_class` rendu public (point 89 (e))
- **Dépend de** : `reglages-ecriture-admin`, second temps, fusionné ; jamais en même temps qu'un lot qui tient l'un de ses fichiers (`gate.rs`, `boundary.rs`, `envelope.rs`, `src/commands/session.rs`, `set.rs` et `admin_writes.rs` de `t3dd_settings`, `tests/commands_calls/admin_writes.rs`, et les essais des autres crates qu'il nomme, dont ceux de `t3dd_link` que tient le premier pas du second temps de `commandes-L3`), vu à son départ dans les arbres ouverts et dans les lignes des lots non fusionnés (dont `commandes-L14`, `commandes-L15`, `commandes-reprise-une-place`, `commandes-L4e`, `reglages-retours`, `reglages-ecriture-directe`) ; rien ne l'attend ; l'écart reste dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` jusqu'à sa fusion, et le rapport de P1 le dit s'il n'est pas fusionné à la porte
- **Critère de fin** : `tools/check.sh` ; relecture complète et conformité
- **Tests et bancs portés** : `a_parked_global_call_shows_its_dry_run_plan`, `a_call_its_dry_run_refuses_is_not_parked`, `a_call_parked_while_the_table_is_held_waits_for_the_next_pass`, `the_plan_a_person_sees_names_the_value_before`, `a_profile_write_holding_a_marked_value_is_refused_before_a_person` (point 90 (a)) ; chacun vu tomber sur sa faute posée ; **pas lancé** : attend la fusion du second temps de `reglages-ecriture-admin`; **2026-12-02** (`commandes.md` [`006-commandes-securite.md` §3.9.2](../007-commandes-et-pilotage/006-commandes-securite.md)) : trancher avant de coder les deux cas du nœud S2 (des lignes suivantes jouées avant la pause en rythme enregistré ; un appel mis en attente après la fin du rejeu), avec les trois essais que le point nomme, dont `a_global_line_parked_at_the_service_pass_pauses_its_replay` ; part après la fusion de `reglages-ecriture-admin`

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
