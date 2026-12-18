# editeur — amendement 12
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 12 — L1 d'`editeur-reglages.md` juste après le pas 1 : la file accordée (2026-12-11, validé le 2026-12-11 par l'agent qui conduit, DEC-233)

| | |
|---|---|
| **Écrit par** | l'implémenteur de L1 d'`editeur-reglages.md` (branche `lot/editeur-reglages-L1`, partie de `develop` à `f11b11537`), le 2026-12-11, à la demande de la conformité de son amendement 1 (M4) |
| **Nature** | validé par l'agent qui conduit le 2026-12-11 (DEC-233), après la conformité de l'amendement 1 d'`editeur-reglages.md` et sa reprise ; il accorde la file à une décision du mainteneur ; aucune promesse retirée (DEC-264), aucun réglage, aucune commande neufs |
| **Validé par** | — |

**1. D'où vient l'ordre.** Le questionnaire du mainteneur du 2026-12-11, consigné dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`
(l'entrée de DEC-312) : « son lot L1 (l'hôte du moteur dans l'éditeur) part sur la place unique de
l'éditeur dès la fin de `editeur-vitesse` ». L1 passe donc devant le pas 2 et devant le temps 0 du
calibreur, que la file du §14.2 plaçait avant lui.

**2. La file du §14.2, accordée.**

- **Rang 3** : le temps 0 du calibreur attend le pas 2 **et L1**. Il emploie les commandes de l'hôte du
  moteur (`setting.set`, `setting.clear`), et jamais une commande propre à l'éditeur pour un réglage. La
  ligne de la table (« temps 0 : pas 2, `composants-calibreur` ») devient « temps 0 : pas 2, L1,
  `composants-calibreur` ».
- **Rang 5** : l'ordre devient : L1 `reglages-hote`, puis le pas 2, puis le pas 3, et la suite inchangée.
  Dans la table, la ligne de L1 « Part quand : pas 2 ; le temps 0 du calibreur » devient « pas 1 ; les
  lots de `core.md` amendements 63 et 64 (l'hôte qui déclare les modules et qui range ses événements) ».
  La ligne du pas 2 « Part quand : pas 1 » devient « pas 1 ; L1 ».
- **Pas 7 de la table du §14.2**, colonne « Dépend de », temps 0 : ajouter « L1 d'`editeur-reglages.md` ».

**3. Ce que cela change au pas 2.** Les commandes `preview.setting.set` et `preview.setting.clear` sont
retirées par L1, avant le renommage `preview.*` → `editor.*` : le pas 2 ne les renomme pas, il n'y a plus
de commande `editor.setting.*` à écrire (`editeur-reglages.md` §9, demande E, inchangée). Le reste du pas
2 ne bouge pas.

**4. Ce qui ne change pas.** Le contenu, les fichiers et les essais de chaque lot restent ceux de sa table.
Un lot en cours n'est jamais coupé (DEC-266). La règle « le premier prêt dans l'ordre des rangs » tient.

