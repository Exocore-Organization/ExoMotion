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
    profile_used: String,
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
    open: bool,
    accounts_tab: bool,
    backup_profiles: std::collections::BTreeSet<String>,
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
                                    Some(n) => format!(
                                        "Voice added to timeline • {n} credits · profile {}",
                                        take.profile_used
                                    ),
                                    None => format!(
                                        "Voice added to timeline • check quota · profile {}",
                                        take.profile_used
                                    ),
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
        if self.entry(ui, "ElevenLabs", "API profiles, usage and reset dates") {
            self.open = true;
            self.accounts_tab = true;
            self.loaded = false;
        }
    }
    pub(crate) fn poll_editor(&mut self, ctx: &egui::Context, state: &mut EditorState) {
        self.poll(ctx, Some(state));
    }
    pub(crate) fn is_open(&self) -> bool {
        self.open
    }
    pub(crate) fn editor_draw(&mut self, ui: &mut egui::Ui, state: &mut EditorState) {
        self.poll(ui.ctx(), Some(state));
        if self.entry(
            ui,
            "ElevenLabs Voice-over",
            "Generate dialogue at the playhead",
        ) {
            self.open = true;
            self.accounts_tab = false;
            self.loaded = false;
            state.playing = false;
        }
    }
    // Use the editor's ordinary central workspace rather than nesting controls in a
    // narrow drawer or media tray. On phones it fills the screen, with pinned nav.
    pub(crate) fn workspace_draw(
        &mut self,
        root: &mut egui::Ui,
        mut editor: Option<&mut EditorState>,
    ) {
        let pal = theme::palette();
        self.poll(root.ctx(), editor.as_deref_mut());
        if !self.loaded {
            self.load();
        }
        let is_editor = editor.is_some();
        let mut close = root
            .input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::BrowserBack))
            && !root.ctx().egui_wants_keyboard_input();
        root.painter().rect_filled(root.max_rect(), 0., pal.outer);
        egui::Frame::new()
            .fill(pal.header)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(root, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    close |= ui
                        .add_sized(
                            [72., 38.],
                            egui::Button::new(if is_editor {
                                "‹ Editor"
                            } else {
                                "‹ Settings"
                            })
                            .corner_radius(9),
                        )
                        .clicked();
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("ElevenLabs")
                                .size(20.)
                                .strong()
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(if is_editor {
                                "Voice studio"
                            } else {
                                "Voice accounts"
                            })
                            .size(12.)
                            .color(pal.text_muted),
                        );
                    });
                });
            });
        if is_editor {
            egui::Frame::new()
                .fill(pal.outer)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        let w = ((ui.available_width() - 8.) / 2.).max(80.);
                        for (label, accounts) in [("Voice-over", false), ("Accounts", true)] {
                            let active = self.accounts_tab == accounts;
                            let text = RichText::new(label).strong().color(if active {
                                pal.ink
                            } else {
                                pal.text
                            });
                            if ui
                                .add_sized(
                                    [w, 38.],
                                    egui::Button::new(text)
                                        .fill(if active { pal.mint } else { pal.surface })
                                        .corner_radius(10),
                                )
                                .clicked()
                            {
                                if self.accounts_tab != accounts {
                                    self.clear_secret();
                                    self.adding = false;
                                }
                                self.accounts_tab = accounts;
                            }
                        }
                    });
                });
        }
        if close {
            self.open = false;
            self.adding = false;
            self.delete_pending = false;
            self.clear_secret();
            return;
        }
        egui::ScrollArea::vertical().id_salt(if self.accounts_tab || !is_editor { "voice-accounts-scroll" } else { "voice-studio-scroll" }).auto_shrink([false,false]).show(root, |ui| {
            let width = ui.available_width().min(760.);
            let side = ((ui.available_width()-width)/2.).max(0.);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                egui::Frame::new().inner_margin(14).show(ui, |ui| {
                    ui.set_width((width-28.).max(1.));
                    ui.spacing_mut().item_spacing.y = 10.;
                    if self.accounts_tab || !is_editor {
                        ui.label(RichText::new("Your voice accounts").size(23.).strong());
                        secondary(ui,"Save API profiles and check included credits. You choose which account is used.");
                        self.profile_controls(ui);
                    } else if let Some(state) = editor.as_deref_mut() {
                        ui.label(RichText::new("Create voice-over").size(23.).strong());
                        secondary(ui,"Choose a saved profile, voice and model, then add dialogue to the timeline.");
                        if self.profiles.is_empty() {
                            card(ui, |ui| {
                                ui.label(RichText::new("Set up your voice account").size(17.).strong());
                                secondary(ui,"Add an ElevenLabs API key to browse voices and generate audio.");
                                if primary(ui,"Add API profile",true).clicked() { self.accounts_tab = true; self.adding = true; }
                            });
                        } else {
                            card(ui, |ui| {
                                section(ui,"Account");
                                self.profile_picker(ui);
                                self.refresh_selected(ui);
                                if let Some(i) = &self.inspection { quota_card(ui,&i.quota); }
                            });
                            card(ui, |ui| self.generate_controls(ui,state));
                        }
                        self.draw_status(ui);
                    }
                    ui.add_space(16.);
                });
                });
            });
        });
    }
    fn entry(&mut self, ui: &mut egui::Ui, title: &str, subtitle: &str) -> bool {
        let pal = theme::palette();
        let response = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(1.), 64.),
            egui::Sense::click(),
        );
        let (r, hit) = response;
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
        let painter = ui.painter();
        painter.rect_filled(
            r,
            12.,
            if hit.hovered() {
                pal.surface_hover
            } else {
                pal.surface
            },
        );
        let icon = egui::Rect::from_center_size(
            egui::pos2(r.left() + 29., r.center().y),
            egui::vec2(36., 36.),
        );
        painter.rect_filled(icon, 9., pal.accent_soft);
        for (idx, height) in [12., 22., 30., 17., 10.].into_iter().enumerate() {
            let x = icon.center().x - 12. + idx as f32 * 6.;
            painter.line_segment(
                [
                    egui::pos2(x, icon.center().y - height / 2.),
                    egui::pos2(x, icon.center().y + height / 2.),
                ],
                egui::Stroke::new(2.3, pal.accent_dark),
            );
        }
        painter.text(
            egui::pos2(r.left() + 54., r.center().y - 9.),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(14.),
            pal.text,
        );
        // The subtitle may be long; use the available width and clip inside the tile.
        let subtitle_rect = egui::Rect::from_min_max(
            egui::pos2(r.left() + 54., r.center().y + 1.),
            egui::pos2(r.right() - 26., r.bottom()),
        );
        painter.with_clip_rect(subtitle_rect).text(
            egui::pos2(subtitle_rect.left(), r.center().y + 11.),
            egui::Align2::LEFT_CENTER,
            subtitle,
            egui::FontId::proportional(11.),
            pal.text_muted,
        );
        painter.text(
            egui::pos2(r.right() - 14., r.center().y),
            egui::Align2::CENTER_CENTER,
            "›",
            egui::FontId::proportional(23.),
            pal.text_muted,
        );
        hit.on_hover_text(title).clicked()
    }
    fn profile_picker(&mut self, ui: &mut egui::Ui) {
        let old = self.selected.clone();
        let current = self
            .profiles
            .iter()
            .find(|p| p.id == self.selected)
            .map(|p| p.label.as_str())
            .unwrap_or("Choose profile")
            .to_owned();
        ui.add_enabled_ui(self.worker.is_none(), |ui| {
            egui::ComboBox::from_id_salt("eleven-profile-select")
                .width(ui.available_width())
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for p in &self.profiles {
                        ui.selectable_value(&mut self.selected, p.id.clone(), &p.label);
                    }
                });
        });
        if self.selected != old {
            match store::set_active(&self.selected) {
                Ok(()) => {
                    self.clear_inspection();
                    self.backup_profiles.clear();
                    self.delete_pending = false;
                    self.status = "Profile selected".into();
                }
                Err(e) => {
                    self.selected = old;
                    self.status = e;
                }
            }
        }
    }
    fn refresh_selected(&mut self, ui: &mut egui::Ui) {
        if primary(
            ui,
            "Test connection / refresh quota",
            self.worker.is_none() && !self.selected.is_empty(),
        )
        .clicked()
        {
            let id = self.selected.clone();
            self.start(ui.ctx(), move || {
                let quota = api::quota(&id, false)?;
                let page = api::voices(&id, false, None)?;
                Ok(ResultData::Inspect(Inspection {
                    quota,
                    voices: page.voices,
                    models: api::models(&id, false)?,
                    next: page.next_page_token,
                }))
            });
        }
    }
    fn profile_controls(&mut self, ui: &mut egui::Ui) {
        if !self.loaded {
            self.load();
        }
        let busy = self.worker.is_some();
        if self.profiles.is_empty() && !self.adding {
            card(ui, |ui| {
                ui.label(RichText::new("No API profiles yet").size(18.).strong());
                secondary(ui,"Connect your ElevenLabs account to use text-to-speech, track included credits and see reset dates.");
                if primary(ui, "+ Add API key", !busy).clicked() {
                    self.adding = true;
                }
            });
        }
        if !self.profiles.is_empty() {
            card(ui, |ui| {
                section(ui, "Included credits");
                if let Some(summary) = &self.overview {
                    ui.label(
                        RichText::new(format!(
                            "{} remaining / {} total",
                            summary.total_remaining, summary.total_limit
                        ))
                        .size(22.)
                        .strong()
                        .color(theme::palette().accent_dark),
                    );
                    secondary(
                        ui,
                        format!(
                            "{} used · {} verified workspace(s)",
                            summary.total_used, summary.verified_workspaces
                        ),
                    );
                    usage_bar(ui, summary.total_used, summary.total_limit);
                    if summary.unverified_profiles > 0 {
                        secondary(
                            ui,
                            format!(
                                "{} profile(s) excluded: identity or quota unavailable.",
                                summary.unverified_profiles
                            ),
                        );
                    }
                    if summary.inconsistent_workspaces > 0 {
                        secondary(
                            ui,
                            "Shared workspace snapshots differ; conservative totals shown.",
                        );
                    }
                } else {
                    secondary(ui,"Refresh to retrieve the actual included credit balance for your saved accounts.");
                }
                if primary(ui, "Refresh all account quotas", !busy).clicked() {
                    self.start(ui.ctx(), move || {
                        Ok(ResultData::Overview(api::quota_overview(false)?))
                    });
                }
            });
            if let Some(summary) = &self.overview {
                for row in &summary.profiles {
                    card(ui, |ui| {
                        section(ui, &row.label);
                        if let Some(q) = &row.quota {
                            quota_card(ui, q);
                        }
                        if let Some(shared) = &row.shared_with {
                            secondary(
                                ui,
                                format!("Shares quota with {shared} (not counted again)"),
                            );
                        }
                        if let Some(error) = &row.error {
                            secondary(ui, error);
                        }
                    });
                }
                secondary(ui, summary.note);
            }
            card(ui, |ui| {
                section(ui, "Selected profile");
                self.profile_picker(ui);
                if let Some(profile) = self.profiles.iter_mut().find(|p| p.id == self.selected) {
                    let mut enable = profile.mcp_enabled;
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Checkbox::new(&mut enable, "Allow this profile in MCP"),
                        )
                        .changed()
                    {
                        match store::set_mcp(&profile.id, enable) {
                            Ok(()) => {
                                profile.mcp_enabled = enable;
                                self.status = if enable {
                                    "MCP enabled for this profile".into()
                                } else {
                                    "MCP disabled for this profile".into()
                                };
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    secondary(
                        ui,
                        "AI voice requests require your authorization. Paid backup routing is separately opt-in.",
                    );
                }
                self.refresh_selected(ui);
                if let Some(i) = &self.inspection {
                    quota_card(ui, &i.quota);
                    secondary(
                        ui,
                        format!(
                            "{} voices · {} supported models",
                            i.voices.len(),
                            i.models.len()
                        ),
                    );
                }
                if !self.delete_pending {
                    if secondary_button(ui, "Remove profile", !busy).clicked() {
                        self.delete_pending = true;
                    }
                } else {
                    secondary(ui, "Remove this saved credential from ExoMotion?");
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(
                                RichText::new("Remove key").color(theme::palette().danger),
                            )
                            .min_size(egui::vec2(ui.available_width(), 40.)),
                        )
                        .clicked()
                    {
                        match store::remove(&self.selected) {
                            Ok(()) => {
                                self.clear_inspection();
                                self.load();
                                self.status = "Profile removed".into();
                            }
                            Err(e) => self.status = e,
                        }
                        self.delete_pending = false;
                    }
                    if secondary_button(ui, "Cancel", true).clicked() {
                        self.delete_pending = false;
                    }
                }
            });
            if !self.adding && secondary_button(ui, "+ Add another API key", !busy).clicked() {
                self.adding = true;
            }
        }
        if self.adding {
            card(ui, |ui| {
                section(ui, "Add API profile");
                ui.label(RichText::new("Profile name").strong());
                ui.add_sized(
                    [ui.available_width(), 44.],
                    egui::TextEdit::singleline(&mut self.new_label)
                        .hint_text("e.g. Personal")
                        .char_limit(64),
                );
                ui.label(RichText::new("ElevenLabs API key").strong());
                ui.add_sized(
                    [ui.available_width(), 44.],
                    egui::TextEdit::singleline(&mut self.new_key)
                        .password(true)
                        .hint_text("Paste API key")
                        .char_limit(256),
                );
                ui.checkbox(&mut self.new_mcp, "Allow MCP voice requests");
                secondary(ui, store::storage_note());
                if primary(
                    ui,
                    "Save profile",
                    !busy && !self.new_key.trim().is_empty() && !self.new_label.trim().is_empty(),
                )
                .clicked()
                {
                    let key = std::mem::take(&mut self.new_key);
                    match store::add(&self.new_label, key, self.new_mcp) {
                        Ok(profile) => {
                            self.adding = false;
                            self.new_label.clear();
                            self.new_mcp = false;
                            self.clear_inspection();
                            self.load();
                            self.selected = profile.id;
                            self.status = "API key saved locally".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
                if secondary_button(ui, "Cancel", true).clicked() {
                    self.adding = false;
                    self.clear_secret();
                }
            });
        }
        self.draw_status(ui);
        secondary(
            ui,
            "Free plan is noncommercial. Check ElevenLabs terms and use licensed voices.",
        );
    }
    fn draw_status(&self, ui: &mut egui::Ui) {
        if self.worker.is_some() || !self.status.is_empty() {
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if self.worker.is_some() {
                        ui.spinner();
                    }
                    ui.label(&self.status);
                });
            });
        }
    }
    fn generate_controls(&mut self, ui: &mut egui::Ui, state: &mut EditorState) {
        let Some(i) = &self.inspection else {
            ui.label("Test the chosen profile to load voices and models.");
            return;
        };
        section(ui, "Dialogue");
        ui.label(RichText::new("Voice").strong());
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
        ui.label(RichText::new("Model").strong());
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
        ui.label(RichText::new("Language").strong());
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
        ui.label(RichText::new("Script").strong());
        ui.add(
            egui::TextEdit::multiline(&mut self.dialogue)
                .hint_text("Enter dialogue")
                .char_limit(store::MAX_CHARS)
                .desired_rows(6)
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
        if self.profiles.len() > 1 {
            ui.separator();
            section(ui, "Paid backup accounts (optional)");
            secondary(ui,"Choose eligible paid workspaces for this session. Only an exhausted paid workspace can use a distinct approved backup before generation. No free-account cycling or retries after submission.");
            for p in &self.profiles {
                if p.id == self.selected {
                    continue;
                }
                let mut enabled = self.backup_profiles.contains(&p.id);
                if ui
                    .add_enabled(
                        self.worker.is_none() && (enabled || self.backup_profiles.len() < 4),
                        egui::Checkbox::new(&mut enabled, &p.label),
                    )
                    .changed()
                {
                    if enabled {
                        self.backup_profiles.insert(p.id.clone());
                    } else {
                        self.backup_profiles.remove(&p.id);
                    }
                }
            }
        }
        let valid = self.worker.is_none()
            && chars > 0
            && !self.selected.is_empty()
            && !self.voice.is_empty()
            && !self.model.is_empty()
            && i.quota.overage_disabled
            && (i.quota.remaining >= self.dialogue.len() as u64
                || !self.backup_profiles.is_empty());
        if primary(ui, "Generate & add at playhead", valid).clicked() {
            let profile = self.selected.clone();
            let backups = self.backup_profiles.iter().cloned().collect::<Vec<_>>();
            let profile_labels = self
                .profiles
                .iter()
                .map(|p| (p.id.clone(), p.label.clone()))
                .collect::<std::collections::BTreeMap<_, _>>();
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
                let (speech, used) = api::generate_with_backups(
                    &profile,
                    &backups,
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
                    profile_used: profile_labels
                        .get(&used)
                        .cloned()
                        .unwrap_or_else(|| "Selected profile".into()),
                }))
            });
        }
    }
}

fn secondary(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.)
            .color(theme::palette().text_muted),
    );
}
fn section(ui: &mut egui::Ui, title: impl Into<String>) {
    ui.label(
        RichText::new(title.into())
            .size(16.)
            .strong()
            .color(theme::palette().text),
    );
}
fn card(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    let p = theme::palette();
    let width = ui.available_width();
    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1., p.border))
        .inner_margin(14)
        .corner_radius(14)
        .show(ui, |ui| {
            ui.set_width((width - 30.).max(1.));
            ui.spacing_mut().item_spacing.y = 10.;
            body(ui);
        });
}
fn primary(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let p = theme::palette();
    let b = egui::Button::new(RichText::new(label).strong().color(if enabled {
        p.accent_text
    } else {
        p.text_muted
    }))
    .fill(if enabled { p.mint } else { p.surface })
    .corner_radius(10)
    .min_size(egui::vec2(ui.available_width(), 44.));
    ui.add_enabled(enabled, b)
}
fn secondary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let p = theme::palette();
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).strong())
            .fill(p.surface)
            .stroke(egui::Stroke::new(1., p.border))
            .corner_radius(10)
            .min_size(egui::vec2(ui.available_width(), 42.)),
    )
}
fn usage_bar(ui: &mut egui::Ui, used: u64, limit: u64) {
    let p = theme::palette();
    let frac = (used as f64 / limit.max(1) as f64).clamp(0., 1.) as f32;
    ui.add(
        egui::ProgressBar::new(frac)
            .desired_width(ui.available_width())
            .desired_height(16.)
            .fill(p.accent)
            .show_percentage(),
    );
}
fn quota_card(ui: &mut egui::Ui, q: &api::Quota) {
    let p = theme::palette();
    ui.label(
        RichText::new(format!("{} / {} credits left", q.remaining, q.limit))
            .size(18.)
            .strong()
            .color(p.text),
    );
    usage_bar(ui, q.used, q.limit);
    secondary(ui, format!("{} plan · {} used", q.tier, q.used));
    if let Some(t) = q.next_reset_unix {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let h = t.saturating_sub(now) / 3600;
        secondary(ui, format!("Next reset: {}", api::reset_label(t)));
        secondary(ui, format!("Resets in {}d {}h", h / 24, h % 24));
    } else {
        secondary(ui, "Reset date not provided");
    }
    if !q.overage_disabled {
        ui.label(RichText::new("Disable usage-based billing before generating.").color(p.danger));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_workspace_fits_phone_and_desktop() {
        for width in [320., 390., 1280.] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut panel = Panel::default();
            panel.open = true;
            panel.accounts_tab = true;
            panel.adding = true;
            panel.loaded = true;
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 800.),
                    )),
                    ..Default::default()
                },
                |ui| panel.workspace_draw(ui, None),
            );
            let mut labels = Vec::new();
            for item in &out.shapes {
                if let egui::Shape::Text(t) = &item.shape {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    assert!(
                        r.left() >= -1. && r.right() <= width + 1.,
                        "{width}: {} {r:?}",
                        t.galley.text()
                    );
                    labels.push(t.galley.text().to_owned());
                }
            }
            let labels = labels.join("\n");
            for expected in [
                "ElevenLabs",
                "Your voice accounts",
                "Profile name",
                "ElevenLabs API key",
                "Save profile",
                "Allow MCP voice requests",
            ] {
                assert!(
                    labels.contains(expected),
                    "{width}: missing {expected} in {labels}"
                );
            }
            assert!(!labels.contains("sk_"));
            out.drop_without_applying_deltas();
        }
    }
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
