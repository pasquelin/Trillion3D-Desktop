# workspace — amendement 27
Index : [workspace.md](001-workspace-sommaire-et-validation.md) · [amendements](../../P1/008-modules-et-build/README.md)

### Amendement 27 (2026-11-29, validé par DEC-233)

Ce que le premier tour de la relecture complète de `levee-tooling` fait dire à ce design (trois zones : aucun défaut grave, trois moyens dans les bancs, six faibles). Lot : `levee-tooling`.

1. **Un réglage de banc a ses deux bornes, les mêmes partout** : `dev.bench.clock_step_changes` gagne une borne haute déclarée, avec sa raison (la mémoire réservée d'avance et le temps de la lecture) ; `dev.bench.noise_iqr_permille` a la même borne haute dans le banc et dans l'outil. Une valeur hors bornes est refusée au départ du banc (statut 2), par son nom, avant l'attente d'une machine au repos et avant la compilation. Le test qui compare les bornes des deux côtés couvre ces deux réglages.
2. **Une mesure des compléments de `prep-memoire` admet les deux réglages neufs** : ni le facteur du bruit ni le nombre de lectures de l'horloge ne touchent au contrôle d'une machine au repos ; ils entrent dans la liste des réglages libres, et le test qui gardait ce refus à tort est corrigé.
3. **Un résultat ne publie que ce que le banc a employé** : `prep-frame-attente` et `prep-reglages-lecture` prennent le réglage commun comme défaut de leur propre nombre de lectures, si leur défaut ne change pas ; sinon ils gardent le leur et la doc les nomme. La sonde de `prep-ordonnanceur` garde son propre compte. La doc du réglage, le manuel et `bench/shared/README.md` disent quels bancs le lisent.
4. **La règle `web-expectation-unguarded` voit aussi les groupes** : une attente posée sur un groupe de lints qui contient l'un des lints du web est refusée comme l'attente du lint lui-même ; la liste des groupes est à part de celle que la commande passe au compilateur ; un cas au corpus.
5. **Une seule source dans `xtask`** : dire une ligne de suivi ; lancer une étape, lire sa sortie, arrêter puis attendre Cargo sur une erreur ; rattacher un fichier au membre le plus profond : chacune est une fonction commune. Le défaut d'un réglage de machine se lit d'une fonction publique de `bench/shared`, pas d'une copie.
6. **Le manuel et le code se suivent** : dans le test qui compare le manuel au code, la ligne de famille `dev.bench.*` ne couvre que les réglages qui sont aussi un argument d'une série ; les autres ont leur ligne, et la retirer fait échouer le test (répond au point 4 de l'amendement 24). Le manuel écrit les lignes de `dev.build_settings.check` comme le code les écrit. Un essai qui s'arrête net à une borne est dit comme tel, pas comme un échec de compilation.
7. **Les cibles mobiles sont rejouées avant la fusion** : un avertissement fait maintenant échouer `dev.target.check` ; l'étape `mobile-targets` est rejouée pour les cibles installées sur la machine, et son résultat est au rapport.
8. Retouches : les commentaires devenus faux (le nombre de caractères du nom d'un en-tête, devenu un réglage ; les variables qu'une série laisse de côté) et les points de style des trois rapports.

