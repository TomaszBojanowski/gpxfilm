# Data built into the engine

`countries.json.gz`: the borders of countries from Natural Earth,
`ne_50m_admin_0_countries` (1:50m, version 5), in the public domain
(<https://www.naturalearthdata.com/about/terms-of-use/>). From
<https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_50m_admin_0_countries.geojson>,
cut down to a list of countries, each with its `code` (`ISO_A2_EH`, or
`ISO_A2`), `name_en`, `name_pl`, `label`: the place for its name on a map
(`LABEL_X`, `LABEL_Y`), and `borders`: the outer ring of each of its
polygons. Places are pairs of longitude and latitude rounded to 0.00001°.

`fonts/BigShouldersDisplay-800.ttf`: Big Shoulders Display, weight 800, for
the title and the numbers; `fonts/Figtree-400.ttf` and
`fonts/Figtree-600.ttf`: Figtree, weights 400 and 600, for other texts.
Both from Google Fonts, under the SIL Open Font License 1.1, whose text is
next to them (`fonts/OFL-BigShouldersDisplay.txt`, `fonts/OFL-Figtree.txt`).
