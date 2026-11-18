# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3)

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche (DEC-140) |
| **Specs couvertes** | `docs/specs/audio.md` ; liens avec `etude-pnj-navigation.md` (ouïe) et `etude-usages-hors-jeu.md` (code temporel, cinéma) |
| **Chantiers** | P1 (fil temps réel, horloge), P4, P5, P6b (principal), P6d, P6e, P8, P8b, P9, P9b, P9c |
| **Statut** | proposition ; rien ici n'est une décision |

**Comment lire les marques.** Chaque affirmation porte une marque : « source » (page ou publication
nommée, avec sa date de lecture), « inférence » (mon raisonnement pour notre moteur) ou « non vérifié »
(résumé, page inaccessible, mémoire). Aucun chiffre ne vient de notre moteur : tous viennent de sources
publiées, avec leur matériel quand il est connu. Les recherches web ont été faites le 2026-11-18 ; elles
ne portent que sur des sujets techniques.

**Note sur les accès.** Documentation Wwise (403), licences FMOD (page vide) et page d'Apple sur les groupes de travail audio (vide) : inaccessibles, donc « non vérifié » partout où
elles interviennent. J'ai lu à la place les API de GitHub et de crates.io, la documentation de Microsoft, Google, PipeWire, du W3C et de Valve, et des articles (DAFx, arXiv).

---

## 1. Ce que le mainteneur a décidé, et la question

**Décidé.**

- Le but : un son d'un réalisme extrême, sans jamais faire perdre une image à 120 images par seconde,
  avec la latence la plus faible, et des sources pour chaque choix (consigne de cette étude).
- DEC-023 posait kira ; DEC-064 l'a remis en jeu (kira dépend de `triple_buffer`, licence MPL-2.0, refusée par
  DEC-061) ; `audio.md` doit instruire « une exception nommée » ou « un mixage écrit sur `cpal` ». DEC-167 ajoute que
  le décodeur `symphonia` est MPL-2.0 et refusé.
- DEC-023 écartait « l'acoustique calculée depuis la géométrie ». Le but actuel (« réalisme extrême ») et DEC-142 changent la portée : la propagation est une fonction à écrire,
  bloquée seulement là où le matériel manque `[inférence]`.
- DEC-148 : toutes les plateformes à égalité ; DEC-142 : chemins écrits, bloqués et visibles ;
  DEC-173 : chaque chantier dit quelles tâches ont une version GPU ; DEC-101 : chaque fonction est un module ;
  DEC-136 : tout est multijoueur par défaut ; DEC-180 : visages par visèmes cuits ; DEC-181 : cadence rationnelle, code temporel, horloge
  dirigée de l'extérieur, extraction à un instant arbitraire.
- Les designs de P1 prévoient déjà la place du fil audio : une classe de fil qui « occupe un cœur pendant la
  frame » sans prendre de tâches (`docs/design/ordonnanceur.md` §3.19) ; la politique de contrainte de
  temps et le groupe de travail du système sont « hors de P1 : `audio.md` fera le dossier »
  (`ordonnanceur.md`, tableau des recherches d'`unsafe`) ; `frame.effects.late_max_ms` vaut 100 ms par défaut
  (`frame.md`, réglages) `[source : lecture des designs]`.

**La question que tranche l'étude.** Quelle est la meilleure combinaison connue pour un moteur audio qui
(1) ne bloque jamais la frame, (2) a la plus faible latence permise par chaque matériel, (3) rend le son
le plus réaliste possible (spatial, propagation, milliers de voix), (4) tient sur toutes les plateformes, et
(5) n'emploie que des sources à licence admise ?

---

## 2. État de l'art, technique par technique

### 2.1 Le fil audio temps réel : le cœur du sujet

**Ce que c'est.** La carte son demande un petit paquet d'échantillons (un « bloc ») à intervalles très
réguliers, par exemple 128 échantillons toutes les 2,67 ms à 48 kHz. Si le programme est en retard une seule
fois, on entend un claquement. Le code qui remplit le bloc ne doit donc jamais attendre : ni verrou, ni
allocation, ni lecture de fichier.

**Les chiffres des plateformes (sources).**

| Plateforme | Fait établi | Source |
|------------|-------------|--------|
| Windows 10 et après | Le moteur audio du système ajoute 1,3 ms (contre ~6 à ~12 ms avant). Le tampon par défaut est de ~10 ms ; `IAudioClient3` permet de demander une période plus courte, entre un minimum et un maximum que le pilote déclare. Le pilote de base de HD Audio accepte de 128 échantillons (2,66 ms à 48 kHz) à 480 (10 ms). Quand une application demande un petit tampon, toutes celles qui partagent l'appareil passent à ce tampon. Un petit tampon coûte plus d'énergie (réveils plus fréquents). | Microsoft Learn, « Low Latency Audio », mis à jour 2025-03-26 |
| Android | Mode `LOW_LATENCY` + rappel à haute priorité ; mode exclusif possible, plus rapide mais plus fragile ; on règle la taille du tampon en multiples de la « rafale » (burst) et on l'agrandit d'une rafale à chaque sous-alimentation (« xrun »). Le flux peut être déconnecté à tout moment (casque débranché) : il faut le fermer depuis un autre fil. | Android NDK, guide AAudio (lu le 2026-11-18) |
| Linux (PipeWire) | Rythme par défaut 1024 échantillons, minimum 32, maximum 8192, à 48 kHz ; priorité temps réel par un module ; verrouillage mémoire (`mlock`) permis. 32 échantillons à 48 kHz = 0,67 ms. | documentation PipeWire, page de configuration (lue le 2026-11-18) ; le calcul est le mien `[inférence]` |
| Web | Bloc de 128 échantillons par défaut ; `baseLatency` d'exemple 5,8 ms à 44,1 kHz avec 128 échantillons et double tampon ; `outputLatency` est une estimation à relire souvent ; la taille du bloc peut s'indiquer (`renderSizeHint`). | spécification Web Audio du W3C (lue le 2026-11-18) |
| macOS, iOS | Chaque appareil a un fil d'entrée-sortie temps réel ; les fils auxiliaires de calcul doivent rejoindre son « groupe de travail » (workgroup) pour être ordonnancés avec lui. | **non vérifié** : la page d'Apple est revenue vide ; connaissance de mémoire |

**Qui le fait bien, et ses pièges.**

- La bibliothèque `cpal` (Apache-2.0, version 0.18.2 du 2026-08-16, 29,5 millions de téléchargements) offre
  WASAPI, Core Audio, ALSA, PipeWire, PulseAudio, JACK, AAudio, Web Audio ; ses estampilles de temps
  incluent désormais la latence de l'appareil (CoreAudio, WASAPI, iOS, ALSA) et elle signale les
  sous-alimentations `[source : crates.io, CHANGELOG de cpal, lus le 2026-11-18]`.
- **Piège de licence.** L'option `realtime` de `cpal` s'appuie sur `audio_thread_priority` de Mozilla, dont la
  licence est MPL-2.0 (version 0.38.0) `[source : crates.io ; le lien option → crate vient du CHANGELOG de cpal « audio_thread_priority is bumped »]`.
  Or `deny.toml` a `all-features = true` : une option de licence refusée fait échouer le contrôle
  `[source : deny.toml]`. Donc `cpal` sans l'option `realtime` ; la priorité temps réel est à écrire (ou à
  chercher) à part `[inférence]`.
- `thread-priority` (MIT, 3.1.1, 2026-06-20) existe ; sa couverture de la politique « contrainte de temps » de macOS, du
  MMCSS de Windows et de `rtkit` n'est pas établie `[non vérifié]`. Le dossier d'`unsafe` de
  DEC-083 reste à faire dans `audio.md` (le design de l'ordonnanceur l'annonce).
- **Rendre dans le rappel ou dans un fil à part ?** La spec pose la question. Le rappel du périphérique est déjà
  temps réel ; un fil séparé ajoute un tampon et donc de la latence. Les bibliothèques de jeu en Rust
  rendent dans le rappel (kira, Firewheel : `cpal` appelle le rendu) `[source : dépendances sur crates.io]`.
  `[Inférence]` : rendre dans le rappel, et pousser tout le reste (décodage, lancer de rayons, mises à jour
  lourdes) dans des fils de fond qui remplissent des tampons d'avance ; les fils auxiliaires de mixage
  parallèle, s'il y en a, rejoignent le groupe de travail du périphérique (macOS) ou le service de classe
  « Pro Audio » (Windows : « Real-Time Work Queue », recommandé par Microsoft pour les fils d'audio
  `[source : Microsoft Learn, même page]`).

**Vérifier qu'on ne bloque jamais.** `RealtimeSanitizer` (LLVM) marque une fonction « non bloquante » et
signale tout appel à `malloc` ou à un verrou ; le paquet `rtsan-standalone` l'enveloppe pour Rust, mais n'a qu'une
version instable et son intégration au compilateur est en cours `[source : lib.rs et docs.rs, paquet rtsan-standalone, 2026-11-18]`. C'est un outil de test, pas une dépendance du jeu livré `[inférence]`. La règle « zéro allocation
prouvée par un test » (AGENTS.md) s'y appuie plus un compteur d'allocation à nous.

**Gestion de l'énergie au repos.** Un petit bloc réveille le processeur souvent (Microsoft le dit : « 1 ms » =
plus de réveils, moins de batterie) `[source : même page]`. Le spec d'Unreal montre un moteur de comparaison qui se
réveille des dizaines de fois par seconde au repos (`audio.md` spec, section 6) `[source : spec]`. `[Inférence]` : un
« mode repos » qui grossit le bloc quand aucune voix n'est audible ; mais sous Windows, changer la période du moteur
partagé peut être refusé (`AUDCLNT_E_ENGINE_PERIODICITY_LOCKED`, même page), donc à mesurer.

**Latence perçue.** Le son qui retarde l'image est détecté en moyenne à partir de 125 ms de retard (et à 45 ms
d'avance) ; il est jugé inacceptable vers 185 ms de retard (ITU-R BT.1359, 1998, via les chiffres
cités par une revue de 2022 et deux articles secondaires) `[source : ITU-R BT.1359 ; chiffres lus dans des résumés, texte non relu]`.
Une autre étude cite 35 ms d'avance et 100 ms de retard `[source : TV Technology, secondaire]`. Ces seuils sont faits pour
la télévision, pas pour un tir de jeu `[inférence]`. Conséquence : la valeur par défaut de
`frame.effects.late_max_ms` (100 ms) est au bord de ce qui se remarque ; à mesurer en P6b et à baisser si l'écoute
le demande `[inférence]`.

**Bluetooth.** SBC ~100–250 ms, AAC ~120–200 ms, aptX Low Latency ~32–50 ms, LC3 ~20–50 ms ; sources commerciales discordantes `[faible confiance]`. Le moteur doit **lire** la latence annoncée
par le système et la dire à l'utilisateur au-delà d'un seuil `[inférence]`.

### 2.2 Le graphe de traitement sans allocation, et les bibliothèques Rust

**Ce que c'est.** Un graphe de nœuds (lecteurs, effets, bus, sortie) évalué par blocs, avec des tampons réservés
au démarrage.

**Les candidates, avec licence (sources : crates.io et GitHub, lus le 2026-11-18).**

| Bibliothèque | Version, date | Licence | Verdict pour nous |
|--------------|---------------|---------|--------------------|
| `kira` | 0.12.6, 2026-10-28 | à vérifier crate par crate ; dépend de `triple_buffer` 9.x | **refusée** sans exception : `triple_buffer` 9.0.1 est MPL-2.0 ; `symphonia` en option (MPL-2.0) |
| `firewheel` (graphe, Bevy) | 0.15.0, 2026-11-13 ; dépôt actif (poussé le 2026-11-13, 324 étoiles) | Apache-2.0 ou MIT | **refusée** telle quelle : `firewheel-graph` dépend de `triple_buffer` ^9 de façon non optionnelle ; sans verrou (« no mutexes »), silence optimisé, `no_std` possible ; non-objectif : moteur de station audio `[source : README]` ; l'absence d'allocation n'est pas affirmée |
| `fundsp` | 0.23.0, 2026-01-07 | MIT ou Apache-2.0 | admise ; boîte à outils de DSP et de synthèse, pas un moteur de jeu |
| `rubato` (rééchantillonnage) | 5.1.0, 2026-11-12 | MIT ou Apache-2.0 | admise |
| `rtrb` (file sans attente, un producteur un consommateur) | 0.4.1, 2026-10-25 | MIT ou Apache-2.0 | admise |
| `hrtf` (convolution binaurale) | 0.10.0, 2026-11-08 ; 742 878 téléchargements | MIT | admise ; données de réponses impulsionnelles à vérifier (§2.4) |
| `audionimbus` (enveloppe de Steam Audio) | 0.17.0, 2026-11-09 | Apache-2.0 | admise, mais lie une bibliothèque C++ : voir §2.5 |

**Inférence.** Les deux moteurs de jeu les plus avancés de l'écosystème Rust s'arrêtent sur la même brique
refusée : le troc (échange de tampons de paramètres sans verrou entre fil de jeu et fil audio). Le plus simple, qui
n'appelle aucune exception, est de **ne pas échanger de gros blocs** : des commandes en petites structures
copiables dans une file `rtrb` (jeu → audio) et des retours en petites structures copiables dans une autre file
(audio → jeu) ; l'audio ne détruit jamais rien (les ressources libérées repartent par la file retour, et sont
détruites côté jeu). On évite ainsi aussi un `Arc` détruit dans le fil audio `[inférence]`. À prouver par un banc
(B-AUD-2) : gigue de rappel et xruns sous charge à 120 images par seconde.

**Écart au « Tout en Rust ».** Kira et Firewheel sont « les bonnes idées à lire » (graphe acyclique, nœuds
silencieux sautés, paramètres lissés) ; on ne reprend pas leur code, on reprend leurs idées avec nos noms
(DEC-060, règles de « Nos noms ») `[inférence]`.

### 2.3 Décodage, streaming et codecs

**Formats ouverts et licence.**

- **Opus** (RFC 6716) : licences de brevets perpétuelles et gratuites de Xiph, Broadcom et Microsoft
  (via Skype), avec une clause de résiliation défensive en cas de procès sur Opus `[source : opus-codec.org/license, lu le 2026-11-18]`.
  12 vecteurs de conformité RFC 8251 sont publiés `[source : README de opus-decoder]`.
- **Vorbis** : crate `lewton` (MIT ou Apache-2.0) **0.10.2, dernière publication 2021-01-20**, ~10,8 millions de
  téléchargements ; **FLAC** : `claxon` (Apache-2.0) **0.4.3, dernière publication 2020-08-09**, ~5,8 millions
  `[source : crates.io]`. Elles ne sont plus mises à jour (inférence : stables mais à épingler et à couvrir de nos tests).
- **Décodeurs Opus en Rust pur, tous jeunes** (aucun n'a de version 1.0) `[source : docs.rs, 2026-11-18]` :
  `opus-decoder` 0.1.1 (2026-03-12, Apache-2.0 ou MIT, `#![forbid(unsafe_code)]` pour la partie exacte, pas de
  SIMD, « la performance est une phase future », conformité aux 12 vecteurs **annoncée par l'auteur**) ;
  `opus-rs` (port de libopus 1.6, licence BSD-3 d'origine, version 0.1.3x) ; `ruopus` (MIT, décodeur et encodeur) ; `mousiki`
  (zéro allocation, `no_std`). Les liens de dépôt de `opus-decoder` sont incohérents entre la page et le README `[source : docs.rs]` : prudence.
- **MP3** : encore dans beaucoup d'assets ; je n'ai pas vérifié l'état de ses brevets `[non vérifié]`. **AAC** : décodeurs
  du système (Windows, Apple, Android) plutôt que le nôtre ; état des brevets `[non vérifié]`.
- **`symphonia`** : MPL-2.0 (poussé le 2026-11-08, 3 488 étoiles) : écarté par DEC-167 `[source : GitHub API]`. Même son
  ombre `symphonium` que Firewheel emploie en option.

**Streaming.** Les musiques et les dialogues longs se décodent dans un fil de fond avec un tampon d'avance ;
le rappel ne lit jamais un fichier (D13). Les petits sons (impacts, pas) restent en mémoire, décodés au chargement ou en
bloc compressé court. Le conteneur du cook en blocs de 64 Kio (T-IO-2) peut porter les segments audio `[inférence]`.

**Recommandation.** (a) Opus comme codec par défaut de la musique, des dialogues et de la voix en réseau (un seul
codec dans tout le moteur : le même décodeur sert le fichier et la voix) ; (b) PCM et un codec très court à faible
coût pour les impacts ; (c) FLAC et WAV acceptés à l'import, recodés au cook ; (d) Vorbis accepté à l'import pour les
bibliothèques existantes ; (e) décodeurs en Rust sûr, dans un module `audio-codecs` : on part de `lewton` et `claxon`
(MIT ou Apache-2.0) et on **mesure** les trois décodeurs Opus jeunes contre la référence C (banc B-AUD-5) avant de
choisir « garder, corriger ou écrire le nôtre depuis la RFC 6716 » `[inférence]`. La référence en C est sous BSD-3 : la lire
est permis, le code d'Unreal est sans rapport.

### 2.4 Son spatial : HRTF, binaural, ambisonique, objets

**Ce que c'est.** Un casque n'a que deux oreilles ; pour donner l'impression qu'un son vient d'au-dessus ou
de derrière, on le filtre comme le ferait la tête et l'oreille de l'auditeur. Ce filtre, la **HRTF**, dépend de
la direction. L'**ambisonique** est une façon de décrire tout le champ sonore autour de l'auditeur par quelques canaux
(ordre 1 : 4 canaux ; ordre 3 : 16 ; (N+1)² en général) ; on peut le tourner à la tête de l'auditeur à coût
faible, puis le convertir en binaural ou en haut-parleurs.

**Ce qui se fait de mieux.**

- **Steam Audio** (Valve, Apache-2.0, 4.8.1 du 2026-02-11, 3 007 étoiles, dépôt actif) : HRTF avec fichiers SOFA ; ambisonique jusqu'à l'ordre N ; direct (atténuation, absorption de l'air,
  directivité, occlusion par un rayon, transmission en 3 bandes) ; réflexions par lancer de rayons en réponse impulsionnelle ambisonique ; réverbération indépendante du nombre de sources ; sondes cuites ;
  chemins ; rayons par fournisseur intégré, Intel Embree ou AMD Radeon Rays (GPU) ; liaisons Unity, Unreal, FMOD, Wwise `[source : GitHub API, notes de version, guide de l'API C]`. Aucun chiffre de coût publié.
- **Resonance Audio** (Google, Apache-2.0) : dépôt **archivé** le 2022-09-08 `[source : GitHub API]` ; dépassé comme dépendance, utile comme lecture.
- **Systèmes de plateforme.** Microsoft Spatial Sound (Windows, Xbox, HoloLens 2) : barres de canaux jusqu'à 8.1.4.4 (17) et
  **objets dynamiques** positionnés dans l'espace ; limites selon le format : Dolby Atmos sur HDMI 20 objets dynamiques,
  Dolby Atmos casque 128 (Windows, Xbox Série), DTS:X sur HDMI 32 (Windows) ou 20 (Xbox), Windows Sonic 128 (Windows) ; sur Xbox One
  l'encodage est fait en matériel sans coût processeur ; si la fonction n'est pas activée par l'utilisateur,
  `GetMaxDynamicObjectCount` rend 0 `[source : Microsoft Learn, mis à jour 2026-04-15]`. La plateforme ne
  fait **que** la position sur une sphère idéale : Doppler, atténuation, occlusion, réverbération restent à
  l'application `[source : même page]`. Apple propose le cadre PHASE (macOS, iOS, tvOS, visionOS : acoustique tenant compte
  de la géométrie, occlusion, réverbération, mélangeur spatial) `[source : page d'accueil de la documentation, titres seuls ; détails non vérifiés]`.
  PlayStation : le « Tempest 3D AudioTech » est un bloc de calcul GPU remanié, d'une puissance SIMD citée comme équivalente
  aux huit cœurs de la PS4, avec des HRTF choisies dans une petite bibliothèque `[source : presse sur l'exposé de Mark Cerny, mars 2020 ; chiffres
  de seconde main]` ; l'interface est sous accord du constructeur `[non vérifié]`.
- **Formats d'objets, en comparaison.** Dolby Atmos et DTS:X sont des formats sous licence ; leur rendu passe par les
  API ci-dessus sans SDK de notre côté `[source : Microsoft Learn]` `[inférence]`. **IAMF / Eclipsa Audio**
  (Alliance for Open Media, Google, Samsung) est ouvert et sans redevance, avec un décodeur de référence sur GitHub
  (dépôt actif, poussé le 2026-11-16, licence non lue) ; en juin 2025 l'objet n'y était qu'« à venir » `[source : AOMedia, Google, Tonmeister, 2025]`.
  Il peut servir de format d'**export** (cinéma, P6e), non de rendu `[inférence]`.
- **Ambisonique à bas ordre avec rendu binaural par moindres carrés de magnitude (MagLS)** : l'ordre bas (1 à 3)
  perd les détails de HRTF ; MagLS ne corrige que l'amplitude au-dessus d'une fréquence, où la phase compte peu ; Engel,
  Goodman et Picinali (Acta Acustica, 2022) recommandent la variante « BiMagLS » pour des signaux ambisoniques bilatéraux
  `[source : résumés d'articles, 2026-11-18 ; non relus en entier]`.

**Le coût.** `firewheel-ircam-hrtf` conseille de **ne pas dépasser 32 à 64 émetteurs à HRTF** sur les appareils peu puissants
(« modérément cher ») `[source : README, 2026-11-18]`. Aucun banc publié indépendant que j'aie lu pour la convolution HRTF
par source. `[Inférence]` : donc l'architecture standard est **hybride** : quelques sources « héros » (proches, importantes)
convoluées directement par HRTF ; toutes les autres encodées en ambisonique d'ordre 1 à 3, additionnées en un seul champ
(coût indépendant du nombre de sources), puis rendues en binaural ou en haut-parleurs par MagLS ; les objets de la
plateforme prennent le relais là où le système les rend mieux (Atmos, Sonic, Apple).

**Les données de HRTF, avec licences `[source : documentation HUTUBS, Zenodo, arXiv, README de firewheel-ircam-hrtf]`.**

| Jeu | Licence | Remarques |
|-----|---------|-----------|
| HUTUBS (TU Berlin) | CC BY 4.0 | 96 sujets, 440 directions |
| SADIE II (York) | « apache2.0 » sur la notice Zenodo | 18 sujets, 2 818 directions ; WAV et SOFA ; 2024-06-18 |
| ARI (Autriche) | non trouvée | 97 sujets, 1 550 directions |
| IRCAM Listen (utilisé par `hrtf`) | non indiquée | simple lien de téléchargement |

`[Inférence]` : jeu par défaut sous CC BY 4.0 ou Apache-2.0 (HUTUBS ou SADIE II), à confirmer par lecture des textes
de licence (la licence admise par `deny.toml` concerne le code, pas les données ; une licence de données avec
attribution est à décider par le mainteneur). Le format SOFA (AES69) permet à l'utilisateur de fournir sa propre HRTF.
**HRTF personnalisée** : plusieurs brevets existent (Dolby US 11,778,403 et US 12,096,200 « Personalized HRTFs via optical capture » ;
US 10,659,908 sur la photo d'oreille ; la demande WO2023000088 de McMaster) `[source : USPTO et Google Patents ; revendications non lues]`.
La voie « choisir parmi des profils » est ancienne (PS5) mais n'est pas libre de brevet `[non vérifié]`. À faire relire par le conseil (DEC-172, DEC-180).

### 2.5 Propagation et acoustique

**Ce que c'est.** Un son n'arrive pas en ligne droite : un mur l'étouffe (**occlusion**), un coin le fait tourner (**diffraction**),
une grande salle le fait résonner (**réverbération**), un couloir le canalise. On peut approcher cela de quatre façons.

- **Zones et portails à la main** : très bon marché et prévisible, mais travail humain et faux quand la géométrie change.
- **Lancer de rayons à l'exécution** : suit la géométrie qui bouge ; bruit, coût CPU ou GPU, latence.
- **Sondes cuites** : exécution très bon marché, réalisme élevé (vagues) ; géométrie statique, stockage, temps de cuisson.
- **Neuronal appris** : rapide à l'exécution ; recherche, aucun produit de jeu connu.

**Qui fait le mieux.**

- **Project Acoustics** (Microsoft, issu de Project Triton, « Gears of War 4 », 2016) : simulation d'ondes à la cuisson
  sur Azure, paramètres d'occlusion, de portail et de réverbération stockés, et un coût d'exécution annoncé de
  **100 µs par source** (SIGGRAPH 2014, Raghuvanshi et Snyder) `[source : résumé de la publication sur microsoft.com ; matériel non indiqué]`.
  **Le dépôt est archivé depuis le 2022-11-18** (licence CC-BY-4.0, dernier jalon documenté : encodeur 4.0.0, novembre 2022)
  `[source : GitHub API et changelog lus via recherche]`. `[Inférence]` : produit dormant, non recommandable comme dépendance.
- **Steam Audio** : lancer de rayons pour les réflexions, **sondes cuites** de réverbération et de chemins, rayon unique
  pour l'occlusion ; fournisseurs Embree et Radeon Rays (GPU, jusqu'à plus de 100 fois plus vite pour la cuisson
  selon les notes de la bêta 15, anciennes) `[source : notes de version, guide ; chiffre vendeur, ancien]`. Le guide dit que
  Radeon Rays peut **concurrencer le rendu** pour le temps GPU `[source : guide de l'API C]`.
- **Wwise** : pièces, portails et diffraction géométrique ; **FMOD** : géométrie simple `[non vérifié : documentation inaccessible]`.
- **NVIDIA VRWorks Audio** : moteur d'acoustique géométrique en CUDA et OptiX, annoncé « entièrement accéléré par le matériel » ;
  date inconnue, produit peu suivi `[source : page développeur ; état non vérifié]`.
- **Recherche récente.** SonoTraceUE (arXiv 2602.19652, février 2026) : acoustique par lancer de rayons matériel dans un plugin d'un moteur
  du commerce, en temps quasi réel `[source : arXiv, résumé]` ; réseaux neuronaux de champs acoustiques (DANF, MERL, Interspeech 2025) qui
  prédisent des réponses ambisoniques, **sans cas de jeu en temps réel trouvé** `[source : recherche 2026-11-18]`.

**Réverbération en temps réel, sans convolution lourde.** Les réseaux de lignes à retard à rétroaction (FDN) donnent
une queue dense pour un petit coût : Schlecht et Habets (2020) proposent des matrices « velvet » ; Fagerström et al. (DAFx
2020) annoncent qu'avec du bruit velours on égale la densité d'écho d'un FDN classique avec la moitié des lignes
et **plus de 50 % de calcul en moins** dans une configuration pratique `[source : arXiv 1912.08888 ; DAFx 2020 ; chiffres d'auteurs]`. `[Inférence]` : une
réverbération FDN paramétrée par des rayons (temps de réverbération par bande, taille de pièce, densité) est le chemin
bon marché pour des milliers de voix ; la convolution est réservée aux cas qui valent son prix.

**Brevets (à lire avant le design ; je n'ai pas lu les revendications).**

| Brevet | Titulaire | Sujet | État selon Google Patents | Risque pour nous `[inférence]` |
|--------|-----------|-------|----------------------------|------------------------------|
| US 9,510,125 B2 | Microsoft | codage paramétrique du champ d'ondes pour sources dynamiques | **actif**, échéance estimée 2034-08-08 | fort : **ne pas** coder les champs d'ondes précalculés à cette manière avant avis |
| US 10,679,407 B2 | Univ. de Caroline du Nord | réflexions diffuses et diffraction d'ordre supérieur par groupes de rayons sur des morceaux de surface | actif, échéance estimée 2035-06-29 | moyen : éviter le regroupement de rayons par séquences de morceaux |
| US 9,940,922 B1 | idem | filtres de réverbération paramétrés par rayons, rendu en harmoniques sphériques | « Expired - Fee Related » | à confirmer par le conseil : une échéance lapsée n'est pas une certitude |
| US 9,977,644 B2 | idem | propagation pour plusieurs sources groupées | « Expired - Fee Related » | idem |
| US 12,099,784 B2 | à lire | simulation de son par patchs, sans relancer les rayons pour chaque récepteur | publié, état non vérifié | à lire |
| US 12,328,569 B2 | à lire | réponse impulsionnelle tirée d'un champ de radiance neuronal | publié, état non vérifié | à lire |
| US 12,243,510 | à lire | synthèse de son de moteur | état non vérifié | à lire (§2.9) |

`[source : Google Patents et USPTO, 2026-11-18 ; Google précise que l'état est une supposition, pas une conclusion juridique]`. Les méthodes
génériques (FDN, lancer de rayons simples, zones et portails, cuisson de sondes) sont anciennes et publiées, mais je n'ai pas fait d'analyse de libre
exploitation ; elle revient au conseil de DEC-172 `[non vérifié]`.

**Combinaison recommandée** (voir §3) : zones et portails automatiques (graphe de zones partagé avec les PNJ) + rayons groupés
vers la physique pour l'occlusion et la diffraction approchée + réverbération FDN paramétrée par des rayons et des sondes cuites au cook de
P4 + simulation sur GPU de fond pour la cuisson.

### 2.6 Milliers de voix et leur niveau de détail

**Ce que c'est.** Un jeu ouvert déclenche des milliers de sons (foule, feuillage, pas, ambiances). Seuls quelques dizaines
s'entendent. Il faut **ne pas les calculer** quand ils sont inaudibles, sans les perdre.

**Les pratiques connues.** Voix virtuelles : un son sous un seuil de volume ou au-delà d'une limite avance sa tête de lecture sans décoder ni mixer et redevient réel s'il se
fait entendre ; priorité et plafond par catégorie décident qui est volé `[source : Wwise, par résumé de recherche ; page non lue]`. Culling perceptif : thèse de METU, tests d'écoute MUSHRA
`[source : résumé]`. Aucune publication lue sur un mélangeur SIMD de milliers de voix `[non vérifié]`.

**Recommandation `[inférence]`.**

1. Un **estimateur d'audibilité** par émetteur, calculé hors du rappel, par lots, à fréquence variable : volume après distance, directivité, bus, masque
   (voir plus bas), avec hystérésis. Rien dans le rappel ne décide.
2. **Trois niveaux de détail** de voix : *complète* (HRTF directe, occlusion fine, effets), *légère* (ambisonique d'ordre 1, filtre simple),
   *virtuelle* (position de lecture seulement). Les foules lointaines deviennent des **bus de zone** pré-mixés : une boucle de foule par
   zone, modulée par la densité, au lieu de mille voix (voir le continuum héros-foule des PNJ, `etude-pnj-navigation.md`).
3. Le mélange des voix légères se fait **en SIMD sur tableaux de structures séparés** (voix par groupes de 8 ou 16), sans branche par voix.
4. Les sons déclenchés sans effet audible (silence, hors portée) ne coûtent qu'une entrée dans une liste (D16).
5. Un **budget de voix** par niveau de rendu, réglable, avec le nombre de voix volées visible par commande.

### 2.7 Mixage dynamique : bus, ducking, instantanés, chaîne latérale

**Ce que c'est.** Un arbre de bus (musique, voix, effets, ambiance) avec volumes, effets, réverbérations, et des règles :
le **ducking** baisse la musique quand quelqu'un parle ; un **instantané** (snapshot) change d'un coup tout un jeu de volumes
(menu, plongée, pause) ; la **chaîne latérale** (sidechain) commande un compresseur par un autre bus ; le **HDR audio** choisit une
fenêtre de volumes entendus selon le son le plus fort.

**Normes de volume.** Sony ASWG-R001 (v1.10, 2013) : −24 LKFS (±2) pour consoles de salon, −18 LKFS (±2) pour portables, crête vraie
maximale −1 dBTP, mesure ITU-R BS.1770 et EBU Tech 3342 ; une ancienne version disait −23 ; GANG citerait −16 pour portables
`[source : articles secondaires ; texte de Sony non relu]`. `[Inférence]` : mesure de sonie intégrée au moteur (courte et intégrée),
cible par plateforme dans un réglage, limiteur à crête vraie en fin de chaîne.

**Recommandation.** Les bus et leurs règles sont **des données de projet** (règle n°4) et des commandes (règle n°3) ; pas de
format d'outil externe. La chaîne latérale et le ducking sont évalués dans le fil audio sur les niveaux **mesurés** du bloc précédent (pas de
dépendance au jeu).

### 2.8 Musique interactive

**Ce que c'est.** **Resequençage horizontal** : on enchaîne des morceaux ou des phrases selon l'état du jeu, aux
mesures ; **couches verticales** : on active ou coupe des pistes d'un même morceau, de même tempo et tonalité.
Les transitions se font sur une grille de temps musicale ; ABZU est cité en exemple de resequençage horizontal avec points de
synchronisation au début de chaque mesure `[source : résumé de pages secondaires, Wwise blog et livres, 2026-11-18]`.
Aucune documentation officielle de FMOD ou Wwise n'a pu être lue `[non vérifié]`.

**Recommandation `[inférence]`.** Une **horloge musicale en échantillons** dans le fil audio (tempo, mesure, temps) ; une
transition est une commande **datée** sur cette horloge (« à la prochaine mesure ») ; les couches sont des voix synchronisées
démarrées à l'échantillon près. Le jeu ne décide jamais « maintenant » ; il demande « à la mesure suivante ». Cela rejoint
DEC-181 (commandes datées sur le temps de séquence) et sert le cinéma (P6e).

### 2.9 Synthèse procédurale et son physique

**Synthèse modale.** Un objet frappé vibre selon quelques « modes » (fréquences amorties) ; le son est la somme de ces
oscillateurs excités par la force du contact. Travaux de référence : O'Brien, Shen et Gatchalian (SIGGRAPH 2002), van den Doel, Kry
et Pai (UBC, impacts, glissements, roulements), Maunsbach et Serafin (SMC 2019, boîte à outils pour un moteur du commerce, textures
modales), et une synthèse récente de frottement et roulement non linéaire (arXiv 2112.08984, orientée hors temps réel)
`[source : recherche 2026-11-18, résumés]`. Les paramètres des modes se tirent d'une analyse de maillage ou de mesures, au cook (P4).

**Coût sur GPU.** Un banc de 1 000 000 de modes (filtres à phaseur) pour un bloc de 512 échantillons à 48 kHz (budget 10,7 ms) prend
**3,17 ms médian / 3,94 ms au 95e centile** sur un PC avec un RTX 4070 (CUDA) et **5,72 / 5,87 ms** sur un Mac mini M2 (GPU intégré, Metal) ;
pour 1 000 modes, 0,05 et 0,17 ms ; ces durées incluent les transferts `[source : Skare, DAFx24, tables 3 et 4 ; matériel : Intel i7-12700 + RTX 4070, Apple M2 Pro 10 cœurs]`.
`[Inférence]` : le modal massif (casse, foule d'objets) est une charge GPU possible, **hors du chemin de latence** (voir §2.13).

**Véhicules.** Boucles par régime avec fondus (nombreux enregistrements) contre **granulaire** (cycles d'allumage découpés en grains rejoués selon le régime). Audiokinetic : le granulaire
donne souvent de meilleurs résultats avec moins de travail, mais est rarement une solution unique ; AudioMotors (dans FMOD) a servi dans WRC5 ; fondu ≈ un tiers du grain
`[source : Audiokinetic, MCV, Gizmodo, 2026-11-18 ; secondaires]`. Le brevet US 12,243,510 porte sur la synthèse de son de moteur `[revendications non lues]` : à faire lire. Aucune comparaison de coût trouvée.

**Outils de synthèse.** `fundsp` (MIT ou Apache-2.0) donne les briques (oscillateurs, filtres, bruits) ; on peut aussi écrire les nôtres. Le graphe de
matière d'un son (type « graphe de signal ») est une apparence, pas une logique : permis (AGENTS.md) `[inférence]`.

### 2.10 Dialogue, voix, capture micro

- **Dialogue** : les lèvres viennent de visèmes cuits (DEC-180) ; l'audio ne fait que dater le départ du son avec l'animation ; files de dialogue, interruptions et ducking sont des
  règles du mixage (§2.7) `[inférence]`.
- **Capture** : même couche de périphériques que la sortie ; sous Windows 10 et après, le moteur ajoute environ 0 ms côté entrée `[source : Microsoft Learn]`.
- **Voix en jeu** : Opus à bas délai, suppression de bruit, annulation d'écho. **RNNoise** (Xiph, BSD-3) est léger, mais Debian a discuté des données de son modèle
  `[source : liste Debian, 2021, non tranché]` ; **DeepFilterNet** (Apache-2.0 ou MIT) est plus propre mais ~40 ms de latence, dernière version 0.5.6 d'août 2023
  `[source : blog de vendeur, secondaire]`. Annulation d'écho (AEC3 de WebRTC) : `[non vérifié]`.
- La voix des autres joueurs suit le même chemin spatial que les sources du jeu.

### 2.11 Sortie multicanal et périphériques : par plateforme

| Plateforme (DEC-148) | Interface de sortie | Latence et réglages établis | Spatial natif | État du chemin (DEC-142) |
|----------------------|---------------------|-----------------------------|----------------|----------------------------|
| **Windows** | WASAPI partagé (`IAudioClient3`, période courte) ; exclusif possible ; ASIO pour du matériel pro | moteur 1,3 ms ; période minimale déclarée par le pilote ; 128 échantillons sur le pilote de base | Spatial Sound : Atmos, DTS:X, Sonic (objets : 20 à 128) | écrit ; non mesuré sur la machine de mesure du moment |
| **Xbox** | interfaces du kit GDK ; mêmes principes de Spatial Sound ; encodage en matériel sur Xbox One | limites de Spatial Sound par console et version | idem | **bloqué** (accord constructeur) `[non vérifié pour les détails]` |
| **macOS, iOS, iPadOS** | Core Audio via `cpal` ; groupes de travail ; PHASE | `cpal` ajoute la latence d'appareil aux estampilles | PHASE, audio spatial système | **mesurable sur la machine de mesure** |
| **Linux** | PipeWire (par défaut dans `cpal`), PulseAudio, ALSA, JACK | quantum 32 à 8192 à 48 kHz ; temps réel par module | aucun standard ; HRTF et ambisonique par nous | écrit ; non mesuré |
| **Android** | AAudio (Oboe en repli) ; mode faible latence, exclusif | tampon en multiples de rafale ; compteur de sous-alimentations | l'API « Spatializer » du système `[non vérifié]` | écrit ; non mesuré |
| **PlayStation** | interface du constructeur | Tempest, matériel dédié | HRTF du système | **bloqué** (sous licence) |
| **Web** | Web Audio, `AudioWorklet` | bloc de 128 ; `baseLatency` et `outputLatency` | `PannerNode` HRTF, stéréo seulement | export P8b ; fils partagés demandent un contexte isolé `[non vérifié]` |
| **Casques de réalité virtuelle** | sortie choisie par le runtime OpenXR | à lire à chaque appareil | spatialiseur du casque | `[non vérifié]` |

**Règles.** Rien n'est supposé de la machine : taille de bloc, fréquence d'échantillonnage, nombre de canaux, latence d'appareil, mémoire unifiée ou
non, tout se **lit à l'ouverture du flux** et se relit au changement de périphérique ; un changement d'appareil en cours de jeu (casque
débranché, Bluetooth) ne coupe jamais le moteur : on rouvre le flux depuis un fil de fond et on rejoue le
dernier bloc de silence `[inférence, appuyée par le guide AAudio sur les déconnexions]`.

### 2.12 Outils : ce que Wwise et FMOD offrent aux concepteurs sonores

**Établi.** Wwise a des voix virtuelles, des priorités, des plafonds, des paramètres de jeu, de la musique interactive ; Steam Audio a un plugin Wwise depuis la 4.6.0
(décembre 2024) `[source : notes de version de Steam Audio ; le reste non vérifié, documentation Wwise inaccessible]`. FMOD Studio : événements, bus, instantanés, transitions
`[non vérifié]`. Leurs licences sont commerciales et à paliers, non lues `[non vérifié]` : aucun de ces outils n'entre dans le moteur (DEC-061) `[inférence]`.

**Ce que le moteur doit offrir `[inférence]`.** (1) Un éditeur de mixage dans l'éditeur (P8) : bus, niveaux en direct, instantanés, sonie. (2) Un **auditeur** : écouter depuis une
position, voir les rayons d'occlusion et les voix virtualisées, et savoir « pourquoi ce son est-il inaudible ? ». (3) Le rechargement à chaud d'un son ou d'un bus. (4) Tout par commande
(règle n°3) : jouer, arrêter, lire les voix actives, régler un bus, lister les appareils. (5) Des événements sonores en données (sons possibles, aléa sans répétition, règles de volume).

### 2.13 L'audio sur GPU : lesquelles des tâches y gagnent (DEC-173)

**Ce que disent les mesures publiées.**

- Lancement d'un noyau vide : médiane **0,01 ms** (RTX 4070, CUDA), 0,11 ms (AMD RX 5700 XT, Metal sur Mac), 0,13 ms (M2, Metal) ; 95e centile
  0,03, 0,17, 0,17 ms `[source : Skare, DAFx24, table 3]`.
- Transfert de données de 100 Mio entre CPU et GPU : ~9 à 10 ms sur le PC à GPU séparé ; ~7,7 à 9 ms sur le M2 quand on copie, **0,13 à 0,16 ms en
  mémoire unifiée sans copie** `[source : même article, table 5]`. Le temps de transfert dépend donc du matériel (DEC-148).
- Lecture aléatoire de 128 Mio (granulaire) avec 4 096 pistes : 1,03 ms (PC) et 0,72 ms (M2) ; avec 65 536 pistes : 19,3 ms et 4,8 ms `[source : table 6]`.
- **Les longs 95e centiles viennent de l'ordonnancement du système** : sur le PC, un mode « simulation de station » avec attente par sommeil fait passer le 95e centile
  de 3,73 à 10,94 ms pour le même travail (attente active : 8,07 ms) `[source : table 7]`.
- AMD TrueAudio Next : 512 convolutions variables dans le temps en temps réel (exposé GDC 2019, chiffre du vendeur) ; GPU Audio Inc : promesses de convolution
  GPU sans latence ajoutée, **aucune mesure indépendante** trouvée `[source : AMD GPUOpen ; Synthtopia 2022]`. Rosseel et van Waterschoot (arXiv 2509.04390, 2025-2026) :
  la convolution sur GPU atteint le temps réel avec **moins de latence** que sur CPU pour des espaces très réverbérants (chiffres non lus) `[source : résumé arXiv]`.

**Le verdict `[inférence]`.** Le rappel du périphérique reste sur CPU : un cycle GPU peut avoir un 95e centile de plusieurs millisecondes et l'attendre
ferait claquer le son. Les tâches qui **gagnent** une version GPU sont celles qui tolèrent un retard d'un ou plusieurs blocs, ou qui sont hors temps réel :

| Tâche | GPU ? | Pourquoi |
|-------|-------|----------|
| cuisson des sondes acoustiques | **oui**, de fond | gros volume, aucune latence ; Radeon Rays en montre l'idée |
| rayons d'occlusion et de réverbération | **oui** si la scène de rayons du rendu (P10) est partagée ; sinon CPU groupé | un retard d'une frame est accepté |
| convolution très longue, queue de réponse | **oui** | tête sur CPU, queue sur GPU (méthode « tête et queue », vendeur) |
| banque modale massive, granulaire massif, HRTF de masse | **oui**, avec un bloc d'avance | tâches parallèles ; 1 M de modes en ~3 à 6 ms |
| mixage final, limiteur, sortie, décodage Opus | **non** | latence et régularité ; décodage séquentiel |
| rendu hors temps réel (cinéma) | **oui** | aucune contrainte de latence |

Le répartiteur CPU/GPU de DEC-173 voit donc ces tâches comme « version GPU déclarée » ; les résultats arrivent par la file de retour, **jamais**
relus dans la même frame ; la simulation qui doit être identique entre machines (rien de l'audio en principe) reste sur CPU.
Sur le plan du matériel : chemin à mémoire unifiée (copie nulle) et chemin à GPU séparé (copie, ~10 ms par 100 Mio) sont **tous deux écrits** (DEC-142, DEC-148).

### 2.14 Le son en multijoueur (DEC-136)

**Le fait.** L'audio est de la **présentation**, pas de l'autorité `[inférence]`. Les jeux à retour en arrière gardent, par canal, un état « désiré » et un état « réel » et n'agissent que
sur l'écart ; resimuler visuels et audio n'est sûr que parce que ce n'est pas de l'état de jeu `[source : billet « handling sounds during rollbacks », 2020 ; Edgegap sur MK X et Injustice 2 ;
secondaires]`. Aucune référence canonique trouvée.

**Recommandation `[inférence]`.**

1. Les sons partent d'**événements de présentation** datés au pas, avec une clé stable (entité, type, pas) : clé déjà jouée → rien ; clé disparue après correction → fondu court.
2. `frame.effects.late_max_ms` (100 ms) : au-delà, un son de rattrapage se lirait comme un second événement ; à **mesurer** en P6b (seuils §2.1).
3. L'audio n'a **aucun effet sur l'état de jeu**. L'ouïe des PNJ passe par des événements de bruit diffusés dans le graphe de zones (autorité, déterministe), jamais par le résultat du
   mixeur (T-IA-7).
4. Voix en réseau : canal dédié (P9b), Opus, spatialisation à l'arrivée sur la position prédite. Serveur dédié : pas de carte son, l'audio est un module absent ; les événements de bruit restent.

### 2.15 Le son pour le cinéma (P6e) et la production

Un rendu **hors temps réel** produit le son bloc par bloc, sans périphérique, plus ou moins vite que le temps réel, calé sur l'horloge image par image (DEC-181), avec export multipiste et code temporel.
Le **code temporel linéaire (LTC)** est un signal audio de 80 bits par image `[source : etude-usages-hors-jeu.md §4.4, lu]` : il se lit et se génère comme une piste. AES67 et SMPTE ST 2110-30
portent l'audio sur IP, synchronisés par PTP `[même source ; normes non relues]`. Export : WAV ou BWF multipiste ; IAMF comme conteneur immersif ouvert ; Atmos (ADM) sous licence
`[source : AOMedia ; Dolby non lu]`.

**Recommandation `[inférence]`.**

1. Le graphe n'a **aucune dépendance au périphérique** : entrée = source de blocs, sortie = récepteur (carte, fichier, réseau).
2. Le nombre d'échantillons par image n'est pas toujours entier : à 24000/1001 et 48 kHz il vaut exactement 2002 ; à 30000/1001 il vaut 1601,6, d'où une suite (1602, 1601, 1602, 1601, 1602 :
   8008 pour 5 images) qui évite toute dérive sur 24 h (calcul de ma part).
3. Le mixeur est **déterministe bit à bit** pour une même entrée, aléa semé par le pas ; la propagation y emploie plus de rayons.
4. Export multipiste par bus, métadonnées, LTC en piste.

---

## 3. Ce qui fera de nous les meilleurs

**La combinaison recommandée.** Un moteur à **trois étages**, chacun tenant son propre budget.

1. **Étage temps réel (rappel du périphérique).** Un graphe sans allocation, évalué par blocs, des voix pré-décodées, des bus, le mixage final et le
   limiteur ; commandes datées reçues par une file sans attente ; estampilles de l'horloge du périphérique ; aucune décision de jeu. Taille de bloc lue au
   démarrage, adaptée aux xruns.
2. **Étage de fond (fils auxiliaires, tâches du pool de fond).** Décodage, estimateur d'audibilité, lancer de rayons, mise à jour de la réverbération et de l'occlusion,
   génération des événements de bruit, appels GPU de fond. Tout ce qui tolère un bloc de retard.
3. **Étage d'autorité (monde du jeu).** Les événements de bruit (pour l'ouïe des PNJ) et les événements de présentation ; l'audio ne lit jamais l'état du jeu
   au hasard : il lit la **photo publiée par pas** (`frame.md`, publication par pas et interpolation) `[inférence]`.

**Pourquoi cela bat ce qui existe `[inférence]`.**

- Contre le moteur de comparaison (spec) : bloc non figé ; pas de rendu sur le pool du jeu ; zéro réveil inutile ; commandes datées au lieu d'ordres
  « au prochain bloc ».
- Contre kira et Firewheel : pas de dépendance MPL ; les mêmes idées de graphe, avec notre contrat temps réel prouvé par `rtsan` en test et un banc.
- Contre Steam Audio et Wwise : propagation **intégrée au moteur** (rayons partagés avec la physique et le rendu, graphe de zones commun avec l'IA) au lieu
  d'un plug-in fermé sur lui-même.
- Contre Project Acoustics (archivé) : un chemin de sondes cuites que nous maintenons.

**Paris à mesurer avant de choisir.** Rappel du périphérique contre fil séparé (latence contre xruns, par plateforme) ; ordre ambisonique 1, 2 ou 3 (écoute contre coût) ; justesse
et vitesse des décodeurs Opus jeunes ; FDN contre convolution partielle ; rayons sur GPU de fond (gain contre concurrence avec le rendu, que le guide de Steam Audio signale).

---

## 4. Ce que les designs déjà écrits doivent prévoir dès maintenant

| Design | Section | À prévoir `[inférence]` |
|--------|---------|--------------------------|
| `ordonnanceur.md` | §3.4, §3.11, §3.19 | une classe « temps réel » déclarée par `audio.md` (contrainte de temps, groupe de travail, classe de service Windows), sans worker de frame sur son cœur ; le dossier d'`unsafe` est à faire en P6b (`audio_thread_priority` est refusée, MPL-2.0 ; `thread-priority` à essayer) |
| `ordonnanceur.md` | §3.12 | une file sans attente un-à-un (`rtrb`, MIT ou Apache-2.0) offerte par le socle : réseau, audio et entrée en ont besoin |
| `frame.md` | §3.3, §3.12 | l'horloge audio comme source d'horloge extérieure ; la dérive entre horloge image et horloge audio se corrige sur le début des sons, jamais en rééchantillonnant en jeu (B-AUD-10) |
| `frame.md` | réglage `frame.effects.late_max_ms` | 100 ms est proche du seuil de détection (§2.1) : « à mesurer en P6b », plus un réglage du fondu de correction d'un son annulé |
| `core.md`, `commandes.md` | temps (DEC-181) | commande datée en échantillons et sur le temps de séquence ; durée de bloc en cadence rationnelle (§2.15) |
| `reglages.md` | types | réglages par plateforme (bloc de départ, bloc maximal, cible de sonie) ; unités décibels et échantillons |
| `ecs.md`, `scene.md` | composants, pistes | émetteur, auditeur, zone et matériau acoustiques en données, sans `Arc` ; une piste « son » est cible + propriété + courbe |

---

## 5. Où le reste se range dans le plan

Voir §7 : la liste, chantier par chantier, tient lieu de table de rangement.

---

## 6. Dix recommandations

1. **Écrire notre graphe audio sur la couche de périphériques `cpal` sans son option `realtime`.** Ni kira ni Firewheel : tous deux dépendent de
   `triple_buffer` (MPL-2.0). Reprendre leurs idées, pas leur code (§2.2).
2. **Remplacer l'échange de tampons par des files sans attente de petites structures copiables** (`rtrb`) dans les deux sens ; l'audio ne détruit jamais ce
   qu'il a reçu (§2.2).
3. **Rendre dans le rappel du périphérique ; tout le lourd dans des fils de fond avec tampon d'avance** ; taille de bloc lue au démarrage, adaptée aux
   sous-alimentations, jamais figée (§2.1). Le dossier d'`unsafe` de la priorité temps réel est écrit en P6b (§2.1).
4. **Dater chaque commande sonore** (échantillon exact, temps de séquence) ; l'horloge du périphérique est l'horloge de l'audio ; le jeu ne dit jamais « maintenant »
   (§2.8, §4).
5. **Opus pour tout** (musique, dialogue, voix réseau) ; décodeurs en Rust sûr, choisis par un banc de conformité et de débit ; `lewton` et `claxon` pour
   Vorbis et FLAC ; décodage hors du rappel (§2.3).
6. **Spatial hybride** : HRTF directe pour une trentaine de sources proches, ambisonique d'ordre 1 à 3 en champ commun avec rendu MagLS pour le reste, objets de la
   plateforme (Atmos, Sonic, Apple) par modules qui s'allument seuls ; HRTF sous licence ouverte, fichiers SOFA de l'utilisateur acceptés ; pas de personnalisation par
   photo avant avis sur les brevets (§2.4).
7. **Propagation en trois niveaux** : graphe de zones et portails partagé avec les PNJ ; occlusion et diffraction par rayons groupés ; réverbération FDN paramétrée par
   des rayons et des sondes cuites au cook ; cuisson sur GPU de fond ; ne pas reproduire le codage paramétrique de champ d'ondes (US 9,510,125, actif) avant avis (§2.5).
8. **Voix : audibilité estimée hors du rappel, trois niveaux de détail, bus de zone pour les foules, mélange SIMD des voix légères, coût à zéro pour le silence** (§2.6).
9. **Mixage en données de projet** : bus, instantanés, ducking, chaîne latérale, mesure de sonie intégrée, cibles par plateforme ; un éditeur de mixage et un auditeur qui dit
   pourquoi un son est inaudible (§2.7, §2.12).
10. **Un seul graphe pour le jeu et le cinéma** : le rendu hors temps réel image par image, déterministe, multipiste, avec LTC, sans périphérique ; GPU pour la cuisson, la
    convolution longue et le modal massif, **jamais** pour le mixage final (§2.13, §2.15).

---

## 7. Changements proposés, chantier par chantier (ils tiennent lieu de table de rangement)

- **P1 (en premier)** : classe de fil temps réel déclarée (§3.19 existant) ; file sans attente un-à-un au socle ; commande datée en échantillons ; horloge audio comme source extérieure,
  jamais de rééchantillonnage en jeu ; réglages audio par plateforme ; mesure de `frame.effects.late_max_ms` et fondu de correction.
- **P2** : le répartiteur prend les travaux audio à version GPU en fond ; chemins à mémoire unifiée et séparée écrits (DEC-173).
- **P3, P10** : scène de rayons partagée avec l'acoustique.
- **P4** : transcodage Opus au cook, segments audio dans le conteneur, sondes acoustiques cuites, paramètres modaux, matériaux acoustiques.
- **P5** : rayons groupés pour l'audio, événements de contact (force, matériau, vitesse), matériaux acoustiques liés aux matériaux physiques.
- **P6b** : `audio.md` complet ; bancs de latence, rappel, voix, allocations, décodeurs ; dossier d'`unsafe` de la priorité temps réel ; décision rappel contre fil séparé.
- **P6c** : zones sonores d'ambiance, vent, eau.
- **P6d** : graphe de zones partagé, événements de bruit, délai de réaction (T-IA-7).
- **P6e** : mode hors temps réel, suite de longueurs de bloc, export multipiste, LTC, IAMF.
- **P7** : jouer par événement nommé, jamais par fichier.
- **P8** : éditeur de mixage, auditeur, rayons visibles, sonie.
- **P8b** : `AudioWorklet` (bloc de 128), spatial Web, limites des fils partagés.
- **P9, P9b** : événements de présentation à clé stable ; voix Opus et suppression de bruit.
- **P9c** : LTC, horloge de studio, audio sur IP en module éteint `[non vérifié pour les normes]`.
- **P11** : audio minimal des configurateurs.

---

## 8. Bancs proposés (sur la machine de mesure, un seul à la fois)

Chaque banc publie sa machine, sa commande et son commit (règle « chiffre non reproductible »). **Aucun chiffre n'est donné ici.**

| Banc | Question | Mesure |
|------|----------|--------|
| **B-AUD-1** `bench/audio-latence` | retard de l'événement de jeu à l'échantillon remis au périphérique | boucle avec un microphone ou une sortie numérique rebouclée ; par taille de bloc ; médiane, 95e et maximum |
| **B-AUD-2** `prep-audio-rappel` | le rappel tient-il à 120 images par seconde sous charge ? | gigue du rappel, sous-alimentations, temps maximal d'un bloc ; avec la frame à pleine charge sur tous les cœurs ; `rtsan` et compteur d'allocations |
| **B-AUD-3** `prep-audio-voix` | coût par voix (directe, HRTF, ambisonique d'ordre 1, 2, 3) et nombre de voix à 50 % du budget du bloc | par processeur ; SIMD |
| **B-AUD-4** `prep-audio-virtuel` | coût d'une scène de 10 000 émetteurs dont 40 audibles | CPU du rappel et du fond |
| **B-AUD-5** `prep-audio-decodeurs` | `opus-decoder`, `opus-rs`, `ruopus`, `lewton`, `claxon` contre la référence en C | conformité (vecteurs RFC 8251), débit, mémoire, bloc le plus lent |
| **B-AUD-6** `prep-audio-propagation` | rayons par seconde et latence de l'occlusion ; FDN contre convolution en qualité (écoute ABX) et en coût | sur CPU et sur GPU de fond ; concurrence avec le rendu |
| **B-AUD-7** `prep-audio-gpu` | lancement de noyau, modal 1 M de modes, convolution longue tête-queue, HRTF de masse | médiane et 95e centile, avec attente active ou par sommeil, mémoire unifiée ou séparée |
| **B-AUD-8** `prep-audio-ordre-ambisonique` | ordre 1, 2, 3 + MagLS : qualité perçue contre coût | écoute à l'aveugle sur HRTF ouvertes ; hors machine |
| **B-AUD-9** `prep-audio-hors-temps-reel` | rendu cinéma : débit en multiples du temps réel et déterminisme bit à bit | sur 1 h de son, 1 000 pistes |
| **B-AUD-10** `prep-audio-horloge` | dérive de l'horloge audio contre l'horloge image sur 24 h ; suite de blocs à 24000/1001 | échantillons perdus ou en trop ; code temporel |
| **B-AUD-11** `prep-audio-appareils` | changement d'appareil en jeu (câble, Bluetooth) | durée de coupure, absence de claquement |
| **B-AUD-12** `prep-audio-repos` | « mode repos » : réveils par seconde et énergie, avec et sans bloc agrandi | sur portable, sous Windows partagé aussi |

---

## 9. Questions pour le mainteneur (la recommandation d'abord)

1. **Moteur de mixage : écrit chez nous, ou exception pour `triple_buffer` ?**
   *Recommandé : écrit chez nous sur `cpal` sans l'option `realtime`* (kira et Firewheel dépendent tous deux d'une crate MPL-2.0). Alternative : une exception nommée dans
   `deny.toml` pour une petite crate. Conséquence : plus de travail, mais aucune licence refusée et un contrat temps réel que nous prouvons.
2. **Spatial : modules d'objets de plateforme (Atmos, Sonic, Apple) par les API du système, sans SDK de Dolby ou DTS ?**
   *Recommandé : oui.* Le SDK fermé ne sert pas, l'API du système rend ces formats ; le moteur garde son propre rendu HRTF et ambisonique pour tous.
3. **Acoustique : rayons et sondes cuites maison, sans simulation d'ondes de style Triton ?**
   *Recommandé : oui, jusqu'à l'avis du conseil sur US 9,510,125 (actif jusqu'à 2034 d'après Google Patents).* Une bibliothèque C++ de Valve (Steam Audio, Apache-2.0)
   resterait un module **comparateur** éteint, hors du moteur livré, car « tout en Rust ».
4. **HRTF personnalisée par photo ou mesure ?**
   *Recommandé : non en première version* (brevets Dolby et autres) ; on offre des profils ouverts et l'import de fichiers SOFA. À revoir après avis.
5. **Données de HRTF sous licence de données avec attribution (CC BY 4.0) acceptées ?**
   *Recommandé : oui*, si leur licence est relue (HUTUBS ou SADIE II). La liste blanche de `deny.toml` ne vise que le code.
6. **Décodeurs Opus : accepter des crates à version 0.1.x après un banc de conformité, ou écrire le nôtre depuis la RFC 6716 ?**
   *Recommandé : banc d'abord (B-AUD-5), puis garder, corriger ou écrire ; jamais `symphonia`.*
7. **Sonie : cibles par défaut de la console et du portable (−24 et −18 LKFS) ?**
   *Recommandé : oui, en réglage par plateforme*, avec relecture du texte de Sony avant d'écrire le design (mes sources sont secondaires).
8. **Voix en réseau : module `voice` éteint par défaut, Opus et RNNoise (BSD-3) en base, annulation d'écho à choisir ?**
   *Recommandé : oui*, après relecture des données d'entraînement de RNNoise.
9. **Un outil de conception sonore propre au moteur, sans pont vers Wwise ni FMOD ?**
   *Recommandé : oui* : ces SDK ont des licences commerciales ; un pont resterait un module externe, non livré.
10. **Mode repos qui change la taille du bloc (économie d'énergie) ?**
    *Recommandé : oui, à mesurer* ; sous Windows, le moteur partagé peut refuser un changement de période.

---

## 10. Ce qui n'est pas vérifié

- **Documentation de Wwise et FMOD** (403, page vide) ; **page d'Apple** sur les groupes de travail et PHASE (titres seuls) : fonctions connues par résumés ou de mémoire.
- **Brevets** : aucune revendication lue ; dates et états de Google Patents (« supposition »). Aucune analyse de libre exploitation.
- **Steam Audio** : aucun chiffre de coût publié ; « plus de 100 fois » (bêta 15) ancien et de vendeur ; code ouvert dès la 4.5.2 vu dans un résumé.
- **Coût de la convolution HRTF** : aucun banc indépendant ; le conseil de 32 à 64 émetteurs est celui d'un auteur de crate.
- **Licences de données de HRTF** : ARI et IRCAM non trouvées ; « apache2.0 » de SADIE II vu sur la notice Zenodo seule.
- **Sonie** (ASWG-R001), **Bluetooth**, **seuils ITU-R BT.1359** : sources secondaires, textes non relus ; les seuils concernent la télévision.
- **Décodeurs Opus en Rust** : conformité annoncée par les auteurs ; `lewton` et `claxon` ne sont plus mis à jour.
- **`cpal` `realtime` → `audio_thread_priority`** : déduit du CHANGELOG ; **`thread-priority`** : couverture macOS, MMCSS et `rtkit` non établie.
- **Consoles, Android (Spatializer, MMAP), Web (fils partagés), casques OpenXR** : seules les informations publiques ou le guide lu sont cités.
- **AAC et MP3 (brevets)**, **audio sur IP**, **annulation d'écho**, **modèles de suppression de bruit**, **NVIDIA VRWorks Audio** (date, état) : non vérifiés.
- **Mesures GPU de Skare (DAFx24)** : deux machines, un plug-in de station audio ; elles ne valent pas pour d'autres matériels ni pour un moteur de jeu.
- **Aucune mesure de notre moteur** n'est donnée : tous les chiffres sont publiés.
