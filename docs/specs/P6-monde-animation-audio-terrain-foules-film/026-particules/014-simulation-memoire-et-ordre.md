# Particules — 3.13 à 3.21 Simulation, mémoire et ordre (partie 3/8)
Index : [Sommaire et validation](011-particules-sommaire-et-validation.md)

## 3.13 L'état d'une particule : 28 octets, un seul tampon

DEC-341 Q-16 : 32 à 40 octets par particule, mouvement déduit, courbes lues à l'âge. La cible de
l'étude (`009` §16.3) est reprise et précisée ; chaque champ est justifié par un module qui le lit.

**Trois dispositions, choisies par le compilateur** (§3.9) d'après les modules de l'émetteur :

| Champ | `Minimal` | `Standard` | `Wide` | Forme | Qui le lit |
|-------|:---:|:---:|:---:|-------|------------|
| position | 6 | 6 | 12 | `Minimal`, `Standard` : 3 × `unorm16` dans la fenêtre de l'instance ; `Wide` : 3 × `f32` relatifs à l'ancre | tous |
| vitesse | 6 | 6 | 6 | 3 × `f16` (m/s) | forces, collision, intégration, rendu (mouvement, étirement) |
| indice de naissance | 4 | 4 | 4 | `u32` ; avec l'époque de l'instance, le compteur de Philox | tous les tirages |
| instant de naissance | 4 | 4 | 4 | `u32` : pas d'effet (24 bits) et fraction du pas (8 bits) | âge |
| rotation | — | 4 | 4 | angle `f16`, vitesse angulaire `f16` | sprites tournants, maillages |
| mot libre | — | 4 | 4 | 2 × `f16` ou `u32`, déclaré par un module (nombre de rebonds, dernier événement, température d'une étincelle) | module déclarant |
| **état** | **20** | **28** | **36** (34 alignés à 36) | | |
| listes (deux mots par place, §3.17) | 8 | 8 | 8 | `u32` × 2 | compaction |
| **total par place** | **28** | **36** | **44** | | |
| sans état | **0** | | | aucune place (§3.11) | |

**Ce qui n'est pas stocké** : couleur, taille, opacité, image de planche (courbes lues à l'âge) ; durée
de vie et valeurs de naissance (Philox de l'indice de naissance) ; position de l'image d'avant (déduite
de la vitesse, §3.33) ; drapeau « vivant » (appartenance à la partie vivante de la liste). Unreal stocke
tout cela en champs de 4 octets, dans deux ou trois tampons, plus une copie pour le rendu (`001` §7) :
avec 16 champs de 4 octets, 128 à 192 octets (inférence de `009` §16.3).

**Rangement en plans de mots.** L'état d'une réserve est rangé **mot par mot** : le mot `j` de la place
`i` est à `j × capacité + i`. Une famille qui ne lit que trois mots ne charge que trois plans ; chaque
lecture d'une vague est contiguë. Le processeur garde la même forme par tranches de 64 places (§3.19).

**La fenêtre de position.** Une instance tient une **ancre** (position monde en deux flottants, `core`
§3.16) et une **fenêtre** : une boîte relative à l'ancre qui couvre toutes ses particules (§3.18). Une
position `unorm16` vaut `min + q × (max − min) / 65 535`. Le pas de quantification est
`taille / 65 535` : 0,15 mm pour 10 m, 1,5 mm pour 100 m.

- **Seuil de bascule.** Si le pas dépasse `effects.position.max_quantum_mm` (2 mm par défaut, à mesurer
  par `prep-particules-memoire` contre l'erreur FLIP-image), l'émetteur prend la disposition `Wide` à sa
  prochaine naissance d'instance. Un effet sans borne prend `Wide` d'office (`009` §16.3).
- **Fenêtre qui bouge.** Quand l'émetteur s'éloigne (effet en espace monde porté par un véhicule), la
  fenêtre suit l'union des positions de l'émetteur pendant la dernière vie maximale, élargie de la
  portée. Quand elle change de plus de `effects.position.requantize_permille` (125 ‰) de sa taille, une
  passe `effects_requantize` réexprime les positions vivantes (une lecture, une écriture, sur les seules
  vivantes). L'erreur ajoutée est d'un demi-pas au plus par réexpression ; elle est comptée dans
  `effects.get`.
- **Arrondi stochastique.** Une particule lente avancerait de moins d'un demi-pas par pas d'effet et
  resterait figée (à 60 Hz et 0,15 mm de pas, sous 4,5 mm/s). La position s'arrondit donc vers le haut
  ou le bas avec la probabilité de la partie fractionnaire, tirée par Philox (`draw(graine, naissance,
  pas)`) : l'erreur moyenne est nulle et l'effet reste identique d'une exécution à l'autre. Source :
  Croci, Fasi, Higham et al., R. Soc. Open Sci. 9:211631, 2022 (arrondi stochastique, erreur non biaisée).
  **À mesurer** : `prep-particules-memoire` compare `Standard` à `Wide` (erreur de position, FLIP-image).
- **Loin de l'origine** (D-4 de Trillion3D, D12) : la fenêtre est relative à l'ancre ; l'ancre est
  rendue relative à la caméra par soustraction des parties hautes. Essai
  `particle_far_from_origin_moves_right` à 10⁷ m.

**Vitesse en demi-flottant.** Plage ±65 504 m/s, erreur relative 2⁻¹¹. L'intégration se fait en
`f32` dans le noyau ; seul le stockage est en 16 bits. Une traînée qui pose la vitesse à sa valeur de
repos la pose exactement (D-1, D-2 : intégration exacte, puis stockage).

## 3.14 La réserve et la capacité calculée

EX-11 : zéro allocation, tableaux dimensionnés par une règle connue. PTC-F5 : Unreal apprend une
estimation et réalloue.

**La réserve d'un appareil** (`ParticlePool`). Un ou plusieurs tampons de carte, pris **au chargement du
module**, découpés en **pages de 64 places** (une tranche). Taille : `effects.memory.pool_mib`, défaut
par règle lue sur le matériel (2 % de la mémoire de carte déclarée, entre 64 et 1 024 Mio ; sur mémoire
unifiée, 2 % de la part donnée à la carte par le système) ; valeur par niveau de rendu (partie 019).
Rien n'est alloué ensuite : une instance prend des pages, une instance finie les rend.

**L'allocateur de pages.** Un allocateur par blocs de puissances de deux (« compagnons ») sur les pages :
prise et rendu en `O(log pages)`, sans appel au système, au point de service (S1 de `frame`), jamais
dans un noyau. Une instance tient **un bloc contigu** : sa liste et ses plans de mots y sont à des
décalages simples. La fragmentation se lit (`effects.status`, champ `pool_fragmentation`).

**La capacité d'un émetteur** se calcule à la compilation, pour les valeurs maximales des paramètres :

`capacité = ⌈débit_max × vie_max⌉ + Σ rafales dans une fenêtre de vie_max + naissances_par_événement_max × événements_max_par_pas × pas_par_vie_max`

arrondie à 64 au-dessus. Un débit lié à un paramètre prend la borne haute du paramètre. Un effet peut
imposer une capacité (`capacity = fixed(n)`), refusée si elle dépasse le plafond lu de la plateforme
(`effects.capacity_over_platform`, EX-23).

**Ce qui se passe au plafond.** Une naissance au-delà de la capacité est **refusée et comptée** par
instance (`dropped_births`) ; l'événement `effects.capacity_reached` part une fois par instance et par
seconde. Une réserve pleine : la mise à l'échelle choisit (§3.48) ; jamais une particule écrasée en
silence. Unreal tronque en silence jusqu'à son plafond (INV-3).

**Les autres réserves**, toutes prises au chargement et dimensionnées par règle :

| Réserve | Taille | Règle |
|---------|--------|-------|
| tables des effets | `effects.memory.tables_mib` (8 Mio) | somme des tables chargées, plage par effet |
| fiches d'instance sur la carte | 64 octets × `effects.instances.max` (16 384) | une fiche par instance vivante |
| état des instances (compte, boîte) | 32 octets × `effects.instances.max` | écrit par la compaction |
| fiches de naissance | 48 octets × `effects.spawn.max_records_per_image` (4 096) | anneau d'envoi par image en vol |
| listes d'événements | 16 octets × somme des capacités déclarées | §3.22 |
| anneaux de retour | 32 octets × somme des capacités déclarées | §3.23 |

## 3.15 La naissance

**Sur le processeur, au point de service** (rien par particule, EX-1 de Trillion3D) : pour chaque instance
active, les modules de la famille `rate` donnent le nombre de naissances du pas, avec le **reste
fractionnaire** porté au pas suivant (aucune dépendance au pas, `001` §4 flux A point d). La place de
l'émetteur au pas d'avant et au pas courant sert aux naissances **le long du chemin** (D-7, D-31). Un
déplacement plus grand que `effects.teleport_distance_m` (50 m) en un pas, ou marqué « téléporté » par
le jeu, est un **saut** : aucune naissance étalée, aucune vitesse prêtée. La vitesse héritée se mesure
sur la durée du pas multipliée par l'échelle de temps, bornée par `effects.inherit.max_speed_mps`.

**La fiche de naissance** (48 octets, une par instance et par pas qui a au moins une naissance) :

| Champ | Taille |
|-------|--------|
| place de l'instance, émetteur | 4 + 2 |
| premier indice de naissance, nombre | 4 + 4 |
| pas d'effet, fraction de départ, pas de fraction | 4 + 2 + 2 |
| place de l'émetteur au pas d'avant et au pas courant, relatives à l'ancre (`f16` × 3 × 2) | 12 |
| orientation courante (quaternion `snorm16` × 4) | 8 |
| drapeaux (saut, rafale, chemin) | 4 |
| réserve | 2 |

Une instance sans naissance à ce pas n'écrit **aucune fiche**. Une instance immobile sans naissance ni
vivante ne coûte rien (§3.49).

**Sur la carte** (`effects_spawn`) : un fil par naissance. Une somme préfixe sur les nombres des fiches
donne à chaque fil sa fiche (recherche dichotomique) et son rang `k`. La place prise est
`liste[vivantes + k]` : la `k`-ième place libre, dans l'ordre de la partie libre de la liste (§3.17).
**Aucun atomique** : la place dépend de l'indice de naissance seul, donc l'effet est identique à chaque
exécution. Les valeurs initiales viennent des modules `shape` et `init`, tirées par
`draw(graine, époque << 32 | indice, k)`. L'instant de naissance est `pas + fraction` : une particule née
au milieu du pas est intégrée sur la fin du pas seulement.

**Naissances par événement** (§3.22) : la même passe lit les listes d'événements du pas ; une somme
préfixe donne les rangs ; aucun aller-retour vers le processeur.

**Effet culé dès sa naissance** (EX-10) : si l'instance est hors de vue et que son profil le permet,
elle naît **déclarée** : aucune page prise, aucune fiche ; elle se réveille comme le dit son profil
(§3.48). Notion retenue de Trillion3D (`006` §5.1 : « un pool culé dès sa première image ne reçoit
jamais d'état »).

## 3.16 Le pas de temps

**L'horloge** est celle de `frame` (`EffectClock`, §3.17 point 3) : pas fixe à `frame.effects.rate_hz`
(60 par défaut), âge déduit, pause, échelle, saut, préchauffage. Ce design ne crée aucune horloge.

**Plusieurs pas dans une image.** L'horloge rend `n` pas dus, au plus
`frame.effects.max_steps_per_image` (4). Les passes de simulation se répètent `n` fois dans la
contribution de l'image, par un lancement indirect dont le compte vient de la fiche d'image : aucune
contribution refaite quand `n` change. Au-delà, le temps est **abandonné et dit** par `frame.status` ;
ce design ajoute le compte `effects.time_dropped_ms` par image dans `effects.status` (EX-25). Unreal
plafonne le pas à 0,125 s et perd le reste sans le dire (PTC-F17). **Un émetteur sans état ne perd
rien** : sa position se calcule à l'âge exact.

**L'image entre deux pas.** L'image tombe en général entre deux pas d'effet. La position dessinée est
extrapolée depuis le dernier pas : `p + v·δ + a·δ²/2`, `δ` étant l'écart entre l'instant de l'image et
celui du pas (`δ < 1/rate`). L'accélération est celle du dernier pas, gardée par émetteur, pas par
particule. Aucun état d'avant n'est stocké. Pour un écran à 240 Hz, la simulation reste à 60 Hz : son
coût ne monte pas avec la cadence de l'écran.

**Demi-cadence** (niveau 1 de dégradation, §3.47) : l'instance ne joue qu'un pas sur deux avec un pas
double. L'intégration exacte sous accélération constante reste juste ; la collision balaie le segment du
pas (§3.24) et ne laisse pas passer une particule rapide.

**Préchauffage** : `N` secondes jouées avant la première image d'une instance, en pas ordinaires,
répartis sur les images suivantes au plus `effects.warmup.max_steps_per_image` (16) ; l'instance n'est
dessinée qu'à la fin. Un effet sans état n'a pas de préchauffage : il naît à l'âge voulu. Le
préchauffage ne tourne jamais sur le fil du conducteur (EX-2 ; Unreal le fait de façon synchrone sur le
fil de jeu, `001` §6).

**Avance et retour** (D-5, D-6 de Trillion3D) : `effects.advance` saute un temps. Avec état, le saut
coûte au plus `vie_max` de simulation : les secondes qui tuent toutes les particules sont franchies sans
pas, les naissances numérotées comme les pas l'auraient fait, la liste vidée d'abord (aucune particule
d'avant le saut ne survit). Essai `skip_leaves_no_stale_particle`.

## 3.17 Le compactage stable et la liste partitionnée

PTC-F3 : Unreal réserve la plage de sortie de chaque groupe par un ajout atomique ; l'ordre des
survivantes dépend de l'ordonnancement. DEC-201 demande un chemin sans atomiques ordonnés.

**Une seule liste par instance, en deux exemplaires.** La liste a `capacité` mots. Les vivantes sont
**devant**, dans l'ordre de naissance ; les places libres sont **derrière**, dans l'ordre où elles se
sont libérées. Deux exemplaires (lu et écrit) alternent à chaque pas : 8 octets par place. Une liste
des vivantes, une liste des mortes, une liste libre séparées (forme publiée, `003` §3.1) coûteraient
12 octets.

**Le pas d'une instance** :

1. `effects_spawn` écrit les naissances dans les places `liste[vivantes + k]` et compte
   `vivantes += naissances`.
2. `effects_update` lit `liste[0 .. vivantes]` par tranches de 64, met à jour l'état **en place** (une
   place n'est écrite que par son fil) et pose un bit « meurt » dans un masque de 64 bits par tranche
   (une opération de vote du sous-groupe ; sans sous-groupe, en mémoire de groupe).
3. `effects_compact` : pour chaque tranche, le nombre de survivantes ; une **somme préfixe** (noyau de
   `t3dd_gpu_kernels`, segmentée par instance) donne le rang de chaque tranche ; chaque fil écrit sa
   place à `rang_tranche + rang_dans_tranche` devant, ou à `fin − rang_des_mortes` derrière.
4. Les arguments de dessin et le compte sont écrits par le même noyau.

**Pourquoi c'est mieux.** L'ordre des vivantes est l'ordre de naissance, à chaque exécution. Un ruban
(particules liées par leur indice de naissance) est déjà rangé : **aucun tri**, contre un tri par fusion
en mémoire de groupe chaque image chez Unreal (CL-21). Le coût de la somme préfixe porte sur
`vivantes / 64` entrées seulement. **À mesurer** contre l'ajout atomique par groupe :
`prep-compactage-stable` (ms, de 10⁴ à 10⁷ particules, identité d'une exécution à l'autre). Règle de
choix (DEC-130) : si l'ajout atomique gagne au-delà du bruit, il devient le défaut **en jeu seulement**
(`effects.order = fast`) ; le film et la commande `effects.determinism.check` gardent `stable` (DEC-349).

**Sans garantie de progression.** La somme préfixe ne doit pas attendre d'autres groupes : les puces
d'Apple, Mali et Adreno n'en donnent pas la garantie (`009` §16.2 ; Smith et al., SPAA 2025). Ce design
demande à `010` une somme préfixe en une passe à repli (« Decoupled Fallback », au moins 30 % plus
rapide que « réduire puis sommer » sur M1 Max et M3, **source** SPAA 2025), ou « réduire puis sommer »
en plusieurs passes : jamais une attente active (R-PTC-5).

## 3.18 Les bornes et les comptes

EX-3 : bornes sûres par défaut. EX-4 : nombre vivant connu sans bloquer, retard borné. DEC-341 Q-4, Q-5 :
calculés par la carte, lus une image plus tard avec marge ; majorant côté processeur au retard borné et
affiché.

**Sur la carte, à chaque pas, exacts.** `effects_compact` écrit dans l'état de l'instance (32 octets) :
nombre de vivantes, boîte des positions quantifiées (min et max par axe, réduits dans le sous-groupe,
puis un **minimum et un maximum atomiques entiers** par tranche : l'ordre ne change pas le résultat), pas
de la dernière écriture. La culture et le dessin de la **même image** lisent ces valeurs sur la carte :
aucune latence pour la culture.

**Sur le processeur, deux nombres.**

| Nombre | D'où | Retard | Sert à |
|--------|------|--------|--------|
| majorant analytique | capacité et loi des naissances : `min(capacité, naissances dans (t − vie_max, t])` | aucun | réserve, budget prévu, fin d'effet quand l'émission est finie depuis `vie_max` |
| compte exact | état de l'instance recopié dans l'anneau de lecture de `010` | `L` images, `L` = images en vol, mesuré | fin d'effet plus tôt, coût réel, `effects.status` |

`L` est publié par `effects.status` (`count_lag_images`) et affiché par le panneau ; essai
`count_lag_is_bounded_and_shown` (`L ≤ gpu.images_in_flight + 1`). La recopie n'a lieu que si une
simulation a tourné dans l'image (D16).

**La boîte d'un émetteur pour le processeur.**

- **Analytique** quand chaque module la donne : forme de naissance, plus la portée
  `v_max·vie_max + |a|·vie_max²/2` (gravité, accélération), bornée par la vitesse de repos d'une traînée ;
  chaque module de force déclare sa contribution (`reach`) à la compilation. Exacte, sans retard.
- **Mesurée** quand un module ne la donne pas (`attract` à force paramétrée, `vector_field`) : la boîte
  lue avec `L` images de retard, dilatée de `v_max × L × Δt` et de `effects.bounds.margin_permille`
  (50 ‰). Le panneau le dit (`bounds: measured`). Unreal demande à l'auteur des bornes fixes pour un
  émetteur GPU (CL-1).

**La fin d'un effet.** Une instance est finie quand son émission est finie et que le majorant est nul,
ou que le compte exact lu est nul après la fin de l'émission. L'événement `effects.instance_finished`
part ; ses pages reviennent à la réserve au point de service suivant.

## 3.19 La version processeur : tranches et vol de tâches

DEC-341 Q-1 : tranches de particules, avec vol de tâches. PTC-F1 : chez Unreal, un gros émetteur reste
sur un cœur.

**Même forme, mêmes calculs.** La version processeur range l'état en tranches de 64 places, chaque
tranche en plans de mots (64 × 7 mots × 4 octets = 1 792 octets pour `Standard`), alignées sur la
ligne de cache **lue** par `t3dd_topology` (jamais supposée). Elle exécute le jeu d'instructions du
§3.9 par l'interprète de `t3dd_effects_lang`, vectorisé par les types de `t3dd_math` (`wide`, huit ou
quatre voies selon la machine lue). Mêmes fonctions transcendantes (celles de `t3dd_math`), même ordre des opérations, même
quantification, même tirage.

**Les tâches.** Le nœud `effects_sim` de la famille `effects_sim` (budget `frame.family.effects_sim.budget_permille`)
fait une tâche par groupe de `effects.cpu.tranches_per_task` tranches (16, soit 1 024 particules) ;
l'ordonnanceur les vole entre workers. Un émetteur de 10⁶ particules donne 977 tâches : il prend tous
les cœurs de l'image. La compaction stable se fait par tranche, puis une somme préfixe des comptes de
tranches par instance, sur un worker. Arènes de tâche du socle ; aucune allocation (essai
`cpu_step_allocates_nothing`).

**Le dessin d'un effet processeur sans copie.** Sur mémoire unifiée (fait lu), les tranches vivent dans
un tampon que la carte lit directement. Sur mémoire séparée, seules les tranches **écrites à ce pas**
partent par l'anneau d'envoi de `010` ; une tranche immobile ne part pas. Les rendeurs lisent le même
tampon pour toutes les vues et toutes les passes (EX-5). Unreal recopie les attributs lus par chaque
rendeur à chaque appel de collecte (PTC-F2).

**Égalité avec la carte.** Essai `cpu_gpu_same_within_ulps` : 10⁴ particules, 600 pas, sur chaque
module ; écart de position au plus `effects.test.cpu_gpu_ulps` (4 ulps du `f32` par pas, cumulés et
publiés). Écart des tirages : nul (Philox entier).

## 3.20 Le répartiteur : quand un effet change de côté

DEC-173 et `010` §3.22 : le répartiteur mesure, décide au point de service avec hystérésis, jamais une
relecture dans la même image ; DEC-174 : la physique d'effets va sur la carte sans retour.

**Ce qui a deux versions.** Le nœud `effects_sim`, par **groupe** : toutes les instances d'un même
émetteur d'un même effet. Un groupe change de côté entier.

**Le critère de bascule** (question Q-2 de la spec, laissée au design) :

- vers le processeur : la carte dépasse son budget d'effets et le processeur a de la marge, le groupe
  a moins de `effects.offload.cpu_max_particles` (32 768) vivantes, et le gain mesuré (temps carte du
  groupe) moins le coût du transfert (`état × vivantes / débit mesuré`, nul sur mémoire unifiée)
  dépasse `offload.hysteresis_ms`, pendant `effects.offload.confirm_images` images (30) ;
- vers la carte : l'inverse ; un groupe au-delà de `effects.offload.cpu_max_particles` y retourne
  toujours ;
- jamais : un effet épinglé (`offload.variant.set`, film, essai) ou un groupe dont un module n'existe que
  d'un côté (grille, fluide : carte seulement ; elles ont leur propre version processeur réduite,
  §3.42).

**Le passage, sans relecture dans la même image.** Carte vers processeur : à l'image `k`, l'état du
groupe est recopié dans l'anneau de lecture ; la carte continue ; à l'image `k + L`, le processeur reçoit
l'état du pas `S_k`, rejoue les `L` images de pas sur ses tâches (borné par son budget ; sinon la bascule
est remise), puis prend la main à un point de service ; la carte arrête. Processeur vers carte : l'état
part par l'anneau d'envoi ; la carte prend le pas suivant. L'écart visible est celui de l'égalité à
quelques ulps (§3.19). L'événement `effects.offload_moved` le dit.

**Les effets de fond** (T-EFX-29) : un effet marqué `background` dans son profil (poussière d'ambiance)
tourne comme travail de fond de `010` (`GpuJob`, file `Background`), soumis après l'image ; son
résultat est dessiné à l'image suivante (un pas de retard, déclaré par le profil).

## 3.21 Le déterminisme

DEC-201 : identique au bit près sur une machine ; entre cartes, tolérance mesurée et bornée ; chemin sans
atomiques ordonnés pour le film. EX-12 : mode complet.

**Ce design donne le déterminisme par défaut**, pas seulement en film :

| Source d'écart chez Unreal (CL-14, PTC-F11) | Ici |
|---------------------------------------------|-----|
| aléa global ou graine éteinte | Philox par instance, graine de l'entité ; graine d'un enfant par `draw::child_key` |
| ordre des survivantes | compaction stable (§3.17) |
| places des naissances | rang de naissance, aucun atomique (§3.15) |
| événements | listes compactées en ordre stable (§3.22) |
| sons rejetés dans l'ordre d'une file | demandes triées par indice de naissance (§3.23) |
| fils parallèles | les tranches ne s'écrivent pas entre elles ; les réductions sont des min et max entiers, ou des sommes entières en virgule fixe (fluides, §3.43) |
| pas variable | pas fixe de `EffectClock` ; en `lockstep`, le nombre de pas d'une image est une fonction du numéro d'image (`frame`) |
| flottants atomiques | aucun |

**Entre deux cartes** : identité à tolérance, jamais promise à l'octet (T-NON-41). Le banc
`prep-effets-determinisme` publie l'écart FLIP-image entre deux exécutions (attendu : nul) et entre deux
cartes (borne publiée).

**Le film** : horloge `lockstep`, versions épinglées (aucune bascule du répartiteur), `effects.order =
stable` forcé, file asynchrone permise (elle ne change pas les résultats). Essai
`film_run_twice_same_bits` : deux rendus image par image, empreintes égales.

**Le réseau** (T-EFX-27) : l'effet n'est jamais répliqué ; l'événement de présentation daté (`ecs`
§3.22.5) porte type, pas, place et graine ; chaque client rejoue. Un retour en arrière rejoue
l'événement avec **la même clé** : le registre des clés jouées (ici) ne le rejoue pas ; une clé disparue
fond l'instance sur `frame.effects.cancel_fade_ms`. Le serveur dédié n'a aucun module d'effets (essai
de build `server_build_has_no_effects`).

**La commande** `effects.determinism.check { instance, steps }` rend l'empreinte BLAKE3 de l'état de
l'instance à chaque pas : deux exécutions se comparent sans capture d'image.

### 3.21 bis Les classes d'état pour le film (demande de `367`)

`367` (§3.11 de `367/009`) demande la classe de chaque système à état, et `FilmCheckpoint` pour l'état
gardé sur la carte. DEC-358 : un système à état sans classe est refusé en film. Réponse, système par
système :

| Système (module) | Classe | Ce que le film en fait |
|------------------|--------|------------------------|
| émetteurs sans état, `stateless` (§3.16) (`effects`) | `pure` | évalués à l'instant depuis la graine et l'âge |
| plan des naissances, horloge `EffectClock`, reste fractionnaire, registre des clés jouées (`effects`) | `checkpointed` | rangés dans le point de contrôle des effets |
| simulation sur la carte : `effects_spawn`, `effects_update`, `effects_compact`, `effects_events` (`effects`) | `checkpointed` | `EffectsFilmCheckpoint` (ci-dessous) |
| simulation processeur par tranches (`effects`) | `checkpointed` | même point de contrôle ; le film épingle la version (§3.20) |
| retours, événements vers le jeu, sons, éclats lus (`effects`) | `checkpointed` | refaits au rejeu ; le registre des clés jouées empêche un double ; le son du film vient de la passe `audio` de `367` |
| régulateur du budget et répartiteur (`effects`) | `pure` en film | éteints en film : niveau `Full` et version épinglés (§3.21) |
| collision : rangement des collisionneurs (`effects`) | `pure` | refait depuis `physics.effects_colliders` de l'image |
| culture, grille d'extinction, dessin, distorsion (`effects_render`) | `pure` | fonction de l'état de l'image |
| éclairage par particule (`effects_render`) | `pure` en film | `effects.lighting.max_rate_divisor` forcé à 1 en film : aucun tampon gardé d'une image à l'autre |
| choix des lumières, auto-ombrage (`effects_render`) | `pure` | refaits depuis l'état de l'image |
| lumières et décalcomanies écrites par la carte (`effects_render`) | `checkpointed` | âge et place des décalcomanies dans le point de contrôle des effets ; lumières refaites à chaque image |
| effets d'écran (`effects_render`) | `pure` | fonction de l'instant de départ, de la durée et de la courbe |
| éclairs `lightning_path` (`effects`) | `pure` | forme tirée de la graine (`lightning_same_shape_from_seed`) |
| grilles de fumée et combustion, voies A et B (`effects_grid`) | `checkpointed` | `EffectsGridFilmCheckpoint` : cellules des domaines vivants, table des briques |
| fluides MLS-MPM (`effects_fluid`) | `checkpointed` | `EffectsFluidFilmCheckpoint` : particules et grille entière |
| lecture d'un cache de simulation (`effects_cache`) | `cached` | lu à l'instant (§3.44) |
| planches cuites (`effects_render`) | `pure` | assets |

**Les points de contrôle.** Chaque module implémente `FilmCheckpoint` de `367` (`367/010` ligne 174)
une fois. `write` lit la carte **hors temps réel** (la relecture est permise en film seulement) : pages
vivantes de la réserve, fiches et état d'instance, compteurs ; `read` les remet sur la carte avant le
rejeu. Octets par point de contrôle : environ l'état vivant (36 Mo pour 10⁶ particules `Standard`, partie
018 §6). Essai `film_frame_n_alone_equals_frame_n_in_order` de `367` avec un effet de chaque classe.

