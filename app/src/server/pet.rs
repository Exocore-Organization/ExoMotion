//! Ephemeral editor companion. MCP agents can describe progress, but cannot
//! grant overlay permissions or persist/display private arguments or results.
use super::*;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_EVENTS: usize = 16;
const ACTIVE_TTL: Duration = Duration::from_secs(180);
const MESSAGE_TTL: Duration = Duration::from_secs(45);

#[derive(Clone, Debug)]
struct Event {
    id: u64,
    owner: String,
    remote: bool,
    project: String,
    phase: &'static str,
    text: String,
    at: Instant,
    active: bool,
    reported: bool,
    readback: bool,
    ttl: Duration,
}
static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
static ID: AtomicU64 = AtomicU64::new(1);
static DISPLAY: Mutex<Option<Value>> = Mutex::new(None);

fn prune(events: &mut Vec<Event>) {
    let now = Instant::now();
    events.retain(|e| now.saturating_duration_since(e.at) < e.ttl);
}
fn push(event: Event) {
    if let Ok(mut events) = EVENTS.lock() {
        prune(&mut events);
        let same_scope=|e:&Event|e.owner==event.owner&&e.remote==event.remote&&e.project==event.project;
        let same_project=|e:&Event|!event.project.is_empty()&&e.project==event.project;
        if !event.active {
            // Explicit task reports and ordinary step results have separate
            // lifetimes, scoped to project and session.
            events.retain(|e| e.active || !same_scope(e) || e.reported!=event.reported || e.readback!=event.readback);
            if (event.phase=="error"&&!event.reported) ||
                (event.reported&&!matches!(event.phase,"done"|"error"|"sleeping")) {
                events.retain(|e| !((same_scope(e)||same_project(e))&&e.reported&&matches!(e.phase,"done"|"error")));
            }
        } else if !event.readback {
            // A real new write starts work again. Readback/preview cannot
            // erase a verified agent-reported completion.
            events.retain(|e| !((same_scope(e)||same_project(e))&&e.reported&&matches!(e.phase,"done"|"error")));
        }
        if events.len() >= MAX_EVENTS {
            if let Some(i) = events.iter().position(|e| !e.active&&!e.reported)
                .or_else(||events.iter().position(|e| !e.active)) {
                events.remove(i);
            } else {
                return;
            }
        }
        events.push(event);
    }
    live::wake();
}
fn phase_for(name: &str) -> Option<(&'static str, &'static str)> {
    if name.starts_with("project_preview") || name.contains("preview") || name.contains("render") {
        Some(("rendering", "Checking the actual preview"))
    } else if name.contains("export") {
        Some(("rendering", "Preparing the export"))
    } else if name.starts_with("effect_") && (name.contains("write") || name.contains("compile") || name.contains("create")) {
        Some(("coding", "Building an effect"))
    } else if name.starts_with("layer_") || name.starts_with("scene3d_") || name.starts_with("rig2d_") || name.starts_with("timeline_") ||
        name.starts_with("image_") || name.starts_with("audio_") || name.starts_with("video_") || name.starts_with("sprite_") || name.starts_with("sky_") ||
        name.starts_with("media_") || name.starts_with("model_") || name.starts_with("portrait_") || name.starts_with("effect_") || name == "scene_cut" {
        if name.ends_with("_get") || name.ends_with("_list") || name.contains("inspect") {
            Some(("thinking", "Inspecting the project"))
        } else {
            Some(("editing", "Working on your edit"))
        }
    } else if name.starts_with("project_") || name == "editor_get" || name == "skill_read" || name == "editor_view" {
        Some(("thinking", "Inspecting the project"))
    } else {
        None
    }
}
fn scope(args: &Value) -> String {
    args["project_id"].as_str().filter(|s| s.len() <= 128).unwrap_or("").to_owned()
}
fn active_scope(args:&Value)->String{
    let id=scope(args);
    if id.is_empty(){live::presence_project().filter(|s|s.len()<=128).unwrap_or_default()}else{id}
}
fn is_readback(name:&str)->bool{
    name.ends_with("_get")||name.ends_with("_list")||name.ends_with("_status")||
        name.contains("preview")||name.contains("inspect")||name.ends_with("_review")||
        matches!(name,"project_contact_sheet"|"skill_read"|"editor_view"|"layer_locate")
}
fn owner(peer: Option<&str>, remote: bool) -> String {
    peer.filter(|s| presence::exists(s, remote)).unwrap_or("stateless").to_owned()
}

pub(super) struct Operation { id: u64, done: bool }
pub(super) fn begin(name: &str, args: &Value, peer: Option<&str>, remote: bool) -> Option<Operation> {
    let (phase, label) = phase_for(name)?;
    let id = ID.fetch_add(1, Ordering::Relaxed);
    push(Event { id, owner: owner(peer,remote), remote, project: active_scope(args), phase, text: label.into(),
        at: Instant::now(), active: true, reported:false,readback:is_readback(name), ttl: ACTIVE_TTL });
    Some(Operation { id, done: false })
}
impl Operation {
    pub(super) fn finish(mut self, success: bool) {
        self.done = true;
        let prior = EVENTS.lock().ok().and_then(|mut e| {
            let at = e.iter().position(|x| x.id==self.id)?;
            Some(e.remove(at))
        });
        if let Some(mut e) = prior {
            // Success means the actual operation returned, not that the whole edit is done.
            if e.phase == "thinking" && success {
                e.text = "Project inspected".into();
            } else if success {
                e.text = "Latest step completed".into();
            } else {
                e.phase = "error";
                e.text = "A step failed; the agent can retry".into();
            }
            e.active = false;
            e.at = Instant::now();
            e.ttl = Duration::from_secs(7);
            push(e);
        }
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        if !self.done {
            if let Ok(mut e) = EVENTS.lock() { e.retain(|x| x.id!=self.id); }
            live::wake();
        }
    }
}
pub(super) fn remove(peer: &str, remote: bool) {
    if let Ok(mut e) = EVENTS.lock() {
        e.retain(|x| !(x.owner==peer && x.remote==remote && !x.active && !matches!(x.phase,"done"|"error")));
    }
    live::wake();
}
pub(super) fn clear_scope(remote: bool) {
    if let Ok(mut e) = EVENTS.lock() { e.retain(|x| x.remote!=remote); }
    live::wake();
}
pub(super) fn handles(name: &str) -> bool { matches!(name,"pet_update"|"pet_status") }
pub(super) fn tools() -> Vec<Value> {
    vec![
        json!({"name":"pet_update","description":"Send a short truthful status to the floating ExoMotion fox. Use thinking, idea, coding, editing, rendering, done, error, or sleeping. Done means the agent reports the full task finished; never use it before verifying. Use your current MCP session or presence token. This changes no project data or local overlay permissions. Do not include secrets or user content in the message.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"phase":{"type":"string","enum":["thinking","idea","coding","editing","rendering","done","error","sleeping"]},"message":{"type":"string","maxLength":90},"project_id":{"type":"string","maxLength":128},"presence_token":{"type":"string","maxLength":48}},"required":["phase"]}}),
        json!({"name":"pet_status","description":"Read the current aggregate pet state; never exposes agent session tokens or overlay permissions.","inputSchema":{"type":"object","additionalProperties":false,"properties":{"project_id":{"type":"string","maxLength":128}}}})
    ]
}
pub(super) fn call(name: &str, args: &Value, peer: Option<&str>, remote: bool) -> Result<Value,String> {
    if name=="pet_status" { return Ok(snapshot(Some(&scope(args)))); }
    let project=active_scope(args);
    let peer=args["presence_token"].as_str().or(peer);
    if peer.is_some_and(|p| !presence::exists(p, remote)) {
        return Err("Unknown MCP session; initialize or use your own presence token".into());
    }
    let (phase, fallback) = match args["phase"].as_str() {
        Some("thinking")=>("thinking","Thinking about the next step"),
        Some("idea")=>("idea","Found an idea"),
        Some("coding")=>("coding","Working on code"),
        Some("editing")=>("editing","Editing your project"),
        Some("rendering")=>("rendering","Rendering or checking"),
        Some("done")=>("done","Agent reports the task is finished"),
        Some("error")=>("error","Agent reports a problem"),
        Some("sleeping")=>("sleeping","Resting until the next edit"),
        _=>return Err("Unknown pet phase".into()),
    };
    let message=args["message"].as_str().unwrap_or("");
    if message.chars().count()>90 || message.chars().any(char::is_control) ||
        message.contains("://") || message.contains("Bearer ") || message.contains("sk_") || message.contains("ghp_") {
        return Err("Use a short plain status without links, credentials or control characters".into());
    }
    let text=if message.trim().is_empty(){fallback.to_owned()}else{
        // Explicit text is marked as an agent report, never a verified conclusion.
        format!("Agent: {}",message.trim())
    };
    let ttl=match phase{"done"=>Duration::from_secs(60),"error"=>Duration::from_secs(30),"sleeping"=>Duration::from_secs(12),_=>MESSAGE_TTL};
    push(Event {id:ID.fetch_add(1,Ordering::Relaxed),owner:owner(peer,remote),remote,project:project.clone(),phase,text,at:Instant::now(),active:false,reported:true,readback:false,ttl});
    Ok(snapshot(Some(&project)))
}
pub(crate) fn snapshot(project: Option<&str>) -> Value {
    let Ok(mut events)=EVENTS.lock() else{return idle()};
    prune(&mut events);
    let matching=|e:&&Event|project.is_none_or(|id|id.is_empty()||e.project.is_empty()||e.project==id);
    let count=events.iter().filter(matching).filter(|e|e.active).count();
    let newer_work=events.iter().filter(matching)
        .filter(|e|!e.readback&&!matches!(e.phase,"sleeping"|"done"|"error"))
        .map(|e|e.id).max().unwrap_or(0);
    let latest=events.iter().filter(matching).filter(|e|e.active&&!e.readback).max_by_key(|e|e.id)
        .or_else(||events.iter().filter(matching).filter(|e|e.reported&&matches!(e.phase,"done"|"error")&&e.id>=newer_work).max_by_key(|e|e.id))
        .or_else(||events.iter().filter(matching).filter(|e|e.active).max_by_key(|e|e.id))
        .or_else(||events.iter().filter(matching).max_by_key(|e|e.id));
    match latest {
        Some(e)=>json!({"id":e.id,"phase":e.phase,"message":e.text,"active":count,"reported":e.reported}),
        None=>idle()
    }
}
fn idle() -> Value { json!({"id":0,"phase":"sleeping","message":"All quiet. Taking a nap…","active":0,"reported":false}) }
pub(crate) fn display_request() -> Value {
    DISPLAY.lock().ok().and_then(|d|d.clone()).unwrap_or(Value::Null)
}
pub(crate) fn sync_display(value:&Value) {
    if value.is_object() { if let Ok(mut d)=DISPLAY.lock() { *d=Some(value.clone()); } }
}
pub(super) fn view_snapshot(request:&Value,project:Option<&str>)->Option<Value>{
    let current=snapshot(project);
    (request!=&current).then_some(current)
}
static VISIBLE:std::sync::OnceLock<AtomicBool>=std::sync::OnceLock::new();
fn visible_flag()->&'static AtomicBool{VISIBLE.get_or_init(||AtomicBool::new(!projects_dir().join(".hide-editor-fox").is_file()))}
pub(crate) fn visible()->bool { visible_flag().load(Ordering::Relaxed) }
pub(crate) fn set_visible(value:bool)->Result<(),String>{
    let p=projects_dir().join(".hide-editor-fox");
    if value {
        match fs::remove_file(p){Ok(())=>(), Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),Err(e)=>return Err(e.to_string())}
    } else {
        fs::create_dir_all(projects_dir()).map_err(|e|e.to_string())?;
        fs::write(p,[]).map_err(|e|e.to_string())?;
    }
    visible_flag().store(value,Ordering::Relaxed);
    Ok(())
}

// Original 64 x 64 indexed pixel art. Each pose is drawn from geometry,
// without copied sprite sheets, network calls or a model dependency.
pub(crate) const SIDE:usize=64;
const INK:u32=0xff152219;
const SHADE:u32=0xff183d2d;
const DARK:u32=0xff234632;
const HOOD:u32=0xff33583c;
const LIME:u32=0xff9fd952;
const LIGHT:u32=0xffd9f5a6;
const CREAM:u32=0xfff4f8df;
const WHITE:u32=0xfffbfff0;
const MINT:u32=0xff77c673;
const GOLD:u32=0xffffd86e;

struct Sprite([u32;SIDE*SIDE]);
impl Sprite{
    fn px(&mut self,x:i32,y:i32,c:u32){
        if (0..SIDE as i32).contains(&x)&&(0..SIDE as i32).contains(&y){
            self.0[y as usize*SIDE+x as usize]=c;
        }
    }
    fn rect(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32){
        for j in y..y+h {for i in x..x+w {self.px(i,j,c);}}
    }
    fn poly(&mut self,p:&[(i32,i32)],c:u32){
        let minx=p.iter().map(|p|p.0).min().unwrap_or(0).max(0);
        let maxx=p.iter().map(|p|p.0).max().unwrap_or(0).min(63);
        let miny=p.iter().map(|p|p.1).min().unwrap_or(0).max(0);
        let maxy=p.iter().map(|p|p.1).max().unwrap_or(0).min(63);
        for y in miny..=maxy{for x in minx..=maxx{
            let (xx,yy)=(x as f32+0.5,y as f32+0.5);let mut inside=false;
            for i in 0..p.len(){let(a,b)=(p[i],p[(i+1)%p.len()]);
                if (a.1 as f32>yy)!=(b.1 as f32>yy) && xx<(b.0-a.0)as f32*(yy-a.1 as f32)/(b.1-a.1)as f32+a.0 as f32 {inside=!inside;}
            }
            if inside {self.px(x,y,c);}
        }}
    }
    fn ellipse(&mut self,x:i32,y:i32,rx:i32,ry:i32,c:u32){
        for j in y-ry..=y+ry{for i in x-rx..=x+rx{
            let a=(i-x)as f32/rx as f32;let b=(j-y)as f32/ry as f32;
            if a*a+b*b<=1. {self.px(i,j,c);}
        }}
    }
}
pub(crate) fn pixels(phase:&str,frame:u32)->Vec<u32>{
    let mut g=Sprite([0;SIDE*SIDE]);
    let sleep=phase=="sleeping";
    let active=matches!(phase,"coding"|"editing"|"rendering");
    let bob=if sleep{((frame/5)%2)as i32}else{((frame/3)%2)as i32};
    let tail=((frame/3)%3)as i32-1;
    // Tail curls around the left hip.
    g.poly(&[(29,55),(13,57),(5,51),(2,40+tail),(5,32+tail),(12,29+tail),(17,32+tail),(17,39),(28,42),(32,51)],INK);
    g.poly(&[(28,53),(13,55),(7,49),(4,40+tail),(7,34+tail),(12,32+tail),(15,35+tail),(15,41),(26,44),(30,51)],LIME);
    g.poly(&[(4,40+tail),(7,34+tail),(12,32+tail),(15,35+tail),(15,41),(11,45),(5,44)],CREAM);
    g.poly(&[(8,48),(15,51),(24,50),(28,53),(13,55)],MINT);
    // Hoodie, sleeves and paws.
    g.poly(&[(21,35),(46,35),(53,42),(55,56),(50,61),(18,61),(16,56),(18,43)],INK);
    g.poly(&[(23,37),(44,37),(50,43),(52,55),(48,59),(20,59),(18,55),(20,44)],HOOD);
    g.poly(&[(21,44),(27,43),(28,53),(20,55),(20,59),(19,56)],DARK);
    g.poly(&[(44,44),(50,43),(51,56),(47,59),(42,55)],DARK);
    g.poly(&[(23,40),(29,41),(34,46),(40,41),(45,40),(43,47),(34,50),(26,47)],SHADE);
    g.rect(31,47,1,9,LIME);g.rect(37,47,1,9,LIME);g.rect(32,56,5,1,DARK);
    g.ellipse(23,59,7,4,INK);g.ellipse(23,58,5,3,CREAM);
    g.ellipse(46,59,7,4,INK);g.ellipse(46,58,5,3,CREAM);
    // Face and oversized ears; independently lifted breathing pose.
    let mut face=|p:&[(i32,i32)],c| {let q=p.iter().map(|&(x,y)|(x,y+bob)).collect::<Vec<_>>();g.poly(&q,c);};
    face(&[(12,25),(11,14),(14,3),(17,1),(24,11),(28,17),(34,14),(40,17),(48,5),(51,2),(54,6),(57,19),(56,27),(60,33),(55,41),(47,46),(34,48),(20,44),(12,38),(10,31)],INK);
    face(&[(14,24),(14,14),(16,5),(18,4),(23,13),(25,20),(29,17),(38,17),(42,20),(49,8),(51,5),(53,9),(55,19),(53,27),(57,33),(53,39),(46,43),(34,46),(21,42),(14,36),(13,30)],CREAM);
    face(&[(16,7),(18,9),(23,20),(15,19)],LIGHT);
    face(&[(51,8),(53,17),(52,23),(44,20)],LIGHT);
    face(&[(18,11),(20,15),(22,20),(16,19)],MINT);
    face(&[(51,12),(52,19),(47,21)],MINT);
    face(&[(14,25),(17,23),(19,26),(15,31),(13,30)],LIGHT);
    face(&[(54,25),(50,23),(48,27),(54,31),(56,30)],LIGHT);
    face(&[(14,34),(22,38),(29,36),(34,40),(39,36),(47,38),(54,34),(50,41),(34,45),(21,41)],WHITE);
    let blink=sleep||(frame%48>=45);
    let gaze=if phase=="watching"{-1}else if phase=="thinking"{1}else{0};
    if blink{
        g.rect(22,29+bob,6,2,INK);g.rect(42,29+bob,6,2,INK);
        g.px(22,28+bob,INK);g.px(47,28+bob,INK);
    }else{
        g.rect(23+gaze,26+bob,4,8,INK);g.rect(43+gaze,26+bob,4,8,INK);
        g.px(24+gaze,27+bob,WHITE);g.px(44+gaze,27+bob,WHITE);
    }
    g.rect(32,35+bob,5,2,INK);g.px(34,37+bob,INK);g.px(33,38+bob,INK);g.px(35,38+bob,INK);
    g.rect(17,34+bob,3,2,LIME);g.rect(51,34+bob,3,2,LIME);
    if active{
        // Small dark laptop, two changing green code rows, alternating paws.
        g.poly(&[(25,46),(53,46),(54,59),(23,59)],INK);
        g.rect(27,48,24,9,DARK);
        g.rect(29,50,5+(frame%4)as i32,1,LIME);g.rect(31,53,12-(frame%3)as i32,1,MINT);
        g.rect(24,58,29,1,LIGHT);g.rect(26,46+((frame/2)%2)as i32,6,3,CREAM);
    }
    if phase=="idea"||phase=="done"{
        let y=6+((frame/3)%2)as i32;
        g.rect(57,y,3,8,GOLD);g.rect(54,y+3,9,2,GOLD);g.px(58,y+3,WHITE);
    }
    if phase=="thinking"{
        let k=(frame/2%3)as i32;
        for i in 0..3 {g.ellipse(6+i*5,11-i*2,1,1,if i==k{WHITE}else{MINT});}
    }
    if sleep{
        let y=4+((frame/5)%3)as i32;
        g.rect(4,y,6,1,MINT);g.rect(8,y+1,1,3,MINT);g.rect(6,y+3,2,1,MINT);g.rect(4,y+4,6,1,MINT);
    }
    g.0.to_vec()
}
fn color(argb:u32)->Color32 {
    Color32::from_rgba_unmultiplied((argb>>16)as u8,(argb>>8)as u8,argb as u8,(argb>>24)as u8)
}
#[derive(Clone)]
struct Visual {texture:egui::TextureHandle,key:String,frame:u32}
fn sprite_texture(ctx:&egui::Context,phase:&str,frame:u32)->egui::TextureId{
    let id=egui::Id::new("editor-fox-sprite");
    let image=||egui::ColorImage::new([SIDE,SIDE],pixels(phase,frame).into_iter().map(color).collect());
    let mut v=ctx.data_mut(|d|d.get_temp::<Visual>(id)).unwrap_or_else(||Visual{
        texture:ctx.load_texture("ExoMotion original fox",image(),egui::TextureOptions::NEAREST),
        key:phase.into(),frame});
    if v.key!=phase||v.frame!=frame {
        v.texture.set(image(),egui::TextureOptions::NEAREST);
        v.key=phase.into();v.frame=frame;
    }
    let tex=v.texture.id();
    ctx.data_mut(|d|d.insert_temp(id,v));
    tex
}
fn display_value(remote:bool,project:&str)->Value {
    if remote {let v=display_request();if v.is_object(){v}else{idle()}}
    else {snapshot(Some(project))}
}
pub(crate) fn paint(ctx:&egui::Context,rect:Rect,project:&str,remote:bool,reduced:bool){
    if !visible()||ctx.memory(|m|m.top_modal_layer().is_some())||egui::Popup::is_any_open(ctx){return;}
    let mut value=display_value(remote,project);
    let time=ctx.input(|i|i.time);
    let state_id=egui::Id::new("editor-fox-local-input");
    let engaged=ctx.input(|i|i.pointer.any_down()||i.events.iter().any(|e|matches!(e,egui::Event::Key{pressed:true,..})));
    if engaged{ctx.data_mut(|d|d.insert_temp(state_id,time));}
    let watching=ctx.data_mut(|d|d.get_temp::<f64>(state_id)).is_some_and(|last|time-last<6.);
    if value["phase"]=="sleeping"&&watching{
        value=json!({"phase":"watching","message":"Watching you edit","active":0});
    }
    let phase=value["phase"].as_str().unwrap_or("sleeping");
    let line=value["message"].as_str().unwrap_or("Taking a nap…");
    let frame=if reduced{0}else{(time*12.)as u32%1200};
    let tex=sprite_texture(ctx,phase,frame);
    let mobile=rect.width()<620.;
    let size=if mobile{64.}else{76.};
    let width=if mobile{142.}else{190.};
    let x=rect.right()-width-8.;
    // Leave the editor tabs, camera/zoom controls and top toolbar visible.
    let y=rect.top()+if mobile{(rect.height()*0.17).clamp(128.,164.)}else{132.};
    let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,egui::Id::new("editor-fox-pet"))).with_clip_rect(rect);
    let bounce=if reduced||phase=="sleeping"{0.}else{(time as f32*2.8).sin()*1.4};
    let sprite=Rect::from_min_size(Pos2::new(x+width-size-7.,y+bounce),Vec2::splat(size));
    painter.image(tex,sprite,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
    let font=egui::FontId::proportional(if mobile{10.}else{11.});
    let galley=painter.layout(line.to_owned(),font,Color32::from_rgb(240,247,230),width-13.);
    let panel=Rect::from_min_size(Pos2::new(x,y+size-6.),Vec2::new(width,(galley.size().y+24.).clamp(37.,90.)));
    painter.rect_filled(panel,8,Color32::from_rgba_unmultiplied(17,32,24,239));
    painter.circle_filled(panel.left_top()+Vec2::new(9.,11.),3.,if phase=="error"{Color32::from_rgb(244,130,112)}else{Color32::from_rgb(163,218,95)});
    let title=match phase{"sleeping"=>"FOX · ASLEEP","thinking"=>"FOX · THINKING","idea"=>"FOX · IDEA","coding"=>"FOX · CODING","editing"=>"FOX · EDITING","rendering"=>"FOX · RENDERING","done"=>"FOX · DONE","error"=>"FOX · CHECK","watching"=>"FOX · WATCHING",_=>"FOX"};
    painter.text(panel.left_top()+Vec2::new(16.,5.),egui::Align2::LEFT_TOP,title,egui::FontId::proportional(9.),Color32::from_rgb(204,241,169));
    painter.with_clip_rect(panel.shrink(3.)).galley(panel.left_top()+Vec2::new(6.,18.),galley,Color32::WHITE);
    if !reduced {
        ctx.request_repaint_after(Duration::from_millis(if phase=="sleeping"{250}else{33}));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn fox_pixels_and_state_transitions_are_real(){
        crate::server::with_temporary_library(||{
        // The scope helper removes its temporary library after the test.
        fs::create_dir_all(projects_dir()).unwrap();
        EVENTS.lock().unwrap().clear();
        let p=json!({"project_id":"fox-qa"});
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"sleeping");
        let op=begin("layer_add",&p,None,false).unwrap();
        assert_eq!(snapshot(Some("fox-qa"))["active"],1);
        assert_eq!(snapshot(Some("another"))["phase"],"sleeping");
        op.finish(false);
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"error");
        let done=call("pet_update",&json!({"phase":"done","message":"Verified export","project_id":"fox-qa"}),None,false).unwrap();
        assert_eq!(done["phase"],"done");
        assert_eq!(done["reported"],true);
        // Verify and read back the same project without consuming its task report.
        let read=begin("project_get",&p,None,false).unwrap();
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"done");
        read.finish(true);
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"done");
        let other=json!({"project_id":"second-project"});
        begin("layer_add",&other,None,false).unwrap().finish(true);
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"done");
        assert_eq!(snapshot(Some("second-project"))["phase"],"editing");
        let fresh=begin("layer_add",&p,None,false).unwrap();
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"editing");
        fresh.finish(true);
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"editing");
        call("pet_update",&json!({"phase":"done","project_id":"fox-qa"}),None,false).unwrap();
        begin("project_get",&p,None,false).unwrap().finish(false);
        assert_eq!(snapshot(Some("fox-qa"))["phase"],"error");
        assert!(call("pet_update",&json!({"phase":"coding","message":"https://example.com"}),None,false).is_err());
        let poses=["sleeping","thinking","idea","coding","watching","done"];
        for phase in poses {
            let pixels0=pixels(phase,0);
            assert_eq!(pixels0.len(),SIDE*SIDE);
            assert!(pixels0.iter().any(|&p|p==0));
            assert!(pixels0.iter().any(|&p|p!=0));
        }
        assert_ne!(pixels("sleeping",0),pixels("coding",0));
        assert_ne!(pixels("coding",0),pixels("coding",5));
        EVENTS.lock().unwrap().clear();
        });
    }
}

pub(crate) fn settings_ui(ui:&mut egui::Ui){
    egui::CollapsingHeader::new("Fox companion").id_salt("editor-fox-settings").default_open(false).show(ui,|ui|{
        let mut show=visible();
        if ui.checkbox(&mut show,"Show fox in editor").changed(){
            if let Err(e)=set_visible(show){ui.label(e);}
        }
        ui.small("Animated status from real MCP edits and agent reports. Off hides the editor fox.");
        #[cfg(target_os="android")]
        {
            let previous=crate::android::outside_pet_enabled();
            let mut enabled=previous;
            if ui.checkbox(&mut enabled,"Float outside ExoMotion").changed(){
                if let Err(e)=crate::android::set_outside_pet(enabled){ui.label(e);}
            }
            ui.small("Optional Android display-over-other-apps permission. Only runs while MCP background editing is active. Tap × on the fox to turn it off.");
        }
        #[cfg(not(target_os="android"))]
        {
            let mut enabled=outside_enabled();
            if ui.checkbox(&mut enabled,"Float outside ExoMotion").changed(){
                if let Err(e)=set_outside(enabled){ui.label(e);}
            }
            ui.small("Opens a small always-on-top window when the editor loses focus, where supported by the window manager. Close that window to disable it.");
        }
    });
}
#[cfg(not(target_os="android"))]
fn outside_enabled()->bool{
    projects_dir().join(".fox-outside").is_file()
}
#[cfg(not(target_os="android"))]
fn set_outside(value:bool)->Result<(),String>{
    let file=projects_dir().join(".fox-outside");
    if value {fs::create_dir_all(projects_dir()).map_err(|e|e.to_string())?;fs::write(file,[]).map_err(|e|e.to_string())?;}
    else if let Err(e)=fs::remove_file(file){if e.kind()!=std::io::ErrorKind::NotFound{return Err(e.to_string());}}
    Ok(())
}
pub(crate) fn safe_phase_label(state:&str)->&'static str{
    match state{
        "thinking"=>"Thinking…","idea"=>"Agent has an idea","coding"=>"Working on code","editing"=>"Editing…",
        "rendering"=>"Rendering or checking…","done"=>"Agent reports finished","error"=>"A step needs attention",
        "watching"=>"Watching you edit",_=>"Resting…"
    }
}
#[cfg(not(target_os="android"))]
pub(crate) fn desktop_overlay(ctx:&egui::Context,remote:bool,reduced:bool){
    if !outside_enabled()||ctx.embed_viewports(){return;}
    // Main window remains the owner. An unsupported compositor must never be
    // given an emulated always-on-top window over the editor itself.
    ctx.request_repaint_after(Duration::from_millis(250));
    ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
    if ctx.input(|i|i.viewport().focused==Some(true)){return;}
    let value=display_value(remote,"");
    let phase=value["phase"].as_str().unwrap_or("sleeping").to_owned();
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("exo-fox-external"),
        egui::ViewportBuilder::default().with_title("ExoMotion Fox").with_inner_size([185.,112.])
            .with_resizable(false).with_always_on_top().with_active(false),
        |ui,class|{
            if class==egui::ViewportClass::EmbeddedWindow{return;}
            let c=ui.ctx().clone();
            let time=c.input(|i|i.time);
            if c.input(|i|i.viewport().close_requested()){let _=set_outside(false);return;}
            let rect=ui.max_rect();
            ui.painter().rect_filled(rect,9,Color32::from_rgb(17,32,24));
            let frame=if reduced{0}else{(time*12.)as u32%1200};
            let texture=sprite_texture(&c,&phase,frame);
            ui.painter().image(texture,Rect::from_min_size(rect.center_top()-Vec2::new(32.,0.),Vec2::splat(64.)),
                Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
            ui.painter().text(rect.center_top()+Vec2::new(0.,70.),egui::Align2::CENTER_TOP,
                safe_phase_label(&phase),egui::FontId::proportional(12.),Color32::from_rgb(224,248,200));
            c.request_repaint_after(Duration::from_millis(if reduced||phase=="sleeping"{250}else{33}));
        });
}
