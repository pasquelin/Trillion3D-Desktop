# P5 — Physique

| | |
|---|---|
| **But** | Jolt branché sur l'ordonnanceur du moteur, sans pool de threads à lui, avec un pas fixe et une interpolation cohérents avec P1. |
| **Spec d'entrée** | `physique.md` |
| **Design à produire** | `physique.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P4 validé ; s'appuie sur P1 (ordonnanceur, ECS, pas fixe) |

## Design et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `physique.md` | Bindings Jolt, exécution des tâches de Jolt par l'ordonnanceur du moteur, corps et formes comme composants ECS, requêtes de scène, événements, pas fixe et interpolation, déterminisme | `t3dd_physics` |

Le choix des bindings (crate existante ou bindings maison) se fait dans le design, avec
la version de Jolt visée et sa licence.

## Frontière non Rust (DEC-042)

Jolt est écrit en C++. `physique.md` cherche d'abord une bibliothèque qui en offre déjà
une interface sûre ; à défaut, il demande une crate-frontière, qui n'enveloppe que Jolt
et que le mainteneur autorise dans `tools/frontieres-autorisees.txt`. La logique de
`t3dd_physics` reste en Rust sûr.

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
| CMP-1 objets dynamiques | `bench/cmp-objets-dynamiques` | désormais avec une vraie physique |
| C-5 scène immobile | `bench/scene-immobile-cpu` | corps endormis |
| C-1, C-2, C-6, C-8 | — | toujours mesurés |

Exemple : `examples/p5-physique` — un empilement et des requêtes de scène, par commandes.

## Surface de commande minimale

- corps : créer, détruire, lire et écrire position, vitesse, type, état de sommeil ;
- formes et matériaux : lister, attacher, modifier ;
- requêtes : lancer de rayon, balayage, recouvrement, avec résultat structuré ;
- simulation : pause, pas à pas, régler le pas fixe et la gravité ;
- diagnostic : nombre de corps actifs, d'îlots, de contacts ; affichage de débogage ;
- événements : contact, déclencheur, mise en sommeil, réveil.

## Points d'attention tirés de la spec

La spec décrit le contrat que le moteur attend d'une physique, vu à travers Chaos. Le
design reprend ce contrat, pas l'implémentation. Points à traiter explicitement :

- l'échange de données entre le jeu et la physique, et la frame de retard qu'il peut
  introduire ;
- les requêtes de scène depuis plusieurs threads et leurs verrous ;
- le coût des composants de mouvement, qui interrogent la scène à chaque frame ;
- le déterminisme et le retour en arrière, dont P9 aura besoin.

Voir `docs/specs/physique.md` pour le détail.

## Déroulé

1. Relire la spec ; lever les `[à vérifier]` décisifs.
2. Rédiger le design, relecture de conformité, **STOP-design**.
3. Après validation : implémenter par lots, mesurer.
4. `docs/rapports/RAPPORT-P5.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] Un test prouve que la physique ne crée aucun thread.
- [ ] C-4 et CMP-1 sont mesurés ; le rapport est déposé.
