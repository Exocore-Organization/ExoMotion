use super::*;
use crate::sky::{self, replace::Settings};

#[derive(Clone)]
struct Draft {
    config: Settings,
    source: Option<Settings>,
}
pub(crate) fn draw(ui: &mut egui::Ui, s: &mut EditorState) {
    if super::sky_refine_ui::draw(ui, s) {
        return;
    }
    let p = theme::palette();
    let Some(l) = s.selected() else {
        ui.label("Select an image or video to replace its sky.");
        return;
    };
    if !sky::usable(l) {
        ui.label("Sky Replacement supports image and video layers.");
        return;
    }
    let id = l.id.clone();
    let current = l.sky_replacement.clone();
    let video = sky::is_motion_media(l);
    let detected = current
        .as_ref()
        .and_then(|cfg| sky::replace::detection_status(ui.ctx(), &id, cfg));
    let key = egui::Id::unique(("sky-panel", &s.project.id, &id));
    let mut draft = ui
        .ctx()
        .data(|d| d.get_temp::<Draft>(key))
        .filter(|d| d.source == current)
        .unwrap_or_else(|| Draft {
            config: current.clone().unwrap_or(Settings {
                preset: sky::PRESETS[0].id.into(),
                threshold: 0.5,
                strength: 1.,
                deep: true,
                lighting: 0.65,
                ..Settings::default()
            }),
            source: current.clone(),
        });
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10,5)).show(ui,|ui|{
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new("Sky presets").font(theme::font_bold(13.)).color(p.text));
            if ui.small_button("Refine mask").on_hover_text("Paint missed sky or restore foreground").clicked(){
                match super::sky_refine_ui::start(ui.ctx(),s,draft.config.clone()){Ok(())=>{s.status=Some("Sky mask source view · edits are a draft".into());},Err(e)=>s.status=Some(e)}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                ui.label(egui::RichText::new(if current.is_none(){"42 SKIES"}else if detected==Some(true){"SKY FOUND"}else if detected==Some(false){"NO SKY"}else{"PREVIEW"}).font(theme::font_medium(10.)).color(if detected==Some(false){p.text_muted}else{p.accent}));
            });
        });
        let body_height=(ui.available_height()-41.).max(45.);
        let mut picked=false;
        let mut analyze_changed=false;
        egui::ScrollArea::vertical().id_salt(key.with("body")).max_height(body_height).auto_shrink([false,false]).show(ui,|ui|{
            ui.spacing_mut().item_spacing.y=5.;
            ui.horizontal(|ui|{
                let w=(ui.available_width()-5.)*0.5;
                if ui.add_sized([w,29.],egui::Button::new("Fast analysis").selected(!draft.config.deep)).clicked()&&draft.config.deep {draft.config.deep=false;analyze_changed=true;}
                if ui.add_sized([w,29.],egui::Button::new("Deep analysis").selected(draft.config.deep)).clicked()&&!draft.config.deep {draft.config.deep=true;analyze_changed=true;}
            });
            picked=sky::picker(ui,&mut draft.config.preset,key.with("picker"));
            let profile=sky::condition(&draft.config.preset).label();
            ui.label(egui::RichText::new(format!("Lighting condition · {profile}")).font(theme::font_medium(10.)).color(p.text_muted));
            let mut lighting=draft.config.lighting*100.;
            if super::compact::parameter_ruler(ui,"Scene lighting",&mut lighting,0.,100.,0,"%").changed(){draft.config.lighting=lighting/100.;}
            let mut sensitivity=draft.config.threshold*100.;
            if super::compact::parameter_ruler(ui,"Sensitivity",&mut sensitivity,0.,100.,0,"%").changed(){draft.config.threshold=sensitivity/100.;}
            let mut strength=draft.config.strength*100.;
            if super::compact::parameter_ruler(ui,"Blend",&mut strength,0.,100.,0,"%").changed(){draft.config.strength=strength/100.;}
            ui.label(egui::RichText::new(if detected==Some(false){"No convincing sky in this frame. Original remains unchanged; try adjusting sensitivity."}else if video{"Video: motion-aware mask. Deep analysis is slower; inspect cuts."}else{"Scene lighting matches foreground warmth and exposure. Refine mask corrects sky gaps."}).font(theme::font_regular(10.)).color(p.text_muted));
        });
        if picked || (analyze_changed&&current.is_some()) {
            match sky::configure(s,&id,Some(draft.config.clone()),false){
                Ok(_)=>{draft.source=Some(draft.config.clone());s.status=Some("Sky settings saved · review actual frame".into());ui.ctx().request_repaint();}
                Err(e)=>s.status=Some(e),
            }
        }
        ui.horizontal(|ui|{
            let enabled=draft.source.is_some();
            let bw=if enabled {(ui.available_width()-6.)*0.68}else{ui.available_width()};
            if ui.add_sized([bw,34.],egui::Button::new(egui::RichText::new(if enabled{"Apply adjustments"}else{"Apply sky"}).color(p.accent).font(theme::font_bold(12.))).fill(p.nav_active_bg).stroke(Stroke::new(1.,p.accent_dark))).clicked(){
                match sky::configure(s,&id,Some(draft.config.clone()),false){
                    Ok(_)=>{draft.source=Some(draft.config.clone());s.status=Some("Sky settings saved · review actual frame".into());ui.ctx().request_repaint();}
                    Err(e)=>s.status=Some(e),
                }
            }
            if enabled&&ui.add_sized([ui.available_width(),34.],egui::Button::new("Remove")).clicked(){
                match sky::configure(s,&id,None,false){Ok(_)=>{draft.source=None;s.status=Some("Original sky restored".into());},Err(e)=>s.status=Some(e)}
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, draft));
}
