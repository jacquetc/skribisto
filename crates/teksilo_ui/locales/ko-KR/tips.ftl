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
tips-announcement = 팁: { $tip }
# Tooltip and accessible name of the light bulb. Activating it shows the whole
# sentence in a message, for when the bar has cut it short.
tips-read = 이 팁 전체 읽기
# Tooltip and accessible name of the button that opens what the tip is about.
tips-show-me = 직접 보기
# Tooltip and accessible name of the button that replaces the tip by another.
tips-next = 다음 팁
# Tooltip and accessible name of the button that removes the tip.
tips-hide = 이 팁 숨기기

## Settings and the Help menu

settings-show-tips = 시작할 때 팁 표시
settings-show-tips-tip = 프로젝트를 열면 상태 표시줄에 짧은 팁이 하나 나타났다가 1분 뒤에 사라집니다. 이 설정을 꺼도 도움말 ▸ 팁 보기로 언제든 볼 수 있습니다.
menu-help-tip = 팁 보기 (&S)
shortcut-name-help-tip = 팁 보기

## The tips

tip-work-settings = 이 프로젝트에만 적용되는 설정은 ‘{ settings-title }’에서 프로젝트 제목이 붙은 섹션에 있습니다.
tip-command-palette = { $keys } 키를 누르고 명령 이름의 일부를 입력하면 메뉴를 거치지 않고 실행할 수 있습니다.
tip-autosave-off = 자동 저장은 ‘{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-autosave }’에서 켤 때까지 꺼져 있습니다.
tip-story-bible-entry = ‘{ settings-tags-discoverable }’ 옵션이 켜진 태그를 붙이면 노트가 설정집 항목이 됩니다.
tip-go-to = { $keys } 키를 누르고 몇 글자를 입력한 뒤 Enter 키를 누르면 어떤 항목으로든 이동합니다.
tip-backup-folder = 백업은 Skribisto 전용 폴더에 저장됩니다. 다른 디스크의 위치는 ‘{ settings-title } ▸ { settings-sec-backup } ▸ { settings-page-backup }’에서 추가하세요.
tip-scratchpad = ‘{ scratchpad-title }’({ $keys })에는 항목마다 개인 메모를 적을 수 있으며, 내보내기와 단어 수에 포함되지 않습니다.
tip-convert-to = 장면을 오른쪽 클릭하고 ‘유형 변경’을 선택하면 본문을 잃지 않고 유형을 바꿀 수 있습니다.
tip-versions = ‘{ versions-title }’ 패널({ $keys })의 ‘{ versions-restore-button }’ 버튼으로 텍스트를 이전 상태로 되돌립니다.
tip-fade = { $keys } 키를 누르면 쓰고 있는 문장 주변의 텍스트가 흐려집니다.
tip-add-as-note = 본문에서 이름을 선택하고 오른쪽 클릭한 뒤 ‘노트로 추가…’를 선택하면 설정집에 등록됩니다.
tip-next-scene = 쓰는 동안 { $next } 키는 다음 장면을, { $previous } 키는 이전 장면을 엽니다.
tip-tips-off = 이런 팁은 ‘{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }’에서 끌 수 있습니다.
tip-backup-now = 프로젝트 ▸ 지금 백업을 선택하면 프로젝트를 즉시 백업합니다.
tip-open-beside = ‘{ binder }’에서 항목을 오른쪽 클릭하고 ‘측면에서 열기’를 선택하면 본문 옆에서 읽을 수 있습니다.
tip-scene-break = { $scene } 키로 장면 구분을, { $major } 키로 강한 장면 구분을 넣습니다.
tip-tabs-kept = 열어 둘 탭 수는 ‘{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-tabs-views }’의 ‘{ settings-tab-limit }’ 항목에서 정합니다.
tip-names-italics = 태그에서 ‘{ settings-tags-write-in-italics }’ 옵션을 켜면 그 태그가 붙은 항목의 이름이 입력할 때 기울임꼴이 됩니다.
tip-deleted-back = 완전히 삭제한 장면도 되살릴 수 있습니다. ‘{ timeline-title }’({ $keys })에서 ‘{ versions-recreate-button }’ 버튼을 누르세요.
tip-comment = 단어를 선택하고 { $keys } 키를 누르면 여백에 댓글을 달 수 있습니다.
tip-picture-external = 이미지를 오른쪽 클릭하고 ‘다른 앱에서 열기’를 선택하면, 그 앱에서 저장한 내용이 본문에 반영됩니다.
tip-unnumber = 프롤로그를 장 번호에서 빼려면 오른쪽 클릭하고 ‘이 장에 번호를 매기지 않음’을 선택하세요.
tip-text-replacements = ‘{ settings-page-text-replacements }’ 기능은 입력하는 동안 줄임말을 펼칩니다. 바로 Backspace 키를 누르면 취소됩니다.
tip-keymap = 모든 단축키는 ‘{ settings-title } ▸ { settings-page-keymap }’에서 바꿀 수 있습니다.
tip-insert-name = 본문에서 오른쪽 클릭하고 ‘{ name-picker-menu-row }’ 메뉴를 선택하면 설정집에서 이름을 고를 수 있습니다.
tip-distribute = 책이나 장에서 ‘{ goal-distribute-action }’ 버튼을 클릭하면 그 목표를 안에 든 항목에 나눕니다.
tip-typewriter = ‘{ settings-typewriter }’ 기능은 쓰는 줄을 한 높이에 고정합니다. 높이는 ‘{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }’의 ‘{ settings-typewriter-position }’ 항목에서 바꿉니다.
tip-pin-tab = { $keys } 키로 탭을 고정하면 ‘다른 탭 닫기’나 ‘모든 탭 닫기’를 해도 열려 있습니다.
tip-bell = 너무 빨리 사라진 메시지는 상태 표시줄의 종 아이콘에 남아 있습니다.
tip-always-forward = ‘{ games-forward-name }’ 게임은 초고를 쓰는 동안 Backspace, Delete, 잘라내기, 실행 취소를 막습니다. ‘{ games-title }’에서 시작하세요.
tip-import-here = ‘{ binder }’에서 항목을 오른쪽 클릭하고 ‘여기로 가져오기…’를 선택하면 Word, Markdown, 텍스트 파일을 가져올 수 있습니다.
tip-suggest-names = ‘{ settings-title }’에서 ‘{ settings-suggest-names }’ 옵션을 켜면 Tab 키로 이름을 완성할 수 있습니다.
tip-search-settings = ‘{ settings-search }’ 기능은 이름으로 옵션을 찾아 해당 페이지로 이동합니다.
tip-no-break-space = { $keys } 키를 누르면 두 단어를 한 줄에 붙여 두는 줄 바꿈 없는 공백이 들어갑니다.
tip-target = ‘{ inspector }’ 패널에서 장면이나 장에 ‘{ inspector-goal }’ 값을 정하면 상태 표시줄에 진행 상황이 표시됩니다.
tip-picture-drop = 이미지 파일을 본문에 끌어 놓거나 붙여 넣으면 그 자리에 들어갑니다.
tip-new-window = { $keys } 키를 누르면 같은 프로젝트를 두 번째 창에 표시해 두 장을 나란히 볼 수 있습니다.
tip-export-comments = 내보내기 스타일에서 ‘{ settings-styles-field-comments }’ 옵션을 끄지 않으면 Word와 LibreOffice 내보내기에 댓글이 포함됩니다.
tip-other-names = 설정집 항목의 ‘{ note-details-aliases }’에 별명을 추가하면 Skribisto가 장면에서 그 별명도 찾습니다.
tip-highlight-caret = ‘{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-focus }’의 ‘{ settings-highlight-scope }’ 옵션은 쓰고 있는 문장이나 단락에 음영을 넣습니다.
tip-multi-select = ‘{ binder }’에서 여러 항목을 선택하고 오른쪽 클릭하면 보조 설명 설정, 복제, 휴지통 이동을 한 번에 할 수 있습니다.
tip-replace = { $keys } 키를 누르면 ‘{ search-replace-label }’ 칸이 준비된 프로젝트 검색이 열립니다. ‘{ search-replace-all }’ 작업은 한 번에 실행 취소할 수 있습니다.
tip-user-name = ‘{ settings-title }’의 ‘{ settings-page-user }’ 페이지에서 ‘{ settings-field-user-name }’ 항목을 설정하면 작성한 댓글에 서명이 붙습니다.
tip-statuses = 집필 단계의 이름 변경, 순서 변경, 추가는 이 프로젝트 설정의 ‘{ settings-page-statuses }’ 페이지에서 할 수 있습니다.
tip-footnote = { $keys } 키를 누르면 커서 위치에 각주를 넣습니다.
tip-distraction-free-gear = 집중 모드에서는 아래쪽 톱니바퀴로 모드를 나가지 않고 글꼴, 글자 크기, 테마를 바꿀 수 있습니다.
tip-french-spacing = 프랑스어로 쓰시나요? ‘{ settings-title } ▸ { settings-sec-editor } ▸ { settings-page-punctuation }’에서 ‘{ settings-punctuation-spacing }’ 옵션을 켜세요.
tip-scene-language = 장면마다 맞춤법 검사 언어를 따로 정할 수 있습니다. ‘{ inspector }’ 패널의 ‘{ inspector-dict-language }’ 항목에서 정하세요.
tip-save-as-template = 인물 설정표를 한 번 쓴 뒤 ‘문서’ 메뉴의 ‘템플릿으로 저장…’을 선택하면 다시 쓸 수 있습니다.
tip-parts-only = ‘{ full-book }’에서 ‘{ stream-show-parts-only }’ 또는 ‘{ stream-show-down-to-chapters }’ 옵션을 선택하면 책을 구조만 보며 읽을 수 있습니다.
tip-read-as-exported = ‘{ full-book }’에서 ‘{ stream-read-as-exported }’ 옵션을 켜면 독자가 받을 모습 그대로 책을 볼 수 있습니다.
tip-corkboard-drop = 코르크보드에서 카드를 장 카드 위에 놓으면 그 장 안으로 옮겨집니다.
tip-book-stands = 프로젝트 ▸ { status-completion-open } 메뉴에서 완성된 장면 수를 볼 수 있습니다.
tip-resource-drag = ‘{ resources-title }’ 패널의 리소스를 ‘{ binder }’의 항목으로 끌어 놓으면 그 항목에도 첨부됩니다.
tip-text-scale = ‘{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-appearance }’의 ‘{ settings-field-text-scale }’ 항목으로 앱의 모든 글자를 키울 수 있습니다.
tip-theme-duplicate = ‘{ settings-title } ▸ { settings-sec-appearance-behaviour } ▸ { settings-page-themes }’에서 테마를 ‘{ settings-themes-duplicate }’하면 나만의 테마를 만들 수 있습니다.
tip-show-a-tip = 도움말 ▸ 팁 보기로 언제든 다른 팁을 볼 수 있습니다.
tip-trash = 삭제한 항목은 비울 때까지 ‘{ trash-title }’({ $keys })에 남아 있습니다.
tip-panels = { $keys } 키로 ‘{ binder }’ 쪽 패널을 표시하거나 숨깁니다. 보기 ▸ 패널에는 모든 패널과 단축키가 나와 있습니다.
tip-import-read-only = Scrivener나 Manuskript 프로젝트를 가져올 때는 읽기만 하므로 원본은 그대로 남습니다.
tip-move-tab-window = 탭을 오른쪽 클릭하고 ‘새 창으로 이동’을 선택하면 다른 화면에 둘 수 있습니다.
tip-point-of-view = ‘{ inspector }’ 패널의 ‘{ pov-add }’ 버튼으로 장면을 누구의 시선으로 서술하는지 정합니다.
tip-line-break = { $keys } 키를 누르면 같은 단락 안에서 줄을 바꿉니다. 시, 노래, 편지에 알맞습니다.
tip-binder-move = ‘{ binder }’에서 { $up } 키와 { $down } 키로 마우스 없이 선택한 항목을 옮깁니다.

# The translation report says where a sentence appears. This one is for the tips above.
translation-report-where-tip = 상태 표시줄의 팁
