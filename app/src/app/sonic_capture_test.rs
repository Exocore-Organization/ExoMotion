//! Real egui captures from an installed private 2D pack. The CI fixture uses
//! original geometric test art only; owners can pass their own local pack.
use super::*;
use image::RgbaImage;
use serde_json::{json,Value};
use std::{collections::HashMap, path::{Path,PathBuf}, sync::Arc};

struct Capture {
    ctx: egui::Context,
    size: Vec2,
    textures: HashMap<egui::TextureId, Arc<egui::ColorImage>>,
    clock: f64,
    frame_dt:f32,
    deferred: Option<Vec<(PathBuf, Vec<egui::ClippedPrimitive>, exomotion_raster::Textures)>>,
}
impl Capture {
    fn new(size: Vec2) -> Self {
        let ctx=egui::Context::default();
        if size.x<500. {ctx.set_os(egui::os::OperatingSystem::Android);}
        Self {ctx,size,textures:HashMap::new(),clock:0.,frame_dt:0.016,deferred:None}
    }
    fn render(&mut self, app:&mut MotionApp, home:bool, events:Vec<egui::Event>, path:Option<&Path>) -> Vec<(String,egui::Pos2)> {
        self.clock += if self.deferred.is_some() { self.frame_dt as f64 } else { 0.12 };
        let screen=egui::Rect::from_min_size(egui::Pos2::ZERO,self.size);
        let out=self.ctx.run_ui(egui::RawInput {screen_rect:Some(screen),time:Some(self.clock),events,..Default::default()}, |ui| {
            if home {app.home_ui(ui,&self.ctx)} else {app.editor_ui(ui,&self.ctx,self.frame_dt)}
        });
        let labels=out.shapes.iter().filter_map(|s|match &s.shape {
            egui::Shape::Text(text)=>{
                let rect=egui::Rect::from_min_size(text.pos,text.galley.size());
                rect.intersects(s.clip_rect).then(||(text.galley.text().to_owned(),rect.intersect(s.clip_rect).center()))
            }, _=>None
        }).collect::<Vec<_>>();
        for (&id,deltas) in &out.textures_delta.set {
            for d in deltas {
                let egui::ImageData::Color(im)=&d.image;
                if let Some([x,y])=d.pos {
                    if let Some(dst)=self.textures.get_mut(&id) {
                        let dst=Arc::make_mut(dst);
                        for j in 0..im.height(){for i in 0..im.width(){dst[(x+i,y+j)]=im[(i,j)];}}
                    }
                }else{self.textures.insert(id,im.clone());}
            }
        }
        if let Some(path)=path {
            let meshes=self.ctx.tessellate(out.shapes.clone(),out.pixels_per_point);
            if let Some(frames) = &mut self.deferred {
                // Capture actual egui meshes and immutable texture snapshots at
                // the UI cadence. Rasterizing JPEGs inline throttles the capture
                // to only a few FPS; do that work afterwards, without inventing
                // or interpolating cursor coordinates.
                frames.push((path.to_owned(), meshes, self.textures.clone()));
            } else {
                let mut pixels=RgbaImage::new(self.size.x as u32,self.size.y as u32);
                exomotion_raster::compose(&mut pixels,[0,0,0,255],&meshes,&self.textures).unwrap();
                image::DynamicImage::ImageRgba8(pixels).to_rgb8().save(path).unwrap();
                println!("Native capture saved: {}",path.display());
            }
        }
        for id in &out.textures_delta.free {self.textures.remove(id);}
        out.drop_without_applying_deltas();
        labels
    }
    fn flush_deferred(&mut self) {
        let Some(frames)=self.deferred.take() else { return; };
        let size=self.size;
        for (path,meshes,textures) in frames {
            let mut pixels=RgbaImage::new(size.x as u32,size.y as u32);
            exomotion_raster::compose(&mut pixels,[0,0,0,255],&meshes,&textures).unwrap();
            image::DynamicImage::ImageRgba8(pixels).to_rgb8().save(path).unwrap();
        }
    }
    fn await_label(&mut self, app:&mut MotionApp, label:&str)->egui::Pos2 {
        for _ in 0..240 {
            if let Some((_,pos))=self.render(app,false,vec![],None).into_iter().find(|(name,_)|name==label) {return pos;}
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("Missing native resource UI label: {label}");
    }
    fn tap(&mut self,app:&mut MotionApp,label:&str){
        let pos=self.await_label(app,label);
        self.tap_pos(app,pos);
    }
    fn tap_pos(&mut self,app:&mut MotionApp,pos:egui::Pos2){
        for pressed in [true,false] {
            self.render(app,false,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE}],None);
        }
        self.render(app,false,vec![],None);
    }
    /// Operate the real ComboBox popup, not a test-only selection setter.
    /// Character/SFX choices fit immediately; a long location catalog may
    /// need a few honest wheel steps over the native popup.
    fn select_folder(&mut self,app:&mut MotionApp,display:&str,count:usize)->bool{
        let labels=self.render(app,false,vec![],None);
        let Some((_,pos))=labels.iter().find(|(s,_)|s.starts_with("All folders (")) else {return false;};
        self.tap_pos(app,*pos);
        let target=format!("{display}  ·  {count}");
        for _ in 0..14{
            let labels=self.render(app,false,vec![],None);
            if let Some((_,pos))=labels.iter().find(|(s,_)|s==&target){
                self.tap_pos(app,*pos);
                return self.render(app,false,vec![],None).iter().any(|(s,_)|s==display);
            }
            // Scroll only inside the open ComboBox's menu, never the shelf.
            let choices=labels.iter().filter(|(s,_)|s.rsplit_once("  ·  ").is_some_and(|(_,n)|n.parse::<usize>().is_ok())).map(|(_,p)|*p).collect::<Vec<_>>();
            let Some(anchor)=choices.get(choices.len()/2).copied() else {break;};
            self.render(app,false,vec![
                egui::Event::PointerMoved(anchor),
                egui::Event::MouseWheel{
                    unit:egui::MouseWheelUnit::Point,
                    delta:Vec2::new(0.,-155.),
                    phase:egui::TouchPhase::Move,
                    source:egui::MouseWheelSource::Unknown,
                    modifiers:Default::default(),
                }
            ],None);
        }
        // Dismiss an optional location menu before the next capture.
        let outside=egui::pos2(self.size.x-8.,8.);
        self.tap_pos(app,outside);
        false
    }
    fn await_preview(&mut self,app:&mut MotionApp,count:usize){
        for _ in 0..240 {
            self.render(app,false,vec![],None);
            if app.editor.as_ref().unwrap().media_browser.pack_preview_count()>=count {return;}
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("Native pack preview did not render");
    }
}

#[test]
fn workspace_sonic_pack_screenshots() {
    let Some(out)=std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(PathBuf::from) else {return;};
    std::fs::create_dir_all(&out).unwrap();
    crate::server::with_temporary_library(|| {
        let supplied=std::env::var_os("EXOMOTION_SONIC_PACK_FIXTURE").map(PathBuf::from);
        let installed=if let Some(path)=supplied.as_ref() {
            crate::server::template_import_local_path(path).unwrap()
        }else{
            crate::server::seed_private_capture_pack().unwrap()
        };
        let id=installed["id"].as_str().unwrap();
        assert!(id.starts_with("Local/"));
        assert_eq!(installed["packReady"],true);
        println!("Private pack verified: {} ({} indexed bytes, {} files)",installed["name"],installed["packBytes"],installed["packFiles"]);
        let inventory=crate::server::template_action("template_asset_list",&json!({"id":id})).unwrap();
        let assets=inventory["assets"].as_array().unwrap();
        assert!(!assets.is_empty());
        let opened=crate::server::template_action("template_open",&json!({"id":id})).unwrap();
        let reply=crate::server::test_mcp("project_get",json!({}));
        assert_eq!(reply["isError"],false);
        let project:Project=serde_json::from_value(reply["structuredContent"].clone()).unwrap();
        assert_eq!(opened["id"],project.id);
        let prefix=if supplied.is_some(){"sonic-native"}else{"sonic-ui-fixture"};
        for size in [Vec2::new(360.,780.),Vec2::new(1280.,800.)]{
            let mut capture=Capture::new(size);
            let mut app=MotionApp::default();
            app.workspace_theme=theme::WorkspaceTheme::Exocore;
            app.theme_mode=theme::ThemeMode::Dark;
            app.feed.reduced=true;
            app.apply_theme(&capture.ctx);
            app.page=ProjectPage::Templates;
            app.feed.template_browser.capture_installed(&capture.ctx);
            for _ in 0..4 {capture.render(&mut app,true,vec![],None);}
            let labels=capture.render(&mut app,true,vec![],Some(&out.join(format!("{prefix}-library-{}.jpg",size.x as u32))));
            assert!(labels.iter().any(|(s,_)|s.contains("Import ZIP / Collection")));
            // Open the exact template's native project, and enter its actual
            // 2D resource shelf rather than drawing a mock UI.
            let mut state=EditorState::new(project.clone(),None);
            state.tab=InspectorTab::Add;
            state.add_tab=state::AddSubTab::Packs;
            state.inspector_open=true;
            app.inspector_selection=state.selected_layer.clone();
            app.editor=Some(state);
            app.page=ProjectPage::Editor;
            capture.await_label(&mut app,"Open pack");
            capture.await_preview(&mut app,1);
            capture.render(&mut app,false,vec![],Some(&out.join(format!("{prefix}-packs-{}.jpg",size.x as u32))));
            capture.tap(&mut app,"Open pack");
            capture.await_label(&mut app,"Characters");
            let category_labels = capture.render(&mut app,false,vec![],None);
            for label in ["All","Characters","Locations","Audio","Props","Images"] {
                assert!(category_labels.iter().any(|(text,_)|text == label),"2D category chip {label} must remain visible at width {}",size.x);
            }
            for (filter,filename,prefix_path) in [("Characters","characters","characters/"),("Locations","locations","worlds/"),("Audio","audio","audio/")] {
                if !assets.iter().any(|a|a["path"].as_str().is_some_and(|path|path.starts_with(prefix_path)||filter=="Locations"&&path.starts_with("special-stages/")) && (a["canStageMedia"]==true||a["canStageRig"]==true||a["canStageWorld"]==true)){continue;}
                capture.tap(&mut app,filter);
                let button=if filter=="Audio"{"Add audio"}else{"Add media"};
                // Characters may contain rigs as well as ordinary GIFs.
                let mut found=false;
                for _ in 0..160{
                    let labels=capture.render(&mut app,false,vec![],None);
                    if labels.iter().any(|(s,_)|s==button||filter=="Characters"&&s=="Add editable rig"||filter=="Locations"&&s=="Add world"){found=true;break;}
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                assert!(found,"No usable native {filter} assets");
                // Let lazy, real resource thumbnail workers fill visible cards.
                for _ in 0..45{
                    capture.render(&mut app,false,vec![],None);
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                let labels=capture.render(&mut app,false,vec![],Some(&out.join(format!("{prefix}-{filename}-{}.jpg",size.x as u32))));
                assert!(labels.iter().any(|(s,_)|s=="Folder"),"Missing native folder filter");
                if filter=="Audio" {
                    assert!(!labels.iter().any(|(s,_)|s.contains("0.00 MB")),"Tiny audio should display KB or bytes");
                }
                if supplied.is_some() {
                    let (folder,display,shot,required)=match filter {
                        "Characters"=>("characters/sonic/","Sonic","sonic-only",true),
                        "Locations"=>("worlds/green-hill-sonic-1/","Green Hill Sonic 1","green-hill-only",false),
                        "Audio"=>("audio/original-sfx/","Original SFX","sfx-only",true),
                        _=>continue,
                    };
                    let world_count=assets.iter().filter(|a|a["path"].as_str().is_some_and(|path|path.starts_with(folder)) && a["canStageWorld"]==true).count();
                    let total=if world_count>0 {world_count}else{assets.iter().filter(|asset|
                        asset["path"].as_str().is_some_and(|path|path.starts_with(folder))
                        && (asset["canStageMedia"]==true || asset["canStageRig"]==true)
                    ).count()};
                    if total==0 {continue;}
                    if !capture.select_folder(&mut app,display,total) {
                        assert!(!required,"Native ComboBox could not select the actual {display} group");
                        println!("Optional {display} folder capture skipped: native menu entry not reached.");
                        continue;
                    }
                    // Verify the filtered result's exact canonical asset count,
                    // with no cross-folder duplicates and no placeholder art.
                    capture.await_label(&mut app,&format!("{total} assets"));
                    if filter!="Audio" {
                        app.editor.as_mut().unwrap().media_browser.clear_pack_previews_for_capture();
                        capture.await_preview(&mut app,if world_count>0 {2}else{3}); // verified cover + actual resource thumbnails
                    }
                    let labels=capture.render(&mut app,false,vec![],Some(&out.join(format!("{prefix}-{shot}-{}.jpg",size.x as u32))));
                    let contains=|name:&str| labels.iter().any(|(s,_)|s==name);
                    assert!(contains(display),"Missing real selected folder identity");
                    if filter=="Characters" {
                        assert!((contains("00 Walk")||contains("Walk")) && (contains("01 Run")||contains("Run")) && contains("GIF"),"Actual Sonic running GIF cards missing");
                        assert!(!contains("Knuckles") && !contains("Tails"),"Unexpected other character after selecting Sonic");
                    } else if filter=="Audio" {
                        assert!(contains("Boost") && contains("Dash Charge"));
                        assert!(!labels.iter().any(|(s,_)|s=="Reference Mixes" || s.contains("0.00 MB")));
                    }
                }
            }
            let owner_emerald = assets.iter().any(|a| a["path"]=="worlds/emerald-hill-z00a1/loop.exoworld" && a["canStageWorld"]==true);
            // The resource shelf orders these cards by exact path. New packs can include
            // editable-arena before loop and legacy world presets.
            let first_owner_world=assets.iter().filter(|a|a["path"].as_str().is_some_and(|path|path.starts_with("worlds/emerald-hill-z00a1/")) && a["canStageWorld"]==true).min_by_key(|a|a["path"].as_str().unwrap_or_default());
            let owner_grouped=first_owner_world.is_some_and(|a|a["worldGrouped"]==true);
            if supplied.is_none() || owner_emerald {
                capture.tap(&mut app,"Locations");
                if owner_emerald {
                    let worlds=assets.iter().filter(|a|a["path"].as_str().is_some_and(|path|path.starts_with("worlds/emerald-hill-z00a1/")) && a["canStageWorld"]==true).count();
                    assert!(capture.select_folder(&mut app,"Emerald Hill · Z00A1",worlds),
                        "Could not select the owner's Emerald Hill Act 1 loop preset");
                }
                let count=app.editor.as_ref().unwrap().layers.len();
                capture.tap(&mut app,"Add world");
                for _ in 0..240 {
                    capture.render(&mut app,false,vec![],None);
                    if app.editor.as_ref().unwrap().layers.len()>count {break;}
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                // Both new flat worlds and native grouped worlds must hydrate
                // every child's live texture before the project is reopened.
                capture.render(&mut app,false,vec![],Some(&out.join(format!("{prefix}-inserted-world-{}.jpg",size.x as u32))));
                let state=app.editor.as_mut().unwrap();
                let grouped=state.layers.get(count).is_some_and(|layer|layer.is_group);
                assert_eq!(grouped,owner_grouped,"The selected world follows its manifest group preference");
                let expected=count+(if grouped {1}else{2});
                assert_eq!(state.layers.len(),expected,"One tap must add the complete ready world");
                let children=if grouped {&state.layers[count].children[..]}else{&state.layers[count..]};
                assert!(children.iter().any(|l|l.media_display.world_scroll.is_some()));
                if let Some(meta)=first_owner_world {
                    assert_eq!(children.len(),meta["worldLayerCount"].as_u64().unwrap() as usize);
                }
                let new_ids=children.iter().map(|l|l.id.clone()).collect::<Vec<_>>();
                for layer in children {
                    assert!(layer.source.as_ref().is_some_and(|s|s.starts_with("data:image/")));
                    if owner_emerald && !grouped {
                        assert!(layer.name.contains("Emerald Hill") && layer.name.contains("Loop-ready"));
                        assert!(layer.source.as_ref().unwrap().starts_with("data:image/webp;base64,"));
                    }
                    let (texture,[w,h])=state.image_previews.get(&layer.id)
                        .unwrap_or_else(||panic!("Inserted world layer has no native preview texture: {}",layer.name));
                    assert!(*w>0 && *h>0);
                    let pixels=capture.textures.get(&texture.id())
                        .unwrap_or_else(||panic!("Preview texture was not uploaded: {}",layer.name));
                    assert!(pixels.pixels().iter().any(|c|c.a()>0));
                    assert!(pixels.pixels().iter().any(|c|*c!=pixels.pixels()[0]),"Blank or uniform world preview");
                }
                println!("Ready world: {} real textures uploaded to {}px native UI",new_ids.len(),size.x);
                state.undo();
                assert_eq!(state.layers.len(),count);
                state.redo();
                assert_eq!(state.layers.len(),expected);
                for id in new_ids {
                    assert!(state.image_previews.contains_key(&id),"Redo lost a ready-world preview");
                }
            }
        }
    });
}

#[test]
fn workspace_grouped_ready_world_native_add_edit_and_media() {
    let out=std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(PathBuf::from);
    if let Some(out)=&out {std::fs::create_dir_all(out).unwrap();}
    crate::server::with_temporary_library(|| {
        let row=crate::server::seed_grouped_world_capture_pack().unwrap();
        let id=row["id"].as_str().unwrap();
        let opened=crate::server::template_action("template_open",&json!({"id":id})).unwrap();
        let reply=crate::server::test_mcp("project_get",json!({}));
        assert_eq!(reply["isError"],false);
        let project:Project=serde_json::from_value(reply["structuredContent"].clone()).unwrap();
        assert_eq!(opened["id"],project.id);
        for size in [Vec2::new(360.,780.),Vec2::new(1280.,800.)] {
            let mut capture=Capture::new(size);
            let mut app=MotionApp::default();
            app.workspace_theme=theme::WorkspaceTheme::Exocore;
            app.theme_mode=theme::ThemeMode::Dark;
            app.feed.reduced=true;
            app.apply_theme(&capture.ctx);
            let mut state=EditorState::new(project.clone(),None);
            let count=state.layers.len();
            state.tab=InspectorTab::Add;
            state.add_tab=state::AddSubTab::Packs;
            state.inspector_open=true;
            app.inspector_selection=state.selected_layer.clone();
            app.editor=Some(state);
            app.page=ProjectPage::Editor;
            capture.tap(&mut app,"Open pack");
            capture.tap(&mut app,"Locations");
            capture.tap(&mut app,"Add world");
            for _ in 0..240 {
                capture.render(&mut app,false,vec![],None);
                if app.editor.as_ref().unwrap().layers.len()==count+1 {break;}
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let shot=out.as_ref().map(|p|p.join(format!("grouped-world-added-{}.jpg",size.x as u32)));
            capture.render(&mut app,false,vec![],shot.as_deref());
            let (group_id,source) = {
                let state=app.editor.as_ref().unwrap();
                assert_eq!(state.layers.len(),count+1,"One tap inserts one editable native group");
                let group=&state.layers[count];
                assert!(group.is_group);
                assert_eq!(state.selected_layer.as_ref(),Some(&group.id));
                assert_eq!(group.children.iter().map(|l|l.name.as_str()).collect::<Vec<_>>(),vec!["Marker","Ground","Hills"]);
                for child in &group.children {
                    let texture=state.image_previews.get(&child.id).expect("group child texture absent").0.id();
                    assert!(capture.textures.get(&texture).is_some_and(|image|image.pixels().iter().any(|c|c.a()>0)));
                }
                // Retain the real source of the separately editable prop for
                // a subsequent Add media operation inside the opened group.
                (group.id.clone(),group.children[0].source.clone().unwrap())
            };
            let labels=capture.render(&mut app,false,vec![],None);
            let edit=labels.iter().find(|(label,_)|matches!(label.as_str(),"Edit group"|"Edit Group"|"Edit ›"|"✎ Edit Group"|"Edit\nGroup"))
                .unwrap_or_else(||panic!("No visible native Edit group action: {labels:?}")).1;
            capture.tap_pos(&mut app,edit);
            {
                let state=app.editor.as_mut().unwrap();
                assert_eq!(state.group_path,vec![group_id.clone()]);
                assert_eq!(state.active_layers().len(),3);
                // The same native media insertion used by the pack picker
                // must append a user prop inside the entered group.
                let prop=crate::media::Asset::from_url("User-added prop",&source).unwrap();
                let added=prop.insert(&capture.ctx,state).unwrap();
                assert_eq!(state.layers.len(),count+1);
                assert_eq!(state.active_layers().len(),4);
                assert_eq!(state.active_layers()[0].id,added);
                state.active_layers_mut()[0].position=[0.25,0.60];
                state.active_layers_mut()[0].scale=[0.08,0.14];
                state.sync_project().unwrap();
                let saved=crate::archive::read(&crate::archive::zip(&state.project).unwrap()).unwrap();
                let reopened=EditorState::new(saved,None);
                assert_eq!(reopened.layers[count].children.len(),4);
                assert_eq!(reopened.layers[count].children[0].name,"User-added prop");
                assert_eq!(reopened.layers[count].children[0].position,[0.25,0.60]);
            }
            let shot=out.as_ref().map(|p|p.join(format!("grouped-world-edit-props-{}.jpg",size.x as u32)));
            capture.render(&mut app,false,vec![],shot.as_deref());
            println!("Grouped ready world: native Add, enter and add prop passed at {}px",size.x);
        }
    });
}

#[test]
fn workspace_make_gif_from_real_pack_pngs() {
    let path=std::env::var_os("EXOMOTION_SONIC3_FIXTURE").map(PathBuf::from);
    let out=std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(PathBuf::from);
    if let Some(out)=&out {std::fs::create_dir_all(out).unwrap();}
    crate::server::with_temporary_library(|| {
        let row=if let Some(path)=path.as_ref() {
            crate::server::template_import_local_path(path).unwrap()
        } else {
            crate::server::seed_grouped_world_capture_pack().unwrap()
        };
        let id=row["id"].as_str().unwrap();
        crate::server::template_action("template_open",&json!({"id":id})).unwrap();
        let project:Project=serde_json::from_value(crate::server::test_mcp("project_get",json!({}))["structuredContent"].clone()).unwrap();
        for size in [Vec2::new(320.,640.),Vec2::new(360.,780.),Vec2::new(1280.,800.)] {
            let mut capture=Capture::new(size);
            let mut app=MotionApp::default();
            app.workspace_theme=theme::WorkspaceTheme::Exocore;
            app.theme_mode=if size.x<500. {theme::ThemeMode::Light} else {theme::ThemeMode::Dark};
            app.feed.reduced=true;
            app.apply_theme(&capture.ctx);
            let mut state=EditorState::new(project.clone(),None);
            let count=state.layers.len();
            state.tab=InspectorTab::Add;
            state.add_tab=state::AddSubTab::Packs;
            state.inspector_open=true;
            app.inspector_selection=state.selected_layer.clone();
            app.editor=Some(state);
            app.page=ProjectPage::Editor;
            capture.tap(&mut app,"Open pack");
            // The composer is deliberately disabled while the async verified
            // pack index is loading. Wait for real available cards before tap.
            capture.await_label(&mut app,"Add media");
            if size.x<500. {capture.tap(&mut app,"List");}
            // Real mixed packs may list pre-made GIFs first. Find still PNG
            // poses through the visible search just as an editor would scroll
            // or search to the still-image cards.
            if path.is_some() {
                capture.tap(&mut app,"Search resources…");
                capture.render(&mut app,false,vec![egui::Event::Text("png".into())],None);
            }
            capture.await_label(&mut app,"Select");
            let initial=out.as_ref().map(|p|p.join(format!("sprite-select-available-{}.jpg",size.x as u32)));
            capture.render(&mut app,false,vec![],initial.as_deref());
            // Top-level entry works, cancel returns to the normal card actions.
            capture.tap(&mut app,"Select frames · Make GIF");
            capture.await_label(&mut app,"0 frames selected");
            capture.tap(&mut app,"Cancel");
            capture.await_label(&mut app,"Select");
            // The new card action itself starts the sequence with exactly one
            // frame, without inserting the original still as a layer.
            capture.tap(&mut app,"Select");
            capture.await_label(&mut app,"1 frame selected");
            capture.tap(&mut app,"Filters");
            capture.await_label(&mut app,"Characters");
            capture.tap(&mut app,"Hide filters");
            capture.await_label(&mut app,"Select frame");
            assert_eq!(app.editor.as_ref().unwrap().layers.len(),count);
            let entered=out.as_ref().map(|p|p.join(format!("sprite-frame-picker-{}.jpg",size.x as u32)));
            let labels=capture.render(&mut app,false,vec![],entered.as_deref());
            println!("Visible selection controls at {}: {:?}",size.x,labels.iter().map(|(s,_)|s).collect::<Vec<_>>());
            capture.tap(&mut app,"Select frame");
            capture.await_label(&mut app,"2 frames selected");
            let shot=out.as_ref().map(|p|p.join(format!("sprite-frame-selection-{}.jpg",size.x as u32)));
            capture.render(&mut app,false,vec![],shot.as_deref());
            capture.tap(&mut app,"Review frame order / name");
            let review=out.as_ref().map(|p|p.join(format!("sprite-frame-review-{}.jpg",size.x as u32)));
            let review_labels=capture.render(&mut app,false,vec![],review.as_deref());
            assert!(review_labels.iter().any(|(label,_)|label=="Create GIF"),"Create GIF must remain visible in review at {}px",size.x);
            capture.tap(&mut app,"Hide frame order / name");
            capture.tap(&mut app,"Create GIF");
            for _ in 0..240 {
                capture.render(&mut app,false,vec![],None);
                if app.editor.as_ref().unwrap().layers.len()==count+1 {break;}
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let state=app.editor.as_ref().unwrap();
            assert_eq!(state.layers.len(),count+1);
            let layer=state.selected().unwrap();
            let source=layer.source.as_ref().unwrap();
            assert!(source.starts_with("data:image/gif;base64,"));
            use image::AnimationDecoder;
            let bytes=crate::media::raw(source.split_once(',').unwrap().1).unwrap();
            let gif=image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).unwrap().into_frames().collect_frames().unwrap();
            assert_eq!(gif.len(),2);
            assert_ne!(gif[0].buffer(),gif[1].buffer());
            let shot=out.as_ref().map(|p|p.join(format!("sprite-gif-created-{}.jpg",size.x as u32)));
            capture.render(&mut app,false,vec![],shot.as_deref());
        }
    });
}

#[test]
fn workspace_live_agent_presence_capture() {
    crate::server::with_temporary_library(||{
        let project=crate::server::test_mcp("project_create",json!({"title":"Collaborative workspace","width":960,"height":540,"fps":30}))["structuredContent"]["id"].as_str().unwrap().to_owned();
        // Build a small editable editorial composition with normal MCP
        // operations before the collaborators join. The overlay is not art.
        let add=|name:&str,kind:&str,text:&str,pos:[f32;2],scale:[f32;2],color:[u8;4]|{
            let layer=crate::server::test_mcp("layer_add",json!({"project_id":project,"kind":kind,"shape":"Rectangle","name":name,"text":text,"color":color,"start_frame":0,"end_frame":120}));
            assert_eq!(layer["isError"],false,"{layer}");
            let id=&layer["structuredContent"]["layer"]["id"];
            let result=crate::server::test_mcp("layer_update",json!({"project_id":project,"layer_id":id,"properties":{"position":pos,"scale":scale,"color":color}}));
            assert_eq!(result["isError"],false,"{result}");
        };
        add("Midnight background","shape","",[0.5,0.5],[1.,1.],[25,36,57,255]);
        add("Mint accent","shape","",[0.5,0.25],[0.54,0.035],[87,210,162,255]);
        add("Live workspace","text","LIVE WORKSPACE",[0.5,0.46],[0.8,0.24],[241,246,252,255]);
        add("Exocore session","text","EXOCORE / COLLABORATION",[0.5,0.68],[0.63,0.12],[100,180,240,255]);
        let before=crate::server::test_mcp("project_get",json!({}))["structuredContent"].clone();
        let mut tokens=Vec::new();
        for (name,x,y) in [("Director",0.26,0.25),("Motion designer",0.55,0.43),("Sound mixer",0.38,0.81),("Editor",0.67,0.66)] {
            let joined=crate::server::test_mcp("presence_join",json!({"name":name,"project_id":project}));
            let token=joined["structuredContent"]["presence_token"].as_str().unwrap();
            tokens.push(token.to_owned());
            let moved=crate::server::test_mcp("presence_move",json!({"presence_token":token,"project_id":project,"x":x,"y":y}));
            assert_eq!(moved["isError"],false);
        }
        let snapshot=crate::server::test_mcp("project_get",json!({}))["structuredContent"].clone();
        assert_eq!(snapshot,before,"presence must not alter project bytes");
        let p:Project=serde_json::from_value(snapshot).unwrap();
        let out=std::env::var_os("EXO_WORKSPACE_SCREENSHOTS").map(PathBuf::from);
        for size in [Vec2::new(360.,780.),Vec2::new(1280.,800.)] {
            let mut app=MotionApp::default();let mut capture=Capture::new(size);
            app.workspace_theme=theme::WorkspaceTheme::Exocore;
            app.theme_mode=theme::ThemeMode::Dark;
            app.apply_theme(&capture.ctx);
            app.page=ProjectPage::Editor;
            app.project_name=p.title.clone();
            app.editor=Some(EditorState::new(p.clone(),None));
            // Exercise Android's separate-process read-only view packet too.
            let bridge=crate::server::poll_view(json!({"presence_request":{},"editor":{"project_id":project},"busy":true})).unwrap();
            // The real stateless MCP setup above now correctly contributes
            // one shared (not a fifth named agent) cursor. Four explicit
            // collaborators remain individually identified and visible.
            let rows=bridge["presence"]["agents"].as_array().unwrap();
            assert_eq!(rows.len(),5);
            assert_eq!(rows.iter().filter(|r|r["identity"]=="session").count(),4);
            assert_eq!(rows.iter().filter(|r|r["identity"]=="shared_activity"&&r["name"]=="MCP shared · local").count(),1);
            crate::server::presence::sync_display(&bridge["presence"]);
            app.remote.reused_port=Some(20343);
            let shot=out.as_ref().map(|path|path.join(format!("live-agent-cursors-{}.jpg",size.x as u32)));
            for _ in 0..3{capture.render(&mut app,false,vec![],None);}
            let labels=capture.render(&mut app,false,vec![],shot.as_deref());
            for name in ["Director","Motion designer","Sound mixer","Editor"]{
                assert!(labels.iter().any(|(s,_)|s==name),"Missing visible cursor name {name}");
            }
            assert_eq!(app.editor.as_ref().unwrap().project.id,p.id);
        }
        assert_eq!(crate::server::test_mcp("project_get",json!({}))["structuredContent"],serde_json::to_value(&p).unwrap());
        for token in tokens{crate::server::test_mcp("presence_leave",json!({"presence_token":token}));}
    });
}

/// Record the actual portrait editor while independent MCP clients make real
/// layer changes. No painted/fake timeline, no manually animated cursors.
#[test]
fn workspace_live_multi_agent_recording() {
    let Some(out)=std::env::var_os("EXO_LIVE_RECORDING").map(PathBuf::from) else{return;};
    std::fs::create_dir_all(&out).unwrap();
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{atomic::{AtomicBool,AtomicUsize,Ordering},Arc},time::{Duration,Instant}};
    use tungstenite::{Message,WebSocket};
    fn http(port:u16,method:&str,body:&str,session:&str)->String {
        let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let session=if session.is_empty(){String::new()}else{format!("Mcp-Session-Id: {session}\r\n")};
        write!(stream,"{method} /mcp HTTP/1.1\r\nHost: localhost:{port}\r\n{session}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut reply=String::new(); stream.read_to_string(&mut reply).unwrap();reply
    }
    enum Agent { Ws(Box<WebSocket<TcpStream>>), Http(u16,String) }
    impl Agent {
        fn new(port:u16,name:&str,ws:bool)->Self{
            let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":name,"version":"qa"}}});
            if ws{
                let stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
                let (mut socket,_)=tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"),stream).unwrap();
                socket.send(Message::Text(init.to_string().into())).unwrap();
                let v:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
                assert_eq!(v["id"],1);Self::Ws(Box::new(socket))
            }else{
                let reply=http(port,"POST",&init.to_string(),"");
                let key=reply.lines().find_map(|l|l.strip_prefix("Mcp-Session-Id: ")).unwrap().to_owned();
                Self::Http(port,key)
            }
        }
        fn call(&mut self,name:&str,args:Value)->Value{
            let rpc=json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}});
            let raw=match self{
                Self::Ws(socket)=>{socket.send(Message::Text(rpc.to_string().into())).unwrap();socket.read().unwrap().into_text().unwrap().to_string()},
                Self::Http(port,key)=>http(*port,"POST",&rpc.to_string(),key).split_once("\r\n\r\n").unwrap().1.to_owned(),
            };
            let v:Value=serde_json::from_str(&raw).unwrap();assert_eq!(v["result"]["isError"],false,"{name}: {v}");
            v["result"]["structuredContent"].clone()
        }
        fn leave(self){match self{
            Self::Ws(mut socket)=>{let _=socket.close(None);},
            Self::Http(port,key)=>{let _=http(port,"DELETE","",&key);}
        }}
    }
    crate::server::with_temporary_library(||{
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let initial=crate::server::test_mcp("project_create",json!({"title":"ExoMotion / Live Studio","width":960,"height":540,"fps":30}));
        assert_eq!(initial["isError"],false);
        let project=initial["structuredContent"]["id"].as_str().unwrap().to_owned();
        let state=crate::server::snapshot(crate::server::active_project).unwrap();
        let smooth=std::env::var_os("EXO_SMOOTH_CAPTURE").is_some();
        let mut app=MotionApp::default();let mut capture=Capture::new(Vec2::new(428.,910.));
        app.workspace_theme=if smooth {theme::WorkspaceTheme::Classic}else{theme::WorkspaceTheme::Exocore};app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&capture.ctx);
        app.install_project(&capture.ctx,state,None,"Live collaborative edit");
        app.remote.reused_port=Some(port);
        if !smooth {crate::mobile::select_exocore_view(&capture.ctx,app.editor.as_mut().unwrap(),crate::mobile::ExocoreView::Timeline);}
        capture.render(&mut app,false,vec![],None);
        let all_roles=[
            ("Director","shape","Midnight base","",[0.5,0.5],[1.,1.],[24,35,53,255]),
            ("Colorist","shape","Horizon","",[0.5,0.19],[0.82,0.025],[70,225,174,255]),
            ("Title","text","Heading","EXOMOTION",[0.5,0.39],[0.82,0.22],[241,247,255,255]),
            ("Designer","text","Subheading","LIVE COLLABORATION",[0.5,0.58],[0.70,0.13],[109,197,252,255]),
            ("Layout","shape","Status plate","",[0.5,0.81],[0.58,0.12],[41,64,86,255]),
            ("Motion","text","Status text","12 AGENTS / ONLINE",[0.5,0.81],[0.52,0.08],[126,233,185,255]),
            ("VFX","shape","Left marker","",[0.10,0.32],[0.025,0.09],[231,136,189,255]),
            ("Graphics","shape","Right marker","",[0.90,0.32],[0.025,0.09],[250,193,83,255]),
            ("Camera","shape","Lower rail","",[0.5,0.94],[0.82,0.018],[130,151,191,255]),
            ("Editor","shape","Segment A","",[0.27,0.69],[0.12,0.024],[86,210,162,255]),
            ("Timing","shape","Segment B","",[0.50,0.69],[0.12,0.024],[96,165,250,255]),
            ("Producer","shape","Segment C","",[0.73,0.69],[0.12,0.024],[238,122,183,255]),
        ];
        let roles=&all_roles[..if smooth {5}else{12}];
        let expected=roles.len()*3-1;
        if smooth {capture.deferred=Some(Vec::new());}
        let done=Arc::new(AtomicBool::new(false));let joined=Arc::new(AtomicUsize::new(0));let commits=Arc::new(AtomicUsize::new(0));
        let origin=Instant::now(); let mut frame_times=Vec::new();let mut max_visible=0;let mut max_layers=0;
        std::thread::scope(|scope|{
            for (index,(role,kind,label,text,pos,scale,color)) in roles.iter().copied().enumerate(){
                let done=done.clone();let joined=joined.clone();let commits=commits.clone();let project=project.clone();
                scope.spawn(move||{
                    let mut client=Agent::new(port,role,index%2==0);
                    client.call("presence_join",json!({"name":role,"project_id":project}));
                    joined.fetch_add(1,Ordering::Relaxed);
                    // Deliberately stagger actual edits; all independent sessions
                    // stay connected across the entire capture.
                    let at=origin+Duration::from_millis(1200+index as u64*620);
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    let args=json!({"project_id":project,"kind":kind,"shape":"Rectangle","name":label,"text":text,"color":color,"start_frame":0,"end_frame":240});
                    let layer=client.call("layer_add",args);
                    commits.fetch_add(1,Ordering::Relaxed);
                    let id=&layer["layer"]["id"];
                    std::thread::sleep(Duration::from_millis(140));
                    client.call("layer_update",json!({"project_id":project,"layer_id":id,"properties":{"position":pos,"scale":scale,"color":color}}));
                    commits.fetch_add(1,Ordering::Relaxed);
                    // Apply a second genuine transform change later; it drives
                    // the cursor using the actual layer position, not animation scripts.
                    if index>0{
                        std::thread::sleep(Duration::from_millis(1900));
                        let shift=if index%2==0{0.018}else{-0.018};
                        client.call("layer_update",json!({"project_id":project,"layer_id":id,"properties":{"position":[pos[0]+shift,pos[1]]}}));
                        commits.fetch_add(1,Ordering::Relaxed);
                    }
                    if smooth {
                        // Actual MCP cursor moves in rapid succession exercise
                        // velocity-preserving retargets, not fake recorded motion.
                        for j in 0..8 {
                            let x=0.18+0.12*((index+j)%5) as f32;
                            let y=0.26+0.105*((index+2*j)%5) as f32;
                            client.call("presence_move",json!({"project_id":project,"x":x,"y":y,"action":"Refining layout"}));
                            std::thread::sleep(Duration::from_millis(90));
                        }
                    }
                    while !done.load(Ordering::Acquire) && origin.elapsed()<Duration::from_secs(22){std::thread::sleep(Duration::from_millis(50));}
                    client.leave();
                });
            }
            // Real application poll function: handles server wake/bridge
            // replies, fetches actual saved project, and refreshes native UI.
            let hz=if smooth {60.}else{18.};
            let record_for=if smooth {8}else{13};
            let mut last=Instant::now();
            while origin.elapsed()<Duration::from_secs(record_for) || (commits.load(Ordering::Relaxed)<expected && origin.elapsed()<Duration::from_secs(20)) {
                let now=Instant::now();
                capture.frame_dt=now.saturating_duration_since(last).as_secs_f32().clamp(0.001,0.2);
                last=now;
                app.poll_view(&capture.ctx);
                let index=frame_times.len()+1;
                let file=out.join(format!("frame-{index:04}.jpg"));
                frame_times.push(origin.elapsed().as_secs_f64());
                let labels=capture.render(&mut app,false,vec![],Some(&file));
                max_visible=max_visible.max(roles.iter().filter(|role|labels.iter().any(|(s,_)|s==role.0)).count());
                max_layers=max_layers.max(app.editor.as_ref().map_or(0,|s|s.layers.len()));
                let next=origin+Duration::from_secs_f64(index as f64/hz);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            done.store(true,Ordering::Release);
        });
        let elapsed=origin.elapsed().as_secs_f64();
        capture.flush_deferred();
        let mut list=String::new();
        for (i,t) in frame_times.iter().enumerate(){
            let duration=frame_times.get(i+1).copied().unwrap_or(elapsed)-t;
            list.push_str(&format!("file 'frame-{:04}.jpg'\nduration {:.6}\n",i+1,duration.max(0.001)));
        }
        list.push_str(&format!("file 'frame-{:04}.jpg'\n",frame_times.len()));
        std::fs::write(out.join("frames.ffconcat"),format!("ffconcat version 1.0\n{list}")).unwrap();
        let final_project=crate::server::active_project().unwrap();
        let final_count=final_project.metadata["exoalign.editor.layers"].as_array().unwrap().len();
        let report=json!({"connected_clients":joined.load(Ordering::Relaxed),"websocket_clients":roles.len().div_ceil(2),"http_clients":roles.len()/2,
            "real_edit_operations":commits.load(Ordering::Relaxed),"max_visible_named_cursors":max_visible,"max_native_visible_layers":max_layers,
            "saved_layers":final_count,"capture_frames":frame_times.len(),"wall_clock_seconds":elapsed,
            "captured_fps":frame_times.len() as f64/elapsed,
            "target_fps":if smooth{60}else{18},"mode":if smooth{"Classic mobile / real MCP / deferred raster"}else{"native mobile portrait / real view bridge"}});
        std::fs::write(out.join("report.json"),report.to_string()).unwrap();
        println!("LIVE RECORDING {report}");
        assert_eq!(joined.load(Ordering::Relaxed),roles.len());
        assert_eq!(commits.load(Ordering::Relaxed),expected);
        assert_eq!(final_count,roles.len());assert!(max_layers>=roles.len(),"Native UI did not receive live layers");
        assert_eq!(max_visible,5,"Display exactly five while all twelve clients remain connected");
        drop(server);
    });
}

/// Private references are passed only to this local native harness. CI never
/// receives the owner's product photos. Every composition operation uses MCP.
#[test]
fn workspace_five_agent_milkshake_promo(){
    let Some(out)=std::env::var_os("EXO_PROMO_RECORDING").map(PathBuf::from)else{return;};
    let ube=PathBuf::from(std::env::var_os("EXO_PROMO_UBE").expect("Ube reference required"));
    let matcha=PathBuf::from(std::env::var_os("EXO_PROMO_MATCHA").expect("Matcha reference required"));
    std::fs::create_dir_all(&out).unwrap();
    let frames=out.join("frames");std::fs::create_dir_all(&frames).unwrap();
    use base64::{Engine,engine::general_purpose::STANDARD};
    use std::{io::{Read,Write},net::{TcpListener,TcpStream},sync::{atomic::{AtomicBool,AtomicUsize,Ordering},Arc},time::{Duration,Instant}};
    use tungstenite::{Message,WebSocket};
    fn http(port:u16,method:&str,body:&str,session:&str)->String {
        let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let session=if session.is_empty(){String::new()}else{format!("Mcp-Session-Id: {session}\r\n")};
        write!(stream,"{method} /mcp HTTP/1.1\r\nHost: localhost:{port}\r\n{session}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut reply=String::new(); stream.read_to_string(&mut reply).unwrap();reply
    }
    enum Agent { Ws(Box<WebSocket<TcpStream>>), Http(u16,String) }
    impl Agent {
        fn new(port:u16,name:&str,ws:bool)->Self{
            let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":name,"version":"qa"}}});
            if ws{
                let stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
                let (mut socket,_)=tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"),stream).unwrap();
                socket.send(Message::Text(init.to_string().into())).unwrap();
                let v:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
                assert_eq!(v["id"],1);Self::Ws(Box::new(socket))
            }else{
                let reply=http(port,"POST",&init.to_string(),"");
                let key=reply.lines().find_map(|l|l.strip_prefix("Mcp-Session-Id: ")).unwrap().to_owned();
                Self::Http(port,key)
            }
        }
        fn call(&mut self,name:&str,args:Value)->Value{
            let rpc=json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}});
            let raw=match self{
                Self::Ws(socket)=>{socket.send(Message::Text(rpc.to_string().into())).unwrap();socket.read().unwrap().into_text().unwrap().to_string()},
                Self::Http(port,key)=>http(*port,"POST",&rpc.to_string(),key).split_once("\r\n\r\n").unwrap().1.to_owned(),
            };
            let v:Value=serde_json::from_str(&raw).unwrap();assert_eq!(v["result"]["isError"],false,"{name}: {v}");
            v["result"]["structuredContent"].clone()
        }
        fn leave(self){match self{
            Self::Ws(mut socket)=>{let _=socket.close(None);},
            Self::Http(port,key)=>{let _=http(port,"DELETE","",&key);}
        }}
    }

    fn tool(name:&str,args:Value)->Value{
        let r=crate::server::test_mcp(name,args);
        assert_eq!(r["isError"],false,"{name}: {}",r["content"][0]["text"]);r["structuredContent"].clone()
    }
    fn cutout(path:&Path,label:&str,points:&[[f32;2]],out:&Path)->String{
        let raw=std::fs::read(path).unwrap();
        let image=image::load_from_memory(&raw).unwrap();
        let w=image.width() as f32;let h=image.height() as f32;
        let project=tool("project_create",json!({"title":format!("Native cutout / {label}"),"width":720,"height":1280,"fps":24}))["id"].as_str().unwrap().to_owned();
        let url=format!("data:image/jpeg;base64,{}",STANDARD.encode(raw));
        let id=tool("image_add",json!({"project_id":project,"name":label,"data_url":url}))["layer_id"].clone();
        let outline=points.iter().map(|v|[v[0]/w,v[1]/h]).collect::<Vec<_>>();
        let cut=tool("image_remove_background",json!({"project_id":project,"layer_id":id,"outline":outline}));
        let layer=tool("layer_get",json!({"project_id":project,"layer_id":cut["layer_id"]}));
        let data=STANDARD.decode(layer["source"].as_str().unwrap().split_once(',').unwrap().1).unwrap();
        let mut rgba=image::load_from_memory(&data).unwrap().into_rgba8();
        let (mut minx,mut miny,mut maxx,mut maxy)=(rgba.width(),rgba.height(),0,0);
        for (x,y,p) in rgba.enumerate_pixels(){if p[3]>24{minx=minx.min(x);miny=miny.min(y);maxx=maxx.max(x);maxy=maxy.max(y);}}
        assert!(maxx>minx&&maxy>miny,"Native cutout was empty");
        let part=image::imageops::crop(&mut rgba,minx,miny,maxx-minx+1,maxy-miny+1).to_image();
        part.save(out.join(format!("{label}-isolated.png"))).unwrap();
        let mut bytes=std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(part).write_to(&mut bytes,image::ImageFormat::Png).unwrap();
        format!("data:image/png;base64,{}",STANDARD.encode(bytes.into_inner()))
    }

    fn add(c:&mut Agent,p:&str,kind:&str,name:&str,txt:&str,color:[u8;4],span:[u64;2])->String{
        c.call("layer_add",json!({"project_id":p,"kind":kind,"name":name,"shape":"Rectangle","text":txt,"color":color,"start_frame":span[0],"end_frame":span[1]}))["layer"]["id"].as_str().unwrap().to_owned()
    }
    fn update(c:&mut Agent,p:&str,id:&str,props:Value){
        c.call("layer_update",json!({"project_id":p,"layer_id":id,"properties":props}));
    }
    fn nap(){std::thread::sleep(Duration::from_millis(190));}
    fn gradient(c:&mut Agent,p:&str,name:&str,a:[u8;4],b:[u8;4],span:[u64;2]){
        let id=add(c,p,"shape",name,"",a,span);nap();
        update(c,p,&id,json!({"position":[0.5,0.5],"scale":[1.,1.],"fill_mode":"gradient","gradient_angle":125.,"gradient_stops":[{"position":0.,"color":a},{"position":100.,"color":b}]}));nap();
    }
    fn shape(c:&mut Agent,p:&str,name:&str,color:[u8;4],position:[f32;2],scale:[f32;2],span:[u64;2])->String{
        let id=add(c,p,"shape",name,"",color,span);nap();
        update(c,p,&id,json!({"position":position,"scale":scale}));nap();id
    }
    fn text_layer(c:&mut Agent,p:&str,name:&str,label:&str,color:[u8;4],pos:[f32;2],scale:[f32;2],span:[u64;2],bold:bool)->String{
        let id=add(c,p,"text",name,label,color,span);nap();
        let s=span[0] as f32/24.;
        update(c,p,&id,json!({"position":pos,"scale":scale,"text_style":{"face":if bold{"bold"}else{"regular"},"italic":false,"alignment":"center"},
            "opacity_keyframes":[{"time_sec":s,"opacity":0.,"curve":{"Cubic":[0.20,0.10,0.20,1.0]}},{"time_sec":s+0.42,"opacity":1.}]}));nap();id
    }
    fn photo_layer(c:&mut Agent,p:&str,name:&str,url:&str,pos:[f32;2],scale:[f32;2],span:[u64;2],tilt:f32)->String{
        let r=c.call("image_add",json!({"project_id":p,"name":name,"data_url":url}));
        let id=r["layer_id"].as_str().unwrap().to_owned();nap();
        let layer=c.call("layer_get",json!({"project_id":p,"layer_id":id}));
        let shape=layer["shape"].as_str().unwrap_or("Rectangle");
        let s=span[0] as f32/24.;let e=span[1] as f32/24.;
        let key=|time:f32,position:[f32;2],size:[f32;2],rotation:f32|json!({"channel":"all","curve":{"Cubic":[0.18,0.72,0.22,1.0]},"time_sec":time,"shape":shape,"position":position,"z":0.,"scale":size,"rotation":rotation,"skew_x":0.,"skew_y":0.,"aspect_lock":false});
        update(c,p,&id,json!({"start_sec":s,"end_sec":e,"position":pos,"scale":scale,"rotation":0.,
            "transform_keyframes":[key(s,[pos[0]+tilt*0.006,pos[1]+0.18],[scale[0]*0.85,scale[1]*0.85],tilt),key(s+0.75,pos,scale,0.),key((e-0.06).max(s+0.76),[pos[0],pos[1]-0.025],scale,0.)],
            "opacity_keyframes":[{"time_sec":s,"opacity":0.},{"time_sec":s+0.43,"opacity":1.}]}));nap();id
    }
    fn download(p:&str,format:&str,path:&Path){
        let args=if format=="zip"{json!({"project_id":p,"format":format})}else{json!({"project_id":p,"format":format,"width":720,"chroma":"420"})};
        let job=tool("project_export",args);
        let id=&job["id"];let start=Instant::now();
        let size=loop{let status=tool("export_status",json!({"id":id}));
            if status["progress"]==100{break status["bytes"].as_u64().unwrap();}
            assert!(start.elapsed()<Duration::from_secs(220),"{format} export timed out {status}");
            std::thread::sleep(Duration::from_millis(100));
        };
        let mut buf=Vec::new();
        loop{let r=tool("export_download",json!({"id":id,"offset":buf.len(),"length":262144}));
            buf.extend(STANDARD.decode(r["data_base64"].as_str().unwrap()).unwrap());if r["eof"]==true{break;}}
        assert_eq!(buf.len() as u64,size);std::fs::write(path,buf).unwrap();
    }
    crate::server::with_temporary_library(||{
        // Exact, owner-supplied originals, with hand-reviewed native polygon
        // cutouts. No external asset download or baked banner.
        let ube_url=cutout(&ube,"Ube", &[[90.,280.],[104.,243.],[118.,218.],[127.,191.],[153.,174.],[149.,143.],[135.,31.],[133.,25.],[171.,18.],[182.,68.],[197.,160.],[219.,128.],[236.,101.],[248.,87.],[258.,69.],[281.,58.],[299.,56.],[319.,66.],[340.,77.],[357.,94.],[382.,115.],[405.,142.],[419.,168.],[432.,205.],[440.,236.],[451.,254.],[454.,282.],[445.,315.],[437.,371.],[428.,449.],[411.,541.],[392.,618.],[130.,618.],[116.,551.],[108.,450.],[98.,360.],[92.,318.]],&out);
        let matcha_url=cutout(&matcha,"Matcha",&[[166.,265.],[176.,235.],[198.,214.],[226.,202.],[268.,198.],[310.,202.],[341.,219.],[355.,239.],[365.,269.],[370.,290.],[369.,306.],[352.,312.],[342.,365.],[327.,444.],[313.,516.],[308.,529.],[285.,536.],[251.,538.],[219.,534.],[204.,525.],[195.,502.],[186.,444.],[179.,375.],[172.,312.],[166.,303.]],&out);
        let p=tool("project_create",json!({"title":"Milkshake Minishop × ExoShop","width":720,"height":1280,"fps":24}))["id"].as_str().unwrap().to_owned();
        tool("project_settings",json!({"project_id":p,"duration_frames":216}));
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let mut app=MotionApp::default();let mut capture=Capture::new(Vec2::new(428.,910.));
        app.workspace_theme=theme::WorkspaceTheme::Classic;app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&capture.ctx);
        app.install_project(&capture.ctx,crate::server::snapshot(crate::server::active_project).unwrap(),None,"Five-agent live production");
        app.remote.reused_port=Some(port);
        if let Some(s)=&mut app.editor {s.show_grid=false;s.inspector_open=false;}
        capture.render(&mut app,false,vec![],None);
        let done=Arc::new(AtomicBool::new(false));let editing=Arc::new(AtomicBool::new(true));
        let edit_count=Arc::new(AtomicUsize::new(0));let origin=Instant::now();
        let mut frame_times=Vec::new();let mut max_visible=0usize;let mut max_layers=0usize;
        let roles=["Director","Ube artist","Matcha artist","Typography","Editor"];
        let mut timing_report=None;
        std::thread::scope(|scope|{
            let worker_done=done.clone();let worker_editing=editing.clone();let worker_count=edit_count.clone();let p=p.clone();
            let worker=scope.spawn(move||{
                let mut agents=roles.iter().enumerate().map(|(i,role)|{
                    let mut c=Agent::new(port,role,i%2==0);
                    c.call("presence_join",json!({"name":role,"project_id":p}));c
                }).collect::<Vec<_>>();
                let plum=[47,25,76,255];let cream=[255,244,215,255];let mint=[218,240,166,255];let deep=[23,53,47,255];
                // Work on each shot in chronological order, making scene
                // layers and product moves individually in the real timeline.
                gradient(&mut agents[0],&p,"01 / Ube gradient",plum,[112,68,162,255],[0,72]);
                shape(&mut agents[0],&p,"01 / frosted accent",[181,139,233,100],[0.5,0.59],[0.98,0.46],[0,72]);
                photo_layer(&mut agents[1],&p,"01 / Original ube cutout",&ube_url,[0.5,0.63],[0.70,0.60],[0,72],-7.);
                text_layer(&mut agents[3],&p,"01 / Flavor headline","UBE",cream,[0.5,0.19],[2.6,0.32],[0,72],true);
                text_layer(&mut agents[3],&p,"01 / Flavor description","CREAMY • PURPLE • CHILLED",cream,[0.5,0.30],[0.89,0.045],[0,72],false);
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":72}));nap();
                gradient(&mut agents[0],&p,"02 / Matcha gradient",deep,[111,148,64,255],[72,144]);
                shape(&mut agents[0],&p,"02 / frosted accent",[206,242,154,110],[0.5,0.60],[0.96,0.45],[72,144]);
                photo_layer(&mut agents[2],&p,"02 / Original matcha cutout",&matcha_url,[0.5,0.61],[0.69,0.58],[72,144],7.);
                text_layer(&mut agents[3],&p,"02 / Flavor headline","MATCHA",mint,[0.5,0.19],[2.25,0.29],[72,144],true);
                text_layer(&mut agents[3],&p,"02 / Flavor description","EARTHY • CREAMY • COOL",cream,[0.5,0.29],[0.88,0.045],[72,144],false);
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":144}));nap();
                gradient(&mut agents[0],&p,"03 / Signature gradient",[55,35,81,255],[33,67,53,255],[144,216]);
                photo_layer(&mut agents[1],&p,"03 / Ube hero",&ube_url,[0.27,0.60],[0.48,0.46],[144,216],-9.);
                photo_layer(&mut agents[2],&p,"03 / Matcha hero",&matcha_url,[0.73,0.61],[0.45,0.45],[144,216],8.);
                text_layer(&mut agents[3],&p,"03 / Main title","MILKSHAKE",cream,[0.5,0.23],[1.65,0.25],[144,216],true);
                text_layer(&mut agents[3],&p,"03 / CTA","CHOOSE YOUR FLAVOR",mint,[0.5,0.88],[0.90,0.06],[144,216],true);
                // Brand and bottom stripe stay independently editable across
                // scenes. Split then trim shorter/longer and cut/paste.
                text_layer(&mut agents[3],&p,"Brand / collaboration","MILKSHAKE MINISHOP × EXOSHOP",cream,[0.5,0.065],[1.5,0.058],[0,216],true);
                let rule=shape(&mut agents[4],&p,"Timing / brand rule",mint,[0.5,0.10],[0.82,0.006],[0,216]);
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":72}));std::thread::sleep(Duration::from_millis(450));
                let split=agents[4].call("layer_split",json!({"project_id":p,"layer_id":rule,"frame":72}));
                let left=split["left"]["id"].as_str().unwrap().to_owned();let middle=split["right"]["id"].as_str().unwrap().to_owned();
                std::thread::sleep(Duration::from_millis(700));
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":144}));nap();
                let split2=agents[4].call("layer_split",json!({"project_id":p,"layer_id":middle,"frame":144}));
                let right=split2["right"]["id"].as_str().unwrap().to_owned();
                std::thread::sleep(Duration::from_millis(700));
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":120}));nap();
                let shorter=agents[4].call("layer_trim",json!({"project_id":p,"layer_id":middle,"action":"trim_end","frame":120}));
                std::thread::sleep(Duration::from_millis(800));
                let longer=agents[4].call("layer_trim",json!({"project_id":p,"layer_id":middle,"action":"trim_end","frame":144}));
                std::thread::sleep(Duration::from_millis(700));
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":76}));nap();
                let cut=agents[4].call("layer_cut",json!({"project_id":p,"layer_ids":[middle],"frame":76}));
                std::thread::sleep(Duration::from_millis(800));
                agents[4].call("layer_cut",json!({"project_id":p,"layer_ids":[middle],"frame":72}));
                std::thread::sleep(Duration::from_millis(700));
                assert_eq!(shorter["end_frame"],120);assert_eq!(longer["end_frame"],144);
                // Restore playback start using actual MCP, then let the native
                // editor play the composition while all five agents remain.
                agents[4].call("timeline_set_playhead",json!({"project_id":p,"frame":0}));nap();
                worker_count.store(1,Ordering::Release);
                worker_editing.store(false,Ordering::Release);
                while !worker_done.load(Ordering::Acquire)&&origin.elapsed()<Duration::from_secs(100){std::thread::sleep(Duration::from_millis(50));}
                for c in agents{c.leave();}
                json!({"split_left":left,"split_middle":middle,"split_right":right,"trim_short":shorter,"trim_long":longer,"cut":cut})
            });
            let mut playback_start=None;let mut last=Instant::now();
            loop{
                let now=Instant::now();app.poll_view(&capture.ctx);
                if !editing.load(Ordering::Acquire)&&playback_start.is_none(){
                    if let Some(s)=&mut app.editor{s.seek(0.);s.inspector_open=false;s.toggle_playback();}
                    playback_start=Some(now);
                }
                capture.frame_dt=now.saturating_duration_since(last).as_secs_f32().clamp(0.001,0.2);last=now;
                let index=frame_times.len()+1;let file=frames.join(format!("frame-{index:04}.jpg"));
                frame_times.push(origin.elapsed().as_secs_f64());
                let labels=capture.render(&mut app,false,vec![],Some(&file));
                max_visible=max_visible.max(roles.iter().filter(|role|labels.iter().any(|(s,_)|s==*role)).count());
                max_layers=max_layers.max(app.editor.as_ref().map_or(0,|s|s.layers.len()));
                if playback_start.is_some_and(|t|t.elapsed()>Duration::from_secs(10)) || origin.elapsed()>Duration::from_secs(85){break;}
                std::thread::sleep(Duration::from_millis(12));
            }
            done.store(true,Ordering::Release);
            timing_report=Some(worker.join().unwrap());
        });
        let elapsed=origin.elapsed().as_secs_f64();
        let mut list=String::new();
        for (i,t) in frame_times.iter().enumerate(){let duration=frame_times.get(i+1).copied().unwrap_or(elapsed)-t;
            list.push_str(&format!("file 'frame-{:04}.jpg'\nduration {:.6}\n",i+1,duration.max(0.001)));}
        list.push_str(&format!("file 'frame-{:04}.jpg'\n",frame_times.len()));
        std::fs::write(frames.join("frames.ffconcat"),format!("ffconcat version 1.0\n{list}")).unwrap();
        let snapshot=crate::server::active_project().unwrap();
        let total=snapshot.metadata["exoalign.editor.layers"].as_array().unwrap().len();
        assert_eq!(edit_count.load(Ordering::Acquire),1,"Editing did not finish");
        assert_eq!(max_visible,5);assert!(total>=17);assert!(max_layers>=17);
        let report=json!({"role_sessions":5,"max_visible_cursors":max_visible,"max_native_layers":max_layers,"saved_layers":total,"actual_timing":timing_report,"frames":frame_times.len(),"wall_clock_seconds":elapsed,"duration_frames":snapshot.duration_frames,"theme":"Classic native mobile","product_assets":"native guided cutouts of exact owner photos"});
        std::fs::write(out.join("report.json"),report.to_string()).unwrap();println!("PROMO RECORDING {report}");
        download(&p,"mp4",&out.join("Milkshake-Minishop-x-ExoShop.mp4"));
        download(&p,"zip",&out.join("Milkshake-Minishop-x-ExoShop-editable.zip"));
        drop(server);
    });
}

#[test]
fn workspace_editor_fox_native_capture(){
    crate::server::with_temporary_library(||{
        let result=crate::server::test_mcp("project_create",json!({"title":"ExoMotion Fox Studio","width":960,"height":540,"fps":30}));
        let project=result["structuredContent"]["id"].as_str().unwrap().to_owned();
        for (name,kind,text,position,scale,color) in [
            ("Background","shape","",[0.5,0.5],[1.,1.],[18,36,29,255]),
            ("Title","text","FOX STUDIO",[0.5,0.40],[0.78,0.22],[218,245,166,255]),
            ("Subtitle","text","EXOMOTION / LIVE WORKSPACE",[0.5,0.63],[0.75,0.09],[164,211,172,255])
        ] {
            let added=crate::server::test_mcp("layer_add",json!({"project_id":project,"kind":kind,"shape":"Rectangle","name":name,"text":text,"color":color,"start_frame":0,"end_frame":120}));
            assert_eq!(added["isError"],false);
            let id=&added["structuredContent"]["layer"]["id"];
            let edited=crate::server::test_mcp("layer_update",json!({"project_id":project,"layer_id":id,"properties":{"position":position,"scale":scale,"color":color}}));
            assert_eq!(edited["isError"],false);
        }
        let (p,_)=crate::server::snapshot(crate::server::active_project).unwrap();
        // Use actual independent HTTP and WS connections, not a synthetic UI status.
        use std::{io::{Read,Write},net::{TcpListener,TcpStream},time::Duration};
        use tungstenite::Message;
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let (mut socket,_)=tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"),stream).unwrap();
        let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":"Fox QA WS","version":"test"}}});
        socket.send(Message::Text(init.to_string().into())).unwrap();
        let _:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
        let http=|body:&str,session:&str|{
            let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            write!(stream,"POST /mcp HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\n{session}Content-Length: {}\r\n\r\n{body}",body.len()).unwrap();
            let mut text=String::new();stream.read_to_string(&mut text).unwrap();text
        };
        let http_init=http(&init.to_string(),"");
        let header=http_init.lines().find(|l|l.starts_with("Mcp-Session-Id: ")).unwrap();
        let session=format!("{header}\r\n");
        // Give the two actual sessions stable distinct cursor identities.
        let join=|id,name|json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"presence_join","arguments":{"project_id":project,"name":name}}});
        socket.send(Message::Text(join(101,"WS artist").to_string().into())).unwrap();
        let joined:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
        assert_eq!(joined["result"]["isError"],false);
        let joined:Value=serde_json::from_str(http(&join(102,"HTTP editor").to_string(),&session).split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(joined["result"]["isError"],false);
        crate::server::presence::set_visible(true).unwrap();
        let out=std::env::var_os("EXO_FOX_CAPTURE").map(PathBuf::from);
        if let Some(dir)=&out{std::fs::create_dir_all(dir).unwrap();}
        crate::server::pet::set_visible(true).unwrap();
        for size in [Vec2::new(390.,844.),Vec2::new(1280.,800.)]{
            let mut app=MotionApp::default();let mut capture=Capture::new(size);
            app.workspace_theme=theme::WorkspaceTheme::Exocore;app.theme_mode=theme::ThemeMode::Dark;
            app.apply_theme(&capture.ctx);
            app.page=ProjectPage::Editor;app.project_name="ExoMotion Fox Studio".into();
            app.editor=Some(EditorState::new(p.clone(),None));
            let states=[("thinking","Reviewing the layers","FOX · THINKING"),("idea","Found a motion idea","FOX · IDEA"),("coding","Writing effect code","FOX · CODING"),("editing","Adjusting native layers","FOX · EDITING"),("rendering","Reviewing the render","FOX · RENDERING"),("done","Verified preview and timeline","FOX · DONE"),("sleeping","Resting until the next edit","FOX · ASLEEP")];
            if size.x<500. && out.is_some(){capture.deferred=Some(Vec::new());capture.frame_dt=1./30.;}
            let mut frame_number=0;
            for (index,(phase,message,label)) in states.into_iter().enumerate(){
                let rpc=json!({"jsonrpc":"2.0","id":2+index,"method":"tools/call","params":{"name":"pet_update","arguments":{"project_id":project,"phase":phase,"message":message}}});
                let response=if index%2==0||matches!(phase,"done"|"sleeping"){
                    socket.send(Message::Text(rpc.to_string().into())).unwrap();
                    socket.read().unwrap().into_text().unwrap().to_string()
                }else{http(&rpc.to_string(),&session).split_once("\r\n\r\n").unwrap().1.to_owned()};
                let update:Value=serde_json::from_str(&response).unwrap();
                assert_eq!(update["result"]["isError"],false,"{update}");
                assert_eq!(update["result"]["structuredContent"]["phase"],phase);
                capture.render(&mut app,false,vec![],None); // establish movable Area geometry
                let labels=capture.render(&mut app,false,vec![],None);
                assert!(labels.iter().any(|(s,_)|s==label),"pet state missing: {label}");
                let shot=out.as_ref().map(|d|d.join(format!("fox-{}-{}.jpg",size.x as u32,phase)));
                if size.x<500. && capture.deferred.is_some(){
                    for _ in 0..30{
                        let path=out.as_ref().unwrap().join(format!("fox-frame-{frame_number:04}.jpg"));
                        capture.render(&mut app,false,vec![],Some(&path));frame_number+=1;
                    }
                }
                capture.render(&mut app,false,vec![],shot.as_deref());
            }
            // A real local pointer gesture wakes the sleeping companion. The
            // click lives in a quiet margin and never becomes a project edit.
            let pos=egui::Pos2::new(5.,size.y*0.82);
            let watch=out.as_ref().map(|d|d.join(format!("fox-{}-watching.jpg",size.x as u32)));
            let labels=capture.render(&mut app,false,vec![egui::Event::PointerMoved(pos),
                egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,modifiers:egui::Modifiers::NONE}],watch.as_deref());
            assert!(labels.iter().any(|(s,_)|s=="FOX · WATCHING"),"Fox should notice local interaction");
            capture.render(&mut app,false,vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:false,modifiers:egui::Modifiers::NONE}],None);
            if size.x<500. && capture.deferred.is_some(){
                for _ in 0..30{
                    let path=out.as_ref().unwrap().join(format!("fox-frame-{frame_number:04}.jpg"));
                    capture.render(&mut app,false,vec![],Some(&path));frame_number+=1;
                }
            }
            // Refresh both genuine MCP cursors immediately before the drag.
            socket.send(Message::Text(join(103,"WS artist").to_string().into())).unwrap();
            let _:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
            let _:Value=serde_json::from_str(http(&join(104,"HTTP editor").to_string(),&session).split_once("\r\n\r\n").unwrap().1).unwrap();
            let labels=capture.render(&mut app,false,vec![],None);
            let start=labels.iter().find(|(s,_)|s.starts_with("FOX · ")).expect("Fox visible before dragging").1;
            let target=start+Vec2::new(-100.,100.);
            let press=|pos,pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE};
            capture.render(&mut app,false,vec![egui::Event::PointerMoved(start),press(start,true)],None);
            for i in 1..=8{
                capture.render(&mut app,false,vec![egui::Event::PointerMoved(start.lerp(target,i as f32/8.))],None);
            }
            capture.render(&mut app,false,vec![press(target,false)],None);
            let shot=out.as_ref().map(|d|d.join(format!("fox-{}-drag-and-cursors.jpg",size.x as u32)));
            let labels=capture.render(&mut app,false,vec![],shot.as_deref());
            let end=labels.iter().find(|(s,_)|s.starts_with("FOX · ")).expect("Fox visible after dragging").1;
            assert!(end.distance(start)>60.,"pet did not move: {start:?} to {end:?}");
            assert!(labels.iter().any(|(s,_)|s=="WS artist"),"WS pointer disappeared");
            assert!(labels.iter().any(|(s,_)|s=="HTTP editor"),"HTTP pointer disappeared");
            assert!(crate::server::projects_dir().join(if size.x<620.{".fox-position-mobile"}else{".fox-position-desktop"}).is_file(),"Drag was not persisted");
            capture.flush_deferred();
            assert_eq!(app.editor.as_ref().unwrap().project.id,project);
        }
        let original=crate::server::test_mcp("project_get",json!({}))["structuredContent"].clone();
        assert_eq!(original,serde_json::to_value(p).unwrap(),"The fox must not mutate the project");
        crate::server::pet::set_visible(false).unwrap();
        assert!(!crate::server::pet::visible());
        crate::server::pet::set_visible(true).unwrap();
        socket.close(None).unwrap();drop(server);
    });
}

/// Visual regression: real local HTTP and WebSocket sessions update the same
/// open native 3D Studio through the production project/view sync bridge.
/// The native capture also checks that an unsaved draft is protected.
#[test]
fn workspace_editor_fox_3d_native_capture() {
    let Some(out)=std::env::var_os("EXO_FOX_3D_CAPTURE").map(PathBuf::from) else{return;};
    std::fs::create_dir_all(&out).unwrap();
    crate::server::with_temporary_library(||{
        use std::{io::{Read,Write},net::{TcpListener,TcpStream},time::{Duration,Instant}};
        use tungstenite::Message;
        let port=TcpListener::bind(("127.0.0.1",0)).unwrap().local_addr().unwrap().port();
        let server=crate::server::EmbeddedServer::start(port).unwrap();
        let stream=TcpStream::connect(("127.0.0.1",port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        let (mut socket,_)=tungstenite::client(format!("ws://127.0.0.1:{port}/mcp/ws"),stream).unwrap();
        let init=json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","clientInfo":{"name":"Native 3D QA","version":"test"}}});
        socket.send(Message::Text(init.to_string().into())).unwrap();
        let _:Value=serde_json::from_str(socket.read().unwrap().into_text().unwrap().as_str()).unwrap();
        let http=|body:&str,session:&str|{
            let mut stream=TcpStream::connect(("127.0.0.1",port)).unwrap();stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
            write!(stream,"POST /mcp HTTP/1.1\r\nHost: localhost:{port}\r\nContent-Type: application/json\r\n{session}Content-Length: {}\r\n\r\n{body}",body.len()).unwrap();
            let mut text=String::new();stream.read_to_string(&mut text).unwrap();text
        };
        let http_init=http(&init.to_string(),"");
        let header=http_init.lines().find(|l|l.starts_with("Mcp-Session-Id: ")).unwrap();
        let session=format!("{header}\r\n");
        let mut serial=2u64;
        let mut rpc=|ws:bool,name:&str,args:Value|{
            let req=json!({"jsonrpc":"2.0","id":serial,"method":"tools/call","params":{"name":name,"arguments":args}});
            serial+=1;
            let data=if ws{
                socket.send(Message::Text(req.to_string().into())).unwrap();
                socket.read().unwrap().into_text().unwrap().to_string()
            }else{http(&req.to_string(),&session).split_once("\r\n\r\n").unwrap().1.to_owned()};
            let response:Value=serde_json::from_str(&data).unwrap();
            assert_eq!(response["result"]["isError"],false,"{name}: {response}");
            response["result"]["structuredContent"].clone()
        };
        let p=rpc(true,"project_create",json!({"title":"Kitsu 3D Park","width":540,"height":540,"fps":30}));
        let project=p["id"].as_str().unwrap().to_owned();
        rpc(true,"presence_join",json!({"project_id":project,"name":"Scene artist · WS"}));
        rpc(false,"presence_join",json!({"project_id":project,"name":"Camera · HTTP"}));
        rpc(true,"pet_update",json!({"project_id":project,"phase":"editing","message":"Building the native park"}));
        let built=rpc(true,"scene3d_build",json!({"project_id":project,"preset":"park","name":"Kitsu Park","end_frame":120,"actions":[{"op":"camera","frame":0,"rotation":[-15,20,0],"lens":55}]}));
        assert_eq!(built["committed"],true);
        let layer=built["layer_id"].as_str().unwrap().to_owned();
        let first_triangles=built["stats"]["triangles"].as_u64().unwrap();

        crate::server::pet::set_visible(true).unwrap();
        crate::server::presence::set_visible(true).unwrap();
        let mut app=MotionApp::default();
        let mut capture=Capture::new(Vec2::new(390.,844.));
        app.workspace_theme=theme::WorkspaceTheme::Exocore;app.theme_mode=theme::ThemeMode::Dark;
        app.apply_theme(&capture.ctx);
        app.page=ProjectPage::Editor;
        app.project_name="Kitsu 3D Park".into();
        // Open exactly once, then exercise the real project/view sync path.
        let (p,doc)=crate::server::snapshot(crate::server::active_project).unwrap();
        let mut state=EditorState::new(p,None);
        state.select_siblings(vec![layer.clone()]).unwrap();
        crate::spatial::edit(&mut state);
        assert!(state.studio.is_some());
        app.editor=Some(state);
        app.remote.document=doc;app.session_sync_enabled=true;
        let sync=|app:&mut MotionApp,ctx:&egui::Context|{
            let report=json!({"revision":app.remote.revision,"sync":app.remote.sync,
                "document":app.remote.document,"editor":{"project_id":project},
                "separate_project":true,"busy":false});
            let reply=crate::server::poll_view(report).unwrap();
            app.receive_view(ctx,reply);
        };
        sync(&mut app,&capture.ctx);
        capture.render(&mut app,false,vec![],None);
        capture.render(&mut app,false,vec![],None);
        capture.deferred=Some(Vec::new());capture.frame_dt=1./30.;
        let start=Instant::now();let mut frame=0usize;let mut timings=Vec::new();
        let mut shots=Vec::new();
        let mut triangles=first_triangles;
        let mut arm=0usize;
        for phase in 0..4 {
            match phase {
                0=>{rpc(true,"pet_update",json!({"project_id":project,"phase":"editing","message":"Park geometry created"}));},
                1=>{
                    let result=rpc(false,"scene3d_build",json!({"project_id":project,"layer_id":layer,"preset":"bench","asset_name":"Garden bench","position":[0.35,0.0,0.22],"scale":0.65}));
                    assert_eq!(result["committed"],true);
                    let n=result["stats"]["triangles"].as_u64().unwrap();assert!(n>triangles);triangles=n;
                    sync(&mut app,&capture.ctx);
                    assert_eq!(app.editor.as_ref().unwrap().studio.as_ref().unwrap().mcp_geometry_stats()["triangles"],triangles,"live Studio bench was stale");
                    rpc(false,"pet_update",json!({"project_id":project,"phase":"editing","message":"Added editable garden bench"}));
                },
                2=>{
                    let result=rpc(true,"scene3d_build",json!({"project_id":project,"layer_id":layer,"preset":"person","asset_name":"Garden visitor","position":[-0.32,0.14,0.23],"scale":0.45}));
                    assert_eq!(result["committed"],true);
                    let n=result["stats"]["triangles"].as_u64().unwrap();assert!(n>triangles);triangles=n;
                    arm=result["parts"].as_array().unwrap().iter().find(|p|p["name"]=="Upper arm L").unwrap()["part"].as_u64().unwrap() as usize;
                    sync(&mut app,&capture.ctx);
                    assert_eq!(app.editor.as_ref().unwrap().studio.as_ref().unwrap().mcp_geometry_stats()["triangles"],triangles,"live Studio character was stale");
                    rpc(true,"pet_update",json!({"project_id":project,"phase":"idea","message":"Added a jointed visitor"}));
                },
                _=>{
                    let result=rpc(false,"scene3d_edit",json!({"project_id":project,"layer_id":layer,"actions":[{"op":"camera","frame":0,"rotation":[-25,-25,0],"lens":55},{"op":"transform","part":arm,"frame":0,"rotation":[25,0,-25]}]}));
                    assert_eq!(result["committed"],true);
                    sync(&mut app,&capture.ctx);
                    let (camera,joint)=app.editor.as_ref().unwrap().studio.as_ref().unwrap().mcp_test_pose(arm);
                    assert_eq!(&camera[..2],&[-25.,-25.],"live Studio camera was stale");
                    assert_eq!(joint,Some([25.,0.,-25.]),"live Studio joint was stale");
                    let checked=rpc(true,"scene3d_get",json!({"project_id":project,"layer_id":layer,"frame":0}));
                    assert_eq!(checked["stats"]["triangles"],triangles);
                    rpc(false,"pet_update",json!({"project_id":project,"phase":"done","message":"Verified native 3D scene"}));
                }
            }
            // The two pointers are actual MCP presence clients, not simulated
            // overlays. Both are visible while the real native Studio is open.
            for j in 0..36 {
                if j%9==0 {
                    let x=if j%18==0{0.25}else{0.48};
                    rpc(true,"presence_move",json!({"project_id":project,"x":x,"y":0.36+(phase as f32)*0.025,"action":"Checking geometry"}));
                    rpc(false,"presence_move",json!({"project_id":project,"x":0.75-x*0.25,"y":0.60-(phase as f32)*0.035,"action":"Camera review"}));
                }
                let time=Instant::now();
                let path=out.join(format!("studio-frame-{frame:04}.jpg"));
                let labels=capture.render(&mut app,false,vec![],Some(&path));
                assert!(app.editor.as_ref().unwrap().studio.is_some());
                if j==30 {
                    assert!(labels.iter().any(|(s,_)|s=="Scene artist · WS"),"WS cursor not visible in Studio");
                    assert!(labels.iter().any(|(s,_)|s=="Camera · HTTP"),"HTTP cursor not visible in Studio");
                    assert!(labels.iter().any(|(s,_)|s.starts_with("FOX · ")),"Kitsu missing from Studio");
                    shots.push((path,out.join(format!("studio-proof-{phase}.jpg"))));
                }
                timings.push(start.elapsed().as_secs_f64());frame+=1;
                std::thread::sleep(Duration::from_millis(33).saturating_sub(time.elapsed()));
            }
        }
        // Prove an unsaved human edit is not silently replaced by a remote write.
        app.editor.as_mut().unwrap().studio.as_mut().unwrap().mcp_test_local_edit();
        let later=rpc(true,"scene3d_build",json!({"project_id":project,"layer_id":layer,"preset":"crate","asset_name":"Later remote edit","scale":0.3}));
        assert_eq!(later["committed"],true);
        assert!(later["stats"]["triangles"].as_u64().unwrap()>triangles);
        sync(&mut app,&capture.ctx);
        let protected=app.editor.as_ref().unwrap().studio.as_ref().unwrap();
        assert_eq!(protected.mcp_geometry_stats()["triangles"],triangles,"unsaved local scene was replaced");
        assert!(!protected.mcp_follow_ready(),"local draft must defer remote refresh");
        capture.flush_deferred();
        for (from,to) in shots{std::fs::copy(from,to).unwrap();}
        let mut list=String::from("ffconcat version 1.0\n");
        for i in 0..frame {
            let dt=if i+1<frame{timings[i+1]-timings[i]}else{1./30.};
            list.push_str(&format!("file 'studio-frame-{i:04}.jpg'\nduration {:.6}\n",dt.max(0.001)));
        }
        list.push_str(&format!("file 'studio-frame-{:04}.jpg'\n",frame-1));
        std::fs::write(out.join("studio-frames.ffconcat"),list).unwrap();
        let report=json!({"native_ui_frames":frame,"captured_seconds":timings.last().unwrap()-timings[0],"first_triangles":first_triangles,"final_triangles":triangles,"clients":["HTTP","WebSocket"],"studio_open_each_stage":true,"studio_refresh":"same open clean Studio via real view bridge; camera and joints verified; manual draft protected"});
        std::fs::write(out.join("studio-report.json"),report.to_string()).unwrap();
        println!("3D STUDIO RECORDING {report}");
        drop(rpc);socket.close(None).unwrap();drop(server);
    });
}

include!("cursor_visibility_test.rs");
