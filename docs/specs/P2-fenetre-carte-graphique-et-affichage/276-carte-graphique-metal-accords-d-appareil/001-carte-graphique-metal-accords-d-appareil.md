# 276 — `gpu-metal-accords`

- **Famille** : P2
- **État** : FAIT
- **Ce que c'est** : P2

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Ordre** : 7
- **Lot** : `gpu-metal-accords` (neuf, 2026-12-04 : `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil` (archive), validé par DEC-233, lignes 1 à 3, 10 et 11 ; dans `t3dd_gpu` : la treizième méthode `reserve_image_pools`, appelée par `claim_image_cases`, et W' ramené aux cases prises ; `DeviceBackend::set_watch_slice` ; le réglage neuf `gpu.pools.image_cases` et la règle neuve de `gpu.pools.max_per_queue` ; `gpu.objects.table_chunk_slots` ; quatre réglages du §9 non déclarés (`gpu.readback.slots` attend son premier lecteur) ; `conformance::service_point` hors du module, `Stage` qui attend la résidence, le cas du remplissage d'un octet ; court, avant le second temps de `metal-L1`, sans `unsafe`, par exception dans les fichiers que nomme sa ligne 12)
- **Chantier** : P2
- **Ce qu'il attend** : la validation de l'ancien texte `020-le-second-temps-de-metal-l1-reserves-d-image-copies-reveil` (archive) (DEC-233, après sa conformité) ; rien d'ouvert dans le code
- **État** : **fusionné** (`9146621c8`)

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans l'ancien suivi des lots (archive))
