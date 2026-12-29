use super::*;
use crate::{archive, export::effect_checks::render_state, spatial, state::EditorState};
use exomotion_shared::project::{FrameRate, Project};
use std::fs;

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/roblox")
        .join(name)
}
fn lookout(name: &str) -> Model {
    spatial::load(&[file(name)]).unwrap().1
}

// Original fixture serialized with rbx_binary and rbx_xml 3.1, independent
// of both importers. Binary place uses LZ4 and binary model uses Zstandard.
#[test]
fn all_formats_preserve_geometry_and_color() {
    let m = lookout("Lookout.rbxlx");
    assert_eq!(m.parts.len(), 11);
    assert_eq!(m.faces.len(), 7 * 12 + 64 + 224 + 8 + 6);
    assert_eq!(m.parts[0].name, "Foundation");
    assert_eq!(m.faces[0].1, [38, 91, 98]);
    assert_eq!(m.faces[m.parts[6].start].1, [255, 187, 49]);
    assert!(m.parts[6].pivot[1] < m.parts[0].pivot[1]);
    assert!(m.parts[3].pivot[0] < m.parts[4].pivot[0]);
    let tri = m.faces[m.parts[3].start].0;
    assert!(tri[1][0] > tri[0][0] && tri[1][1] < tri[0][1]);
    let baseline = m.render([-18., 24., 15.], 180);
    assert!(baseline.pixels().iter().any(|p| p.r() > 160 && p.g() < 90));
    for name in [
        "Lookout.rbxl",
        "Lookout.rbxm",
        "Lookout.rbxmx",
        "Lookout-raw.rbxm",
    ] {
        let other = lookout(name);
        assert_eq!(other.parts, m.parts, "{name}");
        assert_eq!(other.faces, m.faces, "{name}");
        assert_eq!(baseline, other.render([-18., 24., 15.], 180), "{name}");
    }
}
#[test]
fn workspace_visibility_brick_color_and_companions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.RBLX");
    fs::write(&path,r#"<roblox version="4">
    <Item class="ServerStorage"><Item class="Part"/></Item>
    <Item class="Workspace">
    <Item class="Script"><Properties><ProtectedString name="Source">ignored</ProtectedString></Properties></Item>
    <Item class="Part"><Properties><int name="BrickColor">21</int></Properties></Item>
    <Item class="MeshPart"><Properties><string name="Name">Roof</string></Properties></Item>
    </Item></roblox>"#).unwrap();
    let obj = dir.path().join("Roof.obj");
    fs::write(&obj, "v -1 0 0\nv 1 0 0\nv 0 2 0\nf 1 2 3\n").unwrap();
    let m = spatial::load(std::slice::from_ref(&path)).unwrap().1;
    assert_eq!(m.parts.len(), 1);
    assert!(m.import_note.contains("1 unsupported"));
    assert_eq!(m.faces[0].1, [196, 40, 28]);
    let m = spatial::load(&[obj, path]).unwrap().1;
    assert_eq!(m.parts.len(), 2);
    assert_eq!(m.parts[1].name, "Roof");
    assert_eq!(m.faces.len(), 13);
    assert!(m.faces[12].0[2][1] < m.faces[12].0[0][1]);
}
#[test]
fn reject_invalid_data_and_bound_memory() {
    let mut src = fs::read(file("Lookout.rbxl")).unwrap();
    for n in 0..src.len() {
        assert!(binary::decode(&src[..n]).is_err());
    }
    src[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(binary::decode(&src).is_err());
    src[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(binary::decode(&src).is_err());
    assert!(
        xml::decode(br#"<!DOCTYPE roblox [<!ENTITY bad "x">]><roblox>&bad;</roblox>"#).is_err()
    );
    assert!(xml::decode(b"<other/>").is_err());
    let mut p = Item::new("Part").unwrap();
    p.parent = Some(0);
    assert!(assemble(vec![p], &HashMap::new()).is_err());
    let parts = (0..257).map(|_| Item::new("Part").unwrap()).collect();
    let merged = assemble(parts, &HashMap::new()).unwrap();
    assert_eq!(merged.parts.len(), 1);
    assert_eq!(merged.faces.len(), 257 * 12);
    let many = (0..1700).map(|_| Item::new("Part").unwrap()).collect();
    assert_eq!(
        assemble(many, &HashMap::new()).unwrap().faces.len(),
        1700 * 12
    );
    let many = (0..1000).map(|_| Item::new("MeshPart").unwrap()).collect();
    let geometry = HashMap::from([("MeshPart", vec![[[0.; 3]; 3]; 1001])]);
    assert!(assemble(many, &geometry).is_err());
}
#[test]
fn editable_archive_and_native_frames() {
    let mut model = lookout("Lookout.rbxl");
    model.parts[2].color = Some([0, 255, 187]);
    let mut p = Project::new(
        "lookout",
        "Lookout · Roblox",
        640,
        480,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    p.duration_frames = 72;
    p.metadata.insert(
        crate::state::BACKGROUND_METADATA_KEY.into(),
        serde_json::json!([22, 31, 48, 255]),
    );
    let mut s = EditorState::new(p, None);
    spatial::insert(&mut s, "Lookout", model);
    s.layers[0].end_sec = 3.;
    for (frame, y) in [(0, -32.), (36, 0.), (71, 52.)] {
        s.seek_frame(frame);
        s.layers[0].orbit = [-14., y, 18.];
        crate::inspector::keyframe(&mut s);
    }
    s.seek_frame(0);
    s.sync_project().unwrap();
    let bytes = archive::zip(&s.project).unwrap();
    let p = archive::read(&bytes).unwrap();
    let mut saved = EditorState::new(p.clone(), None);
    let m = saved.layers[0].model.as_ref().unwrap();
    assert_eq!(m.parts[2].color, Some([0, 255, 187]));
    let image = render_state(&mut saved, 36);
    assert_eq!(image, render_state(&mut s, 36));
    assert!(image.pixels().any(|p| p[1] > 140 && p[0] < 8 && p[2] > 95));
    assert_ne!(image, render_state(&mut saved, 0));
    if let Some(path) = std::env::var_os("EXO_LOOKOUT_OUTPUT") {
        let path = PathBuf::from(path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("Lookout.zip"), bytes).unwrap();
        image.save(path.join("Lookout.png")).unwrap();
        crate::export::native::write_frames(
            p,
            crate::export::Format::Mp4,
            &path.join("Lookout.mp4"),
            |_| Ok(()),
        )
        .unwrap();
    }
}

#[test]
fn special_mesh_replaces_parent_geometry() {
    let items = xml::decode(
        br#"<roblox version="4"><Item class="Part">
        <Item class="SpecialMesh"><Properties>
        <token name="MeshType">3</token>
        <Vector3 name="Offset"><X>2</X><Y>4</Y><Z>3</Z></Vector3>
        <Vector3 name="Scale"><X>2</X><Y>1</Y><Z>1</Z></Vector3>
        </Properties></Item></Item></roblox>"#,
    )
    .unwrap();
    let m = assemble(items, &HashMap::new()).unwrap();
    assert_eq!(m.faces.len(), 224);
    assert!(m.faces.iter().flat_map(|f| f.0).any(|v| v == [6., -4., 3.]));
}

#[test]
fn local_glb_companion_keeps_meshpart_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mesh.rbxmx");
    fs::write(
        &path,
        r#"<roblox version="4"><Item class="MeshPart"><Properties>
        <string name="Name">Spire</string>
        <Vector3 name="size"><X>2</X><Y>8</Y><Z>1</Z></Vector3>
        <Content name="MeshId"><url>rbxassetid://123</url></Content>
    </Properties></Item></roblox>"#,
    )
    .unwrap();
    assert!(spatial::load(std::slice::from_ref(&path))
        .unwrap_err()
        .contains("No local geometry"));
    let mut json=serde_json::json!({
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],
        "buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}]
    }).to_string();
    while !json.len().is_multiple_of(4) {
        json.push(' ');
    }
    let mut data = b"glTF".to_vec();
    for v in [2u32, 28 + json.len() as u32 + 36, json.len() as u32] {
        data.extend(v.to_le_bytes());
    }
    data.extend(b"JSON");
    data.extend(json.as_bytes());
    data.extend(36u32.to_le_bytes());
    data.extend(b"BIN\0");
    for v in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        data.extend(v.to_le_bytes());
    }
    let glb = dir.path().join("Spire.glb");
    fs::write(&glb, data).unwrap();
    let m = spatial::load(&[path, glb]).unwrap().1;
    let [a, b, c] = m.faces[0].0;
    assert!((a[1] - c[1] - 4. * (b[0] - a[0])).abs() < 1e-5);
    assert!(a[1] > c[1] && a[0] < b[0]);
}

#[test]
#[ignore = "set EXO_WORLD to a large Roblox place or its ZIP"]
fn world_zip_render() {
    let path = PathBuf::from(std::env::var_os("EXO_WORLD").unwrap());
    let (name, m) = spatial::load(&[path]).unwrap();
    eprintln!(
        "{name} tracks={} faces={} {}",
        m.parts.len(),
        m.faces.len(),
        m.import_note
    );
    assert!(m.faces.len() > 20_000 && m.parts.len() <= MAX_PARTS);
    let mut p = Project::new(
        "world",
        &name,
        960,
        720,
        FrameRate {
            numerator: 24,
            denominator: 1,
        },
    );
    p.duration_frames = 60;
    p.metadata.insert(
        crate::state::BACKGROUND_METADATA_KEY.into(),
        serde_json::json!([58, 74, 99, 255]),
    );
    let mut s = EditorState::new(p, None);
    spatial::insert(&mut s, &name, m);
    s.layers[0].end_sec = 2.5;
    for (frame, turn) in [(0, -23.), (59, 23.)] {
        s.seek_frame(frame);
        s.layers[0].orbit = [-38., turn, 12.];
        s.layers[0].scale = [1.08, 1.44];
        crate::inspector::keyframe(&mut s);
    }
    s.seek_frame(0);
    let image = render_state(&mut s, 0);
    assert!(image.pixels().filter(|p| **p != image[(0, 0)]).count() > 1024);
    s.sync_project().unwrap();
    let bytes = archive::zip(&s.project).unwrap();
    eprintln!("Archived {} bytes", bytes.len());
    let mut saved = EditorState::new(archive::read(&bytes).unwrap(), None);
    assert!(
        saved.layers[0].model.as_ref().unwrap().faces == s.layers[0].model.as_ref().unwrap().faces
    );
    assert!(image == render_state(&mut saved, 0));
    assert!(image != render_state(&mut saved, 59));
    if let Some(dir) = std::env::var_os("EXO_WORLD_OUTPUT") {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).unwrap();
        image.save(dir.join("world.png")).unwrap();
        fs::write(dir.join("world.zip"), bytes).unwrap();
        crate::export::native::write_frames(
            saved.project,
            crate::export::Format::Mp4,
            &dir.join("world.mp4"),
            |_| Ok(()),
        )
        .unwrap();
    }
}

#[test]
fn streams_large_binary_place_and_single_world_zip() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("world.rbxl");
    let data = fs::read(file("Lookout.rbxl")).unwrap();
    let mut f = fs::File::create(&path).unwrap();
    f.write_all(&data[..32]).unwrap();
    // Unused asset block larger than both the old picker and decode budgets.
    f.write_all(b"SSTR").unwrap();
    f.write_all(&0u32.to_le_bytes()).unwrap();
    f.write_all(&(34u32 << 20).to_le_bytes()).unwrap();
    f.write_all(&0u32.to_le_bytes()).unwrap();
    use std::io::{Seek, SeekFrom};
    f.seek(SeekFrom::Current(34 << 20)).unwrap();
    f.write_all(&data[32..]).unwrap();
    drop(f);
    let world = spatial::load(&[path]).unwrap().1;
    let path = tmp.path().join("map.zip");
    for count in 1..=2 {
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for i in 0..count {
            zip.start_file(
                format!("folder/map{i}.rbxl"),
                zip::write::FileOptions::default(),
            )
            .unwrap();
            zip.write_all(&data).unwrap();
        }
        drop(zip.finish().unwrap());
        let result = spatial::load(std::slice::from_ref(&path));
        if count == 1 {
            assert_eq!(result.unwrap().1.faces, world.faces);
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn rounded_head_keeps_local_extents_and_parent_color() {
    let mut part = Item::new("Part").unwrap();
    part.size = [1.; 3];
    part.rgb = Some([255, 140, 76]);
    let mut modifier = Item::new("SpecialMesh").unwrap();
    modifier.parent = Some(0);
    modifier.mesh_type = 0;
    let m = assemble(vec![part, modifier], &HashMap::new()).unwrap();
    assert_eq!(m.faces.len(), 96);
    assert!(m.faces.iter().all(|(_, rgb)| *rgb == [255, 140, 76]));
    for axis in 0..3 {
        let verts = || m.faces.iter().flat_map(|(t, _)| t.iter().map(|p| p[axis]));
        assert_eq!(verts().fold(f32::NEG_INFINITY, f32::max), 0.5);
        assert_eq!(verts().fold(f32::INFINITY, f32::min), -0.5);
    }
}
