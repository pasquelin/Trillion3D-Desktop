# Étude — l'audio d'un moteur : état de l'art et recommandations (DEC-150, vague 3) — partie 3/4
Index : [etude-audio.md](002-etudes-etude-audio.md)

### 2.15 Le son pour le cinéma (P6e) et la production

Un rendu **hors temps réel** produit le son bloc par bloc, sans périphérique, plus ou moins vite que le temps réel, calé sur l'horloge image par image (DEC-181), avec export multipiste et code temporel.
Le **code temporel linéaire (LTC)** est un signal audio de 80 bits par image `[source : etude-usages-hors-jeu.md §4.4, lu]` : il se lit et se génère comme une piste. AES67 et SMPTE ST 2110-30
portent l'audio sur IP, synchronisés par PTP `[même source ; normes non relues]`. Export : WAV ou BWF multipiste ; IAMF comme conteneur immersif ouvert ; Atmos (ADM) sous licence
`[source : AOMedia ; Dolby non lu]`.

**Recommandation `[inférence]`.**

1. Le graphe n'a **aucune dépendance au périphérique** : entrée = source de blocs, sortie = récepteur (carte, fichier, réseau).
2. Le nombre d'échantillons par image n'est pas toujours entier : à 24000/1001 et 48 kHz il vaut exactement 2002 ; à 30000/1001 il vaut 1601,6, d'où une suite (1602, 1601, 1602, 1601, 1602 :
   8008 pour 5 images) qui évite toute dérive sur 24 h (calcul de ma part).
3. Le mixeur est **déterministe bit à bit** pour une même entrée, aléa semé par le pas ; la propagation y emploie plus de rayons.
4. Export multipiste par bus, métadonnées, LTC en piste.

---

