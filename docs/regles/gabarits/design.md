# Design — <Nom du système>

<!--
Gabarit de design. Règles : docs/regles/01-lire-specifier-concevoir.md.
Rappels impératifs :
- le design part des specs ; il ne recopie ni code, ni structure de classes de l'app de référence ;
- tout ce qu'il nomme porte un nom à nous : aucun nom venu de l'app de référence pour un système, un
  type ou une commande du moteur ;
- il fait mieux que l'app de référence et dit comment on le mesurera : « pareil » n'est pas recevable ;
- l'app de référence est le minimum (DEC-069) : un design qui touche à l'image ou au temps de frame
  dit ce qu'il apporte aux critères C-10 (plus d'images par seconde) et C-11 (une image
  plus belle) ;
- il fait l'état de l'art à sa date, sources citées (DEC-070) ;
- il fait mieux que l'app de référence dans tous les cas ; Trillion3D lui donne des notions, jamais un
  plafond ni des noms, et une limite du web ne bride jamais le natif ;
- il déclare tous ses réglages : aucune valeur en dur ;
- esquisses de signatures Rust autorisées, jamais de C++ ;
- les sections « Défauts évités », « Techniques appliquées », « Surface de commande »
  et « Alternatives rejetées » sont obligatoires ; à partir de P3c, « Dans l'éditeur »
  aussi ;
- chaque dépendance a sa licence contrôlée sur toute sa chaîne : seules les licences de
  la liste blanche de `deny.toml` sont admises ;
- le bloc « Validation » reste vide : seul le mainteneur le remplit, ou l'agent qui conduit par délégation (`docs/regles/19-conduire-le-travail.md`).
Supprimer ce commentaire une fois le design rédigé.
-->

| | |
|---|---|
| **Chantier** | P# |
| **Statut** | BROUILLON · SOUMIS · VALIDÉ |
| **Date** | AAAA-MM-JJ |
| **Specs d'entrée** | `docs/specs/…md` |
| **Crates concernées** | `t3dd_…` |
| **Designs dont celui-ci dépend** | |

## 1. Objectifs et non-objectifs

Ce que ce système doit faire dans ce chantier. Ce qu'il ne fera pas, et où ce sera
traité.

**En quoi ce système fait mieux que l'app de référence.** Une à cinq affirmations mesurables, chacune
reliée à un critère, un banc ou un test. C'est la raison d'être du design. L'app de référence est le
minimum à faire (DEC-069) : un design qui touche à l'image ou au temps de frame dit ce
qu'il apporte à C-10 (plus d'images par seconde que l'app de référence, cible : le double) et à C-11
(une image plus belle), et par quel banc on le verra.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| | `<SYS>-F#` ou section de spec | `C-#`, banc ou test |

## 2. Exigences reprises des specs

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-#` | spec | section de ce design qui y répond |

Chaque question `Q-#` des specs reçoit ici sa réponse ou un renvoi vers la section qui
la tranche.

## 3. Architecture

Crates, modules, types principaux, propriété des données, flux de données sur une frame.
Un schéma si la structure le demande. Les noms sont ceux du moteur Rust.

**Module au choix ou socle (DEC-101).** Dire si ce système est un module que le projet
choisit, ou une partie du socle toujours présente, et pourquoi. Pour un module au choix :
s'il est actif par défaut dans un nouveau projet, et pourquoi ;
ce dont il dépend, ce qui se passe quand le projet ne le prend pas (ses commandes, ses
réglages et ses composants n'existent pas ; ce que devient une scène qui les nomme), et
ce qu'il coûte quand il est pris mais éteint pendant le jeu : rien.

**Très petite et très grosse machine (DEC-105, DEC-141).** Pour tout ce qui dépend du
matériel (cœurs, caches, pages, mémoire, GPU), dire ce que la règle du design donne sur une
très petite machine (un, deux, quatre cœurs, un seul niveau de cœurs, pages de 4 Kio) et
sur une très grosse (beaucoup de cœurs, plusieurs nœuds mémoire, plusieurs GPU, écrans à
haute cadence), et comment le système monte avec la machine. Les chiffres de la machine de
mesure ne paraissent que comme exemple de ce que la règle donne. Aucun trait d'une machine
n'est supposé : tout se lit au démarrage (DEC-148).

**Table des chemins (DEC-142, DEC-148).** Pour chaque technique qui dépend du matériel :
la capacité demandée, le chemin pris sur chaque plateforme, le chemin de repli, et l'état.
Une colonne par plateforme ; aucun chemin remis à plus tard parce qu'il ne s'exécute pas
ici ; une fonction que le matériel ne porte pas est bloquée et visible, jamais absente.

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| | | | | | | | mesuré ici · conçu sans être mesuré |

## 4. API publique

Esquisses de signatures Rust des points d'entrée. Pas de génériques dans les API
publiques entre crates, sauf justification (D14).

## 5. Modèle d'exécution

Quels systèmes ou tâches, sur quels threads ou workers, avec quelles dépendances
déclarées ; ce qui tourne en parallèle ; place dans le pipelining simulation / rendu /
GPU ; points de synchronisation et leur justification.

## 6. Mémoire

Disposition des données (SoA, alignement), allocateurs utilisés, durée de vie, budget
d'allocation par frame — la cible sur le chemin chaud est zéro —, comportement quand
rien ne change.

## 7. Défauts évités

Les seize lignes, aucune supprimée. Format : `docs/regles/02-defauts-a-eviter.md`.

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | | | |
| D2 | | | |
| D3 | | | |
| D4 | | | |
| D5 | | | |
| D6 | | | |
| D7 | | | |
| D8 | | | |
| D9 | | | |
| D10 | | | |
| D11 | | | |
| D12 | | | |
| D13 | | | |
| D14 | | | |
| D15 | | | |
| D16 | | | |

Défauts locaux relevés par les specs :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `<SYS>-F#` | | |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins de la
section 3 (DEC-142, DEC-148).

Identifiants du dossier `docs/regles/03-techniques-de-pointe/` (table des parties : `00-sommaire.md`).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-…` | MUST · SHOULD · NICE | oui · plus tard (quand) · non (pourquoi) | | mesuré ici · adapté · conçu sans être mesuré (chemin dans la table de la section 3) |

Toute technique MUST du chantier non appliquée dans la première version est un écart :
elle figure en section 13.

### État de l'art

Règle : `docs/regles/03-techniques-de-pointe/07-etat-de-l-art-a-chaque-design-dec-070.md`, « État de l'art à chaque design »
(DEC-070). Ce qui existe de plus récent que la liste des techniques, à la date du design,
et ce que le design en fait. Les sources sont citées. Si le système n'est pas concerné,
écrire « sans objet » et la raison.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| | | | oui · plus tard (quand) · non (pourquoi) | |

### Notions tirées de Trillion3D

Règle : `docs/regles/11-trillion3d.md`. À remplir si le design a des études dans
le dossier de sa spec, sous `docs/specs/` ; sinon écrire « sans objet ». Trillion3D donne des notions : il n'est
ni un modèle ni un plafond.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| | retenu · dépassé (comment) · sans objet en natif | |

### Export web

Ce que ce système devient quand le jeu est exporté vers le navigateur par Trillion3D. Le
moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| | gardée · réduite · perdue | conversion, repli, ou avertissement |

## 9. Surface de commande

Règle : `docs/regles/09-tout-pilotable.md`. Toute action et tout état de ce système.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| | | | | | |

Rien n'est accessible uniquement par l'interface graphique. Si une action ne peut pas
être exposée, le dire ici et le faire remonter.

### Réglages

Règle : `docs/regles/10-tout-reglable.md`. Toute valeur de ce système qui influe sur le
comportement, la qualité, le coût ou les limites. Rien n'est en dur.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| | | mesure · règle lue sur le matériel · Trillion3D · à mesurer | | | moteur · projet · plateforme · scène · utilisateur | immédiat · rechargement · build | — ou une valeur par niveau |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| | | |

### Dans l'éditeur

Décision : DEC-063. Le premier éditeur existe depuis P3b ; chaque système y arrive avec
son panneau. À remplir à partir de P3c, le premier chantier qui suit P3b ; avant, ou si
le système n'a rien à montrer,
écrire « sans objet » et la raison. Les noms des panneaux, des modes et des outils sont
à nous.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| | panneau · lignes d'inspecteur · outil de la vue 3D · vue de diagnostic | | | |

Rien n'est accessible uniquement par ce panneau : il n'appelle que des commandes de la
table ci-dessus.

## 10. Stack et dépendances

Dépendances utilisées, versions, licences. Tout écart à la stack imposée
(`docs/regles/04-stack-imposee.md`) porte une **justification chiffrée**.

Quand le design choisit entre plusieurs candidates, il le fait sur trois critères
(DEC-102) : ce que chacune sait faire face à ce dont le moteur aura besoin, chantiers à
venir compris ; sa vitesse mesurée ; et ce que changer de bibliothèque toucherait.

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| | offert · absent | offert · absent | |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061) :

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| | | | | toutes dans la liste blanche · sinon lesquelles | admise · demande au mainteneur |

### Frontières non Rust

Règle : `docs/regles/07-conventions-rust.md`, « Code propre ». Aucun `unsafe` hors d'une
crate-frontière inscrite dans `tools/frontieres-autorisees.txt` par l'agent qui conduit le
chantier, une fois le dossier fait (DEC-086). Si ce système appelle du code qui n'est pas
du Rust, la demande se fait ici ; sinon écrire « aucune ».

`unsafe` n'est admis que si l'on ne peut pas faire autrement (DEC-083). Chaque demande
porte donc la recherche faite sur le web d'une solution qui s'en passe : ce qui a été
cherché, les sources lues avec leur adresse, la date.

Deux cas particuliers, à dire dans la même table :

- **Un point que Rust marque lui-même `unsafe`** sans appel à du code étranger (DEC-076),
  comme l'allocateur de test qui compte les allocations : chercher d'abord une
  bibliothèque éprouvée ; s'il n'en existe pas de convenable, demander une crate-frontière
  dédiée à ce seul point.
- **Un gain de vitesse** (DEC-086, DEC-311) : il justifie un `unsafe` quand une mesure
  rejouable montre qu'aucune voie sûre ne fait aussi bien, après la recherche écrite de
  DEC-083. Alors la voie la plus rapide prime, dans une crate-frontière dédiée à ce seul point.

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| | | | | |

Les bibliothèques tierces dont ce système dépend et qui contiennent du `unsafe` sont
citées, avec ce qui les rend dignes de confiance.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| | | |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| `C-#` | | `bench/…` | |

Tests unitaires prévus, test d'allocation, exemple exécutable livré dans `examples/`.
Pour un module au choix (DEC-101) : le test qui prouve qu'éteint il ne coûte rien, et la
mesure de ce qu'il pèse dans un jeu livré, avec et sans lui.

## 13. Écarts, risques, questions ouvertes

Écarts au brief ou aux règles, avec leur coût. Risques techniques et moyen de les lever.
Questions qui demandent une décision du mainteneur.

## 14. Découpage en lots

Lots d'implémentation indépendants autant que possible, pour des agents en parallèle.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 | | | | |

Deux lots ne possèdent jamais le même fichier. Chaque lot vit dans son arbre de travail
git, sur sa branche (DEC-062) : la colonne « Dépend de » dit quels lots doivent être
fusionnés avant qu'un autre parte.

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse
repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur, et à l'agent qui conduit par délégation (`docs/regles/19-conduire-le-travail.md`). Un sous-agent ne le remplit jamais.

- Statut :
- Date :
- Décision et remarques :
