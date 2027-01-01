//! Pixel-based, bounded sprite candidate discovery. A candidate is a suggested
//! crop, never a layer. Keep intentional grid anchors and allow human edits
//! when disconnected details/labels or complex backgrounds confuse grouping.
use image::RgbaImage;

pub(crate) const MAX_CANDIDATES: usize = 2048;
const MAX_COMPONENTS: usize = 8192;
const MAX_SCAN_PIXELS: usize = 8 * 1024 * 1024;

pub(crate) type Crop = [u32; 4];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Options {
    pub grid: Option<[u32; 2]>, // columns, rows
    pub color_key: Option<[u8; 3]>,
    pub tolerance: u8,
    pub join_gap: u32,
    pub min_pixels: u32,
    pub min_side: u32,
}
impl Default for Options {
    fn default() -> Self {
        Self {grid:None,color_key:None,tolerance:12,join_gap:2,min_pixels:4,min_side:1}
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Detection {
    pub candidates: Vec<Crop>,
    pub color_key: Option<[u8; 3]>,
    pub inferred_key: bool,
    pub tolerance: u8,
}

pub(crate) fn grid_crop(x:u32,y:u32,cols:u32,rows:u32,dim:[u32;2])->Crop {
    let left=x*dim[0]/cols;
    let top=y*dim[1]/rows;
    [left,top,(x+1)*dim[0]/cols-left,(y+1)*dim[1]/rows-top]
}

/// Recognize a regular alpha atlas only when all cell-boundary pixels are
/// transparent and most resulting cells contain a sprite. This intentionally
/// declines ambiguous/opaque sheets rather than cutting existing artwork.
pub(crate) fn suggest_grid(im:&RgbaImage)->Option<[u32;2]> {
    let (w,h)=im.dimensions();
    let pixels=(w as usize).checked_mul(h as usize)?;
    if pixels==0||pixels>MAX_SCAN_PIXELS{return None;}
    if im.pixels().filter(|p|p[3]<128).take(pixels/20+1).count()<=pixels/20{return None;}
    for cell in 16..=128u32{
        if w%cell!=0||h%cell!=0{continue;}
        let(cols,rows)=(w/cell,h/cell);
        if !(2..=128).contains(&cols)||!(2..=128).contains(&rows){continue;}
        let clear_x=(cell..w).step_by(cell as usize).all(|x|
            (0..h).all(|y|im.get_pixel(x,y)[3]<128&&im.get_pixel(x-1,y)[3]<128));
        if !clear_x {continue;}
        let clear_y=(cell..h).step_by(cell as usize).all(|y|
            (0..w).all(|x|im.get_pixel(x,y)[3]<128&&im.get_pixel(x,y-1)[3]<128));
        if !clear_y {continue;}
        let mut filled=0u32;
        for y in 0..rows{
            for x in 0..cols{
                let mut opaque=0;
                'cell:for yy in y*cell..(y+1)*cell{
                    for xx in x*cell..(x+1)*cell{
                        if im.get_pixel(xx,yy)[3]>=128{
                            opaque+=1;
                            if opaque>=4{filled+=1;break 'cell;}
                        }
                    }
                }
            }
        }
        if filled>=4 && filled * 100 >= cols * rows * 45{return Some([cols,rows]);}
    }
    None
}

pub(crate) fn contains(c:Crop,p:[u32;2])->bool{
    p[0]>=c[0] && p[1]>=c[1] && p[0]<c[0]+c[2] && p[1]<c[1]+c[3]
}
pub(crate) fn union(a:Crop,b:Crop)->Crop{
    let x=a[0].min(b[0]);
    let y=a[1].min(b[1]);
    [x,y,(a[0]+a[2]).max(b[0]+b[2])-x,(a[1]+a[3]).max(b[1]+b[3])-y]
}
pub(crate) fn split(c:Crop,axis:usize,first:u32)->Option<(Crop,Crop)>{
    if axis>1 || first==0 || first>=c[axis+2] {return None;}
    let(mut a,mut b)=(c,c);
    a[axis+2]=first;
    b[axis]+=first;
    b[axis+2]-=first;
    Some((a,b))
}
fn near(a:Crop,b:Crop,gap:u32)->bool{
    a[0] <= b[0]+b[2]+gap && b[0] <= a[0]+a[2]+gap
        && a[1] <= b[1]+b[3]+gap && b[1] <= a[1]+a[3]+gap
}

// Only infer a chroma key when the perimeter has a clearly dominant color
// (quantized hue-independent RGB). Transparent sheets use alpha instead.
fn infer_key(im:&RgbaImage,tolerance:u8)->Option<[u8;3]>{
    let (w,h)=im.dimensions();
    if w==0||h==0{return None;}
    let colors = (0..w).map(|x| im.get_pixel(x,0))
        .chain((0..w).map(|x|im.get_pixel(x,h-1)))
        .chain((0..h).map(|y|im.get_pixel(0,y)))
        .chain((0..h).map(|y|im.get_pixel(w-1,y)));
    // Exact representative pixel for each 4-bit RGB bucket.
    let mut counts=vec![(0u32,[0u8;3]);4096];
    let mut total=0u32;
    for p in colors.clone(){
        if p[3]<128{continue;}
        let rgb=[p[0],p[1],p[2]];
        let key=(usize::from(rgb[0]>>4)<<8)|(usize::from(rgb[1]>>4)<<4)|usize::from(rgb[2]>>4);
        counts[key].0+=1;
        counts[key].1=rgb;
        total+=1;
    }
    let &(max_bucket,key)=counts.iter().max_by_key(|v|v.0)?;
    if total==0||max_bucket==0{return None;}
    let support=colors.filter(|p|p[3]>=128&&(0..3).all(|c|p[c].abs_diff(key[c])<=tolerance)).count();
    (support*100>=total as usize*45).then_some(key)
}

#[derive(Clone,Copy)]
struct Part{rect:Crop,pixels:u32}
fn root(parents:&mut[usize],mut i:usize)->usize{
    while parents[i]!=i{let next=parents[i];parents[i]=parents[next];i=next;}
    i
}
fn group(mut parts:Vec<Part>,gap:u32,min_pixels:u32,min_side:u32)->Vec<Crop>{
    // Sort and sweep along X, compare only overlapping columns. The
    // MAX_COMPONENTS cap bounds the worst-case number of comparisons.
    parts.sort_unstable_by_key(|p|p.rect[0]);
    let mut parents:Vec<usize>=(0..parts.len()).collect();
    for i in 0..parts.len(){
        let a=parts[i].rect;
        for j in i+1..parts.len(){
            let b=parts[j].rect;
            if b[0]>a[0]+a[2]+gap{break;}
            if near(a,b,gap){
                let x=root(&mut parents,i);
                let y=root(&mut parents,j);
                if x!=y{parents[y]=x;}
            }
        }
    }
    let mut combined:Vec<Option<Part>>=vec![None;parts.len()];
    for (i,p) in parts.into_iter().enumerate(){
        let r=root(&mut parents,i);
        if let Some(c)=combined[r].as_mut(){c.rect=union(c.rect,p.rect);c.pixels+=p.pixels;}
        else{combined[r]=Some(p);}
    }
    let mut result:Vec<_>=combined.into_iter().flatten().filter(|p|p.pixels>=min_pixels&&p.rect[2]>=min_side&&p.rect[3]>=min_side).map(|p|p.rect).collect();
    result.sort_unstable_by_key(|p|(p[1],p[0],p[2],p[3]));
    result
}

pub(crate) fn detect(im:&RgbaImage,opt:Options)->Result<Detection,String>{
    let (w,h)=im.dimensions();
    let len=(w as usize).checked_mul(h as usize).ok_or("Sprite sheet too large")?;
    if w==0||h==0||len>MAX_SCAN_PIXELS{return Err("Auto detection supports up to 8 megapixels. Use grid/manual selection or a smaller sheet.".into());}
    if opt.join_gap>16||!(1..=10000).contains(&opt.min_pixels)||!(1..=128).contains(&opt.min_side){return Err("Invalid detection gap or minimum pixel count".into());}
    let alpha=im.pixels().filter(|p|p[3]<128).count();
    let inferred_key=opt.color_key.is_none() && alpha*100 < len;
    let color_key=if inferred_key{
        Some(infer_key(im,opt.tolerance).ok_or("No reliable background color. Pick a background color manually or use grid/manual selection.")?)
    }else{opt.color_key};
    let mut tolerance=opt.tolerance;
    if inferred_key {
        // A solid sheet may use alternating shades of its background.
        // Increase the inferred threshold only until the dominant key
        // actually separates foreground. Report that choice to the user.
        let key=color_key.unwrap();
        for next in [16u8,24,32,48,64] {
            let mut remaining=0usize;
            let mut sampled=0usize;
            for p in im.pixels().step_by(7) {
                sampled+=1;
                if p[3]>=128&&(0..3).any(|c|p[c].abs_diff(key[c])>tolerance){remaining+=1;}
            }
            if remaining*100<=sampled*50{break;}
            tolerance=tolerance.max(next);
        }
    }
    let foreground=|p:&image::Rgba<u8>| p[3]>=128 && !color_key.is_some_and(|key|
        (0..3).all(|c|p[c].abs_diff(key[c])<=tolerance));
    let mut candidates=Vec::new();
    if let Some([cols,rows])=opt.grid{
        if cols==0||rows==0||cols>128||rows>128||cols>w||rows>h||cols*rows>16384{
            return Err("Grid must be 1–128 rows/columns and fit the image".into());
        }
        // Preserve the full cell, not the opaque pixel bounds: the sheet's
        // shared anchor remains exactly stable across an animation.
        for y in 0..rows{for x in 0..cols{
            let crop=grid_crop(x,y,cols,rows,[w,h]);
            let mut pixels=0;
            'cell:for yy in crop[1]..crop[1]+crop[3]{for xx in crop[0]..crop[0]+crop[2]{
                if foreground(im.get_pixel(xx,yy)){
                    pixels+=1;
                    if pixels>=opt.min_pixels{candidates.push(crop);break 'cell;}
                }
            }}
            if candidates.len()>MAX_CANDIDATES{return Err("Too many sprite candidates. Increase minimum pixels or select a smaller grid.".into());}
        }}
    }else{
        // One byte per source pixel. Stack holds only the frontier of a
        // connected component; pixels are marked when pushed, never twice.
        let mut mask:Vec<u8>=im.pixels().map(|p|u8::from(foreground(p))).collect();
        let mut stack=Vec::<u32>::new();
        let mut parts=Vec::new();
        let stride=w as usize;
        for start in 0..mask.len(){
            if mask[start]==0{continue;}
            mask[start]=0;
            stack.push(start as u32);
            let x=start as u32%w;
            let y=start as u32/w;
            let(mut l,mut t,mut r,mut b,mut n)=(x,y,x,y,0);
            while let Some(pos)=stack.pop(){
                let x=pos%w;let y=pos/w;
                l=l.min(x);r=r.max(x);t=t.min(y);b=b.max(y);n+=1;
                // Eight-connectivity preserves diagonal sprite pixels.
                for yy in y.saturating_sub(1)..=(y+1).min(h-1){
                    for xx in x.saturating_sub(1)..=(x+1).min(w-1){
                        let next=yy as usize*stride+xx as usize;
                        if mask[next]!=0{mask[next]=0;stack.push(next as u32);}
                    }
                }
            }
            parts.push(Part{rect:[l,t,r-l+1,b-t+1],pixels:n});
            if parts.len()>MAX_COMPONENTS{return Err("Sheet is too noisy for reliable detection. Adjust key tolerance or use grid/manual selection.".into());}
        }
        drop(mask);
        candidates=group(parts,opt.join_gap,opt.min_pixels,opt.min_side);
        if candidates.len()>MAX_CANDIDATES{return Err("Too many sprite candidates. Increase minimum pixels or join gap.".into());}
    }
    Ok(Detection{candidates,color_key,inferred_key,tolerance})
}

#[cfg(test)]
mod tests{
    use super::*;
    use image::Rgba;

    #[test]
    fn alpha_components_tight_bounds_and_disconnected_parts(){
        let mut im=RgbaImage::new(45,20);
        let color=Rgba([20,90,200,255]);
        for y in 4..9{for x in 3..8{im.put_pixel(x,y,color);}}
        for y in 4..9{for x in 10..12{im.put_pixel(x,y,color);}}
        for y in 2..10{for x in 28..35{im.put_pixel(x,y,color);}}
        im.put_pixel(43,19,color); // ignore lone noise
        let d=detect(&im,Options::default()).unwrap();
        assert_eq!(d.candidates,vec![[28,2,7,8],[3,4,9,5]]);
        assert_eq!(d.color_key,None);
        let split=detect(&im,Options{join_gap:0,..Options::default()}).unwrap();
        assert_eq!(split.candidates.len(),3);
    }
    #[test]
    fn solid_background_inferred_and_grid_anchor_preserved(){
        let bg=Rgba([31,91,29,255]);
        let mut im=RgbaImage::from_pixel(32,16,bg);
        for y in 3..6{for x in 5..7{im.put_pixel(x,y,Rgba([240,20,20,255]));}}
        for y in 8..12{for x in 19..24{im.put_pixel(x,y,Rgba([30,20,240,255]));}}
        let d=detect(&im,Options{grid:Some([2,2]),..Options::default()}).unwrap();
        assert!(d.inferred_key);assert_eq!(d.color_key,Some([31,91,29]));
        assert_eq!(d.candidates,vec![[0,0,16,8],[16,8,16,8]]);
        let d=detect(&im,Options::default()).unwrap();
        assert_eq!(d.candidates,vec![[5,3,2,3],[19,8,5,4]]);
    }
    #[test]
    fn finds_four_hundred_deliberately_separated_sprites_without_layers(){
        let mut im=RgbaImage::new(200,200);
        for y in 0..20{for x in 0..20{
            for yy in 0..4{for xx in 0..4{im.put_pixel(x*10+xx,y*10+yy,Rgba([20,100,200,255]));}}
        }}
        let d=detect(&im,Options::default()).unwrap();
        assert_eq!(d.candidates.len(),400);
        assert_eq!(d.candidates[399],[190,190,4,4]);
        assert_eq!(split([2,4,10,12],0,4),Some(([2,4,4,12],[6,4,6,12])));
        assert_eq!(union([2,4,4,12],[6,4,6,12]),[2,4,10,12]);
    }
    #[test]
    fn suggests_only_verified_transparent_grid_gutters(){
        let mut im=RgbaImage::new(64,64);
        for y in 0..2{for x in 0..2{
            for yy in 6..26{for xx in 6..26{im.put_pixel(x*32+xx,y*32+yy,Rgba([200,20,80,255]));}}
        }}
        assert_eq!(suggest_grid(&im),Some([2,2]));
        im.put_pixel(31,15,Rgba([200,20,80,255]));
        assert_eq!(suggest_grid(&im),None);
        assert!(suggest_grid(&RgbaImage::from_pixel(64,64,Rgba([1,2,3,255]))).is_none());
    }

    /// Opt-in local owner-art fixture. The CI runner needs no copyrighted
    /// assets; the same compiled native test can be run on the real pack.
    #[test]
    fn workspace_sonic_pack_auto_grid_fixture(){
        let Some(path)=std::env::var_os("EXOMOTION_SONIC_PACK_FIXTURE")else{return;};
        let base=std::path::PathBuf::from(path);
        let root=if base.join("characters/sonic/sprite-sheet.webp").is_file(){base}else{base.join("Sonic-Packs")};
        let mut total=0;
        for (name,grid,count,cell) in [
            ("sonic",[12,19],175,64),("tails",[12,20],157,64),
            ("knuckles",[12,20],171,72),("tails-tail",[12,4],44,72),
        ]{
            let folder=root.join("characters").join(name);
            let bytes=std::fs::read(folder.join("sprite-sheet.webp")).unwrap();
            let original=image::load_from_memory(&bytes).unwrap().into_rgba8();
            assert_eq!(suggest_grid(&original),Some(grid),"{name}");
            let result=detect(&original,Options{grid:Some(grid),..Options::default()}).unwrap();
            let index:serde_json::Value=serde_json::from_slice(&std::fs::read(folder.join("sprite-index.json")).unwrap()).unwrap();
            let expected:Vec<Crop>=index["frames"].as_array().unwrap().iter()
                .filter_map(|f|f.get("cellRect")).map(|r|serde_json::from_value(r.clone()).unwrap()).collect();
            assert_eq!(result.candidates.len(),count);
            assert_eq!(result.candidates,expected,"full origin-aligned rectangles for {name}");
            total+=count;
            if name=="sonic"{
                use crate::state::EditorState;
                let ctx=eframe::egui::Context::default();
                let project=exomotion_shared::project::Project::new("sprite-fixture","Sprite pose fixture",128,128,
                    exomotion_shared::project::FrameRate{numerator:30,denominator:1});
                let mut state=EditorState::new(project,None);
                let asset=crate::media::Asset::read("Sonic source atlas",bytes).unwrap();
                let source=asset.insert(&ctx,&mut state).unwrap();
                let saved_source=state.selected().unwrap().source.clone();
                let crop=grid_crop(33%12,33/12,grid[0],grid[1],[original.width(),original.height()]);
                assert!(result.candidates.contains(&crop));
                let pose=crate::sprite_animation::encode_pose(&original,crop,1,None,0).unwrap();
                let decoded=image::load_from_memory(&pose.bytes).unwrap().into_rgba8();
                assert_eq!(decoded.dimensions(),(cell,cell));
                for y in 0..cell{for x in 0..cell{
                    let a=original.get_pixel(crop[0]+x,crop[1]+y);
                    let b=decoded.get_pixel(x,y);
                    assert_eq!(a[3],b[3]);
                    if a[3]!=0{assert_eq!(a,b);}
                }}
                let layer=crate::sprite_animation::insert(&ctx,&mut state,&source,"Fast run still",pose,true).unwrap();
                assert_ne!(layer,source);
                assert_eq!(state.active_layers().len(),2);
                let preserved=state.active_layers().iter().find(|l|l.id==source).unwrap();
                assert!(!preserved.visible);
                assert_eq!(preserved.source,saved_source);
                assert!(state.selected().unwrap().source.as_ref().unwrap().starts_with("data:image/webp"));
            }
        }
        assert_eq!(total,547);
        if let Some(path)=std::env::var_os("EXOMOTION_SPRITE_SHEET_FIXTURE"){
            let opaque=image::open(path).unwrap().into_rgba8();
            let report=detect(&opaque,Options{tolerance:32,min_pixels:32,min_side:8,..Options::default()}).unwrap();
            assert!(!report.candidates.is_empty());
            eprintln!("Opaque reference: {} approximate candidates; review manually",report.candidates.len());
        }
        eprintln!("Verified all {total} nonempty atlas cells and exact still-pose pixel transfer.");
    }
}
