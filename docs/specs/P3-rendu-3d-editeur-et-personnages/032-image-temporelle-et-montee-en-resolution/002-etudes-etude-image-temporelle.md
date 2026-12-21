# Étude de l'image temporelle : anti-crénelage, agrandissement, génération d'images, effets de fin d'image (état de l'art au 18 novembre 2026)

| | |
|---|---|
| **Sujet** | tout ce qui se calcule sur plusieurs images ou en fin d'image : anti-crénelage temporel, agrandissement (upscaling) à nous et des fabricants, génération d'images, débruitage temporel, flou de mouvement, profondeur de champ, bloom, exposition automatique, tonalité et étalonnage, grain et effets de lentille |
| **Specs couvertes** | `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/001-etude-reference.md` ; ce qui touche à la fin d'image dans `renderer-shading-et-eclairage.md` |
| **Chantiers** | P3 (design `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`) et P3 (design `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`) |
| **Étude écrite par** | agent de recherche (DEC-140, DEC-150, vague 2) |
| **Statut** | brouillon pour les architectes et pour le mainteneur ; ni design, ni spec, ni code |
| **Mise à jour** | 2026-12-18 : partie 4 ajoutée ; corrections sur place marquées « Corrigé le 2026-12-18 » |

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-comment-lire-ce-document.md](003-etudes-etude-image-temporelle-comment-lire-ce-document.md) | 156 | Comment lire ce document … 3.5 Ce que cela change |
| [02-4-l-etat-de-l-art-technique-par-tech.md](004-etudes-etude-image-temporelle-l-etat-de-l-art-technique-par-tech.md) | 427 | 4. L'état de l'art, technique par technique … 7. Ce que nos documents prévoient, l'écart, la recommandation |
| [03-8-les-dix-recommandations.md](005-etudes-etude-image-temporelle-les-dix-recommandations.md) | 200 | 8. Les dix recommandations … 13. Sources |
| [04-mise-a-jour-du-2026-12-18.md](006-etudes-etude-image-temporelle-mise-a-jour-du-2026-12-18.md) | environ 260 | Mise à jour du 2026-12-18 : PSSR 2 lu, KPN (Sony, Arm), « Frozen History », DLSS 5, brevets ajoutés (Arm, Meta, Intel, Sony), licences lues, techniques contre Unreal, bancs B13 à B18, questions Q8 à Q12, sources S48 à S69 |
