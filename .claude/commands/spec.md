---
description: Relit ou complète une spec de lecture de l'app de référence
argument-hint: <systeme> [points à lever]
---

Spec et points à traiter : $ARGUMENTS

Confie le travail au sous-agent `lecteur-spec`, avec cette consigne :

> Reprends la spec `docs/specs/<systeme>.md` et sa trace locale
> `.ue-ref/lecture/<systeme>.md`. Lève les points demandés, ou à défaut les `[à vérifier]`
> et les lacunes de la section 15. Vérifie chaque fait dans le source avant de l'écrire.
> Amende la spec partout où l'affirmation apparaît, mets à jour sa section 15 et la
> trace. N'écris rien d'autre.

Quand il a fini : lance `cargo xtask call dev.spec_index.generate` puis `tools/check.sh conformity`, et
rapporte ce qui a été levé et ce qui reste ouvert.
