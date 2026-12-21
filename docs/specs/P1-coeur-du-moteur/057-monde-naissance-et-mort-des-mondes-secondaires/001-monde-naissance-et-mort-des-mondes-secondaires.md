# 057 — `mondes-naissances`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : un monde non principal naît et meurt par la façade : aujourd'hui aucun chemin du moteur ne

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `mondes-naissances` (créé par le conducteur le 2026-12-10, relecture de `mondes-graphe-de-pas` ; `004-monde-entites-et-composants` 57.1, `core.md` amendement [`052-un-seul-circuit-de-recette-de-compilation-d-installation`](../001-socle-du-moteur-et-reglages/amendements/052-un-seul-circuit-de-recette-de-compilation-d-installation.md))
- **Contenu** : **un monde non principal naît et meurt par la façade** : aujourd'hui aucun chemin du moteur ne fait naître de monde autre que le principal (la façade ne remplit aucune naissance, `scene.open {into: new_track}` n'existe pas) ; la façade fait naître le monde d'une piste, appelle `hold_world_graph` (et `holds_world_graph`), et `release_world_graph` à la fin de la piste ; amendements à son départ
- **Fichiers possédés** : à fixer à son départ (`crates/t3dd_engine/src/run/**`, `crates/t3dd_module/src/host/**`, ses essais)
- **Dépend de** : `mondes-graphe-de-pas` fusionné
- **Critère de fin** : ses tests ; `tools/check.sh`
- **Tests et bancs portés** : **FUSIONNÉ le 2026-12-11** (`de05340e0`) : la façade fait naître le monde d'une piste et le lâche à sa fin ; la table d'une piste a une génération, un travail la prend de qui l'a lancé, une piste fermée répond sa file (`command.unavailable`) ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` 59, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` 46, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` 72 validés (DEC-233) ; sept tours de la relecture complète, conformité, contrôle complet ; reste à mesurer le coût de `deposit` (aucun banc ne le couvre)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
