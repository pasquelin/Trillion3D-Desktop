# Exemples

Un exemple exécutable par chantier. Aucun n'existe encore : chaque chantier livre le sien.

## Règles

- Un exemple se lance depuis le terminal et se pilote par commandes (règle n°3).
- Quand c'est possible, il tourne aussi sans fenêtre.
- Il est court : il montre ce que le chantier apporte, pas tout ce que le moteur sait
  faire.
- Il est compilé et lancé par la CI dès qu'il existe.

## Exemples prévus

| Exemple | Chantier | Montre |
|---------|:---:|--------|
| `p0-profilage` | P0 | des zones et un marqueur de frame visibles dans Tracy |
| `p1-simulation` | P1 | une simulation ECS sans fenêtre, pilotée par commandes |
| `p2-fenetre` | P2 | une fenêtre, un rendu bindless minimal, une caméra à late latching |
| `p3-scene` | P3 | une scène dense rendue par le GPU |
| `p4-assets` | P4 | importer, cuire, charger et recharger à chaud un asset |
| `p5-physique` | P5 | un empilement et des requêtes de scène |
| `p6-monde` | P6 | un monde partitionné traversé par une caméra scriptée |
| `p7-jeu` | P7 | un petit jeu en Rust modifié à chaud ; gabarit de projet de jeu |
| `p8-editeur-sans-fenetre` | P8 | une session d'éditeur complète par commandes |
| `p9-reseau` | P9 | un serveur et deux clients sans fenêtre |
| `p10-rendu-avance` | P10 | chaque système de rendu avancé activé par commande |
