# Séquenceur, navigation et IA de déplacement dans Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait d'un
> moteur tiers pris pour référence : des noms, des valeurs par défaut, des architectures
> (DEC-037). Ce que le code ou les audits disent venir de l'app de référence ne se reprend pas ; ce dont
> l'origine n'est pas établie est un indice, à mesurer (T3D-9). Relire Trillion3D et remettre cette étude à jour
> avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Étude de référence pour les designs du séquenceur de cinématiques, de la navigation et de l'IA de
déplacement de Trillion3D Desktop. Sources : le moteur (`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et
son éditeur (`Trillion3D-Editor`, dernier commit lu `c44c2e38`, du 2026-11-16). L'étude décrit ce
qui existe, avec ses valeurs, sans proposer d'architecture. Elle a deux parties. La partie A, le
séquenceur, existe et est riche. La partie B, la navigation et l'IA de déplacement, **n'existe pas
dans Trillion3D** : elle dit où on l'a cherchée, ce que les documents du projet en pensent, et ce
que les personnages et la physique offrent déjà.

Quand la documentation contredit le code, le code est retenu et l'écart est signalé.

Une remarque de vocabulaire : Trillion3D parle de « séquence de niveau », de « Sequencer »,
d'acteur « possédé » ou « généré » (spawnable), de « biais hiérarchique ». Ces mots viennent d'un
éditeur du marché. Ils sont employés ici pour décrire, et ne se reprennent pas dans Trillion3D Desktop (T3D-10).

---

# Partie A — Le séquenceur

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-c-est-dans-trillion3d.md](trillion3d-sequenceur-et-navigation/01-1-ce-que-c-est-dans-trillion3d.md) | 442 | 1. Ce que c'est dans Trillion3D … 9.5 Animation |
| [02-10-ce-qui-vient-d-app-de-reference-ne-se-repre.md](trillion3d-sequenceur-et-navigation/02-10-ce-qui-vient-d-app-de-reference-ne-se-repre.md) | 127 | 10. Ce qui vient de l'app de référence : ne se reprend pas … 13.2 Sources lues |
