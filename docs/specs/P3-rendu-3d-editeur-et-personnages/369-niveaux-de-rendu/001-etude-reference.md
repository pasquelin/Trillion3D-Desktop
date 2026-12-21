# Spec — Niveaux de rendu (scalabilité), choix automatique, résolution dynamique et budgets

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 (sujet neuf, DEC-360 ; DEC-034, DEC-141, DEC-146, DEC-148, DEC-323, DEC-332, DEC-348 appliquées) |
| **Modules de l'app de référence parcourus** | Engine (scalabilité, réglages utilisateur du jeu, profils d'appareil, résolution dynamique), Core (variables de console, lecture des fichiers de configuration), RenderCore (budgets de mise à l'échelle), Renderer (banc de mesure du GPU, budgets des ombres virtuelles, de Nanite et de la translucidité), SynthBenchmark, ApplicationCore (indices de performance), Landscape, MovieSceneCapture, MovieSceneTracks, UnrealEd (surveillance de performance, panneau de scalabilité), greffons de sélection de profil d'appareil, configuration livrée (scalabilité de base, de Android et de iOS, profils d'appareil) |
| **Design associé** | à écrire dans ce dossier (`*-sommaire-et-validation.md`) ; la crate `t3dd_render_levels` désigne `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (chemin à aligner, section 15) |

## 1. Périmètre

Cette spec décrit le **système de qualité** de l'app de référence : ses douze groupes de réglages, ses cinq paliers, la configuration livrée qui donne les valeurs de chaque palier, le choix du palier par défaut (profil d'appareil, banc de mesure), l'état sauvegardé de l'utilisateur, le palier « temporaire », la résolution dynamique et ses budgets, et l'usage du palier le plus haut pendant la capture d'un film.

Elle sert à écrire la spec `niveaux-de-rendu` : les cinq niveaux communs à tout le moteur (DEC-348), le niveau sans plafond du film (DEC-146), leurs valeurs par sous-système, le choix selon la machine et les budgets. Les specs voisines renvoient leurs valeurs par niveau à cette spec : éclairage et matières (`015`), ombres, ciel et image (`024`), image temporelle (`032`), particules (R-PTC-11), terrain et végétation (`030`). L'étude lit leurs tables ; elle n'en fixe aucune valeur.

Hors périmètre, couvert ailleurs :

| Sujet | Où |
|---|---|
| Le registre des réglages : sources, priorités, profils, sélecteurs, faits, limites | `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages` (design `163`, DEC-034) |
| La boucle de résolution dynamique et l'agrandisseur temporel | `032-image-temporelle-et-montee-en-resolution`, partie `012` (frontière à trancher, Q-9) |
| Le contenu d'un réglage de rendu (cascades, tirages, sondes…) | la spec de son module |
| Le rendu de film image par image (accumulation, sous-échantillonnage) | séquenceur et film, P6 (greffon de rendu de film : non lu) |
| La présentation, le plafond d'images, la synchronisation verticale | `011-affichage-a-l-ecran-et-latence` |

Plateformes lues : macOS, Windows, Linux, puis Android et iOS pour les profils d'appareil. Les consoles et la réalité virtuelle ne sont lues que par leurs traces dans la configuration de base. OpenGL et D3D11 sont ignorés.

## 2. Rôle du système

L'app de référence veut un seul bouton « qualité » pour le joueur et pour l'auteur, sans que chaque module invente le sien. Responsabilités :

1. **Déclarer** douze groupes de qualité : résolution, distance de vue, anticrénelage, ombres, illumination globale, reflets, post-traitement, textures, effets, feuillage, ombrage, terrain. Chaque groupe a cinq paliers, numérotés de 0 à 4.
2. **Traduire** un palier en valeurs : chaque groupe a, par palier, une section de la configuration livrée qui pose des dizaines de variables de console, de tout module.
3. **Choisir** le palier de départ : un profil d'appareil (mobiles, consoles), un banc de mesure lancé à la main, ou le défaut du code.
4. **Persister** les choix de l'utilisateur dans son fichier de réglages, groupe par groupe.
5. **Appliquer** un changement : écrire les variables des groupes dont le palier change, puis diffuser un événement.
6. **Poser** un palier **temporaire** (mode d'économie d'énergie d'un mobile) sans écraser le choix de l'utilisateur.
7. **Adapter** la résolution pendant le jeu, selon le temps de carte mesuré : une boucle de résolution dynamique et quelques budgets annexes.
8. **Monter** tous les groupes au palier le plus haut pendant la capture d'un film, puis restaurer.

Le reste du moteur dépend de ce système de deux façons. La plupart des modules lisent leurs variables, que le palier a déjà posées. Quelques modules (terrain, séquenceur) lisent le **numéro** du palier d'un groupe.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|---|---|---|
| Scalability, quality levels | niveaux de rendu | cinq paliers : Low (0), Medium (1), High (2), Epic (3), Cinematic (4) |
| Scalability group | groupe de réglages | douze ; chacun a son palier propre ; « tous égaux » = un niveau global |
| Resolution quality | qualité de résolution | n'est pas un palier : un pourcentage entre 0 et 100 |
| Device Profile | profil d'appareil | jeu de valeurs choisi par un module de sélection ; peut poser des paliers de groupe |
| Synthetic benchmark, performance index | banc de mesure, indice de performance | un indice CPU et un indice GPU ; 100 = « bon matériel moyen » |
| Dynamic Resolution | résolution dynamique | change la fraction de résolution selon le temps de carte |
| Screen Percentage | fraction de résolution | statique (réglage) ou dynamique |
| Temporal Super Resolution (TSR) | agrandisseur temporel | voir `032` ; porte ses propres valeurs par palier |
| Game User Settings | réglages de l'utilisateur du jeu | portent le palier, la résolution, la résolution dynamique |
| Console variable | variable de console | le canal unique de toutes les valeurs de qualité |
| Temporary quality levels | paliers temporaires | couche posée par-dessus, avec sauvegarde et restauration |
| Preview platform | aperçu d'une autre plateforme | dans l'éditeur : applique les paliers d'une autre plateforme |
| Movie capture, cinematic scalability | capture de film au palier le plus haut | option vraie par défaut |

## 4. Flux de bout en bout

### 4.1 Démarrage d'un jeu ou de l'éditeur (cas nominal)

1. Le système de qualité s'initialise sur le fil du jeu. Les onze groupes à paliers prennent le palier **3** (Epic) par défaut, valeur du code. La qualité de résolution vaut **0**, ce qui veut dire « ne rien toucher : garder la fraction du projet ». Chaque groupe applique la section de son palier 3.
2. Le **profil d'appareil** de la machine est choisi. Sur Windows, le module de sélection ne lit que l'interface de rendu ; les profils Windows, Mac et Linux ne posent **aucun** palier (lu). Sur iOS, un tableau lie 82 noms de modèles à quatre profils de palier (Low, Mid, High, Epic). Sur Android, 71 profils nommés d'appareil héritent des quatre mêmes profils de palier ; les règles qui choisissent l'un d'eux (puce, modèle, GPU) ne sont pas lues `[à vérifier]`.
3. Si le profil pose un palier de groupe, ce palier est appliqué à la priorité de la scalabilité (un utilisateur peut encore le changer). Les autres variables du profil sont posées à la priorité du profil, **au-dessus** de celle des paliers.
4. L'état de l'utilisateur est lu dans son fichier de réglages (section des groupes). Il remplace les paliers déjà posés, groupe par groupe.
5. Les variables de console des fichiers et de la ligne de commande passent en dernier.
6. Aucun banc ne tourne. Sur un PC ou un Mac sans fichier de l'utilisateur, la machine démarre à **Epic partout**.

### 4.2 Banc de mesure lancé à la main (éditeur, ou appel du jeu)

Personne ne le lance au démarrage : une recherche dans tout le code n'a trouvé que quatre déclencheurs, tous manuels (bouton « Auto » du panneau de scalabilité, commande de console, bouton « Appliquer » du moniteur de performance, appel direct d'un jeu).

1. Le banc CPU exécute deux petits calculs à un seul fil (lancer de rayons dans une scène simple, fractale de Julia). Il les répète autant de fois que la charge demandée (10 par défaut). Le code annonce moins d'une seconde.
2. Le banc GPU dessine sept séries de passes de test : bruit à forte charge de calcul, texture, texture dépendante, remplissage seul, bande passante, deux séries de débit de sommets. Il fait **trois tours d'échauffement** à 15 % de la charge. Si le dernier tour dure plus d'une seconde, le test complet est **sauté** pour ne pas déclencher la détection de blocage du pilote.
3. Chaque série donne un temps normalisé. L'indice d'une série vaut 100 × temps de référence / temps mesuré. L'indice du GPU est la moyenne pondérée des séries.
4. Pour chaque groupe, une ligne de la configuration livrée dit quel indice compte (CPU, GPU, ou le plus bas des deux) et trois seuils. Le palier est le nombre de seuils que l'indice atteint, donc de **0 à 3**.
5. Le résultat est appliqué et sauvegardé. Dans l'éditeur, le moniteur de performance ne propose que des paliers **plus bas** que les actuels.

### 4.3 Le joueur change de palier en jeu

1. Le panneau d'options remplit le palier global (tous les groupes) ou un groupe. Les valeurs sont **bornées** : un palier hors bornes est ramené à 0 ou 4 sans message.
2. Le système compare le nouvel état à l'actuel. S'il est identique, il **n'écrit rien et ne diffuse rien**.
3. Sinon, chaque groupe changé écrit sa variable de palier. Un rappel applique alors la section du palier : toutes ses variables passent à la priorité des paliers.
4. Un événement part vers qui l'écoute (le terrain marque tous ses composants pour une recréation du rendu).
5. Le panneau applique les réglages dans **un seul contexte de recréation** de l'état de rendu de **tous** les composants, puis sauvegarde le fichier de l'utilisateur.

### 4.4 La résolution dynamique, image par image

Elle est **éteinte par défaut**. Quand elle est active, elle remplace le réglage statique de résolution.

1. Chaque image publie ses temps : fil du jeu, fil de rendu et temps total de la carte, lu par requêtes d'horodatage, **une à plusieurs images plus tard**.
2. Un historique circulaire garde 16 images. Pour chaque image du plus récent au plus ancien, le système calcule une fraction « qui aurait tenu le budget » : racine carrée de (temps visé / temps mesuré) × fraction employée. Le temps visé est le budget (33,3 ms) moins une marge de 10 %. Le modèle est **quadratique** : le coût suit le carré de la fraction.
3. Les fractions sont moyennées avec un poids qui baisse de 10 % par image de recul.
4. Si les deux dernières images dépassent le budget, c'est la **panique** : l'historique est effacé et la fraction change aussitôt.
5. Sinon, un changement doit dépasser 2 % de la fraction courante et attendre 8 images depuis le dernier. Une **montée** est amortie (fusion de 90 % vers la cible).
6. La fraction est bornée entre 50 % et 100 %, puis par les bornes de l'agrandisseur temporel.
7. Quatre autres budgets existent : tramage de Nanite (primaire et ombres), dessin de profondeur Nanite des ombres virtuelles, translucidité. Chacun a son modèle (linéaire ou quadratique) et son temps de budget. Tous ont un budget de **0 = éteint** par défaut. Le code des ombres virtuelles les dit « expérimentaux ».

### 4.5 Capture d'un film

Au début, si l'option est vraie (**vrai par défaut**), le système mémorise les paliers, met **tous** les groupes au palier le plus haut, et à la fin il les restaure. Le palier le plus haut n'est donc pas « sans plafond » : c'est le palier 4 de la table.

### 4.6 Chemins d'erreur et chemin « rien ne change »

- **Rien ne change** : même état demandé, ni écriture ni événement (4.3, étape 2). Sans rappel, aucune variable ne bouge.
- **GPU trop lent au banc** : test complet sauté (4.2). Les chiffres d'échauffement servent quand même, étiquetés « probablement inexacts » dans le journal.
- **Pas de requêtes d'horodatage** : sur un Mac ancien le code invente un indice de 100 (ou 16 et 33 sur les cartes à moins de 3 Go) ; ce chemin est **mort** sous cette version, Metal déclarant les requêtes présentes. Sur un autre système sans requêtes, les séries restent sans mesure et l'indice qui en résulte serait négatif, donc le palier 0 `[à vérifier]`.
- **Nom de variable faux dans une section de palier** : ignoré, ou variable « fantôme » créée en silence (section 9, CL-14).
- **Dynamic resolution impossible** : en stéréo, ou sur une interface qui ne la déclare pas ; l'état dit « non pris en charge ».

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|---|---|---|---|---|
| entrée | palier global ou palier d'un groupe | panneau d'options, console, éditeur, code | à la demande | douze valeurs + résolution |
| entrée | profil d'appareil | module de sélection, ligne de commande, console | au démarrage, ou forcé | peut poser des paliers et des variables |
| entrée | état sauvegardé | fichier de l'utilisateur | au démarrage et à chaque sauvegarde | section des groupes |
| entrée | indices CPU et GPU | banc de mesure | à la demande seulement | surcharge possible hors livraison |
| entrée | temps de carte par image | requêtes d'horodatage | chaque image | un à plusieurs images de retard |
| entrée | mode de résolution dynamique | réglage de projet (0, 1, 2) et réglage utilisateur | à la demande | défaut 0 : éteinte |
| sortie | valeurs de variables par groupe | tous les modules de rendu | à chaque changement de palier | priorité la plus basse de la chaîne |
| sortie | numéro de palier d'un groupe | terrain, séquenceur | à la demande | lu comme un indice |
| sortie | événement « paliers changés » | abonnés (terrain) | à chaque changement réel | sans test fin de ce qui a changé |
| sortie | fraction de résolution et bornes | rendu, agrandisseur temporel | chaque image | une par budget |
| sortie | état de la résolution dynamique | éditeur, jeu | à la demande | quatre états : actif, en pause, éteint, non pris en charge |

### 5.1 Qui l'emporte : le code ou la configuration livrée

| Valeur | Code | Configuration livrée | Ce qui l'emporte |
|---|---|---|---|
| palier de départ d'un groupe | 3 (littéral, un groupe le porte en toutes lettres) | aucun défaut ; profils mobiles : paliers 0 à 3 | profil d'appareil s'il pose le groupe, sinon le code |
| nombre de paliers | 5 (lecture seule) | les sections de base en ont 5 ; mobile en a 4 par groupe | le code fixe le nombre ; une section manquante n'applique rien `[à vérifier]` |
| seuils de choix automatique | 20 / 50 / 70 (CPU, GPU ou plus bas) | 18 / 42 / 115 (GPU) ou 18 / 42 / 105 (plus bas) pour onze groupes | **configuration**, sauf le terrain, qui n'a pas de ligne : le code gagne |
| fractions de résolution du banc | 100 | 50, 71, 87, 100, 100 | configuration |
| budget de résolution dynamique et bornes | 33,3 ms ; 50 % à 100 % ; marge 10 % ; 16 images ; 8 images ; 2 % | aucune ligne | code, seul |
| mode d'opération de la résolution dynamique | 0 (éteinte) | aucune ligne | code |
| paliers pendant un film | palier le plus haut (« relatif au maximum 0 ») | — | code |

### 5.2 La configuration livrée : valeurs par palier (0 à 4)

Les valeurs suivantes viennent de la configuration de base. Elles sont lues, pas mesurées. Les paliers sont dans l'ordre 0, 1, 2, 3, 4.

**Résolution.** Tableau du banc : 50, 71, 87, 100, 100 %. Préréglages nommés de l'éditeur : par défaut du projet (0), Performance 50, Équilibré 58,328, Qualité 66,662, Natif 100. Valeur maximale du système de qualité : 100.

**Anticrénelage** (réglages de l'agrandisseur temporel et d'un anticrénelage d'image) :

| Réglage | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| anticrénelage d'image, qualité | 0 | 1 | 3 | 4 | 5 |
| anticrénelage temporel, qualité | 0 | 1 | 1 | 2 | 2 |
| historique, en % de la sortie | 100 | 100 | 100 | 200 | 200 |
| qualité de mise à jour de l'historique | 0 | 1 | 2 | 3 | 3 |
| anti-scintillement de l'ombrage | non | non | oui | oui | oui |
| anticrénelage du rejet | 0 | 1 | 1 | 2 | 2 |
| champ de reprojection | non | non | oui | oui | oui |
| résurrection d'historique | non | oui | oui | oui | oui |
| format de l'historique en 11-11-10 bits | oui | oui | oui | oui | non |

**Distance de vue.** Échelle de distance 0,4 / 0,6 / 0,8 / 1,0 / **10,0**. Biais de niveau de détail des squelettes 2 / 1 / 0 / 0 / 0.

**Ombres** (le groupe porte aussi les lumières, le brouillard volumétrique, les capsules) :

| Réglage | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| qualité de filtrage | 0 | 3 | 5 | 5 | 5 |
| cascades du soleil, au plus | 1 | 1 | 4 | 10 | 10 |
| résolution maximale (carte, cascade) | 512, 512 | 1 024, 1 024 | 1 024, 2 048 | 2 048, 2 048 | 4 096, 4 096 |
| seuil de rayon | 0,06 | 0,05 | 0,04 | 0,01 | 0 |
| échelle de distance | 0,6 | 0,7 | 0,85 | 1 | 1 |
| champs de distance (ombres) | non | non | oui | oui | oui |
| brouillard volumétrique | non | non | oui | oui | oui |
| grille du brouillard (pixels × tranches) | — | — | 16 × 64 | 8 × 128 | 4 × 128 |
| ombres virtuelles : pages physiques | 512 | 512 | 2 048 | 4 096 | 8 192 |
| rayons par pixel (soleil, lumière locale) | 0, 0 | 4, 4 | 8, 4 | 8, 8 | 16, 16 |
| échantillons par rayon (soleil) | 2 | 2 | 4 | 4 | 8 |
| MegaLights, échantillons par pixel | 2 | 2 | 4 | 4 | 4 |
| MegaLights, sous-échantillonnage | 2 | 2 | 2 | 2 | 0 |

**Illumination globale** (Lumen, occlusion ambiante, rayons matériels) : Lumen diffus : non au palier 0, oui ensuite. Méthode de collecte : volume d'irradiance au palier 1, sondes à l'écran aux paliers 2 à 4. Atlas de surface : 2 048 (palier 1), 3 584, 4 096, 4 096. Sous-échantillonnage des sondes : 32, 16, 8 (paliers 2, 3, 4). Résolution de l'octaèdre de tracé : 8, 8, 16. Budget de sondes de radiance : 100, 150, 350. Qualité d'occlusion ambiante : 0, 1, 1, 2, 2. Rayons matériels : construction de scène aux paliers 3 et 4 seulement.

**Reflets** : qualité des reflets d'écran 0 / 2 / 2 / 3 / 4 ; reflets Lumen aux paliers 2 à 4, sous-échantillonnés par 2 au palier 2 ; reflets de la couche avant des translucides : permis au palier 3, actifs au palier 4 seulement.

**Post-traitement** :

| Réglage | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| flou de mouvement, qualité | 0 | 3 | 3 | 4 | 4 |
| profondeur de champ, qualité | 0 | 1 | 2 | 2 | 4 |
| bloom, qualité (4 = cinq étages, 5 = six) | 4 | 4 | 5 | 5 | 5 |
| bloom, échelle de la copie | 25 % | 35,355 % | 50 % | 50 % | 100 % |
| halos d'objectif, qualité | 0 | 0 | 2 | 2 | 3 |
| rayons de lumière | non | non | oui | oui | oui |
| table de couleurs | 32 | 32 | 32 | 32 | 64 |
| qualité du mappeur de tons | 0 | 2 | 5 | 5 | 5 |
| qualité de l'agrandisseur spatial | 1 | 2 | 2 | 3 | 3 |
| réserve de cibles de rendu minimale, en Mo | 300 | 350 | 400 | 400 | 1 000 |

**Textures** :

| Réglage | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| biais de mip | 16 | 1 | 0 | 0 | 0 |
| anisotropie | 1 | 2 | 4 | 8 | 8 |
| réserve de streaming, en Mo | 400 | 600 | 800 | 1 000 | **3 000** |
| plafond par la mémoire vidéo | oui | oui | oui | non | non |

**Effets** (le groupe porte aussi la matière, le ciel, la diffusion sous la surface, les volumes hétérogènes, les particules) :

| Réglage | 0 | 1 | 2 | 3 | 4 |
|---|---|---|---|---|---|
| qualité des matières (valeur numérique de l'enum) | 0 (bas) | **2** (moyen) | **1** (haut) | 1 | 1 |
| taux d'émission des particules | ×0,125 | ×0,25 | ×0,5 | ×1 | ×1 |
| qualité des effets Niagara | 0 | 1 | 2 | 3 | 4 |
| échantillons maximaux du ciel | 16 | 32 | 64 | 128 | 256 |
| volumes hétérogènes | non | non | oui, 96 pas | oui, 256 pas | oui, 1 024 pas |
| grille d'éclairage des translucides (côté) | 24 | 32 | 48 | 64 | 64 |

**Feuillage** : densité 0 / 0,4 / 0,8 / 1 / 1 ; qualité de génération procédurale 0 à 4. **Ombrage** : échantillons multiples des cheveux 1 / 1 / 4 / 4 / 8 ; anisotropie des matières : non, non, oui, oui, oui.

**Terrain** : aucun jeu de valeurs dans la configuration de base. Le numéro du palier sert d'indice dans des tableaux portés par chaque terrain.

**Profils d'appareil livrés.** Quatre profils de palier mobiles (Low, Mid, High, Epic) posent **neuf** groupes (iOS) ou **dix** groupes (Android, avec le terrain) au même palier, avec deux écarts lus : le profil iOS Low pose les ombres et le post-traitement à 1, pas à 0 ; le profil Android « Vulkan SM5 » mélange (distance 2, anticrénelage 1, ombres 2). Un profil Android bas ramène aussi le facteur d'échelle du contenu à 0,8.

## 6. Modèle d'exécution

- **Fil du jeu.** Tout le système de qualité tourne sur le fil du jeu : lecture de l'état, application des sections, sauvegarde. Un changement de palier est un travail de ce fil, dans une image.
- **Fil de rendu.** Les variables de rendu sont lues sur le fil de rendu quand elles portent le drapeau qui le permet. La boucle de résolution dynamique tourne sur le fil de rendu. L'état de rendu recréé par un changement de palier est refait côté rendu.
- **Banc.** Le banc CPU bloque le fil qui l'appelle. Le banc GPU soumet un grand nombre de passes sur le fil de rendu et **attend** leurs requêtes : il vide la file de l'interface de rendu à plusieurs reprises.
- **Ordre dans une image.** La résolution dynamique reçoit un événement de début d'image et un événement de fin. Les événements mal appariés sont ignorés `(lu pour la spec `032`)`. Les temps lus au début de l'image N datent d'images plus anciennes.
- **Parallélisme.** Aucun : les groupes s'appliquent l'un après l'autre. L'application d'un palier est une suite de `Set` sur des variables, chacun avec ses rappels.
- **Synchronisation.** Les variables de console servent de canal entre fils. La valeur d'une variable a une version par fil `[à vérifier]`.

## 7. Mémoire

- **L'état du système est minuscule** : douze nombres, quelques tableaux de résultats du banc. Aucune allocation sur le chemin chaud.
- **Ce que le palier fait grandir** est ailleurs, et c'est **fixe en Mo ou en pages, pas relatif à la machine** : réserve de streaming de textures 400 à 3 000 Mo ; pages physiques d'ombres virtuelles 512 à 8 192 ; atlas de surface de Lumen 2 048 à 4 096 ; réserve de cibles de rendu 300 à 1 000 Mo ; historique de l'agrandisseur temporel à 100 % ou 200 % de la sortie. Le plafond par la mémoire vidéo n'existe qu'aux paliers 0 à 2.
- **La résolution dynamique préalloue au maximum** : le texte d'aide de sa borne haute le dit. Un maximum de 100 % préalloue pour 100 %. Une option de quantification de la borne haute existe (éteinte).
- **L'historique de la boucle** vaut 16 entrées, plus une histoire par budget.
- **Le palier le plus haut** triple la réserve de textures et multiplie par dix la distance de vue : un jeu sur une carte de 6 Go à ce palier peut dépasser sa mémoire `[à vérifier : aucun test de dépassement lu]`.
- **Indirection** : chaque valeur de palier passe par une variable de console nommée, cherchée dans une table sous verrou `(lu pour la spec du pilotage)`. Aucun coût sur le chemin chaud ; le coût est au changement.

## 8. Invariants

- `INV-1` Les groupes sont indépendants : un palier de groupe ne change que les variables de sa section.
- `INV-2` Un palier demandé est toujours ramené dans [0, 4] avant d'être appliqué.
- `INV-3` Si l'état demandé est égal à l'état courant, rien n'est écrit et aucun événement ne part.
- `INV-4` Les valeurs posées par un palier ont la priorité **la plus basse** de la chaîne des sources, au-dessus du seul constructeur ; tout autre canal les masque.
- `INV-5` Le palier d'un groupe sauvegardé est celui du joueur, jamais le palier temporaire.
- `INV-6` Un palier temporaire sauvegarde l'état réel avant de se poser et le rend à la fin.
- `INV-7` Le banc automatique donne un palier entre 0 et 3 ; le palier 4 ne vient que d'un choix explicite.
- `INV-8` La résolution dynamique ne sort jamais de ses bornes (50 à 100 % par défaut) ni de celles de l'agrandisseur temporel.
- `INV-9` Quand la résolution dynamique est active, le réglage statique de résolution est ignoré.
- `INV-10` Un changement de résolution ne se fait pas plus d'une fois par 8 images, sauf panique.
- `INV-11` La section d'un palier n'accepte que des variables marquées « de scalabilité ».

## 9. Cas limites et pièges

- `CL-1` **Machine modeste, premier lancement.** Situation : PC ou Mac sans fichier de l'utilisateur. L'app de référence démarre à Epic partout, sans banc. Piège : la première image tourne au palier le plus lourd des quatre normaux, sur n'importe quel matériel.
- `CL-2` **GPU rapide.** Le palier 3 demande un indice de 115 (une machine « moyenne bonne » donne 100). Un GPU moderne le dépasse probablement. Le palier 4 ne sort jamais du banc. Le banc ne sépare donc pas une machine « bonne » d'une machine « énorme » `[à vérifier : aucun indice mesuré ici]`.
- `CL-3` **Un CPU lent tire des groupes vers le bas.** Trois groupes (distance de vue, ombres, effets) prennent le plus bas des deux indices. Un bon GPU avec un CPU modeste donne des ombres basses. Un indice CPU à un seul fil ignore le nombre de cœurs.
- `CL-4` **« Personnalisé ».** Le palier global est « personnalisé » (−1) si un groupe diffère **ou** si la résolution diffère de la table. Un joueur qui règle la résolution perd son niveau global. Le groupe du terrain n'entre ni dans le niveau global ni dans le « plus bas des groupes ».
- `CL-5` **Profil d'appareil contre palier.** Un profil pose ses variables à une priorité **plus haute** que celle des paliers. Le palier choisi par le joueur ne peut pas les changer. Le refus est journalisé à un niveau bas (lu pour la spec du pilotage).
- `CL-6` **Réglage de projet contre palier.** Un réglage du projet pour une variable d'un palier la **masque** pour tous les paliers (priorité plus haute).
- `CL-7` **Mode d'économie d'énergie.** Pendant un palier temporaire, un choix normal du joueur va dans la copie de sauvegarde, pas à l'écran. Il prend effet à la sortie du mode.
- `CL-8` **Mobile à quatre sections.** Les fichiers mobiles définissent 4 paliers pour chaque groupe (sauf les reflets, qui ont aussi la section du palier le plus haut). Le système en compte 5. Le palier 4 d'un groupe mobile applique la section « palier le plus haut » du fichier de base, ou rien `[à vérifier]`.
- `CL-9` **Résolution à zéro.** La valeur 0 signifie « fraction du projet » ; elle n'est jamais bornée. Les valeurs entre 0 et 100 sont acceptées, pas plus de 100 : un palier ne peut pas demander plus que le natif.
- `CL-10` **Résolution dynamique et vsync.** Sur PC, une image hors budget avec synchronisation verticale peut être perdue, car la chaîne d'échange ne règle pas le déchirement. Le code ajoute une marge à viser « hors budget » (0 % par défaut).
- `CL-11` **Budget fixe de 33,3 ms.** Sur un écran à 120 Hz, la boucle vise toujours 30 images par seconde, à moins qu'un jeu ne change le budget.
- `CL-12` **Réalité virtuelle.** Aucune prise en charge de la résolution dynamique par défaut en stéréo.
- `CL-13` **Numéros d'enum de matière.** Le palier 1 pose « moyen » (2), le palier 2 pose « haut » (1). Un auteur qui lit « 1 < 2 » se trompe de sens.
- `CL-14` **Nom de variable faux.** Une section de palier avec un nom inconnu crée une **variable fantôme** « pas une vraie variable » qui deviendra réelle si un module l'enregistre plus tard. Le journal ne le dit pas dans une version de livraison.
- `CL-15` **Un groupe sans section.** Le groupe du terrain n'a aucune section : seul son numéro est lu. Ce qu'un terrain en fait dépend de ses propres tableaux.
- `CL-16` **Texte du niveau.** Les noms ne s'affichent que si le groupe a cinq paliers ; sinon, un numéro.
- `CL-17` **Aperçu d'une autre plateforme (éditeur).** Les paliers s'appliquent par plateforme d'aperçu ; ils sont mis en cache par couple (plateforme de shader, profil d'aperçu).

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|---|---|---|---|
| Application d'un palier : dizaines de `Set` de variables par groupe, chacun avec ses rappels | travail inutile (relit un texte) | à chaque changement | nombre de variables par section (environ 40 au plus par groupe) |
| Recréation de l'état de rendu de **tous** les composants dans un seul contexte | travail inutile (tout est refait même pour un groupe) | à l'application des réglages d'un joueur | nombre de composants de la scène |
| Marquage de tous les composants de terrain à chaque changement | travail inutile | à chaque événement | nombre de composants de terrain |
| Banc CPU : deux tests à un fil | thread (bloque l'appelant) | à la demande | charge demandée |
| Banc GPU : quatre tours (trois d'échauffement, un complet) de 490 passes (7 séries × 70 itérations), vidages de la file toutes les 10 itérations | I/O, thread | à la demande | charge demandée |
| Résolution dynamique : lecture d'horodatages | indirection | chaque image | taille de l'historique (16) |
| Bascule de variantes de shaders par palier | allocation / travail | au changement | nombre de variantes `[à vérifier : drapeaux de changement de shader non lus]` |
| Mémoire des paliers hauts | mémoire | tant que le palier dure | valeur fixe du palier (section 7) |
| Édition : relire et réécrire des fichiers d'ini | I/O | à la sauvegarde | taille des fichiers |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `NDR-F1` | Aucun choix automatique au démarrage | le palier par défaut est écrit dans le code (3 partout) ; le banc n'est lancé que par un clic, une commande ou un jeu ; les profils Windows, Mac et Linux ne posent aucun palier | une machine modeste démarre à Epic et rend hors budget ; le joueur doit chercher le bouton | hors liste (voisin de D15) | haute |
| `NDR-F2` | Le banc mesure une machine ancienne, pas la nôtre | indices calibrés sur un processeur de bureau de 2,2 GHz et sur une carte nommée dans un commentaire ; deux tests CPU à un fil ; GPU : sept séries dont le remplissage pèse 58 % du total, les deux séries de sommets pèsent 0, aucun test de calcul, de mémoire, de rayons ou de capacités | tout GPU moderne dépasse le seuil du palier 3 ; le palier 4 n'est jamais choisi ; un CPU à beaucoup de cœurs n'est pas reconnu | hors liste (DEC-141, DEC-148) | haute |
| `NDR-F3` | Pas d'adaptation en cours de jeu, sauf la résolution | la résolution dynamique est éteinte par défaut (mode 0), son budget vaut 33,3 ms quelle que soit la cadence de l'écran, aucune ligne de configuration ; les autres budgets valent 0 (éteints) et « expérimentaux » ; le plafond d'images des réglages utilisateur n'y est pas relié | une image lourde (foule, explosion) reste lourde ; un champ « cible d'images » des réglages utilisateur ne sert à rien (CL-11, NDR-F8) | D15 | haute |
| `NDR-F4` | Le modèle de la résolution dynamique suppose coût ∝ fraction² | le code dit lui-même que la part fixe (ombres, sommets, post-traitement non mis à l'échelle) est ignorée ; le coût est donc surestimé ; la baisse va trop bas, la montée est lente ; le texte du code appelle un « gestionnaire de performance central » qui n'existe pas | oscillations amorties par une période de 8 images et un amortissement de 90 % ; une résolution plus basse que nécessaire | hors liste | moyenne |
| `NDR-F5` | Un autre canal masque le palier sans le dire | les valeurs de palier ont la priorité la plus basse ; un profil, un réglage de projet, la ligne de commande ou une variable de console les remplace ; le refus est dans le journal, à un niveau bas, hors livraison | le joueur choisit « bas » et rien ne change pour certaines variables ; l'état « personnalisé » ne dit pas lesquelles | hors liste | haute |
| `NDR-F6` | Les groupes ne suivent pas les coûts | le groupe des ombres porte l'éclairage de MegaLights, le brouillard volumétrique et les capsules ; le groupe des effets porte les matières, le ciel, la diffusion sous la surface, les volumes hétérogènes et les particules ; l'occlusion ambiante est coupée entre l'illumination globale et le post-traitement | un joueur qui veut baisser « la lumière » ne trouve pas où ; un module qui veut un palier ne sait pas dans quel groupe se mettre | hors liste | moyenne |
| `NDR-F7` | Valeurs fixes en Mo, indépendantes de la machine | réserve de textures 400 à 3 000 Mo ; pages d'ombres 512 à 8 192 ; atlas 2 048 à 4 096 ; réserve de cibles 300 à 1 000 Mo ; seul le plafond par la mémoire vidéo existe, et seulement aux paliers 0 à 2 | un palier haut sur une petite carte dépasse la mémoire ; un palier bas sur une grosse carte la gaspille | hors liste (DEC-141, règle 4) | haute |
| `NDR-F8` | Réglages sans effet et aides fausses | un champ de cible d'images des réglages utilisateur est déclaré, remis à zéro, jamais lu ; l'usage de la commande annonce « 0 à 3 » pour cinq paliers ; le mode « info » de la commande de console n'est jamais activé et n'imprime donc pas les valeurs ; la liste imprimée oublie le groupe du terrain ; le terrain n'a ni ligne de seuil ni section | on croit régler ce qui ne l'est pas | hors liste | moyenne |
| `NDR-F9` | Le palier le plus haut n'est pas « sans plafond » | la qualité de résolution est limitée à 100 % ; la distance de vue est multipliée par 10 (un artifice) ; les ombres virtuelles à 8 192 pages ; l'historique à 200 % ; le film prend ce palier tel quel | un film ou une machine de pointe ne dépasse pas le natif ni ces plafonds sans éditer des variables à la main | hors liste (DEC-141, DEC-146) | haute |
| `NDR-F10` | Un changement de palier en jeu refait tout | l'application des réglages recrée l'état de rendu de tous les composants dans une image ; le terrain marque tous ses composants à chaque événement ; des variables changent des variantes de shaders `[à vérifier]` | une saccade visible à chaque changement ; aucun fondu | D6, D16 (voisin) | moyenne |
| `NDR-F11` | Aucune vérification des noms | les sections sont du texte ; un nom faux est ignoré ou devient un fantôme ; une variable non marquée « de scalabilité » est refusée seulement par une assertion de développement ; aucun lien d'un palier à son module | un palier peut ne rien faire pendant des années sans qu'on le sache | hors liste | moyenne |
| `NDR-F12` | Dépendances cachées entre variables d'un même palier | un commentaire de la configuration dit que le biais de mip 16 n'a de sens qu'avec un autre réglage ; la composition séparée du brouillard dépend d'un autre réglage de diffusion ; chaque palier est une liste sans contrôle de cohérence | une valeur isolée change tout autre chose qu'attendu | hors liste | basse |
| `NDR-F13` | Valeurs d'enum non monotones | la qualité des matières vaut 0, 2, 1, 1, 1 aux cinq paliers | lecture trompeuse ; erreur d'écriture d'un nouveau palier | hors liste | basse |
| `NDR-F14` | Tables d'appareils écrites à la main | environ 175 noms d'appareils dans les profils ; iOS par nom de modèle, Android par règles ; Windows et Mac par rien | un modèle neuf prend le profil par défaut ; aucune lecture des capacités | hors liste (DEC-148) | moyenne |
| `NDR-F15` | Un niveau n'a pas d'état de « raison » | le résultat du banc n'est lu que dans le journal et dans le dernier résultat sauvegardé ; aucun « pourquoi ce palier » par groupe | on ne sait pas dire à un joueur pourquoi son palier est 2 | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Le palier par défaut est un nombre écrit dans le code**, pas un fait de la machine. Raison : l'outil date d'une époque où les PC se ressemblaient ; il sert aussi de « bouton Epic » du marketing.
- **Un seul score par machine.** Raison : un indice CPU et un indice GPU suffisaient à choisir entre trois ou quatre configurations de cartes d'une génération. Il ne dit rien du nombre de cœurs, de la mémoire de la carte, de la cadence de l'écran, ni de la scène.
- **Le palier le plus haut est un palier comme les autres, avec un suffixe de nom particulier** et un artifice d'échelle pour la distance. Raison : l'ancien système n'avait pas de « sans plafond ».
- **Toutes les valeurs passent par des variables de console.** Raison : la console était le seul canal commun ; cela cause les priorités confuses (NDR-F5) et les noms non vérifiés (NDR-F11).
- **Un groupe de terrain sans section.** Raison : le terrain lit un indice dans des tableaux par actif ; c'est un second mécanisme à côté du premier.
- **Les profils d'appareil par nom de modèle.** Raison : l'état des mobiles à l'époque ; le moteur neuf lit les capacités.
- **Les paliers « temporaires » comme exception de code**, sans notion de couche ordonnée.
- **L'application de tous les réglages par recréation globale de l'état de rendu** : héritage de l'ancienne architecture où l'état de rendu se copiait des composants.
- **Le choix automatique est écrit dans le fichier de l'utilisateur**, sans date ni version de pilote : il ne se refait pas quand la machine change ; seul un numéro de version du fichier remet l'état à zéro `[à vérifier]`.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Un palier est un jeu nommé de valeurs, lisible en texte**, avec des commentaires qui disent pourquoi (par exemple pour la profondeur de champ : « pas de simulation de bokeh en collecte »). Un auteur lit ce que fait « High ».
- **Des groupes réglables séparément**, avec un palier global qui les met tous au même niveau, et un état « personnalisé » honnête quand ils diffèrent.
- **Le choix du facteur limitant par groupe** : CPU, GPU ou le plus bas des deux. Les ombres et la distance de vue suivent le CPU aussi ; les textures et les reflets suivent le GPU.
- **Un banc court, avec échauffement et garde anti-blocage** : le test complet est sauté si l'échauffement est lent, pour ne pas faire tomber le pilote.
- **Le moniteur de performance de l'éditeur** : il mesure la part d'images sous 10 i/s sur 30 s et sous 20 i/s sur 600 s, propose d'appliquer, et **ne monte jamais** un palier que l'utilisateur a baissé.
- **Une couche temporaire sans perte** : sauvegarde de l'état réel, restauration exacte. Les choix faits pendant la couche vont dans la sauvegarde.
- **Rien n'est écrit si rien ne change**, et les bornes sont toujours posées.
- **La résolution dynamique est sérieuse** : historique pondéré, panique immédiate, période minimale entre deux changements (pour ne pas casser la gigue du TSR), seuil d'hystérésis, montée amortie, modèle par budget (linéaire ou quadratique), plusieurs budgets indépendants à partir d'une seule liste, états lisibles (actif, en pause, éteint, non pris en charge), mise en pause possible, bornes de l'agrandisseur respectées.
- **Des préréglages de résolution nommés** (Performance, Équilibré, Qualité, Natif) alignés sur des hauteurs réelles (1 080, 1 260, 1 440 sur 2 160).
- **Le contenu peut s'adapter au palier** : une condition de piste de séquence compare le palier d'un groupe à un seuil.
- **L'aperçu d'une autre plateforme dans l'éditeur** applique ses paliers sans les enregistrer.
- **La capture de film change les paliers et les restaure** sans action du joueur.
- **Les profils mobiles portent la même logique** : mêmes groupes, mêmes sections, valeurs propres à la plateforme.

## 14. Exigences et questions pour le design

### Exigences

- `EX-1` Un niveau est un jeu nommé de valeurs de réglages couvrant tous les modules de rendu. Sa liste complète se lit par commande, avec la valeur de chaque réglage et le groupe qui le porte.
- `EX-2` Il existe cinq niveaux communs (0 à 4) pour toutes les specs, plus le niveau sans plafond du film (DEC-348, DEC-146). Chaque spec de module y trouve ses valeurs par niveau dans **une seule table**, sans table à part.
- `EX-3` Le niveau de départ se choisit **selon la machine**, sans geste de l'utilisateur, avant la première image affichée. Le défaut du code n'est jamais un « maximum ».
- `EX-4` Le choix lit les **faits** de la machine (cœurs, mémoire, mémoire de la carte, GPU intégré ou séparé, capacités, cadence et définition de l'écran). Il ne repose pas sur un seul score ancien. Aucune machine n'est une référence (DEC-148).
- `EX-5` Le choix sépare ce que limite le CPU de ce que limite le GPU, groupe par groupe.
- `EX-6` Le choix donne ses **raisons** : par groupe, quel fait a décidé. Un joueur peut lire pourquoi son niveau est ce qu'il est.
- `EX-7` Rien ne bloque une image : ni le choix automatique, ni une mesure éventuelle, ni un changement de niveau. Aucune mesure ne risque de faire tomber le pilote.
- `EX-8` Le choix se refait quand la machine change (pilote, carte, écran) et jamais quand le joueur a fixé son niveau.
- `EX-9` En cours de jeu, une adaptation tient un budget de temps d'image **dérivé de la cadence visée**, monte et descend avec hystérésis, dit ce qu'elle fait par un événement, et ne change pas de niveau à chaque image.
- `EX-10` La résolution dynamique et les autres budgets lisent leurs valeurs du niveau ; la valeur de chaque budget par niveau est dans la table commune.
- `EX-11` Un changement de niveau en jeu **ne coupe pas d'image** et ne recompile rien dans une image (D6). Les variantes de shaders des niveaux déclarés sont prêtes avant le changement.
- `EX-12` Un niveau ne peut être masqué sans le dire : la valeur effective d'un réglage indique sa source, et un écart au niveau est visible par groupe.
- `EX-13` Chaque réglage appartient à un **seul** groupe, et les groupes correspondent à des fonctions et à des coûts que l'utilisateur comprend.
- `EX-14` Le niveau sans plafond **dépasse** le natif (résolution interne plus haute que la sortie, accumulation, distances) et ne dépend d'aucun artifice d'échelle. Chaque plafond est un réglage.
- `EX-15` Les budgets de mémoire (textures, ombres, atlas, cibles) sont exprimés **relativement à la mémoire de la carte lue**, avec des plafonds en valeur absolue en option.
- `EX-16` Une section de niveau qui nomme un réglage inconnu est **refusée au chargement**, avec le nom.
- `EX-17` Le coût et la qualité de chaque niveau sont **publiés** par passe et par plateforme (banc), jamais écrits comme acquis.
- `EX-18` Un niveau temporaire (économie d'énergie, batterie faible, fenêtre en arrière-plan) se pose par-dessus sans effacer le choix du joueur, et se retire exactement.
- `EX-19` La description de chaque réglage dit sa valeur par défaut réelle ; aucun réglage sans effet.
- `EX-20` Le film prend le niveau sans plafond pour son rendu et **restaure** le niveau de l'éditeur ensuite ; un rendu de film ne dépend pas de la machine qui l'affiche.
- `EX-21` Toutes les plateformes sont à égalité (DEC-148) ; l'export web fait correspondre chaque niveau à ce que le web sait faire (T3D-5).

### Questions pour le design

- `Q-1` Le niveau « sans plafond » est-il le niveau 4 (le même que celui du film, comme dans `024`, `030` et `032`) ou un sixième niveau au-dessus ? DEC-348 dit « cinq niveaux, plus le niveau sans plafond du film » ; les tables des specs voisines ont cinq colonnes.
- `Q-2` Quel est le niveau par défaut quand rien n'est connu ? `030` écrit « moyen (défaut) » ; `024` et `032` comparent à Epic au niveau « haut ».
- `Q-3` Les cinq noms `minimal`, `bas`, `moyen`, `haut`, `sans plafond` (utilisés par `024` et `030`) sont-ils définitifs ? Le palier 0 s'appelle-t-il aussi `mini` dans les specs voisines ?
- `Q-4` Quels groupes le moteur expose-t-il ? Un par module (ombres, ciel, brouillard, image finale, lumière, matières, géométrie, particules, terrain, textures, voix, physique, animation) ou un petit nombre de groupes par fonction ? L'audio, la physique et l'animation entrent-ils dans les niveaux de rendu (le budget de voix de `T-AUD-10` y renvoie) ?
- `Q-5` Le choix automatique repose-t-il sur des faits lus plus une table de politique mesurée à la livraison, sur un court banc exécuté chez l'utilisateur, ou sur les deux ?
- `Q-6` Quand se refait le choix : au premier lancement, à chaque changement de machine détecté, ou à chaque lancement tant que l'utilisateur n'a rien fixé ?
- `Q-7` Qui tient le budget d'image : un budget global en ms réparti entre les modules, ou un budget propre à chaque module fixé par le niveau (comme l'herbe et les lumières le font déjà) ?
- `Q-8` Quelle est la cadence visée par défaut : celle de l'écran, un réglage du projet, ou une valeur par niveau ?
- `Q-9` La spec `032` écrit déjà la boucle de résolution dynamique (`012`). Cette spec en fixe-t-elle seulement les **valeurs par niveau** (budget, bornes) et `032` garde-t-elle la boucle ?
- `Q-10` Un changement de niveau en jeu prend-il effet à l'image suivante, ou seulement quand les variantes du nouveau niveau sont prêtes (avec un fondu) ?
- `Q-11` Les niveaux 3 et 4 sont-ils offerts aux mobiles et au web, ou plafonnés par plateforme ? DEC-360 permet le film sur mobile en disant le risque.
- `Q-12` Un joueur peut-il fixer un niveau **au-dessus** de celui que la machine recommande ? Si oui, l'écran dit-il le coût mesuré ?
- `Q-13` Y a-t-il un niveau temporaire (économie d'énergie, batterie, thermique) dans le moteur, et qui le pose : le système, ou la plateforme ?

## 15. Limites de cette spec

- **Non lu.** Les règles de choix de profil d'appareil de Android et de iOS (tables, puces, expressions) ; le greffon de rendu de film (accumulation, sous-échantillonnage, qualités propres) ; la surcharge « qualité maximale » du système ; l'interface graphique du panneau de scalabilité (libellés, info-bulles) ; la gestion de la mémoire de streaming par plateforme.
- **À vérifier.** Les unités et le sens d'une section de palier manquante sur mobile (CL-8) ; l'effet des drapeaux de changement de shader sur un changement de palier (NDR-F10) ; le sort du banc sans requêtes d'horodatage sur Vulkan et D3D12 (section 4.6) ; la version par fil des variables de console ; la taille d'une page d'ombre virtuelle.
- **Aucune mesure.** Aucun indice, aucun coût, aucune durée n'a été mesuré. Les coûts de la section 10 sont des mécanismes lus. Les durées « moins d'une seconde » du banc et « quatre tours de 490 passes » viennent du code et d'un calcul sur ses boucles (7 séries × 70 itérations).
- **Ne dépend pas d'un lancement de l'app de référence.** Aucun constat d'observation n'est employé.
- **Reste à écrire.** Les valeurs par niveau des specs `015`, `024`, `032`, `026`, `030` sont des propositions à mesurer ; cette spec les réunit sans les trancher. Le chemin du design dans les métadonnées de la crate `t3dd_render_levels` (`docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`) ne correspond pas au dossier de cette spec ; il se règle quand le design s'écrit.
- **Dépend d'autres specs.** Les sélecteurs, profils et priorités : `163` (P1). La boucle de résolution dynamique : `032`. Le budget d'image et la cadence : `011`. Les variantes de shaders par niveau : `013`, `012` (clé de forme).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Aucun nom de commande ni de variable n'est recopié ici.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Fixer le palier global (0 à 4) | action | console, panneau d'options, éditeur, code | oui | borne silencieuse ; sauvegarde dans le fichier de l'utilisateur |
| Fixer le palier d'un groupe | action | console (une variable par groupe), panneau, code | oui | |
| Fixer la qualité de résolution (0 à 100) | action | console, panneau, préréglages de l'éditeur, code | oui | 0 = fraction du projet |
| Lire le palier de chaque groupe | lecture | console (liste imprimée), code | partiel | la liste oublie le terrain |
| Lister les valeurs d'un palier | lecture | fichier texte seulement | non | le mode « info » de la commande est inatteignable |
| Lancer le banc de mesure | action | console, bouton « Auto » de l'éditeur, moniteur, code | oui | bloque l'appelant ; résultats dans le journal |
| Lire les derniers indices CPU et GPU | lecture | journal, code, fichier sauvegardé | partiel | pas de commande |
| Forcer des indices de test | réglage | variables de console, hors livraison | oui | hors livraison seulement |
| Réappliquer l'état | action | console | oui | refait l'application des sections |
| Mettre tout au palier le plus haut | action | console | oui | |
| Palier temporaire | action | code | non | pas de commande |
| Forcer un profil d'appareil | action | ligne de commande, console, aperçu de l'éditeur | oui | |
| Lire le profil actif et ses valeurs | lecture | console, journal | oui | |
| Aperçu d'une autre plateforme | action | éditeur | non | |
| Condition de séquence par palier | réglage | éditeur (piste), pas de console | non | |
| Activer la résolution dynamique | réglage | variable de projet (0, 1, 2) et réglage utilisateur | oui | défaut : éteinte |
| Budget, bornes, marges, périodes de la résolution dynamique | réglage | variables de console | oui | |
| État de la résolution dynamique | lecture | code, affichage de statistiques | partiel | quatre états |
| Mettre en pause la résolution dynamique | action | code | non | |
| Forcer une fraction de résolution | action | variable de test, hors livraison | oui | hors livraison seulement |
| Budgets annexes (tramage, ombres virtuelles, translucidité) | réglage | variables de console | oui | éteints par défaut |
| Surveillance de performance de l'éditeur : activer, seuils | réglage | réglage de l'éditeur, variables | oui | |
| Événement « paliers changés » | événement | code | non | un seul abonné lu (terrain) |
| Option « paliers du film » | réglage | réglage de capture, ligne de commande | oui | vraie par défaut |

**Valeurs figées dans le code, qui gênent.** Le nombre de paliers (5, lecture seule) ; le palier de départ (3) ; les noms des cinq paliers ; le palier « maximum » nommé par un suffixe ; la borne 100 de la qualité de résolution ; les seuils de repli 20, 50, 70 ; les poids des deux tests CPU (1 et 1,5) et des sept séries GPU (1, 0,1, 0,1, 3, 1, 0, 0) ; les temps de référence de chaque série ; le nombre d'itérations du banc (70) ; la taille du banc de remplissage ; le seuil de panique de deux images ; le modèle quadratique du budget primaire ; les seuils de surveillance de l'éditeur sont des variables mais leurs défauts (10 et 20 i/s, 80 %) sont écrits ; la valeur 10 de l'échelle de distance au palier le plus haut ; le palier maximum utilisé par la capture de film.
