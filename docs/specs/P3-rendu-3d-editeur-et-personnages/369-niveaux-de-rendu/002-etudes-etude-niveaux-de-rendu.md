# Étude des niveaux de rendu : choix au démarrage, budgets mémoire, adaptation (état de l'art au 2026-12-18)

| | |
|---|---|
| **Sujet** | les cinq niveaux de rendu communs : choix du niveau de départ, budgets mémoire, adaptation en jeu, valeurs par sous-système |
| **Spec couverte** | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/001-etude-reference.md` (étude d'Unreal, sections 11 à 14) |
| **Crate** | `t3dd_render_levels` (vide, design à écrire) |
| **Écrite par** | agent de recherche (DEC-140, DEC-313, DEC-323) |
| **Date** | 2026-12-18 |
| **Statut** | brouillon pour l'architecte et le mainteneur ; ni design, ni spec, ni code |
| **Recherches web** | 25 sur environ 90 permises (DEC-164). Ce que le budget n'a pas couvert : section 8. |

## 1. Ce que le mainteneur a déjà décidé, et ce que cette étude tranche

| Décision | Effet sur l'étude |
|---|---|
| DEC-348 | cinq niveaux de rendu partout, plus le niveau sans plafond du film (DEC-146) |
| DEC-363 | le niveau sans plafond est le cinquième niveau ; défaut « moyen » sur machine inconnue ; départ par faits lus et table mesurée avant la livraison ; aucun banc chez le joueur ; la boucle de résolution reste à `032` |
| DEC-148, DEC-141 | aucune machine n'est une référence ; la machine de mesure est un plancher, jamais un plafond |
| DEC-332 | on n'emploie jamais une technique brevetée ; on s'en inspire par une autre voie |
| DEC-313, DEC-323 | état de l'art vérifié sur internet ; Unreal est le concurrent à battre, jamais un modèle |

**Renvois, pour ne rien dupliquer.**

| Sujet | Où il est déjà écrit |
|---|---|
| boucle de résolution dynamique, modèle de coût, hystérésis, panique | `032-image-temporelle-et-montee-en-resolution/012-resolution-dynamique.md` §3.37 à §3.42 |
| faits du GPU (`gpu.memory.budget_bytes`, `gpu.unified_memory`, `gpu.api`, `gpu.family`), événements de pression mémoire | `P2-…/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md`, partie « faits publiés » |
| faits du processeur, de la mémoire, de l'énergie (`power.low_power_mode`, `power.thermal_state`, `memory.pressure`, `device.class`) | `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.6 |
| empreinte de l'appareil | `P2-…/257…` à `258-carte-graphique-pont-metal-empreinte-de-l-appareil` |
| valeurs de chaque réglage par niveau | `015` (éclairage), `024` (ombres, ciel, image), `030` (terrain), `032`, spec de particules, spec audio |

**Ce que l'étude tranche.** Elle donne l'état de l'art, dit comment battre Unreal sur chaque point, puis recommande une réponse prouvée pour chaque question ouverte de `001` §14 que DEC-363 n'a pas tranchée : Q-3, Q-4, Q-6, Q-7, Q-8, Q-10, Q-11, Q-12, Q-13 (section 5).

**Ce que Trillion3D en tient.** Je n'ai pas relu Trillion3D pour cette étude. Le brief de P3 (`000-presentation-du-chantier/001-chantier-renderer.md`) dit que Trillion3D mesure vite le processeur et le GPU, et garde le résultat par appareil. DEC-363 écarte cette voie (aucun banc chez le joueur). Le même brief dit : « en cours de jeu, les niveaux ne changent pas ». Cette phrase décrit Trillion3D, pas une règle du moteur (voir section 6, point 1). Aucune recommandation ci-dessous ne reprend un nom, une valeur ou une structure de l'app de référence (DEC-071).

## 2. Comment lire cette étude

- « source » : un lien et une date, dans la section 9 (S1, S2, …). « inférence » : mon raisonnement pour notre moteur. « non vérifié » : je n'ai pas pu le prouver.
- Aucun chiffre n'est une mesure de notre moteur. Chaque chiffre cité a sa source et son matériel.
- Un chiffre d'un jeu vaut pour son jeu et sa machine. Il montre un ordre de grandeur, pas une valeur à copier.
- « Battre Unreal » : ce qu'Unreal fait aujourd'hui (documentation publique et `001`), puis ce que nous faisons mieux, puis la mesure qui le prouvera.

**Ce qu'Unreal fait vraiment, pour rester juste.**

| Fait | Source |
|---|---|
| un banc CPU/GPU existe ; le jeu l'appelle, puis applique et sauvegarde le résultat. Le moteur seul ne le lance pas | S72, S75 ; `001` §4.1, §4.2, CL-1 |
| le banc donne un indice par processeur et par GPU (100 = bon matériel moyen). Des seuils par groupe le traduisent en niveau | S72, S73 |
| un guide d'Intel relève : le premier passage du banc peut donner un score trop bas ; l'indice GPU est plus fiable que l'indice CPU ; les seuils livrés sont bas ; la compilation d'états de pipeline en fond fausse la mesure | S73 (2023) |
| sous Android, un greffon officiel lit la marge thermique et choisit un niveau parmi quatre, avec des seuils fixes (0,75 / 0,85 / 0,95), une lecture par seconde | S46 (2026-12-01) |
| Fortnite, jeu d'Epic, choisit un chemin de rendu (plein ou « Performance ») selon l'appareil | S16 (source secondaire : un blog qui cite l'aide d'Epic) |

## 3. L'état de l'art, point par point

### 3.1 Les préréglages automatiques des jeux récents

Ce que chaque jeu publie ou fait. Tout vient de sources publiques de la presse technique et des éditeurs.

| Jeu | Préréglages | Choix au premier lancement | Mémoire vidéo | Résolution dynamique | Source |
|---|---|---|---|---|---|
| Cyberpunk 2077 | Low, Medium, High, Ultra, plusieurs « Ray Tracing » ; un préréglage « Steam Deck » existe | le jeu suggère Ultra avec lancer de rayons et DLSS « Auto » à 1440p sur RTX 3090 (2020) ; mode de choix non documenté | exigences publiées par préréglage : 6 Go (bas, 1080p, 30 i/s), 8 Go (haut, 1080p, 60 i/s), 12 Go (ultra, 2160p, 60 i/s) | non lue | S1, S2 (2023-06-11), S4 |
| Call of Duty : Black Ops 6 | Minimum, Basic, Balanced, Ultra, Extreme ; « Minimum » met la résolution de rendu à 50 % | un préréglage « Recommended » est cité par un guide ; son mode de choix n'est pas documenté : non vérifié | « VRAM Scale Target » : une fraction de la mémoire de la carte que le jeu peut prendre ; un calculateur de mémoire dans le menu | cible réglable de 30 à 300 i/s | S5 (2024-10-30), S6 |
| Doom : The Dark Ages | six préréglages, de Low à Ultra Nightmare ; matériel avec lancer de rayons obligatoire | un test sur GTX 1080 Ti donne un message d'erreur sans lancement (la capacité est une porte) ; le choix du préréglage n'est pas documenté | « Texture Pool » avec indicateur de mémoire prévue ; sur RTX 4060 8 Go, 3072 au lieu de 2048 coûte environ 30 % de performance | ne se combine plus avec un agrandisseur | S7 (2025-05-15), S8, S9 |
| Ghost of Tsushima PC | Very Low, Low, Medium, High, Very High ; « Very High » ne met pas tout au maximum | cible publiée par préréglage : 720p 30, 1080p 60, 1440p 60, 2160p 60 ; choix automatique non documenté | exigences : 4, 6, 8, 16 Go par préréglage ; pas d'indicateur de mémoire dans le menu | cibles 30, 45 ou 60 i/s ; minimum 50 % | S10, S11, S13 |
| Fortnite | préréglages de qualité ; deux chemins de rendu : plein et « Performance » | le chemin plein est le défaut sur certains GPU haut de gamme ; depuis la 40.40 (2026-05-14), « Performance » choisit seul le meilleur chemin (source secondaire) | « Performance » retire les fonctions lourdes pour réduire la mémoire | résolution 3D réglable | S14, S15, S16 |

**Ce qu'on en tire.**

1. Chaque éditeur publie une **cible** par préréglage : résolution, cadence, mémoire vidéo. Le préréglage est un contrat de coût, pas un nom. (source : S2, S13)
2. La **mémoire vidéo** est le premier critère, avant la vitesse de calcul. Quatre jeux sur cinq la lient au préréglage ou la montrent dans le menu. (source : S2, S6, S7, S13)
3. Une **capacité manquante** arrête le jeu avec un message clair (Doom). Ce n'est pas un niveau « bas ». (source : S9 ; RPS, 2025-05-09, cité dans S9)
4. Les menus récents **montrent le coût avant le choix** : indicateur de mémoire (Doom, Black Ops 6), bulle qui dit si l'option pèse sur le processeur, le GPU ou la mémoire (Ghost of Tsushima), aperçu en direct derrière le menu. (source : S6, S7, S12)
5. Aucun de ces jeux ne documente **pourquoi** il a choisi un préréglage. (inférence : absence de documentation dans les sources lues)
6. Le mode de choix au premier lancement de Black Ops 6, de Doom et de Ghost of Tsushima : **non vérifié**.

**Battre Unreal.** Unreal démarre à Epic partout (`001` CL-1). Un jeu récent propose au moins un préréglage adapté à la carte. Nous partons de faits lus, nous publions la cible de chaque niveau (EX-17), et nous disons la raison du choix par groupe (EX-6). Mesure : part des premières minutes hors budget d'image, par classe de machine, nous contre un départ à « haut » (section 7, banc de départ).

### 3.2 NVIDIA GeForce Experience, l'app NVIDIA et les réglages optimaux

**Ce que c'est.** L'app lit le GPU, le processeur, la mémoire, l'écran et le pilote. Elle compare à des profils de jeu stockés dans le nuage de NVIDIA. Elle écrit les réglages dans le fichier de configuration du jeu. Un curseur « Performance — Qualité » décale le résultat. (source : S17 (2024-09-20), S18 (2023-06-27), S19 (2024-11-12))

| Point | Ce que disent les sources |
|---|---|
| couverture | plus de 1 200 titres (S19) |
| paramètres principaux | GPU, processeur, résolution ; minimums pour la mémoire et le système (S18) |
| méthode | profils tirés de tests sur de nombreuses configurations dans le nuage (S18, texte de NVIDIA) ; pas de mesure sur la machine de l'utilisateur d'après un test (source secondaire : S20) |
| cible | environ 60 i/s d'après un site tiers (source secondaire, non vérifiée chez NVIDIA) |
| défaut | une application peut changer plusieurs options à la fois, DLSS, Reflex et génération d'images comprises (S17) |
| limite | « le jeu doit avoir été lancé une fois » : l'app modifie des fichiers que le jeu crée (S18) |
| critique d'usage | des utilisateurs jugent certains choix éloignés des guides de réglage (Arqade, 2024-10-20, avis non vérifié) |

**Ce qu'on garde.** Une table par classe de matériel et par résolution, plus un curseur qualité—performance. Ce que DEC-363 demande est de même nature : des faits lus et une table. (source : S18, S19)

**Ce qu'on ne copie pas.** La table est fermée et propre à NVIDIA. Elle ne dit pas pourquoi. Elle dépend d'un service en ligne. Elle ne couvre pas les autres fabricants. (inférence)

**Battre Unreal.** NVIDIA prouve qu'un clic suffit à beaucoup de joueurs. Notre avantage est la **raison lisible par groupe**, la table **publiée et reproductible** (commande, licence, banc), et le fonctionnement **hors ligne**.

### 3.3 Steam Deck, Steam Machine et consoles

**Steam.**

| Point | Source |
|---|---|
| pour le badge « Verified », la configuration par défaut doit tenir 30 i/s à 800p sur Steam Deck et 30 i/s à 1080p sur Steam Machine | S21 |
| Valve recommande des défauts graphiques par matériel, mais pas de réglage caché selon le matériel | S22 |
| les réglages graphiques se gardent **par appareil**, jamais dans la sauvegarde du nuage | S22 |
| une interface de Steamworks, `GetSteamHardwareDefaultConfig`, rend un type de matériel Steam ; Valve peut changer la valeur sans recompiler | S24 (source secondaire) |
| la limite d'images par défaut est de 60 (LCD) ou 90 (OLED) ; Valve publie la distribution des cadences vues chez les joueurs qui l'acceptent | S23 (2026-11-10) |

**Consoles.** Le matériel est fixe, donc les modes le sont aussi.

| Point | Source |
|---|---|
| trois modes usuels : fidélité 30 i/s, équilibré 40 i/s (écran 120 Hz), performance 60 i/s ; chacun a sa plage de résolution dynamique | S25 (2024-07-02) |
| 40 i/s est le milieu exact entre 33,3 ms et 16,6 ms : 25 ms | S26 (2026-06-13) |
| une résolution dynamique est employée sur toutes les consoles sauf une, avec une plage par machine | S27 (2026-11-06) |
| un cadencement à 40 i/s mal fait donne des images irrégulières sur Xbox (cas mesuré sur un jeu) | S25 |

**Ce qu'on en tire (inférence).** La cadence cible est un choix **séparé** de la qualité, lié à l'écran. Un mode à 40 i/s existe sur écran 120 Hz. Valve interdit de cacher des options selon le matériel : on **avertit**, on ne bloque pas (voir Q-12).

**Battre Unreal.** Unreal fixe 33,3 ms (`001` CL-11, NDR-F3). Nous dérivons le budget de l'écran lu (`032` §3.38 le fait déjà pour la fraction) et nous offrons le pas à 40 i/s sur écran 120 Hz. Mesure : irrégularité d'image à 40 i/s, nous contre une limite simple.

### 3.4 Détection des capacités du GPU par API

`010` publie déjà les faits du GPU. Cette section ne les redit pas. Elle dit **ce que le choix du niveau doit en tirer**, et les pièges.

| Fait | Source par API | Usage pour le niveau | Piège |
|---|---|---|---|
| mémoire permise au processus | Vulkan `VK_EXT_memory_budget` (S29) ; DXGI `QueryVideoMemoryInfo` (S33) ; Metal `recommendedMaxWorkingSetSize` (S37) | base de **tous** les budgets (section 3.5) | le budget change avec les autres applications (S29, S35) |
| mémoire unifiée ou séparée | Metal `hasUnifiedMemory` (S38) ; Direct3D 12 : un seul réservoir pour les cartes unifiées, deux sinon (S36) ; Vulkan : tas | un budget commun processeur+GPU sur carte unifiée | sur carte unifiée, textures et jeu se partagent le même budget (inférence) |
| API et famille | `gpu.api`, `gpu.family` (`010`) | porte de capacité (lancer de rayons, maillage) | un niveau qui exige une capacité absente se **refuse** au chargement, avec le nom |
| classe d'appareil | `device.class` (`163` §3.6) | plafond de budget, cadence cible | — |
| écran : définition, cadence, plage VRR | `display.*` (P2) | résolution et cadence de départ | une carte rapide sur un écran 4K ne se range pas comme sur 1080p |
| processeur : niveaux de cœurs, quota, bridage | `cpu.*` (`163` §3.6) | groupes limités par le processeur | un score à un seul fil ignore le nombre de cœurs (`001` CL-3) |
| état énergie et chaleur | `power.low_power_mode`, `power.thermal_state` (`163` §3.6) | couche temporaire (Q-13) | — |

**Pièges prouvés.**

- Intel écrit qu'il ne faut pas se fier à l'identifiant seul du GPU : la puissance permise change la vitesse, et le fabricant du portable peut la baisser sous le point de conception thermique. (source : S42, 2023-03-31)
- Le tas d'un pilote Intel a rapporté un budget **supérieur** à la taille du tas, ce que la spécification interdit. Il faut borner la valeur lue. (source : S32, 2026-09-22 ; S29 pour la règle)
- Les navigateurs **cachent** ou regroupent les capacités : WebGPU rend le fournisseur et l'architecture au plus large, les limites par paliers, parfois rien. Le départ web a donc moins de faits. (source : S40, S41 ; spécification du 2026-11-16)
- Une base d'identifiants Intel existe sous Apache-2.0 (S43). Elle date de 2016 à 2020 et n'est plus maintenue. Elle classe chaque identifiant en bas, moyen ou haut, et répond « bas » aux inconnus. C'est la forme que DEC-363 écarte pour son défaut : nous répondons « moyen ».

**Battre Unreal.** Unreal lit des tables d'appareils à la main (environ 175 noms, `001` NDR-F14) et un score ancien. Nous lisons des **faits** et des **familles**, et nous gardons une table de politique mesurée (DEC-363). Mesure : taux d'appareils inconnus qui tombent sur un niveau tenable (section 7).

### 3.5 Budgets mémoire vidéo

**Ce que disent les API.**

| API | Ce que la valeur veut dire | Source |
|---|---|---|
| Vulkan | `heapBudget` : guide pour la mémoire que **ce processus** peut prendre avant des échecs ou des ralentissements ; peut changer selon d'autres processus ; `heapUsage` : estimation de ce que ce processus a pris. Lire à intervalle (par image, par quelques secondes) ; l'extension se combine avec `VK_EXT_memory_priority` | S29 |
| Direct3D 12 / DXGI | `Budget` : la mémoire que l'OS donne et que l'application doit viser ; au-dessus, l'OS peut figer le processus. Un événement prévient du changement du budget. Une **réservation** dit à l'OS le minimum dont l'application ne peut se passer. Microsoft écrit que les réglages « bas » de l'utilisateur sont la bonne valeur de réservation | S33, S34, S35 |
| Metal | `recommendedMaxWorkingSetSize` : approximation de la mémoire allouable sans toucher à la performance ; `currentAllocatedSize` : mémoire employée. Une allocation au-delà reste possible : Metal gère la résidence | S37, S39 |

**Pièges prouvés.**

- Le budget n'est **pas une promesse** : il peut baisser entre la lecture et l'allocation. Traiter l'échec d'allocation reste obligatoire. (source : S30, S31)
- Ne jamais **additionner** les tas : un tas de fenêtre de bus en est une partie. (source : S31, secondaire)
- Une mauvaise réserve coûte cher : sur RTX 4060 8 Go, Doom perd environ 30 % avec un « Texture Pool » trop grand. (source : S7)
- Un budget trop prudent gaspille : Microsoft conseille de viser le budget et de l'ajuster, pas d'une marge fixe. (source : S36)

**Pratiques des jeux.** Black Ops 6 donne une fraction de la mémoire totale (S5). Doom donne un indicateur de mémoire prévue (S7). Ghost of Tsushima lie le préréglage à une taille de carte (S13).

**Combinaison recommandée (inférence).**

1. Chaque catégorie (textures, ombres, atlas, cibles de rendu, historique de l'agrandisseur) a un **poids** par niveau, non une taille en Mo. Les poids sont des réglages, avec défaut, listés dans la table commune (EX-15).
2. Le budget d'une catégorie = poids × **mémoire permise lue** (`gpu.memory.budget_bytes`), bornée par un plafond absolu facultatif. La valeur lue est bornée par la taille du tas, car les pilotes se trompent (S32).
3. Une **réservation** (plancher) = ce que le niveau « minimal » demande. On la donne à l'OS là où l'API l'offre (S35).
4. Un changement de budget (événement DXGI, relecture Vulkan, relecture Metal) change le budget des catégories **flexibles** (réserve de textures, cache d'ombres) sans changer de niveau. Les événements `gpu.memory.pressure_changed` et `gpu.memory.trimmed` existent déjà (`010`).
5. Un niveau dont la somme dépasse le budget lu est **refusé à l'application**, avec la raison, ou ramené par catégorie flexible. On ne refuse pas le joueur (Q-12).

**Battre Unreal.** Unreal fixe des Mo par palier (réserve de textures de 400 à 3 000 Mo, pages d'ombres de 512 à 8 192, `001` §7, NDR-F7). Un palier haut sur petite carte dépasse la mémoire. Nous exprimons tout en fraction du budget lu. Mesure : plus aucun dépassement du budget sur la machine de mesure avec un budget abaissé à la main ; coût du « Texture Pool » juste au-dessus du budget, nous contre un réglage fixe (section 7).

### 3.6 Adaptation dynamique et régulateurs

**Ce que `032` fait déjà.** La boucle de fraction de résolution : modèle de coût avec part fixe, historique, panique, retour lent. Cette étude ne la redit pas.

**Ce qui existe d'autre, par famille.**

| Famille | Exemple | Ce qu'on y lit | Source |
|---|---|---|---|
| fraction de résolution proportionnelle | exemple d'Intel (2011) | écart relatif entre temps voulu et temps mesuré, constante de variation ; temps GPU sans la présentation quand la synchronisation verticale est active | S56 |
| fraction avec marges | exemple de Unity | marge de 6 % de la cible pour monter, écart GPU de 3,5 % au plus, compteur de montée | S52 |
| fraction avec lecture retardée | GDC 2019, Activision | horodatages GPU, panique, mesure du temps d'attente de la chaîne d'échange | S54 |
| bonnes pratiques | Martin Fuller (2023) | le coût ne suit pas la fraction ; surveiller la latence de présentation pour une panique ; lire le temps GPU sans retard | S55 |
| échelle de réglages par pas | Unity « Adaptive Performance » | un indice de qualité ; des « scalers » (résolution, LOD, distance, physique…), chacun avec cible de goulot (CPU, GPU, remplissage), impact visuel et délai d'action ; on réduit d'abord ce qui se voit le moins | S51 |
| marge thermique | ADPF d'Android ; état thermique et mode économie d'Apple ; mode d'énergie effectif de Windows | marge prédite (1,0 = bridage fort ; ne pas lire plus d'une fois par seconde) ; états `nominal` à `critical` ; callback au changement de mode | S44, S45, S48, S50 |

**Ce qu'on en tire.**

1. Les bonnes boucles **séparent** le goulot (CPU ou GPU) avant d'agir. Baisser la résolution ne sert pas un jeu limité par le processeur. (source : S51)
2. Les bons régulateurs réduisent d'abord ce qui **se voit le moins** et par **petits pas**. Android le recommande : des pas fins liés aux réglages du jeu, pas les préréglages génériques. (source : S47 ; S51)
3. Le greffon Unreal pour Android choisit un niveau parmi quatre avec des seuils fixes (S46) : c'est grossier. Le guide d'Android conseille le contraire (S47).
4. Un niveau qui change en pleine partie fait recréer des états (`001` NDR-F10). Les jeux changent en direct des **budgets** (fraction, mémoire, densité), pas un préréglage entier (inférence : S52, S55).

**Combinaison recommandée (inférence), en trois étages.**

| Étage | Quoi | Cadence | Qui |
|---|---|---|---|
| 1 | fraction de résolution | image par image | `032` §3.38 |
| 2 | budgets continus d'un module (densité, distance, nombre de lumières…), bornés par le niveau, par petits pas, avec délai et raison | environ une fois par seconde | `369` ; chaque spec de module dit ses bornes (une seule table) |
| 3 | changement de niveau | jamais automatique en pleine partie ; **proposé** au joueur par le texte « votre niveau tient mal » ; pris au chargement ou depuis le menu | `369` ; lit `fraction_pinned_low_ms` de `032` |

Les signaux d'énergie et de chaleur (`power.*`) **abaissent les bornes** des étages 1 et 2. Ils ne changent pas le niveau (voir Q-13).

**Battre Unreal.** Unreal n'adapte que la résolution, éteinte par défaut, avec un budget fixe de 33,3 ms (`001` §4.4, NDR-F3). Nous ajoutons l'étage 2 avec raison lisible. Mesure : oscillation et dépassements sous charge en marches (banc d'adaptation, section 7, partagé avec le banc de `032`).

### 3.7 Bases de performances matérielles, et leur licence

**Avertissement.** Je n'ai lu que les pages publiques. La licence exacte de chaque base se vérifie avant tout usage : section 8.

| Base | Ce qu'elle contient | Licence ou conditions lues | Utilisable chez nous ? |
|---|---|---|---|
| Steam Hardware & Software Survey (S58) | parts de matériel chez les joueurs Steam ; échantillon facultatif ; sauts mensuels (S58) | **licence de réutilisation non lue** (non vérifié). Une copie sur un site tiers porte « CC0 », sans valeur d'autorité | usage **lecture seule** pour choisir les classes à mesurer. Ne pas intégrer le fichier |
| Vulkan Hardware Database (S59, S60) | capacités par appareil ; une entrée par GPU/OS/pilote ; ne représente pas des parts de marché | données sous **CC BY 4.0** ; pas de téléchargement complet ; accès par API sur demande ; « ne pas créer ses propres applications » avec l'API | utile pour les **capacités**, pas la vitesse. Demander l'accord de l'auteur avant tout usage automatisé |
| Blender Open Data (S61) | score de rendu Cycles par appareil (CPU, OptiX, HIP, Metal, oneAPI) ; instantané quotidien en JSON | données sous **CC0** | licence libre, mais mesure un lancer de rayons de production, pas un rendu temps réel : **proxy faible** (inférence) |
| PassMark (S62) | scores de GPU, de processeur, de mobiles | abonnement annuel ; **pas de revente ni de redistribution** ; les scores des sites publics ne se republient pas sans abonnement | non, sauf abonnement |
| Geekbench Browser (S64) | scores CPU et calcul GPU | l'édition gratuite n'est pas sous licence commerciale | non pour une table livrée (non vérifié : conditions du site) |
| UserBenchmark (S63) | scores d'utilisateurs | usage personnel non commercial ; accès automatisé et redistribution interdits | non |
| 3DMark (UL) | scores 3D | conditions primaires non lues (non vérifié) | non |
| OpenML « fps_benchmark » (S65) | FPS de jeux selon CPU, GPU, résolution, préréglage | **CC BY** | mises en ligne en 2022 sur des données plus anciennes : sert à **valider un modèle**, pas une table moderne |
| Intel GPUDetect (S43) | identifiants Intel et niveau bas, moyen, haut | **Apache-2.0**, non maintenu | modèle de forme, pas de données utilisables (C++, 2016 à 2020) |

**Ce que la recherche prédictive dit.**

- Un modèle avec contraintes de monotonie (plus de cœurs ne ralentit pas) existe pour les jeux (S65, 2021). Il a servi sur des données réelles. (source : S65)
- Un modèle de prédiction de cadence à partir des caractéristiques de la machine et du jeu : erreur médiane d'environ 10 à 19 % selon le jeu de test, 37 à 39 % sur d'autres jeux de test ; un bruit plancher d'environ 12,5 % existe entre deux mesures d'utilisateurs sur le même matériel (source secondaire : fiche d'un modèle publié, chiffres de l'auteur, non vérifiés ailleurs : S67).
- Des chercheurs ont montré par une étude de télémétrie à grande échelle que les caractéristiques du matériel pèsent plus que celles du jeu sur la cadence ; ils emploient un apprentissage fédéré pour la vie privée (source : S66).

**Ce qu'on en tire (inférence).** Aucune base publique ne donne un niveau par groupe pour un moteur temps réel. La table de politique de DEC-363 se **mesure chez nous** et se range par **classe de faits** (famille de GPU, budget mémoire, mémoire unifiée ou non, capacités, classe de processeur), jamais par nom d'appareil. Les bases libres (CC0, CC BY) servent à **choisir quelles classes mesurer**, pas à remplir la table.

**Battre Unreal.** Unreal livre des seuils d'indice écrits à la main, bas d'après l'avis d'Intel (S73). Nous publions la table avec sa **méthode, ses mesures et ses limites** (EX-17).

### 3.8 Brevets (DEC-332)

**Méthode.** J'ai lu les résumés et les premières revendications publiés. Je n'ai lu ni l'ensemble des revendications, ni l'état juridique, ni la date d'expiration. Aucune ligne ci-dessous n'est un avis juridique.

| Brevet | Ce qu'il revendique (résumé) | Pourquoi il compte pour nous | Voie à prendre |
|---|---|---|---|
| US 9,811,874 B2 (S68) | moyenne de cadence sur les images passées, facteur d'échelle cible tiré de la moyenne et de la cadence voulue, ajustement par paliers | forme classique d'une boucle de résolution dynamique | `032` calcule la fraction d'après un modèle de **temps GPU** (a + b·P(f)), pas d'après la **moyenne de cadence** : voie différente (inférence). À faire confirmer pour `032` |
| US 11,583,769 B2 (S69) | seuils de déplacement par image pour des éléments de la scène ; cadence minimale calculée ; baisse de résolution sous cette cadence | critère « mouvement » pour piloter la résolution | ne pas piloter la résolution par un critère de mouvement d'objets |
| US 11,413,542 B2 (S70) | cadence cible choisie ; réglages du jeu ajustés **un à un**, en montant ou en descendant, jusqu'à la cadence cible, pour trouver les réglages optimaux | forme d'un **banc chez le joueur** qui monte et descend les réglages jusqu'à la cible | DEC-363 écarte le banc chez le joueur : bien. L'étage 2 ci-dessus ajuste des budgets **dans les bornes d'un niveau**, sans cherche d'optimum. À faire confirmer |
| US 10,591,971 B2 (S71) | un analyseur de performance règle la charge du sous-système graphique, résolution et cadence de nuanceur par zone | adaptation par zone d'image selon cadence ou puissance | ne pas régler la résolution **par zone** selon la cadence |

**Battre Unreal.** Sans objet : c'est un risque à écarter, pas un gain. Mais la voie « budget par module, dans des bornes, avec raison » est aussi plus claire pour le joueur que la boucle unique de cadence moyenne.

## 4. Comment battre Unreal : synthèse

| Défaut d'Unreal (`001` §11) | Ce que nous faisons | Preuve ou mesure | Source |
|---|---|---|---|
| NDR-F1 : démarre à Epic partout, aucun choix | départ par faits lus et table mesurée ; « moyen » si inconnu | banc de départ (section 7) | S2, S13, S21, S42 |
| NDR-F2 : banc ancien, un score | pas de banc ; table par classe de faits ; GPU et processeur séparés par groupe | banc de départ ; publication de la table | S42, S73 |
| NDR-F3 : pas d'adaptation sauf la résolution, éteinte | trois étages : fraction (`032`), budgets par module, niveau proposé | banc d'adaptation | S47, S51 |
| NDR-F5 : une valeur masquée sans le dire | la valeur effective dit sa source et sa raison | test de provenance (`163`) | S22 |
| NDR-F7 : Mo fixes | fractions du budget lu, plancher réservé, plafond facultatif | banc de mémoire | S7, S29, S33, S37 |
| NDR-F9 : le palier le plus haut n'est pas « sans plafond » | hors périmètre de cette étude (pas recherché) | — | — |
| NDR-F10 : un changement refait tout | bascule quand les variantes sont prêtes ; l'ancien niveau reste actif en attendant | banc de bascule | S12 |
| NDR-F14 : tables à la main | familles et faits | taux d'inconnus | S42, S43 |
| NDR-F15 : pas de « pourquoi » | raison par groupe, avec le fait qui a décidé | lecture par commande | — |

**Les cinq techniques qui battent Unreal, avec leur gain attendu.**

1. **Départ par faits lus et table de politique mesurée.** Gain : fin du départ à Epic sur machine modeste. Source : S2, S13, S21 (tous les jeux publient une cible par préréglage, et Valve exige 30 i/s par défaut) ; S42 (l'identifiant seul ne suffit pas).
2. **Budgets mémoire en fraction du budget lu, avec plancher réservé et relecture.** Gain : plus de dépassement sur petite carte. Source : S7 (environ 30 % perdus avec un pool mal réglé), S33 à S35 (budget OS, réservation, événement), S37.
3. **Adaptation en trois étages, pilotée par le goulot et les signaux d'énergie.** Gain : moins de bascules brutales, plus de latitude qu'une résolution seule. Source : S47, S51, S46 (le greffon grossier d'Unreal).
4. **Raison et coût visibles avant le choix.** Gain : le joueur comprend, et ne casse pas sa partie en montant trop haut. Source : S6, S7, S12, S22.
5. **Cadence cible dérivée de l'écran, avec le pas à 40 i/s.** Gain : cadence adaptée aux écrans 120 Hz au lieu de 33,3 ms fixes. Source : S25, S26, S23.

## 5. Recommandation prouvée pour chaque question ouverte

Q-1, Q-2, Q-5 et Q-9 sont tranchées par DEC-363. Les points 3.1 à 3.7 les soutiennent : « moyen » par défaut (3.4), table mesurée sans banc (3.2, 3.7), boucle à `032` (3.6).

| Q | Recommandation | Preuve |
|---|---|---|
| Q-3 noms | garder `minimal`, `bas`, `moyen`, `haut`, `sans plafond`, avec les numéros 0 à 4 fixes. « mini » n'est qu'un affichage court. Raison : ces noms sont déjà dans `024` et `030` ; aucun standard du marché ne s'impose (Minimum/Basic/Balanced/Ultra/Extreme, Very Low à Very High, six niveaux chez Doom, Low à Cinematic chez Unreal) | S5, S7, S10 ; `024/017-surface-de-commande-et-reglages.md`, `030/027-herbe-generee-sur-la-carte.md` |
| Q-4 groupes | un groupe **par fonction de coût visible par le joueur** (non par module). Chaque groupe déclare son goulot (processeur, GPU, mémoire) et son impact visuel. L'audio, la physique et l'animation entrent dans **la même table** par niveau (EX-2), marqués « processeur », pour que l'adaptation GPU n'y touche pas. Le nom de la crate reste un détail du design | S51 (« scalers » avec cible et impact visuel, dont la physique) ; Unreal : « l'échelle ne porte pas que sur les graphismes » (S74) ; `001` NDR-F6 |
| Q-6 refaire le choix | au premier lancement **et** quand l'**empreinte des faits** change (adaptateur, pilote majeur, écran, classe de budget mémoire) ; jamais à chaque lancement ; jamais si le joueur a fixé son niveau. On garde la date, l'empreinte et la raison | Valve garde les réglages graphiques par appareil (S22) ; Intel : puissance et pilote changent la vitesse (S42) ; `258` (empreinte) ; `001` EX-8 |
| Q-7 budget d'image | un budget **propre à chaque module**, fixé par le niveau dans la table. Un seul arbitre global mesure et décide **quel** module réduire d'abord, d'après son impact visuel et son goulot. Il n'alloue pas de millisecondes entre modules : aucune source lue ne prouve un modèle de coût par passe | S51 (indice unique, « scalers » par fonction) ; S55 (le coût ne suit pas la résolution) ; allocation globale en ms : non vérifié |
| Q-8 cadence | la cadence cible n'est **pas** une valeur de niveau : c'est un choix lié à l'écran (période lue, plage VRR), que le joueur change comme un mode (30, 40, 60, libre). Un niveau peut seulement dire « cette machine ne tient pas la cadence de l'écran » | S25, S26, S23 ; `032` §3.38 (budget dérivé de la période de l'écran) ; `011` |
| Q-10 prise d'effet | **pas de bascule avant que les variantes du nouveau niveau soient prêtes** ; l'ancien niveau reste actif et la commande dit « en attente ». La bascule tombe sur une frontière d'image. Un budget purement numérique prend effet à l'image suivante. Un fondu temporel pour les changements visibles est un **pari à mesurer** | S12 (aperçu en direct derrière le menu : faisable) ; S16 (Fortnite demande un redémarrage et une compilation) ; `001` EX-11 |
| Q-11 niveaux 3 et 4 sur mobile et web | les cinq niveaux sont **offerts partout**, mais le **départ** ne dépasse jamais « moyen » sur le web (faits cachés ou regroupés) et se plafonne sur mobile par la chaleur tenue. Le joueur peut monter (Q-12) avec le coût affiché | S40, S41 (capacités masquées) ; S49 (mode d'exécution soutenue d'Apple) ; S44 (chaleur) ; `001` EX-21 |
| Q-12 au-dessus du conseil | **oui**, avec le coût mesuré et la raison affichés : mémoire prévue (comme Doom), goulot (comme Ghost of Tsushima). Seul un dépassement mémoire qui ferait échouer l'allocation se **refuse**, avec le nom du réglage | S22 (ne pas cacher d'options) ; S6, S7, S12 |
| Q-13 niveau temporaire | **oui**, posé par le système sur les faits `power.low_power_mode` et `power.thermal_state` (déjà dans `163` §3.6), avec un refus possible par signal. La couche **abaisse les bornes** de la fraction et des budgets, elle ne change pas de niveau ; elle n'est jamais sauvée ; elle se retire exactement (`001` INV-5, INV-6) | S44 à S50 (signaux de chaque plateforme) ; S47 (pas fins) ; brief de P3 : en pleine partie, seuls la résolution et la pression mémoire s'adaptent |

## 6. Ce que les designs déjà écrits doivent prévoir

1. **`032` §3.42.** Le tableau cite le brief de P3 comme règle : « en cours de jeu, les niveaux ne changent pas ». Le brief décrit **Trillion3D**. DEC-363 et `001` EX-9 n'ont pas posé cette règle pour le moteur. À accorder avec la réponse du mainteneur à la question A de la section « Questions ». `032` publie déjà `fraction_pinned_low_ms` : `369` le lit.
2. **`163` §3.6.** Le fait `machine.index` est décrit comme « mesure de la machine, P3 ». DEC-363 supprime le banc chez le joueur. Le fait devient le **résultat d'une recherche** dans la table de politique, ou disparaît. À aligner.
3. **`163`, sources et priorités.** Un niveau est la source de plus basse priorité parmi celles qui comptent (`001` INV-4). EX-12 demande la **source** de chaque valeur effective : le registre doit la donner. EX-16 demande de refuser au chargement un nom inconnu : c'est une vérification de `163` au gel, avec le nom en clair.
4. **`010`.** Les faits `gpu.memory.budget_bytes` (relu à chaque changement) et les événements `gpu.memory.pressure_changed` et `gpu.memory.trimmed` existent. `369` les **consomme** ; il ne relit aucune API.
5. **`024`, `015`, `030`, `032`, particules, audio.** Chacune déclare une valeur par niveau dans **une seule table** (EX-2). Les valeurs en Mo de `001` §5.2 ne se reprennent pas : elles se déclarent en poids du budget lu (3.5).
6. **`013`, `012` (graphe).** Les variantes de nuanceurs de **chaque niveau déclaré** se préparent avant la bascule (EX-11, Q-10).
7. **`011`.** La cadence cible vient de la période de l'écran (Q-8). `369` ne la fixe pas.
8. **Chantier de l'export web.** Les faits y sont plus pauvres (3.4). Le départ web est « moyen » au plus.

## 7. Bancs de préparation à écrire avant de choisir

Aucun n'est écrit. Chaque banc publie machine, commande et commit (règle d'or de `AGENTS.md`). La machine de mesure du moment est un MacBook Pro M2 Max : ce qu'elle n'exécute pas (Vulkan, Direct3D 12, GPU séparé, petite carte) est conçu sans être mesuré (DEC-148).

| Banc | Question | Mesure | Compare à |
|---|---|---|---|
| départ par classe | la table de politique évite-t-elle de démarrer hors budget ? | part des images hors budget pendant les premières minutes, par classe, sur une scène fixe | départ à « haut » (comportement d'Unreal) ; départ à « moyen » |
| inconnus | « moyen » est-il tenable sur une machine inconnue ? | part des classes où « moyen » dépasse le budget ou le temps | un départ plus bas |
| mémoire | un budget en fraction du budget lu évite-t-il la falaise de performance ? | temps d'image en faisant monter la réserve de textures autour du budget (à simuler par un plafond sur la machine unifiée) | réserve fixe en Mo |
| adaptation | l'étage 2 oscille-t-il ? | nombre de changements, temps entre deux changements, images hors budget, sous charge en marches et sous bridage thermique simulé | `032` seul ; boucle de cadence moyenne |
| bascule | la bascule coupe-t-elle une image ? | images perdues et temps jusqu'à « variantes prêtes » | recréation globale d'Unreal (`001` NDR-F10) |
| coût par niveau | que coûte chaque niveau, par passe ? | temps GPU par passe et par plateforme, publié (EX-17) | tables de `015`, `024`, `030`, `032` |
| cadence | le pas à 40 i/s est-il régulier ? | irrégularité d'image à 40 i/s sur écran 120 Hz | limiteur simple |

## 8. Ce qui n'est pas vérifié

- Comment Black Ops 6, Doom et Ghost of Tsushima choisissent leur préréglage au premier lancement. Aucune source publique lue.
- Les conditions de réutilisation de l'enquête Steam, de Geekbench Browser et de 3DMark. Je n'ai lu que des pages secondaires ou le résumé de la page publique.
- L'état juridique, les titulaires et la date d'expiration des quatre brevets de 3.8 ; leurs revendications au-delà de la première. **À faire lire par une personne qualifiée avant tout design de la boucle.**
- Le comportement de Fortnite : source secondaire seulement (S16).
- La précision de la fiche du modèle de prédiction (S67) : chiffres de l'auteur.
- Les valeurs chiffrées des préréglages d'un jeu : ce sont des exigences publiées, pas des mesures à nous.
- Les consoles : seul ce que la presse en dit. Aucune documentation de développeur lue (DEC-256 : pas d'Apple TV).
- Le niveau sans plafond (NDR-F9, EX-14) : non recherché ici.
- La mesure d'un budget sous Vulkan sur Windows, Linux et Android : conçu sans être mesuré.
- Si une télémétrie **facultative** et anonyme du joueur (comme celle de Valve pour la cadence, S23) peut affiner la table après la livraison : question de vie privée, non recherchée ici ; DEC-363 écarte seulement le **banc**.
- Le brevet éventuel d'un affichage du coût avant le choix : non recherché.

## 9. Sources

Date de consultation : 2026-12-18. « sec. » : source secondaire.

| N° | Source (date) | Lien |
|---|---|---|
| S1 | Guru3d, Cyberpunk 2077 PC (2020-12-10) | https://www.guru3d.com/review/cyberpunk-2077-pc-graphics-perf-benchmark-review/page-3 |
| S2 | CD Projekt Red, exigences du PC mises à jour (2023-06-11) | https://www.cyberpunk.net/en/news/48271/update-to-pc-system-requirements |
| S3 | TweakTown, banc intégré de la 1.5 (2022-02-28) | https://www.tweaktown.com/articles/10049/cyberpunk-2077-benchmarked-again-v1-update-with-built-in-benchmark/index.html |
| S4 | open-gpu-benchmarks, fichier Cyberpunk (sec.) | https://github.com/MattyStacks/open-gpu-benchmarks/blob/main/docs/CYBERPUNK_BENCHMARK.md |
| S5 | TechPowerUp, Black Ops 6 (2024-10-30) | https://www.techpowerup.com/review/call-of-duty-black-ops-6-fps-performance-benchmark/single-page.html |
| S6 | PCGamesN, Black Ops 6 (2025-08-01, sec.) | https://www.pcgamesn.com/call-of-duty-black-ops-6/best-settings-pc |
| S7 | Digital Foundry, Doom : The Dark Ages (2025-05-15) | https://www.digitalfoundry.net/articles/digitalfoundry-2025-doom-the-dark-ages-optimised-settings |
| S8 | Bethesda, exigences de Doom : The Dark Ages (2025-03-31) | https://news.blizzard.com/en-us/article/24191398/prepare-for-doom-the-dark-ages-with-our-pc-specs |
| S9 | Rock Paper Shotgun, Doom : The Dark Ages (2025-05-09) | https://www.rockpapershotgun.com/doom-the-dark-ages-best-settings-pc-performance |
| S10 | TechPowerUp, Ghost of Tsushima, réglages (2024-05-17) | https://www.techpowerup.com/review/ghost-of-tsushima-benchmark/3.html |
| S11 | TechPowerUp, Ghost of Tsushima, agrandisseurs (2024-05-20) | https://www.techpowerup.com/review/ghost-of-tsushima-dlss-vs-fsr-vs-xess-comparison |
| S12 | Digital Trends, Ghost of Tsushima (2024-05-17) | https://www.digitaltrends.com/computing/ghost-of-tsushima-pc-performance-best-settings |
| S13 | ComputerBase, Ghost of Tsushima (2024-05-18) | https://www.computerbase.de/artikel/gaming/ghost-of-tsushima-benchmark-test.88153 |
| S14 | Epic, aide du mode Performance | https://www.epicgames.com/help/en-US/c-1/a202300000013270 |
| S15 | Epic, réglages compétitifs de Fortnite (2026-04-30) | https://store.epicgames.com/en-US/news/fortnite-on-pc-best-settings-for-competitive-play-in-2026 |
| S16 | NeuralBoost, modes de rendu de Fortnite (2026-09-24, sec.) | https://neuralboost.gg/blog/fortnite-best-settings-graphics-performance-mode-controller-and-audio |
| S17 | PCWorld, l'app NVIDIA (2024-09-20) | https://www.pcworld.com/article/2457257/nvidia-app-tweaks-5-changes-every-geforce-gamer-should-make-asap.html |
| S18 | NVIDIA, FAQ de GeForce Experience (2023-06-27) | https://www.nvidia.com/en-in/geforce/geforce-experience/faq |
| S19 | NVIDIA, sortie de l'app NVIDIA (2024-11-12) | https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/ |
| S20 | Positioniseverything, test de GeForce Experience (2026-05-24, sec.) | https://www.positioniseverything.net/i-let-nvidias-geforce-experience-optimize-my-games-heres-how-it-went |
| S21 | Valve, revue de compatibilité Deck et Machine | https://partner.steamgames.com/doc/steamdeck/compat |
| S22 | Valve, recommandations pour Deck et Machine | https://partner.steamgames.com/doc/steamhardware/recommendations |
| S23 | Valve, données de cadence du Deck (2026-11-10) | https://store.steampowered.com/news/app/593110/view/685269801333948419 |
| S24 | Get Playtests, guide Deck (2026-11-22, sec.) | https://getplaytests.dev/guides/steam-deck-verified |
| S25 | Digital Foundry, modes sur consoles (2024-07-02) | https://www.digitalfoundry.net/articles/digitalfoundry-2024-the-first-descendant-brings-fsr-3-frame-generation-to-console-but-is-it-effective |
| S26 | Digital Foundry, Onimusha (2026-06-13) | https://www.digitalfoundry.net/previews/onimusha-way-of-the-sword-offers-a-rock-solid-30fps-mode-and-a-great-high-frame-rate-experience-too |
| S27 | Digital Foundry, Modern Warfare 4 (2026-11-06) | https://www.digitalfoundry.net/features/modern-warfare-4s-pssr-needs-fixing-on-ps5-pro-but-ps5-series-x-and-s-all-impress |
| S29 | Khronos, `VK_EXT_memory_budget` | https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_memory_budget.html |
| S30 | Khronos, Vulkan-Docs, question n° 1759 (2022-02-01) | https://github.com/KhronosGroup/Vulkan-Docs/issues/1759 |
| S31 | TechOverflow, budget Vulkan (2026-09-27, sec.) | https://techoverflow.net/2026/09/27/how-to-query-gpu-memory-budget-and-live-heap-usage-in-vulkan-with-vk-ext-memory-budget/ |
| S32 | llama-cpp, budget plus grand que le tas (2026-09-22) | GitHub, organisation ggml-org, dépôt llama-cpp, ticket 29277 (l'adresse porte un nom de fichier C++, que la conformité refuse) |
| S33 | Microsoft, `DXGI_QUERY_VIDEO_MEMORY_INFO` (2024-02-22) | https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/ns-dxgi1_4-dxgi_query_video_memory_info |
| S34 | Microsoft, `RegisterVideoMemoryBudgetChangeNotificationEvent` | https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-registervideomemorybudgetchangenotificationevent |
| S35 | Microsoft, résidence Direct3D 12 | https://learn.microsoft.com/en-us/windows/win32/direct3d12/residency |
| S36 | Microsoft, stratégies de gestion de la mémoire | https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-management-strategies |
| S37 | Apple, `recommendedMaxWorkingSetSize` | https://developer.apple.com/documentation/metal/mtldevice/recommendedmaxworkingsetsize |
| S38 | Apple, `hasUnifiedMemory` | https://developer.apple.com/documentation/metal/mtldevice/hasunifiedmemory |
| S39 | Apple, Tech Talk 10580 (2021-12-07) | https://developer.apple.com/videos/play/tech-talks/10580 |
| S40 | W3C, WebGPU, projet de recommandation (2026-11-16) | https://www.w3.org/TR/2026/CRD-webgpu-20261116 |
| S41 | MDN, `GPUAdapter.limits` | http://developer.mozilla.org/en-US/docs/Web/API/GPUAdapter/limits |
| S42 | Intel, guide Xe-LP (2023-03-31) | https://www.intel.com/content/www/us/en/developer/articles/guide/lp-api-developer-optimization-guide.html |
| S43 | Intel, GPUDetect (Apache-2.0, non maintenu) | https://github.com/GameTechDev/gpudetect |
| S44 | Android, ADPF (2026-02-26) | https://developer.android.com/games/optimize/adpf |
| S45 | Android, `PowerManager.getThermalHeadroom` | https://developer.android.com/reference/android/os/PowerManager |
| S46 | Android, greffon ADPF pour Unreal (2026-12-01) | https://developer.android.com/games/engines/unreal/unreal-adpf |
| S47 | Android, bonnes pratiques ADPF | https://developer.android.com/games/optimize/adpf/best-practices-adpf |
| S48 | Apple, notifications d'énergie et de chaleur | https://developer.apple.com/documentation/xcode/responding-to-power-notifications |
| S49 | Apple, WWDC25 n° 209 (2025-06-09) | https://developer.apple.com/videos/play/wwdc2025/209 |
| S50 | Microsoft, `PowerRegisterForEffectivePowerModeNotifications` | https://learn.microsoft.com/en-us/windows/win32/api/powersetting/nf-powersetting-powerregisterforeffectivepowermodenotifications |
| S51 | Unity, « Adaptive Performance », scalers (7000.0) | https://docs.unity.com/en-us/engine/7000.0/manual/analysis/runtime-performance-scaling/adaptive-performance/performance-metrics/scalers/introduction |
| S52 | Unity, exemple de résolution dynamique | https://github.com/Unity-Technologies/DynamicResolutionSample |
| S54 | Activision, GDC 2019, de la manette à l'écran | https://media.gdcvault.com/gdc2019/presentations/Hogge_Akimitsu_Controller_to_display.pdf |
| S55 | Martin Fuller, bonnes pratiques de DRS (2023-10-11) | https://martinfullerblog.wordpress.com/2023/10/11/dynamic-resolution-scaling-drs-implementation-best-practice |
| S56 | Intel, rendu à résolution dynamique (2011) | https://www.intel.com/content/dam/develop/external/us/en/documents/dynamicresolutionrendering-183334.pdf |
| S58 | Valve, enquête matérielle ; Zerocade (2026-12-03, sec.) | https://store.steampowered.com/hwsurvey ; https://www.zerocade.in/guides/how-does-steam-hardware-survey-work-sampling-swings-explained |
| S59 | Vulkan Hardware Database, à propos et téléchargement | https://vulkan.gpuinfo.org/about.php ; https://vulkan.gpuinfo.org/download.php |
| S60 | Vulkan Hardware Database, API | https://raw.githubusercontent.com/SaschaWillems/vulkan.gpuinfo.org/master/docs/api.md |
| S61 | Blender Open Data | https://opendata.blender.org/about ; https://opendata.blender.org/download |
| S62 | PassMark, abonnements de données | https://www.passmark.com/services/market-analysis.php |
| S63 | UserBenchmark, conditions (2025-01) | https://v1.userbenchmark.org/terms.html |
| S64 | Geekbench, éditions | https://www.geekbench.com/editions |
| S65 | Peeters et coll., prédiction de performance pour les jeux (2021) ; OpenML 44992 (CC BY) | https://dl.acm.org/doi/10.1007/978-3-030-74251-5_18 ; https://www.openml.org/api/v1/json/data/44992 |
| S66 | Prédiction de la qualité de jeu par télémétrie et apprentissage fédéré (arXiv) | https://arxiv.org/html/2412.08950v1 |
| S67 | Fiche du modèle « canrun-fps-predictor » (sec., chiffres de l'auteur) | https://huggingface.co/grasant/canrun-fps-predictor |
| S68 | US 9,811,874 B2 | https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/9811874 |
| S69 | US 11,583,769 B2 | https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/11583769 |
| S70 | US 11,413,542 B2 | https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/11413542 |
| S71 | US 10,591,971 B2 | https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/10591971 |
| S72 | Epic, échelle de qualité et profils d'appareil (exemple Lyra) | https://dev.epicgames.com/documentation/en-us/unreal-engine/scalability-and-device-profiles-in-lyra-sample-game-for-unreal-engine |
| S73 | Intel, guide d'optimisation d'Unreal Engine 5, chapitre 2 (2023) | https://www.intel.com/content/www/us/en/developer/articles/technical/unreal-engine-optimization-chapter-2.html |
| S74 | Epic, « Scalability and the Developer » | https://dev.epicgames.com/documentation/unreal-engine/scalability-and-the-developer-for-unreal-engine |
| S75 | Epic, documentation de la fonction de banc matériel | https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Engine/UGameUserSettings/RunHardwareBenchmark |

Les numéros S28, S53 et S57 ne sont pas employés.
