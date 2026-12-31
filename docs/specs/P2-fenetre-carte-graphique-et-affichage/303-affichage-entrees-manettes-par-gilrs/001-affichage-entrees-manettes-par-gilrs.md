# 303 — `entrees-L3`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : gilrs 0.11.2 au Cargo.toml racine ; libudev admise (réponse 5), dite au rapport

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `entrees-L3`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (manettes par gilrs)
- **Fichiers accordés en plus de la ligne du design** : `gilrs` 0.11.2 au `Cargo.toml` racine ; `libudev` admise (réponse 5), dite au rapport
- **État** : **pas lancé** : attend `entrees-L1`

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Prise de la souris par le jeu** | choisir jamais, au départ, au clic ou pendant l'appui | au clic | projet | oui | le curseur sait se verrouiller (`locked`, par `window.set`) ; il manque le réglage | spec 303, 016 (issue 345) |
| **Souris gardée dans la fenêtre** | choisir jamais, en plein écran ou toujours | en plein écran | projet, personne | oui | le curseur sait rester dans la fenêtre (`confined`, par `window.set`) ; il manque le réglage | spec 303 (issue 345) |
| **Appareils d'entrée, valeurs avancées** | choisir voie de lecture, cadence et débranchement | auto | projet, plateforme | oui | code présent selon l'issue ; tout le réglage : aucune lecture de manette par le système | spec 303 (issue 345) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
