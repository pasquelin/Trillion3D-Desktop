# 261 — `metal-pont-opacite`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 2
- **Lot** : `metal-pont-opacite` (neuf, 2026-12-01 : `gpu.md` amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](../010-carte-graphique/amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 210, validée par le mainteneur, DEC-280 ; `LayerDesc::opaque` : une couche d'affichage qui peut être non opaque, pour une fenêtre flottante au fond transparent ; court, avant `metal-L1`, comme `metal-pont-empreinte`)
- **Chantier** : P2
- **Ce qu'il attend** : `metal-pont-L1`, `metal-pont-empreinte` fusionnés (la ligne 210 : « dépend de : rien d'ouvert ») ; `metal-pont-boutons`, lancé avant lui, tient d'autres lignes de `crates/t3dd_metal_bridge/src/surface.rs` (`view_of`) : le second des deux à être fusionné reprend `develop`
- **État** : **lancé le 2026-12-01 à 10 h 28, de `develop` (`83a38897`)** (arbre `.claude/worktrees/lot-metal-pont-opacite`, branche `lot/P2-metal-pont-opacite`), après l'essai en fenêtre du mainteneur : sans la couche non opaque, la fenêtre transparente d'une bulle sort noire ; fichiers : `crates/t3dd_metal_bridge/src/surface.rs` (le champ, sa documentation, la ligne d'`apply_desc`), `tests/surface.rs` ; l'aperçu de l'éditeur prend le champ dès qu'il est écrit ; **2026-12-01, 10 h 32 : écrit** (tête `65eded62`, 1 commit ; essai `a_layer_says_the_opacity_it_was_given` vu rouge d'après l'auteur ; aucun `unsafe` neuf ; `.claude/worktrees/comptes-rendus/metal-pont-opacite-auteur-compte-rendu-2026-12-01.md`) ; l'aperçu de l'éditeur en prend le commit sur sa branche ; **2026-12-01, 11 h 15 : relecture complète faite, un tour propre** (rien à changer ; un cas sans chemin réel aujourd'hui noté, écart suivi dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` jusqu'à `metal-L1`) ; reprise de `develop` (`ea23c4ed`), conformité finale conforme, contrôle complet passé ; **fusionné dans `develop` le 2026-12-01 à 11 h 31 (`62edb14b`)** ; l'écart suivi (la transaction de Core Animation de `configure`) est tranché par `gpu.md` amendement [`010-les-quatre-arrets-de-l-auteur-de-gpu-l1`](../010-carte-graphique/amendements/010-les-quatre-arrets-de-l-auteur-de-gpu-l1.md) ligne 213 (validée par DEC-233 le 2026-12-02) et codé par le lot court neuf `metal-pont-transaction`

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
