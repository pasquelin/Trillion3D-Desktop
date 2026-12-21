# P8b — Export web par Trillion3D

| | |
|---|---|
| **But** | Un projet Trillion3D Desktop s'exporte en jeu jouable dans un navigateur, par Trillion3D (chemin principal) ; plus tard, notre moteur tourne aussi lui-même dans le navigateur avec WebGPU (second chemin, DEC-215). |
| **Entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` (24 exigences, 21 questions). Aucune spec de l'app de référence : la référence est Trillion3D. |
| **Designs à produire** | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (par Trillion3D), puis `export-web-webgpu.md` (notre moteur dans le navigateur, DEC-215) |
| **Porte** | **STOP-design**. |
| **Dépend de** | P8 validé ; s'appuie sur P4 (assets sources), P6 (monde), P6b (animation, audio, interface), P7 (code de jeu, application native) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-affichage-latence.md` | l'heure d'affichage n'est pas demandable au navigateur, qui cadence |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | format de texture universel pour le web seulement (T-IO-7) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | chaque matière ramenée à ce que Trillion3D sait faire |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | palier d'export : atlas et cascades, pas de rayons |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | plafond propre à l'export du nombre de PNJ et de l'évitement sur CPU |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | réalité augmentée sur téléphone : ce que l'export peut offrir sur le web et ce qu'il bloque (T-XR-8 ; DEC-182) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | `AudioWorklet` (bloc de 128), spatial Web, limites des fils partagés (T-AUD-3) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | l'arbre d'interface devient éléments de page avec ARIA ; polices, emoji, texte tracé (T-UI-12) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | frontière d'API entre le jeu et le moteur en descripteurs de données, rechargement d'un module WebAssembly, même interface de mods des deux côtés (T-JEU-3, T-JEU-10 ; DEC-203) |
| `etude-editeur.md` | l'éditeur dans le navigateur n'est pas prévu avant P8b : la question y est rouverte ; interface d'extension WebAssembly commune à l'export (T-NON-61, T-EDI-18 ; DEC-210, DEC-209) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | deux chemins (DEC-215) : chemin 1, `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, liste des demandes à Trillion3D (T-WEB-21), table de correspondance, rapport (T-WEB-19) ; chemin 2, `export-web-webgpu.md`, tout le reste : deux binaires, compilateur de nuit isolé, serveur d'en-têtes, WebGPU par capacités, Slang vers WGSL, textures universelles, cache, navigateurs garantis ; analyse statique et profil web (T-WEB-1 à T-WEB-21, T-NON-62 à T-NON-73 ; DEC-211 à DEC-215) |

## Ce que le mainteneur a décidé

- Un jeu s'exporte **en application native** : c'est le chemin principal, livré en P7.
- L'export **vers le web est prévu, par Trillion3D** (DEC-020).
- Le web ne contraint pas le moteur natif : **toute conversion se fait à l'export**
  (DEC-025).
- La logique de jeu en Rust est **compilée en WebAssembly**, pas traduite en TypeScript
  (DEC-041).
- Le moteur natif est bien plus puissant que le moteur web : **on bride à l'export**,
  selon ce que Trillion3D sait faire (DEC-057). Une commande dit ce qui sera gardé,
  réduit ou perdu, avant tout export.
- L'ajout nécessaire à Trillion3D est décrit dès P7 ; le mainteneur le réalise (DEC-055).
- Trillion3D est **une cible d'export, comme le serait une autre plateforme** (DEC-060) :
  le moteur garde ses noms partout, et c'est l'export qui traduit vers ceux de
  Trillion3D.

La place de ce chantier, après l'éditeur, est un choix de préparation (DEC-032). Le
mainteneur peut l'avancer ou le reculer.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` | Sous-ensemble exportable, formats pivots, conversion du document de scène vers le document de niveau de Trillion3D, des assets, des matériaux, de l'interface et de la logique de jeu ; **table de correspondance** entre nos commandes, nos types et nos réglages et ceux de Trillion3D ; rapport de ce qu'un export perd ; lancement du jeu exporté | `t3dd_export_web` |
| `export-web-webgpu.md` | Second chemin (DEC-215) : notre moteur compilé en WebAssembly, rendu par WebGPU ; deux binaires (DEC-211), compilateur de nuit isolé (DEC-212), navigateurs garantis (DEC-213), textures universelles (DEC-214) ; ce qui est bloqué et visible faute de capacité du navigateur (DEC-142) | `t3dd_export_webgpu` |

## Ce que l'étude de Trillion3D a établi

**Ce qui rend l'export faisable**

- Le niveau de l'éditeur Trillion3D est un document JSON versionné ; son compilateur lit
  des formats d'échange courants.
- Ce compilateur est écrit en Rust, à cache déterministe adressé par contenu. L'export le
  lance comme un programme séparé (DEC-077) : rien de lui n'est lié ni copié dans ce
  dépôt. Il contient un simplificateur de maillages repris de l'app de référence ; c'est l'outil de
  Trillion3D, il reste chez lui.
- Un jeu exporté est un dossier statique ; le SDK s'utilise sans l'éditeur.
- La physique de Trillion3D est Jolt ; celle du moteur natif aussi, par des bindings
  choisis en P5 (`04-stack-imposee.md`). Même bibliothèque ne veut pas dire mêmes
  réglages : l'export les fait correspondre.

**Ce qui le rend difficile**

| Obstacle | Conséquence pour le design |
|----------|----------------------------|
| Trillion3D n'a aucun chemin pour de la logique de jeu en Rust : ses scripts sont du TypeScript sur le fil principal. | Le mainteneur a tranché (DEC-041) : la logique est compilée en WebAssembly, pas traduite. Il faut ajouter à Trillion3D un chargeur de module et la liste des appels que le jeu peut faire au moteur ; un pont généré relie le module à la page. Le design décrit cet ajout et le liste comme demande au mainteneur (T3D-12, DEC-055). |
| La géométrie virtualisée de Trillion3D Desktop n'est pas importable telle quelle. | L'export repart des sources triangulées et laisse Trillion3D recompiler. |
| Les shaders du projet n'ont aucune voie vers Trillion3D. | Seuls les matériaux décrits en données s'exportent ; un shader sur mesure est signalé comme perdu. |
| Le moteur de Trillion3D n'a pas d'interface de jeu : son éditeur la rend dans la page. | L'interface de `t3dd_ui` est convertie vers ce modèle à l'export. |
| Certains sujets n'existent pas côté web. | Le rapport d'export les liste ; rien n'est perdu en silence. |

Les versions de formats et le commit de Jolt du cache physique sont à vérifier par le
design. La licence de Trillion3D n'est pas un obstacle (DEC-038).

**Ce que l'étude ne donne pas.** Sa section des limites le liste : les schémas du monde,
du terrain, de la végétation et de la partition ne sont pas lus ; aucun exemple complet
de document de niveau ; aucune description champ par champ des fichiers produits par le
compilateur ; aucune interface pour de la logique de jeu en Rust. Trillion3D renomme en
ce moment son vocabulaire : l'étude se remet à jour au début du chantier (T3D-11), et la
table de correspondance se construit sur les noms du moment.

**Les budgets du web sont des règles de l'export.** Mémoire WebAssembly, budget GPU,
nombre de corps physiques : l'export les vérifie, réduit ou signale. Ils ne limitent
jamais le jeu natif (T3D-3).

## Dans l'éditeur (DEC-063)

Ce chantier livre son panneau : ce qui sera gardé, réduit ou perdu avant tout export
(T3D-8), le lancement de l'export et son suivi. Le design le décrit dans sa section
« Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P8b doit montrer |
|--------|-------------------------|
| D13 | L'export ne bloque pas l'éditeur ; il est annulable et rend sa progression. |
| D10 | Un réexport ne reconvertit que ce qui a changé. |
| D11 | Un échec d'export laisse le projet intact. |

## Critères mesurés

| Critère | Mesure | Remarque |
|---------|--------|----------|
| Le jeu d'exemple exporté démarre dans un navigateur | test dédié | sur la machine de référence, navigateur WebGPU |
| Durée d'un export complet et d'un réexport | chiffre publié | — |
| Couverture de l'export | part des fonctions du jeu d'exemple qui survivent à l'export | chiffre publié, avec la liste de ce qui est perdu |
| C-1, C-8, C-9 | — | toujours mesurés |

Exemple : l'export de `examples/p7-jeu`.

## Surface de commande minimale

- vérifier : dire, sans rien écrire, ce qu'un export garderait et perdrait ;
- exporter : produire le dossier du jeu web, lire la progression, annuler ;
- lancer : servir et ouvrir le jeu exporté ;
- lire le rapport du dernier export.

## Déroulé

1. Relire la référence ; relire dans Trillion3D ce qu'elle laisse `[à vérifier]`.
2. Rédiger le design, avec la liste des demandes à Trillion3D ; relecture de conformité ;
   **STOP-design**.
3. Après validation, et après accord du mainteneur sur les demandes à Trillion3D :
   implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P8b.md`, puis **STOP-chantier**.

## Engagements reçus d'autres designs

- **L'entropie du navigateur, avant toute graine** (`core.md` amendement [`035-l-audit-du-code-du-socle-defauts-et-fusions`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/035-l-audit-du-code-du-socle-defauts-et-fusions.md) point 1, amendement
  40 ligne 9, décision du conducteur, DEC-090) : sur `wasm32-unknown-unknown`, la bibliothèque
  standard de Rust n'a pas de source du système, et `t3dd_collections::drawn_bits` y rend les
  mêmes tirages d'une exécution à l'autre d'une préparation (mesuré le 2026-12-07). Le programme
  hôte de l'export donne au moteur l'entropie du navigateur (`crypto.getRandomValues`) avant
  qu'aucune graine ne soit tirée : la graine des tables à graine, la graine de session (la
  façade) et le jeton du processus (`t3dd_command`), comme il la donne au jeton du lien. D'ici
  là, aucune version web du moteur n'est publiée.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] Le jeu d'exemple exporté démarre dans un navigateur.
- [ ] La commande de vérification liste ce qu'un export perd.
- [ ] Les graines et le jeton du processus tirés par le moteur web viennent de l'entropie du
      navigateur, avant toute table (essai : deux exécutions, deux graines différentes).
- [ ] Le rapport est déposé.
