# Open Graph images

> **Archived 2026-11-30** -- built and merged, here (PR #185) and in ffapi (branch `og-images`, migration 129); the images are uploaded (`export_previews --og`).

Planned 2026-11-29, branch `og-images` here and in ffapi. ffbrowser's E11
and ffapi's F7 (its `docs/editor-requests-live-previews.md` and
`docs/ffapi-requests-previews-and-pages.md`): Facebook, Discord and
LinkedIn show a large card at about 1.91:1, and only 512² squares exist,
so the server pages offer Twitter's small `summary` card. The desktop
preview exporter renders a 1200×630 variant of each picture, ffapi stores
it beside the preview, and the pages use it for `og:image` and a
`summary_large_image` card.

## 1. Which pictures

Everything `export_previews` renders: every built-in (formulas,
colourings, fields, solids, simulation models and colourings, variations,
effects, generators, modifiers) and every curated item that has a preview
(the presets as `fractal/<name>`, the shipped scripts).

Defaults, which the user can overrule:
- **A user's own fractal** keeps the 512 square and the small card. Its
  thumbnail comes from the app on save, and a second render there is a
  separate change.
- **A blog post** keeps its cover image as its `og:image`.
- **No text on the image.** The card shows the title and the description
  itself.

## 2. The framing, checked per kind (2026-11-29)

Rendered with the preview recipe at 1200×630 (`export_previews --og
--out output/og-check`, a sample of every kind) and looked at:

- **Escape formulas, colourings, fields, effects, generators, modifiers,
  2D flames.** A flame's and an escape picture's view is set by its
  height, so the wider frame shows more of the plane sideways. All fill
  the card.
- **Solids, 3D flames, terrains, variations.** The subject is centred at
  the same scale as in the square, with more background around it. They
  read well as a card.
- **Simulations: fixed.** A preview's grid is a fixed square, so the
  card came out as a square between black bars. The OG config widens a
  fixed grid to the card's shape at the same cell size: its rows are
  kept and the columns go about 1.9 times. The picture is a wider field
  of the same model, as the other kinds show more of their plane. (A
  curated simulation's run at a wider grid is another run of the same
  model and parameters.)

## 3. This repository

- `renderer::render_preview_sized_async(config, w, h)`: a preview at any
  size, at the thumbnail's sample density.
- `export_previews --og`: an Open Graph image beside each picture
  (`<kind>/<name>.og.jpg`, JPEG quality 88), from the same config, named
  in `index.json` as `og`. A current picture gets its image without its
  square being rendered again.
- `--upload` PUTs it after the picture and the config, under the same
  `source_hash`. It sends an image the server lacks or holds under
  another hash; a server without the route is said once.

**Built 2026-11-29.** A run over the whole set (`export_previews --og`
into `output/server-previews`): 898 images, 105 MB of JPEGs (about 118 KB
each).
- An image counts as blank by the square's measure, lit pixels against
  512²: by the card's own area, seven thin-line variations read as blank.
- `variation/q_ode`'s image is under even that, so its page keeps the
  small card.
- A random sample of 40 was looked at: they fill or centre as the per-kind
  check found.

## 4. ffapi

- **Migration 129**: `previews.og_path` and `og_source_hash`.
- **`PUT /admin/previews/{kind}/{name}/og?source_hash=`**: a JPEG or PNG
  of exactly 1200×630, re-encoded on the way in, as the previews are.
  Stored beside the preview's file, and served only while its hash is
  the picture's, as the config is.
- **`GET /previews/{kind}/{name}/og`**: immutable at the versioned URL,
  five minutes otherwise.
- **The admin list** gains `has_og`. Deleting a preview deletes its image.
- **The pages**: where the page's picture has an image, `og:image` is
  that image, with `og:image:width` and `og:image:height`, and the
  Twitter card is `summary_large_image`; otherwise as now. A curated
  fractal whose own thumbnail is its picture still takes its preview's
  image when there is one.

## 5. Tests

- Here: an OG config widens a fixed simulation grid and leaves every other
  kind as it is; `--og` writes the image and names it in the index.
- ffapi: upload, served, refused at another size; stale hash not served;
  the page head carries the large card with an image and the small one
  without; delete removes it.

**Built 2026-11-29** on ffapi branch `og-images`, as above: migration
129, the routes, `has_og`, the pages' large card. Its whole suite passes;
`previews_access::a_preview_carries_its_open_graph_image` checks the page
through a curated fractal.

## 6. Steps

1. This repository: the render, `--og`, the upload.
2. ffapi: migration, routes, pages.
3. A full `export_previews --og --upload` run against the local ffapi,
   after both branches build.
