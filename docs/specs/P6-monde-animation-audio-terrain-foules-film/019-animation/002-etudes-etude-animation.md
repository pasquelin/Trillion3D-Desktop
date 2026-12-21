# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules)

> **Date : 2026-11-18 ; mise à jour du 2026-12-18 (parties 4 à 6, DEC-323, DEC-335).** Étude de recherche et développement (DEC-150, vague 3), faite sur
> internet. Elle nourrit la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/001-etude-reference.md` et le futur design `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` de
> P6. Elle ne contient ni design, ni spec, ni code. Chaque affirmation porte une marque :
> **[source]** (page, présentation ou publication nommée), **[inférence]** (mon raisonnement pour
> notre moteur) ou **[non vérifié]** (vu dans un résumé, de mémoire, ou page illisible). Aucun
> chiffre n'est une mesure de notre moteur.
>
> **Comment la recherche s'est faite.** Une quinzaine de recherches web sont passées, brevets
> d'abord (motion matching, synchronisation des lèvres, déformation apprise, foules) ; l'outil a
> ensuite refusé les suivantes (budget partagé épuisé). Le reste vient de lectures directes de
> pages connues : blog de Nicholas Frechette (ACL), blog de Daniel Holden, pages de projets de
> recherche, interface publique de crates.io, GPU Gems 3, fiches de jeux de données, pages de
> dépôts GitHub. Quand une page n'a pas pu être lue (GDC Vault demande une connexion), je le dis.
> Aucune requête ne contenait le nom du mainteneur ni du projet.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-qui-est-decide-et-la-question-q.md](003-etudes-etude-animation-ce-qui-est-decide-et-la-question-q.md) | 72 | 1. Ce qui est décidé, et la question que l'étude tranche … Ce que nos documents prévoient aujourd'hui |
| [02-3-l-etat-de-l-art-technique-par-tech.md](004-etudes-etude-animation-l-etat-de-l-art-technique-par-tech.md) | 427 | 3. L'état de l'art, technique par technique … 3.14 Moteurs et jeux : ce qui se fait ailleurs |
| [03-4-par-plateforme.md](005-etudes-etude-animation-par-plateforme.md) | 177 | 4. Par plateforme … 13. Sources principales |
| [04-14-mise-a-jour-du-2026-12-18-ce-qui-a-change.md](006-etudes-etude-animation-mise-a-jour-du-2026-12-18-ce-qui-a-change-et-ce-que-fait-unreal.md) | 237 | 14. Mise à jour du 2026-12-18 : ACL 2.2, GPU, ce que fait Unreal, mouvement appris, jeux, code ouvert |
| [05-15-brevets-donnees-et-techniques.md](007-etudes-etude-animation-mise-a-jour-du-2026-12-18-brevets-donnees-et-techniques-qui-battent-unreal.md) | 241 | 15. Brevets (revendication 1), visages, données de mouvement, huit techniques qui battent Unreal, bancs, questions |
| [06-16-courbes-evenements-et-solveurs.md](008-etudes-etude-animation-mise-a-jour-du-2026-12-18-courbes-evenements-et-solveurs.md) | 249 | 16. Courbes et événements (Q-7, Q-8) ; 17. Solveurs, précision et sol (Q-14, Q-16, Q-17, Q-29) |
