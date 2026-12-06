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
tips-announcement = ヒント：{ $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = このヒントを全文で読む
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = 実際に見る
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = 次のヒント
# Tooltip and accessible name of the button that removes the tip.
tips-hide = このヒントを隠す

## Settings and the Help menu

settings-show-tips = 起動時にヒントを表示
settings-show-tips-tip = プロジェクトを開くとステータスバーに短いヒントが1つ表示され、1分後に消えます。この設定が無効でも、ヘルプ ▸ ヒントを表示でいつでも表示できます。
menu-help-tip = ヒントを表示(&S)
shortcut-name-help-tip = ヒントを表示

## The tips

tip-work-settings = このプロジェクトだけの設定は、「{ settings-title }」のプロジェクト名が付いたセクションにあります。
tip-command-palette = { $keys } を押してコマンド名の一部を入力すると、メニューを使わずに実行できます。
tip-autosave-off = 自動保存は、「{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }」で有効にするまで無効です。
tip-story-bible-entry = 「{ settings-tags-discoverable }」が有効なタグを付けると、ノートは設定資料集の項目になります。
tip-go-to = { $keys } を押して数文字入力し、Enter を押すと、どの項目にもすぐ移動できます。
tip-backup-folder = バックアップは Skribisto 専用のフォルダーに保存されます。別のディスクの保存先は「{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }」で追加できます。
tip-scratchpad = 「{ scratchpad-title }」（{ $keys }）には項目ごとの個人的なメモを書けます。エクスポートされず、語数にも含まれません。
tip-convert-to = シーンを右クリックして「種類を変更」を選ぶと、本文を失わずに種類を変えられます。
tip-versions = 「{ versions-title }」パネル（{ $keys }）の「{ versions-restore-button }」で、テキストを以前の状態に戻せます。
tip-fade = { $keys } で、執筆中の文の周りのテキストを薄く表示します。
tip-add-as-note = 本文中の名前を選択して右クリックし、「ノートとして追加…」を選ぶと、設定資料集に登録できます。
tip-next-scene = 執筆中は { $next } で次のシーン、{ $previous } で前のシーンを開けます。
tip-tips-off = このようなヒントは「{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }」で無効にできます。
tip-backup-now = プロジェクト ▸ 今すぐバックアップで、プロジェクトのバックアップをすぐに作成します。
tip-open-beside = 「{ binder }」の項目を右クリックして「隣のペインで開く」を選ぶと、本文の隣で読めます。
tip-scene-break = { $scene } でシーン区切りを、{ $major } で強いシーン区切りを入れます。
tip-tabs-kept = 開いたままにするタブの数は、「{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }」の「{ settings-tab-limit }」で決めます。
tip-names-italics = タグの「{ settings-tags-write-in-italics }」を有効にすると、そのタグの項目の名前が入力時に斜体になります。
tip-deleted-back = 完全に削除したシーンも戻せます。「{ timeline-title }」（{ $keys }）を開き、「{ versions-recreate-button }」を選んでください。
tip-comment = 語句を選択して { $keys } を押すと、余白にコメントを書けます。
tip-picture-external = 画像を右クリックして「別のアプリで開く」を選ぶと、そのアプリで保存した内容が本文に反映されます。
tip-unnumber = プロローグを章番号から外すには、右クリックして「この章に番号を付けない」を選びます。
tip-text-replacements = 「{ settings-page-text-replacements }」は入力中に略語を展開します。直後に Backspace を押すと元に戻ります。
tip-keymap = すべてのショートカットは「{ settings-title } ▸ { settings-page-keymap }」で変更できます。
tip-insert-name = 本文を右クリックして「{ name-picker-menu-row }」を選ぶと、設定資料集から名前を選べます。
tip-distribute = 本や章の「{ goal-distribute-action }」をクリックすると、その目標を中の項目に配分します。
tip-typewriter = 「{ settings-typewriter }」は執筆中の行を一定の高さに保ちます。高さは「{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }」の「{ settings-typewriter-position }」で変えられます。
tip-pin-tab = { $keys } でタブを固定すると、「他のタブを閉じる」や「すべてのタブを閉じる」でも閉じなくなります。
tip-bell = すぐに消えてしまったメッセージは、ステータスバーのベルのアイコンに残っています。
tip-always-forward = 「{ games-forward-name }」は下書き中の Backspace、Delete、切り取り、元に戻すを無効にします。「{ games-title }」から始められます。
tip-import-here = 「{ binder }」の項目を右クリックして「ここにインポート…」を選ぶと、Word、Markdown、テキストのファイルを取り込めます。
tip-suggest-names = 「{ settings-title }」で「{ settings-suggest-names }」を有効にすると、Tab キーで名前を補完できます。
tip-search-settings = 「{ settings-search }」は名前から設定を探し、そのページに移動します。
tip-no-break-space = { $keys } を押すと、2つの語を同じ行に保つ改行しない空白を入力できます。
tip-target = 「{ inspector }」でシーンや章に「{ inspector-goal }」を設定すると、ステータスバーに進捗が表示されます。
tip-picture-drop = 画像ファイルを本文にドロップするか貼り付けると、その位置に挿入されます。
tip-new-window = { $keys } を押すと同じプロジェクトを2つ目のウィンドウに表示でき、2つの章を並べて見られます。
tip-export-comments = Word と LibreOffice へのエクスポートには、エクスポートスタイルで「{ settings-styles-field-comments }」を無効にしない限りコメントが含まれます。
tip-other-names = 設定資料集の項目の「{ note-details-aliases }」にあだ名を加えると、Skribisto はシーン内のあだ名も見つけます。
tip-highlight-caret = 「{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }」の「{ settings-highlight-scope }」は、執筆中の文や段落に色を付けます。
tip-multi-select = 「{ binder }」で複数の項目を選んで右クリックすると、補足ラベルの設定、複製、ごみ箱への移動をまとめて行えます。
tip-replace = { $keys } で「{ search-replace-label }」入りのプロジェクト検索を開きます。「{ search-replace-all }」は1回の操作で元に戻せます。
tip-user-name = 「{ settings-title }」の「{ settings-page-user }」で「{ settings-field-user-name }」を設定すると、書いたコメントに署名が付きます。
tip-statuses = 執筆段階の名前の変更、並べ替え、追加は、このプロジェクトの設定の「{ settings-page-statuses }」ページで行えます。
tip-footnote = { $keys } を押すと、カーソル位置に脚注を挿入します。
tip-distraction-free-gear = 集中モードでは、下部の歯車から、モードを抜けずにフォント、文字サイズ、テーマを変更できます。
tip-french-spacing = フランス語で書いていますか？「{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }」で「{ settings-punctuation-spacing }」を有効にしてください。
tip-scene-language = シーンごとにスペルチェックの言語を設定できます。「{ inspector }」の「{ inspector-dict-language }」で指定してください。
tip-save-as-template = 人物設定シートを一度書いたら、「文書」メニューの「テンプレートとして保存…」で再利用できます。
tip-parts-only = 「{ full-book }」で「{ stream-show-parts-only }」か「{ stream-show-down-to-chapters }」を選ぶと、本をアウトラインとして読めます。
tip-read-as-exported = 「{ full-book }」で「{ stream-read-as-exported }」を有効にすると、読者が受け取るとおりの本を確認できます。
tip-corkboard-drop = コルクボードでカードを章のカードにドロップすると、その章の中に移動します。
tip-book-stands = プロジェクト ▸ { status-completion-open }で、完成したシーンの数がわかります。
tip-resource-drag = 「{ resources-title }」パネルのリソースを「{ binder }」の項目にドラッグすると、その項目にも添付できます。
tip-text-scale = 「{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }」の「{ settings-field-text-scale }」で、アプリのすべての文字を大きくできます。
tip-theme-duplicate = 「{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }」でテーマを「{ settings-themes-duplicate }」すると、自分のテーマを作れます。
tip-show-a-tip = ヘルプ ▸ ヒントを表示で、いつでも別のヒントを表示できます。
tip-trash = 削除した項目は、空にするまで「{ trash-title }」（{ $keys }）に残ります。
tip-panels = { $keys } で「{ binder }」側のパネルを表示・非表示にします。表示 ▸ パネルには、すべてのパネルがショートカット付きで並んでいます。
tip-import-read-only = Scrivener や Manuskript のプロジェクトのインポートは読み取るだけなので、元のプロジェクトはそのまま残ります。
tip-move-tab-window = タブを右クリックして「新しいウィンドウに移動」を選ぶと、別の画面に置けます。
tip-point-of-view = 「{ inspector }」の「{ pov-add }」で、そのシーンを誰の視点で語るかを設定します。
tip-line-break = { $keys } で同じ段落の中で改行できます。詩や歌詞、手紙に向いています。
tip-binder-move = 「{ binder }」では、{ $up } と { $down } で、選択した項目をマウスを使わずに移動できます。

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = ステータスバーのヒント
