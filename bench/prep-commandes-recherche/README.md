# Banc — prep-commandes-recherche

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), banc 5 de la demande de l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Seconde passe (2026-11-18) : banc 5 »,
qui fait foi ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §1.8, ses deux lignes). Il ne contient aucune logique du
moteur et n'entre dans aucune crate : le classement qu'il mesure est une **boucle de référence**
écrite d'après la formule publique de BM25, pas le code de `command.search`.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `docs/regles/05-criteres-chiffres.md` ; la règle de T-PIL-6 du design (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.2, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §8 et §12) : la bonne commande dans les trois premiers résultats dans au moins 95 % des intentions, sur chacun des deux catalogues |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-commandes-recherche/Cargo.toml --target-dir target/bench/prep-commandes-recherche --` ; sur une machine qui travaille à côté (DEC-103) : `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0` devant |
| **Sortie** | `bench/resultats/P1/prep-commandes-recherche.json` avec les réglages par défaut ; une variante prend un autre nom (voir « Nom du résultat ») ; sorties brutes (log du build, la charge donnée au programme mesuré `workload.json`, un JSON et un log par lancement, les séries fusionnées avec leurs échantillons) dans `bench/resultats/brut/prep-commandes-recherche/<date>/`, ignoré par git, à effacer dès le résultat versé (DEC-131) |
| **Durée** | **estimée, non mesurée** : environ 1 min 30 s sur une machine calme (build, pause de 60 s, quelques secondes de mesure), au plus une douzaine de minutes si elle ne se calme pas (voir « Durée ») |

**État : écrit, non mesuré.** Aucun chiffre de ce banc n'est une mesure. Des essais à blanc très
courts (un lancement, une passe : les défauts d'un essai) ont prouvé qu'il tourne et écrit son
résultat ; leurs résultats ne sont pas versés et ont été effacés. La relecture complète
(DEC-078) a corrigé le banc en trois tours, le dernier sans défaut dans le code ; la conformité
l'a fait reprendre (domaines de la grammaire, résumés relus contre leurs cellules, table
« summarised » sans les cellules françaises, réserve sur les résumés dans le résultat). Un banc
corrigé par elles se relance avant toute mesure.

## Question tranchée (de la demande)

Pour 50 intentions écrites en mots courants, la bonne commande sort-elle dans les **trois
premiers** résultats d'une recherche lexicale (BM25 sur le nom et les textes d'une commande,
avec une table de synonymes en anglais), dans au moins **95 %** des cas, soit **48 intentions
sur 50**, sur le catalogue de P1 et sur un catalogue synthétique de 2 000 commandes qui le
contient ? Sinon, **le classement** est amendé, jamais le mode `search` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.12.2, §12).

La demande mesure en deux temps (réponse de l'architecte à sa question 1, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/017-commandes-plan-de-tests-et-de-mesures.md` §12) :
**avant la porte**, le catalogue tiré des tables des designs et une boucle de référence BM25 ;
**après `commandes-L9`**, le vrai `command.search` sur le vrai registre, dont le verdict compte.
Ce banc écrit les deux : le premier tourne, le second est **bloqué** (DEC-142, voir « Ce qui est
bloqué »).

## Ce que le banc mesure, partie par partie

1. **Les rangs, BM25 seul** (avant la porte). Chaque intention est cherchée dans trois
   tables :
   - `real/as_written/plain` : le catalogue réel, chaque commande décrite par son nom et les
     cellules de ses lignes **telles qu'écrites** dans les designs (la lecture littérale de la
     demande, « noms et résumés tels qu'écrits ») ;
   - `real/summarised/plain` : le catalogue réel, chaque commande décrite par son nom et son
     **résumé anglais** seul (`data/summaries.tsv`), comme le registre la tiendra (il n'aura pas
     les cellules françaises des designs) ;
   - `synthetic/summarised/plain` : le catalogue synthétique de 2 000 commandes, qui contient le
     réel avec ses résumés.

   Pour chaque intention : son rang (celui de la bonne commande la mieux placée), absent
   au-delà de la profondeur (10) ; ses rangs au mieux et au pire quand d'autres commandes ont
   exactement le même score (au pire, seules les **mauvaises** commandes de même score passent
   devant : une autre bonne commande à égalité ne compte pas contre elle) ; les dix premiers
   résultats. Pour chaque table : la part au premier rang, dans les trois et dans les cinq
   premiers, et la règle, lue deux fois : sur l'ordre des résultats (deux scores égaux
   départagés par le nom), puis **chaque égalité avec une mauvaise commande comptée contre la
   bonne** (`held_ties_against`).
2. **Les rangs, BM25 et la table de synonymes** : les trois mêmes tables, la requête élargie par
   la table (`…/synonyms`). **Bloqué** tant qu'aucune table n'est donnée.
3. **La durée d'une recherche dans 2 000 commandes**, pour information : le programme mesuré,
   construit en `release` au niveau de CPU de la machine, chronomètre chaque recherche
   (lire les mots de la requête, l'élargir, noter, ordonner les premiers) sur le catalogue
   synthétique ; médiane, quartiles, 99e et 99,9e centiles, maximum. Sans et avec la table ;
   le coût des synonymes se lit par la règle du bruit commune, pour information (**bloqué**
   sans table : la série avec synonymes est alors écrite dans `timing.series` avec la raison
   du blocage, sans chiffre).
4. **Le verdict sur le vrai `command.search`** : **bloqué** jusqu'à `commandes-L9`.

Le classement est déterministe : les rangs se lisent sur un seul passage (DEC-103 ne s'y
applique pas, aucun bruit). La commande les calcule **avec les réglages, avant le build, la
pause et l'attente** : chaque catalogue est indexé une fois, et cherché sans puis avec la table.
Le programme mesuré rend l'empreinte des résultats de ses recherches ; la commande la compare à
celle de ses propres rangs et **refuse le résultat** si elles diffèrent : la recherche
chronométrée est celle qui est classée.

Ce que le banc ne mesure pas : la qualité du vrai `command.search` (partie 4) ; le classement
réglé autrement que par les deux paramètres usuels de BM25 (pas de racinisation, pas de mot
écarté, pas de poids par champ : voir « Questions ») ; la mémoire de l'index ; le temps de
construction de l'index ; les allocations d'une recherche (la boucle n'en fait aucune une fois
ses tampons à leur taille, ce qui n'est ni compté ni prouvé ici).

## Charge

Les trois fichiers de données que le banc lit (les intentions, les résumés, la table de
synonymes) suivent une même règle : une ligne vide, ou dont le premier caractère autre qu'un
blanc (espace ou tabulation) est `#`, n'est pas une donnée ; le numéro de ligne d'un message est
celui du fichier. Les designs, que le banc lit aussi, suivent d'autres règles : chez eux, `#` est
un titre.

### Les 50 intentions (`data/intentions.tsv`)

Écrites par l'agent de mesures qui écrit ce banc, le 2026-11-19, **avant** les résumés anglais,
avant toute table de synonymes et avant tout essai, puis **committées seules**
(`acb55c2`). Une ligne par intention : les mots tapés, en anglais courant, une tabulation, la
ou les commandes justes (plusieurs quand plusieurs le sont : `raise shadow quality` →
`setting.set`, `setting.user.set`, `setting.project.set`). Chaque commande juste est dans une
table de commandes des designs ; la commande le vérifie et refuse une intention qui nomme une
commande inconnue, en citant sa ligne dans le fichier. Réparties à peu près comme le
catalogue : 11 sur `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, 9 sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, 8 sur `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, 4 sur `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, 3 sur
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, 7 sur `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, 8 sur `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; les deux exemples de la demande
(« move the crate », « raise shadow quality ») en sont.

**Figées** : leur empreinte (FNV-1a sur 64 bits des octets du fichier, `d2e1a40b4aa4c045`) est
écrite dans chaque résultat (`frozen_first_set` dit si le lancement a lu ce jeu), et le test
`the_first_set_is_frozen` échoue si le fichier change. Un **second jeu** (pour juger une table
réglée après avoir vu des résultats) se donne par le même réglage, au même format ; il n'est pas
écrit (voir « Questions »).

Le design veut les intentions écrites par « un agent qui n'écrit ni la table de synonymes ni le
classement » (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/017-commandes-plan-de-tests-et-de-mesures.md` §12, réponse à la question 2). **Écart** : l'auteur des intentions a
aussi écrit le classement de référence de ce banc (`ranking/`), avec son découpage en mots (les
suites de lettres et de chiffres, en minuscules), sans racinisation, sans mot écarté et avec un
seul champ (le nom et le texte ensemble), ainsi que les résumés anglais. Pourquoi c'est tenu pour
acceptable avant la porte : le classement de référence est la formule publique de BM25 à ses
paramètres usuels (`k1` = 1,2, `b` = 0,75), sans aucun réglage choisi par l'auteur, et ce n'est
pas le classement qui sera jugé (`command.search`, écrit plus tard par un autre). Mais le
découpage, l'absence de racine et de mots écartés et le champ unique sont des choix : ils sont
dans les questions à l'architecte (question 6).

### Le catalogue réel

Tiré, à chaque lancement, des tables « Commande ou requête » des sept designs de P1
(`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). Chaque design est un index et des parties : le réglage
`T3DD_PREP_RECHERCHE_DESIGNS` nomme le dossier des parties de chacun (`docs/specs/P1-coeur-du-moteur/NNN-<x>/`, par
défaut les sept), et le banc y lit la seule partie dont le nom finit par
`-surface-de-commande.md`, celle de son §9, qui porte sa table ; un dossier qui n'en a aucune,
ou plusieurs, arrête le banc avec une erreur qui les nomme :

- une ligne de la table donne à chaque nom cité **en tête** de sa première cellule (entre
  accents graves, séparés par des espaces, des virgules ou des barres obliques) le texte des
  autres cellules ; la tête s'arrête au premier autre caractère (une note entre parenthèses, `:`
  devant un argument, `—` devant une ligne de sujets) ;
- un nom déjà vu (une ligne qui reprend une commande, ou `history.*` repris par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`)
  reçoit ce texte en plus ;
- une ligne sans nom en tête (sujets, sous-domaines réservés `world.cell.*`) ne donne rien ;
  un nom hors de la grammaire de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.3 en tête de cellule arrête le banc ;
- les barres échappées (`\|`) restent dans leur cellule ;
- la table s'arrête à la première ligne qui ne commence pas par une barre : une ligne mal
  formée la couperait sans un mot. La dernière ligne lue de chaque table est donc écrite dans le
  résultat (`designs[].last_row_read`, en entier), et citée dans le message qui refuse des
  résumés qui ne correspondent plus au catalogue (coupée à 80 caractères).

Au commit de ce banc : **272 commandes** (59, 37, 37, 18, 13, 51, 63 nommées par design, des
reprises comptées dans chacun). Ne sont pas dans le catalogue les commandes que seul un texte
courant ou la table de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.2 cite (`project.validate`, les commandes `dev.*` de
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` hors `dev.math_*`). L'empreinte du catalogue et celle de chaque design lu sont
dans le résultat, avec la provenance de chaque commande, le design qui la nomme le premier
(`real_catalogue.first_named_in`). Un design y est nommé par la partie lue, écrite avec `/` sur
tout système (`designs[].file` et `real_catalogue.first_named_in`, par exemple
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md`), et l'empreinte d'un design porte sur
cette partie seule, pas sur son index ni sur ses autres parties.

### Les résumés anglais (`data/summaries.tsv`)

Les designs sont écrits en français, les intentions et les vrais `summary` du registre en
anglais (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12, une ligne de 100 caractères au plus). Le catalogue « tel
qu'écrit » ne donne donc à une intention anglaise que les noms, les arguments et les sujets :
c'est la lecture littérale de la demande, publiée, mais elle ne dit pas ce que fera le registre.
Le banc donne aussi chaque commande avec un résumé anglais d'une ligne, **écrit après le gel des
intentions et committé avant tout essai** (`cfe823c` ; son message dit 287 résumés par erreur,
il y en a 272), par l'auteur des intentions, qui les connaissait. La table `real/summarised` ne
prend que le nom et ce résumé. La commande refuse un catalogue et des résumés qui ne
correspondent pas (une commande sans résumé, un résumé d'une commande disparue) et un résumé de
plus de 100 caractères. Ces résumés **tiennent lieu** des vrais : c'est un écart à la demande ;
le résultat l'écrit avec eux (`bench_settings.inputs.summaries.stand_in`), et la lecture avant
la porte y renvoie (`pre_gate.reserve`).

**Relus à la conformité** (le même jour, après les essais à blanc, avant toute mesure) contre
les seules cellules de chaque commande (ses arguments, son résultat, son effet, ses événements),
avec cette exigence : un résumé dit ce que disent ces cellules, en anglais, ouvert par le verbe
du nom de la commande ; tout autre mot absent des cellules est retiré, même un mot du nom (le nom
est déjà indexé). Le premier signalé était `setting.file.reload`, qui ajoutait « settings files »
et « from disk », absents de sa cellule et présents dans l'intention de la ligne 51. 81 résumés
ont changé : `command.search`, `command.describe`, `command.get_catalog`, `command.run_batch`, `job.list`, `job.status`, `job.wait`, `job.cancel`, `event.read`, `event.unsubscribe`, `session.list_calls`, `session.export_script`, `gesture.open`, `history.list`, `history.get`, `history.clear`, `history.restore`, `backup.list`, `confirmation.approve`, `confirmation.reject`, `link.status`, `link.connection.list`, `utcp.get_manual`, `utcp.export_manual`, `job.pause`, `job.resume`, `http.get_openapi`, `http.export_openapi`, `cli.get_completions`, `memory.tag.list`, `memory.arena.list`, `memory.pool.list`, `memory.pressure.get`, `journal.read`, `journal.channel.list`, `engine.stop`, `project.vcs.generate`, `project.module.list`, `project.module.generate`, `project.module.check`, `dev.math_api.check`, `world.get_fingerprint`, `world.resource.list`, `world.resource.get`, `world.resource.set`, `world.rollback.photo.create`, `world.rollback.photo.list`, `world.rollback.photo.remove`, `world.rollback.photo.restore`, `frame.resim.enable`, `frame.resim.disable`, `task.status`, `task.topology.get`, `task.topology.reread`, `task.topology.plan`, `task.counter.clear`, `setting.clear`, `setting.fact.list`, `setting.fact.simulate`, `setting.fact.clear`, `setting.file.list`, `setting.file.check`, `setting.file.merge`, `setting.schema.generate`, `setting.file.reload`, `setting.file.migrate`, `scene.list`, `scene.validate`, `scene.migrate`, `scene.diff`, `scene.merge`, `scene.schema.generate`, `scene.layout.set`, `scene.object.set`, `scene.instance.create`, `scene.override.set`, `scene.include.add`, `scene.setting.list`, `scene.projection.add`, `scene.projection.list`, `scene.projection.set`.

### Le catalogue synthétique

Le catalogue réel (avec ses résumés) en tête, puis des commandes tirées d'une grammaire, à la
graine `T3DD_PREP_RECHERCHE_SEED` (20261119), jusqu'à `T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS`
(2 000) commandes, chaque nom nouveau (réponse de l'architecte à la question 3 : il contient le
réel) :

- 40 domaines : d'abord les 18 domaines que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.3 réserve aux modules à venir,
  dans son ordre (`anim`, `audio`, `npc`, `nav`, `crowd`, `debug`, `inspect`, `trace`, `replay`,
  `console`, `render`, `net`, `ui`, `effects`, `input`, `water`, `traffic`, `editor`), puis
  22 domaines des chantiers à venir du plan, en mots anglais courants (`physics`, `terrain`,
  `vegetation`…) ; aucun domaine du catalogue réel ;
- 60 objets (`clip`, `bus`, `collider`, `tile`…) ;
- les 52 verbes de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.3, chacun avec un résumé écrit d'après le sens que le
  design lui donne (`list` : « List the {o} entries of the {d} module, page by page ») ;
- 7 noms sur 10 en `domaine.objet.verbe`, 3 en `domaine.verbe_objet` ; tirage par SplitMix64.

La grammaire est une donnée du banc ; le catalogue se regénère par sa graine et n'est pas gardé ;
son empreinte est dans le résultat. **Ses domaines ont changé après les essais à blanc**, avant
toute mesure, à la demande de la conformité : un domaine reprenait un mot que
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/` range parmi les noms qui ne se reprennent pas ;
il est devenu `vegetation`, et les domaines réservés de §9.3 ont remplacé leurs formes longues
(`animation`, `navigation`, `network`, `interface` devenus `anim`, `nav`, `net`, `ui` ; un nom
de classe trop proche d'un moteur existant devenu `npc` ; trois domaines remplacés par `debug`,
`inspect` et `console`). Les objets et les verbes ont été relus contre §9.3 et cette étude :
inchangés. Rien n'avait été mesuré. La grammaire donne
40 × 60 × 52 × 2 = 249 600 noms distincts ; une taille au-delà du catalogue réel plus ces noms
est refusée d'emblée, avec cette capacité dans le message.

### La table de synonymes (aucune aujourd'hui)

Le réglage `T3DD_PREP_RECHERCHE_SYNONYMS` nomme un fichier : une ligne par couple, les mots
courants, une tabulation, les mots qu'ils remplacent (`rename file⇥save as`) ; au moins
un couple (une table vide est refusée, le message nomme le fichier) et au plus 4 096 (borne de
`command.search.synonyms`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md` §9.4). Quand les mots de gauche se suivent dans la
requête, les mots de droite s'y ajoutent (chaque mot compté une fois). Le design veut la table
écrite par quelqu'un qui n'a écrit ni les intentions ni le classement, après leur gel : elle
n'existe pas.

### Le classement de référence (`ranking/`)

BM25, la formule publique (Robertson et Zaragoza, 2009) : pour chaque mot distinct `t` de la
requête et chaque commande `d` qui l'a, `idf(t) · tf · (k1 + 1) / (tf + k1 · (1 − b + b ·
len(d) / avglen))`, avec `idf(t) = ln(1 + (N − n + 0,5) / (n + 0,5))` (la forme jamais
négative), `k1` = 1,2 et `b` = 0,75 (les valeurs usuelles, réglables, écrites dans le résultat).
Les mots : les suites de lettres et de chiffres (Unicode), en minuscules ; le nom d'une
commande donne les siens (`scene.object.set` : `scene`, `object`, `set`). Aucune racinisation,
aucun mot écarté, un seul champ (le nom et les textes ensemble). L'ordre : le score le plus haut,
puis le nom. Une commande qui n'a aucun mot de la requête n'est pas un résultat. Une seule copie
de ce code, lue par la commande (les rangs) et par le programme mesuré (les durées) ; aucune
dépendance hors de la bibliothèque standard.

## Protocole

- **Build** : le programme mesuré (`timed/`) en `release` (profil du moteur redit par
  `--config` : `opt-level` 3, LTO complet, une unité de code, `panic = "abort"`), au niveau de
  CPU **lu sur la machine** (`prep-commandes-common`, `Level` : `native`, son nom et son écart,
  ou `T3DD_PREP_COMMANDES_CPU`), contrôlé par ce que le programme dit de lui (`describe`) ;
  la commande, elle, en `dev` (elle ne chronomètre rien). Rust 1.100.0. Le commit est dans le
  résultat.
- **Machine** : la partie « machine » de `bench/shared/` : un banc à la fois, refus si un
  compilateur tourne ou si l'arbre a des changements, pause de 60 s après le build, attente
  d'une machine calme, conditions (charge, pression thermique, alimentation, mode d'énergie)
  avant et après, `machine_at_rest`. Rien de la machine n'est supposé (DEC-148) : le niveau de
  CPU, le pas de l'horloge et le nombre de processeurs logiques sont lus et écrits dans le
  résultat ; un chiffre de cette machine ne vaut pour aucune autre.
- **Échauffement** : avant chaque série de chaque lancement, une passe non chronométrée sur
  toutes les intentions, qui donne l'empreinte des résultats et fait grandir les tampons de la
  recherche à la plus longue requête (aucune recherche chronométrée ne les fait grandir, même
  sans échauffement) ; puis `T3DD_PREP_RECHERCHE_WARMUP_PASSES` (20) passes, non chronométrées.
- **Répétitions** : `T3DD_PREP_RECHERCHE_RUNS` (3) lancements ; `T3DD_PREP_RECHERCHE_PASSES`
  (600) passes chronométrées par série, réparties entre les lancements, soit 30 000 recherches
  par série ; chaque recherche chronométrée seule. Les séries alternent d'ordre d'un lancement à
  l'autre. Médiane, quartiles, 99e et 99,9e centiles, maximum publiés ; jamais le meilleur.
- **Comparer deux options** : le banc ne choisit rien entre deux options mesurées. Le coût des
  synonymes (partie 3) se lit par la règle du bruit commune de `bench/shared/` (DEC-103 : un écart
  ne se lit qu'au-delà de deux fois le plus grand écart interquartile des deux séries ; le pas
  de l'horloge donné) ; dans le bruit, il s'écrit « in the noise », et rien ne se replie
  puisqu'aucun choix n'en dépend. Aucun seuil relatif (DEC-130).
- **Affichage** : sans objet.

## Réglages

Chacun a un défaut et se change par une variable (règle n°4, « Tout est réglable », REG-1 et
REG-3) ; un réglage incompris arrête tout
avant le moindre build. Le résultat écrit les réglages effectifs (`bench_settings`).

| Variable | Défaut | Rôle |
|----------|--------|------|
| `T3DD_PREP_RECHERCHE_INTENTIONS` | `bench/prep-commandes-recherche/data/intentions.tsv` | le jeu d'intentions (depuis la racine, ou absolu) |
| `T3DD_PREP_RECHERCHE_SUMMARIES` | `bench/prep-commandes-recherche/data/summaries.tsv` | les résumés anglais du catalogue réel |
| `T3DD_PREP_RECHERCHE_SYNONYMS` | non posé | la table de synonymes ; non posé ou vide : parties 2 et 3 (synonymes) bloquées |
| `T3DD_PREP_RECHERCHE_DESIGNS` | les sept designs de P1 | les dossiers des parties des designs dont les tables font le catalogue réel : dans chacun, la seule partie dont le nom finit par `-surface-de-commande.md` ; un dossier qui en tient plusieurs est suivi du début du nom voulu (`001-socle-du-moteur-et-reglages/014-`) |
| `T3DD_PREP_RECHERCHE_SYNTHETIC_COMMANDS` | 2000 (la demande) | taille du catalogue synthétique, réel compris ; refusée sous la taille du réel et au-delà du réel plus les 249 600 noms de la grammaire |
| `T3DD_PREP_RECHERCHE_SEED` | 20261119 | graine du catalogue synthétique |
| `T3DD_PREP_RECHERCHE_BM25_K1` | 1,2 | paramètre `k1` de BM25 (au moins 0) |
| `T3DD_PREP_RECHERCHE_BM25_B` | 0,75 | paramètre `b` de BM25 (0 à 1) |
| `T3DD_PREP_RECHERCHE_DEPTH` | 10 (la demande) | résultats lus par recherche ; au-delà, absente |
| `T3DD_PREP_RECHERCHE_RULE_RANK` | 3 (le design) | la règle : la bonne commande dans ce nombre de premiers résultats |
| `T3DD_PREP_RECHERCHE_RULE_PERCENT` | 95 (le design) | la règle : dans au moins cette part des intentions, en pour cent, arrondie au-dessus (48 sur 50) |
| `T3DD_PREP_RECHERCHE_REPORTED_RANKS` | `1,3,5` (la demande) | rangs dont la part est publiée |
| `T3DD_PREP_RECHERCHE_RUNS` | 3 ; 1 pour un essai (`--trial`) | lancements du programme mesuré |
| `T3DD_PREP_RECHERCHE_PASSES` | 600 ; 1 pour un essai | passes chronométrées par série, sur tous les lancements (au moins une par lancement) |
| `T3DD_PREP_RECHERCHE_WARMUP_PASSES` | 20 | passes d'échauffement par série et par lancement |
| `T3DD_PREP_COMMANDES_CPU` | celui de la machine | niveau de CPU du build `release` (`bench/prep-commandes-common/`) |

Les 95 % et les trois premiers sont **le critère de réussite du design**, pas un seuil entre
deux options : DEC-130 ne les retire pas ; ils restent deux réglages nommés, à leur valeur du
design par défaut. Ne sont pas des réglages : la longueur maximale d'un résumé (100
caractères, contrat du catalogue, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/013-commandes-reglages.md` §9.4), la borne de 4 096 couples (borne du
design), la grammaire des noms (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.3) et celle du catalogue synthétique (données
du banc, fixées avant tout essai, leur empreinte publiée), et le nombre de tirages permis par
commande synthétique demandée (64, `DRAWS_PER_COMMAND`) : il ne change aucun catalogue (les
tirages sont une seule suite, fixée par la graine ; ce nombre dit seulement quand renoncer), et
64 tirages par commande dépassent de loin ce qu'il faut pour atteindre chaque nom de la grammaire :
environ 20 par nom, par le calcul du collectionneur, parce que la forme rare (`domaine.verbe_objet`)
n'est tirée que 3 fois sur 10 et que ses 124 800 noms demandent donc plus de tirages que les
autres. La longueur à laquelle un message coupe une ligne citée (80 caractères,
`ROW_CITED_CHARS`) n'en est pas un non plus : elle ne règle que la longueur d'un message ; le
résultat écrit la ligne entière.

Plus ceux de la partie « machine » (`bench/shared/README.md`).

### Nom du résultat

Avec les réglages par défaut, une mesure écrit `bench/resultats/P1/prep-commandes-recherche.json`.
Une variante ajoute ses parties au nom publié (`VariantOutput` de `bench/shared/`), dans cet
ordre, pour ne jamais prendre le nom du résultat publié :

- `intentions-<empreinte>` : un jeu d'intentions autre que le premier, figé ;
- `summaries-<empreinte>` : d'autres résumés que `data/summaries.tsv` ;
- `designs-<empreinte de leur liste>` : d'autres designs que les sept ;
- `synonyms-<empreinte>` : une table de synonymes donnée ;
- `synthetic-<n>`, `seed-<n>`, `depth-<n>`, `runs-<n>`, `passes-<n>`, `warmup-<n>`,
  `k1-<valeur>`, `b-<valeur>`, `rule-<rang>-<pour cent>` : chaque réglage hors de son défaut (pour
  un essai, les défauts de l'essai) ;
- `cpu-<niveau>` : un niveau de CPU donné par `T3DD_PREP_COMMANDES_CPU`.

Exemple : la première table de synonymes, d'empreinte `0123456789abcdef`, donnera
`prep-commandes-recherche-synonyms-0123456789abcdef.json`. Parmi les réglages du banc, seul
`REPORTED_RANKS` ne change pas le nom : il ne change ni un rang, ni la règle, ni une durée. La
chauffe et le niveau de CPU, eux, peuvent changer les durées. Les réglages `T3DD_BENCH_*` de la
partie « machine » ne changent pas le nom non plus ; ils sont écrits dans le résultat.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `rank` d'une intention | rang, de 1 | place, dans l'ordre des résultats, de la bonne commande la mieux placée ; `null` au-delà de la profondeur |
| `best_rank`, `worst_rank` | rang | la même place si toutes les commandes de même score passaient après ; ou si les mauvaises commandes de même score passaient avant (au-dessus + mauvaises à égalité + 1 : une autre bonne commande à égalité ne compte pas) |
| `shares[].count`, `percent` | nombre, % | intentions dont le rang est au plus 1, 3, 5 |
| `within_rule_rank`, `held` | nombre, booléen | intentions dans les trois premiers ; au moins 48 sur 50 |
| `within_rule_rank_ties_against`, `held_ties_against` | nombre, booléen | la même chose sur `worst_rank` |
| `missed` | liste | numéros des intentions hors des trois premiers, dans l'ordre du fichier |
| `search_ns` | ns | durée d'une recherche d'une intention dans le catalogue synthétique (lecture de la requête, élargissement, score, ordre des premiers) |
| `synonyms_cost.verdict` | mots | règle du bruit entre les médianes des deux séries, pour information |

## Comparaison avec l'app de référence

Sans objet.

## Format du résultat

Le JSON de `bench/shared/` (machine, OS, commit, commande, date, réglages, conditions,
`machine_at_rest`) ; dans `bench_settings.inputs`, l'empreinte et le nombre des intentions, des
résumés, de chaque design lu (avec la dernière ligne lue de sa table), des deux catalogues (avec
la graine et la taille de la grammaire, le design qui nomme le premier chaque commande réelle,
et la longueur moyenne en mots de chaque catalogue : `mean_words_as_written`,
`mean_words_summarised`, `mean_words`, `mean_words_drawn` pour les seules commandes inventées) et
de la table de synonymes ou sa raison d'être bloquée ; la réserve sur les résumés
(`summaries.stand_in`) ; dans `result` :

- `ranking` : la formule, `k1`, `b`, la profondeur ; `rule` : la règle en mots ;
- `pre_gate` : la question de la demande, la réserve sur les résumés (`reserve`, redite dans
  `bm25_alone` et `bm25_with_synonyms`) et ses lectures, `bm25_alone` (catalogue réel avec
  résumés et synthétique, `held` sur les deux), `bm25_with_synonyms` (bloqué sans table),
  `as_written_real_only` (la lecture littérale, catalogue réel seul) ;
- `verdict_on_command_search` : la partie bloquée, ce qu'elle lira, ce qui la débloque ;
- `tables` : les six tables, chacune avec ses intentions (rang, rangs au mieux et au pire,
  commande trouvée, dix premiers), sa règle et l'empreinte de ses résultats ;
- `timing` : les deux séries chronométrées (celle avec synonymes écrite avec la raison de son
  blocage quand aucune table n'est donnée), et le coût des synonymes ;
- `builds`, `describe` (le build vérifié, le pas de l'horloge, les processeurs logiques),
  `runs` (durée et conditions après chaque lancement), `raw_samples`.

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| bonne commande dans les 3 premiers | au moins 95 % des intentions (48 sur 50), sur chacun des deux catalogues | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.2, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §12 (T-PIL-6) |
| durée d'une recherche | aucun : pour information | la demande |

## Ce qui est bloqué, et pourquoi (DEC-142)

Écrit dans le banc et dans le résultat, sans chiffre, jamais présenté comme mesuré :

- **Le verdict sur le vrai `command.search`** (`verdict_on_command_search`) : le registre de
  commandes et `command.search` n'existent pas encore ; ils naissent avec les lots
  `commandes-L1` à `commandes-L9`, après la porte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. Débloqué par
  `commandes-L9`, il cherchera les mêmes intentions (empreinte vérifiée) par `command.search
  {query, limit}` sur un hôte de P1, sur le vrai registre (son catalogue lu par
  `command.get_catalog`, empreinte écrite) et sur un registre d'essai qui y déclare aussi les
  commandes synthétiques de la même graine, avec la même lecture des rangs et la même règle.
  **C'est ce verdict qui compte pour la règle.**
- **Tout ce qui demande une table de synonymes** (les tables `…/synonyms`,
  `pre_gate.bm25_with_synonyms`, la série chronométrée `synthetic/summarised/synonyms` et le
  coût des synonymes) : aucune table n'existe, et l'auteur des intentions ne doit pas l'écrire.
  Donnée par `T3DD_PREP_RECHERCHE_SYNONYMS`, ces parties tournent sans autre changement.

Les rangs sont les mêmes d'un lancement à l'autre **sur la même machine et le même système** ;
ailleurs, ils peuvent différer au dernier bit d'un score, donc à une égalité près : le logarithme
(`f64::ln`) vient de la bibliothèque mathématique du système. La durée d'une recherche n'est
mesurée que sur la machine où le banc tourne, et ne vaut pour aucune autre (DEC-148).

## Durée

Estimée d'après l'essai à blanc, **non mesurée** (un essai n'est pas une mesure) : la commande
et le programme mesuré (en `release`, LTO complet, ses dépendances déjà compilées par les autres
bancs de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ou non) se sont construits en une dizaine de secondes ; puis viennent la
pause de 60 s, l'attente d'une machine calme (au plus 600 s), et la mesure elle-même, de l'ordre
de quelques secondes (30 000 recherches de quelques microsecondes par série, trois lancements).
Soit **environ 1 min 30 s sur une machine calme**, et au plus une douzaine de minutes si elle ne
se calme pas ; un premier build sans aucune dépendance compilée ajoute une à deux minutes.

## Pièges connus

- **Les résumés anglais sont écrits par l'auteur des intentions, qui les connaissait.** L'ordre
  des commits (intentions figées d'abord, résumés ensuite, rangs lus après) empêche de régler les
  intentions sur les résumés ou sur les rangs. Il n'empêche pas que les résumés reprennent des
  mots des intentions. La relecture contre les cellules a retiré les mots ajoutés, pas ceux que la
  traduction d'une cellule choisit ; la table « telle qu'écrite » est publiée à côté, et le vrai
  verdict lira les vrais résumés.
- **L'effet de longueur.** BM25 pénalise un texte long (`b` = 0,75). Comptes de mots, pas des
  mesures ; ils suivent le texte des designs, dont le résultat écrit les empreintes : les commandes réelles « telles qu'écrites » ont en moyenne 31,8 mots (nom et
  cellules françaises), avec leur résumé seul 12,6, et les commandes inventées 10,2. La table
  `real/summarised` ne prend donc plus les cellules : sans elles, la longueur des vraies commandes
  et celle des inventées sont proches. Il reste un écart d'environ deux mots, et la longueur réelle
  des futurs résumés du registre n'est pas connue ; la table `real/as_written`, où les vraies
  commandes sont trois fois plus longues que les inventées, en garde tout l'effet. Les longueurs de
  chaque lancement sont dans le résultat.
- **Les égalités de score** : deux commandes aux mots semblables ont souvent le même score ;
  l'ordre par le nom les départage. La règle est donc publiée aussi avec chaque égalité comptée
  contre la bonne commande.
- **Les designs changent** : le catalogue se relit à chaque lancement. Une commande renommée
  ou ajoutée sans son résumé arrête le banc (le message nomme les commandes) ; une intention qui
  nomme une commande disparue aussi. Il ne devine rien.
- **Le catalogue synthétique est bien plus régulier que le vrai** (résumés tirés de modèles,
  de longueur proche de celle des résumés réels) : il dit ce que deviennent les rangs des mêmes
  intentions quand 1 728 commandes inventées, faites de ces modèles, s'ajoutent aux vraies ; il ne
  dit pas ce que feraient de vrais modules à venir, aux noms et aux résumés plus variés.
- **La durée** comprend deux lectures de l'horloge, dont le coût est publié par `describe`
  (`clock_read_ns`), et dépend de la charge de la machine (DEC-103).

## Questions pour l'architecte de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

1. **Les résumés anglais** : faut-il les garder pour la partie avant la porte (écart à la
   demande, qui disait « tels qu'écrits »), et les faire réécrire par un agent qui n'a pas écrit
   les intentions ? La table « telle qu'écrite » seule ne donne à une intention anglaise que
   les noms et les identifiants.
2. **Le second jeu de 50 intentions** : qui l'écrit, et où le garder pour que l'auteur de la
   table ne le lise pas avant de la régler (dans le dépôt, il est lisible de tous) ?
3. **L'auteur de la table de synonymes** : qui, et quand ? Les parties qui en dépendent restent
   bloquées jusque-là.
4. **Le classement** : le design dit « un score lexical (BM25) sur le nom, `summary`,
   `details`, les exemples et une table de synonymes ». Racinisation, mots écartés, poids par
   champ (BM25F), sens de la table (élargir la requête, ou les commandes) : le banc ne fait rien
   de tout cela ; ce sont des choix du classement, à écrire dans le design avant que la mesure
   les juge.
5. **Le catalogue réel** : `project.validate` (cité seulement par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/012-commandes-surface-de-commande.md` §9.2) et les
   commandes `dev.*` de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` doivent-elles en être ?
6. **L'auteur du classement de référence** : le design veut les intentions écrites par un agent
   qui n'écrit ni la table ni le classement ; ici, le même agent a écrit les intentions et le
   classement de référence (formule publique, paramètres usuels, découpage en mots, ni racine ni
   mots écartés, un champ). Faut-il que la partie avant la porte prenne un classement de
   référence écrit par un autre agent, ou une bibliothèque BM25 publiée, avec ses propres choix
   de découpage ?

## Contrôles

`tools/check.sh bench` contrôle les trois projets du banc (la commande, `ranking/`, `timed/`) :
format, lints, tests, licences. Les tests tiennent la formule et l'ordre des résultats, les
égalités, l'élargissement par la table, l'empreinte (valeurs publiées de FNV-1a), la lecture
des tables des designs, des résumés et des intentions, la grammaire synthétique et sa graine,
la règle (48 sur 50, les égalités avec une mauvaise commande comptées contre, deux bonnes
commandes à égalité qui ne se nuisent pas), la capacité de la grammaire, le nom d'une variante,
le gel du premier jeu, et la lecture du dépôt tel qu'un lancement le lit, six tables de rangs
comprises (`the_inputs_of_the_repository_are_read` : tout design changé sans ses résumés le fait
échouer).
