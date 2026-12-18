# Règle n°2 — Défauts de l'app de référence à ne pas reproduire (D1–D16)

> Autorité : `docs/regles/00-brief.md`. Les identifiants D1–D16 sont stables : on les cite tels
> quels dans les specs, les designs et les rapports.

## Principe : jamais pareil, toujours mieux

Éviter les seize défauts est le minimum. L'objectif est de **faire mieux que l'app de référence**
sur chaque système, et de le montrer par une mesure. Un design qui aboutit à la même
solution que l'app de référence, même sans ses défauts, n'a pas rempli son rôle : il doit dire ce
qu'il gagne, et comment on le constatera.

**L'app de référence est le minimum à faire (DEC-069).** Ce qu'il atteint est le niveau le plus bas
admis : le moteur doit rendre plus d'images par seconde que lui, pour une image plus
belle (critères C-10 et C-11, `05-criteres-chiffres.md`). On s'inspire de ce qu'on a lu
pour faire mieux ; on ne copie pas, et rien dans le code ne renvoie à lui.

## Table de référence

| # | À éviter | À la place |
|---|----------|------------|
| **D1** | Graphe d'objets avec ramasse-miettes (le modèle objet de l'app de référence/GC), pointeurs partout | ECS par archétypes, handles générationnels, pas de `Rc`/`Arc` dans les données de jeu, pas de GC |
| **D2** | Logique de jeu sur un thread principal unique | Ordonnanceur de tâches (work stealing) + graphe de dépendances par frame, systèmes parallèles par défaut |
| **D3** | Simulation et rendu synchronisés | Pipelining : simu N+1 ‖ préparation rendu N ‖ GPU N-1 |
| **D4** | Allocations dans la boucle chaude | Arènas par frame, pools, zéro allocation dans les systèmes chauds (vérifié par test) |
| **D5** | Réflexion runtime lourde et macros de génération de code | Réflexion à la compilation (derive macros), métadonnées seulement là où l'éditeur en a besoin |
| **D6** | Explosion des permutations de shaders, saccades de compilation des pipelines | Ubershaders + spécialisation tardive, tous les pipelines compilés au chargement, cache disque, zéro compilation en jeu |
| **D7** | Rendu piloté par le CPU, un draw call par objet | Rendu piloté par le GPU |
| **D8** | Synchronisations GPU manuelles | Render graph avec barrières automatiques, aliasing des ressources transitoires, ordonnancement async compute |
| **D9** | Interpréteur de script visuel lent | Logique de jeu en Rust compilé (natif, ou WASM via wasmtime pour l'isolation), jamais interprétée. Aucun script visuel. *Amendé par DEC-010 : le « graphe visuel compilé vers WASM » du brief est abandonné.* |
| **D10** | Itération lente (compilation, cook) | Hot reload du code Rust en dev, cook incrémental adressé par contenu, assets rechargeables à chaud |
| **D11** | Un crash du jeu emporte l'éditeur | Mode Play exécuté dans un process enfant, connecté à l'éditeur par protocole |
| **D12** | Monde ouvert et réseau ajoutés après coup | Partition du monde, coordonnées `f64` et rendu relatif à la caméra, réplication dans l'ECS dès la conception |
| **D13** | Chargement bloquant, désérialisation coûteuse | I/O asynchrones, formats lisibles sans désérialisation (rkyv), décompression GPU |
| **D14** | Temps de compilation C++ énormes | Petites crates, génériques hors des API publiques, liaison dynamique + Cranelift + mold en dev |
| **D15** | Latence d'entrée élevée, frames irrégulières | Voir « Latence et régularité des frames » dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` |
| **D16** | Travail effectué même quand rien ne change | Scène immobile = coût quasi nul (CPU et GPU), redessin à la demande dans l'éditeur |

## Usage dans une spec

La section « Défauts identifiés » d'une spec liste les défauts **constatés à la lecture**.
Chaque défaut reçoit un identifiant local (`<SYSTEME>-F1`, `-F2`…) et, s'il relève d'un
des seize points, la référence `D#` correspondante. Un défaut hors liste est légitime :
on le note « hors liste » et on le décrit.

Un défaut n'est retenu que s'il est étayé par la lecture : quel mécanisme, quel coût,
dans quelles conditions. Une opinion générale sur l'app de référence n'est pas un défaut de spec.

## Usage dans un design

Chaque design contient la section « Défauts évités » sous cette forme exacte, les seize
lignes présentes, aucune supprimée :

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui / non | comment le design l'évite, ou « sans objet : … » | test, banc ou revue qui le prouve |
| … | | | |
| D16 | | | |

Puis la même table pour les défauts locaux de la spec (`<SYSTEME>-F#`).

Règles :

- « non » se justifie en une phrase. Une ligne vide est un design incomplet.
- « oui » sans colonne « Vérification » est un design incomplet : un défaut évité doit
  pouvoir être constaté (test d'allocation, compteur, banc, lecture de code ciblée).
- Si un design ne peut pas éviter un défaut qui s'applique, il le dit explicitement,
  chiffre le coût et le fait remonter au mainteneur avant validation.

## Carte défauts → chantiers

Où chaque défaut est principalement traité. Un défaut reste vérifié dans tous les
chantiers suivants.

| # | Chantier principal | Aussi concerné |
|---|--------------------|----------------|
| D1 | P1 (ECS) | P3b, P8, P9 |
| D2 | P1 (ordonnanceur) | P5, P7 |
| D3 | P1 (pipelining de frames) | P2, P3 |
| D4 | P1 (mémoire) | tous |
| D5 | P1 (réflexion à la compilation) | P3b, P7, P8 |
| D6 | P2 (pipelines, cache) | P3, P3c, P4 |
| D7 | P3 | P3b (interface), P3c, P10 |
| D8 | P2 (render graph) | P3, P3c, P10 |
| D9 | P7 | P8 |
| D10 | P0 (itération), P4 (cook), P7 (hot reload) | P8 |
| D11 | P8 (mode Play) | — |
| D12 | P6 (monde), P9 (réseau) | P1 (prévu dès l'ECS) |
| D13 | P4 | P6 |
| D14 | P0 | tous |
| D15 | P2 (présentation, latence) | P1, P3 |
| D16 | P1 (détection de changement), P3b (interface et éditeur) | P2, P3, P3c, P8 |
