# 346 — `rendu-L2`

- **Famille** : P3
- **État** : PAS FAIT
- **Ce que c'est** : rendu de base, suite


## Rapport

### Ce qui est fait

| Promesse (spec du rendu, partie 011) | Avant le lot | Maintenant |
|---|---|---|
| une vue immobile n'enregistre aucune passe (§3.17) | en partie : empreintes et passes gardées | fait : chaque vue a son interrupteur ; essayé sans carte |
| le groupe opaque à deux faces (§3.13) | absent : une face perdue, comptée | fait, essayé sur la carte |
| le tri par comptage, l'encodage des dessins par le noyau commun (§3.13) | absent | fait, essayé sur la carte |
| la répartition des paquets par somme préfixe (§3.10) | absente : un groupe de fils par instance | fait, essayé sur la carte |
| le cône de faces arrière, la taille des paquets (§3.10) | absents | fait, essayé sur la carte ; un réglage chacun |
| la table `RenderPolicy` | en partie : le mot `unmeasured` dans `render.status` | fait : quatre lignes, `unmeasured` |
| neuf commandes (§9) | absentes | fait ; deux ont changé de nom, et trois réponses sont incomplètes (liste ci-dessous) |
| le banc `bench/rendu-1m-instances` | absent | écrit, essai court passé ; mesure complète à faire |

- Les deux noms : `render.mesh.create` et `render.mesh.destroy`. La partie 008 dit pourquoi.
- Les trois réponses incomplètes, chacune reprise dans « Ce qui reste » :
  - `render.policy.list` : la date de mesure ;
  - `render.instance.get` : la visibilité mesurée par vue, le niveau de détail et la mobilité ;
  - `render.instance.list` : le filtre par mobilité.
- La page d'aide `docs/help/en/rendering/render.md` décrit les commandes et les deux réglages.
- Les sources de chaque méthode sont dans la partie 004, §3.10 (DEC-313).

### Comment c'est prouvé

- Sans carte : `src/module/switch_tests.rs`, `src/module/command_tests.rs` et les essais de chaque fichier.
- Sur la carte : `src/module/sealed_tests/`, étape `sealed-draw`. Une personne la lance sur un Mac.
- La partie 009 (§12) nomme les essais du lot.
- GitHub a essayé la tête relue, `b43735c4a`, sur macOS et sur Linux (passage 51727676714) et sur Windows
  (passage 51727680968) : tout passe. Depuis, la commande a refait l'empreinte des structures partagées, et
  `develop` est réuni avec la correction de demande 381.
- Le lot ajoute trente-cinq essais sans carte aux crates du moteur : trente et un à l'écriture, quatre à la
  relecture. Chacun a été vu rouge avec sa faute, sur GitHub. Les passages sont dans le tableau ci-dessous ; la
  ligne de la relecture compte aussi un essai de l'exemple et quatre essais complétés.
- Le lot ajoute neuf essais sur la carte : sept au rendu et deux aux noyaux. Les neuf passent sur un Mac à Metal 4.
  Chacun a été vu rouge avec sa faute (tableau ci-dessous).
- Le banc donne aussi la durée de la compilation du graphe (`graph_compile_ns`), que la spec 345 demande.
- Le banc a onze essais à lui. La relecture a vu rouge celui des images perdues, pas les dix autres.

| Essais sans carte vus rouges | Nombre | Passage |
|---|---:|---|
| interrupteurs des vues (5), chemins forcés, envoi demandé, noms suivis, maillage en échec, vue immobile | 10 | 51514747232 |
| pages d'instances, dernière forme d'un nom | 2 | 51516738597 |
| encodage des dessins, maillage généré (2), instance d'une entité, politique (2), groupes, sorties, places à rendre, noms (2), bits des shaders, comptes des images | 13 | 51524339793 |
| les six commandes jouées par le registre | 6 | 51525938659 |
| relecture : comptes des images (3), nom sans place, instances d'un nom (2), valeurs des shaders, étapes de l'éditeur, images en vol | 9 | 51720849123 |

- `slangc` compile tous les shaders, et les fichiers générés sont ceux de l'outil. La carte louée par GitHub est
  trop ancienne pour `sealed-draw` : une personne lance donc cette étape sur un Mac.
- L'étape `sealed-draw` entière est repassée après la réunion avec `develop`, sur la tête `d4628dba0` :
  142 essais, tous verts.
- La capture de l'image d'une vue a deux essais sans carte de plus, vus rouges sur le Mac puis verts :
  `the_image_of_a_view_is_read_by_the_commands` (l'export refusé par `gpu.usage_mismatch`) et
  `a_texture_shown_may_be_copied_outside` (l'usage de copie oublié par le graphe). Les essais sur la carte ne
  voyaient pas ce défaut : leur sonde copie elle-même la couleur, ce qui donne l'usage.
- La même scène, dessinée sans fenêtre par le lot et par `develop` d'avant lui, donne les mêmes images : dix
  captures de 1280 × 720 à neuf angles, aucun pixel différent.
- Le banc compile, ses propres essais passent. L'essai court (`--trial`) passe : sept cas, aucune
  fenêtre, aucune image perdue. Le Mac était très chargé : ses chiffres ne disent rien des images par
  seconde. La mesure complète reste à faire.

| Essai sur la carte | Faute posée, vue rouge |
|---|---|
| `double_sided_surface_draws_both_sides` | le groupe à deux faces dessiné par le pipeline à une face ; la normale du dos non retournée |
| `opaque_one_and_two_sided_groups_sort_in_order` | le curseur d'un groupe à zéro ; les deux groupes échangés |
| `draw_count_does_not_grow_with_the_scene` | un dessin compté par paquet |
| `meshlet_cull_balances_an_instance_with_many_meshlets` | l'instance cherchée dans son seul groupe ; un paquet écrit à la place du voisin |
| `more_meshlets_than_a_sum_holds_are_refused` | la retenue de la somme oubliée ; l'anneau de la sonde qui ne grandit pas |
| `backface_cone_and_small_meshlet_never_drop_a_covered_pixel` | le cône sans le rayon de la sphère ; la taille arrondie vers le bas |
| `still_view_submits_none_of_its_passes` | l'interrupteur toujours levé : 11 passes à une image immobile ; la version de la scène oubliée : 2 passes au lieu de 13 quand un objet bouge |
| `encoding_matches_the_processor` | un dessin vide laissé avec ses anciennes valeurs |
| `one_tile_is_summed_by_one_dispatch` | la somme d'avant lue dans une épine que rien n'a écrite ; le total laissé au lancement absent |

### Ce que la relecture a corrigé

| Défaut | Correction |
|---|---|
| au-delà de 32 bits, la somme des paquets candidats faisait lire des paquets hors du maillage | l'image ne dessine aucun paquet et le dit (partie 004, §3.10) |
| un nom de maillage sans place demandait toujours plus de mémoire, à chaque service | un nom demande une place, et attend le délai d'un refus de mémoire |
| un envoi demandé pendant une image pouvait faire rejouer les copies d'une image d'avant | la tête de l'image décide seule de ce qu'elle envoie |
| `render.instance.get` répondait pour une entité détruite dont une autre a pris l'indice en attente | la génération est comparée |
| `render.instance.list` gardait la scène longtemps : une image pouvait la manquer | des prêts courts ; l'écriture vient après |
| `render.mesh.create` ne relançait pas un maillage en échec | la même forme demandée à nouveau, ou détruite puis créée, se construit à nouveau ; `register_mesh` de la même forme ne change rien |
| l'essai des pages d'instances ne vérifiait pas le filtre par calques | il demande un calque plein et un calque vide |
| `more_meshlets_than_a_sum_holds_are_refused` échouait : la liste relue de 65 536 instances ne tenait pas dans une case de l'anneau de relecture, donc chaque image était refusée ; son maillage de huit millions de triangles était aussi trop long à découper | l'anneau grandit à la taille des listes demandées ; un maillage léger, d'un triangle par paquet |
| `backface_cone_and_small_meshlet_never_drop_a_covered_pixel` restait vert avec un cône sans rayon : ses formes fermées cachaient la faute | deux surfaces ouvertes en creux, vues de biais, s'ajoutent à la scène |
| le banc donnait ses réglages en arguments : un jeu livré les refuse | chaque cas a son projet, ouvert comme dossier de travail |
| le banc pouvait compter des images de chauffe | un seul fil écrit le compte des images |
| le banc comptait comme dessinées des images que la carte n'avait pas dessinées, et la sortie sans fenêtre en demandait sans limite : ses images par seconde étaient fausses | le banc compte ces images perdues à part ; la sortie garde un nombre borné d'images en vol |
| un nom de maillage sans place réveillait le module chaque milliseconde, tant qu'aucune image ne venait (fenêtre cachée) | le module attend l'image qui apporte la place |
| `render.stats.read` donnait à une image les octets et les changements d'une autre image, ou d'une autre sortie | chaque sortie a ses comptes, et ce qui vient après le plan d'une image reste avec elle |
| un nom enregistré comptait comme une instance de son maillage | seules les instances comptent |
| `render.mesh.get`, avec une place et un nom, répondait pour l'un ou l'autre | les deux doivent convenir ; la réponse donne aussi le monde |
| l'éditeur montrait trois passes neuves en anglais, hors de l'étape qui trouve le visible | la table des étapes les connaît |
| la liste des noms publics de l'éditeur n'avait pas les deux réglages neufs : son essai serait devenu rouge sur `develop` | les deux noms y sont |
| l'éclairage lisait les réglages de surface à chaque pixel, même sans surface à deux faces | il les lit seulement quand la face tourne le dos |
| la capture de l'image d'une vue (`render.view.list`, puis `gpu.texture.export`) était refusée, par `gpu.usage_mismatch` : la passe de relecture des comptes ne nomme plus la couleur d'une vue immobile, et c'est elle qui donnait à la texture l'usage de copie, par effet de bord | le graphe le dit : une texture exportée déclare qu'une commande la copie aussi (`copied_outside`), sans passe ajoutée |
| `render.mesh.create` acceptait une forme impossible, un rayon nul par exemple (demande 320) | la commande la refuse tout de suite, par la vérification de la construction |
| `render.meshlet.max_triangles` baissé en marche pouvait faire perdre des triangles aux maillages déjà bâtis (demande 321) | un réglage de découpe changé refait la scène ; un maillage bâti avec l'ancien réglage est écarté. Essai `a_lower_limit_of_triangles_cuts_the_meshes_in_place_again`, qui baisse le réglage sur une scène en place |
| l'élimination commune à deux vues traitait aussi celle qui est immobile, quand l'autre dessine (demande 322) | la carte ne teste rien pour la vue immobile, qui garde ses derniers comptes |
| une scène de mille objets payait la somme préfixe de toute sa place : trois lancements et deux coupures ; l'encodage des dessins attendait le rangement sans raison | un seul lancement jusqu'à 1 024 emplacements ; l'encodage est dans la passe du rangement |
| un lot tenu par le point de service pendant les passes accusait le graphe ; rien ne le montrait passe par passe | aucune passe n'accuse plus ; deux essais prennent le lot avant la scène, puis après elle : la faute remise dans chaque passe, seule, est vue rouge |
| aucun essai ne disait qu'un refus durable de la carte accuse la forme (demande 381) | `a_larger_ring_the_card_refuses_is_waited_for_by_no_one`, vu rouge |
| `render.mesh.create` ne rendait pas la clé du maillage (demande 323) | la réponse donne `key`, que `render.mesh.get` accepte |

### Ce qui reste

La ligne 240 du plan garde les deux premiers points : elle reste tant qu'ils ne sont pas faits.

- L'étape `sealed-draw` sur la vraie carte, avec les fautes des essais qui y tournent : fait.
- Une passe du banc et sa ligne de base : la mesure complète reste à faire, sur un Mac calme. Le critère de fin de
  la partie 011 les demande.
- Aucune mesure prise avant la correction du compte des images perdues ne vaut : le banc doit repartir de zéro.
- Le coût d'une scène simple n'est pas mesuré au calme. Une mesure bruyante du 2026-12-28 donnait environ 50 µs
  de carte en plus ; elle date d'avant la somme préfixe d'un seul lancement et l'encodage sans
  coupure. La mesure courte de la fiche du banc donne le temps de chaque passe. Jusqu'à 1 024 emplacements, toutes vues ensemble, une
  image dessinée ajoute trois lancements de calcul, deux coupures et un dessin indirect au premier lot. Une vue
  immobile n'enregistre aucune passe. Le cône et la taille retirent des triangles.
- Une piste reste pour une scène d'un seul groupe : `cull_meshlets` écrirait tout de suite la liste rangée, et le
  lancement du rangement serait vide. Elle épargne une copie de huit octets par paquet, pas une coupure.

Un défaut du moteur, vu par l'essai du banc, est corrigé sur `develop`, hors de ce lot (demande 381) : un anneau d'envoi
plein plusieurs images de suite arrêtait la sortie.

- Le banc ne change plus `render_graph.trial.lost_images` : il emploie la valeur par défaut du moteur.

La ligne 368 du plan (rendu de la scène) porte ceux-ci, par ses lots :

- L'événement `render.view_latched_after_off` : il attend l'ensemble de verrou de `present` (P-R2), que le lot
  `rendu-tardif` demande.
- Les historiques qui n'avancent pas (R-R1) : le graphe les avance encore à chaque image. Rien ne les lit
  encore. Le lot `rendu-occlusion`, qui les lira le premier, les demande.
- La visibilité de chaque instance par vue : elle vient avec les bits de `rendu-occlusion`.
- Le niveau de détail de chaque instance (`render.instance.get` dit zéro) : lot `rendu-niveaux`.
- La mobilité de chaque instance (`render.instance.get` dit `not_ranged`) et le filtre par mobilité de
  `render.instance.list` : lot `rendu-mobiles`.
- `render.policy.measure`, et la date de mesure de `render.policy.list` : lot `rendu-occlusion`.

Les autres ont une issue :

- Corrigé le 2026-12-29 (demande 319) : `render.stats.read`, `render.view.get` et le banc `rendu-1m-instances`
  rendent les temps de la carte par passe, reliés à leur image et à leur sortie.
- Corrigé le 2026-12-28 (demande 153) : une passe facultative sautée laisse chaque image dans la bonne
  disposition, sous une API qui la garde (Vulkan, Direct3D 12). Metal n'était pas touché.
- Corrigé le 2026-12-29 (demande 387) : une vue a sa propre capacité par sa règle `visible_capacity` ; sans elle,
  elle suit `render.cull.visible_capacity`.
