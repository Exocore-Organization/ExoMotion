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
    AccountInfo(Result<api::Quota, String>),
    More(api::VoicesPage),
    Generated(Take),
    BackupStatus(String),
    BackupImported(usize, usize),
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
    new_key: String,
    new_mcp: bool,
    adding: bool,
    backup_mode: Option<bool>,
    backup_password: String,
    backup_confirm: String,
    open: bool,
    accounts_tab: bool,
    backup_profiles: std::collections::BTreeSet<String>,
    delete_pending: Option<String>,
    status: String,
    inspection: Option<Inspection>,
    overview: Option<api::QuotaOverview>,
    account_info: std::collections::BTreeMap<String, Result<api::Quota, String>>,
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
        self.backup_password.zeroize();
        self.backup_confirm.zeroize();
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
                    self.account_info
                        .retain(|id, _| profiles.iter().any(|p| p.id == *id));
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
        self.clear_backup();
    }
    fn clear_backup(&mut self) {
        self.backup_password.zeroize(); self.backup_password.clear();
        self.backup_confirm.zeroize(); self.backup_confirm.clear();
        self.backup_mode=None;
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
        self.start_for(ctx, self.selected.clone(), job);
    }
    fn start_for(
        &mut self,
        ctx: &egui::Context,
        profile: String,
        job: impl FnOnce() -> Result<ResultData, String> + Send + 'static,
    ) {
        if self.worker.is_some() {
            return;
        }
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
                self.worker = Some(Work { profile, rx });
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
                    Ok(ResultData::BackupStatus(message)) => self.status=message,
                    Ok(ResultData::BackupImported(added,skipped)) => {
                        self.clear_inspection();self.load();
                        self.status=format!("Imported {added} key(s), skipped {skipped} existing. Enable MCP locally if needed.");
                    }
                    Ok(ResultData::Overview(overview)) => {
                        self.account_info.clear();
                        self.overview = Some(overview);
                        self.status =
                            "Account quotas refreshed (no generation credits used)".into();
                    }
                    Ok(ResultData::AccountInfo(info)) => {
                        self.status = if info.is_ok() {
                            "Account info updated · no generation credits used".into()
                        } else {
                            "Could not retrieve account info. See the key card.".into()
                        };
                        self.overview = None; // combined snapshot may now be stale
                        self.account_info.insert(profile, info);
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
                        self.account_info.clear();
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
        if self.entry(ui, "ElevenLabs", "API keys, usage and reset dates") {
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
            self.delete_pending = None;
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
                        ui.label(RichText::new("Your API keys").size(23.).strong());
                        secondary(ui,"Save a key, then get its actual credits and next reset.");
                        self.profile_controls(ui);
                    } else if let Some(state) = editor.as_deref_mut() {
                        ui.label(RichText::new("Create voice-over").size(23.).strong());
                        secondary(ui,"Choose a saved key, voice and model, then add dialogue to the timeline.");
                        if self.profiles.is_empty() {
                            card(ui, |ui| {
                                ui.label(RichText::new("Set up your voice account").size(17.).strong());
                                secondary(ui,"Add an ElevenLabs API key to browse voices and generate audio.");
                                if primary(ui,"Add API key",true).clicked() { self.accounts_tab = true; self.adding = true; }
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
            .unwrap_or("Choose API key")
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
                    self.delete_pending = None;
                    for p in &mut self.profiles {
                        p.active = p.id == self.selected;
                    }
                    self.status = "API key selected".into();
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
    fn accept_paste(&mut self, mut text: String) {
        // Plain token only. Reject oversized/multiline/non-token clipboard
        // contents instead of silently truncating them into a different key.
        if text.len() <= 512 && store::valid_key(text.trim()) {
            self.clear_secret();
            self.new_key = text.trim().to_owned();
            self.status = "API key pasted · ready to save".into();
        } else {
            self.status = "Clipboard does not contain a valid API key".into();
        }
        text.zeroize();
    }
    fn key_form(&mut self, ui: &mut egui::Ui, busy: bool) {
        let id = egui::Id::new("elevenlabs-private-key");
        card(ui, |ui| {
            section(ui, "Add API key");
            secondary(ui, format!("API Key {}", self.profiles.len() + 1));
            // Desktop Ctrl+V and RequestPaste are native egui-winit clipboard
            // events. Consume only while this private input has keyboard focus.
            if ui.memory(|m| m.has_focus(id)) {
                let pastes = ui.input_mut(|input| {
                    let mut values = Vec::new();
                    input.events.retain_mut(|event| {
                        if let egui::Event::Paste(text) = event {
                            values.push(std::mem::take(text));
                            false
                        } else {
                            true
                        }
                    });
                    values
                });
                for text in pastes {
                    self.accept_paste(text);
                }
            }
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 78. - ui.spacing().item_spacing.x).max(54.);
                ui.add_enabled_ui(!busy, |ui| {
                    ui.add_sized(
                        [width, 42.],
                        egui::TextEdit::singleline(&mut self.new_key)
                            .id(id)
                            .password(true)
                            .hint_text("Enter or paste key")
                            .char_limit(256),
                    );
                });
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new("Paste")
                            .min_size(egui::vec2(78., 42.))
                            .corner_radius(9),
                    )
                    .clicked()
                {
                    #[cfg(target_os = "android")]
                    {
                        match crate::android::paste_text() {
                            Ok(Some(text)) => self.accept_paste(text),
                            Ok(None) => {
                                self.status =
                                    "No plain API key text in clipboard. Copy the key first.".into()
                            }
                            Err(e) => self.status = e,
                        }
                        ui.memory_mut(|m| m.surrender_focus(id));
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        self.status =
                            "Paste requested. If nothing appears, copy the API key again.".into();
                        ui.memory_mut(|m| m.request_focus(id));
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    }
                }
            });
            if !self.status.is_empty() {
                secondary(ui, &self.status);
            }
            // Password widgets mask painting/copy; also discard undo history
            // so a cleared credential cannot be resurrected by Ctrl+Z.
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                state.clear_undoer();
                egui::TextEdit::store_state(ui.ctx(), id, state);
            }
            ui.checkbox(&mut self.new_mcp, "Allow MCP voice requests");
            if primary(
                ui,
                "Save API key",
                !busy && store::valid_key(self.new_key.trim()),
            )
            .clicked()
            {
                ui.memory_mut(|m| m.surrender_focus(id));
                let mut raw = std::mem::take(&mut self.new_key);
                let key = raw.trim().to_owned();
                raw.zeroize();
                match store::add_key(key, self.new_mcp) {
                    Ok(profile) => {
                        self.adding = false;
                        self.new_mcp = false;
                        self.clear_inspection();
                        self.load();
                        self.selected = profile.id;
                        self.status =
                            "API key saved locally. Tap Get info to check credits.".into();
                    }
                    Err(e) => self.status = e,
                }
            }
            if secondary_button(ui, "Cancel", true).clicked() {
                self.adding = false;
                self.new_mcp = false;
                self.clear_secret();
                ui.memory_mut(|m| m.surrender_focus(id));
            }
            secondary(ui, store::storage_note());
        });
    }
    fn choose_key(&mut self, id: &str) {
        match store::set_active(id) {
            Ok(()) => {
                self.selected = id.to_owned();
                for p in &mut self.profiles {
                    p.active = p.id == id;
                }
                self.clear_inspection();
                self.backup_profiles.clear();
                self.delete_pending = None;
                self.status = "API key selected".into();
            }
            Err(e) => self.status = e,
        }
    }
    fn backup_controls(&mut self, ui: &mut egui::Ui, busy: bool) {
        card(ui, |ui| {
            section(ui,"Encrypted key backup");
            secondary(ui,"Move your saved keys between devices. The backup is password-protected and includes credentials, so keep it private.");
            if self.backup_mode.is_none() {
                ui.horizontal(|ui| {
                    let width=((ui.available_width()-ui.spacing().item_spacing.x)/2.).max(45.);
                    for (export,label) in [(true,"Export"),(false,"Import")] {
                        if ui.add_enabled(!busy && (!export || !self.profiles.is_empty()),
                            egui::Button::new(label).min_size(egui::vec2(width,42.)).corner_radius(9)).clicked(){
                            self.clear_backup();self.backup_mode=Some(export);self.status.clear();
                        }
                    }
                });
            } else {
                let export=self.backup_mode==Some(true);
                secondary(ui,if export {"Choose a strong backup password, at least 12 characters."}else{"Enter the password used when this backup was exported."});
                let id=ui.id().with("voice-backup-password");
                ui.add(egui::TextEdit::singleline(&mut self.backup_password).id(id).password(true).desired_width(ui.available_width()).hint_text("Backup password"));
                let mut valid=(12..=128).contains(&self.backup_password.len());
                if export {
                    let confirm_id=ui.id().with("voice-backup-repeat");
                    ui.add(egui::TextEdit::singleline(&mut self.backup_confirm).id(confirm_id).password(true).desired_width(ui.available_width()).hint_text("Repeat password"));
                    valid &= self.backup_password==self.backup_confirm;
                    if let Some(mut state)=egui::TextEdit::load_state(ui.ctx(),confirm_id){state.clear_undoer();egui::TextEdit::store_state(ui.ctx(),confirm_id,state);}
                }
                if let Some(mut state)=egui::TextEdit::load_state(ui.ctx(),id){state.clear_undoer();egui::TextEdit::store_state(ui.ctx(),id,state);}
                if primary(ui,if export {"Export encrypted backup"}else{"Choose backup file"},!busy&&valid).clicked(){
                    let password=zeroize::Zeroizing::new(std::mem::take(&mut self.backup_password));
                    self.clear_backup();
                    self.start(ui.ctx(),move||{
                        if export {
                            let bytes=store::export_backup(&password)?;
                            #[cfg(target_os="android")]
                            {
                                crate::android::voice_backup_export(&bytes,"ExoMotion-ElevenLabs.exovoice")?;
                                Ok(ResultData::BackupStatus("Choose the backup destination; Android confirms when encrypted file is saved.".into()))
                            }
                            #[cfg(not(target_os="android"))]
                            {
                                use std::io::Write;
                                let Some(path)=rfd::FileDialog::new().add_filter("Encrypted voice backup",&["exovoice"]).set_file_name("ExoMotion-ElevenLabs.exovoice").save_file() else {
                                    return Ok(ResultData::BackupStatus("Backup export cancelled".into()));
                                };
                                let parent=path.parent().ok_or("Invalid backup destination")?;
                                let mut file=tempfile::NamedTempFile::new_in(parent).map_err(|_|"Cannot save encrypted backup")?;
                                file.write_all(&bytes).map_err(|_|"Cannot save encrypted backup")?;
                                file.as_file().sync_all().map_err(|_|"Cannot save encrypted backup")?;
                                file.persist(&path).map_err(|_|"Cannot save encrypted backup")?;
                                Ok(ResultData::BackupStatus("Encrypted backup exported".into()))
                            }
                        } else {
                            #[cfg(target_os="android")]
                            let selected=crate::android::pick("voice_backup",false)?.into_iter().next();
                            #[cfg(target_os="android")]
                            let path=selected.as_ref().map(|f|f.path.clone());
                            #[cfg(not(target_os="android"))]
                            let path=rfd::FileDialog::new().add_filter("Encrypted voice backup",&["exovoice"]).pick_file();
                            let Some(path)=path else { return Ok(ResultData::BackupStatus("Backup import cancelled".into())); };
                            use std::io::Read;
                            let mut bytes=Vec::new();
                            std::fs::File::open(path).map_err(|_|"Cannot open backup file")?.take(store::MAX_BACKUP_BYTES as u64+1).read_to_end(&mut bytes).map_err(|_|"Cannot read backup file")?;
                            let (added,skipped)=store::import_backup(&bytes,&password)?;
                            Ok(ResultData::BackupImported(added,skipped))
                        }
                    });
                    self.status="Preparing encrypted backup…".into();
                }
                if secondary_button(ui,"Cancel",!busy).clicked(){self.clear_backup();}
            }
        });
    }
    fn profile_controls(&mut self, ui: &mut egui::Ui) {
        if !self.loaded {
            self.load();
        }
        let busy = self.worker.is_some();
        if !self.profiles.is_empty() && !self.adding {
            card(ui, |ui| {
                section(ui, "All account credits");
                if let Some(summary) = &self.overview {
                    if summary.verified_workspaces > 0 {
                        ui.label(
                            RichText::new(format!(
                                "{} remaining / {} limit",
                                summary.total_remaining, summary.total_limit
                            ))
                            .size(20.)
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
                    } else {
                        secondary(
                            ui,
                            "No verified workspace totals available. Check each key individually.",
                        );
                    }
                    if summary.unverified_profiles > 0 {
                        secondary(
                            ui,
                            format!(
                                "{} key(s) excluded: identity or quota unavailable.",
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
                    secondary(
                        ui,
                        "Verified distinct workspaces only; not a pooled spendable balance.",
                    );
                    secondary(ui, "Consolidated billing may share credits.");
                } else {
                    secondary(
                        ui,
                        "Refresh for combined quota across verified, distinct workspaces.",
                    );
                }
                if secondary_button(ui, "Refresh all account usage", !busy).clicked() {
                    self.start(ui.ctx(), move || {
                        Ok(ResultData::Overview(api::quota_overview(false)?))
                    });
                }
            });
        }
        if !self.adding { self.backup_controls(ui,busy); }
        if self.adding {
            self.key_form(ui, busy);
        } else if primary(
            ui,
            "+ Add API key",
            !busy && self.profiles.len() < store::MAX_PROFILES,
        )
        .clicked()
        {
            self.adding = true;
            self.status.clear();
        }
        if self.profiles.is_empty() && !self.adding {
            card(ui, |ui| {
                section(ui, "No saved API keys");
                secondary(
                    ui,
                    "Add a key to check ElevenLabs credits or create voice-over.",
                );
            });
        }
        // Clone only redacted metadata; no secret leaves private storage.
        let profiles = self.profiles.clone();
        for profile in profiles {
            let row = self
                .overview
                .as_ref()
                .and_then(|summary| summary.profiles.iter().find(|r| r.profile_id == profile.id))
                .cloned();
            let info = self.account_info.get(&profile.id).cloned();
            let active = self.selected == profile.id;
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    section(ui, &profile.label);
                    if active {
                        ui.label(
                            RichText::new("ACTIVE")
                                .strong()
                                .size(11.)
                                .color(theme::palette().accent_dark),
                        );
                    }
                });
                secondary(ui, "••••••••  ·  Saved locally");
                secondary(
                    ui,
                    "Workspace / subscription usage · key-specific cap unavailable",
                );
                if let Some(result) = info.as_ref() {
                    match result {
                        Ok(q) => quota_card(ui, q),
                        Err(e) => {
                            ui.label(RichText::new(e).size(12.).color(theme::palette().danger));
                            secondary(ui, "Usage unavailable; no balance was verified.");
                        }
                    }
                } else if let Some(q) = row.as_ref().and_then(|r| r.quota.as_ref()) {
                    quota_card(ui, q);
                } else if let Some(e) = row.as_ref().and_then(|r| r.error.as_ref()) {
                    ui.label(RichText::new(e).size(12.).color(theme::palette().danger));
                    secondary(ui, "Usage unavailable; no balance was verified.");
                } else {
                    secondary(ui, "Credits and reset not checked yet.");
                }
                if let Some(shared) = row.as_ref().and_then(|r| r.shared_with.as_ref()) {
                    secondary(
                        ui,
                        format!("Shares quota with {shared} (not counted twice)"),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    let w = ((ui.available_width() - 8.) / 2.).max(80.);
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(RichText::new("Get info").strong().color(if busy {
                                theme::palette().text_muted
                            } else {
                                theme::palette().ink
                            }))
                            .fill(if busy {
                                theme::palette().surface
                            } else {
                                theme::palette().mint
                            })
                            .min_size(egui::vec2(w, 40.))
                            .corner_radius(9),
                        )
                        .clicked()
                    {
                        let id = profile.id.clone();
                        self.start_for(ui.ctx(), id.clone(), move || {
                            Ok(ResultData::AccountInfo(api::quota(&id, false)))
                        });
                    }
                    if !active
                        && ui
                            .add_enabled(
                                !busy,
                                egui::Button::new("Use key")
                                    .min_size(egui::vec2(w, 40.))
                                    .corner_radius(9),
                            )
                            .clicked()
                    {
                        self.choose_key(&profile.id);
                    }
                    if busy
                        && self
                            .worker
                            .as_ref()
                            .is_some_and(|w| w.profile == profile.id)
                    {
                        ui.spinner();
                    }
                });
                let mut mcp = profile.mcp_enabled;
                if ui
                    .add_enabled(
                        !busy,
                        egui::Checkbox::new(&mut mcp, "Allow MCP voice requests"),
                    )
                    .changed()
                {
                    match store::set_mcp(&profile.id, mcp) {
                        Ok(()) => {
                            if let Some(p) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
                                p.mcp_enabled = mcp;
                                if !mcp { p.mcp_always_allow = false; }
                            }
                            self.status = if mcp { "MCP enabled" } else { "MCP disabled" }.into();
                        }
                        Err(e) => self.status = e,
                    }
                }
                if mcp {
                    let mut always = profile.mcp_always_allow;
                    if ui.add_enabled(!busy, egui::Checkbox::new(&mut always, "Always allow MCP voice requests")).changed() {
                        match store::set_mcp_always_allow(&profile.id, always) {
                            Ok(()) => {
                                if let Some(p) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
                                    p.mcp_always_allow = always;
                                }
                                self.status = if always {"Always allow enabled for this key"} else {"Per-request confirmation restored"}.into();
                            }
                            Err(e) => self.status=e,
                        }
                    }
                    secondary(ui, "Trusted MCP clients may spend this key’s included credits without asking each time. No overage or backup routing is authorized by this switch.");
                }
                if self.delete_pending.as_deref() == Some(profile.id.as_str()) {
                    secondary(ui, "Remove only this saved key?");
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(
                                    RichText::new("Remove key").color(theme::palette().danger),
                                )
                                .min_size(egui::vec2(104., 38.)),
                            )
                            .clicked()
                        {
                            match store::remove(&profile.id) {
                                Ok(()) => {
                                    self.clear_inspection();
                                    self.account_info.remove(&profile.id);
                                    self.load();
                                    self.status = "API key removed".into();
                                }
                                Err(e) => self.status = e,
                            }
                            self.delete_pending = None;
                        }
                        if ui.button("Cancel").clicked() {
                            self.delete_pending = None;
                        }
                    });
                } else if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(
                            RichText::new("Remove").color(theme::palette().text_muted),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.delete_pending = Some(profile.id.clone());
                }
            });
        }
        if !self.adding {
            self.draw_status(ui);
        }
        secondary(ui,"Always allow is per key and can be revoked here. Included credits only. Paid backup routing is separately opt-in. Free plan is noncommercial.");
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
    if limit == 0 {
        secondary(
            ui,
            "Usage percentage unavailable (no included allocation reported)",
        );
        return;
    }
    let actual = used as f64 / limit as f64;
    let frac = actual.clamp(0., 1.) as f32;
    ui.add(
        egui::ProgressBar::new(frac)
            .desired_width(ui.available_width())
            .desired_height(16.)
            .fill(p.accent)
            .text(format!("{:.1}% used", actual * 100.)),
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
        let label = api::reset_label(t);
        secondary(ui, format!("Next reset: {label}"));
        if label != "Reset date unavailable" {
            if t > now {
                let h = (t - now) / 3600;
                secondary(ui, format!("Resets in {}d {}h", h / 24, h % 24));
            } else {
                secondary(ui, "Reported reset is due or past · refresh Get info");
            }
        }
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
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 800.),
                    )),
                    ..Default::default()
                },
                |ui| panel.workspace_draw(ui, None),
            );
            out.textures_delta.clear();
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
                "Your API keys",
                "API Key 1",
                "Enter or paste key",
                "Paste",
                "Save API key",
                "Allow MCP voice requests",
            ] {
                assert!(
                    labels.contains(expected),
                    "{width}: missing {expected} in {labels}"
                );
            }
            assert!(!labels.contains("sk_"));
            assert!(!labels.contains("Profile name"));
            out.drop_without_applying_deltas();
        }
    }
    #[test]
    fn explicit_native_paste_and_keyboard_paste_save_without_name_or_secret_rendering() {
        store::with_test_vault(|| {
            for width in [360., 1280.] {
                let ctx = egui::Context::default();
                theme::apply(&ctx);
                let mut panel = Panel::default();
                panel.open = true;
                panel.accounts_tab = true;
                panel.adding = true;
                panel.loaded = true;
                let frame = |panel: &mut Panel, events: Vec<egui::Event>| {
                    ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 780.),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| panel.workspace_draw(ui, None),
                    )
                };
                let find = |out: &egui::FullOutput, label: &str| {
                    out.shapes
                        .iter()
                        .find_map(|s| {
                            if let egui::Shape::Text(t) = &s.shape {
                                if t.galley.text() == label {
                                    return Some(t.galley.rect.translate(t.pos.to_vec2()).center());
                                }
                            }
                            None
                        })
                        .expect("native control visible")
                };
                let out = frame(&mut panel, vec![]);
                let pos = find(&out, "Paste");
                out.drop_without_applying_deltas();
                let pointer = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(
                    &mut panel,
                    vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
                )
                .drop_without_applying_deltas();
                let out = frame(&mut panel, vec![pointer(pos, false)]);
                assert!(out
                    .viewport_output
                    .values()
                    .flat_map(|v| v.commands.iter())
                    .any(|c| matches!(c, egui::ViewportCommand::RequestPaste)));
                out.drop_without_applying_deltas();
                let dummy = format!("sk_dummy_test_only_{width:.0}_0123456789");
                let out = frame(&mut panel, vec![egui::Event::Paste(dummy.clone())]);
                assert_eq!(panel.new_key, dummy);
                assert!(!out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("sk_dummy"))));
                out.drop_without_applying_deltas();
                // Invalid clipboard text is rejected, not truncated.
                panel.accept_paste("x".repeat(700));
                assert_eq!(panel.new_key, dummy);
                let out = frame(&mut panel, vec![]);
                let save = find(&out, "Save API key");
                out.drop_without_applying_deltas();
                frame(
                    &mut panel,
                    vec![egui::Event::PointerMoved(save), pointer(save, true)],
                )
                .drop_without_applying_deltas();
                frame(&mut panel, vec![pointer(save, false)]).drop_without_applying_deltas();
                assert!(panel.new_key.is_empty());
                let list = store::list().unwrap();
                assert!(list.last().unwrap().label.starts_with("API Key "));
                assert!(!serde_json::to_string(&list).unwrap().contains("sk_dummy"));
            }
        });
    }
    #[test]
    fn per_key_info_is_independent_of_active_key_and_handles_failures() {
        let ctx = egui::Context::default();
        let mut panel = Panel::default();
        panel.selected = "selected".into();
        let (tx, rx) = mpsc::sync_channel(1);
        panel.worker = Some(Work {
            profile: "other".into(),
            rx,
        });
        tx.send(Ok(ResultData::AccountInfo(Err(
            "ElevenLabs denied this operation. Check key scope and plan.".into(),
        ))))
        .unwrap();
        panel.poll(&ctx, None);
        assert_eq!(panel.selected, "selected");
        assert!(matches!(panel.account_info.get("other"), Some(Err(_))));
        assert!(!panel.account_info.contains_key("selected"));
    }

    #[test]
    fn capture_numbered_key_workspace_with_dummy_quota() {
        let Some(dir) = std::env::var_os("EXOMOTION_ELEVENLABS_CAPTURE_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (width, height, platform) in [(360., 780., "mobile"), (1120., 820., "desktop")] {
            for form in [false, true] {
                let ctx = egui::Context::default();
                if platform == "mobile" {
                    ctx.set_os(egui::os::OperatingSystem::Android);
                }
                theme::apply(&ctx);
                let mut panel = Panel::default();
                panel.loaded = true;
                panel.open = true;
                panel.accounts_tab = true;
                panel.adding = form;
                if form {
                    panel.accept_paste("sk_dummy_fake_capture_only_0123456789".into());
                } else {
                    for n in 1..=2 {
                        panel.profiles.push(store::ProfileInfo {
                            id: format!("mock-{n}"),
                            label: format!("API Key {n}"),
                            mcp_enabled: n == 1,
                            mcp_always_allow: false,
                            active: n == 1,
                        });
                    }
                    panel.selected = "mock-1".into();
                    panel.account_info.insert(
                        "mock-1".into(),
                        Ok(api::Quota {
                            tier: "free".into(),
                            used: 1051,
                            limit: 10000,
                            remaining: 8949,
                            overage_disabled: true,
                            next_reset_unix: Some(1801285536),
                            next_reset_local: Some(api::reset_label(1801285536)),
                        }),
                    );
                    let first = panel
                        .account_info
                        .get("mock-1")
                        .unwrap()
                        .as_ref()
                        .unwrap()
                        .clone();
                    let second = api::Quota {
                        tier: "starter".into(),
                        used: 2000,
                        limit: 30000,
                        remaining: 28000,
                        overage_disabled: true,
                        next_reset_unix: None,
                        next_reset_local: None,
                    };
                    panel
                        .account_info
                        .insert("mock-2".into(), Ok(second.clone()));
                    panel.overview = Some(api::QuotaOverview {
                        profiles: panel
                            .profiles
                            .iter()
                            .zip([first, second])
                            .map(|(p, q)| api::QuotaRow {
                                profile_id: p.id.clone(),
                                label: p.label.clone(),
                                mcp_enabled: p.mcp_enabled,
                                quota: Some(q),
                                shared_with: None,
                                counted_in_total: true,
                                error: None,
                            })
                            .collect(),
                        verified_workspaces: 2,
                        total_limit: 40000,
                        total_used: 3051,
                        total_remaining: 36949,
                        unverified_profiles: 0,
                        inconsistent_workspaces: 0,
                        note: "QA example only; distinct simulated workspaces.",
                    });
                    panel.status = "QA example • simulated quota data".into();
                }
                let mut textures = std::collections::HashMap::<
                    egui::TextureId,
                    std::sync::Arc<egui::ColorImage>,
                >::new();
                let size = egui::vec2(width, height);
                for step in 0..3 {
                    let out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| panel.workspace_draw(ui, None),
                    );
                    for (&id, deltas) in &out.textures_delta.set {
                        for delta in deltas {
                            let egui::ImageData::Color(im) = &delta.image;
                            if let Some([x, y]) = delta.pos {
                                if let Some(dest) = textures.get_mut(&id) {
                                    let dest = std::sync::Arc::make_mut(dest);
                                    for j in 0..im.height() {
                                        for i in 0..im.width() {
                                            dest[(x + i, y + j)] = im[(i, j)];
                                        }
                                    }
                                }
                            } else {
                                textures.insert(id, im.clone());
                            }
                        }
                    }
                    if step == 2 {
                        let meshes = ctx.tessellate(out.shapes.clone(), out.pixels_per_point);
                        let mut img = image::RgbaImage::new(width as u32, height as u32);
                        exomotion_raster::compose(&mut img, [0, 0, 0, 255], &meshes, &textures)
                            .unwrap();
                        image::DynamicImage::ImageRgba8(img)
                            .into_rgb8()
                            .save(dir.join(format!(
                                "elevenlabs-{platform}-{}.jpg",
                                if form { "paste" } else { "accounts" }
                            )))
                            .unwrap();
                    }
                    out.drop_without_applying_deltas();
                }
            }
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
                mcp_always_allow: false,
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
                text.contains("All account credits")
                    && text.contains("8949")
                    && text.contains("10000")
                    && text.contains("key-specific cap unavailable")
                    && text.contains("UTC"),
                "{text}"
            );
            assert!(!text.contains("sk_"));
            assert!(text.find("All account credits").unwrap() < text.find("Primary").unwrap());
        }
    }
}
