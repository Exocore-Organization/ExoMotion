//! Only user-selected files are exposed to the editor. No disk or gallery scan.
use super::{browser::Item, Asset, LIMIT, SIZE_ERROR};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) enum Pick {
    Visual(Asset),
    Model(String, crate::spatial::Model),
    Rig(crate::server::PreparedRig),
    World(crate::server::PreparedWorld),
    Audio(String, crate::audio::Prepared),
    Library(Vec<Item>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ResourceKind {
    Model,
    Visual,
    Audio,
    Rig,
    World,
}
impl ResourceKind {
    pub(super) fn from_path(path: &str) -> Option<Self> {
        let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "glb" | "blend" => Some(Self::Model),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "mp4" => Some(Self::Visual),
            "mp3" | "m4a" => Some(Self::Audio),
            "exojoint" => Some(Self::Rig),
            "exoworld" => Some(Self::World),
            _ => None,
        }
    }
}
type ResultItem = Result<Option<Pick>, String>;
#[derive(Default)]
pub(crate) struct Picker {
    pending: Option<Receiver<ResultItem>>,
}

impl Picker {
    pub(crate) fn pick(&mut self, ctx: &egui::Context) {
        self.start(ctx, false, false)
    }

    pub(crate) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn poll(&mut self) -> Option<Result<Asset, String>> {
        self.next().map(|result| {
            result.and_then(|item| match item {
                Pick::Visual(asset) => Ok(asset),
                Pick::Audio(..) | Pick::Library(_) | Pick::Model(..) | Pick::Rig(_) | Pick::World(_) => {
                    Err("Choose a photo or video".into())
                }
            })
        })
    }

    pub(super) fn next(&mut self) -> Option<Result<Pick, String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Could not open the file manager".into()),
        };
        self.pending = None;
        result.transpose()
    }

    pub(super) fn template_resource(
        &mut self,
        ctx: &egui::Context,
        choice: super::template_resources::Choice,
        scene: Option<f32>,
    ) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| -> ResultItem {
                let _work = super::template_resources::RESOURCE_WORK
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let super::template_resources::Choice { id, path, kind, animation } = choice;
                if let Some(sequence)=animation {
                    if scene.is_some() || kind != ResourceKind::Visual || sequence.paths.len()<2
                        || sequence.paths.len()>crate::sprite_animation::MAX_FRAMES
                        || !sequence.paths.iter().all(|p| super::template_resources::still_frame_path(p)) {
                        return Err("Choose 2 or more still sprite frames in the 2D editor".into());
                    }
                    let mut frames=Vec::with_capacity(sequence.paths.len());
                    let mut pixels=0u64;
                    for path in &sequence.paths {
                        let (_,data)=super::template_resources::retry_pack(|| {
                            crate::server::template_cached_media_open(&id,path)
                        })?;
                        let frame=crate::sprite_animation::decode_sequence_frame(&data)?;
                        pixels=pixels.saturating_add(u64::from(frame.width())*u64::from(frame.height()));
                        if pixels>16*1024*1024 {return Err("Sprite sequence exceeds native frame memory budget".into());}
                        frames.push(frame);
                    }
                    let encoded=crate::sprite_animation::encode_individual(&frames,sequence.fps)?;
                    let name=sequence.name.trim();
                    let name=if name.is_empty() {"Custom sprite"} else {name};
                    // Name only labels the embedded media asset; it is not a path.
                    let name=name.chars().filter(|c| !c.is_control() && !matches!(*c,'/'|'\\')).take(64).collect::<String>();
                    let asset=Asset::read(&format!("{}.gif",if name.is_empty() {"Custom sprite"} else {&name}),encoded.bytes)?;
                    return Ok(Some(Pick::Visual(asset)));
                }
                if ResourceKind::from_path(&path) != Some(kind) {
                    return Err("Unsupported resource".into());
                }
                if matches!(kind, ResourceKind::Audio | ResourceKind::Rig | ResourceKind::World) && scene.is_some() {
                    return Err("Insert audio, 2D rigs and ready worlds on the main timeline".into());
                }
                let picked = match kind {
                    ResourceKind::Model => {
                        let (name, model) = super::template_resources::retry_pack(|| {
                            crate::server::template_cached_model_open(&id, &path)
                        })?;
                        Pick::Model(name, model)
                    }
                    ResourceKind::Visual => {
                        let (name, data) = super::template_resources::retry_pack(|| {
                            crate::server::template_cached_media_open(&id, &path)
                        })?;
                        let asset = Asset::read(&name, data)?;
                        if let Some(start) = scene {
                            Pick::Model(name, crate::spatial::Model::picture(asset, start))
                        } else {
                            Pick::Visual(asset)
                        }
                    }
                    ResourceKind::World => {
                        let world=super::template_resources::retry_pack(||crate::server::template_cached_world_open(&id,&path))?;
                        Pick::World(world)
                    }
                    ResourceKind::Rig => {
                        let rig = super::template_resources::retry_pack(|| {
                            crate::server::template_cached_rig_open(&id, &path)
                        })?;
                        Pick::Rig(rig)
                    }
                    ResourceKind::Audio => {
                        let (name, data) = super::template_resources::retry_pack(|| {
                            crate::server::template_cached_media_open(&id, &path)
                        })?;
                        Pick::Audio(name, crate::audio::prepare(data)?)
                    }
                };
                Ok(Some(picked))
            })
            .unwrap_or_else(|_| Err("Unable to prepare template resource".into()));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(super) fn model(&mut self, ctx: &egui::Context, grouped: bool) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let choose = || -> ResultItem {
                #[cfg(target_os = "android")]
                let files = crate::android::pick("model", true)?;
                #[cfg(target_os = "android")]
                let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
                #[cfg(not(target_os = "android"))]
                let paths = rfd::FileDialog::new()
                    .set_title("Choose a 3D model or Roblox scene and its local files")
                    .add_filter(
                        "3D model",
                        &[
                            "exomodel", "obj", "fbx", "glb", "gltf", "blend", "bin", "mtl", "rbxl",
                            "rbxlx", "rbxm", "rbxmx", "rblx", "zip",
                        ],
                    )
                    .add_filter(
                        "Roblox places and models",
                        &["rbxl", "rbxlx", "rbxm", "rbxmx", "rblx", "zip"],
                    )
                    .add_filter("All files", &["*"])
                    .pick_files()
                    .unwrap_or_default();
                if paths.is_empty() {
                    return Ok(None);
                }
                let (name, model) = crate::spatial::load(&paths)?;
                let model = if grouped {
                    model.as_group(&name)?
                } else {
                    model
                };
                Ok(Some(Pick::Model(name, model)))
            };
            let result = std::panic::catch_unwind(choose)
                .unwrap_or_else(|_| Err("Unable to read model".into()));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub(super) fn start(&mut self, ctx: &egui::Context, audio: bool, multiple: bool) {
        self.start_for(ctx, audio, multiple, None)
    }
    pub(super) fn start_for(
        &mut self,
        ctx: &egui::Context,
        audio: bool,
        multiple: bool,
        scene: Option<f32>,
    ) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        #[cfg(not(target_os = "android"))]
        let (title, extensions): (&str, &[&str]) = if audio {
            ("Choose audio", &["mp3", "m4a"])
        } else {
            (
                "Choose a photo or video",
                &["mp4", "png", "jpg", "jpeg", "webp", "bmp", "gif"],
            )
        };
        let done = move |result: ResultItem| {
            let _ = tx.send(result);
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            use std::io::Read;
            let read = || -> ResultItem {
                #[cfg(target_os = "android")]
                let files = crate::android::pick(if audio { "audio" } else { "media" }, multiple)?;
                #[cfg(target_os = "android")]
                let paths: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
                #[cfg(target_os = "android")]
                if paths.is_empty() {
                    return Ok(None);
                }
                #[cfg(not(target_os = "android"))]
                let paths = {
                    let chooser = rfd::FileDialog::new()
                        .set_title(title)
                        .add_filter(title, extensions);
                    let paths = if multiple {
                        chooser.pick_files()
                    } else {
                        chooser.pick_file().map(|p| vec![p])
                    };
                    let Some(paths) = paths else { return Ok(None) };
                    paths
                };
                let mut selection = Selection::new(paths.len())?;
                for path in paths {
                    let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("Media");
                    let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
                    if !metadata.is_file() {
                        return Err("Choose a regular file".into());
                    }
                    selection.check(metadata.len())?;
                    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
                    let mut data = Vec::with_capacity(metadata.len() as usize);
                    file.take(selection.remaining as u64 + 1)
                        .read_to_end(&mut data)
                        .map_err(|e| e.to_string())?;
                    selection.push(name, data, audio)?;
                }
                match (selection.finish(), scene) {
                    (Some(Pick::Visual(asset)), Some(start)) => Ok(Some(Pick::Model(
                        asset.name.clone(),
                        crate::spatial::Model::picture(asset, start),
                    ))),
                    (other, _) => Ok(other),
                }
            };
            done(read());
        });
    }
}

// One choice preserves direct insertion. Multiple choices populate View All,
// so the editor doesn't stack an arbitrary number of clips at one playhead.
// Keep compressed data only and enforce an aggregate limit before every read.
struct Selection {
    batch: bool,
    remaining: usize,
    selected: Option<Pick>,
}

impl Selection {
    fn new(count: usize) -> Result<Self, String> {
        if count > 16 {
            return Err("Choose up to 16 files at a time".into());
        }
        Ok(Self {
            batch: count > 1,
            remaining: LIMIT,
            selected: None,
        })
    }

    fn check(&self, size: u64) -> Result<(), String> {
        if size == 0 || size > self.remaining as u64 {
            return Err(if self.batch {
                "Choose up to 20 MiB total, without empty files"
            } else {
                SIZE_ERROR
            }
            .into());
        }
        Ok(())
    }

    fn push(&mut self, name: &str, bytes: Vec<u8>, audio: bool) -> Result<(), String> {
        self.check(bytes.len() as u64)?;
        self.remaining -= bytes.len();
        let picked = if audio {
            Pick::Audio(
                name.chars().take(180).collect(),
                crate::audio::prepare(bytes)?,
            )
        } else {
            Pick::Visual(Asset::read(name, bytes)?)
        };
        if self.batch {
            let entry = Item::stage(picked)?;
            if let Pick::Library(items) = self
                .selected
                .get_or_insert_with(|| Pick::Library(Vec::new()))
            {
                items.push(entry);
            }
        } else {
            self.selected = Some(picked);
        }
        Ok(())
    }

    fn finish(self) -> Option<Pick> {
        self.selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLIP: &[u8] = include_bytes!("../server/tests/silent.mp4");

    #[test]
    fn gallery_picker_keeps_single_file_creation_separate_from_browsing() {
        let mut single = Selection::new(1).unwrap();
        single.push("first.mp4", CLIP.to_vec(), false).unwrap();
        assert!(matches!(single.finish(), Some(Pick::Visual(_))));
        let mut batch = Selection::new(2).unwrap();
        batch.push("first.mp4", CLIP.to_vec(), false).unwrap();
        assert!(batch.check(LIMIT as u64).is_err());
        batch.push("second.mp4", CLIP.to_vec(), false).unwrap();
        assert!(matches!(batch.finish(),Some(Pick::Library(items)) if items.len()==2));
        assert!(Selection::new(17).is_err());
        assert!(Selection::new(1).unwrap().check(0).is_err());
        assert!(Selection::new(0).unwrap().finish().is_none());
    }
}
