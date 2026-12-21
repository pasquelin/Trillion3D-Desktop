# Étude — l'audio d'un moteur : mise à jour du 2026-12-18 — partie 7/7
Index : [etude-audio.md](002-etudes-etude-audio.md)

Cette partie résume les parties 5 (`007-…`) et 6 (`008-…`). Elle donne les techniques qui battent Unreal, les bancs ajoutés, ce qui n'est pas vérifié et les questions pour le mainteneur.

## 24. Les techniques qui battent Unreal

Chaque ligne dit : le défaut d'Unreal (lu dans son source, `001`, ou dans sa documentation), la technique, le gain attendu, la source. Les gains sont des **hypothèses à mesurer** (bancs du §25). Aucun gain n'est une mesure de notre moteur.

| # | Axe | Défaut d'Unreal | Technique | Gain attendu | Source | Marque |
|---|-----|-----------------|-----------|--------------|--------|--------|
| T1 | Réalisme : propagation | Un rayon booléen toutes les 0,1 s, sur le fil du jeu, éteint par défaut (`001` AUD-F13) | Rayons groupés sur la scène de rayons partagée (CPU, puis GPU de fond), résultat versionné et interpolé ; zones et portails déduits de la géométrie ; curseurs de réalisme | Occlusion, transmission et diffraction continues, sans étiquette par objet ; obstruction « presque gratuite » avec les rayons du rendu | Ubisoft 2021 ; Massive 2024 ; GDC 2025 (§12.1) | source + inférence |
| T2 | Réalisme : réverbération | Une seule réverbération par appareil (`001` AUD-F27, CL-18) | FDN par source et par écouteur, coefficients tirés de rayons ou de sondes cuites ; filtres d'atténuation différentiables (38 % des opérations) ; queue longue de convolution sur GPU de fond | Écran partagé juste ; plus de voix avec réverbération ; réponses de 20 s | DAFx 2025 ; arXiv 2509.04390 (§13) | source + inférence |
| T3 | Réalisme : spatial | Panoramique par défaut, HRTF en greffon (§12.1) | HRTF directe + ambisonique d'ordre 1 à 3 avec rendu MagLS, intégrés ; profil moyen, choix de profil, import SOFA | Localisation en hauteur sans greffon ; externalisation modélisée > 0,9 dès l'ordre 3 | Engel 2022 (§17) | source (modèles perceptifs, pas d'écoute) |
| T4 | Aucun craquement : sortie | Écrêtage dur ; marge de −6 dB sur chaque source (`001` AUD-F25) | Limiteur à anticipation (max-filtre garanti sans écrêtage) à crête vraie ×4 (BS.1770-5) sur le total ; sonie intégrée | Zéro dépassement inter-échantillons ; plein niveau avec peu de voix | BS.1770-5 ; DAFx 2002 (§19) | source |
| T5 | Aucun craquement : hauteur | Interpolation linéaire sans filtre (`001` AUD-F24) ; Doppler sans borne | Rééchantillonneur sinc asynchrone (voix) et FFT synchrone (chargement) ; Doppler par ligne à retard variable, retard interpolé entre deux mises à jour, fondu pour les sauts | Repliement de −137 à −233 dB selon le moteur mesuré, contre −20 dB pour un rééchantillonneur de défauts ; pas de saut d'octave | Rapport tiers 2026-07-27 ; Acta Acustica 2024 (§18) | source (matériel : un PC Windows) |
| T6 | Plus de voix | 32 voix réelles ; décodage à chaque lecture ; virtualisation des boucles seulement (`001`) | Audibilité estimée hors du rappel (niveau RMS puis masquage), descripteurs précalculés, regroupement en sources de substitution, PCM prédécodé pour les sons courts, tout son virtualisable | Plus de dix fois plus de sources qu'un matériel grand public (publication de 2004) ; coût du décodage Vorbis environ 4 fois celui du PCM | Tsingos 2004 ; FMOD (§16) | source + inférence |
| T7 | Latence basse | Au moins 43 ms de calcul à écoute, plus 21 ms d'attente de commande (`001` AUD-F1) | Rendu dans le rappel ; bloc de 128 (2,67 ms) ; commandes datées ; convolution longue sur GPU de fond sans latence ajoutée ; fils auxiliaires dans le groupe de travail du périphérique (Apple) | Convolution de 20 s tenue au bloc de 128 ; boucle de 12,26 ms mesurée par des tiers avec ce bloc (convertisseurs compris) | arXiv 2509.04390 ; Apple (§13.2, §21) | source + inférence |
| T8 | Codec et export | Cinq formats dont deux sous licence propre (`001` AUD-F21) ; rendu hors temps réel en 16 bits | Opus seul (décodeur Rust) ; export 24 bits flottant multipiste, IAMF en module éteint | Aucune licence fermée ; précision cinéma | opus-codec.org ; AOM (§20, §22) | source + inférence |

**Lecture honnête de T1 et T2.** Aucun article de 2024-2026 ne remplace les rayons par un réseau neuronal pour la propagation en temps réel dans une salle complète (§12.2). Les gains de T1 et T2 viennent de techniques éprouvées, regroupées dans un seul moteur.

---

## 25. Bancs ajoutés (suite de B-AUD-1 à B-AUD-16)

Chaque banc publie sa machine, sa commande et son commit. **Aucun chiffre n'est donné ici.** Les bancs B-AUD-13 à 16 sont en partie 5 (§12.5).

| Banc | Question | Mesure |
|------|----------|--------|
| **B-AUD-17** `prep-audio-reechantillonnage` | Rééchantillonneur de voix : sinc cubique contre linéaire, repliement et coût | Repliement et THD+N en dB (tons à 997 Hz, 18 kHz, 23 kHz) ; ns par échantillon ; par plateforme |
| **B-AUD-18** `prep-audio-limiteur` | Limiteur à anticipation : dépassement inter-échantillons et distorsion | Crête vraie ×4 et ×8 ; THD ; retard ajouté ; mesure de sonie contre une mesure de référence BS.1770-5 |
| **B-AUD-19** `prep-audio-voix-pcm` | Coût par voix selon le format (PCM, Opus), avec et sans SIMD | Fraction du bloc par voix ; nombre de voix à 50 % du bloc de 128 |
| **B-AUD-20** `prep-audio-groupe-de-travail` | Fil auxiliaire temps réel dans le groupe de travail Apple : coupures sous charge | Sous-alimentations par heure, avec et sans l'appartenance au groupe |
| **B-AUD-21** `prep-audio-culling` | Estimateur d'audibilité : niveau RMS contre masquage | Écoute ABX en aveugle sur scènes de foule ; coût de l'estimateur |

---

## 26. Ce qui n'est pas vérifié

**Pages refusées ou non lues.**

- Page ACM de « Reciprocal Latent Fields » (403) : lu par arXiv à la place. L'année exacte de SIGGRAPH est non relevée.
- Google Patents (503) pour US 9,510,125 : lu par le texte de l'USPTO. US 12,328,569 non ouvert. Brevets Dolby de HRTF personnalisée non lus.
- Documentation Wwise : lu par les pages publiques et le blog ; le texte de la documentation complète n'est pas lu. L'en-tête du SDK lu est de 2017.
- Page « Native Soundfield Ambisonics Rendering » d'Unreal 5.7 : titre seulement.
- Licence de brevets de l'AOM (aomedia.org/license) : non lue.
- Norme ADM/BW64 : non lue.

**Chiffres de fabricants ou d'auteurs, non reproduits.**

- Les chiffres de coût de FMOD viennent d'un banc de 2009 (Windows 7).
- Les chiffres de RLF viennent de PyTorch sur CPU Xeon, un fil, pour un seul paramètre par appel ; aucune implémentation Rust ou SIMD n'existe à ma connaissance.
- Le rapport de comparaison des rééchantillonneurs est tiers, sur un seul PC Windows, avec des filtres et des latences différents selon le moteur ; il ne donne pas un classement.
- Les mesures de convolution GPU viennent d'une station Linux dont la carte graphique n'est pas relevée.
- Les résultats MagLS et BiMagLS sont ceux de modèles perceptifs, non de tests d'écoute.
- Le seuil N = 64 du limiteur de Hämäläinen est un avis de l'auteur sans test d'écoute.

**Points non établis.**

- Licence de SONICOM : recherche ou MIT, texte à lire. Licences de ARI, CIPIC, IRCAM, Aachen, 3D3A, Meta SS2 : non lues.
- Qualité et absence d'allocation de `fft-convolver`, `sofar`, `hrtf`, `ebur128`, `opus-decoder`.
- Version actuelle 5.1.1 de `rubato` : fonctionnalités non relues.
- Conformité de `ebur128` à BS.1770-5 : non lue.
- Existence de crates sûres pour les groupes de travail d'Apple : non établie.
- Brevet associé au regroupement de sources de Tsingos : non cherché.
- Brevet US 7,391,875 : revendications non lues.
- Licence réelle de Steam Audio (« license agreement » de la page de téléchargement contre Apache-2.0 de GitHub).
- Aucun article 2024-2026 de culling perceptuel de milliers de voix trouvé : absence de preuve, non preuve d'absence.
- Aucune mesure d'un mélangeur SIMD de milliers de voix publiée (déjà noté en `004` §2.6).
- Les recherches de ce tour : environ 40 requêtes web sur 90 prévues. Non couverts : audio Android (Spatializer, MMAP) ; consoles ; audio sur IP ; annulation d'écho ; GPU Audio Inc ; synthèse modale récente ; musique interactive (voir 367 pour l'horloge de séquence).

---

## 27. Questions pour le mainteneur

Aucune de ces questions n'est tranchée par une décision (DEC-185, 186, 187, 297, 332 relues).

**Q — Les paramètres acoustiques cuits règlent-ils les coefficients d'un réseau à retard (FDN) au lieu de pondérer des filtres fixes ? ; A (recommandé) : oui — évite la revendication 1 de US 9,510,125 (somme pondérée de filtres canoniques) et la revendication 18 (cuisson par champ de pression simulé), coût : un FDN par groupe de sources ou par écouteur, source : texte des revendications, USPTO, lu le 2026-12-18 ; B : bus de réverbération partagé avec envois pondérés, après avis écrit du conseil (DEC-172) — plus simple, risque de brevet.**

**Q — Chaque effet de propagation a-t-il un curseur de réalisme par catégorie de son, avec un défaut physique ? ; A (recommandé) : oui — Massive a dû adoucir sa simulation, « trop lourde » à écouter ; un curseur évite de retoucher la physique, source : Massive Entertainment, 2024-04-04 ; B : physique pure, sans curseur — plus simple, moins de contrôle pour le jeu.**

**Q — Le lancer de rayons audio utilise-t-il la scène de rayons du rendu sur carte graphique quand le matériel l'offre, avec un repli CPU groupé ? ; A (recommandé) : oui, les deux chemins écrits (DEC-142) — obstruction « presque gratuite », même scène que le rendu, source : Ubisoft 2021, Digital Foundry 2023 ; risque : concurrence avec le rendu, à mesurer (B-AUD-13) ; B : CPU groupé seul en v1, GPU plus tard — moins de risque de concurrence, coût CPU plus haut.**

**Q — L'export du rendu hors temps réel offre-t-il IAMF (format ouvert de l'AOM), en module éteint, en plus du WAV ou BW64 multipiste ? ; A (recommandé) : oui, encodeur écrit d'après la spécification, sans reprendre le code de l'AOM (licence BSD-3-Clause-Clear, absente de `deny.toml`) — format immersif ouvert, Wwise 2025.1 a un enregistreur ADM expérimental, source : AOM 2024-10 et 2026-08, Audiokinetic 2025-11 ; B : WAV et BW64 seulement en v1 — moins de travail.**

---

## 28. Ce que les designs doivent prévoir en plus (complète `004` §4)

| Design | À prévoir `[inférence]` |
|--------|-------------------------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` | classes de coût de voix (complète, légère, virtuelle) ; descripteurs de sonie par échantillon au cook (1 à 4 Kio par seconde) ; limiteur à anticipation sur le bus final avec retard déclaré ; rééchantillonneur sinc par catégorie ; Doppler par ligne à retard variable avec retard interpolé |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | fils auxiliaires temps réel de l'audio : groupe de travail Apple, dossier d'`unsafe` (DEC-083) ; sinon aucun fil de ce type |
| `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` (027) | matériau acoustique lié au matériau physique ; requêtes de rayons groupés en rafales pour l'audio |
| cuiseur (018, P4) | cuisson de sondes à partir de rayons, jamais de champ de pression simulé ; paramètres par bande ; FDN-compatibles |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | curseurs de réalisme par catégorie, qualité du rééchantillonneur, anticipation du limiteur, cible de sonie par plateforme |
| carte `03-techniques-de-pointe/03-physique.md` | T-AUD-8 à amender (FDN à coefficients, non filtres fixes) ; T-AUD-5 : noter Opus 1.6 ; T-AUD-6 : noter MagLS ; sur demande seulement |
