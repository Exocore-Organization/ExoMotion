//! End-to-end editable scene material/look test through the real MCP route.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

#[test]
fn native_cinematic_material_and_shadows_render_reopen_and_validate() {
    crate::server::with_temporary_library(|| {
        let call = |name, args| {
            let mut response = crate::server::test_mcp(name, args);
            assert_eq!(response["isError"], false, "{name}: {response}");
            response["structuredContent"].take()
        };
        let project = call(
            "project_create",
            json!({"title":"Cinematic mesh QA","width":320,"height":320,"fps":24}),
        )["id"]
            .clone();
        let scene = call(
            "scene3d_create",
            json!({"project_id":project,"name":"Editable wood and lamp","seed":"actions","start_frame":0,"end_frame":48,"actions":[
                {"op":"mesh","name":"Wood receiver","vertices":[[-0.43,-0.43,-0.2],[0.43,-0.43,-0.2],[0.43,0.43,-0.2],[-0.43,0.43,-0.2]],"triangles":[[0,1,2],[0,2,3]],"rgb":[195,142,90]},
                {"op":"mesh","name":"Floating solid occluder","vertices":[[-0.15,-0.15,0.2],[0.15,-0.15,0.2],[0.15,0.15,0.2],[-0.15,0.15,0.2]],"triangles":[[0,1,2],[0,2,3]],"rgb":[80,134,153]},
                {"op":"light","direction":[0.4,-0.3,1.0]}
            ]}),
        );
        let layer = scene["layer_id"].clone();
        let capture = || {
            let response = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":project,"frame":0,"max_size":320}),
            );
            assert_eq!(response["isError"], false, "{response}");
            STANDARD
                .decode(response["content"][1]["data"].as_str().unwrap())
                .unwrap()
        };
        let flat = capture();
        let material = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[
                {"op":"material","part":0,"settings":{"kind":"wood","scale":5.0,"amount":0.95}}
            ]}),
        );
        let textured = capture();
        assert_ne!(flat, textured);
        let look = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":material["revision"],"actions":[
                {"op":"look","settings":{"shadow":1.0,"occlusion":0.6,"haze":0.18,"warmth":0.2,"vignette":0.16}}
            ]}),
        );
        let lit = capture();
        assert_ne!(lit, textured);
        let a = image::load_from_memory(&textured).unwrap().to_rgb8();
        let b = image::load_from_memory(&lit).unwrap().to_rgb8();
        assert!(a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count() > 1000);
        let invalid = crate::server::test_mcp(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":look["revision"],"actions":[{"op":"look","settings":{"shadow":2.5}}]}),
        );
        assert_eq!(invalid["isError"], true);
        assert_eq!(capture(), lit);
        call(
            "project_create",
            json!({"title":"Other","width":320,"height":320,"fps":24}),
        );
        call("project_open", json!({"id":project}));
        let saved = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer,"part":0}),
        );
        assert_eq!(saved["look"]["shadow"], 1.0);
        assert_eq!(saved["parts"][0]["material"]["kind"], "wood");
        assert_eq!(capture(), lit, "cinematic look changed after reopen");
        if let Some(dir) = std::env::var_os("EXO_CINEMATIC_PROOF_DIR") {
            let dir = PathBuf::from(dir);
            fs::create_dir_all(&dir).unwrap();
            for (name, bytes) in [("flat", flat), ("pattern", textured), ("cinematic", lit)] {
                let img = image::load_from_memory(&bytes).unwrap().to_rgb8();
                img.save(dir.join(format!("{name}.jpg"))).unwrap();
            }
        }
    });
}

#[test]
fn native_practical_light_keyed_cue_changes_actual_pixels_and_reopens() {
    crate::server::with_temporary_library(|| {
        let call = |name, args| {
            let mut r = crate::server::test_mcp(name, args);
            assert_eq!(r["isError"], false, "{name}: {r}");
            r["structuredContent"].take()
        };
        let project = call(
            "project_create",
            json!({"title":"Practical key test","width":240,"height":240,"fps":24}),
        )["id"]
            .clone();
        let scene = call(
            "scene3d_create",
            json!({"project_id":project,"seed":"actions","end_frame":48,"actions":[
                {"op":"mesh","name":"Receiver","vertices":[[-0.7,-0.7,0.],[0.7,-0.7,0.],[0.7,0.7,0.],[-0.7,0.7,0.]],"triangles":[[0,1,2],[0,2,3]],"rgb":[100,100,100]}
            ]}),
        );
        let layer = scene["layer_id"].clone();
        let edited = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[
                {"op":"practical_light","settings":{"position":[0.,0.,0.15],"color":[255,150,55],"radius":0.5,"power":0.}},
                {"op":"practical_light","frame":0,"power":0.},
                {"op":"practical_light","frame":12,"power":2.}
            ]}),
        );
        assert_eq!(edited["committed"], true);
        let capture = |frame| {
            let r = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":project,"frame":frame,"max_size":240}),
            );
            assert_eq!(r["isError"], false, "{r}");
            STANDARD
                .decode(r["content"][1]["data"].as_str().unwrap())
                .unwrap()
        };
        let before = capture(0);
        let middle = capture(6);
        let after = capture(12);
        assert_ne!(before, middle);
        assert_ne!(middle, after);
        let b = image::load_from_memory(&before).unwrap().to_rgb8();
        let a = image::load_from_memory(&after).unwrap().to_rgb8();
        let x = b.width() / 2;
        let y = b.height() / 2;
        assert!(a[(x, y)][0] > b[(x, y)][0] + 10);
        let saved = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer,"frame":12}),
        );
        assert_eq!(
            saved["practical_light"]["keys"].as_array().unwrap().len(),
            2
        );
        assert_eq!(saved["practical_light"]["power"], 2.0);
        call(
            "project_create",
            json!({"title":"Other","width":240,"height":240,"fps":24}),
        );
        call("project_open", json!({"id":project}));
        assert_eq!(capture(12), after);
    });
}

#[test]
#[ignore = "requires a real WGPU adapter, including a software adapter"]
fn advanced_native_gpu_scene_material_finish_archive_and_preview() {
    crate::server::with_temporary_library(|| {
        let call = |name, args| {
            let mut response = crate::server::test_mcp(name, args);
            assert_eq!(response["isError"], false, "{name}: {response}");
            response["structuredContent"].take()
        };
        let caps = call("scene_shader_capabilities", json!({}));
        assert_eq!(caps["gpu"]["available"], true, "{caps}");
        let project = call(
            "project_create",
            json!({"title":"Advanced WGSL native scene QA","width":192,"height":192,"fps":24}),
        )["id"]
            .clone();
        let scene = call(
            "scene3d_create",
            json!({"project_id":project,"seed":"actions","name":"Native emitter and reflecting receiver","end_frame":48,"actions":[
                {"op":"mesh","name":"Water receiver","vertices":[[-0.45,0.25,-0.45],[0.45,0.25,-0.45],[0.45,0.25,0.45],[-0.45,0.25,0.45]],"triangles":[[0,1,2],[0,2,3]],"rgb":[53,101,124]},
                {"op":"mesh","name":"Emissive fixture","vertices":[[-0.12,-0.36,0.05],[0.12,-0.36,0.05],[0.12,0.14,0.05],[-0.12,0.14,0.05]],"triangles":[[0,1,2],[0,2,3]],"rgb":[182,110,58]},
                {"op":"camera","rotation":[-36,0,12]}
            ]}),
        );
        let layer = scene["layer_id"].clone();
        let capture = || {
            let response = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":project,"frame":0,"max_size":192}),
            );
            assert_eq!(response["isError"], false, "{response}");
            STANDARD
                .decode(response["content"][1]["data"].as_str().unwrap())
                .unwrap()
        };
        let original = capture();
        let edited = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[
                {"op":"material","part":0,"settings":{"kind":"water","amount":0.16,"normal":0.2,"roughness":0.2,"specular":0.7,"caustics":0.3}},
                {"op":"planar_reflection","part":0,"settings":{"strength":0.7,"roughness":0.1}},
                {"op":"material","part":1,"settings":{"kind":"plaster","amount":0.1,"emission":2.0,"emission_color":[255,160,55],"rim":0.3}},
                {"op":"look","settings":{"shadow":0.8,"softness":0.5,"occlusion":0.2,"haze":0.0,"warmth":0.12,"vignette":0.0}},
                {"op":"finish","settings":{"ao":0.35,"ao_radius":0.2,"dof":0.1,"focus_distance":3.0,"fog_density":0.2,"fog_start":0.1,"fog_color":[110,145,175],"bloom":0.9,"exposure":0.0,"aces":true,"vignette":0.12,"volume":0.4}}
            ]}),
        );
        assert_eq!(edited["committed"], true);
        let rendered = capture();
        assert_ne!(rendered, original);
        let last = crate::spatial::shader_info();
        assert_eq!(last["available"], true, "{last}");
        assert_eq!(last["last_render"]["success"], true, "{last}");
        assert!(
            last["last_render"]["report"]["emissive_pixels"]
                .as_u64()
                .unwrap_or(0)
                > 0,
            "{last}"
        );
        let saved = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer}),
        );
        assert!((saved["finish"]["volume"].as_f64().unwrap() - 0.4).abs() < 1e-5);
        assert!(
            (saved["parts"][0]["reflection"]["strength"]
                .as_f64()
                .unwrap()
                - 0.7)
                .abs()
                < 1e-5
        );
        call(
            "project_create",
            json!({"title":"Other","width":192,"height":192,"fps":24}),
        );
        call("project_open", json!({"id":project}));
        assert_eq!(capture(), rendered, "native WGSL scene changed on reopen");
        if let Some(dir) = std::env::var_os("EXO_ADVANCED_SHADER_PROOF") {
            let dir = PathBuf::from(dir);
            fs::create_dir_all(&dir).unwrap();
            for (name, bytes) in [("Shader-Before", original), ("Shader-After", rendered)] {
                image::load_from_memory(&bytes)
                    .unwrap()
                    .to_rgb8()
                    .save(dir.join(format!("{name}.jpg")))
                    .unwrap();
            }
            fs::write(
                dir.join("gpu-report.json"),
                serde_json::to_vec_pretty(&last).unwrap(),
            )
            .unwrap();
        }
    });
}

#[test]
fn shader_presets_are_exact_native_editable_settings() {
    crate::server::with_temporary_library(|| {
        let call = |name, args| {
            let mut response = crate::server::test_mcp(name, args);
            assert_eq!(response["isError"], false, "{name}: {response}");
            response["structuredContent"].take()
        };
        let presets = call("scene_shader_presets", json!({}));
        assert_eq!(presets["materials"].as_array().unwrap().len(), 7);
        assert_eq!(presets["looks"].as_array().unwrap().len(), 4);
        let project = call(
            "project_create",
            json!({"title":"Human / MCP material presets","width":192,"height":192,"fps":24}),
        )["id"]
            .clone();
        let scene = call(
            "scene3d_create",
            json!({"project_id":project,"seed":"cube","end_frame":48}),
        );
        let layer = scene["layer_id"].clone();
        let before = crate::server::test_mcp(
            "project_preview",
            json!({"project_id":project,"frame":0,"max_size":192}),
        );
        let material = presets["materials"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "varnished_wood")
            .unwrap()["settings"]
            .clone();
        let look = presets["looks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == "soft_classroom")
            .unwrap()["settings"]
            .clone();
        let result = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"actions":[{"op":"material","part":0,"settings":material},{"op":"look","settings":look}]}),
        );
        assert_eq!(result["committed"], true);
        let after = crate::server::test_mcp(
            "project_preview",
            json!({"project_id":project,"frame":0,"max_size":192}),
        );
        assert_ne!(before["content"][1]["data"], after["content"][1]["data"]);
        let read = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer,"frame":0}),
        );
        assert_eq!(read["parts"][0]["material"], material);
        assert_eq!(read["look"], look);
    });
}

#[test]
fn native_scene_sky_mcp_render_camera_and_reopen() {
    crate::server::with_temporary_library(|| {
        let call = |name, args| {
            let mut response = crate::server::test_mcp(name, args);
            assert_eq!(response["isError"], false, "{name}: {response}");
            response["structuredContent"].take()
        };
        let presets = call("scene_shader_presets", json!({}));
        assert_eq!(
            presets["skies"].as_array().unwrap().len(),
            crate::sky::PRESETS.len()
        );
        let project = call(
            "project_create",
            json!({"title":"Native sky environment QA","width":400,"height":260,"fps":24}),
        )["id"]
            .clone();
        let scene = call(
            "scene3d_build",
            json!({"project_id":project,"preset":"park","name":"Sky and geometry","end_frame":48,"actions":[{"op":"aspect","size":[400,260]},{"op":"camera","frame":0,"rotation":[-9.,0.,0.],"lens":55.},{"op":"camera","frame":24,"rotation":[-20.,65.,0.],"lens":55.}]}),
        );
        let layer = scene["layer_id"].clone();
        let capture = |frame| {
            let r = crate::server::test_mcp(
                "project_preview",
                json!({"project_id":project,"frame":frame,"max_size":400}),
            );
            assert_eq!(r["isError"], false, "{r}");
            STANDARD
                .decode(r["content"][1]["data"].as_str().unwrap())
                .unwrap()
        };
        let before = capture(0);
        let first = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":scene["revision"],"actions":[
                {"op":"aspect","size":[400,260]},
                {"op":"sky","settings":{"preset":"supreme-cumulus","rotation":0.0,"ambient":0.22}},
                {"op":"camera","frame":0,"rotation":[-9.,0.,0.]},
                {"op":"camera","frame":24,"rotation":[-20.,65.,0.]}
            ]}),
        );
        assert_eq!(first["committed"], true);
        let sunny = capture(0);
        let turn = capture(24);
        assert_ne!(before, sunny);
        assert_ne!(sunny, turn);
        let saved = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer}),
        );
        assert_eq!(saved["sky_supported"], true);
        assert_eq!(saved["sky"]["preset"], "supreme-cumulus");
        let second = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":first["revision"],"actions":[
                {"op":"sky","settings":{"preset":"dusk-flame","rotation":-27.0,"ambient":0.36}}
            ]}),
        );
        let dusk = capture(0);
        assert_ne!(sunny, dusk);
        let invalid = crate::server::test_mcp(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":second["revision"],"actions":[{"op":"sky","settings":{"preset":"unknown.invalid"}}]}),
        );
        assert_eq!(invalid["isError"], true);
        assert_eq!(capture(0), dusk);
        call(
            "project_create",
            json!({"title":"Other","width":192,"height":192,"fps":24}),
        );
        call("project_open", json!({"id":project}));
        let saved = call(
            "scene3d_get",
            json!({"project_id":project,"layer_id":layer}),
        );
        assert_eq!(saved["sky"]["preset"], "dusk-flame");
        assert_eq!(capture(0), dusk);
        let clear = call(
            "scene3d_edit",
            json!({"project_id":project,"layer_id":layer,"revision":saved["revision"],"actions":[{"op":"sky","settings":null}]}),
        );
        assert_eq!(clear["committed"], true);
        assert_ne!(capture(0), dusk);
        if let Some(dir) = std::env::var_os("EXO_SKY_3D_PROOF_DIR") {
            let dir = PathBuf::from(dir);
            fs::create_dir_all(&dir).unwrap();
            for (name, bytes) in [
                ("3D-sky-before", before),
                ("3D-sky-sunny", sunny),
                ("3D-sky-turn", turn),
                ("3D-sky-dusk", dusk),
            ] {
                image::load_from_memory(&bytes)
                    .unwrap()
                    .to_rgb8()
                    .save(dir.join(format!("{name}.jpg")))
                    .unwrap();
            }
        }
    });
}
