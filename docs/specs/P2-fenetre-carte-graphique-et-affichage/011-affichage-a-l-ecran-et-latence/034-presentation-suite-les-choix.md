# presentation — 13.4 Questions pour le mainteneur … 13.5 Questions pour le lecteur de specs (partie 2/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

    **Les choix.**
    (e) **Recommandé** : décider au début du travail propre à Linux. *Pourquoi* : si la version suivante
    de la bibliothèque est publiée d'ici là, le choix (c) n'est plus une attente : un éditeur complet
    et net sous Linux, sans code délicat, au prix du passage à cette version (il touche tout le moteur
    et vous sera demandé à ce moment-là) ; sinon, vous choisirez entre (a), (b) et (c) avec ce qui sera su alors.
    *En attendant* : rien n'est écrit pour Linux ; le réglage provisoire du moteur garde le système
    récent, ce qui revient à (c) ; **ce n'est pas un choix fait pour vous**, seulement le plus prudent
    tant que rien n'est écrit.
    (a) Sous Linux, l'**éditeur** passe par l'ancien système d'affichage, où tout
    marche comme sous Windows ; **un jeu** garde le système récent. *Ce que cela change pour vous* :
    un éditeur complet sous Linux tout de suite ; mais sur un écran réglé à une échelle comme 125 %
    ou 150 %, l'éditeur paraîtra flou (le bureau agrandit son image), ce qui contredit, pour
    l'éditeur sous Linux seulement, notre promesse de ne jamais arrondir l'échelle ; deux écrans
    d'échelles différentes seront moins bien suivis ; et si une machine n'a pas l'ancien système, on
    retombe sur (c).
    (b) Écrire nous-mêmes le morceau qui parle au système récent pour ces fenêtres, en partageant la
    connexion de la bibliothèque de fenêtres. *Ce que cela change* : un éditeur net partout, mais du
    code délicat de plus (une petite part non vérifiée par le compilateur, dans une pièce à part), des
    listes sans tout le comportement du système, et **cela revient en partie sur votre réponse du
    29 novembre** (garder la bibliothèque de fenêtres plutôt qu'écrire nos propres couches de
    fenêtres).
    (c) Attendre que la bibliothèque de fenêtres sache le faire dans une version publiée ; d'ici là,
    sous ce système, les listes déroulantes ne s'ouvrent pas et l'éditeur le dit. *Ce que cela change* :
    rien à écrire, mais un éditeur incomplet sous Linux jusqu'à cette version, dont la date de sortie
    n'est pas connue (sa préversion existe déjà) ; y passer change la bibliothèque pour tout le moteur,
    ce qui vous sera demandé.

17. **(amendement [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md), repris après sa conformité ; ouverte ; elle remplace aussi la question 2 du
    design de l'interface.) Peut-on télécharger les bibliothèques dont ces fenêtres et l'interface
    ont besoin ?**

    **Tranchée le 2026-11-30 (DEC-276 (4)) : oui, lot par lot** ; chaque bibliothèque est contrôlée
    (sa licence et celle de ce qu'elle tire) et **redemandée au mainteneur avant son téléchargement,
    avec son nom, sa source et sa taille** : c'est le critère de départ de chaque lot qui en tire une
    (14.12). Le texte de la question est gardé tel qu'il a été posé.

    **Ce que cela change pour vous.** Ce qui se télécharge sur votre machine, et donc ce que l'éditeur
    sait faire tôt (menus, alertes et notifications du système, placement, traductions, lecteurs
    d'écran).

    **Ce dont il s'agit.** Des bibliothèques libres, toutes prises sur le dépôt public des
    bibliothèques de Rust (crates.io). **Leurs licences sont lues sur leur fiche** : MIT ou Apache,
    et la licence d'Unicode pour les pluriels, toutes de celles que vous admettez déjà (une seule,
    `self_cell`, laisse le choix entre une licence admise et une autre : c'est l'admise qui est
    prise) ; **celles de ce qu'elles tirent à leur tour ne sont pas encore vues** :
    l'outil des licences les contrôle avant que rien n'entre, et s'arrête s'il en trouve une que vous
    n'admettez pas. Les tailles sont celles du téléchargement de chaque bibliothèque seule :
    - déjà sur la machine : `muda` 0.21.2 (les menus, 141 Ko), `rfd` 0.18.0 (les alertes et les
      boîtes « ouvrir / enregistrer », 64 Ko), `x11rb` 0.13.2 (l'ancien système d'affichage de
      Linux, 220 Ko environ), et `parley` 0.13.0 (le texte : former les lettres et couper les
      lignes), déjà employé par l'aperçu, qui **entre maintenant dans le moteur** ;
    - à télécharger, pour le Mac : `objc2-user-notifications` 0.3.2 (les notifications, 12 Ko) ;
      pour Windows et le Mac : `drag` 2.1.1 (glisser un fichier de l'éditeur vers le bureau, 50 Ko),
      `arboard` 3.7.0 (le presse-papiers, 55 Ko) ; pour Windows : `windows-registry` 0.100.0
      (l'inscription pour les notifications, 14 Ko) et peut-être `winsafe` 0.0.29 (des lectures de
      Windows sans code délicat ; taille non relevée) ; pour Linux : `zbus` 6.5.0 (parler au bureau,
      550 Ko) et `ashpd` 0.14.3 (les boîtes de fichiers et notifications du bureau, 136 Ko), et
      `accesskit_unix` 0.24.1 (les lecteurs d'écran sous Linux ; taille non relevée) ;
      pour l'interface, sur tous les systèmes : `taffy` 0.16.1 (placer les éléments à l'écran),
      `accesskit` 0.25.2 et `accesskit_winit` 0.34.2 (ce que lisent les lecteurs d'écran, et son
      lien avec chaque fenêtre ; ce dernier tire une petite pièce par système, dont
      `accesskit_unix` ci-dessus), `fluent-bundle` 0.16 et ce qui l'accompagne (`fluent-syntax`,
      `unic-langid`, `intl-memoizer`, `self_cell` : les traductions de l'interface), `icu_plurals`
      série 2 (les pluriels dans les traductions) ; tailles non relevées ;
      peut-être `muda` 0.22.0 (143 Ko) à la place de 0.21.2 ;
    - **ce qu'elles tirent** (`zbus` et `ashpd` surtout) : taille inconnue aujourd'hui, peut-être
      plusieurs mégaoctets ; elle vous sera dite au départ du premier lot qui les prend.

    **Les choix.**
    (a) **Recommandé** : oui, au départ de chaque lot qui en a besoin, chacune contrôlée avant
    d'entrer, la taille de ce qu'elle tire dite à ce moment. *Ce que cela change pour vous* : les
    fenêtres du système sur les trois systèmes, et une interface qui place ses éléments, se traduit
    et se lit par les lecteurs d'écran.
    (b) Seulement ce qui sert au Mac pour l'instant (`objc2-user-notifications`, `drag`, `arboard`,
    et pour l'interface `taffy`, `accesskit`, `accesskit_winit`, `fluent-bundle` et ce qui
    l'accompagne, `icu_plurals`), ce qui ne sert qu'à Windows ou à Linux plus tard. *Ce que cela
    change* : moins de téléchargement aujourd'hui ; Windows et Linux attendent.
    (c) Rien pour l'instant. *Ce que cela change* : seuls les menus, les alertes et les boîtes de
    fichiers du Mac, et le texte, déjà sur la machine, sont possibles ; l'interface ne peut ni placer
    ses éléments par le moteur, ni se traduire, ni être lue par un lecteur d'écran.

18. **(amendement [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md), repris après sa conformité ; ouverte.) Ces fenêtres du système passent-elles
    devant le reste, comme la première fenêtre ?**

    **Tranchée le 2026-11-30 (DEC-276 (6)) : (b)**, les lots des fenêtres du système dans le moteur
    partent après le premier chantier, devant le reste du deuxième ; DEC-266 et DEC-251 ne bougent pas.

    **Ce que cela change pour vous.** Quand l'aperçu de l'éditeur gagne ses vraies fenêtres (listes,
    menu du clic droit, alertes, notifications du système), et ce que cela retarde.

    **Pourquoi la question.** Aujourd'hui, seuls les travaux qui mènent à la première fenêtre
    passent avant la fin du premier chantier. Ceux de cet amendement (l'en-tête à nous, les listes
    dans de vraies fenêtres, le menu du clic droit du système, les alertes, les notifications)
    attendraient la fin du premier chantier, comme le reste de ce design.

    **Les choix.**
    (a) Ils passent juste après la première fenêtre. *Revient sur deux de vos décisions* : « ne rien
    lancer de neuf tant que ce qui est commencé n'est pas fini » (30 novembre), et « attendre la fin
    du premier chantier pour les pièces propres à Windows et au Mac » (29 novembre). *Ce que cela
    change pour vous* : l'aperçu de l'éditeur gagne ses vraies fenêtres plus tôt ; en échange, ces
    travaux prennent des places d'agents (environ douze lots, chacun avec ses relectures) que le
    reste du premier chantier attend : sa fin recule, de plusieurs jours de travail des agents au
    moins.
    (b) **Recommandé** : ils attendent la fin du premier chantier, dans l'ordre normal, et partent
    tout de suite après, devant le reste du deuxième chantier. *Ce que cela change* : rien ne bouge
    dans vos décisions ; l'aperçu garde ses manques (listes dessinées, pas de menu du clic droit du
    système) jusque-là.

19. **(amendement [`014-les-surfaces-du-systeme-dec-275`](amendements/014-les-surfaces-du-systeme-dec-275.md), ajoutée à la reprise, reprise à la passe courte du 30 novembre ; ouverte ; Linux
    seulement.) Sous Linux, emprunte-t-on la bibliothèque d'interface du bureau pour avoir les vrais
    menus, alertes, bulles et boutons de fenêtre du système ?**

    **Reportée (DEC-276) : posée au mainteneur au départ du premier lot qu'elle touche,
    `fenetre-en-tete` (avec la question 12) ; rien de la part Linux de ce lot ne se code avant sa
    réponse ; la part macOS n'en dépend pas.**

    **Ce que cela change pour vous.** L'aspect des menus du clic droit, des alertes, des bulles d'aide
    et des trois boutons de fenêtre de l'éditeur sous Linux : celui de l'éditeur web, ou celui du
    bureau GNOME.

    **Cette réponse peut attendre.** Rien n'est écrit pour cette question avant le travail propre à
    Linux ; la machine d'aujourd'hui est un Mac et ne peut rien en montrer. Vous pouvez répondre au
    début de ce travail (choix c).

    **Pourquoi la question.** Sous Linux, les menus du clic droit, les alertes, les bulles et les
    boutons de fenêtre « du système » ne sont pas fournis par le système lui-même, mais par la
    bibliothèque d'interface du bureau (celle de GNOME, la plus répandue). Notre bibliothèque de
    fenêtres ne la fait pas tourner. Sans elle, nous montrons les nôtres : menus, alertes et bulles
    chacun dans une petite fenêtre à part (jamais dessinés dans la fenêtre de l'éditeur), boutons de
    fenêtre dessinés dans notre en-tête.

    **Les choix.**
    (a) **Recommandé** : garder les nôtres sous Linux. *Ce que cela change pour vous* : rien à
    ajouter ; sous Linux, menus, alertes, bulles et boutons de fenêtre ont l'apparence de l'éditeur web
    (les boutons à l'ordre et à la place que règle le bureau), pas celle du bureau. *Pourquoi nous le
    recommandons* : le choix (b) demande une bibliothèque sous une licence que vous n'admettez pas pour
    nos bibliothèques ; nous vous le demandons parce que votre règle veut ce que le système offre.
    (b) Emprunter la bibliothèque du bureau de GNOME pour ces seules surfaces. *Ce que cela change* :
    les vrais menus, alertes, bulles et boutons de fenêtre de GNOME ; mais cette bibliothèque est sous
    une licence que vous n'admettez pas pour nos bibliothèques (la même famille que la bibliothèque
    `libudev`, que vous avez admise le 29 novembre **seulement comme bibliothèque fournie par le
    système**) ; elle pèse lourd ; il faut la faire tourner à côté de notre bibliothèque de fenêtres, ce
    qui complique le programme ; et sur KDE, l'apparence serait celle de GNOME.
    (c) Décider au début du travail propre à Linux. *En attendant* : rien n'est écrit pour Linux. *Ce
    que cela change* : rien aujourd'hui.

