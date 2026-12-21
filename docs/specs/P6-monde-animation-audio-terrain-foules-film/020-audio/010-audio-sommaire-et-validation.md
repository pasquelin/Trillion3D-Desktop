# Design — L'audio : périphérique, mélangeur, voix, espace, propagation, sons, rendu hors temps réel, outils

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/001-etude-reference.md` (en entier, §14 à §16 compris) ; études `002-…` à `009-…` du même dossier (état de l'art du 2026-11-18, mis à jour le 2026-12-18) ; brief `docs/specs/P6-monde-animation-audio-terrain-foules-film/000-presentation-du-chantier/002-chantier-animation-audio-interface.md` |
| **Crates concernées** | `t3dd_audio` (couche 4, existe, vide) ; neuves : `t3dd_audio_dsp` (couche 4), `t3dd_audio_codecs` (couche 3), `t3dd_audio_cook` (couche 5, outil), `t3dd_audio_bridge` (couche 2, crate-frontière demandée), `t3dd_opus_encode_bridge` (couche 5, crate-frontière demandée seulement si le banc la prend) ; raccords dans `t3dd_editor` |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (temps rationnel, `Rate`, `RationalTime`, `Timecode`, pools, `SpscRing`) ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (étages de sortie, horloge dirigée, `lockstep`, `frame.effects.late_max_ms`) ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`spawn_dedicated`, rôle `Peripheral`, classe `RealtimeAudio`, cœur gardé, travaux de fond) ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (date `AudioSample`, `TimeBase`, domaine `audio` réservé, jouer par événement nommé) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (§3.21 : scène de rayons partagée) ; en brouillon, lus comme voisins : `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/` (client « sons », §3.31), `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/` (format, premier morceau, contrat par type) ; études `docs/specs/P5-physique/027-physique/`, `../019-animation/`, `../367-sequenceur-et-navigation/` |

Sources de ce design, lues le 2026-12-18 : la spec et les huit études ci-dessus en entier ; les
décisions DEC-105, DEC-142, DEC-148, DEC-181, DEC-185, DEC-186, DEC-187, DEC-297, DEC-313, DEC-323,
DEC-329, DEC-330, DEC-332, DEC-333, DEC-334, DEC-337, DEC-339, DEC-347, DEC-349 (« Choix du mainteneur » des specs, texte dans
les specs) ; les règles `docs/regles/02` à `05` et `07` à `11` ; les
designs validés listés ci-dessus, aux sections citées dans la partie 011 ; les crates `t3dd_collections`
(`SpscRing`, `BoundedQueue`), `t3dd_topology` (`ThreadClass::RealtimeAudio`), `t3dd_tasks`
(`DedicatedRole::Peripheral`), `t3dd_base` (`Rate`, `RationalTime`, `Timecode`, `Nanos`), `t3dd_editor`
(page de réglages `audio`, objet placé « Volume audio ») ; le manifeste de l'espace de travail
(`Cargo.toml`, clés `rtrb`, `wide`, `allocation-counter`) et `deny.toml`. Vérifié sur internet le
2026-12-18 (DEC-313) : versions et licences par l'interface de crates.io ; le source de `cpal` 0.18.2
(priorité des fils de Windows et de Linux) ; la documentation d'Unity 6 ; FMOD 2.04.01 : page non ouverte (JavaScript), chiffres pris par une source secondaire d'après la page 2.03 ; la RFC 7845 ;
les pages de `opus-pure` et `opus1`. **Rien ici ne vient du source de l'app de référence** : les constats
sur elle sont ceux de la spec (`AUD-F#`, `CL-#`, §4 à §13 de `001-…`).

**Unreal est le concurrent à battre, jamais un modèle** (DEC-069, DEC-323). Chaque choix porte, dans sa
partie, une table « Unreal fait X ; nous faisons Y ; gain attendu ; banc ». Quatre buts dominent :
**plus de voix**, **une latence plus basse**, **un son plus réaliste**, **aucun craquement**.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers
sa partie.

| Partie | Contenu |
|---|---|
| [011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md) | 2. Exigences reprises de la spec (EX-1 à EX-33), réponses aux questions (Q-1 à Q-24, dont **Q-5 tranchée par la preuve**), questions des études ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; ce que ce design demande aux autres designs |
| [012-architecture-fils-et-chemins.md](012-architecture-fils-et-chemins.md) | 3. Architecture : crates, modules au choix (DEC-101), les trois étages (rappel, planification, autorité), le parcours d'un son de bout en bout, le budget de latence chiffré, le périphérique et ses changements, la classe temps réel, petite et grosse machine, table des chemins (DEC-142, DEC-148) |
| [013-melangeur-et-voix.md](013-melangeur-et-voix.md) | 3.10 à 3.22 : le programme de mixage compilé, les bus, les commandes datées à l'échantillon, les trois sortes de voix, la sortie (marge, limiteur, sonie), le planificateur, l'audibilité, l'admission notée, la virtualisation de tout son, le budget en temps et la surcharge, le journal de décision |
| [014-espace-mouvement-et-propagation.md](014-espace-mouvement-et-propagation.md) | 3.23 à 3.36 : écouteurs et modes à plusieurs joueurs, distance, air, panoramique, binaural et ambisonique, vitesse et Doppler par lecture à retard variable, zones, propagation par rayons (occlusion, transmission, diffraction), matériaux acoustiques, réverbération à réseau de retards par écouteur, sondes cuites, curseurs de réalisme, brevets évités |
| [015-sons-cuisson-musique-et-hors-temps-reel.md](015-sons-cuisson-musique-et-hors-temps-reel.md) | 3.37 à 3.50 : les trois formes de lecture d'un son, le budget des sons décodés, le décodage d'avance, le client de résidence, la cuisson des sons (Opus, rééchantillonnage, descripteurs), les événements sonores en données, le graphe sonore, les horloges musicales, le rendu hors temps réel et l'export |
| [016-api-commandes-reglages-et-editeur.md](016-api-commandes-reglages-et-editeur.md) | 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur |
| [017-tests-bancs-risques-et-lots.md](017-tests-bancs-risques-et-lots.md) | 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots (avec les lignes partagées) |

## 1. Objectifs et non-objectifs

Ce design fait entendre le monde du jeu, sans jamais faire perdre une image, avec la latence la plus
basse que chaque matériel permet. Il établit, pour toutes les plateformes à égalité (DEC-148) :

- **le périphérique** (`cpal` sans son option `realtime`, DEC-185) : taux, canaux, période et latence
  **lus** au démarrage et à chaque changement (DEC-333 Q-23, EX-27) ; changement d'appareil sans perte
  du mix (EX-12) ;
- **le mélangeur** écrit par nous, rendu **dans le rappel du périphérique** (DEC-185), sans verrou,
  sans allocation, sans appel au système (EX-1, EX-7) ; commandes **datées à l'échantillon** (DEC-185) ;
- **les voix** : planification hors du rappel et hors de l'image, trois sortes de voix (complète,
  légère, virtuelle), admission notée et atomique, virtualisation de tout son, budget en temps,
  surcharge qui coupe d'abord le moins audible (DEC-333 Q-9) ;
- **l'espace** : distance en inverse de la distance (DEC-333 Q-20), absorption de l'air, panoramique à
  puissance constante (DEC-333 Q-21), binaural intégré (DEC-297), ambisonique en option, plusieurs
  écouteurs au choix du jeu (DEC-297), Doppler sur toute source qui bouge (DEC-333 Q-14) ;
- **la propagation** : occlusion, transmission et diffraction par rayons sur la scène de rayons du rendu,
  repli groupé sur le processeur (DEC-337) ; réverbération à réseau de retards (FDN) par écouteur,
  réglée par des rayons ou des sondes cuites par rayons (DEC-337) ; curseur de réalisme par catégorie ;
- **les sons** : trois formes de lecture (décodé, compressé, diffusé), choisies par une règle et un
  budget (Q-5, tranchée en partie 011) ; décodeur Opus en Rust sûr (DEC-187) ; cuisson des sons ;
- **la sortie** : limiteur doux à anticipation et à crête vraie sur le total (DEC-333 Q-22) ; sonie
  mesurée (ITU-R BS.1770-5) ; marge de plateforme sur le total seulement ;
- **le temps musical** : horloges en échantillons, départs quantifiés sans verrou (EX-21, EX-33) ;
- **le rendu hors temps réel** : la même chaîne, déterministe, à pas fixe (DEC-333 Q-12), export WAV
  et BW64 multipiste toujours, IAMF en module éteint (DEC-337) ;
- **les outils de conception sonore** à nous, dans l'éditeur (DEC-186) : mixage, auditeur qui dit
  pourquoi un son est inaudible, événements sonores en données, graphe sonore ;
- **les commandes, les événements et les réglages** de tout ce qui précède (règles n°3 et n°4).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| Lecture des blocs, cache des morceaux diffusés, classes de lecture, budget mémoire commun | `017-chargement-des-assets-en-continu/` (partie 012, §3.31) : ce design en est le client « sons » |
| Format des paquets, premier morceau d'un son dans le paquet (DEC-329), table des types | `018-registre-et-preparation-des-assets/` : ce design branche son cuiseur par le contrat par type |
| Requêtes de rayons sur le processeur, matériaux physiques, événements de contact | design de `P5-physique/027-physique/` (à écrire) : ce design les lit (partie 011, demandes) |
| Structures d'accélération des rayons sur la carte | design des rayons du rendu (P10, `022-eclairage-global/`) sur le format de paquet de `014-rendu-de-la-scene/` §3.21 |
| Graphe de zones et de portails, ouïe des PNJ | design des PNJ (P6, `004-chantier-pnj-navigation-foules.md`) : partagé, lu ici (T-IA-7) |
| Événements d'animation (pas, impacts) | design de `../019-animation/` (DEC-339) : il émet, ce design écoute |
| Pistes de son du séquenceur, code temporel du film, LTC | design du séquenceur et du film (P6, `005-chantier-sequenceur-et-film.md`) : il date ses commandes sur `SequenceTime` |
| Voix des joueurs en réseau, capture du micro, annulation d'écho | module `voice`, réseau (P9, T-AUD-17) ; la capture n'entre pas ici |
| Synthèse modale des impacts, granulaire des moteurs | plus tard (T-AUD-18, NICE) ; le brevet US 12,243,510 se lit avant (partie 015) |

**En quoi ce système fait mieux qu'Unreal.** L'audio ne change pas l'image : il apporte à C-10 un temps
d'image **nul** pour la logique de voix (aucun travail de voix dans le graphe d'image, D2) et à C-11
rien de visible ; son réalisme se mesure par l'écoute (ABX), non par C-11.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Latence de l'événement de jeu à l'échantillon remis au périphérique : **médiane ≤ 12 ms, 99e centile ≤ 20 ms** à 120 pas par seconde et bloc de 128 trames, hors latence du matériel (lue et publiée à côté) ; Unreal : au moins 43 ms de bloc et de file, plus jusqu'à 21 ms de relève, plus jusqu'à une image (calcul de la spec) | `AUD-F1`, `AUD-F2`, `CL-4`, `CL-8` | B-AUD-1 `bench/audio-latence` ; `bench/cmp-audio-latence` (même protocole sur Unreal) |
| **Zéro sous-alimentation** en une heure, image à pleine charge sur tous les cœurs à 120 images par seconde ; zéro allocation, zéro verrou dans le rappel, prouvés par test | `AUD-F3`, `AUD-F4`, `AUD-F6`, `AUD-F9`, `CL-1` | B-AUD-2 `bench/audio-rappel` ; essais `render_callback_allocates_nothing`, `render_callback_takes_no_lock` |
| **Plus de voix** : au moins 32 voix complètes et 256 voix légères dans la moitié d'un bloc de 128 trames sur la machine de mesure (Unreal : 32 voix par défaut) ; 10 000 émetteurs dont 40 audibles planifiés en moins de 0,5 ms par cycle | `AUD-F7`, `AUD-F11`, `CL-10` | B-AUD-3 `bench/audio-voix`, B-AUD-4 `bench/audio-virtuel`, B-AUD-19 `bench/audio-voix-pcm` (seuils à confirmer au banc) |
| **Aucun craquement** : crête vraie (×4) jamais au-dessus du plafond ; repliement du rééchantillonnage ≤ −100 dB ; aucun saut d'octave à la téléportation ; aucune coupure nette de voix | `AUD-F24`, `AUD-F25`, `AUD-F26`, `CL-11`, `CL-17` | B-AUD-18 `bench/audio-limiteur`, B-AUD-17 `bench/audio-reechantillonnage`, B-AUD-16 `bench/audio-teleportation`, essai `stolen_voice_always_fades` |
| **Son plus réaliste par défaut** : inverse de la distance, air, puissance constante, binaural, occlusion continue avec transmission et diffraction, réverbération par écouteur | `AUD-F13`, `AUD-F18`, `AUD-F23`, `AUD-F27`, `CL-5`, `CL-6`, `CL-18` | B-AUD-6 `bench/audio-propagation`, B-AUD-8 `bench/audio-ordre-ambisonique`, B-AUD-13 `bench/audio-rayons-gpu`, écoutes ABX publiées |
| **Coût au repos quasi nul** : rappel silencieux en moins de 2 µs par période, planificateur sans réveil quand rien ne sonne | `AUD-F8`, `CL-1` | B-AUD-12 `bench/audio-repos` ; essai `idle_planner_never_wakes` |

**La table générale « Unreal fait X ; nous faisons Y ».** Le détail est dans chaque partie.

| Unreal fait (spec) | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| Rendu dans un fil séparé, file de deux blocs de 1024 trames, bloc figé sur macOS (`AUD-F1`, `AUD-F2`) | rendu dans le rappel, bloc lu au matériel, période adaptée aux sous-alimentations (partie 012) | latence ÷ 4 à ÷ 6 (calcul de la partie 012, à mesurer) | B-AUD-1 |
| Voix rendues sur le pool du jeu, attente du décodage (`AUD-F3`, `AUD-F4`) | rendu sur le seul fil du rappel ; décodage d'avance hors du rappel ; une voix en retard se tait seule | aucun trou global | B-AUD-2 |
| Décision des voix à chaque image, tri instable (`AUD-F5`, `AUD-F16`) | planificateur hors de l'image à la cadence de l'audio, tri stable avec hystérésis, journal | zéro ms dans l'image ; aucune permutation | B-AUD-4, essai `voice_choice_is_stable` |
| 32 voix ; sons courts redécodés à chaque lecture (`AUD-F7`) | budget en temps ; sons courts décodés une fois (Q-5) ; voix légères en SIMD | plus de voix pour le même temps | B-AUD-3, B-AUD-19 |
| Seules les boucles se virtualisent (`AUD-F11`) | tout son se virtualise ; le temps se calcule, il ne s'incrémente pas | aucun son perdu, coût d'une entrée de liste | B-AUD-4 |
| Un rayon booléen synchrone toutes les 0,1 s (`AUD-F13`) | rayons groupés sur la carte ou le processeur, filtres à 3 bandes interpolés | occlusion, transmission, diffraction continues | B-AUD-6, B-AUD-13 |
| Une réverbération par appareil (`AUD-F27`) | FDN par écouteur, réglé par rayons ou sondes | écran partagé juste | B-AUD-6 |
| Doppler dans un nœud de graphe, sans borne, depuis l'origine (`AUD-F17`, `AUD-F26`) | Doppler de toute source par lecture à retard variable ; vitesse depuis la position de création ; sauts ignorés | pas d'octave brusque | B-AUD-16 |
| Distance linéaire, panoramique linéaire (`AUD-F23`) | inverse de la distance, air, puissance constante | son plausible sans profil | écoute ABX, essai `default_distance_is_inverse` |
| Interpolation linéaire (`AUD-F24`) | sinc polyphasé (voix), FFT synchrone (cuisson) | repliement ≤ −100 dB | B-AUD-17 |
| Écrêtage dur, marge de −6 dB sur chaque source (`AUD-F25`) | limiteur à crête vraie sur le total, marge sur le total | aucun claquement, plein niveau à peu de voix | B-AUD-18 |
| Taux jamais lu sur macOS, stéréo seule, pas de changement d'appareil (`AUD-F10`, `AUD-F22`) | taux, canaux et changement lus et suivis partout | casque branché en jeu sans coupure | B-AUD-11 |
| Cinq formats dont deux fermés (`AUD-F21`) | Opus seul à l'exécution, PCM pour les très courts | aucune licence fermée | B-AUD-5 |
| Rendu hors temps réel en 16 bits, en-tête de 5 s (`AUD-F28`) | même chaîne, 32 bits flottants, BW64 multipiste, en-tête exact | précision de film | B-AUD-9 |

## 2. Exigences reprises des specs
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### Réponses aux questions
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### Ce qui existe déjà et que ce design réutilise
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### Qui possède quoi
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
### Ce que ce design demande aux autres designs
[011-exigences-reponses-et-existant.md](011-exigences-reponses-et-existant.md)
## 3. Architecture
[012-architecture-fils-et-chemins.md](012-architecture-fils-et-chemins.md)
### 3.1 à 3.9 Crates, modules, étages, latence, périphérique, chemins
[012-architecture-fils-et-chemins.md](012-architecture-fils-et-chemins.md)
### 3.10 à 3.22 Le mélangeur et les voix
[013-melangeur-et-voix.md](013-melangeur-et-voix.md)
### 3.23 à 3.36 L'espace, le mouvement et la propagation
[014-espace-mouvement-et-propagation.md](014-espace-mouvement-et-propagation.md)
### 3.37 à 3.50 Les sons, la cuisson, la musique, le hors temps réel
[015-sons-cuisson-musique-et-hors-temps-reel.md](015-sons-cuisson-musique-et-hors-temps-reel.md)
## 4. API publique
[016-api-commandes-reglages-et-editeur.md](016-api-commandes-reglages-et-editeur.md)

## 5. Modèle d'exécution

Aucun fil n'est créé hors de l'ordonnanceur (`ordonnanceur.md` §3.11, `spawn_dedicated`), sauf le fil
du rappel, que le système ou `cpal` crée : le module l'**attache** en rôle `Peripheral` et lui pose la
classe `RealtimeAudio` (`ordonnanceur.md` §3.23, point 7). Le détail est en partie 012, §3.4.

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| rendu des voix, des bus et de la sortie | le fil du rappel du périphérique, classe `RealtimeAudio` | chaque période du périphérique | lit l'anneau des commandes (`SpscRing`, un producteur), écrit l'anneau des retours ; aucun verrou, aucune allocation, aucun appel au système |
| planification des voix (prise des événements, audibilité, admission, paramètres, propagation interpolée) | fil dédié `t3dd-audio-plan` (`spawn_dedicated`, rôle `Peripheral { clock: false }`, classe `audio.thread.plan_class`, défaut `Critical`) | tous les `audio.plan.period` (défaut : une période du périphérique, bornée à 2 à 10 ms), seulement si une entrée a changé | il est le seul producteur de l'anneau des commandes ; il lit la publication par pas de l'étage de sortie « audio » de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (A7.4) |
| calcul des émetteurs nombreux (plus de `audio.plan.parallel_min` émetteurs touchés) | tâches de l'ordonnanceur, bande `Immediate` de la famille de service, demandées par le planificateur | dans un cycle de planification | le planificateur attend leur fin (aucun fil temps réel n'attend) |
| décodage d'avance (sons compressés et diffusés) | travaux de fond en pas (`JobTask`), classe `Prompt` | dès qu'une voix demande des échantillons au-delà de son avance | un anneau d'échantillons par voix, un producteur (la tâche), un lecteur (le rappel) |
| préparation d'un son (décodage complet d'un son court, rééchantillonnage au taux du périphérique) | travaux de fond en pas, `RuntimeKind::prepare` de 017 | au chargement du paquet ; au changement de taux | sortie possédée, publiée au point de service |
| rayons de propagation | carte : passe de calcul de fond sur la scène de rayons ; processeur : requêtes groupées de la physique | à la cadence propre de chaque émetteur (partie 014, §3.31) | résultats versionnés, lus par le planificateur au cycle suivant, jamais attendus |
| prise des événements du jeu | système `audio.intake` du graphe de pas, une copie par événement dans un anneau | à la publication du pas | `BoundedQueue` vers le planificateur ; O(événements), aucun calcul de voix |
| ouverture et réouverture du périphérique | fil dédié `t3dd-audio-device` (rôle `Peripheral`, classe `Prompt`) | au démarrage, à un changement d'appareil, à une commande | il prépare le flux neuf puis échange par l'anneau ; le rappel ancien finit par un fondu |
| mesure de sonie, mètres des bus | tâche de fond à la cadence de l'éditeur ou de la commande qui lit | seulement si un lecteur est abonné | copie des blocs du bus par un anneau ; zéro coût sans lecteur |

**Place dans l'enchaînement simulation, rendu, carte (D3).** L'audio lit la publication du pas N quand
le pas N+1 calcule déjà ; il ne bloque ni la simulation ni le rendu. Le rendu des images et le rendu du
son n'ont **aucun point d'attente commun**.

## 6. Mémoire

- **Rappel** : tout est réservé à l'ouverture du flux, pour la période maximale déclarée par le
  périphérique (`audio.device.max_period_frames`, règle lue) : tampons de bus, états des voix, états
  des effets. Aucune allocation ensuite (EX-7, C-2).
- **États des voix** : une réserve de `audio.voices.slots` emplacements (défaut : règle sur le budget,
  partie 013 §3.14), en tableaux séparés par champ (SoA) alignés sur 64 octets ; une voix complète
  coûte au plus 24 Kio (HRTF partitionnée, filtres, historique du retard), une voix légère 512 octets,
  une voix virtuelle 64 octets côté planificateur et rien côté rappel.
- **Commandes** : anneau de `audio.render.command_capacity` cases de 48 octets (défaut 4 096, 192 Kio) ;
  retours : `audio.render.feedback_capacity` cases de 32 octets (défaut 4 096).
- **Sons décodés** : budget `audio.resident.budget_bytes` (défaut : règle 1/256 de la mémoire physique
  lue, borné à 8 Mio et 2 Gio), compte mémoire `audio.resident` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; au-delà, un son décodé
  redescend en forme compressée, le moins récemment déclenché d'abord (partie 015, §3.38).
- **Morceaux diffusés** : le budget `Cpu` du client « sons » de 017 (§3.31), dimensionné pour
  `stream.sound.min_voices` voix.
- **Propagation** : tampons de rayons réservés par lot (`audio.propagation.rays_per_batch`), sur la carte
  ou en mémoire ; histogrammes énergie-temps par écouteur, `audio.reverb.etc_bins` × `audio.reverb.etc_bands` cases
  (défaut 32 × 8, 1 Kio en `f32`).
- **Durée de vie** : l'audio ne détruit jamais ce qu'il a reçu (T-AUD-2) : un programme de mixage
  remplacé, un son déchargé, un état de voix repartent par l'anneau des retours et sont rendus côté
  planificateur, au point de service suivant. Aucun `Rc`, aucun `Arc` dans les données de jeu (D1).
- **Au repos** : rien n'est alloué, rien n'est calculé ; le rappel remplit des zéros par un chemin
  court ; le planificateur dort (partie 012, §3.8).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Émetteurs, écouteurs, zones : composants de l'ECS ; sons joués : poignées générationnelles (`SoundHandle`, faite par `define_handle!` sur `RawHandle` du socle) dans une réserve du module ; aucun `Rc` ni `Arc` ; un asset déchargé pendant une lecture ne casse rien : la voix tient une poignée, le planificateur la tait par un fondu (contre `AUD-F12`, `CL-14`) | essai `unloaded_sound_fades_out` ; revue (aucun `Arc` dans `t3dd_audio`) |
| D2 | oui | Aucune logique de voix dans le graphe d'image : le planificateur a son fil, les émetteurs nombreux passent par les tâches de service ; le rendu n'attend aucune tâche du jeu (contre `AUD-F3`, `AUD-F5`) | essai `no_voice_logic_in_frame_graph` ; B-AUD-2 |
| D3 | oui | L'audio lit la publication du pas N pendant le pas N+1 ; aucun point d'attente commun avec le rendu | revue du graphe ; essai `audio_reads_published_step` |
| D4 | oui | Rappel, commandes, planificateur : zéro allocation après l'ouverture ; réserves fixes ; commandes en petites structures copiables (contre `AUD-F6`) | essais `render_callback_allocates_nothing`, `plan_cycle_allocates_nothing` (allocateur qui compte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; `rtsan` en essai (option de test) ; C-2 |
| D5 | oui | Événements sonores, bus, graphes : données cuites lues en place ; réglages par la réflexion à la compilation | revue ; essai `sound_event_reads_in_place` |
| D6 | oui | Un seul pipeline de calcul, celui de `A/shaders/acoustic_rays.slang` (rayons de fond sur la carte) : il entre dans la liste cuite des pipelines du module (018, F-14), se compile au chargement, avant le premier rayon, par la chaîne de `013-shaders-et-pipelines` ; aucune compilation en jeu | essai `acoustic_rays_compiled_at_load` ; C-3 (compteur de compilations immobile après le chargement) |
| D7 | non | Sans objet : ce système ne dessine pas ; les vues de diagnostic de l'éditeur passent par les outils de l'éditeur | — |
| D8 | oui | La passe de rayons sur la carte est déclarée au graphe de rendu ; ses lectures sont différées (`gpu.md` §3.13), jamais attendues | essai `ray_results_never_awaited` |
| D9 | oui | Graphe sonore et événements en données compilées vers notre programme de nœuds, jamais interprétés nœud par nœud | essai `sound_graph_compiles_to_program` |
| D10 | oui | Rechargement à chaud d'un son, d'un événement ou d'un bus par permutation (017, `RuntimeKind::swap`) ; un programme de mixage neuf s'échange sans coupure | essai `bus_reload_without_click` ; `bench/rechargement` (017) |
| D11 | non | Sans objet : le mode Play est à P8 ; l'aperçu sonore de l'éditeur vit dans son processus d'aperçu | — |
| D12 | oui | Positions en `f64` du monde ramenées relatives à l'écouteur avant tout calcul en 32 bits (DEC-330) ; plusieurs écouteurs ; son de présentation, jamais d'autorité (T-AUD-14) ; serveur dédié : module absent | essais `far_world_positions_stay_exact`, `audio_absent_on_dedicated_server` |
| D13 | oui | Décodage et lecture du disque toujours en fond, en avance ; un retard ne tait qu'une voix, signalé (contre `AUD-F4`, `AUD-F14`) | essai `late_decode_silences_one_voice` ; B-AUD-2 |
| D14 | oui | Six crates, aucun générique dans leurs API publiques (traits objets, identifiants) ; les ponts natifs en crates-frontière séparées | revue ; C-1 |
| D15 | oui | Rendu dans le rappel, bloc lu au matériel, commandes datées à l'échantillon, budget de latence publié (contre `AUD-F1`, `AUD-F2`, `AUD-F15`) | B-AUD-1, `audio.latency.get` |
| D16 | oui | Rien ne sonne : rappel en chemin court, planificateur endormi, propagation arrêtée ; un émetteur immobile garde ses paramètres sans calcul (contre `AUD-F8`) | B-AUD-12 ; essai `idle_planner_never_wakes` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `AUD-F1` latence longue cadencée par blocs | budget chiffré par étage (partie 012, §3.6) ; rendu dans le rappel ; commandes datées | B-AUD-1 |
| `AUD-F2` réglages de latence ignorés sur macOS | période demandée au matériel et relue ; réglage honoré ou refus dit ; aucun réglage du système touché | essai `period_setting_is_honoured_or_refused` ; B-AUD-1 |
| `AUD-F3` rendu sur le pool du jeu | le rappel ne lance aucune tâche et n'en attend aucune | essai `render_waits_on_nothing` |
| `AUD-F4` décodage qui bloque le mélange | décodage d'avance en fond ; sous-alimentation d'une voix = silence de cette voix, compté | essai `late_decode_silences_one_voice` |
| `AUD-F5` logique de voix liée à l'image | fil de planification propre, cadence de l'audio | essai `no_voice_logic_in_frame_graph` |
| `AUD-F6` allocations sur le chemin chaud | réserves, commandes copiables | essais d'allocation (C-2) |
| `AUD-F7` redécodage des sons courts | décodés une fois (Q-5) | B-AUD-19 |
| `AUD-F8` coût fixe quand rien ne joue | chemin court du rappel, planificateur endormi, mode repos | B-AUD-12 |
| `AUD-F9` rappel non strictement temps réel | aucun verrou, aucune remise à zéro inutile, aucun journal, aucun signal au système dans le rappel | essai `render_callback_takes_no_lock` ; revue du rappel |
| `AUD-F10`, `AUD-F22` macOS incomplet | taux, canaux, appareils et changements lus et suivis ; multicanal | B-AUD-11 ; essai `device_change_keeps_mix` |
| `AUD-F11` virtualisation partielle | tout son virtualisable | essai `short_sound_virtualises_and_returns` |
| `AUD-F12` couplage aux objets assets | poignées, mélangeur qui possède ses données | essai `unloaded_sound_fades_out` |
| `AUD-F13` occlusion rudimentaire | rayons groupés, 3 bandes, diffraction, interpolation | B-AUD-6, B-AUD-15 |
| `AUD-F14` famine de flux en silence | morceau suivant demandé à l'avance (017, classe `Blocking` au seuil) ; famine comptée et dite | essai `stream_starvation_is_counted` |
| `AUD-F15` départ au bloc | départ à l'échantillon, sous-bloc coupé à la date | essai `start_is_sample_accurate` |
| `AUD-F16` tri instable, seuil binaire | tri stable, clé stable, hystérésis ; aucun seuil dépendant du remplissage | essai `voice_choice_is_stable` |
| `AUD-F17` Doppler dans un nœud, 330 m/s en dur | propriété de toute source ; vitesse du son réglée et calculée de la température | essai `doppler_on_every_moving_source` |
| `AUD-F18` écouteur unique par son | deux modes, choisis par le jeu (DEC-297) | essai `per_player_mix_renders_each_listener` |
| `AUD-F19` admission non atomique | admission notée, rien d'écrit si refus, délais sur l'horloge du jeu | essai `refused_sound_writes_nothing` |
| `AUD-F20` horloges quantifiées sous verrou | horloges dans le rappel, état publié sans verrou | essai `music_clock_takes_no_lock` |
| `AUD-F21` cinq formats, deux fermés | Opus seul et PCM ; décodeur Rust sûr | B-AUD-5 |
| `AUD-F23` défauts spatiaux peu réalistes | inverse, air, puissance constante, envois de réverbération physiques | essai `default_distance_is_inverse` ; écoute ABX |
| `AUD-F24` interpolation linéaire | sinc polyphasé, FFT synchrone | B-AUD-17 |
| `AUD-F25` écrêtage dur | limiteur à crête vraie | B-AUD-18 |
| `AUD-F26` Doppler sans borne, depuis l'origine | vitesse depuis la création, sauts ignorés, hauteur bornée par réglage | B-AUD-16 |
| `AUD-F27` fondus sur l'horloge du système, réverbération unique | fondus sur l'horloge du jeu ; FDN par écouteur | essai `zone_fade_follows_game_clock` |
| `AUD-F28` hors temps réel en 16 bits | 32 bits flottants, BW64, en-tête exact | B-AUD-9 |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 012, §3.9).
Identifiants de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-AUD-1` mélangeur à nous sur `cpal` sans `realtime` | MUST | oui | partie 013 ; `cpal` 0.18.2 sans option (§10) | mesurable |
| `T-AUD-2` files sans attente un-à-un, l'audio ne détruit rien | MUST | oui | `SpscRing` du socle (existe) ; retours par anneau (partie 013, §3.12) | mesurable |
| `T-AUD-3` rendu dans le rappel, bloc lu, appareil changé sans coupure, classe temps réel | MUST | oui | parties 012 et 013 ; dossier d'`unsafe` en §10 | mesuré ici (CoreAudio) ; autres conçus |
| `T-AUD-4` commandes datées, horloge du périphérique qui fait foi, dérive corrigée au départ des sons | MUST | oui | partie 012, §3.5 ; partie 013, §3.12 | mesurable (B-AUD-10) |
| `T-AUD-5` Opus, décodeurs Rust sûrs, segments dans le conteneur | MUST | oui | parties 015 et 011 (Q-5) ; banc B-AUD-5 | mesurable |
| `T-AUD-6` spatial hybride HRTF et ambisonique MagLS, SOFA | MUST | oui, en partie | HRTF directe et binaural structurel léger par défaut ; ambisonique et MagLS en module au choix (DEC-297 : « en option ») ; écart dit en §13 (partie 017) | mesurable |
| `T-AUD-7` objets de plateforme par les API du système | SHOULD | oui | module `audio_objects`, qui s'allume seul là où le système l'offre ; partie 012, §3.9 | conçu sans être mesuré |
| `T-AUD-8` propagation en trois niveaux | MUST | oui | partie 014 ; FDN réglé par paramètres, jamais somme pondérée de filtres fixes (DEC-337) | mesurable (processeur) ; carte selon les structures de P10 |
| `T-AUD-9` audio sur carte seulement pour ce qui tolère un bloc de retard | SHOULD | oui | rayons et cuisson des sondes sur la carte ; mixage, limiteur, décodage sur le processeur | mesurable |
| `T-AUD-10` milliers de voix, audibilité hors du rappel, trois niveaux, SIMD | MUST | oui | partie 013, §3.15 à §3.19 ; bus de zone pour les foules | mesurable |
| `T-AUD-11` mixage en données, ducking, chaîne latérale, sonie, limiteur | MUST | oui | partie 013, §3.13 ; partie 015, §3.44 ; ducking par bandes | mesurable |
| `T-AUD-12` outils à nous dans l'éditeur, auditeur, rechargement | MUST | oui | partie 016, « Dans l'éditeur » | mesurable |
| `T-AUD-13` musique interactive, horloge en échantillons | SHOULD | oui | partie 015, §3.46 | mesurable |
| `T-AUD-14` son de présentation, clé stable, jamais d'autorité | MUST | oui | partie 013, §3.17 ; serveur dédié sans module | mesurable |
| `T-AUD-15` rendu hors temps réel déterministe, multipiste, IAMF | SHOULD | oui | partie 015, §3.48 à §3.50 ; LTC au design du film | mesurable |
| `T-AUD-16` mode repos, latence annoncée lue | SHOULD | oui | partie 012, §3.8 | mesurable |
| `T-AUD-17` module `voice` | SHOULD | non ici | réseau (P9) ; ce design lui offre une source générée et le chemin spatial | — |
| `T-AUD-18` synthèse procédurale | NICE | plus tard (après lecture de US 12,243,510 par le conseil) | le graphe sonore (partie 015, §3.45) en offre les briques | — |
| `T-LAT-7` fil audio dédié, tampons courts | SHOULD | oui | le rappel du périphérique, classe `RealtimeAudio` | mesuré ici |
| `T-IA-7` graphe de zones partagé avec l'audio | SHOULD | oui (lecture) | partie 014, §3.31 | conçu |
| `T-WEB-17` audio sur `AudioWorklet` à l'export | SHOULD | oui (export) | « Export web » ci-dessous | — |
| `T-CPU-2` SIMD | MUST | oui | noyaux de mixage, filtres, convolution par `wide` (clé existante) | mesurable |
| `T-NON-22`, `T-NON-23`, `T-NON-24` | — | respectées | aucune dépendance MPL ; voies hors des revendications (partie 014, §3.36) ; rien de l'audio final sur la carte | — |

### État de l'art

Règle : DEC-070, DEC-313. Les études du dossier ont fait la recherche le 2026-11-18 et le 2026-12-18 ; ce
design la reprend et l'a complétée le 2026-12-18 (points neufs marqués ★).

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| ★ Décodeur et codeur Opus en Rust pur, proches de libopus : décodage CELT stéréo 128 kb/s à 532 fois le temps réel (libopus : 615), SILK à 985 fois, codage plus rapide que libopus | `opus-pure` 0.2.6 (2026-11-30, BSD-3-Clause), README lu sur crates.io le 2026-12-18 ; Apple M1 Pro | décodeur Rust sûr à la vitesse du C ; codeur pour la cuisson sans pont natif | oui, au banc | B-AUD-5 (conformité RFC 8251, débit, octets identiques entre ARM et x86-64) |
| ★ Second décodeur Opus en Rust : 0,67 du temps de décodage de libopus 1.6.1 (moyenne de 28 scénarios, Apple M4 Pro) | `opus1` 0.3.0 (2026-10-29, BSD-3-Clause), dépôt `RealEffect/opus1`, mesure du 2026-10-18 | décodage plus rapide que le C | oui, au banc | B-AUD-5 |
| ★ Le pré-roulement d'Opus : 80 ms à décoder avant tout point de recherche | RFC 7845 §4.6 (avril 2016), lu le 2026-12-18 | prouve le coût d'une reprise d'un son compressé (Q-5) | oui (règle) | essai `compressed_resume_preroll_is_planned` |
| ★ Coût du décodage par rapport au PCM : 64 voix, « DSP with Vorbis » 6,88 %, FADPCM 3,10 %, PCM 1,59 % **du processeur pour le DSP** (unité de FMOD : temps du mélange rapporté à la durée du bloc) | FMOD Engine 2.04.01, « Platform Details, Windows », texte vu dans un résultat de recherche le 2026-12-18 (la page n'a pas pu être ouverte directement) ; source secondaire : VoxBooster, d'après le manuel 2.03 ; Intel i7 860, Windows 7 | le décodage domine le coût d'une voix (Q-5) | oui (règle) | B-AUD-19 |
| ★ Décompresser au chargement les petits sons pour éviter le coût de décodage en jeu ; mémoire ×10 pour Vorbis | Unity 7000.0, « Audio Clip Import Settings reference » (mise à jour d'octobre 2026, lue le 2026-12-18) | confirme la forme « décodé » pour les courts (Q-5) | oui | B-AUD-19 |
| ★ `cpal` 0.18.2 sans `realtime` : Windows pose seulement `THREAD_PRIORITY_TIME_CRITICAL`, ALSA ne pose rien | source de `cpal` au tag `v0.18.2` (`src/host/wasapi/stream.rs`, `src/host/alsa/mod.rs`), lu le 2026-12-18 | prouve le besoin de notre classe temps réel (MMCSS, FIFO, rtkit) | oui | B-AUD-2 |
| Groupes de travail audio d'Apple : le fil de rendu du cadre audio y est déjà ; un fil auxiliaire doit le rejoindre | Apple, « Understanding Audio Workgroups » ; WWDC20 session 10224 (`008-…` §21.1) | rendre dans le rappel ne demande aucune pose sur Apple | oui | B-AUD-20 |
| Limiteur à filtre de maximum glissant, sortie jamais au-dessus du seuil | Hämäläinen, DAFx 2002 (`008-…` §19.2) | aucun dépassement | oui | B-AUD-18 |
| Crête vraie par suréchantillonnage ×4, sous-lecture 0,554 dB | ITU-R BS.1770-5, 2023-11-22 (`008-…` §19.1) | plafond garanti | oui | B-AUD-18 |
| Doppler par ligne à retard variable, retard interpolé linéairement entre deux mises à jour | Acta Acustica, 2024-02-16 (`008-…` §18.2) | aucun tremblement ni exagération de hauteur | oui | B-AUD-16 |
| Interpolateur sinc fenêtré contre le repliement | DAFx 2022 article 9 ; JASMP 2024-10-03 (`008-…` §18.2) | repliement supprimé | oui | B-AUD-17 |
| Rééchantillonneur FFT synchrone, repliement −233 dB | rapport tiers du 2026-07-27 (`008-…` §18.1) | cuisson et changement de taux sans perte | oui | B-AUD-17 |
| MagLS pour le rendu binaural de l'ambisonique | Engel, Goodman, Picinali, Acta Acustica 2022-01-26 (`008-…` §17.1) | externalisation modélisée > 0,9 dès l'ordre 3 | oui (module au choix) | B-AUD-8 |
| Hybride rayons d'ordre bas et FDN pour la queue | DAFx 2025 article 17 (`007-…` §13.1) | réverbération proche de l'enregistrement | oui | B-AUD-6 |
| Filtres d'atténuation du FDN : égaliseur à 12 bandes, 38 % des opérations d'une référence à 31 bandes | Ibnyahya et Reiss, DAFx 2025 article 54 (`007-…` §13.1) | plus de voix avec réverbération | oui | B-AUD-6 |
| Lancer de rayons du son sur la carte avec la scène du rendu | Snowdrop (GDC 2025 ; Digital Foundry 2023-12-17 ; Massive 2024-04-04) (`007-…` §12.1) | obstruction « presque gratuite » | oui (DEC-337) | B-AUD-13 |
| Convolution longue sur la carte, temps réel au bloc de 128 | arXiv 2509.04390, 2025-09-04 (`007-…` §13.2) | queues longues sans coût du processeur | plus tard : après B-AUD-7 ; le FDN suffit par défaut | B-AUD-7 |
| Champs latents réciproques (sondes de 14 Mio au lieu de 182 Gio) | arXiv 2602.06937, 2026-02-06 (`007-…` §12.3) | sondes compactes | plus tard : seulement avec une vérité terrain par rayons, banc d'abord | B-AUD-14 |
| Élimination par sonie et regroupement des sources | Tsingos et al., SIGGRAPH 2004 ; Gallo et al., ICAD 2005 (`008-…` §16.1) | milliers de sources | oui pour l'élimination par niveau ; regroupement après lecture des brevets | B-AUD-21 |
| Modèle structurel binaural (retard entre oreilles et ombre de la tête) | Brown et Duda, « A structural model for binaural sound synthesis », IEEE TSAP, 1998 (article public) `[texte non relu le 2026-12-18 ; formule à vérifier au lot]` | binaural à coût d'un filtre pour les voix légères | oui | B-AUD-3 |
| Panoramique VBAP à puissance constante pour plus de deux haut-parleurs | Pulkki, « Virtual Sound Source Positioning Using Vector Base Amplitude Panning », JAES 45(6), 1997 `[texte non relu le 2026-12-18]` | sorties 5.1, 7.1, 7.1.4 | oui | essai `vbap_power_is_constant` |
| Absorption de l'air selon la température et l'humidité | ISO 9613-1:1993 `[norme payante, texte non relu ; coefficients à vérifier au lot contre une source ouverte]` | son lointain plausible par défaut | oui | essai `air_absorption_matches_reference_table` |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md`. Le dossier de cette spec ne contient aucune étude de Trillion3D.
L'étude voisine `../367-sequenceur-et-navigation/` décrit le son de son séquenceur ; on en prend des
notions.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Une voix par son de séquence, resynchronisée au-delà de 0,5 s d'écart (`367-…` partie 002, §3.3) | dépassé : un son de séquence est daté sur `SequenceTime` et part à l'échantillon ; aucune dérive à corriger | essai `sequence_sound_starts_on_sample` |
| S16 : le son dérive, ou une courbe de hauteur est lue comme une dérive | dépassé : la position d'une voix se calcule depuis sa date de départ et sa hauteur intégrée, jamais comparée à l'horloge du monde | essai `pitch_curve_is_not_drift` |
| Le son suit la pause et la dilatation du temps du monde | retenu : chaque bus déclare s'il suit le temps du jeu (EX-13) | essai `game_pause_keeps_ui_bus` |
| Volume d'un son de 0 à 4 en gain linéaire | dépassé : gains en décibels, bornes en réglage | C-9 |

### Export web

Le moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| rappel du périphérique et mélangeur | réduite | chemin 2 : le mélangeur dans un `AudioWorklet` de 128 trames, anneau sans attente (T-WEB-17) ; chemin 1 : demandes à Trillion3D (T-WEB-21) |
| classe temps réel | perdue | le navigateur la donne à son fil audio |
| binaural | gardée | notre HRTF dans le chemin 2 ; `PannerNode` en HRTF dans le chemin 1 |
| propagation par rayons sur la carte | réduite | repli sur le processeur, rayons moins nombreux ; avertissement |
| décodage Opus | gardée | décodeur Rust en WebAssembly, ou décodeur du navigateur (chemin 1) |
| rendu hors temps réel, export BW64, IAMF | perdue | outils de l'éditeur seulement |
| objets de plateforme | perdue | sortie stéréo du navigateur |

## 9. Surface de commande
[016-api-commandes-reglages-et-editeur.md](016-api-commandes-reglages-et-editeur.md)
### Réglages
[016-api-commandes-reglages-et-editeur.md](016-api-commandes-reglages-et-editeur.md)
### Dans l'éditeur
[016-api-commandes-reglages-et-editeur.md](016-api-commandes-reglages-et-editeur.md)

## 10. Stack et dépendances

`t3dd_audio` dépend de `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_collections`, `t3dd_tasks`,
`t3dd_topology`, `t3dd_journal`, `t3dd_settings`, `t3dd_command`, `t3dd_frame`, `t3dd_ecs`,
`t3dd_module`, `t3dd_asset`, `t3dd_streaming`, `t3dd_audio_dsp`, `t3dd_audio_codecs`, `t3dd_audio_bridge`,
et, par options du module, de `t3dd_physics` (rayons sur le processeur) et `t3dd_renderer` (rayons sur la
carte). `t3dd_audio_dsp` dépend seulement de `t3dd_base`, `t3dd_math` et `wide`. `t3dd_audio_cook`
dépend de `t3dd_cook`, `t3dd_asset`, `t3dd_audio_dsp`, `t3dd_audio_codecs`.

**Choix entre candidates (DEC-102).**

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| sortie et entrée des périphériques, toutes plateformes (P6) | `cpal` 0.18.2 sans option : CoreAudio, WASAPI, ALSA, NDK, Web | écrire chaque couche du système | cinq couches de système à écrire et tenir ; `cpal` retenu (DEC-185) |
| décodeur Opus en Rust sûr (P6, réseau en P9) | `opus-pure` 0.2.6 (décodeur et codeur) | `opus1` 0.3.0 ; `opus-decoder` 0.1.1 | le banc B-AUD-5 tranche ; s'il n'en garde aucun, nous écrivons le nôtre d'après la RFC 6716 (DEC-187) |
| codeur Opus de la cuisson (P6) | `opus-pure` 0.2.6, Rust pur | libopus 1.6.1 par pont natif (DEC-332), `t3dd_opus_encode_bridge` | le banc choisit : qualité, débit, octets identiques entre ARM et x86-64 (DEC-328) |
| import de Vorbis et FLAC (cuisson seulement) | `lewton` 0.10.2, `claxon` 0.4.3 (plus mis à jour, épinglés et couverts par nos essais) | aucun | lecture des fichiers seulement, hors du jeu livré |
| conteneur Ogg (import, cuisson) | `ogg` 0.9.2 | lecture à nous | — |
| rééchantillonnage synchrone (cuisson, changement de taux) | `rubato` 5.1.1 (FFT synchrone) | à nous | l'interpolateur des voix est à nous (`t3dd_audio_dsp`) : il change de rapport à chaque échantillon |
| FFT (HRTF partitionnée, convolution) | `realfft` 3.5.1 sur `rustfft` 6.4.1 | `fft-convolver` 0.4.0 | `fft-convolver` tire `rtsan-standalone` en dépendance normale : écarté du rappel ; notre convolution partitionnée sur `realfft` |
| lecture des fichiers SOFA | `sofar` 0.4.1 | lecture à nous de HDF5 | `sofar` avec ses options éteintes (`realfft`, `ringbuf`, `rubato`) |
| sonie BS.1770 | `ebur128` 0.1.11 hors du rappel | à nous | conformité à BS.1770-5 non lue : notre mètre écrit d'après la norme si le banc échoue |
| SIMD portable | `wide` 1.8.0 (clé existante, 1.7.1 épinglée) | `pulp` 0.22.3 | `wide` retenu : déjà dans l'espace de travail |
| classe temps réel sous Linux | `thread-priority` 3.1.1 (FIFO), puis `rtkit` par `zbus` 6.7.0 | appels du système | Rust sûr pour les deux ; aucun `unsafe` sous Linux |
| classe temps réel sous Windows | `windows` 0.101.0 (MMCSS « Pro Audio ») dans `t3dd_audio_bridge` | `thread-priority` (pas de MMCSS lu) | crate-frontière (ci-dessous) |

**Licences, sur toute la chaîne, avec les options retenues** (DEC-061). Lu sur crates.io le 2026-12-18 ;
la chaîne complète se vérifie par `cargo deny` au lot qui ajoute la clé.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `cpal` | 0.18.2 | aucune (`default` est vide) ; **jamais** `realtime`, `realtime-dbus`, `asio`, `jack` | Apache-2.0 | macOS et iOS : `coreaudio-rs` (MIT ou Apache-2.0), famille `objc2` (Zlib ou Apache-2.0 ou MIT), `mach2` ; Windows : `windows` 0.101 (MIT ou Apache-2.0) ; Linux : `alsa` 0.12.2 (Apache-2.0 ou MIT), `alsa-sys`, `libc` ; Android : `ndk` 0.9.0, `ndk-context`, `jni`, `num-derive`, `num-traits` ; tous `dasp_sample` (MIT ou Apache-2.0) | admise ; `audio_thread_priority` (MPL-2.0) n'est tiré que par `realtime`, que ce design n'allume pas : `cargo deny list` le vérifie au lot `audio-squelette` |
| `opus-pure` | 0.2.6 | défaut | BSD-3-Clause | aucune dépendance | admise, au banc |
| `opus1` | 0.3.0 | sans `libm`, sans `portable-atomic` | BSD-3-Clause | aucune avec ces options | admise, au banc |
| `opus-decoder` | 0.1.1 | défaut | MIT ou Apache-2.0 | `thiserror` | admise, au banc |
| `lewton` | 0.10.2 | `default-features = false` (aucune option : ni `ogg` 0.8 en double, ni `futures` 0.1, ni `tokio-io` 0.1) ; le conteneur se lit par `ogg` 0.9.2, à nous de le relier | MIT ou Apache-2.0 | `byteorder` 1.5.1 (Unlicense ou MIT : la branche MIT passe), `tinyvec` 1.13.3 (Zlib ou Apache-2.0 ou MIT) ; lu sur crates.io le 2026-12-18 | admise (cuisson seulement) |
| `claxon` | 0.4.3 | défaut | Apache-2.0 | aucune | admise (cuisson) |
| `ogg` | 0.9.2 | défaut | BSD-3-Clause | `byteorder` | admise (cuisson) |
| `rubato` | 5.1.1 | `fft_resampler` (tire `realfft`, `num-complex`) | MIT ou Apache-2.0 | `audioadapter`, `audioadapter-buffers` (MIT ou Apache-2.0), `num-integer`, `num-traits`, `visibility`, `windowfunctions` (MIT) | admise |
| `realfft` | 3.5.1 | défaut | MIT | `rustfft` (MIT ou Apache-2.0) | admise |
| `sofar` | 0.4.1 | sans options | MIT ou Apache-2.0 | `arrayvec`, `bitflags`, `log`, `miniz_oxide`, `thiserror`, `winnow` | admise |
| `ebur128` | 0.1.11 | défaut | MIT | `bitflags`, `dasp_frame`, `dasp_sample`, `smallvec` | admise |
| `thread-priority` | 3.1.1 | défaut | MIT | `bitflags`, `cfg-if`, `libc`, `log`, `rustversion`, `windows` | admise |
| `zbus` | 6.7.0 | `default-features = false`, `features = ["default-rt", "proxy"]` (client par mandataire, exécuteur interne `zruntime` : aucun `tokio`, aucun service, aucun `tracing`) ; Linux seulement (`[target.'cfg(target_os = "linux")']`) | MIT | `zbus_macros` 6.7.0, `zbus_utils` 6.2.0, `zcheapstr` 1.4.0, `zruntime` 0.2.5, `zocket` 0.2.1, `endi` 1.1.1, `winnow` 1.0.5 (MIT) ; `serde`, `serde_repr`, `futures-core`, `ordered-stream`, `async-trait`, `uuid`, `hex`, `bitflags`, `libc` (MIT ou Apache-2.0) ; lu sur crates.io le 2026-12-18 | admise ; `cargo deny` le confirme au lot `audio-priorite-temps-reel` |
| `objc2-core-audio` | 0.3.2 | `AudioHardware` (lecture de la source de données de l'appareil) | Zlib ou Apache-2.0 ou MIT | famille `objc2` (même licence), déjà tirée par `cpal` | admise, dans `t3dd_audio_bridge` seulement |
| `windows` | 0.101.0 (famille déjà tirée) | `Win32_Media_Multimedia`, `Win32_System_Threading` | MIT ou Apache-2.0 | dans la liste blanche | admise, dans la crate-frontière seulement |
| `rtsan-standalone` | 0.3.0 | option de test seulement | Apache-2.0 | à lire au lot | admise en essai, jamais dans le jeu livré |
| `kira`, `firewheel`, `symphonia`, `audio_thread_priority`, `assert_no_alloc` | — | — | MPL-2.0 (chaîne) ou BSD-1-Clause | — | **refusées** (DEC-061, DEC-185) |

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_audio_bridge` (neuve, couche 2) ; lot `audio-priorite-temps-reel` ; sa ligne de `tools/frontieres-autorisees.txt` est **demandée** à l'agent qui conduit (DEC-086) | Windows : service multimédia (`AvSetMmThreadCharacteristicsW`, `AvRevertMmThreadCharacteristics`) par `windows` 0.101 ; Apple : `os_workgroup_join` et `os_workgroup_leave` (fils auxiliaires seulement, éteints par défaut) et lecture de la forme de sortie (casque ou haut-parleurs) par `objc2-core-audio` 0.3.2 ; Windows : facteur de forme du point de sortie | 2026-12-18 : `thread-priority` 3.1.1 (pas de MMCSS ni de groupe de travail dans sa page) ; `audio_thread_priority` (MPL-2.0, refusée) ; `kessel-audio` et `NeuralAmpModeler-rs` (docs.rs, lus le 2026-12-18) : la pose de groupe de travail y est en `unsafe` interne, liée à leur moteur, pas une crate séparée ; recherche « rust crate os_workgroup_join audio workgroup » : aucune crate sûre ; `objc2-core-audio` : les appels de propriété sont `unsafe` | MMCSS et groupes de travail sont des appels du système sans enveloppe sûre publiée ; sous Linux, Android et le web, aucune pose `unsafe` n'est nécessaire (Linux : `thread-priority` et `zbus`, Rust sûr ; Android : le système pose ; web : le navigateur) | `promote_mmcss(task: ProAudio) -> MmcssGuard`, `revert_mmcss` ; `join_device_workgroup(device) -> WorkgroupGuard`, `leave` ; `output_form(device) -> OutputForm` |
| `t3dd_opus_encode_bridge` (neuve, couche 5, outil de cuisson ; **livrée seulement si libopus gagne le banc**, sinon jamais écrite, DEC-131) | libopus 1.6.1 (C, BSD-3-Clause) compilée par `cc`, en virgule fixe (`FIXED_POINT`) pour des octets identiques entre architectures | 2026-12-18, crates.io : `opus-pure` 0.2.6 (codeur Rust pur, BSD-3-Clause, README : codage plus rapide que libopus 1.6.1 sur M1 Pro) ; `opus1` 0.3.0 (codeur Rust pur, BSD-3-Clause, dépôt `RealEffect/opus1` : codage à 0,57 du temps de libopus 1.6.1, M4 Pro, mesure du 2026-10-18) ; `tphakala/go-opus` (Go, hors sujet) ; recherche « Opus decoder speed benchmark … libopus 1.5 » ; DEC-332 permet le pont natif dans le cuiseur | les deux codeurs Rust sont la voie sans `unsafe` et passent d'abord à B-AUD-23 ; aucun ne publie l'identité des octets entre ARM et x86-64 (exigée par DEC-328) ; le pont n'existe que si les deux échouent à cette identité ou à l'écoute | `encode_frame`, `set_bitrate`, `set_complexity` |

Les crates tierces à `unsafe` interne admises : `cpal` (couches du système), `realfft` et `rustfft` (SIMD),
`opus-pure` ou `opus1` (noyaux SIMD), `wide` ; chacune est publiée, testée par son auteur et tenue par des
millions de téléchargements (sauf `opus1` : 15 843 ; le banc de conformité la juge).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Un fil de rendu séparé du rappel, file de deux blocs (comme Unreal) | isole le rappel d'un rendu lourd | ajoute au moins un bloc de latence (`AUD-F1`) ; DEC-185 tranche pour le rappel ; le lourd va en fond, pas dans un second fil temps réel |
| Rendre les voix en parallèle sur le pool du jeu | plus de cœurs | dépend de la charge du jeu (`AUD-F3`) ; le SIMD des voix légères suffit ; un fil auxiliaire temps réel n'existe que si B-AUD-20 le justifie |
| `kira` ou `firewheel` en dépendance | moteurs Rust prêts | `triple_buffer` sous MPL-2.0 (DEC-061, DEC-185) |
| `cpal` avec `realtime` | priorité temps réel offerte | `audio_thread_priority` sous MPL-2.0 |
| Décoder les sons courts à chaque lecture (comme Unreal) | économise la mémoire | le décodage domine le coût d'une voix ; une reprise exige 80 ms de pré-roulement (Q-5, partie 011) |
| Tout décoder en mémoire | coût du processeur minimal | mémoire ×10 pour Vorbis (Unity), ×5 à ×20 pour Opus selon le débit ; budget par règle à la place |
| Admission par sept règles séparées, dont trois après la création (comme Unreal) | ergonomie connue | travail perdu, ordre non atomique (`AUD-F19`) ; une seule note pondérée, jugée avant la création |
| Virtualiser seulement les boucles | simple | sons courts perdus (`AUD-F11`) |
| Doppler par rééchantillonnage d'une hauteur calculée | simple | saute à chaque saut de position ; la lecture à retard variable donne le Doppler et le retard de propagation d'un même calcul |
| Une réverbération globale de zone | bon marché | fausse en écran partagé (`AUD-F27`) |
| Somme pondérée de filtres de réverbération fixes réglée par des paramètres cuits | bon marché | lit la revendication 1 de US 9,510,125 (DEC-337) |
| Simulation d'ondes à la cuisson | précision | DEC-187 ; revendication 18 de US 9,510,125 |
| Regroupement des rayons diffus par suite de parcelles | qualité | revendication 1 de US 10,679,407 |
| Radiosité acoustique par parcelles à échogramme | qualité | revendication 1 de US 12,099,784 |
| Mixage final ou limiteur sur la carte | parallélisme | 95e centile de plusieurs ms d'un cycle de la carte (T-NON-24) |
| Écrêtage brut en sortie | coût nul | craquements (`AUD-F25`) ; DEC-333 |
| Interpolation linéaire de la hauteur | coût nul | repliement (`AUD-F24`) |
| Taux fixe à 48 kHz, conversion par le système | simple | DEC-333 Q-23 ; le moteur doit connaître le matériel (DEC-105) |
| Régler la période du périphérique du système pour tous | latence | effet de bord sur les autres applications (`CL-7`) ; on demande une période pour notre flux seulement |
| Pont vers Wwise ou FMOD | outils connus | DEC-186 |
| Steam Audio dans le jeu livré | propagation complète | DEC-187 : comparateur hors du moteur livré ; « tout en Rust » |
| HRTF personnalisée par photo | réalisme | brevets ; DEC-187 : profils ouverts et SOFA en v1 |
| Ambisonique active par défaut | spatial hybride de T-AUD-6 | DEC-297 et DEC-347 la mettent en option par projet ; binaural actif par défaut au casque |

## 12. Plan de tests et de mesures
[017-tests-bancs-risques-et-lots.md](017-tests-bancs-risques-et-lots.md)
## 13. Écarts, risques, questions ouvertes
[017-tests-bancs-risques-et-lots.md](017-tests-bancs-risques-et-lots.md)
## 14. Découpage en lots
[017-tests-bancs-risques-et-lots.md](017-tests-bancs-risques-et-lots.md)

## 15. Précisions après validation

Aucune à ce jour. Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de
promesse repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
