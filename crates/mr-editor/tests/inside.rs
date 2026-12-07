//! Looking inside, without a window: every type and value of the shipped graphs shown some way;
//! a field's colours, legend and categories; the element at a pixel; edges observed by the
//! view's commands, a tile each, the frames unchanged; looks, maxima and a tile's menu.
use mr_testing::graph_text;
use std::{
    fs,
    sync::Arc,
    time::{Duration, Instant},
};

use mr_core::{Field, Graph, Number, Program, Stored, Value, compile::Output, input};
use mr_editor::{
    App,
    boundary::{Around, Change, Checked},
    command::{Command, Which},
    describe::Described,
    doc::{EdgeId, Item},
    editor::Editor,
    gesture, report,
    scene::{self, Form, Scene},
    values::{self, BELOW, Column, Legend, Look, NOT_FINITE, OVER, Shown},
};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const SIZE: [u32; 2] = [48, 32];

fn shipped() -> Vec<(String, Graph)> {
    let mut all: Vec<_> = fs::read_dir(format!("{ROOT}/graphs")).unwrap().map(|e| e.unwrap().path()).collect();
    all.retain(|p| p.extension().is_some_and(|x| x == "graph"));
    all.sort();
    let read = |p: &std::path::PathBuf| (p.file_name().unwrap().to_string_lossy().into_owned(), Graph::parse(&fs::read_to_string(p).unwrap()).unwrap());
    all.iter().map(read).collect()
}

fn stored(words: usize, fields: &'static [Field]) -> Stored {
    fn upload(_: &Value) -> Vec<u32> {
        vec![]
    }
    fn download(_: &[u32], _: Option<Value>) -> Value {
        Box::new(())
    }
    Stored { fields, ..Stored::new(words, upload, download) }
}

fn output(words: Vec<u32>, extent: Option<[u32; 2]>) -> Output {
    Output { name: "o".into(), ty: "planted".into(), words: words.into(), extent, lives: None }
}

/// Shows `v` every way there is; the ways that do.
fn ways(library: &Described, v: &Output) -> Vec<Look> {
    let s = *library.value(&v.ty).unwrap_or_else(|| panic!("no stored type {}", v.ty));
    let looks = [Look::Image, Look::Table].into_iter().chain(values::columns(&s).into_iter().map(|c| Look::Field(c.name)));
    let of = looks.filter(|l| values::show(v, &s, l, None, Some(SIZE)).is_ok()).collect();
    for i in [0, 1, usize::MAX] {
        values::element(v, &s, i);
    }
    values::at(v, &s, [0, 0]);
    of
}


/// The editor's lines choosing the tests' world for the inputs of graph `g`.
fn world_lines(g: &mr_core::Graph) -> Vec<String> {
    mr_testing::worlds_chosen(g).iter().map(|(i, w)| format!("world {i} {w}")).collect()
}
#[test]
fn every_value_of_the_shipped_graphs_is_shown() {
    // Its many programs find the devices open.
    let _keep = mr_core::Keep::new();
    let lib = mr_parts::library();
    let library = Described::new(&lib);
    // Each stored type that a port carries: empty, and on a grid of 0 x 0.
    for (name, port) in input::stored_types(&lib) {
        for (words, extent) in [(vec![], None), (vec![], Some([0, 0])), (input::empty(&port), Some([3, 0])), (vec![7], Some([1, 1]))] {
            assert!(ways(&library, &Output { name: name.clone(), ty: name.clone(), words: words.into(), extent, lives: None }).contains(&Look::Table), "{name}");
        }
    }
    let (mut seen, mut fields) = (0, 0);
    for (name, mut g) in shipped() {
        // Its outputs and its edges, those of open functions apart.
        for k in 0..g.edges.len() {
            if gesture::handed_out(&library, &g, &g.edges[k].from).is_ok() {
                g.edges[k].observe = Some(format!("seen{k}"));
            }
        }
        for i in &mut g.inputs {
            let Some(d) = library.dimensions(&i.ty) else { continue };
            i.fields.retain(|f| !d.fields.contains(&f.0.as_str()));
            i.fields.extend(d.set(SIZE));
        }
        let mut p = match Program::compile(&g, &lib) {
            Ok(p) => p,
            Err(e) => panic!("{name}: {e:?}"),
        };
        for v in p.frame().unwrap_or_else(|f| panic!("{name}: {f}")) {
            let s = *library.value(&v.ty).unwrap_or_else(|| panic!("{name}: no stored type {}", v.ty));
            let ways = ways(&library, &v);
            let usual = values::usual(&v, &s, library.shows(&v.ty));
            assert!(ways.contains(&usual), "{name}: {} ({}) is not shown as {usual}: {ways:?}", v.name, v.ty);
            seen += 1;
            fields += matches!(usual, Look::Field(_)) as usize;
        }
    }
    println!("{seen} values shown, {fields} by a field at first");
    assert!(seen > 100 && fields > 10, "{seen} {fields}");
}

const PLANTED: &[Field] = &[
    Field { name: "far", word: 0, number: Number::F32 },
    Field { name: "kind", word: 1, number: Number::U32 },
    Field { name: "side", word: 2, number: Number::I32 },
];

#[test]
fn a_field_has_the_colours_of_its_values() {
    let s = stored(3, PLANTED);
    let far = [0.0f32, 1.0, 2.5, 5.0, 10.0, 10.5, -1.0, f32::INFINITY];
    let words: Vec<u32> = far.iter().enumerate().flat_map(|(i, v)| [v.to_bits(), [7, 19][i % 2], (i as i32 - 4) as u32]).collect();
    let v = output(words, Some([4, 2]));
    let columns = values::columns(&s);
    let show = |look: &str, max| match values::show(&v, &s, &Look::Field(look.into()), max, None) {
        Ok(Shown::Field { image, legend, .. }) => (image, legend),
        other => panic!("{other:?}"),
    };
    // Typed: the ramp's ends are 0 and it; above, below and no number are apart.
    let (image, legend) = show("far", Some(10.0));
    assert_eq!(legend, Legend::Ramp { max: 10.0, auto: false, over: true, below: true, not_finite: true });
    assert_eq!((image.w, image.h), (4, 2));
    let ramp = values::ramp;
    assert_eq!(image.rgb, [ramp(0.0), ramp(0.1), ramp(0.25), ramp(0.5), ramp(1.0), OVER, BELOW, NOT_FINITE]);
    // Turbo, from near black over green to dark red, every step of it another colour.
    let of = [0.0, 0.5, 1.0].map(ramp);
    assert!(of[0].iter().all(|c| *c < 70) && of[1][1] > 230 && of[2][0] > 120 && of[2][1] < 30, "{of:?}");
    // Found: the 99th percentile of the finite ones.
    let hundred = output((1..=200).map(|i| (i as f32).to_bits()).chain([f32::NAN.to_bits()]).collect(), Some([201, 1]));
    let one = stored(1, &[Field { name: "v", word: 0, number: Number::F32 }]);
    let c = &values::columns(&one)[0];
    let (_, legend) = values::coloured(&hundred, &one, c, None).unwrap();
    assert_eq!(legend, Legend::Ramp { max: 198.0, auto: true, over: true, below: false, not_finite: true });
    // Nothing above 0: a ramp all the same.
    let (_, legend) = values::coloured(&output(vec![0; 4], Some([2, 2])), &one, c, None).unwrap();
    assert!(matches!(legend, Legend::Ramp { max: 1.0, .. }));
    // Few whole numbers: categories, each a colour of its own though 7 and 19 want the same.
    let (image, legend) = show("kind", None);
    let Legend::Categories(all) = &legend else { panic!("{legend:?}") };
    assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), [7.0, 19.0]);
    assert_ne!(all[0].1, all[1].1);
    assert_eq!(image.rgb, (0..8).map(|i| all[i % 2].1).collect::<Vec<_>>());
    let (image, legend) = show("side", None);
    let Legend::Categories(all) = &legend else { panic!("{legend:?}") };
    assert_eq!(all.iter().map(|c| c.0).collect::<Vec<_>>(), (-4..4).map(f64::from).collect::<Vec<_>>());
    let mut colours = image.rgb.clone();
    colours.sort();
    colours.dedup();
    assert_eq!(colours.len(), 8);
    // Twelve are categories, thirteen and floats are not; a typed maximum asks for the ramp.
    let whole = stored(1, &[Field { name: "n", word: 0, number: Number::U32 }]);
    let c = &values::columns(&whole)[0];
    let count = |n: u32| values::coloured(&output((0..n).collect(), Some([n, 1])), &whole, c, None).unwrap().1;
    assert!(matches!(count(12), Legend::Categories(_)) && matches!(count(13), Legend::Ramp { .. }));
    assert!(matches!(show("kind", Some(20.0)).1, Legend::Ramp { max: 20.0, .. }));
    // The element at a pixel.
    let e = values::at(&v, &s, [1, 1]).unwrap();
    assert_eq!(columns.iter().map(|c| (c.name.as_str(), c.of(e))).collect::<Vec<_>>(), [("far", 10.5), ("kind", 19.0), ("side", 1.0)]);
    assert!(values::at(&v, &s, [4, 0]).is_none() && values::at(&v, &s, [0, 2]).is_none());
    assert_eq!(columns[0].said(0.1f32 as f64), "0.1");
    // No fields declared: its words, each both ways.
    let bare = stored(1, &[]);
    let names: Vec<String> = values::columns(&bare).into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["word0:u32", "word0:f32"]);
    let half = output(vec![0.5f32.to_bits()], Some([1, 1]));
    let of = |c: &Column| c.of(values::at(&half, &bare, [0, 0]).unwrap());
    assert_eq!(values::columns(&bare).iter().map(of).collect::<Vec<_>>(), [0.5f32.to_bits() as f64, 0.5]);
    // No grid, an empty one, words that do not fill it: said, not shown.
    for (v, s) in [(output(vec![1], None), whole), (output(vec![], Some([0, 0])), whole), (output(vec![1], Some([2, 2])), whole)] {
        assert!(values::show(&v, &s, &Look::Field("n".into()), None, None).is_err());
    }
    assert!(values::show(&output(vec![1], Some([1, 1])), &whole, &Look::Field("m".into()), None, None).unwrap_err().contains("no field `m`"));
}

fn make(e: &mut Editor, line: &str) -> Vec<String> {
    e.push(Command::parse(line).unwrap());
    e.settle()
}

fn until(e: &mut Editor, what: &str, done: impl Fn(&Editor) -> bool) {
    let t = Instant::now();
    loop {
        e.graphs.iter_mut().for_each(|o| o.session.shown_at(SIZE));
        e.frame();
        if done(e) {
            return;
        }
        assert!(t.elapsed() < Duration::from_secs(120), "{what}: {}", e.shown().unwrap().session.state());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A directory of this process's own under the tests' scratch directory: test runs side by side
/// (two `check.py` in one tree) share `CARGO_TARGET_TMPDIR`, and a file of a fixed name there
/// is removed or written over by the other run between a save and its reading.
fn scratch() -> std::path::PathBuf {
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let dir = tmp.join(format!("inside-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn named<'a>(e: &'a Editor, name: &str) -> Option<&'a Output> {
    e.shown().unwrap().session.outputs().iter().find(|o| o.name == name)
}

#[test]
fn every_edge_of_the_spine_is_seen() {
    let mut e = Editor::default();
    assert!(make(&mut e, &format!("open {ROOT}/graphs/spine.graph")).is_empty());
    for l in world_lines(&mr_testing::graph("spine.graph")) {
        assert!(make(&mut e, &l).is_empty(), "{l}");
    }
    make(&mut e, "hold on");
    make(&mut e, "reference graphs/reference.graph");
    until(&mut e, "a frame", |e| e.compiled() && named(e, "image").is_some_and(|o| o.extent == Some(SIZE)));
    let n = e.shown().unwrap().session.counts().1;
    until(&mut e, "more", |e| e.shown().unwrap().session.counts().1 > n + 1);
    let image = named(&e, "image").unwrap().words.clone();
    let g = e.shown().unwrap().doc.graph().clone();
    let (mut seen, mut open) = (0, 0);
    for edge in &g.edges {
        let line = format!("show-edge {} {}", edge.from, edge.to);
        let said = make(&mut e, &line);
        let name = e.shown().unwrap().doc.graph().edges.iter().find(|x| EdgeId::of(x) == EdgeId::of(edge)).unwrap().observe.clone();
        if gesture::handed_out(&e.library, &g, &edge.from).is_err() {
            assert!(name.is_none() && said.len() == 1 && said[0].contains("cannot be shown") && said[0].contains("open functions"), "{said:?}");
            open += 1;
            continue;
        }
        assert!(said.is_empty(), "{said:?}");
        let name = name.unwrap();
        assert!(name.contains(&edge.to.node) && name.contains(&edge.from.node), "{name}");
        until(&mut e, &line, |e| e.compiled() && named(e, &name).is_some());
        let n = e.shown().unwrap().session.counts().1;
        until(&mut e, &line, |e| e.shown().unwrap().session.counts().1 > n + 1);
        assert_eq!(named(&e, "image").unwrap().words, image, "{line}: the frame is another");
        assert_eq!(e.shown().unwrap().around.goes(&name), mr_parts::sink::Sink::Window);
        seen += 1;
        // Taken out of the view it is put back by the same command, and no edit.
        make(&mut e, &format!("goes {name} nowhere"));
        let version = e.shown().unwrap().doc.version();
        assert!(make(&mut e, &line).is_empty());
        assert_eq!((e.shown().unwrap().around.goes(&name), e.shown().unwrap().doc.version()), (mr_parts::sink::Sink::Window, version));
        // Observed no longer, the graph is as it was.
        make(&mut e, "undo");
        assert_eq!(*e.shown().unwrap().doc.graph(), g);
    }
    assert!(seen >= 5 && open >= 2, "{seen} {open}");
    // A port: its edge observed, or an output node where it has none.
    assert!(make(&mut e, "show-port prim.hits").is_empty());
    assert!(e.shown().unwrap().doc.graph().edges.iter().any(|x| x.observe.as_deref() == Some("prim_hits_shade")));
    // What is observed takes no part in the check.
    until(&mut e, "compiled", |e| e.compiled() && named(e, "prim_hits_shade").is_some());
    std::env::set_current_dir(ROOT).unwrap();
    make(&mut e, "check now");
    until(&mut e, "checked", |e| matches!(e.shown().unwrap().session.checked(), Some(Checked::Done { .. } | Checked::Not(_))));
    assert!(matches!(e.shown().unwrap().session.checked(), Some(Checked::Done { .. })), "{:?}", e.shown().unwrap().session.checked());
    // An open edge observed by name: the program says what there is of it.
    let edge = g.edges.iter().find(|x| gesture::handed_out(&e.library, &g, &x.from).is_err()).unwrap();
    assert!(make(&mut e, &format!("observe {} {} calls", edge.from, edge.to)).is_empty());
    until(&mut e, "the handle", |e| e.shown().unwrap().session.status().is_some_and(|s| s.handles.iter().any(|h| h.0 == "calls")));
    // What an edge of the graph is not.
    assert!(make(&mut e, "show-edge prim.hits prim.hits")[0].contains("no edge"));
}

/// The pictures edge of the graph with textures, looked into: its usual look is the image its
/// type's observer makes, the sheet of the materials' sides, material 1's checker of white and
/// dark red at its first cell.
#[test]
fn the_pictures_edge_of_the_textured_graph_is_its_sheet() {
    let mut e = Editor::default();
    assert!(make(&mut e, &format!("open {ROOT}/graphs/textured.graph")).is_empty());
    // The world of known pictures, chosen for them, feeds every input it can.
    let feeding = mr_testing::pictured_by_side();
    assert!(e.library.feeding("Arc<Pictures>").iter().any(|w| w.name == feeding), "{feeding}");
    assert!(make(&mut e, &format!("world pictures {feeding}")).is_empty());
    assert!(make(&mut e, "show-edge pictures shade.pictures").is_empty());
    let name = e.shown().unwrap().doc.graph().edges.iter().find_map(|x| x.observe.clone()).expect("observed");
    until(&mut e, "the pictures", |e| e.compiled() && named(e, &name).is_some_and(|o| !o.words.is_empty()));
    let v = named(&e, &name).unwrap().clone();
    let s = *e.library.value(&v.ty).unwrap();
    let look = values::usual(&v, &s, e.library.shows(&v.ty));
    assert_eq!(look, Look::Image);
    let Ok(Shown::Image(image)) = values::show(&v, &s, &look, None, Some(SIZE)) else { panic!("no image of {}", v.ty) };
    // Cells of 16 by 16 (the largest pictures), the checker of 4 by 4 shown 4 pixels a texel.
    assert_eq!((image.w, image.h), (6 * 16 + 5, 3 * 16 + 2));
    let (white, red) = ([255; 3], [128, 26, 26]);
    for (i, j) in (0..16).flat_map(|i| (0..16).map(move |j| (i, j))) {
        assert_eq!(image.rgb[j * image.w as usize + i], if (i / 4 + j / 4).is_multiple_of(2) { white } else { red }, "at {i} {j}");
    }
}

#[test]
fn looks_and_maxima_are_kept() {
    let mut around = Around::default();
    let lines = ["show-as o by t", "show-as p table", "max o t 40", "max o material 3.5"];
    for l in lines {
        let Command::Around(_, c) = Command::parse(l).unwrap() else { panic!("{l}") };
        around.take(&c);
    }
    assert_eq!(around.lines(), lines);
    assert_eq!((around.look("o"), around.max("o", "t"), around.max("p", "t")), (Some(&Look::Field("t".into())), Some(40.0), None));
    let mut e = Editor::default();
    make(&mut e, &format!("open {ROOT}/graphs/spine.graph"));
    for no in ["show-as nothing table", "max image t 0", "max image t -1", "max nothing t 2"] {
        assert_eq!(make(&mut e, no).len(), 1, "{no}");
    }
    assert!(make(&mut e, "show-as image table").is_empty() && make(&mut e, "max image x 2").is_empty());
    make(&mut e, "rename-output image picture");
    // What was said of it goes with it (and stays, the renaming being undone).
    let a = &e.shown().unwrap().around;
    assert_eq!((a.look("picture"), a.max("picture", "x")), (Some(&Look::Table), Some(2.0)));
    assert_eq!(make(&mut e, "save-picture nothing a.png").len(), 1);
}

/// A frame of `app` drawn by `ctx`; the texts it paints, with where.
fn painted(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
    let texts = shapes(app, ctx, time, events).into_iter().filter_map(|s| match s {
        egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
        _ => None,
    });
    texts.collect()
}

/// The shapes a frame of `app` painted, those of shapes holding several among them.
fn shapes(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) -> Vec<egui::Shape> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
        time: Some(time),
        events,
        focused: true,
        ..Default::default()
    };
    app.logic(ctx);
    // What a frame asked of a file is there by the next.
    if app.editor.files.busy() {
        app.editor.settle();
    }
    let out = ctx.run_ui(input, |ui| app.draw(ui));
    let mut all = vec![];
    fn gather(s: &egui::Shape, to: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| gather(s, to)),
            s => to.push(s.clone()),
        }
    }
    out.shapes.iter().for_each(|s| gather(&s.shape, &mut all));
    out.drop_without_applying_deltas();
    all
}

#[test]
fn a_tile_is_shown_as_its_menu_says() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let t = Instant::now();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, &ctx, time, events)
    };
    app.editor.push(Command::parse("dock view centre").unwrap());
    app.editor.push(Command::parse("show-edge prim.hits shade.hits").unwrap());
    let button = "t ⏷";
    let place = loop {
        assert!(t.elapsed() < Duration::from_secs(120));
        let texts = frame(&mut app, vec![]);
        if let Some(at) = texts.iter().find(|x| x.0 == button) {
            break at.1.center();
        }
    };
    // The legend, once the picture is made: the field, 0 and the largest value.
    loop {
        assert!(t.elapsed() < Duration::from_secs(120));
        let texts = frame(&mut app, vec![]);
        if texts.iter().any(|x| x.0 == "max: 99th percentile") {
            assert!(texts.iter().any(|x| x.0 == "0"));
            break;
        }
    }
    let click = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let mut at = |app: &mut App, pos: egui::Pos2| {
        frame(app, vec![egui::Event::PointerMoved(pos)]);
        frame(app, vec![click(pos, true)]);
        frame(app, vec![click(pos, false)]);
        frame(app, vec![]);
        frame(app, vec![])
    };
    let texts = at(&mut app, place);
    let material = texts.iter().find(|x| x.0 == "material").unwrap_or_else(|| panic!("{texts:?}"));
    let texts = at(&mut app, material.1.center());
    assert_eq!(app.editor.shown().unwrap().around.look("prim_hits_shade"), Some(&Look::Field("material".into())));
    assert!(texts.iter().any(|x| x.0 == "material ⏷"), "{texts:?}");
    // The element at a pixel, each field; then as a table.
    for l in ["point 1 5 5", "pause"] {
        app.editor.push(Command::parse(l).unwrap());
    }
    let texts = at(&mut app, egui::pos2(5.0, 790.0));
    // Paused, the frame under way when it was told lands yet: no frame comes after it.
    while app.editor.live() {
        assert!(t.elapsed() < Duration::from_secs(120));
        at(&mut app, egui::pos2(5.0, 790.0));
    }
    let names: Vec<&str> = texts.iter().map(|x| x.0.as_str()).collect();
    assert!(["5, 5", "cx", "cy", "cz", "nx", "ny", "nz"].iter().all(|n| names.contains(n)), "{names:?}");
    app.editor.push(Command::parse("show-as prim_hits_shade table").unwrap());
    let texts = at(&mut app, egui::pos2(5.0, 790.0));
    assert!(texts.iter().any(|x| x.0.contains(" elements, ")) && texts.iter().any(|x| x.0 == "1,0"), "{texts:?}");
    // Saved: its words at once, as a words file has them (a window's picture never comes here).
    let file = scratch().join("tile.png");
    let words = file.with_extension("words");
    let _ = fs::remove_file(&words);
    app.editor.push(Command::parse(&format!("save-picture prim_hits_shade {}", file.display())).unwrap());
    at(&mut app, egui::pos2(5.0, 790.0));
    let shown = named(&app.editor, "prim_hits_shade").unwrap().words.clone();
    assert_eq!(mr_parts::sink::words_of(&fs::read(&words).unwrap()), *shown);
    // A tile taken out of the view, and what is not shown not saved.
    app.editor.push(Command::parse("goes prim_hits_shade nowhere").unwrap());
    at(&mut app, egui::pos2(5.0, 790.0));
    app.editor.push(Command::parse(&format!("save-picture prim_hits_shade {}", file.display())).unwrap());
    let texts = at(&mut app, egui::pos2(5.0, 790.0));
    assert!(!texts.iter().any(|x| x.0.contains(" elements, ")));
    assert!(app.editor.log.iter().any(|l| l.text.contains("the view shows no tile of it")));
}

/// The spine with an output of its colour without lighting, and the edge into the shading, which
/// is made once per way, observed.
fn both_ways() -> String {
    let text = graph_text("spine.graph");
    text.replace("edge prim.hits -> shade.hits", "edge prim.hits -> shade.hits observe seen") + "output plain = shade.colour lighting=0\n"
}

/// The values of `e` that no output node of its graph gives: what it observes.
fn observed(e: &Editor) -> Vec<String> {
    let o = e.shown().unwrap();
    let own = |name: &str| o.doc.graph().outputs.iter().any(|o| o.0 == name);
    o.session.outputs().iter().filter(|v| !own(&v.name)).map(|v| v.name.clone()).collect()
}

#[test]
fn an_edge_observed_once_per_way_is_a_tile_per_way() {
    let mut e = Editor::default();
    make(&mut e, "new");
    make(&mut e, "check off");
    assert!(make(&mut e, &format!("replace {}", both_ways().replace('\n', "\\n"))).is_empty());
    until(&mut e, "observed", |e| e.compiled() && observed(e).len() == 2);
    let names = observed(&e);
    let goes = |e: &Editor| names.iter().map(|n| e.shown().unwrap().around.goes(n)).collect::<Vec<_>>();
    use mr_parts::sink::Sink::{Nowhere, Window};
    for n in &names {
        let name = || n.clone();
        for c in [Change::Look { output: name(), look: Some(Look::Table) }, Change::Max { output: name(), field: "t".into(), max: Some(4.0) }, Change::Goes { output: name(), to: Nowhere }] {
            e.push(Command::Around(Which::Shown, c));
            assert_eq!(e.frame(), Vec::<String>::new(), "{n}");
        }
    }
    assert_eq!(goes(&e), [Nowhere, Nowhere]);
    // What is said of it reads back, as it is kept and as a script says it.
    let around = e.shown().unwrap().around.clone();
    let mut again = Around { check: around.check, ..Around::default() };
    for l in around.lines() {
        match Command::parse(&l) {
            Ok(Command::Around(_, c)) => again.take(&c),
            other => panic!("{l}: {other:?}"),
        }
    }
    assert_eq!(again, around);
    // Its edge shown again: every tile of it, and no edit.
    let version = e.shown().unwrap().doc.version();
    assert!(make(&mut e, "show-edge prim.hits shade.hits").is_empty());
    assert_eq!((goes(&e), e.shown().unwrap().doc.version()), (vec![Window, Window], version));
    assert_eq!(make(&mut e, "goes other nowhere").len(), 1);
}

#[test]
fn a_tile_of_an_edge_observed_once_per_way_stops_observing() {
    let path = scratch().join("both-ways.graph");
    fs::write(&path, both_ways()).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&[path.display().to_string()], None);
    app.editor.push(Command::parse("dock view centre").unwrap());
    let t = Instant::now();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        assert!(t.elapsed() < Duration::from_secs(120));
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, &ctx, time, events)
    };
    let mut pressed = |app: &mut App, text: &str| {
        let pos = loop {
            if let Some(x) = frame(app, vec![]).iter().find(|x| x.0 == text) {
                break x.1.center();
            }
        };
        frame(app, vec![]);
        frame(app, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(app, vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        frame(app, vec![]);
        frame(app, vec![])
    };
    // The menu of the first of its tiles.
    let texts = pressed(&mut app, "t ⏷");
    let stop = "remove the tile and stop observing";
    assert!(texts.iter().any(|x| x.0 == stop) && texts.iter().any(|x| x.0 == "remove the tile, the edge still observed"), "{texts:?}");
    pressed(&mut app, stop);
    assert!(app.editor.shown().unwrap().doc.graph().edges.iter().all(|e| e.observe.is_none()));
}

#[test]
fn how_an_edge_made_once_per_way_came_out_is_shown() {
    let path = scratch().join("both-ways-made.graph");
    fs::write(&path, both_ways()).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&[path.display().to_string()], None);
    let edge = "prim.hits -> shade.hits";
    let t = Instant::now();
    let mut time = 0.0;
    let mut frame = |app: &mut App| {
        assert!(t.elapsed() < Duration::from_secs(120));
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, &ctx, time, vec![])
    };
    while app.editor.shown().is_none() {
        frame(&mut app);
    }
    for c in ["pick edge prim.hits shade.hits", "check off"] {
        app.editor.push(Command::parse(c).unwrap_or_else(|e| panic!("{c}: {e}")));
    }
    while !(app.editor.compiled() && observed(&app.editor).len() == 2) {
        frame(&mut app);
    }
    frame(&mut app);
    let texts = frame(&mut app);
    let o = app.editor.shown().unwrap();
    let status = o.session.status().unwrap();
    assert_eq!(status.made_from.len(), status.edges.len());
    let made: Vec<_> = status.edges.iter().zip(&status.made_from).filter(|m| m.1 == edge).map(|m| m.0.clone()).collect();
    assert!(made.len() == 2 && made.iter().all(|m| m.edge != edge), "{made:?}");
    // The inspector: each of them, by its own ends.
    assert!(!texts.iter().any(|x| x.0 == "nothing yet"), "{texts:?}");
    for m in &made {
        assert!(texts.iter().any(|x| x.0 == m.edge), "{}: {texts:?}", m.edge);
    }
    // The canvas: what its wire says.
    let scene = scene::Shown { graph: o.doc.graph(), layout: &o.doc.layout, library: &app.editor.library, reasons: &[], failure: None, status: Some(status), building: &[], form: Form::Full, outside: app.editor.outside(o) };
    let scene = Scene::of(&scene, &mut |_, _, _| [10.0, 10.0]);
    let line = scene.lines.iter().find(|l| matches!(&l.item, Item::Edge(id) if id.to_string() == edge)).unwrap();
    assert_eq!(line.how, made);
    // The status pane: each of its rows is the edge.
    let rows = report::groups(o, &app.editor.library, None).into_iter().find(|g| g.key == "edges").unwrap().rows;
    for m in &made {
        let row = rows.iter().find(|r| r[0].text == m.edge).unwrap();
        assert!(matches!(&row[0].item, Some(Item::Edge(id)) if id.to_string() == edge), "{:?}", row[0].item);
    }
}

#[test]
fn the_file_picker_is_as_wide_as_its_paths_and_cuts_their_beginnings() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[], None);
    // One path wider than the least width, one wider than the window, both graphs.
    let tmp = scratch().display().to_string();
    let wide = format!("{tmp}/{}useful-end.graph", "a-start/".repeat(3));
    let wider = format!("{tmp}/{}far-end.graph", "a-very-long-common-start/".repeat(40));
    for p in [&wide, &wider] {
        fs::create_dir_all(std::path::Path::new(p).parent().unwrap()).unwrap();
        fs::copy(format!("{ROOT}/graphs/spine.graph"), p).unwrap();
    }
    let mut texts = painted(&mut app, &ctx, 0.0, vec![]);
    app.editor.recent = vec![wide.clone().into(), wider.into()];
    // Listed: in the tree, both would be folded into their kind.
    app.editor.push(Command::parse("picker list").unwrap());
    app.editor.push(Command::parse("ask file").unwrap());
    for k in 1..4 {
        texts = painted(&mut app, &ctx, k as f64 / 60.0, vec![]);
    }
    let whole = texts.iter().find(|t| t.0 == wide).unwrap_or_else(|| panic!("{texts:?}"));
    let unwrapped = ctx.fonts_mut(|f| f.layout_no_wrap(wide.clone(), egui::FontId::proportional(13.0), egui::Color32::WHITE).size().x);
    assert!(whole.1.width() > 460.0 && whole.1.width() >= unwrapped - 1.0, "{whole:?} {unwrapped}");
    let cut = texts.iter().find(|t| t.0.ends_with("far-end.graph")).unwrap_or_else(|| panic!("{texts:?}"));
    assert!(cut.0.starts_with('…') && cut.1.max.x <= 1200.0, "{cut:?}");
    // Measured by characters: cut where asked, as much kept as fits.
    let chars = |s: &str| s.chars().count() as f32;
    assert_eq!(mr_editor::choose::shortened("abcdef", 4.0, true, chars), "…def");
    assert_eq!(mr_editor::choose::shortened("abcdef", 4.0, false, chars), "abc…");
    assert_eq!(mr_editor::choose::shortened("abcdef", 6.0, true, chars), "abcdef");
}

#[test]
fn fullscreen_shows_the_pane_pressed_in_last() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        painted(app, &ctx, time, events)
    };
    app.editor.push(Command::parse("show keys").unwrap());
    let mut texts = vec![];
    for _ in 0..3 {
        texts = frame(&mut app, vec![]);
    }
    // A press inside the Keys pane, away from its tab bar.
    let tab = texts.iter().find(|t| t.0.contains("Keys")).unwrap_or_else(|| panic!("{texts:?}")).1;
    let inside = tab.center() + egui::vec2(0.0, 60.0);
    let click = |pressed| egui::Event::PointerButton { pos: inside, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    app.editor.push(Command::parse("show graph").unwrap());
    frame(&mut app, vec![]);
    assert_eq!(app.editor.view.active.map(|p| p.name()), Some("graph"));
    frame(&mut app, vec![egui::Event::PointerMoved(inside)]);
    frame(&mut app, vec![click(true)]);
    frame(&mut app, vec![click(false)]);
    assert_eq!(app.editor.view.active.map(|p| p.name()), Some("keys"));
    app.editor.push(Command::parse("fullscreen on").unwrap());
    frame(&mut app, vec![]);
    let texts = frame(&mut app, vec![]);
    let names: Vec<&str> = texts.iter().map(|t| t.0.as_str()).collect();
    // Keys alone: no toolbar, no canvas; the keys' table.
    assert!(!names.contains(&"📂 Open") && names.contains(&"F11"), "{names:?}");
    assert_eq!(app.editor.alone().map(|p| p.name()), Some("keys"));
}

#[test]
fn paused_an_edit_waits_until_it_runs_again() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, &ctx, time, events)
    };
    let t = Instant::now();
    let given = |app: &App, name: &str| app.editor.shown().is_some_and(|s| s.session.outputs().iter().any(|o| o.name == name));
    while !given(&app, "image") {
        frame(&mut app, vec![]);
        assert!(t.elapsed() < Duration::from_secs(120), "no frame");
    }
    let paused = mr_editor::ui::paused();
    assert_eq!(paused, "⏸ paused (Ctrl+P runs)", "the keys that run it, as the keys say");
    assert!(!frame(&mut app, vec![]).iter().any(|t| t.0 == paused));
    // Ctrl+P pauses; the view says so.
    let key = |pressed| egui::Event::Key { key: egui::Key::P, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::COMMAND };
    frame(&mut app, vec![key(true), key(false)]);
    frame(&mut app, vec![]);
    assert!(app.editor.paused);
    let started = app.editor.shown().unwrap().session.counts().0;
    app.editor.push(Command::parse("rename-output image picture").unwrap());
    for _ in 0..20 {
        assert!(frame(&mut app, vec![]).iter().any(|t| t.0 == paused));
    }
    assert_eq!(app.editor.shown().unwrap().session.counts().0, started);
    assert!(given(&app, "image"));
    // Running again, the graph as it now stands.
    app.editor.push(Command::parse("run").unwrap());
    while !given(&app, "picture") {
        frame(&mut app, vec![]);
        assert!(t.elapsed() < Duration::from_secs(120), "not followed");
    }
}

#[test]
fn the_canvas_stays_where_it_is_when_the_program_lands() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[format!("{ROOT}/graphs/spine.graph")], None);
    // A narrow graph pane: a state said at length took more rows than a short one.
    for c in ["dock graph left", "dock-size left 0.12"] {
        app.editor.push(Command::parse(c).unwrap());
    }
    let t = Instant::now();
    let mut time = 0.0;
    let mut strip = |app: &mut App| {
        assert!(t.elapsed() < Duration::from_secs(120));
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        let texts = painted(app, &ctx, time, vec![]);
        texts.iter().find(|x| x.0.starts_with("default kernel")).map(|x| x.1.min.y)
    };
    let mut ys = vec![];
    while app.editor.shown().is_none() || !app.editor.compiled() {
        ys.extend(strip(&mut app));
    }
    (0..3).for_each(|_| ys.extend(strip(&mut app)));
    assert!(ys.len() > 3);
    assert!(ys.iter().all(|y| *y == ys[0]), "{ys:?}");
}

#[test]
fn the_preferences_hold_what_the_kept_files_hold_that_the_user_sets() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[], None);
    app.editor.push(Command::parse("preferences on").unwrap());
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 0.1;
        painted(app, &ctx, time, events)
    };
    (0..3).for_each(|_| drop(frame(&mut app, vec![])));
    let texts = frame(&mut app, vec![]);
    for name in ["interface scale", "text scale", "fly speed", "frame cap", "rate wanted"] {
        assert!(texts.iter().any(|t| t.0 == name), "{name}: {texts:?}");
    }
    let click = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    // A rate turned on takes its usual value, and off again none.
    for (name, on) in [("frame cap", Some(60.0)), ("rate wanted", Some(30.0)), ("frame cap", None)] {
        let at = texts.iter().find(|t| t.0 == name).unwrap().1.center();
        for e in [egui::Event::PointerMoved(at), click(at, true), click(at, false)] {
            frame(&mut app, vec![e]);
        }
        frame(&mut app, vec![]);
        let now = if name == "frame cap" { app.editor.cap } else { app.editor.want };
        assert_eq!(now, on, "{name}");
    }
    assert_eq!(app.editor.want, Some(30.0));
}

#[test]
fn every_window_carries_the_icon_drawn_in_code() {
    use mr_editor::icon;
    let side = icon::SIDE as usize;
    let rgba = icon::rgba(icon::SIDE);
    assert_eq!(rgba.len(), side * side * 4);
    let at = |x: usize, y: usize| &rgba[(y * side + x) * 4..][..4];
    // Transparent around, opaque inside, each face's shade where a pixel is wholly on it.
    assert!([(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)].iter().all(|&(x, y)| at(x, y)[3] == 0));
    assert_eq!(at(side / 2, side / 2)[3], 255);
    for shade in icon::SHADES {
        assert!(rgba.chunks(4).any(|p| p[..3] == shade && p[3] == 255), "{shade:?}");
    }
    assert!(rgba.chunks(4).any(|p| p[3] > 0 && p[3] < 255), "smooth edges");
    assert_eq!(icon::rgba(16).len(), 16 * 16 * 4);
    // The main window's and a popped-out pane's.
    assert!(Arc::ptr_eq(icon::viewport("x").icon.as_ref().unwrap(), &icon::data()));
    // As a backend of native windows takes a pane's window: its builder.
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    let builders = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
    let seen = builders.clone();
    egui::Context::set_immediate_viewport_renderer(move |ctx, mut v| {
        seen.borrow_mut().push(v.builder.clone());
        let mut input = egui::RawInput { viewport_id: v.ids.this, ..Default::default() };
        input.viewports.insert(v.ids.this, Default::default());
        ctx.run_ui(input, |ui| (v.viewport_ui_cb)(ui)).drop_without_applying_deltas();
    });
    let mut app = App::new(&[], None);
    app.editor.push(Command::parse("dock keys window").unwrap());
    for k in 0..3 {
        let input = egui::RawInput { time: Some(k as f64 * 0.1), ..Default::default() };
        app.logic(&ctx);
        ctx.run_ui(input, |ui| app.draw(ui)).drop_without_applying_deltas();
    }
    let builders = builders.borrow();
    assert!(!builders.is_empty());
    assert!(builders.iter().all(|b| b.icon.as_ref().is_some_and(|i| Arc::ptr_eq(i, &icon::data()))));
}

#[test]
fn a_long_log_is_laid_out_only_where_it_changed_or_is_seen() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[], None);
    app.editor.push(Command::parse("dock log centre").unwrap());
    let said = |app: &mut App, from: usize, n: usize| {
        for i in from..from + n {
            app.editor.say("", format!("line {i}, said at some length to wrap now and then {}", "x".repeat(i % 120)));
        }
    };
    said(&mut app, 0, 3000);
    let mut time = 0.0;
    let mut laid = |app: &mut App| {
        time += 0.1;
        let before = mr_editor::ui::laid_count();
        let texts = painted(app, &ctx, time, vec![]);
        (mr_editor::ui::laid_count() - before, texts)
    };
    // The first frame measures every row; the next ones lay out only the rows seen.
    let (first, _) = laid(&mut app);
    assert!(first >= 3000 * 4, "{first}");
    for _ in 0..5 {
        let (n, texts) = laid(&mut app);
        assert!(n < 400, "{n}");
        // Held at the bottom: the last line is shown.
        assert!(texts.iter().any(|t| t.0.starts_with("line 2999,")), "{texts:?}");
    }
    // A line more: that row measured, no other again.
    said(&mut app, 3000, 1);
    let (n, _) = laid(&mut app);
    assert!(n < 400, "{n}");
    // Held at the bottom, it goes down to it in the next frame.
    let (n, texts) = laid(&mut app);
    assert!(n < 400, "{n}");
    assert!(texts.iter().any(|t| t.0.starts_with("line 3000,")), "{texts:?}");
}

/// Where a mark is seen: on a tile of the view (its frame and its label on its colour) and on the
/// canvas's state row (its label, cut maybe, on its colour).
#[derive(Debug, PartialEq)]
struct Seen {
    tile: bool,
    canvas: bool,
}

fn seen(shapes: &[egui::Shape], m: &mr_editor::ui::Mark) -> Seen {
    let framed = shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.stroke.width == 3.0 && r.stroke.color == m.colour));
    let filled = shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == m.colour));
    let texts = || shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = s { Some(&t.galley) } else { None });
    let labelled = texts().any(|g| g.text() == m.label);
    let on_colour = |g: &egui::Galley| g.job.sections.first().is_some_and(|s| s.format.background == m.colour);
    let cut = |g: &egui::Galley| !g.text().is_empty() && m.label.starts_with(g.text().trim_end_matches('…'));
    Seen { tile: framed && filled && labelled, canvas: texts().any(|g| on_colour(g) && cut(g)) }
}

/// The size of the first picture among `shapes` (a mesh of a texture not the fonts').
fn pictured(ctx: &egui::Context, shapes: &[egui::Shape]) -> Option<[u32; 2]> {
    let shown = |s: &egui::Shape| match s {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.texture_id),
        _ => None,
    };
    let size = ctx.tex_manager().read().meta(shapes.iter().find_map(shown)?)?.size;
    Some(size.map(|n| n as u32))
}

#[test]
fn a_paused_or_failed_run_is_marked_on_its_pictures_and_its_canvas() {
    use mr_editor::{session::State, ui::mark};
    for place in ["centre", "window"] {
        let ctx = egui::Context::default();
        let mut app = App::new(&[format!("{ROOT}/graphs/columns.graph")], None);
        for c in world_lines(&mr_testing::graph("columns.graph")).iter().map(String::as_str).chain(["check off", &format!("dock view {place}")]) {
            app.editor.push(Command::parse(c).unwrap());
        }
        let t = Instant::now();
        let mut time = 0.0;
        let mut frame = |app: &mut App| {
            assert!(t.elapsed() < Duration::from_secs(120), "{place}");
            time += 1.0 / 60.0;
            std::thread::sleep(Duration::from_millis(1));
            shapes(app, &ctx, time, vec![])
        };
        let state = |app: &App| app.editor.shown().unwrap().session.state();
        // Running, its tile's picture is of a frame at the size the tile asks (the first frames
        // can be of the graph's own): the frames after it are the same.
        let sized = |app: &App, drawn: &[egui::Shape]| {
            pictured(&ctx, drawn).is_some_and(|p| Some(p) == app.editor.shown().unwrap().session.size())
        };
        let mut drawn = frame(&mut app);
        while !(matches!(state(&app), State::Runs { .. }) && sized(&app, &drawn)) {
            drawn = frame(&mut app);
        }
        // Running as shown: nothing marked, nothing any mark would say.
        assert_eq!(mark(&state(&app), false), None);
        let drawn = frame(&mut app);
        let paused = mark(&state(&app), true).unwrap();
        assert_eq!(seen(&drawn, &paused), Seen { tile: false, canvas: false }, "{place}");
        let output = app.editor.shown().unwrap().session.outputs()[0].name.clone();
        let file = scratch().join(format!("marked-{place}.png"));
        let words = file.with_extension("words");
        let saved = |app: &mut App, frame: &mut dyn FnMut(&mut App) -> Vec<egui::Shape>| {
            let _ = fs::remove_file(&words);
            app.editor.push(Command::parse(&format!("save-picture {output} {}", file.display())).unwrap());
            frame(app);
            let drawn = frame(app);
            app.editor.settle();
            (fs::read(&words).unwrap(), drawn)
        };
        let (running, _) = saved(&mut app, &mut frame);
        // Paused: marked on the tile and the canvas alike; the frame under way lands, then none.
        app.editor.push(Command::parse("pause").unwrap());
        while app.editor.live() {
            frame(&mut app);
        }
        // The first save given up (a window's picture never comes here), its tile drawn as ever.
        std::thread::sleep(Duration::from_secs(4));
        frame(&mut app);
        assert_eq!(mark(&state(&app), true), Some(paused.clone()));
        assert_eq!(seen(&frame(&mut app), &paused), Seen { tile: true, canvas: true }, "{place}");
        // A picture saved paused: the same bytes, the tile unmarked while the window's is taken.
        let (stopped, drawn) = saved(&mut app, &mut frame);
        assert_eq!(stopped, running, "{place}");
        assert_eq!(seen(&drawn, &paused), Seen { tile: false, canvas: true }, "{place}");
        std::thread::sleep(Duration::from_secs(4));
        frame(&mut app);
        // Failed (the march refuses a camera that is not level): its first line, paused or not.
        app.editor.push(Command::parse("run").unwrap());
        let level = app.editor.pose.unwrap();
        app.editor.pose = Some(mr_parts::flown::Pose { pitch: -0.5, ..level });
        while !matches!(state(&app), State::Failed(_)) {
            frame(&mut app);
        }
        let State::Failed(why) = state(&app) else { unreachable!() };
        let failed = mark(&state(&app), false).unwrap();
        assert_eq!(failed.label, format!("failed at {}: {}", why.at, why.reason.lines().next().unwrap()));
        assert_eq!(mark(&state(&app), true), Some(failed.clone()));
        frame(&mut app);
        assert_eq!(seen(&frame(&mut app), &failed), Seen { tile: true, canvas: true }, "{place}");
        // Restarted level, it runs as shown and is marked no more.
        app.editor.pose = Some(level);
        app.editor.push(Command::parse("restart").unwrap());
        while !matches!(state(&app), State::Runs { .. }) {
            frame(&mut app);
        }
        frame(&mut app);
        let drawn = frame(&mut app);
        assert_eq!(seen(&drawn, &failed), Seen { tile: false, canvas: false }, "{place}");
        assert_eq!(seen(&drawn, &paused), Seen { tile: false, canvas: false }, "{place}");
    }
}

#[test]
fn the_open_picker_shows_the_graph_files_as_a_tree_folded_by_the_arrows_or_listed() {
    let ctx = egui::Context::default();
    let mut app = App::new(&[], None);
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 1.0 / 60.0;
        painted(app, &ctx, time, events)
    };
    let key = |k| vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
    let has = |texts: &[(String, egui::Rect)], what: &str| texts.iter().any(|t| t.0.contains(what));
    app.editor.push(Command::parse("ask file").unwrap());
    let mut texts = vec![];
    for _ in 0..4 {
        texts = frame(&mut app, vec![]);
    }
    // Folded: the first rank's branches with their counts, no file of them.
    assert!(has(&texts, "▸ query_hits  (") && has(&texts, "tree") && !has(&texts, "spine.graph"), "{texts:?}");
    // From New down to the first branch; the right arrow opens it, the left folds it again.
    frame(&mut app, key(egui::Key::ArrowDown));
    frame(&mut app, key(egui::Key::ArrowRight));
    let texts = frame(&mut app, vec![]);
    assert!(has(&texts, "▾ face_hits  (5)") && has(&texts, "▸ dense_grid → dda  (2)"), "{texts:?}");
    frame(&mut app, key(egui::Key::ArrowLeft));
    let texts = frame(&mut app, vec![]);
    assert!(has(&texts, "▸ face_hits  (5)") && !has(&texts, "▸ dense_grid → dda"), "{texts:?}");
    // Typed words open every branch of a match and hide the others.
    frame(&mut app, vec![egui::Event::Text("async".into())]);
    frame(&mut app, vec![]);
    let texts = frame(&mut app, vec![]);
    assert!(has(&texts, "spine-async.graph") && !has(&texts, "face_hits  ("), "{texts:?}");
    // Listed, as it was, and kept so.
    app.editor.push(Command::parse("picker list").unwrap());
    frame(&mut app, vec![]);
    let texts = frame(&mut app, vec![]);
    assert!(app.editor.picker_list && has(&texts, "graphs/") && !has(&texts, "query_hits  ("), "{texts:?}");
    // Listed, the header over it orders it, and its choice is kept as the command makes it.
    assert!(has(&texts, "order by") && has(&texts, "name ▲") && !has(&texts, "▼"), "{texts:?}");
    app.editor.push(Command::parse("picker-sort nodes down").unwrap());
    frame(&mut app, vec![]);
    let texts = frame(&mut app, vec![]);
    assert!(has(&texts, "nodes ▼") && !has(&texts, "name ▲"), "{texts:?}");
}

/// An app drawn frame after frame by `ctx`, at most two minutes in all; the texts each paints.
fn framer(ctx: &egui::Context) -> impl FnMut(&mut App) -> Vec<(String, egui::Rect)> + '_ {
    let (t, mut time) = (Instant::now(), 0.0);
    move |app: &mut App| {
        assert!(t.elapsed() < Duration::from_secs(120));
        time += 1.0 / 60.0;
        std::thread::sleep(Duration::from_millis(1));
        painted(app, ctx, time, vec![])
    }
}

/// The shipped spine written where a test may save it, opened in `app` (with the preferences
/// `before` set first).
fn spine_opened(name: &str, before: &[&str]) -> (App, std::path::PathBuf) {
    let path = scratch().join(name);
    fs::write(&path, graph_text("spine.graph")).unwrap();
    let mut app = App::new(&[], None);
    for c in before.iter().copied().chain([format!("open {}", path.display()).as_str()]) {
        app.editor.push(Command::parse(c).unwrap_or_else(|e| panic!("{c}: {e}")));
    }
    (app, path)
}

#[test]
fn the_switch_shows_the_graph_as_text_and_back_its_document_unchanged() {
    let ctx = egui::Context::default();
    let mut frame = framer(&ctx);
    let (mut app, _) = spine_opened("switched.graph", &[]);
    while app.editor.shown().is_none() {
        frame(&mut app);
    }
    let (text, version) = (app.editor.shown().unwrap().doc.text(), app.editor.shown().unwrap().doc.version());
    assert!(!app.editor.shown().unwrap().as_text);
    let shows_text = |texts: &[(String, egui::Rect)]| texts.iter().any(|t| t.0 == text);
    assert!(!shows_text(&frame(&mut app)));
    for (form, as_text) in [("form text", true), ("form graph", false), ("form text", true)] {
        app.editor.push(Command::parse(form).unwrap());
        frame(&mut app);
        let texts = frame(&mut app);
        let o = app.editor.shown().unwrap();
        assert_eq!((o.as_text, shows_text(&texts)), (as_text, as_text), "{form}");
        assert_eq!((o.doc.text(), o.doc.version(), o.doc.dirty()), (text.clone(), version, false), "{form}");
    }
}

#[test]
fn with_the_preference_set_a_graph_opens_as_text() {
    let ctx = egui::Context::default();
    let mut frame = framer(&ctx);
    let (mut app, _) = spine_opened("opened-as-text.graph", &["open-as-text on"]);
    while app.editor.shown().is_none() {
        frame(&mut app);
    }
    frame(&mut app);
    let texts = frame(&mut app);
    let o = app.editor.shown().unwrap();
    assert!(app.editor.open_as_text && o.as_text);
    assert!(texts.iter().any(|t| t.0 == o.doc.text()), "{texts:?}");
    // The switch works as ever.
    app.editor.push(Command::parse("form graph").unwrap());
    frame(&mut app);
    let texts = frame(&mut app);
    assert!(!app.editor.shown().unwrap().as_text && !texts.iter().any(|t| t.0 == app.editor.shown().unwrap().doc.text()));
}

#[test]
fn the_text_notes_how_an_edge_came_out_and_a_reason_and_the_file_holds_neither() {
    let ctx = egui::Context::default();
    let mut frame = framer(&ctx);
    let (mut app, path) = spine_opened("noted.graph", &["check off", "form text"]);
    let ran = |e: &Editor| e.compiled() && e.shown().is_some_and(|o| o.session.status().is_some());
    while !ran(&app.editor) {
        frame(&mut app);
    }
    app.editor.push(Command::parse("form text").unwrap());
    frame(&mut app);
    let texts = frame(&mut app);
    // A note: painted apart from the text, which holds no such words.
    let note = |texts: &[(String, egui::Rect)], said: &str| texts.iter().find(|t| t.0.contains(said) && !t.0.contains("node ")).map(|t| t.0.clone());
    // An edge fused or stored: what the program says of it, without its ends.
    let status = app.editor.shown().unwrap().session.status().unwrap().clone();
    let fusion = |h: &mr_core::EdgeHow| matches!(h, mr_core::EdgeHow::Fused | mr_core::EdgeHow::Stored(_));
    let made = status.edges.iter().find(|m| fusion(&m.how)).expect("an edge fused or stored");
    let said = made.to_string();
    let said = said.strip_prefix(&made.edge).unwrap().trim_start_matches(": ").split("; ").next().unwrap().to_string();
    let fused = note(&texts, &said).unwrap_or_else(|| panic!("{said}: {texts:?}"));
    // A knob no component has: the reason, noted on its node's line.
    let node = app.editor.shown().unwrap().doc.graph().nodes[0].id.clone();
    app.editor.push(Command::parse(&format!("knob {node} nonesuch 1")).unwrap());
    while app.editor.shown().unwrap().session.reasons().is_empty() {
        frame(&mut app);
    }
    frame(&mut app);
    let texts = frame(&mut app);
    let reason = app.editor.shown().unwrap().session.reasons()[0].reason.clone();
    let noted = note(&texts, &reason).unwrap_or_else(|| panic!("{reason}: {texts:?}"));
    // Saved, the file is the text alone.
    app.editor.push(Command::parse("save").unwrap());
    app.editor.settle();
    let saved = fs::read_to_string(&path).unwrap();
    assert_eq!(saved, app.editor.shown().unwrap().doc.text());
    assert!(saved.contains("nonesuch") && !saved.contains(&noted) && !saved.contains(&fused), "{saved}");
}
