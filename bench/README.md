# Bancs

Chaque chiffre publié par le projet vient d'un banc de ce dossier. Chaque chantier crée les
siens.

## Bancs existants

Le banc de temps de build de P0 (`temps-de-build/`, outillage `xtask`), et treize bancs
préparatoires de P1, chacun avec sa fiche (`README.md`) et la demande qui l'a voulu
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`) :

| Banc | Design qu'il informe | Résultat |
|------|----------------------|----------|
| `prep-maths` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `resultats/P1/prep-maths.json`, `prep-maths-rotation.json` |
| `prep-memoire` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | `resultats/P1/prep-memoire.json` |
| `prep-frame-attente` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; spec 380, le retard du réveil | `resultats/P1/prep-frame-attente.json`, `prep-frame-attente-d.json`, `prep-frame-attente-machine-virtuelle-charge-unset.json`, `prep-frame-attente-machine-virtuelle-charge-critical.json` ; spec 380 : pas encore mesuré sur le Mac (`prep-frame-attente-a-unset-critical-fifo.json`, `prep-frame-attente-a-unset-critical-fifo-charge-critical.json` et `prep-frame-attente-a-unset-critical-fifo-charge-unset-critical.json` à venir) |
| `prep-commandes-compilation` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `resultats/P1/prep-commandes-compilation.json` |
| `prep-commandes-mcp-liste` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `resultats/P1/prep-commandes-mcp-liste.json` |
| `prep-commandes-reveil` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `resultats/P1/prep-commandes-reveil.json` |
| `prep-commandes-socket` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `resultats/P1/prep-commandes-socket.json` |
| `prep-commandes-recherche` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `resultats/P1/prep-commandes-recherche.json` (écrit, pas encore mesuré) |
| `prep-reglages-formats` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | `resultats/P1/prep-reglages-formats.json` |
| `prep-reglages-lecture` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | pas encore mesuré ; sera `resultats/P1/prep-reglages-lecture.json` |
| `prep-scene-formats` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `resultats/P1/prep-scene-formats.json` |
| `prep-temps-rationnel` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lu aussi par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P1/prep-temps-rationnel.json` à venir) |
| `prep-pistes` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P1/prep-pistes.json` à venir) |
| `frame-pipeline` (scénario « graphe remplacé en marche » ; banc du moteur, pas préparatoire) | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` (F1.11, F1.15) | mesuré le 2026-12-31 : `resultats/P1/frame-pipeline.json`, les deux règles tenues |
| `ordonnanceur` (partie « tir » ; banc du moteur, pas préparatoire : `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P1/ordonnanceur-tir.json` à venir) |
| `gpu-plan` (banc du moteur, pas préparatoire : le plan d'une image de `t3dd_gpu`, `bench/gpu-plan/README.md`, lignes 7 et 8) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P2/gpu-plan-control.json`, le chiffre d'avant, puis `resultats/P2/gpu-plan.json`, à venir) |
| `gpu-encodage-copies` (banc du moteur, pas préparatoire : l'encodage des copies sous Metal et le tour d'une surface sur une fenêtre, `t3dd_gpu`, `t3dd_gpu_metal` et `t3dd_metal_bridge` remises ensemble, `bench/gpu-encodage-copies/README.md`, lignes 1 et 2 (c), l'ancien texte `043-ce-que-le-lot-p2-audit-metal-a-code-de-15-34` (archive) point (5) ; sur la carte, la forme `surface` sur un écran) | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P2/gpu-encodage-copies-ligne-2.json`, la ligne 2 (c) et le « avant » de la ligne 1, puis `resultats/P2/gpu-encodage-copies.json`, à venir) |
| `editeur-au-repos` (banc de l'éditeur : C-5, l'éditeur au repos en plein écran, lot `editeur-vitesse`) | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P3b/editeur-au-repos.json` à venir) |
| `editeur-interface-locale` (banc de l'éditeur : le coût d'un changement local, C-6 et T-LAT-2 en plein écran, lot `editeur-vitesse`) | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | écrit, pas encore mesuré (`resultats/P3b/editeur-interface-locale.json` à venir) |
| `editeur-projets-en-onglets` (banc de l'éditeur : images avec un puis plusieurs projets ouverts, retour à un onglet, mémoire par projet) | `docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md` | écrit, pas encore mesuré (`resultats/P3b/editeur-projets-en-onglets.json` à venir) |
| `prep-shaders-metal` (banc préparatoire B-GPU-8 : les chaînes de Slang vers Metal dont l'outil est admis, lot `bench-prep-shaders-metal`) | spec des shaders et des pipelines (P3) | écrit, pas encore mesuré (`resultats/P3/prep-shaders-metal.json` à venir) |
| `prep-boutons-windows` (banc préparatoire : le retard des vrais boutons de Windows dans notre en-tête, sous Windows seulement) | spec 403 | comparé sur GitHub, chiffres dans sa fiche ; pas encore mesuré sur une vraie machine (`resultats/P2/prep-boutons-windows.json` à venir) |
| `shaders-chaines-metal` (banc du moteur, pas préparatoire : la vitesse sur la carte des chaînes de Slang vers Metal, puis le choix, lot `shader-build-L1`) | spec 332 | écrit, pas encore mesuré (`resultats/P3/shaders-chaines-metal.json` à venir) |
| `rendu-1m-instances` (banc du moteur, pas préparatoire : une scène figée d'un million d'instances, sans fenêtre, C-S1, lot `rendu-L2`) | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/009-plan-de-tests-et-de-mesures.md` | écrit, pas encore mesuré (`resultats/P3/rendu-1m-instances.json` à venir) |
| `demarrage` (banc du moteur, pas préparatoire : la durée du démarrage, la fin des mesures de la machine faites en tâche de fond, le coût du chronomètre, lot `demarrage-etalonnage`) | spec 172 | écrit, pas encore mesuré (`resultats/P1/demarrage.json` à venir) |

Quatre bibliothèques les servent, sans rien mesurer : `shared/`, la partie « machine » de tout
banc et le cadre des bancs à deux bâtis ; `timed-tasks/`, ce que les programmes mesurés de
`ordonnanceur`, `gpu-plan` et `gpu-encodage-copies` partagent de l'ordonnanceur ; `timed-gpu/`,
le graphe d'une image enveloppé et chronométré et les lots d'une forme, que partagent les
programmes mesurés de `gpu-plan` et `gpu-encodage-copies` ; et `prep-commandes-common/`, ce que les bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` partagent (les quatre
premiers en entier ; `prep-commandes-recherche` y prend le build de son programme mesuré, ses
lancements et ses statistiques).

## Règles

Détail : `docs/regles/05-criteres-chiffres.md` et `docs/regles/08-machine-de-reference.md`.

- Un banc = un dossier `bench/<nom>/` avec sa fiche `README.md` selon
  `docs/regles/gabarits/banc.md`.
- Un banc se lance **par une commande**, sans interaction, et écrit un résultat **JSON**
  dans `bench/resultats/<P#>/<nom>.json`.
- Le résultat porte la machine, l'OS, le commit, la commande, la date, les paramètres et
  les métriques.
- **Un seul banc à la fois** sur la machine, et rien d'autre : ni compilation, ni autre moteur, ni
  application lourde.
  Les bancs préparatoires de P1 se mesurent même si d'autres travaux tournent sur la
  machine (DEC-103) : leur résultat et leur fiche le disent, charge relevée à l'appui.
- **Aucun commit dans l'arbre mesuré pendant une mesure**, même de documents : un banc
  refuse son résultat quand le commit change pendant qu'il tourne (DEC-124).
- Profil release au niveau de CPU de la machine ; médiane de plusieurs exécutions ;
  échauffement exclu.
- Les sorties brutes volumineuses vont dans `bench/resultats/brut/`, ignoré par git.
- La partie « machine » d'un banc (verrou, refus, attente d'une machine calme, conditions
  avant et après, un seul JSON) est écrite une fois, dans `bench/shared/` : un nouveau
  banc s'en sert au lieu de la refaire (sa fiche dit comment).
- Les projets Cargo de `bench/` sont hors du workspace (sauf `bench/shared`, membre du
  workspace depuis le lot `core-LT2`, que les étapes du workspace contrôlent) : aucune étape
  par défaut de `tools/check.sh` ne les voit. L'étape nommée `tools/check.sh bench` les
  contrôle (format, lints déclarés et appliqués, tests, licences) ; depuis `core-LT2`, elle
  appelle un outil écrit en Rust, la commande `dev.bench.check` depuis `core-LT3` (`docs/help/en/tools/workspace-tools.md`,
  « Check the benches »), qui a remplacé la fonction bash d'avant. Un membre d'un workspace
  de `bench/` (les 17 feuilles de `prep-commandes-compilation/leaves`) est contrôlé avec son
  workspace, pas une seconde fois seul. L'étape ne tourne jamais en CI : seule la machine
  de mesure a la bibliothèque de Trillion3D que lisent les boucles. Les avertissements y
  sont refusés dans le code du projet, pas dans ses dépendances par chemin hors du dépôt.
  Le format est contrôlé pour tous les projets. Un projet qui n'a pas son lien vers la
  bibliothèque de Trillion3D est dit « NOT VERIFIED » pour le reste ; tout autre échec à
  lire ses dépendances fait échouer l'étape.
- Le banc de temps de build se lance par la commande `dev.build_time.run_series`
  (`cargo xtask call dev.build_time.run_series --args '{…}'`) depuis `core-LT3`, par
  `cargo xtask build-time series` en `core-LT2` ; le script bash `bench/temps-de-build/measure.sh` de P0, qui le lançait
  avant, est retiré (`bench/temps-de-build/README.md`).

## Bancs prévus

Les noms sont ceux des briefs de chantier. Chaque design confirme ou ajuste.

| Banc | Chantier | Critère |
|------|:---:|---------|
| mesure du temps de build (outillage `xtask`) | P0 | C-1 |
| `demarrage` | P1 | Q-7 |
| `alloc-frame` | P1 | C-2 |
| `ecs-scaling` | P1 | C-4 |
| `scene-immobile-cpu` | P1 | C-5 |
| `pipelines-chargement` | P2 | C-3 |
| `scene-immobile-gpu` | P2 | C-5 |
| `pacing` | P2 | C-6 |
| `latence` | P2 | C-7 |
| `rendu-1m-instances` | P3, P3c | C-S1 |
| `scene-objets-dynamiques` | P3, P3c, P5 | CMP-1, C-10 ; C-11 en P3c |
| `scene-geometrie-massive` | P3, P3c, P10 | CMP-2, C-10 ; C-11 en P3c et P10 |
| `interface-au-repos` | P3b, P6b | C-5 |
| `interface-charge` | P3b, P6b | coût d'un changement local |
| `editeur-au-repos` | P3b, P8 | C-5 |
| `editeur-interface-locale` | P3b | coût d'un changement local, C-6, T-LAT-2 |
| `editeur-projets-en-onglets` | P3b | coût des projets ouverts dans des onglets |
| `editeur-vue-3d` | P3b, P8 | coût de l'éditeur sur la vue 3D |
| `image-complete` | P3c | coût GPU par passe |
| `chargement-niveau` | P4 | C-S2 |
| `cook-incremental` | P4 | durée de recook |
| `physique-scaling` | P5 | C-4 |
| `scene-traversee` | P4, P6 | CMP-3, C-10 ; C-11 en P6 |
| `animation-foule` | P6b | coût par personnage |
| `audio-latence` | P6b | retard événement → son |
| `iteration-code-de-jeu` | P7 | délai d'itération |
| `build-application` | P7 | durée de build, taille, démarrage |
| `reseau-serveur` | P9 | coût serveur, bande passante |
| `rendu-avance` | P10 | coût GPU par système |

## Les bancs `scene-*`

Chaque banc `scene-*` publie les images par seconde du moteur, et dit si le budget de C-10 est tenu
(DEC-069). L'écart de l'image à son image de référence (C-11) se mesure en P3c, P6 et P10 (DEC-074) ;
ailleurs, C-10 se lit avec le dernier C-11 mesuré. L'image de référence est un rendu hors temps
réel de la même scène (DEC-075). Aucune image interpolée ne compte.
Détail : `docs/regles/05-criteres-chiffres.md`.

Un **banc préparatoire** peut précéder un design, quand celui-ci doit choisir entre deux
bibliothèques ou vérifier une capacité de la plateforme : il ne contient aucune logique
du moteur (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte »).

Les bancs `scene-*` décrivent leur scène assez précisément pour qu'une autre personne la reconstruise à
l'identique : nombre d'objets, de triangles, de lumières, trajectoire de caméra, résolution, durée.
La fiche dit les fonctions que l'image rend, et celles qu'elle n'a pas encore (ni ombres, ni ciel, ni
post-traitement jusqu'à P3c).
