# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

menu-work = &Prosjekt
menu-new-work = &Nytt prosjekt
menu-open-work = Å&pne prosjekt…
menu-new-window = Nytt vind&u
menu-import-from = &Importer fra
menu-create-from = &Opprett fra
menu-import-plume = &Plume Creator (.plume)…
menu-import-document = &Dokumenter (Markdown, Word, ODT)…
menu-import-manuskript = &Manuskript (.msk)…
menu-import-scrivener = &Scrivener (.scriv)…
menu-export = &Eksporter
menu-export-book = Eksporter bok
menu-export-part = Eksporter del
menu-export-chapter = Eksporter kapittel
menu-export-scene = Eksporter scene
menu-export-note = Eksporter notat
menu-export-paratext = Eksporter paratekst
menu-export-folder = Eksporter mappe
menu-export-choose = Velg…
menu-export-none = Åpne et dokument som skal eksporteres
menu-save = &Lagre
menu-save-as-file = Lagre som én &fil…
menu-save-as-folder = Lagre som &mappe…
menu-share-copy = Lagre en k&opi til en annen enhet…
menu-bring-in-copy = &Hent inn en kopi…
menu-exchange = Utveksle me&d en annen enhet…
menu-backup = &Sikkerhetskopier nå
menu-close-work = Lukk p&rosjekt
menu-welcome = &Velkommen…
menu-settings = Inns&tillinger
menu-quit = &Avslutt

menu-view = &Vis
menu-panels = &Paneler
menu-side-start = &Venstre panel
menu-side-end = &Høyre panel
menu-side-bottom = &Nederste panel
side-start-hidden = Venstre panel skjult
side-start-shown = Venstre panel vist
side-end-hidden = Høyre panel skjult
side-end-shown = Høyre panel vist
side-bottom-hidden = Nederste panel skjult
side-bottom-shown = Nederste panel vist
dim-text-on-announcement = Resten av teksten er dempet
dim-text-off-announcement = All teksten vises tydelig
menu-fullscreen = F&ullskjerm
menu-focus-mode = Distraksjonsfri m&odus
menu-format = F&ormat
menu-scene-break = Sett inn s&ceneskift
menu-major-scene-break = Sett inn større scenesk&ift
menu-line-break = N&y linje i avsnittet

menu-go = &Gå
menu-go-next-scene = Neste &scene
menu-go-prev-scene = Forrige s&cene
menu-go-next-chapter = Neste &kapittel
menu-go-prev-chapter = Forrige ka&pittel
menu-go-next-note = Neste &notat
menu-go-prev-note = Forrige no&tat

menu-tools = Ver&ktøy
menu-help = &Hjelp

ctx-add = &Legg til
ctx-new-item = &Nytt element
ctx-new-folder = Ny &mappe
ctx-rename = &Gi nytt navn
ctx-set-label = Sett &etikett
ctx-duplicate = &Dupliser
ctx-import-here = &Importer hit…
ctx-indent = &Rykk inn
ctx-outdent = Rykk &ut
ctx-trash = Flytt til &papirkurven
ctx-open-to-side = Åpne ved &siden av
ctx-open = &Åpne
ctx-reveal-in-outline = Vis i &disposisjonen
ctx-move-up = Flytt &opp
ctx-move-down = Flytt &ned

ctx-tab-close = &Lukk
ctx-tab-close-others = Lukk &andre
ctx-tab-close-all = Lukk all&e
ctx-tab-open-to-side = Åpne ved &siden av
ctx-tab-open-in-main = Åpne i &hovedruten
ctx-tab-move-to-side = &Flytt til siden
ctx-tab-move-to-main = &Flytt til hovedruten
ctx-tab-move-to-new-window = Flytt til et &nytt vindu
ctx-tab-move-window-unsaved = Lagre dette prosjektet først: et nytt vindu åpner en fil på disken
ctx-tab-pin = Fes&t denne fanen
ctx-tab-unpin = Løsne &denne fanen
tab-pinned-tooltip = Festet: «Lukk andre» og «Lukk alle» lar den stå åpen

create-book = Bok
create-part = Del
create-chapter = Kapittel
create-scene = Scene
create-note = Notat
create-note-folder = Notatmappe
create-folder = Mappe
create-paratext = Paratekst
create-paratext-folder = Paratekstmappe
create-book-end = Bokslutt
create-story-bible-entry = Oppføring i historiebibelen…
type-book-start = Bokstart
type-text = Tekst

new-item-book = Ny bok
new-item-part = Ny del
new-item-chapter = Nytt kapittel
new-item-note = Nytt notat
new-item-note-folder = Ny notatmappe
new-item-folder = Ny mappe
new-item-paratext = Ny paratekst
new-item-paratext-folder = Ny paratekstmappe
new-item-story-bible-entry = Ny oppføring i historiebibelen

placement-inside = inni
placement-after = etter
placement-after-parent = etter overordnet
placement-top-level = toppnivå


ctx-promote = &Konverter til
promote-chapter-folder = Kapittelmappe
promote-flat-chapter = Flatt kapittel
promote-lossy-title = Ingen plass til teksten
promote-lossy-text = En { $target } har ingen plass til dette: { $kinds }. Flytt eller tøm den teksten først, og konverter deretter.
content-scene-text = Scenetekst
content-note-text = Notattekst
content-book-title = Boktittel
content-book-subtitle = Bokundertittel
content-part-title = Deltittel
content-chapter-title = Kapitteltittel
content-epigraph-text = Epigraf
content-paratext-text = Paratekst
content-scratchpad-text = Kladdeblokk
scratchpad-title = Kladdeblokk
scratchpad-header = Kladdeblokk · { $title }
scratchpad-description = Dine private notater om { $title }, som aldri eksporteres eller telles med
scratchpad-trashed = Dette elementet ligger i papirkurven, så notatene kan bare leses.
scratchpad-no-item = Åpne et element for å ha notatene dine ved siden av det.
scratchpad-none = Denne markøren inneholder ingen tekst, så den har ingen kladdeblokk.
promote-blocked-title = Kapittelet er ikke tomt
promote-blocked-text = { $count ->
    [one] Dette kapittelet inneholder fortsatt { $count } element. Flytt det eller legg det i papirkurven før du konverterer kapittelet til et flatt kapittel.
   *[other] Dette kapittelet inneholder fortsatt { $count } elementer. Flytt dem eller legg dem i papirkurven før du konverterer kapittelet til et flatt kapittel.
}

inspector = Inspektør
inspector-empty = Åpne et element for å se egenskapene.
inspector-promote = Konverter til…
statusbar-toggle-outline = Vis/skjul permen
statusbar-toggle-inspector = Vis/skjul inspektøren
statusbar-save-unsaved = Ulagrede endringer. Klikk for å lagre
statusbar-save-saved = Alle endringer lagret
statusbar-save-autosave = Autolagring er på. Endringene lagres mens du skriver
statusbar-saving = Lagrer…
statusbar-word-count = { $count ->
    [one] { $count } ord
   *[other] { $count } ord
}
statusbar-word-count-tooltip = Ord i scenen du redigerer
statusbar-word-char-count = { $words ->
    [one] { $words } ord
   *[other] { $words } ord
} · { $chars ->
    [one] { $chars } tegn
   *[other] { $chars } tegn
}
session-toggle = Skriveøkt: start eller pause en fokusert sprint
session-configure = Angi øktens ordmål og tidsgrense
session-configure-title = Skriveøkt
session-word-goal = Ordmål
session-time-limit = Tidsgrense
session-time-limit-unit = min
session-no-goal = Ingen mål
session-no-limit = Ingen grense
session-reset = Nullstill økt
session-readout = { $words ->
    [one] { $words } ord
   *[other] { $words } ord
} · { $time }
session-readout-timed = { $words ->
    [one] { $words } ord
   *[other] { $words } ord
} · { $time } igjen
statusbar-focus-exit = Avslutt distraksjonsfri modus
statusbar-focus-synopsis = Synopsis
statusbar-focus-comments = Kommentarer
statusbar-focus-dim-text = Demp resten av teksten
statusbar-focus-go-prev = Forrige element (Alt+Opp)
statusbar-focus-go-next = Neste element (Alt+Ned)

rail-settings = Innstillinger

language = Språk
theme = Tema
english = Engelsk
french = Fransk
light = Lys
dark = Mørk
settings-text-width = Tekstbredde
settings-preview-width = Bredde på søkeforhåndsvisning
settings-autosave = Lagre automatisk til disk
settings-show-welcome = Vis startvinduet ved oppstart
settings-show-welcome-tip = Når dette er av, åpnes det siste prosjektet i stedet.
settings-check-for-updates = Se etter nye versjoner
settings-check-for-updates-tip = Høyst én gang om dagen spør Skribisto prosjektets nettsted hvilken versjon som er gjeldende. Forespørselen inneholder ingen identifikator, og ikke engang versjonen du kjører: sammenligningen skjer på denne datamaskinen.

settings-title = Innstillinger
settings-close = Lukk
settings-search = Søk i innstillinger
# A result of the settings search says where it is: "Editor › Focus".
settings-search-path = { $parent } › { $page }
# …and under which heading of that page: "Editor › Focus · Scrolling".
settings-search-path-group = { $page } · { $group }
# A result found by a sentence that explains the setting: where it is, then the sentence.
settings-search-quote = { $place }: { $text }
settings-search-results = Treff: { $count }
settings-search-none = Ingen innstilling samsvarer med «{ $query }».
# Read aloud as the arrow keys move through the results.
settings-search-row = { $name }, { $place }, { $position } av { $total }
# The same for a result with nothing to place it by: a top-level section.
settings-search-row-bare = { $name }, { $position } av { $total }
settings-search-results-list = Søkeresultater
# Words a writer may type in the settings search that are written nowhere on the page
# they lead to. Never shown. A list separated by commas: give the words a writer of your
# language would try (synonyms, the name other applications use), not a translation word
# for word, and leave out any word the page already shows. One message per page, then a
# few for single settings.
settings-also-user = navn, initialer, signatur, kommentarforfatter, hvem er jeg
settings-also-appearance = utseende, farger, språk, oversettelse, visning, uskarp tekst, skarp tekst
settings-also-themes = fargetema, palett, skin, egne farger, mørk modus, nattmodus, dark mode
settings-also-notifications = varsler, meldinger, historikk, ny versjon, oppdatering
settings-also-tabs-views = åpne faner, fanegrense, standardvisning, hvilken visning åpnes
settings-also-typography = skrifttype, font, skriftstørrelse, linjeavstand, linjehøyde, innrykk, avsnittsavstand, blokkjustering, justering
settings-also-page-layout = marger, linjelengde, kolonne, smal tekst, bred tekst, tekstbredde
settings-also-focus = skrivemaskinmodus, fokusmodus, gjeldende linje, spotlight, dimme annen tekst
settings-also-images-files = bilder, foto, vedlegg, bildestørrelse, store filer
settings-also-margin-lane = marg, markeringer, dialog, replikker, sidemarkeringer
settings-also-goals = ordtelling, mål, statistikk, telle tegn, kinesisk, japansk, ordteller
settings-also-games = utfordring, spillifisering, ingen backspace, ikke slette, sprint, skrivesprint
settings-also-corkboard = indekskort, kort, oppslagstavle, korktavle
settings-also-distraction-free = fullskjerm, zenmodus, fokusmodus, skjul grensesnittet, forstyrrelsesfri
settings-also-spellcheck = rettskriving, skrivefeil, stavekontroll, rød bølgelinje, korrekturlesing, staving
settings-also-dictionaries = stavespråk, last ned ordbok, hunspell, språkpakke
settings-also-punctuation = typografiske anførselstegn, krøllede anførselstegn, apostrof, tankestrek, tre prikker, guillemets, hardt mellomrom
settings-also-autosave = lagre automatisk, autolagring, lagringsintervall, automatisk lagring
settings-also-backup = sikkerhetskopier, kopier, øyeblikksbilder, gjenopprette, oppbevaring, backup
settings-also-export = kompiler, manusformat, docx, odt, epub, pdf, eksportstil, innsending, utdata
settings-also-paratext = tittelblad, tittelside, dedikasjon, opphavsrettside, takk, forord, etterord
settings-also-keymap = hurtigtaster, snarveier, hotkeys, tastebindinger, tastatur
settings-also-structure = kapitler, deler, kapittelnumre, enheter, disposisjon
settings-also-author = pseudonym, forfatternavn, skribent, opphavsperson
settings-also-statuses = etiketter, utkast, revidert, framdrift, arbeidsflyt, trinn
settings-also-tags = etiketter, nøkkelord, personer, steder, fortellerbibel, tagger
settings-also-templates = notatmaler, karakterark, tomt skjema, mal
settings-also-resources = vedlegg, filer, research, bilder, dokumenter, materiale
settings-also-language = prosjektspråk, stavespråk, tospråklig, prosjektets språk
settings-also-personal-dictionary = egne ord, ignorerte ord, lærte ord, oppfunne navn, brukerordbok
settings-also-text-replacements = autokorrektur, forkortelser, tekstsnutter, tekstutvidelse, stenografi, autotekst
settings-also-field-theme-mode = mørk modus, nattmodus, lys modus, følg systemet, dark mode
settings-also-field-text-scale = zoom, skalering, større tekst, mindre tekst, forstørre, grensesnittskala
settings-also-field-interface-language = språkinnstilling, oversettelse, bytt språk, grensesnittets språk
settings-also-field-typeface = skrifttype, font, serif, bytt skrifttype
settings-also-field-text-size = skriftstørrelse, zoom, større, mindre, tekststørrelse
settings-also-field-line-height = linjeavstand, linjehøyde, dobbel linjeavstand
settings-also-field-typewriter = skrivemaskinmodus, hold linjen sentrert, rull midten
settings-also-field-quote-style = smarte anførselstegn, krøllede anførselstegn, rette anførselstegn, guillemets
settings-reset = Tilbakestill til standardverdier
settings-done = Ferdig
settings-cancel = Avbryt
settings-apply = Bruk
settings-ok = OK
settings-reset-confirm-title = Vil du tilbakestille alle innstillinger til standard?
settings-reset-confirm-body = Gjenoppretter programmets innstillinger for utseende, redigering og skriving. Prosjektets egne innstillinger, hurtigtaster og lagrede stiler påvirkes ikke. Dette kan ikke angres.
settings-empty-title = Ingen innstillinger her ennå
settings-empty-hint = Denne delen får flere valg i en fremtidig oppdatering.

settings-sec-appearance-behaviour = Utseende og oppførsel
settings-sec-editor = Redigering
settings-sec-spelling = Rettskriving
settings-sec-backup = Sikkerhetskopi og synkronisering
settings-sec-compile = Kompilering og eksport
settings-page-appearance = Utseende
settings-field-image-size-policy = Store bilder
settings-image-policy-ask = Spør hver gang
settings-image-policy-keep = Behold originalen
settings-image-policy-downscale = Optimaliser
settings-hint-image-size-policy = Hva som skal skje når et innsatt bilde er større enn manuset trenger.
settings-page-notifications = Varsler
settings-page-scene = Scene
settings-page-synopsis = Synopsis
settings-page-notes = Notater
settings-page-scratchpad = Kladdeblokk
settings-page-page-layout = Sideoppsett
settings-page-focus = Fokus
settings-page-images-files = Bilder og filer
settings-page-tabs-views = Faner og visninger
settings-page-goals = Mål og ordtelling
settings-page-games = Skrivelek
settings-page-corkboard = Oppslagstavle
settings-page-distraction-free = Distraksjonsfri
settings-page-dictionaries = Ordbøker
settings-page-autosave = Autolagring
settings-page-export = Eksportformater
settings-page-paratext = Paratekststrukturer
settings-page-keymap = Hurtigtaster

settings-desc-sec-appearance-behaviour = Hvordan selve programmet ser ut, hva det gjør når det starter, og hvordan det håndterer faner.
settings-desc-sec-editor = Skriveflaten: hvordan den ser ut, og hva den gjør mens du skriver.
settings-desc-sec-spelling = Stavekontroll og ordbøkene bak den.
settings-desc-sec-backup = Hvordan arbeidet ditt havner på disken, og hvilke kopier som tas vare på.
settings-desc-sec-compile = Hva som forlater Skribisto, og i hvilken form.
settings-desc-sec-work = Innstillinger som hører til dette prosjektet og følger med i filen.
settings-desc-sec-extensions = Sider fra utvidelsene som er installert her.
settings-desc-group-typography = Én side per teksttype: skrift, størrelse, linjehøyde og avstand.
settings-desc-appearance = Grensesnittspråk, tema, tekststørrelse og startvinduet ved oppstart.
settings-desc-notifications = Alle meldinger som er vist i denne økten, og handlingene du kan utføre på nytt.
settings-desc-scene = Hvordan sceneteksten settes: skrift, størrelse, linjehøyde, innrykk og avstand.
settings-desc-synopsis = Hvordan synopsisruten settes, uavhengig av manuset.
settings-desc-notes = Hvordan notater settes, uavhengig av manuset.
settings-desc-scratchpad = Hvordan kladdeblokken settes, uavhengig av notatene.
settings-desc-corkboard = Kortstørrelse, hva et kort viser, og hvordan tavlen ordner dem.
settings-desc-distraction-free = Typografi, spaltebredde og kontrollstripe for skriving i fullskjerm.
settings-desc-themes = Temabiblioteket: de medfølgende temaene og dine egne, for hele appen og for distraksjonsfri modus.
settings-desc-page-layout = Tekstbredde, innrykk per nivå, og hvor synopsis og epigrafer står.
settings-desc-focus = Skrivemaskinrulling, markeringen rundt markøren og demping av resten av teksten.
settings-desc-images-files = Hva som skjer med store innsatte bilder og store vedlagte filer.
settings-desc-tabs-views = Hvor mange faner redigeringen holder åpne, og hvilken visning en beholder åpnes i.
settings-desc-punctuation = Den typografiske husstilen nye prosjekter starter med. Alle prosjekter følger denne med mindre de har sin egen.
settings-desc-goals = Mål for ord og tegn, og hvordan ord telles.
settings-desc-games = Begrensninger du setter for deg selv mens du skriver utkast, som Alltid fremover.
settings-desc-spellcheck = Den ene bryteren som slår stavekontroll av og på overalt.
settings-desc-dictionaries = Installer, fjern og bla gjennom staveordbøkene på denne maskinen.
settings-desc-autosave = Om endringene dine skrives til disk av seg selv.
settings-desc-backup = Når kopier tas, hvor de lagres, og hvor mange. Alle prosjekter følger dette med mindre de har sine egne innstillinger.
settings-desc-export = Stilene hver eksport kompileres gjennom: de medfølgende og dine egne.
settings-desc-paratext = For- og ettertekstene et nytt prosjekt kan starte med.
settings-desc-keymap = Alle hurtigtaster, og hva de er knyttet til.
settings-page-user = Bruker
settings-desc-user = Hvem du er, for kommentarene du skriver.
settings-group-identity = Identitet
settings-field-user-name = Navnet ditt
settings-field-user-name-placeholder = Valgfritt
settings-field-user-name-hint = Signerer kommentarene og svarene du skriver. Ikke det samme som prosjektets forfatternavn, som står på boken og følger med i filen.
settings-field-user-initials = Initialene dine
settings-field-user-initials-placeholder = Fra navnet ditt
settings-field-user-initials-hint = Det en tekstbehandler viser ved siden av kommentaren din i margen. La feltet stå tomt for å bruke initialene som vises, hentet fra navnet ditt.
settings-field-user-hint = Begge er valgfrie og gjelder alle prosjekter på denne datamaskinen. Endrer du dem, signeres kommentarene du skriver heretter med de nye. Kommentarer som allerede er skrevet, beholder navnet de ble skrevet under.
settings-desc-author = Navnet som står på dette prosjektet.
settings-desc-structure = Om dette prosjektets kapitler er mapper eller enkeltelementer.
settings-desc-language = Språket dette prosjektets tekst kontrolleres mot.
settings-desc-work-backup = Dette prosjektets egne regler for sikkerhetskopiering, eller de generelle.
settings-desc-personal-dictionary = Ordene dette prosjektet regner som riktig stavet.
settings-desc-tags = De fargekodede stikkordene dette prosjektet merker elementene sine med.
settings-desc-templates = De notatmalene du kan sette inn mens du skriver i dette prosjektet.
settings-desc-text-replacements = Forkortelser som utvides mens du skriver i dette prosjektet.
settings-desc-work-punctuation = Anførselstegnene, tankestrekene og mellomrommene dette prosjektets tekst følger.

settings-group-typography = Typografi
settings-group-writing-column = Skrivespalte
settings-group-around-the-text = Rundt teksten
settings-group-scrolling = Rulling
settings-group-highlight-fade = Markering og demping
settings-group-images = Bilder
settings-group-distraction-free-strip = Kontrollstripe
settings-group-theme = Tema
settings-group-language = Språk
settings-group-startup = Oppstart
settings-group-updates = Oppdateringer
settings-group-autosave = Autolagring
settings-field-typeface = Skrift
settings-field-size = Tekststørrelse

editor-size-changed-manuscript = Tekststørrelse i manus: { $percent }
editor-size-changed-synopsis = Tekststørrelse i synopsis: { $percent }
editor-size-changed-notes = Tekststørrelse i notater: { $percent }
editor-size-changed-scratchpad = Tekststørrelse i kladdeblokken: { $percent }
editor-size-changed-corkboard = Tekststørrelse på oppslagstavlens kort: { $percent }
editor-size-changed-corkboard-expanded = Tekststørrelse i utvidet redigering: { $percent }
editor-size-changed-distraction-free = Tekststørrelse i distraksjonsfri modus: { $percent }

menu-text-size-increase = Stø&rre tekst
menu-text-size-decrease = M&indre tekst
menu-text-size-reset = &Tilbakestill tekststørrelse
settings-field-line-height = Linjehøyde
settings-field-first-line-indent = Innrykk i første linje
settings-field-paragraph-spacing-before = Avstand før avsnitt
settings-field-paragraph-spacing-after = Avstand etter avsnitt
settings-group-new-text = Ny tekst
settings-justify-new-text = Start blokkjustert
settings-justify-new-text-tip = Når du begynner å skrive i en tom tekst, blir avsnittet blokkjustert, og Enter fører det videre til hvert nytt avsnitt. Tekster som allerede inneholder ord, beholder justeringen sin. Angre rett etter den første bokstaven fjerner blokkjusteringen.
settings-synopsis-ink = Tekstfarge
settings-synopsis-ink-normal = Normal
settings-synopsis-ink-dimmed = Dempet
settings-synopsis-ink-tip-normal = Skriv synopsisen i samme farge som teksten din.
settings-synopsis-ink-tip-dimmed = Skriv synopsisen i en mykere farge, så den leses som et notat ved siden av teksten din.
settings-field-column-width = Spaltebredde
settings-distraction-free-width-hint = Gjelder bare mens distraksjonsfri modus er på. Spaltebreddene for scene, synopsis og notater endres ikke.
settings-distraction-free-title = Behold elementets navn
settings-distraction-free-word-count = Behold antall ord
settings-distraction-free-session = Behold skriveøkten
settings-distraction-free-go-to = Behold Gå til…-knappen
settings-distraction-free-go = Behold Forrige- og Neste-knappene
settings-distraction-free-chrome-hint = Avslutt-knappen blir alltid stående, uansett hva du velger her. Den er veien ut hvis Escape er opptatt.
settings-field-app-theme = Tema
settings-theme-light = Lys
settings-theme-dark = Mørk
# The third choice beside Light and Dark: follow the desktop.
settings-theme-system = System
settings-field-light-theme = Lyst tema
settings-field-dark-theme = Mørkt tema
settings-manage-themes = Behandle temaer…
settings-hint-theme-slots = Med «System» bruker appen det lyse temaet mens skrivebordet ditt er lyst, og det mørke temaet mens det er mørkt.
settings-field-text-scale = Tekststørrelse i grensesnittet
settings-group-text-rendering = Tekst på skjermen
settings-text-contrast = Tekstkontrast
settings-text-contrast-standard = Standard
settings-text-contrast-stronger = Sterkere
settings-text-contrast-strongest = Sterkest
settings-text-contrast-tip-standard = Tegn kantene på bokstavene like mørke som en nettleser.
settings-text-contrast-tip-stronger = Tegn kantene på bokstavene mørkere, for tekst som ser grå eller tynn ut.
settings-text-contrast-tip-strongest = Tegn kantene på bokstavene så mørke som mulig.
settings-glyph-rendering = Tekstgjengivelse
settings-glyph-rendering-system = System
settings-glyph-rendering-system-sharp = System (skarp)
settings-glyph-rendering-system-smooth = System (myk)
settings-glyph-rendering-smooth = Myk
settings-glyph-rendering-sharp = Skarp
settings-glyph-rendering-tip-system = Skarp når skriftinnstillingene på skrivebordet ber om middels eller full hinting, ellers myk.
settings-glyph-rendering-tip-smooth = Behold de nøyaktige formene og avstandene i hver skrift, som en nettleser.
settings-glyph-rendering-tip-sharp = Tilpass bokstavene til hele piksler for skarpere tekst. Linjene blir litt bredere.
settings-hint-text-rendering = Endringer her gjelder straks i alle vinduer.
settings-field-language = Grensesnittspråk
settings-synopsis-placement = Plassering av synopsis
settings-synopsis-placement-none = Ingen
settings-synopsis-placement-top = Over
settings-synopsis-placement-side = Ved siden av
settings-synopsis-folded = Start med synopsis slått sammen
settings-synopsis-folded-tip = Gjelder synopsis over teksten, på elementer der du ikke selv har slått sammen eller foldet ut synopsis. Hvert element husker sin egen.
settings-show-epigraphs = Vis epigrafer
settings-show-epigraphs-tip = Bare feltet skjules. Epigrafene dine beholdes og kommer fortsatt med i eksporter.
settings-typewriter = Skrivemaskinrulling
settings-typewriter-tip = Holder linjen du skriver på i fast høyde mens manuset ruller under den. Klikker du, havner markøren fortsatt der du klikker.
settings-typewriter-position = Linjeposisjon
settings-typewriter-position-top-third = Øverste tredjedel
settings-typewriter-position-middle = Midten
settings-typewriter-position-bottom-quarter = Nederste fjerdedel
settings-highlight-scope = Marker rundt markøren
settings-highlight-scope-none = Ingen
settings-highlight-scope-sentence = Setning
settings-highlight-scope-paragraph = Avsnitt
settings-highlight-scope-tip-none = La siden være ren. Ingenting skyggelegges mens du skriver.
settings-highlight-scope-tip-sentence = Skyggelegg setningen du skriver, så den skiller seg ut fra dem rundt.
settings-highlight-scope-tip-paragraph = Skyggelegg hele avsnittet du skriver, så du har partiet du arbeider med, i fokus.
settings-dim-text = Demp resten av teksten
settings-dim-text-tip = Vis alt unntatt det du skriver svakere, så blikket blir værende der. F8 slår det av og på.
settings-dim-scope = Hold tydelig
settings-dim-scope-sentence = Setning
settings-dim-scope-paragraph = Avsnitt
settings-dim-scope-tip-sentence = Bare setningen du skriver, vises tydelig.
settings-dim-scope-tip-paragraph = Hele avsnittet du skriver, vises tydelig.
settings-dim-strength = Styrke
settings-dim-strength-light = Svak
settings-dim-strength-medium = Middels
settings-dim-strength-strong = Sterk
settings-dim-strength-tip-light = Resten av teksten blir bare mykere og er fortsatt lett å lese.
settings-dim-strength-tip-medium = Resten av teksten trer tilbake, men kan fortsatt leses med et blikk.
settings-dim-strength-tip-strong = Resten av teksten forsvinner nesten.
settings-group-tabs = Faner
settings-tab-limit = Faner som holdes åpne
settings-tab-limit-one = Én
settings-tab-limit-five = Siste 5
settings-tab-limit-all = Alle
settings-tab-limit-tip-one = Hvert element du åpner, erstatter fanen du var på.
settings-tab-limit-tip-five = Behold de fem fanene du brukte sist. Åpner du en til, lukkes den du har gått lengst uten å se på.
settings-tab-limit-tip-all = Behold alle faner åpne til du lukker dem.
settings-hint-tab-limit = Når redigeringsruten er delt, har hver side sine egne faner. Festede faner telles ikke og lukkes aldri. Faner som allerede er åpne, blir stående til du åpner et annet element.
settings-stream-indent = Innrykk per nivå
settings-stream-indent-none = Ingen
settings-stream-indent-small = Liten
settings-stream-indent-medium = Middels
settings-stream-indent-large = Stor
settings-hint-stream-indent = I Hele kapittelet, Hele delen, Hele boken og Hele synopsisen står hvert kapittel lenger inn enn delen sin, og hver scene lenger inn enn kapittelet sitt.
settings-group-container-views = Visninger for beholdere
settings-default-view-hint = Visningen en bok, del, kapittel, notatmappe eller mappe åpnes i første gang du åpner den. Etter det åpnes hver av dem igjen i visningen du forlot den i.
settings-default-view-last = Sist brukte visning
settings-group-counting = Ordtelling
settings-counting-auto = Automatisk (etter språk)
settings-counting-whitespace = Del på mellomrom
settings-counting-unicode-words = Unicode-ord
settings-counting-cjk-hybrid = CJK-tilpasset (per tegn)
settings-counting-hint = Automatisk teller kinesisk og japansk per tegn og alle andre språk per ord. Endre dette bare hvis tellingen ser feil ut for språket ditt.
settings-group-goals-display = Visning
settings-show-characters = Vis antall tegn i statuslinjen
settings-autosave-hint = Endringene skrives automatisk til disken mens du skriver.

settings-sec-work = Prosjekt
settings-page-structure = Struktur
settings-page-author = Forfatter
settings-field-author-name = Forfatternavn
settings-field-author-placeholder = Valgfritt
settings-field-author-hint = Vises på den kompilerte tittelsiden og i metadataene til eksporterte filer. La feltet stå tomt for å utelate det. Dette er navnet som står på boken. Navnet kommentarene dine signeres med, finner du under Innstillinger ▸ Bruker.
settings-group-chapters = Kapitler
tidy-titles-title = Rydd i kapitteltitler
tidy-titles-none = Ingen kapittel- eller deltitler gjentar bare sitt eget nummer.
tidy-titles-lead = { $count ->
        [one] Ett kapittel eller én del har ikke annet enn sitt eget nummer som tittel.
       *[other] { $count } kapitler og deler har ikke annet enn sitt eget nummer som tittel.
    }
tidy-titles-explain = Når disse titlene tømmes, får hvert av dem navn etter nummeret boken allerede kjenner, det samme nummeret eksporten skriver ut. Ingenting annet endres, og én angring legger alt tilbake.
menu-document-tidy-titles = R&ydd i kapitteltitler…
settings-group-numbering = Nummerering
settings-number-chapters = Nummerer kapitler og deler
settings-number-chapters-tip = Kapitler og deler får et nummer ut fra plasseringen i boken. Det vises ved siden av tittelen her og skrives ut av eksporten.
settings-number-chapters-tip-more = Nummeret lagres aldri i tittelen, så det stemmer fortsatt når du endrer rekkefølgen, setter inn eller sletter. Slår du dette av, skriver eksporten bare ut titlene, uansett hva eksportstilen ber om. Vil du holde ett kapittel utenfor (en prolog, et mellomspill), bruker du heller Nummerering-bryteren i inspektøren: da blir kapittelet i boken, men får ikke noe nummer.
settings-part-resets-chapter = Start kapittelnummereringen på nytt i hver del
settings-part-resets-chapter-tip = Av som standard: kapitlene nummereres fortløpende gjennom bokens deler, så «Del to» begynner med kapittel elleve.
settings-part-resets-chapter-tip-more = Slik er vanlig praksis i bransjen, og det leseren venter seg. Slå det på for en bok der delene skal leses som separate bind, der hver del begynner med kapittel én.
settings-chapter-flat = Flate kapitler
settings-chapter-flat-hint = På: et kapittel er ett enkelt element. Du skriver i det, og det inneholder ingen scener. Av: et kapittel er en mappe. Du skriver fortsatt i det, men det kan også inneholde scener. Nye kapitler følger denne innstillingen; eksisterende konverteres med Konverter til.

settings-styles-builtin = Innebygde stiler
settings-styles-user = Mine stiler
settings-styles-builtin-badge = Innebygd
settings-styles-duplicate = Dupliser
settings-styles-edit = Rediger
settings-styles-delete = Slett
settings-styles-import = Importer…
settings-styles-export = Eksporter…
settings-styles-copy-suffix = (kopi)
settings-styles-json-filter = Eksportstil
settings-styles-editor-title = Rediger stil
settings-styles-editor-none = Velg en egen stil for å redigere den, eller dupliser en innebygd.
settings-styles-imported = Stil importert
settings-styles-import-failed = Kunne ikke importere stil
settings-styles-exported = Stil eksportert
settings-styles-export-failed = Kunne ikke eksportere stil
settings-styles-field-name = Navn
settings-styles-field-chapters = Kapitteloverskrifter
settings-styles-field-parts = Deloverskrifter
settings-styles-field-scene-break = Sceneskift
settings-styles-field-major-scene-break = Større sceneskift
settings-styles-field-spacing = Linjeavstand
settings-styles-field-justify = Blokkjuster tekst
settings-styles-field-notes = Ta med notater
settings-styles-field-synopses = Ta med synopser
settings-styles-field-scene-titles = Ta med scenetitler
settings-styles-field-epigraphs = Ta med epigrafer
settings-styles-field-paratexts = Ta med paratekster
settings-styles-field-epigraph-placement = Plassering av epigraf
settings-styles-epigraph-after = Etter tittelen
settings-styles-epigraph-before = Før tittelen
settings-styles-field-footnotes = Ta med fotnoter
settings-styles-field-footnote-numbering = Fotnotenummerering
settings-styles-footnote-numbering-continuous = Fortløpende
settings-styles-footnote-numbering-per-chapter = Start på nytt i hvert kapittel
settings-styles-footnote-numbering-per-book = Start på nytt i hver bok
settings-styles-field-images = Bilder
menu-image = &Bilde
settings-styles-images-beside = Ved siden av dokumentet
settings-styles-images-embed = Inne i dokumentet
settings-styles-images-omit = Utelat
settings-styles-group-round-trip = Sende til en redaktør
settings-styles-field-comments = Ta med kommentarer
settings-styles-field-round-trip-marks = Ta med returmarkører
settings-styles-round-trip-hint = Bare DOCX og ODT. Markørene er usynlige identifikatorer som lar en fil som kommer tilbake, oppdatere dette prosjektet i stedet for å havne ved siden av som en ekstra kopi.
settings-styles-group-pages = Sider
settings-styles-field-cover = Begynn med omslaget
settings-styles-field-word-count = Antall ord på tittelsiden
settings-styles-field-page-books = Ny side ved hver bok
settings-styles-field-page-parts = Ny side ved hver del
settings-styles-field-page-chapters = Ny side ved hvert kapittel
settings-styles-field-page-paratexts = Ny side ved hver paratekst
settings-styles-heading-none = Ingen overskrift
settings-styles-heading-numbered = Bare nummer
settings-styles-heading-title = Bare tittel
settings-styles-heading-both = Nummer + tittel
settings-styles-break-blank = Tom linje
settings-styles-break-none = Ingen
settings-styles-spacing-single = Enkel
settings-styles-spacing-onehalf = 1½
settings-styles-spacing-double = Dobbel

welcome-title = Velkommen til Skribisto
welcome-version = Versjon { $version }
welcome-update-available = Versjon { $version } er tilgjengelig
welcome-update-tip = Åpner nedlastingssiden i nettleseren din.
welcome-search = Søk i prosjekter
welcome-open = Åpne
welcome-new-work = Nytt prosjekt
welcome-create-from = Opprett fra…
welcome-recent-works = Nylige prosjekter
welcome-empty-recents = Ingen nylige prosjekter ennå.
welcome-no-matches = Ingen nylige prosjekter samsvarer med søket.
welcome-learn-soon = Guider og tips kommer snart.
welcome-tagline = *Et stille sted å skrive lange ting.*
welcome-github = GitHub
welcome-discord = Discord
nav-works = Prosjekter
nav-examples = Eksempler
nav-learn = Lær
nav-about = Om

synopsis = Synopsis
epigraph = Epigraf
# The name a screen reader gives the editor holding an item's prose.
editor-text-name = Tekst
pane-manuscript = Manus
corkboard = Oppslagstavle
overview = Oversikt

corkboard-card-count = { $count ->
    [one] { $count } kort
   *[other] { $count } kort
}
corkboard-child-count = { $count ->
    [one] { $count } element
   *[other] { $count } elementer
}
corkboard-view-nested = Nestet
corkboard-view-flat = Flat
corkboard-view-nested-hint = Bare kortene ett nivå ned; dobbeltklikk på en del eller et kapittel for å se kortene inni. Gjelder alle åpne oppslagstavler i alle prosjekter.
corkboard-view-flat-hint = Alle kort på alle nivåer under, i leserekkefølge, på én oppslagstavle. Gjelder alle åpne oppslagstavler i alle prosjekter.
corkboard-layout-hint = Nestet viser en beholders direkte underelementer. Åpne et mappekort for å gå inn i det. Flat viser alt i hele beholderen samtidig, på alle nivåer og i leserekkefølge, inkludert mappekort.
corkboard-card-size = Kortstørrelse
corkboard-search-placeholder = Filtrer kort…
corkboard-search-label = Filtrer kort
corkboard-empty-title = Ingenting her ennå
corkboard-empty-hint = Bruk «＋ Ny» ovenfor for å legge til det første.
corkboard-new = Ny
corkboard-show-card-numbers = Nummerer kortene
corkboard-modal-size = Størrelse på utvidet redigering
corkboard-scope-hint = Gjelder alle åpne oppslagstavler i alle prosjekter.
corkboard-sort-manuscript = Rekkefølge i manus
corkboard-sort-title-asc = Tittel A–Å
corkboard-sort-title-desc = Tittel Å–A
corkboard-card-number = Kort { $number }

duplicate = Dupliser
duplicate-n = { $count ->
    [one] Dupliser { $count } kort
   *[other] Dupliser { $count } kort
}
set-label-n = { $count ->
    [one] Sett etikett på { $count } kort
   *[other] Sett etikett på { $count } kort
}
move-to-trash-n = { $count ->
    [one] Flytt { $count } kort til papirkurven
   *[other] Flytt { $count } kort til papirkurven
}
reveal-in-outline = Vis i disposisjonen

corkboard-move-to = Flytt til…
corkboard-move-to-n = { $count ->
    [one] Flytt { $count } kort til…
   *[other] Flytt { $count } kort til…
}
corkboard-move-picker-title = Flytt til…
corkboard-move-picker-empty = Ingen permer ennå. Opprett en først.
corkboard-move-picker-cancel = Avbryt
corkboard-move-here = Flytt hit
corkboard-moved-ok = { $count ->
    [one] { $count } kort flyttet
   *[other] { $count } kort flyttet
}
corkboard-move-into-self = En beholder kan ikke flyttes inn i seg selv. Velg et sted utenfor den.
corkboard-move-failed = Disse kortene kunne ikke flyttes dit.

overview-col-title = Tittel
overview-col-type = Type
overview-col-label = Etikett
overview-col-tags = Stikkord
overview-col-books = Bøker
overview-col-own-words = Ord
overview-col-total-words = Totalt
overview-row-count = { $count ->
    [one] { $count } element
   *[other] { $count } elementer
}
overview-search-placeholder = Filtrer elementer…
overview-search-label = Filtrer elementer
overview-expand-all = Utvid alle
overview-collapse-all = Fold sammen alle
overview-table-label = Innhold
overview-empty-title = Ingenting her ennå
overview-gone-title = Denne beholderen er borte
overview-gone-hint = Den ble flyttet til papirkurven. Gjenopprett den, eller lukk denne fanen.
overview-empty-hint = Bruk «＋ Ny» ovenfor for å legge til det første.
corkboard-grid-label = Kort på oppslagstavlen
corkboard-rename-field = Gi elementet nytt navn
corkboard-expand-synopsis = Utvid synopsis
corkboard-synopsis-modal-title = Synopsis
corkboard-grid-keys = Trykk { $edit } for å redigere kortets synopsis.
corkboard-card-synopsis-hint = { $exit } går tilbake til kortet.
corkboard-badge-scene = Scene
corkboard-badge-chapter = Kapittel
corkboard-badge-part = Del
corkboard-badge-book = Bok
corkboard-badge-note = Notat
corkboard-badge-folder = Mappe
corkboard-badge-paratext = Paratekst
corkboard-badge-text = Tekst
corkboard-badge-end = Slutt
settings-group-corkboard-layout = Oppsett
settings-group-corkboard-cards = Kort
corkboard-show-word-count = Vis antall ord på kortene
text-heading = Tekst
no-content = Dette elementet har ikke noe redigerbart innhold.
untitled = Uten tittel
placeholder-title = Tittel…
title-field-title = Tittel
title-field-subtitle = Undertittel
title-field-chapter = Kapitteltittel
title-field-name = Navn
placeholder-subtitle = Undertittel…
placeholder-chapter-title = Kapitteltittel…
split-editor = Del redigeringsruten
close-split-view = Lukk delt visning
drop-open-here = Åpne her
drop-open-to-side = Åpne ved siden av

segment-bar = Visninger
segment-chapter = Kapittel
segment-part = Del
segment-book = Bok
segment-pace = Tempo
segment-notes = Notater
segment-story-bible = Historiebibel
segment-gallery = Galleri
segment-note-own = Notat
segment-note-details = Detaljer
segment-note-in-prose = I teksten
pace-placeholder = Tempoplanleggeren vises her.
pace-empty-title = Planlegg denne bokens tempo
pace-empty-body = Sett et ordmål og en frist, så regner Skribisto ut hvor mye du må skrive per dag for å nå det.
pace-start-planning = Begynn å planlegge
pace-section-schedule = Plan
pace-section-progress = Fremdrift
pace-advancement = Framgang
pace-goal = Ordmål
pace-deadline = Frist
pace-active = Tempo aktivt
pace-day-mon = Man
pace-day-tue = Tir
pace-day-wed = Ons
pace-day-thu = Tor
pace-day-fri = Fre
pace-day-sat = Lør
pace-day-sun = Søn
pace-card-written = ord skrevet
pace-card-of-goal = av målet
pace-card-rate = ord / skrivedag
pace-card-days-left = skrivedager igjen
pace-card-streak = dager på rad
pace-card-ahead = ord foran tempoet
pace-card-behind = ord bak tempoet
pace-charts-empty = Fremdriftsdiagrammer vises her når antall ord er registrert ved en lagring.
pace-chart-progression = Ord skrevet mot mål
pace-chart-words-per-day = Ord per dag
pace-series-actual = Faktisk
pace-series-target = Mål
pace-series-words-per-day = Ord/dag
pace-daily-target-line = Jevnt tempo: { $count ->
    [one] { $count } ord/dag
   *[other] { $count } ord/dag
}
pace-section-holidays = Fridager
pace-section-milestones = Milepæler
pace-holidays-none = Ingen fridager. Alle planlagte dager teller.
pace-holiday-label = Navn på fridag
pace-add-holiday = Legg til
pace-remove = Fjern
pace-milestones-none = Ingen milepæler ennå. Sett en på en del eller et kapittel i inspektøren.
full-chapter = Hele kapittelet
full-part = Hele delen
full-book = Hele boken
full-synopsis = Hele synopsisen
stream-read-as-exported = Les som eksportert
stream-read-as-exported-tip = Viser boka slik leseren din får den, i eksportstilen som er valgt ved siden av denne bryteren: bare det som er med i eksporter, med for- og ettersider, mottoer og overskriftene eksporten skriver ut. Sider og skrifter vises ikke. Teksten kan fortsatt redigeres; status, etiketter og handlinger på elementer er skjult.
stream-reading-style = Eksportstil
stream-not-exported = Eksporteres ikke
stream-levels-shown = Viste nivåer
stream-show-everything = Vis alt
stream-show-down-to-chapters = Vis ned til kapitler
stream-show-parts-only = Vis bare deler
stream-hidden-scenes = Scenene er skjult
stream-hidden-chapters-and-scenes = Kapitler og scener er skjult
stream-hidden-locked = Tillegging, flytting, sammenslåing og deling er slått av til alt vises.
rename = Gi nytt navn
set-label = Sett etikett
insert-scene = Sett inn scene
insert-chapter = Sett inn kapittel
insert-note = Sett inn notat
insert-paratext = Sett inn paratekst
insert-book = Sett inn bok
split-scene = Del scene
move-up = Flytt opp
move-down = Flytt ned
merge-with-previous = Slå sammen med forrige
move-to-trash = Flytt til papirkurven
rename-chapter = Gi kapittelet nytt navn
add-scene = Legg til ny scene
add-chapter = Legg til nytt kapittel
new-scene-title = Ny scene
menu-cut = Klipp ut
menu-copy = Kopier
menu-paste = Lim inn
menu-paste-unformatted = Lim inn uten formatering
menu-select-all = Merk alt
format-bold = Fet
format-italic = Kursiv
format-underline = Understreket
format-strikethrough = Gjennomstreket

binder = Perm
no-work = Ingen prosjekter lastet inn
no-recent-works = Ingen nylige prosjekter
switcher-open-section = Åpent nå
switcher-recent-section = Nylig
switcher-this-window = dette vinduet
open-project-title = Åpne prosjekt
open-project-question = Hvordan vil du åpne «{ $title }»?
open-in-new-window = Åpne i nytt vindu
open-here = Åpne her

binder-all = Alle permer
binder-show-all = Vis alle permer
binder-new = Ny perm…
binder-default-name = Ny perm
binder-create-refused = Ingenting ble opprettet: den typen element hører ikke hjemme der.
binder-item-count = { $count ->
    [one] { $count } element
   *[other] { $count } elementer
}
binder-search-placeholder = Filtrer disposisjonen…
binder-search-label = Filtrer disposisjonen
binder-search-scope = Søk i alle permer
binder-trash-confirm-title = Vil du flytte permen til papirkurven?
binder-trash-confirm-text = «{ $name }» og alle elementene i den flyttes til papirkurven.

dialog-rename = Gi nytt navn
dialog-new-binder = Ny perm
dialog-set-label = Sett etikett
close-work-question = Vil du lagre endringene før prosjektet lukkes?
quit-question = Vil du lagre endringene før du avslutter?
quit-save-work-question = Vil du lagre endringene i { $title } før du avslutter?
unsaved-changes = Prosjektet har ulagrede endringer.
new-work-unsaved-question = Vil du lagre endringene før du oppretter et nytt prosjekt?
open-work-unsaved-question = Vil du lagre endringene før du åpner et annet prosjekt?
switch-backup-discard-title = Vil du forkaste endringene i denne sikkerhetskopien?
switch-backup-discard-text = Endringer i en sikkerhetskopi kan ikke lagres i den. Bruk Lagre som eller Gjenopprett for å beholde dem, eller forkast dem og åpne det andre prosjektet.
save-not-started = Prosjektet kunne ikke lagres.
save-failed-quit-title = Vil du avslutte uten å lagre { $title }?
save-failed-close-title = Vil du lukke { $title } uten å lagre?
save-failed-switch-title = Vil du forlate { $title } uten å lagre?
save-failed-text = { $title } kunne ikke lagres. Disken kan være full eller skrivebeskyttet, eller en nettverksstasjon eller USB-minnepinne kan ha blitt koblet fra.
save-failed-consequence = Uten å lagre går endringene siden siste vellykkede lagring tapt. Avbryt holder prosjektet åpent med alle endringene, så du kan prøve igjen eller beholde dem et annet sted med Lagre som.
save-failed-quit = Avslutt uten å lagre
save-failed-close = Lukk uten å lagre
save-failed-switch = Fortsett uten å lagre

could-not-open-work = Kunne ikke åpne «{ $file }»
could-not-open-work-too-new = «{ $file }» krever en nyere Skribisto
could-not-open-work-too-new-detail = Lagret med Skribisto-format { $written_by }. Det trengs format { $requires } eller nyere for å åpne det, og denne versjonen støtter opptil format { $supported }. Oppdater Skribisto for å åpne det.
one-file-named-as-list = { $path } er et helt prosjekt i én fil, under et navn Skribisto forbeholder listen i et prosjekt som er lagret som mappe. Ingenting i den er tapt: gi filen et nytt navn, for eksempel { $example }, og åpne den deretter.
could-not-open-work-importing = «{ $file }» skrives av en import
could-not-open-work-importing-detail = En import skriver over dette prosjektet og er ikke ferdig. Åpne det når importen er ferdig: åpner du det nå, viser det prosjektet importen erstatter, og neste lagring ville skrive det prosjektet tilbake over importen.
could-not-open-example = Kunne ikke åpne eksemplet: { $error }
could-not-open-link = Kunne ikke åpne { $url }: { $error }
could-not-create-work = Kunne ikke opprette prosjekt: { $error }
saving-as-file = Lagrer som { $target }…
saving-as-folder = Lagrer som { $target }/…
save-as-folder-taken = Mappen { $folder } inneholder allerede et annet prosjekt eller andre filer. Velg en annen mappe.
saved-as = Lagret til { $target }
save-error = Kunne ikke lagre: { $error }
save-flush-failed = Lagringen ble fullført, men disse dokumentene kunne ikke sendes med og er fortsatt ulagret: { $titles } ({ $error })
backup-error = Kunne ikke sikkerhetskopiere: { $error }
backing-up = Sikkerhetskopierer…
backup-nothing-open = Ingen prosjekter er åpne for sikkerhetskopiering.
backup-already-running = En sikkerhetskopi er allerede i gang.
backup-complete = Sikkerhetskopiering fullført ({ $ok } lagret, { $skipped } allerede oppdatert)
backup-partial = Sikkerhetskopiering ferdig: { $ok } lagret, { $failed ->
    [one] { $failed } lagringssted mislyktes
   *[other] { $failed } lagringssteder mislyktes
}
backup-no-destination-title = Ingen plassering for sikkerhetskopi er tilgjengelig
backup-no-destination-text = Ingen av de konfigurerte lagringsstedene for sikkerhetskopier kan nås (for eksempel kan en ekstern disk være koblet fra). Koble den til og prøv igjen, eller avslutt uten å sikkerhetskopiere.
backup-failed-close-title = Sikkerhetskopien kunne ikke lagres
backup-failed-close-text = Ingen sikkerhetskopi kunne skrives før lukking. Alle lagringssteder mislyktes (disken kan være fjernet, full eller skrivebeskyttet). Rett opp feilen og prøv igjen, eller avslutt uten å sikkerhetskopiere.
backup-failed-close-error-text = Ingen sikkerhetskopi kunne skrives før lukking: { $error }. Rett opp feilen og prøv igjen, eller avslutt uten å sikkerhetskopiere.
backup-no-result = Sikkerhetskopieringen ble avsluttet uten å si om den laget en kopi. Se i listen over sikkerhetskopier om det har kommet en ny.

backup-choice-title = Sikkerhetskopifil
backup-choice-heading = Du har åpnet en sikkerhetskopi
backup-choice-subtitle = Dette er en sikkerhetskopi av et prosjekt fra et bestemt tidspunkt.
backup-choice-subtitle-dated = Sikkerhetskopi tatt { $date }.
backup-choice-body = Du kan åpne den og redigere fritt, men endringer kan bare tas vare på med Lagre som. Den opprinnelige prosjektfilen røres ikke. Eller du kan gjenopprette dette prosjektet til nøyaktig denne sikkerhetskopien.
backup-choice-open = Åpne sikkerhetskopien
backup-choice-restore = Gjenopprett dette prosjektet til dette tidspunktet…
backup-choice-not-a-backup = Nei, åpne den på vanlig måte
backup-banner-title = Sikkerhetskopi: endringer kan ikke lagres her
backup-banner-description = Bruk Lagre som for å beholde endringene i en ny fil, eller Gjenopprett for å erstatte det opprinnelige prosjektet med denne sikkerhetskopien.
backup-banner-restore = Gjenopprett…
backup-banner-save-as = Lagre som…
backup-restore-original-missing = Finner ikke det opprinnelige prosjektet som skal gjenopprettes. Bruk Lagre som for å beholde denne sikkerhetskopien som et nytt prosjekt i stedet.
backup-restore-close-elsewhere-title = Prosjektet er åpent i et annet vindu
backup-restore-close-elsewhere-text = Prosjektet du gjenoppretter over, er åpent i et annet vindu. Lukk det der først, og prøv deretter igjen.
backup-restore-focus-window = Gå til det vinduet
backup-restore-confirm-title = Vil du gjenopprette denne sikkerhetskopien?
backup-restore-confirm-text = Den gjeldende versjonen av prosjektet kopieres til side som en sikkerhetskopi før den erstattes med denne.
backup-restore-confirm-ok = Gjenopprett
backup-restore-error = Kunne ikke gjenopprette: { $error }
backup-restored-ok = Prosjektet er gjenopprettet.
backup-restored-with-safety = Prosjektet er gjenopprettet. Den forrige versjonen ble lagret i { $path }.
close-backup-discard-title = Vil du forkaste endringene i denne sikkerhetskopien?
close-backup-discard-text = Endringer i en sikkerhetskopi kan ikke lagres i den. Bruk Lagre som for å beholde dem, eller forkast dem og lukk.
quit-backup-discard-title = Vil du forkaste endringene og avslutte?
quit-backup-discard-work-question = Vil du forkaste endringene i { $title } og avslutte?
quit-backup-discard-text = Endringer i en sikkerhetskopi kan ikke lagres i den. Bruk Lagre som for å beholde dem, eller forkast dem og avslutt.
backup-nudge-text = Ingen sikkerhetskopiering er satt opp for dette prosjektet.
backup-nudge-action = Sett opp sikkerhetskopiering…

menu-backups-list = Sikkerhets&kopier…
backups-title = Sikkerhetskopier
backups-loading = Leter etter sikkerhetskopier…
backups-empty = Fant ingen sikkerhetskopier for dette prosjektet ennå.
backups-open = Åpne
backups-reveal = Vis i mappe
backups-delete = Slett denne sikkerhetskopien
backups-delete-confirm-title = Vil du slette denne sikkerhetskopien?
backups-delete-confirm-text = «{ $name }» slettes permanent. Dette kan ikke angres.
backups-delete-error = Kunne ikke slette sikkerhetskopien: { $error }
backups-refresh = Oppdater
backups-close = Lukk

settings-page-backup = Standard for sikkerhetskopiering
settings-page-work-backup = Sikkerhetskopier
settings-backup-general-title = Standardinnstillinger for sikkerhetskopiering
settings-backup-work-title = Sikkerhetskopier for dette prosjektet
settings-backup-inherit = Bruk de generelle innstillingene for sikkerhetskopiering
settings-backup-inheriting = Dette prosjektet bruker de generelle innstillingene for sikkerhetskopiering.
settings-backup-none-hint = Ingen automatisk sikkerhetskopiering er satt opp (alle utløsere er av).
settings-backup-last = Siste sikkerhetskopi: { $date }
settings-backup-last-never = Ingen sikkerhetskopier ennå.
settings-backup-open-list = Åpne listen over sikkerhetskopier…
settings-backup-triggers = Når det skal sikkerhetskopieres
settings-backup-on-close = Sikkerhetskopier når prosjektet lukkes
settings-backup-on-open = Sikkerhetskopier når prosjektet åpnes
settings-backup-periodic = Sikkerhetskopier jevnlig
settings-backup-interval-length = Intervall
settings-backup-destinations = Lagringssteder for sikkerhetskopier
settings-backup-default-location = Standard plassering
settings-backup-usage-since = { $count ->
    [one] { $count } sikkerhetskopi · { $size } · eldste { $oldest }
   *[other] { $count } sikkerhetskopier · { $size } · eldste { $oldest }
}
settings-backup-usage = { $count ->
    [one] { $count } sikkerhetskopi · { $size }
   *[other] { $count } sikkerhetskopier · { $size }
}
settings-backup-usage-empty = Ingenting lagret her ennå
settings-backup-usage-measuring = Måler…
settings-backup-reveal-root = Vis mappe
settings-backup-dest-none = Ingen lagringssteder. Sikkerhetskopier lagres ved siden av prosjektet.
settings-backup-dest-remove = Fjern
settings-backup-dest-add = Legg til mappe…
settings-backup-dest-refresh = Oppdater
settings-backup-retention = Hvor mange som skal beholdes
settings-backup-retention-tiered = Trinnvis
settings-backup-retention-keep-n = Behold de siste N
settings-backup-retention-tip = Hvordan gamle sikkerhetskopier ryddes bort.
settings-backup-retention-tip-more = Trinnvis beholder én sikkerhetskopi per time det siste døgnet, per dag den siste uken, per uke den siste måneden og per måned utover det, så nylig historikk er tett og eldre historikk tynnes ut. «Behold de siste N» beholder ganske enkelt de N nyeste kopiene. I begge modusene beholdes alltid de nyeste kopiene (minimumet nedenfor).
settings-backup-gfs-hourly = Hver time (siste 24 t)
settings-backup-gfs-daily = Daglig (siste uke)
settings-backup-gfs-weekly = Ukentlig (siste måned)
settings-backup-gfs-monthly = Månedlig
settings-backup-keep-n = Antall som beholdes
settings-backup-min-keep = Behold alltid minst
settings-backup-dedup = Hopp over sikkerhetskopiering når ingenting er endret

new-work-title = Nytt prosjekt
new-work-close = Lukk
new-work-name = Prosjektnavn
new-work-name-placeholder = Uten tittel
new-work-author = Forfatter
new-work-author-placeholder = Valgfritt
new-work-format = Format
new-work-single-file = Enkeltfil
new-work-bundle = Mappe
new-work-convert-later = Du kan konvertere mellom formater senere.
new-work-location = Plassering
new-work-will-create = Oppretter
new-work-language = Standardspråk
new-work-language-hint = Brukes på nye tekster og i stavekontrollen. Hver tekst kan settes til et annet språk.
new-work-template = Mal
new-work-template-none = Ingen
new-work-template-empty-novel = Tom roman
new-work-template-light-novel = Light novel
new-work-template-novel = Roman
new-work-template-novel-in-parts = Roman i deler
new-work-template-notebook = Notatbok
new-work-cancel = Avbryt
new-work-create = Opprett prosjekt
new-work-step-details = Detaljer
new-work-step-language = Språk og struktur
new-work-step-template = Mal
new-work-step-starters = Organisering
new-work-back = Tilbake
new-work-next = Neste
new-work-documents-title = Nytt prosjekt fra dokumenter
new-work-step-import = Importer
new-work-create-and-import = Opprett og importer…
new-work-documents-next-title = Dokumentene dine kommer etterpå
new-work-documents-next-body = Når prosjektet opprettes, åpnes importveiviseren over det. Der velger du dokumentene, ser over strukturen Skribisto leser ut av dem, og velger hvor de skal havne. Ingenting skrives inn i prosjektet før du bekrefter det der.
new-work-documents-no-template = Dette prosjektet starter tomt med vilje: ingen mal, så de importerte dokumentene er det eneste som er i det.
new-work-documents-chapter-scene-hint = Gjelder kapitlene importen oppretter. Du kan endre dette senere i prosjektets innstillinger.
new-work-single-file-desc = Ett .skrib-arkiv (zip). Lett å flytte og lett å sikkerhetskopiere.
new-work-bundle-desc = En mappe med alle tekster og ressurser. Bedre egnet for versjonskontroll.
new-work-template-none-count = tom perm
new-work-template-empty-novel-count = 1 kapittel
new-work-template-light-novel-count = 15 kapitler
new-work-template-novel-count = 20 kapitler
new-work-template-novel-in-parts-count = 3 deler, 24 kapitler
new-work-template-notebook-count = frie notater
new-work-chapter-scene = Flate kapitler
new-work-chapter-scene-tip = Hvert kapittel er ett enkelt element du skriver rett inn i, uten scener under. La dette være av for det klassiske oppsettet, der et kapittel er en mappe: du skriver rett inn i den også, men den kan i tillegg inneholde scener.
new-work-chapter-scene-tip-more = Du skriver i et kapittel uansett. Den eneste forskjellen er om det kan *inneholde* scener. Skribistos permtre er bare til organisering, så begge oppsettene kompileres til den samme boken. Du kan blande dem fritt, og Konverter til gjør om et kapittel mellom de to uten å miste et eneste ord.
new-work-name-required = Skriv inn et navn på prosjektet
new-work-name-invalid = Dette navnet har ingen brukbare tegn
new-work-location-required = Velg en plassering
new-work-location-missing = Denne mappen finnes ikke
new-work-location-not-folder = Denne banen er ikke en mappe
new-work-location-readonly = Denne mappen er ikke skrivbar
new-work-target-exists = Det finnes allerede et prosjekt med dette navnet i denne mappen. Du blir spurt før det erstattes når prosjektet opprettes
new-work-target-is-folder = Det finnes allerede en mappe med dette navnet på denne plasseringen. Velg et annet navn
new-work-overwrite-title = Vil du erstatte det eksisterende prosjektet?
new-work-overwrite-text = «{ $name }» finnes allerede i denne mappen. Vil du erstatte det med det nye prosjektet?
new-work-target-open-title = Dette prosjektet er åpent
new-work-target-open-text = «{ $name }» er åpent i Skribisto. Et nytt prosjekt på samme sted ville erstatte prosjektet du arbeider med, og neste lagring ville skrive det prosjektet tilbake over det nye. Velg et annet navn eller en annen mappe, eller lukk prosjektet først.
target-importing-title = En import skriver dette prosjektet
target-importing-text = En import skriver fortsatt «{ $name }». Vent til den er ferdig, eller velg et annet navn.
backup-restore-importing-text = En import skriver fortsatt «{ $name }», prosjektet denne sikkerhetskopien ville bli gjenopprettet over. Gjenopprett sikkerhetskopien når importen er ferdig.

new-work-manuscript = Manus
new-work-notes = Notater
new-work-research = Research
new-work-notebook = Notatbok
new-work-note = Notat
new-work-front-matter = Fortekst
new-work-back-matter = Ettertekst
new-work-paratext = Bokstruktur
new-work-paratext-none = Ingen struktur
new-work-paratext-hint = For- og etterteksten en tradisjon åpner og avslutter en bok med. Du kan flytte, gi nytt navn til eller slette hva som helst av det etterpå.
new-work-tags = Stikkord
new-work-tags-none = Ingen stikkord
new-work-tags-hint = Et utgangspunkt for å merke personer, steder og resten med stikkord. Valgfritt, og alle stikkord kan få nytt navn, ny farge eller slettes etterpå.
new-work-tags-contents = Stikkord: { $names }
new-work-contents-separator = {", "}
new-work-note-templates = Notatmaler
new-work-note-templates-none = Ingen maler
new-work-note-templates-hint = Formen et notat i historiebibelen starter med. Valgfritt, og alle maler kan redigeres eller slettes etterpå.
new-work-note-templates-contents = Maler: { $names }
new-work-characters = Personer
new-work-places = Steder

import-plume-title = Importer Plume Creator-prosjekt
import-plume-source = Plume-prosjekt
import-plume-source-hint = Velg en .plume- eller .plume_backup-fil (alle versjoner av Plume Creator).
import-plume-trash-warning = ⚠ Elementer i papirkurven eller slettede elementer overføres ikke.
import-plume-source-required = Velg en Plume-prosjektfil
import-plume-source-missing = Denne filen finnes ikke
import-plume-source-not-file = Denne banen er ikke en fil
import-plume-manuscript-binder = Manus
import-plume-story-bible-binder = Historiebibel
import-plume-content-of = { $name } (tekst)
import-plume-progress-title = Importerer Plume-prosjekt…
import-plume-done = Importerte { $imported ->
    [one] { $imported } element.
   *[other] { $imported } elementer.
} { $skipped ->
    [one] { $skipped } element fra papirkurven ble ikke overført.
   *[other] { $skipped } elementer fra papirkurven ble ikke overført.
}
import-plume-nested-too-deep = Prosjektet ble ikke importert: delen «{ $part }» er nestet mer enn { $limit } nivåer dypt. Ingen Plume Creator-prosjekter kommer i nærheten av det, og å lese det kunne få Skribisto til å krasje. Ingenting ble skrevet.
import-plume-declares-entities = Prosjektet ble ikke importert: delen «{ $part }» deklarerer XML-entiteter, noe ingen Plume Creator-prosjekter gjør. Å utvide dem kunne kreve mer minne enn datamaskinen har, og få Skribisto til å krasje. Ingenting ble skrevet.
import-plume-no-outline = Denne filen er et komprimert arkiv, men ikke et Plume Creator-prosjekt: den har ingen disposisjon. Ingenting ble skrevet.
import-plume-empty-outline = Disposisjonsfilen i dette Plume Creator-prosjektet er tom, så det er ingenting å importere. Ingenting ble skrevet.
import-plume-wrong-document = Dette er ikke et Plume Creator-prosjekt: delen «{ $part }» er et «{ $tag }»-dokument. Ingenting ble skrevet.
import-plume-too-new = Delen «{ $part }» i dette prosjektet ble skrevet av en nyere Plume Creator (versjon { $version }) enn Skribisto kan lese (opptil { $supported }). Ingenting ble skrevet.

import-manuskript-title = Importer Manuskript-prosjekt
import-manuskript-source = Manuskript-prosjekt
import-manuskript-source-hint = Velg .msk-filen eller prosjektmappen (alle versjoner av Manuskript).
import-manuskript-source-file = Velg fil…
import-manuskript-source-folder = Velg mappe…
import-manuskript-source-required = Velg et Manuskript-prosjekt
import-manuskript-source-missing = Denne filen eller mappen finnes ikke
import-manuskript-manuscript-binder = Manus
import-manuskript-story-bible-binder = Historiebibel
import-manuskript-characters-group = Personer
import-manuskript-world-group = Verden
import-manuskript-plots-group = Handlingslinjer
import-manuskript-project-info-note = Prosjektinformasjon
import-manuskript-summary-note = Sammendrag
import-manuskript-importance-minor = Mindre viktig
import-manuskript-importance-secondary = Sekundær
import-manuskript-importance-main = Hoved
import-manuskript-progress-title = Importerer Manuskript-prosjekt…
import-manuskript-done = { $imported ->
    [one] { $imported } element importert.
   *[other] { $imported } elementer importert.
} { $revisions ->
    [0] { "" }
    [one] { $revisions } tidligere versjon fulgte med.
   *[other] { $revisions } tidligere versjoner fulgte med.
}
import-manuskript-nested-too-deep = Prosjektet ble ikke importert: filen «{ $part }» er nestet mer enn { $limit } nivåer dypt. Ingen Manuskript-prosjekter kommer i nærheten av det, og å lese den kunne få Skribisto til å krasje. Ingenting ble skrevet.
import-manuskript-folders-too-deep = Prosjektet ble ikke importert: en av filene ligger mer enn { $limit } mapper dypt. Ingen Manuskript-prosjekter kommer i nærheten av det, og å lese den kunne få Skribisto til å krasje. Ingenting ble skrevet.
import-manuskript-declares-entities = Prosjektet ble ikke importert: filen «{ $part }» deklarerer XML-entiteter, noe ingen Manuskript-prosjekter gjør. Å utvide dem kunne kreve mer minne enn datamaskinen har, og få Skribisto til å krasje. Ingenting ble skrevet.
import-manuskript-not-a-project-file = «{ $file }» er verken et Manuskript-prosjektarkiv eller den lille .msk-filen som peker på en prosjektmappe. Ingenting ble skrevet.
import-manuskript-folder-missing = «{ $stub }» peker på en prosjektmappe kalt «{ $folder }» ved siden av seg, og den mappen finnes ikke der. Et Manuskript-prosjekt i mappemodus består av begge, og de må flyttes sammen. Ingenting ble skrevet.
import-manuskript-not-a-project = Dette ser ikke ut som et Manuskript-prosjekt: det har verken Manuskript-markør eller disposisjon. Ingenting ble skrevet.
import-manuskript-format-too-new = Dette prosjektet er i Manuskript-format { $version }, nyere enn Skribisto kan lese (opptil { $supported }). Ingenting ble skrevet.
import-manuskript-too-many-files = Prosjektet ble ikke importert: det inneholder mer enn { $limit } filer, langt flere enn noe Manuskript-prosjekt. Ingenting ble skrevet.
import-manuskript-too-large = Prosjektet ble ikke importert: det er større enn de { $limit } MB Skribisto leser fra et Manuskript-prosjekt. Ingenting ble skrevet.
project-import-close = Lukk
project-import-location = Målmappe
project-import-location-title = Velg en målmappe
project-import-name = Filnavn
project-import-name-placeholder = Prosjektnavn
project-import-will-create = Vil opprette
project-import-cancel = Avbryt
project-import-import = Importer
project-import-location-required = Velg en målmappe
project-import-location-missing = Denne mappen finnes ikke
project-import-location-not-folder = Denne banen er ikke en mappe
project-import-location-readonly = Denne mappen er ikke skrivbar
project-import-name-required = Skriv inn et filnavn
project-import-name-exists = Det finnes allerede en fil med dette navnet her. Du blir bedt om å bekrefte overskriving ved import
project-import-name-is-folder = Det finnes allerede en mappe med dette navnet her, kanskje et prosjekt som er lagret som mappe. En import kan ikke erstatte den: velg et annet navn
project-import-overwrite-title = Vil du erstatte den eksisterende filen?
project-import-overwrite-text = «{ $name }» finnes allerede. Vil du erstatte den med det importerte prosjektet?
project-import-busy-title = Et annet prosjekt importeres
project-import-busy-text = Prosjekter importeres ett om gangen. Vent til importen som pågår, er ferdig, eller avbryt den, og start deretter denne på nytt.
project-import-progress-announcement = { $title } { $phase }
project-import-stopping = Stopper importen…
project-import-cancelled = Importen ble avbrutt
project-import-open-now = Åpne nå
project-import-details = Detaljer
project-import-report = { $count ->
    [one] 1 ting å vite om denne importen
   *[other] { $count } ting å vite om denne importen
}
project-import-report-title = Om denne importen
project-import-error-title = Kunne ikke importere prosjektet
project-import-failed-cancelled = Importen ble avbrutt. Ingenting ble skrevet.
project-import-failed-target-exists = «{ $file }» finnes allerede, og importen hadde ikke lov til å erstatte den. Ingenting ble skrevet.
project-import-failed-target-folder = «{ $file }» er en mappe, kanskje et prosjekt som er lagret som mappe, og en import kan ikke erstatte den. Velg et annet navn. Ingenting ble skrevet.
project-import-failed-not-written = «{ $file }» kunne ikke skrives i «{ $folder }» ({ $reason }). Ingenting ble skrevet.
project-import-failed-disk-full = Det er ikke nok ledig plass i «{ $folder }» til å skrive «{ $file }». Frigjør litt plass der, og importer deretter på nytt. Ingenting ble skrevet.
project-import-failed-source-missing = «{ $file }» finnes ikke lenger. Ingenting ble skrevet.
project-import-failed-unreadable = Skribisto kunne ikke lese «{ $file }» ({ $reason }). Ingenting ble skrevet.
project-import-failed-archive-damaged = «{ $file }» er en komprimert fil som ikke kunne leses, sannsynligvis fordi den er skadet ({ $reason }). Ingenting ble skrevet.
project-import-failed-archive-entries = Prosjektet ble ikke importert: arkivet oppgir { $entries ->
    [one] { $entries } fil
   *[other] { $entries } filer
}, flere enn de { $limit } et prosjekt kan inneholde, noe bare en fil laget for å bruke opp minnet gjør. Ingenting ble skrevet.
project-import-failed-archive-member = Prosjektet ble ikke importert: delen «{ $part }» pakkes ut til mer enn { $limit } MB, noe bare en fil laget for å bruke opp minnet gjør. Ingenting ble skrevet.
project-import-failed-archive-size = Prosjektet ble ikke importert: det pakkes ut til mer enn { $limit } MB, noe bare en fil laget for å bruke opp minnet gjør. Ingenting ble skrevet.
project-import-failed-nested = Prosjektet ble ikke importert: delen «{ $part }» er nestet mer enn { $limit } nivåer dypt, og å lese den kunne få Skribisto til å krasje. Ingenting ble skrevet.
project-import-failed-entities = Prosjektet ble ikke importert: delen «{ $part }» deklarerer XML-entiteter. Å utvide dem kunne kreve mer minne enn datamaskinen har, og få Skribisto til å krasje. Ingenting ble skrevet.
project-import-failed-folders = Prosjektet ble ikke importert: en av filene ligger mer enn { $limit } mapper dypt, og å lese den kunne få Skribisto til å krasje. Ingenting ble skrevet.
project-import-failed-malformed = Prosjektet ble ikke importert: delen «{ $part }» er skadet og kan ikke leses ({ $reason }). Ingenting ble skrevet.
project-import-failed-scrivener-refused = Skribisto kan ikke importere dette Scrivener-prosjektet. Ingenting ble skrevet.
project-import-failed-scrivener-question = Scrivener-prosjektet stiller et spørsmål som gjennomgangen ikke besvarte. Start importen av det på nytt, svar på spørsmålet, og importer deretter. Ingenting ble skrevet.
project-import-failed-scrivener-not-accepted = Før Scrivener-prosjektet kan importeres, må du krysse av i en boks på trinnet Prosjekt, og det ble ikke krysset av. Start importen av det på nytt, kryss av i boksen, og importer deretter. Ingenting ble skrevet.
project-import-failed-scrivener-changed = Scrivener-prosjektet ble endret etter at du gikk gjennom det. Start importen av det på nytt, gå gjennom det igjen, og importer deretter. Ingenting ble skrevet.
project-import-failed-internal = Importen stoppet på en feil Skribisto ikke ventet: { $detail }

import-target-open-title = Dette prosjektet er åpent
import-target-open-text = «{ $name }» er åpent i Skribisto. Å importere over det ville erstatte prosjektet du arbeider med, og neste lagring ville skrive det prosjektet tilbake over importen. Velg et annet filnavn, eller lukk prosjektet først.
import-warnings-announcement = { $result } { $notice }.
quit-import-running-title = En import pågår fortsatt
quit-import-running-text = Skribisto importerer fortsatt «{ $name }». Hvis du avslutter nå, stoppes importen: ingenting skrives, og prosjektet du importerer fra, blir værende som det var.
quit-import-stop = Stopp importen og avslutt

## Import a Scrivener project: the wizard
import-scrivener-title = Importer et Scrivener-prosjekt
import-scrivener-step-project = Prosjekt
import-scrivener-step-review = Gjennomgang
import-scrivener-step-save = Lagre
import-scrivener-back = Tilbake
import-scrivener-next = Neste
import-scrivener-import = Importer
import-scrivener-cancel = Avbryt
import-scrivener-help = Hjelp
import-scrivener-drop-title = Slipp et Scrivener-prosjekt her
import-scrivener-drop-hint = Et .scriv-prosjekt, .scrivx-filen inni det, en sikkerhetskopi i .zip eller en .scrivtemplate
import-scrivener-source = Scrivener-prosjekt
import-scrivener-source-placeholder = Bane til prosjektet
import-scrivener-choose-file = Velg en fil…
import-scrivener-choose-folder = Velg en mappe…
import-scrivener-source-hint = Velg prosjektets .scriv-mappe, eller åpne den og velg .scrivx-filen inni. En sikkerhetskopi i .zip fungerer også.
import-scrivener-source-hint-mac = Hvis prosjektet vises som én fil, bruker du «Velg en fil…». Hvis det vises som en mappe, bruker du «Velg en mappe…». En sikkerhetskopi i .zip fungerer også.
import-scrivener-dialog-file-title = Velg et Scrivener-prosjekt
import-scrivener-dialog-folder-title = Velg en Scrivener-prosjektmappe
import-scrivener-dialog-filter = Scrivener-prosjekt
import-scrivener-source-missing = Det finnes ingenting på denne banen
import-scrivener-source-unreadable-name = Dette navnet kan ikke leses. Gi prosjektet nytt navn i filbehandleren, og velg det deretter på nytt.
import-scrivener-empty-hint = Velg et prosjekt for å se hva Skribisto finner i det.
import-scrivener-reading = Leser prosjektet…
import-scrivener-stop-reading = Stopp lesingen
import-scrivener-read-failed = Prosjektet kunne ikke leses
import-scrivener-read-failed-body = Noe gikk galt under lesingen. Velg «Les prosjektet på nytt» for å prøve en gang til, eller «Detaljer» for å se hva som gikk galt.
import-scrivener-details = Detaljer
import-scrivener-check-again = Les prosjektet på nytt
import-scrivener-refusal-unknown-title = Dette prosjektet kan ikke importeres
import-scrivener-refusal-unknown-body = Skribisto vet ikke hvordan det skal overføres. Detaljene oppgir grunnen.
import-scrivener-made-with-mac = Sist lagret av Scrivener { $version } for macOS
import-scrivener-made-with-windows = Sist lagret av Scrivener { $version } for Windows
import-scrivener-made-with-linux = Sist lagret av Scrivener { $version } for Linux
import-scrivener-made-with-ios = Sist lagret av Scrivener { $version } for iPhone og iPad
import-scrivener-made-with-version = Sist lagret av Scrivener { $version }
import-scrivener-made-with-unknown = Scrivener-prosjekt, format { $format }
import-scrivener-saved-on = Lagret { $date } på «{ $device }»
import-scrivener-saved-on-no-device = Lagret { $date }
import-scrivener-card-counts = { $documents ->
    [one] 1 dokument
   *[other] { $documents } dokumenter
}, { $manuscript } av dem i manuset
import-scrivener-review-hint = Slik vil permen din bli overført. Ingenting skrives før du importerer, og mange elementer kan bytte type etterpå i permen, med Konverter til.
import-scrivener-choices-structure = Nivåer
import-scrivener-top-level = Mapper på øverste nivå
import-scrivener-choices-text = Tekst
import-scrivener-choice-containers = Mapper på nivå { $depth }
import-scrivener-choice-texts = Dokumenter på nivå { $depth }
import-scrivener-choice-count = { $count ->
    [one] 1 element
   *[other] { $count } elementer
}
import-scrivener-choice-count-example = { $count ->
    [1] 1 element: «{ $example }»
   *[other] { $count } elementer, for eksempel «{ $example }»
}
import-scrivener-rung-part = Deler
import-scrivener-rung-chapter = Kapitler
import-scrivener-rung-plain = Vanlige mapper
import-scrivener-texts-scenes = Scener
import-scrivener-texts-chapters = Kapitler
import-scrivener-choice-books = Bøker i manuset
import-scrivener-books-one = Én bok
import-scrivener-books-several = Én bok per mappe
import-scrivener-choice-split = { $count ->
    [1] Del opp «{ $title }» ved overskriften
   *[other] Del opp «{ $title }» ved de { $count } overskriftene
}
import-scrivener-root-items = { $count ->
    [one] 1 element
   *[other] { $count } elementer
}
import-scrivener-root-items-manuscript = { $count ->
    [one] 1 element. Denne mappen ser ut som manus.
   *[other] { $count } elementer. Denne mappen ser ut som manus.
}
import-scrivener-dest-notes = Notater
import-scrivener-dest-story-bible = Historiebibel
import-scrivener-dest-manuscript = En annen bok
import-scrivener-dest-leave-out = Utelat
import-scrivener-choice-trash = { $count ->
    [one] Ta med papirkurven (1 element)
   *[other] Ta med papirkurven ({ $count } elementer)
}
import-scrivener-trash-detail = { $count ->
    [0] Ingen av dem inneholder tekst.
    [one] 1 av dem inneholder tekst.
   *[other] { $count } av dem inneholder tekst.
}
import-scrivener-choice-blank-lines = Tomme linjer blir sceneskift
import-scrivener-choice-ornaments = Linjer med ornamenter blir sceneskift
import-scrivener-preview-label = Strukturen i det nye prosjektet
import-scrivener-col-title = Tittel
import-scrivener-col-becomes = Blir
import-scrivener-col-exports = I eksporter
import-scrivener-in-exports-yes = Ja
import-scrivener-in-exports-no = Nei
import-scrivener-becomes-item = Element
import-scrivener-becomes-trashed = I papirkurven
import-scrivener-before-title = Før du importerer
import-scrivener-review-resources = { $count ->
    [one] 1 researchfil, { $size }, lagres i det nye prosjektet som ressurs.
   *[other] { $count } researchfiler, { $size } til sammen, lagres i det nye prosjektet som ressurser.
}
import-scrivener-review-error-unreadable = Gjennomgangen kunne ikke forberedes. Velg prosjektet på nytt.
import-scrivener-review-error-choice = Dette valget passer ikke til prosjektet. Velg prosjektet på nytt.
import-scrivener-review-error-unmappable = Med dette valget kunne ikke permen overføres uten at noe gikk tapt. Velg annerledes, eller rapporter problemet.
import-scrivener-save-hint = Importen lager et nytt Skribisto-prosjekt. Scrivener-prosjektet ditt blir bare lest, aldri endret.
import-scrivener-title-field = Tittel
import-scrivener-author = Forfatter
import-scrivener-language = Språk
import-scrivener-location-inside-project = Velg en mappe utenfor Scrivener-prosjektet. Scrivener holder bare sine egne filer der inne.
import-scrivener-default-name = Scrivener-prosjekt
import-scrivener-progress-title = Importerer Scrivener-prosjekt…
import-scrivener-done-title = Scrivener-prosjektet er importert
import-scrivener-done = { $items ->
    [one] Det nye prosjektet inneholder 1 element.
   *[other] Det nye prosjektet inneholder { $items } elementer.
}
import-scrivener-done-check = { $items ->
    [one] Det nye prosjektet inneholder 1 element.
   *[other] Det nye prosjektet inneholder { $items } elementer.
} { $findings ->
    [one] 1 ting bør du se på.
   *[other] { $findings } ting bør du se på.
}
import-scrivener-review-again = Se over importen igjen
import-scrivener-see-report = Se rapport
import-scrivener-report-from = Lest fra { $path }
import-scrivener-report-to = Skrevet til { $path }
import-scrivener-report-came-across = Dette ble overført
import-scrivener-report-nothing-counted = Ingenting ble telt.
import-scrivener-report-items = { $count ->
    [one] 1 element
   *[other] { $count } elementer
}
import-scrivener-report-words = { $count ->
    [one] 1 ord
   *[other] { $count } ord
}
import-scrivener-report-synopses = { $count ->
    [one] 1 synopsis
   *[other] { $count } synopser
}
import-scrivener-report-document-notes = { $count ->
    [one] notatene til 1 dokument
   *[other] notatene til { $count } dokumenter
}
import-scrivener-report-comments = { $count ->
    [one] 1 kommentar
   *[other] { $count } kommentarer
}
import-scrivener-report-footnotes = { $count ->
    [one] 1 fotnote
   *[other] { $count } fotnoter
}
import-scrivener-report-pictures = { $count ->
    [one] 1 bilde
   *[other] { $count } bilder
}
import-scrivener-report-templates = { $count ->
    [one] 1 notatmal
   *[other] { $count } notatmaler
}
import-scrivener-report-tags = { $count ->
    [one] 1 stikkord
   *[other] { $count } stikkord
}
import-scrivener-report-statuses = { $count ->
    [one] 1 status
   *[other] { $count } statuser
}
import-scrivener-report-trashed = { $count ->
    [one] 1 element i papirkurven
   *[other] { $count } elementer i papirkurven
}
import-scrivener-report-resources = { $count ->
    [one] 1 researchfil lagret som ressurs
   *[other] { $count } researchfiler lagret som ressurser
}
import-scrivener-report-links = { $count ->
    [one] 1 lenke til en nettside eller en fil
   *[other] { $count } lenker til nettsider og filer
}
import-scrivener-report-choices = Dette valgte du
import-scrivener-report-accepted-mobile = Du importerte prosjektet uten endringene som ble gjort i Scrivener for iPhone eller iPad, og som ennå ikke var kommet inn i det.
import-scrivener-report-accepted-no-text = Du importerte denne kopien med tomme dokumenter, fordi ingenting av teksten deres fantes i den.
import-scrivener-report-choice = { $subject }: { $answer }
import-scrivener-report-yes = ja
import-scrivener-report-no = nei
import-scrivener-report-chose-project = Du valgte å importere «{ $project }», ett av flere prosjekter i mappen eller arkivet du valgte ut.
import-scrivener-report-chose-manifest = Du valgte permfilen «{ $file }».
import-scrivener-report-chose-enclosing = Du valgte noe inne i «{ $project }», så hele prosjektet ble importert.
import-scrivener-report-chose-upgraded = Du importerte «{ $current }», prosjektet du fortsatte å skrive i, og ikke kopien Scrivener beholdt før en oppdatering.
import-scrivener-report-chose-backup = Du importerte «{ $backup }», den eldre kopien Scrivener beholdt før en oppdatering.
import-scrivener-report-title-placeholder-rejected = Tittelen i prosjektets innstillinger var en plassholder fra en mal, så Skribisto foreslo prosjektets navn i stedet.
import-scrivener-report-author-placeholder-rejected = Forfatternavnet i prosjektets innstillinger var en plassholder fra en mal, så Skribisto foreslo ikke noe.
import-scrivener-report-title-from-compile-settings = Skribisto foreslo tittelen som står i prosjektets kompileringsinnstillinger: navnet prosjektet hadde da det ble opprettet, med mindre en tittel ble satt der i Scrivener.
import-scrivener-report-title-from-template = Skribisto foreslo malens egen tittel.
import-scrivener-report-title-from-folder-name = Skribisto foreslo prosjektets navn som tittel.
import-scrivener-report-title-from-project-properties = Skribisto foreslo tittelen som står i prosjektets egenskaper.
import-scrivener-report-author-from-project = Skribisto foreslo forfatternavnet som står i prosjektets innstillinger. En mals forfatter kan bli liggende igjen der, og den ville bli skrevet ut på en tittelside.
import-scrivener-report-language-not-stated = Prosjektet oppga ikke språket sitt, så Skribisto foreslo språket programmet selv vises på. Det bestemmer hvordan ord telles og hvordan anførselstegn skrives.
import-scrivener-report-language-from-script = Skribisto foreslo språket ut fra skriftsystemet manuset er skrevet i ({ $tag }).
import-scrivener-report-you-changed-it = { $hint } Du erstattet dette forslaget.
import-scrivener-report-content-salvaged-text = Teksten i «{ $item }» manglet i prosjektet. Ordene kommer fra Scriveners søkeindeks, som ren tekst og kanskje fra en eldre versjon: sjekk dem.
import-scrivener-report-content-salvaged-notes = Notatene til «{ $item }» manglet i prosjektet. Ordene kommer fra Scriveners søkeindeks, som ren tekst og kanskje fra en eldre versjon: sjekk dem.
import-scrivener-report-content-salvaged-synopsis = Synopsisen til «{ $item }» manglet i prosjektet. Ordene kommer fra Scriveners søkeindeks, som ren tekst og kanskje fra en eldre versjon: sjekk dem.
import-scrivener-report-document-others = { $others ->
    [one] { $sentence } Det samme skjer på 1 sted til, oppført nedenfor.
   *[other] { $sentence } Det samme skjer på { $others } steder til, oppført nedenfor.
}
import-scrivener-report-item-notes = { $path } (dokumentnotater)
import-scrivener-report-item-synopsis = { $path } (synopsis)
import-scrivener-report-item-project-note = { $path } (prosjektnotat)
import-scrivener-report-item-recovered = { $path } (reddet tekst)
import-scrivener-report-untitled = Uten tittel
import-scrivener-report-no-findings = Importen har ikke noe mer å rapportere.
import-scrivener-report-group-unread = Kunne ikke leses
import-scrivener-report-group-check = Sjekk disse
import-scrivener-report-group-changed = Overført på en annen måte
import-scrivener-report-group-left = Ikke overført
import-scrivener-report-group-count = { $group } ({ $count })
import-scrivener-report-items-toggle = { $count ->
    [one] 1 element
   *[other] { $count } elementer
}
import-scrivener-report-items-toggle-named = { $count ->
    [one] 1 element: { $line }
   *[other] { $count } elementer: { $line }
}
import-scrivener-report-names-toggle = { $count ->
    [one] 1 navn
   *[other] { $count } navn
}
import-scrivener-report-names-toggle-named = { $count ->
    [one] 1 navn: { $line }
   *[other] { $count } navn: { $line }
}
import-scrivener-report-more = { $count ->
    [one] Og 1 til.
   *[other] Og { $count } til.
}
import-scrivener-report-open-item = Åpne i redigeringsruten
import-scrivener-report-links-hint = Åpne det nye prosjektet, og vis deretter denne rapporten igjen fra kommandopaletten: da åpnes hvert element som står her, med et klikk.
import-scrivener-copy-report = Kopier rapport
import-scrivener-report-copied = Rapporten er kopiert
import-scrivener-report-copy-failed = Rapporten kunne ikke kopieres.
import-scrivener-report-close = Lukk
import-scrivener-report-none-title = Ingen importrapport
import-scrivener-report-none = Ingen Scrivener-import er fullført siden Skribisto startet. Skribisto tar vare på rapportene fra de siste importene til programmet lukkes.
import-scrivener-report-gone = { $count ->
    [one] Rapporten fra denne importen er ikke lenger tatt vare på. Skribisto tar vare på rapporten fra den siste importen til programmet lukkes.
   *[other] Rapporten fra denne importen er ikke lenger tatt vare på. Skribisto tar vare på rapportene fra de { $count } siste importene til programmet lukkes.
}

## Words the import writes into the new project, in the language Skribisto shows itself in
import-scrivener-manuscript-binder = Manus
import-scrivener-notes-binder = Notater
import-scrivener-notes-of = { $title } (notater)
import-scrivener-project-notes = Prosjektnotater
import-scrivener-recovered = Reddede tekster
import-scrivener-untitled-template = Mal uten tittel
import-scrivener-list-separator = {", "}
import-scrivener-label-details = Fra feltet «{ $field }» i Scrivener
import-scrivener-status-details = Fra feltet «{ $field }» i Scrivener
import-scrivener-unnamed-label = Etikett { $number }
import-scrivener-unnamed-status = Status { $number }
import-scrivener-label-tag = { $name } (etikett)
import-scrivener-untitled-tag = Uten tittel
import-scrivener-keyword-details = Nøkkelordet «{ $path }» i Scrivener
import-scrivener-unnamed-keyword = Nøkkelord { $number }
import-scrivener-keyword-tag = { $name } (nøkkelord)
import-scrivener-collection-details = En samling i Scrivener
import-scrivener-collection-tag = { $name } (samling)
import-scrivener-field-details = Fra feltet «{ $field }» i Scrivener
import-scrivener-field-value = { $field }: { $option }
import-scrivener-field-tag = { $name } (felt)
import-scrivener-deadline-day = Frist
import-scrivener-from-scrivener = Fra Scrivener
import-scrivener-note-project = Prosjekt
import-scrivener-note-project-bookmarks = Prosjektbokmerker
import-scrivener-note-replacements = Erstatninger ved kompilering
import-scrivener-note-auto-complete = Autofullføringsoppføringer
import-scrivener-note-saved-searches = Lagrede søk
import-scrivener-note-custom-metadata = Egendefinerte metadata
import-scrivener-note-targets = Mål
import-scrivener-note-bookmarks = Bokmerker
import-scrivener-abbreviated-title = Forkortet tittel
import-scrivener-subjects = Emner
import-scrivener-company = Firma
import-scrivener-session-target = Øktmål
import-scrivener-session-target-calculated = Øktmål, beregnet av Scrivener ut fra fristen
import-scrivener-writing-days = Skrivedager
import-scrivener-weekday-monday = Mandag
import-scrivener-weekday-tuesday = Tirsdag
import-scrivener-weekday-wednesday = Onsdag
import-scrivener-weekday-thursday = Torsdag
import-scrivener-weekday-friday = Fredag
import-scrivener-weekday-saturday = Lørdag
import-scrivener-weekday-sunday = Søndag
import-scrivener-draft-target = Utkastmål
import-scrivener-deadline = Frist
import-scrivener-unit-words = ord
import-scrivener-unit-characters = tegn
import-scrivener-unit-pages = sider
import-scrivener-search-query = Søkte etter
import-scrivener-search-in = Søkte i
import-scrivener-search-operator = Samsvar
import-scrivener-search-in-all = alt
import-scrivener-search-in-title = titler
import-scrivener-search-in-text = tekst
import-scrivener-search-in-notes = notater
import-scrivener-search-in-synopsis = synopser
import-scrivener-search-in-keywords = nøkkelord
import-scrivener-search-in-label = etiketter
import-scrivener-search-in-status = statuser
import-scrivener-search-in-section-type = seksjonstyper
import-scrivener-search-in-custom-metadata = egendefinerte metadata
import-scrivener-search-any = hvilket som helst ord
import-scrivener-search-all = alle ordene
import-scrivener-search-exact = eksakt frase
import-scrivener-label-value = { $label }: { $value }
import-scrivener-replacement-regex = regulært uttrykk
import-scrivener-replacement-off = slått av
import-scrivener-in-own-note = Oppført i notatet dette dokumentet ble til.

## Import a Scrivener project: what the import says about the project, in the writer's words.
import-scrivener-paragraph = { $title }. { $body }
import-scrivener-refusal-missing-title = Det finnes ingenting på denne banen
import-scrivener-refusal-missing-body = «{ $file }» finnes ikke der lenger. Velg prosjektet på nytt.
import-scrivener-refusal-unreadable-title = Dette prosjektet kan ikke leses
import-scrivener-refusal-unreadable-body = Skribisto kunne ikke lese «{ $file }» ({ $reason }). Sjekk at du kan åpne det, og prøv deretter igjen.
import-scrivener-refusal-not-a-scrivener-project-title = Ikke noe Scrivener-prosjekt her
import-scrivener-refusal-not-a-scrivener-project-body = Velg prosjektets .scriv-mappe, .scrivx-filen inni den, en sikkerhetskopi i .zip eller en .scrivtemplate.
import-scrivener-refusal-manifest-without-files-title = Dokumentene finnes ikke i denne kopien
import-scrivener-refusal-manifest-without-files-body = «{ $manifest }» er her, men ikke Files-mappen som inneholder dokumentene den oppgir. En synkroniseringstjeneste er kanskje ikke ferdig med å kopiere prosjektet, eller bare .scrivx-filen ble kopiert. Hvis du valgte .scrivx-filen, velger du heller prosjektets mappe med «Velg en mappe…».
import-scrivener-refusal-search-too-wide-title = Denne mappen inneholder for mye til å søke gjennom
import-scrivener-refusal-search-too-wide-body = Den har mer enn { $limit } mapper å se gjennom. Velg selve Scrivener-prosjektet.
import-scrivener-refusal-scrivener-one-for-mac-title = Dette prosjektet ble laget med Scrivener 1 for Mac
import-scrivener-refusal-scrivener-one-for-mac-body = Skribisto leser prosjekter fra Scrivener 2 og nyere. Åpne det én gang i Scrivener 2 eller 3 for å oppdatere det, eller kompiler det til et Word-dokument og importer det.
import-scrivener-refusal-ios-stub-without-mobile-data-title = Dette er bare en plassholder fra Scrivener for iPhone eller iPad
import-scrivener-refusal-ios-stub-without-mobile-data-body = Selve prosjektet er ikke her. Synkroniser det fra iPhone eller iPad, eller del det derfra som en .zip, og importer den.
import-scrivener-refusal-newer-title = Dette prosjektet ble laget med en nyere Scrivener
import-scrivener-refusal-unknown-format-version-body = Formatet, { $version }, er ikke et format Skribisto kjenner. Se etter en oppdatering av Skribisto. Inntil da kan du kompilere det til et Word-dokument i Scrivener og importere det.
import-scrivener-refusal-newer-format-stamp-body = Filene er merket som versjon { $stamp }, og Skribisto leser opptil versjon { $newest }. Se etter en oppdatering av Skribisto. Inntil da kan du kompilere det til et Word-dokument i Scrivener og importere det.
import-scrivener-refusal-version-stamp-unreadable-title = Prosjektets versjon kan ikke leses
import-scrivener-refusal-version-stamp-unreadable-body = Filen Files/version.txt inneholder ikke noe versjonsnummer, så Skribisto kan ikke avgjøre om det kan lese dette prosjektet. Åpne prosjektet én gang i Scrivener, og importer det deretter på nytt.
import-scrivener-refusal-damaged-manifest-title = Permfilen kan ikke leses
import-scrivener-refusal-damaged-manifest-body = «{ $manifest }» er skadet. { $spare_copies ->
    [0] Åpne prosjektet i Scrivener, som kan reparere det, og importer det deretter på nytt.
    [1] Scrivener har en reservekopi av den inne i prosjektet, som Skribisto ikke leser. Åpne prosjektet i Scrivener, som kan reparere det, og importer det deretter på nytt.
   *[other] Scrivener har { $spare_copies } reservekopier av den inne i prosjektet, som Skribisto ikke leser. Åpne prosjektet i Scrivener, som kan reparere det, og importer det deretter på nytt.
}
import-scrivener-refusal-damaged-manifest-new-project-placeholder-body = «{ $manifest }» er den tomme filen Scrivener skriver for et prosjekt som ikke er lagret ennå. Åpne prosjektet i Scrivener og la det lagre, og importer det deretter på nytt.
import-scrivener-refusal-manifest-too-large-title = Denne permfilen er for stor
import-scrivener-refusal-manifest-too-large-body = «{ $manifest }» er større enn de { $limit } MB Skribisto leser. Ingen virkelige prosjekter kommer i nærheten av det, så filen kan være skadet.
import-scrivener-refusal-no-item-identifiers-title = Permen oppgir ingen dokumenter Skribisto kan finne
import-scrivener-refusal-no-item-identifiers-body = Ingen av elementene har en identifikator, så filene deres kan ikke finnes. Åpne prosjektet én gang i Scrivener, og importer det deretter på nytt.
import-scrivener-refusal-incomplete-copy-title = Dokumentene mangler i denne kopien
import-scrivener-refusal-incomplete-copy-body = Files-mappen er her, men dokumentene i den er ikke det. En synkroniseringstjeneste er kanskje ikke ferdig med å kopiere prosjektet. Vent til den er ferdig, eller kopier hele .scriv-mappen igjen, og les deretter prosjektet på nytt.
import-scrivener-refusal-archive-title = Dette arkivet kan ikke åpnes
import-scrivener-refusal-archive-unreadable-body = «{ $file }» kunne ikke leses ({ $reason }). Det kan være skadet. Pakk det ut selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-archive-unsafe-name-title = Dette arkivet kan ikke åpnes på en trygg måte
import-scrivener-refusal-archive-unsafe-name-body = «{ $file }» inneholder en fil kalt «{ $member }», som ville havnet utenfor arkivet, så Skribisto åpner det ikke.
import-scrivener-refusal-archive-unsafe-name-empty-body = «{ $file }» inneholder en fil uten navn, så Skribisto åpner det ikke.
import-scrivener-refusal-archive-unsafe-name-control-character-body = «{ $file }» inneholder en fil med et kontrolltegn i navnet, så Skribisto åpner det ikke.
import-scrivener-refusal-archive-too-large-title = Dette arkivet er for stort til å åpnes på en trygg måte
import-scrivener-refusal-archive-too-many-members-body = Det inneholder mer enn { $limit } filer. Pakk det ut selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-archive-member-too-large-body = «{ $member }» pakkes ut til mer enn { $limit } MB. Pakk ut arkivet selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-archive-too-large-body = Det pakkes ut til mer enn { $limit } MB. Pakk det ut selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-archive-encrypted-title = Dette arkivet er beskyttet med passord
import-scrivener-refusal-archive-encrypted-body = Pakk ut «{ $file }» selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-archive-unsupported-compression-title = Dette arkivet er pakket på en måte Skribisto ikke kan lese
import-scrivener-refusal-archive-unsupported-compression-body = «{ $member }» er komprimert med { $method }. Pakk ut arkivet selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-duplicate-archive-members-title = Dette arkivet oppgir noen filer to ganger
import-scrivener-refusal-duplicate-archive-members-body = «{ $file }» inneholder mer enn én fil med samme navn, så Skribisto kan ikke avgjøre hvilken som hører til prosjektet. Pakk det ut selv, og velg deretter .scriv-mappen inni det.
import-scrivener-refusal-template-undecodable-title = Denne malfilen er ufullstendig
import-scrivener-refusal-template-undecodable-too-large-title = Denne malfilen er for stor til å åpnes
import-scrivener-refusal-template-undecodable-not-a-template-title = Denne filen er ikke en Scrivener-mal
import-scrivener-refusal-template-undecodable-unknown-encoding-title = Denne malfilen er lagret i en form Skribisto ikke kjenner
import-scrivener-refusal-template-undecodable-body = «{ $file }» kan ikke dekodes: den slutter kanskje før prosjektet inni den gjør det. Last den ned på nytt, eller åpne den i Scrivener og lag et prosjekt fra den.
import-scrivener-refusal-template-undecodable-too-large-body = «{ $file }» er større enn { $limit } MB. Åpne den i Scrivener, lag et prosjekt fra den, og importer deretter det prosjektet.
import-scrivener-refusal-template-undecodable-not-a-template-body = «{ $file }» inneholder ikke noe Scrivener-prosjekt. Velg malfilen Scrivener lagret, eller et prosjekt laget fra den.
import-scrivener-refusal-template-undecodable-unknown-encoding-body = «{ $file }» lagrer prosjektet sitt på en måte Skribisto ikke kan dekode. Åpne den i Scrivener, lag et prosjekt fra den, og importer deretter det prosjektet.
import-scrivener-refusal-cloud-placeholders-title = { $count ->
    [one] 1 fil i dette prosjektet ligger fortsatt i skyen
   *[other] { $count } filer i dette prosjektet ligger fortsatt i skyen
}
import-scrivener-refusal-cloud-placeholders-body = { $count ->
    [1] Den er ikke lastet ned til denne datamaskinen: { $examples }. Gjør prosjektet tilgjengelig uten nett i synkroniseringsappen, og les deretter prosjektet på nytt.
   *[other] De er ikke lastet ned til denne datamaskinen, for eksempel { $examples }. Gjør prosjektet tilgjengelig uten nett i synkroniseringsappen, og les deretter prosjektet på nytt.
}
import-scrivener-refusal-unreadable-members-title = { $count ->
    [one] 1 fil i dette prosjektet kan ikke leses
   *[other] { $count } filer i dette prosjektet kan ikke leses
}
import-scrivener-refusal-unreadable-members-body = For eksempel { $examples }. Sjekk at du har lov til å lese hele prosjektet, og at disken er i orden, og les deretter prosjektet på nytt.
import-scrivener-refusal-needed-member-is-link-title = Dette prosjektet peker ut av sin egen mappe
import-scrivener-refusal-needed-member-is-link-body = «{ $member }» er en lenke til et annet sted på denne datamaskinen, og Skribisto følger ikke lenker. Kopier prosjektet slik at alle filene ligger inni det, og prøv deretter igjen.
import-scrivener-refusal-project-changed-during-read-title = Prosjektet ble endret mens det ble lest
import-scrivener-refusal-project-changed-during-read-body = Scrivener eller en synkroniseringstjeneste skriver fortsatt til det. Lukk det i Scrivener, vent til synkroniseringen er ferdig, og les deretter prosjektet på nytt.
import-scrivener-refusal-too-many-members-title = Dette prosjektet inneholder for mange filer
import-scrivener-refusal-too-many-members-body = Det har mer enn { $limit } filer, flere enn noe virkelig prosjekt. Det er kanskje ikke et Scrivener-prosjekt, eller det kan være skadet.
import-scrivener-refusal-too-large-title = Dette prosjektet er for stort
import-scrivener-refusal-too-large-body = Teksten i det utgjør mer enn { $limit } MB, mer enn Skribisto kan importere på en trygg måte.
import-scrivener-refusal-structure-unmappable-title = Skribisto kan ikke overføre denne permen
import-scrivener-refusal-structure-unmappable-body = Permen kunne ikke overføres uten at noe gikk tapt eller havnet på feil sted. Dette er en feil i Skribisto, ikke i prosjektet ditt. Rapporter den, sammen med det «Detaljer» viser.
import-scrivener-roots-title = { $count ->
    [one] { $count } prosjekt er her. Hvilket?
   *[other] { $count } prosjekter er her. Hvilket?
}
import-scrivener-roots-hint = Denne mappen eller dette arkivet inneholder mer enn ett Scrivener-prosjekt. Velg det du vil importere.
import-scrivener-manifests-title = { $count ->
    [one] Dette prosjektet har { $count } permfil
   *[other] Dette prosjektet har { $count } permfiler
}
import-scrivener-manifests-hint = Scrivener lagrer permen, listen over alle dokumenter og mapper, i en .scrivx-fil. De ekstra ble mest sannsynlig lagt igjen av en synkroniseringstjeneste. Velg den du sist arbeidet i.
import-scrivener-manifests-hint-preselected = Scrivener lagrer permen, listen over alle dokumenter og mapper, i en .scrivx-fil. De ekstra ble mest sannsynlig lagt igjen av en synkroniseringstjeneste. Den som er valgt, er den du mest sannsynlig arbeidet i sist: sjekk den før du går videre.
import-scrivener-manifest-row = { $file } · lagret { $date } · { $documents ->
    [one] 1 element
   *[other] { $documents } elementer
}
import-scrivener-manifest-row-undated = { $file } · { $documents ->
    [one] 1 element
   *[other] { $documents } elementer
}
import-scrivener-manifest-row-unread = { $file } · kan ikke leses
import-scrivener-enclosing-title = Dette er en del av Scrivener-prosjektet «{ $project }»
import-scrivener-enclosing-body = Du valgte en fil eller mappe inne i et prosjekt. Skribisto importerer hele prosjektet.
import-scrivener-enclosing-use = Importer «{ $project }»
import-scrivener-upgrade-title = Dette er kopien Scrivener beholdt før en oppdatering
import-scrivener-upgrade-body = Når Scrivener oppdaterer et prosjekt til en nyere versjon, tar det vare på det gamle som «{ $backup }». Prosjektet du fortsatte å skrive i, er «{ $current }», ved siden av det.
import-scrivener-upgrade-body-unclear = Når Scrivener oppdaterer et prosjekt til en nyere versjon, tar det vare på det gamle som «{ $backup }». Prosjektet ved siden av, «{ $current }», kunne ikke leses skikkelig, så velg hvilket du vil importere.
import-scrivener-upgrade-use-current = Importer «{ $current }», prosjektet du fortsatte å skrive i
import-scrivener-upgrade-keep-backup = Importer denne eldre kopien, «{ $backup }»
import-scrivener-ios-pending-title = Endringer gjort i Scrivener for iPhone eller iPad er ikke i denne kopien ennå
import-scrivener-ios-pending-body = Scrivener på en datamaskin henter inn disse endringene neste gang det åpner prosjektet. Åpne prosjektet én gang i Scrivener på datamaskinen, og importer det deretter på nytt.
import-scrivener-ios-pending-accept = Importer det uten disse endringene
import-scrivener-no-text-title = { $count ->
    [one] 1 dokument, og ikke et eneste ord tekst i denne kopien
   *[other] { $count } dokumenter, og ikke et eneste ord tekst i denne kopien
}
import-scrivener-no-text-body = En synkroniseringstjeneste kopierer kanskje fortsatt prosjektet, eller kopien har mistet dokumentene sine. Importerer du nå, kommer alle dokumentene inn tomme.
import-scrivener-no-text-accept = Importer dokumentene tomme
import-scrivener-notice-project-found-below-pick-title = Prosjektet ble funnet inne i mappen du valgte
import-scrivener-notice-project-found-below-pick-body = Det ligger i «{ $path }».
import-scrivener-notice-source-is-template-title = Dette er en Scrivener-mal
import-scrivener-notice-source-is-template-named = Dette er Scrivener-malen «{ $title }»
import-scrivener-notice-source-is-template-body = Når du importerer den, lages et nytt prosjekt av det malen inneholder, instruksjonene medregnet.
import-scrivener-notice-source-is-backup-title = Dette ser ut som en sikkerhetskopi Scrivener har laget
import-scrivener-notice-source-is-backup-body = Den inneholder prosjektet slik det var da sikkerhetskopien ble laget. Hvis du fortsatte å skrive etter det, velger du selve prosjektet.
import-scrivener-notice-importing-pre-upgrade-copy-title = Du importerer kopien Scrivener beholdt før en oppdatering
import-scrivener-notice-importing-pre-upgrade-copy-body = Prosjektet du fortsatte å skrive i, ligger ved siden av, og inneholder alt som er skrevet siden.
import-scrivener-notice-imported-from-ios-stub-title = Dette prosjektet ble laget i Scrivener for iPhone eller iPad
import-scrivener-notice-imported-from-ios-stub-body = Det har aldri vært åpnet på en datamaskin, så det leses fra kopien som iPhone eller iPad har.
import-scrivener-notice-stale-mobile-binder-ignored-title = En gammel perm fra en iPhone eller iPad legges til side
import-scrivener-notice-stale-mobile-binder-ignored-body = Scrivener på en datamaskin har allerede hentet inn endringene fra den.
import-scrivener-notice-identical-manifest-copies-title = { $count ->
    [one] Dette prosjektet har { $count } identisk permfil
   *[other] Dette prosjektet har { $count } identiske permfiler
}
import-scrivener-notice-identical-manifest-copies-body = De inneholder det samme, så hvilken som helst av dem gir det samme prosjektet.
import-scrivener-notice-manifest-copies-ignored-title = Ekstra kopier av permfilen legges til side
import-scrivener-notice-manifest-copies-ignored-body = «{ $chosen }» er den Scrivener sist arbeidet i. { $count ->
    [one] 1 kopi som en synkroniseringstjeneste la igjen, legges til side.
   *[other] { $count } kopier som en synkroniseringstjeneste la igjen, legges til side.
}
import-scrivener-notice-pinned-manifest-looks-like-a-copy-title = Permfilen du valgte, ser ut som en synkroniseringskopi
import-scrivener-notice-pinned-manifest-looks-like-a-copy-body = «{ $name }» er navngitt som en kopi av «{ $original }», som ligger ved siden av. Hvis importen ser gammel ut, velger du «{ $original }» i stedet.
import-scrivener-notice-pinned-manifest-has-siblings-title = { $count ->
    [one] 1 annen permfil ligger ved siden av den du valgte
   *[other] { $count } andre permfiler ligger ved siden av den du valgte
}
import-scrivener-notice-pinned-manifest-has-siblings-body = Bare den du valgte, blir lest.
import-scrivener-notice-legacy-v1-files-beside-title = Filer fra en eldre Scrivener legges til side
import-scrivener-notice-legacy-v1-files-beside-body = De ble liggende igjen da prosjektet ble oppdatert. Bare filene for gjeldende versjon blir lest.
import-scrivener-notice-mixed-payload-trees-title = Filer fra to Scrivener-versjoner finnes i dette prosjektet
import-scrivener-notice-mixed-payload-trees-body = Dokumentene leses der permfilen sier at de ligger.
import-scrivener-notice-version-disagreement-title = Filene i dette prosjektet er ikke enige om versjonen
import-scrivener-notice-id-scheme-mismatch-body = Permfilen sier versjon { $version }, men navngir dokumentene sine slik en annen versjon gjør. De leses der den peker. Hvis importen ser feil ut, åpner du prosjektet én gang i Scrivener og importerer det på nytt.
import-scrivener-notice-version-stamp-mismatch-body = Det leses slik permfilen beskriver det. Hvis importen ser feil ut, åpner du prosjektet én gang i Scrivener og importerer det på nytt.
import-scrivener-notice-unrecognised-writer-title = Dette prosjektet ble lagret av et program Skribisto ikke kjenner igjen
import-scrivener-notice-unrecognised-writer-named = Det kaller seg «{ $creator }». Det leses som et Scrivener-prosjekt.
import-scrivener-notice-unrecognised-writer-body = Det oppgir ikke noe navn. Det leses som et Scrivener-prosjekt.
import-scrivener-notice-invalid-item-identifier-title = { $count ->
    [one] 1 element i permen har en identifikator som ikke er gyldig
   *[other] { $count } elementer i permen har en identifikator som ikke er gyldig
}
import-scrivener-notice-invalid-item-identifier-body = En slik identifikator legges til side, og elementet som har den, beholdes.
import-scrivener-notice-items-without-identifier-title = { $count ->
    [one] 1 element i permen har ingen identifikator
   *[other] { $count } elementer i permen har ingen identifikator
}
import-scrivener-notice-items-without-identifier-body = Uten en identifikator kan ikke filene til et element finnes, så elementet kommer inn tomt.
import-scrivener-notice-duplicate-item-key-title = To elementer i permen deler én identifikator: «{ $item }»
import-scrivener-notice-duplicate-item-key-body = Det første beholder dokumentene. Det andre beholder plassen sin og kommer inn tomt.
import-scrivener-notice-lock-here-title = Scrivener har dette prosjektet åpent på denne datamaskinen
import-scrivener-notice-lock-here-body = Lukk det i Scrivener først, slik at alle endringer blir lagret.
import-scrivener-notice-lock-title = Scrivener hadde dette prosjektet åpent på «{ $host }»
import-scrivener-notice-lock-elsewhere-title = Scrivener hadde dette prosjektet åpent på en annen datamaskin
import-scrivener-notice-lock-body = Hvis det fortsatt er åpent der, lukker du det først: filene inneholder kanskje ikke de siste endringene ennå. Hvis Scrivener ble lukket for lenge siden, kan du importere det som det er.
import-scrivener-notice-archived-while-open-title = Dette arkivet ble laget mens Scrivener hadde prosjektet åpent
import-scrivener-notice-archived-while-open-body = Endringer gjort etter det tidspunktet kan mangle i det.
import-scrivener-notice-content-missing-notes = Notatene til «{ $item }» mangler
import-scrivener-notice-content-missing-synopsis = Synopsisen til «{ $item }» mangler
import-scrivener-notice-content-missing-text = Teksten i «{ $item }» mangler
import-scrivener-notice-content-missing-body = { $place ->
    [notes] Filen til notatene finnes ikke i denne kopien, så de kommer inn tomme. En synkroniseringstjeneste kopierer kanskje fortsatt prosjektet.
    [synopsis] Filen til synopsisen finnes ikke i denne kopien, så den kommer inn tom. En synkroniseringstjeneste kopierer kanskje fortsatt prosjektet.
   *[text] Filen til teksten finnes ikke i denne kopien, så den kommer inn tom. En synkroniseringstjeneste kopierer kanskje fortsatt prosjektet.
}
import-scrivener-notice-content-missing-salvaged = { $place ->
    [notes] Filen til notatene finnes ikke i denne kopien, men Scriveners søkeindeks hadde fortsatt ordene i dem. Ordene beholdes som ren tekst, kanskje fra en eldre versjon.
    [synopsis] Filen til synopsisen finnes ikke i denne kopien, men Scriveners søkeindeks hadde fortsatt ordene i den. Ordene beholdes som ren tekst, kanskje fra en eldre versjon.
   *[text] Filen til teksten finnes ikke i denne kopien, men Scriveners søkeindeks hadde fortsatt ordene i den. Ordene beholdes som ren tekst, kanskje fra en eldre versjon.
}
import-scrivener-notice-content-truncated-notes = Notatene til «{ $item }» er tomme på disken
import-scrivener-notice-content-truncated-synopsis = Synopsisen til «{ $item }» er tom på disken
import-scrivener-notice-content-truncated-text = Teksten i «{ $item }» er tom på disken
import-scrivener-notice-content-truncated-body = { $place ->
    [notes] Scrivener registrerte innhold i notatene, men filen til dem inneholder ingenting: en synkronisering kan ha stoppet halvveis. De kommer inn tomme.
    [synopsis] Scrivener registrerte innhold i synopsisen, men filen til den inneholder ingenting: en synkronisering kan ha stoppet halvveis. Den kommer inn tom.
   *[text] Scrivener registrerte innhold i teksten, men filen til den inneholder ingenting: en synkronisering kan ha stoppet halvveis. Den kommer inn tom.
}
import-scrivener-notice-missing-media-title = Filen til «{ $item }» mangler
import-scrivener-notice-missing-media-body = Bildet eller researchfilen som elementet inneholder, finnes ikke i denne kopien.
import-scrivener-notice-sync-conflict-copies-title = { $count ->
    [one] 1 synkroniseringskopi av et dokument ble funnet
   *[other] { $count } synkroniseringskopier av dokumenter ble funnet
}
import-scrivener-notice-sync-conflict-copies-body = { $missing ->
    [0] Synkroniseringskopier overføres som reddede tekster, i en egen mappe, så du kan sammenligne dem med dokumentene.
    [one] Synkroniseringskopier overføres som reddede tekster, i en egen mappe. { $missing } av dem er en kopi av et dokument som ikke lenger finnes i prosjektet.
   *[other] Synkroniseringskopier overføres som reddede tekster, i en egen mappe. { $missing } av dem er kopier av dokumenter som ikke lenger finnes i prosjektet.
}
import-scrivener-notice-recovered-unreferenced-text-title = { $count ->
    [one] 1 dokument som ikke hører til noe element i permen, ble funnet
   *[other] { $count } dokumenter som ikke hører til noe element i permen, ble funnet
}
import-scrivener-notice-recovered-unreferenced-text-body = Dokumenter som disse overføres som reddede tekster, i en egen mappe.
import-scrivener-notice-sync-debris-ignored-title = { $count ->
    [one] 1 ekstra kopi som en synkroniseringstjeneste la igjen, legges til side
   *[other] { $count } ekstra kopier som en synkroniseringstjeneste la igjen, legges til side
}
import-scrivener-notice-sync-debris-ignored-body = Scrivener leser heller ikke slike kopier. Bare prosjektets egne filer blir lest.
import-scrivener-notice-unrecognised-files-title = { $count ->
    [one] 1 fil som ikke hører til et Scrivener-prosjekt, legges til side
   *[other] { $count } filer som ikke hører til et Scrivener-prosjekt, legges til side
}
import-scrivener-notice-examples = For eksempel { $examples }.
import-scrivener-notice-symlink-not-followed-title = { $count ->
    [one] 1 lenke inne i prosjektet blir ikke fulgt
   *[other] { $count } lenker inne i prosjektet blir ikke fulgt
}
import-scrivener-notice-unreadable-files-skipped-title = { $count ->
    [one] 1 fil som importen ikke trenger, kunne ikke leses
   *[other] { $count } filer som importen ikke trenger, kunne ikke leses
}
import-scrivener-notice-cloud-placeholders-skipped-title = { $count ->
    [one] 1 fil som fortsatt ligger i skyen, hoppes over
   *[other] { $count } filer som fortsatt ligger i skyen, hoppes over
}
import-scrivener-notice-cloud-placeholders-skipped-body = Ingenting av det importen trenger, ligger fortsatt i skyen.
import-scrivener-notice-no-text-found-title = { $count ->
    [1] 1 dokument, og det inneholder ingen tekst
   *[other] { $count } dokumenter, og ingen av dem inneholder tekst
}
import-scrivener-notice-no-text-found-body = Dette prosjektet ser tomt ut. Det importeres som det er.
import-scrivener-notice-metadata-unreadable-title = «{ $member }» kunne ikke leses
import-scrivener-notice-metadata-unreadable-body = Det Scrivener lagret i den, blir ikke overført.
import-scrivener-notice-dangling-keyword-title = { $count ->
    [one] 1 henvisning peker på et nøkkelord prosjektet ikke definerer
   *[other] { $count } henvisninger peker på nøkkelord prosjektet ikke definerer
}
import-scrivener-notice-dangling-label-title = { $count ->
    [one] 1 henvisning peker på en etikett prosjektet ikke definerer
   *[other] { $count } henvisninger peker på etiketter prosjektet ikke definerer
}
import-scrivener-notice-dangling-status-title = { $count ->
    [one] 1 henvisning peker på en status prosjektet ikke definerer
   *[other] { $count } henvisninger peker på statuser prosjektet ikke definerer
}
import-scrivener-notice-dangling-section-type-title = { $count ->
    [one] 1 henvisning peker på en seksjonstype prosjektet ikke definerer
   *[other] { $count } henvisninger peker på seksjonstyper prosjektet ikke definerer
}
import-scrivener-notice-dangling-custom-field-title = { $count ->
    [one] 1 henvisning peker på et egendefinert metadatafelt prosjektet ikke definerer
   *[other] { $count } henvisninger peker på egendefinerte metadatafelt prosjektet ikke definerer
}
import-scrivener-notice-dangling-item-title = { $count ->
    [one] 1 henvisning peker på et dokument prosjektet ikke definerer
   *[other] { $count } henvisninger peker på dokumenter prosjektet ikke definerer
}
import-scrivener-notice-dangling-references-body = En henvisning til noe prosjektet ikke definerer, utelates.
import-scrivener-notice-snapshots-not-imported-line = { $count ->
    [one] 1 øyeblikksbilde blir værende i Scrivener-prosjektet ditt: Skribisto overfører ikke øyeblikksbilder.
   *[other] { $count } øyeblikksbilder blir værende i Scrivener-prosjektet ditt: Skribisto overfører ikke øyeblikksbilder.
}
import-scrivener-notice-writing-history-not-imported-line = { $days ->
    [one] Scriveners logg over ord skrevet per dag (1 dag) blir ikke overført. Skribisto starter sin egen telling fra første lagring.
   *[other] Scriveners logg over ord skrevet per dag ({ $days } dager) blir ikke overført. Skribisto starter sin egen telling fra første lagring.
}
import-scrivener-notice-title-placeholder-rejected-hint = Tittelen i prosjektets innstillinger er en plassholder fra en mal, så prosjektets navn foreslås i stedet.
import-scrivener-notice-author-placeholder-rejected-hint = Forfatternavnet i prosjektets innstillinger er en plassholder fra en mal, så ingen foreslås.
import-scrivener-notice-title-from-project-hint-compile-settings = Denne tittelen er den som står i prosjektets kompileringsinnstillinger. Inntil en tittel settes der, beholder Scrivener navnet prosjektet hadde da det ble opprettet.
import-scrivener-notice-title-from-project-hint-template = Denne tittelen er malens egen.
import-scrivener-notice-title-from-project-hint-folder-name = Denne tittelen er prosjektets navn.
import-scrivener-notice-title-from-project-hint-project-properties = Denne tittelen er den som står i prosjektets egenskaper.
import-scrivener-notice-author-from-project-hint = Dette navnet er det som står i prosjektets innstillinger. En mals forfatter kan bli liggende igjen der, og den ville bli skrevet ut på en tittelside.
import-scrivener-notice-language-not-stated-hint = Prosjektet oppgir ikke språket sitt, så språket Skribisto selv vises på, foreslås. Det bestemmer hvordan ord telles og hvordan anførselstegn skrives.
import-scrivener-notice-language-from-script-hint = Foreslått ut fra skriftsystemet manuset er skrevet i ({ $tag }).

## Before you import: what the import does with the binder, or leaves behind
import-scrivener-structure-script-mode-draft-line = { $script ->
    [1] { $documents ->
        [1] Manusets eneste dokument er skrevet i skriptmodus. Skribisto beholder ordene, ikke filmmanusoppsettet.
       *[other] 1 av de { $documents } dokumentene i manuset er skrevet i skriptmodus. Skribisto beholder ordene, ikke filmmanusoppsettet.
    }
   *[other] { $script } av de { $documents } dokumentene i manuset er skrevet i skriptmodus. Skribisto beholder ordene, ikke filmmanusoppsettet.
}
import-scrivener-structure-one-document-manuscript-line = { $count ->
    [1] Et dokument i manuset inneholder kapitlene sine som overskrifter.
   *[other] { $count } dokumenter i manuset inneholder kapitlene sine som overskrifter.
}
import-scrivener-structure-title-repeats-number-line = { $count ->
    [one] 1 kapittel- eller deltittel inneholder også nummeret sitt, for eksempel «Kapittel II» eller «Første del», så en eksport kan skrive ut nummeret to ganger.
   *[other] { $count } kapittel- eller deltitler inneholder også nummeret sitt, for eksempel «Kapittel II» eller «Første del», så en eksport kan skrive ut nummeret to ganger.
}
import-scrivener-structure-claim-overruled-line = { $count ->
    [one] 1 element ser ut som en bok, en del eller et kapittel, men ligger inni et element som allerede er på det nivået, så det overføres på et lavere nivå.
   *[other] { $count } elementer ser ut som bøker, deler eller kapitler, men hvert av dem ligger inni et element som allerede er på det nivået, så de overføres på et lavere nivå.
}
import-scrivener-structure-adopted-by-chapter-line = { $count ->
    [one] 1 dokument som følger etter et kapittel, blir slutten av det kapitlet.
   *[other] { $count } dokumenter som følger etter et kapittel, blir slutten av det kapitlet.
}
import-scrivener-structure-looks-like-manuscript-line = { $count ->
    [one] 1 mappe på øverste nivå som legges i notatene, ser ut som manus. Du kan sende den til manuset som en annen bok.
   *[other] { $count } mapper på øverste nivå som legges i notatene, ser ut som manus. Du kan sende dem til manuset som andre bøker.
}
import-scrivener-structure-generic-sheet-title-line = { $count ->
    [one] 1 oppføring i historiebibelen har fortsatt en tittel fra en mal, for eksempel «Helt». Skribisto leter etter den tittelen i teksten din og foreslår hver scene som inneholder den, under «Detaljer» for oppføringen: gi oppføringen et nytt navn hvis ordet er vanlig i boken din.
   *[other] { $count } oppføringer i historiebibelen har fortsatt en tittel fra en mal, for eksempel «Helt». Skribisto leter etter de titlene i teksten din og foreslår hver scene som inneholder dem, under «Detaljer» for hver oppføring: gi oppføringene nye navn hvis ordene er vanlige i boken din.
}
import-scrivener-structure-placeholder-title-line = { $count ->
    [one] 1 tittel navnga bare nivået sitt og blir stående tom: permen og eksportene nummererer den.
   *[other] { $count } titler navnga bare nivået sitt og blir stående tomme: permen og eksportene nummererer dem.
}
import-scrivener-structure-untitled-item-line = { $count ->
    [one] 1 element hadde ingen tittel i Scrivener og forblir uten tittel.
   *[other] { $count } elementer hadde ingen tittel i Scrivener og forblir uten tittel.
}
import-scrivener-structure-title-cleaned-line = { $count ->
    [one] 1 tittel inneholdt linjeskift eller tabulatorer, som fjernes.
   *[other] { $count } titler inneholdt linjeskift eller tabulatorer, som fjernes.
}
import-scrivener-structure-own-text-moved-line = { $count ->
    [one] 1 mappe har egen tekst, som flyttes til et første dokument inni den.
   *[other] { $count } mapper har egen tekst, som flyttes til et første dokument inni hver av dem.
}
import-scrivener-structure-text-with-children-line = { $count ->
    [one] 1 dokument med dokumenter inni seg blir en mappe.
   *[other] { $count } dokumenter med dokumenter inni seg blir mapper.
}
import-scrivener-structure-empty-folder-plain-line = { $count ->
    [one] 1 tom mappe forblir en vanlig mappe, så ingen eksport skriver ut en overskrift Scrivener aldri skrev ut.
   *[other] { $count } tomme mapper forblir vanlige mapper, så ingen eksport skriver ut en overskrift Scrivener aldri skrev ut.
}
import-scrivener-structure-book-inside-book-line = { $count ->
    [one] 1 bok inne i en bok blir en del.
   *[other] { $count } bøker inne i en bok blir deler.
}
import-scrivener-structure-prologue-not-numbered-line = { $count ->
    [one] 1 prolog eller epilog holdes utenfor kapittelnummereringen.
   *[other] { $count } prologer eller epiloger holdes utenfor kapittelnummereringen.
}
import-scrivener-structure-matter-inside-book-line = { $count ->
    [one] 1 element med fortekst eller ettertekst fra utenfor manuset legges inn i boken som paratekst, utelatt fra eksporter til du tar det med.
   *[other] { $count } elementer med fortekst eller ettertekst fra utenfor manuset legges inn i boken som paratekst, utelatt fra eksporter til du tar dem med.
}
import-scrivener-structure-paratext-not-counted-line = { $documents ->
    [one] 1 dokument i manuset blir paratekst (fortekst eller ettertekst), så { $words ->
        [one] { $words } ord teller
       *[other] { $words } ord teller
    } ikke lenger som manus.
   *[other] { $documents } dokumenter i manuset blir paratekst (fortekst eller ettertekst), så { $words ->
        [one] { $words } ord teller
       *[other] { $words } ord teller
    } ikke lenger som manus.
}
import-scrivener-structure-document-notes-line = { $count ->
    [one] Notatene til 1 dokument blir et notat ved siden av det.
   *[other] Notatene til { $count } dokumenter blir notater ved siden av dem.
}
import-scrivener-structure-notes-in-scratchpad-line = { $count ->
    [one] Notatene til 1 dokument havner i kladdeblokken til dokumentet.
   *[other] Notatene til { $count } dokumenter havner i kladdeblokkene deres.
}
import-scrivener-structure-marked-notes-beside-line = { $count ->
    [one] Notatene til 1 dokument inneholder fotnoter eller kommentarer, som en kladdeblokk ikke kan vise, så de blir et notat ved siden av det.
   *[other] Notatene til { $count } dokumenter inneholder fotnoter eller kommentarer, som en kladdeblokk ikke kan vise, så de blir notater ved siden av dem.
}
import-scrivener-structure-draft-content-as-note-line = Manusmappens egen tekst blir et notat øverst i manuset.
import-scrivener-structure-story-bible-folder-line = { $count ->
    [one] 1 mappe med personer eller steder blir et stikkord i historiebibelen.
   *[other] { $count } mapper med personer eller steder blir stikkord i historiebibelen.
}
import-scrivener-structure-templates-created-line = { $count ->
    [one] 1 dokumentmal blir en notatmal.
   *[other] { $count } dokumentmaler blir notatmaler.
}
import-scrivener-structure-template-nesting-flattened-line = { $count ->
    [one] 1 malmappe inne i en annen flates ut: hver tekst i den blir en mal.
   *[other] { $count } malmapper inne i andre flates ut: hver tekst i dem blir en mal.
}
import-scrivener-structure-template-kept-as-note-line = { $count ->
    [one] 1 mal inneholder noe en notatmal ikke kan inneholde, og beholdes som et notat.
   *[other] { $count } maler inneholder noe en notatmal ikke kan inneholde, og beholdes som notater.
}
import-scrivener-structure-recovered-texts-line = { $count ->
    [one] 1 tekst som ikke hørte til noe element i permen, overføres i en egen mappe.
   *[other] { $count } tekster som ikke hørte til noe element i permen, overføres i en egen mappe.
}
import-scrivener-structure-project-notes-line = { $count ->
    [one] 1 prosjektnotat overføres i en egen mappe.
   *[other] { $count } prosjektnotater overføres i en egen mappe.
}
import-scrivener-structure-trash-brought-across-line = { $items ->
    [1] Papirkurven overføres: 1 element, som du kan gjenopprette fra papirkurven.
   *[other] Papirkurven overføres: { $items } elementer, { $writing ->
        [0] ingen av dem med tekst
       *[other] { $writing } av dem med tekst
    }, som du kan gjenopprette fra papirkurven.
}
import-scrivener-structure-not-compiled-line = { $count ->
    [one] 1 element som Scrivener holdt utenfor kompileringen, holdes også utenfor eksporter.
   *[other] { $count } elementer som Scrivener holdt utenfor kompileringen, holdes også utenfor eksporter.
}
import-scrivener-structure-media-in-draft-line = { $count ->
    [one] 1 bilde eller fil i manuset blir et notat, siden en bok ikke kan inneholde det.
   *[other] { $count } bilder eller filer i manuset blir notater, siden en bok ikke kan inneholde dem.
}
import-scrivener-structure-left-out-line = { $count ->
    [one] 1 mappe på øverste nivå utelates, med { $items ->
        [one] 1 element
       *[other] { $items } elementer
    }.
   *[other] { $count } mapper på øverste nivå utelates, med { $items ->
        [one] 1 element
       *[other] { $items } elementer
    }.
}
import-scrivener-structure-trash-left-out-line = { $items ->
    [1] Papirkurven blir ikke overført: 1 element.
   *[other] Papirkurven blir ikke overført: { $items } elementer, { $writing ->
        [0] ingen av dem med tekst
       *[other] { $writing } av dem med tekst
    }.
}
import-scrivener-structure-card-image-left-behind-line = { $count ->
    [one] 1 registerkortbilde på et element i manuset blir ikke overført: det ville blitt skrevet ut i boken.
   *[other] { $count } registerkortbilder på elementer i manuset blir ikke overført: de ville blitt skrevet ut i boken.
}
import-scrivener-structure-default-template-not-linked-line = { $count ->
    [one] 1 mappe hadde en standardmal for nye dokumenter i den. I Skribisto kan bare et stikkord i historiebibelen ha en mal, så den koblingen beholdes ikke.
   *[other] { $count } mapper hadde en standardmal for nye dokumenter i dem. I Skribisto kan bare et stikkord i historiebibelen ha en mal, så de koblingene beholdes ikke.
}
import-scrivener-structure-page-break-not-kept-line = { $count ->
    [one] 1 innstilling «Page Break Before» (sideskift før) har ingen plass i Skribisto og beholdes ikke.
   *[other] { $count } innstillinger «Page Break Before» (sideskift før) har ingen plass i Skribisto og beholdes ikke.
}
import-scrivener-structure-compile-as-is-not-kept-line = { $count ->
    [one] 1 innstilling «Compile As-Is» (kompiler uendret) har ingen motsvarighet i Skribisto og beholdes ikke.
   *[other] { $count } innstillinger «Compile As-Is» (kompiler uendret) har ingen motsvarighet i Skribisto og beholdes ikke.
}

## What the import did with the labels, the status list and the dates
import-scrivener-metadata-status-categories-guessed-line = { $count ->
    [one] 1 status som Skribisto ikke kjenner igjen, får en kategori ut fra plassen sin i listen. Sjekk den i Innstillinger ▸ Prosjekt ▸ Statuser.
   *[other] { $count } statuser som Skribisto ikke kjenner igjen, får en kategori ut fra plassen sin i listen. Sjekk dem i Innstillinger ▸ Prosjekt ▸ Statuser.
}
import-scrivener-metadata-dates-unreadable-line = { $count ->
    [one] Datoene til 1 element kunne ikke leses: det får datoen for importen.
   *[other] Datoene til { $count } elementer kunne ikke leses: de får datoen for importen.
}
import-scrivener-metadata-labels-became-tags-line = { $tags ->
    [one] Etikettene blir 1 stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
   *[other] Etikettene blir { $tags } stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
}
import-scrivener-metadata-statuses-became-ladder-line = { $rungs ->
    [one] Statuslisten overføres som prosjektets liste over statuser: { $rungs } status, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
   *[other] Statuslisten overføres som prosjektets liste over statuser: { $rungs } statuser, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
}
import-scrivener-metadata-ladder-seeded-line = { $count ->
    [1] Prosjektet hadde ingen statusliste, så det starter med Skribistos standardstatus.
   *[other] Prosjektet hadde ingen statusliste, så det starter med Skribistos { $count } standardstatuser.
}
import-scrivener-metadata-label-renamed-line = Etikettfeltet het «{ $title }» i Scrivener. Det navnet står i detaljene til hvert stikkord.
import-scrivener-metadata-status-renamed-line = Statusfeltet het «{ $title }» i Scrivener. Det navnet står i detaljene til hver status.
import-scrivener-metadata-none-label-collapsed-line = { $count ->
    [one] Etiketten «{ $name }», som ligger ved siden av Scriveners egen tomme etikett med samme navn, leses som ingen etikett på 1 element.
   *[other] Etiketten «{ $name }», som ligger ved siden av Scriveners egen tomme etikett med samme navn, leses som ingen etikett på { $count } elementer.
}
import-scrivener-metadata-none-status-collapsed-line = { $count ->
    [one] Statusen «{ $name }», som ligger ved siden av Scriveners egen tomme status med samme navn, leses som ingen status på 1 element.
   *[other] Statusen «{ $name }», som ligger ved siden av Scriveners egen tomme status med samme navn, leses som ingen status på { $count } elementer.
}
import-scrivener-metadata-unnamed-label-line = En etikett uten navn får navn etter nummeret sitt, { $id }.
import-scrivener-metadata-unnamed-status-line = En status uten navn får navn etter nummeret sitt, { $id }.
import-scrivener-metadata-tag-name-disambiguated-line = { $count ->
    [one] 1 stikkord får et nytt navn, fordi et annet stikkord allerede har navnet.
   *[other] { $count } stikkord får nye navn, fordi andre stikkord allerede har navnene.
}
import-scrivener-metadata-rung-names-disambiguated-line = { $count ->
    [one] 1 status har samme navn som en annen, så den får et nummer etter navnet. Sjekk den i Innstillinger ▸ Prosjekt ▸ Statuser.
   *[other] { $count } statuser har samme navn som en annen, så hver av dem får et nummer etter navnet. Sjekk dem i Innstillinger ▸ Prosjekt ▸ Statuser.
}
import-scrivener-metadata-unused-labels-skipped-line = { $count ->
    [one] 1 etikett som ingen dokumenter har, importeres ikke.
   *[other] { $count } etiketter som ingen dokumenter har, importeres ikke.
}
import-scrivener-metadata-labels-without-row-line = { $count ->
    [one] Etiketten til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] Etikettene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}
import-scrivener-metadata-statuses-without-row-line = { $count ->
    [one] Statusen til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] Statusene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}
import-scrivener-metadata-unnamed-keyword-line = Et nøkkelord uten navn får navn etter nummeret sitt, { $id }.
import-scrivener-metadata-keywords-without-row-line = { $count ->
    [one] Nøkkelordene til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] Nøkkelordene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}
import-scrivener-metadata-custom-values-without-row-line = { $count ->
    [one] De egendefinerte metadataene til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] De egendefinerte metadataene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}
import-scrivener-metadata-bookmarks-without-row-line = { $count ->
    [one] Bokmerkene til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] Bokmerkene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}
import-scrivener-metadata-targets-without-row-line = { $count ->
    [one] Målet til 1 element som ikke har noen plass i det nye prosjektet, blir ikke overført.
   *[other] Målene til { $count } elementer som ikke har noen plass i det nye prosjektet, blir ikke overført.
}

## What the import does with the keywords, custom metadata, collections, bookmarks, targets,
## the deadline, the auto-complete list and the icons.
import-scrivener-metadata-pov-hint-line = { $count ->
    [1] Etiketten eller feltverdien { $values } samsvarer med oppføringen { $matches } i historiebibelen. Hvis den angir synsvinkelen, setter du den i inspektøren: importen kobler ikke noe.
   *[other] Etikettene eller feltverdiene { $values } samsvarer med oppføringene { $matches } i historiebibelen. Hvis de angir synsvinkler, setter du dem i inspektøren: importen kobler ikke noe.
}
import-scrivener-metadata-checkbox-default-unknown-line = Avkrysningsfeltet «{ $field }» har en standardverdi Skribisto ikke kan lese, så det kan ikke avgjøre hvilke dokumenter som er krysset av som standard. Bare dokumentene som er krysset av ett for ett, får stikkordet.
import-scrivener-metadata-goals-in-other-unit-line = { $count ->
    [one] 1 mål er satt i den andre telleenheten. Det beholdes, og vises når du bytter telleenhet i Innstillinger ▸ Prosjekt ▸ Struktur.
   *[other] { $count } mål er satt i den andre telleenheten. De beholdes, og vises når du bytter telleenhet i Innstillinger ▸ Prosjekt ▸ Struktur.
}
import-scrivener-metadata-counting-differs-line = Scrivener regnet med andre dokumenter i utkastmålet enn Skribisto gjør. Bokens mål teller scenene som tas med i eksporter.
import-scrivener-metadata-writing-days-not-read-line = Skrivedagene «{ $raw }» kan ikke leses, så bokens Tempo regner hver dag som en skrivedag. Endre dem der.
import-scrivener-metadata-script-mode-rows-line = { $count ->
    [one] 1 element var i skriptmodus i Scrivener. Skribisto beholder ordene som prosa, uten filmmanusoppsettet.
   *[other] { $count } elementer var i skriptmodus i Scrivener. Skribisto beholder ordene som prosa, uten filmmanusoppsettet.
}
import-scrivener-metadata-keywords-became-tags-line = { $tags ->
    [one] 1 nøkkelord blir et stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
   *[other] { $tags } nøkkelord blir stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
}
import-scrivener-metadata-keyword-hierarchy-flattened-line = { $count ->
    [one] 1 nøkkelord lå inne i et annet i Scrivener. Stikkord ligger på ett nivå: detaljene til stikkordet sier hvor det lå.
   *[other] { $count } nøkkelord lå inne i andre i Scrivener. Stikkord ligger på ett nivå: detaljene til hvert stikkord sier hvor nøkkelordet lå.
}
import-scrivener-metadata-fields-became-tags-line = { $fields ->
    [one] 1 liste- eller avkrysningsfelt blir { $tags ->
        [one] { $tags } stikkord
       *[other] { $tags } stikkord
    }, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
   *[other] { $fields } liste- og avkrysningsfelt blir { $tags ->
        [one] { $tags } stikkord
       *[other] { $tags } stikkord
    }, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
}
import-scrivener-metadata-collections-became-tags-line = { $tags ->
    [one] 1 samling blir et stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
   *[other] { $tags } samlinger blir stikkord, brukt på { $rows ->
        [one] { $rows } element
       *[other] { $rows } elementer
    }.
}
import-scrivener-metadata-collection-order-lost-line = { $count ->
    [one] Et stikkord har ingen rekkefølge, så rekkefølgen på dokumentene i 1 samling beholdes ikke.
   *[other] Et stikkord har ingen rekkefølge, så rekkefølgen på dokumentene i { $count } samlinger beholdes ikke.
}
import-scrivener-metadata-bookmarks-became-links-line = { $count ->
    [one] 1 bokmerke blir en lenke mellom to notater, eller mellom en scene og en oppføring i historiebibelen: se Lenker og Persongalleri.
   *[other] { $count } bokmerker blir lenker mellom notater, eller mellom scener og oppføringer i historiebibelen: se Lenker og Persongalleri.
}
import-scrivener-metadata-goals-kept-line = { $count ->
    [one] Målet Scrivener satte for 1 dokument, blir dokumentets mål i Skribisto.
   *[other] Målene Scrivener satte for { $count } dokumenter, blir målene deres i Skribisto.
}
import-scrivener-metadata-draft-target-kept-words-line = { $value ->
    [one] Utkastmålet på 1 ord blir bokens mål.
   *[other] Utkastmålet på { $value } ord blir bokens mål.
}
import-scrivener-metadata-draft-target-kept-characters-line = { $value ->
    [one] Utkastmålet på 1 tegn blir bokens mål.
   *[other] Utkastmålet på { $value } tegn blir bokens mål.
}
import-scrivener-metadata-pace-planned-line = Fristen, { $day }, setter opp bokens Tempo, som fordeler ordene på hver skrivedag du valgte i Scrivener, fra og med importdagen.
import-scrivener-metadata-pace-planned-day-off-line = Fristen, { $day }, setter opp bokens Tempo, som fordeler ordene på hver skrivedag du valgte i Scrivener, fra og med importdagen. Som i Scrivener er selve fristdagen en fridag.
import-scrivener-metadata-dictionary-words-line = { $count ->
    [one] 1 autofullføringsord legges i prosjektets personlige ordbok, så det ikke markeres som feilstavet.
   *[other] { $count } autofullføringsord legges i prosjektets personlige ordbok, så de ikke markeres som feilstavet.
}
import-scrivener-metadata-listed-project-line = { $count ->
    [one] 1 opplysning om prosjektet står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } opplysninger om prosjektet står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-project-bookmarks-line = { $count ->
    [one] 1 prosjektbokmerke står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } prosjektbokmerker står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-replacements-line = { $count ->
    [one] 1 erstatning ved kompilering står oppført i notatet «{ $note }» i mappen «{ $folder }». Skribisto utfører den ikke.
   *[other] { $count } erstatninger ved kompilering står oppført i notatet «{ $note }» i mappen «{ $folder }». Skribisto utfører dem ikke.
}
import-scrivener-metadata-listed-auto-complete-line = { $count ->
    [one] 1 autofullføringsoppføring på flere ord står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } autofullføringsoppføringer på flere ord står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-saved-searches-line = { $count ->
    [one] 1 lagret søk står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } lagrede søk står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-custom-metadata-line = { $count ->
    [one] 1 egendefinert metadataverdi som et stikkord ikke kan inneholde, står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } egendefinerte metadataverdier som et stikkord ikke kan inneholde, står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-targets-line = { $count ->
    [one] 1 dokumentmål står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } dokumentmål står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-listed-bookmarks-line = { $count ->
    [one] 1 bokmerke som ingen lenke i Skribisto viser, står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] { $count } bokmerker som ingen lenke i Skribisto viser, står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-targets-on-notes-line = { $count ->
    [one] 1 dokumentmål står på et notat, der teksten ikke telles av noe mål, så det blir ikke et mål.
   *[other] { $count } dokumentmål står på notater, der teksten ikke telles av noe mål, så de blir ikke mål.
}
import-scrivener-metadata-targets-on-split-documents-line = { $count ->
    [one] 1 dokumentmål står på et dokument som deles opp ved overskriftene, og ingen enkeltmål teller kapitlene i det sammen, så det blir ikke et mål.
   *[other] { $count } dokumentmål står på dokumenter som deles opp ved overskriftene, og ingen enkeltmål teller kapitlene i dem sammen, så de blir ikke mål.
}
import-scrivener-metadata-bookmark-ends-without-row-line = { $count ->
    [one] 1 bokmerke fører til et dokument som ikke har noen plass i det nye prosjektet, for eksempel en dokumentmal. Det står oppført etter hvor dokumentet lå i Scrivener.
   *[other] { $count } bokmerker fører til dokumenter som ikke har noen plass i det nye prosjektet, for eksempel dokumentmaler. De står oppført etter hvor dokumentene lå i Scrivener.
}
import-scrivener-metadata-unused-keywords-skipped-line = { $count ->
    [one] 1 nøkkelord som ingen dokumenter har, importeres ikke.
   *[other] { $count } nøkkelord som ingen dokumenter har, importeres ikke.
}
import-scrivener-metadata-list-value-invalid-line = { $count ->
    [one] 1 verdi i listefeltet «{ $field }» svarer ikke til noen av alternativene og importeres ikke.
   *[other] { $count } verdier i listefeltet «{ $field }» svarer ikke til noen av alternativene og importeres ikke.
}
import-scrivener-metadata-undefined-custom-field-line = { $count ->
    [one] 1 verdi hører til et egendefinert felt prosjektet ikke lenger definerer, og som Scrivener heller ikke viser. Den importeres ikke.
   *[other] { $count } verdier hører til egendefinerte felt prosjektet ikke lenger definerer, og som Scrivener heller ikke viser. De importeres ikke.
}
import-scrivener-metadata-collection-members-missing-line = { $count ->
    [one] 1 dokument i samlingen «{ $name }» har ingen plass i det nye prosjektet, eller er borte fra Scrivener-prosjektet.
   *[other] { $count } dokumenter i samlingen «{ $name }» har ingen plass i det nye prosjektet, eller er borte fra Scrivener-prosjektet.
}
import-scrivener-metadata-empty-collections-skipped-line = { $count ->
    [one] 1 samling uten dokumenter importeres ikke.
   *[other] { $count } samlinger uten dokumenter importeres ikke.
}
import-scrivener-metadata-bookmarks-unresolved-line = { $count ->
    [one] 1 bokmerke fører til et dokument Scrivener-prosjektet ikke lenger inneholder, og importeres ikke.
   *[other] { $count } bokmerker fører til dokumenter Scrivener-prosjektet ikke lenger inneholder, og importeres ikke.
}
import-scrivener-metadata-targets-in-pages-line = { $count ->
    [one] 1 dokumentmål teller sider, som Skribisto ikke teller, så det blir ikke et mål.
   *[other] { $count } dokumentmål teller sider, som Skribisto ikke teller, så de blir ikke mål.
}
import-scrivener-metadata-targets-unreadable-line = { $count ->
    [one] 1 mål importeres ikke: verdien er ikke et tall, er under null eller er større enn et mål kan romme.
   *[other] { $count } mål importeres ikke: verdiene er ikke tall, er under null eller er større enn et mål kan romme.
}
import-scrivener-metadata-draft-target-in-pages-line = { $value ->
    [one] Utkastmålet på 1 side blir ikke et mål: Skribisto teller ord eller tegn. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Utkastmålet på { $value } sider blir ikke et mål: Skribisto teller ord eller tegn. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-draft-target-no-book-words-line = { $value ->
    [one] Utkastmålet på 1 ord blir ikke et mål, fordi manuset utgjør flere bøker, eller ingen. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Utkastmålet på { $value } ord blir ikke et mål, fordi manuset utgjør flere bøker, eller ingen. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-draft-target-no-book-characters-line = { $value ->
    [one] Utkastmålet på 1 tegn blir ikke et mål, fordi manuset utgjør flere bøker, eller ingen. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Utkastmålet på { $value } tegn blir ikke et mål, fordi manuset utgjør flere bøker, eller ingen. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-deadline-passed-line = Fristen, { $day }, er passert, så den setter ikke opp bokens Tempo. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-no-writing-day-line = Det er ingen skrivedager igjen fra importdagen til fristen, { $day }, så den setter ikke opp bokens Tempo. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-template-line = Fristen, { $day }, ble lagret i malen, så den setter ikke opp bokens Tempo. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-no-word-goal-line = Fristen, { $day }, setter ikke opp bokens Tempo, fordi utkastet ikke har noe ordmål å planlegge mot. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-character-goal-line = Fristen, { $day }, setter ikke opp bokens Tempo, fordi utkastmålet teller tegn og Tempo teller ord. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-no-book-line = Fristen, { $day }, setter ikke opp Tempo for noen bok, fordi manuset utgjør flere bøker, eller ingen. Den står oppført i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-deadline-unreadable-line = Fristen kan ikke leses, så den setter ikke opp bokens Tempo. Den står oppført slik den var skrevet, i notatet «{ $note }» i mappen «{ $folder }».
import-scrivener-metadata-session-target-words-line = { $value ->
    [one] Øktmålet på 1 ord importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } ord importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-session-target-characters-line = { $value ->
    [one] Øktmålet på 1 tegn importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } tegn importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-session-target-pages-line = { $value ->
    [one] Øktmålet på 1 side importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } sider importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-session-target-calculated-words-line = { $value ->
    [one] Øktmålet på 1 ord, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } ord, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-session-target-calculated-characters-line = { $value ->
    [one] Øktmålet på 1 tegn, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } tegn, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-session-target-calculated-pages-line = { $value ->
    [one] Øktmålet på 1 side, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
   *[other] Øktmålet på { $value } sider, som Scrivener beregnet ut fra fristen og skrivedagene, importeres ikke: i Skribisto er målet for skriveøkten én innstilling for alle prosjekter, i ord. Det står oppført i notatet «{ $note }» i mappen «{ $folder }».
}
import-scrivener-metadata-icons-dropped-line = { $count ->
    [one] 1 element hadde et ikon i permen, som ikke blir overført: Skribisto viser hvert elements ikon ut fra typen.
   *[other] { $count } elementer hadde ikoner i permen, som ikke blir overført: Skribisto viser hvert elements ikon ut fra typen.
}

## What converting the prose did, as the import's report says it.
import-scrivener-prose-unreadable-line = { $count ->
    [one] 1 tekst kunne ikke leses. Den kommer inn tom.
   *[other] { $count } tekster kunne ikke leses. De kommer inn tomme.
}
import-scrivener-prose-comments-unreadable-line = { $count ->
    [one] Kommentarene og de lenkede fotnotene i 1 tekst kunne ikke leses. Ordene de markerte, beholdes.
   *[other] Kommentarene og de lenkede fotnotene i { $count } tekster kunne ikke leses. Ordene de markerte, beholdes.
}
import-scrivener-prose-read-as-plain-text-line = { $count ->
    [one] 1 tekst var lagret som ren tekst i stedet for formatert tekst, og leses som det.
   *[other] { $count } tekster var lagret som ren tekst i stedet for formatert tekst, og leses som det.
}
import-scrivener-prose-inline-note-unmatched-line = { $count ->
    [one] 1 markør for et innebygd notat danner ikke par med en annen og beholdes som tekst.
   *[other] { $count } markører for innebygde notater danner ikke par med en annen og beholdes som tekst.
}
import-scrivener-prose-style-unresolved-line = { $count ->
    [one] 1 stilmarkør viser til en stil prosjektet ikke definerer. Den fjernes, og teksten beholder formateringen sin.
   *[other] { $count } stilmarkører viser til stiler prosjektet ikke definerer. De fjernes, og teksten beholder formateringen sin.
}
import-scrivener-prose-styles-lost-in-export-line = { $count ->
    [one] 1 avsnitt kan være en overskrift som mistet stilen sin da Scrivener 3 eksporterte prosjektet til det eldre formatet sitt, og overføres som et vanlig avsnitt. Sjekk det, eller importer prosjektet det ble eksportert fra.
   *[other] { $count } avsnitt kan være overskrifter som mistet stilen sin da Scrivener 3 eksporterte prosjektet til det eldre formatet sitt, og overføres som vanlige avsnitt. Sjekk dem, eller importer prosjektet de ble eksportert fra.
}
import-scrivener-prose-comment-anchor-without-entry-line = { $count ->
    [one] 1 kommentar eller fotnote hadde mistet innholdet sitt i Scrivener. Ordene den markerte, beholdes, uten den.
   *[other] { $count } kommentarer eller fotnoter hadde mistet innholdet sitt i Scrivener. Ordene de markerte, beholdes, uten dem.
}
import-scrivener-prose-comment-entry-without-anchor-line = { $count ->
    [one] 1 kommentar hadde ingen plass igjen i teksten sin og knyttes til det første avsnittet.
   *[other] { $count } kommentarer hadde ingen plass igjen i teksten sin og knyttes til det første avsnittet.
}
import-scrivener-prose-footnote-entry-without-anchor-line = { $count ->
    [one] 1 lenket fotnote hadde ingen plass igjen i teksten sin, så den settes inn på slutten av den teksten.
   *[other] { $count } lenkede fotnoter hadde ingen plass igjen i tekstene sine, så hver av dem settes inn på slutten av sin egen tekst.
}
import-scrivener-prose-range-comment-reading-line = { $count ->
    [one] 1 kommentar fra en eldre Scrivener ble plassert ut fra en annen tolkning av posisjonen. Sjekk at den står på de riktige ordene.
   *[other] { $count } kommentarer fra en eldre Scrivener ble plassert ut fra en annen tolkning av posisjonen. Sjekk at de står på de riktige ordene.
}
import-scrivener-prose-range-comment-reading-markers-counted-line = { $count ->
    [one] 1 kommentar fra en eldre Scrivener ble plassert ved å telle markørene for de innebygde notatene. Sjekk at den står på de riktige ordene.
   *[other] { $count } kommentarer fra en eldre Scrivener ble plassert ved å telle markørene for de innebygde notatene. Sjekk at de står på de riktige ordene.
}
import-scrivener-prose-range-comment-reading-pictures-not-counted-line = { $count ->
    [one] 1 kommentar fra en eldre Scrivener ble plassert ved å se bort fra bildene. Sjekk at den står på de riktige ordene.
   *[other] { $count } kommentarer fra en eldre Scrivener ble plassert ved å se bort fra bildene. Sjekk at de står på de riktige ordene.
}
import-scrivener-prose-range-comment-approximate-line = { $count ->
    [one] 1 kommentar fra en eldre Scrivener passer ikke nøyaktig med noen tolkning av posisjonen, og kan stå noen tegn feil.
   *[other] { $count } kommentarer fra en eldre Scrivener passer ikke nøyaktig med noen tolkning av posisjonen, og kan stå noen tegn feil.
}
import-scrivener-prose-document-link-unresolved-line = { $count ->
    [one] 1 lenke peker på et dokument importen ikke overførte. Ordene blir stående.
   *[other] { $count } lenker peker på dokumenter importen ikke overførte. Ordene blir stående.
}
import-scrivener-prose-linked-picture-not-read-line = { $count ->
    [1] 1 bilde som var lenket til en fil på disken din, «{ $example }», ble ikke overført.
   *[other] { $count } bilder som var lenket til filer på disken din, for eksempel «{ $example }», ble ikke overført.
}
import-scrivener-prose-heading-repeats-title-line = { $count ->
    [one] 1 tekst begynner med en overskrift som gjentar tittelen, så en eksport kan skrive ut tittelen to ganger.
   *[other] { $count } tekster begynner med en overskrift som gjentar tittelen, så en eksport kan skrive ut tittelen to ganger.
}
import-scrivener-prose-markdown-as-text-line = { $count ->
    [one] 1 avsnitt skrevet i Markdown beholdes som tekst, slik det står.
   *[other] { $count } avsnitt skrevet i Markdown beholdes som tekst, slik de står.
}
import-scrivener-prose-citation-keys-as-text-line = { $count ->
    [one] 1 avsnitt inneholder kildenøkler for et referanseprogram, som beholdes som tekst.
   *[other] { $count } avsnitt inneholder kildenøkler for et referanseprogram, som beholdes som tekst.
}
import-scrivener-prose-placeholders-in-exported-text-line = { $count ->
    [1] 1 Scrivener-plassholder, { $example }, beholdes som ren tekst i det du eksporterer. Erstatt den for hånd.
   *[other] { $count } Scrivener-plassholdere, for eksempel { $example }, beholdes som ren tekst i det du eksporterer. Erstatt dem for hånd.
}
import-scrivener-prose-placeholders-in-other-text-line = { $count ->
    [1] 1 Scrivener-plassholder, { $example }, beholdes som ren tekst i en tekst som ikke eksporteres.
   *[other] { $count } Scrivener-plassholdere, for eksempel { $example }, beholdes som ren tekst i tekster som ikke eksporteres.
}
import-scrivener-prose-ornament-lines-kept-line = { $count ->
    [one] 1 midtstilt linje med ornamenter kan markere et sceneskift og beholdes slik den er skrevet.
   *[other] { $count } midtstilte linjer med ornamenter kan markere sceneskift og beholdes slik de er skrevet.
}
import-scrivener-prose-long-document-line = { $count ->
    [one] 1 tekst er svært lang og kan være treg å åpne.
   *[other] { $count } tekster er svært lange og kan være trege å åpne.
}
import-scrivener-prose-pictures-without-description-line = { $count ->
    [one] 1 bilde har ingen beskrivelse for lesere som ikke kan se det. Du kan legge til en i redigeringsruten.
   *[other] { $count } bilder har ingen beskrivelse for lesere som ikke kan se dem. Du kan legge til en i redigeringsruten.
}
import-scrivener-prose-struck-text-compiled-away-line = { $count ->
    [one] Gjennomstreket tekst i 1 tekst beholdes. Scriveners kompilering utelot den fra boken, men en eksport fra Skribisto skriver den ut.
   *[other] Gjennomstreket tekst i { $count } tekster beholdes. Scriveners kompilering utelot den fra boken, men en eksport fra Skribisto skriver den ut.
}
import-scrivener-prose-compile-deleted-style-printed-line = { $count ->
    [1] Tekst i stilen «{ $example }», som Scriveners kompilering slettet, beholdes som prosa, og en eksport fra Skribisto skriver den ut.
   *[other] Tekst i { $count } stiler som Scriveners kompilering slettet, for eksempel «{ $example }», beholdes som prosa, og en eksport fra Skribisto skriver den ut.
}
import-scrivener-prose-compile-raw-style-printed-line = { $count ->
    [1] Tekst i stilen «{ $example }», som Scriveners kompilering sendte videre som kode for et annet program, beholdes som prosa, og en eksport fra Skribisto skriver den ut.
   *[other] Tekst i { $count } stiler som Scriveners kompilering sendte videre som kode for et annet program, for eksempel «{ $example }», beholdes som prosa, og en eksport fra Skribisto skriver den ut.
}
import-scrivener-prose-left-out-after-document-line = { $count ->
    [one] 1 bit av en skadet fil, etter slutten av den, utelates.
   *[other] { $count } biter av skadede filer, etter slutten av dem, utelates.
}
import-scrivener-prose-left-out-header-or-footer-line = { $count ->
    [one] 1 topptekst eller bunntekst utelates: den er ikke en del av teksten.
   *[other] { $count } topptekster og bunntekster utelates: de er ikke en del av teksten.
}
import-scrivener-prose-left-out-list-label-picture-line = { $count ->
    [one] 1 bilde brukt som punkttegn i en liste utelates.
   *[other] { $count } bilder brukt som punkttegn i lister utelates.
}
import-scrivener-prose-left-out-line = { $count ->
    [one] 1 bit av en fil som ikke hører til noen tekst, utelates.
   *[other] { $count } biter av filer som ikke hører til noen tekst, utelates.
}
import-scrivener-prose-undecodable-characters-line = { $count ->
    [one] 1 tegn kunne ikke dekodes og vises som et erstatningstegn (�) der det sto.
   *[other] { $count } tegn kunne ikke dekodes og vises som erstatningstegn (�) der de sto.
}
import-scrivener-prose-inline-notes-merged-line = { $count ->
    [one] 1 innebygd notat som Scrivener hadde delt der formateringen endret seg, settes sammen igjen.
   *[other] { $count } innebygde notater som Scrivener hadde delt der formateringen endret seg, settes sammen igjen.
}
import-scrivener-prose-inline-notes-joined-across-paragraphs-line = { $count ->
    [1] 1 innebygd notat skrevet ett avsnitt om gangen settes sammen til ett enkelt notat.
   *[other] { $count } innebygde notater skrevet ett avsnitt om gangen settes sammen til notater på flere avsnitt.
}
import-scrivener-prose-blank-notes-dropped-line = { $count ->
    [one] 1 tomt innebygd notat utelates.
   *[other] { $count } tomme innebygde notater utelates.
}
import-scrivener-prose-annotations-became-comments-line = { $count ->
    [one] 1 innebygd merknad ble en kommentar.
   *[other] { $count } innebygde merknader ble kommentarer.
}
import-scrivener-prose-annotation-only-document-kept-line = { $count ->
    [one] 1 dokument inneholdt bare en merknad. Ordene beholdes som prosa.
   *[other] { $count } dokumenter inneholdt bare en merknad. Ordene beholdes som prosa.
}
import-scrivener-prose-preserve-formatting-passages-line = { $count ->
    [one] 1 tekstparti merket «Preserve Formatting» (bevar formatering) kommer inn som vanlig tekst.
   *[other] { $count } tekstpartier merket «Preserve Formatting» (bevar formatering) kommer inn som vanlig tekst.
}
import-scrivener-prose-nested-note-unwrapped-line = { $count ->
    [one] 1 notat inne i en kommentar eller en fotnote beholdes som tekst der det sto.
   *[other] { $count } notater inne i kommentarer eller fotnoter beholdes som tekst der de sto.
}
import-scrivener-prose-style-not-carried-line = { $count ->
    [1] Stilen «{ $example }» har ingen motsvarighet i Skribisto. Teksten i den beholder ordene sine.
   *[other] { $count } stiler, for eksempel «{ $example }», har ingen motsvarighet i Skribisto. Teksten i dem beholder ordene sine.
}
import-scrivener-prose-document-links-dropped-line = { $count ->
    [one] 1 lenke til et annet dokument har ingen plass i Skribisto. Ordene blir stående.
   *[other] { $count } lenker til andre dokumenter har ingen plass i Skribisto. Ordene blir stående.
}
import-scrivener-prose-document-links-kept-line = { $count ->
    [one] 1 lenke til et annet dokument beholdes som en henvisning.
   *[other] { $count } lenker til andre dokumenter beholdes som henvisninger.
}
import-scrivener-prose-other-links-kept-as-text-line = { $count ->
    [one] 1 lenke til et annet prosjekt eller til en fil beholdes som tekst.
   *[other] { $count } lenker til andre prosjekter eller til filer beholdes som tekst.
}
import-scrivener-prose-typed-indents-removed-line = { $count ->
    [one] 1 innrykk skrevet inn i begynnelsen av et avsnitt fjernes.
   *[other] { $count } innrykk skrevet inn i begynnelsen av avsnitt fjernes.
}
import-scrivener-prose-left-indents-not-kept-line = { $count ->
    [one] 1 avsnitt med innrykk fra margen mister innrykket.
   *[other] { $count } avsnitt med innrykk fra margen mister innrykket.
}
import-scrivener-prose-blank-lines-removed-line = { $count ->
    [one] 1 tomt avsnitt mellom to andre fjernes.
   *[other] { $count } tomme avsnitt mellom andre fjernes.
}
import-scrivener-prose-blank-lines-became-scene-breaks-line = { $count ->
    [one] 1 tom linje mellom avsnitt ble et sceneskift.
   *[other] { $count } tomme linjer mellom avsnitt ble sceneskift.
}
import-scrivener-prose-ornaments-became-scene-breaks-line = { $count ->
    [one] 1 linje med ornamenter ble et sceneskift.
   *[other] { $count } linjer med ornamenter ble sceneskift.
}
import-scrivener-prose-table-first-row-header-line = { $count ->
    [one] 1 tabell begynner nå med en overskriftsrad.
   *[other] { $count } tabeller begynner nå med en overskriftsrad.
}
import-scrivener-prose-table-cells-joined-line = { $count ->
    [one] 1 tabellcelle inneholdt flere avsnitt, som nå er slått sammen til ett.
   *[other] { $count } tabellceller inneholdt flere avsnitt, som nå er slått sammen til ett.
}
import-scrivener-prose-formatting-lost-colour-line = { $count ->
    [one] Tekstfarge fjernes i 1 tekst.
   *[other] Tekstfarge fjernes i { $count } tekster.
}
import-scrivener-prose-formatting-lost-highlight-line = { $count ->
    [one] Fargemarkering fjernes i 1 tekst.
   *[other] Fargemarkering fjernes i { $count } tekster.
}
import-scrivener-prose-formatting-lost-small-caps-line = { $count ->
    [one] Kapitéler vises som vanlige bokstaver i 1 tekst.
   *[other] Kapitéler vises som vanlige bokstaver i { $count } tekster.
}
import-scrivener-prose-formatting-lost-all-caps-line = { $count ->
    [one] Tekst som ble vist med store bokstaver, vises slik den ble skrevet, i 1 tekst.
   *[other] Tekst som ble vist med store bokstaver, vises slik den ble skrevet, i { $count } tekster.
}
import-scrivener-prose-formatting-lost-hidden-line = { $count ->
    [one] Skjult tekst utelates i 1 tekst.
   *[other] Skjult tekst utelates i { $count } tekster.
}
import-scrivener-prose-formatting-lost-line = { $count ->
    [one] Formatering som Skribisto ikke har plass til, fjernes i 1 tekst.
   *[other] Formatering som Skribisto ikke har plass til, fjernes i { $count } tekster.
}
import-scrivener-prose-justified-text-not-kept-line = { $count ->
    [one] 1 blokkjustert avsnitt følger eksportstilen i stedet.
   *[other] { $count } blokkjusterte avsnitt følger eksportstilen i stedet.
}
import-scrivener-prose-comment-colours-lost-line = { $count ->
    [one] 1 kommentar mister fargen sin.
   *[other] { $count } kommentarer mister fargen sin.
}
import-scrivener-prose-control-characters-removed-line = { $count ->
    [one] 1 usynlig kontrolltegn fjernes.
   *[other] { $count } usynlige kontrolltegn fjernes.
}
import-scrivener-prose-note-on-heading-lost-line = { $count ->
    [one] 1 fotnote eller kommentar på en kapitteloverskrift kunne ikke bli stående der: en kommentar flyttes til kapitlets første avsnitt, en fotnote utelates.
   *[other] { $count } fotnoter eller kommentarer på kapitteloverskrifter kunne ikke bli stående der: en kommentar flyttes til kapitlets første avsnitt, en fotnote utelates.
}
import-scrivener-prose-media-file-stored-line = { $count ->
    [one] 1 researchfil er nå en ressurs i det nye prosjektet.
   *[other] { $count } researchfiler er nå ressurser i det nye prosjektet.
}
import-scrivener-prose-media-file-not-carried-line = { $count ->
    [one] 1 fil kunne ikke leses eller er for stor til å bli overført. Den blir værende i Scrivener-prosjektet ditt.
   *[other] { $count } filer kunne ikke leses eller er for store til å bli overført. De blir værende i Scrivener-prosjektet ditt.
}

## When the import fails
import-scrivener-error-refused = { $refusal } Ingenting ble skrevet.
import-scrivener-error-question = Prosjektet stiller nå et spørsmål som gjennomgangen ikke besvarte. Velg «Se over importen igjen», og importer deretter. Ingenting ble skrevet.
import-scrivener-error-not-accepted = Før prosjektet kan importeres, må du krysse av i en boks på trinnet Prosjekt, og det ble ikke krysset av. Velg «Se over importen igjen», kryss av i boksen, og importer deretter. Ingenting ble skrevet.
import-scrivener-error-changed = Prosjektet ble endret etter at du gikk gjennom det. Velg «Se over importen igjen», og importer deretter. Ingenting ble skrevet.
import-scrivener-error-choice = Strukturen som ble valgt i gjennomgangen, passer ikke lenger til dette prosjektet. Velg «Se over importen igjen», og importer deretter. Ingenting ble skrevet.

export-title = Eksporter
export-close = Lukk
export-scope-label = Hva
export-format-label = Format
export-style-label = Stil
export-path-label = Fil
export-browse = Bla gjennom…
export-show-non-exportable = Vis ikke-eksporterbare
export-choose-empty = Ingen prosjekter å velge fra.
export-cancel = Avbryt
export-export = Eksporter
export-save-dialog-title = Eksporter til fil
export-section-what = Hva som skal eksporteres
export-section-style = Stil
export-section-destination = Lagringssted
export-custom-selection = Eget utvalg
export-selected-count = { $count } valgt
export-chip-chapters-none = Kapitler: ingen
export-chip-chapters-numbered = Kapitler: nummerert
export-chip-chapters-title = Kapitler: bare tittel
export-chip-chapters-both = Kapitler: nummer + tittel
export-chip-scene-break-glyph = Sceneskift: { $glyph }
export-chip-scene-break-blank = Sceneskift: tom linje
export-chip-scene-break-none = Sceneskift: ingen
export-chip-major-break-glyph = Større skift: { $glyph }
export-chip-major-break-blank = Større skift: tom linje
export-chip-major-break-none = Større skift: ingen
export-chip-major-break-same = Begge skiftnivåene er like
export-chip-spacing-single = Linjeavstand: enkel
export-chip-spacing-onehalf = Linjeavstand: 1½
export-chip-spacing-double = Linjeavstand: dobbel
export-chip-notes-included = Notater tatt med
export-chip-notes-excluded = Notater utelatt
export-format-docx = Word
export-format-odt = LibreOffice
export-format-html = HTML
export-format-markdown = Markdown
export-format-djot = Djot
export-format-text = Tekst
export-format-latex = LaTeX
export-format-epub = EPUB
export-format-pdf = PDF
export-overwrite-title = Vil du erstatte den eksisterende filen?
export-overwrite-text = «{ $name }» finnes allerede. Vil du erstatte den?
export-progress-title = Eksporterer…
export-cancelled = Eksporten ble avbrutt
export-done = Eksporterte { $count ->
    [one] { $count } element
   *[other] { $count } elementer
}
export-open-file = Åpne
export-show-in-folder = Vis i mappe
export-error-title = Kunne ikke eksportere
export-error-details = Detaljer

backup-progress-start = Starter…
backup-progress-retention = Rydder bort gamle sikkerhetskopier…
backup-progress-done = Ferdig
backup-progress-destination = Lagringssted { $i } av { $n }
backup-details = Detaljer
backup-issues-title = Problemer med sikkerhetskopiering
backup-failed-title = Sikkerhetskopiering mislyktes
backup-complete-prune-warning = Sikkerhetskopiering fullført ({ $ok } lagret, { $skipped } allerede oppdatert). Noen gamle sikkerhetskopier kunne ikke fjernes

search = Søk
search-query-placeholder = Søk…
search-query-label = Søk
search-replace-placeholder = Erstatt med…
search-replace-label = Erstatt med
search-replace-toggle = Vis/skjul erstatning
search-replace-all = Erstatt alle
search-opt-case = Skill mellom store og små bokstaver
search-opt-whole-word = Hele ord
search-opt-diacritics = Skill mellom aksenter
search-scope-body = Brødtekst
search-scope-title = Tittel
search-scope-synopsis = Synopsis
search-scope-label = Etikett
search-facet-book = Bøker
search-facet-part = Deler
search-facet-chapter = Kapitler
search-facet-scene = Scener
search-facet-note = Notater
search-facet-folder = Mapper
search-tip-case = Skill mellom store og små bokstaver: store og små bokstaver regnes som forskjellige, så «Elena» og «elena» er separate treff.
search-tip-whole-word = Hele ord: finner bare hele ord, så «katt» blir ikke funnet inne i «kattunge».
search-tip-diacritics = Skill mellom aksenter: bokstaver med aksent regnes som egne bokstaver, så «kafe» gir ikke treff på «kafé».
search-tip-body = Brødtekst: søk i teksten til scener og notater.
search-tip-title = Tittel: søk i titlene til elementene i permen.
search-tip-synopsis = Synopsis: søk i sammendraget til hvert skriveelement.
search-tip-label = Etikett: søk i den korte merknaden som vises under tittelen til et element i permen.
search-tip-comment = Kommentarer: søk i teksten i kommentartråder og svarene på dem. En kommentar handler om manuset og er ikke en del av det, så den har sin egen bryter, og ved erstatning er kommentartreff ikke avkrysset før du krysser dem av.
search-tip-resource = Ressurser: søk i titler, beskrivelser, filnavn og nettadresser for filene og lenkene som er knyttet til elementene dine. Treffene deres vises slik at du finner dem, og en erstatning endrer dem aldri.
search-tip-scratchpad = Kladdeblokker: søk i de private notatene som ligger ved siden av hvert element. Av til du slår det på. Så lenge det er av, endrer en erstatning aldri en kladdeblokk; når det er på, vises treffene som finnes der uten hake, og Erstatt alle endrer dem først når du huker dem av.
search-tip-book = Bøker: bokbeholderen og markørene for start og slutt.
search-tip-part = Deler: skillene på delnivå.
search-tip-chapter = Kapitler: kapitler, uansett hvordan prosjektet lagrer dem.
search-tip-scene = Scener: elementene som inneholder teksten din.
search-tip-note = Notater: frie notater.
search-tip-folder = Mapper: vanlige mapper og skillelinjer for organisering.
search-tip-paratext = En tekst som hører til boken, men ikke til historien: et forord, en dedikasjon, et etterord. Telles aldri med i manuset.
search-tip-preserve-case = Bevar store/små bokstaver: erstatningen får samme store og små bokstaver som det som ble funnet, så «ELENA» blir «MARTA» og «Elena» blir «Marta».
search-tip-replace = Erstatt: vis erstatningsfeltet og Erstatt alle.
search-error = Søk mislyktes: { $message }
search-no-matches = Ingen treff
search-count =
    { $matches ->
        [one] { $matches } treff
       *[other] { $matches } treff
    } i { $items ->
        [one] { $items } dokument
       *[other] { $items } dokumenter
    }
search-count-truncated =
    { $matches ->
        [one] { $matches } treff
       *[other] { $matches } treff
    } i { $items ->
        [one] { $items } dokument
       *[other] { $items } dokumenter
    } (bare de første resultatene)
search-occurrences = { $count }
search-field-body = Brødtekst
search-field-title = Tittel
search-field-synopsis = Synopsis
search-field-label = Etikett
search-field-epigraph = Epigraf
search-field-comment = Kommentar
search-field-comment-reply = Svar
search-field-footnote = Fotnote
search-field-resource = Ressurs
search-field-scratchpad = Kladdeblokk
search-include-in-replace = Ta med i Erstatt alle
search-collapse-all = Fold sammen alle resultater
search-replace-here = Erstatt dette
search-open-in-editor = Åpne i redigeringsruten
search-dismiss = Fjern fra resultatene
search-undo-dismiss = Hent tilbake det sist fjernede resultatet
search-replace-nothing = (ingenting)
search-replace-confirm-title = Vil du erstatte alle treff?
search-replace-confirm-text =
    Vil du erstatte { $occurrences ->
        [one] { $occurrences } forekomst
       *[other] { $occurrences } forekomster
    } av «{ $query }» med «{ $replacement }» i { $items ->
        [one] { $items } dokument
       *[other] { $items } dokumenter
    }? Du kan angre dette fra varselet etterpå.
search-replace-confirm-scratchpads = { $count ->
    [one] Erstatningen endrer også 1 kladdeblokk, dine private notater ved siden av et element.
   *[other] Erstatningen endrer også { $count } kladdeblokker, dine private notater ved siden av elementene.
}
search-replace-done-title = Erstatning fullført
search-replace-done =
    { $occurrences ->
        [one] { $occurrences } forekomst
       *[other] { $occurrences } forekomster
    } erstattet i { $items ->
        [one] { $items } dokument
       *[other] { $items } dokumenter
    }.
search-replace-done-skipped =
    { $occurrences ->
        [one] { $occurrences } forekomst
       *[other] { $occurrences } forekomster
    } erstattet i { $items ->
        [one] { $items } dokument
       *[other] { $items } dokumenter
    }. { $skipped ->
        [one] { $skipped } felt
       *[other] { $skipped } felt
    } hoppet over (endret siden søket).
search-replace-undo = Angre
search-replace-failed-title = Erstatningen mislyktes
search-replace-skipped-title = Ingenting erstattet
search-replace-skipped-body =
    { $fields ->
        [one] Denne teksten
       *[other] { $fields } av disse tekstene
    } er endret siden søket, så { $fields ->
        [one] den ble
       *[other] de ble
    } ikke rørt. Søk på nytt for å se hvor ordene står nå.
search-replace-undo-failed-title = Angring mislyktes
search-preview = Forhåndsvisning
search-preview-empty = Velg et resultat for å forhåndsvise det her
search-preview-no-prose = Dette treffet har ingen redigerbar tekst
search-preview-prompt = Kjør et søk for å se en forhåndsvisning her.
search-preview-open-search = Søk i prosjektet
search-preview-footnote-prompt = Dette treffet er i teksten til en fotnote. Åpne den i fotnotepanelet for å se og redigere den.
search-preview-open-footnotes = Åpne fotnoter

find-placeholder = Finn i dette dokumentet…
find-count = { $current } av { $total }
find-no-results = Ingen resultater
find-close = Lukk søk
find-previous = Forrige treff (Shift+Enter)
find-next = Neste treff (Enter)
find-opt-case = Skill mellom store og små bokstaver
find-opt-whole-word = Hele ord
find-replace-toggle = Vis/skjul erstatning (Ctrl+R)
find-replace-placeholder = Erstatt med…
find-replace = Erstatt
find-replace-all = Erstatt alle
find-preserve-case = Bevar store/små bokstaver

dict-download-title = Laster ned { $name }…
dict-download-done = { $name } er installert
dict-download-failed = Kunne ikke laste ned { $name }: { $error }
dict-removed = { $name } er fjernet
dict-accept-first = Godta lisensen før du laster ned { $name }
settings-dict-tab-installed = Installert
settings-dict-tab-get-more = Hent flere
settings-dict-tab-personal = Personlige ord
dict-installed-empty = Fant ingen ordbøker på denne datamaskinen ennå.
dict-get-more-search = Søk i språk
dict-system-badge = på systemet ditt
dict-download-button = Last ned
dict-downloading = Laster ned…
dict-installed-label = Installert
dict-remove = Fjern
dict-view-license = Vis lisens
dict-approx-size = ~{ $size }
dict-personal-empty = Ingen personlige ord i dette prosjektet ennå.
dict-personal-add = Legg til
dict-personal-placeholder = Legg til et ord…
dict-missing-toast = { $count ->
    [one] Dette prosjektet bruker { $count } ordbok du ikke har installert
   *[other] Dette prosjektet bruker { $count } ordbøker du ikke har installert
}
dict-missing-action = Hent ordbøker
dict-license-title = Lisens for { $name }
dict-license-accept = Godta og last ned
dict-license-cancel = Avbryt
dict-license-close = Lukk
dict-add-button = Legg til ordbok…
dict-add-title = Legg til en ordbok
dict-add-close = Lukk
dict-add-name = Navn
dict-add-name-placeholder = f.eks. Min latinske ordbok
dict-add-code = Språkkode
dict-add-code-placeholder = f.eks. la eller fr-FR-x-custom
dict-add-code-hint = En kort kode du velger selv. Det er denne du velger som språk for et dokument.
dict-add-aff = Affix-fil (.aff)
dict-add-dic = Ordliste (.dic)
dict-add-submit = Legg til
dict-add-cancel = Avbryt
dict-add-name-required = Gi ordboken et navn.
dict-add-code-required = Skriv inn en språkkode.
dict-add-code-invalid = Bruk kun bokstaver, siffer og - _ .
dict-add-code-reserved = Det er koden til en innebygd ordbok. Velg en annen.
dict-add-file-required = Velg en fil.
dict-add-file-missing = Den filen finnes ikke.
dict-add-code-taken = En ordbok for den koden er allerede installert.
dict-add-done = { $name } er lagt til
dict-add-unusable = Disse filene er ikke en brukbar ordbok: { $error }
dict-add-failed = Kunne ikke legge til ordboken: { $error }
inspector-export = Eksporter
inspector-exportable = Ta med i eksport
ctx-number = &Nummerer dette kapittelet
ctx-unnumber = Ikke &nummerer dette kapittelet
inspector-numbering = Nummerering
inspector-numbered = Nummerert
inspector-numbered-tip = Dette kapittelet får sin plass i bokens nummerering. Slå det av for en prolog, en epilog eller et mellomspill.
inspector-numbered-tip-more = Et unummerert kapittel blir stående i boken nøyaktig som før: overskriften, teksten og antall ord røres ikke. Det skrives bare ikke ut noe nummer, og det bruker heller ikke opp et: kapittelet etter en prolog er kapittel én, ikke kapittel to. Å holde det utenfor eksporten er en annen bryter, ovenfor, og den fjerner kapittelet helt fra boken.
inspector-apply-to-children = Bruk på underelementer
inspector-milestone = Dato for milepæl
inspector-milestone-none = Ingen dato
inspector-milestone-clear = Tøm
inspector-tags = Stikkord
inspector-aliases = Også kjent som
inspector-dict-language = Språk
inspector-apply-language-to-children = Bruk språket på underelementer
settings-page-language = Språk
settings-field-dict-language = Språk
dict-tradeoff-hint = Hvert ekstra språk godtar flere ord, så færre feil blir oppdaget.
lang-inherit-hint = Arvet: denne scenen bruker språkene til boken eller prosjektet.
lang-pill-list = Språk
lang-pill-add = Legg til et språk
lang-pill-remove = Fjern { $name }
lang-pill-mute = Slå av stavekontroll for { $name }
lang-pill-unmute = Slå på stavekontroll for { $name }

settings-page-personal-dictionary = Personlig ordbok
settings-user-dict-desc = Ord du legger til her, regnes som riktig stavet overalt i programmet og blir aldri markert igjen.
settings-user-dict-add-placeholder = Legg til et ord…
settings-user-dict-add-label = Legg til et ord
settings-user-dict-word-label = Ord
settings-user-dict-add = Legg til ord
settings-user-dict-search = Filtrer ord
settings-user-dict-count = { $count ->
    [one] { $count } ord
   *[other] { $count } ord
}
settings-user-dict-rename = Gi nytt navn
settings-user-dict-remove = Fjern
settings-user-dict-empty = Ingen ord ennå. Legg til ord stavekontrollen skal overse, eller importer en liste.
settings-user-dict-import = Importer…
settings-user-dict-export = Eksporter…
settings-user-dict-import-tip = Legg til ord fra en ren tekstfil, ett ord per linje. Eksisterende ord beholdes.
settings-user-dict-export-tip = Lagre hele listen i en ren tekstfil, ett ord per linje.
settings-user-dict-txt-filter = Tekstfiler
settings-user-dict-duplicate = Finnes allerede i ordboken
settings-user-dict-imported = Importerte { $count ->
    [one] { $count } ord
   *[other] { $count } ord
} ({ $duplicates } fantes fra før).
settings-user-dict-import-failed = Kunne ikke lese ordlisten: { $error }
settings-user-dict-exported = Lagret { $count ->
    [one] { $count } ord.
   *[other] { $count } ord.
}
settings-user-dict-export-failed = Kunne ikke lagre ordlisten: { $error }

settings-page-text-replacements = Teksterstatning
settings-text-repl-desc = Erstatt forkortelser med hele teksten mens du skriver: «f.eks» blir «for eksempel» i det øyeblikket du skriver et mellomrom eller et skilletegn.
settings-text-repl-enable = Bruk teksterstatninger i dette prosjektet
settings-text-repl-disabled-hint = Slå dette på for å definere forkortelser som utvides mens du skriver.
settings-text-repl-add = Legg til regel
settings-text-repl-trigger-placeholder = Forkortelse
settings-text-repl-replacement-placeholder = Hva det blir til
settings-text-repl-added = La til «{ $trigger }»
settings-text-repl-duplicate = «{ $trigger }» har allerede en regel
settings-text-repl-filter = Filtrer regler
settings-text-repl-count = { $n ->
    [one] 1 regel
   *[other] { $n } regler
}
settings-text-repl-row-enabled = Bruk denne regelen
settings-text-repl-row-name = «{ $trigger }» blir til «{ $replacement }»
settings-text-repl-delete = Slett regelen for { $trigger }
settings-text-repl-deleted = Slettet regelen for «{ $trigger }»
settings-text-repl-empty = Ingen regler ennå.
settings-text-repl-csv-filter = CSV-filer
settings-text-repl-import = Importer…
settings-text-repl-export = Eksporter…
settings-text-repl-imported = Importerte { $added }, hoppet over { $skipped }
settings-text-repl-exported = Eksporterte { $n ->
    [one] 1 regel
   *[other] { $n } regler
}

editor-menu-no-suggestions = Ingen forslag
editor-menu-add-to-dictionary = Legg til «{ $word }» i ordboken
editor-menu-add-words-to-dictionary = Legg til de merkede ordene i ordboken
editor-dict-added = La til «{ $word }» i ordboken din.
editor-dict-added-multi = { $count ->
    [one] La til { $count } ord i ordboken din.
   *[other] La til { $count } ord i ordboken din.
}
toast-undo = Angre

undo-superseded-title = Det trinnet er ikke lenger det siste
undo-superseded-body = Noe annet er endret i prosjektet siden. Angre ville tatt tilbake det i stedet, så ingenting ble angret. Ingenting av det dette trinnet gjorde, er reversert. Bruk Rediger ▸ Angre for å gå tilbake gjennom historikken selv.
undo-failed = Angre mislyktes: { $error }

menu-edit = &Rediger
menu-edit-undo = &Angre
menu-edit-redo = Gjør &om
menu-edit-undo-target = &Angre { $target }
menu-edit-redo-target = Gjør &om { $target }
shortcut-name-edit-undo = Angre
shortcut-name-edit-redo = Gjør om
undo-target-text = siste endring i denne teksten
undo-target-project = siste endring i dette prosjektet
prose-history-reset-title = Skrivehistorikken er nullstilt
prose-history-reset-body = { $count ->
    [one] En åpen scene ble gjenopprettet fra en tidligere tilstand, så skrivehistorikken gjelder ikke lenger.
   *[other] { $count } åpne scener ble gjenopprettet fra en tidligere tilstand, så skrivehistorikken deres gjelder ikke lenger.
}
undo-target-trash = flytting til papirkurven
undo-target-restore = gjenoppretting fra papirkurven
undo-target-delete-forever = permanent sletting
undo-target-replace-all = erstatning i hele prosjektet
undo-target-import = dokumentimporten
undo-target-duplicate = duplisering
undo-target-move = flytting
undo-target-merge = sammenslåing av to scener
undo-target-split = deling av en scene
undo-target-promote = endring av type
undo-target-tidy-titles = opprydding i kapitteltitlene
undo-target-import-tags = import av stikkord
undo-target-import-templates = import av notatmaler
undo-target-capture = arkivering av notatet
undo-target-capture-where = valg av plass for disse notatene
undo-target-create = oppretting
undo-target-remove = sletting
undo-target-rename = navneendring
undo-target-set-label = endring av etikett
undo-target-edit = den endringen
menu-edit-find = &Finn…
menu-edit-find-next = Finn &neste
menu-edit-find-prev = Finn fo&rrige
menu-edit-replace = Finn og &erstatt…
menu-edit-find-in-project = Finn i &prosjektet…
menu-edit-replace-in-project = Erstatt &i prosjektet…
undo-frozen = Angre («Alltid fremover» er på)
redo-frozen = Gjør om («Alltid fremover» er på)
menu-edit-cut = Klipp u&t
menu-edit-copy = &Kopier
menu-edit-paste = &Lim inn
menu-edit-paste-plain = Lim inn &uten formatering
menu-edit-select-all = &Merk alt
shortcut-name-edit-cut = Klipp ut
shortcut-name-edit-copy = Kopier
shortcut-name-edit-paste = Lim inn
shortcut-name-edit-paste-plain = Lim inn uten formatering
shortcut-name-edit-select-all = Merk alt

titlebar-spellcheck-on = Stavekontroll er på. Klikk for å slå den av (F7)
titlebar-spellcheck-off = Stavekontroll er av. Klikk for å slå den på igjen (F7)
titlebar-dim-text-on = Resten av teksten er dempet. Klikk for å vise all teksten tydelig (F8)
titlebar-dim-text-off = Klikk for å dempe resten av teksten (F8)
titlebar-distraction-free = Gå til distraksjonsfri modus (F11)
menu-spellcheck = &Kontroller stavemåte
menu-comments = Ko&mmentarer
settings-page-spellcheck = Stavekontroll
settings-group-spellcheck = Stavekontroll
settings-spellcheck-enabled = Kontroller stavemåten mens jeg skriver
settings-spellcheck-hint = Understreker ord som ingen installert ordbok kjenner. Slår du dette av, stanser all kontroll i alle prosjekter til du slår det på igjen. Vil du slutte å kontrollere bare ett språk, fjerner du haken for det i Språk-feltet for prosjektet eller et element.

trash-title = Papirkurv
trash-empty-state = Papirkurven er tom.
trash-empty-button = Tøm papirkurven…
trash-restore = &Gjenopprett
trash-restore-to = Gjenopprett &til…
trash-delete-forever = &Slett permanent
trash-restored-ok = { $count } gjenopprettet.
trash-restore-error = Kunne ikke gjenopprette: { $error }
trash-restore-orphaned = Den opprinnelige plassen til dette elementet finnes ikke lenger. Velg hvor det skal gjenopprettes.
trash-restore-no-project = Ingen prosjekter er åpne, så det er ingenting å gjenopprette.
trash-delete-no-project = Ingen prosjekter er åpne, så det er ingenting å slette.
trash-empty-confirm-title = Vil du tømme papirkurven?
trash-empty-confirm-text = { $count ->
    [one] { $count } oppføring i papirkurven blir slettet permanent.
   *[other] { $count } oppføringer i papirkurven blir slettet permanent.
} De forsvinner fra papirkurven for godt. Angre kan fortsatt hente dem tilbake helt til du gjør noe annet.
trash-emptied-title = Papirkurven er tømt
trash-emptied-body = Alt i papirkurven ble slettet permanent.
trash-empty-no-project = Ingen prosjekter er åpne, så det er ingen papirkurv å tømme.
trash-delete-forever-confirm-title = Vil du slette permanent?
trash-delete-forever-confirm-text = { $count ->
    [one] { $count } element blir slettet permanent.
   *[other] { $count } elementer blir slettet permanent.
} De forsvinner fra papirkurven for godt. Angre kan fortsatt hente dem tilbake helt til du gjør noe annet.
trash-deleted-title = Slettet permanent
trash-deleted-body = { $count } permanent slettet.
trash-undo = Angre
trash-restore-picker-title = Gjenopprett til…
trash-restore-to-confirm-title = Vil du gjenopprette her?
trash-restore-to-confirm-text = Vil du gjenopprette «{ $item }» i «{ $destination }»?
trash-restore-picker-restore-here = Gjenopprett her
trash-restore-picker-cancel = Avbryt
trash-restore-picker-empty = Ingen permer ennå. Opprett en først.
trash-banner-title = Dette elementet ligger i papirkurven
trash-banner-description = Det vises ikke i disposisjonen eller i eksport før du gjenoppretter det.
trash-banner-restore = Gjenopprett…
stored-plain-banner-title = En del av denne teksten lagres uten formatering
stored-plain-banner-description = En passasje i teksten er nestet for dypt, eller er for lang, til at et prosjekt kan romme den slik den er. Alle ordene lagres som vanlige avsnitt, og resten av teksten lagres uendret. Forenkle passasjen, så lagres den igjen med formateringen.
stored-not-at-all = Ingenting ble endret: en tekst der er nestet for dypt til at et prosjekt kan romme den. Forenkle den og prøv igjen.
trash-tab-tooltip = I papirkurven

settings-styles-sheet-yes = Ja
settings-styles-sheet-no = Nei
settings-styles-sheet-font = Skrift
settings-styles-sheet-indent = Innrykk i første linje
settings-styles-sheet-para-spacing = Avsnittsavstand
settings-styles-sheet-page = Sidestørrelse
settings-styles-sheet-margins = Marger (T/H/B/V)
settings-styles-sheet-title-page = Bokens tittelside
settings-styles-sheet-heading-language = Språk i overskrifter
settings-styles-sheet-auto = Følger teksten
settings-styles-sheet-digits = Siffer
settings-styles-sheet-direction = Tekstretning
settings-styles-sheet-formats = Formater
settings-styles-sheet-all-formats = Alle

settings-styles-editor-group = Stilredigering
settings-styles-editor-missing = Denne stilen er ikke lenger tilgjengelig.

settings-styles-page-letter = Letter
settings-styles-digits-western = Vestlige (0–9)
settings-styles-digits-eastern-arabic = Østarabiske (٠–٩)
settings-styles-direction-ltr = Venstre til høyre
settings-styles-direction-rtl = Høyre til venstre

format-dock-title = Format
format-panel-empty = Plasser markøren i en scene, notat eller synopsis for å se formateringsalternativer.
format-group-marks = Tekst
format-group-block = Avsnitt
format-group-lists = Lister
format-group-tables = Tabell
format-group-breaks = Sceneskift
format-superscript = Hevet
format-subscript = Senket
format-link = Lenke…
link-dialog-insert-title = Sett inn lenke
link-dialog-edit-title = Rediger lenke
link-dialog-text-label = Tekst
link-dialog-text-placeholder = ordene leseren ser
link-dialog-url-label = Lenker til
link-dialog-url-placeholder = example.com
link-dialog-insert = Sett inn
link-dialog-apply = Bruk
link-dialog-cancel = Avbryt
link-dialog-remove = Fjern lenke
link-scheme-refused = Bare nett- og e-postlenker kan åpnes. { $url } ble ikke åpnet.
menu-format-link = Le&nke…
format-clear = Fjern formatering
format-heading = Overskriftsnivå
format-heading-normal = Normal tekst
format-heading-1 = Overskrift 1
format-heading-2 = Overskrift 2
format-heading-3 = Overskrift 3
format-heading-4 = Overskrift 4
format-heading-5 = Overskrift 5
format-heading-6 = Overskrift 6
format-align-left = Juster venstre
format-align-center = Midtstill
format-align-justify = Blokkjuster
format-direction-rtl = Avsnitt fra høyre mot venstre
format-blockquote = Blokksitat
format-list-bullet = Punktliste
format-list-numbered = Nummerert liste
format-indent = Rykk inn
format-outdent = Rykk ut
format-table-insert = Sett inn tabell
format-table-row-above = Sett inn rad over
format-table-row-below = Sett inn rad under
format-table-col-before = Sett inn kolonne foran
format-table-col-after = Sett inn kolonne etter
format-table-row-delete = Slett rad
format-table-col-delete = Slett kolonne
format-table-remove = Fjern tabell

menu-format-marks-bold = &Fet
menu-format-marks-italic = &Kursiv
menu-format-marks-underline = &Understreket
menu-format-marks-strike = &Gjennomstreket
menu-format-marks-superscript = &Hevet
menu-format-marks-subscript = S&enket
menu-format-marks-clear = Fjern for&matering
menu-format-heading = &Overskrift
menu-format-heading-normal = &Normal tekst
menu-format-heading-1 = Overskrift &1
menu-format-heading-2 = Overskrift &2
menu-format-heading-3 = Overskrift &3
menu-format-heading-4 = Overskrift &4
menu-format-heading-5 = Overskrift &5
menu-format-heading-6 = Overskrift &6
menu-format-alignment = &Justering
menu-format-align-left = Juster &venstre
menu-format-align-center = &Midtstill
menu-format-align-justify = &Blokkjuster
menu-format-direction = &Retning
menu-format-direction-auto = &Automatisk
menu-format-direction-ltr = &Venstre mot høyre
menu-format-direction-rtl = &Høyre mot venstre
menu-format-blockquote = &Blokksitat
menu-format-lists = &Lister
menu-format-list-bullet = &Punktliste
menu-format-list-numbered = &Nummerert liste
menu-format-indent = &Rykk inn
menu-format-outdent = Rykk &ut
menu-format-table = &Tabell
menu-format-table-insert = Sett &inn tabell
menu-format-table-2x2 = &2 x 2
menu-format-table-3x3 = &3 x 3
menu-format-table-4x4 = &4 x 4
menu-format-table-row-above = Sett inn rad &over
menu-format-table-row-below = Sett inn rad &under
menu-format-table-col-before = Sett inn kolonne &foran
menu-format-table-col-after = Sett inn kolonne &etter
menu-format-table-row-delete = &Slett rad
menu-format-table-col-delete = Slett &kolonne
menu-format-table-remove = Fje&rn tabell

menu-format-typo-marks = Formatering&smerke
menu-format-typo-nbsp = &Hardt mellomrom
menu-format-typo-nbhyphen = Hard &bindestrek
menu-format-typo-soft-hyphen = &Myk bindestrek
menu-format-typo-nnbsp = &Smalt hardt mellomrom
menu-format-typo-zwsp = Mellomrom med &null bredde
menu-format-typo-word-joiner = &Ordbinder


menu-about = &Om Skribisto…
about-title = Om Skribisto
about-version = Versjon { $version }
about-update-available = Versjon { $version } er tilgjengelig
about-update-see-notes = Se hva som har endret seg
about-update-flathub = Flathub holder denne kopien oppdatert.
about-update-distro = Distribusjonen din holder denne kopien oppdatert.
about-tagline = Et program for å skrive romaner og andre lange skjønnlitterære tekster, skrevet i Rust med verktøysettet Teksilo.
about-license = Utgitt under GNU General Public License, versjon 3.
about-copyright = © { $years } { $holder }
about-close = Lukk
about-whats-new = Nytt i denne versjonen
about-whats-new-title = Nytt i versjon { $version }
about-whats-new-date = Utgitt { $date }
about-whats-new-date-english = Utgitt { $date }. Disse merknadene er på engelsk.
about-copy-version = Kopier versjonsinformasjon
about-copy-version-done = Versjonsinformasjon kopiert
about-copy-version-failed = Versjonsinformasjonen kunne ikke kopieres.
about-links = Lenker
about-link-website = Nettsted
about-link-source = Kildekode
about-link-report = Rapporter et problem
about-built-with = Laget med
about-fonts = Skrifter
about-license-section = Lisens
about-read-license = Les lisensen
about-read-license-of = Les lisensen for { $name }

native-menu-about = Om { $app }
native-menu-hide = Skjul { $app }
native-menu-hide-others = Skjul andre
native-menu-show-all = Vis alle
native-menu-services = Tjenester
native-menu-quit = Avslutt { $app }
native-menu-settings = Innstillinger…
native-menu-window = Vindu
native-menu-minimize = Minimer
native-menu-zoom = Zoom

window-title = { $title } - { $app }
window-title-numbered = { $title } - { $app } (vindu { $n })
window-title-empty = { $app }

first-run-window-title = Velkommen
first-run-title = Sett opp { $app }
first-run-body = { $app } holder innstillingene sine atskilt fra Skribisto, så det starter tomt. Innstillingene dine, nylige prosjekter, ordbøker og vindusoppsett kan kopieres over nå.
first-run-from = Kopier fra
first-run-to = Kopier til
first-run-copy-note = Ingenting flyttes eller fjernes. Skribisto beholder alle sine egne innstillinger og fortsetter å virke nøyaktig som før.
first-run-import = Importer innstillinger
first-run-start-fresh = Start på nytt
first-run-import-failed = Noen innstillinger kunne ikke importeres: { $error }

settings-page-punctuation = Standard for tegnsetting
settings-group-punctuation = Smart tegnsetting
settings-page-work-punctuation = Tegnsetting
settings-punctuation-override = Gi dette prosjektet sine egne regler for tegnsetting
settings-punctuation-override-hint = Av: prosjektet følger programinnstillingen. Disse reglene følger med i .skrib-filen, så en medforfatter som åpner filen, skriver med samme typografi.
settings-punctuation-dashes = Gjør -- om til tankestrek og --- om til lang tankestrek
settings-punctuation-ellipsis = Gjør ... om til ellipse
settings-punctuation-quotes = Gjør anførselstegn og apostrofer typografiske
settings-quote-style = Anførselstegn
settings-quote-style-locale = Språkstandard
settings-quote-style-curly = “Doble”
settings-quote-style-curly-single = ‘Enkle’
settings-quote-style-guillemets = «Sjevroner»
settings-quote-style-low-high = „Lave og høye“
settings-punctuation-spacing = Mellomrom før ; : ! ?
settings-punctuation-spacing-hint = Fransk typografi setter et smalt hardt mellomrom før ; ! ? og et fullt foran :. Dette gjelder bare tekst skrevet på fransk. Mellomrommet innenfor sjevroner « » følger med selve sjevronene.
settings-punctuation-sample = Språket ditt gir
settings-punctuation-app-hint = Det alle prosjekter gjør, med mindre de har egne regler under Prosjekt ▸ Tegnsetting.
settings-punctuation-dialogue = Begynn et avsnitt som skrives som «- » med en replikkstrek
settings-punctuation-dialogue-hint = For språk som markerer replikker med strek i stedet for anførselstegn: fransk, spansk, russisk og andre. Den slår bare inn helt i begynnelsen av et avsnitt.
settings-punctuation-auto-lists = Start en liste fra et avsnitt som skrives som "- ", "* " eller "1. "
settings-punctuation-auto-lists-hint = Avsnittet blir en punktliste eller en nummerert liste. Der replikkstreken er slått på og språket har en, innleder "- " i stedet en replikk. Trykk på Backspace rett etterpå for å få tilbake det du skrev.
# A switch on the same page: suggest the rest of a story bible name while it is typed.
settings-group-name-suggestions = Navn fra historiebibelen
settings-suggest-names = Foreslå navn fra historiebibelen mens du skriver
settings-suggest-names-hint = Resten av navnet vises i grått etter markøren. Trykk Tab for å bruke det. Trykk Escape, eller bare skriv videre, for å se bort fra det.

statusbar-go-to = Gå til…
go-to-placeholder = Søk i permen
go-to-no-matches = Ingen elementer samsvarer med søket.
go-to-results = Treff: { $count }. Første: { $first }
go-to-row = { $name }, { $kind }, { $position } av { $total }
menu-go-to = &Gå til…

# ── Themes (Settings ▸ Appearance & Behaviour ▸ Themes) ──
# One library of themes, for the whole interface and for distraction-free mode.
settings-page-themes = Temaer
settings-themes-description = Et tema farger hele appen, også distraksjonsfri modus. Dupliser et tema for å lage ditt eget, og velg så hvor det skal brukes med «Bruk til…».
settings-themes-filter = Filtrer temaer
settings-themes-count = { $n ->
    [one] 1 tema
   *[other] { $n } temaer
}
# Shown when lines of the library file are damaged. Nothing is deleted.
settings-themes-damaged = { $n ->
    [one] Ett tema i bibliotekfilen kunne ikke leses. Det ligger urørt i filen.
   *[other] { $n } temaer i bibliotekfilen kunne ikke leses. De ligger urørt i filen.
}
settings-themes-builtin-badge = Innebygd
settings-themes-builtin-hint = Et innebygd tema kan ikke endres. Dupliser det for å lage ditt eget.
settings-themes-editor-group = Rediger tema
settings-themes-editor-pick = Velg et tema i listen for å se det her.
# A button opening a short menu: the light theme, the dark theme, distraction-free mode.
settings-themes-use-for = Bruk til…
settings-themes-use-light = Det lyse temaet
settings-themes-use-dark = Det mørke temaet
settings-themes-use-distraction-free = Distraksjonsfri modus
# Second line of a theme's row, after "Light" or "Dark", saying where it is in use.
settings-themes-used-light = brukes som lyst tema
settings-themes-used-dark = brukes som mørkt tema
settings-themes-used-distraction-free = brukes i distraksjonsfri modus
settings-themes-duplicate = Dupliser
settings-themes-delete = Slett
settings-themes-delete-title = Slette dette temaet?
settings-themes-delete-body = «{ $name }» blir slettet. Der det var i bruk, tar standardtemaet over.
settings-themes-export = Eksporter…
settings-themes-export-all = Eksporter alle…
settings-themes-import = Importer…
settings-themes-copy-suffix = kopi
settings-themes-untitled = Tema uten navn
settings-themes-json-filter = Tema (JSON)
settings-themes-imported-n = { $n ->
    [one] 1 tema importert
   *[other] { $n } temaer importert
}
settings-themes-imported-renamed = Omdøpt, fordi navnet allerede var i bruk
settings-themes-import-notices = Noe av det filene inneholdt, ble ikke brukt
settings-themes-import-some-failed = Disse filene ga ikke noe tema
settings-themes-import-unreadable = { $file }: kunne ikke leses
settings-themes-import-not-a-theme = { $file }: ikke en temafil
settings-themes-import-no-themes = { $file }: inneholder ikke noe tema
settings-themes-import-newer = { $file }: laget med en nyere versjon av appen
# $key is the name of a color as written in the file, for instance "panels".
settings-themes-notice-unknown-color = { $theme }: «{ $key }» er ikke en farge denne versjonen kjenner. Den ble utelatt.
settings-themes-notice-unreadable-color = { $theme }: «{ $value }» er ikke en farge ({ $key }). Appen finner ut av den selv.
settings-themes-notice-unknown-appearance = { $theme }: «{ $value }» er verken lyst eller mørkt. Bakgrunnen avgjorde.
settings-themes-not-saved = Temabiblioteket kunne ikke lagres
settings-themes-exported = Tema eksportert
settings-themes-exported-n = { $n ->
    [one] 1 tema eksportert
   *[other] { $n } temaer eksportert
}
settings-themes-export-failed = Kunne ikke eksportere dette temaet
settings-themes-export-nothing = Du har ikke noe eget tema å eksportere.
settings-themes-export-not-written = Kunne ikke skrive { $path }
settings-themes-field-name = Navn
# Whether the theme is a light one or a dark one. The choices are "Light" and "Dark".
settings-themes-field-appearance = Type
settings-themes-colors-group = Farger
settings-themes-colors-hint = Velg fargene du bryr deg om. Appen regner ut alle farger som står på Automatisk, ut fra dem du har valgt.
settings-themes-more-colors-group = Flere farger
# A button beside each color: hand the color back to the app to work out.
settings-themes-automatic = Automatisk
settings-themes-automatic-tip = La appen regne ut denne fargen fra de andre
settings-themes-undo-changes = Angre endringene mine
settings-themes-undo-changes-tip = Sett temaet tilbake slik det var da du åpnet det
# The twelve colors of a theme.
settings-themes-color-background = Bakgrunn
settings-themes-color-text = Tekst
settings-themes-color-accent = Aksent
# The sheet the manuscript is written on.
settings-themes-color-page = Side
settings-themes-color-ink = Manuskripttekst
# The shading drawn around the caret: the sentence or paragraph being written,
# per Editor ▸ "Highlight around the caret".
settings-themes-field-caret-band = Markering rundt markøren
settings-themes-color-panels = Paneler
settings-themes-color-fields = Felt
settings-themes-color-secondary-text = Sekundær tekst
settings-themes-color-borders = Kantlinjer
settings-themes-color-link = Lenker
settings-themes-color-error = Feil
# What is read on what, in a warning about two colors too close to each other.
settings-themes-pair-ink-on-page = Manuskripttekst på siden
settings-themes-pair-ink-on-caret-band = Manuskripttekst på markeringen rundt markøren
settings-themes-pair-text-on-background = Tekst på bakgrunnen
settings-themes-pair-text-on-panels = Tekst på paneler
settings-themes-pair-text-on-fields = Tekst i felt
settings-themes-pair-secondary-on-background = Sekundær tekst på bakgrunnen
settings-themes-pair-secondary-on-panels = Sekundær tekst på paneler
settings-themes-pair-secondary-on-fields = Sekundær tekst i felt
settings-themes-pair-link-on-background = Lenker på bakgrunnen
settings-themes-pair-link-on-page = Lenker på siden
settings-themes-pair-error-on-background = Feil på bakgrunnen
settings-themes-pair-text-on-accent = Tekst på aksenten
settings-themes-pair-accent-on-background = Aksenten på bakgrunnen
# $pair is one of the lines above. $ratio and $required are contrast ratios such as 3.2 and 4.5.
settings-themes-low-contrast-pair = { $pair }: vanskelig å lese. Kontrasten er { $ratio }, og fra { $required } er den behagelig å lese.
settings-themes-fix = Rett opp
# $color is the name of one of the twelve colors.
settings-themes-fix-tip = Flytt «{ $color }» til nærmeste farge som er lett å lese
settings-themes-mismatch-light = Dette temaet er satt til lyst, men bakgrunnen er mørk. Rullefelt og andre detaljer vil se malplasserte ut.
settings-themes-mismatch-dark = Dette temaet er satt til mørkt, men bakgrunnen er lys. Rullefelt og andre detaljer vil se malplasserte ut.
# $colors is a list of color names. The app refuses interface text nobody could read.
settings-themes-floored = Vist justert, fordi grensesnittet ellers ikke kunne leses: { $colors }
settings-themes-preview-group = Forhåndsvisning
settings-themes-preview-interface = Grensesnitt
settings-themes-preview-distraction-free = Distraksjonsfri
# Two sample sentences of a novel, shown on the page in the preview.
settings-themes-preview-prose = Regnet hadde stilnet da hun nådde havnen.
settings-themes-preview-prose-caret = Dette er setningen som skrives akkurat nå.

statusbar-focus-settings = Innstillinger for distraksjonsfri modus
statusbar-focus-no-text = Distraksjonsfri modus. Her er det ingen tekst å skrive i.
statusbar-focus-manage-themes = Behandle temaer…

comments-title = Kommentarer
comments-document-title = Dette dokumentet
comments-empty-project = Ingen kommentarer i dette prosjektet ennå.
comments-empty-document = Ingen kommentarer til dette dokumentet.
comments-filter-all = Alle
comments-filter-open = Åpne
comments-filter-resolved = Løst
comments-filter-orphaned = Foreldreløse
comments-status-open = Åpen
comments-status-resolved = Løst
comments-status-orphaned = Mistet teksten
comments-orphan-snippet = (den kommenterte teksten er borte)
comments-status-unplaced = Ingen tekstposisjon
comments-unplaced-snippet = (ikke forankret i noen tekst)
comments-reply-count = { $count ->
    [one] { $count } svar
   *[other] { $count } svar
}
comments-menu-resolve = Merk som løst
comments-menu-reopen = Åpne igjen
comments-menu-delete = Slett
comments-sort-document = I dokumentrekkefølge
comments-sort-newest = Nyeste først
comments-sort-reader = Gruppert etter leser
comments-unsigned-author = Usignert
comments-agreement = { $count ->
    [one] { $count } leser
   *[other] { $count } lesere
}
comments-menu-add = Legg til kommentar
comments-menu-add-paragraph = Kommenter dette avsnittet
overview-col-comments = Kommentarer
overview-col-total-comments = Kommentarer totalt
comments-card-placeholder = Skriv en kommentar…
comments-card-unknown-author = Ukjent forfatter
comments-unsigned-toast = Kommentarene dine er usignerte: det er ikke angitt noe navn for deg på denne datamaskinen.
comments-unsigned-action = Angi navnet ditt
comments-card-reply = Svar
comments-card-reply-placeholder = Svar…
comments-card-actions = Kommentarhandlinger
comments-reply-actions = Svarhandlinger
comments-menu-delete-reply = Slett svar
comments-menu-delete-all = Slett alle kommentarer her
comments-deleted-toast = Kommentar slettet
comments-reply-deleted-toast = Svar slettet
comments-deleted-all-toast = { $count ->
    [one] { $count } kommentar slettet
   *[other] { $count } kommentarer slettet
}
comments-undo = Angre

analysis-segment = Analyse
analysis-scope-book = Analyserer denne boken
analysis-run = Kjør analyse
analysis-stale = Endret siden analysen ble kjørt
analysis-not-run = Ikke analysert ennå.
analysis-running = Leser manuset…
analysis-failed = Analysen kunne ikke fullføres.
analysis-no-scenes = Ingen scener i denne boken ennå.

analysis-shape = Form

analysis-arrivals = Tilkomst
analysis-arrivals-explainer = Hvordan teksten kom inn i dette prosjektet mens det har vært åpent. Det viser hvilken vei tegnene kom, og ingenting om hvem som skrev dem: en forfatter som skriver utkast et annet sted og limer inn, har limt inn, og en som dikterer, har diktert. Her finnes det ikke noe tall å sikte mot.
analysis-arrivals-scope = Hele prosjektet, ikke bare denne boken.
analysis-arrivals-session = Siden du åpnet det. Når prosjektet lukkes, begynner tellingen på nytt.
analysis-arrivals-nothing = Ingen tekst er kommet inn ennå i denne økten.
analysis-arrivals-typed = Skrevet
analysis-arrivals-pasted = Limet inn
analysis-arrivals-dictated = Diktert
analysis-arrivals-imported = Importert
analysis-arrivals-programmatic = Satt inn for deg
analysis-arrivals-phrases = Flere ord på én gang, fra inndatametoden
analysis-arrivals-count = { $count ->
    [one] { $count } tegn
   *[other] { $count } tegn
}
analysis-arrivals-none = ingen

analysis-words-per-scene = Ord per scene
analysis-median-words = Medianscenen i denne boken er på { $count ->
    [one] { $count } ord.
   *[other] { $count } ord.
}
analysis-median-line = Median: { $count ->
    [one] { $count } ord
   *[other] { $count } ord
}
analysis-dialogue = Dialog
analysis-dialogue-unsupported = Dialog måles ikke for dette språket ennå.
analysis-sentence-length = Setningslengde
analysis-sentence-length-note = Gjennomsnittlig antall ord per setning i hver scene, sammenlignet med denne bokens egen median. Det finnes ingen lengde å sikte mot.
analysis-sentence-variation = Setningsvariasjon
analysis-sentence-variation-note = Hvor langt setningene i hver scene avviker fra scenens eget gjennomsnitt, i ord. Høyere betyr lange og korte setninger om hverandre; lavere betyr setninger av lignende lengde. Ingen av delene er bedre. Scener med bare noen få setninger er utelatt.

analysis-footnote-words = Ord i fotnoter
analysis-footnote-words-count = { $count ->
    [one] { $count } ord står i denne bokens fotnoter, holdt utenfor totalen for manuset.
   *[other] { $count } ord står i denne bokens fotnoter, holdt utenfor totalen for manuset.
}
analysis-footnote-words-pending = Teller fotnotene…

analysis-ignore-empty = Se bort fra tekster der ingenting er skrevet ennå
analysis-empty-hidden = { $count } { $count ->
        [one] tom tekst
       *[other] tomme tekster
    } skjult.
analysis-all-texts-empty = Alle tekstene i denne boken er fortsatt tomme.

binder-filter-count = { $shown } av { $total } vist
binder-filter-clear = Tøm
binder-filter-none = Ingenting samsvarer med «{ $query }».

settings-paratext-intro = For- og etterteksten et nytt prosjekt kan starte med. Hver struktur hører til en utgivertradisjon, og sidetitlene er skrevet på den tradisjonens eget språk. Gi dem gjerne nye navn når prosjektet er opprettet.
settings-paratext-structures = Strukturer
settings-paratext-broken = Kunne ikke leses
settings-paratext-edit = Rediger
settings-paratext-duplicate = Dupliser
settings-paratext-delete = Slett
settings-paratext-new = Ny struktur
settings-paratext-save = Lagre
settings-paratext-editor-hint = Et navn, sidene som skal opprettes før manuset, og sidene som skal opprettes etter det. Hvor de havner, bestemmer du: de er vanlige elementer når prosjektet finnes.


image-insert = Sett inn &bilde…
image-no-project = Åpne et prosjekt før du setter inn et bilde.
image-choose-title = Velg et bilde
image-filter-label = Bilder
image-large-title = Dette er et stort bilde
image-large-text =
    { $name } er på { $megapixels } megapiksler ({ $width }×{ $height }).
    Beholder du det som det er, lagres originalfilen i prosjektet: den følger
    med i alle sikkerhetskopier og all eksport. Optimaliserer du, lagres i stedet
    en mindre kopi, med høyst 2560 piksler på den lengste siden.
image-large-keep = Behold originalen
image-large-downscale = Optimaliser
image-large-remember = Gjør dette fra nå av, ikke spør igjen
image-not-recorded = Bildet ble lagret, men kunne ikke registreres i prosjektet.
image-too-large = «{ $file }» er større enn { $limit } MB, det største bildet Skribisto tar imot.
image-unreadable = «{ $file }» kunne ikke leses.
image-undecodable = «{ $file }» er ikke et PNG-, JPEG- eller WebP-bilde.
image-not-stored = Bildet kunne ikke lagres i «{ $folder }».
image-describe-title = Beskriv bildet
image-describe-explain = Hva bildet viser, for en leser som ikke kan se det. Det er ikke en del av manuset: det blir aldri telt, søkt i eller eksportert som tekst.
image-describe-placeholder = et fyr mot en grå himmel
image-resize-title = Endre størrelse på bildet
image-resize-explain = En prosentandel av størrelsen det vises i nå. 100 lar det være som det er.
image-resize-invalid = Skriv inn et tall mellom 1 og 1000.
image-menu-describe = &Beskriv bildet…
image-menu-resize = &Endre størrelse på bildet…
image-menu-reset-size = &Opprinnelig størrelse
image-menu-view = &Vis bildet
image-menu-open-externally = Åpne i et annet &program

# The image viewer: one picture at a time, opened from a picture in the text or from
# the Gallery. "Fit" shows the whole picture in the window; "100 %" its own pixels.
picture-viewer-title = Bildeviser
picture-viewer-position = { $index } av { $count }
picture-viewer-previous = Forrige
picture-viewer-next = Neste
picture-viewer-zoom-out = Zoom ut
picture-viewer-zoom-in = Zoom inn
picture-viewer-close = Lukk
picture-viewer-fit = Tilpass
picture-viewer-actual-size = 100 %
picture-viewer-open-note = Åpne notatet
picture-viewer-open-externally = Åpne i et annet program
picture-viewer-save-copy = Lagre en kopi…
picture-viewer-save-copy-title = Lagre en kopi av bildet
picture-viewer-saved = Kopien er lagret.
picture-viewer-save-failed = Kopien kunne ikke lagres: { $error }
picture-viewer-loading = Laster inn bildet…
picture-viewer-failed = Dette bildet kan ikke vises. Filen mangler, eller det er ikke et PNG-, JPEG- eller WebP-bilde.

# The Gallery: a notes folder's pictures as thumbnails. It shares the Overview's search,
# chips and order. "First image" shows one tile per note, "All images" one per picture.
gallery-grid-label = Bilder i denne mappen
gallery-search-label = Filtrer galleriet
gallery-mode-first = Første bilde
gallery-mode-all = Alle bilder
gallery-mode-first-hint = Ett miniatyrbilde per notat: notatets første bilde, med antallet andre bilder i det. Gjelder alle åpne gallerier i alle prosjekter.
gallery-mode-all-hint = Ett miniatyrbilde per bilde: alle bildene i alle notatene. Gjelder alle åpne gallerier i alle prosjekter.
gallery-view-nested-hint = Hver undermappe som en flis med de fire første bildene i den; dobbeltklikk på den for å se innholdet. Gjelder alle åpne gallerier i alle prosjekter.
gallery-view-flat-hint = Alle bildene i denne mappen og i undermappene dens, på én gang. Gjelder alle åpne gallerier i alle prosjekter.
gallery-text-notes-hint = Notater uten bilder: viser også notatene som bare inneholder tekst, som fliser med de første ordene i dem. Gjelder alle åpne gallerier i alle prosjekter.
gallery-tile-size = Bildestørrelse
gallery-scope-hint = Gjelder alle åpne gallerier i alle prosjekter.
gallery-breadcrumb-label = Mapper
gallery-breadcrumb-root = Denne mappen
gallery-sort-label = Rekkefølge
gallery-sort-binder = Rekkefølge i permen
gallery-sort-newest-first = Dato lagt til, nyeste først
gallery-sort-oldest-first = Dato lagt til, eldste først
gallery-sort-title-ascending = Tittel, A til Å
gallery-sort-title-descending = Tittel, Å til A
gallery-sort-status = Status, minst ferdige først
gallery-sort-overview = Som sortert i Oversikt
gallery-empty = Ingen bilder her ennå. Et bilde som settes inn i et notat i denne mappen, vises her.
gallery-empty-text-notes-hint = Ingen bilder her ennå. Slå på «Notater uten bilder» for å se tekstnotatene.
gallery-no-match = Ingen bilder samsvarer med disse filtrene.
gallery-clear-filters = Tøm filtrene
gallery-add-images = Legg til bilder…
gallery-add-images-hint = Knytt bilder til denne mappen som ressurser. Du kan også slippe dem her.
gallery-add-images-title = Legg til bilder i denne mappen
gallery-drop-hint = Slipp bilder her for å knytte dem til denne mappen
gallery-tile-picture = { $title }, bilde
gallery-tile-picture-described = { $title }, bilde: { $description }
gallery-more-images = { $count ->
    [1] ett bilde til i dette notatet
   *[other] { $count } bilder til i dette notatet
}
gallery-more-badge = +{ $count }
gallery-tile-text = { $title }, tekstnotat
gallery-tile-folder = { $title }, mappe, { $count ->
    [0] ingen bilder
    [1] ett bilde
   *[other] { $count } bilder
}
gallery-folder-count = { $count ->
    [0] Ingen bilder
    [1] Ett bilde
   *[other] { $count } bilder
}
gallery-unavailable = Bildet er ikke tilgjengelig

cover-heading = Omslag
cover-pick = Velg…
cover-change = Bytt…
cover-view = Vis
cover-remove = Fjern
cover-none = Ingen omslag ennå
cover-missing = Bildefilen mangler i prosjektet
cover-choose-title = Velg et omslag
cover-set = Omslaget er valgt.
cover-cleared = Omslaget er fjernet. Bildet ligger fortsatt i prosjektet.
card-label = Etikett
card-exportable = Eksportert
card-numbered = Nummerert
card-created = Opprettet
card-modified = Endret
card-yes = ja
card-no = nei
card-type = Type
card-position = Posisjon
card-children = Underelementer
card-goal = Mål
card-words = Ord
card-synopsis = Synopsis
card-point-of-view = Synsvinkel
card-aliases = Også kjent som

export-orphan-footnotes-title = Fotnoter uten henvisning
export-comments-dropped =
    { $count ->
        [one] Én kommentar kunne ikke plasseres i den eksporterte teksten og ble utelatt.
       *[other] { $count } kommentarer kunne ikke plasseres i den eksporterte teksten og ble utelatt.
    }
export-orphan-footnotes =
    { $count ->
        [one] Én fotnote har ikke lenger noen henvisning i manuset. Teksten i den kommer ikke med i den eksporterte boken.
       *[other] { $count } fotnoter har ikke lenger noen henvisning i manuset. Teksten i dem kommer ikke med i den eksporterte boken.
    }


footnotes-title = Fotnoter
footnotes-insert = Sett inn &fotnote
footnotes-empty = Ingen fotnoter ennå. Plasser markøren i en scene, og bruk + ovenfor eller Ctrl+Alt+F.
footnotes-filter-all = Alle
footnotes-filter-document = Dette dokumentet
footnotes-filter-orphaned = Foreldreløse
footnotes-orphaned = Ingenting viser lenger til denne fotnoten
footnotes-untitled-home = Uten tittel
footnotes-body-placeholder = selve fotnoten
footnotes-insert-tooltip = Sett inn en fotnote ved markøren (Ctrl+Alt+F)
footnotes-actions = Handlinger for fotnote
footnotes-delete = &Slett fotnoten og henvisningen til den
footnotes-no-project = Åpne et prosjekt før du setter inn en fotnote.
footnotes-no-caret = Plasser markøren i teksten til en scene for å sette inn en fotnote der.
footnotes-not-created = Fotnoten kunne ikke legges til i prosjektet.
footnotes-deleted-toast = Fotnote slettet
footnotes-undo-delete = Angre

import-document-title = Importer dokumenter
import-document-close = Lukk
import-document-step-files = Filer
import-document-step-review = Gjennomgang
import-document-step-destination = Plassering
import-document-step-reconcile = Slå sammen
import-document-reconcile-hint = Noen av disse elementene har du allerede. Angi hva som skal skje med hvert av dem.
import-document-reconcile-all-new = Ingenting i denne filen samsvarer med prosjektet ditt: alle elementene legges til som nye.
import-document-duplicate-returns = Disse filene er flere kopier av det samme manuset som kommer tilbake. Importer dem én om gangen: samsvar kan bare finnes mellom én returnert kopi og prosjektet ditt, så flere importert sammen ville legge til en ekstra kopi av boken i stedet for å slå den sammen.
import-document-hunk-added = Ta dette nye avsnittet
import-document-hunk-removed = Forkast dette avsnittet
import-document-hunk-changed = Ta denne omskrivingen
import-document-col-stray-prose = Teksten
import-document-stray-as-paratext = Behold som paratekst
import-document-stray-discard = Forkast teksten
import-document-col-current = I prosjektet ditt
import-document-col-incoming = I denne filen
import-document-col-status = Status
import-document-col-action = Hva som skal gjøres
import-document-status-identical = Lik
import-document-status-editor-edited = De har redigert den
import-document-status-you-edited = Du har redigert den
import-document-status-conflict = Begge har redigert den
import-document-status-different = Forskjellig
import-document-status-new = Ny
import-document-status-missing = Ikke i denne filen
import-document-status-moved = Flyttet
import-document-action-comments-only = Bare kommentarer
import-document-action-take-import = Ta denne versjonen
import-document-action-keep-current = Behold min
import-document-action-create-new = Legg til som ny
import-document-action-ignore = Hopp over
import-document-compare = Sammenlign
import-document-compare-legend = Din versjon sammenlignet med versjonen i denne filen. Skrivebeskyttet.
import-document-compare-close = Lukk
import-document-drop-title = Slipp dokumenter her
import-document-drop-hint = Markdown (.md), Word (.docx), OpenDocument (.odt) og ren tekst (.txt)
import-document-browse = Bla gjennom…
import-document-move-up = Flytt opp
import-document-move-down = Flytt ned
import-document-remove-file = Fjern
import-document-file-count = { $count ->
    [one] 1 fil
   *[other] { $count } filer
}
import-document-no-files = Ingen filer valgt ennå.
import-document-col-included = Importer
import-document-col-title = Tittel
import-document-col-type = Type
import-document-col-words = Ord
import-document-col-breaks = Skift
import-document-col-comments = Kommentarer
import-document-col-footnotes = Fotnoter
import-document-col-epigraph = Epigraf
import-document-col-source = Kilde
import-document-level-rules = Overskriftsnivåer
import-document-level-n = Overskrift { $level }
import-document-add-top-level = Legg til toppnivå
import-document-add-top-level-tooltip = Sett inn en bok over alle analyserte elementer, for kapittelfiler uten bokoverskrift
import-document-destination = Plassering
import-document-destination-hint = Velg en perm eller et element: nye elementer havner inne i en mappe, eller etter en scene.
import-document-destination-empty = Ingen permer ennå. Opprett en først.
import-document-plan-empty = Ingenting å importere ennå.
import-document-pictures = { $count ->
    [1] Ett bilde følger med disse dokumentene.
   *[other] { $count } bilder følger med disse dokumentene.
}
import-document-summary = { $rows ->
    [one] 1 element
   *[other] { $rows } elementer
} · { $breaks ->
    [one] 1 sceneskift
   *[other] { $breaks } sceneskift
}
import-document-back = Tilbake
import-document-cancel = Avbryt
import-document-analyse = Neste
import-document-analysing = Leser dokumenter…
import-document-step-analysing = Leser
import-document-cancel-analysis = Stopp lesingen
import-document-analyse-failed = Dokumentene kunne ikke leses.
import-document-details = Detaljer
import-document-import = Importer
import-document-done = { $count ->
    [one] 1 element importert
   *[other] { $count } elementer importert
}
import-document-undo = Angre
import-diagnostic-file-unreadable = «{ $path }» kunne ikke leses: { $detail }. De andre filene importeres likevel.
import-diagnostic-nested-too-deep = «{ $path }» ble ikke lest: innholdet er nestet mer enn { $limit } nivåer dypt. Ingen virkelige dokumenter kommer i nærheten av det, og å lese det kunne få Skribisto til å krasje, så det er utelatt. De andre filene importeres likevel.
import-diagnostic-archive-too-large = «{ $path }» ble ikke lest: det er en komprimert fil laget for å pakkes ut til noe langt større enn den er, noe som kunne bruke opp minnet og få Skribisto til å krasje, så den er utelatt. De andre filene importeres likevel.
import-diagnostic-lossy-decode = { $count ->
    [one] Ett tegn i «{ $path }» kunne ikke dekodes. Lagre filen på nytt som UTF-8 for å beholde det.
   *[other] { $count } tegn i «{ $path }» kunne ikke dekodes. Lagre filen på nytt som UTF-8 for å beholde dem.
}
import-diagnostic-decoded-from-bom = «{ $path }» ble dekodet som { $detail }, ikke UTF-8.
import-diagnostic-empty-file = «{ $path }» er tom.
import-diagnostic-no-headings = «{ $path }» har ingen overskrifter, så den kommer inn som ett element.
import-diagnostic-unsupported-format = Ingenting kan lese «.{ $detail }»-filer, så «{ $path }» ble hoppet over.
import-diagnostic-front-matter-not-flat = Metadatablokken (front matter) i «{ $path }»: «{ $detail }» er ikke en enkel verdi og ble hoppet over.
import-diagnostic-footnotes-degraded = { $count ->
    [one] Én fotnote i «{ $path }» kommer inn som ren tekst: fotnoter leses ikke fra Markdown.
   *[other] { $count } fotnoter i «{ $path }» kommer inn som ren tekst: fotnoter leses ikke fra Markdown.
}
import-diagnostic-footnote-not-carried = { $count ->
    [one] Én fotnote i «{ $path }» kunne ikke tas med. De andre ble tatt med.
   *[other] { $count } fotnoter i «{ $path }» kunne ikke tas med. De andre ble tatt med.
}
import-diagnostic-raw-html-dropped = { $count ->
    [one] Én blokk med rå HTML i «{ $path }» ble forkastet.
   *[other] { $count } blokker med rå HTML i «{ $path }» ble forkastet.
}
import-diagnostic-nested-break-dropped = { $count ->
    [one] Ett sceneskift inne i et sitat eller en liste i «{ $path }» ble forkastet. Bare et skift på en egen linje beholdes.
   *[other] { $count } sceneskift inne i sitater eller lister i «{ $path }» ble forkastet. Bare et skift på en egen linje beholdes.
}
import-diagnostic-image-not-ingested-format = I «{ $path }» er bildet «{ $detail }» i et format Skribisto ikke kan vise, så det ble utelatt. Bilder i PNG, JPEG, WebP, GIF, TIFF eller BMP kommer inn; lagre det i et av disse formatene og sett det inn for hånd.
import-diagnostic-image-not-ingested-remote = I «{ $path }» ligger bildet «{ $detail }» på nettet. Bilder lastes aldri ned under en import, så det ble utelatt.
import-diagnostic-image-not-ingested-outside = I «{ $path }» ligger bildet «{ $detail }» utenfor dokumentet og mappen det ligger i, så det ble utelatt. Bare bilder som er lagret i dokumentet, eller i dokumentets egen mappe, kommer inn.
import-diagnostic-image-not-ingested-missing = I «{ $path }» ble bildet «{ $detail }» ikke funnet, så det ble utelatt.
import-diagnostic-image-not-ingested-too-large = I «{ $path }» er bildet «{ $detail }» større enn et prosjekt godtar, så det ble utelatt.
import-diagnostic-image-not-ingested-unreadable = I «{ $path }» kunne ikke bildet «{ $detail }» leses som et bilde, så det ble utelatt.
import-diagnostic-image-not-ingested-heading = I «{ $path }» står bildet «{ $detail }» i en overskrift. Hver overskrift blir tittelen på et element i permen, og en tittel kan ikke inneholde bilder, så bildet ble utelatt.
import-diagnostic-image-not-ingested-note = I «{ $path }» står bildet «{ $detail }» i en fotnote, en sluttnote eller en kommentar. Disse beholder ordene sine, men ingen bilder, så det ble utelatt.
import-diagnostic-image-not-ingested-html = I «{ $path }» er bildet «{ $detail }» skrevet som HTML, og en import utelater HTML, så det ble utelatt sammen med den. Skriv det som et Markdown-bilde for å få det med.
import-diagnostic-image-not-ingested-document-full = I «{ $path }» ble bildet «{ $detail }» utelatt: bildene i dette dokumentet er til sammen mer enn én import tar inn. Importer dokumentet i deler, eller sett inn resten for hånd.
import-diagnostic-picture-first-frame-only = I «{ $path }» kommer det animerte bildet «{ $detail }» inn som et stillbilde av den første rammen. Bilder i et prosjekt beveger seg ikke.
import-diagnostic-duplicate-title = «{ $title }» forekommer { $count } ganger. Hvis du har importert disse filene før, blir de duplisert.
import-diagnostic-heading-level-jump = «{ $title }» hopper fra overskriftsnivå { $from } til { $to }; elementet plasseres ett nivå under det overordnede.
import-diagnostic-illegal-combination = «{ $title }» inneholder tekst, men en { $kind } kan ikke inneholde tekst. Importen holdes tilbake til du endrer typen eller utelater elementet. Ellers importeres ingenting i det hele tatt.
import-diagnostic-tracked-changes-flattened = { $path } var midt i en revisjon: { $count ->
    [one] { $count } sporet endring ble godtatt
   *[other] { $count } sporede endringer ble godtatt
}, og slettinger ble utført. Det er den endelige teksten. Vil du heller beholde noe av din egen ordlyd, bruker du Sammenlign i det siste trinnet.
import-diagnostic-tracked-changes-flattened-by = { $path } var midt i en revisjon: { $count ->
    [one] { $count } sporet endring fra { $names } ble godtatt
   *[other] { $count } sporede endringer fra { $names } ble godtatt
}, og slettinger ble utført. Det er den endelige teksten. Vil du heller beholde noe av din egen ordlyd, bruker du Sammenlign i det siste trinnet.
import-diagnostic-text-box-dropped = { $count ->
    [one] { $path } inneholder { $count } tekstboks. Teksten i den står utenfor dokumentets flyt, så det er umulig å si hvor den hører hjemme i et manus. Den importeres ikke.
   *[other] { $path } inneholder { $count } tekstbokser. Teksten i dem står utenfor dokumentets flyt, så det er umulig å si hvor den hører hjemme i et manus. De importeres ikke.
}
import-diagnostic-embedded-object-dropped = { $count ->
    [one] { $path } inneholder { $count } innebygd objekt: et diagram, en formel eller lignende. Ingenting i et manus kan inneholde det.
   *[other] { $path } inneholder { $count } innebygde objekter: et diagram, en formel eller lignende. Ingenting i et manus kan inneholde dem.
}
import-diagnostic-field-flattened = { $count ->
    [one] { $path } inneholder { $count } felt: et sidetall, en kryssreferanse, en dato. Det beholder teksten det sist viste, og oppdateres ikke lenger.
   *[other] { $path } inneholder { $count } felt: et sidetall, en kryssreferanse, en dato. Hvert av dem beholder teksten det sist viste, og oppdateres ikke lenger.
}
import-diagnostic-unknown-style-level = { $path } bruker stilen «{ $detail }», som ser ut som en overskrift, men ikke angir noe nivå. Disse avsnittene importeres som brødtekst i stedet for å bli plassert på et gjettet nivå.
import-diagnostic-comment-unanchored = Kommentaren «{ $detail }» i { $path } kunne ikke knyttes til ordene den gjaldt. Den beholdes på elementet sitt, der du kan flytte den.
import-diagnostic-comment-not-carried = Kommentaren «{ $detail }» i { $path } importeres ikke, fordi ingenting i filen kommer inn som tekst den kan knyttes til. Kopier den fra filen hvis du trenger den.
import-diagnostic-comment-replies-flattened = { $count ->
    [one] { $count } svar i { $path } viste til en kommentar som ikke finnes i filen, så det kommer inn som en egen kommentar.
   *[other] { $count } svar i { $path } viste til en kommentar som ikke finnes i filen, så de kommer inn som egne kommentarer.
}
import-diagnostic-prose-not-verbatim = { $count ->
    [one] { $count } avsnitt i { $path } kunne ikke tas med med formateringen nøyaktig slik den var, så det kommer inn som ren tekst. Sammenlign det med originalen.
   *[other] { $count } avsnitt i { $path } kunne ikke tas med med formateringen nøyaktig slik den var, så de kommer inn som ren tekst. Sammenlign dem med originalen.
}
import-diagnostic-styled-spaces-not-carried = { $count ->
    [one] I { $path } var { $count } strekning med mellomrom understreket eller gjennomstreket, for eksempel en linje til utfylling. Skribisto beholder ingen av strekene på mellomrom alene, så den kommer inn som vanlige mellomrom, eller ikke i det hele tatt der den begynner eller avslutter et avsnitt.
   *[other] I { $path } var { $count } strekninger med mellomrom understreket eller gjennomstreket, for eksempel linjer til utfylling. Skribisto beholder ingen av strekene på mellomrom alene, så de kommer inn som vanlige mellomrom, eller ikke i det hele tatt der de begynner eller avslutter et avsnitt.
}
import-diagnostic-list-nesting-flattened = { $count ->
    [one] { $count } listepunkt i { $path } var nestet mer enn { $limit } nivåer dypt. Det kommer inn på nivå { $limit }, det dypeste Skribisto beholder, med ord og formatering.
   *[other] { $count } listepunkter i { $path } var nestet mer enn { $limit } nivåer dypt. De kommer inn på nivå { $limit }, det dypeste Skribisto beholder, med ord og formatering.
}
import-diagnostic-table-read-as-paragraphs = { $count ->
    [one] { $count } tabell i { $path } har en rad som er langt bredere enn resten, for skjev til å settes opp som et rutenett. Cellene kommer inn som avsnitt, etter hverandre, med ord og formatering.
   *[other] { $count } tabeller i { $path } har en rad som er langt bredere enn resten, for skjeve til å settes opp som et rutenett. Cellene kommer inn som avsnitt, etter hverandre, med ord og formatering.
}
import-diagnostic-spaces-shortened = { $count ->
    [one] { $count } rekke med mellomrom i { $path } var lengre enn { $limit } mellomrom, og kommer inn forkortet til { $limit }. Alle ordene rundt den er med.
   *[other] { $count } rekker med mellomrom i { $path } var lengre enn { $limit } mellomrom, og kommer inn forkortet til { $limit }. Alle ordene rundt dem er med.
}
import-diagnostic-epigraph-not-carried = «{ $title }» innledes med en epigraf, men en { $kind } kan ikke ha en. Sitatet beholdes i stedet øverst i teksten.
import-diagnostic-epigraph-placement-ambiguous = En epigraf står mellom «{ $title }» og «{ $below }» og kan høre til begge. Den ble gitt til «{ $title }», som er der en epigraf vanligvis står.
import-document-diagnostics = { $errors ->
    [0] { $warnings ->
            [one] 1 ting du bør vite
           *[other] { $warnings } ting du bør vite
        }
   *[other] { $errors ->
            [one] 1 fil kunne ikke leses
           *[other] { $errors } filer kunne ikke leses
        }
}
import-document-diagnostics-none = Ingenting å rapportere.

versions-title = Versjoner
versions-scope-synopsis = Synopsis
versions-scope-prose = Tekst
versions-scope-scratchpad = Kladdeblokk
versions-loading = Ser gjennom sikkerhetskopiene dine…
versions-empty = Ingen tidligere versjon av dette ennå
versions-empty-scratchpad = Ingen tidligere versjon av denne kladdeblokken ennå
versions-error = Kunne ikke lese sikkerhetskopiene dine. Ingenting er tapt, men listen kan være ufullstendig
versions-did-not-exist = Fantes ikke ennå { $date }
versions-deleted-after = Slettet en gang etter { $date }
versions-unreadable = { $count ->
    [one] { $count } sikkerhetskopi kunne ikke leses
   *[other] { $count } sikkerhetskopier kunne ikke leses
}
versions-thinned = { $count ->
    [one] Eldre versjoner tynnes ut etter hvert. Prosjektets egen historikk har allerede forkastet { $count } tidligere tilstand av denne teksten.
   *[other] Eldre versjoner tynnes ut etter hvert. Prosjektets egen historikk har allerede forkastet { $count } tidligere tilstander av denne teksten.
}
versions-source-backup = Fra en sikkerhetskopi
versions-source-project = Fra prosjektets egen historikk
versions-list-caption = En oppføring per endring, ikke per sikkerhetskopi
versions-pick-a-version = Velg en versjon for å se hva som endret seg
versions-earliest = Den tidligste registrerte versjonen. Det finnes ingenting eldre å sammenligne den med.
versions-no-change = Ingenting endret seg i denne delen av elementet
versions-formatting-only = Bare formateringen er endret her. Ordene er de samme
versions-show-unchanged = Vis uendret
versions-hide-unchanged = Skjul uendret
versions-next-change = Neste endring
versions-near = i nærheten av «{ $text }»
versions-words-added = { $count ->
    [one] { $count } ord lagt til
   *[other] { $count } ord lagt til
}
versions-words-removed = { $count ->
    [one] { $count } ord fjernet
   *[other] { $count } ord fjernet
}
versions-blocks-moved = { $count ->
    [one] { $count } avsnitt flyttet
   *[other] { $count } avsnitt flyttet
}
versions-pin = Fest sikkerhetskopien denne versjonen kom fra. Automatisk opprydding sletter den aldri
versions-unpin = Løsne sikkerhetskopien denne versjonen kom fra. Automatisk opprydding kan slette den igjen
versions-pinned-only = Vis bare festede versjoner
versions-pin-note = Bare versjoner fra en sikkerhetskopi kan festes. Å feste beholder en fil, og prosjektets egen historikk er ikke en fil.
versions-pinned-empty = Ingenting her er festet ennå
versions-pinned-empty-log = Ingenting her er festet ennå. Bare versjoner fra en sikkerhetskopi kan festes. Å feste beholder en fil, og prosjektets egen historikk er ikke en fil.
versions-range-filter = Vis bare versjoner mellom to datoer
versions-filtered-empty = Ingen versjoner samsvarer med filtrene du har satt
versions-clear-filters = Tøm filtrene
versions-last-30-days = Siste 30 dager
versions-restore-button = Gjenopprett denne versjonen
versions-restore-confirm-title = Vil du erstatte denne teksten med versjonen fra { $date }?
versions-restore-confirm-scratchpad-title = Vil du erstatte disse notatene med versjonen fra { $date }?
versions-restore-confirm-text = Det du har nå, erstattes med teksten dette elementet hadde { $date }.
versions-restore-confirm-scratchpad = Notatene i denne kladdeblokken erstattes med dem den inneholdt { $date }.
versions-restore-confirm-with-comments = Det du har nå, erstattes med teksten dette elementet hadde { $date }. { $count ->
    [one] { $count } kommentar er forankret i den nåværende teksten og kan bli foreldreløs.
   *[other] { $count } kommentarer er forankret i den nåværende teksten og kan bli foreldreløse.
}
versions-restore-confirm-undo-note = Det tas en sikkerhetskopi først, og Ctrl+Z angrer dette i ett trinn.
versions-restored-toast = Gjenopprettet versjonen fra { $date }
versions-undo = Angre
versions-restore-row-gone = Det elementet finnes ikke lenger i dette prosjektet
versions-restore-trashed = Det elementet ligger i papirkurven, så teksten kan ikke endres. Gjenopprett det fra papirkurven først.
versions-restore-no-home = Dette elementet har endret type siden da, og den gamle teksten har ingen plass i det
versions-restore-no-safety-copy = Sikkerhetskopien ble ikke tatt, så ingenting ble endret
versions-restore-failed = Gjenopprettingen mislyktes: { $error }
versions-restore-backup-busy = En sikkerhetskopi kjører allerede. Prøv igjen om et øyeblikk
versions-restore-in-backup-file = Du ser på en sikkerhetskopifil. Åpne selve prosjektet for å gjenopprette i det
versions-restore-no-project = Ingen prosjekter er åpne
versions-recreate-button = Hent tilbake…
versions-recreate-picker-title = Hvor skal det plasseres?
versions-recreate-picker-empty = Dette prosjektet har ingen perm å legge det i
versions-recreate-picker-confirm = Hent det tilbake hit
versions-recreate-picker-cancel = Avbryt
versions-recreate-untitled = dette elementet
versions-recreate-confirm-title = Vil du hente tilbake «{ $item }»?
versions-recreate-confirm-text = Det legges til i { $destination }, med teksten det hadde { $date }.
versions-recreate-confirm-undo-note = Angre i meldingen som følger, fjerner det straks igjen.
versions-recreated-toast = «{ $item }» er tilbake i prosjektet ditt
versions-recreated-partial-toast = { $count ->
    [one] «{ $item }» er tilbake, men én av tekstene kunne ikke leses
   *[other] «{ $item }» er tilbake, men { $count } av tekstene kunne ikke leses
}
versions-recreate-already-here = Det elementet finnes allerede i prosjektet ditt
versions-recreate-no-destination = Velg et sted i permen å legge det
versions-recreate-unreadable = Den sikkerhetskopien kunne ikke leses, så ingenting ble lagt til
versions-recreate-failed = Kunne ikke hente det tilbake: { $error }
versions-changed-percent = { $percent } % av dette er endret
versions-hidden-paragraphs = { $count ->
    [one] … { $count } uendret avsnitt …
   *[other] … { $count } uendrede avsnitt …
}

timeline-title = Gå tilbake i tid
timeline-coverage = { $count ->
    [one] { $count } versjon registrert, går tilbake til { $oldest }
   *[other] { $count } versjoner registrert, går tilbake til { $oldest }
}
timeline-loading = Ser gjennom prosjektets historikk…
timeline-empty = Ingen versjon av dette prosjektet er registrert ennå
timeline-no-changes = Ingenting har endret seg siden da
timeline-no-text-changes = Ingen tekst har endret seg siden da
timeline-slider-label = Registrert versjon
timeline-series-name = Prosjektstørrelse
timeline-bars-caption = Hver stolpe er en registrert versjon, like høy som prosjektet var da. Den uthevede er den du ser på.
timeline-bars-caption-periods = For mange versjoner til å vise én og én, så hver stolpe er én { $period }, like høy som prosjektet var ved slutten av den.
timeline-unit-hour = time
timeline-unit-day = dag
timeline-unit-week = uke
timeline-unit-month = måned
timeline-range-filter = Vis bare versjoner mellom to datoer
timeline-range-empty = Ingen versjoner ble registrert mellom de datoene
timeline-open-period = Åpne denne perioden
timeline-show-all = Vis hele historikken
timeline-changed-since = { $count ->
    [one] { $count } element er forskjellig mellom { $date } og prosjektet ditt nå
   *[other] { $count } elementer er forskjellige mellom { $date } og prosjektet ditt nå
}
timeline-kind-added = Skrevet siden
timeline-kind-removed = Ikke lenger i prosjektet
timeline-kind-changed = Redigert siden
timeline-kind-moved = Flyttet siden
timeline-not-yet-written = Dette fantes ikke ennå på det tidspunktet
timeline-no-text-of-its-own = Dette har ingen egen tekst. Det er en overskrift for det som ligger inni
timeline-reader-close = Lukk
timeline-reader-stamp = Slik det var { $date }
timeline-reader-loading = Åpner den registrerte versjonen…
timeline-reader-unreadable = Denne registreringen kunne ikke leses. Sikkerhetskopien kan være flyttet, slettet eller ligge på en disk som ikke er koblet til.
timeline-reader-compared = Slik det var { $date }, sammenlignet med hvordan det er nå
timeline-reader-diff-legend = Gjennomstreket er borte siden da; understreket er lagt til.
timeline-reader-view-label = Hva som skal vises
timeline-reader-view-diff = Endringer
timeline-reader-view-text = Tekst
timeline-reader-deleted = Dette finnes ikke lenger i prosjektet ditt. Du kan lese det og kopiere det ut herfra.
timeline-prose-only-record = Dette punktet kommer fra prosjektets egen historikk, som bare tar vare på tekst, så det som er slettet eller flyttet siden, kan ikke vises. Velg en sikkerhetskopi for det.

settings-sec-extensions = Utvidelser

settings-group-games-forward = Alltid fremover
settings-games-forward-toggle = Spill «Alltid fremover»
settings-games-forward-hint =
    Mens du spiller, kan ingenting du har skrevet tas tilbake: Backspace, Delete,
    Klipp ut, dra og slipp og Angre er slått av i flatene du velger nedenfor.
    Du kan fortsatt skrive, lime inn, formatere og bevege deg fritt. Utkastet bare vokser.
settings-games-session-warning =
    Dette valget gjelder bare økten: det lagres aldri. Når du lukker prosjektet eller
    avslutter Skribisto, slutter spillet alltid, og alt du skrev mens du spilte,
    kan angres igjen fra det øyeblikket.
settings-group-games-scope = Hvor det gjelder
settings-games-in-prose = Teksten i manuset
settings-games-in-synopsis = Synopser
settings-games-scope-hint =
    Kommentarer, fotnoter og titler fryses aldri: det er der du noterer rettelsen
    du nettopp har forbudt deg selv å gjøre.
settings-games-inert-warning =
    «Alltid fremover» er på, men gjelder ingenting. Kryss av for minst én flate ovenfor,
    ellers endrer det ingenting mens du skriver.

games-title = Skrivelek
games-forward-name = Alltid fremover
games-forward-blurb =
    Skriv utkast uten å ta noe tilbake. Sletting, utklipping og angring er slått av
    mens du spiller. Skriv neste setning i stedet for å rette den forrige.
games-forward-playing = Spiller: sletting er slått av
games-forward-idle = Spiller ikke
games-session-note = Slutter når du lukker prosjektet.
games-scope-prose-and-synopsis = Gjelder teksten og synopsene dine.
games-scope-prose = Gjelder teksten din.
games-scope-synopsis = Gjelder synopsene dine.
games-scope-nothing = Gjelder ingenting ennå. Velg en flate i Innstillinger.
games-settings-link = Innstillinger for skrivelek…
statusbar-games-forward = Alltid fremover
statusbar-games-forward-tooltip =
    «Alltid fremover» er på: sletting, utklipping og angring er slått av mens du
    skriver utkast. Klikk for å slutte å spille.
goal-progress-words = { $g ->
    [one] { $count } av { $goal } ord
   *[other] { $count } av { $goal } ord
}
goal-progress-characters = { $g ->
    [one] { $count } av { $goal } tegn
   *[other] { $count } av { $goal } tegn
}
goal-count-words = { $n ->
    [one] { $count } ord
   *[other] { $count } ord
}
goal-count-characters = { $n ->
    [one] { $count } tegn
   *[other] { $count } tegn
}
goal-unit-words = Ord
goal-unit-characters = Tegn

inspector-goal = Mål
inspector-goal-none = Intet mål

overview-col-goal = Mål
overview-excluded-from-export = Utelatt fra eksporten, så det teller ikke med i noen total

goal-subtree-total-words = { $count ->
    [one] { $items } mål her inne utgjør til sammen { $words } ord
   *[other] { $items } mål her inne utgjør til sammen { $words } ord
}
goal-subtree-total-characters = { $count ->
    [one] { $items } mål her inne utgjør til sammen { $words } tegn
   *[other] { $items } mål her inne utgjør til sammen { $words } tegn
}

new-work-goal-unit = Tell i
new-work-goal-unit-hint = Brukes for alle mål for ord eller tegn i dette prosjektet. Kan endres senere.

settings-group-goal-unit = Mål
settings-goal-unit-switch-title = Bytt telleenhet
settings-goal-unit-switch-text = Målene og milepælene som allerede er satt for dette prosjektet, ble angitt i { $from }. Å bytte til { $to } regner dem ikke om, så alle eksisterende tall leses nå som { $to }.
settings-goal-unit-switch-informative = Ingenting går tapt. Bytt tilbake når som helst for å få den opprinnelige tolkningen igjen, og oppdater deretter målene du vil beholde.
settings-goal-unit-switch-confirm = Bytt

goal-distribute-action = Fordel…
distribute-title = Fordel målet
distribute-empty = Det er ingenting her inne å fordele målet på.
distribute-weight = Fordel
distribute-weight-length = Etter lengde
distribute-weight-rows = Etter antall deler
distribute-weight-even = Jevnt
distribute-overwrite = Erstatt mål som allerede er satt
distribute-col-item = Element
distribute-col-current = Nå
distribute-col-proposed = Etter
distribute-total = Til sammen blir dette { $total }, mot et mål på { $goal }.
distribute-over-budget = Målene som allerede er satt her inne, utgjør { $over } mer enn beholderens eget. Øk målet for beholderen, senk deres, eller erstatt dem.
distribute-apply = Fordel
distribute-cancel = Avbryt

milestone-target-gone = Mål slettet
milestone-no-target = Intet mål
milestone-add = Legg til
milestone-add-label = Hva som skal nås
milestone-date-label = Dato for milepæl
milestone-target-label = Antall ord som skal nås

pace-summary-title = Hvor boken står
pace-summary-remaining = { $words } igjen
pace-summary-open = Åpne planen
pace-summary-close = Lukk
pace-summary-dont-show = Ikke vis dette ved åpning
pace-summary-menu = Skriveplan…

menu-help-topics = &Hjelpeemner
menu-help-shortcuts = Hurtig&taster…
menu-help-screen-reader = &Bruke skjermleser
menu-help-website = Skribisto på &nettet
menu-help-report = &Rapporter et problem…
menu-help-report-translation = Rapporter en oversettelses&feil…
menu-help-check-updates = Se etter opp&dateringer
menu-command-palette = &Kommandopalett…

learn-help-topics = Hjelpeemner
learn-shortcuts = Hurtigtaster
learn-website = Skribisto på nettet
learn-report-translation = Rapporter en oversettelsesfeil

help-window-title = Hjelp
help-filter-topics = Filtrer emner
help-no-matching-topic = Ingen emner samsvarer.
help-topic-missing = Dette emnet er ikke lenger tilgjengelig.
help-back = Tilbake
help-not-translated = Denne siden er ikke oversatt ennå, så den vises på engelsk.
help-report-translation = Rapporter en oversettelsesfeil på denne siden

help-section-getting-started = Komme i gang
help-section-writing = Skriving
help-section-reviewing = Gjennomgang
help-section-exchanging = Få tekst inn og ut
help-section-keeping = Ta vare på arbeidet ditt
help-section-extensions = Utvidelser

help-topic-getting-started = Ditt første prosjekt
help-topic-screen-reader = Bruke Skribisto med skjermleser
screen-reader-offer-title = En skjermleser kjører
screen-reader-offer-text = Skribisto har en side om bruk med skjermleser: hvordan vinduet er bygd opp, og hvilke taster som tar deg til hver del av det.
screen-reader-offer-open = Åpne veiledningen
screen-reader-offer-never = Ikke vis dette igjen
help-topic-writing-model = Hvordan en bok settes sammen
help-topic-drafts-and-old-versions = Ta vare på et eldre utkast
help-topic-goals-and-pace = Mål og tempo
help-topic-pictures = Bilder og galleriet
help-topic-resources = Filer og lenker til researchen din
help-topic-scratchpad = Private notater ved siden av hvert element
help-topic-names-in-italics = Navn som blir kursive mens du skriver
help-topic-themes = Temaer og dine egne farger
help-topic-comments = Kommentarer
help-topic-round-trip = Sende boken til en leser
help-topic-export = Eksportere
help-topic-import-documents = Importere dokumenter
help-topic-import-projects = Hente inn et helt prosjekt
help-topic-import-scrivener = Fra Scrivener
help-topic-backups-and-versions = Sikkerhetskopier og versjoner
help-topic-two-computers = Arbeid på to datamaskiner
help-topic-report-translation-errors = Rapportere en oversettelsesfeil

command-palette-placeholder = Skriv inn en kommando

shortcut-name-binder-duplicate = Dupliser
shortcut-name-comments-add = Legg til kommentar
shortcut-name-comments-add-paragraph = Kommenter avsnitt
shortcut-name-spellcheck-toggle = Kontroller stavemåte
shortcut-name-editor-tab-close = Lukk fane
shortcut-name-editor-tab-pin = Fest eller løsne fane
shortcut-name-corkboard-edit-synopsis = Rediger kortets synopsis
shortcut-name-editor-save = Lagre
shortcut-name-work-export = Eksporter…
shortcut-name-work-new = Nytt prosjekt
shortcut-name-work-open = Åpne prosjekt
shortcut-name-window-new = Nytt vindu
shortcut-name-work-close = Lukk prosjekt
shortcut-name-work-import-scrivener = Importer Scrivener-prosjekt…
shortcut-name-work-import-scrivener-report = Vis rapporten fra Scrivener-importen
shortcut-name-app-settings = Innstillinger
shortcut-name-settings-close = Lukk innstillinger
shortcut-name-app-quit = Avslutt
shortcut-name-editor-insert-footnote = Sett inn fotnote
shortcut-name-format-scene-break = Sett inn sceneskift
shortcut-name-format-major-scene-break = Sett inn større sceneskift
shortcut-name-format-link = Sett inn lenke
shortcut-name-format-mark-nbsp = Sett inn hardt mellomrom
shortcut-name-format-mark-nbhyphen = Sett inn hard bindestrek
shortcut-name-format-mark-nnbsp = Sett inn smalt hardt mellomrom
shortcut-name-format-mark-zwsp = Sett inn mellomrom med null bredde
shortcut-name-go-next = Neste
shortcut-name-go-prev = Forrige
shortcut-name-go-to = Gå til
shortcut-name-outline-toggle = Vis/skjul disposisjonen
shortcut-name-preview-toggle = Vis/skjul forhåndsvisningsfeltet
shortcut-name-view-fullscreen = Slå fullskjerm av/på
shortcut-name-view-focus-mode = Slå distraksjonsfri modus av/på
shortcut-name-editor-size-increase = Større tekst
shortcut-name-editor-size-decrease = Mindre tekst
shortcut-name-editor-size-reset = Tilbakestill tekststørrelse
shortcut-name-editor-find = Finn
shortcut-name-editor-replace = Erstatt
shortcut-name-editor-find-next = Neste treff
shortcut-name-editor-find-prev = Forrige treff
shortcut-name-search-show = Søk i prosjektet
shortcut-name-binder-show = Vis permen
shortcut-name-trash-show = Vis papirkurven
shortcut-name-comments-show = Vis kommentarene
shortcut-name-games-show = Vis skrivelekene
shortcut-name-inspector-show = Vis inspektøren
shortcut-name-format-show = Vis formateringspanelet
shortcut-name-document-comments-show = Vis kommentarene til dette dokumentet
shortcut-name-footnotes-show = Vis fotnotene
shortcut-name-versions-show = Vis versjonene
shortcut-name-scratchpad-show = Vis kladdeblokken
shortcut-name-preview-show = Vis forhåndsvisningen av søket
shortcut-name-timeline-show = Gå tilbake i tid
shortcut-name-side-end-toggle = Vis/skjul høyre panel
shortcut-name-search-replace = Erstatt i prosjektet
shortcut-name-outline-open-to-side = Åpne ved siden av
shortcut-name-help-topics = Hjelpeemner
shortcut-name-help-close = Lukk hjelp
shortcut-name-help-shortcuts = Hurtigtaster
shortcut-name-help-screen-reader = Bruke Skribisto med skjermleser
shortcut-name-help-website = Skribisto på nettet
shortcut-name-help-report = Rapporter et problem
shortcut-name-help-report-translation = Rapporter en oversettelsesfeil
shortcut-name-translation-report-close = Lukk oversettelsesrapporten
shortcut-name-help-check-updates = Se etter oppdateringer
update-check-behind = Versjon { $version } er tilgjengelig.
update-check-current = Du kjører den nyeste versjonen.
update-check-failed = Kunne ikke se etter en nyere versjon. { $error }
shortcut-name-command-palette = Kommandopalett
help-section-reference = Hva ting er

help-concept-scene-break = Sceneskift
help-concept-major-scene-break = Større sceneskift
help-concept-find-in-prose = Finn i teksten
help-concept-write-in-italics = Skriv i kursiv
help-concept-story-bible = Historiebibel
help-concept-goal-unit = Ord eller tegn
help-concept-goal-progress = Fremdrift
help-concept-manuscript-words = Hva som regnes som manus
help-concept-exportable = Utelatt fra eksporten
help-concept-distribute = Fordele et mål
help-concept-subtree-total = Hva målene her inne utgjør til sammen
help-concept-milestone = Milepæl
help-concept-pace-plan = Tempoplan

help-concept-tag = Stikkord
help-concept-label = Etikett
help-concept-point-of-view = Synsvinkel
help-concept-epigraph = Epigraf
help-concept-footnote = Fotnote
help-concept-chapter-mode = Kapittelform
help-concept-comment = Kommentar
help-concept-backup = Sikkerhetskopi
help-concept-version = Versjon
help-concept-trash = Papirkurv
help-concept-spellcheck = Stavekontroll
help-concept-search-replace = Søk og erstatt
help-concept-note-template = Notatmal
help-concept-story-bible-entry = Oppføring i historiebibelen
help-concept-text-replacement = Teksterstatning
help-concept-smart-punctuation = Smart tegnsetting
help-concept-export-style = Eksportstil
help-concept-round-trip-marks = Returmarkører

epigraph-mark-attribution = Kildelinje
epigraph-mark-attribution-tip = Merk linjen markøren står i som sitatets kilde, så den skrives ut som en kildeangivelse
margin-lane-name = Margmerker
margin-lane-provider-comments = Kommentarer
margin-lane-provider-story-bible = Oppføring i historiebibelen
margin-lane-provider-story-bible-hint = I visningen I teksten for et notat: hvor oppføringen er nevnt, og scenene som fortelles gjennom dens øyne. Markerer også navnene i selve teksten.
margin-lane-mark-point-of-view = Fortalt herfra
margin-lane-mark-named-here = Navngitt her
margin-lane-provider-comments-hint = Der en kommentar er knyttet til teksten
margin-lane-provider-search = Søketreff
margin-lane-provider-search-hint = Alle treff for det du sist søkte etter, uansett hvor i dokumentet de er
margin-lane-provider-boundaries = Hvor hvert dokument starter
margin-lane-provider-boundaries-hint = En strek øverst i hver scene i en strøm, så du ser hvor du er
margin-lane-provider-spelling = Stavemåte
margin-lane-provider-spelling-hint = Der stavekontrollen har markert et ord. Av med mindre du ber om det: det viser en maskins mening om teksten din
margin-lane-spelling = { $word }, mulig feilstaving
margin-lane-search-hit = { $text }, treff { $index } av { $total }
margin-lane-search-current = { $text }, treff { $index } av { $total }, det du står på
margin-lane-boundary = Starten på { $title }
margin-lane-boundary-untitled = et dokument uten tittel
settings-page-margin-lane = Margmerker
settings-desc-margin-lane = Stripen ved siden av rullefeltet, og hva den viser
settings-margin-lane-enabled = Vis margfeltet
settings-margin-lane-enabled-hint = Den samme bryteren som Vis ▸ Margmerker.
settings-margin-lane-enabled-more = Det sier aldri at noe er galt: det viser deg hvor ting er, og overlater til deg hva du gjør med det.
settings-group-margin-lane-marks = Hva det markerer
settings-margin-lane-no-providers = Ingenting markerer feltet ennå.
settings-group-margin-lane-texture = Dialogtekstur
settings-margin-lane-texture = Vis dialogteksturen
settings-margin-lane-texture-hint = Én stolpe per avsnitt: hvor langt det er, og hvor mye av det som er replikker.
settings-margin-lane-texture-more = Måles ikke for språk uten en kartlagt konvensjon, der stolpen bare viser lengden.
settings-group-margin-lane-surfaces = Hvor det vises
settings-margin-lane-surface-editor = Tekstredigering
settings-margin-lane-surface-stream = Strømmer
settings-margin-lane-surface-search-preview = Søkeforhåndsvisning
menu-margin-lane = &Margmerker
menu-dim-text = &Demp resten av teksten

status-preset-drafting = Utkastskriving
status-preset-passes = Revisjonsrunder
status-preset-plume = Plume Creator
status-todo = Å gjøre
status-draft = Utkast
status-revised = Revidert
status-final = Endelig
status-outline = Disposisjon
status-first-edit = 1. revisjon
status-second-edit = 2. revisjon
status-done = Ferdig
status-plume-draft-1 = 1. utkast
status-plume-draft-2 = 2. utkast
status-plume-draft-3 = 3. utkast
status-plume-edit-1 = 1. revisjon
status-plume-edit-2 = 2. revisjon
status-plume-edit-3 = 3. revisjon
status-plume-proofread = Korrekturlest
status-plume-finished = Fullført
new-work-statuses = Arbeidsflyt
new-work-statuses-hint = Stadiene du fører en scene gjennom. Du kan gi dem nye navn, endre rekkefølgen eller legge til flere når som helst.
new-work-statuses-contents = Trinn: { $names }
status-none = Ingen status
inspector-status = Status
overview-col-status = Status
overview-status-mixed = delene under er ikke like
help-concept-status = Status
status-completion-title = Hvor boken står
status-completion-headline = { $done } av { $total } scener er ferdige
status-completion-empty = Ingen scener ennå. Dette leser manuset, så det fylles ut mens du skriver.
status-completion-open = Hvor boken står…

settings-page-statuses = Statuser
settings-desc-statuses = Gi nytt navn til, endre rekkefølgen på, legg til og fjern stadiene du fører en scene gjennom
settings-statuses-add = Legg til status
settings-statuses-add-placeholder = Nytt statusnavn
settings-statuses-desc =
    Stadiene en scene går gjennom, i rekkefølge, fra minst ferdig øverst til mest
    ferdig nederst. Den rekkefølgen er det «mindre ferdig enn» betyr overalt ellers
    i programmet, så ordne dem slik arbeidsprosessen din faktisk går.
settings-statuses-apply-preset = Bruk en forhåndsinnstilling…
settings-statuses-preset-applied = { $added ->
    [one] 1 status lagt til
   *[other] { $added } statuser lagt til
}
settings-statuses-preset-refused = Dette prosjektet har allerede en statusstige. Forhåndsinnstillinger fyller bare en tom stige. Slett trinnene du ikke vil ha, først.
settings-statuses-duplicate = «{ $name }» står allerede på denne stigen
settings-statuses-added = La til «{ $name }»
settings-statuses-move-up = Flytt opp (mindre ferdig)
settings-statuses-move-down = Flytt ned (mer ferdig)
settings-statuses-details-placeholder = Hva dette stadiet betyr (valgfritt)
settings-statuses-name-label = Statusnavn
settings-statuses-category-label = Fremdrift
settings-statuses-delete = Slett «{ $name }»
settings-statuses-delete-in-use = { $count ->
    [one] Slett «{ $name }»: 1 element har denne statusen og mister den
   *[other] Slett «{ $name }»: { $count } elementer har denne statusen og mister den
}
settings-statuses-deleted = Slettet «{ $name }»
settings-statuses-deleted-in-use = { $count ->
    [one] Slettet «{ $name }». 1 element har ikke lenger noen status.
   *[other] Slettet «{ $name }». { $count } elementer har ikke lenger noen status.
}
settings-statuses-empty-title = Ingen arbeidsflyt ennå
settings-statuses-empty-body = En status forteller hvor langt en scene er kommet. Legg til en ovenfor, eller start fra en forhåndsinnstilling.
status-category-planned = Planlagt
status-category-drafting = Skrives
status-category-needs-work = Må bearbeides
status-category-revised = Revidert
status-category-final = Endelig

## Long-operation progress (shared::progress_text). The backend reports phase
## codes it cannot translate; these are their labels. `progress-percent` is the
## toast body on its own, `progress-percent-with-label` with the phase after it.
progress-percent = { $percent } %
progress-percent-with-label = { $percent } % · { $label }
progress-import-opening = Åpner prosjektet…
progress-import-outline = Leser disposisjonen…
progress-import-converting = Konverterer kapitler og scener…
progress-import-writing = Skriver .skrib-filen…
progress-import-done = Ferdig
progress-import-structure = Finner ut av strukturen…
progress-export-start = Starter…
progress-export-writing = Skriver…
progress-project-reading = Leser prosjektet…
# Settings: the open project's section title, "Work: <its title>".
settings-sec-work-titled = Prosjekt: { $title }

## Project-import notices (shared::import_warnings::notices): one line of the
## Plume / Manuskript warnings list each. $file, $folder, $title, $name, $field
## and $error are data (file names, titles, a parser's own message) and stay as
## they are. $container is "single-file" or "folder"; $kind is "scene", "note",
## "synopsis" or "title".
import-notice-flattened-rich-texts = { $count ->
    [one] Én tekst var nøstet dypere enn et Skribisto-prosjekt kan romme; ordene ble beholdt som ren tekst, uten formatering.
   *[other] { $count } tekster var nøstet dypere enn et Skribisto-prosjekt kan romme; ordene ble beholdt som ren tekst, uten formatering.
}
import-notice-free-text-badges = { $count ->
    [one] Ett sceneskilt ser ut som fritekst snarere enn en liste over statuser, så det ble beholdt som elementets etikett i stedet for å bli et stikkord.
   *[other] { $count } ulike sceneskilt ser ut som fritekst snarere enn en liste over statuser, så de ble beholdt som elementenes etiketter i stedet for å bli stikkord.
}
import-notice-separator-text-dropped = Skillelinjen «{ $name }» inneholdt tekst, som det ikke er plass til i et Skribisto-prosjekt; teksten ble ikke importert.
import-notice-separator-without-scene = Skillelinjen «{ $name }» hadde ingen scene foran seg i kapitlet sitt å knyttes til, så den ble ikke importert.
import-notice-chapter-without-scenes = Kapitlet «{ $name }» har ingen scener, så skillelinjene i det ble ikke importert.
import-notice-rich-text-unconverted = Noe formatert tekst kunne ikke konverteres ({ $error }); den ble ikke importert.
import-notice-unresolved-cross-link = En lenke til oppføring nr. { $number } i persongalleriet kunne ikke følges: oppføringen mangler eller lå i papirkurven.
import-notice-read-copy = Prosjektets kopi { $container ->
    [single-file] som én fil
   *[folder] som mappe
} ble lest.
import-notice-read-copy-dated = Prosjektets kopi { $container ->
    [single-file] som én fil
   *[folder] som mappe
} (sist endret { $day }) ble lest.
import-notice-original-format = Dette prosjektet er i Manuskripts opprinnelige format fra 2016. Det ble lest i sin helhet; ingenting i det ble endret.
import-notice-newer-single-file-beside = «{ $file }» er nyere enn denne mappen ({ $file_day } mot { $folder_day }). Manuskript lar den gamle mappen ligge når et prosjekt går over til enkeltfilmodus, så denne mappen kan være en forlatt kopi; importerer du .msk-filen i stedet, leses den nyere.
import-notice-pickle-skipped = «{ $file }» ble ikke lest. Det er en Python-pickle, og å laste inn en slik fra en prosjektfil var et sikkerhetshull i selve Manuskript (CVE-2021-35196); innstillingene den inneholder, er visningsvalg, ikke skriving.
import-notice-file-unreadable = «{ $file }» kunne ikke leses ({ $error }) og ble hoppet over; alt annet ble importert.
import-notice-not-utf8 = «{ $file }» er ikke gyldig UTF-8; tegnene som ikke kunne leses, ble erstattet i stedet for å stanse importen.
import-notice-table-unreadable = «{ $file }» kunne ikke leses ({ $error }); innholdet ble ikke importert.
import-notice-outline-missing = «{ $file }» mangler, så dette prosjektet har ikke noe manus å importere.
import-notice-outline-unreadable = «{ $file }» kunne ikke leses ({ $error }); ikke noe manus ble importert.
import-notice-named-none-row = «{ $file }» begynner med en navngitt rad («{ $name }») der Manuskript har sin tomme «none»-oppføring. Den ble utelatt, så radene etter den beholder numrene manuset bruker.
import-notice-unknown-field = «{ $file }» har et felt som denne importen ikke kjenner: «{ $field }». Det ble ikke importert.
import-notice-colorless-labels = { $count ->
    [one] «{ $file }» har en linje uten farge. Den ble importert uten; Manuskript slutter å laste inn prosjektet ved en slik linje.
   *[other] «{ $file }» har { $count } linjer uten farge. De ble importert uten; Manuskript slutter å laste inn prosjektet ved en slik linje.
}
import-notice-settings-unreadable = «{ $file }» kunne ikke leses ({ $error }); prosjektets språk ble ikke importert.
import-notice-revisions-unreadable = «{ $file }» kunne ikke leses ({ $error }); prosjektets historikk ble ikke importert, men ingenting annet ble berørt.
import-notice-foreign-files = { $count ->
    [one] Dette prosjektet inneholder en fil som ikke hører til Manuskript-formatet og ikke ble importert: { $files }.
   *[other] Dette prosjektet inneholder { $count } filer som ikke hører til Manuskript-formatet og ikke ble importert: { $files }.
}
import-notice-foreign-files-more = Dette prosjektet inneholder { $count } filer som ikke hører til Manuskript-formatet og ikke ble importert: { $files } og { $more ->
    [one] én til
   *[other] { $more } til
}.
import-notice-not-a-character-file = «{ $file }» er ikke en Manuskript-personfil og ble utelatt.
import-notice-not-a-text-item = «{ $file }» er ikke et Manuskript-tekstelement og ble utelatt fra disposisjonen.
import-notice-missing-blank-line = «{ $file }» har ingen tom linje etter toppteksten. Det siste feltet ble beholdt, selv om Manuskript mister det.
import-notice-folder-without-metadata = «{ $folder }» har ingen { $file }, så den ble importert som en vanlig mappe oppkalt etter katalogen. Manuskript hopper over en slik katalog og alt i den.
import-notice-rows-given-ids = { $count ->
    [one] Én rad i disposisjonen hadde ingen egen ID og fikk en. Manuskript dropper en slik rad, eller slutter å laste inn prosjektet når den er en mappe.
   *[other] { $count } rader i disposisjonen hadde ingen egen ID og fikk en. Manuskript dropper en slik rad, eller slutter å laste inn prosjektet når den er en mappe.
}
import-notice-plots-unreadable = «{ $file }» kunne ikke leses ({ $error }); handlingslinjene ble ikke importert.
import-notice-world-unreadable = «{ $file }» kunne ikke leses ({ $error }); verdensoppføringene ble ikke importert.
import-notice-world-not-opml = «{ $file }» er ikke et OPML-dokument; verdensoppføringene ble ikke importert.
import-notice-text-flattened = Teksten i «{ $title }» er nøstet dypere enn et Skribisto-prosjekt kan romme; ordene ble beholdt som ren tekst, uten formatering.
import-notice-text-unconverted = Teksten i «{ $title }» kunne ikke konverteres ({ $error }); den ble beholdt nøyaktig slik den var skrevet.
import-notice-text-without-file-name = { $kind ->
    [scene] Sceneteksten
    [note] Notatteksten
    [synopsis] Synopsisen
    [scratchpad] Kladdeblokken
   *[title] Tittelen
} i «{ $title }» kunne ikke få et filnavn, så den ble ikke importert.
import-notice-unknown-label = «{ $title }» har etikett { $index }, som ikke finnes i prosjektets etikettliste. Elementet ble importert uten etikett.
import-notice-unknown-status = «{ $title }» har status { $index }, som ikke finnes i prosjektets statusliste. Elementet ble importert uten status.
import-notice-unknown-point-of-view = «{ $title }» fortelles gjennom en person som ikke er i prosjektets persongalleri. Synsvinkelen ble ikke satt.
import-notice-unresolved-references = Henvisningene i teksten til «{ $title }» kunne ikke løses opp ({ $error }); teksten ble beholdt slik den ble konvertert, henvisningsmarkører inkludert.
import-notice-custom-icons = { $count ->
    [one] Én rad hadde et egendefinert ikon. Skribisto gir hver rad ikonet for typen sin, så ikonet ble ikke importert; ingenting annet ved raden ble endret.
   *[other] { $count } rader hadde et egendefinert ikon. Skribisto gir hver rad ikonet for typen sin, så ikonene ble ikke importert; ingenting annet ved radene ble endret.
}
import-notice-character-colors = { $count ->
    [one] Én person hadde en farge ved navnet sitt. Skribisto fargelegger stikkord, ikke rader, så fargen ble ikke importert; selve personen ble det.
   *[other] { $count } personer hadde en farge ved navnet sitt. Skribisto fargelegger stikkord, ikke rader, så fargene ble ikke importert; selve personene ble alle importert.
}
import-notice-versions-kept = { $found ->
    [one] Dette prosjektet hadde registrert én tidligere versjon
   *[other] Dette prosjektet hadde registrert { $found } tidligere versjoner
}; { $kept ->
    [one] én ble beholdt
   *[other] { $kept } ble beholdt
}, tynnet ut slik Skribisto tynner ut sin egen historikk. De ligger i Versjoner-panelet.
import-notice-versions-unplaced = { $count ->
    [one] Én tidligere versjon hører til en rad som ikke lenger finnes i prosjektet, og kunne ikke plasseres.
   *[other] { $count } tidligere versjoner hører til en rad som ikke lenger finnes i prosjektet, og kunne ikke plasseres.
}
import-notice-note-links-not-kept = { $count ->
    [one] Notatene til ett element viste til personer, oppføringer i verdenen, handlingslinjer eller andre elementer. De ligger i kladdeblokken til elementet med navnene skrevet ut, men henvisningene til disse personene, oppføringene i verdenen, handlingslinjene og elementene ble ikke beholdt.
   *[other] Notatene til { $count } elementer viste til personer, oppføringer i verdenen, handlingslinjer eller andre elementer. De ligger i kladdeblokken til hvert element med navnene skrevet ut, men henvisningene til disse personene, oppføringene i verdenen, handlingslinjene og elementene ble ikke beholdt.
}

## Native file dialogs: the window title, and the label of the file-type filter.
dialog-open-work-title = Åpne Skribisto-prosjekt
dialog-save-as-file-title = Lagre som én .skrib-fil
dialog-save-as-folder-title = Velg en overordnet mappe for prosjektet
dialog-manuskript-file-title = Velg et Manuskript-prosjekt
dialog-manuskript-folder-title = Velg en Manuskript-prosjektmappe
dialog-plume-file-title = Velg et Plume Creator-prosjekt
dialog-filter-skrib = Skribisto-prosjekt
dialog-filter-manuskript = Manuskript-prosjekt
dialog-filter-plume = Plume Creator-prosjekt
dialog-filter-hunspell-aff = Hunspell-affiksfil (.aff)
dialog-filter-hunspell-dic = Hunspell-ordbok (.dic)
dialog-filter-export = Eksportert fil
# Help ▸ Keyboard shortcuts / Settings ▸ Keymap / command palette.
shortcut-name-view-margin-lane = Vis/skjul margmerker
shortcut-name-view-dim-text = Slå demping av/på for resten av teksten

## The built-in distraction-free themes' names (distraction_free::theme).
df-theme-paper = Papir
df-theme-sepia = Sepia
df-theme-night = Natt
df-theme-high-contrast = Høy kontrast
df-theme-midnight = Midnatt

## Welcome ▸ Examples: the line under a bundled example's title.
welcome-example-byline = av { $author }

## Spoken by a screen reader only.
# Welcome window: the name of the section tab bar.
welcome-sections-a11y = Velkomstseksjoner
# A comment's anchored span in the editor: author, plain-text preview, replies.
comments-a11y-summary-author = { $author }: { $text }
comments-a11y-summary-replies = { $text } ({ $count ->
    [one] 1 svar
   *[other] { $count } svar
})
comments-a11y-summary-author-replies = { $author }: { $text } ({ $count ->
    [one] 1 svar
   *[other] { $count } svar
})
# Margin marks beside the text: one mark, several merged into one, and the
# lane's own name when nothing more specific was given.
margin-lane-a11y-mark = { $label }, { $percent } prosent ut i teksten
margin-lane-a11y-marks = { $label }, { $count } merker, { $percent } prosent ut i teksten
margin-lane-a11y-fallback = { $count ->
    [one] Margmerker, 1 merke
   *[other] Margmerker, { $count } merker
}
# Export ▸ Choose: the row standing for a binder that has no name.
export-choose-unnamed-binder = Perm uten navn
# The built-in export styles named in words (the national manuscript presets
# keep their own language's name).
export-style-neutral = Nøytral
export-style-manuscript-shunn = Standardmanus (Shunn)
export-style-ebook-clean = Enkel e-bok

## Dates. Put the parts in the order your language writes a short date; the
## parts arrive already zero-padded where that matters.
# Comment cards, the outline card's Created/Modified.
date-time-short = { $day }.{ $month }.{ $year } { $hour }:{ $minute }
# Pace chart: a day on the axis, a milestone's date, a holiday.
pace-day-label = { $day }.{ $month }.

## File sizes (shared::byte_size). $whole and $tenth are the two sides of the
## decimal mark: write your language's mark between them and its unit symbol.
byte-size-bytes = { $value } B
byte-size-kb = { $value } kB
byte-size-mb = { $whole },{ $tenth } MB
byte-size-gb = { $whole },{ $tenth } GB
# A whole percentage (sliders, the Pace card, the text-size toast).
unit-percent = { $value } %
# A whole number of pixels (slider readouts).
unit-pixels = { $value } px
# Settings ▸ Paratext: a preset saved without a `name` line. `name` is the TOML
# key the writer types and stays as it is.
settings-paratext-error-no-name = En struktur må ha en `name`-linje.
# Export: started with no project open (a menu raced a close).
export-error-no-project = Det er ikke noe åpent prosjekt å eksportere.

shortcut-group-work = Prosjekt
shortcut-group-edit = Rediger
shortcut-group-view = Vis
shortcut-group-document = Dokument
shortcut-group-format = Format
shortcut-group-go = Gå
shortcut-group-tools = Verktøy
shortcut-group-help = Hjelp

## Manuskript import: the headings of the notes it writes (a character's
## sheet, a world entry, a plot and its steps, the project details, the
## snowflake summary ladder) and the title of a project with no name. Written
## into the imported project once, in the interface language; the writer can
## rename them like any other text. Goal and Conflict reuse the note templates'
## own words.
import-manuskript-section-paragraph-summary = Sammendrag på ett avsnitt
import-manuskript-section-full-summary = Fullt sammendrag
import-manuskript-section-motivation = Motivasjon
import-manuskript-section-epiphany = Erkjennelse
import-manuskript-section-notes = Notater
import-manuskript-section-description = Beskrivelse
import-manuskript-section-passion = Lidenskap
import-manuskript-section-result = Resultat
import-manuskript-section-summary = Sammendrag
import-manuskript-section-meta = Metadata
import-manuskript-section-series = Serie
import-manuskript-section-volume = Bind
import-manuskript-section-genre = Sjanger
import-manuskript-section-license = Lisens
import-manuskript-section-email = E-post
# The snowflake ladder's five tellings, shortest first: one situation, one
# sentence, one paragraph, one page, the full summary.
import-manuskript-section-situation = Situasjon
import-manuskript-section-sentence = Én setning
import-manuskript-section-paragraph = Ett avsnitt
import-manuskript-section-page = Én side
import-manuskript-section-full = Fullt sammendrag
import-manuskript-untitled-project = Importert Manuskript-prosjekt

## Plume import: the story-bible groups an old (0.3 and earlier) project
## implies without naming them, and the title of a project with no name.
## Written into the imported project once, in the interface language.
import-plume-group-characters = Personer
import-plume-group-items = Gjenstander
import-plume-group-places = Steder
import-plume-untitled-project = Importert Plume-prosjekt

## Help ▸ Report a Translation Error…
## The window that finds a translated string and sends a report about it to the
## project's public issue tracker, or to its translation channel on Discord, through
## the writer's browser.

translation-report-window-title = Rapporter en oversettelsesfeil
settings-report-translation = Rapporter en oversettelsesfeil
translation-report-language = Språk
translation-report-find = Finn teksten
translation-report-find-placeholder = Skriv ordene du så
translation-report-results = Tekster som passer
translation-report-type-to-search = Skriv noen ord fra teksten du vil rapportere, på dette språket eller på engelsk.
translation-report-no-results = Ingenting passer. Prøv færre ord, eller den engelske teksten.
translation-report-scope = Bare siden «{ $page }»
translation-report-scope-clear = Søk overalt
translation-report-not-found = Jeg finner ikke teksten
translation-report-seen-at = Hvor så du teksten?
translation-report-seen-at-placeholder = For eksempel: vinduet Eksporter, under forhåndsvisningen
translation-report-system-dialogs = Fildialogene, og ordene systemet ditt legger til i dem, hører til operativsystemet ditt: rapporter feil i dem der.
translation-report-places = { $count ->
    [one] { $count } sted
   *[other] { $count } steder
}
translation-report-english = Engelsk: { $sources }
translation-report-english-item = { $source } ×{ $count }
translation-report-same-as-english = Samme som på engelsk
translation-report-composed = «{ $first }» + «{ $second }»
translation-report-english-original = Engelsk original. { $language }: «{ $translation }»
translation-report-english-untranslated = Engelsk original, fortsatt på engelsk i oversettelsen til { $language }
translation-report-english-missing = Engelsk original, uten oversettelse til { $language }
translation-report-where-control = Et felles kontrollelement
translation-report-where-book = En eksportert bok
translation-report-where-help = Hjelp: { $page }
translation-report-where-help-window = Hjelpevinduet
translation-report-where-tooltip = Et verktøytips
translation-report-where-menu = En meny
translation-report-where-settings = Innstillinger
translation-report-where-command = Et kommandonavn
translation-report-where-status = En status
translation-report-where-tags = Stikkord
translation-report-where-template = Notatmaler
translation-report-where-story-bible = Historiebibelen
translation-report-where-launcher = Startvinduet
translation-report-where-import = Import
translation-report-where-export = Eksport
translation-report-where-new-work = Nytt prosjekt
translation-report-where-interface = Grensesnittet
translation-report-selected = Teksten du valgte
translation-report-message-id = Melding: { $id } ({ $path })
translation-report-place = Hvilket sted?
translation-report-place-all = Alle de { $count } stedene
translation-report-note-seeded = Dette endrer hva Skribisto oppretter fra nå av. Det som allerede er i prosjektet ditt, beholder navnet sitt; du kan gi det nytt navn selv.
translation-report-note-export = Dette står i bøker som eksporteres med språket { $language }.
translation-report-note-composed = Denne teksten består av to meldinger. Rettelsen kan høre hjemme i den ene eller den andre.
translation-report-kind = Hva er galt?
translation-report-kind-placeholder = Velg…
translation-report-kind-wrong-meaning = Betydningen er feil
translation-report-kind-spelling = Stavemåte, grammatikk eller tegnsetting
translation-report-kind-not-translated = Fortsatt på engelsk
translation-report-kind-unnatural = Forståelig, men unaturlig eller feil tone
translation-report-kind-inconsistent = Heter noe annet andre steder
translation-report-kind-plural-form = Feil form for et tall
translation-report-kind-cut-off = Kuttet av eller får ikke plass
translation-report-kind-other = Noe annet
translation-report-explain = Forklaring (valgfritt, på hvilket som helst språk)
translation-report-suggestion = Bedre oversettelse
translation-report-hint-mnemonic = Tegnet & markerer bokstaven som brukes for å nå en meny fra tastaturet. Behold ett, på en bokstav som ingen andre elementer i samme meny bruker.
translation-report-hint-placeholder = Behold hver del i krøllparenteser, som {"{ $count }"}, nøyaktig som den er: Skribisto setter inn et tall eller et navn der.
translation-report-hint-select = Denne teksten endrer seg med et tall. Endre bare ordene etter hver [form], og behold alle formene.
translation-report-public = Dette blir offentlig
translation-report-public-cost = Rapporten din blir en offentlig sak på GitHub. Du trenger en gratis GitHub-konto, og siden er på engelsk.
translation-report-public-steps = Logg inn på GitHub, kryss av i boksen om Contributor License Agreement (avtalen om bidragene dine), og trykk på «Create».
translation-report-public-discord = Ingen GitHub-konto? Trykk på «Fortsett på Discord»: Skribisto kopierer rapporten din og åpner prosjektets oversettelseskanal, der du limer den inn. Kanalen er også offentlig, og du trenger en gratis Discord-konto.
translation-report-public-title = Tittel: { $title }
translation-report-copy-text = Kopier tekst
translation-report-copy-link = Kopier lenke
translation-report-close = Lukk
translation-report-continue = Fortsett på GitHub
translation-report-continue-discord = Fortsett på Discord
translation-report-another = Rapporter en til
translation-report-continued = Nettleseren din skal nå vise rapporten på GitHub, klar til at du kan sjekke og sende den.
translation-report-continued-copied = Rapporten var for lang for lenken, så Skribisto kopierte den: lim den inn i feltene som ber om det.
translation-report-continued-help = Hvis nettleseren ikke åpnet seg, trykk på «Kopier lenke» og lim inn lenken i nettleseren. Hvis GitHub mistet rapporten din eller viser en feilside (for eksempel etter at du opprettet en konto), trykk på «Kopier tekst», åpne en ny oversettelsesrapport på GitHub og lim inn teksten.
translation-report-continued-discord = Nettleseren din skal nå vise prosjektets oversettelseskanal på Discord.
translation-report-continued-discord-paste = Skribisto har kopiert rapporten din: lim den inn i en melding der, og send den.
translation-report-continued-discord-help = Hvis nettleseren ikke åpnet seg, trykk på «Kopier lenke» og lim inn lenken i nettleseren. Hvis rapporten ikke lenger ligger på utklippstavlen, trykk på «Kopier tekst».
translation-report-open-failed = Skribisto kunne ikke åpne nettleseren din ({ $error }). Trykk på «Kopier lenke» og lim inn lenken i nettleseren.
translation-report-text-copied = Rapport kopiert
translation-report-link-copied = Lenke kopiert
translation-report-copy-failed = Utklippstavlen tok ikke imot den.
translation-report-dev-catalogue = Denne versjonen følger med på endringer i { $locale }, men søket viser katalogen den ble bygget med.

# A work that changed on disk under an open session (sync services): saving is stopped
# and the writer is asked. Shown as a banner, and as the reason in the leave questions.
disk-changed-title = Dette verket er endret på disken siden du åpnet det her
disk-changed-description = Lagringen er satt på pause slik at den andre versjonen ikke blir erstattet. Den kan komme fra en annen datamaskin gjennom en synkroniseringstjeneste. I mellomtiden tas endringene dine vare på i en redningskopi.
disk-changed-keep-mine = Behold min versjon
disk-changed-save-copy = Lagre min som en kopi…
disk-changed-set-aside = Versjonen som lå på disken, er tatt vare på i { $path }
disk-changed-set-aside-failed = Versjonen på disken kunne ikke legges til side, så ingenting ble erstattet: { $error }
disk-changed-no-aside-folder = Versjonen på disken kunne ikke legges til side: denne datamaskinen gir ikke Skribisto noen mappe å oppbevare den i. Ingenting ble erstattet.
disk-changed-already-answered = Varselet var allerede besvart. Ingenting mer ble gjort.
disk-changed-disk-unreadable = Versjonen på disken kunne ikke leses og derfor ikke legges til side. Ingenting ble erstattet.
disk-missing-title = Filen til dette verket er ikke lenger der den lå
disk-missing-description = Den kan ha blitt flyttet eller fått nytt navn, her eller på en annen datamaskin. Lagringen er satt på pause til du sier hvor din versjon skal.
disk-missing-save-here = Lagre den her igjen
disk-not-downloaded-title = Filen til dette verket ligger i skyen, ikke på denne datamaskinen
disk-not-downloaded-description = Gjør den tilgjengelig frakoblet i synkroniseringstjenesten din, og prøv igjen. Lagringen er satt på pause i mellomtiden.
disk-unreadable-title = Filen til dette verket kan ikke leses
disk-unreadable-description = Lagringen er satt på pause slik at en fil ingen har kunnet kontrollere, ikke blir erstattet. Prøv igjen, eller ta vare på din versjon et annet sted.
disk-try-again = Prøv igjen
save-rescue-failed = Endringene dine kunne ikke sikres i { $folder }. Bruk «Lagre som» for å ta vare på dem et annet sted.
disk-history-title = Versjonshistorikken til dette verket kan ikke leses
disk-history-description = Lagringen er satt på pause, fordi en lagring nå ville skrive verket tilbake uten de tidligere versjonene. Prøv igjen, eller lagre uten dem: det som ikke kan leses, tas først vare på ved siden av sikkerhetskopiene dine.
disk-history-save-without = Lagre uten historikken
disk-history-set-aside = Den uleselige historikken er tatt vare på i { $path }
disk-history-no-aside-folder = Den uleselige historikken kunne ikke legges til side: denne datamaskinen gir ikke Skribisto noen mappe å oppbevare den i. Ingenting ble lagret.
disk-history-set-aside-failed = Den uleselige historikken kunne ikke legges til side, så ingenting ble lagret: { $error }
save-as-target-changed = Ingenting ble lagret: filen { $path } er endret etter at du valgte den. Bruk «Lagre som» igjen.
save-as-folder-holds-files = Ingenting ble lagret: mappen { $path } inneholder allerede filer. Et verk i en mappe lagres i en ny eller tom mappe.
save-as-name-kept-for-list = Ingenting ble lagret: en enkelt fil kan ikke hete { $file }, navnet Skribisto forbeholder listen i et prosjekt som er lagret som mappe. Velg et annet navn.
save-as-name-kept-for-list-gone = Ingenting ble lagret: en enkelt fil kan ikke hete { $file }, navnet Skribisto forbeholder listen i et prosjekt som er lagret som mappe.
backups-row-set-aside = Versjon lagt til side · { $detail }
backups-row-rescue = Redningskopi av ulagrede endringer · { $detail }
backup-choice-heading-set-aside = Du har åpnet en versjon som ble lagt til side
backup-choice-subtitle-set-aside = Den lå på disken i stedet for verket ditt { $date }, da du beholdt din egen versjon.
backup-choice-heading-rescue = Du har åpnet en redningskopi
backup-choice-subtitle-rescue = Den inneholder endringene dine slik de var { $date }, da de ikke kunne lagres i verket.
backup-banner-title-set-aside = Versjon lagt til side: endringer kan ikke lagres her
backup-banner-title-rescue = Redningskopi: endringer kan ikke lagres her
backup-banner-description-kept = Bruk Lagre som for å beholde den som en egen fil, eller Gjenopprett for å erstatte verket med denne kopien.
backup-restore-target-changed = Ingenting ble gjenopprettet: verket endret seg på disken mens gjenopprettingen ble forberedt. Åpne det på nytt for å se hva som er der nå.
disk-changed-use-disk = Bruk versjonen på disken
disk-changed-compare = Åpne den andre versjonen
disk-changed-bring-together = Slå sammen de to…
disk-changed-bring-together-hint = Din versjon blir verket, og versjonen som lå på disken tas vare på sammen med sikkerhetskopiene dine. Deretter vises det hver av dem har endret. Ingenting slås sammen før du sier ja.
disk-rescue-failed-description = Endringene dine kunne ikke sikres i { $folder }, så de finnes bare i dette vinduet. Lagre dem som en kopi nå.
disk-reopen-other-windows = Dette verket er åpent i andre vinduer. Lukk dem, og velg så på nytt.
disk-reopen-flush-failed = Deler av teksten din kunne ikke leveres videre, så ingenting ble lukket. Versjonen din er fortsatt åpen her.
disk-reopen-unopenable = Versjonen på disken kan ikke åpnes, så din forblir åpen her: { $error }
rescue-notice-title = Endringer gjort her { $date } ble ikke lagret i dette verket
rescue-notice-body = Verket var endret på disken, så endringene ble tatt vare på i en redningskopi i stedet for å erstatte det. Listen over sikkerhetskopier viser den også.
rescue-notice-open = Åpne redningskopien
statusbar-save-paused = Lagringen er satt på pause: dette verket er endret på disken. Varselet øverst i vinduet har svarene
disk-reopen-save-running = En lagring av dette verket pågår fortsatt. Velg på nytt når den er ferdig.

# Et verk som oppbevares som en mappe (mange filer, som en synkroniseringstjeneste overfører én etter én).
# { $differ } og { $total } er antall filer; { $names } nevner noen filstier.
disk-folder-changed-title = Filer i dette verket er endret på disken siden du åpnet det her
disk-folder-changed-description = Filer som ikke lenger er de samme som denne økten leste eller skrev: { $differ } av { $total } ({ $names }).
disk-folder-partly-written = Den siste lagringen stoppet halvveis, så mappen inneholder nå en blanding av begge versjonene.
disk-folder-sync-marks = En synkroniseringstjeneste har latt egne kopier ligge i mappen, noe som betyr at to datamaskiner har skrevet i den.
disk-folder-changed-closing = Lagringen er satt på pause slik at ingenting blir erstattet. Endringene dine tas vare på i en redningskopi i mellomtiden. Lagre versjonen din som én enkelt fil for å beholde alt.
disk-folder-save-single = Lagre min som én enkelt fil…
disk-folder-not-downloaded-description = Filer i dette verket som ligger i skyen og ikke på denne datamaskinen: { $count }. Gjør mappen tilgjengelig frakoblet i synkroniseringstjenesten din, og prøv igjen. Lagringen er satt på pause i mellomtiden.
# Et verk som oppbevares som en mappe og ikke var hel da det ble åpnet: det er åpent for lesing.
# Hver årsak «folder-reading-…» er én hel setning; flere kan følge etter hverandre.
folder-reading-title = Dette verket er åpent for lesing: mappen var ikke hel
folder-reading-title-whole = Mappen til dette verket er hel igjen
folder-reading-not-downloaded = Filer som ligger i skyen og ikke på denne datamaskinen: { $count }.
folder-reading-saving-elsewhere = «{ $name }» lagret dette verket, og lagringen er ikke kommet helt frem.
folder-reading-saving-elsewhere-unnamed = En annen datamaskin lagret dette verket, og lagringen er ikke kommet helt frem.
folder-reading-differs = Filer som ikke er de siste lagringen skrev: { $differ } av { $total } ({ $names }).
folder-reading-unnamed = Filer i mappen som verket ikke nevner: { $count } ({ $names }).
folder-reading-sync-marks = Kopier som en synkroniseringstjeneste har laget av filer som to datamaskiner skrev: { $count } ({ $names }).
folder-reading-interrupted-here = Den siste lagringen fra denne datamaskinen ble ikke ferdig.
folder-reading-doubtful = Kan være feil eller mangle på noen elementer, så kontroller det: { $names }.
folder-reading-doubtful-tags = stikkord
folder-reading-doubtful-statuses = statuser
folder-reading-doubtful-covers = omslag
folder-reading-doubtful-resources = vedlagte filer og lenker
folder-reading-doubtful-references = henvisninger og synsvinkler
folder-reading-doubtful-trash = innholdet i papirkurven
folder-reading-doubtful-goals = boken til et mål eller en milepæl
folder-reading-doubtful-progress = fremdriftshistorikken
folder-reading-unreadable = Noen av filene kunne ikke leses.
folder-reading-closing = I mellomtiden lagres ingenting i mappen, og det du skriver, tas vare på i en redningskopi. Hvis en synkroniseringstjeneste fortsatt jobber, la den bli ferdig: denne meldingen endres når mappen er hel.
folder-reading-closing-whole = Åpne det på nytt for å skrive i det.
folder-reading-open-for-writing = Åpne for skriving
folder-reading-open-as-it-is = Åpne for skriving som det er
folder-reading-trust = Aldri sjekk denne mappen
folder-reading-trust-hint = For et verk du har under versjonskontroll, som endrer filene sine med vilje. Denne mappen åpnes da alltid for skriving. Innstillinger, under Synkronisering, tar det tilbake.

# A work kept in a folder a sync service copies between computers: what was found beside it.
# { $name } is the other computer's name; { $time } a date and time.
sync-open-elsewhere-title = Også åpent på «{ $name }» siden { $time }
sync-open-elsewhere-title-undated = Også åpent på «{ $name }»
sync-open-elsewhere-description = Hvis du lagrer på begge datamaskinene, oppstår det to versjoner av dette verket. Lukk det på den ene før du skriver videre.
sync-left-open-title = Ble stående åpent på «{ $name }» (sist sett { $time })
sync-left-open-title-undated = Ble stående åpent på «{ $name }»
sync-left-open-description = Hvis den datamaskinen er slått av, eller verket er lukket der, kan du ignorere dette.
# { $name } is a file name.
sync-sibling-title = En synkroniseringstjeneste har tatt vare på en annen versjon av dette verket: «{ $name }»
sync-sibling-description = To datamaskiner har lagret dette verket, og begge versjonene ble tatt vare på. Åpne den andre for å lese den ved siden av denne, eller flytt den til sikkerhetskopiene dine.
sync-sibling-description-own = To datamaskiner har lagret dette verket, og begge versjonene ble tatt vare på. Denne inneholder det som ble lagret på denne datamaskinen. Åpne den for å lese den ved siden av verket, eller flytt den til sikkerhetskopiene dine.
sync-sibling-open = Åpne den
sync-sibling-bring-together = Slå den sammen med dette verket…
sync-sibling-bring-together-hint = Lagrer dette verket og viser deretter hva hver versjon har endret. Ingenting slås sammen før du sier ja, og den andre versjonen blir liggende der den er.
sync-sibling-move = Flytt den til sikkerhetskopiene mine
sync-sibling-leave = La den ligge
sync-sibling-moved = Den andre versjonen ligger nå i sikkerhetskopiene dine: { $path }
sync-sibling-failed = Den andre versjonen kunne ikke kopieres, så den ble liggende der den er: { $error }
sync-sibling-no-aside-folder = Den andre versjonen kunne ikke kopieres: denne datamaskinen gir ikke Skribisto noen mappe å oppbevare den i. Den ble liggende der den er.
sync-sibling-copy-differs = Kopien i { $path } inneholder ikke den andre versjonen, så den andre versjonen ble liggende der den er.
sync-sibling-no-free-name = Den andre versjonen kunne ikke flyttes: det ble ikke funnet noe ledig navn ved siden av den. Den ble liggende der den er.
sync-sibling-changed-while-moving = Den andre versjonen endret seg mens den ble flyttet. Den ble liggende i { $path }.
sync-renamed-title = Dette verket kan ha blitt omdøpt til «{ $name }»
sync-renamed-description = En fil med det samme verket ligger i samme mappe.
sync-renamed-open = Åpne den filen
sync-caught-up = Dette verket ble endret på disken og lastet inn på nytt.
settings-page-sync = Synkronisering
settings-desc-sync = Hva som skjer når et verk ligger i en mappe som deles mellom datamaskinene dine.
settings-also-sync = Nextcloud, Dropbox, Syncthing, OneDrive, iCloud, sky, cloud, to datamaskiner, konflikt, konfliktkopi, åpent et annet sted, synkronisering, deling
settings-group-sync = Arbeid på to datamaskiner
settings-sync-announce = Si fra til mine andre datamaskiner at et verk er åpent her
settings-sync-announce-hint = Så lenge et verk er åpent, sier en liten fil ved siden av det fra om det. En annen datamaskin som åpner det samme verket gjennom en synkroniseringstjeneste, viser et varsel. Filen fjernes når du lukker verket.
settings-sync-device-label = Navnet på denne datamaskinen
settings-sync-device-label-hint = Navnet de andre datamaskinene dine viser i det varselet. La feltet stå tomt for å bruke datamaskinens eget navn.
settings-sync-catch-up = Last inn på nytt et verk som er endret på disken
settings-sync-catch-up-hint = Når det åpne verket er endret på disken og ingenting her er ulagret, åpnes det på nytt uten å spørre. Hvis du har ulagrede endringer, blir du alltid spurt.
settings-sync-hint = Uansett hva du velger her, erstatter en lagring aldri et verk som er endret på disken: lagringen settes på pause, og du blir spurt.
settings-sync-trusted = Mapper som aldri sjekkes
settings-sync-trusted-hint = Verk i en mappe som du har valgt å åpne for skriving, uansett tilstand.
settings-sync-trusted-clear = Sjekk dem igjen

## Prosjekt ▸ Lagre en kopi til en annen enhet… og Prosjekt ▸ Hent inn en kopi…
## «Kopien» er en prosjektfil som er tatt med til en annen datamaskin og brakt tilbake. «Dette
## prosjektet» er det som er åpent i vinduet.
dialog-share-copy-title = Lagre en kopi til en annen enhet
dialog-bring-in-copy-title = Hent inn en kopi
# Standard filnavn for kopien. { $name } er prosjektets filnavn uten filendelse.
copies-share-default-name = { $name } (kopi)
copies-share-writing = Skriver en kopi til { $target }…
copies-share-done = Kopien er lagret i { $target }. Prosjektet ditt blir der det er.
copies-share-onto-project = En kopi kan ikke skrives over prosjektet den er en kopi av. Velg et annet navn eller en annen mappe.
copies-share-onto-folder = Ingenting ble skrevet: { $path } er et prosjekt som er lagret som mappe. Velg et annet navn.
copies-share-not-saved = Lagre dette prosjektet først: en kopi er en kopi av et lagret prosjekt.
copies-share-source-not-saved = Ingen kopi ble skrevet: dette prosjektet kunne ikke lagres først. Lagre det, og lagre deretter kopien på nytt.
copies-flush-failed = Teksten som redigeres, kunne ikke leses. Ingenting ble gjort.
copies-save-first = Lagre dette prosjektet først: en kopi sammenlignes med det som ligger på disken.
copies-answer-disk-first = Ingenting ble sammenlignet: lagringen er satt på pause. Svar først på meldingen om versjonen på disken.
copies-kept-not-saved = Versjonen som lå på disken, oppbevares i { $path }, men dette prosjektet kunne ikke lagres, så ingenting ble sammenlignet.
copies-folder-not-whole = Ingenting ble skrevet: prosjektet er lagret som mappe, og ikke hele mappen ligger på denne datamaskinen slik den sist ble lagret. En lagring fra en annen datamaskin kan fortsatt være på vei. Åpne prosjektet på nytt når den har kommet, og hent så inn kopien på nytt.
copies-same-file = Dette er filen til prosjektet som er åpent her. Velg kopien du tok med tilbake.
copies-comparing = Sammenligner med { $name }…
copies-compare-failed = De to kunne ikke sammenlignes: { $error }
copies-identical-title = Ingenting å hente inn
copies-identical-text = { $name } og dette prosjektet inneholder det samme.
copies-other-newer-title = Kopien er nyere
copies-other-newer-text = { $name } er en senere tilstand av dette prosjektet: den tok utgangspunkt i det dette prosjektet inneholder, og er endret etterpå.
copies-other-newer-replace-info = Når du erstatter, settes kopien inn i stedet for dette prosjektet. Filen den erstatter, tas først vare på sammen med sikkerhetskopiene dine, under Prosjekt ▸ Sikkerhetskopier….
copies-other-newer-replace-info-beside = Når du erstatter, settes kopien inn i stedet for dette prosjektet. Filen den erstatter, tas først vare på ved siden av det, i samme mappe, med «set aside» og datoen i navnet.
copies-mine-newer-title = Dette prosjektet er nyere
copies-mine-newer-text = { $name } er en tidligere tilstand av dette prosjektet: dette prosjektet tok utgangspunkt i den og er endret etterpå. Det er ingenting å hente inn.
copies-both-changed-title = Begge er endret
# { $date } er en dato og et klokkeslett.
copies-both-changed-text = Dette prosjektet og { $name } var like den { $date }, og begge er endret siden.
copies-both-changed-text-undated = Dette prosjektet og { $name } tok utgangspunkt i samme tilstand, og begge er endret siden.
copies-merge-offer-info = Når du slår dem sammen, beholdes det hver av dem har endret, og du blir spurt der begge har endret det samme. Du leser hva som ville skje før noe blir skrevet, og begge filene tas først vare på sammen med sikkerhetskopiene dine, under Prosjekt ▸ Sikkerhetskopier….
copies-merge-offer-info-beside = Når du slår dem sammen, beholdes det hver av dem har endret, og du blir spurt der begge har endret det samme. Du leser hva som ville skje før noe blir skrevet, og begge filene tas først vare på ved siden av prosjektet, i samme mappe.
copies-no-common-offer-info = Ingenting viser hva hver av dem har endret: når du slår dem sammen, kan du bli spurt om hver forskjell mellom dem, og det kan bli mange spørsmål. Du leser hva som ville skje før noe blir skrevet, og begge filene tas først vare på sammen med sikkerhetskopiene dine, under Prosjekt ▸ Sikkerhetskopier…. Åpner du kopien, beholdes begge som de er.
copies-no-common-offer-info-beside = Ingenting viser hva hver av dem har endret: når du slår dem sammen, kan du bli spurt om hver forskjell mellom dem, og det kan bli mange spørsmål. Du leser hva som ville skje før noe blir skrevet, og begge filene tas først vare på ved siden av prosjektet, i samme mappe. Åpner du kopien, beholdes begge som de er.
copies-no-common-title = Det kan ikke avgjøres hvilken som er nyest
copies-no-common-text = { $name } er en kopi av dette prosjektet, men ingen av filene har registrert en tilstand som den andre har vært gjennom.
copies-different-title = Et annet prosjekt
copies-different-text = { $name } er ikke en kopi av dette prosjektet. Det er et annet prosjekt.
copies-unreadable-title = Kopien kan ikke leses
copies-unreadable-text = { $name } kunne ikke leses som et prosjekt. Ingenting ble endret.
copies-newer-version-title = En nyere Skribisto kreves
copies-newer-version-text = { $name } er skrevet av en nyere versjon av Skribisto. Oppdater Skribisto på denne datamaskinen, og hent så inn kopien på nytt.
# Vises under «Detaljer». Datoene er en dato og et klokkeslett, eller en strek; de andre verdiene er tall.
copies-details = Dette prosjektet: lagret { $mine_date }; endrede tekster: { $mine_texts }; andre endringer: { $mine_items }. Kopien: lagret { $other_date }; endrede tekster: { $other_texts }; andre endringer: { $other_items }.
copies-button-replace = Erstatt dette prosjektet
copies-button-open-copy = Åpne kopien
copies-replacing = Erstatter dette prosjektet med kopien…
copies-replace-done = Kopien er nå dette prosjektet. Filen den erstattet, er tatt vare på i { $path }.
copies-replace-done-unsaved = Kopien er lagt på plass på disken, men dette vinduet inneholder noe annet. Filen den erstattet, er tatt vare på i { $path }.
copies-replace-moved = Ingenting ble erstattet: en av de to filene ble endret etter at de ble sammenlignet. Hent inn kopien på nytt.
copies-replace-moved-kept = Ingenting ble erstattet: prosjektfilen din ble endret mens kopien ble satt inn i stedet. Filen som lå der før, er tatt vare på i { $path }. Hent inn kopien på nytt.
copies-replace-failed = Prosjektet kunne ikke erstattes: { $error }
copies-replace-failed-kept = Prosjektet kunne ikke erstattes, og filen er ikke lenger den den var. Filen som lå der før, er tatt vare på i { $path }.
copies-button-merge = Slå sammen…
copies-merge-analyzing = Leser hva dette prosjektet og { $name } hver har endret…
copies-merge-analyze-failed = De to kunne ikke leses sammen: { $error }
copies-merge-nothing = De to skiller seg ikke lenger på den måten: den ene inneholder nå alt den andre gjør. Hent inn kopien på nytt.
copies-merge-title = Slå sammen de to
# { $name } is the copy's file name.
copies-merge-intro = Dette ville skje hvis { $name } slås sammen med dette prosjektet. Ingenting blir skrevet før du velger Slå sammen.
copies-merge-base-snapshot = Målt mot tilstanden de to hadde felles: det bare én av dem har endret, beholdes uten spørsmål.
copies-merge-base-text-history = Den siste tilstanden de to hadde felles, er ikke lenger registrert i sin helhet. Du blir spurt om det som er forskjellig i de to, unntatt i en tekst der den felles versjonen fortsatt er registrert. Det bare én av dem har, beholdes når ingenting viser at den andre har hatt det, og stikkord og lenker fra begge legges sammen: noe du har slettet, kan altså komme tilbake.
copies-merge-base-none = Ingen av filene har registrert hva de to hadde felles. Du blir spurt om det som er forskjellig. Det bare én av dem har, beholdes, og stikkord og lenker fra begge legges sammen: noe du har slettet, kan altså komme tilbake.
# { $subject } is the name of a binder, the title of an item, or a date.
copies-merge-notice-order-kept-mine = Rekkefølgen til «{ $subject }» kunne ikke slås sammen. Rekkefølgen i dette prosjektet beholdes, og det kopien legger til, kommer etter naboene.
copies-merge-notice-reading-changed = I «{ $subject }» står noen elementer nå i en bok, en del eller et kapittel som ingen av filene hadde dem i. Sjekk hvor de er.
copies-merge-notice-move-refused = «{ $subject }» kunne ikke flyttes dit en av de to plasserte det. Det blir der dette prosjektet har det.
copies-merge-notice-out-of-trash = «{ $subject }» ble tatt ut av papirkurven.
copies-merge-notice-comment-detached = En kommentar til «{ $subject }» finner ikke lenger ordene sine i teksten. Den beholdes, uten plassering.
copies-merge-notice-kept-both = I «{ $subject }» kommer kopiens avsnitt etter avsnittene i dette prosjektet.
copies-merge-notice-day-kept-mine = Begge talte ord den { $subject }. Opptellingen i dette prosjektet beholdes. Hvilke ord fra den dagen de to deler, kan ikke avgjøres, så det bare kopien skrev eller fjernet den dagen, telles kanskje ikke for den.
copies-merge-notice-day-short-in-copy = Bare kopien telte ord den { $subject }. Opptellingen i den overtas, men den er kanskje ikke nøyaktig.
copies-merge-notice-reference-dropped = «{ $subject }» pekte på noe som en av de to fjernet. Det peker ikke dit lenger.
copies-merge-notice-trashed-with = «{ $subject }» havnet i papirkurven sammen med mappen det ligger i.
copies-merge-notice-footnote-detached = En fotnote til «{ $subject }» har ikke lenger fotnotemerket sitt i teksten. Den beholdes, uten plassering.
copies-merge-notice-footnote-relabelled = I «{ $subject }» hadde begge en fotnote med samme fotnotemerke. Den ene fikk et nytt merke, og begge beholdes.
copies-merge-notice-paired-by-title = De to filene gir ikke elementene sine like navn, så elementene ble paret etter perm og tittel: { $subject }. Sjekk at hvert er det du venter.
copies-merge-section-decide = Å avgjøre
copies-merge-nothing-to-decide = Ingenting å avgjøre: det de to har endret, møtes ikke.
copies-merge-section-merged = Endret i begge, slått sammen uten spørsmål ({ $count })
copies-merge-section-taken = Hentet fra kopien uten spørsmål ({ $count })
copies-merge-kept-count = { $count ->
    [0] Ingenting ble endret bare i dette prosjektet.
    [one] 1 endring som bare er gjort i dette prosjektet, er allerede her og blir.
   *[other] { $count } endringer som bare er gjort i dette prosjektet, er allerede her og blir.
}
# What a line of the list is about, before its title.
copies-merge-kind-text = Tekst
copies-merge-kind-item = Element
copies-merge-kind-binder = Perm
copies-merge-unnamed-binder = Perm { $place }
# In parentheses, after the name of a scene, a chapter or a note that only the copy has: “Scene 3 (in the copy)”.
copies-merge-in-copy = i kopien
copies-merge-kind-tag = Stikkord
copies-merge-kind-status = Status
copies-merge-kind-template = Mal
copies-merge-kind-word = Ordbokord
copies-merge-kind-rule = Erstatningsregel
copies-merge-kind-asset = Bilde
copies-merge-kind-resource = Ressurs
copies-merge-kind-pace = Skriveplan
copies-merge-kind-settings = Prosjektinnstillinger
copies-merge-kind-note = Kommentar eller fotnote
copies-merge-kind-file = Prosjektfil
copies-merge-row = { $kind }: { $title }
copies-merge-conflict-text = Begge har endret denne teksten, og endringene møtes.
# { $what } is one of the copies-merge-field-* names below.
copies-merge-conflict-scalar = «{ $what }» fikk to verdier.
copies-merge-field-title = Tittel
copies-merge-field-subtitle = Undertittel
copies-merge-field-name = Navn
copies-merge-field-label = Etikett
copies-merge-field-color = Farge
copies-merge-field-description = Beskrivelse
copies-merge-field-body = Tekst
copies-merge-field-author = Forfatter
copies-merge-field-status = Status
copies-merge-field-cover = Omslag
copies-merge-field-favorite = Favoritt
copies-merge-field-exportable = Ta med i eksport
copies-merge-field-numbering = Kapittelnummerering
copies-merge-field-goal = Mål
copies-merge-field-category = Kategori
copies-merge-field-resolved = Løst
copies-merge-field-type = Type
copies-merge-field-schedule = Skrivedager og datoer
copies-merge-field-typing-aids = Smart tegnsetting
copies-merge-field-replacement = Erstatningsregel
copies-merge-field-word = Ord
copies-merge-field-picture-description = Beskrivelse av bildet
copies-merge-field-location = Plassering
copies-merge-field-tag-options = Alternativer for stikkordet
copies-merge-field-export-style = Eksportstil
copies-merge-field-order = Rekkefølge
copies-merge-field-in-use = I bruk eller i papirkurven
copies-merge-field-target-date = Måldato
copies-merge-field-target-count = Tall som skal nås
copies-merge-field-picture-file = Bildefil
copies-merge-field-language = Språk
copies-merge-field-other = En annen innstilling
copies-merge-conflict-removed-mine = Fjernet i dette prosjektet, endret i kopien.
copies-merge-conflict-removed-other = Endret i dette prosjektet, fjernet i kopien.
copies-merge-conflict-gone-mine = Fjernet i dette prosjektet, finnes fortsatt i kopien.
copies-merge-conflict-gone-other = Finnes fortsatt i dette prosjektet, fjernet i kopien.
copies-merge-conflict-trashed-mine = Lagt i papirkurven i dette prosjektet, endret i kopien.
copies-merge-conflict-trashed-other = Endret i dette prosjektet, lagt i papirkurven i kopien.
copies-merge-conflict-moved = Flyttet til to steder.
# { $what } is the path of a file inside the project.
copies-merge-conflict-bytes = Begge har endret filen { $what }.
# Shown above the paths of the files on each side, for example "a" and "a/b", or "A" and "a".
copies-merge-conflict-clash = Disse filene kan ikke beholdes sammen, fordi navnene er i veien for hverandre. Velg hvilke som skal beholdes; de andre utelates.
copies-merge-value-mine = Dette prosjektet: { $value }
copies-merge-value-other = Kopien: { $value }
copies-merge-value-base = Før: { $value }
copies-merge-value-empty = (ingenting)
copies-merge-value-yes = ja
copies-merge-value-no = nei
copies-merge-value-in-use = i bruk
copies-merge-value-in-trash = i papirkurven
copies-merge-value-role-item = Element
copies-merge-value-no-day = ingen dag
copies-merge-value-resource-stored = en fil som oppbevares i prosjektet
copies-merge-value-resource-linked = en lenket fil
copies-merge-value-resource-web = en nettlenke
copies-merge-value-comment-range = ved noen få ord
copies-merge-value-comment-paragraph = ved et avsnitt
copies-merge-value-comment-document = ved hele teksten
copies-merge-value-milestone-item = ordene i dette elementet
copies-merge-value-milestone-book = ordene i hele boken fram til da
copies-merge-value-app-settings = programmets innstillinger
copies-merge-value-own-settings = egne innstillinger
copies-merge-answer-mine = Dette prosjektet
copies-merge-answer-other = Kopien
copies-merge-answer-both = Begge
# Read by a screen reader on the control that answers one question. { $row } names what it is about, { $question } is the sentence shown above the control.
copies-merge-answer-for = Hva som skal beholdes. { $row }. { $question }
copies-merge-open-text = Sammenlign tekstene…
copies-merge-open-text-named = Sammenlign tekstene til { $row }
copies-merge-keep-both-all = Behold begge for alle
copies-merge-keep-both-all-tooltip = Svarer Begge overalt der ingenting er valgt ennå og begge kan beholdes.
copies-merge-remaining = { $count ->
    [0] Alt er avgjort.
    [one] 1 svar trengs fortsatt.
   *[other] { $count } svar trengs fortsatt.
}
copies-merge-apply = Slå sammen
copies-merge-cancel = Avbryt
copies-merge-text-mine = Dette prosjektet
copies-merge-text-other = Kopien
copies-merge-text-base = Før begge endret den
copies-merge-text-no-base = Ingen felles versjon registrert
copies-merge-text-result = Det som beholdes
copies-merge-text-result-unanswered = Velg et svar for å se hva som beholdes
copies-merge-text-both-hint = Begge beholder avsnittene i dette prosjektet og setter kopiens etter dem, uten markering.
copies-merge-text-loading = Leser de to tekstene…
copies-merge-text-missing = Denne teksten kunne ikke leses fra de to filene.
copies-merge-text-close = Lukk
copies-merging = Slår sammen de to…
copies-merge-done = De to er slått sammen
copies-merge-done-unsaved = De to ble slått sammen på disken, men dette vinduet inneholder noe annet
copies-merge-kept-in-backups = De to tidligere versjonene er tatt vare på sammen med sikkerhetskopiene dine, under Prosjekt ▸ Sikkerhetskopier….
copies-merge-kept-at = De to tidligere versjonene er tatt vare på i { $mine } og { $other }.
copies-merge-comments-moved = { $count ->
    [one] 1 kommentar ble flyttet sammen med teksten sin.
   *[other] { $count } kommentarer ble flyttet sammen med teksten sin.
}
copies-merge-comments-orphaned = { $count ->
    [one] 1 kommentar mistet plassen sin i teksten og beholdes uten plass.
   *[other] { $count } kommentarer mistet plassen sin i teksten og beholdes uten plass.
}
# { $titles } is a list of titles, each between quotation marks.
copies-merge-reread = Les { $titles } på nytt: kopiens avsnitt ble satt etter dine, uten markering.
copies-merge-put-back = Sett tilbake min…
copies-merge-put-back-tooltip = Åpner din versjon fra før. Velg Gjenopprett der for å sette den tilbake som prosjektet.
copies-merge-plan-changed = Ingenting ble skrevet: en av de to filene ble endret mens du avgjorde.
copies-merge-look-again = Se igjen
copies-merge-unanswered = Ingenting ble skrevet: et spørsmål ble stående uten svar.
copies-merge-mine-changed = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden. Hent inn kopien på nytt.
copies-merge-mine-changed-kept = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden. Filen som lå der før, er tatt vare på i { $path }. Hent inn kopien på nytt.
copies-merge-other-unreadable = Ingenting ble skrevet: { $name } kan ikke lenger leses som et prosjekt.
copies-merge-other-newer-version = Ingenting ble skrevet: { $name } er skrevet av en nyere versjon av Skribisto. Oppdater Skribisto på denne datamaskinen, og hent så inn kopien på nytt.
copies-merge-different-project = Ingenting ble skrevet: { $name } er ikke en kopi av dette prosjektet.
copies-merge-target-missing = Ingenting ble skrevet: prosjektets fil ligger ikke lenger der den lå.
copies-merge-failed = De to kunne ikke slås sammen: { $error }
copies-merge-failed-kept = De to kunne ikke slås sammen, og prosjektets fil er ikke lenger den den var. Filen som lå der før, er tatt vare på i { $path }.
copies-folder-busy = Ingenting ble gjort: prosjektmappen { $path } blir akkurat nå erstattet av et annet vindu eller program. Prøv igjen om et øyeblikk.
copies-folder-in-doubt = Ingenting ble gjort: en tidligere erstatning av prosjektmappen ble avbrutt, og Skribisto kan ikke avgjøre hvordan den skal fullføres trygt. Se på mappene ved siden av prosjektet før du prøver igjen. Notatet som ble liggende er { $path }.
copies-folder-cannot-swap = Ingenting ble gjort: prosjektmappen { $path } kan ikke erstattes i sin helhet der den ligger. Velg et sted utenfor prosjektmappen for å ta vare på den tidligere versjonen.
copies-folder-copy-inside = Ingenting ble gjort: kopien { $path } ligger i prosjektmappen, som erstattes i sin helhet. Flytt først kopien ut av mappen.
copies-folder-keep-failed = Ingenting ble gjort: kopien { $path } kunne ikke tas vare på i sin helhet sammen med versjonene som er lagt til side, fordi en fil i den ikke kunne leses eller kopieres, eller disken er full. Ingenting ble erstattet.
copies-folder-not-here = Ingenting ble gjort: prosjektet { $path } er ikke på denne datamaskinen ennå; tjenesten som synkroniserer det, har det et annet sted foreløpig. La den hente prosjektet til denne datamaskinen, og prøv igjen.
copies-project-unreadable = Ingenting ble gjort: prosjektet { $path } kan ikke leses.
copies-set-aside-failed = Ingenting ble gjort: filen til dette prosjektet kunne ikke først tas vare på i { $path }.
copies-not-written = Ingenting ble endret: den nye versjonen av prosjektet kunne ikke skrives til { $path }.
copies-scratch-failed = Ingenting ble gjort: ingenting kunne skrives i arbeidsmappen til denne datamaskinen, { $path }.
copies-cancelled-after-recovery = Avbrutt. Før det stoppet, ble en tidligere avbrutt erstatning av { $path } fullført eller angret, og slik blir det: åpne prosjektet for å se hvilken versjon det nå inneholder.
copies-cancelled-after-recovery-kept-at = Avbrutt. Før det stoppet, ble en tidligere avbrutt erstatning av dette prosjektet fullført eller angret, og slik blir det. Kopien som ble hentet inn, er ikke lenger der den var; den tas vare på i { $path }.
copies-share-not-written = Ingen kopi ble skrevet til { $path }.
copies-share-no-folder = Ingen kopi ble skrevet: det finnes ingen mappe på { $path }. Velg en annen mappe.
# Der en kopi som en annen enhet sendte gjennom en utveksling, tas vare på som et eget prosjekt.
dialog-keep-received-title = Behold kopien som et eget prosjekt
# { $path } er der kopien skulle tas vare på; { $error } hvorfor det ikke gikk.
copies-keep-received-failed = Kopien kunne ikke tas vare på i { $path }: { $error }
copies-keep-received-open = Ingenting ble skrevet: { $path } er et prosjekt som er åpent i Skribisto. Velg et annet navn eller en annen mappe.
copies-keep-received-changed = Ingenting ble skrevet: filen på { $path } ble endret etter at du valgte den. Behold kopien på nytt.
copies-compare-not-saved = Ingenting ble sammenlignet: dette prosjektet kunne ikke lagres først. Det som stoppet lagringen, sier hvorfor.
copies-compare-project-changed = Ingenting ble sammenlignet: dette vinduet viser nå et annet prosjekt.
copies-received-left = I utvekslingsvinduet ble det gitt slipp på det den andre enheten sendte: kopien fra den andre enheten er ikke lenger på denne datamaskinen, så dette kan ikke prøves igjen. Utveksle på nytt for å ta imot kopien.
# Sies i stedet for setningene de er oppkalt etter, når det en annen enhet sendte, ble gitt slipp på i utvekslingsvinduet og forsvant med avslaget: bare hvorfor ingenting ble skrevet, og ikke noe neste steg. `copies-received-left` vises under hver av dem.
copies-other-windows-gone = Ingenting ble gjort: dette verket er åpent i andre vinduer.
copies-save-running-gone = Ingenting ble gjort: en lagring av dette verket pågikk fortsatt.
copies-save-first-gone = Ingenting ble gjort: dette prosjektet inneholder endringer som ikke er lagret.
copies-keep-received-open-gone = Ingenting ble skrevet: { $path } er et prosjekt som er åpent i Skribisto.
copies-share-onto-folder-gone = Ingenting ble skrevet: { $path } er et prosjekt som er lagret som mappe.
copies-keep-received-changed-gone = Ingenting ble skrevet: filen på { $path } ble endret etter at du valgte den.
copies-folder-not-whole-gone = Ingenting ble skrevet: prosjektet er lagret som mappe, og ikke hele mappen ligger på denne datamaskinen slik den sist ble lagret. En lagring fra en annen datamaskin kan fortsatt være på vei.
copies-replace-moved-gone = Ingenting ble erstattet: en av de to filene ble endret etter at de ble sammenlignet.
copies-replace-moved-kept-gone = Ingenting ble erstattet: prosjektfilen din ble endret mens kopien ble satt inn i stedet. Filen som lå der før, er tatt vare på i { $path }.
copies-merge-nothing-gone = De to skiller seg ikke lenger på den måten: den ene inneholder nå alt den andre gjør.
copies-newer-version-text-gone = { $name } er skrevet av en nyere versjon av Skribisto enn den på denne datamaskinen.
copies-merge-other-newer-version-gone = Ingenting ble skrevet: { $name } er skrevet av en nyere versjon av Skribisto enn den på denne datamaskinen.
copies-merge-mine-changed-gone = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden.
copies-merge-mine-changed-kept-gone = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden. Filen som lå der før, er tatt vare på i { $path }.
# En sammenslåing skrev ingenting, og tok vare på kopien som ble hentet inn, fordi den
# kopien ikke lenger var der den kom fra: den som er tatt vare på, er den eneste som er igjen.
# { $path } (og { $copy }) er der filer tas vare på på denne datamaskinen.
copies-merge-incoming-kept = Ingenting ble slått sammen, og prosjektfilen din er som den var. Kopien som ble hentet inn, er ikke lenger der den var; den tas vare på i { $path }.
copies-merge-mine-changed-incoming-kept = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden. Kopien som ble hentet inn, er ikke lenger der den var; den tas vare på i { $path }.
copies-merge-mine-changed-both-kept = Ingenting ble slått sammen: prosjektfilen din ble endret i mellomtiden. Filen som lå der før, er tatt vare på i { $path }, og kopien som ble hentet inn, er tatt vare på i { $copy }.
copies-folder-busy-gone = Ingenting ble gjort: prosjektmappen { $path } holdt på å bli erstattet av et annet vindu eller program.
copies-folder-in-doubt-gone = Ingenting ble gjort: en tidligere erstatning av prosjektmappen ble avbrutt, og Skribisto kan ikke avgjøre hvordan den skal fullføres trygt. Notatet som ble liggende er { $path }.
copies-folder-cannot-swap-gone = Ingenting ble gjort: prosjektmappen { $path } kan ikke erstattes i sin helhet der den ligger.
copies-folder-copy-inside-gone = Ingenting ble gjort: kopien { $path } lå i prosjektmappen, som erstattes i sin helhet.
copies-folder-not-here-gone = Ingenting ble gjort: prosjektet { $path } er ikke på denne datamaskinen ennå; tjenesten som synkroniserer det, har det et annet sted foreløpig.
copies-request-refused-gone = Ingenting ble gjort: Skribisto kunne ikke utføre denne forespørselen slik den ble gitt.
copies-request-refused = Ingenting ble gjort: Skribisto kunne ikke utføre denne forespørselen slik den ble gitt. Prøv igjen; skjer det igjen, ber vi deg melde fra.
# Spørres når en fil som åpnes, inneholder et prosjekt forfatteren allerede har.
copies-offer-title = Du har allerede dette prosjektet
copies-offer-here-text = { $name } er en kopi av prosjektet som er åpent i dette vinduet.
copies-offer-here-info = Åpnes den som den er, blir den enda et prosjekt ved siden av dette. Sammenligner du først, får du vite hvilken av de to som er nyest.
copies-offer-elsewhere-text = { $name } er en kopi av «{ $title }», som ligger i { $path }.
copies-offer-elsewhere-info = Åpnes den som den er, blir den enda et prosjekt ved siden av det. Vil du sammenligne de to, åpner du prosjektet ditt og velger Prosjekt ▸ Hent inn en kopi….
copies-offer-compare = Sammenlign
copies-offer-open-mine = Åpne prosjektet mitt

## Prosjekt ▸ Utveksle med en annen enhet…
## To enheter på samme lokale nettverk utveksler dette prosjektet: den ene viser en kode, den andre
## skriver den inn, og hver av dem får det den mangler. «Den andre enheten» er enheten på den
## andre siden; { $peer } er navnet den har gitt seg selv. «Dette prosjektet» er det som er åpent
## i vinduet. «Koden» vises på skjermen: et bilde en annen enhet kan lese, og den samme økten
## åpnes med en adresse og tjue tegn som skrives inn på en annen datamaskin.
exchange-title = Utveksle med en annen enhet
# Navnet denne datamaskinen gir kopien den sender, når den ikke kjenner navnet på den andre enheten.
exchange-copy-label = Utveksling
# Sies om en enhet som ikke har oppgitt noe navn.
exchange-unnamed-device = En enhet uten navn
exchange-close = Lukk
exchange-cancel = Avbryt
exchange-back = Tilbake
exchange-start-intro = Utveksle dette prosjektet med en annen enhet: de to sammenligner versjonene sine, og hver av dem får det den mangler. Ingenting erstattes på denne datamaskinen før du velger.
exchange-start-network = Begge enhetene må være på samme lokale nettverk, hjemme eller på jobben. Ingenting går via internett.
exchange-show-code = Vis en kode
exchange-show-code-hint = Denne datamaskinen viser en kode og venter på den andre enheten.
exchange-enter-code = Skriv inn en kode
exchange-enter-code-hint = Den andre enheten viser en kode, og denne datamaskinen skriver den inn.
exchange-devices-button = Enheter du har utvekslet med…
exchange-showing-title = Vis denne koden til den andre enheten
exchange-showing-intro = En annen enhet kan lese koden nedenfor. På en annen datamaskin velger du Prosjekt ▸ Utveksle med en annen enhet… ▸ Skriv inn en kode, og skriver inn én av adressene og koden.
exchange-addresses-label = Adresse
exchange-typed-code-label = Kode
exchange-typed-code-hint = Bare bokstaver og sifre; store og små bokstaver spiller ingen rolle, og bindestrekene kan utelates.
# Tekstalternativet til koden som vises som et bilde: { $code } er koden som skal skrives inn, { $address } en adresse med port.
exchange-code-alternative = En kode en annen enhet kan lese. Den samme utvekslingen åpnes med adressen { $address } og koden { $code }.
# Leses av en skjermleser i stedet for koden: { $code } er koden med et mellomrom mellom tegnene.
exchange-typed-code-spoken = Kode: { $code }
exchange-waiting-for-device = Venter på den andre enheten…
exchange-showing-limits = Koden gjelder for én utveksling, i høyst { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
}. Etter det lytter ingenting på denne datamaskinen.
exchange-showing-firewall = Hvis den andre enheten ikke får koblet til, kan det være at en brannmur på denne datamaskinen blokkerer den, eller at nettverket holder enhetene sine adskilt.
exchange-stop = Stopp
exchange-asking-title = { $peer } vil utveksle dette prosjektet
exchange-asking-question = Utveksle dette prosjektet med { $peer }?
exchange-peer-first-time = Dette er første gang { $peer } kobler til denne datamaskinen. Kontroller at det er enheten du utveksler med.
exchange-peer-known = Du har utvekslet med { $peer } før.
exchange-peer-known-as = Du har utvekslet med denne enheten før, da den het { $known_as }.
exchange-asking-nothing-sent = Ingenting av dette prosjektet er sendt. Ingenting sendes før du svarer.
exchange-asking-limit = { $peer } venter på svaret ditt i høyst { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
}.
exchange-refuse = Avslå
exchange-accept = Utveksle
exchange-writing-title = Skriver en kopi av dette prosjektet
exchange-writing-result-title = Skriver det sammenslåtte prosjektet for { $peer }
exchange-hosting-title = Utveksler med { $peer }
exchange-joining-title = Utveksler med den andre enheten
exchange-replying-title = Sender det sammenslåtte prosjektet til { $peer }
exchange-replying-nothing-title = Gir { $peer } beskjed om at ingenting kommer tilbake
exchange-phase-writing = Skriver en kopi av dette prosjektet…
exchange-phase-starting = Starter…
exchange-phase-waiting-host = Venter på { $peer }…
exchange-phase-waiting-guest = Venter på den andre enheten: den som skriver der, holder kanskje på å svare, eller å slå sammen de to versjonene.
exchange-phase-sending = Sender dette prosjektets kopi…
exchange-phase-sending-result = Sender det sammenslåtte prosjektet til { $peer }…
exchange-phase-receiving = Tar imot den andre enhetens kopi…
exchange-phase-comparing = Sammenligner de to versjonene…
exchange-cancelling = Avbryter… Utvekslingen stopper ved neste trinn. Hva som skjedde, står her når den har stoppet.
exchange-cancel-is-a-request = Avbryt ber utvekslingen om å stoppe. Det som allerede har nådd den andre enheten, blir værende der.
exchange-hosting-limit = Utvekslingen holdes åpen i opptil { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
} etter at du sa ja.
exchange-joining-limits = Den andre enheten har opptil { $first ->
    [one] { $first } minutt
   *[other] { $first } minutter
} på seg til å si ja, og deretter holdes utvekslingen åpen i opptil { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
} etter at den andre enheten sa ja.
exchange-decide-title = { $peer } venter på avgjørelsen din
exchange-decide-both = Dette prosjektet og versjonen { $peer } sendte, er begge endret siden de var like.
exchange-decide-no-common = Versjonen { $peer } sendte, er en kopi av dette prosjektet, men ingen av filene har registrert en tilstand som den andre har vært gjennom.
exchange-decide-choices = { $peer } venter på det du sender tilbake. Sammenlign og avgjør slår sammen de to, og det sammenslåtte prosjektet går til { $peer }. Send ingenting tilbake holder de to adskilt.
exchange-decide-merged-not-shown = De to ble slått sammen, men dette vinduet åpnet ikke resultatet, så det kan ikke sendes herfra.
exchange-decide-result-not-written = Det sammenslåtte prosjektet kunne ikke skrives for { $peer }. Ingenting ble sendt.
exchange-decide-result-cancelled = Skrivingen av det sammenslåtte prosjektet ble avbrutt. Ingenting ble sendt til { $peer }.
exchange-decide-limit = Utvekslingen holdes åpen i opptil { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
} etter at du sa ja.
exchange-compare-and-decide = Sammenlign og avgjør…
exchange-send-nothing = Send ingenting tilbake
exchange-merging = Slår sammen de to. { $peer } venter.
exchange-reloading = Åpner det sammenslåtte prosjektet…
exchange-entering-title = Skriv inn koden som vises på den andre enheten
exchange-entering-intro = På den andre enheten velger du Vis en kode. Skriv deretter inn her én av adressene den viser, og koden.
exchange-address-label = Adresse
exchange-address-placeholder = 192.168.1.20:41234
exchange-code-label = Kode
exchange-code-placeholder = XXXX-XXXX-XXXX-XXXX-XXXX
exchange-entering-paste = Hvis du har hele teksten i koden (den begynner med skribisto-link:), kan du lime den inn i feltet Adresse i stedet.
exchange-entering-network = Denne datamaskinen tilbyr sin egen versjon av dette prosjektet; ingenting her erstattes før du velger.
exchange-connect = Koble til
# Tittel på slutten av en utveksling. { $peer } kan være navnet på den andre enheten.
exchange-ended-title = Utveksling med { $peer }
exchange-stopped-title = Utvekslingen har stoppet
exchange-cancelled-title = Avbrutt
exchange-declined-title = Du avslo
exchange-declined = Du avslo { $peer }. Ingenting ble sendt, og økten er lukket.
exchange-ended-compare-hint = Det { $peer } sendte, er på denne datamaskinen. Sammenlign og avgjør viser hvordan det forholder seg til dette prosjektet: erstatt det, slå sammen de to, eller behold begge.
exchange-show-new-code = Vis en ny kode
exchange-try-again = Prøv igjen
# Et trinn mislyktes med en feil Skribisto ikke har egne ord for. { $error } er den feilen.
exchange-failed-untagged = Utvekslingen stoppet: { $error }

## Hvordan en utveksling endte. { $peer } er navnet på den andre enheten.
exchange-said-same = { $peer } og denne datamaskinen har samme versjon av dette prosjektet. Ingenting ble sendt.
exchange-said-sent-first = { $peer } hadde ingen kopi av dette prosjektet. Den tok imot denne datamaskinens versjon i sin helhet og sa at den tar den: ingenting erstattes der før den som skriver der, bestemmer seg.
exchange-said-sent-newer = Denne datamaskinens versjon var den nyeste. { $peer } tok imot den i sin helhet og sa at den tar den: ingenting erstattes der før den som skriver der, bestemmer seg.
exchange-said-sent = { $peer } tok imot denne datamaskinens versjon i sin helhet og sa at den tar den: ingenting erstattes der før den som skriver der, bestemmer seg.
exchange-said-received-newer = { $peer } har en nyere versjon av dette prosjektet, og den er nå på denne datamaskinen. Ingenting erstattes før du velger.
exchange-said-received-both = Versjonen { $peer } sendte, er på denne datamaskinen. Den og dette prosjektet er begge endret: ingenting erstattes før du velger.
exchange-said-received-no-common = Versjonen { $peer } sendte, er på denne datamaskinen, men ingen av filene har registrert en tilstand som den andre har vært gjennom. Ingenting erstattes før du velger.
exchange-said-received = Versjonen { $peer } sendte, er på denne datamaskinen. Ingenting erstattes før du velger.
exchange-said-peer-ended = { $peer } avsluttet utvekslingen før noen kopi ble sendt. Ingenting ble endret.
exchange-said-other-project = { $peer } har et annet prosjekt, ikke en kopi av dette. Ingenting ble sendt noen vei.
exchange-said-theirs-needs-newer = Kopien { $peer } sendte, ble skrevet av en nyere versjon av Skribisto, så den kan ikke leses her. Den ble ikke beholdt.
exchange-said-theirs-unreadable = Kopien { $peer } sendte, kan ikke leses som et prosjekt her. Den ble ikke beholdt.
exchange-said-received-peer-left = Versjonen { $peer } sendte, er på denne datamaskinen, men { $peer } var borte før utvekslingen kunne fortsette: ingenting mer ble sendt til den. Utveksle på nytt senere for å sende den det du bestemmer. Ingenting her erstattes før du velger.
exchange-said-sent-unreadable = Denne datamaskinens versjon nådde { $peer } i sin helhet, men { $peer } sa at den ikke kan lese den, så den tok den ikke.
exchange-said-sent-not-taken = Denne datamaskinens versjon nådde { $peer } i sin helhet, og { $peer } tok den ikke: den sa at den har den versjonen eller en senere, eller et annet prosjekt.
exchange-said-peer-left = { $peer } forsvant før utvekslingen var ferdig. Ingenting ble sendt til den, og ingenting den sendte, beholdes her.
exchange-said-guest-declined = { $peer } sa nei, eller lukket økten sin, før noe ble sendt. Dette prosjektet ble ikke endret.
exchange-said-no-result-guest = { $peer } tok imot denne datamaskinens versjon og sendte ingenting tilbake. Dette prosjektet ble ikke endret.
exchange-said-peer-needs-newer = { $peer } kan ikke lese denne datamaskinens versjon: den trenger en nyere versjon av Skribisto. Ingenting ble endret her.
exchange-said-peer-cannot-read = { $peer } kunne ikke lese denne datamaskinens versjon. Ingenting ble endret her.
exchange-said-not-taken-held = Versjonen { $peer } sendte, kom fram, men denne datamaskinen har den versjonen eller en senere, så den ble ikke beholdt.
exchange-said-not-taken-other = Versjonen { $peer } sendte, kom fram, men det er et annet prosjekt, så den ble ikke beholdt.
exchange-said-result-sent = Det sammenslåtte prosjektet nådde { $peer } i sin helhet, og { $peer } sa at den tar det: ingenting erstattes der før den som skriver der, bestemmer seg.
exchange-said-nothing-sent = { $peer } fikk beskjed om at ingenting kommer tilbake: de to versjonene forblir adskilt.
exchange-said-result-unreadable = Det sammenslåtte prosjektet nådde { $peer } i sin helhet, men { $peer } sa at den ikke kan lese det, så den tok det ikke.
exchange-said-result-not-taken = Det sammenslåtte prosjektet nådde { $peer } i sin helhet, og { $peer } tok det ikke: den sa at den har den versjonen eller en senere.
exchange-said-unsaid = Utvekslingen endte uten å si hva som ble gjort.
exchange-checking = Leser adressen og koden…
exchange-asking-unknown = Om { $peer } fortsatt venter, vet du først når du svarer.
exchange-decide-unknown = Om { $peer } fortsatt venter, vet du først når du sender svaret ditt.
exchange-decide-merged = De to versjonene er slått sammen i dette prosjektet. { $peer } venter: send den det sammenslåtte prosjektet, eller send ingenting tilbake.
exchange-send-merged = Send det sammenslåtte prosjektet
exchange-merging-note = Sammenslåingen skrives inn i dette prosjektet. Dette trinnet kan ikke stoppes; dialogen fortsetter av seg selv når det er ferdig.
exchange-ended-merged = Dette prosjektet inneholder de to versjonene slått sammen.
exchange-ended-taken = Den andre enheten hadde tatt imot denne datamaskinens versjon i sin helhet og sagt at den tar den; ikke noe svar kom tilbake.
# Spørres før man gir slipp på kopien en annen enhet sendte. { $peer } er navnet på den enheten.
exchange-leave-title = Gi slipp på det { $peer } sendte?
exchange-leave-text = Det { $peer } sendte, er på denne datamaskinen bare til du gir slipp på det. { $peer } har fortsatt sin egen versjon; denne datamaskinen beholder ingenting av det { $peer } sendte.
exchange-leave-close = Gi slipp på det og lukk
exchange-leave-again = Gi slipp på det og begynn på nytt
exchange-said-nothing-sent-merged = Dette prosjektet inneholder de to versjonene slått sammen. { $peer } fikk beskjed om at ingenting kommer tilbake: ingenting ble sendt til den.
exchange-asking-unsent = Ingenting ble sendt, og { $peer } venter fortsatt på svaret ditt. Utveksle skriver dette prosjektets kopi på nytt og sender den; Avslå avslutter økten.
exchange-decide-result-not-sent = Det sammenslåtte prosjektet ble ikke sendt, og { $peer } venter fortsatt: send det på nytt, eller send ingenting tilbake.
exchange-decide-not-compared = Sammenligningen startet ikke, og { $peer } venter fortsatt.
exchange-comparing-title = Sammenligner det { $peer } sendte
exchange-comparing-text = Dette prosjektet lagres først og sammenlignes deretter med det { $peer } sendte. Denne dialogen lukkes når sammenligningen starter.
exchange-ended-not-compared = Sammenligningen startet ikke. Det { $peer } sendte, er fortsatt på denne datamaskinen.
exchange-compare-copy-gone = Ingenting ble sammenlignet: det { $peer } sendte, er ikke lenger på denne datamaskinen.
# Enheten som skrev inn koden, har nådd enheten som viser den, og blir spurt om den skal sende kopien sin. { $peer } er navnet på enheten som viser koden.
exchange-reaching-title = Kobler til den andre enheten
exchange-phase-reaching = Kobler til den andre enheten og kontrollerer koden…
exchange-confirming-title = Du har nådd { $peer }
exchange-confirming-question = Sende dette prosjektets kopi til { $peer }?
exchange-host-first-time = Dette er første gang denne datamaskinen kobler til { $peer }. Kontroller at det er enheten som viser koden.
exchange-host-known = Denne datamaskinen har utvekslet med { $peer } før.
exchange-host-known-as = Denne datamaskinen har utvekslet med denne enheten før, da den het { $known_as }.
exchange-confirming-nothing-sent = Ingenting av dette prosjektet er sendt. Ingenting sendes før du svarer, og { $peer } må fortsatt si ja etter deg.
exchange-confirming-limit = { $peer } venter på svaret ditt i høyst { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
}.
exchange-confirming-unsent = Ingenting ble sendt, og { $peer } venter fortsatt på svaret ditt. Send skriver dette prosjektets kopi på nytt og sender den; Ikke send avslutter økten.
exchange-send = Send
exchange-dont-send = Ikke send
exchange-withheld-title = Du sendte ikke
exchange-withheld = Du sendte ikke dette prosjektet til { $peer }. { $peer } fikk beskjed, ingenting ble sendt, og økten er lukket.
exchange-joining-title-named = Utveksler med { $peer }
exchange-phase-waiting-guest-named = Venter på { $peer }: den som skriver der, holder kanskje på å svare, eller å slå sammen de to versjonene.
exchange-peer-deciding = En enhet har nådd denne datamaskinen. Den som skriver der, bestemmer om enhetens kopi skal sendes; ingenting er sendt.
# { $size } er en størrelse som 2,4 MB.
exchange-incoming-size = Det { $peer } sendte, er på { $size }.
exchange-refused-peer-declined = Den andre enheten avslo: den som skriver der, valgte å ikke sende enhetens kopi. Ingenting ble sendt noen vei, og økten er lukket.
exchange-refused-unanswered-host = Den som skriver på den andre enheten, sa ikke innen { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
} om enhetens kopi skal sendes, så økten ble lukket. Ingenting ble sendt.
exchange-refused-unanswered-guest = Du svarte ikke innen { $minutes ->
    [one] { $minutes } minutt
   *[other] { $minutes } minutter
}, så den andre enheten sluttet å vente og lukket økten sin. Ingenting ble sendt.
exchange-other-version-tried = En enhet som bruker en annen versjon av utvekslingen, prøvde å koble til og ble avvist. Koden gjelder fortsatt for en enhet som bruker denne versjonen.
exchange-withheld-saying = Du sendte ikke dette prosjektet til { $peer }. Ingenting ble sendt.
exchange-refused-host-left-before-answer = Den andre enheten lukket økten sin før du svarte. Ingenting ble sendt.
exchange-withheld-untold = Du sendte ikke dette prosjektet til { $peer }. { $peer } kunne ikke få beskjed om det: økten var allerede avsluttet. Ingenting ble sendt.
exchange-refused-lost-before-answer = Forbindelsen til den andre enheten ble brutt før du svarte. Ingenting ble sendt.

## Hvordan et trinn i en utveksling som har stoppet, beskrives. «Den andre enheten» er enheten på
## den andre siden.
exchange-cancelled-nothing = Avbrutt. Ingenting ble endret.
exchange-cancelled-await = Sluttet å vente på en annen enhet. Koden virker ikke lenger.
exchange-cancelled-write-offer = Avbrutt før koden ble vist. Ingenting ble sendt.
exchange-cancelled-serve = Avbrutt før dette prosjektets kopi hadde nådd den andre enheten i sin helhet. Ingenting den andre enheten sendte, beholdes her.
exchange-cancelled-write-result = Skrivingen av det sammenslåtte prosjektet ble avbrutt. Ingenting ble sendt.
exchange-cancelled-reply = Avbrutt før svaret hadde nådd den andre enheten i sin helhet. Utvekslingen er over.
exchange-cancelled-write-mine = Avbrutt før noe ble sendt. Dette prosjektet ble ikke endret.
exchange-cancelled-join = Avbrutt. Den andre enheten tok ikke denne datamaskinens versjon, ingenting den andre enheten sendte, beholdes her, og dette prosjektet ble ikke endret.
exchange-refused-cancelled-after-sent = Avbrutt, men først etter at den andre enheten hadde tatt imot denne datamaskinens versjon i sin helhet og sagt at den tar den. Ingenting kom tilbake, og dette prosjektet ble ikke endret.
exchange-refused-receipt-unconfirmed = Dette prosjektets kopi ble sendt i sin helhet, men den andre enheten bekreftet ikke at den tok imot den: den har den kanskje, kanskje ikke. Ingenting her ble endret.
exchange-refused-result-receipt-unconfirmed = Det sammenslåtte prosjektet ble sendt i sin helhet, men den andre enheten bekreftet ikke at den tok imot det: den har det kanskje, kanskje ikke.
exchange-refused-no-session-host = Denne utvekslingen er ikke lenger åpen på denne datamaskinen. Vis en ny kode for å utveksle på nytt.
exchange-refused-no-session = Denne utvekslingen er ikke lenger åpen på denne datamaskinen.
exchange-refused-busy = En annen utveksling er allerede åpen i Skribisto, kanskje i et annet vindu. Fullfør eller lukk den først.
exchange-refused-session-closed-host = Økten er avsluttet: den ble lukket, utvekslingen i den er over, eller tiden dens gikk ut. Vis en ny kode for å utveksle på nytt.
exchange-refused-session-closed-guest = Den andre enheten avsluttet utvekslingen, eller ingenting lytter der med denne koden lenger. Ingenting kom derfra, og dette prosjektet ble ikke endret.
exchange-refused-session-closed = Økten er avsluttet.
exchange-refused-too-many-attempts-host = { $attempts } forsøk på å koble til mislyktes, så økten ble lukket: en enhet uten koden kan ha prøvd. Vis en ny kode for å prøve igjen.
exchange-refused-too-many-attempts-guest = Den andre enheten lukket økten sin etter for mange mislykkede forsøk. Det trengs en ny kode på den andre enheten.
exchange-refused-too-many-connections-host = Det kom så mange tilkoblinger at økten ble lukket. Vis en ny kode for å prøve igjen.
exchange-refused-too-many-connections-guest = Den andre enheten lukket økten sin etter for mange tilkoblinger. Det trengs en ny kode på den andre enheten.
exchange-refused-handshake-refused = Enheten på den adressen åpnet ikke utvekslingen: den viser ikke denne koden, eller svaret dens ble endret underveis. Dette betyr ikke at koden er feil. Ingenting ble sendt.
exchange-refused-copy-changed-host = Ingenting ble sendt: dette prosjektets kopi ble endret mens den ble kopiert.
exchange-refused-copy-changed-guest = Ingenting ble sendt: dette prosjektets kopi ble endret mens den ble kopiert. Prøv igjen.
exchange-refused-result-changed = Ingenting ble sendt: det sammenslåtte prosjektet ble endret mens det ble kopiert.
exchange-refused-ended-without-result = Den andre enheten tok imot denne datamaskinens versjon i sin helhet og sa at den tar den, og avsluttet så utvekslingen uten å sende noe svar. Ingenting kom tilbake, og dette prosjektet ble ikke endret.
exchange-refused-local-error = Noe mislyktes på denne datamaskinen (en fil, en tilkobling eller kilden dens til tilfeldige tall), så utvekslingen stoppet.
exchange-refused-other-project = Ingenting ble sendt: det sammenslåtte prosjektet er ikke en kopi av den andre enhetens prosjekt.
exchange-refused-expired-host = { $minutes ->
    [one] Ingen enhet kom i løpet av det { $minutes } minuttet koden virket.
   *[other] Ingen enhet kom i løpet av de { $minutes } minuttene koden virket.
} Vis en ny kode for å prøve igjen.
exchange-refused-expired-guest = Tiden for økten på den andre enheten gikk ut. Det trengs en ny kode på den andre enheten.
exchange-refused-wrong-code = Det som svarte på den adressen, avviste koden. Det beviser ikke at koden er feil: kontroller koden og adressen mot den andre enheten, og prøv deretter igjen.
exchange-refused-unreachable = Ikke noe svar fra { $address }. Adressen eller porten er kanskje skrevet feil, de to enhetene er kanskje ikke på samme nettverk, en brannmur blokkerer kanskje tilkoblingen, eller nettverket holder kanskje enhetene sine adskilt. Dette er ikke en feil kode.
exchange-refused-timed-out = Den andre enheten sluttet å svare for lenge, så utvekslingen stoppet.
exchange-refused-peer-gone-serve = Tilkoblingen til den andre enheten ble brutt midt i utvekslingen. Ingenting den sendte, beholdes her.
exchange-refused-peer-gone-reply = Den andre enheten var borte før svaret hadde nådd den i sin helhet.
exchange-refused-peer-gone-join = Tilkoblingen til den andre enheten ble brutt midt i utvekslingen. Ingenting den sendte, beholdes her, og dette prosjektet ble ikke endret.
exchange-refused-frame-too-large = Den andre enheten sendte mer enn en melding kan romme, så utvekslingen stoppet. Ingenting av det ble beholdt.
exchange-refused-transfer-damaged = Det som kom fra den andre enheten, hang ikke sammen: avkortet, for langt eller endret underveis. Ingenting av det ble beholdt.
exchange-refused-unexpected-message = Den andre enheten sendte noe utvekslingen ikke venter på det tidspunktet, så utvekslingen stoppet.
exchange-refused-not-private = { $address } er ikke på et privat lokalt nettverk, så ingenting ble sendt dit. En utveksling kobler bare til innenfor et nettverk hjemme eller på kontoret.
exchange-refused-no-private-address = Denne datamaskinen har ingen adresse på et privat lokalt nettverk å lytte på. Koble den til samme nettverk som den andre enheten, og vis deretter en ny kode.
exchange-refused-not-an-address = { $address } er ikke en adresse denne datamaskinen kan lytte på, så ingen kode ble vist.
exchange-refused-no-allowed-address = Ingen av adressene denne datamaskinen hadde lov til å lytte på, er dens egen, eller ingen av dem kunne brukes, så ingen kode ble vist.
exchange-refused-not-a-code = Det som ble skrevet inn, kan ikke leses som en adresse og en kode. Kontroller dem mot den andre enheten.
exchange-refused-other-version = Den andre enheten bruker en annen versjon av utvekslingen. Oppdater Skribisto på begge enhetene, og prøv deretter igjen.
exchange-refused-copy-too-large = En kopi i denne utvekslingen er større enn et prosjekt kan være, så utvekslingen stoppet. Ingenting av den ble beholdt.
exchange-refused-copy-unreadable = Ingenting ble sendt: dette prosjektets kopi til den andre enheten kunne ikke leses tilbake.
exchange-refused-result-unreadable = Ingenting ble sendt: kopien av det sammenslåtte prosjektet kunne ikke leses tilbake.
exchange-refused-state-unreadable = Filen som inneholder denne datamaskinens identitet for utvekslinger, kan ikke leses: { $path }. Den ble latt være som den er, og ingenting ble sendt.
exchange-refused-no-place = Ingenting ble gjort: Skribisto har ingen mappe på denne datamaskinen til å ta vare på det en utveksling trenger.
exchange-refused-not-confirmed = Ingenting ble sendt: enheten i økten er ikke den du sa ja til.
exchange-refused-wrong-step = Ingenting ble gjort: økten er ikke lenger på det trinnet.

## Enheter du har utvekslet med
exchange-devices-title = Enheter du har utvekslet med
exchange-devices-intro = En enhet blir husket når du har utvekslet med den, og omtales som kjent når den kommer igjen. En enhet du glemmer, behandles som en enhet som kommer for første gang, ved neste utveksling.
exchange-devices-none = Ingen enheter ennå.
# { $first } og { $last } er en dato og et klokkeslett.
exchange-devices-dates = Første utveksling { $first }. Sist sett { $last }.
exchange-devices-forget = Glem
# Leses av en skjermleser på Glem-knappen til én enhet.
exchange-devices-forget-named = Glem { $device }
exchange-devices-forgotten = { $device } er glemt.
exchange-devices-not-known = { $device } var allerede glemt.
