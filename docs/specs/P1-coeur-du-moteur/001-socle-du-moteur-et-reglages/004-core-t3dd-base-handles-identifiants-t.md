# core — 3. Architecture … 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs (partie 2/2)
Index : [core.md](001-core-sommaire-et-validation.md)

### 3.3 `t3dd_base` : handles, identifiants, temps, erreurs

`t3dd_base` n'a **aucune dépendance du moteur**, et **une seule dépendance tierce** :
`quanta`, la source du **chronomètre rapide d'un fil** (`ThreadStopwatch`), retenue par la mesure
(Q-D1, ci-dessous et §12 ; revue par l'ancien texte `002-ce-que-la-compilation-de-core-l1-a-trouve` (archive), DEC-228 : `quanta` n'est plus la source de
l'horloge monotone, sauf dans le navigateur, §3.16 point 8). La
demande du banc la plaçait là (« quelle source de temps sous `t3dd_base` ? ») ; jusqu'à la
mesure, `t3dd_base` n'avait que la bibliothèque standard. Ce que cela coûte : `quanta` 0.13.0
et ce qu'il tire sur la cible (`libc`, `portable-atomic` ; `raw-cpuid` sur x86, `windows-sys`
sous Windows ; pour le navigateur `web-sys`, `js-sys` et `wasm-bindgen` avec ses macros, donc
`syn` ; pour WASI `wasip1` et `wasip2`), compilés une fois ; ils ne changent jamais avec le code du moteur, donc
n'ajoutent rien à une recompilation incrémentale ; la mesure « socle » de §12 le dira.

- **Handle générationnel.** `RawHandle { index: u32, generation: NonZeroU32 }`, 8 octets,
  `Option<RawHandle>` aussi (niche). Un emplacement dont la génération atteindrait
  `u32::MAX` est **retiré** au lieu de reboucler : aucune référence périmée ne peut redevenir
  valide (pas d'ABA), au prix d'un emplacement perdu tous les 4 milliards de réutilisations.
  Forme textuelle stable : `<index>v<génération>` en décimal (`17v3`), analysée sans
  allocation. Les handles typés se déclarent par une macro déclarative, `define_handle!`, qui
  produit un type concret par usage (`EntityHandle` dans `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, par exemple) : aucune API
  publique générique sur le type pointé (D14).
- **Identifiant stable.** `StableId(u128)` : 64 bits de **graine de session**, puis 64 bits
  de rang. `t3dd_base` ne tire aucun hasard. Une source, `IdSource { seed, next }`, est une
  valeur ordinaire, sans atomique, instanciable et restaurable : son propriétaire la fait
  avancer, son état se sauve et se restaure. Elle ne se partage pas : deux créateurs
  parallèles reçoivent chacun une plage disjointe (`split`), dans un ordre fixé par
  l'appelant, jamais par l'horloge. Ce qui l'emploie (le contexte d'une commande, un script
  rejoué) est dit par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ;
  **un script rejoué installe la sienne** (sa graine et son rang sont dans l'en-tête du
  script, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3), donc rejouer depuis le même document redonne les mêmes
  identifiants. La graine de la session est fixée par le réglage `id.session_seed` ; à
  défaut, **la façade** la tire de l'entropie du système au démarrage (`getrandom` est une
  dépendance de `t3dd_engine`, jamais de `t3dd_base`, qui n'a que `quanta`).
  **Forme textuelle** (tour d'accord final, point 13) : 16 chiffres hexadécimaux minuscules,
  un tiret, 16 chiffres (`<part de session>-<rang>`, par exemple
  `3f2a9c0d81e4b7a2-0000000000000017`), stable d'une version à l'autre, lue et écrite sans
  allocation. **Le bit de poids fort de la part de session** distingue deux familles qui ne
  peuvent jamais se rencontrer : **0** pour une identité **tirée** (graine tirée de
  l'entropie ou fixée par réglage : la façade force ce bit à 0, et le réglage refuse une
  graine qui l'a à 1) ; **1** pour une identité **dérivée** (calculée à partir d'autres
  identités, par exemple par `ContentHasher` sur une chaîne d'identifiants, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8).
  Unique sans coordination entre machines (probabilité de collision entre deux graines
  tirées : 2⁻⁶³, puisqu'un bit est fixé), jamais réutilisé. Créer un `StableId` n'est **jamais sur le chemin d'une
  frame** : les objets du jeu en cours d'exécution ont des handles ; les identifiants
  stables sont ceux des objets d'un document (chargement, édition, commandes à la
  frontière, dans l'ordre total des commandes) ; aucun compteur partagé, donc aucune
  dispute.
- **Compteur de session.** `SessionCounter` : un entier monotone, à un seul propriétaire
  (numéros d'invocation, numéros d'enregistrements du journal), sans atomique ; celui qui
  doit être lu par d'autres threads le publie lui-même.
- **Temps.** Tout temps du moteur est un entier de nanosecondes : `Nanos(u64)` (instant
  depuis le démarrage, horloge monotone), `NanoDuration(u64)`, `FrameIndex(u64)`,
  `TickIndex(u64)`. **`TrackId(u16)`**, l'identifiant d'une piste, vit aussi ici (demande de
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `1a9ad54` : `t3dd_command` le nomme sans dépendre de `t3dd_frame`) ; son sens
  et son allocation restent à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`. Aucun temps n'est accumulé en flottant : un rejeu à pas fixe reste exact
  (EX-11 de `core-boucle-de-frame`). **Deux horloges, chacune pour ce qu'elle tient**
  (l'ancien texte `002-ce-que-la-compilation-de-core-l1-a-trouve` (archive), DEC-228, Q-D1 revue) :
  - **`MonotonicClock`, l'horloge des instants**, lit **`std::time::Instant`**. C'est l'horloge
    de **tout instant comparé ou trié entre fils** : l'instant d'un enregistrement du journal
    (§3.5), d'un événement, d'une image, `WallClock::sample` (§3.13), tout `Nanos`. Une lecture
    prise sur un fil après qu'un autre fil a publié la sienne n'est jamais plus petite : la
    bibliothèque standard s'appuie sur l'horloge monotone du système (`clock_gettime` avec
    `CLOCK_UPTIME_RAW` sur les systèmes d'Apple, `CLOCK_MONOTONIC` sous Linux, Android et WASI,
    `QueryPerformanceCounter` sous Windows : https://doc.rust-lang.org/std/time/struct.Instant.html,
    « Underlying System calls » et « Monotonicity », lu le 2026-11-20), et l'essai de DEC-228 n'y
    trouve aucun recul. Coût : **environ 17 ns** par lecture sur la machine de mesure (17,28 ns,
    écart interquartile 0,14 ns, `prep-memoire` D1). `start` ne fait plus d'étalonnage : il prend
    l'origine de `Nanos`. Exception : dans le navigateur (`wasm32-unknown-unknown`), où
    `std::time::Instant::now` panique, `MonotonicClock` lit `quanta` sur l'horloge de la page
    (§3.16 point 8).
  - **`ThreadStopwatch`, le chronomètre d'un fil**, lit **`quanta`** (`quanta::Instant::now()`,
    `default-features = false`) : **1,29 ns** par lecture (écart interquartile 0,05 ns), 13,4 fois
    moins cher que `std`, hors du bruit (`prep-memoire` D1, §12). Il ne mesure **qu'une durée sur le
    fil qui l'a lancé** : profilage, chronos internes, une boucle d'attente bornée en temps. Il ne
    rend **jamais un instant**, seulement des `NanoDuration`, et **son type n'est ni `Send` ni
    `Sync`** (un champ `PhantomData<Rc<()>>`, en Rust sûr) : le compilateur refuse de le passer
    ou de le partager à un autre fil, donc deux de ses lectures prises sur deux fils ne peuvent pas
    être comparées. Une durée, elle, se publie librement : elle a le même sens sur tous les fils.
  - **Pourquoi pas `quanta` partout** (Q-D1, première réponse) : sur la machine de mesure, `quanta`
    lit le compteur système du processeur (registre `cntvct_el0`, `src/clocks/counter.rs`) **sans
    barrière**. Le processeur peut lire ce registre avant les accès mémoire qui le précèdent dans le
    programme : l'architecture ARM demande une barrière d'instructions (`isb`) avant la lecture, ou
    le registre auto-synchronisé `cntvctss_el0` d'Armv8.6 (FEAT_ECV), pour l'ordonner (série de
    correctifs du noyau Linux pour Armv8.6, « removing the need for an ISB »,
    https://lkml.iu.edu/hypermail/linux/kernel/2108.1/01019.html, lue le 2026-11-20). Même chose sur x86-64 : `rdtsc` « n'est pas une instruction sérialisante », il faut
    un `lfence` avant (https://www.felixcloutier.com/x86/rdtsc, lu le 2026-11-20). Mesuré (essai de
    DEC-228, 8 fils × 100 000 lectures, `release`) : une lecture prise sur un fil sortait plus petite
    qu'une lecture **publiée avant elle** par un autre fil **61 760 et 64 825 fois** sur deux essais,
    **jusqu'à 959 ns** ; sur un même fil, aucun recul. La première mesure de `prep-memoire` (0 recul
    sur 10⁸ appels) ne comparait que des lectures d'un même fil (chaque fil à sa lecture
    précédente : `bench/prep-memoire/kernels/src/part_d.rs`, fonction `monotony`). Ajouter la barrière demanderait de
    l'assembleur en ligne, donc `unsafe` et une crate-frontière, refusées (DEC-083, DEC-228).
  **L'étalonnage de `quanta` se fait au premier appel, une fois par processus** : au moins 500 tours
  d'une microseconde, au plus 200 ms (constantes de `src/lib.rs`) ; la façade le déclenche par
  `ThreadStopwatch::calibrate()` dans une tâche de service bloquante, postée à la fin du démarrage
  (§3.7), jamais sur son chemin ni dans une frame, et `bench/demarrage` en publie la durée. Jusqu'à
  sa fin, `ThreadStopwatch` lit l'horloge du système (`MonotonicClock`) : il n'appelle jamais
  `quanta`, ce qui l'étalonnerait. Un chronomètre garde toute sa vie l'horloge de son départ : une
  mesure ne mêle jamais les deux, donc elle n'est ni fausse ni négative. Sans worker de service, rien
  n'étalonne, et l'horloge du système reste (spec 172). Sur une cible sans compteur,
  `quanta` retombe de lui-même sur l'horloge du système. Seul `t3dd_base` nomme `quanta` : aucune
  autre crate ne la met dans son manifeste, sans quoi un `quanta::Instant`, lui `Send`, pourrait
  passer d'un fil à l'autre (revue de conformité).
  **L'heure du monde**, pour l'audit et les fichiers (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), est un autre type,
  `UtcTime(i64)` (nanosecondes depuis l'époque Unix, en temps universel), lue par
  `UtcClock::now()` (`std::time::SystemTime`), forme textuelle RFC 3339. Elle ne sert jamais
  à ordonner ni à mesurer une durée, et n'est jamais lue dans une frame. Ce que les types de
  temps signifient dans une frame (pas fixe, interpolation, pause) : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.
- **Temps du film et de la vidéo** (seconde passe, DEC-181 ; détail et raisons : §3.13).
  `Rate` est une **cadence rationnelle**, numérateur et dénominateur entiers
  (`24000/1001`, `120/1`), toujours rangée sous sa forme réduite ; `RationalTime` est un
  instant ou une durée comptée en images d'une cadence (un entier et une `Rate`) ;
  `Timecode` est un code temporel heures, minutes, secondes, images, **avec ou sans images
  sautées** ; `WallTime` est une lecture de l'**horloge murale**, prise au même instant que
  l'horloge monotone, à côté de `Nanos`, qui reste le temps du moteur. Aucun de ces types
  n'accumule de flottant.
- **Couleur et lumière déclarables** (seconde passe, DEC-181 ; §3.13). `ColorSpace` nomme un
  espace colorimétrique (une étiquette, sans calcul : les conversions sont à `t3dd_math`,
  P3c) ; `PhotometricUnit` nomme une unité de lumière (lumen, candela, lux, nit,
  exposition). La réflexion de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` les porte sur un champ, comme elle porte déjà une
  unité et des bornes.
- **Réservés, sans code en P1** (seconde passe) : `CompactHandle`, un handle de 32 bits pour
  les tables chaudes, n'entre que si le banc de pool le justifie (T-CPU-11, DEC-154, §12) ;
  sa forme textuelle reprend `17v3`, sans casser celle de `RawHandle`. **`AssetId` n'est plus seulement réservé** (accord avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, seconde passe) : l'identité
  d'un asset indépendante de son chemin (T-IO-3, DEC-145) est un identifiant de 128 bits
  (`AssetId(u128)`, forme textuelle de 32 chiffres hexadécimaux minuscules) qui vit **ici**, dans
  `t3dd_base`, parce que l'outil (`t3dd_project`), la scène et les assets de P4 le nomment sans
  dépendre de l'ECS ; `t3dd_ecs::identity` le réexporte et garde `AssetRef` et `AssetHandle`. Sa
  création (128 bits tirés au hasard, collision testée) est à l'outil et à P4 ; où il s'écrit (fichier
  d'accompagnement ou index central) se tranche avec l'architecte de P4 (§3.15).
- **Erreurs** (accord avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.3). `ErrorCode` : un `&'static str` stable,
  `domaine.raison` en `snake_case` (`memory.pool_full`) ; les codes généraux sont dans le
  domaine `command` (`command.not_found`…), possédés par `t3dd_command`. La liste des codes
  d'un domaine est **fermée et versionnée** : déclarée avec les commandes du module
  (`errors(...)`), vérifiée au gel du registre. `t3dd_base` fournit le type et le test de
  grammaire. Les fonctions chaudes rendent de petites énumérations
  `Copy` qui donnent leur `ErrorCode` sans allocation (`fn code(&self) -> ErrorCode`).
  **Le numéro d'un code dans un événement** (`CodeList::number_of`, écrit une seule fois) : son rang
  dans sa liste plus un, 0 pour un code d'une autre liste. Un code neuf va à la fin de sa liste.
  Chaque liste dont un événement porte les numéros a un essai qui écrit ses codes dans l'ordre publié
  (`codes_keep_their_numbers`) : un code déplacé, retiré ou inséré le rend rouge.
  **L'erreur du moteur** (l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive), qui remplace la première forme : elle nommait un
  `FieldPath` que `t3dd_base` ne peut pas voir, un `ErrorDetails` défini nulle part, et logeait
  des textes statiques dans des valeurs de 8 octets). `EngineError` porte l'enveloppe de
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`{code, message, hint?, field?, hint_command?, retryable, details}`) en
  **quatre champs** : `{ code, message, field, retryable }`. Les trois autres parties de
  l'enveloppe sont **tirées du message**, sans place de plus :
  - **le gabarit** (`MessageTemplate`, un `static` que crée la macro `message!`) porte le
    texte, **le nom de chacune de ses valeurs**, et, s'il y en a, la phrase d'aide (`hint`) et
    la commande à appeler (`hint_command`), toutes deux statiques ;
  - **`details`** est l'objet des valeurs nommées du message : un gabarit
    `"input queue full; retry in {retry_after_ms} ms"` donne `details.retry_after_ms`. Les clés
    sont statiques (les noms du gabarit), les valeurs sont dans les arguments encodés ; aucun
    `ErrorDetails` à part ;
  - **`field`** est un `FieldPath` (ci-dessous), vide quand l'erreur ne vise pas un champ.

  `ErrorMessage` a deux formes : `Encoded { template, args }`, sans allocation, qui peut naître
  partout, la frame comprise ; `Built(Box<BuiltMessage>)`, **hors de la frame seulement**, pour
  un texte déjà construit (une erreur d'entrée-sortie et son chemin, la sortie d'un outil) et
  des détails que la porte des commandes calcule (les noms proches d'une commande inconnue) ;
  `BuiltMessage` garde son gabarit pour l'aide et la commande à appeler. Les tests de zéro
  allocation de la frame (§12) attrapent un `Built` qui y naîtrait. Le formatage se fait à la
  lecture, par la surface qui rend l'enveloppe ou par le lecteur du journal.

  **Les arguments encodés**, une forme pour le journal et pour les messages. Chaque valeur est
  rangée dans des **places de 8 octets**, et **chaque place a une étiquette de 4 bits**, toutes
  rassemblées dans un mot à part : le tampon se lit seul, sans le gabarit. Étiquettes : place
  vide, entier sans signe, entier signé, réel (`f64`), booléen, handle (`17v3`), nom interné
  (le nombre de `NameId` ; son texte vient du lecteur, qui le demande à `t3dd_collections` par
  un objet de recherche que la surface lui passe), identifiant de 128 bits (`StableId`,
  `AssetId` : deux places), durée, instant, pas (`TickIndex`), texte, suite d'une valeur. **Un
  texte est toujours copié** : son premier octet dit sa longueur, ses octets suivent dans les
  places suivantes, marquées « suite » ; trop long, il est coupé à une limite de caractère et
  une marque « tronqué » le dit. Un texte statique (`&'static str`, un `ErrorCode`, un nom de
  module) se copie de même : il n'y a **aucune référence** dans les arguments, donc rien à
  reconstruire depuis des mots, et aucun `unsafe` (`u64::from_le_bytes` et
  `str::from_utf8`). Deux capacités, une seule écriture et une seule lecture (`ArgWriter`, sur
  une tranche, et `ArgsView`, non génériques) :

  | Type | Places | Taille | Texte le plus long | Pour |
  |------|-------:|-------:|-------------------:|------|
  | `EncodedArgs` | 12 | 104 octets (un mot d'étiquettes, 96 octets de places) | 95 octets | un enregistrement du journal (§3.5) |
  | `MessageArgs` | 6 | 52 octets (un mot de 32 bits d'étiquettes, 48 octets de places) | 47 octets | une erreur |

  Un type qui veut entrer dans des arguments implémente le trait `EncodeArg` de `t3dd_base` dans
  sa crate (`NameId` dans `t3dd_collections`, `EntityHandle` dans `t3dd_ecs`). **Les noms d'un
  gabarit sont vérifiés à la compilation** : `message!` pose une assertion constante (une
  fonction `const` qui lit le texte) qui refuse un nom de valeur absent du texte ou une marque
  `{nom}` sans valeur ; `journal!` vérifie de même que le nombre de `{}` égale le nombre de
  valeurs. Aucun coût à l'exécution.

  **Pourquoi la taille compte.** Une fonction qui rend `Result<_, EngineError>` porte la taille
  de l'erreur, et le lint `clippy::result_large_err`, que le workspace refuse comme tout
  avertissement, signale une erreur qui atteint le seuil (par défaut
  `large-error-threshold = 128` octets : https://doc.rust-lang.org/clippy/lint_configuration.html, lu le
  2026-11-19). `EngineError` tient en **120 octets au plus** : code 16, message 64 (la forme
  `Built` loge à côté de la référence du gabarit, dont la valeur nulle impossible sert de
  marque), chemin 32, drapeau 1, arrondi à 8. Un test le vérifie
  (`engine_error_fits_under_the_large_error_threshold`, §12) ; si une cible le dépassait, les
  places du message passent de 6 à 5, jamais l'erreur dans une boîte.

  **Le chemin d'un champ** (`FieldPath`, l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive) : il était défini dans `t3dd_reflect`,
  au-dessus de `t3dd_base`, qui ne pouvait pas le nommer). Il vit **ici**, et `t3dd_reflect` le
  réexporte. C'est une suite de **rangs** : 32 octets, un octet de longueur (le bit de poids fort
  dit « tronqué ») et `FIELD_PATH_BYTES` = 31 octets de rangs écrits en **entiers de longueur
  variable** (7 bits par octet, un rang sous 128 tient en un octet, tout `u32` en cinq).
  Capacité : **au moins 6 pas de rang quelconque, jusqu'à 31 pas de rang sous 128**. Les octets
  inutilisés valent toujours zéro, donc l'égalité et le hachage dérivés sont justes. `t3dd_base`
  ne connaît que des rangs (`push`, `pop`, `steps`, et une forme textuelle en rangs, `#2/0/5`,
  pour le journal) ; **leur sens est à la réflexion** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) : rang de champ d'une
  structure ou d'un n-uplet, indice d'un élément de liste, et pour une énumération à données,
  le rang de la variante puis celui du champ ; `Option` ne prend pas de pas. La réflexion rend
  la forme en noms (`/spawn/count`) quand elle connaît le type de départ. `FIELD_PATH_BYTES`
  est une **constante nommée** de la catégorie « invariant de structure » de la règle n°4, pas
  un réglage ni une règle lue sur la machine (DEC-105 porte sur la machine ; ceci est la taille
  d'un type, fixée à la compilation, que portent l'erreur, chaque liaison d'interface et chaque
  pas d'édition de la scène). Ce qu'elle laisse dehors est dit et vérifié : un type déclaré dont
  le chemin le plus long vers un champ, sans récursion et en comptant 5 octets par indice de
  liste, dépasse 31 octets est refusé par un test de déclaration de la réflexion
  (`declared_types_fit_field_paths`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), qui nomme le type et le chemin ; un chemin plus
  long, possible seulement dans un type récursif, est refusé là où il faudrait le construire
  (`FieldPath::push` rend une erreur, la réflexion `ReflectError::PathTooLong`), et un message
  d'erreur le montre tronqué.

  **Le fichier verrou tenu ouvert** (précision du lot `issues-fichiers-editeur`, demande 14 : la
  vérification était écrite deux fois, dans `t3dd_editor` et dans `t3dd_project`). Elle vit
  **ici**, une seule fois, dans le module `lock_file`. `share_lock_file` règle l'ouverture d'un
  verrou : sous Windows, il partage la lecture et l'écriture, jamais la suppression
  (`LOCK_FILE_SHARING`) ; ailleurs, il ne change rien. `still_names` dit si un chemin nomme encore
  le fichier tenu. Sous Unix, il compare le périphérique et le numéro du fichier, jamais ses dates.
  Ailleurs, il répond oui : sous Windows, un verrou ouvert ainsi ne peut pas être supprimé. Un
  chemin qui ne nomme rien répond non ; une autre erreur du système revient à l'appelant. La
  création d'un projet et le verrou du dossier d'images de l'éditeur l'emploient.
  L'éditeur l'emploie aussi pour le verrou d'une copie de secours et pour le reste de l'ancienne
  écriture des préférences (précision du lot `windows-essais-et-fichiers`, demande 77).
  `let_go_lock_file` rend un verrou, et dit une seule fois dans quel ordre son fichier part. Hors de
  Windows, le fichier est supprimé d'abord, encore tenu : le suivant trouve un fichier neuf. Sous
  Windows, le fichier est fermé d'abord, car aucun descripteur ne laisse supprimer un verrou ouvert.
  Si un autre le tient à ce moment, le système refuse la suppression et le fichier lui reste. Choix
  fait à dessein : le moteur ne partage pas la suppression d'un fichier qu'il
  tient ouvert pour écrire. Comparer deux numéros de fichier sous Windows demanderait un appel au
  système sans voie stable dans la bibliothèque standard.
  Sur le web, le module `lock_file` et ses fonctions sont absents (précision du lot
  `issues-controle-github`, demande 116). Une page n'a pas de fichier : elle passe par le stockage
  des commandes, dont l'écriture sur fichier est absente du web elle aussi.

  **Le disque sans verrou** (précision du lot `issues-fichiers-editeur`, demande 63). Le module
  `lock_file` dit aussi, une seule fois pour toute crate qui verrouille un fichier, si un verrou
  refusé vient d'un disque qui n'en garde aucun. `keeps_no_lock` répond oui quand la bibliothèque
  standard nomme l'échec « non pris en charge ». Il répond oui aussi pour une des erreurs du
  système de `NO_LOCK_ERRORS` : `ENOLCK` sous Unix, les erreurs d'un partage sous Windows. Toute
  autre erreur répond non. `lock_want_may_pass` dit si cette réponse peut passer (demande 80) : oui
  pour `ENOLCK` sous Unix, qu'un disque à verrous donne aussi quand il en manque un moment ; non pour
  les autres, qui sont définitives. L'appelant choisit alors de redemander. Ce que fait une écriture sur ce disque : règle « Disque sans verrou »
  de la spec des commandes
  (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md`).

  **Les deux écritures d'un disque Windows** (demande 292). `disk_root` écrit le début d'un chemin
  Windows dans la forme demandée : courte (`C:`, `\\server\share`) ou longue (`\\?\C:`,
  `\\?\UNC\server\share`). Le fichier d'un jeu garde la forme courte. Une comparaison de chemins
  emploie la forme longue, celle du système. La lettre du disque est une capitale dans les deux.
  `in_disk_form` applique la même règle à un chemin entier : la comparaison des fichiers d'une
  session, le dossier d'une boîte de fichiers, les chemins nettoyés d'un message de compilateur.

- **Ce qu'un programme dit à la personne qui l'a lancé** (demande 150) : `say!` écrit une ligne sur la
  sortie standard, `say_error!` sur la sortie d'erreur. Les programmes livrés n'emploient ni
  `println!` ni `eprintln!`, qui arrêtent le programme quand le lecteur est parti ; clippy les
  refuse dans l'éditeur, ses composants, la façade et l'outil `t3dd`. Une ligne qui ne peut pas
  s'écrire est perdue. Le journal du moteur (§3.5) reste à part : il se lit par `journal.read`.
  - **Un programme qui dessine tient sa sortie d'erreur** (`hold_errors`) et sa sortie standard
    (`hold_output`). Les lignes de chacune attendent alors dans une file de 256 places (constante, pas un réglage : des lignes sont dites avant la lecture des
    réglages). Un fil que le programme crée les écrit (`StreamWriter::run`), un fil
    par sortie.
  - Celui qui écrit n'attend jamais. File pleine, la ligne est perdue et comptée, et le compte est
    dit ensuite.
  - `HeldStream::close` attend la fin de l'écriture, pendant un temps borné. Après ce temps, les
    lignes sont perdues et le programme finit.
  - Les dernières lignes ont toujours une seconde pour s'écrire, même quand la fermeture n'a plus de
    temps. Une panique attend de même avant son message. C'est une constante : une panique n'a pas de
    réglage à lire, et seul un lecteur arrêté fait attendre.
  - Une sortie forcée attend les lignes par `settle_lines`, dans le temps de son réglage
    (`engine.stop.last_drain_ms`).

### 3.4 `t3dd_collections` : tables, noms, files, anneaux, petits conteneurs

- **`FastMap<K, V>`, `FastSet<K>`** : hashbrown 0.17, hachage **`rustc-hash`**
  (`FxBuildHasher`, version 2.1.3) par défaut, retenu par la règle de Q-F1 (§12) : le plus
  rapide hors du bruit en recherche. Face à `foldhash` (le hachage par défaut de hashbrown), il
  est plus rapide hors du bruit sur 5 des 8 recherches mesurées (clés de 32 octets, réussies et
  ratées, à 1 024 et à 1 048 576 clés : 1,30 à 1,75 fois ; clés `u64` ratées à 1 024 : 1,55
  fois), dans le bruit sur les 3 autres, jamais plus lent ; les deux battent la table de la
  bibliothèque standard (SipHash) de 1,7 à 6,9 fois. Machine chargée (§12), un seul thread.
  Acceptent une arène.
- **`SeededMap<K, V>`, `SeededSet<K>`** : la même table avec une graine, pour les seules tables
  dont les clés viennent **de l'extérieur du processus** (textes d'une requête MCP ou UTCP, noms
  lus dans un fichier de projet ou de scène, et la table d'internement des noms). `rustc-hash`
  n'a pas de graine : des clés choisies pour se heurter peuvent ralentir une table jusqu'à la
  rendre linéaire. **Ce qu'une graine protège, et ce qu'elle ne protège pas.** `foldhash` se dit
  lui-même « minimalement résistant » et écrit qu'il « ne prétend pas résister à un attaquant
  interactif » (README de `foldhash` 0.2.0, « HashDoS resistance ») ; et par hashbrown
  (`default-hasher`, sans l'option `std` de `foldhash`) sa graine ne vient que des adresses du
  processus (`foldhash` 0.2.0, `src/seed.rs`, `generate_global_seed`). D'où deux degrés :
  - `SeededHash` : `foldhash` (`fast::SeedableRandomState::with_seed`, `SharedSeed::from_u64`)
    avec une graine **tirée de l'entropie du système** par la façade au démarrage (`getrandom`,
    déjà dépendance de `t3dd_engine`, §3.3) et passée à `t3dd_collections` ; pour les fichiers
    et les requêtes d'outils locaux ;
  - **SipHash** de la bibliothèque standard (`std::collections::hash_map::RandomState`, graine
    tirée du système à chaque table) pour une table exposée à un attaquant qui peut essayer
    et mesurer : les requêtes reçues du réseau quand `link` écoute au-delà de la machine
    (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Son coût est mesuré : 1,7 à 6,9 fois celui des deux autres (Q-F1, §12) ;
    ces tables sont hors de toute frame.
  Le coût de `foldhash` avec une graine explicite n'est pas mesuré à part : seule la source de
  la graine change, le calcul est celui que Q-F1 a mesuré ; c'est une supposition, dite. La
  graine s'installe une fois, à l'étape 1 du démarrage (`install_hash_seed`, §3.7, §4), avant
  tout `declare` ; aucune table à graine n'est créée avant dans cet ordre. DEC-102 : chacune sert là où elle est la meilleure — la plus rapide partout
  où le moteur choisit ses clés (handles, `NameId`, identifiants), une graine là où un autre les
  choisit. `foldhash` est déjà tiré par hashbrown (option `default-hasher`) : aucun paquet de plus.
- **Noms internés.** `NameId(u32)`. Le texte d'un nom se lit **sans verrou** : un tableau en
  ajout seul (`boxcar`, sans `unsafe` de notre côté), dans une table de processus. L'internement
  (texte → identifiant) passe par une table fragmentée sous verrou lecteur-écrivain : il ne
  se fait qu'au chargement et au traitement d'une commande, jamais dans une frame (un test
  de C-2 le prouve : aucun internement dans la fenêtre). Le nombre de fragments est une
  règle, `name.intern_shards` (§9) : la puissance de deux au-dessus des unités de calcul que
  le processus a le droit d'utiliser, pour que deux chargeurs se rencontrent rarement. Un nom
  ne se libère jamais (INV-6) ; sa longueur est bornée par `name.max_bytes` (§9).
  Comparaison : égalité d'entiers. Le texte d'un identifiant et l'identifiant d'un texte se
  lisent par la requête `name.get` (§9), sans rien interner.
  **Borne des noms neufs.** Une source qui peut donner des noms sans fin borne ceux qu'elle
  ajoute à la table. Ce compteur a une seule écriture, `NewNames`, dans `t3dd_collections`. Un
  nom déjà connu est rendu sans être compté. Un texte que la table refuse n'est pas compté non
  plus. Passé la borne, un texte neuf n'est pas interné. Chaque source tient son propre compteur,
  avec son réglage, son message et son code : `engine.track_names` pour les pistes nées,
  `frame.output.names_limit` pour les étages. Un compteur n'a qu'un propriétaire (`&mut`), hors
  de la frame. Si un autre thread interne le même texte pendant l'appel, la source donne moins
  de noms neufs que sa borne, jamais plus.
- **Trois formes d'échange entre threads, toutes de capacité fixée à la création, sans
  nœud par message (EX-14)** :

  | Forme | Producteurs → lecteurs | Bibliothèque | Pleine | Usage |
  |-------|------------------------|--------------|--------|-------|
  | `BoundedQueue<T>` | plusieurs → un (ou plusieurs) | `crossbeam-queue` `ArrayQueue` | la poussée échoue ; l'appelant décide (`busy` pour les commandes) | file d'entrée et de sortie des commandes (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §5) |
  | `SpscRing<T>` | un → un | `rtrb` 0.4.1 | la poussée échoue, le producteur compte la perte | un anneau par thread écrivain du journal (§3.5) |
  | `SequencedRing<R>` | un écrivain → lecteurs sans nombre, **sans verrou**, depuis n'importe quel thread | écrit chez nous en Rust sûr : chaque emplacement est fait de mots atomiques et d'un numéro de séquence ; l'écrivain pose le numéro impair, écrit, pose le numéro pair ; un lecteur copie puis vérifie le numéro et recommence s'il a changé | le plus ancien est écrasé ; un lecteur en retard l'apprend par le numéro | historique du journal (`journal.read` après un numéro), anneaux d'événements de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, historique des modules |

  Un enregistrement de `SequencedRing` est de taille fixe et se convertit en mots
  (`[u64; N]`) : c'est ce qui rend la lecture concurrente sûre sans `unsafe`. **Il ne porte
  donc jamais de référence** (l'ancien texte `001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible` (archive)) : une référence ne se reconstruit pas depuis des
  mots sans `unsafe`. Un texte s'y copie en octets ; un site du journal, un module, une
  commande s'y écrivent par leur **rang** dans une table en ajout seul ou fixée au démarrage
  (§3.5, §3.6).
  **Ordres mémoire** (la forme d'un verrou de séquence écrite avec des atomiques et des
  barrières, H.-J. Boehm, « Can Seqlocks Get Along With Programming Language Memory
  Models? », 2012, https://www.hpl.hp.com/techreports/2012/HPL-2012-68.pdf, lu le
  2026-11-17) :
  - l'écrivain pose le numéro impair (écriture relâchée), puis une **barrière « release »**
    (`fence(Release)`), puis écrit les N mots (écritures relâchées), puis pose le numéro pair
    par une **écriture « release »** ;
  - le lecteur lit le numéro par une **lecture « acquire »** (impair : il recommence), lit les
    N mots (lectures relâchées), puis une **barrière « acquire »** (`fence(Acquire)`), puis
    relit le numéro (lecture relâchée) : s'il a changé, la copie est jetée et il recommence.
  Sur ARM, la barrière de l'écrivain empêche qu'un mot soit vu écrit avant le numéro impair,
  celle du lecteur qu'un mot soit lu après la seconde lecture du numéro. Un test sous `loom`
  (§10, §12) explore les entrelacements d'un écrivain et de deux lecteurs sur un anneau de
  deux emplacements ; le test de lecteurs concurrents sur la machine ne suffit pas seul. Son
  coût d'écriture (N écritures atomiques relâchées, de simples écritures sur la machine de
  référence, deux du numéro et une barrière) se lit sur le banc annoncé `bench/journal` (§12).
- **Petits conteneurs** : `InlineVec<T, N>` (capacité fixe, jamais d'allocation,
  `arrayvec`) ; `BitSet` (mots de 64 bits, écrit chez nous en Rust sûr).
- **Empreinte de contenu.** `ContentHash([u8; 32])`, BLAKE3, stable d'une machine à l'autre,
  calculable **par morceaux** sans allocation (`ContentHasher` : `update` puis `finish`, pour
  dériver une identité d'une chaîne d'identifiants, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) :
  elle sert l'empreinte du catalogue des commandes (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), puis le document de
  scène et les assets. La dépendance entre avec ce premier utilisateur, contrôlée ici (§10).

