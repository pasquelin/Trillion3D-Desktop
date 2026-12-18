# mires — amendement 1, suite 3
Index : [mires.md](001-mires-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

### Demandes aux autres designs

Ce design ne modifie aucun autre design. Ce qu'il leur demande, à trancher par un amendement de chacun
(aucune demande ne retire une promesse, DEC-264) :

| Design | Demande |
|--------|---------|
| `ecs.md` | **les statistiques de nœud** (§3.9, tableau des nœuds, ligne « statistiques de nœud (lignes vues, blocs sautés) », en `WorkerLocal<u64>`), aujourd'hui sans commande, sans lot et absentes de `WorldStatus` : (1) les définir, par système et par pas : exécutions, blocs lus, blocs sautés sur leur marque, lignes lues, lignes écrites (marquées) ; (2) les rendre lisibles depuis un essai d'une autre crate (une lecture du monde par système) et par commande (`system.list` ou une commande à part) ; (3) sans coût quand personne ne les lit, aucune allocation ; (4) nommer le lot qui les livre (proposition : `ecs-L8`, qui porte déjà `system.list` et `world.status`). `mires-L1b` en dépend |
| `frame.md` | le compte des lignes publiées vers le rendu par pas, lisible depuis un essai d'une autre crate et dans `frame.status` (seulement si `mires-L1a` trouve que les voies de publication ne se lisent pas) ; confirmer que `lockstep` rend la sortie fonction pure du numéro d'image pour une mire ; que `bench/scene-immobile-cpu` joue le monde d'`idle-core`, en gardant ses cas S1 à S4 |
| `gpu.md` | des comptes de travail par portée et par image (soumissions, groupes, sommets, arguments indirects relus, octets copiés), lisibles comme `gpu.timing.get` ; que `bench/scene-immobile-gpu` joue le monde d'`idle-host`, en gardant ses cas ; le nombre de soumissions par file et le nombre de réveils du fil de veille (`t3dd-gpu-watch-<n>`), lisibles comme `gpu.queue.list`, pour `idle-host` en comptes (`mires-L5`, §13.3) ; nommer le lot qui les livre |
| `presentation.md` | (1) un **crochet d'essai** de marque `test` qui retarde de k images la lecture de la caméra (`test_scenes.mutant.latency_hold_images`), pour le défaut volontaire de `latency` ; (2) la lecture des marqueurs depuis un module du même processus, sans passer par une commande ; (3) que `bench/pacing` joue le monde de `cadence-under-load` sans charge, en gardant ses cas de C-6 ; (4) avec le plan : `presentation-L2` ne fusionne qu'avec `idle-host` vert, et les lots qui touchent le rythme ou la présentation après `presentation-L3` avec `cadence-under-load` verte ; (5) le nombre de réveils du fil de présentation, dans `present.status`, pour `idle-host` en comptes (`mires-L5`, §13.3), et nommer le lot qui le livre. Le plein écran est déjà servi par `window.set` (`mode`) : rien à demander |
| `render-graph.md` (P2, à écrire) | les comptes par passe ; couper et rallumer une passe par commande (l'isolement), sans compiler de pipeline (C-3) |
| `shaders-et-pipelines.md` (P2, à écrire) | un noyau de calcul de durée réglée, de marque `development`, pour la charge GPU de `cadence-under-load` après P3 |
| `renderer.md`, `upscaling.md` (P3, à écrire) | le **mode de référence** (échelle 1, N échantillons, aucune histoire, aucun cache, déterministe) ; chaque passe qui garde une histoire **déclare** ses images d'histoire, ses images pour suivre un mobile et ses images d'oubli ; le recensement d'une image ; nommer `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; la partie loin de l'origine en image (D12) dans le premier lot de mire d'image |
| `eclairage.md` (P3) | le banc de calibration de T-RND-28 prend FLIP dans `t3dd_test_scenes::measure` (un seul endroit) ; nommer `direct-light` et son lot |
| `niveaux-de-rendu.md` (P3) | les niveaux nommés listables par commande ; aucune mire ne se joue en `auto` |
| `interface-de-jeu.md` (P3b) | écrire deux courtes lignes de texte sur l'image d'un hôte de développement qui n'est pas l'éditeur, pour les deux phrases d'une mire en mode regarder |
| `editeur.md` | le panneau des mires (§9, « Dans l'éditeur ») : **le calibreur de l'amendement 1** (validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315)) ; la part éditeur de ses temps 0 à 4 (lot `calibreur-apercu`, ses commandes `preview.*` d'aujourd'hui et ses fichiers), à reprendre sous les noms et à la place que `editeur.md` donne à l'éditeur (accord du 2026-12-03) ; et, pour le temps 5 et la forme définitive : le sous-menu `Outils › Débogage`, l'onglet Calibreur et ses volets, un programme par mire, son image renvoyée par la surface partagée de T-EDI-1, aucun programme de mire qui survive à l'éditeur, la règle de A1.2 E (tout réglage du moteur changé en direct depuis la fenêtre Réglages, qui écrit aussitôt), la lecture des comptes hors de la boucle de l'éditeur (abonnement ou requête) et son essai d'allocation, d'où viennent les lignes du sous-menu sans programme lancé quand le calibreur est fermé, ses commandes et ses lots ; `editor-cadence` en plein écran et son lot ; que `bench/editeur-au-repos` et `bench/editeur-vue-3d` jouent le monde d'`editor-cadence` |
| `gpu.md` (amendement [`001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4`](amendements/001-les-huit-reponses-du-mainteneur-aux-questions-du-13-4.md)) | que l'exemple `p2-image-d-essai` accepte `--set nom=valeur` (`reglages.md` §3.12) et le chemin de son fichier de sortie, pour qu'une image d'essai ouverte dans le calibreur suive les réglages de la carte ; à relire à la fusion de `gpu-L3`, qui écrit l'exemple |
| `ombres.md`, `lumiere-indirecte.md`, `ciel-et-atmosphere.md`, `image-finale.md` (P3c) | nommer leurs mires du §3.7 et leurs lots ; `image-finale.md` : sa mesure de stabilité (O-18) se range dans `measure` |
| `peau-et-yeux.md`, `cheveux-et-tissu.md` (P3d) | nommer les mires des personnages (peau, yeux, cheveux, tissu) et leurs lots, sur ce contrat |
| `assets.md`, `io-et-streaming.md` (P4), `monde.md` (P6) | nommer `object-detail` (fabrication des niveaux) et `world-detail` ; compter les cellules voulues non arrivées ; pour la bascule, la recommandation d'une seule règle d'erreur projetée (Q-3 de l'étude), que la mire départage ; EX-13 de l'étude (construction de chaque niveau à partir des objets d'origine, clé par contenu) |
| `particules.md` (P6b), `terrain.md`, `vegetation.md` (P6c) | nommer les mires des particules, de l'eau, du terrain et de la végétation, et leurs lots, sur ce contrat |
| designs de P10 | nommer leurs mires (`texture-detail`, et les mires de P3c qu'ils étendent) |
| `core.md` | une clé du manifeste qui borne la marque d'un module (`development` ou `test` au plus) : `test_scenes`, et les crates de mires des familles, ne doivent jamais pouvoir être `all` |
| `workspace.md` | (1) l'étape nommée `mires` de `tools/check.sh`, jouée par la CI aux portes sur ses backends logiciels, et la commande `dev.*` derrière elle (proposée : `dev.test_scenes.check`) ; dire quel lot écrit la commande dans `xtask` et les lignes de `tools/check.sh` et de `.github/workflows/ci.yml` (proposé : `mires-L3`) ; (2) admettre dans `dev.crate_graph.check` qu'une crate de couche 5 de marque `development` dépende de `bench-runner` ; (3) à peser : les essais par mutation automatique (`cargo-mutants`, §8) comme contrôle de la force des essais du moteur, programme lancé à part |
| le plan (`005-table-des-lots.md`, `002-table-des-lots.md`, `ETAT.md`) | inscrire `mires-L1a`, `mires-L1b`, `mires-L2`, `mires-L3`, `mires-L4` dans `005-table-des-lots.md` (la place de l'optimisation du moteur déjà écrit, DEC-285 (1)), et `mires-L5`, `mires-L6`, `mires-L7` dans `002-table-des-lots.md`, dans l'ordre de DEC-266 et de DEC-285 (1) ; l'ordre de `presentation-L2` après `mires-L5` (ligne de `presentation.md` ci-dessus) |

**L'amendement de vocabulaire** (§13.1), demandé à `gpu.md`, à `presentation.md` et au plan. Lignes lues au
commit `7f9f744f` (d'autres agents modifient en ce moment `gpu.md` et `presentation.md` : les numéros sont à
relire à l'amendement). Remplacer « mire » par « image d'essai » (et « sa mire » par « son image
d'essai ») :

- `gpu.md` : lignes 2856, 5822, 6641, 6723, 6729 et 6730 ; dans les amendements déjà validés (lignes
  7334 et 7344), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit « image
  d'essai » ;
- `presentation.md` : lignes 3606, 3610 (« l'image de la mire » : « l'image d'essai »), 3872, 3875 (« la
  mire en bande panoramique » : « l'image d'essai en bande panoramique »), 4835, 4840 et 4879 ; et, pour
  le blanc de papier, lignes 80 et 2057 : « mire » devient « image de réglage » ; dans l'amendement déjà
  validé (ligne 5615), rien n'est réécrit : l'amendement ajoute une ligne qui dit que « mire » s'y lit
  « image d'essai » ;
- `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md` : lignes 37, 41, 43 (« `exemple-L1` (la fenêtre qui montre l'image d'essai) »)
  et 45 ; la ligne 49 d'alors, compte rendu de l'aperçu, a été retirée du plan le 2026-12-03 (décision du
  mainteneur, accord du 2026-12-03 ci-dessous) : rien n'y reste à remplacer ;
- `docs/specs/A-FAIRE-DANS-L-ORDRE.md` : les entrées neuves suivent le même mot ; les entrées passées et `decisions.md`
  restent telles quelles (ce sont des comptes rendus).

### Accord du 2026-12-03 — l'aperçu devient l'éditeur (décision du mainteneur, questionnaire du 2026-12-03)

> Écrit par l'architecte pour accorder ce design (en brouillon) à une décision du mainteneur ; aucun bloc
> « Validation » n'est touché. La décision, dans ses mots : « on le jete pas on a travailler dessus et il est
> en review logiquement on a remplacé l'etat apercu par l'editeur directement et sont design, fini le moteur et
> place les mires apres (au plus vite) du moins la base du moteur, on fera les modules ensuite step by step »,
> puis « et vire les spec de l'apercu vu qu'on a remplacé l'apercu directement par l'interface editor ». Elle
> est écrite au plan (`002-table-des-lots.md`, « L'éditeur » ; `P3b-premier-editeur.md`, « L'éditeur existe déjà » ;
> `plan-action.md` ; `ETAT.md`, entrée du 2026-12-03).

**Ce qui change.** `examples/p2-apercu` n'est plus un aperçu jetable, jamais fusionné et retiré à `exemple-L1` :
c'est l'éditeur du moteur, qui reçoit son design `editeur.md` et se fusionne par lots relus. Ce design en tire :

1. **§0, §1, §2 (`EX-15`), §3.11** : l'éditeur n'a pas de mire écrite ici parce que sa mire est
   `editor-cadence`, demandée à `editeur.md`, et non plus parce qu'il serait retiré ; le rejet de `EX-15`
   « pour l'aperçu provisoire » part (il ne tenait qu'à ce retrait) ; sa chute de cadence en plein écran reste
   un défaut ouvert de l'éditeur ; `editor-cadence` garde sa forme (la vue 3D qui tourne) et sa place (P3b, lot
   nommé par `editeur.md`).
2. **§9, « Dans l'éditeur »** : l'éditeur existe ; « il n'existe pas avant P3b » part ; ses temps 0 à 4 du
   calibreur vivent dans l'éditeur tel qu'il est.
3. **Amendement 1** : A1.13 est **tranchée** (l'éditeur reste ; les temps 3 et 4 existent, sans condition) ; la
   ligne « fin de l'aperçu » d'A1.3 part ; les temps 3 et 4 se jouent dans l'éditeur ; « l'aperçu » se lit
   « l'éditeur » dans A1.1 à A1.14 ; les commandes `preview.*` sont celles du code de l'éditeur aujourd'hui,
   `editeur.md` leur donne leurs noms ; ce que l'éditeur ouvre au terminal, à MCP et à UTCP n'est plus « dit, pas
   promis » : c'est la règle n°3, à tenir par `editeur.md` ; le point non vérifié « l'ordre réel d'`exemple-L1`
   et de `mires-L3` » part (il ne servait que la question tranchée) ; la demande à `editeur.md` reprend la part
   éditeur des temps 0 à 4.
4. **Rien d'autre n'est retiré** (DEC-264) : les mires, leurs lots, leurs essais, le temps 5 et ses
   dépendances (la surface partagée, P3b), les composants demandés et l'attente de la validation du mainteneur
   sur l'amendement 1 restent tels quels.

---

