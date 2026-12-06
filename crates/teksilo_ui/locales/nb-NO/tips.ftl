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
tips-read = Les hele dette tipset
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Vis meg
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Neste tips
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Skjul dette tipset

## Settings and the Help menu

settings-show-tips = Vis et tips ved oppstart
settings-show-tips-tip = Et kort tips vises i statuslinjen når et prosjekt åpnes, og forsvinner etter et minutt. Hjelp ▸ Vis et tips viser et når som helst, også når dette er slått av.
menu-help-tip = &Vis et tips
shortcut-name-help-tip = Vis et tips

## The tips

tip-work-settings = Innstillingene som bare gjelder dette prosjektet, finner du i { settings-title }, i delen som har prosjektets tittel.
tip-command-palette = Trykk { $keys } og skriv en del av navnet på en kommando for å kjøre den uten menyene.
tip-autosave-off = Autolagring er av til du slår den på i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Et notat blir en oppføring i historiebibelen når du gir det et stikkord der { settings-tags-discoverable } er slått på.
tip-go-to = Trykk { $keys }, skriv noen bokstaver og trykk Enter for å hoppe til et hvilket som helst element.
tip-backup-folder = Sikkerhetskopier lagres i Skribistos egen mappe; legg til en på en annen disk i { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Panelet { scratchpad-title } ({ $keys }) tar vare på private notater for hvert element, som aldri eksporteres eller telles.
tip-convert-to = Høyreklikk på en scene og velg Konverter til for å endre hva den er, uten å miste teksten.
tip-versions = Panelet { versions-title } ({ $keys }) henter tilbake en eldre utgave av en tekst med { versions-restore-button }.
tip-fade = { $keys } toner ned teksten rundt setningen du skriver.
tip-add-as-note = Merk et navn i teksten, høyreklikk og velg Legg til som notat… for å legge det inn i historiebibelen din.
tip-next-scene = Mens du skriver, åpner { $next } neste scene og { $previous } den forrige.
tip-tips-off = Tips som dette kan slås av i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Prosjekt ▸ Sikkerhetskopier nå tar en sikkerhetskopi av prosjektet ditt med en gang.
tip-open-beside = Høyreklikk på et element i panelet { binder } og velg Åpne ved siden av for å lese det ved siden av teksten din.
tip-scene-break = Trykk { $scene } for å markere et sceneskift, eller { $major } for et større.
tip-tabs-kept = Innstillingen { settings-tab-limit } i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } bestemmer hvor mange faner som blir stående åpne.
tip-names-italics = Slå på { settings-tags-write-in-italics } for et stikkord, så blir navnene i oppføringene dets kursive mens du skriver dem.
tip-deleted-back = En scene som er slettet for godt, kan komme tilbake: åpne { timeline-title } ({ $keys }) og velg { versions-recreate-button }.
tip-comment = Merk noen ord og trykk { $keys } for å skrive en kommentar i margen.
tip-picture-external = Høyreklikk på et bilde og velg Åpne i et annet program: det du lagrer der, kommer tilbake i teksten din.
tip-unnumber = Vil du holde en prolog utenfor kapittelnummereringen, høyreklikker du på den og velger Ikke nummerer dette kapittelet.
tip-text-replacements = { settings-page-text-replacements } utvider forkortelser mens du skriver; Backspace rett etterpå angrer det.
tip-keymap = Alle hurtigtaster kan endres i { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Høyreklikk i teksten og velg { name-picker-menu-row } for å velge et navn fra historiebibelen din.
tip-distribute = Klikk { goal-distribute-action } på en bok eller et kapittel for å fordele ordmålet på elementene i den.
tip-typewriter = { settings-typewriter } holder linjen din i samme høyde; { settings-typewriter-position } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } flytter den.
tip-pin-tab = Fest en fane med { $keys }: da lar Lukk andre og Lukk alle den stå åpen.
tip-bell = Et varsel som forsvant for fort, blir tatt vare på under bjellen i statuslinjen.
tip-always-forward = Leken { games-forward-name } slår av Backspace, Delete, Klipp ut og Angre mens du skriver utkast; start den fra { games-title }.
tip-import-here = Høyreklikk på et element i panelet { binder } og velg Importer hit… for å hente inn Word-, Markdown- eller tekstfiler.
tip-suggest-names = Slå på { settings-suggest-names } i { settings-title }, og trykk så Tab for å fullføre et navn.
tip-search-settings = Feltet { settings-search } finner en innstilling ut fra navnet og hopper til siden den står på.
tip-no-break-space = Trykk { $keys } for et hardt mellomrom, som holder to ord sammen på samme linje.
tip-target = Gi en scene eller et kapittel et ordmål under { inspector-goal } i panelet { inspector }, så viser statuslinjen hvor langt du har kommet.
tip-picture-drop = Slipp en bildefil på teksten, eller lim inn en, for å sette den inn der.
tip-new-window = Trykk { $keys } for å vise det samme prosjektet i et ekstra vindu, med to kapitler side om side.
tip-export-comments = Eksport til Word og LibreOffice tar med kommentarene dine, med mindre du slår av { settings-styles-field-comments } i eksportstilen.
tip-other-names = Legg til kallenavn under { note-details-aliases } på en oppføring i historiebibelen, så finner Skribisto dem i scenene dine også.
tip-highlight-caret = Innstillingen { settings-highlight-scope } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } fremhever setningen eller avsnittet du skriver.
tip-multi-select = Merk flere elementer i panelet { binder }, og høyreklikk for å gi dem etikett, duplisere dem eller legge dem i papirkurven samtidig.
tip-replace = { $keys } åpner søket i prosjektet med feltet { search-replace-label } klart; { search-replace-all } kan angres i ett steg.
tip-user-name = Fyll ut feltet { settings-field-user-name } på siden { settings-page-user } i { settings-title }, så blir kommentarene du skriver, signert.
tip-statuses = Gi nytt navn til, endre rekkefølgen på eller legg til skrivetrinnene dine i innstillingene for dette prosjektet, på siden { settings-page-statuses }.
tip-footnote = Trykk { $keys } for å sette inn en fotnote ved markøren.
tip-distraction-free-gear = I distraksjonsfri modus endrer tannhjulet nederst skrift, tekststørrelse og tema uten at du forlater modusen.
tip-french-spacing = Skriver du på fransk? Slå på { settings-punctuation-spacing } i { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = En scene kan ha sitt eget språk for stavekontroll: velg det under { inspector-dict-language } i panelet { inspector }.
tip-save-as-template = Skriv et personark én gang, og velg så Lagre som mal… i menyen Dokument for å bruke det igjen.
tip-parts-only = Velg { stream-show-parts-only } eller { stream-show-down-to-chapters } i visningen { full-book } for å lese boken din som en disposisjon.
tip-read-as-exported = Slå på { stream-read-as-exported } i visningen { full-book } for å se boken slik leseren din får den.
tip-corkboard-drop = Slipp et kort på et kapittelkort på oppslagstavlen for å flytte det inn i det kapittelet.
tip-book-stands = Prosjekt ▸ { status-completion-open } viser hvor mange scener som er ferdige.
tip-resource-drag = Dra en ressurs fra panelet { resources-title } til et element i panelet { binder } for å knytte den dit også.
tip-text-scale = Innstillingen { settings-field-text-scale } i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } gjør all tekst i programmet større.
tip-theme-duplicate = Bruk { settings-themes-duplicate } på et tema i { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } for å lage ditt eget.
tip-show-a-tip = Hjelp ▸ Vis et tips viser et nytt tips når som helst.
tip-trash = Slettede elementer venter i panelet { trash-title } ({ $keys }) til du tømmer det.
tip-panels = { $keys } viser eller skjuler panelene på samme side som panelet { binder }; Vis ▸ Paneler viser alle paneler med hurtigtasten sin.
tip-import-read-only = Når du importerer et Scrivener- eller Manuskript-prosjekt, blir det bare lest; originalen forblir som den var.
tip-move-tab-window = Høyreklikk på en fane og velg Flytt til et nytt vindu for å legge den på en annen skjerm.
tip-point-of-view = Bruk { pov-add } i panelet { inspector } for å angi gjennom hvems øyne en scene fortelles.
tip-line-break = { $keys } begynner en ny linje i samme avsnitt, noe som passer for dikt, sanger og brev.
tip-binder-move = I panelet { binder } flytter { $up } og { $down } det valgte elementet uten mus.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Et tips i statuslinjen
