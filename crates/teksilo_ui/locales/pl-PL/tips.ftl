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
tips-announcement = Wskazówka: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Przeczytaj całą wskazówkę
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Pokaż mi
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Następna wskazówka
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Ukryj tę wskazówkę

## Settings and the Help menu

settings-show-tips = Pokazuj wskazówkę przy uruchomieniu
settings-show-tips-tip = Po otwarciu projektu w pasku stanu pojawia się jedna krótka wskazówka, która znika po minucie. Pomoc ▸ Pokaż wskazówkę wyświetla ją w każdej chwili, nawet gdy ta opcja jest wyłączona.
menu-help-tip = Pokaż &wskazówkę
shortcut-name-help-tip = Pokaż wskazówkę

## The tips

tip-work-settings = Ustawienia dotyczące tylko tego projektu znajdziesz w oknie { settings-title }, w sekcji z jego tytułem.
tip-command-palette = Naciśnij { $keys } i wpisz część nazwy polecenia, aby je uruchomić bez korzystania z menu.
tip-autosave-off = Autozapis jest wyłączony, dopóki go nie włączysz: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Notatka staje się wpisem biblii opowieści, gdy dasz jej znacznik z włączoną opcją „{ settings-tags-discoverable }”.
tip-go-to = Naciśnij { $keys }, wpisz kilka liter i naciśnij Enter, aby przejść do dowolnego elementu.
tip-backup-folder = Kopie zapasowe trafiają do własnego folderu Skribisto; dodaj drugi na innym dysku: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = { scratchpad-title } ({ $keys }) przechowuje prywatne notatki do każdego elementu, które nigdy nie są eksportowane ani liczone.
tip-convert-to = Kliknij scenę prawym przyciskiem i wybierz „Przekształć w”, aby zmienić jej rodzaj bez utraty tekstu.
tip-versions = Panel „{ versions-title }” ({ $keys }) przywraca starszy stan tekstu przyciskiem „{ versions-restore-button }”.
tip-fade = { $keys } przygasza tekst wokół zdania, które piszesz.
tip-add-as-note = Zaznacz imię w tekście, kliknij prawym przyciskiem i wybierz „Dodaj jako notatkę…”, aby zapisać je w biblii opowieści.
tip-next-scene = Podczas pisania { $next } otwiera następną scenę, a { $previous } poprzednią.
tip-tips-off = Takie wskazówki można wyłączyć: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projekt ▸ Utwórz kopię zapasową teraz od razu tworzy kopię zapasową Twojego projektu.
tip-open-beside = Kliknij element w panelu „{ binder }” prawym przyciskiem i wybierz „Otwórz obok”, aby czytać go obok swojego tekstu.
tip-scene-break = Naciśnij { $scene }, aby wstawić separator sceny, lub { $major }, aby wstawić większy.
tip-tabs-kept = Opcja „{ settings-tab-limit }” ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }) określa, ile kart pozostaje otwartych.
tip-names-italics = Włącz „{ settings-tags-write-in-italics }” dla znacznika, a imiona jego wpisów zmienią się w kursywę, gdy tylko je wpiszesz.
tip-deleted-back = Scenę usuniętą na dobre można odzyskać: otwórz „{ timeline-title }” ({ $keys }) i wybierz „{ versions-recreate-button }”.
tip-comment = Zaznacz słowa i naciśnij { $keys }, aby dodać komentarz na marginesie.
tip-picture-external = Kliknij obraz prawym przyciskiem i wybierz „Otwórz w innej aplikacji”: to, co tam zapiszesz, wróci do Twojego tekstu.
tip-unnumber = Aby pominąć prolog w numeracji rozdziałów, kliknij go prawym przyciskiem i wybierz „Nie numeruj tego rozdziału”.
tip-text-replacements = { settings-page-text-replacements } rozwijają skróty podczas pisania; Backspace naciśnięty zaraz potem cofa zamianę.
tip-keymap = Każdy skrót można zmienić: { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Kliknij prawym przyciskiem w tekście i wybierz „{ name-picker-menu-row }”, aby wstawić imię z biblii opowieści.
tip-distribute = Kliknij „{ goal-distribute-action }” przy książce lub rozdziale, aby rozdzielić cel między elementy w środku.
tip-typewriter = „{ settings-typewriter }” trzyma Twój wiersz na jednej wysokości; „{ settings-typewriter-position }” ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) ją zmienia.
tip-pin-tab = Przypnij kartę skrótem { $keys }: „Zamknij pozostałe” i „Zamknij wszystkie” zostawią ją wtedy otwartą.
tip-bell = Komunikat, który zniknął zbyt szybko, czeka pod dzwonkiem w pasku stanu.
tip-always-forward = „{ games-forward-name }” wyłącza Backspace, Delete, Wytnij i Cofnij na czas pisania szkicu; uruchom grę w panelu „{ games-title }”.
tip-import-here = Kliknij element w panelu „{ binder }” prawym przyciskiem i wybierz „Importuj tutaj…”, aby wczytać pliki Word, Markdown lub tekstowe.
tip-suggest-names = Włącz „{ settings-suggest-names }” w oknie { settings-title }, a potem naciskaj Tab, aby dokończyć imię.
tip-search-settings = Pole „{ settings-search }” znajduje opcję po nazwie i przechodzi do jej strony.
tip-no-break-space = Naciśnij { $keys }, aby wstawić spację nierozdzielającą, która trzyma dwa słowa w jednym wierszu.
tip-target = Ustaw „{ inspector-goal }” sceny lub rozdziału w panelu „{ inspector }”, a pasek stanu pokaże Twoje postępy.
tip-picture-drop = Upuść plik obrazu na tekst albo go wklej, aby go tam umieścić.
tip-new-window = Naciśnij { $keys }, aby pokazać ten sam projekt w drugim oknie i mieć dwa rozdziały obok siebie.
tip-export-comments = Eksporty do formatów Word i LibreOffice zawierają Twoje komentarze, chyba że w stylu eksportu wyłączysz „{ settings-styles-field-comments }”.
tip-other-names = Dodaj przezwiska w polu „{ note-details-aliases }” wpisu biblii opowieści, a Skribisto znajdzie je też w Twoich scenach.
tip-highlight-caret = „{ settings-highlight-scope }” ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) wyróżnia zdanie lub akapit, który piszesz.
tip-multi-select = Zaznacz kilka elementów w panelu „{ binder }” i kliknij prawym przyciskiem, aby razem nadać im etykietę, zduplikować je lub przenieść do kosza.
tip-replace = { $keys } otwiera wyszukiwanie w projekcie z gotowym polem „{ search-replace-label }”; „{ search-replace-all }” można cofnąć jednym krokiem.
tip-user-name = Aby Twoje komentarze były podpisane, wypełnij pole „{ settings-field-user-name }” na stronie „{ settings-page-user }” w oknie { settings-title }.
tip-statuses = Zmieniaj nazwy i kolejność etapów pisania lub dodawaj nowe w ustawieniach tego projektu, na stronie „{ settings-page-statuses }”.
tip-footnote = Naciśnij { $keys }, aby wstawić przypis w miejscu kursora.
tip-distraction-free-gear = W trybie bez rozpraszania koło zębate na dole zmienia czcionkę, rozmiar tekstu i motyw bez wychodzenia z trybu.
tip-french-spacing = Piszesz po francusku? Włącz „{ settings-punctuation-spacing }”: { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Scena może mieć własny język sprawdzania pisowni: ustaw „{ inspector-dict-language }” w panelu „{ inspector }”.
tip-save-as-template = Napisz kartę postaci raz, a potem wybierz „Zapisz jako szablon…” w menu Dokument, aby używać jej ponownie.
tip-parts-only = W widoku „{ full-book }” wybierz „{ stream-show-parts-only }” lub „{ stream-show-down-to-chapters }”, aby czytać książkę jak konspekt.
tip-read-as-exported = Włącz „{ stream-read-as-exported }” w widoku „{ full-book }”, aby zobaczyć książkę tak, jak dostanie ją czytelnik.
tip-corkboard-drop = Na tablicy korkowej upuść kartę na kartę rozdziału, aby przenieść ją do tego rozdziału.
tip-book-stands = Projekt ▸ { status-completion-open } pokazuje, ile scen jest ukończonych.
tip-resource-drag = Przeciągnij zasób z panelu „{ resources-title }” na element w panelu „{ binder }”, aby dołączyć go również tam.
tip-text-scale = „{ settings-field-text-scale }” ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }) powiększa cały tekst aplikacji.
tip-theme-duplicate = Aby stworzyć własny motyw, użyj „{ settings-themes-duplicate }” przy istniejącym: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }.
tip-show-a-tip = Pomoc ▸ Pokaż wskazówkę wyświetla kolejną wskazówkę w dowolnej chwili.
tip-trash = Usunięte elementy czekają w panelu „{ trash-title }” ({ $keys }), dopóki go nie opróżnisz.
tip-panels = { $keys } pokazuje lub ukrywa panele po stronie panelu „{ binder }”; Widok ▸ Panele wymienia wszystkie panele wraz ze skrótami.
tip-import-read-only = Import projektu Scrivener lub Manuskript tylko go odczytuje; oryginał pozostaje bez zmian.
tip-move-tab-window = Kliknij kartę prawym przyciskiem i wybierz „Przenieś do nowego okna”, aby umieścić ją na innym ekranie.
tip-point-of-view = Użyj „{ pov-add }” w panelu „{ inspector }”, aby określić, czyimi oczami opowiedziana jest scena.
tip-line-break = { $keys } zaczyna nową linię w tym samym akapicie, co przydaje się w poezji, piosenkach i listach.
tip-binder-move = W panelu „{ binder }” { $up } i { $down } przesuwają zaznaczony element bez użycia myszy.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Wskazówka w pasku stanu
