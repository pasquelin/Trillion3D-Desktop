# Design — Réglages : déclaration, sources, profils, lecture sans coût

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | BROUILLON |
| **Date** | 2026-11-17 |
| **Specs d'entrée** | `docs/specs/pilotage-et-automatisation.md` (flux 5 et 6, INV-11 à INV-15, CL-21 à CL-34, EX-16 à EX-25, Q-13 à Q-18 ; relue et corrigée deux fois) ; `docs/regles/10-tout-reglable.md` (REG-1 à REG-14) ; étude `docs/references/trillion3d-niveaux-de-rendu.md` (§1.4, §3.5, §4, §8, §10) |
| **Crates concernées** | `t3dd_settings` (couche 1) ; **demandée par ce design** : `t3dd_settings_macros` (couche 1, macros) |
| **Designs dont celui-ci dépend** | `core.md` et `commandes.md` (BROUILLON, seconde passe, sa base) ; `ecs.md`, `frame.md`, `ordonnanceur.md`, `scene.md` (en rédaction en même temps) : ce que ce design attend de chacun est en §13, et ce qui dépend d'eux est marqué `[à accorder avec …]` |

Règle servie : n°4, « tout est réglable » (`docs/regles/10-tout-reglable.md`), et la part
de la règle n°3 qui la touche : chaque réglage se lit et s'écrit par commande.

Sources lues pour ce design le 2026-11-17, citées là où elles servent : les documents
ci-dessus ; `docs/design/core.md` (§3.3, §3.6, §3.7, §3.9, §4, §9) et
`docs/design/commandes.md` (§3.2, §3.3, §3.5, §3.11, §5, §6, §9.3, §9.4, §13) ; le
source de `toml` 1.2.1, `toml_parser` 1.1.5, `toml_edit` 0.25.19, `winnow` 1.0.5,
`kdl` 6.7.1 et `ron` 0.12.3, tels que Cargo les télécharge ; la documentation publique
citée en §8. Un projet d'essai hors du dépôt (toolchain 1.99.1, édition 2024,
`unsafe_code = "forbid"`) a compilé et fait tourner les points que ce design affirme sur
le compilateur (§3.9, §3.11, §3.13). Rien ici ne vient du source d'Unreal : les constats
sur Unreal sont ceux de la spec, et ce que la spec marque `[à vérifier]` n'appuie aucun
choix.

## 1. Objectifs et non-objectifs

Ce design livre le **registre de réglages** du moteur et des jeux :

- une **déclaration unique** par réglage, dans le code de la crate qui s'en sert : nom,
  type, défaut et son origine, bornes, unité, description, sources admises, qui peut
  l'écrire, moment de prise d'effet, groupe de niveau de rendu ;
- **six sources** de valeur dans un ordre écrit, fixe, et une seule règle de composition
  pour les **profils** (jeux nommés de valeurs : niveaux de rendu, profils d'appareil) ;
  des **limites d'appareil** qui bornent toutes les sources sans en être une ;
- la **provenance** de chaque valeur, lisible par commande : qui l'a posée, ce qu'elle
  masque, ce qui reviendrait si on la retirait ;
- une **lecture sans coût** dans les systèmes : un champ d'une structure déjà en main ;
- des **changements** appliqués à la frontière de frame, qui ne préviennent que les
  consommateurs du réglage changé, et seulement si sa valeur effective change ;
- les **fichiers** de réglages (projet, plateformes, profils, utilisateur), lus et écrits
  hors de la frame, et la ligne de commande ;
- les commandes `setting.*`, le **schéma** dont l'éditeur tire ses formulaires (P3b) et
  les agents leur vocabulaire ;
- le **test de couverture** C-9 et le **contrôle des valeurs en dur** dans le moteur.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Les niveaux de rendu eux-mêmes : leur nombre, leurs noms, leurs groupes, leurs valeurs, la mesure de la machine et le choix automatique, l'adaptation en cours de jeu (T-REG-2). Ce design en fournit le mécanisme (sélecteurs, profils, faits, limites) | `niveaux-de-rendu.md`, P3 |
| Les réglages de chaque système : leur liste et leurs défauts | le design de chaque système ; ce design fixe la forme et les règles |
| Le format cuit des sources du projet dans un jeu livré (sans dossier de projet) | `assets.md` (P4) et `application-native.md` (P7) ; ce design fixe la table qu'ils doivent produire (§3.11) |
| La surveillance des fichiers sur disque (relecture automatique quand l'auteur enregistre) | P4 (`io-et-streaming.md`) ; en P1, la relecture se fait par commande |
| Les formulaires et le panneau de l'éditeur | P3b (`editeur.md`) : il ne lit que le schéma et n'appelle que des commandes (§3.14) |
| Le stockage des valeurs de scène dans le document | `scene.md` (§13) ; ce design en fixe le sens (une source) |
| La correspondance de nos réglages avec ceux de Trillion3D | `export-web.md`, P8b |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Six sources** dans un ordre écrit et fixe, au lieu de seize rangs ajoutés au fil des versions ; une seule règle pour les profils ; aucun résultat ne dépend de l'ordre d'arrivée ou de chargement ; la provenance complète de chaque valeur se lit par une commande (source, profil, fichier et ligne, valeurs masquées, ce qui reviendrait) | INV-11 et sa table, CL-21, CL-27, `AUT-F19`, `AUT-F28` ; spec §12 (« priorités numérotées, à trous ») | tests `source_list_shows_what_comes_back`, `same_inputs_same_result` (ordre de découverte des fichiers mélangé, même résultat), `platform_order_is_written_order` |
| **Lire un réglage dans un système coûte une lecture de champ** : ni verrou, ni atomique, ni recherche par nom, ni allocation, ni copie par thread ; **rien n'est fait quand rien ne change** | spec §6 (trois variantes de lecture, copie du thread de rendu mise à jour par une file), `AUT-F26` | banc annoncé `bench/reglages`, scénario « lecture » : écart à une constante dans le bruit ; test `no_work_when_nothing_changes` (compteur de résolutions à 0 sur 1 000 frames sans écriture) |
| Une écriture rend l'**état effectif relu**, `unchanged` pour une valeur identique, et **nomme la source qui la masque** ; seuls les consommateurs du réglage changé sont prévenus, et seulement si sa valeur effective change | CL-28, `AUT-F26`, `AUT-F29`, REG-14 | tests `identical_write_notifies_nobody`, `masked_write_warns_and_names_source` ; banc : écriture ≤ 1 µs, 0 allocation à la frontière |
| **La valeur déclarée est celle qui tourne** ; une valeur qui attend un rechargement se lit comme telle, avec ce qu'il faut recharger | CL-31, CL-33, `AUT-F24`, `AUT-F25` | tests `declared_default_is_running_value`, `pending_reload_visible_until_target_reloads` |
| Bornes, unité, description, droits et moment d'effet **déclarés une fois**, vérifiés à **chaque** écriture par tous les chemins ; un nom inconnu est signalé avec son fichier et sa ligne ; un choix explicite du joueur n'est **jamais perdu** à l'enregistrement | CL-23, CL-26, CL-29, CL-30, `AUT-F20` à `AUT-F23`, `AUT-F27` | C-9 (100 %) ; tests de §12 |

Ce design ne touche pas à l'image (C-11 sans objet). Il touche au temps de frame par deux
points seulement : la lecture d'un réglage dans un système, qui coûte ce que coûte la
lecture de n'importe quel champ, et l'application d'un changement à la frontière de
frame, qui ne coûte rien quand rien ne change. Il n'apporte rien à C-10 par lui-même et ne
lui retire rien ; le banc `bench/reglages` le montre. Il prépare C-10 et C-11 pour P3 :
les niveaux de rendu s'y appuient pour choisir, par appareil, le meilleur rapport entre
images par seconde et beauté de l'image, sans qu'un niveau coûte quoi que ce soit à lire.

## 2. Exigences reprises des specs

### Spec `pilotage-et-automatisation.md`

`commandes.md` (§2) répond à EX-1 à EX-15 et à Q-1 à Q-12 et renvoie ici EX-16 à EX-25 et
Q-13 à Q-18. Leurs formulations ne sont pas prises pour acquises : chacune reçoit une
garantie de ce design.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-2` (part réglages) : réglages et provenance lisibles par commande | §3.7, §9 : `setting.get`, `setting.source.list` |
| `EX-3` (part réglages) : résultat structuré, `unchanged` distingué | §3.8 : l'enveloppe de `commandes.md` §3.5.2, avec les avertissements typés de ce design |
| `EX-7` sources hiérarchisées, tracées, retirables | §3.4 (six sources), §3.7 (provenance), `setting.clear` et ses variantes par source (§9) |
| `EX-16` une déclaration : type, défaut et origine, bornes, unité, description, catégorie, moment d'effet ; validité vérifiée à chaque écriture, par tous les canaux, avec la plage admise | §3.3 (déclaration), §3.8 (validation, une seule fonction pour tous les chemins : commande, fichier, ligne de commande, profil) ; la catégorie est le domaine et le groupe du nom (§3.3) |
| `EX-17` la valeur lue est celle qui tourne ; la valeur déclarée est appliquée | §3.9 : les consommateurs lisent la structure publiée, faite des défauts déclarés au démarrage ; aucun effet n'est porté par un rappel qui ne tournerait qu'à une écriture (le même appel sert au démarrage et au changement, §3.10) ; une valeur en attente de rechargement se lit à part (§3.10) |
| `EX-18` nom inconnu signalé, avec nom et source ; module connu mais absent : valeur gardée ; écriture non convertible refusée | §3.11 : nom inconnu → erreur avec fichier, ligne et noms proches ; domaine d'un module absent du projet → ligne gardée dans le fichier, non appliquée, signalée ; aucune conversion (§3.8, essai en §3.11) |
| `EX-19` profil nommé, choisi et retiré par son nom, composition prévisible, profil inconnu ou parenté incohérente signalés | §3.5 : un profil est choisi par un **sélecteur**, qui est un réglage ; composition sans dépendance à l'ordre d'arrivée ; profil inconnu, parent absent, cycle : erreurs |
| `EX-20` niveaux de qualité lisibles par commande, avec groupes, niveaux et effet de chacun | §3.5, §9 : `setting.selector.list`, `setting.profile.describe`, `setting.profile.diff` ; le contenu des niveaux est à `niveaux-de-rendu.md` |
| `EX-21` provenance : source gagnante, sources masquées, valeur qui reviendrait ; refus avec ce qui a bloqué ; écriture identique distinguée | §3.7, §3.8 |
| `EX-22` ordre écrit, sans dépendance à l'arrivée ; un choix explicite de l'utilisateur n'est pas écrasé par une couche ultérieure | §3.4 : l'ordre est une constante ; aucune source ne s'ajoute en cours de route (§3.4, « pas de source qui va et vient ») |
| `EX-23` choix de l'utilisateur distingué des défauts, retirable, enregistrable ; un changement de version dit ce qui est gardé ou perdu | §3.11 : le fichier utilisateur garde les choix explicites, même égaux au défaut ; `setting.user.clear`, `setting.save` ; migration avec rapport |
| `EX-24` liste, bornes, unité, défaut, valeur effective, moment d'effet et attente de rechargement par commande, avec un schéma ; l'éditeur en tire ses formulaires | §3.14, §9 : `setting.list`, `setting.describe`, `setting.get_schema`, `setting.pending.list` |
| `EX-25` invalidation fine : un consommateur est prévenu de ce réglage, seulement quand la valeur effective change | §3.10 : détection de changement par structure et bits par champ ; écriture identique : personne n'est prévenu |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-13` niveau de qualité : profil comme les autres, ou axe à part ? Le choix de l'utilisateur face à un profil qui impose ? | **Un niveau est un profil, choisi par un sélecteur.** Un sélecteur est un réglage de choix dont chaque valeur nomme un profil ; il y a un sélecteur par groupe (un axe), et un sélecteur global dont les profils posent les sélecteurs de groupe (§3.5). Ce qu'un profil d'appareil voulait **imposer** pour protéger la machine devient une **limite** (§3.6), qui borne toutes les sources ; ce qu'il **préfère** est une valeur de la source « plateforme », que le choix de l'utilisateur bat. Le joueur qui baisse un groupe voit donc toujours l'effet (contraire de CL-22), dans les limites de sa machine, et la réponse le dit quand une limite a joué |
| `Q-14` deux profils actifs sur le même réglage : ordre, priorité déclarée ou erreur ? | **Erreur au chargement, sauf préséance écrite.** Les profils d'un sélecteur de groupe ne touchent que les réglages de leur groupe, déclaré à côté de chaque réglage : deux groupes ne peuvent pas se chevaucher. Deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare passer après l'autre (`after`). Deux profils de plateforme suivent l'ordre écrit dans le projet (§3.5, §3.6) |
| `Q-15` retour en arrière d'un profil, retour au défaut, sans écraser un niveau posé plus haut entre-temps | Il n'y a **ni pile de sauvegarde ni restauration** : chaque source garde ses valeurs à part, et la valeur effective se recalcule. Retirer un choix (`setting.clear` sur la source qui l'a fait) fait reparaître ce qui est dessous ; ce qu'une source plus haute a posé n'est jamais touché, puisque rien n'a été écrasé (§3.7) |
| `Q-16` une préférence égale au défaut est-elle une préférence ? Que garde le fichier quand le défaut change ? | **Oui**, si l'utilisateur l'a choisie : le fichier garde chaque choix explicite, pas une différence avec le défaut du moment. Quand un défaut change dans une version suivante, le choix reste ; ce qui n'a pas été choisi suit le nouveau défaut. La migration dit ce qui est gardé, renommé ou abandonné (§3.11). Question au mainteneur pour confirmer (§13, question 2) |
| `Q-17` la ligne de commande : une source ordinaire, ou toujours au-dessus ? | Elle écrit dans la source **session**, la plus forte, et y reste : une couche relue plus tard (fichier modifié, faits nouveaux) ne la dépasse jamais, puisqu'aucune source ne s'ajoute au-dessus. Dans la session, l'ordre est celui des appels (ligne de commande d'abord, puis les commandes dans l'ordre total de `commandes.md`) ; la provenance distingue les deux (§3.12) |
| `Q-18` un réglage peut-il changer d'effet sans être réécrit, et comment le consommateur le sait-il ? | Oui : un profil choisi plus bas, un fait de l'appareil, un fichier relu ou une limite peuvent changer la valeur effective. Le consommateur est prévenu de la même façon que pour une écriture, puisque la notification suit la **valeur effective**, pas l'écriture ; l'événement `setting.changed` en porte la cause (§3.10) |

### Règle `10-tout-reglable.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `REG-1` rien en dur | §3.15 : contrôle automatique des littéraux dans le code du moteur ; ce qui reste à la relecture de conformité est dit |
| `REG-2` une déclaration, une fois | §3.3 : la structure de réglages est la déclaration ; le défaut du code n'existe qu'à cet endroit (le constructeur par défaut de la structure en est tiré) |
| `REG-3` toujours un défaut justifié ; démarrage sans aucun fichier | §3.3 : `origin` obligatoire (mesure, indice de Trillion3D, norme, fait de l'appareil, ou « à mesurer » avec son banc) ; test `starts_without_any_file` |
| `REG-4` fichier, ligne de commande, commande, éditeur : même registre | §3.8 : une seule fonction de validation et d'écriture ; l'éditeur n'a pas d'autre voie que les commandes (P3b) |
| `REG-5` priorité explicite, origine par commande | §3.4, §3.7 |
| `REG-6` validé ; combinaisons invalides détectées et expliquées | §3.8 : bornes à l'écriture ; contrôles de combinaison déclarés par ensemble de réglages, qui nomment les réglages en cause et leurs sources |
| `REG-7` à chaud par défaut ; rechargement ou build déclarés avec la raison | §3.10 : trois moments, et la cible du rechargement ; §3.13 pour le build |
| `REG-8` sans coût : valeurs résolues aux frontières de frame, sans recherche ni verrou ; un changement n'invalide que ce qui en dépend | §3.9, §3.10 |
| `REG-9` découvrable ; l'éditeur tire ses formulaires du schéma | §3.14 |
| `REG-10` reproductible : l'ensemble effectif s'exporte et se réapplique ; chaque banc l'enregistre | `setting.export`, `setting.import` (§9) ; la commande d'un banc enregistre `setting.export` avec ses résultats (§3.14) |
| `REG-11` regroupable : niveaux, profils | §3.5 |
| `REG-12` ouvert aux jeux | §3.3 : un jeu déclare ses réglages par la même macro ; son domaine est le sien (`game.*` ou celui de ses modules) |
| `REG-13` vérifié en CI : défaut, bornes, description, trois surfaces | §12, test C-9 |
| `REG-14` jamais sans effet en silence | §3.8 : avertissement `setting.masked`, qui nomme la source qui l'emporte |

Points que la règle laisse au design :

| Point à trancher | Réponse |
|------------------|---------|
| Format du fichier de réglages, lecture sans blocage | §3.11 : TOML 1.1, `[à mesurer : banc préparatoire prep-reglages-formats]` ; lecture et écriture en tâche de fond, échange à la frontière |
| Forme de la déclaration, ce que la compilation vérifie | §3.3 |
| Comment un système reçoit ses valeurs sans recherche par nom | §3.9 |
| Comment s'exprime la dépendance entre un réglage et ce qu'il invalide | §3.10 : par la structure que lit le consommateur, les bits par champ, et une étiquette de coût déclarée (`rebuilds`) |
| Le contrôle des valeurs en dur | §3.15 |
| Frontière entre réglage à chaud et réglage de build, et sa mesure | §3.13 |
| Les droits dans un jeu livré | §3.8 : `writer = player` ou `author`, déclaré par réglage ; question au mainteneur (§13, question 4) |

### Étude `trillion3d-niveaux-de-rendu.md`

Ses propositions qui touchent le registre : EX-4 (sources ordonnées) → §3.4 ; EX-5 (crochet
seulement sur changement de la valeur résolue) → §3.10 ; EX-6 (validation, refus nommés)
→ §3.8 ; EX-7 (schéma généré et table des écritures par niveau) → §3.14 ; EX-19 (tout
pilotable, y compris le choix de niveau) → §9 ; Q-6 (où persister, une source de
préférences du joueur) → §3.4, §3.11 ; Q-10 (événement quand la mesure change) → §3.6 ;
Q-12 (signaler un réglage sans effet) → §3.8. Les autres (EX-1 à EX-3, EX-8 à EX-18,
Q-2 à Q-5, Q-7 à Q-9) portent sur le contenu des niveaux : `niveaux-de-rendu.md`.

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 déclarations (code)          fichiers (hors frame)               commandes (frontière)
 #[derive(Settings)]     projet · plateformes · profils · utilisateur    setting.* , scene.setting.*
        │                     │ lus et analysés en tâche de fond              │
        ▼                     ▼                                               ▼
 ┌───────────────────────────────── t3dd_settings : le registre ─────────────────────────────┐
 │ table figée des déclarations (index dense)    six sources : valeurs directes et choix      │
 │ profils et sélecteurs     limites et faits de l'appareil     provenance de chaque valeur   │
 │ résolution par réglage, seulement pour ce qui a changé                                     │
 └──────────────┬───────────────────────────────┬──────────────────────────────┬──────────────┘
                │ structures publiées           │ appel `settings_changed`     │ événement
                ▼ (champs ordinaires)           ▼ du module propriétaire       ▼ setting.changed
        systèmes de l'ECS : lisent un champ   consommateurs hors ECS          abonnés externes
        (détection de changement de l'ECS)    (socle, threads dédiés)        (MCP, terminal…)
```

Le registre est **une donnée à un seul propriétaire**, modifiée seulement à la frontière
de commandes, sur le thread qui applique la frontière : aucun verrou n'existe, parce
qu'aucune écriture n'a lieu ailleurs. Ce qui est lent (lire et analyser un fichier, en
écrire un) se fait en tâche de fond et arrive à la frontière sous forme d'une valeur
prête à échanger.

### 3.2 Module au choix ou socle (DEC-101)

`t3dd_settings` et `t3dd_settings_macros` sont du **socle**, toujours présents : `core.md`
§3.2 les y range, et la règle n°4 ne peut pas dépendre d'un choix de projet. Rien n'est
« éteint » : sans écriture, sans fichier qui change et sans fait qui change, le registre ne
fait **aucun travail** par frame (il n'a pas de tâche à lui ; c'est la file de commandes
qui reste vide).

Les réglages d'un **module** suivent l'état du module (`commandes.md` §3.2, `core.md`
§3.7) :

| État du module | Ses réglages | Ce que reçoit l'appelant |
|----------------|--------------|--------------------------|
| absent du projet | **n'existent pas** : ni dans le registre, ni dans le schéma, ni dans les trois surfaces | `command.module_absent`, avec le module et la commande qui l'ajoute (`project.module.add`). Une ligne d'un fichier qui les nomme est **gardée** dans le fichier, non appliquée, et signalée (§3.11) |
| pris, éteint | existent, se lisent, s'écrivent ; `setting.describe` et `setting.get` disent `module_state: off` | l'écriture est faite et rend l'avertissement `setting.module_off` : la valeur prendra effet quand le module s'allumera |
| pris, allumé | existent | le résultat |

Un module éteint ne prend aucune mémoire **à lui** pour ses réglages : sa structure
résolue est tenue par le registre (quelques dizaines d'octets par ensemble), et n'est
publiée dans le monde que quand le module démarre (§3.9).

### 3.3 La déclaration

Un réglage se déclare **une fois**, comme un champ d'une structure Rust, dans la crate qui
s'en sert. La structure **est** ce que lisent les systèmes (§3.9) : il n'y a pas de
seconde définition à tenir à jour.

```rust
/// Shadow map settings of the `shadow` module.
#[derive(Settings, Reflect)]
#[settings(domain = "shadow", group = "shadow_quality", check = shadow_settings_valid)]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas.
    #[range(256..=16384)]
    #[unit("px")]
    #[setting(default = 2048, origin = "to_measure: bench/cmp-shadows",
              sources = "project, platform, scene, user, session",
              writer = player,
              takes_effect = reload(module, reason = "the atlas is allocated when the module starts"))]
    pub atlas_size: u32,

    /// Cascades of the directional light.
    #[range(1..=8)]
    #[unit("cascades")]
    #[setting(default = 4, origin = "to_measure: bench/cmp-shadows",
              sources = "project, platform, user, session", writer = player)]
    pub cascades: u8,
}
```

| Élément | Sens | Vérifié par |
|---------|------|-------------|
| nom | `domaine.chemin`, d'après `domain` et le nom du champ ; une structure imbriquée ajoute un segment (`shadow.cascade.split`) ; grammaire de `commandes.md` §9.3 (minuscules, chiffres, `_`, segments par `.`, 64 caractères au plus) | la macro ; le registre au gel (unicité, domaine possédé par le module ou le socle) |
| type | une liste fermée : `bool`, entiers de 8 à 64 bits, `f32`, `f64` (finis), un choix (énumération qui dérive `SettingChoice`), `SettingText` (texte borné), `SettingList<T>` (liste bornée d'éléments d'un type admis), petits vecteurs de `t3dd_math`, réglage à clé (`KeyedSetting<T>`, ci-dessous) | la macro refuse tout autre type, et en particulier tout type à mutabilité intérieure (cellule, atomique) : la lecture d'un champ est une lecture ordinaire (§3.9) |
| `default` | la valeur, en Rust, dans l'attribut ; ou `by_host(development = …, shipped = …)` (défaut selon le profil de lancement de `core.md`, `HostProfile`) ; ou `from_fact(chemin::de::fonction)` (fonction pure des faits de l'appareil, §3.6, par exemple le nombre de cœurs performance) | la macro ; le test C-9 vérifie que le défaut tient dans les bornes, pour chaque profil d'hôte et pour les faits de la machine de test |
| `origin` | d'où vient le défaut : `measure: <banc et fichier de résultat>`, `trillion3d: <étude, section>` (indice permis, T3D-9, jamais une valeur établie venir d'Unreal), `standard: <norme ou API>`, `fact: <fait>`, `reasoning: <phrase>`, ou `to_measure: <banc>` | la macro (forme) ; C-9 (présence) ; le rapport de chaque chantier liste les `to_measure` restants |
| bornes | `#[range(..)]` pour un nombre (bornes incluses, toujours deux), les variantes pour un choix, `#[length(..)]` pour un texte ou une liste, `#[pattern(..)]` pour un texte ; ce sont les **attributs de la réflexion** (`ecs.md`), les mêmes que pour les arguments des commandes (`commandes.md` §3.3.1) : une seule syntaxe, une seule source pour la validation et le schéma | la macro : un nombre sans `range` ne compile pas |
| `unit` | unité affichée et publiée au schéma ; `#[unit("none")]` explicite pour une grandeur sans unité | la macro : un nombre sans `unit` ne compile pas |
| description | le commentaire de documentation du champ, en anglais, écrit pour un auteur et pour un agent | la macro : absent ou vide, ne compile pas |
| `sources` | les sources où une valeur peut être posée (§3.4), au moins une autre que le défaut ; sinon c'est une constante, pas un réglage | la macro |
| `writer` | `player` : le joueur d'un jeu livré peut le changer (sources utilisateur et session) ; `author` : seulement l'auteur (projet, plateforme, scène, et session dans un hôte de développement). Aucun défaut : chaque réglage le déclare | la macro ; §3.8 |
| `takes_effect` | `next_boundary` (défaut), `reload(<cible>)` ou `build` ; la cible d'un rechargement est `resource("<nom>")`, `scene`, `module` ou `host` (§3.10) ; un rechargement ou un build porte sa raison (`reason = "…"`) | la macro : `reload` et `build` sans raison ne compilent pas |
| `group` | le groupe de niveau de rendu auquel le réglage appartient (§3.5), au niveau de la structure ou du champ ; `group = none` explicite pour un réglage qu'aucun niveau ne touche | C-9 ; `setting.profile.check` |
| `rebuilds` | facultatif : ce qu'un changement fait refaire (`pipelines`, `gpu_memory`, `scene_projection`…) ; publié au schéma et dans le plan d'un essai à blanc | relecture |
| `check` (structure) | une fonction pure qui valide une combinaison de champs et rend une erreur qui nomme les champs en cause (REG-6) | §3.8 |
| `since`, `renamed_from`, `deprecated` | version d'apparition ; ancien nom (migration des fichiers, §3.11) ; remplaçant et échéance | la macro ; le registre (un ancien nom ne peut pas être aussi un nom courant) |

**Réglage à clé.** Quelques réglages existent une fois par élément d'un ensemble connu au
démarrage : le niveau de journal par canal (`journal.level.<canal>`, `core.md` §9), l'état
initial par module (`module.<nom>.initial_state`). Ils se déclarent une fois, avec le nom
de l'ensemble (`keys = "journal_channels"`), et le registre crée au gel un réglage par clé
présente. Le champ de la structure est un `KeyedSetting<T>` : un tableau de taille fixée au
gel, indexé par l'identifiant de la clé, lu comme un tableau.

**Le défaut est dans le code, et nulle part ailleurs.** La macro produit le constructeur
par défaut de la structure à partir des attributs `default` ; aucune autre copie du défaut
n'existe (pas de « valeur du fichier par défaut » qui pourrait diverger, `AUT-F23`).
Démarré sans aucun fichier, le moteur tourne sur ces défauts (REG-3), et ce sont eux que
les consommateurs reçoivent à leur démarrage (§3.10).

**Qui peut déclarer.** Toute crate de couche 1 ou plus, et tout jeu (REG-12). Les crates de
couche 0 (`t3dd_alloc`, `t3dd_journal`, `t3dd_collections`) ne peuvent pas dépendre du
registre : leurs réglages sont déclarés par la façade (`t3dd_engine`) dans un ensemble à
elle, qui leur passe des valeurs ordinaires à leur démarrage et à chaque changement
(`[à accorder avec core.md]`, §13). Le nom reste celui du domaine de la crate
(`journal.thread_ring_records`).

**Ce que la macro produit** (rien n'est construit par réflexion à l'exécution, appel par
appel) : une table statique de déclarations (`SettingSetDecl`), le constructeur par défaut,
une fonction qui écrit un champ par son index et une qui le lit, toutes deux par un
`match` sur l'index, sans recherche par nom ; une constante typée par champ
(`ShadowSettings::ATLAS_SIZE : SettingRef`) pour qu'un code de jeu ou un test désigne un
réglage sans écrire son nom en texte.

### 3.4 Les six sources

Une valeur peut venir de six sources, du plus faible au plus fort. **L'ordre est une
constante** : le changer serait changer le sens de tous les fichiers existants, et aucune
source ne s'ajoute ni ne s'insère en cours d'exécution (EX-22).

| Rang | Source | Qui l'écrit | Où elle vit | Persistance |
|:---:|--------|-------------|-------------|-------------|
| 1 | **défaut déclaré** | le code (moteur ou jeu) | la déclaration (§3.3) | livrée avec le binaire |
| 2 | **projet** | l'auteur du jeu | `settings/project.toml` du projet | versionnée avec le projet |
| 3 | **plateforme** | l'auteur, par famille d'appareils | `settings/platforms/<nom>.toml` du projet ; appliqués quand leurs conditions sur les faits de l'appareil tiennent, dans l'ordre écrit par le projet (§3.6) | versionnée avec le projet |
| 4 | **scène** | l'auteur de la scène | dans le document de scène racine ouvert (`scene.md`) | dans la scène |
| 5 | **utilisateur** | le joueur, ou l'utilisateur de l'éditeur | un fichier local, hors du projet (§3.11) | sur sa machine |
| 6 | **session** | la ligne de commande, les commandes, l'interface | en mémoire | perdue à la fermeture, sauf `setting.save` |

**Une règle de composition, la même partout.** Dans chaque source autre que le défaut, il y
a deux sortes d'entrées : des **valeurs directes** (`shadow.atlas_size = 1024`) et des
**choix** de profil (un sélecteur posé à une valeur, §3.5). Les valeurs d'un profil choisi
dans une source prennent place **juste sous les valeurs directes de cette même source**, et
au-dessus de tout ce que les sources plus faibles apportent. Les profils choisis par
défaut (la valeur déclarée d'un sélecteur) se posent sur les défauts déclarés. D'où les
douze positions qu'une résolution parcourt, de la plus forte à la plus faible :

```text
 session : directes  ▸ session : profils choisis
 utilisateur : directes ▸ utilisateur : profils choisis
 scène : directes ▸ scène : profils choisis
 plateforme : directes ▸ plateforme : profils choisis
 projet : directes ▸ projet : profils choisis
 défaut : profils choisis par défaut ▸ défaut déclaré
```

Conséquences, écrites pour qu'un auteur les devine :

- **Une valeur posée à la main bat toujours un profil choisi au même endroit.** Choisir un
  niveau ne réécrit jamais ce qu'on a posé à la main (contraire du piège « réglage sans
  effet » de Trillion3D, étude §4.4) ; retirer la valeur directe laisse reparaître celle du
  niveau.
- **Le choix du joueur bat ceux de l'auteur** pour ce que l'auteur lui laisse (`writer =
  player`) : un joueur qui baisse les ombres voit l'effet. Ce qui doit protéger la machine
  est une **limite** (§3.6), pas une valeur ; ce qui fait l'ambiance d'une scène est
  déclaré `writer = author` et le joueur ne peut pas le toucher. Ce rang de l'utilisateur
  au-dessus de la scène est une question au mainteneur (§13, question 1).
- **La plateforme bat le projet** : un fichier de plateforme précise le projet pour une
  famille d'appareils. **La scène bat la plateforme** : ce qu'une scène pose lui est
  propre.
- **La ligne de commande et les commandes battent tout** (session), y compris un fichier
  relu plus tard (Q-17).
- **Pas de source qui va et vient.** Un module ne pose aucune valeur dans la source d'un
  autre : il ne déclare que ses propres réglages. S'il veut qu'un réglage d'un autre
  module change quand on le prend, il livre un **profil**, que le projet choisit
  explicitement (`setting.project.set`), visible dans le fichier et dans la provenance.
  Deux modules ne peuvent donc jamais se disputer un réglage selon leur ordre de
  chargement (`AUT-F28`, CL-27).

**Pourquoi six, et pas seize.** Les seize rangs que la spec relève (INV-11) mélangent trois
choses : qui décide (code, projet, appareil, joueur, session), comment un jeu de valeurs
s'applique (niveaux de qualité, profils, fragments, aperçu, valeurs temporaires) et ce qui
protège la machine. Ici, « qui décide » donne six sources ; « comment un jeu de valeurs
s'applique » est la règle des profils, la même dans chaque source ; « ce qui protège la
machine » devient des limites (§3.6). Un aperçu d'une autre plateforme n'est pas une
source : c'est une résolution faite avec d'autres faits (§3.6). Une valeur temporaire est
une valeur de session qu'on retire (`setting.clear`).

### 3.5 Profils et sélecteurs

Un **profil** est un jeu nommé de valeurs, écrit dans un fichier de données (§3.11) :

```toml
format = "t3dd.settings.v1"

[profiles.shadow_quality.low]
extends = "medium"                  # optional: one parent, its values below ours
"shadow.atlas_size" = 1024
"shadow.cascades" = 2
```

Un **sélecteur** est un réglage de choix dont chaque valeur nomme un profil. Choisir un
profil, c'est **écrire un réglage** (`setting.set {name: "shadow_quality", value: "low"}`) :
le choix a donc des sources, une provenance, des bornes (les profils qui existent) et une
notification, comme tout réglage. Il n'y a pas de commande à part pour « appliquer un
profil », ni de mécanisme de restauration.

| Règle | Ce qu'elle garantit |
|-------|---------------------|
| Un sélecteur actif choisit **un** profil ; le profil entre dans la source d'où vient la valeur effective du sélecteur (§3.4) | un seul niveau actif par groupe, et le choix le plus fort gagne comme une valeur |
| Un réglage déclare son **groupe** (§3.3) ; les profils d'un sélecteur de groupe ne peuvent poser que des réglages de ce groupe | deux groupes ne se chevauchent jamais : pas de conflit à résoudre (Q-14) ; un réglage « rangé ailleurs que son sujet » (Trillion3D, étude §8, piège 7) est refusé au chargement |
| Un sélecteur **global** a des profils qui posent les sélecteurs de groupe (eux-mêmes déclarés dans le groupe du sélecteur global) ; les sélecteurs forment un graphe sans cycle, vérifié au chargement | un niveau global, des groupes réglables un par un par-dessus (EX-2 de l'étude) ; le joueur choisit « bas » puis remonte un groupe : le groupe le garde (valeur directe du même rang, au-dessus du profil global) |
| `extends` : un parent au plus, ses valeurs sous celles de l'enfant ; profondeur bornée par réglage ; parent inconnu ou cycle : erreur au chargement, avec la chaîne | `AUT-F31`, INV-13 tenu sans ses cas silencieux |
| **Profils libres** (non rattachés à un groupe : un mode de démonstration, un réglage de banc) : un sélecteur booléen par profil (`profile.demo_mode`) ; deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare `after = ["autre"]` | Q-14 : la préséance est écrite, jamais tirée de l'ordre d'arrivée |
| Un profil se **décrit** (`setting.profile.describe` : valeurs, parent, groupe, fichier), se **compare** à un autre (`setting.profile.diff`), et l'état d'un sélecteur dit quels groupes s'écartent du profil global (`setting.selector.list`) | EX-20 : l'effet de chaque niveau est lisible pour tous les groupes ; plus d'état « personnalisé » opaque (`AUT-F30`) |

Les **niveaux de rendu** de P3 sont exactement cela : un sélecteur global, un sélecteur par
groupe, des profils livrés avec le moteur, modifiables par le projet (un profil du projet
de même nom remplace celui du moteur, avec un avertissement au chargement qui le dit).
Leur nombre, leurs noms, leurs groupes et leurs valeurs sont à `niveaux-de-rendu.md`. Les
**profils d'appareil** sont les fichiers de plateforme (§3.6).

### 3.6 Faits et limites de l'appareil

Les **faits** sont des valeurs lues, jamais écrites par un auteur : système et sa version,
architecture, modèle de la puce, nombre de cœurs performance et efficacité, mémoire, profil
de lancement, type d'hôte ; puis, quand leurs designs les fournissent, famille et mémoire
du GPU (P2), écran et fréquence (P2), indice mesuré de la machine (P3). Chaque fait a un
nom, un type et le module qui le fournit ; la façade réunit les faits du socle au
démarrage (`[à accorder avec core.md et ordonnanceur.md]`).

Un **fichier de plateforme** porte ses conditions sur les faits, des valeurs, des choix de
profil et des **limites** :

```toml
format = "t3dd.settings.v1"

[match]                               # every condition must hold
os = "macos"
chip_family = ["m1", "m2"]
memory_bytes = { max = 17179869184 }

[values]
"shadow.cascades" = 3

[select]
"render_level" = "balanced"           # selector names belong to niveaux-de-rendu.md

[limits]
"shadow.atlas_size" = { max = 4096 }  # bounds every source on this device
```

- **Ordre** : le projet écrit la liste ordonnée de ses plateformes (`[platforms] order =
  […]`) ; un fichier de plateforme absent de la liste est une erreur. Tous les fichiers
  dont les conditions tiennent s'appliquent, dans cet ordre : sur un même réglage, le
  dernier de la liste l'emporte, et la provenance montre les deux. Jamais l'ordre de
  découverte sur le disque.
- **Limites** : une limite resserre les bornes déclarées d'un réglage sur cet appareil.
  Elle s'applique à **toutes** les sources. Une écriture directe au-delà est refusée
  (`setting.beyond_device_limit`, avec le fichier et la ligne de la limite) ; la valeur
  d'un profil au-delà est ramenée à la limite, avec l'avertissement `setting.clamped` dans
  la provenance (réglage `settings.profile_limit_policy`, §9). Ce qui protège la machine
  ne masque donc plus le choix du joueur : il le borne, et le dit.
- **Faits qui changent** (une mesure de la machine qui arrive, un écran débranché) : les
  conditions sont réévaluées, seuls les réglages touchés par les fichiers dont le résultat
  change sont recalculés, et les consommateurs sont prévenus comme pour une écriture
  (`setting.fact.changed`, puis `setting.changed` par réglage). Le manque relevé dans
  Trillion3D (un monde ouvert ne relit pas une nouvelle mesure, étude §3.3) n'existe pas.
- **Aperçu d'un autre appareil** : `setting.get {facts: {...}}` résout sans rien appliquer
  (lecture seule) ; `setting.fact.simulate` remplace des faits pour la session, en mode
  développement, et `setting.fact.clear` les rend. Aucune source de plus.

### 3.7 Résolution et provenance

La **valeur effective** d'un réglage est la première trouvée en parcourant les douze
positions (§3.4) de la plus forte à la plus faible, puis bornée par les limites de
l'appareil (§3.6). Un réglage en attente de rechargement a en plus une **valeur qui tourne**
(§3.10).

La **provenance** se calcule à la demande, jamais à l'écriture (rien n'est fait pour la
préparer) :

| Champ rendu par `setting.source.list` | Sens |
|--------------------------------------|------|
| `effective` | la valeur effective, sa position (source, directe ou profil, et lequel par quel sélecteur), son fichier et sa ligne, ou l'invocation de commande qui l'a posée |
| `running`, `pending` | la valeur qui tourne et la cible du rechargement attendu, si elles diffèrent (§3.10) |
| `candidates` | chaque position qui a une valeur, de la plus forte à la plus faible, avec son origine et `masked: true` pour celles qui ne gagnent pas |
| `would_return` | la valeur qui reviendrait si l'on retirait la valeur gagnante (EX-21) |
| `limits` | les limites qui s'appliquent, leur fichier et leur ligne, et si la valeur effective a été ramenée |
| `module_state` | absent, éteint, allumé |

**Déterminisme.** Mêmes déclarations, mêmes fichiers, mêmes faits, même suite de commandes
→ même résultat, quel que soit l'ordre de découverte des fichiers, de démarrage des
modules ou de fin des tâches de fond. Le test `same_inputs_same_result` mélange ces
ordres. **Retirer** une valeur ne restaure rien : comme chaque source garde ses entrées à
part, la valeur suivante reparaît d'elle-même, et rien de ce qu'une source plus forte a
posé entre-temps n'est touché (Q-15).

### 3.8 Écrire : validation, droits, réponses

Tous les chemins d'écriture passent par **une seule fonction** : une commande, une ligne
d'un fichier, la ligne de commande, la valeur d'un profil. Dans l'ordre :

1. **Nom** : connu ? sinon `setting.unknown` (avec les noms proches, jamais une variable
   fantôme, `AUT-F20`) ou `command.module_absent` (domaine d'un module que le projet ne
   prend pas, même annuaire que `commandes.md` §3.2.1).
2. **Source** : le réglage admet-il cette source (`sources`) ? sinon
   `setting.source_not_allowed`, avec les sources admises.
3. **Droits** : dans un jeu livré, seules les sources utilisateur et session existent en
   écriture, et seulement pour les réglages `writer = player` ; sinon
   `setting.not_writable_by_player`. Dans un hôte de développement, tout est inscriptible
   dans les sources admises.
4. **Type** : la valeur est lue dans le type déclaré, **sans conversion** : `"abc"`, `2.7`
   pour un entier, `"On"` pour un booléen sont refusés (`setting.wrong_type`) ; jamais
   remplacés par zéro (`AUT-F21`, CL-29 ; essai en §3.11).
5. **Bornes** : hors des bornes déclarées → `setting.out_of_range`, avec la plage ;
   au-delà d'une limite d'appareil → `setting.beyond_device_limit` (§3.6). Un choix hors
   de ses variantes → `setting.not_in_choices`, avec la liste.
6. **Réglage de build** : `setting.build_time`, avec la commande qui change la
   configuration du build (§3.13).
7. **Combinaison** : la fonction `check` de l'ensemble, appliquée à la structure résolue
   telle qu'elle serait après l'écriture ; échec → `setting.invalid_combination`, qui
   nomme les autres réglages en cause et leurs sources (REG-6).
8. **Pose** dans la source, puis résolution du seul réglage écrit (§3.7). Selon le
   résultat, l'enveloppe de `commandes.md` §3.5.2 rend :

| Cas | `status` | `result` | `warnings` |
|-----|----------|----------|------------|
| la valeur effective change | `done` | l'état effectif relu : valeur effective et qui tourne, source gagnante | `setting.pending_reload` (avec la cible) si le moment est un rechargement ; `setting.module_off` si le module est éteint ; `setting.lost_at_close` si c'est une valeur de session d'un réglage qui ne prend effet qu'au redémarrage de l'hôte (elle disparaîtra avant d'agir : la réponse dit d'utiliser `setting.save` ou la ligne de commande) |
| la valeur effective était déjà celle-là | `unchanged` | l'état effectif relu | — ; personne n'est prévenu, aucun événement, aucun pas d'annulation |
| la valeur est posée mais **masquée** par une source plus forte | `done` (la source a bien reçu la valeur) | l'état effectif relu, inchangé | **`setting.masked`**, qui nomme la source et la position qui l'emportent, et sa valeur (REG-14) |
| refus (étapes 1 à 7) | `failed` | — | — ; le code d'erreur dit ce qui a bloqué, avec la plage, la limite ou les réglages en cause |

Une source plus forte ne provoque jamais de refus : l'écriture plus faible est posée dans
sa source, masquée, et la réponse le dit (ligne « masquée »). Elle reprendra effet d'elle-même
quand la source plus forte sera retirée. Rien n'est jeté en silence, contrairement à la
spec (INV-2, CL-28), où le refus par priorité ne va qu'au journal.

L'**essai à blanc** (`dry_run`, exigé par `commandes.md` §3.6) rend le plan : valeur
effective avant et après, consommateurs prévenus (ensembles et champs), ce qu'ils
refont (`rebuilds`), rechargement attendu.

### 3.9 Lire sans coût

**Ce que coûte une lecture.** Un système lit `settings.atlas_size` sur une
`&ShadowSettings` qu'il tient déjà : **un chargement mémoire d'un champ**, exactement ce
que coûte la lecture de n'importe quelle donnée. Ni verrou, ni opération atomique, ni
recherche par nom ou par index dans une table, ni allocation, ni copie par thread. La
structure ne contient aucun type à mutabilité intérieure (la macro le refuse, §3.3), donc
le compilateur peut garder la valeur dans un registre pour toute la boucle. Obtenir
`&ShadowSettings` coûte ce que coûte l'accès à une ressource de l'ECS, payé une fois par
exécution du système, pas par lecture `[à accorder avec ecs.md]`.

**Comment la structure arrive au système.** Le registre tient, pour chaque ensemble de
réglages présent, sa structure résolue. Quand le module propriétaire démarre, la structure
est **publiée** dans le monde comme une ressource (`StartOutput` de `core.md`) ; elle en est
retirée à son arrêt. À la frontière de commandes, et seulement quand un champ change, le
registre écrit le champ dans la ressource publiée par l'accès en écriture que la frontière
a déjà (aucun système ne tourne pendant la frontière, `commandes.md` §5) : pas de double
tampon, pas de verrou `[à accorder avec ecs.md]`.

**La préparation du rendu**, qui tourne en même temps que la simulation de la frame
suivante (D3), ne lit pas la ressource vivante : à l'extraction, elle copie dans
l'emplacement de la frame en vol les ensembles de réglages qu'elle déclare lire, **et
seulement ceux dont le tic de changement a avancé** ; sinon elle garde sa copie
précédente. Une frame en vol voit donc des réglages cohérents de bout en bout, et rien
n'est copié quand rien ne change `[à accorder avec frame.md]`.

**Hors de l'ECS** (threads dédiés, crates du socle, point d'entrée `link`), le module
propriétaire reçoit les valeurs à son `start` et à chaque changement par l'appel
`settings_changed` (§3.10), et les range où ses threads les lisent (une valeur atomique à
lui, une file) : c'est son affaire, avec sa propre structure de données.

L'essai compilé (§3.11) a fait tourner, en Rust sûr, une écriture à la frontière sur un
stockage dense et une boucle de 1 000 lectures d'un champ publié : **0 allocation** sous
un allocateur de comptage (`stats_alloc` 0.1.10, essai seulement), valeur résolue et
notification correctes dans les cas « changé », « inchangé », « masqué », « hors
bornes ».

### 3.10 Changer : quand, et qui est prévenu

**Trois moments de prise d'effet, ceux de la règle n°4, pas un de plus.**

| Moment | Sens précis ici | Ce qui le déclenche | Ce qui se lit entre-temps |
|--------|-----------------|---------------------|---------------------------|
| `next_boundary` (« immédiat ») | la valeur est appliquée à la frontière de commandes qui suit l'écriture ; la simulation du pas suivant la voit ; la préparation du rendu la voit à sa prochaine extraction `[à accorder avec frame.md]` | l'écriture | rien d'autre : la valeur effective est celle qui tourne |
| `reload(cible)` | la valeur est résolue tout de suite, mais le consommateur ne l'applique qu'au prochain chargement de la **cible** : une ressource nommée (`resource("shadow_atlas")`, par exemple un pool qu'on refait), la **scène**, le **module** (arrêt puis démarrage), ou l'**hôte** (le processus) | la cible qui se recharge : à ce moment, le registre fait de la valeur résolue la valeur qui tourne et l'annonce | la valeur qui tourne **et** la valeur en attente, avec la cible (`setting.get`, `setting.pending.list`) : le redémarrage en attente reste lisible, contrairement à CL-33 |
| `build` | la valeur est fixée à la compilation (§3.13) | un nouveau build | la valeur compilée ; une écriture est refusée et dit comment changer la configuration |

Un réglage de rechargement de l'**hôte** posé par la **ligne de commande** prend effet à
ce lancement même, puisqu'elle est lue avant le gel du registre. Un réglage de
rechargement de **module** qu'on veut appliquer tout de suite s'applique en éteignant et
rallumant le module (`module.disable`, `module.enable`, `core.md` §3.7) quand le module le
permet.

**Ce que coûte un changement, et qui est prévenu.** À la frontière de commandes, pour un
réglage scalaire :

1. validation (§3.8), pose dans une case préallouée de la source (pas d'allocation) ;
2. résolution du seul réglage : douze positions au plus, puis les limites ;
3. comparaison avec la valeur effective précédente ; **égale : on s'arrête là** — ni
   champ écrit, ni bit, ni tic, ni événement ;
4. différente : écriture du champ dans la structure du registre et dans la ressource
   publiée ; bit du champ dans l'ensemble des **champs changés** de cette frontière ; tic
   de changement de la ressource (détection de changement de l'ECS) ; événement
   `setting.changed` **s'il a un abonné** (sinon la charge n'est même pas construite,
   `commandes.md` §3.7.3) ; inscription « en attente » si le moment est un rechargement.

Budget proposé : **≤ 1 µs** par réglage scalaire changé, **0 allocation** sur le thread de
la frontière `[à mesurer : banc annoncé bench/reglages]`.

| Qui est prévenu | Comment | Quand |
|-----------------|---------|-------|
| les systèmes qui lisent l'ensemble | la détection de changement de l'ECS sur la ressource : un système déclaré « seulement si changé » tourne à la frame qui suit, et lit les **champs changés** (un ensemble de bits par ensemble de réglages, remis à zéro à la frontière suivante) pour ne refaire que ce qui dépend du champ (un pipeline seulement si un réglage qui le touche a bougé) | à la frame qui suit la frontière |
| le module propriétaire, pour ce qu'il tient hors de l'ECS | l'appel `settings_changed(&mut self, set, changed_fields)` de son `RunningModule`, au point de service de la frontière, avec accès exclusif à ce qu'il possède `[à accorder avec core.md]` | à la frontière, seulement si un de ses champs a changé |
| la préparation du rendu | sa copie à l'extraction (§3.9) | à l'extraction suivante |
| les clients externes | le sujet `setting.changed {name, source, cause, invocation, old?, new?}` (anciennes et nouvelles valeurs seulement pour les scalaires : la charge reste de taille fixe) ; `cause` : écriture, profil, fait, fichier, limite, rechargement | à la frontière, s'il y a un abonné |

**Le démarrage est un changement comme un autre.** Au `start` d'un module, son
`settings_changed` est appelé avec **tous** les champs marqués changés, sur les valeurs
résolues : il n'existe pas de chemin où un effet ne serait porté que par un rappel
d'écriture et ne tournerait jamais au démarrage (CL-31, `AUT-F24`). Le test
`declared_default_is_running_value` le vérifie pour chaque ensemble.

**Une bascule de profil** (un sélecteur qui change) recalcule l'union des réglages de
l'ancien et du nouveau profil, listes triées précalculées au chargement : coût
proportionnel à la taille des profils, jamais au nombre total de réglages ni à la longueur
d'une chaîne recalculée en entier. Budget proposé : 200 réglages ≤ 100 µs
`[à mesurer : bench/reglages]`.

**Une source de fichier relue** est analysée en tâche de fond, comparée à l'ancienne hors
de la frame (liste des réglages dont l'entrée change), et **échangée** à la frontière :
seuls les réglages de la liste sont recalculés. Un fichier enregistré sans changement
donne une liste vide : rien n'est fait.

### 3.11 Les fichiers

**Format : TOML 1.1** (spécification publiée en décembre 2025, https://toml.io/en/v1.1.0),
identifiant `format = "t3dd.settings.v1"` en tête de chaque fichier. Choix fait sur les
trois critères de DEC-102 (§10) ; ses chiffres attendent le banc préparatoire
`[à mesurer : banc préparatoire prep-reglages-formats]`. Une clé par ligne, des noms
pointés entre guillemets (`"shadow.atlas_size" = 2048`), triés par le registre quand il
écrit : un changement de valeur est un diff d'une ligne, et deux auteurs qui changent deux
réglages ne se gênent pas à la fusion.

| Fichier | Sections | Source |
|---------|----------|--------|
| `settings/project.toml` (projet) | `[values]`, `[select]`, `[platforms] order`, `[profiles.<sélecteur>.<nom>]` | projet |
| `settings/platforms/<nom>.toml` (projet) | `[match]`, `[values]`, `[select]`, `[limits]` | plateforme |
| `settings/profiles/*.toml` (moteur, projet) | `[profiles.<sélecteur>.<nom>]` | profils : n'entrent que par un choix |
| fichier utilisateur | `[values]`, `[select]`, `[meta]` (version du jeu, version du format) | utilisateur |
| un fichier passé à la ligne de commande (`--settings-file`) | `[values]`, `[select]` | session |

**Ce que l'essai a vérifié** (projet d'essai hors du dépôt, toolchain 1.99.1) :

- `toml` 1.2.1 lit chaque valeur dans son type : `"abc"` et `2.7` pour un `u32`, `"On"`
  pour un `bool` sont refusés avec un message (« invalid type: string "abc", expected
  u32 ») ; rien n'est converti ;
- `toml_edit` 0.25.19 change une clé dans un fichier commenté et rend un texte où seule la
  ligne de cette clé a changé, commentaires et ordre gardés ;
- `toml`, `toml_parser` (sans son option `unsafe`, que `toml` n'active pas),
  `toml_writer`, `toml_datetime` et `serde_spanned` se déclarent `forbid(unsafe_code)` ;
  `toml_edit` ne contient aucun `unsafe` (lu dans leur source).

**Lire sans bloquer.** Au démarrage, avant la première frame, les fichiers sont lus et
analysés en **tâches de fond**, en parallèle de l'étape `declare` des modules ; le gel du
registre attend leurs résultats, pas la frame (il n'y en a pas encore). Ensuite, toute
lecture (commande `setting.file.reload`, scène chargée) se fait en tâche de fond et
arrive à la frontière comme une source prête à échanger (§3.10). Une frame ne lit jamais
un fichier (D13).

**Écrire sans bloquer, sans perdre.** Une écriture de fichier (`setting.user.set`,
`setting.project.set`, `setting.save`…) est une commande de classe `persist` (`commandes.md`
§3.4) : la valeur est posée dans la source à la frontière, puis le fichier est écrit par
une tâche de fond, dans un fichier temporaire renommé ensuite, la version précédente
gardée en copie (`settings.backup_copies`). Les fichiers de l'auteur sont **édités** par
`toml_edit`, qui garde ses commentaires et son ordre ; si le fichier a changé sur le
disque depuis sa lecture (empreinte de contenu), l'écriture est refusée par
`command.conflict`, avec la commande qui le relit.

**Le fichier utilisateur garde des choix, pas des différences.** Chaque valeur que
l'utilisateur a **choisie** y est écrite, même égale au défaut du moment ;
`setting.user.clear` la retire (Q-16, `AUT-F27`, CL-26 dépassé). Il vit hors du projet,
dans le dossier de configuration de l'utilisateur de la plateforme (`~/Library/Application
Support/<studio>/<jeu>/settings.toml` sous macOS ; `%APPDATA%` sous Windows ;
`$XDG_CONFIG_HOME` sous Linux), chemin réglable (`settings.user_file`). Un fichier
utilisateur illisible ne fait jamais tomber le jeu : il est signalé, mis de côté sous un
autre nom (rien n'est effacé), et le jeu démarre sur les autres sources.

**Noms inconnus, modules absents, versions** (EX-18, EX-23). À la lecture d'un fichier :

| Ligne | Ce qui se passe |
|-------|-----------------|
| nom inconnu, domaine connu ou inconnu | erreur `setting.unknown` avec le fichier, la ligne, la colonne et les noms proches ; la ligne n'est pas appliquée ; le reste du fichier l'est. Avec `settings.strict_files` (CI), le démarrage échoue |
| domaine d'un module que le projet ne prend pas | la ligne est **gardée** dans le fichier (jamais réécrite ni effacée), non appliquée, signalée par `setting.file.check` et au journal ; elle reprend effet si le module est ajouté |
| ancien nom (`renamed_from`) | appliquée au nouveau nom ; `setting.file.migrate` réécrit le fichier ; le rapport dit ce qui est renommé |
| réglage retiré du moteur | non appliquée ; le rapport de migration la liste comme abandonnée, avec sa valeur, et la ligne reste dans le fichier tant qu'on ne migre pas |
| valeur hors type ou hors bornes | erreur avec ligne et colonne, la ligne n'est pas appliquée |
| `format` plus récent que le moteur | `setting.file_version_too_new` : le fichier n'est pas lu, et n'est jamais réécrit par un moteur plus ancien |

**Dans un jeu livré**, il n'y a pas de dossier de projet : les sources projet et
plateforme et les profils arrivent comme une **table déjà validée** (noms résolus en
identifiants, valeurs typées, positions d'origine gardées pour la provenance), produite au
build ; sa forme cuite est à `assets.md` (P4) et `application-native.md` (P7). Seul le
fichier utilisateur est lu et écrit comme texte par le jeu livré.

### 3.12 La ligne de commande

`--set nom=valeur` (répétable), `--settings-file chemin` et `--fact nom=valeur` (mode
développement). Elles écrivent dans la source **session**, avant le gel du registre, dans
l'ordre des arguments, par la même fonction que les autres chemins (§3.8) : une valeur
fausse fait échouer le lancement avec le statut 2 de `commandes.md` §3.12.1 et un message
qui donne la plage admise. Choisir un profil est un `--set` de son sélecteur. La provenance
dit « session, ligne de commande, argument n » (Q-17). Dans un jeu livré, seuls les
réglages `writer = player` sont acceptés (§3.8 ; question au mainteneur, §13).

### 3.13 Les réglages de build

Un réglage de build reste un réglage : déclaré, décrit, borné, lisible par commande ; sa
valeur se change par la configuration du build, jamais en éditant le code. Deux formes :

- un **choix ou un booléen** devient une **option Cargo** de la crate qui le déclare
  (`math.deterministic` → l'option `deterministic` de `t3dd_math`), choisie par le
  manifeste du jeu ;
- une **valeur numérique** est lue à la compilation dans la configuration de Cargo du
  projet (section `[env]`, écrite par la commande `project.build_setting.set` de l'outil
  `t3dd`),
  par `option_env!` et une analyse en fonction constante, avec le défaut déclaré quand
  elle manque. L'essai l'a compilé et lancé sur 1.99.1 : `u32::from_str_radix` est
  utilisable en contexte constant, une valeur fausse arrête la compilation, et Cargo
  recompile la crate quand la variable change (constaté : 4 096 puis 8 192).

**La frontière entre chaud et build se mesure.** Un réglage ne passe au build que si le
banc `bench/reglages`, scénario « build contre exécution », montre que le lire comme champ
dans la boucle chaude qui l'utilise coûte plus que le bruit du banc et plus de 2 % du temps
de la boucle (par exemple parce qu'une constante permet de dérouler une boucle ou de
retirer une branche). Sans cette mesure, un réglage est à chaud.

### 3.14 Le schéma : formulaires de l'éditeur, vocabulaire des agents

`setting.get_schema` rend un document **JSON Schema 2020-12** de tous les réglages présents,
**construit une fois** au gel du registre, mis en cache avec son empreinte (comme le
catalogue des commandes) :

- par réglage : le schéma de son type, écrit par le rédacteur de schémas unique de
  `commandes.md` (§3.3.1) à partir des descripteurs de la réflexion et des attributs
  `range`, `length`, `pattern`, `unit` ; puis les métadonnées propres aux réglages, en
  mots-clés d'annotation (`x-t3dd-default` et `x-t3dd-default-origin`, `x-t3dd-sources`,
  `x-t3dd-writer`, `x-t3dd-takes-effect`, `x-t3dd-group`, `x-t3dd-module`,
  `x-t3dd-rebuilds`, `x-t3dd-since`) ;
- l'arbre des domaines et des groupes, qui donne à un formulaire ses sections ;
- les sélecteurs, leurs profils et la **table exacte de ce que chaque profil écrit** (la
  notion de la table des écritures par niveau de Trillion3D, étude §4.5) ;
- deux formes, comme le catalogue des commandes : `index` (noms, types, bornes, une ligne
  de description) et `full` (descriptions complètes), pour que le premier chargement de
  l'éditeur ou d'un agent reste petit (leçon de l'étude : 738 Kio ramenés à 215 Kio en
  séparant les aides).

L'éditeur (P3b) construit tous ses formulaires de réglages depuis ce document, sans
formulaire écrit à la main, et la validation qu'il fait en direct est un `setting.set` en
essai à blanc : il ne peut pas annoncer une borne que le registre n'applique pas. La page
de manuel des réglages (`docs/manual/settings.md`, en anglais) est générée du même
document : l'aide ne peut pas dériver du code (Trillion3D, étude §8, piège 6).

**Reproductible (REG-10).** `setting.export` rend l'ensemble des valeurs effectives avec
leur provenance (format `t3dd.settings.v1`, section `[values]`, plus les faits) ;
`setting.import` le réapplique dans la session. La commande de chaque banc enregistre
`setting.export` à côté de ses résultats ; deux exports se comparent par `setting.diff`.

### 3.15 Aucune valeur de comportement en dur

Deux contrôles, l'un automatique, l'autre humain.

**Automatique : `dev.hardcoded.check`** (commande de l'outillage du dépôt, `xtask`, domaine
`dev`, `commandes.md` §3.14), lancée par `tools/check.sh` et par la CI. Elle analyse le
code Rust du moteur avec `syn` (option `full`, `visit`) et refuse tout **littéral
numérique** en position d'expression, sauf :

| Admis | Pourquoi |
|-------|----------|
| les attributs de déclaration (`#[setting(...)]`, `#[range]`, `#[length]`…) | c'est la déclaration elle-même |
| l'initialiseur d'un `const` ou d'un `static` dont la documentation commence par `Fixed (<sorte>):` avec l'une des quatre sortes de la règle n°4 (`math`, `format`, `standard`, `structure`) et une raison | une constante nommée et justifiée (règle n°4, « Ce qui reste une constante ») |
| les littéraux de la liste admise (`dev.hardcoded.allowed_literals`, défaut `0` et `1`) | un compteur qui démarre, un pas d'index ; pas une valeur de comportement |
| un littéral binaire ou hexadécimal opérande d'une opération de bits | un masque ou un décalage écrit en clair est un invariant de structure lisible |
| le code de test (`#[cfg(test)]`, `tests/`), les bancs et les exemples | hors du moteur livré |

Un tableau de taille littérale dans un type (`[u8; 32]`) doit passer par une constante
nommée et justifiée. Le taux de fausses alertes sur le code de P1 se mesure au premier lot
qui l'active `[à mesurer : dev.hardcoded.check sur le code de P1]` ; la liste admise est un
réglage, donc chaque élevé se discute et se trace.

**Humain : la relecture de conformité** garde ce qu'un outil ne peut pas juger : une
constante nommée « structure » qui est en fait un choix de comportement ; une valeur cachée
dans un calcul (`n / 2` où le 2 est une politique) ; un booléen littéral qui choisit un
comportement (`with_retry(true)`) ; un texte qui porte un comportement (un nom de fichier
par défaut) ; un défaut dont l'`origin` ne dit pas la vérité.

**Couverture (C-9, REG-13).** Le test `settings_coverage` parcourt toutes les déclarations
de toutes les crates du moteur, pour les trois compositions de modules du test de parité
de `commandes.md` (§12) : chaque réglage a un défaut dans ses bornes et son `origin`, des
bornes, une unité, une description, au moins une source autre que le défaut, un `writer`,
un moment d'effet (et sa raison s'il n'est pas immédiat), un groupe ou `group = none` ; il
se lit et s'écrit par le terminal, par MCP et par UTCP (aller-retour `setting.set` puis
`setting.get` sur chacune, par le banc de parité de `commandes.md`) ; et `setting.describe`
rend son schéma. Le résultat est un rapport (`setting.coverage.check`) que le rapport de
chaque chantier recopie, avec la liste des `to_measure`.

### 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| tous | la macro `Settings`, les six sources, les trois moments, les codes `setting.*`, le contrôle des valeurs en dur, le test C-9 | la liste de ses réglages et leurs défauts, dans sa table « Réglages » |
| `core.md` | l'ensemble de réglages de la façade pour les crates de couche 0 ; l'appel `settings_changed` ; les faits du socle | voir §13 |
| `commandes.md` | les commandes `setting.*` et le sujet `setting.changed` dans la forme de son §3.11 | voir §13 |
| `niveaux-de-rendu.md` (P3) | sélecteurs, profils, groupes, faits, limites, schéma des écritures par profil | le contenu des niveaux, la mesure de la machine, l'adaptation en cours de jeu |
| `scene.md` | le sens de la source « scène » et la validation des valeurs | leur stockage dans le document, les commandes `scene.setting.*` |
| `editeur.md` (P3b) | le schéma, les commandes, la provenance | les formulaires |
| `export-web.md` (P8b) | `setting.export` et le schéma | la table de correspondance avec Trillion3D (§8, « Export web ») |

## 4. API publique

Esquisses de signatures. Aucun générique dans l'API du registre entre crates (D14) :
les ensembles de réglages passent par un objet de trait et une table statique, les
réglages par une référence statique. La seule forme générique, `KeyedSetting<T>`, est un
conteneur, comme ceux de `core.md` §4.

```rust
// t3dd_settings_macros
#[proc_macro_derive(Settings, attributes(settings, setting))]   // emits a static SettingSetDecl and the impl below
#[proc_macro_derive(SettingChoice)]                               // closed choices; variant names in snake_case

// t3dd_settings — what a declaration produces (static data)
pub struct SettingSetDecl {
    pub domain: &'static str, pub type_name: &'static str, pub group: GroupName,
    pub settings: &'static [SettingDecl],
    pub new_default: fn(&DefaultContext<'_>) -> Box<dyn SettingSetValue>,   // host profile and facts, for `by_host` and `from_fact`
    pub check: Option<fn(&dyn SettingSetValue) -> Result<(), CombinationError>>,
}
pub struct SettingDecl { /* path, ty: &'static TypeDesc (reflection), default: DefaultRule, origin: DefaultOrigin,
                            unit, doc, sources: SourceSet, writer: Writer, takes_effect: TakesEffect, group,
                            rebuilds, keys, since, renamed_from, deprecated */ }
pub enum Source { Declared, Project, Platform, Scene, User, Session }
pub enum Writer { Author, Player }
pub enum TakesEffect { NextBoundary, Reload { target: ReloadTarget, reason: &'static str }, Build { reason: &'static str } }
pub enum ReloadTarget { Resource(&'static str), Scene, Module, Host }
pub enum SettingValue { Bool(bool), Signed(i64), Unsigned(u64), Float(f64), Choice(u16), Vector([f32; 4]),
                        Text(Box<str>), List(Box<[SettingValue]>) }      // 24 bytes (checked by the trial)
pub struct SettingRef { pub set: &'static SettingSetDecl, pub field: FieldIndex }   // one constant per field

/// Implemented by the derive. Read and write by index: commands, provenance, publication.
pub trait SettingSetValue: Send + Sync + 'static {
    fn decl(&self) -> &'static SettingSetDecl;
    fn read(&self, field: FieldIndex) -> SettingValue;
    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch>;   // never converts
    fn as_any(&self) -> &dyn core::any::Any;
}
pub struct KeyedSetting<T> { /* Box<[T]> sized at freeze, indexed by the key id */ }
pub struct FieldBits;   // changed fields of one set since the previous boundary

// building, before the first frame (the façade)
pub struct SettingsBuilder;
impl SettingsBuilder {
    pub fn new(directory: &'static [ModuleEntry], host: HostKind, profile: HostProfile) -> Self;
    pub fn add_set(&mut self, module: ModuleName, set: &'static SettingSetDecl) -> Result<(), SettingsError>;
    pub fn add_facts(&mut self, facts: &FactSet);
    pub fn add_source_file(&mut self, parsed: ParsedSettingsFile);       // parsed by a background task
    pub fn add_command_line(&mut self, arguments: &[RawSetting]);        // `--set`, `--settings-file`, `--fact`
    pub fn freeze(self) -> Result<(SettingsRegistry, FreezeReport), SettingsError>;
}

// the registry: one owner, changed only at the command boundary
pub struct SettingsRegistry;
impl SettingsRegistry {
    pub fn current(&self, set: &'static SettingSetDecl) -> &dyn SettingSetValue;    // start step, commands
    pub fn changed_fields(&self, set: &'static SettingSetDecl) -> &FieldBits;        // cleared at the next boundary
    pub fn schema(&self) -> &SchemaBytes;                                             // built once, fingerprinted
    pub fn apply(&mut self, change: SettingsChange, publish: &mut dyn SettingsPublisher) -> ChangeOutcome;
}
pub enum SettingsChange { Write(WriteRequest), Clear(ClearRequest), SwapSource(PreparedSource), Facts(FactSet), Reloaded(ReloadTarget) }

/// Where a set is published: the world's resource (ecs.md); never called when nothing changed.
pub trait SettingsPublisher {
    fn publish_field(&mut self, set: &'static SettingSetDecl, value: &dyn SettingSetValue, field: FieldIndex);
}

// files, off the frame (background tasks)
pub fn parse_settings_file(text: &str, origin: FileOrigin, index: &DeclIndex) -> ParsedSettingsFile;  // never panics
pub fn prepare_source(old: &SourceSnapshot, new: ParsedSettingsFile) -> PreparedSource;               // diff off the frame
pub fn edit_settings_file(text: &str, edits: &[FileEdit]) -> Result<String, SettingsFileError>;       // keeps comments and order
```

Une structure de réglages publiée se lit dans un système par l'accès aux ressources de
l'ECS (`Res<ShadowSettings>` ou sa forme dans `ecs.md`) ; un code de jeu ou un test
**écrit** un réglage seulement par une commande (`setting.set`, envoyée par le
`CommandSender` de `commandes.md` avec un `SettingRef` et une valeur typée) : il n'existe
pas d'autre chemin d'écriture (REG-4).

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Lecture d'un réglage | tout système, en parallèle | à chaque usage | aucune : lecture d'un champ d'une ressource déclarée en lecture ; l'ordonnanceur parallélise comme pour toute ressource lue `[à accorder avec ecs.md]` |
| `declare` des ensembles | tâches de démarrage, en parallèle (`core.md` §3.7) | démarrage | valeurs privées fusionnées dans l'ordre du tri des modules |
| Lecture et analyse des fichiers, faits du socle | tâches de fond (`BackgroundRunner`, `ordonnanceur.md`) | démarrage, puis à la demande | rien de partagé : chaque tâche rend un `ParsedSettingsFile` |
| Gel et première résolution | thread de démarrage de la façade | avant le démarrage des services du socle qui lisent leurs réglages, et avant la première frame `[à accorder avec core.md]` | accès exclusif |
| Écritures, effacements, échange d'une source, faits nouveaux, rechargement d'une cible | **frontière de commandes** (`commandes.md` §5), phase `frame_boundary`, dans l'ordre total des commandes | à la frontière qui suit l'arrivée | accès exclusif : aucun système ne tourne ; aucun verrou |
| Publication des champs changés | la même frontière | seulement si un champ a changé | accès en écriture à la ressource, déjà détenu par la frontière |
| `settings_changed` des modules | point de service de la frontière (`core.md` §3.7) | seulement pour les ensembles changés | accès exclusif au module |
| Copie pour la préparation du rendu | extraction de la frame en vol (`frame.md`) | seulement les ensembles dont le tic a avancé | lecture de la ressource à un point où la simulation ne l'écrit pas `[à accorder avec frame.md]` |
| Lectures par commande (`setting.get`, `setting.source.list`, `setting.pending.list`) | frontière de commandes | à la frontière qui suit | état cohérent sans copie publiée ; latence d'au plus une frame plus le lien |
| Lectures de métadonnées figées (`setting.list`, `setting.describe`, `setting.search`, `setting.get_schema`) | thread de l'appelant, phase `immediate` | tout de suite | données figées au gel, lues sans verrou |
| Écriture d'un fichier | tâche de fond | après la frontière qui a posé la valeur | la tâche reçoit une copie du texte à écrire |
| Libération des anciennes valeurs (textes, listes, sources échangées) | tâche de fond | après la frontière | la frontière les rend par une file ; elle ne libère rien elle-même |

**Place dans le pipelining** (D3) : les changements s'appliquent à la frontière qui précède
la simulation du pas N+1 ; la préparation du rendu de la frame N, qui tourne en même
temps, garde la copie qu'elle a extraite ; le GPU N-1 n'est touché par rien. Aucun étage
n'attend le registre.

**Ce que la frame fait quand rien ne change** : rien. Le registre n'a pas de tâche par
frame ; la frontière de commandes ne l'appelle que si une commande, une source prête ou un
fait nouveau est en file (une lecture atomique, chez `commandes.md`).

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin de la frame ? |
|--------|------------|--------------|-----------------------------|
| déclarations (`SettingSetDecl`, `SettingDecl`, descripteurs de type) | statiques, dans le binaire | programme | lues seulement ; environ 200 octets par réglage `[à mesurer]` |
| index nom → réglage | `FastMap` (`core.md`), construit au gel | session | non : commandes et fichiers seulement |
| sources **session** et **utilisateur** | un tableau dense par source, une case de 24 octets par réglage, alloué au gel | session | oui, à la frontière : écriture dans une case préallouée, aucune allocation |
| sources **projet**, **plateforme**, **scène**, profils | tables creuses triées par identifiant (identifiant, valeur, position d'origine : environ 40 octets par entrée présente), construites en tâche de fond | jusqu'au prochain échange | échangées à la frontière (un déplacement de pointeur) ; l'ancienne table est libérée en tâche de fond |
| valeurs effectives, position gagnante | tableau dense : 24 + 2 octets par réglage | session | oui : lues et écrites sans allocation |
| valeurs qui tournent d'un réglage en attente de rechargement | table creuse, seulement pour ces réglages | jusqu'au rechargement de la cible | écrite à la frontière dans une table préallouée à la taille du nombre de réglages à rechargement |
| structures résolues, et leurs copies publiées | une par ensemble présent ; la copie publiée est une ressource de l'ECS | tant que le module est présent ; la ressource, tant qu'il est allumé | écrites champ par champ, sans allocation |
| bits des champs changés | un mot de 64 bits par 64 champs, par ensemble | session | oui, sans allocation |
| texte et listes nouveaux | alloués par le thread qui désérialise l'appel (point d'entrée, interface) ou par la tâche qui lit un fichier, **jamais** par la frontière (`commandes.md` §6) | jusqu'au remplacement | la frontière déplace la valeur ; l'ancienne repart en tâche de fond |
| schéma, en deux formes | un bloc construit au gel | session | non |

**Budget, pour 2 000 réglages** (l'ordre de grandeur attendu à la fin de P3) : environ
400 Kio de déclarations dans le binaire, 150 Kio en mémoire hors schéma ; pour 10 000
réglages, environ cinq fois plus `[à mesurer : banc annoncé bench/reglages, scénario
« gel »]`. Gel et première résolution de 10 000 réglages : ≤ 5 ms au démarrage
(`settings.freeze_budget_ms`). **Zéro allocation** sur le thread de la frontière pour une
écriture, un effacement, l'échange d'une source préparée et une bascule de profil.

**Quand rien ne change** : aucune allocation, aucune résolution, aucune copie, aucun
événement ; le test `no_work_when_nothing_changes` le compte.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun `Rc`/`Arc` : le registre a un seul propriétaire ; les déclarations sont statiques et désignées par `SettingRef` ; les structures publiées sont des ressources de l'ECS, des valeurs ordinaires | relecture ; aucune occurrence de `Rc` ni `Arc` dans la crate (contrôle de la relecture complète) |
| D2 | oui | Aucun thread des réglages ; les lectures sont parallèles (ressource en lecture) ; les écritures se font au point de synchronisation de la frontière, en lot ; lecture et écriture des fichiers en tâches de fond | test `systems_read_settings_in_parallel` (deux systèmes lecteurs dans la même étape) `[à accorder avec ecs.md et ordonnanceur.md]` |
| D3 | oui | La préparation du rendu garde, pour sa frame en vol, la copie des réglages qu'elle a extraite ; un changement ne fait attendre aucun étage | test `render_slot_keeps_its_settings` (un changement pendant la préparation de la frame N n'apparaît qu'en N+1) `[à accorder avec frame.md]` |
| D4 | oui | Sources denses préallouées, profils en listes précalculées, valeurs allouées hors de la frontière et libérées en tâche de fond ; lecture = champ | tests C-2 `boundary_write_allocates_nothing`, `hot_read_allocates_nothing` ; l'essai de §3.9 (0 allocation) |
| D5 | oui | Déclaration par une macro dérivée, à la compilation ; tables statiques ; aucune réflexion à l'exécution sur le chemin d'une lecture ou d'une écriture ; le schéma est écrit une fois | compteur `schema_builds` = 1 après démarrage (test) ; relecture de la macro |
| D6 | non | Sans objet en P1 : aucun pipeline. L'attribut `rebuilds = pipelines` dit à P2 quels réglages changent la clé d'un pipeline, pour qu'il compile d'avance les variantes atteignables | P2 |
| D7 | non | Sans objet : aucun rendu | — |
| D8 | non | Sans objet : aucune synchronisation GPU | — |
| D9 | oui | Profils, conditions de plateforme, limites : des données, sans langage ni expression évaluée (conditions d'égalité, d'appartenance et de bornes sur des faits typés) | relecture du format `t3dd.settings.v1` ; tests de chargement |
| D10 | oui | Un réglage change à chaud par défaut, sans redémarrage ; ajouter un réglage = un champ, recompilé par l'incrémental ; les fichiers se relisent par commande sans relancer | C-1 mesuré avec les crates des réglages (rapport de P1) ; test `file_reload_applies_without_restart` |
| D11 | oui, pour sa part | Un fichier ou une valeur fautifs ne font jamais tomber l'hôte : l'analyse rend des erreurs, jamais une panique ; un fichier utilisateur illisible est mis de côté et signalé | test `parse_never_panics` (entrées aléatoires) ; test `broken_user_file_starts_on_defaults` |
| D12 | non | Sans objet en P1 : les réglages sont locaux. Prévu : un réglage qui change la simulation partagée est `writer = author` et sa valeur viendra du serveur en P9 (`reseau.md`) ; un réglage de position utilise les types de `t3dd_math` | P9 |
| D13 | oui | Aucune entrée-sortie dans une frame : fichiers lus, comparés et écrits en tâche de fond, échangés à la frontière ; le jeu livré lit une table déjà validée | relecture ; banc `bench/reglages` : aucune frontière au-delà du budget pendant une relecture de fichier de 10 000 clés |
| D14 | oui | Pas de générique dans l'API du registre ; macros dans une crate à part ; ce que la macro produit tient en une table et deux `match` par ensemble | C-1 (rapport de P1) ; temps de build de la crate de macros publié |
| D15 | oui | Aucune attente bloquante ; travail d'une frontière borné par réglage changé ; grosses préparations hors de la frame ; la frontière garde son budget (`command.boundary_budget_us`) | banc `bench/reglages` : temps de frontière au p99 sous une rafale de 1 000 écritures et pendant une bascule de profil de 200 réglages |
| D16 | oui | Aucun travail par frame ; une écriture identique ne prévient personne ; seuls les champs changés sont publiés ; la préparation du rendu ne copie que les ensembles changés ; une source relue sans différence ne déclenche rien | `no_work_when_nothing_changes` ; `identical_write_notifies_nobody` ; contribution à C-5 sur `p1-simulation` (dans le bruit du banc) |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `AUT-F14` disponibilité selon le type de build | le même registre dans tous les builds ; un jeu livré limite l'écriture par des droits déclarés, pas en retirant le registre | test : un hôte au profil « jeu livré » lit tous les réglages et écrit ceux du joueur |
| `AUT-F19` ordre qui contredit l'intuition | six sources, une règle ; le joueur bat l'auteur pour ce que l'auteur lui laisse ; la protection de la machine est une limite qui se dit | `user_level_choice_takes_effect` ; `masked_write_warns_and_names_source` |
| `AUT-F20` nom inconnu ignoré | erreur avec fichier, ligne, colonne et noms proches ; module absent : ligne gardée et signalée ; pas de variable fantôme | `unknown_name_in_file_reported_with_line`, `absent_module_line_kept_not_applied` |
| `AUT-F21` écriture non typée | lecture dans le type déclaré, sans conversion | `unconvertible_value_refused` (« abc », 2,7, « On ») |
| `AUT-F22` ni bornes, ni unité, ni description | obligatoires dans la déclaration, vérifiés à chaque écriture, publiés au schéma | C-9 ; `out_of_range_refused_with_range` |
| `AUT-F23` deux systèmes de déclaration | une déclaration, un défaut, un schéma | relecture ; `default_exists_once` (le défaut publié au schéma est celui du constructeur) |
| `AUT-F24` valeur déclarée ≠ effective | structure faite des défauts ; démarrage traité comme un changement de tous les champs | `declared_default_is_running_value` |
| `AUT-F25` moment d'effet non déclaré, redémarrage invisible | trois moments déclarés ; attente de rechargement lisible avec sa cible | `pending_reload_visible_until_target_reloads` |
| `AUT-F26` invalidation grossière | notification par valeur effective changée ; bits par champ ; rien pour une écriture identique | `identical_write_notifies_nobody`, `only_changed_fields_flagged` |
| `AUT-F27` intention perdue à l'enregistrement | le fichier utilisateur garde les choix explicites ; migration avec rapport | `user_choice_equal_to_default_is_kept`, `user_file_migration_reports_kept_renamed_dropped` |
| `AUT-F28` résultat à rang égal imprévisible | aucune source qui va et vient ; plateformes dans l'ordre écrit ; profils sans chevauchement ou avec préséance écrite | `same_inputs_same_result`, `profile_overlap_refused_unless_ordered` |
| `AUT-F29` retour d'écriture pauvre | état effectif relu, `unchanged`, `setting.masked`, refus typés | `write_returns_effective_state` (`commandes.md`) appliqué aux réglages |
| `AUT-F30` niveaux de qualité opaques | un niveau est un profil lisible ; écarts des groupes listés ; comparaison de deux profils | `selector_deviations_listed`, `profile_diff_lists_all_values` |
| `AUT-F31` chaîne de profils : cas dégénérés silencieux | profil inconnu, parent absent, cycle, profondeur : erreurs au chargement, avec la chaîne | `profile_cycle_refused`, `profile_unknown_parent_refused` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de référence |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-1` registre unique, déclaration unique, lecture sans coût | MUST | oui | §3.3, §3.9 | mesurable (`bench/reglages`) |
| `T-REG-3` test de couverture des réglages en CI | MUST | oui | §3.15, §12 | mesurable |
| `T-REG-2` niveaux de rendu | MUST (P3) | préparée | sélecteurs, profils, faits, limites (§3.5, §3.6) ; le contenu est à `niveaux-de-rendu.md` | — |
| `T-PIL-1`, `T-PIL-2`, `T-PIL-3` | MUST | oui (par `commandes.md`) | commandes génériques `setting.*` dans le registre de commandes ; elles marchent sans fenêtre ; elles entrent au test de parité | mesurable |
| `T-CPU-1` alignement, pas de faux partage | MUST | oui (ce qui le concerne) | le registre n'est écrit que par un thread ; les structures publiées sont lues seulement pendant les frames | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui (usage) | aucune allocation à la frontière ; libérations rendues aux tâches de fond | mesurable |
| `T-CPU-5` pas de mutex sur le chemin d'une frame | MUST | oui | aucun verrou : un seul écrivain, au point de synchronisation | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | fichiers en tâche de fond ; travail de la frontière borné | mesurable |
| `T-CPU-8` changements différés appliqués en lot | SHOULD | oui | les écritures de réglages sont des commandes appliquées à la frontière, avec la publication des ressources | mesurable |
| `T-CPU-2`, `T-CPU-4`, `T-CPU-6`, `T-CPU-7` | — | sans objet | aucune boucle de calcul, aucun thread à placer, aucun pas de simulation, aucun gros tas | — |

### État de l'art

Recherches du 2026-11-17. Rien ici ne touche à l'image ; le gain attendu est l'absence de
coût de la lecture et la prévisibilité, pas des images par seconde de plus.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Pile des origines d'une clé de réglage (chaque fichier qui l'a posée, la plus récente en tête) | registre de réglages d'O3DE, version 26.05 : https://docs.o3de.org/docs/api/frameworks/azcore/class_a_z_1_1_settings_registry_origin_tracker | répondre « d'où vient cette valeur » sans lire le journal | oui, et dépassée : la provenance donne aussi les valeurs masquées, la position (directe ou profil), la limite appliquée et ce qui reviendrait | `source_list_shows_what_comes_back` |
| Métadonnées de provenance portées par chaque valeur extraite, gardées à travers les fusions et dans les erreurs | `figment` 0.10.19 : https://docs.rs/figment | messages d'erreur qui nomment la source fautive | l'idée, oui ; la bibliothèque, non (§11) | `unknown_name_in_file_reported_with_line` |
| Spécialisations par plateforme : réglages surchargés par des étiquettes de fonctionnalité ; fichiers spécialisés par étiquette, dans un ordre fixé | Godot, étiquettes de fonctionnalité : https://docs.godotengine.org/en/4.4/tutorials/export/feature_tags.html ; O3DE, spécialisations : https://docs.o3de.org/docs/user-guide/settings/ | des valeurs par famille d'appareils sans copier le projet | oui, en fichiers de plateforme à conditions sur des faits, dans un ordre écrit ; dépassée : chez Godot la lecture ordinaire ignore les surcharges (il faut une autre fonction) ; ici il n'y a qu'une valeur effective, et les conditions se réévaluent quand un fait change | `platform_order_is_written_order`, `fact_change_reresolves_only_affected` |
| Profils de build qui surchargent les réglages du projet et choisissent les niveaux de qualité inclus | Unity 6, « Customize settings with build profiles » : https://docs.unity3d.com/Manual/build-profiles-override-settings.html (lu par résumé de recherche) | — | non sous cette forme : la plateforme se choisit à l'exécution par les faits, pas au build ; le build ne fixe que les réglages de build (§3.13) | — |
| Portées déclarées par réglage (application, machine, espace de travail, ressource, langage) | Visual Studio Code, « User and workspace settings » : https://code.visualstudio.com/docs/configure/settings (lu par résumé de recherche) | dire où un réglage a le droit d'être posé | oui : `sources` et `writer` par réglage (§3.3) | C-9 (présence) ; `setting.source_not_allowed` testé |
| Configuration typée avec contraintes évaluées et modèles amendables | Pkl, publié par Apple le 2024-02-01 : https://pkl-lang.org/blog/introducing-pkl.html | refuser une valeur fausse avant qu'elle serve | l'idée (types, bornes, contrôles de combinaison), oui ; le langage, non : un fichier de réglages reste une donnée sans évaluation (D9) | `invalid_combination_names_settings` |
| TOML 1.1 (tables en ligne sur plusieurs lignes, nouvelles séquences d'échappement) et édition qui garde la forme | https://toml.io/en/v1.1.0 (publiée en décembre 2025) ; `toml_edit` 0.25.19 | fichiers lisibles, commentés, fusionnables ligne à ligne, que l'éditeur modifie sans les réécrire | oui | `[à mesurer : banc préparatoire prep-reglages-formats]` ; essai d'édition (§3.11) |
| Détection de changement des ressources de l'ECS (`is_changed`, écriture qui marque le tic) | Bevy, `DetectChanges` : https://docs.rs/bevy/latest/bevy/prelude/trait.DetectChanges.html | systèmes qui ne tournent que si leurs réglages changent | oui, par celle de notre ECS `[à accorder avec ecs.md]` ; dépassée par les bits par champ | `only_changed_fields_flagged` |
| Réflexion à une seule dérivation qui sert la sérialisation, l'affichage et l'analyse d'arguments | `facet` 0.50 (préversion) : https://crates.io/crates/facet | une dérivation pour le schéma et les fichiers | renvoyée à `ecs.md`, qui conçoit la réflexion : ce design en consomme les descripteurs | — |
| Schémas JSON 2020-12 d'où une interface tire ses formulaires | spécification JSON Schema 2020-12 ; pratique des générateurs de formulaires | formulaires de l'éditeur sans code écrit à la main | oui, par le rédacteur de schémas de `commandes.md` | `schema_matches_validation` (le schéma ne ment pas sur la validation) |

### Notions tirées de Trillion3D

Étude `trillion3d-niveaux-de-rendu.md` (lue le 2026-11-16). Le registre à sources
ordonnées, la validation, les refus nommés et le schéma généré sont du mainteneur (classe
3, étude §10.0) ; l'échelle, les groupes et les valeurs des niveaux, établis venir d'Unreal,
ne se reprennent pas et ne servent pas ici.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Registre typé à cinq sources (défaut, scène, qualité, page, éditeur), défaut qui référence la constante du moteur (§4.1) | dépassé : six sources, dont la plateforme et l'utilisateur ; les profils ne sont pas une source mais un choix dans une source ; le défaut n'existe qu'une fois | `same_inputs_same_result` |
| Un crochet n'est appelé que si la valeur résolue change ; une écriture cachée n'appelle rien (§4.1) | retenu ; dépassé : l'écrivain apprend qu'il est masqué, et par quoi | `identical_write_notifies_nobody`, `masked_write_warns_and_names_source` |
| Piège « réglage sans effet » : une valeur écrite à la main sur un groupe à niveau nommé est réécrite par le niveau (`noEffect`, §4.4 et §8, piège 1) | dépassé : un profil ne réécrit jamais une valeur directe ; la valeur directe de même source le bat toujours | `selecting_level_keeps_direct_values` |
| Un groupe posé à un niveau nommé écrase ce que la page avait posé à la main sur ses réglages (§4.1) | dépassé par la même règle | idem |
| Validation par type et bornes, refus nommés (§4.2) | retenu ; dépassé : codes stables, plage admise dans le message, limites d'appareil | `out_of_range_refused_with_range` |
| Réglages décidés à l'ouverture, écriture ensuite refusée (`atOpen`, §3.5) | dépassé : moment `reload` déclaré ; l'écriture est acceptée et l'attente se lit | `pending_reload_visible_until_target_reloads` |
| Un monde ouvert ne relit pas une nouvelle mesure de la machine (§3.3, piège 5, Q-10) | dépassé : un fait qui change réévalue les plateformes et prévient les consommateurs | `fact_change_reresolves_only_affected` |
| Réglages rangés ailleurs que leur sujet (§8, piège 7) | dépassé : le groupe se déclare à côté du réglage ; un profil qui sort de son groupe est refusé | `profile_writes_outside_group_refused` |
| Dérive de la documentation : un texte décrit un niveau qui n'est pas le bon (§8, piège 6) | dépassé : manuel et aides générés du schéma | `manual_matches_schema` |
| Schéma généré, aides séparées (738 Kio ramenés à 215 Kio, §4.5) | retenu : forme `index` et forme `full` | test : taille de la forme `index` publiée par le rapport |
| La lecture du résultat de mesure rendait les tableaux partagés, qu'un script pouvait modifier (`hardware`, §8) | sans objet en natif : une commande rend une copie sérialisée ; aucune référence au registre ne sort | — |
| Familles de réglages refusées tant que le module est éteint (§4.3) | changé : DEC-101 veut qu'un réglage d'un module éteint se lise et s'écrive, avec un avertissement ; seul un module absent n'a pas de réglages | `module_states_reported` (réglages) |
| Aucune préférence de qualité du joueur persistée par le jeu exporté (§4.4) | dépassé : source utilisateur, fichier de choix explicites | `user_choice_equal_to_default_is_kept` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Valeurs du projet et de la scène | gardée | la table de correspondance d'`export-web.md` relie chaque réglage exportable au réglage de Trillion3D (réglages du projet et de la scène de l'éditeur web) ; un réglage sans équivalent est listé avant l'export (T3D-8) |
| Sélecteurs et profils de niveaux de rendu | réduite | chaque profil est relié à un niveau de Trillion3D par la table de l'export ; ce qui ne correspond pas est listé |
| Fichiers de plateforme, conditions sur les faits, limites | réduite | l'export choisit une plateforme « web » du projet et l'aplatit en valeurs du projet ; les conditions et les limites ne passent pas |
| Source utilisateur, fichier du joueur | perdue | Trillion3D ne garde pas de préférence du joueur (étude §4.4) : listé comme perdu |
| Réglages de build | réduite | la valeur compilée devient une valeur du projet, ou est listée si le web n'a pas l'équivalent |
| Provenance, commandes `setting.*`, événements | perdue | outils du natif |

## 9. Surface de commande

Toutes les commandes sont **génériques** : aucune commande par réglage, le catalogue ne
grossit pas avec leur nombre (`commandes.md` §3.11). Domaine `setting`, du socle. Phases :
`immediate` pour les métadonnées figées, `frame_boundary` pour le reste, `background` pour
l'écriture d'un fichier après la pose à la frontière. Toutes rendent l'enveloppe
`t3dd.result.v1` et acceptent l'essai à blanc.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `setting.list` | `prefix?`, `module?`, `group?`, `changed_only?` (différent du défaut), `pending_only?`, `cursor?`, `limit?` | page : nom, type, valeur effective, source gagnante, unité, état du module | `observe` | non | — |
| `setting.search` | `query`, `limit?` | noms classés et leur ligne de description | `observe` | non | — |
| `setting.describe` | `name` | déclaration complète : schéma, défaut et origine, bornes et limites de l'appareil, unité, description, sources admises, `writer`, moment et raison, groupe, `rebuilds`, module et son état, `since`, `renamed_from` | `observe` | non | — |
| `setting.get_schema` | `format: index\|full`, `fingerprint_only?` | schéma JSON 2020-12 de tous les réglages présents, sélecteurs, profils et leurs écritures (§3.14) | `observe` | non | — |
| `setting.get` | `names` (un ou plusieurs) ou `prefix`, `facts?` (aperçu d'un autre appareil, sans effet) | valeur effective, valeur qui tourne, attente et cible, source et position gagnantes, limites appliquées | `observe` | non | — |
| `setting.source.list` | `name` | provenance complète (§3.7) | `observe` | non | — |
| `setting.pending.list` | — | réglages en attente de rechargement, leur cible, la valeur qui tourne et celle qui attend | `observe` | non | — |
| `setting.set` | `name`, `value`, `dry_run?` | état effectif relu ; avertissements | `control` : source session | non | `setting.changed` si la valeur effective change |
| `setting.clear` | `names` ou `prefix` ou `all`, `dry_run?` | réglages retirés de la session, valeurs qui reparaissent | `control` | non | `setting.changed` |
| `setting.user.set`, `setting.user.clear` | comme `setting.set`, `setting.clear` | état relu ; fichier utilisateur réécrit en tâche de fond | `persist` (copie précédente gardée) | non | `setting.changed`, `setting.file.changed` |
| `setting.project.set`, `setting.project.clear` | idem ; `select` pour un choix de profil | état relu ; `settings/project.toml` édité en gardant sa forme | `persist` | non | idem |
| `setting.platform.set`, `setting.platform.clear` | `platform`, puis idem ; `limit {min?, max?}` pour une limite | idem, sur le fichier de la plateforme | `persist` | non | idem |
| `setting.save` | `names` ou `prefix` ou `all`, `to: user\|project\|platform`, `platform?`, `keep_in_session?` | valeurs déplacées de la session vers le fichier visé | `persist` | non | `setting.file.changed` |
| `setting.export` | `path?`, `include: effective\|explicit`, `with_provenance?` | ensemble des valeurs (REG-10), ou chemin écrit | `observe` sans `path`, `persist` avec | non | — |
| `setting.import` | `path` ou `values` | valeurs posées dans la session, refus ligne par ligne | `control` | non | `setting.changed` |
| `setting.diff` | `a`, `b` : chacun un export, un fichier ou une source | réglages qui diffèrent, avec les deux valeurs | `observe` | non | — |
| `setting.selector.list` | — | sélecteurs, leurs profils, le profil actif, la source du choix, les groupes qui s'écartent du profil global | `observe` | non | — |
| `setting.profile.list` | `selector?` | profils, fichiers, parents | `observe` | non | — |
| `setting.profile.describe` | `selector`, `profile` | valeurs posées (chaîne de parents résolue), groupe, fichier et lignes | `observe` | non | — |
| `setting.profile.diff` | `selector`, `a`, `b` | réglages qui diffèrent entre deux profils (comparer deux niveaux, EX-20) | `observe` | non | — |
| `setting.profile.check` | — | chevauchements, cycles, parents absents, profondeur, écritures hors groupe, profils du projet qui remplacent ceux du moteur | `observe` | non | — |
| `setting.platform.list` | — | fichiers de plateforme dans l'ordre du projet, résultat de leurs conditions et la raison, limites | `observe` | non | — |
| `setting.fact.list` | — | faits, leur valeur, leur fournisseur, simulés ou non | `observe` | non | — |
| `setting.fact.simulate` | `facts` | faits remplacés pour la session (développement seulement) ; réglages changés | `control` | non | `setting.fact.changed`, `setting.changed` |
| `setting.fact.clear` | `names?` | faits réels rendus | `control` | non | idem |
| `setting.file.list` | — | fichiers lus : source, chemin, format, empreinte, état, erreurs, lignes gardées d'un module absent | `observe` | non | — |
| `setting.file.check` | `path?` | erreurs et avertissements avec ligne et colonne ; valeurs du projet masquées sur chaque plateforme | `observe` | non | — |
| `setting.file.reload` | `path?` (tous si absent) | sources relues ; réglages changés | `control` | non | `setting.file.changed`, `setting.changed` |
| `setting.file.migrate` | `path` | fichier réécrit : noms renommés, format monté ; rapport gardé, renommé, abandonné | `persist` | non | `setting.file.changed` |
| `setting.coverage.check` | — | rapport C-9 : réglages incomplets, `to_measure` restants | `observe` | non | — |
| `project.build_setting.set` (outil `t3dd`, domaine `project`) | `name`, `value`, `project` | configuration du build du projet écrite (option ou `[env]`, §3.13) ; un nouveau build est nécessaire | `persist` | non | — |
| `project.build_setting.list` (outil `t3dd`) | `project` | réglages de build, valeur configurée, valeur du dernier build | `observe` | non | — |

Commandes déclarées par d'autres designs avec ce mécanisme : `scene.setting.set`,
`scene.setting.clear`, `scene.setting.list` (source scène, classe `edit`, un pas
d'annulation : `scene.md`) ; `dev.hardcoded.check` (outillage du dépôt, `xtask`, §3.15).
Le verbe `reload` n'est pas dans la liste de `commandes.md` §9.3 : ce design en demande
l'ajout (« relire depuis le disque et appliquer », §13).

Sujets d'événements : `setting.changed {name, source, cause, invocation, old?, new?}` ;
`setting.pending.changed {name, target, state}` ; `setting.file.changed {path, source,
changed_count}` ; `setting.fact.changed {names}`.

Codes d'erreur du domaine `setting` (liste fermée, `commandes.md` §3.5.3) : `unknown`,
`source_not_allowed`, `not_writable_by_player`, `wrong_type`, `out_of_range`,
`not_in_choices`, `beyond_device_limit`, `build_time`, `invalid_combination`,
`text_too_long`, `list_too_long`, `profile_unknown`, `profile_cycle`, `profile_too_deep`,
`profile_overlap`, `profile_outside_group`, `platform_not_listed`, `file_invalid`,
`file_version_too_new`. Avertissements typés : `masked`, `clamped`, `module_off`,
`pending_reload`, `lost_at_close`, `module_absent_kept`, `profile_replaced`.

Ce qui ne peut pas être exposé : rien. Un réglage de build ne s'écrit pas à l'exécution,
mais il se lit, et sa commande d'écriture existe dans l'outil `t3dd`.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `settings.strict_files` | booléen | faux : une erreur dans un fichier est signalée, le reste s'applique ; la CI le pose à vrai par `--set` (raisonnement : un jeu ne doit pas refuser de démarrer pour une ligne fausse ; la CI doit la refuser) | — | — | projet, session ; auteur | au prochain chargement des fichiers (`reload(resource("settings_files"))`) | — |
| `settings.user_file` | chemin | dossier de configuration de l'utilisateur de la plateforme (§3.11) : convention de chaque système | longueur ≤ `settings.max_text_bytes` | — | projet, session ; auteur | rechargement de l'hôte | — |
| `settings.user_save_delay_ms` | entier | 500 : regroupe en un enregistrement les écritures d'un curseur d'options qu'on fait glisser ; à mesurer sur un menu réel (P6b) | 0 à 60 000 | ms | projet, utilisateur, session ; joueur | immédiat | — |
| `settings.backup_copies` | entier | 1 : la version précédente d'un fichier écrit est gardée (raisonnement : classe `persist`, récupérable) | 0 à 16 | copies | projet, utilisateur ; auteur | immédiat | — |
| `settings.max_text_bytes` | entier | 4 096 : un chemin long ou une courte phrase ; à revoir sur l'usage | 16 à 1 048 576 | octets | projet ; auteur | immédiat | — |
| `settings.max_list_items` | entier | 1 024 | 1 à 1 048 576 | éléments | projet ; auteur | immédiat | — |
| `settings.max_profile_depth` | entier | 8 parents : au-delà, une chaîne n'est plus lisible par un auteur | 1 à 64 | profils | projet ; auteur | au prochain chargement des fichiers | — |
| `settings.profile_limit_policy` | choix : `clamp`, `refuse` | `clamp` : une valeur de profil au-delà d'une limite d'appareil est ramenée, avec un avertissement (§3.6) | — | — | projet, session ; auteur | au prochain chargement des fichiers | — |
| `settings.suggestions` | entier | 3 noms proches pour un nom inconnu | 0 à 16 | noms | utilisateur, session ; joueur | immédiat | — |
| `settings.event_values` | booléen | vrai : `setting.changed` porte l'ancienne et la nouvelle valeur d'un réglage scalaire | — | — | session ; auteur | immédiat | — |
| `settings.freeze_budget_ms` | entier | 5 : au-delà, un avertissement au journal nomme les étapes lentes du gel ; à mesurer (`bench/reglages`, « gel ») | 1 à 60 000 | ms | projet ; auteur | rechargement de l'hôte | — |
| `dev.hardcoded.allowed_literals` | liste d'entiers | `[0, 1]` (§3.15) | 16 éléments au plus | — | projet du dépôt ; auteur | au prochain lancement de la commande | — |
| `dev.hardcoded.paths` | liste de chemins | le code des crates du moteur (`crates/*/src`) | 256 éléments au plus | — | projet du dépôt ; auteur | au prochain lancement de la commande | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| nombre et ordre des sources | six, §3.4 | contrat : changer l'ordre changerait le sens de tous les fichiers existants (EX-22) |
| règle de composition des profils | §3.4 | contrat, pour la même raison |
| moments de prise d'effet | trois, et quatre sortes de cible | règle n°4 |
| identifiant du format | `t3dd.settings.v1` | identifiant de format |
| liste des types admis dans une structure de réglages | §3.3 | contrat de la macro : un type à mutabilité intérieure ferait de la lecture autre chose qu'une lecture de champ |
| taille d'une valeur scalaire | 24 octets | invariant de structure (stockage dense) |
| grammaire des noms | celle de `commandes.md` §9.3 | contrat de nommage, vérifié par test |
| codes d'erreur et avertissements `setting.*` | §9 | contrat stable : un code ne change jamais de sens |
| les quatre sortes de constantes du contrôle des valeurs en dur | `math`, `format`, `standard`, `structure` | règle n°4, « Ce qui reste une constante » |

### Dans l'éditeur

Sans objet en P1 : l'éditeur arrive en P3b (DEC-063). Ce que ce design lui impose : tous
les formulaires de réglages sont tirés de `setting.get_schema` ; une case modifiée appelle
`setting.set` en essai à blanc pour valider, puis la commande de la source visée ; à côté
de chaque valeur, la source gagnante et un accès à `setting.source.list` ; un réglage
masqué ou ramené par une limite le montre ; un réglage en attente de rechargement le dit,
avec sa cible. Le panneau des réglages et celui des niveaux de rendu se conçoivent dans
`editeur.md` (P3b) et `niveaux-de-rendu.md` (P3).

## 10. Stack et dépendances

Trois critères (DEC-102) : ce que chaque candidate sait faire face aux besoins, chantiers
à venir compris ; sa vitesse mesurée ; ce que changer toucherait.

**Le format des fichiers.**

| Besoin du moteur (et le chantier où il arrive) | TOML (`toml` + `toml_edit`) | KDL (`kdl`) | JSON (`serde_json`) | RON (`ron`) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------|------|------|-----------------------------------------------|
| commentaires dans un fichier de l'auteur (P1) | offert | offert | absent | offert | un format sans commentaires ne se complète pas |
| éditer une clé sans réécrire le fichier (éditeur P3b, outil P1) | offert (`toml_edit`, essayé) | offert (description de la bibliothèque, non essayé) | absent | absent | écrire nous-mêmes un éditeur qui garde la forme : un analyseur complet de plus |
| un diff d'une ligne par changement, fusion simple dans un outil de versions (P1, travail à plusieurs en P8) | offert (une clé par ligne) | offert | partiel (virgules, accolades) | partiel | — |
| valeurs typées, aucune conversion implicite (`AUT-F21`) | offert (essayé) | offert | offert | offert | — |
| norme stable et outils tiers (coloration, validation) | offert (TOML 1.1, décembre 2025) | partiel (KDL 2, peu d'outils) | offert | partiel (format propre à Rust) | — |
| conversion vers l'export web (P8b) | offert : table typée | offert | offert | offert | — |
| profils par appareil, conditions en données (P1, P3) | offert (tables) | offert (nœuds) | offert | offert | — |
| Rust sûr | `forbid(unsafe_code)` dans `toml`, `toml_parser`, `toml_writer`, `toml_datetime`, `serde_spanned` ; aucun `unsafe` dans `toml_edit` ; `winnow` en contient (46 occurrences, surtout des variantes non vérifiées de découpage) | aucun `unsafe` dans `kdl` (compté) ; tire `miette` | `unsafe` éprouvé | 8 occurrences | — |
| poids dans un jeu livré | `[à mesurer : prep-reglages-formats, F6]` | idem | déjà lié par `t3dd_command` | idem | — |
| vitesse de lecture et d'édition | `[à mesurer : prep-reglages-formats, F1 à F4]` | idem | idem | idem | — |

**Choix** : TOML, lu par `toml`, édité par `toml_edit` dans l'éditeur et dans l'outil ;
KDL en seconde candidate ; JSON pour le fichier utilisateur du jeu livré si TOML y pèse
trop. Règle de décision complète dans la demande de banc préparatoire. **Ce que changer
toucherait** : le format ne vit que dans le module `file` de `t3dd_settings` (lecture,
écriture, édition) ; le reste du registre ne voit que des tables typées
(`ParsedSettingsFile`) ; changer de format, c'est réécrire ce module et migrer les fichiers
par `setting.file.migrate`, sans toucher une seule déclaration ni un seul consommateur.

**Les bibliothèques de configuration** (`figment` 0.10.19, `config` 0.15.27) ne sont pas
retenues : elles fusionnent des arbres par clés textuelles et rendent les valeurs par
désérialisation, ce qui alloue et cherche par nom à chaque extraction ; aucune ne connaît
les profils, les limites ni la lecture par champ. Leur idée de provenance est retenue
(§8).

**Licences**, résolues le 2026-11-17 dans un projet d'essai hors du dépôt, avec les
options ci-dessous, puis `cargo deny` 0.21.0 avec le `deny.toml` du dépôt :
`bans ok, licenses ok, sources ok` (un avertissement : deux versions de `winnow`, l'une
tirée par `kdl` seulement).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `toml` | 1.2.1+spec-1.1.0 | sans défaut ; `std`, `parse`, `serde`, `display` | MIT OR Apache-2.0 | `toml_parser` 1.1.5, `toml_writer` 1.2.0, `toml_datetime` 1.1.3, `serde_spanned` 1.1.3 : MIT OR Apache-2.0 ; `winnow` 1.0.5 : MIT ; `serde_core` : MIT OR Apache-2.0 | admise |
| `toml_edit` | 0.25.19+spec-1.1.0 | sans défaut ; `parse`, `display` | MIT OR Apache-2.0 | `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` : Apache-2.0 OR MIT ; chaîne de `toml` ci-dessus | admise ; éditeur et outil seulement, jeu livré selon la mesure F6 |
| `serde` | 1.0.229 | `derive` | MIT OR Apache-2.0 | déjà admise par `commandes.md` | admise |
| `kdl` (seconde candidate, pour le banc) | 6.7.1 | sans défaut | Apache-2.0 | `miette` 7.6.0 : Apache-2.0 ; `winnow` 0.7.15 : MIT ; `unicode-width` : MIT OR Apache-2.0 | admise si retenue |
| `syn`, `quote`, `proc-macro2` | celles de `t3dd_command_macros` (résolues ici : `syn` 3.0.10, `quote` 1.0.47, `proc-macro2` 1.0.107) | `syn` : `full`, `visit` pour `dev.hardcoded.check` ; dérivation : celles des macros de commandes | MIT OR Apache-2.0 ; `unicode-ident` : (MIT OR Apache-2.0) AND Unicode-3.0 | admise | `t3dd_settings_macros` ; `xtask` (contrôle des valeurs en dur) |

### Frontières non Rust

Aucune. Tout tient en Rust sûr : lecture et écriture de fichiers par la bibliothèque
standard, chemins de configuration de l'utilisateur par les variables d'environnement de
chaque système, faits du socle par les interfaces que fournissent `core.md` et
`ordonnanceur.md`. Les bibliothèques tierces qui contiennent du `unsafe` : `winnow`
(analyseur éprouvé, utilisé par Cargo lui-même au travers de `toml`), `serde_json`,
`indexmap`, `hashbrown` (éprouvées, déjà dans l'arbre du moteur).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une source par mécanisme (qualité, profil, greffon, correctif, aperçu, valeur temporaire…), chacune à son rang | elle couvre chaque usage | c'est la pile de seize rangs de la spec (INV-11) : un ordre que personne ne devine (`AUT-F19`), des sources qui vont et viennent et dont le résultat dépend de l'ordre d'arrivée (`AUT-F28`) ; ici six sources et une règle de profils |
| Les profils d'appareil au-dessus du choix du joueur | protège la machine d'un choix trop lourd | le joueur ne voit plus l'effet de son choix (CL-22) ; la protection passe par des limites qui bornent sans masquer, et le disent |
| Des valeurs posées par un module dans les réglages d'un autre à son chargement | un module se configure seul | dernier chargé gagne (`AUT-F28`) ; remplacé par un profil livré par le module et choisi explicitement par le projet |
| Une pile de sauvegarde pour revenir en arrière d'un profil | défait proprement un remplacement | une restauration saute ce qui a été posé plus haut entre-temps (spec flux 6, étape 5) ; ici chaque source garde ses entrées, rien n'est écrasé, rien n'est à restaurer |
| Une variable fantôme pour un nom inconnu | une valeur peut précéder son module | une faute de frappe ne s'entend jamais (`AUT-F20`) ; ici le domaine dit si c'est un module absent (ligne gardée) ou une faute (erreur) |
| Lire un réglage par son nom ou par un index dans une table à chaque usage | une seule façon de lire partout | une recherche ou une indirection par lecture, et pas de garantie qu'une frame voie des valeurs cohérentes ; ici un champ |
| Une valeur atomique par réglage, lisible de n'importe quel thread | pas de publication à faire | une lecture atomique empêche de garder la valeur dans un registre, ne couvre ni les textes ni plusieurs champs cohérents, et une frame pourrait voir deux réglages liés à moitié changés |
| Une copie par thread de rendu, mise à jour par une file à chaque écriture | lecture locale au rendu | une commande par écriture (spec §6, `AUT-F26`) ; ici une copie à l'extraction, seulement des ensembles changés |
| Des observateurs appelés une fois par frame après tout changement, sans nom | simple à brancher | tous relisent tout, même pour une écriture identique (`AUT-F26`) |
| Déclarer les réglages dans un fichier de données (un schéma) et les lire par nom dans le code | un seul fichier lisible pour tous les réglages | deux endroits à tenir d'accord (`AUT-F23`) ; une lecture par nom dans le code ; ici la structure Rust est la déclaration |
| Une macro déclarative (`macro_rules!`) au lieu d'une macro dérivée | pas de crate de macros, build plus court | messages d'erreur illisibles pour un auteur, pas d'accès aux attributs de la réflexion (`range`, `unit`), structures imbriquées difficiles ; le coût de build de la crate de macros se mesure (D14) |
| `schemars` ou les seules dérivations de `serde` pour décrire les réglages | mûres | une seconde description des types à côté de la réflexion du moteur ; bornes et unités en double (`commandes.md` §10) |
| Un fichier utilisateur qui ne garde que les différences avec le défaut du moment | évite de recopier les défauts | l'intention du joueur se perd quand un défaut change (`AUT-F27`, CL-26) |
| Des préfixes d'ajout et de retrait de liste dans les fichiers (ajouter, retirer, vider) | composer des listes couche par couche | un retrait qui précède l'ajout ne fait rien, sans message (CL-25) ; ici une liste est une valeur, remplacée en entier par la source qui gagne |
| La fusion par « JSON Merge Patch » des fichiers | norme, utilisée ailleurs | ne sait ni poser une valeur nulle ni modifier une liste sans la remplacer : autant poser des valeurs, ce qui est plus lisible |
| YAML | répandu, commentaires | typage implicite (« no », « on » deviennent des booléens) : le défaut même à éviter (`AUT-F21`) ; bibliothèques Rust déclarées obsolètes (`serde_yaml` 0.9.34, `serde_yml`) |
| JSON pour les fichiers de l'auteur | déjà lié | pas de commentaires ; fusions plus difficiles ; gardé pour le fichier utilisateur du jeu livré si la mesure le demande |
| RON | proche de Rust | aucune édition qui garde la forme ; peu d'outils hors de Rust ; mesurée quand même (banc préparatoire) |
| `figment` ou `config` comme registre | provenance, fusion de sources | extraction par désérialisation et recherche par nom ; ni profils, ni limites, ni lecture par champ (§10) |
| Des lectures `setting.get` immédiates sur une copie publiée sans verrou | réponse sans attendre la frontière | une seconde copie de tout l'état et un protocole de publication pour une latence d'au plus une frame, sans usage qui la demande en P1 ; à reprendre par amendement si le banc montre qu'un agent en souffre |
| Une commande dédiée pour appliquer un profil | plus explicite | deux chemins pour une même écriture ; ici choisir un profil, c'est écrire son sélecteur, avec la même provenance et les mêmes droits |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-9 couverture des réglages | toutes les déclarations des crates du moteur, pour les trois compositions de modules du test de parité de `commandes.md` : défaut dans les bornes et son origine, bornes, unité, description, source admise, `writer`, moment et raison, groupe ; aller-retour `setting.set` puis `setting.get` par le terminal, MCP et UTCP ; `setting.describe` rend le schéma | test `settings_coverage` ; étape `settings-coverage` de `tools/check.sh` ; `setting.coverage.check` | 100 % |
| Valeurs en dur | `dev.hardcoded.check` sur le code des crates du moteur | étape `hardcoded` de `tools/check.sh` | 0 littéral hors des cas admis |
| C-2 zéro allocation | écriture scalaire, effacement, échange d'une source préparée, bascule de profil à la frontière ; 1 000 lectures d'un champ publié dans un système ; fenêtre par thread de `core.md` | `boundary_write_allocates_nothing`, `hot_read_allocates_nothing` ; `bench/alloc-frame` | 0 sur les threads du graphe de frame |
| C-5 scène immobile (contribution) | `p1-simulation` en pause, sans écriture ni fichier qui change : compteur de résolutions, de publications et d'événements | `no_work_when_nothing_changes` ; `bench/scene-immobile-cpu` | 0 ; écart dans le bruit du banc |
| Coût de lecture | une boucle chaude qui lit un champ publié contre la même boucle sur une constante | `bench/reglages`, scénario « lecture » | dans le bruit du banc |
| Coût d'un changement | écriture scalaire changée, identique, masquée ; bascule de profil de 200 réglages ; échange d'une source de 1 000 et 10 000 clés ; rafale de 1 000 écritures | `bench/reglages`, scénarios « écriture », « profil », « fichier », « rafale » | ≤ 1 µs par écriture ; ≤ 100 µs par bascule de 200 ; p99 de la frontière sous `command.boundary_budget_us` |
| Gel et première résolution | 2 000 et 10 000 réglages, avec fichiers de projet, de plateformes et de profils | `bench/reglages`, scénario « gel » | ≤ 5 ms pour 10 000 |
| Chaud ou build | une boucle chaude qui lit un réglage comme champ, puis comme constante compilée | `bench/reglages`, scénario « build contre exécution » | un réglage passe au build seulement au-delà du bruit et de 2 % (§3.13) |
| Format des fichiers | lecture, écriture, édition, poids, temps de build des candidates | banc préparatoire `prep-reglages-formats` | règle de décision de la demande |

Tests unitaires et d'intégration prévus, outre la table : `starts_without_any_file`,
`declared_default_is_running_value`, `default_exists_once`, `identical_write_notifies_nobody`,
`masked_write_warns_and_names_source`, `source_list_shows_what_comes_back`,
`same_inputs_same_result` (ordre de découverte des fichiers, de démarrage des modules et de
fin des tâches mélangés), `platform_order_is_written_order`, `selecting_level_keeps_direct_values`,
`user_level_choice_takes_effect`, `profile_writes_outside_group_refused`,
`profile_overlap_refused_unless_ordered`, `profile_cycle_refused`,
`profile_unknown_parent_refused`, `selector_deviations_listed`, `profile_diff_lists_all_values`,
`beyond_device_limit_refused_names_file`, `profile_value_clamped_with_warning`,
`fact_change_reresolves_only_affected`, `unknown_name_in_file_reported_with_line`,
`absent_module_line_kept_not_applied`, `unconvertible_value_refused`,
`out_of_range_refused_with_range`, `invalid_combination_names_settings`,
`not_writable_by_player_in_shipped_game`, `pending_reload_visible_until_target_reloads`,
`session_host_reload_warns_lost_at_close`, `command_line_beats_reloaded_file`,
`user_choice_equal_to_default_is_kept`, `user_file_migration_reports_kept_renamed_dropped`,
`broken_user_file_starts_on_defaults`, `file_reload_applies_without_restart`,
`file_conflict_detected`, `edit_keeps_comments_and_order`, `parse_never_panics` (entrées
aléatoires), `only_changed_fields_flagged`, `render_slot_keeps_its_settings`,
`systems_read_settings_in_parallel`, `schema_matches_validation` (valeurs tirées du schéma,
même verdict que la validation), `manual_matches_schema`, `module_states_reported`, et les
tests de compilation refusée de la macro (champ sans bornes, sans unité, sans description,
sans `writer`, type à mutabilité intérieure, rechargement sans raison).

L'exemple `examples/p1-simulation` part de fichiers `settings/project.toml` et
`settings/platforms/*.toml` ; le script de démonstration change un réglage par `t3dd setting
set`, lit sa provenance par `t3dd setting source list`, sauve la session dans le fichier
utilisateur, relance et retrouve la valeur.

## 13. Écarts, risques, questions ouvertes

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_settings_macros` (couche 1, macros) | une crate de plus au squelette (DEC-015 le permet) ; son build (D14), mesuré au rapport | une macro dérivée vit dans une crate de macros ; la mettre dans celle des commandes mêlerait deux propriétaires |
| Les réglages des crates de couche 0 sont déclarés par la façade, pas par leur crate | la déclaration n'est pas à côté du code qui lit la valeur | une crate de couche 0 ne peut pas dépendre du registre (couche 1) ; le nom reste celui de son domaine |
| Le verbe `reload` est demandé à la grammaire de `commandes.md` | un amendement de ce design | « relire depuis le disque et appliquer » n'a pas de verbe dans la liste ; P4 en aura besoin aussi |
| Les lectures `setting.get`, `setting.source.list` et `setting.pending.list` s'appliquent à la frontière | une latence d'au plus une frame, plus le lien | un état cohérent sans seconde copie ni verrou (§11) |
| `xtask` prend `syn` pour le contrôle des valeurs en dur | build de l'outillage ; amendement de `workspace.md` | aucun contrôle des littéraux sans analyse du code ; les lints du compilateur stable ne le font pas |

### Risques

- Ce design dépend de cinq designs écrits en même temps (listes ci-dessous) : un
  désaccord se règle par amendement avant validation.
- Si l'ECS n'a pas de détection de changement des ressources, ou si elle coûte, le repli
  est un compteur de génération par ensemble, lu par le système en début d'exécution.
- Les bibliothèques TOML publient souvent (`toml` est passé de 0.9 à 1.2 en un an) :
  versions épinglées exactement, montée dans un lot à part.
- Le contrôle des valeurs en dur peut donner des fausses alertes : la liste admise est un
  réglage, mesurée sur le code de P1 avant d'être bloquante.
- Le rang de l'utilisateur au-dessus de la scène peut ne pas convenir à un auteur
  (question 1) ; changer cet ordre après P3 toucherait tous les fichiers.

### Attendu de `core.md`

1. **Ordre de démarrage.** Le registre de réglages se gèle et se résout **avant** le
   démarrage des services du socle qui lisent leurs réglages (journal, mémoire, noms) ;
   avant ce point, ils tournent sur les défauts déclarés. `declare` des modules et
   lecture des fichiers en parallèle, puis gel, puis `start`.
2. **Réglages de couche 0.** La façade déclare un ensemble (`EngineCoreSettings`, domaines
   `memory`, `journal`, `names`, `ids`, `module`, `engine`) pour `t3dd_alloc`,
   `t3dd_journal`, `t3dd_collections` et `t3dd_base`, et leur passe des valeurs ordinaires
   au démarrage et à chaque changement.
3. **`settings_changed`.** Un appel facultatif de `RunningModule` au point de service de la
   frontière, `fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
   values: &dyn SettingSetValue)`, appelé seulement pour les ensembles changés, et au
   `start` avec tous les champs marqués (§3.10).
4. **`StartContext` et `StartOutput`.** `StartContext` donne `&SettingsRegistry` en
   lecture ; `StartOutput` porte la publication des ensembles du module comme ressources ;
   `stop` les retire.
5. **Faits du socle.** La façade réunit au démarrage : système et version, architecture,
   modèle de la puce, mémoire, taille de page, profil de lancement, type d'hôte ; les
   cœurs viennent de `ordonnanceur.md`.
6. **Profil de lancement.** `HostProfile` et `HostKind` passés au `SettingsBuilder` : défauts
   `by_host`, droits du jeu livré.
7. **Ta table « Réglages » (§9)** : (a) la portée « moteur » n'est pas une source où l'on
   écrit : c'est le défaut, que tout réglage a ; chaque réglage nomme au moins une autre
   source (`memory.cache_line_check`, `journal.max_writer_threads`, `names.max_bytes`,
   `memory.arena.initial_bytes`… : projet et session au moins) ; (b) les prises d'effet
   « démarrage » et « création du pool » deviennent `reload(host)` et
   `reload(resource("<pool>"))`, avec leur raison ; (c) `module.<nom>.initial_state` et
   `journal.level.<canal>` sont des réglages à clé (§3.3) ; (d) `ids.session_seed` :
   source session seulement, `reload(host)` : posé par la ligne de commande, il prend effet
   à ce lancement ; (e) `math.deterministic` : réglage de build, option `deterministic` de
   `t3dd_math` (§3.13) ; (f) un `writer` pour chacun.
8. **Annuaire des modules** : le même que pour les commandes, pour répondre
   `command.module_absent` à un réglage d'un module absent.
9. **Allocateur de comptage par thread** : déjà demandé par `commandes.md` ; ce design
   s'en sert pour `boundary_write_allocates_nothing`.

### Attendu de `commandes.md`

1. **Domaine `setting`** du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans le
   domaine `scene`.
2. **Accès au registre depuis un gestionnaire** : le contexte d'une commande de classe
   `control` ou `persist` atteint `&mut SettingsRegistry` et le `SettingsPublisher` par
   l'accès au monde de la frontière (le registre est une ressource du monde)
   `[à accorder avec ecs.md]`.
3. **Le verbe `reload`** ajouté à la liste de §9.3 : « relire depuis le disque et
   appliquer ».
4. **Avertissements typés** dans l'enveloppe : `setting.masked`, `setting.clamped`,
   `setting.module_off`, `setting.pending_reload`, `setting.lost_at_close`,
   `setting.module_absent_kept`, `setting.profile_replaced` (§9).
5. **Le rédacteur de schémas** accepte des mots-clés d'annotation propres aux réglages
   (`x-t3dd-*`, §3.14) ; le schéma des réglages est construit une fois et mis en cache
   par empreinte, comme le catalogue.
6. **Le banc de parité** expose un moyen d'appeler une commande par chacune des trois
   surfaces dans un test, pour l'aller-retour de C-9.
7. **Ta table « Réglages » (§9.4)** : (a) comme pour `core.md`, la portée « moteur » seule
   ne suffit pas (`command.inbound_capacity`, `command.outbound_capacity`,
   `event.ring_capacity`, `job.wait_max_ms`…) ; (b) les prises d'effet « rechargement
   (redémarrage du point d'entrée) » → `reload(module)` du module `link` ; « au prochain
   abonnement », « nouvelles connexions », « à la prochaine liste » → immédiat (la valeur
   gouverne ce qui se crée après la frontière) ; « à la génération », « au lancement de
   `t3dd serve --http` » → `reload(host)` de l'outil ; (c) **`link.enabled`** fait double
   emploi avec `module.link.initial_state` de `core.md` : un seul réglage ; (d) le domaine
   `surface` (`surface.confirm.*`) n'est pas dans la liste des domaines de §9.3 ; (e) un
   `writer` pour chacun.
8. **Les réglages de l'outil `t3dd`** (`http.*`, `mcp.*`, `utcp.*`, `cli.*`) : l'outil lie
   `t3dd_settings` et a ses propres sources (défaut, fichier utilisateur, session).

### Attendu de `ecs.md`

1. **Ressources** : une structure de réglages publiée comme ressource, lue par
   `&` dans les systèmes (déclarée en lecture, parallélisée), écrite seulement à la
   frontière par le registre ; le coût d'obtention de la ressource par exécution d'un
   système.
2. **Détection de changement des ressources** : un tic par écriture, et un système
   « seulement si changé » qui ne tourne pas sinon (D16).
3. **Réflexion** : descripteurs statiques des types admis (§3.3), attributs `range`,
   `length`, `pattern`, `unit` et documentation des champs, noms des variantes d'une
   énumération en `snake_case` identiques à ceux de `serde` ; la structure de réglages
   dérive la réflexion comme un type d'arguments de commande.
4. **Le registre lui-même** est une ressource du monde, atteinte par la frontière de
   commandes.

### Attendu de `frame.md`

1. **Le moment « immédiat »** : appliqué à la frontière de commandes qui précède la
   simulation du pas suivant ; en pause, la frontière « commandes seules » applique les
   écritures de réglages, qui valent pour le prochain pas.
2. **La préparation du rendu** copie, à l'extraction, les ensembles de réglages qu'elle lit
   dont le tic a avancé, dans l'emplacement de la frame en vol (§3.9).
3. **Les réglages de la frame** (pas fixe, profondeur des frames en vol…) sont des réglages
   déclarés ici ; une commande `frame.set_fixed_step` doublerait `setting.set` : la
   supprimer, ou n'en faire qu'un alias qui écrit la source session par `setting.set`.
4. **Le point de service** où passent `settings_changed` et le rechargement d'un module.

### Attendu de `ordonnanceur.md`

1. **Tâches de fond** (`BackgroundRunner`) pour lire, analyser, comparer et écrire les
   fichiers, et pour libérer les anciennes valeurs.
2. **Faits** : nombre de cœurs performance et efficacité, et leurs caches, pour les
   défauts `from_fact` (le nombre de workers, par exemple).
3. Ses réglages déclarés avec ce mécanisme (classes de qualité de service, nombre de
   workers…).

### Attendu de `scene.md`

1. **Source « scène »** : le document de scène **racine** porte une table de valeurs de
   réglages (nom, valeur typée) ; les documents inclus n'en portent pas (ou la règle que
   `scene.md` choisit, écrite) ; au chargement, la table est validée par le registre et
   échangée à la frontière.
2. **Commandes** `scene.setting.set`, `scene.setting.clear`, `scene.setting.list`, classe
   `edit`, un pas d'annulation par appel.
3. **Rien de perdu** : la valeur d'un réglage d'un module absent est gardée dans le
   document et signalée.

### Ce que ce design laisse à `niveaux-de-rendu.md` (P3)

Le nombre, les noms, les groupes et les valeurs des niveaux ; le sélecteur global ; la
mesure de la machine et son fait ; l'adaptation en cours de jeu ; les profils livrés avec
le moteur ; leur correspondance à l'export.

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que chacun change pour
l'auteur d'un jeu.

1. **Le choix du joueur face aux valeurs d'une scène** :
   (a) **recommandé** — pour un réglage que l'auteur laisse au joueur, le choix du joueur
   l'emporte sur la scène et sur le projet ; ce qui fait l'ambiance d'une scène, l'auteur
   le marque « réservé à l'auteur » et le joueur ne peut pas le changer ;
   (b) la scène l'emporte toujours sur le joueur.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui baisse la qualité voit toujours
   l'effet, et l'auteur protège ce qui compte pour lui en un mot ; avec (b), une scène peut
   annuler sans le dire un choix du joueur.
2. **Une préférence du joueur égale au réglage par défaut** :
   (a) **recommandé** — tout choix du joueur est gardé, même égal au défaut du moment ;
   (b) seules les différences avec le défaut sont gardées.
   *Pour l'auteur d'un jeu :* avec (a), une mise à jour du jeu qui change un réglage par
   défaut ne change pas ce que le joueur avait choisi ; avec (b), le fichier est plus
   court, mais le joueur peut voir ses choix changer après une mise à jour.
3. **Le fichier de réglages du joueur dans un jeu livré** :
   (a) **recommandé** — un fichier texte lisible, que le joueur peut ouvrir et modifier ;
   chaque ligne est vérifiée, une ligne fausse est signalée et ignorée, jamais de
   plantage ;
   (b) un fichier illisible pour le joueur.
   *Pour l'auteur d'un jeu :* avec (a), ses joueurs peuvent régler à la main ce que le menu
   ne propose pas, dans les limites qu'il a fixées ; avec (b), seul le menu du jeu change
   les réglages.
4. **Ce qu'un joueur peut changer dans un jeu livré, y compris par la ligne de commande** :
   (a) **recommandé** — seulement les réglages que l'auteur marque « au joueur », par le
   menu, par son fichier et par la ligne de commande ;
   (b) les mêmes, mais pas par la ligne de commande ;
   (c) tout réglage.
   *Pour l'auteur d'un jeu :* avec (a), il décide réglage par réglage de ce qui est ouvert,
   et un lanceur ou un outil de test peut passer ces réglages au lancement ; avec (c), un
   joueur peut changer des réglages qui touchent le jeu lui-même.
5. **Le contrôle automatique des valeurs écrites en dur dans le moteur** :
   (a) **recommandé** — il bloque la fusion d'un lot, avec une courte liste de valeurs
   admises (0 et 1) et les constantes nommées et justifiées ;
   (b) il avertit seulement, et la relecture de conformité tranche.
   *Pour l'auteur d'un jeu :* avec (a), tout ce que le moteur fait se règle, garanti par la
   CI ; avec (b), une valeur figée peut passer et ne se découvrir que quand il voudra la
   changer.

### Ce qui n'a pas pu être vérifié

- La vitesse et le poids des formats candidats : banc préparatoire demandé.
- Que `kdl` 6.7.1 garde la forme d'un fichier qu'on modifie : lu dans sa description, non
  essayé (le banc F4 le dira).
- Le coût d'accès à une ressource de l'ECS et la forme de sa détection de changement :
  `ecs.md` s'écrit en même temps.
- La date exacte de publication de TOML 1.1 (fin décembre 2025 : la page de la
  spécification et des sources secondaires concordent sur le mois, pas sur le jour) ; les
  pages de Unity et de Visual Studio Code citées en §8 n'ont été lues que par des résumés
  de recherche.
- Le dossier de configuration de l'utilisateur sous macOS (`Application Support`) est la
  convention du système ; sa documentation Apple n'a pas été relue pour ce design.
- Les faits du GPU et de l'écran viendront de P2 ; aucun n'a été lu ici.
- Le nombre réel de réglages du moteur à la fin de P3, sur lequel reposent les budgets de
  §6 : estimé, pas compté.

## 14. Découpage en lots

Avant le premier lot, l'agent qui conduit le chantier ajoute `t3dd_settings_macros` à
`tools/crates.tsv` et régénère le squelette et la carte (fichiers à lui). Les versions des
dépendances de ce design entrent dans `[workspace.dependencies]` par le lot L1, et
seulement par lui ; `Cargo.lock` et la liste des membres se raccordent à la fusion
(DEC-082). L1 crée l'arbre des modules de la crate, avec `src/file/mod.rs` et
`src/commands/mod.rs` vides ; une fois L1 fusionné, ces deux dossiers passent à L3 et à L4,
qui seuls y écrivent.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 | `t3dd_settings` : déclarations, valeurs, sources, profils et sélecteurs, faits et limites, résolution, provenance, validation, réponses d'écriture, bits des champs changés, publication, gel ; versions des dépendances | `crates/t3dd_settings/**` sauf `src/file/**` et `src/commands/**` ; lignes ajoutées à `[workspace.dependencies]` | designs dépendants validés ; `t3dd_base`, `t3dd_collections`, `t3dd_reflect` fusionnées | tests de résolution, de provenance, de profils et de limites ; `same_inputs_same_result` ; `boundary_write_allocates_nothing` avec un monde factice |
| L2 | `t3dd_settings_macros` : `Settings`, `SettingChoice`, réglages à clé, diagnostics | `crates/t3dd_settings_macros/**` | L1 (interface publiée, DEC-082) | tests de compilation réussie et refusée ; `default_exists_once` |
| L3 | fichiers : lecture, écriture, édition qui garde la forme, fichier utilisateur, migration, ligne de commande, table du jeu livré (forme d'échange) | `crates/t3dd_settings/src/file/**`, `crates/t3dd_settings/tests/files_*` | L1 ; résultat du banc préparatoire | `parse_never_panics`, `edit_keeps_comments_and_order`, `unknown_name_in_file_reported_with_line`, `user_file_migration_reports_kept_renamed_dropped` |
| L4 | commandes `setting.*`, sujets, codes, schéma, test `settings_coverage`, page de manuel générée `docs/manual/settings.md` | `crates/t3dd_settings/src/commands/**`, `crates/t3dd_settings/tests/commands_*`, `docs/manual/settings.md` | L1, L2 ; `t3dd_command` et `t3dd_command_macros` fusionnées | C-9 sur `p1-simulation` ; `schema_matches_validation` |
| L5 | `dev.hardcoded.check` dans `xtask`, étapes `hardcoded` et `settings-coverage` de `tools/check.sh` | `xtask/src/hardcoded/**` ; les deux étapes ajoutées à `tools/check.sh` | lot outillage de `commandes.md` (L7) fusionné ; amendement validé de `workspace.md` | taux de fausses alertes publié sur le code de P1 ; échantillons positifs et négatifs testés |
| L6 | intégration : façade (gel avant les services du socle, faits, ligne de commande, ensemble de couche 0), `settings_changed`, publication dans le monde et dans l'emplacement de frame, fichiers de réglages de `p1-simulation` | fichiers de `t3dd_engine`, `t3dd_module` et `t3dd_frame` que `core.md` et `frame.md` attribuent à ce lot ; `examples/p1-simulation/settings/**` | L1 à L4 ; lots de `core.md`, `ecs.md`, `frame.md` | `declared_default_is_running_value`, `render_slot_keeps_its_settings`, `no_work_when_nothing_changes` sur `p1-simulation` |
| L7 | banc `bench/reglages` (fiche, commande, résultats), par un agent de mesures | `bench/reglages/**` | L6 | budgets de §6 et §12 mesurés et publiés |

L2 peut démarrer pendant la relecture de L1 (DEC-082) ; L3 et L4 en parallèle après L1 et
L2. Les réglages des autres designs se déclarent dans leurs propres lots, avec ce
mécanisme, une fois L1 et L2 fusionnés.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
