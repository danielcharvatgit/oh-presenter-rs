# oh! Presenter (Rust)

A church presentation program for songs, bible passages, videos and designed slides. It shows them
in an output window on this computer and on other computers in the LAN. It is a Rust/[egui](https://github.com/emilk/egui)
rewrite of [oh-presenter](../oh-presenter), licensed under [GPL-3.0-or-later](LICENSE).

![oh! Presenter – Service tab](docs/screenshot-service.png)

Current version: **0.3.1**

## Install

Download the file for your system from the **[Releases page](https://github.com/danielcharvatgit/oh-presenter-rs/releases)**:

| System          | File                                    | Install                                                |
| --------------- | --------------------------------------- | ------------------------------------------------------ |
| Windows 10 / 11 | `oh-presenter-rs-setup_v<version>.exe`  | run it (no admin rights needed)                        |
| Ubuntu / Debian | `oh-presenter-rs_v<version>.deb`        | `sudo apt install ./oh-presenter-rs_v*.deb`            |
| Any Linux       | `oh-presenter-rs_v<version>.flatpak`    | `flatpak install --user oh-presenter-rs_v*.flatpak`    |

(`<version>` is the program's version, e.g. `oh-presenter-rs-setup_v0.3.1.exe`.)

**To update**, install the new version the same way over the old one. On Flatpak, add `--reinstall`.
Updating or uninstalling never deletes your songs, designs, bibles or settings.

**Videos** need ffmpeg. The Windows installer and the flatpak already include it. Elsewhere, install
`ffmpeg` from your system's packages. If ffmpeg is missing, an installed **VLC 3** is used instead. VLC also plays the videos whose format
the installed ffmpeg cannot read.

## Build it yourself

### Build packages: `build.py` → `dist/`

Run the Python build script from Windows, Linux, or macOS; it builds what the host supports
and puts the results in **`dist/`**:

```
python build.py
```

By default, Linux builds the `.deb` and Flatpak, Windows builds the `.exe`, and macOS builds
a `.pkg`. Use `python build.py --all` to also build the other packages supported by the host
and the web edition in `web/`. On Linux, this includes Windows packages when MinGW-w64 and
Wine or Bottles are available. The script can install `cargo-deb`, the Rust Windows target,
Inno Setup, and the installer’s ffmpeg files when needed. Flatpak and Xcode Command Line Tools
are required for their respective packages; Rust/Cargo is required on all platforms.

| File in `dist/`                            | What it is                          |
| ------------------------------------------ | ----------------------------------- |
| `oh-presenter-rs_v<version>.deb`           | Ubuntu / Debian package             |
| `oh-presenter-rs_v<version>.flatpak`       | Flatpak bundle                      |
| `oh-presenter-rs_v<version>.exe`           | Windows program                     |
| `oh-presenter-rs-setup_v<version>.exe`     | Windows installer (includes ffmpeg) |
| `oh-presenter-rs_v<version>.pkg`           | macOS package                         |

The script only builds. It never installs the app. On Ubuntu / Debian, optional system tools
can be installed with:

```
sudo apt install build-essential mingw-w64 wine flatpak
```

### Run from source

You need Rust 1.95+ ([rustup.rs](https://rustup.rs)) and a C compiler. On Ubuntu / Debian, install
`build-essential`. On Windows, install the Visual Studio Build Tools.

```
cargo run --release                          # the presenter
cargo run --release -- canvas [host[:port]]  # an output window that finds the presenter on the LAN
cargo test
```

### Single packages

| Package                  | Command                                                                                                | Output                         |
| ------------------------ | ------------------------------------------------------------------------------------------------------ | ------------------------------ |
| Windows installer        | `cargo build --release`, `packaging\windows\get-ffmpeg.ps1`, `iscc packaging\windows\oh-presenter.iss` | `target\installer\`            |
| `.deb`                   | `cargo install cargo-deb && cargo deb`                                                                 | `target/debian/`               |
| Flatpak (no Rust needed) | `packaging/flatpak/build.sh [--bundle]`                                                                | installs `cz.oh.Presenter`     |
| Per-user Linux install   | `packaging/linux/install.sh [--uninstall]`                                                             | `~/.local/bin/oh-presenter-rs` |

The Windows installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php).

## Features

* **Service**: a running order of songs, bible passages, designs, slides and videos, with live view, a blank screen and
  **freeze** (`,`: the output keeps its picture while you work in the program).
* **Songs**: a library and an editor with verse, chorus and bridge marks, verse order and extra text columns (for example, other languages).
* **Slide designer**: text, shapes and images (with adjustable opacity; transparent PNG/WebP stay transparent) on a
  1280×720 slide, with undo and redo.
* **Pictures as an overlay**: a picture with transparent parts added to the service (➕ Image) gets a transparent
  background. With Settings → *Advanced* → *Transparent output* (and *keep above all other windows*), the
  output window shows what is behind it there, for example a trailer played full screen in another video player.
* **Bible**: search by reference (`J 3,16-18`, `John 3:16`) or by words; word search can be limited to the Old or
  New Testament and to one book. No bible text is included, so import one (Bible tab › *Bible…*, or Settings ›
  *Bible* › *Import bible…*).
* **Bible passages in the service**: select one in the Service tab to get its controls: the translations of the chosen
  language, the languages shown on the output (several at once, one below the other), the verse shown now, the
  chapters and verses of the whole book, and the chapter's text in one language. A click on any verse shows it live
  (a verse outside the passage does not change the item; ↓ / ↑ go on through the book). The search above the verse
  shown now (Ctrl+F) finds a reference or words in the item's translations without showing anything live.
* **Songs in the service**: select one in the Service tab to see its parts as rows, one text field per column side
  by side, with the *Add:* buttons of the Songs tab for new rows. The cells are read-only: a click selects one,
  **Ctrl+E** (*Edit cell*) lets you type into it (Esc or Ctrl+E again: done), **Ctrl+Shift+C** (*Copy cell*) copies
  its text. Editing needs the song saved in the library and without unsaved changes in the Songs tab; the library
  song changes too. Its title, order and columns
  are edited in the Songs tab. A click on a row's code selects its slide (double click: live); the item's own
  background picture is shown softly blurred under its rows and columns (the texts stay readable). A new song has two columns, *Čeština* and *English*.
  In live mode the selected cell follows the projected slide (↓ / ↑ move it with the projection), and a click on a
  cell projects its row. Two rows with the same name (e.g. two *V1* rows of an imported song) are told apart: the
  selected / live highlight and the selected cell go to the very row shown, and the row scrolls into view. A row added with the *Add:* buttons (or `song-item add=`) is selected and being edited at
  once — type its text right away; in the Songs tab the new part's text field gets the keyboard.
* **Slide keys in a song** (↓ ↑ → ← PgDn PgUp, Home / End, `next-slide` / `prev-slide` / `first-slide` /
  `last-slide`): from cell to cell one by one, in the order the rows are shown — each part once (a chorus sung again
  is not visited again), its `---` pages in turn; whatever a mark key jumped to, the next ↓ goes to the next row.
  Home / End: the first / last cell.
* **Context menu with the keyboard** (Service tab): **Shift+F10** or the keyboard's **Menu** key opens the menu of
  the item focused in the list (else of the selected item), as a right click does; its first entry has the focus, so
  ↑ ↓ Enter choose. Its entries have commands too (`move-up`, `move-down`, `edit-item`, `rename-item`,
  `duplicate-item`, `remove-item`).
* **Mark keys** (V, C, P, B, I, E, O): a part sung several times (C, C, C) is reached at its first time only;
  differently numbered parts are gone through one after another (V → V1, V again → V2, … then V1 again), each at its
  first slide. `song-item mark=V` does the same.
* **Go to item N**: **J**, then the item's number (one or two digits): `J 3` = item 3 (at once when no item 30
  exists), `J 1 2` = item 12, `J 1` Enter = item 1; Esc cancels. The item is selected and gets the keyboard focus.
* **Typing in a bible item's lists** (Service tab): after a click into the Book, Chapter or Verse list, type a book's
  first letters (`g` = Genesis, `g` again = Galatians, `t` = Titus) or a chapter / verse number quickly one digit
  after another (`1 2` = 12). Esc or a click elsewhere ends it. With live mode off a clicked verse is only chosen
  (Enter shows it); **Ctrl+D** pins the item's passage (or the verse chosen outside it) as in the Bible tab.
  `bible-item book=Gal`, `bible-item 3 16` and `bible-item pin=true` do the same from the command line / MCP.
* **Lists and menus follow the keyboard**: an entry of a drop-down list or menu (the Bible tab's *Browse:* lists and
  its filter *All books*, the bible choice, the *Add song* / *Add design* menus, the bible item's search results and
  lists — books, chapters, verses —, a song part's mark, the language and background lists in Settings, the File menu's lists) that gets the focus with Tab or the arrows is scrolled
  into view (with the arrows too: a verse of a bible item reached with ↓ after Tab is scrolled to).
* **Bible tab**: the word search's filters (*Search in:* testament and book, tinted frame) and the chapter browsing
  (*Browse:*, plain frame) are each in their own frame. **Add whole Bible** (**Ctrl+Shift+Enter**,
  `bible action=add-whole`) adds the whole bible to the service: an item titled *Whole Bible (abbreviation)* that opens
  at the chapter browsed (or found) now; any book, chapter and verse of the bible is shown from its Book / Chapter /
  Verse lists in the Service tab (it stores only that chapter, so the service file stays small).
* **Slide keys stay in the item**: in a song or a bible item ↓ ↑ → ← PgDn PgUp move between its cells / verses only
  and stop at its first and last one; **Ctrl+↓ / Ctrl+↑** go to the next / previous service item. Other items (text,
  pictures, videos) still go on to the next item at their end.
* **Background pictures**: for the whole service (under every text slide) and for one item (under its text, or under
  its picture with transparency): the Service tab, or *Background picture…* in an item's menu; the button shows a
  small preview of the chosen picture. They are saved in the `.ohsvc` file.
* **Text on the slides**: other languages of a song or bible are shown one below the other with an empty line between
  them, the reference / song title right below the text in a smaller font. Settings → *Text slides* sets the text size,
  its position, the margin, where the additional info goes and which parts of a bible reference are shown. The bible
  reference and the song / text title are turned on and off separately (*Bible: show the reference*, *Songs and
  texts: show the title*; the bible reference is on and the title off by default since 0.3.1).
* **Scroll bars** are always shown (narrow ones) wherever the content can be scrolled.
* **Settings**: the sections are framed buttons on the left (General, Text slides, Alerts, Bible, Slide marks & keyboard
  shortcuts, Advanced — with the network outputs and the clock); the data locations and *About* are always below.
* **Keeps the computer awake** while the program runs (no sleep, no screen blanking or locking; Settings → *General*).
* **Output window**: opens full screen on a second screen (projector), or press F5 to open it as a normal window. It
  stays above all other windows by default. The keyboard shortcuts also work while the output window has the keyboard.
  Leaving full screen on the projector from the output window itself (F11, Esc, double click) asks first; Esc
  answers *Cancel* there too, even when the output window has the keyboard.
* **Desktop kept off the projector** (Settings → *Advanced*, on by default): while the output is full screen
  on another screen, the Super key does not open the overview / menu on GNOME / Ubuntu, Cinnamon and KDE Plasma
  (their setting is put back afterwards, also after a crash), and Win+Tab, Win+D, Win+M and Win+, are blocked on
  Windows. On every desktop (also Hyprland, X11 and Wayland) the output goes back to full screen when a key of the
  window manager takes it out, and the program says so.
* **Network outputs**: off by default. They use TCP/UDP port 50200.
* **Alerts** (F7) and an optional **clock** on the output, encoded in coloured dots (see below).
* **Import / export**: `.ohsvc`, OpenLP, OpenLyrics, ChordPro, plain text, Zefania / OSIS / OpenSong / plain-text bibles
  (a bible can also be exported as `.txt`), `.ohbackup` backups and files of the old oh-presenter.
* **Languages**: Czech and English. To add another, use Settings → *Create translation template*.
* **Opening and importing files**: after a file is chosen, the waiting note and the status bar say what is being
  done with it (*Importing the bible kjv.xml…*, *Opening …*, *Saving …*) until it is finished. A bible is imported in
  the background, read part by part (*Importing the bible kjv.xml… 45 %*): the program keeps working meanwhile.
* **Big files**: a file read whole into memory is checked first and refused when it is too big (songs, bibles and
  designs over 256 MiB ≈ 268 MB, pictures over 64 MiB ≈ 67 MB). Videos and the media in services, designs and backups are copied part
  by part, so their size does not matter.
* **Keyboard**: every shortcut can be changed in Settings → *Slide marks & keyboard shortcuts*, where the fixed keys
  are listed too. Ctrl+1 … Ctrl+5 switch the tabs
  (Service, Songs, Bible, Slide designer, Settings; since 0.3 Ctrl+3 is the Bible and Ctrl+4 the designer, the old
  default keys are changed). Alt+1 … Alt+7 choose the items of the top bar from left to right (Alt+1 File, Alt+2 Output, Alt+3 Service,
  Alt+4 Songs, Alt+5 Bible, Alt+6 Slide designer, Alt+7 Settings). Ctrl+Enter adds to the service what the open tab
  would add with its *Add to service* button (the open song or design, the selected bible verses, in the Service tab
  the quick passage); Ctrl+Shift+Enter (Bible tab) adds the whole bible. Tab moves the keyboard focus forward and Shift+Tab back, both starting at the open tab. In the Service
  tab every key works wherever you clicked (except in a text field):
  `,` freezes the output (it keeps its picture while you change slides, also on Windows, where it was F8 before 0.2;
  an old F8 setting is changed to `,`), F2 renames the selected item, and Space plays / pauses the live video (or
  shows the selected video live) — also with the focus on the item list; Space never moves to another slide or item.
  ← / → move a video 5 seconds once you clicked it, its preview or the live panel. Ctrl+Shift+← → moves between the
  columns and ← → move a focused column border (Shift: bigger steps).
  The Service tab's columns keep the widths you give them: a long live title is cut (whole on hover), and a small or
  minimized window only narrows them until it is big again; the slides column in the middle always stays visible.
* **Output on a second screen**: leaving full screen or closing the output there (F11, F5, Esc, a double click) is confirmed in the program window first, because you do not see the projector.

## Web edition

`web/` is a separate program for the browser (Rust + WebAssembly, works offline): the service,
songs, bibles, an output window, the same slides and `.ohsvc` files, keys that do not clash with
the browser, and WebMCP tools for code agents instead of the command line. See
[web/README.md](web/README.md).

## Command line (`--cli`)

`oh-presenter-rs --help` lists every option and command. `--cli` opens only the presenting output window (full screen,
on the second screen when there is one) and reads commands from the command line. The options and commands are named
after the buttons of the program:

```sh
oh-presenter-rs --cli --service sunday.ohsvc --service-item video.mp4 --playback-control=play-loop
```

| Option | What it does |
| ------ | ------------ |
| `--service FILE` | Open service… |
| `--service-item ITEM` | select the item (number from 1, title, or video file name) and *Go live* |
| `--slide N` | the slide of that item |
| `--playback-control ACTION` | video: `play`, `pause`, `play-pause`, `play-loop`, `play-once`, `restart`, `seek`, `forward`, `back`, `mute`, `unmute` |
| `--live-mode on\|off` | Live mode |
| `--windowed` | the output as a window instead of full screen |
| `--command "COMMAND"` | run a command after the start (repeatable) |
| `--mcp`, `--mcp-port PORT` | start the MCP server (below) |

Typed commands (one per line, `help` lists them all, `quit` ends): `next-slide`, `prev-slide`, `select-item 3`,
`select-slide 2`, `go-live`, `blank on`, `freeze`, `playback-control pause`, `playback-control seek seconds=90`,
`alert The owner of car 1AB 2345 is asked to come out`, `output windowed`, `bible search John 3:16`, `bible show`,
`bible search testament=new book=John love`, `list-bible-books`, `bible-item language=cs show=on`, `bible-item 3 16`,
`bible-item search="John 3:16"`, `song-item`, `song-item row=2 column=1 New text of the row`, `song-item add=C`,
`song-item select=true row=2 column=1`, `song-item copy=true`, `song-item edit=true`, `song-item mark=V`,
`bible-item book=Gal`, `bible-item pin=true`,
`show-tab settings section=advanced`, `set-background service /path/picture.jpg`, `add-to-service tab=bible`,
`import-bible /path/kjv.xml`, `list-items`, `status`, `set-setting language "cs"`, … On Windows, start it from a command prompt with
`start /wait oh-presenter-rs --cli …` so the prompt does not read the same keys.

## MCP server (code agents)

Settings → *Advanced* → *MCP server* (off by default) lets code agents on this computer control the program
like its operator: every command of the command line is an MCP tool (all of the program except the slide designer).
It listens on `http://127.0.0.1:7779/mcp` (the port can be changed) and refuses connections from web pages and other
computers. For example, with Claude Code:

```sh
claude mcp add --transport http oh-presenter http://127.0.0.1:7779/mcp
```

## Data locations

| System | Library | Settings | Cache (`start.log`, `crash.log`) |
| --- | --- | --- | --- |
| Linux | `~/.local/share/oh-presenter-rs/` | `~/.config/oh-presenter-rs/` | `~/.cache/oh-presenter-rs/` |
| Flatpak | `~/.var/app/cz.oh.Presenter/data/…` | `~/.var/app/cz.oh.Presenter/config/…` | `~/.var/app/cz.oh.Presenter/cache/…` |
| Windows | `%APPDATA%\oh\oh-presenter-rs\data\` | `%APPDATA%\oh\oh-presenter-rs\config\` | `%LOCALAPPDATA%\oh\oh-presenter-rs\cache\` |

* Settings → *Data* shows the folders in use.
* Set `OH_PRESENTER_HOME=/some/dir` to keep everything in one folder (portable use).
* To move your library to another computer or install, use File → Export → library backup (`.ohbackup`).

## If it does not start

* If the graphics renderer crashes, the next start switches to the other one (wgpu ⇄ OpenGL) automatically.
* `start.log` in the cache folder describes the last start step by step. `crash.log` collects errors.
* `OH_PRESENTER_RENDERER=glow` (or `wgpu`) forces a renderer.

## Reading the encoded clock

Each dot is red (0), green (1), blue (2) or brown (3). Read the dots from left to right:

| Dot | Means | red | green | blue | brown |
| --- | --- | --- | --- | --- | --- |
| 1st | hours | 12–3 | 3–6 | 6–9 | 9–12 |
| 2nd | + | 0:00 | 0:45 | 1:30 | 2:15 |
| 3rd | + minutes | 0 | 11 | 22 | 34 |

For example, green, blue, red = 3:00 + 1:30 = **4:30** (until 4:41).

## License

GNU General Public License v3.0 or later, see [LICENSE](LICENSE). The Windows installer and the
flatpak include ffmpeg, which is also GPL licensed (<https://ffmpeg.org/legal.html>).
