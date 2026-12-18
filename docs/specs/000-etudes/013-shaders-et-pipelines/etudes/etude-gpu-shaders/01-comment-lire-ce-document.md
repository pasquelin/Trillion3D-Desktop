# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026) — partie 1/4
Index : [etude-gpu-shaders.md](../etude-gpu-shaders.md)

## Comment lire ce document

Chaque affirmation porte une marque :

- **source** : lue dans une page, un article, une présentation ou un fichier du dépôt ; le nom ou
  le lien est donné, la liste complète est à la fin ;
- **inférence** : mon raisonnement pour notre moteur, à confirmer par un banc ;
- **non vérifié** : lu dans un résumé, connu de mémoire, ou page inaccessible. Une piste, jamais un fait.

Règle sur les chiffres : **aucun chiffre ci-dessous n'a été mesuré sur notre moteur ni sur le M2 Max.**
Les chiffres viennent de tiers, avec leur matériel quand il est connu. Ce sont des mesures de
leurs scènes, pas des promesses pour les nôtres. Tout chiffre à nous viendra d'un banc de
`bench/`. L'app de référence n'est nommé que pour comparer (DEC-071).

Date de la recherche : 2026-11-18. **Limite de la recherche** : le budget de recherches web de
la session s'est épuisé avant la fin. Les sujets cherchés en dernier (convertisseur de
shaders d'Apple, binaires de pipelines de Vulkan, déchargement sur un second GPU, graphes de
travail de Vulkan, brevets) n'ont pas pu être confirmés ; ils sont marqués « non vérifié » et listés en
section 9. Aucune requête n'a contenu le nom du mainteneur, du projet ou du dépôt.

Vocabulaire minimal, expliqué une fois :

- **Bindless** : au lieu de « brancher » chaque texture et chaque tampon avant chaque dessin, on dépose
  tous les descripteurs (petites fiches qui décrivent une ressource) dans un grand tableau, et le
  shader lit la fiche par son numéro.
- **Barrière** : consigne donnée au GPU, « attends que la passe A ait fini d'écrire avant que la passe
  B lise ».
- **Render graph** : la liste des passes d'une image et des ressources qu'elles lisent ou écrivent ; il
  en déduit seul les barrières et la mémoire à partager.
- **Ressource transitoire** : une image ou un tampon qui ne vit que le temps de quelques passes ; deux
  transitoires qui ne vivent pas en même temps peuvent partager la même mémoire (alias).
- **PSO** (pipeline state object) : l'objet qui regroupe les shaders et l'état d'un dessin ; le créer
  coûte du temps, et un PSO créé en plein jeu provoque une saccade.
- **GPU à tuiles** : GPU qui découpe l'écran en tuiles et garde le travail de chaque tuile sur la puce ;
  c'est le cas des GPU d'Apple et de la plupart des GPU de téléphone.

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Les décisions qui cadrent l'étude

| Décision | Ce qu'elle impose ici |
|----------|----------------------|
| DEC-148 (règle d'or) | la machine du mainteneur n'est pas une référence ; toutes les plateformes à égalité : D3D12 (Windows, Xbox), Vulkan (Linux, Android), Metal (macOS, iOS), PlayStation par son interface ; tous les matériels : GPU séparé ou intégré, plusieurs GPU, mémoire séparée ou unifiée ; rien n'est supposé, tout se lit au démarrage ; **les trois backends sont implémentés en P2** |
| DEC-142 | aucune fonction absente : chaque technique dépendante du matériel a tous ses chemins écrits, choisis d'après les capacités lues, forçables par commande, bloqués et visibles là où le matériel manque ; table « capacité, chemin, repli, état » |
| DEC-141 | la machine de mesure est un plancher : le moteur monte avec le matériel (plusieurs GPU, unités de rayons, écrans rapides) |
| DEC-130 | tout gain lisible compte, on choisit toujours l'option la plus performante |
| DEC-083 / DEC-086 | `unsafe` seulement en dernier recours, après recherche web d'une solution qui s'en passe |
| DEC-026 | deux langages de shader, Slang (défaut) et Rust, vers une même forme intermédiaire |
| DEC-049 | la machine annonce Metal 4 ; le brief disait Metal 3 : l'écart est à mesurer |
| DEC-146, DEC-149 | rendu : écarte la famille ReSTIR (brevets) ; débruiteur MetalFX seulement en option |
| C-3, C-5, C-6, C-10 | zéro compilation de pipeline après le chargement ; scène immobile quasi gratuite côté GPU ; régularité ; 120 images par seconde |

### 1.2 La question

> Pour chacune des fonctions de la couche GPU (liaison des ressources, barrières, files,
> render graph, commandes générées par le GPU, mesh shaders, compilation, plusieurs GPU, plantages,
> rayons), quelle est la meilleure solution connue, sur chacune des trois API, qui permet de tenir
> 120 images par seconde avec une image réaliste ? Que prévoient déjà nos specs et nos briefs ? Que faut-il changer avant
> d'écrire les designs de P2 ?

Réponse en une phrase : **un seul modèle de moteur au-dessus de trois backends minces, où le
render graph, et non la couche GPU, porte la connaissance des dépendances ; un seul modèle de
liaison par tas de descripteurs et petites données poussées ; des files reliées par des
compteurs monotones ; chaque fonction récente (graphes de travail, mesh shaders,
rayons) écrite comme un chemin à côté d'un chemin de calcul indirect qui marche partout.**

---

