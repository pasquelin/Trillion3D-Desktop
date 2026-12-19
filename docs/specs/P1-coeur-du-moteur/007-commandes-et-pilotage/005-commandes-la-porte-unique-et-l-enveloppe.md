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
6. clé de requête (rangée ici, lue plus tôt : juste après la validation des arguments de l'étape 4, avant l'estampille de l'étape 4 et la confirmation de l'étape 5) (un essai à blanc ne la lit pas) : une clé gardée rend son résultat ; une clé en vol rattache l'appel au premier, qui n'est pas rejoué, et le rappel reçoit sa réponse, sauf si un appel l'attend déjà sur sa connexion : il reçoit alors `busy` (§3.9.3) ; une clé inconnue quand toutes les places de la source sont en vol rend `busy` (§3.9.3) ;
7. mise en file selon la phase, exécution, résultat.

La copie appariée d'une action (`pair_copy`, option `paired-tracks`) n'entre pas par cette
porte : c'est un raccourci à l'intérieur du processus, pour une valeur déjà passée par elle
dans ce même processus (§3.16).

L'appel d'origine n'est **pas** visible du gestionnaire : le contexte ne porte ni la
surface ni le client. Une commande ne peut donc pas se comporter autrement pour une
personne et pour un agent (ce que deux actions de Trillion3D font, étude §3.1) ; seule
l'interface décide comment présenter un résultat.

- **Portées de l'appelant** : `ControlCtx::caller_grants(&self) -> Grants` dit ce que la source a le droit de faire (`admin()`, `approve()`, `grants(effect)`), comme `JobCtx::caller_grants()`. Un seul nom pour les deux contextes ; aucune portée passée en texte. Le site d'un appel (`CallSite`) copie les portées de la source (`Grants`, 4 octets) dans l'entrée de la file à l'acceptation : une commande appliquée plus tard, à la frontière ou à S2, sans sa source, les a encore. `ObserveCtx::caller_grants()` existe aussi : le plan d'un essai à blanc de `module.enable` suit la portée `admin` de son appelant. Les portées sont copiées dans chaque site d'appel (porte, frontière, S2, lot, travail). L'hôte des modules porte `caller_grants().admin()` dans sa demande d'allumage ; le bit « `admin` accordé » porte la portée réelle de l'appelant.

- **Portée `admin` d'un module** : `KnownModule` (`t3dd_base`) porte `switch_needs_admin: bool`, écrit par la liste générée depuis le catalogue. Une déclaration de commande porte `switches_module: Option<&'static str>`, le champ d'argument qui nomme le module (`module.enable`, `module.disable`, `module.reopen`). À l'étape 4, pour ces seules commandes, la porte lit le nom, cherche l'entrée de l'annuaire et rend `command.permission_denied` sans la portée `admin`. Aucun coût pour une autre commande.

#### 3.5.2 Enveloppe de résultat

Format `t3dd.result.v1`, identique sur toutes les surfaces :

| Champ | Sens |
|-------|------|
| `status` | `done` (effet appliqué), `unchanged` (rien à faire : l'état valait déjà la cible ; aucun pas, aucun événement, sauf, pour une commande dont la fin est un événement (`WaitOn::Ending`, §3.7.3), l'événement qui finit son attente, qui porte la marque « inchangé » : l'appelant qui attend sur l'événement n'attend pas en vain), `failed`, `pending` (travail de fond lancé, ou application différée au-delà de l'attente demandée ; pour une fin par événement, l'invocation, et l'aide nomme la commande qui relit l'issue, §3.7.3) |
| `result` | valeur typée selon le schéma de résultat ; pour une écriture : **l'état effectif après application**, relu, jamais la valeur demandée |
| `error` | `{code, message, hint?, field?, hint_command?, retryable, details}` |
| `invocation` | numéro d'appel de la session ; `request_key` rendue si fournie |
| `track`, `applied_at_tick` | la piste et le **numéro de pas** (`TickIndex`) avant lequel la commande a été appliquée (`frame.md` §3.7) ; jamais un indice d'image, qui dépend de l'écran |
| `stamp` | pour une commande `play = input` seulement (§3.16) : `{player, source, seq, target_tick, origin, late_by, state}` (`seq` : celui de l'émetteur, ou celui que le nœud 1 a posé) ; `late_by` dit de combien de pas l'application a suivi le pas visé (0 en solo) ; `state` vaut `authoritative` (appliquée par le monde qui fait foi : toujours le cas en P1) ou, en P9, `predicted` puis `confirmed` ; `null` pour toute autre commande |
| `undo` | `{document, step}` si un pas a été poussé ; `null` sinon, et `undoable: false` |
| `way_back` | pour une commande destructrice : `{kind: "step"}` ; `{kind: "command", command, args}` (l'appel qui remet ce qui a été retiré, ses arguments relus après application : la copie gardée, la valeur d'avant) ; ou `{kind: "none", reason, loses_work}`, la marque « ne peut pas être annulée » ; le même champ dans le plan d'un essai à blanc ; `null` pour une commande qui n'est pas destructrice |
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
| `busy` | file d'entrée pleine, table des demandes en attente pleine, ou trop de confirmations en attente, ou toutes les places de clés de la source en vol, ou un rappel d'une clé dont un appel attend déjà la réponse sur la même connexion ; `retryable: true`, délai conseillé dans `details.retry_after_ms` (`command.busy_retry_permille` du pas de la piste) |
| `timeout`, `cancelled` | attente bornée dépassée (le travail continue : `pending`) ; annulation prise en compte |
| `limit_exceeded` | taille de message, nombre d'éléments, budget |
| `link.interrupted` | le lien avec l'hôte est tombé pendant un appel qui écrit : rappeler avec la même clé de requête |
| `io_failed` | erreur d'entrée-sortie, avec sa cause |
| `not_sendable_from_system` | une commande de portée `global` (une écriture de réglage, par exemple) envoyée par un système. Refusée à la compilation par le type (§4) ; ce code couvre les chemins où le type n'est pas connu à la compilation (un identifiant de commande lu dans une donnée, du code de jeu rechargé) : « les réglages sont globaux et s'appliquent dans le lot de service ; un système ne peut pas en écrire un — passez par une donnée du monde » |
| `internal` | défaut du moteur ; un rapport est écrit au journal |

**Correspondance avec `EngineError` de `core.md`, sans allocation sur la frame**
(`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3, qui remplace la première forme : elle nommait un `MessageText` et un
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
(`deprecated`, avec son remplaçant), au moins jusqu'à la fin du chantier suivant ; les trois surfaces le disent : la description d'un outil MCP et l'opération OpenAPI (`"deprecated": true`, description ouverte par la même tête) nomment le remplaçant et l'échéance, comme le manuel UTCP ; un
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
- **Un gestionnaire de travail qui panique** ferme son travail en échec ; le registre répond à l'appelant et rend la place.
  - `Registry::step_job` joue le gestionnaire sous `std::panic::catch_unwind` (`AssertUnwindSafe`, le travail est emprunté, jamais déplacé). La panique devient l'erreur `internal` du pas (§3.5.3) : message bâti hors de la frame, avec le nom de la commande et le texte de la panique, lu par `t3dd_base::panic_text`. Le registre l'écrit une fois au journal, niveau `error`, domaine `command`, par `t3dd_journal::journal!`. `t3dd_command` dépend donc de `t3dd_journal` (couche 0, sans cycle ; dépendance interne, hors de `public-deps`, DEC-234).
  - Le chemin est celui d'une erreur rendue : l'écriture préparée est jetée (`clear_staged`), puis `close_job(…, JobState::Failed)` règle les opérations de stockage en vol, rend ce que la préparation a pris, rend la place et répond. `job.status` et `job.finished_kept` lisent l'échec. Un pas qui a paniqué n'est jamais rejoué. Aucun code d'erreur neuf. Rien d'alloué et aucun verrou quand rien ne panique.
  - `BackgroundRunner::handler_panicked(&self)` (corps vide par défaut) prévient le lanceur sur le fil de la panique, une fois, après la ligne du journal et avant `close_job` : il lâche ce qu'il en garde (la pile que le crochet de `t3dd_tasks` a rangée). Le lanceur ne reçoit ni texte ni charge.
  - Hors de cette règle : une panique du code du registre lui-même, ou du lanceur dans `BackgroundRunner::spawn`, est un défaut du moteur ; le travail est perdu avec elle.
  - **Une reprise qui panique rend ce qu'elle avait pris.** Tant que le code propre à la commande reprise peut paniquer (lecture des arguments, résultat par défaut, écriture des arguments en JSON), ce que la reprise a pris vit dans l'enveloppe du travail, jamais dans une variable locale. `CallSite::spawned` est donc `Option<&'a mut Option<SpawnedCall>>`, une case prêtée par celui qui joue l'appel (`run_step`, ou la porte pour un appel `immediate`) ; un lot et une frontière gardent `None`. Les arguments en JSON (`Registry::checkpoint_args`, privée) s'écrivent avant toute réservation de place qu'une variable locale tiendrait seule. `finish_job` rend la marque, le dossier adopté et son verrou, la place.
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

- **Un travail lancé par une commande** (écriture de `session.export_script` avec `path`, reprise par `job.resume`) porte sa propre invocation. La commande répond `pending` avec le numéro du travail ; le résultat vient par la fin du travail. Une invocation n'a jamais deux réponses.
- **Vie d'un point de reprise** : voir « Les points de reprise » ci-dessous.
- **Fin appliquée à la frontière** : la fin d'une commande globale s'applique au lot de service ; elle n'est pas refusée à l'inscription. Un `job.cancel` qui arrive après la pose de la fin répond `stopped: false` et l'état `finishing`, et la fin s'applique.
- `job.list` liste les travaux du processus, avec `state` et `cursor`. `job.max_running` borne la table des travaux (défaut : `command.inbound_capacity`) ; le compteur `lost_jobs` compte les travaux perdus.
- `BackgroundRunner::spawn` rend `Result<(), Box<SpawnRefused>>` : le travail refusé revient avec son erreur, pour rendre la place et répondre à l'appelant.

**Les points de reprise appartiennent à un processus.** Aucun partage fin entre processus : seul un verrou de dossier les départage.
- **Chemin** : `checkpoints/<jeton>/<commande>/<naissance:016x>-<travail>.ckpt`. La naissance, tirée une fois par travail, ordonne le ménage par âge. Le jeton est tiré une fois par registre : deux registres d'un même processus ne partagent jamais un dossier. Il est fait de deux tirages `t3dd_collections::drawn_bits()`, moitié haute puis basse, sans mélange avec l'horloge. Sur le web seul (`wasm32-unknown-unknown`), tant que l'hôte de l'export web ne donne pas l'entropie du navigateur (P8b), le jeton serait le même d'une exécution à l'autre d'une même préparation ; sans effet tant qu'aucune version web n'est publiée. Le point porte l'empreinte du catalogue et celle du projet. Il est effacé quand le travail finit ou est repris. `job.checkpoint_kept` borne ceux qui restent.
- **Verrou** : le registre prend `checkpoints/<jeton>.lock` au gel, une fois, avant tout travail, et le tient toute sa vie. Il le crée déjà pris (fichier temporaire verrouillé, puis renommé en `<jeton>.lock`). Aucun verrou par point, aucun délai de grâce. Sous Windows, si le renommage d'un fichier tenu ne garde pas son verrou, le repli ouvre `<jeton>.lock` en accès exclusif `[à vérifier sur la première machine Windows]`.
- **Dans un registre**, la table des travaux est la seule autorité. Une reprise vérifie l'adoption du dossier et marque le point « en reprise » dans une seule prise du verrou en mémoire, lit le point, change le travail en travail repris, puis efface le point (voir « Une reprise ne tient qu'une place »). Un refus ou une annulation avant l'effacement rend la marque : le fichier n'a jamais bougé. Une mort du processus laisse le point en place, reprenable. `job.resume` refuse avant tout fichier un chemin qui n'est pas `<32 chiffres hexadécimaux>/<commande>/<nom>.ckpt`. Un point repris qu'on ne peut pas effacer garde une marque « effacement raté » pour la vie du registre, avec l'avertissement `io_failed`.
- **Adoption** : seule une reprise adopte. Elle prend le verrou libre d'un dossier mort, marque les points repris, puis rend le verrou dès que rien n'est reprenable pour ce registre (jamais gardé pour un autre projet ou un autre catalogue). Un dossier dont le verrou est tenu n'est ni lu ni touché. Un dossier adopté n'est rendu que si aucun point n'y est marqué, ni en cours de marque. Le rendu qui attend le stockage appartient à l'appel qui le rend (`giving_back`) ; une annulation pendant l'attente rend le dossier à la fin du travail. Une erreur de rendu après un lancement réussi ou refusé est un avertissement.
- **`job.list {resumable: true}`** reste une lecture : il liste les points de ce registre et des dossiers au verrou libre, sans adopter ni effacer ; il saute un point introuvable.
- **Ménage et récolte** : le ménage ne touche que le dossier du registre et les dossiers adoptés, d'après la table. Il choisit et marque sous le même verrou que la reprise, décide une fois par point et garde sa décision dans le travail. Un pas rejoué repose chaque opération, lectures comprises (le journal de rejeu les rend dans l'ordre) ; seul le choix est gardé. Ses échecs ne font pas échouer le travail : la récolte suivante réessaie. La récolte, au gel et hors frame, lit sans verrou ; elle ne prend le `.lock` que d'un dossier vu sans `.ckpt`, relit sous le verrou, puis efface sous le verrou les temporaires d'écriture coupée, les `.lock` et `.new` libres, les sous-dossiers vides et le dossier. Un dossier qui garde un autre fichier garde son `.lock`. Le registre retient pour sa vie, dans un entier de 128 bits, les jetons vus avec des points, ceux au verrou tenu et les dossiers gardés ; le ménage ne les revisite pas, le gel suivant oui. Un essai de verrou ou un effacement qui échoue n'est pas retenu. Aucun verrou de récolte n'est tenu pendant une attente du stockage ni pendant la pause d'un travail. À sa fin, un registre dont le dossier n'a aucun `.ckpt` efface son `<jeton>.lock` pendant qu'il le tient. Cette fin fait des entrées-sorties : l'hôte détruit le registre hors d'une frame.
- **Fin d'un travail à points** (succès, échec, annulation) : c'est son dernier pas, par son journal de rejeu ; chaque opération de stockage attend sa réponse. Le point est effacé avant que la fin soit postée (aussi pour une fin appliquée à une frontière). Un travail refusé par l'exécuteur après un réveil passe par sa fin journalisée (`close_job`). Une commande à points ne change son résultat qu'une fois le point écrit.
- **Place réservée** : elle a un état à elle, caché de `job.list` et `job.status` jusqu'au lancement. Elle se consomme (`start` ou `give_back`, `#[must_use]`, champ privé) ; `RESERVED` → `Free` par un échange atomique qui vérifie l'état.
- `job.cancel` d'un travail parqué pose le drapeau et rend la tâche au lanceur : aucune opération de stockage sur le fil de l'appelant.
- La vie d'un point (écrit, pris, rendu, effacé, abandonné) est une table d'états dans le code ; chaque transition a son test, deux reprises simultanées comprises.
- **Une reprise ne tient qu'une place : le travail de l'appel `job.resume` est le travail repris.** Il garde un numéro, une case du tableau, une place comptée dans `job.max_running` et une place du lanceur, du début à la fin. `job.max_running` à 1 suffit donc à reprendre. Quand cette place est prise par un autre travail, `job.resume` répond `busy` avec le délai de sa piste (`command.busy_retry_permille`), sans rien marquer ni lire.
  1. **Premier passage** (fil d'une frame) : `job_resume` remplit la case et y écrit l'ordre de priorité de la commande que nomme le chemin (`SpawnedCall::band`, que `checkpoint_asked` connaît déjà). Le travail tourne dans la bande de la commande reprise dès son premier pas : celle d'une commande `background` cède à l'économie d'énergie, celle d'une commande `interactive` prend la bande de service. L'appel répond `pending` avec ce numéro. Sans case prêtée (un lot, une frontière), l'appel répond `no_source` avant de rien prendre.
  2. **Dans le travail de l'appel**, `resume_checkpoint` marque le point et adopte son dossier, lit le point (`ready_to_resume` refuse `invalid_arguments` un point dont la commande écrite n'est pas celle de son chemin), écrit ses arguments en JSON, puis range dans la case `ResumeStep::Ready(Box<ResumedJob>)` : commande, étape, état, arguments, enveloppe du travail repris (son invocation propre, tirée au premier passage, son origine, son auteur, ses portées). Les étapes de `ResumeStep` sont `Start`, `Ready`, `Clearing`. Une boîte par reprise, dans un travail, jamais dans une image.
  3. **Le changement**, dans `step_job`, quand le pas de l'appel finit sur `Ready` : la tâche prend la commande reprise, son enveloppe (numéro inchangé, case remise à l'étape `Clearing` avec la marque et le dossier) et un `JobControl` neuf (invocation, piste et portées du travail repris, jamais celles de l'appel ; `job.finished`, `job.paused` et `job.resumed` partent sous cette invocation). Le mot de commande et l'étape de la case du tableau changent aussitôt : `job.status` montre la commande reprise et l'étape du point avant le premier `progress`. La tâche rend `JobPoll::Continue`, dans la même place du lanceur ; rien n'est rendu ni compté de nouveau. `job.pause` est refusé (`invalid_state`) jusqu'au changement.
  4. **Étape `Clearing`, avant le premier pas de la commande** : elle efface le point, lève la marque, puis rend le dossier adopté (`give_back_or_warn`). Un point qu'on ne peut effacer reste marqué pour la vie du registre (`mark_unerased`) ; `command.io_failed` se pose dans l'enveloppe du travail, jamais dans les avertissements d'un pas, et part avec la fin. L'étape a un passage à elle : la case vidée, le journal de stockage est vidé et la tâche rend `Continue` ; le premier pas de la commande tourne au passage suivant, avec un journal neuf (le journal rejoue ses réponses par position, sans regarder l'opération). L'étape tourne sous la même prise des paniques qu'un pas : une panique ferme le travail en échec (`command.internal`, lanceur prévenu), le texte nomme l'effacement du point repris.
  5. **Qui rend quoi, une fois.** La place : `end_job`, à toute fin. La marque et le dossier : `finish_job` tant qu'ils sont dans la case ; après `Clearing`, la case est vide. Quand la fin de la commande reprise s'applique à une frontière, `finish_job` ne passe pas : l'étape `Clearing` lève elle-même la marque et rend le dossier. Un refus de la reprise (point déjà repris ou tenu `busy` ; périmé, illisible, introuvable ou d'une autre commande) ou une panique avant le changement finit le travail en échec ; `finish_job` rend la marque et le dossier, `end_job` la place. Une annulation avant l'effacement laisse le point reprenable. Une annulation pendant que l'effacement attend le stockage l'efface (`close_job` commence par `settle`, qui n'annule pas l'opération en vol). Un refus du lanceur porte sur le travail de l'appel, à la porte : le point reste, sans marque.
  - **Ce que la personne voit** : un seul numéro, celui de la réponse `pending`, que `job.status` montre sous la commande reprise ; `job.list` montre un travail ; un seul `job.finished`, sous l'invocation du travail repris ; `job.wait` et `job.cancel` sur ce numéro visent la commande reprise elle-même ; l'avertissement `command.io_failed` arrive avec la fin du travail repris ; une mort entre le changement et l'effacement ne laisse pas deux points pour un travail.
  - Coût : un pas d'un autre travail paie deux tests d'une `Option` (`Clearing` avant le pas, `Ready` après), sans allocation ni verrou ; une boîte et un passage de plus par reprise, jamais sur le chemin d'une image.

**Une commande globale préparée.** Le module qui sert un fichier ou une ressource à l'état du lot déclare `prepared_at_boundary = f` (`CommandDecl::prepared_at_boundary(f)`, `const fn`). `PrepareFn = fn(&dyn Reflect, &mut dyn Reflect, &mut ControlCtx<'_>) -> Result<Prepared, CommandError>`. La porte ne lance pas le travail : elle met la commande dans la file de la piste principale, et S2 joue la préparation avec ce que le lot prête.
- `Prepared::Answered(Applied)` : la préparation répond seule, sans travail. `Applied::Pending` y est refusé (`command.prepared_answer_invalid`) ; le message dit quoi répondre (`done` ou `unchanged`, démarrer un travail, attendre).
- `Prepared::Job(Box<dyn Any + Send>)` : le travail part de S2 avec cet **état remis**. `Prepared::Later` : la commande attend.
- **Permis** aux commandes globales `persist` et `destroy`, et à un travail de fond de toute classe. Refusé ailleurs, en phase `immediate` et avec `resumable = checkpoint` (une reprise sauterait la préparation), par la macro et par `check_decl`. `applied_at_boundary` est permis aussi à une commande `control` préparée, et à un travail de fond `control` seulement s'il est préparé.
- **L'état remis** voyage de la préparation au travail, puis à la pose, dans l'enveloppe, jamais par le résultat (`PersistCtx::handed`, `JobCtx::handed`, `EditCtx::take_handed`, `CallSite::handed`, `DestroyCtx::handed`). Il se vide quand l'appel est fini.
- **La pose a toujours lieu** pour une commande préparée qui en a une, même si le travail échoue ou est annulé. Elle reçoit l'issue (`EditCtx::job_outcome()`) et l'état remis, pour rendre ce que la préparation a pris ; l'enveloppe garde l'échec.
- **Attendre sans lancer de lot** (`Prepared::Later`) : la commande entre dans une liste d'attente de S2, dans l'ordre d'arrivée, bornée par la capacité de la file globale. Elle repasse en tête de chaque passe, et aussitôt après une pose qui a rendu quelque chose (`retry_due` : une fois avant la prochaine commande préparée, une fois en fin de passe, par un seul chemin de pose). Une préparation due passe avant une commande préparée plus récente, échéance passée ou non : une reprise coupée par l'échéance garde combien d'éléments de tête sont déjà relancés, et la commande plus récente attend dans une place de tête à part (`Registry::global_front`), servie la première à la passe suivante.
- **Poses en cours** : elles ont leur propre file (`Registry::poses`, servie en tête de passe), d'une place par travail de la table (`job.max_running` + `job.finished_kept`). Une pose n'est jamais perdue parce que la file globale est pleine.
- **Relevé** : une commande préparée reçoit son rang, son entrée au relevé et son `command.applied` à sa préparation, une seule fois (drapeau `recorded`, distinct de « compté dans `deferred_by_budget` »). `command.applied` porte sa phase (frontière de la piste principale, ou S2) ; le rang se compte par phase. Une préparation qui échoue est relevée avec son issue : un seul `command.applied` par appel.
- **Un travail préparé** se prépare une fois (place prise, enveloppe, état remis) et passe à l'état visible `running`, avant que son numéro soit donné ou qu'un `pending` sorte. Il ne se lance (`spawn`) qu'après la sortie de son `pending`. File de sortie pleine, il reste préparé dans `Registry::held_starts` (une place par travail, jamais pleine) ; rien n'est refait ni alloué à chaque passe, et sa place compte dans `job.max_running`. S2 n'envoie jamais un `pending` de commande préparée par `deliver` : les réponses d'une même invocation sortent dans leur ordre par un seul chemin.
- **Attente d'un appelant** (`wait_ms`) sur une commande préparée : elle rend la réponse finale, travail fini et posé, dans la limite du délai. L'appelant attend sur son invocation et ne prend pas de place de travail à la porte ; la place se prend à S2, dans l'ordre d'arrivée, quand le travail démarre. Tant que le travail n'a pas démarré, un `pending` ne porte pas de numéro. Si le travail démarre après l'échéance, l'appelant reçoit un second `pending` avec le numéro, puis la réponse finale par `job.wait`. L'état de l'attente tient dans un seul mot atomique (en attente, démarré avec son numéro, échéance répondue, fini), changé par comparaison-échange, sauf « fini », écrit directement : aucun `pending` n'arrive après la réponse finale. Un refus à la porte (`busy`, piste inconnue) retire l'attente aussitôt. Les avertissements de la préparation passent dans la réponse finale.
- **Essai à blanc** : mêmes étapes. La préparation ne prend rien et ne pose rien : elle valide (`try_*` côté réglages) et répond comme elle répondrait (`CallSite::dry_run()`, `EditCtx::dry_run()`, `JobCtx::dry_run`). `replace_files` ne touche aucun fichier et rend ce qu'il aurait écrit (`WrittenFiles::dry_run`). Un travail lancé en essai ne change aucun fichier : son journal de stockage refuse toute écriture, renommage et effacement. Le plan est le `#[plan]` joué à S2 sur l'état prêté, plus une ligne par fichier que le travail aurait écrit, leur somme dans `bytes_written`, `starts_job: true`.

- **Annulation et lanceur** : `BackgroundRunner::cancelled(&self, job: JobId)` (corps vide par défaut) est appelé par `Registry::cancel_job` une fois l'annulation faite. Le lanceur de `t3dd_tasks` y appelle `Scheduler::command_job_cancelled`.

- **État d'un travail** : il change par une seule opération atomique. `job.paused` et `job.resumed` (sujets du socle, §9.1) partent à la pause et à la reprise, seulement sur un vrai changement d'état : un réveil arrivé en retard ne reprend pas un travail remis en pause. Le pas d'un travail lit son état avant de tenter de le changer (l'échange atomique ne se tente que si l'état lu est « en pause »). Le rangement d'un travail relit l'annulation comme il relit la pause, pour une pause seulement : un travail en pause, que personne ne réveille, ne reste pas en pause et ne garde pas sa place quand l'appelant le croit annulé ; un travail qui attend son stockage est réveillé par lui et voit alors l'annulation. La marque « réveillé par le stockage » ne s'écrit que si elle est levée. Le croisement entre un rangement et une demande (pause, réveil, annulation) est garanti par le langage, pas par le processeur (DEC-148) : celui qui range écrit la tâche puis relit la demande, celui qui demande écrit la demande puis cherche la tâche ; une barrière complète sépare l'écriture de la relecture des deux côtés, ou les quatre opérations sont dans l'ordre le plus fort. Coût : une barrière par rangement et par demande, rien sur un pas où rien ne change.

**Réponse gardée par un gestionnaire.** Un gestionnaire peut garder sa réponse et la rendre plus tard, à la frontière de sa piste.
- `CallSite::hold_answer(&mut self) -> Result<HeldCall, CommandError>` : l'enveloppe part `pending`, relevée à son rang, marquée « la réponse suit » (`answer_follows`). `Envelope::hand_over` donne l'enveloppe neuve, qui garde les arguments et le résultat que le gestionnaire rend ensuite, et qui attend dans la table des appels gardés de la piste. `HeldCall` (`Copy`, champs privés) est le reçu. Refus : table pleine (`command.busy`, `retryable` ; un module peut le rendre sous son propre code, la boucle : `frame.control_in_progress`) ; essai à blanc (rien n'est gardé, le plan dit ce qui serait fait).
- **Places** : celui qui ouvre la table d'une piste dit combien de places gardées il lui faut (`held_places`), réservées à l'ouverture, en plus de celles du changement de joueurs daté. La boucle en demande `LOOP_HELD_PLACES` (2) : un contrôle en cours, et celui qui l'arrête. Le registre ne connaît pas la raison.
- `TrackCommands::answer_held(&mut self, held: HeldCall, end: HeldEnd<'_>) -> Result<(), CommandError>` est appelée sur la frontière de la piste qui garde l'appel, quand le propriétaire de la frontière le veut, au rang d'une fin de travail appliquée (après les commandes des systèmes, avant celles des surfaces). `HeldEnd` porte l'issue (`Done`, `Unchanged`, `Failed(EngineError)`) et une fonction qui écrit les valeurs finales dans le résultat gardé. La fin est relevée à son rang et mise en sortie, une seule fois ; plusieurs fins à la même frontière sont relevées dans l'ordre des appels. Un reçu inconnu ou déjà rendu échoue (`command.internal`). Une table rouverte ou fermée rend ce qu'elle gardait (`failed`, le code dit pourquoi). Coût : une allocation par réponse gardée, aucune sur une frontière sans appel gardé ; aucun verrou.
- **`GateHost` garde une réponse marquée jusqu'à sa fin, dans une borne** : le routeur ne remet pas une enveloppe qui porte `answer_follows` ; la place reste en attente de la même invocation, et `GateHost` inscrit sur la source une attente de cette invocation (`WaitOn::Held`, sans fil bloqué, comptée parmi `command.max_waiting_calls`) dont l'échéance est l'instant d'arrivée plus `job.wait_max_ms`. L'enveloppe de fin est remise à l'appel ; l'attente est retirée (`CallSource::drop_wait`). À l'échéance, l'appel reçoit l'enveloppe marquée, sa marque retirée (`pending` : l'action continue, sa fin est relevée et dite par les sujets du module) ; la place est rendue ; l'enveloppe de fin venue ensuite suit la règle d'une enveloppe sans appel. Un appel annulé par son client, ou dont la connexion est perdue, rend sa place et son attente tout de suite ; le travail n'est pas défait.
- **État du propriétaire de la frontière** : `BoundaryInput` porte `owner_state: Option<&'w mut (dyn Any + Send)>` (la boucle y passe la cellule de contrôle de la piste). La fonction qui joue les commandes envoyées par les systèmes le reçoit de même. `ControlCtx::owner_state` et `ObserveCtx::owner_state` (pour un plan) le rendent ; ailleurs (S2, une tâche de fond, la porte, l'hôte d'essai) il est absent. `t3dd_command` ne connaît pas le type et ne le garde pas.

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

- `args` de `command.call` et de chaque étape est un objet JSON, dans le schéma comme à la porte ; un texte est refusé. `run_batch` n'a pas de `dry_run` par étape : l'essai à blanc de la requête vaut pour tout le lot.
- Un lot `atomic` refuse au contrôle un pas qui ne s'annule pas (commande de contrôle, commande externe). Sans `atomic`, une commande externe est refusée au contrôle tant que `run_step` ne la joue pas.

- Un pas de `command.run_batch` refuse une commande `Phase::Immediate` : elle se joue sur le fil de l'appelant, jamais à une frontière.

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

- **Trou signalé une fois** : une perte dans un anneau est une marque numérotée à sa place ; chaque lecteur la rencontre une fois (pertes au-delà de ce qu'il a déjà vu). Une attente ne se réveille que si le niveau a passé son curseur.

- **Pertes comptées** : un lecteur dont le curseur est sous le plus ancien événement gardé reçoit un trou pour le sujet. La marque de pertes porte le total cumulé. Un abonnement ne reçoit pas les pertes d'avant lui. Le nombre de pertes est exact pour un abonnement ; pour `event.read` sans abonnement, c'est une borne haute (au plus ce que l'anneau a écrasé, au plus l'écart de numéros), exacte quand le sujet est seul à émettre. Une marque de pertes écrasée ne compte pas comme un événement perdu.

- **Attente sur des sujets** : un gestionnaire `observe`, `immediate` rend, au lieu de sa réponse, une attente par `ObserveCtx::wait_on_topics(&mut self, wait: TopicWait<'_>) -> Result<Applied, CommandError>`. `TopicWait` porte `topics: &[TopicId]` (résolus une fois par le module), `wait_ms`, `args: TopicWaitWords` (`[u64; TOPIC_WAIT_WORDS]`, `TOPIC_WAIT_WORDS` = 4, `Fixed (format)`) et `condition: &'static dyn TopicCondition`. `TopicCondition: Sync` a `holds(registry, args) -> Option<TopicWaitWords>` (juge sur l'état publié du module), `met(registry, event, args) -> Option<TopicWaitWords>` (juge sur un événement ; le registre permet de rejuger par `holds` sur un événement de publication, comme la boucle le fait sur `frame.state_published`), `nudge(registry)` (corps vide par défaut : ce que le module fait pour publier de nouveau son état quand une attente vient de s'inscrire sans que sa condition soit vraie ; la boucle y pose son bit de demande et réveille son conducteur) et `answer(found, lost, registry) -> Box<dyn Reflect + Send>` (fait la réponse ; `found` absent : non atteinte). L'attente répond au délai avec `reached: false`, jamais faux.
  - **Inscription dans un seul ordre** : l'attente se compte parmi les lecteurs de chacun de ses sujets (compte que lit `emit`, avancé par une opération `SeqCst` ; la file du sujet est créée au premier lecteur), puis parmi les attentes du tri (`WaitCounts`), lit le niveau du tri (`looked`), puis seulement appelle `holds` ; vraie, elle répond tout de suite et se décompte ; sinon elle appelle `nudge`. Aucune barrière `SeqCst` de l'attente, aucune chez le module : la justesse vient de la publication que `nudge` demande (une émission placée entre la lecture et le compte est rattrapée par elle). Coût : hors de toute frame ; par attente qui n'est pas vraie tout de suite, ce que fait `nudge`.
  - **Service** : le tri réveille le point d'entrée pour un sujet qu'une attente compte. L'attente lit les événements de ses sujets après `looked` et les juge par `met` ; un trou la fait juger par `holds` ; au délai, elle juge par `holds` avant de répondre (`reached`, `lost` les événements perdus). Elle se décompte quelle que soit sa fin. Un appelant qui ne peut pas attendre (`caller_may_wait` faux) ou `wait_ms` nul reçoit la réponse de `holds` tout de suite.
  - **Bornes** : `wait_ms` est ramené à `event.read_wait_max_ms` ; le nombre d'attentes est borné par `command.max_waiting_calls`, par source (table pleine : `command.busy`). Une attente n'est pas un abonnement : `event.max_subscriptions` ne compte que les abonnements, sur un compte à part de celui des lecteurs ; `emit` lit toujours un seul compte.
- **Attente qui finit sur un événement** (`WaitOn::Ending { ending, decl, done, failed }`) : une commande dépose une demande ; un module l'applique plus tard (l'hôte des modules, au nœud S3). Le module seul écrit l'**issue** de la demande, puis émet l'événement de fin. L'attente lit la fin sur l'issue, jamais sur l'événement seul. Une issue écrite avant l'inscription est trouvée, sans réveil perdu. Le sujet d'un événement est le premier mot du contenu (`payload[0]`) ; pour un événement `module.*`, le rang du module dans la table des modules présents. L'attente ne prend aucune place d'abonnement (une table d'abonnements pleine ne la fait pas répondre `pending`).
  - **Déclaration** : `#[command(…, ending(done = "module.started", failed = "module.start_failed", answer = SWITCH_ANSWER, after_pending = "module.get_switch_outcome"))]` remplit `CommandDecl::ending: Option<&'static EndingDecl>`. `EndingDecl { done: &'static str, failed: Option<&'static str>, answer: &'static dyn EndingAnswer, after_pending: &'static str }` ; les sujets sont résolus en `TopicId` au gel. `Ending { invocation, subject: u64, noted: u64 }` est `Copy` ; `noted` est le reçu que le module a rendu au dépôt, sur un mot (hôte des modules : rang de la place de la demande sur 16 bits, compte d'usage sur 48 bits).
  - **`EndingAnswer: Sync`** : `answered(&self, registry, &Ending) -> bool` dit si l'issue est écrite, en lisant l'état publié du module (comme `TopicCondition::holds`) ; `answer(&self, registry, &Ending, event: Option<&EventRecord>, result: &mut dyn Reflect) -> Result<Applied, CommandError>` bâtit la réponse finale depuis l'issue (`Done` avec le résultat, `Unchanged`, ou l'erreur avec son code stable) ; si l'issue n'est plus lisible (anneau recouvert), `answer` répond depuis l'événement et le dit (`details.outcome_overwritten`) ; `ended(&self, registry, &Ending)` est appelé **exactement une fois** à toute fin de l'attente (réponse, `pending` à l'échéance, annulation, connexion perdue, fin de la source, appelant qui ne peut pas attendre, attente nulle) et rend ce que le module tenait pour cette lecture (l'hôte des modules : la place de la demande). Une commande qui a appelé `end_on_event` reçoit toujours son `ended`, même quand la porte répond `pending` sans inscrire d'attente.
  - **Passage du numéro noté** : après son dépôt, le gestionnaire appelle `ControlCtx::end_on_event(&mut self, subject: u64, noted: u64) -> Result<Applied, CommandError>`. Il range `Ending` dans le site de l'appel et rend `Applied::Pending` ; une commande sans `ending` est refusée (erreur interne `command.ending_undeclared`). La porte voit `Pending` avec une `Ending` rangée et pose l'attente au lieu de répondre.
  - **`unchanged`** : pour une commande dont la fin est un événement, « rien à faire » se dit aussi par l'événement qui finit l'attente (`module.started` « était en marche », `module.stopped` « n'avait pas tourné »), avec la marque « inchangé » dans son contenu. La réponse finale reste `unchanged`, bâtie par la commande.
  - **Ordre exact, deux barrières** : chacun écrit, passe une barrière `SeqCst`, puis lit ce que l'autre écrit ; le modèle mémoire de C++20, que Rust reprend, garantit qu'au moins un des deux voit l'écriture de l'autre. *Attente* (fil du point d'entrée, hors de toute frame) : (1) elle se compte parmi les lecteurs de `done` et de `failed` (compte que lit `emit`, avancé par une opération `SeqCst` ; file du sujet créée au premier lecteur) et parmi les attentes du tri (`WaitCounts`) ; (2) barrière `SeqCst` ; (3) lecture du niveau du tri (`looked`) ; (4) `answered` : vrai, elle appelle `answer` sans événement et répond ; faux, elle attend ; (5) à chaque événement de `done` ou `failed` qui porte son invocation et son sujet, lu après `looked` : `answered`, puis `answer` avec l'événement ; un trou d'événements : `answered`, puis `answer` si vrai ; (6) à l'échéance (`wait_ms`, borné par `job.wait_max_ms`) : `answered` une dernière fois ; vrai, la réponse ; faux, `pending` avec l'invocation. *Module* : (a) il écrit l'issue dans son état publié (écritures `Release`) ; (b) barrière `SeqCst` ; (c) il émet l'événement de fin. Le registre donne `Registry::emit_after_outcome(&self, topic, track, tick, invocation, payload) -> bool` (la barrière, puis `emit`) : un module dont une commande déclare `ending` émet ses événements de fin par elle. Sans les deux barrières, l'attente peut lire l'anneau avant l'issue pendant que le module lit le compte des lecteurs avant l'inscription : aucun événement n'est écrit et la réponse est perdue. Cette attente garde donc les barrières que l'attente sur des sujets a retirées : l'issue est écrite une fois, par un seul écrivain, et rien ne la republie.
  - **Aide de `pending`** : à l'échéance, `pending` porte l'invocation, que `module.list_changes` et les événements nomment (aucun travail du registre n'est en cours). La commande qui déclare `ending` nomme dans `after_pending` celle qui relit l'issue (`module.get_switch_outcome` pour `module.enable`, `module.disable` et `module.reopen`) ; la porte en fait le `hint_command` de l'enveloppe `pending`, avec l'argument `invocation` rempli, et l'aide en mots (« the outcome is read by … »). Le gel vérifie que cette commande existe, qu'elle est `observe` et qu'elle prend un argument `invocation`. Rien n'est en dur dans le registre : une commande sans relecture n'a pas d'aide.
  - **Coût** : côté attente, une opération `SeqCst` par sujet et une barrière par inscription, hors de toute frame ; côté module, une barrière par issue écrite (une fois par demande) ; `emit` inchangé (une lecture atomique quand personne n'écoute) ; rien pour une commande sans `ending` ; aucune allocation (`Ending` est copiée, de taille fixe). Le modèle `loom` (`ending_wait_never_loses_an_answer`, 017) tourne sur le vrai code : le trait `EndingAtomics` (`src/events.rs`), que le moteur prend avec les atomiques du matériel et l'essai avec celles de `loom`, couvre `count_ending_reader` (côté attente : compter le lecteur, la barrière) et `listened_after_outcome` (côté module : la barrière, la lecture des lecteurs), qu'appellent l'inscription de l'attente et `emit_after_outcome`. `loom` tient `SeqCst` pour `AcqRel`, d'où la preuve sur les deux barrières seules.
  - **Règles de déclaration** : une commande qui déclare `ending` est `control`, de portée `global`, `phase = immediate` ; la dérivation la refuse sinon, et l'inscription aussi (`command.declaration_invalid`), comme une relecture absente, une relecture dont `invocation` n'est pas un entier de 64 bits, ou un sujet que nul ne déclare. Raison : la porte ne voit la réponse du gestionnaire que pour une commande jouée sur le fil de l'appelant ; la demande déposée est celle de l'hôte, d'aucune piste. `module.enable`, `module.disable` et `module.reopen` sont donc `scope = global, phase = immediate`. Le `static` que la dérivation écrit pour `ending(…)` s'appelle `__T3DD_ENDING`.
  - **`ended`, une fois, même quand l'attente part sans le registre.** L'attente rend sa place de lecteur et dit sa fin en partant (`Drop`) : la fin due entre dans une liste du registre (`EndingsOwed`), sous un verrou pris seulement quand une fin est due (une lecture atomique sinon). Une fin due est un travail du nœud S2 : `global_work` la compte, et chaque passe de S2 vide la liste avant de lire ses files. Une attente qui part sans le registre (`CallSource::drop_wait`, une source lâchée sans `end_source`) réveille le service comme tout travail de S2 ; celle que le registre laisse partir (`service_waits`, `wait_for_ending`, `end_source`) ne réveille rien, et le registre vide la liste aussitôt. La porte (en tête de `Registry::call`) et `Drop for Registry` la vident aussi. La liste se vide par échange avec une liste gardée, et aucun `ended` n'est appelé sous un verrou. Une attente qui survit à son registre part sans prévenir son module : sans effet, car le module part avec le registre où il publie son état.
  - **Champs de l'aide de `pending`** : trois champs de premier niveau de l'enveloppe, seulement quand l'aide existe (`Envelope::after_pending`) : `hint` (« the outcome is read by … », marqué non fiable `x-t3dd-untrusted` au schéma), `hint_command`, `hint_args: {"invocation": "<numéro>"}`. Le numéro est `InvocationId::number()`, le même que prend `module.get_switch_outcome`. L'aide se renvoie telle quelle ; le nom de l'argument (`invocation`) s'écrit une fois, au registre, et le schéma le reprend.
  - **Cas limites** : un sujet sans place d'anneau (`event.ring_capacity` à 0) n'a pas de file ; l'attente répond à son échéance par `answered`. Un événement qui porte l'invocation et le sujet de l'attente appelle `answer` avec cet événement, sans redemander `answered`. La lecture des événements avance page par page (la page d'`event.read`, `event.read_limit` lu en un mot atomique) selon le drapeau « page pleine » que rend `read_events`, jamais selon le nombre d'événements rendus. Une réponse finale `pending` rendue par `answer` est une faute du moteur (`command.internal`) ; la réponse de fin porte la piste de l'appel. Une source dont les attentes sont pleines (`command.max_waiting_calls`) reçoit `pending` avec l'aide, non `busy` : la demande est déjà déposée, `busy` ferait déposer une seconde demande ; le module reçoit `ended` aussitôt. `Registry::subscribers(topic)` compte les **lecteurs** (abonnements et attentes de fin), le compte que lit `emit` ; `topic_decls()` rend les **abonnements**, ce que borne `event.max_subscriptions`.

- Le tri des événements réveille le point d'entrée seulement s'il a numéroté un événement d'un sujet qu'une lecture attend : chaque attente d'événements se compte sur ses sujets tant qu'elle vit et rend son compte quelle que soit sa fin. Le tri écrit son niveau puis lit les comptes ; l'attente se compte puis lit le niveau, dans un seul ordre total : l'un des deux voit l'autre. Une attente garde un seul niveau (jusqu'où elle a regardé) ; un tour du routeur la saute tant que le niveau n'a pas dépassé cette valeur et que son échéance n'est pas passée. Rien de plus à la publication d'un événement.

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

- **Table des gestes** : elle a des places pour la borne maximale de `gesture.max_open`. Un changement du réglage ne retaille jamais ce que lisent les lecteurs.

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

- `history.list` et `history.get` se jouent au nœud 1, qui tient l'historique. `history.undo {group}` lit le genre du groupe (lot ou geste) : il n'a pas d'argument `gesture`.
- **Défaire un pas d'agent refusé** quand un geste d'une personne a fondu en dessous une modification plus récente du même champ : `history.selective_undo_blocked`. La valeur d'avant le pas d'agent effacerait le travail de la personne.
- Un document perd sa part de `history.max_total_bytes` par `Registry::hold_history_share` (nœud S5) ; `Registry::announce_replacement` émet `command.catalog_changed`.

- Lots et gestes tirent leur numéro de groupe d'un seul compteur : un numéro désigne un seul groupe. `history.undo {group}` le cherche dans tous les documents, pas coupé compris.
- Une annulation vérifie tout avant de défaire le premier pas. Un pas couvert par un geste n'est pas refusé quand le pas qui le couvre est défait par le même appel.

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

- **`script.run` au rythme `recorded`** : quand la ligne suivante est à venir et qu'aucune réponse n'est attendue, le travail dort jusqu'à son instant (`JobCtx::sleep`). Il ne répond jamais `Continue` à vide. Un travail annulé ou fini retire sa boîte de réception.
- Les points de contrôle sont comptés dans `unchecked_checkpoints` tant qu'un travail n'a pas l'empreinte du monde.
- Un script lu depuis un chemin refuse une ligne qui attend une confirmation : personne ne peut la donner. `Registry::admit_scopes` vérifie, par ligne et avant le départ, la classe et la portée `admin` seulement.
- `ExportResult.lost_calls` est un maximum : l'anneau ne garde rien d'un appel perdu, donc pas sa source. Le résultat de l'écriture avec `path` rend l'identifiant du travail.

- `ExportResult.lost_calls` vaut 0 seulement quand `from` est **après** le pas du plus ancien appel gardé (plusieurs appels partagent un pas).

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

