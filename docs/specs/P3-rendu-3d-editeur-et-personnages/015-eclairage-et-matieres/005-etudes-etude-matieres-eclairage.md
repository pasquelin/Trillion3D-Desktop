# Étude des matières difficiles, de la scène de rendu et de l'éclairage direct (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 2). Elle sert d'entrée aux specs
`renderer-scene-et-culling.md` et `renderer-shading-et-eclairage.md` et aux chantiers P3 (designs
`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`) et P3 (`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`). Elle ne refait
ni la lumière indirecte, ni la géométrie, ni le ciel (`etude-rendu.md`), ni les brevets
(`docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`) : elle les lit.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-comment-lire-ce-document.md](006-etudes-etude-matieres-eclairage-comment-lire-ce-document.md) | 52 | Comment lire ce document … 1. Ce que le mainteneur a décidé, et la question que l'étude tranche |
| [02-2-l-etat-de-l-art-technique-par-tech.md](007-etudes-etude-matieres-eclairage-l-etat-de-l-art-technique-par-tech.md) | 582 | 2. L'état de l'art, technique par technique … 3.4 À la mode, mais pas pour nous |
| [03-4-ce-que-les-designs-doivent-prevoir.md](008-etudes-etude-matieres-eclairage-ce-que-les-designs-doivent-prevoir.md) | 166 | 4. Ce que les designs doivent prévoir, et où le reste se range … 10. Ce qui n'est pas vérifié |
| [04-mise-a-jour-du-2026-12-18.md](013-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18.md) | 156 | Mise à jour du 18 décembre 2026 : ce qui a changé et corrections ; éclairage direct sans réservoirs ; image différée (commandes de pixels, classes de tuiles) ; décalcomanies |
| [05-mise-a-jour-du-2026-12-18-suite.md](014-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18-suite.md) | 217 | Mise à jour (suite) : lumières à surface, matière, matériel, mémoire des textures, code ouvert, sept techniques qui battent Unreal, bancs, non vérifié, sources, questions |
