# La palette de commandes

La « Palette de commandes » retrouve n'importe quelle commande de Skraft par son nom : un outil,
une vue, un panneau, ou une commande qui n'a pas de bouton dans le ruban. Quand on ne sait plus
où se trouve une commande, on la tape.

## L'ouvrir

- ⌘K sur Mac, Ctrl+K ailleurs ;
- ou cliquer le champ « Commande » de la barre de titre, en haut à droite.

![La palette ouverte : les commandes rangées par menu, leurs raccourcis à droite](../images/fr/palette-01-open.png)

Elle liste les commandes rangées par menu : « Fichier », « Édition », « Vue », « Outils »,
« Solides ». Le titre du menu en cours reste en haut quand on fait défiler la liste. À droite de
chaque commande, son raccourci clavier quand elle en a un ; en laissant le pointeur dessus, une
bulle dit ce que fait l'outil ou le réglage. Les commandes sont celles de l'espace de travail
affiché.

Une commande grisée ne peut pas agir à cet instant ; la ligne sous son nom dit pourquoi :
« Couper », par exemple, demande une sélection.

## Chercher

Taper quelques lettres de son nom : la liste ne garde que les commandes dont le nom contient
tous les mots tapés, dans n'importe quel ordre. Les accents et les majuscules ne comptent pas :
`panneau` trouve « Panneau Infos sur l'entité », « Panneau Navigateur » et les autres panneaux.

La croix, au bout du champ, efface ce qui est tapé et ramène toute la liste.

!["panneau" tapé : les commandes qui montrent ou masquent les panneaux](../images/fr/palette-02-search.png)

Les commandes trouvées qui ne peuvent pas agir viennent en dernier, sous « Indisponibles pour
l'instant ».

!["tout" tapé : « Tout sélectionner » est possible, « Tout afficher » non, car rien n'est masqué](../images/fr/palette-03-unavailable.png)

On peut aussi taper un raccourci pour retrouver sa commande : `e`, `⇧⌘Z`, ou `maj+cmd+z` (les
touches dans n'importe quel ordre, par leur nom ou leur symbole). Les commandes qui ont ce
raccourci viennent en tête, sous « Raccourci », puis celles dont le nom contient ce qui est tapé.

Les espaces de travail y figurent aussi, dans « Vue » : « Modélisation », « Liste des pièces »
et « Mise en plan » y mènent le document affiché, comme le menu à gauche du ruban.

## Lancer

- ↑ et ↓ choisissent une ligne, en sautant les commandes grisées ; Entrée lance la commande
  choisie ; la première est choisie d'avance, Entrée seule lance donc la meilleure trouvaille ;
- ou cliquer la ligne ;
- Échap, un clic à côté ou ⌘K (Ctrl+K) à nouveau ferme la palette sans rien lancer.

## Les raccourcis

Le raccourci affiché à droite d'une commande se change dans les [« Préférences »](preferences.md#raccourcis), onglet
« Raccourcis » : cliquer la commande, puis taper le nouveau raccourci. Sa recherche trouve,
comme la palette, une commande par son nom ou par son raccourci ; les espaces de travail n'ont
pas de raccourci d'avance, on peut leur en donner un : il s'affiche alors à droite de
l'espace dans son menu, à gauche du ruban.
