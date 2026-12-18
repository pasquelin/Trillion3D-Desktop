# Niveaux de rendu, réglages et budgets de Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait
> de l'app de référence : des noms, des valeurs par défaut, l'architecture de la lumière indirecte et
> des ombres (DEC-037). Ces points ne se reprennent pas. Relire Trillion3D et remettre
> cette étude à jour avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

> **Ce que le mainteneur a décidé (DEC-069, DEC-071).** L'app de référence est le minimum à dépasser : Trillion3D
> Desktop doit toujours tenir plus d'images par seconde que lui, pour une image plus belle. Rien de ce que
> Trillion3D tient de l'app de référence n'entre dans Trillion3D Desktop, ni par ses noms, ni par ses valeurs, ni par son
> architecture, ni par son code ; on ne copie pas, on s'inspire et on fait mieux. Pour les niveaux de rendu,
> seul **le mécanisme** et **les leçons du mainteneur** sont des notions : des niveaux nommés, des groupes
> réglables séparément, un choix automatique selon l'appareil. **Le nombre de niveaux, le découpage en
> groupes et les valeurs, que cette étude établit venir de l'app de référence, ne se reprennent pas** : le design choisit
> les siens (les noms des niveaux, eux, sont d'origine à établir : § 10.0 ; ils n'engagent pas Desktop de
> toute façon, DEC-060).

> **Trois classes, partout dans cette étude (décision du mainteneur du 2026-11-16).** Chaque élément de
> Trillion3D (nom, valeur, architecture, code) tombe dans une seule de ces classes, et l'étude dit laquelle.
> 1. **Établi repris de l'app de référence** : un commit, un commentaire ou un audit de Trillion3D le dit. Jamais repris
>    (DEC-071, T3D-10). Ce n'est pas un indice : la valeur native se mesure sans partir de celle-là.
> 2. **Origine à établir** : rien dans le source ne le dit. C'est un **indice permis**, un point de départ
>    possible, à mesurer avant tout usage (T3D-9). Cela ne se traite pas comme venu de l'app de référence.
> 3. **Du mainteneur** : il l'a mesuré, corrigé ou réglé lui-même. Une notion à peser (T3D-2).
>
> « Selon toute vraisemblance » n'est pas une classe : ou le source le dit (classe 1), ou il ne le dit pas
> (classe 2). **La table 10.0 de cette étude fait foi** pour l'origine des niveaux, des groupes, des
> ombres, des sondes, des reflets, de l'anticrénelage temporel, de la mesure du matériel, de la résolution
> dynamique et de la pression du pool ; les études de la géométrie et de la lumière y renvoient.

Étude de référence pour le chantier P3 (renderer) de Trillion3D Desktop. Source : le moteur Trillion3D
(`Trillion3D-Motor`, état du 16 novembre 2026, dernier commit lu `4fa3b9d2d8`) et son éditeur
(`Trillion3D-Editor`). Trillion3D est le projet du même mainteneur : ses noms sont cités tels quels pour la
correspondance à l'export ; ils n'engagent pas Trillion3D Desktop (DEC-060), et ceux qu'il tient de l'app de référence ne
se reprennent pas (§ 10.0). Le document décrit ce qui existe, sans proposer d'architecture. Les valeurs viennent du
code (`qualityLevels.ts` et les tables `*_PRESET_LEVELS`) et du schéma généré de l'éditeur
(`schema.json`, bloc `quality.levelWrites`), qui concordent. Quand la documentation du moteur
contredit le code, le code est retenu et l'écart est signalé en section 8.

Dans les tableaux de la section 2, la colonne `max` est la valeur par défaut du moteur : le niveau
`max` n'écrit rien, il laisse chaque réglage à son défaut.


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md) | 101 | 1. Ce qu'est un niveau de rendu dans Trillion3D … 1.4 À quoi s'applique un niveau |
| [02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md) | 368 | 2. La table complète … 2.11 Résolution |
| [03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md) | 166 | 3. Choix du niveau … 3.5 Changement à chaud |
| [04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md) | 115 | 4. Réglages individuels … 4.5 Schéma généré |
| [05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md) | 98 | 5. Budgets … 5.6 Mémoire des ombres |
| [10-01-10-propositions-pour-trillion3d-deskto.md](trillion3d-niveaux-de-rendu/10-01-10-propositions-pour-trillion3d-deskto.md) | 98 | 10. Propositions pour Trillion3D Desktop … 10.1 Propositions |

## 1. Ce qu'est un niveau de rendu dans Trillion3D
[01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md)
### 1.1 Le vocabulaire
[01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md)
### 1.2 Les huit groupes
[01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md)
### 1.3 Les autres choses qui tiennent lieu de niveau
[01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md)
### 1.4 À quoi s'applique un niveau
[01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md](trillion3d-niveaux-de-rendu/01-01-1-ce-qu-est-un-niveau-de-rendu-dans-tr.md)
## 2. La table complète
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.1 Distance d'affichage et géométrie (`viewDistance`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.2 Anticrénelage temporel (`edgeSmoothing`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.3 Ombres et brouillard volumétrique (`shadows`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.4 Lumière indirecte, sondes, cache de surface (`indirectLight`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.5 Textures et mémoire (`textures`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.6 Post-traitement (`imageEffects`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.7 Ciel, atmosphère, translucides, sous-surface (`effects`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.8 Végétation (`foliage`)
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.9 Particules
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.10 Physique
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
### 2.11 Résolution
[02-01-2-la-table-complete.md](trillion3d-niveaux-de-rendu/02-01-2-la-table-complete.md)
## 3. Choix du niveau
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
### 3.1 Détection de l'appareil
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
### 3.2 Choix automatique au démarrage
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
### 3.3 Mesure à la demande
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
### 3.4 Adaptation en cours de jeu
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
### 3.5 Changement à chaud
[03-01-3-choix-du-niveau.md](trillion3d-niveaux-de-rendu/03-01-3-choix-du-niveau.md)
## 4. Réglages individuels
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
### 4.1 Le registre à cinq sources
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
### 4.2 Validation et bornes
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
### 4.3 Exposition
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
### 4.4 Priorités entre niveau, projet, scène, utilisateur
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
### 4.5 Schéma généré
[04-01-4-reglages-individuels.md](trillion3d-niveaux-de-rendu/04-01-4-reglages-individuels.md)
## 5. Budgets
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.1 Principes
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.2 Budgets mémoire (`world.budget`)
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.3 Dépassement et refus
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.4 Budgets de temps et plafonds de travail
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.5 Budgets de la physique (`world.budget.physics`)
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
### 5.6 Mémoire des ombres
[05-01-5-budgets.md](trillion3d-niveaux-de-rendu/05-01-5-budgets.md)
## 6. Surface de pilotage

### 6.1 Actions de l'éditeur (`features/engine/actions.ts`)

Chaque action a un nom, un schéma d'entrée vérifié et un risque (`read` ou `edit`) ; elle se joue de la même
façon depuis l'interface, un agent ou un script.

| Action | Entrée | Effet |
|---|---|---|
| `engine.schema` | `family`, `search` (mots), `objects`, `compiler`, `diagnostics`, `collision`, `ragdoll`, `cineCamera` ; sans argument : vue d'ensemble | types, défauts, bornes, unités, sens ; bloc `quality` |
| `engine.getSettings` | aucune | réglages du projet, de la scène, et fusionnés |
| `engine.setSettings` | `scope` (`project` par défaut, ou `level`), `values` (par nom de champ, `null` rend le défaut) | vérifie chaque champ contre le schéma, écrit, applique à chaud aux mondes dessinés et au jeu ; répond `noEffect` pour un champ qu'un groupe à niveau nommé écrase ; refuse un champ d'une famille de module éteint |
| `engine.setQuality` | `scope`, `preset` (`auto` et les cinq), `groups` (groupe vers niveau ou `preset`), `resolution` (`mode`, `scale` de 0,33 à 1 ou `null`, `standard`, `dynamic`), `null` pour la résolution propre | écrit la qualité ; la résolution est fusionnée avec la courante |
| `engine.quality` | `levels` (booléen) | lit ce que le monde dessine : préréglage (`custom` si un groupe diffère), niveau de chaque groupe, résolution, `renderScale`, `renderSize`, affichage, mesure (`hardware`, `gpuIndex`, `cpuIndex`), et si demandé la table `levels()` |
| `engine.benchmark` | `scope`, `workScale` (entier de 1 à 1000, 10 par défaut) | mesure la machine sur le monde de la scène éditée, écrit `auto` à la portée voulue ; un document qui a un préréglage propre le garde |
| `engine.setPhysicsWorld` | `scope`, champs de `physicsWorld` (`simulationRange`, `step`, `restitutionThreshold`, `budget`) | borné par les bornes de la physique ; la gravité est refusée ici |
| `engine.debug`, `engine.metrics` | `stats`, `debug`, `view` | panneau de statistiques, profil d'image, vues diagnostiques, mesures vivantes |

Le panneau « Qualité du rendu » écrit par les mêmes actions et lit par `engine.quality` : ce qu'il fait, un
agent le peut.

### 6.2 API du moteur

`world.quality` : `preset` (lecture et écriture), `get(groupe)`, `set(groupe, niveau ou 'preset')`, `levels()`
(préréglages, valeur de chaque réglage par groupe et niveau, famille de chaque réglage, part de chaque mode
de résolution), `resolution`, `renderSize`, `hardware`, `benchmark(options)`. Autres : `world.renderScale`,
`world.maxFrameRate`, `world.dynamicResolution`, `world.budget` (`gpu`, `cpu`, `geometryPool`, `texturePool`,
`canvas`, `physics`, `split`, plafonds), `world.modules` (`set`, `clear`, `state`, `list`, `editor.set`,
`editor.clear`), et `world.<famille>`. Un monde sans écran (`headless()`) a les mêmes couches et les mêmes
refus.

### 6.3 Outils pour agents du moteur (kit LLM)

70 outils (`TRILLION3D_RUNTIME_TOOLS`) : `trillion3d_create_explorer`, `trillion3d_compile_asset`,
`trillion3d_set_memory_budgets` (`geometryPoolBytes`, `texturePoolBytes`, 64 Mio au moins),
`trillion3d_set_lod_error` (`pixelError`), `trillion3d_set_temporal_antialiasing` (`enabled`),
`trillion3d_set_dynamic_resolution` (les onze champs), un outil `trillion3d_set_<famille>` par famille,
`trillion3d_add_light`, `trillion3d_set_diagnostic`, `trillion3d_get_metrics`. **Le kit n'a aucun outil pour
choisir un préréglage ou un niveau de groupe, ni pour lancer la mesure** : ces gestes passent par
`world.quality` et les actions de l'éditeur. Aucune trace d'UTCP dans Trillion3D ; le pilotage passe par MCP
(paquet `trillion3d-mcp`, pont `bridge/`, `webmcp`).

## 7. Mesure et preuve

### 7.1 Comment le niveau est fixé pendant une mesure

Le banc Dawn (`bench/dawn/run.ts`) joue des scénarios déterministes. Le niveau est une entrée de la mesure :
`BENCH_QUALITY` épingle le préréglage (un nom, ou `auto`, qui lance la mesure du GPU dans Node) ;
`BENCH_QUALITY_GROUPS` donne des niveaux par groupe par-dessus ; chaque jeu imprime le niveau de chaque groupe
(`[bench] quality: … levels`), et le jeu de site imprime la ligne à coller pour rejouer au niveau d'un
navigateur. Un jeu fantôme exige `BENCH_QUALITY` (les deux jeux dessinent un même niveau). Le rapport
d'instruments (`trillion3d-stats/3`) dit à quoi le monde dessine : préréglage (`auto` ou `custom` compris),
mesure du GPU, niveau de chaque groupe, résolution demandée, taille et échelle de la dernière image.

**Scènes de l'audit** : `a-first-world`, `ten-thousand-objects` (10 000 objets), `long-district` (HLOD), `a-walk-down-the-bistro-street` (éclairage et post lourds), `a-walk-across-emerald-square` (10 millions de triangles). Scénario : `settle` 360 images non mesurées, `still` 240, `move` 480, `back` 240, `rest` 360. Métriques : temps GPU par image (médiane, p95, pire), CPU du moteur, intervalle p95 et p99, saccades, appels de dessin, triangles, passes, pipelines, mémoire GPU, tas JS, ramasse-miettes, cause de chaque image.

### 7.2 Non-régression

- À entrée, caméra, qualité et budgets identiques, image et performance égales ou meilleures que `develop`.
- Classe d'épreuve 1 (refactorisation, optimisation pure) : 0 pixel d'écart. Classe 2 (technique de rendu) :
  dans une borne dite d'une image de référence (erreur moyenne et au 99,9e centile, LDR-FLIP moyen), sans
  scintillement, traînée, trou ni perte de détail. Une épreuve exige un A/A stable (0 pixel) ; tolérance 4
  pixels d'A/A sur une capture fixe.
- Règle d'image de l'audit : un changement n'est gardé que si chaque capture de chaque scène est identique
  (0 pixel) ou SSIM ≥ 0,999.
- Enregistrements : entrée, caméra, qualité, machine, budget, DPR et commit dits ; jamais de temps CPU et GPU
  additionnés ; non mesuré vaut `null` ; avant et après entrelacés cinq fois au moins.
- Le jeu de site **refuse** de comparer des passes à niveaux différents (`SITE_PLAY_LEVELS` : ni médiane ni
  écart), signale **LEVELS UNREAD** pour un moteur sans qualité dans son rapport, et **REPLAY** quand la
  médiane ou le p95 de l'intervalle s'écarte de plus de 5 %.
- Images de vérité (`--truth`) : capture en mode référence, au préréglage `cinematic` et aux maxima de
  `truth/settings.ts`, 16 échantillons par pixel, échelle 1 ; mesure fantôme : référence à 64 échantillons,
  sans historique. Refus nommés : `REFERENCE_NOT_HELD`, `REFERENCE_SAMPLE_NOT_DRAWN`,
  `REFERENCE_SHADOWS_REDUCED`.

### 7.3 Chiffres publiés

Il n'existe pas de tableau « une scène, cinq niveaux, tous les temps GPU ». Les chiffres trouvés :

| Mesure | Valeur | Source |
|---|---|---|
| Fluidité par préréglage, `a-first-world`, Chrome (mesure antérieure) | `fine` 57,3 images/s ; `balanced` 66,8 ; `smooth` 99,8 | `AUDIT-PERF.md`, proposition P3 (non appliquée) |
| Référence de l'audit, niveau `fine`, échelle 0,5, affichage 4112×2294 ratio 2, M2 Max, 240 images de chauffe, mouvement | `a-first-world` GPU 21,07 ms, CPU moteur 6,02 ; `long-district` 40,75 et 15,18 ; `a-walk-down-the-bistro-street` 45,61 et 18,57 ; `a-walk-across-emerald-square` 55,27 et 24,17 ; `ten-thousand-objects` 20,32 et 13,23 | `AUDIT-PERF.md`, étape 1 (base `8b43efc6b3`, 5 novembre) |
| Mémoire GPU (cibles d'image) | `a-first-world` 2420 Mio (1141) ; `a-walk-across-emerald-square` 3456 Mio (1169) | idem |
| Plancher d'échelle en mouvement à 0,25 (P1, rétabli par le mainteneur) | `a-first-world` 56,7 à 70,6 images/s ; `long-district` 27,9 à 36,5 | idem |
| Échelle de rendu suivant le budget (Chrome, 120 Hz Retina) | `a-first-world` 45,0 à 56,0 images/s ; `long-district` 22,9 à 28,0 ; `floating-crates` 36,4 à 44,0 ; `a-map-of-what-the-engine-draws` 10,6 à 15,9 | commit `d68e29fa00` |
| Reflets : `medium` à `high` au niveau `balanced` | + 0,1 à 0,9 ms | commit `de21e23e0f` |
| Reflets `medium` au niveau `balanced`, `orbit-around-a-clockwork` | 0,62 ms | commit `80ea2bcf2f` |
| Coûts proposés, non appliqués | bloom à demi-échantillons 0,3 à 0,4 ms ; sondes d'écran moins nombreuses 1 à 2,5 ms sur 2,3 à 5,2 ; flou de mouvement éteint 0,47 ms en mouvement ; filtre doux d'ombre 2×2 environ 0,5 ms sur 1,2 à 1,5 | `AUDIT-PERF.md`, P4 à P8 |
| Durée de la mesure du GPU | 3 s au plus ; avant correction, première visite sans image pendant 21 à 29 s | commits `4c3d764889`, `5fa5181315` |

## 8. Histoire des réglages

Dates 2026. Premier commit du dépôt le 12 septembre ; la table de qualité arrive le 6 octobre (`8cee1c7701`,
avec les ombres virtuelles).

| Date | Changement | Pourquoi |
|---|---|---|
| 28 oct. | La qualité est décidée avant la première image (`d29b69b7e4`) ; la mesure se lance avant l'ouverture de la première session, gardée pour la page | un monde ne baisse plus ses réglages en route ; deux mondes d'une même vue doivent donner une image |
| 30 oct. et 1er nov. | `shadowResolutionLodBiasLocal` à -1 dès `balanced` ; `shadowResolutionLodBiasDirectional` à -1,5 pour `fine` | plus fins que la rangée d'origine (1, 0, 0 ; 0) : les ombres de spots et d'arêtes basses marchaient en texels |
| 31 oct. | Niveau de reflets `medium`, que `balanced` prend (`80ea2bcf2f`) | `balanced` ne donnait aucun reflet : les métaux ne montraient que la lumière rugueuse des sondes, terne et granuleuse |
| 31 oct. | `balanced` passe à `high` (`de21e23e0f`) ; `medium` reste disponible | ce qui sort de l'écran (un pont sur l'eau) n'était pas reflété ; coût mesuré 0,1 à 0,9 ms |
| 2 nov. | L'échelle de rendu suit le budget par défaut (`d68e29fa00`) | à 3840×2160 la fraction par défaut valait déjà 0,5, le plancher de `'auto'` : rien à baisser ; gains jusqu'à + 24 % d'images/s |
| 3 nov. | L'échelle ne suit plus la caméra (`edb4bf62cc`) ; absente, elle est la fraction par défaut, fixe | une caméra qui s'arrêtait rendait l'image plus sombre d'un coup puis granuleuse : chaque bascule redimensionnait les cibles et les sondes d'écran jetaient leur historique |
| 3 nov. | `standard` : une page sans échelle se lit comme la résolution propre du moteur (`479876013c`) | le panneau montrait Native 100 % alors qu'il dessinait à 50 % |
| 9 nov. | Chaque mode de résolution est dessiné à sa part propre, `turbo` au tiers, borne de page 1/3 (`b59b99182a`) | modes jusque-là mal tenus |
| 11 nov. | Le groupe `foliage` : densité 0, 0,4, 0,8 sous `max` (`50653f063e`) | huitième groupe, lu par la mesure avec ses seuils GPU 18, 42, 115 |
| 13 nov. | `hardware` est rendu en copie (`14ef51bbef`) | une copie superficielle livrait au lecteur les tableaux du résultat gardé : un script qui écrivait `hardware.groups.shadows` changeait le niveau dessiné |
| 14 nov. | Garde à 30 images par seconde (`8d7370ae9e`) | la fraction par défaut fixe ne tenait pas 30 images/s sur les scènes lourdes |
| 15 nov. | La mesure devient un module actif par défaut (`c4362b94da`) | un hôte peut ne jamais mesurer la machine ; `auto` lit alors le résultat gardé ou `max` |
| 16 nov. | La mesure tient en 3 s sur toute horloge (`5fa5181315`) | l'horloge de 100 µs de Chrome avait poussé le travail à 660 : la mesure durait 20 s en tenant chaque image du monde |
| 16 nov. | `auto` sans résultat gardé ouvre à `balanced`, mesure à côté et bascule à l'arrivée (`4c3d764889`) | la première visite ne montrait rien pendant 21 à 29 s |

**Pièges rencontrés.**

1. **Réglage sans effet.** Un réglage écrit à la main sur un groupe à niveau nommé est réécrit par le niveau
   (`noEffect`, 4.4).
2. **Combinaison à vide.** Au niveau `smooth` : rebond coupé, sondes d'écran éteintes, occlusion ambiante à 0,
   `shadowQuality` à 0. Rien d'autre que la lumière directe. L'aide de l'éditeur promet des « ombres courtes ».
3. **Niveau trop coûteux par défaut.** `max` est le défaut de tous les réglages : un monde sans mesure possible
   (module éteint, pas d'horodatages) se dessine à `max` partout. C'est pourquoi `auto` ouvre à `balanced`
   quand une mesure est en cours, et à `max` seulement quand aucune ne peut tourner.
4. **Mesure faussée.** Une page cachée ralentit les images : la mesure attend que la page soit visible ; une
   horloge de 100 µs exige un travail multiplié par le pas, d'où les 20 s corrigées en 3 s.
5. **Monde ouvert et nouvelle mesure.** Il ne relit pas le résultat (`ecarts-moteur.md`).
6. **Dérive de la documentation.** `docs/sdk/lights/sky-module.md` intitule « Group settings at `max` » une
   liste qui est celle de `cinematic` (distance de vue 10, résolution d'ombre 4096, 4 rayons, `lutSize` 64…)
   et dit « textures : aucun réglage câblé » alors que le groupe en écrit deux. Le code est juste : `max`
   n'écrit rien. L'éditeur dit « sept groupes » et décrit un `smooth` aux « ombres courtes ».
7. **Réglages rangés ailleurs que leur sujet.** `lightShafts` (ciel) est dans `imageEffects`,
   `volumetricFogQuality` dans `shadows`, `skyLightIntensityScale` dans `indirectLight`, `skyQuality` sur
   trois groupes.
8. **Niveaux de test seulement.** Le banc de la mécanique écrit des erreurs géométriques (8, 4, 1) que la
   production n'écrit pas.

**Réglages jamais écrits ou revenus.** `medium` des reflets (existe, aucun préréglage ne le prend) ;
`pixelError` ; la lecture des ombres par les translucides ; les réglages de nuages ; la résolution dynamique :
« aucun niveau ne les écrit ». Les groupes « ombrage » et « paysage » de l'échelle d'origine n'ont pas de
groupe ici (`benchmarkResult.ts`). La proposition d'un plancher d'échelle à 0,25 en mouvement a été
revenue par le mainteneur (`81e86aec39`).

## 9. Web ou natif

### 9.1 Ce qui tient aux limites du web

- **Horloge grossière** : les timestamps sont arrondis à 100 µs ; la mesure détecte le pas et en tient compte.
- **Mémoire GPU non lisible** : le moteur ne la lit pas ; il suppose 2007 Mio et des planchers.
- **Une seule API** (WebGPU) ; quatorze fonctionnalités optionnelles avec replis.
- **Rafraîchissement inconnu** : le visé et la cadence le déduisent par mesure (diviseurs entiers).
- **Stockage** de la mesure dans le stockage local de la page, repli en mémoire.
- **Threads** : un worker pour le processeur ; la physique n'a plus d'un thread que sur une page isolée entre
  origines.

### 9.2 Ce qui se transpose, et comment

**Rien ne se transpose tel quel (T3D-9, DEC-071).** Trillion3D est la cible de l'export web, pas un modèle ;
et Trillion3D Desktop doit viser bien plus haut qu'un plancher de 30 images par seconde (DEC-069 : toujours
plus d'images par seconde que l'app de référence, pour une image plus belle). Ce qui suit se classe selon les trois
classes de l'en-tête.

- **Notions du mainteneur (classe 3), lisibles pour peser** : le registre à cinq sources ; la validation par
  type et bornes ; le schéma généré ; le principe du choix automatique selon l'appareil (mesurer, garder le
  résultat, ouvrir sans attendre à un niveau sûr), sans sa forme par indices pondérés et seuils, qui est celle
  d'une mesure reprise de l'app de référence (classe 1, ci-dessous) ; le visé sur diviseurs du rafraîchissement ; les
  refus nommés ; « plus grossier, jamais refusé » ; les actions de lecture et d'écriture ; la preuve par niveau
  épinglé ; la garde de cadence (réglage du mainteneur pour une page web, § 8 : sa valeur de 30 images par
  seconde est celle d'un portable, elle ne dit rien du natif).
- **Établi repris de l'app de référence (classe 1), qui ne se reprend ni en forme ni en valeur** : l'échelle à cinq rangs
  et la rangée de chaque niveau, le découpage en huit groupes, les valeurs de `QUALITY_LEVELS` (§ 2 : chaque
  note de table le dit), la mesure du matériel (tests, poids, machine d'indice 100, seuils 18, 42, 105 ou
  115), les niveaux de l'anticrénelage temporel, le mécanisme de la résolution dynamique et sa fraction par
  défaut, la pression du pool de géométrie (× 0,97, × 1,01, 70 % et 85 %), les parts d'effets par niveau.
  Ce n'est pas un indice : la valeur native se mesure sans partir de celles-là.
- **Origine à établir (classe 2), indices permis** : les cinq étiquettes de niveau (le design a les siens de
  toute façon), les étiquettes des niveaux de sondes, de reflets et d'anticrénelage, les paliers de la
  fraction par défaut et les défauts de dix des onze réglages de la résolution dynamique, le brouillard
  volumétrique par niveau. Point de départ possible seulement après mesure sur la machine de référence.

### 9.3 À ajouter pour un ordinateur natif

Ces points ne sont pas dans Trillion3D ; ils sont déduits de ses manques.

- **GPU puissants** : aucun niveau au-dessus de `cinematic` ; la mesure plafonne à `max` (indice 105 ou 115,
  calibré sur la machine d'indice 100) et ne donne jamais `cinematic` ; un GPU de bureau haut de gamme est
  classé `max` comme un GPU moderne de milieu de gamme. Les budgets par défaut (512 Mio de géométrie, 512 Mio de
  textures, 2007 Mio, canvas 3840 × 2160) sont d'un portable.
- **Écrans à haute fréquence** : le visé couvre jusqu'à 165 Hz et ne descend jamais sous 30 images par
  seconde ; pas de cible par défaut à 120 ou 240 Hz ; pas de fréquence variable. Un plancher de 30 images par
  seconde est très loin de ce que vise DEC-069 : pour Desktop, c'est une limite de page web, pas une cible.
- **Plusieurs API graphiques** : les niveaux écrivent des réglages indépendants de l'API, mais certaines
  valeurs dépendent de l'appareil (liaison de stockage de 512 Mio pour 8192 pages d'ombre, formats de texture,
  atomiques larges, horodatages). Pas de table de capacités ni d'indice de mesure par API.
- **Mesure** : l'indice 100 est celui d'une machine de la mesure, sans lien avec le M2 Max de Trillion3D Desktop : les
  seuils sont à recalibrer.
- **Mémoire unifiée, VRAM, bande passante** : aucun budget n'en dépend.

## 10. Propositions pour Trillion3D Desktop
[10-01-10-propositions-pour-trillion3d-deskto.md](trillion3d-niveaux-de-rendu/10-01-10-propositions-pour-trillion3d-deskto.md)
### 10.0 Ce qui vient de l'app de référence : ne se reprend pas (T3D-10)
[10-01-10-propositions-pour-trillion3d-deskto.md](trillion3d-niveaux-de-rendu/10-01-10-propositions-pour-trillion3d-deskto.md)
### 10.1 Propositions
[10-01-10-propositions-pour-trillion3d-deskto.md](trillion3d-niveaux-de-rendu/10-01-10-propositions-pour-trillion3d-deskto.md)
## 11. Limites de l'étude et sources lues

### 11.1 Limites

- **Non lu : l'application des réglages dans les passes de rendu** (WGSL et passes). Seuls les tables de
  valeurs, le registre et la mesure l'ont été ; l'effet de chaque réglage sur le coût n'est pas vérifié
  `[à vérifier]`.
- **Pas de table de coûts par niveau** : les seuls chiffres sont ceux de 7.3 `[à vérifier]` pour toute estimation.
- **Menu de qualité du jeu exporté** : non trouvé dans `runtime/` ; l'absence d'une préférence de joueur est
  une lecture partielle `[à vérifier]`.
- **UTCP** : aucune occurrence trouvée par recherche de mots `[à vérifier]`.
- **Seuils chiffrés de non-régression du banc** (hors règles d'image et rejeu de 5 %) : non trouvés dans
  `bench/core/` `[à vérifier]`.
- **Historique git** : seuls les commits qui touchent la table, la mesure et l'échelle ont été lus ; le dépôt
  a des commits de sauvegarde qui peuvent cacher des changements intermédiaires.
- **Site** (`Trillion3D-Site`) et pages d'exemples (`choose-your-quality`) : non lus.
- **Cohérence** : table du code et schéma de l'éditeur concordent ; les textes de documentation dérivent
  (section 8, point 6).
- **Source tierce** : les commentaires du code citent les rangées d'un autre moteur (l'app de référence) ; cette étude
  n'écrit aucun nom interne de ce moteur. Ce qu'elle en tire est dans § 10.0, qui range chaque élément dans
  une des trois classes ; restent de classe 2 (origine à établir) les étiquettes de niveau, le brouillard
  volumétrique par niveau, les paliers de la fraction de résolution et dix défauts de la résolution dynamique.
- **Pas de journal des difficultés au sens de T3D-4** : l'étude n'a que l'« histoire des réglages » (§ 8), qui
  dit ce qui a changé et pourquoi, et quelques pièges ; aucun tableau symptôme, cause, correction, essais
  abandonnés n'en a été tiré, et il n'en a pas été fabriqué.

### 11.2 Sources lues

Moteur, `Trillion3D-Motor/packages/sdk-core/src` :

- `runtime/qualityLevels.ts`, `qualityNames.ts`, `renderSettings.ts` : table des niveaux, noms, modes de résolution, registre à cinq sources.
- `runtime/settingFamilies.ts`, `contracts/settingRules.ts` : 53 familles et leur groupe, types, plages, refus.
- `contracts/cutOptions.ts`, `shadowOptions.ts`, `shadowMapOptions.ts`, `volumetricFogOptions.ts`, `reflectionLevels.ts` : niveaux de distance, d'ombres, de brouillard, de reflets.
- `contracts/bloomRules.ts`, `gaussianBlurRules.ts`, `motionBlurOptions.ts`, `depthOfFieldRules.ts`, `filmOptions.ts`, `ambientOcclusionOptions.ts`, `colorGradingOptions.ts` : niveaux des effets d'image.
- `contracts/subsurfaceScatteringOptions.ts`, `translucencyGiOptions.ts`, `translucencyVolumeOptions.ts`, `textureFilteringOptions.ts`, `foliageOptions.ts`, `poolBudgets.ts` : niveaux et budgets restants.
- `bounce/screenProbeLevels.ts`, `modules/sky/qualityPresets.ts` : sondes d'écran, cache de surface, ciel.
- `modules/benchmark/benchmarkResult.ts`, `hardwareBenchmark.ts`, `benchmarkSeries.ts`, `benchmarkProcessor.ts` : seuils, tests, indices, version 3.
- `llm/runtimeToolsSchema.ts` : outils pour agents.

Moteur, `Trillion3D-Motor/packages/sdk-browser/src` :

- `session/world/quality.ts`, `qualityHardware.ts`, `settings.ts`, `switches.ts`, `budget.ts` : `world.quality`, `auto`, registre du monde, budgets.
- `session/world/quality.test.ts`, `quality.fixture.ts`, `qualityGroups.test.ts` : tests de la mécanique.
- `modules/benchmark/hardwareBenchmark.ts`, `benchmarkSource.ts` : exécution et stockage de la mesure.
- `post/taa/levels.ts`, `geometry/residency/poolPressure.ts`, `frame/scale/displayResolutionFraction.ts` : anticrénelage, pression de pool, fraction par défaut.
- `gpu/core/gpuCaps.ts`, `textureFormatsTier.ts` : fonctionnalités de l'appareil.
- `modules/particles/gpu/qualityShare.ts`, `modules/stats/drawnQuality.ts`, `modules/stats/panel/qualityRows.ts` : particules, rapport de qualité.
- `session/memory/memoryBudget.ts`, `shadowBudgetBytes.ts` : budget GPU par défaut, part des ombres.

Moteur, documentation et banc :

- `AGENTS.md`, `CONTRIBUTING.md` : règles (aucune perte d'image, budgets fixes, preuves).
- `docs/sdk/memory-budgets.md`, `docs/RESIDENCY.md`, `docs/shadows/memory.md` : budgets et mémoire insuffisante.
- `docs/sdk/canvas-camera-and-teardown/render-scale-and-frame-rate.md`, `docs/engine/temporal-antialiasing.md` : échelle, résolution dynamique, cadence.
- `docs/sdk/lights/sky-module.md`, `docs/sdk/modules.md`, `docs/PHYSICS.md`, `docs/AUDIT-PERF.md`, `docs/TESTS.md` : préréglages, mesure, modules, physique, chiffres publiés.
- `docs/sdk/canvas-camera-and-teardown/texture-filtering-settings.md`, `ambient-occlusion.md`, `particles-emitters-spawning-with-the-worlds-frames.md`, `instanced-meshes.md`, `docs/sdk/terrain.md` : niveaux des textures, de l'occlusion, des particules, du feuillage.
- `bench/runner/README.md`, `bench/dawn/report/profiles.ts`, `bench/core/baseline.ts` : banc, profils, lignes de base.
- Historique git en lecture seule : `4c3d764889`, `5fa5181315`, `d68e29fa00`, `edb4bf62cc`, `8d7370ae9e`, `b59b99182a`, `479876013c`, `d29b69b7e4`, `80ea2bcf2f`, `de21e23e0f`, `50653f063e`, `14ef51bbef`.

Éditeur, `Trillion3D-Editor` :

- `public/engine/schema.json`, `scripts/engine-schema.ts` : schéma généré et son générateur.
- `src/engine/engineSettings.ts`, `src/model/level.ts`, `src/runtime/gameSettings.ts` : fusion, application en quatre phases, structure persistée.
- `src/features/engine/actions.ts`, `quality.ts` : actions de réglages et de qualité.
- `src/features/quality/QualityPanel.tsx`, `QualityResolutionSection.tsx`, `useLiveQuality.ts`, `src/features/settings/Engine/QualitySettings.tsx`, `gates/settingFacts.ts` : panneau, fenêtre de réglages, `noEffect`.
- `src/i18n/fr/panels.json` : noms et aides des niveaux, groupes et modes.
- `docs/fr/audit-performances.md`, `ecarts-moteur.md`, `audit-parite.md` : performances de l'éditeur, relecture de la mesure, parité de la qualité.
