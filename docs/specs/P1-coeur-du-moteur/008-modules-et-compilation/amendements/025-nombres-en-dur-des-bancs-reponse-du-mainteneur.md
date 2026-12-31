# Nombres en dur des bancs : réponse du mainteneur

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · texte n° 25 de cette spec.

La réponse du mainteneur sur les nombres en dur des bancs (remplace le point 3 du amendement [`023-retouches-de-levee-tooling-nombres-en-dur`](023-retouches-de-levee-tooling-nombres-en-dur.md)). Lot : `levee-exemples`.

1. **Tout banc neuf passe le contrôle** : le défaut de `dev.hardcoded.paths` gagne `bench/*/src` et `bench/*/*/src`. Un banc écrit à partir du 2026-11-29 n'a rien à déclarer pour être lu : ses paramètres d'expérience sont des options de son programme ou des réglages déclarés.
2. **Les seize bancs préparatoires restent tels quels** : un réglage neuf, `dev.hardcoded.excluded_paths` (liste de chemins, outil ; défaut : les seize dossiers de bancs présents dans `bench/` le 2026-11-29, nommés un par un, sans motif à étoile ; `bench/shared` n'y est pas), retire du contrôle ce qu'il nomme. Un chemin de cette liste qui n'existe plus est un refus, pour qu'elle ne garde rien de mort.
3. **La liste est fermée** : un essai de l'outil vérifie que tout dossier de `bench/` qui porte des sources est soit lu, soit l'un des seize ; un banc neuf ajouté à la liste fait échouer l'essai, qui dit de lever ses nombres. Aucun dossier hors de `bench/` n'y entre.
4. **Le manuel** (`docs/help/en/tools/workspace-tools.md`) dit quels bancs sont hors du contrôle et pourquoi ; le gabarit d'un banc (`docs/regles/gabarits/banc.md`) dit qu'un banc neuf tient la règle n°4.
5. Les tables du §15.12 et de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 prennent le réglage neuf et le défaut final à la fusion du lot.
