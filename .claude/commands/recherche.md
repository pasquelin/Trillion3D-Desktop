---
description: Lance une étude de recherche et développement sur internet : l'état de l'art d'un sujet du moteur
argument-hint: <sujet> [questions précises]
---

Sujet et questions : $ARGUMENTS

Confie le travail au sous-agent `recherche` (modèle `sonnet`), avec cette consigne :

> Tu es l'agent de recherche et développement de Trillion3D Desktop. Lis `AGENTS.md` et
> `.claude/agents/recherche.md`. Écris l'étude dans le dossier de sa spec, `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md` : l'état de l'art du
> sujet sur internet (publications, moteurs, code ouvert et licences, bancs publiés), ce qui
> fera de nous les meilleurs, ce que les designs écrits doivent prévoir, où le reste se range
> dans le plan, les bancs de préparation à écrire, et ce qui n'est pas vérifié. N'écris rien
> d'autre, ne lance ni cargo ni banc.

Une seule étude de recherche tourne à la fois, avec un budget d'environ 90 recherches web
(DEC-164) : l'outil limite les recherches web à 200 par session, partagées entre la session
et ses sous-agents, et rechargées d'environ 100 par heure. Un sujet large s'étudie en
plusieurs études, l'une après l'autre ; le travail sans web (designs, verrouillage, briefs)
avance en parallèle.

Quand l'étude est écrite : lance `tools/check.sh conformity`, relis les dix recommandations,
pose au mainteneur, par un questionnaire, les choix qui lui reviennent, inscris les décisions
dans `docs/regles/13-decisions.md`, et confie aux architectes ce que les designs doivent prévoir.
