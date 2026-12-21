# P11 — Configurateurs, jumeaux numériques et revue

| | |
|---|---|
| **But** | Faire du moteur un outil d'architecture et d'industrie : configurateurs de produits, jumeaux numériques branchés sur des données en direct, revue en réalité virtuelle, très grandes maquettes (bâtiments, usines), le tout bâti sur les modules des chantiers précédents. |
| **Spec d'entrée** | aucune spec de l'app de référence nouvelle ; la référence est l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` |
| **Études d'entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` (DEC-177, DEC-181 à DEC-184) ; à connaître : `etude-rendu.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` |
| **Designs à produire** | `configurateurs.md`, `jumeaux-numeriques.md`, `revue-et-maquettes.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P10 validé ; s'appuie sur P1 (variantes et surcharges de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, charge à la demande, commandes), P2 (module `xr`), P3 (stéréo multivue), P4 (import glTF, USD, STEP, IFC, 3D Tiles), P6 (grandes maquettes, `f64`), P6e (export d'images et de vidéo), P8 (panneaux de l'éditeur), P9 (revue à plusieurs) |

P11 est le dernier chantier : l'ordre est P10, P11 (DEC-182).

## Études d'entrée obligatoires (DEC-150)

Ces études sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (T-CAO-1 à T-CAO-9, T-XR-1 à T-XR-9), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | variantes comme commandes et export de l'état choisi ; liaisons de données (OPC UA, MQTT) qui écrivent une propriété adressable ; métadonnées de BIM hors de la boucle chaude ; maquettes de 10⁷ pièces en projection partielle ; revue en réalité virtuelle par le module `xr` et par le réseau ; regard et mains jamais journalisés ni répliqués sans accord (DEC-182, DEC-184) |
| `etude-monde-ouvert.md` | module `geo` : lecteur de 3D Tiles 1.1 écrit par nous, sources de données avec licence et mention montrées, tuiles Google jamais cuites (T-MON-18, T-MON-19 ; DEC-198) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | audio minimal des configurateurs (T-AUD-1) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | effets déterministes pour les captures des configurateurs (T-EFX-25, T-EFX-26 ; DEC-201) |

## Pourquoi ce chantier

Les configurateurs, les jumeaux numériques et les visites sont des applications des modules
précédents : l'import de P4, les grandes maquettes de P3 et P6, le module `xr` de P2, la
revue à plusieurs de P9, les panneaux de P8. Il ne s'ajoute presque pas de technique neuve :
ce chantier les assemble, y ajoute des panneaux de configuration, des liaisons de données et
un export d'état. Il vient après P10 parce qu'il s'appuie sur tout ce qui précède, jusqu'au
rendu de qualité maximale. Tout est un module (DEC-101) : un jeu qui ne le choisit pas ne
le paie pas ; choisi mais éteint, il ne coûte rien.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `configurateurs.md` | Variantes et finitions : un changement de variante est une commande ; panneau de configuration ; export de l'état choisi (images, vidéo, fichier d'état, lien) ; produits à très nombreuses combinaisons sans recharger la maquette | `t3dd_configurator` (provisoire, DEC-015) |
| `jumeaux-numeriques.md` | Liaisons à des sources externes (OPC UA, MQTT) : une valeur liée écrit une propriété adressable ; états datés, qualité et perte de lien visibles ; relecture d'un historique ; sécurité des liaisons (rien ne fait confiance à une source, limites par liaison, texte venu d'une source marqué non fiable, DEC-152) | `t3dd_twin` (provisoire) |
| `revue-et-maquettes.md` | Revue en réalité virtuelle : visite, annotations partagées en réseau, mesures ; très grandes maquettes : charge à la demande, projection partielle, instances, métadonnées de BIM en composant libre, réimport par différence ; tout dans les limites de latence du casque | `t3dd_review` (provisoire) |

Les bibliothèques de lecture d'OPC UA et de MQTT sont choisies par banc, licence lue contre
`deny.toml` (DEC-061) ; toute bibliothèque C passe par une crate-frontière après la
recherche d'une solution sans `unsafe` (DEC-083).

## Multijoueur par défaut (DEC-136)

Une revue à plusieurs est une partie en réseau : le serveur fait foi, les annotations et les
déplacements sont des commandes datées et attribuées, un participant sans casque rejoint
comme un autre. Le regard et les mains ne sont jamais répliqués sans accord explicite
(T-XR-6). Un jumeau numérique est un monde de simulation comme un autre : ses valeurs de
liaison entrent dans la photo du monde.

## Dans l'éditeur (DEC-063)

Panneau de configuration, liste des liaisons de données et de leur état, outils de revue
(annotations, mesures, coupes), tableau des métadonnées d'un objet. Chaque action est une
commande (règle n°3).

## Chemins bloqués sans le matériel (DEC-142, DEC-148)

Casques, suivi du regard et des mains, passthrough et sources industrielles réelles ne sont
pas sur la machine de mesure du moment. Les chemins sont écrits, compilés partout, bloqués
et visibles là où le matériel manque, et « conçus sans être mesurés » jusqu'à une machine
qui les porte. Une source industrielle simulée sert aux essais.

## Défauts visés

| Défaut | Ce que P11 doit montrer |
|--------|-------------------------|
| D1 | Les métadonnées de BIM ne vivent pas dans les colonnes de la boucle chaude : projetées à la demande. |
| D4 | Zéro allocation par valeur reçue d'une liaison, prouvée par test. |
| D12 | Une maquette de 10⁷ pièces se charge par morceaux, sans bloquer la frame. |
| D16 | Une liaison sans nouvelle valeur ou une variante inchangée ne coûte rien. |

## Techniques

| MUST dans la première version | SHOULD / NICE |
|-------------------------------|---------------|
| T-CAO-4, T-XR-1, T-XR-3, T-XR-6 (déjà écrites par leurs chantiers, ici assemblées) | T-CAO-5, T-CAO-6, T-CAO-7, T-CAO-8, T-CAO-9, T-XR-7 ; T-XR-9 (NICE) |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Grande maquette | `prep-grande-maquette` | 10⁶ et 10⁷ entités en projection partielle, erreur de position à 10, 100, 6 400 km |
| Variantes | `bench/configurateur-bascule` | durée d'une bascule de variante, sans perte d'image |
| Liaisons | `bench/jumeau-liaisons` | liaisons par seconde sans perte d'image |
| Revue en réalité virtuelle | `prep-stereo-multivue` | deux vues en un tour contre deux tours ; « conçu sans être mesuré » sur casque |
| C-1, C-2, C-5, C-6, C-8, C-9 | — | toujours mesurés |

Aucun chiffre de l'étude n'est une mesure faite chez nous. Exemple : `examples/p11-maquette`,
un bâtiment importé en IFC, deux variantes de façade, une liaison simulée qui anime un
capteur, visité par deux clients, piloté par commandes.

## Surface de commande minimale

- variantes : lister, appliquer, exporter l'état choisi ;
- liaisons : lister, créer, couper, lire l'état et la dernière valeur d'une liaison, rejouer un historique ;
- maquette : lire les métadonnées d'un objet, charger et décharger un sous-arbre, réimporter par différence ;
- revue : créer et lister des annotations, mesurer entre deux points, lister les participants.

## Déroulé

1. Relire l'étude ; lancer les bancs `prep-*` ; choisir par banc les bibliothèques de liaison.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P11.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] Une maquette de 10⁷ pièces se visite sans bloquer la frame ; ses métadonnées se lisent à la demande.
- [ ] Une bascule de variante est une commande, et son état s'exporte.
- [ ] Une liaison de données écrit une propriété, avec son état visible.
- [ ] La revue à plusieurs fonctionne ; les chemins sans casque sont bloqués et visibles.
- [ ] Le rapport est déposé.
