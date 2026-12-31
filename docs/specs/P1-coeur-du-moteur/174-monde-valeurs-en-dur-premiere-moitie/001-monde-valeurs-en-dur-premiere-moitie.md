# 174 — `levee-ecs-a`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : t3dd_ecs, pendant ecs-L6a : la déclaration EcsSettings (ce qu'EcsRules tient, 51 refus) ; 

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `levee-ecs-a`
- **Contenu** : `t3dd_ecs`, pendant `ecs-L6a` : la déclaration `EcsSettings` (ce qu'`EcsRules` tient, 51 refus) ; `EcsRules::from_settings`, `RulesApplied` ; le lecteur de `warn_tail_fraction` dans l'archétype ; 6 réglages neufs ; `bounded` retiré ; les constantes `Fixed` de ces fichiers (`004-monde-entites-et-composants` 25.1). Il crée le module `src/settings/` et y crée vides les fichiers d'`ecs-L7` et d'`ecs-L8`. Taille estimée : 700 lignes. Aucun nombre en dur ; `dev.hardcoded.check` sur ses fichiers avant de rendre la main ; **`004-monde-entites-et-composants` 25.20, 25.22 et 25.23** : `from_settings` prend les valeurs résolues, `ecs.log.retained_ticks` en forme facultative, `with_rules(facts)` gardé pour un monde sans registre, les bornes du plancher et du plafond du journal, la profondeur des références au plus 32
- **Fichiers possédés** : pendant `ecs-L6a` : `src/registry/rules.rs`, `archetype.rs`, `src/entity/**` sauf `world.rs`, `src/storage/**` sauf `mod.rs` et `column.rs`, `src/change/marks.rs`, `src/deferred/**` sauf `lanes.rs`, `plan.rs` et `writer.rs`, `src/resource/settings.rs`, `src/fingerprint/**`, `src/identity/**` sauf `mod.rs`, `src/settings/**` (repris d'`ecs-L8`) ; **exceptions** (`004-monde-entites-et-composants` 25.29) : `src/entity/world.rs` (le seul appel du parcours des références et le texte de l'avertissement « cache inconnu »), `tests/l3_world/gate.rs` (le contrôle des deux constantes retirées, les quatre noms de plus qu'il surveille et son commentaire, point 30 (c))
- **Dépend de** : reprise de `core-LT5` ; aucun fichier commun avec `ecs-L6a` ni `ecs-L6b` ; **fusionné avant le départ d'`ecs-L6c`**
- **Critère de fin** : idem
- **Tests et bancs portés** : tests de la crate

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
