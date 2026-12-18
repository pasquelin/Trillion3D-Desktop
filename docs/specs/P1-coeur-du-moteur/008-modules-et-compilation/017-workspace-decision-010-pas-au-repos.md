# workspace — amendement 10
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 10 (2026-11-20, validé par DEC-233)

Ce que l'implémentation de LT2b a précisé.

1. **Raison `c_compiler_missing` (§15.12).** `dev.target.check socle` refuse avant de compiler quand `CC_aarch64_linux_android` ou `AR_aarch64_linux_android` manque, avec cette raison, à côté de `target_missing`, et le même statut de sortie. Le contrôle est en Rust dans la commande, pas dans `tools/check.sh`, qui reste une liste d'étapes (A1). Le niveau d'API du compilateur de la CI (21, le plus bas des kits actuels) ne sert qu'à ce contrôle de compilation ; le niveau minimal d'un jeu exporté sera choisi par le design de l'export Android.
2. **Pression thermique sous Linux.** Elle prend la valeur 0 ou 1 sur l'échelle de macOS (0 à 4), et `dev.bench.thermal_pressure_limit` s'y applique tel quel. Sous macOS, une lecture qui échoue compte toujours comme « pas au repos ». Seul un système qui ne donne aucune source est « non lu ».
3. **Format des résultats.** Il reste `t3dd.bench-run.v1` : les champs `not_read`, `thermal_pressure_unread`, `thermal_pressure_read_with` et `thermal_zones` s'ajoutent, et rien n'est retiré.
4. **Verrou.** Le dossier temporaire du système suit `TMPDIR` sous macOS. Deux lancements avec des `TMPDIR` différents ne s'excluent donc pas par le verrou. La recherche des processus `xtask` et des programmes mesurés reste le second garde-fou. C'est écrit dans le manuel.
5. **Report : les processus et la charge hors macOS.** La liste des processus passe encore par `ps`, absent de Windows : la série y refuse avec `load_unreadable`. Sous Linux, le `%cpu` de `ps` est une moyenne sur toute la vie du processus. Les relevés `pmset`, `sysctl` et `sw_vers` sont propres à macOS. Une passe LT suivante lit les processus et la charge par `sysinfo`, déjà au workspace, sur tous les systèmes, avec une charge mesurée sur une fenêtre et non depuis le lancement.
6. **Report : `bench/prep-ordonnanceur`.** Son propre calcul « au repos » compte un niveau thermique vide comme « pas au repos ». Sa reprise lit `thermal_pressure_unread`. Elle se fait avec sa prochaine série.

