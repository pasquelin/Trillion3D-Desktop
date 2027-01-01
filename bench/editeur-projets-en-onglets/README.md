# Banc — editeur-projets-en-onglets

| | |
|---|---|
| **Critères couverts** | Plusieurs projets ouverts ne coûtent rien aux images ; la durée d'un retour à un onglet ; la mémoire par projet (`docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md`, « Mesures ») |
| **Chantier d'introduction** | P3b (issue 2 : la fenêtre des projets) |
| **Commande** | `cargo run --locked --manifest-path bench/editeur-projets-en-onglets/Cargo.toml --target-dir target/bench/editeur-projets-en-onglets -- [--trial] [--output <fichier>]`, depuis la racine du dépôt |
| **Sortie** | `bench/resultats/P3b/editeur-projets-en-onglets.json` |
| **Durée** | le build de l'éditeur en release, puis trois lancements : 25 s, 25 s et 60 s |
| **État** | non mesuré |

## Ce que le banc mesure

- Le coût d'une image, la vue en mouvement : un seul projet ouvert, puis les mêmes images avec les
  autres projets gardés dans leurs onglets. Un seul moteur tourne dans les deux cas.
- La durée d'un retour à un onglet : de la commande au moteur qui sert le projet, puis à la première
  image.
- La mémoire que les étiquettes de l'éditeur comptent, à chaque projet ouvert de plus.

Le banc ne lit pas le temps de la carte graphique. Le panneau des statistiques de l'éditeur le montre.

## Scène ou charge

L'éditeur avec son projet d'exemple et ses réglages par défaut, en plein écran du système. Chaque
onglet ouvre une copie neuve du projet d'exemple, faite dans le dossier brut du banc.

## Protocole

- **Build** : `cargo build --release --locked -p t3dd_editor`, au niveau de CPU de la machine, avec le
  profil `release` épinglé (`bench_runner::PINNED_RELEASE`). Le résultat écrit la ligne qui le refait
  (`build.replay`).
- **Machine** : sur secteur, applications fermées, au calme, un seul banc à la fois. La charge et
  l'état thermique sont relevés avant et après chaque lancement (`machine_not_at_rest`).
- **Lancements**, dans cet ordre, chacun avec `--full-screen --events-log <brut>/<nom>.txt` :
  1. `one_project` : `--seconds <settle_s + images_s> --spin <angle> --returns 0` ;
  2. `projects_in_tabs` : le même, avec un `--tab <dossier>` par onglet et `--returns 1`, qui ramène au
     projet du départ ;
  3. `returns` : `--seconds <returns_s>`, les mêmes `--tab` et `--returns <returns>`.
- **Données de la personne** : `--returns` les laisse de côté. L'éditeur ne lit ni n'écrit ses projets
  récents, ses places de fenêtres, ses raccourcis et ses copies de secours. Il lit ses réglages :
  mesure avec les réglages par défaut.
- **Échauffement** : les `settle_s` premières secondes restent hors des images mesurées. Un onglet servi
  plus tard fait échouer le banc.
- **Retours manquants** : si l'éditeur se ferme avant le dernier retour, le banc échoue et le dit.

## Réglages

| Réglage | Variable | Défaut | Rôle |
|---------|----------|--------|------|
| `bench.editeur_projets_en_onglets.tabs` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_TABS` | 3 | onglets ouverts à côté du projet du départ (1 au moins) |
| `bench.editeur_projets_en_onglets.returns` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS` | 20 | retours mesurés (1 au moins) |
| `bench.editeur_projets_en_onglets.returns_s` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_RETURNS_S` | 60 | secondes laissées aux ouvertures et aux retours |
| `bench.editeur_projets_en_onglets.settle_s` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_SETTLE_S` | 15 | secondes laissées hors des images mesurées |
| `bench.editeur_projets_en_onglets.images_s` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_IMAGES_S` | 10 | secondes d'images mesurées |
| `bench.editeur_projets_en_onglets.spin_milliradians` | `T3DD_EDITEUR_PROJETS_EN_ONGLETS_SPIN_MILLIRADIANS` | 10 | tour de la caméra à chaque image |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `launches.one_project.figures.work_ms`, `launches.projects_in_tabs.figures.work_ms` | ms | travail d'une image sur le fil principal, du journal |
| `….cadence` | ms | écarts entre deux images montrées par l'écran |
| `….share_skipped` | part | images remplacées avant d'être montrées |
| `launches.returns.figures.return_ms` | ms | de la commande qui montre l'onglet au moteur qui sert son projet |
| `….return_to_first_image_ms` | ms | de la même commande à la première image remise après |
| `….memory_as_projects_open` | octets | mémoire comptée par les étiquettes, à chaque onglet ouvert |
| `….memory_after_the_returns` | octets | la même, après le dernier retour |

## Format du résultat

L'enveloppe de `bench/shared` (machine, système, commit, commande, date, réglages, conditions), puis
`build` et `launches` : un objet par lancement, avec ses chiffres, ses lignes de fin et
`machine_not_at_rest`.

## Seuils

Aucun seuil n'est fixé. La première mesure au calme donne de quoi en proposer un. Le banc échoue
seulement quand il ne peut pas lire ses chiffres.

## Pièges connus

- **Synchronisation** : un écran éteint, verrouillé ou couvert ne montre rien. Il faut une session
  ouverte, la fenêtre devant.
- **Cadence de l'écran** : le travail d'une image (`work_ms`) se compare entre les deux lancements. Les
  images par seconde ne dépassent jamais celles de l'écran.
- **Première image d'un retour** : un retour suivi trop vite du suivant n'a pas d'image à lui. Il n'est
  pas compté dans `return_to_first_image_ms`, dont le nombre est écrit.
