# 247 — `commandes-L14`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : ce que la boucle demande au registre pour ses commandes : l'état du propriétaire de la fro

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/030-lots-lignes-de-tableau-commandes-l4d-comm.md`

- **Id** : `commandes-L14` (`commandes.md` amendement 38 points 1 et 2 ; `commandes.md` amendement 40 points 1, 3, 4, 2026-11-29)
- **Contenu** : **ce que la boucle demande au registre pour ses commandes** : l'état du propriétaire de la frontière (`BoundaryInput::owner_state`, `ControlCtx::owner_state`, `ObserveCtx::owner_state`) ; la réponse gardée (`CallSite::hold_answer`, `HeldCall`, `TrackCommands::answer_held`, `HeldEnd`, les places gardées que l'ouvreur demande, deux pour la boucle) ; l'attente sur des sujets avec une condition déclarée (`ObserveCtx::wait_on_topics`, `TopicWait`, `TopicCondition` avec `holds`, `met`, `answer`, `TOPIC_WAIT_WORDS`, `WaitOn::Topics`) : comptée parmi les lecteurs du sujet et non parmi ses abonnements, inscrite dans un seul ordre (compte, niveau du tri, `holds`, puis `nudge` si elle n'est pas vraie), sans barrière ; `met` reçoit le registre, rejugée après un trou et au délai, bornée par `command.max_waiting_calls` ; signatures par un amendement à son départ
- **Fichiers possédés** : `crates/t3dd_command/src/context.rs`, `jobs.rs`, `endpoint.rs`, `events.rs` (le compte des lecteurs à part de celui des abonnements, l'entrée qui compte un lecteur), `src/tests/held_answers.rs` et `src/tests/topic_waits.rs` (neufs) ; **repris après la fusion de `commandes-L13`** : `src/boundary.rs`, `src/envelope.rs`, `src/registry.rs` (l'ouverture de la table), `src/lib.rs` (exports), `src/tests/mod.rs` (deux lignes) ; un essai dans `crates/t3dd_mcp/tests/` (`held_answer_reaches_an_mcp_client`) ; `src/jobs.rs` repris après la fusion de `commandes-L13` (`commandes.md` amendement 41 point 2)
- **Dépend de** : `commandes-L13` (la table des appels gardés, et `GateHost` qui garde une réponse marquée arrivée par la frontière, `commandes.md` amendement 40 point 2) ; avant `frame-L6b`
- **Critère de fin** : ses essais ; aucune allocation sur une frontière sans réponse gardée ; une seule allocation par réponse gardée ; aucune lecture de plus à la publication d'un événement ; aucune attente qui réponde faux ; `tools/check.sh` ; relecture complète et conformité
- **Tests et bancs portés** : `owner_state_reaches_the_handler`, `owner_state_absent_off_the_boundary`, `held_answer_goes_pending_then_done`, `held_answer_is_recorded_at_its_rank`, `held_answer_given_once`, `held_places_follow_the_opener`, `held_answer_allocates_one_envelope`, `held_answer_reaches_an_mcp_client`, `topic_wait_answers_on_its_event`, `topic_wait_checks_once_subscribed`, `topic_wait_rechecks_after_a_gap`, `topic_wait_times_out_without_failing`, `topic_waits_take_no_subscription_place` ; aucun code avant la conformité de `commandes.md` amendement 40 ; **2026-11-29** : l'amendement d'origine, non conforme pour `frame-L6b` et `commandes-L14`, est repris par un architecte (`frame.md` amendement 17, `commandes.md` amendement 40) ; conformité de la reprise à faire ; **conformité de la reprise : conforme après retouches** (un mineur) ; suit `frame-L6b` si la forme de l'attente change ; `topic_wait_nudges_its_module_once` ; **retouches de la conformité versées** (`commandes.md` amendement 41) ; **2026-12-01** : part après la fusion de `commandes-reprise-panique` (mêmes `context.rs`, `jobs.rs`, `gate.rs`), et après celle de `commandes-reprise-une-place` (mêmes `jobs.rs`, `gate.rs`, `envelope.rs`, `context.rs`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
