# Audio — 3.23 à 3.36 : l'espace, le mouvement et la propagation
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

### 3.23 Les écouteurs et les modes à plusieurs joueurs (EX-18, Q-13, DEC-297)

Un écouteur est une entité qui porte `SoundListener` : joueur local, position, orientation (devant, haut),
**position d'atténuation** facultative (un écouteur peut entendre depuis la tête du personnage et voir
depuis la caméra). Les positions viennent de la publication du pas, interpolées à l'instant audio visé
(`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 4 : extraction à un instant donné). Le mode se choisit par jeu, en réglage
`audio.listeners.mode` (DEC-297) :

| Mode | Ce que chaque son devient | Réverbération | Coût | Pour quoi |
|------|---------------------------|---------------|------|-----------|
| `per_player` | chaque son est rendu **pour chaque écouteur** qui l'entend au-dessus du seuil, avec sa propre distance, direction, occlusion et Doppler ; chaque écouteur a son sous-mix ; les sous-mix vont à la même sortie, ou chacun à sa sortie si le jeu en donne plusieurs (`audio.listeners.outputs`) | un FDN **par écouteur** | voix × écouteurs qui entendent | écran partagé, sorties séparées (deux casques) |
| `shared` (défaut à un écouteur) | chaque son est rendu pour l'écouteur **le plus proche** (distance de la position d'atténuation) | un FDN par groupe d'écouteurs dans la même zone acoustique | voix × 1 | un seul joueur ; écran partagé économe |

Avec un seul écouteur, les deux modes donnent le même son. **Unreal fait** l'écouteur le plus proche pour
tout, et une seule réverbération pour l'appareil, celle de la zone la plus prioritaire parmi tous les
écouteurs (`AUD-F18`, `CL-18`, `AUD-F27`) ; **nous faisons** le choix du jeu, avec une réverbération par
écouteur en `per_player` ; gain : un joueur n'entend plus la réverbération de la salle de l'autre ; essai
`per_player_mix_renders_each_listener`.

**Grands mondes (D12).** Les positions du monde sont en `f64` (DEC-330 : 32 bits dans la cellule, 64 pour
placer la cellule) ; le planificateur ramène chaque émetteur **relatif à l'écouteur** en `f64`, puis passe en
`f32` pour tout le calcul audio. Essai `far_world_positions_stay_exact` (à 10⁷ m de l'origine).

### 3.24 La distance (EX-30, DEC-333 Q-20)

- **Loi par défaut : inverse de la distance** (DEC-333), en amplitude : `g = d_ref / max(d, d_ref)`, soit
  −6 dB par doublement. `d_ref` est la **distance de référence** du son, à laquelle il a été enregistré
  (défaut 1 m, par événement sonore).
- **Aucune coupure nette** : pas de distance maximale qui tait le son ; le son devient virtuel quand son
  audibilité passe sous le seuil (§3.16 de la partie 013). Un `max_distance` reste possible par événement,
  avec un fondu sur `audio.distance.edge_fade_m` (défaut 10 % de la distance).
- **Autres lois**, par événement : inverse de la distance avec atténuation plus forte (`rolloff` ≠ 1), courbe
  en données (points en décibels) pour les besoins du jeu.
- **Curseur de réalisme** (DEC-337) : par catégorie, il mélange la loi physique et une loi douce choisie par
  le concepteur ; défaut : 1 (physique).

**Unreal fait** une décroissance **linéaire** à zéro à 36 m au-delà d'une sphère de 4 m (`AUD-F23`, valeurs
par défaut) ; **nous faisons** la loi physique sans coupure ; gain : un son lointain plausible sans profil ;
essai `default_distance_is_inverse`, écoute ABX.

### 3.25 L'absorption de l'air et la vitesse du son

- **Air** : atténuation par bande selon la distance, la température et l'humidité, d'après ISO 9613-1
  (`[norme payante, texte non relu le 2026-12-18 ; table de coefficients vérifiée au lot contre une source
  ouverte]`) ; rendue par un filtre en étagère haut pour une voix complète, un filtre à un pôle pour une voix
  légère ; défaut **actif** (EX-30). Réglages `audio.air.temperature_c` (défaut 20), `audio.air.humidity_pct`
  (défaut 50) ; une zone peut les changer (désert, brouillard).
- **Vitesse du son** : `c = 331,3 + 0,606 × T` m/s (T en °C ; approximation linéaire courante de
  l'acoustique, `[source non relue le 2026-12-18 ; la formule exacte en racine de la température absolue se
  vérifie au lot, essai `speed_of_sound_matches_reference`]`), soit 343,4 m/s à 20 °C ; réglage `audio.air.speed_of_sound` (défaut `auto` : calculée de la température ;
  sinon une valeur), **par catégorie** possible (EX-19).

**Unreal fait** un filtre d'air éteint par défaut et une vitesse du son figée à 330 m/s dans un nœud (spec,
valeurs par défaut, `AUD-F17`) ; **nous faisons** l'air actif et la vitesse calculée ou réglée.

### 3.26 Le panoramique, le binaural et l'ambisonique (Q-7, Q-16, Q-21, EX-23, EX-26, DEC-297)

**Selon la sortie** (forme lue ou `audio.output.form`). DEC-347 : **binaural actif par défaut au casque** ;
ambisonique en option par projet. Sous Windows et Apple, la forme se lit (`t3dd_audio_bridge`). Sous Linux et
Android, elle ne se lit pas : au premier lancement, le jeu et l'éditeur demandent « casque ou haut-parleurs »
par un écran de réglage (la page `audio`), qui écrit `audio.output.form` en portée utilisateur ; la commande
`setting.set audio.output.form headphones` fait de même ; sans réponse, `speakers`.

| Sortie | Voix complète | Voix légère | Champ ambisonique (module `audio_ambisonics`) |
|--------|---------------|-------------|-----------------------------------------------|
| casque | **HRTF** : convolution partitionnée des réponses de la direction (interpolées entre les quatre directions mesurées voisines), filtres partagés par les deux oreilles et retard entre oreilles séparé | **binaural structurel** : retard entre oreilles et filtre d'ombre de la tête (Brown et Duda, 1998), coût d'un filtre | encodé à l'ordre N, tourné à la tête, rendu en binaural par **MagLS** (table précalculée au chargement de la HRTF ; Engel et al., 2022) |
| stéréo | **puissance constante** (DEC-333 Q-21) : `gL = cos(θ)`, `gR = sin(θ)`, θ de 0 à π/2 ; mono vers stéréo à −3 dB par côté | idem | décodage vers la stéréo |
| 5.1, 7.1, 7.1.4 | **VBAP** à puissance constante, élévation comprise sur 7.1.4 (Pulkki, 1997) | idem | décodeur AllRAD vers la disposition lue `[méthode publiée, texte non relu ; à vérifier au lot]` |
| objets du système (module `audio_objects`) | un objet par voix complète jusqu'au maximum que le système donne (Windows : 20 à 128 selon le format, Microsoft Learn 2026-04-15, `004-…` §2.4) ; au-delà, les voix vont aux canaux | canaux | canaux |

- **Les données de HRTF.** Profils ouverts livrés après lecture de leurs textes de licence (DEC-187) :
  HUTUBS (CC BY 4.0) et SADIE II (« apache2.0 » sur la notice Zenodo) ; **SONICOM n'est pas livré** tant que sa
  licence (« recherche » contre MIT) n'est pas tranchée (`008-…` §17.2). Import d'un fichier SOFA par
  l'utilisateur (`sofar`). Pas de HRTF personnalisée par photo ou mesure (DEC-187, brevets Dolby et autres).
  Choix du profil par commande (`audio.hrtf.select`).
- **Longueur des réponses** : `audio.spatial.hrtf_taps` (défaut 256 à 48 kHz ; la convolution se fait par
  blocs de la taille de la période, FFT réelle par `realfft`) ; repli à `audio.spatial.hrtf_taps_min`
  (défaut 64) en surcharge.
- **Ordre ambisonique** : `audio.spatial.ambisonic_order` (1 à 3, défaut 2 ; à choisir par l'écoute,
  B-AUD-8 ; seulement si le module est pris). Normalisation SN3D, ordre des canaux ACN (convention publiée
  des formats ambisoniques ; Opus 1.5 code l'ambisonique, `008-…` §17.1).
- **Point d'extension** « champ sonore » (EX-23) : un bus de format ambisonique peut recevoir un rendu
  propre au projet (trait `SoundFieldRenderer` : `render(field, listener_rotation, out)`), en Rust, compilé
  avec le jeu ; aucun greffon tiers chargé.
- **Ambiances** enregistrées en ambisonique d'ordre 1 : jouées dans le champ si le module est pris, sinon
  décodées en stéréo ou en binaural simple.

**Unreal fait** un panoramique linéaire par défaut (creux de 3 dB au centre), une montée mono à −6 dB par
côté, et le binaural par greffon tiers (`AUD-F23`, `007-…` §12.1) ; **nous faisons** la puissance constante,
le binaural intégré, l'ambisonique en module ; gain : localisation en hauteur sans greffon, aucun creux au
centre ; bancs B-AUD-3, B-AUD-8, écoute ABX.

### 3.27 La vitesse, le Doppler et le retard de propagation (EX-19, EX-31, DEC-333 Q-14, Q-24)

**Une seule mécanique : la lecture à retard variable.** Le son entendu à l'instant t est le son émis à
`t − τ(t)`, avec `τ = d(t) / c` (la distance au même instant). Lire la source à `t − τ(t)` donne **à la fois**
le retard de propagation et le Doppler, pour la source **et** l'écouteur qui bougent, sur la droite qui les
relie, sans formule de vitesse : la variation de τ change la vitesse de lecture (Acta Acustica, 2024-02-16,
§2.1, `008-…` §18.2).

- **Un son décodé** se lit à n'importe quelle position : la lecture à retard variable est **une position de
  lecture fractionnaire**, lue par l'interpolateur sinc (partie 013, §3.14). Aucun tampon de retard.
- **Un son compressé, diffusé ou généré** passe par un historique de `audio.doppler.history_ms` (défaut 250 ms,
  soit 86 m de rapprochement à 343 m/s) dans son anneau d'échantillons ; le retard **au départ** se joue
  comme un départ plus tard, sans tampon.
- **Interpolation du retard** : le planificateur calcule τ à chaque cycle, **retardé d'un intervalle** pour
  interpoler vers une valeur connue ; le rappel interpole τ **linéairement** sur l'intervalle (recommandé par
  Acta Acustica 2024, §4.3 et §5.4 : supprime le tremblement de hauteur et le Doppler exagéré).
- **Retard de propagation physique** : réglage `audio.propagation.delay` par catégorie (défaut `physical` :
  une explosion à 1 km s'entend 2,9 s plus tard ; le curseur de réalisme l'adoucit par catégorie). Défaut
  tranché par DEC-347 : physique.
- **Vitesse d'une source** (DEC-333 Q-24) : calculée **par l'audio** depuis les positions publiées ; la
  première position est **celle de la création** (vitesse nulle au départ, contre `CL-17`).
- **Sauts de position** : un saut est (1) signalé par le jeu ou la scène (drapeau « téléporté » d'une
  transformation, la même règle que DEC-324 Q-12 pour l'image), ou (2) détecté quand la vitesse implicite
  dépasse `audio.motion.jump_speed_mps` (défaut 0,9 × c). Un saut **ne glisse pas** la hauteur : la voix fait un
  **fondu enchaîné** de `audio.motion.jump_fade_ms` (défaut 20 ms) entre l'ancienne et la nouvelle position de
  lecture (SMC 2024, « Crossfading between several tap delays », `008-…` §18.2, résumé).
- **Borne** : la hauteur résultante reste entre `audio.pitch.min` et `audio.pitch.max` (EX-31) ; une
  vitesse relative proche de c est bornée avant le calcul, jamais un facteur infini ou négatif.
- **Par catégorie** : intensité du Doppler `audio.doppler.amount` (0 à 1, défaut 1 : physique), qui met à
  l'échelle la variation de τ, pas τ lui-même.

**Unreal fait** le Doppler dans un nœud de graphe, avec une vitesse du son figée, sans lissage, sans borne
propre, depuis l'origine du monde (`AUD-F17`, `AUD-F26`, `CL-17`) ; **nous faisons** le Doppler de toute
source, par la position de lecture, depuis la position de création, sauts en fondu ; gain : aucun saut
d'octave, Doppler et retard d'un même calcul ; banc B-AUD-16, essai `doppler_on_every_moving_source`.

### 3.28 Le Doppler de plusieurs chemins

Chaque chemin rendu (direct, premières réflexions d'une voix complète, chemin diffracté) a son propre τ, donc
son propre Doppler ; leurs facteurs peuvent aller en sens inverse (DAGA 2018, article 42, `008-…` §18.2). Le
FDN de la queue n'a pas de Doppler (champ diffus).

### 3.29 Les zones (EX-32)

`AcousticZone` : un volume convexe ou une boîte (créé par l'objet placé « Volume audio » existant de
l'éditeur). Il porte : volume et filtre pour les sons **de l'autre côté** de ses limites (intérieur contre
extérieur), fondus d'entrée et de sortie, réverbération forcée (paramètres de FDN), priorité, température et
humidité.

- Les fondus comptent sur **l'horloge du jeu** (pause et dilatation comprises), contre `AUD-F27`.
- Chaque écouteur lit ses zones ; en `per_player`, chaque écouteur a les siennes.
- Les zones posées à la main restent le **secours** de la propagation automatique (Massive, 2024-04-04 :
  volumes posés à la main pour les intérieurs et les portes, `007-…` §12.1).

### 3.30 La propagation en trois niveaux (T-AUD-8, DEC-337)

| Niveau | Ce qu'il donne | Source | Coût |
|--------|----------------|--------|------|
| graphe de zones et de portails | chemin par les portails ouverts, distance du chemin, ouverture | design des PNJ (lu, T-IA-7) | très faible |
| rayons à l'exécution | occlusion, transmission, diffraction, premières réflexions, histogramme énergie-temps par écouteur | scène de rayons du rendu sur la carte, ou requêtes groupées de la physique sur le processeur | réglé par budget |
| sondes cuites | paramètres de réverbération par point (décroissance par bande, niveaux) | cuisson par rayons (§3.35) | lecture et interpolation |

### 3.31 Le service de propagation (Q-4, EX-11)

**Propriétaire** : le module audio, service `PropagationService`, sur le planificateur et des travaux de fond.

- **Cadence par émetteur**, selon son audibilité : `audio.propagation.min_interval_ms` (défaut : un pas) pour
  les sons complets les plus forts, jusqu'à `audio.propagation.max_interval_ms` (défaut 200 ms) pour les sons
  légers ; un son virtuel ne lance aucun rayon (sauf un rayon direct toutes les `max_interval` pour savoir
  s'il redevient audible).
- **Rayons par cycle** : budget `audio.propagation.rays_per_cycle` (défaut auto : mesuré, pour tenir
  `audio.propagation.budget_ms` par image sur la carte, défaut 0,3 ms, ou par cycle sur le processeur, défaut
  0,5 ms) ; les rayons se rangent par paquets de `audio.propagation.rays_per_batch` (défaut 256).
- **Chemins** : (1) sur la carte, une passe de calcul de fond lit la scène de rayons partagée (`014-…`
  §3.21, structures de P10) et écrit (instance, primitive, distance) dans des tampons du module, lus en
  différé (`gpu.md` §3.13), **jamais** dans la même image (T-AUD-9) ; l'identifiant de matériau acoustique
  d'une instance vient d'un tampon que le module tient à jour (une écriture par instance qui change) ; (2) sur
  le processeur, la porte de requêtes de la physique telle que sa spec l'écrit (`027-…/013-…` §3.8.4 et
  §3.8.11, ligne « son : occlusion ») : un `QueryBatch` en colonnes (sorte `Ray`, mode `Closest` ou
  `All { max }`), gardé et réutilisé de cycle en cycle, lancé par `QueryGate::run` sur
  `lease_published`, hors du pas ; les résultats en `HitColumns` (distance, normale, `material: u16`).
  Aucun type de lot à nous. **Choix** : carte quand les structures existent et que B-AUD-13 montre que la concurrence avec le
  rendu tient ; sinon processeur ; les deux sont écrits (DEC-142), choix lu et forcé par
  `audio.propagation.path`.
- **Occlusion et transmission** : rayons directs de la source vers l'écouteur, jittés sur le volume de la
  source (`audio.propagation.occlusion_rays`, défaut 8) ; chaque traversée multiplie la transmission par
  celle du matériau, **par 3 bandes** (basse, médium, aigu) ; le résultat est un filtre à 3 bandes.
- **Diffraction** : autour des arêtes trouvées par les rayons qui frôlent ; deux méthodes écrites, choisies
  par B-AUD-15 : filtre de diffraction universel (liveRAZR, Forum Acusticum 2025, `007-…` §12.2) ou théorie
  uniforme de la diffraction par bandes ; défaut : le filtre universel (moins cher) jusqu'au banc.
- **Résultats versionnés** : chaque résultat porte le numéro de cycle et l'âge ; le planificateur interpole
  linéairement les gains de bande sur l'intervalle de l'émetteur ; un résultat en retard garde la dernière
  valeur et compte `propagation_late` ; un échec (chemin bloqué, matériel absent) est dit par
  `audio.propagation.status` (EX-11).

**Unreal fait** un seul rayon booléen de la source vers l'écouteur, toutes les 0,1 s, synchrone sur le fil
qui met à jour l'audio, éteint par défaut (`CL-5`, `AUD-F13`) ; **nous faisons** des rayons groupés, hors de
tout fil de jeu ou de rendu, à 3 bandes avec transmission et diffraction ; gain : occlusion continue et
physique, aucun coût sur le fil du jeu ; bancs B-AUD-6, B-AUD-13, B-AUD-15.

### 3.31.1 Le résultat de propagation d'un émetteur

Une ligne par couple (émetteur, écouteur) touché, dans un tableau par champ du planificateur, réservé :

| Champ | Taille | Sens |
|-------|:---:|------|
| `cycle`, `age` | 8 + 4 octets | cycle qui l'a produit, âge en microsecondes |
| `direct_gain` | 3 × f16 | transmission du chemin direct par bande |
| `path_gain`, `path_extra_m` | 3 × f16, f32 | meilleur chemin diffracté ou par portail : gain par bande, longueur en plus du direct |
| `path_dir` | 2 × i16 | direction d'arrivée du meilleur chemin (azimut, élévation) vue de l'écouteur |
| `early` | 8 × (f16 gain, f16 retard, 2 × i16 direction) | premières réflexions (voix complètes seulement) |
| `room` | u16 | identifiant de la zone ou de la sonde la plus proche, pour le choix du FDN |
| `flags` | u8 | bloqué, en retard, chemin de repli |

Les gains de bande s'interpolent linéairement entre deux résultats (§3.31) ; la direction du chemin
diffracté remplace la direction géométrique quand le direct est bloqué : le son vient de la porte, pas du mur.

### 3.31.2 Table des chemins de la propagation (DEC-142)

| Capacité | Chemin principal | Repli | Bloqué si | État |
|----------|------------------|-------|-----------|------|
| rayons sur la carte | passe de fond sur la scène de rayons partagée (structures de P10) | rayons sur le processeur | les structures n'existent pas ou la carte ne les porte pas | conçu ; bloqué et visible tant que P10 manque |
| rayons sur le processeur | requêtes groupées de la physique (027) | zones et portails seuls | le module physique est absent | conçu ; mesurable dès 027 |
| graphe de zones et de portails | design des PNJ (lu) | zones posées à la main | le module des PNJ est absent | conçu |
| sondes cuites | lecture des sondes du paquet | rayons à l'exécution | aucune sonde cuite | mesurable |

### 3.32 Les matériaux acoustiques

`AcousticMaterialTable` : une ligne par identifiant de matériau de la physique (`Material::id`, `u16`, table de
`027-…/014-…` §3.11, DEC-334) : absorption, diffusion et transmission sur 3 bandes (basse, médium, aigu).
Données de projet. **Défauts** : les onze préréglages publiés par Steam Audio (Apache-2.0), lus le 2026-12-18
dans ses fichiers de données `unity/src/project/SteamAudioUnity/Assets/Plugins/SteamAudio/Resources/Materials/*.asset`
(dernière modification 2021-07-22) ; ce sont des **valeurs**, reprises sous Apache-2.0 avec mention, aucun
code :

| Famille | Absorption (basse, médium, aigu) | Diffusion | Transmission (basse, médium, aigu) |
|---------|----------------------------------|:---:|------------------------------------|
| défaut | 0,10 ; 0,20 ; 0,30 | 0,05 | 0,100 ; 0,050 ; 0,030 |
| brique | 0,03 ; 0,04 ; 0,07 | 0,05 | 0,015 ; 0,015 ; 0,015 |
| béton | 0,05 ; 0,07 ; 0,08 | 0,05 | 0,015 ; 0,002 ; 0,001 |
| céramique | 0,01 ; 0,01 ; 0,02 | 0,05 | 0,060 ; 0,044 ; 0,011 |
| gravier | 0,60 ; 0,70 ; 0,80 | 0,05 | 0,031 ; 0,012 ; 0,008 |
| moquette | 0,24 ; 0,69 ; 0,73 | 0,05 | 0,020 ; 0,005 ; 0,003 |
| verre | 0,06 ; 0,03 ; 0,02 | 0,05 | 0,060 ; 0,044 ; 0,011 |
| plâtre | 0,12 ; 0,06 ; 0,04 | 0,05 | 0,056 ; 0,056 ; 0,004 |
| roche | 0,13 ; 0,20 ; 0,24 | 0,05 | 0,015 ; 0,002 ; 0,001 |
| bois | 0,11 ; 0,07 ; 0,06 | 0,05 | 0,070 ; 0,014 ; 0,005 |
| métal | 0,20 ; 0,07 ; 0,06 | 0,05 | 0,200 ; 0,025 ; 0,010 |

Steam Audio reste un comparateur hors du moteur livré (DEC-187) ; seules ces valeurs de données entrent,
avec leur mention dans le manuel. Un composant `AcousticSurface` force un matériau sur une entité. **Lien au matériau
physique** (`020-audio/009-etudes-etude-audio-mise-a-jour-2026-12-18-synthese-bancs-questions.md` §28) : aucun champ de plus dans la physique, la table vit ici.

### 3.33 La réverbération à réseau de retards (DEC-337)

**Structure.** Un FDN de `audio.reverb.lines` lignes (défaut 16 ; 8 sur petite machine, 32 au niveau
haut) avec une matrice de rétroaction orthogonale ; sur chaque ligne, un **filtre d'atténuation** :
égaliseur paramétrique de `audio.reverb.attenuation_sections` sections (défaut 12) **en cascade** (la
sortie d'une section entre dans la suivante ; **jamais** un banc de filtres en parallèle dont les sorties se
somment par des poids : c'est la forme que lit la revendication 1 de US 9,510,125, §3.36), dont les gains
suivent le temps de décroissance par bande (Ibnyahya et Reiss, DAFx 2025 : 38 % des opérations d'une
référence à 31 bandes, `007-…` §13.1) ; essai `reverb_sets_coefficients_only` ; longueurs de lignes
réglées par la taille de la salle ; un filtre de correction de timbre en sortie.

**Combien de FDN.** Un par écouteur en `per_player`, un par groupe d'écouteurs en `shared`, plus un par
**groupe de sources** quand une source est dans une autre salle que l'écouteur et assez forte (au plus
`audio.reverb.max_source_groups`, défaut 2 : la réverbération de la salle voisine passe par le portail).

**Les paramètres** (temps de décroissance sur 10 bandes d'octave, niveau des premières réflexions, niveau
de la queue, retard de la queue, taille) viennent de trois sources, mêlées par poids d'interpolation :

1. **rayons à l'exécution** : histogramme énergie-temps par écouteur, `audio.reverb.etc_bins` cases sur
   `audio.reverb.etc_span_ms` × `audio.reverb.etc_bands` bandes (défaut 32 × 8 sur 2 s), moyenne
   exponentielle des cases (constante `audio.reverb.etc_smoothing_ms`, défaut 500 ms), **sans mémoire de
   chemin** ; la décroissance se lit par une régression sur l'histogramme ;
2. **sondes cuites** (§3.35), interpolées entre les sondes voisines ;
3. **zone forcée** (§3.29).

**Premières réflexions** : pour l'écouteur, les `audio.reverb.early_taps` (défaut 8) réflexions d'ordre bas
les plus fortes, trouvées par les rayons, rendues en prises de retard spatialisées sur un bus par écouteur
(hybride rayons et FDN : DAFx 2025 article 17, `007-…` §13.1).

**Les envois** : chaque voix envoie vers le FDN de chaque écouteur qui l'entend un niveau physique (énergie
diffuse au point de l'écouteur, qui baisse moins vite que le direct) ; un curseur de réalisme par catégorie.

**Unreal fait** une réverbération globale à plaques, pilotée par la zone la plus prioritaire autour des
écouteurs (`CL-6`, `CL-18`) ; **nous faisons** un FDN par écouteur réglé par la géométrie ; gain : la bonne
salle pour chaque joueur, coût d'un FDN par écouteur et non par source ; banc B-AUD-6 (FDN contre
convolution, ABX, coût).

### 3.34 Les curseurs de réalisme (DEC-337)

Par **catégorie** de son (musique, dialogue, effets, ambiance, interface et celles du projet), un curseur de
0 à 1 sur chaque effet de propagation : occlusion, transmission, diffraction, réverbération, retard de
propagation, Doppler, air. Défaut : **1, physique** (DEC-337). Un jeu adoucit ce que la physique rend trop
lourd (Massive, 2024-04-04 : une simulation trop réaliste devenait « trop lourde » à écouter, `007-…` §12.1).
Réglage `audio.category.<nom>.realism.<effet>`.

### 3.35 Les sondes cuites (DEC-337)

- **Placement** : grille adaptative dans les volumes navigables, plus les sondes posées à la main ; densité
  `audio.probes.spacing_m` (défaut 4 m).
- **Cuisson par rayons**, jamais par un champ de pression simulé (DEC-337, DEC-187) : pour chaque sonde,
  `audio.probes.rays` rayons (défaut 16 384) depuis la sonde, histogramme énergie-temps par bande, lecture de
  la décroissance par bande, des niveaux et de la taille ; sur la carte en fond dans le programme de cuisson
  (T-AUD-9), repli processeur.
- **Format** : par sonde, 10 décroissances, 4 niveaux, 1 taille, en demi-flottants : 30 octets ; une sonde
  par 4 m sur 1 km² de surface jouable à deux étages fait environ 125 000 sondes, soit 3,6 Mio `[calcul]`.
- **Exécution** : interpolation trilinéaire entre sondes voisines visibles, puis réglage des coefficients du
  FDN.
- **Champs latents** (arXiv 2602.06937) : **plus tard**, seulement entraînés sur une vérité terrain par
  rayons, après B-AUD-14 (l'article part d'une simulation d'ondes, voie écartée).

### 3.36 Les brevets et la voie qui ne les lit pas (DEC-332, DEC-337)

| Brevet | Ce que couvre la revendication (lue par `007-…` §14 le 2026-12-18) | Notre voie, qui ne la lit pas |
|--------|--------------------------------------------------------------------|-------------------------------|
| US 9,510,125 B2 (Microsoft) | rev. 1 : paramètres décodés qui pondèrent une **combinaison linéaire de filtres canoniques** ; rev. 18 : cuisson par **champs de pression simulés** ; rev. 21 : filtres fixes en nombre fixe | les paramètres règlent les **coefficients** d'un FDN unique par écouteur ou groupe (§3.33) ; aucune somme pondérée de filtres fixes ; sondes cuites par **rayons** |
| US 10,679,407 B2 (Université de Caroline du Nord) | regrouper les rayons diffus par **suite de parcelles** traversées, sommer avec l'image précédente | histogramme énergie-temps par bande et par écouteur, moyenne exponentielle des cases, sans mémoire de chemin (§3.33) |
| US 12,099,784 B2 (Suntracker) | radiosité acoustique : parcelles à **échogramme**, distribuer et réfléchir la puissance de la parcelle la plus chargée | aucune parcelle, aucune radiosité : rayons et FDN |
| US 12,243,510 B2 (Harman) | synthèse de moteur par **PSOLA** sur segments par zone de régime | hors de ce design ; la synthèse de moteur attend le conseil (T-AUD-18) ; voie prévue : rééchantillonnage asynchrone ou synthèse harmonique |
| US 7,391,875 B2 (déposé 2004-06-21) | rev. 1, telle que la relecture du 2026-12-18 la donne : une **atténuation lissée par signal, posée avant le mixage**, dont le surplus est reporté sur un autre signal ; brevet **expiré** (20 ans après le dépôt, 2024-06-21) | notre limiteur pose **un seul gain sur la somme**, après le mixage, sans gain par signal ni report entre signaux (partie 013, §3.13) : hors de la revendication ; **aucune attente** (DEC-347, DEC-332) |
| US 9,510,125 B2 (rappel, rev. 1) | — | l'égaliseur d'atténuation de chaque ligne du FDN est une **cascade**, jamais un banc parallèle sommé ; vérifié par `reverb_sets_coefficients_only` (§3.33) |
| US 9,940,922 B1, US 9,977,644 B2 | « Expired - Fee Related » d'après Google Patents (supposition) ; non relus | nos filtres par rayons ne dépendent pas de leur échéance |
| HRTF personnalisée (Dolby US 11,778,403, US 12,096,200 ; US 10,659,908) | non relues | aucune personnalisation par photo ou mesure (DEC-187) |
| regroupement de sources de Tsingos et al. (2004) | brevet associé **non cherché** | élimination par niveau seulement ; regroupement après lecture du conseil (B-AUD-21) |

Aucune de ces lectures n'est un avis juridique ; le conseil de DEC-172 tranche. Les statuts sont ceux de
Google Patents, qui précise qu'ils sont des suppositions.

### 3.36.1 « Unreal fait, nous faisons » : l'espace et la propagation

| Unreal fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|---|---|---|---|
| écouteur le plus proche pour tout son (`CL-18`) | `per_player` ou `shared`, au choix du jeu | chaque joueur entend sa position | `per_player_mix_renders_each_listener` |
| distance linéaire, coupure à 40 m (`AUD-F23`) | inverse de la distance, sans coupure, curseur | son lointain plausible | `default_distance_is_inverse`, ABX |
| air éteint ; vitesse du son figée | air actif ; vitesse calculée de la température | timbre lointain juste | `air_absorption_matches_reference_table` |
| panoramique linéaire ; binaural par greffon | puissance constante ; binaural intégré ; VBAP | aucun creux au centre ; hauteur perçue | `constant_power_pan_sums_power`, B-AUD-8 |
| Doppler par nœud, sans borne, depuis l'origine | lecture à retard variable de toute source, depuis la création | aucun saut d'octave ; retard de propagation physique | B-AUD-16 |
| un rayon booléen synchrone, éteint par défaut | rayons groupés, 3 bandes, transmission, diffraction | occlusion continue | B-AUD-6, B-AUD-15 |
| une réverbération à plaques par appareil | FDN par écouteur, paramètres de rayons ou de sondes | la bonne salle pour chacun | B-AUD-6 |
| fondus de zone sur l'horloge du système | horloge du jeu | suivent la pause et la dilatation | `zone_fade_follows_game_clock` |
| greffon de remplacement de position pour la propagation | direction du chemin diffracté, intégrée | le son vient de la porte | essai `diffracted_sound_comes_from_portal` |
