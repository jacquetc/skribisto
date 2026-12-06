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
tips-announcement = Tipp: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = A teljes tipp elolvasása
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Mutassa meg
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Következő tipp
# Tooltip and accessible name of the button that removes the tip.
tips-hide = A tipp elrejtése

## Settings and the Help menu

settings-show-tips = Tipp megjelenítése indításkor
settings-show-tips-tip = Projekt megnyitásakor egy rövid tipp jelenik meg az állapotsoron, és egy perc múlva eltűnik. A Súgó ▸ Tipp megjelenítése bármikor mutat egyet, akkor is, ha ez ki van kapcsolva.
menu-help-tip = &Tipp megjelenítése
shortcut-name-help-tip = Tipp megjelenítése

## The tips

tip-work-settings = A csak erre a projektre vonatkozó beállításokat a { settings-title } ablakban, a projekt címét viselő szakaszban találja.
tip-command-palette = Nyomja meg a(z) { $keys } billentyűt, és írja be egy parancs nevének egy részét, hogy menük nélkül futtassa.
tip-autosave-off = Az automatikus mentés ki van kapcsolva, amíg be nem kapcsolja a { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave } oldalon.
tip-story-bible-entry = Egy jegyzet történetbiblia-bejegyzéssé válik, ha olyan címkét ad neki, amelynél be van kapcsolva a(z) { settings-tags-discoverable } beállítás.
tip-go-to = Nyomja meg a(z) { $keys } billentyűt, írjon be néhány betűt, és nyomja meg az Enter billentyűt, hogy bármelyik elemre ugorjon.
tip-backup-folder = A biztonsági másolatok a Skribisto saját mappájába kerülnek; egy másik lemezen lévőt a { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup } oldalon adhat hozzá.
tip-scratchpad = A { scratchpad-title } ({ $keys }) minden elemhez saját jegyzeteket őriz, amelyek soha nem kerülnek exportálásra, és semmibe nem számítanak bele.
tip-convert-to = Kattintson a jobb gombbal egy jelenetre, és válassza az Átalakítás parancsot, hogy a szöveg elvesztése nélkül változtassa meg a típusát.
tip-versions = A { versions-title } panel ({ $keys }) egy szöveg korábbi állapotát hozza vissza ezzel: { versions-restore-button }.
tip-fade = A(z) { $keys } elhalványítja a szöveget az éppen írt mondat körül.
tip-add-as-note = Jelöljön ki egy nevet a szövegben, kattintson a jobb gombbal, és válassza a Hozzáadás jegyzetként… parancsot, hogy a történetbibliába kerüljön.
tip-next-scene = Írás közben a(z) { $next } a következő, a(z) { $previous } az előző jelenetet nyitja meg.
tip-tips-off = Az ilyen tippeket a { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } oldalon kapcsolhatja ki.
tip-backup-now = A Projekt ▸ Biztonsági másolat készítése most azonnal biztonsági másolatot készít a projektjéről.
tip-open-beside = Kattintson a jobb gombbal egy elemre az { binder } panelen, és válassza a Megnyitás oldalt parancsot, hogy a szövege mellett olvassa.
tip-scene-break = A(z) { $scene } jelenettörést, a(z) { $major } nagy jelenettörést jelöl.
tip-tabs-kept = A { settings-tab-limit } beállítás a { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } oldalon szabja meg, hány lap marad nyitva.
tip-names-italics = Kapcsolja be egy címkénél az { settings-tags-write-in-italics } beállítást, és bejegyzéseinek nevei gépelés közben dőlt betűssé válnak.
tip-deleted-back = A végleg törölt jelenet visszahozható: nyissa meg a { timeline-title } nézetet ({ $keys }), és válassza a { versions-recreate-button } lehetőséget.
tip-comment = Jelöljön ki szavakat, és nyomja meg a(z) { $keys } billentyűt, hogy megjegyzést fűzzön hozzájuk a margón.
tip-picture-external = Kattintson a jobb gombbal egy képre, és válassza a Megnyitás másik alkalmazásban parancsot: amit ott ment, visszakerül a szövegébe.
tip-unnumber = Ha egy prológust ki akar hagyni a fejezetszámozásból, kattintson rá a jobb gombbal, és válassza a Fejezet számozásának kikapcsolása parancsot.
tip-text-replacements = A { settings-page-text-replacements } gépelés közben kibontják a rövidítéseket; közvetlenül utána a Backspace visszavonja ezt.
tip-keymap = Minden gyorsbillentyű módosítható a { settings-title } ▸ { settings-page-keymap } oldalon.
tip-insert-name = Kattintson a jobb gombbal a szövegben, és válassza a { name-picker-menu-row } parancsot, hogy nevet válasszon a történetbibliából.
tip-distribute = Kattintson egy könyvnél vagy fejezetnél az { goal-distribute-action } gombra, hogy a célértékét szétossza a benne lévő elemek között.
tip-typewriter = Az { settings-typewriter } egy magasságban tartja a sort; ezt a magasságot a { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } oldalon módosíthatja ({ settings-typewriter-position }).
tip-pin-tab = Rögzítsen egy lapot a(z) { $keys } billentyűvel: a Többi bezárása és az Összes bezárása ekkor nyitva hagyja.
tip-bell = A túl hamar eltűnt üzenet megmarad az állapotsor csengője alatt.
tip-always-forward = A { games-forward-name } a piszkozat írása közben letiltja a Backspace, a Delete, a kivágás és a visszavonás használatát; az { games-title } közül indíthatja.
tip-import-here = Kattintson a jobb gombbal egy elemre az { binder } panelen, és válassza az Importálás ide… parancsot, hogy Word-, Markdown- vagy szövegfájlokat hozzon be.
tip-suggest-names = Kapcsolja be a { settings-suggest-names } beállítást a { settings-title } ablakban, majd a Tab billentyűvel fejezze be a nevet.
tip-search-settings = A { settings-search } mező név alapján megtalál egy beállítást, és az oldalára ugrik.
tip-no-break-space = A(z) { $keys } nem törhető szóközt szúr be, amely két szót egy sorban tart.
tip-target = Töltse ki egy jelenetnél vagy fejezetnél a { inspector } panel { inspector-goal } mezőjét, és az állapotsor mutatja a haladását.
tip-picture-drop = Ejtsen egy képfájlt a szövegére, vagy illesszen be egyet, hogy oda kerüljön.
tip-new-window = A(z) { $keys } egy második ablakban is megnyitja ugyanazt a projektet, hogy két fejezetet egymás mellett lásson.
tip-export-comments = A Word- és LibreOffice-exportok tartalmazzák a megjegyzéseit, hacsak ki nem kapcsolja az exportstílusban a(z) { settings-styles-field-comments } beállítást.
tip-other-names = Adjon beceneveket egy történetbiblia-bejegyzés { note-details-aliases } mezőjéhez, és a Skribisto a jeleneteiben is megtalálja őket.
tip-highlight-caret = A { settings-highlight-scope } beállítás a { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } oldalon árnyalja az éppen írt mondatot vagy bekezdést.
tip-multi-select = Jelöljön ki több elemet az { binder } panelen, majd a jobb gombbal egyszerre adhat nekik feliratot, kettőzheti vagy a kukába teheti őket.
tip-replace = A(z) { $keys } a projektkeresést nyitja meg, a { search-replace-label } mezővel együtt; az { search-replace-all } egyetlen visszavonható lépés.
tip-user-name = Írja be a nevét a { settings-title } ▸ { settings-page-user } oldalon ({ settings-field-user-name }), hogy a megjegyzései alá legyenek írva.
tip-statuses = Írási szakaszait a projekt beállításaiban, az { settings-page-statuses } oldalon nevezheti át, rendezheti át vagy bővítheti.
tip-footnote = A(z) { $keys } lábjegyzetet szúr be a kurzornál.
tip-distraction-free-gear = Zavarmentes módban az alul lévő fogaskerékkel kilépés nélkül módosíthatja a betűtípust, a szövegméretet és a témát.
tip-french-spacing = Franciául ír? Kapcsolja be a(z) { settings-punctuation-spacing } beállítást a { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation } oldalon.
tip-scene-language = Egy jelenetnek saját helyesírási nyelve lehet: állítsa be a { inspector } panel { inspector-dict-language } mezőjében.
tip-save-as-template = Írjon meg egyszer egy szereplőlapot, majd az újrahasznosításhoz válassza a Dokumentum menü Mentés sablonként… parancsát.
tip-parts-only = A { full-book } nézetben válassza a(z) { stream-show-parts-only } vagy a(z) { stream-show-down-to-chapters } lehetőséget, hogy vázlatként olvassa a könyvét.
tip-read-as-exported = Kapcsolja be a { full-book } nézetben az { stream-read-as-exported } beállítást, hogy úgy lássa a könyvet, ahogy az olvasója megkapja.
tip-corkboard-drop = A parafatáblán ejtsen egy kártyát egy fejezet kártyájára, hogy abba a fejezetbe kerüljön.
tip-book-stands = A Projekt ▸ { status-completion-open } megmutatja, hány jelenet készült el.
tip-resource-drag = Húzzon egy forrást a { resources-title } panelről az { binder } panel egy elemére, hogy ahhoz is csatolja.
tip-text-scale = Az alkalmazás minden szövegét felnagyíthatja a { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } oldalon ({ settings-field-text-scale }).
tip-theme-duplicate = Saját témához használja egy témán a { settings-themes-duplicate } gombot a { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } oldalon.
tip-show-a-tip = A Súgó ▸ Tipp megjelenítése bármikor újabb tippet mutat.
tip-trash = A { trash-title } ({ $keys }) addig őrzi a törölt elemeket, amíg ki nem üríti.
tip-panels = A(z) { $keys } megjeleníti vagy elrejti az { binder } oldalán lévő paneleket; a Nézet ▸ Panelek minden panelt felsorol a gyorsbillentyűjével.
tip-import-read-only = Egy Scrivener- vagy Manuskript-projekt importálása csak olvassa azt; az eredeti változatlan marad.
tip-move-tab-window = Kattintson a jobb gombbal egy lapra, és válassza az Áthelyezés új ablakba parancsot, hogy egy másik képernyőre tegye.
tip-point-of-view = A { inspector } panel { pov-add } parancsával adhatja meg, kinek a szemével látjuk a jelenetet.
tip-line-break = A(z) { $keys } új sort kezd ugyanabban a bekezdésben, ami versekhez, dalokhoz és levelekhez illik.
tip-binder-move = Az { binder } panelen a(z) { $up } és a(z) { $down } egér nélkül mozgatja a kijelölt elemet.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Tipp az állapotsoron
