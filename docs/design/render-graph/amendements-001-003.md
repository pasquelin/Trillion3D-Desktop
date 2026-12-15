# render-graph — amendements 1-3
Index : [render-graph.md](../render-graph.md)

## 15. Amendements

### Amendement 1 — ce que le premier lot a trouvé en codant (validé par l'agent qui conduit le 2026-12-14, DEC-233, après deux lectures de conformité et sa relecture des reprises, `a7e832d65`)

Écrit par l'implémenteur de `graphe-L1` le 2026-12-14. Le texte validé ci-dessus est inchangé ;
chaque point dit l'écart, sa raison et ce que le code fait en attendant la validation.

1. **Le code d'une passe se donne à la fin de sa déclaration.** Le §4 écrit
   `PassSetBuilder::pass(name, record: Box<dyn PassRecord>) -> PassDecl` : le code est fait avant
   les usages, si bien qu'il ne peut pas connaître les jetons que ses usages rendent, et le jeton est
   la seule voie vers un indice (§3.6). Le code écrit `pass(name) -> PassDecl<'_>`, puis
   `PassDecl::record(self, Box<dyn PassRecord>)`, qui clôt la déclaration ; une passe sans code est
   refusée par `finish` (`render_graph.pass_without_record`). Aucun générique public (D14).
2. **Le code d'une passe est partagé entre les formes.** Il est tenu en `Arc<dyn PassRecord>`
   (infrastructure du module, jamais une donnée du monde, D1) : une recompilation reçoit une copie des
   déclarations (§5) et la forme d'avant garde le sien jusqu'à l'échange. L'API publique reçoit
   toujours une `Box`.
3. **`PassContext::range` rend `Option<BufferRange>`** : un jeton étranger n'a pas de plage neutre ;
   il est compté comme pour `bind`, qui garde `&self` (compteur en `Cell`).
4. **Une passe qui emploie une même plage d'une texture dans deux dispositions** (une cible lue dans
   sa propre passe) est refusée à la compilation (`render_graph.conflicting_uses`) : aucune disposition
   ne sert les deux, et le rejeu strict la verrait fausse.
5. **Ce que la crate ne peut pas encore écrire, faute d'un type ou d'une lecture d'un autre design** :
   (a) **G6, l'empreinte d'une ressource**, demandée à `gpu.md` : `GpuDevice::footprint(ResourceDesc)
   -> Result<Footprint, GpuError>`, publique (la lecture existe dans la couche, derrière
   `ObjectBackend::footprint`, sans voie publique) ; la compilation la prend par le trait
   `FootprintSource`, que le point de service réalisera par elle. **Tant que G6 n'est pas fait, toute
   forme qui tient une transitoire (ou une ressource à elle) est refusée par son budget**
   (`NoFootprints`, `render_graph.memory_over_budget`) : seules les formes faites d'importations
   passent ; **`graphe-sortie` attend G6**, la vue 3D et la mire passant par des transitoires ; (b) **`import_set`, `reads_set`,
   `DeclaredSet`** attendent le type d'ensemble de textures liées par indice (`BindlessSet`), absent
   de `gpu.md` ; (c) **`accel_read`, `accel_build`, `DeclaredAccel`** attendent une voie de
   déclaration d'une structure d'accélération (le §4 n'a pas de méthode qui rende un
   `DeclaredAccel`) ; (d) **`Extent::OutputFixed`** n'est pas écrit : le §4 ne dit pas en quoi il
   diffère d'`Explicit` ; à préciser ; (e) **les niveaux et les couches d'une texture importée** sont
   pris à un : `import_texture` ne les porte pas ; une importation à plusieurs niveaux demande
   qu'elle les porte.
6. **Les usages d'une texture du graphe se déduisent** (`TextureUsage` : lecture, écriture, cible,
   copie), au lieu d'être déclarés dans sa description : une déclaration de moins, et la description
   ne peut pas contredire les passes.
7. **Les classes de tas** se lisent de l'API : trois sous Direct3D 12 (le palier 1, toujours juste au
   palier 2), une ailleurs ; la capacité ne dit pas le palier. Une lecture du palier par `gpu.md`
   rendrait une classe au palier 2.
8. **Les coupures d'une ressource qui sort** (importation, exportation, historique) se posent à la
   sortie de sa dernière passe (`exit`), vers l'usage de sortie ; une ressource gardée entre à chaque
   image depuis son usage de sortie, la disposition de la première image comprise.
9. **Les crochets d'une sortie sont un objet qui fabrique ses nœuds** (`OutputHooks`, un trait aux
   trois méthodes `head`, `before_submit`, `after_submit`), et non trois listes de `NodeSpec` : un
   nœud appartient au graphe qui le reçoit, si bien qu'une recompilation, qui fait un nouveau graphe,
   doit en refaire.
10. **`OutputDesc` ne porte pas la case des bandes** (`tapes`) : le graphe la fait lui-même pour chaque
    forme (`ImageTapesSlot::new(access, form.kept_places())`), parce que le nombre de places gardées
    n'est connu qu'après la compilation (la réponse à G2) et que les bandes gardées d'une forme
    tombent avec elle (§3.7).
11. **La compilation, sa place aujourd'hui et sa place promise.** *(Repris par l'amendement 3,
    brouillon, qui dit comment le lot `graphe-compilation-de-fond` le code.)*
    (1) **Ce qui est codé** : la compilation tourne au point de service du module, hors de l'image ;
    c'est un **retrait provisoire du §3.7**, décidé par l'agent qui conduit (DEC-264 : la promesse
    reste). L'image n'attend jamais cette compilation ; le lot de service, si.
    (2) **L'entrée de l'inventaire du travail attendu** (`core.md` amendement 86 point 4 (b)) :
    **`Interactive`**, non bloquante et indivisible, pour une compilation causée par un changement que
    la personne voit (la taille d'une fenêtre ou d'une vue, une vue ouverte, un niveau de rendu ou un
    réglage de forme changé par une personne) ; **`Normal`**, en bande `Deferred`, pour tout le reste
    (les variantes préparées d'avance, une forme qu'aucune image ne montre).
    (3) **Ce qui attend `core-travail-de-fond`** (`core.md` amendement 86 et `ordonnanceur.md`
    amendement 70, validés sur `develop`) : la compilation posée par `spawn_background`, avec une copie
    des déclarations et le compilateur prêté ; une contribution nouvelle pendant une compilation annule
    l'ancienne par son ticket, et `Cancelled(work)` rend le compilateur prêté ; `background_done` fait
    les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` laissent la forme en place, la compilation
    se reposant à la contribution ou au réglage suivant (D16).
    (4) **Report à `graphe-compilation-de-fond`**, le lot qui ferme ce point, inscrit au §14. Après la
    fusion de `graphe-L1`, les fichiers `crates/t3dd_render_graph/src/graphs.rs` et
    `crates/t3dd_render_graph/src/module.rs` **passent à ce lot**, qui les possède pour y poser la
    compilation en fond.
12. **Les régions de l'anneau d'envoi des images** sont ouvertes par le point de service du module
    (`GpuDevice::begin_upload_region`, « au point de service seulement ») pour chaque appareil dont
    une forme porte des blocs de l'image ; la tranche des blocs est prise par le plan de chaque image
    dans la bande de tête. `reserve_frame_pools`, que nomme le §3.5, n'existe pas dans `t3dd_gpu` :
    seul `claim_image_cases` est appelé.
13. **L'adresse d'un bloc pour le nœud du verrou se lit par son nom** (`OutputImage::image_block(name)`),
    un `ImageBlockId` n'étant unique que dans sa contribution ; une passe qui lit un bloc
    s'enregistre à chaque image (sa bande nomme la tranche de l'image) jusqu'à G1.
14. **Une bande recordée se garde seulement si sa passe a une empreinte propre**, ne lit aucun bloc
    et n'écrit aucune lecture en retour : `CommandTape::keep` jette la bande qu'il refuse, et la
    couche ne dit pas d'avance si une bande nomme l'anneau d'envoi (`names_upload_ring` n'est pas
    publique). **Demande G7 à `gpu.md`** : `CommandTape::try_keep(self) -> Result<KeptTape,
    CommandTape>`, ou la lecture publique de ce fait.
15. **Le réglage `arena.scope = image`** donne le réservoir par image en vol (choix (b) de la question 2
    du mainteneur) : chaque sortie a un jeu de tas **par région de l'anneau d'envoi de son appareil**
    (les images en vol de l'appareil), et chaque transitoire un objet dans chacun ; une image prend le
    jeu de la région que l'appareil lui donne (`claim_image_cases`), et non son numéro modulo les images
    en vol de la sortie : l'appareil ne rend une région qu'une fois finie l'image d'avant sur elle,
    toutes ses sorties ensemble, si bien que l'attente par région couvre l'image qui a tenu ces objets,
    même avec plusieurs sorties sur un appareil ou une sortie qui a moins d'images en vol que de
    régions (`an_arena_per_image_follows_the_region_of_the_image`, deux sorties sur un appareil). Aucune
    image n'attend à son entrée l'image d'avant ; une transitoire ne porte une coupure d'alias que si une
    autre de la même image partage ses octets. Les places de bandes gardées d'une passe sont son
    **cycle** (cases d'une importation variable, couches d'un historique : leur plus petit commun
    multiple) fois ses **tours de région** (les régions, quand elle touche une transitoire de ce
    réservoir ; sinon un) : l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod
    tours)` (`FormPass::cycle`). `CompileInput` porte la portée et les régions (`regions`, lues de
    l'appareil, constantes pour sa vie : hors de la clé de forme). Le budget, son avertissement et
    `arena_bytes` comptent un réservoir par région (`an_arena_per_image_counts_every_case_against_the_budget`).
    **Une forme neuve placée dans les tas de la forme d'avant de sa sortie** (des tas assez grands,
    gardés) les reprend : à la première image de chaque région, pour chaque passe, toute transitoire
    placée qui n'a pas de coupure d'alias en reçoit une, depuis « tout ce qui précède » (ses octets sont
    ceux d'un objet de la forme d'avant) ; les bandes de cette image ne sont pas gardées, et la passe
    perd sa reprise sur cette région une fois son image soumise
    (`a_new_form_on_the_heaps_of_the_one_before_takes_them_over`). La reprise se tient **par passe et
    par région**, non par case : l'objet d'une transitoire ne dépend que de la région, et une passe d'un
    cycle de plus d'une image ne visite pas toutes ses cases
    (`a_new_form_takes_the_heaps_over_once_per_region_whatever_its_cycle`). `ImagePlan::case_of`
    devient `pub(crate)` : il prend la passe (son cycle et ses tours de région), qui n'est pas publique.
    `render_graph.memory.get` montre l'ensemble des réservoirs (`arena_bytes`) et celui d'une région
    (`region_arena_bytes`).
    Les tas de chaque case sont rendus à la fermeture comme au changement de forme
    (`the_heaps_of_every_case_are_given_back`). La mesure qui choisit entre les deux portées
    (`render_graph.arena.measure`) reste au lot `graphe-politiques`.
16. **Les coupures d'une passe de rendu** sont posées juste après l'ouverture de la passe (le
    recorder de `gpu.md` ouvre la passe de rendu dans `begin_render`) ; la réalisation les hisse
    devant la passe (`HeadCuts`). À confirmer par `gpu.md`.
17. **Le nombre d'unités au plus d'une passe longue** est le plus petit de ses éléments et des
    participants de la machine, lus à l'ouverture des sorties (`available_parallelism`) : il fixe
    ses places de bandes gardées, réservées à la compilation. À chaque image, ses unités suivent les
    mots qu'elle a enregistrés la dernière fois contre les mots de l'image divisés par ces
    participants ; une passe coupée autrement que la fois d'avant s'enregistre (ses bandes gardées
    ne vont plus). La borne de B-GPU-4 sur une carte à tuiles reste au lot `graphe-tuiles`.
18. **`render_graph.policy_measured`** n'est pas déclaré : il dit une mesure de la table, et les
    mesures sont au lot `graphe-politiques`, qui le déclare avec elles.
19. **`render_graph.pass_skipped` compte** les passes sautées depuis le point de service d'avant ;
    **`render_graph.import_lost`** se dit une fois, puis de nouveau quand une perte suit un retour ;
    **`render_graph.pass_state_changed`** se dit au point de service qui suit la commande.
20. **Le banc `bench/graphe-rendu` n'est pas écrit.** Le cadre à deux constructions de
    `bench/shared` (`bench_runner::pair`) compare la crate de la tête à celle de la référence ; sur
    `develop`, `t3dd_render_graph` est encore vide, si bien que le programme mesuré ne se construit
    pas contre la référence avant la fusion de ce lot. Le banc s'écrit après cette fusion, ou, si le
    conducteur le veut avant, en une construction qui compare les réglages (`order`, `kept.enabled`,
    `skip_unchanged`) dans un même bâti.

21. **Un jeton porte sa contribution** (écart à la constante du §9, « taille d'un jeton : 32 bits ») :
    `UseToken` tient l'identifiant de sa contribution (32 bits) et son mot (rang de passe sur 16,
    rang d'usage sur 16), soit 64 bits ; `ImageBlockId` tient aussi sa contribution. Sans elle, un
    jeton ou un bloc d'une autre contribution, aux mêmes rangs, se résolvait dans la passe (relecture
    complète du 2026-12-14). Un refus est compté (`tokens_refused`) et rend la texture neutre.
22. **`PassContext::texture(token)` et `PassContext::buffer(token)`** rendent l'objet de la carte
    d'un usage, pour une passe de copie (la copie de la mire de `present`) ; un refus est compté.
23. **`storage_read`, `storage_write`, `storage_rw` d'une texture prennent une plage**
    (`Option<SubresourceRange>`, comme `sample`) : un niveau d'une chaîne de niveaux s'écrit seul.
    Un accès non ordonné, lu ou écrit, prend la disposition générale (une vue de stockage la demande).
24. **Une profondeur en lecture seule dont le chargement n'est pas `Load`** (un effacement) est une
    écriture entière de la ressource.
25. **Une ressource gardée par une passe `keeps_output`, sans exportation**, sort de chaque image par
    son dernier usage dans l'ordre compilé, et y rentre de même : jamais « indéfinie » (une disposition
    depuis l'indéfini jetterait son contenu). Elle reste dans le graphe : aucune coupure de sortie. Une
    importation, une exportation, un historique sortent (`exits`) ; leurs coupures de sortie portent
    les écritures d'avant, celles de la passe ou d'une passe antérieure, vers l'usage de sortie, et,
    quand cet usage la réécrit (une écriture, un changement de disposition), toutes les lectures depuis
    la dernière écriture qui la couvre entière, comme l'entrée d'une passe ; une ressource seulement
    lue, qui sort dans la même disposition vers une lecture, n'en porte aucune.
26. **Un changement de disposition compte comme une écriture** pour les étapes, entre deux lectures
    comme vers `Present` (une coupure vers un usage sans étage, la présentation, ordonne quand même le
    changement après la passe) ; le rejeu strict le vérifie, ainsi que la sortie de chaque ressource.
27. **La coupure d'alias** est posée, en portée `device`, à la première passe de toute transitoire
    placée : ses octets sont ceux des images en vol d'avant et ceux des autres sorties ; en portée
    `image`, à celle d'une transitoire dont une autre de l'image partage les octets, et, à la première
    image de chaque région, **pour chaque passe**, d'une forme qui reprend les tas de la forme d'avant,
    à toute transitoire placée (point 15 : la reprise se tient par passe et par région). **En portée
    `device`, elle ne nomme aucun occupant** (« tout ce qui précède ») : d'autres images et d'autres
    sorties ont tenu les mêmes octets (`aliased_transients_share_ranges_on_every_backend`). En portée
    `image`, elle nomme l'unique ancien occupant quand il n'y en a qu'un, fini avant dans l'image et
    tenant **tous** ses octets ; sinon aucun. Le rejeu strict
    refuse une transitoire placée sans sa coupure. Un `Discard` d'entrée ne se pose que sur une texture.
28. **Une passe qui touche une importation variable et un historique** a pour **cycle** le plus petit
    commun multiple de leurs cases ; ses places sont ce cycle fois ses tours de région (point 15) :
    l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod tours)`, et chaque objet
    son tour `n mod cases` dans le cycle (au lieu du plus grand des deux).
29. **Les couches d'un historique neuf, et toute texture gardée ou exportée** faite avec sa forme,
    passent une fois, hors de l'image, de l'indéfini à la disposition que leur première image suppose
    (une bande de fond, `submit_background`, au point de service qui les crée), sous Direct3D 12, Vulkan
    et une console ; sous Metal, rien.
30. **Les objets neutres sont ceux de l'appareil, faits par le module** (`NeutralObjects`) : une texture
    1 × 1, lue et destination de copie, et un **tampon neutre**, chacun avec sa vue. **La taille du tampon
    est un réglage déclaré**, `render_graph.neutral.buffer_bytes` (256 octets par défaut, un bloc de
    constantes tel qu'un shader en lit d'un coup ; de 16 à 65 536 ; arrondie au mot de son
    remplissage ; prise au rechargement du module) : la couche ne publie ni l'alignement des vues de
    constantes ni la plus grande plage liée, auxquels la rattacher ; quand `gpu.md` publiera l'une ou
    l'autre, le défaut s'y rattache. Leur valeur (zéro) y est mise une fois hors de l'image, par une bande de
    fond (la copie d'un texel, le remplissage du tampon), puis la texture passe à la disposition d'une
    lecture ; tant qu'aucune région de fond de l'anneau n'est libre (le premier service de `gpu` les
    ouvre), la bande est retentée à chaque point de service. La couche n'en publie pas. Demande à
    `gpu.md` (G8, faible) : une texture et un tampon neutres publics de la couche rendraient ceux-ci
    inutiles.
31. **Les régions de l'anneau d'envoi des images** ne s'ouvrent qu'au point de service (`gpu.md`
    §3.8) ; chaque image d'une forme qui porte des blocs demande donc le service du module, qui les
    rouvre. **Demande à `gpu.md` (G9)** : que la couche rouvre elle-même la région d'une image une fois
    la carte passée (à la reprise des bandes, ou au service de `gpu`), ce qui retirerait cette demande
    par image. Une image perdue après la prise de ses cases rend sa prise (`claims`) : l'image suivante
    reprend la même région, dans l'ordre ; les réserves prises restent à la région, libres pour son
    image suivante (`gpu.md` §3.10, vérifié dans `t3dd_gpu`). Cette demande de service par image
    relève de l'écart du §13.1 « La garde des bandes qui lisent un bloc de l'image attend la racine
    d'image (G1) » : **à porter au mainteneur avec G9**.
32. **Les réglages et leur lecteur** : `render_graph.unused.window_ms` est lu par l'observation des
    usages jamais liés (§3.6), écrite dans ce lot avec l'événement `render_graph.declared_unused` (une
    cible, posée par le graphe lui-même, n'est jamais dite ; la fenêtre d'une passe part de son premier
    enregistrement) ; `render_graph.timing.per_pass` pose une
    portée de temps par unité enregistrée, nommée par la passe (`begin_timing`) ; **la lecture de ces
    temps et l'anneau de `render_graph.stats.history_ms`** attendent la lecture des horodatages de la
    couche (`gpu-L7`) : leur lecteur est ce lot-là, ou un lot de ce design qui le suit ;
    **`render_graph.policy.measure_on_first_open`** est lu par la mesure de la table de politique, au
    lot `graphe-politiques`. Aucun n'est retiré. `kept.enabled`, `skip_unchanged` et `record.split`
    sont lus par chaque image sans recompiler ; la clé de forme ne tient que ce qui change une forme
    (le **contenu** des contributions, point 48, capacité, images en vol, ordre, alias, coupures et portée résolues par la table de
    l'appareil, seuil d'avertissement, limites, portées de temps) : un réglage ou une ligne de la table
    ne recompile que les sorties qu'il touche.
33. **Les bascules des passes facultatives** sont des atomiques de l'image, gardées par la sortie d'une
    forme à la suivante ; `pass.enable` et `pass.disable` ne sont jamais « occupées » et ne disent rien
    pour une bascule sans effet ; les décisions de la dernière image se lisent à tout moment.
34. **Retirer une contribution, c'est la déposer vide** (`ContributionSink::withdraw` inchangé) ; une
    sortie sans contribution reçoit une forme vide, qui arrête la précédente et rend son réservoir.
35. **Les objets d'une forme remplacée** sont rendus quand son propriétaire prend le nouveau graphe ;
    les tas d'un réservoir remplacé, quand toutes les sorties de l'appareil ont pris un graphe lié aux
    tas en place. Avec la portée `image`, chaque sortie a ses tas, grandis seulement au besoin. Un refus
    rend tout ce que l'essai avait fait ; l'essai (clé et génération du réservoir) est noté, réussi ou
    non. La fin du module rend tout (sorties, tas, texture neutre). Une pression de mémoire
    (`trim`) rend les réservoirs au point de service qu'elle demande.
36. **Codes** : `render_graph.device_ended` (la porte de l'appareil fermée) ; `RenderGraphError::Refused`
    porte le code de la couche qui a refusé (la carte, l'ordonnanceur) ; `render_graph.unknown_anchor`
    dit aussi une déclaration d'écritures concurrentes qui ne nomme aucune passe.
    `render_graph.policy.set` refuse un appareil sans sortie ou un choix d'une autre sorte ;
    `render_graph.policy.list` écrit chaque ligne `appareil sorte choix comment`, dans les mots que
    `policy.set` lit.
37. **Le bloc de l'image pour le nœud du verrou** se résout une fois, hors de l'image
    (`OutputImage::block_slot(name)`), puis se lit à chaque image (`block_address(slot)`, deux lectures
    atomiques) ; la tranche des blocs n'est plus remise à zéro à chaque image : chaque bloc est écrit par
    son auteur ou par le verrou (§3.16). Précise le point 13.
38. **L'ordre à pic mémoire bas, pistes du banc** (DEC-313, sources vérifiées) : le programme linéaire
    en nombres entiers d'arXiv 2308.13898 (Zhong et al., 2023 : l'ordre optimal d'un graphe de calcul,
    l'ordre seulement), MemoriaNova (ACM TACO 22(1), 2025), les ordres certifiés d'arXiv 2610.23328
    (Fomin et al., 2026) ; `bench/graphe-rendu` compare leurs pics à celui de l'ordre `memory`.
    **`lower_bound` est le pic de l'ordre retenu** (la somme des tailles vivantes à sa pire passe), la
    borne basse du placement de cet ordre, **pas l'optimum** sur tous les ordres.
39. **Une passe sans usage** est une passe de calcul, jamais une copie ; **`PassKind` est celui de
    `t3dd_gpu`**, et la table de politique prend `Option` pour « par la table » (pas de type propre).
40. **Une plage sur une importation est refusée** (`render_graph.range_on_import`) : `import_texture`
    ne porte pas les niveaux et couches de l'importation (point 5 (e)), si bien qu'une importation
    s'emploie entière, jusqu'à ce que sa déclaration les porte.
41. **Une image perdue rend sa prise** seulement si aucune autre prise n'est venue entre-temps
    (`compare_exchange`) ; sinon rien n'est défait, le tour avance.

42. **Les essais du §12** (critère de fin) :
    - écrits dans ce lot : `compilation_never_stalls_the_image` (la compilation tourne au point de
      service, point 11 : l'essai montre l'ancienne forme qui continue, ses objets tenus, jusqu'à la
      prise du nouveau graphe ; **la preuve est partielle** : il ne montre pas une compilation en
      fond pendant que l'image tourne, ni son annulation ; **l'essai complet va au lot
      `graphe-compilation-de-fond`**), `guard_band_enlarges_the_rendered_extent`,
      `recording_spreads_over_participants` (à un et quatre participants, les unités et leurs
      éléments dans l'ordre de soumission, enregistrées dans le désordre),
      `every_setting_combination_compiles_the_strict_replay` (ordre, coupures, alias, portée, sur
      les cinq colonnes simulées), `kept_tapes_do_not_survive_a_new_form`,
      `a_refused_tape_loses_one_image_at_most`, la forme à une file de
      `aliased_transients_on_two_queues_never_overlap_in_time`, `undeclared_resource_cannot_be_bound`
      (avec son essai de non-compilation), `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
      `declared_unused_is_reported_not_removed` (la voie de l'observation de
      `declared_unused_is_reported_and_dropped` : un usage jamais lié est dit, jamais retiré),
      `a_lost_import_from_another_process_reads_the_neutral_texture` (une importation perdue est
      lue par l'objet neutre de sa sorte, texture ou tampon, à chaque image, jusqu'à son retour ;
      la passe qui l'écrit est sautée ; point 47) ;
    - **ne peuvent pas encore s'écrire**, chacun avec ce qui le portera :
      `memory_and_declared_orders_give_the_same_image` — comparer deux images au pixel près demande
      des passes qui dessinent (pipelines, `gpu-L6`) et la relecture d'une ressource du graphe
      (`render_graph.resource.export`, lot `graphe-diagnostic`) ; avec des effacements et des copies
      seuls, l'égalité est vraie par construction ; il part avec `graphe-diagnostic` ;
      `binding_a_removed_token_gives_the_neutral_index_and_recompiles` et
      `declared_unused_is_reported_and_dropped` lui-même, sa voie de retrait — toujours promis : aucun
      jeton n'est retiré sans la réflexion des
      pipelines (`shaders-et-pipelines.md`, demande S1) ; ils partent avec son premier lot ;
      `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` — la couche ne
      publie que le compte des ressources en attente (`awaiting_residency`), pas l'état d'une
      ressource : **demande G10 à `gpu.md`** (l'état de résidence d'une texture importée, lu par
      le plan) ; il part avec elle ; `pipeline_not_ready_skips_its_group` et
      `recompiling_the_graph_compiles_no_pipeline` — la couche n'a pas encore d'état des pipelines
      ni le compteur de C-3 (`gpu-L6`) ; `pass_timings_are_read_without_serializing` — les portées
      de temps sont posées (point 32), leur relecture attend `gpu-L7` ; la forme à deux files de
      `aliased_transients_on_two_queues_never_overlap_in_time` part avec `graphe-politiques` ;
    - la valeur vue par chaque passe dans `lock_node_rewrites_the_camera_block_seen_by_every_pass` :
      l'essai vérifie que chaque passe lit l'adresse que le verrou réécrit ; la réécriture elle-même
      (`rewrite_before_submit`, P166) n'est pas publique dans la couche : la valeur lue part avec le
      lot de `gpu.md` qui la publie.
43. **Le poids du module dans un jeu livré** (§12, « Module au choix ») se mesure au lot
    `graphe-sortie`, quand `examples/p2-fenetre` passe par le graphe.
44. **`keep_declared`** est tenu par chaque usage et montré par `render_graph.pass.get`
    (`ressource:disposition:kept`) ; son lecteur, le retrait sur preuve de la réflexion, attend la
    réflexion des shaders (point 42).
45. **Un réglage sans lecteur encore** (`render_graph.policy.measure_on_first_open` ;
    `render_graph.stats.history_ms` est lu depuis le point 54) le dit dans sa description (« not read yet: it
    arrives with … ») ; l'avertissement de `setting.set` qu'exige REG-14 n'a pas de voie dans le
    registre des réglages : **demande R1 à `reglages.md`** — une déclaration « pas encore lu » d'un
    réglage, que `setting.set` rend en avertissement.
46. **Les empreintes de l'image** prennent le mélangeur unique du socle (`t3dd_base::mix`, la
    finalisation de SplitMix64 : Steele, Lea et Flood, *Fast splittable pseudorandom number
    generators*, OOPSLA 2014, doi:10.1145/2660193.2660195 ; aussi pris par `t3dd_tasks`) ; la clé de forme, le hachage de contenu
    de `t3dd_collections` (§3.7). Un jeton d'une autre sorte donné à `texture`, `buffer` ou `range`
    est compté comme un refus. Une unité et un compte d'unités tiennent seize bits : le nombre
    d'unités d'une passe y est borné à la compilation.

47. **Une importation perdue** (son producteur parti) : une passe qui la **lit** par un shader reçoit
    l'objet neutre de sa sorte (point 30) par `bind` et `range` — la texture neutre pour une texture, le
    tampon neutre et sa plage entière pour un tampon (la taille que dit le réglage
    `render_graph.neutral.buffer_bytes`, 256 octets par défaut), jamais l'indice d'une texture pour un tampon ;
    aucune image n'est perdue pour elle. **Une copie n'en reçoit jamais** : `texture` et `buffer`
    refusent une importation perdue, comptée (`tokens_refused`), l'étendue de l'objet neutre n'étant pas
    celle de l'importation. Une passe qui l'**écrit** ou **copie depuis elle** est sautée
    (`SkipReason::ImportLost`, dite `skipped_import_lost`) et ses bandes gardées sont oubliées dès que la
    perte est vue, même si la passe, facultative, est éteinte à la même image
    (`a_switched_off_writer_of_a_lost_import_forgets_its_tapes`) : elle s'enregistre de nouveau à son
    retour. La perte entre dans les entrées de toute passe qui touche l'importation, lue ou écrite :
    aucune bande gardée n'est reprise de part et d'autre de la perte
    (`a_lost_import_from_another_process_is_counted_and_skips_its_writer`).
    **La lecture d'un tampon perdu est bornée** : la vue que `bind` donne est celle du tampon neutre
    lui-même, de 256 octets, et `range` en rend la plage entière ; un shader qui lit par la plage qu'on
    lui donne n'en sort jamais. Un shader qui lirait au-delà, d'après la taille qu'il suppose à
    l'importation, sort de la vue liée : l'accès robuste de Vulkan et de Direct3D 12 y lit zéro ; sous
    Metal, qui ne le garantit pas, la règle est de lire par la plage donnée.
    **Notés, sans correction, faute d'appelant aujourd'hui** (relecture du 2026-12-14, tour 5) :
    (a) un échec d'envoi d'une bande (`push` refusé) marque sa passe cassée, pas encore ses lecteurs,
    qui liraient ce qu'elle n'a pas écrit — la règle à tenir : les marquer comme pour une faute ;
    (b) les coupures et l'en-tête d'une passe qui lit une importation perdue nomment encore l'objet de
    l'importation, et non l'objet neutre — la règle à tenir : des coupures et un en-tête de repli, liés
    à l'objet neutre, choisis comme `taking_over` ; (c) une passe sautée parce qu'elle écrit une
    importation perdue, qui écrit aussi une transitoire, laisse ses lecteurs lire des octets jamais
    écrits — **la règle à tenir quand le premier appelant arrivera : sauter aussi le groupe de la
    passe** (elle et ce qui lit ses transitoires, comme une passe facultative éteinte).
48. **La clé de forme** (§3.7) : son premier mot est le **contenu des déclarations** des
    contributions (`content_word`, le hachage de contenu de leurs ressources, importations et cellules
    de version, passes, usages, drapeaux, pipelines, ancres, blocs de l'image), et non un numéro de
    dépôt : **une contribution identique déposée de nouveau ne recompile rien** et garde la forme, ses
    objets et son placement (D16) ; une variante se retrouvera par sa clé (`graphe-variantes`). **Le
    code des passes, lui, est toujours pris du nouveau dépôt** (décision de l'agent qui conduit,
    2026-12-14) : au point de service, hors de l'image, le module fait une nouvelle image de la même
    forme, où chaque passe reçoit le code de son rang (sa contribution, son rang dans elle, son nom),
    sur les mêmes objets et les mêmes tables liées ; son propriétaire la prend comme tout graphe neuf
    (`ServeReport::codes_taken`). **Les bandes gardées de l'ancien code ne sont jamais rejouées** : le
    §3.13 fait de l'empreinte ce dont l'enregistrement dépend *hors du graphe* et ne dit pas qu'elle
    couvre un changement du code lui-même ; le plus sûr est retenu — la nouvelle image part sans bande
    gardée, chaque passe s'enregistre une fois avec son nouveau code, puis garde sa bande comme avant.
    Un dépôt prend la place de la contribution d'avant, à son rang : l'ordre, donc le contenu, ne bouge
    pas (`the_same_contribution_deposited_again_keeps_its_form_and_takes_its_code`). **Le code n'est
    pris que si le contenu du dépôt est celui dont la forme en place a été compilée** (le mot de
    contenu de l'image en place, gardé avec elle) : jamais greffé sur une forme d'autres déclarations
    (`a_refused_contribution_deposited_again_is_never_grafted_onto_the_form_in_place`). **Une sortie en
    refus qui reçoit de nouveau les mêmes déclarations est réessayée** : son essai est oublié, un refus
    passager (la carte, l'ordonnanceur) ne reste pas. Les cellules de version sont nommées dans le
    contenu par un numéro tiré d'un compteur à leur création, jamais par leur adresse, qu'une cellule
    neuve pourrait reprendre. L'essai d'une sortie
    (`tried`) garde ses onze mots tels quels, comparés exactement à chaque point de service ; la clé
    (le hachage des onze mots) n'est calculée que quand ils changent, et `render_graph.output.list` la
    montre (`shape_key`, en hexadécimal). Rien n'est refait quand rien ne change
    (`the_shape_key_is_hashed_only_when_its_words_change`).
49. **Les transitoires qui partagent des octets** (le choix des coupures d'alias) : en portée
    `device`, toute transitoire placée, sans liste ni tri ; en portée `image`, un tri par classe et par
    adresse d'une liste des placements, puis un seul balayage qui garde la fin la plus haute de la
    série en cours (O(T log T) au lieu de comparer chaque paire) : le balayage de Shamos et Hoey
    (*Geometric intersection problems*, FOCS 1976, doi:10.1109/SFCS.1976.16), ici en une dimension
    (DEC-313, vérifié le 2026-12-14). La compilation et le rejeu strict appellent le même calcul ; le
    rejeu lui donne les placements de la forme sans les recopier d'abord (la liste triée est la seule
    qu'il fait) (`aliased_ranges_are_found_by_one_sweep`). Sans partage (`alias.mode = off`), chaque
    transitoire se pose au-dessus du haut courant de sa classe, tenu à mesure, sans relire celles
    déjà posées.
50. **Le mélangeur unique du socle** reste la seule écriture de SplitMix64 dans le moteur (Steele, Lea
    et Flood, *Fast splittable pseudorandom number generators*, OOPSLA 2014,
    doi:10.1145/2660193.2660195). **`t3dd_base` gagne le module `mix`** : `finalize` (la finalisation
    seule), `split_mix` (un pas depuis une valeur), `mix_into` (une valeur mêlée à un état) et `next`
    (le pas suivant d'une suite : l'état avancé de son incrément, puis finalisé). Le format de scène y
    mélange ses identités en éclats, **avec les mêmes bits** (mêmes constantes, mêmes décalages :
    vérifié par `shards_keep_the_bits_of_the_format`) ; les tirages d'essai de l'horloge et des
    graphes tirés de ce lot passent par `next` (la même suite qu'avant, aux mêmes valeurs) ; les
    scripts du monde de l'ECS par `split_mix`. **Exceptions de fichiers hors du lot**, pour cette seule
    raison : `crates/t3dd_base/src/mix.rs` (neuf), `crates/t3dd_base/src/lib.rs` (sa ligne `pub mod
    mix`), `crates/t3dd_tasks/src/graph/run.rs` (le brassage de l'ordre des nœuds prend `split_mix`, sa
    copie retirée), `crates/t3dd_scene/src/format/syntax/write.rs`, `crates/t3dd_frame/src/clock/real.rs`,
    `crates/t3dd_ecs/tests/common/mix.rs` et `crates/t3dd_ecs/tests/l5_architectures/reference.txt`
    (les empreintes de référence, remises une fois : le monde de l'essai tire ses corps par
    `split_mix`, et non plus par son mélangeur à lui ; `next` ne les touche pas, vérifié). **Note
    jumelle** : `core.md` amendement 87 (validé avec cet amendement ; précisé par l'amendement 97 : `xorshift` et `GAMMA`, amendement 3 point 13). Pour les autres designs, une phrase chacun :
    **`ordonnanceur.md`** — le brassage d'essai de l'ordre des nœuds (`task.shuffle`) tire par
    `t3dd_base::mix::split_mix`, mêmes bits ; **`scene.md`** — l'éclat d'une identité se calcule par
    `t3dd_base::mix::finalize`, bits du format inchangés ; **`frame.md`** — rien de son comportement, un
    tirage d'essai de l'horloge seulement ; **`ecs.md`** — rien de son comportement, le mélangeur des
    essais de `l5_world` et `l5_architectures` seulement. Reste hors du moteur
    `bench/shared/src/split_mix.rs`, le générateur des bancs, qui ne dépend d'aucune crate du moteur
    (deux constructions comparées).

51. **Metal** (critère de fin du §14) : le vrai backend Metal n'exécute pas encore de dessin ni de
    copie enregistrés par une bande — les lots `metal-pont-dessin` (la frontière qui pose les commandes
    de rendu) et `metal-dessin` (leur réalisation) ne sont pas fusionnés. **Sont en attente sur Metal**,
    pour cette raison, tous les essais qui jouent une image sur un appareil : ceux de `nodes_tests`
    (le plan, l'enregistrement, le rassemblement, les bandes gardées, les unités d'une passe longue,
    `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
    `a_lost_import_from_another_process_reads_the_neutral_texture`,
    `a_refused_tape_loses_one_image_at_most`, `recording_spreads_over_participants`,
    `image_graph_allocates_nothing_once_warm`) et ceux de `graphs_tests` qui font des objets et jouent
    des images (`compilation_never_stalls_the_image`, `kept_tapes_do_not_survive_a_new_form`,
    `undeclared_resource_cannot_be_bound`, les réservoirs par image en vol, les objets neutres), en
    attente de **`metal-pont-dessin` puis `metal-dessin`**. Les essais de la compilation et du plan
    (`compile/tests.rs`, `image_tests.rs`), sans appareil, tournent partout. Le critère de fin du §14
    le dit.

52. **Les réglages dans l'éditeur** : ils sont déclarés et listés par `setting.list` ; ils n'entrent
    dans la fenêtre des réglages de l'éditeur qu'avec le module dans l'hôte du moteur de l'éditeur :
    **`graphe-sortie` les y fait entrer** (`crates/t3dd_editor/src/engine_host.rs`, sa liste `MODULES`),
    avec le module lui-même. Le manuel le dit.

53. **Le banc** `bench/graphe-rendu`, ses fichiers et son critère sont **transférés au lot
    `graphe-banc`** (§12, §14), qui le mesure avant et après `graphe-compilation-de-fond` (`core.md`
    amendement 86 point 12 bis). Le point 20 se ferme ainsi.

54. **Les commandes du §9 que ce lot écrit**, complétées telles que la table les promet (conformité du
    2026-12-14, G3) : `status` (par appareil, son réservoir, sa taille et son pic ; par sortie, sa clé de
    forme, son étendue, sa capacité, son dernier refus avec son code, sa passe et sa ressource, ses
    compteurs ; les chemins bloqués, chacun ce qui manque et pourquoi) ; `output.list` (appareil,
    contributions, version de forme par sa clé) ; `graph.get` (`detail?` : `summary`, `passes`,
    `full`) ; `pass.list` (contribution, nature, file, chaîne, unités, état de la dernière image, mots
    de sa bande) ; `pass.get` (argument `pass` ; usages, coupures, groupe de saut, empreinte) ;
    `pass.enable` et `pass.disable` (argument `pass`) ; `resource.list` (sorte, description, vie,
    place, alias) ; `resource.get` (argument `resource` ; ses usages) ; `memory.get` (`output?` :
    sans lui, chaque appareil, ses tas par classe, son pic, sa génération, et chaque sortie ; ses
    ressources par plage) ; `timing.read` (`images?` ; **le temps processeur des trois nœuds par
    image**, mesuré par nœud au chronomètre de son fil, gardé dans un anneau fait avec la forme,
    sans allocation à l'image, rendu dans la fenêtre de `render_graph.stats.history_ms`) ;
    `stats.read` (chaque compte nommé, ceux des compilations avec eux) ; `policy.list` (`device?` ;
    chaque ligne en champs : sorte, choix, décision, gain mesuré) ; `policy.set` (`key?`, refusé sur
    `cuts` et `arena`, qui n'ont qu'une ligne). Un essai par commande sur le backend de référence
    (`commands_tests.rs`). **Le nombre d'images de l'anneau** est un réglage déclaré,
    `render_graph.stats.history_images` (256), et non la durée divisée par la période de la sortie la
    plus rapide (§9) : le graphe ne lit aucune période de sortie ; `history_ms` borne ce que rend la
    lecture. **La promesse du §3.15 et du §9 n'est pas retirée** (décision de l'agent qui conduit,
    DEC-264) : la taille de l'anneau égale à `history_ms` divisé par la période de la sortie la plus
    rapide, relue quand elle change, est **reportée au lot `graphe-sortie`**, qui branche les sorties
    et lira leur période dès que `present` la donne ; d'ici là, `history_images` est un **plancher
    provisoire**. **Ce que le moteur renvoie ne nomme ni lot ni demande du plan** : les chemins
    bloqués de `status`, `card_why` et les descriptions des champs disent ce qui manque en mots
    d'utilisation, en anglais. Le résumé du plan de `memory.trim` dit ce qu'il fait : le réservoir
    d'un appareil tenu au-delà de ce que ses formes demandent est lâché, refait à leur taille au point
    de service suivant, ses sorties liées de nouveau ; les réservoirs d'une sortie par image en vol
    n'y sont pas. Il prend effet au **rechargement du module** (le plus simple : l'anneau est fait avec
    l'image de chaque forme, jamais sur le chemin d'une image). `status` dit aussi la phrase d'un refus
    (`failed_message`) ; `graph.get` avec `passes` donne les usages de chaque passe ; `pass.get` ne
    donne pas d'empreinte pour une passe qui n'en a pas à elle (`Stamp::ALWAYS`) ; `resource.get` écrit
    ses usages comme `pass.get` (`passe:disposition`, puis `:kept`). **Reporté par écrit, avec le lot qui le porte** : les temps de la carte par passe
    (`pass.get`, `timing.read`) — `gpu-L7`, la relecture des horodatages ; la date d'une mesure de la
    table (`policy.list`) — `graphe-politiques`, qui écrit les mesures ; « la compilation en cours »
    (`status`) — `graphe-compilation-de-fond`, une compilation n'étant jamais en cours hors du point de
    service aujourd'hui ; la file et la chaîne (`pass.list`) disent `main` et rien tant que
    `graphe-politiques` et `graphe-tuiles` ne sont pas là. **Les mots des événements** restent les six
    mots que la couche des événements émet (`TopicEmitter::emit`) : leur donner des noms change le
    format des événements de tous les modules, non quelques lignes — reporté au lot
    **`commandes-evenements-nommes`**, par un amendement de `commandes.md` (un événement porte des
    champs nommés ; demande inscrite au §13.6). Un tampon de l'anneau d'envoi demandé par `buffer` pour
    une copie est refusé et compté, comme un jeton refusé.

### Amendement 2 — la retenue de chargement du module et ses dépôts de formes (note jumelle de `core.md` amendement 90, point 5 (a)) (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`)** : il ajoute un comportement du module et ne retire rien ; écrit par l'architecte sur la branche `design/amendements-shaders`, partie de `develop` à `41401e338`, sur la décision de l'agent qui conduit du 2026-12-14, **repris deux fois le même jour**, après la première lecture de conformité (G11, G12, M11, M15) puis après la seconde (M9, et G-N1 de `core.md` 90 : son `done` réveille `shader`) ; **numéro** : 2, vérifié libre le 2026-12-14 sur `develop` (aucun amendement), sur toutes les branches locales et distantes (l'amendement 1 est sur `lot/graphe-L1`, validé, non fusionné : l'agent qui conduit range 1 puis 2 à la fusion) et dans les fichiers des seize arbres de `git worktree list` ; **aucune promesse retirée (DEC-264)** : S1 reste tenue telle que le §3.6 l'écrit, la forme compilée tient la liste de ses pipelines et une recompilation n'en crée aucun ; aucun réglage, aucune commande, aucun code d'erreur, aucune dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

1. **Pourquoi.** Le §3.6 dit que la liste des pipelines d'une forme compilée est « donnée à `shaders-et-pipelines.md` au chargement ». Comme la façade ne dépend d'aucun module et que `shader` ne dépend pas de ce module (`shaders-et-pipelines.md` §3.7), la remise passe par la **fenêtre de chargement** et le **dépôt** du contrat des modules (`core.md` amendement 90, points 2 et 3). Cet amendement dit ce que fait ce module ; rien de la compilation, des formes ni de la liste ne change.
2. **Les déclarations.** Le module déclare qu'il dépose dans `render.shape_pipelines` (`Declarations::loading_depot_posts`) et prend **une retenue de chargement** à son installation (`ModuleOpener::loading_hold`). Sans module `shader` présent, le dépôt n'a pas de preneur (`LoadingDepot::taken()` faux) : le module ne dépose rien et ne fait rien de plus qu'aujourd'hui (D16).
3. **Ce qu'il dépose.** (a) **Chaque forme compilée qui entre en place ou en variante gardée** (§3.7, §3.9), au point de service où elle est reçue : une valeur `t3dd_gpu::ShapePipelines { device, owner, pipelines }`, où `pipelines` est la liste que la forme tient déjà et `owner` l'identité de cette forme : **les 8 bits de tête sont le préfixe du graphe de rendu** (`OWNER_PREFIX_RENDER_GRAPH`, `Fixed (structure)`), pour que l'espace des propriétaires d'`OwnerKey` (formes, assets, sorties, `shaders-et-pipelines.md` §4) ne se recouvre jamais entre modules ; les 56 bits suivants, la place de la sortie et le numéro de la forme, jamais réemployés pendant la vie du module (repris F5). **Demande de suivi à `shaders-et-pipelines.md`** : chaque autre propriétaire d'`OwnerKey` prend son propre préfixe, et la table des préfixes vit avec `OwnerKey`. (b) **Chaque forme lâchée** — variante évincée au-delà de `render_graph.cache.variants`, sortie retirée, module éteint (§2, « Éteint en marche ») — : `t3dd_gpu::ShapeReleased { device, owner }`. Une variante gardée sans ses objets de la carte (mémoire sous pression, §3.9) n'est pas lâchée : ses pipelines restent demandés. (c) **Pendant et hors d'une fenêtre**, par la même voie : une forme compilée après le chargement trouve ses pipelines déjà prêts (`shaders-et-pipelines.md` §3.8), rien n'est créé. (d) **Dépôt plein** (`module.loading_depot_full`) : la valeur rendue est gardée dans une liste du module et redéposée à son point de service suivant, dans l'ordre ; jamais perdue ; **ce point de service est demandé par le preneur** quand il libère de la place (`core.md` amendement 90, point 3 (c), repris M9) ; essai `full_depot_poster_is_woken_when_room_returns`. Une forme qui part de la place avant que son dépôt soit pris est déposée quand même, puis lâchée : `shader` voit les deux dans l'ordre. (e) **Un preneur tardif ou relancé** (repris G11) : à chaque point de service, le module lit `LoadingDepot::taker_life()` (`core.md` amendement 90, point 3) ; quand le numéro change (`shader` démarré après les formes, rallumé ou relancé), il **redépose toutes ses formes vivantes**, en place et variantes gardées, dans l'ordre de leurs sorties.
4. **Quand il dit « fini ».** À l'ouverture d'une fenêtre `e` (lue par `LoadingWatch::phase()` au point de service), le module note les sorties qui ont une compilation en cours ou une contribution en attente ; il dit `done(e)` quand **chacune a sa forme en place pour la configuration de la fenêtre et qu'elle est déposée** (aucune valeur dans sa liste de redépôt) ; `set_pending` donne le nombre de sorties restantes. Une sortie sans contribution ne retient rien. **Une compilation interrompue ou annulée pendant une fenêtre ouverte** (`Cancelled` ou `Interrupted`, amendement 1 point 11, qui la laisse se reposer à la contribution suivante) **est relancée d'office** au point de service suivant, sans attendre une contribution : sinon la sortie retiendrait la fenêtre pour toujours (repris G12). **Une compilation refusée** (§3.14) compte pour finie : la sortie garde sa forme d'avant, et l'erreur est dite par son code ; la fenêtre ne reste pas ouverte pour elle. La fin de la fenêtre attend ensuite la porte de `shader` (`core.md` amendement 90, point 5 (b)) ; **son `done(e)` réveille `shader`**, preneur de son dépôt (`core.md` amendement 90, point 2 (e), repris G-N1).
5. **Coût.** Par forme compilée, une boîte et une copie de sa liste de pipelines, au point de service, hors de l'image ; par ouverture de fenêtre, une lecture par sortie ; dans l'image, rien. Essais (lot `porte-chargement-modules`) : `compiled_shape_is_posted_with_its_pipelines`, `dropped_variant_is_posted_released`, `full_depot_reposts_in_order`, `hold_done_once_every_output_has_its_shape`, `refused_compilation_does_not_hold_the_window`, `interrupted_compilation_is_restarted_during_a_window` (une compilation annulée par l'essai pendant une fenêtre ouverte, aucune contribution de plus : la fenêtre se ferme quand même ; faute posée : la relance retirée, la fenêtre reste ouverte jusqu'à l'échéance de l'essai), `late_taker_receives_every_live_shape`, `restarted_taker_receives_them_again`, `no_taker_posts_nothing`.
6. **Le lot.** Écrit par **`porte-chargement-modules`** (`core.md` amendement 90, point 6 (b)) : fichier neuf `crates/t3dd_render_graph/src/loading.rs` et ses essais ; par exception, dite au départ, la ligne de déclaration et de retenue dans `src/module.rs` et les deux appels (forme reçue, forme lâchée) dans `src/graphs.rs`. Ces deux fichiers passent au lot `graphe-compilation-de-fond` après `graphe-L1` (amendement 1, point 11 (4)) : **`porte-chargement-modules` part après la fusion de `graphe-L1` et de `graphe-compilation-de-fond`**.
7. **Défauts.** **D6** : `mark_loading_done` n'arrive qu'après que les formes du chargement sont déposées et leurs pipelines prêts. **D13** : l'image continue pendant la fenêtre, la compilation reste en fond. **D16** : sans preneur ou sans changement, rien n'est déposé ni lu. **D4** : rien n'est alloué dans l'image. Les autres : sans objet pour cette note ; le §7 tient. **État de l'art (DEC-313)** : sans objet propre ; la méthode (suivi d'achèvement avant transition, sans minuterie) est sourcée dans `core.md` amendement 90.
8. **L'accusé d'un remplacement de pipeline** (pour `gpu.md` amendement 67 ligne 4, repris M11). Le module prend `GpuDevice::register_reads_reader()` à son installation ; au sujet `gpu.pipeline.replaced` avec `reads_differ: true`, il recompile les formes qui déclarent ce pipeline (une contribution de forme, §3.7), relit ses lectures, et rend `ReadsReader::acknowledge(id, generation)` quand la forme neuve est en place, ou `ReadsReader::refuse(id, generation)` si sa validation (§3.14) la refuse ; la bascule de `gpu` n'a lieu qu'après l'accusé. Écrit par **`graphe-accord-pipelines`** (point 9). Essais `replaced_reads_are_acknowledged_after_recompile`, `refused_reads_are_reported_to_gpu`.
9. **Ligne de suivi pour le §13.6 de ce design : l'amendement en deux points que `shaders-et-pipelines.md` §13.6 demande pour le lot `graphe-accord-pipelines`** (repris M15) : (2) le refus des cibles qui ne s'accordent pas (`render_graph.target_mismatch`, sauf cibles flexibles sous Metal 4, lues par `pipeline_targets`), (3) les replis déclarés d'eux-mêmes (lus par `pipeline_fallbacks` et mis dans la liste de la forme), avec ses fichiers (`src/compile/pipeline_accord.rs`, `tests/pipeline_accord.rs`) et ses essais, tels que `shaders-et-pipelines.md` §13.6 les écrit ; plus l'accusé du point 8. **Il s'écrit en amendement de ce design avant le départ de `graphe-accord-pipelines`**, qui attend `graphe-L1` et `gpu-L6` et n'est pas sur le chemin de la première image ; d'ici là, le §13.6 de `shaders-et-pipelines.md` en tient le contenu.

### Amendement 3 — la compilation en travail de fond, telle que le lot `graphe-compilation-de-fond` la code (validé par l'agent qui conduit le 2026-12-15 (DEC-233), après une lecture de conformité, sa reprise et la relecture de la porte par l'agent qui conduit, `3c87193b8`)

**Brouillon, à valider par l'agent qui conduit (DEC-233).** Écrit le 2026-12-15 par l'architecte sur
la branche `design/render-graph-compilation-de-fond`, partie de `develop` à `705162e00`, sur la
consigne de l'agent qui conduit, après la lecture de conformité du point 11 de l'amendement 1 (écarts
G1, M1 à M8). **Il reprend** le point 11 de l'amendement 1 (validé), sa ligne
`graphe-compilation-de-fond` du §14 et la part du point 54 qui lui est renvoyée (« la compilation en
cours » de `render_graph.status`), pour que ce lot se code tel quel. **Numéro** : 3, vérifié libre le
2026-12-15 par `git log --all -S "Amendement 3" -- docs/design/render-graph.md` (aucun commit) et dans
les fichiers de `docs/design/render-graph.md` des onze arbres de `git worktree list` (deux
amendements au plus). **Note jumelle** : `core.md` amendement 100 (brouillon, même branche), pour deux
ajouts à `t3dd_module` (l'annulation d'un travail qui n'a pas commencé ; la lecture d'un ticket).
**Aucune promesse retirée (DEC-264)** : la compilation hors de l'image et hors du lot de service (§3.7,
amendement 1 point 11 (3)), l'annulation par ticket à une contribution nouvelle, la forme gardée sur
`Cancelled` et `Interrupted`, les deux priorités de l'inventaire (amendement 1 point 11 (2)), « la
compilation en cours » de `render_graph.status` (§9) sont tenues, et précisées ; les seuls mots retirés
sont ceux d'un mécanisme, « le compilateur prêté », qui n'a plus d'objet (point 2), et la sortie de la
tâche, qui ne compile plus le graphe de l'ordonnanceur (point 2) : ce que la personne obtient ne change
pas. **Précision d'un mécanisme** (décision de l'agent qui conduit, DEC-090 ; ce n'est pas un retrait
de promesse) : l'amendement 1 point 11 (3) disait « une contribution nouvelle pendant une compilation
annule l'ancienne par son ticket » ; désormais l'annulation est **toujours demandée par le ticket**,
mais elle ne prend effet que sur un travail dont aucun pas n'a tourné (`core.md` amendement 100 point 1),
et un travail dont le pas a commencé va au bout, sa forme mise en place (point 4 (c)). Raisons : un pas
indivisible déjà commencé ne pouvait de toute façon pas s'arrêter (`core.md` amendement 86 point 6 (c) :
« un pas indivisible déjà lancé finit son calcul ») ; et ce que la personne obtient s'améliore : la forme
avance pendant un glissé au lieu d'être jetée à chaque demande (point 4 (c), alternative (A)). **Un réglage neuf** (`render_graph.compile.retry_after_ms`, point 9) ; aucune commande, aucun code
d'erreur, aucun événement, aucune dépendance neufs ; aucun `unsafe`. Le statut et le bloc « Validation »
ne changent pas.

**Ce que la personne verra.** Rien, et c'est le but : quand une fenêtre grandit au-delà de sa marge,
qu'une vue s'ouvre ou qu'un niveau de rendu change, le plan du rendu se refait à côté ; les images
continuent avec l'ancien plan, puis prennent le nouveau ; le point de service de la piste principale ne
s'allonge plus du temps de la compilation. `render_graph.status` dit, par sortie, la compilation en
cours, sa priorité, son âge et son ticket.

**Ce que l'amendement fait mieux.** (a) **Contre le moteur étudié** (la spec, RDG-F1) : son graphe se
reconstruit et se compile à chaque image, sur le fil qui le soumet ; ici, une compilation par
changement de forme, hors de l'image **et** hors du lot de service, et jamais deux pour une même sortie
en même temps. (b) **C-10** : le pas de la piste principale ne porte plus la compilation (jusqu'à 1 ms
pour 300 passes et 1 000 ressources, le seuil du §3.7) ; **C-6** : le glissé d'une fenêtre ne coûte plus
une compilation par point de service. **C-11** : sans objet direct (même image) ; un graphe plus riche
se paie hors du temps de l'image. (c) **Mesure** : `bench/graphe-rendu`, scénario « recompilation »
(lot `graphe-banc`) : la durée du lot de service pendant un changement de forme au p99, avant (code de
`graphe-L1`) et après ce lot, seuil de `core.md` amendement 86 point 12 bis (le lot de service tient sa
part du pas) ; `bench/pacing`, scénario « recompilation en fond » (C-6, §12). Mesuré sur la machine de
mesure du moment ; ailleurs, conçu sans être mesuré (DEC-148).

**État de l'art (DEC-313)**, vérifié sur internet le 2026-12-15 : comment recompiler en fond sans
affamer la forme ni bloquer l'image.

| Moteur ou outil | Ce qu'il fait | Ce qu'on retient ou dépasse |
|-----------------|---------------|-----------------------------|
| Unity, Core RP 17, « compilation caching » du graphe de rendu (https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/whats-new-17.html ; `RenderGraphGlobalSettings.enableCompilationCaching`, https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.3/api/UnityEngine.Rendering.RenderGraphGlobalSettings.html, lus le 2026-12-15) | « to prevent Unity compiling the render graph each frame, there's now a caching system so Unity only compiles when the rendering is different from the previous frame » ; la compilation reste sur le fil qui prépare l'image | **retenu** : ne compiler qu'au changement (la clé de forme, §3.7) ; **dépassé** : la compilation quitte le fil de l'image et le lot de service ; la forme en place sert pendant ce temps |
| Bevy 0.20.1, `PipelineCache::process_queue` (https://docs.rs/bevy/latest/bevy/render/render_resource/struct.PipelineCache.html, lu le 2026-12-15) | « process the pipeline queue and create all pending pipelines if possible », appelé à chaque pas de rendu | **dépassé** : aucune file relue à chaque image ; la fin d'un travail réveille le point de service (`core.md` amendement 86, D16) |
| Java 21, `Future.cancel(boolean)` (https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/util/concurrent/Future.html, lu le 2026-12-15) | « if this task has not started when cancel is called, this task should never run » ; avec `false`, « in-progress tasks are allowed to complete », **mais le résultat est perdu** : `isCancelled()` rend vrai et `get()` lève `CancellationException` « if the computation was cancelled » | **retenu** : seulement « ce qui n'a pas commencé ne tourne jamais » (l'annulation d'un travail au repos, point 4 (c)) ; **dépassé** : jeter le résultat d'un calcul commencé, puis en relancer un autre, affame la forme quand les demandes viennent plus vite qu'un calcul ; ici un travail dont un pas a tourné n'est pas annulé, va au bout, et sa forme est employée |
| Kotlin, kotlinx.coroutines, `Flow.conflate()` (https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines.flow/conflate.html, lu le 2026-12-15) | « emitter is never suspended due to a slow collector, but collector always gets the most recent value emitted » : un seul traitement à la fois, mené au bout, puis la valeur la plus récente ; dans l'exemple de la page, un collecteur dix fois plus lent que l'émetteur traite 1, 10, 20, 30 | **retenu, c'est l'appui de la non-famine** : un seul travail à la fois par sortie, la dernière demande gardée, le travail en cours mené au bout et son résultat employé (point 4 (c)) ; **dépassé** : aucune file ni coroutine de plus, la demande se relit de l'état de la sortie |
| Kotlin, kotlinx.coroutines, `Flow.collectLatest` (https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines.flow/collect-latest.html, lu le 2026-12-15) | « when the original flow emits a new value then the action block for the previous value is cancelled » : dans l'exemple de la page, « 1 collected » n'est jamais écrit | **dépassé** : c'est la famine que la règle évite (alternative (A)) ; on n'annule qu'un travail dont aucun pas n'a tourné |
| tokio 1.54.2, canal `watch` (https://docs.rs/tokio/latest/tokio/sync/watch/index.html, lu le 2026-12-15) | « a multi-producer, multi-consumer channel that only retains the last sent value » | **retenu** : la dernière demande seule est gardée, les demandes intermédiaires se fondent ; **dépassé** : la demande n'est pas une valeur copiée ; elle se relit de l'état de la sortie au moment de la pose (point 4 (b)), sans canal ni allocation |
| tokio-util 0.7.20, `CancellationToken` (https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html, lu le 2026-12-15) | une annulation coopérative : la tâche lit le jeton | **retenu** : le travail lit `is_cancelled` en tête de son pas (point 3) ; un pas commencé n'est pas coupé (indivisible) |

Rien de cette table n'est propre à une plateforme : la règle tient sur toute machine, à toute largeur
de l'ordonnanceur (DEC-148) ; le cas d'une machine sans worker de service est au point 7 (d).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les passages amendés, cités** (M8 ; aucun n'est retiré, chacun se lit désormais comme suit). (a) **§3.7** : « sinon : **une tâche de compilation** part en bande `Deferred` (`Scheduler::spawn_boxed`, hors image : `ordonnanceur.md` §3.5) ; elle alloue librement, elle ne touche ni le monde ni la carte ; sa sortie est une **forme compilée** (`CompiledRenderGraph`) et le `GraphSpec` de l'ordonnanceur, compilé par le compilateur que le tableau des sorties prête (`OutputBoard::graph_compiler`) » se lit : **un travail de fond du module** (`ModuleOpener::spawn_background`, `core.md` amendement 86 ; non `spawn_boxed`, que l'amendement 86 point 16 garde à la façade et à l'hôte) part à la priorité du point 5 (`Interactive` : les workers attendus d'abord, puis l'étagère des pas indivisibles ; `Normal` : l'étagère des pas indivisibles de la bande `Deferred`, `core.md` amendement 88 point 1) ; il alloue librement, il ne touche ni le monde ni la carte ; **sa sortie est la forme compilée seule** (étapes 1 à 11 du §3.8) ; le graphe de l'ordonnanceur (étape 12) est compilé au point de service, à la reprise (point 2). La suite du §3.7, « Au point de service où la tâche a fini, le module : 1. crée les objets de la carte […] 4. garde l'ancienne forme comme variante », est tenue telle quelle, à `background_done`. (b) **§5**, ligne « compilation » : « une tâche en boîte, bande `Deferred` \| hors image, en fond \| aucune : elle reçoit une copie des déclarations et rend une forme » se lit : un travail de fond du module, aux priorités du point 5 \| hors image, hors du lot de service, en fond \| aucune : il reçoit ce que dit le point 3 et rend une forme ; la ligne suivante, « création des objets de la carte de la forme, liaison du graphe \| point de service », gagne le graphe de l'ordonnanceur (étape 12) et se fait à `background_done`. (c) **§3.4**, ligne « Cœurs du processeur », colonne « Très petite machine » : « la compilation tourne en bande `Deferred` entre deux images » se lit : sans worker de service, la compilation est prise par le participant attaché (le fil du conducteur) **hors de toute exécution ouverte** seulement (`core.md` amendement 88 point 1) ; le point 7 (d) dit ce qu'il en coûte. (d) **L'amendement 1, point 11 (3)** : « la compilation posée par `spawn_background`, avec une copie des déclarations et le compilateur prêté ; une contribution nouvelle pendant une compilation annule l'ancienne par son ticket, et `Cancelled(work)` rend le compilateur prêté ; `background_done` fait les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` laissent la forme en place, la compilation se reposant à la contribution ou au réglage suivant (D16) » se lit par les points 2 à 6 ci-dessous. (e) **Sa ligne du §14** (le lot `graphe-compilation-de-fond` : « `spawn_background` avec la copie des déclarations et le compilateur prêté, aux priorités `Interactive` et `Normal` de l'inventaire ; l'annulation par ticket à une contribution nouvelle ; `Cancelled(work)` qui rend le compilateur ; `background_done` qui fait les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` qui laissent la forme ») est remplacée au §14 par la ligne que dit le point 11, marquée. (f) **Le point 54** : « « la compilation en cours » (`status`) — `graphe-compilation-de-fond` » se ferme par le point 8. | §3.4, §3.7, §5, §14 ; amendement 1 points 11 et 54 |
| 2 | **Ce qui tourne où** (M1). **Dans le travail** : `compile(&sets, &input, footprints)` (`crates/t3dd_render_graph/src/compile/mod.rs`), soit les étapes 1 à 11 du §3.8 (rassembler, dépendances, élimination, groupes de saut, files, ordre, chaînes, vies, placement, coupures, plan d'enregistrement), et rien d'autre : une fonction pure de ce qu'elle reçoit. **À `background_done`** (`RunningModule::background_done`, au nœud S3, avant `serve`) : ce que fait aujourd'hui `RenderGraphs::make` après `compile` (`crates/t3dd_render_graph/src/graphs.rs`) — les tas du réservoir grandis s'il le faut, les objets neutres, les objets de la carte de la forme et sa liaison (`build`, `bind`, les premières dispositions de ses historiques soumises en fond), la case des bandes (`ImageTapesSlot`), l'image (`image_of`), **l'étape 12** (`image_graph`, `crates/t3dd_render_graph/src/nodes.rs`, compilé par le `GraphCompiler` que `ctx.output` prête à cet instant), puis **le dépôt** : le graphe prêt (`ready`), que son propriétaire prend (`take_ready_graph`) et remplace en place (§3.7, points 3 et 4), les objets de la forme remplacée gardés jusqu'à cette prise. **Pourquoi là** : les objets de la carte se créent au point de service (`gpu.md` §3.8, et `make` le fait déjà là) ; l'étape 12 lit l'image, qui tient ces objets. **« Le compilateur prêté » n'a plus d'objet** : `GraphCompiler` est `Copy` (`crates/t3dd_tasks/src/graph/api.rs`) et ne sert qu'à l'étape 12 ; le travail n'en tient aucun, n'emprunte rien au module, et `Cancelled(work)` ne rend rien que le module doive garder (point 4 (d)) ; sa lecture dans `core.md` est l'amendement 100 point 4. **Sans tableau des sorties à la reprise** (`ctx.output` absent, un hôte sans image) : rien n'est fait de la forme, qui est lâchée ; la demande reste en attente et se repose au premier `serve` qui a son compilateur (aujourd'hui, `serve` ne fait rien sans lui). | §3.7, §3.8 ; `graphs.rs`, `module.rs` |
| 3 | **Ce que reçoit le travail** (M2), et rien d'autre (`core.md` amendement 86 point 3). Esquisse (`crates/t3dd_render_graph/src/compile_work.rs`, neuf) : `pub struct CompileWork { output: RenderOutputId, sets: Vec<PassSet>, input: CompileInput, footprints: Arc<dyn FootprintSource + Send + Sync>, words: [u64; SHAPE_WORDS], capacity: [u32; t3dd_gpu::EXTENT_AXES], cuts: CutsMode, scope: ArenaScope, priority: JobPriority, clock: MonotonicClock, form: Option<Result<CompiledRenderGraph, RenderGraphError>>, took_ns: u64 }` (champs privés), qui réalise `BackgroundWork`. **Une fonction interne `fn run(&mut self, cancelled: bool)`** fait le travail : annulé, rien n'est compilé ; sinon elle compile, range le résultat et sa durée (`took_ns`, pour les compteurs du §3.15, lue sur `clock`, la copie de l'horloge du moteur que le module lui donne à la pose : `MonotonicClock` est `Copy`, `crates/t3dd_base/src/time.rs`) ; `step` appelle `self.run(ctx.is_cancelled())` **en tête**, puis rend `Done` ; le faux poseur des essais appelle `run` de même ; `name` rend `"render_graph.compile"`. (a) **La copie des déclarations** : `output.sets.clone()`, un `Vec<PassSet>` dont le code des passes est en `Arc<dyn PassRecord>` (amendement 1 point 2 : une copie compte les références, ne copie aucun code) ; la forme en place garde le sien jusqu'à l'échange. (b) **`CompileInput`** (`Copy`), lu **au point de service, avant la pose**, comme `make` le lit aujourd'hui (l'appareil entré, son profil, ses régions de l'anneau d'envoi, les réglages, la capacité, les coupures et la portée résolues) ; un appareil fini refuse avant toute pose (`render_graph.device_ended`, la forme gardée, comme aujourd'hui). (c) **La source des empreintes** : `RenderGraphs` la tient en `Arc<dyn FootprintSource + Send + Sync>` (aujourd'hui `Option<Box<…>>`, `None` remplacé par la source `NoFootprints` du module, en `Arc`), **une valeur figée** : elle rend toujours la même empreinte pour la même forme de ressource, ne tient aucun état de marche, et sert à plusieurs sorties en vol à la fois par un clone de l'`Arc` (une incrémentation atomique par pose) ; quand G6 viendra (`gpu.md`), la lecture de l'appareil se donne ainsi. (d) **Les mots de la forme** (`words`), sa capacité, ses coupures et sa portée : ceux de la demande posée, pour la reprise. **`Sync`** (amendement 86 point 7 (c)) : chaque champ l'est (`PassSet`, `CompileInput`, `CompiledRenderGraph`, un `Arc` de `Send + Sync`) ; le compilateur le vérifie. **Coût de la pose** : la copie des déclarations, en O(passes + usages + ressources), deux boîtes (`core.md` amendement 86 point 10), le clone de l'`Arc` : au point de service, quelques fois par session, sous le coût de la compilation qu'elle évite au lot de service. | §3.7, §4 ; `compile_work.rs` |
| 4 | **Au plus une compilation en vol par sortie ; la dernière demande gardée** (M4). (a) **L'état d'une sortie** (`Output`, `graphs.rs`) gagne `in_flight: Option<InFlight>` (`InFlight { ticket: BackgroundTicket, words: [u64; SHAPE_WORDS], priority: JobPriority, posted_ns: u64, cancel_tried: bool, cancel_asked: bool }`) et `waiting: Option<Waiting>` (`Waiting { priority: JobPriority, since_ns: u64, retry_at_ns: Option<u64>, refused: Option<ErrorCode> }`). (b) **Une demande** : au point de service, les mots de forme calculés (comme aujourd'hui) diffèrent de ceux de la forme en place et de ceux du travail en vol. **La demande ne copie rien** : quand la pose viendra, elle relira l'état de la sortie à cet instant ; la dernière demande est donc toujours celle qui part, les intermédiaires fondues (le canal `watch` de l'état de l'art, sans canal). (c) **Une demande pendant une compilation en vol** : `waiting` est levé (sa priorité la plus haute des deux, point 5), et, **une seule fois par travail en vol** (`cancel_tried`), le module appelle `cancel_background_idle(ticket)` (`core.md` amendement 100 point 1) : vrai, aucun pas n'avait commencé et aucun ne commencera, `cancel_asked` est levé ; faux, un pas a commencé, et le travail **va jusqu'au bout**. **Pas de famine** : une compilation commencée n'est jamais annulée par le module, elle aboutit et sa forme est mise en place ; la demande suivante part à sa fin. Une suite de demandes plus rapide qu'une compilation (un glissé de fenêtre sur un grand graphe) donne donc une forme par durée de compilation, jamais aucune. Aucune fenêtre : l'annulation au repos et le premier pas se départagent par une seule comparaison-échange sur la porte de la case (`core.md` amendement 100 point 1) ; l'un des deux gagne, jamais les deux. L'appui de cette règle est `Flow.conflate()` de la table d'état de l'art (un traitement à la fois, mené au bout, puis la valeur la plus récente). (d) **La fin, au nœud S3** (`background_done`, avant `serve`) ; le module retrouve la sortie par le ticket (`in_flight.ticket == done.ticket` ; un ticket inconnu, d'une sortie fermée entre-temps : la fin est lâchée). **`Finished(work)`** : le travail reprend son type (`downcast::<CompileWork>`) ; une forme : les étapes du point 2 (refusée par la carte ou l'ordonnanceur à cet instant : la forme d'avant reste, le refus dit comme aujourd'hui) ; un refus de la compilation (§3.14) : la forme gardée, `failed` posé, `render_graph.compile_failed` dit, comme aujourd'hui ; puis `in_flight` vidé. **Si une contribution est venue pendant le vol avec les mêmes déclarations** (le même mot de contenu, un code de passes neuf), la forme qui arrive prend le code des contributions présentes (`CompiledRenderGraph::with_records`, comme `take_code`) avant son image : le code d'avant la pose n'entre jamais en place. **`Cancelled(work)`** : si le module l'a demandé (`cancel_asked`), rien n'est mis en place et la boîte est lâchée sur le lot de service ; si la commande `module.background.cancel` l'a fait (`cancel_asked` faux : une personne ou une IA a voulu l'arrêter), la sortie est traitée comme pour `Interrupted`. **Un résultat trouvé dans un travail annulé n'est jamais employé** (`core.md` amendement 86 point 2, « et seulement cela »). **`Interrupted`** (une panique dans la compilation, écrite au journal par l'ordonnanceur ; l'ordonnanceur qui s'arrête) : la forme gardée ; **seuls les mots du travail interrompu sont bloqués**, comme `tried` bloque aujourd'hui ceux d'une forme refusée : ils sont notés dans `tried`, avec la marque **interrompue**. Ces mots-là ne se reposent qu'à une contribution déposée — **même de déclarations égales**, comme le fait déjà une contribution redéposée après un refus (`retried`) — ; jamais d'eux-mêmes (D16 : une compilation qui panique ne boucle pas). **Toute demande de mots différents repart** normalement : une étendue au-delà de la capacité, une sortie neuve, une capacité rendue, un réglage de forme, une contribution changée. `waiting` est **gardé s'il porte d'autres mots** que ceux du travail interrompu (une demande venue pendant le vol), et la pose suivante le prend ; il n'est vidé que s'il porte les mêmes. **Exception écrite** : pendant une fenêtre de chargement ouverte, la relance d'office de l'amendement 2 point 4, codée par `porte-chargement-modules`. (e) **La pose suivante** : dans le même passage du nœud S3, le `serve` qui suit la reprise (`core.md` amendement 88 point 8 : une fin remise appelle `serve`) recalcule les mots et pose la dernière demande s'ils diffèrent de la forme en place. (f) **Une sortie fermée** (`close_output`, signature inchangée) note le ticket de son travail en vol dans une petite liste du module, que le `serve` suivant vide par `cancel_background_idle` ; sa fin, quelle qu'elle soit, est lâchée à son arrivée. (g) **Une génération neuve du réservoir seule** (les mots de forme égaux à ceux de la forme en place ; un autre a fait grandir le réservoir de l'appareil, ou `memory.trim`) **ne recompile rien** : la forme en place est refaite sur les tas neufs au point de service (les étapes 1 à 4 du §3.7 sur la forme en place, comme la prise du code), sans travail ; aujourd'hui `make` la recompile (`tried` compare aussi la génération) : une compilation de moins par sortie à chaque croissance du réservoir. **Les déclencheurs d'une demande, nommés** : une **contribution** qui change le contenu des déclarations (dépôt ou retrait) ; un **réglage de forme** changé (`render_graph.order`, `alias.mode`, `cuts.mode`, `arena.scope`, `memory.warn_permille`, `limits.passes`, `limits.resources`, `timing.per_pass`, et ceux des lots suivants qui entrent dans les mots ; une ligne forcée par `render_graph.policy.set`) ; une **étendue au-delà de la capacité** ; une **sortie neuve** (sa première contribution) ; une **capacité rendue** (`render_graph.extent.shrink_after_ms` écoulé). **L'essai de non-famine** : `steady_demands_never_starve_the_form` (point 10). (h) **Le plafond `module.background_per_module`** (16 au défaut, `core.md` amendement 86 point 8) : le module n'a jamais plus d'un travail par sortie ; au-delà de 16 sorties qui compilent à la fois, les suivantes attendent (`waiting`, refus `module.background_busy`, point 6) et partent **par priorité puis par ancienneté** de leur attente (`since_ns`), jamais dans l'ordre des places : une sortie de place haute n'est pas affamée par celles de place basse. Essai `outputs_past_the_cap_take_their_turn_by_priority_then_age`. | §3.7 ; `graphs.rs`, `module.rs` |
| 5 | **La priorité, en faits que le module observe** (M5 ; la règle de l'amendement 1 point 11 (2), traduite). **`Interactive`** (une personne attend la fin ; `core.md` amendement 86 point 4 (b)) : (1) la sortie **n'a pas de forme en place** (une sortie neuve : une fenêtre ou une vue qui s'ouvre attend sa première image) ; (2) **l'étendue rendue ne tient plus dans la capacité** (`fits(rendered, capacity)` faux : une fenêtre ou une vue grandie au-delà de sa marge) ; (3) **le contenu des déclarations a changé** (un niveau de rendu changé, une passe ajoutée par une vue : l'image visible change) ; (4) **un réglage de forme a changé** (`apply_settings` qui change les mots, `render_graph.policy.set`), par une personne, une commande ou un projet chargé. **`Normal`** (personne n'attend ; la forme en place est juste) : (5) **la capacité rendue** après `render_graph.extent.shrink_after_ms` (la mémoire rendue, l'image déjà juste) ; (6) une **variante préparée d'avance** (§3.9 ; lot `graphe-variantes`, qui l'emploiera). **Plusieurs causes fondues** dans une demande : la plus haute (`Interactive` l'emporte). **Une demande reposée** après un refus (point 6) garde sa priorité. Le travail l'emporte avec lui (`CompileWork::priority`) et `render_graph.status` la dit. **Essai** : `compile_priority_follows_what_the_person_sees` (point 10). | §3.7 ; `graphs.rs` |
| 6 | **Une pose refusée** (M3), chaque code avec sa règle. Le travail refusé est lâché par l'hôte (`core.md` amendement 86, « A work refused is dropped, caught ») ; le module n'y perd rien : il a gardé ses déclarations et repose une copie. **La forme en place reste toujours.** (a) **`module.background_busy`** (le plafond) : `waiting` gardé avec son code ; la demande se repose au `serve` suivant, **sans boucle**. **Si le module tient au moins un travail en vol de sa vie** (une autre sortie qui compile), **aucune échéance** : la fin de ce travail sera remise au module, et une fin remise appelle `serve` (`core.md` amendement 86 point 5 (c), amendement 88 point 8) ; aucune pose n'est tentée entre deux fins (D16). **S'il n'en tient aucun**, les cases sont prises par les travaux d'une vie finie (un rechargement du module pendant un vol : amendement 86 point 6 (c), « une vie nouvelle peut trouver moins de cases, le temps d'un pas ») ; leurs fins demandent bien le passage du module, mais **n'appellent pas `serve`** (amendement 88 point 8 : « un passage venu pour une fin d'une autre vie, lâchée sans un mot, n'appelle pas `serve` ») : le module arme alors l'échéance du (b), une pose au plus par échéance, le temps qu'un pas d'une vie finie s'achève. (b) **`task.job_table_full`** (la réserve commune `task.job_slots` du processus, pleine) : `waiting` gardé, et **une échéance** à `render_graph.compile.retry_after_ms` (point 9), portée par `next_due` et `service_due` (le chemin des échéances du module) ; une pose au plus par échéance, tant que le refus dure ; aucune fin du module n'annoncerait qu'une place s'est libérée dans la réserve, d'où l'échéance ; une pose refusée coûte deux boîtes faites et lâchées, au point de service, jamais pendant une image. (c) **`task.stopping`** (l'ordonnanceur s'arrête ; `ordonnanceur.md` amendement 75 : après l'arrêt, toute pose est refusée) et **`task.owner_revoked`** (la vie du module finit) : **rien ne se repose**, `waiting` vidé, la forme gardée ; reposer ne ferait que boucler jusqu'à l'arrêt du module, qui suit. (d) **`task.blocking_without_worker`** ne peut pas venir (`blocking: false`, point 7) ; s'il venait, il suit (c). Chaque refus compte une fois (`refused_to_post`, point 8), **par demande et non par essai** ; le dernier code se lit dans `render_graph.status`. **Essais** : `a_busy_module_posts_again_at_its_next_service`, `cases_held_by_an_ended_life_are_waited_by_the_retry_delay`, `a_full_job_table_posts_again_after_the_retry_delay`, `a_stopping_scheduler_is_never_asked_again` (point 10). | §3.7 ; `graphs.rs` |
| 7 | **Les traits du travail** (M6) : `JobTraits { priority, blocking: false, indivisible: true, preparation: false }`. (a) **`indivisible: true`** : la compilation est un seul calcul, qui ne lit pas `should_yield` ; elle ne tourne donc jamais sur un worker de frame, ni sur le conducteur pendant une exécution ouverte (`ordonnanceur.md` amendements 70 et 71 ; `core.md` amendement 88 point 1) ; son pas n'est pas compté contre le budget d'un pas. (b) **`preparation: false`**, écrit à la main : `JobTraits` n'a pas de `Default`, et le marqueur `JobTraits::preparation` (`ordonnanceur.md` amendement 72 points 4 et 9) désigne les **créations de pipelines** que prennent les fils de préparation ; la compilation d'une forme n'en est pas une : (1) en jeu, ces fils sont à la plus basse priorité du système (`task.preparation.in_play_class`) et une compilation `Interactive` qu'ils prendraient pourrait attendre sans borne, contre la règle des workers attendus ; (2) la borne de mémoire des fils de préparation (amendement 72 point 6) compte les octets d'une création de pipeline, pas ceux d'une compilation ; (3) une compilation dure au plus de l'ordre de la milliseconde (§3.7), une création de 1 à plus de 100 ms : les mêler ne gagne rien. **L'ordre des lots** : le lot `taches-pret-de-preparation` (en cours) ajoute ce champ à toutes les constructions qui existent à son départ ; **ce lot passe après sa fusion**, et écrit `preparation: false` dans la seule construction qu'il ajoute. (c) **L'étagère des pas indivisibles est partagée** avec les créations de pipelines (`core.md` amendement 88 point 1 ; `ordonnanceur.md` amendement 72 point 1) : pendant un écran de chargement, une compilation `Normal` peut attendre derrière des créations de pipelines prises par les workers de service ; les fils de préparation, eux, ne prennent que les pas marqués `preparation` et laissent la compilation aux workers de service ; une compilation `Interactive` va d'abord aux workers attendus, tant qu'un vit (`core.md` amendement 86 point 4 (a)), et ne fait pas la queue derrière les pipelines. L'attente se lit à l'âge du travail (`render_graph.status`, point 8, et `module.background.list`) et se mesure par un scénario que le lot `graphe-banc` ajoute à `bench/graphe-rendu`, « recompilation pendant un chargement » (sa ligne du §14 le dit, marquée). (d) **Sans worker de service** (`task.service_workers = 0`) : aucun worker attendu n'existe (`ordonnanceur.md` amendement 42, `core.md` amendement 88 point 1) ; la compilation, quelle que soit sa priorité, va à l'étagère des pas indivisibles, prise par le participant attaché (le fil du conducteur) **seulement quand aucune exécution n'est ouverte** ; un pas commencé dans la fenêtre entre la lecture des exécutions et la prise peut retarder l'image suivante jusqu'à sa fin (au plus le coût d'une compilation, ce que coûte aujourd'hui la compilation au point de service) : **c'est l'écart ouvert de `ordonnanceur.md` amendement 39 point 6, que cet amendement ne tranche pas** ; et un hôte dont les exécutions se chevauchent sans trou ne prend jamais le pas : le module le voit à l'âge qui grandit dans `render_graph.status`, la forme d'avant restant en place. Aucun repli au point de service n'est écrit : il rendrait la compilation au lot de service, ce que l'amendement 86 retire. | §3.4, §3.7 ; `compile_work.rs` |
| 8 | **La surface** (G1 ; le point 54 de l'amendement 1 renvoyait ici « la compilation en cours » de `render_graph.status`). (a) **`render_graph.status`**, par sortie (`OutputStatus`, `crates/t3dd_render_graph/src/commands.rs`), un champ neuf `compilation` (`CompilationStatus`) : `state` (`idle` ; `in_flight` ; `waiting`, une demande sans travail en vol, refusée ou en attente d'échéance) ; `priority` (`interactive`, `normal`, vide au repos) ; `age_ms` (depuis la pose, ou depuis le début de l'attente) ; `ticket_case` et `ticket_sequence` (les nombres que `module.background.list` montre et que `module.background.cancel` prend, lus par `BackgroundTicket::case` et `::sequence`, `core.md` amendement 100 point 2) ; `cancel_asked` ; `waiting` (une demande plus récente attend la fin du travail en vol) et sa priorité ; `retry_in_ms` (l'échéance d'une pose refusée pour la réserve, 0 sinon) ; `refused_code` (le code du dernier refus de pose tant qu'il tient, vide sinon). L'âge se lit sur l'horloge du moteur que tient le module : `RenderGraphState` gagne une copie de son `MonotonicClock` (champ non reflété), que la commande lit. (b) **`render_graph.stats.read`**, par sortie, quatre compteurs neufs depuis son ouverture, à côté de `compiled` et `refused` (`ImageCountsEntry`) : `compilations_posted`, `compilations_cancelled` (annulées par le module ou par la commande), `compilations_interrupted`, `compilations_refused_to_post` (une fois par demande, point 6) ; et la durée de la dernière compilation (`last_compile_us`, de `took_ns`), que le §3.15 promet (« par compilation : la durée »). (c) **Aucune commande neuve** : l'annulation par une personne passe par `module.background.cancel` (le ticket de `status`) ; la liste par `module.background.list`. **Essais** (`crates/t3dd_render_graph/src/commands_tests.rs`) : `status_says_the_compilation_in_flight` (faute posée : le champ rempli de la forme en place, sans le travail en vol ; l'essai pose un travail retenu par le faux poseur et lit `in_flight`, sa priorité, son ticket et un âge qui grandit) ; `stats_read_counts_posted_cancelled_interrupted_and_refused` (faute : un compteur jamais incrémenté). | §3.15, §9 ; `commands.rs`, `commands_tests.rs` |
| 9 | **Le réglage neuf**, déclaré par ce lot (`crates/t3dd_render_graph/src/settings.rs`, ensemble `render_graph`) : **`render_graph.compile.retry_after_ms`** — entier ; défaut **20** ; raisonnement : une place de la réserve des travaux, ou une case tenue par une vie finie (point 6 (a)), se libère à la fin d'un travail ou d'un pas, de l'ordre de la milliseconde à quelques dizaines ; 20 ms laissent au pire une à deux images de 60 Hz de plus avec l'ancienne forme, pour au plus cinquante poses refusées par seconde, chacune de deux boîtes au point de service ; à mesurer si un banc montre la réserve pleine (aucun ne le montre aujourd'hui) ; bornes **1 à 10 000** ; ms ; portée globale ; sources `project, platform, user, session`, `writer = author` ; prise d'effet immédiate (la prochaine échéance) ; aucune valeur par niveau de rendu. Il paraît dans l'éditeur par sa déclaration (la page du rendu porte déjà l'ensemble, `b5098b695`), et sa ligne entre dans `crates/t3dd_editor/tests/fixtures/declared-names.txt` (exception dite au départ, une ligne). | §9 « Réglages » |
| 10 | **Les essais**, chacun nommé par la faute qu'il attrape, vu rouge avant le code, sa faute posée. **Le faux poseur** des essais (dans `compile_work.rs`, un module `#[cfg(test)]` que `graphs_tests.rs` et `commands_tests.rs` partagent, jamais dans une construction livrée) réalise `CompilePoster` (point 11) : il garde les travaux posés, rend des tickets faits par `t3dd_module::test_support::ticket` (`core.md` amendement 100 point 3), dit « commencé » ou non à la demande de l'essai, refuse avec un code donné, et joue un travail sur un autre fil ; une aide `serve_through` (même module) pose, joue et reprend tout ce qui est posé, pour les essais d'avant qui servent et prennent une forme dans le même appel, ceux de `graphs_tests.rs` et le banc d'essai de `commands_tests.rs` (ils gardent leur sens). Dans `crates/t3dd_render_graph/src/graphs_tests.rs` : **`compilation_never_stalls_the_image`**, complet (faute : la compilation faite dans `serve`) : une contribution déposée, `serve` pose un travail et ne fait aucune forme (`compiled == 0`, un travail posé) ; le travail tourne sur un autre fil, retenu au milieu par la source des empreintes (une barrière) ; pendant ce temps, des images partent avec l'ancienne forme, ses objets tenus ; la barrière levée, la fin reprise, le nouveau graphe est prêt ; l'essai vérifie que le fil qui compile n'est pas celui de `serve`. **`at_most_one_compilation_in_flight_per_output`** (faute : une pose par demande ; trois demandes pendant un vol donnent un seul travail posé et une demande en attente). **`a_new_demand_cancels_an_idle_compilation_by_its_ticket`** (faute : l'annulation sans ticket, ou d'un autre ticket ; le travail d'avant n'est pas annulé et sa forme vient en place). **`a_cancelled_compilation_gives_back_its_work_and_keeps_the_form`** (faute : `Cancelled` traité comme `Finished` ; la forme du travail annulé vient en place ; l'essai vérifie aussi que la boîte rendue est lâchée et que la source des empreintes revient à une seule référence). **`a_cancel_by_command_keeps_the_form_until_a_new_demand`** (faute : un travail annulé par la commande reposé aussitôt). **`an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`** (deux fautes posées, chacune vue rouge : une repose d'office à `Interrupted`, et un blocage de toute demande après lui ; dix services sans contribution ne posent rien, une contribution de déclarations égales en pose une ; une étendue au-delà de la capacité venue après l'interruption pose un travail de mots différents ; une demande venue pendant le vol, d'autres mots, part à la fin interrompue). **`steady_demands_never_starve_the_form`** (faute : l'annulation d'un travail commencé ; une demande neuve à chaque service, chaque compilation durant trois services : avec la faute, aucune forme ne vient en place en trente services ; sans elle, au moins sept). **`compile_priority_follows_what_the_person_sees`** (faute : toute demande en `Normal` ; une sortie neuve, une étendue au-delà de la capacité, une contribution changée, un réglage de forme donnent `Interactive` ; la capacité rendue après `shrink_after_ms` donne `Normal` ; deux causes fondues donnent `Interactive`). **`a_busy_module_posts_again_at_its_next_service`** (faute : une échéance armée alors qu'un travail du module est en vol, ou une pose à chaque service ; la demande part au service qui suit une fin, une seule tentative entre-temps) ; **`cases_held_by_an_ended_life_are_waited_by_the_retry_delay`** (faute : aucune échéance quand le module n'a aucun travail en vol ; le faux poseur refuse `module.background_busy` sans fin à venir, et la demande ne repart jamais). **`a_full_job_table_posts_again_after_the_retry_delay`** (faute : aucune échéance ; la demande ne repart jamais sans contribution). **`a_stopping_scheduler_is_never_asked_again`** (faute : une échéance armée pour `task.stopping`). **`outputs_past_the_cap_take_their_turn_by_priority_then_age`** (faute : les poses dans l'ordre des places ; vingt sorties sous un plafond de seize, la plus ancienne attente part d'abord, `Interactive` avant `Normal`). **`a_new_arena_alone_binds_again_without_compiling`** (faute : un travail posé pour une génération neuve du réservoir). **`a_code_deposited_during_the_flight_enters_with_the_form`** (faute : la forme qui arrive avec le code d'avant la pose). Dans `crates/t3dd_render_graph/src/compile_work.rs` (essais en bas du fichier) : **`a_compilation_end_downcasts_to_its_work`** (la conversion de `BackgroundEnd` en fin du graphe que fait `module.rs` ; faute : un autre type accepté) et **`a_cancelled_work_compiles_nothing`** (l'essai appelle `run(true)` ; faute : la lecture de l'annulation retirée de `run` ; le compte des appels de la source des empreintes reste à zéro). Dans `commands_tests.rs` : les deux du point 8. **Gardés verts sans retouche de leur sens** : les essais de `graphs_tests.rs`, `nodes_tests.rs`, `image_tests.rs`, `compile/tests.rs`, `commands_tests.rs`, `image_graph_allocates_nothing_once_warm` ; le modèle `loom` et les essais de `t3dd_module` ; `tools/check.sh`. Sur Metal, ceux qui jouent une image restent en attente de `metal-pont-dessin` et `metal-dessin` (amendement 1 point 51). | §12 |
| 11 | **Les fichiers du lot**, nommés exactement (M7). **`t3dd_render_graph`** : `src/compile_work.rs` (**neuf** : `CompileWork`, sa réalisation de `BackgroundWork`, le trait `CompilePoster` — `pub trait CompilePoster { fn post(&mut self, work: Box<CompileWork>, traits: JobTraits) -> Result<BackgroundTicket, EngineError>; fn cancel_idle(&mut self, ticket: BackgroundTicket) -> bool; }`, un objet de trait, aucun générique public (D14) —, `pub enum CompileEnd { Finished(Box<CompileWork>), Cancelled(Box<CompileWork>), Interrupted }` et la conversion d'une fin `BackgroundEnd` en `CompileEnd`, le faux poseur et `serve_through` sous `#[cfg(test)]`, ses essais) ; `src/graphs.rs` (l'état de vol et d'attente, la demande, la pose, la reprise découpée de `make`, la reliaison sans compilation, l'échéance de `next_due`, la source des empreintes en `Arc`, `serve(&mut self, compiler: &GraphCompiler, now_ns: u64, poster: &mut dyn CompilePoster)` et `compile_ended(&mut self, ticket: BackgroundTicket, end: CompileEnd, compiler: &GraphCompiler, now_ns: u64)`) ; `src/graphs_tests.rs` (les essais du point 10, et ceux d'avant passés par `serve_through`) ; `src/module.rs` (`background_done`, le poseur fait de l'ouvreur, la copie de l'horloge dans `RenderGraphState`, `device_footprints` en `Arc`) ; `src/commands.rs` et `src/commands_tests.rs` (point 8) ; `src/settings.rs` (point 9) ; `src/lib.rs` (la ligne `pub mod compile_work;` et sa réexportation) ; `Cargo.toml` (une ligne de `[dev-dependencies]` : `t3dd_module = { path = "../t3dd_module", features = ["test-support"] }`, pour `test_support::ticket`, comme la crate le fait déjà pour les aides d'essai de `t3dd_base`, `t3dd_gpu` et `t3dd_tasks`). **Documentation d'utilisation** : `docs/help/en/rendering/render-graph.md`, une section « Compiling in the background » (en anglais : quand le module compile, à quelle priorité, ce que disent `render_graph.status` et `stats.read`, l'annulation par `module.background.cancel`, le réglage). **Exceptions dites au départ** : les sept fichiers de `t3dd_module` de `core.md` amendement 100 point 7 ; une ligne de `crates/t3dd_editor/tests/fixtures/declared-names.txt`. **Il part après la fusion** de `taches-pret-de-preparation` (point 7 (b)), de `lot/doublons-45-verrou` et de `lot/doublons-48-conversions` (session des doublons : ils touchent `t3dd_module/src/background.rs`, et le second `t3dd_render_graph/src/commands.rs`), et après la validation de cet amendement et de `core.md` amendement 100 ; `graphe-L1` et `core-travail-de-fond` sont fusionnés. **Passent après lui** : `porte-chargement-modules` (amendement 2 point 6 : `loading.rs` et ses deux lignes dans `module.rs` et `graphs.rs`), et le « après » de la mesure de `graphe-banc`. L'agent qui conduit revérifie les branches ouvertes au départ. **Recherche de la meilleure technique au départ du lot** (DEC-313) : revérifier la table d'état de l'art ci-dessus. | §14 |
| 12 | **Les mentions périmées, mises à jour dans le corps** (M8) : au §13.6, les marques « *(amendement 1, brouillon)* » deviennent « *(amendement 1, validé)* », et la ligne de `core.md` dit l'amendement 87 **validé** (avec l'amendement 1, puis précisé par l'amendement 97) et ajoute l'amendement 100 (brouillon, ce point-ci) ; au §14, les marques des lignes `graphe-L1`, `graphe-banc` et `graphe-sortie` deviennent « amendement 1, validé », et la ligne `graphe-compilation-de-fond` est remplacée (point 11), marquée « amendement 3, brouillon » ; au §12, la note « *(Amendement 1, brouillon, point 53.)* » devient « validé », la ligne `compilation_never_stalls_the_image` passe au lot `graphe-compilation-de-fond`, et les essais du point 10 y entrent, marqués ; au §9, le réglage du point 9 entre dans la table des réglages et dans celle du lot qui déclare chaque réglage, marqué ; au §14, la ligne `graphe-banc` gagne le scénario « recompilation pendant un chargement » (point 7 (c)), marqué ; au point 50 de l'amendement 1, « `core.md` amendement 87 (brouillon) » devient « validé ». Aucun de ces changements ne touche un comportement. | §9, §12, §13.6, §14 ; amendement 1 point 50 |
| 13 | **Le point 50 de l'amendement 1, précisé** (`core.md` amendement 97, validé) : le module `mix` de `t3dd_base` tient aussi **`xorshift(state: &mut u64) -> u64`**, le seul pas de xorshift de 64 bits du moteur (décalages 13, 7, 17), et **`GAMMA`**, public, la seule écriture de la partie fractionnaire du nombre d'or sur 64 bits (`0x9E37_79B9_7F4A_7C15`), l'incrément de SplitMix64 ; toute copie de l'un ou de l'autre dans le graphe de rendu se retire à leur profit. Le graphe n'en écrit aucune aujourd'hui (relevé de l'amendement 97 point 1) ; ce lot n'en ajoute aucune. | amendement 1 point 50 |
| 14 | **Dans l'éditeur** : pas de panneau neuf ; le réglage du point 9 paraît par sa déclaration ; la compilation en cours se lit par `render_graph.status` dans la console, et le panneau des tâches, quand il viendra, la montrera par `module.background.list`. **Notions tirées de Trillion3D ; export web** : sans objet (un mécanisme interne du module ; le moteur web compile son graphe à sa façon, et l'export ne change pas ce qu'une contribution déclare). | — |

**Défauts évités** (les seize, pour ce que l'amendement touche ; le §7 tient pour le reste) :

| # | Évité | Comment | Vérifié par |
|---|:-----:|---------|-------------|
| D1 | oui | aucune donnée de jeu dans le travail ; l'`Arc` de la source des empreintes et ceux du code des passes sont de l'infrastructure du module (amendement 1 point 2) | relecture |
| D2 | oui | la compilation quitte le lot de service pour les workers de service ou attendus, en parallèle des images | `bench/graphe-rendu`, scénario « recompilation » |
| D3 | oui | l'image continue avec la forme en place pendant tout le vol | `compilation_never_stalls_the_image` |
| D4 | oui | aucune allocation dans l'image ; la pose et la reprise allouent au point de service (copie, boîtes), la reprise de l'hôte n'alloue rien (`core.md` amendement 86) | `image_graph_allocates_nothing_once_warm`, inchangé |
| D5 | sans objet | aucune réflexion | — |
| D6 | oui | une recompilation ne compile aucun pipeline (§12, C-3) ; le travail n'est pas marqué `preparation` | `recompiling_the_graph_compiles_no_pipeline` (§12) |
| D7 | sans objet | le rendu reste piloté par la carte tel que la forme le décrit ; l'amendement ne change que l'endroit où la forme se compile, aucun dessin | — |
| D8 | sans objet | les coupures restent celles de la forme | — |
| D9 | sans objet | aucun script : le travail est du Rust compilé, et une contribution déclare du code Rust (`PassRecord`) | — |
| D10 | oui | une sortie fermée ou un module arrêté pendant un vol ne laisse rien : la fin est lâchée, la case rendue par l'hôte | point 4 (f) ; `stopping_cancels_the_works_of_the_life` (`t3dd_module`) |
| D11 | sans objet | le mode Play et son processus enfant ne sont pas touchés ; une panique de la compilation est attrapée par l'ordonnanceur et rend `Interrupted`, sans emporter le module (point 4 (d)) | — |
| D12 | sans objet | ni partition du monde ni réseau : le travail ne lit aucune donnée du monde, seulement les déclarations du rendu | — |
| D13 | oui | aucune entrée-sortie ; une attente de la réserve se règle par une échéance, jamais par une attente | `a_full_job_table_posts_again_after_the_retry_delay` |
| D14 | oui | `CompilePoster` est un objet de trait ; aucun générique public | relecture de l'API |
| D15 | oui | aucune compilation sur un worker de frame ni sur le conducteur pendant une exécution ; un travail commencé n'est jamais attendu ; l'écart sans worker de service est nommé (point 7 (d)) | `compilation_never_stalls_the_image` ; essais de l'ordonnanceur (`an_indivisible_job_never_runs_on_a_frame_worker`) |
| D16 | oui | une compilation par changement de forme ; aucune sur une génération neuve seule ; aucune repose d'elle-même après `Interrupted` ; un refus de pose ne boucle pas ; personne n'interroge le travail | `a_new_arena_alone_binds_again_without_compiling`, `an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`, `a_busy_module_posts_again_at_its_next_service` |

**Techniques** : T-CPU-5 (aucun verrou sur le chemin d'une image ; la fin passe par la file bornée de
l'hôte), T-CPU-4 (les workers de service et attendus suivent la topologie), par les chemins de
`t3dd_tasks` et `t3dd_module` existants ; mesurées par `bench/graphe-rendu` sur la machine de mesure du
moment ; ailleurs, conçues sans être mesurées (DEC-148).

**Alternatives rejetées.** (A) **Annuler à chaque demande, commencé ou non** (la lecture littérale de
l'amendement 1 point 11 (3) ; `Flow.collectLatest` de l'état de l'art) : une suite de demandes plus rapide qu'une compilation n'en laisse aboutir
aucune, la forme ne change jamais pendant un glissé (famine) ; et un résultat d'un travail annulé ne
s'emploie pas (`core.md` amendement 86 point 2). (B) **Ne jamais annuler** : un travail `Normal` en file
derrière des créations de pipelines compilerait une demande périmée, puis la suivante attendrait de
nouveau en file ; et la promesse de l'annulation par ticket serait retirée (DEC-264). (C) **Une pose
par demande** : plusieurs compilations d'une même sortie en vol, l'ordre de leurs fins non promis
(`core.md` amendement 86 point 5 (b)) ; une forme plus ancienne pourrait arriver après une plus
récente. (D) **Partager les déclarations par un `Arc` copié à l'écriture** (`Arc<Vec<PassSet>>`, copie
au dépôt seulement si un travail les tient) : une copie de moins par pose, quelques microsecondes au
plus pour un graphe de quelques centaines de passes, quelques fois par session ; un type de plus à
toutes les écritures des contributions, pour un gain que rien ne mesure ; à reprendre si
`bench/graphe-rendu` montre la copie. (E) **Faire l'étape 12 dans le travail** (le `GraphCompiler`
prêté) : le graphe de l'ordonnanceur lit l'image, faite des objets de la carte, que seul le point de
service crée. (F) **Un indicateur « commencé » partagé par un atomique** entre le travail et le module :
interdit (`core.md` amendement 86 point 7 (b) : ce que le travail rend passe par sa fin seulement) ;
la porte de la case, tenue par l'hôte et non par le module (`core.md` amendement 100 point 1), le remplace. (G) **Un repli au
point de service** quand la réserve est pleine ou qu'il n'y a pas de worker de service : il rendrait
au lot de service la compilation que l'amendement 86 en retire. (H) **Une échéance pour tout
`module.background_busy`** : une pose tentée pour rien quand le module tient un travail en vol, dont la
fin appelle déjà `serve` ; l'échéance est gardée pour le seul cas où les cases sont prises par une vie
finie (point 6 (a)).

**Ce qui n'est pas sûr, et qui se tranche au lot ou à la mesure.** (1) Le défaut de 20 ms de
`render_graph.compile.retry_after_ms` n'est pas mesuré : aucun banc ne remplit la réserve. (2)
L'attente d'une compilation `Normal` derrière des créations de pipelines pendant un chargement se
mesure à `graphe-banc` ; si elle dépasse une image, la règle de priorité se revoit par amendement.
(3) Sans worker de service, l'écart de `ordonnanceur.md` amendement 39 point 6 reste ouvert.

Le statut et le bloc « Validation » ne changent pas.

