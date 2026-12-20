# 263 — `metal-pont-transaction`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 2
- **Lot** : `metal-pont-transaction` (neuf, 2026-12-02 : `gpu.md` amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](../010-carte-graphique/amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 213, validée par DEC-233 ; `configure` et `set_hdr_metadata` dans une transaction explicite de Core Animation, fermée par une garde, la même fonction que `Host::fit` ; court, avant `metal-L1`)
- **Chantier** : P2
- **Ce qu'il attend** : `metal-pont-boutons` fusionné (`metal-pont-opacite` l'est)
- **État** : **fusionné le 2026-12-04 (`8d0914d97`), poussé** : relecture complète propre (l'essai dit ce qu'il ne voit pas : la couche affichée ne se lit que par un appel non sûr ; le regard à la main reste à `presentation-L1`), conformité finale conforme (`metal-pont-transaction-code-conformite-2026-12-04.md`), contrôle complet passé sur `6eae8ca50` ; pas lancé ; fichiers : `crates/t3dd_metal_bridge/src/surface.rs` (la fonction de transaction, `Host::fit`, `configure`, `set_hdr_metadata`), `tests/surface.rs` (essai `layer_settings_off_the_main_thread_close_their_transaction` : espace PQ, HDR10 juste, HDR10 refusé, espace HLG) ; aucun `unsafe` neuf, aucune option neuve

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
