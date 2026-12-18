# frame — amendement 50
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 50, « Le nom du module `frame` et celui de la cadence d'une piste, écrits une fois »** — **Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en trois tours, conformité ; à confirmer par le mainteneur à son retour.** (2026-12-13 ; écrit par l'implémenteur de `lot/doublons-34-petits-livres`, partie de `develop` à `5ebe5d84a` (arbre à jour de `f1f431f85`), pour la chasse aux doublons (recompte du 2026-12-13, sujets 3, 12 et 16) ; numéro vérifié libre le 2026-12-13 sur `develop`, sur toutes les branches locales et dans tous les arbres de travail ; aucune promesse retirée (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucune commande neuve, aucun `unsafe`, aucune dépendance neuve ; aucune valeur ne change). Le statut et le bloc « Validation » ne changent pas.

1. **`t3dd_frame::step::FRAME_MODULE`** (`ModuleName("frame")`), interne jusque-là, devient public : la façade le prend au lieu de sa propre constante (`crates/t3dd_engine/src/settings/mod.rs`).
2. **`t3dd_frame::settings::SIM_RATE_SETTING`** (neuf, `"frame.sim.rate_hz"`) : le nom du réglage que lisent les règles de réglages d'autres modules ; la façade (`engine/settings/foundation.rs`) et la couche GPU (`gpu/settings/tape.rs`) le prennent au lieu de leurs deux `RATE_SETTING`.
3. **`COPY_SATURATION_FACT`** (promis au §4 et à l'amendement 21, point 47 (f)) reste public, à la même valeur : il vaut désormais `t3dd_settings::fact_names::MEMORY_COPY_SATURATION_THREADS`, le nom que déclarent les faits, et non plus une copie du texte. Le nom du fait `cpu.levels` que lit la règle de `frame.publish.threads` vient aussi de `fact_names`.
4. **Coût** : aucun.
5. **État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs.


