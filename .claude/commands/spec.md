---
description: Relit ou complète une spec
argument-hint: <systeme> [points à lever]
---

Spec et points à traiter : $ARGUMENTS

Confie le travail au sous-agent `architecte`, avec cette consigne :

> Reprends la spec de `docs/specs/P#-…/NNN-<systeme>/`. Lève les points demandés, ou à défaut
> les `[à vérifier]` et les lacunes de la section 15. Vérifie chaque fait dans une source publique
> avant de l'écrire. Corrige le texte de la spec partout où l'affirmation apparaît, et mets à jour
> sa section 15. N'écris rien d'autre.

Quand il a fini : lance `tools/check.sh conformity`, et
rapporte ce qui a été levé et ce qui reste ouvert.
