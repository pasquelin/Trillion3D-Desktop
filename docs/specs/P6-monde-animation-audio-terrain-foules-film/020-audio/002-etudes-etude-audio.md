# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3)

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche (DEC-140) |
| **Specs couvertes** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/001-etude-reference.md` ; liens avec `etude-pnj-navigation.md` (ouïe) et `etude-usages-hors-jeu.md` (code temporel, cinéma) |
| **Chantiers** | P1 (fil temps réel, horloge), P4, P5, P6b (principal), P6d, P6e, P8, P8b, P9, P9b, P9c |
| **Statut** | proposition ; rien ici n'est une décision |

**Comment lire les marques.** Chaque affirmation porte une marque : « source » (page ou publication
nommée, avec sa date de lecture), « inférence » (mon raisonnement pour notre moteur) ou « non vérifié »
(résumé, page inaccessible, mémoire). Aucun chiffre ne vient de notre moteur : tous viennent de sources
publiées, avec leur matériel quand il est connu. Les recherches web ont été faites le 2026-11-18 ; elles
ne portent que sur des sujets techniques.

**Note sur les accès.** Documentation Wwise (403), licences FMOD (page vide) et page d'Apple sur les groupes de travail audio (vide) : inaccessibles, donc « non vérifié » partout où
elles interviennent. J'ai lu à la place les API de GitHub et de crates.io, la documentation de Microsoft, Google, PipeWire, du W3C et de Valve, et des articles (DAFx, arXiv).

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](003-etudes-etude-audio-ce-que-le-mainteneur-a-decide-et-l.md) | 31 | 1. Ce que le mainteneur a décidé, et la question |
| [02-2-etat-de-l-art-technique-par-techni.md](004-etudes-etude-audio-etat-de-l-art-technique-par-techni.md) | 393 | 2. État de l'art, technique par technique … 2.14 Le son en multijoueur (DEC-136) |
| [03-2-15-le-son-pour-le-cinema-p6e-et-la.md](005-etudes-etude-audio-le-son-pour-le-cinema-p6e-et-la.md) | 20 | 2.15 Le son pour le cinéma (P6e) et la production |
| [04-3-ce-qui-fera-de-nous-les-meilleurs.md](006-etudes-etude-audio-ce-qui-fera-de-nous-les-meilleurs.md) | 157 | 3. Ce qui fera de nous les meilleurs … 10. Ce qui n'est pas vérifié |
