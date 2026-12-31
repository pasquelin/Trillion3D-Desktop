# 195 — `outils-dependances-publiques`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : le contrôle des dépendances publiques dans les deux sens (public-dep-undeclared, public-de

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `outils-dependances-publiques`
- **Contenu** : le contrôle des dépendances publiques dans les deux sens (`public-dep-undeclared`, `public-dep-unused`), les listes corrigées
- **Fichiers possédés** : `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`031-liaison-dynamique-en-developpement-et-ecarts-du-build`](../008-modules-et-compilation/amendements/031-liaison-dynamique-en-developpement-et-ecarts-du-build.md) point 7 (`xtask/src/crate_graph/modules.rs`, `public_api.rs` neuf, les lignes `public-deps` trouvées fausses)
- **Dépend de** : un seul lot d'outillage à la fois ; une ligne `public-deps` tenue par un lot ouvert attend sa fusion
- **Critère de fin** : `tools/check.sh` sur tout le workspace
- **Tests et bancs portés** : le texte `031-liaison-dynamique-en-developpement-et-ecarts-du-build.md` point 7

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
