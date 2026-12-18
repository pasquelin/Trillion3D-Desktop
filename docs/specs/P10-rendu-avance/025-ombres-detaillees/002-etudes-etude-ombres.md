# Étude de recherche : les ombres, de la carte virtuelle au rayon

Date de l'étude : 2026-11-18. Agent : recherche (DEC-140, vague 2 de DEC-150).
Spec couverte : `docs/specs/P10-rendu-avance/025-ombres-detaillees/001-etude-reference.md`. Chantiers : P3, P3c, P10.
Lues avant : `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md` (§2.1.14, nuages, brouillard),
`docs/specs/P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`, les briefs P3, P3c et P10, et la fiche
`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md` (notions du moteur web).

Chaque affirmation porte une marque : **source** (page, présentation ou papier nommé),
**inférence** (mon raisonnement pour notre moteur) ou **non vérifié** (résumé, mémoire ou
page inaccessible). Aucun chiffre n'est une mesure de notre moteur. Les chiffres de
Trillion3D (le moteur web du mainteneur) sont donnés comme tels : ce sont des notions, pas
des plafonds, et ce moteur tient ses cartes virtuelles de l'app de référence (DEC-071, DEC-060).

Un mot d'avance sur ce que cette étude ne contient pas : **aucun coût en millisecondes
publié pour les cartes d'ombre virtuelles elles-mêmes n'a été trouvé** (voir la
section 2.1). Ce n'est pas un oubli : la documentation de l'app de référence n'en donne pas, et le blog
qui en parlerait m'a refusé l'accès. C'est donc un banc à écrire.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](003-etudes-etude-ombres-ce-que-le-mainteneur-a-decide-et-l.md) | 555 | 1. Ce que le mainteneur a décidé, et la question tranchée … 5. Ce que les designs doivent prévoir dès maintenant |
| [02-7-bancs-de-preparation-proposes.md](004-etudes-etude-ombres-bancs-de-preparation-proposes.md) | 158 | 7. Bancs de préparation proposés … Sources |
