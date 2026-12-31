# 192 — `profilage-traces`

- **Famille** : P1
- **État** : PAS FAIT
- **Ce que c'est** : l'enregistreur de traces de t3dd_profiling et les dix commandes profiling.trace., leurs ré

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `profilage-traces`
- **Contenu** : l'enregistreur de traces de `t3dd_profiling` et les dix commandes `profiling.trace.*`, leurs réglages, le banc du repos
- **Fichiers possédés** : `008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`029-commandes-de-trace-du-profileur-et-mesures-demandees`](../008-modules-et-compilation/amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md) points 10 et 13 (`crates/t3dd_profiling/src/recorder.rs` neuf, `src/cpu.rs`, `src/lib.rs`, les puits, `tests/recorder.rs`, `tests/zero_cost.rs` ; `crates/t3dd_engine/src/profiling_trace.rs` neuf et une ligne de `src/lib.rs` ; `docs/help/en/tools/profiling.md` ; `bench/profilage-repos/**`)
- **Dépend de** : `core-L7a`, `commandes-L1`, `commandes-destruction-annulable` fusionnés ; la ligne de `lib.rs` après `core-L7b`
- **Critère de fin** : `tools/check.sh` (dont `profiling-full`) ; le bout en bout de `008-modules-et-compilation/amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md` ; le banc publié
- **Tests et bancs portés** : `008-modules-et-compilation/amendements/029-commandes-de-trace-du-profileur-et-mesures-demandees.md` point 10 ; `bench/profilage-repos`

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures et budgets** | suivre un contenu, des compteurs et des budgets | éteints | projet | oui | tout | spec 192 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesure écrite en tableau** | choisir durée, départ, colonnes et comparaison | éteinte | personne | non : lu au lancement | tout | spec 192 (issue 340) |
| **Mesure détaillée** | choisir ce qui est suivi, le fichier ou l'adresse | éteinte | personne | non : lu au lancement | `profiling.*` : réglages de construction, pas de lancement | spec 192 (issue 340) |
| **Essai de vitesse automatique** | jouer un parcours, une partie ou une caméra fixe | éteint | personne | non : lu au lancement | tout | spec 192 (issue 340) |
| **Cache rejoué pour une mesure** | rejouer des lectures et des écritures | non | personne | non : lu au lancement | tout | spec 192 (issue 340) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesures écrites en image** | choisir taille, titre, couleurs et lissage d'une courbe | livrés | personne | oui | tout | spec 192 (issue 360) |

### Débogage et mesure

**But (issue 364), à prouver par un essai** : La personne trouve pourquoi le jeu est lent ou faux. Un outil éteint ne ralentit rien.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mesure en direct** | choisir ce qui est mesuré : processeur, carte, mémoire, disque, réseau | processeur et carte | personne | oui | `editor.debug.readings` : processeur et carte ; ni disque ni réseau | spec 192 (issue 364) |
| **Pistes de la carte graphique** | montrer travail, attentes et liens | travail | personne | oui | tout | spec 192 (issue 364) |
| **Pistes des tâches** | montrer liens, attentes, tâches filles et chemin critique | éteintes | personne | oui | tout | spec 192 (issue 364) |
| **Pistes du disque et du chargement** | montrer lectures, erreurs et chargements | éteintes | personne | oui | tout | spec 192 (issue 364) |
| **Pistes des cœurs** | montrer changements de tâche, cœurs et autres programmes | éteintes | personne | oui | tout | spec 192 (issue 364) |
| **Pistes des fils, images, mémoire et zones** | montrer chaque famille | fils et images | personne | oui | code présent selon l'issue ; tout le réglage : pas de vue des pistes | spec 192 (issue 364) |
| **Panneaux de temps** | montrer durées, appels, compteurs, journal et images | durées | personne | oui | `editor.debug.*` : images et étapes seulement | spec 192 (issue 364) |
| **Panneaux de mémoire** | montrer familles, recherche et modules | familles | personne | oui | tout | spec 192 (issue 364) |
| **Panneaux de réseau** | montrer paquets, contenu et compteurs | paquets | personne | oui | tout | spec 192 (issue 364) |
| **Panneaux de chargement** | montrer demandes, paquets, sortes et détails | demandes | personne | oui | tout | spec 192 (issue 364) |
| **Courbe des images** | montrer barres, points, traits et seuils | barres | personne | oui | tout | spec 192 (issue 364) |
| **Liste des durées** | choisir regroupement, colonnes et sortes montrées | par sorte | personne | oui | tout | spec 192 (issue 364) |
| **Réglages de la règle de temps** | choisir zoom, défilement et fils employés | auto | personne | oui | tout | spec 192 (issue 364) |
| **Aller à une image ou un temps** | choisir image, temps et zoom | image | personne | oui | tout | spec 192 (issue 364) |
| **Défilement et connexion des mesures** | suivre la fin, et ouvrir tout seul une mesure | oui | personne | oui | tout | spec 192 (issue 364) |
| **Filtre de ce qui est mesuré** | choisir objets et états, et partager un filtre | tout | personne, projet | oui | tout | spec 192 (issue 364) |
| **Tableau de mesures** | choisir familles, durée et dates | livré | projet | oui | tout | spec 192 (issue 364) |
| **Mesures du monde** | choisir rythme et images de départ ignorées | 1 s | projet | oui | tout | spec 192 (issue 364) |
| **Mémoire cherchée** | garder des groupes de contenus et des gains connus | aucun | projet | oui | tout | spec 192 (issue 364) |
| **Durée des animations écrite** | écrire le coût des animations au journal ou dans leur graphe | non | personne | oui | tout | spec 192 (issue 364) |
| **Essai de vitesse** | choisir scène, caméra, chauffe, durée et captures | 30 s | projet | oui | tout | spec 192 (issue 364) |
| **Mesures en tableau, valeurs avancées** | choisir durée, familles, seuils et écriture | livrées | projet, personne | oui | tout | spec 192 (issue 364) |
| **Images par seconde et saccades** `debug_panel.window_ms` `debug_panel.screen_share_least` | choisir seuils, durée et rapport | livrés | projet, personne | oui | seuil et durée réglables ; il manque le rapport | spec 192 (issue 364) |
| **Enregistrement des mesures, valeurs avancées** | choisir réserve, familles et envoi | auto | personne | oui | `profiling.*`, `gpu.timing.*` ; aucun envoi | spec 192 (issue 364) |
| **Mémoire contrôlée, valeurs avancées** `gpu.memory.warning_permille` | choisir suivi, seuils et rapport | éteint | personne | oui | seuils au choix de la personne ; allumé dans le code, éteint est exigé ; il manque le rapport | spec 192 (issue 364) |
| **Comparer deux valeurs en alternance** | passer d'une valeur à l'autre et mesurer l'écart | éteint | personne | oui | tout | spec 192 (issue 364) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
