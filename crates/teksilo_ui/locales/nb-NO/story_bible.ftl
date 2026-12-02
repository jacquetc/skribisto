# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Sett opp den nye oppføringen
story-bible-modal-name-label = Navn
story-bible-modal-name-placeholder = En person, et sted, alt som fortjener en plass i arkivet…
story-bible-modal-no-binders = Dette prosjektet har ingen permer å arkivere den i ennå
story-bible-modal-template-label = Start fra en mal (valgfritt)
story-bible-modal-template-placeholder = Ingen mal
story-bible-modal-body-label = Innhold
story-bible-modal-cancel = Avbryt
story-bible-modal-create = Opprett
story-bible-modal-create-and-open = Opprett og åpne
story-bible-modal-failed = Kunne ikke opprette oppføringen

ctx-add-as-note = Legg til som &notat…
ctx-add-as-note-all-tags = Alle stikkord…
ctx-add-as-note-untagged = Uten stikkord

story-bible-grid-label = Historiebibel
story-bible-grid-untagged = Ikke merket med stikkord ennå
story-bible-grid-empty-title = Ingenting arkivert her ennå
story-bible-grid-empty-hint = Gi et notat et stikkord som finner det i teksten, eller legg til et fra et utvalg, så dukker det opp her.
story-bible-grid-alias-count = { $count ->
    [0] Ingen alternative navn ennå
    [one] { $count } alternativt navn
   *[other] { $count } alternative navn
}
story-bible-grid-mention-count = { $count ->
    [0] Ingen forekomster ennå
    [one] Forekommer i { $count } scene i hele prosjektet
   *[other] Forekommer i { $count } scener i hele prosjektet
}
story-bible-books-filter-all = Alle bøker
story-bible-grid-not-searched = Ikke søkt etter ennå: trenger et historiebibel-stikkord

note-in-prose-pov = Synsvinkel
note-in-prose-cast = Persongalleri
note-in-prose-pov-and-cast = Synsvinkel · Persongalleri
note-in-prose-no-books = Dette prosjektet har ingen bok ennå
note-in-prose-empty-book = Ingen scene i denne boken har denne oppføringen i persongalleriet eller som synsvinkel ennå.
note-in-prose-empty-viewpoint = Ingen scene i denne boken er fortalt fra denne oppføringens synsvinkel ennå.
note-in-prose-scope = «I teksten» viser bare scenene du har bekreftet. En scene som nevner denne oppføringen, forblir et forslag til du legger oppføringen til i persongalleriet for scenen, under «Detaljer» eller i inspektøren.
note-in-prose-viewpoint-only = Bare scener fra dens synsvinkel
note-in-prose-viewpoint-only-tooltip = Vis bare scenene som fortelles fra denne oppføringens synsvinkel, og skjul dem der den bare forekommer

story-bible-capture-toast = «{ $name }» er lagt til i historiebibelen
story-bible-capture-open = Åpne
story-bible-capture-undo = Angre
story-bible-capture-where-title = Hvor skal disse notatene ligge?
story-bible-capture-where-prompt = Velg mappen nye notater skal arkiveres i.
story-bible-capture-where-confirm = Arkiver her
story-bible-capture-where-needs-folder = Velg en mappe disse notatene skal ligge i.
story-bible-capture-where-tag = Du blir spurt én gang. Notater med stikkordet «{ $tag }» havner her fra nå av, og du kan endre det senere under Innstillinger, Prosjekt, Stikkord.
story-bible-capture-where-untagged = Du blir spurt én gang. Notater uten stikkord havner her fra nå av, og du kan endre det senere under Innstillinger, Prosjekt, Stikkord.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Oppføring i historiebibelen
binder-row-story-bible-entry-with-label = Oppføring i historiebibelen, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Sett inn et navn…
shortcut-name-story-bible-insert-name = Sett inn et navn fra historiebibelen
name-picker-title = Sett inn et navn
name-picker-field = Navn som skal settes inn
name-picker-placeholder = Skriv en del av et navn
name-picker-alias-of = Annet navn for { $entry }
name-picker-in-italics = Skrives i kursiv
name-picker-alias-of-in-italics = Annet navn for { $entry }, skrives i kursiv
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } av { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } av { $total }
name-picker-no-match = Ingen navn samsvarer med søket.
name-picker-empty = Historiebibelen din har ingen navn ennå. Merk et navn i teksten og velg Legg til som notat, eller legg til en Oppføring i historiebibelen i permen.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Forslag: { $name }. Trykk Tab for å bruke det.
