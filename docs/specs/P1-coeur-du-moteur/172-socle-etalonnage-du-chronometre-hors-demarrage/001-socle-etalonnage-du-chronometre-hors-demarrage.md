# 172 — `demarrage-etalonnage`

- **Famille** : P1
- **État** : EN COURS (code écrit ; `bench/demarrage` écrit, pas encore mesuré)
- **Ce que c'est** : l'étalonnage du chronomètre sort du chemin de démarrage : environ 210 ms observés sur 450 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `demarrage-etalonnage` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 16 (j), 2026-11-27 ; **à ouvrir**)
- **Contenu** : **l'étalonnage du chronomètre sort du chemin de démarrage** : environ 210 ms observés sur 450 ms de démarrage, pour un budget de 20 ms (Q-7) ; une tâche de service, le chronomètre lit l'horloge du système jusqu'à sa fin ; **`002-boucle-d-image/004-point-de-service-et-publication.md` A13.95 (e)** (2026-11-28) : ce lot regroupe les mesures de la machine faites au démarrage : il lance aussi la mesure de saturation des copies (`memory.copy_saturation_threads` : quand, sur quels fils, jamais dans une frame), la range par machine dans `os.user_cache_dir` et publie le fait ; la règle et ses trois réglages viennent de `frame-L4`
- **Fichiers possédés** : à fixer à son départ (le chronomètre du socle, la façade)
- **Dépend de** : `core-L7a`
- **Critère de fin** : `bench/demarrage` confirme
- **Tests et bancs portés** : à fixer à son départ

## Ce que fait le lot

### Fichiers possédés, fixés au départ

- Socle : `crates/t3dd_base/src/time.rs`, `crates/t3dd_base/tests/stopwatch_before_calibration.rs`.
- Façade : `crates/t3dd_engine/src/run/copies.rs`, `crates/t3dd_engine/src/run/copies/tests.rs`, `crates/t3dd_engine/tests/stopwatch_in_the_background.rs` ; leurs points d'appel dans `src/boot/mod.rs`, `src/engine_commands/mod.rs`, `src/run/` (`start.rs`, `source.rs`, `sink.rs`).
- Tâches : `TaskContext::frame_run_open`, une lecture atomique, dans `crates/t3dd_tasks/src/participant/context.rs`.
- Banc : `bench/demarrage/`.

### L'étalonnage du chronomètre

1. `ThreadStopwatch::start` lit le compteur du processeur s'il est étalonné, sinon l'horloge du système. Il n'étalonne jamais.
2. Un chronomètre garde l'horloge de son départ jusqu'à sa fin. Une mesure ne mêle donc jamais deux horloges : elle n'est ni fausse ni négative.
3. La façade poste `ThreadStopwatch::calibrate` en tâche de service bloquante, à la fin du démarrage.
4. Sans worker de service, rien n'étalonne : l'horloge du système reste. C'est plus lent à lire, jamais faux.
5. Une machine sans compteur stable garde l'horloge du système : `quanta` le décide.

### La mesure de saturation des copies

| Question | Choix |
|----------|-------|
| Quand | au démarrage, si le fait n'est ni donné ni rangé ; de nouveau quand la topologie change |
| Sur quels fils | une tâche de service prépare et rend les tampons ; les copies tournent sur les workers de frame, ceux dont la publication se sert |
| Jamais dans une frame | un tour se coupe en tranches, postées entre deux pas ; une tranche s'arrête dès qu'une frame s'ouvre, et la suivante reprend au même endroit |
| Quel chiffre | le meilleur de `rounds` tours par nombre de fils ; la règle est `copy_saturation_threads` |
| Abandon | une tranche où un fil n'a rien copié est perdue ; après `rounds` × workers tranches perdues de suite, la série s'arrête ; rien n'est rangé ; le fait reste absent jusqu'au démarrage suivant |
| Rangement | un fichier par machine, `t3dd/copy-saturation-<empreinte>`, sous `os.user_cache_dir`, écrit à côté puis renommé |
| Cache abîmé, absent ou d'une autre machine | la mesure se refait, sans erreur |
| Un réglage de la sonde a changé | le fichier dit ses réglages : il ne sert plus, et la mesure suivante le remplace |
| Publication | `engine.info` dit le fait dès qu'il existe ; les réglages dérivés se recalculent |

Le meilleur de plusieurs tours, des tampons plus grands que les caches et la première écriture hors de la mesure suivent les règles publiques de STREAM (<https://www.cs.virginia.edu/stream/ref.html>). L'étalonnage d'au plus 200 ms vient de la source publique de `quanta`.

### Essais

| Essai | Ce qu'il tient |
|-------|----------------|
| `stopwatch_before_calibration` | avant l'étalonnage, l'horloge du système ; un chronomètre en cours ne change pas d'horloge |
| `thread_stopwatch_never_goes_back_on_one_thread` | aucun recul, sur les deux horloges |
| `the_start_leaves_the_calibration_to_a_worker_of_service` | le démarrage n'étalonne pas ; un worker de service le fait |
| `a_round_gives_way_to_an_image` | une tranche cède à une frame |
| `a_round_goes_on_over_its_slices` | un tour plus long que le temps entre deux pas se mesure quand même |
| `the_answer_is_kept_per_machine` | le fichier relu, refait s'il est abîmé |
| `the_loop_of_a_host_measures_and_gives_the_fact` | la boucle d'un hôte mesure et publie |
| `a_fact_given_wins_over_the_measure` | un fait donné évite la mesure |

### Banc

`cargo run --locked --manifest-path bench/demarrage/Cargo.toml --target-dir target/bench/demarrage`. Il reste à mesurer, machine au repos. **Le budget de 20 ms (Q-7) reste à confirmer** : aucun chiffre n'est publié tant que le banc n'a pas tourné. Restent aussi à confirmer par lui :

- le démarrage ne contient plus la durée de l'étalonnage ;
- `start`, `elapsed` et `lap` ne coûtent pas plus qu'avant le lot, une fois le compteur étalonné.

### Limites

- Un jeu très chargé perd ses tranches : il reste sans le fait jusqu'au démarrage suivant.
- L'étalonnage tient un worker de service jusqu'à 200 ms, et `quanta` ne le coupe pas. Sur une machine à un seul worker de service, un travail de service demandé juste après le démarrage attend sa fin. Les essais qui comptent les réveils d'un appel attendent donc d'abord le repos entier de l'hôte.
- Les tampons sont touchés par un seul fil : le cas de plusieurs nœuds de mémoire n'est pas prouvé.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
