//! A bounded declarative scene from an already verified private template pack.
//! A preset references only indexed images; it cannot execute code or open
//! arbitrary filesystem paths. Insertion produces ordinary native layers.
use super::*;
use crate::state::{self, EditorState, FillMediaFit, Layer, LayerKind};
use exomotion_shared::project::{Clip, MediaKind, MediaRef, Rational, Track, TrackKind};
use std::{io::Write, sync::Arc};

const MANIFEST_LIMIT: u64 = 64 << 10;
const MAX_FLAT_LAYERS: usize = 8;
const MAX_GROUP_LAYERS: usize = 32;
const SOURCE_BYTES: u64 = 16 << 20;
const MAX_PIXELS: u64 = 16 << 20;
const PROJECT_BYTES: u64 = 64 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    name: String,
    #[serde(default)]
    thumbnail: Option<String>,
    /// Preserve legacy flat insertion unless this pack explicitly declares a group.
    #[serde(default)]
    grouped: bool,
    layers: Vec<WorldLayer>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldLayer {
    name: String,
    path: String,
    position: [f32; 2],
    scale: [f32; 2],
    #[serde(default)]
    scroll: Option<crate::world_scroll::Settings>,
}

fn image_descriptor<'a>(files: &'a [FileDescriptor], relative: &str) -> Result<&'a FileDescriptor,String> {
    if !relative_path(relative) || !relative.rsplit_once('.').is_some_and(|(_,ext)|matches!(
        ext.to_ascii_lowercase().as_str(),"png"|"jpg"|"jpeg"|"webp"|"bmp")) {
        return Err("World presets may reference only indexed still images".into());
    }
    files.iter().find(|f| f.path==relative && f.size_bytes <= crate::media::LIMIT as u64)
        .ok_or_else(|| format!("Missing or oversized indexed world image: {relative}"))
}

fn read_manifest(
    root:&Path,
    r:&Record,
    files:&[FileDescriptor],
    relative:&str,
)->Result<Manifest,String>{
    if !(relative.starts_with("worlds/") || relative.starts_with("special-stages/"))
        || !relative.ends_with(".exoworld") {
        return Err("Choose an indexed ready-world preset".into());
    }
    let descriptor=files.iter().find(|f| f.path==relative && f.size_bytes<=MANIFEST_LIMIT)
        .ok_or("Missing or oversized indexed world preset")?;
    let optional=r.payload(root).join(".optional");
    let manifest:Manifest=serde_json::from_slice(&read_verified(&optional,descriptor)?)
        .map_err(|_|"Invalid .exoworld manifest")?;
    let limit=if manifest.grouped { MAX_GROUP_LAYERS } else { MAX_FLAT_LAYERS };
    if manifest.schema_version!=1 || !text_valid(&manifest.name,100)
        || !(1..=limit).contains(&manifest.layers.len()) {
        return Err(format!("A ready world requires schemaVersion 1, a name, and 1–{limit} still-image layers"));
    }
    let mut bytes=0u64;
    for layer in &manifest.layers {
        if !text_valid(&layer.name,80) || layer.position.iter().any(|v|!v.is_finite()||!(-8. ..=8.).contains(v))
            || layer.scale.iter().any(|v|!v.is_finite()||!(0.001 ..=4.).contains(v)) {
            return Err("Invalid ready-world layer name or normalized transform".into());
        }
        if let Some(scroll)=layer.scroll {scroll.validate()?;}
        bytes=bytes.saturating_add(image_descriptor(files,&layer.path)?.size_bytes);
    }
    if bytes>SOURCE_BYTES {return Err("Ready-world layers exceed 16 MiB source budget".into());}
    if let Some(thumb)=manifest.thumbnail.as_deref() {image_descriptor(files,thumb)?;}
    Ok(manifest)
}

/// Metadata for the resource shelf. This authenticates the small manifest and
/// verifies all references exist; actual image decoding happens only on Add.
pub(super) fn describe(root:&Path,r:&Record,files:&[FileDescriptor],relative:&str)->Result<Value,String>{
    let world=read_manifest(root,r,files,relative)?;
    let thumb=world.thumbnail.clone().unwrap_or_else(||world.layers[0].path.clone());
    Ok(json!({"canStageWorld":true,"worldName":world.name,"worldThumbnail":thumb,"worldLayerCount":world.layers.len(),"worldGrouped":world.grouped}))
}

struct PreparedLayer {
    name:String,
    width:u32,
    height:u32,
    uri:Arc<str>,
    position:[f32;2],
    scale:[f32;2],
    scroll:Option<crate::world_scroll::Settings>,
}
pub(crate) struct PreparedWorld {
    name:String,
    grouped:bool,
    layers:Vec<PreparedLayer>,
}

pub(super) fn prepare(root:&Path,r:&Record,files:&[FileDescriptor],relative:&str)->Result<PreparedWorld,String>{
    let world=read_manifest(root,r,files,relative)?;
    let optional=r.payload(root).join(".optional");
    let mut total_pixels=0u64;
    let mut layers=Vec::with_capacity(world.layers.len());
    for layer in world.layers {
        let d=image_descriptor(files,&layer.path)?;
        let bytes=read_verified(&optional,d)?;
        let format=image::guess_format(&bytes).map_err(|_|"Invalid ready-world image")?;
        if !matches!(format,image::ImageFormat::Png|image::ImageFormat::Jpeg|image::ImageFormat::WebP|image::ImageFormat::Bmp){
            return Err("Ready-world layers must contain still images".into());
        }
        let (w,h)=image::ImageReader::with_format(Cursor::new(&bytes),format).into_dimensions().map_err(io_error)?;
        crate::media::validate_dimensions(w,h)?;
        total_pixels=total_pixels.saturating_add(u64::from(w)*u64::from(h));
        if total_pixels>MAX_PIXELS {return Err("Ready-world layers exceed 16 megapixels total".into());}
        let asset=crate::media::Asset::read(&layer.name,bytes)?;
        layers.push(PreparedLayer {
            name:if world.grouped {layer.name.clone()} else {format!("{} · {}",world.name,layer.name)},width:asset.width,height:asset.height,
            uri:asset.uri,position:layer.position,scale:layer.scale,scroll:layer.scroll,
        });
    }
    Ok(PreparedWorld{name:world.name,grouped:world.grouped,layers})
}

fn verify_project(s:&mut EditorState)->Result<(),String>{
    s.sync_project()?;
    s.project.validate().map_err(|e|format!("Invalid ready-world project: {e:?}"))?;
    struct Count(u64);
    impl Write for Count {
        fn write(&mut self, buf:&[u8])->std::io::Result<usize>{
            self.0=self.0.checked_add(buf.len() as u64).ok_or_else(||std::io::Error::other("Project too large"))?;
            if self.0>PROJECT_BYTES {return Err(std::io::Error::other("Added world exceeds 64 MiB editable project limit"));}
            Ok(buf.len())
        }
        fn flush(&mut self)->std::io::Result<()> {Ok(())}
    }
    serde_json::to_writer_pretty(Count(0),&s.project).map_err(io_error)
}

fn assemble(s:&mut EditorState,world:PreparedWorld,start:Option<u64>,end:Option<u64>,group_override:Option<bool>)->Result<Value,String>{
    let grouped=group_override.unwrap_or(world.grouped);
    if !grouped && world.layers.len()>MAX_FLAT_LAYERS {
        return Err("This world contains more than 8 layers; insert it as an editable group".into());
    }
    let fps=f64::from(s.project.frame_rate.numerator)/f64::from(s.project.frame_rate.denominator.max(1));
    if !fps.is_finite()||fps<=0. {return Err("Invalid composition frame rate".into());}
    let duration=s.project.duration_frames.max((s.duration_sec as f64*fps).round().max(1.) as u64);
    let start=start.unwrap_or_else(||(s.playhead_sec.max(0.) as f64*fps).round() as u64);
    if start>duration {return Err("World start is outside the composition".into());}
    let end=end.unwrap_or_else(||if start<duration{duration}else{start.saturating_add((5.*fps).ceil().max(1.) as u64)});
    if end<=start||end>i32::MAX as u64 {return Err("Invalid world frame range".into());}
    let start_sec=(start as f64/fps) as f32;
    let end_sec=(end as f64/fps) as f32;
    if !start_sec.is_finite()||!end_sec.is_finite()||end_sec<=start_sec {return Err("Invalid world layer timing".into());}
    let mut existing=Vec::new();
    state::collect_layers(&s.layers,&mut existing);
    if existing.len()+world.layers.len()+(if grouped {1} else {0})>1000 {
        return Err("Too many composition layers to add this world".into());
    }

    let mut added=Vec::with_capacity(world.layers.len());
    let mut receipt=Vec::with_capacity(world.layers.len());
    for part in world.layers {
        let media=s.project.media.iter().find(|m|m.kind==MediaKind::Image&&m.uri==part.uri).cloned()
            .unwrap_or_else(||{
                let media=MediaRef{id:state::unique_id("media"),uri:part.uri.clone(),kind:MediaKind::Image,duration_ms:None,
                    width:Some(part.width),height:Some(part.height),checksum_sha256:None};
                s.project.media.push(media.clone());
                media
            });
        let mut layer=Layer::new(part.name.clone(),LayerKind::Media,"media",LayerKind::Media.timeline_color(),start_sec,end_sec);
        layer.start_sec=start_sec;
        layer.end_sec=end_sec;
        layer.position=part.position;
        layer.scale=part.scale;
        layer.aspect_lock=false;
        layer.source=Some(media.uri.clone());
        layer.media_display.fit=FillMediaFit::Stretch;
        layer.media_display.world_scroll=part.scroll;
        let id=layer.id.clone();
        s.project.tracks.push(Track {id:id.clone(),name:part.name.clone(),kind:TrackKind::Video,hidden:false,muted:false,
            clips:vec![Clip {id:state::unique_id("clip"),media_id:media.id,start_frame:start,duration_frames:end-start,
                source_in_ms:0,source_out_ms:None,playback_speed:Rational::ONE,reverse:false,effects:vec![],keyframes:Default::default()}]});
        receipt.push(json!({"layer_id":id,"name":part.name,"world_scroll":part.scroll}));
        added.push(layer);
    }
    // Layer list is top-to-bottom; the preset array is bottom to top.
    // Keep all child geometry in composition coordinates, exactly as native
    // normal groups expect. In particular, no raster flattening or duplicate
    // copies of props are introduced. The group viewport bounds cover the
    // union of the authored child rectangles (world children are unrotated).
    let group_id=if grouped {
        let mut lo=[f32::INFINITY;2];
        let mut hi=[f32::NEG_INFINITY;2];
        for child in &added {
            for axis in 0..2 {
                lo[axis]=lo[axis].min(child.position[axis]-child.scale[axis]*0.5);
                hi[axis]=hi[axis].max(child.position[axis]+child.scale[axis]*0.5);
            }
        }
        let mut group=Layer::new(world.name.clone(),LayerKind::Group,"Rectangle",
            eframe::egui::Color32::TRANSPARENT,start_sec,end_sec);
        group.id=state::unique_id("group");
        group.start_sec=start_sec;
        group.end_sec=end_sec;
        group.position=[(lo[0]+hi[0])*0.5,(lo[1]+hi[1])*0.5];
        group.scale=[(hi[0]-lo[0]).max(0.001),(hi[1]-lo[1]).max(0.001)];
        group.aspect_lock=false;
        group.children=added.into_iter().rev().collect();
        let id=group.id.clone();
        s.layers.push(group);
        Some(id)
    } else {
        s.layers.extend(added.into_iter().rev());
        None
    };
    s.duration_sec=s.duration_sec.max(end_sec);
    s.project.duration_frames=s.project.duration_frames.max(end);
    verify_project(s)?;
    Ok(json!({"world_name":world.name,"layers":receipt,"layer_count":receipt.len(),"start_frame":start,
        "end_frame":end,"placement":"background","project_id":s.project.id,"grouped":grouped,"group_id":group_id}))
}

pub(crate) fn insert_ui(s:&mut EditorState,world:PreparedWorld)->Result<String,String>{
    if s.studio.is_some(){return Err("Add a ready 2D world on the main timeline".into());}
    s.sync_project()?;
    workspace::embedded_only(&s.project)?;
    let mut temp=workspace::editor(s.project.clone())?;
    let start=Some((s.frame(s.playhead_sec).max(0)) as u64);
    let result=assemble(&mut temp,world,start,None,None)?;
    let selected=result["group_id"].as_str().or_else(||result["layers"].as_array().and_then(|a|a.last()).and_then(|a|a["layer_id"].as_str()))
        .ok_or("Missing ready-world layer")?.to_owned();
    s.record_history();
    s.project=temp.project;
    s.layers=temp.layers;
    s.duration_sec=temp.duration_sec;
    s.set_group_path(vec![]);
    s.select_layer(Some(selected.clone()));
    s.playing=false;
    s.dirty=true;
    s.status=Some(format!("Added {}{} behind existing artwork",result["world_name"].as_str().unwrap_or("world"),
        if result["grouped"]==true { " as an editable group" } else { "" }));
    Ok(selected)
}

pub(super) fn insert_mcp(args:&Value,world:PreparedWorld)->Result<Value,String>{
    let (project,revision)=snapshot(||checked_active_project(args))?;
    if args["revision"].as_str().is_some_and(|r|r!=revision){
        return Err("Active project changed; refresh its ID and revision".into());
    }
    workspace::embedded_only(&project)?;
    let mut s=workspace::editor(project)?;
    let mut result=assemble(&mut s,world,args["start_frame"].as_u64(),args["end_frame"].as_u64(),args["grouped"].as_bool())?;
    let committed=args["validate_only"]!=true;
    result["committed"]=json!(committed);
    result["revision"]=json!(revision);
    if committed {
        let _guard=session_lock()?;
        if live::document()!=revision {return Err("Active project changed during world assembly; no layers were saved".into());}
        workspace::save(s)?;
        result["revision"]=json!(live::document());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn world_paths_only_allow_exact_indexed_still_images() {
        let files=vec![FileDescriptor{path:"worlds/qa/layers/sky.png".into(),size_bytes:64,sha256:"a".repeat(64)}];
        assert!(image_descriptor(&files,"worlds/qa/layers/sky.png").is_ok());
        for path in ["../sky.png","/tmp/sky.png","https://example.com/sky.png",
            "worlds/qa/layers/Sky.png","worlds/qa/layers/missing.png","worlds/qa/layers/tool.py"] {
            assert!(image_descriptor(&files,path).is_err(),"{path}");
        }
    }
}
