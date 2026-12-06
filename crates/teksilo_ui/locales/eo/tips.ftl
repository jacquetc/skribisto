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
tips-announcement = Konsilo: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Legi la tutan konsilon
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Montru al mi
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Sekva konsilo
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Kaŝi ĉi tiun konsilon

## Settings and the Help menu

settings-show-tips = Montri konsilon ĉe lanĉo
settings-show-tips-tip = Mallonga konsilo aperas en la statobreto kiam projekto malfermiĝas, kaj malaperas post unu minuto. Helpo ▸ Montri konsilon montras unu iam ajn, eĉ kiam ĉi tio estas malŝaltita.
menu-help-tip = &Montri konsilon
shortcut-name-help-tip = Montri konsilon

## The tips

tip-work-settings = La agordoj propraj al ĉi tiu verko troviĝas en { settings-title }, en la sekcio kun ĝia titolo.
tip-command-palette = Premu { $keys } kaj tajpu parton de komandnomo por plenumi ĝin sen la menuoj.
tip-autosave-off = Aŭtomata konservado estas malŝaltita ĝis vi ŝaltos ĝin en { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Noto iĝas ero de la rakonta gvidilo kiam vi donas al ĝi etikedon kun la agordo { settings-tags-discoverable } ŝaltita.
tip-go-to = Premu { $keys }, tajpu kelkajn literojn kaj premu Enter por salti al iu ajn ero.
tip-backup-folder = Sekurkopioj iras en la propran dosierujon de Skribisto; aldonu alian sur alia disko en { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = La { scratchpad-title } ({ $keys }) tenas privatajn notojn por ĉiu ero, neniam eksportatajn nek kalkulatajn.
tip-convert-to = Dekstre alklaku scenon kaj elektu Konverti al por ŝanĝi ĝian specon sen perdi ĝian tekston.
tip-versions = La panelo { versions-title } ({ $keys }) restarigas pli malnovan staton de teksto per la butono { versions-restore-button }.
tip-fade = { $keys } malheligas la tekston ĉirkaŭ la frazo, kiun vi verkas.
tip-add-as-note = Elektu nomon en via teksto, dekstre alklaku kaj elektu Aldoni kiel noton… por registri ĝin en via rakonta gvidilo.
tip-next-scene = Dum vi verkas, { $next } malfermas la sekvan scenon kaj { $previous } la antaŭan.
tip-tips-off = Konsilojn kiel ĉi tiu vi povas malŝalti en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Verko ▸ Sekurkopii nun tuj faras sekurkopion de via projekto.
tip-open-beside = Dekstre alklaku eron en la { binder } kaj elektu Malfermi apude por legi ĝin apud via teksto.
tip-scene-break = Premu { $scene } por marki scenan disigilon, aŭ { $major } por grava.
tip-tabs-kept = La agordo { settings-tab-limit }, en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, difinas kiom da langetoj restas malfermitaj.
tip-names-italics = Ŝaltu la agordon { settings-tags-write-in-italics } por etikedo, kaj la nomoj de ĝiaj eroj iĝas kursivaj dum vi tajpas ilin.
tip-deleted-back = Definitive forigita sceno povas reveni: malfermu { timeline-title } ({ $keys }) kaj elektu { versions-recreate-button }.
tip-comment = Elektu vortojn kaj premu { $keys } por komenti en la marĝeno.
tip-picture-external = Dekstre alklaku bildon kaj elektu Malfermi en alia aplikaĵo: kion vi konservas tie, revenas en vian tekston.
tip-unnumber = Por ekskludi prologon el la ĉapitra numerado, dekstre alklaku ĝin kaj elektu Ne numeri ĉi tiun ĉapitron.
tip-text-replacements = { settings-page-text-replacements } etendas mallongigojn dum vi tajpas; Backspace tuj poste malfaras tion.
tip-keymap = Ĉiun klavkombinon vi povas ŝanĝi en { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Dekstre alklaku en via teksto kaj elektu { name-picker-menu-row } por elekti nomon el via rakonta gvidilo.
tip-distribute = Alklaku { goal-distribute-action } ĉe libro aŭ ĉapitro por dividi ĝian vortcelon inter la eroj en ĝi.
tip-typewriter = { settings-typewriter } tenas vian linion je unu alteco; { settings-typewriter-position }, en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, movas ĝin.
tip-pin-tab = Fiksu langeton per { $keys }: Fermi aliajn kaj Fermi ĉiujn tiam lasas ĝin malfermita.
tip-bell = Mesaĝo, kiu malaperis tro frue, restas sub la sonorilo en la statobreto.
tip-always-forward = { games-forward-name } malŝaltas Backspace, Delete, Eltondi kaj Malfari dum vi verkas la malneton; lanĉu ĝin el { games-title }.
tip-import-here = Dekstre alklaku eron en la { binder } kaj elektu Importi ĉi tien… por enporti dosierojn de Word, Markdown aŭ tekston.
tip-suggest-names = Ŝaltu la agordon { settings-suggest-names } en { settings-title }, poste premu Tab por kompletigi nomon.
tip-search-settings = { settings-search } trovas agordon laŭ ĝia nomo kaj saltas al ĝia paĝo.
tip-no-break-space = Premu { $keys } por nerompebla spaco, kiu tenas du vortojn kune sur unu linio.
tip-target = Plenigu la kampon { inspector-goal } de sceno aŭ ĉapitro en la { inspector }, kaj la statobreto montras vian progreson.
tip-picture-drop = Faligu bildan dosieron sur vian tekston, aŭ algluu ĝin, por meti ĝin tie.
tip-new-window = Premu { $keys } por montri la saman projekton en dua fenestro, por du ĉapitroj unu apud la alia.
tip-export-comments = Eksportoj al Word kaj LibreOffice inkluzivas viajn komentojn, krom se vi malŝaltas la agordon { settings-styles-field-comments } en la eksporta stilo.
tip-other-names = Aldonu kromnomojn sub { note-details-aliases } en ero de la rakonta gvidilo, kaj Skribisto trovos ilin ankaŭ en viaj scenoj.
tip-highlight-caret = { settings-highlight-scope }, en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, kolorigas la frazon aŭ alineon, kiun vi verkas.
tip-multi-select = Elektu plurajn erojn en la { binder }, poste dekstre alklaku por samtempe doni al ili surskribon, duplikati ilin aŭ movi ilin en la rubujon.
tip-replace = { $keys } malfermas la projektan serĉon kun la kampo { search-replace-label } preta; { search-replace-all } estas unu malfarebla paŝo.
tip-user-name = Plenigu la kampon { settings-field-user-name } sub { settings-page-user } en { settings-title }, por ke viaj komentoj estu subskribitaj.
tip-statuses = Alinomu, reordigu aŭ aldonu viajn verkajn stadiojn en la agordoj de ĉi tiu verko, en la paĝo { settings-page-statuses }.
tip-footnote = Premu { $keys } por meti piednoton ĉe la kursoro.
tip-distraction-free-gear = En sendistra reĝimo, la dentrado malsupre ŝanĝas la tiparon, tekstgrandon kaj etoson sen eliri el la reĝimo.
tip-french-spacing = Ĉu vi verkas france? Ŝaltu la agordon { settings-punctuation-spacing } en { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Sceno povas havi propran literumkontrolan lingvon: agordu la kampon { inspector-dict-language } en la { inspector }.
tip-save-as-template = Verku rolulfiŝon unufoje, poste elektu Konservi kiel ŝablonon… en la menuo Dokumento por reuzi ĝin.
tip-parts-only = En la vido { full-book }, elektu { stream-show-parts-only } aŭ { stream-show-down-to-chapters } por legi vian libron kiel skizon.
tip-read-as-exported = Ŝaltu { stream-read-as-exported } en la vido { full-book } por vidi la libron kiel via leganto ricevos ĝin.
tip-corkboard-drop = Sur la kartotabulo, faligu karton sur ĉapitran karton por movi ĝin en tiun ĉapitron.
tip-book-stands = Verko ▸ { status-completion-open } montras kiom da scenoj estas finitaj.
tip-resource-drag = Ŝovu rimedon el la panelo { resources-title } sur eron en la { binder } por ankaŭ tie kunligi ĝin.
tip-text-scale = { settings-field-text-scale }, en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, pligrandigas la tutan tekston de la aplikaĵo.
tip-theme-duplicate = Uzu { settings-themes-duplicate } ĉe etoso en { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } por fari vian propran.
tip-show-a-tip = Helpo ▸ Montri konsilon montras alian konsilon iam ajn.
tip-trash = Forigitaj eroj atendas en la { trash-title } ({ $keys }) ĝis vi malplenigos ĝin.
tip-panels = { $keys } montras aŭ kaŝas la panelojn ĉe la flanko de la { binder }; Vido ▸ Paneloj listigas ĉiun panelon kun ĝia klavkombino.
tip-import-read-only = Importi projekton de Scrivener aŭ Manuskript nur legas ĝin; via originalo restas kia ĝi estis.
tip-move-tab-window = Dekstre alklaku langeton kaj elektu Movi en novan fenestron por meti ĝin sur alian ekranon.
tip-point-of-view = Uzu { pov-add } en la { inspector } por diri, tra kies okuloj sceno estas rakontata.
tip-line-break = { $keys } komencas novan linion en la sama alineo, kio taŭgas por poemoj, kantoj kaj leteroj.
tip-binder-move = En la { binder }, { $up } kaj { $down } movas la elektitan eron sen la muso.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Konsilo en la statobreto
