use super::*;
use std::collections::BTreeSet;
use std::io::Cursor;

// Exercise the same HTTP parser, origin checks, routing and response writer without a socket.
struct Connection {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}
impl Read for Connection {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(buf)
    }
}
impl Write for Connection {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
pub(super) fn request(method: &str, path: &str, body: &str, headers: &str) -> String {
    let raw=format!("{method} {path} HTTP/1.1\r\nHost: localhost:20444\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len());
    let mut stream = Connection {
        input: Cursor::new(raw.into_bytes()),
        output: vec![],
    };
    serve_http(&mut stream, 20444).unwrap();
    String::from_utf8(stream.output).unwrap()
}

fn post(path: &str, body: Value) -> Value {
    let response = request("POST", path, &body.to_string(), "");
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    response_json(&response)
}
pub(crate) fn invoke(name: &str, args: Value) -> Value {
    post("/mcp",json!({"jsonrpc":"2.0","id":123,"method":"tools/call","params":{"name":name,"arguments":args}}))["result"].take()
}

#[test]
fn mcp_docs_routes_match_tools_and_port() {
    let info = response_json(&request("GET", "/mcp/", "", ""));
    assert_eq!(info["docs"], "/mcp/docs");
    let resources = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}),
    );
    let uri = &resources["result"]["resources"][0]["uri"];
    assert_eq!(uri, "http://localhost:20444/mcp/docs");
    let guide = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":uri}}),
    );
    let response = request("GET", "/mcp/docs", "", "");
    assert!(response.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8"));
    assert!(response.contains("http://localhost:20444/mcp/docs"));
    assert_eq!(
        guide["result"]["contents"][0]["text"],
        response.split_once("\r\n\r\n").unwrap().1
    );
    assert_eq!(response, request("GET", "/mcp/docs/?from=ai", "", ""));
    assert!(
        request("GET", "/mcp/docs", "", "Origin: https://example.com\r\n")
            .starts_with("HTTP/1.1 403")
    );
    let tools = response_json(&request("GET", "/mcp/tools", "", ""));
    let listed = post(
        "/mcp/",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    );
    assert_eq!(listed["result"]["tools"], tools);
    for t in tools.as_array().unwrap() {
        let key = t["name"].as_str().unwrap();
        assert_eq!(response.matches(&format!("### {key}\n")).count(), 1);
        assert!(response.contains(&t["inputSchema"].to_string()));
    }
    let mut examples = BTreeSet::new();
    for line in response.lines().filter(|line| line.starts_with('{')) {
        let example: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line} {e}"));
        if let Some(name) = example["name"].as_str() {
            examples.insert(name.to_owned());
            let t = tools
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap();
            catalog::validate(&t["inputSchema"], &example["arguments"], name).unwrap();
        }
    }
    assert_eq!(examples.len(), tools.as_array().unwrap().len());
}

#[test]
fn mcp_all_tools_over_http() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("mcp-workflow"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    let mut used = BTreeSet::new();
    let mut tool = |name: &'static str, args: Value| {
        let result = invoke(name, args);
        assert_eq!(
            result["isError"], false,
            "{name} {}",
            result["content"][0]["text"]
        );
        used.insert(name);
        result["structuredContent"].clone()
    };
    assert_eq!(tool("skill_read", json!({}))["markdown"], EDITING_SKILL);
    let app = &mut crate::app::MotionApp::default();
    let ctx = eframe::egui::Context::default();
    let nav = tool(
        "home_navigate",
        json!({"page":"projects","sort":"name","search":"Sample","theme":"dark"}),
    );
    assert!(post("/api/view", json!({"busy":true})).is_null());
    app.apply_view(&ctx, post("/api/view", json!({})));
    app.poll_view(&ctx);
    let home = tool("home_get", json!({}));
    assert_eq!(home["ui"]["observed"]["page"], "projects");
    assert_eq!(home["ui"]["observed"]["search"], "Sample");
    assert_eq!(home["ui"]["observed"]["revision"], nav["revision"]);
    let project = tool(
        "project_create",
        json!({"title":"Sample","width":96,"height":96,"fps":24}),
    );
    assert_eq!(
        tool("project_list", json!({}))["active_project_id"],
        project["id"]
    );
    let inspection = tool("project_inspect", json!({"project_id":project["id"]}));
    assert_eq!(inspection["project"]["id"], project["id"]);
    assert_eq!(inspection["total_layers"], 0);
    assert_eq!(
        tool("project_resume", json!({"project_id":project["id"]}))["project"]["id"],
        project["id"]
    );
    tool("project_set_title", json!({"title":"Sample 2"}));
    tool("project_settings", json!({"duration_frames":120}));
    let layer =
        tool("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["layer"]["id"].clone();
    let controller = tool("layer_add", json!({"kind":"null"}));
    assert_eq!(controller["layer"]["scale"], json!([1.0, 1.0]));
    assert_eq!(controller["layer"]["shape"], "Null");
    let parent = controller["layer"]["id"].clone();
    assert_eq!(tool("layer_locate", json!({"layer_id":parent}))["index"], 0);
    let selected = tool("layer_select", json!({"layer_ids":[layer,parent]}));
    assert_eq!(selected["view"]["layer_ids"], json!([layer, parent]));
    let copied = tool("layer_copy", json!({"layer_ids":[layer,parent],"frame":2}));
    let ids = &copied["layer_ids"];
    assert_eq!(ids.as_array().unwrap().len(), 2);
    assert_eq!(
        tool("layer_locate", json!({"layer_id":ids[0]}))["start_frame"],
        2
    );
    tool("layer_cut", json!({"layer_ids":ids,"frame":0}));
    assert_eq!(
        tool(
            "layer_trim",
            json!({"layer_id":ids[0],"frame":10,"action":"trim_end"})
        )["end_frame"],
        10
    );
    tool("layer_delete_many", json!({"layer_ids":ids}));
    tool("layer_parent", json!({"layer_id":layer,"parent_id":parent}));
    tool("layer_parent", json!({"layer_id":layer,"parent_id":null}));
    let other = tool("layer_duplicate", json!({"layer_id":layer}))["id"].clone();
    tool("layer_move", json!({"layer_id":other,"index":0}));
    assert_eq!(tool("layer_list", json!({}))["layers"][0]["id"], other);
    let both = json!([layer, other]);
    tool(
        "layer_align",
        json!({"layer_ids":both,"alignment":"center_h"}),
    );
    tool(
        "layer_timing",
        json!({"layer_ids":both,"action":"align_start"}),
    );
    let group = tool("layer_group", json!({"layer_ids":both,"mode":"mask"}))["id"].clone();
    tool(
        "layer_update",
        json!({"layer_id":layer,"properties":{"position":[0.4,0.4],"skew_x":5,"color_keyframes":[{"time_sec":1,"color":[255,0,0,255]}]}}),
    );
    assert_eq!(tool("layer_get", json!({"layer_id":layer}))["skew_x"], 5.0);
    assert!(
        tool("assets_list", json!({"category":"effects"}))["count"]
            .as_u64()
            .unwrap()
            > 200
    );
    tool("effect_inspect", json!({"path":"effects/flip.json"}));
    let catalog = tool("effect_list", json!({}));
    assert_eq!(catalog["count"], 251);
    assert_eq!(
        tool("effect_get", json!({"effect_type":"flip","layer_id":layer}))["presets"][1]["code"],
        "FH"
    );
    tool(
        "effect_favorite",
        json!({"effect_type":"flip","preset":"FH","favorite":true}),
    );
    let effect = tool(
        "layer_effect_add",
        json!({"layer_id":layer,"effect_type":"flip","preset":"TI"}),
    );
    assert_eq!(effect["keyframes"]["rotY"][1]["frame"], 12);
    let eid = &effect["id"];
    let patch = json!({"layer_id":layer,"effect_id":eid,"parameters":{"rotX":13},"keyframes":{"rotY":[{"frame":0,"value":5},{"frame":10,"value":45,"interpolation":"hold"}]}});
    tool("layer_effect_update", patch);
    let prev = tool("project_get", json!({}));
    for (name, args) in [
        (
            "layer_effect_update",
            json!({"layer_id":layer,"effect_id":eid,"parameters":{"rotX":"bad"}}),
        ),
        (
            "layer_effect_add",
            json!({"layer_id":layer,"effect_type":"missing"}),
        ),
        ("layer_move", json!({"layer_id":layer,"index":55})),
        (
            "layer_update",
            json!({"layer_id":layer,"properties":{"transform_keyframes":[{}]}}),
        ),
        ("project_open", json!({"id":"../active"})),
        (
            "image_add",
            json!({"name":"invalid","data_url":"/etc/passwd"}),
        ),
        ("editor_view", json!({"tab":"missing"})),
        ("timeline_markers", json!({"frames":[1,1]})),
        ("layer_group", json!({"layer_ids":[layer,parent]})),
        ("project_settings", json!({"width":1})),
    ] {
        assert_eq!(invoke(name, args)["isError"], true, "{name}")
    }
    assert_eq!(prev, tool("project_get", json!({})));
    let cmd = tool(
        "editor_view",
        json!({"layer_id":layer,"tab":"effects","effect_id":eid,"zoom_pct":150,"show_grid":true}),
    );
    app.apply_view(&ctx, post("/api/view", json!({})));
    let s = app.editor.as_ref().unwrap();
    assert_eq!(s.group_path, [group.as_str().unwrap()]);
    assert!(s.inspector_open && s.show_grid);
    assert_eq!(s.zoom_pct, 150);
    assert_eq!(s.tab, crate::state::InspectorTab::Effects);
    assert_eq!(s.selected().unwrap().effects[0].parameters["rotX"], 13);
    assert!(post("/api/view", json!({"revision":cmd["revision"]})).is_null());
    tool(
        "layer_effect_remove",
        json!({"layer_id":layer,"effect_id":eid}),
    );
    tool("layer_ungroup", json!({"layer_id":group}));
    tool("layer_preset_save", json!({"layer_ids":[layer]}));
    tool("layer_preset_apply", json!({"layer_ids":[other],"index":0}));
    tool("timeline_markers", json!({"frames":[24,0]}));
    tool("timeline_set_playhead", json!({"frame":12}));
    assert_eq!(tool("marker_add", json!({}))["frames"], json!([0, 12, 24]));
    assert_eq!(
        tool("marker_remove", json!({"frame":12}))["frames"],
        json!([0, 24])
    );
    tool(
        "camera_settings",
        json!({"fov":52,"fog":true,"fog_settings":{"near":0,"far":900,"color":[1,2,3]}}),
    );
    let scene = tool("editor_get", json!({}));
    assert_eq!(scene["markers_sec"], json!([0., 1.]));
    assert_eq!(scene["camera"]["fov"], 52.0);
    let preview = tool("project_preview", json!({"max_size":64}));
    assert_eq!(preview["frame"], 12);
    assert_eq!(preview["project_id"], project["id"]);
    let png = tool("frame_preview", json!({"frame":0,"max_size":64}));
    assert!(png["data_url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(tool("editor_get", json!({}))["project"]["frame"], 12);
    tool(
        "image_add",
        json!({"name":"Frame","data_url":png["data_url"]}),
    );
    tool("layer_split", json!({"layer_id":layer}));
    tool("layer_delete", json!({"layer_id":other}));
    let saved = tool("project_get", json!({}));
    let copy = tool("project_duplicate", json!({}));
    let imported = tool("project_import", json!({"project":saved}));
    assert_ne!(copy["id"], imported["id"]);
    tool("project_open", json!({"id":project["id"]}));
    assert_eq!(tool("project_get", json!({})), saved);
    let catalog = tool_catalog();
    let renamed = tool(
        "project_manage",
        json!({"action":"rename","ids":[project["id"]],"title":"Renamed"}),
    );
    assert!(renamed["projects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["title"] == "Renamed"));
    let duplicated = tool(
        "project_manage",
        json!({"action":"duplicate","ids":[project["id"]]}),
    );
    assert!(duplicated["projects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["title"] == "Renamed Copy"));
    assert_eq!(
        invoke(
            "project_manage",
            json!({"action":"trash","ids":[project["id"],"../invalid"]})
        )["isError"],
        true
    );
    assert_eq!(tool("project_list", json!({})), duplicated);
    let ids = json!([project["id"], copy["id"]]);
    let removed = tool("project_manage", json!({"action":"trash","ids":ids}));
    assert_eq!(removed["trash"].as_array().unwrap().len(), 2);
    assert_ne!(removed["active_project_id"], project["id"]);
    assert!(store_project(&serde_json::from_value::<Project>(saved.clone()).unwrap()).is_err());
    let restored = tool("project_manage", json!({"action":"restore","ids":ids}));
    assert_eq!(restored["trash"], json!([]));
    assert_eq!(
        restored["projects"].as_array().unwrap().len(),
        duplicated["projects"].as_array().unwrap().len()
    );
    assert_eq!(
        tool("project_open", json!({"id":project["id"]}))["title"],
        "Renamed"
    );
    use base64::{engine::general_purpose::STANDARD, Engine};
    let media = include_bytes!("silent.mp4");
    let v=tool("video_add",json!({"name":"Blue","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(media))}))["layer_id"].clone();
    tool("media_action", json!({"layer_id":v,"action":"flip_x"}));
    let v_before = tool("project_get", json!({}))["id"].clone();
    let element = tool(
        "media_action",
        json!({"layer_id":v,"action":"save_element"}),
    );
    assert_ne!(v_before, element["id"]);
    assert_eq!(v_before, tool("project_get", json!({}))["id"]);
    let a = tool("audio_extract", json!({"layer_id":v}))["layer_id"].clone();
    assert_eq!(
        tool("layer_get", json!({"layer_id":v}))["muted_audio"],
        true
    );
    assert_eq!(
        tool("layer_get", json!({"layer_id":a}))["muted_audio"],
        false
    );
    let data = tool("project_get", json!({}));
    let uri = data["media"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "audio")
        .unwrap()["uri"]
        .clone();
    tool(
        "audio_add",
        json!({"name":"Independent clip","data_url":uri,"frame":0}),
    );
    let txt = tool("layer_add", json!({"kind":"text","text":"Test"}))["layer"]["id"].clone();
    let font = include_bytes!("../../../assets/fonts/Lora-Variable.ttf");
    tool(
        "font_add",
        json!({"name":"Sample","layer_id":txt,"data_url":format!("data:font/ttf;base64,{}",STANDARD.encode(font))}),
    );
    assert_eq!(
        tool("layer_get", json!({"layer_id":txt}))["custom_font"],
        "Sample"
    );
    let upload = tool(
        "media_upload",
        json!({"name":"Shot","mime":"video/mp4","bytes":media.len(),"offset":0,"data_base64":STANDARD.encode(&media[..20])}),
    );
    assert_eq!(upload["complete"], false);
    let key = &upload["upload_id"];
    assert_eq!(
        invoke("media_layer_add", json!({"upload_id":key}))["isError"],
        true
    );
    assert_eq!(
        invoke(
            "media_upload",
            json!({"upload_id":key,"offset":0,"data_base64":"YWJj"})
        )["isError"],
        true
    );
    let done = tool(
        "media_upload",
        json!({"upload_id":key,"offset":20,"data_base64":STANDARD.encode(&media[20..])}),
    );
    assert_eq!(done["complete"], true);
    let placed = tool("media_layer_add", json!({"upload_id":key,"frame":2}));
    assert_eq!(placed["frame"], 2);
    let audio = tool("media_import", json!({"name":"Intro","data_url":uri}));
    tool(
        "audio_clip_add",
        json!({"upload_id":audio["upload_id"],"frame":0}),
    );
    tool(
        "audio_track_add",
        json!({"upload_id":audio["upload_id"],"frame":2}),
    );
    tool(
        "font_upload",
        json!({"name":"Sample","layer_id":txt,"data_url":format!("data:font/ttf;base64,{}",STANDARD.encode(font))}),
    );
    let review = tool("timeline_review", json!({}));
    let audio_before = tool("editor_get", json!({}))["audio_tracks"].clone();
    assert!(!audio_before.as_array().unwrap().is_empty());
    let accent = tool(
        "layer_add",
        json!({"kind":"shape","start_frame":0,"end_frame":12}),
    )["layer"]["id"]
        .clone();
    let shot = tool(
        "scene_cut",
        json!({"project_id":review["project_id"],"layer_ids":[accent],"start_frame":2,"end_frame":10}),
    );
    assert_eq!(shot["effect"]["effect_type"], "boxblur");
    assert_eq!(shot["effect"]["enabled"], true);
    assert_eq!(tool("editor_get", json!({}))["audio_tracks"], audio_before);
    let inventory = tool("media_list", json!({}));
    assert!(!inventory.to_string().contains("base64,"));
    assert_eq!(inventory["custom_fonts"], json!(["Sample"]));
    assert!(inventory["clips"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["layer_id"] == placed["layer_id"] && c["start_frame"] == 2));
    assert!(inventory["assets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["kind"] == "audio" && m["embedded"] == true));
    assert_eq!(
        invoke("media_list", json!({"project_id":"other"}))["isError"],
        true
    );
    let job = tool(
        "project_export",
        json!({"format":"zip","project_id":inventory["project_id"]}),
    );
    let started = std::time::Instant::now();
    let size = loop {
        let status = tool("export_status", json!({"id":job["id"]}));
        if status["progress"] == 100 {
            assert!(status.get("path").is_none());
            break status["bytes"].as_u64().unwrap();
        }
        assert!(started.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(
        invoke("export_download", json!({"id":job["id"],"offset":size-1}))["isError"],
        true
    );
    let first = tool("export_download", json!({"id":job["id"],"length":64}));
    assert_eq!(first["released"], false);
    assert_eq!(
        tool("export_status", json!({"id":job["id"]}))["next_offset"],
        64
    );
    // Simulate a client retrying from the beginning.
    let mut zip = Vec::new();
    loop {
        let part = tool(
            "export_download",
            json!({"id":job["id"],"offset":zip.len(),"length":8192}),
        );
        zip.extend(
            STANDARD
                .decode(part["data_base64"].as_str().unwrap())
                .unwrap(),
        );
        assert_eq!(part["next_offset"], zip.len());
        assert_eq!(part["released"], part["eof"]);
        if part["eof"] == true {
            break;
        }
    }
    assert_eq!(zip.len() as u64, size);
    assert_eq!(
        invoke("export_status", json!({"id":job["id"]}))["isError"],
        true
    );
    assert_eq!(tool("media_list", json!({})), inventory);
    assert_eq!(
        tool("export_discard", json!({"id":job["id"]}))["discarded"],
        false
    );
    assert_eq!(
        invoke("export_download", json!({"id":job["id"]}))["isError"],
        true
    );
    assert!(!projects_dir().join("Exports").exists());
    let restored = tool(
        "project_archive_import",
        json!({"data_url":format!("data:application/zip;base64,{}",STANDARD.encode(zip))}),
    );
    assert_ne!(restored["id"], v_before);
    let after = tool("editor_get", json!({}));
    assert_eq!(after["fonts"], json!(["Sample"]));
    assert_eq!(after["audio_tracks"].as_array().unwrap().len(), 4);
    assert!(tool("template_list", json!({}))["templates"].is_array());
    let starter = tool(
        "scene3d_build",
        json!({"project_id":restored["id"],"preset":"house","name":"Native house test","start_frame":0,"end_frame":12,"validate_only":true}),
    );
    assert_eq!(starter["committed"], false);
    assert!(starter["stats"]["triangles"].as_u64().unwrap() > 40);
    studio_workflow(&mut tool);
    super::rig2d::exercise(&mut tool);
    super::portrait::exercise(&mut tool);
    super::image_studio::exercise(&mut tool);
    super::sprites::exercise(&mut tool);
    super::world_scroll::exercise(&mut tool);
    super::sky::exercise(&mut tool);
    let agent=tool("presence_join",json!({"name":"QA","project_id":restored["id"]}));
    let token=&agent["presence_token"];
    tool("presence_move",json!({"presence_token":token,"project_id":restored["id"],"x":0.42,"y":0.64}));
    let pointers=tool("presence_list",json!({"project_id":restored["id"]}));
    let pointers=pointers["agents"].as_array().unwrap();
    assert_eq!(pointers.iter().filter(|p|p["identity"]=="session"&&p["name"]=="QA").count(),1);
    assert_eq!(pointers.iter().filter(|p|p["identity"]=="session").count(),1);
    // The earlier genuine stateless edits can leave one shared activity
    // cursor until its idle timeout. It is not an extra named session.
    assert!(pointers.iter().filter(|p|p["identity"]=="shared_activity").count()<=1);
    assert!(pointers.iter().all(|p|p["project_id"]==restored["id"]));
    assert_eq!(tool("pet_update",json!({"presence_token":token,"phase":"idea","project_id":restored["id"]}))["phase"],"idea");
    assert_eq!(tool("pet_status",json!({"project_id":restored["id"]}))["phase"],"idea");
    tool("presence_leave",json!({"presence_token":token}));
    let expected: BTreeSet<_> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .filter(|name| {
            !super::custom_fx::handles(name)
                && !super::story_assets::handles(name)
                && !super::exojoint::handles(name)
                && !super::voice::handles(name) // exercised without external credits by voice::tests
                && (!super::templates::handles(name) || *name == "template_list")
        })
        .collect();
    assert_eq!(used, expected);
    eprintln!("{} tools exercised", used.len());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn mcp_catalog_persists_compatible_effects_and_rejects_unavailable_ones() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("mcp-catalog"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    let layer = invoke("layer_add", json!({"kind":"shape","shape":"Rectangle"}));
    let id = &layer["structuredContent"]["layer"]["id"];
    let catalog = invoke("effect_list", json!({"layer_id":id}));
    let entries = catalog["structuredContent"]["effects"].as_array().unwrap();
    assert_eq!(entries.len(), 251);
    let mut ids = BTreeSet::new();
    let mut accepted = vec![];
    for entry in entries {
        let key = &entry["key"];
        let added = invoke("layer_effect_add", json!({"layer_id":id,"effect_type":key}));
        if entry["runtime"]["compatible"] == false {
            assert_eq!(added["isError"], true, "{key}");
            assert!(
                added["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(entry["runtime"]["reason"].as_str().unwrap()),
                "{added}"
            );
            continue;
        }
        accepted.push(entry);
        assert_eq!(
            added["isError"], false,
            "{key} {}",
            added["content"][0]["text"]
        );
        assert!(ids.insert(
            added["structuredContent"]["id"]
                .as_str()
                .unwrap()
                .to_owned()
        ));
    }
    let reopened = crate::state::EditorState::new(load_project(&project_path()).unwrap(), None);
    let effects = &reopened.layers[0].effects;
    assert!(accepted.len() >= 40);
    assert_eq!(effects.len(), accepted.len());
    for (effect, entry) in effects.iter().zip(accepted) {
        assert_eq!(crate::motion_effects::key(effect), entry["key"]);
        assert!(effect.enabled && ids.contains(&effect.id));
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn archive_unreadable_bridge_never_hides_valid_xml() {
    with_temporary_library(|| {
        let saved =
            create_project(&json!({"title":"Recover me","width":1280,"height":720,"fps":30}))
                .unwrap();
        call_tool(
            "layer_add",
            &json!({"kind":"text","text":"Do not lose this"}),
        )
        .unwrap();
        let before = load_project(&project_file_path(&saved.id).unwrap()).unwrap();
        let damaged = b"{incomplete session";
        fs::write(project_path(), damaged).unwrap();
        let list = list_projects().unwrap();
        assert_eq!(list["projects"][0]["id"], saved.id);
        assert!(list["warning"].is_string());
        assert_eq!(fs::read(project_path()).unwrap(), damaged);
        assert_eq!(open_project_from_library(&saved.id).unwrap(), before);
        assert_eq!(active_project().unwrap(), before);
        let backup = fs::read_dir(projects_dir().join("Recovery"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(backup.path()).unwrap(), damaged);
    });
}

#[test]
fn api_library_can_empty_and_restore_the_initial_shared_session() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = env::temp_dir().join(crate::state::unique_id("home-trash"));
    let _env = ProjectEnvironment::set(&root.join("active.json"), Some(&root.join("library")));
    assert_eq!(list_projects().unwrap()["projects"], json!([]));
    call_tool("layer_add", &json!({"kind":"text","text":"First layer"})).unwrap();
    let first = list_projects().unwrap();
    assert_eq!(first["projects"][0]["shared_session"], true);
    let id = first["projects"][0]["id"].clone();
    let change = |op: &str| {
        post(
            "/api/tool",
            json!({"name":"project_manage","arguments":{"action":op,"ids":[id]}}),
        )
    };
    let emptied = change("trash");
    assert_eq!(emptied["projects"], json!([]));
    assert_eq!(emptied["trash"][0]["id"], id);
    assert_eq!(list_projects().unwrap(), emptied);
    let restored = change("restore");
    assert_eq!(restored["projects"].as_array().unwrap().len(), 1);
    assert_eq!(restored["trash"], json!([]));
    let reopened = open_project_from_library(id.as_str().unwrap()).unwrap();
    assert_eq!(reopened.id, id);
    assert_eq!(
        list_projects().unwrap()["projects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn api_delete_all_and_restore_all() {
    with_temporary_library(|| {
        for _ in 0..17 {
            create_project(
                &json!({"title":"Untitled Project","width":1920,"height":1080,"fps":30}),
            )
            .unwrap();
        }
        let list = || response_json(&request("GET", "/api/projects", "", ""));
        let ids = |value: &Value| {
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["id"].as_str().unwrap().to_owned())
                .collect::<BTreeSet<_>>()
        };
        let projects = ids(&list()["projects"]);
        assert_eq!(projects.len(), 17);
        let change = |action: &str| {
            post(
                "/api/tool",
                json!({"name":"project_manage","arguments":{"action":action,"ids":projects}}),
            )
        };
        let removed = change("trash");
        assert_eq!(removed["projects"], json!([]));
        assert_eq!(ids(&list()["trash"]), projects);
        assert_eq!(list()["projects"], json!([]));
        let restored = change("restore");
        assert_eq!(restored["trash"], json!([]));
        assert_eq!(ids(&list()["projects"]), projects);
    });
}

#[test]
fn live_reports_only_send_changes_and_small_cards() {
    with_temporary_library(|| {
        let created = invoke(
            "project_create",
            json!({"title":"Live","width":1920,"height":1080,"fps":30}),
        );
        let id = &created["structuredContent"]["id"];
        let first = post("/api/view", json!({"sync":""}));
        assert_eq!(first["project"]["id"], *id);
        let mut report = json!({"revision":first["revision"],"sync":first["sync"],"document":first["document"],"editor":{"project_id":id}});
        assert!(post("/api/view", report.clone()).is_null());
        let focus = invoke("editor_view", json!({"zoom_pct":140}));
        let view = post("/api/view", report.clone());
        assert_eq!(view["revision"], focus["structuredContent"]["revision"]);
        assert_eq!(view["view"]["zoom_pct"], 140);
        assert!(view.get("project").is_none());
        assert!(post("/api/view", json!({}))["project"].is_object());
        report["revision"] = view["revision"].clone();
        let mut p = active_project().unwrap();
        p.metadata
            .insert("example.large".into(), Value::String("x".repeat(300_000)));
        store_project(&p).unwrap();
        for n in 0..12 {
            let change = invoke(
                "layer_add",
                json!({"kind":"shape","shape":"Rectangle","name":format!("Item {n}")}),
            );
            assert_eq!(change["isError"], false);
        }
        let mut busy = report.clone();
        busy["busy"] = true.into();
        assert!(post("/api/view", busy).is_null());
        let change = post("/api/view", report.clone());
        assert_eq!(change["activity"], "Layer added");
        assert_ne!(change["document"], report["document"]);
        assert_eq!(change["summary"]["cover"].as_array().unwrap().len(), 10);
        assert!(change.to_string().len() < 4096);
        assert!(change.get("project").is_none());
        report["sync"] = change["sync"].clone();
        assert!(post("/api/view", report.clone()).is_null());
        let failure = invoke("layer_delete", json!({"layer_id":"absent"}));
        assert_eq!(failure["isError"], true);
        assert!(post("/api/view", report.clone()).is_null());
        let copy = invoke("project_manage", json!({"action":"duplicate","ids":[id]}));
        assert_eq!(copy["isError"], false);
        invoke("project_set_title", json!({"title":"Live updated"}));
        let after = post("/api/view", report);
        // A missed library mutation invalidates the whole list.
        assert!(after["sync"].is_string() && after.get("summary").is_none());
        assert!(request("POST", "/api/view", &" ".repeat(65537), "").starts_with("HTTP/1.1 413"));
    });
}

#[test]
fn live_waiters_wake_on_change_expire_and_have_a_hard_limit() {
    with_temporary_library(|| {
        let nav = invoke("home_navigate", json!({"page":"home"}));
        let revision = &nav["structuredContent"]["revision"];
        let initial = post("/api/view", json!({"sync":"","revision":revision}));
        let body = json!({"wait":true,"sync":initial["sync"],"revision":revision}).to_string();
        let stream = || {
            Connection {
            input:Cursor::new(format!("POST /api/view HTTP/1.1\r\nHost: localhost:20444\r\nContent-Length: {}\r\n\r\n{body}",body.len()).into_bytes()),
            output: vec![],
        }
        };
        let mut tabs: Vec<_> = (0..17).map(|_| stream()).collect();
        let mut waiters = live::Waiters::default();
        for tab in &mut tabs {
            serve_request(
                tab,
                20444,
                None,
                |s, g| waiters.hold(s, g),
                |_, _| unreachable!(),
            )
            .unwrap();
        }
        waiters.flush();
        invoke("project_set_title", json!({"title":"Wake"}));
        waiters.flush();
        drop(waiters);
        for (i, tab) in tabs.iter().enumerate() {
            let text = std::str::from_utf8(&tab.output).unwrap();
            let reply = response_json(text);
            assert_eq!(
                reply,
                if i < 16 {
                    json!({"wake":true})
                } else {
                    Value::Null
                }
            );
            assert_eq!(text.matches("HTTP/1.1").count(), 1);
        }
        let mut idle = stream();
        let mut waiting = live::Waiters::default();
        waiting.hold(&mut idle, live::generation()).unwrap();
        waiting.flush_at(std::time::Instant::now() + std::time::Duration::from_secs(1));
        drop(waiting);
        assert!(response_json(std::str::from_utf8(&idle.output).unwrap()).is_null());
    });
}

#[test]
fn live_conditional_put_keeps_concurrent_changes() {
    with_temporary_library(|| {
        let initial = request("GET", "/api/project", "", "");
        let tag = initial
            .lines()
            .find_map(|l| l.strip_prefix("ETag: "))
            .unwrap();
        let mut p = response_json(&initial);
        p["title"] = json!("My local draft");
        let ai = invoke("project_set_title", json!({"title":"From AI"}));
        assert_eq!(ai["isError"], false);
        let stale = request(
            "PUT",
            "/api/project",
            &p.to_string(),
            &format!("If-Match: {tag}\r\n"),
        );
        assert!(stale.starts_with("HTTP/1.1 412"));
        assert_eq!(active_project().unwrap().title, "From AI");
        let current = live::document();
        let handles: Vec<_> = (0..2)
            .map(|n| {
                let mut body = p.clone();
                body["title"] = json!(format!("Editor {n}"));
                let header = format!("if-match: \"{current}\"\r\n");
                std::thread::spawn(move || {
                    request("PUT", "/api/project", &body.to_string(), &header)
                })
            })
            .collect();
        let replies: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(
            replies
                .iter()
                .filter(|v| v.starts_with("HTTP/1.1 412"))
                .count(),
            1
        );
        let saved = replies
            .iter()
            .find(|v| v.starts_with("HTTP/1.1 200"))
            .unwrap();
        assert_eq!(response_json(saved)["document"], live::document());
        assert_ne!(live::document(), current);
        assert!(active_project().unwrap().title.starts_with("Editor "));
    });
}

#[test]
fn live_layer_patches_require_an_unbroken_chain_and_stay_bounded() {
    with_temporary_library(|| {
        let project = invoke(
            "project_create",
            json!({"title":"Layers","width":960,"height":540,"fps":30}),
        );
        let id = &project["structuredContent"]["id"];
        let add = || {
            invoke("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["structuredContent"]
                ["layer"]["id"]
                .take()
        };
        let a = add();
        let b = add();
        let first = post("/api/view", json!({"sync":"","separate_project":true}));
        assert_eq!(first["load"], true);
        assert!(first.get("project").is_none());
        let mut report = json!({"revision":first["revision"],"sync":first["sync"],"document":first["document"],"editor":{"project_id":id},"separate_project":true});
        let edit = |layer: &Value, x: f32| {
            let result = invoke(
                "layer_update",
                json!({"layer_id":layer,"properties":{"position":[x,0.5]}}),
            );
            assert_eq!(result["isError"], false);
        };
        edit(&a, 0.3);
        edit(&a, 0.4);
        edit(&a, 0.5);
        let patch = post("/api/view", report.clone());
        assert_eq!(patch["patch"]["base"], report["document"]);
        assert_eq!(patch["patch"]["layer"]["id"], a);
        assert_eq!(patch["patch"]["layer"]["position"][0], 0.5);
        let home = post(
            "/api/view",
            json!({"sync":report["sync"],"revision":report["revision"]}),
        );
        assert!(home.get("patch").is_none() && home["summary"].is_object());
        report["document"] = patch["document"].clone();
        report["sync"] = patch["sync"].clone();
        edit(&a, 0.6);
        edit(&b, 0.7);
        let mixed = post("/api/view", report.clone());
        assert_ne!(mixed["document"], report["document"]);
        assert!(mixed.get("patch").is_none());
        report["document"] = mixed["document"].clone();
        report["sync"] = mixed["sync"].clone();
        let large = invoke(
            "layer_update",
            json!({"layer_id":a,"properties":{"name":"large".repeat(1000)}}),
        );
        assert_eq!(large["isError"], false);
        let oversized = post("/api/view", report.clone());
        assert!(oversized.get("patch").is_none() && oversized.to_string().len() < 4096);
        report["document"] = oversized["document"].clone();
        report["sync"] = oversized["sync"].clone();
        let mut external = active_project().unwrap();
        external.title = "Outside edit".into();
        save_project(&project_path(), &external).unwrap();
        edit(&b, 0.8);
        edit(&b, 0.9);
        assert!(post("/api/view", report).get("patch").is_none());
    });
}

#[test]
fn mcp_project_preview_walkthrough_returns_real_images_without_scrubbing() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let guide = guide(20444);
        let example = guide
            .split_once("### Worked example")
            .unwrap()
            .1
            .split_once("```json")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0;
        let mut ids = BTreeMap::new();
        let mut snapshots = Vec::new();
        for line in example.lines().filter(|line| line.starts_with('{')) {
            let request: Value = serde_json::from_str(line).unwrap();
            let name = request["name"].as_str().unwrap();
            let mut args = request["arguments"].clone();
            if let Some(id) = args["layer_id"].as_str() {
                let id: &Value = ids.get(id).unwrap();
                args["layer_id"] = id.clone();
            }
            let result = invoke(name, args);
            assert_eq!(
                result["isError"], false,
                "{line} {}",
                result["content"][0]["text"]
            );
            let meta = &result["structuredContent"];
            if name == "layer_add" {
                let layer = &meta["layer"];
                ids.insert(
                    layer["name"].as_str().unwrap().to_owned(),
                    layer["id"].clone(),
                );
            } else if name == "project_preview" {
                assert!(meta.get("image").is_none());
                assert!(result["content"][0]["text"].as_str().unwrap().len() < 512);
                let block = &result["content"][1];
                assert_eq!(block["type"], "image");
                assert_eq!(block["mimeType"], "image/png");
                let bytes = STANDARD.decode(block["data"].as_str().unwrap()).unwrap();
                let pixels = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                    .unwrap()
                    .into_rgba8();
                assert_eq!(pixels.dimensions(), (480, 360));
                snapshots.push(pixels);
            }
        }
        assert_eq!(snapshots.len(), 4);
        // Same frame before and after Box Blur, then the overshoot and settled pose.
        assert!(snapshots.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(
            invoke("editor_get", json!({}))["structuredContent"]["project"]["frame"],
            0
        );
        for args in [
            json!({"frame":60}),
            json!({"max_size":961}),
            json!({"project_id":"wrong-project"}),
            json!({"path":"external"}),
        ] {
            assert_eq!(invoke("project_preview", args)["isError"], true);
        }
    });
}

#[test]
fn remote_gateway_requires_key_and_never_routes_storage() {
    let run = |path: &str, headers: &str, stop: bool| {
        let data = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let raw=format!("POST {path} HTTP/1.1\r\nHost: test.trycloudflare.com\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{data}", data.len());
        let mut stream = Connection {
            input: Cursor::new(raw.into_bytes()),
            output: vec![],
        };
        serve_request(
            &mut stream,
            20343,
            Some(("session", &AtomicBool::new(stop))),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        String::from_utf8(stream.output).unwrap()
    };
    for path in [
        "/mcp",
        "/s/sess/mcp",
        "/s/sessionx/mcp",
        "/mcp?key=session",
        "/s/wrong/mcp",
    ] {
        assert!(run(path, "", false).starts_with("HTTP/1.1 401"), "{path}");
    }
    for path in ["/s/session/api/storage", "/s/session/api/exports/files"] {
        assert!(run(path, "", false).starts_with("HTTP/1.1 405"));
    }
    assert!(run("/s/session/mcp", "", true).is_empty());
    assert!(run("/s/session/mcp", "", false).contains(r#""result":{}"#));
}

#[test]
#[cfg(not(target_os = "android"))]
fn remote_review_download_has_looping_pictures_and_audio() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::process::Command;
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    with_temporary_library(|| {
        let call = |name: &str, args: Value| {
            let mut reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20444).unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{name} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"]["structuredContent"].take()
        };
        call(
            "project_create",
            json!({"title":"Check motion","width":96,"height":96,"fps":10}),
        );
        let source = call(
            "media_import",
            json!({"name":"Source","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(include_bytes!("silent.mp4")))}),
        );
        let video = call(
            "media_layer_add",
            json!({"upload_id":source["upload_id"],"frame":0}),
        );
        call("audio_extract", json!({"layer_id":video["layer_id"]}));
        call("layer_delete", json!({"layer_id":video["layer_id"]}));
        call("project_settings", json!({"duration_frames":6}));
        let mut bytes = Vec::new();
        {
            let mut encoder =
                gif::Encoder::new(&mut bytes, 96, 96, &[255, 0, 0, 0, 255, 0]).unwrap();
            for i in [0, 1] {
                encoder
                    .write_frame(&gif::Frame {
                        width: 96,
                        height: 96,
                        delay: 20,
                        buffer: std::borrow::Cow::Owned(vec![i; 96 * 96]),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        let layer = call(
            "media_layer_add",
            json!({"name":"Loop","frame":0,"data_url":format!("data:image/gif;base64,{}",STANDARD.encode(bytes))}),
        );
        let trimmed = call(
            "layer_trim",
            json!({"action":"trim_end","layer_id":layer["layer_id"],"frame":8}),
        );
        assert_eq!(trimmed["end_frame"], 8);
        let job = call("project_export", json!({"format":"mp4","width":64}));
        let start = std::time::Instant::now();
        while call("export_status", json!({"id":job["id"]}))["progress"] != 100 {
            assert!(start.elapsed().as_secs() < 45);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let mut offset = json!(0);
        loop {
            let part = call(
                "export_download",
                json!({"id":job["id"],"offset":offset,"length":1024}),
            );
            file.write_all(
                &STANDARD
                    .decode(part["data_base64"].as_str().unwrap())
                    .unwrap(),
            )
            .unwrap();
            if part["eof"] == true {
                break;
            }
            offset = part["next_offset"].clone();
        }
        call("export_discard", json!({"id":job["id"]}));
        assert!(!projects_dir().join("Exports").exists());
        // Decode every frame and require the audio stream as a second output.
        let decoded = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(file.path())
            .args([
                "-map",
                "0:v:0",
                "-vf",
                "scale=1:1",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
                "-map",
                "0:a:0",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(
            decoded.status.success(),
            "{}",
            String::from_utf8_lossy(&decoded.stderr)
        );
        assert_eq!(decoded.stdout.len(), 8 * 3);
        for (i, color) in decoded.stdout.chunks_exact(3).enumerate() {
            assert!(color[i / 2 % 2] > 200, "frame {i} {color:?}");
        }
    });
}

#[test]
fn remote_project_trash_restore_and_guarded_permanent_delete() {
    with_temporary_library(|| {
        let remote = |name: &str, args: Value| {
            tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20343,
            ).unwrap()
        };
        call_tool(
            "layer_add",
            &json!({"kind":"text","text":"Keep until confirmed"}),
        )
        .unwrap();
        let id = active_project().unwrap().id;
        let purge = json!({"action":"delete_permanently","ids":[id],"confirm_id":id});
        assert!(call_tool("project_manage", &purge).is_err());
        let trash = json!({"action":"trash","ids":[id]});
        let moved = remote("project_manage", trash.clone());
        assert_eq!(moved["result"]["structuredContent"]["trash"][0]["id"], id);
        assert_eq!(
            remote("project_list", json!({}))["result"]["structuredContent"]["trash"][0]["id"],
            id
        );
        assert!(remote("project_manage", purge.clone())
            .get("error")
            .is_some());
        let restore = json!({"action":"restore","ids":[id]});
        let restored = remote("project_manage", restore.clone());
        assert_eq!(
            restored["result"]["structuredContent"]["projects"][0]["id"],
            id
        );
        assert_eq!(remote("project_manage", trash)["result"]["isError"], false);
        fs::write(tunnel::permanent_permission(), []).unwrap();
        for wrong in [
            json!({"action":"delete_permanently","ids":[id]}),
            json!({"action":"delete_permanently","ids":[id],"confirm_id":"wrong"}),
            json!({"action":"delete_permanently","ids":[id,"other"],"confirm_id":id}),
            json!({"action":"delete_permanently","ids":["../bad"],"confirm_id":"../bad"}),
        ] {
            assert_eq!(remote("project_manage", wrong)["result"]["isError"], true);
            assert!(library::trash_path(&id).unwrap().is_file());
        }
        let removed = remote("project_manage", purge);
        assert_eq!(removed["result"]["structuredContent"]["trash"], json!([]));
        assert!(!library::trash_path(&id).unwrap().exists());
        assert_eq!(remote("project_manage", restore)["result"]["isError"], true);
    });
}

#[test]
fn editing_skills_discoverable_from_local_and_private_mcp() {
    let resources = post(
        "/mcp",
        json!({"jsonrpc":"2.0","id":1,"method":"resources/list"}),
    );
    assert_eq!(
        resources["result"]["resources"].as_array().unwrap().len(),
        1 + skills::ALL.len()
    );
    for (offset, skill) in skills::ALL.iter().enumerate() {
        let index = offset + 1;
        let route = skill.route();
        let route = route.as_str();
        let text = skill.body;
        assert_eq!(
            invoke("skill_read", json!({"topic":skill.topic}))["structuredContent"]["markdown"],
            text
        );
        if offset >= 4 {
            assert!(EDITING_SKILL.contains(&format!("`{}`", skill.topic)));
        }
        let uri = &resources["result"]["resources"][index]["uri"];
        assert_eq!(uri, &format!("http://localhost:20444{route}"));
        let read = post(
            "/mcp",
            json!({"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":uri}}),
        );
        assert_eq!(read["result"]["contents"][0]["text"], text);
        assert!(request("GET", route, "", "").ends_with(text));
        for (key, status) in [("session", "200 OK"), ("wrong", "401 Unauthorized")] {
            let raw =
                format!("GET /s/{key}{route} HTTP/1.1\r\nHost: test.trycloudflare.com\r\n\r\n");
            let mut stream = Connection {
                input: Cursor::new(raw.into_bytes()),
                output: vec![],
            };
            serve_request(
                &mut stream,
                20444,
                Some(("session", &AtomicBool::new(false))),
                |_, _| unreachable!(),
                |_, _| unreachable!(),
            )
            .unwrap();
            let body = String::from_utf8(stream.output).unwrap();
            assert!(body.starts_with(&format!("HTTP/1.1 {status}")));
            assert_eq!(body.ends_with(text), key == "session");
        }
    }
}

#[test]
fn gallery_skill_builds_editable_layers_and_renders_visible_effect() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |params: Value| {
            let reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
                20444,
            )
            .unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{params} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"].clone()
        };
        let guide = call(json!({"name":"skill_read","arguments":{"topic":"gallery"}}));
        let mut ids = BTreeMap::<String, String>::new();
        let mut frames = Vec::new();
        for line in guide["structuredContent"]["markdown"]
            .as_str()
            .unwrap()
            .lines()
            .filter(|line| line.starts_with('{'))
        {
            let mut input = line.to_owned();
            for (name, id) in &ids {
                input = input.replace(&format!("${name}"), id);
            }
            let params: Value = serde_json::from_str(&input).unwrap();
            let result = call(params.clone());
            let value = &result["structuredContent"];
            match params["name"].as_str().unwrap() {
                "project_create" => {
                    ids.insert("PROJECT".into(), value["id"].as_str().unwrap().into());
                }
                "layer_add" => {
                    let layer = &value["layer"];
                    assert!(matches!(layer["kind"].as_str(), Some("shape" | "text")));
                    ids.insert(
                        layer["name"].as_str().unwrap().into(),
                        layer["id"].as_str().unwrap().into(),
                    );
                }
                "layer_list" => {
                    let rows = value["layers"].as_array().unwrap();
                    assert_eq!(rows.iter().filter(|r| r["kind"] == "text").count(), 2);
                    assert!(rows
                        .iter()
                        .any(|r| r["children"].as_array().is_some_and(|c| c.len() == 6)));
                }
                "layer_get" => assert_eq!(value["effects"].as_array().unwrap().len(), 1),
                "project_preview" => {
                    let bytes = STANDARD
                        .decode(result["content"][1]["data"].as_str().unwrap())
                        .unwrap();
                    let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
                    assert_eq!(image.dimensions(), (640, 640));
                    if let Some(dir) = std::env::var_os("EXOMOTION_GALLERY_REVIEW") {
                        let file = PathBuf::from(dir).join(format!("gallery-{}.png", frames.len()));
                        fs::write(file, bytes).unwrap();
                    }
                    frames.push(image);
                }
                _ => (),
            }
        }
        let project = active_project().unwrap();
        let zip = crate::archive::zip(&project).unwrap();
        let restored = crate::archive::read(&zip).unwrap();
        assert_eq!(restored.metadata[LAYERS_KEY], project.metadata[LAYERS_KEY]);
        if let Some(dir) = std::env::var_os("EXOMOTION_GALLERY_REVIEW") {
            let dir = PathBuf::from(dir);
            fs::write(dir.join("Last-Light.zip"), zip).unwrap();
            crate::export::native::write_frames(
                restored,
                crate::export::Format::Mp4,
                &dir.join("Last-Light.mp4"),
                |_| Ok(()),
            )
            .unwrap();
        }
        assert_eq!(frames.len(), 4);
        assert!(frames[0] != frames[1], "Blur must affect pixels at frame 6");
        assert!(frames[1] != frames[2], "Sun and title should animate");
        assert!(
            frames[2] == frames[3],
            "Last frame should hold the finished design"
        );
    });
}

#[test]
fn preview_flags_image_only_designs_and_keeps_intentional_assets() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(32, 32, image::Rgba([25, 70, 133, 255]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let asset = format!(
            "data:image/png;base64,{}",
            STANDARD.encode(bytes.into_inner())
        );
        let preview = || call_tool("project_preview", &json!({"max_size":64})).unwrap();
        assert!(preview().get("editing_hint").is_none());
        call_tool("image_add", &json!({"name":"Painting","data_url":asset})).unwrap();
        assert!(preview()["editing_hint"].is_string());
        call_tool("layer_add", &json!({"kind":"text","text":"Exhibition"})).unwrap();
        assert!(preview().get("editing_hint").is_none());
        assert_eq!(
            call_tool("layer_list", &json!({})).unwrap()["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    });
}

#[test]
fn remote_zip_includes_user_imports_made_before_connection() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut state = workspace::editor(active_project().unwrap()).unwrap();
        let mut image = Cursor::new(Vec::new());
        image::RgbaImage::new(32, 24)
            .write_to(&mut image, image::ImageFormat::Png)
            .unwrap();
        let image = image.into_inner();
        let ctx = eframe::egui::Context::default();
        let layer = crate::media::Asset::read("Photo", image.clone())
            .unwrap()
            .insert(&ctx, &mut state)
            .unwrap();
        let video = include_bytes!("silent.mp4");
        crate::media::Asset::read("Take", video.to_vec())
            .unwrap()
            .insert(&ctx, &mut state)
            .unwrap();
        workspace::save(state).unwrap();

        let call = |name: &str, args: Value| {
            let mut reply = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),
                20444).unwrap();
            assert_eq!(
                reply["result"]["isError"], false,
                "{name} {}",
                reply["result"]["content"][0]["text"]
            );
            reply["result"]["structuredContent"].take()
        };
        let info = call("media_list", json!({}));
        assert!(info["clips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["layer_id"] == layer));
        assert_eq!(info["assets"].as_array().unwrap().len(), 2);
        assert!(!info.to_string().contains("data:"));
        let request = json!({"format":"zip","project_id":info["project_id"]});
        for cancel in [true, false] {
            let job = call("project_export", request.clone());
            let key = json!({"id":job["id"]});
            let started = std::time::Instant::now();
            while call("export_status", key.clone())["progress"] != 100 {
                assert!(started.elapsed().as_secs() < 15);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if cancel {
                call("export_download", json!({"id":job["id"],"length":20}));
                assert_eq!(call("export_discard", key.clone())["discarded"], true);
            } else {
                let part = call("export_download", key.clone());
                assert_eq!(part["released"], true);
                let zip = STANDARD
                    .decode(part["data_base64"].as_str().unwrap())
                    .unwrap();
                let copy = crate::archive::read(&zip).unwrap();
                assert_eq!(copy.media, active_project().unwrap().media);
                let mut archive = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
                assert!(archive.by_name("project.xml").is_ok());
                for (prefix, original) in
                    [("images/", image.as_slice()), ("videos/", video.as_slice())]
                {
                    let name = archive
                        .file_names()
                        .find(|n| n.starts_with(prefix))
                        .unwrap()
                        .to_owned();
                    let mut bytes = Vec::new();
                    archive
                        .by_name(&name)
                        .unwrap()
                        .read_to_end(&mut bytes)
                        .unwrap();
                    assert_eq!(bytes, original);
                }
            }
            assert!(call_tool("export_status", &key).is_err());
            assert!(!projects_dir().join("Exports").exists());
        }
    });
}

#[test]
fn remote_cut_skill_renders_native_fx_and_adjacent_shots() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let mut ids = BTreeMap::<String, String>::new();
        let mut reviewed = Vec::new();
        let mut original = None;
        for line in CUTS_SKILL.lines().filter(|l| l.starts_with('{')) {
            let mut text = line.to_owned();
            for (key, id) in &ids {
                text = text.replace(&format!("${key}"), id);
            }
            let params: Value = serde_json::from_str(&text).unwrap();
            let response = tunnel::remote_rpc(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
                20444,
            )
            .unwrap();
            let result = &response["result"];
            assert_eq!(
                result["isError"], false,
                "{line} {}",
                result["content"][0]["text"]
            );
            let v = &result["structuredContent"];
            match params["name"].as_str().unwrap() {
                "project_create" => {
                    ids.insert("PROJECT".into(), v["id"].as_str().unwrap().into());
                }
                "layer_add" => {
                    ids.insert(
                        v["layer"]["name"].as_str().unwrap().into(),
                        v["layer"]["id"].as_str().unwrap().into(),
                    );
                }
                "scene_cut" => assert_eq!(v["effect"]["enabled"], true),
                "timeline_review" => {
                    assert_eq!(v["supported_effects"], 3);
                    assert_eq!(v["markers"], json!([0, 30, 60]));
                    assert_eq!(v["start_frames"], json!([0, 30, 60]));
                    assert_eq!(v["hints"], json!([]));
                    let p = active_project().unwrap();
                    let rows = &p.metadata[LAYERS_KEY];
                    assert_eq!(rows[0]["name"], "LAST");
                    assert_eq!(rows[1]["name"], "02 Pulse");
                    assert_eq!(rows[1]["children"].as_array().unwrap().len(), 2);
                    assert_eq!(rows[2]["name"], "FIRST");
                    let zip = crate::archive::zip(&p).unwrap();
                    let reopened = crate::archive::read(&zip).unwrap();
                    assert_eq!(reopened.metadata[LAYERS_KEY], p.metadata[LAYERS_KEY]);
                    if let Some(dir) = env::var_os("EXOMOTION_CUT_REVIEW") {
                        let dir = PathBuf::from(dir);
                        fs::write(dir.join("Signal.zip"), zip).unwrap();
                        crate::export::native::write_frames(
                            reopened,
                            crate::export::Format::Mp4,
                            &dir.join("Signal.mp4"),
                            |_| Ok(()),
                        )
                        .unwrap();
                    }
                    original = Some(p);
                }
                "project_preview" => {
                    let f = v["frame"].as_u64().unwrap();
                    reviewed.push(f);
                    let n = v["effect_check"]["changed_pixels"].as_u64();
                    if matches!(f, 0 | 59 | 60) {
                        assert!(n.unwrap() > 0, "{v}");
                    }
                    if f == 29 {
                        assert_eq!(n, Some(0));
                    }
                    let png = STANDARD
                        .decode(result["content"][1]["data"].as_str().unwrap())
                        .unwrap();
                    if let Some(dir) = env::var_os("EXOMOTION_CUT_REVIEW") {
                        fs::write(PathBuf::from(dir).join(format!("shot-{f}.png")), png).unwrap();
                        eprintln!("Frame {f} effect delta {n:?}");
                    }
                }
                _ => (),
            }
        }
        assert_eq!(reviewed, [0, 29, 30, 59, 60, 89]);
        let original = original.unwrap();
        assert_eq!(active_project().unwrap(), original);
        let invalid = json!({"project_id":ids["PROJECT"],"layer_ids":[ids["FIRST"]],"start_frame":3,"end_frame":26});
        assert!(call_tool("scene_cut", &invalid)
            .unwrap_err()
            .contains("Existing boxblur"));
        assert_eq!(active_project().unwrap(), original);
        assert!(call_tool(
            "scene_cut",
            &json!({"project_id":"other","layer_ids":[ids["LAST"]],"start_frame":60,"end_frame":80})
        )
        .is_err());
        assert!(call_tool(
            "layer_add",
            &json!({"kind":"text","start_frame":5,"end_frame":5})
        )
        .is_err());
        assert_eq!(active_project().unwrap(), original);
    });
}

#[test]
fn timeline_review_flags_flat_stacks_and_respects_clean_cuts() {
    with_temporary_library(|| {
        let call = |name: &str, args: Value| call_tool(name, &args).unwrap();
        let p = call(
            "project_create",
            json!({"title":"Intervals","fps":30,"width":320,"height":320}),
        );
        call("project_settings", json!({"duration_frames":90}));
        let a = call("layer_add", json!({"kind":"text","text":"A"}))["layer"]["id"].clone();
        let b = call("layer_add", json!({"kind":"text","text":"B"}))["layer"]["id"].clone();
        let editor = call("editor_get", json!({}));
        assert_eq!(
            editor["editing_review"]["hints"].as_array().unwrap().len(),
            2
        );
        let clean = call(
            "scene_cut",
            json!({"project_id":p["id"],"layer_ids":[a],"transition":"clean","start_frame":0,"end_frame":30}),
        );
        assert!(clean["group_id"].is_null() && clean["effect"].is_null());
        call(
            "scene_cut",
            json!({"project_id":p["id"],"layer_ids":[b],"start_frame":40,"end_frame":90,"marker":true}),
        );
        let review = call("timeline_review", json!({}));
        assert_eq!(review["uncovered_ranges"], json!([[30, 40]]));
        assert_eq!(review["supported_effects"], 1);
        assert_eq!(review["markers"], json!([40]));
        assert_eq!(review["hints"].as_array().unwrap().len(), 1);
    });
}

#[test]
fn remote_media_receipts_reopen_and_separate_original_sound() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |name: &str, args: Value| {
            let reply=tunnel::remote_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),20444).unwrap();
            let r = &reply["result"];
            assert_eq!(r["isError"], false, "{name} {}", r["content"][0]["text"]);
            r["structuredContent"].clone()
        };
        assert_eq!(
            call("skill_read", json!({"topic":"media"}))["markdown"],
            MEDIA_SKILL
        );
        let p = call(
            "project_create",
            json!({"title":"Sound check","width":320,"height":180,"fps":30}),
        );
        let root = projects_dir().join("Media");
        let mp4 = env::var_os("EXOMOTION_TEST_MP4")
            .map(|p| fs::read(p).unwrap())
            .unwrap_or_else(|| include_bytes!("silent.mp4").to_vec());
        let mut response = Value::Null;
        for block in mp4.chunks(transfer::CHUNK.min(mp4.len() / 2)) {
            let mut a = if response.is_null() {
                json!({"name":"Reference","mime":"video/mp4","bytes":mp4.len(),"offset":0})
            } else {
                json!({"upload_id":response["upload_id"],"offset":response["next_offset"]})
            };
            a["data_base64"] = json!(STANDARD.encode(block));
            response = call("media_upload", a);
            if response["complete"] != true {
                assert!(!root.exists());
            }
        }
        assert_eq!(response["has_audio"], true);
        assert_eq!(response["inserted"], false);
        assert_eq!(
            fs::read(root.join(response["asset_id"].as_str().unwrap())).unwrap(),
            mp4
        );
        // Reuse only the permanent ID, with no dependence on an upload session.
        let placed = call(
            "audio_track_add",
            json!({"project_id":p["id"],"name":"Sound only","asset_id":response["asset_id"],"frame":3}),
        );
        assert_eq!(placed["frame"], 3);
        assert_eq!(placed["mime"], "audio/mp4");
        let sound = fs::read(root.join(placed["asset_id"].as_str().unwrap())).unwrap();
        assert_eq!(sound, crate::audio::soundtrack(&mp4).unwrap());
        let saved = load_project(&project_file_path(p["id"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(saved.tracks.len(), 1);
        assert_eq!(saved.media.len(), 1);
        assert_eq!(crate::audio::bytes(&saved.media[0].uri).unwrap(), sound);
        let audio = call(
            "media_import",
            json!({"name":"Direct M4A","data_url":format!("data:audio/mp4;base64,{}",STANDARD.encode(&sound))}),
        );
        assert_eq!(audio["asset_id"], placed["asset_id"]);
        let v = call(
            "media_layer_add",
            json!({"upload_id":response["upload_id"],"frame":8}),
        );
        let a = call(
            "audio_extract",
            json!({"project_id":p["id"],"layer_id":v["layer_id"]}),
        );
        assert_eq!(a["asset_id"], placed["asset_id"]);
        assert_eq!(a["frame"], 8);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        let inv = call("media_list", json!({}));
        assert!(inv["assets"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["has_audio"] == true));
        assert!(inv["clips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["layer_id"] == v["layer_id"] && c["muted"] == true));
        assert!(call_tool("media_layer_add", &json!({"asset_id":"../settings.json"})).is_err());
        assert!(call_tool(
            "media_import",
            &json!({"name":"bad","data_url":"data:audio/mpeg;base64,YWJj"})
        )
        .is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    });
}

#[test]
fn media_receipts_distinguish_video_only_and_reject_invalid_data() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        let call = |name: &str, a: Value| call_tool(name, &a).unwrap();
        call(
            "project_create",
            json!({"title":"Check sources","width":320,"height":180,"fps":30}),
        );
        let mut video = include_bytes!("silent.mp4").to_vec();
        let pos = video.windows(4).position(|x| x == b"soun").unwrap();
        video[pos..pos + 4].copy_from_slice(b"meta");
        let v = call(
            "media_import",
            json!({"name":"Video only","data_url":format!("data:video/mp4;base64,{}",STANDARD.encode(video))}),
        );
        assert_eq!(v["has_audio"], false);
        let before = active_project().unwrap();
        assert!(
            call_tool("audio_clip_add", &json!({"upload_id":v["upload_id"]}))
                .unwrap_err()
                .contains("No audio stream")
        );
        assert_eq!(active_project().unwrap(), before);
        let mut b = Cursor::new(Vec::new());
        image::RgbaImage::new(2, 2)
            .write_to(&mut b, image::ImageFormat::Png)
            .unwrap();
        let uri = format!("data:image/png;base64,{}", STANDARD.encode(b.get_ref()));
        let pic = call("media_import", json!({"name":"../unsafe","data_url":uri}));
        assert_eq!(
            &fs::read(
                projects_dir()
                    .join("Media")
                    .join(pic["asset_id"].as_str().unwrap())
            )
            .unwrap(),
            b.get_ref()
        );
        assert_eq!(
            call("image_add", json!({"name":"Direct","data_url":uri}))["asset_id"],
            pic["asset_id"]
        );
        assert_eq!(
            call(
                "media_layer_add",
                json!({"asset_id":pic["asset_id"],"frame":0})
            )["asset_id"],
            pic["asset_id"]
        );
    });
}

#[test]
fn remote_exposure_is_typed_persistent_and_visible() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let _env = ProjectEnvironment::set(
        &dir.path().join("active.json"),
        Some(&dir.path().join("library")),
    );
    let request = |name: &str, args: Value| {
        let mut response = invoke(name, args);
        assert_eq!(
            response["isError"], false,
            "{} {}",
            name, response["content"][0]["text"]
        );
        response["structuredContent"].take()
    };
    let data = STANDARD.encode(include_bytes!("../../../assets/effect-chart.png"));
    let layer = request(
        "image_add",
        json!({"name":"chart.png","data_url":format!("data:image/png;base64,{data}")}),
    )["layer_id"]
        .clone();
    let key = "com.alightcreative.effects.exposure";
    let meta = request("effect_get", json!({"layer_id":layer,"effect_type":key}));
    assert_eq!(meta["runtime"]["compatible"], true);
    assert_eq!(meta["runtime"]["id"], key);
    let preview = || {
        let r = invoke("project_preview", json!({"frame":0,"max_size":128}));
        assert_eq!(r["isError"], false);
        let png = STANDARD
            .decode(r["content"][1]["data"].as_str().unwrap())
            .unwrap();
        let im = image::load_from_memory(&png).unwrap().to_rgba8();
        im[(im.width() / 2, im.height() / 2)]
    };
    let before = preview();
    assert!(before[0].abs_diff(64) <= 1);
    let effect = request(
        "layer_effect_add",
        json!({"layer_id":layer,"effect_type":key,"preset":"01"}),
    );
    let id = &effect["id"];
    assert!(preview()[0].abs_diff(128) <= 1);
    assert_eq!(
        invoke(
            "layer_effect_update",
            json!({"layer_id":layer,"effect_id":id,"parameters":{"gamma":0}})
        )["isError"],
        true
    );
    assert!(preview()[0].abs_diff(128) <= 1);
    request(
        "layer_effect_update",
        json!({"layer_id":layer,"effect_id":id,"parameters":{"exposure":0,"gamma":2}}),
    );
    assert!(preview()[1].abs_diff(160) <= 1);
    let copy = request(
        "layer_effect_update",
        json!({"layer_id":layer,"effect_id":id,"duplicate":true,"index":0,"enabled":false}),
    );
    assert_ne!(copy["id"], *id);
    let p = load_project(&project_path()).unwrap();
    let zip = crate::archive::zip(&p).unwrap();
    let s = crate::state::EditorState::new(crate::archive::read(&zip).unwrap(), None);
    assert_eq!(s.layers[0].effects[0].id, copy["id"]);
    assert_eq!(s.layers[0].effects[1].parameters["gamma"], 2);
    for effect_id in [id, &copy["id"]] {
        request(
            "layer_effect_remove",
            json!({"layer_id":layer,"effect_id":effect_id}),
        );
    }
    assert_eq!(preview(), before);
}

#[test]
fn task_skills_execute_against_isolated_mcp_projects() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    with_temporary_library(|| {
        for skill in &skills::ALL[4..] {
            let call = |name: &str, args: Value| {
                let reply=tunnel::remote_rpc(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}}),20444).unwrap();
                assert_eq!(
                    reply["result"]["isError"], false,
                    "{} {name}: {} {}",
                    skill.topic, reply["result"]["content"][0]["text"], reply["error"]
                );
                reply["result"]["structuredContent"].clone()
            };
            // Catalog/continuity guides are user-selection workflows, not one
            // sequential tutorial. Their examples name external repository
            // entries or existing private assets and must never fetch network
            // packages during offline regression tests. Validate every exact
            // documented tool schema; exercise safe discovery here. Dedicated
            // template and story tests cover the actual install/open/restore
            // and immutable series workflows with isolated real fixtures.
            if matches!(
                skill.topic,
                "templates"
                    | "story_assets"
                    | "rig2d"
                    | "exojoint"
                    | "elevenlabs"
                    | "animation_director"
                    | "advanced_shaders"
            ) {
                let catalog = tool_catalog();
                for line in skill.body.lines().filter(|line| line.starts_with('{')) {
                    let example: Value = serde_json::from_str(line).unwrap();
                    let name = example["name"].as_str().unwrap();
                    let schema = &catalog
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|t| t["name"] == name)
                        .unwrap_or_else(|| panic!("{} documents unknown tool {name}", skill.topic))
                        ["inputSchema"];
                    catalog::validate(schema, &example["arguments"], name).unwrap();
                }
                if skill.topic == "templates" {
                    assert_eq!(call("template_list", json!({}))["templates"], json!([]));
                } else if skill.topic == "story_assets" {
                    assert_eq!(call("story_asset_list", json!({}))["assets"], json!([]));
                    assert_eq!(call("story_series_list", json!({}))["series"], json!([]));
                } else if skill.topic == "exojoint" {
                    assert!(call("exojoint_schema_get", json!({}))["schema"].is_object());
                    assert_eq!(call("exojoint_list", json!({}))["packages"], json!([]));
                }
                continue;
            }
            let mut ids = BTreeMap::new();
            let project = call(
                "project_create",
                json!({"title":skill.title,"width":192,"height":108,"fps":30}),
            );
            ids.insert("$PROJECT", project["id"].clone());
            let b = call(
                "layer_add",
                json!({"kind":"shape","name":"Accent","color":[235,140,23,255]}),
            );
            ids.insert("$B", b["layer"]["id"].clone());
            let a = match skill.topic {
                "portrait" | "sky" | "image_studio" | "sprites" | "world_scroll" => {
                    // Independent synthetic RGBA fixture; no private media or network access.
                    let image = image::RgbaImage::from_fn(96, 96, |x, y| {
                        if (28..68).contains(&x) && (18..86).contains(&y) {
                            image::Rgba([190, 115, 75, 255])
                        } else if y < 56 {
                            image::Rgba([92, 172, 227, 255])
                        } else {
                            image::Rgba([68, 115, 56, 255])
                        }
                    });
                    let mut png = std::io::Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(image).write_to(&mut png, image::ImageFormat::Png).unwrap();
                    call("image_add", json!({"name":"Synthetic guide fixture","data_url":format!("data:image/png;base64,{}",STANDARD.encode(png.into_inner()))}))["layer_id"].clone()
                }
                "audio" | "video" => {
                    let data = STANDARD.encode(include_bytes!("silent.mp4"));
                    let clip = call(
                        "video_add",
                        json!({"name":"Fixture","data_url":format!("data:video/mp4;base64,{data}")}),
                    );
                    if skill.topic == "audio" {
                        call("audio_extract", json!({"layer_id":clip["layer_id"]}))["layer_id"]
                            .clone()
                    } else {
                        clip["layer_id"].clone()
                    }
                }
                "null" | "rotation_3d" => {
                    call("layer_add", json!({"kind":"text","text":"ORBIT"}))["layer"]["id"].clone()
                }
                _ => call("layer_add", json!({"kind":"shape","shape":"Rectangle"}))["layer"]["id"]
                    .clone(),
            };
            ids.insert("$A", a);
            let mut lines = 0;
            let mut previews = Vec::new();
            for line in skill.body.lines().filter(|line| line.starts_with('{')) {
                lines += 1;
                let mut input = line.to_owned();
                for (alias, value) in &ids {
                    input = input.replace(&format!(r#""{alias}""#), &value.to_string());
                }
                assert!(!input.contains('$'), "{input}");
                let req: Value = serde_json::from_str(&input).unwrap();
                let name = req["name"].as_str().unwrap();
                let mut args = req["arguments"].clone();
                // The independent IK example requires an imported articulated rig, not
                // the cube created by the sequential tutorial. Its schema is checked here;
                // spatial::studio::rig tests execute the actual solver and keyed mesh.
                let independent_ik_example = skill.topic == "scene3d"
                    && name == "scene3d_edit"
                    && args["actions"][0]["op"] == "planar_ik";
                if name == "project_export" || independent_ik_example {
                    // The separate export tests run the encoder, including MP4 audio.
                    let catalog = tool_catalog();
                    let schema = &catalog
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|t| t["name"] == name)
                        .unwrap()["inputSchema"];
                    catalog::validate(schema, &args, name).unwrap();
                    continue;
                }
                let result = call(name, args.take());
                match name {
                    "portrait_create" => {
                        ids.insert("$RIG", result["layer_id"].clone());
                    }
                    "image_remove_background" => {
                        ids.insert("$CUTOUT", result["layer_id"].clone());
                    }
                    "scene3d_create" => {
                        ids.insert("$SCENE", result["layer_id"].clone());
                        ids.insert("$REV", result["revision"].clone());
                    }
                    "scene3d_edit" if result["committed"] == true => {
                        ids.insert("$REV", result["revision"].clone());
                    }
                    "layer_add" => {
                        ids.insert(
                            if skill.topic == "null" { "$N" } else { "$NEW" },
                            result["layer"]["id"].clone(),
                        );
                    }
                    "layer_effect_add" => {
                        ids.insert("$FX", result["id"].clone());
                    }
                    "layer_group" => {
                        ids.insert("$GROUP", result["id"].clone());
                    }
                    "project_preview" => {
                        if skill.topic == "effects" {
                            let delta = result["effect_check"]["changed_pixels"].as_u64().unwrap();
                            assert_eq!(delta > 0, result["frame"] != 12);
                        }
                        if skill.topic == "null" {
                            previews.push(call(
                                "frame_preview",
                                json!({"frame":result["frame"],"max_size":192}),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            assert!(lines >= 2, "{}", skill.topic);
            if skill.topic == "null" {
                let rows = call("layer_list", json!({}));
                assert_eq!(
                    rows["layers"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|l| l["parent_id"] == ids["$N"])
                        .count(),
                    2
                );
                assert_ne!(previews[0]["data_url"], previews[2]["data_url"]);
            }
        }
    });
}

fn stage_triangle(tool: &mut impl FnMut(&'static str, Value) -> Value) -> Value {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let bytes = crate::spatial::import::fixtures::glb(true);
    let init = tool(
        "media_upload",
        json!({"name":"triangle.glb","mime":"model/gltf-binary","bytes":bytes.len(),"offset":0,"data_base64":STANDARD.encode(&bytes[..40])}),
    );
    let id = init["upload_id"].clone();
    assert_eq!(
        tool("model_upload_status", json!({"upload_id":id}))["received"],
        40
    );
    assert_eq!(
        tool(
            "media_upload",
            json!({"upload_id":id,"offset":40,"data_base64":STANDARD.encode(&bytes[40..])})
        )["complete"],
        true
    );
    id
}
fn studio_workflow(tool: &mut impl FnMut(&'static str, Value) -> Value) {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let project = &tool(
        "project_create",
        json!({"title":"Studio","width":96,"height":96,"fps":24}),
    )["id"];
    let shader_capabilities = tool("scene_shader_capabilities", json!({}));
    assert_eq!(shader_capabilities["finish"]["wgsl"], true);
    assert!(shader_capabilities["gpu"]["available"].is_boolean());
    let shader_presets = tool("scene_shader_presets", json!({}));
    assert_eq!(shader_presets, crate::spatial::shader_presets());
    assert!(!shader_presets["materials"].as_array().unwrap().is_empty());
    assert!(!shader_presets["looks"].as_array().unwrap().is_empty());
    let capabilities = tool("import_capabilities_get", json!({}));
    assert_eq!(
        capabilities["source_bytes"],
        crate::spatial::import::STANDARD_BYTES
    );
    assert_eq!(
        capabilities["triangles_per_standard_model"],
        crate::spatial::import::STANDARD_TRIANGLES
    );
    assert_eq!(
        capabilities["roblox_companion_triangles"],
        crate::spatial::MAX_TRIANGLES
    );
    assert_eq!(capabilities["gltf_sparse_accessors"], true);
    assert_eq!(capabilities["gltf_static_named_root_batching"], true);
    assert_eq!(capabilities["gltf_shared_scene_metric_anchor"], true);
    let upload = stage_triangle(tool);
    assert_eq!(
        tool("model_preflight", json!({"upload_ids":[upload]}))["stats"]["triangles"],
        1
    );
    let scene = tool(
        "model_import",
        json!({"project_id":project,"upload_ids":[upload]}),
    );
    let layer = &scene["layer_id"];
    let pending = tool(
        "model_preflight",
        json!({"upload_ids":[upload],"background":true}),
    );
    let started = std::time::Instant::now();
    loop {
        let status = tool("model_import_status", json!({"job_id":pending["job_id"]}));
        if status["done"] == true {
            assert_eq!(status["phase"], "finished", "{status}");
            assert_eq!(status["result"]["stats"]["triangles"], 1);
            break;
        }
        assert!(started.elapsed().as_secs() < 15);
        std::thread::sleep(std::time::Duration::from_millis(15));
    }

    let shot = tool(
        "project_contact_sheet",
        json!({"project_id":project,"frames":[0,1]}),
    );
    assert_eq!(shot["columns"], 2);
    let file = tool(
        "model_export_exomodel",
        json!({"project_id":project,"layer_id":layer}),
    );
    let bytes = tool("export_download", json!({"id":file["id"],"offset":0}));
    assert_eq!(bytes["released"], true);
    let model = tool(
        "media_upload",
        json!({"name":"back.exomodel","mime":"application/octet-stream","bytes":file["bytes"],"offset":0,"data_base64":bytes["data_base64"]}),
    );
    assert_eq!(
        tool(
            "model_preflight",
            json!({"upload_ids":[model["upload_id"]]})
        )["stats"]["triangles"],
        1
    );
    tool(
        "model_upload_status",
        json!({"upload_id":model["upload_id"],"cancel":true}),
    );
    let draft = tool(
        "scene3d_edit",
        json!({"project_id":project,"layer_id":layer,"validate_only":true,"actions":[
            {"op":"mesh","name":"Fin","vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]],"rgb":[10,20,30]},
            {"op":"aspect","size":[320,180]},
            {"op":"text","text":"AB","font":"Mono","depth":0.1},
            {"op":"split_letters","part":2},
            {"op":"group","parts":[0,1]},
            {"op":"ungroup","part":0}
        ]}),
    );
    assert_eq!(draft["stats"]["objects"], 4);
    assert_eq!(draft["committed"], false);
    assert_eq!(
        tool(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer,"part":0})
        )["parts"][0]["first_face_rgb"],
        json!([255, 0, 0])
    );
    assert_eq!(
        tool(
            "model_upload_status",
            json!({"upload_id":upload,"cancel":true})
        )["cancelled"],
        true
    );
    assert_eq!(
        invoke(
            "model_import",
            json!({"project_id":project,"upload_ids":[upload]})
        )["isError"],
        true
    );
    let changed = tool(
        "scene3d_edit",
        json!({"project_id":project,"layer_id":layer,"actions":[{"op":"rename","part":0,"name":"Signal"},{"op":"marker","frame":2,"enabled":true}]}),
    );
    assert_eq!(changed["parts"][0]["name"], "Signal");
    let undo = tool(
        "scene3d_history",
        json!({"project_id":project,"action":"undo","revision":changed["revision"]}),
    );
    assert_ne!(
        tool(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer})
        )["parts"][0]["name"],
        "Signal"
    );
    tool(
        "scene3d_history",
        json!({"project_id":project,"action":"redo","revision":undo["revision"]}),
    );
    assert_eq!(
        invoke(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"actions":[{"op":"rename","part":0,"name":"Bad"},{"op":"delete","part":99}]})
        )["isError"],
        true
    );
    assert_eq!(
        tool(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer})
        )["parts"][0]["name"],
        "Signal"
    );
    let mut png = Vec::new();
    image::DynamicImage::new_rgba8(2, 2)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let media = tool(
        "media_import",
        json!({"name":"banner.png","data_url":format!("data:image/png;base64,{}",STANDARD.encode(png))}),
    );
    assert_eq!(
        tool(
            "media3d_import",
            json!({"project_id":project,"layer_id":layer,"upload_id":media["upload_id"]})
        )["stats"]["media"],
        1
    );
    tool(
        "scene3d_create",
        json!({"project_id":project,"seed":"character","actions":[{"op":"transform","part":1,"rotation":[0,15,0],"frame":2}]}),
    );
    assert_eq!(
        tool("scene3d_list", json!({"project_id":project}))["scenes"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let replacement = tool(
        "media3d_import",
        json!({"project_id":project,"layer_id":layer,"upload_id":media["upload_id"],"replace_part":1,"frame":3}),
    );
    assert_eq!(replacement["stats"]["media"], 1);
    assert_eq!(replacement["parts"][1]["media"]["start"], 0.125);
    let check = tool(
        "scene3d_edit",
        json!({"project_id":project,"layer_id":layer,"validate_only":true,"actions":[
            {"op":"cube"},{"op":"transform","part":0,"position":[-0.25,0,0]},
            {"op":"transform","part":2,"position":[0.5,0,0]},
            {"op":"arrange","parts":[0,1,2],"axis":"x","mode":"distribute"},
            {"op":"copy_pose","from":0,"to":2,"source_frame":0,"frame":1,"mirror_x":true}
        ]}),
    );
    assert_eq!(check["parts"][1]["position"][0], 0.125);
    assert_eq!(check["parts"][2]["position"][0], 0.25);
    let stale = invoke(
        "scene3d_edit",
        json!({"project_id":project,"revision":"stale","layer_id":layer,"actions":[{"op":"cube"}]}),
    );
    assert_eq!(
        stale["structuredContent"]["error"]["code"],
        "stale_revision"
    );
    let bad = invoke(
        "scene3d_edit",
        json!({"project_id":project,"layer_id":layer,"actions":[{"op":"parent","part":0,"parent":1},{"op":"parent","part":1,"parent":0}]}),
    );
    assert_eq!(bad["isError"], true);
    let new_scene = tool(
        "scene3d_create",
        json!({"project_id":project,"seed":"actions","actions":[
            {"op":"text","text":"XY","depth":0.1,"font":"Mono"},
            {"op":"transform","part":0,"frame":0,"position":[0,0,0]},
            {"op":"key","part":0,"frame":0,"action":{"duplicate":7}},
            {"op":"key","part":0,"frame":7,"action":{"move":9}},
            {"op":"key","part":0,"frame":0,"action":{"curve":"Hold"}}
        ]}),
    );
    assert_eq!(new_scene["stats"]["objects"], 1);
    let save = json!({"project_id":project,"layer_id":new_scene["layer_id"],"model":"Title"});
    assert_eq!(tool("model_library_save", save.clone())["saved"], true);
    assert_eq!(invoke("model_library_save", save)["isError"], true);
    assert_eq!(
        tool("model_library_list", json!({}))["saved"],
        json!(["Title"])
    );
    let copy = tool(
        "model_library_open",
        json!({"project_id":project,"model":"Title"}),
    );
    let part = tool(
        "scene3d_get",
        json!({"project_id":project,"layer_id":copy["layer_id"],"part":0}),
    );
    assert_eq!(part["parts"][0]["font"], "Mono");
    assert_eq!(part["parts"][0]["keys"][0]["curve"], "Hold");
    assert_eq!(part["parts"][0]["keys"][1]["frame"], 9);
    let cube = tool("layer_add", json!({"project_id":project,"kind":"scene3d"}));
    assert_eq!(cube["stats"]["triangles"], 12);
    let edit = tool(
        "editor_view",
        json!({"layer_id":cube["layer_id"],"open_studio":true}),
    );
    assert_eq!(edit["view"]["open_studio"], true);
}

#[test]
#[cfg(not(target_os = "android"))]
fn mcp_glb_camera_reopen_export() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::{
        process::Command,
        time::{Duration, Instant},
    };
    with_temporary_library(|| {
        let mut call = |name: &'static str, args: Value| {
            let mut out = invoke(name, args);
            assert_eq!(
                out["isError"], false,
                "{name} {}",
                out["content"][0]["text"]
            );
            out["structuredContent"].take()
        };
        let id = call(
            "project_create",
            json!({"title":"Motion","width":160,"height":160,"fps":12}),
        )["id"]
            .clone();
        call("project_settings", json!({"duration_frames":8}));
        let upload = stage_triangle(&mut call);
        let start = Instant::now();
        let scene = call(
            "model_import",
            json!({"project_id":id,"upload_ids":[upload]}),
        );
        eprintln!("GLB commit through MCP {:?}", start.elapsed());
        let l = &scene["layer_id"];
        let q = json!({"project_id":id,"layer_id":l,"part":0,"frame":7});
        call(
            "scene3d_edit",
            json!({"project_id":id,"layer_id":l,"revision":scene["revision"],"actions":[
           {"op":"transform","part":0,"frame":0,"position":[-0.2,0,0],"curve":{"Cubic":[0.4,0,0.6,1]}},
           {"op":"transform","part":0,"frame":7,"position":[0.2,0,0]},
           {"op":"camera","frame":0,"rotation":[0,0,0]},
           {"op":"camera","frame":7,"rotation":[0,35,0]}]}),
        );
        let data = call("scene3d_get", q.clone());
        assert_eq!(data["camera"]["keys"][1]["frame"], 7);
        assert_eq!(data["parts"][0]["keys"][1]["frame"], 7);
        assert_eq!(data["stats"]["triangles"], 1);
        let capture = |frame| {
            let r = invoke(
                "project_preview",
                json!({"project_id":id,"frame":frame,"max_size":160}),
            );
            assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
            STANDARD
                .decode(r["content"][1]["data"].as_str().unwrap())
                .unwrap()
        };
        let sheet = invoke(
            "project_contact_sheet",
            json!({"project_id":id,"frames":[0,3,7],"tile_size":160}),
        );
        let png = STANDARD
            .decode(sheet["content"][1]["data"].as_str().unwrap())
            .unwrap();
        let tiles = image::load_from_memory(&png).unwrap();
        let a = capture(0);
        let b = capture(7);
        let red_center = |bytes: &[u8]| {
            let mut sum = 0;
            let mut count = 0;
            for (i, p) in bytes.as_chunks::<3>().0.iter().enumerate() {
                if p[0] > 60 && p[1] < 30 && p[2] < 30 {
                    sum += i % 160;
                    count += 1;
                }
            }
            assert!(count > 100, "no red triangle, got {count} pixels");
            sum as f32 / count as f32
        };
        let center =
            |png: &[u8]| red_center(&image::load_from_memory(png).unwrap().to_rgb8().into_raw());
        for (i, frame) in [(0, &a), (2, &b)] {
            assert_eq!(
                tiles.crop_imm(i * 160, 0, 160, 160).to_rgba8(),
                image::load_from_memory(frame).unwrap().to_rgba8()
            );
        }
        let (x, y) = (center(&a), center(&b));
        assert!((x - y).abs() > 2., "{x} {y}");
        call(
            "project_create",
            json!({"title":"Other","width":160,"height":160,"fps":12}),
        );
        call("project_open", json!({"id":id}));
        let saved = call("scene3d_get", q);
        assert_eq!(saved["parts"], data["parts"]);
        assert_eq!(saved["camera"], data["camera"]);
        assert_eq!(capture(7), b);
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            eprintln!("FFmpeg unavailable, skipped MP4");
            return;
        }
        let job = call(
            "project_export",
            json!({"project_id":id,"format":"mp4","width":160}),
        );
        while call("export_status", json!({"id":job["id"]}))["progress"] != 100 {
            assert!(start.elapsed().as_secs() < 60);
            std::thread::sleep(Duration::from_millis(40));
        }
        let mut bytes = Vec::new();
        loop {
            let block = call(
                "export_download",
                json!({"id":job["id"],"offset":bytes.len(),"length":8192}),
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
        let mut temp = tempfile::NamedTempFile::new().unwrap();
        temp.write_all(&bytes).unwrap();
        let result = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(temp.path())
            .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let size = 160 * 160 * 3;
        assert_eq!(result.stdout.len(), size * 8);
        assert!((red_center(&result.stdout[..size]) - x).abs() < 2.);
        assert!((red_center(&result.stdout[7 * size..]) - y).abs() < 2.);
        if let Some(dir) = env::var_os("EXOMOTION_3D_REVIEW") {
            let path = std::path::PathBuf::from(dir);
            fs::write(path.join("sheet.png"), png).unwrap();
            for (file, content) in [("start.png", a), ("end.png", b), ("motion.mp4", bytes)] {
                fs::write(path.join(file), content).unwrap();
            }
        }
        if let Ok(status) = fs::read_to_string("/proc/self/status") {
            eprintln!(
                "Workflow {:?} {:?}",
                start.elapsed(),
                status.lines().find(|s| s.starts_with("VmHWM:"))
            );
        }
    });
}

#[test]
#[ignore = "requires a real wgpu adapter"]
fn custom_sdk_mcp_workflow() {
    let _lock = ENV_LOCK.lock().unwrap();
    let root = tempfile::tempdir().unwrap();
    let _env = ProjectEnvironment::set(
        &root.path().join("active.json"),
        Some(&root.path().join("library")),
    );
    let old = env::var_os("EXOMOTION_EFFECTS_DIR");
    env::set_var("EXOMOTION_EFFECTS_DIR", root.path().join("effects"));
    struct Reset(Option<std::ffi::OsString>);
    impl Drop for Reset {
        fn drop(&mut self) {
            if let Some(s) = self.0.take() {
                env::set_var("EXOMOTION_EFFECTS_DIR", s)
            } else {
                env::remove_var("EXOMOTION_EFFECTS_DIR");
            }
            crate::custom_effects::invalidate();
        }
    }
    let _reset = Reset(old);
    let mut used = BTreeSet::new();
    let mut call = |name: &'static str, args: Value| {
        let r = invoke(name, args);
        assert_eq!(r["isError"], false, "{name} {}", r["content"][0]["text"]);
        used.insert(name);
        r
    };
    for n in [
        "effect_sdk_get",
        "effect_schema_get",
        "effect_shader_api_get",
        "effect_capabilities_get",
        "effect_categories_list",
        "effect_templates_list",
        "effect_custom_list",
        "effect_drive_status",
    ] {
        call(n, json!({}));
    }
    let template = super::custom_fx::example("effect_create");
    for n in [
        "effect_validate",
        "effect_compile",
        "effect_preview",
        "effect_benchmark",
        "effect_create",
    ] {
        call(n, template.clone());
    }
    let effect_id = template["manifest"]["id"].as_str().unwrap();
    assert!(root.path().join("effects/rgb_split/effect.json").is_file());
    call("effect_files_list", json!({"id":effect_id}));
    call(
        "effect_read_file",
        json!({"id":effect_id,"file":"shader.wgsl"}),
    );
    call("effect_reload", json!({}));
    for n in [
        "effect_parameters_get",
        "effect_presets_get",
        "effect_register",
    ] {
        call(n, json!({"id":effect_id}));
    }
    call("effect_diagnostics_get", json!({}));
    call(
        "effect_duplicate",
        json!({"id":effect_id,"new_id":"local.sdk.duplicate","folder_name":"duplicate","name":"Duplicate RGB"}),
    );
    call(
        "effect_fork",
        json!({"id":effect_id,"new_id":"local.sdk.fork","folder_name":"fork","name":"Fork RGB","author":"QA"}),
    );
    let archive =
        call("effect_export", json!({"id":effect_id}))["structuredContent"]["base64"].clone();
    assert!(archive.as_str().unwrap().len() > 500);
    let mut update = template.clone();
    update["manifest"]["versionCode"] = json!(2);
    update["manifest"]["version"] = json!("1.0.1");
    call("effect_update", update);
    // Reimport a separate package only after source has been explicitly removed
    // by the test owner (MCP does not expose destructive folder deletion).
    fs::remove_dir_all(root.path().join("effects/rgb_split")).unwrap();
    call("effect_import", json!({"base64":archive}));
    let project = call(
        "project_create",
        json!({"title":"SDK QA","width":320,"height":200,"fps":30}),
    )["structuredContent"]["id"]
        .clone();
    let layer = call(
        "layer_add",
        json!({"kind":"shape","shape":"Rectangle","name":"SDK rectangle"}),
    )["structuredContent"]["layer"]["id"]
        .clone();
    let instance = call(
        "effect_apply",
        json!({"id":effect_id,"project_id":project,"layer_id":layer}),
    )["structuredContent"]["effect_id"]
        .clone();
    call(
        "effect_parameter_set",
        json!({"project_id":project,"layer_id":layer,"effect_id":instance,"values":{"strength":0.8}}),
    );
    call(
        "effect_keyframe_set",
        json!({"project_id":project,"layer_id":layer,"effect_id":instance,"parameter":"strength","keyframes":[{"frame":0,"value":0.0},{"frame":20,"value":0.9}]}),
    );
    let result = call(
        "project_preview",
        json!({"project_id":project,"frame":20,"compare_layer_id":layer,"max_size":320}),
    );
    eprintln!(
        "Native SDK project comparison {}",
        result["structuredContent"]
    );
    assert!(
        result["structuredContent"]["effect_check"]["changed_pixels"]
            .as_u64()
            .unwrap_or(0)
            > 0,
        "no native pixel effect"
    );
    assert!(result["content"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["type"] == "image"));
    let second = call(
        "effect_preview_frame",
        json!({"project_id":project,"layer_id":layer,"frame":20,"max_size":320}),
    );
    assert_eq!(
        result["structuredContent"]["effect_check"],
        second["structuredContent"]["effect_check"]
    );
    let project_result = call("project_get", json!({}))["structuredContent"].clone();
    assert!(project_result
        .to_string()
        .contains("custom:org.exocore.sdk.rgb_split"));
    let expected = super::custom_fx::tools()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect::<BTreeSet<_>>();
    assert!(expected.iter().all(|n| used.contains(n.as_str())));
    assert!(invoke("effect_create", template)["isError"] == true);
}

#[test]
#[ignore = "requires wgpu and ffmpeg"]
fn custom_sdk_text_glow_export_parity() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let _lock = ENV_LOCK.lock().unwrap();
    let root = tempfile::tempdir().unwrap();
    let _env = ProjectEnvironment::set(
        &root.path().join("active.json"),
        Some(&root.path().join("library")),
    );
    let old = env::var_os("EXOMOTION_EFFECTS_DIR");
    struct Reset(Option<std::ffi::OsString>);
    impl Drop for Reset {
        fn drop(&mut self) {
            if let Some(s) = self.0.take() {
                env::set_var("EXOMOTION_EFFECTS_DIR", s)
            } else {
                env::remove_var("EXOMOTION_EFFECTS_DIR");
            }
            crate::custom_effects::invalidate();
        }
    }
    let _reset = Reset(old);
    env::set_var("EXOMOTION_EFFECTS_DIR", root.path().join("creator/effects"));
    let call = |name: &str, args: Value| {
        let r = invoke(name, args);
        assert_eq!(r["isError"], false, "{name} {}", r["content"][0]["text"]);
        r
    };
    let manifest: Value = serde_json::from_str(include_str!(
        "../../../../ExoMotion/effects/text_glow/effect.json"
    ))
    .unwrap();
    let id = manifest["id"].as_str().unwrap().to_owned();
    call(
        "effect_create",
        json!({"manifest":manifest,"shaders":{"shader.wgsl":include_str!("../../../../ExoMotion/effects/text_glow/shader.wgsl")}}),
    );
    let archive = call("effect_export", json!({"id":id}))["structuredContent"]["base64"].clone();
    // A completely separate recipient directory has no effect until imported.
    env::set_var(
        "EXOMOTION_EFFECTS_DIR",
        root.path().join("recipient/effects"),
    );
    crate::custom_effects::invalidate();
    assert_eq!(
        call("effect_custom_list", json!({}))["structuredContent"]["effects"],
        json!([])
    );
    call("effect_import", json!({"base64":archive}));
    let project = call(
        "project_create",
        json!({"title":"Text glow QA","width":320,"height":200,"fps":24}),
    )["structuredContent"]["id"]
        .clone();
    call("project_settings", json!({"duration_frames":24}));
    let layer = call(
        "layer_add",
        json!({"kind":"text","name":"Text","text":"EXO","color":[220,240,255,255],"end_frame":24}),
    )["structuredContent"]["layer"]["id"]
        .clone();
    let instance = call(
        "effect_apply",
        json!({"id":id,"project_id":project,"layer_id":layer}),
    )["structuredContent"]["effect_id"]
        .clone();
    call(
        "effect_keyframe_set",
        json!({"project_id":project,"layer_id":layer,"effect_id":instance,"parameter":"strength","keyframes":[{"frame":0,"value":0.0},{"frame":12,"value":1.0}]}),
    );
    let preview = call(
        "project_preview",
        json!({"project_id":project,"frame":12,"max_size":320,"compare_layer_id":layer}),
    );
    assert!(
        preview["structuredContent"]["effect_check"]["changed_pixels"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    let png = STANDARD
        .decode(
            preview["content"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["type"] == "image")
                .unwrap()["data"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
    let expected = image::load_from_memory(&png).unwrap().to_rgba8();
    // Reload native project/state from disk (the MCP editor does this for each call).
    crate::custom_effects::invalidate();
    let reopened = call(
        "project_preview",
        json!({"project_id":project,"frame":12,"max_size":320}),
    );
    assert_eq!(
        reopened["content"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == "image")
            .unwrap()["data"],
        preview["content"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == "image")
            .unwrap()["data"]
    );
    let job = call(
        "project_export",
        json!({"project_id":project,"format":"mp4","width":320,"chroma":"444"}),
    )["structuredContent"]["id"]
        .clone();
    let start = std::time::Instant::now();
    loop {
        let s = call("export_status", json!({"id":job}))["structuredContent"].clone();
        if s["progress"] == 100 {
            break;
        }
        assert!(start.elapsed().as_secs() < 60, "export timeout: {s}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let mut bytes = Vec::new();
    loop {
        let part = call(
            "export_download",
            json!({"id":job,"offset":bytes.len(),"length":8192}),
        )["structuredContent"]
            .clone();
        bytes.extend(
            STANDARD
                .decode(part["data_base64"].as_str().unwrap())
                .unwrap(),
        );
        if part["eof"] == true {
            break;
        }
    }
    let movie = root.path().join("text_glow.mp4");
    fs::write(&movie, &bytes).unwrap();
    let result = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&movie)
        .args([
            "-vf",
            "select=eq(n\\,12)",
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(result.stdout.len(), 320 * 200 * 3);
    let mut err = 0u64;
    let mut count = 0u64;
    for (a, b) in expected.pixels().zip(result.stdout.chunks_exact(3)) {
        for c in 0..3 {
            let target = (u16::from(a[c]) * u16::from(a[3]) / 255) as u8;
            err += u64::from(target.abs_diff(b[c]));
            count += 1;
        }
    }
    let mae = err as f64 / count as f64;
    eprintln!("Text Glow recipient import and reopened preview matched; MP4 frame 12 RGB MAE={mae:.3}, changed_pixels={}",preview["structuredContent"]["effect_check"]["changed_pixels"]);
    assert!(mae < 10., "Preview and encoded video mismatch: {mae}");
    if let Some(dir) = env::var_os("EXOMOTION_SDK_QA_DIR") {
        let p = std::path::PathBuf::from(dir);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("Text-Glow-Native-Preview.png"), png).unwrap();
        fs::write(p.join("Text-Glow-Native-Export.mp4"), bytes).unwrap();
    }
}

#[test]
fn resume_existing_project_lists_exact_ids_and_inspects_all_layers_without_creation() {
    with_temporary_library(|| {
        let call = |name, args| {
            let r = invoke(name, args);
            assert_eq!(r["isError"], false, "{r}");
            r["structuredContent"].clone()
        };
        let initial = call("project_list", json!({"compact":true}));
        assert_eq!(initial["total"], 0);
        assert!(
            !project_path().exists(),
            "compact discovery must not create a blank session"
        );
        let first = call(
            "project_create",
            json!({"title":"Same title","width":320,"height":240,"fps":24}),
        );
        let first_id = first["id"].clone();
        let a = call(
            "layer_add",
            json!({"project_id":first_id,"kind":"shape","name":"Existing shape"}),
        );
        let aid = a["layer"]["id"].clone();
        call(
            "layer_update",
            json!({"project_id":first_id,"layer_id":aid,"properties":{"opacity_keyframes":[{"time_sec":1.,"opacity":0.7}]}}),
        );
        let b = call(
            "layer_add",
            json!({"project_id":first_id,"kind":"text","name":"Existing title","text":"Hello"}),
        );
        call(
            "layer_group",
            json!({"project_id":first_id,"layer_ids":[a["layer"]["id"],b["layer"]["id"]]}),
        );
        let second = call(
            "project_create",
            json!({"title":"Same title","width":320,"height":240,"fps":24}),
        );
        let second_id = second["id"].clone();
        assert_ne!(first_id, second_id);
        let list = call(
            "project_list",
            json!({"compact":true,"query":"Same title","limit":1}),
        );
        assert_eq!(list["total"], 2);
        assert_eq!(list["next_offset"], 1);
        assert_eq!(list["projects"][0]["name"], "Same title");
        assert!(list["projects"][0].get("cover").is_none());
        let second_page = call(
            "project_list",
            json!({"compact":true,"query":"Same title","offset":1,"limit":1}),
        );
        assert_ne!(list["projects"][0]["id"], second_page["projects"][0]["id"]);
        let inspected = call("project_inspect", json!({"project_id":first_id,"limit":1}));
        assert_eq!(inspected["total_layers"], 3);
        assert_eq!(inspected["next_offset"], 1);
        assert_eq!(active_project().unwrap().id, second_id);
        let layers = call(
            "project_inspect",
            json!({"project_id":first_id,"offset":1,"limit":2}),
        );
        assert!(layers["next_offset"].is_null());
        assert!(layers["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["id"] == aid && l["keyframes"]["opacity"] == 1));
        assert_eq!(
            invoke("project_resume", json!({"project_id":"missing-id"}))["isError"],
            true
        );
        assert_eq!(active_project().unwrap().id, second_id);
        let resumed = call("project_resume", json!({"project_id":first_id}));
        assert_eq!(resumed["project"]["id"], first_id);
        assert_eq!(resumed["total_layers"], 3);
        assert_eq!(active_project().unwrap().id, first_id);
        assert_eq!(
            invoke("layer_add", json!({"project_id":second_id,"kind":"shape"}))["isError"],
            true
        );
        assert_eq!(
            invoke(
                "layer_update",
                json!({"project_id":second_id,"layer_id":aid,"properties":{"name":"Wrong edit"}})
            )["isError"],
            true
        );
        assert_eq!(call("project_list", json!({"compact":true}))["total"], 2);
        assert_eq!(
            call("layer_get", json!({"project_id":first_id,"layer_id":aid}))["name"],
            "Existing shape"
        );
    });
}
