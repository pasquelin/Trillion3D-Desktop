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
3. disponibilité : module éteint (`module_off`), qui démarre (`module.starting`), bloqué
   (`module.blocked`, sauf `answers_blocked`), capacité de l'hôte (`unsupported_in_mode`,
   sans celles que donne le module d'une commande `allow` qui n'est pas allumé), condition
   dynamique déclarée (`unavailable`, avec la raison et la commande qui débloque). Une seule
   règle, `Registry::refusal_of`, que lisent la porte et `command.list` ;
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

- **Promis, pas encore dans le code : le câblage de la portée `admin` d'un module.** (a) La statique `ADMIN_SWITCHED` que la liste générée écrit à côté de l'annuaire des modules ne s'écrit pas encore : `crates/t3dd_project/src/generate.rs` ne la génère pas, et seuls `tests/gate.rs` et une doc de `registry.rs` la nomment. Sans appelant, elle donnerait un avertissement « never used » dans chaque jeu généré. Sa génération part avec le lot de la façade qui la câble (`EngineBuilder::modules`, le `main` du gabarit de jeu de `crates/t3dd_project/src/create.rs`, `examples/p1-simulation` régénéré dans le même commit), avec l'essai de la liste générée. `RegistryBuilder::admin_switched` existe. D'ici là, la vérification de la porte ne joue pas dans le moteur, et l'hôte refuse lui-même, avec le même code, la bascule d'un module `admin` par un appelant sans la portée. (b) `module.reopen` n'existe pas encore : `switches_module` est posé sur `module.enable` et `module.disable` seulement ; le lot de réouverture des modules le pose sur `module.reopen`. L'essai `switching_an_admin_module_follows_the_scope_of_its_caller` joue le refus sans `admin` et le dépôt avec.
- **Les arguments typés** (`CallArgs::Value`, `CallArgs::Lent`) sont vérifiés à l'étape 4 comme le JSON, avant leur copie, par `t3dd_reflect::check_fields_bounds` : chaque champ contre ses bornes, un flottant non fini refusé, `invalid_arguments` avec le chemin et la plage. Aucun champ d'arguments n'admet l'infini (JSON n'en a pas). Les deux chemins refusent les mêmes valeurs avec la même erreur, le même chemin et le même texte, sans quoi le rejeu d'un geste (depuis son JSON) casserait PIL-8 :
  - le rang de l'élément d'une liste et celui de la variante d'une énumération entrent dans le chemin (`#4/1`, `#6/1/0`) ; le champ d'une enveloppe (`Meters`, `Ticks`) prend le pas 0 ;
  - une liste trop longue vérifie ses éléments jusqu'à sa longueur maximale, puis refuse le premier en trop (`TooLong`) ;
  - un code temporel doit avoir un texte relisible (`Timecode::check_text_form`, sans écrire de texte) et tenir dans son format, un format voisin se vérifiant à la fin du composite ;
  - une valeur plus profonde qu'un chemin n'atteint est refusée `PathTooLong` ; le chemin n'est bâti qu'au refus ; à la congélation, une commande dont un chemin d'arguments ne tient pas est refusée `command.declaration_invalid` (`check_field_paths_fit`) ;
  - à la congélation, `holds_bounds` dit si le type porte une borne, une longueur, un motif, un format de code temporel, un flottant, une position ou une récursion ; sans aucun, les arguments typés ne sont pas parcourus (`args_bounded`) ;
  - `check_bounds` et `check_bounds_keeping_infinities` ne changent pas (le monde et les réglages les emploient). L'essai `a_value_read_and_a_value_given_typed_meet_the_same_refusals` passe une quarantaine de valeurs mutées par les deux chemins.
- **L'ordre de la clé de requête** (§3.9.3) est gardé : les arguments sont lus et vérifiés (type, bornes, vérification de la commande, interrupteur d'un module) avant la clé. Seule la copie des arguments typés dans l'enveloppe (`copied_args`, dans `finish_check`) attend la lecture de la clé : un appel joint par sa clé, ou répondu par l'enveloppe qu'elle garde, ne copie rien.
- **Appel local sans allocation** (un geste continu de l'éditeur appelle à chaque image, sur le fil de sa fenêtre). L'appelant prête ses arguments : `CallRequest::lent(name, &'a dyn Reflect)` (`CallArgs::Lent`) ; la porte les copie par `copy_value`, dont une feuille se copie par `clone_from` (un texte réemploie sa capacité). `CallRequest::value` et `json` restent.
  - **Réserve d'enveloppes par source** (`EnvelopeReserve`, dans `CallSource`) : au plus `command.local.envelope_reserve` enveloppes rendues par l'appelant (`CallSource::give_back`), chacune gardant les boîtes de sa dernière commande (arguments, résultat, défaut du résultat fait une fois), dans `kept` (`KeptBoxes`) jusqu'à la fin de la porte (`finish_check`). **Prise**, après l'étape 1 : une enveloppe de la même commande ; sinon, tant que la réserve n'est pas pleine, aucune (la porte en fait une neuve, qui revient à la réserve : chaque commande d'un geste finit avec la sienne) ; sinon, la plus ancienne rendue d'une autre commande. Un nom inconnu ne prend rien. Une prise sans enveloppe de la même commande compte « manquée ». **Remise à neuf** sans allocation : chaque champ reprend la valeur d'`Envelope::new` ; le résultat reprend son défaut ; les arguments sont écrasés par la copie. Une boîte d'arguments qui refuse la copie cède la place à une neuve. Les boîtes reviennent aussi sur les chemins qui s'arrêtent tôt (clé de requête, refus après la lecture des arguments, refus avant l'étape 1).
  - **Remise** : une réserve pleine lâche son enveloppe la plus ancienne et garde celle qui revient ; une enveloppe d'une autre source est lâchée ; les deux se comptent (`reserve_dropped`), sans assertion. `CallSource::reserve_counts() -> ReserveCounts { kept, hits, misses, dropped, args_not_kept }` rend une copie des comptes.
  - **Source qui ne rend rien** (lien, MCP, UTCP, scripts, rejeux) : réserve vide, un mot lu par appel (`EnvelopeReserve::is_made`) ; le réglage n'est lu que pour une réserve faite ; rien ne change pour elle. La réserve se fait d'avance par `CallSource::reserve_envelopes(&mut self, registry)` (l'éditeur l'appelle à l'ouverture de ses sources) ; sinon la première remise fait une place et l'appel suivant porte la réserve à sa valeur (`EnvelopeReserve::follow`). Quand le réglage vaut 0 sans `reserve_envelopes`, la première remise garde une enveloppe, lâchée et comptée à l'appel suivant.
  - **Journal des arguments écrit en place, par un écrivain qui n'échoue jamais** : `ArgsLog::write_with(capacity, args) -> ArgsRef`, en trois passes du même sérialiseur. (1) Compter les octets (`ByteCounter::unbounded()`, qui répond toujours `Ok`). (2) Placer, la longueur connue avant toute écriture : un appel vide ou plus grand que l'anneau n'est pas gardé (`ArgsRef` vide), sans rien écrire ni toucher ; une queue trop courte est laissée, l'appel commence le tour suivant. (3) Écrire dans la place exacte par un `ArgsSlot` (`io::Write` sur la tranche), qui retient un manque au lieu de le dire en erreur ; s'il en retient un, l'appel n'est pas gardé. Les octets sont ceux de `serde_json::to_vec` : le relevé, `session.export_script`, les clés de requête gardées et le rejeu lisent les mêmes (PIL-8). Une erreur du sérialiseur au premier passage laisse l'appel appliqué, son `ArgsRef` vide, et compte `args_not_kept`. L'anneau d'une source qui garde des enveloppes est fait entier avant le premier appel (`vec![0; capacité]`, jamais un `resize` pendant un appel) ; celui des autres grandit comme avant. Une commande à arguments imbriqués garde son passage par `serde_json::Value`. `#[reflect(skip)]` est refusé sur un champ d'arguments ou de résultat (la boîte gardée est écrite par une copie qui parcourt les champs) ; seul le premier niveau est vu.
  - **Coût** : zéro allocation par appel pour une commande `alloc_free` à arguments qui ne grandissent pas, une fois chaque commande du geste dans la réserve. Reste : la recherche du nom, au plus la réserve en comparaisons, la copie, deux passages JSON, la remise à neuf, le dépôt. Mémoire par source qui garde : au plus la réserve en enveloppes (616 octets plus 48 de `KeptBoxes`, plus trois boîtes par commande) et l'anneau entier (`session.args_log_bytes`, 4 Mio à zéro : paresseux sur macOS et Linux, engagé dès l'allocation sous Windows). Conçu, non mesuré, hors macOS.
- **Source locale** : une source du même processus qui reçoit ses réponses à part de la file commune, que lit le lien (sans elle, les réponses de la fenêtre de l'éditeur seraient perdues). `Registry::open_local_source(&self, origin, grants, author: (AuthorKind, u32), wake: Box<dyn ServiceWaker>) -> Result<LocalSource, CommandError>`. L'index des places se fait au gel (`command.local.sources_max` mots) ; une place reçoit à l'ouverture seulement (DEC-101) sa file de réponses et son débordement, chacun de `command.local.answers_capacity` enveloppes, avec son réveil et ses comptes. Le numéro d'une source locale est `LOCAL_SOURCE_FIRST + place` (`SourceId::ENGINE.number` moins 64, hors de la plage de `take_source_number`). Sans place libre : `command.limit_exceeded`, le réglage et sa valeur dans les détails. Un registre qui n'est pas celui de l'ouverture : `command.invalid_state`.
  - `LocalSource` tient la `CallSource` (sa réserve), sa place et sa génération. Elle offre `call(&mut self, registry, CallRequest) -> CallTicket`, `next_answer(&mut self, registry) -> Option<Box<Envelope>>` (sa file, puis son débordement, chaque réponse passée par `Registry::taken`), `give_back` et `close(self, registry)` (`end_source`, la place rendue, sa génération monte ; une réponse encore en route pour l'ancienne génération est lâchée et comptée).
  - **Une place de réponse est réservée pour chaque réponse promise** (un compteur atomique contre la capacité). À la porte, avant le dépôt, et pour un appel vivant seulement (`run` 0 : un rejeu ne réserve rien, sa réponse va à la boîte de son script), la porte réserve une place pour la réponse, plus une si l'appel attend une personne, une s'il peut lancer un travail (`Entry::Persist`, `Entry::Background`, travail de fichiers), une s'il peut finir sur un événement (`EndingDecl`). Le nombre de places encore tenues voyage dans l'enveloppe (`local_promised`, un octet). Sans assez de places : `command.busy`, le délai d'un pas conseillé, rien déposé. Une réponse donnée aussitôt rend ce qu'elle ne garde plus ; une réponse finale rend tout ; un `pending` de travail ou un `needs_confirmation` garde la place de la suivante. Un refus après la réservation (dépôt refusé `busy` ou `not_found`, piste fermée) est une réponse finale : toutes les places sont rendues avant de répondre. Un appel joint par sa clé ne réserve rien.
  - **`Registry::send_out(&self, envelope)` est le seul endroit qui envoie une réponse**, en temps constant (il remplace `deliver` et les poses dans la file commune). Il lit `run` d'abord : une réponse de rejeu va à la file commune, que `take_outbound` remet à la boîte du script, même si le rejeu rejoue une source locale. Sinon, un numéro de la plage locale donne la place par une soustraction ; `send_out` lit sa génération (`Acquire`), pose l'enveloppe dans la file de la place, rend les places, puis réveille la source par sa marque (un réveil au plus entre deux lectures). Sinon : la file commune, la retenue quand elle est pleine, la sonnette du lien.
  - **Une réponse sans place n'est jamais perdue en silence** : la fin d'un travail reste lisible par `job.status` et `job.wait` (`keep_job_outcome`) ; les autres vont au débordement de la place, borné par `command.local.answers_capacity` et compté (`answers_unplaced`) ; au-delà, la réponse est lâchée et comptée. `Registry::taken(envelope) -> Option<Box<Envelope>>` est la moitié de `take_outbound` qui suit le retrait (garder la fin d'un travail pour `job.status` et `job.wait`, remettre une réponse de rejeu à sa boîte) : `take_outbound` et `LocalSource::next_answer` l'appellent. Une source locale n'attend jamais (`wait_ms` lu 0, aucune réponse `answer_follows`) : la table d'attente d'une piste et le protocole de place de la file commune ne voient pas ses réponses.
  - **Événements** : la passe du rangeur réveille aussi, par son réveil, la source locale qui tient l'abonnement (une fois par passe et par source) ; le point d'entrée ne l'est que pour les abonnements des autres sources. `command.status` liste les sources locales ouvertes (§9.1). Coût pour un hôte sans source locale : une comparaison par réponse envoyée (la plage du numéro de source).
  - **Sans verrou sur une place.** L'ouverture prend la place par un seul échange sur son état (`PLACE_OPENING`) ; l'état ouvert de la génération suivante est publié en dernier. Les files (`LocalFiles`) et le réveil de la source sont lus par un seul chargement, dans un `ArcSwapOption` (`arc-swap`, dépendance de `t3dd_command` : lus à chaque réponse locale, refaits seulement à l'ouverture). Les files sont refaites dès que leur capacité diffère du réglage, baisse comprise. Chaque place est seule sur sa ligne de cache (`t3dd_alloc::CacheAligned`).
  - **Génération.** L'enveloppe porte `local_generation` à côté de `local_promised`. Une réponse n'est reçue que par sa génération : celle d'une génération finie rend ses places, puis est lâchée et comptée ; seule une réponse d'aucune génération connue va à la génération ouverte. Le compte des places et la génération sont un seul mot de 64 bits (`LocalPlace::taken`) : prise et rendu sont des échanges qui échouent si la génération change.
  - **Remise partagée.** L'enveloppe qui répond garde la place de sa réponse ; celle qui continue l'appel (travail, appel garé pour une personne) prend les autres. `send_out` prend la place de la réponse et rend celles que l'enveloppe tient en plus ; une réponse donnée aussitôt rend tout. Un appel qui part en travail sans l'annoncer prend une place de plus s'il en reste (`promise_one_more`), sinon sa fin va au débordement. Un travail dont la réponse `pending` est donnée rend ses places.
  - **Lecteur.** La place note le fil qui la lit à chaque `next_answer` (0 avant la première) : une réponse envoyée sur ce fil ne le réveille pas. `next_answer` reprend d'abord les appels qu'une personne a approuvés (`confirmation.approve` réveille la source de l'appel). La fin d'un travail qu'elle prend réveille le point d'entrée, qu'un `job.wait` d'une autre source attend peut-être. `LocalSource` offre aussi `reserve_envelopes(&mut self, registry)`, `id()` et `reserve_counts()` (publiés à chaque appel, pour `command.status`). Un registre qui n'est pas celui de l'ouverture : `command.invalid_state` pour `call`, `close` et `reserve_envelopes` ; `next_answer` rend `None`. `Registry::send_out` et `Registry::taken` sont `pub(crate)`.
  - **Fermeture.** `close` retire les files de la place tant qu'elle est la sienne et les range dans une case de réserve (`LocalPlace::spare`) que seule une ouverture lit : un envoyeur tardif lâche sa réponse comme tardive, comptée, par `taken`. L'ouverture prend les files de la place, sinon la réserve, les vide quand plus aucun envoyeur ne les tient (attente bornée à une pose) et garde les premières dont la capacité est le réglage. Une source lâchée sans `close` lève le bit de sa place dans `LocalPlaces::left` ; le rangement suivant des événements (`sort_events`, une lecture atomique si aucune n'est lâchée) ou l'ouverture finit ses abonnements et ses appels en attente d'une personne. `command.status` dit `local_answers_unread`, `local_answers_late` et `local_answers_dropped` (jamais remis à zéro).
  - **Réveil.** L'ouverture pose le réveil avant de baisser la marque. Un sujet tient un mot des places locales qui le suivent (un bit par place, 64 au plus) et le compte des abonnements des autres sources (`remote_subscriptions`) : le rangeur réveille chaque place dont le bit est levé, une fois, et le point d'entrée seulement si ce compte ou celui des attentes (`waited`) n'est pas nul. S2 réveille une frontière à réveil propre quand il lui passe des appels (`report.global > 0`). `Registry::global_work` compte la boîte aux lettres de la fédération (§3.14.1).
  - **Rapports.** `BoundaryReport::goes_on` et `ReadReport::goes_on` disent que la piste demande un lot de plus (appels coupés par le budget ou rejoués, file `again`, arrêt qui attend des lectures, place venue pour des réponses en attente) ; le tenant d'une piste à réveil propre y lit ce qu'il doit rejouer. Toujours faux dans un rapport de S2.
  - **Rejeu.** Un rejeu par `script.run` nomme ses appels par la source `REPLAYED_SOURCE` (0) ; `send_out` lit `run` avant la plage du numéro ; seul le cachet d'une action de jeu garde le numéro de la source enregistrée.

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
préfixe. `link.interrupted` est écrit par `t3dd_command` avec l'enveloppe d'un lien rompu (`codes::LINK_CODES`) ; la table de tout hôte le tient sous le seul propriétaire `link`, module présent ou non, et le module `link` ne le déclare pas. Codes généraux :

| Code | Quand |
|------|-------|
| `unknown_command` | nom inconnu, aucun module ne possède son domaine |
| `module_absent` | le domaine appartient à un module que le projet ne prend pas |
| `module_off` | module pris mais éteint |
| `module.blocked`, `module.starting` | module bloqué (ce qui manque) ; module qui démarre (à rappeler) : écrits par `t3dd_command` (`codes::MODULE_CODES`, hors de `ALL` et de `LIST`), classés par tout registre ; `t3dd_module::codes::BLOCKED` reprend le premier |
| `invalid_arguments` | désérialisation ou validation |
| `provider_timed_out` | un appel d'un fournisseur fédéré a dépassé son échéance ; son arbre de processus est arrêté (§3.14.1) |
| `provider_failed` | un fournisseur fédéré ne rend aucune sortie lisible, ou son fil est tombé (§3.14.1) |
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
frame, construit un message `Built`. Seconde place admise : la fin d'un appel gardé (`TrackCommands::answer_held`), sur un worker, dans un lot qui n'ouvre aucun pas : un message encodé tient au plus six valeurs nommées (`MESSAGE_ARGS_SLOTS`), et les fins d'un contrôle de groupe de `frame` disent davantage dans leurs `details`. Jamais dans un pas, jamais sur le fil qui conduit la frame, qui ne pose que des faits de taille fixe (la mise en forme est faite ailleurs, comme `defmt`). `hint` (une phrase) et `hint_command` (la commande à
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
travail tourne sur l'ordonnanceur du moteur (§5), jamais sur un thread à lui. Ce qui attend un processus enfant n'est pas un travail du registre : c'est le transport d'un fournisseur externe, hors du socle, sur un fil à lui (§3.14.1).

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
- **Chemin** : `checkpoints/<jeton>/<commande>/<naissance:016x>-<travail>.ckpt`. La naissance, tirée une fois par travail, ordonne le ménage par âge. Le jeton est tiré une fois par registre : deux registres d'un même processus ne partagent jamais un dossier. Il est fait de deux tirages `t3dd_collections::drawn_bits()`, moitié haute puis basse, sans mélange avec l'horloge. Sur le web seul (`wasm32-unknown-unknown`), tant que l'hôte de l'export web ne donne pas l'entropie du navigateur (P8b), le jeton serait le même d'une exécution à l'autre d'une même préparation ; sans effet tant qu'aucune version web n'est publiée. Le point porte l'empreinte du catalogue et celle du projet. Il est effacé quand le travail finit, ou, pour une reprise, une fois que la commande reprise a écrit son premier point à elle, durable. `job.checkpoint_kept` borne ceux qui restent ; les points qu'une reprise tient (`resuming`) et ceux qu'on n'a pas pu effacer (`unerased`) sortent de la liste avant le calcul du surplus (`choose_old_checkpoints`, sous le même verrou que le choix et la marque) : aucun n'est choisi, et aucun ne fait effacer à sa place le point reprenable d'un autre travail. Le nombre gardé peut donc dépasser d'un point (celui d'une reprise), plus les points non effaçables, pendant un passage au plus ; un point `unerased` reste marqué pour la vie du registre, le ménage ne le retente pas.
- **Verrou** : le registre prend `checkpoints/<jeton>.lock` au gel, une fois, avant tout travail, et le tient toute sa vie. Il le crée déjà pris (fichier temporaire verrouillé, puis renommé en `<jeton>.lock`). Aucun verrou par point, aucun délai de grâce. Sous Windows, si le renommage d'un fichier tenu ne garde pas son verrou, le repli ouvre `<jeton>.lock` en accès exclusif `[à vérifier sur la première machine Windows]`.
- **Dans un registre**, la table des travaux est la seule autorité. Une reprise vérifie l'adoption du dossier et marque le point « en reprise » dans une seule prise du verrou en mémoire, lit le point, change le travail en travail repris, puis écrit le nouveau point et efface l'ancien : on écrit le nouveau, puis on efface l'ancien (voir « Une reprise ne tient qu'une place »). Un refus ou une annulation avant l'effacement rend la marque : le fichier n'a jamais bougé. Une mort du processus laisse le point en place, reprenable ; entre le premier point neuf et l'effacement, elle peut laisser deux points, l'un et l'autre reprenables (`job.list {resumable: true}` peut montrer deux points d'un même travail). `job.resume` refuse avant tout fichier un chemin qui n'est pas `<32 chiffres hexadécimaux>/<commande>/<nom>.ckpt`. Un point repris qu'on ne peut pas effacer garde une marque « effacement raté » pour la vie du registre, avec l'avertissement `io_failed`.
- **Adoption** : seule une reprise adopte. Elle prend le verrou libre d'un dossier mort, marque les points repris, puis rend le verrou dès que rien n'est reprenable pour ce registre (jamais gardé pour un autre projet ou un autre catalogue). Un dossier dont le verrou est tenu n'est ni lu ni touché. Un dossier adopté n'est rendu que si aucun point n'y est marqué, ni en cours de marque. Le rendu qui attend le stockage appartient à l'appel qui le rend (`giving_back`) ; une annulation pendant l'attente rend le dossier à la fin du travail. Une erreur de rendu après un lancement réussi ou refusé est un avertissement.
- **`job.list {resumable: true}`** reste une lecture : il liste les points de ce registre et des dossiers au verrou libre, sans adopter ni effacer ; il saute un point introuvable.
- **Ménage et récolte** : le ménage ne touche que le dossier du registre et les dossiers adoptés, d'après la table. Il choisit et marque sous le même verrou que la reprise, décide une fois par point et garde sa décision dans le travail. Un pas rejoué repose chaque opération, lectures comprises (le journal de rejeu les rend dans l'ordre) ; seul le choix est gardé. Ses échecs ne font pas échouer le travail : la récolte suivante réessaie. La récolte, au gel et hors frame, lit sans verrou ; elle ne prend le `.lock` que d'un dossier vu sans `.ckpt`, relit sous le verrou, puis efface sous le verrou les temporaires d'écriture coupée, les `.lock` et `.new` libres, les sous-dossiers vides et le dossier. Un dossier qui garde un autre fichier garde son `.lock`. Le registre retient pour sa vie, dans un entier de 128 bits, les jetons vus avec des points, ceux au verrou tenu et les dossiers gardés ; le ménage ne les revisite pas, le gel suivant oui. Un essai de verrou ou un effacement qui échoue n'est pas retenu. Aucun verrou de récolte n'est tenu pendant une attente du stockage ni pendant la pause d'un travail. À sa fin, un registre dont le dossier n'a aucun `.ckpt` efface son `<jeton>.lock` pendant qu'il le tient. Cette fin fait des entrées-sorties : l'hôte détruit le registre hors d'une frame.
- **Fin d'un travail à points** (succès, échec, annulation) : c'est son dernier pas, par son journal de rejeu ; chaque opération de stockage attend sa réponse. Le point est effacé avant que la fin soit postée (aussi pour une fin appliquée à une frontière). Un travail refusé par l'exécuteur après un réveil passe par sa fin journalisée (`close_job`). Une commande à points ne change son résultat qu'une fois le point écrit.
- **Place réservée** : elle a un état à elle, caché de `job.list` et `job.status` jusqu'au lancement. Elle se consomme (`start` ou `give_back`, `#[must_use]`, champ privé) ; `RESERVED` → `Free` par un échange atomique qui vérifie l'état.
- `job.cancel` d'un travail parqué pose le drapeau et rend la tâche au lanceur : aucune opération de stockage sur le fil de l'appelant.
- La vie d'un point (écrit, pris, rendu, effacé, abandonné) est une table d'états dans le code ; chaque transition a son test, deux reprises simultanées comprises.
- **Une reprise ne tient qu'une place : le travail de l'appel `job.resume` est le travail repris.** Il garde un numéro, une case du tableau, une place comptée dans `job.max_running` et une place du lanceur, du début à la fin. `job.max_running` à 1 suffit donc à reprendre. Quand cette place est prise par un autre travail, `job.resume` répond `busy` avec le délai de sa piste (`command.busy_retry_permille`), sans rien marquer ni lire.
  1. **Premier passage** (fil d'une frame) : `job_resume` remplit la case et y écrit l'ordre de priorité de la commande que nomme le chemin (`SpawnedCall::band`, que `checkpoint_asked` connaît déjà). Le travail tourne dans la bande de la commande reprise dès son premier pas : celle d'une commande `background` cède à l'économie d'énergie, celle d'une commande `interactive` prend la bande de service. L'appel répond `pending` avec ce numéro. Sans case prêtée (un lot, une frontière), l'appel répond `no_source` avant de rien prendre.
  2. **Dans le travail de l'appel**, `resume_checkpoint` marque le point et adopte son dossier, lit le point (`ready_to_resume` refuse `invalid_arguments` un point dont la commande écrite n'est pas celle de son chemin), écrit ses arguments en JSON, puis range dans la case `ResumeStep::Ready(Box<ResumedJob>)` : commande, étape, état, arguments, enveloppe du travail repris (son invocation propre, tirée au premier passage, son origine, son auteur, ses portées). Les étapes de `ResumeStep` sont `Start`, `Ready`, `Kept(path)` et `Clearing(path)`. Une boîte par reprise, dans un travail, jamais dans une image.
  3. **Le changement**, dans `step_job`, quand le pas de l'appel finit sur `Ready` : la tâche prend la commande reprise, son enveloppe (numéro inchangé, case remise à l'étape `Kept(path)` avec la marque et le dossier) et un `JobControl` neuf (invocation, piste et portées du travail repris, jamais celles de l'appel ; `job.finished`, `job.paused` et `job.resumed` partent sous cette invocation). Le mot de commande et l'étape de la case du tableau changent aussitôt : `job.status` montre la commande reprise et l'étape du point avant le premier `progress`. La tâche rend `JobPoll::Continue`, dans la même place du lanceur ; rien n'est rendu ni compté de nouveau. `job.pause` est refusé (`invalid_state`) jusqu'au changement. Un travail repris reçoit la génération de la table de sa piste : sans elle, sa fin serait refusée `command.not_found` à sa frontière (`take_up_resumed` lui donne la génération ouverte de sa piste, ou la prochaine à s'ouvrir, jamais refusée).
  4. **L'ancien point reste, marqué, pendant que la commande reprise fait ses pas** (`Kept`). Quand un pas finit et que le travail a écrit son premier point à lui, **écrit et durable** (`JobControl::point_durable`, posé seulement quand `write_without_copy` a réussi, le renommage et, avec `persist.sync`, la synchronisation du dossier compris ; une commande qui avale l'échec de l'écriture garde l'ancien), la case passe à `Clearing(path)`. Le passage suivant efface l'ancien point, lève la marque, puis rend le dossier adopté (`give_back_or_warn`), **dans un passage à lui**, avec un journal de stockage vidé avant et après : la réponse de l'effacement ne tombe jamais sur une opération de la commande, et le premier pas suivant tourne avec un journal neuf. `step_job` regarde `Clearing` avant toute autre chose (fin postée, dernière étape, annulation, pause, pas suivant, sommeil). Une commande qui ne réécrit aucun point garde l'ancien jusqu'à sa fin : `close_job`, pour une fin qui n'est pas une annulation, passe la case à `Clearing`, rend la tâche au lanceur, et la dernière étape reprend ensuite. Un point qu'on ne peut effacer reste marqué pour la vie du registre (`mark_unerased`) ; `command.io_failed` se pose dans l'enveloppe du travail et part avec la fin. L'étape tourne sous la même prise des paniques qu'un pas.
  5. **Qui rend quoi, une fois.** La place : `end_job`, à toute fin. La marque et le dossier : `finish_job` tant qu'ils sont dans la case (`give_case_back`) ; après `Clearing`, la case est vide. Quand la fin de la commande reprise s'applique à une frontière, `finish_job` ne passe pas : l'étape `Clearing` lève elle-même la marque et rend le dossier. Un refus de la reprise (point déjà repris ou tenu `busy` ; périmé, illisible, introuvable ou d'une autre commande) ou une panique avant le changement finit le travail en échec ; `finish_job` rend la marque et le dossier, `end_job` la place. Une annulation ou une mort pendant `Kept` laisse l'ancien point entier, reprenable. Une annulation vue pendant `Clearing` attend la fin de l'effacement (`close_job` commence par `settle`, qui n'annule pas l'opération en vol), puis ferme le travail ; son propre point reste, comme celui de toute annulation. Une annulation pendant l'écriture du premier point regarde par son journal si ce point est là (`exists`) et durable : alors la case passe à `Clearing` et l'ancien s'efface avant la fin, jamais deux points pour un travail fini ; absent, l'ancien reste. Une erreur réelle de `exists` ou de la synchronisation ajoute `command.io_failed` aux avertissements, et l'ancien reste. Une panique pendant l'effacement rend aussitôt ce que la case tient et ferme le travail en échec, l'ancien point restant s'il n'était pas effacé ; une panique de la commande pendant `Kept` ferme le travail en échec, et sa fin efface l'ancien dans son passage. Un refus du lanceur porte sur le travail de l'appel, à la porte : le point reste, sans marque.
  - **L'arrêt du moteur ne perd jamais un travail reprenable.** Un refus du lanceur parce qu'il s'arrête (`TaskError::Stopping`) se traite comme une annulation : le travail finit `cancelled`, ses points sont gardés, le sien comme l'ancien d'une reprise. La décision se lit au code du refus (`BackgroundRunner::refused_for_stop(&CommandError)`, `false` par défaut, que le lanceur du moteur répond par `task.stopping`), jamais à un état du lanceur lu plus tard. Un travail arrêté prend l'opération qu'un pas attendait avant toute autre, et n'en demande plus. Un travail dont la dernière étape a commencé (`closing`) finit comme elle a commencé, quel que soit le refus (`busy` d'une table pleine compris) : fini, il reste fini, ses points effacés, avec sa réponse à lui.
  - **Le sommeil d'un travail repris ne le bloque jamais.** Un pas qui écrit le premier point durable puis demande à dormir (`JobCtx::sleep`) n'est gardé de côté qu'après l'effacement. Un sommeil n'est que pour un pas qui continue : `close_job` le remet à faux. Avant de se garer, le passage d'effacement lit l'annulation. Le réveil d'un sommeil a son drapeau (`JobSlot::sleep_woken`), levé par `wake_job` avant le drapeau commun et jamais par une réponse du stockage (`wake_job_for_storage`) ; le passage d'effacement oublie d'abord le réveil du stockage, puis prend celui du sommeil par un seul `swap` : un réveil, quel que soit son moment, est vu. Un réveil arrivé pendant l'effacement est retenu (`JobControl::woken_while_clearing`) : la tâche repart au lieu de se garer. Le garage (`park`, qui dit pourquoi il garde : pause, sommeil, attente du stockage ou de place) relit l'annulation après la barrière pour une pause et pour un sommeil : une annulation arrivée entre la lecture du pas et le garage n'est jamais perdue. Un travail en pause que l'annulation reprend ne dit pas `job.resumed`.
  - **Ce que la personne voit** : un seul numéro, celui de la réponse `pending`, que `job.status` montre sous la commande reprise ; `job.list` montre un travail ; un seul `job.finished`, sous l'invocation du travail repris ; `job.wait` et `job.cancel` sur ce numéro visent la commande reprise elle-même ; l'avertissement `command.io_failed` d'un ancien point qu'on ne peut effacer arrive avec la fin du travail repris ; une annulation ou une mort entre la reprise et le premier point neuf ne perd rien.
  - Coût : un pas d'un autre travail paie deux tests d'une `Option` (`Clearing` avant le pas, `Ready` après), le test d'un booléen (`point_durable`) et une lecture relâchée d'un mot atomique (`forget_sleep_wake`) ; une boîte et un passage de plus par reprise ; par réveil d'un travail gardé de côté, une écriture `SeqCst` de plus (`sleep_woken`). Sans allocation ni verrou sur le chemin d'une image. Non mesuré : un ordre de grandeur.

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
- `CallSite::hold_answer(&mut self) -> Result<HeldCall, CommandError>` : l'enveloppe part `pending`, relevée à son rang, marquée « la réponse suit » (`answer_follows`). La frontière ne prend pas d'enveloppe neuve : elle prend une enveloppe de la réserve de la piste (`spare_envelopes`, une file bornée à ses places d'appels gardés). Cette enveloppe garde les arguments et le résultat que le gestionnaire rend ensuite, et elle attend dans la table des appels gardés de la piste. La porte remplit la réserve, sur le fil de l'appelant (`top_up_spares`), avec les enveloppes que la source rend. La frontière ne fait que prendre : elle ne prend ni ne libère de mémoire pendant l'image. Chaque enveloppe de réserve porte la place d'une clé de requête (`REQUEST_KEY_MAX_BYTES`) : la frontière y copie la clé de l'appel gardé (`Envelope::hand_over_into`). Une porte compte la place d'une enveloppe de réserve avant de la faire : deux portes en même temps n'en font jamais plus que le nombre voulu, et n'en perdent aucune. L'ouverture de la table remplit la réserve une première fois. Repli : sans enveloppe de réserve (un appel entré dans la file sans que la porte la remplisse, ou plus d'appels en file que de places), la frontière fait une enveloppe par `Envelope::hand_over`, pour qu'aucun appel n'échoue faute d'enveloppe. La file des enveloppes de réserve d'une piste a une place de plus que ses places de réponses gardées (`SPARE_TAKES_AT_ONCE`) ; la porte la remplit jusqu'à ses places de réponses gardées. La frontière décompte une place avant de sortir une enveloppe de la file (`take_spare`) ; si la file est vide, elle recompte cette place. Une porte qui remplit pendant une prise voit donc la place libre, et l'appel gardé suivant trouve son enveloppe. Aucune enveloppe ne trouve la file pleine. La porte copie la clé de requête d'un appel dans la place de clé de l'enveloppe que la source a rendue (`REQUEST_KEY_MAX_BYTES` octets). Le rendu de l'enveloppe ramène la place. Un appel avec clé, d'une source qui rend ses enveloppes, ne prend ni ne libère de mémoire. `HeldCall` (`Copy`, champs privés) est le reçu. Refus : table pleine (`command.busy`, `retryable` ; un module peut le rendre sous son propre code, la boucle : `frame.control_in_progress`) ; essai à blanc (rien n'est gardé, le plan dit ce qui serait fait).
- **Places** : celui qui ouvre la table d'une piste dit combien de places gardées il lui faut (`held_places`), réservées à l'ouverture, en plus de celles du changement de joueurs daté. La boucle en demande `LOOP_HELD_PLACES` (2) : un contrôle en cours, et celui qui l'arrête. Le registre ne connaît pas la raison.
- `TrackCommands::answer_held(&mut self, held: HeldCall, end: HeldEnd<'_>) -> Result<(), CommandError>` est appelée sur la frontière de la piste qui garde l'appel, quand le propriétaire de la frontière le veut, au rang d'une fin de travail appliquée (après les commandes des systèmes, avant celles des surfaces). `HeldEnd` porte l'issue (`Done`, `Unchanged`, `Failed(EngineError)`) et une fonction qui écrit les valeurs finales dans le résultat gardé. La fin est relevée à son rang et mise en sortie, une seule fois ; plusieurs fins à la même frontière sont relevées dans l'ordre des appels. Un reçu inconnu ou déjà rendu échoue (`command.internal`). Une table rouverte ou fermée rend ce qu'elle gardait (`failed`, le code dit pourquoi). Coût : aucune allocation à la frontière ; la porte fait au plus autant d'enveloppes que la frontière en a pris depuis le dernier appel admis, sur le fil de l'appelant ; aucune quand la source rend ses enveloppes et que sa réserve est pleine ; aucun verrou.
- **`GateHost` garde une réponse marquée jusqu'à sa fin, dans une borne** : le routeur ne remet pas une enveloppe qui porte `answer_follows` ; la place reste en attente de la même invocation, et `GateHost` inscrit sur la source une attente de cette invocation (`WaitOn::Held`, sans fil bloqué, comptée parmi `command.max_waiting_calls`) dont l'échéance est l'instant d'arrivée plus `job.wait_max_ms`. L'enveloppe de fin est remise à l'appel ; l'attente est retirée (`CallSource::drop_wait`). À l'échéance, l'appel reçoit l'enveloppe marquée, sa marque retirée (`pending` : l'action continue, sa fin est relevée et dite par les sujets du module) ; la place est rendue ; l'enveloppe de fin venue ensuite suit la règle d'une enveloppe sans appel. Un appel annulé par son client, ou dont la connexion est perdue, rend sa place et son attente tout de suite ; le travail n'est pas défait.
- **État du propriétaire de la frontière** : `BoundaryInput` porte `owner_state: Option<&'w mut (dyn Any + Send)>` (la boucle y passe la cellule de contrôle de la piste). La fonction qui joue les commandes envoyées par les systèmes le reçoit de même. `ControlCtx::owner_state` et `ObserveCtx::owner_state` (pour un plan) le rendent ; ailleurs (S2, une tâche de fond, la porte, l'hôte d'essai) il est absent. `t3dd_command` ne connaît pas le type et ne le garde pas.

##### Réponse gardée : détails d'exécution

- **`hold_answer`** ne vaut qu'à la frontière, pour un appel d'une surface. Ailleurs (porte, plan, commandes des systèmes, nœud S2, travaux) et sur une piste ouverte sans place (`held_places` 0) : `command.unavailable`, jamais à réessayer. Toutes les places prises : `command.busy` (`retryable`). La place est prise à l'appel (`HeldPlace::Taken`) : un second appel, dans la même passe ou à la passe d'un appel rejoué (`EditCtx::again`), rend le même reçu. L'appel n'est gardé qu'à la fin de sa dernière passe, et seulement s'il réussit ; un gestionnaire qui échoue, part en travail ou finit sans redemander **rend la place**, et `answer_held` refuse alors son reçu (`command.internal`). Tout est en temps constant : l'enveloppe retient sa place (`Envelope::held_place`), les places libres sont une pile faite à l'ouverture. Toute enveloppe qui quitte la frontière passe par `TrackCommands::out`, qui rend d'abord la place qu'elle tient. `HeldCall { call, place }` : `Copy`, champs privés ; `HeldCall::call()` rend l'appel gardé.
- **`held_places`.** `Registry::open_track` garde sa signature (zéro place) ; `open_track_holding(track, limits, held_places)` en demande. Borne : les places de la file de la piste (`command.inbound_capacity`). Au-delà, ou si la somme déborde (`checked_add`) : `command.invalid_arguments` avant `open_inbound`, rien n'est ouvert. La table (`HeldAnswers`, privée) est un tableau fixe ; un appel gardé compte pour `table_full`. Tout reçu obtenu est rendu par `answer_held` ou par la fermeture de la piste.
- **`answer_held(&mut self, registry, tick, held, end)`.** Le registre et le pas de la frontière (`applied_at_tick` de la fin) s'ajoutent. `HeldEnd { outcome: HeldOutcome, write: &mut dyn FnMut(&mut dyn Reflect) }` ; `HeldOutcome { Done, Unchanged, Failed(CommandError) }` ; `write` n'est appelée que pour `Done` et `Unchanged`. Le `pending` part avec `answer_follows`, sans `applied_at_tick`. **La fin ne double jamais son `pending`** : les réponses qui attendent de la place partent d'abord ; la fin va derrière celles qui restent et demande de la place (`Registry::room_came_for(track)`) ; si la place est revenue entre-temps, `waiting` est revidé jusqu'à être vide. Un lot est demandé tout de suite quand la table est restée pleine, que des lectures finies du nœud 2 attendent de la place (`TrackInbound::reads_wait_room`) ou que la file d'entrée n'est pas vide, jamais pour rien. La marque de la piste est levée avant son réveil : aucun réveil ne se perd.
- **Piste fermée** (`close_track_for_good`). Ordre : les réponses qui attendaient de la place ; la table fermée et les appels restés dans sa file (une fin de travail déposée : « piste fermée ») ; les fins de travail qui attendaient de la place ; les lectures finies ; puis chaque appel gardé, répondu `command.cancelled` (`failed`). Même ordre pour les appels gardés d'un changement de joueurs daté. Ni une fin de travail ni un `cancelled` ne double un `pending`.
- **`GateHost`.** `Registry::hold_marked_answer(&self, source, invocation) -> bool` inscrit `WaitOn::Held`, échéance : maintenant plus `job.wait_max_ms`. `false` quand la table des attentes est pleine, que l'appelant ne peut pas attendre ou que le réglage vaut 0 : `GateHost` rend alors le `pending` tout de suite, sa marque retirée. À l'échéance, le service des attentes répond un `pending` à l'invocation : `GateHost` y reconnaît le signal de rendre la réponse marquée, marque retirée. Un appel annulé retire son attente (`CallSource::drop_wait`) avant de rendre sa place, quel que soit l'ordre entre l'annulation et la réponse marquée. La fin d'un appel gardé d'une source locale a sa place de réponse réservée (`Registry::one_more_answer_place`). Le `pending` d'un appel gardé ne dit aucun pas appliqué ; tout autre appel répondu par une frontière le dit, même s'il échoue faute de déclaration.
- **Ordre de sortie, contre-pression bornée.** Tant que le débord de la file de sortie tient une enveloppe, `Registry::send_out` (hors de la frame) met la suivante derrière. Les chemins de la frame passent par `Registry::push_out`, sans verrou : la file compte pour pleine, et la réponse reste dans la table d'attente de sa piste ; `table_full` se lève et l'admission répond `busy`. `command.outbound_capacity` borne tout ce qu'une frame met dehors ; la frame ne prend jamais le verrou du débord. La place ne revient que file non pleine et débord vide (`Registry::has_out_room`). Coût : une lecture atomique de plus par réponse d'une frame.
- **Un travail ne double jamais le `pending` de son appel.** Un appel qui part en travail est préparé et rendu visible (`running`) sans être lancé (`Registry::ready_continued`, `ContinuedJob`). Il voyage avec son `pending` (`Envelope::launch`) et n'est lancé (`launch_continued`) qu'une fois son `pending` entré dans la file de sortie ou celle de sa source locale. Refusé par l'exécuteur, il est fermé hors de la frame (`close_refused`) : fini en échec, ou `cancelled` si le moteur s'arrête, sa fin le nommant. Un `pending` lâché avant de sortir confie son travail à la table des refus (`Drop` de `ContinuedJob`), lève la marque du travail global et réveille le service. Limite : le `pending` d'une lecture partie en travail au nœud 2 peut passer devant des réponses d'autres appels du nœud 1 ; l'ordre d'un même appel tient. À la porte, rien ne change.
- **Lectures de la frontière.** `TrackCommands::next_dated_step(&self) -> Option<TickIndex>` : le pas de la plus proche action datée, quand toutes les actions de la table sont datées par un pas ; rien si la table n'en tient pas, ou si l'une est datée par un instant ou par rien. Une comparaison, sans parcours : la piste dort jusqu'à ce pas. `TrackCommands::ranked_at(&self, tick) -> u32` : les appels rangés jusqu'ici aux frontières du pas `tick` (zéro avant que ses rangs commencent).
- **`owner_state` de la boucle.** Le plan reçoit aussi `owner_state` : l'essai à blanc d'une commande `frame_boundary` se juge au nœud 1, où la cellule est prêtée, et compte sous le budget de la frontière comme un appel (`Registry::plan_now` et `plan_of` le reçoivent). Il est absent à la porte, aux lectures du nœud 2, à `apply_job_end`, aux travaux, au nœud S2 et aux étapes d'un lot. `TrackCommands::sent_calls(registry, tick, track, steps, owner_state)` et `SentCommandSink::registry_and_owner_state` (défaut : `(self.registry(), None)`) le passent aux commandes envoyées par les systèmes.

**Promis, pas encore dans le code : ce que la boucle et la scène lisent de la frontière.**
- `ObserveCtx::track(&self) -> TrackId` : la piste de l'appel, pour un plan qui lit un état publié par piste (l'essai à blanc de `frame.pause`, `frame.step`, `frame.resume` et `frame.idle.check` se juge au nœud 2, sans état prêté). Écarté : passer `&mut ObserveCtx` au plan, ou copier la piste dans les arguments (`frame-L6b`).
- `EditCtx::gesture_open(&self, gesture: GestureId) -> bool` : vrai tant que `gesture` est dans la table des gestes ouverts de la piste de l'appel ; faux sinon et hors frontière. Une lecture en place, sans verrou ni allocation ; rien d'autre n'est exposé d'un geste d'un autre appelant. La scène en tire l'attente de `scene.edit.gesture_wait_ms` puis `command.conflict` (`scene.md` §3.15). Essai : `gesture_open_follows_the_table`.
- `EditCtx::past_deadline(&self) -> bool` et `UndoCtx::past_deadline(&self) -> bool` : vrai quand l'horloge du registre a passé l'échéance de la frontière (son début plus `command.boundary_budget_permille` de la durée d'un pas ; `u64::MAX` sans budget, à la porte, au plan, aux travaux). `CallSite` porte l'échéance (`pub(crate) deadline`) ; `UndoCtx` porte l'horloge et l'échéance ; `UndoEntry::revert` et `reapply` prennent `&mut UndoCtx<'_>` ; `HistoryStore::undo` et `redo` reçoivent l'échéance de leur appel. La scène s'en sert entre deux objets d'une édition ou d'une annulation longue (`again()` ou `UndoProgress::Continue`) : au plus un objet au-delà du budget (`scene.md` §3.14). Méthode : le découpage coopératif à échéance (`IdleDeadline.timeRemaining()`, `shouldYieldToHost` de React), ici sur le budget restant de la frontière. Essais : `edit_reads_the_deadline_of_its_boundary`, `undo_reads_the_deadline_of_its_boundary`.
- L'historique relit la taille d'un pas après `revert` et après `reapply` et corrige son total de l'écart (`bytes = bytes - avant + après`, en O(1)), vérifie `max_bytes` de nouveau et rogne selon les règles d'aujourd'hui (jamais le dernier pas, jamais celui qu'on vient d'annuler). Le contrat de `UndoEntry::bytes` devient : les octets que le pas tient et, tant qu'il est annulé, ceux que sa réfection fait tenir à son document (`scene.md`, pile de réfection).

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
  lecteurs sans verrou) : la boucle de service de l'hôte, à chaque lot, après son dernier
  émetteur, dans tout hôte avec ou sans piste. Le point d'entrée, le lien, MCP et la fenêtre
  de l'éditeur lisent les anneaux sans verrou et ne rangent jamais (`event_sorter` rend
  `None` à une seconde prise). Ce qui est grand se lit par une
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
  connexion du serveur au moteur et tombant avec elle ; en HTTP, un
  flux SSE `GET /v1/events`, décrit dans le manuel UTCP.

- **Qui range, et quand** (`t3dd_command` offre, l'hôte range). `ServiceWaker::wake_for_events` est un réveil donné pour des événements à ranger seulement (corps par défaut : `wake`) ; même contrat que `wake`. L'hôte sans piste le sert par son fil défait de son `park`, sans lever de marque. `emit` lit un drapeau commun « quelque chose attend d'être rangé », un seul pour tous les sujets, et ne l'écrit que s'il le trouve baissé ; celui qui le lève depuis un autre fil que celui du rangeur réveille le service. `Registry::events_pending` lit ce drapeau ; `Registry::sort_on_this_thread` dit que le fil appelant est celui du rangeur (un émetteur sur ce fil ne réveille rien ; avant cet appel, tout émetteur qui lève le drapeau réveille). Un sujet sans lecteur ne coûte qu'une lecture. `event.gap` est numéroté par le passage même qui dit la perte, directement dans l'anneau de `event.gap` : il ne relève pas le drapeau et ne coûte pas de second passage. L'hôte range au lot, après son dernier émetteur ; au repos, quand un autre fil a émis (deux passages séparés d'au moins `event.sort_interval_us`) ; et à l'arrêt, après le dernier regard sur les paniques. Le coût d'un lot au repos est la lecture du drapeau ; un passage qui le trouve baissé ne lit rien d'autre.
- **Garantie d'une lecture qui attend** : une `event.read` qui attend reçoit sa réponse au plus un intervalle (`event.sort_interval_us`, 1 ms au défaut) après l'émission d'un événement de ses sujets venu d'un autre fil ; à la fin du lot qui l'a émis sinon. Dans l'hôte à conducteur, quand un lot est dehors, elle l'est au plus au retour de ce lot ou à l'échéance la plus proche : tenir l'intervalle coûterait environ 820 cycles de plus par seconde à 60 images par seconde (restriction acceptée par le mainteneur, DEC-264, DEC-315).
- **Le réveil d'un abonné** : le rangeur réveille aussi le point d'entrée quand un sujet rangé a un abonnement vivant (`Registry::subscribers` non nul : une lecture atomique de plus par sujet rangé) ; le point d'entrée lit alors ses abonnements (`read_subscription`). Un réveil au plus par passage qui a numéroté. `OutboundWaker` ne promet pas de permis côté du réveillé ; la fenêtre de l'éditeur le tient par la file de sa boucle.
- **S'abonner par un outil** : `topics: []` est refusé (`command.invalid_arguments`, « un abonnement nomme un sujet au moins ») ; un sujet nommé deux fois dans un appel est vérifié et compté une fois (aussi pour `event.read`). Une connexion tient au plus `event.max_source_subscriptions` abonnements ; au-delà : `command.limit_exceeded`, qui dit séparément le nombre tenu et le plafond, et conseille `event.unsubscribe`. Le refus d'un sujet plein nomme le sujet, `setting` et `most` (`event.max_subscriptions`) ; si une place est rendue entre le refus et ce regard, aucun sujet n'est nommé. L'abonnement dure jusqu'à `event.unsubscribe` ou la fin de la connexion ; un numéro inconnu ou d'une autre connexion rend `command.not_found` (`isError: true` en MCP, comme MCP le veut pour un état gardé par un serveur : identifiant rendu par l'outil de création, durée de vie dite dans sa description). Le plan de l'essai à blanc d'`event.subscribe` dit « s'appliquerait tel que demandé » : l'abonnement fait garder des événements au moteur. `GateHost` (l'hôte qui sert MCP lui-même) finit sa source quand sa dernière poignée part : la porte se ferme, `Registry::end_source` rend les abonnements de la connexion, retire ses appels en attente d'une personne et lâche ses attentes.
- **Trou signalé une fois** : une perte dans un anneau est une marque numérotée à sa place ; chaque lecteur la rencontre une fois (pertes au-delà de ce qu'il a déjà vu). Une attente ne se réveille que si le niveau a passé son curseur.

- **Pertes comptées** : un lecteur dont le curseur est sous le plus ancien événement gardé reçoit un trou pour le sujet. La marque de pertes porte le total cumulé. Un abonnement ne reçoit pas les pertes d'avant lui. Le nombre de pertes est exact pour un abonnement ; pour `event.read` sans abonnement, c'est une borne haute (au plus ce que l'anneau a écrasé, au plus l'écart de numéros), exacte quand le sujet est seul à émettre. Une marque de pertes écrasée ne compte pas comme un événement perdu.

- **Attente sur des sujets** : un gestionnaire `observe`, `immediate` rend, au lieu de sa réponse, une attente par `ObserveCtx::wait_on_topics(&mut self, wait: TopicWait<'_>, out: &mut dyn Reflect) -> Result<Applied, CommandError>`. `TopicWait` porte `topics: &[TopicId]` (résolus une fois par le module), `wait_ms`, `args: TopicWaitWords` (`[u64; TOPIC_WAIT_WORDS]`, `TOPIC_WAIT_WORDS` = 4, `Fixed (format)`) et `condition: &'static dyn TopicCondition`. `TopicCondition: Sync` a `holds(registry, args) -> Option<TopicWaitWords>` (juge sur l'état publié du module), `met(registry, event, args) -> Option<TopicWaitWords>` (juge sur un événement ; le registre permet de rejuger par `holds` sur un événement de publication, comme la boucle le fait sur `frame.state_published`), `nudge(registry)` (corps vide par défaut : ce que le module fait pour publier de nouveau son état quand une attente vient de s'inscrire sans que sa condition soit vraie ; la boucle y pose son bit de demande et réveille son conducteur) et `answer(found, lost, registry, args) -> Box<dyn Reflect + Send>` (fait la réponse ; `found` absent : non atteinte ; `args` dit quelle piste lire quand l'attente n'est pas atteinte à son délai). `out` est le résultat du gestionnaire : la réponse de `holds`, quand elle est tout de suite vraie, y est copiée (`t3dd_reflect::copy_value`) ; la réponse différée est prise telle quelle quand son type est celui du résultat déclaré (noté à l'inscription, comparé par adresse), sinon copiée et vérifiée de même ; un type faux : `command.internal`. L'attente répond au délai avec `reached: false`, jamais faux. Une réponse d'attente part `done`, même non atteinte, sur la piste de l'appel.
  - **Inscription dans un seul ordre** : l'attente se compte parmi les lecteurs de chacun de ses sujets (compte que lit `emit`, avancé par une opération `SeqCst` ; les lecteurs d'une attente se comptent à part des abonnements et se rendent dans son `Drop`, quelle que soit sa fin ; la file du sujet est créée au premier lecteur), puis parmi les attentes du tri (`WaitCounts`), lit le niveau du tri (`looked`), puis seulement appelle `holds` ; vraie, elle répond tout de suite et se décompte ; sinon elle appelle `nudge`. Aucune barrière `SeqCst` de l'attente, aucune chez le module : la justesse vient de la publication que `nudge` demande (une émission placée entre la lecture et le compte est rattrapée par elle). Coût : hors de toute frame ; par attente qui n'est pas vraie tout de suite, ce que fait `nudge`.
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
  l'invocation N ») ; la copie sur disque (`session.calls_file`) est promise, voir
  « Promis, pas encore dans le code » plus bas.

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

##### Départs et fins des travaux

Un travail lancé à la porte entre au relevé **à son départ**, pas seulement à sa fin. Un script exporté puis rejoué relance donc ce travail à sa place et attend sa fin.

- **Ce qui est relevé** : toute commande que la porte lance en travail (cuisson, enregistrement, `script.run`, commande `background`, commande `immediate` qui continue en travail, fédérée comprise). Un appel que la personne confirme est relevé **à son accord**, avec le `seq` de sa demande.
- **Ce qui ne l'est pas** : un appel refusé (`busy`) ; un essai à blanc (`dry_run`, fédéré compris) ; une commande préparée au nœud S2, ou un appel d'une frontière ou de S2 qui continue en travail (déjà relevés là) ; une commande `immediate` sans travail (`job.cancel`, `job.pause`, `job.resume`) ; une lecture d'étape (`play_read`).
- **Le relevé des départs.** Chaque source (`CallSource`) tient un troisième anneau, `StartLog`, d'enregistrements fixes (`JobStart` : `seq`, rang de la commande, piste, origine, date, référence des arguments, `JobId`). La source est son seul écrivain : aucun verrou. Il a `session.starts_capacity` places (0 : rien n'est relevé). Une source qui rend ses enveloppes (`LocalSource`) le fait à sa réservation ; toute autre, à son premier départ. Il suit le réglage au départ suivant : une autre taille fait un anneau neuf, et ce qui était gardé est compté perdu.
- **Les numéros croissent d'un anneau à l'autre.** `StartLog` garde la base de l'anneau courant. Une page lue depuis un numéro d'un anneau d'avant compte dans `missed` les numéros perdus qui suivent, et rend un `next` au-delà d'eux.
- **La date d'un départ** est lue **avant** `start_job` (et `continue_as_job`), puis écrite avec le `JobId` une fois le travail parti. Elle contient : le pas (`TrackInbound::next_tick`), la vie de la piste, et deux coupes. Une coupe est un couple (numéro d'anneau, plus récent enregistrement) : celle de l'anneau de la piste et, pour la piste principale seulement, celle de l'anneau global. Tout enregistrement de numéro ≤ coupe a été écrit avant le départ. La date n'est jamais une heure, ni le `seq`.
- **Les lecteurs d'anneaux sans verrou.** Le lecteur d'une piste et celui de l'anneau global sont des `ArcSwapOption<RecordReader>` (`RecordReader { epoch, reader, life }`). Chaque anneau fait reçoit un numéro tiré de `Registry::record_epochs`, jamais rendu. Une image ne lit jamais ces lecteurs.
- **Coût** : par départ, deux `load`, quatre lectures atomiques, une copie de neuf mots ; aucune allocation après le premier départ, dès le premier pour une source réservée.

**L'ordre de l'export** (`session.export_script`, hors image) fusionne les anneaux sans jamais réordonner l'intérieur de l'un d'eux. La clé d'un anneau à l'autre est (pas, passe, frontière après les passes de même numéro, rang). Tout enregistrement de frontière porte le numéro de la dernière passe commencée (`CallRecordEntry::of` et `sent`) : au repos, frontières et passes partagent le même pas et gardent leur ordre.

- Un départ se range **juste après le dernier enregistrement qu'il a vu**. Pour chaque anneau : la place juste après sa coupe (0 si la coupe est 0 ou sortie de l'anneau) ; le départ prend la plus tardive des deux places. Deux départs à la même place gardent l'ordre de l'anneau des départs.
- **Une coupe ne vaut que dans son anneau**, dit par l'identité gardée. Même vie et même anneau : `Record` → juste après lui ; `Overwritten` → avant le plus ancien gardé ; `NotYet` à 0 → avant le premier ; `NotYet` au-delà de 0 est un défaut : le départ est laissé de côté et compté, le journal du moteur le dit. Même vie, autre anneau : la coupe est ignorée ; sans coupe valable, le départ se range par son pas. Autre vie de piste : le départ est laissé de côté et compté.
- Le pas d'une ligne de départ est son `tick`, ramené entre ceux de ses voisines : un pas ne recule jamais.
- Une autre piste que la principale prend les départs de cette piste. Les départs d'une commande `global` sont laissés de côté et comptés dans `global_calls_left`.
- `lost_calls` compte aussi les départs écrasés, ceux d'un anneau refait (`base − from`) et ceux laissés de côté. Les départs perdus ne comptent que si `from` est avant le plus ancien départ gardé **de la piste exportée** ; sans départ gardé de cette piste, tous comptent (compte prudent, jamais trop bas). Un départ dont les arguments sont sortis du journal refuse comme un appel (`limit_exceeded`).
- Le nom d'un enregistrement se lit par `Registry::command_name` (fédérées comprises).

**La fin d'un travail est une suite, pas un appel.** Le bit `job_end` de `CallRecordEntry` la marque (`PASS_MAX` : 2⁶² passes). L'export la rend en une ligne `{"job_end": {"of": L, "at": k}}`, à sa place dans l'ordre fusionné ; `L` est la ligne de l'appel de même invocation.

- Au nœud S2, `ServicePass::applied` écrit une fin déjà relevée comme `job_end`, sans compter un appel de plus ni émettre un second `command.applied`.
- Un appel d'une frontière qui continue en travail finit sur un fil de travail : une ligne `call`, aucune ligne de fin ; son rejeu attend sa réponse finale. Le registre refuse une fin appliquée (`apply`) à tout autre qu'un travail de fond.
- Une commande préparée dont le travail n'a pas pu partir (table pleine, lancement refusé) entre au relevé comme appel en échec, puis sa fin entre comme `job_end`.
- Une fin dont l'appel n'est pas exporté ne donne rien. Un travail sans `apply` n'a pas de fin au relevé.
- `session.list_calls` : `scope = started` rend les départs **de la source de l'appelant** (`from`, `limit`, `track` permis) : invocation, nom, `tick`, `pass` = 0, statut `pending`, `job`. Les autres portées marquent une fin (`CallEntry::job_end`). `CallEntry::pass` d'un enregistrement de frontière dit la dernière passe commencée avant lui.

##### Format et rejeu des travaux

- **`t3dd.script.v1` reste.** Une ligne `call` accepte `"provider": "<nom>"` ; la ligne `job_end` s'ajoute. Un script sans travail se lit et s'écrit octet pour octet comme avant. Une ligne `job_end` dont `of` ne nomme pas une ligne `call` plus haute est refusée à la lecture (`script.line_invalid`, avec sa ligne).
- **Le rejeu d'un travail** (`ScriptRun`) :
  - la ligne d'un travail attend la **réponse finale** du travail, jamais le `pending` ;
  - une ligne `job_end` due suspend le rejeu tant que la ligne `of` n'a pas répondu ; les lignes suivantes gardent leur espacement, décalé de l'attente ;
  - en `timing = asap`, chaque ligne attend déjà la précédente ; `job_end` passe aussitôt ;
  - `script.run` qui attend la fin d'un travail dort aussi jusqu'au pas de sa ligne suivante ;
  - une fin plus rapide qu'à l'enregistrement n'est pas retenue : elle est comptée (`ends_early` du rapport, `ScriptRun::ends_early()`) ; `ScriptRun::at_step` date la réponse lue, et l'hôte qui mène un rejeu l'appelle avant de ramasser les réponses ;
  - la fin du rejeu (fini, arrêté sur erreur, annulé) annule les travaux attendus (`Registry::cancel_job`), y compris une réponse `pending` non lue ;
  - rien n'est rejoué deux fois : une fin n'est jamais un appel ; les appels d'un `script.run` sont relevés sous la source dérivée du rejeu, jamais sous celle de l'appelant ;
  - seules les lignes qu'une ligne de fin nomme gardent le pas de leur fin (recherche par moitiés).
- **Une ligne fédérée.** Le nom se cherche d'abord chez l'hôte ; sous `federation`, et seulement si l'hôte ne le connaît pas, parmi les commandes inscrites. La ligne prend la classe et `admin` de son entrée du catalogue. Ses arguments ne suivent aucun schéma (le fournisseur les valide, une seule fois) : un objet JSON, borné comme tout appel.
- **Le fournisseur est exigé.** Une ligne qui porte `provider` est refusée à la validation (`script.validate`, et `script.run` avant de rien jouer) par `command.unavailable` (`details.line`, `details.provider`, `details.held_by`, `hint_command` = `command.provider.list`) dans trois cas : fournisseur absent ou éteint ; nom que l'hôte déclare lui-même ; nom inscrit par un autre fournisseur. Chaque ligne est relue à sa soumission (`held_elsewhere`) : tenue par un autre, elle échoue sans appel ; tenue par personne, la porte dit `unknown_command`. Sans `provider`, un nom inconnu rend `unknown_command`. Un fournisseur qui s'éteint pendant le rejeu fait échouer sa ligne par `unknown_command` ; `stop_on_error` arrête, et son travail en cours finit `cancelled`.

##### Promis, pas encore dans le code : la copie sur disque du relevé

Aujourd'hui `session.calls_file` est déclaré et lu (`Registry::calls_file`), mais rien ne copie. La promesse du §3.8.3 se dit ainsi : si `session.calls_file` est donné, une tâche de fond recopie sur disque, par passes, les enregistrements, les départs et les arguments avant qu'ils partent. Ce qu'un anneau écrase avant la passe est compté, écrit (`gap`), émis (`session.copy.gap`) et montré (`session.copy.status`) : jamais silencieux.

- **Option `calls-copy`** de `t3dd_command` et de la façade (modèle de `federation`) : sans elle, aucun champ, fichier, commande ni réglage de la copie n'existe. `session.calls_file` passe sous l'option ; sans elle, `setting.describe`, `get`, `set`, `clear` et `--set` rendent `command.module_absent` (l'option nommée), et une ligne de fichier de réglages qui le nomme est gardée, non appliquée (`setting.module_absent_kept`). Cela demande au registre des réglages `SettingsBuilder::absent_option`, `Lookup::OptionAbsent` et `Refusal::OptionAbsent`, pour toute option (la fédération aussi pour `command.provider.*`).
- **Qui la prend** : l'éditeur, l'hôte d'un jeu en développement et `p1-settings-host`. Jamais l'outil `t3dd`, ni un jeu livré. La façade ne déclare les réglages et ne donne la fabrique de stockage que si le programme le demande (`HostLaunch::keeps_calls_copy`, `EngineBuilder::keeping_calls_copy`). La copie ne s'allume jamais par un réglage du projet.
- **Qui copie.** Une passe (`Registry::calls_copy_pass`), sur une tâche à charge fixe de la bande de service (`engine.calls_copy_pass`), **jamais sur une image ni sur la boucle d'un hôte**, une seule à la fois (`copy_running`). Elle lit sans verrou ce que les écrivains ont posé et l'ajoute au fichier par `StorageBackend::begin` et `take` ; une opération qui répond plus tard n'est jamais attendue. La tâche trouve le registre par une table du processus (une place et une génération par façade, portées dans les mots de la charge ; `Weak<Registry>`), sans `unsafe`. Limite : les stockages natifs répondent dans l'appel, donc un dossier réseau figé retient un travailleur de service ; un lot `stockage-reponse-differee` (`io_uring`, IOCP, `dispatch_io`) le lèvera.
- **Quand.** `Registry::calls_copy_due` rend `Now`, `At(échéance)` ou `Idle`, écrit une fois (`HostCallsCopy`, sur le modèle du trieur d'événements). `Now` : un anneau ou un couloir dépasse `session.calls_file_wake_permille` de sa capacité, ou `session.calls_file_pass_ms` s'est écoulé et quelque chose est à copier. `Idle` : rien à copier, l'horloge n'est pas lue. La synchronisation est groupée : au plus une tous les `session.calls_file_sync_ms`, plus une au scellé, à l'arrêt et à `session.copy.flush`. Un arrêt brutal du processus perd au plus une période de passe ; un arrêt du système, au plus une période de synchronisation.
- **Ce que paient les écrivains.** La frontière : une comparaison par frontière (un mot lu, copie éteinte) ; la porte : la même après l'écriture des arguments et d'un départ. Le premier écrit après une passe lève un mot « quelque chose est posé » et réveille le service. Aucun écrivain n'attend la passe : un anneau plein écrase, un couloir plein refuse et compte (`args_not_copied`).
- **Ce que la passe garde** : les anneaux de pistes et global (lus après le dernier numéro copié ; `ReadAfter::missed` donne une ligne `gap`), les départs de chaque source (par son numéro continu), les arguments. Les commandes envoyées par les systèmes sont écrites par suites (une ligne `sent` : nombre, premier et dernier numéros) pour les enregistrements consécutifs de même clé (pas, commande, statut, code, estampille). Pas copiés : les commandes `immediate` sans travail, les lectures d'étape, l'historique d'annulation, le journal du moteur. Un anneau refait est lu jusqu'à sa fin avant le nouveau (la passe garde l'`Arc` du lecteur).
- **Le couloir des arguments.** Le journal d'une source n'est lu que par son fil. Copie allumée, chaque source a un couloir (`t3dd_collections::SpscBytes`, sur `rtrb`, sans `unsafe`), de la taille de son journal (`session.args_log_bytes`), fait à la réservation ou au premier appel, rendu copie éteinte. La porte y pousse, par écriture, une entrée entière (en-tête `seq` + longueur, puis les octets), tout ou rien. Les sources s'inscrivent dans `Registry::copy_feeds` (`ArcSwap`, `rcu`) ; une source partie est lue une dernière fois puis retirée. Le premier passage d'une source écrit une ligne `source`.
- **Format `t3dd.calls.v1`** : JSON Lines, une ligne par fait, chacune avec `k` (numéro continu dans la vie du registre) et une clé de genre : `head` (format, `life`, `segment`, `opened`, niveau d'API, empreinte du catalogue, modules, graine et départ des identités, `after_failure`, `before` = comptes de la vie), `source`, `ring`, `call`, `sent`, `start` (avec sa date entière), `args` (JSON canonique, octet pour octet), `gap` (`track`, `global`, `starts`, `args`, `args_too_big`), `seal` (`lines`, `bytes`, `reason`, comptes de la vie, `write_lost`). Les commandes et codes s'écrivent **par leur nom**, jamais par leur rang. La copie est le fait brut ; le script en est une vue résolue.
- **Fichiers.** À côté de `session.calls_file` : `<nom>.<ouverture>-<vie>.<segment>.jsonl` (`.jsonl.gz` une fois scellé et compressé) et son verrou `….lock` (ouverture : millisecondes UTC sur 16 chiffres ; vie : 16 chiffres hexadécimaux ; segment : 8 chiffres). Un segment ne reçoit que des ajouts (`StorageOp::Append { path, bytes, sync }`, neuf) ; il est scellé au-delà de `session.calls_file_segment_bytes`, au changement ou au vidage du réglage, à `session.copy.flush {seal: true}` et à l'arrêt ; on ne renomme jamais. Le `.lock` naît tenu (`create_locked`), reste après le scellé et porte alors la copie de la ligne `seal` (`write_locked`). Un `.lock` absent veut dire « coupé » ; vide et tenu par un autre processus : « en cours » ; sinon : « coupé ». La rétention garde au plus `session.calls_file_segments_kept` segments, toutes vies confondues, retire les plus vieux à chaque ouverture, jamais celui qui s'écrit ni un segment dont le `.lock` est tenu, et ne touche que les fichiers de cette forme exacte. Toute lecture est bornée (`ReadAtMost` à `segment_bytes`, décompression comprise) ; le reste est compté « au moins un octet » (`over_bound`). Une ligne `args` plus grande qu'un segment est remplacée par un `gap` `args_too_big`.
- **Compression au scellé** : `flate2` 1.1.11 en Rust pur (`miniz_oxide`, sans `unsafe`), niveau `session.calls_file_compress_level`, par tranches de 64 Kio, un membre gzip unique ; tâche à part (`engine.calls_copy_compress`), une à la fois, qui garde le verrou jusqu'au bout. Seule la vie qui a scellé un segment le compresse. Si `.jsonl` et `.jsonl.gz` coexistent, le `.jsonl` fait foi. Un segment trop gros pour sa borne, un troisième scellé en attente, ou le segment de l'arrêt restent en texte (`left_plain`). `deny.toml` gagne un refus de `libz-sys`, `libz-ng-sys` et `cloudflare-zlib-sys`.
- **Échec d'écriture.** La passe garde ses octets pour la suivante (dans la limite d'un segment, au-delà `write_lost`). On n'ajoute jamais au segment où un ajout a échoué : son verrou est rendu, le suivant s'ouvre avec `after_failure: true`. Le premier échec émet `session.copy.failed` (et le journal du moteur) ; le retour à la normale l'émet de nouveau, premier mot à 0.
- **Reprise après un arrêt brutal** : on ne répare rien. Une vie n'ajoute jamais au segment d'une autre. La lecture s'arrête à la première ligne non entière (sans `\n`, illisible, ou `k` hors suite) ; le reste est compté (`torn_bytes`). Un `.jsonl.gz` à somme fausse se lit jusqu'à sa dernière ligne entière. Les trous de `k` entre segments sont comptés (`lines_missing`).
- **Arrêt.** La dernière passe est une tâche posée au début de `write_pending_user_files`, servie dans la même échéance que les fichiers du joueur (`engine.stop.user_files_budget_ms`) ; elle copie, scelle, écrit le `.lock`, ne compresse pas. Passée l'échéance, `copy_abandon` l'arrête entre deux opérations et le journal dit ce qui n'a pas été écrit (`StopReport::calls_copy_sealed`, `calls_copy_lines_left`). L'hôte à conducteur fait la même attente dans `LocalEngine::stop_in_order`. Après un second signal, le fil du dernier vidage fait une passe sans scellé. Sur mobile, la façade demande une passe synchronisée à la mise en arrière-plan. `session.calls_file` changé : le segment est scellé sous l'ancien nom et la vie continue sous le nouveau ; vidé : dernière passe, `copy_feeds` vidé, couloirs rendus.
- **Export.** `merge_record(RecordView)` est écrit une fois, pour la mémoire et pour la copie : un export relu du disque range les départs comme l'export en mémoire. `session.export_script` gagne `read` (`memory`, `copy`, `both`, **`both` par défaut copie allumée**), `life` et `source` (`read: copy`). Avec `both`, la vue prend pour chaque anneau d'abord ce que la copie tient et que la mémoire a perdu, puis la mémoire ; sans perte en mémoire, le résultat est identique octet pour octet. Dès que la copie doit être lue, la suite part en travail (`pending`), jamais sur le fil de l'appelant. `ExportResult` gagne `from_copy` et `copy_torn_bytes`. Exporter sa propre source reste `observe` ; une autre source ou une vie passée demande `admin`.
- **Commandes.** `session.list_calls` gagne `read` (`memory`, `copy`), `life`, `source` ; lue de la copie, la page va dans `CallList::copied` (`CopiedCall`, avec `k`) et se suit par `k`. Trois commandes : `session.copy.status` (`observe`, `immediate` ; ne lit que les chiffres de la dernière passe : allumée ou non et pourquoi, chemin, vie, segment, retard, lignes, pertes par genre, échecs, compression) ; `session.copy.flush` (`control`, `background`, `seal?`, `dry_run?` ; fait sa propre passe, puis synchronise, et répond quand c'est sur le disque) ; `session.copy.lives` (`observe`, `background`, `from?`, `limit?` ; les vies, de la plus récente à la plus ancienne : segments, octets, « en cours », « scellée » ou « coupée », `torn_bytes`, `lines_missing`, `seal_copy_missing`, sources, `counts_at` ; aucun argument de chemin). Deux sujets, de charge `EventWords` : `session.copy.failed` (mot 0 : 1 échec, 0 retour ; mot 1 : cause 0 autre, 1 disque plein, 2 absent, 3 droits ; mots 2 à 5 : échecs, vie, segment, `write_lost`) et `session.copy.gap` (mot 0 : genre ; puis `missed`, anneau ou source, `after`, vie, `k`). Aucun code d'erreur neuf : `command.unavailable` (copie éteinte), `not_found`, `io_failed`, `permission_denied`, `invalid_arguments`, `limit_exceeded`, `module_absent`. Les textes relus du disque portent `x-t3dd-untrusted`.
- **Réglages sous l'option** (`CallsCopySettings`, noms dans `t3dd_command::settings::names` hors de l'option) :

| Réglage | Défaut | Bornes | Sources | Prise d'effet |
|---------|--------|--------|---------|---------------|
| `session.calls_file` (chemin, `admin`) | vide | 0 à `PATH_BYTES_MOST` | `global`, utilisateur, séance (jamais projet) | `next_boundary` |
| `session.calls_file_pass_ms` | 250 | 10 à 60 000 | projet, utilisateur, séance | `next_boundary` |
| `session.calls_file_sync_ms` | 5 000 | 0 (scellé et arrêt) à 3 600 000 | projet, plateforme, utilisateur, séance | `next_boundary` |
| `session.calls_file_segment_bytes` | 32 Mio | 1 Mio à 1 Gio | projet, utilisateur | `reload(resource("calls_copy_segment"))` |
| `session.calls_file_segments_kept` (`admin`) | 8 | 1 à 1 024 | projet, utilisateur | `reload(resource("calls_copy_segment"))` |
| `session.calls_file_wake_permille` | 500 | 1 à 1 000 | projet, utilisateur, séance | `next_boundary` |
| `session.calls_file_compress_level` | 6 | 0 (texte) à 9 | projet, utilisateur | `reload(resource("calls_copy_segment"))` |

  Le projet règle **comment** la copie passe, jamais **si** elle s'allume. Ces réglages sont `machine = none` ; `session.calls_file_sync_ms` et `session.calls_file_compress_level` sont à mesurer par `bench/commandes-releve-sur-disque`. Place disque : `segment_bytes × segments_kept` avant compression, plus au plus un segment par autre processus vivant.
- **Plateformes.** Ajout, synchronisation et verrou par le stockage du kit (`OpenOptions::append` et `FlushFileBuffers`/`LockFileEx` sous Windows ; `O_APPEND`, `fdatasync`/`F_FULLFSYNC`, `flock` sous Linux, macOS, iOS, Android). Navigateur : copie indisponible (dite au journal et par `session.copy.status`) jusqu'à OPFS. Ligne à ajouter à la table du §3.17.
- **Éditeur et aide.** La fenêtre Réglages montre les sept réglages ; « Exporter la session » gagne « une session passée » par un lot d'éditeur ultérieur (`editeur-releve-sur-disque`). La page `docs/help/en/commands-and-automation/session-scripts.md` gagne une section « The copy on disk ».
- **Mesure** : banc `bench/commandes-releve-sur-disque` (frontière et porte ne ralentissent pas ; `flate2` `miniz_oxide` contre `zlib-rs`). L'option pèse, estimé, 1 800 lignes de Rust et moins de 250 Kio de programme.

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

