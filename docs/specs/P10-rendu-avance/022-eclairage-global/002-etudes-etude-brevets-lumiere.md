# Étude — brevets et lumière : ReSTIR et les techniques voisines

Date de l'étude : 2026-11-18. Rédigée par l'agent de recherche (DEC-140).

> **Avertissement.** Cette étude résume des textes publics (pages de Google Patents, pages
> des auteurs, licences sur GitHub). **Elle n'est pas un avis juridique.** L'auteur n'est pas
> juriste. Lire la première revendication d'un brevet ne dit pas si un logiciel y tombe : cela
> demande de lire toutes les revendications, l'historique du dossier et la loi de chaque pays.
> **Pour un jeu vendu, la décision demande l'avis d'un conseil en propriété industrielle.**
> Les états (« actif », « en attente »…) viennent de Google Patents, qui précise lui-même que
> c'est une supposition et non une conclusion juridique. Les dates d'expiration sont celles que
> Google calcule ; elles ne tiennent pas compte des taxes de maintien.

Marques : **source** = lu sur la page citée ; **inférence** = mon raisonnement ; **non
vérifié** = vu dans un résumé, un titre, ou pas lu.

## 1. La question

Le mainteneur a dit, sur ReSTIR GI : « il suffit de lire le brevet s'il existe, sinon trouver
une solution qui fait mieux » (demande du 2026-11-18). L'étude de rendu
(`docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md`, section 2.1.9 et question 1 des questions ouvertes) laissait
ReSTIR hors des chantiers tant que la question des brevets n'était pas lue.

L'étude répond à quatre points : quels brevets existent ; ce que disent leurs revendications
principales ; ce qui est publié sans brevet trouvé et sous quelle licence ; et, pour chaque
technique dont le cœur est pris, par quoi la remplacer.

**Réponse courte.** Le brevet existe, et il y en a plusieurs : au moins quatorze brevets ou
demandes américains autour du rééchantillonnage par réservoirs, tous au nom de NVIDIA, plus
deux d'AMD. Plusieurs sont accordés, avec une expiration estimée entre 2040 et 2043 (**source**,
Google Patents). Les lire ne suffit donc pas à écrire ReSTIR GI : l'un d'eux (US 12,423,906) a
une revendication 1 très large. **Écrire ReSTIR tel quel est à éviter** tant qu'un conseil n'a
pas lu ; la voie « faire mieux sans y tomber » existe et elle est déjà celle du plan (caches
de lumière en espace monde, arbre de lumières).

## 2. Comment j'ai cherché, et ses limites

- Recherche sur le sujet technique seul (rééchantillonnage par réservoirs, réutilisation
  spatio-temporelle, cache de radiance, sondes). Aucune requête ne contenait le nom du
  mainteneur ni du projet.
- Sources : Google Patents (pages de brevets et sa recherche), la liste de brevets de Chris
  Wyman (cwyman.org), les dépôts GitHub de NVIDIA, AMD et des auteurs, le forum NVIDIA.
- **Limites.** (1) Google Patents m'a bloqué après une douzaine de pages : les brevets du
  cache neuronal (NRC) et des sondes (DDGI) n'ont pas été lus en détail. (2) Espacenet et
  l'USPTO n'ont pas pu être interrogés directement (pages à script, blocage). (3) Une demande
  de brevet reste secrète jusqu'à 18 mois après son dépôt : il peut exister des demandes
  récentes invisibles (**inférence**, règle générale ; **non vérifié** pour ces dépôts). (4) Je
  n'ai lu que la revendication 1 de chaque brevet, pas les autres. (5) Je n'ai pas vérifié les
  taxes de maintien ni les recours éventuels.

## 3. Les brevets trouvés

Tous au nom de NVIDIA sauf mention. « Prio. » = date de priorité (le premier dépôt). Les
revendications sont rendues en mots simples ; les citations sont courtes.

### 3.1 Famille « réservoirs », lumière directe et rééchantillonnage de lumières

| Brevet | Prio. | Dépôt | État (Google, 2026-11-18) | Expiration estimée | Pays vus |
|--------|-------|-------|---------------------------|--------------------|----------|
| **US 11,315,310 B2** | 2020-03-12 | 2021-01-19 | accordé 2022-04-26, actif | 2041-01-19 | US, DE (DE102021104310A1), CN (CN113393564B, accordé 2024-01-09) |
| US 2022/0198746 A1 (même famille) | 2020-03-12 | 2022-03-11 | **abandonné** | — | US |
| US 2025/0182387 A1 (même famille) | 2020-03-12 | 2025-01-31 | **en attente** | — | US |
| **US 11,663,773 B2** | 2020-08-21 | 2021-02-24 | accordé 2023-05-30, actif | 2041-02-24 | US, DE (DE102021120599A1), CN (CN114078079B) |
| US 12,361,633 B2 (suite) | 2020-08-21 | 2023-05-03 | accordé 2025-07-15, actif | 2041-02-24 | US |
| US 2025/0259377 A1 (suite) | 2020-08-21 | 2025-05-01 | en attente | — | US |
| **US 12,299,801 B2** | 2020-08-21 | 2020-09-24 | accordé 2025-05-13, actif | 2040-09-24 | US, EP (demande 21769853.9), JP (JP7722924B2), CN (CN114402365B), PCT |
| US 2025/0278884 A1 (suite) | 2020-08-21 | 2025-05-08 | en attente | — | US |
| **US 11,948,246 B2** | 2021-04-05 | 2022-03-24 | accordé 2024-04-02, actif | 2042-03-24 | US, DE (DE102022107673A1), CN (CN115205093B) |
| US 12,646,247 B2 (suite) | 2021-04-05 | 2024-03-28 | accordé 2026-06-02, actif | 2042-05-15 (ajusté) | US |
| **US 12,361,635 B1** | 2022-07-22 | 2023-02-03 | accordé 2025-07-15, actif | 2043-11-01 (ajusté) | US, DE (DE102023119191A1) |
| US 11,922,556 B2 | 2021-04-12 | 2021-04-12 | accordé 2024-03-05, actif | 2041-04-12 | US, CN, JP, DE ; le dépôt PCT (WO2022221100A1) est « cessé » |
| US 12,437,371 B2 | 2021-10-29 | 2022-10-27 | accordé 2025-10-07, actif | 2043-07-21 (ajusté) | US, DE, PCT ; suite US 2026/0162231 A1 en attente |

Tout ce tableau : **source** (pages Google Patents de chaque numéro ; liste de brevets de Chris
Wyman, cwyman.org/paperList.html, qui confirme les sept brevets de Wyman sur le sujet).

Ce que disent les revendications 1 (**source** : texte des revendications, Google Patents) :

- **US 11,315,310 (le premier brevet « ReSTIR », étendu à la lumière indirecte).** Une seule
  phrase : « implementing reservoir importance resampling to compute global illumination on
  visible surfaces in a scene, utilizing a world-space data structure ». En mots simples :
  tirer avec la méthode des réservoirs un point de lumière indirecte, en s'appuyant sur une
  structure rangée dans l'espace du monde (sondes, grille, cache). Les revendications 5 et 9
  nomment la structure RTXGI de NVIDIA, la 7 un volume d'irradiance filtré. Les autres
  versions de la même famille sont plus étroites ou abandonnées : la demande abandonnée disait
  de choisir un point parmi les lumières et les surfaces selon leur apport ; la demande en
  attente (2025) dit de tirer en une seule étape un point sur les lumières et les surfaces,
  proportionnellement à sa lumière, puis de lancer un rayon d'ombre.
- **US 11,663,773 et ses suites.** Choisir un petit sous-ensemble de lumières, tel que ses
  données tiennent dans la mémoire cache prévue du processeur, puis dessiner les pixels avec ce
  sous-ensemble ; des tuiles voisines peuvent utiliser des sous-ensembles différents.
  L'idée est une idée de vitesse (cohérence mémoire), pas de qualité.
- **US 12,299,801.** Découper la scène en cellules ; dans chaque cellule, tirer un premier lot
  de lumières selon leur apport à la cellule ; ranger ce lot dans la cellule ; au moment de
  dessiner un pixel, tirer un second lot dans ce premier lot.
- **US 11,948,246 et sa suite.** Choisir des lumières dans la scène, y ajouter des lumières
  associées à des pixels de l'image courante ou de l'image précédente, en retenir une pour
  l'image suivante, et dessiner avec elles. Les revendications dépendantes ajoutent la
  réutilisation d'un test de visibilité d'un voisin. C'est le **cœur de ReSTIR DI** (réutiliser
  les bons choix d'un pixel voisin ou de la dernière image).
- **US 12,361,635.** Ajouter aux candidats de départ d'un pixel une lumière jugée importante à
  l'image précédente, en jetant ses anciens poids, puis rééchantillonner.
- **US 11,922,556.** Calculer l'éclairage d'une zone de l'image avec un paramètre de visibilité
  issu de rayons, puis le réutiliser pour une zone voisine dans l'espace ou le temps.
- **US 12,437,371.** Mesurer, d'une image à l'autre, la différence d'éclairage, en tirer un
  indice de confiance, et pondérer l'éclairage selon cet indice.

**Inférence.** Les sept brevets de Wyman couvrent, ensemble, presque tout ce qui rend ReSTIR DI
rapide : partager les choix de lumière entre pixels et entre images, ranger des échantillons
par cellule, réutiliser la visibilité. Aucun ne porte le titre « le rééchantillonnage par
réservoirs » seul : le texte de l'article de 2020 n'a pas de brevet de ce nom que j'aie trouvé.
Cela ne prouve pas qu'il n'y en ait pas (**non vérifié**).

### 3.2 Famille « chemins », ReSTIR GI et ReSTIR PT

| Brevet | Prio. | Dépôt | État | Expiration estimée | Pays vus |
|--------|-------|-------|------|--------------------|----------|
| **US 11,935,177 B2** | 2021-06-15 | 2021-06-15 | accordé 2024-03-19, actif | 2042-01-26 (ajusté) | US |
| **US 12,423,906 B2** (suite) | 2021-06-15 | 2024-03-18 | accordé 2025-09-23, actif | 2041-06-24 (ajusté) | US |
| US 2026/0017873 A1 (suite) | 2021-06-15 | 2025-09-22 | **en attente**, publié 2026-01-15 | — | US |

**Source** (Google Patents). Inventeurs : Ouyang, Lin, Pantaleoni, Kettunen, Liu. Titre : « Ray
tracing using reservoir resampling with spatial shift-mapping » (le « shift-mapping » est la
brique de ReSTIR PT ; **inférence** à partir du titre et de l'article « GRIS », 2022).

- **US 11,935,177, revendication 1.** Garder une mémoire par pixel de l'image (« temporal
  reservoir buffer ») ; pour un pixel, repérer un point de la scène comme source de lumière ;
  mettre à jour la case du pixel au hasard, selon le poids du nouveau point et le poids déjà
  stocké ; dessiner avec les cases mises à jour. C'est la mécanique de ReSTIR GI, dans sa forme
  la plus simple.
- **US 12,423,906, revendication 1 (la plus large à retenir).** Repérer un point de la scène
  qui éclaire un pixel de l'image courante ; mettre à jour une mémoire d'information de
  lumière du pixel, qui dépend de points repérés auparavant pour ce pixel ou pour d'autres
  pixels qui montrent le **même objet** dans une image précédente ; dessiner avec cette
  mémoire. **Inférence** : lue de façon large, cette phrase décrit toute réutilisation dans le
  temps d'échantillons de lumière indirecte par pixel, avec ou sans réservoir ; une étude
  d'antériorité ou un avis est nécessaire pour savoir si cette largeur tient. Je ne peux pas
  le dire.
- **US 2026/0017873 (en attente).** Même idée, un peu étendue : le voisinage de pixels
  prédéfini peut servir. Le texte final n'est pas fixé tant qu'il est « en attente ».

Le brevet US 11,315,310 (3.1) et ceux-ci se recoupent : le premier vise « réservoirs + structure
en espace monde », les seconds « mémoire par pixel mise à jour dans le temps ». **Inférence.**

### 3.3 Brevets d'autres entreprises sur les mêmes idées

| Brevet | Titulaire | Prio. | État | Ce que dit la revendication 1 |
|--------|-----------|-------|------|-------------------------------|
| **US 11,816,781 B2** | AMD (inventeur : Boisse) | 2021-06-22 | accordé 2023-11-14, actif ; expiration 2041-06-22 | Placer les points d'échantillonnage d'une image, trouver les rayons du monde qui les touchent, **rééchantillonner** ces rayons ; la dépendante 2 dit : dans une case d'une table de hachage ; la 3, avec un réservoir par rayon |
| US 2024/0193847 A1 | AMD (Tokuyoshi) | 2022-12-07 | **abandonné** | Comparer les distributions de deux pixels (vMF) pour décider de réutiliser leurs échantillons |
| US 2023/0109412 A1 | Intel | 2021-09-07 | demande, état non lu | « éclairage par tuiles stochastique avec échantillonnage préférentiel » : titre seul, **non vérifié** |
| US 2025/0209726 A1, US 2026/0212593 A1 | Disney | 2023-12-21 ; 2025-01-23 | demandes, non lues | « guidage de chemin avec cache de radiance neuronal et rééchantillonnage » : titres seuls, **non vérifié** |

**Source** (pages Google Patents ; fiches récupérées par la recherche de Google pour les
lignes dont les revendications sont dites « non lues »).

AMD dépose donc aussi sur le rééchantillonnage en espace monde dans une table de hachage. Cela
compte : le plan envisageait un cache par hachage (3.4), et poser des **réservoirs** dans les
cases d'un hachage tombe près de la revendication d'AMD (**inférence**).

### 3.4 Techniques voisines retenues par l'étude de rendu

| Technique | Brevet trouvé | Détail |
|-----------|---------------|--------|
| Cache de radiance **neuronal (NRC)** | **US 11,610,360 B2**, NVIDIA (Müller, Rousselle, Novák, Keller) ; demande US 2022/0284657 | Déposé 2021-06-07, accordé 2023-03-21 ; provisoire de 2021-03-03 ; résumé : un réseau de neurones garde en cache la lumière diffusée, les chemins courts s'arrêtent dans ce cache. **Source** (fiche de la recherche), revendications, état et expiration **non lus** |
| Réseau « tout fusionné » | US 11,631,210 B2 | Titre : « Fully-fused neural network execution » ; actif d'après Google (**source**, fiche de la recherche) ; lien avec le cache neuronal, non lu |
| **Sondes DDGI** | **US 2021/0012562 A1**, NVIDIA (Luebke, Majercik, McGuire) | « Probe-based dynamic global illumination » ; déposé 2021-01-14 ; provisoire de mars 2020 (62/986,337) ; une revendication porte sur un codage d'irradiance « exponentiel perceptuel ». **Accord non trouvé**, état **non vérifié** |
| Cache de radiance par **hachage (SHaRC)** | aucun trouvé | La liste de Wyman contient « Projective hash maps » (US 11,925,860) ; son lien avec SHaRC n'est **pas vérifié** |
| **Surfels** (EA SEED) | aucun trouvé | Recherche sans résultat ; le travail est publié en présentation (SIGGRAPH 2021) |
| **Cascades de radiance** | aucun trouvé | Recherche sans résultat ; publication en arXiv (2505.02041) |

**Source** pour « aucun trouvé » : mes recherches du 2026-11-18. Ce n'est **pas** une preuve
d'absence (**non vérifié**).

## 4. Publié sans brevet trouvé, et les licences du code

### 4.1 Ce qui est publié

- **ReSTIR DI** (Bitterli, Wyman, Pharr, Shirley, Lefohn, Jarosz ; ACM TOG 39(4), juillet
  2020) : article publié, pas de brevet de ce titre trouvé ; les brevets de 3.1 en couvrent
  des morceaux. **Source** pour l'article ; **inférence** pour le reste.
- **ReSTIR GI** (Ouyang, Liu, Kettunen, Pharr, Pantaleoni ; HPG 2021) : l'article est publié ;
  le brevet 3.2 couvre sa mécanique.
- **ReSTIR PT / GRIS** (SIGGRAPH 2022) : le brevet 3.2 porte sur le « shift-mapping ».
- Reste libre de brevet connu : l'**échantillonnage par importance rééchantillonné** (Talbot,
  Cline, Egbert, EGSR 2005). **Source** : Eurographics Digital Library. Cet article ancien est
  une antériorité (il précède de quinze ans les dépôts ci-dessus) ; je n'ai pas vérifié si les
  revendications l'évitent.
- Les arbres de lumières : « Stochastic Lightcuts » (Yuksel, HPG 2019 ; version TVCG 2020) et
  l'échantillonnage de nombreuses lumières par arbre (Conty Estevez et Kulla, 2018). **Source**
  (Eurographics, page de Yuksel). Brevets éventuels : **non vérifié**.
- **Surfels** de l'EA SEED (SIGGRAPH 2021, repris en 2024 pour un jeu sorti) : présentation
  publique, pas de brevet trouvé. **Source** (présentations « Surfel GI » et « Shipping Dynamic
  GI »).
- **Cascades de radiance** (Sannikov ; arXiv 2505.02041) : article, pas de brevet trouvé.

### 4.2 Les licences du code de référence

| Code | Licence | Ce que ça change pour nous |
|------|---------|----------------------------|
| **RTXDI** (NVIDIA-RTX/RTXDI, v3.2.0 publiée 2026-11-10 ; ReSTIR DI, GI depuis la 2.0, PT depuis la 3.0) | « NVIDIA RTX SDKs LICENSE » (fichier LICENSE.txt) | **Pas** dans la liste blanche. Droits non exclusifs, sans droit de sous-licence ; l'application doit avoir « du matériel additionnel » (art. 2a) ; interdiction de s'en servir de façon qu'il devienne soumis à une licence ouverte (art. 4e) ; la licence prend fin si l'on engage une procédure contre NVIDIA à propos du kit (art. 12). Le mot « brevet » n'apparaît pas dans le texte que j'ai lu : le texte ne donne **pas** de licence de brevet explicite (**inférence** : l'absence de mot ne prouve rien juridiquement) |
| **RTXGI** (v2.9.0, 2026-11-12 ; SHaRC, NRC, DDGI) et dépôt **SHARC** (v1.6.5.0, 2026-02-28) | la même licence (fichier License.md) | Mêmes conséquences : SHaRC est du code visible mais propriétaire. Le NRC exige en plus le matériel NVIDIA (étude de rendu) |
| **ReSTIR PT** de l'équipe de l'auteur (DQLin/ReSTIR_PT) | BSD-3-Clause d'après GitHub ; fondé sur Falcor | Licence admise en principe par `deny.toml` (DEC-061, **à confirmer** : la liste blanche exacte n'a pas été relue ici). La BSD ne contient pas de clause de brevet (**inférence** ; texte non lu en entier) : **elle ne protège pas** d'un brevet de NVIDIA |
| **Capsaicin** d'AMD (GI-1.0, GI-1.2) | MIT d'après GitHub ; le fichier LICENSE.txt ne contient pas le mot « patent » | Même remarque : une licence MIT ne dit rien des brevets, et AMD a un brevet 3.3 (**inférence**). Brixelizer GI : MIT d'après la recherche (**non vérifié**) |

**Source** : fichiers de licence et API GitHub, 2026-11-18.

**Le forum NVIDIA.** Une question « Les méthodes ReSTIR et ReSTIR GI sont-elles brevetées ? »
(2024-11-12) a reçu une seule réponse d'un utilisateur, le 2026-01-18, qui dit « pas à sa
connaissance » et de lire les licences. **Aucune réponse officielle.** **Source**
(forums.developer.nvidia.com, sujet 313089). Cette réponse est **fausse en pratique** au vu de
la section 3 : des brevets existent.

## 5. Voie de contournement, technique par technique

Principe : un brevet couvre des **revendications**, pas une idée générale. On évite les
éléments que la revendication 1 exige. Tout ce qui suit est une **inférence** sous réserve d'un
conseil ; elle ne dit pas qu'on est hors des brevets, elle dit où l'on s'en éloigne.

### 5.1 Lumière directe avec très nombreuses lumières (cœur de ReSTIR DI)

- **Ce qui est pris.** Garder le choix d'une lumière d'un pixel ou d'une image à l'autre
  (US 11,948,246, US 12,361,635) ; ranger des lumières par cellule de la scène (US 12,299,801) ;
  choisir un sous-ensemble tenant dans le cache (US 11,663,773).
- **Ce qu'on met à la place.**
  1. Un **arbre de lumières** par scène (choix de lumière selon l'apport estimé, par
     arbre) : Conty Estevez et Kulla 2018 ; Yuksel 2019. Aucune réutilisation de choix entre
     pixels : chaque pixel tire seul, le bruit se règle ensuite par un filtre.
  2. Le **filtre dans le temps** accumule la **couleur** reçue, pas le **choix** : un
     accumulateur de couleur (comme tout anti-crénelage temporel) est antérieur à ces brevets
     (**inférence**) et ne « sélectionne » pas une lumière pour l'image suivante, ce que
     demande la revendication 1 de US 11,948,246.
  3. Des listes de lumières par tuile ou par grappe, classiques, pour les cas à peu de
     lumières.
- **Pourquoi ça peut faire mieux.** Sans réutilisation des choix, il n'y a pas de « fantômes de
  lumière » ni de corrélation entre pixels voisins (un défaut connu des méthodes à réutilisation,
  **non vérifié** pour nos scènes). Le coût par pixel est borné par la profondeur de l'arbre.
- **À mesurer pour le prouver (sur la machine de référence, plus tard).** Banc « beaucoup de
  lumières » : 100, 1 000, 10 000, 100 000 lumières ; temps en ms à 1440p ; erreur contre un
  chemin tracé de référence hors temps réel ; stabilité entre deux images en mouvement ; mémoire.
  Gagnant au sens de DEC-130 : le plus rapide au-delà du bruit à qualité égale.

### 5.2 Lumière indirecte (ReSTIR GI, ReSTIR PT, et la partie « structure en espace monde » de US 11,315,310)

- **Ce qui est pris.** Une mémoire **par pixel** mise à jour par choix probabiliste entre un
  point ancien et un point nouveau (US 11,935,177) ; sa version large, la mise à jour d'une
  mémoire de lumière par pixel à partir de points d'images précédentes (US 12,423,906) ; le
  rééchantillonnage par réservoirs avec une structure en espace monde (US 11,315,310) ; des
  réservoirs dans des cases de hachage (AMD US 11,816,781).
- **Ce qu'on met à la place.** Ce que le plan retient déjà, sans réservoirs :
  - **Cache de lumière en espace monde** (hachage, surfels, sondes, cascades de radiance).
    La lumière est rangée dans le monde, mise à jour par des rayons de tout l'écran, et lue
    sans « choix » probabiliste entre candidats. Un pixel lit le cache : il ne garde aucune
    mémoire de ses propres points de lumière d'une image à l'autre.
  - **Accumulation dans le temps de la valeur de lumière par cellule du cache** (moyenne
    glissante), sans réservoir.
  - **Passes à l'écran** (occlusion, contacts) comme complément.
  - Un **filtre** à la fin (le nôtre, ou MetalFX).
- **Pourquoi ça peut faire mieux.** Pas de coût mémoire par pixel (le coût grandit avec les
  cellules vues, pas avec la résolution) ; des chemins qui s'arrêtent tôt dans le cache ;
  pas de dépendance au matériel de rayons (étude de rendu, 2.1). **Source** pour ces
  propriétés des caches en général (étude de rendu) ; **inférence** pour notre moteur.
- **Point de vigilance.** US 12,423,906, lue large, parle de mémoire « pour le pixel »
  alimentée par des points repérés « pour ce pixel ou d'autres pixels » : on peut craindre
  qu'un cache lu par pixel et alimenté par l'image précédente s'en approche. **Je ne peux pas
  trancher** : question au conseil (section 7).
- **À mesurer.** Le banc B11 (sondes, cascades 3D, surfels, hachage : erreur contre la
  référence, ms à 1440p, trois scènes) fait déjà le travail ; ajouter une mesure de **fantôme
  dans le temps** (une lumière qui bouge) et de **mémoire** à 1440p et 4K, pour dire par quoi
  on fait mieux.

### 5.3 Cache de radiance par hachage (SHaRC)

- Aucun brevet trouvé ; la licence du code est fermée (4.2). **On l'écrit nous-mêmes** à
  partir de la description publique (guide d'intégration de SHaRC, rapport d'AMD sur GI-1.0,
  arXiv 2310.19855), sans lire ni copier le code NVIDIA.
- **Éviter** de mettre un réservoir par case (AMD US 11,816,781). Mettre de la **radiance** dans
  la case, pas des candidats à rééchantillonner.
- **À mesurer.** Collisions de hachage, bruit structuré (défaut noté en **non vérifié**
  dans l'étude de rendu), ms, mémoire.

### 5.4 Cache neuronal (NRC)

- Brevet accordé (US 11,610,360), licence fermée, matériel NVIDIA : **à éviter**. Le remplacer
  par le cache à hachage ou par les sondes (5.3, 5.5). Le réseau est de toute façon peu utile sur
  M2 Max (étude de rendu).

### 5.5 Sondes en grille (DDGI)

- La méthode DDGI date de 2019 (article JCGT ; **source** : NVIDIA Research). Une demande de
  brevet existe (3.4) ; son accord n'est pas trouvé.
- **Éviter** de reprendre son codage exact : cartes octaédriques d'irradiance **et** de
  statistiques de distance (le test de visibilité de Tchebychev), et le « codage exponentiel
  perceptuel » nommé dans une revendication. **Inférence** : un codage nôtre (par exemple
  harmoniques sphériques, ou visibilité par champ de distance) s'en éloigne. Si un brevet est
  accordé, ses revendications précises sont à lire (**non vérifié**).
- **À mesurer.** Fuites de lumière contre le DDGI publié (les fuites sont le défaut noté dans
  l'étude de rendu), ms, mémoire.

### 5.6 Surfels et cascades de radiance

- Aucun brevet trouvé (3.4). Les deux restent des candidats de B11. Pas de contournement à
  prévoir ; la vérification de la liberté d'exploitation reste au conseil.

## 6. Recommandation pour le moteur

### Ce qu'on peut écrire

(**inférence** à confirmer, sauf mention)

1. Un **arbre de lumières** et des listes de lumières par tuile ou grappe, avec **tirage au
   sort d'une lumière par pixel sans réutilisation** entre pixels ni entre images.
2. Un **accumulateur de couleur** dans le temps, et un filtre (nôtre ou MetalFX).
3. Des **caches de lumière en espace monde sans réservoir** : sondes avec un codage à nous,
   cache par hachage de radiance écrit de zéro, surfels, cascades de radiance.
4. Des **passes à l'écran** (occlusion, contacts).
5. Le **rééchantillonnage par importance** (Talbot 2005) **à l'intérieur d'un pixel et d'une
   image**, pour choisir une lumière parmi des candidats, sans conservation entre pixels ni
   entre images : j'ai lu qu'aucune revendication 1 ci-dessus ne le vise seul, **mais** le sujet
   est proche de US 11,663,773 et de US 2025/0182387 (en attente) ; à faire lire avant de
   l'inscrire dans un design.

### Ce qu'on évite

1. **ReSTIR DI, GI et PT tels que publiés** : réservoirs gardés entre pixels et entre images.
2. Des **réservoirs rangés dans des cases de hachage** ou dans une structure en espace monde.
3. **Garder le choix de lumière** d'un pixel pour l'image suivante (US 11,948,246).
4. **Ranger des échantillons de lumière par cellule** de la scène (US 12,299,801).
5. Le **cache neuronal** (brevet US 11,610,360, licence fermée).
6. **Télécharger ou lire les kits NVIDIA (RTXDI, RTXGI, SHaRC)** : leur licence fixe des
   conditions pour qui les utilise ; travailler d'après les articles et la documentation
   publique suffit (**inférence**, à confirmer).

### Ce qui change dans le plan

- **P3c** (lumière indirecte) : rien ne bouge ; les quatre candidats de B11 n'utilisent pas de
  réservoir. À ajouter à B11 les trois mesures de 5.2.
- **P10** : la ligne « ReSTIR (après avis sur les brevets) » devient « arbre de lumières et
  filtre nôtre ; ReSTIR seulement si un conseil le permet ». **Inférence.**
- **Question 1 de l'étude de rendu** : la réponse est donnée ici ; il reste la lecture par un
  conseil.

### Ce qui reste à faire confirmer par un conseil en propriété industrielle

1. Lecture de **toutes** les revendications de US 11,315,310, 11,935,177, 12,423,906,
   11,948,246 et de leurs suites en attente, contre **notre design de cache** (5.2).
2. Les **pays** où le jeu sera vendu : un brevet est territorial. Pour la plupart de ces
   familles, je n'ai vu que des États-Unis, une demande allemande (DE…A1, accord non lu), et
   des demandes chinoises ; pour US 12,299,801, un dépôt européen et japonais. **Non vérifié.**
3. L'**état réel** (taxes de maintien, recours, brevets de suite) et les **dates d'expiration**.
4. Les demandes **non encore publiées** (secrètes 18 mois).
5. Le brevet du cache neuronal et les brevets sur les sondes (non lus).
6. Si l'**essai en banc** d'une technique brevetée (pour la comparer) est permis.

## 7. Bancs de préparation proposés

Aucun n'est écrit ; ils se lancent sur la machine de référence, plus tard, un seul à la fois.

| Banc | Mesure | Sert à |
|------|--------|--------|
| B-lum-1 « nombreuses lumières » | 100 à 100 000 lumières ; ms à 1440p ; erreur contre référence ; stabilité en mouvement ; mémoire | choisir arbre de lumières contre listes par tuile (5.1) |
| B11, extension | fantôme dans le temps, mémoire à 1440p et 4K | choisir le cache de P3c (5.2) |
| B-lum-2 « hachage » | collisions, bruit structuré, ms | régler le cache par hachage (5.3) |

**Ce qu'un banc ne prouvera pas.** Que notre solution fait « mieux » que ReSTIR : comparer demande
d'avoir ReSTIR en banc, donc de l'écrire, ce que l'on évite. On pourra seulement comparer à la
référence et aux courbes publiées, sur un autre matériel (**inférence**). Les chiffres de
l'article ReSTIR GI (erreur réduite de 9,3 à 166 fois, 1 échantillon par pixel, NVIDIA Research)
sont une mesure d'**eux**, pas de nous.

## 8. Ce qui n'est pas vérifié

- Les **revendications** autres que la 1 de chaque brevet ; la lecture « large » de US
  12,423,906 est une inférence.
- Les brevets **NRC (US 11,610,360)**, **fully-fused (US 11,631,210)** et **DDGI (US
  2021/0012562)** : état, revendications et expiration non lus ; Google Patents m'a bloqué.
- Le brevet **mère** de « Light-resampling with surface similarity test » (demandes US
  2024/0320878 A1 ; CN114387379A) : je n'ai pas lu son état.
- Les demandes d'**Intel** (US 2023/0109412) et de **Disney** (US 2025/0209726, US
  2026/0212593) : titres seuls.
- « **Projective hash maps** » (US 11,925,860) : lien avec SHaRC non vérifié.
- L'absence de brevet pour **SHaRC, surfels, cascades de radiance** : mes recherches ne
  l'établissent pas.
- Les familles **européennes et japonaises** : non lues, sauf US 12,299,801.
- Les **taxes de maintien**, les **recours**, les **licences croisées** : non vérifiés.
- L'**antériorité** : l'article ReSTIR DI (2020) et celui de Talbot (2005) peuvent affaiblir
  certaines revendications ; je n'ai pas analysé. **Ce n'est pas une voie recommandée** : elle
  demande un conseil, du temps et de l'argent.
- Le contenu exact de la **liste blanche** de `deny.toml` pour la BSD-3 de ReSTIR PT.
- Les **coûts en ms** des solutions de remplacement sur Apple Silicon : aucun chiffre mesuré.

## 9. Sources

Brevets (Google Patents, consultés le 2026-11-18) : US 11,315,310 B2 ; US 2022/0198746 A1 ; US
2025/0182387 A1 ; US 11,663,773 B2 ; US 12,361,633 B2 ; US 12,299,801 B2 ; US 11,948,246 B2 ; US
12,646,247 B2 ; US 12,361,635 B1 ; US 11,922,556 B2 ; US 12,437,371 B2 ; US 11,935,177 B2 ; US
12,423,906 B2 ; US 2026/0017873 A1 ; US 11,816,781 B2 ; US 2024/0193847 A1. Liste des brevets de
Chris Wyman : cwyman.org/paperList.html. Titres et résumés (non relus à la source) : US
11,610,360 B2 (recherche web), US 2021/0012562 A1, US 11,631,210 B2.

Licences et code : github.com/NVIDIA-RTX/RTXDI (LICENSE.txt, v3.2.0) ; github.com/NVIDIA-RTX/RTXGI
(License.md, v2.9.0) ; github.com/NVIDIA-RTX/SHARC (License.md, v1.6.5.0) ;
github.com/DQLin/ReSTIR_PT ; github.com/GPUOpen-LibrariesAndSDKs/Capsaicin.

Publications : Bitterli et al., ReSTIR, ACM TOG 39(4), 2020 ; Ouyang et al., ReSTIR GI, HPG 2021 ;
Lin et al., GRIS, SIGGRAPH 2022 ; Talbot, Cline, Egbert, EGSR 2005 ; Yuksel, Stochastic Lightcuts,
HPG 2019 ; Majercik et al., DDGI, JCGT 2019 ; Halén et al., Surfel GI, SIGGRAPH 2021 ; Sannikov,
arXiv 2505.02041 ; AMD GI-1.0, arXiv 2310.19855.

Forum NVIDIA : forums.developer.nvidia.com, sujet « Is the ReSTIR GI method patented? »
(313089).
