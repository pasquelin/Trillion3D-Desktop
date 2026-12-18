# frame — amendement 3
Index : [frame.md](001-frame-sommaire-et-validation.md) · [amendements](../../P1/002-core-boucle-de-frame/README.md)

**Amendement 3 (2026-11-20, validé par DEC-233)** : qui écrit l'armement du réveil au repos. Le §14
le met dans frame-L5 (`src/idle/`), l'amendement 1 disait « le lot du conducteur ». C'est frame-L5 :
le conducteur ne s'endort au repos qu'à partir de ce lot, qui décide le sommeil. frame-L5 écrit
l'armement (barrière complète, relecture de `any_ring_pending()`, désarmement s'il reste un
enregistrement), que le conducteur appelle avant de s'endormir, et son test
`idle_wake_sees_write_during_arming` (une écriture faite pendant l'armement réveille toujours).
frame-L2 n'en écrit rien.
- **Chemins d'accès** : chaque partie du design est un module public (`t3dd_frame::clock::SimClock`) ; `lib.rs` appartient à L0, et les lots suivants rendent visibles leurs types dans leur module, sans toucher à `lib.rs`.

