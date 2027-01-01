# 324 — `bench-prep-shaders-metal`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : la comparaison mesurée, sans GPU, des chaînes vers Metal admises (choix du mainteneur, 2026-12-21)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 1
- **Lot** : `bench-prep-shaders-metal`
- **Design** : `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (B-GPU-8)
- **Ce qu'il apporte à l'image** : le choix mesuré de la chaîne vers Metal, parmi les chaînes admises
- **Attend** : un agent de mesures ; la chaîne (4), par DXC, attend la question 7
- **Sans le mainteneur ?** : oui, tout de suite

## Ce que ce banc mesure

- Ce banc compare les chaînes sur ce qu'elles produisent sans GPU : temps de compilation, AIR (forme intermédiaire de Metal), nombre d'instructions, disposition des données.
- Il ne mesure pas la vitesse des shaders sur le GPU.
- **Choix du mainteneur (2026-12-21) :** la vitesse sur le GPU se mesure à la ligne 235 ([Shaders : Slang compilés pour Metal](../332-shaders-slang-compiles-pour-metal)), quand le moteur sait créer un pipeline. Ce banc ne la mesure pas.
- **Choix du mainteneur (2026-12-21) :** ce banc ne choisit pas la chaîne. Les chaînes admises restent jusqu'à la ligne 235, qui mesure leur vitesse sur le GPU, puis choisit. La vitesse réelle prime.

## Où en est ce banc (2026-12-24)

Le banc est écrit et GitHub le contrôle. Les comptes exacts sont faits. Les durées restent à mesurer sur le Mac.

| Point demandé | État |
|---------------|------|
| Chaînes (1), (2), (3) sur les mêmes sources | fait |
| Fonctions refusées, octets, instructions | fait, lu sur GitHub |
| Disposition scalaire | fait, lu sur GitHub |
| Shaders de tuile | fait : aucune des trois chaînes n'en écrit |
| Temps de compilation | écrit, **pas mesuré** : `bench/resultats/P3/prep-shaders-metal.json` n'existe pas |
| Chaîne (4), par DXIL | non mesurée : attend la question 7 |
| Couverture de rust-gpu | non mesurée : attend la question 5 |

Comptes exacts, au niveau `speed`, six sondes ensemble. Source : passage GitHub 51479232512 (contrôle `shader chains`, fichier `prep-shaders-metal-exact`), commit `fe3bf64db`, `slangc` 2026.24, `metal` 32023.883, `spirv-cross` au commit `9386697e`. Le Mac de mesure a un autre `metal` : ses comptes peuvent différer.

| Chaîne | Metal | Fonctions refusées | Octets | Instructions | Mêmes octets aux deux tours | Tampon | Bloc de données poussées |
|--------|-------|:--:|--:|--:|:--:|--:|--:|
| 1 | 3.1 | 0 | 39424 | 335 | **non** | 28 octets | **48 octets** |
| 1 | 4.0 | 0 | 40680 | 336 | **non** | 28 octets | **48 octets** |
| 2 | 3.1 | 0 | 32309 | 335 | oui | 28 octets | **48 octets** |
| 2 | 4.0 | 0 | 32853 | 336 | oui | 28 octets | **48 octets** |
| 3 | 3.1 | 0 | 31460 | 280 | oui | 28 octets | 28 octets |
| 3 | 4.0 | 0 | 31556 | 281 | oui | 28 octets | 28 octets |

- Les chaînes 1 et 2 donnent le même code AIR à `size` et à `speed`, pour chaque sonde. À `none`, il diffère.
- La chaîne 1 ne donne pas toujours les mêmes octets d'une compilation à l'autre (EX-4). Cause (demande 324) : `slangc` tire au sort le nom de ses deux fichiers de travail. La bibliothèque garde le nom du fichier de sortie à Metal 4.0. Elle garde celui du texte dès qu'une constante de spécialisation demande une fonction de départ (sonde `alu`). L'empreinte et l'identifiant de la bibliothèque changent avec eux ; le code ne change pas.
- Moins d'instructions ne prouve pas une vitesse plus grande : la ligne 235 mesure la vitesse.

## Rapport

Lot `bench-prep-shaders-metal`, fusionné le 2026-12-24. La spec n'est pas finie : la mesure des durées sur le Mac manque, et la ligne 234 reste au plan.

- **Relecture complète** : faite par un agent neuf, trois tours, le dernier sans défaut réel.
- **Conformité** : faite par un autre agent neuf. Le code tient la spec.
- **Contrôles** : GitHub vert sur macOS et Linux (passage 51525037628), et `shader chains` vert (passage 51525037617), tête `a3f1cb68e`.
- **Reste** : la mesure sur le Mac, d'environ 15 minutes ; la chaîne 4 et rust-gpu, après les questions 7 et 5.

Reprise du 2026-12-31, lot `shaders-metal` :

- Le code du banc est complet pour les chaînes admises. Rien n'a été ajouté au banc.
- Les questions 5 et 7 n'ont pas de réponse écrite dans le dépôt.
- Les durées ne sont pas mesurées : la machine était chargée. Commande : `cargo xtask call dev.bench.run --arg bench prep-shaders-metal`.
