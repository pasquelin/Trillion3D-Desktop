Index : [001-core-sommaire-et-validation.md](001-core-sommaire-et-validation.md)

# core — Le transport par processus enfant (`t3dd_process_transport`)

Ce texte dit ce que fait le code. Il remplace la précision retirée du dépôt (historique git, texte
`072-le-transport-d-un-fournisseur-de-commandes-par-processus`). Il ne promet rien de plus.

La crate est un outil (`kind = "tool"`) : aucun jeu ne la lie. Elle sert à l'outil `t3dd`, à
la construction des shaders et à l'outillage. L'éditeur ne la lie pas encore. Elle ne déclare aucun
réglage.

## Les points

Les commentaires du code citent ces numéros.

**Point 2 — La place.** Aucun jeu ne lance un fournisseur de commandes : la crate reste hors des jeux.

**Point 3 — Les options de construction.**

| Option | Ce qu'elle construit |
|---|---|
| `provider` (par défaut) | le transport d'un fournisseur de commandes (`ChildTransport`) |
| `runs` | les lancements ponctuels (`ToolRuns`, point 17) |
| `held` | un programme lancé une fois, son arbre tenu (`TreeHeld::launch_held`) |
| `test-support` | l'horloge des échéances dans la main d'un essai, hors d'un jeu livré |

Sans option, il reste l'attente sans récolte (point 5, sous Unix seulement) et la recherche d'un
programme (point 18).

**Point 4 — La surface du transport.** `provider_declaration` fait le fournisseur, servi par un
`ChildTransport` qui réalise `t3dd_command::ProviderTransport`. Aucune de ses fonctions n'attend.
Le programme donne un `LaunchSource` :

- `describe` dit le programme, le dossier, les mots de tête, la capacité de la file et la plus longue
  ligne d'événement ; il est lu à la naissance du fil du transport et à chaque lecture du catalogue ;
- `call_settings` dit l'échéance d'un appel, le nom de son réglage, la longueur gardée de la fin du
  flux d'erreur et la pause devant un enfant figé ; il est lu à chaque appel, et la pause est relue à
  chaque tour d'attente devant cet enfant.

**Point 5 — L'attente sans récolte.** La fin du chef d'un arbre s'attend sans sondage : `waitid`
sans récolte sous Unix, attente de sa poignée sous Windows. Une pause n'existe que sous Unix, tant
qu'un enfant est figé de l'extérieur. Ce code est écrit une fois, pour le transport et l'outillage.

**Point 6 — Le flux d'erreur.** Un fil à lui (`provider-read`) lit le tube pendant l'appel. Une ligne
dont le premier mot commence par un domaine du fournisseur, puis un point, est un événement : elle
part à `ProviderReply::event`, sans allocation. La fin d'un appel n'attend jamais la fin du tube :
sous Unix, un vidage borné ; sous Windows, une attente bornée par l'échéance de l'appel et par
`STREAM_END_WAIT`.

**Point 7 — L'arbre tenu.** L'arbre d'un appel est tenu dès sa création : un groupe à lui sous Unix,
un objet de travail sous Windows. Sans groupe ni objet, rien n'est lancé. Le dernier signal part
avant la récolte du chef, jamais après. Un arbre qu'un fil tombé laisse est arrêté et récolté.

**Point 8 — La fin gardée et les lignes trop longues.** Chaque ligne entre dans une fin bornée
(`error_tail_bytes`), donnée avec un échec. Une ligne plus longue que la plus longue ligne
d'événement est coupée, et non transmise ; le journal le dit une fois par appel.

**Point 9 — Les fils.** Trois fils naissent à la première demande et vivent jusqu'à `close` :
`provider-transport` (file, échéance, lancement, dernier signal, récolte, issue), `provider-wait`
(point 5) et `provider-read` (point 6). Au repos, aucun ne se réveille. Un fil tombé est refait au
lancement suivant.

**Point 10 — La file et l'annulation.** Un appel vole à la fois ; les autres attendent dans l'ordre
d'arrivée. Une file pleine répond `Busy`. L'annulation d'un appel en attente le retire ; celle d'un
appel en vol arrête son arbre.

**Point 11 — L'issue d'un appel.**

- annulé : `Cancelled` ;
- échéance passée : `TimedOut`, avec la durée et le nom du réglage ;
- sortie écrite : `Written`, lue d'un fichier à lui, retiré avec l'appel ;
- sortie plus grande que la demande : `TooLarge` ;
- sortie vide ou illisible, ou fin du programme que l'attente n'a pas pu lire : `Failed`, avec la fin
  du flux d'erreur.

Une échéance plus longue que `LONGEST_CALL_WAIT` (une heure) refuse le lancement. Les fichiers de
sortie plus vieux que cette durée sont retirés à la naissance du fil du transport.

Le fichier de sortie est dans le sous-dossier `t3dd-provider` du dossier temporaire du système. Son nom
porte le numéro du processus, celui du transport et celui de l'appel : deux transports ne partagent
aucun fichier. Un nom déjà pris n'est jamais écrasé.

**Point 14 — Les bornes des réglages.** La crate écrit une fois les bornes, que les programmes
reprennent dans leurs réglages :

| Valeur | Moins | Plus |
|---|---:|---:|
| échéance d'un appel (ms) | 1 000 | 3 600 000 |
| capacité de la file | 1 | 4 096 |
| fin du flux d'erreur (octets) | 0 | 65 536 |
| plus longue ligne d'événement (octets) | 256 | 65 536 |
| pause devant un enfant figé (ms) | 10 | 10 000 |
| lancements ponctuels en vol | 1 | 1 024 |

L'échéance d'un lancement ponctuel ne dépasse pas sept jours (`RUN_DEADLINE_MOST`).

**Point 15 — Windows.** L'objet de travail vient de `process-wrap`. Il tue ses processus à la
fermeture de sa dernière poignée.

**Point 16 — Les essais.** Les essais du transport passent par de vrais processus : le programme
d'essai se relance lui-même dans un rôle (écrire des lignes, lancer un petit-fils, attendre).

**Point 17 — Les lancements ponctuels (`ToolRuns`, option `runs`).** Chaque lancement rend la main
aussitôt. Son arbre s'arrête à son échéance, à `cancel`, à la fin de son chef et avec son
propriétaire. Sa fin est rendue par `take_ended`, après un réveil (`ServiceWaker`). iOS, iPadOS et
tvOS ne lancent rien : chaque lancement finit `NotLaunched`.

- **(f) L'attente groupée.** Un seul fil, né au premier lancement : `pidfd` et `epoll` sous Linux ;
  `SIGCHLD` et `poll` sous les autres Unix ; `tokio` sur un fil sous Windows. Un lanceur qui ignore
  `SIGCHLD`, ou un Linux sans descripteur de processus, prend un fil par lancement ; le journal le
  dit une fois. Sous un lanceur qui ignore `SIGCHLD`, le système peut récolter le programme avant la
  lecture de sa fin. Ce lancement finit alors `NotLaunched`, avec cette raison, et un petit-fils
  qu'il laisse n'est pas arrêté. L'échéance et `cancel` arrêtent toujours l'arbre entier.
- **(i) L'arbre.** Sous Unix, c'est l'arbre du point 7. Sous Windows, c'est l'objet de travail de
  `process-wrap` sur `tokio`.

**Point 18 — La recherche d'un programme.** `programs_on_path` cherche un programme dans le chemin du
système. Elle se construit sans option, sur tous les systèmes.

**Point 19 — Les essais des lancements.** Les essais de `ToolRuns` lancent de vrais programmes.

## Limites connues

- **Unix, propriétaire tué.** Si le programme qui tient le transport meurt d'un coup, l'arbre de son
  appel vit jusqu'à sa fin. L'outil `t3dd` reçoit Ctrl-C et arrête ses arbres avant de sortir.
- **Unix, descendant parti.** Un descendant qui quitte le groupe exprès (`setsid`, `setpgid`) n'est
  pas arrêté.
- **Windows, tube tenu hors de l'objet.** Si un programme hors de l'objet de travail garde le tube
  d'erreur, l'appel finit au plus tard à son échéance. Les appels suivants répondent `Failed` jusqu'à
  la fin de ce programme ; le journal le dit une fois.
