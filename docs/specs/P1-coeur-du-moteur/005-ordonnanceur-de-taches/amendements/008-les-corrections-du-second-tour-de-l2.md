# Les corrections du second tour de L2

Spec : [`001-ordonnanceur-sommaire-et-validation.md`](../001-ordonnanceur-sommaire-et-validation.md) · amendement 8 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 2 de L2 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un worker a un état de départ à trois valeurs (reste, prié de partir, part) ; il ne part que par un compare-and-swap à son repos ; une croissance garde un worker prié de partir qui n'a pas encore décidé : réduire puis aussitôt regrandir une famille ne ferme ni ne recrée aucun thread | §3.15, §9 |
| 2 | `wake_one` compte le chercheur avant de prendre le bit et le retire si aucun bit n'est pris ; s'il était le dernier et qu'un dormeur est arrivé entre-temps, il réessaie (aucun réveil perdu) | §3.14 |
| 3 | `PinState::ReleaseRefused(refus)` : le système refuse de replacer un worker déjà placé, sur toutes les unités ou sur celles d'une nouvelle règle ; il garde ses anciennes unités et l'enregistrement le dit | §4, §9 |
| 4 | ce que l'étagère des workers de frame garde au passage à `never` (file de fond pleine) est servi par le service après son propre fond, ou par l'attaché sans worker de service | §3.13 |
| 5 | entrent au §4 : `SchedulerConfig::perf_hint_queue_slots`, `PERF_HINT_QUEUE_SLOTS_MIN`, `PERF_HINT_QUEUE_SLOTS_MAX` ; un nouveau récepteur du conseil de performance attend dans une place à lui, un plus récent remplace celui que le propriétaire n'a pas encore pris | §3.23, §4 |
| 6 | le rôle de gardien du temps se passe : un participant qui le rend alors qu'une échéance reste posée réveille un worker de service ; `wake_one` rend la main tout de suite quand personne ne dort (aucune écriture partagée par dépôt quand tous les workers travaillent) ; l'échéance du gardien est une file d'une place, sans verrou (un dépôt plus récent l'emporte) | §3.9, §3.14 |
