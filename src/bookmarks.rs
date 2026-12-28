use super::*;

fn collect_named_dests_from_dict(
    doc: &Document,
    dests_dict: &Dictionary,
    out: &mut HashMap<Vec<u8>, ObjectId>,
) {
    for (name, val) in dests_dict.iter() {
        if let Some(pid) = resolve_dest_page_id(doc, val, out) {
            out.insert(name.clone(), pid);
        }
    }
}

fn collect_named_dests_tree(
    doc: &Document,
    node: &Dictionary,
    visited: &mut HashSet<ObjectId>,
    out: &mut HashMap<Vec<u8>, ObjectId>,
    depth: usize,
) {
    if depth > 64 {
        return;
    }
    if let Ok(kids_obj) = node.get(b"Kids") {
        if let Some(Object::Array(kids)) = deref_obj(doc, kids_obj) {
            for kid in kids {
                if let Object::Reference(id) = kid {
                    if !visited.insert(*id) {
                        continue;
                    }
                }
                if let Some(Object::Dictionary(kid_dict)) = deref_obj(doc, kid) {
                    collect_named_dests_tree(doc, kid_dict, visited, out, depth + 1);
                }
            }
        }
    }
    if let Ok(names_obj) = node.get(b"Names") {
        if let Some(Object::Array(arr)) = deref_obj(doc, names_obj) {
            for pair in arr.as_chunks::<2>().0 {
                let key = match deref_obj(doc, &pair[0]) {
                    Some(Object::String(b, _)) => b.clone(),
                    Some(Object::Name(n)) => n.clone(),
                    _ => continue,
                };
                if let Some(pid) = resolve_dest_page_id(doc, &pair[1], out) {
                    out.insert(key, pid);
                }
            }
        }
    }
}

// Follow /D wrappers iteratively so cyclic or deeply nested destinations fail closed.
fn destination<'a>(doc: &'a Document, mut obj: &'a Object) -> Option<&'a Object> {
    for _ in 0..64 {
        match deref_obj(doc, obj)? {
            Object::Dictionary(dict) => obj = dict.get(b"D").ok()?,
            value => return Some(value),
        }
    }
    None
}

fn resolve_dest_page_id(
    doc: &Document,
    dest_obj: &Object,
    named_dests: &HashMap<Vec<u8>, ObjectId>,
) -> Option<ObjectId> {
    let resolved = destination(doc, dest_obj)?;
    match resolved {
        Object::Array(arr) => arr.first().and_then(|first| match first {
            Object::Reference(id) => Some(*id),
            _ => None,
        }),
        Object::Name(key) | Object::String(key, _) => named_dests.get(key).copied(),
        _ => None,
    }
}

fn resolve_dest_page_num(
    doc: &Document,
    dest_obj: &Object,
    page_id_to_num: &HashMap<ObjectId, u32>,
    ordered_pages: &[ObjectId],
    named_dests: &HashMap<Vec<u8>, ObjectId>,
) -> Option<u32> {
    let resolved = destination(doc, dest_obj)?;
    match resolved {
        Object::Array(arr) => match arr.first()? {
            Object::Reference(id) => page_id_to_num.get(id).copied(),
            Object::Integer(idx) => {
                let idx = *idx;
                if idx >= 0 && (idx as usize) < ordered_pages.len() {
                    Some(idx as u32 + 1)
                } else {
                    None
                }
            }
            _ => None,
        },
        Object::Name(key) | Object::String(key, _) => {
            let pid = named_dests.get(key)?;
            page_id_to_num.get(pid).copied()
        }
        _ => None,
    }
}

pub(super) fn extract_bookmarks_from_doc(doc: &Document) -> Vec<Bookmark> {
    let pages = doc.get_pages();
    if pages.is_empty() {
        return Vec::new();
    }
    let ordered_pages: Vec<ObjectId> = pages.values().copied().collect();
    let page_id_to_num: HashMap<ObjectId, u32> = pages.into_iter().map(|(n, id)| (id, n)).collect();

    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Ok(outlines_obj) = catalog.get(b"Outlines") else {
        return Vec::new();
    };
    let Some(Object::Dictionary(outlines_dict)) = deref_obj(doc, outlines_obj) else {
        return Vec::new();
    };

    let mut named_dests = HashMap::new();
    if let Ok(dests_obj) = catalog.get(b"Dests") {
        if let Some(Object::Dictionary(d)) = deref_obj(doc, dests_obj) {
            collect_named_dests_from_dict(doc, d, &mut named_dests);
        }
    }
    if let Ok(names_obj) = catalog.get(b"Names") {
        if let Some(Object::Dictionary(names_dict)) = deref_obj(doc, names_obj) {
            if let Ok(dests_tree_obj) = names_dict.get(b"Dests") {
                if let Some(Object::Dictionary(tree_dict)) = deref_obj(doc, dests_tree_obj) {
                    collect_named_dests_tree(
                        doc,
                        tree_dict,
                        &mut HashSet::new(),
                        &mut named_dests,
                        0,
                    );
                }
            }
        }
    }

    let mut result = Vec::new();
    let mut visited = HashSet::new();

    #[derive(Clone, Copy)]
    struct Destinations<'a> {
        page_id_to_num: &'a HashMap<ObjectId, u32>,
        ordered_pages: &'a [ObjectId],
        named_dests: &'a HashMap<Vec<u8>, ObjectId>,
    }
    fn walk(
        doc: &Document,
        first_ref: Option<ObjectId>,
        lookup: Destinations<'_>,
        visited: &mut HashSet<ObjectId>,
        out: &mut Vec<Bookmark>,
        depth: usize,
    ) {
        if depth > 64 {
            return;
        }
        let Destinations {
            page_id_to_num,
            ordered_pages,
            named_dests,
        } = lookup;
        let mut cur = first_ref;
        while let Some(id) = cur {
            if !visited.insert(id) {
                break;
            }
            let Ok(dict) = doc.get_dictionary(id) else {
                break;
            };
            let title = dict
                .get(b"Title")
                .ok()
                .and_then(|o| deref_obj(doc, o))
                .and_then(|o| match o {
                    Object::String(b, _) => Some(decode_pdf_text(b)),
                    _ => None,
                })
                .unwrap_or_default();

            let page_num = if let Ok(dest) = dict.get(b"Dest") {
                resolve_dest_page_num(doc, dest, page_id_to_num, ordered_pages, named_dests)
            } else if let Ok(action_obj) = dict.get(b"A") {
                deref_obj(doc, action_obj)
                    .and_then(|o| o.as_dict().ok())
                    .and_then(|act| {
                        let s = act
                            .get(b"S")
                            .ok()
                            .and_then(|o| deref_obj(doc, o))
                            .and_then(|o| o.as_name().ok());
                        if s == Some(b"GoTo") {
                            act.get(b"D").ok().and_then(|d| {
                                resolve_dest_page_num(
                                    doc,
                                    d,
                                    page_id_to_num,
                                    ordered_pages,
                                    named_dests,
                                )
                            })
                        } else {
                            None
                        }
                    })
            } else {
                None
            };

            let child = dict.get(b"First").ok().and_then(|o| o.as_reference().ok());
            if !title.trim().is_empty() {
                if let Some(p) = page_num {
                    let mut bm = Bookmark::new(title, p);
                    if child.is_some() {
                        walk(doc, child, lookup, visited, &mut bm.children, depth + 1);
                    }
                    out.push(bm);
                } else if child.is_some() {
                    // Header bookmark without destination: preserve nested child bookmarks.
                    walk(doc, child, lookup, visited, out, depth + 1);
                }
            } else if child.is_some() {
                walk(doc, child, lookup, visited, out, depth + 1);
            }

            cur = dict.get(b"Next").ok().and_then(|o| o.as_reference().ok());
        }
    }

    let first_id = outlines_dict
        .get(b"First")
        .ok()
        .and_then(|o| o.as_reference().ok());
    walk(
        doc,
        first_id,
        Destinations {
            page_id_to_num: &page_id_to_num,
            ordered_pages: &ordered_pages,
            named_dests: &named_dests,
        },
        &mut visited,
        &mut result,
        0,
    );
    result
}

#[test]
fn cyclic_destinations_are_skipped() {
    let mut doc = Document::new();
    let id = doc.new_object_id();
    doc.objects.insert(id, dictionary! {"D"=>id}.into());
    assert!(destination(&doc, &Object::Reference(id)).is_none());
    let tree = doc.new_object_id();
    let node = dictionary! {"Kids"=>vec![Object::Reference(tree),Object::Reference(tree)]};
    doc.objects.insert(tree, node.clone().into());
    let mut visited = HashSet::new();
    collect_named_dests_tree(&doc, &node, &mut visited, &mut HashMap::new(), 0);
    assert_eq!(visited.len(), 1);
}
