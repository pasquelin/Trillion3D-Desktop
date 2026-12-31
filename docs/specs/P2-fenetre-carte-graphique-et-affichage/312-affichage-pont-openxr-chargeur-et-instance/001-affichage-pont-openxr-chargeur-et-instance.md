# 312 — `openxr-pont-L1`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : openxr 0.22.0, option loaded seule ; inscription (DEC-086)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `openxr-pont-L1`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (frontière OpenXR : chargeur, instance et son extension de liaison, attente d'image ; réponse 8 ; l'ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive))
- **Fichiers accordés en plus de la ligne du design** : `openxr` 0.22.0, option `loaded` seule ; inscription (DEC-086)
- **État** : **pas lancé** : attend la porte de P1 ; la liaison d'OpenXR est écrite par le §15.7 de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; pas avant la première fenêtre (DEC-256, lecture de l'agent qui conduit), et après les retouches de la conformité du §15.2 de `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Suivi du regard** | choisir l'appareil qui suit le regard | détecté | plateforme | oui | tout | spec 312 (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Casque au lancement** | allumer ou refuser le casque | celui branché | personne | non : lu au lancement | tout | spec 312 (issue 340) |

### Casque et réalité mêlée

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Départ en casque** | ouvrir le jeu dans le casque | si le projet est en casque | projet | oui | tout | spec 312 (issue 348) |
| **Service du casque** | choisir version, carte et parties refusées | auto | projet, plateforme | oui | tout | spec 312 (issue 348) |
| **Casque imité par le programme** | employer un casque inventé et rejouer ses gestes | non | personne | oui | tout | spec 312 (issue 348) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
