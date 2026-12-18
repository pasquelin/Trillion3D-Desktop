# scene — amendement 9
Index : [scene.md](001-scene-sommaire-et-validation.md) · [amendements](../../P1/006-monde/README.md)

**Amendement 9 (2026-11-23, validé par DEC-233)** : ce que la relecture des corrections de conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un champ inconnu n'est rendu par le texte du fichier que si sa valeur est écrite sur place (ni table ouverte par un en-tête, ni table faite de clés pointées) ; sinon, texte canonique | §3.4 |
| 2 | « un pas a pu changer le texte » se juge par bloc : une étape de bloc ne marque que son bloc ; seule une étape d'objet marque tout l'objet | §3.4, §3.5 |
| 3 | le contrôle de nom d'un champ mis de côté rattrapé (amendement 8 point 4) ignore la table qu'on retire et le champ qui part sous un autre nom (`rename` vers un champ existant), et se refait après chaque opération qui crée ou renomme un champ de la racine (`rename`, `slot`, `set_value`, `copy`) : deux champs ne partagent jamais un nom après le pas | §3.5 |
| 4 | le signal d'un objet en ligne gardé (amendement 8 point 5) couvre ses commentaires depuis la fin de l'objet précédent (ou l'ouverture de la liste) jusqu'au début du suivant (ou la fin de la liste) ; le message dit d'écrire l'objet en bloc `[[object]]` pour les garder | §3.4 |

