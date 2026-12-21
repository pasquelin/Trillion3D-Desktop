# chargement — 3.25 à 3.35 : la résidence, le budget et l'étage froid
Index : [chargement](007-chargement-sommaire-et-validation.md)

### 3.25 Un gestionnaire, des clients (T-IO-9, Q-8)

Le `ResidencyManager` décide quels **niveaux** de quelles **unités** résident. Une unité est une charge
diffusée d'un asset publié : les mips d'une texture, les niveaux de détail d'un maillage, les morceaux
d'un son, les groupes de la géométrie dense, plus tard les pages d'une texture virtuelle. Il ne connaît
pas ces sortes : il parle à des **clients** (trait objet, aucune généricité dans l'API, D14).

| Client | Module | Unité | Niveau | Livré par |
|--------|--------|-------|--------|-----------|
| textures à mips | rendu (matières) | une texture | nombre de mips résidents, du plus petit au plus grand | lot `stream-textures` |
| maillages à niveaux de détail | rendu | un maillage | niveau de détail le plus fin résident | lot `stream-maillages` |
| sons diffusés | audio (P6) | un son | morceaux résidents autour de la tête de lecture | lot `stream-sons` (la source) ; le lecteur : P6 |
| géométrie dense | rendu (`014-rendu-de-la-scene`) | un groupe | résident ou non | lot `raccord-geometrie-dense` |
| texture virtuelle | P10 (`031-…`) | une page | résidente ou non | P10 ; l'interface est écrite ici |
| cellules du monde, sondes, navigation | P6 | selon le client | selon le client | leurs chantiers |

**Le contrat d'un client** (esquisse en partie 014) : dire ses unités touchées depuis la dernière époque ;
pour chaque unité, rendre le **niveau voulu**, la **priorité** de chaque niveau au-dessus du résident, et le
**coût** de chaque niveau (octets par genre de mémoire, étendues à lire) ; appliquer un niveau arrivé
(au point de service) ; rendre un niveau (au point de service). Un client ne lit rien lui-même : il
demande, le gestionnaire lit par `t3dd_io`.

### 3.26 Le budget, qui suit la machine (Q-3, T6 de `006-…`)

**Un budget par genre de mémoire** : `Gpu(appareil)` (un par carte, DEC-148 : plusieurs cartes prévues),
`Cpu`, `Cold` (étage froid, §3.35). Une machine à mémoire unifiée a les deux premiers dans la même
mémoire : le gestionnaire les additionne contre la mémoire permise.

**Le budget GPU** = `gpu.memory.budget_bytes` (le budget que le système donne, lu par `gpu.md` §3.8 :
taille de travail recommandée sous Metal, `QueryVideoMemoryInfo` sous Direct3D 12, `VK_EXT_memory_budget`
sous Vulkan) − la mémoire GPU des comptes **non diffusés** du moteur (lue par compte) − la marge
`stream.budget.gpu_reserve_fraction` (défaut 0,08 du budget, `reasoning:` place pour les pics des cibles
de rendu et des envois de l'image ; `to_measure: bench/stream-pression`). **Aucun pourcentage fixe de la
mémoire totale** : la valeur de l'app de référence (70 %) n'entre pas (`006-…` §18).

**Le budget du processeur** = `read_memory_allowance()` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) − la mémoire résidente des autres
comptes − `stream.budget.cpu_reserve_fraction` (défaut 0,15).

**La pression** (`core.md` §6.4, `gpu.md` §3.8) :

| Niveau | Effet sur la cible du budget | Ce qui part |
|--------|------------------------------|-------------|
| `Normal` | cible = budget | rien |
| `Warning` | cible × `stream.pressure.warning_scale` (défaut 0,85) | les non tenus d'abord, puis les niveaux de plus basse priorité, au point de service suivant |
| `Critical` | cible × `stream.pressure.critical_scale` (défaut 0,6) | idem, et l'étage froid reçoit les unités qui y ont droit |

**Hystérésis** : la cible baisse au point de service qui suit le changement ; elle ne remonte qu'après
`stream.budget.grow_hold_ms` (défaut 2 000 ms) d'un budget stable au-dessus de la cible plus
`stream.budget.grow_margin_fraction` (défaut 0,05). **Dépassement** : jamais plus d'une unité en vol
au-delà de la cible (comme l'invariant de la spec, `INV-10`, mais compté et dit) ; une unité plus grosse
que le reste du budget passe seule, comptée `stream.budget_overshoot`.

**Les budgets de temps** (Q-3), en **fraction de la période d'image visée** :

| Budget | Réglage | Défaut | Ce qu'il borne |
|--------|---------|--------|----------------|
| calcul de résidence | `stream.residency.budget_fraction` | 1/64 (0,13 ms à 120 Hz) | nœud parallèle du lot de service, toutes tranches additionnées |
| installation | `stream.install.budget_fraction` | 1/32 | nœud exclusif |
| temps de la carte (copies, liaisons éparses, décodage) | `stream.gpu.budget_fraction` | 1/32 en jeu ; `stream.gpu.loading_fraction` 1/2 en chargement | mesuré par les horodatages de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| décodage sur le processeur | celui des pas de fond (`ordonnanceur.md` §3.13) | — | par pas |

**Pilotées par la charge mesurée** : si le temps d'image dépasse la cible `stream.budget.overrun_frames`
images de suite (défaut 3), les trois fractions baissent d'un palier (divisées par `stream.budget.throttle_divisor`, défaut 2, plancher
`stream.budget.min_fraction`, défaut 1/256) ; elles remontent d'un palier après
`stream.budget.recover_frames` (défaut 120) images tenues. Un palier baissé est dit
(`stream.budget_throttled`).

### 3.27 La priorité : taille projetée, visibilité réelle, prédiction (EX-9, Q-6)

Pour chaque unité touchée, le client calcule le **niveau voulu** à partir des vues :

- **Taille projetée** : pour une texture, `ρ` = texels de son mip 0 par pixel d'écran, au plus proche de sa
  boîte (rayon, distance, champ et hauteur de la vue en pixels) ; mip voulu = `max(0, ⌈log2(ρ)⌉ +
  stream.texture.mip_bias)` ; pour un maillage, l'erreur géométrique de chaque niveau projetée en pixels,
  niveau voulu = le plus grossier sous `stream.mesh.max_error_px` ; pour un son, les morceaux de
  `[tête − stream.sound.behind_ms, tête + stream.sound.ahead_ms]`.
- **Visibilité réelle** : la liste visible publiée par le rendu (version `VisibleSetVersion`, une image de
  retard) ; une unité **non visible** prend `stream.hidden.level_offset` niveaux de moins (défaut 1) et la
  priorité × `stream.hidden.weight` (défaut 0,25).
- **Prédiction** : chaque vue publie sa vitesse ; une unité qui entre dans le cône étendu de la vue sur
  `stream.predict.horizon_ms` (défaut 250 ms) est demandée en classe `Soon`, échéance = instant prévu.
- **Priorité d'un niveau** = (pixels d'écran gagnés par le niveau × poids de visibilité × poids de la vue)
  ÷ octets du niveau ; les arrêts (niveaux à rendre) passent avant les montées quand la cible est
  dépassée ; la classe de lecture vient de la visibilité (`Visible` ou `Soon`).
- **Choix sous budget** : le gestionnaire fusionne les listes des clients par priorité décroissante
  (tas, sans tri complet) et prend les niveaux jusqu'à la cible ; ce qui ne rentre pas est rendu ou pas
  demandé. Coût : O(k log n) pour k unités touchées.

**Racines toujours résidentes** : le plus petit niveau de chaque unité est dans la charge en ligne du
paquet (018, F-5) ; il n'est jamais rendu tant que l'asset est publié, et n'entre pas dans le budget
diffusé.

### 3.28 Le repos : époques de changement (D16, EX-9, EX-18)

Le calcul de résidence ne tourne que si **une époque** a bougé depuis le dernier calcul :

| Époque | Bouge quand |
|--------|-------------|
| vues | une vue s'est déplacée de plus de `stream.view.move_epsilon_m` (défaut 0,05 m, `reasoning:` en dessous, aucun niveau ne change à une distance d'un mètre) ou tournée de plus de `stream.view.turn_epsilon_deg` (défaut 0,5°), ou son champ ou sa taille ont changé |
| visibles | `VisibleSetVersion` a changé (le rendu ne la change que si la liste change) |
| unités | un asset publié, rendu, rechargé ; un niveau arrivé ou rendu |
| budget | la cible a changé |
| réglages | un réglage `stream.*` a changé |

Chaque client tient **sa liste d'unités touchées** depuis le dernier calcul (marquées par les époques qui
les concernent : une vue qui bouge marque les unités de son cône et de sa prédiction, par la grille
spatiale du rendu) ; seules elles sont recalculées. Au repos : **une comparaison d'époques par image**,
aucune tâche, aucune lecture, aucun réveil du répartiteur. Essai `idle_streaming_does_no_work` (compteurs
nuls sur 1 000 images immobiles) ; `bench/stream-repos` publie le temps processeur par image au repos
(cible : sous la résolution de l'horloge, C-5).

**Réaction** : le calcul tourne dans le lot de service de l'image où l'époque a bougé ; la demande part
dans cette image. Visée : 0 image de retard pour la demande (1 au plus si la liste visible neuve est
nécessaire), contre au moins sept chez l'app de référence (`STR-F12`). Mesure : `bench/stream-reaction`.

### 3.29 Les textures : deux chemins (Q-7, EX-18, `STR-F11`, T-RND-8)

**Chemin éparse** (capacité `[sparse]` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, lue ; **son code vit dans `t3dd_streaming`, livré dès P4** (DEC-336, DEC-167) ; `tools/crates.tsv` ligne 83 le
donne encore à `t3dd_virtual_texture` : précision à porter par l'agent qui conduit, §13.3 de la partie 015) : la texture est créée **une fois**, à son nombre
complet de mips, comme ressource éparse ; ses mips sont adossés à des **tuiles** prises dans les tas de
streaming (bloc de 64 Kio = une tuile Vulkan ; sous Metal, la page éparse vaut **16 Kio par défaut** : le tas éparse est créé avec `sparsePageSize = .size64` (Metal 3, `MTLSparsePageSize` ; WWDC22 10104), et là où l'appareil refuse cette taille, la page lue au démarrage (16 Kio) sert, un bloc couvrant alors 4 pages ; palier Direct3D lu) ; la queue de mips (les petits
mips groupés que le matériel ne découpe pas) est toujours adossée. Monter le mip k : lire ses étendues
(F-5) droit dans les tuiles (décodage dans une tranche de l'anneau d'envoi puis copie, ou lecture droit
dans la tuile par Metal IO ou DirectStorage quand l'étendue n'a pas de codec), lier les tuiles (Metal :
encodeur d'état des ressources ; Vulkan : liaison éparse ; D3D12 : mise à jour des correspondances),
**groupées par point de service**, puis baisser le mip minimal de la texture dans la table des ressources
de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (une écriture). Descendre : remonter le mip minimal, délier, rendre les tuiles après les
images en vol. **Aucune recréation, aucun tampon par mip.** Metal : textures éparses dès Apple6 ; la
machine de mesure (Apple8) le porte : **mesurable ici**.

**Chemin recréation placée** (repli, toutes plateformes ; et le web, chemin 2) : la texture est recréée au
nouveau nombre de mips **dans un tas de streaming déjà réservé** (placement, `gpu.md` §3.8 : aucune
mémoire demandée au système), sur une tâche de fond, jamais sur un fil de rendu ; les mips communs se
copient de l'ancienne sur **la file de copie** ; les mips neufs arrivent par l'anneau d'envoi ; la table
des ressources pointe la nouvelle au point de service où les copies sont finies ; l'ancienne part après
les images en vol. Pour borner les copies : une montée se fait par **paliers d'au moins
`stream.texture.min_step_mips` mips** (défaut 2), et la descente attend `stream.texture.drop_hold_ms`
(défaut 1 000 ms) hors du budget sous pression.

**Ensembles de résidence (Metal)** : les tas de streaming entrent dans l'ensemble de l'appareil à leur
création, une fois (`gpu.md` §3.2 P-9) ; **une ressource éparse n'entre pas dans un ensemble** ([S81] :
les ensembles ne prennent ni tas éparses ni textures éparses en charge) : le chemin éparse suit sa
résidence par l'encodeur d'état des ressources, comme le dit `006-…` §17 ; la taille d'un tas de streaming
(`stream.gpu.heap_block_bytes`, défaut 64 Mio, `to_measure: bench/stream-montee-mips`) est choisie pour
qu'un tas entier résident ne coûte pas plus que ce qu'il porte.

**Texture virtuelle (P10)** : client du même gestionnaire ; ses pages entrent dans le même budget ; ses
demandes viennent de la rétroaction du GPU (T-IO-10, P10) ; ce design fixe seulement l'entrée « demandes
du GPU » (`ResidencyClient::gpu_requests`, partie 014) et la classe des lectures (`Visible`).

### 3.30 Les maillages

Les niveaux de détail d'un maillage sont des tampons **sous-alloués dans un tas de streaming** ; monter un
niveau : lire ses étendues, décoder dans l'anneau d'envoi, copier dans sa place, changer l'indice de
niveau dans la table du rendu au point de service ; descendre : changer l'indice, rendre la place après les
images en vol. Aucune recréation, aucun tampon temporaire par niveau. Les maillages à peau suivent la même
règle. Les maillages de la géométrie dense sont au §3.32.

### 3.31 Les sons

Le premier morceau est dans le paquet (DEC-329) : un son démarre sans lecture. Les morceaux suivants
(taille écrite par 018, de l'ordre de 64 à 256 Kio) sont des unités du client « sons » ; leur échéance
est l'instant où la tête de lecture les atteint (classe `Visible` pour un son qui joue, `Blocking` si le
morceau suivant manque à moins de `stream.sound.starve_ms` de la tête). Le cache de morceaux est le budget
`Cpu` du client ; il se dimensionne au moins pour `stream.sound.min_voices` voix (défaut 32, 018 EX-35).
Le lecteur, le mélangeur et la décision de ce qui joue sont à P6.

### 3.32 La géométrie dense, premier client (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` §4.8)

Ce qui change, et seulement cela (lot `raccord-geometrie-dense`, précision écrite dans le texte du design
du rendu sur la branche du lot, DEC-322) :

- **Lecture** : ses lectures passent par `t3dd_io` (classe `Visible` pour un groupe demandé par le
  parcours, `Soon` pour la prédiction), au lieu de ses tâches bloquantes de la famille de service ;
  le regroupement des lectures voisines devient la fusion de `t3dd_io` (`render.dense.read_merge_gap_kib`
  devient l'entrée de la fusion pour ses sources).
- **Codecs** : `lz4_flex`, `ruzstd` et GDeflate déménagent dans `t3dd_io` (le design du rendu le prévoit :
  « un seul endroit pour eux ») ; le codage de disque propre à la géométrie reste au rendu.
- **Budget** : sa réserve GPU compte dans le budget `Gpu` unique ; `render.dense.stream_ms_per_image`
  reste son plafond propre de travail, additionné dans le budget de temps du §3.26.
- **Ce qui ne change pas** : son format (DEC-320), sa variante Apple, sa hiérarchie, sa règle de fermeture,
  l'ordre « plage prise, bloc écrit, case résidente » et ses essais.

### 3.33 Emballement, dégradation douce, unités en retard (T6 de `006-…`)

- **Unités en retard** : une unité dont le niveau voulu n'est pas résident à son échéance est comptée
  (`stream.late_units`, par client, et la durée du retard au 99e centile) : c'est la « texture tardive »
  que `006-…` §16.1 demande de dire. `bench/stream-coupure` le publie.
- **Emballement** (vue fixe, le budget ne tient pas ce que la vue veut : l'app de référence le documente
  pour sa géométrie et propose d'agrandir le pool à la main, `006-…` §16.2) : une unité rendue puis
  redemandée plus de `stream.thrash.max_cycles` fois (défaut 3) dans `stream.thrash.window_ms` (défaut
  2 000 ms) déclenche la **dégradation douce** : le biais de niveau des unités de plus basse priorité monte
  d'un cran (`stream.degrade.step`), jusqu'à `stream.degrade.max_bias` (défaut 2) ; l'événement
  `stream.thrashing {client, units}` part ; le biais redescend d'un cran après `stream.degrade.recover_ms`
  sans emballement. On garde l'image et la mémoire ; on baisse la netteté des moins visibles, et on le dit.

### 3.34 Les traces enregistrées et rejouées (T7 de `006-…`)

- **Enregistrer** (sortie de développement, option `stream-traces`) : `stream.trace.record.start {name}`
  note chaque demande de niveau et de paquet, avec l'instant relatif au dernier **repère** posé
  (`stream.trace.mark {label}` : une coupure de caméra, le début d'un niveau, une cinématique) ;
  `stream.trace.record.stop` écrit la trace comme une **source d'asset** (018 la cuit dans le paquet du
  niveau ; elle sert aussi à l'ordre des paquets sur le disque).
- **Rejouer** : `stream.trace.play {trace, mark, lead_ms}` (le séquenceur et le monde l'appellent avant une
  coupure) dépose les demandes de la trace à partir du repère, `lead_ms` en avance (défaut
  `stream.trace.lead_ms` = 1 000), classe `Prefetch`, échéance = instant du repère + décalage. Une trace
  rejouée ne force rien : le budget et la priorité décident.
- **Gain** : aucune image floue à une coupure connue ; `bench/stream-coupure` publie les unités en retard
  dans les 500 ms qui suivent chaque coupure, avec et sans trace.

### 3.35 L'étage froid sur SSD (DEC-329 Q3, écrit dès P4)

**Garde** : le lot `stream-etage-froid` ne part qu'après la lecture, par le conseil en brevets, des brevets
du chargement en flux (DEC-214, DEC-329) ; si un brevet couvre ce mécanisme, ce design est revu avant le
code (risque R-1, partie 015).

**Ce que c'est** : un étage entre la mémoire et la **source** d'une unité, sur le volume local le plus
rapide lu au démarrage (dossier de cache de l'utilisateur, `t3dd_user_folders`). Une unité qui quitte la
mémoire y est **écrite** au lieu d'être jetée, si la relire depuis l'étage froid coûte moins que la
refaire. Cas visés :

| Données | Pourquoi l'étage froid gagne |
|---------|------------------------------|
| données faites au runtime : pages de texture virtuelle produites par rendu (P6, P10), contenu procédural, formes de collision cuites au runtime | les refaire coûte du calcul |
| unités d'une source lente : contenu téléchargé non encore installé, disque à plateau, disque réseau, carte SD | la latence mesurée de la source dépasse celle du SSD |
| décodages chers (transcodage, et plus tard le neuronal « à la charge ») | le décodage coûte plus que la lecture sans codec |
| données du processeur peu lues (*Gears of War: E-Day*, `006-…` §16.1) | la mémoire libérée sert ailleurs |

**Décision par unité** : le client déclare `cold_eligible` et le coût de refaire (`recompute_ns`, mesuré à
la première production) ; le gestionnaire compare à la lecture froide estimée (latence et débit du volume,
calibration). **Format** : un fichier de blocs de 64 Kio (`stream.cold.file_bytes` par fichier, défaut
1 Gio), un index en mémoire (identité d'unité et niveau → bloc, empreinte BLAKE3, taille), réécrit au
`stop` du module et relu au démarrage ; aucun mappage. **Écriture** : classe `Background`, débit plafonné
par `stream.cold.write_mb_per_s` (défaut `auto` = 1/4 du débit d'écriture mesuré, `reasoning:` laisser le
volume aux lectures) ; jamais pendant une classe `Visible` en attente. **Lecture** : classe de l'unité,
vérifiée par empreinte (politique `untrusted`, §3.14 de la partie 010) ; un écart jette le bloc et relit à
la source. **Quota** : `stream.cold.quota_bytes` (défaut `auto` = le plus petit de `stream.cold.quota_max_bytes`, défaut
8 Gio, et de `stream.cold.quota_free_fraction`, défaut 0,05, de la place libre du volume, relu au démarrage) ; éviction par dernier usage ; vidé par `stream.cold.clear`.
**Usure** : écritures comptées et publiées (`stream.cold.status`), plafond journalier
`stream.cold.max_write_gb_per_day` (défaut 20).

**Formats sur disque de l'étage froid** (dossier `<cache de l'utilisateur>/t3dd/cold/`) :

| Fichier | Forme |
|---------|-------|
| `blocks-NNNN.bin` | suite de blocs de 64 Kio ; un bloc porte une unité ou un morceau d'unité ; aucun en-tête (l'index dit tout) |
| `index.bin` | en-tête : magique `T3DDCOLD` (8 octets), version (2), nombre d'entrées (4), `ContentHash` de l'empreinte de la machine et du projet (32) ; puis des entrées fixes de 72 octets : identité d'unité (`AssetId`, 16), client (`NameKey` réduit à un rang de 2 octets), niveau (2), fichier (2), premier bloc (4), nombre de blocs (4), taille utile (4), `ContentHash` du contenu (32), dernier usage en secondes depuis l'ouverture du cache (4), réservé (2) ; lu par `zerocopy` |
| `index.bin.tmp` | l'index neuf, écrit au `stop` du module et toutes les `stream.cold.index_flush_ms` (défaut 30 000) en fond, puis renommé ; un index illisible ou d'une autre empreinte vide l'étage froid, dit |

Une entrée n'existe dans l'index qu'après l'écriture complète de ses blocs ; un arrêt brutal perd au plus
les écritures depuis le dernier renommage, jamais la cohérence (les blocs non indexés sont réutilisés).

**Ce qu'il ne fait pas** : il ne remplace pas la mémoire virtuelle du système ; il ne garde rien qui se
relit aussi vite à sa source (un conteneur sur le même SSD n'y entre pas).

### 3.35.1 « Elle fait, nous faisons » : la résidence

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| pool de 70 % de la mémoire graphique, marge de 5 Mo, hystérésis de 50 Mo (`001-…` §4.3) | budget du système, moins le non diffusé, moins une marge ; pression ; hystérésis en temps | aucune saturation ; mémoire rendue aux autres | `bench/stream-pression` |
| cycle de sept images au moins, travail au repos (`STR-F12`) | époques ; unités touchées seulement | C-5 ; réaction ≤ 2 images | `bench/stream-repos`, `bench/stream-reaction` |
| visibilité par horodatage de rendu, heuristiques de 5 s et 90 s en dur (`STR-F13`, `CL-11`) | liste visible versionnée, prédiction, traces ; tout réglable | moins de flou, comportement lisible | `bench/stream-coupure` (unités en retard) |
| recréation de texture, tampon temporaire par mip, copies sur le fil de rendu (`STR-F11`) | éparse matérielle ; sinon recréation placée, file de copie, paliers | zéro allocation par mip ; moins de copies | `bench/stream-montee-mips` |
| textures et maillages dans un pool, géométrie dense et son ailleurs | un gestionnaire, un budget par genre de mémoire, des clients | aucun client qui affame les autres | `bench/stream-pression` |
| emballement de la géométrie documenté, remède manuel (`006-…` §16.2) | détection, dégradation douce, événement | aucune image perdue, cause dite | `bench/stream-pression` |
| préchargement cinématique expérimental | traces de base | zéro flou aux coupures | `bench/stream-coupure` |
| aucun étage froid | étage froid sur SSD | mémoire utilisable en plus (à mesurer) | `bench/etage-froid` |
