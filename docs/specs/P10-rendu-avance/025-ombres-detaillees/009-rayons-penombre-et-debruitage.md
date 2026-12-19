# Ombres détaillées — 3.21 à 3.30 : rayons, pénombre, débruitage par `022`, ombre lointaine, milieux, brevets (partie 3/5)
Index : [Sommaire et validation](006-ombres-detaillees-sommaire-et-validation.md)

Modules `shadows_rays` et `shadows_far_field` ; étages a et b de la pénombre dans `shadows_pages`.
Sources propres à cette partie : `001` §4.1 point 9, §13, CL-12, CL-16 ; `003` §2.4 à §2.7, §2.10 ;
`005` §2.3 à §2.6, §3.

### 3.21 Le barreau `rays` : un rayon par tirage, sous budget (DEC-160, T-RND-30)

**Ce qu'il fait.** Une lumière locale au barreau `rays` n'a pas de carte. Son ombre est un rayon tiré
du point vers la lumière, au moment où `015` éclaire ce point avec elle.

**Qui choisit les points et les lumières.** `015` le fait déjà (§3.24, §3.28 de `015`). Au-delà de son
seuil, il tire `S` lumières par pixel dans son arbre (descente selon l'importance). Pour chaque tirage
dont la lumière est au barreau `rays`, ce design trace **un** rayon. Sous le seuil (mode exact), chaque
lumière au barreau `rays` reçoit un rayon pour une fraction des pixels de l'image, en damier tournant
de `shadows.rays.pixel_rate` (1, ½ ou ¼), complétée par le mode `shadows` du débruiteur commun de `022`. Aucun choix n'est gardé d'une
image à l'autre ni d'un pixel à l'autre : chaque image tire à neuf (DEC-149, `T-NON-1`).

**Le budget.** `shadows.rays.per_pixel` borne le nombre moyen de rayons par pixel et par image pour
toutes les lumières au barreau `rays`. Le coût mesuré des rayons compte dans le budget de temps unique
de `024`. Au-delà, la lumière la moins importante descend vers `contact` (règle de `024` §3.12), dite.

**Les chemins** (table du §3.7) :

| Chemin | Comment | Prix |
|--------|---------|------|
| `hardware` | requête de rayons dans la structure d'accélération partagée de `022`, par sa bibliothèque `gi_trace.slang` ; le rayon d'ombre lit **le bit de masque « ombre »** de chaque instance (bits par instance et par sorte de rayon, R-OM-9) : un casseur de sorte `none` (`024` §3.19) n'a pas ce bit ; aucun objet n'est retiré de la structure ; le feuillage est tracé (§3.29) | rapide avec une unité dédiée (Apple9, DXR) ; lent sans (machine de mesure, Apple8) |
| `field` | marche dans le champ de distance global de `022` vers la lumière ; ombre douce approchée, pénombre par l'angle de la source | toute carte avec du calcul ; détail limité par le pas du champ |
| bloqué | aucun des deux | la lumière prend `contact`, dit |

`shadows.rays.path = auto` prend `hardware` si la capacité existe et si la table mesurée de `369` ne
le refuse pas à ce niveau ; sinon `field` ; sinon bloqué. Question Q-OM-1 sur `field` (§13.4).

**Le segment couvert.** Le rayon part après la longueur de contact de la lumière (le contact de `024`
couvre déjà le début) et s'arrête à `shadows.rays.max_distance_m` ou à la lumière. Décalage le long de
la normale : `shadows.rays.normal_offset_m`.

| Unreal fait | Nous faisons | Gain attendu | Banc |
|-------------|--------------|--------------|------|
| cartes virtuelles pour les lumières locales nombreuses : la réserve sature (4 Go cités), puis cartes réservées au soleil (`003` §2.1) | atlas d'abord (`024`), rayon tiré sous budget ensuite, champ de distance sans rayons matériels | ombre pour 2 000 lumières sans saturer la mémoire | B-om-6 (ms, erreur contre référence, mémoire) |
| système de lumières nombreuses (MegaLights) : exige les rayons matériels ; ombre par rayons dans une scène simplifiée, ou par carte virtuelle au prix d'un coût par lumière ; soleil pris en charge mais éteint par défaut, qualité liée à la scène de rayons au loin (documentation d'Unreal, `005` §2.7) | rayons sous budget, champ de distance sans rayons matériels, pages pour le soleil et les héros | même nombre de lumières sans rayons matériels ; soleil net au loin | B-om-6 et `cmp-ombres`, à niveau égal, MegaLights allumé, soleil compris |

### 3.22 Le segment « rayon » de la visibilité (T-RND-35)

**L'ordre.** La fonction `shadow_visibility` de `024` évalue trois segments, du point vers la lumière :

1. **écran** : le contact de `024` (§3.16 de `024`) ;
2. **carte** : le barreau de la lumière (pages, tranche, case), avec son filtre et ses étages de
   pénombre (§3.23) ;
3. **rayon** : le masque de rayons de la lumière (§3.24), s'il existe pour ce pixel.

Le résultat est le **produit** des trois, puis des transmittances de `024` (couleur, air, nuages,
horizon). Pour une lumière au barreau `rays`, le segment « carte » vaut 1. Pour une lumière à pages
avec l'étage c (§3.23), le segment « rayon » **remplace** le segment « carte » sur les seuls pixels
incertains ; ailleurs la carte sert seule.

**Sans pixel** (requête des sondes de `370`, du volume de froxels) : le segment « rayon » n'existe pas.
La lumière au barreau `rays` répond par le champ de distance si le module est pris, sinon par 1, et le
dit par le drapeau de sortie de `024` (R-LI-7 de `370`). Essai `rays_rung_answers_without_pixel`.

**Brevet US 11,004,254 (NVIDIA).** La revendication 1 estime par la carte la touche d'un rayon sur la
géométrie à test alpha, joint ce tampon au tampon « opaque » (ou les combine par `min`), puis envoie le
tout au débruiteur. Ici : aucun rayon n'interroge la carte ; le mode `shadows` de `022` ne reçoit que le
résultat des rayons ; la carte se multiplie **après** le débruitage, dans la fonction de visibilité.
Règle de garde : aucun lot ne joint un résultat de carte au signal envoyé au débruiteur. Le conseil
relit (DEC-161).

### 3.23 La pénombre en étages (T-RND-36)

Une ombre vraie est nette au contact et large loin de l'occulteur. `024` donne une pénombre de rayon
fixe en mètres (`LightShadow::penumbra_m`) : c'est l'étage 0. Ce design ajoute trois étages, choisis
par `shadows.penumbra.mode` (valeur par niveau) et limités aux lumières à pages ou à masque.

| Étage | Pour | Comment | Source |
|-------|------|---------|--------|
| 0 `fixed` | toutes | filtre de `024` | `024` §3.17 |
| a `blocker` | lumières à pages | recherche d'occulteurs sur un niveau grossier de la carte (`shadows.penumbra.blocker_taps` prises) ; la distance moyenne des occulteurs et la taille de la source (`LightSource` de `015` : rayon, angle du soleil) donnent la largeur ; le filtre de `024` prend cette largeur au lieu de la fixe | PCSS, Fernando 2005 (`003` §2.5) |
| b `map_rays` | lumières à masque, pixels incertains | `shadows.penumbra.map_rays` rayons vers des points de la source, marchés **dans la carte à pages** (`shadows.penumbra.map_ray_steps` pas), arrêt anticipé en ombre ou en lumière franche ; extrapolation de la pente derrière l'occulteur | Unreal (barre, `001` §13) ; Blender (`005` §2.1) |
| c `scene_rays` | lumières héros à masque, pixels incertains, capacité de rayons | rayons de la scène (§3.21, chemin `hardware`) vers des points de la source | `003` §2.5 ; AMD Hybrid Shadows |

Les étages b et c écrivent le masque de rayons (§3.24) ; l'étage a reste dans la fonction de
visibilité, sans masque. Unreal lance ses rayons dans la carte pour **chaque** pixel et chaque lumière
de la cellule, à chaque image (`001` §4.1 point 9, §10).

### 3.24 Le masque de rayons et le classement des tuiles

**Les lumières à masque.** Par vue, au plus `shadows.penumbra.max_lights` lumières reçoivent un masque :
les lumières à pages les mieux rangées par `024`, plus toute lumière au barreau `rays`. Le masque est
une texture de la vue, **8 bits par lumière**, quatre lumières par texel RGBA8, comme le masque de
contact de `024` (§3.16). Aucun empaquetage à 4 bits (Unreal : 4 bits, 16 lumières, `001` VSM-F10).

**Le classement.** Avant tout rayon, une passe découpe l'écran en tuiles de `shadows.penumbra.tile_px`
pixels de côté. Pour chaque lumière à pages à masque, elle fait la recherche d'occulteurs de l'étage a
et range chaque pixel : **éclairé sûr** (aucun occulteur), **ombré sûr** (tous les occulteurs, pénombre
nulle), **incertain** (les deux). Une tuile sans pixel incertain ne lance aucun rayon. Seuls les pixels
incertains reçoivent les étages b ou c. Idée publiée par AMD (FidelityFX Hybrid Shadows, MIT, `003`
§2.5) ; ici, le classement vient de la **seule** carte à pages, par le minimum et le maximum de ses
niveaux.

**Brevet US 8,872,824 (NVIDIA, fin prévue 2032-11-07).** La revendication 1 rend une **seconde** carte
avec des triangles **agrandis** et déclare « peu sûr » un pixel dont les deux texels diffèrent. Ici : une
seule carte, aucun triangle agrandi, un classement par recherche d'occulteurs. Le conseil relit.

### 3.25 Le gel de la pénombre (EX-11, VSM-F11)

**Bruit fixe.** Les points tirés sur la source viennent du bruit bleu fixe de `024` (texture CC0 de
Christoph Peters), indexé par le pixel et par un compteur d'échantillon. À vue immobile, le compteur
avance d'image en image. Quand la vue bouge, il suit la gigue de `032`, pour que l'agrandisseur
l'intègre.

**Accumulation puis arrêt.** À vue, lumière et région immobiles, le mode `shadows` de `022` accumule.
Après `shadows.penumbra.freeze_after_ms` d'immobilité, la version du masque ne bouge plus : aucune
passe de classement, de rayons ni de débruitage. Le masque est relu tel quel. Le défaut de ce réglage
est la durée d'historique du mode `shadows`, lue chez `022` : l'arrêt vient quand l'historique est plein.
Unreal relance ses rayons à chaque image avec un bruit neuf (`001` CL-16). Essai
`still_penumbra_stops_tracing` ; banc B-om-7 (part qui scintille à l'arrêt = 0).

### 3.26 Ce qui se débruite : l'ombre seule, en rapport

Le débruiteur ne voit jamais la lumière ni la couleur. Il reçoit, par pixel et par lumière à masque,
la **visibilité** estimée par les rayons : la part des rayons non bloqués. L'éclairage de la surface
reste celui de `015`, sans ombre, souvent analytique et sans bruit (lumières à surface par LTC, `015`
§3.26). La couleur finale est éclairage × visibilité débruitée. Idée publiée : Heitz, Hill, McGuire,
I3D 2018 (`003` §2.5, `005` §2.3) ; débruiter l'ombre seule ne floute pas les textures.

### 3.27 Le débruitage : le mode `shadows` de `022` (DEC-303 (4), T-RND-37)

**Ce design n'écrit aucun débruiteur.** Le seul cadre de débruitage est celui de `022` : crate
`t3dd_denoise`, mode `shadows` (§3.31 de `022`). Ce design **demande** ce mode (R-OM-9, réponse à
R-EG-11 de `022`). Il dit ses entrées, ses valeurs par niveau et les règles de brevets qu'il exige.
La forme du filtre, l'historique et la borne de l'historique appartiennent à `022`.

**Les entrées envoyées au mode `shadows`.**

| Entrée | Forme | D'où |
|--------|-------|------|
| visibilité tracée | un canal par lumière à masque, 8 bits (16 bits au niveau `unbounded`) | étages b et c, barreau `rays` (§3.21, §3.23) |
| pixels à traiter | liste des tuiles incertaines | classement (§3.24) |
| profondeur, normale, vitesse | tampons de la vue | `014` |
| coupures d'historique | par pixel ou en entier | `032` §3.15 ; changement de version de la lumière (§3.6) |

**Ce qui n'est jamais envoyé.** Aucune distance à l'occulteur (`hit_distance`) ; aucune forme ni taille
de la source ; aucun résultat de carte (§3.22).

**Les valeurs par niveau demandées à `022`** (réglages déclarés par `t3dd_denoise`, espace `gi.denoise.*`,
R-OM-9). L'historique se compte **en temps**, comme tout le cadre de `022`.

| Grandeur du mode `shadows` | `minimal / low / medium / high / unbounded` | Banc |
|----------------------------|---------------------------------------------|------|
| durée d'historique (ms) | — / — / 150 / 200 / 400, à mesurer | B-om-12 |
| passes spatiales du pixel jeune | — / — / 3 / 4 / 5, à mesurer | B-om-12 |
| passes spatiales du pixel vieux | — / — / 1 / 1 / 2, à mesurer | B-om-12 |
| précision de la visibilité | — / — / 8 bits / 8 bits / 16 bits | B-om-12 |

**Les règles de brevets demandées au mode `shadows`** (lecture du 2026-12-19, étude `005` §3 ; pas un
avis juridique). `022` les porte dans son texte ; ce design les rappelle pour son conseil.

| Brevet | Ce qu'il revendique | Règle demandée à `022` (R-OM-9) |
|--------|---------------------|---------------------------------|
| US 10,740,954 et famille (NVIDIA, fin prévue 2039) | un noyau **anisotrope** dont la taille vient de la coupe d'un **cône de lumière** à la **distance de l'occulteur**, projetée vers la caméra | noyau isotrope ; aucun rayon de noyau tiré de la distance à l'occulteur ni de la forme de la source (`022` §3.31 l'écrit) |
| US 11,600,036 et famille (NVIDIA) | une plage de l'historique tirée du **premier et du second moment** | borne de l'historique par minimum et maximum du voisinage, jamais par moments gardés |
| US 11,004,254 (NVIDIA) | §3.22 | le mode ne reçoit que les rayons |

Ces règles coûtent sans doute de la netteté au bord des pénombres larges. B-om-12 la mesure. La
question Q-OM-2 (§13.4 de `011`) est posée **une seule fois**, pour `022` et pour ce design.

**Les étalons du banc B-om-12** (hors du moteur livré) :

| Étalon | Ce qu'il est | Licence et place |
|--------|--------------|------------------|
| débruiteur d'ombre de FidelityFX (AMD) | débruiteur spatio-temporel d'un masque d'ombre, un rayon par pixel ; dernier dans le SDK 1.1.4 ; les effets du SDK 1 sont obsolètes depuis le SDK 2.0.0 (`005` §2.6) | MIT ; dans `bench/` seulement |
| FSR Ray Regeneration (AMD) | débruiteur par apprentissage ; signal « visibilité de la lumière dominante » ; Radeon RX 9000, D3D12, Windows 11 (`005` §2.6) | licence à lire au lot L13 ; étalon local |
| débruiteur du système de `022` (agrandisseur débruitant, `022` §3.33) | outil du fabricant de la carte | selon `022` |
| SIGMA (NVIDIA) | débruiteur d'ombre de référence | licence refusée (`003` §2.6) ; étalon local, hors du dépôt |

### 3.28 L'ombre lointaine par champ de distance (T-RND-39, module `shadows_far_field`)

**La place.** `024` donne au soleil, après ses tranches ou ses pages, la tranche `far` (carte en
roulement), puis l'horizon du terrain (`030`). Ce design ajoute une **méthode** de la tranche `far` :
`shadows.sun.far.method = map | field | map_then_field` (réglage déclaré par ce module, dans l'espace de nom de `024`).

**Comment.** Au-delà de la portée de la carte `far` (ou à sa place), une marche dans le champ de
distance global de `022`, vers le soleil, à `shadows.far_field.resolution_share` de la définition de
rendu, avec une ouverture de cône égale au demi-angle du soleil (`CelestialLight::angular_diameter_deg`
de `024`). La plus petite distance rencontrée, divisée par la distance parcourue, donne la pénombre. Un
suréchantillonnage guidé par la profondeur remonte à la pleine définition. Au plus
`shadows.far_field.steps` pas, jusqu'à `shadows.far_field.distance_m`.

**Le gel.** Le résultat se garde. Il se refait seulement si le pas du soleil, la caméra (au-delà de
`shadows.far_field.camera_step_m`) ou une région du champ changent.

**Ce qui est mieux.** Unreal précalcule un champ par maillage, hors de l'exécution, et le relit à
demi-définition (`003` §2.7). Ici, aucun précalcul de plus : le champ global existe déjà pour la lumière
indirecte (DEC-349). Banc B-om-5 : champ contre niveau grossier de pages, ms, erreur et scintillement de
1 à 40 km.

### 3.29 Les milieux et les cas particuliers

| Récepteur ou casseur | Ce qui se passe avec les pages et les rayons |
|----------------------|-----------------------------------------------|
| brouillard, volume de froxels (`024` §3.48) | `shadow_visibility` avec le drapeau `VOLUME` lit le niveau grossier des pages (toujours demandé, §3.13) ; aucun masque, aucun rayon |
| translucides éclairés par pixel (`024` §3.55) | lisent les pages ; une page porte une case de transmittance colorée quand la lumière en a une (`LightShadow::colored_translucency`), tracée comme `024` §3.18, à la même part de définition. Piste : une carte d'ombre profonde à pas choisis par importance (« Importance Deep Shadow Maps », citée comme parue dans Computer Graphics Forum en 2025 ; **non vérifié** : aucune notice trouvée le 2026-12-19). Banc B-om-16 : case de transmittance contre carte profonde, ms, mémoire, FLIP sur fumée dense et vitres |
| surface de l'eau | marquée comme une couche transparente (§3.13) |
| cheveux (`371`) | le proxy `proxy` de `371` (§3.17 de `371`) se dessine dans les pages comme un casseur `simplified` ; l'auto-ombre reste celle de `371` |
| feuillage à test alpha, feuillage mince | se trame dans les pages avec son masque (`024` §3.19). Il est **tracé** aussi : `shadows.rays.alpha_test = omm` par défaut quand la capacité « opacity micromap » existe (`022` les construit, R-OM-9) : le matériel tranche presque tous les texels sans programme ; le reste prend le test alpha. Sans la capacité : `any_hit` (test alpha par programme) au niveau `unbounded`, `opaque` (feuille pleine) en dessous. Banc B-om-15 « feuillage tracé ». Le marquage prend aussi la face éclairée de dos (§3.13) |
| fumée et volumes de `026` | la densité des effets s'écrit dans le volume transitoire de `024` (`026` §3.34) ; le brouillard, les translucides et les surfaces opaques reçoivent leur ombre par ce volume. Elle **n'entre pas** dans les pages ni dans la structure de rayons : une page garde une profondeur, pas une densité. Les particules opaques (débris, cailloux) sont des casseurs ordinaires et se dessinent dans les pages |
| casseurs figés de `030` (plantes au repos) | entrent dans la couche statique des pages comme dans celle de `024` (§3.14 de `024`) |
| personnages par capsules (`370`) | `body_direct_shadow` se multiplie dans `shadow_visibility` selon `370` ; ce design ne change rien |
| sondes de `370` (requête sans pixel) | pages et champ lointain répondent ; voir §3.22 |

### 3.30 Les brevets : ce que ce design évite, en un tableau

Lecture du 2026-12-19, détail dans l'étude `005` §3. Le conseil relit avant les lots qui codent ces
parties (DEC-161) ; la porte est dans §13.

| Brevet | Partie touchée | Voie de ce design | Section |
|--------|----------------|-------------------|---------|
| US 10,740,954 (NVIDIA) | mode `shadows` de `022` | règle demandée à `022` : noyau isotrope, sans distance à l'occulteur (R-OM-9) | §3.27 |
| US 11,600,036 (NVIDIA) | mode `shadows` de `022` | règle demandée à `022` : borne par minimum et maximum (R-OM-9) | §3.27 |
| US 11,004,254 (NVIDIA) | segment rayon | aucun tampon de carte joint au signal débruité | §3.22 |
| US 8,872,824 (NVIDIA) | classement des tuiles | une carte, recherche d'occulteurs | §3.24 |
| US 12,675,946 (Tencent) | sélection des casseurs par niveau du soleil | lecture partielle ; au conseil avant le lot L4 ; même demande pour les tranches de `024` (R-OM-12) | §3.17 |
| US 12,746,467 (Activision) | biais au débordement | biais par lumière, par rang | §3.15 |
| US 12,315,068, US 11,908,062 (Warner) | réserve de pages | aucune compression d'une page (règle de `024` §3.15 étendue aux pages) | §3.11 |
