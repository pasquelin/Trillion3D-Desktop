# Étude — l'audio d'un moteur : mise à jour du 2026-12-18 — partie 5/7
Index : [etude-audio.md](002-etudes-etude-audio.md)

## 11. Cadre de cette mise à jour

| | |
|---|---|
| **Date** | 2026-12-18 |
| **Auteur** | agent de recherche (DEC-140, DEC-313, DEC-323) |
| **Complète** | `004-…` §2.5 (propagation), §2.6 (voix), §2.13 (GPU) ; `006-…` §3, §8, §9, §10 ; `001-etude-reference.md` §11 à §13 |
| **Parties neuves** | 007 (propagation, réverbération, brevets), 008 (voix, spatial, rééchantillonnage, limiteur, codecs, plateformes, export), 009 (synthèse, bancs, questions, non vérifié) |
| **Renvois** | physique : `docs/specs/P5-physique/027-physique/` ; séquenceur et code temporel : `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/` ; monde et vent commun (DEC-299) : `…/000-presentation-du-chantier/001-chantier-monde.md` et `…/030-terrain-et-vegetation/` ; visèmes : `…/019-animation/` ; son des particules (DEC-297) : `…/026-particules/` |
| **Budget web** | environ 40 requêtes sur les 90 prévues (DEC-164) ; les pages refusées sont listées en §26 |
| **Statut** | proposition ; rien ici n'est une décision |

**Marques.** « source » : page lue, avec sa date. « inférence » : mon raisonnement. « non vérifié » : résumé, page refusée ou texte non relu. Les chiffres viennent des sources, avec leur matériel quand il est donné. Aucun chiffre ne vient de notre moteur. Les recherches ne portent que sur des sujets techniques.

**Règle de lecture.** Cette partie ne répète pas `004`. Elle donne ce qui est neuf ou corrigé depuis le 2026-11-18. Elle dit à chaque point comment battre Unreal.

### 11.1 Ce qui change dans les recommandations de `006`

| Sujet | Dans `004` / `006` | Maintenant | Source |
|-------|--------------------|------------|--------|
| Steam Audio | 4.8.1 du 2026-02-11 ; Apache-2.0 | Confirmé ; la page de téléchargement parle d'un « license agreement » : le lien avec Apache-2.0 est à relire | GitHub releases et page de téléchargement de Valve, lues le 2026-12-18 |
| Données acoustiques cuites | wave coding de Microsoft pris comme référence, brevet actif | Un article de février 2026 les remplace par des champs latents appris : 1,8 / 14 Mio contre 3,1 / 182 Gio | arXiv 2602.06937 (§12.3) |
| Brevets | revendications non lues | revendication 1 lue pour quatre brevets | §14 |
| Opus | 1.5 | 1.6 du 2025-12-15, 1.6.1 du 2026-01-14 | opus-codec.org (partie 6, §20) |
| Apple, groupes de travail | « non vérifié » | vérifié dans la documentation d'Apple | partie 6, §21 |
| Limiteur et sonie | « −1 dBTP, BS.1770 » | BS.1770-5 du 2023-11-22 lu | partie 6, §19 |
| Rééchantillonnage | « filtre contre le repliement » | chiffres de repliement et de vitesse publiés | partie 6, §18 |

---

## 12. Propagation : ce que font les meilleurs, 2024-2026

### 12.1 Les jeux

**Snowdrop (Massive, Ubisoft) : lancer de rayons sur carte graphique pour le son.**

- Le moteur est livré dans « Avatar: Frontiers of Pandora » (2023) et « Star Wars Outlaws » (2024). Source : fiche de la conférence GDC 2025 « GPU Raytracing for Audio in Snowdrop », GDC Vault.
- Le son emploie les mêmes mondes de rayons et les mêmes requêtes que le rendu, sur la carte graphique quand le matériel l'offre. Source : Digital Foundry, entretien avec Nikolay Stefanov, 2023-12-17.
- Le système final est **hybride**. Il s'appuie surtout sur les rayons. Il garde des volumes posés à la main pour les intérieurs et les portes. Source : Massive Entertainment, article du 2024-04-04.
- La conférence Sonic Days 2024 le dit net : le but était une propagation sans cuisson, sans pièces ni portails posés, sans matériaux étiquetés. L'annonce ajoute : « ils n'y sont pas tout à fait arrivés ». Source : Audiokinetic, programme de Sonic Days 2024.
- Avant, « The Division 2 » cuisait des réponses d'impulsion par pièce hors ligne (environ 2 200 pièces livrées, 5 000 possibles). Seul le moteur de réverbération tournait à l'exécution. Source : entretien Ubisoft, 2021-03-04.
- Constat de 2021 : la précision des rayons du rendu ne suffit pas pour la réverbération, mais l'obstruction devient « presque gratuite ». Source : même entretien.
- Leçon de mixage : une simulation trop réaliste devenait « trop lourde » à écouter. L'équipe a dû adoucir le mixage. Source : Massive, 2024-04-04.

**Wwise 2025.1 (publiée le 2025-11-20).**

- Nouveautés : filtre à double étagère (Dual Shelf Filter), courbes d'environnement de projet, répartition dynamique de la charge (Dynamic Load Balancing), regroupement d'émetteurs expérimental pour le calcul des chemins de réflexion et de diffraction, enregistreur ADM expérimental. Source : blog Audiokinetic, 2025-11-20.
- Les réflexions viennent de lancers de rayons stochastiques ; la diffraction est traitée dans le moteur de son ; les pièces et portails restent posés à la main. Source : page « Wwise Spatial Audio », Audiokinetic.
- L'en-tête du SDK de 2017 limite les réflexions géométriques à l'ordre 4 et note que le coût croît de façon exponentielle avec l'ordre. Source : en-tête public du module Spatial Audio, version 2017.2.0, dépôt des en-têtes d'Audiokinetic sur GitHub ; ancien.

**Unreal.**

- Par défaut, un son 3D est « panoramiqué » : panoramique linéaire ou à puissance constante. La HRTF et l'ambisonique passent par des greffons tiers. Source : documentation « Audio Engine Overview », Epic, lue le 2026-12-18.
- L'occlusion par défaut est « une trace asynchrone très peu coûteuse ». Les solutions avancées sont des greffons tiers. Source : même page.
- Unreal 5.7 ajoute une virtualisation « Seek Restart » (la voix suit le temps sans jouer, puis cherche sa position). Source : Tom Looman, 2025-11-12, d'après les notes de version.
- Unreal 5.7 a une page « Native Soundfield Ambisonics Rendering ». Le contenu n'est pas lu. Source : titre de la documentation d'Epic ; `[non vérifié]`.

**« Indiana Jones and the Great Circle » (MachineGames).**

- Mixage de référence en Dolby Atmos 7.1.4 sur Xbox, PS5 et PC. Les ambiances de base sont en ambisonique d'ordre 1. Les sons ponctuels viennent d'émetteurs. Source : A Sound Effect, 2025-02-05 ; Gamereactor, 2026-05-04.
- Le studio cite la HRTF personnalisée comme piste pour son prochain jeu. Source : Gamereactor, 2026-05-04. Voir DEC-187 : pas de HRTF personnalisée en première version.
- Ducking par bandes de fréquences, au lieu d'un ducking global, pour garder les dialogues clairs. Source : A Sound Effect, 2025-02-05.

### 12.2 La recherche

| Travail | Date | Ce qu'il apporte | Limite | Source |
|---------|------|------------------|--------|--------|
| Reciprocal Latent Fields (Ubisoft La Forge, Audiokinetic) | arXiv 2026-02-06 ; liste ACM « SIGGRAPH Conference Papers » (page refusée, 403) | Une grille de vecteurs appris et un décodeur symétrique remplacent les tables de wave coding | Géométrie fixe ; code non lu | arXiv 2602.06937 |
| MoD-ART | IEEE TASLP, 2025-07-24 | Réverbération tardive pour plusieurs sources et volumes couplés ; complexité « très favorable » face au lancer de rayons | Simulations seulement | IEEE Xplore, résumé |
| DiffGFDN | arXiv 2025-08-08 | FDN groupé appris sur des réponses mesurées ; un ordre de grandeur de moins d'opérations par échantillon que le modèle « Common Slopes » | Trois pièces simulées | arXiv 2508.06686 |
| liveRAZR (Oldenburg) | Forum Acusticum 2025 | Trouveur de chemins de diffraction, filtre de diffraction universel, FDN spatialisé, lignes à retard variables en 6 degrés de liberté | Code non trouvé | article euracoustics, CC BY 3.0 |
| Neural Acoustic Transfer | IEEE TVCG, 2025-10-06 | Réseau de 0,4 à 1,2 Mo ; 1 à 4 ms pour un masque de 7 à 40 s de son d'objet en mouvement | Rayonnement d'un objet, pas la propagation dans une salle | arXiv 2506.06190 |
| Opérateurs neuronaux profonds | PNAS, 2024-01-04 | Champs d'ondes complets dans une salle 3D, en millisecondes | IR échantillonnée à 2 kHz seulement ; 39 à 132 ms sur un GPU V100 pour cinq récepteurs | PNAS 10.1073/pnas.2312159120 |
| Diffraction « curl » (IEEE Access) | 2025 | Moins de 1 ms par image à 512² | Magnitude seule, 2D, sans réverbération, sans dépendance en fréquence | DOI 10.1109/access.2025.3641041 |

**Lecture `[inférence]`.**

- Les réseaux neuronaux de salle complète ne tiennent pas encore le temps réel audio : la bande passante est trop basse (PNAS) ou la scène est fixe (RLF).
- Ce qui est mûr : un décodeur minuscule appris sur des paramètres cuits. Il se mesure en dizaines de microsecondes.

### 12.3 Détail de Reciprocal Latent Fields (RLF)

**Ce que c'est.** Les paramètres acoustiques cuits (distance de chemin, direction d'arrivée, niveau du son direct, niveau des premières réflexions, temps de décroissance) dépendent d'une paire source-récepteur. Le wave coding de 2014 les stocke en champs 6D. RLF les remplace par deux champs 3D : une grille de vecteurs appris à 16 dimensions, lue par interpolation trilinéaire, et une fonction symétrique qui garantit la réciprocité source-récepteur. Source : arXiv 2602.06937, §4.1.

**Chiffres publiés** (deux cartes : « Audio Gym » / « WAL »).

| Méthode | Mémoire non compressée (float32) | Latence CPU pour 100 paires | Erreur de chemin | Source |
|---------|----------------------------------|-----------------------------|------------------|--------|
| Wave coding (vérité terrain) | 3,1 Gio / 182 Gio | 0 | n/a | arXiv 2602.06937, tableau 1 |
| RLF, décodeur diagonal (256 paramètres) | 1,8 Mio / 14 Mio | 46 µs | 0,19 m / 0,40 m | idem |
| RLF, décodeur semi-défini positif (4,1 k paramètres) | 1,8 Mio / 14 Mio | 93 µs | 0,17 m / 0,34 m | idem |

- Matériel : Intel Xeon W-2255, un seul fil, PyTorch, médiane de 100 inférences ; la latence vaut pour **un** paramètre acoustique et exclut l'accès aux données et l'interpolation. Source : légende du tableau 1.
- Test d'écoute de type MUSHRA : aucune différence significative entre RLF et la vérité terrain (p = 0,41). Source : même article, section sur l'évaluation subjective.
- Limite des auteurs : géométrie statique ; les portes prédéfinies sont un contournement partiel. Source : même article, conclusion.

**Comment cela aide à battre Unreal `[inférence]`.**

- Unreal n'a aucune propagation ondulatoire en natif (§12.1).
- Une table cuite de 14 Mio au lieu de 182 Gio rend la propagation cuite possible dans un grand monde. Elle tient en mémoire vidéo ou vive.
- Le coût d'exécution se compte en dizaines de microsecondes, hors du rappel du périphérique.
- **Piège.** Dans l'article, la vérité terrain vient d'une **simulation d'ondes** cuite (wave coding). DEC-187 écarte la simulation d'ondes. La revendication 18 de US 9,510,125 couvre justement « simuler un champ de pression, en extraire des champs de paramètres perceptuels, les coder » (§14). `[inférence]` : on ne reprend de RLF que le décodeur appris, entraîné sur des paramètres issus de **rayons** (vérité terrain géométrique) ; l'article ne l'a pas testé ainsi. À mesurer (B-AUD-14).

### 12.4 Comment battre Unreal sur la propagation

| Défaut d'Unreal (`001` §11) | Technique | Gain attendu `[inférence]` | Source |
|----------------------------|-----------|----------------------------|--------|
| `AUD-F13` : un rayon booléen par son, toutes les 0,1 s, sur le fil du jeu | Rayons groupés sur la scène de la physique ou du rendu, hors du rappel, résultat versionné et interpolé | Occlusion, transmission et diffraction continues ; aucune étiquette par objet | Snowdrop (§12.1) |
| `AUD-F27` : une seule réverbération par appareil | Paramètres de réverbération par source et par écouteur, lus d'un champ cuit ou de rayons | Écran partagé juste ; un son lointain dans la bonne salle | `001` CL-18 ; DEC-297 |
| Tout est posé à la main | Graphe de zones et portails **déduit de la géométrie** (partagé avec les PNJ), plus des volumes à la main en secours | Moins de travail ; même hybride que Snowdrop mais avec portails automatiques | Massive 2024 ; `006` §3 |
| Pas de transmission à travers les murs | Matériau acoustique lié au matériau physique (voir 027) ; transmission en 3 bandes | Voix dans la pièce voisine plausible | Steam Audio, `004` §2.4 |

**Dosage.** Le mixage de Massive montre que la physique pure fatigue. Chaque effet de propagation a un curseur de réalisme par catégorie de son, avec un défaut physique. `[inférence]` (voir la question Q-B de la partie 7).

### 12.5 Bancs de préparation ajoutés (suite de B-AUD-1 à 12)

| Banc | Question | Mesure |
|------|----------|--------|
| **B-AUD-13** `prep-audio-rayons-gpu` | Coût GPU et CPU des rayons d'occlusion, de diffraction et de réflexion sur la scène de rayons partagée ; concurrence avec le rendu | Médiane et 95e centile par image ; rayons par seconde ; matériel déclaré |
| **B-AUD-14** `prep-audio-champ-latent` | Décodeur de paramètres appris contre grille classique : erreur, mémoire, latence | Erreur de chemin et de niveau ; µs pour 100 paires ; écoute ABX |
| **B-AUD-15** `prep-audio-diffraction` | Filtre de diffraction universel (liveRAZR) contre UTD par bandes | Erreur par bande contre une simulation d'ondes ; coût par chemin |
| **B-AUD-16** `prep-audio-teleportation` | Doppler et propagation après un saut de position | Hauteur maximale et durée du transitoire ; absence de claquement |

---

## 13. Réverbération : état de l'art 2024-2026

### 13.1 Réseaux à retard à rétroaction (FDN)

Rappel de `004` §2.5 : un FDN donne une queue dense à petit coût. Les nouveautés :

- **Filtres d'atténuation différentiables** (Ibnyahya et Reiss, DAFx 2025, Ancône). Un égaliseur paramétrique de 12 bandes atteint une erreur quadratique de 1,7·10⁻³ contre 1,9·10⁻³ pour la référence à 31 bandes. Il emploie 108 opérations contre 284, soit **38 %** du coût. Source : DAFx25 paper 54, tableau 1. Les auteurs n'ont pas encore testé dans un FDN complet.
- **FDN minuscules sans coloration** (Springer JASMP, 2025-03-12). Optimisation pour éviter le son métallique. Source : titre et résumé ; `[corps non relu]`.
- **FDN à retard variable pour l'écran partagé** : DiffGFDN (§12.2) donne un FDN groupé qui s'adapte à la position.
- **Hybride rayons + FDN** (York et Yamaha, DAFx 2025). Un lancer de rayons d'ordre bas donne les premières réflexions ; un FDN différentiable donne la queue. Au test MUSHRA, il dépasse les deux références à rayons, surtout pour la parole. Au test 2AFC, les auditeurs sont proches du hasard face à l'enregistrement. Limite : le temps de réverbération du bruit « velours » dévie parfois (jusqu'à 20 % avec K = 3 étages dans l'article cité). Source : DAFx25 paper 17.
- **Estimation de la décroissance** par un petit réseau (DecayFitNet) : pris par l'article ci-dessus. `[inférence]` : on peut estimer la décroissance par bandes directement depuis l'histogramme d'énergie des rayons, sans réseau, au cook.

### 13.2 Convolution partitionnée

**CPU.**

- Le moteur MCFX-Convolver découpe la réponse en quatre partitions égales puis double la taille par groupes de quatre, jusqu'à 8 192 échantillons (valeurs par défaut). Il ne rajoute aucun retard au-delà du tampon de l'hôte. Il est jusqu'à 3,7 fois plus rapide que le moteur uniforme de SPARTA. Source : JAES, 2025-10-03, DOI 10.17743/jaes.2022.0224.
- Cet article emploie FFTW. FFTW est sous licence GPL (connu ; non revérifié ici) : on ne le reprend pas. En Rust : `rustfft` 6.4.1 (MIT ou Apache-2.0), `realfft` 3.5.1 (MIT), `fft-convolver` 0.4.0 (MIT, 2026-06-15, 292 067 téléchargements). Source : crates.io, lu le 2026-12-18. `fft-convolver` : absence d'allocation dans le traitement **non vérifiée**.

**Carte graphique.**

- La convolution uniforme sur carte graphique va jusqu'à **60 fois** plus vite que sur CPU. Elle tient le temps réel dès un bloc de 128 échantillons (2,67 ms) pour des filtres de 20 s et 32 canaux de sortie. La version CPU ne tient le temps réel à aucune taille de bloc dans ce banc. Source : arXiv 2509.04390, 2025-09-04.
- Latence de bout en bout mesurée (boucle sur une interface RME Fireface UFX+, JACK, Linux, 48 kHz) : 7,13 ms à 64 échantillons, 12,26 ms à 128, 19,47 ms à 256, 26,13 ms à 512, 47,47 ms à 1 024. Source : même article, tableau I. Cette latence inclut les convertisseurs analogiques ; elle ne vaut pas pour un jeu.
- Matériel exact de la carte graphique : non relevé `[non vérifié]`.
- Piste plus ancienne : tête de la réponse sur CPU, queue sur GPU, pour un retard nul (Birmingham City University, date non relevée). `[non vérifié]`.

**Lecture `[inférence]`.** La tête et la queue d'une longue réponse se séparent : tête sur CPU dans le rappel, queue sur GPU avec un bloc d'avance. Cela confirme `004` §2.13. Le GPU y reste hors du chemin critique.

### 13.3 Comment battre Unreal sur la réverbération

| Point | Unreal | Technique | Gain `[inférence]` |
|-------|--------|-----------|--------------------|
| Réverbération principale | une seule (zone de plus forte priorité, `001` CL-18) | FDN paramétrique par source et par écouteur, paramètres lus d'un champ cuit ou de rayons | Plus de réverbération fausse en écran partagé |
| Coût | convolution ou réverbération de plugin | FDN à filtres différentiables : 38 % des opérations pour la même précision de décroissance | Plus de voix avec réverbération pour le même budget |
| Queue longue (cathédrale) | greffon de convolution | tête CPU, queue GPU, un bloc d'avance | Réponses de 20 s sans coût CPU notable |
| Coloration | non traité | FDN optimisé « sans couleur » | Moins de son métallique |

**Banc.** B-AUD-6 (`004`) devient : FDN différentiable contre convolution, écoute ABX, coût CPU. B-AUD-7 : ajouter la convolution tête-queue avec bloc de 128.

---

## 14. Brevets : revendication 1 lue (DEC-332)

**Règle.** On n'emploie jamais une technique brevetée. On peut s'en inspirer pour faire mieux par une autre voie. Cette partie dit ce que dit la revendication 1 et propose une voie qui ne la lit pas. Aucune de ces lectures n'est un avis juridique `[inférence]` : le conseil de DEC-172 tranche. Les statuts sont ceux de Google Patents, qui précise qu'ils sont des suppositions.

| Brevet | Titulaire et dates | Revendication 1, résumée de près | Voie qui ne la lit pas `[inférence]` |
|--------|--------------------|----------------------------------|--------------------------------------|
| **US 9,510,125 B2** | Microsoft ; déposé 2014-06-20, accordé 2016-11-29 ; échéance estimée 2034 | Recevoir des réponses d'impulsion **paramétrées** d'un environnement ; décoder les paramètres ; calculer des poids, une **combinaison linéaire pondérée de filtres canoniques** dont les poids suivent les paramètres décodés | Ne pas mélanger des filtres fixes par des poids décodés. Les paramètres décodés règlent les **coefficients** d'un FDN unique (temps de décroissance par bande, gains de lignes) ou le résultat de rayons à l'exécution |
| **US 10,679,407 B2** | Université de Caroline du Nord ; priorité 2014-06-27, accordé 2020-06-09 ; échéance estimée 2035-06-29 | Subdiviser la scène en **parcelles** ; grouper les rayons diffus qui traversent la **même suite de parcelles** vers l'écouteur, dans l'image courante et une image précédente ; sommer les intensités avec les intensités précédentes ; produire le son | Ne pas regrouper par suite de parcelles. Accumuler un histogramme énergie-temps par bande, par écouteur, avec moyenne exponentielle des cases, sans mémoire de chemin |
| **US 12,099,784 B2** | Suntracker Technologies ; déposé 2023-03-08, accordé 2024-09-24 ; échéance estimée 2043-03-08 | Diviser les surfaces en parcelles à **échogramme** ; distribuer la puissance acoustique aux parcelles visibles ; choisir la parcelle qui a **le plus de puissance à réfléchir** ; répéter jusqu'à un seuil d'énergie restante ; jouer un signal convolué par un échogramme | Pas de radiosité acoustique par parcelles. Rayons + FDN (§13) |
| **US 12,243,510 B2** | Harman ; déposé 2022-10-20, accordé 2025-03-04 ; échéance ajustée 2043-07-08 | Diviser une plage de régimes de moteur en zones ; pour chaque zone, choisir un segment représentatif d'après sa **hauteur**, le **re-segmenter**, puis **superposer-additionner de façon synchrone à la hauteur** (PSOLA) | Pas de PSOLA. Changer la hauteur par conversion de fréquence d'échantillonnage asynchrone, que le brevet décrit lui-même comme l'état de l'art antérieur (§18), ou par synthèse harmonique |
| US 12,328,569 B2 | non lu | page non ouverte faute de budget | `[non vérifié]` |
| US 7,391,875 B2 | non lu | « mélangeur à limitation de crête » ; déposé 2004-06-21 ; échéance probable passée (20 ans) | `[non vérifié]` ; voir §19 |

Source des quatre revendications lues : Google Patents (US 10,679,407, US 12,099,784, US 12,243,510) et le texte USPTO publié par `image-ppubs.uspto.gov` (US 9,510,125), tous lus le 2026-12-18.

**Point d'attention majeur `[inférence]`.** La revendication 1 de US 9,510,125 est large : elle couvre « décoder des paramètres cuits, puis pondérer des filtres fixes ». La revendication 18 couvre la **cuisson** : simuler deux champs de pression variables dans le temps, émis depuis deux positions, en extraire des champs de paramètres perceptuels et les coder. La revendication 21 couvre l'application de filtres fixes dont le nombre n'augmente pas avec les signaux. Nos sondes cuites viennent de **rayons**, non d'un champ de pression simulé : cela les place hors de la revendication 18 (à faire confirmer). Une architecture « envois pondérés de chaque source vers un bus de réverbération partagé, dont les paramètres viennent d'un champ cuit » s'en rapproche. La recommandation T-AUD-8 de `006` devient donc :

1. La réverbération d'une source n'est jamais une somme pondérée de filtres canoniques fixes.
2. Les paramètres décodés (cuits ou issus de rayons) fixent les coefficients d'un **FDN dont les lignes et les filtres changent d'état**, un FDN par groupe de sources ou par écouteur.
3. Le conseil relit cette architecture avant le design de `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` (DEC-172).

**Brevets de l'étude `004` §2.5 non relus** : US 9,940,922 B1 et US 9,977,644 B2 (« Expired - Fee Related ») ; HRTF personnalisée (Dolby US 11,778,403 et US 12,096,200, US 10,659,908, WO2023000088). Statut inchangé. Aucune revendication n'est lue. `[non vérifié]`.

**Clustering de sources de Tsingos et al. (SIGGRAPH 2004).** L'article est public (§16). Un brevet associé est possible : **non vérifié**. À faire chercher par le conseil.
