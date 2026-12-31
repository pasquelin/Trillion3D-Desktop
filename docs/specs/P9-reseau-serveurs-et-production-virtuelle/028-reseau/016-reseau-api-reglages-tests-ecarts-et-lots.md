# réseau — 4. API publique ; Réglages ; 10. Stack et dépendances ; 12. Tests et mesures ; 13. Écarts, risques, questions ; 14. Lots ; 15. Précisions
Index : [réseau](010-reseau-sommaire-et-validation.md)

## 4. API publique

Esquisses de signatures. Aucun générique dans une API publique entre crates : le transport, le
filtre, l'ouvreur de jeton et le plan de contrôle sont des objets de trait.

```rust
// t3dd_net_wire — format, codeur, jeton, messages ; aucune dépendance du moteur
pub struct PacketHeader { pub send_seq: u32, pub server_tick: u64, pub input_acks: InputAcks, pub reserve_error: i8 }
pub struct StateAck { pub last: u32, pub mask: u64 }                       // mask width: net.ack.mask_bits
pub fn decode_header(bytes: &[u8]) -> Result<(PacketHeader, usize), WireError>;
pub fn decode_input_datagram(bytes: &[u8], out: &mut InputDatagram) -> Result<(), WireError>;
pub struct ConnectToken { pub public: TokenPublic, pub sealed: [u8; TOKEN_SEALED_BYTES] }
pub trait TokenOpener: Send + Sync { fn open(&self, token: &ConnectToken, now_utc_s: u64) -> Result<TokenPrivate, WireError>; }
pub struct WireTypeTable { /* stable name, shape hash, layout version, per type; sorted by name */ }
pub struct JoinCode(pub [u8; JOIN_CODE_CHARS]);
pub enum ControlMessage { Register(..), State(..), Order(..), PlayerIn(..), PlayerOut(..), Metrics(..) }

// t3dd_net — module `net`
pub struct PeerId(pub u32);   // a connection of this process (transport slot); never sent on the wire
// A PeerId names a connection; a MachineId (t3dd_ecs, P1) names a machine of the session, the one the
// authority writes in `Authority { owner }`. The session maps one to the other at admission (step 7):
// the server gives each admitted client a MachineId, kept for the session, never reused; a PeerId is
// recycled when its connection closes. Server-to-server peers (zones, §3.33) get a MachineId too.
pub struct PeerMachines { /* PeerId -> MachineId, filled at admission, cleared at close */ }
pub enum TransportKind { Loopback, Quic, WebTransport, WebSocket }
pub trait NetTransport: Send { /* §3.4 */ }
pub struct ClockSync { /* srtt, rttvar, server tick estimate, lead target */ }
impl ClockSync { pub fn server_tick_now(&self) -> TickIndex; pub fn lead_steps(&self) -> u32; pub fn rtt(&self) -> Duration; }
pub struct InputReserve { /* target, max, calm timer, starvation count */ }
pub enum AdmissionStep { Transport, Hello, Token, GameAccept, Welcome, Photo, Enter }
pub struct CloseReason { pub code: NetCloseCode, pub text: UntrustedText }
pub struct ResumeSlot { pub player: PlayerId, pub left_at_utc_s: u64, pub kept: KeptSummary }
pub struct HostDiscovery { /* mDNS announce and browse */ }

// t3dd_ecs — demandé (partie 011 §2.6)
pub struct NetIdentity(pub u64);                                          // kind bit, then 63 bits
pub enum BatchOrigin { World, Service { owner: ModuleName }, Cell { cell: CellKey, version: ContentHash }, Replica { peer: MachineId } }   // the machine whose state is applied

// t3dd_replication
pub struct WireLayout { /* fields, codings, models, conditions of one replicated type */ }
pub enum FidelityTier { Near, Mid, Far }
pub trait InterestFilter: Send + Sync {
    fn name(&self) -> &'static str;
    fn admits(&self, view: &InterestView, entity: &InterestRow) -> bool;   // reads world data only
}
pub struct CellFilter; pub struct DistanceFilter; pub struct GroupFilter; pub struct OwnerFilter;
pub struct ReplicaWriter { /* one per connection; owns its ack table, priorities, packet buffers */ }
pub struct ReplicaReader { /* one per client track; owns the inbound ring, pending references, remote copies */ }
pub enum RemoteCopyMode { Interpolate, Latest, Predict }
pub enum BodyNetMode { None, Interpolate, SoftCorrect, IslandReplay }
pub struct CorrectionOffset { /* per entity, handed to the publication of frame */ }
pub struct LagCompensation { /* read-only query at a past step, bounded window */ }
pub struct NetCost { /* per send: entities, bytes per type and tier, µs */ }

// t3dd_server — module `server`
pub struct GameChannel { /* one authority track */ }
pub enum ChannelState { Starting, Ready, Reserved, Busy, Draining, Stopping }
pub struct TransferTicket { /* player, from, to, target version, deadline; opened by TokenOpener */ }
pub struct ChannelPhoto { /* full photo of a channel, saved fields */ }
pub struct SpectatorStream { /* delayed stream of a channel */ }
pub trait ControlPlane: Send {   // realizations: LocalControlPlane, KubernetesControlPlane (DEC-360)
    fn report(&mut self, m: &ControlMessage); fn poll_orders(&mut self, out: &mut Vec<ControlMessage>); }
```

`Vec` dans `poll_orders` est une sortie à capacité gardée par l'appelant (`FrameBuffer`), jamais
allouée au pas.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Les réglages marqués `simulation` sont imposés par le
serveur à la connexion (P1 `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.17). Ce que P1 et P5 déclarent n'est pas redéclaré :
`frame.time_scale`, `frame.resim.*`, `frame.late.blend_ticks`, `frame.effects.late_max_ms`,
`ecs.rollback.*`, `command.play.*`, `physics.resim.*` ; la lecture au pas passé est `QueryGate::run_at_step(k)` de 027 (§3.8.12), sans réglage à nous.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `net.send.rate_hz` | entier | 60 (DEC-358) ; valeur finale par `prep-reseau-cadence-envoi` | 1 à la cadence de simulation | Hz | projet, mode de jeu | immédiat, `simulation` | — |
| `net.packet.payload_bytes` | entier | 1 200 : plancher de QUIC (RFC 9000 §14) | 576 à 1 452 | octets | projet | rechargement | — |
| `net.send.max_datagrams` | entier | 3 ; règle : un envoi d'état tient le plus souvent en un datagramme, trois couvrent une rafale ; à mesurer | 1 à 32 | datagrammes | projet | immédiat | — |
| `net.bandwidth.bytes_per_s` | entier | 100 000 : plafond, plafond courant, à ne pas atteindre ; la cible est de dépenser moins (`bench/scene-reseau`) | 1 800 à 10⁷ | octets/s | projet, connexion | immédiat | — |
| `net.ack.mask_bits` | entier | 32 | 8 à 64 | bits | projet | rechargement | — |
| `net.ack.max_interval_ms` | entier | 200 ; à mesurer `prep-reseau-acquits` | 10 à 1 000 | ms | projet | immédiat | — |
| `net.ack.window_packets` | entier | 256 ; règle : 4 s d'envois à 60 Hz, plus que tout aller-retour admis | 32 à 4 096 | paquets | projet | rechargement | — |
| `net.baseline.max_refs` | entier | 2 (DEC-355) | 1 à 2 | références | projet | rechargement | — |
| `net.baseline.history_sends` | entier | 32 (pratique publique : 32 états) ; à mesurer | 4 à 256 | envois | projet | rechargement | — |
| `net.baseline.max_bytes` | entier ou `auto` | `auto` : 1/64 de la mémoire permise au processus (règle de `ecs.rollback.max_bytes`, P1), à mesurer | 1 Mio à 4 Gio | octets | projet, plateforme | rechargement | — |
| `net.coder.enable` | booléen | vrai (DEC-358) | — | — | projet | rechargement | — |
| `net.coder.adaptive` | booléen | faux : modèle fixe versionné ; vrai seulement si `prep-reseau-codage` le montre meilleur | — | — | projet | rechargement | — |
| `net.quantize.position.step_m` | réel × 3 paliers | 0,001 ; 0,01 ; 0,1 (§3.17) ; à mesurer | 10⁻⁵ à 10 | m | projet, type | rechargement | — |
| `net.quantize.rotation.bits` | entier × 3 | 10 ; 8 ; 6 (§3.17) | 4 à 16 | bits | projet, type | rechargement | — |
| `net.quantize.velocity.step_mps` | réel × 3 | 0,01 ; 0,05 ; 0,25 (§3.17) | 10⁻⁴ à 10 | m/s | projet, type | rechargement | — |
| `net.tier.near_m` | réel | 30 ; règle : portée d'un combat rapproché, à mesurer `prep-reseau-fidelite-distance` | 1 à 10⁵ | m | projet, mode de jeu | immédiat | — |
| `net.tier.mid_m` | réel | 150 ; règle : cinq fois `near_m`, à mesurer | `near_m` à 10⁶ | m | projet, mode de jeu | immédiat | — |
| `net.tier.mid_send_divisor` | entier | 4 | 1 à 64 | envois | projet | immédiat | — |
| `net.tier.far_send_divisor` | entier | 8 | 1 à 256 | envois | projet | immédiat | — |
| `net.priority.loss_bonus` | réel | 2 ; règle : une perte compte comme deux envois manqués, à mesurer | 0 à 100 | — | projet | immédiat | — |
| `net.priority.top_k` | entier | 128 ; règle : plus d'entités qu'un envoi n'en porte, à mesurer | 8 à 65 536 | entités | projet | immédiat | — |
| `net.priority.starve_sends` | entier | 32 ; règle : une demi-seconde à 60 Hz | 1 à 10⁴ | envois | projet | immédiat | — |
| `net.interest.cell_size` | `auto` ou réel | `auto` : la cellule de partition (DEC-355) | 1 à 10⁵ | m | projet | rechargement | — |
| `net.interest.radius_m` | réel | 500 ; règle : au-delà du palier `mid`, à régler par le jeu | 1 à 10⁶ | m | projet, mode de jeu | immédiat | — |
| `net.interest.load_lead_m` | réel | 64 ; règle : la distance parcourue pendant un aller-retour et un chargement à vitesse de véhicule, à mesurer | 0 à 10⁴ | m | projet | immédiat | — |
| `net.interest.leave_after_steps` | entier | 60 ; règle : une demi-seconde à 120 Hz | 0 à 10⁴ | pas | projet | immédiat | — |
| `net.interest.leave_margin_m` | réel | 10 ; règle | 0 à 10⁴ | m | projet | immédiat | — |
| `net.interest.hide_invisible` | booléen | faux (DEC-304 (3) : option du projet) | — | — | projet | rechargement | — |
| `net.interest.reveal_lead_ms` | entier | `auto` : aller-retour p95 de la connexion + 50 ms (avance plus longue que le ping) | 0 à 2 000 | ms | projet | immédiat | — |
| `net.input.redundancy` | entier | 6 (DEC-355) | 1 à 32 | actions | projet | rechargement | — |
| `net.input.reserve_target_steps` | entier | 2 (DEC-355) | 0 à 32 | pas | projet | immédiat | — |
| `net.input.reserve_max_steps` | entier | 6 (indice EX-46) | `target` à 64 | pas | projet | immédiat | — |
| `net.input.reserve_calm_s` | réel | 5 ; règle : assez long pour ne pas osciller, à mesurer | 0,5 à 600 | s | projet | immédiat | — |
| `net.input.late_quota_permille` | entier | 200 ; règle, à mesurer | 0 à 1 000 | ‰ | projet | immédiat | — |
| `net.input.late_window_s` | réel | 10 ; règle | 1 à 600 | s | projet | immédiat | — |
| `net.clock.dilation_step_permille` | entier | 10 par seconde (1 % par pas d'écart) | 1 à 100 | ‰/s | projet | immédiat | — |
| `net.clock.dilation_max_permille` | entier | 50 ; règle : sous la moitié de ±10 %, visible au joueur, à mesurer | 0 à 200 | ‰ | projet | immédiat | — |
| `net.clock.jitter_margin_sigma` | réel | 2 ; règle | 0 à 10 | écarts-types | projet | immédiat | — |
| `net.remote.mode_default` | choix | `interpolate` (§3.26, EX-17) | `interpolate`, `latest`, `predict` | — | projet, type (`net.remote.mode.<type>`) | immédiat | — |
| `net.remote.delay` | `auto` ou entier | `auto` : 1,5 intervalle d'envoi + marge de gigue (Gaffer) | 0 à 1 000 | ms | projet | immédiat | — |
| `net.remote.hold_ms` | entier | 100 ; règle : moins qu'une seconde perte de suite à 60 Hz | 0 à 1 000 | ms | projet | immédiat | — |
| `net.predict.tolerance.<champ>` | réel | 0 pour un champ entier ; le pas de quantification `near` pour un réel (règle : sous la précision du fil, aucun écart n'existe) | ≥ 0 | unité du champ | projet, type | immédiat | — |
| `net.predict.snap_distance_m` | réel | 2 ; règle : au-delà, lisser se voit plus que sauter ; à mesurer | 0 à 10⁴ | m | projet | immédiat | — |
| `net.body.mode_default` | choix | `island_replay` près du joueur, `interpolate` ailleurs (§3.27) | quatre modes | — | projet, corps | immédiat | — |
| `net.body.predict_radius_m` | réel | 20 ; règle : la distance d'interaction d'un personnage, à mesurer `prep-physique-retour` | 0 à 10⁴ | m | projet | immédiat | une valeur par niveau |
| `net.lagcomp.enable` | booléen | vrai pour les commandes déclarées « tir », faux ailleurs | — | — | projet, commande | immédiat | — |
| `net.lagcomp.window_ms` | entier | 200 (§3.28) ; à mesurer | 0 à 1 000 | ms | projet | immédiat, `simulation` | — |
| `net.connection.admission_timeout_s` | réel | 60 (§3.7) | 1 à 600 | s | projet | immédiat | — |
| `net.connection.idle_timeout_s` | réel | 10 (§3.7) | 1 à 600 | s | projet | immédiat | — |
| `net.connection.closing_timeout_s` | réel | 2 (§3.7) | 0 à 60 | s | projet | immédiat | — |
| `net.resume.window_s` | réel | 300 (DEC-355) | 0 à 86 400 | s | projet | immédiat | — |
| `net.resume.slots` | entier | 16 (DEC-355) | 0 à 4 096 | places | projet | immédiat | — |
| `net.resume.kept_types` | liste | `auto` : les types `saved` de l'entité de joueur (DEC-352) | noms stables | — | projet | rechargement | — |
| `net.call.quota.per_step` | entier | 16 ; règle : au-dessus des quotas d'actions de P1, à mesurer | 0 à 10⁴ | appels | projet, appel | immédiat | — |
| `net.call.quota.per_window` | entier | 512 par 2 s ; ordre de grandeur, à mesurer | 0 à 10⁶ | appels | projet, appel | immédiat | — |
| `net.call.quota.cost_us_per_window` | entier | 50 000 par 2 s | 0 à 10⁷ | µs | projet | immédiat | — |
| `net.call.quota.kick_after` | entier | 1 000 refus par fenêtre (DEC-302 (3) : expulsion au-delà d'un quota seulement) | 1 à 10⁶ | refus | projet | immédiat | — |
| `net.call.quota.enabled` | choix | `auto` : allumé sur l'hôte `Server` et en `host`, éteint ailleurs (EX-34) | `auto`, `on`, `off` | — | projet | immédiat | — |
| `net.quic.retry` | choix | `always` sur l'hôte `Server`, `under_load` en `host` (§3.5) | `always`, `under_load`, `never` | — | projet | rechargement | — |
| `net.quic.handshakes_before_retry` | entier | 64 ; règle, à mesurer | 0 à 10⁶ | poignées | projet | immédiat | — |
| `net.quic.max_streams` | entier | 8 ; règle : les quatre voies et des gros états en parallèle ; 676 Kio par connexion à 4 096 flux | 4 à 1 024 | flux | projet | rechargement | — |
| `net.quic.congestion` | choix | `bbr3` (partie 012, §3.5.1) ; confirmé ou remplacé par `prep-reseau-congestion` | `bbr3`, `cubic`, `new_reno` | — | projet, rôle | rechargement (connexions suivantes) | — |
| `net.quic.ecn_response` | choix | `classic` : une marque CE réduit la borne haute du volume en vol comme une perte, une fois par aller-retour (RFC 3168) | `classic`, `ignore` | — | projet | rechargement | — |
| `net.quic.l4s` | choix | `off` ; `on` reste **bloqué et visible** tant que quinn n'envoie que ECT(0) (§3.5.1) | `off`, `on` | — | projet | rechargement | — |
| `net.quic.datagram_receive_bytes` | entier | 65 536 ; règle : explicite, jamais le défaut (RUSTSEC) | 4 096 à 16 Mio | octets | projet | rechargement | — |
| `net.cert.lifetime_days` | entier | 13 ; règle : sous les 14 jours que le navigateur accepte | 1 à 13 | jours | projet | rechargement | — |
| `net.limits.connections_max` | entier | 1 024 ; règle, à régler par le projet | 1 à 10⁶ | connexions | projet, plateforme | rechargement | — |
| `net.limits.handshakes_per_address` | entier | 4 ; règle | 1 à 1 024 | poignées | projet | immédiat | — |
| `net.io.threads` | `auto` ou entier | `auto` : 1, plus un par tranche de `net.io.connections_per_thread`, au plus la moitié des cœurs lus (§3.3.4) | 1 à 256 | fils | projet, plateforme | rechargement | — |
| `net.io.connections_per_thread` | entier | 2 000 ; à mesurer `prep-reseau-quic-datagrammes` | 1 à 10⁶ | connexions | projet | rechargement | — |
| `net.conditions.profiles` | table | `lan`, `wifi_busy`, `mobile_4g`, `bad` ; valeurs écrites dans la table, règles à mesurer | — | — | utilisateur | immédiat | — |
| `net.loopback.serialize` | booléen | vrai en test, faux en jeu (§3.3.3) | — | — | session | rechargement | — |
| `net.sensitive.consent` | booléen | faux (T-XR-6) | — | — | utilisateur | immédiat | — |
| `net.cost.sampling_period_s` | réel | 10 ; règle | 1 à 3 600 | s | utilisateur | immédiat | — |
| `server.channel.max_players` | `auto` ou entier | `auto` (§3.30) | 1 à 10⁵ | joueurs | projet | immédiat | — |
| `server.channels_per_process` | `auto` ou entier | `auto` (§3.30) | 1 à 4 096 | canaux | projet, plateforme | rechargement | — |
| `server.channel.idle_close_s` | réel | 60 (§3.30) | 0 à 86 400 | s | projet | immédiat | — |
| `server.drain.grace_s` | réel | 600 (§3.30) | 0 à 86 400 | s | projet | immédiat | — |
| `server.channel.full_step_permille` | entier | 900 : 90 % du pas (10 % restent au système) | 100 à 1 000 | ‰ | projet | immédiat | — |
| `server.channel.full_window_s` | réel | 5 ; règle | 0,1 à 600 | s | projet | immédiat | — |
| `server.channel.time_dilation` | booléen | faux (DEC-304 (2)) | — | — | projet | immédiat | — |
| `server.channel.time_dilation_min_permille` | entier | 500 ; règle : au plus deux fois plus lent | 100 à 1 000 | ‰ | projet | immédiat | — |
| `server.move.confirm_timeout_s` | réel | 5 ; règle, à mesurer `prep-serveurs-transfert` | 0,1 à 600 | s | projet | immédiat | — |
| `server.photo.interval_s` | réel | 60 (§3.34) | 1 à 86 400 | s | projet | immédiat | — |
| `server.spectator.delay_s` | réel | 0 en partie libre ; le projet le monte pour un jeu compétitif (90 s en compétition) | 0 à 3 600 | s | projet | immédiat | — |
| `server.record.keyframe_s` | réel | 30 (point de reprise après 30 s) | 1 à 3 600 | s | projet | immédiat | — |
| `server.shutdown_grace_s` | réel | 30 ; règle | 0 à 3 600 | s | projet | immédiat | — |
| `server.control.kind` | choix | `local` (DEC-360 : réalisation locale ; `kubernetes` pour une flotte) | `local`, `kubernetes` | — | projet, plateforme | rechargement | — |
| `server.control.endpoint` | texte ou vide | vide : aucun service ; l'adresse gRPC de Trillion3D Server sinon | URL | — | projet, plateforme | rechargement | — |
| `server.admission.queue_max` | entier | 256 ; règle : une seconde d'arrivées d'un canal de 100 joueurs remplis en moins d'une seconde, à mesurer `prep-serveurs-ruee` | 1 à 10⁶ | arrivées | projet | immédiat | — |
| `server.admission.photos_in_flight` | entier | 2 ; règle : la photo d'arrivée coûte de la bande ; deux à la fois par canal, à mesurer | 1 à 64 | photos | projet | immédiat | — |
| `server.relay.enable` | booléen | faux : un programme serveur tient des canaux ; vrai pour un relais de spectateurs (§3.35.1) | — | — | session | rechargement | — |
| `net.big_state.max_bytes` | entier | 16 Mio ; règle : plus que la photo d'arrivée d'une portée de 10⁴ entités, à mesurer ; au-delà, refus nommé | 64 Kio à 1 Gio | octets | projet | immédiat | — |
| `net.call.quota.window_s` | réel | 2 | 0,1 à 600 | s | projet | immédiat | — |
| `net.clock.min_rtt_window_s` | réel | 10 ; règle : RFC 9002 §5.2 garde le minimum de toute la connexion ; une fenêtre suit un changement de route | 1 à 3 600 | s | projet | immédiat | — |
| `net.identity.server_bits` | entier | 0 : un seul serveur par monde ; un monde en zones (§3.33) en prend assez pour ses serveurs | 0 à 16 | bits | projet | rechargement | — |
| `net.reference.pending_max` | entier | 4 096 ; règle, à mesurer | 16 à 10⁶ | champs | projet | rechargement | — |
| `net.reference.wait_max_s` | réel | 5 ; règle : bien au-delà d'un aller-retour et d'une photo | 0,1 à 600 | s | projet | immédiat | — |

Constantes gardées en dur : celles du format, §3.21 (partie 013) ; `TOKEN_SEALED_BYTES` (taille fixe de
la partie scellée du jeton, format) ; le port mDNS 5353, fixé par RFC 6762.

## 10. Stack et dépendances

| Besoin du moteur (et le chantier) | quinn + wtransport | s2n-quic | quiche | à nous sur UDP | Si cela manque |
|-----------------------------------|--------------------|----------|--------|----------------|----------------|
| QUIC complet en Rust, datagrammes (P9) | offert | offert | offert (C : BoringSSL) | à écrire | — |
| WebTransport serveur, même port | offert par `wtransport` 0.7.2 | absent | absent | à écrire | — |
| licences de toute la chaîne | admises (ci-dessous) | Apache-2.0 ; chaîne non lue | C, refusé pour le cœur | — | — |
| un fil à un exécuteur | offert (tokio `current_thread`) | tokio | sans exécuteur | — | — |
| correctifs de 2026 | `quinn-proto` 0.11.19 | — | — | — | — |

`quinn` est déjà la stack (brief, `Cargo.toml`) ; `s2n-quic` reste le repli si un banc montre quinn
trop cher.

| Dépendance | Version (crates.io, 2026-12-18) | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `quinn` | 0.11.12 | `default-features = false`, `runtime-tokio`, `rustls-ring` (DEC-360) | MIT OR Apache-2.0 | `quinn-proto` (MIT OR Apache-2.0), `quinn-udp`, `bytes` (MIT), `rustc-hash`, `socket2`, `thiserror`, `tokio` (MIT), `tracing` (MIT), `web-time`, `pin-project-lite` ; avec `rustls-ring` : `rustls` (Apache-2.0 OR ISC OR MIT), `ring` (Apache-2.0 AND ISC) ; **sans** `platform-verifier` ni `bloom` | admise, sous `tools/check.sh deny` au lot |
| `quinn-proto` | ≥ 0.11.18 (0.11.19) | celles que tire `quinn` | MIT OR Apache-2.0 | `lru-slab` (MIT OR Apache-2.0 OR Zlib), `rand`, `rand_pcg`, `slab` (MIT), `tinyvec` (Zlib OR Apache-2.0 OR MIT) | admise ; version minimale dans `deny.toml` |
| `quinn-udp` | 0.6.3 | sans `fast-apple-datapath` | MIT OR Apache-2.0 | — | admise |
| `wtransport` | 0.7.2 | `default-features = false`, `ring` ; sans `self-signed` (certificat engendré par notre code ou reçu de Server) | MIT OR Apache-2.0 | `wtransport-proto` (MIT OR Apache-2.0 ; `octets` BSD-2-Clause, `httlib-huffman` MIT, `url` MIT OR Apache-2.0), `quinn` sans options par défaut, `rustls`, `rustls-native-certs` (Apache-2.0 OR ISC OR MIT), `rustls-pki-types`, `pem` (MIT), `sha2`, `socket2`, `time`, `x509-parser` (MIT OR Apache-2.0 ; `nom` MIT, `asn1-rs`, `der-parser`, `oid-registry`, `data-encoding` MIT, `rusticata-macros` MIT/Apache-2.0) | admise, sous `cargo deny` |
| `web-transport-quinn` | 0.14.0 | — | MIT OR Apache-2.0 | `rustls-platform-verifier` sans option, donc `webpki-root-certs` (**CDLA-Permissive-2.0**) | **refusée** (DEC-061) |
| `tungstenite` | 0.30.0 | `default-features = false`, `handshake` (poignée HTTP de WebSocket : `data-encoding`, `http`, `httparse`, `sha1`) ; sans `native-tls`, `rustls-tls-*`, `url` : le chiffrement passe par `tokio-rustls` | MIT OR Apache-2.0 | `bytes`, `log`, `rand`, `thiserror`, `http`, `httparse`, `sha1`, `utf-8`, `data-encoding` (MIT ou MIT OR Apache-2.0) | admise |
| `tokio-rustls` | 0.26.6 | `default-features = false`, `ring`, `tls12`, `logging` (le défaut tire `aws_lc_rs`) | MIT OR Apache-2.0 | `rustls` (`ring`), `tokio` | admise |
| `mdns-sd` | 0.23.1 | — | Apache-2.0 OR MIT | `fastrand`, `flume` (Apache-2.0/MIT), `if-addrs` (MIT OR BSD-3-Clause), `mio` (MIT), `socket-pktinfo` (MIT), `socket2` | admise |
| `web-sys`, `js-sys`, `wasm-bindgen` | 0.3.107, 0.3.107, 0.2.130 | les seules interfaces WebTransport et WebSocket | MIT OR Apache-2.0 | — | admises (cible `wasm32`) |
| `tonic` | 0.14.11 | `default-features = false`, `transport` (`server` et `channel`), `router`, `codegen`, `tls-ring` ; **sans** `tls-aws-lc`, `tls-native-roots`, `tls-webpki-roots` (tire `webpki-roots`, CDLA), `gzip`, `deflate`, `zstd` | MIT | `base64`, `percent-encoding`, `http`, `bytes` (MIT), `http-body`, `http-body-util` (MIT), `pin-project` (Apache-2.0 OR MIT), `sync_wrapper` (Apache-2.0), `tokio-stream`, `tokio-util` (MIT), `tower` 0.5.3, `tower-layer`, `tower-service` (MIT), `tracing` (MIT), `h2` 0.4.21 (MIT), `hyper` 1.13.1 (MIT), `hyper-util` 0.1.22 (MIT), `hyper-timeout` (MIT OR Apache-2.0), `socket2`, `axum` 0.8.9 (MIT ; `axum-core` MIT, `matchit` MIT AND BSD-3-Clause, `mime`), `async-trait` (MIT OR Apache-2.0), `tokio-rustls` (options ci-dessus) | admise, sous `tools/check.sh deny` au lot |
| `tonic-prost` | 0.14.11 | — | MIT | `prost`, `tonic` sans options par défaut | admise |
| `prost` | 0.14.6 | `default-features = false`, `std`, `derive` | Apache-2.0 | `bytes`, `prost-derive` (Apache-2.0 ; `proc-macro2`, `quote`, `syn`, `itertools`, `anyhow` : MIT OR Apache-2.0) | admise |
| `tonic-prost-build` (construction seulement) | 0.14.11 | — | MIT | `tonic-build` (MIT), `prost-build` 0.14.6 (Apache-2.0 ; `heck`, `itertools`, `log`, `multimap`, `petgraph`, `regex`, `tempfile` : MIT OR Apache-2.0), `prost-types` (Apache-2.0), `prettyplease` (MIT OR Apache-2.0) | admise |
| `protox` (construction seulement) | 0.10.0 | — | MIT OR Apache-2.0 | à lire au lot (`cargo deny`) | admise sous réserve de la lecture du lot |
| `ring` | 0.17.14 | — | Apache-2.0 AND ISC | compile du C et de l'assembleur par son script de construction | admise dans le seul module réseau (DEC-360) |
| `aws-lc-rs`, `aws-lc-sys` | — | — | — | — | **interdites** : ligne `deny` de `deny.toml` posée par `reseau-transport-quic`, et essai `no_aws_lc_in_graph` (graphe de toutes les options permises) |

Lecture des licences : API de crates.io le 2026-12-18 ; la chaîne entière avec les options retenues
passe `tools/check.sh deny` au lot qui ajoute la dépendance, avant toute fusion.

### Frontières non Rust

Aucune crate-frontière n'est demandée : aucun appel à du code étranger n'est écrit dans nos crates.
Les dépendances qui contiennent du `unsafe` ou du C sont citées : `quinn-udp` (appels de socket, tests
de quinn sur trois systèmes), `ring` (C et assembleur, admis dans le seul module réseau par DEC-360 ; bibliothèque éprouvée
de `rustls`), `tokio`, `mio`, `socket2`, `web-sys`.

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| coût serveur par entité et par connexion | µs de la phase `send` par entité écrite et par connexion ; 10 à 1 000 connexions, 10³ à 10⁵ entités, 1 à 10 % qui changent | `bench/reseau-serveur` (brief) | publié ; cible ≤ 1 µs par entité écrite, ≤ 50 ns par entité pertinente immobile |
| joueurs par serveur | scène de comparaison (`scene-reseau-100` : 100 bots qui bougent, 50 000 entités répliquées), même machine, temps de pas | `bench/scene-reseau` | joueurs à temps de pas donné : budget à fixer par la mesure |
| bande passante par client | octets par joueur et par seconde, avec et sans écart, avec et sans codeur, 1 et 2 références | `bench/reseau-serveur`, `prep-reseau-codage`, `bench/scene-reseau` | budget à fixer par la mesure |
| C-7 latence perçue avec prédiction | entrée → image du joueur ; entrée → image chez un autre joueur ; RTT 0 à 200 ms, pertes 0 à 10 %, graine fixe | `bench/latence` | le joueur local : aucune attente d'aller-retour ; l'autre joueur : le délai d'interpolation, publié |
| cadence d'envoi | latence et octets à 30, 60, 120 envois | `prep-reseau-cadence-envoi` | choisit `net.send.rate_hz` |
| paliers | octets et µs par observateur à 10², 10³, 10⁴ objets visibles ; 1 et 3 paliers ; saut visible | `prep-reseau-fidelite-distance` | choisit les distances et diviseurs |
| congestion sous réseau chargé (§3.5.1) | goulot de 2, 10 et 50 Mbit/s ; file de 50, 200 et 1 000 ms ; aller-retour de 20, 80 et 200 ms ; un flux concurrent en masse (TCP Cubic) dans le même goulot ; un gros état envoyé pendant la partie ; files FIFO, puis à marquage ECN, puis L4S (DualPI2) ; `bbr3`, `cubic`, `new_reno` | `prep-reseau-congestion` | choisit `net.quic.congestion` : le délai des entrées au 99e centile le plus bas, avec un débit du gros état d'au moins 90 % de celui de Cubic, sans affamer le flux concurrent (il garde au moins la moitié de sa part juste) ; publie l'effet de `net.quic.ecn_response` |
| transport | surcoût par datagramme, µs par paquet, mémoire à 10³ et 10⁴ connexions, perte silencieuse au web, un fil contre plusieurs | `prep-reseau-quic-datagrammes` | choisit `net.io.*` |
| acquittements | dans l'entrée contre flux fiable | `prep-reseau-acquits` | choisit l'emplacement |
| copies distantes | trois modes, latence perçue, µs, corrections | `prep-reseau-copies-distantes` | justifie le défaut (EX-17) |
| écrivains parallèles | 1 à N cœurs | `prep-reseau-ecrivains` | montée avec les cœurs |
| correction par îlot | photo, restauration, rejeu ; un îlot touché parmi 100 | `prep-physique-retour` (P5) | coût proportionnel aux îlots |
| canaux par processus | N canaux de M bots, durée du pas en fonction de N | `bench/serveurs-simulation`, `prep-serveurs-contention` | publié |
| passage d'un canal à l'autre | durée, entités perdues ou doublées, coupure au milieu | `prep-serveurs-transfert` | 0 perdu, 0 doublé |
| photo périodique | p99 du pas, temps de reprise | `prep-serveurs-photo` | aucun pas au-delà du budget |
| ruée d'arrivées | 10 000 bots en 10 s sur le service en mémoire | `prep-serveurs-ruee` | file bornée, refus propres |
| C-1, C-2, C-5, C-8, C-9 | toujours | — | — |

Tests nommés (extraits) : `still_world_costs_no_send_work`, `send_allocates_nothing`,
`receive_allocates_nothing`, `coder_allocates_nothing`, `solo_game_has_no_net_node`,
`network_never_blocks_a_step`, `plaintext_packet_refused`, `forged_token_refused`,
`type_table_mismatch_refused`, `wire_reads_previous_version`, `control_reads_previous_version`,
`position_precision_same_far_from_origin`, `level_identity_same_without_exchange`,
`net_identity_never_reused_in_session`, `group_applied_at_same_point`,
`structure_applied_whole_per_step`, `call_arrives_after_its_state`, `bad_call_refused_not_kicked`,
`client_cannot_declare_unlisted_zone`, `resume_restores_kept_state`, `resume_never_matches_by_address`,
`late_input_dropped_never_rewrites_past`, `dilation_bounded_and_reported`,
`correction_is_smoothed_not_snapped`, `island_has_one_mode`, `big_state_does_not_freeze_entity`,
`move_survives_cut_in_the_middle`, `two_channels_share_no_net_state`,
`server_graph_has_no_presentation_module`, `wire_has_no_engine_dependency`,
`sensitive_type_not_replicated_without_consent`, `player_name_marked_untrusted`,
`congestion_controller_is_the_setting`, `ce_mark_reduces_inflight_once_per_round`,
`l4s_on_is_blocked_and_reported`, `loopback_solo_matches_paired` (P1 `solo_matches_paired` par le bouclage sérialisé). Fuzz : une cible
par décodeur de `t3dd_net_wire`. Exemples : `examples/p9-reseau` (un serveur et deux clients sans
fenêtre, conduits par commandes) ; `examples/p9-serveurs` (deux serveurs, des clients, un passage).

**Module au choix (DEC-101)** : `solo_game_has_no_net_node` prouve qu'un jeu sans `net` n'a ni nœud ni
fil ; `project.module.check_presence` (P1) prouve sur le binaire livré qu'aucune option du multijoueur
n'y est ; `bench/session-solo` (P1) mesure ce que pèse `net` pris mais éteint.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | À quoi | Coût | Pourquoi |
|-------|--------|------|----------|
| deux précisions de texte de P1 (type `NetIdentity`, origine `BatchOrigin::Replica`) | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` validés | deux lignes partagées, aucune promesse retirée | partie 011 §2.6 |
| aucun transport UDP à nous | brief (« QUIC ou UDP maison ») | aucun | DEC-355 : QUIC |
| la voix seulement comme flux | brief des serveurs | le codage attend l'audio | T-AUD-17 |

### 13.2 Risques

| Risque | Effet | Ce qui le lève |
|--------|-------|----------------|
| le coût des rafales chez le client à 100 joueurs | images perdues | rejeu par îlot, copies `interpolate` par défaut ; `prep-physique-retour`, `prep-reseau-copies-distantes` |
| contention de N canaux par machine | joueurs par cœur plus bas que prévu | `prep-serveurs-contention` avant tout chiffre publié |
| modèles du codeur appris sur un jeu d'essai qui ne ressemble pas au jeu | gain plus faible | modèles par type versionnés ; un projet peut les réapprendre au banc |
| navigateurs : certificats et API qui divergent (Safari sans `datagrams.writable`) | client web dégradé | `prep-web-transport` ; repli WebSocket visible |
| consoles : sockets et identités sous accord | non mesurées | conçues sans être mesurées (DEC-137) |
| brevets relus sur la seule revendication 1 | voie à revoir | conseil en brevets avant les lots touchés (§13.3) |

### 13.3 Brevets à faire relire par le conseil avant les lots qui les touchent

US 8,572,280 (`reseau-ecriture`), US 12,373,615 (`reseau-compensation-de-latence`), US 9,687,737
(`reseau-priorite-et-paliers`), US 11,771,984 et US 10,773,168 (`reseau-horloge-et-entrees`),
US 11,810,245 (`reseau-ecriture`), US 12,814,403 (aucun lot : rien n'est envoyé), US 11,234,023
(`reseau-codeur`), US 10,960,304 et US 9,318,003 (`reseau-serveur-photo-et-reprise`), US 2010/0113159
(`reseau-serveur-transfert`), US 9,489,762 (option « cacher l'invisible »). Voie prise : tête §8.

### 13.4 Décisions reçues

DEC-360 (2026-12-18) : `ring` admis dans le seul module réseau ; plan de contrôle en gRPC, paquets de
jeu à notre format ; orchestration par une interface de cycle de vie, réalisation locale et réalisation
Kubernetes. Aucune question ne reste ouverte dans ce design.

## 14. Découpage en lots

Tous les lots sont préfixés `reseau-`. Aucun code avant `Statut : VALIDÉ`. Deux lots ne possèdent
jamais le même fichier ; la colonne « Lignes partagées » nomme les lignes d'un fichier d'un autre
design qu'un lot change, avec la précision de texte qui les permet (partie 011 §2.6).

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------|-----------|----------------|
| `reseau-fil` | en-têtes, acquittements, champs codés, messages de session, table des types, jeton (format, trait d'ouverture), codes d'erreur, cibles de fuzz | `crates/t3dd_net_wire/{Cargo.toml,src/lib.rs,src/header/**,src/ack/**,src/session/**,src/types/**,src/token/**,src/error.rs}`, `fuzz/net_wire/**` | `Cargo.toml` (membre), `tools/crates.tsv` (ligne de la crate) | — | fuzz sans panique ; `wire_has_no_engine_dependency` ; `wire_reads_previous_version` |
| `reseau-codeur` | codeur à intervalles, classes de résidu, modèles statiques versionnés | `crates/t3dd_net_wire/src/coder/**` | — | `reseau-fil` | `coder_allocates_nothing` ; aller et retour `proptest` |
| `reseau-transport-interface` | trait `NetTransport`, bouclage sérialisé, simulateur de conditions, fil réseau, anneaux, module `net` (manifeste, commandes `net.status`, `net.conditions.*`) | `crates/t3dd_net/{Cargo.toml,src/lib.rs,src/transport/**,src/loopback/**,src/conditions/**,src/io/**,src/module.rs}` (la métadonnée `design` du manifeste pointe vers ce fichier) | `tools/crates.tsv` : la ligne de `t3dd_net`, dont le renvoi vers `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` est mort, pointe vers ce fichier | `reseau-fil` | `network_never_blocks_a_step` ; `loopback_solo_matches_paired` |
| `reseau-transport-quic` | QUIC natif, Retry, vérificateur par empreinte, certificat engendré, réglages `net.quic.*` | `crates/t3dd_net_quic/{Cargo.toml,src/lib.rs,src/quic/**,src/cert/**}` | `Cargo.toml` (options de `quinn`, `ring`), `deny.toml` (`quinn-proto` ≥ 0.11.18 ; refus de `aws-lc-rs` et `aws-lc-sys`) | `reseau-transport-interface` | `plaintext_packet_refused` ; `prep-reseau-quic-datagrammes` |
| `reseau-congestion` | contrôleur `Bbr3` d'après `draft-ietf-ccwg-bbr-07`, réponse ECN `classic` et `ignore`, réponse proportionnelle du mode `l4s` (inactive tant que quinn n'envoie que ECT(0)), réglages `net.quic.congestion`, `net.quic.ecn_response`, `net.quic.l4s`, champs de congestion de `net.connection.get` ; contribution proposée à quinn (choix du code ECN par le contrôleur) ; banc `prep-reseau-congestion` (mode « simulateur » sur la machine de mesure ; mode « réseau réel » par dummynet sous macOS et files du noyau sous Linux : `netem`, `fq_codel`, `dualpi2` si le noyau l'offre) | `crates/t3dd_net_quic/src/congestion/**`, `bench/prep-reseau-congestion/**` | `crates/t3dd_net_quic/src/lib.rs` (`mod congestion`) ; `crates/t3dd_net/src/conditions/**` (file du goulot et marquage CE du simulateur, relu par `reseau-transport-interface`) | `reseau-transport-quic` ; relecture des déclarations de brevets de l'IETF (§3.5.1) | `congestion_controller_is_the_setting`, `ce_mark_reduces_inflight_once_per_round`, `l4s_on_is_blocked_and_reported` ; banc publié |
| `reseau-transport-webtransport` | serveur et client WebTransport par `wtransport` | `crates/t3dd_net_quic/src/webtransport/**` | `Cargo.toml` (`wtransport`) | `reseau-transport-quic` | `browser_pinned_certificate_accepted` (navigateur sans tête en CI) |
| `reseau-transport-websocket` | repli WebSocket serveur et client | `crates/t3dd_net_websocket/**` | `Cargo.toml` (`tungstenite`, `tokio-rustls`) | `reseau-transport-interface` | essai de repli UDP filtré |
| `reseau-transport-navigateur` | client du navigateur | `crates/t3dd_net_browser/**` | — | `reseau-transport-webtransport`, design de l'export web (P8) | `prep-web-transport` |
| `reseau-identite` | `NetIdentity`, identités de niveau, provisoires | `crates/t3dd_replication/src/identity/**` | `crates/t3dd_ecs/src/identity/mod.rs` (le type, à côté de `Authority`) | — | `net_identity_never_reused_in_session`, `level_identity_same_without_exchange` |
| `reseau-description` | `WireLayout` tiré de la réflexion, conditions de champ, types sensibles | `crates/t3dd_replication/{Cargo.toml,src/lib.rs,src/describe/**}` (la métadonnée `design` du manifeste pointe vers ce fichier) | `tools/crates.tsv` : la ligne de `t3dd_replication`, même renvoi mort, pointe vers ce fichier | `reseau-fil`, `reseau-identite` | `wire_layout_built_at_registration` ; `sensitive_type_not_replicated_without_consent` |
| `reseau-connexion-admission` | connexions, étapes d'admission, délais, fermeture, raisons, quotas d'appels | `crates/t3dd_net/src/session/**`, `crates/t3dd_net/src/quota/**` | — | `reseau-transport-interface` | `forged_token_refused`, `bad_call_refused_not_kicked` |
| `reseau-reprise` | places de reprise, secret, état gardé | `crates/t3dd_net/src/resume/**` | — | `reseau-connexion-admission` | `resume_restores_kept_state`, `resume_never_matches_by_address` |
| `reseau-decouverte-lan` | mDNS, code de partie, `net.host.*`, `net.discovery.*` | `crates/t3dd_net/src/discovery/**` | `Cargo.toml` (`mdns-sd`) | `reseau-connexion-admission` | deux machines du réseau local se trouvent |
| `reseau-horloge-et-entrees` | `ClockSync`, `InputReserve`, dilatation, datagramme d'entrées, `late_policy = drop` pour `network`, `sub_step` | `crates/t3dd_net/src/clock/**`, `crates/t3dd_net/src/input/**` | `crates/t3dd_command` : valeur `drop` de `command.play.late_policy` pour l'origine `network` (précision de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `reseau-connexion-admission` | `late_input_dropped_never_rewrites_past`, `dilation_bounded_and_reported` |
| `reseau-pertinence` | filtres composables, cellules accordées et confirmées, hystérésis, option « cacher l'invisible » | `crates/t3dd_replication/src/interest/**` | — | `reseau-description` | `client_cannot_declare_unlisted_zone` |
| `reseau-priorite-et-paliers` | paliers, quantification par magasin, seaux par cellule, priorité, budget | `crates/t3dd_replication/src/tier/**`, `crates/t3dd_replication/src/priority/**` | — | `reseau-description`, `reseau-codeur` | `prep-reseau-fidelite-distance` |
| `reseau-ecriture` | écrivain par connexion, références acquittées, registre par paquet, photo d'arrivée, nœuds de la phase `send` | `crates/t3dd_replication/src/writer/**`, `crates/t3dd_replication/src/baseline/**` | — | `reseau-pertinence`, `reseau-priorite-et-paliers`, `reseau-horloge-et-entrees` | `send_allocates_nothing`, `still_world_costs_no_send_work` |
| `reseau-lecture` | lecteur, application au nœud 1 étape (e), `BatchOrigin::Replica`, références en attente, groupes | `crates/t3dd_replication/src/reader/**` | `crates/t3dd_ecs` : variante `Replica` de `BatchOrigin` ; `crates/t3dd_frame` : la suite interne du lot reçu à l'étape (e) (précisions de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | `reseau-ecriture` | `receive_allocates_nothing`, `group_applied_at_same_point`, `structure_applied_whole_per_step` |
| `reseau-appels` | appels déclarés, capacités, pièces jointes, ordre, événements de présentation, `net.call.list` | `crates/t3dd_replication/src/calls/**` | — | `reseau-lecture` | `call_arrives_after_its_state` |
| `reseau-prediction-et-correction` | comparaison au pas N, `TrackHook` de rafale, décalage de correction, recalages comptés | `crates/t3dd_replication/src/predict/**` | `crates/t3dd_frame` : le canal de publication du décalage de correction annoncé par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15 | `reseau-lecture` | `correction_is_smoothed_not_snapped` |
| `reseau-copies-distantes` | trois modes, délai d'interpolation | `crates/t3dd_replication/src/remote/**` | — | `reseau-lecture` | `prep-reseau-copies-distantes` |
| `reseau-corps` | quatre modes, mode par îlot, promotion, appel de `choose_replayed_islands` | `crates/t3dd_replication/src/bodies/**` | texte de Q-23 dans `027-physique` (précision) | `reseau-prediction-et-correction`, lots de P5 | `island_has_one_mode` |
| `reseau-compensation-de-latence` | requête en lecture seule au pas passé, fenêtre bornée | `crates/t3dd_replication/src/lagcomp/**` | — | `reseau-lecture`, lot de P5 de la porte des requêtes | `lag_switch_window_bounded` |
| `reseau-commandes-et-reglages` | commandes et réglages `net.*` restants, coûts, échantillonnage | `crates/t3dd_net/src/commands/**`, `crates/t3dd_replication/src/commands/**`, `crates/t3dd_replication/src/cost/**` | — | lots ci-dessus de chaque crate | parité des commandes (`command-parity`) |
| `reseau-serveur-programme` | module `server`, hôte, cycle de vie, arrêt propre | `crates/t3dd_server/{Cargo.toml,src/lib.rs,src/program/**}` | — (la cible `server` de `project.bundle.run` est accordée par 023, lot `jeu-livre-linux`) | `reseau-ecriture` | `server_graph_has_no_presentation_module` |
| `reseau-serveur-canaux` | canaux, saturation, vidange | `crates/t3dd_server/src/channel/**` | — | `reseau-serveur-programme` | `two_channels_share_no_net_state`, `prep-serveurs-contention` |
| `reseau-serveur-transfert` | passage en deux temps, jeton de transfert | `crates/t3dd_server/src/transfer/**` | — | `reseau-serveur-canaux` | `move_survives_cut_in_the_middle` |
| `reseau-serveur-photo-et-reprise` | photo périodique, reprise d'un canal | `crates/t3dd_server/src/photo/**` | — | `reseau-serveur-canaux` | `prep-serveurs-photo` |
| `reseau-spectateurs-et-enregistrement` | flux de spectateur, relais, enregistrement, lecture | `crates/t3dd_server/src/spectator/**`, `crates/t3dd_server/src/record/**` | — | `reseau-serveur-canaux` | lecture d'un enregistrement à l'identique |
| `reseau-protocole-commun` | fichiers `.proto` du plan de contrôle, code engendré par `tonic-prost-build` et `protox`, client gRPC vers Trillion3D Server, trait `ControlPlane` et `LocalControlPlane` avec sa face en mémoire | `crates/t3dd_net_wire/proto/**`, `crates/t3dd_net_wire/build.rs`, `crates/t3dd_net_wire/src/control/**`, `crates/t3dd_server/src/control/**` | `Cargo.toml` (`tonic`, `tonic-prost`, `prost`, `tonic-prost-build`, `protox` avec leurs options, §10) | `reseau-fil`, `reseau-serveur-programme` | `control_reads_previous_version`, `in_memory_control_plane_runs_example` |
| `reseau-orchestration-kubernetes` | `KubernetesControlPlane` : SDK local à la manière d'Agones (gRPC vers le side-car), sondes HTTP de vie et de disponibilité, arrêt sur `SIGTERM` ; lève le `[à vérifier]` des variables d'environnement et du `.proto` du SDK sur agones.dev | `crates/t3dd_server/src/kubernetes/**` | — | `reseau-protocole-commun` | essai contre un side-car simulé ; `kubernetes_probe_follows_state` |
| `reseau-editeur` | vues de l'éditeur (§9 de la tête) | `crates/t3dd_editor_tools/src/net/**` | — | `reseau-commandes-et-reglages` | chaque action est une commande |
| `reseau-bancs` | bancs `prep-reseau-*` et `bench/reseau-serveur`, `bench/scene-reseau`, `bench/serveurs-simulation` | `bench/reseau-*/**`, `bench/scene-reseau/**`, `bench/serveurs-simulation/**` | — | lots mesurés | fiches avec machine, commande, commit |
| `reseau-exemple` | `examples/p9-reseau`, `examples/p9-serveurs` | `examples/p9-reseau/**`, `examples/p9-serveurs/**` | — | `reseau-serveur-transfert`, `reseau-copies-distantes` | un serveur et deux clients sans fenêtre, conduits par commandes |

**Lignes partagées communes à tous les lots** : la déclaration de son module (`mod …;` et ses `pub use`)
dans le `src/lib.rs` de la crate, dont le fichier appartient au premier lot de la crate ; sa ligne dans
la liste des membres du `Cargo.toml` de l'espace de travail et dans `tools/crates.tsv` pour une crate
neuve ; sa ligne de dépendance dans le `Cargo.toml` de la crate. Ces lignes ne se touchent qu'en
ajout, jamais en modification d'une ligne d'un autre lot.

Ordre conseillé : `reseau-fil` et `reseau-identite` en parallèle ; puis transport et description ;
puis session, horloge, pertinence et paliers en parallèle ; puis écriture et lecture ; puis le reste
en parallèle. Les bancs préparatoires `prep-reseau-*` ne touchent que des bibliothèques tierces et
partent avant la validation s'il le faut (règle « mesurer avant la porte »).

## 15. Précisions après validation

Une précision s'écrit dans le texte de ce design, à sa place (DEC-322) ; un changement de promesse
repasse par le mainteneur (DEC-264).

| Date | Précision | Où | Promesse retirée ? |
|---|---|---|---|
| 2026-12-19 | contrôle de congestion de QUIC : BBR version 3 à nous au lieu de Cubic par défaut, réponse à ECN, L4S prêt et bloqué tant que quinn n'envoie que ECT(0) ; réglages `net.quic.congestion`, `net.quic.ecn_response`, `net.quic.l4s` ; champs de `net.connection.get` ; lot `reseau-congestion` ; banc `prep-reseau-congestion` ; file du goulot et marquage CE dans le simulateur de conditions | partie 012, §3.5.1 ; partie 016, réglages, §12, §14 ; tête, §8 et §9 | non : ajout seulement |

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Dessins du serveur montrés** | montrer les aides dessinées par le serveur | cachés | personne | oui | tout | spec 028 (issue 332) |

### Essai du jeu dans l'éditeur

**But (issue 335), à prouver par un essai** : La personne essaie son jeu comme le joueur le verra. Elle choisit la fenêtre, l'appareil, le nombre de joueurs et le réseau.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Nombre de joueurs** | choisir combien de joueurs s'ouvrent | 1 | personne | oui | tout | spec 028 (issue 335) |
| **Rôle réseau** | jouer seul, héberger, ou rejoindre un serveur | seul | personne | oui | tout | spec 028 (issue 335) |
| **Serveur à part** | lancer un serveur sans image | non | personne | oui | tout | spec 028 (issue 335) |
| **Un seul programme ou plusieurs** | faire tourner tous les joueurs dans un programme | un seul | personne | oui | tout | spec 028 (issue 335) |
| **Port du serveur d'essai** | choisir le port | 17777 | personne | oui | tout | spec 028 (issue 335) |
| **Scène du serveur d'essai** | choisir une autre scène pour le serveur | la même | personne | oui | tout | spec 028 (issue 335) |
| **Options du serveur d'essai** | ajouter des options de jeu et de lancement | aucune | personne | oui | tout | spec 028 (issue 335) |
| **Cadence du serveur et des joueurs** | donner une cadence fixe à chacun | celle du projet | personne | oui | tout | spec 028 (issue 335) |
| **Taille des fenêtres des autres joueurs** | choisir leur taille | 640 × 480 | personne | oui | tout | spec 028 (issue 335) |
| **Joueur principal** | choisir quelle fenêtre garde le son et la voix | la première | personne | oui | tout | spec 028 (issue 335) |
| **Manette de la seconde fenêtre** | envoyer la première manette au second joueur | non | personne | oui | tout | spec 028 (issue 335) |
| **Dessins du serveur pendant l'essai** | montrer les aides du serveur, avec leur teinte | non | personne | oui | tout | spec 028 (issue 335) |
| **Mauvais réseau simulé** | choisir retard, pertes et sens du trafic | éteint | personne | oui | tout | spec 028 (issue 335) |
| **Joueur qui arrive en retard** | ajouter un joueur pendant l'essai | permis | personne | oui | tout | spec 028 (issue 335) |
| **Comptes d'essai** | donner un compte à chaque joueur d'essai | aucun | personne | oui | tout | (issue 335) |
| **Panneaux de réseau montrés** | choisir les panneaux de prédiction du joueur | aucun | personne | oui | tout | spec 028 (issue 335) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scène de départ du serveur** | choisir la scène ouverte par un serveur | celle du jeu | projet | oui | tout | spec 028 (issue 338) |
| **Rediffusion enregistrée** | choisir où vont les parties enregistrées et leur nombre | 10 | projet | oui | tout | spec 028 (issue 338) |
| **Cadence du serveur** | choisir calculs et écritures de journal du serveur par seconde | 120 calculs, 30 écritures de journal | projet | oui | tout ; DEC-116 parle des calculs seulement, le journal reste à 30 ; DEC-116 garde « 120 calculs, 30 écritures de journal » ; l'issue 338 demandait « 30 » | spec 028 (issue 338) |

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Adresse d'un service web** | choisir adresse, nom du programme et journal des demandes | aucune | projet | oui | tout | (issue 339) |
| **Accès à un service web** | garder l'identité hors du projet, et la renouveler | coffre du système | personne | oui | tout | (issue 339) |
| **Pages web faites par l'éditeur** | allumer le serveur de pages et choisir le port | éteint | personne | oui | tout | (issue 339) |
| **Échange avec un appareil distant** | choisir la taille des échanges | auto | projet | oui | tout | (issue 339) |
| **Étiquettes sur le réseau** | choisir la place prise par une étiquette envoyée | auto | projet | oui | tout | spec 028 (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rediffusion au lancement** | jouer une partie enregistrée puis quitter | aucune | personne | non : lu au lancement | tout | spec 028 (issue 340) |
| **Compression du réseau au lancement** | allumer la compression des messages et garder un échantillon | celle du projet | personne | non : lu au lancement | tout | spec 028 (issue 340) |
| **Adresse et port de jeu** | choisir l'adresse, le port et leur partage | auto | personne | non : lu au lancement | tout | spec 028 (issue 340) |
| **Mauvais réseau au lancement** | choisir retard, pertes et délais | éteint | personne | non : lu au lancement | tout | spec 028 (issue 340) |
| **Serveur découpé en plusieurs programmes** | choisir nombre, adresses et partenaires | un seul | personne | non : lu au lancement | tout | spec 028 (issue 340) |
| **Demandes web au lancement** | choisir intermédiaire, délais et contrôle des certificats | ceux du système | personne | non : lu au lancement | tout | (issue 340) |
| **Service en ligne au lancement** | choisir le service, le compte d'essai et la région | celui du projet | personne | non : lu au lancement | tout | (issue 340) |
| **Magasin d'essai** | simuler l'achat et le lieu d'un magasin | non | personne | non : lu au lancement | tout | (issue 340) |

### Physique, collisions et tissu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Corps articulé sur un serveur** | calculer les corps articulés sans image | oui | projet | oui | tout | spec 028 (issue 344) |
| **Physique prévue sur le réseau** | choisir la règle de prévision et de reprise | active dans les modules de réseau | projet | oui | tout ; DEC-296 garde « active dans les modules de réseau » ; l'issue 344 demandait « éteinte » | spec 028, 027 (issue 344) |
| **Correction d'écart avec le serveur** | choisir distance, angle et durée de correction | auto | projet | oui | tout | spec 028 (issue 344) |
| **Physique copiée sur le réseau, valeurs avancées** | choisir écarts, reprise et lissage | livrées | projet | oui | tout | spec 028 (issue 344) |

### Interface du jeu, sous-titres et langues

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Interface sur un serveur** | charger l'interface sans image | non | projet | oui | tout | spec 028 (issue 346) |

### Audio

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Voix des joueurs** | choisir la fréquence de la voix | 16 000 | projet | oui | tout | spec 028 (issue 347) |

### Personnages non joueurs, chemins et foules

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Carte chez le joueur** | permettre le calcul sur la machine du joueur | non | projet | oui | tout | spec 028 (issue 352) |
| **Foule sur le réseau** | choisir case, cadence et nombre par joueur | auto | projet | oui | tout | spec 028 (issue 352) |

### Réseau et sécurité

**But (issue 353), à prouver par un essai** : Une partie à plusieurs reste fluide malgré un mauvais réseau. Le serveur se protège contre la triche et les attaques.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Cadence d'envoi du serveur** `net.send.rate_hz` | choisir le nombre d'envois par seconde | 60 | projet | oui | tout ; DEC-358 garde « 60 » ; l'issue 353 demandait « 30 » | spec 028 (issue 353) |
| **Débit par joueur** | choisir le débit sur internet et en réseau local | 100 Ko/s | projet | oui | tout | spec 028 (issue 353) |
| **Tampons du réseau** | choisir la taille des tampons | auto | projet, plateforme | oui | tout | spec 028 (issue 353) |
| **Délais de connexion** | choisir première connexion, silence et fermeture | 60 s | projet | oui | tout | spec 028 (issue 353) |
| **Mauvais réseau simulé, par profil** | créer des profils de retard et de pertes | trois profils | projet | oui | tout | spec 028 (issue 353) |
| **Mauvaise connexion signalée** | choisir le retard et les pertes qui déclenchent l'avis | 160 ms | projet | oui | tout | spec 028 (issue 353) |
| **Port de jeu** | choisir le port et combien d'autres essayer | 7777 | projet | oui | tout | spec 028 (issue 353) |
| **Nombre de joueurs et de spectateurs** | choisir les limites | 16 et 2 | projet | oui | tout | spec 028 (issue 353) |
| **Salle d'attente** | choisir port, délais et vérification avant la partie | auto | projet | oui | tout | (issue 353) |
| **Mouvement envoyé par le joueur** | choisir la cadence et la baisse sur une ligne lente | auto | projet | oui | tout | spec 028 (issue 353) |
| **Écart corrigé par le serveur** | choisir l'écart permis et la correction | 0,05 m | projet | oui | tout | spec 028 (issue 353) |
| **Prévision** | choisir la règle et ses aides | active dans les modules de réseau | projet | oui | tout ; DEC-296 garde « active dans les modules de réseau » ; l'issue 353 demandait « éteinte » | spec 028 (issue 353) |
| **Service de copie des objets** | choisir le module de réseau et ses canaux | livré | projet | oui | tout | spec 028 (issue 353) |
| **Objets utiles seulement** | envoyer un objet selon distance et propriétaire | oui | projet | oui | tout | spec 028 (issue 353) |
| **Priorité d'envoi** | choisir selon distance, champ de vue et propriétaire | distance | projet | oui | tout | spec 028 (issue 353) |
| **Nombre d'objets envoyés** | borner les objets par image et par joueur | auto | projet | oui | tout | spec 028 (issue 353) |
| **Fréquence de contrôle d'un objet** | choisir la fréquence, par sorte | 30 par seconde | projet | oui | tout | spec 028 (issue 353) |
| **Grands messages coupés** | choisir la taille des morceaux | auto | projet | oui | tout | spec 028 (issue 353) |
| **Étiquettes envoyées en court** | choisir les étiquettes fréquentes et leur forme | auto | projet | oui | tout | spec 028 (issue 353) |
| **Compression des messages** | allumer la compression et choisir le dictionnaire | éteinte | projet | oui | tout | spec 028 (issue 353) |
| **Partie enregistrée depuis le réseau** | choisir le temps par image et l'adresse d'envoi | 2 ms | projet | oui | tout | spec 028 (issue 353) |
| **Origine du monde par joueur** | permettre une origine propre à chaque joueur | non | projet | oui | tout | spec 028 (issue 353) |
| **Monde partagé entre serveurs** | choisir nombre, numéro et reprise | un serveur | projet | oui | tout | spec 028 (issue 353) |
| **Demandes web du jeu** | permettre, et choisir les adresses autorisées | permises | projet | oui | tout | (issue 353) |
| **Délais d'une demande web** | choisir connexion, réponse et durée totale | 30 s | projet | oui | tout | (issue 353) |
| **Nombre de demandes web** | choisir le nombre par serveur et le travail de fond | 16 | projet | oui | tout | (issue 353) |
| **Intermédiaire réseau** | choisir l'adresse et les exceptions | celui du système | personne | oui | tout | (issue 353) |
| **Téléchargement en fond** | continuer quand le jeu est caché | oui | projet, plateforme | oui | tout | (issue 353) |
| **Fichiers lus à une adresse** | choisir l'adresse des fichiers et la mesure de débit | aucune | projet | oui | tout | (issue 353) |
| **Liaisons web permanentes** | choisir délais, taille et protocoles | auto | projet | oui | tout | (issue 353) |
| **Recherche sur le réseau local** | choisir le port d'annonce | auto | projet | oui | tout | spec 028 (issue 353) |
| **Relais par une boutique en ligne** | permettre les relais et choisir les délais | oui | projet | oui | tout | (issue 353) |
| **Chiffrement de la partie** | choisir le module qui chiffre et rend les messages sûrs | allumé | projet | oui | tout | spec 028 (issue 353) |
| **Certificats** | contrôler l'identité d'un serveur et choisir les certificats | contrôlée | projet | oui | tout | (issue 353) |
| **Tricheur sur le temps** | détecter un joueur trop rapide et le corriger | oui | projet | oui | tout | spec 028 (issue 353) |
| **Tricheur qui coupe sa ligne** | détecter une coupure voulue | non | projet | oui | tout | spec 028 (issue 353) |
| **Trop d'appels d'un joueur** | compter, ralentir puis exclure | oui | projet | oui | tout | spec 028 (issue 353) |
| **Trop de paquets** | détecter une attaque et couper | oui | projet | oui | tout | spec 028 (issue 353) |
| **Fautes de réseau répétées** | choisir combien de fautes avant de couper | auto | projet | oui | tout | spec 028 (issue 353) |
| **Copie des objets, valeurs avancées** | choisir priorité, sommeil, filtre et tailles | auto | projet, plateforme | oui | tout | spec 028 (issue 353) |
| **Transport du réseau, valeurs avancées** | choisir tampons, fils, débit et reprise | auto | projet, plateforme | oui | tout | spec 028 (issue 353) |
| **Prévision et reprise, valeurs avancées** | choisir retard, historique et lissage | auto | projet | oui | tout | spec 028 (issue 353) |
| **Partie enregistrée, valeurs avancées** | choisir cadence, points de reprise et temps par image | auto | projet | oui | tout | spec 028 (issue 353) |
| **Demandes web, valeurs avancées** | choisir délais, reprises, nombre et cache | auto | projet, plateforme | oui | tout | spec 028 (issue 353) |
| **Serveur préparé d'avance** | copier un serveur prêt pour ouvrir vite une partie | non | plateforme | oui | tout | spec 028 (issue 353) |

### Services en ligne et vie privée

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Service en ligne** | choisir le service, par plateforme | aucun | projet, plateforme | oui | tout | (issue 354) |
| **Clés d'un service en ligne** | garder numéros et secrets hors du projet public | coffre du système | projet, personne | oui | tout | (issue 354) |
| **Compte de la boutique** | choisir connexion, invités et reprise | connexion du système | projet, plateforme | oui | tout | (issue 354) |
| **Réglages d'une boutique en ligne** | choisir version, serveur, délais et protection | auto | projet, plateforme | oui | tout | (issue 354) |
| **Service d'essai** | jouer avec de faux comptes, avec ou sans connexion | éteint | personne | oui | tout | (issue 354) |
| **Version comparée en ligne** | choisir le numéro qui sépare deux versions | version du jeu | projet | oui | tout | (issue 354) |
| **Tâches en ligne** | choisir le nombre de tâches et la fréquence de contrôle | auto | projet | oui | tout | (issue 354) |
| **Groupe d'amis** | choisir taille, invitation, et départ en cas de coupure | 4 | projet | oui | tout | (issue 354) |
| **Jeu entre plateformes** | permettre, et nommer chaque plateforme | oui | projet | oui | tout | (issue 354) |
| **Voix entre joueurs** | allumer, choisir appui pour parler et nombre de voix | éteinte | projet, personne | oui | tout | spec 028 (issue 354) |
| **Voix, valeurs avancées** | choisir micro, silence, qualité et retard | auto | projet, personne | oui | tout | (issue 354) |
| **Région de jeu** | choisir régions, mesures et retard permis | la plus proche | projet, personne | oui | tout | (issue 354) |
| **Noms et messages filtrés** | choisir longueur et filtre | filtrés | projet | oui | tout | (issue 354) |
| **Services en ligne, valeurs avancées** | choisir délais, essais et comptes de contrôle | livrées | projet, plateforme | oui | tout | (issue 354) |
| **Groupe et salle d'attente, valeurs avancées** | choisir délais, reconnexion et place gardée | livrées | projet | oui | tout | (issue 354) |

### Animation, personnages et capture

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Animation sur un serveur** | retirer les données inutiles sans image | non | projet | oui | tout | spec 028 (issue 355) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Lien entre console et boutique** | choisir l'adresse qui ouvre le jeu | auto | plateforme | oui | tout | (issue 359) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Essai avec faux joueurs** | choisir serveurs, joueurs et robots | un serveur | personne | oui | tout | spec 028 (issue 364) |
