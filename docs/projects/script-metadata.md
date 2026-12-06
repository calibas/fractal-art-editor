# Script metadata: who owns what

Status: **decided 2026-12-05; this app's step built on branch
`script-meta`, unmerged** (its interfaces: "What step 1 gives the
others" below); **ffapi's built** (its `d4fdefd`, migration 132: the
source read on every write, overrides kept apart); ffbrowser's not
started. For the three sessions
(this app, ffapi, ffbrowser). §1-3 are the read-only survey of all three
repos at their HEADs that day (file references are to those); §4 the
user's decisions, §5 the plan, §6 the questions answered, §7 the bugs found.

**The rule: a `.rhai` file is the whole script.** Its name, title,
description, credit and everything else about what it is live in the
file, so a local script needs nothing beside it and a shared file carries
everything. The metadata is parsed from the source when it is uploaded;
the online Catalog adds only what the catalog owns, and can override the
title, description and authors afterwards.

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

## 4. Decisions (the user, 2026-12-05)

- **D1. Description:** set in the source, so a local script needs
  nothing extra; **editable online as an override**.
- **D2. Authors:** the same as D1.
- **D3. The handle (`name`):** the script's own.
- **D4. The browser's metadata fields:** editable (they edit the
  source).
- **D5. Curated rows:** admin edits of the title and description are
  catalog overrides (their source is frozen by its hash).
- **D6. Server-side parsing:** yes, the API parses the metadata from the
  source when a script is saved -- **with a purpose-built reader, no
  script language on the server** (no interpreter, not even Rhai's
  parser: a crafted source must not be able to reach a general-purpose
  parser's bugs or overflow a server thread's stack).

## 5. The plan

### What lives where

| Field | The source | The catalog |
|---|---|---|
| id (GPU) | `INFO.id` | the row's id equals it for a user's script (curated copies: §3.4) |
| kind | the functions it defines; CPU: `script()`'s 2nd argument | parsed, never sent |
| handle | `INFO.name` | parsed; unique per owner |
| title | `INFO.title`; CPU: `script("Name")` | parsed as `display_name`; **override** |
| description | `INFO.description`, else the `///` block; CPU: the header comment | parsed; **override** |
| authors | `INFO.authors` (a list) or `INFO.author` | parsed; **override** |
| category | `INFO.category` | parsed |
| flags | CPU: `script()`'s 3rd argument | parsed |
| parameters | `PARAMS` | from the uploading client's compile (needs the engine: below) |
| visibility, licence, curation, museum | none | the catalog's own |

- **`INFO.name` for every kind.** Today only a variation may carry it
  (its `vary` lookup name, and its id when it has none). It becomes every
  script's handle, and a variation's handle is its lookup name too: one
  name. Spelled as an identifier, `[a-z0-9_]`, at most 64 (the curated
  name rule, which already refuses `-` for variations and effects).
  Absent, the handle is a slug of the title (this app: the file stem).
- **`INFO.authors`**, a list, beside the one-string `INFO.author`.
- **CPU scripts get an `INFO` map too** (a plain constant, which their
  engine ignores), for `name`, `title`, `description`, `authors`; their
  `script()` call and header comment stay the fallbacks, so every
  existing script still reads.

### One reader: a crate both sides build

`crates/script-meta` in this repository: **no script engine and no Rhai**
-- serde only. A small reader that understands just what metadata
needs, and refuses everything else:

- a tokenizer for Rhai's strings (plain, raw, back-ticked), comments
  (line, block, `///` doc) and brackets -- nothing more;
- the top-level `const INFO = #{ ... };` literal: string, number, bool,
  list and map values (a locale map is a map), any other value skipped
  by bracket matching and reported as not metadata;
- the top-level `fn name(` declarations, which decide the kind, and a
  track's `TARGETS` constant;
- a CPU script's top-level `script("Name", "kind", [flags])` call and its
  header comment.

It walks with an explicit stack (no recursion, a fixed nesting limit),
works on the source's bytes once, and is fuzzed.

```text
script_meta::read(source) -> Result<Meta, Problem>
Meta { kind, id, name, title: Label, description, authors: [..],
       category, flags: [..], version }
```

- **One rule.** This app reads metadata through it too: the engine's
  `rhai::kind_of`, `animation::script::looks_like_track`, CPU
  `script/library.rs` `declared` and the `INFO` label readers
  (`source_labels`, `info_string` for these keys) call the crate. A test
  runs the crate and the Rhai parse tree over every shipped script, twin,
  example and test source and requires the same answers, so the reader
  and the engine cannot drift.
- `version` is `scripted::version_of`, the content hash ffapi already
  computes the same way for curated rows.
- **Parameters stay out.** A GPU script's are found by compiling it, a
  generator's by running it -- neither belongs on the server. The clients
  compile before they save, as now, and send what their compile
  reported.
- ffapi gets the crate as it gets the contract: `release.py sync-api`
  copies it into `ffapi/vendor/script-meta/` (ffapi is built on the
  server from its own repository), and a check fails when the copy is
  stale. Its only dependency is serde, which ffapi has.

### This app

1. The crate, the engine's kind, id and label readers moved onto it,
   and the agreement test against the Rhai parse tree.
2. Lowering accepts `name` and `authors` in every kind's `INFO`; CPU
   scripts may carry an `INFO`.
3. Publish (`api::entries::create_request`, `api::sync::script_to_create_request`)
   and the library scan read the crate's `Meta`.
4. The modules' `compile` reports `meta` beside `parameters`; a new
   `set_info(source, key, value)` rewrites one `INFO` field (adding the
   map if there is none), for the browser's fields (D4).
5. The Catalog shows an online script's overrides where it shows its
   title and description. ffapi serves the effective values in the
   fields it always had and names the overridden ones (`overridden`), so
   the rows show them already; the info pane says which fields the
   catalog overrides, and that a copy opened carries the file's
   (`ScriptListItem::overridden`, `catalog.script_overridden`). Built
   2026-12-06.

Steps 1-4 built 2026-12-05 (branch `script-meta`, `PR.md`). The handle
rule is a variation name's (lowercase letters, digits and `_`, starting
with a letter, at most 48), not the `[a-z0-9_]{1,64}` first written
here: one rule, already the variations'.

### What step 1 gives the others

- **The crate**, `crates/script-meta` (no dependencies):
  - `script_meta::read(source) -> Result<Meta, Problem>`, `Meta { kind:
    Option<Kind>, id, name, title: Option<Label>, description:
    Option<Label>, authors: Vec<String>, category, script_name, flags,
    info: Option<Value>, functions, has_targets }`; `Kind::wire()` the
    API's spellings, `Kind::is_cpu()`; `Label::resolve_in("en")` the
    plain text (or English) of a label.
  - `script_meta::check_name(name) -> Result<(), String>`: the handle rule.
  - `script_meta::MAX_SOURCE` (1 MiB; above it `Problem::TooLong`).
  - For ffapi: `release.py sync-api` copies it to `vendor/script-meta/`
    (a path dependency there: `script-meta = { path = "vendor/script-meta" }`);
    `preflight` fails while the copy is stale. Commit the copy in ffapi.
- **The modules** (wasm/render and wasm/script):
  - `compile(kind, source)` reports `meta`: `{ kind, id, name, title,
    description, authors, category, flags }`, a label a string or `{
    locale: text }`, what the source does not say `null` or empty.
    Compile with `kind` `""` and the source decides.
  - `set_info(source, key, value_json) -> string`: `key` one of `name`,
    `title`, `description`, `authors`, `author`, `id`, `category`;
    `value_json` a string, a list of strings, an object of locale to
    string, or `null` to remove the field. The rest of the source is
    left as written; a source without `INFO` gets one after its header
    comments. Throws for a value it cannot write or a handle that is not
    one.

### ffapi

1. On create and update, read the source with the crate: `kind`, `id`,
   `name`, `display_name`, `description`, `authors`, `category`, `flags`
   come from it. A source that does not parse, or whose kind is unknown,
   is refused. A GPU kind's `INFO.id` must be a UUID (no more substring
   test); the request's `id` field goes away.
2. For older clients, the request's `name` and `display_name` remain
   fallbacks where the source declares none (0.5 published only CPU
   scripts, without `INFO`).
3. **Overrides:** nullable `display_name_override`, `description_override`,
   `authors_override`. The owner's PATCH and an admin's curated edit write
   them; a new upload refreshes the parsed values and keeps the overrides.
   Responses carry the effective value (override, else parsed) in the
   fields they have now, and say which are overridden.
4. Fork and admin curate copy `parameters` and `category`; script
   descriptions go through `markdown::check`; `authors` gets a cap.

### ffbrowser

1. The Rhai Editor and `ScriptForm`: the name, title, description and
   authors fields edit `INFO` in the source through `set_info` (D4); the
   kind is read-only, from the compile's `meta` (compile with an empty
   kind, so the source decides).
2. The script's page: "Edit details" writes overrides (D1, D2, D5).
3. A save sends the source, visibility, licence and the compile's
   parameters; the server parses the rest.
4. The bugs in §7.

### Order

This app first (the crate, `meta`, `set_info`), then ffapi (the parse,
overrides), then ffbrowser. Before 0.6 ships, since 0.6 is the first
release in which the new kinds and the browser's editor reach users.

## 6. Answered (the user, 2026-12-05)

- **Q1. A download of an overridden script:** the source as stored -- a
  curated copy keeps its hash, so it is still known as curated.
- **Q2. Who may override:** the owner and admins.
- **Q3. `INFO.name`:** one name -- a variation's handle is its `vary`
  name. Renaming a variation changes the name configs call it by, as
  renaming its file does today.

## 7. Found along the way (bugs, each for its repo)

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
