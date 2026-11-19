# oh! Presenter web

The web edition of oh! Presenter: songs, bible passages, texts and pictures on a projector,
in the browser. It is a separate program (Rust + WebAssembly, an offline PWA) that shares the
desktop program's data model, bible import and search and song formats (`../src/model.rs`,
`../src/bible.rs`, `../src/song_formats.rs`), so services, songs and bibles behave the same
and `.ohsvc` service files open in both.

* **Service**: songs, bible passages, texts and pictures; slides as thumbnails, the live slide,
  live mode, blank, freeze, alerts running across the output. A song shows its parts as rows and
  its columns side by side (as in the desktop program): a click on a part's code selects its
  slide, a click on a text selects that cell, **Shift+E** (*Edit cell*) lets you type into it
  (Esc: done) when the song is saved in the library and not changed unsaved in the Songs tab
  (the library song changes too), **Shift+C** (*Copy cell*) copies its text; the *Add:* buttons
  add rows. Two rows with the same name (e.g. two *V1* rows) are told apart: the selected / live
  highlight and the selected cell go to the very row shown, and the row scrolls into view. A song
  item with its own background picture shows it softly blurred behind its rows.
* **Bible items in the Service tab** (as in the desktop program): instead of the slide pictures,
  the translations of a language and the languages shown on the output, the item's own search (a
  reference opens its chapter, words list the verses found; nothing goes live), the verse shown
  now, and *Book* / *Chapter* / *Verse* lists. A click on a verse shows it live (live mode off:
  it is chosen, the live key shows it); a verse outside the passage is shown without changing the
  item, and the slide keys then go on through the book's verses. After a click into a list, type a
  book's first letters (the same letter again: the next book) or a chapter / verse number. A
  bible not read yet in this page is read in the background (a moment).
* **Lists follow the keyboard**: an entry of a list or drop-down list that gets the focus with Tab
  or the arrows is scrolled into view.
* **Files**: while a chosen file is opened or imported, the status bar says so (*Importing the
  bible …*). A file over 256 MiB (≈ 268 MB) is not read (the page's memory is limited): the page says so.
* **Output window**: *Output window* (or W) opens the projector output in a second browser
  window. Move it to the projector and double click it (or press F) for full screen. The slide
  keys work there too.
* **Songs**: a library with an editor (parts, order), import of OpenLyrics, ChordPro and plain
  text, export as OpenLyrics, pasting whole lyrics.
* **Bible**: import Zefania, OSIS, OpenSong XML or plain-text bibles; search by reference
  (`John 3:16-18`, `Jan 3,16`) or by words. *Search in:* limits the word search to a testament
  and / or a book; *Browse:* reads the bible chapter by chapter (book, chapter, ◀ ▶) — each in a
  frame of its own. *Add whole Bible* adds an item that opens at the chapter browsed and shows any
  verse of the bible from its lists (its title stays *Whole Bible (abbreviation)*). OpenLP
  `.sqlite` bibles import in the desktop program only.
* **Settings**: a button per section on the left (as in the desktop program): *General* (Czech /
  English, theme, live mode, number keys), *Text slides* (text and additional info: the bible
  reference and the song / text title are separate options), *Alerts*, *Bible*, *Slide marks &
  keyboard shortcuts* (also the fixed keys); where the data is kept below.
* **Data stays in the browser**: settings, songs and the service in local storage, bibles and
  pictures in IndexedDB (persistent storage is requested). *Save as file* downloads the service
  as `.ohsvc`; *Open…* opens one (also one saved by the desktop program).
* **Offline**: after the first visit the service worker serves the whole program from its cache.
  A new build is used from the next page load.

**Not in the web edition: the Slide designer.** Designs cannot be made or edited in the browser;
designs in a service saved by the desktop program are shown as they are. Videos are not played
either (a video in a service is a black slide with a note), and there is no command line.

## Keyboard shortcuts

The desktop program's keys that a browser or the system takes are one letter here; no key uses
Ctrl or Alt. They work when no text field is being typed into, and can be changed in Settings ›
Keyboard shortcuts.

| Action | Key | Desktop program |
| ------ | --- | --------------- |
| Next / previous slide (in a song or bible item: its cells / verses only, the item stays; a song: cell by cell in the order the rows are shown, each part once) | ↓ PgDn → / ↑ PgUp ← | the same |
| First / last slide (a song: its first / last cell) | Home / End | the same |
| Context menu of the item (focused in the list, else selected; also right click) | Shift+F10, Menu | the same |
| Next / previous item | N / Shift+N | Ctrl+↓ / Ctrl+↑ |
| Go to item number N (then type 1–2 digits; Enter = now, Esc = cancel) | J | J |
| Go live (Bible tab: the found verses) | Enter, G | Enter |
| Live mode | L | L |
| Blank / freeze | . / , | . / , |
| Output window | W | F5 |
| Output full screen (in the output window) | F, double click | F11 |
| Alert | T | F7 |
| Search (Service tab: the selected bible item's own search) | S | Ctrl+F |
| Add to service | A | Ctrl+Enter |
| Add the whole bible (Bible tab) | Shift+A | Ctrl+Shift+Enter |
| In a bible item's Book / Chapter / Verse list (after a click into it): go to a book / chapter / verse (Esc: done) | letters / digits | the same |
| Rename / remove item | F2 / Delete | F2 |
| Edit the selected cell of a song (Service tab) | Shift+E | Ctrl+E |
| Copy the selected cell's text (Service tab) | Shift+C (Ctrl+Shift+C where the browser allows it) | Ctrl+Shift+C |
| Tabs Service, Songs, Bible, Settings | Shift+1 … Shift+4 | Ctrl+1 … Ctrl+5 |
| Song parts / verse N (Service tab; a part sung several times: its first time, V1 → V2 → … in turn) | V C P B I E O / 1–9 | the same |

## Code agents (WebMCP)

There is no command line in the browser: the page itself offers its commands as tools, named
after the buttons like the desktop program's MCP tools (`next-slide`, `add-song`, `bible`,
`add-to-service`, `song-item`, `bible-item`, `show-tab` (also `section=` of Settings),
`set-setting`, …). In browsers with WebMCP (`navigator.modelContext`) they
are registered there; scripts and MCP bridges that drive the page can call
`await window.ohPresenter.call("bible", {action: "show", query: "John 3:16"})` and read
`window.ohPresenter.tools` (name, description, JSON schema of each).

## Build

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # the version in Cargo.toml
./build.sh                                          # writes the PWA to dist/
cargo test                                          # the tests run outside the browser
```

`wasm-opt` (binaryen) makes the download smaller when it is installed.

## Serve

`dist/` is static: any web server works (the output window and the service worker need
`http://localhost` or HTTPS).

Everything of the web edition except the web server configs lives in `/var/www/`:

| What | Where |
| ---- | ----- |
| The PWA (`dist/`) | `/var/www/oh-presenter-web/` |
| The Axum server (optional) | `/var/www/oh-presenter-web-server/oh-presenter-web-server` |
| nginx / Apache 2 config | `/etc/nginx/sites-available/`, `/etc/apache2/sites-available/` |

```sh
./build.sh
(cd server && cargo build --release)   # only for the Axum server
sudo ./install.sh                      # copies both to /var/www/
/var/www/oh-presenter-web-server/oh-presenter-web-server   # runs the server (as any user)
```

`install.sh` replaces `/var/www/oh-presenter-web/` with a fresh copy of `dist/`, so no files of
an older build stay behind; `OH_PRESENTER_WEB_ROOT` installs under another directory instead of
`/var/www`. The server binary goes next to the served directory, not into it, so it is never
downloadable; when it is not built, `install.sh` says so and installs only the PWA (with a
`CARGO_TARGET_DIR`, run it with `sudo -E`).

* **The included server** (Axum, `server/`): serves `/var/www/oh-presenter-web` and
  `/api/health`. `OH_PRESENTER_WEB_DIST` sets another directory (while developing:
  `OH_PRESENTER_WEB_DIST=dist cargo run --release --manifest-path server/Cargo.toml` in `web/`),
  `OH_PRESENTER_WEB_ADDR` the address (default `127.0.0.1:8080`).
* **nginx**: `nginx.conf` (serves `/var/www/oh-presenter-web`, `/api/` to the Axum server).
* **Apache 2**: `apache2.conf` (the same; needs `mod_proxy_http` for `/api/`).
