# P1 — demandes de bancs préparatoires

Un design qui choisit par la mesure ne fait écrire aucun code du moteur avant sa validation
(`docs/regles/03-techniques-de-pointe.md`, « Mesurer avant la porte »). Quand la mesure ne
porte que sur des bibliothèques tierces ou des appels de la plateforme, l'architecte demande
un **banc préparatoire** : un agent de mesures l'écrit dans `bench/`, hors du workspace.

Ce dossier garde ces demandes, une par design de P1. Chacune dit ce qui est comparé, sur
quelles charges, et **la règle qui décidera** de chaque choix marqué `[à mesurer]` dans le
design : c'est elle que le mainteneur lit pour savoir ce que la mesure tranchera.

| Fichier | Design | Bancs demandés |
|---------|--------|----------------|
| `commandes.md` | `docs/design/commandes.md` | `bench/prep-commandes-reveil/`, `bench/prep-commandes-socket/`, `bench/prep-commandes-mcp-liste/`, `bench/prep-commandes-compilation/` |
| `ecs.md` | `docs/design/ecs.md` | `bench/prep-ecs/` |
| `frame.md` | `docs/design/frame.md` | `bench/prep-frame-attente/` |
| `ordonnanceur.md` | `docs/design/ordonnanceur.md` | `bench/prep-ordonnanceur/` (parties A à F) |
| `reglages.md` | `docs/design/reglages.md` | `bench/prep-reglages-formats/` |
| `scene.md` | `docs/design/scene.md` | `bench/prep-scene-formats/` |

La demande du dernier design (`core.md`) y entre quand il a passé sa relecture de conformité.

Une demande n'est pas un résultat : aucun chiffre n'y est mesuré. Quand un banc est écrit, sa
fiche (`bench/<banc>/README.md`) fait foi pour ce qu'il mesure vraiment, et ses résultats
vivent dans `bench/resultats/`. Chaque banc passe la relecture complète et la conformité avant
sa mesure réelle, seul sur la machine.
