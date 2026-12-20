# 378 — `commandes-rejeu-date-par-piste`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : Commandes : rejeu daté sur toutes les pistes

## Contenu

`commandes-rejeu-date-par-piste` (inscrit le 2026-12-19, choix du mainteneur) — tenir sur toutes les pistes la promesse de la spec des commandes (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`, vers la ligne 545 : chaque appel rejoué va dans la file datée de sa piste, à son pas) : l'export compte les pas de chaque piste depuis le premier pas de cette piste (`crates/t3dd_command/src/record.rs`, vers la ligne 983) ; le rejeu règle chaque ligne sur les pas de sa propre piste (date, réveil, pauses). `commandes-script-exact-au-pas` ne le tient que pour la piste principale.

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
