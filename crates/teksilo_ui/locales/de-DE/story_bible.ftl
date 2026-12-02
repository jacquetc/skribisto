# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Neuen Eintrag einrichten
story-bible-modal-name-label = Name
story-bible-modal-name-placeholder = Eine Figur, ein Ort oder etwas anderes zum Festhalten…
story-bible-modal-no-binders = Dieses Projekt hat noch keine Projektmappen zum Ablegen
story-bible-modal-template-label = Mit einer Vorlage beginnen (optional)
story-bible-modal-template-placeholder = Keine Vorlage
story-bible-modal-body-label = Text
story-bible-modal-cancel = Abbrechen
story-bible-modal-create = Erstellen
story-bible-modal-create-and-open = Erstellen und öffnen
story-bible-modal-failed = Eintrag konnte nicht erstellt werden
ctx-add-as-note = Als &Notiz hinzufügen…
ctx-add-as-note-all-tags = Alle Schlagwörter…
ctx-add-as-note-untagged = Ohne Schlagwort
story-bible-grid-label = Geschichtenbibel
story-bible-grid-untagged = Noch ohne Schlagwort
story-bible-grid-empty-title = Hier ist noch nichts abgelegt
story-bible-grid-empty-hint = Versehen Sie eine Notiz mit einem Schlagwort, um sie im Text zu finden, oder erstellen Sie eine aus einer Auswahl. Sie erscheint dann hier.
story-bible-grid-alias-count = { $count ->
    [0] Noch keine Alternativnamen
    [one] { $count } Alternativname
   *[other] { $count } Alternativnamen
}
story-bible-grid-mention-count = { $count ->
    [0] Noch keine Auftritte
    [one] Kommt in { $count } Szene im gesamten Projekt vor
   *[other] Kommt in { $count } Szenen im gesamten Projekt vor
}
story-bible-books-filter-all = Alle Bücher
story-bible-grid-not-searched = Noch nicht gesucht: Benötigt ein Schlagwort für die Geschichtenbibel
note-in-prose-pov = Erzählperspektive
note-in-prose-cast = Beteiligte
note-in-prose-pov-and-cast = Erzählperspektive · Beteiligte
note-in-prose-no-books = Dieses Projekt hat noch kein Buch
note-in-prose-empty-book = Noch keine Szene in diesem Buch führt diesen Eintrag bei den Beteiligten oder als Erzählperspektive.
note-in-prose-empty-viewpoint = Noch keine Szene in diesem Buch wird aus der Perspektive dieses Eintrags erzählt.
note-in-prose-scope = „Im Text“ zeigt nur die Szenen, die Sie bestätigt haben. Eine Szene, die diesen Eintrag nennt, bleibt ein Vorschlag, bis Sie den Eintrag zu ihren Beteiligten hinzufügen, unter „Details“ oder im Inspektor.
note-in-prose-viewpoint-only = Nur Szenen aus seiner Perspektive
note-in-prose-viewpoint-only-tooltip = Nur die Szenen zeigen, die aus der Perspektive dieses Eintrags erzählt werden, und die ausblenden, in denen er nur vorkommt
story-bible-capture-toast = „{ $name }“ zur Geschichtenbibel hinzugefügt
story-bible-capture-open = Öffnen
story-bible-capture-undo = Rückgängig
story-bible-capture-where-title = Wohin gehören diese Notizen?
story-bible-capture-where-prompt = Wählen Sie den Ordner für neue Notizen.
story-bible-capture-where-confirm = Hier ablegen
story-bible-capture-where-needs-folder = Wählen Sie einen Ordner, der diese Notizen aufnehmen soll.
story-bible-capture-where-tag = Einmalige Frage. Notizen mit dem Schlagwort „{ $tag }“ werden künftig hier abgelegt. Unter Einstellungen ▸ Projekt ▸ Schlagwörter können Sie dies später ändern.
story-bible-capture-where-untagged = Einmalige Frage. Notizen ohne Schlagwort werden künftig hier abgelegt. Unter Einstellungen ▸ Projekt ▸ Schlagwörter können Sie dies später ändern.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Eintrag in der Geschichtenbibel
binder-row-story-bible-entry-with-label = Eintrag in der Geschichtenbibel, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Namen einfügen…
shortcut-name-story-bible-insert-name = Namen aus der Geschichtenbibel einfügen
name-picker-title = Namen einfügen
name-picker-field = Einzufügender Name
name-picker-placeholder = Teil eines Namens eingeben
name-picker-alias-of = Alternativname von { $entry }
name-picker-in-italics = Kursiv geschrieben
name-picker-alias-of-in-italics = Alternativname von { $entry }, kursiv geschrieben
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } von { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } von { $total }
name-picker-no-match = Kein Name entspricht dieser Suche.
name-picker-empty = Ihre Geschichtenbibel enthält noch keine Namen. Markieren Sie einen Namen im Text und wählen Sie Als Notiz hinzufügen, oder legen Sie in der Projektmappe einen Eintrag in die Geschichtenbibel an.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Vorschlag: { $name }. Drücken Sie Tab, um ihn zu übernehmen.
