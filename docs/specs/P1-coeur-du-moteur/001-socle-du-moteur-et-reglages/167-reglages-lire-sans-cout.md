# reglages — 3.9 Lire sans coût … 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse (partie 1/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

### 3.9 Lire sans coût

**Ce que coûte une lecture.** Un système lit `settings.atlas_size` sur une
`&ShadowSettings` qu'il tient déjà : **un chargement mémoire d'un champ**, exactement ce
que coûte la lecture de n'importe quelle donnée. Ni verrou, ni opération atomique, ni
recherche par nom ou par index dans une table, ni allocation, ni copie par thread. La
structure ne contient aucun type à mutabilité intérieure (la macro le refuse, §3.3), donc
le compilateur peut garder la valeur dans un registre pour toute la boucle. Obtenir
`&ShadowSettings` coûte ce que coûte l'accès à une ressource de l'ECS (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10),
payé une fois par exécution du système, pas par lecture. **À trancher par la mesure** (points R-M1
à R-M6 du §13, DEC-223) : la copie publiée est le défaut, et le code part avec elle ; le banc
`prep-reglages-lecture` la compare à la lecture d'une constante et à ses rivales (lecture
atomique, verrou, `arc-swap`) ; un écart au-delà du bruit avec la constante se corrige par
amendement.

**Une copie publiée par monde.** Le registre tient la résolution de référence ; chaque
monde (chaque piste) tient, pour chaque ensemble de réglages qu'un de ses systèmes lit, sa
**copie publiée** : une ressource du monde (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10), avec les valeurs globales et
les valeurs `scope = track` résolues **pour ce monde**. Dans une passe ouverte, `current` ne
rend jamais une copie de monde en retard : elle ne rend rien. Deux mondes qui avancent en même
temps sur deux workers lisent chacun la leur : rien n'est partagé entre eux, donc rien à
protéger.

| Moment | Qui | Ce qui se passe |
|--------|-----|-----------------|
| un monde naît (sa piste aussi) | le nœud S2 du lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `f7c95d5` §3.8), exclusif, qui tient le registre dans l'entrée possédée du lot : après avoir créé le monde, il appelle `track_born(track, scene)` | le registre résout les réglages `scope = track` de la piste (sa scène, ses entrées de session) et rend leurs copies publiées, que la façade insère dans le monde avant son pas 0. S1 ne le peut pas : il passe avant S2 et ne sait pas si la commande qui crée la piste réussira |
| un module démarre | le nœud S3 du lot de service (`install`) | la façade insère dans chaque monde les copies publiées des ensembles du module, faites des valeurs résolues pour sa piste |
| un module s'arrête, ou un monde meurt | S3 pour un module ; S2 pour un monde, qui appelle `track_removed(track)` sur le registre | les copies sont retirées ; le registre retire les entrées et les valeurs de la piste ; leurs textes repartent en tâche de fond |
| une version de réglages v est prête (§3.10) | le **nœud de frontière** du pas suivant de la piste, sur un worker, qui tient le monde en exclusif (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, étape 1c) | il applique à **ses** copies les champs changés que porte v pour cette piste : écriture des champs, marque de version de la ressource (qui réveille les systèmes réactifs), bits des champs changés. Rien d'autre : aucune résolution, aucune recherche |

Dans ce design, « étape 1c » désigne le point (c) du nœud « frontière et horloge » du graphe
d'un pas (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, seconde passe). La mise à jour se fait donc à l'**étape 1c** de
chaque pas, comme `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` le demande, et
non au point de service comme le proposait `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : l'étape 1c tient aussi le monde en
exclusif, et elle donne au changement un numéro de pas exact par piste, que le rejeu
reproduit (ci-dessous). Les systèmes du pas k voient la nouvelle valeur ; ceux du pas k−1
ne l'ont jamais vue.

**La préparation du rendu**, qui tourne en même temps que la simulation du pas suivant
(D3), ne lit pas la ressource vivante : à l'extraction, elle copie dans l'emplacement de
la frame en vol les ensembles qu'elle déclare lire, **et seulement ceux dont la marque de
version a avancé** ; sinon elle garde sa copie précédente (accordé : un canal de publication à lui, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
§3.9).

**Hors de l'ECS** (l'ordonnanceur, le point d'entrée `link`, les crates du socle), le
module propriétaire reçoit les valeurs à son `start` et à chaque version par l'appel
`settings_changed` (§3.10), au nœud S3 du lot de service, et les range où ses threads les lisent
(par exemple `Scheduler::apply` pour `task.*`, `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.15) : c'est son
affaire, avec sa propre structure de données.

L'essai compilé (§3.11) a fait tourner, en Rust sûr, une écriture sur un stockage dense et
une boucle de 1 000 lectures d'un champ : **0 allocation** sous un allocateur de comptage
(`stats_alloc` 0.1.10, dans le seul projet d'essai ; les tests des lots comptent avec les
allocateurs que `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` retient par `prep-memoire` : `cap` 0.1.2 pour tout le processus, Q-E1,
et `allocation-counter` 0.8.1 par thread, Q-E2, `001-core-sommaire-et-validation.md` §10 et §12), valeur résolue et notification correctes dans les
cas « changé », « inchangé », « masqué », « hors bornes ».

### 3.10 Changer : un écrivain, des versions, chaque monde à son pas

**Trois moments de prise d'effet, ceux de la règle n°4, pas un de plus.**

| Moment | Sens précis ici | Ce qui le déclenche | Ce qui se lit entre-temps |
|--------|-----------------|---------------------|---------------------------|
| `next_boundary` (« immédiat ») | la valeur est appliquée, dans chaque monde, à l'étape 1c du premier pas qui suit sa résolution ; la simulation de ce pas la voit ; la préparation du rendu la voit à sa prochaine extraction ; un module hors de l'ECS la reçoit par `settings_changed`, au nœud S3 du lot de service qui a produit la version | l'écriture | rien d'autre : la valeur effective est celle qui tourne |
| `reload(cible)` | la valeur est résolue tout de suite, mais le consommateur ne l'applique qu'au prochain chargement de la **cible** : une ressource nommée (`resource("shadow_atlas")`, par exemple un pool qu'on refait), la **scène** du monde, le **module** (arrêt puis démarrage, au nœud S3 d'un lot de service), ou l'**hôte** (le processus) | la cible qui se recharge : à ce moment, le registre fait de la valeur résolue la valeur qui tourne et l'annonce | la valeur qui tourne **et** la valeur en attente, avec la cible (`setting.get`, `setting.pending.list`) : le redémarrage en attente reste lisible (CL-33) |
| `build` | la valeur est fixée à la compilation (§3.13) | un nouveau build | la valeur compilée ; une écriture est refusée et dit comment changer la configuration |

Un réglage de rechargement de l'**hôte** posé par la **ligne de commande** prend effet à
ce lancement même, puisqu'elle est lue avant le gel du registre. Un réglage de
rechargement de **module** qu'on veut appliquer tout de suite s'applique en éteignant et
rallumant le module (`module.disable`, `module.enable`, `001-core-sommaire-et-validation.md` §3.7) quand le module le
permet.

**Un défaut `auto` qui lit d'autres réglages les suit.** Quand la valeur effective d'un réglage
lu change, la tâche de réglages recalcule, dans la même version, les défauts dérivés qui le
lisent (dans l'ordre des dépendances, sans cycle) ; seuls ceux-là, et seulement si leur valeur
change, entrent dans la version. Si le réglage lu prend effet par un rechargement, la valeur
dérivée **suit ce rechargement** : elle est calculée sur la valeur en attente, reste en
attente, et devient la valeur qui tourne au même lot de service que lui, jamais avant ; si son
propre `takes_effect` est plus tardif, c'est le plus tardif des deux qui vaut. Exemple, accordé
avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : `frame.sim.rate_hz` prend effet par `reload(resource("track_clock"))`, et
changer la cadence recharge aussi l'anneau des emplacements (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) ;
`frame.sim.max_ticks_per_job = auto` (= `catchup_span_ms` × `rate_hz`), et par lui
`max_backlog_ticks` et `max_pending_ticks`, passent donc à leurs nouvelles valeurs au lot de
service qui pose la nouvelle ancre, en même temps que la cadence. Un défaut dérivé d'un réglage
`simulation` est rejoué comme lui : au rejeu, il est recalculé sur la valeur relevée.

**Un seul écrivain à la fois, sans verrou, sous la direction R1.** Le registre n'est écrit
que par des nœuds exclusifs du lot de service de la piste principale, l'un après l'autre :
S1 pour les valeurs, S2 pour la naissance et le retrait d'une piste (`track_born`,
`track_removed`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `f7c95d5` §3.8) ; le registre est dans l'entrée possédée du
lot, que le conducteur lui donne quand des entrées de réglages attendent ou qu'une piste
naît ou se retire. Direction R1 : le monde part dans un lot possédé, la frontière de
commandes est un nœud exclusif du graphe du pas, le conducteur ne tient le monde qu'entre
deux lots. Les réglages sont **globaux à l'hôte** : ils ne
peuvent pas s'écrire à la frontière d'une piste, puisque deux pistes peuvent passer leur
frontière au même instant. Leur chemin :

| # | Où | Thread | Ce qui se fait |
|---|----|--------|----------------|
| 1 | une commande `setting.*` arrive (surface, interface), ou une source préparée (fichier relu, scène chargée), ou un fait nouveau | thread du point d'entrée, de l'interface ou de la tâche de fond qui a préparé | une commande `setting.*` qui touche le registre est `scope = global` (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15) : elle est **acceptée à la frontière de la piste principale**, où elle prend son pas et son rang dans l'ordre total ; une source préparée ou un fait nouveau entre dans la même file, au même endroit. Les arguments sont déjà désérialisés et validés pour leur forme, hors de toute frame |
| 2 | le **lot de service** qui suit ce lot de la piste principale (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), quand des entrées attendent et que le registre est rentré | un worker, dans le nœud exclusif **S1** « registre des réglages » de ce lot (accord final, point 2 : le conducteur ne fait que décider) | le registre (possédé) entre dans l'entrée possédée du lot avec le lot d'entrées ; le nœud S1 est **la tâche de réglages**, qui écrit les valeurs : il n'y en a jamais deux en même temps, parce qu'il n'y a qu'un registre |
| 3 | la tâche de réglages (nœud S1) | un worker de service | pour chaque entrée, dans l'ordre d'arrivée : validation complète (§3.8), pose dans la source, résolution du seul réglage, comparaison ; puis, s'il y a des changements, une **version** v : pour chaque piste vivante, un tampon de champs changés (valeurs globales et valeurs de cette piste), pris dans une réserve recyclée, **déposé par S1 dans la file datée de la piste**, au premier pas qu'elle n'a pas encore commencé (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) ; les enveloppes de réponse ; les événements |
| 4 | nœud S3 (modules) du même lot de service, puis retour du lot | un worker de service, puis le conducteur | `settings_changed` des modules dont un ensemble a changé tourne au **nœud S3** du lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `b388049` §3.8 : S1 registre des réglages, S3 modules), après S1, avec son `ServiceContext` (`001-core-sommaire-et-validation.md` §3.7 : jamais sur le thread du conducteur) ; au retour du lot, le registre rentre ; le conducteur ne fait que décider de lancer le lot et de rendre ses sorties, il n'écrit pas le registre et n'appelle aucun module ; les rechargements de module demandés passent au lot de service suivant ; les réponses partent |
| 5 | frontière du pas suivant de chaque piste | le nœud de frontière, sur un worker, monde en exclusif | **étape 1c** : application de v à ses copies publiées (§3.9) ; le tampon vidé retourne à la réserve |

Ce que coûte une écriture scalaire, dans la tâche de réglages : validation, pose dans une
case préallouée, résolution sur douze positions au plus, puis les limites, comparaison ;
**égale : on s'arrête là** — ni version, ni tampon, ni événement, ni réveil d'une piste.
Différente : une entrée de taille fixe dans le tampon de chaque piste concernée, et
l'événement `setting.changed` **s'il a un abonné**. À l'étape 1c : une écriture de champ par
entrée, la marque de version de la ressource, un bit. Budgets proposés : **≤ 1 µs** par
réglage scalaire changé dans la tâche ; **≤ 50 ns** par champ appliqué à l'étape 1c ;
**0 allocation** à l'étape 1c, et **0 allocation dans la tâche pour une écriture
scalaire** en régime établi (tampons recyclés). Une écriture de texte ou de liste alloue
dans la tâche : la valeur neuve est allouée par le thread qui a désérialisé l'appel, puis
clonée une fois par piste qui la reçoit ; l'ancienne repart en tâche de fond
`[à mesurer : banc annoncé bench/reglages]`.

**Les lectures par commande** (`setting.get`, `setting.source.list`,
`setting.pending.list`) passent aussi par la tâche de réglages : elles voient un état
cohérent, sans copie publiée de plus. Latence : jusqu'au lot de service qui suit le lot
de la piste principale, plus la tâche ; attendue sous la durée d'une frame en régime
ordinaire `[à mesurer : bench/reglages, scénario « plusieurs mondes », délai p50 et p99]`. Les métadonnées figées (`setting.list`,
`setting.describe`, `setting.get_schema`) se lisent tout de suite, sans le registre.

**Ce que le relevé de session écrit, pour le rejeu** (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2,
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11) : chaque entrée de la file des réglages, avec son pas et son rang dans
l'ordre total de la piste principale (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15) et la version v qu'elle a
produite ; pour un fichier relu, l'empreinte de son
contenu ; pour un fait nouveau, sa valeur ; et, **pour chaque piste, le numéro du pas où
elle a appliqué v**. Le rejeu refait les écritures dans le même ordre et force chaque piste
à appliquer v au pas relevé, ni avant ni après : un changement de cadence ou d'échelle de
temps tombe au même pas de chaque monde, quelle que soit la vitesse du rejeu. Les réglages
qui changent le résultat de la simulation se déclarent `simulation` (§3.3) : au rejeu,
leurs valeurs viennent du relevé, pas de la machine qui rejoue ; les autres (nombre de
workers…) se recalculent sur elle, ce que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11 admet.

**Un système ne change pas un réglage** (décidé : §13, question 6, DEC-108). Une commande `setting.*` est de portée `global`, pas une commande de
frontière de piste : un système qui en enverrait une ne pourrait pas avoir la garantie de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (« appliquée à la frontière du pas k »), puisque la valeur ne s'applique qu'au
pas où la version arrive. D'où, dans la forme de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`391a616`, §3.15 et §4) et
d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`5734fe3`, §3.8) :

- une commande n'est envoyable par un système que si sa portée est `track` : le trait
  `SystemSendable`, que la macro des commandes implémente **pour elles seules** ;
- `DeferredWriter::send` (le seul moyen qu'a un système d'envoyer une commande) exige ce
  trait : une écriture de réglage envoyée par un système **ne compile pas** ;
- sur les chemins où le type de la commande n'est pas connu à la compilation (un
  identifiant lu dans une donnée, du code de jeu rechargé), le refus nommé
  `command.not_sendable_from_system`.

Ce qui doit changer pendant la partie, sous le contrôle du jeu (une difficulté qui
s'adapte), est une donnée du monde, pas un réglage.

| Qui est prévenu | Comment | Quand |
|-----------------|---------|-------|
| les systèmes d'un monde qui lisent l'ensemble | la marque de version de la ressource : un système réactif tourne au pas où v est appliquée, et lit les **champs changés** (un ensemble de bits par ensemble de réglages, remis à zéro à l'étape 1c suivante) pour ne refaire que ce qui dépend du champ | au pas qui applique v, dans chaque monde |
| le module propriétaire, pour ce qu'il tient hors de l'ECS | `settings_changed(&mut self, set, changed_fields, values)` de son `RunningModule`, au nœud S3 (modules) du lot de service, après S1, avec son `ServiceContext` (`001-core-sommaire-et-validation.md` §3.7) ; jamais sur le thread du conducteur ; accès exclusif à ce qu'il possède (accordé, `001-core-sommaire-et-validation.md` §3.7) | dans le lot de service qui a produit la version, seulement si un de ses ensembles a changé |
| la préparation du rendu | sa copie à l'extraction (§3.9) | à l'extraction suivante |
| les clients externes | le sujet `setting.changed {name, track?, source, told_by_source, cause, version, invocation, old?, new?}` (anciennes et nouvelles valeurs seulement pour les scalaires : la charge reste de taille fixe) ; `cause` : écriture, profil, fait, fichier, limite, rechargement | à la fin du nœud S1, s'il y a un abonné |

**Le démarrage est un changement comme un autre.** Au `start` d'un module, son
`settings_changed` est appelé avec **tous** les champs marqués changés, sur les valeurs
résolues, et ses copies publiées sont faites des mêmes valeurs : il n'existe pas de chemin
où un effet ne serait porté que par un rappel d'écriture et ne tournerait jamais au
démarrage (CL-31, `AUT-R24`). Le test `declared_default_is_running_value` le vérifie pour
chaque ensemble.

**Une bascule de profil** (un sélecteur qui change) recalcule l'union des réglages de
l'ancien et du nouveau profil, listes triées précalculées au chargement : coût
proportionnel à la taille des profils, jamais au nombre total de réglages ni à la longueur
d'une chaîne recalculée en entier. Budget proposé : 200 réglages ≤ 100 µs dans la tâche de
réglages `[à mesurer : bench/reglages]`.

**Une source de fichier relue** est analysée en tâche de fond, comparée à l'ancienne hors
du registre (liste des réglages dont l'entrée change), et **échangée** par la tâche de
réglages : seuls les réglages de la liste sont recalculés. Un fichier enregistré sans
changement donne une liste vide : rien n'est fait. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : relue sans `admin`, une entrée qui changerait un réglage marqué `admin` n'est pas échangée (la décision 24 (`202-reglages-decision-024-validation.md`) point 5).

