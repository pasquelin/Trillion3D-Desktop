# presentation — amendement 39
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](README.md)

**Amendement 39, « Les noms des producteurs de `input.status` écrits une fois »** — **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-14 ; écrit par l'implémenteur de `lot/doublons-44-restes`, parti de `develop` à `0420b3821`, pour la chasse aux doublons, après le deuxième tour de sa relecture complète (décisions de l'agent qui conduit, DEC-090) ; numéro vérifié libre le 2026-12-14 sur `develop` et sur toutes les branches locales (38 le plus haut) ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Changement | Section |
|---|------------|---------|
| 1 | **Le producteur de la fenêtre** se nomme d'après le module des fenêtres qui prête son anneau, `t3dd_module::MAIN_THREAD_MODULE` (`window`), au lieu de l'écrire : le même sens, un producteur nommé par le module qui le prête, et la même source que les essais (`module/tests.rs`, `WINDOW`) | §9 |
| 2 | **Les autres producteurs ont chacun leur constante** (`crates/t3dd_input/src/commands/status.rs`) : `GAME_CONTROLLER` (`game_controller`) et `INJECTION` (`injection`), qui nomment aussi le chemin que le producteur lit (un nom pour les deux), `PADS` (`pads`), `RAW` (`raw`) et `PLATFORM_PREFIX` (`platform-`, suivi du rang du producteur d'un kit de console). Ce ne sont pas des noms de module : aucune constante de module ne leur convient. Les essais du module prennent `INJECTION` et `PLATFORM_PREFIX` ; l'essai qui fige le nom de chaque chemin (`every_path_of_the_engine_has_its_name`) les garde écrits, sa référence | §9 |
| 2 bis | **Repris après le troisième tour de la relecture** : l'essai `every_producer_has_its_visible_name` fige en clair les noms visibles (`window`, `game_controller`, `pads`, `raw`, `injection`, `platform-<n>`) et les deux mots de la source du temps ; ces mots (`auto`, `reception`) sont ceux que la réflexion publie pour le choix `input.os_timestamp` (`time_source_word`, constante, qui lit le nom au rang du choix ; `OsTimestamp` prend `#[setting_choice(table, crate)]` pour donner ce rang dans la crate), au lieu d'être réécrits ; le nom du chemin du kit des essais s'écrit une fois (`KIT_PATH`) | §9 |
| 2 ter | **La FNV-1a de la clé d'un écran** : la note 3 de l'amendement de la clé d'un écran (« la seule FNV-1a du moteur, `t3dd_reflect::shape::Fnv` ») se lit désormais `t3dd_base::Fnv`, la même fonction descendue dans la base (`core.md` amendement 91, `ecs.md` amendement 72) ; mêmes valeurs | §3.8 |
| 3 | **Ce qui change de visible** : rien, les noms sont les mêmes. **Coût** : aucun | — |

**État de l'art (DEC-313)** : sans algorithme. **Défauts évités** : D14 ; les autres sans objet.

