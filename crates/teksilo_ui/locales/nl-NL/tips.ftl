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
tips-read = Deze tip volledig lezen
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Laat zien
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Volgende tip
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Deze tip verbergen

## Settings and the Help menu

settings-show-tips = Een tip tonen bij het opstarten
settings-show-tips-tip = Als een project opent, verschijnt er een korte tip in de statusbalk die na een minuut weer verdwijnt. Help ▸ Een tip tonen toont er altijd een, ook als dit uit staat.
menu-help-tip = Een &tip tonen
shortcut-name-help-tip = Een tip tonen

## The tips

tip-work-settings = De instellingen die alleen voor dit project gelden, staan in { settings-title }, in het onderdeel met de titel van het project.
tip-command-palette = Druk op { $keys } en typ een deel van de naam van een opdracht om die zonder de menu’s uit te voeren.
tip-autosave-off = Automatisch opslaan staat uit tot u het inschakelt in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Een notitie wordt een item in de verhaalbijbel als u er een tag aan geeft waarvoor { settings-tags-discoverable } is ingeschakeld.
tip-go-to = Druk op { $keys }, typ een paar letters en druk op Enter om naar een willekeurig item te springen.
tip-backup-folder = Reservekopieën gaan naar de eigen map van Skribisto; voeg er een op een andere schijf toe in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Het { scratchpad-title } ({ $keys }) bewaart privénotities bij elk item, die nooit worden geëxporteerd of geteld.
tip-convert-to = Klik met de rechtermuisknop op een scène en kies Omzetten naar om te veranderen wat het is zonder de tekst kwijt te raken.
tip-versions = Het paneel { versions-title } ({ $keys }) zet met { versions-restore-button } een oudere staat van een tekst terug.
tip-fade = { $keys } laat de tekst rond de zin die u schrijft vervagen.
tip-add-as-note = Selecteer een naam in uw tekst, klik met de rechtermuisknop en kies Toevoegen als notitie… om hem in uw verhaalbijbel op te nemen.
tip-next-scene = Terwijl u schrijft, opent { $next } de volgende scène en { $previous } de vorige.
tip-tips-off = Tips zoals deze kunt u uitschakelen in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Project ▸ Nu reservekopie maken maakt meteen een reservekopie van uw project.
tip-open-beside = Klik in de { binder } met de rechtermuisknop op een item en kies Openen aan de zijkant om het naast uw tekst te lezen.
tip-scene-break = Druk op { $scene } voor een scèneovergang, of op { $major } voor een grote.
tip-tabs-kept = De optie { settings-tab-limit } in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } bepaalt hoeveel tabbladen open blijven.
tip-names-italics = Schakel { settings-tags-write-in-italics } in voor een tag, en de namen van de items ervan worden cursief terwijl u ze typt.
tip-deleted-back = Een definitief verwijderde scène kan terugkomen: open { timeline-title } ({ $keys }) en kies { versions-recreate-button }.
tip-comment = Selecteer woorden en druk op { $keys } om er in de marge een opmerking bij te zetten.
tip-picture-external = Klik met de rechtermuisknop op een afbeelding en kies Openen in een andere app: wat u daar opslaat, komt terug in uw tekst.
tip-unnumber = Om een proloog buiten de hoofdstuknummering te houden, klikt u er met de rechtermuisknop op en kiest u Dit hoofdstuk niet nummeren.
tip-text-replacements = { settings-page-text-replacements } schrijft afkortingen uit terwijl u typt; Backspace direct daarna draait het terug.
tip-keymap = Elke sneltoets kunt u wijzigen in { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Klik met de rechtermuisknop in uw tekst en kies { name-picker-menu-row } om een naam uit uw verhaalbijbel te kiezen.
tip-distribute = Klik op { goal-distribute-action } bij een boek of hoofdstuk om het woordendoel te verdelen over de items erin.
tip-typewriter = { settings-typewriter } houdt uw regel op één hoogte; { settings-typewriter-position } in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } verplaatst hem.
tip-pin-tab = Maak een tabblad vast met { $keys }: Andere sluiten en Alle sluiten laten het dan open.
tip-bell = Een melding die te snel verdween, wordt bewaard onder de bel in de statusbalk.
tip-always-forward = Het spel { games-forward-name } schakelt Backspace, Delete, Knippen en Ongedaan maken uit terwijl u een eerste versie schrijft; start het via { games-title }.
tip-import-here = Klik in de { binder } met de rechtermuisknop op een item en kies Hier importeren… om Word-, Markdown- of tekstbestanden binnen te halen.
tip-suggest-names = Schakel in { settings-title } de optie { settings-suggest-names } in en druk dan op Tab om een naam af te maken.
tip-search-settings = Het veld { settings-search } vindt een optie op naam en springt naar de pagina ervan.
tip-no-break-space = Druk op { $keys } voor een vaste spatie, die twee woorden op één regel bij elkaar houdt.
tip-target = Stel voor een scène of hoofdstuk een woordendoel in bij { inspector-goal } in de { inspector }, en de statusbalk toont uw voortgang.
tip-picture-drop = Sleep een afbeeldingsbestand naar uw tekst, of plak er een, om het daar te plaatsen.
tip-new-window = Druk op { $keys } om hetzelfde project in een tweede venster te tonen, voor twee hoofdstukken naast elkaar.
tip-export-comments = Exports naar Word en LibreOffice bevatten uw opmerkingen, tenzij u { settings-styles-field-comments } uitschakelt in de exportstijl.
tip-other-names = Voeg bijnamen toe onder { note-details-aliases } bij een item in de verhaalbijbel, en Skribisto vindt ze ook in uw scènes.
tip-highlight-caret = De optie { settings-highlight-scope } in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } kleurt de zin of alinea die u schrijft.
tip-multi-select = Selecteer meerdere items in de { binder } en klik met de rechtermuisknop om ze samen een label te geven, te dupliceren of naar de prullenbak te verplaatsen.
tip-replace = { $keys } opent het zoeken in het project met het veld { search-replace-label } klaar; { search-replace-all } is één stap die u ongedaan kunt maken.
tip-user-name = Vul het veld { settings-field-user-name } in op de pagina { settings-page-user } in { settings-title }, zodat de opmerkingen die u schrijft ondertekend zijn.
tip-statuses = Hernoem, herschik of vul uw schrijffasen aan in de instellingen van dit project, op de pagina { settings-page-statuses }.
tip-footnote = Druk op { $keys } om een voetnoot bij de cursor te plaatsen.
tip-distraction-free-gear = In de afleidingsvrije modus verandert het tandwiel onderaan het lettertype, de tekstgrootte en het thema zonder dat u de modus verlaat.
tip-french-spacing = Schrijft u in het Frans? Schakel de optie { settings-punctuation-spacing } in via { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Een scène kan een eigen taal voor de spellingscontrole hebben: kies die bij { inspector-dict-language } in de { inspector }.
tip-save-as-template = Schrijf één keer een personagekaart en kies dan Opslaan als sjabloon… in het menu Document om die opnieuw te gebruiken.
tip-parts-only = Kies in de weergave { full-book } voor { stream-show-parts-only } of { stream-show-down-to-chapters } om uw boek als overzicht te lezen.
tip-read-as-exported = Schakel in de weergave { full-book } de optie { stream-read-as-exported } in om het boek te zien zoals uw lezer het krijgt.
tip-corkboard-drop = Sleep op het prikbord een kaart op een hoofdstukkaart om hem naar dat hoofdstuk te verplaatsen.
tip-book-stands = Project ▸ { status-completion-open } toont hoeveel scènes af zijn.
tip-resource-drag = Sleep een bron van het paneel { resources-title } naar een item in de { binder } om hem daar ook aan te hangen.
tip-text-scale = De optie { settings-field-text-scale } in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } maakt alle tekst van de app groter.
tip-theme-duplicate = Gebruik { settings-themes-duplicate } bij een thema in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } om er uw eigen te maken.
tip-show-a-tip = Help ▸ Een tip tonen toont op elk moment een andere tip.
tip-trash = Verwijderde items wachten in de { trash-title } ({ $keys }) tot u hem leegt.
tip-panels = { $keys } toont of verbergt de panelen aan de kant van de { binder }; Beeld ▸ Panelen toont elk paneel met zijn sneltoets.
tip-import-read-only = Een Scrivener- of Manuskript-project importeren leest het alleen; uw origineel blijft zoals het was.
tip-move-tab-window = Klik met de rechtermuisknop op een tabblad en kies Verplaatsen naar een nieuw venster om het op een ander scherm te zetten.
tip-point-of-view = Gebruik { pov-add } in de { inspector } om aan te geven door wiens ogen een scène wordt verteld.
tip-line-break = { $keys } begint een nieuwe regel binnen dezelfde alinea, handig voor gedichten, liedjes en brieven.
tip-binder-move = In de { binder } verplaatsen { $up } en { $down } het geselecteerde item zonder muis.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Een tip in de statusbalk
