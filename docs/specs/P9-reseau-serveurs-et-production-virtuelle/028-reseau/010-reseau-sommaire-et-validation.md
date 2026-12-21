# Design — Le réseau multijoueur : transport, réplication, prédiction, serveur de simulation sans fenêtre

| | |
|---|---|
| **Chantier** | P9 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Décisions du mainteneur appliquées** | DEC-101, DEC-116, DEC-136, DEC-137, DEC-147, DEC-168, DEC-169, DEC-198, DEC-215, DEC-296, DEC-298, **DEC-302** (le serveur confirme chaque zone ; un seul découpage ; appel refusé compté sans expulsion hors quota ; identité retrouvée après coupure), **DEC-304** (zones fixes de cellules et jeton de transfert signé ; canal saturé refuse d'abord les arrivées ; cacher ce que le joueur ne doit pas voir en option ; reprise par photo périodique), DEC-313, DEC-323, DEC-330, DEC-332, DEC-345, **DEC-355** (dix réponses du réseau), **DEC-358** (cinq réponses du réseau), **DEC-360** (`ring` admis dans le seul module réseau ; plan de contrôle en gRPC, paquets de jeu à notre format ; orchestration par une interface de cycle de vie, réalisation locale et réalisation Kubernetes) |
| **Specs d'entrée** | `001-etude-reference.md` (spec de l'app de référence, relue le 2026-12-18, EX-1 à EX-46, Q-1 à Q-25) ; études `002-…` à `009-…` du même dossier (dont `009-…` du 2026-12-18, Q-26 à Q-30) ; briefs `000-presentation-du-chantier/001-chantier-reseau.md` et `002-chantier-serveurs.md` |
| **Crates concernées** | `t3dd_net_wire` (neuve), `t3dd_net` (existe, vide), `t3dd_net_quic` (neuve), `t3dd_net_websocket` (neuve), `t3dd_net_browser` (neuve), `t3dd_replication` (existe, vide), `t3dd_server` (neuve) ; une partie de `t3dd_ecs` (un type, une origine de lot), de `t3dd_editor_tools` |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/` (rôles de piste, pas rejouable, pistes appariées, rafales de resimulation, phase `send`, effets à clé), `004-monde-entites-et-composants/` (`replicated`, `predicted`, `Predicted`, `Authority`, `ReplicationGroup`, marques de ligne, photo, empreintes, `World::extract`), `007-commandes-et-pilotage/` (estampille, porte unique, table des actions datées), `001-socle-du-moteur-et-reglages/` (rôles `host`, `join`, `server`, `scripted_player` ; hôte `Server`), `005-ordonnanceur-de-taches/`, `006-scenes-et-sauvegarde/` ; relus : `docs/specs/P5-physique/027-physique/` (rejeu par îlot), `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/` (livraison), `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/` (parties 007 à 014 ; sa tête n'existe pas encore) ; en aval : éditeur (P8), export web (P8), Trillion3D Server (autre projet, DEC-137) |

Sources lues pour ce design, le 2026-12-18 : la spec `001-…` en entier (sections 1 à 16) ; les études
`002-…` à `009-…` ; les deux briefs ; `AGENTS.md`, `.claude/agents/architecte.md`, la section
« architecte » de `docs/regles/18-details-des-roles.md`, le gabarit `docs/regles/gabarits/design.md`,
les règles `02` à `05` et `07` à `11` ; DEC-136, DEC-137, DEC-198, DEC-298, DEC-302, DEC-304, DEC-313,
DEC-323 à DEC-358 (texte complet en fin de les specs) ; les parties des designs de
P1 nommées dans la partie 011 ; `crates/t3dd_ecs/src/identity/mod.rs` (`MachineId`, `Authority`,
`ReplicationGroup`, `Predicted` existent ; `NetIdentity` n'existe pas) ; `crates/t3dd_net` et
`crates/t3dd_replication` (manifestes seuls) ; `Cargo.toml` (`quinn` déjà épinglé sans options,
`tokio` sans options par défaut). Lu sur internet le 2026-12-18 : l'API de crates.io (versions,
licences, dépendances et options de `quinn` 0.11.12, `quinn-proto` 0.11.19, `quinn-udp` 0.6.3,
`wtransport` 0.7.2, `wtransport-proto` 0.7.2, `web-transport-quinn` 0.14.0, `rustls` 0.23.49, `ring`
0.17.14, `rustls-graviola` 0.4.6, `graviola` 0.4.6, `rustls-rustcrypto` 0.1.0-pre.0,
`rustls-platform-verifier` 0.7.1, `tungstenite` 0.30.0, `tokio-rustls` 0.26.6, `mdns-sd` 0.23.1,
`tonic` 0.14.11, `prost` 0.14.6 et leurs dépendances) ; le source publié de `quinn-proto` 0.11.19
(`src/crypto.rs`, `src/config/mod.rs`), de `wtransport` 0.7.2 (`src/config.rs`, `src/tls.rs`), de
`rustls-graviola` 0.4.6 (`src/suites.rs`) et de `rustls-rustcrypto` 0.1.0-pre.0 (`src/quic.rs`) ;
MDN, « Mixed content » (modifiée le 2026-08-15). Chaque section cite ses sources là où elles servent.

**Ce que ce design décide, en cinq lignes.**
1. **Aucun second mécanisme** (D12) : la réplication lit les marques de ligne du monde de P1, les
   entrées sont les commandes estampillées de P1, la correction est la rafale de P1 et le rejeu par
   îlot de P5. Ce design ajoute le fil, la pertinence, la priorité, le codage et la mesure.
2. **Un écrivain par connexion, en parallèle, sur le seul changé** : chaque envoi lit les lignes
   changées depuis la version acquittée par ce destinataire, rangées par cellule ; une entité qui ne
   change pas ne coûte rien ; aucun objet n'est comparé (EX-3, EX-4, EX-5).
3. **Trois paliers de précision et de cadence par distance, quantifiés une fois par palier**, puis
   écart contre deux références acquittées, résidu prédit et codeur à intervalles (DEC-358).
4. **QUIC en natif, WebTransport au web, WebSocket en repli**, derrière une interface de transport ;
   valeurs en datagrammes, structure du monde en flux fiable atomique, acquittement porté par le
   datagramme d'entrée (DEC-355, étude `009-…` §16.8).
5. **Le serveur de simulation est le même programme sans fenêtre** : une piste `authority` par canal
   de jeu, plusieurs canaux par processus, rien de global ; le protocole commun avec Trillion3D Server
   vit dans une petite crate sans dépendance du moteur (DEC-137).

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §9, §11, §16) et, pour chaque section déplacée, son titre avec le lien vers
sa partie.

| Partie | Contenu |
|---|---|
| [011-reseau-objectifs-exigences-et-existant.md](011-reseau-objectifs-exigences-et-existant.md) | 1. Objectifs (détail) ; 2. Réponses aux `EX-1` à `EX-46` et `Q-1` à `Q-30` ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; demandes aux autres specs |
| [012-reseau-architecture-transport-connexion-et-securite.md](012-reseau-architecture-transport-connexion-et-securite.md) | 3.1 à 3.3 : architecture, crates, modules, une frame côté serveur et côté client, une partie de bout en bout, petites et grosses machines, table des chemins ; 3.4 à 3.9 : interface de transport et ses réalisations, chiffrement, admission, délais, fermeture, reprise, découverte locale, sécurité et quotas ; 5. Modèle d'exécution ; 6. Mémoire |
| [013-reseau-replication-pertinence-paliers-et-codage.md](013-reseau-replication-pertinence-paliers-et-codage.md) | 3.10 à 3.16 : description de l'état, détection par destinataire, filtres composables, confirmation des zones, priorité et budget, paliers, arrivée d'un joueur, appels distants, références et groupes ; 3.17 à 3.21 : quantification, références acquittées, résidu prédit, codeur à intervalles, paquet, acquittements, gros états, table des types, décodeurs sûrs |
| [014-reseau-temps-entrees-prediction-et-corps.md](014-reseau-temps-entrees-prediction-et-corps.md) | 3.22 à 3.28 : horloge réseau, réserve d'entrées, entrées en retard, prédiction et correction, copies distantes, quatre modes des corps, compensation de latence |
| [015-reseau-serveur-de-simulation-et-protocole-commun.md](015-reseau-serveur-de-simulation-et-protocole-commun.md) | 3.29 à 3.37 : programme serveur, canaux, cycle de vie, saturation, passage en deux temps, photo périodique, spectateurs et rejeu, protocole commun |
| [016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md) | 4. API publique ; Réglages ; 10. Stack et dépendances ; 12. Tests et mesures ; 13. Écarts, risques, brevets, questions ; 14. Lots ; 15. Précisions |

## 1. Objectifs et non-objectifs

Détail : [011-reseau-objectifs-exigences-et-existant.md](011-reseau-objectifs-exigences-et-existant.md).

Ce design fait voir le même monde à plusieurs machines. Il branche sur le multijoueur par défaut de
P1 (DEC-136) le transport, la pertinence, la priorité, la compression, l'horloge réseau, la
correction des clients distants et la mesure. Il conçoit aussi le serveur de simulation sans fenêtre
et le protocole commun avec Trillion3D Server (DEC-137). Les services en ligne (annuaire,
appariement, comptes, relais, orchestration) restent dans Trillion3D Server : ce design n'en écrit
que les messages et les interfaces.

**En quoi ce système fait mieux qu'Unreal.** Unreal est le concurrent à battre, jamais un modèle.
Chaque ligne dit ce qu'il fait (spec `001-…`, ou étude `009-…` quand elle le lit), ce que nous
faisons, le gain attendu et le banc qui le montrera. Aucun chiffre n'est encore mesuré chez nous.

| Unreal fait (constat sourcé) | Nous faisons | Gain attendu | Banc ou test |
|---|---|---|---|
| Comparaison des propriétés à une ombre, par objet et par trame, sur le fil de jeu (flux 1, NET-F3, NET-F6) ; Iris sonde les objets non marqués (flux 3) | Lecture des marques de ligne de P1, comparées au pas acquitté de chaque destinataire ; aucune comparaison d'objet ; une entité immobile ne coûte rien | coût serveur proportionnel aux lignes changées dans la portée, pas aux objets du monde | `bench/reseau-serveur` (coût par entité et par connexion), test `still_world_costs_no_send_work` |
| Pertinence, priorité, sérialisation par connexion sur un fil (classique) ; filtrage, quantification, priorisation séquentiels chez Iris (flux 3, NET-F4) | Un écrivain par connexion, tâche parallèle de l'ordonnanceur ; quantification parallèle par magasin ; aucun verrou | joueurs par serveur au moins le double d'Unreal à temps de pas égal, sur la même scène (Unreal annonce 100 joueurs, page « Introduction to Iris » 5.8, étude `009-…` §16.12) | `bench/cmp-reseau` (scène `cmp-reseau-100`, deux moteurs), `bench/serveurs-simulation` |
| Un état quantifié par objet, partagé, précision réglée par acteur (flux 6 point 9 ; étude `009-…` §16.4) | Trois paliers de précision et de cadence par distance, quantifiés une fois par palier (DEC-358) | octets par observateur qui cessent de croître avec les objets lointains (Sky : 10 061 joueurs sur un serveur, étude `009-…` §16.4) | `prep-reseau-fidelite-distance` |
| Écart par classes de nombre de bits, sans codeur à probabilités (flux 3 point 6) ; 28 octets de chiffrement par paquet de 1 024 (flux 11 point 6) | Écart contre deux références acquittées, résidu prédit, codeur à intervalles par type ; datagramme de 1 200 octets | octets par joueur sous la moitié de ceux d'Unreal sur la même scène ; barre externe : 200 à 400 kbit/s par joueur (APNIC, 2019, étude `009-…` §16.3) | `prep-reseau-codage`, `bench/cmp-reseau` |
| Cadence serveur de 30 Hz (configuration livrée, spec §15) ; file d'entrées de 2 à 6 commandes (flux 5 point 4) | Simulation à 120 pas par seconde (DEC-116), 60 envois par seconde (DEC-358), réserve d'entrées de 2 pas qui redescend (DEC-355) | tampon serveur de 16,7 ms au lieu de 66,7 ms ; retard d'interpolation d'environ 25 ms au lieu de 50 ms (calculs de l'étude `009-…` §16.6, à mesurer) | `prep-reseau-cadence-envoi`, C-7 `bench/latence` |
| Une erreur de prédiction relance tous les objets prédits (NET-F25) ; copies simulées prédites vers l'avant par défaut (flux 5 point 3) | Rejeu de l'îlot touché seulement (DEC-330, 027 §3.12.4) ; copies distantes en mode explicite, interpolées par défaut, choix mesuré (EX-17) | coût d'une correction de l'ordre de k/n du coût d'Unreal (k îlots touchés sur n) | `prep-physique-retour`, `prep-reseau-copies-distantes` |
| Un paquet en clair accepté sur un lien chiffré, aucune mémoire anti-rejeu (CL-28) ; aucune reprise de connexion (flux 7 point 14) | Tout paquet QUIC authentifié, doublons jetés (RFC 9000 §12.3) ; reprise d'un joueur 300 s, identité vérifiée, son état revient (DEC-355) | aucun paquet non authentifié accepté ; un joueur qui revient retrouve son état | `plaintext_packet_refused`, `resume_restores_kept_state` |

**Ce qu'il apporte à C-10 et C-11.** Le réseau ne dessine rien : C-11 est sans objet direct. Pour
C-10 côté client, il ne prend rien au temps d'image : réception et décodage sur le fil réseau,
application au nœud 1 sous le budget de la frontière, correction par îlot ; le banc
`bench/cmp-objets-dynamiques` (CMP-1) en client connecté le vérifie. Côté serveur, le critère qui
compte est le temps de pas par joueur, mesuré par `bench/cmp-reseau` contre Unreal.

## 2. Exigences reprises des specs

[011-reseau-objectifs-exigences-et-existant.md](011-reseau-objectifs-exigences-et-existant.md)

## 3. Architecture

[012-reseau-architecture-transport-connexion-et-securite.md](012-reseau-architecture-transport-connexion-et-securite.md)

### 3.4 à 3.9 Transport, connexion, sécurité, reprise

[012-reseau-architecture-transport-connexion-et-securite.md](012-reseau-architecture-transport-connexion-et-securite.md)

### 3.10 à 3.16 Réplication, pertinence, priorité, paliers

[013-reseau-replication-pertinence-paliers-et-codage.md](013-reseau-replication-pertinence-paliers-et-codage.md)

### 3.17 à 3.21 Codage et format du fil

[013-reseau-replication-pertinence-paliers-et-codage.md](013-reseau-replication-pertinence-paliers-et-codage.md)

### 3.22 à 3.28 Temps, entrées, prédiction, corps

[014-reseau-temps-entrees-prediction-et-corps.md](014-reseau-temps-entrees-prediction-et-corps.md)

### 3.29 à 3.37 Serveur de simulation et protocole commun

[015-reseau-serveur-de-simulation-et-protocole-commun.md](015-reseau-serveur-de-simulation-et-protocole-commun.md)

## 4. API publique

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

## 5. Modèle d'exécution

[012-reseau-architecture-transport-connexion-et-securite.md](012-reseau-architecture-transport-connexion-et-securite.md)

## 6. Mémoire

[012-reseau-architecture-transport-connexion-et-securite.md](012-reseau-architecture-transport-connexion-et-securite.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes ni compteur partagé dans les données de jeu : une entité répliquée se nomme par `NetIdentity` (64 bits) et son handle de P1 ; les tampons du fil sont possédés et passent d'un fil à l'autre par les anneaux du socle. L'état répliqué est décrit par la réflexion à la compilation, jamais par un parcours à l'exécution | revue : aucun `Rc`/`Arc` dans `t3dd_replication` ; `net_identity_never_reused_in_session` |
| D2 | oui | Un écrivain par connexion, tâche de l'ordonnanceur ; quantification parallèle par magasin ; réception et décodage sur le fil réseau, hors de la frame ; aucun travail par connexion sur le fil de jeu (EX-5) | `prep-reseau-ecrivains` : 1 à N cœurs, 10 à 1 000 connexions ; `send_tasks_scale_with_cores` |
| D3 | oui | Aucun étage n'attend le réseau : le fil réseau et la boucle se parlent par anneaux bornés ; un paquet en retard ne retient aucun pas ; la contre-pression est comptée (`net.queue_full`) | `bench/frame-pipeline` de P1 avec un client connecté ; `network_never_blocks_a_step` |
| D4 | oui | Tampons à capacité gardée : paquets, registres par paquet, réserve d'entrées, références, files ; rien n'alloue par paquet ni par entité en régime établi (EX-6) | C-2 : `send_allocates_nothing`, `receive_allocates_nothing`, `coder_allocates_nothing` |
| D5 | oui | Description du fil tirée de la réflexion à la compilation (`replicated`, `quantize`), table des types négociée par nom stable et empreinte de forme (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13) ; aucune réflexion au pas | revue ; `wire_layout_built_at_registration` |
| D6 | non | Sans objet : le réseau ne compile ni nuanceur ni pipeline | — |
| D7 | non | Sans objet : le réseau ne dessine pas ; le lissage d'une correction passe par la publication de P1 | — |
| D8 | non | Sans objet : aucune barrière GPU | — |
| D9 | oui | Aucune logique interprétée dans le chemin du réseau ; un appel distant est une commande déclarée en Rust compilé, ses droits vérifiés par le moteur (EX-32) | revue ; `remote_call_capability_checked_by_engine` |
| D10 | oui | Le serveur se recharge par la photo de rechargement de P1 entre deux pas (DEC-137, brief serveurs) ; une table de types change avec une version de protocole négociée, jamais en silence | `server_code_swap_keeps_connections` (quand P7 le permet) ; `type_table_mismatch_refused` |
| D11 | oui | Le test local à plusieurs joueurs lance un serveur et des clients dans des processus enfants pilotés par commandes ; aucun état de session dans l'éditeur | `editor_local_play_spawns_processes` |
| D12 | oui | Le réseau est conçu dans l'ECS de P1 : `replicated`, `predicted`, `Authority`, `ReplicationGroup`, marques de ligne, photo et rafales ; positions `f64` absolues, codées relatives à une cellule ; un seul modèle de réplication et un seul de prédiction | `solo_matches_paired` (P1) étendu au transport bouclé ; `position_precision_same_far_from_origin` |
| D13 | oui | Aucune entrée-sortie dans un pas : les sockets vivent sur le fil réseau ; la photo périodique du serveur s'écrit en tâche de fond depuis la photo complète de P1 | revue ; sonde du mode de test de C-2 |
| D14 | oui | Petites crates en couches ; `t3dd_net_wire` sans dépendance du moteur (Trillion3D Server l'importe) ; aucun générique dans une API publique entre crates (transport en objet de trait) | C-1 ; `dev.crate_graph.check` ; `wire_has_no_engine_dependency` |
| D15 | oui | 120 pas, 60 envois, réserve de 2 pas, entrées datées sous le pas, interpolation des copies distantes à 1,5 intervalle ; aucune correction ne saute à l'écran : décalage résorbé à l'étage de sortie | C-7 `bench/latence` avec réseau simulé ; `correction_is_smoothed_not_snapped` |
| D16 | oui | Une entité qui ne change pas ne coûte rien au serveur ; un serveur sans connexion ne joue aucun nœud d'envoi ; un jeu solo sans module `net` n'a ni nœud ni fil réseau (DEC-101) | C-5 ; `still_world_costs_no_send_work` ; `solo_game_has_no_net_node` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `NET-F1` réseau posé sur le modèle objet | état répliqué déclaré par composant dans l'ECS de P1 (§3.10) | revue |
| `NET-F2` trois systèmes de réplication | un seul : filtres composables (DEC-355, §3.12) | revue |
| `NET-F3` tout sur le fil de jeu | écrivains parallèles, fil réseau à part (§5) | `send_tasks_scale_with_cores` |
| `NET-F4` parallélisme partiel | aucune étape séquentielle par connexion ; la seule section exclusive est l'application au nœud 1 du client (§5) | `prep-reseau-ecrivains` |
| `NET-F5` allocations dans l'envoi | tampons gardés (§6) | `send_allocates_nothing` |
| `NET-F6` travail refait quand rien ne change | marques de ligne contre pas acquitté ; dormance déduite (§3.11) | `still_world_costs_no_send_work` |
| `NET-F7` constantes en unités de monde | toutes les distances sont des réglages en mètres, cellule = cellule de partition (§3.12, réglages) | `interest_settings_have_no_literal` (contrôle `hardcoded`) |
| `NET-F8` paquet de 1 024 octets, fiable par canal, gel des gros envois | datagramme de 1 200 octets, gros états en flux à part, aucune fermeture sur file pleine (§3.19, §3.20) | `big_state_does_not_freeze_entity` |
| `NET-F9` quatre modèles de prédiction | un seul : photo, rafale, rejeu par îlot (§3.25) | revue |
| `NET-F10` temps serveur approximatif | horloge réseau estimée par aller-retour lissé, biais compensé (§3.22) | `clock_offset_unbiased_under_symmetric_delay` |
| `NET-F11` état global entre pilotes | rien de global ; plusieurs canaux par processus (§3.29) | `worlds_share_nothing` (P1) ; `two_channels_share_no_net_state` |
| `NET-F12` rôle permuté à la volée | aucun rôle dans l'entité (`Authority`, P1) | revue |
| `NET-F13` références par nom | `NetIdentity` générationnel ; dérivée de `StableId` pour le niveau (§3.16) | `level_identity_same_without_exchange` |
| `NET-F14` réplication transactionnelle entrelacée | sans objet : application d'un pas tout ou rien (P1) | — |
| `NET-F15` deux identités, pas d'atomicité entre objets | une identité réseau, groupes atomiques déclarés (`ReplicationGroup`, §3.16) | `group_applied_at_same_point` |
| `NET-F16` trois découpages | un seul, la cellule de partition (DEC-302) | `interest_uses_partition_cells` |
| `NET-F17` visibilité crue sur parole | le serveur décide et confirme chaque zone (DEC-302, §3.13) | `client_cannot_declare_unlisted_zone` |
| `NET-F18` défi sans preuve | aucun défi applicatif (DEC-355 Q-24) ; jeton vérifié (§3.6) | `forged_token_refused` |
| `NET-F19` appels sans ordre avec l'état | appel en pièce jointe, état d'abord par défaut (DEC-355, §3.15) | `call_arrives_after_its_state` |
| `NET-F20` violation qui ferme la connexion | refus compté, expulsion au-delà d'un quota seulement (DEC-302, §3.9) | `bad_call_refused_not_kicked` |
| `NET-F21` trois modes de corps inégaux | quatre modes, un seul par îlot, comptés (DEC-355, §3.27) | `island_has_one_mode` |
| `NET-F22` horloge du client dilatée de 2,5 % | une seule dilatation, bornée, visible, pour toute la piste (§3.23) | `dilation_bounded_and_reported` |
| `NET-F23` chiffrement sans exigence | QUIC chiffre tout ; aucun mode en clair hors bouclage mémoire (§3.5) | `plaintext_packet_refused` |
| `NET-F24` reprise limitée, par adresse | reprise par identité vérifiée, jamais par adresse (§3.8) | `resume_never_matches_by_address` |
| `NET-F25` une erreur relance tous les objets | rejeu de l'îlot touché (§3.25) | `island_resim_touches_only_its_bodies` (P5) |

## 8. Techniques appliquées

Le chemin de chaque plateforme vient de la table des chemins (§3.3, partie 012).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-NET-1` QUIC ou UDP à nous, compression par écart, réplication par intérêt, prédiction et réconciliation, retour en arrière en option | SHOULD | oui | QUIC (§3.5), écart contre références acquittées (§3.18), filtres composables (§3.12), rafales de P1 (§3.25) | à mesurer |
| `T-WEB-18` transport en interface, WebTransport d'abord, WebSocket en repli, navigateur toujours client | MUST | oui | §3.4 ; `t3dd_net_browser` ; aucun socket d'écoute au web | conçu sans être mesuré (navigateur) |
| `T-NON-66` un navigateur qui héberge | interdit | respecté | le rôle `host` est refusé à la réalisation du navigateur (§3.4) | — |
| `T-ECS-8` passage d'entités d'un monde à l'autre | MUST | oui (usage) | passage en deux temps entre canaux (§3.33) | à mesurer |
| `T-ECS-5`, `T-ECS-6` photo par bloc, identité entre architectures | MUST | oui (usage) | photo de P1 ; empreintes comparées entre serveur, bots et tests seulement (DEC-358) | mesuré ici (arm64) |
| `T-CPU-13` option `deterministic` | MUST | oui (usage) | prise par les modules qui prédisent (DEC-298) ; le réseau n'exige rien de plus | — |
| `T-IA-8` PNJ proches un par un, foule par graine, pertinence par cases | MUST | oui | filtre de cellule ; les foules ambiantes voyagent par graine (§3.12) | à mesurer |
| `T-PHY-6`, `T-PHY-13` rejeu par îlot, événements de destruction | MUST, SHOULD | oui (usage) | `choose_replayed_islands` de P5 (§3.27) ; un événement de cassure voyage, pas les morceaux | à mesurer |
| `T-ANI-14` classe A d'état d'animation répliquée | MUST | oui | la classe A est `replicated` ; la classe B jamais (§3.10) | à mesurer |
| `T-XR-6` regard et mains jamais répliqués sans accord | MUST | oui | refus à l'inscription d'un type marqué sensible sans réglage d'accord (§3.10) | `sensitive_type_not_replicated_without_consent` |
| `T-AUD-14`, `T-EFX-27` événements de présentation à clé ; seul l'événement d'effet voyage | MUST | oui | événements de présentation à clé stable, registre des effets de P1 ; aucun module d'effets ni d'audio sur le serveur (§3.15, §3.29) | `server_graph_has_no_presentation_module` |
| `T-MON-5`, `T-MON-15`, `T-MON-16` cellule datée, sauvegarde par écart, pertinence par clé de cellule | MUST | oui | chargement daté d'une cellule chez le client (DEC-169, §3.13) ; pertinence par `CellKey` (§3.12) | à mesurer |
| `T-MON-17` zones de serveur = ensembles de cellules | SHOULD | oui | §3.33 | à mesurer |
| `T-JEU-11`, `T-JEU-17`, `T-JEU-21` intentions datées, sauvegarde côté serveur au même format, capacités sans clés de prédiction | MUST | oui (usage) | entrées = commandes `input` (§3.23) ; photo périodique au format commun (§3.34) | à mesurer |
| `T-PIL-5` texte venu du réseau marqué non fiable | MUST | oui | noms de joueurs et messages lus par commande portent `untrusted` (§3.9) | `player_name_marked_untrusted` |
| `T-PHY-5` plusieurs mondes par processus | MUST | oui | plusieurs canaux par processus (§3.30) | `bench/serveurs-simulation` |
| `T-AUD-17` voix en module éteint, canal dédié | SHOULD | plus tard | la voix est un flux opaque à part, hors du budget d'état, conçue au design de l'audio (§3.15) ; le réseau donne la voie | conçu sans être mesuré |

Aucune technique MUST n'est en écart dans la première version (§13, partie 016).

### État de l'art

Recherches du 2026-11-18 (études `002-…` à `005-…`), du 2026-12-05 (`006-…` à `008-…`) et du
2026-12-18 (`009-…`, et les pages relues pour ce design, DEC-313).

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Précision et cadence par distance, représentation réduite des lointains | blog AWS, 2023-12-05 ; GamesBeat, 2023-09-09 (Sky, 10 061 joueurs) ; étude `009-…` §16.4 | octets par observateur bornés | oui, trois paliers (DEC-358) | `prep-reseau-fidelite-distance` |
| Écart prédit sur les derniers états acquittés ; codage entropique | documentation Netcode for Entities 1.9 (3 références, Huffman et Golomb) ; Gaffer on Games, 2015-01-04 (codeur arithmétique : 25 % de moins que l'empaquetage) ; étude `009-…` §16.5 | moins de bande | oui : 2 références (DEC-355), codeur à intervalles par type (DEC-358) | `prep-reseau-codage` |
| Modèle fixe ou adaptatif, mise à jour sur l'acquitté | page number-none.com (J. Blow), étude `009-…` §16.5 : 50,1 % adaptatif sans perte, 37,4 % fixe | robustesse à la perte | oui : modèle fixe par type, versionné ; adaptatif seulement sur l'acquitté, au banc | `prep-reseau-codage` |
| Deux voies : structure fiable atomique, valeurs non fiables | docs.rs `bevy_replicon` 0.45.11, lu le 2026-12-18, étude `009-…` §16.8 | aucune structure à moitié appliquée | oui | `structure_applied_whole_per_step` |
| Acquittement dans le datagramme d'entrée | recommandation de l'étude `009-…` §16.8 (`send_datagram` de quinn ne rend aucun acquittement, docs.rs) | zéro paquet de plus | oui | `prep-reseau-acquits` |
| WebTransport « Baseline 2026 » | notes de Safari 26.4 (2026-03-24) ; MDN ; étude `009-…` §16.2 | un seul modèle au web et en natif | oui | `prep-web-transport` |
| Certificat épinglé au navigateur : ECDSA P-256, 14 jours au plus | MDN et norme W3C ; étude `009-…` §16.2 | jeu web sans autorité de certification | oui (émis par Trillion3D Server) | `browser_pinned_certificate_accepted` |
| Multipath QUIC | RFC 10069, 2026-11-07 ; `noq` 1.7.0 | coupure Wi-Fi vers mobile sans saut | plus tard : l'interface de transport le permet ; aucun ordonnanceur normé | `prep-reseau-multipath` |
| Tampon serveur à deux pas ; avance du client | Riot, 2020-07-28 ; étude `009-…` §16.6 | −50 ms à 120 Hz contre 30 Hz | oui | `prep-reseau-cadence-envoi` |
| Entrées datées sous le pas | Valve, 2023-03-22 (CS2), étude `009-…` §16.6 | une demi-période de pas | oui : champ `sub_step` de P1 rempli | `sub_step_orders_two_inputs` |
| Rejeu limité à ce qui diverge | Roblox, forum, 2026-05-08 (rejouer 100 ms coûte 6,25 fois) ; DEC-330 | coût de correction | oui (P5) | `prep-physique-retour` |
| Fenêtre de retour bornée contre la coupure volontaire | OPODIS 2025 (publié le 2026-01-07), étude `009-…` §16.9 | sécurité | oui | `lag_switch_window_bounded` |
| Brouillard de guerre du serveur (table précalculée) | Riot, 2020-04-14 (moins de 2 % du pas) | ne pas envoyer l'invisible | en partie : version vivante par cellule (DEC-304) ; table précalculée après le conseil en brevets (US 9,489,762) | `prep-serveurs-visibilite` |
| Correction d'erreur par paquets | NSDI 2026 (Tencent, résumé) ; étude `009-…` §16.8 | — | non par défaut : les entrées redondantes en tiennent lieu | — |
| BBR version 3 (débit du goulot et aller-retour minimal, file courte, échantillons limités par l'application) | <https://www.ietf.org/archive/id/draft-ietf-ccwg-bbr-07.html>, 2026-11-02, lu le 2026-12-19 ; `Bbr` de quinn marqué « Experimental » (`quinn-proto/src/congestion/bbr/mod.rs`, lu le 2026-12-19) | latence des entrées stable sous goulot chargé, contre Cubic qui remplit la file | oui : `Bbr3` à nous (partie 012, §3.5.1) | `prep-reseau-congestion` |
| L4S (RFC 9330), ECN pour L4S (RFC 9331), réponse de Prague (`draft-briscoe-iccrg-prague-congestion-control-04`, 2025-01-25) | RFC lues le 2026-12-19 | file d'environ une milliseconde là où le réseau l'offre | prêt et bloqué : quinn n'envoie que ECT(0) ; contribution proposée (partie 012, §3.5.1) | `prep-reseau-congestion` (file DualPI2 sous Linux) |
| SCReAM version 2 (`draft-ietf-ccwg-rfc8298bis-screamv2-01`, 2026-07-06) | brouillon IETF lu le 2026-12-19 | — | non : conçu pour des flux de médias sur RTP avec le retour de la RFC 8888 ; QUIC donne déjà ses acquittements, et le même contrôleur doit servir les gros états | — |
| Compression générale sur petit paquet | cstsolution, 2026-09-04 (110 octets deviennent 133) | — | non : elle perd | — |

### Brevets : la voie prise, brevet par brevet

Règle : on n'emploie jamais une technique brevetée ; on prend une autre voie, hors des revendications
(DEC-332). Revendications 1 lues le 2026-12-18 par l'étude `009-…` §16.11 (Google Patents ; statut et
échéance sont une hypothèse de Google, pas un avis juridique). Le conseil en brevets les relit.

| Brevet, titulaire, statut, échéance | Revendication 1 (résumée) | Notre voie, hors revendication |
|---|---|---|
| US 8,572,280 B2, Valve, actif, 2028-08-01 | drapeau de changement dans l'instantané courant ; autre drapeau dans le dernier instantané associé au client ; combinaison pour extraire les champs ; écart d'images | aucun drapeau dans un instantané, aucun « dernier instantané du client » : la marque d'une ligne est un **numéro de version** (P1 §3.6), comparé au **pas acquitté** du destinataire, un nombre ; le masque de champs se calcule à l'envoi (§3.11) |
| US 12,373,615 B1, Amazon, actif, 2044-01-17 | entrée datée ; **volume** autour de l'origine selon une distance de pertinence ; **rembobiner** les seules entités de ce volume ; appliquer l'entrée | aucun rembobinage de l'état : une requête en **lecture seule** au pas passé, `QueryGate::run_at_step(k)` (027, partie 013 §3.8.12) ; les poses du pas k sont lues par la vue « au pas k », jamais remises dans le monde ; l'entrée ne s'applique pas à un état rembobiné (§3.28) ; le conseil relit l'élargissement des candidats autour du tir |
| US 9,687,737 B2, Sony, actif, 2030-07-24 | point de mise à jour **choisi par le client** ; profils de cadence **par rang dans une classe** d'objets | point de vue = position autoritaire de l'entité du joueur, posée par le serveur ; trois paliers par distance, sans rang dans une classe ; priorité qui s'accumule (§3.14) |
| US 11,771,984 B2, Amazon, actif, 2037-11-04 | écart entre fréquence d'entrée reçue et attendue ; position présentée selon cet écart | la gigue ne règle que la réserve d'entrées et la dilatation de l'horloge ; elle ne change jamais une position (§3.23) |
| US 10,773,168 B2, Google, actif, échéance non lue (Google Patents a refusé la lecture le 2026-12-18, erreur 503 ; le conseil la lit) | entrée simulée pendant une coupure, état provisoire **comparé** puis corrigé avec les entrées retrouvées | une entrée en retard est **jetée et comptée**, jamais rejouée dans un pas passé du serveur ; l'intention du pas précédent reste (§3.24) |
| US 11,810,245 B2, Verizon, actif, 2041-12-31 | priorité des actifs ; état initial du premier, **puis ses mises à jour**, puis état initial du second | toute la photo initiale d'abord, proches en premier, **puis** les écarts (DEC-358, §3.15) |
| US 12,814,403 B2, titulaire non lu (même refus de Google Patents le 2026-12-18 ; l'étude `009-…` §16.11 ne le nomme pas ; le conseil le lit), actif, 2045-01-17 | le serveur publie une **empreinte** de l'état après conversion en virgule fixe ; le client réconcilie avec elle | aucune empreinte envoyée aux clients livrés ; empreintes entre serveur, bots et tests seulement (DEC-358, §3.25) |
| US 11,234,023 B2, Microsoft, actif, 2039-06-28 | décodeur rANS **en deux phases** | codeur à intervalles classique, sans rANS (§3.19) |
| US 10,272,336 B2, Blizzard, actif, 2033-04-13 | rejouer des entrées depuis un instant en changeant d'équipe ou en remplaçant un joueur par un bot | le rejeu est un flux d'écarts pour spectateurs ; aucune reprise « depuis T avec un autre joueur » (§3.35) |
| US 10,967,259 B1, Amazon, actif, échéance non lue (étude `009-…` §16.16) | plusieurs serveurs maîtres de joueurs ; événement daté simulé dans le passé et propagé | un seul serveur maître par canal ; zones fixes et jeton de transfert ; aucun rembobinage entre serveurs (§3.33) |
| US 12,145,066 B2, CEO Vision, actif, 2041-12-27 (signalé par 027) | messages datés exécutés jusqu'à un **message d'avance du temps reçu d'un relais** | les pas suivent l'horloge locale de la piste ; aucun message reçu ne commande l'avance du temps ; la dilatation règle la seule durée d'un pas (§3.22) |
| US 10,878,146 B2, US 10,303,821 B2 (Improbable), actifs, 2037 | passage d'autorité entre « workers » ; équilibrage par densité de charge | aucune autorité mouvante en jeu ; zones fixes (DEC-304) |
| US 10,960,304 B1 (Amazon), US 9,318,003 B2 (Playtech), actifs | migration à chaud d'une session ; bascule sur un système de secours | reprise par photo périodique et places réservées ; aucune migration d'une partie en cours, aucun serveur de secours (DEC-304) ; à faire lire au conseil |
| US 9,489,762 B2 (Primal Space Systems) | flux de différences de visibilité par région de vue | filtre vivant par cellule seulement (DEC-304, T-NON-27) |
| US 2026/0108808 A1 (Roblox), **demande** | prédiction, retour, rejeu, réconciliation de la position affichée | antériorité publique (GDC 2017, GDC 2018) ; à suivre à l'examen |

### Notions tirées de Trillion3D

Sans objet dans ce dossier : aucune étude de Trillion3D n'y figure. Le réseau du chemin 1 de l'export
(par Trillion3D) est une demande à Trillion3D (T-WEB-18, étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md`) ;
ses noms n'engagent pas le moteur (DEC-060).

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (principal, DEC-215) | Chemin 2 : notre moteur en WebGPU | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| client WebTransport, repli WebSocket | réduite | gardée | chemin 1 : le format du fil est fixé par `t3dd_net_wire`, réimplémentable ; la cible le parle ou l'export le refuse avec la raison ; chemin 2 : `t3dd_net_browser` |
| héberger une partie | perdue | perdue | un navigateur est toujours client (T-NON-66) ; l'export le dit |
| prédiction et rafales | perdue | à décider (P8) | chemin 1 : pas d'option `rollback` dans la page ; copies interpolées seulement |
| codeur à intervalles, paliers, références | gardée | gardée | même format, mêmes modèles versionnés |
| découverte sur le réseau local | perdue | perdue | un navigateur n'ouvre ni mDNS ni UDP ; rejoindre par adresse ou code |
| certificat épinglé | gardée | gardée | 14 jours au plus, ECDSA P-256 (étude `009-…` §16.2) |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Domaines : `net` (module `net`, réservé par P1, DEC-147),
`server` (module `server`, nom de son module). Ce que P1 offre déjà ne se redéclare pas : rôles de
lancement (`engine.role`, `--role`) ; paire locale (`frame.pairing.create`) ; prédiction d'une piste
(`frame.resim.enable`, `frame.resim.run`, `frame.rollback.restore`) ; joueurs d'un monde
(`play.player.add`, `play.player.remove`, `play.player.list`, `play.binding.set`) ; empreintes
(`world.get_fingerprint`) ; passage d'entités (`entity.move`) ; pause et pas à pas ; réglages
(`setting.*`) ; livraison du programme serveur (cible `server` de `project.bundle.run`, accordée par 023, lot `jeu-livre-linux`).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `net.status` | — | rôle, transports ouverts, port, connexions, horloge réseau, réserve d'entrées, octets par seconde, coût du dernier envoi, version de protocole | aucun | non | — |
| `net.host.open` | `transports?` (`quic`, `webtransport`, `websocket`), `port?`, `discoverable?`, `max_players?` | adresse, empreinte du certificat, code de partie | ouvre l'écoute d'une machine qui héberge (rôle `host`, DEC-168) | non | `net.host_opened` |
| `net.host.close` | `reason?`, `grace_s?` | — | ferme l'écoute ; fermeture gracieuse de chaque connexion | **oui** (essai à blanc) | `net.host_closed` |
| `net.connection.open` | `address` ou `join_code` ou `token`, `transport?` | connexion | rejoint une partie (rôle `join`) | non | `net.connection_opened`, `net.admission_step` |
| `net.admission.decide` | `connection`, `accept` (booléen), `reason?` | — | rend la décision du jeu à l'étape 4 de l'admission, à tout moment avant son délai | non | `net.admission_requested` (avant), `net.admission_step` |
| `net.connection.close` | `connection`, `reason` | — | ferme une connexion (expulser un joueur, côté serveur) | **oui** | `net.connection_closed {reason}` |
| `net.connection.list`, `net.connection.get` | `connection?`, page | joueur, état d'admission, aller-retour, gigue, pertes, octets, réserve d'entrées, dilatation, retards comptés, palier par défaut ; contrôleur de congestion, fenêtre, débit du goulot estimé, aller-retour minimal, marques CE, état ECN, mode L4S (partie 012, §3.5.1) | aucun | non | — |
| `net.discovery.list` | — | parties du réseau local : nom marqué non fiable, joueurs, version, code | aucun | non | `net.discovery_changed` |
| `net.discovery.enable`, `net.discovery.disable` | — | — | répond ou non aux recherches du réseau local | non | — |
| `net.conditions.set` | `connection?`, `latency_ms`, `jitter_ms`, `loss_permille`, `duplicate_permille`, `reorder_permille`, `rate_bytes_per_s`, `queue_ms?`, `ce_mark_above_ms?`, `seed`, `profile?` | — | simule un mauvais réseau dans le transport, à graine fixe | non | `net.conditions_changed` |
| `net.conditions.get`, `net.conditions.clear` | `connection?` | profil en cours | lit ou retire | non | `net.conditions_changed` |
| `net.replication.list` | `connection`, `type?`, `cell?`, page | entités répliquées vers cette connexion : `NetIdentity`, palier, priorité, dernier pas acquitté, octets | aucun | non | — |
| `net.interest.list` | `connection` | cellules accordées, confirmées, en attente ; filtres actifs | aucun | non | — |
| `net.interest.set` | `connection`, filtre (`cell`, `distance`, `group`, `owner`), valeur | — | pose un filtre du jeu pour une connexion | non | `net.interest_changed` |
| `net.entity.get` | `net_id` | handle, piste, types répliqués, propriétaire | aucun : la recherche par identité réseau promise à P1 | non | — |
| `net.call.list` | `connection?` | appels distants : nom, sens, fiabilité, capacité, ordre, reçus, refusés, coût (EX-35) | aucun | non | — |
| `net.prediction.status` | `track?` | corrections : nombre, ampleur, fréquence, îlots, pas rejoués, µs ; entrées en retard ; rafales étalées | aucun | non | `net.corrected` (échantillonné) |
| `net.remote.mode.set`, `net.remote.mode.get` | `type`, `mode` (`interpolate`, `latest`, `predict`) | — | choisit comment une copie distante est affichée (EX-17) | non | — |
| `net.body.mode.set`, `net.body.mode.get` | `entity`, `mode` (`none`, `interpolate`, `soft_correct`, `island_replay`) | mode demandé, mode effectif de l'îlot | pose le mode réseau d'un corps (DEC-355) | non | `net.body_mode_promoted` |
| `net.cost.status` | `by?` (`connection`, `type`, `field`, `cell`) | octets, µs, entités, pour le dernier envoi ou la fenêtre échantillonnée | aucun | non | — |
| `net.cost.sampling.enable`, `net.cost.sampling.disable` | `period_s?` | — | échantillonnage du coût par champ, éteint par défaut (DEC-355) | non | — |
| `net.resume.list` | — | places de reprise : joueur, âge, ce qui est gardé | aucun | non | — |
| `net.resume.remove` | `player` | — | libère une place de reprise | **oui** | `net.resume_released` |
| `net.lagcomp.check` | `connection`, `tick`, rayon | ce qu'aurait touché un tir à ce pas | aucun : lecture du passé | non | — |
| `net.wire.describe` | `type?` | disposition du fil d'un type : champs, quantification par palier, modèle, version | aucun | non | — |
| `server.status` | — | canaux, joueurs, coût par canal, état du programme (démarre, prêt, en partie, en vidange) | aucun | non | — |
| `server.channel.create` | `scene`, `max_players?`, `zone?` | canal | crée un canal (une piste `authority`) | non | `server.channel_created` |
| `server.channel.list`, `server.channel.get` | `channel?` | état, joueurs, pas, coût, cellules tenues | aucun | non | — |
| `server.channel.close` | `channel`, `grace_s?` | — | vide puis ferme un canal | **oui** | `server.channel_closed` |
| `server.channel.drain` | `channel` | — | n'accepte plus d'arrivées, attend la fin | non | `server.channel_draining` |
| `server.player.move` | `player`, `to` (canal ou zone), `ticket?` | — | passage en deux temps vers un autre canal (§3.33) | non | `server.player_moved`, `server.move_failed` |
| `server.photo.save` | `channel` | chemin, pas | écrit la photo du canal en tâche de fond | non | `server.photo_saved` |
| `server.photo.restore` | `channel`, `photo` | — | reprend un canal depuis une photo | **oui** | `server.channel_restored` |
| `server.spectator.open` | `channel`, `delay_s?` | flux | ouvre un flux de spectateur retardé | non | — |
| `server.record.run`, `server.record.stop` | `channel`, `path` | — | enregistre le flux d'écarts d'un canal | non | `server.record_stopped` |
| `server.ready.set` | `state` | — | dit l'état du programme au plan de contrôle (§3.31) | non | `server.state_changed` |

Codes d'erreur (domaine `net`) : `net.disabled`, `net.version_mismatch`, `net.type_table_mismatch`,
`net.token_invalid`, `net.token_expired`, `net.admission_refused` (avec la raison du jeu),
`net.server_full`, `net.zone_not_granted`, `net.call_refused`, `net.call_quota`, `net.input_late`,
`net.queue_full`, `net.resume_unknown`, `net.host_in_browser`, `net.transport_unavailable`, `net.too_many_connections`,
`net.wire_invalid`. Domaine `server` : `server.channel_unknown`, `server.channel_full`,
`server.channel_draining`, `server.move_ticket_invalid`, `server.move_target_refused`,
`server.photo_invalid`. Rien n'est accessible par la seule interface graphique.

### Réglages

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| connexions : joueur, aller-retour, gigue, pertes, octets, réserve d'entrées, dilatation | panneau | `t3dd_editor_tools` (`src/net/`) | `reseau-editeur` | `net.connection.list`, `net.connection.get`, `net.connection.close` |
| ce qui est répliqué vers qui : entités, paliers, priorités, cellules accordées | panneau et outil de la vue 3D (cellules colorées par palier) | idem | idem | `net.replication.list`, `net.interest.list` |
| conditions de réseau simulées, profils nommés | panneau | idem | idem | `net.conditions.set`, `net.conditions.get`, `net.conditions.clear` |
| corrections de prédiction : nombre, ampleur, îlots rejoués | vue de diagnostic | idem | idem | `net.prediction.status` |
| coût par type, champ, connexion | vue de diagnostic | idem | idem | `net.cost.status`, `net.cost.sampling.enable` |
| lancer un serveur local et N clients, voir canaux et charge | panneau | idem | idem | `engine.role` (processus enfants), `server.status`, `server.channel.list` |
| mode réseau d'un corps, mode d'une copie distante | lignes d'inspecteur | idem | idem | `net.body.mode.*`, `net.remote.mode.*` |

Les champs se dessinent par les composants communs de l'interface (DEC-265). Le panneau n'appelle que
des commandes de la table ci-dessus.

## 10. Stack et dépendances

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

| Dépendance | Version | Licence | Détail |
|---|---|---|---|
| `quinn` | 0.11.12 | MIT OR Apache-2.0 | sans son option `platform-verifier` (CDLA-Permissive-2.0, DEC-061) ; options et chaîne : partie 016, §10 |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Comparer l'état à une ombre par objet, comme le système classique d'Unreal | simple, sans aide du stockage | NET-F6 ; P1 donne déjà les marques de ligne (D12) |
| Un état quantifié unique par objet, partagé, comme Iris | quantification une fois | interdit une précision par distance (étude `009-…` §16.4) ; trois paliers partagés gardent le « une fois » |
| Trois mécanismes de sélection (liste, graphe, filtres) | chacun bon dans son cas | DEC-355 : un seul, filtres composables |
| Une seule référence acquittée | moins de CPU (doc Unity) | DEC-355 : deux ; le résidu prédit demande deux points |
| Trois références et plus (Netcode for Entities) | écart plus petit | DEC-355 : 2 au plus ; mémoire et CPU de décodage |
| Codage rANS | rapide | US 11,234,023 (décodeur en deux phases) ; codeur à intervalles classique (DEC-358) |
| Compression générale (gzip, brotli, produit fermé) | prête à l'emploi | perd sur petit paquet (étude `009-…` §16.5) ; produit fermé hors liste blanche (DEC-061) |
| Paquets de 1 024 octets | valeur d'Unreal | 1 200 octets est le plancher sûr de QUIC (RFC 9000 §14) : +17 % de charge utile |
| UDP à nous avec poignée sans état | maîtrise complète | QUIC donne chiffrement, validation d'adresse (Retry), migration et datagrammes normés (DEC-355) ; aucune poignée à réécrire |
| `web-transport-quinn` | API proche de quinn | dépend sans option de `rustls-platform-verifier`, donc de `webpki-root-certs` sous CDLA (étude `009-…` §16.10) ; `wtransport` l'évite |
| WebRTC pour le web | répandu, pair à pair | pile lourde ; le pair à pair navigateur sort de DEC-168 (T-WEB-18, T-NON-66) |
| Acquittements sur un flux fiable ordonné (bevy_replicon) | simple | blocage en tête de file et paquets en plus (étude `009-…` §16.8) |
| Prédire toutes les copies distantes vers l'avant (défaut d'Unreal) | latence perçue nulle pour les autres | coût de rejeu × objets ; corrections visibles ; l'interpolation est le défaut, la prédiction un choix par type (EX-17, §3.26) |
| Rejouer tous les objets prédits à chaque écart | simple | NET-F25 ; DEC-330 : par îlot |
| Synthétiser une entrée manquante puis la corriger au retour | moins d'écart | US 10,773,168 ; l'intention précédente reste, l'entrée en retard est jetée (§3.24) |
| Empreinte d'état envoyée aux clients | détection en production | US 12,814,403 ; DEC-358 |
| Écarts d'un objet dès son état initial reçu | plus fluide à l'arrivée | US 11,810,245 ; DEC-358 : photo complète d'abord |
| Rembobiner les entités autour d'un tir | validation exacte | US 12,373,615 ; lecture seule du passé (§3.28) |
| Autorité mouvante entre serveurs | grands mondes sans frontières | brevets d'Improbable ; DEC-304 : zones fixes |
| Ralentir le temps d'un canal saturé par défaut | aucun refus | DEC-304 : refuser d'abord les arrivées ; dilatation en réglage éteint |
| `ring` partout, `rustls-graviola` abandonné | un seul fournisseur | DEC-336 garde le HTTPS sans C ; DEC-360 n'admet `ring` que dans le module réseau |
| un adaptateur QUIC à nous sur `rustls-graviola` et RustCrypto, sans C | aucun C | DEC-360 : `ring` dans le module réseau ; un code de chiffrement à nous serait plus sensible à relire |
| plan de contrôle dans notre format | plus simple | DEC-360 : gRPC ; un service du marché se branche sans traducteur |
| orchestration par Agones et Kubernetes seuls | moins de code | DEC-360 : interface de cycle de vie ; une réalisation locale garde le petit studio sans Kubernetes |
| Le serveur de simulation comme programme à part | code serveur dédié | DEC-136, DEC-137 : même code de jeu, autre hôte |

## 12. Plan de tests et de mesures

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

## 13. Écarts, risques, questions ouvertes

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

## 14. Découpage en lots

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

## 15. Précisions après validation

[016-reseau-api-reglages-tests-ecarts-et-lots.md](016-reseau-api-reglages-tests-ecarts-et-lots.md)

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
