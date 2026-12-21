# réseau — 3.1 à 3.9 : architecture, crates, fils, chemins ; transport, chiffrement, admission, délais, reprise, découverte, sécurité ; 5. Modèle d'exécution ; 6. Mémoire
Index : [réseau](010-reseau-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

Le réseau a trois étages, et chacun a un seul propriétaire.

| Étage | Ce qu'il fait | Où il tourne | Crate |
|-------|---------------|--------------|-------|
| **le fil** | octets sur le réseau : sockets, QUIC, WebTransport, WebSocket, chiffrement, découpage en datagrammes, acquittements de transport | fil réseau, hors de la frame | `t3dd_net`, `t3dd_net_quic`, `t3dd_net_websocket`, `t3dd_net_browser` |
| **la session** | connexions, admission, jetons, délais, reprise, horloge réseau, réserve d'entrées, découverte, quotas | fil réseau (décisions par connexion), porte des commandes (entrées) | `t3dd_net` |
| **la réplication** | ce qui part vers qui, à quelle précision, dans quel ordre ; ce qui arrive et comment il s'applique ; la correction | nœuds du pas (phase `send`, nœud 1), tâches de l'ordonnanceur | `t3dd_replication` |

Le format des octets (en-têtes, champs codés, jetons, messages de contrôle) appartient à une
quatrième crate sans dépendance du moteur, `t3dd_net_wire`, que les trois étages et Trillion3D Server
importent : un message lu par deux programmes vit à un seul endroit (étude `004-…` §9.5).

Le serveur de simulation (`t3dd_server`) ajoute les canaux, leur cycle de vie et le plan de
contrôle ; il ne touche ni au fil ni à la réplication (partie 015).

```text
 serveur (piste authority, un canal)                         client (piste predicting)
 ┌──────────────────────────────┐                            ┌──────────────────────────────┐
 │ nœud 1 : actions datées (a′) │◄── porte (origine network) ◄┤ fil réseau : entrées ×6 + acq │
 │ systèmes, application, react │                            │                              │
 │ publication                  │                            │ nœud 1 (e) : lot reçu,       │
 │ phase send (tous les k pas) :│                            │   Replica ; comparaison au   │
 │  quantification par magasin  │                            │   pas N ; rafale par îlot     │
 │  écrivain par connexion  ────┼── anneau ─► fil réseau ───►│ systèmes prédits             │
 └──────────────────────────────┘           datagrammes      │ publication + décalage lissé │
                                            flux fiable      └──────────────────────────────┘
```

### 3.2 Modules au choix et socle (DEC-101)

| Module | Crates | Pris par défaut dans un nouveau projet ? | Hôtes | Ce qui se passe quand le projet ne le prend pas | Coût pris mais éteint |
|--------|--------|:---:|-------|-----------------------------------------------|-----------------------|
| `net` | `t3dd_net`, `t3dd_replication`, `t3dd_net_wire`, et la réalisation de transport de la plateforme | **oui** (DEC-147) ; `project.module.suggest` propose de le retirer à un jeu sans commande ni type réseau | `game`, `editor`, `server` | ses commandes, ses réglages et ses composants n'existent pas ; les options `rollback`, `paired-tracks`, `replication` de P1 ne sont pas compilées (`core.md` §3.12) ; une scène qui nomme un type réseau le garde comme donnée inconnue, refusée au chargement avec la commande qui ajoute le module | aucun fil réseau, aucun nœud dans la phase `send`, aucune écoute ; une piste solo reste un monde seul (`solo_game_has_no_net_node`) |
| `server` | `t3dd_server` | non | `server` | le rôle `server` est refusé au démarrage (`engine.role_needs_module`) | aucun canal en plus de la piste principale |

Le transport est choisi par la cible, à la compilation : QUIC et WebTransport (`t3dd_net_quic`) et
WebSocket (`t3dd_net_websocket`) sur toute cible native ; `t3dd_net_browser` seulement sur `wasm32`.
Un jeu web n'embarque pas quinn.

**Ce qui est du socle et ce qui est du module.** L'estampille des commandes, la photo, les rôles de
piste, l'autorité et la paire locale sont du socle de P1 : la logique de jeu est la même avec ou sans
`net` (DEC-136). Ce design ne met rien dans le socle, hors du type `NetIdentity` et de l'origine
`BatchOrigin::Replica`, demandés à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (partie 011, §2.6).

### 3.3 Crates

| Crate | Couche | Contenu | Dépend de | `unsafe` |
|-------|:---:|---------|-----------|:---:|
| `t3dd_net_wire` | 1 | en-têtes, champs codés à longueur variable, acquittements, codeur à intervalles et modèles, jeton (format, ouverture par un trait), messages de contrôle et de session, table des types, codes d'erreur ; fonctions pures `octets → Result`, cibles de fuzz | aucune crate du moteur | non |
| `t3dd_net` | 4 | module `net` : trait `NetTransport`, bouclage mémoire, simulateur de conditions, fil réseau, connexions, admission, reprise, `ClockSync`, `InputReserve`, découverte locale, quotas d'appels, commandes et réglages `net.*` | `t3dd_net_wire`, `t3dd_command`, `t3dd_settings`, `t3dd_module`, `t3dd_frame`, `t3dd_collections`, `t3dd_base` | non |
| `t3dd_net_quic` | 5 | réalisations QUIC natif (quinn) et WebTransport serveur et client (wtransport) ; vérificateur de certificat par empreinte | `t3dd_net`, `quinn`, `wtransport`, `rustls`, `ring` (DEC-360) | non (les dépendances en ont) |
| `t3dd_net_websocket` | 5 | repli WebSocket natif, serveur et client | `t3dd_net`, `tungstenite`, `tokio-rustls` | non |
| `t3dd_net_browser` | 5 | client WebTransport et WebSocket dans un navigateur, `wasm32` seulement | `t3dd_net`, `web-sys`, `js-sys`, `wasm-bindgen` | non |
| `t3dd_replication` | 4 | description du fil, détection par destinataire, filtres, priorité, paliers, écrivains, lecteurs, appels, prédiction, copies distantes, modes des corps, compensation de latence, coûts | `t3dd_net`, `t3dd_net_wire`, `t3dd_ecs`, `t3dd_reflect`, `t3dd_frame`, `t3dd_command`, `t3dd_physics` (porte du rejeu et des requêtes), `t3dd_math` | non |
| `t3dd_server` | 5 | module `server` : canaux, cycle de vie, saturation, passage en deux temps, photo périodique, spectateurs et enregistrement, client du plan de contrôle | `t3dd_replication`, `t3dd_net`, `t3dd_net_wire`, `t3dd_frame`, `t3dd_ecs`, `t3dd_scene`, `tonic` (plan de contrôle gRPC, DEC-360), `hyper` (sondes de Kubernetes) | non |

`t3dd_net` et `t3dd_replication` existent (manifestes seuls ; métadonnée `design` à pointer sur ce
fichier par le lot `reseau-transport-interface`). Les cinq autres sont neuves ; leurs noms ont été
cherchés dans `crates/` le 2026-12-18 : aucun n'existe.

**Pourquoi `t3dd_net_wire` est à part.** Trillion3D Server importe le jeton, les messages de contrôle
et les codes d'erreur ; il ne doit tirer ni l'ECS ni quinn (DEC-137, étude `004-…` §9.5). Le
contrôle `wire_has_no_engine_dependency` le garde.

### 3.3.1 Une frame, côté serveur

Un canal est une piste `authority` (P1). Pour un pas k qui envoie (`k mod (sim_rate / send_rate) = 0`) :

| Moment | Qui | Ce qui se fait |
|--------|-----|----------------|
| entre deux pas | fil réseau | lit les datagrammes ; décode l'en-tête ; pour chaque action du datagramme d'entrée, appelle la porte des commandes (`Registry::call`, origine `network`, toutes ses étapes) ; la porte la range dans la table des actions datées de la piste ; lit l'acquittement d'état et le pose dans l'anneau de la connexion |
| nœud 1 | piste | (a′) applique les actions datées du pas k, contrôles de P1 ; une action arrivée après son pas a déjà été jetée et comptée par la porte (§3.24) |
| systèmes à publication | piste | inchangé : P1 |
| phase `send`, nœud « acquis » | tâche exclusive courte | vide les anneaux d'acquittements de chaque connexion vers sa table d'acquis (aucune autre écriture) |
| phase `send`, nœuds de quantification | un par magasin répliqué, parallèle | pour chaque ligne changée depuis la plus ancienne version encore utile, quantifie la valeur pour chaque palier en usage ; range les lignes changées par cellule |
| phase `send`, écrivains | une tâche par connexion, parallèle | pertinence par cellule, priorité, budget, codage, registre du paquet ; pousse les octets dans l'anneau sortant de la connexion |
| après le pas | fil réseau | envoie les datagrammes et les flux, mesure l'aller-retour |

Le pas qui n'envoie pas n'a aucun nœud `send` actif (plan nul). Un canal sans connexion n'en a aucun.

### 3.3.2 Une frame, côté client

| Moment | Qui | Ce qui se fait |
|--------|-----|----------------|
| entre deux pas | fil réseau | lit les datagrammes d'état et le flux fiable ; garde les octets codés dans l'anneau entrant de la piste ; met à jour `ClockSync` |
| nœud 1, étape (a′) | piste | applique les actions locales du joueur (prédiction) ; le `BoundaryHook` les copie, estampille entière, dans le tampon d'entrées sortant |
| nœud 1, étape (e) | piste | applique le lot reçu (`BatchOrigin::Replica`) : structure, valeurs des entités non prédites (interpolées, §3.26), comparaison des entités prédites au pas N (§3.25) |
| `TrackHook` | piste | si une comparaison dépasse son seuil, demande une rafale depuis N (P1), par îlot pour les corps (P5) |
| publication | piste | inchangée, plus le décalage de correction à résorber (P1 §3.15) |
| après le pas | fil réseau | envoie le datagramme d'entrées (6 dernières actions et acquittement d'état) à la cadence d'envoi |

### 3.3.3 Hôte apparié et bouclage

Le rôle `host` garde la paire de P1 : une piste `authority` et le miroir du joueur qui héberge, liés
sans transport. Les autres joueurs se connectent à l'autorité par le transport ouvert. Le rôle
`local_pair` des tests peut passer par le **bouclage mémoire** (`net.loopback.serialize = true`) : le
miroir devient une piste `predicting` reliée par la même sérialisation que le réseau et par le
simulateur de conditions (étude `002-…` §8.1 : « il passe donc par la même sérialisation ») ; le solo
devient ainsi un banc du réseau.

### 3.3.4 Petite et très grosse machine (DEC-105, DEC-141)

| Ressource | Petite machine (téléphone, deux cœurs) | Grosse machine (serveur à beaucoup de cœurs, plusieurs nœuds mémoire) | Règle |
|-----------|----------------------------------------|---------------------------------------------------------------------|-------|
| fils réseau | un, `current_thread` | `net.io.threads` : `auto` = 1 fil par tranche de `net.io.connections_per_thread` connexions, au plus la moitié des cœurs lus | un fil à un seul exécuteur coûte 71 % de CPU en moins que plusieurs (quinn, ticket 1433, 2022-10-26, étude `009-…` §16.8) ; la tranche se mesure (`prep-reseau-quic-datagrammes`) |
| écrivains | client : aucun écrivain d'état (seulement les entrées) | une tâche par connexion, sur tous les workers de l'ordonnanceur, domaine de cache d'abord | D2 |
| quantification | quelques magasins | un nœud par magasin, découpé en lots de blocs | P1 |
| mémoire de connexion | une connexion | 43 Kio par connexion quinn aux réglages par défaut, 676 Kio à 4 096 flux (banc TON, étude `009-…` §16.8) : `net.quic.max_streams` bas | lu au banc |
| plusieurs canaux par processus | sans objet | N pistes `authority` en parallèle ; la contention se mesure avec N canaux à la fois (Riot : 1,5 ms seul, 5,7 ms à 168 instances, étude `007-…` §2.1) | `bench/serveurs-simulation` |

### 3.3.5 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS et iPadOS | PlayStation | Web | Chemin de repli | État |
|-------------------|-----------------|------------------|----------------------|-------------|-----|-----------------|------|
| datagrammes QUIC (RFC 9221) | quinn sur sockets UDP ; Xbox : sockets de la console | quinn ; Linux : envoi groupé de `quinn-udp` | quinn ; option `fast-apple-datapath` **éteinte** (interfaces privées d'Apple, étude `009-…` §16.8) | sockets de la console | WebTransport du navigateur (`datagrams`) | WebSocket sur TCP (tout en fiable) | mesuré ici (macOS) ; conçu sans être mesuré ailleurs ; consoles sous accord |
| flux fiable | flux QUIC | flux QUIC | flux QUIC | flux QUIC | flux WebTransport | WebSocket | idem |
| serveur WebTransport | `wtransport` | `wtransport` | `wtransport` | sans objet (client) | sans objet (jamais hôte, T-NON-66) | WebSocket | idem |
| découverte locale (mDNS, RFC 6762) | `mdns-sd` | `mdns-sd` ; Android : demande d'accès au réseau local | `mdns-sd` ; iOS : autorisation « réseau local » du système | adaptateur sous accord | absente | adresse ou code de partie | conçu ; iOS et Android à vérifier par lot |
| horloge monotone pour l'aller-retour | horloge de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | idem | idem | idem | `performance.now()` | — | P1 |
| certificat épinglé | vérificateur à nous (empreinte SHA-256) | idem | idem | idem | `serverCertificateHashes` du navigateur (ECDSA P-256, 14 jours) | certificat d'autorité pour WebSocket | conçu |

Une fonction que la plateforme n'a pas est bloquée et visible : `net.transport_unavailable` nomme ce
qui manque (DEC-142).

### 3.3.6 Une partie, de bout en bout (exemple de la règle, pas une mesure)

Un serveur dédié tient un canal à 120 pas par seconde et 60 envois. Une joueuse le rejoint depuis un
portable, à 60 ms d'aller-retour.

| # | Où | Ce qui se passe |
|---|----|-----------------|
| 1 | service (Trillion3D Server) | il la place dans le canal et lui remet un jeton (empreinte du certificat, canal, expiration) |
| 2 | client, fil réseau | ouvre QUIC vers l'adresse du jeton ; le serveur répond par un Retry ; la poignée finit au second aller |
| 3 | serveur, fil réseau | salut : versions communes, table des types égale ; jeton ouvert, valide |
| 4 | serveur, jeu | l'événement `net.admission_requested` part ; un système du jeu accepte au pas suivant |
| 5 | serveur | accueil : pas courant 81 240, cadence 120, réglages `simulation` imposés, cellules accordées (neuf autour du point de départ) |
| 6 | client | charge les neuf cellules par lots `BatchOrigin::Cell` ; confirme chacune dans son datagramme d'entrées |
| 7 | serveur | photo d'arrivée de la portée sur un flux `BigState`, proches d'abord : 2 300 entités, environ 180 Kio (ordre de grandeur), 250 ms |
| 8 | serveur | `play.player.add` au pas 81 300 ; liaison connexion → joueur 7 |
| 9 | client | sa piste naît `predicting`, portée `marked` ; son personnage porte `Predicted` ; avance cible : ⌈30 ms ÷ 8,33 ms⌉ + 2 = 6 pas, plus la marge de gigue |
| 10 | en jeu | chaque pas, ses actions s'appliquent tout de suite chez elle et partent au serveur six par six ; chaque envoi du serveur lui apporte les écarts de sa portée et l'écart de sa réserve |
| 11 | correction | une caisse qu'elle pousse diffère de 3 cm au pas N : rejeu de l'îlot de la caisse (P5), sur 6 pas ; le décalage affiché se résorbe en `frame.late.blend_ticks` |
| 12 | coupure | son Wi-Fi tombe 20 s : la connexion expire (`idle_timeout_s`), son état passe en reprise ; elle revient avec le même jeton, retrouve son numéro de joueur et son état ; le jeu lui refait un corps |
| 13 | sortie | `net.connection.close` par son client : fermeture gracieuse, `play.player.remove` daté, raison `client_left` |

### 3.3.7 Suspension, arrière-plan, petites batteries

Un téléphone suspend une application en arrière-plan (iOS, Android) : le fil réseau s'arrête avec
elle. Au retour, la connexion QUIC peut avoir expiré : la reprise (§3.8) la rétablit si le retour
tombe dans `net.resume.window_s`. Un client en arrière-plan qui tourne encore suit
`frame.background.sim` de P1 et réduit sa cadence d'envoi d'entrées à celle des acquittements
(`net.ack.max_interval_ms`). Sur batterie, rien ne change au protocole : le coût du client est la
réception, le décodage et l'application, bornés par le budget de la frontière de P1.

### 3.3.8 Ce qui se passe sans transport

| Cas | Pistes | Réseau |
|-----|--------|--------|
| jeu solo sans module `net` | une `authority` | rien (DEC-101) |
| jeu solo avec `net`, partie hors ligne | une `authority` | aucun fil, aucune écoute ; `net.status` le dit |
| `local_pair` (test) | `authority` et `mirror` | aucun, ou bouclage sérialisé (`net.loopback.serialize`) |
| `host` | paire, plus écoute | transport ouvert aux autres |
| `join`, `scripted_player` | une `predicting` | une connexion |
| `server` | une `authority` par canal | écoute, connexions, plan de contrôle facultatif |

### 3.4 L'interface de transport et ses réalisations (DEC-355 Q-11, T-WEB-18)

**Ce que l'interface promet.** Un transport donne, pour chaque pair : un **envoi de datagramme** non
fiable et non ordonné, borné par une taille lue à l'exécution ; un **flux fiable ordonné** par sens
pour la structure et les appels fiables ; des **flux à part** pour les gros états ; l'**aller-retour**
du transport quand il le connaît ; l'**adresse** et l'**empreinte** du certificat du pair. Rien de plus :
ni pertinence, ni codage, ni horloge de jeu.

```rust
// t3dd_net — esquisse
pub trait NetTransport: Send {
    fn kind(&self) -> TransportKind;                      // Loopback, Quic, WebTransport, WebSocket
    fn max_datagram_bytes(&self, peer: PeerId) -> Option<u16>;   // None: no datagram (WebSocket)
    fn send_datagram(&mut self, peer: PeerId, bytes: PacketBuf) -> Result<(), SendRefused>;
    fn send_reliable(&mut self, peer: PeerId, lane: ReliableLane, bytes: PacketBuf) -> Result<(), SendRefused>;
    fn poll(&mut self, out: &mut TransportEvents);        // called by the net thread only
    fn transport_rtt(&self, peer: PeerId) -> Option<Duration>;
    fn close(&mut self, peer: PeerId, reason: CloseReason);
}
pub enum ReliableLane { Structure, Calls, BigState(u16), Voice }
```

| Réalisation | Crate | Plateformes | Datagrammes | Rôles admis | Remarque |
|-------------|-------|-------------|:---:|-------------|----------|
| bouclage mémoire | `t3dd_net` | toutes | oui (simulés) | tous, dans un processus | même sérialisation que le réseau ; sans chiffrement : rien ne quitte le processus |
| QUIC natif | `t3dd_net_quic` | natives | oui (RFC 9221) | `host`, `join`, `server`, `scripted_player` | transport principal |
| WebTransport | `t3dd_net_quic` (serveur), `t3dd_net_browser` (client) | serveur natif ; client navigateur ou natif | oui | serveur : `host`, `server` ; client : `join` | même port UDP que QUIC natif, ALPN distinct |
| WebSocket | `t3dd_net_websocket` (serveur et client natifs), `t3dd_net_browser` | toutes | **non** : tout part en fiable | serveur : `host`, `server` ; client : `join` | repli quand l'UDP est filtré ; les valeurs y passent en « dernier état » sur le flux, l'ancien est jeté avant l'envoi |

**Le simulateur de conditions** est un décorateur de toute réalisation (étude `004-…` §7.4) :
latence, gigue, perte, duplication, réordonnancement, débit, **file du goulot** (taille en ms) et
**marquage CE** au-delà d'un seuil d'attente (classique ou L4S, §3.5.1), à **graine fixe**, par connexion ou pour
toutes, profils nommés en réglages (`net.conditions.profiles`). Il tourne sur le fil réseau ; en
bouclage, il rend la prédiction testable en CI sans réseau.

**Le navigateur est toujours client** (T-NON-66) : `net.host.open` sur `t3dd_net_browser` rend
`net.host_in_browser`.

**Multipath (RFC 10069, 2026-11-07).** Non pris : quinn ne l'a pas, `noq` 1.7.0 oui (étude `009-…`
§16.2) ; l'interface n'empêche pas une réalisation `noq` plus tard, au banc `prep-reseau-multipath`.

### 3.5 QUIC, chiffrement et validation d'adresse

**Ce que QUIC donne et que ce design ne réécrit pas.**

| Besoin | Ce que fait QUIC | Source |
|--------|------------------|--------|
| aucun paquet en clair accepté (EX-44, CL-28) | chaque paquet porte une protection AEAD ; un paquet qui ne se déchiffre pas est jeté | RFC 9001 §5 |
| rejeu refusé (EX-44) | un numéro de paquet déjà traité est jeté | RFC 9000 §12.3 |
| aucune amplification avant validation (EX-13, EX-29) | un serveur n'envoie pas plus de trois fois ce qu'il a reçu d'une adresse non validée | RFC 9000 §8.1 |
| poignée sans état (EX-13) | paquet Retry avec jeton lié à l'adresse : le serveur ne garde rien avant le retour du jeton | RFC 9000 §8.1.2 |
| changement d'adresse ou de port (EX-29) | migration de connexion, validation du nouveau chemin | RFC 9000 §9 |
| surcoût par paquet compté (EX-44) | en-tête court, identifiant de connexion, numéro de paquet, étiquette de 16 octets | RFC 9001 ; valeur exacte lue à l'exécution (`max_datagram_size`), mesurée par `prep-reseau-quic-datagrammes` |

**Retry par défaut.** Sur l'hôte `Server`, `net.quic.retry` vaut `always` : la poignée est sans état
(DEC-355 Q-24 : « sans état pour l'UDP ; QUIC et WebTransport gardent la leur ; aucun défi
applicatif »). Sur un hôte joueur (`host`), `under_load` : Retry dès que les poignées en cours
dépassent `net.quic.handshakes_before_retry`.

**Certificats.** Aucune racine d'autorité publique n'est chargée en natif : le client vérifie
l'**empreinte SHA-256** du certificat du serveur, reçue par un canal sûr (le jeton de connexion émis par
Trillion3D Server, ou le code de partie du réseau local). Ce vérificateur à nous évite
`rustls-platform-verifier`, qui tire `webpki-root-certs` sous CDLA (étude `009-…` §16.10). Le
certificat d'un hôte est engendré au lancement (ECDSA P-256, durée `net.cert.lifetime_days`, 14 au
plus pour qu'un navigateur l'accepte, étude `009-…` §16.2). Un serveur de production reçoit le sien de
Trillion3D Server. Le repli WebSocket d'un navigateur exige un certificat reconnu par le navigateur
(une page sûre bloque les requêtes non sûres autres que les médias, MDN « Mixed content », 2026-08-15) :
il est fourni par le déploiement, jamais par le moteur.

**Le fournisseur de chiffrement** est `ring`, admis dans le seul module réseau (DEC-360) : le pont rustls
de quinn et `wtransport` exigent `ring` ou `aws-lc-rs` (options lues le 2026-12-18 : `quinn-proto`
n'a son module rustls que sous `rustls-ring` ou `rustls-aws-lc-rs` ; `wtransport` appelle ce module) ;
`rustls-graviola`, retenu pour le HTTPS du chargement (DEC-336), déclare `quic: None` pour ses trois
suites (`src/suites.rs` 0.4.6). `ring` (Apache-2.0 AND ISC) est pris par les crates du module `net`
seulement (`t3dd_net_quic`, `t3dd_net_websocket`, et `t3dd_server` pour le plan de contrôle), sur les
cibles natives ; `aws-lc-rs` et `aws-lc-sys` sont refusés partout (`deny.toml`, §10 de la partie 016).

**Correctifs obligatoires.** `quinn-proto` ≥ 0.11.18 (RUSTSEC-2026-0340, -0342, -0343, étude `009-…`
§16.9), écrit dans `deny.toml` ; `datagram_receive_buffer_size` posé explicitement
(`net.quic.datagram_receive_bytes`), jamais laissé au défaut.

### 3.5.1 Le contrôle de congestion : peu de file d'attente, donc peu de latence

**Le problème.** `quinn-proto` 0.11.19 prend **Cubic** par défaut (`TransportConfig::default`, fichier
`config/transport.rs` du dépôt `quinn-rs/quinn`, lu le 2026-12-19). Cubic attend une **perte** pour
ralentir : il remplit d'abord la file d'attente du goulot (box, réseau mobile). Chaque datagramme
d'entrées et d'état attend alors derrière cette file : la latence du jeu monte de dizaines à centaines
de millisecondes dès qu'un gros état part, ou qu'un autre appareil télécharge. Les datagrammes du jeu
sont comptés dans la même fenêtre de congestion que les flux.

**Le choix : BBR version 3, écrit à nous sur l'interface publique de quinn.** BBR mesure le débit du
goulot et l'aller-retour minimal, et garde en vol à peu près leur produit : la file reste courte
(<https://www.ietf.org/archive/id/draft-ietf-ccwg-bbr-07.html>, brouillon IETF du 2026-11-02, statut
« Experimental », lu le 2026-12-19). Il traite à part les échantillons **limités par l'application**
(son § 5.5.4) : c'est le cas d'un jeu qui envoie 60 datagrammes par seconde. quinn offre `Bbr`, mais
marqué « Experimental! Use at your own risk » dans son source (`congestion/bbr/mod.rs`, lu le
2026-12-19), et il suit une version plus ancienne de l'algorithme. Nous écrivons donc
`t3dd_net_quic::congestion::Bbr3` d'après le brouillon -07, par les traits publics `Controller` et
`ControllerFactory` de `quinn-proto`, posé par `TransportConfig::congestion_controller_factory`. Aucun
`unsafe`, aucune branche de quinn.

**La lecture d'ECN** (notification explicite de congestion). quinn marque déjà ses paquets ECT(0),
vérifie les compteurs ECN des acquittements, coupe ECN si le pair ne les rend pas, et passe une marque CE
au contrôleur comme un événement de congestion sans octet perdu (`connection/mod.rs`, lu le 2026-12-19).
Le brouillon de BBR (§ 3.7) laisse la réponse à ECN au choix. La nôtre, `net.quic.ecn_response` :
`classic` (défaut) réduit la borne haute du volume en vol comme pour une perte, une fois par aller-retour
(RFC 3168) ; `ignore` n'y répond pas, pour un banc. Un réseau qui marque CE prévient donc **avant** de
jeter un paquet : moins de pertes, moins de retransmissions de structure.

**L4S** (RFC 9330 : faible latence, faible perte, débit qui s'adapte). Une file L4S marque CE très tôt,
dès une milliseconde d'attente, et attend une réponse **proportionnelle** au taux de marques (RFC 9331).
Deux pièces manquent : (1) quinn n'envoie que ECT(0) (`EcnCodepoint::Ect0` en dur dans
`connection/mod.rs`) ; L4S exige ECT(1) ; (2) une réponse proportionnelle, celle de Prague
(`draft-briscoe-iccrg-prague-congestion-control-04`, 2025-01-25). Ce design écrit la réponse
proportionnelle dans `Bbr3` (mode `l4s`) et **demande** à quinn un choix du code ECN par le contrôleur, par
une contribution au projet (MIT OU Apache-2.0). Tant que quinn ne l'a pas publiée, `net.quic.l4s = on`
est **bloqué et visible** : `net.status` rend `l4s: blocked {reason: "transport_sends_ect0_only"}` ; rien
ne casse, la connexion reste en `classic`.

**Rien en dur, tout se lit.** Le contrôleur est un réglage (`net.quic.congestion` : `bbr3`, `cubic`,
`new_reno`), par rôle. `net.connection.get` rend en plus : contrôleur, fenêtre de congestion, débit du
goulot estimé, aller-retour minimal, marques CE reçues, état ECN (`validated`, `disabled`), mode L4S.

**Le banc qui tranche le défaut** : `prep-reseau-congestion` (partie 016, §12), sous réseau chargé. Le
défaut posé est `bbr3` ; si le banc le montre moins bon que Cubic sur ses critères, le défaut repasse à
`cubic` et le rapport le dit.

**Brevets** (DEC-332). Aucune déclaration de brevet relevée pour BBR ni Prague par la recherche du
2026-12-19 ; les pages de déclaration de l'IETF (`datatracker.ietf.org/ipr/`) ont refusé la lecture
automatique ce jour-là : le lot `reseau-congestion` les relit avant d'écrire le code. Une déclaration
d'Ericsson du 2026-09 (numéro 7597) touche la gestion statique du débit de L4S (`draft-deschepper-tsvwg-srm`),
que ce design n'emploie pas.

| L'app de référence fait | Nous faisons | Gain attendu | Banc |
|---|---|---|---|
| elle borne chaque connexion par un budget fixe d'octets par seconde (100 000 lus dans sa configuration, spec `001`, flux d'envoi point 7 et table des réglages) ; ce budget ne lit pas la file du goulot | BBR version 3 sur QUIC, ECN lu, L4S prêt | latence du jeu stable quand le goulot est chargé | `prep-reseau-congestion` |

### 3.6 L'admission d'un joueur (EX-30, Q-24)

L'admission est une suite d'**étapes ordonnées** (`AdmissionStep`). Chaque étape n'accepte que le
message attendu ; un refus porte un **code stable** et une raison lisible, envoyés au client avant la
fermeture ; chaque étape émet `net.admission_step {connection, step, outcome}`.

| Étape | Ce qui se passe | Refus possibles |
|-------|-----------------|-----------------|
| 1. transport | poignée QUIC (avec Retry), WebTransport ou WebSocket ; le serveur ne garde rien de la session de jeu avant la fin | `net.transport_unavailable` |
| 2. salut | le client envoie la plage de versions de protocole qu'il parle, l'empreinte de sa table des types (`WireTypeTable`), les modules actifs ; le serveur choisit la version la plus haute commune | `net.version_mismatch`, `net.type_table_mismatch` (avec les types qui diffèrent) |
| 3. jeton | le client présente son jeton (`ConnectToken`) : le serveur l'ouvre et vérifie expiration, canal, empreinte de certificat et identité du joueur ; au réseau local sans jeton, le code de partie en tient lieu | `net.token_invalid`, `net.token_expired` |
| 4. acceptation par le jeu | la commande `net.admission.decide` (ou un système du jeu par son événement `net.admission_requested`) accepte ou refuse, **sans délai imposé** : la réponse peut venir plus tard, dans `net.connection.admission_timeout_s` | `net.admission_refused {reason}` (la raison du jeu, marquée non fiable) |
| 5. accueil | le serveur envoie le pas courant, la cadence, la version des réglages `simulation` **imposés** (P1, `reglages.md` §3.17), la scène, les cellules accordées, le numéro de joueur posé par le serveur ; toute valeur que le client pourrait imposer (nombre de joueurs locaux, options) est écrasée ou validée | `net.server_full` (canal saturé, DEC-304) |
| 6. photo | la photo complète de la portée, proches d'abord (DEC-358) | — |
| 7. entrée | le joueur est ajouté au monde par `play.player.add` au pas que le serveur date ; la liaison (connexion → joueur) est posée par la porte (`commandes.md` §3.16) | — |

**Le jeton de connexion** (format dans `t3dd_net_wire`, émis par Trillion3D Server, vérifié ici) :

| Partie | Champs | Protection |
|--------|--------|------------|
| publique | version du format, expiration (UTC, secondes), canal visé, empreinte du certificat à épingler, adresses du serveur (1 à `TOKEN_ADDRESSES_MAX`) | lue avant tout travail coûteux |
| privée | identité du joueur (opaque, 128 bits), droits (`player`, `spectator`, `admin`), secret de reprise, nonce | scellée par AEAD avec une clé partagée entre le service et les serveurs ; jamais en clair sur le disque du serveur, ni dans un réglage versionné, ni dans un journal (étude `004-…` §7.5) |

Le jeton suit l'idée publique de netcode (jeton émis hors bande, partie privée scellée, expiration ;
`STANDARD.md` du dépôt `mas-bandwidth/netcode`, étude `004-…` §7.5) ; la mise en page est la nôtre et
versionnée, puisque les copies de la norme se contredisent (étude `007-…` §2.6). Le scellement passe
par un trait (`TokenOpener`) que réalise `ring` (AEAD de `ring::aead`, DEC-360). Desktop vérifie ;
la clé de signature n'est jamais dans Desktop (DEC-137).

**Aucun défi applicatif** (DEC-355 Q-24, NET-F18) : QUIC et le jeton suffisent.

### 3.7 Délais, fermeture, raisons (EX-31)

| Délai | Réglage | Défaut et provenance |
|-------|---------|----------------------|
| avant la fin de l'admission | `net.connection.admission_timeout_s` | 60 s ; valeur lue chez Unreal (spec flux 7 point 12) comme ordre de grandeur, à mesurer : couvre l'acceptation asynchrone et la photo |
| connexion établie, silence | `net.connection.idle_timeout_s` | 10 s ; règle : 10 fois le plus long intervalle d'acquittement admis (`net.ack.max_interval_ms`, 1 s), à mesurer |
| fermeture gracieuse | `net.connection.closing_timeout_s` | 2 s ; spec flux 7 point 13, à mesurer |
| accusé au plus tard | `net.ack.max_interval_ms` | 200 ms ; spec flux 7 point 12 ; s'il n'y a pas d'entrée à porter, un datagramme d'acquittement seul part |

**Fermeture gracieuse.** La connexion livre le fiable en attente et refuse les nouveaux appels pendant
`closing_timeout_s`, puis envoie sa raison (`CloseReason` : code stable et texte) et se nettoie : le
joueur est retiré du monde par `play.player.remove` au pas daté, ou passe en reprise (§3.8). La raison
est lue par `net.connection.get` jusqu'à la fin de la reprise et par l'événement
`net.connection_closed {reason}`.

**Raisons de fermeture** : `client_left`, `kicked` (commande), `timeout`, `version`, `token`,
`admission`, `call_quota`, `late_quota`, `server_full`, `channel_closed`, `moved` (passage vers un autre
canal), `transport`.

### 3.8 Reprise d'un joueur (DEC-302 (4), DEC-355 Q-25, EX-43)

| Point | Choix |
|-------|-------|
| durée | `net.resume.window_s` = 300 s (DEC-355), réglable |
| places | `net.resume.slots` = 16 (DEC-355) ; une place de plus prend celle de la reprise la plus ancienne, comptée |
| identité | celle du jeton (identité du joueur et **secret de reprise**) ; au réseau local, le secret remis à l'admission ; **jamais l'adresse** (NET-F24) |
| ce qui revient | l'état du joueur : ses entités qui portent un composant d'un type listé par `net.resume.kept_types` (par défaut, les types que le jeu déclare `saved` sur l'entité de joueur, DEC-352) ; son numéro de joueur dans le monde |
| ce qui ne revient pas | le corps et sa position (DEC-355 : « l'état revient, pas le corps ») : le corps est détruit à la sortie, le jeu en refait un |
| où l'état attend | les entités gardées restent dans le monde, sans connexion, marquées « en attente de reprise » (`net.resume.list`) ; elles restent répliquées aux autres selon les filtres du jeu |
| fin | à l'expiration, `play.player.remove` au pas daté ; événement `net.resume_expired` |

**Quand le serveur lui-même tombe**, la reprise passe par la photo périodique et les places réservées
(DEC-304 (4), partie 015).

### 3.8.1 Jouer à deux sans serveur externe (DEC-168)

| Cas | Comment | Ce qui manque sans Trillion3D Server |
|-----|---------|--------------------------------------|
| réseau local, découverte | l'hôte annonce sa partie par mDNS et DNS-SD (RFC 6762, RFC 6763 ; port 5353 fixé par la norme) avec `mdns-sd` 0.23.1 ; `net.discovery.list` montre les parties ; une réponse ne porte que le nom (non fiable), le nombre de joueurs, la version, le port et l'empreinte du certificat | rien |
| réseau local ou internet, par adresse | `net.connection.open {address}` ; l'empreinte est donnée par le code de partie | rien si un port est ouvert chez l'hôte |
| internet derrière deux NAT | relais et signalisation de Trillion3D Server (étude `005-…` §10) | le relais : sans lui, la connexion échoue avec `net.transport_unavailable` et la raison |

**Code de partie** : `JoinCode`, 10 caractères d'un alphabet sans signes ambigus, qui portent une
part de l'empreinte du certificat et un sel ; l'empreinte complète arrive dans la réponse de découverte
ou par le relais, et se compare à la part du code. La découverte ne répond jamais plus gros que la
question reçue n'est long (EX-13) : la réponse tient dans une taille fixe.

### 3.9 Sécurité : le client est un adversaire (étude `004-…` §7.8)

| Sujet | Règle | Où |
|-------|-------|-----|
| une entrée est une demande | une action passe la porte de P1 : schéma, bornes, droits, quota ; le joueur est posé par la porte, jamais par le client | `commandes.md` §3.16 |
| écriture hors autorité | refusée à l'arrivée par le monde (`ecs.authority.check`) et par la capacité déclarée de l'appel | P1, §3.15 |
| appel refusé | compté et refusé, jamais une fermeture (DEC-302 (3), NET-F20) ; expulsion au-delà de `net.call.quota.kick_after` refus en `net.call.quota.window_s` | §3.15 |
| quotas d'appels (EX-34) | par connexion et par appel : `net.call.quota.per_step`, `net.call.quota.per_window`, `net.call.quota.cost_us_per_window` ; allumés par défaut sur l'hôte `Server` et en `host`, éteints en `local_pair` | réglages |
| quota d'entrées par pas | celui de P1 (`command.play.max_per_tick`) | P1 |
| horloge trafiquée | le serveur consomme au plus une action par pas visé et par (joueur, source) ; un client qui avance trop vite voit ses actions refusées `play.too_early` (P1), comptées ; la dilatation est bornée | §3.23 |
| coupure volontaire | fenêtre de retour du client bornée (`ecs.rollback.window_ticks`) ; fenêtre de compensation du serveur bornée (`net.lagcomp.window_ms`) ; au-delà, l'état du serveur s'impose (OPODIS 2025, étude `009-…` §16.9) | §3.25, §3.28 |
| ce qu'on ne doit pas voir | filtre de cellule ; option du projet « cacher l'invisible » (DEC-304 (3)), vivante par cellule avec avance plus grande que le ping ; un événement émis pendant qu'un objet est caché est gardé et rejoué à sa réapparition (Riot, 2020-04-14, étude `007-…` §2.7) | §3.12 |
| texte venu du réseau | noms de joueurs, raisons du jeu, noms de partie : marqués `untrusted` dans toute réponse (T-PIL-5) | §9 de la tête |
| données sensibles | regard et mains : jamais répliqués sans accord (T-XR-6) ; un type marqué sensible est refusé à l'inscription comme `replicated` tant que `net.sensitive.consent` est faux | §3.10 |
| saturation | Retry, limite d'amplification, plafonds de connexions par adresse (`net.limits.handshakes_per_address`) et au total (`net.limits.connections_max`) ; coût faible avant coût élevé : la partie publique du jeton est lue avant l'ouverture AEAD | §3.5, §3.6 |
| décodeurs | chaque décodeur du fil est une fonction pure, bornée, sans panique, avec sa cible de fuzz | §3.21 |
| secrets | clé du jeton par le coffre du système ou une variable d'environnement nommée par réglage ; jamais journalisée | §3.6 |

**Codes et compteurs** lus par `net.connection.get` : appels refusés par raison, entrées en retard,
entrées trop tôt, doublons, paquets non déchiffrables (compte de quinn), quotas atteints.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| lire et écrire les sockets ; QUIC, TLS, WebTransport | fil réseau (`tokio` `current_thread`, un exécuteur par fil) | en continu | aucune avec la frame : anneaux `SpscRing` par connexion, un producteur et un consommateur |
| décoder un datagramme d'entrées ; appeler la porte | fil réseau | à l'arrivée | la porte de P1 (hors de la frame, `commandes.md` §3.16) ; la table des actions datées de la piste |
| poser un acquittement d'état | fil réseau | à l'arrivée | anneau d'acquittements de la connexion |
| vider les acquittements | nœud exclusif « acquis » de la phase `send` | aux pas qui envoient | entrée possédée |
| quantifier par palier | un nœud parallèle par magasin répliqué | aux pas qui envoient, si la version du type a bougé | lecture de sa part du stockage (`StorageShare`) ; écriture dans sa colonne quantifiée seule |
| ranger les changements par cellule | même nœud | idem | un seau par (magasin, cellule), écrit par son seul nœud |
| écrire pour une connexion | une tâche par connexion, parallèle | aux pas qui envoient | lecture des colonnes quantifiées et des seaux (en lecture partagée après les nœuds de quantification) ; écriture dans l'état de sa seule connexion |
| appliquer un lot reçu | nœud 1 du client, étape (e) | à chaque pas qui a un lot | exclusif ; sous le budget de la frontière |
| décider une correction | `TrackHook` du client | avant le lot suivant | P1 |
| canaux, cycle de vie, photo | lot de service de chaque piste ; tâche de fond pour l'écriture | rares | P1 |

**Pourquoi le fil réseau n'est pas un worker.** `quinn` exige un exécuteur asynchrone (`tokio` par
défaut) ; le moteur interdit l'asynchrone dans le cœur et le blocage d'un worker (étude `004-…` §7.2).
Un fil à lui, relié par anneaux, isole l'exécuteur ; un réveil passe par le réveilleur de la boucle
(P1), sans attente.

**Points de synchronisation, et pourquoi.** Le nœud « acquis » (exclusif) : la table d'acquis d'une
connexion est lue par son écrivain dans le même pas. L'application au nœud 1 du client : l'état reçu
écrit le monde, qui ne peut l'être qu'en exclusif hors des systèmes. Aucun autre.

**Ce que coûte chaque passage** (seuils proposés, machine de mesure, à mesurer) :

| Passage | Ce qu'il fait | Seuil proposé | Banc |
|---------|---------------|---------------|------|
| pas sans envoi | aucun nœud `send` planifié | 0 | `bench/scene-immobile-cpu` (P1) avec `net` |
| envoi sans changement | lecture de la version de chaque type répliqué ; acquis vidés | ≤ 2 µs par canal, plus ≤ 100 ns par connexion | `bench/reseau-serveur` |
| quantification | une ligne changée, trois paliers en usage | ≤ 60 ns par ligne | `prep-reseau-fidelite-distance` |
| écrivain | une entité écrite (masque, résidus codés) | ≤ 1 µs | `prep-reseau-ecrivains` |
| décodage d'un datagramme d'entrées | six actions | ≤ 3 µs sur le fil réseau | `prep-reseau-quic-datagrammes` |
| application chez le client | une entité reçue | ≤ 2 µs au nœud 1 | `bench/reseau-serveur` (côté client) |
| comparaison au pas N | une entité prédite | ≤ 200 ns | `prep-reseau-copies-distantes` |

**Coûts visés** (cibles, à mesurer par `prep-reseau-ecrivains` et `bench/reseau-serveur`) : pas sans
envoi : 0 ; envoi sans changement : une lecture de version par type répliqué et une lecture par
connexion ; écrivain : ≤ 1 µs par entité écrite (quantifiée déjà) plus ≤ 50 ns par entité pertinente
sans changement ; application client : ≤ 2 µs par entité reçue.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin d'une frame ? |
|--------|------------|--------------|-----------------------------|
| colonnes quantifiées par palier | `FrameBuffer` par magasin et par palier en usage, une ligne par ligne du magasin | magasin | réservées quand un palier entre en usage (lot de service) ; aucune allocation au pas |
| historique des valeurs quantifiées envoyées (références) | anneau par magasin et par palier, `net.baseline.history_sends` envois | magasin | une écriture par ligne changée et par envoi |
| seaux de changements par cellule | `FrameBuffer` par nœud de quantification, vidés à chaque envoi | pas | capacité gardée |
| état d'une connexion : acquis par entité (deux envois acquittés), priorité accumulée, palier | tables denses par (connexion, entité pertinente), indexées par l'index réseau ; 8 + 4 + 1 octets | connexion | grandit au lot de service quand la portée grandit |
| registre par paquet : ce qui est parti, pour le bonus de perte | anneau de `net.ack.window_packets` paquets par connexion | connexion | sans allocation |
| tampons de paquets | réserve de tampons de `net.packet.payload_bytes`, prêtés au fil réseau et rendus | processus | sans allocation |
| anneaux fil réseau ↔ boucle | `SpscRing` par connexion et par sens, capacité réglée | connexion | sans allocation |
| réserve d'entrées | la table des actions datées de P1 | piste | P1 |
| références en attente | table par `NetIdentity` attendue, capacité `net.reference.pending_max` | piste cliente | sans allocation |
| historique des copies distantes | trois états reçus par entité non prédite (interpolation) | piste cliente | anneau fixe |
| modèles de probabilités | tables statiques par type et par version de protocole | programme | lues seulement |

**Budget en régime établi** : 0 allocation du tas par paquet et par entité (C-2), en envoi comme en
réception, y compris quand une connexion arrive (sa réserve est prise au lot de service) ; 0 verrou ;
aucune entrée-sortie dans un pas.

**Ordre de grandeur** (exemple de la règle, pas une mesure) : 100 connexions × 5 000 entités
pertinentes × 13 octets = 6,5 Mo d'état de connexion ; 50 000 entités répliquées × 3 paliers ×
24 octets de valeur quantifiée × 32 envois d'historique = 115 Mo au plus si toutes changeaient à chaque
envoi ; l'historique ne garde que les lignes changées, la borne est `net.baseline.max_bytes`.
Au-delà, la plus ancienne référence tombe et le destinataire reçoit un état complet de l'entité
(P1 §3.13).
