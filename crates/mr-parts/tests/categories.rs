//! Each edge type's category (`mr_core::Category`), as its edge type declares it with its port:
//! every port of every component of the library has one, named and said in a sentence, one
//! name per Rust type and one Rust type per name. Names no part: the types are found through
//! the library's ports.
use std::any::TypeId;

/// Each Rust type of the library's ports as declared (holding no part), with its whole
/// category name, once per port; a port without a category or a sentence named.
#[test]
fn every_port_type_declares_one_category_of_its_own() {
    let mut named: Vec<(TypeId, &'static str, String)> = vec![];
    let mut whole = vec![];
    let mut elements = vec![];
    let mut missing = vec![];
    let library = mr_parts::library();
    for (component, make) in library.components() {
        let c = make();
        for p in c.inputs.iter().chain(&c.outputs) {
            let Some(category) = p.category.filter(|k| !k.name.is_empty()) else {
                missing.push(format!("{component}.{}: {} declares no category", p.name, p.ty_name));
                continue;
            };
            let mut said = Some(&category);
            while let Some(k) = said {
                if k.doc.trim().is_empty() {
                    missing.push(format!("{component}.{}: category `{}` says nothing", p.name, k.name));
                }
                said = k.of;
            }
            if let Some(parts) = &p.parts {
                for held in parts.sets_checked() {
                    let v = p.holding(held);
                    assert_eq!(v.category, p.category, "{component}.{} holding {held:#b}", p.name);
                }
            }
            named.push((p.ty, p.ty_name, category.named()));
            whole.push((component, p.name, category));
            let mut inside = category.of;
            while let Some(e) = inside {
                elements.push((component, p.name, e));
                inside = e.of;
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    let mut clashes = vec![];
    for (k, (ty, ty_name, name)) in named.iter().enumerate() {
        for (other_ty, other_name, other) in &named[..k] {
            if ty == other_ty && name != other {
                clashes.push(format!("{ty_name} named both `{name}` and `{other}`"));
            }
            if ty != other_ty && name == other {
                clashes.push(format!("`{name}` names both {ty_name} and {other_name}"));
            }
        }
    }
    // No element's name is the word of another port type's category.
    for (component, port, e) in &elements {
        for (other, other_port, k) in &whole {
            if k.of.is_none() && k.name == e.name && *k != **e {
                clashes.push(format!(
                    "`{}`: the element of {component}.{port} and the category of {other}.{other_port} differ",
                    e.name
                ));
            }
        }
    }
    clashes.sort();
    clashes.dedup();
    assert!(clashes.is_empty(), "{}", clashes.join("\n"));
}

/// Every type a port of the library carries (so every type of a shipped structure) says what it is
/// in one sentence; a container's reads "A NAME of ELEMENT: ..." in its element's own words.
#[test]
fn every_port_type_says_what_it_is_in_a_sentence() {
    let mut types = vec![];
    for (component, make) in mr_parts::library().components() {
        for p in make().inputs.iter().chain(&make().outputs) {
            let k = p.category.unwrap_or_else(|| panic!("{component}.{}: no category", p.name));
            let said = k.sentence();
            let one = said.ends_with('.') && !said.contains(". ");
            assert!(one, "{component}.{}: {said:?}", p.name);
            if let Some(e) = k.of {
                assert!(said.starts_with(&format!("A {} of {}: ", k.name, e.named())), "{said}");
                assert!(said.to_lowercase().ends_with(&e.sentence().to_lowercase()), "{said}");
            }
            if !types.contains(&p.ty) {
                types.push(p.ty);
            }
        }
    }
    assert!(types.len() > 20, "{} types", types.len());
}

/// Every field of the library whose elements carry colour is seen: an edge type offers an
/// observer of it, holding any set of its elements' parts.
#[test]
fn every_field_of_colours_is_seen() {
    let observers = mr_parts::observers();
    let (mut unseen, mut fields) = (vec![], 0);
    for (component, make) in mr_parts::library().components() {
        let c = make();
        for p in c.inputs.iter().chain(&c.outputs) {
            let coloured = p.category.is_some_and(|k| {
                k.name == "field" && k.of.is_some_and(|e| e.carries(&mr_parts::image::COLOUR))
            });
            if !coloured {
                continue;
            }
            fields += 1;
            let held = p.parts.as_ref().map_or(vec![0], |parts| parts.sets_checked());
            for held in held {
                let ty = if p.parts.is_some() { p.holding(held).ty } else { p.ty };
                if !observers.iter().any(|o| o.ty == ty) {
                    let name = p.ty_name;
                    unseen.push(format!("{component}.{}: no observer of {name}", p.name));
                }
            }
        }
    }
    assert!(unseen.is_empty(), "{}", unseen.join("\n"));
    assert!(fields > 0, "no field of colours in the library");
}
