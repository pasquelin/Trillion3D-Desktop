# 382 — La photo complète du monde (proposition)

- **Famille** : P1
- **État** : PROPOSITION, à relire. Rien de ce texte n'est codé.
- **Complète** : `004-monde-entites-et-composants` §3.17.2, §3.22.6, §4, §9, précisions 32.2, 75.8, 75.16 et 75.17. Aucune promesse de ces textes n'est retirée.

## 1. Pourquoi ce texte

Les textes validés disent ce que la photo complète rend : `World::capture_full`, `World::restore_full`, les quatre commandes `world.rollback.photo.*`, les mêmes handles, aucune allocation une fois la réserve prise. Ils laissent six points ouverts. Chacun change le code. Ce texte propose une réponse à chacun.

| Point ouvert | Ce que le texte validé dit | Ce qui manque |
|--------------|----------------------------|---------------|
| index repris | « les index des entités suivies sont ceux de la photo » | que faire quand une autre entité tient cet index, ou l'a tenu depuis |
| liens | rien | les paires de liens dans la photo |
| valeurs qui portent un texte | « bloc par bloc », sans allocation | un type qui n'est pas `Copy` |
| retour après une photo | « mêmes handles » | la fenêtre du retour par pas, ouverte au même moment |
| photos gardées par commande | borne « à vérifier au départ du lot » (32.2) | ce que fait `create` à la borne |
| photo prise dans un monde qui a changé depuis | rien | types regelés, autre portée, autre monde |

## 2. Ce que la photo contient

1. Les entités suivies, chacune avec son handle et son archétype, dans l'ordre des lignes.
2. Pour chaque type des archétypes de ces entités, toutes ses valeurs, avec le commutateur de la ligne. Les types non prédits y sont aussi : une entité détruite depuis revient entière.
3. Les valeurs des types à clé de ces entités.
4. Les paires de liens dont un bout est suivi, avec leur valeur et leur ordre.
5. Les ressources `predicted`, copiées par la fonction de leur déclaration.
6. Le pas, l'identité du monde, la marque des types gelés et la portée.

Sous l'option `full-photo` sans `rollback`, toutes les entités sont suivies. Les types gardés sont ceux qui ont au moins un champ `saved`. Un type sans champ `saved` garde sa valeur présente ; une entité ramenée le reçoit à sa valeur par défaut.

**La copie.** Un type `Clone` se copie bloc par bloc, par une fonction compilée pour lui, posée dans `ComponentOps` sous `full-photo`. Un type qui n'est pas `Clone` passe par la réflexion, ligne par ligne. Un texte ou une liste réemploie la place de la photo précédente (`DetachedColumn::assign_reflected`). Un type `predicted` est toujours `Copy` : sa photo n'alloue jamais une fois la réserve prise, comme promis. Un texte ou une liste, gardé en plus, n'alloue que s'il grandit.

## 3. Ce que la remise fait

Dans cet ordre, après toutes les vérifications :

1. fermer la fenêtre du retour par pas, si elle est ouverte ;
2. retirer les entités suivies nées depuis la photo ;
3. ramener les entités de la photo qui ne sont plus au monde ;
4. remettre les composants ajoutés ou retirés, puis toutes les valeurs, les commutateurs, les liens et les ressources ;
5. prévenir les observateurs une seule fois ;
6. rouvrir la fenêtre. Son plancher est l'état remis.

Une valeur d'un type **non** prédit d'une entité restée au monde ne change pas, comme au retour par pas. Chaque ligne remise est marquée : la publication et la réplication la voient.

### 3.1 L'index repris

Une entité de la photo est détruite ; son index est libéré, puis donné à une autre. Trois cas :

| Qui tient l'index à la remise | Ce que fait la remise |
|-------------------------------|-----------------------|
| personne | l'index sort de la liste libre et reprend la génération de la photo |
| une entité suivie, née depuis | elle est retirée la première ; puis le cas précédent |
| une entité **non suivie** | la remise est refusée entière, avant tout changement : `ecs.photo_index_taken`, avec les deux handles |

**Le danger.** L'index reprend la génération `g`. L'entité née depuis portait `g + 1`. Sans précaution, la prochaine naissance à cet index porterait de nouveau `g + 1` : un vieux handle nommerait une autre entité. **La règle proposée** : la table garde, sous `full-photo`, la plus haute génération donnée à chaque index ainsi repris. La prochaine libération part de cette valeur. Si elle est la dernière du compteur, l'index est retiré, comme aujourd'hui. Le coût est une petite table, vide tant qu'aucune photo complète n'est remise.

La liste libre est refaite une fois par remise, jamais par index.

### 3.2 Les refus

Chacun laisse le monde comme il était.

| Cas | Erreur |
|-----|--------|
| un pas est ouvert | `ecs.step_open` |
| le monde fait foi dans une paire en marche | `world.pair_running` |
| photo d'un autre monde, d'une autre portée, ou de types regelés depuis | `ecs.photo_does_not_fit` (neuve), avec la raison |
| index tenu par une entité non suivie | `ecs.photo_index_taken` (neuve) |

Le rechargement du code (P7) prend sa photo avant le regel. Il passera par les noms stables : c'est l'affaire de son lot, `ecs.photo_does_not_fit` le protège jusque-là.

## 4. Les commandes

Les quatre commandes vivent dans `t3dd_ecs::rollback::commands::SET`, sous l'option `rollback`, comme la borne `ecs.rollback.max_bytes`. Sous `full-photo` seul, le code qui appelle `capture_full` garde lui-même sa photo : ni commande, ni borne.

| Commande | Rend |
|----------|------|
| `world.rollback.photo.create {track?}` | le numéro de la photo, son pas, ses entités, ses octets |
| `world.rollback.photo.list {track?}` | les photos gardées, et la place qui reste |
| `world.rollback.photo.remove {photo, track?}` | la place rendue |
| `world.rollback.photo.restore {photo, track?, dry_run}` | le pas remis, les lignes remises, les entités retirées et ramenées ; `world.rolled_back` le dit |

**La borne.** Les photos gardées comptent dans la part de `ecs.rollback.max_bytes` de ce monde. `create` ne retire **jamais** une photo : au-delà de la borne, elle refuse par `ecs.photo_no_room`, qui nomme la place voulue et la place libre. La personne retire elle-même une photo. Ainsi `create` ne fait qu'ajouter, et la marque de la précision 32.2 ne lui est pas utile. Aucun réglage neuf.

`restore` et `remove` portent `no_way_back` (précision 32.2).

## 5. Fichiers

`src/rollback/full.rs` (neuf) et `src/rollback/commands.rs` ; `src/lib.rs` (une ligne) ; `src/registry/decl.rs` (la copie d'un type) ; `src/registry/error.rs` (trois erreurs) ; `src/entity/table.rs` (reprendre un index libre, la plus haute génération) ; `src/entity/pairs.rs` (copier et remettre les paires) ; `tests/l10c_*.rs` ; `docs/help/en/world/rewind.md`.

`src/entity/table.rs` n'est pas dans la liste de la précision 75.17 : c'est une exception demandée ici.

## 6. Essais

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `full_photo_restores_same_handles` | mêmes handles après 1 000 pas, naissances et morts comprises |
| `full_photo_after_full_change` | toutes les lignes changées pendant dix pas, retour exact |
| `full_photo_allocates_nothing` | aucune allocation à la deuxième photo |
| `full_photo_without_rollback_option` | la crate construite avec `full-photo` seul |
| `a_handle_never_names_two_entities_after_a_full_photo` (neuf) | la règle du point 3.1 |
| `a_photo_refused_changes_nothing` (neuf) | chaque refus du point 3.2 |
| `photo_restore_refused_while_pair_running` | le refus d'une paire en marche |
| `the_photos_kept_never_pass_the_bound` (neuf) | la borne du point 4 |
| parité des commandes sur les trois portes | la règle C-8 |

## 7. Questions à trancher par la relecture

1. Une entité non suivie tient l'index : refuser (proposé) ? Deux autres voies : geler les index d'une photo tant qu'elle est gardée, ce qui les retient longtemps ; ou déplacer l'entité vers un autre index, ce qui casse son handle.
2. À la borne : refuser (proposé), ou retirer la photo la plus ancienne ?
