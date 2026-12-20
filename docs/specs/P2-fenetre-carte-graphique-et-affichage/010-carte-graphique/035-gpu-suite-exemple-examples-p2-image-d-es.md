# gpu — 12. Plan de tests et de mesures (partie 5/5)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

**Exemple.** `examples/p2-image-d-essai` : ouvre l'appareil hors écran (`gpu.headless =
offscreen`), envoie une mire, l'efface et la copie, la lit par l'anneau de lecture et l'écrit
en PNG par `gpu.texture.export` ; pilotable par le terminal, lançable sans fenêtre ; il prouve
la couche Metal avant que la fenêtre existe. L'exemple à fenêtre du brief
(`examples/p2-fenetre`) est à `presentation.md`.

**Étapes de `tools/check.sh`.** La CI joue le jeu de conformité sur lavapipe (Linux) et WARP
(Windows) ; une étape nommée, `gpu-metal`, le joue sur la machine de mesure (elle n'est pas
dans la CI, faute d'appareil Metal établi sur les machines hébergées, §3.2). Une étape par défaut,
`bridge-alloc` (amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md)), lance les essais d'allocation des crates-frontière sans les
assertions de mise au point ; elle ne nomme que les crates-frontière qui existent, et chaque lot
qui en crée une l'y ajoute (amendement [`003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1`](amendements/003-cinq-precisions-venues-de-la-seconde-partie-de-metal-pont-l1.md), ligne 3) ; elle ne prouve rien pour Metal là où il n'y a
pas de carte (CI comprise), seulement au contrôle complet d'avant fusion sur une machine qui en a
une (ligne de l'essai d'allocation, ci-dessus). Les étapes `test` et `test-all-features` lancent
aussi le binaire d'essai de la surface, sans argument, et `bridge-alloc` avec `--ignored` ; il dit
« skipped » là où il n'y a ni carte ni session graphique (ligne du binaire, ci-dessus).

*Report du amendement [`032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete`](amendements/032-transcription-ce-que-les-sections-15-25-a-15-31-ont-arrete.md) (amendement [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](amendements/029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse.md) à amendement [`031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers`](amendements/031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers.md)).* La seconde commande de l'étape `bridge-alloc`,
`cargo test -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 tests::stop_in_slices::` (profil `dev`, qui a les
assertions de débogage), joue les essais d'arrêt par tranches, des bornes de temps (`#[ignore]`, seuls, hors de la
charge de la suite) : `a_stop_in_slices_ends_within_close_wait` (la carte retenue par `hold-on-gpu` ; trois fautes posées, dont
la fermeture qui compte `close_wait_ms` depuis son propre début), `a_slice_never_spins` (la file armée jamais
atteinte, une centaine d'attentes au plus) ; trois essais en tout, avec leur marge ; elle est la constante nommée `SLACK` (30 ms).
`tools/check.sh` exige « 3 passed » de sa sortie sur un hôte d'Apple (la ligne `host:` de `rustc -vV`) et « 0 passed »
ailleurs, où la bibliothèque `t3dd_gpu_metal` est vide : 3 essais sur Apple et 0 ailleurs (amendement [`031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers`](amendements/031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers.md) ligne 6). Hors de
l'étape, `a_batch_is_held_once` (frontière, Metal 3) ne se bâtit qu'avec l'option `hold-on-gpu` : il tourne à l'étape `test`
d'un contrôle complet, ni par `gpu-metal` ni par `bridge-alloc` (amendement [`031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers`](amendements/031-ce-que-metal-l1-a-code-hors-de-sa-colonne-de-fichiers.md) ligne 4). Le jeu de conformité compte aussi
`an_empty_copy_of_texels_does_nothing` et `an_offset_off_the_texture_copy_step_is_refused` (amendement [`029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse`](amendements/029-ce-que-la-relecture-du-second-temps-de-metal-l1-laisse.md) lignes 2 et 4).

**Les modules au choix (DEC-101)** : `gpu_off_costs_nothing`, `offload_off_costs_nothing` et
`work_graphs_off_costs_nothing` prouvent le coût nul éteint ; le poids de chacun des trois
modules dans un jeu livré (avec et sans) se mesure par la taille du binaire de
`examples/p2-image-d-essai`, publiée au rapport.


