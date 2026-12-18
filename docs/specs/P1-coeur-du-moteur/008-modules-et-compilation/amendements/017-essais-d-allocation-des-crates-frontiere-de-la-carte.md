# Essais d'allocation des crates-frontière de la carte graphique

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 17 de cette spec.

Demandé par `gpu.md` amendement [`002-ce-que-la-premiere-partie-de-metal-pont-l1`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/amendements/002-ce-que-la-premiere-partie-de-metal-pont-l1.md) (ligne 23, §13.6 ; DEC-246 (f) et (g)) : les crates-frontière de la
carte graphique prouvent « zéro allocation sur le chemin d'une image » par des essais qui comptent les
allocations, et ces essais ne peuvent pas tourner avec les assertions de mise au point : la
bibliothèque qui parle à la carte y vérifie chaque message, et cette vérification alloue.

1. **Une étape de plus dans `tools/check.sh` : `bridge-alloc`**, par défaut. Elle lance les essais
   d'allocation des crates-frontière sous un profil à elle, `bridge-alloc`, déclaré dans le
   `Cargo.toml` de l'espace de travail : le profil des essais, sans les assertions de mise au point.
   Les essais ordinaires (`test`, `test-all-features`) gardent ces assertions : chaque message envoyé
   à la carte y reste vérifié. La table des étapes du §15.8 gagne la ligne : `bridge-alloc`, défaut,
   « les essais d'allocation des crates-frontière, profil `bridge-alloc` », job « lints, tests,
   documentation (trois systèmes) ».
2. **Sans carte, l'étape ne prouve rien et le dit** : ses essais qui demandent un appareil disent
   « skipped » et l'étape passe. C'est le cas des machines hébergées de la CI. **La preuve est tenue
   par le contrôle complet d'avant fusion, sur une machine qui a une carte**, et le rapport de chaque
   lot d'une crate-frontière dit sur quelle machine elle a été tenue. Une étape qui passerait sans
   avoir rien lancé sur une machine qui a une carte est un défaut : l'étape dit combien d'essais ont
   tourné et combien ont été sautés.
3. **Qui écrit quoi.** L'étape de `tools/check.sh` et le profil du `Cargo.toml` racine : la seconde
   partie de `metal-pont-L1` (P2), en dernier, dans un commit à part, après la fusion de `core-LT5`
   qui tient ce script. La ligne de `.github/workflows/ci.yml` et la ligne de `--help` vérifiée par
   les essais de l'outil : `levee-tooling`, qui possède ces deux fichiers après `core-LT5` ; si
   `metal-pont-L1` fusionne après `levee-tooling`, il écrit aussi la ligne de la CI, dans le même
   commit que l'étape.
4. Aucun coût pour qui ne touche pas une crate-frontière : l'étape ne construit que ces crates, et
   seulement leurs essais d'allocation.
