# P6 — Monde

| | |
|---|---|
| **But** | Partition du monde, streaming de cellules sans saccade, coordonnées `f64` et rendu relatif à la caméra. |
| **Spec d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` |
| **Référence Trillion3D** | `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/002-etudes-trillion3d-geometrie-et-lod.md` (HLOD, pages et résidence) |
| **Design à produire** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P5 validé ; s'appuie sur P1 (ECS prévu pour `f64`), P3 (rendu), P4 (streaming) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | texture virtuelle de terrain produite par rendu, même producteur que les HLOD (T-IO-9) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | ombre lointaine et calcul relatif à la caméra (T-RND-39) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | événements d'activation de cellule exposés ; cellules = unités de tuiles de navigation (T-IA-4) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | océan, rivières, pluie (T-RND-26) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | cellules du monde qui portent l'origine locale de la physique et l'arbre statique (T-PHY-3) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | maquettes de très grande taille : charge à la demande, projection partielle, positions `f64` (T-CAO-4, T-CAO-6) |
| `etude-monde-ouvert.md` | chantier principal de l'étude : clé de cellule, sources multiples, prédiction `v × L + r`, budget en ms, deux sortes de contenu de cellule, activation par lots, temps du monde et météo déterministes, écarts de sauvegarde, option d'origine flottante (T-MON-1 à T-MON-6, T-MON-13, T-MON-15 ; DEC-195, DEC-198) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | vent et météo du monde partagés avec les effets, mise à jour des cartes du dessus à l'arrivée d'une cellule (T-EFX-20 ; DEC-202) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | sauvegarde du monde par écarts de cellule, chargement d'une partie par le chemin de lot d'origine, cellule par cellule (T-JEU-19 ; DEC-205, DEC-195) |

## Design et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | Partition spatiale, sources de streaming, états de cellule, activation en parallèle et sans blocage, niveaux de détail lointains, couches de données, positions en `f64`, conversion vers l'espace de rendu relatif à la caméra, streaming côté serveur | `t3dd_world` |

## Notions tirées de Trillion3D (DEC-057)

Le HLOD est l'un des sujets que le mainteneur dit avoir eu du mal à régler dans
Trillion3D. `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` s'en instruit — construction des groupes, critères de bascule,
lien avec les cellules et le streaming, journal des difficultés — sans s'y limiter : le
monde natif vise plus haut (`docs/regles/11-trillion3d.md`, T3D-2, T3D-4).

L'étude relève : un HLOD par cellule, construit depuis les objets d'origine de la
cellule ; des clés de cellule qui rendent la construction incrémentale ; une bascule
atomique après quelques images d'échauffement ; une bascule décidée par la distance, pas
par l'erreur projetée. Difficulté notable : des niveaux fusionnés qui redessinaient
plusieurs millions de triangles.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : la grille et l'état des cellules dans la vue 3D, les sources de streaming, les couches de données, l'édition d'un monde plus grand que ce qui est chargé. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P6 doit montrer |
|--------|------------------------|
| D12 | Monde ouvert et grande précision natifs, pas greffés ; le serveur ne garde pas tout actif. |
| D13 | Aucun chargement de cellule ne bloque le jeu ; un streaming en retard ne gèle pas la partie. |
| D15 | Activer ou désactiver une cellule ne provoque pas de saccade. |
| D1 | Décharger une cellule ne déclenche aucun ramasse-miettes. |
| D2 | L'activation d'une cellule est parallèle, pas séquentielle sur un thread unique. |
| D16 | Joueur immobile : aucun travail de streaming. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-IO-2 (streaming par distance et visibilité), T-CPU-8 (changements structurels en lot) | — |

Le brief place « partition du monde, coordonnées `f64` et rendu relatif à la caméra » dans
la colonne « à la place » de D12 : c'est la technique principale du chantier.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| CMP-3 traversée de monde ouvert | `bench/cmp-traversee` | reproduite dans l'app de référence ; saccades et streaming |
| C-10 avance sur l'app de référence | `bench/cmp-traversee` | plancher : plus d'images par seconde que l'app de référence, en moyenne et sur le 1 % le plus lent ; cible : le double (DEC-069) |
| C-11 qualité d'image | `bench/cmp-traversee` | les niveaux de détail lointains changent l'image : écart au rendu hors temps réel de l'app de référence plus faible que le sien, stabilité pendant la traversée (DEC-074, DEC-075) |
| C-6 régularité pendant la traversée | `bench/cmp-traversee` | écart-type et 1 % les plus lents |
| C-S2 chargement du niveau | `bench/chargement-niveau` | avec un monde partitionné |
| C-3 zéro compilation de pipeline | `bench/cmp-traversee` | pendant toute la traversée |
| C-1, C-2, C-5, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p6-monde` — un monde partitionné traversé par une caméra scriptée par
commandes.

## Surface de commande minimale

- partition : lire la grille, les cellules, leur état, leur contenu ;
- streaming : ajouter, déplacer, retirer une source ; forcer le chargement ou le
  déchargement d'une cellule ; lire les budgets et la file d'attente ;
- coordonnées : lire et écrire une position en grande précision ; lire l'origine de rendu ;
- couches de données : lister, activer, désactiver ;
- événements : cellule chargée, activée, désactivée, déchargée ; streaming en retard.

## Points d'attention tirés de la spec

- Dans l'app de référence, l'activation d'une cellule est séquentielle sur le thread de jeu, dans un
  budget de temps, un niveau à la fois.
- Tout déchargement force un ramasse-miettes global.
- Quand le streaming est en retard, le jeu est gelé par une vidange synchrone des
  chargements.
- Par défaut, le serveur garde toutes les cellules actives.
- Le grand monde de l'app de référence est hybride : double précision en jeu, simple précision côté
  GPU avec décalage par tuile. Le recentrage d'origine hérité est sans lien avec la
  partition du monde.
- L'hystérésis se réduit à une quantification de la position de la source : aucun écart
  entre rayon de chargement et rayon de déchargement n'a été lu.
- Bien fait chez l'app de référence, donc barre à dépasser : les niveaux de détail lointains masqués quand la cellule source est
  visible ; la physique déjà en double précision.

## Déroulé

1. Relire la spec ; lever les `[à vérifier]` décisifs.
2. Rédiger le design, relecture de conformité, **STOP-design**.
3. Après validation : implémenter par lots, mesurer, comparer avec l'app de référence.
4. `docs/specs/000-suivi/RAPPORT-P6.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] CMP-3 est mesuré des deux côtés ; la régularité pendant la traversée est publiée.
- [ ] Un test prouve qu'aucune activation de cellule ne bloque une frame.
- [ ] Le rapport est déposé.
