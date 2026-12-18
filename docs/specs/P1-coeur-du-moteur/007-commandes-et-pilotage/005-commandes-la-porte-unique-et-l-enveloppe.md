# commandes — 3.5 La porte unique et l'enveloppe … 3.11 Ce que ce registre fournit au registre de réglages, et ce qu'il lui laisse (partie 1/2)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 3.5 La porte unique et l'enveloppe

#### 3.5.1 Appel

Une seule porte, `Registry::call`, pour toutes les origines. Elle ne lève jamais et rend
toujours une enveloppe. Ordre des contrôles :

1. nom connu ? sinon `module_absent` (domaine d'un module absent) ou `unknown_command`
   (avec les `command.suggestions` noms les plus proches) ;
2. portée : la classe d'effet est-elle **accordée** à cette session, ou **sous
   confirmation** pour elle (§3.9.2) ? Ni l'un ni l'autre : `permission_denied`. Une
   commande déclarée `admin` exige aussi la portée `admin`. Une origine `network` (réservée à
   P9, §3.16) n'est admise que pour une commande `play = input` : toute autre rend
   `command.not_from_remote` ;
3. disponibilité : module éteint (`module_off`), capacité de l'hôte (`unsupported_in_mode`),
   condition dynamique déclarée (`unavailable`, avec la raison et la commande qui
   débloque) ;
4. désérialisation et validation des arguments (`invalid_arguments`, chemin du champ,
   plage admise) ; seule portée qui dépend d'un argument : allumer ou éteindre un module
   qui le déclare réservé à `admin` (`link`, §9.1), vérifié ici (`permission_denied`) ;
   puis, **pour une commande `play = input`** (§3.16), l'estampille est posée, par la porte et
   jamais par l'appelant (joueur lié à la source, source, origine, pas visé par défaut) ; les
   contrôles de l'estampille (joueur connu, doublon, quota, pas visé) ont lieu au nœud 1 du
   pas, et seulement là (§3.16) ;
5. la classe est-elle sous confirmation pour cette session ? (`needs_confirmation`,
   §3.9.2) ;
6. clé de requête (rangée ici, lue plus tôt : juste après la validation des arguments de l'étape 4, avant l'estampille de l'étape 4 et la confirmation de l'étape 5) (un essai à blanc ne la lit pas) : une clé gardée rend son résultat ; une clé en vol rattache l'appel au premier, qui n'est pas rejoué, et le rappel reçoit sa réponse, sauf si un appel l'attend déjà sur sa connexion : il reçoit alors `busy` (amendement 43 point 42) ; une clé inconnue quand toutes les places de la source sont en vol rend `busy` (§3.9.3, amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 28) ;
7. mise en file selon la phase, exécution, résultat.

La copie appariée d'une action (`pair_copy`, option `paired-tracks`) n'entre pas par cette
porte : c'est un raccourci à l'intérieur du processus, pour une valeur déjà passée par elle
dans ce même processus (§3.16).

L'appel d'origine n'est **pas** visible du gestionnaire : le contexte ne porte ni la
surface ni le client. Une commande ne peut donc pas se comporter autrement pour une
personne et pour un agent (ce que deux actions de Trillion3D font, étude §3.1) ; seule
l'interface décide comment présenter un résultat.

#### 3.5.2 Enveloppe de résultat

Format `t3dd.result.v1`, identique sur toutes les surfaces :

| Champ | Sens |
|-------|------|
| `status` | `done` (effet appliqué), `unchanged` (rien à faire : l'état valait déjà la cible ; aucun pas, aucun événement, sauf, pour une commande dont la fin est un événement (`WaitOn::Ending`, amendement [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md) point 2), l'événement qui finit son attente, qui porte la marque « inchangé » : l'appelant qui attend sur l'événement n'attend pas en vain), `failed`, `pending` (travail de fond lancé, ou application différée au-delà de l'attente demandée ; pour une fin par événement, l'invocation, et l'aide nomme la commande qui relit l'issue, amendement [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md) point 3) |
| `result` | valeur typée selon le schéma de résultat ; pour une écriture : **l'état effectif après application**, relu, jamais la valeur demandée |
| `error` | `{code, message, hint?, field?, hint_command?, retryable, details}` |
| `invocation` | numéro d'appel de la session ; `request_key` rendue si fournie |
| `track`, `applied_at_tick` | la piste et le **numéro de pas** (`TickIndex`) avant lequel la commande a été appliquée (`frame.md` §3.7) ; jamais un indice d'image, qui dépend de l'écran |
| `stamp` | pour une commande `play = input` seulement (§3.16) : `{player, source, seq, target_tick, origin, late_by, state}` (`seq` : celui de l'émetteur, ou celui que le nœud 1 a posé) ; `late_by` dit de combien de pas l'application a suivi le pas visé (0 en solo) ; `state` vaut `authoritative` (appliquée par le monde qui fait foi : toujours le cas en P1) ou, en P9, `predicted` puis `confirmed` ; `null` pour toute autre commande |
| `undo` | `{document, step}` si un pas a été poussé ; `null` sinon, et `undoable: false` |
| `way_back` | pour une commande destructrice (amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md), point 69) : `{kind: "step"}` ; `{kind: "command", command, args}` (l'appel qui remet ce qui a été retiré, ses arguments relus après application : la copie gardée, la valeur d'avant) ; ou `{kind: "none", reason, loses_work}`, la marque « ne peut pas être annulée » ; le même champ dans le plan d'un essai à blanc ; `null` pour une commande qui n'est pas destructrice |
| `job` | identifiant du travail de fond si `pending` |
| `dry_run` | vrai pour un essai à blanc ; `result` est alors un `Plan` |
| `warnings` | avertissements typés (par exemple : valeur masquée par une source plus forte, pour `reglages.md`) |
| `events_after` | numéro du dernier événement émis par cet appel, pour reprendre la lecture des événements juste après |

#### 3.5.3 Codes d'erreur stables, noms stables

Un code est l'`ErrorCode` de `core.md` : texte pointé en minuscules, `domaine.raison`, la
raison en `snake_case` (`scene.version_too_new`, `alloc.pool_full`), déclaré par la macro
`error_code!` à l'étape `declare` du module qui le possède ; une liste fermée et
versionnée, lisible par `error.list`. Les codes généraux sont possédés par `t3dd_command`
dans le domaine `command` (`command.module_absent`) ; ce document les cite sans leur
préfixe. Seul `link.interrupted` appartient au module `link`. Codes généraux :

| Code | Quand |
|------|-------|
| `unknown_command` | nom inconnu, aucun module ne possède son domaine |
| `module_absent` | le domaine appartient à un module que le projet ne prend pas |
| `module_off` | module pris mais éteint |
| `invalid_arguments` | désérialisation ou validation |
| `unavailable` | condition dynamique non remplie ; la raison dit quoi faire d'abord |
| `unsupported_in_mode` | capacité absente de l'hôte (sans fenêtre, sans GPU) |
| `permission_denied` | portée non accordée à la session |
| `needs_confirmation` | confirmation humaine requise ; porte un jeton de confirmation |
| `not_found`, `stale_reference`, `id_conflict` | référence d'objet introuvable, poignée périmée, identifiant demandé déjà pris |
| `conflict`, `invalid_state` | état incompatible (document modifié par ailleurs, travail déjà fini) |
| `busy` | file d'entrée pleine, table des demandes en attente pleine, ou trop de confirmations en attente, ou toutes les places de clés de la source en vol (amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 28), ou un rappel d'une clé dont un appel attend déjà la réponse sur la même connexion (point 42) ; `retryable: true`, délai conseillé dans `details.retry_after_ms` (`command.busy_retry_permille` du pas de la piste) |
| `timeout`, `cancelled` | attente bornée dépassée (le travail continue : `pending`) ; annulation prise en compte |
| `limit_exceeded` | taille de message, nombre d'éléments, budget |
| `link.interrupted` | le lien avec l'hôte est tombé pendant un appel qui écrit : rappeler avec la même clé de requête |
| `io_failed` | erreur d'entrée-sortie, avec sa cause |
| `not_sendable_from_system` | une commande de portée `global` (une écriture de réglage, par exemple) envoyée par un système. Refusée à la compilation par le type (§4) ; ce code couvre les chemins où le type n'est pas connu à la compilation (un identifiant de commande lu dans une donnée, du code de jeu rechargé) : « les réglages sont globaux et s'appliquent dans le lot de service ; un système ne peut pas en écrire un — passez par une donnée du monde » |
| `internal` | défaut du moteur ; un rapport est écrit au journal |

**Correspondance avec `EngineError` de `core.md`, sans allocation sur la frame**
(amendement [`001-l-accord-avec-core-md-sur-engineerror`](amendements/001-l-accord-avec-core-md-sur-engineerror.md), qui remplace la première forme : elle nommait un `MessageText` et un
`DetailsRef` que rien ne définissait, et une erreur de près de 200 octets). Une erreur de
commande **est** l'erreur du moteur : `CommandError(pub EngineError)`, rien de plus, donc la
même taille (120 octets au plus, sous le seuil du lint `clippy::result_large_err`, `core.md`
§3.3), et `From<EngineError>` n'est qu'un emballage, permis partout. Les champs de l'enveloppe
se lisent ainsi :

| Champ de l'enveloppe | D'où il vient |
|----------------------|---------------|
| `code` | `EngineError.code`, tel quel (`&'static str`, rien à copier) |
| `message` | `ErrorMessage` de `core.md` : un gabarit statique et des arguments de taille fixe (`Encoded`), ou, hors de la frame seulement, un texte déjà construit (`Built` : une erreur d'entrée-sortie en tâche de fond, la porte qui répond à une commande inconnue) ; **le formatage se fait à la sérialisation**, sur le thread du point d'entrée, comme le journal formate à la lecture |
| `hint` | la phrase d'aide du gabarit (`MessageTemplate::hint`), formatée avec les mêmes valeurs |
| `field` | `EngineError.field` (`FieldPath` de `core.md`, réexporté par `t3dd_reflect`) ; vide, il est omis ; il s'écrit en noms (`/spawn/count`) par la réflexion, depuis le type des arguments de la commande appelée, ou en rangs (`#2/0/5`) quand la surface ne connaît pas le type de départ |
| `hint_command` | la commande du gabarit (`MessageTemplate::hint_command`), cherchée dans le registre à la sérialisation ; une commande que le registre ne connaît pas (son module est absent) est omise, et le journal le dit |
| `retryable` | `EngineError.retryable` |
| `details` | **les valeurs nommées du message** : la clé est le nom de la valeur dans le gabarit, la valeur suit son étiquette (nombre, booléen, texte ; un handle et un identifiant en texte ; un nom interné par son texte) ; pour un message `Built`, sa liste de détails (par exemple les `command.suggestions` noms proches d'une commande inconnue). `busy` porte ainsi `details.retry_after_ms` parce que son gabarit nomme `{retry_after_ms}` |

Une erreur rendue à la frontière de frame n'alloue donc rien ; seule la porte, hors de la
frame, construit un message `Built`. `hint` (une phrase) et `hint_command` (la commande à
appeler, structurée) coexistent : l'un pour lire, l'autre pour qu'un agent l'appelle sans
analyser de texte. Les anneaux d'événements (§3.7.3) suivent la règle de `core.md` §3.4 : un
enregistrement de taille fixe ne porte jamais de référence, seulement des nombres, des rangs
(`CommandId`, `NameId`) et des octets copiés.

Un code ne change jamais de sens ; un code retiré n'est jamais réutilisé. Un nom de
commande ne change pas : un renommage garde l'ancien nom comme alias déclaré
(`deprecated`, avec son remplaçant), au moins jusqu'à la fin du chantier suivant ; un
changement de schéma incompatible passe par un nom nouveau. Le catalogue porte un
**niveau d'API** (entier) et une **empreinte** de son contenu (Q-13 de l'étude).

### 3.6 Essai à blanc pour toute commande

Toute enveloppe d'appel accepte `dry_run`. La macro **exige** une fonction `#[plan]` pour
chaque commande qui n'est pas `observe` : sans elle, le code ne compile pas. Le plan rend
un `Plan {summary, changes}` : changements du document (calculés par l'édition pure de
`scene.md`, sans validation), état de session visé, fichiers qui seraient écrits ou
effacés avec leur taille, travail de fond qui serait lancé. Un essai à blanc ne pousse
aucun pas, n'émet aucun événement, n'écrit rien, et passe par les mêmes contrôles que
l'appel (§3.5.1), confirmation exceptée. Il ne simule pas les frames suivantes (Q-12).

### 3.7 Actions longues, lots, événements

#### 3.7.1 Travaux de fond

Une commande de phase `background` rend aussitôt `pending` et un `JobId` (poignée
générationnelle), ou attend au plus `wait_ms` (borné par le réglage
`job.wait_max_ms`, sous le délai du transport) et rend son résultat s'il est prêt. Le
travail tourne sur l'ordonnanceur du moteur (§5), jamais sur un thread à lui. *[Note de l'amendement 87, brouillon, le texte validé ci-dessus inchangé : une précision ;
le travail de la fédération est un travail du registre et tourne sur l'ordonnanceur ; ce qui attend un
processus enfant est le transport d'un fournisseur externe, hors du registre et du socle, sur un fil à
lui, comme le point d'entrée de `t3dd_link` (§15, amendement [`081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc`](amendements/081-les-mots-de-l-appel-de-l-outillage-son-essai-a-blanc.md), point B13).]*

- `job.status`, `job.wait {id, wait_ms}` (attente bornée qui n'est pas un échec : elle
  rend `running` avec sa progression, à rappeler ; elle ne bloque aucun thread, §5),
  `job.cancel`, `job.list`.
- Progression : un ratio et une étape, publiés dans l'événement `job.progress`, et, pour
  un appel MCP qui a donné un jeton de progression, en `notifications/progress`.
- Annulation honnête : `job.cancel` rend `stopped: true` ou `stopped: false` (trop tard,
  le travail a fini) ; ce qui est déjà écrit reste, et le résultat le dit.
- Les `job.finished_kept` dernières fins sont gardées : un agent qui revient tard lit la
  fin au lieu de « travail inconnu ».
- Un gestionnaire de travail qui panique ferme son travail en échec (`internal`) : le
  registre répond à l'appelant et rend sa place, comme pour une erreur rendue ; le pas
  n'est jamais rejoué (accordé par le amendement [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md) point 8). Ce qu'une reprise de point
  avait pris (la marque du point, la place réservée, un dossier adopté) est rendu aussi,
  et le lanceur est prévenu sur le fil de la panique, pour lâcher ce qu'il en garde
  (accordé par le amendement [`043-ce-que-l-hote-des-modules-demande-au-registre`](amendements/043-ce-que-l-hote-des-modules-demande-au-registre.md) point 9, lot `tasks-travaux-panique`, pour l'avis au
  lanceur, et point 10, lot `commandes-reprise-panique`, pour ce que la reprise rend).
- **Un travail dont la fin touche le monde ou un module** (`scene.md` §13, point 5 :
  `scene.open` décode en fond, puis applique au document et au monde). La tâche de fond ne
  touche jamais le monde : quand elle finit, elle pose dans la file datée de la piste une
  **suite interne** (un appel de la commande, marqué « fin du travail J », avec ce que la
  tâche a produit) ; la frontière suivante de la piste l'applique (`scope = track`), ou
  le lot de service suivant si la commande est `global`. Ce n'est qu'après cette
  application que le travail passe à « fini » et que l'enveloppe part, avec le pas
  d'application. Une application longue se découpe en suites successives, une par
  frontière, sous le budget de la frontière : le pas d'annulation reste un seul pas (même
  portée, §3.8.1). Une suite interne porte une valeur possédée de taille fixe (un tampon
  d'octets, par exemple) **par déplacement**, rangée dans l'entrée de la file : ni copie
  des octets ni allocation dans la file ; le tampon revient à son producteur pour être
  recyclé.
- **Un travail long, annulable, reprenable, avec progression** (seconde passe, DEC-181,
  `etude-usages-hors-jeu.md` §2.5, §9.5 : un rendu de film image par image, une cuisson, une
  ferme de calcul, sous les commandes `render.job.*` de P6e et P9b). La déclaration d'une
  commande `background` gagne le champ `resumable` : `none` (défaut : le travail va au bout ou
  s'annule), `in_process` (il se **met en pause** et **reprend** dans le même processus :
  `job.pause`, `job.resume`, verbes de §9.3 ; il garde sa progression et ses tampons), ou
  `checkpoint` (il écrit, à chaque étape qu'il déclare, un **point de reprise** par
  `PersistCtx::replace_file` dans `job.checkpoint_dir`, et un processus relancé le reprend par
  `job.resume {id}` après `job.list {resumable: true}` ; le point porte la commande, ses arguments,
  l'empreinte du catalogue et du projet, et ce que le travail a fait ; une empreinte qui ne
  correspond plus refuse la reprise, `job.checkpoint_stale`). Un travail reprenable lit
  `is_paused()` à côté de `is_cancelled()` entre deux pas ; la pause ne bloque aucun thread (le pas
  rend `Continue` et le travail n'est plus repris par l'ordonnanceur tant qu'il est en pause). La
  progression reste `job.progress` (ratio, étape, et pour un rendu le numéro d'image). Le
  mécanisme est en P1 (`commandes-L1`) ; aucune commande de P1 n'est `checkpoint`, un travail de
  l'hôte de test l'éprouve. Tests `job_pause_resume_keeps_progress`, `job_resumes_from_checkpoint`,
  `job_checkpoint_stale_refused` (L1).

#### 3.7.2 Lots

`command.run_batch {steps, atomic, stop_on_error, dry_run, return}` applique une suite d'au
plus `command.batch_max_steps` appels **à une seule frontière de frame**, celle de la piste
de l'enveloppe, dans l'ordre. Un pas peut citer le résultat d'un pas
précédent (`{"$step": 0, "pointer": "/entity"}`, pointeur JSON). Avec `atomic`, c'est une
transaction : tout ou rien, un seul pas d'annulation par document touché, et un échec
défait les pas déjà appliqués par leurs enregistrements d'annulation. Deux documents de la
même piste d'édition y ont chacun leur pas, liés par l'identité du lot : `history.undo
{group}` les défait ensemble (§3.8.2). `return` choisit les
résultats rendus : un agent fait en un appel ce qui en demandait vingt, sans que les
résultats intermédiaires entrent dans son contexte. Ce n'est pas un langage : ni boucle,
ni condition, ni variable hors des références de pas (D9 : rien n'est interprété).

#### 3.7.3 Événements

Un **sujet** est un flux nommé (`job.progress`, `scene.changed`…), déclaré comme une
commande, avec le schéma de sa charge. Chaque sujet a un anneau de capacité fixe
(`event.ring_capacity`), alloué au premier abonné. Chaque événement porte un numéro de
séquence global, la piste, le numéro de pas et l'invocation qui l'a causé.

- **Émettre ne coûte rien sans abonné** : le site d'émission lit le compteur d'abonnés du
  sujet (une lecture atomique) et s'arrête à zéro ; la charge n'est même pas construite.
- Avec abonnés, la charge est un enregistrement de taille fixe, **poussé** dans une file
  sans verrou à plusieurs producteurs (`BoundedQueue`, `core.md`) : plusieurs frontières
  de pistes différentes, des travaux de fond et le service du journal peuvent émettre en
  même temps. Un **seul rangeur** par hôte vide ces files, pose le numéro de séquence
  global et range dans l'anneau du sujet (`SequencedRing` de `core.md`, un écrivain,
  lecteurs sans verrou) : le thread du point d'entrée s'il est allumé, sinon la boucle de
  l'interface (P3b) qui seule a alors des abonnés. Ce qui est grand se lit par une
  commande (l'événement porte l'identifiant). La sérialisation en JSON se fait chez le
  rangeur, jamais dans la frame. File pleine : l'événement est compté perdu, et le rangeur
  émet `event.gap`.
- **Garantie** : ordonné par sujet, au moins une fois tant que l'événement est dans
  l'anneau ; un abonné en retard reçoit `event.gap {first, last}`, jamais un silence.
- Transports : `event.subscribe` sur la socket locale (poussée) ; `event.read {topics,
  after, limit, wait_ms}`, longue attente bornée par `event.read_wait_max_ms`, qui ne
  bloque aucun thread (§5), sur toutes les surfaces ; en MCP, chaque
  sujet est une ressource `t3dd://events/<sujet>` notifiée par `subscriptions/listen`
  (`resourceSubscriptions`), et un agent suit aussi un sujet par les outils, comme toute
  commande (`tools/call` de `event.subscribe`, puis `event.read` et `event.unsubscribe`,
  classe `observe` : les portées par défaut suffisent), l'abonnement étant celui de la
  connexion du serveur au moteur et tombant avec elle (amendement [`073-s-abonner-par-un-outil-mcp-de-la-classe-observe`](amendements/073-s-abonner-par-un-outil-mcp-de-la-classe-observe.md) point 2) ; en HTTP, un
  flux SSE `GET /v1/events`, décrit dans le manuel UTCP.

### 3.8 Annulation, journal, rejeu, identité

#### 3.8.1 Une commande, des tampons différés, un pas d'annulation

| Couche | Ce qu'elle est | Public ? | Journalisé ? | Annulable ? |
|--------|----------------|:---:|:---:|:---:|
| la commande | l'unité de pilotage : un appel typé, d'une surface ou de l'intérieur | oui | oui | selon sa classe |
| le tampon différé de l'ECS | les changements de structure qu'un système produit pendant une frame, appliqués au point de synchronisation (`ecs.md`, T-CPU-8) | non | non | non |
| le pas d'annulation | ce qu'une commande `edit` laisse dans l'historique d'un document (§3.8.2, ici) | par `history.*` | par la commande qui l'a produit | oui |

**Règle du pas** : un appel externe produit au plus **un pas par document touché**, nommé
d'après la commande la plus extérieure. L'identité d'un pas est celle de l'**appel** (son
numéro d'invocation), d'un **lot** ou d'un **geste**, jamais une clé tirée du contenu :
deux appels successifs d'un agent sur les mêmes objets font deux pas. C'est la difficulté
relevée dans Trillion3D (étude §4.6, fusion par identifiant de contenu) ; le test
`two_calls_same_objects_two_steps` la couvre (T3D-4). Un geste (`gesture.open`,
`gesture.close`) regroupe explicitement plusieurs appels d'une interface (un glisser) en un
pas ; un agent n'en a que s'il en ouvre un. Une commande sans effet rend `unchanged` et ne
pousse rien.

Un geste dure au plus `gesture.max_duration_ms`, et une piste en tient au plus
`gesture.max_open` : un geste jamais fermé se ferme seul à l'échéance, ou quand la connexion
qui l'a ouvert se ferme, et le sujet `gesture.closed {gesture, reason}` le dit (test
`gesture_expires`).

**Un agent qui écrit pendant le geste d'une personne** (la difficulté de l'étude §3.7, que
Trillion3D règle en faisant attendre l'agent jusqu'à 3 s) : ici, aucune attente. Un geste
n'appartient qu'à la connexion qui l'a ouvert ; l'appel de l'agent n'y entre pas, il fait son
propre pas, appliqué à sa frontière dans l'ordre total, et le geste continue et reste un
pas. L'annulation, elle, reste **linéaire** en P1 : on défait le dernier pas du document, puis le
précédent ; défaire le pas de l'un sans défaire ceux de l'autre faits après lui (l'annulation
sélective par clés) est **bloqué** jusqu'à la lecture des brevets par le conseil (T-NON-55,
T-EDI-14 ; §3.8.2). Test `agent_call_during_gesture_is_own_step`.

Le contexte d'une commande d'édition (esquisse) :

```rust
pub struct StepScope { pub invocation: InvocationId, pub group: StepGroup, pub label: CommandName }
pub enum StepGroup { Call, Batch(BatchId), Gesture(GestureId) }

/// What an `edit` handler receives (scene.md §13, point 4).
pub struct EditCtx<'a> { /* track world, step sink, id source, gesture, module state */ }
impl EditCtx<'_> {
    pub fn world(&mut self) -> &mut dyn WorldAccess;                 // the world of the targeted track
    /// A resource of that world, through WorldAccess::with_resource_mut (a closure, no bare
    /// reference, no allocation); thin inline wrapper over a type-erased core (D14).
    pub fn with_module_state<T: 'static, R>(&mut self, f: impl FnOnce(&mut T) -> R) -> Result<R, CommandError>;
    pub fn ids(&mut self) -> &mut IdSource;                          // the session's, or the replayed script's
    pub fn gesture(&self, document: DocumentId) -> Option<GestureId>; // open gesture on this document
    pub fn steps(&mut self) -> &mut dyn StepSink;
    pub fn scope(&self) -> &StepScope;
}
```

L'état de session d'un module (la session de scène, par exemple) est une **ressource du
monde** de la piste visée, atteinte par `with_module_state`, qui passe une fermeture à
`WorldAccess::with_resource_mut` (`ecs.md` `15dd586`, §3.16 : une ressource vit dans une
cellule à emprunt contrôlé, dont la garde doit vivre le temps de l'accès ; ni référence nue,
ni allocation). Une commande `scope = track` n'atteint que ce que sa frontière tient. Une
commande `global` atteint les modules prêtés au lot de service par son propre contexte.

#### 3.8.2 L'historique d'annulation : générique, au socle

Tranché au tour d'accord final (point 10) : **l'historique d'annulation vit dans
`t3dd_command`**, domaine `history`, parce que les scènes, les matières (P3) et les
interfaces (P3b) en auront chacune un, avec les mêmes règles. `t3dd_scene` fournit les
pas de scène ; les autres modules de documents fourniront les leurs. La forme reprend celle
que `scene.md` propose (§3.14, §4), avec ce qui suit.

```rust
/// One undo step of one document kind. Object-safe: the history store is generic.
pub trait UndoEntry: Send {
    fn label(&self) -> CommandName;
    fn bytes(&self) -> usize;                                         // counted against history bounds
    fn keys(&self) -> &[ChangeKey];                                   // what it touched, for selective undo
    fn revert(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn reapply(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn absorb(&mut self, next: &dyn UndoEntry) -> bool;               // gesture coalescing, in place
}
pub struct ChangeKey { pub object: StableId, pub component: u32, pub field: u32 }
/// `Continue`: the entry did one slice under the boundary budget; the history carries on at the
/// next boundary as an internal continuation (§3.7.1), still one step.
pub enum UndoProgress { Done, Continue }

/// The document side, implemented by the module that owns the document kind (scene.md…).
pub trait DocumentAccess {
    fn revision(&self) -> Revision;
    fn check_expectations(&self, expect: &EditExpectations) -> Result<(), CommandError>; // command.conflict
}

/// The history side, implemented here: one stack per document.
pub trait StepSink {
    fn record(&mut self, scope: &StepScope, document: DocumentId, entry: Box<dyn UndoEntry>)
        -> Result<RecordedStep, CommandError>;                        // the step number goes into the envelope
    fn rollback_scope(&mut self, scope: &StepScope) -> Result<(), CommandError>; // atomic batch failure
}
pub struct NoDocuments; // impl StepSink: records nothing; used when no module provides documents
```

| Règle | Ce que fait l'historique |
|-------|---------------------------|
| une pile par document | `HistoryStore` : une pile de pas par `DocumentId`, chacun avec son numéro (`StepNumber`, croissant dans le document, le même au rejeu), le nom de la commande la plus extérieure, la révision du document |
| identité d'un pas | l'appel, le lot ou le geste (§3.8.1), jamais le contenu ; dans un geste, `absorb` remplace en place la nouvelle valeur d'un même champ (un glisser reste un pas de quelques dizaines d'octets) |
| annuler, en P1 : linéaire | `history.undo {document}` défait le dernier pas ; `history.undo {document, step, cascade: true}` défait du plus récent jusqu'à ce pas compris, dans l'ordre : c'est l'annulation linéaire, écrite en P1 |
| annuler un pas précis sans les suivants : **bloqué** (troisième passe, T-NON-55, T-EDI-14) | l'**annulation sélective par clés** (défaire un pas qui n'est pas le dernier, si aucun pas plus récent n'a touché les mêmes `keys`, ou défaire le dernier pas d'un auteur) reproduirait des procédés des brevets d'édition collaborative que le conseil n'a pas encore lus. Le **point d'accroche reste** dans l'API (`UndoEntry::keys`, les arguments `step` sans `cascade` et `author` de `history.undo`), mais ce chemin **n'est pas écrit** : il rend `history.selective_undo_blocked` avec sa raison (« lecture des brevets en attente, T-NON-55 ») et la commande qui fait l'annulation linéaire, comme une fonction bloquée de DEC-142. Le chantier qui le lève est **P8**, par amendement de ce design, après la lecture des brevets par le conseil (avant le design de P8, T-NON-55). Test `selective_undo_blocked_until_patent_reading` (L1) |
| refaire | `history.redo {document}` refait le dernier pas défait ; une nouvelle édition vide ce qui pouvait être refait |
| défaire une très grosse édition | `revert` ou `reapply` peut répondre `Continue` : l'historique continue le même pas par une suite interne à la frontière suivante (§3.7.1), tranche par tranche sous le budget ; le pas reste un pas ; le document est « en cours » jusqu'à la fin, et les commandes qui le nomment attendent dans la file, dans leur ordre |
| bornes annoncées | `history.max_steps` et `history.max_bytes` par document, et `history.max_total_bytes` pour tous les historiques du processus, dérivée de `memory.allowed_bytes` (réglages, §9.4) ; au-dessus de la borne totale, le nœud S5 (vidage des caches) de chaque piste ramène les historiques des documents qu'elle tient sous leur part, les pas les plus anciens d'abord, la réserve de `history.clear` la première ; au-delà, les plus anciens pas partent, la commande qui l'a causé le dit dans ses avertissements (`history.trimmed`) et le sujet `history.trimmed` est émis ; un pas plus gros que la borne à lui seul est gardé seul, et c'est dit |
| propre ou modifié | un document est propre quand le pas courant **est** le pas de l'enregistrement (identité du pas, pas un compteur) : défaire jusqu'à l'état enregistré le rend propre |
| plusieurs documents dans un lot | un lot (ou un geste) qui touche deux documents de la même piste d'édition pousse un pas dans chacun, avec la même identité de groupe (`StepGroup::Batch`) ; `history.undo {document, group}` défait le groupe dans tous ses documents, en une commande ; `history.list` montre le groupe (EX-7 de l'étude) |
| vider l'historique | `history.clear` retire les pas de la vue et les garde dans la **réserve** du document (le dernier vidage seulement) ; `history.restore {document}` les remet sous les pas faits depuis. La réserve compte dans `history.max_bytes` et part la première quand la borne est atteinte (annoncé par `history.trimmed`), et à la fermeture du document. Classe `control`, annulation `recoverable` : rien n'est perdu par la commande elle-même |
| un écrivain | la frontière de la piste d'édition du document, ou le nœud S4 du lot de service de cette même piste (`scene.md` `35b7bf8`, §3.15) |
| mémoire | les pas sont alloués par la frontière qui applique une commande `edit` : une commande d'édition n'est pas `alloc_free` (§6) ; les octets de chaque pas sont comptés sous une étiquette mémoire du socle |
| aucun module de documents | `NoDocuments` : `BoundaryInput` se construit toujours ; les commandes `history.*` rendent `not_found` pour un document inconnu |

Les commandes `history.*` (§9.1) sont du socle. `scene.md` garde ce qui est propre aux
scènes : le contenu des pas (`ChangeSet` et son inverse), le plan d'un essai à blanc,
`DocumentAccess` pour une scène, la révision par objet.

**Révisions attendues, pour toute commande `edit`** (`scene.md` §13, point 7). L'enveloppe
d'appel d'une commande `edit` accepte deux champs généraux, hors de ses arguments :
`expect_revision` (la révision du document vaut celle donnée) et `expect_objects
{objet: révision}` (ces objets n'ont pas changé). La porte les passe au document par
`DocumentAccess::check_expectations` avant d'appliquer ; un échec rend `conflict` avec la
révision courante et les pas survenus depuis. C'est la forme des requêtes conditionnelles
de HTTP, offerte à tout document, pas seulement aux scènes.

#### 3.8.3 Relevé des appels et scripts

Chaque commande appliquée, quelle qu'en soit l'origine (interface comprise), entre au
**relevé des appels** de la session. Il a deux parties, pour que la frontière n'écrive
qu'un enregistrement de taille fixe :

- **l'enregistrement fixe**, écrit par la frontière (ou par le nœud S2 pour une commande
  globale) dans l'anneau de sa piste (`session.calls_capacity`, alloué au premier appel) :
  invocation, identifiant de commande, piste, numéro de pas et rang, statut et code
  d'erreur, la **référence des arguments** (source, position et longueur dans le journal
  des arguments) et la **plage d'identifiants** créés (premier rang et nombre dans la
  source d'identifiants : les identifiants s'en déduisent, §3.8.4). Aucune taille
  variable, aucune allocation ;
- **les arguments validés**, en JSON canonique, écrits **hors de la frame** par le thread
  qui les a lus — un thread du point d'entrée, celui de l'interface, ou `script.run` —
  dans le **journal des arguments** de sa source (un anneau d'octets par source,
  `session.args_log_bytes`, alloué au premier appel), avant de poser l'appel dans la file.
  L'appel porte la référence ; la frontière la recopie. Quand l'anneau tourne, les
  arguments les plus anciens partent, et l'export le dit (« arguments perdus avant
  l'invocation N ») ; si `session.calls_file` est donné, une tâche de fond recopie les
  deux parties sur disque avant qu'elles partent.

Les **commandes envoyées par les systèmes** n'ont pas d'arguments relevés : rejouer les
appels venus de l'extérieur rejoue la simulation, qui renvoie les mêmes commandes au même
pas dans le même ordre (`frame.md` §3.11) ; l'enregistrement fixe les compte, pour le
diagnostic. Les **suites internes** d'un travail de fond (§3.7.1) se relèvent comme suites
de l'invocation qui les a lancées, pas comme des appels à rejouer. Ce relevé est typé et
rejouable ; il est distinct du journal du moteur de `core.md` (`journal.*`, messages de
diagnostic).

Un **script** (`t3dd.script.v1`, JSON Lines) est une suite d'appels : un en-tête (niveau
d'API, empreinte du catalogue, modules présents, graine d'identifiants, document de
départ), puis une ligne par appel, avec sa piste, son **numéro de pas** relatif au début du
script (facultatif) et un résultat attendu facultatif. `session.export_script` lit les deux
parties du relevé et écrit le script ; `script.run` le
rejoue en remettant chaque appel dans la file datée de sa piste, à son pas (`frame.md` §3.11), avec arrêt sur erreur au choix, et rend
un rapport : résultats, écarts aux résultats attendus, statut d'ensemble. Un script qui
nomme une commande d'un module absent échoue à la validation (`script.validate`), avant
toute exécution.

#### 3.8.4 Identités dans un script rejoué

Les objets créés par commande reçoivent un **identifiant stable** (`StableId` de
`core.md` : 64 bits de part de session, 64 bits de compteur) tiré d'une **source
d'identifiants** propre au relevé des appels, jamais d'un compteur partagé par tout le
processus ni de l'horloge :

- **la graine** est la part de session, un entier de 64 bits écrit en 16 chiffres
  hexadécimaux. L'hôte la fixe au démarrage : le réglage `id.session_seed` (`core.md`) s'il
  est donné, sinon l'entropie du système ;
- **le compteur** est le rang de la création parmi les objets créés **par des commandes**
  dans cette source, à partir d'une valeur de départ ;
- l'en-tête d'un script exporté porte la graine et la valeur de départ du compteur ;
  `script.run` installe **une source à lui**, avec cette graine et ce départ, pour la
  durée du script, puis rend la source de la session. Ce que le processus a créé avant, ou
  crée à côté (systèmes, chargement), passe par d'autres sources et ne décale rien.

Ce qui doit être identique au rejeu pour redonner les mêmes identifiants : la graine, le
départ du compteur, le document de départ, et la suite des commandes qui créent. Un
script peut aussi imposer l'identifiant d'un objet qu'il crée ; un identifiant déjà pris
(par exemple en rejouant deux fois le même script dans le même document) rend
`id_conflict`, jamais un doublon. Le type `StableId` et la source (`IdSource { seed, next }`,
état sauvegardable et restaurable) vivent dans le socle (`t3dd_base`) ; **quelle** source
sert pour les objets d'un document est l'affaire de `scene.md`.

Les commandes acceptent une **référence d'objet** (`ObjectRef`) : identifiant stable,
chemin dans le document, ou poignée de session générationnelle (valide le temps du
processus ; périmée, elle rend `stale_reference`, jamais un autre objet). Les résultats
rendent l'identifiant stable **et** la poignée. Formes textuelles (`scene.md` §3.8, accordées
au tour final) :

| Forme | Exemple | Résolue par |
|-------|---------|-------------|
| identifiant stable | `9f2c4a1b7e3d5f60-000000000000002a` (16 chiffres hexadécimaux, un tiret, 16 chiffres ; le bit de poids fort de la première moitié distingue une identité tirée d'une identité dérivée, `core.md`) | le monde de la piste visée (`World::find_stable`, `ecs.md`) |
| chemin | `/Level/Props/Crate`, depuis la racine du document visé | `scene.md` ; si le module `scene` est absent : `module_absent` |
| poignée de session | `17v3` (`EntityHandle` d'`ecs.md`) | le monde de la piste ; périmée : `stale_reference` |

