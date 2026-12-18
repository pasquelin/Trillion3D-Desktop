# mires — amendement 1, suite 2
Index : [mires.md](001-mires-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

#### A1.12 Les lots

**Ordre et place dans le plan.** Rien ne part avant l'accord du mainteneur sur cet amendement. Aucun de ces
travaux ne prend la place d'un lot du chemin de la première fenêtre (DEC-258). Côté éditeur, **un seul lot,
`calibreur-apercu` (le nom que lui donne le plan), en temps successifs**, par l'agent de l'éditeur, sur sa branche,
après ses suites en cours (DEC-266) et dans l'ordre du plan (la base du moteur d'abord, puis les mires dans
l'éditeur : `002-table-des-lots.md`, « L'éditeur ») : il est le seul à posséder ses fichiers. Ses chemins sont ceux de
l'éditeur aujourd'hui (`examples/p2-apercu`) ; si `editeur.md` lui donne une autre place, ils la suivent. Côté
moteur, des lignes de plus dans `mires-L1a` et `mires-L3`, dans leurs fichiers. Le reste est demandé à
`editeur.md`. *(Accord du 2026-12-03.)*

**Composants (DEC-265, DEC-267).** Le calibreur n'emploie que ceux de `widgets/` : bouton, barre d'outils,
onglets, état vide, poignée de partage, liste. Il lui en manque trois, **demandés à l'agent des composants
avant le temps 0** : la **division d'un onglet en un à quatre volets** (les dispositions de A1.2 C), le **volet
qui montre une image reçue**, la **courbe d'un compte sur la durée** (H). `calibrator.rs` ne dessine rien
lui-même (`no_file_outside_the_components_draws_anything_itself`).

| Lot, temps | Contenu | Fichiers | Attend | Essais nommés, et la faute que chacun voit |
|------------|---------|----------|--------|---------------------------------------------|
| `calibreur-apercu`, temps 0 | le sous-menu, l'onglet Calibreur et ses dispositions, les volets vides qui décrivent, Détails d'une mire ; une table d'exemple tirée des §3.5 et §3.7 ; les mots en quinze langues ; la ligne « Débogage » du menu Outils dans la table du web de l'essai de `sysmenu.rs`, marquée écart voulu au web ; la fenêtre Réglages qui applique aussitôt (F) | `examples/p2-apercu/src/{shell.rs,sysmenu.rs,calibrator.rs (neuf),sample_data.rs,labels.rs,command.rs,documents.rs,panels.rs,config.rs}` | l'accord du mainteneur ; les trois composants ; une place (DEC-266) | `the_debug_menu_lists_every_test_scene_of_the_catalogue_by_family` (une mire absente, ou sous une autre famille) ; `a_test_scene_not_yet_playable_is_greyed_and_says_what_it_waits_for` (ligne active, ou sans raison) ; `a_greyed_test_scene_chosen_in_the_list_places_a_pane_that_describes_it` (un programme lancé, ou rien de placé) ; `a_second_test_scene_opens_beside_the_first` (la seconde remplace la première) ; `a_fifth_test_scene_opens_in_a_window_of_its_own` (un cinquième volet, ou un refus) ; `a_timed_test_scene_never_opens_in_a_pane` (`cadence-under-load` mise dans un volet) ; `the_settings_link_of_a_test_scene_opens_the_window_on_its_domains` (page fausse) ; `every_row_of_the_debug_menu_plays_a_command` (une ligne qui agit hors du registre) ; `the_settings_window_applies_each_value_at_once_and_cancel_puts_back_the_values_from_before` (une valeur qui attend, ou Annuler qui ne rend pas tout) ; `the_calibrator_closed_leaves_nothing_running` (un minuteur, un fil ou une image demandée au repos) ; l'essai existant `each_menu_lists_the_rows_of_the_editor_of_the_style` (la ligne « Débogage » absente de sa table, ou non marquée) ; et `no_file_outside_the_components_draws_anything_itself` (DEC-265) |
| `calibreur-apercu`, temps 1 | l'enfant `p2-image-d-essai` lancé, relancé une fois par geste, arrêté ; son PNG décodé hors de la boucle et montré ; les ensembles inscrits par la règle de A1.4 ; l'écriture de chaque réglage dans la source que dit A1.2 E (1), les fichiers par les commandes `persist` du registre | les mêmes, plus `examples/p2-apercu/src/{child.rs (neuf),engine_settings.rs}`, `examples/p2-apercu/Cargo.toml` | le temps 0 ; la fusion de `gpu-L3` ; l'éditeur qui reprend `develop` | `the_test_image_shown_is_the_file_the_example_wrote` (une ligne décalée, une couleur permutée) ; `a_setting_changed_with_a_scene_open_reaches_it_once` (la mire ne le reçoit pas, ou deux fois) ; `dragging_a_setting_relaunches_once_with_the_last_value` (une relance par pas du curseur, ou une valeur d'avant) ; `every_setting_but_a_build_one_is_written_by_the_window` (un réglage qui n'admet ni la séance ni l'utilisateur, laissé sans écriture) ; `cancel_in_the_settings_window_puts_back_what_the_open_scenes_ran_with` (Annuler ne rend qu'à l'éditeur) ; `the_settings_window_shows_every_set_its_modules_declare` (un ensemble de `gpu`, d'`input` ou de `link` oublié) ; `closing_the_test_image_removes_its_file` (fichier laissé) ; `a_child_that_fails_says_why_in_its_pane_and_the_editor_goes_on` (l'éditeur s'arrête, ou le volet reste muet) ; `no_child_outlives_the_editor` (un enfant encore vivant après l'arrêt forcé de l'éditeur) ; `the_editor_never_waits_on_a_child` (une image de l'éditeur plus longue que sa période pendant une relance ou un décodage) ; `showing_a_test_image_allocates_nothing_per_image` (une allocation par image de l'éditeur avec un volet ouvert) |
| `calibreur-apercu`, temps 2 | une ligne par backend que le binaire tient ; la référence et Metal côte à côte | les mêmes | le temps 1 ; `metal-L1` | `the_reference_and_metal_test_images_open_side_by_side` (deux fois le même backend) ; `a_backend_absent_greys_its_row_with_the_reason` (ligne active sans backend) |
| `calibreur-apercu`, temps 3 et 4 (l'éditeur reste : A1.13 tranchée le 2026-12-03) | temps 3 : la liste lue par `test_scenes.list` au lieu de la table d'exemple, les enfants `t3dd-test-scenes --show` pilotés par le lien, les comptes en direct (lecture hors de la boucle), Pause, Un pas, Recommencer, Montrer le défaut, Juger, les envois de réglages de A1.2 E (2) et (3) ; temps 4 : les mires de la fenêtre lancées dans la fenêtre de leur programme | les mêmes | temps 3 : le temps 2, `mires-L3`, le second temps de `commandes-L3` ; temps 4 : `mires-L5`, puis `mires-L6`, `mires-L7` | `the_counts_of_a_scene_follow_a_setting_at_its_next_boundary` (un compte qui ne bouge pas) ; `reading_the_counts_allocates_nothing_in_the_editor_loop` (une allocation, ou une lecture sur la boucle) ; `a_module_setting_reloads_the_module_not_the_program` (une relance du programme pour un `reload(module)`) ; `a_window_test_scene_opens_in_the_window_of_its_program` (dans un volet) |
| ajouts à `mires-L1a` | le champ `concerns` ; la description élargie de `test_scenes.batch.max` | `crates/t3dd_test_scenes/src/{contract.rs,settings.rs}` (déjà à lui) | ce design validé | `every_scene_names_what_it_concerns` (une mire sans domaine) |
| ajouts à `mires-L3` | `mutant?` de `show`, `test_scenes.readings`, `--show` et `--mutant` de l'hôte, l'arrêt quand le lien de l'éditeur se ferme | `crates/t3dd_test_scenes/src/{commands/**,bin/t3dd-test-scenes.rs}`, `tests/module.rs` (déjà à lui) | comme `mires-L3` | `every_concerned_domain_is_one_the_registry_declares` (un domaine que le registre ignore) ; `show_with_a_mutant_shows_the_defect_and_never_judges` (verdict en mode regarder, ou mutant ignoré) ; `readings_cost_nothing_when_nobody_reads` (un compte tenu ou une allocation sans lecteur) ; `a_setting_set_on_a_showing_host_reaches_the_scene_at_its_boundary` (monde construit sur une copie figée) ; `show_from_the_command_line_opens_the_named_scene` (`--show` ignoré) ; `a_shown_scene_stops_when_its_link_closes` (l'hôte qui joue encore après la fermeture du lien de l'éditeur) |
| le calibreur de l'éditeur, temps 5 (les mires d'image dans des volets, par la surface partagée) | demandé à `editeur.md`, ci-dessous | nommés par `editeur.md` | P3b | nommés par `editeur.md` |

#### A1.13 La question qui restait au mainteneur, tranchée le 2026-12-03

Tout le reste est tranché par les règles écrites (DEC-275, DEC-277, DEC-265, DEC-131) et la demande. La seule
question de cet amendement était : **garder l'aperçu de l'éditeur jusqu'au vrai éditeur (P3b), ou le retirer
comme prévu à la première fenêtre (`exemple-L1`, DEC-259) ?** Elle est **tranchée** par la décision du
mainteneur du 2026-12-03 (accord du 2026-12-03, ci-dessous) : l'aperçu n'est plus jetable, il devient l'éditeur
du moteur et reste ; `exemple-L1` ne le retire plus. **Les temps 3 et 4 du lot `calibreur-apercu` existent**,
sans condition. Les deux réponses offertes et leurs coûts, qui supposaient un aperçu retiré ou remplacé en P3b,
sont retirés. Cet amendement n'a plus de question ouverte ; il attend toujours la validation du mainteneur
(capacité neuve).

#### A1.14 Ce qui n'est pas vérifié

- que `p2-image-d-essai` accepte `--set` et un chemin de sortie : l'exemple n'est pas encore écrit (R10 de
  `gpu-L3`) ; demandé à `gpu.md` (§15), à relire à sa fusion ;
- que l'éditeur peut inscrire les ensembles d'un module par sa seule déclaration, sans faire tourner le module ;
- que l'éditeur peut écrire les fichiers de l'utilisateur et du projet par les commandes `persist` du registre
  (sa fenêtre écrit aujourd'hui dans le registre en mémoire, sans fichier, lu dans `engine_settings.rs`) : c'est
  le travail du temps 1 ;
- que la bibliothèque des menus de l'éditeur (`muda`) montre une bulle sur une ligne de la barre de menus du
  système ; sinon la raison se lit dans l'onglet seulement ;
- qu'aucun composant de courbe ou de volets n'existe déjà sous un autre nom dans `widgets/` ;
- le coût en mémoire d'un enfant `t3dd-test-scenes` : à mesurer à `mires-L3`.

