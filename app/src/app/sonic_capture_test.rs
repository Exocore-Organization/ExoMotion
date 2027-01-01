//! Real egui captures from an installed private 2D pack. The CI fixture uses
//! original geometric test art only; owners can pass their own local pack.
use super::*;
use image::RgbaImage;
use serde_json::json;
use std::{collections::HashMap, path::{Path,PathBuf}, sync::Arc};

struct Capture {
    ctx: egui::Context,
    size: Vec2,
    textures: HashMap<egui::TextureId, Arc<egui::ColorImage>>,
    clock: f64,
}
impl Capture {
    fn new(size: Vec2) -> Self {
        let ctx=egui::Context::default();
        if size.x<500. {ctx.set_os(egui::os::OperatingSystem::Android);}
        Self {ctx,size,textures:HashMap::new(),clock:0.}
    }
    fn render(&mut self, app:&mut MotionApp, home:bool, events:Vec<egui::Event>, path:Option<&Path>) -> Vec<(String,egui::Pos2)> {
        self.clock += 0.12;
        let screen=egui::Rect::from_min_size(egui::Pos2::ZERO,self.size);
        let out=self.ctx.run_ui(egui::RawInput {screen_rect:Some(screen),time:Some(self.clock),events,..Default::default()}, |ui| {
            if home {app.home_ui(ui,&self.ctx)} else {app.editor_ui(ui,&self.ctx,0.016)}
        });
        let labels=out.shapes.iter().filter_map(|s|match &s.shape {
            egui::Shape::Text(text)=>{
                let rect=egui::Rect::from_min_size(text.pos,text.galley.size());
                rect.intersects(s.clip_rect).then(||(text.galley.text().to_owned(),rect.center()))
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
            let mut pixels=RgbaImage::new(self.size.x as u32,self.size.y as u32);
            exomotion_raster::compose(&mut pixels,[0,0,0,255],&meshes,&self.textures).unwrap();
            image::DynamicImage::ImageRgba8(pixels).to_rgb8().save(path).unwrap();
            println!("Native capture saved: {}",path.display());
        }
        for id in &out.textures_delta.free {self.textures.remove(id);}
        out.drop_without_applying_deltas();
        labels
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
        for pressed in [true,false] {
            self.render(app,false,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE}],None);
        }
        self.render(app,false,vec![],None);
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
            assert!(labels.iter().any(|(s,_)|s.contains("Import private ZIP")));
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
                if !assets.iter().any(|a|a["path"].as_str().is_some_and(|path|path.starts_with(prefix_path)||filter=="Locations"&&path.starts_with("special-stages/")) && (a["canStageMedia"]==true||a["canStageRig"]==true)){continue;}
                capture.tap(&mut app,filter);
                let button=if filter=="Audio"{"Add audio"}else{"Add media"};
                // Characters may contain rigs as well as ordinary GIFs.
                let mut found=false;
                for _ in 0..160{
                    let labels=capture.render(&mut app,false,vec![],None);
                    if labels.iter().any(|(s,_)|s==button||filter=="Characters"&&s=="Add editable rig"){found=true;break;}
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
            }
        }
    });
}
