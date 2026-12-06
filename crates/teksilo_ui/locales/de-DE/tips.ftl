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
tips-read = Diesen Tipp vollständig lesen
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Anzeigen
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Nächster Tipp
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Diesen Tipp ausblenden

## Settings and the Help menu

settings-show-tips = Beim Start einen Tipp anzeigen
settings-show-tips-tip = Beim Öffnen eines Projekts erscheint ein kurzer Tipp in der Statusleiste und verschwindet nach einer Minute. Hilfe ▸ Tipp anzeigen zeigt jederzeit einen an, auch wenn dies ausgeschaltet ist.
menu-help-tip = Tipp an&zeigen
shortcut-name-help-tip = Tipp anzeigen

## The tips

tip-work-settings = Die Einstellungen, die nur für dieses Projekt gelten, stehen unter { settings-title } im Abschnitt mit seinem Titel.
tip-command-palette = Drücken Sie { $keys } und tippen Sie einen Teil eines Befehlsnamens, um ihn ohne die Menüs auszuführen.
tip-autosave-off = Automatisches Speichern bleibt aus, bis Sie es unter { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave } einschalten.
tip-story-bible-entry = Eine Notiz wird zum Eintrag der Geschichtenbibel, wenn Sie ihr ein Schlagwort geben, bei dem { settings-tags-discoverable } eingeschaltet ist.
tip-go-to = Drücken Sie { $keys }, tippen Sie ein paar Buchstaben und drücken Sie die Eingabetaste, um zu einem beliebigen Eintrag zu springen.
tip-backup-folder = Sicherungen landen in Skribistos eigenem Ordner; einen weiteren auf einer anderen Festplatte fügen Sie unter { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup } hinzu.
tip-scratchpad = Der { scratchpad-title } ({ $keys }) bewahrt private Notizen zu jedem Eintrag auf, die nie exportiert oder gezählt werden.
tip-convert-to = Klicken Sie mit der rechten Maustaste auf eine Szene und wählen Sie Umwandeln in, um ihre Art zu ändern, ohne ihren Text zu verlieren.
tip-versions = Der Bereich { versions-title } ({ $keys }) stellt mit { versions-restore-button } einen älteren Stand eines Textes wieder her.
tip-fade = { $keys } lässt den Text um den Satz, den Sie gerade schreiben, verblassen.
tip-add-as-note = Markieren Sie einen Namen in Ihrem Text, klicken Sie mit der rechten Maustaste und wählen Sie Als Notiz hinzufügen…, um ihn in Ihrer Geschichtenbibel abzulegen.
tip-next-scene = Beim Schreiben öffnet { $next } die nächste Szene und { $previous } die vorige.
tip-tips-off = Tipps wie diesen können Sie unter { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } ausschalten.
tip-backup-now = Projekt ▸ Jetzt Sicherung erstellen sichert Ihr Projekt sofort.
tip-open-beside = Klicken Sie in der { binder } mit der rechten Maustaste auf einen Eintrag und wählen Sie Seitlich öffnen, um ihn neben Ihrem Text zu lesen.
tip-scene-break = Drücken Sie { $scene } für einen Szenentrenner oder { $major } für einen großen.
tip-tabs-kept = Die Option { settings-tab-limit } unter { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views } legt fest, wie viele Tabs offen bleiben.
tip-names-italics = Schalten Sie bei einem Schlagwort { settings-tags-write-in-italics } ein, und die Namen seiner Einträge werden beim Tippen kursiv.
tip-deleted-back = Eine endgültig gelöschte Szene kann zurückkommen: Öffnen Sie die Leiste { timeline-title } ({ $keys }) und wählen Sie { versions-recreate-button }.
tip-comment = Markieren Sie Wörter und drücken Sie { $keys }, um sie am Rand zu kommentieren.
tip-picture-external = Klicken Sie mit der rechten Maustaste auf ein Bild und wählen Sie In einer anderen App öffnen: Was Sie dort speichern, kommt in Ihren Text zurück.
tip-unnumber = Um einen Prolog aus der Kapitelnummerierung herauszuhalten, klicken Sie ihn mit der rechten Maustaste an und wählen Sie Dieses Kapitel nicht nummerieren.
tip-text-replacements = { settings-page-text-replacements } erweitern Kürzel beim Tippen; die Rücktaste direkt danach nimmt das zurück.
tip-keymap = Jedes Tastenkürzel lässt sich unter { settings-title } ▸ { settings-page-keymap } ändern.
tip-insert-name = Klicken Sie mit der rechten Maustaste in Ihren Text und wählen Sie { name-picker-menu-row }, um einen Namen aus Ihrer Geschichtenbibel auszuwählen.
tip-distribute = Klicken Sie bei einem Buch oder Kapitel auf { goal-distribute-action }, um sein Wortziel auf die enthaltenen Einträge zu verteilen.
tip-typewriter = { settings-typewriter } hält Ihre Zeile auf einer Höhe; { settings-typewriter-position } unter { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } verschiebt sie.
tip-pin-tab = Heften Sie einen Tab mit { $keys } an: Andere schließen und Alle schließen lassen ihn dann offen.
tip-bell = Eine Meldung, die zu schnell verschwunden ist, bleibt unter der Glocke in der Statusleiste erhalten.
tip-always-forward = Das Spiel { games-forward-name } schaltet Rücktaste, Entf, Ausschneiden und Rückgängig ab, während Sie entwerfen; Sie starten es unter { games-title }.
tip-import-here = Klicken Sie in der { binder } mit der rechten Maustaste auf einen Eintrag und wählen Sie Hier importieren…, um Word-, Markdown- oder Textdateien hereinzuholen.
tip-suggest-names = Schalten Sie unter { settings-title } die Option { settings-suggest-names } ein; dann vervollständigt Tab einen Namen.
tip-search-settings = Das Feld { settings-search } findet eine Option über ihren Namen und springt zu ihrer Seite.
tip-no-break-space = Drücken Sie { $keys } für ein geschütztes Leerzeichen, das zwei Wörter auf einer Zeile zusammenhält.
tip-target = Legen Sie für eine Szene oder ein Kapitel im { inspector } unter { inspector-goal } ein Wortziel fest, und die Statusleiste zeigt Ihren Fortschritt.
tip-picture-drop = Ziehen Sie eine Bilddatei auf Ihren Text oder fügen Sie eine ein, um sie dort zu platzieren.
tip-new-window = Drücken Sie { $keys }, um dasselbe Projekt in einem zweiten Fenster zu zeigen, etwa für zwei Kapitel nebeneinander.
tip-export-comments = Exporte für Word und LibreOffice enthalten Ihre Kommentare, außer Sie schalten im Exportstil { settings-styles-field-comments } aus.
tip-other-names = Tragen Sie Spitznamen bei einem Eintrag der Geschichtenbibel unter { note-details-aliases } ein, und Skribisto findet sie auch in Ihren Szenen.
tip-highlight-caret = Die Option { settings-highlight-scope } unter { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus } hebt den Satz oder Absatz hervor, den Sie schreiben.
tip-multi-select = Markieren Sie mehrere Einträge in der { binder } und klicken Sie mit der rechten Maustaste, um sie gemeinsam zu kennzeichnen, zu duplizieren oder in den Papierkorb zu verschieben.
tip-replace = { $keys } öffnet die Projektsuche mit dem Feld { search-replace-label }; { search-replace-all } lässt sich in einem Schritt rückgängig machen.
tip-user-name = Füllen Sie unter { settings-title } auf der Seite { settings-page-user } das Feld { settings-field-user-name } aus, damit Ihre Kommentare signiert sind.
tip-statuses = Ihre Schreibstufen benennen Sie in den Einstellungen dieses Projekts auf der Seite { settings-page-statuses } um, ordnen sie neu oder ergänzen sie.
tip-footnote = Drücken Sie { $keys }, um an der Schreibmarke eine Fußnote einzufügen.
tip-distraction-free-gear = Im ablenkungsfreien Modus ändert das Zahnrad unten Schrift, Textgröße und Design, ohne dass Sie den Modus verlassen.
tip-french-spacing = Sie schreiben auf Französisch? Schalten Sie unter { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation } die Option { settings-punctuation-spacing } ein.
tip-scene-language = Eine Szene kann eine eigene Sprache für die Rechtschreibprüfung haben: Wählen Sie sie im { inspector } unter { inspector-dict-language }.
tip-save-as-template = Schreiben Sie einen Figurenbogen einmal und wählen Sie dann im Menü Dokument Als Vorlage speichern…, um ihn wiederzuverwenden.
tip-parts-only = Wählen Sie in der Ansicht { full-book } die Option { stream-show-parts-only } oder { stream-show-down-to-chapters }, um Ihr Buch als Gliederung zu lesen.
tip-read-as-exported = Schalten Sie in der Ansicht { full-book } die Option { stream-read-as-exported } ein, um das Buch so zu sehen, wie Ihre Leser es bekommen.
tip-corkboard-drop = Ziehen Sie auf der Pinnwand eine Karte auf eine Kapitelkarte, um sie in dieses Kapitel zu verschieben.
tip-book-stands = Projekt ▸ { status-completion-open } zeigt, wie viele Szenen fertig sind.
tip-resource-drag = Ziehen Sie eine Ressource aus dem Bereich { resources-title } auf einen Eintrag in der { binder }, um sie auch dort anzuhängen.
tip-text-scale = Die Option { settings-field-text-scale } unter { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance } vergrößert den gesamten Text der App.
tip-theme-duplicate = Mit { settings-themes-duplicate } unter { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } machen Sie aus einem Design Ihr eigenes.
tip-show-a-tip = Hilfe ▸ Tipp anzeigen zeigt jederzeit einen weiteren Tipp an.
tip-trash = Gelöschte Einträge warten im { trash-title } ({ $keys }), bis Sie ihn leeren.
tip-panels = { $keys } blendet die Bereiche auf der Seite der { binder } ein oder aus; Ansicht ▸ Bereiche listet jeden Bereich mit seinem Tastenkürzel auf.
tip-import-read-only = Beim Import eines Scrivener- oder Manuskript-Projekts wird es nur gelesen; Ihr Original bleibt, wie es war.
tip-move-tab-window = Klicken Sie mit der rechten Maustaste auf einen Tab und wählen Sie In ein neues Fenster verschieben, um ihn auf einen anderen Bildschirm zu bringen.
tip-point-of-view = Legen Sie mit { pov-add } im { inspector } fest, aus wessen Sicht eine Szene erzählt wird.
tip-line-break = { $keys } beginnt eine neue Zeile im selben Absatz, passend für Gedichte, Lieder und Briefe.
tip-binder-move = In der { binder } verschieben { $up } und { $down } den ausgewählten Eintrag ohne Maus.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Ein Tipp in der Statusleiste
