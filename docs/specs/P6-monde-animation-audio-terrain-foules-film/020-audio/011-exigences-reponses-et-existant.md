# Audio — 2. Exigences reprises, réponses aux questions, ce qui existe déjà, qui possède quoi, demandes aux autres designs
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

## 2. Exigences reprises des specs

Source : `001-etude-reference.md` §14. Chaque exigence renvoie à la section qui y répond.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` rappel sans verrou, sans allocation, sans journal, sans appel bloquant ; sous-alimentation comptée | spec §14 | partie 013, §3.11 : le rappel ne fait que lire deux anneaux, calculer et écrire ; la sous-alimentation se compte dans un compteur atomique relu par le planificateur ; essais `render_callback_allocates_nothing`, `render_callback_takes_no_lock`, `render_callback_never_logs` |
| `EX-2` budget de latence chiffré par composant, banc, lecture à l'exécution | spec §14 | partie 012, §3.6 (table du budget) ; `audio.latency.get` ; B-AUD-1 |
| `EX-3` taille de bloc et nombre de blocs réglables et honorés sur macOS | spec §14 | partie 012, §3.7 : période demandée au périphérique, relue, refus dit ; **aucune file de blocs** entre le rendu et le périphérique (le rendu est dans le rappel) ; le compromis latence contre marge est la période adaptée aux sous-alimentations |
| `EX-4` commandes sans allocation ni verrou, appliquées au prochain bloc | spec §14 | partie 013, §3.12 : anneau `SpscRing` ; une commande datée « au plus tôt » part dans la période suivante, une commande datée part à son échantillon |
| `EX-5` le rendu n'attend aucune tâche du jeu | spec §14 | partie 013, §3.11 ; essai `render_waits_on_nothing` |
| `EX-6` le décodage ne bloque jamais le rendu ; retard = silence local signalé | spec §14 | partie 015, §3.39 ; événement `audio.voice_starved` ; essai `late_decode_silences_one_voice` |
| `EX-7` zéro allocation sur le rendu et les commandes, prouvé | spec §14 | §6 de la tête ; essais d'allocation ; `rtsan` en option de test |
| `EX-8` coût nul quand rien ne joue | spec §14 | partie 012, §3.8 (repos) ; B-AUD-12 |
| `EX-9` décisions déterministes et stables, journal de décision | spec §14 | partie 013, §3.16 à §3.21 ; `audio.decision.journal` |
| `EX-10` tout son virtualisable ou rejeté par règle, avec motif | spec §14 | partie 013, §3.18 et §3.19 |
| `EX-11` occlusion hors des fils du rendu et du jeu, résultat versionné, échecs visibles | spec §14 | partie 014, §3.31 : service de propagation, résultats versionnés, `audio.propagation.status` |
| `EX-12` changement de périphérique, de canaux, de taux sans perte du mix | spec §14 | partie 012, §3.7 ; B-AUD-11 |
| `EX-13` pause du jeu et pause audio distinctes ; interface indépendante | spec §14 | partie 013, §3.13 (attribut « suit le temps du jeu » par bus) ; `audio.pause` |
| `EX-14` diffusion asynchrone, avance bornée et mesurable, mémoire bornée | spec §14 | client « sons » de 017 (§3.31) ; avance `stream.sound.ahead_ms` ; partie 015, §3.40 |
| `EX-15` aucune dépendance au cycle de vie des assets du jeu | spec §14 | partie 015, §3.37 : le mélangeur possède ses échantillons par une poignée de résidence ; le planificateur tait la voix avant la libération |
| `EX-16` volumes et bus modifiables en direct sans clic, lisibles | spec §14 | partie 013, §3.13 : rampes de gain à l'échantillon ; `audio.bus.set`, `audio.bus.get` |
| `EX-17` toute action est une commande ; l'état est interrogeable | spec §14 | partie 016, §9 |
| `EX-18` plusieurs écouteurs ; réverbération par écouteur ; choix documenté | spec §14 | partie 014, §3.23 et §3.33 ; DEC-297 |
| `EX-19` Doppler de toute source spatialisée, vitesse du son réglable, lissage, sauts ignorés, réglable par catégorie | spec §14 | partie 014, §3.27 et §3.28 ; DEC-333 Q-14 |
| `EX-20` admission atomique ; délais sur l'horloge du jeu ; règles jugées avant la création | spec §14 | partie 013, §3.18 |
| `EX-21` horloges quantifiées sans verrou, précises à l'échantillon, état lisible sans verrou | spec §14 | partie 015, §3.46 |
| `EX-22` sources générées comptées au budget ; une source muette le signale | spec §14 | partie 015, §3.45 ; partie 013, §3.20 |
| `EX-23` binaural de base sous licence permissive ; point d'extension de champ sonore ; ordre ambisonique en réglage | spec §14 | partie 014, §3.26 ; DEC-297 |
| `EX-24` rendu hors temps réel, même chaîne, déterministe, à pas fixe | spec §14 | partie 015, §3.48 ; DEC-333 Q-12 |
| `EX-25` décodeurs sous licences admises ; résident ou diffusé par asset avec budget ; échantillons bruts dans la même chaîne | spec §14 | partie 015, §3.37 à §3.42 ; Q-5 ci-dessous |
| `EX-26` taux et canaux lus sur macOS ; multicanal possible | spec §14 | partie 012, §3.7 ; partie 014, §3.26 |
| `EX-27` taux et canaux réels lus et suivis partout | spec §14 (2026-12-18) | partie 012, §3.7 ; DEC-333 Q-23 |
| `EX-28` rééchantillonnage filtré contre le repliement ; qualité en réglage mesuré | spec §14 (2026-12-18) | partie 013, §3.14 (interpolateur des voix) ; partie 015, §3.41 (cuisson) ; B-AUD-17 |
| `EX-29` limitation douce sur le total ; marge de plateforme sans baisser les sources | spec §14 (2026-12-18) | partie 013, §3.13 ; DEC-333 Q-22 ; B-AUD-18 |
| `EX-30` défauts spatiaux plausibles sans profil ; loi physique | spec §14 (2026-12-18) | partie 014, §3.24 à §3.26 ; DEC-333 Q-20, Q-21 |
| `EX-31` vitesse depuis la création, sauts ignorés, hauteur bornée par réglage | spec §14 (2026-12-18) | partie 014, §3.27 ; DEC-333 Q-24 |
| `EX-32` fondus de zones sur l'horloge du jeu ; réverbération par écouteur en mélange par joueur | spec §14 (2026-12-18) | partie 014, §3.29 et §3.33 |
| `EX-33` départ quantifié à l'échantillon ; préparation à l'avance en réglage par horloge | spec §14 (2026-12-18) | partie 015, §3.46 |

### Réponses aux questions

Les réponses du mainteneur s'appliquent à la lettre (DEC-185, DEC-186, DEC-187, DEC-297, DEC-329 Q-23,
DEC-333, DEC-337). Les questions techniques ont leur défaut écrit ici et leur banc (DEC-223).

| Question | Réponse | Où |
|----------|---------|----|
| `Q-1` rendu dans le rappel ou fil séparé | **dans le rappel** (DEC-185) ; tout le lourd en fond. B-AUD-2 vérifie qu'il tient ; il ne rouvre pas le choix | partie 012, §3.4 |
| `Q-2` taille de bloc par défaut ; bloc variable | la période est une **règle lue au matériel** (DEC-105) : la plus petite période que le périphérique offre au-dessus de `audio.device.min_period_frames` ; elle grandit d'un pas à chaque sous-alimentation et redescend après une durée stable ; le rendu interne suit la période demandée par le rappel, quelle qu'elle soit ; mode repos qui l'agrandit (DEC-187) | partie 012, §3.7 et §3.8 |
| `Q-3` lire l'état de lecture sans verrou ni retard d'une image | le planificateur publie un **tableau d'état par son** (`SoundStateView`) à chaque cycle (période du périphérique), dans deux copies échangées par un numéro atomique ; le jeu le lit à tout moment, avec l'âge de la lecture ; fin de son et départ raté sont aussi des événements | partie 013, §3.21 ; partie 016, §4 |
| `Q-4` propriétaire de l'occlusion, cadence, interpolation | le **service de propagation** du module audio ; cadence par émetteur selon son audibilité (de chaque pas à 200 ms) ; filtres à 3 bandes interpolés linéairement sur l'intervalle de mise à jour, résultats retardés d'un intervalle pour être interpolés vers une valeur connue | partie 014, §3.31 |
| `Q-5` sons courts décodés une fois ou à chaque lecture ; seuil | **tranchée par la preuve** ci-dessous : décodés une fois, sous un budget, trois formes de lecture | ci-dessous ; partie 015, §3.37 |
| `Q-6` graphe de bus statique ou dynamique ; qui coupe les branches muettes | données de projet (DEC-186) compilées hors du rappel en un programme plat ; modifiable en jeu par **un programme neuf échangé** au début d'une période, avec fondu des branches qui changent ; une branche se coupe dans le rappel quand son silence est **mesuré** (entrées muettes et queue des effets finie) | partie 013, §3.10 et §3.13 |
| `Q-7` spatialisation par défaut | binaural intégré (DEC-297) pour le casque, puissance constante et VBAP pour les haut-parleurs ; élévation comprise ; ambisonique en option (DEC-297) ; objets du système (DEC-187) | partie 014, §3.26 |
| `Q-8` place des décisions de voix | **avant le rendu**, dans le planificateur, jamais dans le rappel ; le rappel exécute | partie 013, §3.16 |
| `Q-9` dégradation en surcharge | DEC-333 : couper d'abord les voix les moins audibles, puis baisser la qualité des filtres ; ensuite seulement les effets facultatifs ; hystérésis | partie 013, §3.20 |
| `Q-10` précision de départ ; API de quantification | l'échantillon (DEC-185) ; date `AudioSample` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et « à la prochaine limite » d'une horloge musicale | partie 015, §3.46 ; partie 016, §4 |
| `Q-11` mesurer la latence de bout en bout | deux mesures : (1) marqueurs du moteur (instant de l'événement, échantillon visé, instant de lecture donné par le périphérique) publiés en centiles ; (2) boucle physique de la sortie vers une entrée, détection d'un clic, pour le banc ; même protocole sur Unreal | partie 017, §12 (B-AUD-1) |
| `Q-12` rendu hors temps réel | même chaîne, déterministe, à pas fixe (DEC-333) | partie 015, §3.48 |
| `Q-13` écran partagé : un mix par écouteur ou commun ; réverbération | le jeu choisit (DEC-297) : `PerPlayer` (chaque son rendu pour chaque écouteur qui l'entend, réverbération par écouteur) ou `Shared` (chaque son pour l'écouteur le plus proche, une réverbération par groupe) | partie 014, §3.23 |
| `Q-14` Doppler par défaut, vitesse du son, lissage, borne | DEC-333 : actif sur toute source qui bouge ; vitesse du son réglable (défaut : calculée de la température, 343,4 m/s à 20 °C) ; lissage par interpolation linéaire du retard ; hauteur bornée par réglage | partie 014, §3.27 |
| `Q-15` propriétaire de l'horloge quantifiée ; précision | le rappel (DEC-185) ; l'échantillon | partie 015, §3.46 |
| `Q-16` spatialisation par défaut ; part des greffons | voir Q-7 ; un point d'extension « champ sonore » reçoit un bus en ambisonique et rend vers la sortie ; aucun greffon tiers dans le jeu livré | partie 014, §3.26 |
| `Q-17` format du graphe sonore procédural ; budget | données compilées vers notre programme de nœuds DSP ; chaque source générée déclare son coût mesuré et compte au budget des voix ; mémoire réservée à la compilation | partie 015, §3.45 |
| `Q-18` passerelle vers un moteur externe | aucune (DEC-186) | — |
| `Q-19` formats, décodeurs, licences, politique résident ou diffusé | Opus seul à l'exécution, PCM pour les très courts ; import WAV, FLAC, Vorbis, Opus recodés à la cuisson ; décodeur Rust sûr choisi par banc (DEC-187) ; politique : Q-5 | partie 015, §3.41 |
| `Q-20` loi de distance par défaut | inverse de la distance (DEC-333) ; distance de référence par son (défaut 1 m) ; aucune coupure nette : un son trop faible devient virtuel | partie 014, §3.24 |
| `Q-21` panoramique par défaut | puissance constante (DEC-333) | partie 014, §3.26 |
| `Q-22` limiteur ; place de la marge | limiteur doux à anticipation (DEC-333) ; marge sur le total seulement | partie 013, §3.13 |
| `Q-23` taux fixe ou taux du périphérique ; qualité | taux du périphérique, lu au démarrage et à chaque changement (DEC-333) ; voix : sinc polyphasé ; fichiers : FFT synchrone à la cuisson et au changement de taux | partie 012, §3.7 ; partie 013, §3.14 |
| `Q-24` vitesse d'une source : sauts, première mise à jour, propriétaire | calculée par l'audio depuis les positions publiées, sauts ignorés (DEC-333) ; la première vitesse est nulle, à la position de création | partie 014, §3.27 |

**Questions des études (`009-…` §27).** Elles sont tranchées par DEC-337 : FDN réglé par des paramètres,
jamais une somme pondérée de filtres fixes ; curseur de réalisme par catégorie, défaut physique ; rayons sur
la scène du rendu, repli sur le processeur ; IAMF en module éteint, WAV et BW64 toujours. Ce design les
applique en parties 014 et 015.

### Q-5 : sons courts décodés une fois, avec la preuve

**Le choix.** Un son court est **décodé une fois**, au chargement, en échantillons gardés en mémoire
(forme « décodé »). Un son moyen reste **compressé en mémoire** et se décode en fond à la lecture, avec une
**tête décodée** gardée pour partir sans attente (forme « compressé »). Un son long est **diffusé** par
morceaux (forme « diffusé », 017). La forme se décide à la cuisson par une règle sur la durée et se corrige
à l'exécution par un budget : un son décodé redescend en compressé quand le budget manque, le moins
récemment déclenché d'abord.

**Les preuves.**

| Preuve | Source, date | Ce qu'elle montre |
|--------|--------------|-------------------|
| 64 voix, 48 kHz stéréo, bloc de 1 024 : « DSP with Vorbis » 6,88 %, FADPCM 3,10 %, PCM 1,59 % **du processeur pour le DSP** | FMOD Engine 2.04.01 (manuel du 2026-12-10), « Platform Details, Windows », texte vu dans un résultat de recherche le 2026-12-18, page non ouverte directement ; source secondaire : VoxBooster, d'après le manuel 2.03 ; Intel i7 860 | le décodage coûte **3,3 fois** le reste d'une voix (Vorbis) ; une voix en PCM coûte 4,3 fois moins |
| Décodage Opus CELT stéréo 128 kb/s : 532 fois le temps réel en Rust (`opus-pure`), 615 pour libopus 1.6.1 | README de `opus-pure` 0.2.6 (2026-11-30), lu le 2026-12-18, Apple M1 Pro | une voix Opus stéréo coûte environ 5,0 µs par période de 128 trames (2,67 ms ÷ 532) ; 64 voix : 0,32 ms, **12 % de la période**, avant tout mixage (calcul de ce design, à mesurer : B-AUD-19) |
| « Decompress On Load : utilisez-la pour les petits sons compressés, pour éviter le coût du décodage pendant le jeu » ; mémoire ×10 pour Vorbis, ×3,5 pour ADPCM | Unity 7000.0, « Audio Clip Import Settings reference », mise à jour d'octobre 2026, lue le 2026-12-18 | la pratique publiée du marché est la même ; la limite est la mémoire |
| Une recherche dans un flux Opus doit décoder et jeter **au moins 80 ms** avant le point visé | RFC 7845 §4.6 (avril 2016), lue le 2026-12-18 | reprendre un son compressé virtualisé, ou partir au milieu, coûte 80 ms de décodage de plus ; un son décodé part à tout échantillon sans coût |
| Unreal décode à chaque lecture tout son compressé, sans cache PCM, avec une copie et une conversion par bloc même pour les sons bruts | spec, `AUD-F7`, §7 | c'est la référence à battre |

**Le seuil.** La règle de cuisson met en forme « décodé » un son dont la taille décodée tient sous
`audio.resident.max_decoded_kib` (défaut **512 Kio** : 5,46 s en mono, 2,73 s en stéréo, à 48 kHz en
entiers de 16 bits), en forme « diffusé » un son de plus de `audio.stream.min_seconds` (défaut **20 s**),
en forme « compressé » le reste. Un asset peut forcer sa forme (EX-25). Les deux défauts sont **à mesurer**
par `bench/audio-formes` (partie 017) : coût de la période, mémoire et temps de chargement sur un jeu de
sons réel ; ils viennent d'ici, non d'une mesure.

**Le format décodé.** Entiers signés de 16 bits par défaut (`audio.resident.sample_format = i16`) : moitié
de la mémoire des flottants, 96 dB de dynamique ; la conversion en flottants se fait dans le noyau de
lecture SIMD. **DEC-347 tranche : entiers de 16 bits.** `f32` reste un réglage de projet, non le défaut.

**Ce que cela gagne contre Unreal.** Aucune voix courte ne décode dans la boucle ; une voix virtuelle
revient à l'échantillon près sans pré-roulement ; le départ ne dépend d'aucune préparation par image (contre
`CL-3`). Coût : la mémoire du budget, dite et réglée.

### Réponses aux cas limites de la spec (`CL-1` à `CL-24`)

| Cas limite | Réponse | Où |
|------------|---------|----|
| `CL-1` sous-alimentation, journal depuis le rappel | compteur atomique, aucun journal dans le rappel ; le planificateur journalise et émet `audio.underrun` ; une sous-alimentation fait grandir la période | partie 012, §3.7 ; partie 013, §3.11 |
| `CL-2` commandes qui s'empilent sans borne | anneau borné ; plein, le planificateur garde ses commandes et le dit ; aucune « réparation » par échange d'appareil | partie 013, §3.12 |
| `CL-3` son court qui démarre tard, testé une fois par image | aucun test par image : un son n'est admis que prêt ; un son décodé ou à tête décodée part à son échantillon ; un son qui n'est pas chargé est refusé avec le motif `NotReady` | partie 015, §3.37 |
| `CL-4` départ au bloc | départ à l'échantillon | partie 013, §3.11 et §3.12 |
| `CL-5` un rayon synchrone par son | rayons groupés, hors des fils du jeu et du rendu, versionnés | partie 014, §3.31 |
| `CL-6` réverbération globale | FDN par écouteur | partie 014, §3.33 |
| `CL-7` macOS : changement d'appareil absent, tampon du système modifié | changement suivi ; aucune période du système modifiée | partie 012, §3.7 |
| `CL-8` taille de bloc ignorée | période demandée, relue, refus dit | partie 012, §3.7 |
| `CL-9` taux jamais lu | taux lu et suivi | partie 012, §3.7 |
| `CL-10` boucles seules virtualisées | tout son | partie 013, §3.19 |
| `CL-11` coupure nette en pénurie | réserve de fondus | partie 013, §3.14 |
| `CL-12` tri instable | ordre stable par clé | partie 013, §3.22 |
| `CL-13` pause et sons d'interface | attribut par bus ; la position d'un son virtuel se calcule avec la pause de son bus | partie 013, §3.13 et §3.19 |
| `CL-14` ramasse-miettes | aucun : poignées, fondu avant libération | partie 015, §3.37 |
| `CL-15` famine de flux, cache plein | morceaux demandés en avance ; famine d'une voix comptée ; le budget du cache vient de 017 | partie 015, §3.40 |
| `CL-16` seuil de commande binaire | aucun seuil lié au remplissage ; les paramètres partent seulement quand une époque change | partie 013, §3.15 |
| `CL-17` Doppler d'une source téléportée, départ depuis l'origine | vitesse nulle à la création ; saut en fondu | partie 014, §3.27 |
| `CL-18` plusieurs écouteurs | deux modes au choix du jeu | partie 014, §3.23 |
| `CL-19` éviction après la création | admission jugée avant la création | partie 013, §3.18 |
| `CL-20` redéclenchement sur l'horloge du système | horloge du jeu | partie 013, §3.17 |
| `CL-21` source générée muette | silence déclaré défaut après `audio.graph.silent_ms` ; voix libérée | partie 015, §3.45 |
| `CL-22` précache par défaut | trois formes par règle et budget | partie 015, §3.37 |
| `CL-23` macOS : changement et taux | voir `CL-7` et `CL-9` ; B-AUD-11 vérifie le suivi de l'appareil par défaut | partie 012, §3.7 |
| `CL-24` priorité du fil de rendu sous macOS | le rendu est dans le rappel, fil temps réel du système et membre du groupe de travail | partie 012, §3.5 |

### Ce qu'Unreal fait bien : la barre à dépasser (spec §13)

| Ce qu'Unreal fait bien | Ce que ce design en fait | Comment il le dépasse |
|------------------------|--------------------------|-----------------------|
| rappel qui ne calcule rien, sous-alimentation traitée proprement | le rappel calcule, mais sans verrou ni attente ; la sous-alimentation se compte et adapte la période | une période de latence en moins ; aucune file de blocs |
| fondus globaux d'entrée et de sortie, fondus d'arrêt de voix (`INV-6`) | fondus d'ouverture, de fermeture, de changement d'appareil, d'arrêt, d'éviction, de programme | aucun cas de coupure nette, même en pénurie |
| gestion des voix riche (priorité pondérée, concurrence, ducking, redéclenchement) | une note d'admission unique, avant la création, préréglages nommés | atomique, sans travail perdu |
| virtualisation des boucles, trois modes de reprise | tout son ; reprise à la position, calculée | aucun son perdu ; coût d'une entrée |
| planificateur de graphe qui casse les cycles | programme compilé qui **refuse** un cycle à la compilation | aucun cycle cassé en silence |
| sous-mix avec effets, analyse, enregistrement | bus compilés, mètres à l'abonnement, sonie BS.1770-5, export des bus | coût nul sans lecteur |
| catégories et mixes | catégories (curseurs de réalisme, Doppler), instantanés empilés | ducking par bandes |
| flux avec anticipation, premier morceau retenu | client « sons » de 017, premier morceau dans le paquet par défaut (DEC-329) | famine d'une voix seule |
| outillage (traces, solo, muet, analyse, diagnostic de blocage) | commandes `audio.*`, auditeur, journal de décision | tout par commande, cause dite |
| horloges quantifiées à l'échantillon, préparation 40 ms | horloges dans le rappel, sans verrou ; préparation réglée par horloge | aucun verrou ; avance calculée de la forme du son |
| sources générées avec coût relatif | graphe compilé, coût mesuré au budget | aucune source muette en silence |
| extensions de spatialisation, champs sonores | binaural intégré, ambisonique en module, point d'extension en Rust | aucun greffon tiers nécessaire |
| rendu hors temps réel réutilisant le mélangeur | même chaîne, pilotée par l'image, 32 bits | précision de film |
| fondus d'intérieur et d'extérieur par écouteur | zones par écouteur, sur l'horloge du jeu | suivent la pause |
| marge de niveau par plateforme | marge sur le total seulement | plein niveau à peu de voix |
| lecteur par format, décodage résident ou en flux | trois formes par règle et budget | un seul codec |

### Valeurs par défaut d'Unreal et les nôtres (spec §16)

| Réglage | Unreal (spec) | Nous | Provenance du nôtre |
|---------|---------------|------|---------------------|
| voix jouées en même temps | 32 + 8 en arrêt | budget en temps (`audio.render.budget_fraction` 0,5), au plus 256 complètes | règle mesurée (B-AUD-3) |
| fondu d'arrêt d'une voix | 512 échantillons | 240 trames (5 ms à 48 kHz) | à mesurer à l'écoute |
| taux du mélangeur | 48 000 Hz | celui du périphérique | DEC-333 |
| bloc de rendu, macOS | 1 024, non réglable | période lue, 128 trames au plus bas | règle (DEC-105) |
| blocs en file de sortie | 2 | aucun : rendu dans le rappel | DEC-185 |
| tampon matériel | 256 imposé au système | aucune modification du système | `CL-7` |
| fil audio | chaîne de tâches, inactive dans l'éditeur | fil de planification partout, éditeur compris | D2 |
| marge de plateforme | −6 dB sur chaque source | 0 dB sur le total | DEC-333 |
| format de compression | Bink Audio ; macOS Vorbis | Opus partout | T-AUD-5, DEC-187 |
| cache de flux | 64 Mio, blocs de 4 800 trames | budget `Cpu` de 017 ; morceaux de 018 | 017, 018 |
| hauteur | 0,4 à 2,0 | 1/4 à 4 | à mesurer (B-AUD-17) |
| concurrence sans réglage | 16 sons, « plus loin puis plus ancien » | aucune limite par défaut ; le budget décide | règle |
| atténuation | sphère de 4 m, linéaire sur 36 m | inverse de la distance, référence 1 m, sans coupure | DEC-333 |
| panoramique | linéaire, mono à −6 dB | puissance constante, mono à −3 dB | DEC-333 |
| absorption de l'air | éteinte | active, ISO 9613-1 | EX-30 |
| occlusion | éteinte ; 0,1 s | active ; un pas à 200 ms selon l'audibilité | EX-11, DEC-337 |
| envoi de réverbération | linéaire, 0,3 à 0,95 | énergie diffuse physique, curseur | DEC-337 |
| fondus de zones | 0,5 s sur l'horloge du système | réglés par zone, horloge du jeu | EX-32 |
| virtualisation | boucles, réévaluation de 0,1 à 3 s | tout son, réévaluation à la cadence de l'émetteur | EX-10 |
| sous-mix muet | désactivé après 0,1 s | silence mesuré, queue déclarée | Q-6 |
| départ quantifié : préparation | 40 ms | réglée par horloge, calculée | EX-33 |
| graphe procédural | 100 blocs par seconde | la période du périphérique | même chaîne |
| hors temps réel | blocs de 256 trames, 16 bits | longueurs de l'image, 32 bits flottants | DEC-333 |
| Doppler | 330 m/s, lissage éteint, dans un nœud | calculé de la température, retard interpolé, toute source | DEC-333 |

### Actions pilotables de la spec (§16) et nos commandes

| Action ou état chez Unreal | Canal chez Unreal | Notre commande |
|----------------------------|-------------------|----------------|
| couper le son, volume principal | console, hors version finale pour le muet | `audio.bus.set` (bus principal), toutes versions |
| taille de bloc, tampons, nombre de voix | ligne de commande, partiel | `audio.device.reopen`, réglages `audio.device.*`, `audio.voices.*` |
| fil audio, priorité | configuration, console | `audio.status` (classe posée) ; réglages `audio.thread.*` |
| jouer un son | script, deux commandes de triche | `audio.event.play` |
| arrêter, tout arrêter | partiel | `audio.sound.stop`, `audio.stop_all` |
| pause | état du moteur | `audio.pause`, `audio.resume` |
| mix de catégories | script seulement | `audio.snapshot.push`, `audio.snapshot.pop` |
| lister sons, voix, virtuels | partiel, éditeur graphique | `audio.voice.list`, `audio.voice.why` |
| mesures de rendu | console, traces | `audio.status`, `audio.latency.get` |
| solo, muet | hors version finale | `audio.bus.set` (`solo`, `mute`) |
| occlusion, virtualisation, cache : réglages de diagnostic | console | réglages `audio.propagation.*`, `audio.voice.*`, `audio.resident.*` |
| loudness et crête | console, outil | `audio.loudness.get`, `audio.bus.meter.subscribe` |
| choix du périphérique | éditeur, inutilisable sous macOS | `audio.device.list`, `audio.device.select` |
| fin de son, enveloppe, temps de lecture | délégués de script | événements `audio.sound_ended` ; `audio.sound.get` |
| latence de bout en bout | aucune | `audio.latency.get` |
| écouteur | code seulement | `audio.listener.list`, `audio.listener.mode.set` |
| Doppler | éditeur, nœud | réglages `audio.doppler.*` par catégorie |
| règle de concurrence | éditeur, asset | `audio.concurrency.list`, `audio.concurrency.set` |
| horloges quantifiées | script, code | `audio.music.*` |
| rendu hors temps réel | ligne de commande et code | `audio.render.offline` |
| spatialisation, champ sonore, ordre | éditeur, ligne de commande | `audio.hrtf.*`, réglage `audio.spatial.ambisonic_order` |
| format de compression d'une onde | éditeur | réglages de cuisson `audio.cook.*` par asset |
| passerelle externe | script, code, éditeur | aucune (DEC-186) |
| capture du micro | script, code | hors de ce design (module `voice`, P9) |

### Points restés ouverts dans la spec (§15) et leur suite

| Point ouvert de la spec | Ce que ce design en fait |
|-------------------------|--------------------------|
| conversion de format de champ sonore, coût d'un décodeur ambisonique ou binaural | mesuré par B-AUD-3 et B-AUD-8 ; le module ambisonique est éteint par défaut tant que le coût n'est pas publié |
| qualité de la conversion de taux du système, suivi de l'appareil par défaut | sans objet : nous ne laissons pas le système convertir (taux du périphérique, DEC-333) ; le suivi se vérifie par B-AUD-11 |
| contenu de la chaîne principale par défaut chez Unreal (limiteur, réverbération de départ) | sans effet sur notre choix : notre chaîne a toujours un limiteur ; `bench/cmp-audio-latence` relève la chaîne d'Unreal au réglage du banc |
| chiffres de latence d'Unreal dérivés des constantes, non mesurés | B-AUD-1 et `bench/cmp-audio-latence` les mesurent par le même protocole |
| panoramique et montée mono d'Unreal déduits du code | sans effet : DEC-333 fixe les nôtres |
| graphes sonores anciens, capture du micro, mobile | non repris ; capture au module `voice` (P9) ; mobile conçu par la table des chemins |
| nœuds du graphe procédural un à un | sans objet : nos familles de nœuds sont les nôtres (partie 015, §3.45) |

## Ce qui existe déjà et que ce design réutilise

Recherche faite le 2026-12-18 dans `crates/` (`grep` sur `audio`, `spsc`, `RealtimeAudio`, `Peripheral`,
`Rate`, `RationalTime`, `Timecode`, `TimeBase`) et dans les designs voisins. **Rien n'est réécrit.**

| Ce qui existe | Où | Ce que ce design en fait |
|---------------|----|--------------------------|
| `SpscRing`, `SpscConsumer` : anneau un producteur, un consommateur, sans attente, sans allocation après création, sur `rtrb` | `crates/t3dd_collections/src/spsc.rs` (essais `spsc_sound.rs`, `no_allocation.rs`) | anneau des commandes et anneau des retours ; anneaux d'échantillons du décodage d'avance |
| `BoundedQueue` : file bornée à plusieurs producteurs | `crates/t3dd_collections` (`core.md` §3.4) | prise des événements du jeu vers le planificateur |
| `RawHandle` et `define_handle!` : poignée générationnelle de 8 octets, texte stable | `crates/t3dd_base/src/handle.rs` | `SoundHandle` est fait par `define_handle!` ; `VoiceSlot` n'est qu'un codage compact (16 + 16 bits) d'un `RawHandle` de la réserve des voix, vérifié contre lui |
| `DateTarget` (`Tick`, `SequenceTime`, `AudioSample`, `Timecode`) | `crates/t3dd_command/src/play.rs` | la date d'un son ; ce design n'ajoute que `NextMusicBoundary` (limite musicale) |
| `PresentationKey { source, kind, tick, rank }` des événements `#[event(presentation)]` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5 (`004-…/010-…`), `011-api-publique.md` | clé de dédoublonnage et graine d'aléa d'un son ; aucune clé à nous |
| `ThreadStopwatch` : chronomètre d'un fil, une lecture du compteur, sans appel au système | `crates/t3dd_base/src/time.rs` | temps de rendu de chaque période, mesuré dans le rappel |
| `QueryBatch`, `HitColumns`, `ContactHit`, table des matériaux `u16` | spec brouillon `027-physique` (`013-…`, `014-…`, `017-…`) | rayons sur le processeur, sons d'impact, identifiant de matériau acoustique |
| `AnimEventRecord`, `AnimContactRecord` | spec brouillon `019-animation` (`012-…`, `018-…`) | sons de pas, avec le matériau du sol |
| `ThreadClass::RealtimeAudio`, refusée partout en P1 et dite | `crates/t3dd_topology/src/class.rs` ; `ordonnanceur.md` §3.23 point 7 | posée par ce module sur le fil du rappel (§3.5 de la partie 012) |
| `DedicatedRole::Peripheral { clock }` et ses classes réglées | `crates/t3dd_tasks` ; `ordonnanceur.md` §3.23 point 6 | rôle du fil du rappel attaché, du fil de planification, du fil du périphérique |
| cœur gardé du son (`CoreOccupancy::DuringFrame`), aucun worker de frame sur ce cœur | `ordonnanceur.md` §3.24 point 2, essai `audio_core_kept_free_of_frame_workers` | rien à ajouter : le fil du rappel le déclare |
| `Rate`, `RationalTime`, `Rounding`, `Timecode`, `TimecodeFormat`, `Nanos` | `crates/t3dd_base/src/rate.rs`, `time.rs`, `timecode.rs` | horloge audio en `RationalTime` à la cadence du périphérique ; longueurs de bloc du film en cadence rationnelle |
| date `AudioSample { clock, at }`, trait `TimeBase`, refus `command.sample_rate_mismatch` | `commandes.md` §3.16 (`008-commandes-…`) | le module inscrit son horloge comme `TimeBase` ; ses commandes de jeu se datent ainsi |
| « jouer par événement nommé, jamais par chemin » ; domaine `audio` réservé | `commandes.md` §3.16 et §9.3 | toutes les commandes `audio.*` ; `audio.event.play` prend un nom d'événement |
| `ExternalClockSource`, mode `external`, correction de dérive au départ des sons | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 3 | l'horloge du son peut diriger la boucle (jeu de rythme) ; sinon le module corrige la dérive au départ |
| étages de sortie `PublishTarget::Output(nom)` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (A7.4) | étage « audio » : publication par pas des émetteurs, écouteurs, zones et événements |
| mode `lockstep`, extraction à un instant | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 points 2 et 4 | rendu hors temps réel à pas fixe |
| `frame.effects.late_max_ms` (100 ms), option `rollback` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 11 | seuil d'un son de rattrapage ; fondu d'un son annulé ; à mesurer ici (B-AUD-22) |
| `RuntimeKind`, `ResidencyClient`, budget `Cpu`, client « sons », `stream.sound.*` | `017-…` parties 009, 012 (§3.31), 014 | le type d'asset « son » remplit `RuntimeKind` ; le client « sons » remplit `ResidencyClient` |
| premier morceau d'un son dans le paquet (DEC-329), contrat par type, morceaux bornés (EX-35) | `018-…` sommaire (AST-F24) ; spec 018 EX-35 | la cuisson des sons écrit ces morceaux par le contrat |
| `AssetHandle`, table des résidents | `t3dd_asset` (018), `t3dd_streaming` (017), DEC-338 | une voix tient une poignée, jamais un pointeur |
| scène de rayons partagée (même format de paquet, mêmes instances) | `014-rendu-de-la-scene/` §3.21 | rayons du son sur la carte |
| allocateur qui compte, `allocation-counter` | `Cargo.toml` (clé de test), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | essais d'allocation du rappel et du planificateur |
| `wide` (SIMD portable) | `Cargo.toml` | noyaux de mixage, filtres, convolution |
| page de réglages `audio` (`PageId::Audio`) et ses lignes d'exemple (volumes des groupes Master, Musique, Effets, Voix) | `crates/t3dd_editor/src/config.rs`, `sample_data.rs` | la page reçoit les vrais réglages `audio.*` ; les lignes d'exemple sont remplacées, jamais doublées |
| objet placé « Volume audio » (« une boîte qui donne une réverbération à la caméra dedans et étouffe les sons de l'autre côté de ses murs ») et interrupteur de menu « Son en temps réel » | `crates/t3dd_editor/src/shell.rs`, `labels.rs` | l'objet placé crée une `AcousticZone` ; l'interrupteur appelle `audio.preview.set` |
| crate `t3dd_audio` (manifeste, couche 4, une ligne de code) | `crates/t3dd_audio/` | elle reçoit le module ; son manifeste pointe vers ce design (lot `audio-squelette`) |

## Qui possède quoi

| Sujet | Possédé par | Ce design |
|-------|-------------|-----------|
| anneau sans attente, file bornée | `t3dd_collections` (P1) | l'emploie |
| classes de fils, cœur gardé, fils dédiés | `t3dd_tasks`, `t3dd_topology` (P1) | pose `RealtimeAudio` sur le fil du rappel ; déclare ses fils |
| temps rationnel, code temporel | `t3dd_base` (P1) | l'emploie |
| dates des commandes, bases de temps | `t3dd_command` (P1) | inscrit sa base `audio.clock.<appareil>` |
| publication par pas, étages de sortie, `lockstep` | `t3dd_frame` (P1) | déclare l'étage « audio » |
| lecture des blocs, cache des morceaux, budget mémoire commun | `t3dd_io`, `t3dd_streaming` (017) | client « sons » |
| format des paquets, premier morceau en ligne, table des types, cuisson par paquet | `t3dd_asset`, `t3dd_cook` (018) | cuiseur « son » branché par le contrat |
| identifiants de matériaux physiques (16 bits), requêtes de rayons sur le processeur, événements de contact | `t3dd_physics` (027, DEC-334) | lit ; table acoustique **à lui** indexée par ces identifiants |
| structures d'accélération des rayons sur la carte | design des rayons du rendu (P10) | lance ses requêtes sur elles, tampons à lui |
| graphe de zones et de portails | design des PNJ (P6) | lit |
| événements d'animation (pas) | `t3dd_animation` (019, DEC-339) | écoute |
| pistes de son des séquences, code temporel du film | design du séquenceur (P6) | sert les commandes datées sur `SequenceTime` |
| périphérique, mélangeur, voix, espace, propagation, réverbération, sondes, codecs, cuisson des sons, horloges musicales, rendu hors temps réel | **ce design** | possède |
| panneaux de l'éditeur | `t3dd_editor` (P3) | ses panneaux, dans des fichiers neufs, par les composants partagés (DEC-265) |

## Demandes reçues des autres designs

| Demande | De | Réponse | Où |
|---------|----|---------|----|
| un événement **par réplique** : début, fin, clé du texte, clé du locuteur, émetteur, canal, durée | `016-interface-en-jeu/042-…` §13.3 (lot `interface-sous-titres`) | **accordée** : un événement sonore dont la définition porte `line { text_key, speaker_key, channel }` émet `audio.line_started` et `audio.line_ended` (événements de module et événements du pas suivant) avec `SoundHandle`, clé du texte, clé du locuteur, entité émettrice, canal, durée exacte en trames de la variante tirée, et l'échantillon de départ ; l'événement de début part **au cycle du planificateur qui date la voix**, donc avant le premier échantillon audible (essai de 016 `captions_on_before_first_sound`) | partie 015, §3.43 ; partie 016, §9 |
| une **clé de légende** sur un événement de son | idem | **accordée** : champ `caption_key` de `SoundEventDef` ; il voyage dans `audio.line_started` et dans un événement `audio.caption` pour les sons non parlés (bruits décrits) | partie 015, §3.43 |
| un **bus de narration** qui joue un flux WAV de `Speech` (Windows, Xbox) | idem (lot `interface-voix`) | **accordée** : bus `narration` du mixage par défaut (ne suit pas le temps du jeu, comme `ui` ; commande le ducking des autres bus) ; le trait `Speech` de 016 pousse ses trames PCM dans un `SpscRing` que ce module lui donne (`AudioPlay::open_stream(bus, rate, channels) -> PcmStreamWriter`) ; le planificateur le joue comme une **source générée** (partie 015, §3.45), rééchantillonnée au taux du périphérique par l'interpolateur des voix, comptée au budget ; anneau vide : silence de cette voix seule | partie 013, §3.13 ; partie 016, §4.1 |
| son sur le **temps de séquence** et **rendu hors temps réel** | `367-sequenceur-et-navigation/012-…` (dépendances) | **rien de neuf**, comme 367 le dit : `DateTarget::SequenceTime` part à l'échantillon (partie 015, §3.47), le pilote hors temps réel et WAV/BW64 sont aux §3.48 et §3.49 de la partie 015 | partie 015 |
| une source d'enregistrement « micro » (`RecordingSource`) | 367, même ligne (« bienvenue ») | **non dans ce design** : la capture du micro est au module `voice` (P9, T-AUD-17) ; ce module la fournira comme `RecordingSource` de 367 quand il existera ; `cpal` porte déjà l'entrée | §1 de la tête (non-objectifs) |

## Ce que ce design demande aux autres designs

Chaque demande s'écrit dans le texte du design visé, sur la branche du lot qui en a besoin (DEC-322). Aucune
promesse n'est retirée (DEC-264).

| Design visé | Demande | Lot qui en a besoin | Si la demande manque |
|-------------|---------|---------------------|----------------------|
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (validé) | un point d'inscription d'un **poseur de classe** pour `RealtimeAudio` (trait `RealtimeClassPoser`, une fonction `pose(thread) -> Result<PosedClass, Refusal>`), appelé par la pose existante au lieu de « non disponible » | `audio-priorite-temps-reel` | le module pose lui-même et rapporte l'état par `task.thread.class_refused` ; la classe reste dite refusée dans `task.thread.list` |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (validé) | rien de neuf : étage de sortie « audio », horloge `external`, `lockstep` existent | — | — |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (validé) | rien de neuf : `AudioSample`, `TimeBase`, domaine `audio` existent | — | — |
| `017-chargement-…` (brouillon) | rien de neuf : le client « sons » et `stream.sound.*` existent ; ce design en est l'utilisateur | `audio-sons-et-residence` | — |
| `018-registre-…` (brouillon) | **accordées** par 018 (`009-…` §2.13 ; `014-…` §3.46 ; `013-…` §3.38) : (1) les morceaux se coupent « aux frontières de trames du codec », pour l'Opus aux limites de paquets, au plus `cook.sound.chunk_max_bytes` (défaut 256 Kio) ; premier morceau en ligne de `cook.sound.first_chunk_inline_ms` (défaut 500 ms) ; (2) la fiche cuite est une **donnée riche de la sorte `sound`**, dans l'étendue d'en-tête du paquet, en ligne ; 018 n'en fixe pas les champs : ce design les fixe (partie 015, §3.41) ; (3) le cuiseur de l'audio s'inscrit par `CookKind` (`KindTable::register_cook`) et **remplace la sorte `sound` PCM 16 bits de 018 par une version neuve du même `KindId`** : tous les sons se recuisent une fois | `audio-cuisson` | — |
| `027-physique` (brouillon, `009-…` à `018-…`) | **rien de neuf** : sa spec offre déjà ce qu'il faut. (1) `QueryBatch` en colonnes, `QueryGate::lease_published` et `run`, `HitColumns` avec distance, normale et `material: u16` (`017-…` §4, `013-…` §3.8.4) ; sa ligne « son : occlusion (T-AUD-8) » (`013-…` §3.8.11, contrat de chaque appelant) est notre usage ; (2) `ContactHit`, événement de présentation pour les sons, filtré par `physics.events.hit_speed_mps` (1 m/s), avec impulsion, vitesses relatives, point et `material_a`, `material_b` (`014-…` §3.9.1, `017-…` §4) ; (3) la table des matériaux à identifiants `u16` (`014-…` §3.11) | `audio-propagation`, `audio-raccords-jeu` | sans le module physique : repli processeur bloqué et visible (DEC-142) ; pas de son d'impact automatique |
| design des rayons du rendu (P10) | une **interface de requêtes de rayons de fond** : le module audio fournit ses tampons de rayons et de résultats, la passe lit la scène de rayons et rend (instance, primitive, distance) ; jamais lu dans la même image | `audio-propagation` | chemin de la carte bloqué et visible ; repli processeur |
| `019-animation` (brouillon, `009-…` à `020-…`) | **déjà écrit** par sa partie 012 (§ événements) : `AnimEventRecord` de 48 octets, trié par (pas, entité, événement, lecteur), suivi pour un contact de pied d'un `AnimContactRecord` (pied, matériau du sol `u16` lu avant le calcul, point relatif à la racine) ; DEC-349 : les pas des figurants lointains sont remplacés par une ambiance de foule, les proches gardent leurs pas | `audio-raccords-jeu` | sans colonne de sol : matériau « inconnu », le son prend le matériau par défaut de l'émetteur |
| design des PNJ (P6) | le graphe de zones et de portails se lit en version publiée, avec l'ouverture de chaque portail (0 à 1) | `audio-propagation` | propagation par rayons seule |
| design du séquenceur (P6) | ses pistes de son passent par `audio.event.play` daté `SequenceTime` ; la tête de lecture est une `TimeBase` | — (le séquenceur l'écrit) | — |
| `026-particules` (brouillon, `011-…` à `019-…`) | **réponse à sa demande R-PTC-10** (`019-…` §13.3) : (1) ce design offre `AudioPlay::play_batch`, une demande de sons nommés **par lot**, admise dans l'ordre donné (les effets trient par instance et indice de naissance, `015-…` §3.23) ; les refus se comptent par lot ; (2) la mesure d'écoute de `effects.audio.max_per_image` (32 aujourd'hui) est le banc B-AUD-24 `bench/audio-sons-effets` de ce design (partie 017) ; sa valeur proposée s'écrit au texte de 026 | `audio-raccords-jeu` | — |
| `docs/regles/03-techniques-de-pointe/03-physique.md` | aucune : T-AUD-8 est déjà conforme à DEC-337 par le texte de ce design ; la carte se touche sur demande seulement (`009-…` §28) | — | — |
