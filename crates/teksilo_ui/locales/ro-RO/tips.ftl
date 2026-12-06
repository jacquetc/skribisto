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
tips-announcement = Sfat: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Citește acest sfat în întregime
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Arată-mi
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Sfatul următor
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Ascunde acest sfat

## Settings and the Help menu

settings-show-tips = Afișează un sfat la pornire
settings-show-tips-tip = La deschiderea unui proiect, un sfat scurt apare în bara de stare și dispare după un minut. Ajutor ▸ Afișează un sfat arată unul oricând, chiar și cu această opțiune dezactivată.
menu-help-tip = A&fișează un sfat
shortcut-name-help-tip = Afișează un sfat

## The tips

tip-work-settings = Setările care aparțin doar acestui proiect se află în { settings-title }, în secțiunea care îi poartă titlul.
tip-command-palette = Apăsați { $keys } și tastați o parte din numele unei comenzi pentru a o rula fără meniuri.
tip-autosave-off = Salvarea automată este oprită până când o porniți în { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = O notă devine o intrare din biblia poveștii când îi dați o etichetă care are activată opțiunea { settings-tags-discoverable }.
tip-go-to = Apăsați { $keys }, tastați câteva litere și apăsați Enter pentru a sări la orice element.
tip-backup-folder = Copiile de siguranță ajung în folderul propriu al Skribisto; adăugați unul pe alt disc în { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Panoul { scratchpad-title } ({ $keys }) păstrează notițe private pentru fiecare element, niciodată exportate sau numărate.
tip-convert-to = Faceți clic dreapta pe o scenă și alegeți Convertește în pentru a-i schimba tipul fără a-i pierde textul.
tip-versions = Panoul { versions-title } ({ $keys }) readuce o stare mai veche a unui text cu { versions-restore-button }.
tip-fade = { $keys } estompează textul din jurul propoziției pe care o scrieți.
tip-add-as-note = Selectați un nume în text, faceți clic dreapta și alegeți Adaugă ca notă… pentru a-l trece în biblia poveștii.
tip-next-scene = În timp ce scrieți, { $next } deschide scena următoare, iar { $previous } pe cea anterioară.
tip-tips-off = Sfaturile ca acesta pot fi oprite în { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Proiect ▸ Fă o copie de siguranță acum face imediat o copie de siguranță a proiectului.
tip-open-beside = Faceți clic dreapta pe un element din panoul { binder } și alegeți Deschide în lateral pentru a-l citi alături de text.
tip-scene-break = Apăsați { $scene } pentru a marca un separator de scenă sau { $major } pentru unul major.
tip-tabs-kept = Opțiunea { settings-tab-limit }, din { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, stabilește câte file rămân deschise.
tip-names-italics = Activați { settings-tags-write-in-italics } pentru o etichetă, iar numele intrărilor ei devin cursive pe măsură ce le tastați.
tip-deleted-back = O scenă ștearsă definitiv poate reveni: deschideți { timeline-title } ({ $keys }) și alegeți { versions-recreate-button }.
tip-comment = Selectați câteva cuvinte și apăsați { $keys } pentru a le comenta în margine.
tip-picture-external = Faceți clic dreapta pe o imagine și alegeți Deschide în altă aplicație: ce salvați acolo revine în text.
tip-unnumber = Pentru a lăsa un prolog în afara numerotării capitolelor, faceți clic dreapta pe el și alegeți Nu numerota acest capitol.
tip-text-replacements = { settings-page-text-replacements } extind prescurtările pe măsură ce tastați; Backspace imediat după anulează extinderea.
tip-keymap = Orice comandă rapidă poate fi schimbată în { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Faceți clic dreapta în text și alegeți { name-picker-menu-row } pentru a lua un nume din biblia poveștii.
tip-distribute = Faceți clic pe { goal-distribute-action } la o carte sau un capitol pentru a-i împărți ținta de cuvinte între elementele pe care le conține.
tip-typewriter = { settings-typewriter } ține rândul la aceeași înălțime; { settings-typewriter-position }, din { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, o mută.
tip-pin-tab = Fixați o filă cu { $keys }: Închide celelalte și Închide toate o vor lăsa deschisă.
tip-bell = Un mesaj care a dispărut prea repede este păstrat sub clopoțelul din bara de stare.
tip-always-forward = { games-forward-name } dezactivează Backspace, Delete, Decupează și Anulează cât timp scrieți ciorna; porniți-l din { games-title }.
tip-import-here = Faceți clic dreapta pe un element din panoul { binder } și alegeți Importă aici… pentru a aduce fișiere Word, Markdown sau text.
tip-suggest-names = Activați { settings-suggest-names } în { settings-title }, apoi apăsați Tab pentru a completa un nume.
tip-search-settings = { settings-search } găsește o opțiune după nume și sare la pagina ei.
tip-no-break-space = Apăsați { $keys } pentru un spațiu nedespărțitor, care ține două cuvinte împreună pe același rând.
tip-target = Dați unei scene sau unui capitol o { inspector-goal } în panoul { inspector }, iar bara de stare vă arată progresul.
tip-picture-drop = Plasați un fișier imagine pe text sau lipiți-l pentru a-l pune acolo.
tip-new-window = Apăsați { $keys } pentru a afișa același proiect într-o a doua fereastră, cu două capitole unul lângă altul.
tip-export-comments = Exporturile Word și LibreOffice includ comentariile, dacă nu dezactivați { settings-styles-field-comments } în stilul de export.
tip-other-names = Adăugați porecle la { note-details-aliases } într-o intrare din biblia poveștii, iar Skribisto le găsește și în scene.
tip-highlight-caret = { settings-highlight-scope }, din { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, umbrește propoziția sau paragraful pe care îl scrieți.
tip-multi-select = Selectați mai multe elemente în panoul { binder }, apoi faceți clic dreapta pentru a le pune o legendă, a le duplica sau a le muta la coșul de gunoi deodată.
tip-replace = { $keys } deschide căutarea în proiect cu { search-replace-label } pregătit; { search-replace-all } se anulează într-un singur pas.
tip-user-name = Completați { settings-field-user-name } pe pagina { settings-page-user } din { settings-title }, ca să fie semnate comentariile pe care le scrieți.
tip-statuses = Redenumiți, reordonați sau adăugați etapele de scriere în setările acestui proiect, pe pagina { settings-page-statuses }.
tip-footnote = Apăsați { $keys } pentru a pune o notă de subsol la cursor.
tip-distraction-free-gear = În modul fără distrageri, rotița de jos schimbă fontul, mărimea textului și tema fără să ieșiți din mod.
tip-french-spacing = Scrieți în franceză? Activați { settings-punctuation-spacing } în { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = O scenă poate avea propria limbă pentru verificarea ortografică: setați { inspector-dict-language } în panoul { inspector }.
tip-save-as-template = Scrieți o dată o fișă de personaj, apoi alegeți Salvează ca șablon… din meniul Document pentru a o refolosi.
tip-parts-only = În { full-book }, alegeți { stream-show-parts-only } sau { stream-show-down-to-chapters } pentru a vă citi cartea ca pe o schiță.
tip-read-as-exported = Activați { stream-read-as-exported } în { full-book } pentru a vedea cartea așa cum o va primi cititorul.
tip-corkboard-drop = Pe avizier, plasați o fișă peste fișa unui capitol pentru a o muta în acel capitol.
tip-book-stands = Proiect ▸ { status-completion-open } arată câte scene sunt terminate.
tip-resource-drag = Trageți o resursă din panoul { resources-title } pe un element din panoul { binder } pentru a o atașa și acolo.
tip-text-scale = { settings-field-text-scale }, din { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, mărește tot textul aplicației.
tip-theme-duplicate = Alegeți o temă în { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } și apăsați { settings-themes-duplicate } pentru a vă crea propria temă.
tip-show-a-tip = Ajutor ▸ Afișează un sfat arată oricând un alt sfat.
tip-trash = Elementele șterse așteaptă în { trash-title } ({ $keys }) până îl goliți.
tip-panels = { $keys } afișează sau ascunde panourile de pe partea panoului { binder }; Vizualizare ▸ Panouri listează fiecare panou cu comanda lui rapidă.
tip-import-read-only = Importul unui proiect Scrivener sau Manuskript doar îl citește; originalul rămâne neschimbat.
tip-move-tab-window = Faceți clic dreapta pe o filă și alegeți Mută într-o fereastră nouă pentru a o duce pe alt ecran.
tip-point-of-view = Folosiți { pov-add } în panoul { inspector } pentru a spune prin ochii cui este povestită o scenă.
tip-line-break = { $keys } începe un rând nou în același paragraf, potrivit pentru poezii, cântece și scrisori.
tip-binder-move = În panoul { binder }, { $up } și { $down } mută elementul selectat fără mouse.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Un sfat din bara de stare
