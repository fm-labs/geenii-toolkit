//! PDF page operations: count pages and split a document into page ranges.
//!
//! Each output part is a new, self-contained PDF holding only the objects its pages reach
//! (content, fonts, images, inherited page-tree attributes). Bookmarks (outlines) and the
//! tagged-PDF structure tree are not copied, because they describe the whole document; links
//! and other references to pages that are not in a part become null. Encrypted documents are
//! refused (no password support). Nothing is rendered and no PDF scripts are run.
use std::collections::{BTreeMap, HashSet};

use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use toolkit_common::{
    check_input, ErrorCode, ToolkitError, PDF_MAX_INPUT, PDF_MAX_OBJECTS, PDF_MAX_OUTPUT,
    PDF_MAX_PARTS, PDF_MAX_STREAM,
};

/// One output document: pages `first_page..=last_page` (1-based, inclusive) of the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub first_page: u32,
    pub last_page: u32,
    pub bytes: Vec<u8>,
}

/// Page-tree nesting accepted while rebuilding a part's page tree.
const MAX_TREE_DEPTH: usize = 64;

/// Catalog entries that describe the whole document and are dropped from parts.
const DROPPED_CATALOG_KEYS: [&[u8]; 3] = [b"Outlines", b"StructTreeRoot", b"MarkInfo"];

fn load(input: &[u8]) -> Result<Document, ToolkitError> {
    check_input(input.len(), PDF_MAX_INPUT)?;
    // PDF 1.7 (ISO 32000-1) 7.5.2: readers look for the header in the first 1024 bytes.
    let head = &input[..input.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err(ToolkitError::unsupported_format(
            "Not a PDF file (no %PDF- header in the first 1024 bytes)",
        ));
    }
    let options = LoadOptions {
        max_decompressed_size: Some(PDF_MAX_STREAM),
        ..LoadOptions::default()
    };
    let doc = Document::load_mem_with_options(input, options).map_err(|e| match e {
        lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => encrypted(),
        lopdf::Error::Decompress(_) => ToolkitError::limit(format!(
            "A compressed object or cross-reference stream expands beyond {PDF_MAX_STREAM} bytes"
        )),
        other => ToolkitError::malformed(format!("Cannot read the PDF: {other}")),
    })?;
    if doc.was_encrypted() || doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err(encrypted());
    }
    if doc.objects.len() > PDF_MAX_OBJECTS {
        return Err(ToolkitError::limit(format!(
            "The PDF has {} objects; maximum is {PDF_MAX_OBJECTS}",
            doc.objects.len()
        )));
    }
    Ok(doc)
}

fn encrypted() -> ToolkitError {
    ToolkitError::new(
        ErrorCode::Encrypted,
        "The PDF is encrypted; encrypted documents are not supported",
    )
}

fn pages(doc: &Document) -> Result<Vec<ObjectId>, ToolkitError> {
    let pages: Vec<ObjectId> = doc.page_iter().collect();
    if pages.is_empty() {
        return Err(ToolkitError::malformed("The PDF has no pages"));
    }
    Ok(pages)
}

/// Number of pages in the document.
pub fn page_count(input: &[u8]) -> Result<u32, ToolkitError> {
    let doc = load(input)?;
    Ok(pages(&doc)?.len() as u32)
}

/// Parses a page-range list such as `"1-3, 5, 8-"` into inclusive `(first, last)` pairs.
/// `"N-"` runs to the last page and `"-N"` starts at page 1. Each item becomes one part;
/// items may overlap. An empty (or all-whitespace) list means one part per page.
/// Errors carry `offset` = UTF-8 byte offset of the offending item.
pub fn parse_ranges(ranges: &str, page_count: u32) -> Result<Vec<(u32, u32)>, ToolkitError> {
    if ranges.trim().is_empty() {
        return Ok((1..=page_count).map(|p| (p, p)).collect());
    }
    let mut out = Vec::new();
    let mut start = 0usize;
    for item in ranges.split(',') {
        let offset = start + (item.len() - item.trim_start().len());
        start += item.len() + 1;
        let item = item.trim();
        let number = |s: &str, default: u32| -> Result<u32, ToolkitError> {
            let s = s.trim();
            if s.is_empty() {
                return Ok(default);
            }
            if !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(ToolkitError::invalid(format!(
                    "\"{item}\" is not a page or page range (use e.g. 3 or 2-5)"
                ))
                .at(offset));
            }
            match s.parse::<u32>() {
                Ok(n) if (1..=page_count).contains(&n) => Ok(n),
                _ => Err(ToolkitError::invalid(format!(
                    "Page {s} does not exist; the document has {page_count} page{}",
                    if page_count == 1 { "" } else { "s" }
                ))
                .at(offset)),
            }
        };
        let (first, last) = match item.split_once('-') {
            _ if item.is_empty() => {
                return Err(ToolkitError::invalid("Empty item in the page-range list").at(offset))
            }
            None => {
                let n = number(item, 0)?;
                (n, n)
            }
            Some(("", "")) => (1, page_count),
            Some((a, b)) => (number(a, 1)?, number(b, page_count)?),
        };
        if first > last {
            return Err(
                ToolkitError::invalid(format!("Range \"{item}\" ends before it starts")).at(offset),
            );
        }
        if out.len() == PDF_MAX_PARTS {
            return Err(ToolkitError::limit(format!(
                "More than {PDF_MAX_PARTS} parts requested"
            )));
        }
        out.push((first, last));
    }
    Ok(out)
}

/// Splits the document into one part per range of `parse_ranges`.
pub fn split(input: &[u8], ranges: &str) -> Result<Vec<Part>, ToolkitError> {
    let doc = load(input)?;
    let pages = pages(&doc)?;
    let ranges = parse_ranges(ranges, pages.len() as u32)?;
    split_doc(&doc, &pages, &ranges)
}

/// Splits the document into consecutive parts of `pages_per_part` pages (the last may be
/// shorter).
pub fn split_every(input: &[u8], pages_per_part: u32) -> Result<Vec<Part>, ToolkitError> {
    if pages_per_part == 0 {
        return Err(ToolkitError::invalid("Pages per part must be at least 1"));
    }
    let doc = load(input)?;
    let pages = pages(&doc)?;
    let total = pages.len() as u32;
    let parts = total.div_ceil(pages_per_part);
    if parts as usize > PDF_MAX_PARTS {
        return Err(ToolkitError::limit(format!(
            "Splitting {total} pages into parts of {pages_per_part} gives {parts} parts; maximum is {PDF_MAX_PARTS}"
        )));
    }
    let ranges: Vec<(u32, u32)> = (0..parts)
        .map(|i| {
            let first = i * pages_per_part + 1;
            (first, (first + pages_per_part - 1).min(total))
        })
        .collect();
    split_doc(&doc, &pages, &ranges)
}

fn split_doc(
    doc: &Document,
    pages: &[ObjectId],
    ranges: &[(u32, u32)],
) -> Result<Vec<Part>, ToolkitError> {
    let mut parts = Vec::with_capacity(ranges.len());
    let mut total = 0usize;
    for &(first, last) in ranges {
        let keep = &pages[first as usize - 1..last as usize];
        let bytes = extract(doc, pages, keep)?;
        total = total.saturating_add(bytes.len());
        if total > PDF_MAX_OUTPUT {
            return Err(ToolkitError::limit(format!(
                "The parts would total more than {PDF_MAX_OUTPUT} bytes"
            )));
        }
        parts.push(Part {
            first_page: first,
            last_page: last,
            bytes,
        });
    }
    Ok(parts)
}

/// Writes a new PDF holding the pages `keep` (a contiguous slice of `all`, in order).
fn extract(doc: &Document, all: &[ObjectId], keep: &[ObjectId]) -> Result<Vec<u8>, ToolkitError> {
    let kept: HashSet<ObjectId> = keep.iter().copied().collect();
    // Pages of other parts are barriers: references to them are left dangling (a reference
    // to a missing object is null, ISO 32000-1 7.3.10), so they and everything only they
    // reach stay out.
    let excluded: HashSet<ObjectId> = all
        .iter()
        .filter(|id| !kept.contains(id))
        .copied()
        .collect();
    let root_id = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(|_| ToolkitError::malformed("The PDF has no document catalog"))?;

    let mut trailer = Dictionary::new();
    trailer.set("Root", Object::Reference(root_id));
    if let Ok(info) = doc.trailer.get(b"Info") {
        if info.as_reference().is_ok() {
            trailer.set("Info", info.clone());
        }
    }

    // Collect everything reachable from the new trailer, minus the dropped catalog entries.
    let mut objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut stack: Vec<ObjectId> = vec![root_id];
    if let Ok(Object::Reference(id)) = trailer.get(b"Info") {
        stack.push(*id);
    }
    while let Some(id) = stack.pop() {
        if excluded.contains(&id) || objects.contains_key(&id) {
            continue;
        }
        let Some(object) = doc.objects.get(&id) else {
            continue;
        };
        let mut object = object.clone();
        if id == root_id {
            if let Object::Dictionary(catalog) = &mut object {
                for key in DROPPED_CATALOG_KEYS {
                    catalog.remove(key);
                }
            }
        }
        push_references(&object, &mut stack);
        objects.insert(id, object);
    }

    let mut out = Document::new();
    out.version = doc.version.clone();
    out.binary_mark = doc.binary_mark.clone();
    out.reference_table.cross_reference_type = doc.reference_table.cross_reference_type;
    out.max_id = objects.keys().next_back().map_or(0, |id| id.0);
    out.objects = objects;
    out.trailer = trailer;

    let pages_root = out
        .catalog()
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(|_| ToolkitError::malformed("The PDF has no page tree"))?;
    let mut seen = HashSet::new();
    let count = prune_tree(&mut out, pages_root, &kept, &mut seen, 0)?;
    if count as usize != keep.len() {
        return Err(ToolkitError::malformed(
            "The page tree could not be rebuilt for this part",
        ));
    }
    // Drop what only removed page-tree nodes referenced.
    out.prune_objects();
    out.renumber_objects();
    let mut bytes = Vec::new();
    out.save_to(&mut bytes)
        .map_err(|e| ToolkitError::internal(format!("Cannot write the PDF: {e}")))?;
    Ok(bytes)
}

fn push_references(object: &Object, stack: &mut Vec<ObjectId>) {
    match object {
        Object::Reference(id) => stack.push(*id),
        Object::Array(items) => items.iter().for_each(|o| push_references(o, stack)),
        Object::Dictionary(dict) => dict.iter().for_each(|(_, o)| push_references(o, stack)),
        Object::Stream(stream) => stream
            .dict
            .iter()
            .for_each(|(_, o)| push_references(o, stack)),
        _ => {}
    }
}

/// Removes kids that are neither kept pages nor page-tree nodes with kept descendants, fixes
/// every `/Count`, and returns the number of kept pages under `node`.
fn prune_tree(
    doc: &mut Document,
    node: ObjectId,
    kept: &HashSet<ObjectId>,
    seen: &mut HashSet<ObjectId>,
    depth: usize,
) -> Result<u32, ToolkitError> {
    if depth > MAX_TREE_DEPTH {
        return Err(ToolkitError::malformed(format!(
            "The page tree is nested deeper than {MAX_TREE_DEPTH} levels"
        )));
    }
    if !seen.insert(node) {
        // A cycle, or a node listed twice: keep the first occurrence only.
        return Ok(0);
    }
    if kept.contains(&node) {
        return Ok(1);
    }
    let kids: Vec<ObjectId> = match doc.objects.get(&node) {
        Some(Object::Dictionary(dict)) if is_pages_node(dict) => match dict.get(b"Kids") {
            Ok(Object::Array(kids)) => kids.iter().filter_map(|k| k.as_reference().ok()).collect(),
            _ => Vec::new(),
        },
        // An excluded page, a missing object or something that is not a tree node.
        _ => return Ok(0),
    };
    let mut kept_kids = Vec::with_capacity(kids.len());
    let mut count = 0u32;
    for kid in kids {
        let n = prune_tree(doc, kid, kept, seen, depth + 1)?;
        if n > 0 {
            kept_kids.push(Object::Reference(kid));
            count += n;
        }
    }
    if let Some(Object::Dictionary(dict)) = doc.objects.get_mut(&node) {
        dict.set("Kids", Object::Array(kept_kids));
        dict.set("Count", i64::from(count));
    }
    Ok(count)
}

fn is_pages_node(dict: &Dictionary) -> bool {
    match dict.get(b"Type").and_then(Object::as_name) {
        Ok(name) => name == b"Pages",
        // Lenient: an untyped node with Kids is treated as an intermediate node.
        Err(_) => dict.has(b"Kids"),
    }
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "pdf" });
    use exports::api::{Guest, Part, ToolkitError};
    toolkit_common::wit_error!(exports::api);

    fn parts(parts: Vec<super::Part>) -> Vec<Part> {
        parts
            .into_iter()
            .map(|p| Part {
                first_page: p.first_page,
                last_page: p.last_page,
                bytes: p.bytes,
            })
            .collect()
    }

    struct Component;
    impl Guest for Component {
        fn page_count(input: Vec<u8>) -> Result<u32, ToolkitError> {
            Ok(super::page_count(&input)?)
        }
        fn split(input: Vec<u8>, ranges: String) -> Result<Vec<Part>, ToolkitError> {
            Ok(parts(super::split(&input, &ranges)?))
        }
        fn split_every(input: Vec<u8>, pages_per_part: u32) -> Result<Vec<Part>, ToolkitError> {
            Ok(parts(super::split_every(&input, pages_per_part)?))
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    /// A document whose page N draws the text "Page N"; `nested` puts the pages under two
    /// intermediate page-tree nodes, with the MediaBox and font inherited from the root.
    fn sample(page_count: u32, nested: bool) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let mut leaves = Vec::new();
        let groups: Vec<ObjectId> = if nested {
            (0..2).map(|_| doc.new_object_id()).collect()
        } else {
            vec![pages_id]
        };
        for n in 1..=page_count {
            let parent = groups[((n - 1) as usize * groups.len()) / page_count as usize];
            let content = format!("BT /F1 24 Tf 72 720 Td (Page {n}) Tj ET");
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => parent, "Contents" => content_id,
            });
            leaves.push((parent, page_id));
        }
        // A bookmark to page 1, and a link from the last page to page 1.
        let outline_item = doc.new_object_id();
        let outlines_id = doc.add_object(dictionary! {
            "Type" => "Outlines", "First" => outline_item, "Last" => outline_item, "Count" => 1,
        });
        doc.objects.insert(
            outline_item,
            Object::Dictionary(dictionary! {
                "Title" => Object::string_literal("Start"), "Parent" => outlines_id,
                "Dest" => vec![leaves[0].1.into(), "Fit".into()],
            }),
        );
        let link = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
            "Dest" => vec![leaves[0].1.into(), "Fit".into()],
        });
        let last = leaves.last().unwrap().1;
        doc.get_dictionary_mut(last)
            .unwrap()
            .set("Annots", vec![link.into()]);

        let kids_of = |parent: ObjectId| -> Vec<Object> {
            leaves
                .iter()
                .filter(|(p, _)| *p == parent)
                .map(|(_, id)| (*id).into())
                .collect()
        };
        let common = dictionary! {
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
        };
        let mut root = dictionary! { "Type" => "Pages", "Count" => page_count as i64 };
        if nested {
            for &g in &groups {
                let kids = kids_of(g);
                doc.objects.insert(
                    g,
                    Object::Dictionary(dictionary! {
                        "Type" => "Pages", "Parent" => pages_id, "Count" => kids.len() as i64, "Kids" => kids,
                    }),
                );
            }
            root.set(
                "Kids",
                groups.iter().map(|&g| g.into()).collect::<Vec<Object>>(),
            );
        } else {
            root.set("Kids", kids_of(pages_id));
        }
        for (k, v) in common.iter() {
            root.set(k.clone(), v.clone());
        }
        doc.objects.insert(pages_id, Object::Dictionary(root));
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => pages_id, "Outlines" => outlines_id,
        });
        doc.trailer.set("Root", catalog);
        let info = doc.add_object(dictionary! { "Title" => Object::string_literal("Sample") });
        doc.trailer.set("Info", info);
        doc.compress();
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// The "Page N" numbers drawn by each page of `pdf`, in page order.
    fn page_labels(pdf: &[u8]) -> Vec<u32> {
        let doc = Document::load_mem(pdf).unwrap();
        doc.get_pages()
            .values()
            .map(|&id| {
                let content = String::from_utf8(doc.get_page_content(id)).unwrap();
                let at = content.find("(Page ").unwrap() + 6;
                let end = at + content[at..].find(')').unwrap();
                content[at..end].parse().unwrap()
            })
            .collect()
    }

    fn err(r: Result<impl std::fmt::Debug, ToolkitError>) -> (ErrorCode, Option<u32>) {
        let e = r.unwrap_err();
        (e.code, e.offset)
    }

    #[test]
    fn counts_pages() {
        assert_eq!(page_count(&sample(5, false)).unwrap(), 5);
        assert_eq!(page_count(&sample(7, true)).unwrap(), 7);
    }

    #[test]
    fn range_syntax() {
        assert_eq!(
            parse_ranges(" 1-3, 5,8-, -2 ,-", 9).unwrap(),
            [(1, 3), (5, 5), (8, 9), (1, 2), (1, 9)]
        );
        assert_eq!(parse_ranges("", 3).unwrap(), [(1, 1), (2, 2), (3, 3)]);
        assert_eq!(parse_ranges("4-4", 4).unwrap(), [(4, 4)]);
        let e = |s: &str| err(parse_ranges(s, 5));
        assert_eq!(e("1,6"), (ErrorCode::InvalidInput, Some(2)));
        assert_eq!(e("1, 0-2"), (ErrorCode::InvalidInput, Some(3)));
        assert_eq!(e("3-2"), (ErrorCode::InvalidInput, Some(0)));
        assert_eq!(e("1,,2"), (ErrorCode::InvalidInput, Some(2)));
        assert_eq!(e("1, x"), (ErrorCode::InvalidInput, Some(3)));
        assert_eq!(e("1-2-3"), (ErrorCode::InvalidInput, Some(0)));
        assert_eq!(e("+1"), (ErrorCode::InvalidInput, Some(0)));
        assert_eq!(e("99999999999"), (ErrorCode::InvalidInput, Some(0)));
        let many = vec!["1"; PDF_MAX_PARTS + 1].join(",");
        assert_eq!(err(parse_ranges(&many, 1)).0, ErrorCode::LimitExceeded);
        assert_eq!(
            parse_ranges("1,6", 5).unwrap_err().message,
            "Page 6 does not exist; the document has 5 pages"
        );
    }

    #[test]
    fn splits_ranges_flat_and_nested() {
        for nested in [false, true] {
            let pdf = sample(6, nested);
            let parts = split(&pdf, "1-2, 4, 3-6").unwrap();
            let got: Vec<(u32, u32, Vec<u32>)> = parts
                .iter()
                .map(|p| (p.first_page, p.last_page, page_labels(&p.bytes)))
                .collect();
            assert_eq!(
                got,
                [
                    (1, 2, vec![1, 2]),
                    (4, 4, vec![4]),
                    (3, 6, vec![3, 4, 5, 6])
                ]
            );
            for p in &parts {
                let doc = Document::load_mem(&p.bytes).unwrap();
                let pages = doc.get_pages();
                // Inherited attributes still resolve, and the tree's Count is right.
                for &id in pages.values() {
                    let (resources, _) = doc.get_page_resources(id).unwrap();
                    assert!(resources.is_some_and(|r| r.has(b"Font")));
                }
                let root = doc.catalog().unwrap();
                let pages_id = root.get(b"Pages").unwrap().as_reference().unwrap();
                let count = doc.get_dictionary(pages_id).unwrap().get(b"Count").unwrap();
                assert_eq!(count.as_i64().unwrap(), pages.len() as i64);
                assert!(!root.has(b"Outlines"));
                // Info survives; only the kept pages' content streams are in the file.
                let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
                assert!(doc.get_dictionary(info).unwrap().has(b"Title"));
                let contents = doc
                    .objects
                    .values()
                    .filter(|o| matches!(o, Object::Stream(s) if !s.dict.has(b"Type")))
                    .count();
                assert_eq!(contents, pages.len());
            }
        }
    }

    #[test]
    fn link_to_a_page_outside_the_part_becomes_null() {
        let parts = split(&sample(3, false), "3").unwrap();
        let doc = Document::load_mem(&parts[0].bytes).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        // Page 1's content is not dragged in through the link annotation's destination.
        assert_eq!(
            doc.objects
                .values()
                .filter(|o| matches!(o, Object::Dictionary(d) if d.get(b"Type").and_then(Object::as_name).is_ok_and(|n| n == b"Page")))
                .count(),
            1
        );
    }

    #[test]
    fn one_part_per_page_and_every_n() {
        let pdf = sample(5, true);
        let per_page = split(&pdf, "").unwrap();
        assert_eq!(per_page.len(), 5);
        for (i, p) in per_page.iter().enumerate() {
            assert_eq!(page_labels(&p.bytes), [i as u32 + 1]);
        }
        let every = split_every(&pdf, 2).unwrap();
        assert_eq!(
            every
                .iter()
                .map(|p| (p.first_page, p.last_page))
                .collect::<Vec<_>>(),
            [(1, 2), (3, 4), (5, 5)]
        );
        assert_eq!(page_labels(&every[2].bytes), [5]);
        assert_eq!(split_every(&pdf, 9).unwrap().len(), 1);
        assert_eq!(err(split_every(&pdf, 0)).0, ErrorCode::InvalidInput);
    }

    #[test]
    fn rejects_non_pdf_broken_and_oversized_input() {
        assert_eq!(err(page_count(b"hello")).0, ErrorCode::UnsupportedFormat);
        assert_eq!(
            err(page_count(b"%PDF-1.4\ngarbage")).0,
            ErrorCode::MalformedData
        );
        let mut pdf = sample(2, false);
        let cut = pdf.len() / 3;
        pdf.truncate(cut);
        assert!(matches!(err(page_count(&pdf)).0, ErrorCode::MalformedData));
        let big = vec![b' '; PDF_MAX_INPUT + 1];
        assert_eq!(err(page_count(&big)).0, ErrorCode::LimitExceeded);
        assert_eq!(
            err(split(&sample(2, false), "3")).0,
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn rejects_encrypted_documents() {
        use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
        // With a user password (cannot be opened) and without one (opens, but is still
        // refused rather than silently written out decrypted).
        for user_password in ["user", ""] {
            let mut doc = Document::load_mem(&sample(1, false)).unwrap();
            doc.trailer.set(
                "ID",
                vec![
                    Object::string_literal("0123456789abcdef"),
                    Object::string_literal("0123456789abcdef"),
                ],
            );
            let state = EncryptionState::try_from(EncryptionVersion::V2 {
                document: &doc,
                key_length: 128,
                owner_password: "owner",
                user_password,
                permissions: Permissions::all(),
            })
            .unwrap();
            doc.encrypt(&state).unwrap();
            let mut pdf = Vec::new();
            doc.save_to(&mut pdf).unwrap();
            assert_eq!(
                err(page_count(&pdf)).0,
                ErrorCode::Encrypted,
                "{user_password:?}"
            );
            assert_eq!(err(split(&pdf, "")).0, ErrorCode::Encrypted);
        }
    }
}
