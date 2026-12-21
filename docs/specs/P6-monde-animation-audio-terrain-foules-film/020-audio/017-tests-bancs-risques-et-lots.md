# Audio — 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

### 12.1 Critères chiffrés et bancs

Chaque banc publie sa machine, sa commande et son commit (`05-criteres-chiffres.md`), sur un build sans
instrumentation. Les seuils marqués « à confirmer » viennent de calculs de ce design, non de mesures.

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | allocateur qui compte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, entre le début et la fin d'un rappel et d'un cycle de planification, après échauffement | essais `render_callback_allocates_nothing`, `plan_cycle_allocates_nothing`, `command_path_allocates_nothing` | 0 |
| zéro verrou, zéro appel au système dans le rappel | `rtsan-standalone` en option de test (`audio-rtsan`) sur macOS et Linux ; revue du rappel | essai `render_callback_takes_no_lock` | 0 signalement |
| C-5 repos | rappel silencieux, planificateur endormi, réveils par seconde, énergie | B-AUD-12 `bench/audio-repos` | rappel < 2 µs par période ; 0 réveil du planificateur ; réveils du flux ÷ 8 en mode repos (à confirmer) |
| C-6 l'audio ne gêne pas l'image | temps d'image avec 0 et 256 voix, propagation active | `bench/audio-cout-image` | écart des 1 % les plus lents < 0,1 ms (à confirmer) |
| C-8, C-9 | parité des commandes ; chaque réglage a un défaut, des bornes, une description | essais de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | 100 % |
| latence du moteur (EX-2) | (1) marqueurs du moteur : instant de l'événement, échantillon visé, instant de lecture du périphérique ; (2) boucle physique sortie → entrée, détection d'un clic ; par période (64, 128, 256, 512 trames) | B-AUD-1 `bench/audio-latence` ; `bench/cmp-audio-latence` (même protocole sur Unreal, son meilleur réglage raisonnable) | médiane ≤ 12 ms, 99e centile ≤ 20 ms à 128 trames, hors matériel ; latence du matériel publiée à côté |
| aucune sous-alimentation sous charge | une heure, image à pleine charge sur tous les cœurs, 120 images par seconde, 256 voix, propagation | B-AUD-2 `bench/audio-rappel` | 0 sous-alimentation ; gigue du rappel et temps maximal publiés |
| coût par voix et nombre de voix | voix complètes (HRTF), légères (SIMD), par format (décodé, compressé), par processeur | B-AUD-3 `bench/audio-voix`, B-AUD-19 `bench/audio-voix-pcm` | ≥ 32 complètes et ≥ 256 légères dans 50 % de la période de 128 trames sur la machine de mesure (à confirmer) |
| 10 000 émetteurs, 40 audibles | temps du cycle de planification, temps du rappel | B-AUD-4 `bench/audio-virtuel` | cycle < 0,5 ms sur un cœur (à confirmer) |
| décodeurs | conformité aux vecteurs de la RFC 8251, débit, mémoire, trame la plus lente, allocations | B-AUD-5 `bench/audio-decodeurs` | conformité totale ; zéro allocation par trame |
| propagation | rayons par seconde, retard de l'occlusion, FDN contre convolution (ABX, coût) | B-AUD-6 `bench/audio-propagation` | publié ; ABX : FDN non distingué de la convolution au seuil du test (à confirmer) |
| carte graphique | lancement, rayons, concurrence avec le rendu | B-AUD-7 `bench/audio-gpu`, B-AUD-13 `bench/audio-rayons-gpu` | perte d'image du rendu < 0,1 ms au 99e centile (à confirmer) |
| ordre ambisonique | écoute à l'aveugle, coût | B-AUD-8 `bench/audio-ordre-ambisonique` | choix du défaut |
| hors temps réel | débit en multiples du temps réel, identité au bit près | B-AUD-9 `bench/audio-hors-temps-reel` | identité au bit près sur une machine ; entre machines : publié |
| dérive des horloges | 24 h, suite de blocs à 30000/1001 | B-AUD-10 `bench/audio-horloge` | 0 échantillon perdu ou en trop |
| changement d'appareil | câble, Bluetooth, taux différent | B-AUD-11 `bench/audio-appareils` | aucun claquement ; coupure ≤ 2 × `audio.device.switch_fade_ms` + réouverture (publiée) |
| décodeur de paramètres appris | erreur, mémoire, latence | B-AUD-14 `bench/audio-champ-latent` | plus tard |
| diffraction | filtre universel contre théorie uniforme par bandes | B-AUD-15 `bench/audio-diffraction` | choix du défaut |
| téléportation | hauteur maximale et durée du transitoire après un saut | B-AUD-16 `bench/audio-teleportation` | aucune hauteur hors des bornes ; aucun claquement |
| rééchantillonnage | repliement et THD+N (997 Hz, 18 kHz, 23 kHz), ns par échantillon | B-AUD-17 `bench/audio-reechantillonnage` | repliement ≤ −100 dB ; coût publié contre l'interpolation linéaire |
| limiteur | crête vraie ×4 et ×8, THD, retard ajouté, sonie contre une mesure de référence | B-AUD-18 `bench/audio-limiteur` | crête vraie ≤ plafond ; sonie à ±0,1 LU de la référence |
| groupe de travail Apple | fil auxiliaire avec et sans le groupe | B-AUD-20 `bench/audio-groupe-de-travail` | décide `audio.render.helper_threads` |
| audibilité | niveau quadratique contre masquage, ABX sur foules | B-AUD-21 `bench/audio-culling` | décide l'estimateur |
| son de rattrapage | seuil d'écoute de `frame.effects.late_max_ms` | B-AUD-22 `bench/audio-rattrapage` | valeur proposée au mainteneur |
| sons des effets (R-PTC-10 de `026`) | écoute à l'aveugle d'une gerbe d'étincelles à 8, 16, 32, 64 demandes par image et par effet | B-AUD-24 `bench/audio-sons-effets` | valeur de `effects.audio.max_per_image` proposée à `026` (défaut actuel 32) |
| codeur Opus de la cuisson | octets identiques ARM et x86-64, qualité contre libopus 1.6.1, débit | B-AUD-23 `bench/audio-codeur` | décide le codeur |
| formes de lecture (Q-5) | coût de la période, mémoire, chargement, sur un jeu de sons réel, aux seuils 128, 512, 2 048 Kio | `bench/audio-formes` | confirme ou change les défauts de Q-5 |
| module éteint | poids du jeu livré avec et sans `audio` ; coût d'un pas | `bench/audio-module-eteint` ; essai `disabled_audio_costs_nothing` | rien ; une comparaison par pas |

### 12.2 Essais unitaires et d'intégration (par lot)

- **Rappel et commandes** : `start_is_sample_accurate` (départ à l'échantillon, à 1 trame près à tous les
  points d'une période), `render_waits_on_nothing`, `command_ring_full_defers`, `swap_program_without_click`,
  `measured_silence_skips_branch`, `stolen_voice_always_fades`.
- **Voix** : `voice_choice_is_stable`, `decision_is_deterministic`, `refused_sound_writes_nothing`,
  `admission_judged_before_creation`, `retrigger_follows_game_clock`, `short_sound_virtualises_and_returns`,
  `compressed_resume_preroll_is_planned`, `overload_drops_least_audible_first`, `why_names_each_cause` (quatre
  cas : distance, occlusion, bus, voix volée ; T-AUD-12).
- **Espace et mouvement** : `default_distance_is_inverse`, `constant_power_pan_sums_power`,
  `vbap_power_is_constant`, `air_absorption_matches_reference_table`, `doppler_on_every_moving_source`,
  `first_velocity_is_zero`, `teleport_crossfades_never_glides`, `pitch_stays_in_bounds`,
  `per_player_mix_renders_each_listener`, `zone_fade_follows_game_clock`, `far_world_positions_stay_exact`.
- **Propagation** : `ray_results_never_awaited`, `occlusion_interpolates_between_updates`,
  `reverb_sets_coefficients_only` (garde-fou de brevet : aucune somme pondérée de filtres fixes ;
  l'égaliseur d'atténuation de chaque ligne est une **cascade** de sections, jamais un banc parallèle dont les
  sorties se somment ; l'essai inspecte la structure du nœud et vérifie qu'un changement de paramètres ne
  change que des coefficients), `etc_keeps_no_path_memory`, `acoustic_rays_compiled_at_load` (D6 : le
  pipeline de `acoustic_rays.slang` est dans la liste cuite du module et prêt avant le premier rayon ;
  le compteur de compilations de pipeline ne bouge pas après le chargement, C-3).
- **Raccords** : `contact_hit_plays_impact_sound`, `anim_contact_uses_ground_material`,
  `effects_sound_batch_keeps_order` (R-PTC-10).
- **Sons** : `late_decode_silences_one_voice`, `stream_starvation_is_counted`, `unloaded_sound_fades_out`,
  `resident_budget_demotes_least_recent`, `device_rate_change_resamples_in_background`.
- **Périphérique** : `period_setting_is_honoured_or_refused`, `device_change_keeps_mix`,
  `realtime_refusal_is_visible`, `idle_planner_never_wakes`.
- **Musique** : `quantized_start_on_sample` (10⁴ transitions), `music_clock_takes_no_lock`,
  `tempo_change_reschedules_on_sample`.
- **Hors temps réel** : `offline_is_bit_identical`, `offline_block_lengths_follow_rational_rate`,
  `bw64_header_is_exact`.
- **Notions de Trillion3D** : `sequence_sound_starts_on_sample`, `pitch_curve_is_not_drift`,
  `game_pause_keeps_ui_bus`.
- **Module** : `disabled_audio_costs_nothing`, `audio_absent_on_dedicated_server`, `no_voice_logic_in_frame_graph`.

### 12.3 Protocoles des bancs qui portent les promesses

**B-AUD-1 `bench/audio-latence`** (latence).
1. Scène sans autre son ; un système émet un événement `bench.click` au pas k, k tiré au hasard, 2 000 fois.
2. Marqueurs : instant monotone du pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), échantillon visé (planificateur), échantillon rendu
   (rappel), instant de lecture du périphérique (`cpal`, champ « lecture »).
3. Boucle physique : la sortie casque de la machine de mesure rebouclée sur son entrée (câble) ; un détecteur
   de seuil sur l'entrée donne l'instant réel ; l'instant réel est l'instant de **capture** du bloc d'entrée que donne `cpal`
   (`InputCallbackInfo` ; latence de l'appareil incluse dans ses estampilles, d'après son journal des
   versions, `004-…` §2.1), plus la position du seuil dans ce bloc ; ni soustraction ni outil tiers.
4. Périodes 64, 128, 256, 512 trames ; 120 pas par seconde ; image chargée et image vide.
5. Publier médiane, 95e, 99e centiles, par étage et au total ; même protocole sur Unreal (son meilleur
   réglage raisonnable, écrit dans la fiche) pour `bench/cmp-audio-latence`.

**B-AUD-2 `bench/audio-rappel`** (aucune sous-alimentation).
1. Charge d'image à 100 % sur tous les cœurs de l'image (banc de l'ordonnanceur), 120 images par seconde.
2. 256 voix (32 complètes, le reste légères), propagation active, période `auto`.
3. Une heure ; compter les sous-alimentations (système et nos mesures), la gigue de l'appel du rappel, le
   temps maximal d'une période.
4. Rejouer avec la classe temps réel refusée (repli) pour montrer ce qu'elle apporte.

**B-AUD-3 `bench/audio-voix`** (coût par voix).
1. Voix mono identiques, sons décodés, en nombre croissant jusqu'à 50 % de la période.
2. Par sorte (complète en HRTF, complète en VBAP, légère en binaural structurel, légère en puissance
   constante), par longueur de HRTF, avec et sans SIMD.
3. Publier µs par voix, voix à 50 % de la période, par processeur.

**B-AUD-12 `bench/audio-repos`** (repos).
1. Module actif, aucun son pendant 10 minutes, sur batterie et sur secteur.
2. Compter les réveils du rappel, du planificateur, du fil du périphérique ; lire l'énergie du processus
   (outil du système).
3. Comparer : module éteint, mode repos éteint, mode repos actif.

**B-AUD-19 et `bench/audio-formes`** (Q-5).
1. Jeu de 500 sons réels (impacts, pas, armes, dialogues, ambiances) sous licence admise.
2. Cuisson aux seuils 128, 512, 2 048 Kio ; un tir de 64 voix simultanées, déclenchées 20 fois par seconde.
3. Publier : coût de la période, mémoire, temps de chargement du paquet ; choisir le seuil qui garde le coût
   de la période sous le budget au moindre coût de mémoire.

**B-AUD-17 `bench/audio-reechantillonnage`** (qualité).
1. Tons purs à 997 Hz, 18 kHz, 23 kHz ; rapports 0,5, 0,9, 1,1, 2, 4 et balayage continu (Doppler).
2. Interpolateur à 8, 16, 32, 64 points contre l'interpolation linéaire ; FFT synchrone de `rubato`.
3. Publier repliement, THD+N, ns par échantillon.

**B-AUD-11 `bench/audio-appareils`** (changement d'appareil).
1. Un son continu (sinus à 1 kHz) et 32 voix d'ambiance jouent.
2. Débrancher et rebrancher le casque ; passer à un casque Bluetooth ; changer l'appareil par défaut du
   système ; changer le taux de l'appareil (44,1 puis 96 kHz).
3. Enregistrer la sortie par une seconde machine ou par la boucle d'entrée ; chercher un claquement (dérivée
   du signal au-dessus d'un seuil) ; mesurer la durée de silence.
4. Vérifier que les voix gardent leur position (le sinus reprend en phase continue avec l'horloge du jeu).

**B-AUD-16 `bench/audio-teleportation`** (sauts).
1. Une source à 343 m de l'écouteur saute à 1 m, puis revient, 100 fois, avec et sans le drapeau « téléporté ».
2. Mesurer la hauteur instantanée (estimation par passages à zéro sur un sinus) et la durée du transitoire.
3. Seuil : hauteur toujours dans `[audio.pitch.min, audio.pitch.max]` ; aucun claquement ; fondu de
   `audio.motion.jump_fade_ms`.

**B-AUD-18 `bench/audio-limiteur`** (sortie).
1. Signaux de référence de BS.1770-5 et des sommes de 256 voix fortes en phase.
2. Mesurer la crête vraie ×4 et ×8 de la sortie, la THD à −6 dB sous le plafond, le retard ajouté.
3. Comparer la sonie mesurée par notre mètre et par `ebur128` aux valeurs de référence.

**B-AUD-23 `bench/audio-codeur`** (codeur de la cuisson).
1. Le même jeu de 500 sons codé par `opus-pure` et par libopus 1.6.1 en entiers, sur ARM (machine de mesure)
   et sur x86-64 (CI).
2. Comparer les octets (identité exigée par DEC-328) ; décoder et comparer à l'original (rapport signal sur
   bruit, écoute à l'aveugle sur 20 sons) ; publier le débit de codage.
3. Retenir `opus-pure` s'il est identique entre architectures et non distingué à l'écoute ; sinon libopus par
   pont natif.

**Exemple exécutable** : la part sonore de l'exemple du brief du chantier (un personnage qui marche, des
sons spatialisés, un menu) ; tout se pilote par commandes (`audio.event.play`, `audio.bus.set`,
`audio.voice.list`, `audio.latency.get`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | À quoi | Coût | Pourquoi |
|-------|--------|------|----------|
| ambisonique **en option par projet** ; voix légères en binaural structurel par défaut | T-AUD-6 (MUST : ambisonique pour le reste) | moins de précision spatiale pour les voix légères tant que le module n'est pas pris | DEC-297 et DEC-347 (« en option par projet ») sont plus récentes que T-AUD-6 |
| piste LTC hors de ce design | T-AUD-15 | aucune pour le jeu | appartient au design du film et de la régie (§3.49 de la partie 015) |
| module `voice` hors de ce design | T-AUD-17 | — | réseau (P9) |
| synthèse modale et granulaire plus tard | T-AUD-18 (NICE) | — | lecture du brevet US 12,243,510 par le conseil d'abord |
| convolution longue sur la carte plus tard | `T-AUD-9` (une des tâches citées) | réverbération de cathédrale par FDN seulement | le FDN suffit par défaut ; B-AUD-7 décide |
| plusieurs défauts **à mesurer** (seuils de Q-5, fondus de voix, relâchement du limiteur, budgets) | règle « aucune valeur magique » | un lot de mesure avant de figer | aucune mesure publiée ne les donne pour nos machines ; chaque défaut porte sa provenance « à mesurer » et son banc |

### 13.2 Risques

| Risque | Effet | Moyen de le lever |
|--------|-------|-------------------|
| comportement de `cpal` au changement d'appareil par défaut sous macOS non établi (spec `CL-23`) | coupure non détectée | lecture périodique de l'appareil par défaut (§3.7) ; B-AUD-11 ; lecture du source de `cpal` au lot `audio-peripherique` |
| décodeurs Opus jeunes (`opus1` : 15 843 téléchargements) | faute de conformité | B-AUD-5 avant tout choix ; décodeur à nous sinon (DEC-187) |
| codeur Rust non identique entre ARM et x86-64 | cuisson non reproductible (DEC-328) | B-AUD-23 ; repli libopus en entiers par pont natif (DEC-332) |
| structures de rayons de P10 absentes en P6 | chemin de la carte bloqué | repli processeur par la physique (DEC-337) ; bloqué et visible (DEC-142) |
| API de requêtes groupées de la physique absente (027 à écrire) | aucune propagation par rayons | demande en partie 011 ; zones et portails en attendant |
| coût de la HRTF par voix sur petite machine | peu de voix complètes | budget en temps ; HRTF plus courte en surcharge ; binaural structurel |
| refus du changement de période sous Windows en mode partagé | mode repos inopérant | dit, mode repos éteint (§3.8) |
| licences des données de HRTF (texte de HUTUBS et SADIE II non relu ; SONICOM contradictoire) | profil par défaut retardé | lecture des textes au lot `audio-dsp-espace` ; le mainteneur valide les données (DEC-187) |
| `ebur128` non vérifié contre BS.1770-5 | sonie fausse | B-AUD-18 contre une mesure de référence ; mètre à nous sinon |
| fil du rappel sans classe temps réel sous Linux sans droits ni `rtkit` | sous-alimentations | période plus grande, dite ; B-AUD-2 sur Linux (conçu sans être mesuré) |

### 13.3 Réponses du mainteneur (DEC-347)

Les quatre questions de la première remise sont tranchées par DEC-347 (2026-12-18) ; ce design les
applique à la lettre.

| Question | Réponse (DEC-347) | Où elle s'applique |
|----------|-------------------|--------------------|
| retard de propagation | **physique par défaut** ; le curseur de réalisme l'adoucit par catégorie | partie 014, §3.27 ; réglage `audio.propagation.delay` |
| ambisonique | **en option par projet** (module `audio_ambisonics`) ; binaural actif par défaut au casque (DEC-297) | partie 012, §3.3 ; partie 014, §3.26 |
| sons décodés | **entiers de 16 bits** | partie 015, §3.37 ; réglage `audio.resident.sample_format` |
| Q-5 | décodés une fois sous un budget ; trois formes ; seuils fixés par `bench/audio-formes` | partie 011 (« Q-5 ») |
| limiteur et US 7,391,875 | **aucune attente** : la revendication 1 est lue, notre voie est hors d'elle (DEC-332) | partie 014, §3.36 ; partie 013, §3.13 |

Aucune question ne reste ouverte pour le mainteneur dans ce design.

### 13.4 Ce qui n'a pas pu être vérifié

- Le texte des licences de HUTUBS et de SADIE II ; la licence de SONICOM (`008-…` §17.2).
- Les revendications de US 12,328,569, des brevets de HRTF personnalisée ; un brevet sur le
  regroupement de sources de Tsingos et al.
- ISO 9613-1, Brown et Duda (1998), Pulkki (1997), AllRAD : textes non relus le 2026-12-18 ; les formules se
  vérifient au lot.
- La conformité de `ebur128` à BS.1770-5 ; l'absence d'allocation de `sofar` et de `rubato` dans leur chemin
  de traitement ; la reproductibilité du codeur `opus-pure` entre architectures.
- Le suivi de l'appareil par défaut par `cpal` sous macOS ; la pose de priorité par `cpal` sous Android.
- Windows, Linux, Android, consoles, web : conçus sans être mesurés (DEC-148).
- La licence de brevets de l'AOM (IAMF) ; la norme ADM et BW64.

### 13.5 Choix faits en l'absence du mainteneur (DEC-090)

Chaque choix suit une règle écrite ou ce que font les autres applications ; il reste ouvert à la porte du
design.

| Choix | Ce qui l'appuie | Ce qui le confirme ou le change |
|-------|-----------------|---------------------------------|
| un fil dédié pour la planification, non un travail de fond | le brief : « la logique de voix ne tourne pas dans la frame de jeu » ; une période de quelques millisecondes | B-AUD-2, B-AUD-4 |
| période minimale de départ à 128 trames à 48 kHz | le plus bas du pilote de base de Windows (`004-…` §2.1) ; bloc par défaut du web (128) | B-AUD-1, B-AUD-2 |
| seuils de Q-5 (512 Kio, 20 s) | preuves de Q-5 ; pratique publiée d'Unity | `bench/audio-formes` |
| admission par une note unique | EX-20 (atomique, avant la création) ; « jamais pareil » | essais d'admission ; retours des concepteurs sonores |
| FDN de 16 lignes | taille courante d'un FDN pratique (`004-…` §2.5, Fagerström 2020 : moitié des lignes avec le bruit velours) | B-AUD-6 |
| débit Opus de 64 kb/s par canal | proche du défaut du codeur de référence (50,4 kb/s, d'après la documentation de FMOD 2.04 lue le 2026-12-18) | écoute à l'aveugle au lot `audio-cuisson` |
| ordre ambisonique 2 quand le module est pris | `004-…` §2.4 : ordres 1 à 3 ; Engel 2022 : externalisation modélisée > 0,9 dès l'ordre 3, coût plus haut | B-AUD-8 |
| profils de HRTF livrés : HUTUBS et SADIE II | DEC-187 | lecture des textes de licence |

### 13.6 Ce que le brief demande, et où

| Demande du brief du chantier | Où ce design y répond |
|------------------------------|-----------------------|
| lecture de sons et de musiques, mixage par bus, son 3D, diffusion, fil dédié à faible latence | parties 012 à 015 |
| contrat entre le jeu et l'audio | partie 013, §3.17 et §3.21 ; partie 016, §4.1 |
| D2 : la logique de voix ne tourne pas dans la frame de jeu | partie 012, §3.4 |
| D4 : zéro allocation par voix | §6 de la tête ; essais d'allocation |
| D15 : retard mesuré et court ; le rendu n'attend jamais le jeu | partie 012, §3.6 ; B-AUD-1 |
| D16 : émetteur éteint ou invisible, silence : coût quasi nul | partie 012, §3.8 ; B-AUD-12 |
| D13 : décodage et diffusion ne bloquent ni le jeu ni le rendu | partie 015, §3.39 et §3.40 |
| D9 : en données et en Rust, sans langage interprété | partie 015, §3.43 à §3.45 |
| critère « retard événement → son » (`bench/audio-latence`) | B-AUD-1 |
| surface minimale : jouer, arrêter, voix actives, régler un bus, lire le retard, lister les périphériques ; événement « voix volée » | partie 016, §9 |
| réglages minimaux : taille du bloc, nombre de voix, distances d'atténuation | partie 016, « Réglages » |
| « Dans l'éditeur » : mixage par bus et écoute dans la vue 3D | partie 016, « Dans l'éditeur » |
| O-17 (kira ou mixage maison) | tranchée par DEC-185 : mixage écrit par nous sur `cpal` |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le même
fichier. **Abréviations** : `A/` = `crates/t3dd_audio/`, `D/` = `crates/t3dd_audio_dsp/`, `C/` =
`crates/t3dd_audio_codecs/`, `K/` = `crates/t3dd_audio_cook/`, `B/` = `crates/t3dd_audio_bridge/`, `E/` =
`crates/t3dd_editor/`.

**Les coutures.** Un lot qui suit `audio-squelette` n'écrit dans les fichiers de couture que les **lignes
nommées à sa ligne** de la colonne « Lignes partagées », dites à son départ. Le second de deux lots qui
fusionnent reprend `develop` et accorde ces lignes.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules des crates | `A/src/lib.rs`, `D/src/lib.rs`, `K/src/lib.rs`, `B/src/lib.rs`, `C/src/lib.rs` (`audio-squelette`) | la ligne `mod` de ses modules |
| modules des dossiers partagés | `A/src/mix/mod.rs`, `A/src/offline/mod.rs`, `A/src/device/mod.rs`, `A/src/propagation/mod.rs` (`audio-squelette`) | la ligne `mod` de ses fichiers |
| réglages et commandes du module | `A/src/settings/mod.rs`, `A/src/commands/mod.rs` (`audio-squelette`) | la ligne `mod` ; ses réglages et commandes dans ses fichiers neufs |
| options du module | `A/Cargo.toml` (`audio-squelette`) | une ligne d'option (`audio_propagation`, `audio_ambisonics`, `audio_objects`, `audio_music`, `audio_offline`, `audio_iamf`, `audio-rtsan`) |
| clés de l'espace de travail | `Cargo.toml` (racine) | la clé de sa dépendance, avec ses options nommées |
| table des crates | `tools/crates.tsv` | — (toutes les lignes par `audio-squelette`) |
| table des cuiseurs | le fichier d'inscription des types de cuisson de `t3dd_cook` (018, nommé au départ) | une ligne par type (son, événement, mix, graphe, sondes) |
| page de réglages | `E/src/config.rs`, `E/src/sample_data.rs` | la liste des domaines de la page `audio` ; retrait des lignes d'exemple |
| menu et objets placés | `E/src/shell.rs` | l'interrupteur « Son en temps réel » branché ; l'objet « Volume audio » rendu actif |
| inscription des panneaux de l'éditeur | le registre des panneaux de `E/` (nommé au départ) | une ligne par panneau |
| documentation technique | `docs/help/en/audio/` | sa page, sous son titre (DEC-309) |

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------|-----------|----------------|
| `audio-squelette` | crates neuves, manifestes, coutures, clés, table des crates ; manifeste de `t3dd_audio` vers ce design | `D/Cargo.toml`, `C/Cargo.toml`, `K/Cargo.toml`, `B/Cargo.toml`, les `lib.rs` et `mod.rs` de couture, `A/Cargo.toml` | `Cargo.toml` (clés `cpal`, `rubato`, `realfft`, `rustfft`, `sofar`, `ebur128`, `thread-priority`, `zbus`, candidats Opus, `lewton`, `claxon`, `ogg`, `rtsan-standalone`) ; `tools/crates.tsv` (4 lignes neuves, ligne de `t3dd_audio` : design) | ce design `VALIDÉ` | `tools/check.sh` passe ; `cargo deny list` ne montre ni `audio_thread_priority` ni licence refusée |
| `audio-dsp-noyaux` | blocs, gains et rampes, filtres, interpolateur sinc, lecture à retard variable, mixage SIMD | `D/src/block.rs`, `gain.rs`, `filter/**`, `interp/**`, `delay.rs`, `mix_simd.rs`, `D/tests/kernels/**` | `D/src/lib.rs` | `audio-squelette` | essais du noyau ; repliement ≤ −100 dB (B-AUD-17) |
| `audio-dsp-sortie` | limiteur à crête vraie, détecteur, sonie | `D/src/limiter/**`, `D/src/loudness/**`, `D/tests/output/**` | `D/src/lib.rs` | `audio-dsp-noyaux` | B-AUD-18 |
| `audio-dsp-espace` | convolution partitionnée, HRTF, SOFA, binaural structurel, ambisonique, MagLS, puissance constante, VBAP ; profils de HRTF livrés | `D/src/space/**`, `D/tests/space/**`, `assets/audio/hrtf/**` | `D/src/lib.rs`, `Cargo.toml` (`sofar`) | `audio-dsp-noyaux` ; licences des données lues et validées | essais `constant_power_pan_sums_power`, `vbap_power_is_constant` ; B-AUD-3 (HRTF) |
| `audio-dsp-reverberation` | FDN, filtres d'atténuation à 12 bandes, premières réflexions | `D/src/reverb/**`, `D/tests/reverb/**` | `D/src/lib.rs` | `audio-dsp-noyaux` | `reverb_sets_coefficients_only` ; B-AUD-6 (coût) |
| `audio-codecs` | `SoundDecoder`, décodeur Opus retenu, PCM | `C/src/**` (sauf `C/src/lib.rs`), `C/tests/**` | `Cargo.toml` (décodeur retenu), `C/src/lib.rs` | `audio-squelette` ; B-AUD-5 | conformité RFC 8251 ; zéro allocation par trame |
| `audio-priorite-temps-reel` | crate-frontière (MMCSS, groupe de travail, forme de la sortie) ; FIFO et `rtkit` sous Linux ; poseur de classe | `B/src/mmcss.rs`, `B/src/workgroup.rs`, `B/src/output_form.rs`, `A/src/device/realtime.rs` | `B/src/lib.rs` ; `tools/frontieres-autorisees.txt` (**écrite par l'agent qui conduit seulement**, DEC-086) ; un fichier de `t3dd_tasks` pour le poseur (nommé au départ) et sa précision dans le texte de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | `audio-squelette` | `realtime_refusal_is_visible` ; classe relue sur macOS |
| `audio-peripherique` | ouverture, faits, période adaptée, changement d'appareil, horloge, base de temps, repos | `A/src/device/{open,facts,period,change,idle}.rs`, `A/src/clock/**` | `A/src/lib.rs` | `audio-squelette`, `audio-priorite-temps-reel` | `device_change_keeps_mix`, `period_setting_is_honoured_or_refused` ; B-AUD-11, B-AUD-12 |
| `audio-melangeur` | rappel, commandes, retours, programme compilé, bus, voix complètes et légères, sortie, pause | `A/src/render/**`, `A/src/mix/compile.rs`, `A/src/mix/program.rs` | `A/src/lib.rs` | `audio-dsp-noyaux`, `audio-dsp-sortie`, `audio-peripherique` | essais d'allocation et de verrou ; `start_is_sample_accurate` ; B-AUD-2 |
| `audio-voix-et-planification` | fil du planificateur, prise des événements, audibilité, admission, virtualisation, budget, surcharge, état, journal | `A/src/plan/**` | `A/src/lib.rs` | `audio-melangeur` | essais des voix (§12.2) ; B-AUD-4 |
| `audio-espace-et-mouvement` | écouteurs et modes, distance, air, panoramique, vitesse, Doppler, sauts, zones | `A/src/space/**` | `A/src/lib.rs` | `audio-voix-et-planification`, `audio-dsp-espace` | essais d'espace (§12.2) ; B-AUD-16 |
| `audio-sons-et-residence` | type d'asset « son » (`RuntimeKind`), formes, budget, décodage d'avance, client de résidence | `A/src/sound/**` | `A/src/lib.rs` | `audio-codecs`, `audio-melangeur` ; 017 et 018 livrés | essais des sons (§12.2) ; `bench/audio-formes` |
| `audio-cuisson` | cuiseur des sons : import, rééchantillonnage, descripteurs, forme, Opus, morceaux | `K/src/sound/**`, `K/tests/sound/**` ; `crates/t3dd_opus_encode_bridge/**` seulement si B-AUD-23 le prend | `K/src/lib.rs` ; table des cuiseurs de `t3dd_cook` ; `tools/crates.tsv` (ligne du pont, si pris) | `audio-codecs`, `audio-dsp-noyaux` ; 018 livré | B-AUD-23 ; cuisson identique octet pour octet (DEC-328) |
| `audio-propagation` | service de propagation, rayons sur le processeur et sur la carte, matériaux, histogrammes, paramètres de FDN, curseurs | `A/src/propagation/{service,rays_cpu,rays_gpu,materials,energy_histogram,reverb_params,realism}.rs`, `A/shaders/acoustic_rays.slang`, `A/tests/acoustic_rays_pipeline.rs` | `A/src/lib.rs` ; inscription de la passe de fond auprès du design des rayons (nommée au départ) | `audio-espace-et-mouvement`, `audio-dsp-reverberation` ; API de rayons de 027 ; structures de P10 pour le chemin de la carte | B-AUD-6, B-AUD-13, B-AUD-15 |
| `audio-sondes-cuites` | placement, cuisson par rayons, format, lecture | `K/src/probes/**`, `A/src/probes/**` | `K/src/lib.rs` ; table des cuiseurs | `audio-propagation` | essais des sondes ; cuisson identique |
| `audio-mixage-donnees` | bus, instantanés, ducking par bandes, chaîne latérale, cibles de sonie, rechargement | `A/src/mix/{data,snapshot,ducking,sidechain}.rs`, `K/src/mix/**` | `K/src/lib.rs` ; table des cuiseurs | `audio-melangeur` | `swap_program_without_click` |
| `audio-evenements-et-graphe` | événements sonores, graphe sonore compilé, sources générées | `A/src/event/**`, `A/src/graph/**`, `K/src/event/**`, `K/src/graph/**` | `K/src/lib.rs` ; table des cuiseurs | `audio-voix-et-planification` | `sound_graph_compiles_to_program` |
| `audio-musique` | horloges musicales, départs quantifiés, couches | `A/src/music/**` | `A/Cargo.toml` (`audio_music`) | `audio-melangeur` | `quantized_start_on_sample` |
| `audio-hors-temps-reel` | pilote hors temps réel, `lockstep`, WAV et BW64, dialogue d'export | `A/src/offline/{driver,wav,bw64}.rs`, `E/src/panels/audio_export.rs` | `A/Cargo.toml` (`audio_offline`) ; registre des panneaux | `audio-voix-et-planification` | B-AUD-9 |
| `audio-export-iamf` | encodeur IAMF, module éteint | `A/src/offline/iamf/**` | `A/Cargo.toml` (`audio_iamf`) | `audio-hors-temps-reel` ; licence de brevets de l'AOM lue | essais d'écriture contre la spécification |
| `audio-objets-systeme` | objets du système (Windows Spatial Sound ; Apple) | `A/src/objects/**`, `B/src/objects.rs` | `B/src/lib.rs`, `A/Cargo.toml` (`audio_objects`) | `audio-melangeur`, `audio-priorite-temps-reel` | conçu sans être mesuré hors de la plateforme ; bloqué et visible |
| `audio-raccords-jeu` | contacts de la physique, pas de l'animation, particules, séquenceur | `A/src/links/**` | `A/src/lib.rs` | `audio-voix-et-planification` ; 027 et 019 livrés pour leurs raccords | essais d'intégration |
| `audio-editeur-mixage` | page de réglages, panneau de mixage, interrupteur d'aperçu | `E/src/panels/audio_mix.rs` | `E/src/config.rs`, `E/src/sample_data.rs`, `E/src/shell.rs` (interrupteur) ; registre des panneaux | `audio-mixage-donnees` | essais de l'éditeur (commandes appelées seulement) |
| `audio-editeur-auditeur` | auditeur, outil d'écoute, vue de propagation, zones | `E/src/panels/audio_listener.rs`, `E/src/tools/audio_listen.rs`, `E/src/views/audio_propagation.rs` | `E/src/shell.rs` (objet « Volume audio ») ; registre des panneaux | `audio-propagation`, `audio-voix-et-planification` | `why_names_each_cause` depuis le panneau |
| `audio-editeur-evenements` | panneaux d'événement, de graphe, d'horloge | `E/src/panels/sound_event.rs`, `E/src/panels/sound_graph.rs`, `E/src/panels/music_clock.rs` | registre des panneaux | `audio-evenements-et-graphe`, `audio-musique` | essais de l'éditeur |
| `audio-bancs` | fiches et harnais des bancs (agent de mesures) | `bench/audio-*/**` | — | les lots qu'ils mesurent | fiches publiées avec machine, commande, commit |

**La porte du code.** Aucun lot ne part avant `Statut : VALIDÉ` de ce design (STOP-design). Les bancs
préparatoires de bibliothèques tierces (B-AUD-5 sur les décodeurs, B-AUD-23 sur les codeurs, B-AUD-17 sur
`rubato`) peuvent précéder la porte (« Mesurer avant la porte », `03-techniques-de-pointe/00-sommaire.md`).

**Terminé quand** (pour ce design, dans le chantier) :

- [ ] ce design porte `Statut : VALIDÉ` (seul le mainteneur l'écrit) ;
- [ ] les lots `audio-squelette` à `audio-raccords-jeu` sont fusionnés, relus en entier, conformes ;
- [ ] B-AUD-1, B-AUD-2, B-AUD-3, B-AUD-12 publient leurs chiffres avec machine, commande et commit ;
- [ ] les défauts marqués « à mesurer » ont leur valeur mesurée, ou restent dits comme écarts ;
- [ ] l'exemple du chantier sonne et se pilote par commandes ;
- [ ] la documentation technique anglaise de l'audio existe dans `docs/help/en/audio/` (DEC-309) ;
- [ ] aucun code mort, aucun résultat de banc remplacé, aucun journal ne reste (DEC-131).

**Ordre conseillé** : `audio-squelette` → (`audio-dsp-noyaux`, `audio-codecs`, `audio-priorite-temps-reel`
en parallèle) → `audio-peripherique`, `audio-dsp-sortie`, `audio-dsp-espace`, `audio-dsp-reverberation` →
`audio-melangeur` → `audio-voix-et-planification` → le reste en parallèle selon les dépendances.
