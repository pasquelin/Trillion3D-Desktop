# render-graph — amendements 1-2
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
11. **La compilation, sa place aujourd'hui et sa place promise.**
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
    jumelle** : `core.md` amendement 87 (brouillon). Pour les autres designs, une phrase chacun :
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

