# Spec — <Nom du système>

<!--
Gabarit de spec. Règles : docs/regles/01-lire-specifier-concevoir.md.
Rappels impératifs :
- mots propres, aucun extrait de C++, aucun nom de fichier, de classe ou de fonction UE ;
- noms publics de systèmes et de fonctionnalités autorisés (TaskGraph, RDG, Nanite…) ;
- toute affirmation non vérifiée dans le source porte [à vérifier] ;
- une valeur par défaut dit d'où elle vient : code ou configuration ;
- ce qui a été vu en lançant de l'app de référence s'écrit « constat d'observation », en mots propres ;
- la spec décrit et critique ; elle ne conçoit pas. Les solutions vont dans le design.
Supprimer ce commentaire une fois la spec rédigée.
-->

| | |
|---|---|
| **Chantier** | P# |
| **Statut** | BROUILLON · RELUE · VALIDÉE |
| **Version UE lue** | 5.8 |
| **Date** | AAAA-MM-JJ |
| **Modules UE parcourus** | noms de modules uniquement |
| **Design associé** | `docs/design/<systeme>.md` |

## 1. Périmètre

Ce que cette spec couvre, et ce qu'elle laisse à d'autres specs (avec renvois).

## 2. Rôle du système

À quoi sert ce système dans UE, pour qui, et ce dont le reste du moteur dépend.
Trois à dix responsabilités, formulées comme des verbes.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| | | |

Seuls les termes publics de systèmes et de fonctionnalités. La « notion neutre » est
celle que le design Rust pourra reprendre sous un nom à lui.

## 4. Flux de bout en bout

Un cas concret suivi du début à la fin, étape par étape : qui déclenche, sur quel
thread, avec quelles données, ce qui est produit, qui consomme. Un second flux si le
premier ne couvre pas le chemin d'erreur ou le chemin « rien ne change ».

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | | | | |
| sortie | | | | |

Ce que les autres systèmes attendent de celui-ci : c'est le contrat que le moteur Rust
devra offrir, sous une autre forme.

## 6. Modèle d'exécution

Threads concernés, propriété des données par thread, points de synchronisation, ordre
des étapes dans une frame, ce qui peut tourner en parallèle et ce qui ne le peut pas.

## 7. Mémoire

Allocations (par frame, par objet, par appel), allocateurs utilisés, durées de vie,
indirections sur le chemin chaud, disposition des données.

## 8. Invariants

Ce qui doit toujours être vrai. Numérotés `INV-1`, `INV-2`…

## 9. Cas limites et pièges

Situations où le comportement surprend, casse ou coûte cher. Numérotés `CL-1`, `CL-2`…
Pour chacun : la situation, ce que fait UE, pourquoi c'est un piège.

## 10. Coûts observés

Constats de lecture, pas mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| | thread · verrou · allocation · indirection · I/O · travail inutile | | |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `<SYS>-F1` | | | | D# ou « hors liste » | haute · moyenne · basse |

## 12. Comportements discutables à ne pas reproduire

Ce qu'UE fait pour des raisons historiques ou par contrainte d'architecture, et qu'un
moteur neuf n'a pas à porter. La raison, pas la solution.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

Ce qu'UE fait bien : idées, garanties, ergonomie, outillage. Ce n'est pas un modèle à
reproduire : c'est le niveau que le design devra **dépasser**, par ses propres moyens.

## 14. Exigences et questions pour le design

Exigences `EX-1`, `EX-2`… : ce que le système Rust doit garantir, tiré de la lecture.
Questions `Q-1`, `Q-2`… : ce que le design doit trancher. **Aucune solution ici.**

## 15. Limites de cette spec

Ce qui n'a pas été lu, ce qui reste incertain, ce qui dépend d'une autre spec.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Ce qu'un utilisateur ou un outil peut
déclencher ou lire sur ce système dans UE, et par quel canal. C'est l'inventaire dont le
design tirera sa surface de commande (terminal, MCP, UTCP).

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| | action · réglage · lecture · événement | console · éditeur · script · API distante · code seulement | oui / non / partiel | |

Signaler en particulier ce qui n'est accessible **que** par l'interface graphique ou
**que** par du code : ce sont les trous que le moteur Rust ne doit pas reproduire.

Relever aussi les **valeurs figées dans le code** d'UE qui gênent (taille, seuil, limite
qu'aucun réglage ne permet de changer) : la règle n°4 du moteur interdit de les figer.
