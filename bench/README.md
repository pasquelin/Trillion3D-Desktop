# Bancs

Chaque chiffre publié par le projet vient d'un banc de ce dossier. Aucun banc n'existe
encore : chaque chantier crée les siens.

## Règles

Détail : `docs/regles/05-criteres-chiffres.md` et `docs/regles/08-machine-de-reference.md`.

- Un banc = un dossier `bench/<nom>/` avec sa fiche `README.md` selon
  `docs/gabarits/banc.md`.
- Un banc se lance **par une commande**, sans interaction, et écrit un résultat **JSON**
  dans `bench/resultats/<P#>/<nom>.json`.
- Le résultat porte la machine, l'OS, le commit, la commande, la date, les paramètres et
  les métriques.
- **Un seul banc à la fois** sur la machine.
- Profil release au niveau de CPU de la machine ; médiane de plusieurs exécutions ;
  échauffement exclu.
- Les sorties brutes volumineuses vont dans `bench/resultats/brut/`, ignoré par git.

## Bancs prévus

Les noms sont ceux des briefs de chantier. Chaque design confirme ou ajuste.

| Banc | Chantier | Critère |
|------|:---:|---------|
| mesure du temps de build (outillage `xtask`) | P0 | C-1 |
| `alloc-frame` | P1 | C-2 |
| `ecs-scaling` | P1 | C-4 |
| `scene-immobile-cpu` | P1 | C-5 |
| `pipelines-chargement` | P2 | C-3 |
| `scene-immobile-gpu` | P2 | C-5 |
| `pacing` | P2 | C-6 |
| `latence` | P2 | C-7 |
| `rendu-1m-instances` | P3 | C-S1 |
| `cmp-objets-dynamiques` | P3, P5 | CMP-1 |
| `cmp-geometrie-massive` | P3, P10 | CMP-2 |
| `chargement-niveau` | P4 | C-S2 |
| `cook-incremental` | P4 | durée de recook |
| `physique-scaling` | P5 | C-4 |
| `cmp-traversee` | P4, P6 | CMP-3 |
| `iteration-code-de-jeu` | P7 | délai d'itération |
| `editeur-au-repos` | P8 | C-5 |
| `reseau-serveur` | P9 | coût serveur, bande passante |
| `rendu-avance` | P10 | coût GPU par système |

## Comparaison avec Unreal

Les bancs `cmp-*` décrivent leur scène assez précisément pour qu'elle soit reconstruite à
l'identique dans Unreal 5.8 : nombre d'objets, de triangles, de lumières, trajectoire de
caméra, résolution, durée. Les deux moteurs sont mesurés avec le même protocole, sur la
même machine.
