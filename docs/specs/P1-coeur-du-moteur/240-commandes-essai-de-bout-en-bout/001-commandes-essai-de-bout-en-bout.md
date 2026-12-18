# 240 — `commandes-L8`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : bout en bout sur l'exemple ; seconde passe : entiers de 64 bits et untrusted de bout en bo

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `commandes-L8`
- **Contenu** : bout en bout sur l'exemple ; seconde passe : entiers de 64 bits et `untrusted` de bout en bout ; **troisième passe** : `background_job_on_real_band`, le vrai test de la bande de fond, sur la vraie bande ; aucune dépendance nouvelle (il attend déjà `commandes-L1`, et `ordonnanceur-L2` par `commandes-L3`) ; **critère de fin ajouté par `commandes.md` amendement [`081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc`](../007-commandes-et-pilotage/amendements/081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc.md) (2026-12-13)** : l'essai `a_shipped_game_holds_nothing_of_the_federation` (`examples/p1-simulation/tests/shipped_outputs.rs`), la preuve positive sur le programme `t3dd` de `commandes-L6`
- **Fichiers possédés** : `examples/p1-simulation/tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs`, `scripts/commandes-demo.jsonl` (créés vides par `core-L7b`)
- **Dépend de** : `commandes-L1` à `L6` ; `core-L6`, `L7b`, `L8`
- **Critère de fin** : `p1-simulation` piloté par `t3dd`, MCP, UTCP ; rejeu ; `check_presence` ; quatre tests des sorties ; `background_job_on_real_band`
- **Tests et bancs portés** : ces fichiers

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
