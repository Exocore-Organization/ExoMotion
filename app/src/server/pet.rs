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
    if name=="pet_status" {
        let explicit=scope(args);
        let effective=if explicit.is_empty(){presence::active_scope(args).unwrap_or_default()}else{explicit};
        return Ok(snapshot(Some(&effective)));
    }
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
    let matching=|e:&&Event|project.is_none_or(|id|!id.is_empty()&&e.project==id);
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
    let mut current=match project{Some(id)=>snapshot(Some(id)),None=>snapshot(None)};
    current["project_id"]=json!(project.unwrap_or(""));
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

// Reference-aligned native sprite with new procedurally animated expressions.
// The source artwork is a compact indexed trace of the owner-provided Kitsu
// image, so the silhouette, wink, hoodie and fluffy tail stay faithful.
mod reference { include!("fox_reference_data.rs"); }
pub(crate) const SIDE:usize=144;
const INK:u32=0xff14200d;
const CREAM:u32=0xfffbfafb;
const LIME:u32=0xffa9ed43;
const LIGHT:u32=0xffd7f8a9;
const MINT:u32=0xff80bc43;
const GOLD:u32=0xffffdf72;
const HOOD:u32=0xff25351a;
const SHADOW:u32=0xff102014;
const RED:u32=0xfffa957d;

fn reference_pixels()->&'static [u32] {
    static BASE:std::sync::OnceLock<Vec<u32>>=std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let mut pixels=Vec::with_capacity(reference::SOURCE_SIDE*reference::SOURCE_SIDE);
        for pair in reference::RLE.chunks_exact(2){
            pixels.extend(std::iter::repeat(reference::PALETTE[pair[1]as usize]).take(pair[0]as usize));
        }
        debug_assert_eq!(pixels.len(),reference::SOURCE_SIDE*reference::SOURCE_SIDE);
        pixels
    })
}
struct Sprite{pixels:Vec<u32>, y:i32}
impl Sprite{
    fn new(bob:i32)->Self{
        let mut g=Self{pixels:vec![0;SIDE*SIDE],y:5+bob};
        for (i,&col) in reference_pixels().iter().enumerate(){
            if col>>24!=0{
                g.px(7+(i%reference::SOURCE_SIDE)as i32,g.y+(i/reference::SOURCE_SIDE)as i32,col);
            }
        }
        g
    }
    fn px(&mut self,x:i32,y:i32,c:u32){
        if (0..SIDE as i32).contains(&x)&&(0..SIDE as i32).contains(&y) {
            self.pixels[y as usize*SIDE+x as usize]=c;
        }
    }
    fn rect(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32){
        for j in y..y+h{for i in x..x+w{self.px(i,j,c);}}
    }
    fn source_rect(&mut self,x:i32,y:i32,w:i32,h:i32,c:u32){self.rect(x+7,y+self.y,w,h,c)}
    // Keep the reference muzzle and blush pixels unchanged. Only the eye
    // regions are cleared for alternate expressions.
    fn eyes(&mut self,closed:bool,gaze:i32){
        self.source_rect(59,55,14,17,CREAM);
        self.source_rect(89,49,18,22,CREAM);
        for x in [62,96] {
            if closed {
                self.source_rect(x-3,63,3,2,INK);
                self.source_rect(x,65,8,2,INK);
                self.source_rect(x+8,63,3,2,INK);
            }else{
                self.source_rect(x+gaze,57,7,12,INK);
                self.source_rect(x+gaze+1,55,5,2,INK);
                self.source_rect(x+gaze+1,69,5,1,INK);
                self.source_rect(x+gaze+1,57,2,2,CREAM);
            }
        }
    }
    fn sparkle(&mut self,x:i32,y:i32,c:u32){
        self.rect(x-1,y-6,3,13,c);
        self.rect(x-6,y-1,13,3,c);
        self.rect(x-2,y-2,5,5,c);
        self.px(x,y,CREAM);
    }
    fn laptop(&mut self,frame:u32) {
        // Keep the oversized paws, hoodie drawstrings and tail visible.
        self.source_rect(67,93,39,23,INK);
        self.source_rect(69,95,35,17,SHADOW);
        self.source_rect(71,97,31,13,HOOD);
        self.source_rect(74,100,7+(frame%5)as i32,2,LIME);
        self.source_rect(77,105,17-(frame%4)as i32,2,MINT);
        self.source_rect(64,113,45,3,INK);
        self.source_rect(67,113,40,1,LIGHT);
        // Typing paws above the keyboard, alternating at the sprite cadence.
        self.source_rect(70,111+((frame/3)%2)as i32,8,3,CREAM);
        self.source_rect(96,112-((frame/3)%2)as i32,8,3,CREAM);
    }
}
pub(crate) fn pixels(phase:&str,frame:u32)->Vec<u32>{
    let sleeping=phase=="sleeping";
    let bob=if sleeping{((frame/5)%2)as i32}else{((frame/3)%3)as i32};
    let mut g=Sprite::new(bob);
    // Preserve the iconic wink as the normal expression. Eye changes are
    // short intentional actions, never a replacement face.
    if sleeping||frame%48>=45{
        g.eyes(true,0);
    }else if phase=="thinking"{
        g.eyes(false,1);
    }else if phase=="watching" && frame/10%2==1 {
        g.eyes(false,-1);
    }
    match phase{
        "coding"=>g.laptop(frame),
        "editing"=>{
            let k=(frame/3%3)as i32;
            for i in 0..3{
                let color=if i==k{LIGHT}else{MINT};
                g.rect(5+i*5,13-i*3,4,2,color);
                g.rect(6+i*5,11-i*3,2,5,color);
            }
        },
        "rendering"=>{
            for i in 0..3{g.rect(5+i*6,16,4,4,if i==(frame/3%3)as i32{LIME}else{HOOD});}
        },
        "thinking"=>{
            let k=(frame/3%3)as i32;
            for i in 0..3{g.rect(4+i*6,16-i*3,3,3,if i==k{CREAM}else{MINT});}
        },
        "idea"|"done"=>{
            g.sparkle(12,10+((frame/3)%3)as i32,if phase=="idea"{GOLD}else{LIGHT});
            if frame/4%2==0{g.sparkle(4,24,MINT);}
        },
        "sleeping"=>{
            let y=5+((frame/5)%4)as i32;
            g.rect(5,y,13,2,MINT);
            for i in 0..9{g.px(16-i,y+2+i,MINT);g.px(15-i,y+2+i,MINT);}
            g.rect(5,y+11,13,2,MINT);
        },
        "error"=>{g.rect(11,7,3,10,RED);g.rect(11,20,3,3,RED);},
        _=>(),
    }
    g.pixels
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
    if remote {let v=display_request();if v.is_object()&&(project.is_empty()||v["project_id"]==project){v}else{idle()}}
    else {snapshot((!project.is_empty()).then_some(project))}
}
// Studio publishes its actual laid-out viewport every frame. The fox may be
// dragged within that viewport, not across the inspector/timeline or their
// numeric-entry controls. A frame stamp prevents stale layout after closing
// Studio; a Studio subpage without a viewport reserves no interactive area.
fn studio_view_id() -> egui::Id { egui::Id::new("editor-fox-studio-viewport") }
pub(crate) fn set_studio_view(ctx: &egui::Context, view: Option<Rect>) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(studio_view_id(), (frame, view)));
}
fn studio_view(ctx: &egui::Context) -> Option<Option<Rect>> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<(u64, Option<Rect>)>(studio_view_id()))
        .filter(|(seen, _)| *seen == frame)
        .map(|(_, view)| view)
}
pub(crate) fn paint(ctx:&egui::Context,rect:Rect,project:&str,remote:bool,reduced:bool){
    if !visible()||rect.width()<160.||rect.height()<240.||ctx.memory(|m|m.top_modal_layer().is_some())||egui::Popup::is_any_open(ctx){return;}
    let mobile=rect.width()<620.;
    let studio=studio_view(ctx);
    let in_studio=studio.is_some();
    let rect=match studio {
        // Keep the camera/zoom tool rows visible, and use only the stage.
        Some(Some(view))=>rect.intersect(view).shrink2(Vec2::new(4.,40.)),
        Some(None)=>return,
        None=>rect,
    };
    if rect.width()<160.||rect.height()<120. {return;}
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
    let size=if mobile{82.}else{94.};
    let width=if mobile{142.}else{190.};
    let x=rect.right()-width-8.;
    // Leave the editor tabs, camera/zoom controls and top toolbar visible.
    let y=rect.top()+if in_studio{8.}else if mobile{(rect.height()*0.17).clamp(128.,164.)}else{132.};
    let font=egui::FontId::proportional(if mobile{10.}else{11.});
    let galley=ctx.fonts_mut(|f|f.layout(line.to_owned(),font,Color32::from_rgb(240,247,230),width-13.));
    // A real movable Area owns pointer input only inside the pet card. The
    // colored presence pointers remain paint-only and can update independently.
    let height=size-6.+(galley.size().y+24.).clamp(37.,90.);
    // On small/compact stages, an oversized drag area would overlap controls.
    if rect.width()<width+2.||rect.height()<height+2. {return;}
    let area_id=egui::Id::new(("editor-fox-drag",mobile,in_studio));
    let initial_id=area_id.with("initial");
    let file=projects_dir().join(match (mobile,in_studio) {
        (true,true)=>".fox-position-studio-mobile",
        (false,true)=>".fox-position-studio-desktop",
        (true,false)=>".fox-position-mobile",
        (false,false)=>".fox-position-desktop",
    });
    let initial=ctx.data(|d|d.get_temp::<[f32;2]>(initial_id)).unwrap_or_else(||{
        let v=fs::read_to_string(&file).ok().and_then(|s|serde_json::from_str::<[f32;2]>(&s).ok())
            .filter(|v|v.iter().all(|x|x.is_finite())).unwrap_or([
                ((x-rect.left())/(rect.width()-width).max(1.)).clamp(0.,1.),
                ((y-rect.top())/(rect.height()-height).max(1.)).clamp(0.,1.)]);
        ctx.data_mut(|d|d.insert_temp(initial_id,v));
        v
    });
    let default=Pos2::new(rect.left()+initial[0].clamp(0.,1.)*(rect.width()-width).max(0.),
        rect.top()+initial[1].clamp(0.,1.)*(rect.height()-height).max(0.));
    let area=egui::Area::new(area_id).order(egui::Order::Foreground)
        .movable(true).interactable(true).constrain_to(rect).default_pos(default)
        .default_size(Vec2::new(width,height)).fade_in(false).show(ctx,|ui|{
        let (body,_)=ui.allocate_exact_size(Vec2::new(width,height),egui::Sense::hover());
        let painter=ui.painter_at(body);
        let bounce=if reduced||phase=="sleeping"{0.}else{(time as f32*2.8).sin()*1.4};
        let sprite=Rect::from_min_size(body.min+Vec2::new(width-size-7.,bounce),Vec2::splat(size));
        painter.image(tex,sprite,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
        let panel=Rect::from_min_size(body.min+Vec2::new(0.,size-6.),Vec2::new(width,height-size+6.));
        painter.rect_filled(panel,8,Color32::from_rgba_unmultiplied(17,32,24,239));
        painter.circle_filled(panel.left_top()+Vec2::new(9.,11.),3.,if phase=="error"{Color32::from_rgb(244,130,112)}else{Color32::from_rgb(163,218,95)});
        let title=match phase{"sleeping"=>"FOX · ASLEEP","thinking"=>"FOX · THINKING","idea"=>"FOX · IDEA","coding"=>"FOX · CODING","editing"=>"FOX · EDITING","rendering"=>"FOX · RENDERING","done"=>"FOX · DONE","error"=>"FOX · CHECK","watching"=>"FOX · WATCHING",_=>"FOX"};
        painter.text(panel.left_top()+Vec2::new(16.,5.),egui::Align2::LEFT_TOP,title,egui::FontId::proportional(9.),Color32::from_rgb(204,241,169));
        painter.with_clip_rect(panel.shrink(3.)).galley(panel.left_top()+Vec2::new(6.,18.),galley,Color32::WHITE);
        for i in 0..3{
            painter.circle_filled(panel.right_top()+Vec2::new(-8.-i as f32*4.,10.),1.1,Color32::from_rgb(142,177,128));
        }
    });
    if area.response.drag_stopped(){
        let min=area.response.rect.min;
        let pos=[((min.x-rect.left())/(rect.width()-width).max(1.)).clamp(0.,1.),
            ((min.y-rect.top())/(rect.height()-height).max(1.)).clamp(0.,1.)];
        if let Ok(data)=serde_json::to_string(&pos){
            let _=fs::write(file,data);
        }
    }
    if !reduced {
        ctx.request_repaint_after(Duration::from_millis(if phase=="sleeping"{250}else{33}));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn studio_view_scope_never_leaks_into_the_next_editor_frame() {
        let ctx=egui::Context::default();
        let stage=Rect::from_min_max(Pos2::new(0.,80.),Pos2::new(980.,600.));
        ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(studio_view(&ctx),None);
            set_studio_view(&ctx,None);
            assert_eq!(studio_view(&ctx),Some(None));
            set_studio_view(&ctx,Some(stage));
            assert_eq!(studio_view(&ctx),Some(Some(stage)));
        }).drop_without_applying_deltas();
        ctx.run_ui(egui::RawInput::default(), |_| {
            assert_eq!(studio_view(&ctx),None,"Closing Studio must leave the regular editor position untouched");
        }).drop_without_applying_deltas();
    }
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
        // Exact opaque silhouette population of the 130 x 129 reference with one transparent padding row.
        assert_eq!(reference_pixels().len(),130*130);
        assert_eq!(reference_pixels().iter().filter(|&&p|p>>24!=0).count(),12440);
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
        ui.small("Drag Kitsu anywhere inside the editor. Position is remembered. Agent cursors and Kitsu can both remain on.");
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
        egui::ViewportBuilder::default().with_title("ExoMotion Fox").with_inner_size([190.,128.])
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
            ui.painter().image(texture,Rect::from_min_size(rect.center_top()-Vec2::new(40.,0.),Vec2::splat(80.)),
                Rect::from_min_max(Pos2::ZERO,Pos2::new(1.,1.)),Color32::WHITE);
            ui.painter().text(rect.center_top()+Vec2::new(0.,88.),egui::Align2::CENTER_TOP,
                safe_phase_label(&phase),egui::FontId::proportional(12.),Color32::from_rgb(224,248,200));
            c.request_repaint_after(Duration::from_millis(if reduced||phase=="sleeping"{250}else{33}));
        });
}
