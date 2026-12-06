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
tips-announcement = Tip: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Læs hele dette tip
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Vis mig det
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Næste tip
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Skjul dette tip

## Settings and the Help menu

settings-show-tips = Vis et tip ved start
settings-show-tips-tip = Et kort tip vises på statuslinjen, når et projekt åbnes, og forsvinder efter et minut. Hjælp ▸ Vis et tip viser et når som helst, også når dette er slået fra.
menu-help-tip = &Vis et tip
shortcut-name-help-tip = Vis et tip

## The tips

tip-work-settings = De indstillinger, der kun gælder dette projekt, finder du i { settings-title } i afsnittet med projektets titel.
tip-command-palette = Tryk på { $keys }, og skriv en del af en kommandos navn for at køre den uden menuerne.
tip-autosave-off = Automatisk gem er slået fra, indtil du slår det til i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = En note bliver et opslag i historiebiblen, når du giver den et mærke, hvor { settings-tags-discoverable } er slået til.
tip-go-to = Tryk på { $keys }, skriv et par bogstaver, og tryk på Enter for at springe til et hvilket som helst element.
tip-backup-folder = Sikkerhedskopier gemmes i Skribistos egen mappe; tilføj en på en anden disk i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Panelet { scratchpad-title } ({ $keys }) gemmer private noter til hvert element, som aldrig eksporteres eller tælles med.
tip-convert-to = Højreklik på en scene, og vælg Konvertér til for at ændre, hvad den er, uden at miste dens tekst.
tip-versions = Panelet { versions-title } ({ $keys }) henter en ældre udgave af en tekst tilbage med { versions-restore-button }.
tip-fade = { $keys } toner teksten ned omkring den sætning, du skriver.
tip-add-as-note = Markér et navn i din tekst, højreklik, og vælg Tilføj som note… for at gemme det i din historiebibel.
tip-next-scene = Mens du skriver, åbner { $next } den næste scene og { $previous } den forrige.
tip-tips-off = Tips som dette kan slås fra i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projekt ▸ Sikkerhedskopiér nu tager straks en sikkerhedskopi af dit projekt.
tip-open-beside = Højreklik på et element i panelet { binder }, og vælg Åbn ved siden af for at læse det ved siden af din tekst.
tip-scene-break = Tryk på { $scene } for at markere et sceneskift eller på { $major } for et stort.
tip-tabs-kept = Indstillingen { settings-tab-limit } i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } bestemmer, hvor mange faner der forbliver åbne.
tip-names-italics = Slå { settings-tags-write-in-italics } til for et mærke, så bliver navnene på dets opslag kursive, mens du skriver dem.
tip-deleted-back = En scene, der er slettet for altid, kan komme tilbage: åbn { timeline-title } ({ $keys }), og vælg { versions-recreate-button }.
tip-comment = Markér nogle ord, og tryk på { $keys } for at skrive en kommentar i margenen.
tip-picture-external = Højreklik på et billede, og vælg Åbn i en anden app: det, du gemmer der, kommer tilbage i din tekst.
tip-unnumber = Vil du holde en prolog uden for kapitelnummereringen, så højreklik på den, og vælg Nummerér ikke dette kapitel.
tip-text-replacements = { settings-page-text-replacements } udfolder forkortelser, mens du skriver; Backspace lige efter fortryder det.
tip-keymap = Alle genveje kan ændres i { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Højreklik i din tekst, og vælg { name-picker-menu-row } for at vælge et navn fra din historiebibel.
tip-distribute = Klik på { goal-distribute-action } ved en bog eller et kapitel for at fordele dens ordmål på elementerne i den.
tip-typewriter = { settings-typewriter } holder din linje i samme højde; { settings-typewriter-position } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } flytter den.
tip-pin-tab = Fastgør en fane med { $keys }: så lader Luk andre og Luk alle den være åben.
tip-bell = En meddelelse, der forsvandt for hurtigt, gemmes under klokken på statuslinjen.
tip-always-forward = Legen { games-forward-name } slår Backspace, Delete, Klip og Fortryd fra, mens du skriver udkast; start den fra { games-title }.
tip-import-here = Højreklik på et element i panelet { binder }, og vælg Importér her… for at hente Word-, Markdown- eller tekstfiler ind.
tip-suggest-names = Slå { settings-suggest-names } til i { settings-title }, og tryk så på Tab for at gøre et navn færdigt.
tip-search-settings = Feltet { settings-search } finder en indstilling ud fra dens navn og springer til dens side.
tip-no-break-space = Tryk på { $keys } for et hårdt mellemrum, som holder to ord sammen på samme linje.
tip-target = Giv en scene eller et kapitel et ordmål under { inspector-goal } i panelet { inspector }, så viser statuslinjen, hvor langt du er nået.
tip-picture-drop = Slip en billedfil på din tekst, eller indsæt en, for at sætte den ind dér.
tip-new-window = Tryk på { $keys } for at vise det samme projekt i et ekstra vindue, så du kan have to kapitler side om side.
tip-export-comments = Eksport til Word og LibreOffice tager dine kommentarer med, medmindre du slår { settings-styles-field-comments } fra i eksporttypografien.
tip-other-names = Tilføj kælenavne under { note-details-aliases } på et opslag i historiebiblen, så finder Skribisto dem også i dine scener.
tip-highlight-caret = Indstillingen { settings-highlight-scope } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } fremhæver den sætning eller det afsnit, du skriver.
tip-multi-select = Markér flere elementer i panelet { binder }, og højreklik for at give dem en etiket, duplikere dem eller lægge dem i papirkurven på én gang.
tip-replace = { $keys } åbner søgningen i projektet med feltet { search-replace-label } klar; { search-replace-all } kan fortrydes i ét trin.
tip-user-name = Udfyld feltet { settings-field-user-name } på siden { settings-page-user } i { settings-title }, så de kommentarer, du skriver, bliver signeret.
tip-statuses = Omdøb, omordn eller tilføj dine skrivefaser i projektets indstillinger, på siden { settings-page-statuses }.
tip-footnote = Tryk på { $keys } for at indsætte en fodnote ved markøren.
tip-distraction-free-gear = I distraktionsfri tilstand ændrer tandhjulet forneden skrifttype, tekststørrelse og tema, uden at du forlader tilstanden.
tip-french-spacing = Skriver du på fransk? Slå { settings-punctuation-spacing } til i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = En scene kan have sit eget sprog til stavekontrol: vælg det under { inspector-dict-language } i panelet { inspector }.
tip-save-as-template = Skriv et personark én gang, og vælg så Gem som skabelon… i menuen Dokument for at genbruge det.
tip-parts-only = Vælg { stream-show-parts-only } eller { stream-show-down-to-chapters } i visningen { full-book } for at læse din bog som en disposition.
tip-read-as-exported = Slå { stream-read-as-exported } til i visningen { full-book } for at se bogen, som din læser får den.
tip-corkboard-drop = Slip et kort på et kapitelkort på opslagstavlen for at flytte det ind i det kapitel.
tip-book-stands = Projekt ▸ { status-completion-open } viser, hvor mange scener der er færdige.
tip-resource-drag = Træk en ressource fra panelet { resources-title } hen på et element i panelet { binder } for også at knytte den dertil.
tip-text-scale = Indstillingen { settings-field-text-scale } i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } gør al programmets tekst større.
tip-theme-duplicate = Brug { settings-themes-duplicate } på et tema i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } for at lave dit eget.
tip-show-a-tip = Hjælp ▸ Vis et tip viser et nyt tip når som helst.
tip-trash = Slettede elementer venter i panelet { trash-title } ({ $keys }), indtil du tømmer det.
tip-panels = { $keys } viser eller skjuler panelerne på samme side som panelet { binder }; Vis ▸ Paneler viser alle paneler med deres genvej.
tip-import-read-only = Når du importerer et Scrivener- eller Manuskript-projekt, læses det kun; originalen forbliver, som den var.
tip-move-tab-window = Højreklik på en fane, og vælg Flyt til et nyt vindue for at lægge den på en anden skærm.
tip-point-of-view = Brug { pov-add } i panelet { inspector } til at angive, gennem hvis øjne en scene fortælles.
tip-line-break = { $keys } begynder en ny linje i samme afsnit, hvilket passer til digte, sange og breve.
tip-binder-move = I panelet { binder } flytter { $up } og { $down } det markerede element uden mus.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Et tip på statuslinjen
