# Script metadata: who owns what

Status: **inventory and proposal, nothing built** (2026-12-05). For the
three sessions (this app, ffapi, ffbrowser) and the user's decisions
(§5). Read-only survey of all three repos at their HEADs that day; file
references are to those.

A user-written Rhai script carries metadata in two places: in its source
(the `INFO` map of a GPU script, the `script("Name", "kind", [flags])`
call and header comment of a CPU one), and beside it (the browser's
form, the API's columns, this app's `_links.json`). Today the three
repos split that differently, and nothing reconciles the two places.

## 1. The short version

- **This app derives everything from the source.** It has no metadata
  form: Publish sends `name` = the file stem, `display_name` =
  `INFO.title` (in English), `description` and `authors` from `INFO` or
  the `///` doc block, `id` = `INFO.id`, `parameters` from `PARAMS`
  (`api/entries.rs` `create_request`; CPU scripts `api/sync.rs`
  `script_to_create_request`). On load and on every library scan it
  re-reads the source; nothing the server returns is kept but the link
  (`cloud_id`, revision, owner, `from_others`, `plugin`).
- **The browser asks for it in forms.** The Rhai Editor page asks for
  kind, name and display name; My Scripts' `ScriptForm` also for
  description, licence, visibility, flags and authors. From the source
  it reads only `INFO.id` and `INFO.category` (`src/lib/rhaiInfo.ts`).
  `INFO.title` is never shown.
- **ffapi never parses Rhai.** It stores every field as sent. Its only
  look at the source: `validate_id`, a substring test that the id
  appears anywhere in it (`routes/scripts.rs:94-105`), and the content
  hash for curation (`content_hash.rs:40`, CRLF folded). Its own
  comments call the source authoritative and the columns a cache
  (`migrations/083:23-27`, `models/script.rs:253`).
- **The module's compile already reports `kind` and `title`**
  (`storage/library.rs` `Checked::to_json`: `ok, kind, title, errors,
  warnings, parameters, category?`). The browser uses `parameters`,
  `category` and `errors`, not `kind` or `title`.

## 2. The fields

Kinds: CPU = `generator`, `modifier`, `library` (no `INFO`; the
`script()` call). GPU = `formula`, `coloring`, `field`,
`field_coloring`, `solid`, `variation`, `effect`, `sim_model`,
`sim_coloring`, `track` (an `INFO` map). Same list in all three repos
(`storage/library.rs` `Kind`, ffapi `ScriptKind`, ffbrowser
`CREATABLE_SCRIPT_KINDS` less `track`).

| Field | In the source | This app | ffapi | ffbrowser |
|---|---|---|---|---|
| **id** (GPU) | `INFO.id`, a UUID | minted on Use/Save/Publish (`scripted::mint_id`); registry and config keys are `u<id>_<hash8>` | required for GPU, refused for CPU; checked by substring only; a PK across all users, first publisher owns it, never reused (tombstones) | minted on save if `INFO` has none or holds a taken one (`sourceToSave`); sent as `id` on create (`idToSave`) |
| **kind** | not in `INFO`: the functions the source defines (`lang::rhai::kind_of`; a track by `TARGETS` + `fn value`); CPU: `script()`'s 2nd argument | derived; compile refuses a requested kind the functions contradict | stored as sent; a PUT may change it within the GPU or CPU class, same source | a select, the user's pick; "Save with problems" saves a kind the source contradicts |
| **title / display_name** | `INFO.title` (string or locale map); CPU: `script("Name")` | shown everywhere from the source; Publish sends its English | `display_name`, required, as sent, never compared; editable by PATCH and on curated rows | a form field; copies keep the original's; shown everywhere |
| **name** (handle) | none. (`INFO.name` exists only for variations: the `vary` lookup name, a different thing) | the file stem | required, unique per owner (case-sensitive); reserved stems refused (case-insensitive); a curated row's becomes its canonical name | a form field; copies get `<name>_copy` |
| **description** | `INFO.description`, else the `///` block; CPU: header comment | derived | as sent; ≤4096; *not* run through `markdown::check` (every other item type is) | My Scripts form field; the Rhai Editor neither shows nor sends it (a copy drops it) |
| **authors** (credit) | `INFO.author`, one string, else the doc block's authors | sent as **one** element, ", "-joined; CPU sends none | as sent, unvalidated (no count or length cap) | My Scripts form field, typed by hand; Rhai Editor drops it |
| **category** | variation: `INFO.category` (its picker group); effect: `INFO.category` density/color | effect's reported by compile; a variation's never sent | effect stage only; refused on other kinds; a PUT without it clears it | `categoryToSave` (compile's, else `INFO.category == "density"`) |
| **flags** | CPU: `script()`'s 3rd argument; GPU: none | CPU sends them; GPU sends `[]` | as sent, open vocabulary, ≤16 | My Scripts form field, typed by hand |
| **parameters** | `PARAMS` | `library::api_parameters` | as sent; a PUT without them clears them; dropped by fork and admin curate | from the compile; a forced save sends none (clears them) |
| **licence** | none | none (not modelled) | `copyright` default, 4 values | My Scripts form field |
| **visibility** | none | which Publish button | private default | form field (Rhai Editor: private on create) |
| **version** | the content | `scripted::version_of` (SHA-256, CRLF folded) in keys | `revision` (write counter); `content_hash` for curated rows only; a second hash, `script_snapshot_hash` (`'s'`+source, unfolded), for museum pins | `revision` |
| **engine hints** | `INFO` per kind: `center`, `magn`, `maxiter`, `angle`, `cycle`, `coloring`, `radius`, `dt`, `presets`, `emits`, `phase`, ... (validated in lowering, `lang/rhai.rs:1575-1886`) | read by the engines | never | never |

## 3. Where they disagree today

1. **The title, in five versions.** The compile's (current locale, or a
   kind default such as "Formula"; `null` for CPU scripts, "Script" for
   an untitled track), Publish's (English, else the stem), the
   library's (current locale, else the stem), the registry's (frozen at
   compile time), a curated twin's (the catalog table). And the
   server's `display_name`, which the browser shows and this app
   ignores.
2. **Kind.** The browser's select against the source's functions;
   ffapi lets a PUT change kind within a class; this app's adopt routes
   on the server's `kind` (default `generator`) while everything else
   re-derives it.
3. **Name.** The server's `name`, the local file stem (a rename changes
   the next Update's `name`), and a variation's unrelated `INFO.name`.
4. **Id.** Only a substring check binds `id` to the source (a comment
   would pass). **A curated row's id never matches its `INFO.id`**:
   curating copies the row under a fresh UUID (the original keeps the
   id; ids are global), and the seeding sync inserts without one
   (`repositories/curated.rs:407-419`, `curated_import.rs:314-337`).
   Configs pin curated code by name and hash, so this works, but two
   ffapi docs still say a GPU script is stored under its `INFO.id`.
5. **Category.** A variation's never reaches the API; the effect stage
   is the only category column.
6. **Authors.** One string in the source, a list on the server, sent as
   a one-element list by this app, typed by hand in the browser.
7. **Description.** Derived here; typed in the browser; dropped by the
   Rhai Editor's copy.
8. **Parameters and category on writes.** Absent on a PUT clears them;
   fork and admin curate drop them; the sync keeps them.

## 4. Proposal

The source is already authoritative everywhere in principle (ffapi's
own comments, the browser's `ScriptResponse` comment, this app's
practice). The proposal makes that literal: **what the script is lives
in the source and is derived by one implementation; what the catalog
does with it lives in the catalog.** It agrees with the browser
session's proposal, with one correction: the kind is not an `INFO`
field but the source's functions.

**The source owns** (derived, never typed beside it):
`id`, `kind`, `title` (→ `display_name`), `description`, `authors`
(credit), `category`, `flags` (CPU), `parameters`, and the engine hints.

**The catalog owns** (no place in the source): `name` (the per-owner
handle), `visibility`, `licence`, and everything curation, moderation
and the museum add (canonical name, credit override, featured, pins).

**One deriver.** The engine library (this repo) reports the derived
metadata as part of the compile, which both clients already call:

```text
compile(kind_or_empty, source) -> {
  ok, errors, warnings,
  meta: { kind, id, title: {en, ...}, description, authors: [..],
          category, flags: [..], parameters: [..], version }
}
```

- Passing an empty kind lets the source decide (the compile already
  supports it; the browser always passes the select's).
- This app's Publish and the browser's save both send exactly `meta`'s
  fields: there is then one derivation, not three.
- The browser's form keeps `name`, visibility and licence; title,
  description and authors become either read-only (shown from `meta`)
  or editors that rewrite `INFO` in the source, as `withInfoId` already
  does for the id (D4). Kind becomes read-only.
- `INFO.author` grows a list form (`authors: ["A", "B"]`), so credit is
  not squeezed into one string.

**ffapi** keeps storing the derived fields (they are what lists, search
and sorting read), as a cache of the source:
- `validate_id` checks `INFO.id` itself (a small `INFO` literal parse,
  as the browser's `infoString`), not a substring.
- A PUT that changes `kind` is accepted only as part of a source change
  (the client derives it); `script_kind_class_change` stays.
- Fork and admin curate copy `parameters` and `category`.
- Script descriptions go through `markdown::check` like every other
  item's; `authors` gets a cap.
- It need not parse Rhai: the clients send what the one deriver said.
  (Deriving server-side, through the engine library or its WASI module,
  is possible later; D6.)

## 5. Decisions for the user

- **D1. Description: source or catalog?** Recommended: the source
  (`INFO.description` / the doc block), as this app already does; the
  web form edits it in `INFO` (D4). Against: a long Markdown description
  in a Rhai string is awkward; the doc block mitigates that.
- **D2. Authors: source or catalog?** Recommended: the source, as
  credit (`INFO.author` or `authors`); the uploader is the row's owner.
- **D3. The handle (`name`).** Recommended: a catalog field, defaulting
  on create to a slug of the title (this app: the file stem). Not
  `INFO.name`, which is a variation's lookup name.
- **D4. The browser's title/description/authors fields:** read-only
  from `meta`, or editors that rewrite `INFO`? Recommended: editors
  (the module gets a `set_info(source, key, value)` beside `compile`),
  so a web user can retitle without touching code; read-only is the
  smaller first step.
- **D5. Curated rows.** Their source is frozen (by hash), yet admins
  edit `display_name` and `description`. Recommended: keep those as
  explicit catalog overrides on curated rows only (named so), shown
  over the source's.
- **D6. Server-side derivation.** Recommended: not now; trust the
  clients' `meta` (the source stays authoritative on every read).

## 6. Found along the way (bugs, each for its repo)

**ffbrowser**
- The Rhai Editor's draft (`ffbrowser:rhai-draft:<id>`) does not store
  the saved script's id: after a save and a reload, the next save
  creates a second script, and for a GPU kind gets
  `409 script_id_taken` (its source carries the first copy's id).
- AdminMenu `DetailsBlock` starts its "Display name" field from the
  script's stem (`name`), not its `display_name`; saving it as shown
  would overwrite the display name with the stem.
- A copy made in the Rhai Editor drops the original's description,
  licence, flags and authors (the create sends none).
- `ScriptForm` (My Scripts) has no `taken` list: a pasted source
  carrying another script's `INFO.id` gets `409 script_id_taken`.

**ffapi**
- `MAX_DISPLAY_NAME_LEN` (64) is unused; display names are capped at 128.
- `/types` script rows never get a `display_name` (only `description`
  is joined).
- Docs stale against the code: `BROWSER_APP_0.6.md:252` (curated GPU
  rows are not stored under `INFO.id`), `api-shared-resources*.md`
  (caps, closed flag set, kinds, routes), `BROWSER_APP_INTEGRATION.md`
  (`owner_display_name`, `version`), migration 131's header ("its name";
  it edits the display name).

**This app**
- The compile reports `title: null` for CPU scripts, though they
  declare `script("Name")`.
- `ScriptResponse.display_name`'s doc (`api/types.rs`) says it comes
  from `script("…")`; for entries it is `INFO.title`.
- `Link.plugin`'s doc names `load_plugins`, which no longer exists.
- A renamed file keeps its link, so the next Update renames the server
  copy too, and `Link.owner` goes stale.
