# Spec — <Nom du système>

<!--
Gabarit de spec. Règles : docs/regles/01-lire-specifier-concevoir.md.
Rappels impératifs :
- mots propres, aucun extrait de C++, aucun nom d'un autre moteur, aucune étude d'un concurrent ;
- toute affirmation non vérifiée porte [à vérifier] ;
- une valeur par défaut dit d'où elle vient : mesure, source publique ou raisonnement ;
- la spec décrit ce que le système doit faire ; elle ne conçoit pas. Les solutions vont dans le design.
Supprimer ce commentaire une fois la spec rédigée.
-->

| | |
|---|---|
| **Chantier** | P# |
| **Statut** | BROUILLON · RELUE · VALIDÉE |
| **Date** | AAAA-MM-JJ |
| **Sources** | l'étude du sujet, les documents publics lus |
| **Design associé** | le fichier `*-sommaire-et-validation.md` du dossier de cette spec |

## 1. Périmètre

Ce que cette spec couvre, et ce qu'elle laisse à d'autres specs (avec renvois).

## 2. Rôle du système

À quoi sert ce système, pour qui, et ce dont le reste du moteur dépend.
Trois à dix responsabilités, formulées comme des verbes.

## 3. Vocabulaire

| Terme du métier | Notre nom | Remarque |
|-----------------|-----------|----------|
| | | |

Seuls les termes génériques du métier. « Notre nom » dit ce que la chose fait.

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
devra offrir.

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
Pour chacun : la situation, ce que le moteur doit faire, pourquoi c'est un piège.

## 10. Coûts attendus

Des raisonnements, pas des mesures.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| | thread · verrou · allocation · indirection · I/O · travail inutile | | |

## 11. Risques

| Id | Risque | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `<SYS>-R1` | | | | | haute · moyenne · basse |

## 12. Comportements à écarter

Ce que le moteur ne doit pas faire, et la raison. Pas la solution.

## 13. La barre à tenir

Les garanties, l'ergonomie et les critères chiffrés que le design devra **tenir**.

## 14. Exigences et questions pour le design

Exigences `EX-1`, `EX-2`… : ce que le système Rust doit garantir.
Questions `Q-1`, `Q-2`… : ce que le design doit trancher. **Aucune solution ici.**

## 15. Limites de cette spec

Ce qui n'a pas été vérifié, ce qui reste incertain, ce qui dépend d'une autre spec.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Ce qu'un utilisateur ou un outil doit pouvoir
déclencher ou lire sur ce système, et par quel canal. C'est l'inventaire dont le
design tirera sa surface de commande (terminal, MCP, UTCP).

| Action ou état | Nature | Canal | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| | action · réglage · lecture · événement | console · éditeur · script · API distante · code seulement | oui / non / partiel | |

Une action accessible **seulement** par l'interface graphique, ou **seulement** par du code,
est un défaut : signale-la.

Liste aussi les tailles, seuils et limites que ce système doit laisser régler : la règle n°4 du
moteur interdit de les figer.
