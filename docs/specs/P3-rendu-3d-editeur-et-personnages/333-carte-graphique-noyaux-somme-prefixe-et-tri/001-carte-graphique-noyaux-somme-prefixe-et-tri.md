# 333 — `noyaux-L1`

- **Famille** : P3
- **État** : FAIT (fusionné le 2026-12-21)
- **Ce que c'est** : somme préfixe, tri, encodage des arguments (pour rendu-L2, pas pour la première image)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 4
- **Lot** : `noyaux-L1`
- **Design** : `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
- **Ce qu'il apporte à l'image** : somme préfixe, tri, encodage des arguments (pour `rendu-L2`, pas pour la première image)
- **Attend** : `gpu-L6` ; `shader-L1`
- **Sans le mainteneur ?** : oui

## Ce que le lot précise (texte de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15 muet sur ces points)

`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15 nomme les noyaux et dit « leur forme est fixée ici », sans la détailler. Le lot
`noyaux-L1` fixe la forme suivante, dans `crates/t3dd_gpu_kernels/` :

1. **Une seule source Slang**, `shaders/kernels.slang`, sept points d'entrée : `scan_reduce`,
   `scan_spine`, `scan_downsweep` (somme préfixe), `sort_count`, `sort_scatter` (tri),
   `args_mark`, `args_scatter` (compaction). Le tri et la compaction emploient les trois noyaux de
   la somme préfixe : une seule écriture de la somme.
2. **Aucun groupe n'attend un autre groupe.** Chaque somme est « réduire puis sommer » : un
   lancement réduit chaque tuile, un seul groupe somme les tuiles (par tours de 256 tuiles, avec
   sa retenue), un lancement écrit les sommes de chaque tuile ; une coupure entre chaque
   lancement. Raison : le décalage unique avec regard en arrière attend un drapeau posé par un
   autre groupe ; il demande une garantie de progrès entre groupes que Metal, Mali, Adreno et le
   web ne donnent pas (sources ci-dessous). Cela répond aussi à la demande R-PTC-5 (a) et (b) des
   particules : somme segmentée et tri par base, tous deux sans attente active.
3. **La somme préfixe** est exclusive, sur des mots de 32 bits, avec retour à zéro au-delà de
   32 bits. Avec un tampon de débuts de segment (un mot par élément, non nul au début), la somme
   repart de zéro à chaque début. Le total des éléments est écrit dans le premier mot de l'épine
   (avec des segments : le total du dernier segment).
   La somme peut se faire en place.
4. **Le tri par base** est stable et trie des clés de 32 bits sur leurs `key_bits` bits bas
   (1 à 32), 8 bits par passe ; la dernière passe lit seulement les bits qui restent sous
   `key_bits`, et les bits au-dessus ne comptent pas. Une valeur de 32 bits suit sa clé, ou aucune. Deux clés égales
   gardent leur ordre : une clé départagée par l'indice de naissance garde l'ordre de naissance
   (T-EFX-1). Le rang local de chaque clé se fait dans la mémoire du groupe, bit par bit, de façon
   stable. Le résultat est dans le premier tampon de chaque paire après un nombre pair de passes,
   dans le second sinon.
5. **La compaction** lit des enregistrements neutres de cinq mots (pipeline, puis les quatre mots
   d'un dessin, de même forme dans les trois API). Elle garde, dans leur ordre, ceux dont le
   pipeline est sous la borne de la liste et qui dessinent des sommets et des instances. Elle
   écrit les dessins gardés, le pipeline de chacun (au choix), leur nombre (le compte d'un dessin
   indirect à compte) et, au choix, des zéros dans chaque case au-delà. Un enregistrement dont le
   pipeline dépasse la borne est **laissé de côté**, au lieu de devenir une séquence vide : rien ne
   se dessine avec un autre pipeline, comme le §3.15 l'exige. Les cases au-delà, mises à zéro,
   portent le pipeline 0 et des nombres nuls : la séquence vide du §3.15. La forme propre aux
   commandes générées de Vulkan reste au lot de Vulkan qui les exécute.
6. **Aucune lecture vers le processeur.** Un compte écrit par la carte se lit par les noyaux
   eux-mêmes ; les lancements couvrent la capacité ; les groupes au-delà du compte ne font rien.
7. **La mémoire d'un groupe** est un seul tableau de 3 328 mots (13 312 octets), que chaque noyau
   découpe de la même façon : le code que Slang écrit pour Metal déclare chaque tableau du module
   dans chaque noyau. 13 312 octets restent sous les 16 384 octets du plus petit appareil de
   Vulkan et du web.
8. **Les tuiles** couvrent deux axes de lancement, au plus 65 535 groupes par axe, le plancher de
   Direct3D 12, de Vulkan et du web : la couche ne lit pas cette limite (`GpuLimits` ne la porte
   pas). Le lot vérifie seulement `max_group_threads` ≥ 256 (`check_limits`).
9. **Bibliothèque, pas module** (comme `t3dd_geometry`) : ni commande, ni réglage, ni état. Celui
   qui enregistre un noyau donne ses tampons et ses comptes, avec ses réglages chez lui. Les tailles
   (256 fils, 4 éléments par fil, 8 bits par passe) sont des constantes de l'artefact, nommées
   « Fixed (format) » et vérifiées contre la source Slang par un essai : les changer recompile les
   noyaux. Elles deviendront des variantes de la compilation des shaders (`shader-build-L1`).
10. **L'artefact** vient du paquet du moteur, scellé comme tout artefact (§3.14) : l'appelant fait
    le pipeline de chaque noyau par `pipeline_desc` et les donne en `KernelPipelines`. La crate
    n'embarque aucun octet. Tant que `shader-build-L1` n'est pas fait, seul le sceau des shaders
    d'essai (`dev.test_shaders.generate`) compile `shaders/kernels.slang`, pour les essais.

**Précision de réalisation (`rendu-L2`, 2026-12-24) : les recettes et l'encodage à sa place.**

11. **La crate porte ses recettes.** `shaders/manifest.toml` déclare une recette par noyau,
    `gpu_kernels.<fonction>`, et la structure partagée `KernelPush`. `shader_build.bindings.generate`
    en tire `src/shaders/generated.rs`. `Kernel::recipe` donne la recette d'un noyau.
12. **Qui enregistre un noyau demande sa recette au module `shader`**, avec les siennes. La somme
    préfixe n'a besoin que de ses trois pipelines : `ScanPipelines`.
13. **Le bloc de données poussées compte vingt mots** (80 octets), dont trois en réserve : un bloc de
    constantes se range par quatre mots. La source lit les tampons par `t3dd_binding.slang`, comme
    tout shader du moteur.
14. **Un huitième noyau, `args_encode`.** Il écrit chaque enregistrement neutre comme le dessin de sa
    propre place, et des zéros pour celui qui ne se dessine pas. Le processeur dessine alors
    toujours les mêmes places, chacune avec son pipeline. La compaction, elle, change les places :
    elle demande un dessin indirect à compte et un pipeline par case.
15. **Les essais sur la carte** compilent `tests/shaders/kernels.slang`, qui inclut la source du moteur.
    Le défaut de `dev.test_shaders.sources` nomme ce dossier.
16. **Une seule tuile, un seul lancement.** Quand 1 024 éléments au plus sont à sommer,
    `record_scan` enregistre seulement `scan_downsweep`, sans coupure. Rien ne précède la tuile : elle ne
    lit pas l'épine, et y écrit le total. Le tri et la compaction en profitent aussi.
17. **Le total est au premier mot de l'épine**, le même pour tout plan. Une passe peut donc sommer
    moins d'éléments que la place, sans que ses lecteurs changent.

| Essai ajouté | Ce qu'il prouve | Défaut à voir en échec |
|--------------|-----------------|------------------------|
| `encoding_matches_the_processor` | chaque dessin est à la place de son enregistrement, des zéros ailleurs | un enregistrement qui ne dessine rien laissé avec les mots d'une image d'avant |
| `one_tile_is_summed_by_one_dispatch` | une tuile se somme seule, dans une épine qui garde un ancien contenu ; aucun élément donne un total nul | la somme d'avant lue dans l'épine ; le total laissé au lancement absent |
| `encoding_keeps_each_draw_at_the_place_of_its_record` | la référence sur le processeur, sur un cas écrit à la main | les dessins gardés rangés aux premières places |

## Essais du lot

| Essai | Ce qu'il prouve | Défaut vu en échec |
|-------|-----------------|--------------------|
| `prefix_sum_matches_the_processor` | 307 277 éléments (plus d'un tour de l'épine), mots assez grands pour déborder : les sommes et le total de la carte sont ceux du processeur | la retenue de l'épine d'un tour à l'autre oubliée |
| `segmented_prefix_sum_matches_the_processor` | somme segmentée en place, compte écrit sur la carte sous la capacité : sommes du processeur, éléments au-delà intacts | l'épine qui oublie qu'un segment commence dans une tuile |
| `radix_sort_matches_the_processor` | clés de 24 bits très répétées avec leur rang (trois passes, second tampon), clés de 20 bits sous des bits qui varient (dernière passe de 4 bits), puis clés seules de 32 bits (quatre passes) : ordre du tri stable du processeur | les uns d'un bit du tri local placés à l'envers ; la dernière passe qui trie aussi les 4 bits au-dessus des 20 |
| `compaction_matches_the_processor` | enregistrements hors borne ou vides, compte écrit sur la carte : dessins, pipelines, compte et zéros du processeur | un enregistrement hors borne gardé |
| `recording_allocates_nothing_once_warm` | l'enregistrement des trois noyaux n'alloue rien une fois chaud | le bloc de données poussées copié dans un `Vec` |
| `format_follows_its_slang_source` | constantes (mots de l'épine par tuile compris) et bloc de données poussées (17 mots) identiques à la source Slang | deux champs du bloc échangés |

Les essais sur la carte suivent la règle des autres essais scellés : ignorés par défaut, joués
par l'étape `sealed-draw` de `tools/check.sh`, « skipped » sans paquet ou sans carte. Le lot
ajoute `crates/t3dd_gpu_kernels/shaders` au défaut de `dev.test_shaders.sources` et
`t3dd_gpu_kernels` à la liste `sealed_crates` de `tools/check.sh`. Aucun essai ne lit l'horloge :
les attentes passent par `ServedCard`, bornées par `TEST_WAIT_LIMIT`.

**Les aides communes des essais scellés** (précision du 2026-12-22, demande 109). Elles vivent une
seule fois, dans `t3dd_gpu::conformance`. Elles restent derrière l'option `conformance`, hors du livré.

| Aide | Ce qu'elle donne |
|------|------------------|
| `SealedPackage` | le paquet scellé : sa table, sa signature, un artefact par son nom avec son rang, sa vérification |
| `ServedCard` | un appareil servi à la main : tampons, textures, vues, pipelines, soumissions, relectures |

- `for_a_test` ouvre chacune pour un essai : elle dit « skipped » sans paquet ou sans carte.
- La suite de conformité, les noyaux, la passe finale et le module des shaders s'en servent.
- Un essai scellé neuf les prend. Il n'écrit jamais sa propre lecture du paquet.
- Seule exception : les essais de `t3dd_metal_bridge`. Cette crate est sous `t3dd_gpu` et ne la voit pas.
- Les tirages viennent de `t3dd_base::test_support::Draws`.

## État de l'art vérifié sur internet (DEC-313, lu le 2026-12-21)

| Technique | Source | Retenue ? |
|-----------|--------|-----------|
| Somme préfixe en un passage, regard en arrière découplé (~2n mouvements) | Merrill, Garland, *Single-pass Parallel Prefix Scan with Decoupled Look-back*, NVIDIA, 2016, https://research.nvidia.com/publication/2016-03_single-pass-parallel-prefix-scan-decoupled-look-back | non : elle attend un autre groupe, donc une garantie de progrès vers l'avant |
| Tri par base en un passage par chiffre, « Onesweep » (~2n au lieu de ~3n par chiffre, 8 bits par passe) | Adinets, Merrill, *Onesweep: A Faster Least Significant Digit Radix Sort for GPUs*, 2022, https://arxiv.org/abs/2206.01784 | les 8 bits par passe oui ; le passage unique non (même regard en arrière) |
| Le regard en arrière dépend d'une garantie de progrès ; Vulkan n'en donne aucune ; Metal hors de portée | Levien, *Prefix sum on portable compute shaders*, 2021, https://raphlinus.github.io/gpu/2021/11/17/prefix-sum-portable.html | oui : raison du choix « réduire puis sommer » |
| « Decoupled Fallback » : le groupe qui attend trop refait lui-même la réduction ; prometteur sur Apple M, suite dans Vello | Smith, `GPUPrefixSums`, https://github.com/b0nes164/GPUPrefixSums (README, 2024-09-22) | non dans ce lot : il demande des atomiques ordonnées entre groupes ; une variante à mesurer plus tard |
| `DeviceRadixSort` (réduire puis sommer) à préférer à `OneSweep` quand la portabilité compte | Smith, `GPUSorting`, https://github.com/b0nes164/GPUSorting | oui |
| Slang vers Metal : table des types de ressources, aucun type de tampon de commandes indirectes | Slang, *Metal-Specific Functionalities*, https://github.com/shader-slang/slang/blob/master/docs/user-guide/a2-02-metal-target-specific.md | constat : voir « Promesses reportées, non retirées » |

## Les choix de ce lot

| Point | Choix de ce lot |
|-------|-----------------|
| tri par base | 8 bits par passe : 4 passes, deux fois moins de lectures et d'écritures des clés |
| nombre de clés | le compte peut venir de la carte, sans aller-retour |
| répartition | un groupe par tuile, sur deux axes : toute la carte travaille |
| vidage des décalages | aucun lancement : le comptage écrit chaque case de la table |
| paramètres | un bloc de données poussées, rien d'alloué |
| noyaux communs | somme segmentée et compaction d'arguments, une seule écriture |

Mesure qui le dira : B-GPU-6 (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §11), non mesurée ici.

## Promesses reportées, non retirées

- **L'encodage d'un tampon de commandes indirectes de Metal (niveau 1)** n'est pas écrit dans ce
  lot. La promesse du §3.15 reste entière : un noyau commun l'encode, écrit une fois en Slang.
  Elle est reportée à un lot après `metal-pont-L2`, qui donne à la frontière la remise à zéro de
  F16q. Slang ne donne aujourd'hui aucun type pour ce tampon dans sa sortie Metal (source
  ci-dessus) : ce lot le dira et choisira sa voie.
- **Le remplissage**, nommé au §3.15, n'est pas dans la ligne du lot (`043`, « `noyaux-L1` ») :
  pas écrit ici. La promesse reste ; un lot suivant l'écrit.

## Rapport

Lot `noyaux-L1`, fusionné le 2026-12-21.

- **Fait** : les noyaux de somme préfixe, de tri par base et de compaction d'arguments indirects.
- **Relecture complète et conformité** : relu et conforme. L'encodage des commandes indirectes de Metal par un noyau part dans la spec 412 : il attend `metal-pont-L2`. La promesse reste.
- **Contrôle complet des lots réunis du 2026-12-21 (nuit)** : toutes les étapes passent ; quatre essais ou listes corrigés à la réunion, puis relancés.
