# Étude — l'audio d'un moteur : mise à jour du 2026-12-18 — partie 6/7
Index : [etude-audio.md](002-etudes-etude-audio.md)

Cette partie suit la partie 5 (`007-…`). Les marques « source », « inférence » et « non vérifié » ont le même sens.

## 16. Milliers de voix : ce que disent les publications et les concurrents

### 16.1 Ce qui est publié

| Travail | Date | Ce qu'il montre | Source |
|---------|------|-----------------|--------|
| Tsingos et al., « Perceptual audio rendering of complex virtual environments » | SIGGRAPH 2004 | Élimination des sources inaudibles (masquage) et niveaux de détail spatiaux par regroupement en sources de substitution : plus de dix fois le nombre de sources d'un matériel 3D grand public, avec une baisse de qualité minime | DOI 10.1145/1015706.1015710, résumé |
| Tsingos et al., rendu progressif | I3D 2007 | Une scène de rue de 1 800 sources ; un budget de pré-mixage de 15 % suffit ; rapport signal sur interférence moyen 17 dB (4 à 34) ; la métrique « pinnacle » fondée sur la sonie donne les meilleurs résultats ; allouer plus de groupes aux sources visibles | DOI 10.1145/1230100.1230133, résumé |
| Gallo, Tsingos et al., « Prioritizing signals » | ICAD 2005 | Cinq métriques de priorité comparées ; le niveau RMS est un bon compromis pour parole, ambiance et musique ; de 0,7 % à 33 % des trames d'entrée se suppriment sans coût audible | article INRIA |
| Metan et Hacıhabiboğlu, culling perceptuel | DAFx 2016 | À nombre de sources écartées égal, le culling par masquage obtient de meilleurs scores de « richesse » que le culling par distance | DAFx-16, article 43 |

Les descripteurs précalculés (spectre, tonalité) tiennent « environ 1 à 4 Kio par seconde de son d'entrée » et se stockent avec l'échantillon. Source : Gallo et al., 2005.

**Dates.** Ces travaux datent de 2004 à 2016. Je n'ai trouvé aucun article récent (2024-2026) plus avancé sur le culling perceptuel de milliers de voix `[non vérifié : budget de recherche]`. L'idée est ancienne ; ce qui est neuf est de la faire tourner sur SIMD, hors du rappel.

### 16.2 Ce que font les concurrents

- **FMOD** (documentation 2.04) : 64 voix réelles par défaut, 512 voix au total (réglage de l'intégration Unreal) ; l'interface noyau accepte de 0 à 4 095 voix virtuelles ; pour un jeu courant, de 32 à 128 voix réelles et quelques centaines à mille voix virtuelles. Une voix virtuelle garde sa position de lecture et ses fondus. Une voix passe virtuelle sous un seuil de volume (défaut 0,0001) ou au-delà du plafond. Source : fmod.com/docs/2.04, pages « Settings » et « Managing Resources », lues le 2026-12-18.
- **Coût d'une voix, FMOD.** Banc du fabricant, 64 voix réelles, 48 kHz stéréo, bloc de 1 024 : Vorbis 6,88 %, FADPCM 3,10 %, PCM 1,59 % de la période du bloc. Matériel : Intel i7 860 à 2,8 GHz sous Windows 7. Source : FMOD, « Platform Details | Windows ». Matériel de 2009, chiffre de fabricant.
- **Lecture `[inférence]`.** Le décodage domine le mixage : Vorbis coûte environ quatre fois le PCM. Garder les sons courts en PCM prédécodé divise donc le coût. C'est ce que l'app de référence ne fait pas (`001` AUD-F7). L'extrapolation linéaire du PCM donne environ 0,025 % de bloc par voix sur ce matériel ; elle ne vaut pas pour nos machines.
- **Unreal 5.7** : nouveau mode de virtualisation « Seek Restart ». Source : Tom Looman, 2025-11-12. Les 32 voix par défaut et la virtualisation limitée aux boucles viennent de `001` (CL-10, valeurs par défaut).
- **Wwise 2025.1** : répartition dynamique de la charge, regroupement d'émetteurs (expérimental). Source : blog Audiokinetic, 2025-11-20.

### 16.3 Comment battre Unreal

| Point | Unreal (`001`) | Technique | Gain `[inférence]` |
|-------|----------------|-----------|--------------------|
| Voix réelles | 32 ; 8 en fondu | Voix légères mixées en SIMD par groupes ; budget en temps, non en nombre | Plus de voix pleines pour le même temps de bloc ; mesure B-AUD-3 |
| Sons courts | décodés à chaque lecture | PCM prédécodé ou bloc compressé court en mémoire | Pas de décodage dans la boucle de tir |
| Virtualisation | boucles seulement | Tous les sons virtualisables, avec mode « reprise à la position » | Aucun son court perdu ; état conservé |
| Choix des voix | tri instable par volume pondéré | Audibilité estimée par sonie, hystérésis, ordre stable et journal | Aucune permutation d'une image à l'autre |
| Foules | une voix par son | Regroupement en sources de substitution (Tsingos 2004) ou bus de zone | Milliers de sons pour le coût d'une trentaine de sources |

`[inférence]` : la métrique d'audibilité peut commencer au niveau RMS (Gallo 2005) avec des descripteurs précalculés au cook, puis monter à un modèle de masquage seulement si l'écoute (ABX) l'exige.

---

## 17. Spatial : binaural, ambisonique, HRTF

### 17.1 Ambisonique d'ordre bas et rendu binaural

- Engel, Goodman et Picinali (Acta Acustica, 2022-01-26) comparent neuf façons de préparer la HRTF pour un rendu binaural d'ambisonique, des ordres 1 à 44, avec des modèles perceptifs de localisation, d'externalisation et d'intelligibilité. **MagLS** donne la plus faible différence spectrale perçue (0,27 sone en moyenne, comme BiMagLS) et une externalisation modélisée supérieure à 0,9 dès l'ordre 3. Les auteurs recommandent MagLS « pour tout ordre ». **BiMagLS** est le meilleur pour de l'ambisonique « bilatéral » seulement (signaux pris aux oreilles). Source : article, section résultats.
- **Limite.** Ces résultats viennent de modèles, non de tests d'écoute. Les auteurs écrivent qu'ils doivent être validés par des tests d'écoute. Pour N < 5, MagLS a des erreurs de différence interaurale de temps plus fortes que d'autres méthodes. Source : même article.
- **MagLS masqué** (ICASSP 2025) : un réseau optimise les coefficients, un masque spatio-spectral garde les creux haute fréquence. Dans le cas testé, la localisation sur le plan médian modélisée s'améliore face à MagLS. Source : IEEE Xplore 10889034, résumé ; code et données non lus.
- **Opus 1.5** (2024-03-04) code l'ambisonique d'ordre 4 et 5. Source : opus-codec.org. Les ambiances ambisoniques d'ordre 1 à 3 se stockent donc dans le même codec que le reste.
- **Unreal** : panoramique par défaut ; HRTF et ambisonique par greffon (§12.1). L'app de référence a un panoramique linéaire par défaut (`001` AUD-F23).

**Recommandation `[inférence]`.** Confirme `006` recommandation 6 : HRTF directe pour les sources proches, ambisonique d'ordre 1 à 3 pour le reste, rendu **MagLS** avec table précalculée au chargement de la HRTF. BiMagLS ne s'applique pas à un champ commun encodé à partir de positions de sources. Le banc B-AUD-8 reste le juge.

### 17.2 HRTF : état 2024-2026

**Personnalisation.**

- Le défi LAP 2024 (rééchantillonnage spatial de HRTF) montre que « la plupart des soumissions n'ont souvent pas dépassé une HRTF générique obtenue en moyennant les HRTF d'entraînement ». Les méthodes apprises ne gagnent clairement qu'avec très peu de mesures (3 points). Les auteurs notent aussi les limites des métriques objectives. Source : rapport du défi LAP24, Imperial College (Spiral).
- RANF (MERL, ICASSP 2025), avec 5 mesures : erreur de différence interaurale de temps 18,7 µs, de niveau 1,2 dB, spectrale logarithmique 4,6 dB. Une sélection de HRTF existante donne 24,5 µs, 1,5 dB, 6,4 dB. Le voisin le plus proche donne 154,2 µs, 4,8 dB, 8,3 dB. Source : arXiv 2501.13017, tableau I ; données SONICOM.
- **Licences de ces travaux.** Le code RANF est sous AGPL-3.0 : inutilisable. L'article est sous CC BY-NC-SA. Source : GitHub de MERL et arXiv.
- **Brevets.** Inchangés (`004` §2.4). DEC-187 : pas de HRTF personnalisée en première version. Un studio majeur cite pourtant la personnalisation comme piste (§12.1).

**Lecture `[inférence]`.** Une HRTF moyenne bien choisie est une base sûre. Une sélection entre quelques profils, ou le chargement d'un fichier SOFA de l'utilisateur, couvre déjà DEC-187 sans brevet connu.

**Données et licences.**

| Jeu | Licence trouvée | Remarque | Source |
|-----|-----------------|----------|--------|
| HUTUBS | CC BY 4.0 | 96 sujets | `004` §2.4 |
| SADIE II | « apache2.0 » (notice Zenodo) | 18 sujets | `004` §2.4 |
| SONICOM | **contradictoire** : la page de l'équipe dit « disponible pour la recherche » ; le dépôt de MERL dit MIT | 200 sujets mesurés, plus de 350 depuis l'extension (120 mesures neuves, 200 HRTF de synthèse) ; HRIR à 96 kHz et 24 bits, 793 directions | AXD (Imperial College), lu le 2026-12-18 ; GitHub MERL |
| ARI, CIPIC, IRCAM, Aachen, 3D3A, Meta SS2, etc. | non lue | liste officielle des fichiers SOFA, page modifiée le 2026-11-02 ; licence par jeu non donnée | sofaconventions.org |

**Conséquence `[inférence]`.** Ne pas livrer SONICOM par défaut avant lecture du texte de licence : le mot « recherche » peut exclure l'usage commercial. Garder HUTUBS (attribution) et SADIE II comme jeux par défaut après lecture de leurs textes (DEC-187).

**Lecture de SOFA.** La crate `sofar` 0.4.1 (MIT ou Apache-2.0, 2026-12-13, 49 347 téléchargements) lit les fichiers SOFA ; la crate `hrtf` 0.10.0 (MIT, 2026-11-08, 827 518 téléchargements) fait la convolution. Source : crates.io, lu le 2026-12-18. Leur qualité n'est pas évaluée `[non vérifié]`.

### 17.3 Comment battre Unreal sur le spatial

| Point | Unreal | Technique | Gain |
|-------|--------|-----------|------|
| Spatialisation par défaut | panoramique | HRTF directe + ambisonique MagLS intégrés (DEC-297) | Localisation en hauteur et en profondeur sans greffon |
| Sorties | stéréo, 5.1, 7.1 | Objets de la plateforme par API système (DEC-187) + rendu maison | Mêmes résultats sur casque et haut-parleurs |
| Profil HRTF | greffon tiers | Profil moyen, choix parmi N profils, import SOFA | Meilleur ajustement sans brevet |

---

## 18. Rééchantillonnage et Doppler

### 18.1 Rééchantillonneur : mesures publiées

Source de tout le tableau : rapport « resampler comparison » de la crate `audio-engine-core`, exécution épinglée du 2026-07-27, Windows x86-64, processeur « Intel Family 6 Model 154 », rustc 1.93.1, 512 trames d'entrée, fil lié au cœur 2. Ce rapport est tiers et ne classe pas les moteurs : les voies f32 et f64, les filtres et les latences diffèrent.

| Moteur | Vitesse (ns par échantillon d'entrée, 44,1→48 / 48→44,1) | THD+N (dB) | Repliement 48→44,1 (dB) |
|--------|-------|------------|--------------------------|
| Rubato (FFT) | 9,1 / 7,9 | −200,8 / −209,8 | −232,8 |
| libsoxr (HQ) | 8,6 / 7,4 | −134,3 / −134,4 | −137,7 |
| libsamplerate (meilleure qualité) | 384,3 / 307,7 | −149,4 / −145,6 | −163,7 |
| SpeexDSP (qualité 10) | non repris | −136,6 / −137,8 | −123,4 |
| FFmpeg libswresample (défauts) | non repris | −106,6 / −108,7 | −19,9 |

- Les lignes Rubato mêlent la grande exécution (vitesse, latence) et un supplément compilé sans libsoxr (réponse objective) ; le rapport le dit lui-même.
- Rubato a une latence de 160 / 147 trames (environ 3,3 ms) dans la grande exécution. Source : même rapport.
- Les ordres de grandeur du repliement sont donc très éloignés : −20 dB (FFmpeg avec ses défauts) contre −233 dB. `[inférence]` : l'interpolation linéaire de l'app de référence (`001` AUD-F24) est dans la mauvaise moitié du tableau ; je n'ai pas de mesure du filtre linéaire lui-même.
- **Rubato** : deux familles. Le rééchantillonneur synchrone par FFT a un rapport fixe et donne la meilleure qualité. Le rééchantillonneur asynchrone par interpolation sinc accepte un rapport variable ; avec l'interpolation cubique, sa qualité égale celle du synchrone, mais il est plus lourd. L'interpolation polynomiale sans filtre est la plus rapide, sans protection contre le repliement. Le mainteneur de Rubato écrit (2025-01-24) que les deux donnent des artefacts « très en dessous de l'audible ». Source : page crates.io de la version 1.0.0 et dépôt GitHub, ticket 97. La page de la version actuelle (5.1.1, 2026-12-10) n'est pas relue. `[non vérifié]`.

**Recommandation `[inférence]`.**

1. Conversion de fichiers à 44,1 kHz vers le taux du périphérique : synchrone FFT, au chargement ou au cook, hors du rappel.
2. Hauteur variable (moteurs, impacts) : asynchrone sinc cubique, avec une longueur de sinc réglable. Réglage « qualité du rééchantillonnage » par catégorie (EX-28 de `001`).
3. Le banc B-AUD-17 (§25) vérifie qu'on atteint au moins −100 dB de repliement à coût égal ou meilleur que l'interpolation linéaire.

### 18.2 Doppler

- **Ligne à retard variable (VDL).** Une source ou un auditeur qui bouge change le retard de propagation. La lecture de la ligne rééchantillonne le signal. Le facteur par bloc vaut D = 1 − Δτ·fe / B (Δτ : variation du retard entre deux blocs ; fe : fréquence d'échantillonnage ; B : taille du bloc). Source : Acta Acustica, 2024-02-16, §2.1.
- **Interpolateur de lecture.** La lecture linéaire crée de la distorsion d'amplitude et du repliement pour les hautes fréquences. L'interpolation passe-tout du premier ordre les évite à coût égal. Un sinc fenêtré (Hann, 31 points) les fait disparaître. Source : DAFx 2022, article 9 ; Springer JASMP, 2024-10-03.
- **Mises à jour lentes.** Si le retard n'est mis à jour qu'un bloc sur n (rayons lents, fil de fond), Δτ vaut zéro, puis la somme de plusieurs blocs : la hauteur saute et le Doppler est exagéré. Le maintien de la dernière valeur donne un tremblement de hauteur. L'interpolation **linéaire** du retard supprime l'artefact ; elle est recommandée, la spline cubique est équivalente à l'écoute des auteurs. Il faut retarder les résultats de simulation du temps de propagation pour avoir des valeurs « futures ». Source : Acta Acustica, 2024-02-16, §3.3 et §4.3, §5.4.
- **Saut de position.** Faire varier le retard crée une transposition de hauteur. Pour un saut, un fondu enchaîné entre deux prises de retard évite ce Doppler. Source : SMC 2024, « Crossfading between several tap delays », résumé ; texte non relu.
- **Chemins multiples.** Chaque chemin (direct, réflexion, diffraction) a son propre Doppler ; leurs facteurs peuvent même aller en sens inverse. Source : DAGA 2018, article 42.
- Le modèle « dominé par le temps de la source » (Acta Acustica, 2025-01-03) n'est lu que par son titre. `[non vérifié]`.

**Comment battre Unreal.** Unreal fait le Doppler dans un nœud de graphe, avec la vitesse du son figée, sans lissage par défaut (`001` AUD-F17, F26). Nous : Doppler par VDL pour chaque chemin, vitesse du son réglable, retard interpolé entre deux mises à jour, fondu pour les téléportations (EX-31). Gain : aucune octave brusque, pas de repliement. Banc B-AUD-16 (partie 5).

---

## 19. Limiteur et sonie

### 19.1 Les normes

- **ITU-R BS.1770-5**, approuvée le 2023-11-22, « en vigueur ». Mesure de sonie : filtre « K », moyenne quadratique par canal, somme pondérée par canal (les canaux d'ambiance pèsent plus, la voie des basses est exclue), blocs de 400 ms avec 75 % de recouvrement, double seuil à −70 LKFS puis −10 LU. L'annexe 3 couvre les configurations à plus de 5 canaux, l'annexe 4 les signaux à objets. Source : UIT, PDF, lu le 2026-12-18.
- **Crête vraie.** Annexe 2 : atténuer, suréchantillonner **4 fois**, filtre passe-bas, valeur absolue. Le filtre d'exemple est une FIR à 48 coefficients en 4 phases ; la méthode peut être « similaire ou supérieure ». Le texte donne la sous-lecture maximale selon le suréchantillonnage (fréquence normalisée 0,45) : 0,554 dB à ×4, 0,136 dB à ×8, 0,034 dB à ×16. Source : même document.
- **Cibles par plateforme** (−24 et −18 LKFS, −1 dBTP) : inchangées dans `004` §2.7 (sources secondaires).

### 19.2 Limiteurs à anticipation

- **Max-filtre** (Hämäläinen, DAFx 2002) : un filtre de maximum glissant devant le détecteur de niveau garantit que la sortie ne dépasse jamais le seuil, quelle que soit l'entrée. La conception visait justement les jeux interactifs. L'auteur juge que N = 64 échantillons donne « déjà de bons résultats » ; **aucun test d'écoute** n'est fait. Source : DAFx-02, article.
- **Détecteurs de crête en cascade** (Sanfilippo, IFC 2022) : huit détecteurs de crête à maintien en cascade, suivis de lissages exponentiels. Un filtre FIR garantit la valeur exacte en un temps donné ; un filtre IIR converge de façon plus naturelle. Il recommande la FIR pour un limiteur « mur de briques ». Source : IFC-22, Zenodo.
- **Brevet.** « Peak-limiting mixer for multiple audio tracks », US 7,391,875 B2, déposé 2004-06-21 : revendications **non lues** ; l'échéance de 20 ans paraît passée (inférence). À faire vérifier avec §14.
- **Calcul `[inférence]`.** N = 64 échantillons à 48 kHz fait 1,33 ms de retard ajouté. Ce retard se compense en datant les commandes (DEC-185) ou en mettant la limite sur le bus final seulement.
- **Crate `ebur128`** 0.1.11 (MIT, 2026-10-26, 1 596 804 téléchargements) : sonie et crête vraie en Rust. Description et conformité à BS.1770-5 non lues `[non vérifié]`.

### 19.3 Comment battre Unreal

| Point | Unreal (`001`) | Technique | Gain |
|-------|----------------|-----------|------|
| Sortie | écrêtage dur ; marge de −6 dB sur chaque source | Limiteur à anticipation et à crête vraie ×4 sur le total ; marge sur le total seulement | Aucun claquement ; peu de voix = niveau plein |
| Mesure | analyse du sous-mix principal | Sonie intégrée BS.1770-5 par plateforme, lisible par commande | Niveau de dialogue stable (leçon d'« Indiana Jones ») |
| Ducking | par volume | Ducking **par bandes** (multibande) et chaîne latérale | Dialogues clairs sans baisser tout le mixage |

La proposition de ducking par bandes vient du mixage d'« Indiana Jones » (source : A Sound Effect, 2025-02-05).

---

## 20. Codecs : Opus 1.6 et les crates

### 20.1 Ce qui est neuf

- **Opus 1.5** (2024-03-04) : DRED (redondance profonde : une seconde de redondance pour 12 à 32 kb/s), PLC profond, amélioration à faible débit LACE et NoLACE, ambisonique d'ordre 4 et 5. LACE coûte 100 MFLOPS (environ 0,15 % de CPU), NoLACE 400 MFLOPS (environ 0,75 %). Le binaire grossit de 1,6 Mo (LACE et NoLACE). Source : opus-codec.org/demo/opus-1.5.
- **Qualité.** Dans le brouillon de l'IETF du 2025-11-06, à 9 kb/s : MUSHRA 85,4 pour NoLACE, 70,2 pour LACE. Source : draft-lechler-mlcodec-test-battery-02, tableau.
- **Opus 1.6** (2025-12-15), **1.6.1** (2026-01-14) : extension de bande passante (BWE) de la parole large vers la bande pleine, expérimentale ; DRED amélioré, modèles trois fois plus petits (600 Ko au lieu de 1 800 Ko) ; interface de 24 bits ; **Opus HD** expérimental (96 kHz, jusqu'à 2 Mb/s, quantificateurs jusqu'à 20 bits) ; précision à virgule fixe améliorée. Source : opus-codec.org, version 1.6 et news.
- **Compatibilité.** DRED, LACE, NoLACE et BWE ne sont **pas normalisés**. Le flux DRED de 1.6 est incompatible avec celui de 1.5 ; un décodeur incompatible ignore la charge sans bruit. Source : opus-codec.org/demo/opus-1.6. Les améliorations LACE, NoLACE et BWE se règlent au décodeur (complexité 6, 7 ou plus ; BWE à partir de 4) et ne changent pas le flux. Source : mêmes pages.

### 20.2 Conséquences

- Ces apports sont dans la bibliothèque C. Les décodeurs Rust vus en `004` §2.3 n'ont, à ma lecture, aucune de ces fonctions `[non vérifié]`. DEC-187 demande des décodeurs en Rust sûr : DRED, LACE, NoLACE et BWE ne viennent donc qu'avec un pont natif (DEC-083, DEC-086).
- **Recommandation `[inférence]`** : décodeur Rust de la norme RFC 6716 seulement en v1. Les options d'apprentissage restent éteintes. Elles n'entrent qu'après banc de conformité et décision. La voix réseau (module `voice`) peut s'en servir plus tard, au prix d'un pont natif.
- Pour des assets, DEC-332 permet des encodeurs C et C++ par pont natif dans le cuiseur seulement. L'encodage Opus des assets est donc possible avec libopus 1.6 côté cuiseur.
- **Crate `opus-decoder`** : toujours 0.1.1 (2026-03-12, MIT ou Apache-2.0, 328 812 téléchargements). Source : crates.io.

### 20.3 Comment battre Unreal

Unreal garde cinq formats, dont deux (Bink Audio, RAD Audio) sont des bibliothèques précompilées sous licence propre (`001` AUD-F21). Nous : un seul codec, Opus, sous brevets libres ; la même brique sert fichier, musique et voix. Gain : moins de décodeurs, aucune licence fermée.

---

## 21. Plateformes et fils : ce qui est maintenant vérifié

### 21.1 Apple : groupes de travail audio (remplace « non vérifié » de `004` §2.1)

- Disponibles depuis macOS 11, iOS 14, watchOS 7 et tvOS 14. Un groupe de travail est un ensemble de fils temps réel qui produisent le son pour une échéance commune. Seuls les fils temps réel peuvent le rejoindre. Source : Apple, « Understanding Audio Workgroups ».
- Le fil de rendu fourni par le cadre audio rejoint le groupe automatiquement. **Un fil auxiliaire** qui tourne en phase avec le fil d'entrée-sortie doit rejoindre le groupe du périphérique avec `os_workgroup_join`, puis `os_workgroup_leave` avant de finir. Le groupe s'obtient par `kAudioOutputUnitProperty_OSWorkgroup` (unité AUHAL ou AURemoteIO) ou par la propriété du périphérique. Source : Apple, « Adding Parallel Real-Time Threads to Audio Workgroups » ; « Porting your audio code to Apple silicon ».
- Un fil asynchrone (autre échéance) crée son groupe avec `AudioWorkIntervalCreate` et appelle `os_workgroup_interval_start` et `finish` à chaque cycle. Source : Apple, « Adding Asynchronous Real-Time Threads… ».
- Le conférencier du WWDC 2020 (Doug Wyatt) dit : à la question « dois-je créer mes propres fils temps réel ? », « la réponse est probablement non » ; la première règle est de **tout mesurer**. Source : WWDC20, session 10224.
- **Réponse de `004` §2.1.** On confirme le plan : rendre dans le rappel ; un fil auxiliaire temps réel seulement si un banc le justifie ; alors il rejoint le groupe.
- **Unsafe.** Ces appels demandent une crate-frontière (DEC-083). La recherche web de cette étude n'a pas trouvé de crate sûre qui les expose `[non vérifié : crates non listées une à une]`. `thread-priority` : couverture inconnue (`004`).

### 21.2 Comment battre Unreal sur les fils

Unreal sur macOS : priorité 45, aucune classe temps réel, aucun groupe de travail (`001` CL-24). Nous : rappel natif (déjà dans le groupe), fils auxiliaires dans le groupe. Gain attendu `[inférence]` : moins de coupures quand la machine passe en économie d'énergie. À mesurer (B-AUD-2).

---

## 22. Export et formats immersifs

- **IAMF** : version 1.1.0 (« AOM Final Deliverable », 2024-10-24) ; version 2.0.0 (« Final Deliverable », 2026-08-10). Le modèle est « agnostique du codec » ; il signale les algorithmes de rendu EAR et BEAR. Source : aomediacodec.github.io/iamf.
- **Logiciels de l'AOM.** `iamf-tools` v2.0.0 encode l'IAMF 2.0 ; le décodage viendra plus tard ; `libiamf` est le décodeur de référence. Licence **BSD-3-Clause-Clear**, qui dit : « aucune licence de brevet n'est accordée ». Source : dépôt GitHub `iamf-tools`. Cette licence **n'est pas** dans la liste de `deny.toml`. La licence de brevets de l'AOM (page aomedia.org/license) n'est pas lue `[non vérifié]`.
- **Rendu de référence.** `libear` (EBU ADM Renderer) est sous Apache-2.0, droits d'Ericsson 2019. Source : page de licences tierces du greffon Eclipsa. Elle est écrite en C++ ; on ne la lie pas (« tout en Rust »).
- **Wwise 2025.1** a un enregistreur ADM expérimental. Source : Audiokinetic, 2025-11-20.
- **Recommandation `[inférence]`.** Export du rendu hors temps réel (P6) : WAV ou BW64 multipiste d'abord ; IAMF en module éteint, encodeur écrit d'après la spécification (lecture permise, pas de code de l'AOM sans décision sur la licence) ; ADM après lecture de la norme `[non vérifié]`.

---

## 23. Crates et licences : état au 2026-12-18

Source : API de crates.io, lue le 2026-12-18. « Liste » = dans la liste blanche de `deny.toml`.

| Crate | Version, date | Licence | Dans la liste ? | Usage possible |
|-------|---------------|---------|-----------------|----------------|
| `cpal` | 0.18.2, 2026-08-16 | Apache-2.0 | oui | périphériques (DEC-185) |
| `rtrb` | 0.4.1, 2026-10-25 | MIT ou Apache-2.0 | oui | files sans attente |
| `rubato` | 5.1.1, 2026-12-10 | MIT ou Apache-2.0 | oui | rééchantillonnage (§18) |
| `rustfft` | 6.4.1, 2025-09-18 | MIT ou Apache-2.0 | oui | FFT |
| `realfft` | 3.5.1, 2026-10-26 | MIT | oui | FFT réelle |
| `fft-convolver` | 0.4.0, 2026-06-15 | MIT | oui | convolution partitionnée ; absence d'allocation non vérifiée |
| `hrtf` | 0.10.0, 2026-11-08 | MIT | oui | binaural (§17) |
| `sofar` | 0.4.1, 2026-12-13 | MIT ou Apache-2.0 | oui | fichiers SOFA |
| `ebur128` | 0.1.11, 2026-10-26 | MIT | oui | sonie et crête vraie |
| `opus-decoder` | 0.1.1, 2026-03-12 | MIT ou Apache-2.0 | oui | décodage Opus (banc) |
| `ogg` | 0.9.2, 2025-01-12 | BSD-3-Clause | oui | conteneur |
| `wide` | 1.8.0, 2026-12-13 | Zlib ou Apache-2.0 ou MIT | oui | SIMD portable |
| `pulp` | 0.22.3, 2026-06-20 | MIT | oui | SIMD avec détection à l'exécution |
| `firewheel` | 0.15.0, 2026-11-13 | MIT ou Apache-2.0 | oui, mais dépend de `triple_buffer` (MPL-2.0) | **refusée** (DEC-185) |
| `assert_no_alloc` | 1.1.2, 2021-08-03 | BSD-1-Clause | **non** | **refusée** sans décision ; test d'allocation à nous |

**Lecture.** La pile de base se couvre par des licences admises. Seul `assert_no_alloc` demande une décision, et il n'est plus mis à jour. `[inférence]` : un allocateur compteur maison, déjà prévu, suffit.
