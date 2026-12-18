# La piste d'un appel, lue par un gestionnaire en lecture et par un plan

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 106 de cette spec.

**Précision, « La piste d'un appel, lue par un gestionnaire en lecture et par un plan »** — validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`. (2026-12-16 ; **aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucune dépendance neuve, aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas. **Le code attend la fusion de `commandes-L14`** (`src/context.rs`, qu'il tient), puis s'écrit dans le lot `frame-L6b`, par une exception d'une fonction dans ce fichier.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**précise** le amendement [`037-ce-que-la-boucle-du-jeu-demande-au-registre-etat`](037-ce-que-la-boucle-du-jeu-demande-au-registre-etat.md) point 1 et le amendement [`105-les-signatures-de-commandes-l14-etat-du-proprietaire`](105-les-signatures-de-commandes-l14-etat-du-proprietaire.md) point 1) **`ObserveCtx::track(&self) -> TrackId`** (neuf, public) : la piste de l'appel, en lecture, comme `CallSite::track`. Aujourd'hui seul `ObserveCtx::site(&mut self)` la donne ; un plan reçoit `&ObserveCtx` (`PlanFn`) et ne peut donc pas savoir quelle piste il juge. Une fonction de lecture d'un champ déjà là : aucun coût, aucune allocation | `src/context.rs` |
| 2 | **Pourquoi** : l'essai à blanc de `frame.pause`, `frame.step`, `frame.resume` et `frame.idle.check` se juge au nœud 2, où l'état du propriétaire n'est pas prêté (amendement 111 point 1). `frame.md` amendement 17 point 154 promet qu'il dise ce que ferait l'appel, avec la tenue lue : il la lit sur l'état publié de la boucle (`StatusReader`), par le numéro de la piste de l'appel, que seule cette fonction lui donne. Toute commande de portée `track` dont le plan lit un état publié par piste en a le même besoin | — |
| 3 | **Écarté** : passer `&mut ObserveCtx` au plan (changer la signature de tous les plans déclarés, pour une lecture) ; copier la piste dans les arguments (elle est déjà dans la requête, `CallRequest::track`, et un argument la dirait deux fois) | — |
| 4 | **Essai** : `observe_ctx_says_its_track` (un plan d'essai sur la piste 3 lit 3, dans `src/tests/`), et, côté `t3dd_frame`, le plan de `frame.pause` qui dit l'état de la piste appelée | `src/tests/`, `t3dd_frame` |

**État de l'art (DEC-313)** : sans objet, aucun algorithme ni méthode neufs (une lecture d'un champ). Recherche sur internet non refaite : rien à y chercher.

**Défauts évités** : D16 (un essai à blanc qui dit vrai) ; les autres sans objet.
