# scene — 9. Surface de commande … Dans l'éditeur (partie 2/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

### Réglages

Déclarés par le mécanisme de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` une fois validé, à la forme de son §3.3 (point 8 du
tour d'accord) : la colonne « Défaut » commence par `machine = none` (la bonne valeur ne dépend pas
de la machine, et la raison en est donnée) ou par `derived(règle, reads = [faits])` (une règle sur
les faits de la machine, jamais un nombre relevé ici). Aucun budget n'est une durée fixe : un
budget qui dépend de la cadence s'écrit en fraction du pas nominal de la piste. La portée se lit
« sources ; écrivain » ; tous ces réglages sont `writer = author` et `scope = global`, sauf
`scene.load.reveal` et `scene.load.resume` (`scope = track` : chaque monde choisit).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `scene.load.chunk_bytes` | entier | `machine = none` : 1 Mio, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC2, règle 3) : à 8 threads, les quatre tailles mesurées (64 Kio à 4 Mio) donnent une accélération de 5,4 à 5,7 fois, sans écart lisible entre elles (tous dans le bruit) ; la règle prend alors son repli, 1 Mio. Ne dépend pas de la machine : c'est le grain auquel un fichier se partage entre travaux ; le nombre de travaux suit la taille du fichier, et une machine qui a plus de workers en prend plus à la fois, sans que la valeur change | 64 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.large_block_bytes` | entier | `machine = none` : 64 Kio ; Q-SC1 donne le débit (163 Mo/s dans la forme du moteur, soit environ 0,40 ms pour 64 Kio sur la machine de mesure), aucune règle ne fixait ce défaut : il reste `to_measure` (`bench/scene-document` B10, contre `task.background_step_budget_fraction`). Un bloc plus gros est décodé par la famille de service seule (§3.12) ; c'est une taille de texte, pas une grandeur du matériel : si un pas déborde quand même sur une machine lente, c'est compté et nommé (`task.step_overran`), jamais une faute | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.reveal` | choix : `progressive`, `at_once` | `machine = none` : `progressive` : aucune frame longue sans écran de chargement (§3.12) | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.resume` | choix : `at_end`, `never` | `machine = none` : `at_end` : une piste créée pour un document de jeu ne se met à jouer qu'avec tous ses objets (§3.12) ; sans effet pour une piste d'édition | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.on_error` | choix : `fail`, `continue` | `machine = none` : `fail` : une partie ne démarre pas sur un monde à moitié lu (mode jeu ; l'édition ouvre toujours) | — | — | projet, session ; auteur | prochain chargement | — |
| `scene.load.reserve_chunk` | entier | `machine = none` : 4 096 entités : le grain entre deux contrôles d'échéance pendant la réservation au nœud S4 (§3.11) ; 4 096 × 12 octets écrits, de l'ordre de la dizaine de microsecondes `[à mesurer : bench/scene-document, B2]`, bien sous le budget ; une taille de travail, pas de machine ; `to_measure` (B2) | 64 à 1 048 576 | entités | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.memory_margin_fraction` | réel | `machine = none` : 0,5 : un chargement n'est lancé que si sa pointe estimée tient dans la moitié de ce qui reste de `memory.allowed_bytes` (§6) ; la moitié laisse la place au reste du processus ; `to_measure` (B2, pointe réelle face à l'estimée) | 0,1 à 1 | fraction | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.read_peak_ratio` (A27.3) | réel | `machine = none` : 1,04, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC3 : la lecture bloc par bloc pèse 1,04 fois le fichier, texte compris) ; le premier terme de la pointe estimée d'un chargement (§6) ; une constante mesurée n'est pas admise en dur (DEC-236) | 1 à 4 | rapport (pointe sur texte) | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.max_reported_errors` | entier | `machine = none` : 1 000 : assez pour réparer, borne la taille d'une réponse | 1 à 10⁶ | erreurs | moteur, session ; auteur | immédiat | — |
| `scene.load.max_concurrent` | entier | `machine = none` : 2 ; `reasoning` : chaque chargement est déjà découpé en tranches que **tous** les workers prennent (§3.12), donc un seul chargement occupe toute la machine, quelle qu'elle soit ; un second ne sert qu'à recouvrir la lecture d'un fichier (tâche bloquante) par le décodage d'un autre, et un troisième ne fait que garder des tampons de plus ; `to_measure` (`bench/scene-document` B1, à 1, 2 et 4 chargements simultanés) | 1 à 64 | chargements | moteur, projet ; auteur | immédiat | — |
| `scene.documents.capacity` | entier | `machine = none` : 1 024 : place réservée du catalogue (§3.10), une entrée de l'ordre de 64 octets `[à mesurer : bench/scene-document, B3]`, donc 64 Kio ; elle compte les sources de composition, et un niveau en instancie des centaines ; au-delà, la table double, sans échec | 16 à 1 048 576 | documents | moteur, projet ; auteur | prochain allumage du module | — |
| `scene.documents.limit` | entier | `machine = none` : 65 536 : une borne de sûreté contre une ouverture sans fin, pas une capacité ; aucune scène connue n'en approche, et la dépasser est une erreur nommée (`scene.too_many_documents`) | 1 024 à 16 777 216 | documents | moteur, projet ; auteur | immédiat | — |
| `scene.documents.compact_dead_factor` | entier | `machine = none` : 2 : un tampon se compacte quand il a de la place morte et que sa place totale dépasse ce facteur fois sa place vivante ; à 2, la mémoire d'un document reste au plus le double de son contenu, et un compactage coûte au plus ce qu'il libère (A13.7, A19.3 et 8) | 1 à 64 | ratio (place totale sur place vivante) | moteur, projet, session ; auteur | immédiat (la prochaine compaction) | — |
| `scene.query.ancestor_window` | entier, build | 64 (constante `Setting default`) ; `reasoning:` une hiérarchie de scène tient presque toujours dans 64 niveaux, donc une seule remontée par chemin écrit, pour 256 octets de pile (4 octets par ancêtre) ; au-delà de la fenêtre, le résultat est le même et le coût croît comme la profondeur au carré divisée par deux fois la fenêtre (A19.4 et 9) | 16 à 4 096 | ancêtres | projet ; auteur | build (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`) | — |
| `scene.projection.outbox_max_bytes` | entier ou `auto` | `derived(outbox_bytes, reads = ["memory.allowed_bytes"])` : un soixante-quatrième de la mémoire que le processus a le droit d'utiliser, au plus 64 Mio ; au-delà, reprojeter la cible depuis un instantané coûte moins que lui envoyer les paquets en retard. 1 Gio permis : 16 Mio ; 4 Gio et plus : 64 Mio ; `to_measure` (`bench/scene-document` B6) | 1 Mio à 4 Gio | octets par cible | moteur, projet ; auteur | immédiat | — |
| `scene.edit.gesture_wait_ms` | entier | `machine = none` : 3 000 ; d'où il vient : la valeur de Trillion3D, un indice à mesurer (T3D-9) ; un délai à l'échelle d'un geste humain, pas de la machine ; `to_measure` (`bench/scene-document` B6, attente des appels pendant un geste simulé ; puis P3b, gestes réels) | 0 à 60 000 | ms | moteur, session ; auteur | immédiat | — |
| `scene.save.snapshot_budget_fraction` | réel | `machine = none` : 0,03 du pas nominal de la piste d'édition (à 120 pas par seconde, le défaut d'un nouveau jeu (DEC-116), 0,25 ms ; à 60, 0,5 ms ; à 240, 0,13 ms), dans le budget de la frontière de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `to_measure` (`bench/scene-document` B7) ; le reste passe aux lots de service | 0,001 à 0,5 | fraction du pas | moteur, projet ; auteur | immédiat | — |
| `scene.save.snapshot_page_objects` | entier | `machine = none` : 4 096 objets par page d'instantané : le grain de la copie avant écriture (§3.13) ; une page copiée coûte de l'ordre de quelques centaines de Kio `[à mesurer : bench/scene-document, B7]`, assez petit pour tenir dans le budget de la frontière, assez gros pour que la table des pages reste courte ; une taille de structure, pas de machine ; `to_measure` (B7) | 64 à 1 048 576 | objets | moteur, projet ; auteur | prochain enregistrement | — |
| `scene.file.shard_warn_bytes` | entier | `machine = none` : 8 Mio : au-delà, un fichier se lit et se compare mal dans un éditeur de texte et dans git ; une affaire d'outils, pas de machine | 64 Kio à 1 Gio | octets | projet ; auteur | immédiat | — |
| `scene.file.default_shard_count` | entier (puissance de deux) | `machine = none` : 256 ; `reasoning:` des tranches de l'ordre du mégaoctet pour 10⁶ objets, que git et un éditeur de texte supportent, appuyé sur `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC7 : 602,6 Mo pour 10⁶ objets) ; environ 2,4 Mo par tranche, **calculé** (602,6 / 256), sous `scene.file.shard_warn_bytes` ; une disposition de fichiers du projet, identique pour tous ceux qui le partagent | 2 à 65 536 | tranches | projet ; auteur | à la commande `scene.layout.set` | — |
| `scene.names.auto_unique` | booléen | `machine = none` : vrai : un chemin créé par commande désigne un seul objet | — | — | projet, session ; auteur | immédiat | — |
| `scene.composition.max_depth` | entier | `machine = none` : 32 ; `reasoning` : une borne de sûreté contre une résolution fautive (une chaîne qui grandit sans être un cycle), pas une capacité : chaque niveau ne coûte qu'une entrée dans la pile de résolution ; la profondeur réelle des scènes de l'exemple et de comparaison est relevée par B3, et la borne est revue si elle en approche à moins d'un facteur 4 ; `to_measure` (`bench/scene-document` B3) | 1 à 1 024 | niveaux | projet ; auteur | prochain chargement | — |
| `scene.composition.decoded_keep_ratio` | entier | `machine = none` : 1 ; `reasoning` : la réserve des valeurs décodées se compacte quand ses textes inutilisés dépassent ce rapport des textes employés ; 1 garde la réserve sous deux fois ce qui sert, sans compacter à chaque changement (`004-identites-compositions-et-documents.md` A16.2) | 1 à 16 | rapport | projet | prochaine résolution | — |
| `scene.override.keep_world_default` | booléen | `machine = none` : vrai ; `reasoning` : changer le parent d'un objet garde sa place dans le monde, ce que font les éditeurs 3D (`004-identites-compositions-et-documents.md` A21.8 (b)) | — | — | utilisateur, projet, session | prochain appel | — |
| `scene.index.roots` | liste de chemins | `machine = none` : `["scenes"]` : le dossier des scènes d'un projet neuf | — | — | projet ; auteur | immédiat (`scene.document.list {refresh}`) | — |
| `scene.play.stable_ids` | choix : `keep`, `drop` | `machine = none` : `keep` : identité réseau, sauvegardes et liens entre scènes en ont besoin ; `drop` économise 16 octets et une entrée d'index par entité | — | — | projet ; auteur | prochain chargement | — |
| `scene.play.live_edit` | booléen | `machine = none` : faux : une partie en cours ne reçoit pas les éditions | — | — | session ; auteur | immédiat | — |
| `scene.edit.step_arena_block_bytes` | entier | `machine = none` : 64 Kio : le grain auquel l'arène des pas d'un document grandit (§6) ; un pas d'un champ y pèse quelques dizaines d'octets, donc un bloc tient des centaines de pas, et un document édité peu ne réserve qu'un bloc ; `to_measure` (`bench/scene-document` B5) | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | immédiat | — |
| `scene.diff.max_entries` | entier | `machine = none` : 10 000 : une réponse lisible ; au-delà, un compte et un curseur | 10 à 10⁷ | entrées | session ; auteur | immédiat | — |
| `scene.save.migrate` (seconde passe, §3.19) | choix : `touched`, `all` | `machine = none` : `touched` ; `reasoning:` un enregistrement ne doit réécrire que ce que la session a touché, pour que le diff et la fusion restent petits | — | — | projet, session ; auteur | prochain enregistrement | — |
| `scene.file.schema_directive` (seconde passe, T-REG-4) | booléen | `machine = none` : vrai ; `reasoning:` une ligne de commentaire qui donne à tout éditeur de TOML le schéma des composants ; faux pour un projet qui n'en veut pas | — | — | projet ; auteur | prochain enregistrement | — |
| `scene.source_key.max_bytes` (seconde passe, §3.20) | entier | `machine = none` : 256 ; `reasoning:` un GUID d'IFC fait 22 caractères, un identifiant de produit STEP quelques dizaines ; la borne protège la taille d'un bloc, ce n'est pas une capacité | 16 à 4 096 | octets | projet ; auteur | prochain chargement | — |
| `scene.merge.max_conflicts` (seconde passe, §3.19) | entier | `machine = none` : 10 000 ; `reasoning:` au-delà, une fusion n'a plus de sens champ par champ : le pilote rend la main à la fusion de texte de git et le dit | 1 à 10⁷ | conflits | projet, session ; auteur | immédiat | — |
| `scene.save_game.photo_budget_fraction` (troisième passe, §3.22.6) | réel | `machine = none` : 0,05 du pas nominal de la piste d'autorité (à 120 pas par seconde, 0,42 ms) ; `reasoning:` une sauvegarde se déclenche rarement, la photo seule est sur le chemin de l'image et l'écriture est en fond ; au-delà, la photo est prise entière et le dépassement est dit, jamais coupée (une sauvegarde est d'un seul pas) ; `to_measure:` `prep-sauvegarde-fond` (P7), photo à 10⁴ et 10⁶ entités dans `bench/scene-document` | 0,001 à 1 | fraction du pas | projet, plateforme ; auteur | immédiat | — |
| `scene.field_state.max_objects` (troisième passe, §3.22.7) | entier | `machine = none` : 10 000 ; `reasoning:` une sélection de l'éditeur au-delà se lit par pages ; la borne protège la taille d'une réponse, ce n'est pas une capacité | 1 à 10⁶ | objets | session ; auteur | immédiat | — |
| `scene.inline_array.max_values` (troisième passe, §3.22.7) | entier | `machine = none` : 4 096 ; `reasoning:` au-delà, un tableau de valeurs est une donnée lourde (tuiles, poids de pinceau) qui va dans un fichier binaire désigné par `AssetRef`, pas dans le texte que l'on fusionne ; un document qui dépasse est refusé à l'enregistrement, avec le champ (`scene.heavy_inline_refused`) | 16 à 10⁶ | valeurs | projet ; auteur | prochain enregistrement | — |

Les bornes de l'historique (`history.max_steps`, 1 000 ; `history.max_bytes`, 64 Mio) sont des
réglages de la pile générique, déclarés par `t3dd_command` avec leurs défauts (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4,
point 10 du tour d'accord). **`history.max_bytes` ne dépend pas de la mémoire de la machine**
(`machine = none`, comme `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` l'écrit) ; ce design retire la règle dérivée de sa
première version : la même scène, éditée par deux personnes sur deux machines, garderait des
historiques de longueurs différentes, et un pas plus gros que la borne (retirer 10⁶ objets, de
l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est de toute façon gardé seul, et c'est dit (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2). Le
chiffre se mesure par `bench/scene-document` (B5).

`scene.edit.inline_projection_max_changes` de la première passe est **retiré** : la projection
dans le monde de la piste d'édition est bornée par le budget de la frontière, en durée (§3.15).
La référence à `ecs.apply.batch_budget_us` aussi : l'application en volume suit
`ecs.apply.batch_budget_fraction` (0,125 du pas nominal) au nœud S4, borné par ce qui reste de
`frame.service.budget_fraction`.

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| identifiant du format | `t3dd.scene.v1` | identifiant de format |
| extension | `.scene.toml` | identifiant de format |
| forme textuelle d'un identifiant | 16 chiffres hexadécimaux, tiret, 16 chiffres | format (point 13 du tour d'accord) |
| séparateur de version d'un bloc | `@` | format |
| alphabet des clés d'ordre | `0-9A-Za-z` | format : une clé écrite doit se comparer pareil sur toutes les versions du moteur |
| fonction de répartition en tranches | mélange fixe des 128 bits de l'identifiant | format : un fichier ne doit jamais changer de tranche d'une version à l'autre |
| bit de la famille d'identité | bit de poids fort de la part de session | format (point 13 du tour d'accord) |

**Précision A19.1.** **les réglages que les lots fusionnés lisent sont déclarés tout de suite** (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` points 2 et 13) : l'ensemble `SceneDocumentSettings` (`#[derive(Settings)]`, `src/settings/document.rs`) déclare `scene.documents.capacity`, `scene.documents.limit`, `scene.composition.max_depth`, `scene.composition.decoded_keep_ratio`, `scene.source_key.max_bytes`, `scene.index.roots`, `scene.diff.max_entries` et `scene.documents.compact_dead_factor` (A19.3) ; `scene.file.default_shard_count`, que le lot de l'enregistrement déclare avec son lecteur (A19.8), avec les défauts, bornes et prises d'effet du §9 ; `CatalogLimits`, `ResolveLimits`, `DocumentLimits` et `DiffWindow` se construisent depuis l'ensemble (`from_settings`) et son `Default`. `src/settings/mod.rs` crée vides les fichiers de `scene-L4`, `L5`, `L6`, `L10` (`load.rs`, `edit.rs`, `save.rs`, `merge.rs`), où chacun déclare ce qu'il lit. `scene-L7` garde l'inscription, les commandes, le module et la référence du format. Lot : `levee-scene`

**Précision A19.3.** (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 3) `COMPACT_DEAD_FACTOR` (§9 : un tampon se compacte quand sa place totale dépasse ce facteur fois sa place vivante ; à 2, quand la place morte dépasse la vivante, et la mémoire d'un document reste au plus le double de son contenu) est un seuil de comportement : réglage `scene.documents.compact_dead_factor`, entier, 2, `machine = none`, 1 à 64, unité `ratio` (place totale sur place vivante), moteur, projet, session ; corrigé le 2026-11-26 sur le relevé de `levee-scene` : la première rédaction disait « les places mortes dépassent deux fois les vivantes », ce que ni le §9 ni le code ne font ; immédiat (la prochaine compaction) ; sa ligne sort du tableau « Constantes gardées en dur ». Lot : `levee-scene`

**Précision A19.4.** (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 11) la fenêtre d'ancêtres sur la pile de `document/query.rs` (64 : le résultat ne change pas, seulement le nombre de remontées) ne change que le coût : réglage de build `scene.query.ancestor_window`, entier, 64 (constante `Setting default`), 16 à 4 096, ancêtres (sous 16, la fenêtre n'épargne que quelques dizaines d'octets de pile : A19.9), projet, build (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`) ; déclaré dans `SceneDocumentSettings`. Lot : `levee-scene`

**Précision A19.8.** (conformité courte de `levee-scene`) (a) **la règle de compactage est celle A19.3 corrigé** : un tampon se compacte quand il a de la place morte et que sa place totale dépasse `scene.documents.compact_dead_factor` fois sa place vivante ; le code de `levee-scene` écrivait « place morte fois le facteur dépasse la place totale », égale à 2 seulement, inverse ailleurs ; à 1, toute place morte compacte ; à 4, un document garde au plus quatre fois son contenu. (b) Le A19.1 se lit : **sept ensembles dérivés, un par domaine**, réunis dans `SceneDocumentSettings` avec `SETS`, la forme de `TaskSettingSets` (la dérivation fait un domaine par ensemble). (c) `scene.file.default_shard_count` n'a pas de lecteur dans le code fusionné (seules ses bornes de format sont lues) : sa déclaration va dans le fichier de `scene-L6` (`src/settings/save.rs`), avec son lecteur et son contrôle « puissance de deux » (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 13) ; `levee-scene` déclare donc huit réglages. (d) Le §9 gagne les lignes de `scene.documents.compact_dead_factor` et de `scene.query.ancestor_window`, et `COMPACT_DEAD_FACTOR` sort du tableau « Constantes gardées en dur ». (e) La fenêtre d'ancêtres suit la forme unique des réglages de build (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 34), avec un test où une autre fenêtre change le nombre de remontées. (f) À faire quand leurs sources sont dans `develop`, par `levee-scene` s'il n'est pas encore fusionné, sinon par `scene-L4` : les constructeurs publics (`DocumentCatalog::new` et les quatre structures de limites) refusent une valeur hors bornes avec la plage lue des constantes de `levee-settings` (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` points 14 et 15), `WORLD_AXES` lit `t3dd_math::AXES`, et la lecture du réglage de build passe par l'aide de `t3dd_base`. Lot : `levee-scene`

**Précision A19.9.** (premier tour de relecture de `levee-scene`) (a) les comptes A19.8 (b) et (c) se lisent : **six ensembles dérivés** (`scene.documents`, `scene.composition`, `scene.source_key`, `scene.index`, `scene.diff`, `scene.query`) et **neuf réglages** déclarés par `levee-scene` : ceux A19.1 sans `scene.file.default_shard_count`, plus la fenêtre d'ancêtres. (b) Le A19.8 (d) est fait : le §9 a les lignes de `scene.documents.compact_dead_factor` et de `scene.query.ancestor_window`, et `COMPACT_DEAD_FACTOR` est sorti du tableau « Constantes gardées en dur ». (c) **La borne basse de `scene.query.ancestor_window` passe de 1 à 16** (cela remplace celle A19.4) : sous 16, la fenêtre n'épargne que quelques dizaines d'octets de pile et un chemin profond coûte la profondeur au carré ; la description du réglage dit ce coût au-delà de la fenêtre, et ce que la fenêtre prend sur la pile à sa valeur compilée, pas au seul défaut. (d) **Une seule remontée quand le chemin tient dans la fenêtre** : la remontée qui compte la profondeur range les ancêtres dans la fenêtre au passage (les derniers rangés sont les plus proches de la racine), au lieu d'une remontée pour compter puis d'une autre pour ranger ; au-delà de la fenêtre, les tranches suivantes repartent de la feuille comme aujourd'hui. Le parcours prend sa fenêtre en paramètre, et un test l'exerce à plusieurs longueurs (dont 1, 3 et la valeur compilée) : même chemin écrit, nombre de remontées attendu. (e) Les `Default` de `CatalogLimits`, `ResolveLimits`, `DocumentLimits` et `DiffWindow` lisent le seul ensemble dont ils dépendent, sans construire tout `SceneDocumentSettings` (aucune allocation pour lire un nombre). (f) Les noms de champs du format (`target`, `component`, `field`, `value`, `add`, `remove`, `parent`) s'écrivent une seule fois, dans `format/syntax/tree.rs`, et le lecteur comme l'écrivain des surcharges les lisent. (g) `scene.documents.compact_dead_factor` prend effet tout de suite : `scene-L7`, qui branche le module au registre, pousse le facteur dans chaque document ouvert et dans chaque document créé (`set_compact_dead_factor`), et un test le tient. Lots : `levee-scene`, et `scene-L7` pour (g)

**Précision A19.10.** (conformité finale de `levee-scene`, 2026-11-27 : conforme) (a) Un test relie la constante que lit le parcours des ancêtres (`QUERY_ANCESTOR_WINDOW`) à la valeur compilée du réglage de build, pour toute valeur de build. (b) **Une origine n'a qu'un préfixe** : un défaut raisonné qu'une mesure doit encore confirmer se déclare `to_measure:`, le banc d'abord, le raisonnement ensuite, pour qu'il reste dans la liste des valeurs à mesurer du rapport de couverture : `scene.documents.capacity` et `scene.composition.max_depth` (banc `bench/scene-document`, B3). (c) Les bornes du nombre de tranches du format, que trois textes d'erreur recopiaient en clair, s'y lisent des constantes. (d) `Document::set_compact_dead_factor` refuse une valeur hors de sa plage au lieu de la prendre sans rien dire : avec le refus A19.8 (f), à `scene-L4` (`levee-scene` est fusionné avant `levee-settings`). Lot : `levee-scene` pour (a) à (c) ; `scene-L4` pour (d)

**Précision A27.4.** **Les réglages que `scene-L4` déclare, chacun avec son lecteur** (`src/settings/load.rs`, `SceneLoadSettings` et `ScenePlaySettings` réunis dans `SceneLoadSettingSets`) : `scene.load.reveal`, `resume`, `on_error`, `reserve_chunk`, `memory_margin_fraction`, `max_reported_errors`, `read_peak_ratio`, `scene.play.stable_ids` ; `ProjectionOptions::from_settings` lit ceux d'une projection. Ceux dont le lecteur viendra avec un lot qui suit ne sont pas encore déclarés : `scene.load.max_concurrent`, `scene.projection.outbox_max_bytes`, `scene.play.live_edit` (A27.10). `scene.load.chunk_bytes` et `large_block_bytes` le sont depuis `scene-L4b` ; `DecodeSlices::from_settings` les lit

**Précision A27.8.** **A19.8 (f) et 10 (d), faits** : `SettingOutOfRange` (`setting.out_of_range`, la plage lue des constantes `<CHAMP>_RANGE`) ; `CatalogLimits::new`, `ResolveLimits::new`, `DocumentLimits::new`, `DiffWindow::new` (une page d'au moins une entrée et au plus le maximum du réglage, `007-multijoueur-fusion-et-usages-a-venir.md` A18.6) refusent une valeur hors bornes, et leurs champs sont privés derrière des lectures ; `DocumentCatalog::new`, `set_limit`, `Document::set_compact_dead_factor` et `SceneCatalog::new` rendent `Result`. Essai `limits_out_of_range_are_refused`, un refus par constructeur et par réglage. Exceptions de fichiers : `compose/catalog.rs`, `compose/resolve.rs`, `document/read.rs`, `document/compact.rs`, `document/change.rs`, `diff/entries.rs`, `settings/document.rs`, `state.rs`, `tests/compose.rs`, `tests/diff.rs`, `tests/identity.rs`

**Précision A28.8.** **Réglages** déclarés avec leur lecteur, dans `src/settings/save.rs` : `scene.save.snapshot_budget_fraction` (lu par `snapshot_budget`, la part du pas nominal en durée, et `SaveRun::copy_at_boundary`), `scene.save.snapshot_page_objects` (`SceneSaveSettings`), `scene.inline_array.max_values` (`SceneInlineArraySettings`), réunis par `SceneSaveSettingSets::SETS`. **Montrés dans l'éditeur** : exception de fichier accordée par l'agent qui conduit (une ligne) : `crates/t3dd_editor/src/engine_host.rs`, `passed_sets`, gagne `SceneSaveSettingSets::SETS` ; la référence des noms publics que garde l'essai de l'éditeur `every_declared_name_is_the_one_pinned` (`crates/t3dd_editor/tests/fixtures/declared-names.txt`) gagne les trois noms, et l'essai passe. Les autres réglages de l'enregistrement (`scene.save.migrate`, `scene.file.default_shard_count`, `scene.file.shard_warn_bytes`, `scene.save_game.*`) se déclarent avec leur lecteur, à l'étape qui l'écrit (`014-decoupage-en-lots.md` A28.9)

### Dans l'éditeur

Sans objet en P1 : le premier éditeur arrive en P3b (DEC-063), et la section n'est exigée qu'à
partir de P3c. Ce que P3b trouvera : l'arbre de scène lit `scene.object.list` et
`scene.object.get` ; l'inspecteur lit la réflexion et écrit par `scene.component.set` dans un
geste ; l'historique lit `history.list` ; les surcharges d'une instance et les orphelines se lisent
par `scene.instance.get`. Aucune action de ces panneaux n'a d'autre chemin que ces commandes.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contenus en texte** | écrire les contenus en texte lisible | oui | projet | oui | code présent selon l'issue ; tout le réglage : une seule forme d'écriture | spec 006 (issue 333) |
| **Notes jointes à la scène** | joindre des données seulement pour l'éditeur | aucune | scène | oui | tout | (issue 333) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contrôle d'intégrité** | comparer les empreintes des données enregistrées | oui | projet | oui | tout | spec 006 (issue 334) |

### Travail en équipe

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Photos de scène** | garder l'état d'une scène, son nom et son dossier | dossier du projet | personne, projet | oui | tout | spec 006 (issue 337) |
| **Précision des photos** | choisir la tolérance, la compression et les sortes ignorées | auto | projet | oui | tout | spec 006 (issue 337) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scène de départ du jeu** | choisir la scène ouverte par le jeu livré | aucune | projet | oui | tout | spec 006 (issue 338) |
| **Scène de passage** | choisir la scène montrée entre deux scènes | vide | projet | oui | tout | (issue 338) |
| **Options de la scène de départ** | passer des options à la première scène | aucune | projet | oui | tout | (issue 338) |
| **Contrôle des lectures hors limites** | choisir le message montré quand un fichier est abîmé | message clair | projet | oui | code présent selon l'issue ; tout le réglage : message fixe, donné par la scène (`scene.load.on_error`) | spec 006 (issue 338) |
| **Données ajoutées aux réglages d'une scène** | joindre ses propres données | aucune | scène | oui | tout | (issue 338) |
| **Sauvegarde, valeurs avancées** | choisir format, contrôle et compression | livrées | projet, plateforme | oui | `persist.*` et `scene.save.*` ; ni format ni compression au choix | spec 006 (issue 338) |

### Monde ouvert et chargement des scènes

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Pivot d'une scène imbriquée** | choisir centre, coin, ou objet | centre bas | personne | oui | tout | spec 006 (issue 351) |
| **Choisir l'intérieur d'une scène imbriquée** | permettre le choix dans l'arbre ou la vue | arbre | personne | oui | tout | spec 006 (issue 351) |
| **Dossiers gardés à la séparation** | garder les dossiers | oui | personne | oui | tout | (issue 351) |
| **Valeurs propres à une scène imbriquée** | permettre de changer une valeur sans toucher à l'original | oui | projet | oui | tout | spec 006 (issue 351) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Sauvegardes sur console** | choisir le module de sauvegarde | celui du système | plateforme | oui | tout | (issue 359) |

### Plateau virtuel, diffusion et pilotage

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Comparaison de deux états d'une scène** | choisir ce qui est gardé, comparé et remis | tout | personne | oui | tout | (issue 363) |
