# Ce que `core-L1`, `core-L2` et `core-L0b` ont trouvé d'impossible ou d'absent

Spec : [`001-core-sommaire-et-validation.md`](../001-core-sommaire-et-validation.md) · amendement 1 de cette spec.

**Précision (2026-11-19, validé par DEC-227)** : ce que les lots `core-L1`,
`core-L2` et `core-L0b` ont trouvé d'impossible ou d'absent dans le design. Le statut et le bloc
« Validation » ne changent pas ; jusqu'à la validation de l'amendement, les lots touchés
attendent sur ces points.

| # | Ce qui n'allait pas | Ce qui change | Où |
|:--:|---------------------|---------------|----|
| 1 | `EngineError.field` nommait `FieldPath`, défini dans `t3dd_reflect`, au-dessus de `t3dd_base` | `FieldPath` descend dans `t3dd_base` : 32 octets, rangs écrits en entiers de longueur variable, au moins 6 pas de toute taille et jusqu'à 31 petits ; `FIELD_PATH_BYTES` = 31, constante nommée (invariant de structure, règle n°4) ; le sens des rangs reste à la réflexion, qui le réexporte (`ecs.md`, amendement 1) | §3.3, §4 |
| 2 | `details: Option<ErrorDetails>` : type défini nulle part ; `commandes.md` parlait d'un `DetailsRef`, défini nulle part non plus | plus de champ : les détails sont **les valeurs nommées du message** (clés = noms du gabarit) ; pour un message construit hors de la frame, sa liste de détails ; `hint` et `hint_command` passent dans le gabarit statique. `EngineError` = `{ code, message, field, retryable }`, 120 octets au plus, sous le seuil de 128 du lint `clippy::result_large_err` que le workspace refuse (`commandes.md`, amendement [`001-l-accord-avec-core-md-sur-engineerror`](../../007-commandes-et-pilotage/amendements/001-l-accord-avec-core-md-sur-engineerror.md)) | §3.3, §4 |
| 3 | `EncodedArgs` logeait des textes statiques dans des valeurs de 8 octets (un `&'static str` en fait 16), et l'historique du journal, en mots, aurait dû reconstruire des références, ce qui demande `unsafe` ; même chose pour le site dans l'en-tête | aucune référence dans des mots : un texte, statique ou non, est **copié** ; le site du journal prend un **rang** que lui donne le service, seul écrivain de l'historique, au premier rangement ; l'enregistrement de l'écrivain (dans son anneau, des valeurs Rust) garde la référence ; l'historique des modules porte le rang du module | §3.3, §3.4, §3.5, §3.6, §4 |
| 4 | le tampon de 104 octets n'avait pas de place pour l'étiquette de type de ses 13 valeurs | 12 places et un mot de 12 étiquettes de 4 bits (104 octets, 128 avec l'en-tête : inchangé) ; un texte de 95 octets au plus ; une erreur a 6 places (`MessageArgs`) | §3.3, §3.5 |
| 5 | `TransferCurve` (`t3dd_base`, écrit par `core-L1`) et `color::ColorCurve` (`t3dd_math`, écrit par `core-L2`) : deux noms, mêmes valeurs | `t3dd_base` possède le nom (`TransferCurve`, l'étiquette que porte `ColorSpace`) ; `t3dd_math` le réexporte et en donne les calculs (`TransferMath`) ; `t3dd_math` dépend désormais de `t3dd_base` (pas de boucle) | §3.1, §3.11.1, §3.13, §4, §14 (L2) |
| 6 | `sysctl` était réservée à macOS, `page_size` et `sysinfo` à Linux et Windows, alors que §3.14 lit la page et la mémoire sous iOS, iPadOS et Android (DEC-148) | `sysctl` sous `any(macos, ios, tvos, visionos)`, les systèmes d'Apple que la crate porte (pas watchOS, d'où le refus de `target_vendor = "apple"`) ; `page_size` et `sysinfo` sous `any(linux, android, windows)` ; §6.3 dit les colonnes « systèmes d'Apple » et « Linux, Android », et deux lectures à vérifier sur un appareil | §3.8, §6.3, §10 |
| 7 | les fonctions transcendantes sous `deterministic` renvoyaient à « la voie `libm` », que §10 refusait ; `core-L2` a écrit les siennes (1 à 3 ulp) | la crate `libm` 0.2.16 (MIT, sans dépendance, sans ses options), optionnelle, prise par l'option `deterministic` (pour glam par son option `libm`, et en direct) ; précision publiée par fonction, seuil 1 ulp en `f32` ; les fonctions écrites à la main sont retirées ; la clé s'écrit dans « Foundation » par `core-L0b` | §3.11.1, §3.11.2, §3.12, §10, §11, §12, §14 |
| 8 | le sens de la projection n'était pas écrit | repère droitier, y vers le haut, regard vers −z ; profondeur inversée sur [0, 1], 1 au plan proche, 0 à l'infini ; le sens vertical propre à chaque API graphique est à P2 | §3.11.2, §4, §12 |
| 9 | `joltc-sys` et `kira` sont dans `[workspace.dependencies]` sans design qui les cite ; le contrôle de LT1 les refusera | retirées par `core-L0b` (DEC-175 : les ponts Rust de Jolt ne sont pas repris ; DEC-185 : `kira` écartée) ; détail dans `workspace.md`, amendement [`001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target`](../../008-modules-et-compilation/amendements/001-corrections-de-la-pile-des-fichiers-de-lt1-et-de-dev-target.md) | §14 (L0b) |

Tests ajoutés (§12) : `engine_error_fits_under_the_large_error_threshold`,
`encoded_args_roundtrip_every_kind`, `text_arg_cut_at_char_boundary`, le refus à la compilation
d'un gabarit mal nommé, `field_path_capacity_and_text` (L1) ; `projection_convention_holds`,
`deterministic_transcendentals_error_published` (L2) ; `journal_history_resolves_site_by_rank` (L5).
Alternatives pesées : §11, six lignes marquées « amendement [`001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible`](001-ce-que-core-l1-core-l2-et-core-l0b-ont-trouve-d-impossible.md) ». Aucun `unsafe`, aucune
crate-frontière. Ce qui reste à vérifier : la lecture de la pression dans le bac à sable d'iOS et
d'Android (§6.3), et la taille de `ErrorMessage` (64 octets attendus, le test le dit sur chaque
cible).
