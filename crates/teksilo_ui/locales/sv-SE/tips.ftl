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
tips-announcement = Tips: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Läs hela tipset
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Visa mig
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Nästa tips
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Dölj det här tipset

## Settings and the Help menu

settings-show-tips = Visa ett tips vid start
settings-show-tips-tip = Ett kort tips visas i statusfältet när ett projekt öppnas och försvinner efter en minut. Hjälp ▸ Visa ett tips visar ett när som helst, även när detta är avstängt.
menu-help-tip = Visa ett &tips
shortcut-name-help-tip = Visa ett tips

## The tips

tip-work-settings = Inställningarna som bara gäller det här projektet finns i { settings-title }, i avsnittet med projektets titel.
tip-command-palette = Tryck på { $keys } och skriv en del av ett kommandos namn för att köra det utan menyerna.
tip-autosave-off = Automatisk sparning är av tills du slår på den i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = En anteckning blir en post i berättelsebibeln när du ger den en tagg där { settings-tags-discoverable } är påslaget.
tip-go-to = Tryck på { $keys }, skriv några bokstäver och tryck på Enter för att hoppa till valfritt objekt.
tip-backup-folder = Säkerhetskopior hamnar i Skribistos egen mapp; lägg till en på en annan disk i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = { scratchpad-title } ({ $keys }) rymmer privata anteckningar för varje objekt, som aldrig exporteras eller räknas.
tip-convert-to = Högerklicka på en scen och välj Konvertera till för att ändra vad den är utan att förlora texten.
tip-versions = Panelen { versions-title } ({ $keys }) återställer ett äldre tillstånd av en text med { versions-restore-button }.
tip-fade = { $keys } tonar ned texten runt meningen du skriver.
tip-add-as-note = Markera ett namn i texten, högerklicka och välj Lägg till som anteckning… för att föra in det i berättelsebibeln.
tip-next-scene = Medan du skriver öppnar { $next } nästa scen och { $previous } den föregående.
tip-tips-off = Tips som det här kan stängas av i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projekt ▸ Säkerhetskopiera nu gör genast en säkerhetskopia av ditt projekt.
tip-open-beside = Högerklicka på ett objekt i panelen { binder } och välj Öppna bredvid för att läsa det bredvid din text.
tip-scene-break = Tryck på { $scene } för att markera en scenbrytning, eller { $major } för en större.
tip-tabs-kept = { settings-tab-limit }, i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, anger hur många flikar som förblir öppna.
tip-names-italics = Slå på { settings-tags-write-in-italics } för en tagg, så blir namnen på dess poster kursiva medan du skriver dem.
tip-deleted-back = En scen som tagits bort för gott kan komma tillbaka: öppna { timeline-title } ({ $keys }) och välj { versions-recreate-button }.
tip-comment = Markera ord och tryck på { $keys } för att kommentera i marginalen.
tip-picture-external = Högerklicka på en bild och välj Öppna i en annan app: det du sparar där kommer tillbaka in i din text.
tip-unnumber = Om en prolog inte ska räknas med i kapitelnumreringen, högerklicka på den och välj Numrera inte det här kapitlet.
tip-text-replacements = { settings-page-text-replacements } expanderar förkortningar medan du skriver; Backsteg direkt efteråt ångrar det.
tip-keymap = Alla kortkommandon kan ändras i { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Högerklicka i texten och välj { name-picker-menu-row } för att hämta ett namn från berättelsebibeln.
tip-distribute = Klicka på { goal-distribute-action } på en bok eller ett kapitel för att fördela dess ordmål mellan objekten i den.
tip-typewriter = { settings-typewriter } håller raden på samma höjd; { settings-typewriter-position }, i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, flyttar den.
tip-pin-tab = Fäst en flik med { $keys }: Stäng övriga och Stäng alla lämnar den då öppen.
tip-bell = Ett meddelande som försvann för fort sparas under klockan i statusfältet.
tip-always-forward = { games-forward-name } stänger av Backsteg, Delete, Klipp ut och Ångra medan du skriver ditt utkast; starta det från { games-title }.
tip-import-here = Högerklicka på ett objekt i panelen { binder } och välj Importera hit… för att hämta in Word-, Markdown- eller textfiler.
tip-suggest-names = Slå på { settings-suggest-names } i { settings-title } och tryck sedan på Tab för att skriva klart ett namn.
tip-search-settings = { settings-search } hittar ett alternativ efter dess namn och hoppar till dess sida.
tip-no-break-space = Tryck på { $keys } för ett hårt mellanslag som håller ihop två ord på samma rad.
tip-target = Fyll i { inspector-goal } för en scen eller ett kapitel i panelen { inspector } så visar statusfältet hur långt du har kommit.
tip-picture-drop = Släpp en bildfil på texten, eller klistra in en, för att lägga den där.
tip-new-window = Tryck på { $keys } för att visa samma projekt i ett andra fönster, med två kapitel sida vid sida.
tip-export-comments = Export till Word och LibreOffice tar med dina kommentarer om du inte stänger av { settings-styles-field-comments } i exportstilen.
tip-other-names = Lägg till smeknamn under { note-details-aliases } i en post i berättelsebibeln, så hittar Skribisto dem i dina scener också.
tip-highlight-caret = { settings-highlight-scope }, i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, färgar in meningen eller stycket du skriver.
tip-multi-select = Markera flera objekt i panelen { binder } och högerklicka sedan för att ange etikett, duplicera eller flytta dem till papperskorgen på en gång.
tip-replace = { $keys } öppnar projektsökningen med { search-replace-label } redo; { search-replace-all } är ett enda steg som kan ångras.
tip-user-name = Fyll i { settings-field-user-name } under { settings-page-user } i { settings-title } så signeras kommentarerna du skriver.
tip-statuses = Byt namn på, ordna om eller lägg till dina skrivstadier i det här projektets inställningar, på sidan { settings-page-statuses }.
tip-footnote = Tryck på { $keys } för att infoga en fotnot vid markören.
tip-distraction-free-gear = I distraktionsfritt läge byter kugghjulet längst ned typsnitt, textstorlek och tema utan att du lämnar läget.
tip-french-spacing = Skriver du på franska? Slå på { settings-punctuation-spacing } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = En scen kan ha ett eget språk för stavningskontroll: ange { inspector-dict-language } i panelen { inspector }.
tip-save-as-template = Skriv ett personblad en gång och välj sedan Spara som mall… i menyn Dokument för att återanvända det.
tip-parts-only = I vyn { full-book } väljer du { stream-show-parts-only } eller { stream-show-down-to-chapters } för att läsa boken som en disposition.
tip-read-as-exported = Slå på { stream-read-as-exported } i vyn { full-book } för att se boken så som din läsare får den.
tip-corkboard-drop = Släpp ett kort på ett kapitelkort på anslagstavlan för att flytta in det i det kapitlet.
tip-book-stands = Projekt ▸ { status-completion-open } visar hur många scener som är klara.
tip-resource-drag = Dra en resurs från panelen { resources-title } till ett objekt i panelen { binder } för att bifoga den där också.
tip-text-scale = { settings-field-text-scale }, i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, förstorar all text i appen.
tip-theme-duplicate = { settings-themes-duplicate } ett tema i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } för att göra ett eget.
tip-show-a-tip = Hjälp ▸ Visa ett tips visar ett nytt tips när som helst.
tip-trash = { trash-title } ({ $keys }) behåller borttagna objekt tills du tömmer den.
tip-panels = { $keys } visar eller döljer panelerna på samma sida som panelen { binder }; Visa ▸ Paneler listar alla paneler med deras kortkommandon.
tip-import-read-only = När du importerar ett Scrivener- eller Manuskript-projekt läses det bara; originalet förblir som det var.
tip-move-tab-window = Högerklicka på en flik och välj Flytta till ett nytt fönster för att lägga den på en annan skärm.
tip-point-of-view = Använd { pov-add } i panelen { inspector } för att ange genom vems ögon en scen berättas.
tip-line-break = { $keys } börjar en ny rad i samma stycke, vilket passar dikter, sånger och brev.
tip-binder-move = I panelen { binder } flyttar { $up } och { $down } det markerade objektet utan musen.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Ett tips i statusfältet
