//! The tools code agents use to control the page (WebMCP, `navigator.modelContext`; also
//! `window.ohPresenter.call(name, args)`). They are named after the buttons, as the
//! program's command line and MCP tools are, and run as if the operator pressed the button
//! (see `WebApp::run_command`). The web edition has no command line.

use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Int,
    Bool,
    OneOf(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub help: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub name: &'static str,
    pub help: &'static str,
    pub params: &'static [Param],
}

const fn p(name: &'static str, kind: Kind, required: bool, help: &'static str) -> Param {
    Param { name, kind, required, help }
}

const ON_OFF: Kind = Kind::OneOf(&["on", "off"]);
pub const TABS: &[&str] = &["service", "songs", "bible", "settings"];
/// The sections of the Settings tab, in the order of its buttons (`show-tab section=`).
pub const SETTINGS_SECTIONS: &[&str] = &["general", "text-slides", "alerts", "bible", "marks"];

pub const COMMANDS: &[Spec] = &[
    // Service
    Spec { name: "new-service", help: "New service (the items are removed)", params: &[] },
    Spec {
        name: "add-song",
        help: "Add a song of the library to the service (after the selected item)",
        params: &[p("title", Kind::Text, true, "song title (or its beginning)")],
    },
    Spec {
        name: "add-text",
        help: "Add a text item (a line with only --- starts a new slide)",
        params: &[p("title", Kind::Text, true, "title"), p("text", Kind::Text, false, "the slides' text")],
    },
    Spec {
        name: "add-to-service",
        help: "Add to service of the open tab (key A, the tab's Add to service button): Songs the open song, Bible the selected verses (all found when none is selected), Service the quick passage",
        params: &[p("tab", Kind::OneOf(&["service", "songs", "bible"]), false, "open this tab first (as show-tab)")],
    },
    Spec { name: "list-items", help: "The items of the service (number, title; * = selected, LIVE = live)", params: &[] },
    Spec { name: "select-item", help: "Select a service item", params: &[p("item", Kind::Text, true, "its number (from 1) or title")] },
    Spec {
        name: "rename-item",
        help: "Rename the selected item; empty = its own title",
        params: &[p("name", Kind::Text, false, "the new name")],
    },
    Spec {
        name: "song-item",
        help: "The selected song item (Service tab): its rows (parts) and their texts per column. A song saved in the library and not changed unsaved in the Songs tab can be edited (the library song changes too). Without parameters: the rows",
        params: &[
            p(
                "update",
                Kind::Bool,
                false,
                "first replace the service's copy with the library's song (when it differs, it cannot be edited)",
            ),
            p("row", Kind::Int, false, "row (part) number from 1; with text=: its new text"),
            p("column", Kind::Int, false, "column number from 1 (default 1)"),
            p("text", Kind::Text, false, "with row=: the new text of that row's column (a line with only --- starts a new slide)"),
            p(
                "add",
                Kind::Text,
                false,
                "add a row (part) with this mark: V, C, P, B, I, E, O (the Add: buttons); its first cell is then being edited",
            ),
            p(
                "mark",
                Kind::Text,
                false,
                "as a mark key (V, C, …): the first slide of that name; again: the next differently numbered one (V1 → V2 → V1)",
            ),
            p("select", Kind::Bool, false, "select the cell row=, column= (as a click on it; in live mode its row goes live)"),
            p(
                "copy",
                Kind::Bool,
                false,
                "copy the selected cell's text (or row=, column=) to the clipboard (key Shift+C); answers the text",
            ),
            p("edit", Kind::Bool, false, "start editing the selected cell (key Shift+E), when the song can be edited"),
        ],
    },
    Spec { name: "move-up", help: "Move up (the selected item)", params: &[] },
    Spec { name: "move-down", help: "Move down (the selected item)", params: &[] },
    Spec { name: "remove-item", help: "Remove from service (the selected item)", params: &[] },
    // Presenting
    Spec { name: "list-slides", help: "The slides of the selected item", params: &[] },
    Spec {
        name: "select-slide",
        help: "Select a slide of the selected item (live mode: it goes live)",
        params: &[p("slide", Kind::Int, true, "its number (from 1)")],
    },
    Spec {
        name: "next-slide",
        help: "Next slide (a song: its next cell in the order the rows are shown, each part once; a bible item: its next verse; it never leaves the item, next-item does)",
        params: &[],
    },
    Spec {
        name: "prev-slide",
        help: "Previous slide (a song: its previous cell in the order the rows are shown; a bible item: its previous verse; it never leaves the item, prev-item does)",
        params: &[],
    },
    Spec { name: "first-slide", help: "First slide (a song: its first cell)", params: &[] },
    Spec { name: "last-slide", help: "Last slide (a song: its last cell)", params: &[] },
    Spec { name: "next-item", help: "Next item", params: &[] },
    Spec { name: "prev-item", help: "Previous item", params: &[] },
    Spec { name: "go-live", help: "Go live (the selected slide)", params: &[] },
    Spec { name: "live-mode", help: "Live mode: selecting a slide shows it immediately", params: &[p("state", ON_OFF, true, "on / off")] },
    Spec { name: "blank", help: "Blank screen (toggle, or on / off)", params: &[p("state", ON_OFF, false, "on / off")] },
    Spec { name: "freeze", help: "Freeze output (toggle, or on / off)", params: &[p("state", ON_OFF, false, "on / off")] },
    // Output
    Spec {
        name: "output",
        help: "Output window: open or close (a browser may block opening without a click on the page)",
        params: &[p("state", Kind::OneOf(&["open", "close"]), true, "open / close")],
    },
    Spec { name: "alert", help: "Alert: a message running across the output", params: &[p("text", Kind::Text, true, "the message")] },
    Spec { name: "stop-alert", help: "Stop the alert", params: &[] },
    // Tabs
    Spec {
        name: "show-tab",
        help: "Show a tab (Settings: also one of its sections)",
        params: &[
            p("tab", Kind::OneOf(TABS), true, "the tab"),
            p("section", Kind::OneOf(SETTINGS_SECTIONS), false, "with tab=settings: the section shown (the buttons on its left)"),
        ],
    },
    Spec { name: "list-songs", help: "Songs of the library", params: &[p("search", Kind::Text, false, "only titles containing this")] },
    Spec { name: "list-bibles", help: "Bibles (id, name; * = current)", params: &[] },
    Spec {
        name: "bible",
        help: "Bible tab: search (a reference like \"John 3:16\" / \"Jan 3,16-18\", or words), show (the found verses live), add (to the service) or add-whole (the whole bible to the service: an item that opens at the chapter found / browsed and shows any verse from its lists, as Add whole Bible). Word search can be limited to a testament and / or a book",
        params: &[
            p(
                "action",
                Kind::OneOf(&["search", "show", "add", "add-whole"]),
                true,
                "search / show / add (to the service) / add-whole (the whole bible to the service)",
            ),
            p("query", Kind::Text, false, "reference or words"),
            p("bible", Kind::Text, false, "bible id, name or abbreviation (default: the current one)"),
            p(
                "testament",
                Kind::OneOf(&["all", "old", "new"]),
                false,
                "word search only in this testament (it stays set, as in the Bible tab)",
            ),
            p("book", Kind::Text, false, "word search only in this book (name; empty or all = every book; it stays set)"),
        ],
    },
    Spec {
        name: "bible-item",
        help: "The selected bible item of the service (Service tab): translations / languages shown on the output, its search, and any verse of the bible shown. Without parameters: what it shows",
        params: &[
            p("book", Kind::Text, false, "a book of the bible (name or its first letters) for the lists (as typing in the Book list)"),
            p("chapter", Kind::Int, false, "chapter (of book=, else of the book shown now); with verse= it is shown"),
            p(
                "verse",
                Kind::Int,
                false,
                "verse to show (in chapter=, default the chapter shown now): live mode on — live, off — chosen only (as a click; go-live shows it)",
            ),
            p(
                "translation",
                Kind::Text,
                false,
                "show this translation (id, name or abbreviation): replaces the one of its language, or adds its language",
            ),
            p("language", Kind::Text, false, "a language code (en, cs, …) to turn on or off (with show=)"),
            p("show", ON_OFF, false, "with language=: on = shown on the output, off = not"),
            p(
                "search",
                Kind::Text,
                false,
                "as the search above the verse shown now: a reference (\"John 3:16\") opens its chapter, words list the verses found (in the shown translations); nothing goes live",
            ),
        ],
    },
    // State and settings
    Spec { name: "status", help: "What is live, selected, blanked, frozen, the output window", params: &[] },
    Spec { name: "get-settings", help: "All settings (JSON, as in Settings)", params: &[] },
    Spec {
        name: "set-setting",
        help: "Change a setting: key = a name from get-settings (a.b for nested), value = JSON",
        params: &[p("key", Kind::Text, true, "setting name"), p("value", Kind::Text, true, "new value as JSON (e.g. true, 3, \"cs\")")],
    },
];

pub fn spec(name: &str) -> Option<&'static Spec> {
    COMMANDS.iter().find(|s| s.name == name)
}

fn schema(kind: Kind) -> Value {
    match kind {
        Kind::Text => json!({"type": "string"}),
        Kind::Int => json!({"type": "integer"}),
        Kind::Bool => json!({"type": "boolean"}),
        Kind::OneOf(words) => json!({"type": "string", "enum": words}),
    }
}

/// The tools as WebMCP wants them: `[{name, description, inputSchema}]`.
pub fn tools_json() -> String {
    let tools: Vec<Value> = COMMANDS
        .iter()
        .map(|s| {
            let props: serde_json::Map<String, Value> = s
                .params
                .iter()
                .map(|p| {
                    let mut v = schema(p.kind);
                    v["description"] = json!(p.help);
                    (p.name.to_string(), v)
                })
                .collect();
            let required: Vec<&str> = s.params.iter().filter(|p| p.required).map(|p| p.name).collect();
            json!({
                "name": s.name,
                "description": s.help,
                "inputSchema": {"type": "object", "properties": props, "required": required},
            })
        })
        .collect();
    serde_json::to_string(&tools).unwrap()
}

/// Checks the arguments of a tool call (types, required ones, known names).
pub fn check(name: &str, args: &serde_json::Map<String, Value>) -> Result<&'static Spec, String> {
    let spec = spec(name).ok_or_else(|| format!("unknown command {name:?}"))?;
    for (k, v) in args {
        let p = spec.params.iter().find(|p| p.name == k).ok_or_else(|| format!("{name}: no parameter {k:?}"))?;
        let ok = match p.kind {
            Kind::Text => v.is_string(),
            Kind::Int => v.is_i64() || v.is_u64(),
            Kind::Bool => v.is_boolean(),
            Kind::OneOf(words) => v.as_str().is_some_and(|s| words.contains(&s)),
        };
        if !ok {
            return Err(format!(
                "{name}: {k} must be {}",
                match p.kind {
                    Kind::Text => "a text".to_string(),
                    Kind::Int => "a whole number".to_string(),
                    Kind::Bool => "true or false".to_string(),
                    Kind::OneOf(w) => format!("one of {}", w.join(", ")),
                }
            ));
        }
    }
    if let Some(p) = spec.params.iter().find(|p| p.required && !args.contains_key(p.name)) {
        return Err(format!("{name}: {} is required", p.name));
    }
    Ok(spec)
}
