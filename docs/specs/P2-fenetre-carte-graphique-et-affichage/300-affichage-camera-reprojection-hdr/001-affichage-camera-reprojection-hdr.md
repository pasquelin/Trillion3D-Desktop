# 300 — `presentation-L4`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : remis par fenetre-L1 (011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md l'ancien texte `022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design` (archive) point 4) : le profil de sortie d'un éc

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `presentation-L4`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (caméra, reprojection, HDR)
- **Fichiers accordés en plus de la ligne du design** : **remis par `fenetre-L1`** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design` (archive) point 4) : le profil de sortie d'un écran (la carte de l'écran, elle, est lue par `presentation-L1`) ; `HdrCaps` de `t3dd_platform` n'a ni `profiles` ni `DisplayInfo::adapter`
- **État** : **pas lancé** : attend `gpu-L4b`, `gpu-L5`, `presentation-L2`, `frame-presentation-tardive`, `metal-pont-L2`, `vulkan-pont-L2`, `d3d12-pont-L2`, les premiers lots de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; l'écart de la caméra relue par la carte est accepté pour la porte (réponse 6)

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Éditeur en grande plage de lumière** | afficher l'interface sur un écran à grande plage et choisir sa clarté | non | personne | oui | code présent selon l'issue ; tout le réglage : sortie étendue éteinte dans l'éditeur | spec 300 (issue 333) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Grande plage de lumière** | allumer l'affichage étendu et choisir la clarté de l'interface | selon l'écran | personne | oui | sortie étendue présente dans `t3dd_present`, sans réglage | spec 300, 016 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Grande plage au lancement** | forcer ou refuser la grande plage de lumière | celle gardée | personne | non : lu au lancement | comme « Grande plage de lumière » | spec 300 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Clarté de l'écran étendu** | choisir la clarté maximale et le réglage du système | selon l'écran | personne | oui | clarté lue sur l'écran, sans réglage | spec 300, 011 (issue 341) |
| **Grande plage de lumière, valeurs avancées** | choisir clarté, courbe et espace de couleur | selon l'écran | personne, projet | oui | `present.final.tone_curve` ; ni clarté ni espace de couleur | spec 300 (issue 341) |
| **Clarté de l'interface sur l'image** | choisir mélange et finesse de l'interface | auto | personne, projet | oui | mélange fixe | spec 300 (issue 341) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
