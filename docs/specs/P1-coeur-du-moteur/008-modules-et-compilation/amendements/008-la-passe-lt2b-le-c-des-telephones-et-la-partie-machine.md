# La passe LT2b : le C des téléphones et la partie machine portable

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 8 de cette spec.

**La passe LT2b.** LT3 attend `commandes-L1` et `commandes-L2`. Les deux reports qui doivent être faits avant la CI de la porte de P1 forment donc une passe à part, LT2b, qui ne dépend que de LT2. Elle possède les fichiers qu'elle touche parmi ceux de LT : `.github/workflows/ci.yml`, `xtask/**` (la commande des cibles et ses commentaires), `tools/check.sh`, et la partie « machine » de `bench/shared/**` avec ses fiches et le manuel.

1. **Le C des téléphones** : le amendement [`007-le-c-des-cibles-de-telephone-dans-la-ci`](007-le-c-des-cibles-de-telephone-dans-la-ci.md), tel qu'écrit.
2. **La partie machine de `bench-runner`, portable (amendement [`006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers`](006-conformite-de-lt2-statuts-fil-de-surveillance-fichiers.md), point 4 ; DEC-148)** :
   - **le verrou** est dans le dossier temporaire que donne le système (`std::env::temp_dir()`), et non plus dans `/tmp` ;
   - **la date** d'un résultat est écrite en Rust, en UTC et au format RFC 3339, par une seule fonction de `bench/shared`, sans le programme `date` ni nouvelle dépendance ;
   - **la pression thermique** se lit sous Linux. Pour chaque zone de `/sys/class/thermal`, la température est comparée à son point de déclenchement `passive` le plus bas : une zone qui l'atteint met la machine sous pression. Une machine sans zone lisible donne « non lue ». Sous Windows, la pression est « non lue ». Une pression non lue ne compte pas comme « pas au repos » : le résultat dit qu'elle n'a pas été lue, sur quel système, et la série part. macOS ne change pas.
3. **Les tests** : la date est vérifiée contre des instants connus (dont un 29 février et la fin d'une année) ; la lecture Linux est vérifiée sur une arborescence d'essai écrite dans un dossier temporaire ; le verrou est vérifié dans le dossier temporaire du système.
