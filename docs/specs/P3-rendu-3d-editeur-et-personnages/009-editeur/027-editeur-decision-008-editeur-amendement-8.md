# editeur — amendement 8
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 8 — la toile lue par pixels, et le compte des pixels d'une couleur dans les essais, écrits une fois (2026-12-07)

Écrit par la session de la chasse aux doublons, branche `lot/doublons-3`, tour 4 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé ; le numéro 7 est pris par `lot/E2-image-lente`. Amendement de précision : il écrit une fois ce que plusieurs endroits écrivaient chacun ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`.

- `Canvas::pixels(&self) -> &[Pixel]`, publique : les pixels de la toile, rangée par rangée ; la lecture qu'écrivaient à la main `Glyph::picture` (`widgets/marks.rs`), les essais du texte, de la fonte et de la vue de l'éditeur (`bytes()` coupé en morceaux de quatre). Rien ne change de son coût : la même tranche, sans copie.
- `widgets::test_kit::count_of(canvas, color)`, dans les aides d'essai de l'amendement 3 : le nombre des pixels d'une couleur ; écrit une fois au lieu de `lit` (essais de `font.rs`) et de `count` (essais de `space.rs` de l'éditeur).
- Le court texte sur la pile des composants (`widgets::Small`, `SMALL_BYTES` octets) devient un alias du texte sur la pile du socle (`t3dd_base::StackText<SMALL_BYTES>`, `core.md` amendement 39 point 6), qui garde le début qui tient, coupé entre deux caractères ; `t3dd_controls` gagne donc `t3dd_base` parmi ses dépendances publiques (`public-deps` de son `Cargo.toml`), puisque le type paraît dans son API. Rien d'autre ne change : la même place sur la pile, le même texte coupé.

