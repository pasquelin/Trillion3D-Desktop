# Séquenceur, navigation et IA de déplacement dans Trillion3D

> **Notions, pas plafond (DEC-057).** Ce relevé décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Trillion3D évolue vite. La section 10 donne ses notions à peser ; ses valeurs
> sont des indices, à mesurer en natif (T3D-9). Relire Trillion3D et remettre ce relevé à jour
> avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Relevé de base pour les designs du séquenceur de cinématiques, de la navigation et de l'IA de
déplacement de Trillion3D Desktop. Sources : le moteur (`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et
son éditeur (`Trillion3D-Editor`, dernier commit lu `c44c2e38`, du 2026-11-16). Le relevé décrit ce
qui existe, avec ses valeurs, sans proposer d'architecture. Il a deux parties. La partie A, le
séquenceur, existe et est riche. La partie B, la navigation et l'IA de déplacement, **n'existe pas
dans Trillion3D** : le relevé dit où on l'a cherchée, ce que les documents du projet en pensent, et ce
que les personnages et la physique offrent déjà.

Quand la documentation contredit le code, le code est retenu et l'écart est signalé.

Une remarque de vocabulaire : Trillion3D a ses mots pour la séquence, l'objet lié
ou créé par elle, et la priorité entre sections. Ces mots servent ici à décrire. Trillion3D Desktop
emploie nos noms (T3D-10).

---

# Partie A — Le séquenceur

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-c-est-dans-trillion3d.md](002-trillion3d-sequenceur-et-navigation-ce-que-c-est-dans-trillion3d.md) | 435 | 1. Ce que c'est dans Trillion3D … 9.5 Animation |
| [02-10-exigences-et-questions.md](003-trillion3d-sequenceur-et-navigation-exigences-et-questions.md) | 114 | 10. Notions de Trillion3D à peser … 13.2 Sources lues |
