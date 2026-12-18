# frame — amendement 64
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 64, « Un système du cœur du moteur, écrit une fois : `StepSystem::core` »** — validé par le mainteneur le 2026-12-16 (questionnaire). (2026-12-16 ; écrit par l'implémenteur de `lot/doublons-62-graphify-moteur`, parti de `develop` à `fa7d16916`, pour la chasse aux doublons (le groupe de graphify du 2026-12-16 : `core`, deux copies, et les autres écritures de la même règle) ; numéro vérifié libre le 2026-12-16 sur `develop`, sur toutes les branches locales et distantes et dans les arbres de `git worktree list` (62 pris par `lot/ecs-L10` ; écrit d'abord sous le numéro 63, pris entre-temps par `lot/frame-L5b` : renuméroté 64, vérifié libre le 2026-12-16 sur toutes les branches et dans tous les arbres) ; jumeaux : `workspace.md` amendement 59, `commandes.md` amendement 110, `core.md` amendement 107, `reglages.md` amendement 69 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucune dépendance neuve, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`StepSystem::core(decl)`** (neuf, public, `const`) : un système du cœur du moteur, sans drapeau de présence. La règle « un système du cœur n'a pas de drapeau » était écrite à la main à chaque site : l'assemblage du modèle de pas (`step/template.rs`, les systèmes que chaque monde apporte), et neuf écritures d'essais, dont deux aides nommées `core` (`tests/l3_cases/trial.rs`, que les essais de `tests/` importaient, et celle de `publish/channel_out.rs`), `core_systems` (`step/tests.rs`), `drifting` (`publish/node/tests.rs`) et deux de `family/quota.rs`. Tous prennent `StepSystem::core` ; les deux aides `core` disparaissent | `crates/t3dd_frame/src/step/template.rs` et les sites nommés |
| 2 | **Ce qui change de visible** : rien. **Coût** : aucun ; une fonction `const` qui construit la même valeur | — |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (un constructeur nommé). Recherche sur internet non refaite : rien à y chercher.

**Défauts évités** : D14 ; les autres sans objet.
