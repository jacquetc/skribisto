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
tips-announcement = Vinkki: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Lue koko vinkki
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Näytä
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Seuraava vinkki
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Piilota tämä vinkki

## Settings and the Help menu

settings-show-tips = Näytä vinkki käynnistettäessä
settings-show-tips-tip = Tilarivillä näkyy lyhyt vinkki, kun projekti avataan, ja se poistuu minuutin kuluttua. Ohje ▸ Näytä vinkki näyttää vinkin milloin tahansa, vaikka tämä olisi pois päältä.
menu-help-tip = &Näytä vinkki
shortcut-name-help-tip = Näytä vinkki

## The tips

tip-work-settings = Vain tätä projektia koskevat asetukset ovat kohdassa { settings-title }, projektin nimeä kantavassa osiossa.
tip-command-palette = Paina { $keys } ja kirjoita osa komennon nimestä, niin voit suorittaa sen ilman valikoita.
tip-autosave-off = Automaattinen tallennus on pois päältä, kunnes otat sen käyttöön kohdassa { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Muistiinpanosta tulee tietopankin merkintä, kun annat sille tunnisteen, jossa asetus { settings-tags-discoverable } on käytössä.
tip-go-to = Paina { $keys }, kirjoita muutama kirjain ja paina Enter, niin pääset mihin tahansa kohteeseen.
tip-backup-folder = Varmuuskopiot tallentuvat Skribiston omaan kansioon; lisää toinen toiselle levylle kohdassa { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = { scratchpad-title } ({ $keys }) säilyttää yksityiset muistiinpanosi jokaisesta kohteesta, eikä niitä koskaan viedä eikä lasketa.
tip-convert-to = Napsauta kohtausta hiiren oikealla painikkeella ja valitse Muunna tyypiksi, niin voit vaihtaa sen lajia menettämättä tekstiä.
tip-versions = { versions-title }-paneeli ({ $keys }) palauttaa tekstin aiemman tilan painikkeella { versions-restore-button }.
tip-fade = { $keys } himmentää tekstin kirjoittamasi virkkeen ympäriltä.
tip-add-as-note = Valitse nimi tekstistäsi, napsauta hiiren oikealla painikkeella ja valitse Lisää muistiinpanona…, niin se tallentuu tarinan tietopankkiin.
tip-next-scene = Kirjoittaessasi { $next } avaa seuraavan kohtauksen ja { $previous } edellisen.
tip-tips-off = Tällaiset vinkit voi poistaa käytöstä kohdassa { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projekti ▸ Varmuuskopioi nyt tekee projektistasi varmuuskopion heti.
tip-open-beside = Napsauta kohdetta { binder }-paneelissa hiiren oikealla painikkeella ja valitse Avaa sivulle, niin voit lukea sitä tekstisi vieressä.
tip-scene-break = Paina { $scene }, niin merkitset kohtauskatkon, tai { $major }, niin merkitset suuren kohtauskatkon.
tip-tabs-kept = Asetus { settings-tab-limit } kohdassa { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } määrää, montako välilehteä pysyy auki.
tip-names-italics = Ota tunnisteelle käyttöön asetus { settings-tags-write-in-italics }, niin sen merkintöjen nimet muuttuvat kursiiviksi kirjoittaessasi.
tip-deleted-back = Lopullisesti poistettu kohtaus voi palata: avaa { timeline-title } -näkymä ({ $keys }) ja valitse { versions-recreate-button }.
tip-comment = Valitse sanoja ja paina { $keys }, niin voit kommentoida marginaaliin.
tip-picture-external = Napsauta kuvaa hiiren oikealla painikkeella ja valitse Avaa toisessa sovelluksessa: siellä tallentamasi palaa tekstiisi.
tip-unnumber = Jos haluat jättää prologin lukujen numeroinnin ulkopuolelle, napsauta sitä hiiren oikealla painikkeella ja valitse Älä numeroi tätä lukua.
tip-text-replacements = { settings-page-text-replacements } laajentavat lyhenteet kirjoittaessasi; askelpalautin heti perään kumoaa laajennuksen.
tip-keymap = Jokaisen pikanäppäimen voi vaihtaa kohdassa { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Napsauta tekstiäsi hiiren oikealla painikkeella ja valitse { name-picker-menu-row }, niin voit poimia nimen tarinan tietopankista.
tip-distribute = Napsauta kirjan tai luvun painiketta { goal-distribute-action }, niin sen tavoite jaetaan sen sisältämien kohteiden kesken.
tip-typewriter = { settings-typewriter } pitää rivisi samalla korkeudella; asetus { settings-typewriter-position } kohdassa { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } siirtää sitä.
tip-pin-tab = Kiinnitä välilehti painamalla { $keys }: Sulje muut ja Sulje kaikki jättävät sen silloin auki.
tip-bell = Liian nopeasti kadonnut viesti säilyy tilarivin kellon alla.
tip-always-forward = { games-forward-name } poistaa käytöstä askelpalauttimen, Delete-näppäimen, leikkaamisen ja kumoamisen luonnostelun ajaksi; aloita se kohdasta { games-title }.
tip-import-here = Napsauta kohdetta { binder }-paneelissa hiiren oikealla painikkeella ja valitse Tuo tähän…, niin voit tuoda Word-, Markdown- tai tekstitiedostoja.
tip-suggest-names = Ota käyttöön asetus { settings-suggest-names } kohdassa { settings-title } ja täydennä sitten nimi painamalla Tab.
tip-search-settings = { settings-search } -kenttä löytää asetuksen sen nimellä ja siirtyy sen sivulle.
tip-no-break-space = Paina { $keys }, niin saat sitovan välilyönnin, joka pitää kaksi sanaa samalla rivillä.
tip-target = Anna kohtaukselle tai luvulle { inspector-goal } { inspector }-paneelissa, niin tilarivi näyttää edistymisesi.
tip-picture-drop = Pudota kuvatiedosto tekstiisi tai liitä kuva, niin se tulee siihen kohtaan.
tip-new-window = Paina { $keys }, niin sama projekti näkyy toisessa ikkunassa ja voit pitää kahta lukua rinnakkain.
tip-export-comments = Word- ja LibreOffice-viennit sisältävät kommenttisi, ellet poista vientityylistä käytöstä asetusta { settings-styles-field-comments }.
tip-other-names = Lisää lempinimiä tietopankin merkinnän kohtaan { note-details-aliases }, niin Skribisto löytää nekin kohtauksistasi.
tip-highlight-caret = { settings-highlight-scope } kohdassa { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } varjostaa virkkeen tai kappaleen, jota kirjoitat.
tip-multi-select = Valitse useita kohteita { binder }-paneelissa ja napsauta hiiren oikealla painikkeella, niin voit antaa niille nimiön, monistaa ne tai siirtää ne roskakoriin kerralla.
tip-replace = { $keys } avaa projektihaun, jossa kenttä { search-replace-label } on valmiina; { search-replace-all } on yksi kumottava vaihe.
tip-user-name = Täytä kenttä { settings-field-user-name } sivulla { settings-page-user } kohdassa { settings-title }, niin kirjoittamasi kommentit allekirjoitetaan.
tip-statuses = Nimeä uudelleen, järjestä tai lisää kirjoitusvaiheitasi tämän projektin asetuksissa, sivulla { settings-page-statuses }.
tip-footnote = Paina { $keys }, niin kohdistimen kohdalle tulee alaviite.
tip-distraction-free-gear = Häiriöttömässä tilassa alareunan ratas vaihtaa fontin, tekstikoon ja teeman poistumatta tilasta.
tip-french-spacing = Kirjoitatko ranskaksi? Ota käyttöön asetus { settings-punctuation-spacing } kohdassa { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Kohtauksella voi olla oma oikolukukielensä: aseta { inspector-dict-language } { inspector }-paneelissa.
tip-save-as-template = Kirjoita henkilökortti kerran ja valitse sitten Asiakirja-valikosta Tallenna mallina…, niin voit käyttää sitä uudelleen.
tip-parts-only = Valitse { full-book } -näkymässä { stream-show-parts-only } tai { stream-show-down-to-chapters }, niin voit lukea kirjasi jäsennyksenä.
tip-read-as-exported = Ota käyttöön { stream-read-as-exported } { full-book } -näkymässä, niin näet kirjan sellaisena kuin lukijasi saa sen.
tip-corkboard-drop = Pudota korkkitaululla kortti luvun kortin päälle, niin se siirtyy sen luvun sisään.
tip-book-stands = Projekti ▸ { status-completion-open } näyttää, montako kohtausta on valmiina.
tip-resource-drag = Vedä resurssi { resources-title }-paneelista { binder }-paneelin kohteeseen, niin se liitetään siihenkin.
tip-text-scale = { settings-field-text-scale } kohdassa { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } suurentaa sovelluksen kaiken tekstin.
tip-theme-duplicate = { settings-themes-duplicate } teema kohdassa { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }, niin saat oman.
tip-show-a-tip = Ohje ▸ Näytä vinkki näyttää uuden vinkin milloin tahansa.
tip-trash = { trash-title } ({ $keys }) säilyttää poistetut kohteet, kunnes tyhjennät sen.
tip-panels = { $keys } näyttää tai piilottaa { binder }-paneelin puolella olevat paneelit; Näytä ▸ Paneelit luettelee kaikki paneelit pikanäppäimineen.
tip-import-read-only = Scrivener- tai Manuskript-projektin tuonti vain lukee sitä; alkuperäinen pysyy ennallaan.
tip-move-tab-window = Napsauta välilehteä hiiren oikealla painikkeella ja valitse Siirrä uuteen ikkunaan, niin voit viedä sen toiselle näytölle.
tip-point-of-view = Kerro { inspector }-paneelin painikkeella { pov-add }, kenen silmin kohtaus on kerrottu.
tip-line-break = { $keys } aloittaa uuden rivin saman kappaleen sisällä, mikä sopii runoihin, lauluihin ja kirjeisiin.
tip-binder-move = { binder }-paneelissa { $up } ja { $down } siirtävät valittua kohdetta ilman hiirtä.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Vinkki tilarivillä
