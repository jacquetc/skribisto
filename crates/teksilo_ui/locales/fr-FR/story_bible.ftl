# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

## La fenêtre d'une entrée de bible narrative : l'étape de configuration ouverte par
## « Entrée de bible narrative… » du vocabulaire ＋ Créer sur une ligne qu'il vient de
## créer. Voir `teksilo_ui::story_bible::modal`.
##
## « Ajouter comme note » n'y mène plus : cette porte range la note aussitôt, sous la
## seule étiquette choisie. Ses propres chaînes sont plus bas, sous « la capture ».

story-bible-modal-configure-title = Configurer la nouvelle entrée
story-bible-modal-name-label = Nom
story-bible-modal-name-placeholder = Un personnage, un lieu, tout ce qui mérite d’être répertorié…
story-bible-modal-no-binders = Ce projet n’a pas encore de classeur où la ranger
story-bible-modal-template-label = Partir d’un modèle (facultatif)
story-bible-modal-template-placeholder = Aucun modèle
story-bible-modal-body-label = Contenu
story-bible-modal-cancel = Annuler
story-bible-modal-create = Créer
story-bible-modal-create-and-open = Créer et ouvrir
story-bible-modal-failed = Impossible de créer l’entrée

## « Ajouter comme note » : la ligne du menu contextuel de l'éditeur. Un sous-menu des
## étiquettes du projet, en trois niveaux, « Sans étiquette » toujours en dernier et
## toujours présent. En choisir une range aussitôt la sélection comme note, sans boîte
## de dialogue : l'étiquette dit où elle va et de quoi elle part.
ctx-add-as-note = Ajouter comme &note…
ctx-add-as-note-all-tags = Toutes les étiquettes…
ctx-add-as-note-untagged = Sans étiquette

## La bible narrative (C2) : une grille de fiches sur chaque dossier de notes,
## groupée par étiquette repérable. Voir `teksilo_ui::tabs::story_bible_place`.
story-bible-grid-label = Bible narrative
story-bible-grid-untagged = Pas encore étiquetée
story-bible-grid-empty-title = Rien n’est répertorié ici pour l’instant
story-bible-grid-empty-hint = Rendez une note repérable, ou ajoutez-en une depuis une sélection, et elle apparaîtra ici.
story-bible-grid-alias-count = { $count ->
    [0] Aucun alias pour l’instant
    [one] { $count } alias
   *[other] { $count } alias
}
# À l’échelle du projet, jamais un chiffre propre à un seul livre : une
# occurrence relevée dans n’importe quel livre du projet compte, quel que
# soit celui actuellement ouvert. Uniquement les scènes : une note d’univers
# qui cite cette entrée ne compte pas comme « une scène ».
# Compte une présence déclarée, pas seulement une occurrence textuelle : une
# scène épinglée à la main, ou déclarée comme son point de vue, compte même
# si le nom de l’entrée n’y est jamais réellement écrit. Le texte dit
# « apparaît », pas « mentionnée » : il ne doit pas prétendre que le nom
# figure dans le texte quand seule une relation a été déclarée.
story-bible-grid-mention-count = { $count ->
    [0] Aucune apparition pour l’instant
    [one] Apparaît dans { $count } scène de l’ensemble du projet
   *[other] Apparaît dans { $count } scènes de l’ensemble du projet
}
story-bible-books-filter-all = Tous les livres
# Une entrée sans étiquette découvrable n'a jamais figuré dans la table du scan :
# rien n'a donc été cherché. Afficher « Aucune apparition » pour elle affirmerait une
# absence jamais mesurée.
story-bible-grid-not-searched = Pas encore analysé : il manque une étiquette de bible narrative

## Le segment « Dans le texte » de l'onglet d'un `Item/Note` (C3) : un flux
## modifiable du texte du manuscrit où cette note a été déclarée présente, un
## livre à la fois. Voir `teksilo_ui::tabs::note_in_prose`.
note-in-prose-pov = Point de vue
note-in-prose-cast = Présence
note-in-prose-pov-and-cast = Point de vue · Présence
note-in-prose-no-books = Ce projet n’a pas encore de livre
# La page ne liste que les scènes où l’auteur a placé l’entrée dans la présence ou le point
# de vue, jamais celles où l’analyse a seulement trouvé son nom : une page vide le dit.
note-in-prose-empty-book = Aucune scène de ce livre ne compte encore cette entrée dans sa présence ou son point de vue.
note-in-prose-empty-viewpoint = Aucune scène de ce livre n’est encore racontée du point de vue de cette entrée.
note-in-prose-scope = Dans le texte ne montre que les scènes que vous avez confirmées. Une scène qui nomme cette entrée reste une suggestion tant que vous ne l’avez pas ajoutée à sa présence, dans Détails ou dans l’Inspecteur.
# Un interrupteur à côté de la barre des livres : ne garder que les scènes que cette entrée raconte.
note-in-prose-viewpoint-only = Scènes de son point de vue seulement
note-in-prose-viewpoint-only-tooltip = N’afficher que les scènes racontées du point de vue de cette entrée, et masquer celles où elle apparaît seulement

# The capture flow: one click from a selection to a filed note.
story-bible-capture-toast = « { $name } » ajouté à la bible narrative
story-bible-capture-open = Ouvrir
story-bible-capture-undo = Annuler
story-bible-capture-where-title = Où ranger ces notes ?
story-bible-capture-where-prompt = Choisissez le dossier où classer les nouvelles notes.
story-bible-capture-where-confirm = Classer ici
story-bible-capture-where-needs-folder = Choisissez un dossier dans lequel ranger ces notes.
story-bible-capture-where-tag = Question posée une seule fois. Les notes étiquetées « { $tag } » iront désormais ici, et vous pourrez le changer dans Paramètres, Œuvre, Étiquettes.
story-bible-capture-where-untagged = Question posée une seule fois. Les notes sans étiquette iront désormais ici, et vous pourrez le changer dans Paramètres, Œuvre, Étiquettes.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Entrée de bible narrative
binder-row-story-bible-entry-with-label = Entrée de bible narrative, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Insérer un nom…
shortcut-name-story-bible-insert-name = Insérer un nom de la bible narrative
name-picker-title = Insérer un nom
name-picker-field = Nom à insérer
name-picker-placeholder = Tapez une partie du nom
name-picker-alias-of = Autre nom de { $entry }
name-picker-in-italics = Écrit en italique
name-picker-alias-of-in-italics = Autre nom de { $entry }, écrit en italique
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } sur { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } sur { $total }
name-picker-no-match = Aucun nom ne correspond à cette recherche.
name-picker-empty = Votre bible narrative ne contient encore aucun nom. Sélectionnez un nom dans votre texte et choisissez Ajouter comme note, ou ajoutez une Entrée de bible narrative dans le classeur.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Suggestion : { $name }. Appuyez sur Tab pour l’accepter.
