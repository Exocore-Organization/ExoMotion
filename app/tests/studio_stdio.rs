//! Drive the built binary with an isolated library. All editing, snapshots and
//! rendering go through MCP. The only input is an original procedural GLB.
#![cfg(not(target_os = "android"))]
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::{
    f32::consts::TAU,
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn gyroscope() -> Vec<u8> {
    let ext = "KHR_materials_pbrSpecularGlossiness";
    let mut doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1,2]}],
        "extensionsRequired":[ext],"extensionsUsed":[ext]});
    let mut bin = vec![];
    for (i, (radius, rgb)) in [
        (1., [0.05, 0.8, 0.64, 1.]),
        (0.72, [0.86, 0.92, 1., 1.]),
        (0.44, [1., 0.29, 0.05, 1.]),
    ]
    .into_iter()
    .enumerate()
    {
        let start = bin.len();
        let point = |u: usize, v: usize| {
            let (s, c) = (TAU * u as f32 / 128.).sin_cos();
            let (z, r) = (TAU * v as f32 / 16.).sin_cos();
            let d = radius + 0.075 * r;
            [d * c, d * s, 0.075 * z]
        };
        for u in 0..128 {
            for v in 0..16 {
                let (a, b, c, d) = (
                    point(u, v),
                    point(u + 1, v),
                    point(u + 1, v + 1),
                    point(u, v + 1),
                );
                for p in [a, b, c, a, c, d] {
                    bin.extend(p.into_iter().flat_map(f32::to_le_bytes));
                }
            }
        }
        let len = bin.len() - start;
        let mut mat = json!({});
        mat["extensions"][ext] = json!({"diffuseFactor":rgb});
        let max = radius + 0.075;
        for (key, row) in [
            ("materials", mat),
            ("nodes", json!({"mesh":i,"name":format!("Ring {}",i+1)})),
            (
                "meshes",
                json!({"primitives":[{"attributes":{"POSITION":i},"material":i}]}),
            ),
            (
                "accessors",
                json!({"bufferView":i,"componentType":5126,"count":len/12,"type":"VEC3","min":[-max,-max,-0.075],"max":[max,max,0.075]}),
            ),
            (
                "bufferViews",
                json!({"buffer":0,"byteOffset":start,"byteLength":len}),
            ),
        ] {
            if i == 0 {
                doc[key] = json!([])
            }
            doc[key].as_array_mut().unwrap().push(row);
        }
    }
    doc["buffers"] = json!([{"byteLength":bin.len()}]);
    let mut j = serde_json::to_vec(&doc).unwrap();
    j.resize(j.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    for n in [2, 28 + j.len() + bin.len(), j.len()] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(b"JSON");
    out.extend(j);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}

#[test]
fn animate_uploaded_glb_in_native_process() {
    let temp = tempfile::tempdir().unwrap();
    let review = |file: &str, data: &[u8]| {
        if let Some(dir) = std::env::var_os("EXOMOTION_3D_REVIEW") {
            fs::write(std::path::Path::new(&dir).join(file), data).unwrap()
        }
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_exomotion"))
        .arg("mcp-stdio")
        .env("EXOMOTION_PROJECT_PATH", temp.path().join("active.json"))
        .env("EXOMOTION_PROJECTS_DIR", temp.path().join("library"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut call = |name: &str, args: Value| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
        writeln!(input, "{request}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let mut data: Value = serde_json::from_str(&line).unwrap();
        let reply = &mut data["result"];
        assert_eq!(
            reply["isError"], false,
            "{name} {}",
            reply["content"][0]["text"]
        );
        let mut value = reply["structuredContent"].take();
        if let Some(png) = reply["content"][1]["data"].as_str() {
            value["png"] = json!(png);
        }
        value
    };
    let id = call(
        "project_create",
        json!({"title":"Gimbal","width":480,"height":480,"fps":24}),
    )["id"]
        .clone();
    call("project_settings", json!({"duration_frames":48}));
    let model = gyroscope();
    review("Gimbal.glb", &model);
    let mut chunk =
        json!({"name":"Gimbal.glb","mime":"model/gltf-binary","offset":0,"bytes":model.len()});
    for block in model.chunks(384 << 10) {
        chunk["data_base64"] = json!(STANDARD.encode(block));
        let answer = call("media_upload", chunk);
        chunk = json!({"offset":answer["next_offset"],"upload_id":answer["upload_id"]});
    }
    let uploads = json!([chunk["upload_id"]]);
    let staged = json!({"project_id":id,"upload_ids":uploads,"background":true});
    let trial = call("model_import", staged.clone());
    let mut status = call(
        "model_import_status",
        json!({"job_id":trial["job_id"],"cancel":true}),
    );
    let wait = Instant::now();
    while status["done"] != true {
        assert!(wait.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        status = call("model_import_status", json!({"job_id":trial["job_id"]}));
    }
    if status["cancel_requested"] == true {
        assert_eq!(status["phase"], "cancelled");
        assert_eq!(status["error"]["code"], "cancelled");
        eprintln!("Cancellation accepted before commit");
    } else {
        // A client can lose the race to commit. In that case undo the
        // completed insertion before retrying the very same staged source.
        assert_eq!(status["result"]["committed"], true);
        call(
            "scene3d_history",
            json!({"project_id":id,"revision":status["result"]["revision"],"action":"undo"}),
        );
    }
    assert_eq!(
        call("scene3d_list", json!({"project_id":id}))["scenes"],
        json!([])
    );
    let started = Instant::now();
    let pending = call(
        "model_import",
        json!({"project_id":id,"upload_ids":uploads,"background":true}),
    );
    let scene = loop {
        let status = call("model_import_status", json!({"job_id":pending["job_id"]}));
        if status["done"] == true {
            assert_eq!(status["phase"], "finished", "{status}");
            break status["result"].clone();
        }
        assert!(started.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
    };
    eprintln!(
        "{} bytes, {} triangles, committed in {:?} (server {} ms)",
        model.len(),
        scene["stats"]["triangles"],
        started.elapsed(),
        scene["elapsed_ms"]
    );
    assert_eq!(scene["committed"], true);
    assert_eq!(scene["stats"]["triangles"], 12288);
    assert_eq!(scene["stats"]["objects"], 3);
    let layer = &scene["layer_id"];
    let mut actions = vec![];
    for part in &scene["parts"].as_array().unwrap()[..] {
        let i = part["part"].as_u64().unwrap();
        let name = part["name"].as_str().unwrap();
        let turn = match name {
            "Ring 1" => [165, 0, 0],
            "Ring 2" => [0, -205, 30],
            "Ring 3" => [150, 180, 0],
            _ => panic!("unexpected part"),
        };
        actions.push(json!({"op":"transform","part":i,"frame":0,"rotation":[0,0,0],"curve":{"Cubic":[0.45,0.05,0.5,0.95]}}));
        actions.push(json!({"op":"transform","part":i,"frame":47,"rotation":turn}));
    }
    actions.extend([
        json!({"op":"camera","frame":0,"rotation":[-25,0,-8]}),
        json!({"op":"camera","frame":47,"rotation":[5,35,18]}),
        json!({"op":"marker","frame":24,"enabled":true}),
    ]);
    call(
        "scene3d_edit",
        json!({"project_id":id,"revision":scene["revision"],"layer_id":layer,"actions":actions}),
    );
    let query = json!({"project_id":id,"layer_id":layer,"part":0,"frame":24});
    let before = call("scene3d_get", query.clone());
    call(
        "project_create",
        json!({"title":"Check","width":96,"height":96,"fps":24}),
    );
    call("project_open", json!({"id":id}));
    let after = call("scene3d_get", query);
    for field in ["parts", "markers", "camera", "stats"] {
        assert_eq!(before[field], after[field], "{field}");
    }
    assert_eq!(after["camera"]["keys"][1]["frame"], 47);
    assert_eq!(after["parts"][0]["keys"][1]["frame"], 47);
    let sheet = call(
        "project_contact_sheet",
        json!({"project_id":id,"frames":[0,10,20,28,38,47],"tile_size":240}),
    );
    let png = STANDARD.decode(sheet["png"].as_str().unwrap()).unwrap();
    review("Gimbal.png", &png);
    let pixels = image::load_from_memory(&png).unwrap();
    assert_ne!(
        pixels.crop_imm(0, 0, 240, 240).to_rgba8(),
        pixels.crop_imm(480, 240, 240, 240).to_rgba8()
    );
    for format in ["mp4", "zip"] {
        if format == "mp4" && Command::new("ffmpeg").arg("-version").output().is_err() {
            continue;
        }
        let job = call("project_export", json!({"project_id":id,"format":format}));
        let start = Instant::now();
        loop {
            let s = call("export_status", json!({"id":job["id"]}));
            if s["progress"] == 100 {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(120));
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut bytes = Vec::new();
        loop {
            let block = call(
                "export_download",
                json!({"id":job["id"],"offset":bytes.len()}),
            );
            bytes.extend(
                STANDARD
                    .decode(block["data_base64"].as_str().unwrap())
                    .unwrap(),
            );
            if block["eof"] == true {
                break;
            }
        }
        call("export_discard", json!({"id":job["id"]}));
        assert!(if format == "zip" {
            bytes.starts_with(b"PK")
        } else {
            bytes.get(4..8) == Some(b"ftyp")
        });
        review(&format!("Gimbal.{format}"), &bytes);
        eprintln!("{format} {} bytes {:?}", bytes.len(), start.elapsed());
        if format == "zip" {
            let restored = call(
                "project_archive_import",
                json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(&bytes))}),
            );
            assert_ne!(restored["id"], id);
            let scenes = call("scene3d_list", json!({"project_id":restored["id"]}));
            assert_eq!(scenes["scenes"].as_array().unwrap().len(), 1);
            let copy = call(
                "scene3d_get",
                json!({"project_id":restored["id"],"layer_id":scenes["scenes"][0]["layer_id"],"part":0,"frame":24}),
            );
            for field in ["parts", "markers", "camera", "stats"] {
                assert_eq!(copy[field], after[field], "archive {field}");
            }
        }
    }
    let memory = call("import_capabilities_get", json!({}));
    eprintln!("Process peak bytes {}", memory["process_peak_bytes"]);
    drop(input);
    assert!(child.wait().unwrap().success());
}
