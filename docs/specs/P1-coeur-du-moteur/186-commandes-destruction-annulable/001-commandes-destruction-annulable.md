# 186 — `commandes-destruction-annulable`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : une commande destructrice dit son retour (way_back) ou porte la marque « ne peut pas être 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-destruction-annulable`
- **Contenu** : une commande destructrice dit son retour (`way_back`) ou porte la marque « ne peut pas être annulée » ; `check_decl` refuse celle qui n'a ni l'un ni l'autre ; les copies gardées par groupe, avec leur ordre ; `backup.list`, `backup.restore {group}` ; `StorageReads::facts` et `set_aside` ; l'accord d'une personne pour ce qui perd son travail, jamais donné à l'avance (DEC-270, DEC-274)
- **Reçu de la spec 189** : `memory.pressure.simulate` déclarée destructrice, avec `undone_by = result` ; un champ de `Plan` pour les octets rendus, rempli par `memory.trim`, et l'essai `unmarked_commands_replace_nothing` (`014-core-surface-de-commande.md` §9)
- **Fichiers possédés** : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`021-commandes-decoupage-en-lots.md` §14](../007-commandes-et-pilotage/021-commandes-decoupage-en-lots.md) (la liste complète) ; des lignes de `t3dd_settings` par exception ; par exception, pour ces seules lignes, le fichier des commandes de `crates/t3dd_link` (la marque de `link.connection.close`, le retour de `link.connection.set_grants`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`003-commandes-architecture.md` §3.1.2](../007-commandes-et-pilotage/003-commandes-architecture.md))
- **Dépend de** : `commandes-L3`, `L13`, `L14`, `L15` fusionnés ; aucun lot ouvert sur les fichiers de `t3dd_settings`
- **Critère de fin** : `tools/check.sh` et les essais nommés au point 74 (`loss_needs_a_person_even_when_granted`, `loss_never_approved_by_an_agent` compris)
- **Tests et bancs portés** : point 74

## Précisions et choix

1. Un appel, ou un travail entier, garde ses copies dans un seul groupe. Quand il garde deux copies d'un fichier, `backup.restore {group}` remet la plus ancienne : ce que le fichier contenait avant l'appel. `persist.backups_kept` retire donc d'abord les versions du milieu d'un appel. La première copie de l'appel en cours reste toujours : le fichier peut avoir une copie de plus que la borne, jusqu'à l'écriture suivante.
2. Une commande qui a remplacé ou retiré un fichier rend d'elle-même `backup.restore` et le groupe. Son code n'écrit rien pour cela.
3. Avant l'application, `way_back` dit la déclaration, sans arguments. Après un échec, ou quand rien n'a été retiré (`unchanged` compris), `way_back` est `null`.
4. Deux formes s'ajoutent à la déclaration : `undone_by = result` (la réponse nomme la commande) et `while` (la condition du retour).
5. `undo = recoverable` rend la commande destructrice : elle dit son retour.
6. `backup.restore {group}` attend une personne quand l'appelant n'a pas `admin` : ses arguments ne disent pas quels fichiers il touche.
7. Un groupe à qui il manque une copie n'est pas remis par moitié. `backup.list` nomme le fichier manquant.
8. Une restauration qui crée un fichier absent ne sait pas le retirer de nouveau : son `way_back` est `null`.
9. La reprise d'une écriture coupée garde d'abord une copie de ce qu'elle efface. Chaque ligne de `persist.pending.resume` nomme son groupe.
10. `editor.rescue.remove` porte `loses_work` : la copie de secours est le travail d'une personne. `editor.history.clear` ne le porte pas : la scène reste.
11. L'alerte de l'éditeur annonce une perte pour toute commande marquée « ne peut pas être annulée », `play.player.remove` comprise.
12. Un maillage nommé vient de ses arguments, pas d'une personne : `render.mesh.destroy` rend l'appel exact de `render.mesh.create`.
13. Une commande d'un fournisseur qui porte `loses_work` attend une personne à chaque appel, comme une commande du moteur. Le retour que le fournisseur écrit n'est pas relayé : il nomme une commande de son registre, que le moteur n'a pas.

## Commandes destructrices

| Commande | Retour ou marque |
|---|---|
| `history.undo` / `history.redo` | l'une par l'autre |
| `history.clear` | `history.restore` |
| `backup.restore` | `backup.restore`, le groupe de ce qu'elle a remplacé |
| `play.binding.set` | elle-même, avec la liaison d'avant |
| `job.cancel`, `confirmation.reject`, `persist.pending.resume`, `script.run`, `command.run_batch` | nommé par la réponse |
| `memory.pressure.simulate` | nommé par la réponse : elle-même, avec le niveau d'avant |
| `utcp.export_manual`, `shader.inventory.export`, `shader_build.run`, `shader_build.artifact.export`, `shader_build.bindings.generate`, `gpu.surface.export`, `gpu.texture.export` | `backup.restore`, le groupe des fichiers remplacés |
| `http.disable` | `http.enable`, avec le port d'avant |
| `module.disable` | `module.enable`, sans `cascade` ; avec `cascade`, la réponse dit ce qui reste à rallumer |
| `render.mesh.destroy` | `render.mesh.create`, avec la forme retirée |
| `play.player.remove` | ne peut pas être annulée |
| `engine.stop` | ne peut pas être annulée |
| `render.view.close` | ne peut pas être annulée |
| `render.helpers.clear` | `render.helpers.add` pour un lot d'aides ; pour plusieurs, le résultat donne chacun |
| `window.destroy` | le résultat donne la fenêtre, à refaire par `window.create` |
| `world.track.close`, `task.counter.clear`, `frame.output.activity.clear` | ne peut pas être annulée |
| `system_ui.notification.destroy`, `system_ui.notification.clear` | ne peut pas être annulée |
| `editor.log.clear`, `editor.recent_project.remove`, `editor.shortcut.restore` | ne peut pas être annulée |
| `dev.setting.set`, `dev.setting.clear`, `dev.setting.save`, `dev.setting.schema.generate` (l'outil du dépôt) | ne peut pas être annulée par une commande : l'outil n'a pas `backup.restore` ; sa réserve garde la version d'avant |
| `shader.inventory.clear` | ne peut pas être annulée |
| `shader_build.job_cache.clear` | ne peut pas être annulée |
| `editor.history.clear` | ne peut pas être annulée |
| `editor.rescue.remove` | ne peut pas être annulée, perd le travail d'une personne |

Retirent ou remplacent, et restent à marquer par leur spec :

| Commandes | Spec |
|---|---|
| `engine.stop {discard_unsaved}` qui garde d'abord le travail | 188 |

Marquées par le lot de la spec 187 :

| Commandes | Retour ou marque |
|---|---|
| `setting.*` et `project.build_setting.set` | `001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md` |
| `entity.*`, `component.*`, `world.resource.set`, `world.random.set` | `004-monde-entites-et-composants/013-surface-de-commande.md`, 32.5 |
| `editor.entity.move` et `.remove`, `editor.entity_name.set`, `editor.position.set`, `.rotation.set`, `.scale.set`, `editor.visibility.set` et `.set_chosen`, `editor.colour.set`, `editor.colour_shown.set`, `editor.edit.redo` | `editor.edit.undo` |
| `editor.edit.undo` | `editor.edit.redo` |
| `editor.history_step.set` | elle-même, avec la ligne quittée |
| `editor.scene.open`, `editor.rescue.restore` | `editor.scene.open` de la scène d'avant ; avec des changements abandonnés, la réponse dit ce qui est perdu |
| `editor.project.open`, `.create`, `.close` | `editor.project.open` du projet d'avant |
| `editor.document.close` | `editor.document.open` |
| `editor.app.close` | `editor.app.cancel_close`, tant que la fenêtre n'est pas fermée |
| `editor.shortcut.set` | elle-même, avec les touches d'avant ; des touches prises à une autre action ne reviennent pas par un seul appel, et la réponse le dit |
| `editor.swarm.add` et `.remove` | l'une par l'autre, tant qu'aucune boîte n'a changé |
| `editor.layout.restore` | ne peut pas être annulée |

Choix pour l'éditeur : un retour possible ne demande aucune confirmation de plus. Un accord reste demandé seulement là où un travail non enregistré se perd. `editor.scene.save` et `.save_as` gardent la version remplacée dans `.t3dd/backup`, à côté de la scène (`editor.scene_file.copies_kept`). `backup.restore` n'atteint pas ce dossier : leur réponse nomme donc `editor.scene_file.restore`, avec le numéro de l'enregistrement. Sans copie gardée, la réponse dit que la version remplacée est perdue.

**Une commande oubliée est refusée.** `check_decl` ne voit que ce qu'une commande déclare. L'essai `every_command_says_what_it_takes_away` (`xtask/src/ways_back.rs`) lit donc toutes les déclarations du dépôt. Chaque commande qui n'est pas `observe` dit son retour, porte la marque, ou a sa ligne dans `tools/commandes-sans-retrait.tsv`, avec la raison. Une ligne de trop est refusée aussi. L'essai croit la raison écrite : la relecture la vérifie.

Ne retirent rien (la liste complète est `tools/commandes-sans-retrait.tsv`) : `journal.clear` et `gpu.validate.clear` déplacent une marque ; `shader_build.key.create` ne remplace jamais une clé ; `system_ui.alert.destroy`, `system_ui.context_menu.destroy` et `system_ui.file_dialog.destroy` ferment une question sans réponse ; `dev.crate_map.generate`, `dev.notification_bundle.*`, `dev.bench.run` et `dev.build_time.run_series` écrivent ce qui se refait ; `memory.trim`, `gpu.memory.trim`, `render.scene.trim`, `render_graph.memory.trim`, `shader.trim` et `shader_build.job_cache.trim` rendent ce qui se refait.

## Rapport

Le lot fait tout le contenu de la ligne, et ce qu'il a reçu de la spec 189. Le contrôle `tools/check.sh --lot` tourne sur GitHub, à chaque envoi de la branche `lot/destruction-annulable`.

- **Fait** : les marques et leur contrôle au gel (`check_decl`), les copies par groupe et leur ordre, `backup.list`, `backup.restore {group}`, `StorageReads::facts`, `set_aside`, l'accord d'une personne pour ce qui perd son travail, l'octet rendu dans `Plan`.
- **Essais** : ceux du point 74, dans `crates/t3dd_command/src/tests/destruction.rs`. Chacun dit la faute qu'il doit voir. S'ajoutent : `a_restore_is_undone_by_another`, `a_group_with_a_copy_gone_is_not_put_back_by_halves`, `what_a_call_found_is_dropped_last` et `a_federated_loss_asks_a_person_at_each_call`.
- **Faute vue rouge** : un travail de fond perdait son retour en chemin, et sa réponse disait `way_back: null`. Six essais l'ont vue sur GitHub. La réponse reprend maintenant ce que chaque pas du travail a dit.
- **Pas dans le lot** : `link.connection.close` et `link.connection.set_grants` n'existent pas encore. La spec qui les écrit leur donne leur marque : `check_decl` la demande.
