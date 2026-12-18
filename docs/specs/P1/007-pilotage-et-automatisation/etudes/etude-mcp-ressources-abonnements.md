# Étude : ressources et abonnements MCP, révisions 2026-07-28 et 2025-11-25

Relecture d'une spécification publiée, pour le lot `commandes-L4c` (design `commandes.md`,
amendement 32 point 18). Ni design, ni recommandation d'architecture.

- **Date de la lecture** : 2026-11-27.
- **Pages lues** (toutes sur modelcontextprotocol.io) :
  - https://modelcontextprotocol.io/specification/versioning
  - https://modelcontextprotocol.io/specification/2026-07-28/changelog
  - https://modelcontextprotocol.io/specification/2026-07-28/server/resources
  - https://modelcontextprotocol.io/specification/2026-07-28/basic/patterns/subscriptions
  - https://modelcontextprotocol.io/specification/2026-07-28/server/discover
  - https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http
  - https://modelcontextprotocol.io/specification/2026-07-28/schema (les 200 000 premiers caractères sur 215 585 ; le reste, dont `ErrorCodes`, n'est pas lu)
  - https://modelcontextprotocol.io/specification/2025-11-25/server/resources
  - https://modelcontextprotocol.io/specification/2025-11-25/schema (100 000 premiers caractères sur 131 287 ; la fin, dont les params de `resources/unsubscribe`, n'est pas lue)
- **Statut des révisions** (source : page « Versioning ») :
  - `2026-07-28` : **Current**, « the current protocol version ». Plus brouillon. Sa date est celle de son identifiant (2026-07-28) ; la date de publication elle-même n'est pas lue (non vérifié).
  - `2025-11-25` : révision passée (le changelog la nomme « previous revision »). Le mot « Final » n'est pas écrit à côté d'elle sur la page lue : non vérifié.
  - Révision plus récente : la page « Versioning » ne cite aucun brouillon ni révision après `2026-07-28` (source, même page).

## 1. Révision 2026-07-28 (courante)

Toute requête porte dans `params._meta` : `io.modelcontextprotocol/protocolVersion`, `clientInfo`, `clientCapabilities` (« Every request MUST include the required `_meta` fields », page Resources).

| Méthode ou notification | Paramètres | Résultat | Exigence | Page |
|---|---|---|---|---|
| `resources/list` | `cursor` (optionnel) | `{resultType:"complete", resources:[...], nextCursor?, ttlMs, cacheScope}` ; `resultType`, `ttlMs`, `cacheScope`, `resources` requis | MUST répondre si la capacité `resources` est déclarée ; l'ensemble ne MUST NOT varier par connexion ; MAY varier selon l'autorisation de la requête | server/resources ; schema |
| `resources/read` | `uri` | `{resultType, contents:[texte ou blob], ttlMs, cacheScope}` | MAY renvoyer plusieurs contenus ; MAY répondre `InputRequiredResult` ; MUST NOT renvoyer `contents` vide pour une ressource inexistante | server/resources |
| `resources/templates/list` | `cursor` (optionnel) | `resourceTemplates:[{uriTemplate, name, title?, description?, mimeType?, annotations?, icons?}]`, `nextCursor?`, `ttlMs`, `cacheScope` | pagination et cache admis | server/resources |
| `subscriptions/listen` | `notifications` (requis) : filtre `{toolsListChanged?, promptsListChanged?, resourcesListChanged?, resourceSubscriptions?: string[]}` ; tous les champs optionnels | flux long ; en fin gracieuse : `{resultType:"complete", _meta:{"io.modelcontextprotocol/subscriptionId": …}}` | le serveur MUST NOT envoyer un type non demandé | basic/patterns/subscriptions ; schema |
| `notifications/subscriptions/acknowledged` | `notifications` : le sous-ensemble que le serveur accepte ; `_meta.io.modelcontextprotocol/subscriptionId` | — | MUST être le premier message portant l'identifiant, avant toute autre notification de l'abonnement ; les types non pris en charge sont omis | basic/patterns/subscriptions |
| `notifications/resources/updated` | `uri` ; `_meta.io.modelcontextprotocol/subscriptionId` | — | envoyée seulement pour les URI de `resourceSubscriptions` ; `uri` peut être une sous-ressource de celle demandée | schema ; server/resources |
| `notifications/resources/list_changed` | `params._meta.io.modelcontextprotocol/subscriptionId` | — | SHOULD, si `listChanged` déclaré, à qui a ouvert le flux avec `resourcesListChanged: true` | server/resources |
| fin d'abonnement | client : fermer le flux SSE (HTTP) ou `notifications/cancelled` visant l'`id` du `listen` (stdio) ; serveur : SHOULD répondre au `listen` par un résultat `complete` puis fermer | — | SHOULD (serveur) ; en stdio, après une reconnexion, le client MUST renvoyer `subscriptions/listen` (le serveur ne garde rien) | basic/patterns/subscriptions |
| `resources/subscribe`, `resources/unsubscribe` | — | **supprimées** : remplacées par `subscriptions/listen` | — | changelog, point 4 |

Autres faits lus :
- **Capacités** : `resources: {listChanged?, subscribe?}` ; `subscribe` = « resource-specific update notifications for resources requested through `subscriptions/listen` using the `resourceSubscriptions` filter » ; MUST déclarer `resources`. Sans poignée de main, elles s'annoncent dans le résultat de **`server/discover`** (`capabilities`, `supportedVersions`, `_meta.serverInfo`, `ttlMs`, `cacheScope`), que le serveur MUST implémenter (https://modelcontextprotocol.io/specification/2026-07-28/server/discover). Le client n'est pas obligé de l'appeler.
- **Ressource inconnue** (`resources/read`) : MUST renvoyer l'erreur JSON-RPC **`-32602`** ; SHOULD `-32603` pour une erreur interne ; le client SHOULD aussi accepter `-32002` (ancien code) (server/resources, « Error Handling » ; changelog, mineur 6).
- **Champs d'une ressource** (schéma) : `name` et `uri` requis ; `title`, `description`, `icons`, `mimeType`, `annotations` (`audience`, `priority`, `lastModified`), `size`, `_meta` optionnels. Contenu lu : `{uri, mimeType, text}` ou `{uri, mimeType, blob}` (base64).
- **HTTP** : un seul point d'entrée POST ; le GET est supprimé ; la réponse à `subscriptions/listen` est elle-même le flux SSE ; en-têtes `MCP-Protocol-Version`, `Mcp-Method` et, pour `resources/read`, `Mcp-Name` (= l'URI) obligatoires ; le serveur SHOULD mettre `X-Accel-Buffering: no` et est encouragé à émettre un commentaire SSE (ligne commençant par `:`) comme signal de vie ; flux non reprenables (`Last-Event-ID` ignoré) (streamable-http).
- **Identifiant d'abonnement** = l'`id` JSON-RPC de la requête `subscriptions/listen` ; les exemples de la spécification en montrent des entiers (1, 4) et une chaîne (`"listen-1"`) (subscriptions ; server/resources).
- **Plusieurs abonnements simultanés** : MAY ; chacun porte son identifiant ; en stdio, le client MUST s'en servir pour trier (subscriptions).
- **Écartées de cette révision** : `ping`, `logging/setLevel`, poignée `initialize` (changelog, points 2 et 5).

## 2. Révision 2025-11-25

| Méthode ou notification | Paramètres | Résultat | Exigence | Page |
|---|---|---|---|---|
| `resources/list` | `cursor` optionnel | `{resources:[...], nextCursor?}` ; pas de `resultType`, `ttlMs`, `cacheScope` | pagination | 2025-11-25/server/resources ; schema |
| `resources/read` | `uri` | `{contents:[texte ou blob]}` | — | idem |
| `resources/templates/list` | aucun (l'exemple n'a pas de `params`) | `{resourceTemplates:[...]}` ; pas de `nextCursor` dans l'exemple | — | idem |
| `resources/subscribe` | `uri` | résultat non précisé dans la partie lue du schéma (probablement vide) : non vérifié | optionnel (`subscribe`) | idem ; schema |
| `resources/unsubscribe` | non lus (page tronquée) : non vérifié | non vérifié | — | schema (tronqué) |
| `notifications/resources/updated` | `uri` (peut être une sous-ressource) | — | « should only be sent if the client previously sent a `resources/subscribe` request » | schema |
| `notifications/resources/list_changed` | aucun | — | SHOULD si `listChanged` ; « may be issued … without any previous subscription » | server/resources ; schema |

- **Capacités** : `resources: {subscribe?, listChanged?}`, MUST déclarer `resources` (server/resources). Où elles s'annoncent (résultat d'`initialize`) : non lu sur ces pages, de mémoire : non vérifié.
- **Ressource inconnue** : SHOULD `-32002` ; interne `-32603` (server/resources, « Error Handling »).
- **Double abonnement, fin du flux, désabonnement** : rien de lu sur ces pages : non vérifié.

## 3. Ce que le design suppose / ce que la spécification dit

| Supposition du design (amendement 32 point 18 et passages lus) | Verdict | Détail |
|---|---|---|
| `2026-07-28` : abonnement par `subscriptions/listen` | confirmé | méthode exacte `subscriptions/listen` ; `notifications` est **requis** dans les params |
| filtre `resourceSubscriptions` | confirmé | `notifications.resourceSubscriptions` : tableau d'URI (`string[]`), pas une chaîne seule |
| `notifications/resources/updated` sur ce flux | confirmé | params `{uri, _meta.io.modelcontextprotocol/subscriptionId}` ; elle est précédée de `notifications/subscriptions/acknowledged` (MUST) que le design ne cite pas |
| protocole sans session ni poignée de main | confirmé | changelog points 1 et 2 ; capacités annoncées par `server/discover` |
| « la révision 2026-07-28 est encore marquée brouillon par endroits » | différent | la page « Versioning » la dit **Current** ; aucun brouillon plus récent cité. Aucune mention « brouillon » n'a été vue dans les pages lues |
| `2025-11-25` : `resources/subscribe` et `resources/unsubscribe` | confirmé pour `subscribe` ; `unsubscribe` : seulement par le changelog 2026-07-28, qui le dit supprimé ; ses params ne sont pas lus (non vérifié) |
| une ressource `t3dd://events/<sujet>`, listée et lue | confirmé | schéma d'URI personnalisé admis s'il respecte la RFC 3986 (server/resources) ; `Mcp-Name` porte l'URI (encodage base64 sentinelle si non ASCII sûr) |
| « listée et lue (une page d'`event.read`) » | confirmé | `contents` peut être texte (`text`) ou blob |
| lecture d'une ressource inconnue : code d'erreur | à connaître | 2026-07-28 : `-32602` ; 2025-11-25 : `-32002` (le design ne le dit pas, à ajouter au lot) |
| abonnement à une URI inconnue ou absente de la liste | non vérifié | rien dans les pages lues sur ce qu'un serveur fait d'une URI de `resourceSubscriptions` qui n'existe pas ; l'acquittement peut l'omettre (« reflects the subset the server agreed to honor ») |
| le même client s'abonne deux fois | non vérifié pour 2025-11-25. En 2026-07-28 : MAY avoir plusieurs `listen` simultanés, un identifiant chacun (subscriptions) |
| fin du flux | confirmé en 2026-07-28 : SHOULD, côté serveur, réponse `resultType:"complete"` au `listen` avant de fermer ; non vérifié en 2025-11-25 |
| `resources/list` avec curseur | confirmé | `cursor` en entrée, `nextCursor` en sortie ; au `2026-07-28` s'ajoutent `resultType`, `ttlMs`, `cacheScope` requis |
| design : listes avec `ttlMs` et `cacheScope` | confirmé | requis sur `resources/list`, `resources/read`, `resources/templates/list`, `server/discover` (changelog, mineur 5) |

## 4. Ce que le lot doit savoir

1. **Deux formes de résultat** : à `2026-07-28`, tout résultat porte `resultType:"complete"`, `ttlMs`, `cacheScope` ; à `2025-11-25`, aucun des trois. Un serveur qui parle les deux doit choisir selon la version de la requête (`_meta.protocolVersion` ou en-tête `MCP-Protocol-Version`), sans état de connexion.
2. **Un événement qui change peut se lire en `ttlMs`** : `ttlMs` est un indice de fraîcheur ; pour un sujet d'événements qui change sans cesse, un `ttlMs` bas ou nul est cohérent (inférence, la spécification ne le dit pas) ; le choix reste à régler, jamais en dur.
3. **Premier message d'un `listen`** : `notifications/subscriptions/acknowledged`, avant toute `resources/updated`, avec l'identifiant dans `_meta`. Tout message du flux porte `io.modelcontextprotocol/subscriptionId` (l'`id` du `listen`, entier ou chaîne : le renvoyer tel quel).
4. **Seulement ce qui est demandé** : MUST NOT envoyer `resources/list_changed` sans `resourcesListChanged: true`, ni `updated` hors des URI abonnées.
5. **`notifications/resources/updated` ne porte que l'URI** : le client relit par `resources/read` (diagramme de la page Resources). Le contenu n'est pas poussé.
6. **Erreur ressource inconnue** : `-32602` à `2026-07-28`, `-32002` à `2025-11-25` ; `contents` vide interdit à `2026-07-28`.
7. **En HTTP**, plus de GET ni de session : le flux d'événements est la réponse SSE au `POST subscriptions/listen` ; prévoir le commentaire SSE de signal de vie ; fermer le flux = annuler. **En stdio**, un seul canal : trier par `subscriptionId` ; annulation par `notifications/cancelled` ; après une reconnexion, le client renvoie `listen`.
8. **Fin de flux côté serveur** : répondre au `listen` par `resultType:"complete"` avec l'identifiant, puis fermer.
9. **Capacité à annoncer** : `resources: {subscribe: true, listChanged: true}` dans `server/discover` (2026-07-28) ; dans le résultat d'`initialize` à `2025-11-25` (non lu : non vérifié).
10. **Lots à relire de nouveau si on les vise** : params de `resources/unsubscribe` (2025-11-25), comportement sur double abonnement et sur URI inconnue : non lus.

## 5. Ce qui n'est pas vérifié

- Date de publication exacte de `2026-07-28` ; mot « Final » pour `2025-11-25`.
- Params et résultat de `resources/subscribe` et `unsubscribe` à `2025-11-25` (schéma tronqué à 100 000 caractères).
- Section `ErrorCodes` du schéma `2026-07-28` (au-delà de 200 000 caractères).
- Double abonnement et URI inconnue dans `resourceSubscriptions`, aux deux révisions.
- Poignée `initialize` de `2025-11-25` : pas relue.
