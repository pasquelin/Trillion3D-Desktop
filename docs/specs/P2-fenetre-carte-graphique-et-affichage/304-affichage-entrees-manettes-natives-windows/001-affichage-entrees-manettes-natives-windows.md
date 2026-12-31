# 304 — `entrees-L4`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : rusty-xinput 1.3.0, admis par cargo deny

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `entrees-L4`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (chemins natifs)
- **Fichiers accordés en plus de la ligne du design** : `rusty-xinput` 1.3.0, admis par `cargo deny`
- **État** : **pas lancé** : attend `entrees-L2`, `entrees-L3`, `win32-pont-L1`, `apple-pont-L1`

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
| **Avis de manette branchée** | taire les avis de branchement | montrés | personne | oui | tout | spec 304 (issue 339) |

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Zone morte des sticks** | choisir forme, début et fin | rond, 0,2 à 1 | projet, personne | oui | tout | spec 304, 011 (issue 345) |
| **Courbe des sticks** | choisir la courbe de réponse | droite | projet, personne | oui | tout | spec 304, 011 (issue 345) |
| **Zones mortes des volants et manches** | choisir une valeur par axe | 0,05 | projet, personne | oui | tout | spec 304 (issue 345) |
| **Sortes d'appareils lus** | allumer manette, volant, manche, capteurs et borne | tous | projet, plateforme | oui | code présent selon l'issue ; tout le réglage : manettes décrites, aucune lecture par le système | spec 304 (issue 345) |
| **Appareils particuliers** | décrire les boutons d'un appareil inconnu | aucun | projet | oui | tout | spec 304 (issue 345) |
| **Marque de manette montrée** | montrer les bons boutons, ou une marque choisie | détectée | projet, personne | oui | tout | spec 304 (issue 345) |
| **Appareils permis sur une plateforme** | permettre manette, clavier et doigt | selon l'appareil | plateforme | oui | tout | spec 304 (issue 345) |
| **Attribution des manettes aux joueurs** | choisir quelle manette va à quel joueur | ordre de branchement | projet | oui | code présent selon l'issue ; tout le réglage : pas de joueur attribué | spec 304 (issue 345) |
| **Changement trop rapide d'appareil** | éviter le va-et-vient entre souris et manette | oui | projet | oui | tout | spec 304 (issue 345) |
| **Manette sans premier plan** `input.background` | lire la manette quand une autre fenêtre est devant | non | projet, personne | oui | le réglage existe ; le moteur ne lit aucune manette | spec 304 (issue 345) |
| **Vibration** | choisir la force ou éteindre | 1 | personne | oui | tout | spec 304 (issue 345) |
| **Gâchettes à effort** | borner force, place et vibration | bornes de l'appareil | projet, plateforme | oui | tout | spec 304 (issue 345) |
| **Voie de lecture des manettes** | choisir le service du système | auto | projet, plateforme | oui | code présent selon l'issue ; tout le réglage : aucune lecture de manette par le système | spec 304 (issue 345) |
| **Son de la manette** | choisir le niveau du casque, du micro et du haut-parleur | 1 | personne | oui | tout | (issue 345) |
| **Capteurs de la manette** | lire mouvement et pavé | oui | projet, personne | oui | tout | spec 304 (issue 345) |
| **Clavier lumineux** | choisir l'animation des touches lumineuses | éteint | projet | oui | tout | (issue 345) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Manettes sur téléphone** | permettre une ou plusieurs manettes | oui | projet, plateforme | oui | tout | spec 304 (issue 359) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
