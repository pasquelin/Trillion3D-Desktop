# reglages — 3.17 Le multijoueur par défaut : réglages imposés, empreinte, secrets (DEC-136) … 3.20 Troisième passe : la portée de la personne, les familles neuves, l'éditeur (DEC-185 à DEC-210)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

### 3.17 Le multijoueur par défaut : réglages imposés, empreinte, secrets (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Pour les réglages, cela
donne quatre règles, toutes du socle, qui ne coûtent rien à un jeu solo (il n'a qu'un monde, qui
fait foi, et rien à imposer).

**1. Un réglage de simulation est par monde.** `simulation` exige `scope = track` (§3.3) : un
serveur qui tient plusieurs canaux (P9b) peut leur donner des règles différentes, et rien de
global ne les mêle. Les réglages `simulation` de P1 le sont déjà : `frame.sim.rate_hz`,
`frame.sim.step_mode`, `frame.sim.variable.*` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9), `command.play.*`
(`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4).

**2. Dans un monde qui ne fait pas foi, son autorité impose ses valeurs.** Les réglages
`simulation` d'une piste `mirror` ou `predicting` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15) ne se résolvent pas sur ses
sources : ils prennent la valeur de son autorité. Ce n'est pas une septième source (l'ordre des
six est une constante, §3.4) : c'est le **même mécanisme que le rejeu**, qui impose déjà au monde
la valeur relevée (§3.10). Une **valeur imposée** se pose par piste, avec le pas où elle vaut :

- pistes appariées (P1, option `paired-tracks`) : au nœud S2 qui fait naître le miroir, puis, à
  chaque version qui change un réglage `simulation` de l'autorité, la même valeur dans la file
  datée des deux pistes, **au même numéro de pas** — le premier qu'aucune n'a commencé. C'est le
  crochet de réglages du nœud S1 (`SettingsFanout`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, lot `frame-L3`) qui
  l'appelle : `frame-L9` y branche l'imposition, sans toucher S1. Dans l'autre sens, et pour
  les seuls réglages d'horloge (`frame.time_scale`, `frame.clock_mode`) : une paire n'a qu'une
  horloge, celle du miroir ; ses valeurs sont imposées à l'autorité par la même fonction
  (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15), et les écrire sur l'autorité rend `setting.imposed_by_authority`, avec le
  miroir pour piste qui impose ;
- client distant (P9) : posée par la connexion, à son ouverture puis à chaque changement venu du
  serveur, par la même fonction (`impose`, §4).

Écrire une valeur imposée (`setting.set nom@piste`) rend `setting.imposed_by_authority`, avec la
piste qui fait foi ; `setting.source.list` montre l'imposition comme ce qui gagne, et d'où elle
vient. `impose` et `release_imposed` sont du socle (lot L1) : la mécanique de l'option ne fait que
les appeler (`frame-L9`).

**3. L'empreinte des réglages de simulation.** `setting.get_fingerprint {track}` rend
l'empreinte (`ContentHash`) des réglages `simulation` de la piste, rangés par nom, valeurs sous
leur forme canonique : deux mondes qui la partagent jouent la même partie. P9 la compare à
l'ouverture d'une connexion et refuse un client qui ne l'a pas (« doit correspondre ») ;
en P1, `frame.pairing.status` la compare entre les pistes d'une paire, et le test
`mirror_track_simulation_settings_imposed` aussi.

**4. Les secrets : à P9b.** Un jeu en ligne gardera sur la machine du joueur des valeurs qui ne
doivent jamais sortir du processus en clair (un jeton de connexion). Aucun réglage de P1 n'en a
l'usage : le drapeau n'est donc pas écrit en P1 (un code sans usage n'entre pas). P9b l'ajoutera
par amendement de ce design, avec cette règle : une valeur secrète n'a que la source de session
(posée par la connexion ou la ligne de commande, jamais écrite sur le disque par le registre), et
elle est masquée dans le journal, le relevé, l'export, les sujets et `setting.get`.

**Les réglages du multijoueur posés en P1, et la règle de leurs défauts.** Chacun est déclaré par
la crate qui s'en sert, dans son domaine — sauf les `command.play.*`, que la façade déclare dans
`CommandCoreSettings` (`001-core-sommaire-et-validation.md` §9, lot `core-L7`), comme les autres réglages de `t3dd_command`,
qui ne dépend pas du registre des réglages ; aucun n'est un nombre de la machine (DEC-105) : ce
sont des durées, des fractions du pas, des capacités de format, ou des règles sur d'autres
réglages.

| Réglage | Design | Défaut et sa règle | Option qui le fait exister |
|---------|--------|--------------------|----------------------------|
| `engine.role` | `001-core-sommaire-et-validation.md` §3.12 | `solo` | toujours |
| `command.play.max_per_second`, `max_per_tick`, `max_lead_ms`, `late_policy` | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 | 600 par seconde ; `auto` = ⌈par seconde ÷ cadence⌉ ; 250 ms ; `apply_now` | toujours |
| `command.play.max_players`, `pending_capacity`, `seq_sources_per_player`, `held_per_player` | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 | 64 joueurs ; `auto` = actions par pas × joueurs × pas d'avance permis ; 4 sources ; 64 commandes tenues | toujours |
| `ecs.authority.check` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9 | `off` | toujours |
| `ecs.apply.world_batch_rows_per_step`, `ecs.apply.world_batch_bytes_per_step` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9 | 16 384 lignes et 2 Mio par pas, la plus petite des deux s'applique ; **`simulation`**, donc imposés au miroir d'une paire ; une propriété du jeu, jamais une valeur de la machine (DEC-148) | toujours |
| `ecs.rollback.window_ticks` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9 | `auto` = 0 pour un monde qui ne prédit pas, ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ pour un monde qui prédit (30 pas à 120 pas par seconde), au plus 4 096 — le plus grand `auto` possible vaut 2 000 | `rollback` |
| `ecs.rollback.max_bytes` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9 | 1/256 de la mémoire permise, **pour tout le processus**, partagé à parts égales entre les mondes qui prédisent, parts recalculées au lot de service quand l'un arrive ou part (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §9) | `rollback` |
| `frame.resim.budget_permille`, `frame.effects.late_max_ms` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | 500 ‰ du pas ; 100 ms | `rollback` |
| `frame.pairing.compare` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | faux (une paire a un seul miroir en P1 : aucun réglage du nombre) | `paired-tracks` |
| `command.play.pair_queue_capacity` | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 | `auto` = 2 pas d'actions au plus | `paired-tracks` |
| `command.play.log_capacity` | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 | `auto` = actions de la fenêtre | `rollback` |
| `frame.effects.max_per_step`, `frame.effects.ledger_capacity` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | 4 096 effets par pas ; `auto` = effets de la fenêtre | `rollback` |
| `frame.rewind.from_start` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9 | faux (vrai : la piste principale naît `predicting`, portée `all`) | `rollback` |

L'avance permise d'une action et la profondeur de retour d'un monde qui prédit sont **un seul
réglage**, `command.play.max_lead_ms` : deux réglages auraient permis une combinaison incohérente
(une action admise plus loin que le monde ne peut revenir), ce que REG-6 interdit.

Un réglage d'une option absente du build **n'existe pas** (comme celui d'un module absent, §3.2) :
`setting.describe` rend `command.module_absent` avec l'option et le module qui l'apporte. Les
réglages du réseau lui-même (`net.*` : cadence d'envoi, budget d'octets, quantification,
simulateur de conditions) appartiennent au module `net` (P9) et n'existent qu'avec lui.

### 3.18 Les familles réservées, et les règles qu'elles tiennent (seconde passe)

Des modules à venir déclareront beaucoup de réglages. P1 n'en déclare aucun, mais pose **leur nom
et leur règle**, pour qu'aucun ne naisse en dur ni d'après la machine de mesure. Les domaines sont
réservés par `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 (le domaine d'un réglage est celui de son module) :

| Famille | Module (chantier) | Ce que ses réglages tiendront | Règle posée en P1 |
|---------|-------------------|-------------------------------|-------------------|
| `debug.*` | `debug` (DEC-144) | catégories du dessin de débogage (`debug.draw.<catégorie>.enabled`, éteintes par défaut), couleurs, échelles, vues | marque `only_in = development` ou `test` (§3.3) ; réglages à clé par catégorie ; **le débogage ne change jamais la simulation** : aucun réglage `debug.*` n'est `simulation` (refus de la macro) |
| `anim.*` | `anim` (P6b, DEC-180) | nombre d'influences, tolérance du codec de clips ; **ni cadence ni budget d'une famille** : la cadence de la recherche du motion matching (5 à 20 Hz) est celle de sa famille (`SystemFamily`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 9) et son budget vit sous la seule clé `frame.family.<famille>.budget_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9) | ce qui touche la **classe A** (l'autorité) est `simulation` et `scope = track` ; ce qui touche la classe B est local, jamais `simulation` |
| `npc.*`, `nav.*`, `crowd.*` | modules de P6d (DEC-170, DEC-171) | niveaux de détail de l'IA, rayons de perception, paramètres des chemins ; **ni budget ni cadence de famille ici** : le budget de temps d'IA par pas vit sous la seule clé `frame.family.<famille>.budget_permille` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9, par exemple `frame.family.npc_decide.budget_permille`), la cadence de décision ou de perception est celle de la famille (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 9) | un nom de famille est un seul segment `snake_case` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) ; ce budget est une **fraction du pas**, jamais une durée fixe, et le quota qui en sort est relevé, donc rejoué tel quel (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16) ; un système `predicted` ne prend jamais de quota mesuré à l'horloge (une coupe à l'horloge changerait le monde selon la machine : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8) ; les noms sont en anglais (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) |
| `audio.*` | `audio` (P6b) | ci-dessous | lus et adaptés au démarrage, **jamais figés d'après la machine de mesure** (DEC-148) |
| `ui_access.*` (troisième passe) | `ui_access` (P3b, P6b ; T-UI-7 ; le module de l'accessibilité, à côté de `ui`) | taille de texte, contraste, mode de vision des couleurs, réduction du mouvement, sous-titres et leur taille | `scope = user`, `writer = player` ; défaut dérivé des faits `platform.a11y.*`, écrit dans le profil à sa création (§3.4) ; défauts aux minimums de XAG 101 et 102 et des Game Accessibility Guidelines, `origin = "standard: …"`, aucun nombre posé en P1 |
| `input.*` (troisième passe) | module `input` (P2, P6b, P7 ; T-JEU-11, T-JEU-12) | cartes d'entrées (intentions nommées), inversion par axe, bascule et maintien, sensibilité | `scope = user`, `writer = player` ; une carte est une donnée rechargeable à chaud ; la ligne directrice XAG 107 est le plancher (DEC-206) |
| `world.cell.*`, `world.source.*`, `world.layer.*` (troisième passe) | module `world` (P6 ; T-MON-1, T-MON-4, T-MON-6) ; le domaine `world` reste au socle et le module ne prend que les sous-domaines cédés (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.1, DEC-218), réglages compris | taille de base des cellules (`world.cell.base_size_m`), hystérésis (`world.cell.hysteresis_m`), budgets d'activation (`world.cell.activation_budget_permille`), rayon et vitesse de référence d'une source de streaming (`world.source.radius_m`, `world.source.reference_speed_mps`) | la taille de cellule change le sens de chaque `CellKey` : `simulation`, sources projet seulement, `takes_effect = build` ; le rayon est **dérivé** (`v × L + r`, T-MON-4) des faits de lecture du disque de P4, jamais une valeur de la machine de mesure ; un budget d'activation est une **fraction du pas** ; une hystérésis est une distance |
| `water.*`, `traffic.*` (troisième passe) | modules `water` (P6c) et `traffic` (P6d), domaines réservés (`001-core-sommaire-et-validation.md` §3.2) | cascades de l'océan ; niveaux de circulation (flux, agrégé, simulé, physique) et leurs seuils | par profil de plateforme ; les niveaux de circulation se choisissent par le **budget**, jamais par la seule distance (T-MON-14) |
| `effects.*` (troisième passe) | `effects` (P6b ; T-EFX-24) | plafonds (instances, particules), quatre niveaux de détail (plein, demi-débit, demi-résolution, flipbook) et leur hystérésis, taille de grille, résolution de rendu des effets | **par plateforme** (profils, §3.5) ; le budget est en temps GPU par image mesuré par horodatage, déclaré en **fraction de la période d'image** (`effects.gpu_budget_permille`), jamais en nombre de particules ; défaut dérivé du profil de la plateforme |
| `editor.*` (troisième passe) | module `editor`, hôte `editor` seulement (P3b, P8) | disposition des panneaux, raccourcis, thèmes, échelle par écran (à clé par écran) | `only_in = development` ; `scope = user` ; **jamais dans le projet versionné** : la macro refuse les sources `project`, `platform` et `scene` pour cette famille ; ce qui est propre au poste (l'échelle d'un écran) vit dans `.t3dd/local/` (§3.11) |

**Les réglages audio par plateforme** (demande du chantier audio à ce design). La taille de bloc
qu'un périphérique accepte, sa période et sa latence se **lisent à l'ouverture du flux** et se
relisent à chaque changement de périphérique (un casque débranché) ; ils deviennent des **faits**
(§3.6 : `audio.device.min_period_frames`, `audio.device.default_period_frames`,
`audio.device.max_period_frames`, `audio.device.sample_rate`, lus par le module audio et donnés au
registre comme les autres faits, P6b). Les réglages qui en dépendent ont un défaut **dérivé**,
jamais un nombre de la machine de mesure ; leur déclaration est à `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` (P6b), dans cette forme.
Ces réglages tiennent les choix de DEC-185 : le mélangeur est le nôtre sur `cpal`, **sans** son
option `realtime` (qui tirerait `audio_thread_priority`, MPL-2.0), donc aucun réglage ne règle une
priorité de fil audio par cette voie ; les valeurs publiées passent au fil audio par la file sans
attente `rtrb` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`SpscRing`), jamais par un verrou ; l'horloge du périphérique fait
foi, d'où des tailles de bloc lues sur lui et des dates en échantillons (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) :

| Réglage (déclaré en P6b) | Type | Défaut, et d'où il vient | Machine |
|--------------------------|------|--------------------------|---------|
| `audio.block.start_frames` | entier (unité : échantillons) | `derived(audio_start_block, reads = ["audio.device.min_period_frames", "audio.device.default_period_frames"])` : la plus petite période que le périphérique déclare, si elle tient sous la période par défaut, sinon la période par défaut ; `reasoning:` la latence la plus basse que le système accepte ; à mesurer par `bench/audio-latence` (B-AUD-1) | `derived` |
| `audio.block.max_frames` | entier (échantillons) | `derived(audio_max_block, reads = ["audio.device.max_period_frames"])` : la plus grande période déclarée, bornée par `audio.block.max_ms` ; le bloc monte jusqu'à elle après des sous-alimentations, jamais au-delà | `derived` |
| `audio.block.max_ms` | réel (ms) | `machine = none` : 10 ; `reasoning:` au-delà, un son de jeu se sent en retard ; **hypothèse, à relire** au design de P6b | `none` |
| `audio.loudness.target_lkfs` | réel (unité : LKFS) | par **profil de plateforme** (§3.5) : −24 pour une console de salon, −18 pour un appareil portable ou un téléphone, d'après le document ASWG-R001 de Sony (v1.10, 2013) cité par **des sources secondaires** : **hypothèse, à relire** sur le texte de Sony avant le design de P6b (question ouverte de P6b) ; le défaut déclaré, sans profil, est −24 | `none` (un choix de mixage, pas une capacité ; ce qui varie est la plateforme, portée par son profil) |
| `audio.loudness.true_peak_dbtp` | réel (unité : dBTP) | −1, même source, même réserve | `none` |

La liste fermée d'unités de la réflexion (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) prend pour cela les **décibels** (`dB`,
`dBTP`), la **sonie** (`LKFS`) et les **échantillons** (`samples`). Ce que P1 vérifie, sans le module
audio : la table de machines synthétiques (§3.6) gagne trois périphériques audio synthétiques
(une période minimale de 32, de 128 et de 480 échantillons), et `resolves_on_synthetic_machines`
y vérifie qu'un réglage déclaré dans cette forme par un module de test tient dans ses bornes.

### 3.19 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| dossier du fichier utilisateur (§3.11) | `%APPDATA%` | l'interface de sauvegarde du constructeur (P7) | `$XDG_CONFIG_HOME` | dossier de l'application | `~/Library/Application Support` | dossier de l'application | l'interface de sauvegarde du constructeur (P7) | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage`, OPFS et IndexedDB (P8b) ; derrière `StorageBackend` partout | `setting.user_file` réglable ; dossier illisible : le jeu démarre sur les autres sources (§3.11) | macOS mesuré ; le reste conçu sans être mesuré |
| écriture sans perte d'un fichier, par le mécanisme commun de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 | chemin de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21 | idem | idem | idem | idem | idem | idem | idem | — | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.21 |
| faits de la machine (cœurs, mémoire, énergie, plus tard GPU, écran) : lus au démarrage et en marche (§3.6) ; ce qu'un système ne dit pas manque, et la règle prend son repli nommé | lus | lus par le kit | lus | lus | lus | lus | lus par le kit | ce que le navigateur dit | les machines synthétiques en CI (§3.6) | règles écrites pour toutes ; mesurées sur le M2 Max seulement |
| faits du périphérique audio (`audio.device.*`, §3.18), lus à l'ouverture du flux par `cpal` (DEC-185) | WASAPI | l'interface du kit, non vérifié | ALSA | l'interface audio d'Android | Core Audio | Core Audio | l'interface du kit, non vérifié | Web Audio (P8b) | périphériques audio synthétiques en CI ; un fait absent prend le repli nommé de sa règle | P6b ; rien mesuré en P1 |
| faits d'accessibilité de la plateforme (`platform.a11y.*`, troisième passe, §3.4), lus au démarrage et à leur changement, valeurs de départ d'un profil | mise à l'échelle du texte, contraste élevé, animations réduites, sous-titres, par les réglages d'accessibilité du système | les réglages d'accessibilité du kit, non vérifié | selon le bureau (portail d'accessibilité du bureau), non vérifié | échelle de police et options d'accessibilité du système | taille du texte, contraste, réduction des animations, sous-titres du système | taille dynamique du texte, contraste, réduction des animations, sous-titres | les réglages d'accessibilité du kit, non vérifié | les préférences du navigateur (`prefers-reduced-motion`, `prefers-contrast`), P8b | un fait absent : le défaut déclaré du réglage, dit | conçu ; rien mesuré en P1 ; macOS lu en P3b |
| classe d'appareil (`device.class`, troisième passe, DEC-215), plafond du budget mémoire | `desktop` ou `laptop` (lu : batterie présente ou non) | `console` | `desktop` ou `laptop` (même lecture) | `phone`, `tablet` ou `handheld` (taille d'écran et type d'appareil du système) | `desktop` ou `laptop` (même lecture) | `phone` ou `tablet` (modèle de l'appareil) | `console` | `browser`, donné par l'hôte (la page de Trillion3D au chemin 1, la nôtre au chemin 2) | sans lecture possible : `desktop`, dit au journal ; l'hôte peut le donner | conçu ; macOS lu en P1 par la façade |
| fil appelant et mémoire rendue (`host.caller_may_wait`, `memory.returns_to_system`, troisième passe) | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | **faux ; faux** (fil principal d'une page, mémoire de WebAssembly ; aux deux chemins : le module de jeu de Trillion3D au chemin 1, notre moteur au chemin 2, P8b) | — | conçu ; le web en P8b |
| lecture des fichiers de l'auteur | `toml_edit` (option `author-files`, hôte de développement) | table cuite | `toml_edit` | table cuite | `toml_edit` | table cuite | table cuite | table cuite | un jeu livré lit la table cuite et le JSON du joueur | indépendant de la plateforme |
| lecture d'un réglage dans une boucle chaude : un champ de la copie publiée | idem | idem | idem | idem | idem | idem | idem | idem | — | `prep-reglages-lecture` sur le M2 Max ; x86-64 conçu (l'ordre de la mémoire diffère, la copie publiée ne dépend d'aucun ordre : aucune lecture atomique) |

### 3.20 Troisième passe : la portée de la personne, les familles neuves, l'éditeur (DEC-185 à DEC-210)

- **La portée `user`** est définie au §3.4 : la seule portée « de la personne » (accessibilité, cartes
  d'entrées), sous un seul nom pour T-UI-7 et pour le code de jeu ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et
  les modules de P2, P3b, P6b et P7 y renvoient.
- **Les familles neuves** (`ui_access.*`, `input.*`, `world.cell.*` et les autres sous-domaines cédés
  de `world`, `water.*`, `traffic.*`, `effects.*`, `editor.*`) sont au §3.18, avec leur règle ; P1 n'en déclare aucun réglage.
- **La cible `module` d'un rechargement** (`takes_effect = reload(module)`, §3.10) est, pour un module
  du jeu, **le rechargement de son code** (P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`) sur le poste de développement ; dans un
  jeu livré, qui n'a pas de rechargeur (DEC-203), un tel réglage prend effet au prochain lancement, et
  le schéma le dit.
- **Un jeu livré ne laisse changer que les réglages « au joueur »** (`writer = player`, §3.8) : la
  règle tient pour la portée `user` comme pour les autres.
- **L'éditeur, jamais dans le projet versionné** : disposition des panneaux,
  raccourcis, thèmes et échelle par écran sont des réglages `editor.*` de portée `user` (le fichier de
  l'utilisateur, hors du projet) ou propres au **poste** (`.t3dd/local/`, non versionné, §3.11) ; la
  macro refuse pour eux les sources `project`, `platform` et `scene` (`setting.source_not_allowed`).
  DEC-145 le disait des réglages ; la disposition l'est aussi.

- **Lire et écrire par l'interface de stockage** (DEC-215, T-WEB-5, les deux chemins de l'export
  web : au chemin 1, le stockage de Trillion3D derrière `StorageBackend` ; au chemin 2, notre moteur
  dans le navigateur, P8b, avec `WebStorage`). Les fichiers de l'auteur, le fichier du joueur, les fichiers de profil
  (§3.4), le fichier utilisateur de développement et le schéma passent par `StorageBackend`
  (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7), par des chemins logiques (`project`, `user`, `local`) ; `t3dd_settings`
  n'appelle jamais `std::fs`. La lecture reste en tâche de fond et l'écriture garde la promesse de
  `persist` (§3.11). Sur le web, les fichiers du joueur et des profils vont dans `WebStorage` (OPFS et
  IndexedDB, persistance demandée). **Coût pour un jeu natif : rien** (`NativeFiles` fait ce que fait
  P1 aujourd'hui). Test `settings_round_trip_on_memory_storage` (L3).

**Les réglages de l'autre architecte, relus contre la grammaire et les règles de ce design** (accord de
la troisième passe) :

| Réglage (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) | Ce que ce design en dit |
|------------------------------------------|-------------------------|
| `frame.output.background_rate_hz` | un `Option<Rate>` (§3.3) : vide, ou une cadence ; portée `output` (§3.4) ; sources utilisateur et session admises |
| `frame.ui.budget_permille` | nom conforme ; un budget en millièmes, la règle des budgets en fraction (§3.18) tenue |
| `frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille` (remplacent `frame.reload.max_pause_ms`) | noms conformes ; **relatifs au pas**, comme T-JEU-5 le veut : le plafond de toute la pause d'échange en pas nominaux (défaut 30, 250 ms à 120 pas par seconde, il suit la cadence), la durée maximale de la photo en millièmes d'un pas (défaut 1 000 ‰) ; la photo du monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6) **est** cette photo et se compare à ce second réglage, sans troisième nom |
| `frame.publish.threads` | nom conforme ; un entier au défaut **dérivé** (§3.3) : sa règle lit `task.frame_workers`, le fait `memory.copy_saturation_threads` (le nombre de fils où la copie en mémoire sature, mesuré sur la machine où l'on tourne, table des faits §3.6) et `cpu.levels` ; **avant la mesure**, elle prend les unités en usage du niveau de cœurs le plus rapide que le processus a le droit d'employer (`cpu.levels`, le premier niveau dont `CpuLevel::units_in_use` n'est pas nul, la décision 22 (`200-reglages-decision-022-validation.md`) point 11), borné par le nombre de workers de frame (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; jamais une valeur de la machine de mesure |
| `frame.output.redraw` | nom conforme ; un choix fermé (§3.3) ; portée `output` |
| `task.panic.on_system` | un choix fermé `suspend` \| `stop` (§3.3), nom conforme ; DEC-204 |
| `task.throttle.probe` | un choix fermé `auto` \| `off` ; à `off`, la sonde ne tourne pas et `cpu.throttled` est absent : elle ne coûte rien |
| `task.throttle.probe_iterations` | entier ou `auto` (défaut) : **dérivé** au démarrage de `clock.resolution_ns`, pour que la boucle dure au moins `task.throttle.min_resolution_multiple` pas d'horloge, avec un plafond de 1 048 576 tours ; nom conforme |
| `task.throttle.min_resolution_multiple` | entier, défaut 100, bornes 10 à 10 000 : la boucle de la sonde dure au moins ce nombre de pas d'horloge ; nom conforme |
| `task.throttle.factor_margin` | réel, défaut 0,25, bornes 0,1 à 4 : la marge au-dessus du rapport entre niveaux ; nom conforme |
| `task.throttle.level_ratio` (passe de cohérence du 2026-11-19 ; remplace `task.throttle.assumed_level_ratio`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.25 point 3 et §9) | **`Option<f64>`**, la forme facultative de §3.3 (une règle dérivée qui ne rend rien rend la valeur **vide**, `None`, ce que seule cette forme admet) ; `auto` (défaut) ; défaut **dérivé** : `derived(level_ratio_rule, reads = ["cpu.levels", "cpu.level_ratio"])` : capacité des niveaux donnée par le système (Linux, Windows), le rapport de capacité du niveau le plus rapide au plus lent ; un seul niveau, 1 ; niveaux sans capacité donnée (macOS, iOS, iPadOS), le fait `cpu.level_ratio` (§3.6) ; **fait absent : la règle rend la valeur vide, la sonde de bridage est bloquée et le dit** (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`) ; **aucun repli chiffré** (décision de l'agent qui conduit le chantier, 2026-11-19, DEC-142, DEC-105 point 1, DEC-148 point 2 : le 4 d'un seul M2 Max, mesuré sur un autre noyau que la boucle de la sonde, serait devenu la valeur de tout macOS et iOS) ; l'auteur qui connaît sa puce peut poser `task.throttle.level_ratio` dans un fichier de plateforme, et la provenance le dit ; bornes 1 à 50, unité « fois », source plateforme ; nom conforme |
| `task.throttle.level_calibration_ms` (même passe) | entier, défaut 20, bornes 5 à 1 000, ms, `machine = none` : la durée de l'étalonnage saturé qui donne `cpu.level_ratio` (le défaut de 20 ms est celui que le banc mesure, `PROBE_LEVEL_CALIBRATION_MS`) ; prise d'effet à la **prochaine mesure** (comme `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9) ; **à trancher par la mesure** (point R-M8 du §13) : la comparaison à une mesure longue de `prep-ordonnanceur` (Aprobe, course `calm`), lue par la règle d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9, que son architecte tient ; nom conforme |
| `task.throttle.level_interrupt_factor` (préparation de la validation, DEC-223 : la mesure du moteur se fait comme celle du banc ; **déclaré par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9**, qui fait foi, repris ici) | réel, défaut 2, bornes strictement au-dessus de 1 jusqu'à 10⁶ (comme le banc : à 1, une boucle de la durée attendue serait une interruption), « fois », `machine = none` : un rapport de durées, pas une capacité ; `reasoning:` une interruption dure des millisecondes quand la boucle témoin dure quelques microsecondes : au double de la plus grande médiane, une interruption reste bien au-delà, et un niveau lent garde ses durées ; c'est le facteur du banc (`A_INTERRUPT_FACTOR`) ; `to_measure: prep-ordonnanceur` (Aprobe : `probes_interrupted` et la séparation des deux groupes) ; prise d'effet à la prochaine mesure ; portée moteur, source plateforme et projet ; nom conforme |
| `task.throttle.level_least_durations` (même passe ; **déclaré par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9**) | entier, défaut 64, bornes 1 à 1 048 576, durées, `machine = none` (DEC-105 : un nombre minimal d'échantillons pour une médiane ne dépend pas de la machine) ; `reasoning:` les durées qu'un participant doit garder pour que sa médiane compte dans la durée attendue ; l'erreur type d'une médiane de n échantillons vaut environ 1,25 σ ÷ √n, soit 0,16 σ à 64 (0,22 σ à 32, 0,11 σ à 128) : contre une limite au double de la médiane, doubler le minimum gagnerait peu ; c'est le minimum du banc (`PROBE_LEVEL_LEAST_DURATIONS`), un choix raisonné, non mesuré ; **aucun participant au minimum : le fait `cpu.level_ratio` est absent**, avec cette raison ; **la place réservée par participant est une règle dérivée** (règle n°4 ; `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9 fait foi) : `max(level_least_durations, ⌈level_calibration_ms ÷ d⌉ + 1)` durées, où `d` est la meilleure durée de la boucle témoin vue à son étalonnage (la référence de la sonde) : elle tient toujours ce minimum, et toutes les boucles que la fenêtre laisse jouer au plus rapide, si bien qu'aucune durée n'est perdue faute de place et que **le minimum ne peut plus dépasser la place** (le refus de la fiche du banc disparaît ; toute la borne de 1 048 576 est atteignable) ; elle est réservée avant le départ, hors de toute frame, et `task.topology.get` en dit la taille (participants × place × 8 octets) ; `to_measure: prep-ordonnanceur` (Aprobe) ; prise d'effet à la prochaine mesure ; nom conforme |
| `task.throttle.confined_probes` (même passe ; **déclaré par `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §9 et §3.25 point 3**, qui font foi : ce design ne le redéfinit pas) | entier, défaut 0 (coupé), bornes 0 à 1 000, sondes, `machine = none` ; le troisième indice de la sonde de bridage : posé à N > 0, le fait dérivé `cpu.throttled` passe à vrai quand les N dernières sondes sont toutes plus lentes que `task.throttle.release_factor` fois la référence (un processus confiné aux cœurs lents), une sonde rapide le remet à faux ; à 0, rien de plus ne s'exécute ; prise d'effet à la sonde suivante, source plateforme ; **à trancher par la mesure** (TM-4 d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, son architecte) ; admis tel quel, nom conforme ; il s'ajoute à ce que lit `cpu.throttled` (§3.6) |
| `task.throttle.slowdown_factor` | **`Option<f64>`** (forme facultative, §3.3), défaut **dérivé** : `derived(throttle_factor_rule, reads = ["task.throttle.level_ratio", "task.throttle.factor_margin"])` (§3.3) : `task.throttle.level_ratio` × (1 + `task.throttle.factor_margin`) ; une machine **d'un seul niveau** : rapport 1, facteur 1,25 ; **Linux et Windows** : le vrai rapport des capacités des niveaux × 1,25 ; là où les niveaux n'ont **pas de capacité donnée** (macOS, iOS, iPadOS) : le rapport mesuré au démarrage (`cpu.level_ratio`), ou celui que l'auteur pose par fichier de plateforme ; sans l'un ni l'autre, `level_ratio` est vide, donc le facteur aussi : la sonde est bloquée (`level_ratio_unmeasured`) ; lu par le fait dérivé `cpu.throttled` (§3.6) |
| `task.throttle.release_factor` | **`Option<f64>`** (forme facultative, §3.3), défaut dérivé de `slowdown_factor` ; **vide** quand le facteur l'est ; le seuil de retour, distinct du seuil d'entrée ; lu par `cpu.throttled` ; **combinaison refusée** (REG-6, contrôle de l'ensemble `task.throttle`, §3.8) : `release_factor` ≥ `slowdown_factor` rend `setting.invalid_combination`, qui nomme les deux réglages et leurs sources ; le contrôle ne porte que sur deux valeurs présentes |
| `task.throttle.confirmations` | entier, défaut 3 sondes de suite ; lu par `cpu.throttled` |
| `task.throttle.max_probe_age_ms` | défaut de 10 intervalles de relecture de la topologie (dérivé de l'intervalle, jamais une durée de la machine de mesure) ; dès que la dernière sonde est plus vieille, `cpu.throttled` est absent ; **0 est refusé** (`setting.invalid_combination` par le même contrôle : un âge nul rendrait le fait toujours absent) |
| `task.service_class` | sa règle dérivée lit `[os, cpu.levels]` ; le défaut reste `economy` jusqu'à la remesure au calme ; `idle` n'est permis que là où il est mesuré (une limite d'appareil, §3.6) ; **il n'y a pas de choix `idle_while_imaging`** : la classe par image reste une candidate au §13 de `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, hors du choix fermé de P1 |
| `task.editor.class_while_playing` | nom conforme ; lu par le seul hôte `editor` : il prend `only_in = development` (§3.3), si bien qu'il n'existe pas dans un jeu livré — **demande à l'autre architecte** de l'écrire ainsi |
| les nouveaux réglages qui prennent les sources « utilisateur » et « session » et la portée `output` | admis tels quels ; aucune autre source n'est demandée |

Le profil de build `game-release` (`panic = "unwind"`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) n'est pas un réglage :
c'est un profil de Cargo, hors du registre (§3.13) ; ce design n'y ajoute rien.

**Coût éteint, en un mot.** Une portée de plus, sans entrée tant qu'aucun profil n'existe ; des noms de
familles réservés ; un attribut de source refusé pour l'éditeur.

