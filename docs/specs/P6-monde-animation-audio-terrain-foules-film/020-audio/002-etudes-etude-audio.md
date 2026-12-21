# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3)

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche (DEC-140) |
| **Specs couvertes** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/001-etude-reference.md` ; liens avec `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` (ouïe) et `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` (code temporel, cinéma) |
| **Chantiers** | P1 (fil temps réel, horloge), P4, P5, P6 (principal), P6, P6, P8, P8, P9, P9, P9 |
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
| [03-2-15-le-son-pour-le-cinema-p6e-et-la.md](005-etudes-etude-audio-le-son-pour-le-cinema-p6e-et-la.md) | 20 | 2.15 Le son pour le cinéma (P6) et la production |
| [04-3-ce-qui-fera-de-nous-les-meilleurs.md](006-etudes-etude-audio-ce-qui-fera-de-nous-les-meilleurs.md) | 157 | 3. Ce qui fera de nous les meilleurs … 10. Ce qui n'est pas vérifié |
| [05-mise-a-jour-2026-12-18-propagation.md](007-etudes-etude-audio-mise-a-jour-2026-12-18-propagation-reverberation-brevets.md) | 193 | Mise à jour du 2026-12-18 (DEC-313, DEC-323, DEC-332) : 11. Cadre … 14. Brevets, revendication 1 lue (propagation, réverbération) |
| [06-mise-a-jour-2026-12-18-voix-spatial.md](008-etudes-etude-audio-mise-a-jour-2026-12-18-voix-spatial-signal-codecs-plateformes.md) | 226 | 16. Voix … 23. Crates et licences (voix, spatial et HRTF, rééchantillonnage et Doppler, limiteur et sonie, codecs, plateformes, export) |
| [07-mise-a-jour-2026-12-18-synthese.md](009-etudes-etude-audio-mise-a-jour-2026-12-18-synthese-bancs-questions.md) | 98 | 24. Techniques qui battent Unreal … 28. Ce que les designs doivent prévoir en plus (bancs B-AUD-17 à 21, non vérifié, questions) |

**Mise à jour du 2026-12-18.** Les parties 05 à 07 complètent les parties 01 à 04 sans rien retirer. Les bancs B-AUD-13 à 16 sont en partie 05, B-AUD-17 à 21 en partie 07. Les numéros de section 11 à 28 prolongent ceux de 1 à 10.
