# Ce que la boucle de frame lit du socle : arguments d'attente, rangs d'un pas, appel gardé

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 114 de cette spec.

**Précision, « Ce que la boucle de frame lit du socle : les arguments d'une attente dans sa réponse, les rangs d'un pas, l'appel gardé »** — validé par l'agent qui conduit le 2026-12-17 (DEC-233), après la relecture complète, la conformité et `tools/check.sh`. (2026-12-17) **Aucune promesse retirée** (DEC-264), aucun réglage, code d'erreur ni commande neufs, aucune dépendance neuve, aucun `unsafe`. Le statut et le bloc « Validation » ne changent pas. Trois exceptions d'une signature ou d'une fonction, dans `src/events.rs` et `src/boundary.rs`, écrites dans le lot `frame-L6b`, comme le amendement [`112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours`](112-le-pas-de-l-action-datee-la-plus-proche-lu-sans-parcours.md).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**précise** le amendement [`039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places`](039-la-conformite-de-la-demande-de-la-boucle-du-jeu-deux-places.md) point 3) **`TopicCondition::answer` reçoit `args`** : `fn answer(&self, found, lost, registry, args: &TopicWaitWords)`. Une attente qui n'est pas atteinte à son délai dit l'état qu'elle lit de ce qu'elle attendait (la piste de `frame.wait`, son pas, son état) ; sans ses arguments, la réponse ne saurait pas quelle piste lire. Les arguments sont déjà gardés par le registre pour `holds` et `met` : rien de plus n'est gardé | `src/events.rs` |
| 2 | **`TrackCommands::ranked_at(&self, tick) -> u32`** (neuf, public) : les appels que les frontières du pas `tick` ont rangés jusqu'ici (les commandes des systèmes, les actions de jeu, puis les appels des surfaces) ; zéro pour un pas dont les rangs n'ont pas commencé. Ce que l'historique d'un pas compte (`frame.md` amendement 17 point 157) ; une comparaison et une copie | `src/boundary.rs` |
| 3 | **`HeldCall::call(&self) -> InvocationId`** (neuf, public) : l'appel qu'un reçu gardé tient. Ce qu'un gestionnaire qui garde une réponse dit de qui a demandé ce qu'il fait (`frame.paused` dit l'appel de la pause, `frame.md` amendement 17 point 161 (b)) | `src/boundary.rs` |

**Défauts évités** : D2 (trois lectures sans allocation), D16 (une attente non atteinte dit l'état qu'elle lit, jamais un silence).
