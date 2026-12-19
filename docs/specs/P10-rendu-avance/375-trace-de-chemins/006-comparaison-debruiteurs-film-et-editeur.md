# Tracé de chemins — 3.13 à 3.20 : référence et bruit, comparaison, passes, partage avec 022 et réseau en U, filtre du film, aperçu progressif, vue partagée, export web
Index : [003-trace-de-chemins-sommaire-et-validation.md](003-trace-de-chemins-sommaire-et-validation.md)

### 3.13 Ce qu'est une image de référence

Une image de référence du moteur est une image tracée en mode `reference`, sans débruiteur, dont le bruit
estimé (écart des deux demi-images, §3.5) est sous un seuil. Elle porte dans ses métadonnées : la scène et
son empreinte, la caméra, le mode, la géométrie (`same_as_view` ou `full_detail`), le nombre
d'échantillons, le bruit estimé, l'appareil, le commit. Une référence sans ces données n'est pas une
référence.

Elle sert à vérifier les rendus temps réel du moteur. Elle ne juge pas C-11 : la référence de C-11 reste
le rendu hors temps réel d'Unreal (DEC-075). Le banc `bench/trace-face-a-unreal` publie aussi l'écart
entre les deux références, pour savoir à quel point elles s'accordent.

### 3.14 La comparaison au temps réel (EX-4)

**Ce que fait `pathtrace.compare`.**

1. Il rend la vue en temps réel, au niveau demandé, après convergence de l'historique (le nombre
   d'images d'attente vient de `032`).
2. Il trace la même vue en `reference`, à géométrie égale si `isolate = lighting`.
3. Il compare les deux images **linéaires, avant la courbe de sortie**, à la même exposition manuelle,
   par HDR-FLIP (`024` §3.70 ; FLIP du module `measure` de `t3dd_test_scenes`).
4. Il compare aussi **chaque classe de chemin** (§3.15) à la passe temps réel qui la porte : lumière
   directe, diffus indirect, spéculaire indirect, émission, volume. Ainsi `370` voit l'erreur de son
   diffus indirect seul.
5. Il écrit la carte d'écart en image, et un rapport : moyenne, 95e centile, pire pixel, par classe.

**La règle du bruit.** Un écart ne se publie que si le bruit de la référence est petit devant lui : HDR-FLIP
moyen des deux demi-images au plus `pathtrace.compare.noise_ratio` fois l'écart mesuré (défaut 0,25).
Sinon, le rapport dit « référence trop bruitée » et le nombre d'échantillons qu'il faudrait, estimé par la
pente de la courbe de bruit. Un banc ne peut donc pas publier un écart qui n'est que du bruit.

**Mesure voisine.** La courbe de convergence publie aussi l'erreur relative quadratique (relMSE), courante
dans les articles. La stabilité d'une image à l'autre vient du module `measure` (`024` §3.70).

### 3.15 Les passes : classes de chemins, groupes de lumières, données du débruiteur (EX-11)

Chaque contribution porte deux étiquettes, connues à l'ajout :

- sa **classe de chemin** : `direct`, `indirect_diffuse`, `indirect_specular`, `transmission`, `emission`,
  `volume`, `subsurface` (liste fermée, une énumération) ;
- son **groupe de lumières** : un nom posé sur les lumières par l'auteur (`015`), `default` sinon.

Le travail de film choisit les plans à écrire. Chaque plan est un plan d'accumulation de `367` (somme et
poids). La somme de toutes les classes vaut l'image entière, au bruit de flottant près (essai
`path_classes_sum_to_beauty`). Même règle pour les groupes (`light_groups_sum_to_beauty`).

Données écrites pour le débruiteur, à la première surface non spéculaire : albédo, normale, profondeur,
vitesse exacte (celle de `014`, au point touché), identifiant d'objet. Les identifiants et la
composition par identifiants viennent de `014` (`render_ids`) ; ce design ne les refait pas.

### 3.16 Le partage avec `022`, et le réseau en U spatial

**Un seul cadre de débruitage.** Le cadre de débruitage du moteur est celui de `022` (§3.28 à §3.33),
dans la crate `t3dd_denoise`, propriétaire `022`. Il calcule une fois par vue la reprojection, la
validité d'historique, la coupure et l'âge par pixel. Ce design ne crée **ni crate, ni cadre, ni
espace de réglages** de débruitage. Il garde seulement deux étapes **hors temps réel** :

| Étape | Où elle tourne | Ce qu'elle lit du cadre de `022` |
|-------|----------------|-----------------------------------|
| réseau en U spatial | fin de l'accumulation d'une image de film ; paliers de l'aperçu immobile (§3.18) | rien : il lit la couleur, l'albédo et la normale du traceur |
| filtre du film (§3.17) | étape `denoise` du travail de film de `367` | reprojection et validité d'historique de `denoise_common` |

Le code de ces deux étapes vit dans `t3dd_path_tracer` (module `path_tracer`). L'aperçu temps réel
emploie le mode `path_traced` du cadre de `022` (§3.18).

**Ce que fait le réseau en U.** Il prend la couleur, l'albédo et la normale, et rend une couleur
débruitée.

**La forme.** Un réseau en U qui prédit directement la couleur, avec entrées auxiliaires. C'est la forme
d'Open Image Denoise, dont le code et les poids sont sous licence Apache-2.0 (`002` §6.1). Le réseau ne
prédit pas de noyaux (brevet US 10,475,165, `002` §6.2). Ses produits de matrices passent par le module
Slang commun `t3dd_matmul.slang` de `032` (`032` partie 011, lot L13) : aucune seconde écriture.

**Deux réalisations** du même réseau :

| Réalisation | Comment | Où | Statut |
|-------------|---------|----|--------|
| `unet_shader` | le réseau exécuté par nos shaders Slang, avec les poids publiés, en demi-précision, par `t3dd_matmul.slang` | toute carte, WebGPU compris | **défaut proposé** (Q-A) |
| `oidn_library` | la bibliothèque d'Intel, appelée par une crate-frontière `t3dd_oidn` | Windows, Linux, macOS | option ; dossier `unsafe` (DEC-083) au lot |

Les deux doivent donner un HDR-FLIP sous `pathtrace.denoise.parity_flip` entre elles sur les mires du
banc. Un écart plus grand est un défaut du lot.

**Plus tard.** Le moteur pourra entraîner ses propres poids à partir de ses images de référence. Ce
n'est pas un lot de ce design : c'est une question (Q-C).

### 3.17 Le filtre du film (débruitage temporel hors temps réel)

**Ce qu'il fait.** Il retire le scintillement d'une suite d'images de film débruitées une à une.

**Une étape à part du travail de film.** `367` pose la règle « une image ne dépend d'aucune autre ». Un
filtre qui lit les images voisines la casserait s'il tournait dans le rendu d'une image. Il tourne donc
dans une **étape à part** du travail (demande D-367-2) :

1. **`images`** : chaque image se rend seule, selon `367`. Son accumulation brute (somme, poids, deux
   demi-plans, données du débruiteur) est gardée, avec son empreinte.
2. **`denoise`** : le filtre passe sur des **plages d'images qui se recouvrent** de `k` images de chaque
   côté (`pathtrace.film_filter.radius_frames`). Chaque plage est un travail indépendant : plusieurs
   processus ou machines peuvent les prendre (plages de `367` §3.15).
3. **`encode`** : l'écriture des sorties finales.

La **fiche** d'une image débruitée nomme les empreintes des `2k` images voisines qu'elle a lues. Une image
voisine refaite (affinage de `367`) rend la fiche fausse : l'étape `denoise` refait alors les images dont
la fiche la nomme, et seulement elles.

**La méthode, à nous.** Une moyenne pondérée d'ordre zéro, en espace-temps :

1. Pour chaque pixel de l'image `n`, il prend les pixels des images `n − k` à `n + k`, suivis par la
   reprojection et la validité d'historique du cadre de `022` (vitesses exactes de `014`, aucun flot
   optique), enchaînées d'image en image.
2. Un voisin dont la surface diffère (identifiant, normale, profondeur) a un poids nul. Les reflets dont
   le mouvement ne suit pas la surface prennent une fenêtre réduite, décidée par la classe
   `indirect_specular`.
3. Le poids d'un voisin vient **seulement de la géométrie** (albédo, normale, profondeur, validité) **et
   des deux demi-images** (écart de leurs moyennes, normalisé par leur variance). Aucune distance entre
   patchs de couleur.
4. Aucune régression, d'aucun ordre.

**Le brevet US 10,096,088 (Disney, actif, échéance 2036-10-23).** Sa revendication 1, lue le 2026-12-19
sur la page publique, couvre une régression sur un voisinage de pixels dont les poids viennent, au moins
en partie, d'une distance entre **patchs de couleur**. Une moyenne non locale à poids de patchs de
couleur risque d'y entrer. Ce design prend donc la forme du point 3, sans patch de couleur. Le lot
`trace-de-chemins-brevets` lit la revendication entière et ses dépendantes ; **l'avis du conseil en
propriété industrielle passe avant le code** (DEC-161). Si le conseil admet les poids de patchs de
couleur, un banc les compare au repli du point 3 ; sinon le point 3 reste la méthode.

**Open Image Denoise 3.** Annoncé avec un débruitage temporel, et, selon un résumé non officiel d'un
exposé, un agrandissement de 1× à 3× `[à vérifier]` ; non publié au 2026-12-19. Avant toute évaluation,
le lot lit sa licence et ses brevets : **US 11,532,073 s'applique s'il est temporel et neuronal**, **US
10,475,165 s'il prédit des noyaux**. Ensuite seulement, `bench/trace-debruitage` le mesure.

### 3.18 L'aperçu progressif et interactif (EX-5)

**Vue immobile.** L'accumulation monte. Aux paliers 1, 2, 4, 8, … échantillons (`pathtrace.preview.denoise_steps`),
le réseau en U passe **sur une copie**, en calcul asynchrone, hors du chemin de l'image. La vue
affiche la dernière copie débruitée. L'artiste voit une image lisible après quelques échantillons. Unreal
montre du bruit jusqu'au 2 048e.

**Vue qui bouge.** Le traceur trace peu d'échantillons par image et confie le débruitage au **mode
`path_traced` du cadre de `022`** (demande D-022-5). Ce design n'a aucun filtre temps réel à lui, aucun
historique à lui, aucun réglage de filtre à lui : les réglages sont ceux du cadre de `022`. Sur Apple,
l'agrandisseur débruitant du système (MetalFX) passe par le module `gi_denoise_system` de `022` ; `022`
ajoute à sa politique une ligne « aperçu du tracé de chemins ». Il n'est jamais employé en `reference` ni
en `film` : il est fermé et non déterministe.

**La vue reste fluide.** Le budget des lots (§3.11) laisse sa part à l'interface. Un débruitage en cours
ne retarde jamais une image de l'éditeur.

### 3.19 La vue partagée chiffrée

La vue partagée montre le temps réel d'un côté du curseur et l'image tracée de l'autre. Au choix, elle
montre la carte HDR-FLIP en couleurs, et le chiffre moyen de chaque côté du curseur. Elle appelle
`pathtrace.compare` en continu, à chaque palier. Unreal a une vue partagée sans chiffre (TDC-F10).

### 3.20 Export web

| Fonction | À l'export web | Ce que fait l'export |
|----------|:---:|----------------------|
| traceur, mode `preview` | réduite | traversée exacte en calcul de `022` (pas d'interface de rayons dans WebGPU `[à vérifier]`) ; budget de lot réduit |
| modes `reference` et `film` | gardée | lents ; utiles à une page qui montre un produit |
| réseau en U `unet_shader` | gardée | même shader, sur WebGPU |
| bibliothèque d'Intel | perdue | aucun code natif dans le navigateur |
| aperçu qui bouge | selon `022` | mode `path_traced` du cadre de `022`, tel que l'export de `022` le garde |
| filtre du film | perdue | aucun travail de film dans le navigateur |
| plusieurs cartes, mode spectral | perdues | une seule carte ; RVB |
| guidage | réduite | mémoire bornée par la limite de WebGPU |

Une limite du web ne bride jamais le natif (DEC-060). Trillion3D a un traceur calqué sur Unreal (`002`
§8) : il ne donne aucune valeur ici.
