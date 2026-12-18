# Étude R&D : personnages non joueurs, navigation et foules

> **Date : 2026-11-18.** Étude de recherche et développement (DEC-150), faite sur internet. Elle
> répond à la question ouverte **O-3** pour la navigation et l'IA ; le séquenceur n'est pas
> traité ici (il vit dans `etude-editeur.md`, vague 4). Elle ne contient ni design, ni spec, ni
> code. Chaque affirmation porte une marque : **[source]** (page, présentation ou publication
> nommée), **[inférence]** (mon raisonnement pour notre moteur) ou **[non vérifié]** (vu dans un
> résumé, de mémoire, ou page illisible). Aucun chiffre n'est une mesure de notre moteur.
>
> **Comment la recherche s'est faite.** Une vingtaine de recherches web sont passées, brevets
> d'abord ; l'outil a ensuite refusé les suivantes (budget partagé épuisé). Le reste vient de
> lectures directes de pages connues : Game AI Pro (chapitres PDF en ligne gratuitement, lus
> en texte), l'interface publique de crates.io (licence, version, date), l'interface publique
> d'arXiv, les pages de brevets de Google Patents, GDC Vault, le blog technique de NVIDIA.
> Aucune requête ne contenait le nom du mainteneur ni du projet.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-qui-est-decide-et-la-question-q.md](009-etudes-etude-pnj-navigation-ce-qui-est-decide-et-la-question-q.md) | 52 | 1. Ce qui est décidé, et la question que l'étude tranche … Ce que nos specs et designs prévoient aujourd'hui |
| [02-3-l-etat-de-l-art-technique-par-tech.md](010-etudes-etude-pnj-navigation-l-etat-de-l-art-technique-par-tech.md) | 527 | 3. L'état de l'art, technique par technique … 4. Brevets |
| [03-5-bibliotheques-version-licence-deny.md](011-etudes-etude-pnj-navigation-bibliotheques-version-licence-deny.md) | 235 | 5. Bibliothèques : version, licence, deny.toml … 14. Ce qui n'est pas vérifié |
