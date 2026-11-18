---
description: Lance une étude de recherche et développement sur internet : l'état de l'art d'un sujet du moteur
argument-hint: <sujet> [questions précises]
---

Sujet et questions : $ARGUMENTS

Confie le travail au sous-agent `recherche` (modèle `sonnet`), avec cette consigne :

> Tu es l'agent de recherche et développement de Trillion3D Desktop. Lis `AGENTS.md` et
> `docs/agents/recherche.md`. Écris `docs/references/etude-<sujet>.md` : l'état de l'art du
> sujet sur internet (publications, moteurs, code ouvert et licences, bancs publiés), ce qui
> fera de nous les meilleurs, ce que les designs écrits doivent prévoir, où le reste se range
> dans le plan, les bancs de préparation à écrire, et ce qui n'est pas vérifié. N'écris rien
> d'autre, ne lance ni cargo ni banc.

Un sujet large se découpe : un agent par sous-sujet (cinq au plus en même temps, DEC-106),
puis un agent `sonnet` réunit les rapports en une seule étude.

Quand l'étude est écrite : lance `tools/check-conformite.sh`, relis les dix recommandations,
pose au mainteneur, par un questionnaire, les choix qui lui reviennent, inscris les décisions
dans `docs/plan/decisions.md`, et confie aux architectes ce que les designs doivent prévoir.
