# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

story-bible-modal-configure-title = 새 항목 설정
story-bible-modal-name-label = 이름
story-bible-modal-name-placeholder = 인물, 장소 등 기록할 대상…
story-bible-modal-no-binders = 이 프로젝트에는 아직 항목을 보관할 문서 트리가 없습니다
story-bible-modal-template-label = 템플릿으로 시작 (선택 사항)
story-bible-modal-template-placeholder = 템플릿 없음
story-bible-modal-body-label = 본문
story-bible-modal-cancel = 취소
story-bible-modal-create = 만들기
story-bible-modal-create-and-open = 만들고 열기
story-bible-modal-failed = 항목을 만들 수 없습니다
ctx-add-as-note = 노트로 추가… (&N)
ctx-add-as-note-all-tags = 모든 태그…
ctx-add-as-note-untagged = 태그 없음
story-bible-grid-label = 설정집
story-bible-grid-untagged = 아직 태그 없음
story-bible-grid-empty-title = 아직 등록된 항목이 없습니다
story-bible-grid-empty-hint = 노트에 본문에서 찾기 태그를 지정하거나 선택한 텍스트로 노트를 만들면 여기에 표시됩니다.
story-bible-grid-alias-count = 다른 이름 { $count }개
story-bible-grid-mention-count = 프로젝트 전체에서 { $count }개 장면에 등장
story-bible-books-filter-all = 모든 책
story-bible-grid-not-searched = 아직 검색되지 않음: 설정집 태그가 필요합니다
note-in-prose-pov = 시점
note-in-prose-cast = 등장인물
note-in-prose-pov-and-cast = 시점 · 등장인물
note-in-prose-no-books = 이 프로젝트에는 아직 책이 없습니다
# The page lists only scenes where the writer placed the entry in the cast or the point of
# view, never the ones the scan merely found its name in, so an empty page says so: a bare
# "nothing here" read as a search that had failed.
note-in-prose-empty-book = 아직 이 책에는 이 항목을 등장인물이나 시점에 넣은 장면이 없습니다.
note-in-prose-empty-viewpoint = 아직 이 책에는 이 항목의 시점으로 서술된 장면이 없습니다.
note-in-prose-scope = ‘본문 내’에는 확인한 장면만 표시됩니다. 이 항목의 이름이 나오는 장면은 ‘세부 정보’나 속성 패널에서 등장인물에 이 항목을 추가할 때까지 제안으로 남습니다.
# A switch beside the Book bar: keep only the scenes this entry narrates.
note-in-prose-viewpoint-only = 시점 장면만
note-in-prose-viewpoint-only-tooltip = 이 항목의 시점으로 서술된 장면만 표시하고, 등장하기만 하는 장면은 숨깁니다
story-bible-capture-toast = "{ $name }" 설정집에 추가됨
story-bible-capture-open = 열기
story-bible-capture-undo = 실행 취소
story-bible-capture-where-title = 이 노트를 어디에 보관할까요?
story-bible-capture-where-prompt = 새 노트를 보관할 폴더를 선택하세요.
story-bible-capture-where-confirm = 여기에 보관
story-bible-capture-where-needs-folder = 이 노트를 담을 폴더를 선택하세요.
story-bible-capture-where-tag = 한 번만 묻습니다. 앞으로 "{ $tag }" 태그가 있는 노트는 여기에 보관됩니다. 설정 ▸ 프로젝트 ▸ 태그에서 변경할 수 있습니다.
story-bible-capture-where-untagged = 한 번만 묻습니다. 앞으로 태그가 없는 노트는 여기에 보관됩니다. 설정 ▸ 프로젝트 ▸ 태그에서 변경할 수 있습니다.

# What a screen reader hears for a binder row that is a story bible entry: its icon
# says so on screen, and this says it aloud. The second form keeps the row's label.
binder-row-story-bible-entry = 설정집 항목
binder-row-story-bible-entry-with-label = 설정집 항목, { $label }

## Insert a name: the story bible's names in a small list at the caret. See
## `story_bible::name_picker`.
name-picker-menu-row = 이름 삽입…
shortcut-name-story-bible-insert-name = 설정집에서 이름 삽입
name-picker-title = 이름 삽입
name-picker-field = 삽입할 이름
name-picker-placeholder = 이름의 일부를 입력하세요
name-picker-alias-of = { $entry }의 다른 이름
name-picker-in-italics = 기울임꼴로 쓰는 이름
name-picker-alias-of-in-italics = { $entry }의 다른 이름, 기울임꼴로 쓰는 이름
name-picker-row-label = { $name }, { $detail }
name-picker-row = { $name }, { $total }개 중 { $position }번째
name-picker-row-detail = { $name }, { $detail }, { $total }개 중 { $position }번째
name-picker-no-match = 검색에 맞는 이름이 없습니다.
name-picker-empty = 설정집에 아직 이름이 없습니다. 본문에서 이름을 선택하고 노트로 추가를 고르거나, 문서 트리에서 설정집 항목을 추가하세요.
# What a screen reader hears when the rest of a story bible name is suggested after
# the caret: the whole name, and how to take it.
name-suggestion-announcement = 제안: { $name }. 받아들이려면 Tab 키를 누르세요.
