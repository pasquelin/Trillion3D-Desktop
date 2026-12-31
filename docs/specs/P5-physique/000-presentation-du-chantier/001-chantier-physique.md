# P5 — Physique

| | |
|---|---|
| **But** | Jolt branché sur l'ordonnanceur du moteur, sans pool de threads à lui, avec un pas fixe et une interpolation cohérents avec P1. |
| **Spec d'entrée** | `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` |
| **Design à produire** | `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P4 validé ; s'appuie sur P1 (ordonnanceur, ECS, pas fixe) |

## Techniques obligatoires (DEC-150)

Les techniques retenues pour ce chantier sont **verrouillées**. Elles sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md`. Un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet ou design | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| PNJ et navigation | requêtes de scène en lots et contrôleur de personnage léger pour la perception et la navigation (T-IA-7) |
| `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | déterminisme entre architectures et photo du monde (T-ECS-5, T-ECS-6) |
| Physique | chantier principal du sujet : Jolt mesuré par banc, pas à 120 Hz, budget en ms, arbres statiques par cellule, sommeil à coût nul, requêtes en lots, contrôleur léger, véhicules et destruction en modules, photo complète et hash d'état ; brevets de la physique relus par le conseil avant le design (T-PHY-1 à T-PHY-16, T-NON-14, T-NON-15 ; DEC-174 à DEC-176) |
| Animation | boîtes de combat animées déterministes, requêtes de sol en lots, interface de pose cible pour le ragdoll actif (T-ANI-6, T-ANI-7, T-PHY-15) |
| Audio | rayons groupés pour l'audio, événements de contact (force, matériau, vitesse), matériaux acoustiques liés aux matériaux physiques (T-AUD-8) |
| `372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | arbres statiques et origine locale par cellule, flottaison sur le champ de hauteur d'eau unique (T-MON-5, T-MON-12 ; T-PHY-3, T-PHY-14) |
| Effets visuels | liste d'éclats écrite une fois par la physique et consommée par l'effet sans retour, champ de vent et d'explosions lu par les effets, petits débris jamais en corps rigides (T-EFX-19, T-EFX-3 ; DEC-174, DEC-202) |
| Code de jeu | requêtes en lots pour la caméra (un lancer de forme par caméra et par pas sur la photo du pas précédent), contrôleur cinématique piloté par la couche de jeu (T-JEU-14, T-JEU-16 ; DEC-206, DEC-205) |
| Export web | chemin 1 surtout : Jolt existe côté Trillion3D, dans un worker ; l'export vérifie les réglages et limite les corps ; chemin 2 : la physique tourne dans le module sans fil de travail (T-WEB-3, T-WEB-6 ; DEC-215) |

## Design et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` | Bindings Jolt, exécution des tâches de Jolt par l'ordonnanceur du moteur, corps et formes comme composants ECS, requêtes de scène, événements, pas fixe et interpolation, déterminisme | `t3dd_physics` |

Le choix des bindings (crate existante ou bindings maison) se fait dans le design, avec
la version de Jolt visée et sa licence.

## Banc de préparation (DEC-134)

Avant le design, un banc met Jolt, dans sa dernière version, sur nos
scènes : empilements, milliers de corps actifs, grand monde figé, ragdolls, requêtes de
scène, détection continue, scaling de 1 au nombre de cœurs de la machine. Jolt donne le même
comportement que le moteur web avec les mêmes valeurs. Le banc publie ses chiffres au-delà du
bruit (DEC-103, DEC-130).

## Frontière non Rust (DEC-042)

Jolt est écrit en C++. `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` cherche d'abord une bibliothèque qui en offre déjà
une interface sûre ; à défaut, il demande une crate-frontière, qui n'enveloppe que Jolt
et que le mainteneur autorise dans `tools/frontieres-autorisees.txt`. La logique de
`t3dd_physics` reste en Rust sûr.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : les lignes d'inspecteur d'un corps et de ses formes, l'affichage de débogage dans la vue 3D, la simulation en pause et pas à pas. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P5 doit montrer |
|--------|------------------------|
| D2 | La physique ne crée aucun thread : ses tâches passent par l'ordonnanceur du moteur. |
| D3 | La simulation physique ne bloque pas le rendu ; l'interpolation fournit des transformations lisses. |
| D4 | Aucune allocation par pas dans le chemin chaud côté moteur. |
| D12 | Positions en grande précision et besoins de la prédiction réseau prévus dès maintenant. |
| D16 | Les corps endormis ne coûtent rien. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-CPU-4, T-CPU-5, T-CPU-6 (appliquées à la physique) | — |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-4 scaling 1→8 cœurs | `bench/physique-scaling` | avec la charge physique |
| CMP-1 objets dynamiques | `bench/scene-objets-dynamiques` | désormais avec une vraie physique |
| C-10 images par seconde | `bench/scene-objets-dynamiques` | budget de C-10 (`docs/regles/05-criteres-chiffres.md`). Lu avec le C-11 de P3c : ce chantier ne change pas l'image (DEC-074) |
| C-5 scène immobile | `bench/scene-immobile-cpu` | corps endormis |
| C-1, C-2, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p5-physique` — un empilement et des requêtes de scène, par commandes.

## Surface de commande minimale

- corps : créer, détruire, lire et écrire position, vitesse, type, état de sommeil ;
- formes et matériaux : lister, attacher, modifier ;
- requêtes : lancer de rayon, balayage, recouvrement, avec résultat structuré ;
- simulation : pause, pas à pas, régler le pas fixe et la gravité ;
- diagnostic : nombre de corps actifs, d'îlots, de contacts ; affichage de débogage ;
- événements : contact, déclencheur, mise en sommeil, réveil.

## Points d'attention

Le design fixe le contrat que le moteur attend d'une physique. Points à traiter explicitement :

- l'échange de données entre le jeu et la physique, et la frame de retard qu'il peut
  introduire ;
- les requêtes de scène depuis plusieurs threads et leurs verrous ;
- le coût des composants de mouvement, qui interrogent la scène à chaque frame ;
- le déterminisme et le retour en arrière, dont P9 aura besoin ;
- ce qui dépend de la bibliothèque : les types de formes de Jolt et leur partage, les capacités fixes à
  réserver (corps, contacts), la détection continue des collisions, son contrôleur de
  personnage, et la correspondance entre nos couches de collision et celles que Jolt
  impose. Ces points se lisent dans la documentation de Jolt, pas ailleurs.

## Déroulé

1. Relire la spec ; lever les `[à vérifier]` décisifs.
2. Rédiger le design, relecture de conformité, **STOP-design**.
3. Après validation : implémenter par lots, mesurer.
4. Le rapport du chantier P5 (à écrire), puis **STOP-chantier**.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] Un test prouve que la physique ne crée aucun thread.
- [ ] C-4 et CMP-1 sont mesurés ; le rapport est déposé.
