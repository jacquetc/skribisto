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
tips-announcement = Consiglio: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = Leggi questo consiglio per intero
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Mostramelo
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Consiglio successivo
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Nascondi questo consiglio

## Settings and the Help menu

settings-show-tips = Mostra un consiglio all'avvio
settings-show-tips-tip = Quando apri un progetto, un breve consiglio compare nella barra di stato e se ne va dopo un minuto. Aiuto ▸ Mostra un consiglio ne mostra uno in qualsiasi momento, anche con questa opzione disattivata.
menu-help-tip = Mostra un &consiglio
shortcut-name-help-tip = Mostra un consiglio

## The tips

tip-work-settings = Le impostazioni proprie di questo progetto sono in { settings-title }, nella sezione che porta il suo titolo.
tip-command-palette = Premi { $keys } e digita parte del nome di un comando per eseguirlo senza passare dai menu.
tip-autosave-off = Il salvataggio automatico resta disattivato finché non lo attivi in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Una nota diventa una voce della bibbia narrativa quando le dai un'etichetta con l'opzione { settings-tags-discoverable } attiva.
tip-go-to = Premi { $keys }, digita qualche lettera e premi Invio per raggiungere qualsiasi elemento.
tip-backup-folder = I backup vanno nella cartella di Skribisto; aggiungine una su un altro disco in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = Il { scratchpad-title } ({ $keys }) conserva note private per ogni elemento, mai esportate né conteggiate.
tip-convert-to = Fai clic destro su una scena e scegli Converti in per cambiarne il tipo senza perderne il testo.
tip-versions = Il pannello { versions-title } ({ $keys }) riporta un testo a uno stato precedente con { versions-restore-button }.
tip-fade = { $keys } attenua il testo intorno alla frase che stai scrivendo.
tip-add-as-note = Seleziona un nome nel testo, fai clic destro e scegli Aggiungi come nota… per archiviarlo nella tua bibbia narrativa.
tip-next-scene = Mentre scrivi, { $next } apre la scena successiva e { $previous } quella precedente.
tip-tips-off = Puoi disattivare i consigli come questo in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Progetto ▸ Esegui backup ora crea subito un backup del tuo progetto.
tip-open-beside = Fai clic destro su un elemento del pannello { binder } e scegli Apri a lato per leggerlo accanto al tuo testo.
tip-scene-break = Premi { $scene } per segnare uno stacco di scena, o { $major } per uno maggiore.
tip-tabs-kept = L'opzione { settings-tab-limit }, in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, stabilisce quante schede restano aperte.
tip-names-italics = Attiva { settings-tags-write-in-italics } per un'etichetta e i nomi delle sue voci diventano corsivi mentre li digiti.
tip-deleted-back = Una scena eliminata definitivamente può tornare: apri { timeline-title } ({ $keys }) e scegli { versions-recreate-button }.
tip-comment = Seleziona alcune parole e premi { $keys } per commentarle nel margine.
tip-picture-external = Fai clic destro su un'immagine e scegli Apri con un'altra applicazione: ciò che salvi lì torna nel tuo testo.
tip-unnumber = Per escludere un prologo dalla numerazione dei capitoli, fai clic destro su di esso e scegli Non numerare questo capitolo.
tip-text-replacements = Le { settings-page-text-replacements } espandono le abbreviazioni mentre scrivi; Backspace subito dopo annulla la sostituzione.
tip-keymap = Ogni scorciatoia si può cambiare in { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Fai clic destro nel testo e scegli { name-picker-menu-row } per prendere un nome dalla tua bibbia narrativa.
tip-distribute = Fai clic su { goal-distribute-action } su un libro o un capitolo per ripartire il suo obiettivo di parole tra gli elementi che contiene.
tip-typewriter = { settings-typewriter } tiene la riga a un'altezza fissa; { settings-typewriter-position }, in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, la sposta.
tip-pin-tab = Fissa una scheda con { $keys }: Chiudi le altre e Chiudi tutte la lasceranno aperta.
tip-bell = Un messaggio sparito troppo presto resta sotto la campanella della barra di stato.
tip-always-forward = { games-forward-name } disattiva Backspace, Canc, Taglia e Annulla mentre scrivi la bozza; avvialo da { games-title }.
tip-import-here = Fai clic destro su un elemento del pannello { binder } e scegli Importa qui… per portare dentro file Word, Markdown o di testo.
tip-suggest-names = Attiva { settings-suggest-names } in { settings-title }, poi premi Tab per completare un nome.
tip-search-settings = { settings-search } trova un'opzione dal suo nome e salta alla sua pagina.
tip-no-break-space = Premi { $keys } per uno spazio non separabile, che tiene due parole insieme sulla stessa riga.
tip-target = Dai a una scena o a un capitolo un { inspector-goal } nel pannello { inspector } e la barra di stato mostrerà i tuoi progressi.
tip-picture-drop = Trascina un file immagine sul testo, o incollalo, per inserirlo lì.
tip-new-window = Premi { $keys } per mostrare lo stesso progetto in una seconda finestra, con due capitoli fianco a fianco.
tip-export-comments = Le esportazioni per Word e LibreOffice includono i tuoi commenti, a meno che tu non disattivi { settings-styles-field-comments } nello stile di esportazione.
tip-other-names = Aggiungi soprannomi in { note-details-aliases } su una voce della bibbia narrativa e Skribisto li troverà anche nelle tue scene.
tip-highlight-caret = { settings-highlight-scope }, in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, ombreggia la frase o il paragrafo che stai scrivendo.
tip-multi-select = Seleziona più elementi nel pannello { binder }, poi fai clic destro per dar loro una dicitura, duplicarli o cestinarli insieme.
tip-replace = { $keys } apre la ricerca nel progetto con { search-replace-label } già pronto; { search-replace-all } si annulla in un solo passaggio.
tip-user-name = Compila { settings-field-user-name } nella pagina { settings-page-user } di { settings-title } perché i commenti che scrivi siano firmati.
tip-statuses = Rinomina, riordina o aggiungi le fasi di scrittura nelle impostazioni di questo progetto, alla pagina { settings-page-statuses }.
tip-footnote = Premi { $keys } per inserire una nota a piè di pagina nel punto del cursore.
tip-distraction-free-gear = In modalità senza distrazioni, l'ingranaggio in basso cambia carattere, dimensione del testo e tema senza uscire dalla modalità.
tip-french-spacing = Scrivi in francese? Attiva { settings-punctuation-spacing } in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Una scena può avere una sua lingua per il controllo ortografico: imposta { inspector-dict-language } nel pannello { inspector }.
tip-save-as-template = Scrivi una scheda personaggio una volta, poi scegli Salva come modello… nel menu Documento per riutilizzarla.
tip-parts-only = In { full-book }, scegli { stream-show-parts-only } o { stream-show-down-to-chapters } per leggere il libro come una scaletta.
tip-read-as-exported = Attiva { stream-read-as-exported } in { full-book } per vedere il libro come lo riceverà il tuo lettore.
tip-corkboard-drop = Nella bacheca, trascina una scheda su quella di un capitolo per spostarla dentro quel capitolo.
tip-book-stands = Progetto ▸ { status-completion-open } mostra quante scene sono finite.
tip-resource-drag = Trascina una risorsa dal pannello { resources-title } su un elemento del pannello { binder } per allegarla anche lì.
tip-text-scale = { settings-field-text-scale }, in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, ingrandisce tutto il testo dell'applicazione.
tip-theme-duplicate = Scegli un tema in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } e premi { settings-themes-duplicate } per crearne uno tuo.
tip-show-a-tip = Aiuto ▸ Mostra un consiglio mostra un altro consiglio in qualsiasi momento.
tip-trash = Gli elementi eliminati restano nel { trash-title } ({ $keys }) finché non lo svuoti.
tip-panels = { $keys } mostra o nasconde i pannelli dal lato del pannello { binder }; Visualizza ▸ Pannelli elenca ogni pannello con la sua scorciatoia.
tip-import-read-only = Importare un progetto di Scrivener o Manuskript si limita a leggerlo; l'originale resta com'era.
tip-move-tab-window = Fai clic destro su una scheda e scegli Sposta in una nuova finestra per portarla su un altro schermo.
tip-point-of-view = Usa { pov-add } nel pannello { inspector } per indicare attraverso quali occhi è raccontata una scena.
tip-line-break = { $keys } inizia una nuova riga nello stesso paragrafo, utile per poesie, canzoni e lettere.
tip-binder-move = Nel pannello { binder }, { $up } e { $down } spostano l'elemento selezionato senza mouse.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Un consiglio nella barra di stato
