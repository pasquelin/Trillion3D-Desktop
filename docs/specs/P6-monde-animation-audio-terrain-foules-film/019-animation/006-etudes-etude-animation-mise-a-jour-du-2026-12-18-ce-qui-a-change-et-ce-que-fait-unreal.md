# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules) — partie 4/6
Index : [etude-animation.md](002-etudes-etude-animation.md)

## 14. Mise à jour du 2026-12-18 : ce qui a changé et ce que fait Unreal

> **Date : 2026-12-18** (DEC-323, DEC-313). Cette partie complète les parties 1 à 3 du
> 2026-11-18 ; elle ne les remplace pas. Elle ne contient ni design, ni spec, ni code. Chaque
> affirmation porte une marque : **[source]** (page, article ou brevet nommé, avec sa date),
> **[inférence]** (mon raisonnement pour notre moteur) ou **[non vérifié]**. Aucun chiffre n'est
> une mesure de notre moteur. Unreal est le concurrent à battre, jamais un modèle (DEC-323,
> DEC-071) : rien de son code, de ses noms ni de ses valeurs n'entre dans une recommandation.
>
> **Renvois, sans doublon.** Physique des personnages (ragdoll, moteurs, raccord) :
> `docs/specs/P5-physique/027-physique/` (parties 5 et 6). Séquenceur et film :
> `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/`.
> Foules et IA : `etude-pnj-navigation.md` §3.8 (T-IA-1) et le chantier P6d. Monde et
> streaming : chantier P6 monde. Rendu de la peau, des cheveux, des yeux : P3d.

### 14.1 Méthode et budget web (DEC-164)

Environ **45 recherches et lectures de pages** sur un budget de 90 : articles 2024-2026
(SIGGRAPH 2025 et 2026, SCA 2025, Eurographics 2025, MIG 2023 et 2025, SIGGRAPH Asia 2025 et
2026), présentations GDC 2024 à 2026, documentation de l'app de référence (versions 5.7 et 5.8),
brevets de l'office américain (revendication 1 lue sur chaque brevet cité), licences de jeux de
données, dépôts de code. Aucune requête ne contenait le nom du mainteneur ni du projet. **Pas
lu** : voir 14.10. Trois pages n'ont pas pu être lues en entier : le PDF de CurveCodec 2
(lu par extraits de recherche), la page anglaise de l'app de référence sur son plugin de
contrôleurs appris (lue par un extrait en traduction automatique), et GDC Vault (connexion
demandée).

### 14.2 Ce qui a changé depuis l'étude du 2026-11-18

| Fait | Source et date | Effet sur nos choix |
|---|---|---|
| **ACL 2.2.0** : 10 déc. 2026. Nouveau format de rotation par défaut (on retire la plus grande composante du quaternion), nouvelle métrique d'erreur exacte pour la plupart des clips sans échelle, compression 2,1 fois plus rapide sur 6 558 clips de jeu, erreur maximale 13,9 fois plus basse | blog de l'auteur, « ACL 2.2 is out! », 2026-12-12 ; dépôt GitHub, version v2.2.0 | L'étalon de banc de DEC-179 change : `prep-anim-codec` compare à 2.2.0 et non à 2.1.0 (14.3). |
| **OpenRigLogic** : la bibliothèque d'évaluation des rigs de visage de l'app de référence est publiée sous **licence MIT** (dépôt créé le 2026-06-05) | page GitHub du dépôt et page « MetaHuman Devkit » de la documentation de l'app de référence | Corrige la partie 2 (§3.7) : la licence était « non lue ». Elle est dans la liste blanche (DEC-061). Voir 15.2. |
| **Version 5.8 de l'app de référence** (2026-06-23) : « dernière version majeure du moteur de génération 5 » ; un plugin expérimental de **contrôleurs de personnage appris** (flux et réseaux de neurones) ; le cadre d'animation en nœuds reste expérimental | page « Unreal Engine 5.8 is now available », 2026-06-23 ; documentation de l'API du plugin, 2026 ; page UAF Pose Search, 5.8 | La concurrence entre dans l'animation apprise : 14.5. |
| **Brevet EA US 12,403,400 B2** : revendication 1 **lue** (avant : résumé seulement) ; **US 11,562,523 B1** (EA, accordé 2023-01-24) lu aussi | Google Patents, lu le 2026-12-18 ; office américain | Le motion matching classique n'est pas dans la revendication 1 de ces deux brevets (15.1). |
| **Brevets de synchronisation des lèvres** : le titulaire de US 12,154,204 et de US 12,518,455 est **Samsung** ; revendication 1 lue | Google Patents, lu le 2026-12-18 | Les visèmes cuits sans réseau restent hors de portée (15.1). |
| **Demande Tencent (Proxima Beta) US 2026/0260388 A1** (publiée le 2026-09-03) : compression de mouvement par réseau à plusieurs sous-réseaux en décodage | office américain ; demande, pas un brevet accordé | Interdit une voie très proche du motion matching appris le plus rapide publié (14.6, 15.1). |
| **Jeux de données** : 100STYLE confirmé **CC BY 4.0** à la source ; CMU : « inclusion dans des produits vendus permise, revente directe interdite » ; BONES-SEED : réservé aux universités et aux sociétés sous 1 M$ de revenu | Zenodo ; site de CMU ; licence BONES-SEED | Complète DEC-178 (15.3). |
| **Matériel** : instructions de réseaux dans les shaders : vecteurs coopératifs de D3D12 (aperçu 2025-06, à remplacer par un modèle unifié, 2025-09), extension Vulkan de NVIDIA, tenseurs et « Shader ML » de Metal 4 (2025-06, 2026-06) | blogs DirectX 2025-06-02 et 2025-09-11 ; documentation Vulkan ; WWDC25 sessions 205 et 262 ; WWDC26 session 359 | Précise la ligne « matrices coopératives » du tableau 4.1 de la partie 3 (14.6). |
| **Recherche 2025-2026** : MotionBricks publié (ACM TOG, 2026-07-03) ; ARDY de NVIDIA (TOG 45(4), juillet 2026, 33 ms par génération) ; GPC (SIGGRAPH 2026) ; CurveCodec (SIGGRAPH Asia 2026) ; QMF-Blend (SIGGRAPH Asia 2025) ; mouvement en environnement (arXiv, 2025-10-26) | pages ACM et arXiv citées plus bas | 14.5, 14.6, 14.7. |
| **ARC Raiders** : locomotion de robots par apprentissage par renforcement, livrée ; présentée à la GDC le 2026-03-11 | page GDC ; interview 80.lv du 2026-03-31 | Premier jeu à gros tirage connu avec contrôle physique appris : 14.8. |

### 14.3 Compression des clips : où en est l'étalon

**ACL 2.2.0 (2026-12-10).** Chiffres de l'auteur, défauts de la version, seuil d'erreur 0,01 cm à
3 cm d'une « coque » virtuelle, mesuré sur chaque os à chaque échantillon **[source : blog ACL 2.2,
2026-12-12 ; matériel de mesure de la vitesse : Ryzen 2950X, M1 Max, iPad Pro 10,5 pouces,
Pixel 9]** :

| Jeu de clips | Taille compressée | Rapport | Erreur maximale | Échantillons sous 0,01 cm |
|---|---|---|---|---|
| 6 558 clips de jeu (4 276 Mo bruts) | 166,10 Mo (2.1.0 : 181,25 Mo) | 25,74 pour 1 | 0,2861 cm (2.1.0 : 3,9834 cm) | 99,99 % |
| 2 534 clips de capture (1 429 Mo bruts) | 66,58 Mo (2.1.0 : 65,66 Mo) | 21,47 pour 1 | 0,0100 cm | 100,00 % |
| plus de 8 000 clips d'un jeu de production (16 Go bruts) | 358,93 Mo (2.1.0 : 391,00 Mo) | 49,38 pour 1 | 85 625 cm sur 16 clips à translations extrêmes | 98,62 % |

Autres faits de la version : le temps médian de `decompress_pose` baisse de 1,8 % (Ryzen 2950X),
3,4 % (M1 Max) et 20,2 % (iPad Pro) et monte de 2,0 % (Pixel 9) ; chemins SIMD WebAssembly
ajoutés (15 % de temps en moins sous V8 arm64) ; compatibilité descendante avec les clips
2.0 et 2.1 **[source : même blog]**. Le jalon 3.0 du dépôt liste, parmi ses souhaits, une
décompression sur CUDA « pour entraîner des modèles », des clips en espace maillage et la
diffusion par clip **[source : jalon v3.0, dépôt GitHub, lu le 2026-12-18]** : aucun décodeur GPU
d'ACL n'est publié **[source : absence dans les notes de version lues ; non prouvé]**.

**Ce que ça change pour nous [inférence].**
- L'étalon progresse. Un codec à nous doit viser **moins d'octets qu'ACL 2.2 à erreur égale**, pas
  qu'ACL 2.1.
- L'idée de 2.2 qui compte : l'erreur se mesure **avec l'arithmétique exacte de l'exécution**
  (même type de transformation qu'au runtime). Notre erreur « distance de sommet » (T-ANI-1)
  doit donc se mesurer sur le même format de pose que la foule GPU lira (14.4).
- Le format de rotation « on retire la plus grande composante » est publié, sous licence MIT. Le
  concept est un moyen connu de stocker un quaternion (3 composantes et un indice de 2 bits) ;
  nous l'écrivons à nous, sans reprendre de code (DEC-179).

**Deuxième niveau d'octets : le disque et le réseau.** Deux publications récentes visent la taille
hors mémoire, pas l'échantillonnage en temps réel :

- **CurveCodec 2** (préimpression, date non lue ; son premier volet est publié à SIGGRAPH Asia
  2026, 2026-11-30) : chaque piste est une courbe, quantifiée en boucle fermée, éclaircie par
  sélection débit-distorsion, puis ses résidus de prédiction sont codés par entropie sous un petit
  modèle appris dont l'inférence entière est identique d'une plateforme à l'autre. Sur 4 472 clips
  de test issus de 33 jeux de données : **0,37 fois les octets d'ACL** au seuil par défaut
  d'ACL (0,01 cm) avec son pire cas respecté, **0,22 fois** à 0,1 cm avec son erreur moyenne
  respectée. Les auteurs écrivent que le gain le plus grand vient de « prédire chaque courbe
  quantifiée à partir de son propre passé » et le second de « choisir par os, en boucle fermée à
  travers la hiérarchie, les échantillons à ne pas coder » ; des interpolateurs appris n'ont
  « rien rapporté » **[source : CurveCodec 2, rubbly.cn]**. **Limite dite par les auteurs :** pas
  d'accès aléatoire ; un clip entier se décode en 38 à 168 fois le temps d'ACL pour un clip
  entier ; c'est un format de stockage et de distribution, décodé au chargement ; ACL lit une pose
  en environ une demi-microseconde **[source : même PDF]**. Matériel et reproduction par un tiers :
  **[non vérifié]**.
- **Le premier CurveCodec** dit lui-même qu'il « n'est pas fait pour remplacer ACL en temps réel »
  **[source : PDF CurveCodec, SIGGRAPH Asia 2026]**.

**Lecture [inférence].** Il y a deux niveaux. En mémoire vive, un format à accès aléatoire de type
ACL (octets proches de 25 pour 1 sur des clips de jeu). Sur disque, dans les paquets et pour le
streaming, un second niveau codé par entropie qui se transcode vers le premier au chargement.
Unreal fait le premier niveau (codec par défaut, spec §13) ; le second est une avance possible
pour la taille d'installation, le temps de téléchargement et la bande passante de streaming
(chantier P4 et P6 monde). La compression neuronale des textures est écartée (DEC-332) ; ici, un
prédicteur à contexte sans réseau doit être essayé d'abord, le réseau restant l'option **[inférence
; banc `prep-anim-codec-disque`, 14.9]**.

### 14.4 Évaluation sur GPU : ce qui est publié depuis la partie 2

| Source | Ce qu'elle apporte | Chiffres et limites |
|---|---|---|
| GDC 2024, présentation de Remedy sur la peau GPU à grande échelle d'une végétation (compte rendu tiers lu le 2026-04-23) | Une première version filtrait les os par niveau de hiérarchie avec une barrière par niveau : **137 envois et barrières par image** ; la version finale lance **un fil par os feuille** qui remonte lui-même toute la chaîne des parents : **8 envois**, **3 fois plus rapide** | environ 5 000 maillages déformés uniques, environ 7 millions de sommets, **environ 1,5 ms sur PS5** pour l'ensemble **[source : compte rendu tiers ; la présentation n'est pas lue]** |
| arXiv 2505.06703 (2025-05-10) | Mise à jour de hiérarchie par **préfixes parallèles** par blocs de 64 os, avec moins de barrières ; meilleure que la remontée par fil quand la hiérarchie dépasse **30 niveaux** | 10 000 personnages de 300 os, profondeur de 15 à 120, RTX 3080, DirectX 12 ; les temps sont en figures, **pas de chiffre lu** **[source : résumé et texte arXiv]** |
| blog de Traverse Research (2023-12-24) | **7 envois de calcul au total, quel que soit le nombre d'objets animés**, grâce à une somme de préfixes qui range tous les os de tous les squelettes dans une seule grille de fils | pas de chiffre de temps **[source : blog]** |
| Rukhanka, moteur d'animation par données pour Unity (documentation, 2026) | Même résultat sur deux moteurs, CPU et GPU ; **le GPU n'a ni cinématique inverse, ni mouvement de racine, ni formes de mélange, ni écriture des os** ; les résultats en virgule flottante diffèrent entre CPU et GPU ; bascule à la volée par entité | **10 000 entités et environ 870 000 os : 42 ms (Ryzen 7 5800X), 47 ms (Apple M2)** ; mesure de l'auteur en 2023, avec rendu, version ancienne **[source : forum Unity, 2023-06-23]** |

**Ce que ça confirme pour nous [inférence].** Le découpage de la partie 3 (classe A sur le CPU,
classe B sur le GPU) est celui que d'autres ont dû adopter : la pose GPU ne revient pas au CPU.
Le coût d'un envoi par niveau de hiérarchie est le piège ; deux voies sont publiées (remontée
par fil, préfixes parallèles). Choix de profondeur : la remontée par fil suffit sous environ
30 niveaux ; au-delà, les préfixes. Squelettes humains : profondeur de l'ordre de 10 à 25
**[inférence ; à mesurer dans `prep-foule-anim`]**.

**Limites à ne pas imiter.** Le chemin GPU de l'app de référence plafonne à 1 024 os, 4 couches,
3 échantillons, échelle uniforme (partie 1, ANI-F35). Le nôtre doit déclarer ses limites au
cuiseur (EX-47) ; le chemin des visages ne passe pas par là.

### 14.5 Ce que fait l'app de référence au 2026-12-18 (le concurrent à battre)

| Sujet | Ce qu'elle fait | Source et date |
|---|---|---|
| **Foules** | Les personnages lointains sont des maillages statiques **animés par textures** (cuites par un greffon) : « c'est aujourd'hui la solution recommandée pour l'animation de personnages à grande échelle ». Mélange et cinématique inverse impossibles sur ces textures. Les chefs de l'équipe disent vouloir un meilleur support pour les joueurs, « rien dans la feuille de route ». | forum de l'app de référence, réponses du 2025-08-05 et du 2025-08-11 |
| **Foule de la démonstration de ville** | 35 000 piétons ; trois niveaux de détail visibles : **10** personnages complets avec visage animé, **20** de niveau moyen, **jusqu'à 500** maillages animés par vertex ; le reste n'est pas visualisé | présentation « The Matrix Awakens: Generating a World », 2022 (transcription) |
| **Personnage squelettique dans la géométrie virtualisée** | Expérimental en 5.5 et 5.6, toujours « expérimental » en 5.7 d'après l'ingénieur de l'équipe qui présente ; « les foules, les personnages et les MetaHumans, pas encore » ; en mai 2026, un ingénieur écrit que « la plupart des manques restent », objectif « bons progrès au premier trimestre 2027 » | présentation Unreal Fest Stockholm, 2025-12-04 ; forum, réponse du 2026-08-31 |
| **Humain numérique complet** | Tête de niveau 0 : environ 700 à 800 os, 710 formes de mélange (mesure communautaire, secondaire) ; 3 à 6 ms de GPU par personnage à 1080p sur une carte de classe RTX 3070 à 4070 ; coût d'animation dominé par les os correctifs | blog de James Roha, 2026-05-10 **[source secondaire]** |
| **Cheveux des foules** | « Aucun code dédié aux foules » ; données de poils entièrement résidentes : **environ 800 Mo de mémoire vidéo pour 50 humains** sur une carte de 8 Go | forum, mars 2026, réponse d'un ingénieur, rapportée par le blog ci-dessus **[source secondaire]** |
| **Cadre d'animation nouveau (UAF)** | Expérimental ; « aucun projet interne ne l'emploie », Fortnite non plus (déc. 2025) ; un premier personnage complet en 5.8, toujours expérimental | présentation Unreal Fest Stockholm, 2025-12-04 ; billet Game Animation Sample 5.7, 2025-12-03 |
| **Motion matching** | Base d'animations en mémoire ; recherche par force brute ou arbre kd sur composantes principales ; 5.8 : « sélecteur » fusionné avec un **choix par pose** ; **première version à deux personnages** (poussée, plaquage) ; dernière mise à jour de l'exemple (« dernière du moteur de génération 5 ») | documentation du motion matching ; billet arttechpost, 2026-08-15 ; émission « Inside Unreal », 2026-08-14 |
| **Contrôleurs appris** | Plugin **expérimental** de la 5.8 : un réseau génère la pose image par image, par **flux** (« flow matching »), avec **trois niveaux de réseaux** (LOD) distillés ; entraîné **dans l'éditeur** avec les données de l'utilisateur. Poids de **15 à 20 Mo**, partagés entre tous les personnages du même contrôleur ; **environ 1 ms de CPU par personnage et par image au meilleur niveau, environ 200 µs au plus bas** ; 4 à 18 heures d'entraînement ; 5 à 10 minutes de données par allure et par style ; les clips ne servent plus à l'exécution ; limites : métadonnées (événements d'animation) mal prises en charge, débogage et contrôle fin moindres | page communautaire du plugin (2026-08-14, mise à jour 2026-08-17), **lue par un extrait en traduction automatique ; page anglaise non relue** ; documentation de l'API, 5.8 ; émission « Inside Unreal », 2026-08-14 |
| **Physique de corps** | Control Rig Physics en **bêta** (ragdoll, mouvements secondaires, pondération par clés) ; nouveau solveur « Dynamics » à particules, **5 fois plus rapide** que l'ancien ; collisions du monde à sens unique (5.7) pour des ragdolls plus fidèles | notes de version 5.7 (2025-11-12) et page 5.8 (2026-06-23) |
| **Reciblage** | 5.7 : meilleur contact pied-sol, écrasement et étirement, conscience spatiale contre l'auto-collision ; 5.8 : options de définition des pieds, jeux de remplacement | mêmes pages |
| **Avenir** | La 5.8 est « la dernière version majeure prévue de la génération 5 » ; le travail passe à la génération 6 | page 5.8, 2026-06-23 |

**Chiffres à retenir pour battre Unreal [inférence, à partir des sources du tableau].**
- **Personnages complets à l'écran.** 10 à 30 dans la démonstration de ville (niveaux 0 et 1),
  500 de niveau « texture ». Un humain numérique complet coûte plusieurs millisecondes de GPU.
- **Coût du contrôleur appris : 1 ms de CPU par personnage et par image** au meilleur niveau :
  à 8,33 ms par image, **8 personnages par cœur** avant tout autre travail.
- **Mémoire : textures d'animation qui croissent avec clips × images × os**, et 800 Mo de poils
  pour 50 personnages.
- **Mouvement réaliste :** un seul mouvement choisi par recherche, ou un réseau expérimental qui
  perd le contrôle fin ; le reste (physique) en bêta.

### 14.6 Mouvement appris : ce qui est publié et ce que ça coûte

| Technique | Chiffres publiés | Matériel | Licence et brevet | Verdict pour nous |
|---|---|---|---|---|
| **Learned Motion Matching** (Ubisoft La Forge, 2020) avec réseaux entièrement connectés | **213,53 µs** de CPU par pas, **12,40 Mo** de poids ; motion matching classique : 78,20 µs, **52,37 Mo** (animation compressée 36,64 Mo, arbre kd 3,68 Mo, traits en demi-flottants 12,05 Mo) | Intel i9-11900K, un fil ; base de 154 130 images à 60 Hz, 96 os | code d'exemple MIT ; aucun brevet trouvé (15.1) | **Le plus simple à écrire** ; moins de 0,25 ms par personnage, déjà **4 à 5 fois moins** que les contrôleurs appris de l'app de référence |
| **Mélange d'experts épars** (Tencent, MIG 2023, revue 2024) | **25,37 µs** de CPU par pas, **9,95 Mo** ; « 8,5 fois moins de CPU » et 80 % de la mémoire de l'approche précédente | même processeur ; les moteurs d'inférence courants ne sautent pas les experts à poids nul : **exécuteur à écrire soi-même** | **demande de brevet US 2026/0260388 A1** (2026-09-03), revendication 1 lue : **interdit** (15.1) | **Pas cette voie** : même gain visé par une autre architecture (14.7) |
| **MotionBricks** (NVIDIA, ACM TOG 2026-07-03) | « 15 000 images par seconde avec 2 ms de latence » ; 350 000 clips dans un modèle | **matériel non précisé** dans le résumé ; les auteurs seuls | licences contradictoires (partie 2) ; échantillons sous licence d'évaluation NVIDIA ; données BONES (licence réservée, 15.3) | **Comparateur de banc** ; pas une dépendance |
| **ARDY** (NVIDIA, ACM TOG 45(4), juillet 2026) | **33 ms** en moyenne par génération (4 pas de diffusion), 63 ms avec 10 pas ; fenêtre de 40 images à 20 Hz | **RTX 4090** | code et modèles « publiés » sur la page, licences **non lues** | **Trop lent pour 120 Hz** ; module éteint, classe B |
| **Diffuse-CLoC** (SIGGRAPH 2025) | modèle de 19,95 M paramètres, environ **1 Go de mémoire GPU** à l'inférence | RTX 4060 avec TensorRT | non lue | idem |
| **UniPhys** (ICCV 2025) | environ **10 images par seconde** (18 avec débruitage graduel) ; l'efficacité « n'était pas l'objectif » | non précisé | non lue | idem |
| **Reciblage de la 5.8 : « AnimGen »** | voir 14.5 | processeur, 1 ms | page de l'app de référence | **le chiffre à battre** |

**Ce que montre l'écart [inférence].** À qualité comparable, une bonne implémentation de réseaux
entièrement connectés (213 µs) est déjà **4,7 fois moins chère** que le meilleur niveau du plugin
de l'app de référence (1 ms, mesure de l'éditeur, matériel non dit). Une inférence **par lots**,
où N personnages partagent les mêmes poids, change l'ordre de grandeur : la multiplication
matrice-vecteur devient une multiplication matrice-matrice. **Aucun chiffre publié ne le mesure
pour des contrôleurs de personnage de jeu** ; MotionBricks annonce 15 000 images par seconde
mais sans matériel **[non vérifié]**. Le banc `prep-anim-appris-lot` (14.9) mesure µs par
personnage à 1, 64 et 1 024 personnages par lot, sur CPU SIMD et sur GPU.

**Vecteurs et tenseurs dans les shaders (matériel).**
- **Vulkan** : extension d'un seul fabricant (NVIDIA) pour les vecteurs coopératifs : « multiplie
  une matrice chargée de la mémoire par un vecteur de chaque fil » **[source : documentation
  Vulkan, 2025]** ; vendeur-neutre sur D3D12 en **aperçu** (modèle de shader 6.9, pilotes NVIDIA,
  Intel, AMD, 2025-06-02) ; la spécification est « **dépréciée** au profit d'un modèle unifié
  matrice-matrice et vecteur-matrice » prévu « dans une version future » (2025-09-11) **[source :
  blogs DirectX]**. **Conséquence : rien de stable à promettre au chemin par défaut.**
- **Metal 4** : tenseur comme ressource, « Shader ML » (réseaux petits dans un shader) et
  encodeur de réseaux entiers (WWDC25, 2025-06-09) ; WWDC26 (2026-06-08) ajoute les tenseurs
  coopératifs **[source : sessions WWDC]**. L'accélérateur de réseaux est dit propre à la puce M5
  dans le guide de programmation **[source : guide MPP d'Apple]** ; sur M2 Max, machine de mesure
  du moment, **le chemin accéléré n'est pas mesurable** (DEC-142 : écrit et bloqué, visible).
- **Repli** : réseau sur le processeur en SIMD, lots de 4, 8 ou 16 personnages (tableau 4.1 de la
  partie 3). Les crates Rust de réseaux restent à lire (licences, version) : **non vérifié**.

### 14.7 Mémoire du motion matching : chiffres et plans

- **Base d'animation et traits.** Pour 154 130 images à 60 Hz sur 96 os : **398,63 Mo bruts,
  36,64 Mo compressés**, traits de 41 valeurs en demi-flottants 12,05 Mo, arbre kd 3,68 Mo
  **[source : MIG 2023, Kleanthous et Martini]**.
- **Mouvement avec environnement** (arXiv 2510.22632, 2025-10-26, SCA ou revue à confirmer **[non
  vérifié]**) : la recherche tient compte des obstacles et des autres agents **dans la recherche
  elle-même** ; **10 fois plus rapide qu'une recherche linéaire** après optimisations ; **environ
  50 Mo non compressés** pour 101 026 poses ; un paramètre de « hardiesse de recherche » règle le
  compromis qualité-coût par personnage (niveaux de détail de foule) **[source : arXiv]**. Cela
  répond à un défaut de la partie 1 : dans l'app de référence, la trajectoire planifiée et la pose
  sont deux calculs séparés (ANI-F21, T-IA-1).
- **Deux personnages dans une recherche** : la version 5.8 en a une première forme (poussée,
  plaquage) ; le moteur de recherche d'ordre de personnages sérialise les îlots (ANI-F34). Notre
  exigence EX-50 (messages entre lots, jamais de barrière) tient toujours.

### 14.8 Jeux et studios : qui fait le mieux, avec quelles preuves

| Jeu ou studio | Ce qu'on sait | Qualité de la preuve |
|---|---|---|
| **ARC Raiders** (Embark, 2025) | Robots à plusieurs pattes : **locomotion apprise par renforcement** dans un moteur physique, avec « préférences de style » par un discriminateur entraîné sur des animations d'animateurs (« adversarial motion priors ») ; **un réseau par tâche** (avancer, s'arrêter, piétiner), choisi par l'arbre de comportements ; perception par nuage de points avec résultats de rayons mis en cache ; « **cinq à dix personnes pendant des années** » ; entraînement dans le nuage avec un outil maison ; la partie apprise est « seulement la locomotion » ; au début, le style était « pas assez bon » et le système a failli être retiré | source : page GDC, 2026-03-11 ; interview 80.lv, 2026-03-31 ; compte rendu de 4Gamer, 2026-03-12 ; coût d'inférence par robot **non donné** |
| **GTA 6** (Rockstar) | **Aucune présentation technique de Rockstar.** Analyse de la bande-annonce 2 par Digital Foundry (2025-05-08) : cheveux probablement en brins, animation secondaire des vêtements, peau très travaillée. Un ancien animateur décrit des os « physiques » de tissus mous simulés à chaque image (2026-01-04, source secondaire) ; une vidéo tierce (2026-11) parle de « plus de 600 000 animations » et d'un système d'adaptation à la taille des personnages | **non vérifié** : aucune source primaire ; la partie « Euphoria » (simulation de système nerveux moteur de NaturalMotion) vient de la FAQ de NaturalMotion (archive 2010) et d'une interview de 2006 |
| **The Last of Us Part II** (Naughty Dog) | Passage au motion matching pendant la production ; la présentation GDC titre « joie initiale, frustration, peur » | **titre et résumé de GDC Vault seulement** ; rien n'est lu |
| **Jeux EA Sports** (HyperMotionV, FC 25) | Données volumétriques tirées de **plus de 180 matchs** ; **1 847 athlètes avec mouvement du corps entier dans FC 25**, contre 1 373 avec le haut du corps seul dans FC 24 ; des modèles d'IA remplissent les trous | EA, 2024-05-08 et 2024-07-25 (pages officielles) ; exposé GDC « Motion Matching at EA: Five Years Later » : **résumé seulement**, année non lue |
| **Madden NFL 21** (EA SEED) | **Tissu par réseau de neurones** : inférence **20 µs** de CPU (temps de fil) par joueur ; **115 µs de GPU** par joueur pour la déformation ; « la plus grande partie du temps ne vient pas du réseau » | diapositives SIGGRAPH 2021 de l'équipe ; ancien (2021) ; ordre de grandeur utile |
| **Fort Solis** (Fallen Leaf) | Motion matching, déformation à l'exécution, **60 images par seconde sur PS5** | résumé de GDC Vault seulement |
| **Assassin's Creed Unity** (2014) | 12 000 agents dont 120 animés (partie 2) | ancien ; **Assassin's Creed Shadows : non lu** |

**Conclusion honnête [inférence].** Pour GTA 6 et The Last of Us Part II, **on ne peut pas
chiffrer** ce que fait le jeu : Rockstar n'a rien publié et le résumé de Naughty Dog ne donne
aucun chiffre. Ce qui est prouvé : (a) des jeux livrés font du motion matching depuis des années ;
(b) un jeu à gros tirage livre un contrôle physique appris pour des robots ; (c) un studio livre un
tissu appris à 20 µs de CPU par joueur ; (d) personne ne publie de chiffre de coût de contrôle
physique appris **pour des humains** en jeu.

### 14.9 Écosystème de code Rust et C : ce qu'on peut lire, ce qu'on ne peut pas lier

| Projet | Licence | Lu | Verdict |
|---|---|---|---|
| `ozz-animation-rs` 0.11.0 (2025-10-14) | **MPL-2.0**, nécessite un compilateur de nuit | crates.io | refusé (partie 2) |
| `sylphx-keel-anim` 0.1.7448 (2026-12-05) | **BSL 1.1** (source visible ; gratuit sous 1 M$ de revenu) | crates.io | refusé : hors liste blanche |
| `anymotion` 0.1.1 (2025-12-31) | Apache-2.0 | crates.io | prototype : ni mélange, ni cinématique inverse, ni compression |
| `myth_animation` 0.2.0 (2026-04-07) | MIT ou Apache-2.0 | lib.rs | jeune ; non lu en détail |
| **marrow** (dépôt créé le 2026-06-18, 20 étoiles) | **MIT**, C11, sans dépendance ; « par lots d'abord » ; démonstration annoncée de 65 536 personnages (premier plan CPU, foule GPU cuite) | page GitHub | **comparateur de banc**, non lié ; chiffres **non vérifiés** |
| `dem-bones` d'EA SEED | **BSD-3**, C++ à en-têtes seuls (Eigen, OpenMP) | dépôt GitHub, 2019 | outil du cuiseur possible (14.7 de la partie 7) |
| **OpenRigLogic** (Epic) | **MIT**, C++ avec liaisons Python | dépôt GitHub, 2026-06 | **comparateur de banc de visage** ; voir 15.2 |

**Constat.** Il n'existe toujours **aucun runtime d'animation en Rust à licence admise, mûr**,
avec compression, mélange et cinématique inverse. Cela confirme DEC-179 (codec à nous) et le choix
d'écrire l'évaluation par lots en Rust sûr **[inférence]**.
