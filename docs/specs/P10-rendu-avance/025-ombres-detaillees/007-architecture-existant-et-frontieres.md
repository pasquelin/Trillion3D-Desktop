# Ombres détaillées — 3.1 à 3.8 : frontières, modules, échelle, ordre, compteurs, chemins, machines, vues (partie 1/5)
Index : [Sommaire et validation](006-ombres-detaillees-sommaire-et-validation.md)

### 3.1 Vue d'ensemble

```text
 point de service (processeur)                        carte graphique, dans l'image
 ─────────────────────────────                        ─────────────────────────────────────────────
 versions de 024 + versions des pages ──rien changé──▶ aucune passe ; la visibilité relit l'état gardé
        │ changé
        ▼
 matrices des niveaux (f64 → relatif caméra)          profondeur de 014
 rang et barreau de 024 (pages, rays inclus)  ──▶  [marquage temporel] ─▶ [priorité + allocation]
                                                        │                        │
                                                        ▼                        ▼
                                                   [sélection des casseurs par page] ─▶ [rendu des pages :
                                                        compute_min32 | hardware_views | sparse | tile_memory]
                                                        ─▶ [hiérarchie de profondeur des pages sales]
                                                   [classement des tuiles (pénombre)] ─▶ [rayons : carte, scène, champ]
                                                        ─▶ [mode `shadows` du débruiteur de `022`] ─▶ masque de rayons
 015 `shade` appelle shadow_visibility (024) ─▶ lit pages, masque de rayons, champ lointain (ce design)
```

Tout ce que ce design ajoute se lit par la fonction `shadow_visibility` de `024` (§3.10 de `024`).
Aucun appelant ne change : l'éclairage, le brouillard, les translucides et les sondes de `370` lisent
la même fonction.

### 3.2 Ce que ce design ajoute, garde et remplace

| Chose | Propriétaire | Ce que ce design en fait |
|-------|--------------|--------------------------|
| table des ombres (`ShadowRecord`, 32 octets), `LightId`, `LightShadow` | `024` | les lit ; demande deux précisions de sens pour les barreaux neufs (R-OM-1, R-OM-2) |
| échelle par lumière, fondu, distance de raccord | `024` §3.11 | ajoute la valeur `Rays` et emploie `Pages` (R-OM-1) ; même fondu, même raccord |
| budget de temps et de mémoire, descente rang par rang | `024` §3.12 | y compte la réserve de pages, les pages redessinées, les rayons et le débruitage ; ajoute des pas de descente dans le barreau `pages` (§3.15) |
| tranches du soleil, cache défilant, région sale | `024` §3.13, §3.14 | les garde pour toute lumière qui n'a pas `pages` ; reprend la région sale et le pas du soleil |
| atlas des locales, octaèdre | `024` §3.15 | le garde ; une petite lumière descend de `pages` vers lui |
| contact à l'écran, bruit bleu fixe | `024` §3.16 | le garde comme premier segment ; reprend la même texture de bruit |
| filtre et pénombre en mètres, biais | `024` §3.17 | le filtre fixe reste l'étage 0 ; ce design ajoute les étages a, b, c (§3.23) |
| ombres colorées des translucides | `024` §3.18 | une page porte aussi une case de transmittance quand la lumière en a (§3.29) |
| bits d'ombre des matières (`complete`, `simplified`, `none`) | `024` §3.19, `015` | les lit pour la sélection des casseurs et pour la structure de rayons (§3.17, §3.21) |
| compteurs de version | `024` §3.10 bis | ajoute des compteurs par carte à pages, par bloc et par masque (§3.6) |
| ombres figées, ombre par capsules | `370` | aucun recouvrement : l'ombre figée est un barreau fourni à `024` (R-LI-12) ; ce design ne la touche pas |
| valeurs par niveau | `369` | ce design donne ses valeurs (§9) ; il demande l'enveloppe mémoire (R-OM-8) |
| arbre de lumières, tirages | `015` §3.24, §3.28 | le barreau `rays` reçoit un rayon par tirage (§3.21) |
| structure d'accélération partagée, opacity micromaps, champ de distance, cadre de débruitage (`t3dd_denoise`, mode `shadows`) | `022` | les lit et demande le mode `shadows` ; n'écrit aucun débruiteur (R-OM-9, R-OM-10) |
| grappes et vues multiples de rendu | `021` | lui demande des vues d'ombre « profondeur seule » (R-OM-11) |
| proxy d'ombre des cheveux | `371` | se dessine dans les pages comme tout casseur `simplified` (§3.29) |

**Ce que ce design remplace dans `024`.** Rien n'est retiré. Pour une lumière dont le barreau
courant est `pages`, la tranche ou la case de `024` n'est pas dessinée : elle n'existe que pendant
un fondu de barreau (`024` §3.11). Au-delà de la distance de raccord, la tranche `far` reste si son
réglage la garde (`024` OCI-INV-4).

### 3.3 Modules et crate (DEC-101)

Crate : `t3dd_virtual_shadows` (existante, vide ; couche 3, P10). Trois modules au choix du projet.
Chacun dépend du module `shadows` de `024`.

| Module | Contenu | Dépend aussi de | Pris par défaut dans un nouveau projet |
|--------|---------|-----------------|----------------------------------------|
| `shadows_pages` | barreau `pages`, marquage, réserve, rendu des pages, étages a et b de la pénombre | — | oui pour un projet de bureau ; non pour un projet mobile ou web, où l'atlas et les tranches suffisent aux niveaux bas (le choix reste ouvert) |
| `shadows_rays` | barreau `rays`, segment « rayon », étage c de la pénombre, masque de rayons, demande du mode `shadows` du débruiteur | le module de `022` qui porte la structure d'accélération, ou celui qui porte le champ de distance ; le module `gi_denoise` de `022` (noms fixés par `022`) | oui pour un projet de bureau |
| `shadows_far_field` | ombre lointaine du soleil par le champ de distance | le module du champ de distance de `022` | non : il suit le module du champ |

**Non pris.** Ses commandes, ses réglages et le composant `PagedShadow` n'existent pas. Une scène qui
nomme `PagedShadow` se charge ; le composant est gardé tel quel et dit par `scene.load`. Une lumière
qui demande `pages` ou `rays` voit ce barreau **bloqué**, avec la raison `PagesNotInThisBuild` (déjà
prévue par `024`) ou `RaysNotInThisBuild` (R-OM-1), et prend son barreau suivant.

**Pris mais éteint.** `shadows.pages.enabled = faux` ou `shadows.rays.enabled = faux` : aucune
réserve allouée, aucune passe, aucun pipeline préparé au-delà des variantes déjà au cache. Essai
`disabled_module_costs_nothing` (octets de la carte et passes = 0).

### 3.4 L'échelle complétée (DEC-160)

`024` réserve le barreau `pages`. Ce design ajoute le barreau `rays` (R-OM-1). Le champ de barreau
de la table des ombres tient sur 3 bits : 8 valeurs, toutes prises (`pages`, `cascades`, `atlas`,
`atlas_slow`, `far`, `rays`, `contact`, `none`).

| Barreau | Pour | Ce qu'il fait | Propriétaire |
|---------|------|---------------|--------------|
| `pages` | soleil, lumières héros, lumières de rang haut | carte virtuelle à pages (§3.9 à §3.20) | ce design |
| `rays` | toute lumière locale, après l'atlas | un rayon d'ombre par tirage de `015`, sous budget (§3.21) | ce design |
| les autres | — | `024` §3.11 | `024` |

**Échelles par défaut** (réglables par lumière, `LightShadow::ladder`) :

| Lumière | Échelle par défaut avec les modules pris |
|---------|------------------------------------------|
| directionnelle | `pages` → `cascades` → `far` → `contact` → `none` |
| directionnelle, niveau `unbounded`, option `shadows.rays.sun` | `pages` → `rays` → `cascades` → `far` → `contact` → `none` ; le soleil reçoit aussi l'étage c de la pénombre (§3.23) |
| locale héros (`LightShadow::hero`) | `pages` → `atlas` → `atlas_slow` → `rays` → `contact` → `none` |
| locale | `atlas` → `atlas_slow` → `rays` → `contact` → `none` |

Une locale non héros monte à `pages` seulement si elle est parmi les `shadows.pages.max_lights`
lumières les mieux rangées par `024` (§3.12 de `024`) **et** si son échelle contient `pages`.
`PagedShadow::allow_pages` (défaut vrai) permet à l'auteur de l'interdire.

**Le soleil au barreau `rays`.** Au niveau `unbounded` seulement, `shadows.rays.sun` (faux par défaut)
permet au soleil de prendre `rays` après `pages`. Le rayon suit la direction du soleil, avec un point
tiré dans son disque (`CelestialLight::angular_diameter_deg` de `024`). Il n'existe que si le chemin
`hardware` existe. Au loin, la tranche `far` et le champ lointain (§3.28) répondent. B-om-6 et
`cmp-ombres` le comparent au soleil du système de lumières nombreuses d'Unreal.

**Les pas de descente à l'intérieur de `pages`.** Le budget de `024` fait descendre la lumière la
moins importante d'un pas. Dans `pages`, un pas est **un niveau de biais de résolution de plus**
pour cette lumière seule, jusqu'à `shadows.pages.bias_max`. Au-delà, la lumière passe au barreau
suivant, avec le fondu de `024`. Aucun facteur commun à toutes les lumières (voir §3.15).

**La bascule.** Mêmes règles que `024` §3.11 : fondu de `shadows.method.blend_images` images, deux
barreaux lus pendant le fondu, aucune recompilation. Les variantes des barreaux neufs entrent dans le
même pipeline par une branche uniforme par lumière.

### 3.5 L'ordre de l'image

Les passes se déclarent au graphe de `012`, dans les sections de `014`. Chaque passe n'est
enregistrée que si un compteur l'exige (§3.6).

| Étape | Après | Avant | Passe(s) |
|-------|-------|-------|----------|
| 1 | profondeur et normales de la vue (`014`) | 2 | `pages_mark` : tuiles d'écran changées seulement |
| 2 | 1 | 3 | `pages_allocate` : priorité, réserve, propagation des niveaux présents |
| 3 | 2 ; journal des changements de `014` | 4 | `pages_invalidate`, `pages_prepare` (effacement, recopie statique vers mobile) |
| 4 | 3 | 5 | `pages_select_casters` puis `pages_render_*` (un chemin, §3.17) |
| 5 | 4 | 6 | `pages_depth_pyramid` : pages sales seulement |
| 6 | 5 ; vitesse de `014` | 7 | `penumbra_classify` (tuiles incertaines des lumières à masque) |
| 7 | 6 ; structure de `022` | 8 | `shadow_rays` : rayons de la carte (étage b), de la scène (étage c, barreau `rays`) |
| 8 | 7 ; coupures de `032` | 9 | mode `shadows` du débruiteur commun de `022` (`t3dd_denoise`), sur les tuiles incertaines ; passe de `022`, enregistrée par ce module |
| 9 | 8 | — | `shade` de `015` lit tout par `shadow_visibility` |

L'étape 7 peut aller sur la file asynchrone de calcul si le graphe le décide (`012`). Le marquage ne
peut pas précéder la profondeur de la même image ; les pages demandées par une tuile découverte sont
donc servies dans l'image même, jamais une image plus tard.

### 3.6 Les compteurs de version

Même règle que `024` §3.10 bis : un propriétaire par compteur, monté au point de service, lu par le
processeur avant l'image. Aucun ne dépend d'un compte que seule la carte connaît.

| Compteur | Monté quand | Lu par |
|----------|-------------|--------|
| version de la carte à pages d'une lumière | la lumière bouge, change de forme, de portée, de barreau, de biais ; le soleil change de pas | marquage, rendu des pages de cette lumière |
| version d'un niveau du soleil | son centre calé avance d'une page ; le soleil change de pas | marquage et rendu de ce niveau |
| version de la vue pour le marquage | la caméra passe `shadows.pages.mark_camera_step_m` ou tourne de `shadows.pages.mark_camera_step_deg` ; une tuile d'écran change (fait de `014`) | `pages_mark` |
| version d'une région de scène | `014` §3.21 (existant) | `pages_invalidate` |
| version du masque de rayons d'une lumière | la vue, la lumière ou une région de sa portée change ; l'accumulation n'est pas finie | `penumbra_classify`, `shadow_rays`, débruitage (mode `shadows`) |
| version de la réserve | un réglage `r` change sa taille ou son format | recopie hors de l'image (§3.11) |

**La règle du gel.** Si aucune version ne bouge, aucune des neuf étapes ne s'enregistre. La fonction
de visibilité lit la réserve, la table et le masque de l'image d'avant, qui sont des ressources
gardées. Essai `still_scene_records_no_page_pass` ; banc B-om-1.

### 3.7 La table des chemins (DEC-142, DEC-148)

Chaque capacité se lit au démarrage par `P2/010`. Une capacité absente bloque son chemin, le dit, et
le chemin suivant sert. Aucun chemin n'est remis à plus tard.

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| `min` atomique 32 bits sur image ou tampon (`compute_min32`) | UAV typé `R32_UINT`, `InterlockedMin` | image `r32ui`, `imageAtomicMin` (noyau) | atomiques sur texture dès Apple6 ; sur tampon partout | kit, non lu | WebGPU : tampon seulement (`005` §2.5) | `hardware_views` | conçu sans être mesuré |
| tramage matériel vers plusieurs vues (`hardware_views`) | instanciation de vues | multivue (noyau 1.1) | amplification de sommets (Apple6, 8 vues au plus) | kit, non lu | — | une passe par lot de pages, découpe par fenêtre | conçu sans être mesuré |
| ressources éparses (`sparse`) | ressources réservées, paliers lus | liaison éparse | éparses de profondeur dès Apple8 | kit, non lu | absent | table dans le shader | option, B-om-3 |
| mémoire de tuile (`tile_memory`) | absent sur la plupart des cartes | sous-passes et attaches transitoires sur GPU à tuiles | blocs d'image et attaches sans mémoire | kit, non lu | — | `compute_min32` | option, B-om-13 |
| requêtes de rayons (barreau `rays`, étage c) | DXR 1.1 | requête de rayons KHR | requêtes de rayons dès Apple6 ; unité dédiée dès Apple9 (`005` §2.4) | kit, non lu | WebGPU : absent | marche dans le champ de distance de `022`, sinon `contact` | conçu sans être mesuré |
| opacity micromaps (feuillage tracé, `alpha_test = omm`) | DXR palier 1.2 (`D3D12_RAYTRACING_TIER_1_2`) | `VK_EXT_opacity_micromap`, promue en `VK_KHR_opacity_micromap` | aucun équivalent lu (**non vérifié**) | kit, non lu | WebGPU : absent | `any_hit` au niveau `unbounded`, sinon `opaque` (§3.29) | conçu sans être mesuré ; B-om-15 |
| champ de distance global (`022`) | calcul | calcul | calcul | kit, non lu | selon l'export de `022` | tranche `far` de `024` | conçu sans être mesuré |

« PlayStation : non lu » : le kit n'est pas accessible ; le chemin est écrit sur les mêmes
capacités et reste bloqué et visible tant qu'aucune lecture ne le confirme (DEC-142). La ligne
« `min` 32 bits sur image » et la ligne « opacity micromaps » manquent à la table de `P2/010` :
demande R-OM-7.

**Le choix au démarrage.** `shadows.pages.raster_path = auto` prend, dans l'ordre : le chemin forcé
par réglage s'il est permis ; sinon, par niveau, le chemin que la table mesurée de `369` désigne ;
sinon `compute_min32` pour les triangles plus petits que `shadows.pages.compute_triangle_px` et
`hardware_views` pour les autres. Le chemin pris se lit par `shadows.pages.status`.

### 3.8 Très petite et très grosse machine ; vues multiples

**Très petite machine** (GPU intégré modeste, mobile bas, une seule file) : au niveau `minimal` et
`low`, `shadows.pages.max_lights = 0` et `shadows.pages.sun = off` : aucune page, aucune réserve.
Les ombres sont celles de `024`. Le barreau `rays` est absent sans capacité de rayons ni champ. Le
coût du module pris et éteint est nul (§3.3).

**Très grosse machine** (GPU séparé de pointe, unité de rayons, beaucoup de mémoire dédiée) : au
niveau `unbounded`, taille virtuelle de 32 768 texels, réserve dimensionnée par la mémoire dédiée lue
au démarrage, `shadows.pages.max_lights` à 64, rayons de la scène pour toutes les lumières à masque.
Rien n'est plafonné en dur : chaque borne est un réglage (DEC-141).

**Plusieurs GPU.** Une réserve par appareil. Une lumière vit dans une seule réserve. Le soleil vit
sur l'appareil qui rend la vue principale. Aucune page ne passe d'un appareil à l'autre dans
l'image. **inférence** (`003` §4) ; aucune source publiée ; banc de plateforme à écrire quand
`multi_gpu` sera mesuré.

**Vues multiples (Q-9).**

| Chose | Partagée ou par vue | Règle |
|-------|---------------------|-------|
| réserve de pages, blocs de feuilles | partagée par appareil | une seule réserve |
| niveaux emboîtés du soleil | par vue, avec le partage de `024` §3.20 | deux vues proches (`shadows.views.share_distance_m`, `shadows.views.share_angle_deg`) partagent les niveaux de la première |
| carte d'une lumière locale | partagée | chaque vue marque ses pages dans la même carte |
| marquage | par vue | chaque vue écrit ses requêtes ; l'allocation les fusionne |
| masque de rayons ; historique du mode `shadows` (tenu par `022`) | par vue | écran |

L'éditeur à plusieurs vues 3D partage donc la réserve et les cartes locales. Une vue figée ne marque
plus rien ; ses pages vieillissent comme les autres (§3.14).
