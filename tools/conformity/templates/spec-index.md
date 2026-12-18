# Études de l'app de référence (celles des systèmes sans spec écrite)

<!-- Fichier produit par la commande dev.spec_index.generate : modifier son gabarit, dans tools/conformity/templates/, pas ce fichier. -->

> Une spec décrit, en mots propres, ce que fait un système de l'app de référence, ce qu'il
> coûte et ce qu'il fait mal. Elle ne contient ni code, ni nom de fichier, ni nom de
> symbole de l'app de référence. Elle ne conçoit rien : la conception est dans les designs, les fichiers numérotés des dossiers de `docs/specs/<famille>/`.
> Règles : `docs/regles/01-lire-specifier-concevoir.md`. Gabarit : `docs/regles/gabarits/spec.md`.

## D'où viennent ces specs

Elles ont été rédigées le 2026-11-16, pendant la préparation du dépôt (DEC-003), par des
agents lecteurs sur le modèle Sonnet (DEC-006), un agent par spec, à partir du source
de l'app de référence. Les huit specs de P1 et P2 ont reçu une seconde passe de lecture pour lever
les lacunes de la première. Les specs de l'animation, de l'audio et de l'interface ont été
ajoutées après la décision DEC-022.

Une relecture du 2026-11-16 a contrôlé un peu plus de deux cents de leurs affirmations
dans le source : six étaient fausses, une quinzaine imprécises. Elles sont corrigées,
avec les défauts et les exigences qui s'appuyaient dessus, et les termes internes
de l'app de référence qui s'y étaient glissés ont été remplacés par des descriptions neutres. C'est un
contrôle par échantillon : cinq à huit affirmations par spec, les défauts graves et les
chiffres d'abord.

Une relecture indépendante, le même jour, en a contrôlé 96 autres : une fausse, neuf
imprécises, et des manques que la section 15 de chaque spec annonce depuis. Une relecture
de conformité des corrections a ensuite fait reformuler les passages qui suivaient le
source de trop près, et dire pour chaque valeur par défaut si elle vient du code ou de la
configuration livrée.

Toutes restent au statut **BROUILLON** : elles ont passé le contrôle automatique
(`tools/check.sh conformity`) et cette relecture par agents, mais aucune relecture
humaine. Chaque chantier commence par relire les siennes.

Les specs `interface-en-jeu` et `editeur` servent le chantier P3b (DEC-063) ; `editeur`
sert aussi P8. Le chantier P3c (DEC-065) a sa spec, `ombres-ciel-et-image`, écrite le
2026-12-05, avant ses designs.

Le 2026-12-05, pour le chantier P6b, la spec `particules` a été écrite, et `animation` et `audio` ont été
complétées : leur section 15 ne garde que ce qui reste à lire.

Le 2026-12-05, pour le chantier P6c, la spec `terrain-et-vegetation` a été écrite (terrain, végétation, vent).

Le 2026-12-05, pour le chantier P7, la spec `jeu-livre` a été écrite (empaquetage, signature, symboles, démarrage d'un jeu livré) ; `script-et-code-de-jeu` et `modules-et-build` ont reçu un complément (entrées de jeu, sauvegarde ; rechargement en livraison, descripteurs).

## Index

| Spec | Chantier | Préfixe | Défauts | dont graves | Exigences | Questions | `[à vérifier]` | Mots |
|------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
@@spec-rows@@

`000-etudes/001-core/etude-reference.md` est le chapeau des specs de P1 : le brief impose ce nom. Il renvoie aux
specs du chantier et en rassemble les défauts graves.

## Défauts constatés, par référence D1–D16

Nombre de défauts de spec qui citent chaque défaut du brief, et nombre de specs
concernées. Un défaut de spec peut citer plusieurs références.

| Référence | Défauts de spec | Specs concernées |
|:---:|:---:|:---:|
@@default-rows@@

Les défauts « hors liste » sont des constats de lecture qui ne relèvent d'aucun des seize
points du brief. Ils sont légitimes : le design de leur système doit y répondre aussi.

## Comment lire une spec

| Si tu cherches… | Section |
|-----------------|:---:|
| le contrat que le moteur Rust devra offrir | 5 et 14 |
| un cas concret suivi de bout en bout | 4 |
| ce qui coûte, et pourquoi | 6, 7, 10 |
| ce qu'il ne faut pas reproduire | 11 et 12 |
| ce que l'app de référence fait bien | 13 |
| ce qui reste incertain | 15 |
| les actions à exposer comme commandes | 16 |

## Ce que valent ces specs

- **Ce sont des constats de lecture, pas des mesures.** Aucun chiffre de performance n'y
  est mesuré. Les valeurs citées sont des valeurs par défaut ou des seuils lus dans le
  source.
- **Elles sont incomplètes là où elles le disent.** La section 15 de chaque spec liste ce
  qui n'a pas été lu. Un `[à vérifier]` signale une affirmation non confirmée. Chaque
  passe a corrigé des affirmations de la précédente : il en reste probablement, et une
  affirmation non contrôlée n'est pas une affirmation confirmée.
- **Les specs de l'interface et de l'éditeur sont les plus incomplètes.** Leur section 15
  liste ce qui reste à lire avant les designs de P3b : saisie de texte, menus,
  glisser-déposer, arbres, panneaux ancrables, arbre de scène, gizmos, vues multiples.
- **Une décision de design ne repose jamais sur un `[à vérifier]`.** L'architecte fait
  lever le doute d'abord (`docs/regles/carte-lecture-reference.md`, « Compléter une lecture »).
- **Les specs des chantiers lointains vieilliront** si de l'app de référence ou le brief changent d'ici
  là : elles se relisent au début de leur chantier.
- **La plateforme lue en priorité est le Mac**, où le backend de l'app de référence est moins complet
  qu'ailleurs. Plusieurs constats (file GPU unique, absence d'allocateur transitoire,
  plafond de workers) sont propres à cette plateforme.

## Trace de lecture

Chaque spec a une trace locale dans `.ue-ref/lecture/<systeme>.md` : fichiers lus,
symboles, ce qui reste à lire. Ce dossier n'est pas versionné et ne doit jamais l'être.
Il sert à reprendre une lecture sans tout relire.
