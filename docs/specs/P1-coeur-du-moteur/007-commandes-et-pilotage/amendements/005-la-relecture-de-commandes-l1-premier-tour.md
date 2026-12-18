# La relecture de `commandes-L1`, premier tour

Spec : [`001-commandes-sommaire-et-validation.md`](../001-commandes-sommaire-et-validation.md) · amendement 5 de cette spec.

**Précision (2026-11-23, validé par DEC-233)** : ce que la relecture de `commandes-L1` (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un lot d'écriture (§3.4.1) se nomme par un jeton du processus, tiré au démarrage (128 bits), et un compteur : deux processus, ou un processus relancé après une coupure, n'écrasent jamais la fiche ni les temporaires d'un autre ; `pending/` est listé une fois par processus | §3.4.1 |
| 2 | un chemin logique refuse `\`, `:` et les caractères de contrôle dans un nom ; un chemin qui n'est pas en UTF-8 est refusé à l'écriture du réglage, avec son code ; une `PathCell` tient jusqu'à 32 Kio, pour les chemins longs de Windows (amendement [`003-ce-que-commandes-l1-a-precise`](003-ce-que-commandes-l1-a-precise.md), point 5, modifié) | §3.4.1, §3.18.7 |
| 3 | `confirmation.approve` et `confirmation.reject` ne se jouent jamais dans un lot ni sans source : refusés au contrôle du lot, et la porte refuse un appel sans source pour eux | §3.7.2, §3.9 |
| 4 | un lot atomique refuse au contrôle un pas qui ne s'annule pas (commande de contrôle, commande externe) ; sans `atomic`, une commande externe est refusée au contrôle tant que `run_step` ne la joue pas | §3.7.2 |
| 5 | la table des confirmations prend la taille de `confirmation.max_pending` au gel ; un changement s'applique au lot de service qui suit, hors de la frame, qui la retaille | §3.9, §9.4 |
| 6 | le verrou exclusif d'un temporaire est rendu au renommage : il ne bloque jamais la lecture du fichier final (Windows) | §3.4.1 |
| 7 | un point de reprise se nomme par le travail (jeton du processus et numéro), porte l'empreinte du catalogue et celle du projet, est effacé quand le travail finit ou est repris, et `job.checkpoint_kept` borne ceux qui restent | §3.4.2 |
