# Audio — 3. Architecture : crates, modules, étages, latence, périphérique, chemins (3.1 à 3.9)
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Trois étages, chacun avec son budget et son fil, reliés par des anneaux sans attente. Aucun étage n'attend
un autre.

```
 ÉTAGE D'AUTORITÉ (graphe de pas, fils de l'image)
   jeu, physique, animation, séquenceur, particules
     │  événements de présentation datés au pas, clé stable (T-AUD-14)
     │  système `audio.intake` : une copie par événement            (O(événements), aucun calcul de voix)
     ▼  BoundedQueue                       publication par pas : étage de sortie « audio » (frame.md A7.4)
 ÉTAGE DE PLANIFICATION (fil `t3dd-audio-plan`, toutes les `audio.plan.period`)
   prise → audibilité → admission notée → choix des voix → paramètres (espace, Doppler, propagation interpolée)
     │  commandes de 48 octets datées à l'échantillon                ▲ retours de 32 octets
     ▼  SpscRing (un producteur : le planificateur)                    │ SpscRing (un producteur : le rappel)
 ÉTAGE TEMPS RÉEL (fil du rappel du périphérique, classe `RealtimeAudio`)
   commandes à leur échantillon → voix (lecture, rééchantillonnage, filtres, espace) → bus → sortie
   (marge, limiteur à crête vraie) → tampon du périphérique
     ▲  anneaux d'échantillons par voix (un producteur : la tâche de décodage)
 TRAVAUX DE FOND (ordonnanceur) : décodage d'avance, préparation des sons, rayons, sondes, sonie
```

**Ce qui est neuf face à Unreal.** Unreal décide des voix à chaque image sur le fil du jeu ou sur une chaîne
de tâches à priorité normale, rend dans un fil séparé qui lance ses voix sur le pool du jeu et attend le
décodage, puis remet ses blocs à un rappel par une file de deux blocs (spec, flux A, §6). Ici, la décision a
sa cadence propre, le rendu est dans le rappel, et aucun étage n'attend.

### 3.2 Crates, types et propriété des données

| Crate | Couche | Contient | Ne contient pas |
|-------|:---:|----------|-----------------|
| `t3dd_audio_dsp` | 4 | les noyaux du signal, purs et sans allocation après leur création : gains et rampes, filtres (biquadratiques, à variables d'état, à un pôle), interpolateur sinc polyphasé, lecture à retard variable, convolution partitionnée, encodeur et décodeur ambisoniques, binaural structurel, VBAP, FDN, limiteur à crête vraie, détecteur de crête, mixage SIMD | aucun fil, aucun réglage, aucun accès à l'ECS ; utilisée par le rappel, la cuisson et les essais |
| `t3dd_audio_codecs` | 3 | le trait `SoundDecoder`, le décodeur Opus retenu par le banc, la lecture du PCM, la lecture des paquets Opus d'un morceau | aucun décodeur d'import (Vorbis, FLAC : cuisson seulement) |
| `t3dd_audio` | 4 | le module `audio` : périphérique, rappel, mélangeur, planificateur, voix, espace, propagation, réverbération, horloges musicales, rendu hors temps réel, types d'asset « son » et « événement sonore », client de résidence, composants de l'ECS, commandes, réglages | aucun appel au système hors de `cpal` et de `t3dd_audio_bridge` |
| `t3dd_audio_cook` | 5 | le cuiseur des sons (import, rééchantillonnage FFT, descripteurs de sonie, codage Opus, morceaux), le cuiseur des événements sonores, des bus et des graphes, la cuisson des sondes acoustiques | rien qui tourne dans un jeu livré |
| `t3dd_audio_bridge` | 2 | crate-frontière : MMCSS (Windows), groupes de travail (Apple, fils auxiliaires), forme de la sortie | aucune logique du moteur (`07-conventions-rust.md`) |
| `t3dd_opus_encode_bridge` | 5 | crate-frontière, seulement si le banc la prend : libopus 1.6.1 | — |

**Types principaux** (esquisses en partie 016, §4).

| Type | Rôle | Propriétaire |
|------|------|--------------|
| `SoundEmitter` | composant : un émetteur placé dans le monde (événement, paramètres, bouclé ou non) | ECS (jeu) |
| `SoundListener` | composant : un écouteur, son joueur, son mode de mélange | ECS (jeu) |
| `AcousticZone` | composant : volume d'intérieur ou d'extérieur, fondus, réverbération forcée, priorité | ECS (jeu) |
| `AcousticSurface` | composant : matériau acoustique forcé d'une entité | ECS (jeu) |
| `SoundHandle` | poignée d'un son joué, faite par `define_handle!` sur `RawHandle` du socle (`crates/t3dd_base/src/handle.rs`) | réserve du module, côté planificateur |
| `SoundEventDef` | événement sonore cuit : variantes, poids, aléa sans répétition, couches, gains, catégorie, bus, admission | asset (lu en place) |
| `SoundData` | échantillons d'un son sous une de ses trois formes | asset, résidence (017) |
| `MixProgram` | programme de mixage compilé : bus, envois, effets, ordre | planificateur (construit), rappel (exécute), rendu par l'anneau des retours |
| `RenderCommand` | commande de 48 octets, copiable, datée | anneau des commandes |
| `RenderFeedback` | retour de 32 octets, copiable | anneau des retours |
| `VoiceSlot` | codage compact (index 16 bits, génération 16 bits) d'un `RawHandle` de la réserve des voix, pour tenir dans le champ `target` d'une commande ; vérifié contre le `RawHandle` que tient le planificateur ; aucun second genre de poignée | rappel |
| `VoicePlanner` | l'étage de planification | fil `t3dd-audio-plan` |
| `AudioClock` | horloge du périphérique en échantillons, époque de périphérique | rappel (écrit), tous (lisent, atomique) |
| `PropagationService` | rayons, filtres d'occlusion, histogrammes, paramètres de réverbération | planificateur et travaux de fond |
| `AcousticMaterialTable` | propriétés acoustiques par identifiant de matériau physique | module audio (données de projet) |
| `MusicClock` | horloge musicale en échantillons | rappel |

### 3.3 Module au choix ou socle (DEC-101)

`audio` est un **module au choix, actif par défaut** dans un nouveau projet : un jeu sans son est rare. Ses
options sont des sous-modules :

| Module | Actif par défaut | Dépend de | Absent : ce qui se passe | Pris mais éteint en jeu |
|--------|:---:|-----------|--------------------------|-------------------------|
| `audio` | oui | `asset`, `streaming`, `frame` | ses composants, commandes, réglages n'existent pas ; une scène qui nomme `audio.emitter` le garde dans son réceptacle (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, essai existant `ModuleAbsent { module: "audio" }`) ; aucun fil, aucun cœur gardé ; serveur dédié : absent (T-AUD-14) | `audio.enabled = false` : le flux est fermé, le planificateur arrêté, la prise des événements jette sans copier ; coût : une comparaison par pas |
| `audio_propagation` | oui | `audio` ; `physics` ou les rayons du rendu, au moins un | occlusion et réverbération par zones seulement | aucun rayon lancé |
| `audio_hrtf` | oui | `audio` | binaural structurel seul | idem |
| `audio_ambisonics` | **non** (DEC-297 : « en option ») | `audio` | les voix légères restent en binaural structurel ; les ambiances ambisoniques se rendent en stéréo par décodage simple | aucun champ |
| `audio_objects` | non, **s'allume seul** là où le système offre les objets (T-AUD-7) | `audio` | sortie en canaux | aucun objet |
| `audio_music` | oui | `audio` | pas d'horloge musicale ; les départs restent datés à l'échantillon | aucune horloge |
| `audio_offline` | oui dans l'éditeur et les outils, non dans un jeu livré | `audio`, `frame` (`lockstep`) | pas de rendu hors temps réel | — |
| `audio_iamf` | non (DEC-337) | `audio_offline` | export WAV et BW64 seulement | — |

**Coût d'un module éteint : rien.** Essai `disabled_audio_costs_nothing` (aucun fil, aucun réveil, une
comparaison par pas) et mesure du poids du jeu livré avec et sans `audio` (partie 017, §12).

### 3.4 Les trois étages, leurs fils et leurs classes

| Fil | Créé par | Rôle de l'ordonnanceur | Classe | Ce qu'il fait | Ce qu'il ne fait jamais |
|-----|----------|------------------------|--------|---------------|-------------------------|
| rappel du périphérique | le système ou `cpal` | attaché en `Peripheral { clock: false }` (`ordonnanceur.md` §3.23) | `RealtimeAudio` (posée par ce module, §3.5) ; repli `task.realtime_audio_fallback_class` | rendre la période demandée | verrou, allocation, journal, appel au système, attente, décodage |
| `t3dd-audio-plan` | `spawn_dedicated` | `Peripheral { clock: false }` | `audio.thread.plan_class` (défaut `critical`) | prise, audibilité, admission, voix, paramètres | écrire dans l'ECS ; toucher l'état du rappel |
| `t3dd-audio-device` | `spawn_dedicated` | `Peripheral { clock: false }` | `audio.thread.device_class` (défaut `prompt`) | ouvrir, rouvrir, fermer le flux ; lire les faits du périphérique | rendre |
| travaux de fond | ordonnanceur | familles existantes | `Prompt` (décodage d'avance), `Deferred` (préparation, sondes) | décoder, préparer, rayons | attendre le rappel |

**Pourquoi le planificateur a son fil.** Le brief demande que « la logique de voix ne tourne pas dans la
frame de jeu ». Un travail de fond de l'ordonnanceur passerait après les travaux de l'image ; une période du
périphérique est de quelques millisecondes. Un fil dédié, réveillé par minuteur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, voies et
minuteurs), tient sa cadence sans dépendre de la charge de l'image. Il dort quand rien ne change (§3.8).

**Le cœur gardé.** Le fil du rappel occupe un cœur pendant l'image (`CoreOccupancy::DuringFrame`) : rien à
ajouter, l'ordonnanceur le fait déjà. Le fil de planification ne garde pas de cœur : il travaille moins de
`audio.plan.budget_fraction` de sa période (défaut 1/4), mesuré.

### 3.4.1 Quand un étage est en retard

Aucun étage n'attend un autre : un retard se voit, se compte et se dit, sans geler le reste.

| Étage en retard | Ce que voit l'étage suivant | Effet audible | Ce qui le dit |
|-----------------|-----------------------------|---------------|---------------|
| l'image (pas long, chargement) | le planificateur garde la dernière publication ; les positions s'extrapolent sur `audio.plan.extrapolate_max_ms` (défaut 50 ms), puis se figent | aucun ; un son neuf part plus tard | `audio.latency.get` (champ `step_ms`) |
| le planificateur (cycle hors budget) | le rappel garde ses rampes jusqu'à leur cible, puis tient la valeur | aucun clic ; mouvements moins fins | `audio.plan_over_budget` |
| une tâche de décodage | la voix lit un anneau vide | silence **de cette voix**, fondu de 32 trames | `audio.voice_starved` |
| un résultat de rayons | la dernière valeur interpolée tient | occlusion figée un temps | `propagation_late` dans `audio.propagation.status` |
| le rappel lui-même (période rendue trop tard) | le périphérique joue ce qu'il a | une sous-alimentation, **une seule** : la période grandit aussitôt | `audio.underrun` |
| le fil du périphérique (réouverture lente) | l'ancien flux continue s'il vit encore ; sinon silence | silence pendant la réouverture, fondus aux deux bouts | `audio.device_changed` avec la durée |

### 3.4.2 Démarrage et arrêt sans claquement (`INV-6`)

1. **Démarrage** : le flux s'ouvre ; les `audio.device.start_silence_periods` premières périodes (défaut 2)
   sont du silence, le temps que la droite de l'horloge se forme ; puis le bus principal monte par un fondu de
   `audio.device.switch_fade_ms`.
2. **Arrêt du module** (fin du jeu, `audio.enabled = false`) : le bus principal descend par le même fondu,
   daté ; le rappel rend ensuite du silence jusqu'à la fermeture ; les sons, programmes et tampons reviennent
   par l'anneau des retours et partent côté planificateur.
3. **Suspension de l'application** (mobile, mise en veille) : même chemin que l'arrêt ; au retour, même chemin
   que le démarrage ; les voix gardent leur position en temps.

### 3.5 La classe temps réel, par plateforme

Le rappel tourne sur le fil que le système ou `cpal` crée. Ce que ce fil a déjà, ce que ce design pose :

| Plateforme | Fil du rappel | Ce que `cpal` 0.18.2 pose sans `realtime` (source lue le 2026-12-18) | Ce que ce design pose | Voie | État |
|------------|---------------|-----------------------------------------------------------------------|----------------------|------|------|
| macOS, iOS, iPadOS | fil d'entrée-sortie de CoreAudio | rien : le fil est déjà temps réel et dans le groupe de travail de l'appareil (Apple, `008-…` §21.1) | rien sur le rappel ; un fil auxiliaire, s'il existe un jour, rejoint le groupe (`t3dd_audio_bridge`) | — | **mesuré ici** |
| Windows | fil créé par `cpal` (mode à événement) | `THREAD_PRIORITY_TIME_CRITICAL` seulement | tâche MMCSS « Pro Audio » (`AvSetMmThreadCharacteristicsW`), relue | `t3dd_audio_bridge` | conçu sans être mesuré |
| Linux | fil créé par `cpal` (ALSA) | rien | `SCHED_FIFO` à la priorité `audio.thread.rt_priority` si la limite `RLIMIT_RTPRIO` le permet (`thread-priority`) ; sinon demande au service `rtkit` par D-Bus (`zbus`) | Rust sûr | conçu sans être mesuré |
| Android | rappel du NDK en mode faible latence | le système pose la priorité | rien ; le module relit et le dit | — | conçu sans être mesuré |
| Web | fil de l'`AudioWorklet` | le navigateur | rien | — | export (P8) |
| consoles | kit du constructeur | — | celle du kit | sous accord | non vérifié, bloqué et visible |

Comme toute classe, elle est **posée puis relue** ; refusée, le fil prend le repli, `task.thread.class_refused`
part et `audio.status` le dit (DEC-142). Essai `realtime_refusal_is_visible` (rejoué avec un poseur simulé).

### 3.5.1 Les horloges

- **L'horloge du périphérique fait foi** (DEC-185). `AudioClock` compte les trames rendues depuis
  l'ouverture du flux, en `u64`, plus une **époque** qui change à chaque réouverture. Le rappel l'écrit une
  fois par période (une écriture atomique) ; chacun la lit sans verrou.
- **Base de temps** : le module inscrit `audio.clock.<nom de l'appareil>` comme `TimeBase` de
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; une date `AudioSample` porte un `RationalTime` à la cadence de l'appareil (par exemple
  `48000/1`) ; une autre cadence est refusée (`command.sample_rate_mismatch`, existant).
- **Correspondance du temps du jeu et du temps du son.** Le planificateur tient une droite
  `échantillon = a + b × instant monotone`, ajustée à chaque cycle sur les paires (instant du rappel donné par
  le périphérique, trames) par moindres carrés glissants sur `audio.clock.fit_window` (défaut 2 s). Un
  événement du pas k, dont l'instant monotone est connu (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.3), devient un échantillon par cette
  droite.
- **La dérive** entre l'horloge des images et celle du son se corrige **au départ des sons** (le départ
  avance ou recule), jamais en rééchantillonnant la sortie (T-AUD-4, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 3). B-AUD-10
  mesure la dérive sur 24 h.
- **Horloge `external`.** Un jeu de rythme ou un montage peut faire diriger la boucle par l'horloge du son :
  le module offre une `ExternalClockSource` qui pousse un battement par période depuis le planificateur
  (jamais depuis le rappel), réglage `audio.clock.drive_frames`.

### 3.6 Le parcours d'un son et le budget de latence (EX-2)

Un coup de feu, au pas k, à 120 pas par seconde, périphérique à 48 kHz et période de 128 trames (2,67 ms) :

1. **Pas k, fil de l'image.** Le jeu émet un événement de présentation (nom `weapon.rifle.fire`, entité,
   clé stable `PresentationKey { source, kind, tick, rank }` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5). Le système `audio.intake` le copie dans la file du planificateur à la
   publication du pas.
2. **Planificateur, cycle suivant.** Il lit l'événement, calcule l'échantillon visé (`instant du pas` par la
   droite du §3.5.1, plus l'avance `audio.schedule.lead`), choisit la variante (aléa semé par la clé),
   prédit l'audibilité (descripteur de sonie × gain de distance × occlusion connue), juge l'admission
   (partie 013, §3.18), prend un emplacement de voix, calcule les paramètres (gain, filtres, direction,
   retard de propagation) et pousse une commande `StartVoice` datée.
3. **Rappel.** À la période qui contient l'échantillon visé, il coupe la période à cet échantillon, démarre
   la voix (son décodé : lecture directe), rend, mélange, limite et écrit le tampon du périphérique.
4. **Matériel.** Le périphérique joue la trame après sa latence propre, que `cpal` donne par la différence
   des instants « rappel » et « lecture » (`OutputCallbackInfo`).

| Étage | Borne | Moyenne attendue | Réglage | Lecture à l'exécution |
|-------|-------|------------------|---------|-----------------------|
| jeu : de l'instant de l'événement à la publication du pas | 1 pas (8,33 ms) | 4,17 ms | `frame.sim.rate_hz` | `audio.latency.get` (champ `step_ms`) |
| prise et planification | 1 période de planification (2,67 ms) | 1,33 ms | `audio.plan.period` | champ `plan_ms` |
| avance de datation | `audio.schedule.lead` (défaut auto : 1 période du périphérique) | 2,67 ms | `audio.schedule.lead` | champ `lead_ms` |
| rendu jusqu'à la remise au périphérique | 1 période (2,67 ms) | 1,33 ms | période du périphérique | champ `render_ms` |
| limiteur à anticipation | `audio.master.limiter.lookahead_frames` (défaut 64 trames, 1,33 ms) | 1,33 ms | idem | champ `lookahead_ms` |
| **total du moteur** | **17,7 ms** | **10,8 ms** | — | `latency.engine` en médiane, 95e et 99e centiles |
| matériel (convertisseurs, Bluetooth) | lu | lu | — | `latency.device_ms` ; avertissement au-delà de `audio.latency.warn_ms` (T-AUD-16) |

Les chiffres sont des **calculs** à partir des réglages par défaut ; B-AUD-1 les mesure. Cible publiée :
médiane ≤ 12 ms, 99e centile ≤ 20 ms (tête, §1). **Unreal** (spec `AUD-F1`, calcul de la spec) : au moins
43 ms de bloc et de file, plus jusqu'à 21 ms d'attente de la relève, plus jusqu'à une image de jeu, plus les
images d'attente de préparation d'un son non prêt (`CL-3`). Gain attendu : ÷ 4 à ÷ 6 sur la part du moteur.

**L'avance est fixe, donc l'écart entre deux sons est exact.** Deux coups tirés à deux pas d'écart partent à
8,33 ms d'écart, à l'échantillon (contre `CL-4` : deux blocs d'écart possibles chez Unreal).

**Synchronisation avec l'image.** Le réglage `audio.sync.target` choisit `earliest` (défaut : la plus basse
latence) ou `image` : le départ visé est l'heure d'affichage prévue de l'image qui montre le pas, donnée par
la présentation (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`) ; pour les séquences et le film. Les seuils publiés de perception d'un
décalage (45 ms d'avance, 125 ms de retard, ITU-R BT.1359, `004-…` §2.1, sources secondaires) restent loin
dans les deux modes.

### 3.7 Le périphérique : ouverture, période, changements (EX-3, EX-12, EX-26, EX-27)

**Ouverture.** Le fil `t3dd-audio-device` :

1. liste les hôtes et les appareils de `cpal` ; prend celui de `audio.device.output` (défaut `system` :
   l'appareil par défaut du système) ;
2. lit les **faits** : taux préféré et taux possibles, nombre de canaux et disposition, plage de périodes
   (`SupportedBufferSize`), forme (casque, haut-parleurs, Bluetooth, par `t3dd_audio_bridge` là où elle se
   lit ; sinon `audio.output.form`) ;
3. choisit le **taux** : celui du périphérique (DEC-333) ; aucun taux supposé ; si le projet force un taux
   (`audio.device.rate`), il est demandé et relu ;
4. choisit la **période** : `auto` = la plus petite période de la plage au-dessus de
   `audio.device.min_period_frames` (défaut 128 trames à 48 kHz, mis à l'échelle du taux : 2,67 ms) ; Windows
   en mode partagé : la période minimale que le pilote déclare (`004-…` §2.1, Microsoft) ; Android : un
   multiple de la rafale ;
5. ouvre le flux en `f32`, au taux et aux canaux lus ; **ne règle jamais** la période du périphérique pour
   les autres applications (contre `CL-7`) ;
6. relit la période et le taux réels ; un écart à la demande est dit (`audio.device_period_refused`) ;
7. réserve tous les tampons pour la période maximale ; publie `AudioDeviceFacts` ; émet
   `audio.device_opened`.

**Période adaptée aux sous-alimentations.** Une sous-alimentation (période rendue trop tard, ou signalée par
le système) fait grandir la période d'un pas (`audio.device.grow_step_frames`, défaut : la rafale ou 32
trames) jusqu'à `audio.device.max_period_frames` ; après `audio.device.shrink_after_s` (défaut 60 s) sans
sous-alimentation, elle redescend d'un pas. Chaque changement rouvre le flux sans coupure (procédure
ci-dessous) et est dit (`audio.device_period_changed`). Le **réglage** de la période est honoré quand le
matériel l'accepte, sinon refusé avec la plage lue : c'est la réponse à `AUD-F2`.

**Changement d'appareil, de canaux ou de taux.** Déclencheurs : l'erreur de flux de `cpal`
(`StreamError::DeviceNotAvailable`), une notification du système là où `cpal` la donne, sinon une lecture de
l'appareil par défaut toutes les `audio.device.poll_ms` (défaut 1 000 ms) par le fil du périphérique,
seulement pendant que le flux est ouvert. Procédure :

1. le fil du périphérique ouvre le flux neuf (étapes 1 à 7) **à côté** de l'ancien, s'il vit encore ;
2. le planificateur recompile le `MixProgram` pour les canaux neufs (disposition, binaural ou haut-parleurs) ;
3. si le taux change, les sons décodés se rééchantillonnent en fond (FFT synchrone, partie 015, §3.41) ; en
   attendant, l'interpolateur des voix joue au rapport des deux taux, sans coupure ;
4. l'état des voix est **en temps**, pas en trames (position en `RationalTime`) : il passe tel quel ;
5. l'ancien flux finit par un fondu de `audio.device.switch_fade_ms` (défaut 10 ms), le neuf commence par un
   fondu de même durée ; l'époque de l'horloge change ; la droite du §3.5.1 se refait.

Essai `device_change_keeps_mix` (appareil simulé), B-AUD-11 (câble, Bluetooth, sur la machine de mesure).

**Les faits lus et ce qu'ils règlent** (aucun n'est supposé, DEC-105, DEC-148) :

| Fait lu | Règle qui en dépend |
|---------|---------------------|
| taux du périphérique | taux du mélangeur ; conversion des sons décodés à la préparation ; base de temps `AudioSample` |
| canaux et disposition | programme de mixage (stéréo, multicanal, binaural) ; panoramique ou VBAP |
| plage de périodes, rafale | période `auto`, pas de croissance, mode repos |
| forme de la sortie | binaural (casque) ou haut-parleurs |
| latence du matériel | budget de latence publié ; avertissement Bluetooth |
| cœurs, mémoire physique (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | budget des sons décodés ; découpage des émetteurs nombreux |

**Latence annoncée.** La latence du matériel se lit à chaque période ; au-delà de `audio.latency.warn_ms`
(défaut 40 ms), l'événement `audio.latency_warning` part et l'éditeur l'affiche (T-AUD-16 ; Bluetooth : 32 à
250 ms selon le codec, `004-…` §2.1, sources de faible confiance).

### 3.8 Le repos (EX-8, D16)

| Cas | Ce qui tourne | Coût visé |
|-----|---------------|-----------|
| module éteint | rien : flux fermé, fils endormis | une comparaison par pas |
| aucun son ne sonne, aucune queue d'effet ne sonne | rappel : un chemin court qui remplit des zéros (sans passer par les voix ni les bus) ; planificateur : **endormi**, réveillé par un événement entrant ou une commande | < 2 µs par période dans le rappel ; 0 réveil du planificateur |
| sons immobiles qui jouent | rappel : rendu ; planificateur : aucun paramètre recalculé si aucune entrée n'a bougé (époques de changement : écouteurs, émetteurs, zones, propagation, réglages) | coût du rendu seul |
| mode repos (DEC-187, T-AUD-16) | après `audio.idle.enlarge_after_ms` (défaut 2 000 ms) sans voix audible, la période passe à `audio.idle.period_frames` (défaut auto : la plus grande période offerte jusqu'à 1 024 trames) ; le premier événement la rend courte | réveils par seconde ÷ 8 ; **coût** : le premier son après un repos part avec la latence d'une grande période (≤ 21 ms à 48 kHz), dit |

Le mode repos est **actif par défaut sur batterie** et éteint sur secteur (`audio.idle.mode = on_battery`) ;
sous Windows, le moteur partagé peut refuser un changement de période (`004-…` §2.1) : le refus est dit, le
mode reste éteint. B-AUD-12 mesure réveils et énergie.

### 3.9 Très petite et très grosse machine (DEC-105, DEC-141), et table des chemins (DEC-142, DEC-148)

**Très petite machine** (deux cœurs, un seul niveau de cœurs, peu de mémoire). Le fil du rappel garde un
cœur pendant l'image : l'ordonnanceur retire un worker d'image (règle existante). Le budget des voix suit le
temps mesuré du rendu : peu de voix complètes, plus de voix légères ou virtuelles. Le budget des sons décodés
suit la mémoire lue (1/256). La propagation descend en cadence avant de couper. Rien ne suppose un cœur libre.

**Très grosse machine.** Le budget en temps donne des centaines de voix complètes ; l'ordre ambisonique monte
à `audio.spatial.ambisonic_order` maximal si le module est pris ; plusieurs écouteurs en mélange par joueur ;
rayons plus nombreux sur la carte ; si B-AUD-20 montre un gain, un fil auxiliaire temps réel (dans le groupe
de travail sous Apple) rend la moitié des voix complètes en parallèle du rappel, avec un tampon d'une période
d'avance pour ces voix seulement (`audio.render.helper_threads`, défaut 0).

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS et iPadOS | PlayStation | Autres | Chemin de repli | État |
|-------------------|-----------------|------------------|----------------------|-------------|--------|-----------------|------|
| sortie à faible latence | WASAPI partagé par `cpal` (période minimale du pilote) ; Xbox : kit | Linux : ALSA par `cpal` (PipeWire par son greffon ALSA) ; Android : NDK par `cpal` | CoreAudio par `cpal` | kit | Web : `AudioWorklet` (export) | période plus grande, dite | macOS **mesuré ici** ; reste conçu sans être mesuré |
| classe temps réel du rappel | MMCSS par `t3dd_audio_bridge` ; Xbox : kit | FIFO ou rtkit (Rust sûr) ; Android : système | déjà posée par le système | kit | navigateur | `task.realtime_audio_fallback_class`, dit | macOS mesuré ; reste conçu |
| changement d'appareil | erreur de flux, lecture périodique | idem ; Android : déconnexion du NDK, réouverture depuis un autre fil (`004-…` §2.1) | idem | kit | — | réouverture sur l'appareil par défaut | macOS mesurable (B-AUD-11) |
| forme de la sortie (casque ou haut-parleurs) | facteur de forme du point de sortie (`t3dd_audio_bridge`) | non lue : `audio.output.form` | source de données de l'appareil (`t3dd_audio_bridge`) | kit | — | réglage `audio.output.form` (défaut `speakers` si inconnu) | macOS mesurable |
| multicanal 5.1, 7.1, 7.1.4 | oui | oui | oui | kit | non | stéréo | macOS mesurable avec une interface multicanal |
| objets du système (T-AUD-7) | Windows Spatial Sound (Atmos, DTS:X, Sonic) ; Xbox idem | aucun standard sous Linux ; Android : `Spatializer` `[non vérifié]` | audio spatial du système `[détails non vérifiés]` | Tempest, sous accord | — | notre binaural et nos canaux | conçu sans être mesuré, bloqué et visible là où l'API manque |
| SIMD des noyaux | SSE2, AVX2 lus à l'exécution | NEON, SSE2, AVX2 | NEON | kit | SIMD de WebAssembly | scalaire | NEON mesuré ici |
| rayons sur la carte | D3D12 avec les structures de P10 | Vulkan idem | Metal idem | kit | — | requêtes groupées de la physique | conçu ; bloqué tant que les structures de P10 n'existent pas |
| rendu hors temps réel | toutes | toutes | toutes | outils | — | — | mesurable |

### 3.9.1 « Unreal fait, nous faisons » : les fils, le périphérique, la latence

| Unreal fait (spec) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| fil de rendu à priorité ordinaire sous Apple, sans classe temps réel ni groupe de travail (`CL-24`) | rendu dans le rappel, fil temps réel du système, membre du groupe de travail | moins de coupures quand la machine baisse sa fréquence (à mesurer) | B-AUD-2, B-AUD-20 |
| logique de voix sur une chaîne de tâches suspendue pendant la collecte des objets (`AUD-F5`, `CL-14`) | fil de planification propre, aucune collecte | aucune pause de l'audio liée au jeu | B-AUD-2 |
| attente d'un réveil du rendu jusqu'à 5 s puis échange forcé de l'appareil (flux C) | aucune attente : le rappel est appelé par le périphérique | aucun « échange de réparation » | B-AUD-11 |
| réveils permanents à environ 47 par seconde au repos (`AUD-F8`) | planificateur endormi, rappel en chemin court, mode repos | réveils du planificateur : 0 ; du flux : ÷ 8 en mode repos | B-AUD-12 |
| période du système imposée à toutes les applications (`CL-7`) | période demandée pour notre flux seulement | aucun effet de bord | revue |
| aucune lecture de la latence de bout en bout (spec §16) | budget par étage et centiles mesurés, par commande | latence lisible à l'exécution | B-AUD-1 |
