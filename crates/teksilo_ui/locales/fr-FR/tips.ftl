# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

# Tips: one short sentence shown in the status bar when a project opens, and
# on request from Help > Show a tip.
#
# For translators:
#
# - One sentence, read at a glance in a bar one line high. Keep it as short as
#   your language allows. It is cut with an ellipsis when it does not fit.
# - `{ settings-page-focus }` and the like are the names of pages and controls,
#   taken from the messages that label them. Keep every such reference exactly
#   as written, braces included, so the tip always shows the name your own
#   translation gives that page. Move it wherever your grammar needs it.
# - `{ $keys }` and the other `$` values are keyboard shortcuts, filled in by
#   the application as the writer has them set. Keep them too.
# - A menu name written out in a sentence (Work, Help, Close others) must be
#   spelled exactly as your translation of that menu row spells it, without its
#   `&`.
# - No dash used as punctuation.

## The tip itself, in the status bar

# What a screen reader is told when a tip appears. { $tip } is the sentence.
tips-announcement = Astuce : { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Lire cette astuce en entier
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Me montrer
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Astuce suivante
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Masquer cette astuce

## Settings and the Help menu

settings-show-tips = Afficher une astuce au démarrage
settings-show-tips-tip = Une courte astuce apparaît dans la barre d’état à l’ouverture d’un projet, puis s’en va au bout d’une minute. Aide ▸ Afficher une astuce en montre une à tout moment, même si cette option est désactivée.
menu-help-tip = Afficher une &astuce
shortcut-name-help-tip = Afficher une astuce

## The tips

tip-work-settings = Les réglages propres à cette œuvre se trouvent dans { settings-title }, dans la section qui porte son titre.
tip-command-palette = Appuyez sur { $keys } et tapez une partie du nom d’une commande pour la lancer sans passer par les menus.
tip-autosave-off = L’enregistrement automatique reste désactivé tant que vous ne l’activez pas dans { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Une note devient une entrée de la bible narrative quand vous lui donnez une étiquette dont l’option « { settings-tags-discoverable } » est activée.
tip-go-to = Appuyez sur { $keys }, tapez quelques lettres puis Entrée pour aller à n’importe quel élément.
tip-backup-folder = Les copies de secours vont dans le dossier de Skribisto ; ajoutez-en un sur un autre disque dans { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Le panneau { scratchpad-title } ({ $keys }) garde des notes privées pour chaque élément, jamais exportées ni comptées.
tip-convert-to = Faites un clic droit sur une scène et choisissez Convertir en pour changer sa nature sans perdre son texte.
tip-versions = Le panneau { versions-title } ({ $keys }) remet un texte dans un état antérieur avec « { versions-restore-button } ».
tip-fade = { $keys } estompe le texte autour de la phrase que vous écrivez.
tip-add-as-note = Sélectionnez un nom dans votre texte, faites un clic droit et choisissez Ajouter comme note… pour le ranger dans votre bible narrative.
tip-next-scene = Pendant que vous écrivez, { $next } ouvre la scène suivante et { $previous } la précédente.
tip-tips-off = Les astuces comme celle-ci se désactivent dans { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Œuvre ▸ Créer une copie de secours fait tout de suite une copie de votre projet.
tip-open-beside = Faites un clic droit sur un élément du { binder } et choisissez Ouvrir sur le côté pour le lire à côté de votre texte.
tip-scene-break = Appuyez sur { $scene } pour marquer un saut de scène, ou sur { $major } pour un saut de scène majeur.
tip-tabs-kept = « { settings-tab-limit } », dans { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, fixe le nombre d’onglets qui restent ouverts.
tip-names-italics = Activez « { settings-tags-write-in-italics } » pour une étiquette, et les noms de ses entrées passent en italique à mesure que vous les tapez.
tip-deleted-back = Une scène supprimée définitivement peut revenir : ouvrez { timeline-title } ({ $keys }) et choisissez « { versions-recreate-button } ».
tip-comment = Sélectionnez des mots et appuyez sur { $keys } pour commenter dans la marge.
tip-picture-external = Faites un clic droit sur une image et choisissez Ouvrir dans une autre application : ce que vous y enregistrez revient dans votre texte.
tip-unnumber = Pour laisser un prologue hors de la numérotation des chapitres, faites un clic droit dessus et choisissez Ne pas numéroter ce chapitre.
tip-text-replacements = Avec { settings-page-text-replacements }, vos abréviations se développent pendant la saisie ; Retour arrière juste après annule le remplacement.
tip-keymap = Chaque raccourci peut être modifié dans { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Faites un clic droit dans votre texte et choisissez « { name-picker-menu-row } » pour prendre un nom dans votre bible narrative.
tip-distribute = Cliquez sur « { goal-distribute-action } » sur un livre ou un chapitre pour répartir son objectif de mots entre les éléments qu’il contient.
tip-typewriter = « { settings-typewriter } » maintient votre ligne à la même hauteur ; « { settings-typewriter-position } », dans { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, la déplace.
tip-pin-tab = Épinglez un onglet avec { $keys } : Fermer les autres et Fermer tout le laissent alors ouvert.
tip-bell = Un message parti trop vite est conservé sous la cloche de la barre d’état.
tip-always-forward = « { games-forward-name } » désactive Retour arrière, Suppr, Couper et Annuler pendant votre premier jet ; lancez-le depuis { games-title }.
tip-import-here = Faites un clic droit sur un élément du { binder } et choisissez Importer ici… pour faire entrer des fichiers Word, Markdown ou texte.
tip-suggest-names = Activez « { settings-suggest-names } » dans { settings-title }, puis appuyez sur Tab pour terminer un nom.
tip-search-settings = « { settings-search } » trouve une option par son nom et vous mène à sa page.
tip-no-break-space = Appuyez sur { $keys } pour une espace insécable, qui garde deux mots ensemble sur la même ligne.
tip-target = Donnez un { inspector-goal } à une scène ou à un chapitre dans l’{ inspector }, et la barre d’état affiche votre progression.
tip-picture-drop = Déposez un fichier image sur votre texte, ou collez-en un, pour l’y placer.
tip-new-window = Appuyez sur { $keys } pour afficher le même projet dans une seconde fenêtre et voir deux chapitres côte à côte.
tip-export-comments = Les exports Word et LibreOffice incluent vos commentaires, sauf si vous désactivez « { settings-styles-field-comments } » dans le style d’export.
tip-other-names = Ajoutez des surnoms sous « { note-details-aliases } » dans une entrée de la bible narrative, et Skribisto les repère aussi dans vos scènes.
tip-highlight-caret = « { settings-highlight-scope } », dans { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, met en valeur la phrase ou le paragraphe que vous écrivez.
tip-multi-select = Sélectionnez plusieurs éléments dans le { binder }, puis faites un clic droit pour les étiqueter, les dupliquer ou les mettre à la corbeille ensemble.
tip-replace = { $keys } ouvre la recherche dans le projet avec « { search-replace-label } » déjà affiché ; « { search-replace-all } » s’annule en une seule fois.
tip-user-name = Renseignez « { settings-field-user-name } » dans { settings-title } ▸ { settings-page-user } pour que vos commentaires soient signés.
tip-statuses = Renommez, réordonnez ou ajoutez vos étapes d’écriture dans les réglages de cette œuvre, à la page { settings-page-statuses }.
tip-footnote = Appuyez sur { $keys } pour placer une note de bas de page au curseur.
tip-distraction-free-gear = En mode sans distraction, l’engrenage en bas change la police, la taille du texte et le thème sans en sortir.
tip-french-spacing = Vous écrivez en français ? Activez « { settings-punctuation-spacing } » dans { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Une scène peut avoir sa propre langue de correction : réglez « { inspector-dict-language } » dans l’{ inspector }.
tip-save-as-template = Écrivez une fiche de personnage une fois, puis choisissez Enregistrer comme modèle… dans le menu Document pour la réutiliser.
tip-parts-only = Dans { full-book }, choisissez « { stream-show-parts-only } » ou « { stream-show-down-to-chapters } » pour lire votre livre comme un plan.
tip-read-as-exported = Activez « { stream-read-as-exported } » dans { full-book } pour voir le livre tel que votre lecteur le recevra.
tip-corkboard-drop = Sur le tableau de liège, déposez une carte sur celle d’un chapitre pour la ranger dans ce chapitre.
tip-book-stands = Œuvre ▸ { status-completion-open } montre combien de scènes sont terminées.
tip-resource-drag = Faites glisser une ressource du panneau { resources-title } sur un élément du { binder } pour l’y joindre aussi.
tip-text-scale = « { settings-field-text-scale } », dans { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, agrandit tout le texte de l’application.
tip-theme-duplicate = Utilisez « { settings-themes-duplicate } » sur un thème dans { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } pour créer le vôtre.
tip-show-a-tip = Aide ▸ Afficher une astuce montre une autre astuce à tout moment.
tip-trash = Les éléments supprimés attendent dans la { trash-title } ({ $keys }) jusqu’à ce que vous la vidiez.
tip-panels = { $keys } affiche ou masque les panneaux du côté du { binder } ; Affichage ▸ Panneaux liste chaque panneau avec son raccourci.
tip-import-read-only = Importer un projet Scrivener ou Manuskript ne fait que le lire ; votre original reste tel qu’il était.
tip-move-tab-window = Faites un clic droit sur un onglet et choisissez Déplacer dans une nouvelle fenêtre pour le mettre sur un autre écran.
tip-point-of-view = Utilisez « { pov-add } » dans l’{ inspector } pour dire par les yeux de qui une scène est racontée.
tip-line-break = { $keys } commence une nouvelle ligne dans le même paragraphe, ce qui convient aux poèmes, aux chansons et aux lettres.
tip-binder-move = Dans le { binder }, { $up } et { $down } déplacent l’élément sélectionné sans la souris.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Une astuce dans la barre d’état
