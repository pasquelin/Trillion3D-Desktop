# Étude — le socle et la mémoire (P1) : l'état de l'art de novembre 2026

Étude de recherche et développement (DEC-140). Elle ne contient ni design, ni spec, ni code.
Date de rédaction : 2026-11-18. Sujet : `docs/specs/P1/001-core/spec-technique/core.md` (allocateur global, arènes,
pools, conteneurs, handles, identifiants, temps, erreurs, journal, profilage, maths, façade) et
`docs/specs/P1/008-modules-et-build/spec-technique/workspace.md` (temps de build). Les lots visés sont ceux de `core-*` dans
`docs/specs/P1/000-chantier/P1-lots.md`.

**Comment lire les marques.** Chaque affirmation porte une marque : **source** (une page ou une
publication nommée, avec son lien), **inférence** (mon raisonnement pour notre moteur),
**non vérifié** (lu dans un résumé, une page secondaire, ou de mémoire). Les chiffres sont
toujours donnés avec leur matériel quand la source le dit ; **aucun chiffre de cette étude n'est
une mesure de notre moteur**. Quand je reprends un chiffre du design (`prep-memoire`,
`prep-maths`), je le dis : c'est une mesure faite par le chantier sur la machine de référence,
pas une mesure de cette étude.

**Mots simples.** Un *allocateur* est le programme qui distribue la mémoire quand le code en
demande. Une *arène* est un grand bloc dont on distribue des morceaux en avançant un curseur, et
qu'on vide d'un coup. Un *pool* est une réserve d'objets de même taille, réutilisables. Un
*handle générationnel* est un petit numéro qui désigne un objet et qui devient invalide quand
l'objet est détruit, même si la place est reprise par un autre. Une *grande page* est un
morceau de mémoire que le processeur gère d'un seul coup (2 Mio au lieu de 4 ou 16 Kio), ce qui
évite qu'il se perde dans ses tables de correspondance. *NUMA* : une machine dont la mémoire est
répartie en plusieurs « nœuds » ; un cœur accède vite à la mémoire de son nœud et lentement à
celle des autres. *SIMD* : une instruction qui traite plusieurs nombres à la fois.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-les-dix-recommandations-en-une-ligne.md](etude-p1-socle-memoire/01-les-dix-recommandations-en-une-ligne.md) | 494 | Les dix recommandations, en une ligne chacune … 3. Ce qui fera de nous les meilleurs : la combinaison, et les paris |
| [02-4-ce-que-les-designs-doivent-prevoir.md](etude-p1-socle-memoire/02-4-ce-que-les-designs-doivent-prevoir.md) | 275 | 4. Ce que les designs doivent prévoir dès maintenant, lot par lot … 8. Questions pour le mainteneur |
