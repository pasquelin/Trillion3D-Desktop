# mires — 13. Écarts, risques, questions ouvertes … 13.4 Questions pour le mainteneur
Index : [mires.md](001-mires-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

- **Le mot « mire » avait deux sens dans le dépôt** : `gpu.md`, `presentation.md` et le plan appelaient
  « mire » l'image fixe de `p2-image-d-essai` et de `p2-fenetre`. **Ce design règle le mot** : « mire »
  désigne toujours une scène d'essai qui juge (le mot de DEC-285) ; l'image fixe de la première fenêtre
  s'appelle **« image d'essai »** ; une image de calibration (le blanc de papier) s'appelle **« image de
  réglage »**. Dans le code, rien ne change : les noms sont en anglais (`test_scene`), et ne se
  confondent pas avec l'image d'essai. Ce design ne modifie aucun autre document : l'amendement de
  vocabulaire est demandé, ligne par ligne, au §15 ; il ne retire aucune promesse (DEC-264).
- **La mesure de stabilité de C-11 attend O-18** (`image-finale.md`) : jusque-là, les mires prennent la
  part qui scintille.
- **Des outils tiers qui ne sont pas en Rust** (l'outil FLIP d'origine pour refaire l'étalon ; plus
  tard, peut-être ColorVideoVDP) : écart à « tout en Rust », qui couvre les outils. Coût : aucun dans le
  moteur ni dans la CI ; ces programmes sont lancés à part, à la main, sur la machine de mesure, pour
  produire ou recouper un étalon, jamais liés ni livrés (§10).
- **Les lots de P2 en cours n'ont pas de mire avant la première fenêtre** (DEC-285 (2)) : de `gpu-L3` à
  `exemple-L1`, aucun ne peut être jugé par une mire du catalogue, puisque la première mire de la carte et
  de la fenêtre (`idle-host`) a besoin de la fenêtre que livre `exemple-L1`. Ils tiennent leurs essais
  bloquants (repos de la carte de DEC-241, C-2, C-3). Ce qui suit est jugé (§14).
- **`presentation-L3` ne peut pas être jugé par `cadence-under-load`**, ni `bancs-L1` par `latency` :
  ces mires lisent ce que ces lots écrivent (les marqueurs, le banc de latence). Elles arrivent dans le
  lot qui suit (`mires-L6`, `mires-L7`), et tout lot qui touche ensuite ces systèmes fusionne avec elles
  vertes. Coût : un lot de chaque système passe sans sa mire ; le mainteneur le voit à la porte.
- **`latency` attend un crochet d'essai de `presentation.md`** pour son défaut volontaire : sans lui, elle
  n'entre pas au catalogue (R1).
- **`idle-host` juge en comptes ce que le moteur compte déjà** (images, images rendues et présentées) ;
  les soumissions et les réveils des fils de veille et de présentation sont demandés à `gpu.md` et à
  `presentation.md` (§15) ; tant qu'ils manquent, ils ne se jugent qu'au banc (`mires-L6`).

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| les comptes dont les mires ont besoin manquent aux designs (§15) | l'état est écrit dès maintenant (§3.5) : `mires-L1a` n'emploie que ce qui existe ; ce qui manque (statistiques de nœud de l'ECS, peut-être les voies de publication) passe à `mires-L1b`, qui attend son lot ; un lot qui trouve un manque s'arrête plutôt que de le contourner |
| les images de lavapipe, WARP et Metal diffèrent | preuves relatives, seuils par chemin, plancher A/A par chemin |
| la machine de mesure sert au mainteneur | les mires qui chronomètrent ne tournent qu'au moment qu'il choisit (question du §13.4) ; refus « machine pas au repos » |
| un plancher A/A grand sur un chemin non déterministe rend un seuil lâche | les preuves d'image se jouent en `lockstep` et, d'abord, sur le backend de référence (plancher nul) ; le plancher est publié à côté de chaque chiffre |
| les mires se multiplient et coûtent trop de temps de contrôle | une par phénomène ; la CI aux portes seulement ; `test_scenes.batch.max` |
| un seuil « à mesurer d'abord » fixé sur un moteur encore lent fige la lenteur | il ne fait que baisser ; la règle 05 et C-10 restent au-dessus ; un défaut de performance se corrige (DEC-080), il ne se fige pas dans un seuil |

### 13.3 Ce qui reste à détailler

- **Les scènes exactes des familles de l'image** (§3.7) : par le design de chaque système, sur ce contrat
  (R7).
- **La valeur « images pour suivre un mobile »** de chaque passe qui garde une histoire : choix du design de
  la passe ; recommandation de ce design : zéro, comme le mainteneur l'a ordonné au moteur web ; la mire
  vérifie la valeur déclarée.
- **La charge GPU après P3** (le noyau de calcul de durée réglée) : demandée à `shaders-et-pipelines.md`
  (§15) ; d'ici là, les copies de `mires-L6`.
- **Le lot de l'ECS qui livre les statistiques de nœud** : à nommer par l'amendement de `ecs.md` (§15).
- **Les lots qui livrent les soumissions par file et les réveils des fils de veille et de présentation** :
  à nommer par les amendements de `gpu.md` et de `presentation.md` (§15) ; `mires-L5` les juge en comptes
  s'ils sont fusionnés à son ouverture ; sinon le banc (`mires-L6`) les mesure, et la preuve en comptes
  d'`idle-host` les prend au premier lot de mire qui suit leur fusion (les lignes de
  `src/host_scenes/idle.rs` qui les lisent lui sont accordées).
- **Les brevets de FLIP** : à lire avant `mires-L2` (§10).

### 13.4 Questions pour le mainteneur

1. **À quel moment une série de mires peut-elle occuper votre écran en plein écran ?** Vous avez déjà dit
   que les bancs se mesurent quand la machine est libre (DEC-235) ; ce qui est neuf, c'est qu'une série de
   mires prend aussi votre écran entier, de quelques minutes à une demi-heure.
   *Recommandation* : (a) à la fin d'une étape, seulement quand vous avez dit que vous vous absentez, ou
   la nuit ; sinon la série attend. Autres choix : (b) seulement à la fin d'un chantier, avant le rapport ;
   (c) à tout moment où l'agent qui conduit la juge utile.

**Tranché par les règles déjà écrites, sans question** :

- **Refaire chaque mire dans l'app de référence ?** Non. La règle 05 fixe la comparaison avec l'app de référence aux trois scènes
  `cmp-*` (CMP-1 à CMP-3), avec C-10 et C-11 (DEC-069, DEC-074) ; l'image de référence de C-11 est le
  rendu hors temps réel de l'app de référence, aux `cmp-*` seulement (DEC-075). Une mire juge notre image contre la
  bonne image (§3.4.1) ; ajouter des scènes de comparaison serait un coût que personne n'a demandé (§11).
- **Qui relève un seuil ?** Le mainteneur seul : relever un seuil retire une promesse, ce que DEC-264
  réserve au mainteneur ; DEC-080 veut qu'un défaut de performance se corrige. La commande
  `test_scenes.threshold.raise` exige le numéro de sa décision et passe par la confirmation d'une
  personne (§3.4.4, §9).

---

