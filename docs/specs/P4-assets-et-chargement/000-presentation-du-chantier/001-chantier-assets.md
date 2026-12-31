# P4 — Pipeline d'assets

| | |
|---|---|
| **But** | Cook incrémental adressé par contenu, génération automatique de niveaux de détail et simplification des triangles par un simplificateur à nous, formats lisibles sans désérialisation, I/O natives asynchrones, streaming par priorité, rechargement à chaud. |
| **Specs d'entrée** | `018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` |
| **Références Trillion3D** | compilateur, format, cache et pages ; formats que le web accepte |
| **Designs à produire** | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P3d validé ; s'appuie sur P1 (document de scène), P3 (rendu), P3b (éditeur) |

## Techniques obligatoires (DEC-150)

Les techniques retenues pour ce chantier sont **verrouillées**. Elles sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md`. Un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet ou design | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| Chargement en continu | identité, cuisson hermétique, cache d'équipe, conteneur à blocs de 64 Kio, textures natives avec RDO, interface de lecture unique, gestionnaire de résidence, texture virtuelle à deux chemins, rétroaction, rechargement à chaud (T-IO-3 à T-IO-11, DEC-167) |
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | choix du format cuit sur mesures (T-DOC-7, DEC-154) |
| Matières et éclairage | cuisson des brins de cheveux, cartes dérivées, tables de matière, décalques cuits |
| Ombres | invalidation des ombres par flux de maillages |
| PNJ et navigation | cuisson des tuiles de navigation avec le cuit du monde, lecture asynchrone des tuiles (T-IA-4) |
| Physique | cuisson des formes (enveloppes convexes, maillages à arbre précalculé), des graphes de support de destruction et des carreaux de collision du terrain (T-PHY-3, T-PHY-13) |
| Animation | cuisson du codec de clips, des os correctifs, des visèmes et des contacts de pied ; reciblage au cook (T-ANI-1, T-ANI-6, T-ANI-8, T-ANI-13) |
| Film, industrie et réalité mixte | import glTF, USD, STEP et IFC, tessellation NURBS depuis la source exacte conservée, métadonnées de BIM, 3D Tiles ; licences contre `deny.toml` (T-CAO-1 à T-CAO-6, T-NON-20 ; DEC-182, DEC-183) |
| Audio | transcodage Opus au cook, segments audio dans le conteneur, sondes acoustiques cuites, paramètres modaux, matériaux acoustiques (T-AUD-5, T-AUD-8) |
| Interface en jeu | polices, icônes, courbes de glyphes cuites, tables de messages de localisation (T-UI-3, T-UI-10) |
| `372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` | paquet par cellule, descripteurs légers en mémoire projetée, clé de contenu des règles de génération, cuisson des tuiles de hauteur et de navigation, format des écarts de sauvegarde, décodeur 3D Tiles (T-MON-6, T-MON-7, T-MON-15, T-MON-18) |
| Effets visuels | cuisson des flipbooks à textures de mouvement et cartes de lumière, des explosions héros précalculées et des décalques cuits dans la texture virtuelle (T-EFX-11, T-EFX-13, T-EFX-16 ; DEC-202) |
| Code de jeu | rechargement par poignées des données de jeu (cartes d'entrées, définitions d'objets, graphes de dialogue et de quêtes), interface de stockage de sauvegarde par plateforme derrière un format d'octets unique (T-JEU-1, T-JEU-19 ; DEC-203, DEC-205) |
| `009-editeur/009-editeur-sommaire-et-validation.md` | index persistant incrémental lu sur instantané, cache d'import partagé par empreinte, vignettes en fond, projet utilisable avant la fin de l'indexation (T-EDI-10 ; DEC-210) |
| Export web | les deux chemins : cuisson d'un jeu de textures universel (Basis) en plus du natif, manifeste lisible sans système de fichiers ; chemin 2 : unités adressées par contenu, cache reconstruisible ; brevets de chargement en flux lus par le conseil avant le design (T-WEB-5, T-WEB-15, T-WEB-16, T-NON-69, T-NON-71 ; DEC-214, DEC-215) |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` | Identité des assets, formats runtime, import, cook incrémental adressé par contenu, graphe de dépendances, rechargement à chaud, génération des niveaux de détail et simplification des triangles au cook | `t3dd_asset`, `t3dd_import`, `t3dd_cook` |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` | I/O asynchrones natives, décompression, chargement sans blocage, streaming par distance et visibilité, budgets mémoire | `t3dd_io`, `t3dd_streaming` |

## Notions tirées de Trillion3D (DEC-057)

Le compilateur d'assets de Trillion3D est en Rust, déterministe, à cache adressé par
contenu : ces idées valent pour le natif, et `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` dit ce qu'il en retient. Ce
n'est pas un plafond : le pipeline natif vise plus haut (`docs/regles/11-trillion3d.md`).
Le natif a son propre simplificateur de maillages et sa propre hiérarchie de clusters,
à prouver par nos bancs (DEC-071).

Ce compilateur sert surtout à l'export web (P8b) : c'est lui qui prépare les assets du
jeu exporté (T3D-14), et l'export le lance comme un programme séparé (DEC-077). Pour
qu'il ait de quoi travailler, le cook conserve les sources triangulées : la géométrie
préparée pour Trillion3D Desktop ne s'importe pas telle quelle dans Trillion3D.

## Niveaux de détail et simplification au cook (DEC-138, DEC-071)

Le cook produit, pour chaque maillage, ses **niveaux de détail classiques** : génération
automatique d'une chaîne de maillages de plus en plus simples, et simplification des
triangles par **un simplificateur à nous** (DEC-071). `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` en conçoit un, avec ses attributs (normales, coordonnées de
texture, os et poids de peau), ses arêtes verrouillées, son erreur mesurée en pixels, et le
dit par la mesure (qualité à nombre de triangles égal, durée du cook). Il sert :

- aux objets que la géométrie virtualisée de P10 ne prend pas : personnages animés (P6b),
  transparence, feuillage (P6c) ; la hiérarchie de clusters de P10 s'appuie sur le même
  simplificateur ;
- aux appareils et aux niveaux de rendu sans géométrie virtualisée, dont l'export web ;
- au HLOD du monde (P6), qui regroupe et simplifie des cellules entières.

Le cook est incrémental : changer le réglage du simplificateur ne recuit que les maillages
touchés. Chaque seuil (erreur par niveau, nombre de niveaux, distances) est un réglage avec
un défaut (règle n°4), et la chaîne produite se lit sans désérialisation.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : le navigateur d'assets, l'import par glisser-déposer, l'état du cook et du streaming, les dépendances d'un asset. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

`docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` et `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` raccordent aussi le socle d'interface au pipeline : en P3b, `t3dd_ui` chargeait ses polices et ses images sans lui. Si ce raccord change `t3dd_ui`, il passe par un amendement validé de `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`.

Le format cuit d'une scène se conçoit ici, à partir du document de scène de P1 (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, DEC-066).

## Défauts visés

| Défaut | Ce que P4 doit montrer |
|--------|------------------------|
| D13 | Aucun chargement bloquant ; un asset cooké se lit sans désérialisation. |
| D10 | Un asset modifié ne recuit que ce qui en dépend ; il se recharge à chaud. |
| D1 | Charger ou décharger un asset ne passe par aucun ramasse-miettes. |
| D4, D15 | Le streaming ne provoque ni allocation dans la frame ni saccade. |
| D6 | Les pipelines dont un asset a besoin sont connus au cook et prêts au chargement. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-IO-1, T-IO-2 | T-CPU-7 |

Statut : Metal IO est mesuré ; io_uring et DirectStorage avec décompression GPU sont
conçus sans être mesurés (DEC-048). Le design isole chaque backend d'I/O derrière la même
interface.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-S2 chargement du niveau de référence | `bench/chargement-niveau` | < 2 s depuis le SSD interne, cache système vidé |
| Durée d'un recook après modification d'un asset | `bench/cook-incremental` | chiffre publié ; seuil proposé dans `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` |
| C-3 zéro compilation de pipeline | `bench/chargement-niveau` | après la fin du chargement |
| CMP-3, premier volet | `bench/scene-traversee` | la traversée complète vient en P6 |
| C-10 images par seconde | `bench/scene-traversee` | budget de C-10 (`docs/regles/05-criteres-chiffres.md`). Lu avec le C-11 de P3c : ce chantier ne change pas l'image (DEC-074) |
| C-1, C-2, C-6, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p4-assets` — importer, cuire, charger, modifier et recharger à chaud
un asset, le tout par commandes.

## Surface de commande minimale

- import : importer un fichier source, lister les importeurs ;
- cook : cuire un asset, un dossier ou tout le projet ; essai à blanc ; lire ce qui serait
  recuit et pourquoi ;
- registre : lister, chercher, lire les dépendances et les référents d'un asset ;
- chargement : charger, décharger, lire l'état et la priorité d'une requête ;
- streaming : lire les budgets, l'occupation, les requêtes en attente ;
- événements : fin de cook, asset rechargé, échec de chargement.

## Machine de référence

- Stockage : SSD NVMe interne.
- Pour mesurer C-S2, le cache de fichiers du système doit être vidé entre les essais ;
  la fiche du banc dit comment.

## Points d'attention

**Registre et cook**
- Règle : le cook ne charge et ne sauvegarde pas sur un seul thread, et ne répète pas le chargement par processus.
- Règle : aucune clé de donnée dérivée ne repose sur une version écrite à la main.
- Règle : un seul moteur d'incrémental, sans service externe obligatoire.
- Règle : le démarrage de l'éditeur ne se fie jamais à la seule date des fichiers.
- Règle : renommer un asset ne charge aucun des paquets qui le référencent.
- Règle : l'identifiant runtime d'un paquet n'est pas un hash de son nom ; une collision se
  détecte avant la mise en conteneur.

**Chargement et streaming**
- Règle : aucun chargement bloquant forcé, aucune étape de finalisation sur le thread de jeu,
  aucun ramasse-miettes au déchargement.

## Déroulé

1. Relire les specs ; lever les `[à vérifier]` décisifs.
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. Le rapport du chantier P4 (à écrire), puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] C-S2 est mesuré ; la durée de recook est publiée.
- [ ] Un asset se recharge à chaud sans redémarrage, par commande.
- [ ] Aucun chargement ne bloque une frame, test à l'appui ; le rapport est déposé.
