# core — amendement 41
Index : [core.md](001-core-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 41 (2026-12-07 ; écrit par l'agent qui conduit, d'après la conformité de `lot/P1-audit-commandes-suite`, M1 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07 ; retrait décidé par le mainteneur, DEC-264)** : **`t3dd_collections::draw_system_bits` est retirée.** L'amendement 36 point 1 (b) la listait parmi les fonctions du module `entropy` (`pub fn draw_system_bits() -> Result<u64, NoEntropy>`) et ses essais (f) la nommaient ; le mainteneur l'a retirée au questionnaire du 2026-12-07 (« La retirer (Recommandé) ») : aucun appelant, aucun lot qui l'emploie. Le point 1 (b) se lit sans elle, et ses essais (f) sans les deux assertions qui la nommaient ; le code l'a retirée dans `lot/P1-audit-commandes-suite` (`commandes.md` amendement 52 ligne 7). Rien d'autre ne change.

