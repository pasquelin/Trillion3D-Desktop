# Étude de l'affichage, de la latence et de la régularité des images (état de l'art au 18 novembre 2026) — partie 2/2
Index : [etude-affichage-latence.md](../etude-affichage-latence.md)

## 4. Ce que nos designs prévoient, l'écart, la recommandation

| Sujet | Ce que le dépôt prévoit | Écart avec l'état de l'art | Recommandation |
|---|---|---|---|
| **Présentation, mode** | T-LAT-1 : MAILBOX ou IMMEDIATE + limiteur, jamais FIFO par défaut ; flip DXGI ; CAMetalLayer « pour faible latence » | Le meilleur état connu est *FIFO piloté à l'heure + attente du système avant l'entrée* (DXGI waitable, `present_wait`/`present_timing`, `CAMetalDisplayLink`, Swappy). MAILBOX produit des images que le compositeur jette, donc du gaspillage ; mais c'est un repli simple quand l'heure n'est pas disponible | R2 ; question Q2 |
| **Images en vol** | T-LAT-2 : 2 au plus, réglable | DXGI recommande 1 (latence) ou 2 (débit) selon la somme processeur + GPU **[S4]** ; Anti-Lag/Reflex gardent la file vide **[S7, S11]** | **1 par défaut quand le GPU tient le budget, 2 sinon, choisi à chaud par la mesure** (R2) |
| **D, verrouillage de phase** (§3.9, §3.12) | D mesuré, `auto`, frontière de pas placée D avant l'image | Complet côté simulation. Manque la source *réelle* d'heure d'affichage et de fin GPU **par plateforme** | R1 ; `frame.md` §3.12 « Ce qui tranchera, en P2 » à compléter |
| **Late latching** | T-LAT-3 : caméra à late latching ; `LatePresentation` en CPU | OK pour la transformation ; pas de reprojection d'image | R5 (optionnelle, mesurée) |
| **Réduction de latence** | T-LAT-5 : Reflex et Anti-Lag 2 MUST ; DEC-048 : spécifiés non mesurés | XeLL absent ; pas d'interface commune ; l'extension Vulkan évite le SDK ; la génération d'images exige le mode allumé | R3 |
| **VRR** | EX-4 : le mode effectif lisible ; EX-13 : cadence lue | Pas de plafond calculé ; pas de règle pour la plage VRR | R6 |
| **HDR** | spec : HDR par un format de couche ; rien dans le brief P2 | Pas de profil de sortie, ni de tonalité adaptative, ni de réglage de blanc de papier | R7 ; à ajouter dans `presentation.md` |

---

## 5. Ce qui fera de nous les meilleurs

**La combinaison recommandée** **[I]** :

1. **Un pilote de rythme à nous, valable partout**, fondé sur l'*heure réelle d'affichage* lue
   par chaque plateforme et sur la durée mesurée de l'image (D déjà dans `frame.md`). Il démarre
   l'image *tard*, juste assez tôt pour finir avant l'échéance.
2. **Une attente du système avant la lecture de l'entrée** (objet d'attente DXGI, `present_wait`,
   `CAMetalDisplayLink`, Swappy) : file de présentation vide, une image en vol quand le GPU tient.
3. **Les SDK de fournisseurs en renfort, derrière une même interface** : Reflex, Anti-Lag 2, XeLL,
   branchés quand le matériel les offre, car ils connaissent la file de l'intérieur. Sur Vulkan,
   par les extensions du registre (sans SDK).
4. **Entrée sur un fil dédié, horodatée, et lue au dernier moment** ; late latching de la caméra ;
   reprojection de rotation tardive (marge de bord) **comme option mesurée**.
5. **VRR piloté** : plafond calculé sous le maximum, phase non cassée ; **HDR** par profil de
   sortie avec tonalité adaptée au pic réel.
6. **Mesure sur tous les chemins** : marqueurs, heures d'affichage, éclair, erreur d'animation.

**Pourquoi ça bat ce qui existe** **[I]** : chaque moteur ou SDK décrit ici ne tient qu'un morceau (un fournisseur, une plateforme). La combinaison donne la même chaîne et les mêmes marqueurs sur chaque plateforme ; les SDK ne font que l'améliorer.

**Ce qui reste un pari, à mesurer** :
- que le pilote de rythme du moteur égale Reflex/Anti-Lag 2 quand le GPU limite (B1) ;
- que FIFO piloté à l'heure bat MAILBOX en latence et en énergie sur Vulkan (B2) ;
- que la reprojection de rotation tardive est assez peu chère à 120 Hz et visible (B3) ;
- que l'attente de la précision sous Windows tient à 240–480 Hz (B5).

---

## 6. Les dix recommandations

**R1. Pilote de rythme du moteur, fondé sur l'heure d'affichage réelle de chaque plateforme.**
Sortie : `PresentationClock` dans `presentation.md` qui rend au conducteur (a) l'heure d'affichage
visée de l'image suivante, (b) la fin GPU de l'image précédente, (c) la fréquence de l'écran, par
plateforme (tableau §2.3). Sans lui, D de `frame.md` ne se verrouille que sur la sortie d'essai
de P1 **[S1, S3, S5, S19, S20, S27]**.

**R2. Présentation : attendre le système avant l'entrée, une image en vol par défaut, mode
choisi par capacité.** Objet d'attente DXGI, `present_wait`/`present_timing`, `CAMetalDisplayLink`,
Swappy ; la profondeur de file (1 ou 2) est choisie à chaud d'après les temps CPU et GPU mesurés ;
le mode FIFO « piloté » est le chemin principal quand l'heure est lisible, MAILBOX ou IMMEDIATE
seulement en repli, visible. **Amende T-LAT-1 et T-LAT-2** **[S4, S5, S34, S1]**.

**R3. Une interface commune de « mode basse latence »** avec les chemins Reflex (Vulkan par
`VK_NV_low_latency2`, D3D par NVAPI), Anti-Lag 2 (`VK_AMD_anti_lag`, SDK D3D), XeLL, couche ouverte
et « aucun » (le pilote de rythme R1). Marqueurs posés **toujours**, même éteint ; contrat « a-t-on
attendu ? » ; chaque chemin écrit et visible. Le chemin du SDK propriétaire passe par `deny.toml` :
voir Q4 **[S7, S11, S12, S13, S14, S15, S35]**.

**R4. Entrée : un fil dédié, horodaté, lecture au dernier moment, âge indépendant du type.** Tampon
sans verrou, un événement = horodatage OS + ordre ; consommé au nœud de frontière et relu au
démarrage de l'image pour la caméra ; aucun lissage par défaut ; test d'âge (EX-11) sur chaque
plateforme **[S31, S32]**.

**R5. Late latching de la caméra (MUST, T-LAT-3) et reprojection de rotation tardive (option
mesurée).** La caméra vit dans un petit tampon que la carte lit à l'exécution ; l'image est rendue avec une marge de bord ; le
déplacement final ne fait que tourner. **Pas** de déplacement de position avec remplissage avant lecture des brevets
**[S28, S9, S10 ; brevets NV]**.

**R6. VRR : plafond calculé, jamais en dur.** Plage lue (type de rafraîchissement par
`present_timing`, `minimumRefreshInterval`/`maximumRefreshInterval`, `DXGI_FEATURE_PRESENT_ALLOW_TEARING`),
plafond = max moins une marge mesurée sur la précision du limiteur ; ne jamais présenter sous la
plage minimale ; recette Apple de pacing par moyenne mobile du temps GPU en repli macOS **[S6,
S18, S19, S1]**.

**R7. HDR : profils de sortie lus au démarrage et à chaud, tonalité adaptée au pic réel, blanc de
papier réglable.** Rendu linéaire flottant ; dernier passage selon le profil (SDR, scRGB/EDR FP16,
HDR10 PQ, HLG) ; interface composée au blanc de papier ; reconfiguration sans redémarrage ;
repli SDR visible **[S22, S23, S25, S26]**.

**R8. La génération d'images est une option, comptée à part, jamais le moyen de tenir 120.**
C-10 se compte en images *rendues*. Elle exige le mode basse latence actif. Sa latence ajoutée est
mesurée et publiée avec le jeu et la carte **[S16, S17, S7, S15]**.

**R9. Mesure sur tous les chemins.** Marqueurs du moteur sur *tous* les moteurs graphiques (corrige
LAT-F8) ; éclair d'indicateur ; erreur d'animation par image dans C-6 ; capture d'une rig
matérielle (photodiode) ; export compatible PresentMon sous Windows **[S11, S29]**.

**R10. Limiteur et minuteries : la précision se mesure et se règle.** Minuteur haute résolution
par OS, attente en deux temps (sommeil jusqu'à une marge calculée sur la gigue mesurée, puis
attente active courte), aucune valeur magique, test de précision à 60, 120, 240 et 480 Hz
**[S33]**.

---

## 7. Changements proposés

Format : où, quoi, pourquoi. Les lots de P2 ne sont pas encore découpés (les designs ne sont pas
écrits) ; je nomme les sections.

**P1 — avant la validation de `frame.md`.**
- `frame.md` §3.12 « Ce qui tranchera, en P2 » : ajouter que D se mesure à partir de
  `PresentationClock` (R1), et que **l'entrée est datée à l'OS, pas au pompage** (R4). Un champ de
  plus dans l'interface de la présentation tardive : « heure d'affichage visée ».
- `frame.md` §3.13 : le tableau « P2 » cite déjà l'instant de présentation ; y ajouter « attente
  du système avant la lecture de l'entrée » et « minuteur à haute résolution » (R2, R10).
- `frame.md` §3.14 : dire que **la cadence de l'écran suit l'écran** (240, 480 Hz) et que
  l'attente du conducteur reste valable à 2,08 ms (R10).
- Lot `frame-L2` (conducteur, `ParkWaiter`) : prévoir une attente à haute résolution, par
  trait de plateforme, **sans** y mettre le code Windows (il vit en P2) ; `frame-L8` : un cas de
  banc « pas à 480 Hz ».

**P2 — `presentation.md`** (crates `t3dd_platform`, `t3dd_input`, `t3dd_present`).
- Un trait `PresentationClock` + table de capacités par plateforme (§2.3) ; modes de présentation
  *choisis par capacité* avec la table « capacité, chemin, repli » du §2.1 (DEC-142).
- Le choix 1 ou 2 images en vol à chaud ; l'attente du système avant la lecture de l'entrée.
- L'interface de « mode basse latence » (R3) et ses chemins, marqueurs toujours posés.
- Un fil d'entrée et son tampon (R4) ; un indicateur de mesure pilotable (R9).
- Le plafond VRR (R6) ; les profils HDR et le blanc de papier (R7).
- Commandes (règle n°3) : `present.status` (mode effectif, file, VRR, HDR, images perdues,
  fréquence de chaque écran), `present.set_mode`, `present.set_cap`, `latency.read` (JSON),
  `latency.marker`, `input.inject`, `display.list`, `display.hdr`. Réglages (règle n°4) :
  profondeur de file, marge de D, plafond, blanc de papier, profil de sortie, mode basse latence,
  lissage de souris éteint par défaut.

**P2 — `gpu.md`, `render-graph.md`, `shaders-et-pipelines.md`** : attentes et horodatages de présentation par backend, fences par image, un seul GPU qui présente ; une passe finale « sortie » par profil d'écran (tonalité, gamut, transfert, interface), la reprojection tardive en dernière passe optionnelle ; toutes les variantes de sortie (SDR, scRGB, PQ, HLG) compilées au chargement (C-3).

**Règles** : `03-techniques-de-pointe.md` : amender T-LAT-1 et T-LAT-2 ; ajouter T-LAT-8 à T-LAT-12
(pilote de rythme, attente du système, entrée sur fil dédié, VRR, HDR par profil) avec leur chantier
et leur mesure. `05-criteres-chiffres.md` : C-6 s'enrichit de l'erreur d'animation ; C-7 fixe le
protocole du banc matériel.

**P3** : dire que le rendu reste linéaire, flottant, jusqu'à la passe de sortie (R7).

**P8b (export web)** : l'heure d'affichage n'est pas demandable ; le navigateur cadence **[NV]**.

---

## 8. Bancs de préparation proposés

Aucun n'est lancé ici. Ils s'écrivent avant de choisir, sur la machine de mesure du moment
(M2 Max, Metal), et se refont sur chaque autre machine dès qu'elle existe (DEC-148). Chaque fiche
dit la machine, la commande, le commit.

| Banc | Question | Mesure | Machine |
|---|---|---|---|
| **B1** `bench/pilote-de-rythme` | Le pilote de rythme du moteur égale-t-il un SDK de fournisseur quand le GPU limite ? | latence médiane et p99 entrée → affichage, en images en vol 1 et 2, GPU à 100 % puis à 70 % | Metal ici ; Windows (Reflex, Anti-Lag 2, XeLL) et Vulkan dès qu'une machine existe |
| **B2** `bench/modes-de-presentation` | FIFO piloté, MAILBOX, IMMEDIATE : latence, images jetées, énergie | même scène, 60/120/240 Hz | Vulkan (pilote réel requis) ; Metal : `CAMetalDisplayLink` contre `presentAfterMinimumDuration` |
| **B3** `bench/reprojection-tardive` | Coût et latence de la rotation tardive à 120 Hz, artefacts de bord | durée de la passe, latence de rotation | Metal ; à refaire sur discrète |
| **B4** `bench/regularite` | C-6 avec erreur d'animation, avec et sans VRR | écart-type, 1 % bas, erreur d'animation | partout |
| **B5** `bench/precision-limiteur` | Précision de l'attente par OS à 60, 120, 240, 480 Hz | histogramme de l'écart à l'échéance, CPU brûlé | macOS ici ; Windows/Linux dès que possible |
| **B6** `bench/entree-haute-frequence` | Coût d'une souris à 1000/8000 Hz sur le fil d'entrée ; âge de l'entrée par type | âge à l'usage, CPU | Windows et macOS |
| **B7** `bench/hdr-sortie` | Coût de la passe de sortie FP16 / PQ ; tonalité adaptée au pic | temps GPU, bande passante | Metal (EDR) ici ; D3D12 dès que possible |
| **B8** `bench/latence-materielle` | Latence de bout en bout par photodiode, avec éclair d'indicateur | médiane, p99, écart au résultat des marqueurs | matériel à acheter (Q5) |
| **B9** `bench/generation-images` | Latence ajoutée de chaque produit, avec et sans mode basse latence | médiane, p99, images rendues contre affichées | par fournisseur, dès que possible |

Ces bancs appartiennent aux critères C-6, C-7 et C-10 de P2 et P3 ; ils ne sont pas des bancs de
comparaison avec l'app de référence (le brief P2 les prévoit à part).

---

## 9. Questions pour le mainteneur

Chacune avec ma recommandation en premier (DEC-088). Je n'ai rien décidé.

**Q1. La génération d'images : option comptée à part, ou moyen légitime de tenir 120 ?**
1. *Recommandé* : option, jamais comptée dans C-10 ; le moteur affiche toujours « images rendues »
   et « images affichées ». 2. Comptée dans C-10 avec la mention ; 3. Retirée du moteur.
Raison **[I]** : la génération ne baisse pas la latence **[S16, S17]** et le but est 120 images
*avec la latence la plus basse*.

**Q2. Le mode de présentation Vulkan par défaut.**
1. *Recommandé* : FIFO piloté à l'heure quand `present_timing` est lisible, MAILBOX en repli,
   visible ; on amende T-LAT-1. 2. Garder T-LAT-1 tel quel (MAILBOX d'abord). 3. IMMEDIATE + limiteur.
Raison **[I]** : MAILBOX jette des images et brûle de l'énergie ; le choix se tranche par B2.

**Q3. La reprojection tardive de rotation (R5) : écrite dès P2 en option, ou après la mesure B3 ?**
1. *Recommandé* : écrite en P2, éteinte par défaut, allumée si B3 la valide ; 2. Seulement le late
latching (rien de plus) ; 3. Rien avant la lecture des brevets. Les brevets se lisent *avant* le
design dans tous les cas (DEC-146, DEC-149).

**Q4. Les SDK fermés des fournisseurs (NVAPI/Streamline, SDK Anti-Lag 2, XeLL) : les lier, ou n'employer
que les extensions du pilote ?**
1. *Recommandé* : sur Vulkan, les extensions seules ; sur D3D12, chargement dynamique de la
bibliothèque du pilote quand elle existe, jamais liée statiquement, après lecture de leurs
licences (aucune de ces licences n'a été lue ici **[NV]**) ; 2. Lier les SDK ; 3. Ne pas les
employer. Cela touche DEC-061 (liste blanche de `deny.toml`) : le mainteneur tranche.

**Q5. Acheter un capteur de latence ?**
1. *Recommandé* : monter une rig maison (photodiode, microcontrôleur, clic USB), de l'ordre
   d'une petite dépense **[NV : prix non relevé]**, avec ses schémas ouverts dans le dépôt ;
2. Acheter un outil du commerce (LDAT, outil tiers) ; 3. S'en tenir aux marqueurs du moteur.
Raison **[I]** : sans photodiode, C-7 ne distingue pas « marqueur juste » de « écran lent ».

**Q6. Le blanc de papier et la calibration HDR.**
1. *Recommandé* : un écran de calibration dans le moteur, blanc de papier par défaut lu du système
quand il existe, sinon 203 nits (BT.2408 **[NV]**), réglable ; 2. Valeur fixe ; 3. Aucune calibration.

**Q7. Priorité aux écrans à très haute cadence (240–480 Hz).**
1. *Recommandé* : le moteur lit la cadence et choisit un pas de rendu entier du taux de l'écran
(ou suit le VRR), sans limite en dur ; 2. Plafond de rendu à 240 ; 3. 120 seulement.
Raison **[I]** : DEC-141, pas de plafond ; à 480 Hz le budget est de 2,08 ms.

---

## 10. Ce qui n'est pas vérifié

- **Aucun chiffre n'a été mesuré sur notre moteur.** Tous viennent de tiers, sur leur matériel.
- **Chiffres de fabricants** (Reflex 56/27/14 ms, « jusqu'à 75 % », « moins de 3 ms », Anti-Lag 2
  « 1 à 2 images ») : non confirmés indépendamment, sauf le relevé fragile du moddeur [S10].
  Le tableau d'IGN sur la génération d'images est arrivé par résumé, pas par son texte [S16].
- **Pages inaccessibles ou résumées** : Blur Busters (accès refusé, résumés de recherche) [S18] ;
  Apple (`CAMetalDisplayLink` sans corps ; plein écran exigé pour l'Adaptive-Sync daté de 2021 ;
  anomalies de `presentAfterMinimumDuration` tirées de forums ; `presentedTime`, MetalFX et la
  souris par l'interface des manettes non relus) ; Vulkan (`present_timing` sans date ni révision,
  pilotes de bureau qui l'offrent non vérifiés) [S1, S2] ; Wayland (dates de fusion de `fifo` et
  `tearing-control`) [S27].
- **Brevets** : rien lu sur la reprojection tardive, le remplissage, ni la génération d'images.
  À faire avant tout design (DEC-146, DEC-149).
- **Licences** : `low_latency_layer`, SDK Anti-Lag 2, SDK XeSS/XeLL, NVAPI/Streamline non lues ;
  les crates Rust usuelles (`ash`, `windows`, `objc2-metal`, `winit`, `wgpu`) sont réputées
  permissives, non vérifié ; chacune se lit contre `deny.toml`, et la recherche d'une voie sans
  `unsafe` (DEC-083) se fait dans le design.
- **Non couverts** : Xbox, PlayStation, Web ; Linux (libinput, évdev, pointeur relatif, VRR par
  compositeur) ; Android (`requestUnbufferedDispatch`, ADPF) ; HDR (203 nits BT.2408, HGiG) ;
  Metal 4. Le budget de recherche web de la session s'est épuisé avant la fin : une passe de
  rattrapage est conseillée avant `presentation.md`.
- **Perception** : études petites (8 à 28 participants) ; elles orientent, elles ne fixent aucun seuil.

---

## 11. Sources

Dates de consultation : 2026-11-18. « Résumé » = page rendue par un outil de synthèse.

- **S1** Khronos, proposition `VK_EXT_present_timing` — https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_present_timing.html (sans date ; PROPOSED sur certaines sections).
- **S2** Android, extensions de rythme Vulkan — https://developer.android.com/games/develop/vulkan/frame-pacing-extensions (Android 17, API 37).
- **S3** Android, bibliothèque de rythme (Swappy) — https://developer.android.com/games/sdk/frame-pacing
- **S4** Microsoft, « Reduce latency with DXGI 1.3 swap chains » — https://learn.microsoft.com/en-us/windows/uwp/gaming/reduce-latency-with-dxgi-1-3-swap-chains (2017, mis à jour 2025-06-10).
- **S5** Microsoft, « For best performance, use DXGI flip model » — https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model (mis à jour 2026-04-15).
- **S6** Microsoft, écrans à fréquence variable — https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/variable-refresh-rate-displays (mis à jour 2025-04-15).
- **S7** AMD GPUOpen, intégrer Anti-Lag 2 — https://gpuopen.com/learn/integrating-amd-radeon-anti-lag-2-sdk-in-your-game/
- **S8** AMD, AntiLag2-SDK — https://github.com/GPUOpen-LibrariesAndSDKs/AntiLag2-SDK
- **S9** NVIDIA, Reflex 2 et Frame Warp (2025-01-06) — https://www.nvidia.com/en-us/geforce/news/reflex-2-even-lower-latency-gameplay-with-frame-warp
- **S10** Tom's Hardware, démonstration de moddeur de Frame Warp — https://www.tomshardware.com/pc-components/gpus/intrepid-modder-builds-frame-warp-demo-from-nvidia-reflex-2-binaries-tech-remains-mysteriously-shelved-despite-greatly-reducing-latency (résumé de recherche).
- **S11** NVIDIA, blog du SDK Reflex pour l'esport — https://developer.nvidia.com/blog/optimizing-system-latency-for-esports-with-nvidia-reflex-sdk ; page Reflex — https://developer.nvidia.com/reflex
- **S12** NVIDIA Streamline, guide Reflex / PCL (copie lue par résumé de recherche) ; voir S11.
- **S13** Khronos, `VK_NV_low_latency2` — https://registry.khronos.org/vulkan/specs/1.3-extensions/man/html/VK_NV_low_latency2.html (résumé de recherche).
- **S14** GamingOnLinux, couche de latence ouverte (2026-05-18) — https://www.gamingonlinux.com/2026/05/new-low-latency-layer-brings-reflex-and-anti-lag-2-to-amd-and-intel-gpus-on-linux/
- **S15** Intel, XeSS (XeLL) — https://www.intel.com/content/www/us/en/developer/topic-technology/gamedev/xess.html ; TweakTown (XeSS 2) — https://www.tweaktown.com/news/106796/intel-xess-2-super-resolution-and-frame-generation-now-works-on-nvidia-amd-gpus/index.html
- **S16** HotHardware, DLSS 4.5 MFG — https://hothardware.com/news/nvidia-dlss-45-dynamic-mfg-tested (accès direct refusé, résumé de recherche) ; IGN relayé par https://www.aol.com/articles/hands-nvidia-dlss-4-5-130000865.html
- **S17** Digital Trends, latence et génération d'images — https://digitaltrends.com/?p=3826349
- **S18** Blur Busters, « G-SYNC 101 » — https://www.blurbusters.com/gsync/gsync101-input-lag-tests-and-settings/5/ (résumés de recherche seulement).
- **S19** Apple, WWDC21 session 10147, « Optimize for variable refresh rate displays » — https://developer.apple.com/videos/play/wwdc2021/10147/
- **S20** Apple, `CAMetalDisplayLink` — https://developer.apple.com/documentation/quartzcore/cametaldisplaylink (corps non rendu).
- **S21** Apple Developer Forums, fils 763426, 695591, 733033, 711033 (anecdotiques) — https://developer.apple.com/forums/thread/763426 etc.
- **S22** Apple, HDR dans une couche Metal ; `edrMetadata` — https://developer.apple.com/documentation/metal/displaying-hdr-content-in-a-metal-layer ; https://developer.apple.com/documentation/quartzcore/cametallayer/edrmetadata (résumés de recherche).
- **S23** Equalent, « HDR output on desktop platforms » (2023-02-16) — https://blog.equalent.net/posts/2023-02-16-hdr-output-on-desktop-platforms
- **S25** wgpu, surfaces HDR — https://wgpu.rs/doc/src/wgpu/documentation/color/hdr_surfaces.rs.html
- **S26** GamingOnLinux, protocole de gestion des couleurs fusionné (février 2025) — https://www.gamingonlinux.com/2025/02/wayland-colour-management-and-hdr-protocol-finally-merged ; Phoronix, Wayland Protocols 1.41 — https://phoronix.com/news/Wayland-Protocols-1.41
- **S27** Wayland, protocoles — https://wayland.app/protocols/commit-timing-v1 ; https://wayland.app/protocols/tearing-control-v1 ; Phoronix, 1.38 (FIFO, commit timing) — https://www.phoronix.com/news/Wayland-Protocols-1.38 ; Mesa 24.3 FIFO — https://phoronix.com/news/Mesa-24.3-Vulkan-FIFO
- **S28** Meta, late latching — https://developers.meta.com/horizon/blog/optimizing-vr-graphics-with-late-latching/
- **S29** Intel PresentMon (MIT) — https://github.com/GameTechDev/PresentMon ; **S29b** GamersNexus, entretien sur PresentMon 2.0 (2024) — https://www.gamersnexus.net/gpus-cpus-deep-dive/fps-benchmarks-are-flawed-introducing-animation-error-engineering-discussion
- **S30** Perception : (a) NVIDIA, « Aiming faster in games with low computer system latency » — https://developer.nvidia.com/blog/aiming-faster-in-games-with-low-computer-system-latency ; (b) Spjut, Boudaoud, Kim, arXiv 2105.10498 (2021) — https://arxiv.org/abs/2105.10498 ; (c) Klein, Spjut, Boudaoud, Kim, SIGGRAPH Talks (2024-07-18) — https://research.nvidia.com/publication/2024-07_smoothly-varying-frame-timing-first-person-gaming ; (d) Schmid, Halbhuber, Fischer, CHI PLAY 2023 — https://epub.uni-regensburg.de/55003/1/schmid_halbhuber_latency_variation_2023.pdf (résumé de recherche) ; (e) Liu et Claypool, CS:GO — https://web.cs.wpi.edu/~claypool/papers/csgo-net-local-21/paper.pdf (résumé de recherche).
- **S31** Microsoft, entrée brute — https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input (mis à jour 2026-03-18).
- **S32** TechPowerUp, souris à 8000 Hz — https://techpowerup.com/review/darmoshark-m5/6.html ; https://techpowerup.com/review/evga-x15/6.html
- **S33** Bruce Dawson, résolution du minuteur sous Windows (2020-10-04) — https://randomascii.wordpress.com/2020/10/04/windows-timer-resolution-the-great-rule-change/ (lu jusqu'à 100 000 signes sur 140 000).
- **S34** Khronos, `VK_EXT_present_mode_fifo_latest_ready` — https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_present_mode_fifo_latest_ready.html
- **S35** Tom's Hardware / Igor's Lab, Anti-Lag Vulkan (spécification 1.3.291) — https://www.tomshardware.com/pc-components/gpus/amd-anti-lag-steps-out-of-its-comfort-zone (résumé de recherche).
- Spec du dépôt (lue en entier) : `docs/specs/000-etudes/011-presentation-et-latence/etude-reference.md` (cité « spec »). Brief : `docs/specs/P2/000-chantier/P2-gpu-et-presentation.md`. Design : `docs/specs/P1/002-core-boucle-de-frame/spec-technique/frame.md`.
