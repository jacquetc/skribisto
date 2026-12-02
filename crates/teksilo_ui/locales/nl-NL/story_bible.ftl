# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Het nieuwe item instellen
story-bible-modal-name-label = Naam
story-bible-modal-name-placeholder = Een personage, een plaats, alles wat het bewaren waard is…
story-bible-modal-no-binders = Dit project heeft nog geen ordner om het in te bewaren
story-bible-modal-template-label = Beginnen met een sjabloon (optioneel)
story-bible-modal-template-placeholder = Geen sjabloon
story-bible-modal-body-label = Hoofdtekst
story-bible-modal-cancel = Annuleren
story-bible-modal-create = Aanmaken
story-bible-modal-create-and-open = Aanmaken en openen
story-bible-modal-failed = Kan het item niet aanmaken

ctx-add-as-note = Toevoegen als &notitie…
ctx-add-as-note-all-tags = Alle tags…
ctx-add-as-note-untagged = Zonder tag

story-bible-grid-label = Verhaalbijbel
story-bible-grid-untagged = Nog niet getagd
story-bible-grid-empty-title = Hier is nog niets bewaard
story-bible-grid-empty-hint = Tag een notitie om haar in het proza te laten zoeken, of voeg er een toe vanuit een selectie, en ze verschijnt hier.
story-bible-grid-alias-count = { $count ->
    [0] Nog geen aliassen
    [one] { $count } alias
   *[other] { $count } aliassen
}
story-bible-grid-mention-count = { $count ->
        [0] Komt nog nergens voor
        [one] Komt voor in { $count } scène in het hele project
       *[other] Komt voor in { $count } scènes in het hele project
    }
story-bible-books-filter-all = Alle boeken
story-bible-grid-not-searched = Nog niet gezocht: vereist een tag voor de verhaalbijbel

note-in-prose-pov = Vertelperspectief
note-in-prose-cast = Rolbezetting
note-in-prose-pov-and-cast = Vertelperspectief · Rolbezetting
note-in-prose-no-books = Dit project heeft nog geen boek
note-in-prose-empty-book = Nog geen scène in dit boek heeft dit item in de rolbezetting of als vertelperspectief.
note-in-prose-empty-viewpoint = Nog geen scène in dit boek wordt verteld vanuit het perspectief van dit item.
note-in-prose-scope = In proza toont alleen de scènes die u hebt bevestigd. Een scène die dit item noemt, blijft een suggestie tot u het item aan de rolbezetting ervan toevoegt, in Details of in de Inspector.
note-in-prose-viewpoint-only = Alleen scènes vanuit zijn perspectief
note-in-prose-viewpoint-only-tooltip = Alleen de scènes tonen die vanuit het perspectief van dit item worden verteld, en de scènes verbergen waarin het alleen voorkomt

story-bible-capture-toast = “{ $name }” toegevoegd aan de verhaalbijbel
story-bible-capture-open = Openen
story-bible-capture-undo = Ongedaan maken
story-bible-capture-where-title = Waar komen deze notities terecht?
story-bible-capture-where-prompt = Kies de map waarin nieuwe notities worden opgeborgen.
story-bible-capture-where-confirm = Hier opbergen
story-bible-capture-where-needs-folder = Kies een map waarin deze notities terechtkomen.
story-bible-capture-where-tag = Dit wordt één keer gevraagd. Notities met de tag “{ $tag }” komen voortaan hier terecht; u kunt dat later wijzigen in Instellingen, Project, Tags.
story-bible-capture-where-untagged = Dit wordt één keer gevraagd. Notities zonder tag komen voortaan hier terecht; u kunt dat later wijzigen in Instellingen, Project, Tags.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Item in verhaalbijbel
binder-row-story-bible-entry-with-label = Item in verhaalbijbel, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Naam invoegen…
shortcut-name-story-bible-insert-name = Naam uit de verhaalbijbel invoegen
name-picker-title = Naam invoegen
name-picker-field = In te voegen naam
name-picker-placeholder = Typ een deel van een naam
name-picker-alias-of = Andere naam van { $entry }
name-picker-in-italics = Cursief geschreven
name-picker-alias-of-in-italics = Andere naam van { $entry }, cursief geschreven
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } van { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } van { $total }
name-picker-no-match = Geen enkele naam komt overeen met die zoekopdracht.
name-picker-empty = Je verhaalbijbel heeft nog geen namen. Selecteer een naam in je tekst en kies Toevoegen als notitie, of voeg een Item in verhaalbijbel toe in de ordner.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Voorstel: { $name }. Druk op Tab om het over te nemen.
