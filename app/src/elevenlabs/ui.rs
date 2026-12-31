//! Native inline voice panel. Network work is off the renderer thread; the
//! secret entry field never enters editor state serialization or MCP.
use super::{api, store};
use crate::{audio, state::EditorState, theme};
use eframe::egui::{self, RichText};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zeroize::Zeroize;

struct Inspection {
    quota: api::Quota,
    voices: Vec<api::Voice>,
    models: Vec<api::Model>,
    next: Option<String>,
}
struct Take {
    target: String,
    frame: u64,
    asset_id: String,
    prepared: audio::Prepared,
    name: String,
    extend: bool,
    cost: Option<u64>,
}
enum ResultData {
    Inspect(Inspection),
    Overview(api::QuotaOverview),
    More(api::VoicesPage),
    Generated(Take),
}
struct Work {
    profile: String,
    rx: Receiver<Result<ResultData, String>>,
}
#[derive(Default)]
pub(crate) struct Panel {
    profiles: Vec<store::ProfileInfo>,
    loaded: bool,
    selected: String,
    new_label: String,
    new_key: String,
    new_mcp: bool,
    adding: bool,
    delete_pending: bool,
    status: String,
    inspection: Option<Inspection>,
    overview: Option<api::QuotaOverview>,
    worker: Option<Work>,
    voice: String,
    model: String,
    language: String,
    dialogue: String,
    extend_timeline: bool,
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.new_key.zeroize();
    }
}
impl Panel {
    fn load(&mut self) {
        match store::list() {
            Ok(profiles) => {
                self.selected = profiles
                    .iter()
                    .find(|p| p.active)
                    .or_else(|| profiles.first())
                    .map(|p| p.id.clone())
                    .unwrap_or_default();
                if self.profiles != profiles {
                    self.overview = None;
                }
                self.profiles = profiles;
                self.loaded = true;
            }
            Err(e) => {
                self.status = e;
                self.loaded = true;
            }
        }
    }
    pub(crate) fn clear_secret(&mut self) {
        self.new_key.zeroize();
        self.new_key.clear();
    }
    fn clear_inspection(&mut self) {
        self.inspection = None;
        self.voice.clear();
        self.model.clear();
    }
    fn start(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce() -> Result<ResultData, String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("exomotion-voice".into())
            .spawn(move || {
                let result = job();
                let _ = tx.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => {
                self.worker = Some(Work {
                    profile: self.selected.clone(),
                    rx,
                });
                self.status = "Connecting to ElevenLabs…".into();
            }
            Err(_) => self.status = "Could not start voice worker".into(),
        }
    }
    fn poll(&mut self, ctx: &egui::Context, editor: Option<&mut EditorState>) {
        let Some(w) = self.worker.as_ref() else {
            return;
        };
        match w.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.worker = None;
                self.status = "Voice worker stopped".into();
            }
            Ok(result) => {
                let profile = self.worker.take().unwrap().profile;
                match result {
                    Err(e) => self.status = e,
                    Ok(ResultData::Overview(overview)) => {
                        self.overview = Some(overview);
                        self.status =
                            "Account quotas refreshed (no generation credits used)".into();
                    }
                    Ok(ResultData::Inspect(i)) if profile == self.selected => {
                        self.voice = i.voices.first().map(|v| v.id.clone()).unwrap_or_default();
                        self.model = i
                            .models
                            .iter()
                            .find(|m| m.id == "eleven_v4")
                            .or_else(|| i.models.first())
                            .map(|m| m.id.clone())
                            .unwrap_or_default();
                        if self.language.is_empty() {
                            self.language = "fil".into();
                        }
                        self.inspection = Some(i);
                        self.status = "Connection verified • voice and model lists loaded".into();
                    }
                    Ok(ResultData::More(page)) if profile == self.selected => {
                        if let Some(i) = self.inspection.as_mut() {
                            for v in page.voices {
                                if i.voices.len() < 500
                                    && !i.voices.iter().any(|old| old.id == v.id)
                                {
                                    i.voices.push(v);
                                }
                            }
                            i.next = page.next_page_token;
                        }
                        self.status = "More voices loaded".into();
                    }
                    Ok(ResultData::Generated(take)) => {
                        self.inspection = None; // force fresh quota before another UI request.
                        self.overview = None;
                        let Some(state) = editor.filter(|s| s.project.id == take.target) else {
                            self.status=format!("Voice saved in Media ({}) — reopen the intended project to import it.",take.asset_id);
                            return;
                        };
                        let count = (take.prepared.seconds * f64::from(state.fps()) - 1e-6)
                            .ceil()
                            .max(1.) as u64;
                        let end = take.frame.saturating_add(count);
                        if take.frame > state.project.duration_frames
                            || (end > state.project.duration_frames && !take.extend)
                        {
                            self.status="Voice saved in Media. Extend the composition or import the saved voice at another frame.".into();
                            return;
                        }
                        match audio::insert_prepared(state, &take.name, take.prepared, take.frame) {
                            Ok(_) => {
                                state.playing = false;
                                self.status = match take.cost {
                                    Some(n) => format!("Voice added to timeline • {n} credits"),
                                    None => "Voice added to timeline • check quota".into(),
                                };
                            }
                            Err(e) => {
                                self.status =
                                    format!("Voice saved in Media, but insertion failed: {e}")
                            }
                        }
                    }
                    Ok(_) => {
                        self.status =
                            "Profile changed; refresh access for the selected profile".into()
                    }
                }
            }
        }
    }
    pub(crate) fn settings_draw(&mut self, ui: &mut egui::Ui) {
        self.poll(ui.ctx(), None);
        let result = egui::CollapsingHeader::new(RichText::new("ElevenLabs").strong())
            .id_salt("elevenlabs-settings")
            .default_open(false)
            .show(ui, |ui| self.profile_controls(ui));
        if result.body_returned.is_none() {
            self.clear_secret();
            self.loaded = false;
        }
    }
    pub(crate) fn poll_editor(&mut self, ctx: &egui::Context, state: &mut EditorState) {
        self.poll(ctx, Some(state));
    }
    pub(crate) fn editor_draw(&mut self, ui: &mut egui::Ui, state: &mut EditorState) {
        self.poll(ui.ctx(), Some(state));
        let result = egui::CollapsingHeader::new(RichText::new("ElevenLabs Voice-over").strong())
            .id_salt("elevenlabs-editor")
            .default_open(false)
            .show(ui, |ui| {
                self.profile_controls(ui);
                self.generate_controls(ui, state);
            });
        if result.body_returned.is_none() {
            self.clear_secret();
            self.loaded = false;
        }
    }
    fn profile_controls(&mut self, ui: &mut egui::Ui) {
        if !self.loaded {
            self.load();
        }
        ui.label(
            RichText::new("Online text-to-speech • saved API profiles")
                .small()
                .color(theme::palette().text_muted),
        );
        ui.label(
            RichText::new(store::storage_note())
                .small()
                .color(theme::palette().text_muted),
        );
        let busy = self.worker.is_some();
        if !self.profiles.is_empty()
            && ui
                .add_enabled(!busy, egui::Button::new("Refresh all account quotas"))
                .clicked()
        {
            self.start(ui.ctx(), move || {
                Ok(ResultData::Overview(api::quota_overview(false)?))
            });
        }
        if let Some(summary) = &self.overview {
            egui::Frame::new().fill(theme::palette().panel).inner_margin(9.0).corner_radius(8.0).show(ui,|ui|{
                ui.label(RichText::new("Included credits • unique workspaces").strong());
                ui.label(RichText::new(format!("{} remaining / {} total",summary.total_remaining,summary.total_limit)).size(16.0).strong().color(theme::palette().mint));
                ui.label(format!("{} used • {} verified workspace(s)", summary.total_used,summary.verified_workspaces));
                if summary.unverified_profiles>0 {ui.label(format!("{} profile(s) excluded from totals: identity or quota unavailable.",summary.unverified_profiles));}
                if summary.inconsistent_workspaces>0 {ui.label("Some shared workspace snapshots differ; totals use conservative values.");}
                for row in &summary.profiles {
                    ui.separator();
                    ui.label(RichText::new(&row.label).strong());
                    if let Some(q)=&row.quota {
                        ui.label(format!("{}: {} used • {} remaining / {} total",q.tier,q.used,q.remaining,q.limit));
                        ui.add(egui::ProgressBar::new((q.used as f64/q.limit.max(1) as f64).clamp(0.0,1.0) as f32));
                        ui.label(q.next_reset_unix.map(api::reset_label).unwrap_or_else(||"Reset date not provided".into()));
                        if !q.overage_disabled {ui.label("Disable usage-based billing to generate speech.");}
                    }
                    if let Some(shared)=&row.shared_with{ui.label(format!("Shares quota with {shared} (not counted again)"));}
                    if let Some(error)=&row.error{ui.label(RichText::new(error).small().color(theme::palette().text_muted));}
                }
                ui.label(RichText::new(summary.note).small().color(theme::palette().text_muted));
            });
        }
        ui.add_enabled_ui(!busy,|ui|{
            if !self.profiles.is_empty(){
                let old=self.selected.clone();
                let current=self.profiles.iter().find(|p|p.id==self.selected).map(|p|p.label.as_str()).unwrap_or("Choose profile");
                egui::ComboBox::from_id_salt("eleven-profile-select").width(ui.available_width()).selected_text(current).show_ui(ui,|ui|{
                    for profile in &self.profiles{
                        ui.selectable_value(&mut self.selected,profile.id.clone(),&profile.label);
                    }
                });
                if self.selected!=old{
                    match store::set_active(&self.selected){Ok(())=>{self.clear_inspection();self.delete_pending=false;self.status="Profile selected".into();},Err(e)=>{self.selected=old;self.status=e;}}
                }
                if let Some(profile)=self.profiles.iter_mut().find(|p|p.id==self.selected){
                    let mut enable=profile.mcp_enabled;
                    if ui.checkbox(&mut enable,"Allow this profile in MCP").changed(){
                        match store::set_mcp(&profile.id,enable){
                            Ok(())=>{profile.mcp_enabled=enable;self.status=if enable{"MCP enabled for this profile".into()}else{"MCP disabled for this profile".into()};}
                            Err(e)=>self.status=e,
                        }
                    }
                    ui.label(RichText::new("Enabled clients can use included credits when you authorize a voice request. No automatic key rotation.").small().color(theme::palette().text_muted));
                }
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Test / refresh quota").clicked(){
                        let id=self.selected.clone();
                        self.start(ui.ctx(),move|| {
                            let quota=api::quota(&id,false)?;
                            let page=api::voices(&id,false,None)?;
                            Ok(ResultData::Inspect(Inspection{quota,voices:page.voices,models:api::models(&id,false)?,next:page.next_page_token}))
                        });
                    }
                    if ui.button("Remove").clicked(){self.delete_pending=!self.delete_pending;}
                });
                if self.delete_pending{
                    ui.label("Remove this saved credential from ExoMotion?");
                    ui.horizontal(|ui|{
                        if ui.button("Remove key").clicked(){
                            match store::remove(&self.selected){Ok(())=>{self.clear_inspection();self.load();self.status="Profile removed".into();},Err(e)=>self.status=e}
                            self.delete_pending=false;
                        }
                        if ui.button("Cancel").clicked(){self.delete_pending=false;}
                    });
                }
            }else{
                ui.label("No API profiles saved. Add a key to get started.");
            }
            if ui.button(if self.adding {"Cancel adding profile"} else {"+ Add API key"}).clicked(){
                self.adding=!self.adding;
                if !self.adding{self.clear_secret();}
            }
            if self.adding {
                ui.label("Profile name");
                ui.add(egui::TextEdit::singleline(&mut self.new_label).hint_text("e.g. Personal").char_limit(64).desired_width(ui.available_width()));
                ui.label("ElevenLabs API key");
                ui.add(egui::TextEdit::singleline(&mut self.new_key).password(true).hint_text("Paste API key").char_limit(256).desired_width(ui.available_width()));
                ui.checkbox(&mut self.new_mcp,"Allow MCP voice requests");
                if ui.add_enabled(!self.new_key.trim().is_empty()&&!self.new_label.trim().is_empty(),egui::Button::new("Save profile")).clicked(){
                    let key=std::mem::take(&mut self.new_key);
                    match store::add(&self.new_label,key,self.new_mcp){
                        Ok(profile)=>{self.adding=false;self.new_label.clear();self.new_mcp=false;self.clear_inspection();self.load();self.selected=profile.id;self.status="API key saved locally".into();}
                        Err(e)=>self.status=e,
                    }
                }
            }
        });
        if let Some(i) = &self.inspection {
            let fraction = (i.quota.used as f64 / i.quota.limit.max(1) as f64).clamp(0., 1.) as f32;
            ui.label(
                RichText::new(format!(
                    "{} • {} / {} credits left",
                    i.quota.tier, i.quota.remaining, i.quota.limit
                ))
                .strong(),
            );
            ui.add(egui::ProgressBar::new(fraction).show_percentage());
            if !i.quota.overage_disabled {
                ui.label("Disable usage-based billing in ElevenLabs before generating.");
            }
            if let Some(t) = i.quota.next_reset_unix {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let h = t.saturating_sub(now) / 3600;
                ui.label(format!("Next reset: {}", api::reset_label(t)));
                ui.label(format!("Quota reset in {}d {}h", h / 24, h % 24));
            }
            ui.label(format!(
                "{} voices · {} supported models",
                i.voices.len(),
                i.models.len()
            ));
        }
        if busy {
            ui.spinner();
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.label(
            RichText::new(
                "Free plan is noncommercial. Check ElevenLabs terms and use licensed voices.",
            )
            .small()
            .color(theme::palette().text_muted),
        );
    }
    fn generate_controls(&mut self, ui: &mut egui::Ui, state: &mut EditorState) {
        let Some(i) = &self.inspection else {
            ui.label("Test the chosen profile to load voices and models.");
            return;
        };
        ui.separator();
        ui.label(RichText::new("Generate dialogue").strong());
        let voice_label = i
            .voices
            .iter()
            .find(|v| v.id == self.voice)
            .map(|v| v.name.as_str())
            .unwrap_or("Choose voice");
        egui::ComboBox::from_id_salt("voice-generator-voice")
            .width(ui.available_width())
            .selected_text(voice_label)
            .show_ui(ui, |ui| {
                for v in &i.voices {
                    ui.selectable_value(&mut self.voice, v.id.clone(), &v.name);
                }
            });
        let more = i.next.clone();
        if self.worker.is_none()
            && more.is_some()
            && i.voices.len() < 500
            && ui.button("Load more voices").clicked()
        {
            let id = self.selected.clone();
            self.start(ui.ctx(), move || {
                Ok(ResultData::More(api::voices(&id, false, more.as_deref())?))
            });
            return;
        }
        let model_label = i
            .models
            .iter()
            .find(|m| m.id == self.model)
            .map(|m| m.name.as_str())
            .unwrap_or("Choose model");
        egui::ComboBox::from_id_salt("voice-generator-model")
            .width(ui.available_width())
            .selected_text(model_label)
            .show_ui(ui, |ui| {
                for m in &i.models {
                    ui.selectable_value(&mut self.model, m.id.clone(), &m.name);
                }
            });
        egui::ComboBox::from_id_salt("voice-generator-lang")
            .width(ui.available_width())
            .selected_text(match self.language.as_str() {
                "fil" => "Filipino",
                "en" => "English",
                _ => "Automatic",
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.language, "fil".into(), "Filipino");
                ui.selectable_value(&mut self.language, "en".into(), "English");
                ui.selectable_value(&mut self.language, String::new(), "Automatic");
            });
        ui.add(
            egui::TextEdit::multiline(&mut self.dialogue)
                .hint_text("Enter dialogue")
                .char_limit(store::MAX_CHARS)
                .desired_rows(4)
                .desired_width(ui.available_width()),
        );
        let chars = self.dialogue.chars().count();
        ui.label(format!(
            "{chars}/{} characters • sends text to ElevenLabs",
            store::MAX_CHARS
        ));
        ui.checkbox(
            &mut self.extend_timeline,
            "Extend timeline if voice is longer",
        );
        let valid = self.worker.is_none()
            && chars > 0
            && !self.selected.is_empty()
            && !self.voice.is_empty()
            && !self.model.is_empty()
            && i.quota.overage_disabled
            && i.quota.remaining >= self.dialogue.len() as u64;
        if ui
            .add_enabled(valid, egui::Button::new("Generate & add at playhead"))
            .clicked()
        {
            let profile = self.selected.clone();
            let voice = self.voice.clone();
            let model = self.model.clone();
            let lang = self.language.clone();
            let text = self.dialogue.clone();
            let name = "ElevenLabs voice-over".to_owned();
            let target = state.project.id.clone();
            let frame = (state.playhead_sec * state.fps()).round().max(0.) as u64;
            let extend = self.extend_timeline;
            state.playing = false;
            self.start(ui.ctx(), move || {
                let speech = api::generate(
                    &profile,
                    false,
                    &text,
                    &voice,
                    &model,
                    (!lang.is_empty()).then_some(lang.as_str()),
                )?;
                let prepared = audio::prepare(speech.audio.clone())?;
                if !prepared.uri.starts_with("data:audio/mpeg;base64,") {
                    return Err("Unexpected speech audio codec".into());
                }
                let asset_id = crate::server::cache_voice_asset(&speech.audio)?;
                Ok(ResultData::Generated(Take {
                    target,
                    frame,
                    asset_id,
                    prepared,
                    name,
                    extend,
                    cost: speech.character_cost,
                }))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_cards_render_on_compact_and_wide_native_panels() {
        // Real egui layout with simulated provider data, no secrets or network.
        for width in [280.0, 720.0] {
            let profile = store::ProfileInfo {
                id: "mock-profile".into(),
                label: "Primary".into(),
                mcp_enabled: true,
                active: true,
            };
            let quota = api::Quota {
                tier: "free".into(),
                used: 1051,
                limit: 10000,
                remaining: 8949,
                overage_disabled: true,
                next_reset_unix: Some(1801285536),
                next_reset_local: Some(api::reset_label(1801285536)),
            };
            let mut panel = Panel::default();
            panel.profiles = vec![profile.clone()];
            panel.loaded = true;
            panel.selected = profile.id.clone();
            panel.overview = Some(api::QuotaOverview {
                profiles: vec![api::QuotaRow {
                    profile_id: profile.id,
                    label: profile.label,
                    mcp_enabled: true,
                    quota: Some(quota),
                    shared_with: None,
                    counted_in_total: true,
                    error: None,
                }],
                verified_workspaces: 1,
                total_limit: 10000,
                total_used: 1051,
                total_remaining: 8949,
                unverified_profiles: 0,
                inconsistent_workspaces: 0,
                note: "Verified workspace total.",
            });
            let ctx = egui::Context::default();
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.),
                )),
                ..Default::default()
            };
            let mut full = ctx.run_ui(raw, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    panel.profile_controls(ui);
                });
            });
            full.textures_delta.clear();
            let mut strings = Vec::new();
            for item in full.shapes {
                if let egui::Shape::Text(t) = item.shape {
                    strings.push(t.galley.text().to_owned());
                }
            }
            let text = strings.join(
                "
",
            );
            assert!(
                text.contains("Included credits")
                    && text.contains("8949")
                    && text.contains("10000")
                    && text.contains("UTC"),
                "{text}"
            );
            assert!(!text.contains("sk_"));
        }
    }
}
