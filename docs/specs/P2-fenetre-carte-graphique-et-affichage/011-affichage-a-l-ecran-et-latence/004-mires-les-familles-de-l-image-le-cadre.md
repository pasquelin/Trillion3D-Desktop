# mires — 3. Architecture … 3.15 Le panneau de mesures sur l'image (partie 2/2)
Index : [mires.md](001-mires-sommaire-et-validation.md)

### 3.7 Les familles de l'image : le cadre, le tableau complet

Chaque mire de l'image se **détaille dans le design de son système** (R7). Ce tableau fixe sa forme,
sa mesure, la source de son seuil, son chantier et le design qui nomme son lot.

| Mire | Scène (esquisse) | Ce qu'on mesure, par quoi | Seuil | Chantier, design qui nomme le lot | Se code contre elle |
|------|------------------|---------------------------|-------|-----------------------------------|---------------------|
| `motion-reprojection` | un mobile coloré traverse une pièce neutre à 0,25, 1, 4 et 16 fois la vitesse normale (de moins d'un pixel par image à plus que l'objet) ; la caméra tourne avec un pilier devant ; un saut de caméra que le moteur ne doit **pas** lire comme une coupure ; une vraie coupure | résidu de traînée (jumeau), mémoire d'une découverte à k images, retard de pose d'un objet transmis de la simulation à l'image, en images | résidu admis (R4) ; retard de pose : la valeur que [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) énonce (D mesuré) ; reste **à mesurer d'abord** | P3, [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) (lot de l'étage 1) | `upscale`, vecteurs de mouvement de `renderer` |
| `ghost-resolve`, `ghost-contact-shadow` | un objet porteur d'une signature (une teinte, une obscurité) glisse puis s'arrête dans une pièce sans couleur ; isolement : seule la passe jugée garde une histoire | résidu de traînée contre le jumeau, à plusieurs plafonds de cadence et avec la résolution qui varie en plein mouvement | résidu admis (R4) ; images pour suivre et images d'oubli : **déclarées par la passe** | P3 ([image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md)), P3c ([ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md)) | `upscale`, `shadows` |
| `ghost-indirect`, `ghost-shadow-cache`, `ghost-reflection`, `ghost-fog` | même forme, la signature portée au-delà des boîtes de l'objet (une teinte sur le sol, une ombre en cache, un reflet, un rayon dans le brouillard) | résidu contre le **monde frais**, sur les pixels où la vérité est lisse | résidu admis (R4) | P3c : [lumière indirecte](../../P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md), [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md), [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) ; P10 : [éclairage global](../../P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md), [ombres détaillées](../../P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md) | `indirect`, `shadows`, `sky`, puis `gi`, `virtual_shadows` |
| `ghost-street` | une voiture de blocs roule dans une rue au soleil, un bâtiment la met à l'ombre la moitié du chemin, un mur clair prend sa teinte ; **aucun isolement** | résidus de toutes les passes ensemble | les seuils des mires isolées, aucun nouveau | P3c, [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) | toute l'image |
| `direct-light` | une salle noire, des lumières de portée minuscule à énorme, rectangles, motifs, couleurs qui se mêlent au blanc ; quatre plaques du miroir au mat sous quatre sources de tailles diverses ; le **four** : sphères du miroir au mat dans une boîte aux murs lumineux | distance FLIP contre la valeur à la main (four) et contre le mode de référence ; énergie perdue ou créée ; forme d'un reflet de source jamais écrêtée ; comptes de la grille de lumières (L-CONTENU : travail ≤ a · lumières qui touchent la vue + b) | four : la sphère disparaît dans son mur à la tolérance de l'échantillonnage ; le reste **à mesurer d'abord** | P3, [éclairage](../../P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md) (T-RND-21, T-RND-28) | `lighting`, `material` |
| `indirect-light` | pièce blanche aux murs rouge et vert, colonne qui glisse ; panneaux colorés au soleil ; pièces scellées (murs plus minces qu'une cellule, porte entrouverte, pièce éclairée par une perle) ; couloir en S à deux rebonds ; grand mur blanc sous lumière faible | teinte d'un pixel contre la valeur à la main (facteur de forme × albédo × lumière) puis contre le tracé de chemins ; fuite dans la pièce noire ; retard de la teinte qui suit un mobile, en images ; bruit sur le mur blanc (part qui scintille) | teinte : tolérance de la valeur à la main ; fuite : 0 au-dessus du plancher A/A ; retard : celui que la passe déclare (EGI-R14) ; le reste à mesurer | P3c, [lumière indirecte](../../P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md) ; P10, [éclairage global](../../P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md) | `indirect`, puis `gi` |
| `reflections` | un hall fermé : ce qui sort de l'écran (colonnes, anneaux), ce qui est caché derrière un pilier mais visible dans un miroir, le dessous jamais vu d'un bloc, bandes de métal de rugosité 0 à 1, miroir face à miroir, réflecteurs courbes, lointain | distance FLIP contre le tracé de chemins ; un reflet présent quand son objet est hors de l'écran ; élargissement avec la rugosité et la distance | à mesurer d'abord ; « présent hors écran » : une loi (un masque qui doit être non vide) | P3c, [lumière indirecte](../../P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md) ; P10, [éclairage global](../../P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md) | `indirect`, `gi` |
| `shadows` | une cour d'un kilomètre sous un soleil à 10° : fils, grillages, tiges de 2 cm à 2 mm, feuilles ; contacts au pied de colonnes ; terminateur, acné, ombres détachées ; mobiles sur sol immobile ; pénombre d'une lumière rectangle ; charge de 4 à 48 lumières qui projettent | distance FLIP contre le tracé de chemins sur un masque ; trous et tirets (comptes de pixels) ; pages redessinées par image (L-REPOS sur le sol immobile, L-CONTENU : pages ≤ a · pages traversées par les mobiles + b) | à mesurer d'abord ; pages : les lois | P3c, [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) ; P10, [ombres détaillées](../../P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md) | `shadows`, `virtual_shadows` |
| `object-detail` | une avenue de 31 arrêts de 2 m à 5 km portant les mêmes objets ; une nappe ondulée et une sphère de bruit (fissures) ; un nœud qui tourne et dont la caméra s'approche et s'éloigne (sauts) ; arêtes vives à deux matières (coutures) ; arbre de feuilles libres, brindilles, parois de 1 cm (minces) ; une sphère posée en 8 000 instances ; le niveau choisi loin, **gelé**, regardé de près | saut d'un niveau (§3.4.3) ; trous (pixels du fond vus à travers une surface fermée) ; couverture de ce qui est mince ; allers-retours d'un niveau à l'autre sur une caméra immobile (SCN-R10) ; comptes de groupes et de triangles ; le gel : l'objet gelé doit **paraître grossier** de près (la preuve que le gel marche) | trous : 0 ; allers-retours sur caméra immobile : 0 ; saut : à mesurer d'abord | P3, [renderer](../../P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md) ; P4, [registre et cuisson](../../P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md) (fabrication des niveaux) ; P10, [géométrie à détail infini](../../P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md) | `renderer`, `geometry`, `cook`, puis `virtual_geometry` |
| `world-detail` | un quartier de plusieurs kilomètres, chaque cellule d'une couleur forte (une cellule manquante ou un mauvais remplaçant se voit), coutures qui traversent les bordures, intérieurs éclairés derrière des fenêtres, choses fines qu'un remplaçant perd d'abord, une conduite rapide ; une carte de réglage au fond (barres, étoile) | saut à la bascule (même mesure que `object-detail`), cellules voulues non arrivées (compte), fuite de lumière par un intérieur fusionné, temps jusqu'à la première image complète, images d'attente pendant la conduite (aucun gel : WLD-R3) | trous à la bascule : 0 ; cellules en retard : un compte publié, son seuil à mesurer ; gel : la règle de C-6 tenue pendant la conduite | P6, [monde ouvert](../../P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md) ; P4, [chargement](../../P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md) | `world`, `streaming` |
| `texture-detail` | un sol et des murs à textures très fines vus de près puis de loin, une caméra qui file | pages floues en images après l'arrivée d'une vue (VTX-R6), balayages (comptes, VTX-R2), scintillement du choix de niveau (VTX-R13) | L-REPOS ; le reste à mesurer | P10, [textures virtuelles](../../P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md) | `virtual_texture` |
| `fine-detail-flicker` | un mur de cartes d'essai plus fines qu'un pixel : étoile de secteurs, plaque de zone, barres dont le pas diminue, fils, perles brillantes sous un spot ; une voie de lignes à angle rasant (moiré) ; panoramique lent ; une coupure de caméra | part qui scintille au-dessus de n niveaux sur une vue immobile ; faux anneaux et franges contre le mode de référence ; ce qui revient juste après la coupure | à mesurer d'abord | P3, [image temporelle](../../P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md) ; P3c, [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) | `upscale`, `final_image` |
| `transparency` | piles de vitres, surfaces qui se croisent, verre dépoli, ombres colorées, une chose dans une autre | distance FLIP contre le mode de référence ; ordre juste par pixel | à mesurer d'abord | P3c, [ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md) | `final_image` |

Ce tableau répond à la demande du mainteneur (« le mouvement, la lumière directe et indirecte, le
ghosting, les reflets, les ombres… bref tout », « LOD - HLOD - lumière indirecte ») ; les mires des
domaines qui n'y sont pas encore s'écrivent par les designs de leur chantier, sur ce contrat (demandes
au §15) : l'eau, le terrain et la végétation par [terrain et végétation](../../P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md) et [terrain et végétation](../../P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md) (P6c) ; les particules
par [particules](../../P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md) (P6b) ; les personnages par [personnages](../../P3-rendu-3d-editeur-et-personnages/000-presentation-du-chantier/004-chantier-personnages.md) et [cheveux et poils](../../P6-monde-animation-audio-terrain-foules-film/371-cheveux-et-poils/003-cheveux-et-poils-sommaire-et-validation.md) (P3d).

### 3.8 Comment elles se lancent

- **Par commande, partout** (règle n°3) : le module `test_scenes` inscrit ses commandes au registre ;
  elles se jouent depuis le terminal (`t3dd`), par MCP et par UTCP, comme toute commande (§9).
- **Deux modes, un seul monde** (EX-2) : `test_scenes.show` (regarder : la mire en boucle, joue le
  mouvement, tient l'arrêt un temps réglé, recommence ; les deux phrases affichées sur l'image quand le
  moteur sait y écrire du texte (exigence E-UI-1, [009](009-mires-exigences-aux-autres-specs.md)), au journal et dans le titre de la fenêtre avant ;
  charges, vitesse, isolement et passes se changent par commande) ; `test_scenes.run` (juger : une
  partie, son verdict, son rapport). `show` ne rend jamais de verdict (R1).
- **Une à la fois** : une partie qui chronomètre prend le verrou de la machine de `bench/shared`
  (`t3dd-bench.flock`) ; une partie de comptes ou d'images sur la machine de mesure le prend aussi (elle
  charge la carte) ; refus nommé `test_scenes.machine_locked` si un banc tient le verrou.
- **En série** : la commande **`test_scenes.batch.run`** (§9) joue une liste de mires dans l'hôte
  `t3dd-test-scenes`, **un processus neuf par mire** (le même programme, lancé pour une seule mire, lu
  par son lien : un plantage ne coûte qu'une mire, D11), dans l'ordre donné, **une d'abord puis au plus
  `test_scenes.batch.max`**, et **s'arrête à la première rouge** (sauf `keep_going`) ; chaque mire
  répétée `test_scenes.repeat` fois, la médiane retenue, une partie lente (au-delà de
  `test_scenes.slow_run_factor_permille` de la médiane) rejouée au plus `test_scenes.slow_run.replays`
  fois, puis nommée. `test_scenes.stop` arrête la série ; `test_scenes.status` dit où elle en est.
  **`bench/mires` n'est qu'un lanceur de `test_scenes.batch.run`** sur la machine de mesure (§3.3).
- **L'hôte et l'éditeur** : `t3dd-test-scenes --show <mire>` (et `--mutant <nom>`) ouvre une mire en mode
  regarder au démarrage ; `test_scenes.show {mutant}` montre le défaut volontaire, sans verdict (R1) ;
  `test_scenes.readings` rend les comptes lus, sans seuil. Lancé par l'éditeur, l'hôte s'arrête seul quand
  le lien de l'éditeur se ferme (§3.14).
- **Au contrôle** : une étape nommée `mires` de `tools/check.sh` joue les preuves de comptes et
  d'images sur le backend de référence et, sur une machine qui a une carte, sur son backend natif
  (Metal sur la machine de mesure du moment) ; la CI la joue aux portes, sur ses backends logiciels
  (lavapipe, WARP, le backend de référence). Derrière l'étape, une commande `dev.*` (nom demandé à
  [workspace](../../P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md), proposé : `dev.test_scenes.check`), qui appelle `test_scenes.batch.run` sur les mires
  de comptes et d'images. Elle ne tourne que nommée (comme `bench`), et l'agent qui conduit la nomme pour
  tout lot qui touche un système jugé (R7). Demande à [workspace](../../P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md) ([009](009-mires-exigences-aux-autres-specs.md)).

### 3.9 Où elles vivent

| Chemin | Ce qu'il porte | Couche, sorte |
|--------|----------------|---------------|
| `crates/t3dd_test_scenes/` | le contrat (§3.2), le catalogue, le module `test_scenes` (commandes, réglages, résultats, seuils), les mesures (`measure` : comptes, FLIP, résidu, scintillement, saut, ancre, recensement, intervalles d'affichage), les mondes de la famille de l'optimisation, le programme hôte `crates/t3dd_test_scenes/src/bin/t3dd-test-scenes.rs` (la façade, les modules du cœur, `test_scenes`, fenêtre ou sans fenêtre) | couche 5 (outils) ; module au choix, `default-only-in = "development"` ; sa ligne de `tools/crates.tsv` (chantier P1, couche 5, ce design) est écrite par l'agent qui conduit à la validation, et `docs/regles/16-decoupage-en-crates.md` est refait par `dev.crate_map.generate` |
| `crates/t3dd_test_scenes/thresholds/<mire>/<chemin>.ron` | les seuils et les ancres, un fichier par chemin (backend, niveau, régime) | données relues ; jamais écrites par une partie rouge |
| `bench/mires/` | le banc qui joue les mires sur la machine de mesure (`bench-runner` de `bench/shared` : verrou, machine calme, un seul JSON) ; sa fiche selon `docs/regles/gabarits/banc.md` | hors du workspace, comme les autres bancs |
| les crates de mires des familles de l'image (une par famille, ou par groupe de familles qui jugent les mêmes systèmes ; exemples de noms : `t3dd_test_scenes_motion`, `t3dd_test_scenes_lighting`, `t3dd_test_scenes_world`) | les mondes et les preuves des mires de la famille, sur le contrat de `t3dd_test_scenes` | créées par la spec du chantier qui écrit la première mire de la famille, par une ligne neuve de `tools/crates.tsv`. **Règle** : une crate de mires ne dépend que des crates des systèmes qu'elle juge, jamais de tout le rendu ; une crate unique, ou une crate « image » qui couvrirait P3 et P3c, dépendrait de presque tout le rendu et se reconstruirait à chaque changement de chacun (D14). Comme `t3dd_test_scenes`, ce sont des modules de marque `development` (au plus `test`) : **jamais une dépendance d'un hôte livré** (DEC-101, §3.9 « Module au choix ») |

**Rien dans `bench/shared` n'est refait** : `bench/mires` s'en sert (verrou, conditions, bruit de DEC-103,
résultat). Le module `measure` n'en duplique rien : il mesure des images et des comptes, que
`bench/shared` ne mesure pas.

**Module au choix (DEC-101).** `test_scenes` est un module que le projet ne prend pas : il n'est pas
actif par défaut dans un nouveau projet ; il ne sert que les hôtes de développement (`t3dd-test-scenes`,
l'éditeur) ; sa marque est `development` par défaut, `test` au plus, pour mesurer sur un appareil cible
(un téléphone, une console) avec une sortie « test » ; **jamais `all`**, donc jamais dans une sortie
« production » (demande à [core](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md) : une clé qui borne la marque d'un module, [009](009-mires-exigences-aux-autres-specs.md)). Non pris, ses
commandes et réglages n'existent pas ; aucun composant d'un jeu ne le nomme. Pris mais éteint, il ne
coûte rien : aucun fil, aucune allocation, aucun système inscrit (essai `test_scenes_off_costs_nothing`).

### 3.10 Le rapport d'une partie

**Première ligne**, toujours, dans cet ordre : machine (modèle, processeur, carte graphique) · système et
version · écran (modèle, définition native, cadence lue, fréquence variable) · **plein écran : oui ou
non** · définition de rendu et de sortie · niveau de qualité (ou « sans objet ») · backend et chemin ·
horloge · profil de build (release, sans instrumentation, DEC-094) · les valeurs lues sur la machine (nombre de
workers, taille du monde au repos, mémoire permise) · commande exacte · commit · date.

Puis, par mire : verdict (vert, rouge, refusé et pourquoi) ; chaque mesure avec sa valeur, son seuil et
sa source, son plancher A/A, son écart entre parties ; les mutants joués et leur résultat ; « machine pas
au repos » s'il y a lieu. Le JSON suit le format de `bench/shared` ; le résultat d'une partie hors banc
se lit par `test_scenes.result.get`.

**Ce qui s'efface (DEC-131).** Une partie verte ne garde que ses nombres (le JSON). Une partie rouge garde
ses images fautives (la vérité, l'image jugée, la carte d'écart) sous `bench/resultats/brut/mires/`
(ignoré par git), le temps d'écrire le rapport ; `test_scenes.result.clear` les retire ensuite, et
l'agent qui conduit le fait à la fin de l'étape, sans attendre personne (la commande est `persist`,
accordée sans confirmation au lien local, §9). **Rien ne part sans copie** ([commandes, §3.4.1](../../P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)). Le JSON et les images vont dans la réserve commune, qui garde `persist.backups_kept` versions
**par chemin**. Pour que cette réserve reste bornée (DEC-131), le JSON et les images d'une partie
s'écrivent à un chemin stable par mire et par chemin de rendu (`<test_scenes.output_dir>/<mire>/<chemin>/`,
sous des noms de fichier fixes), que la partie suivante de la même mire et du même chemin remplace (une
partie verte y retire, par `remove_files`, les images qu'une rouge d'avant y a laissées) : un
résultat remplacé par une nouvelle mesure s'efface ainsi, sa version d'avant gardée dans la réserve
bornée ; le JSON d'une série (`test_scenes.batch.run`) a de même un chemin stable
(`<test_scenes.output_dir>/batch.json`). L'essai à blanc de la commande liste ce qui part et sa taille.

### 3.11 L'éditeur : sa mire vient avec sa spec

L'ancien aperçu est devenu l'éditeur du moteur le 2026-12-03 (décision du mainteneur, §3.14). Il vit dans
`crates/t3dd_editor`, a sa spec ([éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md),
validée le 2026-12-05, DEC-289) et se fusionne par lots relus. Cette spec ne lui écrit pas de mire à part :
sa mire est `editor-cadence` (§3.5), qui juge l'éditeur en plein écran, la vue 3D qui tourne ; son lot est
le pas 3b de la spec de l'éditeur (`editeur-cadence`), qui attend `mires-L6`. Sa chute de cadence en plein
écran (relevée le 2026-12-02) **reste un défaut ouvert de l'éditeur**, mesuré en plein écran à la
définition lue de l'écran où il tourne, et corrigé dans l'éditeur (DEC-080). Ce que cette spec en garde :
**la règle du plein écran** devient celle de toute mire qui chronomètre (R5, §3.6). Le calibreur de mires
de l'éditeur est au §3.14.

### 3.12 Très petite et très grosse machine (DEC-105, DEC-141)

Rien n'est supposé : la définition et la cadence de l'écran, le nombre de workers, les backends présents
se **lisent**. Sur une très petite machine (deux cœurs, un écran à 60 Hz, une carte intégrée), les
preuves de comptes donnent les **mêmes** verdicts (un compte ne dépend pas de la vitesse) ; les mires qui
chronomètrent publient leurs chiffres pour cette machine seulement (DEC-148). Sur une très grosse (beaucoup
de cœurs, écran à 240 ou 480 Hz, plusieurs cartes), `scale-core` balaie les workers de 1 au nombre que
l'ordonnanceur donne à l'image, `cadence-under-load` suit la cadence lue (480 Hz compris), et une mire à
deux cartes reste **bloquée et dite** tant qu'aucune machine n'en a (B-GPU-10).

### 3.13 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| heure d'affichage réelle ([présentation](011-presentation-sommaire-et-validation.md) §3.14) | statistiques de DXGI | `present_timing` ; sinon fin de l'attente de présentation, dite estimée | heure de présentation du drawable | kit, non vérifié | — | heure estimée, drapeau, part publiée ; partie refusée au-delà de la part admise | Metal : à mesurer ici ; ailleurs conçu sans être mesuré |
| plein écran à la définition native | winit | winit (X11, Wayland), Android plein écran par l'activité | winit (AppKit) ; iOS toujours plein écran | kit | — | fenêtre à la taille de l'écran, dite « plein écran : non » | conçu ; à vérifier au lot `mires-L6` |
| relecture d'image sans attente | anneau de lecture de [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) | idem | idem | idem | backend de référence | — | conçu sans être mesuré |
| preuves sur backend logiciel | WARP (CI) | lavapipe (CI) | — | — | backend de référence (partout) | — | à vérifier en CI à la première porte |
| mémoire de la carte par catégorie (`gpu-memory`) | octets pris comptés par le moteur ; usage de l'API par `QueryVideoMemoryInfo` | idem ; usage par `VK_EXT_memory_budget` quand il existe | idem ; usage par la taille allouée de l'appareil | kit, non vérifié | backend de référence (CI) | sans usage de l'API : la mire ne juge que les octets que le moteur prend, et le dit | conçu ; jugé en CI dès `mires-L8` |
| temps GPU par portée | horodatages de [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) (`gpu.timing.get`) | idem | idem | idem | — | sans temps GPU : la mire le dit et ne juge que l'heure d'affichage | conçu |

### 3.15 Le panneau de mesures sur l'image (module `debug_panel`)

**Choix du mainteneur (2026-12-22), ses mots** :

- « il faut mettre le FPS et la ram sur les mire de test que je vois comment ca tourne il faut des information » ;
- « je veux la voir par defaut sur les mire fait un module de debug meme simple pour le moment mais il sera améliorer par la suite ».

**La place.** Le panneau est un module au choix du projet (DEC-101), dans sa crate `t3dd_debug_panel`, couche 2. Il lit les
sorties de `present`, dépose deux passes dans le graphe de rendu (`debug_panel_send` envoie les pixels dans un tampon, `debug_panel` copie ce
tampon sur l'image) et lit la mémoire de la carte : ces crates sont en couche 2 ou
moins. Il ne va pas dans `present`, qu'un jeu livré garde. Marque par défaut `development` (R8) : il est absent d'une sortie
« test » ou « production ». `examples/p2-fenetre` et `examples/p3-premiere-scene` le prennent avec l'option `t3dd-development`.
`examples/p2-image-d-essai` ne le prend pas : cet exemple n'emploie pas le module `present`, il présente par son propre fil.

**Ce qu'il montre**, en haut à gauche de chaque fenêtre, lettres claires sur fond sombre opaque. Le panneau s'écrit dans
le format de la sortie : `Bgra8Unorm`, `Rgba8Unorm`, ou `Rgba16Float` pour une grande plage de lumière. Ses couleurs passent
dans les primaires, la courbe et le blanc de page que la sortie dit (`OutputShared::light`, précision du 2026-12-28, demande 219).
Aucune sortie à grande plage de lumière n'existe encore : `light` dit pour toutes la plage ordinaire. Une sortie d'un autre
format n'a pas de panneau : le module le dit une fois par fenêtre et par format, dans son canal du journal. Les lignes :

| Ligne | Sens | Source |
|-------|------|--------|
| `FPS` | images montrées par seconde, sur `debug_panel.window_ms` ; puis la cadence de l'écran ; `SCREEN` quand les images la suivent (3 % près) : l'écran limite, pas le moteur ; sans écran qui dit sa cadence, celle-ci est absente | heures d'affichage de la surface (`presented_times`) ; à défaut, heures de remise des images au système |
| `FRAME` | temps moyen entre deux images montrées | idem |
| `WORST` | temps le plus long entre deux images montrées | idem |
| `CPU` | temps moyen de travail du processeur par image, de son départ à sa remise à la carte ; ce n'est pas la charge du processeur | `ImageReport`, heure de l'avis « image soumise » |
| `CPU WAIT` | temps moyen d'attente ensuite, jusqu'au retour de l'image dans la boucle (demande 285) | idem |
| `GPU` | temps moyen de la carte par image | `ImageReport.gpu_ns` |
| `CPU RAM` | mémoire vive que le système tient en place pour le programme, sans celle de la carte. Le moniteur du système additionne les deux ; ce total demande un appel du noyau sans voie sûre, il n'est donc pas lu | `t3dd_alloc::resident_bytes` |
| `GPU MEMORY` | mémoire de la carte employée par le programme ; si le système ne la dit pas, celle que le moteur a prise | `GpuDevice::memory_status` |
| `IMAGE` | taille de l'image, en pixels | sortie de la fenêtre |

Un chiffre non mesuré s'écrit `--`, jamais zéro. Une ligne de plus demande un champ et une entrée de la table `LINES`
(`src/lines.rs`).

**Le calcul.** Les images par seconde sont un nombre d'images divisé par un temps, jamais une moyenne de cadences : une moyenne
de cadences cache les images lentes. La pire image est la plus longue de la fenêtre de mesure. Le temps compté est celui de
l'affichage, pas celui de la demande. Vérifié le 2026-12-22 :

- PresentMon sépare « FPS-Display » (images affichées) de « FPS-Presents » (demandes), et `MsBetweenDisplayChange` de
  `MsBetweenPresents` : <https://github.com/GameTechDev/PresentMon/blob/main/IntelPresentMon/metrics.csv>,
  <https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md> ;
- MangoHud calcule sa moyenne par `1000 / (somme des temps / nombre)`, et ses centiles sur les temps triés (dépôt
  <https://github.com/flightlessmango/MangoHud>, calcul des cadences).

Le panneau montre la pire image, pas un centile : sur une seconde, un centile de 1 % porte sur une image ou moins à 60 images
par seconde.

**Les deux sources du temps.** Le panneau compte les heures d'affichage quand le système les dit. Sinon, il compte les heures où
chaque image est remise au système et acceptée. `debug_panel.status` dit laquelle sert (`by_display`). Un système peut ne donner
aucune heure d'affichage ; c'est arrivé sous Metal. La seconde source sert alors. Elle ne voit pas une image acceptée puis
remplacée avant son affichage. Sans elle, le fil du panneau dormait sans fin, tous les chiffres à `--`.
Essai `images_without_a_display_time_give_a_rate`. Deux constantes bornent ce calcul :

- `UNTOLD_MOST` (`meter.rs`) : après 16 images remises sans heure d'affichage, les heures d'affichage d'avant ne servent plus ;
- `NOTES` (`t3dd_present`, `events.rs`) : la sortie garde 4 096 notes pour le panneau. Au-delà, il apprend qu'il en manque, et le
  temps qui passe par ce trou ne compte pas.

**Le repos.** Une fenêtre sans nouveauté ne dessine pas. Le temps qui la sépare de l'image suivante n'est pas une lenteur. Il sort
du calcul si deux conditions tiennent : la boucle a refusé une image faute de nouveauté (ou la fenêtre était cachée), et ce temps
passe `debug_panel.rest_gap_ms`. Sans refus, il compte, même long : c'est un vrai blocage. Qui peint la fenêtre peut dire lui-même
ce qui précède son image (`Lead`, demande 287) : un travail compte alors en entier ; un repos ne compte pas, même court. Au repos, le panneau garde ses derniers
chiffres et ne demande aucune image, pas même pour le dire. Une image isolée après un repos ne les change pas : elle ne donne
aucun temps. L'aide le dit. Avant la première cadence, la dernière ligne dit ce qu'elle attend : `FPS: MEASURED IN MOVEMENT`.
C'est vrai d'une fenêtre immobile et d'une fenêtre qui vient de s'ouvrir. Elle s'efface à la première cadence.

**Le coût.** Le fil `t3dd-debug-panel` fait hors de l'image la mémoire lue au système, le calcul et l'écriture des lettres.
L'image paie la copie d'un petit tampon de la carte vers la fenêtre, sans shader. Après chaque nouveau chiffre, quelques images
y envoient d'abord les pixels, par leur propre région de l'anneau d'envoi : une image perdue n'a rien envoyé, donc l'envoi se
refait jusqu'à une image présentée. Si la région n'a plus de place, l'image part sans les pixels neufs, jamais perdue : le fil les
donne de nouveau à la mise à jour suivante, et l'anneau grandit.
Un rectangle vide peut se voir tant que le panneau n'a pas lu qu'une image qui a envoyé des pixels est présentée. Jusque-là,
chaque envoi refusé remplit le tampon de zéros, même si une image d'avant l'avait rempli. Il s'efface au prochain envoi réussi.
La copie ne montre donc jamais un tampon jamais écrit. Au repos, le fil dort sans délai ; l'heure de l'image suivante le réveille. Le panneau demande
une image quand il apparaît, quand la sortie est refaite et après un envoi refusé, jamais pour un chiffre.
Il en demande une aussi quand un réglage du panneau change, ou quand la liste des fenêtres change. Caché : ni fil, ni passe, ni tampon, ni note.

**Le fil ne soumet rien à la carte.** Il l'a fait d'abord, sur la file principale. Constat, sans chiffre publié : sur une machine
chargée, le système interrompait ce fil au milieu de son envoi, et la file restait tenue. Des présentations de suite étaient
refusées par `gpu.queue_busy`, puis la sortie redémarrait.

**Ce qui reste sans panneau** : la texture d'une vue, donc `gpu.texture.export` d'une vue et les essais scellés. Le panneau est
posé sur la sortie de la fenêtre seulement.

**Montrer, cacher** : le réglage `debug_panel.visible`, et la commande `debug_panel.visibility.set`, qui tient jusqu'au prochain changement du
réglage. `debug_panel.status` rend les mêmes chiffres. Aide : `docs/help/en/tools/debug-panel.md`.

**Mesurer sans dessiner** : un programme qui a sa propre interface prend la variante `MEASURING`. Elle fait les mêmes mesures et ne
dessine rien. L'éditeur la prend, et montre ces chiffres avec ses composants (spec 360).

**Précision (dans l'éditeur, lot `editeur-vue-finitions`).** Le panneau se pose dans la vue 3D, en haut à droite, et
non au coin de la fenêtre. La spec 359 dit sa place, sa ligne de menu et pourquoi il ne laisse aucun reste.

---
