---
description: Contrôle de conformité du dépôt ou d'un fichier
argument-hint: [fichier ou dossier]
---

Cible : $ARGUMENTS

1. Lance `tools/check-conformite.sh` et rapporte son résultat.
2. Si une cible est donnée, confie sa relecture au sous-agent `conformite`. Sans cible,
   fais relire ce qui a changé depuis le dernier commit.
3. Rends la liste des écarts, du plus grave au moins grave : fichier, ligne, règle
   enfreinte, ce qui est attendu. Puis un verdict en une ligne.

Ne corrige rien : cette commande constate.
