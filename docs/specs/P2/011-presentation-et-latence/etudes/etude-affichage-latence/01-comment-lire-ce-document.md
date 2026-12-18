# Étude de l'affichage, de la latence et de la régularité des images (état de l'art au 18 novembre 2026) — partie 1/2
Index : [etude-affichage-latence.md](../etude-affichage-latence.md)

## Comment lire ce document

Chaque affirmation porte une marque :

- **[S1]**, **[S2]**… : *source*. Le numéro renvoie à la liste de la fin (lien, titre, date).
- **[I]** : *inférence*. Mon raisonnement pour notre moteur, à confirmer par un banc.
- **[NV]** : *non vérifié*. Lu dans un résumé, de mémoire, ou page inaccessible : une piste.

**Aucun chiffre de cette étude n'a été mesuré sur notre moteur.** Les chiffres publiés viennent
d'autres machines, nommées chaque fois que la source les donne. Beaucoup de pages (Apple,
Microsoft, Khronos) m'ont été rendues par un outil qui les résume : quand le détail compte et que
je n'ai pas pu relire le texte, je l'écris. Les requêtes envoyées sur internet ne portaient que le
sujet technique. L'app de référence n'est nommé que pour comparer. Un moteur de recherche m'a manqué en
cours de route (budget de recherches épuisé) : les sujets traités en dernier le sont avec des
pages lues directement, et je le signale là où cela limite la preuve.

Mots expliqués une fois : **latence** (du geste du joueur au premier pixel qui en montre l'effet) ; **image en vol** (travail commencé, pas encore affichée : plus il y en a, plus le débit monte et plus le geste vieillit) ; **flip** (échange sans copie de la zone dessinée et de la zone montrée) ; **VRR** (fréquence variable : G-Sync, FreeSync, ProMotion, l'écran attend l'image) ; **tearing** (déchirure : le haut d'une image et le bas de la suivante) ; **HDR** (blancs bien plus lumineux que le blanc de papier).

---

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

Décisions qui bornent le sujet (`docs/specs/000-etudes/suivi/decisions.md`) :

- **DEC-148** : la machine du mainteneur n'est pas une référence. Windows, Xbox, Linux, Android,
  macOS, iOS, PlayStation sont des cibles à égalité, avec tous les écrans et tous les matériels ;
  rien ne se suppose, tout se lit au démarrage ; les trois moteurs graphiques (Metal, Vulkan,
  Direct3D 12) s'écrivent en P2 ; l'interface de plateforme se remplit sans toucher au moteur,
  et ce qui est sous accord de confidentialité d'un constructeur vit à part.
- **DEC-142** : aucune fonction absente. Un chemin qui manque de matériel est écrit et bloqué,
  visible, avec sa raison. Chaque design tient une table « capacité, chemin, repli ».
- **DEC-116** : le monde avance à 120 pas par seconde par défaut. **DEC-130** : tout gain
  au-delà du bruit compte. **DEC-048** : Reflex et Anti-Lag 2 restent obligatoires pour leur
  plateforme (conçus, écrits « spécifié, non mesuré » tant qu'aucune machine ne les lance).
- Le brief de P2 : entrées lues au plus tard, deux images en vol au plus, régularité, marqueurs
  de latence ; critères **C-6** (écart-type du temps d'image < 0,5 ms, 1 % les plus lents
  ≥ 90 % de la cadence moyenne) et **C-7** (latence entrée → affichage, mesurée et publiée).
- Le but posé pour cette étude : la meilleure solution connue pour chaque fonctionnalité, afin de
  tenir **120 images par seconde, avec une image réaliste et la latence la plus faible**.

**La question que l'étude tranche** : quelle combinaison de présentation, de pilotage du
rythme, de lecture de l'entrée, de réduction de latence, de gestion de l'écran (fréquence variable,
HDR) et de mesure donne la latence la plus basse et la plus régulière, **sur chaque plateforme**,
sans dépendre d'un fournisseur de carte graphique ? Et que doivent écrire dès maintenant
`frame.md` et les quatre designs de P2 ?

Ordres de grandeur utiles (calcul, pas mesure) **[I]** : une image dure 8,33 ms à 120 Hz,
4,17 ms à 240 Hz, 2,08 ms à 480 Hz, 16,7 ms à 60 Hz. À 120 images par seconde, **une seule image
de retard vaut déjà 8,3 ms** ; trois images de retard (le défaut de l'app de référence en régime où la carte
graphique limite, d'après la spec, LAT-F1) font 25 ms avant même l'écran.

---

## 2. L'état de l'art, point par point

### 2.1 Les modèles de présentation et les files d'attente

**Ce que c'est.** Présenter une image, c'est la confier au système qui la montrera. Entre
l'image finie et l'écran il y a une file : le système garde quelques images d'avance pour ne
jamais manquer un rafraîchissement. Le réglage de cette file décide de la latence.

**Windows et Xbox : le modèle « flip » de DXGI.**
- Microsoft demande d'abandonner l'ancien modèle par copie (« blt ») : le flip donne
  « de meilleures performances, une consommation plus basse et plus de fonctions » **[S5, mis à
  jour le 2026-04-15]**. Une fenêtre sans bordure en flip peut devenir « Independent Flip » : le
  compositeur se rendort et les images vont à l'écran « avec la même efficacité que le plein
  écran exclusif » **[S5]**. Trois cas existent, selon la taille et le matériel : DirectFlip,
  DirectFlip avec mise à l'échelle par l'écran, DirectFlip avec plan matériel (MPO) **[S5]**.
  `IDXGIOutput6::CheckHardwareCompositionSupport` dit lequel est possible, ce qui permet de
  laisser le matériel agrandir l'image au lieu de le faire nous-mêmes **[S5]**.
- **Objet d'attente de latence** (`DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`) : la
  boucle attend que le système soit prêt à prendre une image *avant* de lire l'entrée et de
  dessiner. Sans lui, Microsoft décrit un « équilibre stable » où le jeu attend presque une image
  de trop entre le rendu et la présentation **[S4, mis à jour le 2025-06-10]**. Latence par défaut
  d'un tel swap chain : 1 image (la plus basse, mais moins de travail en parallèle) ; 2 images si
  processeur et carte graphique ont chacun moins d'une image de travail mais plus d'une image à
  eux deux **[S4]**. En Independent Flip on descend à 1 image **[S5]**.
- `DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING` « peut donner une latence encore plus basse que l'objet
  d'attente, même en fenêtre, sur les systèmes à plan matériel » **[S5]**, et il est obligatoire
  pour la fréquence variable **[S6]**.
- Les statistiques de présentation sont disponibles aussi en fenêtré **[S5]**.
- l'app de référence, d'après la spec : flip avec abandon, 3 tampons, **aucun objet d'attente de latence**
  (file par défaut du système) ; tearing autorisé s'il est supporté **[spec §6.5]**. C'est
  l'écart principal côté Windows.

**Vulkan (Linux, Android, Windows).** Les modes de la norme :
- FIFO (toujours présent, vsync strict) ; MAILBOX (la plus récente remplace la précédente) ;
  IMMEDIATE (tearing) ; FIFO_RELAXED.
- **FIFO_LATEST_READY** : nouveauté. À chaque retour de balayage, le système saute les images
  en attente et affiche la plus récente *prête* ; sans déchirure. Différence avec MAILBOX : MAILBOX
  traite les demandes dès qu'elles arrivent, FIFO_LATEST_READY pendant le blanking, ce qui est
  « utile avec une API de présentation à l'heure dite » **[S34, révision 1 du 2024-05-28, auteur
  NVIDIA ; ratifiée, promue en `VK_KHR_present_mode_fifo_latest_ready`]**.
- l'app de référence choisit MAILBOX dès que le vsync est « demandé » et que le pilote l'offre, plus un
  limiteur « très naïf » : gaspillage de carte graphique et rythme imprécis (LAT-F5, CL-4).
  Notre T-LAT-1 dit « Mailbox (ou Immediate + limiteur), jamais Fifo par défaut » **[brief P2]** :
  voir la recommandation R2 et la question Q2.

**Metal (macOS, iOS).** Trois outils :
- `present` d'un drawable avec `afterMinimumDuration` ou `atTime` : le pas de pacing intégré **[S19,
  WWDC21 session 10147]** ;
- `CAMetalDisplayLink` (iOS 17 et macOS 14, donc 2023) : l'horloge d'écran livre aussi le
  drawable, avec `preferredFrameLatency` (combien d'images d'avance on demande) et
  `preferredFrameRateRange`. Mélanger ce lien avec `presentAtTime` déclenche une assertion **[S20,
  résumé de la page Apple, corps non lu ; propriétés confirmées par des guides tiers]** ;
- `maximumDrawableCount` (2 ou 3) : avec 2, un forum rapporte une image affichée au prochain
  balayage si elle est finie à temps **[S21, anecdotique]**.
- Forums Apple, **anecdotiques** : présentations à 25 ms au lieu de 16 ms en ProMotion sur Sonoma 14.4.1, chemin direct non obtenu sur un M1 Max à 120 Hz, saccades en plein écran **[S21]**. À mesurer sur chaque version, jamais à croire.

**Wayland (Linux).** Quatre protocoles comptent, tous en phase « staging » **[S27]** :
`tearing-control-v1` (le client dit « tearing acceptable » : latence minimale, supporté par KWin,
Sway, Hyprland, Weston ; marqué absent pour Mutter, COSMIC, Gamescope sur la page lue) ;
`presentation-time` (retour d'horodatage de l'image affichée) ; `fifo-v1` et `commit-timing-v1`
(« présente l'image au plus près de l'heure demandée, pas avant » ; supportés par Mutter, Weston,
Hyprland ; Mesa les emploie pour son FIFO Vulkan depuis la 24.3). Donc un moteur sur Wayland
peut demander une heure d'affichage, mais **seulement chez certains compositeurs**.

**Table « capacité, chemin, repli » (présentation)** **[I]**, sauf les capacités marquées d'une source :

| Capacité lue au démarrage | Chemin | Repli (visible, jamais silencieux) |
|---|---|---|
| D3D12 : flip + objet d'attente + tearing autorisé **[S4, S5, S6]** | flip, 2 à 3 tampons, attente avant l'entrée | flip sans tearing |
| Vulkan : `present_timing` + `present_id2` **[S1]** | FIFO piloté à l'heure (cible calculée) | `present_wait` sans heure, puis FIFO + fences |
| Vulkan : seulement MAILBOX/IMMEDIATE | MAILBOX plafonné par notre pilote de rythme | FIFO |
| Vulkan : FIFO_LATEST_READY **[S34]** | choisi si le moteur présente à l'heure | FIFO |
| Metal : `CAMetalDisplayLink` (macOS ≥ 14) **[S20]** | lien d'écran + `preferredFrameLatency` | `CADisplayLink`/`CVDisplayLink` + `presentAfterMinimumDuration` |
| Android 17 : `VK_EXT_present_timing` **[S2]** | idem Vulkan | `VK_GOOGLE_display_timing` puis Swappy **[S2, S3]** |
| Wayland avec `commit-timing` + `fifo` **[S27]** | via Vulkan (Mesa) à l'heure | rappel de trame + `presentation-time` |
| X11 | modes Vulkan standard ; tearing possible | FIFO |
| Web **[NV]** | `requestAnimationFrame`, présentation du navigateur | aucune heure demandée possible |

---

### 2.2 La réduction de latence : fournisseurs, moteur, entrée tardive, reprojection

**a) NVIDIA Reflex.**
- Ce que ça fait : aligne le travail du moteur pour qu'il « se termine juste à temps pour le
  rendu », supprime la file de la carte graphique et réduit la contre-pression du processeur
  quand la carte limite **[S11]**. Mécanisme : une fonction de sommeil appelée au bon endroit de la
  boucle, plus des marqueurs (entrée, simulation, soumission, pilote, file, GPU) **[S11, S12]** ;
  les marqueurs doivent être posés même quand le mode est éteint **[S12, par la copie du guide
  Streamline lue par résumé]**.
- Chiffres du fabricant : « jusqu'à 33 % » de latence en moins pour le SDK **[S11]** ; Reflex 1 :
  environ 50 % en moyenne à son lancement en 2020 **[S9]**.
- Intégration : Direct3D par NVAPI (ou Streamline) **[S11]** ; Vulkan par l'extension
  **`VK_NV_low_latency2`**, publiée au registre Khronos **[S13]**. *Cette extension est exposée
  par le pilote : aucun SDK propriétaire n'est à lier en Vulkan* **[I]**.

**b) AMD Anti-Lag 2.**
- Le jeu appelle `Update` « juste avant de lire l'entrée » ; versions D3D11, D3D12 (pilote
  Adrenalin 24.6.1 et 24.7.1) et Vulkan (24.9.1) ; cartes RDNA 1 et plus **[S7]**. Dépôt
  GPUOpen, version 2.0.4 vue par recherche, avec un limiteur de cadence facultatif **[S8]** ;
  licence du dépôt **[NV]**.
- Chiffre du fabricant, en « images » d'après la fenêtre de l'outil : 1,0 à 2,0 images avec
  Anti-Lag 2, contre 3, 4 ou 5 images sans **[S7]**. C'est une mesure de l'outil AMD, pas une
  latence en millisecondes.
- Extension Vulkan : **`VK_AMD_anti_lag`**, arrivée avec la spécification 1.3.291 **[S35]**.

**c) Intel XeLL (partie de XeSS 3).**
- Calcule, à partir des horodatages de chaque image, le délai à imposer au processeur avant
  l'image suivante **[S15]**. Obligatoire pour la génération d'images XeSS sur tout matériel ;
  seul, il ne tourne que sur matériel Intel **[S15]**. SDK livré en binaires Windows **[S15,
  mars 2026 ; peut avoir changé]**.

**d) Équivalent ouvert.** Une couche Vulkan open source, `low_latency_layer`, implémente
`VK_NV_low_latency2` et `VK_AMD_anti_lag` « sur n'importe quel matériel », y compris sous Proton ;
première version, mesures faites par son auteur, licence non donnée par l'article, l'équivalent de
Mesa « semble ne rien faire » **[S14, 2026-05-18]**. Ce n'est pas un pilote : il retarde le
processeur selon les horodatages **[I]**. Deux leçons : (1) le *principe* est réalisable hors
du pilote ; (2) il est trop neuf pour en dépendre.

**e) La latence pilotée par le moteur (ce que ces SDK font, nous pouvons le faire).** Ces trois
outils font la même chose : *retarder le début de l'image pour qu'elle finisse juste avant son
échéance* **[S11, S7, S15]**. Pour le faire, il faut connaître (1) l'heure d'affichage visée et
(2) la durée de l'image. Ces deux données sont, ou seront, **lisibles par le moteur sur toutes les
plateformes** : `VK_EXT_present_timing` donne l'horodatage de chaque étage de présentation et
permet de viser une heure **[S1]** ; DXGI donne ses statistiques **[S5]** ; CAMetalDisplayLink donne
l'échéance **[S20]** ; Wayland donne `presentation-time` **[S27]** ; Swappy fait déjà tout ceci sur
Android **[S3]**. Notre `frame.md` a **déjà** la moitié du mécanisme : le retard D est *mesuré* et
la frontière de pas est *verrouillée sur l'image* (§3.9, §3.12). **[I]** Ce qui manque est la
moitié « présentation » : l'heure réelle d'affichage et la fin réelle du GPU, ramenées au
conducteur. Voir R1.

**f) Entrée échantillonnée tard.** Le principe commun : lire l'entrée *après* l'attente du
rythme et le plus près possible de l'usage (EX-2). AMD le dit explicitement (appel juste avant la
lecture de l'entrée) **[S7]** ; Microsoft aussi (attendre l'objet, puis lire, puis dessiner)
**[S4]**. L'app de référence : l'attente du limiteur précède le pompage, ce qui est bien **[spec INV-1]** ;
mais l'entrée est lue une fois par image et, selon le type (clavier macOS/Linux), vieillit d'une à
deux images (LAT-F2, LAT-F3).

**g) Late latching et reprojection tardive.**
- *Late latching* (VR) : juste avant l'exécution des commandes, la carte « verrouille » la pose
  la plus récente dans un tampon privé. Meta mesure sur ses exemples : ~30 ms de pose à l'affichage
  sans synchronisation ; ~1 image en synchronisé ; ~3 ms pour une rotation corrigée tard. Il faut
  que chaque shader lise la vue dans ce tampon, et le soutien du système et du pilote **[S28]**.
- *Reflex 2 « Frame Warp »* (annoncé le 2025-01-06) : pendant que la carte dessine, le processeur
  calcule la caméra suivante d'après le dernier mouvement de souris ; l'image finie est déplacée
  juste avant l'envoi à l'écran ; les trous qui apparaissent sont remplis par un algorithme
  prédictif **[S9]**. Chiffres du fabricant : 56 ms sans Reflex, 27 ms avec Reflex, 14 ms avec Frame
  Warp (*The Finals*, RTX 5070, 4K, réglages max) ; moins de 3 ms de latence moyenne à 800+ images
  par seconde (*Valorant*, RTX 5090) **[S9]**. Premier relevé indépendant : une démonstration de
  moddeur, 7,8 ms sans Frame Warp à 240 images par seconde, 1 à 2 ms avec ; l'outil de mesure
  « peut ne pas rapporter correctement » **[S10]**. La technique « reste mystérieusement en
  réserve » et n'a pas été livrée en jeu d'après la même source **[S10]** : **peu de preuves**.
- **Brevets : non vérifié.** NVIDIA et d'autres acteurs peuvent détenir des brevets sur le
  déplacement tardif avec remplissage. Aucune lecture n'a été faite ; la règle de DEC-146 et
  DEC-149 (lire avant d'écrire) s'applique.
- Pour un jeu sur écran plat **[I]** : une *rotation seule* est la partie sûre. Avec une marge de
  bord rendue en plus (garde-fou, quelques pour cent de la largeur), le déplacement de la caméra
  par rotation ne laisse **aucun trou** : on déplace l'image, on n'invente rien. Le déplacement de
  position, lui, exige la profondeur et un remplissage : c'est le terrain du brevet probable et du
  risque d'artefacts.

**Ce que le projet prévoit déjà** (`frame.md` §3.12) : mode `auto` avec D mesuré, verrouillage de
phase, présentation tardive des entités marquées (dont la caméra, T-LAT-3). Le design **décrit une
mise à jour tardive des transformations**, pas un déplacement d'image. Voir R5.

---

### 2.3 Le rythme des images (frame pacing) et sa mesure

**Ce que c'est.** Un rythme *régulier* compte autant que la vitesse : un joueur voit les
variations du temps d'image. L'étude NVIDIA présentée à SIGGRAPH en 2024 (exposés courts) : des
temps d'image qui varient de façon régulière en sinusoïde **baissent la note de fluidité**, sur un
écran à fréquence variable, avec une tâche de visée **[S30c ; pas de chiffre dans la page lue]**.
Autre résultat, à ne pas mélanger : une étude de CHI PLAY 2023 (28 participants) conclut que
**une variation de latence d'environ ±50 ms n'affecte pas mesurablement la performance**, alors
qu'une latence de base de 150 ms contre 50 ms la dégrade **[S30d]**. **[I]** Lecture : la gigue de
*latence* à ces échelles pèse peu, la gigue de *temps d'image* (le mouvement affiché qui saute) se
voit. C'est cohérent avec C-6.

**Les sources de mesure par plateforme.**

| Plateforme | Ce que le système donne | Source |
|---|---|---|
| Vulkan général | `VK_EXT_present_timing` : horodatage par étage (fin de file, requête sortie, premier pixel envoyé, premier pixel visible), propriétés de rafraîchissement (fixe, variable, adaptatif), échelle de temps calibrée avec le GPU, heure cible absolue ou relative, ID de présentation par `present_id2` ; **pas d'attente synchrone** (il faut interroger) ; file de résultats à dimensionner (sinon `QUEUE_FULL`) ; zéro peut signifier « jamais atteint » ; un écran dans une image miroir n'est pas distingué | **[S1]** |
| Android | `VK_GOOGLE_display_timing` partout où disponible ; `VK_EXT_present_timing` à partir d'**Android 17 (API 37)** ; Swappy par-dessus (Choreographer, horodatages, fences contre l'accumulation) ; sur Android l'heure cible nulle ou à plus d'une seconde est ignorée | **[S2, S3]** |
| Windows | statistiques de présentation DXGI, y compris en fenêtré ; PresentMon (ETW) | **[S5, S29]** |
| macOS/iOS | échéance du lien d'écran, `presentedTime` de la drawable **[NV : à relire dans la doc Apple]**, temps GPU du tampon de commandes | **[S19, S20]** |
| Wayland | `presentation-time` (retour), `commit-timing` (heure demandée) | **[S27]** |

**Les pièges mesurés ou documentés.**
- **L'accumulation de file** (« buffer-stuffing ») : si le jeu présente plus vite que l'écran, la
  file se remplit (taille typique 2 sur Android) et la latence monte d'une image **[S3]**.
- **Les temps d'image courts suivis de longs** sont perçus comme saccade **[S3]** ; Swappy utilise
  les horodatages de présentation pour ne pas présenter *trop tôt*, et des fences pour ne pas
  créer de contre-pression **[S3]**. - **Précision du sommeil sous Windows.** Intervalle par défaut du minuteur : 15,625 ms. Depuis
  Windows 10 version 2004, un `timeBeginPeriod` d'un autre programme n'agit plus pour tous ; un
  jeu doit demander lui-même sa résolution ; les minuteurs attendables à haute résolution
  (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) demandent Windows 10 1803 ou plus. Exemple lu : avec
  8 ms, `Sleep(1)` dure en moyenne environ 14,5 ms **[S33, 2020 ; la partie « minuteurs attendables »
  est du résumé non relu]**. Or notre pas nominal est de 8,3 ms à 120 Hz **[I]** : une attente par
  `Sleep` brut est impossible, et à 480 Hz (2,08 ms) il faut un minuteur à haute résolution suivi
  d'une courte attente active **[I]**. L'app de référence dort jusqu'à 2 ms avant l'échéance puis cède son
  tour en boucle, avec des valeurs fixes de 5 ms et 2 ms **[spec §6.4]** : « valeurs magiques »
  (§12 de la spec).
- **macOS** : l'écran ProMotion fait varier sa fréquence ; le moteur de l'app de référence suppose 60 Hz
  (LAT-F14) **[spec]**. Une fenêtre de 40 à 120 Hz peut tenir une image de 8 à 25 ms ; une image qui
  arrive 9 ms après la précédente est montrée aussitôt (coût de 1 ms au lieu d'un saut de 16 ms
  sur un écran fixe) **[S19, WWDC21]**. Apple conseille alors de **présenter au rythme le plus
  élevé que l'on peut tenir *régulièrement*, dans la plage de l'écran** ; en dessous du minimum de
  la plage, on voit du saut **[S19]**.

**Régularité mesurée comme il faut : l'erreur d'animation.** PresentMon 2.0 ajoute une
métrique d'**erreur d'animation** (écart entre l'instant simulé d'une image et son instant
d'affichage) pour dire qu'« un nombre d'images par seconde seul est trompeur » **[S29b, entretien
GamersNexus 2024 ; définition exacte NV]**. **[I]** Notre moteur a les deux horloges (instant de
simulation et instant d'affichage) : il peut calculer cette erreur lui-même, sans outil externe.
À mettre dans C-6.

---

### 2.4 La génération d'images et la latence

**Ce que c'est.** Un modèle fabrique des images *entre* les images vraies pour monter le nombre
d'images affichées. Il lui faut l'image suivante : donc il **retarde** l'image vraie d'au moins une
interpolation.

**Les produits.**
- NVIDIA : DLSS 4 / 4.5 « Multi Frame Generation » (jusqu'à 4×, 6× annoncé en mars 2026, mode
  « dynamique » qui limite le multiplicateur à la fréquence de l'écran) **[S16]** ; Reflex y est
  obligatoire **[S16]**. Génération d'images AMD FSR 3.x, qui demande des appels particuliers à
  Anti-Lag 2 (`MarkEndOfFrameRendering`, `SetFrameGenFrameType`) pour que l'outil sache quelle
  image est interpolée **[S7]**. Intel XeSS-FG, avec XeLL obligatoire **[S15]**. Apple MetalFX
  (interpolation d'images) : existence connue ; **contenu de la page non relu [NV]**.
- Mesures relayées (IGN, RTX 5080, 4K, réglages ultra) : *Oblivion Remastered* 31 ms sans génération
  d'images → 43 ms avec 4×, 215 images par seconde ; *Dragon Age: The Veilguard* 23 ms à 105
  images par seconde sans génération → 32 ms à 281 images par seconde avec 4× ; mode dynamique :
  245 images par seconde, 31 ms **[S16, relais de seconde main : le tableau d'origine n'a pas été
  relu]**. Le texte de HotHardware : avec Reflex dans les deux cas, l'écart de latence est « presque
  nul » dans un jeu, et la comparaison précédente était faussée parce que Reflex n'était pas allumé
  dans la mesure de base **[S16]**.
- Raisonnement de principe : à 60 images vraies, 240 affichées ne ramènent pas la latence à
  4,2 ms : elle reste de l'ordre de 16,6 ms **[S17, simplifié par son auteur]**.

**Ce qu'on en conclut** :
- La génération d'images **améliore la fluidité vue** et **n'abaisse pas la latence** ; dans les
  meilleures mesures (Reflex allumé) elle l'augmente peu, dans d'autres de 9 à 12 ms **[S16]**
  (deux jeux, une carte, 4K).
- **[I]** Pour notre but (120 images avec la latence la plus faible), elle ne doit jamais être
  *le* moyen d'atteindre 120. Le critère C-10 (images par seconde face à l'app de référence) se compte en
  **images rendues**, et le moteur rapporte séparément « rendues » et « affichées ». Elle sert aux
  écrans à très haute cadence (240–480 Hz) où le rendu seul ne suffit pas, et là elle doit exiger
  le mode basse latence actif, et publier sa latence ajoutée mesurée.
---

### 2.5 La fréquence variable (VRR) et le plafond

**Ce qui est établi.**
- Windows : le VRR exige le flip, `ALLOW_TEARING` à la création **et** au `ResizeBuffers`,
  intervalle de synchro 0 avec `PRESENT_ALLOW_TEARING` en fenêtré (sans bordure compris) ; et ne
  pas limiter les `Present` par un autre événement (le doc cite XAML) **[S6, mis à jour le
  2025-04-15]**.
- macOS : l'Adaptive-Sync demande un Mac pris en charge, un écran pris en charge avec VRR
  allumé, et **le mode plein écran** (WWDC 2021) ; on détecte l'écran avec `minimumRefreshInterval`
  ≠ `maximumRefreshInterval` **[S19]**. Si ce prérequis du plein écran tient encore aujourd'hui,
  **non vérifié** : la session date de 2021, et la spec de l'app de référence note que la bascule plein écran
  décide du vsync (CL-6). Sur iPad/iPhone ProMotion : 120 Hz non garanti (« Limiter la fréquence
  d'images » en Accessibilité, chauffe, Mode économie d'énergie plafonnent à 60 Hz) **[S19]** ;
  l'exigence d'une clé dans le fichier d'information de l'app pour dépasser 60 Hz sur iPhone vient
  de guides tiers **[NV]**.
- Vulkan : `VK_EXT_present_timing` signale le type de rafraîchissement (fixe, variable,
  adaptatif) **[S1]**. Wayland : `tearing-control` pour demander le tearing **[S27]** ; la gestion du
  VRR par chaque compositeur **[NV]**.
- Les mots du WWDC : *« présenter à la fréquence la plus haute que l'on peut tenir régulièrement »*
  **[S19]**. Apple fournit même la recette de pacing : moyenne mobile exponentielle du temps GPU
  (alpha 0,25) comme durée minimale de présentation **[S19]**.

**Le plafond.** Blur Busters (testeur indépendant, G-SYNC) a mesuré qu'**une cadence plafonnée
quelques images sous le maximum de l'écran évite que la file du pilote ne rajoute de la latence** ;
leur ancien test donnait « 2 images par seconde de moins » suffisant, et ils refont ce test avec
un meilleur matériel (« est-ce encore vrai, et la marge dépend-elle de la fréquence ? ») **[S18, page
non lue en direct (refus d'accès), résumés de recherche]**. Les mêmes sources signalent des
sauts de latence au bord de la plage VRR, et que le limiteur du pilote ajoutait environ 2 images
d'attente dans leurs anciens relevés **[S18, NV pour les chiffres]**. **[I]** Pour nous : le plafond
n'est pas une valeur écrite en dur ; il est *calculé* à partir de la plage lue et de la précision
mesurée de notre propre limiteur, et il se règle (règle n°4). Un limiteur *interne*, placé avant la
lecture de l'entrée, donne la latence la plus basse ; c'est ce que l'app de référence fait bien (spec §13).

**La cadence de l'écran, à lire et à suivre.** Windows donne la fréquence du mode courant ;
macOS et Linux de l'app de référence supposent 60 Hz (LAT-F14, CL-7) **[spec]**. Notre EX-13 exige la lecture à
chaud sur chaque plateforme, y compris l'ajout et le retrait d'un écran **[spec]**.

**Plusieurs écrans.** `VK_EXT_present_timing` précise que les mesures ne peuvent pas être
attribuées à chaque écran d'une image miroir **[S1]**. **[I]** Règle simple : un swap chain par
fenêtre, son rythme suit l'écran qui contient la plus grande part de la fenêtre, et un changement
d'écran relit tout. Sur un ordinateur à deux cartes, l'image présentée sur l'écran branché à l'*autre*
carte doit traverser le bus : Microsoft conseille un swap chain moins grand pour une fenêtre
secondaire **[S5]**.

---

### 2.6 Le HDR et la tonalité selon l'écran

**Ce qui est établi, plateforme par plateforme.**

| Plateforme | Chemin recommandé | Lire sur l'écran | Source |
|---|---|---|---|
| Windows (HDR du bureau, 1703 et plus) | flip, tampon `R16G16B16A16_FLOAT`, espace `RGB_FULL_G10_NONE_P709` (scRGB linéaire, 1,0 = 80 nits) ; ou 10 bits + PQ (HDR10) avec une passe de rotation de gamut | `IDXGIOutput6::GetDesc1` (luminance min, max, pleine image), re-lire quand `IsCurrent` devient faux | **[S23, 2023]** |
| macOS | `CAMetalLayer` en FP16, `wantsExtendedDynamicRangeContent`, espace linéaire étendu | `maximumExtendedDynamicRangeColorComponentValue` (marge actuelle) et `…Potential…` (marge possible) ; re-lire sur changement de paramètres d'écran | **[S22, S23]** |
| macOS : mise à l'échelle des valeurs | l'article de 2023 écrit « 1,0 = 100 nits » ; la doc Apple dit « 1,0 = le blanc SDR maximal, qui n'est pas forcément la luminance de crête » : **suivre la doc Apple, lire la marge** | | **[S22, S23]** |
| macOS : tonalité | par défaut `edrMetadata` est nul : le système ne fait *aucune* adaptation. Apple propose soit la tonalité du compositeur (`CAEDRMetadata`), soit la nôtre ; « la plus rapide dépend du cas » ; pour un jeu, la nôtre | | **[S22]** |
| Linux Wayland | protocole `wp_color_management_v1`, fusionné en février 2025 (wayland-protocols 1.41), repris par Mutter (GNOME 48), SDL et mpv | via le protocole | **[S26]** |
| Rust (wgpu) | `SurfaceConfiguration::color_space` ; `Rgba16Float` pour scRGB/étendu, `Rgb10a2Unorm` pour PQ/HLG ; `Surface::display_hdr_info` (crête, blanc SDR, marge) ; wgpu ne fait **ni** tonalité **ni** mapping de gamut ; `Auto` ne choisit jamais le HDR ; reconfigurer si l'OS bascule | | **[S25]** |

**Pièges notés.**
- UNORM écrase tout dans 0–1 : FP16 partout **[S23]**. L'éditeur et le jeu cuit d'un moteur
  peuvent choisir deux espaces différents, ce qui trompe les tests **[forum, relais de recherche]**.
- Mélanger les échelles (80 contre 100 nits) fausse la luminosité : 1000 nits valent 12,5 en scRGB
  **[S23]**.
- Le blanc de papier (la luminosité du blanc de l'interface et des pages blanches) n'est lisible
  nulle part de façon fiable : **il se règle dans le jeu** **[S23 : « le titre doit le choisir »]**.
  Un exemple Microsoft fait régler la crête et le blanc de papier à l'écran **[recherche : exemple
  « D3D12 HDR sample »]**.
- Un bug rapporté par un développeur : la marge EDR ne se met pas à jour après un réveil sur
  certains écrans tiers sous macOS Tahoe (2025, peut-être corrigé) **[S22, forum, NV]**.

**Ce que le moteur doit faire** **[I]**, d'après ces sources :
1. **Tout le rendu reste en lumière linéaire, en flottant**, quelle que soit la sortie. C'est le
   cas de P3 `[à vérifier dans les designs de rendu]`. Seul le **dernier passage** (tonalité, gamut,
   fonction de transfert, interface) change selon l'écran.
2. Les sorties sont des *profils* lus au démarrage et à chaud : SDR (sRGB), scRGB / EDR linéaire
   (FP16), HDR10 (PQ, BT.2020, 10 bits), HLG si l'écran l'exige. Choisis par la capacité de
   l'écran, pas par la plateforme.
3. La tonalité s'adapte au **pic réel** (marge EDR, luminance maximale de DXGI, métadonnées de
   Wayland). Le blanc de papier est un réglage (règle n°4) avec un écran de calibration. Une valeur
   de référence usuelle (203 nits, recommandation de l'UIT BT.2408) existe **[NV : de mémoire]**.
4. L'interface se compose *après* la tonalité, au blanc de papier : pas de blanc d'interface à 1000
   nits.
5. Un changement d'écran, de mode HDR ou de marge se relit et reconfigure le swap chain sans
   redémarrer (cas wgpu **[S25]**, DXGI `IsCurrent` **[S23]**).
6. Le HDR ne doit **rien coûter** à 120 images par seconde que la bande passante du FP16 : un banc B7
   le mesure.

**Brevets** : non vérifiés pour le HDR (Dolby Vision et HDR10+ ne sont pas sur notre chemin ; Windows n'accepte pas HDR10+ d'après une discussion Microsoft relayée **[NV]**).

---

### 2.7 La mesure de la latence

| Méthode | Ce qu'elle mesure | Matériel | Ouverte ? | Source |
|---|---|---|---|---|
| Marqueurs du moteur | décomposition de la chaîne (entrée, simulation, soumission, présentation) | aucun | oui, à nous | **[spec §6.7]** |
| NVIDIA FrameView / « PC Latency » (PCL) | PCL = échantillonnage de l'entrée + simulation→présentation + présentation→affichage ; « hors entrée et écran » | carte NVIDIA, marqueurs Reflex | non | **[S12]** |
| PresentMon 2.x (Intel) | métriques de latence d'affichage, d'entrée ; « click-to-photon » logiciel ; licence MIT | Windows, ETW | **oui, MIT** | **[S29]** |
| NVIDIA LDAT / Reflex Analyzer | clic → éclair d'écran, photodiode | matériel NVIDIA | non | **[S11]** |
| Intel LMT | « outil de mesure de latence » matériel, que l'équipe de PresentMon dit vouloir ouvrir entièrement (schémas compris) | matériel | **annoncé** | **[S29b, 2024 ; état actuel NV]** |
| Caméra rapide / capteur maison | clic → pixel, de bout en bout | photodiode + microcontrôleur, ou caméra à ≥ 1000 images par seconde | oui, à construire | **[I]** |

**Le « flash » comme point de repère.** NVIDIA dessine un petit rectangle blanc à chaque clic, que
le capteur détecte **[S11]** ; l'app de référence fait de même au clic gauche (spec). **[I]** Nous l'adoptons : un
*indicateur de mesure* pilotable, avec une commande d'injection d'entrée (P2, déjà prévue par le
brief) qui déclenche l'éclair par le même chemin que l'entrée réelle.

**Ce que la recherche sur la perception dit de ce qu'il faut viser.**
- Visée : rendements décroissants sous 40 ms d'après des travaux antérieurs, contestés par Spjut et al. (2021) **[S30b]**. NVIDIA, 8 participants, RTX 2080 Ti, écrans 240 Hz : temps médian 1,348 s à 12 ms contre 1,530 s à 20 ms (p = 0,001) **[S30a]** (petit échantillon, un labo, tâche simplifiée). Liu et Claypool (CS:GO) : la latence locale pèse environ deux fois plus que la latence réseau **[S30e]**.
- **[I]** Ces études justifient de viser les valeurs les plus basses possibles mais ne donnent
  aucun seuil universel ; DEC-130 (« tout gain compte ») reste la règle.

---

### 2.8 L'entrée : sondage à haute fréquence, entrée brute

**Windows.** L'API d'entrée brute (`WM_INPUT`) donne les données de l'appareil sans accélération ;
la lecture **tamponnée** (`GetRawInputBuffer`) est « utile pour les appareils à haute fréquence
comme les souris à 1000 Hz, où plusieurs événements s'accumulent entre deux tours de boucle » ;
`GetMessage` retire d'abord l'événement courant, donc il faut lire celui-ci avec `GetRawInputData`
puis vider le tampon **[S31, mis à jour le 2026-03-18]**. On peut recevoir en arrière-plan avec
`RIDEV_INPUTSINK` **[S31]**.

**Souris à 8000 Hz.** Gain de latence d'environ 0,5 ms par rapport à 1000 Hz dans la plupart des
usages, coût processeur réel (une interruption toutes les 0,125 ms), et le bénéfice porte surtout
sur les jeux qui lisent l'entrée *plusieurs fois par image* **[S32, TechPowerUp, mesures d'un
test de souris]**. Les pourcentages de coût processeur d'autres blogs sont modélisés, pas mesurés
**[S32]**.

**Ce que fait l'app de référence** (spec) : la souris brute n'existe qu'en mode « haute précision » sous
macOS ; sous Windows un fil d'entrée brute existe et est **éteint par défaut** ; les deltas sont
accumulés et consommés **une fois par image** ; un lissage de souris est **actif par défaut**
(LAT-F15) ; clavier et boutons macOS/Linux vieillissent de 0 à 2 images (LAT-F3).

**Ce que le moteur doit faire** **[I]**, par plateforme :

| Plateforme | Chemin | Remarque |
|---|---|---|
| Windows | fil d'entrée dédié, `WM_INPUT` tamponné, horodatage OS ; file sans verrou | coût processeur à mesurer avec une souris 8000 Hz (B6) |
| macOS | deltas matériels par l'interface des manettes/souris (comme la spec le constate pour l'app de référence) | à confirmer dans la doc Apple **[NV]** |
| Linux | `libinput`/`evdev` ou le protocole de pointeur relatif de Wayland | **[NV]** ; à lire avant le design |
| Android | événements de toucher livrés par lots alignés sur l'écran ; demande de livraison sans lot (`requestUnbufferedDispatch`) existe | **[NV]** : le résumé d'outil n'a pas pu confirmer le niveau d'API |
| iOS | prédiction de toucher du système | **[NV]** |
| Consoles | manettes lues par l'API du constructeur | hors de cette étude |
| Web | événements de pointeur, coalescés ; contexte de canevas « désynchronisé » | **[NV]** |

Règles communes : **chaque événement garde l'horodatage de l'OS et son ordre** (EX-3), un appui
plus court qu'une image n'est jamais perdu (EX-14), **aucun lissage par défaut** (EX-12), l'âge
de l'entrée à l'usage est **le même pour toutes les entrées** (EX-11). À 120 pas par seconde, le
conducteur consomme l'entrée au nœud de frontière, ce que `frame.md` prévoit déjà (« lecture au
plus tard, datation par numéro de pas au nœud 1 » §3.13).

---

## 3. Par plateforme

| Plateforme | API graphique et présentation | Rythme et mesure | Latence | Écran | Entrée | État de preuve |
|---|---|---|---|---|---|---|
| **Windows** | D3D12 : flip, objet d'attente, tearing, Independent Flip **[S4, S5]** ; ou Vulkan | stats DXGI, PresentMon **[S5, S29]** ; minuteur à haute résolution **[S33]** | Reflex (NVAPI) **[S11]**, Anti-Lag 2 (SDK AMD) **[S7]**, XeLL **[S15]**, ou pilote de rythme du moteur **[I]** | VRR par tearing **[S6]** ; HDR scRGB/HDR10 **[S23]** | `WM_INPUT` tamponné, fil dédié **[S31]** | écrit, non mesuré ici |
| **Xbox** | D3D12 (GDK) **[NV]** | **[NV]** : doc GDK non lue | **[NV]** | HDR/VRR HDMI **[NV]** | manette | **bloqué : dépôt séparé selon DEC-148 ; rien de public vérifié** |
| **Linux** | Vulkan ; Mesa FIFO + commit-timing **[S27]**; X11 : modes standard | `present_timing` si le pilote l'offre **[S1]**; `presentation-time` **[S27]** | `VK_NV_low_latency2` / `VK_AMD_anti_lag` selon le pilote **[S13, S35]** ; couche ouverte **[S14]** | tearing-control **[S27]** ; HDR par `wp_color_management_v1` **[S26]** | libinput **[NV]** | écrit, vérifié par pilote logiciel en CI (DEC-148) |
| **Android** | Vulkan ; Swappy **[S3]** | `VK_EXT_present_timing` (Android 17) ou `VK_GOOGLE_display_timing` **[S2]** | pilote de rythme du moteur ; pas de SDK de fournisseur connu **[NV]** | taux multiples ; Swappy choisit la fréquence de l'écran la plus proche **[S3]** | toucher non lotissé **[NV]** | écrit, non mesuré |
| **macOS** | Metal : `CAMetalDisplayLink` (14+) **[S20]**, `presentAfterMinimumDuration` **[S19]** | Adaptive-Sync en plein écran **[S19]** ; `GPUStartTime`/`GPUEndTime` du tampon **[S19]** | pilote de rythme du moteur ; aucun SDK de fournisseur | EDR FP16 **[S22]** | deltas matériels **[NV]** | **seul chemin mesurable sur la machine du moment**, avec les réserves de §2.1 (forums) |
| **iOS / iPadOS** | Metal ; lien d'écran | ProMotion variable, plafonné par économie d'énergie, chauffe, accessibilité **[S19]** | idem macOS | EDR **[S22]** | toucher **[NV]** | écrit, non mesuré |
| **PlayStation** | interface du constructeur, sous licence | **[NV]** | **[NV]** | **[NV]** | **[NV]** | **bloqué : rien de public ; dépôt séparé** (DEC-148) |
| **Web** | WebGPU, présentation par le navigateur | `requestAnimationFrame` **[NV]** | heure d'affichage non demandable **[NV]** | HDR : canevas étendu **[NV]** | événements de pointeur **[NV]** | **étude d'export web (vague 5)** |

---

