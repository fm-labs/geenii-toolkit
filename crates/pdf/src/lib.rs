//! PDF page operations: count pages, split a document into page ranges, and merge documents;
//! and password protection (`encrypt` and `decrypt`, see those modules).
//!
//! Each output part is a new, self-contained PDF holding only the objects its pages reach
//! (content, fonts, images, inherited page-tree attributes). Bookmarks (outlines) and the
//! tagged-PDF structure tree are not copied, because they describe the whole document; links
//! and other references to pages that are not in a part become null. Encrypted documents are
//! refused by every operation but `decrypt`. Nothing is rendered and no PDF scripts are run.
//!
//! A merged document is a new PDF with one flat page tree holding the selected pages of every
//! input in order, each page carrying its inherited attributes itself. Like a part, it holds
//! only what those pages reach: catalog-level data of the inputs (bookmarks, named
//! destinations, interactive-form dictionaries, structure trees) is not merged.
mod decrypt;
mod encrypt;
pub use decrypt::{decrypt, Decrypted, Method, OpenedWith};
pub use encrypt::{
    encrypt, Allow, Cipher, EncryptOptions, AES128_MAX_PASSWORD, AES256_MAX_PASSWORD, ENTROPY_MAX,
    ENTROPY_MIN,
};

use std::collections::{BTreeMap, HashMap, HashSet};

use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId};
use toolkit_common::{
    check_input, ErrorCode, ToolkitError, PDF_MAX_INPUT, PDF_MAX_MERGE_FILES, PDF_MAX_MERGE_INPUT,
    PDF_MAX_MERGE_OBJECTS, PDF_MAX_MERGE_PAGES, PDF_MAX_OBJECTS, PDF_MAX_OUTPUT, PDF_MAX_PARTS,
    PDF_MAX_STREAM,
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
    let doc = parse(input, None)?;
    if doc.was_encrypted() || doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err(encrypted());
    }
    Ok(doc)
}

/// Reads `input`; with a `password`, an encrypted document is decrypted while loading (by
/// the empty user password first, then `password`), and a wrong password is `invalid-input`.
fn parse(input: &[u8], password: Option<&str>) -> Result<Document, ToolkitError> {
    check_input(input.len(), PDF_MAX_INPUT)?;
    // PDF 1.7 (ISO 32000-1) 7.5.2: readers look for the header in the first 1024 bytes.
    let head = &input[..input.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err(ToolkitError::unsupported_format(
            "Not a PDF file (no %PDF- header in the first 1024 bytes)",
        ));
    }
    let options = LoadOptions {
        password: password.map(Into::into),
        max_decompressed_size: Some(PDF_MAX_STREAM),
        ..LoadOptions::default()
    };
    let doc = Document::load_mem_with_options(input, options).map_err(|e| match e {
        lopdf::Error::InvalidPassword if password.is_some_and(|p| !p.is_empty()) => {
            ToolkitError::invalid("The password is incorrect")
        }
        lopdf::Error::InvalidPassword if password.is_some() => {
            ToolkitError::new(ErrorCode::Encrypted, "The PDF needs a password to open")
        }
        lopdf::Error::Decryption(e) if password.is_some() => ToolkitError::new(
            ErrorCode::UnsupportedOperation,
            format!("Cannot decrypt this PDF: {e}"),
        ),
        lopdf::Error::Decryption(_) | lopdf::Error::InvalidPassword => encrypted(),
        lopdf::Error::Decompress(_) => ToolkitError::limit(format!(
            "A compressed object or cross-reference stream expands beyond {PDF_MAX_STREAM} bytes"
        )),
        other => ToolkitError::malformed(format!("Cannot read the PDF: {other}")),
    })?;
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
        "The PDF is encrypted; decrypt it first",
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

/// One document to merge: its bytes and which pages to take, in `parse_ranges` syntax (an
/// empty string takes every page in order). Pages may repeat.
#[derive(Clone, Copy, Debug)]
pub struct MergeInput<'a> {
    pub bytes: &'a [u8],
    pub pages: &'a str,
}

/// Page attributes a page may inherit from its ancestors in the page tree (ISO 32000-1,
/// Table 30). They are copied onto each merged page, whose new parent has none.
const INHERITED_KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// Merges the selected pages of every input, in order, into one new PDF. The output has the
/// highest PDF version of the inputs and the first input's document info.
pub fn merge(inputs: &[MergeInput]) -> Result<Vec<u8>, ToolkitError> {
    if inputs.is_empty() {
        return Err(ToolkitError::invalid("Add at least one PDF to merge"));
    }
    if inputs.len() > PDF_MAX_MERGE_FILES {
        return Err(ToolkitError::limit(format!(
            "{} files to merge; maximum is {PDF_MAX_MERGE_FILES}",
            inputs.len()
        )));
    }
    let total = inputs
        .iter()
        .fold(0usize, |sum, i| sum.saturating_add(i.bytes.len()));
    if total > PDF_MAX_MERGE_INPUT {
        return Err(ToolkitError::limit(format!(
            "The files to merge total {total} bytes; maximum is {PDF_MAX_MERGE_INPUT} bytes"
        )));
    }

    let mut out = Document::with_version("1.4");
    let pages_root = out.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    let mut info: Option<Dictionary> = None;
    for (index, input) in inputs.iter().enumerate() {
        let in_file = |e: ToolkitError| ToolkitError {
            message: format!("File {}: {}", index + 1, e.message),
            ..e
        };
        // Load one input at a time, so at most one parsed document is held besides the output.
        let doc = load(input.bytes).map_err(in_file)?;
        let all = pages(&doc).map_err(in_file)?;
        let ranges = parse_ranges(input.pages, all.len() as u32).map_err(in_file)?;
        let selected: Vec<ObjectId> = ranges
            .iter()
            .flat_map(|&(first, last)| all[first as usize - 1..last as usize].iter().copied())
            .collect();
        if kids.len() + selected.len() > PDF_MAX_MERGE_PAGES {
            return Err(ToolkitError::limit(format!(
                "The merged document would have more than {PDF_MAX_MERGE_PAGES} pages"
            )));
        }
        if doc.version > out.version {
            out.version = doc.version.clone();
        }
        if index == 0 {
            info = document_info(&doc);
        }
        let new_ids = append_pages(&mut out, &doc, &all, &selected, pages_root).map_err(in_file)?;
        kids.extend(new_ids.into_iter().map(Object::Reference));
    }

    let count = kids.len() as i64;
    out.objects.insert(
        pages_root,
        Object::Dictionary(Dictionary::from_iter([
            ("Type", Object::Name(b"Pages".to_vec())),
            ("Kids", Object::Array(kids)),
            ("Count", Object::Integer(count)),
        ])),
    );
    let catalog = out.add_object(Dictionary::from_iter([
        ("Type", Object::Name(b"Catalog".to_vec())),
        ("Pages", Object::Reference(pages_root)),
    ]));
    out.trailer.set("Root", catalog);
    if let Some(info) = info {
        let info = out.add_object(info);
        out.trailer.set("Info", info);
    }
    let mut bytes = Vec::new();
    out.save_to(&mut bytes)
        .map_err(|e| ToolkitError::internal(format!("Cannot write the PDF: {e}")))?;
    if bytes.len() > PDF_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "The merged PDF would be larger than {PDF_MAX_OUTPUT} bytes"
        )));
    }
    Ok(bytes)
}

/// The document info dictionary, with only its direct values (strings and dates).
fn document_info(doc: &Document) -> Option<Dictionary> {
    let info = match doc.trailer.get(b"Info").ok()? {
        Object::Reference(id) => doc.get_dictionary(*id).ok()?,
        Object::Dictionary(dict) => dict,
        _ => return None,
    };
    let direct: Dictionary = info
        .iter()
        .filter(|(_, v)| !matches!(v, Object::Reference(_)))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    (!direct.is_empty()).then_some(direct)
}

/// Copies the pages `selected` (in order, possibly repeated) of `doc` into `out` as children of
/// `parent`, together with every object they reach, under new object numbers. Returns the new
/// page ids.
///
/// The page tree, the catalog and pages that are not selected are barriers: references to them
/// become null. References to a selected page point to its first copy.
fn append_pages(
    out: &mut Document,
    doc: &Document,
    all: &[ObjectId],
    selected: &[ObjectId],
    parent: ObjectId,
) -> Result<Vec<ObjectId>, ToolkitError> {
    let mut barriers: HashSet<ObjectId> = all.iter().copied().collect();
    barriers.extend(doc.objects.iter().filter_map(|(id, o)| match o {
        Object::Dictionary(d) if is_pages_node(d) && !d.has(b"Contents") => Some(*id),
        _ => None,
    }));
    if let Ok(root) = doc.trailer.get(b"Root").and_then(Object::as_reference) {
        barriers.insert(root);
    }
    let new_pages: Vec<ObjectId> = selected.iter().map(|_| out.new_object_id()).collect();
    let mut ids = Renumber {
        doc,
        barriers,
        map: HashMap::new(),
        queue: Vec::new(),
        next: out.max_id + 1,
    };
    for (&src, &dst) in selected.iter().zip(&new_pages) {
        ids.map.entry(src).or_insert(dst);
    }
    for (&src, &dst) in selected.iter().zip(&new_pages) {
        let mut page = doc
            .get_dictionary(src)
            .map_err(|_| ToolkitError::malformed("A page is not a dictionary"))?
            .clone();
        for (key, value) in inherited(doc, &page)? {
            page.set(key, value);
        }
        page.remove(b"Parent");
        let mut page = Object::Dictionary(page);
        ids.rewrite(&mut page, out.objects.len())?;
        if let Object::Dictionary(dict) = &mut page {
            // Set after rewriting: `parent` is already an output id.
            dict.set("Parent", parent);
        }
        out.objects.insert(dst, page);
    }
    while let Some((src, dst)) = ids.queue.pop() {
        let mut object = doc.objects[&src].clone();
        ids.rewrite(&mut object, out.objects.len())?;
        out.objects.insert(dst, object);
    }
    out.max_id = ids.next - 1;
    Ok(new_pages)
}

/// Inheritable attributes (`INHERITED_KEYS`) that `page` lacks, from its nearest ancestor.
fn inherited(
    doc: &Document,
    page: &Dictionary,
) -> Result<Vec<(&'static [u8], Object)>, ToolkitError> {
    let mut missing: Vec<&'static [u8]> = INHERITED_KEYS
        .iter()
        .copied()
        .filter(|k| !page.has(k))
        .collect();
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut node = page.get(b"Parent").and_then(Object::as_reference).ok();
    while let Some(id) = node {
        if missing.is_empty() || !seen.insert(id) || seen.len() > MAX_TREE_DEPTH {
            break;
        }
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        missing.retain(|key| match dict.get(key) {
            Ok(value) => {
                found.push((*key, value.clone()));
                false
            }
            Err(_) => true,
        });
        node = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    Ok(found)
}

/// Gives the objects of one input document new numbers in the output while copying them.
struct Renumber<'a> {
    doc: &'a Document,
    barriers: HashSet<ObjectId>,
    /// Source id → output id, for selected pages and every object already scheduled.
    map: HashMap<ObjectId, ObjectId>,
    /// Objects still to copy: (source id, output id).
    queue: Vec<(ObjectId, ObjectId)>,
    /// Next free object number in the output.
    next: u32,
}

impl Renumber<'_> {
    /// Replaces every reference inside `object` by its output id (scheduling objects not yet
    /// copied), or by null for barriers and missing objects.
    fn rewrite(&mut self, object: &mut Object, out_objects: usize) -> Result<(), ToolkitError> {
        match object {
            Object::Reference(id) => {
                *object = match self.target(*id, out_objects)? {
                    Some(new) => Object::Reference(new),
                    None => Object::Null,
                };
            }
            Object::Array(items) => {
                for item in items {
                    self.rewrite(item, out_objects)?;
                }
            }
            Object::Dictionary(dict) => {
                for (_, value) in dict.iter_mut() {
                    self.rewrite(value, out_objects)?;
                }
            }
            Object::Stream(stream) => {
                for (_, value) in stream.dict.iter_mut() {
                    self.rewrite(value, out_objects)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn target(
        &mut self,
        id: ObjectId,
        out_objects: usize,
    ) -> Result<Option<ObjectId>, ToolkitError> {
        if let Some(&new) = self.map.get(&id) {
            return Ok(Some(new));
        }
        if self.barriers.contains(&id) || !self.doc.objects.contains_key(&id) {
            return Ok(None);
        }
        // Objects already written, plus those scheduled but not written yet.
        if out_objects + self.queue.len() >= PDF_MAX_MERGE_OBJECTS {
            return Err(ToolkitError::limit(format!(
                "The merged document would have more than {PDF_MAX_MERGE_OBJECTS} objects"
            )));
        }
        let new = (self.next, 0);
        self.next += 1;
        self.map.insert(id, new);
        self.queue.push((id, new));
        Ok(Some(new))
    }
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "pdf" });
    use exports::api::{
        Cipher, Decrypted, EncryptOptions, Guest, MergeInput, Method, OpenedWith, Part,
        Permissions, ToolkitError,
    };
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
        fn merge(inputs: Vec<MergeInput>) -> Result<Vec<u8>, ToolkitError> {
            let inputs: Vec<super::MergeInput> = inputs
                .iter()
                .map(|i| super::MergeInput {
                    bytes: &i.bytes,
                    pages: &i.pages,
                })
                .collect();
            Ok(super::merge(&inputs)?)
        }
        fn encrypt(
            input: Vec<u8>,
            options: EncryptOptions,
            entropy: Vec<u8>,
        ) -> Result<Vec<u8>, ToolkitError> {
            let a = options.permissions;
            let options = super::EncryptOptions {
                user_password: &options.user_password,
                owner_password: &options.owner_password,
                cipher: match options.cipher {
                    Cipher::Aes256 => super::Cipher::Aes256,
                    Cipher::Aes128 => super::Cipher::Aes128,
                },
                allow: super::Allow {
                    print: a.print,
                    print_high_quality: a.print_high_quality,
                    modify: a.modify,
                    copy: a.copy,
                    annotate: a.annotate,
                    fill_forms: a.fill_forms,
                    accessibility: a.accessibility,
                    assemble: a.assemble,
                },
            };
            Ok(super::encrypt(&input, &options, &entropy)?)
        }
        fn decrypt(input: Vec<u8>, password: String) -> Result<Decrypted, ToolkitError> {
            let d = super::decrypt(&input, &password)?;
            let a = d.permissions;
            Ok(Decrypted {
                bytes: d.bytes,
                method: match d.method {
                    super::Method::Aes256 => Method::Aes256,
                    super::Method::Aes128 => Method::Aes128,
                    super::Method::Rc4(bits) => Method::Rc4(bits),
                },
                opened_with: match d.opened_with {
                    super::OpenedWith::NoPassword => OpenedWith::NoPassword,
                    super::OpenedWith::UserPassword => OpenedWith::UserPassword,
                    super::OpenedWith::OwnerPassword => OpenedWith::OwnerPassword,
                },
                permissions: Permissions {
                    print: a.print,
                    print_high_quality: a.print_high_quality,
                    modify: a.modify,
                    copy: a.copy,
                    annotate: a.annotate,
                    fill_forms: a.fill_forms,
                    accessibility: a.accessibility,
                    assemble: a.assemble,
                },
            })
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

    fn input<'a>(bytes: &'a [u8], pages: &'a str) -> MergeInput<'a> {
        MergeInput { bytes, pages }
    }

    fn page_dicts(doc: &Document) -> usize {
        doc.objects
            .values()
            .filter(|o| matches!(o, Object::Dictionary(d) if d.get(b"Type").and_then(Object::as_name).is_ok_and(|n| n == b"Page")))
            .count()
    }

    #[test]
    fn merges_documents_in_order() {
        let (a, b) = (sample(3, false), sample(2, true));
        let merged = merge(&[input(&a, ""), input(&b, "")]).unwrap();
        assert_eq!(page_labels(&merged), [1, 2, 3, 1, 2]);
        let doc = Document::load_mem(&merged).unwrap();
        let pages = doc.get_pages();
        for &id in pages.values() {
            // Inherited attributes were copied onto each page.
            let page = doc.get_dictionary(id).unwrap();
            assert!(page.has(b"MediaBox"));
            let (resources, _) = doc.get_page_resources(id).unwrap();
            assert!(resources.is_some_and(|r| r.has(b"Font")));
        }
        let root = doc.catalog().unwrap();
        assert!(!root.has(b"Outlines"));
        let pages_id = root.get(b"Pages").unwrap().as_reference().unwrap();
        let count = doc.get_dictionary(pages_id).unwrap().get(b"Count").unwrap();
        assert_eq!(count.as_i64().unwrap(), 5);
        assert_eq!(page_dicts(&doc), 5);
        // The link on the first input's last page still leads to its own first page.
        let link_target = |page: ObjectId| -> Object {
            let annots = doc.get_dictionary(page).unwrap().get(b"Annots").unwrap();
            let link = annots.as_array().unwrap()[0].as_reference().unwrap();
            let dest = doc.get_dictionary(link).unwrap().get(b"Dest").unwrap();
            dest.as_array().unwrap()[0].clone()
        };
        assert_eq!(link_target(pages[&3]), Object::Reference(pages[&1]));
        assert_eq!(link_target(pages[&5]), Object::Reference(pages[&4]));
        // Document info comes from the first input.
        let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
        assert!(doc.get_dictionary(info).unwrap().has(b"Title"));
        // One copy of each input's content streams; the font is shared within each input.
        let fonts = doc
            .objects
            .values()
            .filter(|o| matches!(o, Object::Dictionary(d) if d.has(b"BaseFont")))
            .count();
        assert_eq!(fonts, 2);
    }

    #[test]
    fn merges_selected_and_repeated_pages() {
        let a = sample(4, true);
        let b = sample(3, false);
        let merged = merge(&[input(&a, "4, 1-2, 2"), input(&b, "3")]).unwrap();
        assert_eq!(page_labels(&merged), [4, 1, 2, 2, 3]);
        let doc = Document::load_mem(&merged).unwrap();
        assert_eq!(page_dicts(&doc), 5);
        // The link from b's page 3 to b's page 1 (not included) is now null, and b's page 1
        // is not dragged in through it.
        let last = doc.get_pages()[&5];
        let annots = doc.get_dictionary(last).unwrap().get(b"Annots").unwrap();
        let link = annots.as_array().unwrap()[0].as_reference().unwrap();
        let dest = doc.get_dictionary(link).unwrap().get(b"Dest").unwrap();
        assert_eq!(dest.as_array().unwrap()[0], Object::Null);
        // A single input works too (reorders or extracts pages).
        assert_eq!(page_labels(&merge(&[input(&b, "3-")]).unwrap()), [3]);
    }

    #[test]
    fn merged_version_is_the_highest() {
        let mut doc = Document::load_mem(&sample(1, false)).unwrap();
        doc.version = "1.7".into();
        let mut newer = Vec::new();
        doc.save_to(&mut newer).unwrap();
        let older = sample(1, false);
        let merged = merge(&[input(&older, ""), input(&newer, "")]).unwrap();
        assert_eq!(Document::load_mem(&merged).unwrap().version, "1.7");
        assert!(merged.starts_with(b"%PDF-1.7"));
    }

    #[test]
    fn merge_errors_name_the_file() {
        let a = sample(3, false);
        assert_eq!(err(merge(&[])).0, ErrorCode::InvalidInput);
        let e = merge(&[input(&a, ""), input(&a, "1, 9")]).unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::InvalidInput, Some(3)));
        assert_eq!(
            e.message,
            "File 2: Page 9 does not exist; the document has 3 pages"
        );
        let e = merge(&[input(&a, ""), input(b"hello", "")]).unwrap_err();
        assert_eq!(e.code, ErrorCode::UnsupportedFormat);
        assert!(e.message.starts_with("File 2: Not a PDF"), "{}", e.message);
        let many = vec![input(&a, "1"); PDF_MAX_MERGE_FILES + 1];
        assert_eq!(err(merge(&many)).0, ErrorCode::LimitExceeded);
        let big = vec![b' '; PDF_MAX_INPUT + 1];
        assert_eq!(err(merge(&[input(&big, "")])).0, ErrorCode::LimitExceeded);
        let ranges = vec!["1-3"; 900].join(",");
        let too_many_pages = vec![input(&a, &ranges); 4];
        assert_eq!(err(merge(&too_many_pages)).0, ErrorCode::LimitExceeded);
    }

    const ENTROPY: [u8; 32] = [7; 32];

    fn protect(pdf: &[u8], user: &str, owner: &str, cipher: Cipher, allow: Allow) -> Vec<u8> {
        let options = EncryptOptions {
            user_password: user,
            owner_password: owner,
            cipher,
            allow,
        };
        encrypt(pdf, &options, &ENTROPY).unwrap()
    }

    /// Opens an encrypted PDF with `password` (lopdf decrypts while loading).
    fn open(pdf: &[u8], password: &str) -> lopdf::Result<Document> {
        Document::load_mem_with_options(
            pdf,
            LoadOptions {
                password: Some(password.into()),
                ..LoadOptions::default()
            },
        )
    }

    #[test]
    fn encrypts_with_aes_256_and_aes_128() {
        for nested in [false, true] {
            let pdf = sample(3, nested);
            for cipher in [Cipher::Aes256, Cipher::Aes128] {
                let out = protect(&pdf, "user", "owner", cipher, Allow::ALL);
                // Without the password the content is unreadable, and this module refuses it.
                assert!(!String::from_utf8_lossy(&out).contains("(Page "));
                assert_eq!(err(page_count(&out)).0, ErrorCode::Encrypted);
                assert!(open(&out, "wrong").is_err());
                for password in ["user", "owner"] {
                    let doc = open(&out, password).unwrap();
                    let mut plain = Vec::new();
                    doc.clone().save_to(&mut plain).unwrap();
                    assert_eq!(page_labels(&plain), [1, 2, 3], "{cipher:?} {password}");
                    let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
                    let title = doc.get_dictionary(info).unwrap().get(b"Title").unwrap();
                    assert_eq!(title.as_str().unwrap(), b"Sample");
                    // Bookmarks are kept: the whole document is protected.
                    assert!(doc.catalog().unwrap().has(b"Outlines"));
                }
                // The encryption dictionary is written in clear.
                let text = String::from_utf8_lossy(&out);
                let (v, r) = match cipher {
                    Cipher::Aes256 => ("/V 5", "/R 6"),
                    Cipher::Aes128 => ("/V 4", "/R 4"),
                };
                assert!(text.contains(v) && text.contains(r), "{cipher:?}");
                let raw = open(&out, "owner").unwrap();
                match cipher {
                    Cipher::Aes256 => {
                        assert!(out.starts_with(b"%PDF-1.7"));
                        let ext = raw.catalog().unwrap().get(b"Extensions").unwrap();
                        let adbe = ext
                            .as_dict()
                            .unwrap()
                            .get(b"ADBE")
                            .unwrap()
                            .as_dict()
                            .unwrap();
                        assert_eq!(adbe.get(b"ExtensionLevel").unwrap().as_i64().unwrap(), 8);
                    }
                    Cipher::Aes128 => assert!(out.starts_with(b"%PDF-1.6")),
                }
            }
        }
    }

    #[test]
    fn empty_user_password_and_permissions() {
        let pdf = sample(2, false);
        let allow = Allow {
            print: true,
            copy: false,
            modify: false,
            ..Allow::ALL
        };
        let out = protect(&pdf, "", "owner", Cipher::Aes256, allow);
        // Opens without a password, but is still an encrypted document.
        let doc = open(&out, "").unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        assert_eq!(err(page_count(&out)).0, ErrorCode::Encrypted);
        // The P entry: print allowed; copy and modify denied; reserved bits set.
        let text = String::from_utf8_lossy(&out);
        let at = text.find("/P ").unwrap() + 3;
        let p: i64 = text[at..]
            .split(|c: char| !(c == '-' || c.is_ascii_digit()))
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_ne!(p & (1 << 2), 0);
        assert_eq!(p & (1 << 3), 0);
        assert_eq!(p & (1 << 4), 0);
        assert_ne!(p & (1 << 11), 0);
        assert!(p < 0);
        // Owner only: the user password is empty, so the file opens without one.
        let out = protect(&pdf, "", "owner", Cipher::Aes128, Allow::ALL);
        assert!(open(&out, "").is_ok());
        // User only: the owner password is the user password.
        let out = protect(&pdf, "secret", "", Cipher::Aes256, Allow::ALL);
        assert!(open(&out, "").is_err());
        assert!(open(&out, "secret").is_ok());
    }

    #[test]
    fn unicode_passwords_and_object_streams() {
        let mut doc = Document::load_mem(&sample(3, true)).unwrap();
        let mut packed = Vec::new();
        doc.save_with_options(
            &mut packed,
            lopdf::SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&packed).contains("/ObjStm"));
        let out = protect(&packed, "pässwörd ✓", "Ωwner", Cipher::Aes256, Allow::ALL);
        let doc = open(&out, "pässwörd ✓").unwrap();
        let mut plain = Vec::new();
        doc.clone().save_to(&mut plain).unwrap();
        assert_eq!(page_labels(&plain), [1, 2, 3]);
        assert!(open(&out, "Ωwner").is_ok());
        let out = protect(&packed, "café", "", Cipher::Aes128, Allow::ALL);
        assert!(open(&out, "café").is_ok());
    }

    #[test]
    fn encryption_is_seeded_by_the_entropy() {
        let _seed = encrypt::entropy::seed(&[1; 32]);
        let a: [u8; 40] = encrypt::entropy::bytes();
        let b: [u8; 40] = encrypt::entropy::bytes();
        assert_ne!(a, b);
        drop(_seed);
        let mut buf = [0u8; 4];
        assert!(!encrypt::entropy::fill(&mut buf));
        let _seed = encrypt::entropy::seed(&[1; 32]);
        assert_eq!(encrypt::entropy::bytes::<40>(), a);
        let _seed = encrypt::entropy::seed(&[2; 32]);
        assert_ne!(encrypt::entropy::bytes::<40>(), a);
        drop(_seed);
        // Two runs with different entropy get different file identifiers.
        let pdf = sample(1, false);
        let options = EncryptOptions {
            user_password: "u",
            owner_password: "o",
            cipher: Cipher::Aes256,
            allow: Allow::ALL,
        };
        let x = encrypt(&pdf, &options, &[1; 32]).unwrap();
        let y = encrypt(&pdf, &options, &[2; 32]).unwrap();
        let id = |pdf: &[u8]| {
            let d = open(pdf, "u").unwrap();
            d.trailer.get(b"ID").unwrap().clone()
        };
        assert_ne!(id(&x), id(&y));
    }

    #[test]
    fn encrypt_errors() {
        let pdf = sample(1, false);
        let options = |user: &'static str, owner: &'static str, cipher| EncryptOptions {
            user_password: user,
            owner_password: owner,
            cipher,
            allow: Allow::ALL,
        };
        let e = |o: EncryptOptions, entropy: &[u8]| err(encrypt(&pdf, &o, entropy)).0;
        let ok = options("u", "o", Cipher::Aes256);
        assert_eq!(e(ok, &[0; 31]), ErrorCode::InvalidInput);
        assert_eq!(e(ok, &[0; 1025]), ErrorCode::InvalidInput);
        assert_eq!(
            e(options("", "", Cipher::Aes256), &ENTROPY),
            ErrorCode::InvalidInput
        );
        let long: &'static str = "x".repeat(128).leak();
        assert_eq!(
            e(options(long, "", Cipher::Aes256), &ENTROPY),
            ErrorCode::InvalidInput
        );
        assert!(encrypt(&pdf, &options(&long[1..], "", Cipher::Aes256), &ENTROPY).is_ok());
        assert_eq!(
            e(options("", &long[..33], Cipher::Aes128), &ENTROPY),
            ErrorCode::InvalidInput
        );
        let m = encrypt(&pdf, &options("✓", "", Cipher::Aes128), &ENTROPY).unwrap_err();
        assert_eq!(m.code, ErrorCode::InvalidInput);
        assert!(m.message.contains("Latin-1"), "{}", m.message);
        assert_eq!(
            e(options("a\tb", "", Cipher::Aes128), &ENTROPY),
            ErrorCode::InvalidInput
        );
        // A password SASLprep prohibits (a control character).
        assert_eq!(
            e(options("a\u{7}b", "", Cipher::Aes256), &ENTROPY),
            ErrorCode::InvalidInput
        );
        assert_eq!(
            err(encrypt(b"hello", &ok, &ENTROPY)).0,
            ErrorCode::UnsupportedFormat
        );
        let once = encrypt(&pdf, &ok, &ENTROPY).unwrap();
        assert_eq!(err(encrypt(&once, &ok, &ENTROPY)).0, ErrorCode::Encrypted);
    }

    /// An RC4-encrypted copy of `pdf` (V1 = 40-bit, V2 = `bits`), as older writers made them.
    #[allow(deprecated)]
    fn rc4(pdf: &[u8], bits: Option<usize>, user: &str, owner: &str) -> Vec<u8> {
        use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
        let mut doc = Document::load_mem(pdf).unwrap();
        doc.trailer.set(
            "ID",
            vec![
                Object::string_literal("0123456789abcdef"),
                Object::string_literal("0123456789abcdef"),
            ],
        );
        let permissions = Permissions::PRINTABLE | Permissions::COPYABLE;
        let version = match bits {
            None => EncryptionVersion::V1 {
                document: &doc,
                owner_password: owner,
                user_password: user,
                permissions,
            },
            Some(key_length) => EncryptionVersion::V2 {
                document: &doc,
                key_length,
                owner_password: owner,
                user_password: user,
                permissions,
            },
        };
        let state = EncryptionState::try_from(version).unwrap();
        doc.encrypt(&state).unwrap();
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn decrypts_aes_256_and_aes_128_with_either_password() {
        for nested in [false, true] {
            let pdf = sample(3, nested);
            for (cipher, method) in [
                (Cipher::Aes256, Method::Aes256),
                (Cipher::Aes128, Method::Aes128),
            ] {
                let allow = Allow {
                    copy: false,
                    modify: false,
                    ..Allow::ALL
                };
                let locked = protect(&pdf, "user", "owner", cipher, allow);
                for (password, role) in [
                    ("user", OpenedWith::UserPassword),
                    ("owner", OpenedWith::OwnerPassword),
                ] {
                    let d = decrypt(&locked, password).unwrap();
                    assert_eq!(d.method, method);
                    assert_eq!(d.opened_with, role, "{cipher:?} {password}");
                    assert_eq!(d.permissions, allow);
                    // A plain PDF again: every operation accepts it, without an /Encrypt entry.
                    let text = String::from_utf8_lossy(&d.bytes);
                    assert!(!text.contains("/Encrypt") && text.contains("(Page 2)"));
                    assert_eq!(page_count(&d.bytes).unwrap(), 3);
                    assert_eq!(page_labels(&d.bytes), [1, 2, 3]);
                    let doc = Document::load_mem(&d.bytes).unwrap();
                    assert!(doc.catalog().unwrap().has(b"Outlines"));
                    let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
                    let title = doc.get_dictionary(info).unwrap().get(b"Title").unwrap();
                    assert_eq!(title.as_str().unwrap(), b"Sample");
                    // The file identifier is kept; it can be protected again.
                    assert!(doc.trailer.has(b"ID"));
                    let again = protect(&d.bytes, "new", "", Cipher::Aes256, Allow::ALL);
                    assert_eq!(
                        page_labels(&decrypt(&again, "new").unwrap().bytes),
                        [1, 2, 3]
                    );
                }
                assert_eq!(
                    err(decrypt(&locked, "wrong")),
                    (ErrorCode::InvalidInput, None)
                );
                assert_eq!(err(decrypt(&locked, "")).0, ErrorCode::Encrypted);
            }
        }
    }

    #[test]
    fn decrypts_files_without_a_user_password() {
        let pdf = sample(2, false);
        let allow = Allow {
            print: false,
            ..Allow::ALL
        };
        for cipher in [Cipher::Aes256, Cipher::Aes128] {
            let locked = protect(&pdf, "", "owner", cipher, allow);
            let d = decrypt(&locked, "").unwrap();
            assert_eq!(d.opened_with, OpenedWith::NoPassword);
            assert_eq!(d.permissions, allow);
            assert_eq!(page_labels(&d.bytes), [1, 2]);
            assert_eq!(
                decrypt(&locked, "owner").unwrap().opened_with,
                OpenedWith::OwnerPassword
            );
            // A wrong password is reported even though none was needed.
            assert_eq!(err(decrypt(&locked, "guess")).0, ErrorCode::InvalidInput);
        }
        // User password only: it is also the owner password.
        let locked = protect(&pdf, "same", "", Cipher::Aes256, Allow::ALL);
        assert_eq!(
            decrypt(&locked, "same").unwrap().opened_with,
            OpenedWith::OwnerPassword
        );
    }

    #[test]
    fn decrypts_rc4_and_object_streams() {
        let pdf = sample(3, true);
        for (bits, method) in [(None, Method::Rc4(40)), (Some(128), Method::Rc4(128))] {
            let locked = rc4(&pdf, bits, "user", "owner");
            assert_eq!(err(page_count(&locked)).0, ErrorCode::Encrypted);
            let d = decrypt(&locked, "user").unwrap();
            assert_eq!(d.method, method);
            assert_eq!(d.opened_with, OpenedWith::UserPassword);
            assert!(d.permissions.print && d.permissions.copy && !d.permissions.modify);
            assert_eq!(page_labels(&d.bytes), [1, 2, 3]);
            let d = decrypt(&locked, "owner").unwrap();
            assert_eq!(d.opened_with, OpenedWith::OwnerPassword);
            assert_eq!(err(decrypt(&locked, "nope")).0, ErrorCode::InvalidInput);
        }
        // Unicode passwords; input packed into object and cross-reference streams.
        let mut doc = Document::load_mem(&pdf).unwrap();
        let mut packed = Vec::new();
        doc.save_with_options(
            &mut packed,
            lopdf::SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .unwrap();
        let locked = protect(&packed, "pässwörd ✓", "Ωwner", Cipher::Aes256, Allow::ALL);
        let d = decrypt(&locked, "pässwörd ✓").unwrap();
        assert_eq!(d.opened_with, OpenedWith::UserPassword);
        assert_eq!(page_labels(&d.bytes), [1, 2, 3]);
        let text = String::from_utf8_lossy(&d.bytes);
        // No stale object or cross-reference streams of the input (lopdf writes one fresh
        // cross-reference stream for input that had one).
        assert!(!text.contains("/ObjStm") && text.matches("/XRef").count() <= 1);
        assert_eq!(
            decrypt(&locked, "Ωwner").unwrap().opened_with,
            OpenedWith::OwnerPassword
        );
        let locked = protect(&packed, "café", "", Cipher::Aes128, Allow::ALL);
        assert_eq!(
            page_labels(&decrypt(&locked, "café").unwrap().bytes),
            [1, 2, 3]
        );
    }

    #[test]
    fn decrypt_errors() {
        let pdf = sample(1, false);
        let m = decrypt(&pdf, "").unwrap_err();
        assert_eq!(m.code, ErrorCode::InvalidInput);
        assert!(m.message.contains("not encrypted"), "{}", m.message);
        assert_eq!(err(decrypt(&pdf, "x")).0, ErrorCode::InvalidInput);
        assert_eq!(err(decrypt(b"hello", "x")).0, ErrorCode::UnsupportedFormat);
        let locked = protect(&pdf, "u", "o", Cipher::Aes256, Allow::ALL);
        let m = decrypt(&locked, "").unwrap_err();
        assert!(m.message.contains("needs a password"), "{}", m.message);
        let m = decrypt(&locked, "U").unwrap_err();
        assert_eq!(m.message, "The password is incorrect");
        // A password SASLprep prohibits cannot be right.
        assert_eq!(err(decrypt(&locked, "a\u{7}b")).0, ErrorCode::InvalidInput);
        // Too large input is refused before parsing.
        let big = vec![b' '; toolkit_common::PDF_MAX_INPUT + 1];
        assert_eq!(err(decrypt(&big, "u")).0, ErrorCode::LimitExceeded);
    }
}
