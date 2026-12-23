# Plan d'action

> Comment on va du dépôt préparé au moteur. Ce plan applique `docs/regles/00-brief.md` et les
> décisions des specs (« Choix du mainteneur »). L'état courant est dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

## Ligne de conduite

Douze principes. Ils tranchent quand un cas n'est pas prévu.

1. **L'app de référence est une base d'étude et un point de comparaison, rien d'autre.** Tout agent
   peut le lire pour comprendre. Rien n'en sort : ni code, ni structure, ni nom. Le
   moteur a ses propres noms, partout.
2. **Trillion3D sert au web et donne des notions.** Il est la cible de l'export web, comme
   le serait une autre plateforme de sortie, et ses leçons servent : difficultés déjà
   rencontrées, niveaux de rendu, style d'interface. Il n'est jamais un plafond : le natif
   est bien plus puissant, on ne bride qu'à l'export, et ses noms n'engagent pas le
   moteur (DEC-060).
3. **Rien ne se code avant validation.** Spec, puis design, puis STOP, puis code. Un
   agent s'arrête aux portes ; il ne les franchit pas.
4. **Un chantier à la fois.** On ne commence pas le suivant sans accord sur le rapport du
   précédent.
5. **Jamais pareil que l'app de référence, mieux dans tous les cas.** Chaque design répond aux seize défauts,
   dépasse ce que l'app de référence fait bien, et dit par quelle mesure on le constatera. L'app de référence est
   le minimum à faire : plus d'images par seconde que lui, pour une image plus belle
   (DEC-069). On s'inspire, on ne copie pas.
6. **Tout se mesure.** Un critère a un banc, une commande, un commit. Un chiffre non
   reproductible ne compte pas.
7. **On dit ce qui est vrai.** Non mesuré, manqué, non vérifiable ici : ces mots
   s'écrivent tels quels.
8. **Tout est pilotable.** Une action sans commande est un défaut, au même titre qu'une
   allocation dans une boucle chaude.
9. **Tout est réglable.** Rien n'est en dur : chaque valeur a un défaut et se modifie.
10. **Tout est en Rust, et du Rust propre.** Ni script visuel, ni C++, y compris pour les
    jeux ; seuls les shaders peuvent s'écrire en Slang. Aucun `unsafe` hors d'une
    crate-frontière, dossier fait (DEC-083, DEC-086) ; rien qui contourne le compilateur.
11. **Rien ne se recalcule quand rien ne change, rien ne bloque une frame.**
12. **Le doute remonte.** Un design incomplet, une spec incertaine, un critère hors
    d'atteinte : on s'arrête et on le dit, on ne contourne pas. Mainteneur absent : `AGENTS.md`, « Les portes » (DEC-090).

## Les chantiers

Vingt-trois chantiers. Les numéros P0 à P10 sont ceux du brief ; P3b, P3c, P3d, P6b, P6c, P6d, P6e, P8b, P8c, P9b, P9c et P11 ont été
ajoutés par le mainteneur (DEC-063, DEC-065, DEC-159, DEC-022, DEC-139, DEC-170, DEC-182, DEC-020, DEC-135, DEC-137).

| # | Chantier | Specs d'entrée | Designs à valider | Critères propres | Brief |
|:---:|----------|:---:|:---:|------------------|-------|
| P0 | Squelette du workspace | 1 | 1 (remis avec le rapport) | C-1 | `P0-squelette.md` |
| P1 | Cœur : mémoire, ordonnanceur, ECS, document de scène, frame, commandes, réglages | 11 (dont 8 relues pour P1) | 7 | C-2, C-4, C-5 (CPU), C-8, C-9 | `P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` |
| P2 | Couche GPU, render graph, pipelines, présentation | 4 | 4 | C-3, C-5 (GPU), C-6, C-7 | `P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/001-chantier-gpu-et-presentation.md` |
| P3 | Renderer piloté par le GPU, niveaux de rendu | 3 | 4 | C-S1, CMP-1, CMP-2, C-10 | `P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/001-chantier-renderer.md` |
| P3b | Premier éditeur : socle d'interface, vue 3D, arbre de scène, inspecteur, annulation | 2 | 2 | C-5 (interface, éditeur), coût de l'éditeur sur la vue 3D | `P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/002-chantier-premier-editeur.md` |
| P3c | Image complète : ombres, lumière indirecte sans rayons matériels, ciel et atmosphère, transparence, post-traitement | 1, à écrire, plus l'étude `etude-rendu.md` | 4 | C-S1, CMP-1, CMP-2, C-10 et C-11 sur image complète | `P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/003-chantier-image-complete.md` |
| P3d | Personnages : peau, cheveux et fourrure, yeux, tissu (DEC-159) | aucune spec de l'app de référence ; études `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | 2 | peau, cheveux, calibration, C-11 sur un visage | `P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/004-chantier-personnages.md` |
| P4 | Pipeline d'assets | 2 | 2 | C-S2, CMP-3 (premier volet), C-10 | `P4-assets-et-chargement/000-presentation-du-chantier/001-chantier-assets.md` |
| P5 | Physique | 1 | 1 | C-4, CMP-1, C-10 | `P5-physique/000-presentation-du-chantier/001-chantier-physique.md` |
| P6 | Monde | 1 | 1 | CMP-3, C-10, C-11 | `P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/001-chantier-monde.md` |
| P6c | Terrain et végétation | 1, à écrire | 2 | coût du terrain et de la végétation, streaming, CMP-3, C-10, C-11 | `P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/003-chantier-terrain-vegetation.md` |
| P6b | Animation, particules, audio, interface des jeux | 2, plus 1 à écrire (particules) | 3, plus les lots de jeu de l'interface | coût par personnage, retard du son, C-5 (interface) | `P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/002-chantier-animation-audio-interface.md` |
| P6d | Personnages non joueurs, navigation et foules (DEC-170) | aucune spec de l'app de référence ; étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | 4 | PNJ sous le budget de temps d'IA, `foule-120` | `P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/004-chantier-pnj-navigation-foules.md` |
| P6e | Séquenceur et film : séquenceur, caméras de cinéma, rendu image par image, file de rendu et export, passes de composition, couleurs (DEC-182) | aucune spec de l'app de référence ; étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | 3 | temps rationnel, image par image sans saut, export | `P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/005-chantier-sequenceur-et-film.md` |
| P7 | Code de jeu en Rust, application native | 1 | 3 | délai d'itération, durée de build, démarrage | `P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md` |
| P8 | Éditeur complet et mode Play | 1, plus celle du pilotage | 2 | C-5 (éditeur), survie au crash | `P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/001-chantier-editeur.md` |
| P8b | Export web par Trillion3D, puis notre moteur dans le navigateur (DEC-215) | référence Trillion3D ; `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | 2 | le jeu exporté démarre, couverture de l'export | `P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/002-chantier-export-web.md` |
| P8c | Modèles d'IA de l'éditeur | étude d'une application tierce (aucune spec de l'app de référence) | 1 | banc de préparation du moteur d'inférence, impact sur la vue 3D | `P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/003-chantier-modeles-ia.md` |
| P9 | Réseau | 1 | 1 | coût serveur, bande passante | `P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/001-chantier-reseau.md` |
| P9b | Serveur de simulation et protocole des services en ligne (les services eux-mêmes : projet Trillion3D Server, DEC-137) | étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` | 1 | joueurs par canal, passage d'un canal à l'autre | `P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/002-chantier-serveurs.md` |
| P9c | Production virtuelle et grappes synchronisées : murs LED, suivi de caméra, code temporel, genlock, vidéo professionnelle, incrustation (DEC-182) | aucune spec de l'app de référence ; étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | 3 | écart de synchro entre nœuds, retard du suivi de caméra | `P9-reseau-serveurs-et-production-virtuelle/000-presentation-du-chantier/003-chantier-production-virtuelle.md` |
| P10 | Rendu avancé | 4 | 4 | CMP-2, C-5, C-10, C-11 | `P10-rendu-avance/000-presentation-du-chantier/001-chantier-rendu-avance.md` |
| P11 | Configurateurs, jumeaux numériques et revue : variantes, données en direct, revue en réalité virtuelle, grandes maquettes (DEC-182) | aucune spec de l'app de référence ; étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | 3 | maquette de 10⁷ pièces, bascule de variante | `P11-configurateurs-et-jumeaux-numeriques/000-presentation-du-chantier/001-chantier-configurateurs-jumeaux.md` |

Soixante designs en tout (trente-neuf, plus `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` en P3c, `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` en P6b, les deux designs de P6c, les deux de P3d, les quatre de P6d, les trois de P6e, `mecaniques-de-jeu.md` en P7, `export-web-webgpu.md` en P8b, les trois de P9c et les trois de P11). Chacun a sa porte STOP, sauf `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, écrit pendant
P0 : le code de P0 n'avait pas de design à valider avant lui (DEC-013), mais le lot
d'outillage LT de P1, ajouté à son texte, a sa porte : il ne part qu'une fois ce texte validé (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`, §6).

**L'éditeur existe avant P3b (décision du mainteneur, questionnaire du 2026-12-03 : « on le jete pas on a travailler dessus et il est en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step », puis « Oui, mets le plan à jour »).** L'aperçu devient l'éditeur : relu, doté de son design `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, fusionné ; la base du moteur d'abord, les mires dans l'éditeur aussitôt après, les modules ensuite un par un. P3b branche sa vue 3D sur le rendu (`P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/002-chantier-premier-editeur.md`).

**L'éditeur grandit avec le moteur (DEC-063).** P3b livre un premier éditeur dès que le
renderer existe. À partir de P3c, chaque design dit ce que son système montre dans
l'éditeur : son panneau, ses outils, ses lignes d'inspecteur. P8 achève l'éditeur
(outils spécialisés, graphe de matière, vues multiples) et lui donne le mode Play.

## Dépendances

```
P0 ─► P1 ─► P2 ─► P3 ─► P3b ─► P3c ─► P3d ─► P4 ─► P5 ─► P6 ─► P6c ─► P6b ─► P6d ─► P6e ─► P7 ─► P8 ─► P8b ─► P8c ─► P9 ─► P9b ─► P9c ─► P10 ─► P11
```

| Chantier | S'appuie en plus sur |
|----------|----------------------|
| tous | P1 : ECS, document de scène, tâches, commandes, réglages |
| P3b | P1 (réflexion, scène, commandes), P2 (device partagé, fenêtre, entrées), P3 (rendu) |
| P3c | P3 (renderer, éclairage, niveaux de rendu) |
| P3d | P3 (visibility buffer, éclairage), P3c (ombres, transparence, image finale) |
| P6d | P5 (requêtes de scène), P6 (cellules), P6c (terrain), P6b (animation, audio), P1 (budget, photo du monde) |
| P6e | P1 (temps rationnel, code temporel, image par image, pistes), P3 (passes d'identifiants et AOV), P3c (accumulation, couleurs), P4 (conteneur, import et export), P6b (animation, audio, particules, caméra), P9b (ferme de calcul) |
| tous, à partir de P3c | P3b : chaque système livre son panneau d'éditeur |
| P5 | P1 : ordonnanceur, pas fixe |
| P6 | P1 (`f64` prévu), P3, P4 |
| P6c | P3 (rendu), P3c (ombres, lumière indirecte, ciel), P4 (cook, streaming, niveaux de détail), P6 (partition du monde, `f64`) |
| P6b | P3 (rendu), P3b (interface), P4 (assets), P5 (ragdoll, collisions des particules), P6c (vent, sol) |
| P7 | P0 (itération), P1, P4 (cook), P6e (points d'accroche du séquenceur : lancer, arrêter et lire une séquence) |
| P8 | P3b (premier éditeur), P7 (code de jeu, application) |
| P8b | P4, P6, P6b, P7 |
| P8c | P1 (commandes, réglages), P3b (panneau), P4 (entrées/sorties), P6b (animation) |
| P9 | P1 (multijoueur par défaut, DEC-136), P5 (retour en arrière) |
| P9b | P1 (modules, commandes, réglages), P7 (programme livré), P9 (transport, réplication) |
| P9c | P1 (temps rationnel, code temporel, horloge extérieure), P2 (présentation, synchronisation, entrées), P3 (plusieurs vues, projection hors axe), P3c (couleurs, incrustation), P6e (séquences, couleurs), P9 (transport), P9b (serveurs sans fenêtre) |
| P10 | P3 (meshlets, visibility buffer), P3c (ombres, ciel), P4 |
| P11 | P1 (variantes, charge à la demande), P2 (module `xr`), P3 (stéréo multivue), P4 (import CAO et BIM), P6 (grandes maquettes), P6e (export), P8 (panneaux), P9 (revue à plusieurs), P10 |

L'ordre est séquentiel : jamais deux chantiers enchaînés sans validation. À l'intérieur
d'un chantier, en revanche, beaucoup se parallélise. **Une exception, décidée par le
mainteneur (DEC-240)** : les designs de P2 s'écrivent pendant la fin de P1, sur une neuvième
place d'agent ; aucun code de P2 avant la validation de son design. **Seconde exception
(DEC-242)** : le code des seules crates-frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` part dès ce design validé,
sur deux places de plus ; le reste du code de P2 attend la porte de P1. **Troisième exception (DEC-258)** : les lots du chemin de la première fenêtre partent avant la porte de P1 ; leur liste est dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`.

Ce qu'un chantier doit préparer pour un chantier ultérieur :

| En | On prépare | Pour |
|----|------------|------|
| P0 | l'API des zones GPU de Tracy ; le contrat de rechargement à chaud | P2 ; P7 |
| P1 | le multijoueur par défaut (DEC-136 : solo en serveur et client locaux, commandes datées et attribuées, photo du monde et retour en arrière) ; réplication et positions `f64` dans l'ECS ; les registres de commandes et de réglages ; le document de scène ; le socle commun, dont les maths (`t3dd_math`) | P9, P9b ; P9, P6 ; tous ; P3b, P4 ; tous |
| P2 | l'API de la couche GPU pour trois backends ; le build de l'app de référence, les scènes de comparaison, les chiffres de l'app de référence à dépasser, et l'essai de son rendu hors temps réel, qui sert d'image de référence à partir de P3c (DEC-075) | P3, P3c |
| P3 | le format de meshlet et le contenu du visibility buffer ; les niveaux de rendu ; le dessin en peu de lots dont l'interface se sert ; la place des ombres, du ciel et de la transparence dans la frame | P10 ; tous les chantiers de rendu ; P3b ; P3c |
| P3b | un modèle d'interface convertible vers le web ; les points d'accroche des panneaux des chantiers suivants ; le point de raccord de ses polices et de ses images au pipeline d'assets | P8b ; P3c à P8 ; P4 |
| P3c | le raccord entre les ombres classiques et les ombres virtuelles ; le raccord entre la lumière indirecte sans rayons et le niveau à rayons | P10 |
| P3d | le contrat de matière des personnages et les tables de noyaux, que P4 cuit | P4 |
| P6d | les points d'accroche de l'IA (ordres, répliques, objets intelligents) | P7 |
| P6e | les points d'accroche du séquenceur (lancer, arrêter, lire une séquence ; événements et commandes datés) et la file de rendu reprenable | P7 ; P9b (ferme de calcul), P11 |
| P9c | l'horloge commune, les sources de temps extérieures et les modules vidéo chargés à l'exécution | P10, P11 |
| P4 | la conservation des sources triangulées, dont l'export a besoin ; le simplificateur et les niveaux de détail du cook | P8b ; P6b, P6c, P10 |
| P6c | le raccord du terrain au texturing virtuel, et du feuillage à la géométrie virtualisée | P10 |
| P5 | le déterminisme et le retour en arrière | P9 |

## Le déroulé d'un chantier

Identique pour tous, sauf P0 (pas de porte design avant le code).

| Étape | Qui | Sortie | Porte |
|-------|-----|--------|-------|
| 1. Relire les specs et les références Trillion3D, lever les `[à vérifier]` décisifs | lecteur-spec | specs et références amendées | — |
| 2. Rédiger les designs | architecte | designs `BROUILLON` | — |
| 3. Relire | conformité | designs `SOUMIS` | — |
| 4. Valider | **mainteneur**, ou l'agent qui conduit, par délégation (`docs/regles/19-conduire-le-travail.md`) | designs `VALIDÉ` | **STOP-design** |
| 5. Implémenter par lots | implémenteurs, en parallèle, un arbre de travail git par lot | code, tests, exemple | — |
| 5 bis. Relecture complète de chaque livraison de code (DEC-078) | l'agent qui a lancé l'auteur, avec des relecteurs qui n'ont rien écrit du code | corrections committées par l'implémenteur sur la branche du lot, compte rendu | — |
| 6. Relire le code final | conformité | liste des écarts, lot par lot | — |
| 6 bis. Fusionner chaque lot relu | l'agent qui conduit le chantier, sans attendre de demande (DEC-079) | lots fusionnés dans `develop`, contrôles repassés sur `develop` (DEC-089) | — |
| 7. Mesurer | mesures, un banc à la fois | résultats JSON | — |
| 8. Rapporter | mesures | `rapport.md` du dossier de présentation du chantier | — |
| 9. Valider | **mainteneur** | accord | **STOP-chantier** |

Détail des rôles et consignes de lancement : `docs/regles/12-lancer-les-agents.md`.

## Ce qui se parallélise

| Travail | Parallèle ? | Condition |
|---------|:---:|-----------|
| Relecture de plusieurs specs | oui | une spec par agent |
| Rédaction de plusieurs designs d'un chantier | oui | un design par agent ; valider d'abord ceux dont les autres dépendent |
| Implémentation de plusieurs lots | oui | lots disjoints en fichiers ; un lot = un arbre de travail git = une branche, sur laquelle l'implémenteur committe (DEC-062) ; la fusion vers `develop` attend les relectures, pas le mainteneur (DEC-079, DEC-089) |
| Bancs | **non** | un seul à la fois sur la machine |
| Deux chantiers | **non** | interdit par le brief |

## État de départ

La préparation a livré, sans une ligne de logique :

| Livré | Où |
|-------|-----|
| Le brief et les décisions du mainteneur | `docs/regles/00-brief.md`, « Choix du mainteneur » des specs |
| Les règles : cycle, défauts, techniques, stack, critères, lecture, conventions et code propre, machine, pilotage, réglages, Trillion3D | `docs/regles/` |
| Les gabarits : spec, design, rapport, banc | `docs/regles/gabarits/` |
| 27 specs de lecture de l'app de référence, au statut BROUILLON, relues et corrigées par agents | `docs/specs/` |
| Les études de Trillion3D, relues et reprises par agents | le dossier de chaque spec, sous `docs/specs/` |
| Un brief par chantier | `docs/specs/P#-…/000-presentation-du-chantier/001-chantier-….md` |
| Les rôles d'agents et leurs consignes | `.claude/agents/`, `AGENTS.md`, `CLAUDE.md`, `.claude/` |
| Le workspace : 62 crates vides, profils, stack, CI, licences | `Cargo.toml`, `crates/`, `.github/`, `deny.toml` |
| Le contrôle de conformité et les générateurs | `tools/` |

Les designs vivent dans le dossier de leur spec (fichier `*-sommaire-et-validation.md` et ses parties) ; ceux qui ne sont pas écrits sont à écrire, chacun à l'ouverture de son chantier.

## Au début d'un chantier

L'ordre du travail vient seulement de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.

- Pendant P2 : un agent prépare les scènes de comparaison avec l'app de référence. Le mainteneur les lance (DEC-050).

## Ce que ce plan ne dit pas

- **Aucune date.** Le rythme dépend des validations du mainteneur ; le plan fixe l'ordre
  et les portes, pas un calendrier.
- **Aucun découpage en lots.** Il appartient à chaque design.
- **Aucune architecture.** Les briefs de chantier donnent les designs attendus et les
  crates provisoires ; l'architecture se décide dans les designs, puis se valide.

## Tenir le plan à jour

| Événement | Fichier à mettre à jour |
|-----------|-------------------------|
| Une étape se termine | `docs/specs/A-FAIRE-DANS-L-ORDRE.md` |
| Le mainteneur décide | la spec du sujet, sous « Choix du mainteneur » ; une règle de travail va dans `AGENTS.md` |
| Un risque apparaît ou se lève | la spec du sujet |
| Une spec est précisée ou corrigée | la spec, puis `cargo xtask call dev.spec_index.generate` |
| Une étude de Trillion3D est complétée | le dossier de sa spec, sous `docs/specs/` |
| Un design change le découpage en crates | `tools/crates.tsv`, puis `cargo xtask call dev.crate_skeleton.create` et `cargo xtask call dev.crate_map.generate` |
