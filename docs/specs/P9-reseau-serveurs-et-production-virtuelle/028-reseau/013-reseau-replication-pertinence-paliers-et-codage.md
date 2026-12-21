# réseau — 3.10 à 3.21 : description de l'état, détection par destinataire, pertinence, priorité, paliers, arrivée, appels, références ; quantification, références acquittées, codeur, format du fil
Index : [réseau](010-reseau-sommaire-et-validation.md)

### 3.10 Ce qui est répliqué, décrit une fois (EX-2, EX-7, EX-21, EX-24, Q-1)

**La source unique** est la réflexion statique de P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13, §3.14) : `replicated` sur la
déclaration du composant, `#[reflect(replicate = false)]` pour un champ exclu, `#[reflect(quantize =
"<nom de réglage>")]` pour la précision. Ce design n'ajoute aucune seconde déclaration ; à
l'inscription d'un module, `t3dd_replication` lit les descripteurs et bâtit la **disposition du fil**
d'un type (`WireLayout`) : ses champs répliqués dans l'ordre de la réflexion, le codage de chacun, son
modèle de probabilités, ses conditions. La disposition est rangée dans le binaire (D5) et nommée par
le nom stable du type et l'empreinte de sa forme.

#### 3.10.1 Le codage d'un champ, tiré de son genre

| Genre de valeur (réflexion) | Codage | Réglage de précision |
|-----------------------------|--------|----------------------|
| booléen, énumération | symbole d'un alphabet fixe, modèle par type | — |
| entier borné | écart contre la référence, résidu prédit, modèle par type | bornes de la réflexion |
| réel borné | quantifié au pas du réglage, puis comme un entier | `net.quantize.<nom>.step` par palier |
| position du monde (`world_position`, `f64`) | cellule (`CellKey`, changée seulement au passage) plus position relative à la cellule, quantifiée | `net.quantize.position.step_m` par palier |
| rotation unitaire | trois plus petites composantes, signe de la plus grande, quantifiées (Gaffer, 2015-01-04 : 128 bits ramenés à 29, étude `009-…` §16.5) | `net.quantize.rotation.bits` par palier |
| référence d'entité (`entity_ref`) | `NetIdentity` en écart contre la référence | — |
| chaîne, tableau | longueur bornée par la réflexion, puis éléments ; un tableau change par éléments marqués (§3.11.4) | bornes |

#### 3.10.2 Conditions par champ et par connexion (EX-7)

Une condition est une donnée de la réflexion (`#[reflect(net_when = "…")]`), lue par l'écrivain au
calcul du masque de champs ; elle ne coûte qu'une comparaison par champ et par entité écrite.

| Condition | Le champ part vers… |
|-----------|---------------------|
| `always` (défaut) | toute connexion qui a l'entité dans sa portée |
| `initial` | seulement dans la photo d'arrivée de l'entité |
| `owner_only` | la connexion du joueur propriétaire (`Authority.owner`, table des joueurs) |
| `not_owner` | toutes les autres |
| `predicting` | les connexions où l'entité est prédite (bit `Predicted` du client, connu du serveur par l'acquittement) |
| `remote_copy` | les connexions où elle ne l'est pas |
| `recording` | le flux d'enregistrement et les spectateurs seulement (§3.35) |
| `dynamic` | une règle du jeu : un système non prédit écrit, par entité, un masque de conditions dans un composant local `NetFieldGate` que l'écrivain lit |

#### 3.10.3 Autorité (EX-23, Q-13)

L'autorité est celle de P1 : `Authority { owner }` sur l'entité et la table de dérogations par type.
Un client n'envoie **jamais** d'état : seulement des actions (commandes `input`). Une dérogation par
type (un composant cosmétique écrit par le client propriétaire) ne passe pas par la réplication : elle
reste locale, ou elle devient une action. `net.replication.list` montre, par entité, la machine qui
fait foi.

#### 3.10.4 Ce qui n'est jamais répliqué

Les composants non `replicated` ; les types de présentation (son, particules, interface, caméra,
pose de classe B, T-ANI-14) ; les types sensibles sans accord (T-XR-6) ; les ressources locales. Un
effet ne voyage que comme événement de présentation à clé (T-EFX-27, §3.15.3).

### 3.11 Ce qui a changé, par destinataire (EX-3, EX-24, EX-25, Q-2, Q-16, Q-17)

**La règle**, posée par P1 (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6, §3.13) et tenue ici sans rien y ajouter : chaque ligne d'un
type suivi porte une **version** (le numéro du nœud qui l'a écrite en la changeant) ; chaque
destinataire garde, par entité, la **version de l'envoi qu'il a acquitté**. Une entité a des
changements pour lui si une de ses lignes a une version plus grande. Le masque de champs se calcule à
l'envoi, sur ces seules lignes, en comparant la valeur quantifiée à la référence acquittée.

Ce n'est pas un drapeau posé dans un instantané : un nombre comparé à un nombre (voie hors de
US 8,572,280, tête §8).

#### 3.11.1 Ne descendre que là où ça a bougé

| Niveau (P1) | Ce que lit le nœud de quantification | Coût quand rien ne change |
|-------------|--------------------------------------|---------------------------|
| type | version du type comparée à la plus ancienne version encore utile (la plus petite version acquittée parmi les connexions, ou la dernière quantifiée) | une lecture atomique par type répliqué |
| colonne | version de la colonne, pour un type qui a bougé | — |
| bloc | `changed` et `bulk_changed` du bloc | — |
| ligne | version de la ligne | — |

Le nœud quantifie les lignes changées depuis le dernier envoi, pour chaque palier **en usage** (au
moins une connexion voit l'entité à ce palier), et range l'index réseau de l'entité dans le **seau de
sa cellule**. Les écrivains ne lisent que les seaux de leurs cellules : le coût d'une connexion ne
dépend pas du nombre d'objets du monde (EX-4).

#### 3.11.2 Ce qu'une connexion paie pour une entité qui ne change pas

Rien à l'envoi : l'entité n'est dans aucun seau. Elle garde, dans l'état de la connexion, son acquis
et sa priorité accumulée, qui n'avance pas tant qu'il n'y a rien à envoyer (§3.14). Une connexion
dont la portée ne change pas et dont aucune entité ne change ne joue aucun travail (test
`still_world_costs_no_send_work`).

#### 3.11.3 La dormance, déduite (EX-11, CL-6)

Il n'y a pas d'état « endormi » à déclarer ni à réveiller : une entité qui ne change pas ne coûte rien,
et sa première écriture la fait partir. Ce qui retirait du travail chez Unreal (dormance manuelle,
réveil oublié qui fige l'état chez le client) n'existe pas ici. Le jeu peut encore **retirer** une
entité d'une connexion par un filtre (`net.interest.set`), ce qui est un choix de pertinence, pas une
dormance.

#### 3.11.4 Tableaux et liens

Un tableau répliqué est un composant de capacité bornée ; ses éléments changés se lisent par la
comparaison de leur valeur quantifiée à la référence (pas de version par élément : la ligne est
l'unité de P1) ; un élément retiré part comme retrait par son rang stable. Un lien de P1 (`relation`)
part comme une paire d'identités réseau, par le flux de structure (§3.16).

#### 3.11.5 La sauvegarde, un destinataire comme un autre (EX-25)

La photo périodique du serveur (partie 015) et la sauvegarde par écart de cellule (T-MON-15) lisent les
mêmes versions avec leur propre « dernière version écrite » : un seul mécanisme (D12).

### 3.12 La pertinence : des filtres composables (DEC-355 Q-3, Q-19 ; EX-10, EX-28, EX-36, EX-37)

**Un seul mécanisme.** Une connexion a une liste de filtres, combinés par « et ». Chaque filtre lit
des données du monde, jamais un objet de jeu (EX-28).

| Filtre | Ce qu'il lit | Ce qu'il dit | Par défaut |
|--------|--------------|--------------|------------|
| `CellFilter` | `CellKey` de l'entité ; cellules accordées et confirmées de la connexion (§3.13) | l'entité est dans une cellule accordée et chargée chez le client | actif |
| `DistanceFilter` | position `f64` de l'entité et point de vue de la connexion | distance sous `net.interest.radius_m`, avec hystérésis | actif |
| `GroupFilter` | `ReplicationGroup` de l'entité ; groupes ouverts à la connexion | l'entité appartient à un groupe ouvert (une équipe, une pièce) | inactif |
| `OwnerFilter` | `Authority.owner`, table des joueurs | l'entité appartient au joueur de la connexion, ou suit son propriétaire | inactif ; actif sur les types `owner_only` entiers |

**Le point de vue est posé par le serveur** : la position autoritaire de l'entité « vue » du joueur
(son corps, sa caméra de spectateur simulée à partir de ses actions). Le client ne choisit jamais son
point de mise à jour (voie hors de US 9,687,737).

**La cellule** est la cellule de partition du monde (P6, `CellKey` de P1) : `net.interest.cell_size`
vaut `auto`, c'est-à-dire celle de la partition (DEC-355 Q-19, DEC-302 (2)). Un seul découpage sert la
partition, le chargement, la pertinence et la sauvegarde (EX-37).

**Hystérésis.** Une entité sort de la portée quand elle a manqué les filtres pendant
`net.interest.leave_after_steps` pas, et que sa distance dépasse le rayon de
`net.interest.leave_margin_m` ; elle y entre dès qu'elle les passe. Les distances sont en mètres, sur
des positions `f64` : rien ne dépend de l'échelle du jeu (EX-10, NET-F7).

**Une entité liée suit sa racine** : un enfant (`ParentLink`) ou une entité attachée par un lien de
P1 déclaré `net_follow` est pertinente quand sa racine l'est.

**Foules et PNJ** (T-IA-8) : les PNJ proches voyagent un par un ; une foule ambiante voyage par sa
graine (`WorldSeed` et clé de cellule de P1) et son heure : seules les exceptions partent.

**Cacher l'invisible (DEC-304 (3))** : un filtre de plus, `VisibilityFilter`, option du projet
(`net.interest.hide_invisible`, éteinte par défaut ; à allumer pour un jeu compétitif), **vivant par
cellule** : une cellule n'est visible d'une autre que si le test de visibilité grossière de la
physique (requête par lots, 027 §3.8) le dit, avec une avance plus longue que le ping
(`net.interest.reveal_lead_ms`). La table précalculée plus fine attend l'avis du conseil sur
US 9,489,762 (T-NON-27).

### 3.13 Le serveur accorde, le client confirme (DEC-302 (1), EX-36, Q-18, CL-26)

| Étape | Qui | Ce qui se passe |
|-------|-----|-----------------|
| 1 | serveur | calcule les cellules qu'il accorde à la connexion : celles dans `net.interest.radius_m` plus `net.interest.load_lead_m` du point de vue |
| 2 | serveur | envoie, par le flux de structure, « charge la cellule C, version V, au pas S » : le chargement daté de DEC-169 |
| 3 | client | charge la cellule par un lot `BatchOrigin::Cell` (P1), au pas S ou au premier pas où le contenu est prêt |
| 4 | client | renvoie « C chargée au pas S′ » dans son datagramme d'entrées |
| 5 | serveur | marque C confirmée ; dès le pas suivant, les entités dynamiques de C entrent dans la portée |
| — | client | une confirmation d'une cellule non accordée est refusée, comptée (`net.zone_not_granted`) ; ce n'est jamais une fermeture |

Unreal croit la déclaration du client sur parole (spec flux 9 point 7) ; ici, le serveur seul décide.
Le coût est un aller-retour plus le chargement, que l'avance `load_lead_m` couvre.
`net.interest.list` dit l'état de chaque cellule : accordée, en chargement, confirmée.

### 3.14 Priorité, budget, paliers (EX-9, DEC-358 Q-26, Q-28)

#### 3.14.1 Trois paliers de précision et de cadence

| Palier | Distance au point de vue | Cadence d'envoi | Précision |
|--------|--------------------------|-----------------|-----------|
| `near` | sous `net.tier.near_m` | chaque envoi (`net.send.rate_hz`, 60 par défaut, DEC-358) | réglage du champ, palier `near` |
| `mid` | sous `net.tier.mid_m` | un envoi sur `net.tier.mid_send_divisor` (4) | palier `mid` |
| `far` | au-delà | un envoi sur `net.tier.far_send_divisor` (8) | palier `far` |

Le diviseur de 4 à 8 vient de l'étude `009-…` §16.4 (« un objet lointain est envoyé 4 à 8 fois moins
souvent ») ; la valeur finale vient de `prep-reseau-fidelite-distance`. Les distances sont des
réglages, pas des constantes.

**Une fois par palier, pas une fois par observateur** : la quantification d'une ligne changée se fait
pour chaque palier en usage, par le nœud de son magasin ; tous les observateurs d'un palier lisent la
même valeur (étude `009-…` §16.4, point 1). Le coût suit le nombre d'objets changés, pas le produit
objets × observateurs.

**Une entité prédite chez un client reste au palier `near`** pour lui ; le passage d'un palier à
l'autre d'une copie distante est lissé dans l'état affiché, jamais dans l'état simulé (étude `009-…`
§16.4, « Piège »).

#### 3.14.2 Priorité qui s'accumule

Pour chaque (connexion, entité) qui a des changements non acquittés, la priorité croît à chaque envoi
manqué de `poids du type × facteur du palier` ; un paquet perdu qui portait l'entité lui donne
`net.priority.loss_bonus` (EX-9). À chaque envoi, l'écrivain prend les entités par priorité
décroissante (tri partiel des `net.priority.top_k` premières) jusqu'au budget, puis remet leur priorité
à zéro. Une entité au palier `far` qui attend plus de `net.priority.starve_sends` envois passe devant
(anti-famine). Aucun rang dans une classe d'objets n'intervient (voie hors de US 9,687,737).

#### 3.14.3 Budget

Le budget d'un envoi est le plus petit de : `net.bandwidth.bytes_per_s` de la connexion ÷ cadence
d'envoi, `net.send.max_datagrams` datagrammes de `max_datagram_bytes` lus du transport, et ce que le
contrôle de congestion de QUIC laisse. Quand le réseau se dégrade, l'écrivain **envoie moins**, il ne
met pas en file (étude `004-…` §7.3) : les entités non envoyées gardent leur priorité.

#### 3.14.4 Cadence de simulation et cadence d'envoi

120 pas par seconde (DEC-116), 60 envois (DEC-358) : le nœud d'envoi joue un pas sur deux. 120 envois
se règlent (`net.send.rate_hz`), la valeur finale vient de `prep-reseau-cadence-envoi`.

#### 3.14.5 Coûts visibles (Q-12, DEC-355)

Chaque écrivain compte, par envoi : entités écrites, octets par type, octets par palier, µs. Le compte
par champ n'est tenu que pendant un échantillonnage (`net.cost.sampling.enable`), éteint par défaut
(DEC-355). `net.cost.status` les lit.

### 3.15 L'arrivée d'un joueur, les appels et les événements

#### 3.15.1 Photo complète d'abord, puis les écarts (DEC-358 Q-29)

À l'étape 6 de l'admission (§3.6), le serveur envoie **toute** la photo de la portée du joueur, au pas
S, sur un flux à part (`BigState`), les cellules proches d'abord ; puis seulement les écarts depuis S.
Pendant la photo, les datagrammes d'état ne partent pas vers cette connexion. Voie hors de
US 11,810,245 (aucun écart d'un objet avant la fin de la photo) ; le coût, quelques centaines de
millisecondes à mesurer (étude `009-…` Q-29), est lu par `net.connection.get` (`photo_ms`). La photo
réutilise la photo complète de P1 (`World::capture_full`), restreinte à la portée.

#### 3.15.2 Les appels distants (EX-32, EX-33, DEC-355 Q-20 à Q-22)

| Sens | Ce qu'est un appel | Droit | Fiabilité | Ordre |
|------|--------------------|-------|-----------|-------|
| client → serveur | une **commande `input`** de P1 (une action de jeu), déclarée avec sa **capacité** (`owner` par défaut : le joueur propriétaire de l'entité visée ; `any_player`, `admin`, ou un droit nommé) | vérifiée par le moteur à l'arrivée (porte de P1, puis capacité) ; refus compté (DEC-302 (3)) | portée par les datagrammes d'entrées redondants | ordre de P1 `(target, player, source, seq)` |
| serveur → client | une **pièce jointe** d'une entité : un message déclaré par le jeu (`#[net_call]`), écrit dans le même lot que l'état de l'entité | le serveur seul l'envoie ; un client qui le reçoit pour une entité inconnue le met en attente (§3.16) | `reliable` (flux) ou `unreliable` (datagramme) par déclaration | `after_state` par défaut, `before_state`, `any` par déclaration |

Un appel vers une entité hors de la portée de la connexion est **refusé et compté**, sauf s'il porte le
drapeau `out_of_band` (DEC-355 Q-22). Un appel n'a pas de valeur de retour : une réponse est un autre
appel. La liste des appels déclarés, leurs droits, leurs comptes et leur coût se lisent par
`net.call.list` (EX-35).

#### 3.15.3 Événements de présentation et effets

Un son, une particule, une vibration voyagent comme **événement de présentation à clé stable**
(entité, sorte, pas, rang ; T-AUD-14, T-EFX-27), en pièce jointe non fiable. Le client les passe au
registre des effets de P1 : une clé déjà jouée (par sa prédiction) ne rejoue rien ; une clé neuve en
retard est jouée si elle a moins de `frame.effects.late_max_ms` (P1). Les clés se dédoublonnent par
(type, pas, empreinte), comme Photon Quantum (étude `009-…` §16.7).

#### 3.15.4 La voix

Un flux opaque à part (`ReliableLane::Voice` pour le premier paquet, datagrammes ensuite), hors du
budget d'état, relayé par le serveur selon une liste de sourdines tenue par le serveur. Le codage et
le module `voice` sont au design de l'audio (T-AUD-17).

### 3.16 Identités, références, groupes (EX-12, EX-22, EX-26, NET-F13, NET-F15)

**`NetIdentity`** (64 bits, dans `t3dd_ecs::identity`, demande de la partie 011) :

| Bits | Sens |
|------|------|
| 1 | genre : `level` (l'entité vient d'un document chargé des deux côtés) ou `dynamic` |
| 63 | `level` : les 63 bits bas de l'empreinte du `StableId` du document et de l'objet, la même partout sans échange (P1 §3.13) ; `dynamic` : un compteur de session qui croît, **jamais réutilisé** (EX-22), dont les `net.identity.server_bits` bits hauts portent le numéro du serveur pour des zones multiples (§3.33) |

Une collision d'empreinte `level` dans un même monde est refusée au chargement, nommée, et l'objet
reçoit une identité `dynamic`. Une entité créée par la prédiction du client a une identité
**provisoire** (bit de genre `dynamic` et un bit réservé « provisoire » du compteur), remplacée à la
confirmation par la clé `(pas, rang dans l'application du pas)` que garde le journal de structure de P1.

**Références** : une référence d'entité voyage comme `NetIdentity`. À la réception, une identité
inconnue laisse le **seul champ** en attente, rangé dans une table par identité attendue ; le reste de
l'entité s'applique (EX-26). L'arrivée de l'entité visée résout les champs qui l'attendent, sans
balayage (EX-12). Une attente plus vieille que `net.reference.wait_max_s` se vide et se compte. Un
appel fiable qui vise une entité inconnue attend derrière elle, sans bloquer les autres entités
(EX-33).

**Atomicité** : tout ce qui arrive pour une entité s'applique au même point (le nœud 1). Un
**groupe** déclaré (`ReplicationGroup` de P1) part dans le même datagramme quand il tient, sinon sur
le flux de structure, et s'applique en un seul point : jamais une moitié de groupe (test
`group_applied_at_same_point`).

**Structure par le flux, valeurs par datagrammes** (étude `009-…` §16.8, point 3) : créations,
destructions, ajouts et retraits de composants, liens, entrées et sorties de portée partent sur le
flux fiable ordonné `Structure`, **un message par pas**, appliqué en entier ; les valeurs partent en
datagrammes, « dernier état depuis l'acquis ». Une valeur qui arrive avant la structure de son entité
attend la structure (moins d'un aller-retour, comptée).


Tout ce qui suit vit dans `t3dd_net_wire` (le format, le codeur, les modèles) et dans
`t3dd_replication` (le choix des références, la prédiction du résidu). Les octets sur le fil sont à
nous, versionnés, réimplémentables par Trillion3D (chemin 1 de l'export) et lisibles par Trillion3D
Server pour les messages qu'il partage.

### 3.17 Quantifier (EX-27, Q-15)

**La règle.** Une valeur se quantifie **une fois par palier** (§3.14), au nœud de son magasin, avant
tout écrivain. Le serveur et le client travaillent sur la même valeur quantifiée là où la prédiction
compare : la comparaison d'un état reçu au pas N se fait sur la valeur prédite quantifiée au palier
`near` (doc Unity 1.3, étude `002-…` §5.2 : « la quantification doit être la même pour la
prédiction »). Le serveur, lui, simule en pleine précision : la valeur quantifiée n'est que celle du
fil.

**Positions loin de l'origine (EX-27).** Une position est `f64` dans le monde (P1). Sur le fil, elle
part en deux morceaux : la **cellule** (`CellKey`, qui ne change qu'au passage d'une cellule, en écart
contre la référence) et la **position relative au coin de la cellule**, quantifiée au pas
`net.quantize.position.step_m` du palier. La précision ne dépend donc que de la taille de la cellule
et du pas, jamais de la distance à l'origine (test `position_precision_same_far_from_origin`, à
10⁷ m). Une position a le même sens sur toutes les machines, même si l'une déplace son origine locale
(P1 : positions absolues en `f64`).

**Défauts des pas** (provenance) :

| Réglage | `near` | `mid` | `far` | D'où |
|---------|-------:|------:|------:|------|
| `net.quantize.position.step_m` | 0,001 | 0,01 | 0,1 | règle : 1 mm près du joueur (sous le pixel d'un objet à 1 m) ; ×10 par palier ; à mesurer `prep-reseau-fidelite-distance` (saut visible au changement de palier) |
| `net.quantize.rotation.bits` | 10 | 8 | 6 | règle : trois plus petites composantes ; 10 bits par composante font 2⁻¹⁰ de pas sur [−1/√2, 1/√2], à mesurer |
| `net.quantize.velocity.step_mps` | 0,01 | 0,05 | 0,25 | règle ; à mesurer |

Les modèles de probabilités dépendent du pas : changer un pas change la version du protocole du type
(§3.21).

### 3.18 Écart contre deux références acquittées (DEC-355 Q-5, Q-15, Q-17)

**Les références.** Pour chaque palier et chaque magasin, un **historique partagé** garde la valeur
quantifiée de chaque ligne aux `net.baseline.history_sends` derniers envois où elle a changé (32 par
défaut : environ 0,5 s à 60 envois par seconde ; Netcode for Entities garde 32 états par connexion,
étude `009-…` §16.3). Chaque connexion ne garde, par entité, que les **numéros des deux derniers envois
qu'elle a acquittés** (DEC-355 : 2 références au plus, `net.baseline.max_refs`) : 8 octets. Les valeurs
viennent de l'historique partagé, pas d'une copie par connexion (l'idée « états de référence
communs », spec §13, sans son coût par connexion).

**Ce qui part.** Pour une entité écrite vers une connexion : le masque des champs qui diffèrent de la
référence la plus récente ; pour chaque champ changé, le **résidu** (§3.19). Le numéro de l'envoi de
référence part une fois par entité (écart contre le dernier numéro acquitté de la connexion, un ou deux
bits le plus souvent).

**Sans référence** (entité neuve pour la connexion, référence sortie de l'historique, ou plus vieille
que la fenêtre de P1) : la valeur complète, contre le défaut du type (la « valeur de base » connue des
deux côtés, étude `002-…` §5.2, point 4).

**Après une perte**, rien n'est renvoyé tel quel : l'entité garde des changements non acquittés, sa
priorité reçoit le bonus de perte, et le prochain envoi part contre la dernière référence **acquittée**
(EX-8 : on renvoie le dernier état, jamais l'ancien message).

### 3.19 Résidu prédit et codeur à intervalles (DEC-358 Q-27)

**Résidu prédit.** Avec deux références r₁ (plus récente, envoi e₁) et r₀ (envoi e₀), la valeur
attendue à l'envoi e est l'extrapolation linéaire, en entiers quantifiés :
`p = r₁ + (r₁ − r₀) × (e − e₁) ÷ (e₁ − e₀)`, arrondie vers zéro ; avec une seule référence, `p = r₁`.
Le codeur ne code que `valeur − p`. Pour un mouvement régulier, le résidu est nul ou presque
(Netcode for Entities, étude `009-…` §16.3) ; il compense un acquittement vieux, cas où l'écart simple
grossit jusqu'à 4,13 fois (cstsolution, 2026-09-04, étude `009-…` §16.5, simulation d'un tiers).

**Codeur.** Un codeur à intervalles classique (« range coder »), écrit en Rust sûr dans
`t3dd_net_wire`, à alphabet par classes : un symbole dit la classe de grandeur du résidu (zéro, ±1,
puis classes de largeur croissante), le modèle de la classe donne sa probabilité, les bits bas suivent
en clair. **Aucun rANS** : voie hors de US 11,234,023 (décodeur en deux phases).

**Modèles.** Un modèle **fixe par champ et par type**, appris au banc sur des traces d'un jeu d'essai
(`prep-reseau-codage`), rangé comme table statique dans le binaire, **versionné avec le protocole** :
deux machines qui parlent la même version ont les mêmes tables. Un modèle adaptatif ne vaut que s'il
se met à jour sur des paquets acquittés : le gain de J. Blow passe de 50,1 % à 37,4 % quand on
n'adapte plus (étude `009-…` §16.5). Le banc compare : bits empaquetés, intervalles à modèle fixe,
intervalles adaptés sur l'acquitté ; l'adaptatif n'entre que s'il gagne au-delà du bruit (DEC-103).

**Aucune compression générale** sur un paquet (gzip, brotli, produit fermé) : elle perd sur les petits
paquets (110 octets deviennent 133, étude `009-…` §16.5).

**Coût visé** : codage ≤ 30 ns par champ changé, décodage ≤ 40 ns, sur la machine de mesure ; à mesurer
par `prep-reseau-codage` (µs par entité).

```rust
// t3dd_net_wire — esquisse
pub struct RangeEncoder<'a> { /* buffer borrowed from the packet; no allocation */ }
pub struct RangeDecoder<'a> { /* reads a bounded slice; never panics */ }
pub struct ProbabilityModel { pub id: ModelId, pub version: u16, pub classes: &'static [ClassFreq] }
impl RangeEncoder<'_> { pub fn encode_residual(&mut self, model: &ProbabilityModel, residual: i64) -> Result<(), WireError>; }
impl RangeDecoder<'_> { pub fn decode_residual(&mut self, model: &ProbabilityModel) -> Result<i64, WireError>; }
```

### 3.20 Le paquet, les acquittements, les gros états (EX-15, NET-F8, DEC-355)

#### 3.20.1 Taille

`net.packet.payload_bytes` = 1 200 : le plancher que QUIC impose à tout chemin (RFC 9000 §14), contre
1 024 chez Unreal (+17 % de charge utile, étude `009-…` §16.8). La taille effective est le plus petit
de ce réglage et de `max_datagram_bytes` lu du transport. Un datagramme WebTransport plus grand que la
limite est perdu **sans erreur** dans Chrome 158 (essai d'un tiers, étude `009-…` §16.8) : la borne
est tenue par nous, jamais confiée au navigateur.

#### 3.20.2 Datagramme d'état (serveur → client)

| Champ | Taille | Sens |
|-------|--------|------|
| version de format | 1 octet | `WIRE_FORMAT` |
| numéro d'envoi | entier à longueur variable, en écart contre le précédent | à nous : `send_datagram` de quinn ne rend aucun acquittement (docs.rs, étude `009-…` §16.8) |
| pas du serveur | écart contre le précédent | sert l'horloge (§3.22) et la comparaison au pas N |
| acquis des entrées | dernier `seq` reçu par source du joueur | le client retire de ses envois ce qui est acquis |
| écart de réserve | entier signé court | ce que la réserve d'entrées du joueur a en trop ou en moins (§3.23) |
| corps | flot du codeur : entités (identité en écart, masque, résidus), pièces jointes non fiables | — |

#### 3.20.3 Datagramme d'entrées (client → serveur), qui porte l'acquittement

| Champ | Sens |
|-------|------|
| numéro de datagramme | à nous |
| **acquittement d'état** | dernier numéro d'envoi reçu et masque des 32 précédents (`net.ack.mask_bits`) : zéro paquet de plus (étude `009-…` §16.8, recommandation) |
| les 6 dernières actions | `net.input.redundancy` (DEC-355), chacune avec son estampille réduite (`seq` en écart, `target` en écart, `sub_step`), arguments codés contre l'action précédente |
| confirmations de cellules | §3.13 |
| bit `Predicted` changé | les entités que le client a commencé ou cessé de prédire (condition `predicting`, §3.10.2) |

S'il n'y a rien à envoyer depuis `net.ack.max_interval_ms`, un datagramme d'acquittement seul part.
Le banc `prep-reseau-acquits` compare cette voie à un flux fiable d'acquittements (paquets, délai,
historique).

#### 3.20.4 Flux fiables

| Voie | Contenu | Règle |
|------|---------|-------|
| `Structure` | un message par pas : créations, destructions, composants ajoutés et retirés, liens, entrées et sorties de portée, cellules accordées | appliqué en entier ou pas du tout (§3.16) |
| `Calls` | pièces jointes fiables, messages de session (admission, raisons, reprise) | ordre par entité ; une file pleine refuse l'appel, ne ferme rien (EX-8) |
| `BigState(n)` | photo d'arrivée ; état complet d'une entité trop grosse pour un datagramme | un flux à part : l'entité continue de recevoir ses écarts en datagramme une fois sa photo appliquée ; rien ne gèle (EX-15, CL-4) ; borne `net.big_state.max_bytes` |
| `Voice` | premier paquet de voix | §3.15.4 |

Sur WebSocket, tout passe par le flux unique ; les datagrammes d'état y deviennent des messages
« dernier état », et l'écrivain jette l'envoi précédent d'une entité qui n'est pas encore parti.

### 3.21 Table des types, versions, décodeurs sûrs

**Table des types négociée** (`WireTypeTable`, P1 §3.13) : à l'étape 2 de l'admission, chaque côté
donne, pour chaque type répliqué, son nom stable, l'empreinte de sa forme et la version de sa
disposition du fil (pas de quantification, modèles). Les rangs sur le fil sont ceux de la table
triée par nom stable, jamais la clé locale d'un type (qui dépend des modules présents). Un type dont
l'empreinte diffère : refus `net.type_table_mismatch` qui nomme les types.

**Versions mêlées** (étude `004-…` §8.6 : deux versions de serveur vivent en même temps pendant une
mise à jour) : le salut porte une **plage** de versions de protocole ; un serveur parle toute version de
sa plage ; on n'enlève ni ne renumérote un champ d'un message de contrôle sans monter la version ;
ajouts facultatifs seulement ; un test rejoue les messages de la version précédente
(`wire_reads_previous_version`).

**Décodeurs sûrs.** Chaque décodeur de `t3dd_net_wire` est une fonction pure
`&[u8] → Result<T, WireError>` : bornes lues avant toute lecture, aucune allocation qui dépend d'un
nombre reçu sans plafond, aucune panique ; **aucun décodeur sans cible de fuzz** (étude `005-…` §12) :
`cargo-fuzz` sur l'en-tête, le corps codé, le datagramme d'entrées, le jeton, les messages de
session, la table des types. Les tests `proptest` vérifient l'aller et retour codeur–décodeur sur des
valeurs tirées.

**Constantes de format** (gardées en dur, la raison est le format) :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| `WIRE_FORMAT` | version | version du format des datagrammes ; tout changement la monte |
| `NET_IDENTITY_BITS` | 64 | largeur de `NetIdentity` sur le fil et dans le monde |
| `NET_IDENTITY_KIND_BITS` | 1 | genre `level` ou `dynamic` |
| `TOKEN_ADDRESSES_MAX` | 8 | adresses de serveur dans la partie publique du jeton : taille fixe du jeton |
| `ACK_MASK_BITS_MAX` | 64 | largeur maximale du masque d'acquittement (mot machine) ; le réglage choisit 32 par défaut |
| `RESIDUAL_CLASSES` | 32 | classes de grandeur du résidu dans l'alphabet du codeur : couvre ±2⁶² |
| `JOIN_CODE_CHARS` | 10 | longueur du code de partie |
