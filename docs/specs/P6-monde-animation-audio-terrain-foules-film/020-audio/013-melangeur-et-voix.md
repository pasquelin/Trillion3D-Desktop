# Audio — 3.10 à 3.22 : le mélangeur et les voix
Index : [Sommaire et validation](010-audio-sommaire-et-validation.md)

### 3.10 Le programme de mixage compilé (Q-6)

Les bus sont des **données de projet** (DEC-186) : un arbre de bus, des envois, des effets, des
instantanés. Le planificateur les **compile** hors du rappel en un `MixProgram` plat :

- une liste d'étapes dans l'ordre de dépendance (tri topologique stable, `stable_order` de
  `t3dd_collections`) ; un envoi qui ferait un cycle est refusé à la compilation (`audio.mix_cycle`), jamais
  cassé en silence dans le rappel ;
- pour chaque bus : canaux (stéréo, disposition de la sortie, ambisonique d'ordre N, ou binaural), gain,
  attribut « suit le temps du jeu », effets avec leur queue déclarée, envois (avant ou après le fondeur) ;
- tous les tampons de bus, à la période maximale, dans une seule réserve alignée sur 64 octets ;
- un numéro de version.

**Échange.** Le programme neuf part au rappel par la commande `SwapProgram` (un indice dans une table de
deux emplacements de programmes, remplie par le planificateur avant l'envoi). Le rappel l'adopte au début
d'une période ; un bus qui disparaît finit par un fondu de `audio.mix.swap_fade_ms` (défaut 10 ms) ; l'ancien
programme revient par l'anneau des retours (`ProgramReleased`) et le planificateur le libère. **L'audio ne
détruit jamais ce qu'il a reçu** (T-AUD-2).

**Unreal fait** un arbre de sous-mix traité en série, avec désactivation après 0,1 s de silence en dur (spec,
§13, valeurs figées) ; **nous faisons** un programme plat compilé, dont les branches muettes se sautent par
un **silence mesuré** (entrées muettes et queue déclarée finie), sans délai en dur ; gain attendu : un bus
muet ne coûte qu'un test ; banc B-AUD-12.

### 3.11 Ce que fait le rappel, et rien d'autre (EX-1, EX-4, EX-5, EX-7)

À chaque appel, pour `n` trames demandées :

1. lire l'horloge (`t0` = trames déjà rendues) ;
2. vider l'anneau des commandes **jusqu'à la première commande datée au-delà de `t0 + n`** (elle reste en
   tête, `peek`) ; ranger les commandes datées de la période dans une petite table triée par échantillon
   (capacité `audio.render.dated_per_period`, défaut 256 ; au-delà, la commande attend la période suivante
   et `late_commands` compte) ;
3. couper la période aux échantillons des commandes : rendre chaque sous-bloc `[t, t')`, puis appliquer les
   commandes de `t'` ; un sous-bloc n'est jamais plus long que `audio.render.quantum_frames` (défaut 256) ;
4. pour chaque sous-bloc : rendre les voix (§3.14), exécuter le `MixProgram`, appliquer la sortie (§3.13) ;
5. écrire le tampon du périphérique (entrelacé, au format lu) ;
6. pousser les retours (voix finies, voix affamées, niveaux des bus, temps de rendu mesuré) ;
7. écrire l'horloge (`t0 + n`, atomique, ordre « libération »).

**Ce qu'il ne fait jamais** : prendre un verrou ; allouer ; écrire au journal ; appeler le système
(sous-alimentation comptée dans un compteur atomique, relu par le planificateur) ; attendre une tâche ;
décoder un format compressé ; lire un fichier ; libérer une ressource. **Unreal fait** un rappel qui prend un
verrou en essai, remet à zéro 8 Kio, signale un événement et peut journaliser (`AUD-F9`) ; **nous faisons**
un rappel qui calcule tout ; gain : aucun appel au système dans le fil le plus sensible ; essais
`render_callback_takes_no_lock`, `render_callback_never_logs`.

**Temps mesuré.** Le rappel démarre un `ThreadStopwatch` du socle au début de la période et le lit à la
fin (`crates/t3dd_base/src/time.rs` : une lecture du compteur, sans appel au système, propre au fil ;
étalonné au démarrage du moteur par la façade) ; aucun chronomètre à nous. Il rend la durée par
l'anneau des retours ; le planificateur en tire la moyenne glissante et le maximum par fenêtre (§3.20).

### 3.12 Les commandes et les retours (EX-4, DEC-185)

**Commande : 48 octets, copiable, sans pointeur vers une donnée vivante.**

| Champ | Taille | Sens |
|-------|:---:|------|
| `at` | 8 octets | échantillon visé (`u64`, horloge du périphérique) ; `0` = « au plus tôt » |
| `epoch` | 2 octets | époque du périphérique ; une commande d'une autre époque est convertie par le planificateur avant l'envoi, jamais dans le rappel |
| `kind` | 1 octet | sorte (table ci-dessous) |
| `flags` | 1 octet | rampe ou saut, etc. |
| `target` | 4 octets | emplacement de voix (16 + 16 bits de génération), ou bus, ou horloge |
| `payload` | 32 octets | valeurs de la sorte (flottants, indices) |

| Sorte | Effet dans le rappel |
|-------|----------------------|
| `StartVoice` | prend l'emplacement, pose source (indice de son résident ou anneau de décodage), position de départ, gains, filtres ; fondu d'entrée de `audio.voice.fade_in_frames` (défaut 32 trames) si la position n'est pas 0 |
| `VoiceParams` | cibles de gain, de filtre, de direction, de retard, atteintes par une **rampe linéaire** sur la durée donnée (défaut : une période de planification) : aucun saut, aucun « zipper » |
| `StopVoice` | fondu de sortie de `audio.voice.fade_out_frames` (défaut 240 trames, 5 ms à 48 kHz ; à mesurer à l'écoute), puis libération et retour `VoiceEnded` |
| `BusParams` | gain, attribut de pause, paramètres d'effet, en rampe |
| `SwapProgram` | adopte un `MixProgram` (§3.10) |
| `ClockCommand` | horloge musicale : tempo, mesure, départ, arrêt (partie 015, §3.46) |
| `Pause` / `Resume` | met en pause les bus qui suivent le temps du jeu, à l'échantillon |
| `MasterParams` | marge, limiteur, mètre |

**Charge utile de chaque sorte (32 octets, petit-boutiste, aucun pointeur).**

| Sorte | Octets 0 à 7 | Octets 8 à 15 | Octets 16 à 23 | Octets 24 à 31 |
|-------|--------------|---------------|----------------|----------------|
| `StartVoice` | indice du son résident (u32) ou de l'anneau de décodage (u32, bit haut), forme (u8), sorte de voix (u8), bus (u16) | position de départ en trames du son (u64) | gain linéaire (f32), hauteur (f32) | retard de propagation initial en trames (f32), direction compressée (azimut i16, élévation i16) |
| `VoiceParams` | gain cible (f32), hauteur ou retard cible (f32) | gains des 3 bandes d'occlusion (3 × f16), absorption de l'air (f16) | azimut, élévation (2 × i16), distance (f16), écouteur (u8), drapeaux (u8) | durée de la rampe en trames (u32), gains d'envoi de réverbération (2 × f16) |
| `StopVoice` | durée du fondu en trames (u32), motif (u8) | — | — | — |
| `BusParams` | bus (u16), paramètre (u16), valeur cible (f32) | durée de la rampe en trames (u32) | valeurs d'effet supplémentaires | — |
| `SwapProgram` | emplacement de programme (u8), version (u32) | durée des fondus (u32) | — | — |
| `ClockCommand` | horloge (u16), action (u8), limite (u8) | tempo en `RationalTime` (num u32, den u32) | voix à démarrer (u32), mesure (2 × u8) | — |
| `Pause`, `Resume` | portée (u8) | — | — | — |
| `MasterParams` | marge (f32), plafond (f32) | relâchement (f32) | — | — |

Une voix complète a besoin de plus de paramètres que 32 octets (rampes de HRTF, premières réflexions) : ils
partent en plusieurs `VoiceParams` du même cycle, appliqués ensemble à leur échantillon (drapeau « suite »).
Les gains de bande et les retards se codent en demi-flottants : leur précision suffit (11 bits de mantisse)
et la rampe lisse l'écart.

**Retour : 32 octets.** `VoiceEnded`, `VoiceStarved` (une voix a manqué d'échantillons), `RenderTime`,
`BusLevels` (crête et moyenne quadratique, seulement pour les bus abonnés), `ProgramReleased`,
`ClockState`, `Underrun`.

**Capacités.** `audio.render.command_capacity` (défaut 4 096) et `audio.render.feedback_capacity` (défaut
4 096). Anneau plein : le planificateur garde la commande pour le cycle suivant et compte
`command_ring_full` ; le rappel jette un retour de niveau (jamais un `VoiceEnded`, dont la capacité est
réservée : `audio.voices.slots` cases).

**Unreal fait** une fermeture allouée par paramètre, sous verrou, relevée au plus une fois par bloc (spec
flux A étapes 7 à 9, `AUD-F6`) ; **nous faisons** une structure copiable dans un anneau sans attente,
appliquée à son échantillon ; gain : zéro allocation, départ à l'échantillon (contre `CL-4`) ; essais
`command_path_allocates_nothing`, `start_is_sample_accurate`.

### 3.13 Les bus, la sortie, la sonie (EX-13, EX-16, EX-29, DEC-333 Q-22)

- **Gains en rampe.** Tout gain change par une rampe linéaire à l'échantillon (EX-16).
- **Pause.** Chaque bus porte « suit le temps du jeu » (défaut : oui sauf les bus `ui`, `narration`
  et `music_paused`). Le bus `narration` (demande de 016 : la synthèse vocale de l'accessibilité) est dans
  le mixage par défaut de tout projet ; il commande le ducking par bandes des autres bus. `Pause` fige les voix de ces bus à l'échantillon, sans perdre leur position (EX-13).
  `audio.pause` est la pause de l'audio, distincte de la pause du jeu.
- **Ducking et chaîne latérale.** Évalués **dans le rappel**, sur les niveaux **mesurés de la période
  précédente** du bus qui commande (T-AUD-11) : aucune dépendance au jeu. Le ducking est **par bandes**
  (trois bandes réglables, défaut : 300 Hz à 4 kHz pour la voix) : on baisse la musique seulement là où la
  voix vit (pratique de mixage d'« Indiana Jones », A Sound Effect, 2025-02-05, `008-…` §19.3).
- **Instantanés.** Un instantané est un jeu de cibles de bus avec ses fondus ; plusieurs instantanés
  s'empilent par priorité ; le planificateur calcule les cibles et les envoie en `BusParams` ; les fondus
  comptent sur l'horloge du jeu ou du son, au choix de l'instantané.
- **Chaîne de sortie**, dans cet ordre : somme du bus principal → **marge de plateforme** sur le total
  seulement (`audio.master.headroom_db`, défaut 0 dB ; par plateforme) → **limiteur** → conversion au format
  du périphérique. Aucune marge sur chaque source (contre `AUD-F25`).
- **Limiteur doux à anticipation et à crête vraie** (DEC-333 Q-22). Détection de la crête vraie par
  suréchantillonnage ×4 (filtre polyphasé à 48 coefficients en 4 phases, comme l'exemple de l'annexe 2 de
  BS.1770-5) ; filtre de maximum glissant sur `audio.master.limiter.lookahead_frames` (défaut 64 trames) devant
  le détecteur, ce qui garantit que la sortie ne dépasse jamais le seuil (Hämäläinen, DAFx 2002) ; lissage
  du gain par détecteurs de crête en cascade (Sanfilippo, IFC 2022) ; plafond `audio.master.limiter.ceiling_dbtp`
  (défaut −1 dBTP, valeur des cibles de sonie publiées, `004-…` §2.7) ; relâchement
  `audio.master.limiter.release_ms` (défaut 80 ms, à mesurer). Le retard ajouté est déclaré dans le budget de
  latence. **Brevet** : US 7,391,875 (« mélangeur à limitation de crête », déposé 2004-06-21). Sa revendication 1
  pose une **atténuation lissée par signal, avant le mixage**, et reporte le surplus d'atténuation sur un
  autre signal. Notre limiteur pose **un seul gain sur la somme**, après le mixage : il est hors de la
  revendication ; le brevet est en outre expiré (20 ans après le dépôt). Aucune attente (DEC-347, DEC-332) ;
  lecture détaillée en partie 014, §3.36.
- **Sonie.** Mesure ITU-R BS.1770-5 (filtre « K », blocs de 400 ms à 75 % de recouvrement, double seuil)
  sur le bus principal et sur les bus abonnés, **hors du rappel** : le rappel copie les blocs dans un anneau
  seulement si un lecteur est abonné ; la tâche de mesure calcule sonie courte, intégrée et crête vraie.
  Cibles par plateforme en réglage (`audio.loudness.target_lkfs`, défauts à relire, `004-…` §2.7).

**Unreal fait** un écrêtage brut entre −1 et 1, avec une marge de −6 dB sur chaque source (`AUD-F25`) ;
**nous faisons** un limiteur à crête vraie sur le total, la marge sur le total ; gain : aucun craquement,
plein niveau à peu de voix ; banc B-AUD-18.

### 3.14 Les trois sortes de voix (T-AUD-10)

| Sorte | Pour quoi | Ce que le rappel fait | Coût visé (à mesurer, B-AUD-3) | État par voix |
|-------|-----------|------------------------|-------------------------------|---------------|
| **complète** | les plus audibles, jusqu'au budget | lecture à retard variable avec interpolateur sinc (Doppler et retard de propagation, partie 014, §3.27), filtre d'occlusion à 3 bandes, absorption de l'air, HRTF partitionnée (casque) ou VBAP (haut-parleurs), envois de réverbération par écouteur, premières réflexions | ≤ 2 % de la période de 128 trames par voix mono sur la machine de mesure | ≤ 24 Kio |
| **légère** | les audibles au-delà du budget complet, les foules | lecture avec interpolateur court (`audio.voice.light_taps`, défaut 8 points), un filtre à un pôle (air et occlusion), binaural structurel ou puissance constante ; mixage **par paquets de 8 voix en SIMD**, en tableaux séparés, sans branche par voix | ≤ 0,1 % de la période par voix | 512 octets |
| **virtuelle** | les inaudibles | rien dans le rappel ; le planificateur garde la date de départ et la hauteur intégrée | 0 dans le rappel ; une entrée de liste côté planificateur | 64 octets |

**L'interpolateur des voix** (EX-28) est à nous (`t3dd_audio_dsp`) : sinc fenêtré polyphasé (fenêtre de
Kaiser), table de `audio.resample.phases` phases (défaut 256) avec interpolation linéaire entre phases,
`audio.resample.taps` points par phase (défaut 32 pour une voix complète : le sinc fenêtré à 31 points de
`008-…` §18.2 fait disparaître le repliement) ; quand la hauteur dépasse 1, la coupure du filtre baisse
d'autant (pas de repliement en montée). Hauteur bornée par `audio.pitch.min` et `audio.pitch.max` (défauts
1/4 et 4 : au-delà, le coût du filtre grandit avec le rapport ; à mesurer). **Unreal fait** une
interpolation linéaire sans filtre pour toute hauteur et tout taux (`AUD-F24`) ; **nous faisons** un sinc
polyphasé ; gain : repliement ≤ −100 dB (seuil de `008-…` §18.1) ; banc B-AUD-17.

**Les emplacements.** `audio.voices.slots` (défaut auto : `budget complet + budget léger + réserve de
fondus`, au plus 4 096) ; la **réserve de fondus** (`audio.voices.fade_reserve`, défaut 32) garde toujours
de la place pour qu'une voix arrêtée finisse son fondu : **aucune voix n'est coupée net** (contre `CL-11`).

### 3.15 Le cycle du planificateur (Q-8)

Toutes les `audio.plan.period`, seulement si une époque a bougé (§3.8 de la partie 012) :

1. lire les retours du rappel (voix finies, temps de rendu, niveaux, horloge) ;
2. lire la dernière publication de l'étage « audio » (émetteurs, écouteurs, zones), si elle est neuve ;
3. vider la prise des événements ; dédoublonner par clé stable (§3.17) ;
4. mettre à jour les vitesses et les retards (partie 014, §3.27) des émetteurs touchés ;
5. lire les résultats neufs de propagation (partie 014, §3.31) ;
6. estimer l'audibilité des émetteurs touchés (§3.16) ; au-delà de `audio.plan.parallel_min` (défaut 256)
   émetteurs touchés, découper le calcul en tâches de service et attendre leur fin ;
7. juger l'admission des sons neufs (§3.18) ;
8. choisir les voix complètes, légères et virtuelles (§3.19, §3.20) ;
9. calculer les paramètres des voix qui changent et pousser les commandes datées ;
10. publier l'état pour le jeu (§3.21) et le journal (§3.22) ;
11. demander les rayons et le décodage d'avance du cycle suivant.

Budget : `audio.plan.budget_fraction` de la période (défaut 1/4) ; un cycle plus long est dit
(`audio.plan_over_budget`) et la cadence de propagation baisse d'abord.

### 3.16 L'audibilité estimée

L'audibilité d'un son est une **sonie prédite** en décibels à l'oreille de chaque écouteur, sans écouter le
signal :

`audibilité = sonie du son à cet instant (descripteur cuit) + gain de l'événement + gain de distance + absorption de l'air + occlusion connue + gain des bus`

- **Descripteur cuit** : la moyenne quadratique pondérée K par fenêtre de `audio.cook.descriptor_window_ms`
  (défaut 100 ms), cuite avec le son (1 à 4 Kio par seconde de son d'après Gallo et al., 2005, `008-…`
  §16.1 ; ici 10 octets par seconde : un octet par fenêtre de 100 ms, en demi-décibels). Le niveau quadratique est la
  métrique de compromis de Gallo et al. (ICAD 2005).
- **Seuil d'audibilité** : `audio.voice.audible_floor_db` (défaut −60 dB sous le niveau courant du bus
  principal mesuré, et jamais au-dessus de −90 dBFS absolus) ; sous ce seuil, le son est virtuel.
- **Masquage** : plus tard, seulement si l'écoute (B-AUD-21) montre un gain sur le niveau seul.

### 3.17 La prise des événements de présentation (T-AUD-14)

Un son de jeu part d'un **événement de présentation** daté au pas, avec la clé stable du monde,
`PresentationKey { source, kind, tick, rank }` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5 : identité stable de la source, type
d'événement, pas, rang dans le pas ; émise de nouveau avec la même clé par une resimulation). Le registre des
clés jouées est au consommateur, ici le planificateur (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5) :

- clé déjà jouée : rien ;
- après une correction, clé disparue : fondu court de `audio.rollback.fade_ms` (défaut 20 ms) ;
- événement arrivé en retard de plus de `frame.effects.late_max_ms` (100 ms) : jeté et compté ; la valeur
  est **à mesurer** ici par l'écoute (B-AUD-22), comme `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16 point 11 le demande ;
- **délai de redéclenchement** d'un groupe : compté sur **l'horloge du jeu** (pause et dilatation comprises,
  EX-20), jamais sur l'horloge du système.

L'audio n'écrit jamais dans l'état de jeu. L'ouïe des PNJ passe par des événements de bruit de l'autorité,
dans le graphe de zones (T-IA-7), jamais par le résultat du mélangeur.

### 3.18 L'admission notée et atomique (EX-20)

**Unreal fait** sept règles de résolution, quatre portées, dont trois qui jugent après la création du son,
et un délai inscrit avant la décision (`AUD-F19`, flux E). **Nous faisons** une seule règle : chaque groupe
garde ses **N meilleurs sons selon une note**, jugée **avant** la création :

`note = poids_priorité × priorité + poids_audibilité × audibilité prédite − poids_âge × âge − poids_distance × distance`

- Les poids sont des données du groupe ; quatre préréglages nommés : `loudest` (audibilité), `newest`
  (âge négatif), `oldest`, `closest`. L'audibilité d'un son neuf se **prédit** (§3.16) : rien n'attend que
  le son joue.
- Portée du groupe : `global`, `per_owner`, `per_owner_event`, `per_event`.
- **Atomicité** : la décision se calcule pour tous les groupes du son ; **rien n'est écrit** (ni départ, ni
  délai, ni éviction) si un seul groupe refuse ; sinon toutes les écritures se font ensemble.
- Égalité de note : le son le plus récent perd (aucune bascule entre deux sons d'égale note, contre
  `AUD-F16`).
- Un son évincé finit par un fondu ; s'il est bouclé, il devient virtuel au lieu de s'arrêter si
  `on_evict = virtualise` (défaut pour les boucles).
- **Atténuation par génération** : gardée comme option du groupe (`generation_gain_db`), en rampe.

Gain attendu : aucun travail perdu, aucun son refusé qui bloque les suivants. Essais
`refused_sound_writes_nothing`, `admission_judged_before_creation`.

### 3.19 La virtualisation de tout son (EX-10, `AUD-F11`)

- **Tout son** peut être virtuel : court ou bouclé.
- **Coût** : une entrée de liste. La position n'est **pas incrémentée** : elle se calcule quand on en a
  besoin, `position = (maintenant − départ) × hauteur intégrée`, pause du bus comprise (D16).
- **Retour** : quand l'audibilité repasse au-dessus du seuil plus `audio.voice.hysteresis_db` (défaut 3 dB),
  la voix redevient réelle **à sa position**, avec un fondu d'entrée ; un son décodé repart sans délai ; un
  son compressé demande d'abord 80 ms de pré-roulement en fond (RFC 7845 §4.6) : le planificateur le
  demande en avance dès que l'audibilité approche du seuil (marge `audio.voice.preroll_margin_db`, défaut
  6 dB) ; un son diffusé demande son morceau (017).
- **Motif** : chaque passage en virtuel ou en refus porte un motif lisible (`distance`, `occlusion`,
  `bus_muted`, `budget`, `group_full`, `starved`), lu par l'auditeur (T-AUD-12).

Un son court devenu inaudible ne se perd pas : s'il redevient audible avant sa fin, il reprend à sa
position. Essai `short_sound_virtualises_and_returns`.

### 3.20 Le budget en temps et la surcharge (Q-9, DEC-333)

Le budget n'est **pas un nombre de voix** : c'est une fraction de la période,
`audio.render.budget_fraction` (défaut 0,5). Le planificateur tient le coût mesuré de chaque sorte de voix
(moyenne glissante, par machine) et remplit le budget dans l'ordre d'audibilité décroissante : d'abord en
voix complètes jusqu'à `audio.voices.max_full` (défaut auto : ce que le budget permet, au plus 256), puis en
voix légères ; le reste est virtuel.

**Surcharge** (temps de rendu mesuré au-dessus du budget pendant `audio.render.overload_periods` périodes,
défaut 4), dans cet ordre, avec hystérésis :

1. passer en virtuelles les voix les **moins audibles** (DEC-333) ;
2. passer des voix complètes en légères, des moins audibles aux plus audibles ;
3. baisser la qualité des filtres : interpolateur selon les paliers de `audio.render.degrade_taps` (défaut
   32, 16, 8 points), HRTF plus courte
   (`audio.spatial.hrtf_taps_min`) ;
4. couper les effets facultatifs déclarés (`optional = true` dans le programme de mixage) ;
5. dire l'état (`audio.overload`), et remonter d'un cran après `audio.render.recover_ms` (défaut 2 000 ms)
   sous le budget.

Les **sources générées** (graphe sonore, partie 015, §3.45) déclarent leur coût mesuré et comptent dans le
même budget (EX-22).

### 3.21 L'état lu par le jeu (Q-3) et les événements

- `SoundStateView` : pour chaque `SoundHandle` vivant, l'état (`Pending`, `Playing`, `Virtual`, `Paused`,
  `Ended`, `Refused` avec motif), la position, l'enveloppe (niveau quadratique de la dernière période si
  la voix est réelle), l'âge de la lecture. Deux copies échangées par un numéro atomique : le jeu lit la
  dernière complète, sans verrou, à tout moment.
- Événements de module (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, abonnements) : `audio.sound_ended`, `audio.sound_refused`,
  `audio.voice_stolen`, `audio.voice_starved`, `audio.underrun`, `audio.overload`. Un système du jeu peut
  aussi les lire comme événements du pas suivant, avec l'échantillon exact de l'instant.

### 3.22 Le journal de décision (EX-9)

Le planificateur écrit, pour chaque son qui change d'état, une entrée fixe de 64 octets dans un anneau de
`audio.decision.journal_capacity` entrées (défaut 16 384) : cycle, poignée, état avant et après, motif,
audibilité, note d'admission, groupe. La commande `audio.decision.journal` le lit ; `audio.voice.why`
répond « pourquoi ce son est-il inaudible ? » pour un son ou un émetteur (T-AUD-12) : distance, occlusion,
bus muet, voix volée, budget, famine. **Déterminisme** : à mêmes entrées, même décision ; l'ordre des sons
d'égale note se tranche par la clé stable ; aucune table de hachage n'entre dans un ordre de décision. Essais
`voice_choice_is_stable`, `decision_is_deterministic`.

| Unreal fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|---|---|---|---|
| tri instable de toutes les instances à chaque image (`AUD-F16`, `CL-12`) | ordre stable, hystérésis, clé stable | aucune permutation | `voice_choice_is_stable` |
| 32 voix plus 8 en arrêt, coupure nette en pénurie (`CL-11`) | budget en temps, réserve de fondus | plus de voix, aucun clic | B-AUD-3, `stolen_voice_always_fades` |
| boucles seules virtualisées (`CL-10`) | tout son | aucun son perdu | `short_sound_virtualises_and_returns` |
| délai de redéclenchement sur l'horloge du système (`CL-20`) | horloge du jeu | suit pause et dilatation | `retrigger_follows_game_clock` |
| aucune commande pour définir une règle (spec §16) | `audio.concurrency.set`, `audio.concurrency.list` | tout pilotable | C-8 |
| journal des décisions absent, explication dans un outil graphique | `audio.decision.journal`, `audio.voice.why` | décision expliquée par commande | `why_names_each_cause` |
