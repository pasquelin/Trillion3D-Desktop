# Particules — 3.22 à 3.27 Événements, retours, collision, champs du monde, éclats, météo proche (partie 4/11)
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

**Le retard du son.** `L` images de lecture plus le bloc du son. La latence est publiée par
`bench/audio-latence` de `020` sur l'effet d'essai. Un son dont l'événement a plus de
`frame.effects.late_max_ms` (100 ms) de retard est jeté (règle de `frame`).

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
| 1 | formes analytiques | plans, boîtes, sphères, capsules déclarés par l'effet ou posés par le jeu (`EffectCollider`, 64 au plus par vue, `effects.collision.max_colliders`) | partout | écrit, à mesurer |
| 2 | champ de distance de la scène | distance signée et gradient, si un propriétaire le construit (question 2) | dans son volume | écrit, **bloqué et dit** tant qu'aucun design ne le fournit |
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
| humidité (module `wetness_modulate`) | `wetness_at` pour régler l'opacité des éclaboussures | `024` |

Le vent et l'humidité se lisent par les fonctions de `024` en Slang (une lecture par particule), et par
leur version Rust pour la simulation processeur. Aucun champ n'est copié par ce design.

**Échantillonnage d'un maillage animé** (`on_skinned_mesh`) : la position et la normale d'un point de la
peau, lues dans les sommets peaux de `019` (R-PTC-9). Sans `019`, le module retombe sur la pose de
référence, dit (`effects.module_absent`).

## 3.26 Les éclats de la physique

T-EFX-19 : la physique écrit une fois une liste d'éclats que l'effet consomme, sans autorité en retour.
DEC-174 : débris de petite taille, jamais des corps rigides.

**Le format lu**, fixé ici (le producteur est `027`, demande R-PTC-7) : un événement de présentation daté
`physics.fracture` (clé stable, `ecs` §3.22.5) qui porte un tableau d'éclats de 32 octets :

| Champ | Taille |
|-------|--------|
| position relative à l'ancre de la cellule (`f32` × 3) | 12 |
| vitesse (`f16` × 3) | 6 |
| vitesse angulaire (`f16` × 3) | 6 |
| identifiant de maillage d'éclat (`u16`), matière (`u16`) | 4 |
| taille (`f16`), drapeaux (`u16`) | 4 |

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
| 3. éclaboussures, ondulations, humidité | **ce design** pour les éclaboussures ; `024` pour les flaques et le sol mouillé | l'événement d'impact fait naître une éclaboussure ; son opacité suit `wetness_at` ; une particule ne se compte pas dans les flaques |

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
