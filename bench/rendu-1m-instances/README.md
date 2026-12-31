# Banc : rendu-1m-instances

| | |
|---|---|
| **Critères couverts** | C-S1 |
| **Chantier d'introduction** | P3, lot `rendu-L2` (spec 346) |
| **Commande** | voir « Lancer » |
| **Sortie** | `bench/resultats/P3/rendu-1m-instances.json` |
| **Durée** | 25 minutes estimées, jamais mesurées : compilation, puis 21 lancements d'environ 45 secondes |

- Spec : [Rendu de la scène](../../docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/009-plan-de-tests-et-de-mesures.md), ligne C-S1.
- État : écrit, compilé par GitHub, essai court passé. Mesure complète à faire, sur un Mac au repos.

## Lancer

Depuis la racine du dépôt, avec `slangc` et les outils de Metal :

```sh
cargo run -p t3dd_cli -- shader_build run --args '{"profile":"dev"}'
eval "$(cargo xtask call dev.test_shaders.generate --result-text shell_exports)"
cargo run --locked --manifest-path bench/rendu-1m-instances/Cargo.toml --target-dir target/bench/rendu-1m-instances -- [--trial] [--output <fichier>]
```

La première ligne écrit les shaders dans `target/t3dd-shaders/dev`. Le paquet « dev »
porte la clé de développement de la machine, et le même code que celui de livraison. La deuxième ligne donne
cette clé au moteur. Sans l'une ou l'autre, le banc s'arrête avant de compiler.

### Mesure courte d'une scène simple

Cette commande mesure des scènes de 1 000 instances au plus, en 21 lancements d'environ 8 secondes. Elle
donne le temps de carte de chaque passe d'une petite scène dont chaque image est redessinée. Son résultat
n'est pas la ligne de base du banc : garde-le hors de `bench/resultats`. Lance d'abord les deux premières
lignes ci-dessus.

```sh
T3DD_RENDU_1M_OBJECTS=1000 T3DD_RENDU_1M_WARMUP_MS=1000 T3DD_RENDU_1M_MEASURE_MS=5000 \
  cargo run --locked --manifest-path bench/rendu-1m-instances/Cargo.toml --target-dir target/bench/rendu-1m-instances -- --output target/bench/rendu-1m-instances/scene-simple.json
```

Lis `cases.largest.together.passes_ns` : les passes `render_spread_meshlets`, `render_write_groups` et
`render_sort_groups` sont celles que le lot `rendu-L2` a ajoutées.

## Ce que le banc mesure

Le banc mesure les images par seconde d'une scène figée d'un million d'instances. Il mesure aussi
le temps processeur de chaque image et son temps de carte par passe, selon le nombre d'instances
et de vues. Il dit enfin ce que rapportent le cône de faces arrière et le test de la taille des paquets.

Le programme mesuré est un vrai jeu : la façade du moteur, son profil livré, ses modules. Son
image va dans une sortie sans fenêtre, celle de l'exemple `p3-premiere-scene`.

Il ne mesure pas :

- l'image montrée dans une fenêtre : la cadence de l'écran cacherait celle de la carte ;
- les instances qui bougent : d'autres bancs du plan le font ;
- la tête de l'image, qui applique les changements de la scène : la scène est figée. Le temps
  processeur additionne le plan, l'enregistrement et l'assemblage du graphe.

## Scène

- Un carré d'instances sur le sol, à 3 m l'une de l'autre, sans aucun tirage au hasard.
- 10 000 maillages de 1 m de haut au plus selon leur forme, faits par le générateur `varied`, graines 0 à 9 999. Le banc les
  enregistre par leur nom, comme `render.mesh.create`. L'instance de rang n prend le maillage n modulo 10 000.
- Les caméras sont au milieu d'un bord, à 30 m de haut, penchées de 0,17 radian.
- La première vue regarde le carré en face. Les autres se répartissent sur un tour.
- Projection par défaut du moteur, image de 2560 × 1440 pixels.

| Cas | Instances | Vues | Ce qui change |
|-----|----------:|-----:|---------------|
| `largest` | 1 000 000 | 1 | la ligne de base |
| `tenth` | 100 000 | 1 | |
| `hundredth` | 10 000 | 1 | |
| `thousandth` | 1 000 | 1 | |
| `thousandth_several_views` | 1 000 | 8 | chaque vue a toute la taille de l'image |
| `largest_without_cone` | 1 000 000 | 1 | `render.cull.backface_cone` à faux |
| `largest_without_size_test` | 1 000 000 | 1 | `render.cull.small_meshlets` à faux |

Une vue immobile ne se dessine plus. Le banc pose donc un point d'accroche sans passe, qui ne dit
pas qu'il se repose : chaque image dessine tout.

## Protocole

- Build : profil `release` du moteur, au niveau de processeur de la machine.
- Machine : au repos, relevée avant et après chaque lancement par `bench-runner`.
- Échauffement : le banc attend l'image qui tient toute la scène, puis 5 secondes.
- Mesure : 20 secondes, sans aucun travail du module du banc.
- Répétitions : 3 tours. Chaque tour lance tous les cas une fois, dans un ordre tiré.
- Le banc échoue si une image échoue, ou si un paquet manque de place.
- La sortie garde un nombre borné d'images en vol, comme une fenêtre : la carte donne donc la cadence.
- Une image perdue revient tout de suite sans rien dessiner. Le banc ne la compte pas, et dit leur nombre.

## Réglages

Le moteur tourne avec ses valeurs par défaut, sauf celles-ci :

| Réglage | Valeur du banc | Défaut | Pourquoi |
|---------|----------------|--------|----------|
| `gpu.headless` | `offscreen` | `none` dans un jeu livré | le banc n'ouvre aucune fenêtre |
| `shader.package.dir` | `target/t3dd-shaders/dev` | vide | les shaders du dépôt |
| `render.cull.backface_cone`, `render.cull.small_meshlets` | selon le cas | vrai | chaque cas a son projet, ouvert comme dossier de travail : un jeu livré ne prend ni projet ni réglage d'auteur de sa ligne de commande |

Réglages du banc :

| Variable | Défaut | Bornes | Sens |
|----------|--------|--------|------|
| `T3DD_RENDU_1M_OBJECTS` | 1000000 (essai : 10000) | 1000 au moins | instances de la plus grande scène |
| `T3DD_RENDU_1M_MESHES` | 10000 | 1 à 100000 | maillages, au plus un par instance |
| `T3DD_RENDU_1M_VIEWS` | 8 | 1 à 64 | vues du cas à plusieurs vues |
| `T3DD_RENDU_1M_WIDTH` | 2560 | 1 à 8192 | largeur de l'image, en pixels |
| `T3DD_RENDU_1M_HEIGHT` | 1440 | 1 à 8192 | hauteur de l'image, en pixels |
| `T3DD_RENDU_1M_WARMUP_MS` | 5000 (essai : 500) | 0 au moins | échauffement |
| `T3DD_RENDU_1M_MEASURE_MS` | 20000 (essai : 2000) | 1 à 120000 | durée comptée |
| `T3DD_RENDU_1M_WAIT_LIMIT_MS` | 600000 | 1 au moins | attente la plus longue de la scène entière |
| `T3DD_RENDU_1M_RUNS` | 3 (essai : 1) | 1 au moins | tours |
| `T3DD_RENDU_1M_SEED` | 20261224 | tout entier | graine de l'ordre des lancements |
| `T3DD_RENDU_1M_FPS_LEAST` | 60 | 1 au moins | seuil d'images par seconde |
| `T3DD_RENDU_1M_FPS_TARGET` | 120 | 1 au moins | cible d'images par seconde |
| `T3DD_RENDU_1M_CPU_MOST_US` | 50 | 1 au moins | processeur d'une image, sans ses vues, en microsecondes |
| `T3DD_RENDU_1M_CPU_MOST_US_PER_VIEW` | 5 | 0 au moins | ce qu'ajoute chaque vue, en microsecondes |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `fps_mean` | images dessinées par seconde | intervalles comptés, divisés par leur durée totale |
| `fps_low_1_percent` | images par seconde | moyenne du centième des intervalles les plus longs, en images par seconde |
| `interval_ns` | nanosecondes | temps entre deux images revenues : médiane et 99ᵉ centile |
| `interval_deviation_ns` | nanosecondes | écart-type de ce temps |
| `images_lost` | nombre | images perdues pendant la mesure ; elles n'entrent dans aucun autre chiffre |
| `cpu_ns` | nanosecondes | plan, enregistrement et assemblage d'une image : médiane et 99ᵉ centile |
| `cpu_images` | nombre | images dont le graphe a gardé le temps processeur : les dernières de la mesure |
| `card.card_ns` | nanosecondes | temps de la carte d'une image entière, sur sa file principale : médiane et 99ᵉ centile |
| `card.passes_ns` | nanosecondes | le même temps, pour chaque passe par son nom ; vide pour une passe que la carte n'a pas datée à part |
| `card.images` | nombre | images dont la carte a gardé le temps : les dernières de la mesure (`gpu.timing.history_images`) |
| `card.card_why` | texte | pourquoi la carte ne donne aucun temps, à la place des trois autres |
| `whole_after_ms` | millisecondes | du départ du module à la première image qui tient toute la scène |
| `graph_compile_ns` | nanosecondes | durée de la dernière compilation du graphe de la scène, en fond ; la forme d'une fenêtre, d'une seule passe, est plus petite |
| `counts` | nombre | ce que la carte a compté à la dernière image de chaque vue |

## Format du résultat

Le résultat suit `bench/resultats/README.md`. Chaque cas donne ses réglages, ses lancements, leur
médiane et leur pire valeur. Le champ `verdict` applique les seuils.

## Seuils, écrits avant la mesure

| Métrique | Seuil | Source |
|----------|-------|--------|
| `fps_mean` de `largest`, à chaque lancement | 60 au moins, cible 120 | C-S1 |
| `cpu_ns` médian de `largest` et de `thousandth`, à chaque lancement | 55 µs au plus : 50 par image et 5 par vue | C-S1 |
| `cpu_ns` médian à 8 vues, à chaque lancement | 90 µs au plus | C-S1 |
| `largest` contre le même cas sans un test | la règle du bruit (DEC-103, DEC-130) dit si le test reste par défaut | spec du rendu, §3.10 |

## Pièges connus

- Une seconde application qui dessine prend du temps de carte, et la charge du processeur ne le dit pas.
- La limitation thermique : 21 lancements de suite chauffent la machine. L'ordre tiré la répartit.
