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
tips-read = Read this tip in full
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Show me
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Next tip
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Hide this tip

## Settings and the Help menu

settings-show-tips = Show a tip at startup
settings-show-tips-tip = One short tip appears in the status bar when a project opens, and leaves after a minute. Help ▸ Show a tip shows one at any time, even with this off.
menu-help-tip = Show a ti&p
shortcut-name-help-tip = Show a Tip

## The tips

tip-work-settings = The settings that belong to this work alone are in { settings-title }, in the section that carries its title.
tip-command-palette = Press { $keys } and type part of a command's name to run it without the menus.
tip-autosave-off = Autosave is off until you turn it on in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = A note becomes a story bible entry when you give it a tag that has { settings-tags-discoverable } turned on.
tip-go-to = Press { $keys }, type a few letters and press Enter to jump to any item.
tip-backup-folder = Backups go to Skribisto's own folder; add one on another disk in { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = The { scratchpad-title } ({ $keys }) keeps private notes for each item, never exported or counted.
tip-convert-to = Right-click a scene and choose Convert to to change what it is without losing its text.
tip-versions = The { versions-title } panel ({ $keys }) puts back an older state of a text with { versions-restore-button }.
tip-fade = { $keys } fades the text around the sentence you are writing.
tip-add-as-note = Select a name in your text, right-click and choose Add as note… to file it in your story bible.
tip-next-scene = While you write, { $next } opens the next scene and { $previous } the previous one.
tip-tips-off = Tips like this one can be turned off in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Work ▸ Back up now makes a backup of your project at once.
tip-open-beside = Right-click an item in the { binder } and choose Open to the Side to read it beside your text.
tip-scene-break = Press { $scene } to mark a scene break, or { $major } for a major one.
tip-tabs-kept = { settings-tab-limit }, in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }, sets how many tabs stay open.
tip-names-italics = Turn on { settings-tags-write-in-italics } for a tag, and the names of its entries turn italic as you type them.
tip-deleted-back = A scene deleted for good can come back: open { timeline-title } ({ $keys }) and choose { versions-recreate-button }.
tip-comment = Select words and press { $keys } to comment in the margin.
tip-picture-external = Right-click a picture and choose Open in another app: what you save there comes back into your text.
tip-unnumber = To leave a prologue out of the chapter numbers, right-click it and choose Do not number this chapter.
tip-text-replacements = { settings-page-text-replacements } expand shorthand as you type; Backspace right after undoes it.
tip-keymap = Every shortcut can be changed in { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Right-click in your text and choose { name-picker-menu-row } to pick a name from your story bible.
tip-distribute = Click { goal-distribute-action } on a book or chapter to share its word target among the items inside it.
tip-typewriter = { settings-typewriter } holds your line at one height; { settings-typewriter-position }, in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, moves it.
tip-pin-tab = Pin a tab with { $keys }: Close others and Close all then leave it open.
tip-bell = A message that left too soon is kept under the bell in the status bar.
tip-always-forward = { games-forward-name } turns off Backspace, Delete, Cut and Undo while you draft; start it from { games-title }.
tip-import-here = Right-click an item in the { binder } and choose Import here… to bring Word, Markdown or text files in.
tip-suggest-names = Turn on { settings-suggest-names } in { settings-title }, then press Tab to finish a name.
tip-search-settings = { settings-search } finds an option by its name and jumps to its page.
tip-no-break-space = Press { $keys } for a no-break space that keeps two words together on one line.
tip-target = Give a scene or chapter a { inspector-goal } in the { inspector } and the status bar shows your progress.
tip-picture-drop = Drop a picture file on your text, or paste one, to put it there.
tip-new-window = Press { $keys } to show the same project in a second window, for two chapters side by side.
tip-export-comments = Word and LibreOffice exports include your comments unless you turn off { settings-styles-field-comments } in the export style.
tip-other-names = Add nicknames under { note-details-aliases } on a story bible entry, and Skribisto finds them in your scenes too.
tip-highlight-caret = { settings-highlight-scope }, in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }, shades the sentence or paragraph you are writing.
tip-multi-select = Select several items in the { binder }, then right-click to label, duplicate or trash them together.
tip-replace = { $keys } opens the project search with { search-replace-label } ready; { search-replace-all } is one undoable step.
tip-user-name = Set { settings-field-user-name } under { settings-page-user } in { settings-title } so the comments you write are signed.
tip-statuses = Rename, reorder or add your writing stages in this work's settings, on the { settings-page-statuses } page.
tip-footnote = Press { $keys } to put a footnote at the cursor.
tip-distraction-free-gear = In distraction-free mode, the gear at the bottom changes the font, text size and theme without leaving it.
tip-french-spacing = Writing in French? Turn on { settings-punctuation-spacing } in { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = A scene can have its own spell-check language: set { inspector-dict-language } in the { inspector }.
tip-save-as-template = Write a character sheet once, then choose Save as template… in the Document menu to reuse it.
tip-parts-only = In { full-book }, choose { stream-show-parts-only } or { stream-show-down-to-chapters } to read your book as an outline.
tip-read-as-exported = Turn on { stream-read-as-exported } in { full-book } to see the book as your reader will get it.
tip-corkboard-drop = On the corkboard, drop a card onto a chapter card to move it inside that chapter.
tip-book-stands = Work ▸ { status-completion-open } shows how many scenes are finished.
tip-resource-drag = Drag a resource from the { resources-title } panel onto an item in the { binder } to attach it there too.
tip-text-scale = { settings-field-text-scale }, in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }, enlarges all the app's text.
tip-theme-duplicate = { settings-themes-duplicate } a theme in { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes } to make your own.
tip-show-a-tip = Help ▸ Show a tip shows another tip at any time.
tip-trash = Deleted items wait in the { trash-title } ({ $keys }) until you empty it.
tip-panels = { $keys } shows or hides the panels on the { binder }'s side; View ▸ Panels lists every panel with its shortcut.
tip-import-read-only = Importing a Scrivener or Manuskript project only reads it; your original stays as it was.
tip-move-tab-window = Right-click a tab and choose Move into a new window to put it on another screen.
tip-point-of-view = Use { pov-add } in the { inspector } to say whose eyes a scene is told through.
tip-line-break = { $keys } starts a new line inside the same paragraph, which suits poems, songs and letters.
tip-binder-move = In the { binder }, { $up } and { $down } move the selected item without the mouse.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = A tip in the status bar
