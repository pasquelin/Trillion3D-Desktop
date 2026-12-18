# Étude R&D : la physique d'un jeu à 120 images par seconde

> **Date : 2026-11-18 ; mise à jour le 2026-12-18** (parties 5 et 6 : index des requêtes, événements, matériaux, brevets lus, état de l'art). Étude de recherche et développement (DEC-150, vague 3), faite sur
> internet. Elle nourrit la spec `docs/specs/P5-physique/027-physique/001-etude-reference.md` et le chantier P5. Elle ne contient ni
> design, ni spec, ni code. Chaque affirmation porte une marque : **[source]** (page,
> présentation ou publication nommée, avec sa date quand je l'ai), **[inférence]** (mon
> raisonnement pour notre moteur) ou **[non vérifié]** (vu dans un résumé, de mémoire, ou page
> illisible). Aucun chiffre n'est une mesure de notre moteur : ce sont des chiffres publiés par
> d'autres, avec leur matériel quand il est connu.
>
> **Comment la recherche s'est faite.** Une quarantaine de recherches web et de lectures de
> pages sont passées (brevets d'abord : solveurs, destruction, véhicules, tissu), plus la
> lecture directe de pages connues : les notes de version de Jolt, la page de Box3D, les
> interfaces publiques de crates.io et de GitHub (versions, dates), le PDF de mise à l'échelle
> de Jolt, des pages de Google Patents. L'outil n'a refusé aucune recherche. Les pages de
> certains blogs (Box2D, 2023 et 2024) n'ont été lues qu'en partie ; une page de bancs de
> Box2D n'existe plus (erreur 404). Aucune requête ne contenait le nom du mainteneur ni du
> projet.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-qui-est-decide-et-la-question-q.md](003-etudes-etude-physique-ce-qui-est-decide-et-la-question-q.md) | 33 | 1. Ce qui est décidé, et la question que l'étude tranche |
| [02-2-l-etat-de-l-art-technique-par-tech.md](004-etudes-etude-physique-l-etat-de-l-art-technique-par-tech.md) | 483 | 2. L'état de l'art, technique par technique … 2.13 Les fluides et la flottaison |
| [03-2-14-ragdolls-et-raccord-avec-l-anim.md](005-etudes-etude-physique-ragdolls-et-raccord-avec-l-anim.md) | 65 | 2.14 Ragdolls et raccord avec l'animation … 2.16 Le débogage et la visualisation |
| [04-3-les-brevets-ce-que-j-ai-trouve-et.md](006-etudes-etude-physique-les-brevets-ce-que-j-ai-trouve-et.md) | 253 | 3. Les brevets : ce que j'ai trouvé, et ce qui reste à lire … Sources principales |
| [05-5-q-6-q-8-q-13-index-des-requetes-evenements-et-materiaux.md](007-etudes-etude-physique-q-6-q-8-q-13-index-des-requetes-evenements-et-materiaux.md) | 147 | 5. Trois questions que le mainteneur laisse à la recherche … 5.3 Q-13 matériaux |
| [06-6-mise-a-jour-du-2026-12-18-brevets-et-ce-qui-bat-l-app.md](008-etudes-etude-physique-mise-a-jour-du-2026-12-18-brevets-et-ce-qui-bat-l-app.md) | 104 | 6. Mise à jour du 2026-12-18 : ce qui a changé, brevets, ce qui bat l'app de référence … Sources de la partie 5 et de la partie 6 |
