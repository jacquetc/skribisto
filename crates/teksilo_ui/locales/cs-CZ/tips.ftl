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
tips-read = Přečíst celý tip
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = Ukázat
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = Další tip
# Tooltip and accessible name of the button that removes the tip.
tips-hide = Skrýt tento tip

## Settings and the Help menu

settings-show-tips = Při spuštění zobrazit tip
settings-show-tips-tip = Při otevření projektu se ve stavovém řádku objeví jeden krátký tip a po minutě zmizí. Nápověda ▸ Zobrazit tip ukáže tip kdykoli, i když je tato volba vypnutá.
menu-help-tip = Zobrazit ti&p
shortcut-name-help-tip = Zobrazit tip

## The tips

tip-work-settings = Nastavení, která patří jen tomuto projektu, najdete v okně { settings-title } v oddílu nadepsaném jeho názvem.
tip-command-palette = Stiskněte { $keys } a napište část názvu příkazu; spustíte ho tak bez nabídek.
tip-autosave-off = Automatické ukládání je vypnuté, dokud ho nezapnete: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }.
tip-story-bible-entry = Poznámka se stane záznamem bible příběhu, když jí dáte štítek se zapnutou volbou { settings-tags-discoverable }.
tip-go-to = Stiskněte { $keys }, napište pár písmen a stiskem Enter přejdete na kteroukoli položku.
tip-backup-folder = Zálohy se ukládají do vlastní složky aplikace Skribisto; další na jiném disku přidáte zde: { settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }.
tip-scratchpad = { scratchpad-title } ({ $keys }) uchovává soukromé poznámky ke každé položce, které se nikdy neexportují ani nepočítají.
tip-convert-to = Klikněte pravým tlačítkem na scénu a zvolte Převést na; změníte tak její druh, aniž byste přišli o text.
tip-versions = Panel { versions-title } ({ $keys }) vrátí starší stav textu tlačítkem { versions-restore-button }.
tip-fade = { $keys } ztlumí text kolem věty, kterou právě píšete.
tip-add-as-note = Chcete-li jméno z textu uložit do bible příběhu, vyberte ho, klikněte pravým tlačítkem a zvolte Přidat jako poznámku…
tip-next-scene = Při psaní otevřete klávesami { $next } další scénu a klávesami { $previous } předchozí.
tip-tips-off = Tipy jako tento lze vypnout: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }.
tip-backup-now = Projekt ▸ Zálohovat nyní okamžitě vytvoří zálohu vašeho projektu.
tip-open-beside = Klikněte pravým tlačítkem na položku v panelu { binder } a zvolte Otevřít vedle; budete ji mít po boku svého textu.
tip-scene-break = Stiskem { $scene } označíte předěl scény, stiskem { $major } hlavní předěl.
tip-tabs-kept = Volba { settings-tab-limit } ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }) určuje, kolik karet zůstane otevřených.
tip-names-italics = Zapněte u štítku volbu { settings-tags-write-in-italics } a jména jeho záznamů se při psaní změní na kurzívu.
tip-deleted-back = Scénu smazanou natrvalo lze vrátit: otevřete { timeline-title } ({ $keys }) a zvolte { versions-recreate-button }
tip-comment = Vyberte slova a stiskem { $keys } k nim připíšete komentář na okraji.
tip-picture-external = Klikněte pravým tlačítkem na obrázek a zvolte Otevřít v jiné aplikaci: co tam uložíte, se vrátí do vašeho textu.
tip-unnumber = Chcete-li vynechat prolog z číslování kapitol, klikněte na něj pravým tlačítkem a zvolte Nečíslovat tuto kapitolu.
tip-text-replacements = { settings-page-text-replacements } rozvíjí zkratky při psaní; Backspace hned poté náhradu vrátí.
tip-keymap = Každou zkratku lze změnit: { settings-title } ▸ { settings-page-keymap }.
tip-insert-name = Chcete-li vložit jméno z bible příběhu, klikněte pravým tlačítkem do textu a zvolte { name-picker-menu-row }
tip-distribute = Tlačítkem { goal-distribute-action } u knihy nebo kapitoly rozdělíte její cíl počtu slov mezi položky uvnitř.
tip-typewriter = { settings-typewriter } drží váš řádek v jedné výšce; volba { settings-typewriter-position } ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) ji mění.
tip-pin-tab = Připněte kartu klávesami { $keys }: Zavřít ostatní a Zavřít vše ji pak nechají otevřenou.
tip-bell = Zpráva, která zmizela příliš brzy, zůstává schovaná pod zvonečkem ve stavovém řádku.
tip-always-forward = Hra { games-forward-name } při psaní vypne Backspace, Delete, Vyjmout a Zpět; spustíte ji v panelu { games-title }.
tip-import-here = Soubory Word, Markdown nebo textové soubory přenesete tak, že kliknete pravým tlačítkem na položku v panelu { binder } a zvolíte Importovat sem…
tip-suggest-names = Zapněte v okně { settings-title } volbu { settings-suggest-names } a klávesou Tab pak dokončíte jméno.
tip-search-settings = Pole { settings-search } najde volbu podle názvu a přejde na její stránku.
tip-no-break-space = Stiskem { $keys } vložíte nezlomitelnou mezeru, která drží dvě slova na jednom řádku.
tip-target = Nastavte scéně nebo kapitole { inspector-goal } v panelu { inspector } a stavový řádek bude ukazovat, jak postupujete.
tip-picture-drop = Obrázek do textu vložíte přetažením jeho souboru nebo vložením ze schránky.
tip-new-window = Stiskem { $keys } zobrazíte tentýž projekt ve druhém okně a můžete mít dvě kapitoly vedle sebe.
tip-export-comments = Export do formátu Word a LibreOffice zahrnuje vaše komentáře, pokud ve stylu exportu nevypnete volbu { settings-styles-field-comments }.
tip-other-names = Přidejte přezdívky do pole { note-details-aliases } u záznamu bible příběhu a Skribisto je najde i ve vašich scénách.
tip-highlight-caret = Volba { settings-highlight-scope } ({ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }) podbarví větu nebo odstavec, který píšete.
tip-multi-select = Vyberte v panelu { binder } několik položek a kliknutím pravým tlačítkem jim najednou nastavíte popisek, zduplikujete je nebo je přesunete do koše.
tip-replace = { $keys } otevře hledání v projektu s připraveným polem { search-replace-label }; akci { search-replace-all } lze vrátit jedním krokem zpět.
tip-user-name = Vyplňte pole { settings-field-user-name } na stránce { settings-page-user } v okně { settings-title } a vaše komentáře budou podepsané.
tip-statuses = Fáze psaní přejmenujete, přeuspořádáte nebo přidáte v nastavení tohoto projektu, na stránce { settings-page-statuses }.
tip-footnote = Stiskem { $keys } vložíte poznámku pod čarou na místo kurzoru.
tip-distraction-free-gear = V režimu bez rozptylování mění ozubené kolečko dole písmo, velikost textu a motiv, aniž byste režim opouštěli.
tip-french-spacing = Píšete francouzsky? Zapněte volbu { settings-punctuation-spacing }: { settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }.
tip-scene-language = Scéna může mít vlastní jazyk kontroly pravopisu: nastavte { inspector-dict-language } v panelu { inspector }.
tip-save-as-template = Napište kartu postavy jednou, pak zvolte v nabídce Dokument položku Uložit jako šablonu… a použijte ji znovu.
tip-parts-only = V zobrazení { full-book } zvolte { stream-show-parts-only } nebo { stream-show-down-to-chapters } a čtěte knihu jako osnovu.
tip-read-as-exported = Zapněte { stream-read-as-exported } v zobrazení { full-book } a uvidíte knihu tak, jak ji dostane čtenář.
tip-corkboard-drop = Na nástěnce přetáhněte kartu na kartu kapitoly a přesunete ji do této kapitoly.
tip-book-stands = Projekt ▸ { status-completion-open } ukáže, kolik scén je hotových.
tip-resource-drag = Přetáhněte zdroj z panelu { resources-title } na položku v panelu { binder } a připojíte ho i k ní.
tip-text-scale = { settings-field-text-scale } ({ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }) zvětší veškerý text aplikace.
tip-theme-duplicate = Vlastní motiv vytvoříte tlačítkem { settings-themes-duplicate } u existujícího motivu: { settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }.
tip-show-a-tip = Nápověda ▸ Zobrazit tip kdykoli ukáže další tip.
tip-trash = Smazané položky čekají v panelu { trash-title } ({ $keys }), dokud ho nevysypete.
tip-panels = { $keys } zobrazí nebo skryje panely na straně panelu { binder }; Zobrazení ▸ Panely vypíše všechny panely s jejich zkratkami.
tip-import-read-only = Import projektu aplikace Scrivener nebo Manuskript ho jen čte; originál zůstane beze změny.
tip-move-tab-window = Klikněte pravým tlačítkem na kartu a zvolte Přesunout do nového okna, chcete-li ji mít na jiné obrazovce.
tip-point-of-view = Tlačítkem { pov-add } v panelu { inspector } určíte, číma očima je scéna vyprávěna.
tip-line-break = { $keys } začne nový řádek uvnitř téhož odstavce, což se hodí pro básně, písně a dopisy.
tip-binder-move = V panelu { binder } posunete vybranou položku klávesami { $up } a { $down } bez myši.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = Tip ve stavovém řádku
