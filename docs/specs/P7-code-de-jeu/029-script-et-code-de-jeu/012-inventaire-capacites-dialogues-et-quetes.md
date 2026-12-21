# code de jeu — 3.54 à 3.67 : les mécaniques éteintes par défaut — inventaire, capacités et effets, dialogues, quêtes ; contrôleur de jeu ; événements
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

Ces quatre modules sont **éteints** dans un nouveau projet et **proposés** par `project.module.suggest`
quand une scène nomme un de leurs types (DEC-205, T-JEU-26). Tout leur état d'autorité est fait de
**composants ou de ressources `predicted`** : la prédiction, la correction, la sauvegarde et le rejeu
sont ceux du moteur (DEC-136). **Aucune clé de prédiction, aucun mécanisme réseau propre** (T-NON-50).
Unreal livre ces mécaniques en greffons éteints, chacun avec son modèle et ses règles de réplication
(`SCR-F19`), et ne prédit ni les exécutions, ni les retraits, ni les effets périodiques de ses capacités
(`SCR-F20`) : c'est ce que ce design dépasse.

## L'inventaire (module `inventory`, `t3dd_inventory`, T-JEU-20)

Aucune source solide d'état de l'art n'a été trouvée sur l'inventaire (études `002-…` §4.4 et `005-…`
§9.5) : la forme ci-dessous est tirée de nos designs, et le dit.

### 3.54 Les données

| Donnée | Forme | Où elle vit |
|--------|-------|-------------|
| **définition d'objet** (`ItemDef`) | asset de données : nom stable, empilement maximal, poids, étiquettes (`GameTag`), modificateurs d'effet quand il est équipé (rangs de `t3dd_ability`), présentation (icône, maillage par `AssetRef`) | asset rechargeable (partie 009, §3.20) |
| **objet** (`ItemStack`) | composant d'une entité : rang de la définition (résolu au gel), quantité, graine (affixes, butin), champs `saved` | une entité par pile |
| **conteneur** (`ItemContainer`) | composant : nombre d'emplacements, poids maximal, filtre d'étiquettes | l'entité qui porte (personnage, coffre) |
| **appartenance** (`InContainer`) | **lien entre entités** d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.18 (`targets = "one"`, `on_target_destroyed = "destroy_source"` par défaut, réglable par conteneur), charge = rang d'emplacement (`u16`) | magasin de paires, hors archétype : déplacer un objet ne déplace aucune entité |

Le sens « qui est dans ce conteneur ? » est l'**index inverse** du lien (`Related<InContainer>::sources_of`),
sans liste à tenir à la main.

### 3.55 Les opérations, tout ou rien (DEC-136 point 4)

`inventory.item.move {item, to, slot?, quantity?, swap?}` (une `quantity` plus petite que la pile la coupe ;
une pile d'arrivée de même définition reçoit l'apport jusqu'à son maximum ; un emplacement occupé par
une autre pile s'échange avec elle si `swap` est vrai, sinon refus), `inventory.item.add {def, quantity,
to}` et `inventory.item.remove {item, quantity?}` — verbes de la liste fermée de `commandes.md` §9.3 : chacune est une **commande de
jeu** (estampillée, datée, attribuée au joueur, droits du joueur), appliquée par le système
`inventory.apply` **tout entière ou pas du tout** : un échange entre deux conteneurs ne perd ni ne
duplique jamais un objet, même rejoué deux fois (le doublon de commande est refusé par la porte :
`(joueur, source, numéro)`, `commandes.md` §3.16). Refus nommés : `inventory.slot_taken`,
`inventory.overweight`, `inventory.filtered`, `inventory.stack_full`, `inventory.unknown_item`.

**L'application d'une opération**, dans l'ordre, par `inventory.apply` (un seul nœud, exclusif sur les
types de l'inventaire, ordre des commandes du pas) :

1. résoudre les entités (poignées vivantes, sinon `inventory.unknown_item`) ;
2. vérifier les droits du joueur sur les deux conteneurs (liaison du joueur, `commandes.md` §3.16) ;
3. calculer l'état d'arrivée **en mémoire de travail** (quantités, emplacement, poids, filtre) ;
4. vérifier chaque règle sur l'état d'arrivée ; au premier refus, rien n'est écrit, le refus est rendu ;
5. écrire par le `DeferredWriter` : liens posés ou retirés, quantités, piles créées ou détruites ;
6. émettre un événement d'autorité par effet (`item_moved`, `item_added`, `item_removed`).

Le quantum de vérité est le **pas** : deux commandes du même pas sur la même pile s'appliquent dans
l'ordre de la porte, la seconde voit l'état laissé par la première.

### 3.56 Effets, sauvegarde, aléa

- **Équiper** : les modificateurs de la définition sont posés sur l'entité porteuse comme des
  modificateurs du module `ability` (option `ability` de la crate) ; déséquiper les retire. Aucune
  logique propre à l'objet.
- **Sauvegarde** : par clé stable et champs `saved`. Une définition disparue après une mise à jour donne
  un objet **inconnu, gardé** (pas supprimé), comme un type retiré (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.7) : `inventory.item.list
  {unknown: true}`.
- **Aléa** : affixes et butin tirent de la graine de la pile par le tirage à compteur (Philox, `t3dd_math`) :
  même résultat sur le serveur et le client.
- **Exemples éteints** : sac à emplacements, équipement, magasin, butin.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| aucun système d'inventaire dans l'arbre lu (§15 de `001-…`) ; chaque jeu l'écrit | inventaire en données, conteneur par lien ECS, opérations en commandes tout ou rien | aucune perte ni duplication par le réseau ou le rejeu | essais `swap_never_loses_or_duplicates_under_replay`, `unknown_item_definition_is_kept` ; `bench/code-de-jeu-inventaire` (10⁵ objets, 10³ déplacements par pas) |

## Les capacités et les effets (module `ability`, `t3dd_ability`, T-JEU-21, T-JEU-22)

### 3.57 Les attributs : une base et des étages déclarés (EX-31)

`GameAttributes`, composant `predicted` : un tableau de taille fixe d'attributs déclarés par le jeu
(`AttributeDecl` : nom stable, base par défaut, bornes, **liste ordonnée d'étages**). Pour chaque
attribut : la valeur de base, la valeur courante, un drapeau sale.

**La pile de modificateurs** (`ModifierStack`, composant `predicted`) : des entrées de taille fixe
`(attribut, étage, opération, valeur, source, fin)`. **L'ordre de calcul est celui des étages déclarés
par l'attribut**, puis, dans un étage, la clé `(source stable, rang)` : déterministe sur toute machine.

| Opération d'un étage | Effet |
|----------------------|-------|
| `add` | somme des valeurs de l'étage, ajoutée |
| `scale` | produit des valeurs de l'étage, appliqué |
| `set` | la valeur de plus haute priorité de l'étage remplace |
| `clamp_min`, `clamp_max` | borne |

Un jeu déclare, par attribut, ses étages dans l'ordre qu'il veut (par exemple `add` puis `scale` puis
`clamp_max`) : **aucune formule fixe** n'est imposée par le moteur. La valeur courante n'est recalculée
**que** quand la pile d'un attribut change (drapeau sale, posé par l'ajout ou le retrait d'un
modificateur ; lu par le suivi de changement d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6) : un attribut stable ne coûte rien (D16).

**Un exemple, pas à pas.** L'attribut `speed` déclare les étages `[add, scale, clamp_max]`, base 5,0,
borne haute 12,0. Modificateurs posés : `add +2` (bottes), `add +1` (sort), `scale ×1,5` (sprint),
`scale ×0,5` (ralentissement), `clamp_max 9` (terrain boueux).

| Étage | Calcul | Valeur |
|-------|--------|--------|
| base | — | 5,0 |
| `add` | 5,0 + 2 + 1 | 8,0 |
| `scale` | 8,0 × 1,5 × 0,5 | 6,0 |
| `clamp_max` | min(6,0 ; 9 ; borne déclarée 12,0) | 6,0 |

Sans le ralentissement, la même pile donne 12,0 puis 9,0 au dernier étage. Le jeu qui veut une autre
règle (un `scale` avant l'`add`) change l'ordre des étages dans sa déclaration, sans code.

**Les nombres** : les valeurs sont des `f32` ; l'ordre de calcul est total et fixe, donc le résultat est
le même sur toute machine qui compile le même binaire (« même binaire, même machine », DEC-172) ; un projet
qui veut l'identité entre architectures prend `math.deterministic` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), comme tout le reste.

**Brevets** (partie 007) : aucune table « méta » ni entraînement (familles de Sony) ; **aucune
progression** de capacités (US 9,700,796 B2, non lu) — un projet qui en veut une l'écrit, après lecture.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| une formule d'agrégation fixe dans son système de capacités (§13, §18.3 de `001-…`) | étages déclarés par attribut, dans l'ordre du jeu ; recalcul sur drapeau sale | une règle de jeu se dit en données sans contourner une formule ; coût nul pour un attribut stable | `prep-effets-jeu` : 10⁴ et 10⁵ entités, 1, 8, 32 modificateurs, 0, 1, 10 % de changement par pas, contre un recalcul complet |

### 3.58 Les effets dans le temps, par échéance (T-JEU-22)

Un **effet** (`EffectDef`, asset) : durée (instantané, en pas, infini), période (en pas, ou aucune),
modificateurs qu'il pose, étiquettes qu'il accorde, bloque ou demande, empilement (nombre maximal, règle
de rafraîchissement). Un effet actif est une entrée d'`ActiveEffects` (composant `predicted`, taille
fixe). **Sa fin et ses tics périodiques sont des minuteries de pas** (partie 008, §3.5) avec la sorte de
reprise `ability.effect_tick` : aucun effet n'est sondé à chaque pas ; une centaine d'effets longs ne
coûtent rien tant qu'aucun n'échoit (`CL-9` évité).

**Tout est rejoué** (EX-31) : l'application, le tic périodique, le retrait et la fin sont des écritures de
composants `predicted` et des minuteries dans la photo ; une correction du serveur les rejoue tous par le
retour en arrière. Unreal ne prédit ni les retraits ni les effets périodiques (`SCR-F20`) : ici, il n'y a
rien à prédire à part, tout passe par le même retour en arrière que le mouvement (étude `005-…` §9.3 :
« capacités et mouvement dans un seul retour en arrière »).

**L'empilement d'un effet**, déclaré par l'effet :

| Règle | Un second effet de même sorte sur la même cible |
|-------|--------------------------------------------------|
| `refresh` | remet la fin à la durée entière ; un seul exemplaire |
| `stack` | ajoute un exemplaire jusqu'à `max_stacks` ; chaque exemplaire a sa minuterie ; au-delà, refus |
| `stack_shared` | ajoute un exemplaire jusqu'à `max_stacks` ; une seule minuterie, remise à la durée entière |
| `ignore` | sans effet tant que le premier vit |

Chaque exemplaire pose ses modificateurs avec la source `(effet, rang d'exemplaire)` : leur ordre dans
un étage est donc fixé.

### 3.59 Les étiquettes

`GameTag` : un nom hiérarchique (`state.stunned`, `damage.fire`) fixé à la compilation du jeu, **interné**
(noms internés de `t3dd_collections`) en un rang de 16 bits. `GameTagSet` : une petite liste triée de rangs
(au plus `ability.tags.max_per_entity`), ou un mot de bits quand la liste du jeu tient dans 64 étiquettes.
Tester « porte `damage.*` » est une recherche par intervalle dans la liste triée (les rangs d'un même
préfixe sont contigus, rangés au gel). **Jamais de comparaison de texte** sur le chemin chaud (`SCR-F7`).

### 3.60 Les capacités

Une **capacité** (`AbilityDef`, asset) : coût (attributs consommés), délai de reprise (en pas, minuterie),
étiquettes requises, bloquantes et accordées, effets appliqués, et **facultativement** une sorte de
reprise Rust (`ResumeKey`) pour la logique qui ne se dit pas en données. Une capacité simple est de la
donnée pure. `ability.run {entity, ability, target?}` est une commande de jeu ; le système
`ability.apply` vérifie (coût, délai, étiquettes, condition de la partie 008, §3.13), puis applique
**tout ou rien**. Les effets visuels et sonores sont des **événements de présentation** à clé stable
(T-AUD-14), hors de l'autorité : un effet qui blesse ou bloque n'est jamais dans un graphe d'effets
visuels (T-NON-50).

**L'activation, dans l'ordre**, par `ability.apply` :

1. la capacité existe sur l'entité (`AbilityDef` accordée), l'entité vit ;
2. aucune étiquette bloquante ; toutes les étiquettes requises ;
3. le délai de reprise est échu (sa minuterie n'existe plus) ;
4. la condition de la capacité est vraie (`ConditionProgram`) ;
5. le coût est payable (attributs courants) ;
6. tout passe : le coût est retiré, les effets appliqués, le délai armé, les étiquettes accordées, la
   reprise Rust armée au pas suivant si la capacité en a une ; sinon le refus est rendu avec sa raison
   (`ability.refused {reason}`) et rien n'est écrit.

La capacité décide **si** l'on peut ; le contrôleur et la physique décident **comment** on bouge
(§3.66). Exemples éteints : dégâts instantanés, dégâts dans le temps, ralentissement à empilement borné,
bouclier, soin périodique, délai de reprise.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| prédiction par clés pour l'activation, les modificateurs et les étiquettes ; exécutions, retraits, effets périodiques attendus du serveur (`SCR-F20`) ; combinaison avec son mouvement expérimental, sans date (étude `005-…` §9.3) | aucune clé : tout l'état est dans la photo ; un seul retour en arrière pour le mouvement et les capacités | aucune correction visible sur un retrait ou un tic ; aucune classe d'erreur « mouvement prédit, capacité non » | essai `solo_equals_two_linked_tracks_with_abilities_and_movement` (DEC-136 point 3) ; `periodic_effect_replays_after_correction` |

## Les dialogues (module `dialogue`, `t3dd_dialogue`, DEC-206, T-JEU-24)

### 3.61 Un graphe de données, écrit sans programmer (Q-3)

Un **dialogue** (`DialogueGraph`) est un **document de scène** (versions, migration, composition,
fusion à trois voies : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) : des nœuds (réplique, choix, saut, fin, action) et des arêtes. Une
réplique porte une **clé de texte stable** (Fluent et ICU4X, T-UI-10 : la langue du joueur ; aucune
chaîne en dur), l'orateur (rôle), la voix (événement sonore nommé, T-AUD-12), une étiquette de jeu
facultative. Un choix porte une **condition** (partie 008, §3.13) et des **actions** en données : poser
une étiquette, changer un attribut (module `ability`), avancer une quête, donner un objet, envoyer une
commande listée, armer une minuterie. Aucun langage embarqué (T-NON-48) : un non-programmeur écrit tout
le dialogue dans l'éditeur de graphes (P8) ou dans le fichier texte de la scène.

- **L'état d'un dialogue en cours** (`DialogueRun`, composant `predicted` de l'entité qui parle) : rang du
  nœud, participants (liens ECS), choix offerts.
- **Conduit par événements** : un dialogue avance par la commande `dialogue.step {run, choice?}` ; rien ne
  tourne entre deux commandes (D16).
- **Erreurs au chargement**, pas en jeu : clé de texte absente d'une langue, condition qui nomme une
  source inconnue, nœud inatteignable, quête inconnue (`dialogue.invalid`, avec le nœud) ;
  `dialogue.validate` les rend sans jouer.
- **Pseudo-localisation** : un essai par dialogue (`dialogue_pseudo_locale_covers_every_line`).

| Sorte de nœud | Ce qu'il porte | Ce qu'il fait |
|---------------|----------------|---------------|
| `line` | orateur, clé de texte, voix, suivant | émet `line_said` ; avance au suivant à `dialogue.step` |
| `choice` | jusqu'à `dialogue.max_choices` options : clé de texte, condition, actions, cible | offre les options dont la condition est vraie ; `dialogue.step {choice}` exécute les actions puis va à la cible |
| `branch` | une suite de couples condition → cible, et une cible par défaut | va à la première cible dont la condition est vraie |
| `action` | actions, suivant | exécute, puis avance |
| `end` | — | ferme l'exécution, émet `dialogue.closed` |

Un fragment de dialogue, dans le format de scène (les objets sont des nœuds, les composants leurs
données) :

```toml
[[object]]
id = "n12"
name = "merchant_greets"
[object.dialogue_line]
speaker = "merchant"
text = "merchant.greet.first"
voice = "vo.merchant.greet_01"
next = "n13"

[[object]]
id = "n13"
[object.dialogue_choice]
options = [
  { text = "merchant.buy", when = { all = [{ quest = "sword_hunt", at_least = "accepted" }] }, to = "n20" },
  { text = "merchant.leave", to = "n99" },
]
```

### 3.62 Le convertisseur depuis Yarn (DEC-206, facultatif)

`dialogue.import {format: "yarn", path}` (hôte `tool`, option `yarn_import` de la crate) convertit un
fichier Yarn en `DialogueGraph`. `yarnspinner` 0.10.0 est sous MIT OR Apache-2.0 (crates.io, publiée le
2026-11-10, étude `005-…` §9.4) ; la licence du langage Yarn et des offres neuves du projet reste **non
vérifiée** : le convertisseur n'entre qu'après cette lecture, et ne dépend que de la crate. Rien de Yarn
n'est lié par un jeu.

### 3.63 Dialogue à modèle de langage

Hors de ce design : DEC-172 le pose en module facultatif éteint (`npc_language`), conçu en P6, mis en
œuvre après P8. Brevet WO 2025/006277 (génératif) : non lu, sans objet ici.

## Les quêtes (module `quest`, `t3dd_quest`, T-JEU-24)

### 3.64 Un graphe d'états en données

Une **quête** (`QuestGraph`, document de scène) : des **étapes** (états) et des **passages** (arêtes),
chaque passage avec une condition (partie 008, §3.13), un événement déclencheur facultatif et des actions
en données (celles du §3.61). L'état d'une quête (`QuestProgress`) vit dans l'autorité : par joueur
(`PlayerScoped`, partie 008, §3.11) ou partagé (ressource `predicted`), au choix de la définition ; il est
compact (rang d'étape, compteurs bornés, drapeaux) et `saved`.

### 3.65 Conduite par événements, jamais par sondage

Une quête **s'abonne** aux événements d'autorité qu'elle nomme (objet ramassé, entité détruite, contact,
étiquette posée, réplique dite, minuterie) : le système `quest.advance` ne lit que ces événements, et ne
regarde que les quêtes actives abonnées à leur type (table par type d'événement, faite au chargement).
Sans événement, aucun travail. Exemples éteints : « apporte N objets », suite d'étapes, quête à minuterie.

**La table des abonnements** : au chargement d'une quête, chaque passage de chaque étape inscrit le type
d'événement qui le déclenche ; la table rend, pour un type, la liste des `(quête, étape, passage)`. À
l'activation ou au passage d'une étape, seuls les passages de l'étape courante sont « armés » (un bit par
quête active et par passage). `quest.advance` lit les événements du pas, regarde la liste du type, ne
garde que les passages armés, évalue leur condition, applique le premier vrai par quête (ordre des
passages dans le fichier), puis réarme. Coût : O(événements du pas × passages armés de leur type).

**Les règles de progression** : une quête n'avance que par ses passages ; `quest.set` (droit `admin`
dans un jeu livré) force une étape pour l'outillage et les essais ; une étape `failed` ou `done` est
finale, sauf si la définition déclare `repeatable`. Les compteurs (« trois loups ») sont des entiers
bornés de `QuestProgress`, avancés par l'action `count` d'un passage.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| aucun système de dialogue ni de quête dans l'arbre lu (§15 de `001-…`) ; la logique d'un concepteur passe par un graphe interprété et des fonctions retrouvées par nom (`SCR-F1`, `SCR-F7`) | graphes en données dans le format de scène, conditions compilées au chargement, conduite par événements | aucune interprétation par image ; coût nul sans événement ; erreurs trouvées au chargement | `bench/code-de-jeu-quetes` : 10³ quêtes actives, 10⁴ événements par pas ; essais `quest_costs_nothing_without_event`, `dialogue_invalid_reference_found_at_load` |

## Le contrôleur de jeu et les événements

### 3.66 Le contrôleur de jeu (T-JEU-16)

Le **mouvement** du personnage est à 027 (§3.13) : un calcul de contraintes composées, un état prédit de
taille fixe, **une action datée par pas** (`CharacterSteer`). Ce design ne refait pas ce calcul. Il donne
la couche **du jeu** au-dessus : la mémoire d'intention (`IntentMemory`, partie 008, §3.13 : tampon
d'intentions et mémoire de touche), le temps de grâce (une lecture de cette mémoire et une minuterie de
pas), et un **exemple éteint** de contrôleur (`examples/p7-jeu/controller/`) dont la transition est une
fonction pure de `(état, intention, pas)` qui écrit l'intention du personnage et ses forces et contraintes
de jeu. Une capacité décide si l'on peut ; le contrôleur et 027 décident comment on bouge. Essai
`same_input_same_world` (deux pistes reliées, mêmes commandes, mêmes empreintes).

### 3.67 Les trois sortes d'événements (T-JEU-23)

| Sorte | Ce que c'est | Qui la porte | Ce design |
|-------|--------------|--------------|-----------|
| commandes | la seule entrée de changement du monde venue de l'extérieur, datée, attribuée | `commandes.md` §3.16 | toutes les opérations des mécaniques sont des commandes de jeu |
| événements d'autorité | émis dans le pas, tamponnés par pas, typés, sans allocation, non sauvés | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10 (`Event`, `EventInbox`, `EventOutbox`) | chaque mécanique déclare les siens (`item_moved`, `effect_applied`, `quest_advanced`, `line_said`, `ResumeFired`) |
| événements de présentation | à clé stable, hors de l'autorité, dédoublés après correction | audio et effets (T-AUD-14, P6) | les mécaniques les émettent pour le son et l'image ; aucun n'agit sur le monde |

Aucune recherche par nom sur le chemin chaud ; les noms servent à l'outillage et aux messages. Rien ne
coûte quand personne n'écoute (DEC-101). Aucun bus d'événements neuf n'est écrit ici.
