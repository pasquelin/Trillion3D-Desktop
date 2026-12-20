# 152 — `levee-tasks`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_tasks, t3dd_topology : les défauts une fois, depuis TaskSettingSets (33 refus, la dou

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-tasks`
- **Contenu** : `t3dd_tasks`, `t3dd_topology` : les défauts une fois, depuis `TaskSettingSets` (33 refus, la double écriture de L5 ; `ordonnanceur.md` amendement [`026-l-audit-tout-est-reglable-du-code-fusionne`](../005-ordonnanceur-de-taches/amendements/026-l-audit-tout-est-reglable-du-code-fusionne.md) point 1) ; 15 bornes dans les attributs, **sauf une borne ou un défaut qui est exactement une limite de structure : la déclaration lit la constante `Fixed (structure)`** (`task.graphs.limit` lit `MOST_GRAPHS = 1 << 14` en borne haute et en défaut ; `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md` point 9, que le contrôle admet) ; 20 réglages neufs (règles, réserves, les cinq valeurs des amendements, le bruit, la lecture d'horloge ; points 4 à 7) ; plus de valeur ramenée en silence (point 3) ; les plafonds de la sonde (point 8) ; `DEFAULT_FRAME_PERIOD` retiré (point 9) ; les tables par rôle (point 10) ; `set_policy` des arènes (point 11) ; 22 + 18 constantes et les constantes neuves de L5 (points 12 et 13). Taille estimée : 1 400 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **points 15 et 16** (conformité courte) : le point 3 en entier (`task.setting_out_of_range`, plus aucune valeur ramenée), les piles des rôles périphériques, `task.throttle.probe_pieces`, `task.threads.per_place`, la politique des arènes lue sans verrou, un test d'effet par réglage ; **point 22** (conformité finale) : les comptes dérivés de service tenus à leur plage par une fonction commune au registre et au moteur, le plafond des chercheurs compté en workers et arrondi vers le haut (le compte mesuré), `task.max_participants` jamais relevé en silence (une combinaison jugée, les workers de service comptés par sa règle), plus de `max` qui recopie une borne sur un chemin répété, les tours d'attente d'un fil attaché rendus au détachement
- **Fichiers possédés** : `crates/t3dd_tasks/**`, `crates/t3dd_topology/**`, `crates/t3dd_base/src/noise.rs` ; exceptions du point 15 (e) : `crates/t3dd_frame/tests/l2_cases/lots.rs`, `crates/t3dd_ecs/tests/l5_world/graph.rs`, le banc d'essai du pas de `t3dd_ecs` (la ligne de `max_participants`) ; `docs/help/en/scheduler/scheduler.md` (une phrase)
- **Dépend de** : `levee-base`, `levee-alloc` (`ordonnanceur-L5` : fusionné)
- **Critère de fin** : idem
- **Tests et bancs portés** : tests des deux crates ; `defaults_are_those_the_scheduler_runs_with` retiré (sans objet) ; `no_frame_period_waits_nothing` (point 9)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
