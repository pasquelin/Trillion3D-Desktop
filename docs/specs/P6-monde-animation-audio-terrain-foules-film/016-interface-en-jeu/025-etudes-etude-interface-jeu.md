# Étude R&D — L'interface d'un jeu et de l'éditeur : architecture, texte, dessin, accessibilité

| | |
|---|---|
| **Sujet** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/024-etude-reference.md` ; toute l'interface d'un jeu et de l'éditeur |
| **Chantiers** | P1 (réserves), P2 (entrées, HDR), P3 (passe d'interface), P3b (socle), P4 (polices, textes), P6b (lots de jeu), P8, P8b |
| **Décision d'origine** | DEC-150 (tour de recherche, vague 3) |
| **Date** | 2026-11-18 |
| **Statut** | écrite, à relire ; aucune recommandation n'est encore dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` |

**Marques.** Chaque affirmation porte [source] (page nommée, avec sa date quand on la
connaît), [inférence] (mon raisonnement pour notre moteur) ou [non vérifié] (résumé, page
inaccessible, mémoire). Aucun chiffre ne vient d'une mesure de notre moteur.

**Méthode.** Une cinquantaine de recherches web (la limite de l'outil), puis la lecture
directe de pages (blog de Linebender, dépôts d'AccessKit, de Parley, de Masonry, de Clay,
registre des crates : versions, dates et licences du 2026-11-18, dépendances directes
comprises). Les chiffres cités sont ceux des projets, sur leur matériel, pas les nôtres.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](026-etudes-etude-interface-jeu-ce-que-le-mainteneur-a-decide-et-l.md) | 524 | 1. Ce que le mainteneur a décidé, et la question … 2.12 Coût mesuré, rien recalculé, pilotage et multijoueur |
| [02-3-ce-qui-fera-de-nous-les-meilleurs.md](027-etudes-etude-interface-jeu-ce-qui-fera-de-nous-les-meilleurs.md) | 217 | 3. Ce qui fera de nous les meilleurs … Sources principales (consultées le 2026-11-18) |
