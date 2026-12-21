# 3.22 Troisième passe : grands mondes, interface, effets, son et code de jeu (DEC-185 à DEC-206)
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

### 3.22 Troisième passe : grands mondes, interface, effets, son et code de jeu (DEC-185 à DEC-206)

Les études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels et du code de
jeu (`docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md`, `etude-monde-ouvert.md`,
`docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md`, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md`) demandent au monde des **places** : un type, une
origine de lot, un attribut, une forme de photo. P1 les pose pour que P6, P6b, P6c, P3b, P7 et P9
n'aient rien à casser ; le reste est nommé avec son chantier. Chaque ligne dit ce qu'elle coûte à
un jeu solo livré qui n'a pas le module (DEC-101).

#### 3.22.1 La clé de cellule (T-MON-1)

Un type à nous, **`CellKey`**, module `identity` (L3), désigne une cellule d'un monde découpé en
cases emboîtées : **(niveau, x, y, z)**, entiers signés, rangés dans un seul mot. Deux largeurs,
**choisies à la compilation du jeu** par une option de la crate, jamais à l'exécution ; la forme de
64 bits découpée 6/20/18/20 et l'option de 128 bits sont **décidées par DEC-217**, que le banc
`prep-monde-cle` confirme ou fait changer par précision :

| Forme | Bits (niveau, x, y, z) | Pour quoi | Option |
|-------|------------------------|-----------|--------|
| 64 bits (défaut) | 6, 20, 18, 20 | un monde de la taille de la Terre : à la plus petite cellule de `world.cell.base_size_m` (`reglages.md` §3.18) de 64 m, 2²⁰ × 64 m = 67 000 km de côté, 2¹⁸ × 64 m = 16 800 km de haut | — |
| 128 bits | 8, 40, 40, 40 | toute la plage des positions du monde (±2⁴² m, §3.12) à toute taille de cellule | `cell-key-128` |

- **Sans conversion implicite** : ni `From<u64>`, ni `From<CellKey64> for CellKey128`, ni
  opérateur ; on construit par `CellKey::new(niveau, x, y, z) -> Result<CellKey, EcsError>`
  (une coordonnée hors des bits rend `ecs.cell_key_out_of_range`), on lit par des accesseurs. Le
  passage d'une largeur à l'autre est une fonction nommée (`widen`, `try_narrow`), jamais un cast.
  Test de compilation refusée `cell_key_no_implicit_conversion` (L3).
- **La même clé que les groupes** (T-ECS-4, §3.19) : une clé de groupe est désormais un entier non
  signé de 32 bits au plus **ou une `CellKey`** ; l'index de cases unique du monde (§3.19) est donc
  rangé par `CellKey`, sans traduction. Les groupes se rangent dans l'ordre total de la clé : le mot
  rangé, niveau d'abord, puis x, y, z ; un ordre en courbe de Morton n'entre que par précision, si
  `prep-monde-cle` le justifie.
- **Les coordonnées signées sont rangées décalées** (réponse à la question 1 de la fiche de
  `prep-monde-cle`) : chaque champ range sa valeur plus la moitié de sa plage (pour x sur 20 bits,
  x + 2¹⁹ ; x va de −2¹⁹ à 2¹⁹ − 1), jamais en complément à deux. L'ordre du mot est alors **celui des
  coordonnées**, champ par champ (niveau, puis x, y, z) : x = −1 et x = 0 sont voisins dans la table,
  comme dans le monde, et un parcours par plage de voisins reste une suite. Le niveau, non signé, se
  range tel quel. Test `cell_key_orders_same_any_machine` (L3) : l'ordre des clés est celui des
  quadruplets comparés champ par champ, coordonnées négatives comprises.
- **Ce que l'index range avec la clé** (question 2 de la fiche) : pour chaque groupe d'un archétype,
  la **plage de ses blocs**, deux `u32` (premier bloc, nombre de blocs), soit 8 octets, dans la petite
  table triée par archétype de §3.19 ; un groupe commence toujours à un bloc entier, donc la plage
  suffit pour le parcourir sans autre lecture.
- **Genre de réflexion `cell_key`** (L1) et forme textuelle `L<niveau>:<x>,<y>,<z>` (`L3:12,-4,0`),
  la même dans un document, une commande et un journal ; tests `cell_key_text_roundtrip`,
  `cell_key_orders_same_any_machine` (L3).
- **Ce que la clé n'est pas** : une origine qui bouge. Les positions restent en `f64` absolues
  (§3.12) ; la seule réduction vers `f32` relative à la caméra est celle de `t3dd_math` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
  T-MON-2) ; la clé ne sert qu'à ranger, chercher et nommer.
- **Coût éteint** : un type de 8 octets ; sans composant de case, aucun groupe, aucun index (test
  `groups_cost_nothing_when_unused`, inchangé). Banc `prep-monde-cle` (64 contre 128 bits, table
  triée de §3.19 contre table de hachage, 10⁶ cellules : recherches par seconde, mémoire, tri) : banc neuf de la troisième passe, dont la
  fiche est dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, section `bench/prep-monde-cle/`.

#### 3.22.2 L'origine de lot « cellule déterministe » (T-MON-5, DEC-195, DEC-169)

`BatchOrigin` (§3.8) gagne une troisième origine, **à côté de `Service` et de `World`** :

```text
BatchOrigin::Cell { cell: CellKey, version: ContentHash }
```

- **Ce qu'elle promet.** Le contenu du lot est une **fonction pure** de `(empreinte de la cellule,
  écart)` : `version` est l'empreinte du contenu cuit de la cellule et de son écart sauvegardé
  (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22) ; deux machines qui ont la même `version` bâtissent le même lot, octet pour
  octet, mêmes groupes et même ordre (le lot est bâti par le service de cellules de P6, hors du pas,
  à partir de la fonction de projection pure de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22).
- **Comment il entre.** Par l'événement daté de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (« la cellule X, version H, entre au pas
  N », DEC-169) : une entrée de simulation **comme une commande**, relevée et rejouée. Le lot
  s'applique au nœud 1 du pas N, à l'étape des entrées datées, par `apply_creation_batch(batch,
  BatchOrigin::Cell { … })`. Le déchargement est de même un événement daté, appliqué comme une
  destruction en masse par la clé de groupe de la cellule (§3.19), dans l'ordre de la requête.
- **Comment il se coupe** : **par des comptes, comme un lot `World`** (mêmes bornes,
  `ecs.apply.world_batch_rows_per_step` et `ecs.apply.world_batch_bytes_per_step`), jamais par
  l'horloge : le rejeu, sur une autre machine, coupe aux mêmes pas. La suite d'un lot coupé est la
  suite de la même entrée datée.
- **Ce que fait le retour en arrière** (L10) : **le plancher ne monte pas**. L'observateur du retour
  garde l'entrée d'application (cellule, version, plage des naissances) comme pour un lot `World` ;
  un retour avant N défait les naissances (le cimetière et les index gelés de §3.17.2 s'appliquent) ;
  la rafale rejoue l'événement daté au pas N, le service redonne le **même** lot (même `version`), et
  l'application refait les mêmes entités. Si le service ne peut plus donner le lot (cellule
  déchargée de la mémoire, version changée), le retour est refusé avec la cellule nommée
  (`ecs.rollback_cell_unavailable`), jamais deviné.
- **Ce qui ne change pas.** Un lot `Service { owner: scene }` (le nœud S4, un chargement de scène,
  une édition en direct) fait toujours monter le plancher (§3.17.2, test
  `rollback_never_crosses_a_service_batch`, inchangé) : la limite écrite pour l'édition en direct
  reste. **La limite « pour P6 » de §3.17.2 tombe** pour un monde qui charge ses cellules par cette
  origine ; elle reste pour un monde qui les chargerait encore par le nœud S4.
- **Coût éteint** : une variante de plus dans une énumération ; sans option `rollback`, l'observateur
  n'existe pas ; sans monde ouvert (P6), aucun lot de cette origine.

Tests : `cell_batch_origin_reaches_observer` et `cell_batch_cut_by_counts_same_any_machine` (L5) ;
`cell_batch_does_not_raise_floor`, `cell_batch_rewound_and_replayed` (un faux service de cellules :
un lot de 1 000 entités au pas 50, un retour au pas 40, la cellule disparue, puis refaite à
l'identique par la rafale, même empreinte par composant), `rollback_refused_when_cell_unavailable`
(L10, avec `frame-L9` pour la rafale).

#### 3.22.3 L'interface dans le monde (T-UI-1, T-ECS-2, T-ECS-3)

L'arbre d'interface est **retenu** dans un monde (DEC-192) ; P3b le conçoit, P1 offre :

- **Un lien parent-enfant de première classe, ordonné.** La relation de §3.18 prend un attribut
  `ordered` : `#[component(relation(targets = "one", on_target_destroyed = "destroy_source",
  ordered))]`, dont la charge porte une clé d'ordre (`u32`) ; la liste des sources d'une cible
  (`sources_of`) est alors tenue **dans l'ordre de cette clé**, puis de la clé de pose, à
  l'application (une insertion dans une liste chaînée, O(nombre d'enfants)). C'est l'ordre des
  frères d'un écran ; l'index inverse donne les enfants sans parcours. La hiérarchie de placement
  (§3.12) n'est pas celle de l'interface : un élément d'interface n'a pas de `Placement`.
  Test `ordered_relation_keeps_sibling_order` (L5).
- **Des drapeaux sales par aspect, gratuits** : un aspect (style, mise en page, texte, dessin,
  accessibilité) est **un composant à lui** ; la version par type et les marques de ligne de §3.6
  sont alors les drapeaux sales par aspect, sans rien de plus.
- **L'abonnement à un champ, jamais un sondage.** `World::changed_rows(key, since)` rend, sans
  allocation, les lignes d'un type marquées changées depuis une version (les blocs non marqués sont
  sautés par leur marque de bloc, §3.6) ; la réflexion lit un champ par son chemin (`FieldPath`,
  §3.14), sans connaître le type à la compilation et sans `unsafe`. Une liaison de l'interface (P3b)
  s'abonne à (type, entité, champ) dans un index à elle ; à son étape, elle ne lit que les lignes
  changées qui ont une liaison, et compare la valeur du champ à sa dernière copie. Coût : proportionnel aux
  lignes changées liées ; **zéro lecture** quand rien n'a changé. Test
  `changed_rows_reads_nothing_when_unchanged` (L4) ; banc `prep-ui-reactivite` (P3b : 10 000
  liaisons dont 1 % changent).
- **Hors de la photo du monde** : aucun type d'interface n'est `predicted` (la dérivation refuse
  `predicted` sur un type déclaré par le module `ui`, `ecs.ui_type_predicted`) ; l'interface vit dans
  le monde de sa piste de présentation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, étape « interface » après la simulation), si
  bien que le retour en arrière ne la voit pas.
- **Créer ou détruire un écran entier, en masse** : un écran est un document (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22) dont
  la projection est un `CreationBatch` (§3.8) ; le fermer est **une** destruction de sa racine, que
  le nettoyage `destroy_source` du lien ordonné propage à tout l'arbre au même point d'application,
  dans l'ordre fixé (§3.18). Le banc `prep-ecs-masse` (B2) prend un cas de plus : un arbre de 10 000
  éléments ouvert puis fermé par sa racine.
- **Coût éteint** : sans module `ui`, aucun type d'interface, aucun index de liaisons ; `ordered`
  ne coûte qu'aux liens qui le déclarent.

#### 3.22.4 Les objets générés (T-MON-7, DEC-196)

L'**identité stable** d'un objet généré (un arbre placé par une règle, une maison d'une ville
générée) est **une empreinte des mêmes valeurs que le tirage de la génération** (`core.md` §3.16
point 2 : clé = `key_from_seed(WorldSeed)`, compteur = empreinte de la clé de cellule, règle, index), et ce design
la définit, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` y renvoyant :

```text
generated_id(seed, cell, rule, index) = StableId(les quatre mots de 32 bits de
    t3dd_math::draw(clé = key_from_seed(seed), compteur = (empreinte de la cellule, rule, index)))
```

- `rule` est un `RuleId(u32)`, l'empreinte du **nom stable** de la règle (la clé de contenu des règles
  de T-MON-7), jamais un rang d'inscription ; `index` est le rang de l'objet dans la sortie de la
  règle pour cette cellule ; l'empreinte de la cellule est le mot de la `CellKey` (64 bits) ou son
  repli sur 64 bits (option `cell-key-128`), le même que celui du tirage.
- **Aucun second générateur** : la fonction est `t3dd_math::draw`, sans état ; deux machines, deux
  architectures, deux ordres de génération donnent la même identité. Une collision avec une identité
  tirée au hasard (128 bits de part et d'autre) a la même probabilité que deux identités tirées ; elle
  est refusée comme tout doublon d'identité (§3.3 : `EcsError::IdentityTaken` à l'application d'un lot,
  `world.identity_refused` pour un changement différé).
- Le monde la range comme tout `StableIdentity` (§3.3) ; `find_stable` retrouve un objet généré comme
  un objet écrit à la main, et l'écart d'une cellule (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.1) le désigne par elle.
- Test `generated_id_same_any_machine` (L3 : valeurs publiées comparées sur arm64, x86-64 et
  WebAssembly, avec `counter_random_matches_fixture` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Coût éteint : une fonction.

#### 3.22.5 Les effets visuels (T-EFX-2, T-EFX-25, T-NON-37)

- **Une particule n'est jamais une entité** : aucune particule dans le monde ni dans sa photo ; elles
  vivent dans des tampons de la carte graphique (P6b).
- **Un effet est une entité** qui porte un composant `effects.instance` (déclaré par le module
  `effects`, P6b) : **type** (un `AssetRef` vers l'effet), **graine** (`u64`), **pas de naissance**
  (`TickIndex`) et ses paramètres, en composants à lui. L'âge n'est **pas** rangé : il se déduit de
  l'horloge d'effet de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et du pas de naissance, donc aucune écriture par pas. La graine
  d'un enfant est celle du parent plus un indice stable (fonction du socle). Le composant n'est ni
  `predicted` ni `replicated` : un effet n'a aucune autorité (T-EFX-27).
- **La naissance est un événement de présentation daté**, l'attribut neuf
  `#[event(presentation)]` : un tel événement porte une **clé stable** (identité stable de l'entité
  source, type d'événement, pas, rang dans le pas) ; un système `predicted` peut l'émettre (c'est un
  fait de présentation, pas un état) ; la rafale d'un retour l'émet de nouveau **avec la même clé**,
  et le module qui le consomme (les effets, le son : T-AUD-14) ne rejoue pas une clé déjà jouée et
  fond une clé disparue. Le registre de clés jouées est au consommateur (P6b) ; le monde garantit la
  clé et sa stabilité. Test `presentation_event_same_key_after_resim` (L10).
- **Coût éteint** : sans module `effects`, aucun type ; un événement qui n'est pas déclaré
  `presentation` ne porte pas de clé.

#### 3.22.6 Le code de jeu rechargé (T-JEU-3, T-JEU-4, T-JEU-5, T-JEU-6)

Le rechargement du code de jeu est à P7 (`docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`), sur le poste de développement seulement :
le jeu livré est statique (DEC-203). P1 rend le monde **regelable** (§3.4) sans rien perdre :

- **Un type se désigne par son nom stable, jamais par `TypeId`** : c'est déjà la règle des clés (§3.4,
  §3.16) ; un rechargement regèle les types, donne de nouvelles clés et fait correspondre l'ancien et
  le nouveau registre **par nom stable** ou ancien nom ; le type Rust départage seulement des types
  déjà trouvés par leur nom (précision 85 point 9). Les seuls `TypeId` du design servent dans un même binaire
  (les ressources du lot de service, §4) et sont relus après l'échange.
- **Disposition inchangée** (même empreinte de forme pour un type) : les colonnes changent de clé,
  pas de place ; aucune entité ne bouge ; les requêtes et les liaisons de graphe sont recompilées
  hors du pas. Test obligatoire `reload_same_layout_loses_no_entity` (L6 : un regel avec les mêmes
  types sous de nouvelles clés, 10⁵ entités ; même empreinte `content` et `layout` avant et après,
  aucune requête vide).
- **Disposition changée** : les seuls champs `saved` des types changés sont sérialisés **en mémoire**
  par la réflexion, le code est remplacé, puis relus par **le pas de migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** (le
  même qui sert au fichier, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22 : aucun second chemin) ; les autres types restent en
  place.
- **La photo de rechargement** : la photo complète (`capture_full`, `restore_full`, §3.17.2), qui
  copie les blocs entiers, sert aussi de photo de rechargement **sans l'option `rollback`** : elle
  vit sous l'option **`full-photo`**, que `rollback` active et que le rechargeur de P7 active sur le
  poste de développement ; un jeu livré n'a ni l'une ni l'autre. Sa durée se mesure **par rapport au pas** (T-JEU-5) et se compare à
  `frame.reload.snapshot_max_permille` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (la durée maximale de la photo de rechargement, en
  millièmes d'un pas nominal ; défaut 1 000 ‰, un pas) : la photo du monde **est** cette photo, ce
  design n'ajoute aucun réglage ; la pause entière, photo comprise, a son plafond
  `frame.reload.max_pause_steps`. Au-delà, un avertissement le dit, la photo est faite quand même (un
  rechargement est une pause de développement, pas une image du jeu). Banc
  `prep-etat-recharge` (P7 ; dès P1, `bench/ecs-instantane` mesure la photo complète à 10³, 10⁵ et 10⁶
  entités).
- **Coût éteint** : sans `full-photo`, aucun code ; le regel existe déjà (le gel est
  recommençable).

#### 3.22.7 Ce que l'éditeur demande au monde (`etude-editeur.md` §5, DEC-207, DEC-209)

Seuls les points qui servent d'accroche dès P1 sont pris ; l'éditeur est à P3b et P8.

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| l'inspecteur : édition de plusieurs objets, ordre, sections, catégories | quatre attributs de réflexion, au niveau « textes » (absents d'un jeu livré sans textes) : `editor(multi_edit = false)` sur un champ dont une valeur commune à N objets n'a pas de sens (une identité, un lien, une clé de groupe ; vrai par défaut pour les autres), `editor(order = n)` (rang d'affichage, sinon l'ordre des champs), `editor(group = "…")` (une section repliable) sur un champ, et `editor(category = "…")` sur un type de composant (le classement du menu « ajouter un composant ») ; **les genres `entity_ref`, `relation`, `group_key` et `StableIdentity` sont `multi_edit = false` d'office** | rien sans le niveau « textes » | `editor_attributes_in_descriptor` (L2) |
| des descripteurs de type **hors du processus** (extensions isolées de DEC-209, processus de jeu enfant de DEC-207) | `t3dd_reflect::export_catalog(&FrozenTypes, out)` écrit les descripteurs du registre gelé (nom stable, version, alias, genres, bornes, unités, drapeaux, empreinte de forme, attributs de l'éditeur) en JSON par notre écrivain, avec l'empreinte du tout ; c'est **la donnée** dont l'interface d'extension de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`ExtensionApiRange`) et la liaison WIT de P8 se tirent, et que le processus enfant compare à la sienne avant d'ouvrir l'instantané de la scène ; aucune clé de type n'y entre (§3.4) | une fonction | `exported_catalog_round_trips`, `exported_catalog_ignores_keys` (L2) |
| plusieurs mondes d'aperçu à côté du monde de la scène | rien de neuf : un processus tient plusieurs mondes sans rien de global (§3.17.1, « plusieurs mondes par processus ») ; l'éditeur en crée autant qu'il lui faut (aperçu de matière, d'effet, de personnage, vignettes), chacun sur sa piste, **sans partage d'identités** avec le monde de la scène (un `StableId` n'est unique que dans un monde) ; un monde d'aperçu n'est ni `predicted` ni photographié | rien | `preview_worlds_share_nothing` (L3 : trois mondes, mêmes `StableId` dans chacun, aucune collision ni lecture croisée) |

Les structures persistantes `rpds` et `imbl` (MPL-2.0) sont refusées (DEC-061) ; le monde n'en a pas
besoin (les photos copient des blocs).

#### 3.22.8 Pour les deux chemins de l'export web (DEC-215 ; T-WEB-3, T-WEB-6 ; `etude-export-web.md` §6, P1-6)

Le chemin principal de l'export web (**chemin 1**) passe par Trillion3D et ne compile en WebAssembly
que la logique du jeu, **monde compris** ; le second (**chemin 2**, plus tard, P8b) fait tourner notre
moteur entier dans le navigateur. Dans les deux, le monde vit dans une mémoire WebAssembly et peut
n'avoir aucun fil de travail ; P1 tient ces deux traits sans rien coûter à un jeu natif :

- **La mémoire de WebAssembly ne rétrécit jamais.** Les blocs de colonnes, les pages du magasin par
  clé, les voies et les segments sont déjà **réutilisés** : un bloc vidé retourne à la réserve de sa
  colonne (§3.5), jamais au système sur le chemin d'une image. Les réserves suivent **le budget mémoire
  par classe d'appareil** de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : leurs défauts ne supposent aucune machine
  (`ecs.chunk.spare_per_column` garde un bloc par colonne), et leurs octets comptent sous les étiquettes
  mémoire du socle, donc dans **`memory.budget_bytes`** (tiré de `memory.allowed_bytes` et du plafond de
  la classe `device.class`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Là où la mémoire ne se rend pas (le fait
  **`memory.returns_to_system`**, publié par `t3dd_alloc`, faux), `World::trim` garde ce qu'il viderait ailleurs dans la réserve, puisque rien ne
  reviendrait au système, et ne vide que ce qui dépasse le budget ; il le dit dans `world.status`.
  Test `trim_keeps_reserve_when_memory_never_shrinks` (L3, avec le fait synthétique).
- **Zéro fil de travail.** Sans en-têtes d'isolation, une page n'a qu'un fil : l'ordonnanceur de
  l'autre architecte sait tourner avec zéro worker, tout sur le fil appelant, en tranches. Le monde est
  le même quel que soit le nombre de participants (§3.8, invariance) ; le test d'invariance prend ce
  cas : `same_world_any_machine` est joué aussi à **zéro worker** (le seul fil appelant fait tout, plan
  coupé en tranches), et doit donner la même empreinte qu'à 1, 2, 8 et 64 participants. Test
  `same_world_zero_workers` (L5), qui dépend de `ordonnanceur-L2`, le lot du cas « zéro fil ».
- **Coût pour un jeu natif : rien** (DEC-101) : la réutilisation est la règle d'aujourd'hui ; le cas à
  zéro worker n'est qu'un test.

