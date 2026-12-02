# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = Az új bejegyzés beállítása
story-bible-modal-name-label = Név
story-bible-modal-name-placeholder = Egy szereplő, egy helyszín, bármi, amit érdemes nyilvántartani…
story-bible-modal-no-binders = Ebben a projektben még nincs iratrendező, amelybe el lehetne helyezni
story-bible-modal-template-label = Kezdés sablonból (nem kötelező)
story-bible-modal-template-placeholder = Sablon nélkül
story-bible-modal-body-label = Tartalom
story-bible-modal-cancel = Mégse
story-bible-modal-create = Létrehozás
story-bible-modal-create-and-open = Létrehozás és megnyitás
story-bible-modal-failed = Nem sikerült létrehozni a bejegyzést
ctx-add-as-note = Hozzáadás &jegyzetként…
ctx-add-as-note-all-tags = Minden címke…
ctx-add-as-note-untagged = Címke nélkül
story-bible-grid-label = Történetbiblia
story-bible-grid-untagged = Még nincs címkézve
story-bible-grid-empty-title = Itt még nincs semmi nyilvántartva
story-bible-grid-empty-hint = Lássa el egy jegyzetét prózában keresett címkével, vagy adjon hozzá egyet egy kijelölésből, és itt megjelenik.
story-bible-grid-alias-count = { $count ->
    [0] Még nincs álneve
    [one] { $count } álnév
   *[other] { $count } álnév
}
story-bible-grid-mention-count = { $count ->
    [0] Még nem szerepel sehol
    [one] { $count } jelenetben szerepel a teljes projektben
   *[other] { $count } jelenetben szerepel a teljes projektben
}
story-bible-books-filter-all = Minden könyv
story-bible-grid-not-searched = Még nincs keresve: történetbiblia-címke szükséges
note-in-prose-pov = Nézőpont
note-in-prose-cast = Szereplők
note-in-prose-pov-and-cast = Nézőpont · Szereplők
note-in-prose-no-books = Ebben a projektben még nincs Könyv
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = Ebben a Könyvben ez a bejegyzés még egyetlen jelenetnek sem szereplője vagy nézőpontja.
note-in-prose-empty-viewpoint = Ebben a Könyvben még egyetlen jelenet sem e bejegyzés nézőpontjából szól.
note-in-prose-scope = Itt csak az Ön által megerősített jelenetek látszanak. Az a jelenet, amely megnevezi ezt a bejegyzést, javaslat marad, amíg fel nem veszi a bejegyzést a szereplői közé a Részletek nézetben vagy a Tulajdonságok panelen.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = Csak a nézőpontjából írt jelenetek
note-in-prose-viewpoint-only-tooltip = Csak azokat a jeleneteket mutatja, amelyek e bejegyzés nézőpontjából szólnak, és elrejti azokat, amelyekben csak megjelenik
story-bible-capture-toast = „{ $name }” hozzáadva a történetbibliához
story-bible-capture-open = Megnyitás
story-bible-capture-undo = Visszavonás
story-bible-capture-where-title = Hová kerüljenek ezek a jegyzetek?
story-bible-capture-where-prompt = Válassza ki a mappát, amelybe az új jegyzetek kerüljenek.
story-bible-capture-where-confirm = Elhelyezés itt
story-bible-capture-where-needs-folder = Válasszon egy mappát, amelybe ezek a jegyzetek kerülnek.
story-bible-capture-where-tag = Csak egyszer kérdezzük. A „{ $tag }” címkéjű jegyzetek mostantól ide kerülnek; ezt később a Beállítások ▸ Projekt ▸ Címkék oldalon módosíthatja.
story-bible-capture-where-untagged = Csak egyszer kérdezzük. A címke nélküli jegyzetek mostantól ide kerülnek; ezt később a Beállítások ▸ Projekt ▸ Címkék oldalon módosíthatja.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = Történetbiblia-bejegyzés
binder-row-story-bible-entry-with-label = Történetbiblia-bejegyzés, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = Név beszúrása…
shortcut-name-story-bible-insert-name = Név beszúrása a történetbibliából
name-picker-title = Név beszúrása
name-picker-field = Beszúrandó név
name-picker-placeholder = Írja be a név egy részét
name-picker-alias-of = { $entry } másik neve
name-picker-in-italics = Dőlt betűvel írva
name-picker-alias-of-in-italics = { $entry } másik neve, dőlt betűvel írva
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $position } / { $total }
name-picker-row-detail = { $name }, { $detail }, { $position } / { $total }
name-picker-no-match = Egyetlen név sem felel meg a keresésnek.
name-picker-empty = A történetbibliájában még nincsenek nevek. Jelöljön ki egy nevet a szövegben, és válassza a Hozzáadás jegyzetként parancsot, vagy adjon hozzá egy Történetbiblia-bejegyzést az iratrendezőben.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = Javaslat: { $name }. Az elfogadáshoz nyomja meg a Tab billentyűt.
