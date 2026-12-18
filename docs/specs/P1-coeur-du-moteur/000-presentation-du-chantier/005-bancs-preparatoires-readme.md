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
| `core.md` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `bench/prep-maths/` (et son complément B5), `bench/prep-memoire/` (et ses compléments 1, 2, B1, B3), `bench/prep-temps-rationnel/` (seconde passe) |
| `commandes.md` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `bench/prep-commandes-reveil/`, `bench/prep-commandes-socket/`, `bench/prep-commandes-mcp-liste/`, `bench/prep-commandes-compilation/`, `bench/prep-commandes-recherche/` (seconde passe) |
| `ecs.md` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | `bench/prep-ecs/` (et son second tour) ; seconde passe : `bench/prep-ecs-contention/`, `prep-ecs-masse/`, `prep-ecs-photo-grain/`, `prep-ecs-groupes/`, `prep-ecs-xarch/` (test de CI), `prep-ecs-simd/` (constat du code machine), `prep-ecs-relations/`, `prep-ecs-positions/`, `prep-ecs-classique/`, `prep-grande-maquette/` (partagé avec `scene.md`) ; troisième passe : `prep-monde-cle/` |
| `frame.md` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | `bench/prep-frame-attente/` (et sa partie « Windows et Linux », conçue, non mesurée), `bench/prep-image-par-image/` (seconde passe) ; lit `prep-temps-rationnel` (fiche dans `core.md`) |
| `ordonnanceur.md` | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | `bench/prep-ordonnanceur/` (parties A à F ; seconde passe : C4, C5 et deux candidates de plus en D) ; troisième passe : `bench/prep-panne-systeme/` |
| `reglages.md` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | `bench/prep-reglages-formats/`, `bench/prep-reglages-lecture/` (seconde passe) ; `prep-durable-plateforme` : fiche dans `scene.md` |
| `scene.md` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `bench/prep-scene-formats/` ; seconde passe : `bench/prep-scene-fusion/`, `bench/prep-pistes/`, `bench/prep-durable-plateforme/` (conçu, non mesuré) ; lit `prep-grande-maquette` (fiche dans `ecs.md`) |

Les contraintes communes de la seconde passe (2026-11-18) sont écrites une fois, dans `core.md`
(« Contraintes communes de la seconde passe ») ; les autres fiches y renvoient. Un banc qui ne se
mesure que sur une machine absente (Windows, Linux, x86-64, téléphone, beaucoup de cœurs) s'écrit
maintenant et se marque « conçu, non mesuré » (DEC-142, DEC-148).

Une demande n'est pas un résultat : aucun chiffre n'y est mesuré. Quand un banc est écrit, sa
fiche (`bench/<banc>/README.md`) fait foi pour ce qu'il mesure vraiment, et ses résultats
vivent dans `bench/resultats/`. Chaque banc passe la relecture complète et la conformité avant
sa mesure réelle, seul sur la machine.
