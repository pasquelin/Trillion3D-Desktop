//! `kdl`: the user file as a document (with the position of each entry when its `span` option
//! is on), its first integer setting changed in place, the text kept for it written again.

/// The line the bench changes for an incremental build of this candidate.
const MARK: i64 = 0;

/// The sum of the positions of the entries of `nodes`: what a reader with positions reads.
#[cfg(feature = "kdl-span")]
fn positions(nodes: &[kdl::KdlNode]) -> usize {
    nodes
        .iter()
        .map(|n| {
            n.entries().iter().map(|e| e.span().offset()).sum::<usize>()
                + n.children().map_or(0, |c| positions(c.nodes()))
        })
        .sum()
}

/// Reads `text`, changes the first integer of `values`, writes it back.
pub fn read_write(text: &str) -> Result<String, String> {
    let mut doc = kdl::KdlDocument::parse_v2(text).map_err(|e| e.to_string())?;
    #[cfg(feature = "kdl-span")]
    if positions(doc.nodes()) == 0 {
        return Err(crate::NO_POSITION.into());
    }
    let entry = doc
        .get_mut("values")
        .and_then(|n| n.children_mut().as_mut())
        .and_then(|c| {
            c.nodes_mut()
                .iter_mut()
                .filter_map(|n| n.entries_mut().first_mut())
                .find(|e| matches!(e.value(), kdl::KdlValue::Integer(_)))
        })
        .ok_or(crate::NO_INTEGER_SETTING)?;
    let old = match entry.value() {
        kdl::KdlValue::Integer(i) => *i,
        _ => 0,
    };
    let new = kdl::KdlValue::Integer(old.wrapping_add(i128::from(MARK + 1)));
    if let Some(format) = entry.format_mut() {
        format.value_repr = new.to_string();
    }
    entry.set_value(new);
    Ok(doc.to_string())
}
