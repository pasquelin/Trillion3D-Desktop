# scene — préface des amendements
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

## 15. Amendements

Le mainteneur avait donné son accord le 2026-11-17 sur le commit `5c8df84` (DEC-125) ; le design a
changé ensuite, avant sa validation du 2026-11-19 (DEC-225). Ce qui a changé après `5c8df84`, dans
l'ordre (chaque passe a sa table au §13) :

| Date | Commit | Passe | Ce qui a changé |
|------|--------|-------|-----------------|
| 2026-11-18 | `d3aea84` | audit des bancs préparatoires (SC-1, SC-2) | deux chiffres corrigés, aucune décision changée |
| 2026-11-18 | `7f7faa4` et relectures de conformité | **DEC-136** (tout est multijoueur par défaut ; avec DEC-137, DEC-147, DEC-168, DEC-169) | §3.18 nouvelle : mêmes identités sur un serveur et chez un client, empreinte d'un document pour la connexion, chargement sur un serveur sans fenêtre (hôte `server`, liste des modules que l'hôte n'accueille pas, sans dépendance à `t3dd_module`), chargement d'une paire en pause (`scene.pair_running`), éditions et projections vers une paire en marche refusées, lots du nœud S4 d'origine service |
| 2026-11-18 | `502b202` et relecture de conformité | **seconde passe** (DEC-142 à DEC-184) | **DEC-143** : fusion à trois voies `scene.merge`, diff sémantique et pilote de fusion de git dès P1 (§3.19) ; **DEC-181** : temps des courbes en entiers, pistes (cible par identité, propriété, courbe), charge différée, métadonnées libres (§3.20, §3.21) ; **DEC-188** : un conflit de fusion gardé dans le fichier, table `[[merge_conflict]]`, refusé par `project.validate` ; DEC-154 : écrire du TOML 1.0, lire le 1.1 ; fichiers d'or, schéma des composants dans le projet, lien vers un asset par son identité, migration des seuls objets touchés, clé de source, clés réservées, texte non fiable, table des chemins par plateforme |
| 2026-11-18 | `920ae5c` | **troisième passe** (DEC-185 à DEC-218) | §3.22 nouvelle : cellules et écarts, projection pure d'une cellule, écrans en documents à clés de texte, piste de son, effets sauvés par leur graine, migration en mémoire, sauvegarde de partie, points d'accroche de l'éditeur |
| 2026-11-18 | `d1f8ce1` | **DEC-130** | Q-SC2 lue sans seuil de 10 % : grain de découpe au repli, 1 Mio |
| 2026-11-19 | (cette passe) | **passe de cohérence** ; DEC-219, **DEC-221** | `ryu` pour les `f32` de scène, `zmij` ailleurs ; `history.*` renvoyées à `commandes.md` §9.1 ; `zmij` et `memchr` dits retenus ; `task.*` ; règles 1, 2 et 7 relues avec DEC-130 ; question 12 |
| 2026-11-19 | (préparation à la validation) | **DEC-223** | points à trancher par la mesure, chacun avec son défaut, son banc et sa règle (§13) ; L1 et L10 n'attendent plus de banc ; courbe d'une piste en sous-table, pentes et poignées définies (§3.20) ; part de `memmem` à 4,7 % ; « machine de mesure » ; question 12 devenue le point L1, question B neuve, tranchée le même jour en (a) par DEC-224 |

