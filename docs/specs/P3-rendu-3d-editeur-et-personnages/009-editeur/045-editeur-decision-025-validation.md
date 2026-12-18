# editeur — amendement 25
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 25 (2026-12-14 ; **Validé par la session des doublons le 2026-12-14, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en 3 tours, conformité ; à confirmer par le mainteneur à son retour.** ; écrit par l'implémenteur de `lot/doublons-44-restes`, parti de `develop` à `0420b3821`, pour la chasse aux doublons, après le premier tour de sa relecture complète (décisions de l'agent qui conduit, DEC-090) ; numéro vérifié libre le 2026-12-14 sur `develop` et sur toutes les branches locales (24 le plus haut, sur `lot/calibreur-apercu`) ; jumeau de `core.md` amendement 91 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur, commande ni dépendance neufs, aucun `unsafe`)

| # | Changement | Section |
|---|------------|---------|
| 1 | **`t3dd_controls::MODULE_NAME`** (public, `controls`), comme les autres crates de module : le nom sous lequel ses essais gèlent ses ensembles de réglages (`module_tests.rs`, `settings_tests.rs`) et que l'éditeur met en vigueur. La liste des modules que l'éditeur met en vigueur (`engine_settings.rs`, `APPLIED_MODULES`) prend aussi `SETTING_MODULE`, `TASK_MODULE`, `EDITOR_MODULE` et `t3dd_engine::settings::FACADE_MODULE`, rendu public pour elle (repris après le deuxième tour de la relecture) ; reste écrit `system_ui`, dont la crate de l'éditeur (`config.rs`, modifié par `lot/calibreur-apercu`) sera reprise dans un lot à part. Le répertoire généré d'`examples/p1-simulation` (`engine_modules.rs`, `@generated` par `project.module.generate`) écrit `controls` depuis le manifeste de la crate, sa déclaration : le jeu ne dépend pas de `t3dd_controls`, et le fichier ne se modifie pas à la main | §14 |
| 2 | **Ce qui change de visible** : rien. **Coût** : aucun | — |

Le statut et le bloc « Validation » ne changent pas.

