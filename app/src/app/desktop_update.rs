//! File staging UI. Installer/package manager remains under user control.
use super::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
#[derive(Default)]
pub(super) struct DesktopUpdate {
    state: Option<Arc<Mutex<State>>>,
    cancel: Arc<AtomicBool>,
    selected: Option<(String, PathBuf, PathBuf)>,
}
#[derive(Default)]
struct State {
    phase: String,
    done: u64,
    total: u64,
    full: u64,
    message: String,
}
impl DesktopUpdate {
    fn start(&mut self, ctx: &egui::Context, version: semver::Version, full: Option<u64>) {
        let Some((kind, base, output)) = self.selected.clone() else {
            return;
        };
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let state = Arc::new(Mutex::new(State {
            phase: "planning".into(),
            message: "Checking exact official release assets…".into(),
            ..Default::default()
        }));
        self.state = Some(state.clone());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = crate::desktop_delta::stage_with(
                &kind,
                &base,
                &output,
                full.is_some(),
                Some((&version, full)),
                |phase, done, total, full_size| {
                    if cancel.load(Ordering::Relaxed) {
                        return Err("Cancelled".into());
                    }
                    let mut state = state.lock().unwrap();
                    state.phase = phase.into();
                    state.done = done;
                    state.total = total;
                    state.full = full_size;
                    state.message = match phase {
                        "delta" => "Downloading changed bytes…",
                        "full" => "Downloading full official file…",
                        "verifying" => "Reconstructing and verifying artifact…",
                        _ => "Checking exact official release assets…",
                    }
                    .into();
                    ctx.request_repaint();
                    Ok(())
                },
            );
            let mut s = state.lock().unwrap();
            match result {
                Ok(()) => {
                    s.phase = "ready".into();
                    s.message=format!("Verified file saved at {}. Close ExoMotion before installing or replacing the old version. No existing files were changed.",output.display());
                }
                Err(e) => {
                    s.phase = if cancel.load(Ordering::Relaxed) {
                        "cancelled"
                    } else {
                        "error"
                    }
                    .into();
                    s.message = e.to_string();
                }
            }
            ctx.request_repaint();
        });
    }
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        version: &semver::Version,
        width: f32,
    ) -> bool {
        let exe = std::env::current_exe().unwrap_or_default();
        let arch = if cfg!(target_arch = "x86_64") {
            "amd64"
        } else {
            "i386"
        };
        let deb_installed = cfg!(target_os = "linux") && exe == PathBuf::from("/usr/bin/exomotion");
        let snapshot = self.state.as_ref().map(|s| {
            let s = s.lock().unwrap();
            (s.phase.clone(), s.done, s.total, s.full, s.message.clone())
        });
        let mut close = false;
        let modal=egui::Modal::new(egui::Id::new("desktop-update")).show(ctx,|ui|{
            ui.set_width(width.min(400.));
            ui.heading(format!("Official update · v{version}"));
            if let Some((phase,done,total,full,message))=snapshot {
                ui.label(message);
                if matches!(phase.as_str(),"delta"|"full"|"verifying") && total>0 {
                    ui.add(egui::ProgressBar::new((done as f32/total as f32).clamp(0.,1.)).show_percentage());
                    ui.label(format!("{:.2} / {:.2} MB",done as f64/1e6,total as f64/1e6));
                    if phase=="delta"&&full>total{ui.label(format!("{:.2} MB saved",(full-total) as f64/1e6));}
                }
                if matches!(phase.as_str(),"error"|"cancelled") {
                    if full>0 && ui.button(format!("Download FULL file ({:.2} MB)",full as f64/1e6)).clicked(){self.start(ctx,version.clone(),Some(full));}
                    if ui.button("Choose another file / folder").clicked(){self.state=None;}
                    if ui.button("Later").clicked(){close=true;}
                }else if phase=="ready"{
                    if ui.button("Open download folder").clicked() {
                        if let Some((_,_,path))=&self.selected {
                            if let Some(folder)=path.parent() {
                                let opener=if cfg!(target_os="windows"){"explorer.exe"}else{"xdg-open"};
                                let _=std::process::Command::new(opener).arg(folder).spawn();
                            }
                        }
                    }
                    if ui.button("Done").clicked(){close=true;}
                }else if phase!="verifying" && ui.button("Cancel").clicked(){self.cancel.store(true,Ordering::Relaxed);}
            }else{
                ui.label("Use changed bytes when the exact official base is available. If not, the full file requires separate approval. This stages a verified file without changing the running program.");
                if deb_installed{ui.label("Debian installation: select the old downloaded .deb if retained. Package updates use your normal package manager; the installed binary is not the original .deb.");}
                if ui.button(if deb_installed{"Select old .deb & download folder"}else{"Select download folder"}).clicked(){
                    let kind=if cfg!(target_os="windows"){"windows-x64".into()}else{format!("{}-{arch}",if deb_installed{"deb"}else{"linux"})};
                    let base=if deb_installed{rfd::FileDialog::new().add_filter("Debian package",&["deb"]).pick_file().unwrap_or_default()}else{exe.clone()};
                    match crate::desktop_delta::file_name(&kind,version) {
                        Ok(filename)=>if let Some(folder)=rfd::FileDialog::new().pick_folder(){self.selected=Some((kind,base,folder.join(filename)));self.start(ctx,version.clone(),None);},
                        Err(e)=>self.state=Some(Arc::new(Mutex::new(State {phase:"error".into(),message:e.to_string(),..Default::default()})))
                    }
                }
                if ui.button("Open release page instead").clicked(){ctx.open_url(egui::OpenUrl::new_tab(format!("https://github.com/Exocore-Organization/ExoMotion/releases/tag/v{version}")));close=true;}
                if ui.button("Later").clicked(){close=true;}
            }
        });
        if self.state.is_none() && modal.should_close() {
            close = true
        }
        if close {
            *self = Self::default();
        }
        close
    }
}
