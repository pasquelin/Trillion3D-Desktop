# Audit : comment AI Desktop Studio (ADS) télécharge et fait tourner des modèles d'IA, et ce qu'on peut en reprendre dans Trillion3D Desktop

Lecture seule. Rien n'a été modifié, téléchargé ou lancé. Le dossier `secret` d'ADS n'a pas été ouvert ; aucun secret, clé ou jeton n'a été croisé dans les fichiers lus.

Chemins : `ADS:` désigne la racine du dépôt d'AI Desktop Studio, l'application du mainteneur ; `T3DD:` celle de ce dépôt.

**Décisions prises depuis (DEC-135, questionnaire du 2026-11-18).** Le mainteneur a tranché autrement sur un point : les licences des poids sont l'affaire de la personne qui télécharge, l'éditeur n'en livre aucun et son catalogue montre honnêtement licence, source et provenance. La « règle de licence stricte » recommandée ci-dessous ne s'applique donc pas aux poids. Le reste (chantier P8c à part, algorithme d'abord pour le squelette, banc de préparation pour l'exécution) suit les recommandations. Make-It-Animatable, « refusé » ou « écarté » ci-dessous, entre au catalogue à la demande du mainteneur, avec sa provenance affichée ; ses fichiers pickle passent par un lecteur restreint (DEC-135).
Marques : [lu] = lu dans un fichier ; [mesuré par ADS] = chiffre écrit par ADS dans ses rapports, pas refait ici ; [non vérifié] = de ma connaissance, à vérifier dans le design.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-en-trois-phrases.md](006-etudes-etude-modeles-ia-en-trois-phrases.md) | 240 | En trois phrases … 13. Poids des modèles : licences d'ADS et verdict pour nous |
| [02-14-les-risques.md](007-etudes-etude-modeles-ia-les-risques.md) | 52 | 14. Les risques … Références rapides (fichiers lus) |
