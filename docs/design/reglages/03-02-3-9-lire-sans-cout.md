# reglages — 3.9 Lire sans coût … 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse
Index : [reglages.md](../reglages.md)

### 3.9 Lire sans coût

**Ce que coûte une lecture.** Un système lit `settings.atlas_size` sur une
`&ShadowSettings` qu'il tient déjà : **un chargement mémoire d'un champ**, exactement ce
que coûte la lecture de n'importe quelle donnée. Ni verrou, ni opération atomique, ni
recherche par nom ou par index dans une table, ni allocation, ni copie par thread. La
structure ne contient aucun type à mutabilité intérieure (la macro le refuse, §3.3), donc
le compilateur peut garder la valeur dans un registre pour toute la boucle. Obtenir
`&ShadowSettings` coûte ce que coûte l'accès à une ressource de l'ECS (`ecs.md` §3.10),
payé une fois par exécution du système, pas par lecture. **À trancher par la mesure** (points R-M1
à R-M6 du §13, DEC-223) : la copie publiée est le défaut, et le code part avec elle ; le banc
`prep-reglages-lecture` la compare à la lecture d'une constante et à ses rivales (lecture
atomique, verrou, `arc-swap`) ; un écart au-delà du bruit avec la constante se corrige par
amendement.

**Une copie publiée par monde.** Le registre tient la résolution de référence ; chaque
monde (chaque piste) tient, pour chaque ensemble de réglages qu'un de ses systèmes lit, sa
**copie publiée** : une ressource du monde (`ecs.md` §3.10), avec les valeurs globales et
les valeurs `scope = track` résolues **pour ce monde**. Deux mondes qui avancent en même
temps sur deux workers lisent chacun la leur : rien n'est partagé entre eux, donc rien à
protéger.

| Moment | Qui | Ce qui se passe |
|--------|-----|-----------------|
| un monde naît (sa piste aussi) | le nœud S2 du lot de service (`frame.md` `f7c95d5` §3.8), exclusif, qui tient le registre dans l'entrée possédée du lot : après avoir créé le monde, il appelle `track_born(track, scene)` | le registre résout les réglages `scope = track` de la piste (sa scène, ses entrées de session) et rend leurs copies publiées, que la façade insère dans le monde avant son pas 0. S1 ne le peut pas : il passe avant S2 et ne sait pas si la commande qui crée la piste réussira |
| un module démarre | le nœud S3 du lot de service (`install`) | la façade insère dans chaque monde les copies publiées des ensembles du module, faites des valeurs résolues pour sa piste |
| un module s'arrête, ou un monde meurt | S3 pour un module ; S2 pour un monde, qui appelle `track_removed(track)` sur le registre | les copies sont retirées ; le registre retire les entrées et les valeurs de la piste ; leurs textes repartent en tâche de fond |
| une version de réglages v est prête (§3.10) | le **nœud de frontière** du pas suivant de la piste, sur un worker, qui tient le monde en exclusif (`frame.md` §3.7, étape 1c) | il applique à **ses** copies les champs changés que porte v pour cette piste : écriture des champs, marque de version de la ressource (qui réveille les systèmes réactifs), bits des champs changés. Rien d'autre : aucune résolution, aucune recherche |

Dans ce design, « étape 1c » désigne le point (c) du nœud « frontière et horloge » du graphe
d'un pas (`frame.md` §3.7, seconde passe). La mise à jour se fait donc à l'**étape 1c** de
chaque pas, comme `frame.md` le demande, et
non au point de service comme le proposait `ecs.md` : l'étape 1c tient aussi le monde en
exclusif, et elle donne au changement un numéro de pas exact par piste, que le rejeu
reproduit (ci-dessous). Les systèmes du pas k voient la nouvelle valeur ; ceux du pas k−1
ne l'ont jamais vue.

**La préparation du rendu**, qui tourne en même temps que la simulation du pas suivant
(D3), ne lit pas la ressource vivante : à l'extraction, elle copie dans l'emplacement de
la frame en vol les ensembles qu'elle déclare lire, **et seulement ceux dont la marque de
version a avancé** ; sinon elle garde sa copie précédente (accordé : un canal de publication à lui, `frame.md`
§3.9).

**Hors de l'ECS** (l'ordonnanceur, le point d'entrée `link`, les crates du socle), le
module propriétaire reçoit les valeurs à son `start` et à chaque version par l'appel
`settings_changed` (§3.10), au nœud S3 du lot de service, et les range où ses threads les lisent
(par exemple `Scheduler::apply` pour `task.*`, `ordonnanceur.md` §3.15) : c'est son
affaire, avec sa propre structure de données.

L'essai compilé (§3.11) a fait tourner, en Rust sûr, une écriture sur un stockage dense et
une boucle de 1 000 lectures d'un champ : **0 allocation** sous un allocateur de comptage
(`stats_alloc` 0.1.10, dans le seul projet d'essai ; les tests des lots comptent avec les
allocateurs que `core.md` retient par `prep-memoire` : `cap` 0.1.2 pour tout le processus, Q-E1,
et `allocation-counter` 0.8.1 par thread, Q-E2, `core.md` §10 et §12), valeur résolue et notification correctes dans les
cas « changé », « inchangé », « masqué », « hors bornes ».

### 3.10 Changer : un écrivain, des versions, chaque monde à son pas

**Trois moments de prise d'effet, ceux de la règle n°4, pas un de plus.**

| Moment | Sens précis ici | Ce qui le déclenche | Ce qui se lit entre-temps |
|--------|-----------------|---------------------|---------------------------|
| `next_boundary` (« immédiat ») | la valeur est appliquée, dans chaque monde, à l'étape 1c du premier pas qui suit sa résolution ; la simulation de ce pas la voit ; la préparation du rendu la voit à sa prochaine extraction ; un module hors de l'ECS la reçoit par `settings_changed`, au nœud S3 du lot de service qui a produit la version | l'écriture | rien d'autre : la valeur effective est celle qui tourne |
| `reload(cible)` | la valeur est résolue tout de suite, mais le consommateur ne l'applique qu'au prochain chargement de la **cible** : une ressource nommée (`resource("shadow_atlas")`, par exemple un pool qu'on refait), la **scène** du monde, le **module** (arrêt puis démarrage, au nœud S3 d'un lot de service), ou l'**hôte** (le processus) | la cible qui se recharge : à ce moment, le registre fait de la valeur résolue la valeur qui tourne et l'annonce | la valeur qui tourne **et** la valeur en attente, avec la cible (`setting.get`, `setting.pending.list`) : le redémarrage en attente reste lisible, contrairement à CL-33 |
| `build` | la valeur est fixée à la compilation (§3.13) | un nouveau build | la valeur compilée ; une écriture est refusée et dit comment changer la configuration |

Un réglage de rechargement de l'**hôte** posé par la **ligne de commande** prend effet à
ce lancement même, puisqu'elle est lue avant le gel du registre. Un réglage de
rechargement de **module** qu'on veut appliquer tout de suite s'applique en éteignant et
rallumant le module (`module.disable`, `module.enable`, `core.md` §3.7) quand le module le
permet.

**Un défaut `auto` qui lit d'autres réglages les suit.** Quand la valeur effective d'un réglage
lu change, la tâche de réglages recalcule, dans la même version, les défauts dérivés qui le
lisent (dans l'ordre des dépendances, sans cycle) ; seuls ceux-là, et seulement si leur valeur
change, entrent dans la version. Si le réglage lu prend effet par un rechargement, la valeur
dérivée **suit ce rechargement** : elle est calculée sur la valeur en attente, reste en
attente, et devient la valeur qui tourne au même lot de service que lui, jamais avant ; si son
propre `takes_effect` est plus tardif, c'est le plus tardif des deux qui vaut. Exemple, accordé
avec `frame.md` : `frame.sim.rate_hz` prend effet par `reload(resource("track_clock"))`, et
changer la cadence recharge aussi l'anneau des emplacements (`frame.md` §3.6) ;
`frame.sim.max_ticks_per_job = auto` (= `catchup_span_ms` × `rate_hz`), et par lui
`max_backlog_ticks` et `max_pending_ticks`, passent donc à leurs nouvelles valeurs au lot de
service qui pose la nouvelle ancre, en même temps que la cadence. Un défaut dérivé d'un réglage
`simulation` est rejoué comme lui : au rejeu, il est recalculé sur la valeur relevée.

**Un seul écrivain à la fois, sans verrou, sous la direction R1.** Le registre n'est écrit
que par des nœuds exclusifs du lot de service de la piste principale, l'un après l'autre :
S1 pour les valeurs, S2 pour la naissance et le retrait d'une piste (`track_born`,
`track_removed`, `frame.md` `f7c95d5` §3.8) ; le registre est dans l'entrée possédée du
lot, que le conducteur lui donne quand des entrées de réglages attendent ou qu'une piste
naît ou se retire. Direction R1 : le monde part dans un lot possédé, la frontière de
commandes est un nœud exclusif du graphe du pas, le conducteur ne tient le monde qu'entre
deux lots. Les réglages sont **globaux à l'hôte** : ils ne
peuvent pas s'écrire à la frontière d'une piste, puisque deux pistes peuvent passer leur
frontière au même instant. Leur chemin :

| # | Où | Thread | Ce qui se fait |
|---|----|--------|----------------|
| 1 | une commande `setting.*` arrive (surface, interface), ou une source préparée (fichier relu, scène chargée), ou un fait nouveau | thread du point d'entrée, de l'interface ou de la tâche de fond qui a préparé | une commande `setting.*` qui touche le registre est `scope = global` (`commandes.md` §3.15) : elle est **acceptée à la frontière de la piste principale**, où elle prend son pas et son rang dans l'ordre total ; une source préparée ou un fait nouveau entre dans la même file, au même endroit. Les arguments sont déjà désérialisés et validés pour leur forme, hors de toute frame |
| 2 | le **lot de service** qui suit ce lot de la piste principale (`frame.md` §3.8), quand des entrées attendent et que le registre est rentré | un worker, dans le nœud exclusif **S1** « registre des réglages » de ce lot (accord final, point 2 : le conducteur ne fait que décider) | le registre (possédé) entre dans l'entrée possédée du lot avec le lot d'entrées ; le nœud S1 est **la tâche de réglages**, qui écrit les valeurs : il n'y en a jamais deux en même temps, parce qu'il n'y a qu'un registre |
| 3 | la tâche de réglages (nœud S1) | un worker de service | pour chaque entrée, dans l'ordre d'arrivée : validation complète (§3.8), pose dans la source, résolution du seul réglage, comparaison ; puis, s'il y a des changements, une **version** v : pour chaque piste vivante, un tampon de champs changés (valeurs globales et valeurs de cette piste), pris dans une réserve recyclée, **déposé par S1 dans la file datée de la piste**, au premier pas qu'elle n'a pas encore commencé (`frame.md` §3.8) ; les enveloppes de réponse ; les événements |
| 4 | nœud S3 (modules) du même lot de service, puis retour du lot | un worker de service, puis le conducteur | `settings_changed` des modules dont un ensemble a changé tourne au **nœud S3** du lot (`frame.md` `b388049` §3.8 : S1 registre des réglages, S3 modules), après S1, avec son `ServiceContext` (`core.md` §3.7 : jamais sur le thread du conducteur) ; au retour du lot, le registre rentre ; le conducteur ne fait que décider de lancer le lot et de rendre ses sorties, il n'écrit pas le registre et n'appelle aucun module ; les rechargements de module demandés passent au lot de service suivant ; les réponses partent |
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

**Ce que le relevé de session écrit, pour le rejeu** (`commandes.md` §3.8.2,
`frame.md` §3.11) : chaque entrée de la file des réglages, avec son pas et son rang dans
l'ordre total de la piste principale (`commandes.md` §3.15) et la version v qu'elle a
produite ; pour un fichier relu, l'empreinte de son
contenu ; pour un fait nouveau, sa valeur ; et, **pour chaque piste, le numéro du pas où
elle a appliqué v**. Le rejeu refait les écritures dans le même ordre et force chaque piste
à appliquer v au pas relevé, ni avant ni après : un changement de cadence ou d'échelle de
temps tombe au même pas de chaque monde, quelle que soit la vitesse du rejeu. Les réglages
qui changent le résultat de la simulation se déclarent `simulation` (§3.3) : au rejeu,
leurs valeurs viennent du relevé, pas de la machine qui rejoue ; les autres (nombre de
workers…) se recalculent sur elle, ce que `frame.md` §3.11 admet.

**Un système ne change pas un réglage** (décidé : §13, question 6, DEC-108). Une commande `setting.*` est de portée `global`, pas une commande de
frontière de piste : un système qui en enverrait une ne pourrait pas avoir la garantie de
`frame.md` (« appliquée à la frontière du pas k »), puisque la valeur ne s'applique qu'au
pas où la version arrive. D'où, dans la forme de `commandes.md` (`391a616`, §3.15 et §4) et
d'`ecs.md` (`5734fe3`, §3.8) :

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
| le module propriétaire, pour ce qu'il tient hors de l'ECS | `settings_changed(&mut self, set, changed_fields, values)` de son `RunningModule`, au nœud S3 (modules) du lot de service, après S1, avec son `ServiceContext` (`core.md` §3.7) ; jamais sur le thread du conducteur ; accès exclusif à ce qu'il possède (accordé, `core.md` §3.7) | dans le lot de service qui a produit la version, seulement si un de ses ensembles a changé |
| la préparation du rendu | sa copie à l'extraction (§3.9) | à l'extraction suivante |
| les clients externes | le sujet `setting.changed {name, track?, source, cause, version, invocation, old?, new?}` (anciennes et nouvelles valeurs seulement pour les scalaires : la charge reste de taille fixe) ; `cause` : écriture, profil, fait, fichier, limite, rechargement | à la fin du nœud S1, s'il y a un abonné |

**Le démarrage est un changement comme un autre.** Au `start` d'un module, son
`settings_changed` est appelé avec **tous** les champs marqués changés, sur les valeurs
résolues, et ses copies publiées sont faites des mêmes valeurs : il n'existe pas de chemin
où un effet ne serait porté que par un rappel d'écriture et ne tournerait jamais au
démarrage (CL-31, `AUT-F24`). Le test `declared_default_is_running_value` le vérifie pour
chaque ensemble.

**Une bascule de profil** (un sélecteur qui change) recalcule l'union des réglages de
l'ancien et du nouveau profil, listes triées précalculées au chargement : coût
proportionnel à la taille des profils, jamais au nombre total de réglages ni à la longueur
d'une chaîne recalculée en entier. Budget proposé : 200 réglages ≤ 100 µs dans la tâche de
réglages `[à mesurer : bench/reglages]`.

**Une source de fichier relue** est analysée en tâche de fond, comparée à l'ancienne hors
du registre (liste des réglages dont l'entrée change), et **échangée** par la tâche de
réglages : seuls les réglages de la liste sont recalculés. Un fichier enregistré sans
changement donne une liste vide : rien n'est fait. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : relue sans `admin`, une entrée qui changerait un réglage marqué `admin` n'est pas échangée (amendement 24 point 5).

### 3.11 Les fichiers

**Format des fichiers de l'auteur : TOML 1.1** (spécification publiée en décembre 2025,
https://toml.io/en/v1.1.0), identifiant `format = "t3dd.settings.v1"` en tête de chaque
fichier. Choix fait sur les trois critères de DEC-102 (§10), **confirmé par la règle 1 du
banc préparatoire `prep-reglages-formats`** (§12, « Résultats ») : `toml_edit` lit 1 000 clés
en 0,34 ms et 10 000 en 3,5 ms (budgets 2 et 20 ms), change une clé en ne touchant qu'une
ligne pour chaque genre de valeur, et rend la position de chaque valeur et de chaque erreur
de syntaxe. Une clé par ligne, des noms
pointés entre guillemets (`"shadow.atlas_size" = 2048`), triés par le registre quand il
écrit : un changement de valeur est un diff d'une ligne, et deux auteurs qui changent deux
réglages ne se gênent pas à la fusion. **Le fichier du joueur est en JSON** (règle 2 du même
banc, ci-dessous et §12), sous le même identifiant de format, une clé par ligne lui aussi.

| Fichier | Sections | Source |
|---------|----------|--------|
| `settings/project.toml` (projet) | `[values]`, `[select]`, `[platforms] order`, `[profiles.<sélecteur>.<nom>]` | projet |
| `settings/platforms/<nom>.toml` (projet) | `[match]`, `[values]`, `[select]`, `[limits]` | plateforme |
| `settings/profiles/*.toml` (moteur, projet) | `[profiles.<sélecteur>.<nom>]` | profils : n'entrent que par un choix |
| fichier utilisateur, **en JSON** (`settings.json`) | objets `values`, `select`, `meta` (version du jeu, version du format), après la clé `format` | utilisateur |
| un fichier passé à la ligne de commande (`--settings-file`) | `[values]`, `[select]` en TOML (`.toml`), ou `values`, `select` en JSON (`.json`), d'après l'extension ; un jeu livré n'accepte que JSON | session |

**Un seul lecteur de valeurs, dans `t3dd_reflect` (accord final, point 6).** Aucun type de
réglage ne dérive `serde`. Un fichier de l'auteur se lit en deux temps (le fichier du joueur,
en JSON, suit le même schéma avec sa propre syntaxe : ci-dessous) :

1. **la syntaxe** : `toml_edit` analyse le fichier en un arbre où chaque valeur garde son
   **genre** (entier, flottant, booléen, texte, tableau, table) et sa **position** ; c'est
   le même arbre qui sert ensuite à réécrire le fichier sans perdre sa forme ;
2. **le sens** : `t3dd_settings` **parcourt l'arbre** de `toml_edit` et passe chaque valeur,
   avec sa position (`span()`), à **`ReflectReader`** de `t3dd_reflect` (`ecs.md` §3.14 et
   §4, `5734fe3`) : un lecteur à événements, **sans `serde`**, qui vérifie les genres
   strictement (un texte n'est jamais un nombre, un flottant jamais un entier, `"On"` jamais
   un booléen), contrôle les bornes en une passe, résout les alias (variantes d'énumération
   comprises), et rend des erreurs qui donnent le chemin du champ, la plage admise et la
   position. **Exigence** : une erreur par entrée fautive, avec le fichier (ou le document),
   la ligne et la colonne, **sans s'arrêter à la première**. L'écriture d'un fichier de
   l'auteur passe par `Reflect::visit`, puis par l'édition de l'arbre de `toml_edit` ; celle du
   fichier du joueur par notre écrivain JSON (ci-dessous), jamais par `toml_edit`.

Les trois garanties (lecture stricte, position de chaque erreur, réécriture sans perte de
forme, cette dernière pour les seuls fichiers de l'auteur) viennent ainsi d'un seul lecteur de
valeurs, partagé avec les commandes et la scène, et d'un seul analyseur de syntaxe TOML.

**Le fichier du joueur, en JSON (règle 2 de `prep-reglages-formats`).** La règle prenait TOML
par `toml_edit` pour ce fichier si `toml_edit` ajoutait au plus 150 Kio au jeu livré par rapport
à `serde_json` seul ; il en ajoute **161,8 Kio** (165 680 octets ; 168,1 Kio en taille des
sections, §12), lus à la lettre de la demande, comme le mainteneur l'a décidé (2026-11-17,
DEC-126). La règle donne alors JSON, « lu par un analyseur qui garde les
positions (à choisir alors), avec le même lecteur de valeurs et les mêmes contrôles ». Ce
design prend, par la décision du mainteneur du 2026-11-18 (§13, questions 7 et 8, DEC-127) :

1. **la syntaxe** : un **petit lecteur JSON à nous**, dans le module `file` de `t3dd_settings`
   (JSON de la RFC 8259, rien de plus : ni commentaire, ni virgule finale), qui produit
   directement les **événements de valeur** de `ReflectReader` (`ecs.md` §4 : table, clé,
   liste, scalaire avec son genre et son **empan**). Un nombre sans point ni exposant est un
   entier, sinon un flottant (lu par la bibliothèque standard, `str::parse`, exacte) ; une
   **clé écrite deux fois** dans un même objet est une erreur, avec sa position (`serde_json`
   lu dans une table la garde en silence : F7) ; une erreur de syntaxe rend sa ligne et sa
   colonne ; une erreur de sens ne l'arrête pas : toutes les entrées sont lues, une erreur par
   entrée fautive, comme pour TOML. **Profondeur bornée par le schéma** (invariant
   `player_file_depth_within_schema`) : le lecteur garde une pile explicite, sans appel récursif,
   et refuse (`setting.file_invalid`, avec la position) tout objet ou liste plus profond que
   l'objet du fichier plus la plus grande profondeur d'un type de réglage déclaré, calculée au gel
   du registre depuis les descripteurs de la réflexion ; la pile ne dépasse donc jamais cette
   profondeur, quel que soit le texte. Aucune bibliothèque de plus ;
2. **le sens** : `ReflectReader`, le même que pour TOML, les mêmes contrôles ;
3. **l'écriture** : notre écrivain, une clé par ligne dans l'ordre du registre, flottants par
   `zmij` (déjà lié par `serde_json`, retenu par `scene.md`). Le moteur réécrit le fichier
   entier (il n'y a ni commentaire ni mise en forme du joueur à garder : JSON n'a pas de
   commentaires), mais **rien de ce qu'il n'a pas appliqué ne se perd** : toute entrée du
   dernier fichier lu qui n'a pas été appliquée telle quelle est **recopiée à l'identique**
   (son nom et le texte d'origine de sa valeur, par l'empan que rend `ReflectReader`), après
   les entrées appliquées du même objet, dans l'ordre où elle a été lue. Cela couvre le nom
   inconnu, le domaine d'un module absent, le réglage retiré du moteur et la valeur refusée
   (hors type ou hors bornes) : chacune reste dans le fichier, non appliquée, jusqu'à
   `setting.file.migrate` (qui la renomme ou l'abandonne, avec son rapport) ou jusqu'à ce que
   le joueur choisisse une valeur pour ce réglage (la valeur refusée est alors remplacée). Une
   entrée sous un **ancien nom** (`renamed_from`) est appliquée au nouveau nom mais **garde son
   ancien nom** dans le fichier : si le joueur change cette valeur, l'écrivain remplace la valeur
   sous l'ancien nom ; seul `setting.file.migrate` renomme, avec son rapport (table ci-dessous).
   Test : `player_file_keeps_unapplied_entries`.

Ainsi **`toml_edit` n'entre pas dans le jeu livré** : la lecture et l'écriture des fichiers de
l'auteur vivent derrière l'option Cargo `author-files` de `t3dd_settings`, **déclarée comme
réglage de build** `setting.author_files` (§3.13, §9) : vrai par défaut (éditeur, outil
`t3dd`, jeu en développement), mis à faux par la préparation d'un jeu livré, aux deux sorties
« test » et « production » (DEC-113 ; la commande de préparation est à `application-native.md`,
P7), qui construit `t3dd_settings` sans l'option ; le jeu livré lit la table cuite des sources
de l'auteur (ci-dessous) et le fichier du joueur en JSON. **Sans l'option**, les commandes qui
écrivent un fichier de l'auteur (`setting.project.set`, `setting.project.clear`, et les
écritures de `setting.platform.*` et de `setting.profile.*` : `create`, `set`, `clear`,
`remove`, `match.*`, `order.set`) ainsi que `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` visant un fichier `.toml` restent au catalogue et répondent toutes
`setting.author_files_absent`, avec le message « this build reads no author file
(setting.author_files = false); the player file is the only settings file » ; elles ne font
rien d'autre. Les lectures (`setting.profile.list`, `setting.platform.list`…) répondent sur la
table cuite. Sur le fichier du joueur, `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` marchent dans tous les builds. Le poids et la vitesse de notre lecteur ne sont
pas mesurés : `[à mesurer : bench/reglages, scénario « fichier du joueur », octets ajoutés au jeu
livré par rapport à serde_json seul et temps de lecture et d'écriture de 200 clés]` ; seuils
§12.

**Le format commun avec la scène.** `scene.md` (§3.4, §3.16, §10) prend **TOML 1.1** comme ce
design, sous une forme canonique, lu en flux par `toml_parser` ; ce design prend `toml_edit`.
Ce sont deux couches sur **le même analyseur de base** : `toml_edit` 0.25.19 est bâti sur
`toml_parser` 1.1.5 (vérifié par `cargo tree` : une seule `toml_parser`, une seule `winnow`
1.0.5 dans l'arbre). Pourquoi deux couches, et non une :

| | Réglages : `toml_edit` | Scène : `toml_parser` en flux |
|---|---|---|
| taille d'un fichier | quelques dizaines à quelques milliers de lignes | jusqu'à des millions d'objets |
| qui écrit | surtout l'auteur, à la main ; l'outil change une clé à la fois | surtout l'éditeur, en entier, sous une forme canonique |
| ce qu'il faut garder à la réécriture | commentaires, ordre, mise en forme de l'auteur : l'arbre de `toml_edit` le fait | rien de plus que la forme canonique, que l'écrivain de la scène produit seul |
| ce qu'il ne faut pas | perdre une ligne de l'auteur | construire un arbre en mémoire pour 10⁶ objets |

Contrat commun, écrit ici et dans `scene.md` : même version de TOML (1.1) ; mêmes versions
de `toml_parser` et de `winnow`, montées ensemble dans un seul lot : `toml_parser` (et
`toml_writer`) **épinglées** dans `[workspace.dependencies]` sur les versions que tire
`toml_edit`, `winnow` **tenue par `Cargo.lock`** (amendement 2 : aucune crate du moteur ne nomme
`winnow`, elle n'a donc pas de clé à elle ; une clé sans crate qui la prend serait refusée par le
contrôle des entrées citées de `workspace.md` §15.2 ; `Cargo.lock` n'en garde qu'une version,
celle que tire `toml_parser`, et `cargo tree --duplicates` le vérifie à chaque changement) ; même lecteur de valeurs (`ReflectReader`, à qui la scène passe
les événements de `toml_parser` et ce design les valeurs de l'arbre de `toml_edit`) ; même table de réglages
(`[settings.values]` et `[settings.select]` d'une scène ont le sens de `[values]` et
`[select]` d'un fichier de réglages, §3.4). Une scène lit sa table `[settings]` par son
lecteur en flux et me la remet comme une source préparée (ci-dessous) ; ce design ne lit
jamais un document de scène lui-même.

**La source « scène » (ce que `scene.md` demande, §13 de ce design-là).**

- **Seul le document racine d'une piste** porte la source « scène » : c'est la règle de
  `scope = track` de ce design (§3.4), confirmée. Une entrée de la table d'une scène qui vise
  un réglage global est refusée (`setting.source_not_allowed`), gardée dans le document et
  signalée ; les réglages des documents inclus ou instanciés ne s'appliquent pas
  (`scene.settings_ignored`, côté `scene.md`).
- **Validation, une erreur par entrée.** La scène remet sa table `[settings.values]` et
  `[settings.select]` avec, pour chaque entrée, sa position (document, ligne, colonne) ; le
  registre valide chaque entrée par la même fonction que les autres chemins (§3.8) et rend
  une erreur **par entrée** avec cette position. Une entrée refusée n'est pas appliquée ;
  elle reste dans le document, telle quelle (la scène ne réécrit rien). L'entrée d'un
  réglage dont le module est absent est **gardée** et signalée
  (`setting.module_absent_kept`), et reprend effet si le module est ajouté.
- **Quand la table entre dans le registre, et à quel pas elle vaut.**
  - un monde qui **naît** de son document (chargement ou création de la piste) : la table,
    lue et validée par la tâche de fond du chargement, est portée par la commande qui crée la piste
    et donnée à `track_born(track, scene)` par le nœud S2 du lot de service, après qu'il a créé
    le monde (`frame.md` `f7c95d5` §3.8) ; les copies
    publiées du monde en sont faites avant son premier pas : elle vaut **dès le pas 0** ;
  - une table qui **change dans un document ouvert** (`scene.setting.set`, appliquée à la
    frontière de sa piste, ou document racine relu) : la scène en remet la nouvelle version
    comme source préparée dans la file des réglages ; elle est échangée par la tâche de
    réglages au lot de service suivant, et la version qui en sort vaut à l'**étape 1c du
    premier pas de cette piste qui n'a pas encore commencé** ; le pas d'application est
    relevé (§3.10).
- **Ses réglages** (`scene.*`) se déclarent par la macro, à la forme de §3.3 ; `history.*`
  appartient désormais à `t3dd_command` (accord final, point 10) et s'y déclare.

**Ce que l'essai a vérifié** (projet d'essai hors du dépôt, toolchain 1.99.1) :

- **le parcours de l'arbre**, refait pour cette forme dans un projet d'essai qui ne dépend
  que de `toml_edit` (`parse`, `display`, **sans** `serde`) : un lecteur strict d'essai (à la
  place de `ReflectReader`, qui n'est pas encore écrit) reçoit chaque valeur avec la position
  tirée de son `span()` ; il lit `3`, puis refuse `"abc"` (« found string », ligne 3,
  colonne 23), `2.7` (« found float », ligne 4, colonne 17), `"On"` pour un booléen (ligne 5,
  colonne 20) et `99` hors de 1..=8 (ligne 6, colonne 19) : **quatre erreurs, toutes les
  entrées lues**, aucune conversion ;
- `toml_edit` change une clé dans un fichier commenté et rend un texte où seule la ligne de
  cette clé a changé, commentaires et ordre gardés ;
- `toml_parser` (sans son option `unsafe`, que rien n'active), `toml_writer` et
  `toml_datetime` se déclarent `forbid(unsafe_code)` ; `toml_edit` ne contient aucun
  `unsafe` (lu dans leur source) ; chaîne de `toml_edit` sans l'option `serde` :
  `toml_parser` 1.1.5, `toml_writer` 1.2.0, `toml_datetime` 1.1.3, `winnow` 1.0.5,
  `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` 1.0.3 — ni `serde_core` ni
  `serde_spanned` ; `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses
  ok, sources ok`.

**Lire sans bloquer.** Au démarrage, avant la première frame, l'ordonnanceur n'existe pas
encore quand le registre se gèle (`core.md` §3.7 : faits, `EngineCoreSettings`, `declare`,
fichiers et gel, puis ordonnanceur) : la façade lit et analyse donc les fichiers sur son
thread de démarrage, ce qui n'est pas une frame ; ce temps entre dans le seuil
d'avertissement `setting.freeze_warn_ms`. Ensuite, toute lecture (commande `setting.file.reload`, scène
chargée) se fait en tâche de fond et
arrive à la tâche de réglages comme une source prête à échanger (§3.10). Une frame ne lit
jamais un fichier (D13).

**Écrire sans bloquer, sans perdre.** Une écriture de fichier (`setting.user.set`,
`setting.project.set`, `setting.save`…) est une commande de classe `persist` (`commandes.md`
§3.4) : la valeur est posée dans la source par la tâche de réglages, puis le fichier est écrit par
une tâche de fond, dans un fichier temporaire renommé ensuite, la version précédente
gardée par le mécanisme commun de `commandes.md` §3.4.1 (`PersistCtx::replace_file` :
lien dur ou copie, jamais zéro ; `backup.list`, `backup.restore`). Les fichiers de l'auteur sont **édités** par
`toml_edit`, qui garde ses commentaires et son ordre ; si le fichier a changé sur le
disque depuis sa lecture (empreinte de contenu), l'écriture est refusée par
`command.conflict`, avec la commande qui le relit. Le fichier du joueur est réécrit en entier
par notre écrivain JSON (ci-dessus), avec la même copie de la version précédente et le même
contrôle d'empreinte. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : le contrôle d'empreinte manque au travail de `setting.user.save` ; le lot `reglages-ecriture-admin` le code ; une entrée marquée `admin` qu'une relecture a refusée y est écrite telle que le fichier la tient, jamais depuis la mémoire (amendement 24 points 5 et 7).

**Le fichier utilisateur garde des choix, pas des différences.** Chaque valeur que
l'utilisateur a **choisie** y est écrite, même égale au défaut du moment ;
`setting.user.clear` la retire (Q-16, `AUT-F27`, CL-26 dépassé). Il vit hors du projet,
dans le dossier de configuration de l'utilisateur de la plateforme (`~/Library/Application
Support/<studio>/<jeu>/settings.json` sous macOS ; `%APPDATA%` sous Windows ;
`$XDG_CONFIG_HOME` sous Linux), chemin réglable (`setting.user_file`). Un fichier
utilisateur illisible ne fait jamais tomber le jeu : il est signalé, mis de côté sous son
nom suivi de `setting.unreadable_user_file_suffix` et de la date (rien n'est effacé), et le
jeu démarre sur les autres sources.

**Noms inconnus, modules absents, versions** (EX-18, EX-23). À la lecture d'un fichier :

| Ligne | Ce qui se passe |
|-------|-----------------|
| nom inconnu, domaine connu ou inconnu | erreur `setting.unknown` avec le fichier, la ligne, la colonne et les noms proches ; la ligne n'est pas appliquée ; le reste du fichier l'est. Avec `setting.strict_files` (CI), le démarrage échoue ; **renvoi du 2026-12-03** (amendement 26 point 4, validé par DEC-233) : sauf pour le fichier Global, dont une faute n'arrête jamais un démarrage (la CI ne le lit pas, et il ne doit pas empêcher d'ouvrir chacun des projets de la personne) |
| domaine d'un module que le projet ne prend pas | la ligne est **gardée** dans le fichier (jamais réécrite ni effacée), non appliquée, signalée par `setting.file.check` et au journal ; elle reprend effet si le module est ajouté |
| ancien nom (`renamed_from`) | appliquée au nouveau nom ; `setting.file.migrate` réécrit le fichier ; le rapport dit ce qui est renommé |
| réglage retiré du moteur | non appliquée ; le rapport de migration la liste comme abandonnée, avec sa valeur, et la ligne reste dans le fichier tant qu'on ne migre pas |
| valeur hors type ou hors bornes | erreur avec ligne et colonne, la ligne n'est pas appliquée |
| valeur au-delà d'une limite de l'appareil (fichier de plateforme ou fait, §3.6) | gardée dans la source et ramenée à la limite à la résolution, avec `setting.clamped` ; ce n'est pas une ligne refusée : `setting.strict_files` n'arrête pas le démarrage, la CI ne tournant pas sur la machine du joueur ; `setting.machine.check` montre ces valeurs machine par machine |
| `format` plus récent que le moteur | `setting.file_version_too_new` : le fichier n'est pas lu, et n'est jamais réécrit par un moteur plus ancien |

Les fichiers de l'auteur sont édités en place par `toml_edit` : ces lignes y restent d'elles-mêmes.
Le fichier du joueur est réécrit en entier, et tient la même promesse par recopie : chaque ligne
non appliquée de cette table (nom inconnu, module absent, réglage retiré, valeur refusée) est
recopiée à l'identique, et une entrée sous un ancien nom garde ce nom, jusqu'à
`setting.file.migrate` et son rapport (§3.11, « Le fichier du joueur », point 3 ;
`player_file_keeps_unapplied_entries`).

**Dans un jeu livré**, il n'y a pas de dossier de projet : les sources projet et
plateforme et les profils arrivent comme une **table déjà validée** (noms résolus en
identifiants, valeurs typées, positions d'origine gardées pour la provenance), produite au
build ; sa forme cuite est à `assets.md` (P4) et `application-native.md` (P7). Seul le
fichier utilisateur est lu et écrit comme texte par le jeu livré, en JSON, sans `toml_edit`
(option `author-files` éteinte, ci-dessus).

**Partagé ou local** (seconde passe, DEC-145, `etude-equipe.md` §3.6, §4 point 4). Ce que
l'équipe partage se versionne ; ce qui appartient à une personne ne se versionne jamais, sinon il
part dans git et ne s'en retire pas proprement :

| Fichier | Partagé ou local | Où | Dans git |
|---------|------------------|----|----------|
| `settings/project.toml`, `settings/platforms/*.toml`, `settings/profiles/*.toml`, la table `[settings]` d'une scène | **partagés** : la règle du jeu, les choix de l'auteur | le projet | oui ; une clé par ligne, triée, fusionnée par clé (ci-dessous) |
| le fichier utilisateur d'un **hôte de développement** (éditeur, outil, jeu lancé par l'outil) | **local** : les essais d'une personne sur ce projet | `<dossier de configuration de l'utilisateur>/t3dd/projects/<identité du projet>/settings.json`, hors du projet : un projet par fichier, pour qu'un réglage essayé sur l'un ne fuie pas sur l'autre | non |
| le fichier utilisateur d'un **jeu livré** | **local** : les choix du joueur | `<studio>/<jeu>/settings.json` (inchangé) | — |
| l'état de l'éditeur (disposition des fenêtres, derniers fichiers, sélection) | **local**, et **pas un réglage** : un état de l'interface (P3b) | `.t3dd/local/` dans le projet | non : `.t3dd/` est dans le `.gitignore` que `project.create` écrit (`core.md`, DEC-145) |
| le schéma des réglages (ci-dessous) | **dérivé** : il se recalcule | `.t3dd/schema/settings.schema.json` | non |

Test `dev_user_file_is_per_project_and_outside` (L3) : deux projets ouverts l'un après l'autre
gardent deux fichiers utilisateur distincts, aucun sous le dossier du projet.

**Fusionner un fichier de réglages par clé** (seconde passe, DEC-143, `etude-equipe.md` §4 point 5 :
les mêmes règles pour tout fichier de projet versionné). Une clé par ligne ne suffit pas : deux
auteurs qui changent deux réglages **voisins** font deux lignes voisines, que git rend en conflit,
comme deux champs voisins d'une scène. La fonction `file::merge3` (L3) fusionne trois versions d'un
fichier de l'auteur **par nom de réglage** et par section (`[values]`, `[select]`, profils,
plateformes, `[match]`, `[limits]`) : changée d'un côté, elle passe ; changée des deux côtés vers
deux valeurs, la nôtre reste et le conflit est rangé dans une table `[[merge_conflict]]` du même
fichier (`name`, `base`, `ours`, `theirs`), comme le décide DEC-188 (le conflit se garde dans le
fichier, qui reste valide et s'ouvre ; `project.validate` de `commandes.md` §9.2 refuse un projet qui
en garde un) ; le fichier reste du TOML valide, ses commentaires et
son ordre gardés par `toml_edit`. `setting.file.check` liste les conflits restants,
`setting.strict_files` (la CI) refuse un fichier qui en garde, et `setting.project.set` sur le nom
en cause règle le conflit et retire l'entrée. Le pilote de git `t3dd merge-driver` (`commandes.md`
§3.12.1) l'appelle pour un fichier de format `t3dd.settings.v1` ; `setting.file.merge` le fait par
commande. Le fichier du joueur, local, ne se fusionne pas. Tests `settings_merge3_disjoint_keys_clean`,
`settings_merge3_same_key_listed`, `settings_merge3_keeps_comments` (L3).

**Le schéma écrit dans le projet** (seconde passe, T-REG-4, DEC-154, `etude-p1-commandes-reglages-scene.md`
R6). `setting.schema.generate {path?}` écrit le schéma JSON 2020-12 de `setting.get_schema` (§3.14)
dans `.t3dd/schema/settings.schema.json`, à la création d'un projet et à son ouverture par
l'éditeur ; chaque fichier de l'auteur que le moteur crée porte en première ligne la directive
`#:schema ../.t3dd/schema/settings.schema.json` (chemin relatif au fichier ; **renvoi du 2026-12-03**,
amendement 26 point 4, brouillon, à valider par l'agent qui conduit : sauf le fichier Global, hors de tout
projet, pour qui un chemin relatif au projet n'a pas de sens et qui tient des réglages de plusieurs
projets), que `toml_edit` garde aux éditions suivantes : coloration, complétion et erreurs dans tout éditeur de TOML qui la lit
(Tombi : https://tombi-toml.github.io/tombi/docs/json-schema, lu par l'étude). Les fichiers de
l'auteur s'écrivent en TOML 1.0 (comme la scène, `scene.md` §3.4) ; le lecteur accepte le 1.1. Tests
`schema_file_validates_all_shipped_files` (tout fichier livré, dont ceux de `p1-simulation`, valide
contre le schéma écrit, par un validateur JSON Schema de test, `jsonschema`) et
`author_file_written_is_toml_1_0` (L3, L4).

### 3.12 La ligne de commande

`--set nom=valeur` (répétable ; `--set nom@piste=valeur` pour un réglage `scope = track`
et une piste nommée au lancement), `--settings-file chemin` et `--fact nom=valeur` (mode
développement ; c'est ainsi qu'un test lance un hôte sur une machine synthétique, §3.6). Elles écrivent dans la source **session**, avant le gel du registre, dans
l'ordre des arguments, par la même fonction que les autres chemins (§3.8) : une valeur
fausse fait échouer le lancement avec le statut 2 de `commandes.md` §3.12.1 et un message
qui donne la plage admise. Choisir un profil est un `--set` de son sélecteur. La provenance
dit « session, ligne de commande, argument n » (Q-17). Dans un jeu livré, seuls les
réglages `writer = player` sont acceptés (§3.8 ; décidé par le mainteneur, §13, question 4).
`--settings-file` lit le format que nomme l'extension du fichier, `.toml` ou `.json` (casse
ignorée) ; toute autre extension, ou aucune, fait échouer le lancement avec le statut 2 et le
code `setting.file_format_unknown`, dont le message nomme le fichier et les deux extensions
admises (le moteur ne devine pas un format au contenu). Un jeu livré, qui n'a que le lecteur
JSON (§3.11), refuse un fichier `.toml` de la même façon, avec `setting.author_files_absent`.

### 3.13 Les réglages de build

Un réglage de build reste un réglage : déclaré, décrit, borné, lisible par commande ; sa
valeur se change par la configuration du build, jamais en éditant le code. Deux formes :

- un **choix ou un booléen** devient une **option Cargo** de la crate qui le déclare
  (`math.deterministic` → l'option `deterministic` de `t3dd_math`), choisie par le
  manifeste du jeu ;
- une **valeur numérique** est lue à la compilation dans la configuration de Cargo du
  projet (section `[env]`, écrite par la commande `project.build_setting.set` de l'outil
  `t3dd`),
  par `option_env!` et une analyse en fonction constante, avec le défaut déclaré quand
  elle manque. L'essai l'a compilé et lancé sur 1.99.1 : `u32::from_str_radix` est
  utilisable en contexte constant, une valeur fausse arrête la compilation, et Cargo
  recompile la crate quand la variable change (constaté : 4 096 puis 8 192).

Le réglage de build de ce design est **`setting.author_files`** (§9) : l'option Cargo
`author-files` de `t3dd_settings`, vraie par défaut, posée à faux par la préparation d'un jeu
livré (DEC-113, P7), jamais par le manifeste d'un jeu à la main. Il passe au build pour **ce
qu'il retire du jeu livré** (DEC-101 : ce qui ne sert pas n'y est pas), mesuré par F6 de
`prep-reglages-formats` (161,8 Kio dans un programme d'essai minimal, §12), et non pour le coût
d'une lecture chaude : la règle ci-dessous ne s'y applique pas. Il se lit par `setting.get`
comme tout réglage ; l'écrire à l'exécution rend `setting.build_time`.

**La frontière entre chaud et build se mesure** (lue avec DEC-130 : tout gain lisible compte).
Un réglage lu dans une boucle chaude passe au build dès que le banc `bench/reglages`, scénario
« build contre exécution », montre que le lire comme constante est plus rapide que le lire comme
champ **au-delà du bruit du banc** (règle de DEC-103), quelle que soit la taille du gain (par
exemple parce qu'une constante permet de dérouler une boucle ou de retirer une branche). Chaque
forme gagnant sur un point (le champ garde le changement à chaud, la constante la vitesse), on
cherche d'abord à **combiner** les deux, comme DEC-130 le demande : lire le champ une fois avant
la boucle, ou choisir avant la boucle entre deux versions de la boucle compilées pour les valeurs
utiles ; le réglage ne passe au build que si aucune combinaison ne rattrape l'écart au-delà du
bruit. Un écart dans le bruit garde le réglage à chaud, et se remesure. Sans cette mesure, un
réglage est à chaud. L'ancien seuil de 2 % du temps de la boucle, qui protégeait la forme à
chaud, tombe avec DEC-130.

### 3.14 Le schéma : formulaires de l'éditeur, vocabulaire des agents

`setting.get_schema` rend un document **JSON Schema 2020-12** de tous les réglages présents,
**construit une fois** au gel du registre, mis en cache avec son empreinte (comme le
catalogue des commandes) :

- par réglage : le schéma de son type, écrit par le rédacteur de schémas unique de
  `commandes.md` (§3.3.1) à partir des descripteurs de la réflexion et des attributs
  `range`, `length`, `pattern`, `unit` ; puis les métadonnées propres aux réglages, en
  mots-clés d'annotation (`x-t3dd-default` et `x-t3dd-default-origin`, `x-t3dd-sources`,
  `x-t3dd-writer`, `x-t3dd-takes-effect`, `x-t3dd-group`, `x-t3dd-module`,
  `x-t3dd-rebuilds`, `x-t3dd-since`) ;
- l'arbre des domaines et des groupes, qui donne à un formulaire ses sections ;
- les sélecteurs, leurs profils et la **table exacte de ce que chaque profil écrit** (la
  notion de la table des écritures par niveau de Trillion3D, étude §4.5) ;
- deux formes, comme le catalogue des commandes : `index` (noms, types, bornes, une ligne
  de description) et `full` (descriptions complètes), pour que le premier chargement de
  l'éditeur ou d'un agent reste petit (leçon de l'étude : 738 Kio ramenés à 215 Kio en
  séparant les aides).

L'éditeur (P3b) construit tous ses formulaires de réglages depuis ce document, sans
formulaire écrit à la main, et la validation qu'il fait en direct est un `setting.set` en
essai à blanc : il ne peut pas annoncer une borne que le registre n'applique pas. La page
de manuel des réglages (`docs/help/en/settings/settings.md`, en anglais) est générée du même
document : l'aide ne peut pas dériver du code (Trillion3D, étude §8, piège 6).

**Reproductible (REG-10).** `setting.export` rend l'ensemble des valeurs effectives avec
leur provenance (format `t3dd.settings.v1`, section `[values]`, plus les faits) ;
`setting.import` le réapplique dans la session. La commande de chaque banc enregistre
`setting.export` à côté de ses résultats ; deux exports se comparent par `setting.diff`.

**Texte non fiable** (seconde passe, DEC-152, T-PIL-5). Une valeur `SettingText` ou une liste de
textes peut venir d'un fichier, d'une scène, d'une session ouverte par un agent : dans les résultats
de `setting.export`, `setting.get`, `setting.source.list` et `setting.list`, chaque valeur de texte
et chaque position de fichier citée sont marquées `untrusted` par le rédacteur de schémas
(`commandes.md` §3.9.4) ; une description de réglage vient du code, jamais d'un fichier. Test
`export_marks_file_texts_untrusted` (L4).

Une borne qui est un fait (`fact_limit`, §3.3) n'entre pas dans `minimum` et `maximum`,
qui restent la plage déclarée : le schéma est figé et vaut pour toutes les machines ;
l'annotation `x-t3dd-fact-limit` nomme le fait, et `setting.describe` dit la limite de
cette machine (amendement 20 point 13).

### 3.15 Aucune valeur de comportement en dur

Deux contrôles, l'un automatique, l'autre humain.

**Automatique : `dev.hardcoded.check`** (commande de l'outillage du dépôt, `xtask`, domaine
`dev`, `commandes.md` §3.14), lancée par `tools/check.sh` et par la CI. Elle analyse le
code Rust du moteur avec `syn` (option `full`, `visit`) et refuse tout **littéral
numérique** en position d'expression, sauf :

| Admis | Pourquoi |
|-------|----------|
| les attributs de déclaration (`#[setting(...)]`, `#[range]`, `#[length]`…) | c'est la déclaration elle-même |
| l'initialiseur d'un `const` ou d'un `static` dont la documentation commence par `Fixed (<sorte>):` avec l'une des quatre sortes de la règle n°4 (`math`, `format`, `standard`, `structure`) et une raison | une constante nommée et justifiée (règle n°4, « Ce qui reste une constante ») |
| les littéraux de la liste admise (`dev.hardcoded.allowed_literals`, défaut `0` et `1`) | un compteur qui démarre, un pas d'index ; pas une valeur de comportement |
| un littéral binaire ou hexadécimal opérande d'une opération de bits | un masque ou un décalage écrit en clair est un invariant de structure lisible |
| le code de test (`#[cfg(test)]`, `tests/`), les bancs et les exemples | hors du moteur livré |

Un tableau de taille littérale dans un type (`[u8; 32]`) doit passer par une constante
nommée et justifiée. **Le contrôle bloque** (DEC-108, question 5) : un littéral refusé fait
échouer l'étape `hardcoded` de `tools/check.sh` et la CI, donc la fusion du lot. Qu'il entre
bloquant dès le lot d'outillage LT de `core.md`, sans période où il ne ferait qu'avertir, est un
choix de l'architecte, conforme à l'option (a) que le mainteneur a retenue, et confirmé par lui
(DEC-224, question 9 (a)). Le taux
de fausses alertes sur le code de P1 se mesure au premier lot qui l'active `[à mesurer :
dev.hardcoded.check sur le code de P1]` ; il ne retarde pas le blocage : une fausse alerte se
lève par une constante nommée et justifiée, ou par la liste admise, qui est un réglage, donc
chaque ajout se discute et se trace.

**Humain : la relecture de conformité** garde ce qu'un outil ne peut pas juger : une
constante nommée « structure » qui est en fait un choix de comportement ; une valeur cachée
dans un calcul (`n / 2` où le 2 est une politique) ; un booléen littéral qui choisit un
comportement (`with_retry(true)`) ; un texte qui porte un comportement (un nom de fichier
par défaut) ; un défaut dont l'`origin` ne dit pas la vérité.

**DEC-105 dans C-9, sans exception.** Le test `every_setting_states_machine_dependence`
parcourt la table figée des déclarations (`SettingSetDecl`) de **toutes** les crates du
moteur, des trois compositions de modules, **y compris l'ensemble `EngineCoreSettings` que
la façade déclare pour les crates de couche 0, et l'ensemble `CommandCoreSettings` qu'elle
déclare pour `t3dd_command` (§3.3)** (`memory.*`, `journal.*`, `name.*`, `id.*`,
`module.*`, `engine.*`) et les réglages à clé développés au gel : il **échoue** pour tout
réglage qui n'a ni `machine = none` ni défaut `derived(…)`, en nommant le réglage, sa crate
et l'ensemble qui le déclare. La macro le refuse déjà à la compilation ; le test le vérifie
quand même sur la table, pour qu'une déclaration écrite autrement (un ensemble construit à
la main par la façade, un réglage à clé, un jeu) ne passe pas à côté. Un défaut dérivé doit
aussi tenir dans ses bornes sur chaque machine synthétique (§3.6), dans les mêmes crates.

**Couverture (C-9, REG-13).** Le test `settings_coverage` parcourt toutes les déclarations
de toutes les crates du moteur, `EngineCoreSettings` et `CommandCoreSettings` de la façade
comprises, pour les trois compositions de modules du test de parité
de `commandes.md` (§12) : chaque réglage a un défaut dans ses bornes et son `origin`, des
bornes, une unité, une description, au moins une source autre que le défaut, un `writer`,
un moment d'effet (et sa raison s'il n'est pas immédiat), un groupe ou `group = none`,
`machine = none` ou un défaut dérivé ; son défaut tient dans ses bornes **sur chaque
machine synthétique de §3.6** et pour chaque profil d'hôte ; il se lit et s'écrit par le
terminal, par MCP et par UTCP (aller-retour `setting.set` puis `setting.get` sur chacune,
par le banc de parité de `commandes.md`) ; et `setting.describe` rend son schéma. Le
résultat est un rapport (`setting.coverage.check`) que le rapport de chaque chantier
recopie, avec la liste des `to_measure` et celle des `machine = none` dont l'origine est
une mesure sur la machine de mesure (à relire, DEC-105).

### 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| tous | la macro `Settings`, les six sources, les trois moments, les défauts dérivés et la table des machines synthétiques, les codes `setting.*`, le contrôle des valeurs en dur, le test C-9 | la liste de ses réglages, leurs défauts et la règle de chacun qui dépend du matériel, dans sa table « Réglages » |
| `core.md` | l'ensemble de réglages de la façade pour les crates de couche 0 (`EngineCoreSettings`), et `CommandCoreSettings` pour `t3dd_command` (§3.3) ; l'appel `settings_changed` (nœud S3) ; la tâche de réglages (nœud S1) et la file des réglages ; les faits du socle, dont la mémoire permise et la pression | voir §13 |
| `frame.md` | les versions de réglages à appliquer à l'étape 1c ; l'adresse `nom@piste` ; le relevé des pas d'application | la file datée de chaque piste, l'étape 1c, le rejeu |
| `ordonnanceur.md` | les défauts dérivés de `task.*`, recalculés quand la topologie change | `Scheduler::apply`, la relecture de la topologie |
| `frame.md` (pistes appariées, DEC-136) | les valeurs imposées d'une piste `mirror`, posées au même pas que chez son autorité ; l'empreinte des réglages `simulation` (§3.17) | l'appariement, la marche liée |
| `ecs.md` | des ensembles publiés comme ressources, mis à jour à l'étape 1c | les ressources, leur marque de version, la réflexion et son lecteur de valeurs |
| `commandes.md` | les commandes `setting.*` et le sujet `setting.changed` dans la forme de son §3.11 | voir §13 |
| `niveaux-de-rendu.md` (P3) | sélecteurs, profils, groupes, faits, limites, schéma des écritures par profil | le contenu des niveaux, la mesure de la machine, l'adaptation en cours de jeu |
| `scene.md` | le sens de la source « scène » et la validation des valeurs | leur stockage dans le document, les commandes `scene.setting.*` |
| `editeur.md` (P3b) | le schéma, les commandes, la provenance | les formulaires |
| `export-web.md` (P8b) | `setting.export` et le schéma | la table de correspondance avec Trillion3D (§8, « Export web ») |

