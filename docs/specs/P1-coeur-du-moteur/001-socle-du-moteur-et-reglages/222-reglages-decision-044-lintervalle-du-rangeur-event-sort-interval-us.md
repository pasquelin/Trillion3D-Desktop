# reglages — amendement 44
Index : [reglages.md](163-reglages-sommaire-et-validation.md) · [amendements](../../P1/001-core/README.md)

**Amendement 44, « L'intervalle du rangeur, `event.sort_interval_us` » — validé par le mainteneur, questionnaire du 2026-12-12 (DEC-315) (2026-12-11 ; écrit par l'implémenteur de `lot/conducteur-rangeur`, partie de `develop` à `e37d86900`, sur la décision de l'agent qui conduit (DEC-090) ; jumeau de `core.md` amendement 66 point 4 ; numéro vérifié sur toutes les branches le 2026-12-11, puis libre sur `develop` le 2026-12-12 (43 tenu par `lot/doublons-23-aides-essai`) ; aucune promesse retirée (DEC-264))** : le réglage `engine.service_only.event_sort_interval_us` (`core.md` amendement 65 point 13), né le 2026-12-11 et jamais publié, vaut pour tout hôte : il est renommé et rangé avec les réglages des événements. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `engine.service_only.event_sort_interval_us` (`ServiceOnlySettings`) devient **`event.sort_interval_us`** (`EventSettings`, avec `event.ring_capacity` et `event.max_subscriptions`) : entier non signé de 32 bits, µs, défaut 1 000 (`t3dd_command::settings::defaults::EVENT_SORT_INTERVAL_US`, `machine = none`, origine `reasoning:` la granularité d'une milliseconde des minuteries de tokio), bornes 100 à 100 000 (`EVENT_SORT_INTERVAL_US_LEAST`, `_MOST`), sources projet et séance, auteur. | §9 |
| 2 | **Prise d'effet** : au lot qui l'écrit, par les valeurs vives du registre des commandes (`LiveSettings`, comme `event.read_wait_max_ms`) ; tout hôte le lit par `Registry::event_sort_interval`, à chaque passage au repos de son rangeur. Plus de copie dans la boucle sans piste ni dans le puits de la fondation. | §9 |
| 3 | L'ancien nom n'est pas gardé comme alias : aucun fichier ni aucune séance ne l'a écrit hors de ce jour de travail. L'éditeur le montre sous son nouveau nom par sa déclaration (`CommandCoreSettings`). | §9 |

