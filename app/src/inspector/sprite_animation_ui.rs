//! Responsive native atlas selector. No browser or external conversion tool.
use super::*;
use crate::sprite_animation::{self, Recipe, MAX_FRAMES};

#[derive(Clone)]
struct Draft {
    rows: u32,
    cols: u32,
    manual: bool,
    zoom: f32,
    pan: [f32; 2],
    drag_start: Option<[u32; 2]>,
    crop: [u32; 4],
    pick_key: bool,
    recipe: Recipe,
    selected: usize,
    name: String,
    hide: bool,
    feedback: String,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            rows: 1, cols: 4, manual: false, zoom: 1., pan: [0.5,0.5],
            drag_start: None, crop: [0,0,32,32], pick_key: false,
            recipe: Recipe { frames: vec![], fps: 12, scale: 1,
                color_key: None, tolerance: 0 },
            selected: 0, name: "Sprite animation".into(), hide: true,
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
    let left = x * dim[0] / cols;
    let top = y * dim[1] / rows;
    [(left), (top), (x + 1) * dim[0] / cols - left, (y + 1) * dim[1] / rows - top]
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
    let painter = ui.painter_at(view);
    painter.rect_filled(view, 0., Color32::from_gray(32));
    painter.image(tex.id(), view, uv, Color32::WHITE);
    if !d.manual {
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
                        d.feedback="Key color selected. Applied to generated GIF.".into();
                    }
                    Err(e)=>d.feedback=e,
                }
            }
        } else if d.manual {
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

fn controls(ui:&mut egui::Ui,s:&mut EditorState,id:&str,d:&mut Draft) {
    let Some((tex,dim))=s.image_previews.get(id).cloned() else {
        ui.label("Preparing original sprite sheet preview…"); return;
    };
    let p=theme::palette();
    ui.label(egui::RichText::new("SPRITE SHEET / FRAME SEQUENCE").font(theme::font_mono_semibold(10.)).color(p.text_muted));
    ui.label("Tap grid cells in playback order or draw exact rectangles. Repeat a cell to hold it longer.");
    ui.horizontal_wrapped(|ui|{
        ui.selectable_value(&mut d.manual,false,"Grid cells");
        ui.selectable_value(&mut d.manual,true,"Crop rectangles");
    });
    d.cols=d.cols.clamp(1,dim[0].min(128).max(1));d.rows=d.rows.clamp(1,dim[1].min(128).max(1));
    if !d.manual {
        ui.horizontal_wrapped(|ui|{
            ui.label("Columns");
            ui.add(egui::DragValue::new(&mut d.cols).range(1..=dim[0].min(128)));
            ui.label("Rows");
            ui.add(egui::DragValue::new(&mut d.rows).range(1..=dim[1].min(128)));
        });
    }
    ui.add(egui::Slider::new(&mut d.zoom,1.0..=12.0).text("Zoom"));
    ui.add(egui::Slider::new(&mut d.pan[0],0.0..=1.0).text("Pan X"));
    ui.add(egui::Slider::new(&mut d.pan[1],0.0..=1.0).text("Pan Y"));
    ui.label(format!("{} × {} px",dim[0],dim[1]));
    atlas(ui,s,id,&tex,dim,d);
    if d.manual {
        ui.label("Exact source pixel crop:");
        ui.horizontal_wrapped(|ui|{
            for (i,label) in ["X","Y","W","H"].into_iter().enumerate(){
                ui.label(label);
                ui.add(egui::DragValue::new(&mut d.crop[i]).range(0..=dim[i%2]));
            }
        });
        if ui.button("Add this rectangle").clicked(){
            let [x,y,w,h]=d.crop;
            if x.checked_add(w).is_some_and(|e|e<=dim[0])&&y.checked_add(h).is_some_and(|e|e<=dim[1]){
                let crop=d.crop;
                append(d,crop);
            }else{d.feedback="Crop lies outside source image.".into();}
        }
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
            if ui.button("Keep source alpha").clicked(){d.recipe.color_key=None;d.pick_key=false;}
        }
    });
    if d.recipe.color_key.is_some(){
        ui.add(egui::Slider::new(&mut d.recipe.tolerance,0..=64).text("Key tolerance"));
    }
    ui.add(egui::Slider::new(&mut d.recipe.fps,1..=60).text("Frames / second"));
    ui.add(egui::Slider::new(&mut d.recipe.scale,1..=8).text("Pixel scale").suffix("×"));
    ui.label("Source loop preview · key color applied when creating");
    preview(ui,&tex,dim,d);
    ui.text_edit_singleline(&mut d.name);
    ui.checkbox(&mut d.hide,"Hide original sheet (keep source)");
    if ui.add_enabled(!d.recipe.frames.is_empty(),egui::Button::new("Create looping GIF layer").min_size(Vec2::new(ui.available_width(),36.))).clicked(){
        // Synchronously bounded to 16M total output pixels and 20MiB media;
        // input and output are verified before timeline insertion.
        let result=sprite_animation::source(s,id)
            .and_then(|image|sprite_animation::encode(&image,&d.recipe))
            .and_then(|out|sprite_animation::insert(ui.ctx(),s,id,&d.name,out,d.hide));
        match result{
            Ok(_)=>{s.tab=InspectorTab::LayerActions;d.feedback="GIF layer created".into();}
            Err(e)=>{d.feedback=e; s.status=Some(d.feedback.clone());}
        }
    }
    if !d.feedback.is_empty(){ui.label(&d.feedback);}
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
    d.name="Courier · Run cycle".into();
    d.recipe.frames=(0..4).map(|x|[x*48,0,48,48]).collect();
    d.recipe.fps=12;
    d.recipe.scale=3;
    d.selected=1;
    seed_capture(ctx,s,asset,d);
}

#[cfg(test)]
fn seed_capture(ctx:&egui::Context,s:&mut EditorState,asset:crate::media::Asset,d:Draft) {
    let id = asset.insert(ctx,s).unwrap();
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
}
