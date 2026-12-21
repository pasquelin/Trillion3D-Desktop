# travail-en-equipe — 3.13 à 3.24 : la session d'édition en direct

Index : [005-travail-en-equipe-sommaire-et-validation.md](005-travail-en-equipe-sommaire-et-validation.md)

### 3.13 Le modèle (DEC-208, T-EDI-12)

Une session réunit des **membres** autour d'un **hôte**. L'hôte tient les documents ouverts de la
session, ordonne tous les changements et les rediffuse. Il n'y a ni verrou de région ni CRDT de scène
(T-NON-54). Le principe vient de Figma (étude `004` §3.1) ; le code et les noms sont à nous.

| Rôle | Qui | Ce qu'il fait |
|------|-----|---------------|
| hôte | l'éditeur d'un membre, ou `t3dd` sans fenêtre (§3.14) | ordonne, applique, rediffuse, refuse avec raison, garde le journal, écrit la version de fin |
| membre `editor` | une personne dans son éditeur | édite, voit les autres, défait ses propres pas |
| membre `viewer` | une personne qui relit (revue en direct) | voit, suit, ne change rien |
| membre `agent` | un agent d'IA relié à l'éditeur d'un membre (MCP) | soumis aux niveaux d'accès de T-EDI-20 ; lecture seule par défaut |
| membre `owner` | celui qui a créé la session | change les rôles, retire un membre, finit la session |

**Ce qui est partagé.** Les documents ouverts dans la session (scènes, documents d'asset du moteur,
réglages partagés du projet), leurs pas d'annulation, les fichiers lourds qu'ils désignent, et la
présence. **Ce qui ne l'est pas.** L'état local de chacun (disposition, sélection, caméra : présence
seulement), le jeu d'un membre (processus enfant, T-EDI-1), ses réglages personnels.

### 3.14 L'hôte

**Dans un éditeur.** `team.session.create` ouvre l'hôte dans l'éditeur qui l'appelle. L'hôte vit sur le
fil réseau de `t3dd_net` pour recevoir et envoyer ; il applique sur le fil du monde de l'éditeur, par
lots, dans le budget `team.session.apply_budget_us` par image. Une image n'attend jamais le réseau (D3).

**Sans fenêtre.** `t3dd team session create --headless` lance l'hôte dans l'outil `t3dd`, sans fenêtre
ni carte (rôle `server` de 028). Il sert à une équipe qui veut un hôte toujours allumé sur une machine du
studio. Aucun service n'est hébergé par nous (§11).

**Base de la session.** Une session part d'une **version de base** (`base`, identifiant de commit) et
d'une branche. L'hôte refuse de s'ouvrir sur des documents de session non enregistrés : il propose de
les enregistrer ou de les mettre en réserve d'abord.

### 3.15 Le flux ordonné

**Ce qui voyage.** Pas la commande à rejouer, mais **les changements de champs qu'elle a produits** :
l'hôte applique la commande par la porte unique (`Registry::call`, origine `peer`, `Author` du membre),
puis rediffuse le pas d'annulation qui en sort, sous forme de changements de champs typés (document,
identité d'objet, composant, chemin de champ, valeur canonique), avec la commande d'origine pour le
journal et l'activité. Une commande non déterministe (tirage d'identité, heure) ne diverge donc jamais
(§11).

```rust
// t3dd_team_session — sketch
pub struct SessionStep {
    pub sequence: u64,          // given by the host, dense
    pub author: Author,
    pub document: DocumentId,
    pub origin_command: CommandRef,
    pub changes: FieldChangeRange, // into the step arena
}
```

**L'ordre.** L'hôte donne à chaque pas un numéro dense, croissant. Les pas partent sur le flux fiable
ordonné `Calls` de `NetTransport` (028 §3.4). Un membre applique les pas dans l'ordre des numéros, sur
le fil du monde, par lots bornés (D4 : arène réservée, aucune allocation par pas).

**Le refus.** L'hôte peut refuser une commande : rôle insuffisant, document absent de la session,
cycle de parenté (le même cas que Figma, étude `004` §3.1), référence vers un objet retiré. Le membre
reçoit `command.refused_by_host {reason}` (P1) ; sa valeur locale en attente est retirée (§3.16). Une
commande refusée laisse la scène de tous intacte (test `refused_command_leaves_scene_intact`).

**Tout passe en direct.** Un pas d'un document d'asset (matière, graphe, courbe), d'un réglage partagé
ou d'une scène passe dès qu'il est appliqué ; aucun enregistrement n'est attendu (`EQP-F3`). Les gestes
continus (glisser) envoient au plus `team.session.gesture_rate_hz` mises à jour par seconde ; la fin du
geste envoie toujours la valeur finale. Le pas d'annulation reste un seul pas (fusion des gestes, P1).

### 3.16 Dernier écrit gagne, sans clignotement

- Sur un champ, le dernier pas ordonné par l'hôte gagne. Sur deux champs différents d'un même objet,
  les deux passent (`EQP-F4`).
- Un membre applique son geste **tout de suite**, en local. Le champ porte alors une **valeur en
  attente** jusqu'à l'accord de l'hôte (le pas revient avec son numéro). Tant qu'elle attend, un pas
  d'un autre sur **ce même champ** est retenu, pas affiché ; à l'accord, l'ordre de l'hôte s'applique.
  Personne ne voit sa valeur sauter en arrière puis revenir (test `pending_local_value_not_flickered`).
- La création d'un objet passe toujours : les identités de 128 bits tirées avec une graine de session
  ne se rencontrent pas (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8). Le retrait d'un objet gagne sur un changement ultérieur d'un
  autre : l'hôte refuse ce changement (`target_removed`).
- Le rang d'un frère est une clé d'indexation fractionnaire (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4) : deux insertions au même
  endroit gardent les deux objets, dans un ordre stable.

### 3.17 Repères, pas verrous

Un membre qui saisit un objet pose un repère « en train d'éditer » dans sa présence. Les autres voient
le repère (couleur du membre, nom), **et peuvent quand même éditer** : le repère ne bloque rien
(DEC-208). Aucun verrou d'objet, de sélection ni de région (T-NON-54, brevet US 10,902,684 : étude `004`
§4).

### 3.18 Entrer en cours de session ; fichiers lourds

**Entrer.** `team.session.open {invite}` :

1. Le membre est admis par l'hôte (028 §3.6 : version, chiffrement, identité, jeton d'invitation).
2. Le membre compare sa branche et sa version à la base. S'il n'a pas la base, la commande propose de
   la recevoir. S'il a des changements sur les documents de la session, elle propose de les mettre en
   réserve (`EQP-F8`). Rien ne s'écrase.
3. L'hôte envoie un **instantané** de chaque document de la session à son numéro courant (le texte
   canonique, compressé, sur un flux `BigState`), puis la suite du journal depuis ce numéro.
4. Le membre vérifie l'empreinte de chaque document reçu (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18). Une différence rend
   `team.session.snapshot_mismatch` et redemande l'instantané.

**Fichiers lourds.** Une texture ou un son neufs, désignés par un document de la session, voyagent par
**empreinte** (`blake3`) en morceaux de `team.session.chunk_bytes`, sur un flux `BigState`, en fond
(D13). Un membre qui a déjà l'empreinte (dans son arbre ou dans le cache de P4) ne la reçoit pas. Le pas
qui désigne le fichier s'applique tout de suite ; la vue montre l'asset en attente jusqu'à l'arrivée des
morceaux (P4). Un pinceau de terrain envoie ses tuiles de la même façon (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7, `EQP-F14`).

### 3.19 La présence

**Ce qu'elle porte.** Par membre : nom, couleur, rôle ; caméra (position `f64`, orientation, champ de
vue) ; sélection (identités) ; outil courant ; repère « en train d'éditer » ; instant du séquenceur en
ticks entiers (T-EDI-15) ; document actif.

**Comment elle voyage.** En **datagrammes** non fiables, sur le principe du « dernier état » : chaque
valeur porte son numéro, une valeur plus vieille que la dernière reçue est jetée (D15). Elle n'est
envoyée que si elle a changé, au plus `team.presence.rate_hz` fois par seconde. Sur WebSocket (pas de
datagrammes, 028), elle passe en fiable, l'ancienne valeur jetée avant l'envoi. Elle n'est **jamais**
écrite dans un document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7, test `selection_never_written`).

**Ce que voit chacun.** Les caméras des autres, en petits repères dans la vue ; leurs sélections
surlignées à leur couleur ; leur nom sur l'objet qu'ils éditent. `team.follow.enable {member}` suit la
caméra et l'instant du séquenceur d'un membre ; tout geste de la personne qui suit arrête le suivi.
Suivre l'instant donne **le même tick**, donc la même évaluation du séquenceur, à l'image près
(`EQP-F13`, test `follow_member_same_tick`). En casque, le chemin est écrit et bloqué sans casque
(T-EDI-25, DEC-256).

**Sur la carte réduite du monde ouvert** (demande `R-MO-12` de la spec 372, prise ici). La présence de
chaque membre se montre aussi sur la carte réduite du monde : un repère à sa couleur à la position de
sa caméra, orienté, avec son nom ; un clic sur le repère appelle `team.follow.enable` ou pose sa propre
caméra au même endroit une seule fois (`team.follow.enable {member, once: true}`). La présence ne fournit que des données (position
`f64`, orientation, couleur, nom, par `team.presence.read` et l'événement `team.presence_changed`) ; la
carte, son dessin et sa projection restent à la spec 372 (`P6-…/372-monde-ouvert/`, §3.15). Aucun
octet de plus : ce sont les valeurs déjà envoyées pour la vue 3D. Test
`minimap_presence_matches_presence_read`.

### 3.20 Chacun défait ses propres pas (T-EDI-14)

**La règle.** `history.undo` en session ne défait que les pas de l'auteur qui l'appelle, jamais ceux
d'un autre. Il n'existe pas de « tout défaire » d'un autre.

**Le procédé, sans transformation.** Défaire son pas *k* envoie à l'hôte une **commande neuve** de
retour : pour chaque champ que *k* a écrit, remettre la valeur d'avant **seulement si** la valeur
courante est encore celle que *k* a écrite. Un champ réécrit depuis par un autre n'est pas touché ; la
commande le dit (`team.undo_overtaken {fields, by}`). L'hôte ordonne cette commande comme une autre.
Aucune opération d'autrui n'est condensée ni transformée (brevet US 10,063,603 : étude `004` §4).

**Garde.** DEC-208 et T-NON-55 demandent la lecture des brevets d'annulation collaborative par le
conseil avant ce code. Le lot `travail-en-equipe-annulation-en-session` ne part donc qu'après cette
lecture (Q-1). D'ici là, en session, `history.undo` défait le dernier pas de son auteur **seulement s'il
est le dernier pas du document** ; sinon il rend `history.selective_undo_blocked` (P1).

### 3.21 La fin de la session : une version ordinaire

`team.session.save {message}` (owner) :

1. L'hôte arrête d'accepter des commandes ; les membres reçoivent `team.session.ending`.
2. L'hôte enregistre les documents de la session (`scene.save`), puis crée **une version** sur la
   branche de base, avec une ligne `Co-authored-by:` par membre qui a écrit au moins un pas (auteurs
   lus dans le journal ; les agents sont nommés dans le corps du message, pas en co-auteurs).
3. Les membres reçoivent l'identifiant de la version et la reçoivent par une réception ordinaire. Leurs
   documents sont déjà à l'état final : la réception ne change rien de visible.

`team.session.end_mode` choisit `version` (défaut : étude `002` §3.9), `branch` (la version va sur une
branche neuve, pour une revue) ou `save_only` (documents enregistrés, aucune version).

**Pendant la session.** Les commandes qui changeraient les fichiers sous les pieds de tous
(`team.remote.import`, `team.branch.open`, `team.shelf.restore` sur un document de la session) sont
refusées chez l'hôte et les membres (`team.session_open`). Un travail fait hors session se fusionne
ensuite par une réception ordinaire, avec le pilote de P1. Il n'y a qu'une histoire : celle de git
(`EQP-F1`).

### 3.22 Le journal, la reprise, l'archive

**Le journal.** L'hôte écrit chaque pas ordonné dans un journal en ajout seul,
`.t3dd/local/team/session/<id>/journal` (ignoré par git), par lots ; chaque lot est rendu durable selon
`persist.sync` (P1) au plus tard `team.session.journal_flush_ms` après le pas. Chaque membre garde la
suite du journal qu'il a reçue, dans son propre `.t3dd/local/`.

| Panne | Ce qui se passe | Test |
|-------|-----------------|------|
| un membre perd le réseau | il continue d'éditer en local ; ses gestes attendent ; au retour, il envoie son dernier numéro, l'hôte renvoie la suite depuis son journal, puis il envoie ses gestes en attente | `member_reconnect_replays_tail` |
| la suite manque (au-delà de `team.session.journal_keep_steps`) | l'hôte envoie un instantané (§3.18) | `reconnect_after_trim_gets_snapshot` |
| l'hôte plante | les membres gardent leur état et attendent `team.session.host_wait_s` ; l'hôte relancé relit son journal et rouvre la même session ; les membres reprennent | `host_crash_resumes_without_loss` |
| la machine de l'hôte est perdue | un membre qui a toute la suite du journal rouvre la session comme nouvel hôte, à partir de la même base (`team.session.open {journal}`) | `member_reopens_from_its_journal` |

**L'archive.** `team.session.export {out}` écrit la base, les instantanés de départ et le journal.
`team.session.open {archive}` rouvre une session neuve qui rejoue tout. Une archive se garde, se relit
pas à pas (`team.activity.list`) et ne contient aucun secret (§3.23).

**La convergence.** Toutes les `team.session.check_interval_s` secondes, l'hôte envoie l'empreinte de
contenu de chaque document à son numéro. Un membre qui diffère redemande l'instantané de ce document et
publie `team.session.diverged` : un défaut, jamais un état normal (test `peers_converge_after_random_steps`).

### 3.23 Sécurité

| Menace | Réponse |
|--------|---------|
| écoute, altération | QUIC chiffré (028 §3.5) ; aucun paquet en clair accepté |
| faux hôte | le membre vérifie l'empreinte du certificat de l'hôte, reçue dans l'invitation (028 §3.5) |
| intrus | un jeton par invitation, à durée `team.session.invite_lifetime_s`, à usage unique par défaut ; sans jeton, refus (`join_without_token_refused`) |
| membre hostile | l'hôte vérifie le rôle de chaque commande ; un `viewer` ne change rien ; un `agent` suit ses niveaux d'accès (T-EDI-20) |
| texte piégé | noms, messages et sorties de git d'un membre restent `untrusted` (T-EDI-21) |
| exposition sur internet | l'hôte écoute sur le réseau local par défaut (`team.session.bind = local`) ; l'écoute publique est un choix dit, avec avertissement |

L'invitation est un code ou un lien qui porte l'adresse, le port, l'empreinte et le jeton. Elle ne
s'écrit dans aucun fichier du projet ni dans l'archive.

### 3.24 Les agents d'IA

Un agent relié par MCP à l'éditeur d'un membre entre comme membre de rôle `agent`, nommé par son
membre. Ses commandes portent son `Author` ; elles passent par la porte unique de l'hôte, avec ses
niveaux d'accès (T-EDI-20) : lecture seule par défaut, chaque modification confirmée par son membre.
L'activité de la session montre ses pas comme ceux d'une personne. Un agent ne voit jamais l'invitation
ni le jeton.
