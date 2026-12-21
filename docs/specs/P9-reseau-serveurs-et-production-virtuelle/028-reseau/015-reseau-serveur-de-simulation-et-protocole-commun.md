# réseau — 3.29 à 3.37 : serveur de simulation, canaux, cycle de vie, saturation, passage en deux temps, photo périodique, spectateurs, protocole commun
Index : [réseau](010-reseau-sommaire-et-validation.md)

Le brief `002-chantier-serveurs.md` et DEC-137 fixent le cadre : le serveur de simulation est le
même code de jeu que le solo, sans fenêtre, extractible et déployable ; les services en ligne vivent
dans Trillion3D Server ; Desktop écrit le protocole commun et ses interfaces. DEC-304 tranche quatre
questions (zones fixes, saturation, cacher l'invisible, reprise par photo). DEC-360 tranche les deux
autres questions de l'étude `008-…` §8 : plan de contrôle en gRPC, paquets de jeu à notre format ;
orchestration par une interface de cycle de vie, avec une réalisation locale et une réalisation
Kubernetes.

### 3.29 Le programme serveur

| Point | Choix | Source |
|-------|-------|--------|
| même code | le jeu construit pour l'hôte `Server` (P1 `core.md` §3.12) : les modules qui nomment `server` dans leurs métadonnées, plus `net` et `server` ; aucun module de fenêtre, d'entrées, de carte graphique, de rendu, de son, d'interface, d'effets ni de caméra | DEC-101, DEC-137, T-EFX-27, T-JEU-26 |
| contrôle | `dev.crate_graph.check` refuse dans le graphe d'un programme serveur un module qui ne nomme pas `server` (P1) ; ce design y ajoute `server_graph_has_no_presentation_module` | P1 |
| production | `project.bundle.run` avec une cible serveur (demande à `023-…`, partie 011 §2.6) ; Linux x86-64 et arm64 d'abord, binaire statique | brief des serveurs ; étude `004-…` §8.6 |
| lancement | rôle `server`, profil `Headless` (P1) ; `--set` pour les réglages ; journal sans fenêtre ; arrêt propre sur signal (`core.shutdown` et délai de grâce `server.shutdown_grace_s`) | P1 ; étude `004-…` §8.4 |
| pilotage | module `link` (hôte `server`, P1) : tout se commande sans fenêtre (PIL-5) | P1 `commandes.md` §3.16 |
| trois tailles | dans le jeu (rôle `host`), test local (programme serveur et N clients), production : même programme, seule la configuration change ; aucun « si on est en test » | brief des serveurs |

### 3.29.1 Les trois tailles d'un même serveur, en détail

| Taille | Ce qui tourne | Comment on le lance | Ce qui change |
|--------|---------------|---------------------|---------------|
| dans le jeu | une paire (autorité et miroir du joueur qui héberge) et l'écoute | `net.host.open` depuis le jeu | rien d'autre ; le relais si besoin |
| test local | le programme serveur et N clients sur la machine ; le plan de contrôle « en mémoire » | une commande (`engine.role` dans des processus enfants), ou le geste de l'éditeur (§9 de la tête) | des bots qui jouent par commandes (`scripted_player`, DEC-132) ; mauvais réseau simulé (`net.conditions.*`) ; enregistrement et rejeu d'une partie (§3.35) ; rechargement du code du serveur quand P7 le permet |
| production | les programmes serveur déployés, la réalisation distante de `ControlPlane` | le plan de contrôle de Trillion3D Server | la configuration seulement ; aucun « si on est en test » dans le code |

### 3.29.2 La sécurité du serveur, en un tableau

Le brief des serveurs demande : rien ne fait confiance au client, limites par commande, jetons de
connexion, protection contre la saturation. Chaque point a sa place dans ce design :

| Demande | Où |
|---------|-----|
| rien ne fait confiance au client | une action est une demande, passée par la porte de P1 ; l'autorité refuse le reste (§3.9, partie 012) |
| limites par commande | quotas de P1 par pas ; quotas d'appels allumés sur l'hôte `Server` (§3.9) |
| jetons de connexion et de transfert | vérifiés ici, émis par Trillion3D Server (§3.6, §3.33) |
| saturation | Retry, limite d'amplification, plafonds par adresse et au total, étapes bon marché d'abord (§3.5, §3.32.1) |
| triche par la vue du jeu | filtre de cellule ; option « cacher l'invisible » (§3.12, partie 013) |

### 3.30 Le canal de jeu

**Un canal est une piste `authority`** (P1 `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.4 et §3.15) : son monde, son horloge, ses
connexions. Plusieurs canaux tournent en parallèle dans un processus, sans rien de global (P1 :
`worlds_share_nothing` ; ici `two_channels_share_no_net_state`). Le fil réseau d'un processus sert
tous ses canaux ; chaque connexion appartient à un seul canal.

| Réglage | Sens | Défaut et provenance |
|---------|------|----------------------|
| `server.channel.max_players` | joueurs par canal | `auto` : le nombre que le budget du pas tient, mesuré au démarrage par une partie d'essai de bots (règle) ; borne écrite par le projet. Le design ne fixe pas un nombre (étude `007-…` §2.2) |
| `server.channels_per_process` | canaux au plus | `auto` : cœurs lus ÷ coût d'un canal mesuré (règle), à mesurer avec N canaux à la fois (contention de Riot, 3,8 fois, étude `007-…` §2.1) |
| `server.channel.idle_close_s` | fermeture d'un canal vide | 60 s ; règle : un canal vide garde ses ressources sinon (Nakama, étude `004-…` §8.3), à mesurer |
| `server.drain.grace_s` | attente avant de fermer un canal en vidange | 600 s ; règle : la durée d'une partie courte ; à régler par le projet |

**Coût d'un joueur, mesuré** : durée du pas par canal et par joueur, octets par joueur, entités
répliquées par destinataire, retard de pas, lus par `server.channel.get` et publiés par
`bench/serveurs-simulation` avec N canaux sur la machine (étude `007-…` §6).

### 3.30.1 Dimensionner sans supposer

Aucun chiffre public fiable de joueurs par cœur n'existe (étude `007-…` §2.10) ; deux hypothèses de
calcul diffèrent d'un facteur 3,3 (10 000 contre 33 000 cœurs pour un million de joueurs, étude
`007-…` §2.5) et aucune n'est une mesure. Ce design ne fixe donc **aucun nombre** : il fixe la règle
(`server.channel.max_players = auto`, `server.channels_per_process = auto`) et le banc qui la mesure,
avec N canaux à la fois sur la machine (Riot : 1,5 ms seul, 5,7 ms à 168 instances, étude `007-…`
§2.1), et un test de charge de canaux pleins à chaque version du moteur (Riot a perdu son budget en
2022 par une ligne, retrouvé par un test de 22 joueurs à chaque version, étude `007-…` §2.1).

### 3.30.2 Ce que le serveur publie par canal

Durée du pas (p50, p99, maximum), part de la phase `send`, joueurs, entités répliquées par
destinataire, octets par joueur et par seconde (montée, descente), actions en retard, corrections
demandées (aucune côté serveur, sauf compensation de latence), retard de pas, files d'admission,
photos écrites, passages réussis et échoués. Lus par `server.channel.get` et `server.status` ; envoyés
au plan de contrôle par `Metrics` ; publiés par `bench/serveurs-simulation` avec machine, commande et
commit.

### 3.31 Le cycle de vie (idée d'Agones, nos noms)

| État du programme | Sens | Passage |
|-------------------|------|---------|
| `starting` | chargement des modules et des scènes | → `ready` quand le premier canal peut accueillir |
| `ready` | libre, peut recevoir une partie | `server.ready.set` ou le plan de contrôle → `reserved` |
| `reserved` | une partie lui est promise, jusqu'à une échéance | → `busy` à l'arrivée du premier joueur ; → `ready` à l'échéance |
| `busy` | en partie | → `draining` sur ordre ou à la mise à jour |
| `draining` | n'accepte plus d'arrivées ; attend la fin des parties | → `stopping` |
| `stopping` | photo finale, fermeture gracieuse | fin du processus |

Agones fait vivre un serveur de jeu avec des états comparables (`Ready`, `Reserved`, `Allocated`,
`Shutdown`) et un petit SDK local (étude `007-…` §2.5, §2.6) : l'**idée** est reprise, pas les noms ni
l'API. Le plan de contrôle reçoit ces états par le protocole commun (§3.36) ; sans plan de contrôle
(test local, partie entre amis), le programme vit seul et les commandes `server.*` suffisent.

### 3.31.1 Le cycle de vie, sur un exemple (plan de contrôle distant)

| # | Programme serveur | Plan de contrôle (Trillion3D Server) |
|---|-------------------|--------------------------------------|
| 1 | démarre (`starting`), lit ses réglages, charge ses modules | — |
| 2 | s'enregistre : versions de protocole, modules, capacité mesurée (`auto`), région | l'inscrit dans l'annuaire |
| 3 | passe `ready` | le compte comme libre |
| 4 | — | l'appariement lui réserve une partie : ordre « réserver jusqu'à T » |
| 5 | passe `reserved`, crée le canal (`server.channel.create`), charge la scène | remet aux joueurs des jetons pour ce canal |
| 6 | premier joueur admis : `busy` ; entrée et sortie de chaque joueur rapportées | tient la présence |
| 7 | une mise à jour arrive : ordre « vider » | n'envoie plus personne |
| 8 | `draining` : finit les parties, au plus `server.drain.grace_s` | — |
| 9 | `stopping` : photo finale, fermeture gracieuse des connexions | retire le programme |

Sans plan de contrôle, les étapes 2, 4 et 7 sont des commandes `server.*` ; rien d'autre ne change.

### 3.32 Un canal qui sature (DEC-304 (2))

1. **Refuser d'abord les arrivées** : au-delà de `server.channel.max_players`, ou quand la durée du pas
   dépasse `server.channel.full_step_permille` du pas nominal pendant `server.channel.full_window_s`,
   l'admission refuse `net.server_full`, avec la raison ; le canal se dit plein au plan de contrôle.
2. **Ralentir le temps du canal seulement si le projet l'allume** (`server.channel.time_dilation`,
   éteint par défaut) : la piste baisse sa cadence de pas par `frame.time_scale` (P1), bornée par
   `server.channel.time_dilation_min_permille`, et le dit aux joueurs (événement, `server.status`).
   EVE Online le fait jusqu'à un facteur dix et le dit lui-même une rustine (étude `007-…` §2.3).
3. Jamais de pas sauté en silence : le temps perdu est compté par P1.

### 3.32.1 Une ruée d'arrivées

Le plan de contrôle se dimensionne pour la ruée, pas la simulation (Roblox, 2025-06-24 : 10 millions
d'arrivées en 10 s comme but, étude `007-…` §2.5). Côté serveur de simulation : l'admission a une file
bornée (`server.admission.queue_max`) ; au-delà, un refus propre `net.server_full` ; les étapes coûteuses
(ouverture AEAD du jeton, photo d'arrivée) ne commencent qu'après les étapes bon marché (partie publique
du jeton, version) ; la photo d'arrivée de plusieurs joueurs passe une à la fois par canal
(`server.admission.photos_in_flight`). Banc : `prep-serveurs-ruee`.

### 3.33 Zones fixes et passage en deux temps (DEC-304 (1), T-MON-17, T-ECS-8)

**Zones.** Un très grand monde se découpe en **zones fixes**, chacune un ensemble de cellules de
partition (un seul découpage, DEC-302 (2)), tenues chacune par un canal ; le découpage se change entre
deux sessions, jamais en partie. Aucune autorité mouvante (brevets d'Improbable, tête §8). Un seul
serveur maître par canal ; aucun rembobinage entre serveurs (US 10,967,259). La demande US 2010/0113159
(partition et équilibrage) est dite abandonnée par Google Patents (étude `007-…` §2.11) : le conseil le
confirme avant le lot.

**Passage en deux temps** (`server.player.move`) :

| Temps | Canal A (source) | Canal B (cible) | Service |
|-------|------------------|-----------------|---------|
| 0 | le joueur franchit la frontière de zone, ou un ordre de passage arrive | — | émet un **jeton de transfert** signé (joueur, A, B, version cible, échéance) |
| 1 | extrait les entités du joueur (`World::extract`, P1) **en lecture**, sans les détruire ; les sérialise au format de la photo | — | — |
| 2 | envoie l'extrait et le jeton à B (connexion de serveur à serveur, même transport) | vérifie le jeton ; crée les entités avec **les mêmes `NetIdentity`** (`CreationBatch`, P1) ; confirme | journalise |
| 3 | à la confirmation, détruit les entités du joueur au pas daté ; dit au client « continue chez B » avec un jeton de connexion | accueille le client : admission courte (étapes 3 à 7, §3.6) ; photo d'arrivée | — |
| échec | sans confirmation sous `server.move.confirm_timeout_s`, A garde le joueur, B jette ce qu'il a créé | — | le journal de transfert défait un passage à moitié (étude `007-…` §2.4, piège (a)) |

Aucun joueur perdu ni doublé, même coupé au milieu : test `move_survives_cut_in_the_middle` (banc
`prep-serveurs-transfert`). Un groupe réserve les places de tous avant de déplacer le premier (étude
`004-…` §9.3). Un état vers une version plus récente passe par la migration de scène (P1 `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`).

### 3.33.1 Quand un passage échoue

| Panne | Où | Effet | Ce qui la défait |
|-------|----|-------|------------------|
| B refuse le jeton (expiré, mauvaise version) | B | B ne crée rien | A garde le joueur, `server.move_failed {reason}` |
| B crée puis ne confirme pas à temps | A | A garde le joueur | B jette ce qu'il a créé à l'échéance |
| A plante après la confirmation, avant la destruction | A | le joueur existe chez B ; la photo de A le contient encore | le journal de transfert du service dit « parti chez B » ; la reprise de A ne le recrée pas |
| B plante après la confirmation | B | le joueur n'existe plus nulle part en mémoire | la photo de B, ou A si le journal dit « non confirmé » |
| le client ne rejoint pas B | B | le joueur attend chez B | place réservée `net.resume.window_s`, puis sortie |

### 3.34 Photo périodique et reprise sur panne (DEC-304 (4))

- Chaque canal écrit, toutes les `server.photo.interval_s` (60 s par défaut ; règle : la perte au pire
  est une minute de partie, réglable), la **photo complète** de P1 (`World::capture_full`), limitée aux
  champs `saved` (DEC-352, T-JEU-17), dans le format commun du moteur, par une tâche de fond, sans
  bloquer un pas (la copie est bornée à une fraction du pas, `frame.reload.snapshot_max_permille` de P1).
- Un serveur qui plante est repris par un autre programme qui charge la dernière photo
  (`server.photo.restore`) ; les joueurs trouvent une **place réservée** pendant
  `net.resume.window_s` (§3.8) ; le plan de contrôle les redirige.
- Pas de serveur de secours qui répète en direct (étude `008-…` §8 question 5, B) ; pas de migration à
  chaud d'une partie en cours (US 10,960,304 : à faire lire au conseil).
- Banc `prep-serveurs-photo` : effet sur le pas le pire (p99), temps de reprise.

### 3.34.1 Ce que la photo périodique garde et ne garde pas

| Gardé | Pas gardé |
|-------|-----------|
| les champs `saved` des entités du canal (DEC-352) | l'état de prédiction, les identités provisoires |
| la table des joueurs, leurs numéros | les connexions, les clés de session |
| le pas du canal, la graine du monde (`WorldSeed`) | l'historique des références du fil |
| les cellules chargées et leur version | les places de reprise en cours (le plan de contrôle les tient) |

### 3.35 Spectateurs, enregistrement et rejeu

**Un spectateur est une connexion sans autorité** (droit `spectator` du jeton) : il reçoit le même flux
d'écarts qu'un joueur, avec ses filtres, retardé de `server.spectator.delay_s` (le retard empêche un
spectateur d'informer un joueur ; SourceTV le fait, étude `007-…` §2.8). Un relais de spectateurs (un
programme serveur sans canal, qui lit un flux et le renvoie à ses spectateurs) multiplie la portée sans
coûter au canal.

**L'enregistrement est le même flux, écrit sur disque** (`server.record.run`) : la photo d'arrivée puis
les écarts, avec une **photo de reprise** toutes les `server.record.keyframe_s` secondes pour sauter
dans l'enregistrement. La lecture rejoue le flux dans une piste `view`, sans déterminisme demandé
(étude `002-…` §5.3). Aucune reprise « depuis T avec un autre joueur ou un bot » (US 10,272,336).

### 3.35.1 Spectateurs : ce que coûte un relais

Un relais est un programme serveur sans canal (réglage `server.relay.enable`), qui se connecte au canal comme un
spectateur unique et renvoie le flux à ses propres spectateurs. Le canal paie une connexion par relais,
pas une par spectateur ; un relais à `net.limits.connections_max` spectateurs en sert autant que sa
bande le permet. SourceTV annonce 255 ou 128 spectateurs par relais selon la source, contradiction non
levée (étude `007-…` §2.8) : notre nombre vient du banc, pas d'une source.

### 3.36 Le protocole commun avec Trillion3D Server

**Où.** Dans `t3dd_net_wire`, sans dépendance du moteur, importée par Trillion3D Server, jamais
l'inverse (DEC-137 ; étude `004-…` §9.5). **Desktop ne dépend jamais de Server** : solo, hôte joueur
et serveur lancé à la main marchent sans lui.

| Message ou interface | Sens | Contenu | Qui émet, qui vérifie |
|----------------------|------|---------|------------------------|
| jeton de connexion | service → client → serveur | §3.6 | Server émet ; Desktop vérifie |
| jeton de transfert | service → canaux | joueur, source, cible, version, échéance | Server émet ; Desktop vérifie |
| certificat du serveur de salle | service → serveur | ECDSA P-256, 14 jours au plus | Server émet |
| enregistrement d'un programme | serveur → service | version de protocole, plage acceptée, modules, capacité, région | Desktop émet |
| état du programme | serveur → service | `starting`, `ready`, `reserved`, `busy`, `draining`, `stopping` ; charge par canal | Desktop émet |
| ordres | service → serveur | réserver, créer un canal, vider, arrêter, passer un joueur | Desktop exécute par ses commandes `server.*` |
| entrée et sortie d'un joueur | serveur → service | joueur, canal, raison | Desktop émet |
| état d'un joueur | serveur ↔ service | opaque pour Server, versionné, migrable (format de la photo de P1) | Desktop écrit et lit |
| codes d'erreur | les deux | codes stables `net.*` et `server.*` | partagés |
| métriques | serveur → service | durée du pas, octets, joueurs, retard, par canal | Desktop émet |

**Le langage du plan de contrôle est gRPC** (DEC-360), à champs numérotés, comme Agones et Open
Match 2 (étude `007-…` §2.6) ; les paquets de jeu restent à notre format, jamais en gRPC. Client et
serveur gRPC par `tonic` 0.14.11, messages par `prost` 0.14.6 ; leurs options et leur chaîne complète,
lues sur crates.io le 2026-12-18, sont au §10 de la partie 016. Les fichiers `.proto` vivent dans
`t3dd_net_wire/proto/` ; le code Rust en est engendré au build par `tonic-prost-build` avec le
compilateur `protox` (Rust pur) : aucun binaire `protoc` n'est demandé. Trillion3D Server engendre le
sien des mêmes fichiers.

**L'interface côté moteur** (`ControlPlane`, trait de `t3dd_server`, DEC-360) a deux réalisations, et
le jeu n'en voit aucune :

| Réalisation | Pour | Ce qu'elle fait |
|-------------|------|-----------------|
| `LocalControlPlane` | un programme sur une machine : test local, partie entre amis, CI, petit studio sans Kubernetes | tient l'état du programme dans le processus ; avec `server.control.endpoint` posé, l'envoie à Trillion3D Server par gRPC ; sinon, les commandes `server.*` suffisent ; une face « en mémoire » sert d'annuaire de test (`examples/p9-serveurs`) |
| `KubernetesControlPlane` | une flotte dans Kubernetes | tout ce que fait la réalisation locale, plus : l'état du programme dit à l'orchestrateur du cluster par le SDK local à la manière d'Agones (`Ready`, `Reserved`, `Allocated`, `Shutdown` et battement de vie, en gRPC vers le side-car du pod ; étude `007-…` §2.5 et §2.6) ; sondes de vie et de disponibilité HTTP (`hyper`, déjà dans l'espace de travail) ; arrêt propre sur `SIGTERM` dans le délai de grâce du pod |

La réalisation se choisit par réglage (`server.control.kind` : `local`, `kubernetes`). L'adresse du
side-car se lit dans l'environnement du pod au démarrage, jamais en dur ; le nom exact des variables et
le fichier `.proto` du SDK d'Agones (Apache-2.0) se relisent sur agones.dev au lot
`reseau-orchestration-kubernetes` (l'étude les a lus par résumé : `[à vérifier]`, levé par ce lot avant
tout code). Agones n'est pas imposé : un orchestrateur qui parle le même SDK se branche sans changer le
moteur.

**Compatibilité** : on n'enlève ni ne change un champ sans monter la version ; ajouts facultatifs ;
tests contre la version précédente (`control_reads_previous_version`) ; fuzz de chaque décodeur.

**Identité et plateformes** (étude `005-…` §11) : une couche d'identité à interfaces (identifiant du
projet, comptes de plateforme liés, permissions entre plateformes décidées par le serveur) est déclarée
ici comme trait ; ses réalisations réelles sont dans Trillion3D Server et, pour les consoles, hors du
dépôt avant l'accord (conçu sans être mesuré).

### 3.36.1 La couche d'identité, en traits

```rust
// t3dd_net — esquisse ; réalisations réelles dans Trillion3D Server et, pour les consoles, hors du dépôt
pub struct ProjectPlayerId(pub [u8; 16]);                       // opaque, from the token
pub trait PlatformAccounts: Send + Sync {
    fn linked(&self, player: ProjectPlayerId, out: &mut LinkedAccounts) -> Result<(), IdentityError>;
}
pub trait CrossPlatformPolicy: Send + Sync {
    fn may_talk(&self, a: ProjectPlayerId, b: ProjectPlayerId) -> PermissionAnswer;   // decided by the server
}
```

La permission de parler entre plateformes est décidée par le serveur, jamais par le client
(étude `005-…` §11 ; règles de certification de Microsoft XR-015 et XR-045, citées par l'étude).

### 3.36.2 Les champs des messages de contrôle

| Message | Champs | Version |
|---------|--------|---------|
| `Register` | identifiant du programme, version du programme, plage de protocole, modules actifs (noms stables), capacité (canaux, joueurs par canal), région, adresses d'écoute, empreinte du certificat | 1 |
| `State` | état du programme ; par canal : état, joueurs, pas, durée du pas p50 et p99, octets par seconde | 1 |
| `Order` | genre (`reserve`, `create_channel`, `drain`, `stop`, `move_player`), échéance, arguments, numéro de corrélation | 1 |
| `PlayerIn`, `PlayerOut` | joueur (opaque), canal, raison (code stable), pas | 1 |
| `Metrics` | schéma commun d'événements et de mesures, par canal | 1 |
| accusé | numéro de corrélation, résultat, code d'erreur | 1 |

Chaque champ a un numéro fixe ; un champ neuf est facultatif ; un champ ne change jamais de sens
(étude `007-…` §2.6 : compatibilité de protobuf, gRPC, DEC-360).

### 3.37 Ce qu'il faut au moins comme infrastructure, et ce que le pair à pair permet

Le brief des serveurs le demande ; l'étude `005-…` §10 y répond, sources à l'appui.

| Besoin | Sans aucun service | Avec Trillion3D Server |
|--------|--------------------|------------------------|
| jouer sur le réseau local | oui : découverte mDNS, rôle `host` (DEC-168) | — |
| jouer par internet, un port ouvert chez l'hôte | oui : adresse et code de partie | — |
| jouer par internet derrière deux NAT | **non** : deux machines derrière deux routeurs ne peuvent ni se trouver ni s'ouvrir un passage sans un troisième point connu des deux (ICE, iroh : « direct d'abord, relais en repli », étude `005-…` §10) | relais et signalisation |
| serveur dédié lancé à la main | oui | — |
| appariement, présence, comptes, sauvegarde centrale, flotte | non | oui (DEC-137) |

**Le pair à pair sans arbitre** (chacun simule tout, on compare des empreintes) n'est pas le défaut :
il détecte une désynchronisation sans dire qui triche, et la fuite de l'hôte tue la partie (étude
`005-…` §10). Le rôle `host` est un serveur qui fait foi chez un joueur : bon marché, il ne passe pas
à l'échelle de la confiance. La **migration d'hôte** n'est pas un objectif : l'état sérialisable la
rend possible plus tard (étude `005-…` §10, contradiction résolue) ; aucune ligne de ce design ne la
promet.

### Tests de cette partie (3.29 à 3.37)

| Test | Ce qu'il prouve |
|------|-----------------|
| `server_graph_has_no_presentation_module` | le programme serveur n'a ni fenêtre, ni rendu, ni son, ni effets, ni interface |
| `two_channels_share_no_net_state` | deux canaux d'un processus ne partagent rien |
| `full_channel_refuses_arrivals_first` | un canal plein refuse les arrivées avant tout ralentissement |
| `time_dilation_off_by_default` | sans le réglage, un canal plein ne ralentit jamais |
| `move_survives_cut_in_the_middle` | une coupure au milieu d'un passage ne perd ni ne double personne |
| `move_keeps_net_identity` | l'entité garde sa `NetIdentity` de A à B |
| `photo_written_without_blocking_a_step` | l'écriture de la photo ne dépasse pas sa part du pas |
| `channel_restored_from_photo` | un canal repris depuis sa photo a la même empreinte par composant |
| `spectator_stream_is_delayed` | un spectateur reçoit l'état avec le retard réglé, jamais avant |
| `recording_replays_identically` | un enregistrement relu donne les mêmes états publiés |
| `control_reads_previous_version` | les messages de contrôle de la version précédente se lisent |
| `in_memory_control_plane_runs_example` | `examples/p9-serveurs` tourne sans service externe |
| `kubernetes_probe_follows_state` | la réalisation Kubernetes dit au side-car et aux sondes l'état du programme, sans délai de plus qu'un pas de service |
| `no_aws_lc_in_graph` | ni `aws-lc-rs` ni `aws-lc-sys` dans le graphe, options permises comprises (DEC-360 : `ring` seul) |
| `admission_cheap_steps_first` | aucune ouverture AEAD ni photo avant la partie publique et la version |
