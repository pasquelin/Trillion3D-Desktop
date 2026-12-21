# Étude : les effets visuels d'un moteur de jeu (DEC-150)

> **Statut.** Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne
> décide rien, ne contient ni design, ni spec, ni code. Elle ne verrouille rien : les
> recommandations sont à trancher par le mainteneur. Tout chiffre est celui d'une source
> nommée, avec son matériel quand la source le donne ; aucun n'est une mesure de notre moteur.
> Les brevets sont résumés d'après des textes publics et ne forment pas un avis juridique.

**Marques utilisées.** **source** : lu sur la page, la publication ou la présentation citée.
**inférence** : mon raisonnement pour notre moteur. **non vérifié** : vu dans un résumé, dans une
page qui n'a pas pu être lue, ou de mémoire.

**Limite de cette étude.** Environ 40 appels web ont abouti (28 recherches, 11 lectures de
pages) ; deux recherches ont été refusées par la limite de la session. J'ai donc arrêté les
recherches là et j'écris avec ce que j'ai. Les sujets laissés sans recherche (éclairs, distorsion
de chaleur, effets d'écran, niveaux de détail d'effets, effets en réseau) reposent sur mes
connaissances et sur les études voisines, et sont marqués **non vérifié** ou **inférence**.
Aucune requête n'a contenu le nom d'une personne ni du projet : seulement des termes techniques.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md) | 466 | 3. L'état de l'art, technique par technique … 3.18 Effets déterministes pour le séquenceur et le rendu image par image |
| [06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md) | 81 | 6. Ce que les designs écrits et à venir doivent prévoir … 6.9 P3, P8, P9, P11 (pour mémoire) |
| [008-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-methode-brevets-et-jeux.md](008-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-methode-brevets-et-jeux.md) | 140 | 13. Mise à jour du 2026-12-18 : méthode, brevets lus, jeux récents … 15. Ce que font les jeux récents |
| [009-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-simulation-memoire-et-grilles.md](009-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-simulation-memoire-et-grilles.md) | 336 | 16. Simulation GPU : compactage, tri, mémoire … 21. Bancs ajoutés |
| [010-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-rendu-lumiere-et-resume.md](010-etudes-etude-effets-visuels-mise-a-jour-2026-12-18-rendu-lumiere-et-resume.md) | 310 | 22. Transparence des particules … 30. Questions pour le mainteneur |

> **Mise à jour du 2026-12-18 (DEC-323).** Les parties 008 à 010 complètent cette étude : revendication 1 de huit
> textes de brevets lue (008 §14, qui remplace §2.3), chiffres d'AVBOIT (010 §22), trois voies de grille creuse
> (009 §18), risque de pipelines par effet (009 §17), tri GPU sur Apple (009 §16.2), caches (009 §20), questions
> neuves (010 §30). En cas de contradiction, la partie la plus récente l'emporte.

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

### 1.1 Décisions qui bornent le sujet

| Décision | Ce qu'elle impose aux effets |
|----------|------------------------------|
| DEC-148 | la machine du moment n'est jamais une référence ; aucun effet ne suppose la mémoire unifiée, un nombre de cœurs, un seul GPU |
| DEC-142 | aucun effet n'est absent parce qu'une machine ne le porte pas : tous les chemins sont écrits, le choix se fait au démarrage d'après les capacités lues, un chemin sans matériel est bloqué et visible |
| DEC-173 | un répartiteur CPU/GPU déplace le travail qui sait tourner des deux côtés ; une tâche de l'ordonnanceur peut déclarer une version GPU ; jamais de relecture d'un résultat GPU dans la même image |
| DEC-174 | physique de jeu sur processeur ; physique d'effets (tissu, cheveux, débris, fluides) sur GPU, sans retour vers le processeur, avec repli visible |
| DEC-139 | les particules ont un design (`docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md`) dans P6, sous une spec à écrire |
| DEC-162 | transparence sans ordre à voxels adaptatifs en chemin principal, WBOIT en repli, après le banc B7 ; FLIP écrit par nous (BSD-3) |
| DEC-162, DEC-167 | brevets des études lus par un conseil en propriété industrielle avant la sortie commerciale |
| DEC-136 | retour en arrière et réplication : le jeu garde un résultat identique pour tous ; les effets sont cosmétiques |
| DEC-101, DEC-061 | tout est un module au choix ; licences de la liste blanche seulement |

Règles déjà retenues qui touchent les effets (`docs/regles/03-techniques-de-pointe/00-sommaire.md`) : T-RND-17
(transparence sans ordre, unifiée avec le brouillard local), T-RND-27 (décalques à grappes, un
seul empaquetage, plafond par cellule), T-PHY-9 (physique d'effets sur GPU, deux versions,
répartiteur), T-GPU et T-NON pour les familles voisines (couche GPU, déterminisme). **source**
(fichier de règles du dépôt).

### 1.2 Ce qui existe déjà et que cette étude ne refait pas

- `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` : l'OIT à extinction en voxels adaptatifs et son repli WBOIT
  (§ 2.11), les décalques à grappes (§ 2.12), le brouillard volumétrique local en froxels
  (§ 2.13). Je les prends comme acquis et j'ajoute ce que les effets en demandent.
- `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` : les particules sans vecteurs de mouvement posent problème à
  l'upscaler (ligne 323 de cette étude). Je précise ce qu'un effet doit écrire.
- `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` : destruction physique, fluides en particules (PBF, SPH, MPM) rangés en
  « effets GPU » (§ 2.8, § 2.13). Je ne refais pas la physique de destruction.
- `etude-monde-ouvert.md` : eau, océan, particules en repère monde dans un grand monde
  (origine flottante).
- `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` : séquenceur et rendu image par image (P6).
- `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/005-trillion3d-particules.md` : ce que fait Trillion3D, la cible de l'export web, avec ses
  limites : pools GPU, sprites, rubans, maillages, collision avec la profondeur, tri ; **pas**
  d'éclairage par les lumières de la scène, pas d'événements, pas de sous-émetteurs, pas de
  lumière émise (état lu le 2026-11-16 par cette étude de référence). **source** (étude du dépôt).

### 1.3 La question

Quelle combinaison d'effets, de formes de simulation et d'outils nous donne une image réaliste à
120 images par seconde sur toutes les plateformes, en dépassant ce que font les moteurs connus,
sans tomber dans un brevet actif, avec chaque chemin écrit même quand la machine du moment ne
peut pas le mesurer ? Et quels bancs écrire avant que `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` ne se valide ?

---

## 2. Les brevets d'abord

Méthode : recherche par sujet technique dans des bases publiques, puis lecture de la page quand
elle s'ouvre. **Je n'ai lu aucune revendication en entier.** Quand je ne résume que la
description ou un résumé de page, je le dis. Pour toutes les lignes, la mention « non tranché »
signifie : à faire lire par le conseil (DEC-162, DEC-167). Les dates d'expiration données par
une base publique y sont notées « hypothèse de la base, pas une conclusion juridique ».

### 2.1 Brevets relevés

| Brevet | Titulaire | Sujet (d'après la page lue) | Dates | Lecture | Effet sur nous |
|--------|-----------|-----------------------------|-------|---------|-----------------|
| US 9,940,689 | NVIDIA | simulation GPU de fluide sur grille creuse : le CPU **prédit** les briques de la grille que le fluide occupera à l'image suivante et met à jour une table virtuelle qui associe la mémoire GPU à des ressources en tuiles, avant la simulation | déposé 2015-11-02 ; accordé 2018-04-10 ; expiration estimée 2036-03-18 (hypothèse de la base) | revendication 1 résumée par la page ; texte intégral non lu | **touche directement** une simulation de fumée sur grille creuse qui alloue ses tuiles par prédiction du processeur : non tranché |
| US 10,580,198 | NVIDIA | rendu d'un fluide sur grille creuse : repérer les briques occupées, les **trier en seaux selon la profondeur**, dessiner seau par seau, **écarter** les pixels qui ont atteint un seuil de transmittance | priorité 2015-11-16 ; accordé 2020-03-03 ; expiration estimée 2037-06-21 (hypothèse de la base) | revendication 1 résumée par la page | touche le rendu de volume creux par seaux de profondeur avec arrêt anticipé : non tranché |
| US 12,651,098 | NVIDIA | « Particle simulations with sparse volumes » ; revendique la priorité d'une provisoire « Fast Fluid Simulation with Sparse Volumes on the GPU » | non lu (la page n'a pas pu s'ouvrir) | titre et filiation seulement | fluides en particules FLIP sur volumes creux : non tranché |
| US 12,064,688 | Activision | décalques : test des projections de décalques contre des **unités spatiales de plus en plus fines** de la vue, chaque niveau fin ne testant que les décalques qui coupent le niveau grossier au-dessus ; intersections par le théorème de l'axe séparateur | priorité 2020-12-30 ; déposé 2021-12-23 ; expiration estimée 2042-07-23 (hypothèse de la base) | description (résumé) lue ; revendications **non lues** | notre grille de décalques doit éviter une subdivision hiérarchique en cascade ; une grille à un seul niveau, déjà prévue (T-RND-27), s'en éloigne (**inférence**) : non tranché |
| US 7,692,647 | Microsoft | rendu de pluie : particules de pluie synthétiques construites à partir d'échantillons d'images de vraie pluie, masque de pluie ombré | accordé 2010-04-06 | fragments de revendications seulement | notre pluie ne part pas d'échantillons d'images de pluie réelle ; faible risque (**inférence**) : non tranché |
| US 6,989,840 | NVIDIA | transparence sans ordre : mélanger des informations de couleur et d'opacité de couches de profondeur dans un ordre prédéterminé | publication 2006 | texte non lu ; ancien, probablement expiré (**non vérifié**) | à confirmer expiré |

**Mise à jour du 2026-12-18.** La revendication 1 de US 9,940,689, US 10,580,198, US 12,064,688 est lue en entier ; celle de US 12,651,098 en extrait. NVIDIA a obtenu US 12,651,098 le 2026-06-09 et a publié une suite (US 2026/0397691) le 2026-12-10. Voir 008 §14.

### 2.2 Ce que la recherche n'a pas trouvé, et ce que cela ne prouve pas

Les recherches de brevets actifs sur les sujets suivants n'ont rien ramené (résultat de
recherche, non preuve d'absence) :

- particules GPU avec liste des mortes, liste des vivantes et dessin indirect : la technique est
  publique depuis au moins une présentation AMD/Microsoft de 2014 et un article de moteur de
  2017 (voir 3.1) ; c'est un **art antérieur**, et il rend peu probable un brevet valide sur
  l'idée d'ensemble (**inférence**) ;
- animation de planches d'images avec vecteurs de mouvement : outils d'artistes et documentation
  d'au moins trois moteurs ; aucun brevet vu ;
- collision de particules avec un champ de distance : documentée par un moteur ouvert et par un
  article de 2022 ; aucun brevet vu ;
- outil d'auteur d'effets par graphe de nœuds et modules : documenté par au moins quatre
  produits ; aucun brevet vu ;
- décalque projeté sur un maillage animé : tutoriels et fils de discussion ; aucun brevet vu ;
- collision de pluie ou de neige avec la profondeur de l'écran : aucun brevet vu hormis celui de
  Microsoft ci-dessus.

**Brevet manquant à lire avant tout** : la transparence à voxels adaptatifs (AVBOIT) a été
publiée par Activision au SIGGRAPH 2025 (voir 3.4). Je n'ai pas cherché si Activision ou
d'autres ont déposé sur la technique. DEC-162 en a fait notre chemin principal. **Le conseil
doit relire ce point avant P3** : non tranché. Le brevet sur les décalques ci-dessus vient du
même titulaire, ce qui rend la question plus pressante (**inférence**).

### 2.3 Règle que je propose

> **Remplacée le 2026-12-18 par 008 §14.3** (sept règles, après lecture des revendications).

Pour les effets : (1) aucune subdivision hiérarchique de la vue pour les décalques ; (2) aucune
simulation de fumée dont la mémoire creuse est allouée par **prédiction du processeur** (famille
US 9,940,689) ; (3) aucun rendu de volume par seaux de profondeur avec écart par seuil de
transmittance (famille US 10,580,198) tant que le conseil n'a pas lu ; (4) la pluie ne part pas
d'images de pluie réelle ; (5) la transparence à voxels adaptatifs passe par le conseil. Ces
choix sont des restrictions de conception, pas des interdictions pour le moteur : un chemin
écarté peut revenir si le conseil le libère.

---

## 3. L'état de l'art, technique par technique
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.1 Particules : simulation GPU, simulation CPU, émetteurs
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.2 Émetteurs, événements, sous-émetteurs, couplage au jeu
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.3 Collisions : profondeur, champ de distance, rayons
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.4 Tri, transparence, rendu des particules
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.5 Éclairage et ombres des particules
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.6 Fumée, feu, explosions : volumes, flipbooks, textures de mouvement
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.7 Simulation de fluides en temps réel (liquides, grande échelle)
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.8 Décalques : projetés, différés, en avant, sur maillages animés
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.9 Traces, rubans, traînées
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.10 Destruction visuelle (cosmétique)
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.11 Météo : pluie, neige, éclaboussures, humidité
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.12 Éclairs et lumières d'effets
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.13 Distorsion et chaleur
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.14 Effets d'écran
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.15 Outils d'auteur d'effets : graphes et modules
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.16 Budgets et niveaux de détail d'effets
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.17 Effets en réseau : cosmétiques, jamais autorité
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
### 3.18 Effets déterministes pour le séquenceur et le rendu image par image
[03-01-3-l-etat-de-l-art-technique-par-techni.md](003-etudes-etude-effets-visuels-l-etat-de-l-art-technique-par-techni.md)
## 4. Code ouvert et licences

Règle : seules les licences de `deny.toml` sont admises (DEC-061) ; aucune dépendance C++ ; tout en
Rust, shaders en WGSL ou en Slang. Pour chaque ligne : ce qu'on peut faire.

| Projet | Version et licence relevées | Admis ? | Usage conseillé |
|--------|----------------------------|:-------:|-----------------|
| Bevy Hanabi (particules GPU pour Bevy) | licence MIT ou Apache-2.0 ; dernière version trouvée 0.17 pour Bevy 0.17 ; l'ancienne 0.6 n'avait pas de version web faute de calcul **source** (page du dépôt, résultats de recherche) | licence oui | **lecture seule** : il est lié à l'ECS de Bevy, donc inutilisable tel quel (**inférence**) ; sert d'étalon d'architecture |
| NVIDIA Flow 2 (fumée, feu, grille creuse) | BSD-3 dans le dépôt PhysX 5 ; shaders en HLSL ; ancien dépôt « autre » **source** (articles de presse ; fichier de licence à relire) | licence oui | **lecture seule** pour comprendre ; ne pas copier ; **brevets NVIDIA hors licence de droit d'auteur** : une licence BSD-3 ne règle pas un brevet (**inférence**, à confirmer par le conseil) |
| OpenVDB (volumes creux) | relicencié Apache-2.0 en 12.0 ; anciens en-têtes NanoVDB en MPL-2.0 **source** (Phoronix, dépôt) | Apache oui, MPL non | **C++** : non utilisable. Seul le **format de fichier** nous intéresse (import de volumes cuits) ; un lecteur en Rust sûr reste à trouver ou à écrire (**non vérifié**) |
| Splash / WebGPU-Ocean (MLS-MPM + rendu espace écran) | licence non vérifiée **non vérifié** | à lire | référence d'algorithme, pas de reprise |
| luma.gl MLS-MPM 2D | experimental, WebGPU seulement ; ni rendu ni obstacles **source** | à lire | étalon seulement |
| Godot (particules, collisionneurs) | MIT (de mémoire, **non vérifié** ici) | oui si confirmé | lecture de la documentation pour le vocabulaire des fonctions |
| FLIP de NVIDIA (article) | article CGF ; implémentation GVDB | non | idée seulement ; nous écrivons le nôtre (DEC-162 : FLIP en Rust, BSD-3, pour l'outil de comparaison d'images, pas ce FLIP-là) |

Remarque de confusion à lever : le **FLIP** de DEC-162 est l'outil de **comparaison d'images**
(erreur perceptive) ; le **FLIP** de ce rapport est la méthode de **fluide** (« fluid implicit
particle »). Même sigle, deux sens ; dans les designs, écrire « FLIP-image » et « FLIP-fluide ».

---

## 5. Ce qui fera de nous les meilleurs

### 5.1 Les défauts à dépasser (relevés dans les sources)

| Concurrent | Défaut relevé | Notre réponse |
|------------|---------------|---------------|
| L'app de référence | collision GPU limitée à la vue | contrat de collision à quatre sources (3.3), carte du dessus, champ de distance |
| L'app de référence | translucidité sans ordre éteinte par défaut pour les particules ; limitée au modèle de shader 6 bureau, pas de mobile | transparence sans ordre par défaut dans notre chemin principal, WBOIT en repli (DEC-162), donc valable partout |
| L'app de référence | ombres de particules translucides cassées avec les ombres virtuelles | ombre portée par le volume de froxels (3.5) |
| L'app de référence | lumière de particule sans diffusion si l'intensité est nulle | lumières d'effets déclarées dans la grille de lumières, brouillard compris |
| L'app de référence | particules translucides lointaines non éclairées hors du volume | éclairage par la grille de lumières partagée |
| Unity | VFX Graph : calcul obligatoire, pas de repli processeur | repli processeur écrit (DEC-142) |
| Trillion3D | pas d'éclairage, pas d'événements, pas de sous-émetteurs | tous prévus |
| Tous | réfraction et distorsion mal mélangées à l'OIT | passe de distorsion à part (3.13) |
| Tous | rien de publié sur la reproductibilité à l'image près d'une simulation GPU | effets sans état et repères (3.18) |

### 5.2 La combinaison recommandée

1. **Un seul moteur de particules sur GPU** (listes mortes/vivantes, dessin indirect, événements
   en liste), **avec sa version processeur** (même description, grille réduite), géré par le
   répartiteur (DEC-173).
2. **Un seul volume de froxels** pour brouillard, translucidité sans ordre et densité des effets.
3. **Un contrat de collision unique** à quatre sources.
4. **Décalques en trois étages** : cuits, à grappes, en espace UV pour les animés.
5. **Fumée en trois paliers** : flipbooks à mouvement et cartes de lumière, sprites éclairés,
   grille 3D creuse.
6. **Météo en trois étages** : couches, particules proches, impacts et flaques.
7. **Budget d'effets en millisecondes**, par horodatage GPU, avec niveaux de détail à hystérésis.
8. **Effets déterministes** : graine, pas fixe, sans historique quand c'est possible, repères sinon.
9. **Réseau : événements, jamais particules.**
10. **Outil d'auteur à modules + graphe de valeurs**, compilation hors image.

### 5.3 Ce qui reste un pari (à mesurer)

- La transparence à voxels adaptatifs sur des nappes de fumée denses : mesurée par B7 (P3).
- Le calcul par tuiles contre la rastérisation : le seuil de recouvrement n'est pas connu.
- La grille creuse allouée côté GPU sans prédiction du processeur : coût de l'indirection et
  risque de brevet.
- Les lumières d'effets par tirage stochastique : qualité et bruit.
- Les décalques en espace UV sur personnages : mémoire par personnage.
- Le déterminisme entre GPU : possible seulement avec tolérance.

---

## 6. Ce que les designs écrits et à venir doivent prévoir
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.1 P1 (déjà en cours) : ce qu'il faut réserver
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.2 P2 : couche GPU
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.3 P3 : rendu
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.4 P3 : image complète
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.5 P5 : physique
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.6 P6 : animation, audio, interface, particules
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.7 P6 : séquenceur et film
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.8 P10 : rendu avancé
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
### 6.9 P3, P8, P9, P11 (pour mémoire)
[06-01-6-ce-que-les-designs-ecrits-et-a-venir.md](004-etudes-etude-effets-visuels-ce-que-les-designs-ecrits-et-a-venir.md)
## 7. Où le reste se range dans le plan

| Sujet | Chantier | Remarque |
|-------|:--------:|----------|
| socle de temps, graine, pas fixe d'effet | P1 | services du socle |
| dessin et calcul indirect, horodatages, tri GPU | P2 | |
| volume de froxels, grille de lumières, décalques à grappes | P3 | |
| transparence sans ordre, ombres des effets, collision par champ de distance | P3 | brevets avant |
| décalques cuits dans la texture virtuelle | P4 | cuisine d'assets |
| liste d'éclats, vents et explosions | P5 | |
| pluie, neige, océan et rivières | P6 | partage le vent et les cartes de hauteur |
| moteur de particules, rubans, lumières d'effets, outils | P6 | spec `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` |
| pistes d'effets, déterminisme film | P6 | |
| lancer de rayons, volumes de cinéma | P10 | |
| événements d'effets réseau | P9 | |
| aperçu d'effets, éditeur | P3, P8 | |

---

## 8. Les bancs de préparation à écrire avant de choisir

Chaque banc se lance sur la machine du moment (un seul à la fois), publie matériel, commande et
commit, et ne vaut que pour cette plateforme (DEC-148). Les chemins que la machine ne porte pas
sont écrits, validés à la compilation et marqués « conçus sans être mesurés » (DEC-142).

| Banc | Question | Mesure |
|------|----------|--------|
| `prep-particules-gpu` | listes mortes/vivantes avec atomiques contre alternatives (tri par préfixe) ; naissances en rafale ; dessin indirect | ms de calcul, ms de dessin, de 10⁴ à 10⁷ particules, un émetteur et 1 000 émetteurs |
| `prep-particules-rendu` | rastérisation matérielle contre calcul par tuiles contre demi-résolution | ms selon le recouvrement (1×, 8×, 32×), surdessin, qualité (erreur FLIP-image) |
| `prep-particules-transparence` | transparence à voxels adaptatifs contre WBOIT contre tri | ms et erreur FLIP-image sur une fumée dense ; partage avec B7 |
| `prep-collision-effets` | profondeur de vue, carte du dessus, champ de distance, rayons | ms, taux de particules perdues, erreur de position |
| `prep-fumee-grille` | simulation de gaz sur grille 3D, creuse allouée côté GPU, tailles 64³ à 256³ | ms par pas, mémoire, stabilité, rapport de coût à un flipbook |
| `prep-flipbook-mouvement` | flipbooks avec vecteurs de mouvement, cartes de lumière à six directions | qualité (FLIP-image), mémoire, coût du mélange |
| `prep-fluide-mpm` | MLS-MPM + rendu espace écran | particules par ms, pas par image, taille de grille, repli processeur |
| `prep-decalques` | grappes à un niveau, plafond par cellule, 10 à 1 000 ; décalques UV sur personnage | ms, plafond, mémoire (reprise de B9) |
| `prep-lumieres-effets` | milliers de petites lumières de particules dans la grille, tirage stochastique, fusion | ms, bruit, nombre de lumières |
| `prep-meteo` | pluie par couches contre particules, collision de carte du dessus, flaques | ms, mémoire, qualité |
| `prep-effets-determinisme` | effets sans état contre repères ; identité entre deux exécutions et entre GPU | écart pixel (FLIP-image), temps de saut |
| `prep-budget-effets` | budget en ms, niveaux de détail à hystérésis | stabilité du temps d'image, nombre de bascules |
| `prep-effets-cpu-gpu` | même effet sur GPU et sur processeur, avec et sans répartiteur (DEC-173) | ms des deux côtés, coût de transfert (mémoire unifiée ou séparée) |

Ces bancs ne se lancent pas sur Vulkan ni sur D3D12 ici ; les rapports le disent.

---

## 9. Par plateforme

DEC-148 : une colonne par plateforme, aucune n'est le cas général. Les cases « mesuré » n'existent
pas encore pour les effets ; tout est « conçu sans être mesuré » sauf mention.

| Sujet | Metal (macOS, iOS) | Vulkan (Linux, Android) | D3D12 (Windows, Xbox) | PlayStation | Plan de repli |
|-------|--------------------|--------------------------|------------------------|-------------|----------------|
| Particules GPU, dessin indirect | porté ; chemin de la machine du moment | porté | porté | par l'interface du constructeur, sous licence | processeur à budget réduit |
| Mesh shaders pour les nappes | lancement indirect absent sur la machine du moment (DEC-142) ; chemin plus capable écrit | selon l'extension | selon le niveau de shader | selon le kit | sprites rastérisés |
| Atomiques 64 bits | partiels sur la machine du moment (DEC-146) | selon le pilote | selon le niveau | selon le kit | deux écritures 32 bits |
| Calcul de fond à basse priorité | priorité de file à lire | priorités de file disponibles | priorités de file | selon le kit | tranches bornées dans la file de calcul (DEC-173) |
| Simulation de grille creuse | tuiles matérielles (texture éparse) à vérifier | texture éparse selon l'extension | ressources en tuiles | selon le kit | grille dense réduite |
| Transparence sans ordre à voxels | le modèle de shader exigé par l'app de référence pour sa version est « 6 bureau » **source** ; chez nous, WBOIT en repli (DEC-162) | idem | idem | idem | WBOIT |
| Lancer de rayons matériel (collision, ombres) | selon le matériel | selon l'extension | selon le niveau | selon le kit | champ de distance |
| Appareils mobiles (iOS, Android) | mémoire unifiée **ne doit pas** être supposée (DEC-148) ; budget d'énergie ; demi-résolution par défaut (**inférence**) | idem | n/a | n/a | niveau de détail bas |
| Navigateur (export web) | WebGPU : le moteur de Trillion3D a retiré WebGL2 le 2026-10-07 **source** ; pas de calcul de fond ; plafonds bas | idem | idem | n/a | on ne bride qu'à l'export |

Le principe : une table des chemins par effet (capacité demandée, chemin pris, repli, état) dans
chaque design, comme l'exige DEC-142. **Je ne donne aucun chiffre par plateforme** : aucune source
trouvée n'en donne qui soit comparable.

---

## 10. Ce qui n'est pas vérifié

- **(Corrigé le 2026-12-18 : voir 008 §14.)** **Aucune revendication de brevet lue en entier.** Seules les revendications 1 de deux brevets
  NVIDIA ont été résumées par la page d'une base publique ; le brevet Activision n'a été lu que dans
  sa description ; le brevet Microsoft par fragments.
- **L'absence de brevet** sur les particules GPU, les planches d'images, la collision par champ de
  distance, les graphes d'effets et les décalques sur maillages animés est un résultat de recherche,
  pas une preuve.
- **AVBOIT** (corrigé le 2026-12-18 : diapositives lues, voir 010 §22) : diapositives non lues (PDF illisible dans mon outil) ; aucun chiffre de performance ;
  statut de brevet non cherché.
- **Frostbite Emitter Graph** : diapositives non lues ; je n'ai que le résumé.
- **Article de Wickedengine (2017)** : lu seulement par le résumé des résultats de recherche (la
  page elle-même n'a pas pu s'ouvrir).
- **Wronski (2015)** : son remède précis n'a pas été lu ; je n'ai que l'énoncé du problème.
- **Chiffres rapportés** : le banc de calcul par tuiles (fil de discussion) est anecdotique ; les
  chiffres de Puget, de forum, de l'app de référence et du mobile sont des ordres de grandeur d'utilisateurs ;
  celui de WebGPU-Ocean est une déclaration d'auteur ; le « moins de 4 ms » contre « 10 ms » de
  l'article neuronal se contredisent. **Aucun n'est repris comme mesure.**
- **Licences** : Splash, WebGPU-Ocean, Godot (MIT de mémoire), lecteur Rust de VDB ; fichier de
  licence de Flow 2 à relire.
- **Éclairs, distorsion de chaleur, effets d'écran, réseau, niveaux de détail d'effets** : aucune
  recherche n'a abouti sur ces sujets (limite de la session). Ce sont des inférences.
- **Houdini, Embergen, dispositifs de simulation hors ligne, VDB en jeu** : non cherchés.
- **Unity strips, Horizon Zero Dawn, Naughty Dog (flipbooks par densité)** : non confirmés.
- **Dates** : la plupart des sources de moteurs sont des pages de documentation sans date lisible ;
  les travaux de 2006, 2007, 2010, 2014, 2015 sont **anciens mais restent la base** ; la
  publication la plus récente est l'AVBOIT du SIGGRAPH 2025 (12 août 2025) et un article arXiv
  d'avril 2026.

---

## 11. Dix recommandations

1. **Un seul moteur de particules GPU, avec listes mortes/vivantes, dessin indirect et événements en liste, et sa version processeur à grille réduite**, sous le répartiteur de DEC-173. Chantier : P6 (spec), P2 (indirect). Banc : `prep-particules-gpu`.
2. **Un contrat de collision à quatre sources** (profondeur de vue, carte du dessus, champ de distance, rayons), purement visuel, jamais de retour vers le jeu. Chantier : P3, P6. Banc : `prep-collision-effets`.
3. **Un seul volume de froxels pour brouillard, translucidité sans ordre et ombres portées des effets ; un seul empaquetage de lumières lisible par les effets.** P3, P3. Banc : reprise de B7 et B9.
4. **Transparence sans ordre en chemin principal, WBOIT en repli ; lecture des brevets d'Activision sur la technique avant P3.** P3. Banc : `prep-particules-transparence`.
5. **Décalques en trois étages** (cuits dans la texture virtuelle ; à grappes à **un seul niveau de grille** ; espace UV sur personnages), pour rester loin du brevet de subdivision hiérarchique. P3, P4, P6. Banc : `prep-decalques`.
6. **Fumée et feu en trois paliers** (flipbooks à mouvement et cartes de lumière ; sprites éclairés ; grille 3D creuse allouée côté GPU), explosions héros précalculées à la cuisine. P4, P6, P10. Bancs : `prep-flipbook-mouvement`, `prep-fumee-grille`.
7. **Fluides d'effet par MLS-MPM et rendu en espace écran, en module éteint par défaut, deux versions, sans retour**. P6. Banc : `prep-fluide-mpm`.
8. **Météo en trois étages** (couches, particules proches avec carte du dessus, impacts et flaques), mise à jour seulement quand une cellule ou un objet mobile change. P6, P6. Banc : `prep-meteo`.
9. **Budget d'effets en millisecondes mesurées par horodatage GPU, avec quatre niveaux de détail à hystérésis et plafonds signalés.** P2, P6. Banc : `prep-budget-effets`.
10. **Effets déterministes : graine par hachage, pas fixe, position sans historique quand c'est possible, repères d'état sinon ; événements (jamais particules) sur le réseau.** P1 (services), P6, P9. Banc : `prep-effets-determinisme`.

### Questions pour le mainteneur (recommandation en premier)

1. **Brevets des effets : confier au conseil la liste de 2.1 (cinq brevets) et l'AVBOIT avant P3 ?**
   *Recommandé : oui, avec la règle de 2.3 comme restriction de conception en attendant.* Autre
   option : ne rien restreindre avant l'avis.
2. **Fumée en grille 3D : l'écrire (palier haut) dès P6 ou la reporter à P10 ?**
   *Recommandé : l'écrire en P6 avec sa version processeur à grille réduite, bloquée là où le matériel manque (DEC-142), allocation côté GPU.* Autre : P10 seulement.
3. **Éclairage des particules : par la grille de lumières partagée (mêmes plafonds que les décalques), ou par un chemin à part ?**
   *Recommandé : grille partagée.* Autre : chemin à part plus simple mais qui double le coût.
4. **Décalques sur personnages en espace UV : accepter la mémoire par personnage avec plafond visible ?**
   *Recommandé : oui, plafond réglable, rendu-cible réutilisé.* Autre : décalques attachés aux os (glissent).
5. **Outil d'auteur : modules plus graphe de valeurs (recommandé), ou graphe seul à la manière de Frostbite/Unity ?**
   *Recommandé : modules + graphe de valeurs.* Autre : graphe seul.
6. **Fluides MLS-MPM en module éteint par défaut ?**
   *Recommandé : oui.* Autre : le laisser hors du premier jeu de modules et le sortir en P10.
7. **Éclairage neuronal de la fumée : le garder comme piste de recherche hors chemin principal ?**
   *Recommandé : oui.* Autre : l'ouvrir en chantier.
8. **Déterminisme du film : accepter que l'identité entre deux GPU soit à tolérance (FLIP-image), pas à l'octet ?**
   *Recommandé : oui, avec chemin sans atomiques ordonnés pour le film.* Autre : exiger l'identité à l'octet (pas réaliste sur GPU).
9. **Niveaux de détail d'effets : quatre degrés par défaut (plein, demi-débit, demi-résolution, flipbook) ?**
   *Recommandé : oui, réglables.* Autre : trois degrés.
10. **Lever la confusion « FLIP » : nommer « FLIP-image » (comparaison) et « FLIP-fluide » dans tous les documents ?**
    *Recommandé : oui.* Autre : laisser le contexte trancher.

---

*Sources principales (consultées pendant cette étude)* : documentation de l'app de référence sur la transparence
à voxels adaptatifs ; page et diapositives du cours « Advances in Real-Time Rendering in Games »
2025 (Activision, Drobot) ; page de recherche Activision ; page EA sur le graphe d'émetteurs
Frostbite (GDC 2018) ; page de la présentation EA sur le rendu volumétrique unifié (2015) ; article
de moteur sur la simulation de particules GPU (2017) ; documentation Godot sur les particules, les
attracteurs et les collisionneurs ; documentation Unity sur le VFX Graph ; dépôt Bevy Hanabi ;
articles et dépôts sur NVIDIA Flow ; page NVIDIA FlameWorks (GTC 2014) ; GPU Gems 3, chapitre 30 ;
arXiv 2604.03748 ; articles Codrops et 80.lv sur les fluides MLS-MPM ; billet « Fixing screen-space
deferred decals » (2015) ; diapositives de Tatarchuk sur la pluie (2006) ; billet sur des effets
déterministes pour les tests d'images ; documentation de reproductibilité du simulateur Isaac ;
pages de brevets de Google Patents, Justia et USPTO pour les brevets du chapitre 2.
