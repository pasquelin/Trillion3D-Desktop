# presentation — 14. Découpage en lots (partie 4/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

**Le premier résultat visible : une fenêtre qui montre une image.** Il faut, dans l'ordre, et rien
d'autre :

1. **la porte de P1** (DEC-242), et de P1 ce que la table ci-dessus nomme pour `entrees-L1`,
   `fenetre-L1`, `presentation-L1` (`t3dd_module`, `t3dd_command`, `t3dd_settings`,
   `t3dd_collections`, `t3dd_tasks`, `t3dd_frame`), fusionné ;
2. **la remise du fil principal** : l'amendement de `core.md` écrit par l'agent qui conduit
   (§13.6), puis **codé dans la façade** `t3dd_engine`, par `core-L7b` ou par le lot de P2 que
   l'agent qui conduit ajoute pour cela (`facade-fil-principal`, §13.6) ;
3. de `gpu.md` : `metal-pont-L1` (déjà lancé, DEC-242), `gpu-L1`, `gpu-L2`, `gpu-L3`, `gpu-L4`,
   `metal-L1` (son §14, « Le premier aperçu »), dont la possession partagée du cœur de l'appareil
   par ses surfaces (amendement [`005-le-contrat-des-modules-repris`](amendements/005-le-contrat-des-modules-repris.md), ligne 6, P194, portée par `metal-pont-L1` et `gpu-L4`) ;
4. de ce design : `entrees-L1`, puis `fenetre-L1`, puis `presentation-L1`, puis `exemple-L1` ;
5. **avant `gpu-L3`, deux amendements écrits par l'agent qui conduit puis codés** (DEC-245 (e),
   DEC-246 (g)) : la tâche d'amorçage par worker d'`ordonnanceur.md` (avec la réserve de
   libération de chaque fil) et la route de la demande d'image du système de `frame.md` (son
   amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md), point 91, écrit ; codé par le lot `frame-demande-image`) ; ce sont des étapes du
   chemin, codées par les lots que l'agent qui conduit nomme dans `002-table-des-lots.md`.

Onze lots nommés (quatre de ce design, six de `gpu.md`, un de la façade), plus le code de ces deux
amendements ; **rien d'autre de ce design**. **Aucun shader requis** :
la mire entre dans la couche par le chemin `copy`. Les lots `vulkan-L1` et `d3d12-L1` de `gpu.md`
donnent la même fenêtre sous Linux et Windows, vérifiée en CI hors écran, avec `presentation-L1`
sans changement. Aucune crate-frontière de ce design n'est sur ce chemin.

**Comptes des lots** : 25, inchangé par la troisième conformité (cinq pour les entrées, `entrees-gameinput` par le amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), deux pour la fenêtre, cinq pour la
présentation, trois pour l'exemple, trois pour les bancs, un pour les outils des fabricants, deux pour
le module `xr`, `xr-L2` par le amendement [`002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien`](amendements/002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien.md), quatre pour les crates-frontière). `entrees-gameinput`
n'est pas sur le chemin de la première fenêtre.

