# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Agordi la novan eron
story-bible-modal-name-label = Nomo
story-bible-modal-name-placeholder = Rolulo, loko aŭ io alia registrinda…
story-bible-modal-no-binders = Ĉi tiu projekto ankoraŭ ne havas kolektujon por enhavi ĝin
story-bible-modal-template-label = Komenci per ŝablono (nedeviga)
story-bible-modal-template-placeholder = Sen ŝablono
story-bible-modal-body-label = Teksto
story-bible-modal-cancel = Nuligi
story-bible-modal-create = Krei
story-bible-modal-create-and-open = Krei kaj malfermi
story-bible-modal-failed = Ne eblis krei la eron
ctx-add-as-note = Aldoni kiel &noton…
ctx-add-as-note-all-tags = Ĉiuj etikedoj…
ctx-add-as-note-untagged = Sen etikedo
story-bible-grid-label = Rakonta gvidilo
story-bible-grid-untagged = Ankoraŭ sen etikedo
story-bible-grid-empty-title = Ankoraŭ nenio registrita ĉi tie
story-bible-grid-empty-hint = Etikedu noton por trovi ĝin en la teksto, aŭ aldonu noton el elekto, kaj ĝi aperos ĉi tie.
story-bible-grid-alias-count = { $count ->
    [0] Ankoraŭ neniuj aliaj nomoj
    [one] { $count } alia nomo
   *[other] { $count } aliaj nomoj
}
story-bible-grid-mention-count = { $count ->
    [0] Ankoraŭ neniuj aperoj
    [one] Aperas en { $count } sceno en la tuta projekto
   *[other] Aperas en { $count } scenoj en la tuta projekto
}
story-bible-books-filter-all = Ĉiuj libroj
story-bible-grid-not-searched = Ankoraŭ ne serĉita: bezonas etikedon de rakonta gvidilo
note-in-prose-pov = Vidpunkto
note-in-prose-cast = Rolularo
note-in-prose-pov-and-cast = Vidpunkto · Rolularo
note-in-prose-no-books = Ĉi tiu projekto ankoraŭ ne havas Libron
note-in-prose-empty-book = Ankoraŭ neniu sceno en ĉi tiu Libro havas ĉi tiun eron en sia rolularo aŭ kiel vidpunkton.
note-in-prose-empty-viewpoint = Ankoraŭ neniu sceno en ĉi tiu Libro estas rakontata laŭ la vidpunkto de ĉi tiu ero.
note-in-prose-scope = «En la teksto» montras nur la scenojn, kiujn vi konfirmis. Sceno, kiu nomas ĉi tiun eron, restas propono, ĝis vi aldonos la eron al ĝia rolularo, en «Detaloj» aŭ en la Inspektilo.
note-in-prose-viewpoint-only = Nur scenoj laŭ ĝia vidpunkto
note-in-prose-viewpoint-only-tooltip = Montri nur la scenojn rakontatajn laŭ la vidpunkto de ĉi tiu ero, kaj kaŝi tiujn, en kiuj ĝi nur aperas
story-bible-capture-toast = «{ $name }» aldonita al la rakonta gvidilo
story-bible-capture-open = Malfermi
story-bible-capture-undo = Malfari
story-bible-capture-where-title = Kie konservi ĉi tiujn notojn?
story-bible-capture-where-prompt = Elektu la dosierujon por novaj notoj.
story-bible-capture-where-confirm = Konservi ĉi tie
story-bible-capture-where-needs-folder = Elektu dosierujon por enhavi ĉi tiujn notojn.
story-bible-capture-where-tag = Demandita unufoje. Notoj kun la etikedo «{ $tag }» ekde nun estos konservataj ĉi tie. Vi povas ŝanĝi tion en Agordoj ▸ Verko ▸ Etikedoj.
story-bible-capture-where-untagged = Demandita unufoje. Notoj sen etikedo ekde nun estos konservataj ĉi tie. Vi povas ŝanĝi tion en Agordoj ▸ Verko ▸ Etikedoj.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Ero de la rakonta gvidilo
binder-row-story-bible-entry-with-label = Ero de la rakonta gvidilo, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Enmeti nomon…
shortcut-name-story-bible-insert-name = Enmeti nomon el la rakonta gvidilo
name-picker-title = Enmeti nomon
name-picker-field = Enmetota nomo
name-picker-placeholder = Tajpu parton de nomo
name-picker-alias-of = Alia nomo de { $entry }
name-picker-in-italics = Skribata kursive
name-picker-alias-of-in-italics = Alia nomo de { $entry }, skribata kursive
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } el { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } el { $total }
name-picker-no-match = Neniu nomo kongruas kun la serĉo.
name-picker-empty = Via rakonta gvidilo ankoraŭ havas neniujn nomojn. Elektu nomon en via teksto kaj elektu Aldoni kiel noton, aŭ aldonu Eron de la rakonta gvidilo en la kolektujo.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Propono: { $name }. Premu Tab por akcepti.
