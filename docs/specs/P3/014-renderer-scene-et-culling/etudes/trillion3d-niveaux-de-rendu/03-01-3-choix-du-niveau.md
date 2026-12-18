# trillion3d-niveaux-de-rendu — 3. Choix du niveau … 3.5 Changement à chaud
Index : [trillion3d-niveaux-de-rendu.md](../trillion3d-niveaux-de-rendu.md)

## 3. Choix du niveau

### 3.1 Détection de l'appareil

- **Identité de l'adaptateur** : fabricant, architecture, dispositif et description, joints par une barre
  verticale (`adapterKey`). Elle sert à garder la mesure. Sans identité déclarée, aucun résultat n'est lu ni
  gardé : il serait celui de tout adaptateur inconnu.
- **Fonctionnalités** (`gpuCaps.ts`) : le moteur demande quatorze fonctionnalités optionnelles (horodatages,
  sous-groupes et leur contrôle de taille, demi-flottants, contrôle de coupure de profondeur, distances de
  coupe, mélange à double source, filtrage et mélange des flottants 32 bits, formats de textures de rang 1
  et 2, atomiques larges, rendu du format 11-11-10, premier indice d'instance indirect) et trois familles de
  compression (BC, ASTC, ETC2), chacune avec un repli (`nativeOrPolyfill`). **Aucune ne choisit un niveau.**
  Une seule agit sur les niveaux : sans horodatages, la mesure n'a pas d'indice GPU (tous les groupes
  restent à `max`) et la résolution dynamique ne s'adapte pas.
- **Limites** : le pool d'ombres tient compte de la liaison de stockage maximale de l'appareil.

### 3.2 Choix automatique au démarrage

Le préréglage par défaut est `auto`. Séquence :

1. Le monde lit le résultat gardé pour son adaptateur : clé `trillion3d.hardwareBenchmark` du stockage
   local de l'origine (mémoire de la page à défaut), un enregistrement avec version et adaptateur. La
   version courante est **3** ; une autre version, un autre adaptateur ou des indices qui ne sont pas des
   nombres positifs : résultat ignoré.
2. S'il existe, la première image est dessinée à ses niveaux ; rien n'est mesuré.
3. Sinon le monde **s'ouvre tout de suite avec chaque groupe à `balanced`** (`MEASURING_LEVEL`, « sûr sur
   toute machine »), mesure à côté des images (3 s au plus) et dessine ses niveaux à l'arrivée, comme tout
   changement de qualité : l'image n'attend jamais la mesure. Jamais sur une page cachée, dont les images
   ralenties fausseraient la mesure.
4. Cas limites : module `benchmark` éteint, résultat gardé lu sinon `max` partout ; mesure échouée ou
   arrêtée, `balanced` reste (« jamais `max` sur une supposition ») ; pas d'indice GPU, `max` partout.
5. Un préréglage nommé par la page ne lance aucune mesure.

La mesure s'exécute sur l'appareil que le monde utilise, une fois son travail terminé (un appareil propre
seulement si le monde n'en a pas), chaque passe soumise seule pour que les images voisines attendent une
passe au plus. Les mondes d'une page sur un même adaptateur partagent une mesure ; le dernier qui part
l'arrête.

**Contenu de la mesure** (`modules/benchmark`).

| Élément | Valeur |
|---|---|
| Tests processeur (worker) | `rayTriangle` (poids 1, 0,02561 s sur la machine d'indice 100) ; `fractal` (poids 1,5, 0,0286 s) |
| Tests graphiques | `aluNoise` (1 ; 1/4,601 s par milliard de pixels), `texture` (0,1 ; 1/7,447), `dependentTexture` (0,1 ; 1/3,847), `fill` (3 ; 1/25,463), `bandwidth` (1 ; 1/1,072), et deux tests de sommets de poids 0, `vertexAttributes` (1/1,537) et `vertexId` (1/1,767) |
| Taille | cibles carrées de 512 pixels, 200 000 primitives de base, 70 itérations, l'itération i demande (i/10 + 1) fois le travail |
| Travail demandé | 10 par défaut, entier de 1 à 1000 |
| Durée | 3000 ms au plus ; processeur 750 ms au plus ; sonde graphique à 15 % du travail dans le tiers du temps restant ; mesure dans le reste |
| Horloge grossière | le pas de l'horloge est le plus grand commun diviseur des écarts de timestamps ; le travail est multiplié par le pas en microsecondes (1000 au plus), puis borné pour tenir au moins trois itérations |
| Valeur robuste d'une série | premier tiers écarté, reste trié, moyenne d'une fenêtre élargie en dix pas depuis le milieu, gardée tant que son écart ne dépasse pas la moitié de la moyenne |
| Indice | 100 sur la machine d'indice ; moyenne des indices de tests pondérée par les poids |
| Multiplicateurs | `cpuMultiplier`, `gpuMultiplier`, 1 par défaut |

**De l'indice au niveau** (`benchmarkResult.ts`). Chaque groupe lit un indice (le GPU seul, ou le plus bas
des deux ; sans indice CPU, le GPU) et le compare à trois seuils : le niveau est le nombre de seuils que
l'indice atteint (0 à 3 : `smooth`, `balanced`, `fine`, `max`).

| Indice lu | Seuils des niveaux 1, 2, 3 | Groupes |
|---|---|---|
| min(CPU, GPU) | 18, 42, 105 | `viewDistance`, `shadows`, `effects` |
| GPU | 18, 42, 115 | `edgeSmoothing`, `indirectLight`, `imageEffects`, `textures`, `foliage` |

Provenance : ces seuils, les tests de la table précédente, leurs poids et la machine d'indice 100 viennent de la référence (l'app de référence, 10.0) ; l'indice 100 n'a aucun lien avec notre machine de référence (9.3). Seuls la mesure en 3 s sur toute horloge, le plafond à `max` et la garde sont du mainteneur.

Un indice sous 18 donne `smooth`, de 18 à moins de 42 `balanced`, de 42 à moins de 105 (ou 115) `fine`, au
moins 105 (ou 115) `max`.

### 3.3 Mesure à la demande

`world.quality.benchmark(options)` relance la mesure, la garde pour l'adaptateur, la dessine et passe le
préréglage à `auto`. Le module `benchmark` est actif par défaut ; éteint (`world.modules.set('benchmark',
false)`), il ne récupère aucun code, ne démarre aucun worker, et la demande est refusée par `MODULE_OFF`.
Un monde déjà ouvert en `auto` **ne relit pas** le résultat qu'une autre mesure vient de produire : manque
noté « à ajouter au moteur » dans `ecarts-moteur.md` (une relecture `world.quality.reread()` ou un événement
du magasin des résultats).

### 3.4 Adaptation en cours de jeu

**Les niveaux ne changent pas pendant le jeu.** Après l'ouverture, un niveau change par la page, l'éditeur,
ou l'arrivée d'un résultat de mesure. Il n'y a ni baisse ni remontée automatique de niveau, donc pas
d'hystérésis sur les niveaux. L'adaptation à la charge porte sur la résolution et sur la pression des pools.

**Fraction de résolution par défaut** (`displayResolutionFraction`). Le nombre de pixels calculés suit trois
points, en images 16:9 : un affichage de 720 de haut calcule 720, un de 2160 calcule 1080, un de 4320 calcule
1440 ; entre deux points, interpolation linéaire sur le nombre de pixels ; au-delà des extrêmes, le rapport du
palier. La fraction par axe est la racine carrée du rapport : 1 jusqu'à 720 de haut, environ 0,73 en
1920×1080, 0,5 en 3840×2160 et au-delà. L'image est reconstruite à l'affichage par l'anticrénelage
temporel, ou par interpolation cubique si la passe est éteinte.

**Garde à 30 images par seconde** (commit `8d7370ae9e`, 14 novembre ; classe 3, du mainteneur). Sans échelle demandée, l'échelle reste à
la fraction par défaut tant que les images tiennent 30 par seconde. En dessous, la garde baisse l'échelle par
seizièmes entiers de la fraction, le moins qui ramène la médiane des derniers temps GPU sous la cible de 30
images par seconde (son intervalle moins le travail de l'appareil à côté de l'image, avec un dixième de
marge), dès que la médiane la dépasse ; elle rend les seizièmes d'un coup quatre secondes après que le coût a
laissé un dixième de marge. Un pas recommence la fenêtre de jugement (cinq temps au moins). Elle ne
s'exerce jamais quand l'horloge du monde est la sienne (pas fixe, mode référence), ni sur une échelle que la
page nomme. Chaque pas relance l'historique des sondes d'écran (quelques images de grain).

**Résolution dynamique** (échelle `'auto'`, `{ min, max }` ou `quality.resolution.dynamic`) : le contrôleur
ajuste l'échelle d'après le temps GPU de l'image contre un budget.

> Provenance : la documentation de Trillion3D compare cette résolution dynamique à celle de la référence
> (l'app de référence) : elle dresse la liste de ses différences, donne la valeur de la référence pour le budget, 33,3 ms,
> que Trillion3D remplace par l'intervalle d'images, et dit que la fraction par défaut suit, comme le
> pourcentage d'écran de la référence, la résolution de l'affichage. **Classe 1** : le mécanisme (contrôleur
> sur le temps GPU de l'image, réglé par les onze réglages) et la fraction qui suit la résolution de
> l'affichage. **Classe 3** : le budget par défaut (intervalle du plafond d'images),
> le visé sur diviseurs du rafraîchissement, la garde à 30 images par seconde, le plancher de `'auto'`.
> **Classe 2** : les valeurs par défaut des dix autres réglages (historique 16, exposant 0,9, période 8,
> seuil 2 %, amortissement 0,9, marge 10 %…) et les trois paliers d'affichage, que rien ne rattache à
> l'app de référence ni ne dit réglés par le mainteneur : indices permis, à mesurer.

| Réglage (`world.dynamicResolution`) | Défaut | Borne |
|---|---|---|
| `dynamicResolutionFrameTimeBudgetMs` | 0 : intervalle du plafond d'images, ou le visé s'il est plus lent | ≥ 0 |
| `dynamicResolutionThrottlingMaxPercent` | 0 (aucun) | 0 à 100 |
| `dynamicResolutionHeadroomPercent` | 10 | 0 à 99 |
| `dynamicResolutionOverBudgetHeadroomPercent` | 0 | 0 à 99 |
| `dynamicResolutionHistorySize` | 16 temps GPU | 1 à 4096 |
| `dynamicResolutionFrameWeightExponent` | 0,9 par image en arrière | ≥ 0 |
| `dynamicResolutionChangePeriod` | 8 temps GPU entre deux changements | ≥ 0 |
| `dynamicResolutionIncreaseAmortization` | 0,9 : une hausse va aux neuf dixièmes | 0 à 1 |
| `dynamicResolutionChangePercentThreshold` | 2 % : en dessous, pas de mouvement sauf à une borne | 0 à 100 |
| `dynamicResolutionMaxOverBudgetFrames` | 2 images de suite au-dessus du budget, lu 2 au moins | ≥ 0 |
| `dynamicResolutionUseCpuTimeLogic` | non | booléen |

Mécanique : chaque temps GPU de l'historique propose `fraction × cible / temps` (racine carrée du rapport
pour l'échelle), pondéré par l'exposant, coupé après les images consécutives au-dessus du budget ; la
moyenne pondérée est proposée. La cible est le budget moins la marge. Un historique entièrement au-dessus du
budget est oublié et déplace l'échelle aussitôt. Plancher de `'auto'` : le plus petit de 0,5 et de la moitié
des pixels de la fraction par défaut (environ 0,39 en 2880×1800, 0,35 dès 3840×2160). Le **visé**
(`scaleAim`) : quand le plancher ne tient pas le rafraîchissement, il prend le meilleur diviseur entier du
rafraîchissement que le plancher tient, jamais sous 30 images par seconde (120 Hz : 60, 40 ou 30 ; 60 Hz : 30 ;
144 Hz : 36 au plus lent), commence les images à cet intervalle et monte l'échelle au plus qu'il permet. Il
ralentit dès que le coût du plancher dépasse sa cible, accélère seulement quand un dixième d'une cible plus
rapide reste libre : un coût qui oscille autour d'une cible ne le retourne qu'une fois. **L'échelle ne suit
jamais la caméra** : une vue immobile est dessinée à l'échelle du contrôleur, comme une vue qui bouge. Sans
horodatages GPU, l'échelle reste à la fraction par défaut.

**Cadence** (`framePace.ts`, `world.maxFrameRate`, infini par défaut). Le plafond dessine un nombre entier de rafraîchissements ; au-delà, le coût des images (le plus grand de leur temps GPU et CPU, 1 ms au moins, lu sur deux secondes sans le plus coûteux) les espace en rafraîchissements entiers. Un monde à jour à chaque rafraîchissement n'est jamais ralenti.

**Pression des pools.** Pour le pool de géométrie, le message du commit `5e3284d815` (6 novembre) dit que
la qualité sous pression du pool est celle de la référence (l'app de référence) : les demandes uniques lues en pourcentage
des pages du pool, l'échelle de l'erreur qui tombe de 3 % par mise à jour au-dessus de 85 % et monte de 1 %
après trente mises à jour sous 70 %. **Classe 1** : mécanisme et valeurs ; la table suivante les décrit, elle
ne les propose pas. Les lignes des ombres et du pool refusé (moitié des pages, moitié des octets) sont du
mainteneur (classe 3).

| Pool | Mécanisme | Valeurs |
|---|---|---|
| Géométrie | échelle de l'erreur d'écran du cut, qui divise le seuil de pixels | descente × 0,97 après 2 mises à jour au-dessus de 85 % (`streamingQualityMaxPoolPercent`) ; montée × 1,01 après 30 mises à jour sous 70 % (`streamingQualityMinPoolPercent`) ; plancher `streamingQualityMinScale` 0,3 (plage 0,1 à 1) |
| Ombres | pool refait à la moitié des pages, jusqu'à un huitième ; regrandi quand la place revient (`shadow-pool-regrown`) | biais global de résolution |
| Pool refusé par l'appareil | refait à la moitié des octets, jusqu'au plancher | `gpu-out-of-memory` |

### 3.5 Changement à chaud

- Une écriture ne recharge rien : le registre appelle les crochets du réglage dont la valeur résolue a
  changé, qui écrivent dans la session ouverte et invalident l'image. Les réglages sont relus à chaque image ;
  un changement ne refait que ce dont il a besoin (un programme, une taille de cible).
- Un ensemble d'ombres qui change garde l'ensemble en place pendant que les programmes du suivant se
  compilent hors de l'image, puis l'échange ; un changement dont les programmes sont déjà compilés s'échange
  aussitôt.
- Un changement d'enveloppe physique rouvre la session physique, le monde reporté.
- Quelques réglages sont décidés à l'ouverture (`atOpen`) : une écriture ultérieure est refusée par son nom, la
  valeur reste (la lecture de l'ombre par les surfaces translucides, par exemple, qu'aucun niveau n'écrit).
- Un monde rouvert (perte de l'appareil) reprend le résultat gardé.

