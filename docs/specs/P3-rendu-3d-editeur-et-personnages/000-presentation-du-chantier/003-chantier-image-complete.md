# P3c — Image complète

| | |
|---|---|
| **But** | Ce qui manque à l'image de P3 pour être complète : les ombres, la lumière indirecte, l'occlusion ambiante et les reflets sans rayons matériels, le ciel et l'atmosphère, la transparence, et la chaîne qui va de la surface éclairée à l'image affichée. |
| **Spec d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` — **à écrire** au début du chantier ; à connaître : `renderer-shading-et-eclairage.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`, `upscaling-temporel.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` (pour ce que fait l'app de référence de la lumière indirecte) |
| **Étude d'entrée** | `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md` (état de l'art, sur le web : lumière indirecte avec et sans rayons, reflets, occlusion, précalcul, débruitage, capacités du M2 Max, ciel et atmosphère ; DEC-138) — **à écrire**, avant P2 ; elle dit ce que ce chantier doit prévoir |
| **Référence Trillion3D** | `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md` (passes d'une frame, ombres, post-traitement, journal des difficultés), `trillion3d-niveaux-de-rendu.md` |
| **Designs à produire** | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P3b validé ; s'appuie sur P2 (render graph, pipelines) et P3 (renderer, éclairage, upscaling, niveaux de rendu) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | toutes les lumières portent une ombre à coût plafonné, atlas à cache, soleil mobile, visibilité en trois segments (T-RND-29 à T-RND-31, T-RND-34, T-RND-35, T-RND-38, T-RND-40, DEC-160) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` | réseau d'agrandissement et son entraînement, chaîne finale, flou, profondeur de champ, grain, éclats (T-RND-42, T-RND-46 à T-RND-48, DEC-163, DEC-165) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | transparence sans ordre à voxels adaptatifs, vernis d'eau, décalques, brouillard local (T-RND-17, T-RND-26, T-RND-27) ; les matières de personnages passent à P3d |
| `etude-gpu-shaders.md` | structures d'accélération comme ressource du graphe (T-GPU-17) |
| `etude-affichage-latence.md` | sortie HDR par profil (T-LAT-12) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | transparence, tirage de lumières et agrandissement : règles « à ne pas faire » (T-NON-5, T-NON-6) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | vecteurs de mouvement par os et passes de skinning dans l'image finale (T-ANI-11) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | accumulation (obturateur, ouverture), gestion des couleurs et HDR, incrustation en direct, unités photométriques et profils IES (T-FILM-2, T-FILM-5, T-FILM-10, T-PV-9, T-CAO-9 ; DEC-182) |
| `etude-monde-ouvert.md` | précision des matrices en double pour la reprojection temporelle, ombres lointaines relatives à la caméra, vernis d'humidité par cellule, météo déterministe (T-MON-2, T-MON-13) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | transparence sans ordre avec WBOIT prêt et brevet d'Activision lu par le conseil avant tout, masque de réactivité et vecteurs de mouvement des effets, champ de distance et carte du dessus pour la collision, ombre portée des effets par les froxels (T-EFX-4, T-EFX-6, T-EFX-7, T-EFX-8 ; DEC-199) |

## Pourquoi ce chantier

Décision du mainteneur (DEC-065). La relecture du 2026-11-16 a constaté qu'aucune spec
et aucun design ne couvraient les ombres classiques, le ciel et l'atmosphère, le
post-traitement ni la transparence : les ombres n'arrivaient qu'en P10, sous leur forme
virtuelle, et le reste nulle part. Le mainteneur a choisi un chantier dédié, placé
**après** le premier éditeur : jusqu'ici, la vue 3D de l'éditeur et les scènes de
comparaison tournent sans ombres ni ciel.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | Ombres des lumières directionnelles, des projecteurs et des lumières ponctuelles ; découpage en distance ; mise en cache de ce qui n'a pas changé ; filtrage ; ombres de contact ; raccord prévu avec les ombres virtuelles de P10 | `t3dd_shadows` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` | Premier niveau de lumière indirecte dynamique, sans rayons matériels : sondes et passes à l'écran, rebonds, occlusion ambiante, reflets ; éclairage précalculé en option pour les appareils modestes et le web ; ce qui est recalculé quand un objet bouge et ce qui ne l'est pas ; raccord prévu avec le niveau à rayons de P10 | `t3dd_indirect` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` | Moteur de ciel : atmosphère physique à diffusion multiple, perspective aérienne, nuages volumiques, heure du jour, soleil, lune et étoiles, brouillard de hauteur et volumique, et ce que l'étude retient (météo, précipitations) ; leur contribution à l'éclairage ; ce qui est recalculé quand le soleil bouge et ce qui ne l'est pas | `t3dd_sky` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` | Surfaces transparentes (ordre, éclairage, interaction avec le visibility buffer et l'upscaler), exposition, tonemapping, bloom, effets d'image en option ; composition de l'image affichée | `t3dd_final_image` |

Les quatre designs sont largement indépendants (`docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` lit ce que produisent `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` : il dit ce qu'il en attend) et peuvent être rédigés en parallèle. Le
découpage en crates est provisoire (DEC-015) : chaque design peut l'amender, et dit si
une part de son système vit dans une crate de P3 par amendement validé du design
concerné.

## La lumière indirecte, chemin principal de la machine de référence (DEC-138)

Le GPU de la machine de référence n'a pas d'unité dédiée aux rayons : Apple ne l'a ajoutée
qu'à partir du M3. La lumière indirecte, l'occlusion ambiante et les reflets ne peuvent donc
pas attendre les rayons matériels de P10. `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` conçoit dès P3c un niveau
dynamique **sans rayons matériels** : c'est le **chemin principal** sur la machine de
référence et sur tout appareil sans unité de rayons. P10 garde le niveau supérieur (rayons,
rééchantillonnage, débruitage) **par-dessus** et dit ce qu'il ajoute ou remplace
(`docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`). Un éclairage précalculé reste une option pour les appareils
modestes et pour le web.

Le design doit établir : la représentation de la lumière indirecte et ce qu'elle coûte
quand rien ne bouge (D16 : rien ; une scène et un soleil immobiles ne relancent aucun
calcul) ; la stabilité près des objets mobiles (traînées, scintillement) ; les rebonds et
leur coût ; les reflets et leurs replis ; une valeur de chaque réglage par niveau de rendu
(T-REG-2) ; ce qu'il laisse à P10. C-11 se mesure ainsi dès P3c face à l'image complète
de l'app de référence, sa lumière indirecte comprise.

## Le moteur de ciel (DEC-138, point 3)

`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` vise **au moins tout ce que fait Trillion3D** (études
`trillion3d-niveaux-de-rendu.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md`), en **plus
puissant et moins cher**. Il propose des **options de réalisme poussé**, chacune un réglage
par niveau de rendu (T-REG-2) : diffusion multiple, perspective aérienne, nuages
volumiques, heure du jour et position du soleil, lune et étoiles, brouillard de hauteur et
volumique, météo et précipitations si l'étude les retient. Rien n'est recalculé quand le
ciel ne change pas (D16). Le design dit par quelle mesure il fait mieux : coût par passe, à
réalisme égal, face à l'app de référence et au moteur web.

## La spec à écrire

Première étape du chantier, par un agent lecteur-spec : `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/001-etude-reference.md`,
selon le gabarit. Elle peut être scindée si le périmètre est trop large pour une lecture.
Modules à lire : voir `docs/regles/17-carte-de-lecture-de-l-app-de-reference.md`. Lancer de l'app de référence est permis pour
observer un comportement visible (DEC-068).

Ce qu'elle doit établir, côté de l'app de référence : ce que fait sa lumière indirecte quand les rayons matériels sont absents, et ce qu'elle coûte ; comment les ombres classiques cohabitent avec les
ombres virtuelles et ce qui est refait à chaque frame ; ce que coûtent le ciel et
l'atmosphère quand rien ne bouge ; l'ordre et le coût des passes de post-traitement ; le
traitement des surfaces transparentes, et ce qu'elles perdent face aux surfaces opaques.

## Notions tirées de Trillion3D (DEC-057)

L'étude `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md` décrit les passes d'une frame, les ombres et
le post-traitement de Trillion3D, avec un journal de trente-huit difficultés. Huit ont
un test nommé ; chaque difficulté qui concerne aussi le natif reçoit ici son cas de test
ou sa scène de non-régression (T3D-4).

**Attention (DEC-037, T3D-10).** Les ombres par pages, le bloom à six flous, la courbe
filmique et une partie des valeurs par défaut de Trillion3D viennent de l'app de référence ou
coïncident avec ses défauts publics : la section « Ce qui vient de l'app de référence » de l'étude les
liste. Ils ne se reprennent pas. Ce qui sert de notion, c'est ce que le mainteneur a
réglé, corrigé et testé lui-même.

Chaque design déclare la valeur de ses réglages pour chaque niveau de rendu
(`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, P3), et dit ce qui est réduit à l'export web.

## Défauts visés

| Défaut | Ce que P3c doit montrer |
|--------|-------------------------|
| D16 | Scène, caméra et lumières immobiles : ombres, ciel et image finale ne sont pas recalculés. Un soleil qui ne bouge pas ne coûte rien. |
| D16 | La lumière indirecte d'une scène immobile n'est pas recalculée ; un objet qui bouge n'invalide que sa part. |
| D7 | Les ombres sont pilotées par le GPU : aucune boucle CPU par objet et par lumière. |
| D6 | Pas d'explosion de permutations ; zéro compilation de pipeline après le chargement. |
| D8 | Aucune barrière écrite à la main : les passes ajoutées se déclarent au render graph. |
| D4 | Aucune allocation par frame dans les passes ajoutées. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-RND-1 (culling GPU appliqué aux vues d'ombre), T-LAT-6, T-REG-2 (une valeur par niveau de rendu) | T-RND-10, T-RND-15 (matériaux à couches), T-RND-16 (grande plage dynamique jusqu'à l'écran), T-RND-17 (transparence indépendante de l'ordre), T-RND-18 (rendu de référence, première forme) — ajoutées par DEC-070, évaluées par la mesure |

Le brief ne liste aucune technique propre à ces sujets : chaque design propose les
siennes et dit par quelle mesure il fait mieux que l'app de référence.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Coût GPU par passe ajoutée | `bench/image-complete` | ombres, lumière indirecte, ciel, transparence, post-traitement ; temps par passe, publié, par niveau de rendu |
| C-5 scène immobile | `bench/scene-immobile-gpu` | avec chaque système actif |
| C-S1 1 M d'instances | `bench/rendu-1m-instances` | remesuré avec les ombres ; le rapport dit l'écart avec P3 |
| CMP-1, CMP-2 | `bench/cmp-objets-dynamiques`, `bench/cmp-geometrie-massive` | première comparaison avec l'app de référence **sur image complète**, des deux côtés |
| C-10 avance sur l'app de référence | les deux bancs `cmp-*` | sur image complète : plancher, plus d'images par seconde que l'app de référence ; cible, le double (DEC-069) |
| C-11 qualité d'image, forme complète | les deux bancs `cmp-*` | c'est ici que se dit si l'image est plus belle : écart à l'image de référence plus faible que celui de l'app de référence, stabilité d'une image à l'autre. La référence est le rendu hors temps réel de l'app de référence (DEC-075) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` arrête la mesure d'écart et la mesure de stabilité (question O-18). C-11 ne dépend pas du rendu de référence du moteur (T-RND-18), qui ne fait que vérifier nos rendus |
| C-1, C-2, C-3, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p3c-image` — une scène éclairée par un soleil mobile, avec ciel,
ombres, surfaces transparentes et réglages d'image, pilotée par commandes.

## Surface de commande minimale

- lumière indirecte : lire l'état et le coût des sondes, ce qui a été remis à jour ; choisir le niveau (dynamique ou précalculé) ; choisir la vue de diagnostic (indirect seul, occlusion, reflets) ;
- ombres : lire le nombre de vues d'ombre, leur résolution, ce qui a été remis en cache ;
  figer le cache pour inspection ; choisir la vue de diagnostic ;
- ciel : lire et écrire la position du soleil, les paramètres de l'atmosphère et du
  brouillard ;
- image : lire et écrire l'exposition, la courbe de tons, le bloom ; lire l'exposition
  mesurée ; capturer l'image avant et après la chaîne finale ;
- transparence : lire le nombre de surfaces transparentes et leur coût.

## Dans l'éditeur

Le premier éditeur existe (P3b). Chaque design dit ce que son système y montre : les
lignes d'inspecteur d'une lumière et de ses ombres, le réglage du ciel et du soleil dans
la vue 3D, les réglages d'image d'une scène.

## Machine de référence

À confirmer dans la documentation Apple avant chaque design, comme en P3 : la forme des
draws indirects pour les vues d'ombre, les formats de profondeur disponibles, et la
sortie à grande plage dynamique sur l'écran de la machine (T-RND-16, `[à vérifier en P3c]`) ; l'absence d'unité de rayons sur le GPU du M2 Max (DEC-138) et ce que le GPU offre à la place pour la lumière indirecte.

## Demandé par le design de la fenêtre (`presentation.md` §13.6, DEC-251)

À `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` : remplir le contrat de la passe finale (`presentation.md` §3.13).

## Déroulé

0. Lire `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md` (DEC-138).
1. Écrire la spec `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` ; la relire ; remettre à jour l'étude
   `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md` (T3D-11).
2. Rédiger les quatre designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, en parallèle, mesurer, comparer avec l'app de référence.
4. `docs/specs/000-suivi/RAPPORT-P3c.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] La spec existe et a été relue.
- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] Lumière indirecte, occlusion et reflets sans rayons matériels tournent sur la machine de référence, à coût nul scène immobile ; leur coût par passe est publié par niveau de rendu.
- [ ] Le moteur de ciel offre au moins tout ce que fait Trillion3D ; ses options de réalisme sont des réglages par niveau de rendu ; son coût est publié.
- [ ] Scène immobile mesurée avec chaque système actif.
- [ ] CMP-1 et CMP-2 sont mesurés des deux côtés sur image complète, captures à l'appui.
- [ ] C-10 et C-11 sont publiés scène par scène : plus d'images par seconde que l'app de référence, pour une image plus proche de la référence.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
