# P6c — Terrain et végétation

| | |
|---|---|
| **But** | Un terrain à la taille d'un monde ouvert et une végétation par millions d'instances, qui tiennent dans le budget d'une frame, se modifient dans l'éditeur et se streament avec le monde. |
| **Spec d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` — **à écrire** au début du chantier (lecture de l'app de référence, selon le gabarit ; elle peut être scindée en deux) ; à connaître : `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`, `renderer-shading-et-eclairage.md` |
| **Référence Trillion3D** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md` (terrain, végétation, monde découpé, journal des difficultés) ; `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/002-etudes-trillion3d-geometrie-et-lod.md` (LOD, HLOD), `trillion3d-niveaux-de-rendu.md` (groupe `foliage`) |
| **Designs à produire** | `terrain.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P6 validé ; s'appuie sur P3 (rendu), P3c (ombres, lumière indirecte, ciel), P4 (cook, streaming, niveaux de détail) et P6 (partition du monde, `f64`, rendu relatif à la caméra) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | texture virtuelle de terrain et HLOD par le même producteur (T-IO-9) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | ombre lointaine et végétation, feuillage à transmission mince (T-RND-38, T-RND-39) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | eau, rivières, surfaces mouillées (T-RND-26) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | géométrie de marche exportée vers le générateur de maillage de navigation |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | flottaison par hauteur d'eau, collision de terrain à carreaux (T-PHY-14) |
| `etude-monde-ouvert.md` | terrain en carte de hauteurs par tuile de cellule et maillage piloté par le GPU, eau en champ de hauteur unique, océan FFT avec repli de Gerstner après lecture du brevet par le conseil, module `planete`, génération en deux étages (T-MON-7 à T-MON-12 ; DEC-196, DEC-197) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | zones sonores d'ambiance, vent, eau (T-AUD-8, T-MON-13) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | pluie, neige, éclaboussures et humidité en trois étages, partage du vent et des cartes de hauteur avec les effets (T-EFX-20 ; DEC-202) |
| `etude-editeur.md` | pinceaux sur le GPU, annulation par différences de tuiles atomique, couches non destructives (T-EDI-4, T-EDI-23 ; DEC-210) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/007-etudes-etude-herbe.md` | herbe : brins sans mémoire triés sur GPU, couverture constante, transmission, deux couches d'ombre, vent et interaction partagés, profils jeu/cinéma, budget par niveau, panneau de mesure |

## Pourquoi ce chantier

Décision du mainteneur (DEC-139), à la suite d'une remarque sur un monde ouvert du genre de
GTA : un tel jeu a un terrain étendu et une végétation dense, et le plan n'en portait aucun
(question O-3, DEC-051). Le mainteneur a choisi de les placer maintenant, **après le monde
(P6)**, parce que terrain et végétation s'accrochent aux cellules du monde, à leur
streaming et à leurs coordonnées, et **avant P6b**, parce que les particules et les
personnages y trouvent le vent, le sol et ses matières. Terrain et végétation sont aussi ce
qui met le plus de charge sur le rendu : les mesurer tôt évite de les découvrir en P10.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `terrain.md` | Représentation du sol (champ de hauteurs ou maillages, ou les deux, le design tranche), résolution et étendue, couches de matière et mélange, niveaux de détail et jointures sans fissure, construction et streaming par cellule du monde, collision (raccord avec P5), trous et cavités, **texturing virtuel** (raccord prévu avec `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` de P10), **édition dans l'éditeur** (sculpture, peinture, érosion en option) ; ce qui est recalculé quand on retouche une zone et ce qui ne l'est pas | `t3dd_terrain` |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` | Instances par millions (arbres, buissons, herbe, rochers), peinture et règles de dispersion, **placement procédural** par règles (pente, altitude, densité, exclusion), instanciation GPU, vent, niveaux de détail classiques, **imposteurs** pour la distance, fondu entre niveaux, coupe et plafond de coût, ombres, feuillage et transparence découpée, streaming avec le monde ; raccord avec les cas difficiles de la géométrie virtualisée de P10 (feuillage) | `t3dd_vegetation` |

Les deux designs sont couplés (le sol porte la végétation, la végétation lit le relief et les
couches) : valider `terrain.md` d'abord, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` ensuite. Le découpage en crates est
provisoire (DEC-015).

## La spec à écrire

Première étape du chantier, par un agent lecteur-spec : `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/001-etude-reference.md`,
selon le gabarit. Modules à lire : voir `docs/regles/17-carte-de-lecture-de-l-app-de-reference.md`. Lancer de l'app de référence est
permis pour observer un comportement visible (DEC-068). Aucune spec de l'app de référence n'existe encore
pour ces sujets (`docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md`, section 11).

Ce qu'elle doit établir, côté de l'app de référence : comment le terrain est représenté, découpé et
streamé, et ce qui est refait à chaque frame ; ce que coûtent les niveaux de détail et les
jointures ; comment la végétation est instanciée, coupée et ombrée, et ce qu'elle coûte
immobile ; le vent ; les outils d'édition et leur coût dans la vue 3D ; ce qui est écrit sur
disque, et à quelle taille pour un monde de plusieurs dizaines de kilomètres.

## Notions tirées de Trillion3D (DEC-057)

L'étude `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md` décrit un terrain et une végétation très
récents dans Trillion3D (le terrain a quelques jours à la date de l'étude) : quatre
sources de végétation, peinture et règles, herbe, fondu, coupe, vent, collision, journal
des difficultés. Chaque difficulté qui concerne aussi le natif reçoit ici son cas de test
ou sa scène de non-régression (T3D-4). L'étude range les éléments en trois classes (« Origine
des choix ») : ce qui vient de l'app de référence ne se reprend pas, ce dont l'origine n'est pas établie
est un indice à mesurer (DEC-073), ce que le mainteneur a réglé lui-même est une notion à
peser. Avant d'écrire les designs, relire Trillion3D et remettre l'étude à jour (T3D-11).

Le natif n'est pas tenu par ces limites : il vise un monde plus grand et une végétation plus
dense que le navigateur ne le permet, et on ne bride qu'à l'export (DEC-060). Chaque design
déclare ses réglages pour chaque niveau de rendu (`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, P3) et dit ce qui
est réduit à l'export web.

## Défauts visés

| Défaut | Ce que P6c doit montrer |
|--------|-------------------------|
| D16 | Terrain, végétation et caméra immobiles : rien n'est recalculé, ni les instances visibles, ni les ombres, ni le vent hors champ. |
| D7 | Instanciation, coupe et choix des niveaux de détail pilotés par le GPU ; aucun draw call par arbre ni par brin d'herbe. |
| D4 | Zéro allocation par instance et par frame ; tampons dimensionnés sur l'occupation. |
| D13 | Le streaming du terrain et de la végétation ne bloque jamais la frame ; aucune lecture GPU attendue. |
| D6 | Pas d'explosion de permutations de matières de terrain ; zéro compilation après le chargement. |
| D10 | Retoucher une zone de terrain ne recuit que cette zone. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-RND-1 (culling GPU appliqué aux instances), T-REG-2 (une valeur par niveau de rendu), T-IO-1 (streaming sans blocage) | T-RND-8 (texturing virtuel du terrain, première forme), T-RND-6 pour le feuillage lorsque P10 le permet |

Le brief ne liste aucune technique propre à ces sujets : chaque design propose les siennes et
dit par quelle mesure il fait mieux que l'app de référence.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Coût GPU par passe, terrain | `bench/terrain` | temps par passe, en fonction de l'étendue visible et du niveau de détail ; par niveau de rendu |
| Coût GPU, végétation | `bench/vegetation` | temps par passe en fonction du nombre d'instances (jusqu'à plusieurs millions) ; avec et sans ombres ; immobile et sous le vent |
| C-5 scène immobile | `bench/scene-immobile-gpu` | terrain et végétation actifs |
| Coût d'une retouche | `bench/terrain-edition` | durée de la mise à jour d'une zone sculptée ou peinte, sans saccade de la vue 3D |
| Streaming | `bench/terrain-streaming` | traversée d'un monde étendu à vitesse de véhicule : aucune image manquée, mémoire bornée |
| CMP-3 | `bench/cmp-traversee` | remesuré avec terrain et végétation des deux côtés |
| C-10, C-11 | les bancs `cmp-*` | scène de monde ouvert, image complète des deux côtés : plus d'images par seconde que l'app de référence (plancher), le double pour cible (DEC-069) ; écart à la référence plus faible (DEC-075) |
| C-1, C-2, C-3, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p6c-monde-ouvert` — un terrain étendu, une forêt et de l'herbe sous le vent, un
véhicule qui le traverse, le tout piloté par commandes.

## Surface de commande minimale

- terrain : lire l'étendue, la résolution et les couches ; lire et écrire la hauteur et le
  mélange d'un point ; sculpter et peindre une zone ; lire ce qui a été remis à jour ;
  choisir la vue de diagnostic (niveaux de détail, jointures) ;
- végétation : lister les types, placer, retirer et peindre des instances, lancer une
  dispersion par règles, lire le nombre d'instances visibles et le coût, régler le vent ;
- streaming : lire les cellules chargées et la mémoire utilisée ;
- événements : cellule chargée, terrain modifié.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre ses outils. Ici : la sculpture et
la peinture du terrain, la peinture et la dispersion de végétation, la coupe et le plafond de
coût dans la vue 3D, l'aperçu du vent. Chaque design le décrit dans sa section « Dans
l'éditeur », et chaque action du panneau est une commande (règle n°3). Une retouche doit se
défaire (annulation de P3b).

## Réglages attendus

Chaque design liste les siens (règle n°4). Au minimum : résolution et étendue du terrain,
distances et seuils de niveau de détail, nombre de couches de matière, densité maximale de
végétation, distance d'imposteur, force et fréquence du vent, plafond d'instances par frame.

## Machine de référence

À confirmer dans la documentation Apple avant chaque design, comme en P3 : tailles de
textures et de tampons, textures éparses (utiles au texturing virtuel du terrain), draws
indirects et instanciation pour les millions d'instances.

## Déroulé

1. Écrire la spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/020-terrain-et-vegetation-sommaire-et-validation.md` ; la relire ; remettre à jour l'étude
   `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md` (T3D-11).
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer, comparer avec l'app de référence.
4. `docs/specs/000-suivi/RAPPORT-P6c.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] La spec existe et a été relue.
- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] Un terrain étendu et plusieurs millions d'instances de végétation tiennent dans le budget d'une frame sur la machine de référence ; les chiffres sont publiés.
- [ ] Scène immobile mesurée, terrain et végétation actifs.
- [ ] Le streaming du monde avec terrain et végétation est mesuré sans image manquée.
- [ ] CMP-3, C-10 et C-11 sont mesurés des deux côtés, captures à l'appui.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
