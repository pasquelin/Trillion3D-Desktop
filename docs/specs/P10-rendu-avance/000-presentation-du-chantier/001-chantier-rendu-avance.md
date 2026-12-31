# P10 — Rendu avancé

| | |
|---|---|
| **But** | Géométrie virtualisée, ombres virtuelles, illumination globale à rayons et réflexions en temps réel (le niveau supérieur, au-dessus de la lumière indirecte de P3c), texturing virtuel. |
| **Specs d'entrée** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` |
| **Références Trillion3D** | `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` |
| **Designs à produire** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P9 validé ; s'appuie sur P3 (meshlets, visibility buffer), P3c (ombres, ciel, image finale) et P4 (streaming) |

Tout ce chantier est de niveau SHOULD dans le brief. Les quatre systèmes sont largement
indépendants : après validation, ils peuvent être menés en parallèle.

## Techniques obligatoires (DEC-150)

Les techniques retenues pour ce chantier sont **verrouillées**. Elles sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md`. Un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet ou design | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| Ombres | pages d'ombre en trois chemins dont le chemin 32 bits, débruiteur à nous, rayons des lumières héros, foule par arbre ; conseil en brevets avant le design (T-RND-32 à T-RND-37, DEC-161) |
| `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | second GPU, structures d'accélération, graphes de travail (T-GPU-12, T-GPU-15, T-GPU-17) |
| Matières et éclairage | brins dans l'arbre de rayons, verre tracé, peau par marche aléatoire |
| Chargement en continu | pages de géométrie de 64 Kio, neuronal « à l'échantillon » si le banc le permet (T-RND-14, T-IO-9) |
| Brevets du rendu | lecture des brevets avant le code : ombres, réservoirs, texture éparse (T-NON-1, T-NON-7) |
| Physique | bancs de comparaison et mesure à 120 Hz sur plusieurs plateformes (T-PHY-2) |
| Film, industrie et réalité mixte | rendu de qualité maximale par rayons pour le film et l'industrie, débruitage de film, unités physiques (T-FILM-5, T-FILM-6, T-CAO-9 ; DEC-182) |
| Effets visuels | lancer de rayons sur les effets, éclairage global des volumes, fumée haute résolution pour le cinéma, fluides MLS-MPM en module éteint, piste neuronale hors chemin principal (T-EFX-14, T-EFX-15, T-EFX-30 ; DEC-202) |

## Designs et crates

| Design | Contenu | Crate | Technique |
|--------|---------|-------|:---:|
| `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` | Hiérarchie de clusters, LOD continu, culling hiérarchique, rastérisation logicielle des petits triangles en compute, streaming des pages ; les cas difficiles (feuillage, objets animés, relief ajouté) | `t3dd_virtual_geometry` | T-RND-6 |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` | Pages d'ombre virtuelles, marquage, cache des pages inchangées, filtrage | `t3dd_virtual_shadows` | T-RND-7 |
| `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` | Niveau supérieur de la lumière indirecte, posé sur celui de P3c (`docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`, `t3dd_indirect`) : rayons matériels avec rééchantillonnage et débruitage, repli logiciel ; dit ce qu'il ajoute et ce qu'il remplace | `t3dd_gi` | T-RND-9 |
| `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` | Texturing virtuel ou ressources éparses, rétroaction sans attente, streaming de tuiles | `t3dd_virtual_texture` | T-RND-8 |

Ordre conseillé pour les designs : géométrie virtualisée d'abord, parce que les ombres
virtuelles et le ray tracing s'appuient sur elle.

Les ombres classiques et la lumière indirecte sans rayons existent depuis P3c (`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`). `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md` dit ce
qu'il en garde, ce qu'il remplace, et sur quel matériel chaque chemin sert : là où la
géométrie virtualisée n'est pas disponible, les ombres de P3c restent le chemin.

## La lumière indirecte existe depuis P3c (DEC-138)

Le premier niveau de lumière indirecte, d'occlusion ambiante et de reflets, sans rayons
matériels, est conçu et livré en P3c (`docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`) : c'est le chemin principal de
la machine de référence, dont le GPU n'a pas d'unité dédiée aux rayons. P10 n'ouvre donc
pas la lumière indirecte, il y **ajoute** un niveau. `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` dit, point
par point :

- ce qu'il **ajoute** : rayons matériels là où le GPU en a, rééchantillonnage, débruitage,
  reflets exacts, lumières nombreuses ;
- ce qu'il **remplace** : les parties de `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` que le niveau à rayons rend
  inutiles sur le matériel qui les porte, et celles qui restent le repli ailleurs ;
- ce qu'il **garde** tel quel : les sondes et les passes à l'écran de P3c, qui servent de repli
  et de chemin des appareils sans rayons ;
- comment la bascule se fait sans saut visible, par niveau de rendu et sans rien recalculer
  quand rien ne change.

Si cela demande de modifier `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`, c'est par amendement validé. La mesure
C-11 de P10 se compare à celle de P3c : le niveau ajouté doit mesurer un gain, sinon il ne
s'ouvre pas.

## Les cas difficiles de la géométrie virtualisée (DEC-138)

La géométrie virtualisée peine sur certains objets ; le moteur doit les réussir, et
`docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` traite chacun, avec son banc :

| Cas | Ce que le design doit dire |
|-----|---------------------------|
| **Feuillage** | arbres, herbe, feuilles à transparence découpée : pas de disparition avec la distance (la couverture se conserve), pas d'explosion du coût ; ce qui reste aux niveaux de détail classiques de P4 et ce que la géométrie virtualisée prend |
| **Objets animés** | personnages et objets déformés : ce qu'elle prend, ce qui reste aux niveaux de détail classiques (P6b), et la frontière entre les deux, sans attente d'une lecture GPU |
| **Relief ajouté** | déplacement, tessellation, relief de terrain (P6c) : comment la hiérarchie de clusters reste valable quand la forme change |

Ils s'ajoutent aux difficultés de Trillion3D listées plus bas (murs fins, feuillage et vitres
qui disparaissent).

## Notions tirées de Trillion3D (DEC-057)

Trillion3D a une géométrie virtualisée, des ombres, des reflets et une lumière indirecte
que le mainteneur a longuement réglés pour le web. Les quatre designs de P10 s'en
instruisent (`docs/regles/11-trillion3d.md`) : ils en tirent les leçons et les cas de
test, pas l'architecture. Le rendu avancé natif tient ses budgets dans tous les
cas, avec ce que le navigateur n'a pas : mesh shaders, plusieurs files GPU, rayons
matériels quand ils existent. Chaque design déclare ses réglages pour chaque niveau de
rendu (`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, P3), et dit ce qui est réduit à l'export web.

### Notions relevées dans Trillion3D

**Géométrie** (38 exigences)

- Une hiérarchie de clusters de 128 triangles, regroupés par 8 à 32, simplifiés avec
  leurs attributs, avec une erreur qui ne décroît jamais en remontant.
- Une règle de coupe qui garde le niveau grossier à l'écran tant que le niveau fin
  n'est pas arrivé : jamais de trou. Seuil par défaut d'un pixel.
- Des bords verrouillés à tous les niveaux ; des pages de streaming de 128 Kio ; une
  éviction décidée sur GPU ; sous pression mémoire, on dégrade au lieu de refuser.
- Un résultat identique à l'octet près sur toute plateforme, et un cache adressé par
  contenu.

Ces lignes décrivent Trillion3D : des notions à peser. Ses valeurs sont des indices, à mesurer en
natif (T3D-9). Le simplificateur et la forme de la hiérarchie de clusters du natif sont à nous (DEC-071).

Difficultés les plus coûteuses, à couvrir par des tests (T3D-4) : fissures et trous aux
jointures ; quatre versions successives du modèle d'erreur de LOD ; murs fins,
feuillage et vitres qui disparaissent avec la distance, encore sans mesure de
couverture.

**Lumière** (38 exigences, 38 difficultés)

- Une lumière indirecte dynamique sans rayons matériels, des ombres virtuelles par
  pages, une chaîne de replis pour les reflets, et une image immobile qui ne coûte rien.

Difficultés les plus coûteuses : stabilité de l'indirect près des objets mobiles
(traînées, scintillement) ; perte de lumière causée par le décalage de sous-pixel de
l'anticrénelage temporel ; coût du rebond.

**Nos noms, nos valeurs (DEC-071).** Le natif conçoit l'architecture de sa lumière indirecte et de
ses ombres, et prouve ses valeurs par nos bancs.
La première étape du chantier est de relire Trillion3D et de mettre ces notions à jour (T3D-11).

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : les vues de diagnostic de chaque système dans la vue 3D, ses budgets et son occupation. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P10 doit montrer |
|--------|------------------------|
| D16 | C'est le défaut central du chantier. Scène, caméra et lumières immobiles : pages, caches et éclairage ne sont pas recalculés. |
| D7 | Tout est piloté par le GPU ; aucune boucle CPU par objet, par lumière ou par page. |
| D13 | Le streaming de pages et de tuiles ne bloque jamais ; aucune lecture GPU attendue. |
| D6 | Pas d'explosion de permutations de pipelines ; zéro compilation après le chargement. |
| D4 | Tampons dimensionnés sur l'occupation, pas sur le pire cas ; aucune allocation par frame. |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| CMP-2 géométrie massive | `bench/scene-geometrie-massive` | avec géométrie virtualisée |
| C-10 images par seconde | les bancs `scene-*` | avec chaque système avancé actif : budget de C-10 (`docs/regles/05-criteres-chiffres.md`) (DEC-069) |
| C-11 qualité d'image | les bancs `scene-*` | lumière indirecte (niveau de P3c, puis niveau à rayons), reflets et ombres compris : écart à l'image de référence (DEC-075) sous le budget de C-11 (`docs/regles/05-criteres-chiffres.md`) ; le rendu de référence du moteur (T-RND-18) sert de vérification |
| C-S1 1 M d'instances | `bench/rendu-1m-instances` | sans régression |
| C-5 scène immobile | `bench/scene-immobile-gpu` | avec chaque système actif |
| C-3 zéro compilation de pipeline | tous les bancs | après chargement |
| Coût GPU par système | `bench/rendu-avance` | temps par passe, publié |
| C-1, C-2, C-6, C-7, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p10-rendu-avance` — une scène qui active chaque système par commande.

## Machine de référence

Ce chantier est celui où la plateforme pèse le plus. À confirmer dans la documentation
Apple avant chaque design :

- **Atomics 64 bits en compute.** Ils commencent à la génération de GPU du M2 : la machine de référence les a,
  le M1 non. Le plancher « apple-m1+ » du brief et la géométrie virtualisée sont donc en tension : le design tranche.
- **Ray tracing.** Un M1 n'a pas la génération de GPU requise (la spec `illumination-globale` d'un autre dépôt,
  corrigée le 2026-11-16).
  Que le M2 Max en ait une ou non se vérifie dans la documentation Apple, puis par la
  mesure : le design dit quel chemin vient en premier. Le débruitage joint à l'upscaling
  fourni par le système est à évaluer (T-RND-19), et le rendu de référence du moteur
  (T-RND-18) sert à vérifier les rendus temps réel.
- **Ressources réservées.** Des tampons de pages peuvent être des allocations ordinaires (la spec `geometrie-virtualisee` d'un autre dépôt). Ce que Metal
  offre se vérifie dans la documentation Apple.
- **Mesh shaders.** À évaluer pour le moteur.
- **Textures éparses.** Le brief en fait une option.

## Points d'attention

**Géométrie virtualisée**
- À scène et caméra immobiles, ne refaire ni culling, ni traversée, ni rastérisation.
- Compter tout débordement d'un tampon de travail ; ne jamais laisser de trou en silence.
- Ne pas décider le streaming sur un retour GPU en retard de plusieurs frames.
- Un seul matériau incompatible ne renvoie pas tout l'objet hors du système.
- Verrouiller les arêtes entre niveaux, pour éviter les fissures sans raccord à l'exécution.

**Ombres virtuelles**
- Le cache économise le rendu des pages, et aussi leur gestion et la projection : le coût de
  gestion dépend de l'occupation, pas du nombre de cartes.
- Ne pas refaire à chaque frame le marquage depuis la profondeur.
- Au débordement du pool, allouer par priorité, jamais dans l'ordre d'itération.

**Illumination globale**
- Court-circuiter la mise à jour quand rien ne change : aucun budget fixe consommé à chaque
  frame.
- Ne pas reconstruire la scène de ray tracing à chaque frame.
- Éviter trois représentations de la scène à faire concorder, sources de biais de réglage.

**Texturing virtuel**
- Arrêter la chaîne de rétroaction quand la scène est immobile.
- Aucune attente bloquante sur le thread de rendu.
- Réduire la latence entre le besoin d'une page et sa disponibilité.

## Déroulé

1. Relire les quatre specs ; lever les `[à vérifier]` décisifs.
2. Vérifier les capacités Metal listées ci-dessus.
3. Rédiger les quatre designs, relecture de conformité, **STOP-design** pour chacun.
4. Après validation : implémenter par lots, en parallèle, mesurer, comparer aux budgets.
5. Le rapport du chantier P10 (à écrire), puis **STOP-chantier**.

## Après P10

Les techniques NICE (T-RND-13, T-RND-14) ne s'ouvrent que si les mesures de P10 le
justifient. Navigation et IA ont leur chantier, P6d (question O-3 tranchée par DEC-170) ; le séquenceur attend une décision du mainteneur.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] Scène immobile mesurée avec chaque système actif.
- [ ] CMP-2 mesuré ; C-10 et C-11 publiés avec chaque système actif.
- [ ] Le rapport est déposé.
