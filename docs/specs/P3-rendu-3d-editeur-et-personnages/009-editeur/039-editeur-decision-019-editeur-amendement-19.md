# editeur — amendement 19
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 19 — ce que le pas 1b a fixé : les arguments prêtés, l'enveloppe rendue, les fichiers du chemin d'un appel (2026-12-13)

**Validé par l'agent qui conduit le 2026-12-13 (DEC-233), après trois tours de la relecture complète et deux lectures de conformité.** Écrit par l'implémenteur du pas 1b (branche
`lot/editeur-geste-sans-allocation`, partie de `develop` à `b10dba68e`) ; numéro vérifié libre sur toutes les
branches du dépôt, de nouveau à la conformité du 2026-12-13 : le 18 est sur `lot/doublons-32-aides-de-ligne`,
le 20 sur `develop` (et `lot/core-reglages-projet-lies`), aucune branche ne tient le 19 ; à la reprise de
`develop`, le 19 se range avant le 20.
Amendement de précision : il dit comment le pas 1b tient ce que sa ligne (§14.2), le §6 et la ligne C-2 du §12
promettent, là où le design ne le disait pas. **Aucune promesse n'est retirée** (DEC-264) ; aucun réglage neuf,
aucune dépendance neuve, aucun `unsafe`. Il raccorde ce que `commandes.md` amendement 85, point 13, a livré sans
appelant : `CallRequest::lent`, `CallSource::give_back`, `CallSource::reserve_envelopes` et la réserve
`command.local.envelope_reserve` (défaut 8).

1. **La boîte gardée est celle de la source, pas celle de la fenêtre.** Un appel prêté (`CallRequest::lent`)
   voit ses arguments copiés par la porte dans la boîte que garde l'enveloppe réemployée (`t3dd_command`,
   `gate.rs`, `copied_args`, appelé par `finish_check`) : des arguments faits sur la pile de l'appelant
   suffisent donc à n'allouer rien. Une action donne le nom de sa commande et ses arguments, faits sur la pile,
   à un visiteur (`Action::with_args(paused, |name, args| …)`, qui remplace `Action::request`) ; aucune place
   n'est gardée côté fenêtre pour les arguments de l'interface, tous des nombres pour un geste continu (une page
   ou un raccourci, qui portent un texte, ne sont pas des gestes continus et le font). `Action::request` (une
   boîte neuve) et `Host::call` (un appel par une boîte) sont **retirés** (décision de l'agent qui conduit) :
   après la reprise de `develop`, où `lot/doublons-31-aides-essai-2` est fusionné, les appels d'essai de
   l'éditeur (une cinquantaine de sites, dans `command.rs`, `app.rs`, `config.rs`, `panels.rs` et `shell.rs`)
   passent par `Host::play` (une action) et `Host::lend` (des arguments que l'essai tient), ou par
   `Action::with_args` pour le seul nom de la commande ; aucun chemin d'appel ne reste aux essais seuls.
   L'hôte (`session::Host`) prête : `Host::play` (une action),
   `Host::lend` (des arguments que l'appelant tient, `App::send`), `Host::give_back`. À l'ouverture, la source
   appelle `reserve_envelopes` : la réserve et l'anneau du journal des arguments sont faits avant tout appel.
2. **L'enveloppe rendue sur chaque chemin de la fenêtre** : la réponse lue à la frontière (`read_answer`), un
   refus immédiat (`note_sent`), dans `app.rs` ; le chemin d'un appel est écrit une fois, en fonctions libres
   (`send_action`, `note_sent`, `read_answer`) que la boucle et l'essai appellent.
3. **La fenêtre Réglages** (L1 d'`editeur-reglages.md` fusionné) : la valeur d'une ligne n'est plus écrite en
   JSON à l'envoi. La file des appels (`outbox`) porte soit du JSON, soit le pas d'une ligne (`Carried`) ; le
   pas est écrit à l'envoi dans des arguments gardés (`KeptSteps` : `SetArgs` pour la séance et le fichier du
   joueur, `ProjectSetArgs` pour les fichiers du projet et de tous les projets, `NamesArgs` pour un retrait),
   par une seule écriture des mots de la valeur (`write_words`, qui remplace `write_args` : un nombre tel qu'il
   s'écrit, un choix par le nom de sa variante et un texte, tous deux en JSON, en place, par
   `t3dd_settings::file::json_string`, le seul écrivain d'un texte en JSON des réglages), puis prêté
   (`EngineHostLink::lend`). Les réponses lues (`take_answers`, sorti de `serve`), une réponse prête tout de
   suite et une réponse `pending` sont rendues (`EngineHostLink::give_back`) ; la source du lien fait sa
   réserve à l'ouverture. Les lectures de la séance avant un enregistrement, lues après les événements, sont
   tenues par le lien (`EngineHostLink::hold`, `take_held`, `put_held`) dans un tableau gardé d'un regard à
   l'autre, vidé, jamais refait ; le lien vit hors de la séance, que des fils partagent, et leurs appels
   restent dans les appels en vol de la fenêtre jusqu'à leur lecture. Un pas dont la ligne a quitté le schéma
   entre sa demande et son envoi n'est pas envoyé (ses arguments s'écrivent depuis sa ligne ; sa réponse était
   déjà lâchée, `Asked::Dropped`). Rien de ce que voit la personne ne change : envoyé, ce pas aurait été refusé
   par l'hôte, qui refuse un nom qu'il ne connaît pas (`t3dd_settings`, `commands/project.rs`, la ligne inconnue
   refusée à la lecture de sa clé et à celle des noms d'un retrait), et sa réponse serait tombée sur
   `Asked::Dropped`.
4. **Les fichiers hors de la ligne du lot**, chacun pour ce chemin seul : `session.rs` (le `Host`, point 1),
   `engine_settings.rs` (point 3 : la ligne d'envoi de la fenêtre Réglages n'est pas dans `engine_host.rs`
   seul, elle part de `EngineSettings::send` et `flush`), et deux fichiers d'essais neufs,
   `app/gesture_tests.rs` et `engine_settings/drag_tests.rs`, déclarés d'une ligne chacun ; dans les modules d'essais
   existants, seuls les appels passés à `Host::play` et `Host::lend` (point 1), et ceux de `panels.rs` et
   `shell.rs` pour la même raison. Dans `engine_host.rs`, la note des appels que
   les essais rejouent est écrite une fois (`note_call`), pour le JSON et pour les arguments prêtés (relus en
   JSON, dans les essais seuls) ; un essai qui compte les allocations l'arrête après ses premiers appels
   (`note_no_lent_call`). **Surface ajoutée à `t3dd_settings`** : `json_string` (`file/text.rs`, jusque-là
   `pub(crate)`) devient public et se lit `t3dd_settings::file::json_string` ; son jumeau est `reglages.md`
   amendement 53 (brouillon), qui l'écrit au §4.
5. **Les essais** (chacun vu rouge en remettant `drop` à la place de la remise) :
   - `a_camera_drag_allocates_nothing_per_image` : 1 200 images (une valeur d'essai : dix secondes d'un écran
     à 120 images par seconde), les cinq gestes de la caméra l'un après l'autre, **le journal des événements
     ouvert** (ligne C-2 du §12 : ni par le registre ni par le journal). À chaque image, trois mouvements du
     pointeur fondus en un (`GestureMoves`), le pas de la caméra fait de lui par la même fonction que la
     fenêtre (`camera_step`, sortie de `play_gesture_moves` : `Gesture::action` puis `within_travel`), joué
     comme la fenêtre le joue (`Action::now`), envoyé (`send_action`), la frontière jouée, la réponse lue
     (`read_answer`) ; le journal relu à la fin porte les appels. Aucune allocation après la première image de
     chaque geste. **Restent hors de l'essai**, parce qu'ils demandent une fenêtre (`Running`, que l'essai ne
     fait pas) : la validation d'un texte tapé avant un appel qui demande le monde (`leave_typed_edits`), qu'un
     pas de la caméra ne demande jamais (`asks_world`), et les appels tenus jusqu'à leur réponse
     (`note_waiting`, `answered`), qui ne tiennent qu'un champ écrit ou un défilement, jamais la caméra.
   - `a_settings_drag_allocates_nothing_per_value` : deux cents valeurs envoyées tout droit à la séance par
     `EngineSettings::set`, une en vol par ligne, chacune envoyée et sa réponse lue : aucune allocation après
     les quatre premières, et aucune relecture tenue. Le curseur de la fenêtre Réglages, lui, n'envoie qu'au
     lâcher et à Appliquer (`config.rs`), par le même chemin. **Seul le fil de la fenêtre est compté** : le
     compteur d'allocations des essais (`allocation-counter`) compte le fil qui mesure, et ne voit pas un
     autre fil. Il y voit la porte, la copie JSON des arguments dans le journal de la séance (faite par la
     porte, sur le fil qui appelle) et la lecture de la réponse. Le fil de l'hôte (la frontière qui applique
     `setting.set`, son gestionnaire, l'événement `setting.changed`) n'est compté par aucun essai de
     l'éditeur ; l'appel du registre seul, frontière et journal compris, l'est par
     `a_local_call_allocates_nothing_once_warm` (`t3dd_command`, `src/tests/local.rs`, la frontière jouée sur le
     fil qui mesure), et l'écriture en place dans l'anneau du journal par
     `the_ring_turns_and_every_kept_entry_reads_back` (même fichier).
6. **Ce qui alloue encore, dit** : la lecture des événements des sujets que suit la fenêtre Réglages, à un
   réveil, en une page à elle (`EventsRead`, `editeur-reglages.md` amendement 6, point 10) ; elle n'est pas
   sur le chemin d'un envoi, que promet `editeur-reglages.md` §6, et l'essai la laisse hors du compte. Un geste
   qui n'est pas continu et dont les arguments portent un texte neuf (un nom tapé, un dossier, une recherche)
   garde l'allocation de ce texte chez l'appelant ; la boîte des arguments et l'enveloppe, elles, ne sont plus
   faites.
7. **La technique, vérifiée (DEC-313, le 2026-12-13)** : les textes de la fenêtre Réglages (`KeptSteps`, le
   nom et la valeur d'une ligne) gardent leur place, comme une collection de travail gardée dans une structure
   et vidée sans perdre sa capacité (*The Rust Performance Book*, « Heap Allocations », « Reusing
   Collections », https://nnethercote.github.io/perf-book/heap-allocations.html) ; une réserve d'objets
   réemployés plutôt que faits et rendus (*Game Programming Patterns*, « Object Pool »,
   https://gameprogrammingpatterns.com/object-pool.html). Une arène par image (`bumpalo`, l'allocation par
   phase, https://docs.rs/bumpalo) a été écartée : l'enveloppe traverse la file de la piste et revient une
   image plus tard au moins, hors de la phase d'une image, et sa forme (`Box<Envelope>`) est celle du registre.
8. **Ce que l'amendement touche**, sans retirer de promesse :
   - `editeur-reglages.md` §6, « les arguments s'écrivent dans un tampon gardé par la ligne » : un seul jeu
     d'arguments gardé pour toute la fenêtre (`KeptSteps`), réécrit à chaque envoi ; une ligne n'a qu'un appel
     en vol, et les envois se font l'un après l'autre sur le fil de la fenêtre.
   - Ce design, §6, « de même pour un curseur de la fenêtre Réglages » : l'essai couvre l'envoi direct d'une
     valeur à la séance (`EngineSettings::set`), le chemin de tout envoi de la fenêtre ; le curseur lui-même
     n'envoie qu'au lâcher et à Appliquer.
   - Le statut et le bloc « Validation » ne changent pas.

