# Ce que la fin de `commandes-L1` a trouvé

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 4 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la fin du lot `commandes-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les entiers de 64 bits se lisent sous la seule forme du schéma (`ecs.md` amendement 10) | §3.3.1 |
| 2 | `args` de `command.call` et des étapes de `command.run_batch` est un objet JSON, dans le schéma comme à la porte ; un texte est refusé (une seule forme) ; `run_batch` n'a pas de `dry_run` à lui : l'essai à blanc de la requête vaut pour tout le lot | §3.4, §9 |
| 3 | `script.run` au rythme `recorded` : quand la ligne suivante est à venir et qu'aucune réponse n'est attendue, le travail dort jusqu'à son instant (`JobCtx::sleep`), il ne répond jamais `Continue` à vide ; un travail annulé ou fini retire sa boîte de réception ; les points de contrôle sont comptés dans `unchecked_checkpoints` tant qu'un travail n'a pas l'empreinte du monde, que le lot qui la lui donne (intégration du monde, `ecs.md`) vérifie | §3.17 |
| 4 | la fin appliquée à la frontière d'une commande globale s'applique au lot de service, comme le design le prévoit, au lieu d'être refusée à l'inscription ; un `job.cancel` qui arrive après que la fin est posée répond `stopped: false` et l'état `finishing`, et la fin s'applique | §3.4.1 |
| 5 | l'écriture de `session.export_script` avec `path`, comme la reprise de `job.resume`, est un travail sans invocation ; le résultat rend l'identifiant du travail | §3.17 |
| 6 | `job.list` liste les travaux du processus, avec `state` et `cursor` comme au §9 | §9 |
| 7 | une commande qui touche un fichier rend `pending` puis son enveloppe finale (`job.resume` d'un point de reprise, `backup.list`), par la règle des fichiers (amendement [`003-ce-que-commandes-l1-a-precise`](003-ce-que-commandes-l1-a-precise.md), point 7) | §3.4.1 |
| 8 | entrent au §4 : `reflected_struct!` accepte `as "nom"` ; `GateCheckFn` et le déclarant `checked_by` ; `applied_at_boundary(ApplyFn)` ; `JobCtx::state`, `sleep`, `job`, `files` ; `Registry::service_storage` ; `StorageBackend` à ticket et réveil ; les codes internes `command.storage_waiting` et `command.files_in_job` ; le compteur `lost_jobs` ; le champ `reason` de `command.list` | §4, §9 |
