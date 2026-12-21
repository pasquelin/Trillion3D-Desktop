# Étude de recherche : l'herbe en temps réel et en cinéma, de la meilleure technique connue au budget par niveau

Date de l'étude : 2026-12-15 (seconde passe le même jour : section 2.20 ; troisième passe, vérification par preuves : partie 04, qui **corrige** certains points des parties 01 à 03). Agent : recherche (DEC-140). Chantier : P6 (terrain et végétation), avec P3 (rendu), P3 (ombres, lumière indirecte), P6 (particules), P10.
Spec couverte : `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/001-etude-reference.md` (flux D, herbe). Design visé : `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md`.
Lues avant : `AGENTS.md`, `.claude/agents/recherche.md`, `docs/regles/02` (D1 à D16), `03`, `05` (C-10, C-11), `10` (tout réglable), `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/003-chantier-terrain-vegetation.md`, la spec ci-dessus, les notes d'un audit d'une démo commerciale d'herbe WebGPU étudiée le 2026-12-15 (son nom et son code n'entrent jamais ici), et la lecture de l'app de référence faite par la session de l'audit (idées et valeurs seulement, aucun code).

Chaque affirmation porte une marque : **source** (page, présentation ou papier nommé, avec sa date, ouvert pendant cette étude), **rapporté** (dit par un résumé secondaire ou par l'audit, source d'origine non rouverte), **inférence** (mon raisonnement pour notre moteur) ou **non vérifié**. Aucun chiffre n'est une mesure de notre moteur : tous les chiffres de budget et de réglage des parties 3 à 5 sont des cibles ou des points de départ à fixer par un banc.

Ce que cette étude ne contient pas, dit d'avance : **aucune source technique primaire n'a été trouvée** pour Red Dead Redemption 2 / GTA V (RAGE), Zelda Tears of the Kingdom, Far Cry (hors terrain), Frostbite, RE Engine et Call of Duty. Pour Ghost of Tsushima, les diapositives n'ont pas pu être lues : le contenu de la conférence vient de résumés et de ré-implémentations publiques (marqué **rapporté**). Aucun chiffre « brins par image, millisecondes, matériel » complet n'est publié par personne (voir la section 2.17) : les cibles « sans perte d'images par seconde » sont donc construites par déduction et à mesurer.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Contenu |
|---|---|
| [01-etat-de-l-art.md](009-etudes-etude-herbe-etat-de-l-art.md) | 1. Décisions et question tranchée ; 2. L'état de l'art, 2.1 à 2.11 (brins sur GPU, placement, tri, dessin, forme, niveaux de détail, brins fins, ombrage, ombres, vent, interaction) |
| [01-etat-de-l-art-suite.md](008-etudes-etude-herbe-etat-de-l-art-suite.md) | 2.12 à 2.19 (anti-crénelage, rayons, lointain, alpha et tuiles, cinéma, chiffres publiés, les dix techniques, l'app de référence) ; 2.20 seconde passe : publications 2023–2026 et vérifications d'Apple et de l'app de référence |
| [02-architecture-budget-profils.md](010-etudes-etude-herbe-architecture-budget-profils.md) | 3. Ce qui fera de nous les meilleurs : architecture et replis par matériel … 4. Budget de frame par niveau … 5. Profils et réglages |
| [03-interface-mesures-plan.md](011-etudes-etude-herbe-interface-mesures-plan.md) | 6. L'interface de l'éditeur … 7. Mesures … 8. Ce que les designs doivent prévoir … 9. Plan … 10. Non vérifié … Sources |
| [04-verification-par-preuves.md](012-etudes-etude-herbe-verification-par-preuves.md) | Troisième passe (2026-12-15) : chaque technique et chaque chiffre relus contre des sources primaires ; verdicts (prouvé, remplacé, non prouvé), corrections, techniques 2024–2026, statut des chiffres de budget, tailles réelles des brins |
| [05-mise-a-jour-du-2026-12-18-terrain.md](017-etudes-etude-terrain-vegetation-mise-a-jour-du-2026-12-18.md) | Mise à jour du 2026-12-18, partie 1/3 : le terrain (maillage, hauteur, couches de matière, lumière, terrain modifiable, splines, très grands mondes) |
| [06-mise-a-jour-du-2026-12-18-vegetation.md](018-etudes-etude-terrain-vegetation-vegetation-2024-2026.md) | Mise à jour du 2026-12-18, partie 2/3 : herbe, arbres, vent, lointain, placement, chiffres publiés, ce qui change depuis le 2026-12-15 |
| [07-mise-a-jour-du-2026-12-18-reponses-brevets.md](019-etudes-etude-terrain-vegetation-questions-brevets-et-non-verifie.md) | Mise à jour du 2026-12-18, partie 3/3 : réponses à Q-1 à Q-15, brevets, bancs, non vérifié, nouvelles questions |
