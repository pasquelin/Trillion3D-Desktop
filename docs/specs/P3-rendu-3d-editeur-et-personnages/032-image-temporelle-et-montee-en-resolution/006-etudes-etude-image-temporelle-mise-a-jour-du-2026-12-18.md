# Étude de l'image temporelle : anti-crénelage, agrandissement, génération d'images, effets de fin d'image (mise à jour du 18 décembre 2026) — partie 4/4
Index : [etude-image-temporelle.md](002-etudes-etude-image-temporelle.md)

## 0. Comment lire cette mise à jour

- Cette partie complète les parties 1 à 3 (état au 18 novembre 2026). Elle ne répète pas ce qui y est juste.
  Elle corrige ce qui est faux ou ce qui était « non vérifié ».
- Marques : **source** (lu sur la page citée, `[S#]` renvoie à la section 9, numéros à partir de S48),
  **inférence** (mon raisonnement pour notre moteur), **non vérifié** (vu dans un résumé, ou page illisible).
- Méthode. Environ 40 recherches web, puis des lectures directes : API de GitHub (licences, versions),
  API d'arXiv (résumés datés), Google Patents (revendications), diapositives du SIGGRAPH 2026.
  Ces lectures directes n'utilisent pas l'outil de recherche. Le budget de DEC-164 n'est pas dépassé.
- Aucun chiffre ci-dessous n'est une mesure de notre moteur. Chaque chiffre porte son matériel quand la source le donne.
- Les arbitrages déjà pris par le mainteneur le 2026-12-18 (DEC-324) sont respectés. Cette partie leur ajoute des preuves, elle ne les remet pas en cause.
- Renvois : la latence d'affichage et le HDR côté écran restent dans `etude-affichage-latence.md` ;
  le débruitage de la lumière indirecte reste dans `etude-rendu.md`.

## 1. Ce qui a changé depuis le 18 novembre 2026

**Résultat.** Entre le 18 novembre et le 18 décembre 2026, je n'ai trouvé aucune publication qui renverse une
recommandation de la partie 3. **Inférence** : le gain de cette mise à jour vient surtout de sources que
l'étude du 18 novembre n'avait pas pu lire (quota épuisé), pas de faits neufs.

| Date | Fait | Source | Effet sur l'étude |
|------|------|--------|-------------------|
| 2026-11-20 | CIDER : agrandissement par diffusion causale (réseau génératif) ; 8× de 120p à 960p à environ 13 images par seconde ; 336 000 images de deux jeux | [S56] arXiv 2611.26963 | confirme que le génératif n'entre pas dans un budget de 8,33 ms ; piste écartée (§4, T5) |
| 2026-12-18 | Arm : couche d'émulation des extensions ML de Vulkan, version 0.12.0 | [S69] GitHub | l'émulation sur n'importe quel GPU Vulkan continue d'avancer (soutient R5) |
| 2026-12-16 | Arm : « Neural Graphics SDK for Game Engines » (NSS et NFRU) mis à jour, code MIT | [S53] GitHub | nouvelle référence de contrat d'agrandisseur à réseau (§2.2) |
| 2026-12-14 | Arm : « Neural Graphics Model Gym » mis à jour ; dernière version 0.4.0 du 2026-08-03 ; Apache-2.0 | [S54] GitHub | outil d'entraînement toujours ouvert |
| 2026-12-04 | wgpu 31.0.0 ; la 30.0.0 (2026-07-01) ajoute le produit de matrices coopératives de Metal en f16 vers f32 | [S66] CHANGELOG | lève une partie du « non vérifié » sur les matrices coopératives (§2.8) |
| 2026-12-11 | Slang v2026.24 (puis 2026.24.1 le 2026-12-15) | [S66] releases GitHub | version courante ; support des matrices coopératives **non vérifié** |

## 2. Ce que l'étude n'avait pas pu lire, maintenant lu

### 2.1 PSSR 2 de Sony : les diapositives (corrige §4.3, partie 2)

Les diapositives du SIGGRAPH 2026 (mises à jour le 2026-08-13) sont lisibles. J'ai lu leurs **notes de l'orateur**
(texte extrait du PDF). Les images des diapositives ne sont pas lues. **Source** [S48] :

- Le but n'est pas seulement mieux que l'agrandisseur temporel classique. C'est la **même qualité à une résolution de rendu plus basse**, pour rendre du temps GPU aux jeux.
- Version de lancement : un réseau qui **prédit la couleur** et prend en charge tout (rejet de l'historique, mélange, anti-crénelage, points brillants). Entrée et sortie en 11-11-10 bits flottants, réseau en 8 bits : il doit réapprendre un codage de la grande plage.
- Problèmes : instabilité temporelle (surtout les lumières lentes, comme l'éclairage global), netteté faible à 2,5× et 3×, **gradient qui s'évanouit** (les liens entre images éloignées s'apprennent mal), entraînement d'environ **4 mois de GPU**.
- Version améliorée : un réseau qui **prédit un noyau de filtre** (KPN, « kernel predicting network »). Il sort des **poids de mélange**, pas de la couleur. Le mélange reste un calcul classique et explicite.
- Le mélange explicite en somme pondérée a la forme d'une porte de type GRU. Le gradient vers la couleur de l'historique devient **une seule multiplication**. Les liens lointains dans le temps redeviennent apprenables.
- Entrée : la luminance passée telle quelle et la **distance de chrominance** (écart Cb, Cr entre entrée et historique), non la couleur absolue. Sans cela (luminance seule), le fantôme est fort. La couleur relative évite aussi les biais du jeu de données (« les particules sont orange »).
- Noyau : le noyau 3×3 à 9 sorties généralisait mal aux forts agrandissements. Remplacé par un **filtre gaussien elliptique** (3 sorties), appliqué **dans l'espace d'entrée** : il garde 9 échantillons distincts à 1× comme à 3×.
- Garantie notée par l'orateur : une gaussienne ne sort pas de l'**enveloppe convexe** (le plus petit ensemble convexe qui contient les échantillons) des échantillons d'entrée. Le modèle est donc « reconstructif plutôt que génératif ».
- Répartition : environ **90 % des paramètres à 540p ou moins** (contre environ 30 % avant). Le réseau fait très peu de travail à 4K.
- Résultats annoncés : meilleure qualité à toutes les résolutions d'entrée, moins d'instabilité, moins de temps GPU et de mémoire, entraînement de **4 mois de GPU à moins d'une semaine de GPU** (surtout par des changements de quantification).
- Contexte : projet de recherche commun avec AMD (nom « Amethyst ») ; environ 100 jeux ; exemple d'agrandissement ×3 de 720p vers 2160p. Aucun chiffre en millisecondes dans les notes.
- **Inférence** : ceci confirme la recommandation 1 (le réseau prédit des poids) et la précise. Le plan de l'étage 2 devient : noyau elliptique de 3 sorties dans l'espace d'entrée, entrée en luminance et distance de chrominance, mélange explicite, paramètres surtout à basse résolution.

### 2.2 Arm Neural Super Sampling : même famille, code MIT (complète §4.3)

**Source** [S53] (dépôt GitHub, README et documentation NSS lus le 2026-12-18) :

- Le SDK contient **NSS** (agrandissement) et **NFRU** (interpolation d'images). Code sous **licence MIT**. Dérivé du SDK FidelityFX 1.1.3 d'AMD, avec une interface Vulkan seule.
- NSS est un KPN : le mode Qualité utilise un **filtre dense 6×6 à 36 canaux** ; les modes Équilibré et Performance sont moins chers. Le rapport **2×** est celui conseillé ; les autres rapports passent par une table de décalages recalculée à chaque appel.
- Historique : le SDK sait **gérer lui-même l'historique** (drapeau « managed history »). Sinon l'appelant fait tourner deux textures (« ping-pong »).
- Entrées : couleur jitterée en R11G11B10, profondeur, vecteurs de mouvement, exposition (valeur ou texture 1×1), jitter. Un drapeau **retire le jitter des vecteurs** si l'appelant les donne avec jitter.
- Pour la profondeur de champ avant l'agrandisseur : la documentation dit avoir un **support expérimental** et « ne pas garantir de bons résultats pour toutes les configurations ». C'est un avertissement pour le banc B7.
- Limites avouées : Vulkan seulement (ni D3D12 ni Metal) ; modèles quantifiés seulement.
- Licences : **code MIT** ; **poids** (fichiers VGF) sous la « Arm AI Model Community License v1.0 » ; guide du développeur en CC BY-ND 4.0 ; « aucun droit de brevet ni de marque n'est concédé ».
- Greffon pour l'app de référence : MIT, versions 5.4 et 5.6. **Inférence** : l'app de référence reçoit donc déjà, par greffons, DLSS, FSR, XeSS et NSS en plus de son agrandisseur maison. « Battre Unreal » veut dire battre l'ensemble, pas seulement TSR.
- **Inférence** : deux fournisseurs indépendants (Sony 2026, Arm 2025-2026) ont convergé sur un réseau qui prédit un noyau, avec mélange explicite. C'est le signal le plus fort de cette mise à jour.

### 2.3 « Frozen History » : l'enregistrement exact des images (nouveau)

**Source** [S55] : Yu et Zhao, arXiv 2610.15752, **2026-10-11**, code sous **licence MIT** (dépôt mis à jour le 2026-10-12).

- Constat : avec des vecteurs exacts, une **perte de cohérence temporelle** (« temporal loss ») apprise avec un poids trop fort apprend au réseau à **recopier l'historique** sur les pixels fixes. Il cesse d'accumuler. Des vecteurs imprécis cachent ce défaut à l'entraînement.
- Quatre erreurs d'enregistrement que l'entraînement peut cacher : (1) vecteurs qui **portent le jitter** ; (2) **un seul champ de mouvement** pour les deux grilles (basse et haute résolution) ; (3) profondeur jitterée ; (4) chemin de saut (« skip ») non recalé.
- Un test **sans modèle** (un « oracle ») montre que le gel coûte cent fois moins quand l'enregistrement est exact.
- Résultat : avec un petit poids temporel et un **accumulateur normalisé**, un réseau simple améliore le meilleur PSNR publié du jeu QRISP de **0,34 à 0,62 dB** à ×2, ×3 et ×4 vers 1080p. À ×2, l'**écart-type sur pixels fixes est le quart de celui de DLSS 2**. Sans réentraînement, il dépasse les méthodes temporelles classiques d'au moins 4,4 dB sur une capture d'Arm.
- Matériel : mesures de temps sur un **H200** (carte de centre de calcul) : 2,03 ms par image 1080p pour le plus gros modèle, 0,201 ms pour la variante « shift-MLP » ; **pas notre matériel**, valeurs non transférables. Le texte donne aussi 24,4 % et 6,3 % d'un budget de 8,33 ms (120 Hz) sur H200 pour deux configurations dont l'extraction a perdu les noms.
- **Inférence** : trois usages pour nous. (a) Les quatre erreurs deviennent des **tests obligatoires** du contrat de mouvement (R3, R4). (b) Elles justifient « converger puis geler » (T-RND-50) : un réseau bien enregistré copie son historique à presque aucun coût. (c) Elles fixent la règle d'entraînement : petite perte temporelle, accumulateur normalisé.
- La même règle sur le jitter figure chez les fabricants : MetalFX demande des vecteurs **sans jitter**, faute de quoi l'erreur peut atteindre un pixel et fait scintiller les bords **source** [S52] (WWDC26, session 359). C'est cohérent avec R4.

### 2.4 DLSS 5 : ce que c'est, et pourquoi ce n'est pas un agrandisseur (corrige §12, partie 3)

L'étude du 18 novembre disait « DLSS 5 : rien lu de sûr ». C'est maintenant lu.

- **Source** [S49] (NVIDIA, **2026-09-01**) : DLSS 5 est un « rendu neuronal guidé en 3D ». C'est l'**étape finale** du pipeline. Il lit la couleur de l'image et les vecteurs de mouvement. Il ajoute de l'éclairage et des détails de matériau (diffusion sous la peau, lumière à travers les cheveux, ombres de contact). Une image entre, une image sort. NBA 2K27 en est le premier jeu, sur cartes **RTX 50** seulement. Des modèles au choix, des curseurs « structure » et « tonalité », des masques par objet.
- **Source** [S50] (NeoTeo, 2026-10-14, qui cite l'annonce NVIDIA du 13 octobre) : modèle d'environ **118 millions de paramètres**, deux fois plus rapide que celui de septembre, 20 % de mémoire vidéo en moins à 4K, surcoût GPU divisé par deux. **Non vérifié** : ces chiffres sont des affirmations de NVIDIA ; aucun coût en ms n'est publié.
- **Source** [S51] (ITsvet, 2026-07-22, article de seconde main) : trois modèles A, B et C ; 4K à plus de 60 images par seconde en moins de 16 ms. **Non vérifié** ; des mesures de communauté (non lues) parlent d'une forte baisse d'images par seconde dans NBA 2K27.
- **Inférence** : DLSS 5 **change le contenu** de l'image (c'est du « génératif guidé »). Notre agrandisseur ne doit pas le faire (garantie de l'enveloppe convexe, §2.1). Le coût et la mémoire (118 M de paramètres) sont d'une autre classe que les 1 à 3 ms de la partie 2. Il reste réservé aux cartes RTX 50.
- **Inférence** : un adaptateur DLSS 5 reste possible plus tard comme module éteint (DEC-146), jamais comme chemin de base. Voir la question Q9.

### 2.5 Apple : MetalFX redessiné et les outils de réseaux (complète §4.2 et §4.10)

- **Source** [S29] (Apple, nouveautés de Metal, WWDC 2026) : l'agrandisseur temporel redessiné emploie le moteur neuronal **et les accélérateurs neuronaux des M5 Pro et M5 Max**. **Inférence** : le M2 Max de la machine de mesure n'a pas ces accélérateurs ; ce modèle n'y est pas mesurable. **Non vérifié** : le comportement du nouveau MetalFX sur M2 Max.
- **Source** [S52] (WWDC26, session 359) : l'API de tenseurs (« tensorOps ») permet d'écrire de petits réseaux **dans un shader**, à tout étage du pipeline ; l'encodeur ML lance un modèle entier dans le même tampon de commandes. Apple montre un **étalonneur neuronal** (type HDRNet, 2017) qui remplace toute la chaîne d'étalonnage, entraîné sur des images étalonnées à la main, et un réseau minuscule entraîné **en ligne** pendant le jeu.
- **Source** [S52] : l'agrandisseur-débruiteur MetalFX accepte une **couche de transparence** (juste agrandie, puis composée) et un **masque de force de débruitage**. **Inférence** : c'est la même forme que « transparence en image séparée et masque » retenue par DEC-324.
- **Inférence** : l'étalonneur neuronal est lié à Metal 4 et à du matériel récent ; il ne passe pas la règle d'égalité des plateformes (DEC-148). La table 3D (une lecture de texture) reste la recommandation (R8).
- **Non vérifié** : si les tenseurs de Metal 4 tournent sur le M2 Max (sans accélérateur neuronal) et à quelle vitesse. La session 262 de la WWDC 2025 n'en parle pas dans le texte lu. À mesurer au banc B3.

### 2.6 FSR : version 2.4.0 et code fuité (complète §4.2)

- **Source** [S63] (AMD, FSR SDK **2.4.0, 2026-10-28**) : FSR 4.1.2 ajoute les RX 6000 (RDNA 2) et les processeurs Ryzen AI ; un **modèle allégé de moins de la moitié de la taille du modèle INT8** pour APU et consoles portables ; Vulkan à parité avec D3D12 ; cadence d'images assistée par le pilote (RX 9000 et pilote 26.10.1 ou plus). Les effets ML restent des **DLL précompilées**.
- **Source** [S65] : le dépôt du SDK ne contient pas de fichier de licence à la racine (seulement un avis sur les tiers). **Non vérifié** : la licence du SDK en dehors des exemples.
- **Source secondaire** [S64] : en 2025, AMD a publié par erreur des fichiers du code de FSR 4 (version INT8 incomplète). Le blog affirme qu'ils étaient sous licence MIT. **Non vérifié** (avis juridique d'un blog). **Inférence** : règle d'hygiène : personne ne lit ni ne reprend ce code. Voir la question Q11.

### 2.7 Licences lues le 2026-12-18 (corrige les « non lue » de la partie 3)

Lecture par l'API de GitHub (champ « licence » et fichiers). Ce n'est pas un avis juridique.

| Élément | Licence lue | Recommandable (DEC-061) ? | Source |
|---------|-------------|---------------------------|--------|
| NRD (débruiteurs de NVIDIA), version 4.18.0 du 2026-10-30 | « NVIDIA RTX SDKs LICENSE » (licence propre, SDK DLSS, NGX, RTXGI, RTXDI, NRD) | **non** (hors liste blanche) | [S65] |
| Khronos PBR Neutral | Apache-2.0 pour le dépôt ; CC BY 4.0 pour le texte | oui (code) | [S65] |
| Tony McMapface | Apache-2.0 (dépôt) ; dernière mise à jour 2023 | oui | [S65] |
| AgX (Sobotka) | aucune licence détectée | **non vérifié** | [S65] |
| ACES : cœur (`aces-core`) | Apache-2.0 | oui | [S65] |
| ACES : configuration OCIO, version 4.0.0 du 2025-10-02 | BSD-3-Clause | oui | [S65] |
| FLIP (NVIDIA) | BSD-3-Clause (texte lu) | oui (outil de banc) | [S65] |
| ColorVideoVDP | MIT ; version 0.5.7 du 2026-08-02 | oui (outil de banc) | [S65] |
| « Frozen History » (code) | MIT | oui (lecture, banc) | [S55] |
| Arm NSS, NFRU (SDK) | MIT pour le code ; poids sous licence propre | code oui ; poids **non** | [S53] |
| Arm Model Gym | Apache-2.0 | oui | [S54] |
| Streamline (NVIDIA), XeSS | champ « licence » absent ; XeSS : licence propre déjà lue (binaire seul) | **non vérifié** pour Streamline | [S65] |

### 2.8 Plateformes : matrices coopératives (lève une partie du « non vérifié » de §4.3 et §5)

- **Source** [S66] (CHANGELOG de wgpu) : la version 30.0.0 (2026-07-01) ajoute, pour Metal, le produit de matrices coopératives avec entrées f16 et résultat f32 ; une version antérieure ajoute les chargements et stockages coopératifs. La version 31.0.0 date du 2026-12-04. **Non vérifié** : quelles variantes de matrices wgpu et Slang exposent aujourd'hui sur D3D12 et Vulkan. **Hors sujet** : le choix de wgpu n'est pas décidé ici (couche d'accès au GPU).
- **Source** [S66] : wgpu sait lire les caractéristiques HDR de l'écran (`Surface::display_hdr_info`). **Renvoi** : `etude-affichage-latence.md`.
- **Source** [S67] (documentation de Dawn, date non lue) : le web a une extension **expérimentale** « subgroup matrix » (matrices de sous-groupe) ; la note dit qu'elle n'est pas mise en œuvre sur D3D (phrase ambiguë, **non vérifié**). **Inférence** : l'étage 2 reste « bloqué visible » sur le web (DEC-142) ; l'étage 1 suffit.
- **Non vérifié** : l'état final des vecteurs coopératifs de D3D12 (modèle de shader 6.9). Une page de presse dit que le modèle 6.9 arrive avec le SDK Agility ; je n'ai pas lu la note de version.

## 3. Brevets : ajouts à la section 3 (partie 1)

Lecture de la **revendication 1** sur Google Patents le 2026-12-18. Je n'ai pas lu les autres revendications indépendantes, sauf
pour le premier brevet. Statut, entretien, antériorités et pays hors des États-Unis : **non vérifiés**.
**Ce n'est pas un avis juridique.** Les échéances sont une inférence (vingt ans après le dépôt, ajustements exclus).

| Brevet | Titulaire ; octroi ; priorité | Ce que dit la revendication 1 | Ce qui nous touche |
|--------|-------------------------------|-------------------------------|--------------------|
| US 12,211,183 B2 [S62] | Arm ; 2025-01-28 ; 2022-08-01 | **méthode** : un réseau produit une carte de caractéristiques ; on la **déforme par les vecteurs de mouvement** ; on la **redonne au réseau** avec l'entrée suivante ; on applique la sortie au signal (anti-crénelage temporel en dépendante 2). Indépendantes probables : 1 (méthode), 11 (appareil), 16 (article), d'après le début des revendications | **élevé** : le réseau à « caractéristiques récurrentes » de la partie 2 (§4.3, point 2) tombe dans cette forme. Échéance nominale vers 2042 (inférence) |
| US 11,367,165 B2 [S62] | Meta ; 2022-06-21 ; 2020-05-19 | **méthode** : cartes de caractéristiques de l'image courante et des précédentes, **agrandies**, puis **déformées** par le mouvement, puis un modèle appris produit l'image reconstruite (c'est le papier NSRR de 2020) | **moyen** : même famille de formes ; vers 2040 (inférence) |
| US 12,711,576 B2 [S62] | Arm ; 2026-08-18 ; 2023-09-25 | **méthode** : placer les valeurs d'une image basse résolution sur la grille haute résolution **d'après les vecteurs de jitter**, chaque position de sortie portant un « vecteur de jitter agrandi » (écart entre position placée et centre de pixel de sortie) ; dépendantes : mélange avec un historique déformé par des coefficients d'un réseau | **à lire** : très général ; tout agrandisseur temporel place des échantillons d'après le jitter. **Inférence** : des antériorités probables (agrandisseurs de 2014 à 2021) ; **c'est au conseil de trancher** |
| US 12,749,148 B2 [S62] | Arm ; 2026-09-29 ; 2023-10-30 | **méthode** : projeter des composantes d'éclairage, **débruiter en gardant les vecteurs de jitter**, puis agrandir ou lisser dans le temps avec ces vecteurs | **moyen** pour le « troisième étage » (agrandisseur-débruiteur, §4.5, partie 2) : ne pas l'écrire avant lecture |
| US 12,400,293 B2 [S62] | Intel ; 2025-08-26 ; 2021-08-19 ; statut « actif » | **processeur graphique** qui exécute un réseau convolutif à **précision mixte** (encodeurs et décodeurs) sur historique, couleur courante et vitesse ; dépendante 5 : noyaux par pixel et poids de mélange | **faible à moyen** : revendication liée au **matériel** (comme les brevets de NVIDIA de la partie 1) ; **inférence** |
| US 12,450,698 B2 [S62] | Intel ; 2025-10-21 ; 2021-11-05 | **processeur graphique** qui débruite et agrandit **ensemble** des données de tracé de rayons dans **un seul réseau** (extracteur commun, réseau de noyaux, bloc de filtrage) ; dépendante : INT4 ou INT8 | **faible** pour P3 (liée au matériel) ; à relire en P10 |
| US 12,749,147 B2 [S62] | Sony ; 2026-09-29 ; 2023-12-21 | **méthode** de génération d'images : un **plongement** de la première image sert à **prédire une image synthétique** avant le plongement de la suivante ; on l'affiche après la première ; dépendantes : entrées de la manette, vecteurs de mouvement | **élevé pour une génération neuronale par extrapolation**. Complète T-NON-4. Lien avec la demande US 2026/0320740 A1 de Sony (partie 1, §3.4) : même famille possible, **non vérifié** |
| US 12,664,608 B2 [S62] | Apple ; 2026-06-23 ; 2022-09-23 | **méthode** pour appareils portés : caméras, pose du corps, représentation 3D, réseau qui produit des images supplémentaires | **hors sujet** (réalité étendue) |

Règles de conception proposées (**inférence**), à ajouter à T-NON-5 après avis du conseil :

1. **Aucune carte de caractéristiques du réseau n'est déformée par les vecteurs puis redonnée au réseau.** L'historique est la **couleur de sortie** (et au plus un canal de confiance). Le réseau n'a pas de mémoire cachée.
2. **Aucun étage « débruiter en gardant le jitter puis agrandir » avant lecture** de US 12,749,148 (le troisième étage reste « non écrit »).
3. **Aucune génération d'images par plongement neuronal prédit avant l'image suivante** avant lecture de US 12,749,147. Une extrapolation **sans réseau** (§4, T6) est à relire, mais ne porte pas le mot « plongement ».
4. **Écrire l'étage 1 sans « vecteur de jitter agrandi » par pixel de sortie** tant que US 12,711,576 n'est pas lu. **Inférence** : le poids de chaque échantillon peut se calculer par noyau (distance du centre de l'échantillon au centre du pixel de sortie), ce qui est la forme publique de Karis (2014) ; à confirmer.
5. **Coût de la règle 1** : à mesurer (banc B13). Qualcomm (ICCV 2023) montre que 4 canaux d'historique suffisent contre 48 pour Xiao (partie 2, §4.3) ; la perte de qualité d'un réseau sans mémoire cachée reste **non vérifiée**.

## 4. Comment battre Unreal : les techniques, le gain attendu

Rappel : l'app de référence reçoit TSR (maison, réglé à la main, 44 variables) **et**, par greffons, DLSS, FSR, XeSS, NSS (§2.2). Les chiffres d'Unreal viennent de la spec `001-etude-reference.md` (lecture du source, calculs sur les formats, aucune mesure).

| # | Technique | Gain attendu contre Unreal | Source | Marque |
|---|-----------|----------------------------|--------|--------|
| T1 | **Réseau à noyau elliptique (KPN)** : 3 sorties, dans l'espace d'entrée, entrée en luminance et distance de chrominance, mélange explicite ; paramètres surtout à 540p ou moins ; poids à nous | qualité et **stabilité** à 2,5× et 3× ; plus de règles à la main (TSR-F8) ; moins de temps GPU qu'un réseau de couleur ; entraînement **moins d'une semaine de GPU** | [S48] (Sony), [S53] (Arm) | source ; gain sur **nos** scènes : **pari à mesurer** |
| T2 | **Historique minimal** : couleur de sortie en 11-11-10 bits (4 octets par pixel) plus masques ; pas de guide, ni moiré, ni résurrection | à 4K : 3840×2160×4 octets = **33,2 Mo** pour la couleur (calcul) ; avec un canal 8 bits de confiance ≈ **41,5 Mo** (calcul). Unreal (calculs de 001 §7) : **740 Mo** niveau Epic avec résurrection, **200 Mo** sans, environ **120 Mo** avec un historique à 100 % (33 + 8 + 60 + 15 + 4). Soit **3 à 18 fois moins** | calcul sur [001 §7] et formats | inférence (calcul) ; mémoire des masques et du réseau **non incluse** ; Unreal calculé, jamais mesuré |
| T3 | **Enregistrement exact + petite perte temporelle + accumulateur normalisé**, avec les quatre tests de §2.3 | pixels fixes : écart-type du quart de celui de DLSS 2 à ×2 (publié sur QRISP) ; +0,34 à +0,62 dB sur la meilleure valeur publiée | [S55] | source ; **autre matériel (H200)** et autre jeu de données |
| T4 | **Converger puis geler** (T-RND-50) : un réseau bien enregistré copie son historique à presque aucun coût ; jitter figé, passes sautées | Unreal garde toute sa chaîne de passes en pause (TSR-F2, CL-8) ; nous : coût **quasi nul** sur scène fixe, moins d'énergie | [S55] (principe), 001 TSR-F2 | inférence ; **B5** à mesurer |
| T5 | **Garantie « reconstructif »** : la sortie reste dans l'enveloppe convexe des échantillons d'entrée et d'historique ; test automatique sur chaque réseau ; aucun agrandisseur génératif dans le moteur | stabilité et fidélité à l'art ; aucun « visage qui change » ; DLSS 5 et CIDER ne l'offrent pas | [S48], [S49], [S56] | source (principe, Sony) ; propriété **à prouver** sur nos poids |
| T6 | **Extrapolation sans réseau** (cache en couches des surfaces visibles) comme piste pour la fluidité : zéro latence d'affichage ajoutée | pas d'image d'avance (l'interpolation en ajoute une) ; publié : jusqu'à **250 Hz en 4K**, passe d'éclairage de 2 à 6 ms par image rendue, sur **RTX 5090** (Vulkan) ; limite : personnages animés et déformations | [S57] | source ; **autre matériel** ; brevets non lus (§3, règle 3) ; module éteint, compté à part (DEC-163) |
| T7 | **Contrat de mouvement sans jitter**, recalé à la sortie, avec masque de transparence et force de débruitage | fin des fantômes de transparence (CL-10) ; accord avec MetalFX et Arm | [S52], [S53] | source |
| T8 | **Fin d'image à coût compté** : tonalité par table 3D, bloom pyramidal, exposition par histogramme (partie 2, R8) ; métriques de qualité dans un espace perceptuel | budget ≤ 0,8 ms ; Unreal garde un bloom à six flous et un histogramme à 64 cases (024) | [S61], parties 2 et 3 | inférence ; **B6** à mesurer |

**Pourquoi des techniques à la mode ne conviennent pas** (source ou inférence) :

- **Diffusion causale (CIDER)** : 13 images par seconde, trop lent pour 120 ; génératif ; écarté **[S56]**.
- **DLSS 5** : change le contenu ; 118 M de paramètres ; RTX 50 seulement ; module éteint possible, pas un chemin de base **[S49, S50]**.
- **Étalonneur neuronal d'Apple** : lié à Metal 4 et à du matériel récent ; ne respecte pas l'égalité des plateformes (DEC-148) **[S52]**.
- **Génération d'images par réseau avec plongement** : brevet de Sony ; attendre le conseil (§3).

## 5. Les effets de fin d'image : ce que cette mise à jour ajoute

- **Fines structures (cheveux, feuillage)** — DEC-324 éteint le masque des objets fins aux niveaux bas. **Source** [S58] (arXiv 2605.17557, 2026-05-17, mis à jour le 2026-08-31) : une reconstruction neuronale du tampon de couverture des cheveux coûte environ **0,8 à 1,0 ms** (matériel non lu : mesures avec Nsight, donc une carte NVIDIA) et bat DLSS et FSR sur les cheveux d'après les auteurs. **Inférence** : un module « cheveux » séparé est cohérent avec un masque éteint aux niveaux bas. **Non vérifié** : le matériel exact et la licence du code.
- **Lentille (éclats, aberration, distorsion)** — **Source** [S59] (arXiv 2605.04017, 2026-05-05) : un modèle précalculé de lentille (longueur d'onde en entrée, sortie de Fresnel) reproduit distorsion, aberration chromatique, coma et éclats, « un ordre de grandeur plus vite » que le tracé de rayons complet ; limité aux lentilles fixes à symétrie de révolution. **Inférence** : piste pour le module « éclats d'objectif » éteint par défaut (R8) ; **non vérifié** : coût en ms, licence.
- **Profondeur de champ avant l'agrandisseur (DEC-324, banc B7)** — deux avis de plus contre : Arm déclare l'ordre « profondeur de champ puis NSS » **expérimental** [S53] ; Sony note que les effets faits **avant** l'agrandisseur éloignent les motifs dans le temps et rendent la reconstruction plus dure [S48]. **Inférence** : B7 doit tester explicitement la netteté et la stabilité de l'agrandisseur avec et sans profondeur de champ en amont.
- **Mémoire des agrandisseurs des fabricants (DEC-324)** — Arm propose les deux modes (« managed history » ou ping-pong par l'appelant) [S53] ; MetalFX garde l'historique dans l'objet du système [S52, 001 §15]. **Inférence** : la décision du mainteneur (le moteur tient la mémoire) est réalisable avec les deux ; l'adaptateur choisit le mode.
- **Métriques** — **Source** [S61] (SIGGRAPH 2026, séances d'affiches) : en espace perceptuellement uniforme, TOPIQ, DISTS et ColorVideoVDP **battent** les métriques faites pour l'étalonnage (TMQI, FFTMI). **Inférence** : les bancs B6 et B8 comparent des images étalonnées : ils lisent les métriques dans un espace perceptuel, pas en linéaire.
- **Échantillonnage adaptatif contre agrandissement** — **Source** [S60] (SIGGRAPH 2026, arXiv 2602.08642) : sous 1 échantillon par pixel, un échantillonneur neuronal adaptatif avec perte consciente de l'étalonnage dépasse l'agrandissement uniforme pour le tracé de chemin. **Renvoi** : P10 (`etude-rendu.md`), pas P3.

## 6. Ce que les parties 1 à 3 doivent changer

| Où | Changement |
|----|------------|
| Partie 2, §4.3, étage 2 (« caractéristiques récurrentes ») | **retirer** les caractéristiques récurrentes tant que le conseil n'a pas lu US 12,211,183 et US 11,367,165 (§3 ci-dessus). Remplacer par : noyau elliptique de 3 sorties, entrée en luminance et distance de chrominance. J'ai ajouté un renvoi sur place |
| Partie 3, R1 | ajouter T1 (noyau elliptique) et T5 (garantie de l'enveloppe convexe) |
| Partie 3, R2 et `06-a-ne-pas-faire.md` T-NON-5 | ajouter les règles 1 à 4 du §3 ci-dessus |
| Partie 3, R3 et R4 | ajouter les quatre tests d'enregistrement de §2.3 comme tests obligatoires du contrat |
| Partie 3, R7 | ajouter l'extrapolation sans réseau (T6) comme candidate du banc B10 |
| Partie 1, §3.4 | ajouter le brevet de Sony US 12,749,147 B2 ; lien possible avec la demande US 2026/0320740 A1, à vérifier (§3 ci-dessus) |
| Partie 3, §12 | « DLSS 5 », « PSSR 2 » et plusieurs licences ne sont plus « non vérifiés » (§2.1, §2.4, §2.7) |
| `00-sommaire.md` des techniques (T-RND-42, T-RND-45) | T-RND-42 : préciser « réseau qui prédit un noyau elliptique » ; T-RND-45 : le web a seulement une extension expérimentale de matrices (§2.8) |

## 7. Bancs ajoutés (à ajouter à la section 10, partie 3)

| Banc | Mesure | Compare |
|------|--------|---------|
| **B13 mémoire cachée** | qualité (FLIP, ColorVideoVDP), stabilité et mémoire du réseau avec et sans caractéristiques récurrentes | décide la règle 1 du §3 ; avec avis du conseil |
| **B14 enregistrement** | les quatre erreurs de §2.3, avec un « oracle » sans modèle ; coût d'un historique figé | valide le contrat de mouvement et T-RND-50 |
| **B15 enveloppe convexe** | propriété automatique : sortie dans l'enveloppe des échantillons d'entrée ; nombre de violations sur nos scènes | valide T5 pour chaque jeu de poids |
| **B16 extrapolation sans réseau** | ms, latence, artefacts de désocclusion, personnages animés | MetalFX interpolation ; étend B10 |
| **B17 mémoire d'historique** | octets réels de l'historique et des masques à 1080p, 1440p, 4K | T2 (33 à 42 Mo à 4K en calcul) |
| **B18 métriques de fin d'image** | accord des métriques en espace perceptuel avec un avis humain sur 20 scènes | B6, B8, B9 |

## 8. Ce qui n'est pas vérifié (mise à jour)

Ajouts au §12 de la partie 3 ; ce qui n'y est pas repris reste vrai.

- **Brevets** : seules les revendications 1 (et les numéros des indépendantes de US 12,211,183) sont lues. Statut, entretien, antériorités, familles hors des États-Unis : **non vérifiés**. US 12,731,224 B1 (NVIDIA, « Neural networks to adjust brightness of pixels ») : page illisible, **non lu**. Ma recherche sur les brevets d'AMD (FSR 4) n'a rien rendu d'exploitable ; celle sur Qualcomm (réseau d'ICCV 2023) n'a rien montré de précis : **non vérifié**.
- **PSSR 2** : notes de l'orateur lues ; les images des diapositives ne le sont pas. Aucun coût en ms.
- **DLSS 5** : chiffres de coût et de paramètres venus de NVIDIA par un site tiers ; mesures de communauté non lues.
- **MetalFX redessiné** : coût, entrées et mémoire inconnus ; non mesurable sur M2 Max (accélérateurs neuronaux absents, inférence).
- **Tenseurs de Metal 4 sur M2 Max** : vitesse et prise en charge **non vérifiées**.
- **FSR 4 fuité** : licence réelle et valeur juridique non vérifiées.
- **Notes de version d'UE 5.8 (2026-06-17)** : non lues. Un article de presse cite MegaLights en production, Lumen Lite et un UE 6 en accès anticipé fin 2027 [S68] ; **aucune** nouveauté d'agrandissement trouvée : **non vérifié**.
- **Coûts en ms** : aucun coût de nos réseaux, de KPN sur Apple Silicon, ni de MetalFX sur machine nommée.
- **Données d'entraînement** : licence du jeu QRISP non lue (non utilisé : nos scènes, T-RND-46).
- **Entre le 18 novembre et le 18 décembre** : les moteurs de recherche ont renvoyé peu de pages utiles sur la profondeur de champ, le flou de mouvement, le bloom, l'exposition, le bruit de lissage récents ; ces sujets restent sur les sources de la partie 2.

## 9. Questions pour le mainteneur (nouvelles)

**Q8 — Faut-il écrire d'abord un réseau sans mémoire cachée ?** (§3, règle 1)
A (recommandé) : oui. L'historique est la couleur seule ; on mesure la perte (B13) ; le conseil relit US 12,211,183 avant tout autre choix. B : écrire aussi la variante à caractéristiques récurrentes, éteinte, en attente de l'avis du conseil.

**Q9 — Le moteur accepte-t-il un module « rendu neuronal génératif » (type DLSS 5) ?**
A (recommandé) : non dans P3 ; notre agrandisseur reste reconstructif (preuve par B15) ; un adaptateur éteint est possible plus tard. B : adaptateur dès P3, éteint par défaut.

**Q10 — Faut-il banc-tester une extrapolation d'images sans réseau (type Amulet) ?**
A (recommandé) : oui, au banc B16 seulement, après lecture du brevet de Sony par le conseil. B : attendre le design de la génération d'images.

**Q11 — Que fait-on du code fuité de FSR 4 ?**
A (recommandé) : interdiction écrite de le lire et de le reprendre ; le conseil tranche sa licence. B : l'ignorer sans règle écrite.

**Q12 — Faut-il un Mac à puce M5 Pro ou M5 Max pour mesurer le chemin matriciel d'Apple ?**
A (recommandé) : oui, un appareil de prêt seulement pour B2 et B3 ; la machine de mesure reste le M2 Max. B : concevoir sans mesurer ce chemin (« conçu sans être mesuré », DEC-148).

## 10. Sources (suite : S48 à S69)

- **S48** Craig, « Upgrading PSSR on PlayStation 5 Pro », SIGGRAPH 2026, Advances in Real-Time Rendering (PDF avec notes de l'orateur, mis à jour le 2026-08-13). https://advances.realtimerendering.com/s2026/content/siggraph2026_advances_dcraig_v1_0_publish.pdf (programme : https://advances.realtimerendering.com/s2026/index.html)
- **S49** NVIDIA, « DLSS 5 Available Now: 3D-Guided Neural Rendering », 2026-09-01. https://www.nvidia.com/en-us/geforce/news/dlss-5-3d-guided-neural-rendering/
- **S50** NeoTeo, « NVIDIA says DLSS 5 model is 2× faster than its September version », 2026-10-14 (cite l'annonce NVIDIA du 2026-10-13). https://www.neoteo.com/en/nvidia-says-dlss-5-model-is-2-faster-than-its-september-version
- **S51** ITsvet, DLSS 5 au SIGGRAPH 2026, 2026-07-22 (seconde main). https://www.itsvet.com/vesti/nvidia_na_siggraph_u_2026_detaljno_predstavila_dlss_5_sa_tri_ai_modela
- **S52** Apple, WWDC 2026, session 359 « Build real-time neural rendering pipelines with Metal ». https://developer.apple.com/videos/play/wwdc2026/359/
- **S53** Arm, Neural Graphics SDK for Game Engines (MIT ; poids : Arm AI Model Community License) ; documentation NSS ; plugin pour l'app de référence. https://github.com/arm/neural-graphics-sdk-for-game-engines ; https://github.com/arm/neural-graphics-for-unreal
- **S54** Arm, Neural Graphics Model Gym (Apache-2.0, 0.4.0 du 2026-08-03). https://github.com/arm/neural-graphics-model-gym
- **S55** Yu et Zhao, « Frozen History: When Temporal Losses Stop Accumulation in Learned Real-Time Supersampling », arXiv 2610.15752, 2026-10-11 ; code MIT. https://arxiv.org/abs/2610.15752 ; https://github.com/CV-AC/Frozen_history
- **S56** Zhang et coll., « Causal Diffusion for Extreme Super-Resolution in Interactive Games » (CIDER), arXiv 2611.26963, 2026-11-20. https://arxiv.org/abs/2611.26963
- **S57** « Amulet: Frame Extrapolation Through Sparse Layered Scene Representation and Adaptive Shading », arXiv 2608.10423, 2026-08-11 (RTX 5090, Ryzen 7 9700X, Falcor). https://arxiv.org/abs/2608.10423
- **S58** « Real-Time Neural Hair G-Buffer Anti-Aliasing », arXiv 2605.17557, 2026-05-17 (v3 du 2026-08-31). https://arxiv.org/abs/2605.17557
- **S59** « Precomputed Lens Transport Maps », arXiv 2605.04017, 2026-05-05. https://arxiv.org/abs/2605.04017
- **S60** « Forget Superresolution, Sample Adaptively (when Path Tracing) », SIGGRAPH 2026, arXiv 2602.08642. https://doi.org/10.1145/3811377
- **S61** « Adapting Quality Metrics to Tone Mapping », SIGGRAPH 2026. https://doi.org/10.1145/3799902.3811107
- **S62** Google Patents, revendications lues le 2026-12-18 : https://patents.google.com/patent/US12211183B2/en ; US11367165B2 ; US12711576B2 ; US12749148B2 ; US12400293B2 ; US12450698B2 ; US12749147B2 ; US12664608B2 (même adresse, numéro changé).
- **S63** AMD, « What's new in the AMD FSR SDK 2.4.0 », 2026-10-28. https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/tag/v2.4.0
- **S64** HostZealot, « AMD leaked the source code for FSR 4 » (seconde main, date non lue). https://www.hostzealot.com/blog/news/amd-leaked-the-source-code-for-fsr-4-the-consequences-are-already-irreversible
- **S65** API de GitHub, champ « licence » et fichiers, lus le 2026-12-18 : NVIDIA-RTX/NRD (LICENSE.txt), KhronosGroup/ToneMapping, h3r2tic/tony-mc-mapface, sobotka/AgX, ampas/aces-core, AcademySoftwareFoundation/OpenColorIO-Config-ACES, NVlabs/flip, gfxdisp/ColorVideoVDP, GPUOpen-LibrariesAndSDKs/FidelityFX-SDK, intel/xess, NVIDIA-RTX/Streamline.
- **S66** wgpu, CHANGELOG (versions 30.0.0 du 2026-07-01 et 31.0.0 du 2026-12-04) ; Slang, versions 2026.24 et 2026.24.1. https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md ; https://github.com/shader-slang/slang/releases
- **S67** Dawn, « Subgroup Matrix » (extension expérimentale). https://dawn.googlesource.com/dawn/+/refs/heads/main/docs/dawn/features/subgroup_matrix.md ; https://github.com/gpuweb/gpuweb/issues/4195
- **S68** VGTimes, « Epic Games Drops Unreal Engine 5.8 », 2026-06-17 (presse). https://vgtimes.com/tech-and-hardware/158464-epic-games-drops-unreal-engine-58-the-final-major-update-before-ue6.html
- **S69** Arm, ML Emulation Layer for Vulkan, version 0.12.0 du 2026-12-18. https://github.com/arm/ai-ml-emulation-layer-for-vulkan
