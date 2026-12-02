# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

tags-preset-basic = Baza
tags-preset-scifi = Sciencfikcio
tags-preset-fantasy = Fantazio
tags-preset-mystery = Mistero
tags-preset-historical = Historia
tags-preset-needs-research = bezonas esploron
tags-preset-continuity-check = kontroli kontinuecon
tags-preset-plot-point = intriga turnopunkto
tags-preset-character = rolulo
tags-preset-place = loko
tags-preset-item = objekto
tags-preset-vessel = ŝipo
tags-preset-planet = planedo
tags-preset-organization = organizaĵo
tags-preset-creature = estaĵo
tags-preset-faction = frakcio
tags-preset-artifact = artefakto
tags-preset-realm = regno
tags-preset-magic-system = magia sistemo
tags-preset-suspect = suspektato
tags-preset-victim = viktimo
tags-preset-clue = indico
tags-preset-red-herring = falsa spuro
tags-preset-historical-figure = historia persono
tags-preset-source = fonto
tags-preset-period-detail = epoka detalo
tags-pill-list = Etikedoj
tags-pill-add = Aldoni etikedon
tags-none-yet = Sen etikedoj
tags-pick-list = Elekteblaj etikedoj
tags-pill-remove = Forigi { $name }
tags-pill-filter-placeholder = Filtri aŭ nomi novan etikedon
tags-pill-no-match = Neniu etikedo kongruas
tags-pill-create = Krei «{ $name }»
tags-pill-create-failed = Ne eblis krei «{ $name }»
tags-pill-new-discoverable = Etikedo por trovi en la teksto
tags-pill-new-discoverable-hint = Eroj kun ĉi tiu etikedo estas serĉataj en via teksto por plenigi la rolularon.
tags-alias-list = Ankaŭ nomata
tags-alias-add = Aldoni alian nomon
tags-alias-remove = Forigi { $name }
tags-alias-placeholder = Alia nomo, poste Enter
tags-alias-hint = Nomoj, per kiuj tio aperas en via teksto, krom ĝia titolo.
tags-alias-collision = { $name } jam uzas ĉi tiun nomon.
settings-page-tags = Etikedoj
settings-tags-desc = Etikedoj markas la erojn en via kolektujo. Etikedo kun Trovi en la teksto ankaŭ igas Skribiston serĉi la nomojn de tiu ero en via teksto.
settings-tags-add = Aldoni etikedon
settings-tags-add-placeholder = Nomo de nova etikedo
settings-tags-added = Aldonita: «{ $name }»
settings-tags-duplicate = «{ $name }» jam ekzistas
settings-tags-filter = Filtri etikedojn
settings-tags-count = { $n ->
    [one] 1 etikedo
   *[other] { $n } etikedoj
}
settings-tags-details-placeholder = Signifo de ĉi tiu etikedo
settings-tags-name-label = Nomo de etikedo
settings-tags-discoverable = Trovi en la teksto
settings-tags-write-in-italics = Skribi kursive
# Read by a screen reader on the "Write in italics" switch, which stays dimmed while
# "Find in prose" is off on the same tag.
settings-tags-write-in-italics-needs-find = Funkcias nur dum «Trovi en la teksto» estas ŝaltita.
settings-tags-creates-in = Loko por novaj notoj
settings-tags-creates-in-unset = Demandi la unuan fojon
settings-tags-creates-in-untitled = Sentitola dosierujo
settings-tags-creates-in-trashed = { $name } (en la rubujo)
settings-tags-template = Komenca ŝablono
settings-tags-template-unset = Malplena noto
settings-tags-delete = Forigi { $name }
settings-tags-deleted = «{ $name }» forigita de ĉiuj eroj
settings-tags-empty = Ankoraŭ neniuj etikedoj.
settings-tags-apply-preset = Apliki antaŭagordon…
settings-tags-preset-applied = Aldonitaj: { $added }; jam ĉeestantaj: { $skipped }
settings-tags-csv-filter = CSV-dosieroj
settings-tags-import = Importi…
settings-tags-export = Eksporti…
settings-tags-imported = Importitaj: { $added }; preterlasitaj: { $skipped }
settings-tags-exported = { $n ->
    [one] 1 etikedo eksportita
   *[other] { $n } etikedoj eksportitaj
}
tags-chip-more = { $n ->
    [one] 1 plia etikedo
   *[other] { $n } pliaj etikedoj
}
cast-section = Rolularo
cast-add = Aldoni al la rolularo…
cast-add-filter-placeholder = Filtri la rakontan gvidilon…
cast-add-empty = Neniuj aldoneblaj eroj de la rakonta gvidilo
cast-pin = Aldoni { $name } al la rolularo
cast-unpin = Forigi { $name } el la rolularo
cast-empty = Ankoraŭ neniu fiksita. Aldonu eron aŭ akceptu proponon
cast-unresolved = Ne plu en la rakonta gvidilo
mentions-confirm = Aldoni al la rolularo de { $name }
mentions-confirm-button = Aldoni al la rolularo
mentions-hit-count = { $n ->
    [one] unufoje
   *[other] { $n } fojojn
}
mentions-point-of-view-badge = Vidpunkto
mentions-point-of-view-badge-tooltip = Mane elektita kiel vidpunkto ĉi tie, ne detektita en la teksto.
mentions-roster = Rolularo
mentions-pin = Aldoni { $name } al la rolularo
pov-section = Vidpunkto
pov-empty = Neniu vidpunkto elektita
pov-add = Elekti vidpunkton…
pov-multiple = Ĉi tiu sceno havas du vidpunktojn.
pov-remove = Forigi { $name } kiel vidpunkton
pov-unresolved = Vidpunkto estis fiksita ĉi tie, sed tiu ero ne plu ekzistas aŭ perdis sian etikedon de rakonta gvidilo.
books-section = Apartenas al
books-empty = Ankoraŭ ne apartenas al libro
books-add = Aldoni al libro…
books-remove = Forigi el { $name }
books-apply-to-children = Apliki apartenon al enhavitaj eroj
note-details-name-placeholder = Nomo…
note-details-tags = Etikedoj
note-details-aliases = Aliaj nomoj
note-details-books = Apartenas al
note-details-books-empty = Ankoraŭ ne apartenas al Libro
note-details-links = Ligiloj
note-details-links-empty = Ankoraŭ neniuj ligiloj. Aldonu unu al alia ero de via rakonta gvidilo.
note-details-links-add = Ligi al noto…
note-details-pov = Vidpunkto
note-details-pov-empty = Neniu vidpunkto elektita
note-details-pov-unresolved = Vidpunkto estis fiksita ĉi tie, sed tiu ero ne plu ekzistas aŭ perdis sian etikedon de rakonta gvidilo.
note-details-pov-multiple = Ĉi tiu noto havas du vidpunktojn.
note-details-backlinks = Aperas en la manuskripto
note-details-backlinks-empty = Ankoraŭ nenio. Kiam ĉi tiu nomo aperos en via teksto, ĝi montriĝos ĉi tie.
note-details-backlinks-outside = Ekster la libroj
note-details-backlinks-confirm-all = Aldoni al ĉiuj rolularoj
note-details-backlinks-confirm-all-tooltip = Aldoni ĉi tiun eron al la rolularo de ĉiu montrata dokumento, kiu ankoraŭ ne konfirmis ĝin
note-details-untitled-document = Sentitola
note-in-prose-mentions = { $n ->
    [one] 1 mencio en viaj konfirmitaj scenoj
   *[other] { $n } mencioj en viaj konfirmitaj scenoj
}
note-in-prose-mentions-viewpoint = { $n ->
    [one] 1 mencio en la scenoj laŭ ĝia vidpunkto
   *[other] { $n } mencioj en la scenoj laŭ ĝia vidpunkto
}
note-in-prose-review-suggestions = { $n ->
    [one] Kontroli 1 proponitan scenon en «Detaloj»
   *[other] Kontroli { $n } proponitajn scenojn en «Detaloj»
}
note-in-prose-review-suggestions-tooltip = Scenoj de ĉi tiu Libro, kiuj nomas ĉi tiun eron, sed ne havas ĝin en sia rolularo. «Detaloj» montras, kion ĉiu diras, kaj ebligas aldoni la eron al ĝia rolularo
note-in-prose-mention-at = { $current } el { $total }
note-in-prose-mention-previous = Antaŭa mencio
note-in-prose-mention-next = Sekva mencio
