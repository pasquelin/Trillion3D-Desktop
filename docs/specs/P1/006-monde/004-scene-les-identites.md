# scene — 3. Architecture … 3.10 Plusieurs documents (partie 2/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

### 3.8 Les identités

**L'identité d'un objet est un `StableId` de 128 bits** (`core.md` §3.3), écrite dans son bloc.
Elle ne dépend ni du nom, ni du parent, ni du fichier, ni de la tranche. Deux familles, que l'on
distingue par un bit (le bit de poids fort de la part de session vaut 0 pour une graine tirée ;
tranché au point 13 du tour d'accord, `core.md` l'écrit) :

| Famille | Forme | Qui la crée | Quand |
|---------|-------|-------------|-------|
| **tirée** | 64 bits de graine de session, 64 bits de rang | la source d'identifiants du **contexte de commande** (`commandes.md` §3.8.3) : celle de la session, ou celle du script en cours de rejeu | à la création d'un objet par commande (`scene.object.create`, copie, détachement d'une instance) ; jamais à la lecture, jamais dans une frame |
| **dérivée** | empreinte de 128 bits (BLAKE3 de `core.md`, `ContentHash`) de la chaîne des identifiants d'instance et de l'identifiant d'origine, bit de poids fort à 1 | la projection et la résolution d'une composition (§3.9) | à chaque projection ; jamais écrite dans un fichier source ; même valeur sur toutes les machines, sans échange |

**Pourquoi la graine est celle de la session, pas celle du document.** Deux personnes qui
partent du même commit et créent chacune des objets dans le même document doivent obtenir des
identifiants différents : une graine et un compteur rangés dans le document leur donneraient les
mêmes. La graine de session est tirée par la façade au démarrage (`core.md` ; 63 bits d'entropie
une fois le bit de famille réservé), ou fixée par `id.session_seed` ; deux sessions données ont
une chance sur 2⁶³ de tirer la même graine (et une collision serait détectée, ci-dessous). Rien ne
passe par l'horloge.

**État restaurable, rejeu identique.** Le module ne garde aucune source à lui : il prend
celle que le contexte de commande lui donne (`EditCtx`, accepté par `commandes.md` §3.8.1). Un pas d'annulation garde les identifiants qu'il a tirés ; **refaire** les
réutilise au lieu d'en tirer de neufs. Rejouer un script depuis le même document, avec sa graine
et son rang de départ, redonne les mêmes identifiants (`frame.md` §3.11).

**Formes textuelles** (pour le fichier, les commandes et `ObjectRef`, que `commandes.md` attend) :

| Forme | Exemple | Sens |
|-------|---------|------|
| identifiant stable | `1f2c4a1b7e3d5f60-000000000000002a` | 16 chiffres hexadécimaux minuscules, un tiret, 16 chiffres : 33 caractères, triables comme du texte (point 13 du tour d'accord) |
| chemin | `/Level/Props/Crate` | depuis la racine du document visé (argument `document` ; à défaut, le seul document ouvert en édition sur la piste de l'enveloppe, sinon `scene.document_required`, §9) ; segments séparés par `/` ; `\/` et `\\` échappent un `/` et un `\` dans un nom |
| poignée de session | `17v3` | `EntityHandle` de `ecs.md` ; valable le temps du processus ; périmée, rend `stale_reference` |

Un `ObjectRef` accepte les trois ; un résultat rend toujours l'identifiant **et** le chemin
**et** la poignée de l'entité projetée dans le monde visé, quand elle existe. Un chemin qui
désigne plusieurs objets rend `scene.ambiguous_path` avec la liste de leurs identifiants.

**Noms et chemins.** Le nom est un champ de l'objet. Deux frères peuvent porter le même nom (une
fusion peut en produire, et on ne refuse pas d'ouvrir un document pour cela) ; une création par
commande, elle, reçoit un nom libre parmi ses frères (« Crate 2 ») quand
`scene.names.auto_unique` est vrai. Le chemin est **calculé** à la demande (EX-14), jamais stocké.

**L'ordre des frères** est une clé d'ordre par enfant (`order`), un texte comparé
lexicographiquement sur l'alphabet `0-9A-Za-z` : insérer entre deux frères choisit une clé
entre les leurs, sans renuméroter personne (indexation fractionnaire, §8). Deux insertions
concurrentes au même endroit peuvent recevoir la même clé : l'égalité se départage par
l'identifiant, l'ordre reste total et identique partout.

**Après une fusion par git, une copie, une erreur de manipulation.**

| Situation | Détection | Ce qui est fait | Ce que voit l'auteur |
|-----------|-----------|-----------------|----------------------|
| deux auteurs ont créé des objets en même temps | git | rien : graines différentes, identifiants différents ; leurs blocs tombent sous leur parent, dans l'ordre de la hiérarchie, en général à des endroits différents du fichier, mais deux objets neufs qui s'insèrent au même endroit (même parent, clés voisines) donnent à git un conflit d'insertion (deux blocs entiers, sans perte, à garder tous les deux) | le plus souvent une fusion propre : mesuré (Q-SC5, règle 5, §12), 950 essais sur 1 000 propres et exacts, 50 en conflit, aucune fusion propre mais fausse ; sinon un conflit d'insertion, que l'ouverture nomme (`scene.parse_failed`) |
| deux auteurs ont changé le même champ du même objet | git, puis le pilote (§3.19) | conflit réel : avec le pilote, le fichier reste **valide**, garde la valeur de « notre » côté et range le conflit dans une table `[[merge_conflict]]` du document (base, nôtre, leur) ; git voit le fichier en conflit tant qu'on ne l'a pas réglé | `scene.conflicts_present` à l'ouverture ; `scene.conflict.list`, `scene.conflict.set` ; sans le pilote, le marqueur de git |
| deux auteurs ont changé **deux champs voisins** du même composant (la position et la rotation d'un même objet) | git, puis **le pilote de fusion du moteur** (DEC-143, §3.19) | git seul voit deux lignes voisines changées et rend un conflit dans 1 000 essais sur 1 000 (Q-SC5, règle 5, §12), bien que les deux changements ne se gênent pas ; le pilote, que `project.vcs.generate` branche dans git, fusionne par identité, composant et champ : les deux changements passent, sans marque | une fusion propre ; sans le pilote (un clone sans le moteur), git retombe sur sa fusion de texte : le marqueur, que `scene.parse_failed` nomme à l'ouverture |
| un même identifiant apparaît deux fois dans un document (copie de texte, fusion mal faite) | à l'ouverture | les deux blocs sont gardés ; le premier est projeté ; les deux sont en lecture seule | `scene.object_id_duplicate` avec les deux lignes ; `scene.identity.set {object, occurrence: 2, new: "draw"}` donne une identité neuve à l'un, comme un pas annulable |
| une référence (parent, champ de genre `entity_ref`, lien vers un autre document, cible de surcharge) désigne un objet absent | à l'ouverture et après chaque édition qui retire un objet | la valeur (l'identifiant) est **gardée** telle quelle ; projetée comme une référence pendante (`EntityHandle` sentinelle qui rend toujours `Stale`, ou `None` pour une `Option`) ; un objet dont le parent manque est projeté à la racine | `scene.reference_dangling` (objet, type, champ, identifiant visé) ; une restauration ou une fusion qui ramène la cible répare le lien sans rien faire |
| un fichier de scène copié à la main (deux documents de même identité, mêmes objets) | index des documents (§3.10) | les deux s'ouvrent ; aucune projection commune ne mélange leurs entités (ci-dessous) | `scene.document_id_duplicate` avec les deux chemins ; `scene.identity.set {document, scope: "document"}` donne au document et à tous ses objets des identités neuves, références internes remappées |
| copie d'objets dans l'éditeur | — | identités neuves tirées ; les références **internes** à la copie sont remappées vers les copies, les références vers l'extérieur restent | EX-28 |

**Identité dans le monde.** Une entité projetée porte `StableIdentity` (`ecs.md` §3.3) : l'identité
de l'objet pour un objet propre au document, l'identité dérivée pour un objet d'instance. Si un
monde reçoit une identité déjà présente (deux copies d'un document chargées ensemble),
la projection ne remplace rien : elle donne à la seconde entité l'identité dérivée de
(chargement, objet) et le signale (`scene.identity_collision`) : l'index rend une erreur au lieu de
remplacer (`IdentityTaken`, `ecs.md` §3.3). L'identité réseau (P9) dérive de `StableIdentity`, donc
la même sur toutes les machines (`ecs.md` §3.13).

### 3.9 Les compositions

**Un seul mécanisme, au lieu de quatre** (`OBJ-F32`). Tout document de scène peut servir de
**composition** ; un objet d'un autre document peut en être une **instance**. Une variante, une
composition imbriquée, un niveau réutilisé, un assemblage d'objets : tout s'exprime avec les
mêmes trois notions.

| Notion | Ce que c'est | Dans le fichier |
|--------|--------------|-----------------|
| **instance** | un objet qui porte `instance_of = { document, path }` ; projeté, il devient une entité (sa propre transformation) dont les objets racines de la composition sont les enfants | clés de l'objet |
| **surcharge** | un écart **posé par l'auteur** sur un objet de la composition, vu depuis l'instance : changer un champ, ajouter ou retirer un composant, ajouter un objet (enfant d'un objet de la composition), retirer un objet (et son sous-arbre), changer un parent | un bloc `[[object.override]]` par écart : `target` (chaîne d'identifiants, §ci-dessous), `component`, `field`, et `value`, `add`, `remove` ou `parent` |
| **variante** | un ensemble nommé de surcharges déclaré **dans la composition** (`[[variant]]`, `name`, puis ses `[[variant.override]]`) ; une instance en choisit une par `variant = "…"` | en tête de la composition |

Ordre d'application, du plus faible au plus fort : la composition, puis la variante choisie, puis
les surcharges de l'instance. Un **document dérivé** d'un autre (une variante de document, au
sens de « même tour, mais en ruine, comme document à part ») est simplement un document dont un
objet racine est une instance de la base : aucune notion de plus.

**Une surcharge est explicite et gardée, même égale à la source.** Mettre une valeur égale à la
source n'efface pas la surcharge : l'auteur a **fixé** la valeur, et elle ne suivra plus la
source. Retirer une surcharge se fait par commande (`scene.override.remove`), qui la rend à la
source. L'app de référence écarte une surcharge égale à son parent et ne sait pas « fixer » une valeur
(`OBJ-F33`, B.5.g de la spec) ; USD distingue les opinions, mais sans liste d'orphelines.

**L'identité d'un objet dans une instance.** Un objet de la composition a son identité
d'**origine** (celle de son bloc dans le document source). Vu depuis l'instance `I`, il a
l'identité **dérivée** `derive(I, origine)` ; dans une instance imbriquée `I → J`, `derive(I, J,
origine)`. La cible d'une surcharge s'écrit par la chaîne des **identifiants d'origine** depuis
l'instance qui porte la surcharge : `"<J>/<origine>"` pour un objet d'une instance imbriquée.
Conséquences :

- une surcharge et une référence vers un objet d'instance survivent au renommage et au
  déplacement de l'objet dans la source (ses identifiants ne changent pas) ;
- dupliquer l'instance donne une identité neuve à la copie, donc des identités dérivées neuves
  pour son contenu ; ses surcharges, écrites en identifiants d'origine, restent valables ;
- on surcharge **à toute profondeur** depuis l'instance extérieure (l'app de référence : un niveau
  d'imbrication à la fois, `OBJ-F33`).

**Quand la source change.**

| Changement dans la source | Ce que deviennent les instances |
|---------------------------|---------------------------------|
| un objet ajouté | il apparaît dans chaque instance, à sa place |
| un objet **retiré** | il disparaît des instances ; les surcharges qui le visaient deviennent **orphelines** : **gardées** dans le document de l'instance, non appliquées, listées (`scene.override.list {orphaned: true}`, `scene.instance.get`), annoncées (`scene.overrides_orphaned`). Elles se réappliquent si l'objet revient (annulation dans la source, fusion). Les retirer est une commande (`scene.override.remove {orphaned: true}`), annulable |
| un objet renommé, déplacé, réordonné | rien ne casse : les surcharges visent des identifiants |
| un type renommé | l'alias le résout (§3.5) |
| un type monté de version | la valeur d'une surcharge porte la version du type (`component = "render.mesh_ref@4"`) ; les mêmes pas de migration la montent ; un champ qui n'existe plus rend la surcharge orpheline (gardée, listée) |
| une valeur que l'instance a fixée change dans la source | l'instance garde sa valeur (c'est le sens de « fixée ») |
| le document source disparaît ou ne s'ouvre pas | l'instance est projetée vide (une entité seule, à sa place) ; ses surcharges sont gardées ; `scene.document_not_found` ou l'erreur d'ouverture de la source |

L'app de référence élague en silence les surcharges d'un objet retiré de la source, et retire avec une seule
ligne de journal celles d'un composant hérité supprimé (CL-25, CL-28) ; rien de cela n'existe ici.

**Détacher** une instance (`scene.instance.set {detach: true}`) remplace l'instance par une copie
de ses objets, surcharges appliquées, avec des identités tirées neuves : c'est un pas annulable,
et la seule façon de couper le lien (Q-18).

**Cycles.** Une composition qui s'instancierait elle-même, directement ou par une chaîne, est
refusée : à l'ouverture (parcours en profondeur du graphe des documents, O(liens)), et par la
commande qui la créerait (`scene.composition_cycle`, avec la chaîne). La profondeur d'imbrication
est bornée par `scene.composition.max_depth`.

**Ce que cela coûte, et quand.**

| Moment | Coût |
|--------|------|
| à l'édition | chaque document source est ouvert **une fois** et partagé par toutes ses instances : mémoire O(source), pas O(instances × source) (EX-27 ; contraire de `OBJ-F34`) ; la résolution d'une instance coûte O(objets de la source + surcharges) ; changer la source reprojette les instances ouvertes, O(instances × objets touchés) |
| à la projection | chaque objet d'instance devient une vraie entité (le monde n'a pas d'entités virtuelles) ; les identités dérivées coûtent une empreinte par objet `[à mesurer : bench/scene-document, B3]` |
| à la cuisson (P4) | une fois : la forme résolue est aplatie (§3.17) ; le format cuit peut garder « composition cuite + surcharges » pour les compositions très instanciées, choix de P4 |
| au chargement en jeu (source, P1 à P3) | la résolution se fait au décodage, en tâches de service |

### 3.10 Plusieurs documents

**Une session tient plusieurs documents ouverts**, chacun avec son identité (`DocumentKey` : le
`StableId` de son en-tête), sa poignée de session (`DocumentId`), son chemin, sa révision, son
historique. Les sources de compositions ouvertes pour une instance sont des documents comme les
autres (ouverts en lecture, sans projection propre, comptés) : un niveau qui instancie mille
compositions différentes tient mille documents ouverts. Le catalogue n'a donc **pas de plafond
fixe** : `scene.documents.capacity` est la place réservée à l'allumage du module (aucune
allocation tant qu'elle suffit) ; au-delà, la table **double**, au nœud S2, hors de toute étape, et
c'est dit (`scene.catalog_grown`, avec la nouvelle capacité). La seule limite est
`scene.documents.limit`, une borne de sûreté contre une composition qui s'ouvrirait sans fin : au-delà,
`scene.open` (ou la résolution qui ouvre une source) rend `scene.too_many_documents` avec le compte
et la chaîne qui y mène, et rien n'est ouvert à moitié.

**Trouver un document par son identité.** Un lien (`instance_of`, `[[include]]`, champ de lien vers
un objet d'un autre document) porte l'identité du document **et** un chemin, qui n'est qu'une
indication. La résolution passe par l'**index des documents** du projet (identité → chemin),
bâti par une tâche de service qui lit l'en-tête de chaque fichier `*.scene.toml` sous les dossiers
de `scene.index.roots`, sans lire les objets. Si l'index ne connaît pas l'identité, l'indication
est essayée, et l'en-tête du fichier doit porter la bonne identité. Renommer ou déplacer un
fichier ne casse donc aucun lien (EX-29) et ne laisse aucun objet de redirection (contraire de
`OBJ-F29`, `AST-F6`) ; les indications périmées sont rafraîchies au prochain enregistrement du
document qui les porte. En P4, le registre d'assets remplace cet index derrière la même interface
(`DocumentResolver`) : une exigence transmise à `assets.md` (P4, §13 « Attendu des designs à
venir »), qui n'existe pas encore.

**Trois sortes de liens.**

| Lien | Sens | Projection |
|------|------|------------|
| `[[include]]` | le document en **inclut** un autre : ses objets font partie du même monde, sans transformation ni surcharge ; chacun garde son fichier, son historique, ses auteurs | les objets des deux documents dans le même monde ; les réglages de scène sont ceux du document racine seul (§3.16) |
| `instance_of` | composition (§3.9) | expansion avec identités dérivées |
| champ de lien vers un objet d'un autre document | une donnée de jeu (une porte qui mène au point d'arrivée d'une autre scène) : `ObjectLink { document, object }`, valeur de 32 octets, type de `t3dd_ecs` (module `identity`, genre de réflexion `object_link`, `ecs.md` §3.3) | résolu quand le document visé est chargé (`world.find_stable`) ; sinon état « non chargé » explicite (EX-9 de `core-modele-objet`) |
| **champ de lien vers un asset** (seconde passe, DEC-145, T-IO-3) | un maillage, une matière, un clip : `AssetRef(AssetId)`, 16 octets, genre `asset_ref` (`ecs.md` §3.3) ; le fichier écrit **l'identité de 128 bits, jamais un chemin** ; un chemin trouvé à la place (un fichier écrit à la main) est refusé à l'ouverture (`scene.asset_path_refused`, avec la ligne), gardé tel quel et non projeté ; l'identité vient du fichier d'accompagnement de l'asset, dont la forme est arrêtée avec l'architecte de P4 (`assets.md`, demande écrite au §13 « Attendu des designs à venir ») | la valeur est projetée telle quelle ; la poignée de session (`AssetHandle`) est posée par P4 ; sans registre d'assets (P1), l'asset est « non chargé », dit, jamais une erreur |

**Les grands mondes** (`monde.md`, P6) : ce design ne conçoit pas les cellules ; il leur prépare
quatre choses.

1. **Lecture sélective** : le lecteur ne décode que les types demandés et saute les autres blocs
   sans les décoder ; lire les placements et la partition d'un million d'objets coûte la lecture
   de ces seuls blocs (le « descripteur léger » de `monde` EX-2).
2. **Tranches par identifiant** (§3.4) : des fichiers stables quand les objets bougent, lisibles
   un par un.
3. **Inclusions** : plusieurs auteurs sur plusieurs parties d'un même monde, chacun dans son
   document.
4. **Document partiel** : le modèle du document sait qu'une tranche n'est pas chargée ; éditer un
   objet d'une tranche absente la charge d'abord. Le calendrier (quelles tranches, quand) est à
   P6, avec la question « éditer un monde plus grand que ce qui est chargé » de `docs/specs/000-etudes/suivi/ETAT.md`.

La disposition des sources (tranches par identifiant) et celle du monde cuit (cellules par
position) sont **indépendantes** : un objet qui bouge change de cellule à la cuisson, jamais de
fichier source.

**Découper par zone avant de découper par hachage** (seconde passe, `etude-equipe.md` §3.5, §4
point 3). Les tranches éparpillent des objets voisins dans 256 fichiers : bon pour la taille et la
vitesse, mauvais pour savoir qui possède quoi (aucune règle de revue par dossier, aucun verrou par
zone). La règle d'usage, écrite dans la page du format (`docs/manual/scene-format.md`) et dans le
message de `scene.file.shard_warn_bytes` : **une scène par zone de travail** (la ville, le donjon,
l'éclairage, les PNJ), assemblées par `[[include]]`, pour le travail humain ; **les tranches pour
les données denses générées**. Deux zones incluses n'ont pas de conflit d'identités : chaque objet
garde son identité tirée, et deux documents de même identité sont signalés (§3.8).

**Pas d'index de cases dans le document** (seconde passe, `etude-pnj-navigation.md` §8). La
perception, l'évitement, la pertinence du réseau et la physique lisent **un seul** index de cases,
qui vit dans le monde : les groupes d'un composant de case que P6 déclare (`ecs.md` §3.19). Le
document n'en écrit aucun : une case se calcule de la position, et la mettre dans le fichier ferait
changer un objet de bloc chaque fois qu'il bouge.

