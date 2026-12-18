# Étude de recherche : les arbres et les buissons en temps réel et en cinéma, de la meilleure technique connue au budget par niveau

Date de l'étude : 2026-12-15. Agent : recherche (DEC-140, DEC-313). Chantier : P6 (terrain et végétation), avec P3 (rendu), P3 (ombres, lumière indirecte), P3 (éditeur), P6, P6, P10.
Spec couverte : `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/001-etude-reference.md` (flux E, feuillage ; TVG-F4, TVG-F5, TVG-F6, TVG-F8) — brouillon, non modifiée ; les ajouts proposés sont dans la section 10 de la partie 3. Design visé : `vegetation.md`. Étude sœur : `etude-herbe.md` (vent du monde, graine par hachage, tri GPU, profils, régulateur, plafond : repris et dits en 3.0 de la partie 2).
Lues avant : `AGENTS.md`, `.claude/agents/recherche.md`, `docs/regles/03-techniques-de-pointe/00-sommaire.md`, l'étude de l'herbe, la spec en brouillon, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md`, et les notes de la session web sur les arbres (2026-12-15).

Chaque affirmation porte une marque : **source** (page, présentation ou papier nommé, avec sa date, ouvert pendant cette étude), **rapporté** (résumé secondaire ou notes de la session web, source d'origine non rouverte), **inférence** (mon raisonnement pour notre moteur) ou **non vérifié** (équivaut à `[à vérifier]`). Aucun chiffre n'est une mesure de notre moteur : les chiffres de budget et de réglage des parties 2 à 3 sont des cibles ou des points de départ à fixer par un banc.

Ce que cette étude ne contient pas, dit d'avance (état après la **vérification par preuves du fichier 04**, 2026-12-15) : **aucune source technique primaire** pour RAGE (GTA, Red Dead), Frostbite (végétation), Snowdrop, Red Engine et CryEngine récent ; pour Anvil seul un exposé de 2015 qui ne traite pas d'arbres ; **aucun vent d'arbre de Pixar** (Disney : oui) ; aucun chiffre « arbres dessinés par image, ms, matériel » sur un monde ouvert (le plus proche : HPG 2025, 1 200 arbres, lu en entier) ; **les buissons n'ont aucune table de dimensions sous licence libre**. Les tailles d'arbres viennent maintenant d'un inventaire national et de Tallo (CC BY 4.0). Les noms de démonstrations commerciales ne sont pas écrits dans le texte (seuls des liens de sources peuvent les contenir ; deux liens de presse qui en portaient un ont été retirés).

---

## Parties du document

| Partie | Contenu |
|---|---|
| [01-etat-de-l-art.md](003-etudes-etude-arbres-etat-de-l-art.md) | 1. Décisions et question … 2. L'état de l'art (2.1 à 2.17) : géométrie ou cartes, assemblages, lointain, niveaux de détail, vent, lumière, ombres, génération, interaction, saisons, rayons, chiffres, **taille réaliste (2.15)**, les dix techniques |
| [02-architecture-budget-profils.md](004-etudes-etude-arbres-architecture-budget-profils.md) | 3. Architecture (3.0 partagé avec l'herbe, étages, représentations R0 à R4, replis, **3.6 taille réelle et variation**) … 4. Budget … 5. Profils et réglages |
| [03-interface-mesures-plan.md](005-etudes-etude-arbres-interface-mesures-plan.md) | 6. Interface … 7. Mesures et bancs … 8. Designs … 9. Plan … **10. Proposition pour la spec** … 11. Non vérifié … Sources |
| [04-verification-par-preuves.md](006-etudes-etude-arbres-verification-par-preuves.md) | **12. Méthode et verdicts, 13. Les 19 techniques une par une, 14. Les chiffres (HPG 2025 lu en entier, matériel Apple, rayons, budget : mesure ou cible), 15. Tailles réelles (Tallo, inventaire) et buissons, 16. Propositions de changement, 17. Non prouvé, 18. Sources**. **Fait foi en cas de désaccord avec les parties 1 à 3.** |
| [05-mise-a-jour-du-2026-12-18-terrain.md](017-etudes-etude-terrain-vegetation-mise-a-jour-du-2026-12-18.md) | Mise à jour du 2026-12-18, partie 1/3 : le terrain (maillage, hauteur, couches de matière, lumière, terrain modifiable, splines, très grands mondes) |
| [06-mise-a-jour-du-2026-12-18-vegetation.md](018-etudes-etude-terrain-vegetation-vegetation-2024-2026.md) | Mise à jour du 2026-12-18, partie 2/3 : herbe, arbres, vent, lointain, placement, chiffres publiés, ce qui change depuis le 2026-12-15 |
| [07-mise-a-jour-du-2026-12-18-reponses-brevets.md](019-etudes-etude-terrain-vegetation-questions-brevets-et-non-verifie.md) | Mise à jour du 2026-12-18, partie 3/3 : réponses à Q-1 à Q-15, brevets, bancs, non vérifié, nouvelles questions |
