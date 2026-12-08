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
    let mut missing = vec![];
    for (component, make) in mr_parts::library().components() {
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
                for held in 0..1u32 << parts.parts.len() {
                    let v = p.holding(held);
                    assert_eq!(v.category, p.category, "{component}.{} holding {held:#b}", p.name);
                }
            }
            named.push((p.ty, p.ty_name, category.named()));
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
    clashes.sort();
    clashes.dedup();
    assert!(clashes.is_empty(), "{}", clashes.join("\n"));
}
