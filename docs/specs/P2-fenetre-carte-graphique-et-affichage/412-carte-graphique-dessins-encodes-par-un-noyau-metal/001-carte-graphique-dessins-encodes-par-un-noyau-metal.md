# 412 — `noyaux-encodage-metal`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : un noyau écrit lui-même le tampon de commandes indirectes de Metal, avec le nombre de dessins calculé par la carte

## Où est la spec

Part de `noyaux-L1` (spec 333), reportée le 2026-12-21 parce que le pont Metal ne sait pas encore exposer un tel tampon à un noyau. La promesse est dans la spec de la carte graphique : §3.15 (noyaux partagés) et la table des appels indirects (`010-carte-graphique/`), « tampon de commandes indirectes encodé par un noyau, exécuté sur une plage écrite par le GPU ».

- **Dépend de** : `metal-pont-L2` (spec 391)
- **Fichiers** : à nommer au départ (`crates/t3dd_gpu_kernels`, `crates/t3dd_metal_bridge`, `crates/t3dd_gpu_metal`)
- **Essais** : le nombre de dessins écrit par la carte est celui exécuté ; zéro dessin n'exécute rien ; un nombre au-delà du maximum est borné et compté
- **Critère de fin** : ces essais joués sur la carte, l'étape `sealed-draw`, relecture complète et conformité

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
