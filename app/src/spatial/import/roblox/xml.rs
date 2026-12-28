use super::*;
use roxmltree::{Document, Node, ParsingOptions};

fn number<T: std::str::FromStr>(p: Node<'_, '_>) -> Result<T> {
    p.text()
        .unwrap_or_default()
        .trim()
        .parse()
        .map_err(|_| INVALID.into())
}
fn xyz(p: Node<'_, '_>, keys: [&str; 3]) -> Result<Point> {
    let mut v = [0.; 3];
    for (i, key) in keys.into_iter().enumerate() {
        v[i] = number(p.children().find(|n| n.has_tag_name(key)).ok_or(INVALID)?)?;
    }
    Ok(v)
}
fn property(item: &mut Item, p: Node<'_, '_>) -> Result<()> {
    let name = p.attribute("name").unwrap_or_default();
    match name {
        "MeshType" if item.modifier() => item.mesh_type = number(p)?,
        "Scale" if item.modifier() => item.mesh_scale = xyz(p, ["X", "Y", "Z"])?,
        "Offset" if item.modifier() => item.mesh_offset = xyz(p, ["X", "Y", "Z"])?,
        "Name" => item.set_name(p.text().unwrap_or_default()),
        "CFrame" | "CoordinateFrame" if item.shape != EMPTY => {
            item.pos = xyz(p, ["X", "Y", "Z"])?;
            item.rotation = [
                xyz(p, ["R00", "R01", "R02"])?,
                xyz(p, ["R10", "R11", "R12"])?,
                xyz(p, ["R20", "R21", "R22"])?,
            ];
        }
        "size" | "Size" if item.shape != EMPTY => item.size = xyz(p, ["X", "Y", "Z"])?,
        "shape" | "Shape" if item.class == "Part" => item.shape = number(p)?,
        "Transparency" if item.shape != EMPTY => item.transparency = number(p)?,
        "BrickColor" | "brickColor" if item.shape != EMPTY => item.set_brick(number(p)?),
        "Color3uint8" | "Color" if item.shape != EMPTY => {
            item.rgb = Some(if p.children().any(|n| n.has_tag_name("R")) {
                color(xyz(p, ["R", "G", "B"])?)
            } else {
                let [_, r, g, b] = number::<u32>(p)?.to_be_bytes();
                [r, g, b]
            });
        }
        _ => {}
    }
    Ok(())
}
pub(super) fn decode(bytes: &[u8]) -> Result<Vec<Item>> {
    // roxmltree estimates attribute capacity from the number of equals signs.
    if bytes.iter().filter(|&&b| b == b'=').take(200_001).count() > 200_000 {
        return Err(LIMIT.into());
    }
    let doc = Document::parse_with_options(
        std::str::from_utf8(bytes).map_err(|_| INVALID)?,
        ParsingOptions {
            nodes_limit: 200_000,
            allow_dtd: false,
            ..Default::default()
        },
    )
    .map_err(|e| format!("Roblox XML: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("roblox") || root.attribute("version").is_some_and(|v| v != "4") {
        return Err("Expected Roblox XML version 4".into());
    }
    let mut items = vec![];
    let mut parents = HashMap::new();
    for n in root.descendants().filter(|n| n.has_tag_name("Item")) {
        if items.len() >= MAX_ITEMS {
            return Err(LIMIT.into());
        }
        let mut item = Item::new(n.attribute("class").ok_or(INVALID)?)?;
        if let Some(parent) = n.parent().filter(|p| p != &root) {
            item.parent = Some(*parents.get(&parent.id()).ok_or(INVALID)?);
        }
        if let Some(props) = n.children().find(|p| p.has_tag_name("Properties")) {
            for p in props.children().filter(Node::is_element) {
                property(&mut item, p)?;
            }
        }
        parents.insert(n.id(), items.len());
        items.push(item);
    }
    Ok(items)
}
