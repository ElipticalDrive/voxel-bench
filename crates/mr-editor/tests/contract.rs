//! The contract of every kind of thing the editor is made of: its table and the tests that hold it,
//! as those of the library's kinds in mr-parts' `tests/contract.rs` (`mr_testing::kinds`).
//! `scripts/contract.py KIND` prints a kind of either.
use mr_editor::{explain, script, ui::{keys, panes::Pane}};
use mr_testing::kinds::{By::*, Held::*, Kind, Seen, Thing, astray, blind, broken, rule, says};

/// The table: every kind of the editor's.
const KINDS: &[Kind] = &[PANE, COMMAND, GESTURE, MARK];

#[test]
fn everything_keeps_its_kinds_contract() {
    let broken = broken(KINDS, &nothing());
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn every_holder_catches_its_planted_fault() {
    let blind = blind(KINDS);
    assert!(blind.is_empty(), "{blind:#?}");
}

#[test]
fn the_table_points_at_what_exists() {
    let astray = astray(KINDS);
    assert!(astray.is_empty(), "{astray:#?}");
}

/// The editor's kinds are found in its own tables, none in a library.
fn nothing() -> Seen {
    Seen { library: mr_core::Library::new(vec![], vec![], vec![]), worlds: vec![], structures: vec![] }
}

/// `Ok` where no other of `all` than the `at`th is called `name`.
fn alone<'a>(name: &str, at: usize, all: impl Iterator<Item = &'a str>) -> Result<(), String> {
    match all.enumerate().any(|(k, n)| k != at && n == name) {
        true => Err("another has its name".into()),
        false => Ok(()),
    }
}

/// The things named `names`, each with its place among them.
fn placed<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Thing> {
    names.enumerate().map(|(k, n)| Thing::new(n, k)).collect()
}

fn titles() -> impl Iterator<Item = &'static str> {
    Pane::all().map(|p| p.about().title)
}

fn commands() -> impl Iterator<Item = &'static str> {
    script::COMMANDS.iter().map(|c| c.0)
}

const PANE: Kind = Kind {
    name: "pane",
    ty: "mr_editor::ui::panes::About",
    dir: "",
    made_of: &[],
    all: |_| placed(titles()),
    promises: &[
        says("no other has its title", Author, Walk {
            ask: |_, t| alone(&t.name, *t.of(), titles()),
            planted: || (nothing(), Thing::new(titles().next().expect("a pane"), usize::MAX)),
        }),
        rule("E9", Core, Test("editor::every_pane_goes_everywhere_and_is_in_one_place")),
        says("the documentation has its title and what it says of itself", Author, Test("editor::the_document_names_every_pane_key_and_command")),
    ],
};

const COMMAND: Kind = Kind {
    name: "command",
    ty: "mr_editor::script::COMMANDS",
    dir: "",
    made_of: &[],
    all: |_| placed(commands()),
    promises: &[
        says("no other has its word", Author, Walk {
            ask: |_, t| alone(&t.name, *t.of(), commands()),
            planted: || (nothing(), Thing::new(commands().next().expect("a command"), usize::MAX)),
        }),
        says("a script says it as the documentation shows it", Author, Test("editor::the_script_parses_every_command_it_documents")),
        says("the documentation has its arguments and what it does", Author, Test("editor::the_document_names_every_pane_key_and_command")),
        says("one editing the program changes what it says and is undone whole", Author, Test("editor::every_edit_is_exact_and_undone")),
    ],
};

const GESTURE: Kind = Kind {
    name: "gesture",
    ty: "mr_editor::ui::keys::Gesture",
    dir: "",
    made_of: &[],
    all: |_| keys::ALL.iter().map(|k| Thing::new(k.names(), k.runs.to_vec())).collect(),
    promises: &[
        says("each command it runs is one a script says", Author, Walk {
            ask: |_, t| match t.of::<Vec<&str>>().iter().find(|r| !commands().any(|c| c == **r)) {
                Some(r) => Err(format!("it runs `{r}`, which is none")),
                None => Ok(()),
            },
            planted: || (nothing(), Thing::new("planted", vec!["no-command"])),
        }),
        says("the documentation has it", Author, Test("editor::the_document_names_every_pane_key_and_command")),
    ],
};

const MARK: Kind = Kind {
    name: "mark",
    ty: "mr_editor::explain::Mark",
    dir: "",
    made_of: &[],
    all: |_| placed(explain::MARKS.iter().map(|m| m.mark)),
    promises: &[
        says("no other is drawn as it is", Author, Walk {
            ask: |_, t| alone(&t.name, *t.of(), explain::MARKS.iter().map(|m| m.mark)),
            planted: || (nothing(), Thing::new(explain::MARKS[0].mark, usize::MAX)),
        }),
        says("what is drawn is a row of the table of marks", Author, Test("panes::every_mark_drawn_is_a_row_of_the_table")),
        says("it says what it means", Author, Test("words::no_mark_is_unstated")),
    ],
};
