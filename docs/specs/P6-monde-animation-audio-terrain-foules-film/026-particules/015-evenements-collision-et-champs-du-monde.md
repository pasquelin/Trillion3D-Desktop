# Particules — 3.22 à 3.27 Événements, retours, collision, champs du monde, éclats, météo proche (partie 4/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.22 Les événements sur la carte

EX-14 : messages typés, ordonnés, bornés, consommés sans rappel, aussi sur la carte. EX-22 : jamais
événements × particules. Chez Unreal, les événements n'existent que sur le processeur, et un gestionnaire
« chaque particule » exécute son script sur toutes les vivantes pour chaque événement, sans limite par
défaut (CL-9, PTC-F14).

**Un événement** fait 16 octets :

| Champ | Taille | Sens |
|-------|--------|------|
| genre | 2 | indice de l'événement déclaré dans l'effet |
| émetteur source | 2 | indice dans l'effet |
| indice de naissance de la source | 4 | identité stable de la particule |
| position relative à l'ancre | 6 | 3 × `f16` |
| charge | 2 | une valeur `f16` ou `u16` déclarée (vitesse d'impact, matière touchée) |

**Écriture.** Un module `on_death`, `on_collision`, `on_threshold` ou `on_age` pose un bit dans le masque
d'événements de la tranche, pendant `effects_update`. La compaction des événements suit la même règle que
celle des particules (§3.17) : somme préfixe par tranche, écriture en ordre de naissance. **Aucun
atomique d'ordre.** Chaque émetteur source a une liste de capacité déclarée
(`events.capacity`, défaut `effects.events.default_capacity` = 1 024 par pas) ; au-delà, l'événement est
**compté et perdu** (`dropped_events`, événement `effects.events_dropped` une fois par seconde).

**Consommation, par événement et jamais par particule.**

| Gestionnaire | Coût | Ce qu'il fait |
|--------------|------|---------------|
| naissance d'enfants (`on_event_spawn`) | `O(événements × enfants par événement)` | une somme préfixe des enfants donne les rangs ; `effects_spawn` les fait naître au pas courant, à la position de l'événement, graine `child_key(graine, indice de la source)` |
| action sur la particule concernée | `O(événements)` | l'événement porte l'indice de naissance ; la place se retrouve par la table « naissance → place » de l'instance, tenue seulement si un gestionnaire de ce genre existe (4 octets par place, compté dans le rapport de compilation) |
| vers le jeu | `O(événements copiés)` | §3.23 |
| vers le son | `O(événements retenus)` | §3.23 |

**Ordre dans le pas** (T-EFX-1) : naissance, simulation, événements, dessin. Les enfants nés d'un
événement du pas `s` naissent au pas `s` (même image), après la compaction des parents ; ils ne sont pas
simulés à ce pas (leur premier pas est le suivant), comme une naissance au milieu d'un pas.

**Profondeur.** Une chaîne d'événements (un enfant qui fait naître un petit-enfant) est bornée par
`effects.events.max_depth` (4) ; une chaîne sans borne est refusée à la validation (`effects.event_cycle`).

### 3.22 bis Un exemple : une fusée qui explose

Effet `rocket` à trois émetteurs : `trail` (fumée le long du chemin, `distance_rate`), `body` (une
particule, durée de vie 2 s, `on_death` → `explode`), `burst` (`on_event_spawn` sur `explode`, 400
enfants, `light`).

| Pas | Ce qui se passe sur la carte | Lancements |
|-----|------------------------------|------------|
| `s` | `body` meurt : son bit de mort et son bit d'événement sont posés pendant `effects_update` ; la compaction écrit l'événement `explode` (position, indice de naissance) dans la liste de `body` | ceux du pas, aucun de plus |
| `s` | `effects_events` lit la liste : 1 événement × 400 enfants ; une somme préfixe donne les rangs 0 à 399 ; `effects_spawn` fait naître les 400 particules de `burst` au point de l'événement, graine `child_key(graine, indice de body)` | un lancement de gestion, la passe de naissance du pas |
| `s + 1` | les 400 enfants sont simulés comme toute particule ; leurs lumières passent par le choix et la fusion (§3.35) | ceux du pas |

Le coût de la gestion est proportionnel aux 400 enfants, pas aux vivantes des autres émetteurs. Chez
Unreal, un gestionnaire « chaque particule » aurait exécuté son script sur toutes les vivantes de
l'émetteur à chaque événement (CL-9), et seulement sur le processeur (INV-1).

## 3.23 Les retours vers le jeu et vers le son

EX-13 : capacité réglable, latence bornée, ordre défini, pertes signalées. EX-26 : sons ordonnés par
identifiant stable, plafond réglable, pertes comptées. Unreal : 64 éléments par image, le reste ignoré en
silence ; 10 sons par tick, le reste jeté dans l'ordre d'une file (CL-10, CL-11).

**Un effet n'a aucune autorité** (DEC-174, T-NON-36). Un retour est une **information** que le jeu peut
lire ; il ne change jamais le monde à la place du jeu.

**L'anneau de retour d'un effet.** Un émetteur déclare `feedback.capacity` (défaut
`effects.feedback.default_capacity` = 256 éléments par pas) et les genres d'événements qu'il renvoie.
Les éléments (32 octets : l'événement de 16 octets, la place de l'instance, le pas, la position monde
reconstruite par le processeur à la lecture) sont copiés de la liste d'événements, en ordre stable, dans
une case de l'anneau de lecture de `010`. Le processeur la lit `L` images plus tard (même `L` qu'au
§3.18, publié). Le jeu les reçoit comme **événements typés** `effects.event { instance, kind, birth_index,
position, payload, step }`, par l'abonnement de PIL-12 ou par une requête ECS du module (`EffectEvents`).
Au-delà de la capacité : comptés (`feedback_lost`), événement `effects.feedback_lost` une fois par
seconde. Le retard en images est publié (`feedback_latency_is_published`).

**Les sons.** Un module `on_*` peut porter un **son nommé** (événement nommé de `020`, DEC-333 :
« sons par événements nommés »). Le processeur, à la lecture de l'anneau, fait une demande par élément,
**triée par (instance, indice de naissance)** ; au plus `effects.audio.max_per_image` (32, à mesurer à
l'écoute avec `020`) demandes par image et par effet ; le reste est compté (`sounds_dropped`). L'ordre ne
dépend jamais des fils. Le choix des voix et leur plafond restent à `020` (DEC-333 Q-9 : couper d'abord
les voix les moins audibles). Un son « lancé et oublié » qui survit à l'effet est le comportement normal
du son, pas de l'effet (Unreal, CL-10).

**Ce que le jeu peut faire d'un retour, et ce qu'il ne peut pas.**

| Le jeu peut | Le jeu ne peut pas |
|-------------|--------------------|
| lire `effects.event` par une requête de son système, avec le pas de l'événement et son retard | lire une particule vivante, sa place ou l'état d'une instance sur la carte |
| créer une entité, jouer un son, lancer un autre effet en réponse | attendre un retour dans la même image |
| compter des impacts pour un succès ou une statistique | décider un dégât : ce qui blesse est un volume de jeu sur le processeur (T-EFX-3, T-NON-36) |

**Le retard du son.** `L` images de lecture plus le bloc du son. La latence est publiée par
`bench/audio-latence` de `020` sur l'effet d'essai. Un son dont l'événement a plus de
`frame.effects.late_max_ms` (100 ms) de retard est jeté (règle de `frame`).

## 3.23 bis Les canaux de données : des milliers de points du jeu, un seul effet

Le besoin (spec `001` §3, ligne « Canal de données », et §4 flux des rafales) : le jeu publie des
milliers de points datés par seconde (impacts de balles, pas, éclaboussures). Un seul effet les lit et
fait naître ses particules à chaque point. Aucune instance d'effet par impact.

**Ce que fait Unreal** (documentation publique, lue le 2026-12-19 :
https://dev.epicgames.com/documentation/unreal-engine/niagara-data-channels-overview, et la page de
l'API d'écriture d'une fiche).
Une écriture du jeu n'est lisible qu'au groupe de tick suivant. Chaque écriture dit si la carte la voit.
Le mode « îlots » découpe le monde par la distance et crée ou jette une instance d'effet par îlot. Un
émetteur lit le canal par deux modules écrits à la main : un qui lit, un qui fait naître. En
décembre 2025, le forum signale que la nouvelle API de lecture vise les îlots et laisse mal servi le
canal global (https://forums.unrealengine.com/t/new-ndc-blueprint-api/2686978).

**Ce que nous faisons, et le gain.**

| Unreal | Nous | Gain attendu | Banc |
|--------|------|--------------|------|
| lecture au groupe de tick suivant | fiches écrites pendant le pas de jeu de l'image N, lues par la simulation de l'image N (D3 : simulation dans la contribution de l'image N) | zéro image de retard entre l'impact et l'étincelle | `channel_record_seen_same_image` |
| une instance par îlot, créée et jetée selon la distance | **un seul lecteur** par canal et par effet ; chaque fiche est éliminée sur la carte par les vues actives avant toute naissance | aucune instance créée en jeu ; une fiche hors de vue ne coûte qu'un test | `bench/particules`, série « canal » |
| plusieurs écrivains gardés par une section critique (documentation de l'API, classe des données d'un canal) | une zone par worker, fusionnée au point de service | aucun verrou sur le chemin d'une image | `channel_same_order_any_workers` |
| visibilité de la carte choisie à chaque écriture | toute fiche va à la carte, en un seul envoi par image et par canal | un envoi par image, quel que soit le nombre d'écrivains | `channel_one_upload_per_image` |
| deux modules à écrire à la main pour lire et faire naître | un module fourni, `channel_spawn` ; les valeurs de la fiche se lisent dans les expressions (`chan k`) | rien à écrire pour le cas courant | `channel_one_reader_many_records` |
| ordre des fiches non imposé (spec `001` §15, ligne « Canal de données : image précédente ») | ordre stable : système écrivain, puis rang d'écriture | même film, même résultat (DEC-201) | `channel_same_order_any_workers` |

**Le canal** (asset de sorte `effect_channel`, demande R-PTC-8, extension à écrire). Il déclare :

| Champ | Contenu | Règle |
|-------|---------|-------|
| nom | `[a-z_][a-z0-9_]*` | unique dans le projet |
| champs | 0 à `effects.channel.max_fields` (8) mots de 32 bits : `f32`, `u32`, `vec3` en 3 × `f16` et un mot libre, couleur en 4 × `unorm8` | déclarés une fois ; un effet les lit par leur nom |
| capacité | fiches par image ; défaut `effects.channel.default_capacity` (4 096) | prise au chargement ; aucune croissance en jeu (D4) |

**Une fiche** fait `CHANNEL_HEADER_BYTES` (24) octets, plus 4 octets par champ déclaré :

| Champ | Taille | Sens |
|-------|--------|------|
| position | 12 | 3 × `f32`, relative à l'ancre de la fiche (D12, T-MON-2) |
| ancre | 2 | indice de l'ancre de monde, rendue relative à la caméra comme pour une particule (§3.13) |
| instant | 2 | `f16` : la part du pas de jeu où le point est né (0 à 1) ; la particule naît avec l'âge qui convient |
| rang | 4 | rang stable de la fiche dans l'image (ci-dessous) |
| écrivain | 4 | identifiant stable du système écrivain (ordre de l'ordonnanceur) |
| champs déclarés | 4 × n | valeurs du jeu (vitesse d'impact, matière touchée, couleur) |

**L'écriture, sans verrou.** Un système du jeu reçoit un `ChannelWriter` de son contexte de tâche. Chaque
worker ajoute ses fiches dans sa propre zone, prise dans l'arène de l'image (D2, D4 ; aucun mutex sur le
chemin d'une image). Au point de service, les zones se fusionnent dans l'ordre (écrivain, rang local).
Cet ordre ne dépend pas du nombre de workers. Au-delà de la capacité, la fiche est **comptée et
perdue** (`dropped`, événement `effects.channel_overflow` une fois par seconde). Le terminal, le MCP et
l'UTCP écrivent par la commande `effects.channel.write`, au même point de service.

**L'envoi.** Une plage par canal dans un anneau de `effects.channel.ring_images` (3) images, envoyée une
fois par image. Un canal sans fiche n'envoie rien et ne lance rien (D16). Mémoire : capacité × taille
d'une fiche × images de l'anneau ; exemple : 4 096 × 40 o × 3 = **480 Kio** pour un canal de quatre champs
(calcul).

**La lecture : un lecteur, aucune instance de plus.** Un émetteur qui porte le module `channel_spawn`
(famille `rate`, §3.8) lit un canal. Les fiches suivent le chemin des événements (§3.22) :

1. `effects_events` lit la plage du canal comme une liste d'événements de plus ;
2. chaque fiche passe un test de vue : distance à la vue la plus proche sous `cull_distance_m` (champ du
   module, défaut `effects.channel.default_cull_m` = 150 m), puis boîte « point plus portée de
   l'émetteur » (§3.18) dans le champ d'une vue active ; une fiche écartée est comptée (`culled`) ;
3. une somme préfixe des enfants par fiche gardée donne les rangs ; `effects_spawn` fait naître
   `enfants par fiche` particules au point, graine `child_key(graine, rang de la fiche)` ;
4. à la naissance, les expressions lisent les champs de la fiche par l'opération `chan k` (§3.9) : taille
   selon la vitesse d'impact, couleur selon la matière.

Coût : `O(fiches)` pour le test, `O(fiches gardées × enfants)` pour les naissances. Aucun lancement de plus
par fiche (D7). Une instance d'effet lectrice vit une fois par canal : `effects.channel.reader` la crée
au chargement de la scène, ou la scène la déclare. Sa boîte est mesurée par la carte (§3.18).

**Écrire dans un canal depuis un effet.** Un module `to_channel` (famille `event`) copie un événement de
particule dans un canal, sur la carte. Exemple : une goutte qui touche le sol publie un point que l'effet
de flaques lit. Le copieur suit l'ordre stable de la compaction (§3.17). Les fiches écrites au pas `s`
sont lues au pas `s + 1`. Le jeu ne lit jamais un canal sur la carte : il lit les retours du §3.23.

**Ce que le canal ne fait pas.** Aucune fiche ne voyage sur le réseau : chaque machine rejoue les
impacts de son jeu (seul l'événement d'effet voyage, D12). Un canal ne donne aucune autorité à un effet
(DEC-174).

**Défauts touchés.** D2 (écriture parallèle sans verrou), D3 (zéro image de retard), D4 (capacité fixe),
D7 (un lancement par famille, quel que soit le nombre de fiches), D16 (canal vide : rien).

**Essais.** `channel_one_reader_many_records` (10 000 fiches, une instance, un lancement par famille),
`channel_record_seen_same_image`, `channel_same_order_any_workers` (1, 4 et 16 workers : mêmes octets),
`channel_overflow_is_counted`, `channel_far_records_cost_nothing` (fiches hors de vue : aucune
naissance), `channel_one_upload_per_image`, `empty_channel_submits_nothing`.

**Banc.** `bench/particules`, série « canal » : 1 000, 10 000 et 100 000 impacts par seconde, par un canal
contre une instance par impact ; ms du processeur, ms de la carte, mémoire. `bench/cmp-effets` rejoue la
même scène avec les canaux d'Unreal en mode « îlots ».

## 3.24 Le contrat de collision

DEC-341 Q-7 : contrat « distance et normale » ; champ de distance, puis profondeur de vue, puis rayons si
le matériel les porte. EX-7 : mêmes entrées, mêmes événements, mêmes retards, même réponse, quelle que
soit la technique ; hors écran, elle ne ment pas. Unreal : quatre techniques, deux retards, profondeur
seule dans la vue principale, test annulé au-delà de 500 unités entre voisins (CL-7, CL-8, PTC-F8).

**Le contrat.** Une particule avec un module `collide` demande, pour le segment de son pas
(`p_avant → p_après`, rayon `r`) :

```text
query(segment, radius) -> Hit { kind: None | Surface { t, point, normal, material } | Unknown }
```

`Unknown` veut dire « aucune source ne sait ici » : la particule ne rebondit pas, n'est pas tuée, et
le compte `collision_unknown` de l'instance augmente. **Jamais une fausse surface** : le ciel, le bord
d'une silhouette, une région hors de la vue donnent `Unknown`, pas `Surface`.

**La réponse est la même pour toutes les sources** : rebond (part tangente × (1 − frottement), part
normale inversée × restitution), arrêt, glissement, mort ; position posée au contact plus `r`, temps
restant du pas joué dans la nouvelle direction (une seule fois par pas, `effects.collision.max_bounces_per_step`
= 1). Les valeurs par défaut (restitution, frottement) sont celles de l'effet ; aucune valeur d'origine
tierce (`007` §9.2 : bornes 5 m, restitution 0,5) n'est reprise. Défauts de module : restitution 0,3,
frottement 0,2, **à mesurer** sur la mire de pluie et d'étincelles contre la vidéo de référence (lot
`particules-collision`).

**Les sources, dans l'ordre où la particule les demande** (la première qui sait répond) :

| Rang | Source | Ce qu'elle lit | Où elle sait | État |
|:---:|--------|----------------|--------------|------|
| 1 | collisionneurs d'effets et formes de l'effet | la liste `physics.effects_colliders` de `027` (sphères, capsules, boîtes, enveloppes convexes simplifiées, références aux tuiles de hauteur du terrain ; `027/016` §3.17, `027/012` nœud 11), plus les plans, boîtes, sphères et capsules déclarés dans l'asset d'effet ; au plus `effects.collision.max_colliders` testés par vue | partout | écrit, à mesurer |
| 2 | champ de distance de la scène | distance signée et gradient, construit par l'éclairage global de P10 (DEC-349) | dans son volume | écrit, **bloqué et dit** jusqu'à P10 ; la profondeur (rang 4) le remplace |
| 3 | carte du dessus | hauteur vue d'en haut, de `024` (§3.42 de `024`) | dans son étendue, pour les particules qui tombent (angle de la vitesse sous `effects.collision.top_map_max_angle_deg` = 45° de la verticale) | écrit, à mesurer |
| 4 | profondeur de la vue | profondeur de l'image courante de la vue principale et sa normale tirée de trois voisins | dans la vue, devant la profondeur ; hors de la vue : `Unknown` | écrit, à mesurer |
| 5 | rayons | requête de rayon en ligne contre la structure de scène de P10 | partout où la structure existe | écrit, **bloqué** sans structure (P10) et sans capacité (§3.5) |

**Retard identique : nul.** Toutes les sources sont lues dans le même pas que le mouvement. Pour cela,
un émetteur qui lit la profondeur ou la carte du dessus place sa simulation **après** ces ressources
(§3.29) ; il ne lit jamais une image d'avant. Unreal donne une image de retard à son traçage asynchrone
et à sa collision processeur asynchrone (CL-7, CL-8).

**La profondeur sans mensonge.** Le plan est tiré du point touché et de ses voisins de droite et du bas.
Il est refusé (`Unknown`, pas « pas de collision ») si les trois profondeurs s'écartent de plus de
`effects.collision.depth_plane_tolerance` fois la taille du texel projeté à cette distance (3 par
défaut, à mesurer) : un bord de silhouette n'est pas un plan. La profondeur lue est celle de l'**étendue
dessinée**, pas allouée (D-15 de Trillion3D). Une particule entièrement derrière le plan avant et après
le pas meurt seulement si l'effet le demande (`behind = kill`), sinon `Unknown`.

**Balayage.** Chaque source teste le **segment** du pas, pas sa fin : une particule rapide ne traverse
pas un mur mince (la profondeur marche le long du segment projeté sur `effects.collision.depth_march_steps`
= 4 lectures ; le champ de distance avance par sphères ; les formes et les rayons sont exacts).

**La source prise se lit** (`effects.collision.status`, vue de diagnostic `collision_source`) : le
compte par source et par instance, et les sources bloquées avec leur raison.

**Aucun retour vers le jeu** (DEC-174) : une collision d'effet ne pousse aucun corps, n'informe le jeu
que par un événement déclaré (§3.23), lu en retard.

**Coût.** Une lecture de texture par source testée, quatre pour la profondeur ; à mesurer par
`prep-collision-effets` (ms, part de particules `Unknown`, erreur de position contre la source exacte).

### 3.24 bis Chaque source en détail

| Source | Entrées lues (et leur propriétaire) | Calcul pour un segment | Normale | Matière | Coût par particule testée |
|--------|-------------------------------------|------------------------|---------|---------|---------------------------|
| collisionneurs d'effets et formes de l'effet | `physics.effects_colliders` de `027`, recopiée vers la carte par le chemin ordinaire de P2 (`027` §3.17) ; formes de l'asset d'effet. **Ce design n'ajoute aucun composant** : il ajoute seulement, sur la carte, un rangement des collisionneurs de la liste dans une grille grossière de `effects.collision.broadphase_cells` (8) cases par axe autour de la vue, refait quand la liste change | intersection exacte du segment balayé du rayon contre plan, boîte, sphère, capsule ; enveloppe convexe par plans (au plus 32 plans, la forme simplifiée de `027`) ; tuile de hauteur par lecture de la hauteur | exacte | celle du collisionneur (matière de `027`) | une à quatre formes testées |
| champ de distance | volume de distance signée et son origine (éclairage global de P10, DEC-349) | marche par sphères le long du segment, au plus `effects.collision.sdf_steps` (8) pas | gradient par différences centrées | aucune (`material = unknown`) | 8 lectures au plus |
| carte du dessus | hauteur et matière vues d'en haut, étendue et version (`024` §3.42) | comparaison de la hauteur du point d'arrivée et du point de départ ; point de contact par interpolation linéaire sur le segment | gradient de la carte | matière de la carte | 2 lectures |
| profondeur de la vue | profondeur de l'image courante de la vue principale, étendue dessinée, matrices (`014` `ViewResources`) | projection du segment, `effects.collision.depth_march_steps` (4) lectures ; plan local tiré de trois voisins | du plan local | aucune | 4 + 3 lectures |
| rayons | structure de scène de P10, requête en ligne | un rayon le long du segment, longueur du segment plus le rayon | celle de la surface touchée | celle de la surface | une requête |

**Hors de l'étendue d'une source**, elle répond « je ne sais pas » et la source suivante est demandée.
Hors de toutes, `Unknown`. Une particule peut donc tomber sur un toit vu de la carte du dessus même hors
de la vue (la pluie, cas de `003` §3.3), et ne rebondit jamais sur une surface qu'aucune source ne voit.

**Les sources permises** se choisissent par effet (`collide.sources`) : une pluie lointaine ne prend que
la carte du dessus ; une étincelle de tir prend les formes et la profondeur ; un débris prend toutes. Le
choix ne change jamais la réponse d'une source, seulement l'ordre où elles sont demandées.

**Le coût hors écran.** La profondeur ne coûte rien hors de la vue (rejet par la projection). La carte
du dessus ne coûte rien hors de son étendue. Une instance invisible au profil `freeze` ne simule pas : elle
ne teste rien (§3.48).

## 3.25 Les forces et les champs du monde

**Intégration exacte** (D-1, D-2, D-3 de Trillion3D). Sous accélération constante sur le pas :
`p ← p + v·Δt + a·Δt²/2`, `v ← v + a·Δt`. La traînée `k` vers une vitesse de repos `v∞` :
`v ← v∞ + (v − v∞)·e^(−kΔt)`, la position intégrée exactement ; au-dessous de `kΔt = 0,1`, la série
`1 − x/2 + x²/6 − x³/24` remplace l'exponentielle ; au-dessus de 16, la vitesse se pose à `v∞`. Essai
`drag_reaches_terminal_speed` sur les lignes `kΔt` de Trillion3D (0,5 ; 4 ; 12 ; 100 ; 10⁴ ; 20 ; 64)
contre un calcul en `f64`.

**Ce que les forces lisent du monde, sans rien écrire** (DEC-334, DEC-174) :

| Force | Lit | Chez |
|-------|-----|------|
| `wind` | `wind_at(position, temps)` : le champ de vent unique du monde (T-MON-13) | `024` (`weather`) |
| `gravity` | la gravité du monde physique | `027` ; sans lui, 9,80665 m/s² |
| `vector_field` | une texture 3D de vitesses, asset de l'effet ou champ de la grille de fumée (§3.38) | ce design |
| `curl_noise` | bruit de gradient à rotationnel nul, période fixe, dérive repliée sur le processeur | ce design |
| `attract`, `vortex` | point, axe, force ; un paramètre de l'effet peut les lier à une entité | ce design |
| humidité (module `wetness_modulate`) | `WeatherQueries::ground_water_at` (humidité du sol) pour régler l'opacité des éclaboussures | `024` |

Le vent et l'humidité se lisent par `WeatherQueries` de `024` (§4.3 de `024`) en Slang (une lecture par particule), et par
leur version Rust pour la simulation processeur. Aucun champ n'est copié par ce design.

**Échantillonnage d'un maillage animé** (`on_skinned_mesh`) : la position et la normale d'un point de la
peau, lues dans les sommets peaux de `019` (R-PTC-9). Sans `019`, le module retombe sur la pose de
référence, dit (`effects.module_absent`).

## 3.26 Les éclats de la physique

T-EFX-19 : la physique écrit une fois une liste d'éclats que l'effet consomme, sans autorité en retour.
DEC-174 : débris de petite taille, jamais des corps rigides.

**Le producteur** est le système `destruction.fracture` de `027` (module `destruction`,
`027/016` §3.16, `027/010` ligne 227) : au-delà de `destruction.debris_bodies_max` corps, les plus petits
morceaux deviennent une **liste d'éclats** (forme, vitesse, matière) écrite **une fois** pour les effets
sur la carte, sans retour. Ce design la lit ; il n'écrit aucun événement de physique. `027` nomme les trois
grandeurs sans fixer d'octets : **ce que ce design ajoute**, et seulement cela, est la disposition d'un
éclat telle qu'il la lit (32 octets), demandée à `027` (R-PTC-7) pour qu'un seul format existe :

| Champ | Taille | Grandeur de `027` |
|-------|--------|-------------------|
| position relative à l'origine de la région (`f32` × 3 ; DEC-350 : origine par région) | 12 | forme (place) |
| vitesse (`f16` × 3) | 6 | vitesse |
| vitesse angulaire (`f16` × 3) | 6 | vitesse |
| identifiant de maillage d'éclat (`u16`), matière (`u16`, table de DEC-334) | 4 | forme, matière |
| taille (`f16`), drapeaux (`u16`) | 4 | forme |

Le lot reçoit la liste par l'événement de présentation daté de `destruction.fracture` (clé stable,
`ecs` §3.22.5) : un retour en arrière ne fait pas naître deux fois les mêmes éclats.

**Ce que l'effet en fait.** Un effet de destruction déclare `on_fracture_spawn` : une particule maillée
par éclat, plus les poussières et la fumée que la matière choisit (table de matières de DEC-334 : la même
matière pilote l'effet et le son, comme chez Battlefield 6, `008` §15). Les éclats tombent, rebondissent
par le contrat du §3.24, s'endorment et fondent. Rien ne revient à la physique.

**Particule qui touche le jeu** (T-EFX-3) : une étincelle qui allume un baril est simulée deux fois. Le
jeu a sa version, petite et déterministe, dans son code (P7) ; l'effet n'en a que l'image. Ce design ne
fournit aucune lecture d'une particule par le jeu en dehors des retours du §3.23.

## 3.27 La météo proche et les éclairs

DEC-334 : la météo vit dans le ciel de P3 ; les particules la lisent. `024` §3.4 laisse à ce design les
particules de pluie, les éclaboussures, le ruban de l'éclair et la fumée.

**Les trois étages de la pluie** (T-EFX-20) :

| Étage | Qui | Comment |
|-------|-----|---------|
| 1. pluie lointaine en couches de textures | `024` | — |
| 2. pluie et neige proches | **ce design** | un effet fourni `weather_rain_near` : naissance dans une boîte qui suit la caméra (`in_box` lié à la vue), débit lu dans le champ météo (`024`), vitesse = chute plus vent, sprite étiré par la vitesse, collision par la carte du dessus (rang 3) ; mort à l'impact avec un événement `on_collision` |
| 3. éclaboussures, ondulations, humidité | **ce design** pour les éclaboussures ; `024` pour les flaques et le sol mouillé | l'événement d'impact fait naître une éclaboussure ; son opacité suit `ground_water_at` ; une particule ne se compte pas dans les flaques |

**Neige** : même effet, vitesse de chute et vent différents ; l'accumulation au sol est au terrain (P6,
`024` §3.4).

**Coût nul sans pluie** : l'effet fourni n'a pas d'instance tant que le champ météo dit « sec » autour de
la caméra ; l'instance s'éteint en finissant ses particules quand la pluie cesse. Banc `prep-meteo`
(pluie en couches contre particules ; ms, mémoire, qualité).

**L'éclair** (T-EFX-21) : un module `lightning_path` fait, d'après une graine, un tracé ramifié (marche
aléatoire ramifiée : chaque segment se divise avec une probabilité qui décroît avec la profondeur), en
particules liées dessinées en **ruban lumineux** (§3.28) ; une lumière passagère par segment principal,
plafonnée (§3.35). La forme est une fonction de la graine : un film la rejoue à l'identique (essai
`lightning_same_shape_from_seed`). L'événement `weather.lightning` de `024` (tonnerre) part de `024` ;
ce design le lit pour lancer l'effet. **Source** : aucune recherche aboutie sur les éclairs (`003`
§3.12, **inférence**) ; le module est donc simple et **à valider** à l'œil sur une mire.

**Brevet** : la pluie ne part pas d'échantillons d'images de vraie pluie (US 7,692,647, T-NON-35) : elle
naît de particules et de couches de textures.

**Brevets de Take-Two** relevés par DEC-334 (US 11,534,688 : traces hors de la vue) : ce design n'écrit
aucune trace persistante au sol ; les traces sont au terrain (P6).

### 3.27 bis Les effets fournis par le module

Le module livre quelques effets prêts, comme des assets ordinaires du langage (aucun code à part) ; un
projet les copie et les change. Ils servent d'essais et de démonstration.

| Effet fourni | Modules | Ce qu'il lit | Banc ou mire |
|--------------|---------|--------------|--------------|
| `weather_rain_near` | `steady_rate` lié au champ météo, `in_box` lié à la vue, `gravity`, `wind`, `collide` (carte du dessus), `on_collision`, `sprite` étiré | intensité de pluie, vent, carte du dessus (`024`) | `prep-meteo` |
| `weather_splash` | `on_event_spawn`, `cone`, `gravity`, `sprite`, `wetness_modulate` | humidité (`024`) | `prep-meteo` |
| `weather_snow_near` | comme la pluie, chute lente, `curl_noise` | champ météo, vent | `prep-meteo` |
| `lightning_strike` | `lightning_path`, `ribbon`, `light` | événement `weather.lightning` (`024`) | `lightning_same_shape_from_seed` |
| `impact_sparks` | `burst`, `cone`, `gravity`, `drag`, `collide`, `sprite`, `light` | formes, profondeur | `bench/particules` (série « impacts ») |
| `fire_small` | `grid_domain`, `grid_source`, `fire`, `volume` | vent | mire « feu » (C-11) |
| `smoke_plume` | `grid_domain` à briques, `grid_source` | vent | `prep-fumee-clipmap-briques` |
| `debris_fracture` | `on_fracture_spawn`, `mesh`, `collide`, `volume_splat` | liste d'éclats de `destruction.fracture` (`027`) | essai de contrat avec un producteur témoin |

### 3.27 ter Essais de cette partie

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `event_handler_cost_is_linear` | temps de la gestion des événements linéaire en nombre d'événements, indépendant du nombre de vivantes (10³ à 10⁶ vivantes, 10³ événements) |
| `events_keep_birth_order` | deux exécutions donnent la même liste d'événements, dans l'ordre des indices de naissance |
| `child_seed_is_stable` | ajouter un émetteur ne change pas les tirages des enfants des autres |
| `feedback_overflow_is_counted` | au-delà de la capacité, le compte `feedback_lost` égale les éléments perdus ; l'événement part une fois par seconde |
| `feedback_latency_is_published` | le retard publié égale le retard observé, en images |
| `sounds_sorted_by_birth` | l'ordre des demandes de son ne dépend pas du nombre de workers |
| `collision_same_result_any_source` | un plan vu par la forme analytique, la carte du dessus et la profondeur donne le même rebond à la tolérance du texel |
| `offscreen_collision_never_lies` | une particule hors de la vue, sans autre source, rend `Unknown`, jamais un rebond |
| `fast_particle_does_not_tunnel` | une particule à 200 m/s ne traverse pas un mur de 5 cm, pour chaque source |
| `depth_collision_reads_drawn_extent` | à une fraction de rendu de 0,5, la collision lit la partie dessinée (D-15) |
| `vortex_turns_velocity_before_collision` | ordre des familles (D-17) |
| `drag_reaches_terminal_speed` | lignes `kΔt` de D-2 contre un calcul en `f64` |
| `wind_read_never_written` | aucune écriture dans les tampons de `024` (vérificateur strict de `010`) |
| `fracture_spawns_one_mesh_per_shard` | contrat des éclats, producteur témoin |
| `lightning_same_shape_from_seed` | même graine, même tracé au bit près |
