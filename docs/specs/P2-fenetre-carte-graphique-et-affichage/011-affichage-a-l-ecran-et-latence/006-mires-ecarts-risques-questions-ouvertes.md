# mires — 13. Écarts, risques, questions ouvertes … 13.4 Questions pour le mainteneur
Index : [mires.md](001-mires-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

- **Le mot « mire » avait deux sens dans le dépôt** : [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md), [présentation](011-presentation-sommaire-et-validation.md) et le plan appelaient
  « mire » l'image fixe de `p2-image-d-essai` et de `p2-fenetre`. **Ce design règle le mot** : « mire »
  désigne toujours une scène d'essai qui juge (le mot de DEC-285) ; l'image fixe de la première fenêtre
  s'appelle **« image d'essai »** ; une image de calibration (le blanc de papier) s'appelle **« image de
  réglage »**. Dans le code, rien ne change : les noms sont en anglais (`test_scene`), et ne se
  confondent pas avec l'image d'essai. Cette spec ne modifie aucune autre spec : la règle du mot est
  demandée, ligne par ligne, par l'exigence E-PRS-6 ([009](009-mires-exigences-aux-autres-specs.md)) ; elle
  ne retire aucune promesse (DEC-264).
- **La mesure de stabilité de C-11 attend O-18** ([ombres, ciel et image](../../P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md)) : jusque-là, les mires prennent la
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
- **`latency` attend le crochet d'essai de la présentation** (exigence E-PRS-1, texte exact au fichier
  [009](009-mires-exigences-aux-autres-specs.md)) pour son défaut volontaire : sans lui, elle n'entre pas au
  catalogue (R1), et `mires-L7` ne fusionne pas.
- **`idle-host` juge en comptes ce que le moteur compte déjà** (images, images rendues et présentées) ;
  les soumissions et les réveils des fils de veille et de présentation sont demandés à [gpu](../010-carte-graphique/001-gpu-sommaire-et-validation.md) et à
  [présentation](011-presentation-sommaire-et-validation.md) ([009](009-mires-exigences-aux-autres-specs.md)) ; tant qu'ils manquent, ils ne se jugent qu'au banc (`mires-L6`).

### 13.2 Risques

| Risque | Moyen de le lever |
|--------|-------------------|
| les comptes dont les mires ont besoin manquent aux designs ([009](009-mires-exigences-aux-autres-specs.md)) | l'état est écrit dès maintenant (§3.5) : `mires-L1a` n'emploie que ce qui existe ; ce qui manque (statistiques de nœud de l'ECS, peut-être les voies de publication) passe à `mires-L1b`, qui attend son lot ; un lot qui trouve un manque s'arrête plutôt que de le contourner |
| les images de lavapipe, WARP et Metal diffèrent | preuves relatives, seuils par chemin, plancher A/A par chemin |
| la machine de mesure sert au mainteneur | les mires qui chronomètrent ne tournent qu'au moment qu'il choisit (question du §13.4) ; refus « machine pas au repos » |
| un plancher A/A grand sur un chemin non déterministe rend un seuil lâche | les preuves d'image se jouent en `lockstep` et, d'abord, sur le backend de référence (plancher nul) ; le plancher est publié à côté de chaque chiffre |
| les mires se multiplient et coûtent trop de temps de contrôle | une par phénomène ; la CI aux portes seulement ; `test_scenes.batch.max` |
| un seuil « à mesurer d'abord » fixé sur un moteur encore lent fige la lenteur | il ne fait que baisser ; la règle 05 et C-10 restent au-dessus ; un défaut de performance se corrige (DEC-080), il ne se fige pas dans un seuil |

### 13.3 Ce qui reste à trancher, et qui le tranche

Chaque point a été vérifié le 2026-12-19 dans le code, les specs et sur internet. Ce qui reste ouvert dit
pourquoi, et quel lot le tranche.

| Point | Réponse au 2026-12-19 | Qui le tranche |
|-------|-----------------------|----------------|
| **les scènes exactes des familles de l'image** (§3.7) | **en partie écrites** par les specs des systèmes : le rendu de la scène nomme `scale-render`, `object-detail`, `motion-reprojection`, `fine-detail-flicker` dans ses lots ; l'image temporelle nomme `ghost-resolve` ; ombres, ciel et image nomme `transparency` et ses mires propres ; la lumière indirecte nomme `mires-indirect-echelle` et `mires-indirect-fuites` ; l'éclairage global nomme `mires-gi-*` ; les ombres détaillées nomment `page-seams`, `thin-casters-far` ; les textures virtuelles nomment `texture-detail` ; le terrain nomme `foret`, `herbe`, `vallee`. **Pas encore nommées** : `ghost-contact-shadow` (citée sans lot), `ghost-indirect`, `ghost-shadow-cache`, `ghost-reflection`, `ghost-fog`, `ghost-street`, `direct-light`, `indirect-light`, `reflections`, `shadows`, `world-detail`, et les mires des personnages | la spec de chaque système, à son premier lot (R7) ; exigences E-P3C-1, E-ECL-1, E-MONDE-1, E-P3D-1 |
| **la valeur « images pour suivre un mobile »** | **tranchée** : 0, déclarée par la passe (`TemporalProfile::follow_images`, spec de l'image temporelle, 009 et 014), comme cette spec le recommandait | — ; la mire la vérifie (R4) |
| **la charge GPU après P3** (le noyau de durée réglée) | **tenue** par la spec des shaders et pipelines (004, ligne « noyau de durée réglée de `cadence-under-load` ») ; d'ici là, les copies de `mires-L6` | le lot des shaders qui l'écrit |
| **le lot de l'ECS qui livre les statistiques de nœud** | **pas nommé** ; aucun compteur dans `crates/t3dd_ecs` | exigence E-ECS-1 (lot proposé : `ecs-statistiques-de-noeud`) ; `mires-L1b` l'attend |
| **les soumissions par file et les réveils des fils de veille et de présentation** | **absents** du code : `gpu.queue.list` dit la dernière valeur soumise, pas un nombre ; `present.status` n'a pas de compte de réveils | exigences E-GPU-1, E-PRS-5 ; `mires-L5` les juge en comptes s'ils existent à son ouverture, sinon `mires-L6` les mesure au banc, et la preuve en comptes d'`idle-host` les prend au premier lot de mire qui suit leur fusion (les lignes de `src/host_scenes/idle.rs` qui les lisent lui sont accordées) |
| **les brevets de FLIP** | **non tranché** : une recherche générale sur le web le 2026-12-02 puis le 2026-12-19 (le nom de la mesure, ses auteurs, NVIDIA) ne trouve aucun brevet ; une recherche dans les bases de brevets (titulaire NVIDIA, inventeurs des deux articles, mots « carte d'erreur perçue », « images alternées ») n'a pas pu être faite depuis cet outil | un agent de recherche, avant le départ de `mires-L2` ; si un brevet couvre la mesure, `mires-L2` écrit une mesure à nous qui l'évite |
| **les voies de publication lisibles d'une autre crate** | **à vérifier** dans le code de `t3dd_frame::publish` | l'ouverture de `mires-L1a` (sinon E-FRM-1, et le compte passe à `mires-L1b`) |
| **la mémoire d'un enfant `t3dd-test-scenes`** | ne peut pas être mesurée : la crate n'existe pas | `mires-L3` ; elle fixe le défaut de `test_scenes.batch.max` |
| **la lecture des marqueurs et de la mémoire de la carte depuis un module** | les commandes existent (`gpu.memory.status`) ou arrivent (`present.latency.read`, `presentation-L3`) ; la lecture directe d'un module n'est écrite nulle part | exigences E-PRS-2 (`mires-L6`) et E-GPU-4 (`mires-L8`) |

### 13.4 Questions pour le mainteneur

1. **À quel moment une série de mires peut-elle occuper votre écran en plein écran ?** Vous avez déjà dit
   que les bancs se mesurent quand la machine est libre (DEC-235) ; ce qui est neuf, c'est qu'une série de
   mires prend aussi votre écran entier, de quelques minutes à une demi-heure.
   **Par défaut, tant que vous n'avez pas répondu : (a)** (DEC-090 : en votre absence, l'agent prend la
   recommandation et le dit au rapport).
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

