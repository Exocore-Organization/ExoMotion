//! Responsive native atlas selector. No browser or external conversion tool.
use super::*;
use crate::sprite_animation::{self, Recipe, MAX_FRAMES};
use crate::sprite_animation::detect::{self, Crop, Options};

#[derive(Clone,Copy,PartialEq,Eq)]
enum Mode { Detected, Grid, Manual }
#[derive(Clone,Copy,PartialEq,Eq)]
enum PickerPage { Poses, Sheet, Options }

#[derive(Clone)]
struct Draft {
    rows: u32,
    cols: u32,
    mode: Mode,
    picker_page: PickerPage,
    view_controls: bool,
    detect_grid: bool,
    auto_grid: bool,
    scanned: bool,
    candidates: Vec<Crop>,
    join_gap: u32,
    min_pixels: u32,
    min_side: u32,
    page: usize,
    refine: bool,
    marked: Vec<usize>,
    split_percent: u32,
    zoom: f32,
    pan: [f32; 2],
    drag_start: Option<[u32; 2]>,
    crop: [u32; 4],
    pick_key: bool,
    recipe: Recipe,
    selected: usize,
    name: String,
    hide: bool,
    keep_selecting: bool,
    last_pose: Option<String>,
    feedback: String,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            rows: 1, cols: 4, mode: Mode::Detected, picker_page: PickerPage::Poses, view_controls:false, detect_grid:false, auto_grid:true, scanned:false,
            candidates:vec![], join_gap:2, min_pixels:8, min_side:2, page:0, refine:false, marked:vec![],
            split_percent:50, zoom: 1., pan: [0.5,0.5],
            drag_start: None, crop: [0,0,32,32], pick_key: false,
            recipe: Recipe { frames: vec![], fps: 12, scale: 1,
                color_key: None, tolerance: 12 },
            selected: 0, name: "Sprite animation".into(), hide: true, keep_selecting:true, last_pose:None,
            feedback: String::new(),
        }
    }
}
fn append(d: &mut Draft, crop: [u32; 4]) {
    if d.recipe.frames.len() < MAX_FRAMES && crop[2] > 0 && crop[3] > 0 {
        d.recipe.frames.push(crop);
        d.selected = d.recipe.frames.len() - 1;
        d.feedback.clear();
    } else {
        d.feedback = format!("Select a nonempty crop; up to {MAX_FRAMES} frames.");
    }
}

fn grid_rect(x: u32, y: u32, cols: u32, rows: u32, dim: [u32; 2]) -> [u32; 4] {
    detect::grid_crop(x,y,cols,rows,dim)
}
fn uv_rect(crop: [u32; 4], dim: [u32; 2]) -> Rect {
    Rect::from_min_max(
        Pos2::new(crop[0] as f32 / dim[0] as f32, crop[1] as f32 / dim[1] as f32),
        Pos2::new((crop[0] + crop[2]) as f32 / dim[0] as f32,
            (crop[1] + crop[3]) as f32 / dim[1] as f32))
}
fn screen_rect(uv: Rect, visible: Rect, view: Rect) -> Rect {
    let point = |p: Pos2| view.min + (p - visible.min) / visible.size() * view.size();
    Rect::from_min_max(point(uv.min), point(uv.max))
}
fn source_pos(p: Pos2, view: Rect, visible: Rect, dim: [u32;2]) -> [u32;2] {
    let p = (p - view.min) / view.size();
    let uv = visible.min + p.clamp(Vec2::ZERO, Vec2::splat(1.)) * visible.size();
    [(uv.x * dim[0] as f32).floor().clamp(0., (dim[0] - 1) as f32) as u32,
     (uv.y * dim[1] as f32).floor().clamp(0., (dim[1] - 1) as f32) as u32]
}
fn at(a: [u32;2], b: [u32;2]) -> [u32;4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[0].abs_diff(b[0])+1, a[1].abs_diff(b[1])+1]
}

fn preview(ui: &mut egui::Ui, tex: &egui::TextureHandle, dim: [u32;2], d: &Draft) {
    if d.recipe.frames.is_empty() { return; }
    let i = (ui.input(|i| i.time) * f64::from(d.recipe.fps)).floor() as usize
        % d.recipe.frames.len();
    let crop = d.recipe.frames[i];
    let size = Vec2::new(crop[2] as f32, crop[3] as f32);
    let canvas = Vec2::new(
        d.recipe.frames.iter().map(|c| c[2]).max().unwrap_or(1) as f32,
        d.recipe.frames.iter().map(|c| c[3]).max().unwrap_or(1) as f32);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(),80.), Sense::hover());
    let factor = (r.width()/canvas.x).min(r.height()/canvas.y);
    let box_size = canvas * factor;
    let image_size = size * factor;
    let fit = Rect::from_min_size(
        Pos2::new(r.center().x - image_size.x * 0.5,
            r.center().y + box_size.y * 0.5 - image_size.y), image_size);
    ui.painter().rect_filled(r, 4., Color32::from_gray(38));
    ui.painter().image(tex.id(), fit, uv_rect(crop, dim), Color32::WHITE);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
}

// Speed is a visible multiplier of the normal 12 fps sprite cycle. The
// encoded GIF still uses the exact effective frame rate (1–60 fps).
const NORMAL_SPRITE_FPS:u32=12;
fn speed_ratio(d:&Draft)->f32{d.recipe.fps as f32/NORMAL_SPRITE_FPS as f32}
fn speed_control(ui:&mut egui::Ui,d:&mut Draft){
    let mut speed=speed_ratio(d);
    if super::compact::parameter_ruler(ui,"Speed",&mut speed,1./NORMAL_SPRITE_FPS as f32,5.,2,"×").changed(){
        d.recipe.fps=(speed*NORMAL_SPRITE_FPS as f32).round().clamp(1.,60.) as u32;
    }
    ui.horizontal_wrapped(|ui|{
        for (fps,label) in [(6,"0.5×"),(12,"1×"),(18,"1.5×"),(24,"2×"),(36,"3×")]{
            if ui.add_sized([48.,30.],egui::Button::selectable(d.recipe.fps==fps,label)).clicked(){d.recipe.fps=fps;}
        }
    });
}
fn loop_preview_card(ui:&mut egui::Ui,tex:&egui::TextureHandle,dim:[u32;2],d:&mut Draft){
    let p=theme::palette();
    egui::Frame::NONE.fill(p.surface).corner_radius(10.).inner_margin(egui::Margin::same(9)).show(ui,|ui|{
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new("Animation preview").font(theme::font_bold(14.)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(Align::Center),|ui|{
                ui.label(egui::RichText::new("LOOP").font(theme::font_mono_semibold(10.)).color(p.accent));
            });
        });
        if d.recipe.frames.is_empty(){
            ui.label(egui::RichText::new("Select poses to preview a loop.").small().color(p.text_muted));
        }else{
            preview(ui,tex,dim,d);
        }
        speed_control(ui,d);
    });
}

fn atlas(ui: &mut egui::Ui, state: &EditorState, id: &str, tex: &egui::TextureHandle,
    dim: [u32;2], d: &mut Draft) {
    let p = theme::palette();
    let available = ui.available_width().max(32.);
    let height = (available * dim[1] as f32 / dim[0] as f32).clamp(100., 240.);
    let (view, response) = ui.allocate_exact_size(Vec2::new(available,height), Sense::click_and_drag());
    let image_aspect = dim[0] as f32 / dim[1] as f32;
    let viewport_aspect = view.width()/view.height();
    // Crop the atlas viewport instead of assigning a huge scrollable widget.
    // The explicit pan and zoom controls work with touch as well as mouse.
    let visible_size = Vec2::new((viewport_aspect / image_aspect).min(1.) / d.zoom,
        (image_aspect / viewport_aspect).min(1.) / d.zoom);
    let uv = Rect::from_min_size(
        Pos2::new(d.pan[0]*(1.-visible_size.x), d.pan[1]*(1.-visible_size.y)),
        visible_size);
    #[cfg(test)]
    ui.ctx().data_mut(|data|data.insert_temp(egui::Id::new(("sprite-test-atlas",&state.project.id,id)),(view,uv,dim)));
    let painter = ui.painter_at(view);
    painter.rect_filled(view, 0., Color32::from_gray(32));
    painter.image(tex.id(), view, uv, Color32::WHITE);
    if d.mode == Mode::Grid {
        for x in 1..d.cols {
            let a = screen_rect(Rect::from_min_max(
                Pos2::new(x as f32/d.cols as f32,0.), Pos2::new(x as f32/d.cols as f32,1.)), uv, view);
            painter.line_segment([a.min, a.max], Stroke::new(1., Color32::from_white_alpha(100)));
        }
        for y in 1..d.rows {
            let a = screen_rect(Rect::from_min_max(
                Pos2::new(0.,y as f32/d.rows as f32), Pos2::new(1.,y as f32/d.rows as f32)), uv, view);
            painter.line_segment([a.min, a.max], Stroke::new(1., Color32::from_white_alpha(100)));
        }
    }
    if d.mode==Mode::Detected {
        for (i,c) in d.candidates.iter().enumerate(){
            let rect=screen_rect(uv_rect(*c,dim),uv,view);
            if !rect.intersects(view){continue;}
            let selected=d.marked.contains(&i);
            painter.rect_stroke(rect,0.,Stroke::new(if selected{2.5}else{1.},if selected{p.accent}else{Color32::from_rgb(140,180,255)}),egui::StrokeKind::Inside);
        }
    }
    for (i,c) in d.recipe.frames.iter().enumerate() {
        let rect = screen_rect(uv_rect(*c,dim), uv, view);
        if rect.intersects(view) {
            painter.rect_stroke(rect, 0., Stroke::new(1.7, p.accent), egui::StrokeKind::Inside);
            painter.text(rect.left_top()+Vec2::splat(2.), Align2::LEFT_TOP,
                (i+1).to_string(), theme::font_bold(10.), p.accent);
        }
    }
    if let Some(pos) = response.interact_pointer_pos() {
        let pixel = source_pos(pos,view,uv,dim);
        if d.pick_key {
            if response.clicked() {
                match sprite_animation::source(state,id) {
                    Ok(image) => {
                        let px=image.get_pixel(pixel[0],pixel[1]);
                        d.recipe.color_key=Some([px[0],px[1],px[2]]);
                        d.pick_key=false;
                        d.scanned=false;
                        d.feedback="Key color selected. Applied to detected sprites and output.".into();
                    }
                    Err(e)=>d.feedback=e,
                }
            }
        } else if d.mode==Mode::Manual {
            if response.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                d.drag_start=Some(source_pos(origin,view,uv,dim));
            }
            if let Some(start)=d.drag_start {
                let c=at(start,pixel);
                painter.rect_stroke(screen_rect(uv_rect(c,dim),uv,view),0.,
                    Stroke::new(2.,Color32::WHITE),egui::StrokeKind::Inside);
                if response.drag_stopped() {
                    d.crop=c;
                    append(d,c);
                    d.drag_start=None;
                }
            }
        } else if d.mode==Mode::Detected && response.clicked(){
            let picked=d.candidates.iter().enumerate().filter(|(_,r)|detect::contains(**r,pixel))
                .min_by_key(|(_,r)|u64::from(r[2])*u64::from(r[3])).map(|(i,_)|i);
            if let Some(i)=picked{choose_candidate(d,i);}else{d.feedback="Tap a detected outline, or use the pose browser below.".into();}
        } else if response.clicked() {
            // Calculate grid indices using the same integer boundary
            // convention as the source rects, including uneven last cells.
            let col=((u64::from(pixel[0]+1)*u64::from(d.cols)-1)/u64::from(dim[0])) as u32;
            let row=((u64::from(pixel[1]+1)*u64::from(d.rows)-1)/u64::from(dim[1])) as u32;
            let crop=grid_rect(col,row,d.cols,d.rows,dim);
            append(d,crop);
        }
    }
    if response.drag_stopped() { d.drag_start=None; }
}

fn scan(state:&EditorState,id:&str,d:&mut Draft){
    d.scanned=true;
    let result=sprite_animation::detection_source(state,id).and_then(|im|{
        if d.auto_grid&&!d.detect_grid{
            if let Some([cols,rows])=detect::suggest_grid(&im){
                d.detect_grid=true;d.cols=cols;d.rows=rows;
            }
        }
        // Text and page decoration in large opaque sheets often create
        // dozens of tiny letter candidates. Give those sheets a stricter
        // initial filter; controls remain adjustable at any time.
        if !d.detect_grid && d.recipe.color_key.is_none()
            && im.width()>512 && im.height()>512
            && d.min_pixels==8 && d.min_side==2
            && im.pixels().all(|p|p[3]>=128)
        {d.min_pixels=32;d.min_side=8;}
        let cfg=Options{grid:d.detect_grid.then_some([d.cols,d.rows]),color_key:d.recipe.color_key,
            tolerance:d.recipe.tolerance,join_gap:d.join_gap,min_pixels:d.min_pixels,min_side:d.min_side};
        detect::detect(&im,cfg)
    });
    match result{
        Ok(result)=>{
            d.recipe.color_key=result.color_key;
            d.recipe.tolerance=result.tolerance;
            d.candidates=result.candidates;
            d.page=0;d.marked.clear();
            d.feedback=if result.inferred_key{
                format!("{} candidates · inferred key, tolerance {}. Review before using.",d.candidates.len(),result.tolerance)
            }else{format!("{} candidates · tap a pose to select.",d.candidates.len())};
        }
        Err(e)=>{d.feedback=e;d.candidates.clear();d.marked.clear();d.page=0;}
    }
}

fn choose_candidate(d:&mut Draft,i:usize){
    let Some(&crop)=d.candidates.get(i)else{return};
    if d.refine{
        if let Some(at)=d.marked.iter().position(|m|*m==i){d.marked.remove(at);}
        else{d.marked.push(i);d.crop=crop;}
        d.feedback=format!("{} boxes marked for refinement.",d.marked.len());
    }else{append(d,crop);}
}

fn candidate_browser(ui:&mut egui::Ui,tex:&egui::TextureHandle,dim:[u32;2],d:&mut Draft){
    candidate_browser_sized(ui,tex,dim,d,false);
}
fn candidate_browser_sized(ui:&mut egui::Ui,tex:&egui::TextureHandle,dim:[u32;2],d:&mut Draft,large:bool){
    const PAGE:usize=12;
    let total=d.candidates.len();
    if total==0{return;}
    let pages=total.div_ceil(PAGE);
    d.page=d.page.min(pages-1);
    ui.horizontal_wrapped(|ui|{
        ui.label(egui::RichText::new(format!("{} detected poses",total)).font(theme::font_bold(if large{15.}else{12.})));
        if ui.add_enabled(d.page>0,egui::Button::new("‹").min_size(Vec2::new(if large{38.}else{22.},if large{32.}else{18.}))).clicked(){d.page-=1;}
        ui.label(format!("{}/{}",d.page+1,pages));
        if ui.add_enabled(d.page+1<pages,egui::Button::new("›").min_size(Vec2::new(if large{38.}else{22.},if large{32.}else{18.}))).clicked(){d.page+=1;}
    });
    // A fixed-size page avoids hundreds of GPU widgets or generated layers.
    let start=d.page*PAGE;
    let end=(start+PAGE).min(total);
    let columns=if large{((ui.available_width()/85.).floor() as usize).clamp(2,4)}else{((ui.available_width()/70.).floor() as usize).clamp(2,6)};
    let gap=if large{8.}else{4.};
    let height=if large{90.}else{64.};
    let width=((ui.available_width()-(columns-1) as f32*gap)/columns as f32).max(24.);
    let p=theme::palette();
    let mut picked=None;
    for batch in (start..end).collect::<Vec<_>>().chunks(columns){
        ui.horizontal(|ui|{
            ui.spacing_mut().item_spacing.x=gap;
            for &i in batch{
                let crop=d.candidates[i];
                let (r,response)=ui.allocate_exact_size(Vec2::new(width,height),Sense::click());
                response.widget_info(||egui::WidgetInfo::labeled(egui::Role::Button,true,format!("Pose {}",i+1)));
                if response.clicked(){picked=Some(i);}
                let selected=d.marked.contains(&i)||d.recipe.frames.contains(&crop);
                ui.painter().rect_filled(r,if large{9.}else{4.},if selected{p.nav_active_bg}else{p.surface});
                if selected{ui.painter().rect_stroke(r,if large{9.}else{4.},Stroke::new(if large{1.7}else{1.},p.accent),egui::StrokeKind::Inside);}
                let image_box=Rect::from_min_size(r.min+Vec2::splat(if large{6.}else{3.}),Vec2::new((width-if large{12.}else{6.}).max(1.),height-if large{26.}else{18.}));
                let factor=(image_box.width()/crop[2] as f32).min(image_box.height()/crop[3] as f32);
                let fit=Rect::from_center_size(image_box.center(),Vec2::new(crop[2] as f32,crop[3] as f32)*factor);
                ui.painter().image(tex.id(),fit,uv_rect(crop,dim),Color32::WHITE);
                ui.painter().text(r.center_bottom()-Vec2::Y*if large{10.}else{7.},Align2::CENTER_CENTER,format!("#{}",i+1),theme::font_medium(if large{12.}else{10.}),p.text);
                if large&&selected{
                    let n=d.recipe.frames.iter().filter(|f|**f==crop).count();
                    let badge=Rect::from_min_size(r.min+Vec2::new(5.,5.),Vec2::splat(17.));
                    ui.painter().rect_filled(badge,5.,p.accent);
                    ui.painter().text(badge.center(),Align2::CENTER_CENTER,if n>0{n.to_string()}else{"✓".into()},theme::font_bold(10.),p.accent_text);
                }
            }
        });
    }
    if let Some(i)=picked{choose_candidate(d,i);}
}

fn valid_crop(c:Crop,dim:[u32;2])->bool{
    c[2]>0&&c[3]>0&&c[0].checked_add(c[2]).is_some_and(|e|e<=dim[0])
        &&c[1].checked_add(c[3]).is_some_and(|e|e<=dim[1])
}
fn crop_fields(ui:&mut egui::Ui,d:&mut Draft,dim:[u32;2]){
    ui.horizontal_wrapped(|ui|{
        for (i,label) in ["X","Y","W","H"].into_iter().enumerate(){
            ui.label(label);
            ui.add(egui::DragValue::new(&mut d.crop[i]).range(0..=dim[i%2]));
        }
    });
}
fn refinement(ui:&mut egui::Ui,d:&mut Draft,dim:[u32;2]){
    if !d.refine{return;}
    ui.label(format!("{} marked boxes · changes affect only detection candidates",d.marked.len()));
    if ui.add_enabled(d.marked.len()>=2,egui::Button::new("Merge marked boxes")).clicked(){
        let merged=d.marked.iter().filter_map(|i|d.candidates.get(*i).copied()).reduce(detect::union);
        if let Some(crop)=merged{
            d.marked.sort_unstable();d.marked.dedup();
            for i in d.marked.drain(..).rev(){d.candidates.remove(i);}
            d.candidates.push(crop);d.marked.push(d.candidates.len()-1);d.crop=crop;
        }
    }
    if d.marked.len()==1{
        let i=d.marked[0];
        crop_fields(ui,d,dim);
        if ui.button("Replace with exact crop").clicked(){
            if valid_crop(d.crop,dim){d.candidates[i]=d.crop;}else{d.feedback="Crop lies outside source image.".into();}
        }
        ui.add(egui::Slider::new(&mut d.split_percent,1..=99).text("Split at").suffix("%"));
        let mut axis=None;
        ui.horizontal_wrapped(|ui|{
            if ui.button("Split left/right").clicked(){axis=Some(0);}
            if ui.button("Split top/bottom").clicked(){axis=Some(1);}
            if ui.button("Remove candidate").clicked(){d.candidates.remove(i);d.marked.clear();}
        });
        if let Some(axis)=axis{
            if d.marked.len()==1 && d.candidates.len()<detect::MAX_CANDIDATES{
                let c=d.candidates[i];
                let at=(c[axis+2]*d.split_percent/100).max(1);
                if let Some((a,b))=detect::split(c,axis,at){d.candidates[i]=a;d.candidates.insert(i+1,b);d.marked.clear();}
                else{d.feedback="Split must leave two nonempty crops.".into();}
            }
        }
    }
    if ui.button("Done refining").clicked(){d.refine=false;d.marked.clear();}
}

fn add_pose(ui:&mut egui::Ui,s:&mut EditorState,id:&str,d:&mut Draft)->bool{
    let Some(&crop)=d.recipe.frames.get(d.selected)else{return false;};
    let name=format!("{} · Pose {}",d.name,d.selected+1);
    let result=sprite_animation::source(s,id)
        .and_then(|image|sprite_animation::encode_pose(&image,crop,d.recipe.scale,d.recipe.color_key,d.recipe.tolerance))
        .and_then(|out|sprite_animation::insert(ui.ctx(),s,id,&name,out,d.hide));
    match result{
        Ok(pose)=>{
            d.last_pose=Some(pose);
            if d.keep_selecting {
                // Selecting a layer is separate from its timeline visibility.
                // Keep the original hidden (if requested) but selected for
                // the native atlas inspector. The same Draft key/sequence
                // remains valid; each explicit Add click inserts one layer.
                s.select_layer(Some(id.to_owned()));
                s.tab=InspectorTab::ImageStudio;
                s.inspector_open=true;
                d.feedback="Pose added. Keep selecting, or open the latest pose.".into();
                s.status=Some(d.feedback.clone());
            } else {
                s.tab=InspectorTab::LayerActions;
                d.feedback="Pose layer created".into();
            }
            true
        }
        Err(e)=>{d.feedback=e;s.status=Some(d.feedback.clone());false}
    }
}

fn create_gif(ui:&mut egui::Ui,s:&mut EditorState,id:&str,d:&mut Draft)->bool{
    let result=sprite_animation::source(s,id)
        .and_then(|image|sprite_animation::encode(&image,&d.recipe))
        .and_then(|out|sprite_animation::insert(ui.ctx(),s,id,&d.name,out,d.hide));
    match result{
        Ok(_)=>{s.tab=InspectorTab::LayerActions;d.feedback="GIF layer created".into();true}
        Err(e)=>{d.feedback=e;s.status=Some(d.feedback.clone());false}
    }
}

fn controls(ui:&mut egui::Ui,s:&mut EditorState,id:&str,d:&mut Draft) {
    let Some((tex,dim))=s.image_previews.get(id).cloned() else {
        ui.label("Preparing original sprite sheet preview…"); return;
    };
    let p=theme::palette();
    ui.label(egui::RichText::new("SPRITE SHEET / FRAME SEQUENCE").font(theme::font_mono_semibold(10.)).color(p.text_muted));
    ui.label("Tap detected sprites in playback order. Add one pose or a complete GIF; no layers are generated during detection.");
    ui.horizontal_wrapped(|ui|{
        ui.selectable_value(&mut d.mode,Mode::Detected,"Auto detect");
        ui.selectable_value(&mut d.mode,Mode::Grid,"Grid cells");
        ui.selectable_value(&mut d.mode,Mode::Manual,"Manual crop");
    });
    d.cols=d.cols.clamp(1,dim[0].min(128).max(1));d.rows=d.rows.clamp(1,dim[1].min(128).max(1));
    if d.mode==Mode::Detected{
        if ui.checkbox(&mut d.detect_grid,"Keep grid cell anchors").changed(){d.auto_grid=false;d.scanned=false;}
        if !d.detect_grid{
            ui.horizontal_wrapped(|ui|{
                ui.label("Join gap");
                ui.add(egui::DragValue::new(&mut d.join_gap).range(0..=16));
                ui.label("Min pixels");
                ui.add(egui::DragValue::new(&mut d.min_pixels).range(1..=10000));
                ui.label("Min side");
                ui.add(egui::DragValue::new(&mut d.min_side).range(1..=128));
            });
        }
    }
    if d.mode==Mode::Grid || d.mode==Mode::Detected&&d.detect_grid {
        ui.horizontal_wrapped(|ui|{
            ui.label("Columns");
            ui.add(egui::DragValue::new(&mut d.cols).range(1..=dim[0].min(128)));
            ui.label("Rows");
            ui.add(egui::DragValue::new(&mut d.rows).range(1..=dim[1].min(128)));
        });
    }
    if d.mode==Mode::Detected {
        ui.horizontal_wrapped(|ui|{
            if ui.button("Detect / Refresh").clicked(){d.scanned=false;}
            if ui.selectable_label(d.refine,"Refine boxes").clicked(){d.refine=!d.refine;d.marked.clear();}
        });
        if !d.scanned{scan(s,id,d);}
        ui.label(egui::RichText::new(&d.feedback).small().color(p.text_muted));
    }
    ui.add(egui::Slider::new(&mut d.zoom,1.0..=12.0).text("Zoom"));
    ui.add(egui::Slider::new(&mut d.pan[0],0.0..=1.0).text("Pan X"));
    ui.add(egui::Slider::new(&mut d.pan[1],0.0..=1.0).text("Pan Y"));
    ui.label(format!("{} × {} px",dim[0],dim[1]));
    atlas(ui,s,id,&tex,dim,d);
    let mut quick_pose=false;
    let mut open_pose=false;
    let can_open_pose=d.last_pose.as_ref().is_some_and(|id|s.active_layers().iter().any(|l|l.id==*id));
    ui.horizontal_wrapped(|ui|{
        ui.label(format!("{} chosen",d.recipe.frames.len()));
        quick_pose=ui.add_enabled(!d.recipe.frames.is_empty(),egui::Button::new("Add pose")).clicked();
        if can_open_pose {
            open_pose=ui.button("Open pose").clicked();
        }
    });
    ui.checkbox(&mut d.keep_selecting,"Keep selecting after Add pose");
    if open_pose {
        s.select_layer(d.last_pose.clone());
        s.tab=InspectorTab::LayerActions;
        return;
    }
    if quick_pose && add_pose(ui,s,id,d){return;}
    if d.mode==Mode::Manual{
        ui.label("Exact source pixel crop:");
        crop_fields(ui,d,dim);
        if ui.button("Add this rectangle").clicked(){
            let crop=d.crop;
            if valid_crop(crop,dim){append(d,crop);}
            else{d.feedback="Crop lies outside source image.".into();}
        }
    } else if d.mode==Mode::Detected{
        candidate_browser(ui,&tex,dim,d);
        refinement(ui,d,dim);
    }
    ui.separator();
    ui.label(egui::RichText::new(format!("{} ordered frames",d.recipe.frames.len())).strong());
    egui::ScrollArea::horizontal().id_salt("sprite-order").show(ui,|ui|{
        ui.horizontal(|ui|{
            for (i,crop) in d.recipe.frames.iter().enumerate(){
                let (r,res)=ui.allocate_exact_size(Vec2::new(52.,58.),Sense::click());
                if res.clicked(){d.selected=i;}
                let box_r=Rect::from_min_size(r.min,Vec2::new(r.width(),42.));
                ui.painter().rect_filled(r,3.,if d.selected==i {p.nav_active_bg}else{p.surface});
                let ratio=(box_r.width()/crop[2] as f32).min(box_r.height()/crop[3] as f32);
                let draw=Rect::from_center_size(box_r.center(),Vec2::new(crop[2] as f32,crop[3] as f32)*ratio);
                ui.painter().image(tex.id(),draw,uv_rect(*crop,dim),Color32::WHITE);
                ui.painter().text(r.center_bottom()-Vec2::Y*8.,Align2::CENTER_CENTER,
                    format!("{}",i+1),theme::font_medium(11.),p.text);
            }
        });
    });
    if !d.recipe.frames.is_empty(){
        d.selected=d.selected.min(d.recipe.frames.len()-1);
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(d.selected>0,egui::Button::new("← Earlier")).clicked(){
                d.recipe.frames.swap(d.selected,d.selected-1);d.selected-=1;
            }
            if ui.add_enabled(d.selected+1<d.recipe.frames.len(),egui::Button::new("Later →")).clicked(){
                d.recipe.frames.swap(d.selected,d.selected+1);d.selected+=1;
            }
            if ui.button("Remove frame").clicked(){
                d.recipe.frames.remove(d.selected);
                d.selected=d.selected.min(d.recipe.frames.len().saturating_sub(1));
            }
            if ui.button("Clear sequence").clicked(){d.recipe.frames.clear();d.selected=0;}
        });
    }
    ui.separator();
    ui.horizontal_wrapped(|ui|{
        if ui.selectable_label(d.pick_key,"Pick transparent color").clicked(){d.pick_key=!d.pick_key;}
        if let Some(rgb)=d.recipe.color_key{
            let (r,_)=ui.allocate_exact_size(Vec2::splat(20.),Sense::hover());
            ui.painter().rect_filled(r,3.,Color32::from_rgb(rgb[0],rgb[1],rgb[2]));
            if ui.button("Clear key").clicked(){d.recipe.color_key=None;d.pick_key=false;d.scanned=false;}
        }
    });
    if d.recipe.color_key.is_some(){
        ui.add(egui::Slider::new(&mut d.recipe.tolerance,0..=128).text("Key tolerance"));
    }
    speed_control(ui,d);
    ui.collapsing("Advanced · frame rate",|ui|{ui.add(egui::Slider::new(&mut d.recipe.fps,1..=60).text("Frames / second"));});
    ui.add(egui::Slider::new(&mut d.recipe.scale,1..=8).text("Pixel scale").suffix("×"));
    ui.label("Source loop preview · key color applied when creating");
    preview(ui,&tex,dim,d);
    ui.text_edit_singleline(&mut d.name);
    ui.checkbox(&mut d.hide,"Hide original sheet (keep source)");
    if ui.add_enabled(!d.recipe.frames.is_empty(),egui::Button::new("Add selected pose · PNG").min_size(Vec2::new(ui.available_width(),32.))).clicked(){
        if add_pose(ui,s,id,d){return;}
    }
    if ui.add_enabled(!d.recipe.frames.is_empty(),egui::Button::new("Create looping GIF layer").min_size(Vec2::new(ui.available_width(),36.))).clicked(){
        // Synchronously bounded to 16M total output pixels and 20MiB media;
        // input and output are verified before timeline insertion.
        create_gif(ui,s,id,d);
    }
    if !d.feedback.is_empty(){ui.label(&d.feedback);}
}

/// True mobile picker workspace. It replaces the ordinary preview, timeline
/// and properties column only while the atlas selector itself is open.
pub(crate) fn workspace_active(ctx:&egui::Context,s:&EditorState)->bool{
    if s.tab!=InspectorTab::ImageStudio||!s.inspector_open{return false;}
    let Some(id)=s.selected_layer.as_ref()else{return false;};
    let key=egui::Id::new(("sprite-animator",&s.project.id,id));
    ctx.data(|data|data.get_temp::<bool>(key)).unwrap_or(false)
}

fn picker_tabs(ui:&mut egui::Ui,d:&mut Draft){
    let p=theme::palette();
    let width=((ui.available_width()-8.)/3.).max(44.);
    ui.horizontal(|ui|{
        ui.spacing_mut().item_spacing.x=4.;
        for (page,title) in [(PickerPage::Poses,"Poses"),(PickerPage::Sheet,"Sheet"),(PickerPage::Options,"Options")]{
            let active=d.picker_page==page;
            let button=egui::Button::new(egui::RichText::new(title).font(theme::font_medium(13.))
                .color(if active{p.accent}else{p.text}))
                .fill(if active{p.nav_active_bg}else{p.surface}).corner_radius(7.);
            if ui.add_sized([width,39.],button).clicked(){d.picker_page=page;}
        }
    });
}

fn picker_options(ui:&mut egui::Ui,s:&EditorState,id:&str,d:&mut Draft,dim:[u32;2]){
    let p=theme::palette();
    ui.label(egui::RichText::new("SPRITE DETECTION").font(theme::font_mono_semibold(10.)).color(p.text_muted));
    ui.horizontal_wrapped(|ui|{
        for (mode,label) in [(Mode::Detected,"Auto detect"),(Mode::Grid,"Grid"),(Mode::Manual,"Manual crop")]{
            if ui.add_sized([90.,32.],egui::Button::selectable(d.mode==mode,label)).clicked(){
                d.mode=mode;
                if mode!=Mode::Detected{d.picker_page=PickerPage::Sheet;}
            }
        }
    });
    if d.mode==Mode::Detected{
        if ui.checkbox(&mut d.detect_grid,"Keep grid cell anchors").changed(){d.auto_grid=false;}
        if !d.detect_grid{
            ui.add(egui::Slider::new(&mut d.join_gap,0..=16).text("Join gap"));
            ui.add(egui::DragValue::new(&mut d.min_pixels).range(1..=10000).prefix("Minimum pixels "));
            ui.add(egui::DragValue::new(&mut d.min_side).range(1..=128).prefix("Minimum crop side "));
        }
    }
    if d.mode==Mode::Grid || (d.mode==Mode::Detected&&d.detect_grid){
        ui.horizontal(|ui|{
            ui.add(egui::DragValue::new(&mut d.cols).range(1..=dim[0].min(128)).prefix("Columns "));
            ui.add(egui::DragValue::new(&mut d.rows).range(1..=dim[1].min(128)).prefix("Rows "));
        });
    }
    ui.horizontal_wrapped(|ui|{
        if ui.button("Pick background color").clicked(){d.pick_key=true;d.picker_page=PickerPage::Sheet;}
        if let Some(rgb)=d.recipe.color_key{
            let (r,_)=ui.allocate_exact_size(Vec2::splat(28.),Sense::hover());
            ui.painter().rect_filled(r,4.,Color32::from_rgb(rgb[0],rgb[1],rgb[2]));
            if ui.button("Clear key").clicked(){d.recipe.color_key=None;d.pick_key=false;}
        }
    });
    if d.recipe.color_key.is_some(){ui.add(egui::Slider::new(&mut d.recipe.tolerance,0..=128).text("Key tolerance"));}
    if d.mode==Mode::Detected {
        if ui.add_sized([ui.available_width(),40.],egui::Button::new("Refresh detection")).clicked(){
            scan(s,id,d);d.picker_page=PickerPage::Poses;
        }
        if ui.checkbox(&mut d.refine,"Refine candidate boxes").changed(){
            d.marked.clear();
            if d.refine{d.picker_page=PickerPage::Sheet;}
        }
    }
    ui.separator();
    ui.label(egui::RichText::new("OUTPUT SETTINGS").font(theme::font_mono_semibold(10.)).color(p.text_muted));
    ui.label("Layer name");
    ui.text_edit_singleline(&mut d.name);
    speed_control(ui,d);
    ui.collapsing("Advanced · frame rate",|ui|{ui.add(egui::Slider::new(&mut d.recipe.fps,1..=60).text("Frames / second"));});
    ui.add(egui::Slider::new(&mut d.recipe.scale,1..=8).text("Pixel scale").suffix("×"));
    ui.checkbox(&mut d.hide,"Hide source after adding");
    ui.checkbox(&mut d.keep_selecting,"Keep selecting after Add pose");
}

fn picker_sheet(ui:&mut egui::Ui,s:&EditorState,id:&str,tex:&egui::TextureHandle,dim:[u32;2],d:&mut Draft){
    ui.horizontal_wrapped(|ui|{
        if ui.add_sized([90.,32.],egui::Button::selectable(d.view_controls,"View controls")).clicked(){d.view_controls=!d.view_controls;}
        if d.mode==Mode::Detected{
            if ui.add_sized([88.,32.],egui::Button::selectable(d.refine,"Refine boxes")).clicked(){d.refine=!d.refine;d.marked.clear();}
        }
        if d.pick_key{ui.label("Tap the background");}
        else if d.mode==Mode::Manual{ui.label("Drag a crop");}
        else{ui.label("Tap a sprite");}
    });
    if d.view_controls{
        ui.add(egui::Slider::new(&mut d.zoom,1.0..=12.0).text("Zoom"));
        ui.add(egui::Slider::new(&mut d.pan[0],0.0..=1.0).text("Pan X"));
        ui.add(egui::Slider::new(&mut d.pan[1],0.0..=1.0).text("Pan Y"));
    }
    atlas(ui,s,id,tex,dim,d);
    if d.mode==Mode::Manual{
        ui.label("Exact source pixel crop:");
        crop_fields(ui,d,dim);
        if ui.button("Add this rectangle").clicked(){
            let crop=d.crop;
            if valid_crop(crop,dim){append(d,crop);}
            else{d.feedback="Crop lies outside source image.".into();}
        }
    }
    if d.mode==Mode::Detected{refinement(ui,d,dim);}
}

fn picker_footer(ui:&mut egui::Ui,s:&mut EditorState,id:&str,tex:&egui::TextureHandle,dim:[u32;2],d:&mut Draft){
    let p=theme::palette();
    ui.horizontal(|ui|{
        ui.label(egui::RichText::new(format!("Sequence · {} frames",d.recipe.frames.len())).font(theme::font_bold(14.)));
        if ui.small_button(format!("{:.2}× speed",speed_ratio(d))).clicked(){d.picker_page=PickerPage::Options;}
        if d.last_pose.as_ref().is_some_and(|id|s.active_layers().iter().any(|l|l.id==*id)){
            if ui.small_button("Open pose").clicked(){s.select_layer(d.last_pose.clone());s.tab=InspectorTab::LayerActions;return;}
        }
    });
    if d.recipe.frames.is_empty(){
        let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),54.),Sense::hover());
        ui.painter().rect_filled(rect,7.,p.surface);
        ui.painter().text(rect.center(),Align2::CENTER_CENTER,"Tap poses to build a sequence",theme::font_medium(12.),p.text_muted);
    }else{
        egui::ScrollArea::horizontal().id_salt("sprite-full-order").show(ui,|ui|{
            ui.horizontal(|ui|{
                for (i,&crop) in d.recipe.frames.iter().enumerate(){
                    let (r,res)=ui.allocate_exact_size(Vec2::new(54.,55.),Sense::click());
                    if res.clicked(){d.selected=i;}
                    ui.painter().rect_filled(r,6.,if i==d.selected{p.nav_active_bg}else{p.surface});
                    if i==d.selected{ui.painter().rect_stroke(r,6.,Stroke::new(1.5,p.accent),egui::StrokeKind::Inside);}
                    let box_r=Rect::from_min_size(r.min+Vec2::splat(3.),Vec2::new(48.,36.));
                    let scale=(box_r.width()/crop[2] as f32).min(box_r.height()/crop[3] as f32);
                    let fit=Rect::from_center_size(box_r.center(),Vec2::new(crop[2] as f32,crop[3] as f32)*scale);
                    ui.painter().image(tex.id(),fit,uv_rect(crop,dim),Color32::WHITE);
                    ui.painter().text(r.center_bottom()-Vec2::Y*8.,Align2::CENTER_CENTER,format!("{}",i+1),theme::font_medium(10.),p.text);
                }
            });
        });
        d.selected=d.selected.min(d.recipe.frames.len()-1);
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(d.selected>0,egui::Button::new("‹ Move").min_size(Vec2::new(54.,28.))).clicked(){
                d.recipe.frames.swap(d.selected,d.selected-1);d.selected-=1;
            }
            if ui.add_enabled(d.selected+1<d.recipe.frames.len(),egui::Button::new("Move ›").min_size(Vec2::new(54.,28.))).clicked(){
                d.recipe.frames.swap(d.selected,d.selected+1);d.selected+=1;
            }
            if ui.add_sized([56.,28.],egui::Button::new("Remove")).clicked(){
                d.recipe.frames.remove(d.selected);d.selected=d.selected.min(d.recipe.frames.len().saturating_sub(1));
            }
            if ui.add_sized([50.,28.],egui::Button::new("Clear")).clicked(){d.recipe.frames.clear();d.selected=0;}
        });
    }
    ui.horizontal(|ui|{
        ui.checkbox(&mut d.keep_selecting,"Keep selecting");
        if d.feedback.starts_with("Pose added"){ui.label(egui::RichText::new("Pose added").small().color(p.accent));}
    });
    let enabled=!d.recipe.frames.is_empty();
    let width=((ui.available_width()-6.)/2.).max(48.);
    let mut pose=false;let mut gif=false;
    ui.horizontal(|ui|{
        ui.spacing_mut().item_spacing.x=6.;
        pose=ui.add_enabled_ui(enabled,|ui|ui.add_sized([width,42.],egui::Button::new(egui::RichText::new("Add pose").font(theme::font_bold(14.)).color(p.accent)).fill(p.nav_active_bg).corner_radius(9.))).inner.clicked();
        gif=ui.add_enabled_ui(enabled,|ui|ui.add_sized([width,42.],egui::Button::new(egui::RichText::new("Create GIF").font(theme::font_bold(14.)).color(p.accent_text)).fill(p.accent).corner_radius(9.))).inner.clicked();
    });
    if pose{add_pose(ui,s,id,d);}
    if gif{create_gif(ui,s,id,d);}
}

pub(crate) fn mobile_workspace(root:&mut egui::Ui,s:&mut EditorState)->bool{
    if !workspace_active(root.ctx(),s){return false;}
    let Some(id)=s.selected_layer.clone()else{return false;};
    let key=egui::Id::new(("sprite-animator",&s.project.id,&id));
    let draft_key=key.with("draft");
    let mut d=root.ctx().data(|data|data.get_temp::<Draft>(draft_key)).unwrap_or_default();
    let p=theme::palette();
    let area=root.available_rect_before_wrap();
    root.painter_at(area).rect_filled(area,0.,p.outer);
    s.playing=false;
    let mut back=root.ctx().input(|i|i.key_pressed(egui::Key::Escape)||i.key_pressed(egui::Key::BrowserBack))&&!root.ctx().egui_wants_keyboard_input();
    if back{root.ctx().data_mut(|data|data.insert_temp(key,false));return true;}
    let Some((tex,dim))=s.image_previews.get(&id).cloned()else{
        if root.button("‹ Image tools").clicked(){root.ctx().data_mut(|data|data.insert_temp(key,false));}
        root.label("Preparing sprite sheet…");
        return true;
    };
    if d.mode==Mode::Detected&&!d.scanned{scan(s,&id,&mut d);}
    let footer_height=if area.width()<350.{236.}else{214.};
    let split=(area.bottom()-footer_height).max(area.top()+95.);
    let body=Rect::from_min_max(area.min,Pos2::new(area.right(),split));
    let foot=Rect::from_min_max(Pos2::new(area.left(),split),area.max);
    root.scope_builder(egui::UiBuilder::new().max_rect(body.shrink2(Vec2::new(12.,8.))),|ui|{
        ui.set_clip_rect(body.intersect(ui.clip_rect()));
        ui.set_width((body.width()-24.).max(32.));
        ui.horizontal(|ui|{
            back=ui.add_sized([100.,38.],egui::Button::new("‹ Image tools").corner_radius(8.)).clicked();
            ui.label(egui::RichText::new("Sprite Picker").font(theme::font_bold(19.)).color(p.text));
        });
        let source=s.selected().map(|l|l.name.as_str()).unwrap_or("Sprite sheet");
        ui.label(egui::RichText::new(format!("{source} · {} × {} px",dim[0],dim[1])).small().color(p.text_muted));
        picker_tabs(ui,&mut d);
        ui.add_space(5.);
        let height=ui.available_height().max(10.);
        egui::ScrollArea::vertical().id_salt(("sprite-picker-page",d.picker_page as u8))
            .max_height(height).auto_shrink([false,false]).show(ui,|ui|{
            match d.picker_page{
                PickerPage::Poses=>{
                    if d.mode==Mode::Detected{
                        ui.label(egui::RichText::new("Tap a sprite to add it to the sequence").small().color(p.text_muted));
                        if d.candidates.is_empty(){
                            ui.label("No detected sprites. Try Sheet or adjust Options.");
                        }else{candidate_browser_sized(ui,&tex,dim,&mut d,true);}
                        if d.refine{refinement(ui,&mut d,dim);}
                        ui.add_space(7.);
                        loop_preview_card(ui,&tex,dim,&mut d);
                    }else{
                        ui.label("Select from the sheet in Grid or Manual mode.");
                        if ui.add_sized([ui.available_width(),44.],egui::Button::new("Open sheet")).clicked(){d.picker_page=PickerPage::Sheet;}
                    }
                }
                PickerPage::Sheet=>picker_sheet(ui,s,&id,&tex,dim,&mut d),
                PickerPage::Options=>picker_options(ui,s,&id,&mut d,dim),
            }
            if !d.feedback.is_empty(){ui.label(egui::RichText::new(&d.feedback).small().color(p.text_muted));}
        });
    });
    if back {
        root.ctx().data_mut(|data|{data.insert_temp(key,false);data.insert_temp(draft_key,d);});
        return true;
    }
    root.painter_at(foot).rect_filled(foot,0.,p.panel);
    root.painter_at(foot).line_segment([foot.left_top(),foot.right_top()],Stroke::new(1.,p.border));
    root.scope_builder(egui::UiBuilder::new().max_rect(foot.shrink2(Vec2::new(12.,8.))),|ui|{
        ui.set_clip_rect(foot.intersect(ui.clip_rect()));
        ui.set_width((foot.width()-24.).max(32.));
        picker_footer(ui,s,&id,&tex,dim,&mut d);
    });
    root.ctx().data_mut(|data|data.insert_temp(draft_key,d));
    true
}

/// Mount inside Image Studio so all existing platform layouts and mobile Back
/// behavior remain intact. The actual atlas chooser is an inline page.
pub(super) fn draw_if_open(ui:&mut egui::Ui,s:&mut EditorState)->bool{
    let Some(id)=s.selected_layer.clone() else{return false};
    let key=egui::Id::new(("sprite-animator",&s.project.id,&id));
    let state_key=key.with("draft");
    let mut open=ui.ctx().data(|d|d.get_temp::<bool>(key)).unwrap_or(false);
    if ui.button(if open{"← Image tools"}else{"Sprite Animator · select frames"}).clicked(){open=!open;}
    ui.ctx().data_mut(|d|d.insert_temp(key,open));
    if !open{return false;}
    let mut draft=ui.ctx().data(|d|d.get_temp::<Draft>(state_key)).unwrap_or_default();
    egui::ScrollArea::vertical().id_salt(key).auto_shrink([false,false]).show(ui,|ui|{
        controls(ui,s,&id,&mut draft);
    });
    ui.ctx().data_mut(|d|d.insert_temp(state_key,draft));
    true
}

/// Synthetic, original pixel-art fixture used only for native UI capture.
/// No proprietary user media is needed on the CI runner.
#[cfg(test)]
pub(crate) fn capture_fixture(ctx: &egui::Context, s: &mut EditorState) {
    use image::{Rgba, RgbaImage};
    if let Some(path)=std::env::var_os("EXOMOTION_SPRITE_SHEET_FIXTURE"){
        let bytes=std::fs::read(path).expect("locally supplied irregular sprite sheet");
        let asset=crate::media::Asset::read("User-provided sprite sheet",bytes).unwrap();
        let mut d=Draft::default();
        d.name="Select an individual pose".into();
        d.recipe.tolerance=32;
        d.min_pixels=32;
        d.min_side=8;
        d.join_gap=2;
        d.pan=[0.5,0.1];
        seed_capture(ctx,s,asset,d);
        return;
    }
    // Local, owner-provided source pack for actual Sonic screenshots; the
    // hosted CI workflow never uploads or downloads proprietary artwork.
    if let Some(path) = std::env::var_os("EXOMOTION_SONIC_PACK_FIXTURE") {
        let base = std::path::PathBuf::from(path);
        let exact = base.join("characters/sonic");
        let parts = if exact.join("sprite-sheet.webp").is_file() {
            exact
        } else {
            base.join("Sonic-Packs/characters/sonic")
        };
        let sheet = std::fs::read(parts.join("sprite-sheet.webp"))
            .expect("locally provided Sonic sprite sheet");
        let index: serde_json::Value = serde_json::from_slice(
            &std::fs::read(parts.join("sprite-index.json")).expect("local atlas index")
        ).expect("valid local atlas index");
        let asset = crate::media::Asset::read("Sonic · sprite sheet.webp",sheet).unwrap();
        let cols: u32 = serde_json::from_value(index["columns"].clone()).unwrap();
        let rows: u32 = serde_json::from_value(index["rows"].clone()).unwrap();
        let cell: u32 = serde_json::from_value(index["cellSize"].clone()).unwrap();
        assert_eq!([cols * cell,rows * cell],[asset.width,asset.height]);
        let mut d = Draft::default();
        d.cols = cols;
        d.rows = rows;
        d.detect_grid=true;
        d.pan = [0.5,0.10];
        d.name = "Sonic · Fast run cycle".into();
        d.recipe.frames = [33,34,35,36].into_iter().map(|id| {
            let frame = index["frames"].as_array().unwrap().iter()
                .find(|f|f["id"]==id).expect("fast run frame ID");
            let rect: [u32;4] = serde_json::from_value(frame["cellRect"].clone()).unwrap();
            assert_eq!(rect,grid_rect(id as u32 % cols,id as u32 / cols,cols,rows,[asset.width,asset.height]));
            rect
        }).collect();
        d.recipe.fps=12;
        d.recipe.scale=3;
        d.selected=1;
        seed_capture(ctx,s,asset,d);
        return;
    }
    let mut sheet = RgbaImage::new(192, 96);
    // Four poses in each row. The synthetic runner is a teal-jacket courier
    // with an amber cap; no commercial character art is reproduced.
    for i in 0..8u32 {
        let ox = (i % 4) * 48;
        let oy = (i / 4) * 48;
        let mut block = |x: i32, y: i32, w: i32, h: i32, c: [u8; 4]| {
            for yy in y..y+h {
                for xx in x..x+w {
                    if (0..48).contains(&xx) && (0..48).contains(&yy) {
                        sheet.put_pixel(ox+xx as u32,oy+yy as u32,Rgba(c));
                    }
                }
            }
        };
        let phase = [0,4,0,-4][(i%4) as usize];
        let shade = [17,38,55,255];
        let cloth = [33,181,168,255];
        let cap = [245,166,55,255];
        let face = [249,204,153,255];
        let shift = (i / 4) as i32 * 2;
        // Softly irregular silhouettes, but intentionally integer pixel edges.
        block(13,7+shift,17,13,shade);
        block(15,5+shift,14,7,cap);
        block(26,10+shift,9,3,cap);
        block(22,11+shift,8,8,face);
        block(27,12+shift,2,2,shade);
        block(15,20+shift,15,14,shade);
        block(17,21+shift,12,10,cloth);
        block(10+phase,23+shift,9,5,cloth);
        block(8+phase,25+shift,5,4,face);
        block(26-phase,25+shift,7,4,shade);
        block(32-phase,27+shift,4,4,face);
        block(17+phase,32+shift,5,8,shade);
        block(25-phase,32+shift,5,8,shade);
        block(15+phase,40+shift,9,4,cap);
        block(24-phase,40+shift,9,4,cap);
        block(15+phase,44+shift,9,2,[218,230,224,255]);
        block(24-phase,44+shift,9,2,[218,230,224,255]);
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(sheet)
        .write_to(&mut bytes,image::ImageFormat::Png).unwrap();
    let asset = crate::media::Asset::read("Courier sprite sheet.png",bytes.into_inner()).unwrap();
    let mut d = Draft::default();
    d.rows=2;
    d.cols=4;
    d.detect_grid=true;
    d.name="Courier · Run cycle".into();
    d.recipe.frames=(0..4).map(|x|[x*48,0,48,48]).collect();
    d.recipe.fps=12;
    d.recipe.scale=3;
    d.selected=1;
    seed_capture(ctx,s,asset,d);
}

#[cfg(test)]
fn seed_capture(ctx:&egui::Context,s:&mut EditorState,asset:crate::media::Asset,mut d:Draft) {
    let id = asset.insert(ctx,s).unwrap();
    scan(s,&id,&mut d);
    assert!(!d.candidates.is_empty(),"Fixture detector should find nonempty sprites");
    if d.detect_grid && d.cols==12 && d.rows==19 {
        assert_eq!(d.candidates.len(),175,"Known Sonic atlas nonempty cells");
        assert!(d.recipe.frames.iter().all(|r|d.candidates.contains(r)));
    }
    if std::env::var_os("EXOMOTION_SPRITE_SHEET_FIXTURE").is_some()
        && [asset.width,asset.height]==[847,2048] {
        // Test-only selection from the first visible character row of the
        // supplied reference. It must correspond to actual detected boxes.
        for point in [[35,210],[75,210],[113,210],[153,210]] {
            if let Some((i,&crop))=d.candidates.iter().enumerate()
                .filter(|(_,c)|detect::contains(**c,point))
                .min_by_key(|(_,c)|c[2]*c[3]) {
                if d.recipe.frames.is_empty(){d.page=i/12;}
                d.recipe.frames.push(crop);
            }
        }
        d.selected=d.recipe.frames.len().saturating_sub(1);
    }
    let key = egui::Id::new(("sprite-animator",&s.project.id,&id));
    ctx.data_mut(|data| {
        data.insert_temp(key,true);
        data.insert_temp(key.with("draft"),d);
    });
    s.tab=InspectorTab::ImageStudio;
    s.inspector_open=true;
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn grid_and_manual_source_pixel_coordinates_are_exact(){
        assert_eq!(grid_rect(2,1,3,2,[10,7]),[6,3,4,4]);
        assert_eq!(at([7,8],[4,2]),[4,2,4,7]);
        let view=Rect::from_min_size(Pos2::ZERO,Vec2::splat(100.));
        let uv=Rect::from_min_max(Pos2::new(0.25,0.25),Pos2::new(0.75,0.75));
        assert_eq!(source_pos(Pos2::new(50.,50.),view,uv,[200,100]),[100,50]);
    }

    #[test]
    fn workspace_sprite_picker_repeated_pose_clicks_keep_source_and_draft(){
        use image::{AnimationDecoder,Rgba,RgbaImage};
        let ctx=egui::Context::default();
        theme::apply(&ctx);
        let project=exomotion_shared::project::Project::new("picker-test","Picker test",96,64,
            exomotion_shared::project::FrameRate{numerator:30,denominator:1});
        let mut state=EditorState::new(project,None);
        let pixels=RgbaImage::from_fn(64,32,|x,y|{
            if !(5..27).contains(&y)||!(5..27).contains(&(x%32)){Rgba([0,0,0,0])}
            else if x<32{Rgba([250,20,10,255])}else{Rgba([15,40,240,255])}
        });
        let mut bytes=std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(pixels).write_to(&mut bytes,image::ImageFormat::Png).unwrap();
        let asset=crate::media::Asset::read("Two poses.png",bytes.into_inner()).unwrap();
        let mut d=Draft::default();d.detect_grid=true;d.cols=2;d.rows=1;
        seed_capture(&ctx,&mut state,asset,d);
        let source=state.selected_layer.clone().unwrap();
        let source_uri=state.selected().unwrap().source.clone();
        let key=egui::Id::new(("sprite-animator",&state.project.id,&source)).with("draft");
        let atlas_key=egui::Id::new(("sprite-test-atlas",&state.project.id,source.as_str()));
        let mut ticks=0;
        let mut draw=|s:&mut EditorState,events:Vec<egui::Event>|{
            ticks+=1;
            let output=ctx.run_ui(egui::RawInput{
                screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(390.,1200.))),
                time:Some(ticks as f64*0.2),events,..Default::default()
            },|ui|{assert!(draw_if_open(ui,s));});
            let labels=output.shapes.iter().filter_map(|sh|match &sh.shape{
                egui::Shape::Text(t)=>{
                    let r=Rect::from_min_size(t.pos,t.galley.size());
                    r.intersects(sh.clip_rect).then_some((t.galley.text().to_string(),r.center()))
                },_=>None,
            }).collect::<Vec<_>>();
            output.drop_without_applying_deltas();
            labels
        };
        let click=|draw:&mut dyn FnMut(&mut EditorState,Vec<egui::Event>)->Vec<(String,Pos2)>,s:&mut EditorState,pos:Pos2|{
            for pressed in [true,false]{
                draw(s,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{
                    pos,button:egui::PointerButton::Primary,pressed,modifiers:egui::Modifiers::NONE
                }]);
            }
        };
        let label=|rows:Vec<(String,Pos2)>,name:&str|rows.into_iter().find(|(v,_)|v==name)
            .unwrap_or_else(||panic!("Missing native sprite control: {name}")).1;
        let atlas_pos=|crop:Crop|{
            let (view,uv,dim)=ctx.data(|d|d.get_temp::<(Rect,Rect,[u32;2])>(atlas_key)).unwrap();
            screen_rect(uv_rect(crop,dim),uv,view).center()
        };
        let a=[0,0,32,32];let b=[32,0,32,32];
        let mut created=Vec::new();
        for (index,crop) in [a,b].into_iter().enumerate(){
            draw(&mut state,vec![]);
            click(&mut draw,&mut state,atlas_pos(crop));
            assert_eq!(state.active_layers().len(),index+1,"Selection itself creates no layer");
            let add=label(draw(&mut state,vec![]),"Add pose");
            click(&mut draw,&mut state,add);
            assert_eq!(state.active_layers().len(),index+2,"Exactly one layer per Add click");
            assert_eq!(state.selected_layer.as_deref(),Some(source.as_str()));
            assert_eq!(state.tab,InspectorTab::ImageStudio);
            let source_layer=state.selected().unwrap();
            assert!(!source_layer.visible);assert_eq!(source_layer.source,source_uri);
            let saved=ctx.data(|d|d.get_temp::<Draft>(key)).unwrap();
            assert_eq!(saved.candidates,vec![a,b]);
            assert_eq!(saved.recipe.frames.len(),index+1);
            assert_eq!(saved.recipe.frames[index],crop);
            assert_eq!(saved.page,0);
            let id=saved.last_pose.unwrap();
            let result=state.active_layers().iter().find(|l|l.id==id).unwrap();
            let (_,payload)=result.source.as_ref().unwrap().split_once(',').unwrap();
            let im=crate::media::decode_image(&crate::media::raw(payload).unwrap()).unwrap().into_rgba8();
            assert_eq!(im.get_pixel(16,16).0,if index==0{[250,20,10,255]}else{[15,40,240,255]});
            created.push(id);
        }
        assert_ne!(created[0],created[1]);
        // Explicit Open pose temporarily exits, reselecting the sheet
        // restores its draft instead of losing already chosen frame order.
        let open=label(draw(&mut state,vec![]),"Open pose");
        click(&mut draw,&mut state,open);
        assert_eq!(state.selected_layer.as_ref(),Some(&created[1]));
        assert_eq!(state.tab,InspectorTab::LayerActions);
        state.select_layer(Some(source.clone()));state.tab=InspectorTab::ImageStudio;
        draw(&mut state,vec![]);
        click(&mut draw,&mut state,atlas_pos(a)); // deliberately repeat first pose
        let saved=ctx.data(|d|d.get_temp::<Draft>(key)).unwrap();
        assert_eq!(saved.recipe.frames,vec![a,b,a]);
        assert_eq!(state.active_layers().len(),3);
        let create=label(draw(&mut state,vec![]),"Create looping GIF layer");
        click(&mut draw,&mut state,create);
        assert_eq!(state.active_layers().len(),4);
        let (_,payload)=state.selected().unwrap().source.as_ref().unwrap().split_once(',').unwrap();
        let decoded=image::codecs::gif::GifDecoder::new(std::io::Cursor::new(crate::media::raw(payload).unwrap())).unwrap()
            .into_frames().collect_frames().unwrap();
        assert_eq!(decoded.len(),3);
        assert_eq!(decoded[0].buffer().get_pixel(16,16),decoded[2].buffer().get_pixel(16,16));
        let original=state.active_layers().iter().find(|l|l.id==source).unwrap();
        assert_eq!(original.source,source_uri);
        assert!(created.iter().all(|id|state.active_layers().iter().any(|l|l.id==*id)));
    }
}
