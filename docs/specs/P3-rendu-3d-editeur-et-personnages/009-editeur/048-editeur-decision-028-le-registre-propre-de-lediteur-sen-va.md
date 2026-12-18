# editeur — amendement 28
Index : [editeur.md](014-editeur-sommaire-et-validation.md) · [amendements](../../P3b/009-editeur/README.md)

### Amendement 28 — le pas 3 (le lien) : un registre dans le processus, la piste principale tenue par la fenêtre, ce qui reste (2026-12-16)

| | |
|---|---|
| **Écrit par** | l'implémenteur du lot `editeur-lien` (branche `lot/editeur-lien`, partie de `develop` à `5796b2f29`), le 2026-12-16 ; numéro vérifié libre le même jour dans l'historique de toutes les branches (27 le plus haut, aucun 28) |
| **Nature** | **validé par l'agent qui conduit le 2026-12-16 (DEC-233), après la relecture complète, sa conformité et `tools/check.sh`** ; amendement du §14 (pas 3, et un lot neuf juste après lui dans la file du §14.2), du §13.1, du §9 (lectures, évènements, auteur) et de la liste des fichiers du lot ; **aucune promesse retirée** (DEC-264) : ce que le lot ne fait pas reste promis, porté par le lot `editeur-lien-suite` (point 8) |
| **Validé par** | l'agent qui conduit, le 2026-12-16 (DEC-233) |

**1. Ce que le lot fait, comme le pas 3 le dit.** Les commandes `editor.*` entrent dans le registre
de l'hôte que porte l'éditeur (`HostLaunch` prend `ProgramCommands` : l'ensemble de l'éditeur et
ses codes, la piste principale laissée au programme) ; la session ouvre cette piste sur le fil de
la fenêtre et joue sa frontière à chaque image ; le registre propre de l'éditeur s'en va quand
l'hôte est là ; l'hôte ouvre le lien (`t3dd_link`), par lequel un terminal, MCP et UTCP atteignent
`editor.*` et `setting.*`. Lecture neuve du §9 : `editor.state.get` (le choix, l'outil, le document
devant, la lecture du coin, la fenêtre des réglages et sa page). La fenêtre et la fenêtre des
réglages appellent par une source locale du registre (`LocalSource`) : leurs réponses arrivent à
part de la file sortante que lit le lien.

**2. Un registre de secours sans hôte.** Quand l'hôte ne démarre pas (ou pas encore, au
redémarrage sur un autre projet), la fenêtre garde un registre à elle, avec l'ensemble du cœur et
celui de l'éditeur (`session::own_registry`), pour que l'éditeur reste utilisable. Le design dit
« le registre propre de l'éditeur s'en va » : il s'en va dès que l'hôte sert ; le secours ne sert
que sans hôte, et aucun lien ne l'expose. Il n'existe jamais en même temps que celui de l'hôte :
il est fait quand aucun hôte ne sert, et lâché dès qu'un hôte sert. Il y a donc un seul registre
dans le processus à tout moment ; l'aide (« one registry », `docs/help/en/editor/editor.md`)
couvre aussi le cas sans hôte, où ce registre unique est celui de la fenêtre.

**3. `link` reste un module déclaré de l'éditeur, avec son interrupteur.** Le module `link` est dans
`MODULES` de l'éditeur : ses réglages (`link.*`), ses codes, `journal.level.link` et
`module.link.initial_state` entrent par sa déclaration, comme `core.md` amendement 68 point 7 le dit.
Le programme lit les valeurs résolues de `link.*` et suit leurs changements, et lit l'interrupteur du
module, par l'accès que `core.md` amendement 110 ajoute (`ServedBy::resolved`, `ServedBy::follow`,
`ServedBy::module_initially_on`). Le point d'entrée s'ouvre une fois la piste tenue et seulement si
`module.link.initial_state` dit allumé ; éteint, rien n'est fait : ni fil, ni prise, ni fichier, ni
sonnette dans le registre (règle 10, DEC-101). Essai : `the_entry_point_opens_only_when_its_module_is_on`
(éteint, rien ne s'ouvre ; allumé, il s'ouvre, et sert). Les codes `link.*` entrent dans la table de
l'hôte avec la déclaration du module (`core.md` amendement 110, point 2b) : `error.list` les nomme,
ce que l'essai du lien vérifie. Les lignes de `link.*` et de `module.link.initial_state` ne se disent
pas sans effet dans la fenêtre des réglages : l'hôte de l'éditeur les met en œuvre (essai
`the_lines_of_link_and_its_switch_are_put_in_force`). Aucune demande à `core.md` ne reste ouverte.

**4. La piste ouverte par la session, pas par le pont.** Une `ProgramTrack` n'est pas `Send` : le
pont la remet sous forme d'ouvreur (`TrackOpener`), que la session ouvre sur le fil de la fenêtre ;
une fois la piste tenue, le pont ouvre le lien (ordre `TrackTaken`). Le lien n'ouvre donc jamais
avant que quelqu'un joue la piste. L'arrêt de l'hôte est un ordre à part (`Stop`) : un ouvreur
gardé sans être ouvert (un essai, un lancement arrêté tôt) ne retient pas l'arrêt. La fenêtre des
réglages ne lit les valeurs de l'hôte qu'une fois la piste ouverte ; une page refusée par la piste
(pas encore ouverte, ou fermée avant de la jouer) est redemandée une fois la piste ouverte, jamais
avant ; un refus de `setting.list` lui-même, la piste ouverte, n'est pas redemandé. Une page refusée
`busy` (la file de la piste pleine, une rafale d'appels d'un terminal ou d'un agent) est redemandée
une fois passé le délai que la piste conseille, compté depuis la première frontière jouée après le
refus (jamais depuis le refus lui-même : un délai nul ne fait pas tourner la boucle tant que la file
reste pleine) ; la boucle de la fenêtre se réveille à cette échéance, sans attente active ni nouvelle
demande avant.

**5. La piste jouée seule pendant une attente.** À la fermeture et au redémarrage, la fenêtre
attend l'arrêt de l'hôte ; l'hôte peut attendre, lui, qu'une commande de la piste principale soit
jouée. `stop_wait` reçoit donc un tour à jouer avant chaque lecture (`Host::play_alone`, sur un
monde vide qui refuse tout) : rien ne reste en suspens. À la fermeture, l'ordre est celui de
`core.md` amendement 68, point 6 (iv) : les dernières frontières jouées sur la session
(`Host::play_waiting`), avant d'écrire la disposition et les préférences, une puis de nouveau tant
que des appels attendent ou que des lectures restent (`reads_left`), au plus `editor.engine_host.close_boundaries` (réglage déclaré, 1 à 1 024,
défaut 64), chacune tenue par son budget : les appels `editor.*` d'un terminal encore en attente, une
rafale comprise, sont joués au lieu d'être refusés, et un panneau qu'ils ouvrent est gardé ; puis
(`Host::close_after`) l'attente des réglages de l'arrêt, la piste jouée seule ; puis la piste fermée pour de bon
(`ProgramTrack::close`), chaque appel qu'elle tient répondu ; puis
seulement l'arrêt de l'hôte. Ce qui attend encore au-delà de la borne est répondu par la fermeture de
la piste, et le journal le dit. Au redémarrage sur un autre projet, la piste tenue pour l'attente est
fermée de même avant l'arrêt, et une piste qui ne s'ouvre pas est dite au journal avec sa cause.
Essais, le budget d'une frontière mis au plus bas (une frontière joue un seul appel de la rafale) : `a_call_waiting_at_the_close_is_played_not_refused` (la rafale jouée en plusieurs frontières, aucun refus ; il échoue si une seule frontière est jouée) et `calls_past_the_bound_of_the_close_are_answered_by_the_closing` (avec une frontière, le premier appel joué, chacun des autres, lu par cette frontière et coupé par son budget, répondu par la fermeture que nulle piste n'est ouverte, `command.not_found`, comme la fermeture répond tout appel qu'une frontière tient ; un appel encore dans la file d'entrée serait répondu `command.unavailable` ; `Host::play_waiting` dit qu'il en restait, ce que la fermeture écrit au journal).

Sa ligne de la table « Réglages » (§9) :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.engine_host.close_boundaries` | entier (`u32`) | 64 (raisonnement, écrit au réglage : une rafale qui remplit la file de la piste principale se joue en quelques frontières ; soixante-quatre laissent de la marge à une machine lente et gardent la fermeture sous la seconde à la cadence supposée) | 1 à 1 024 | `count(boundaries)` | globale ; sources utilisateur et séance | lu une fois, à la fermeture | — |

**6. Les sources locales.** Une source locale ne patiente jamais (attente 0) : un appel refusé
`command.busy` quand la file de la piste est pleine se redonne à l'image suivante, comme une touche.
Les essais qui partagent un hôte ouvrent plus de sources et de places de réponse que par défaut
(`command.local.sources_max`, `command.local.answers_capacity`, par le fichier du projet d'essai,
ces réglages n'étant pas admis en ligne de commande).

**7. Fichiers touchés hors de la liste du lot.** `app.rs` (le lancement et le redémarrage),
`engine_settings.rs` (la lecture du schéma et l'attente par la source locale), `lib.rs`,
`test_kit.rs` et `settings_target/tests.rs` (la nouvelle signature) : sans eux le lot ne compile pas.
Et `shell.rs`, `labels.rs`, `app/self_test_loop.rs` : l'indicateur de la barre d'état (« IA : pont
coupé », jusqu'ici une étiquette fixe) suit l'état réel du point d'entrée de l'hôte. Il dit « IA :
pont ouvert », à l'encre de succès, pendant que le point d'entrée sert, et « IA : pont coupé »,
estompé, sinon (sans hôte, avant que la fenêtre tienne la piste, une fois sa boucle finie). Le pont
le lève à l'ouverture et sa boucle le baisse quand elle s'arrête, sur un booléen atomique du réveil
de la fenêtre, qui réveille la boucle ; la fenêtre repeint alors la seule barre d'état. Essais :
`the_bridge_says_whether_the_link_of_the_host_serves` (le libellé et l'encre) et l'essai du lien
(coupé avant la piste, ouvert pendant qu'il sert, coupé après l'arrêt). Et, par exception du lot
demandée par l'agent qui conduit, le code de `core.md` amendement 110 dans `t3dd_engine`
(`host/mod.rs`, `host/serve.rs`, `boot/mod.rs`, `run/mod.rs`, `run/modules.rs`, `run/start.rs`,
`service_only/mod.rs`, `tests/l7a_declaring.rs`) ; `Cargo.toml` de l'éditeur (`t3dd_utcp` pour les
essais seulement, point 9) ; `settings.rs` (le réglage `editor.engine_host.close_boundaries`, point 5) ; `config.rs` (les lignes de `link.*` et de `module.link.initial_state`, mises en œuvre par l'hôte, ne sont plus grisées : point 3) ; `tests/fixtures/declared-names.txt` de l'éditeur (le nom du réglage neuf, épinglé avec les autres) ; `Cargo.lock` (la dépendance d'essai `t3dd_utcp`) ; l'aide `docs/help/en/editor/editor.md` (« From a terminal », et la fermeture au chapitre de l'hôte).

**8. Ce qui reste du pas 3 : le lot `editeur-lien-suite` (promis, pas encore fait).** Rien n'est
retiré (DEC-264) : ce que ce lot ne fait pas passe à un lot nommé, qui le porte.
- **Ce qu'il porte.** Les évènements `editor.selection.changed`, `editor.scene.changed`,
  `editor.layout.changed`, `editor.document.changed`, `editor.project.changed` ; les commandes
  `editor.window.list`, `editor.layout.get` / `editor.layout.apply`, `editor.history.list`,
  `editor.capture` et `editor.session.export` ; l'auteur de chaque appel écrit au journal (C-8) ; la
  parité (point 9) étendue à ses évènements et à ses commandes.
- **Ses fichiers.** `command.rs` (les commandes, les lectures et les sujets des évènements),
  `session.rs` (l'émission des évènements à la frontière), `app.rs` (ce que la fenêtre change hors
  d'une commande : un document, un projet), `layout.rs` (la lecture et l'application d'une
  disposition), `editor_windows.rs` (la liste des fenêtres), `link.rs` (ses essais par le lien),
  l'aide `docs/help/en/editor/editor.md` ; d'autres seulement par un amendement.
- **Ses dépendances.** Ce lot (`editeur-lien`) fusionné. Pour l'auteur : un gestionnaire de contrôle
  ne voit pas l'auteur de l'appel ; **demande à `commandes.md`** : l'auteur exposé au contexte de
  contrôle (`ControlCtx`), son amendement validé et son lot fusionné. Les évènements et les commandes
  n'attendent pas cette demande : seule la ligne de l'auteur au journal l'attend.
- **Sa place.** Dans la file unique du §14.2, juste après ce lot : « pas 2 ; L1 `reglages-hote` ;
  pas 3 ; `editeur-lien-suite` ; pas 3b ; … ». Le pas 3b et le pas 4 n'en dépendent pas et peuvent
  partir à côté, selon les places.
- **La ligne du §13.1** (« les commandes ne s'ouvrent pas encore au terminal, à MCP, à UTCP ») dit
  désormais ce qui reste : elle se ferme au lot `editeur-lien-suite`.

**9. La parité sur les trois surfaces (T-PIL-3), ce qui est vérifié.** L'essai
`a_terminal_reaches_the_editor_and_the_host_by_one_link` attache un client au point d'entrée de
l'hôte, comme un terminal, et par ce seul lien : il liste les commandes du domaine `editor`
(`command.list`, page après page) et trouve exactement celles que l'éditeur déclare ; il lit le
catalogue entier (`command.get_catalog`, forme `full`) et en fait la liste des outils d'un serveur
MCP (`t3dd_mcp::McpServer`, `tools/list`, exposition `all`) et le manuel UTCP (`t3dd_utcp::utcp_manual`,
modèle `cli`), et y trouve chaque commande `editor.*` ; il fait décrire `setting.set`, appelle
`editor.state.get` et `editor.panel.set`, que la fenêtre joue. Ce qui n'est pas vérifié ici :
l'appel d'une commande par un serveur MCP ou par un modèle UTCP lancés à part (leurs propres
essais le font, sur le même catalogue), et les évènements, qui viennent au lot `editeur-lien-suite`.

**10. Les mesures.** La mesure « avant et après » de `bench/editeur-interface-locale`, entre
`5796b2f29` (le départ du lot) et la tête du lot, sera passée par l'agent qui conduit, dans la série
de mesures faites au calme, et non par l'implémenteur. La mesure « glisser » attend son banc (lot
L10). Aucun banc n'a été lancé par ce lot.

**La technique, vérifiée sur internet (DEC-313), le 2026-12-16.** Un seul point d'entrée pour
l'application et l'automatisation, la fenêtre restant le seul fil qui touche l'interface : c'est ce
que font les protocoles de pilotage d'éditeurs (le protocole MCP, `modelcontextprotocol.io/specification`,
un serveur par hôte et des outils listés et appelés ; le protocole du débogueur de Chrome,
`chromedevtools.github.io/devtools-protocol`, des domaines de commandes et d'évènements sur une
seule connexion) ; et une file d'appels jouée par le fil de la boucle d'évènements, réveillé par un
évènement propre (`winit`, `EventLoopProxy::send_event`, `docs.rs/winit`), plutôt qu'un verrou
partagé.

**L'arrêt propre avec un vidage borné (point 5), vérifié sur internet (DEC-313), le 2026-12-16.** Les serveurs et les exécuteurs ferment en trois temps : ne plus rien accepter, laisser finir ce qui est en cours, puis couper à une borne. Le serveur HTTP de Go (`net/http`, `Server.Shutdown`, `pkg.go.dev/net/http`) ferme ses écoutes, puis attend que les connexions redeviennent oisives, sans fin sauf si le contexte donné expire, auquel cas il rend l'erreur du contexte et laisse les connexions en l'état. Tokio (`tokio.rs/tokio/topics/shutdown`, et `Runtime::shutdown_timeout`, `docs.rs/tokio`) dit d'attendre que les autres parties du programme s'arrêtent ; passé le délai de `shutdown_timeout`, le travail qui n'a pas fini est abandonné et ses fils laissés à eux-mêmes, sans réponse. Le moteur fait mieux sur deux points : la borne se compte en frontières, chacune tenue par son budget, et non en temps du mur, si bien qu'une machine lente joue autant d'appels qu'une rapide, et qu'une boucle sans appel en attente s'arrête dès la première frontière vide ; et rien n'est abandonné sans réponse : ce qui attend encore au-delà de la borne est répondu par la fermeture de la piste (`command.unavailable`), et le journal le dit, au lieu d'un travail laissé en l'état.
