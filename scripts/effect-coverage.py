"""Combine the private, local XML/page inventory with the actual dispatch registry.
Only technical metadata leaves target/. Never copy reference shader bodies or artwork.
"""
from pathlib import Path
import json, re, collections, hashlib

root = Path(__file__).resolve().parents[1]
audit = root/"target/effect-audit"
assets = root/"shared/assets/effects"
read = lambda path: json.loads(path.read_text())
refs = read(audit/"references.json")
before = read(audit/"legacy.json")
reference_hashes = read(audit/"reference.json")
def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()
for name, expected in before.items():
    assert digest(audit/"legacy"/name) == expected, name
for name, expected in reference_hashes.items():
    assert digest(audit/"reference"/name) == expected, name
art = read(root/"shared/effect-art.json")
keys = read(assets/"index.json")
pages = refs["pages"]
comparison = audit / "page-comparison.json"
articles = read(comparison) if comparison.exists() else {}
if articles:
    assert set(articles) == set(pages)
    for key, row in articles.items():
        assert row["page_sha256"] == pages[key]["pageHash"], key
        assert row["tables_match"] and row["xml_id"] and not row["missing_sections"], key
# Inspect the actual embedded registry, including MCP admission and presets.
# A stale binary must never certify a new source tree.
import mmap, os, subprocess, tempfile
binary=Path(os.environ.get("EXO_COVERAGE_BINARY",root/"target/release/exomotion"))
binary_hash=digest(binary)
with tempfile.TemporaryDirectory(prefix="exo-fx-index-") as tmp:
    env=dict(os.environ,EXOMOTION_PROJECT_PATH=tmp+"/active.json",EXOMOTION_PROJECTS_DIR=tmp+"/projects")
    with subprocess.Popen([str(binary),"mcp-stdio"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,env=env) as proc:
        def call(name,**args):
            request=dict(jsonrpc="2.0",id=1,method="tools/call",params=dict(name=name,arguments=args))
            proc.stdin.write((json.dumps(request)+"\n").encode())
            proc.stdin.flush()
            result=json.loads(proc.stdout.readline())["result"]
            assert not result.get("isError"),result["content"][0]["text"][:130]
            return result["structuredContent"]
        try:
            call("project_create",title="Effect inventory",width=320,height=180,fps=24)
            rows=call("effect_list",limit=500)["effects"]
            assert {row["key"] for row in rows}==set(keys)
            registry={}
            for row in rows:
                info=call("effect_get",effect_type=row["runtime"]["id"])
                key=row["key"]
                assert info["key"]==key and info["params"]==read(assets/(key+".json"))["params"],key
                assert row["runtime"]["stage"]==info["runtime"]["stage"]
                registry[key]=info
        finally:
            proc.stdin.close()
            proc.wait(timeout=15)
ops={k:d["runtime"]["stage"] for k,d in registry.items() if d["preview_supported"]}
assert all(ops.values())
assert set(ops)<=set(keys) and set(keys)=={k for k in art if "@" not in k}
assert len(pages)==196 and set(pages)<=set(keys)
extras=refs["extra"]
assert len(extras)==119
bindings=collections.defaultdict(list)
for key, pg in pages.items():
    bindings[pg["art"]].append(key)

specific={}
def checks(names, test):
    for key in names.split():
        specific.setdefault(key,[]).append(test)
for k in "pagecurl cube box hollowbox cylinder ellipsoid torus ring octahedron hexprism starprism starpolyhedron heart cross rasterextrude spherize tunnel triprism".split(): checks(k,"solid_{}".format(k))
for k in "glow outline innerglow edgeglow contourlines contourgradient electricedges glowscan smoothbevel roughenedges halftone halftonelines cmykhalftone ascii pixeltiles lightsweep".split(): checks(k,"ink_{}".format(k))
for k in "ominodiffusion contourstrips ribbon lensflare scanlines star dots radialrays lightning energybeam iridescence starfield simplestarfield filmgrain grunge turbulence clouds static volumetricclouds".split(): checks(k,"{}_semantics".format(k))
for k in "fractalwarp bend curl glass ominoglass displacementmap polardisplacement".split(): checks(k,"optics_{}".format(k))
for k in "movealongpath repeatalongpath morphpath growparts shakeparts stroketaper echo scatterfield".split(): checks(k,"path_"+k)
for k in "textshake texttransform".split(): checks(k,"glyph_"+k)
for k in "facetrack stabilizer fontweight textpath textblips beatrotate beatshake beatzoom datamosh videofeedback glitch noisedisplace ripple brokenglass beatglitch vhs tile puppet huesaturation hsl coloradjust duotone levels sepia tint retrodither warmglow deepglow dropshadow beatflash beatglow beatrgbsplit beatpulse blur smear denoise beatblur crop difference differencematte shutterblur liquidglass".split(): checks(k,"local_"+k)
for k in "scatter3d fracture3d".split(): checks(k,"solid_"+k)
checks("repeatalongpath movealongpath","path_distance_and_tangents")
checks("stroketaper","taper_endpoint_and_pressure")
checks("texttransform","texttransform_range_and_curves")
checks("textspacing","line_spacing_scales_font_metrics")
checks("facetrack stabilizer","tracking_mp4_preview_archive_and_disable")
checks("longshadow radialshadow rays","projected_shadow_and_light_transport")
checks("bumpmap2","surface_diffuse_and_background_height")
checks("gradientoverlay fourcolor spectralmap","gradient_stops_spatial_anchors_and_spectrum")
checks("colorbalance splittone colorize colorwheels","hue_wheels_gamma_and_tonal_bands")
checks("palettemap channelremaphsv","palette_choices_and_hsv_components")
checks("darkglow lightglow softglow cartoon","bloom_polarity_outer_light_and_cartoon_contour")
checks("magnifybackground fillbehind","magnifier_samples_and_fill_background_extent")
checks("advancedchromakey lumastamp","matte_keys_protection_and_luma_transfer")
checks("vignette solidmatte mattechoker","matte_coverage_punch_and_erosion")
checks("spillclean fringeclean","matte_spill_uses_interior_and_fringe_uses_background")
checks("grid stripes noise blocknoise","pattern_pitch_punchout_and_noise_freeze")
checks("fractalridges","fractal_ridges_are_seeded_animated_and_alpha_safe")
checks("channelmixer rgbsplit spotcolor replacecolor","selective_color_channels_and_luminance")
checks("pixelate mirror tileshift tilerotate wavewarp circularripple stretch innerbulge","displaced_landmarks_and_tile_anchors")
checks("reorient360","sphere_yaw_wrap_and_poles")
checks("reorient360","sphere_excludes_guard_pixels_at_half_pixel_bounds")
checks("reorient360","sphere_yaw_stays_in_source_space_on_rotated_media")
checks("viewer360","spherical_viewer_camera_landmarks")
checks("vrcombined","spherical_combined_flatten_and_frame_ratio")
checks("viewer360 reorient360 vrcombined","sphere_orientation_tracks_normalize_and_reopen")
checks("polar","polar_coordinates_map_angle_radius_and_compatibility")
checks("hexagontilerotate","hex_rotate_fixed_centers_and_local_quarter_turns")
checks("hexagontileshift","hex_shift_seeded_translation_per_cell")
checks("hexagontiling","hex_tiling_six_neighbors_seam_and_crop")
checks("hexgrid","hex_array_color_classes_and_partial_coverage")
checks("textspacing","spacing_changes_glyph_ink_bounds")
checks("oscillate swing pulsesize flicker pulseopacity","sampled_oscillators_and_random_hold")
checks("radialwipe checker dissolve blockdissolve","quadrant_checker_and_seeded_mask_thresholds")
checks("flip squeeze kaleidoscope bulge twirl","symmetry_and_projected_corners")
checks("temperature brightnesscontrast highlightshadow hueshift invert channelremap","color_curves_and_alpha_inversion")
checks("spinblur spinstreaks radialblur zoomstreaks lensblur vortexblur streakstrips","shutter_direction_maxima_focus_and_strip_centers")
checks("edgedetect emboss bumpmap gradientdisplace mosaic sharpen unsharpmask","edge_polarity_sharpness_threshold_and_mosaic_means")
checks("maskblur backdrop","mask_channel_and_copy_background_sample_lower_layer_only")
checks("motionblur","motion_shutter_respects_layer_start_fps_and_enabled_tracks")
checks("warpblur chromaticzoomblur chromaticvortexblur","chromatic_shutters_separate_channels_and_warp_obeys_axis")
checks("timequant","stepped_clock_holds_local_pose_through_reopen")
checks("autoshake randomjitter randomdisplace","seeded_motion_has_independent_axes_hold_and_continuity")
checks("smoothedges","spatial_smooth_edges_coverage_preserves_ink")
checks("rastertransform","spatial_transform_inverse_mask_and_fill")
checks("tiles","spatial_tile_wrap_alternation_and_stagger")
checks("voronoicells","spatial_voronoi_nearest_site_and_bisectors")
checks("offset stretchaxis","local_wrapping_seams_masks_and_axis_projection")
checks("boxblur","rectangular_average_and_layer_time")
checks("boxblur exposure","gpu_matches_premultiplied_cpu_reference")
checks("boxblur fade","box_blur_softens_edges_and_fade_changes_frame_alpha")
checks("boxblur","remote_cut_skill_renders_native_fx_and_adjacent_shots")
checks("exposure","exposure_decoded_mp4_pixels")
checks("exposure","exposure_png_pixels")
checks("exposure","remote_exposure_is_typed_persistent_and_visible")
checks("chromakey exposure invert","order_and_mattes")
checks("invert","animated_color_fill_round_trips_to_png_and_svg_without_changing_source")
checks("scaleassist","png_frame_preserves_transparency_and_animated_scale")
checks("parenthelper scaleassist","scale_assist_and_parenting_helper_respect_attachment_and_independent_locks")
checks("spin blink drawingprogress strokecolor countupdown timecode textprogress textrandomizer","timed_geometry_text_and_stroke_cases")
checks("repeat","repeat_offsets_and_cumulative_opacity")
checks("linearrepeat radialrepeat gridrepeat scatterrepeat","spatial_repeat_landmarks_and_seeded_radius")
checks("channelremap threshold solid rgbgamma saturationvibrance gradientmap lumakey wipe posterize","channels_threshold_gradient_and_rgb_gamma")
checks("directionalblur gaussianblur innerblur feather linearstreaks","directional_kernel_gaussian_mass_and_inner_alpha")
checks("pyramid","fx_projection_lighting_and_disabled_state_round_trip_to_png")
checks("particles turbulentdisplace","particle_and_displacement_frames_are_reproducible")
checks("videofeedback","local_videofeedback_transform_trails")
checks("pyramid","pyramid_texture_normals_and_edge_samples")
checks("pyramid","solid_pyramid")
checks("pyramid","pyramid_mapping_modes_with_materialized_defaults")
checks("scatterfield","scatterfield_palette_stops_and_seeded_depth")
checks("hsl","hsl_range_shows_one_band_and_preserves_the_others")
checks("particles","particle_more_expands_and_collapses_extra_fields")
checks("flip","solid_flip")
checks("pyramid flip","projection_texture_modes_and_corner_anchor")
checks("flip","flip_light_preserves_alpha_and_tints_diffuse_and_specular")
checks("turbulentdisplace","turbulent_raster_warps_premultiplied_layer_pixels")
checks("turbulentdisplace","turbulence_distinguishes_all_six_axes_and_constrains_sampling")
checks("turbulentdisplace","turbulent_outline_and_raster_respect_stack_order")
checks("turbulentdisplace","turbulent_screen_space_and_strength_are_seekable")
checks("particles","ballistic_motion_color_and_perspective")
checks("particles","burst_repeat_and_beat_division")
checks("particles","prewarm_and_seek_preserve_birth_ids")
checks("scatterfield","path_scatterfield_blending")
checks("repeat repeatalongpath","path_repeat_count_limits")
checks("parenthelper","parenting_helper_rolls_by_signed_parent_and_child_travel")
checks("parenthelper","parenting_helper_roll_preserves_pivot_through_seek_and_rebind")
checks("repeat","delayed_repeat_decodes_source_frames_independently")
checks("repeat","delayed_repeat_times_are_local_and_bounded")
checks("textpath","circle_partial_mix_crosses_tangent_seam_without_flipping")
checks("textshake texttransform","word_transform_survives_soft_wrap_and_resets_on_newline")
checks("cylinder","cylinder_odd_facets_keep_the_front_rim_closed")
testlog="\n".join((audit/p).read_text() for p in ["final.log","gpu.log"] if (audit/p).exists())
# Lifecycle checks are evidence of persistence only. They cannot promote a
# row to visually verified. Ignore previous binaries' reports after rebuilds.
mcp_path=audit/"mcp-roundtrip.json"
if (audit/"mcp-video.json").exists() and read(audit/"mcp-video.json")["binary_sha256"] == binary_hash:
    mcp_path=audit/"mcp-video.json"
mcp={}
if mcp_path.exists():
    run=read(mcp_path)
    if run.get("binary_sha256")==binary_hash:
        mcp=run["results"]
if mcp:
    assert set(mcp)<=set(ops)
for path in sorted(audit.glob("mcp-chunk-*.json")):
    run=read(path)
    if run.get("binary_sha256")==binary_hash:
        assert set(run["results"])<=set(ops)
        for key,probe in run["results"].items():
            if key not in mcp or ("mp4_rgb_mae" not in mcp[key] and "mp4_rgb_mae" in probe):
                mcp[key]=probe
# Treat automatic and explicitly requested chroma profiles as separate tests.
# Only a complete run on this exact build can become the primary comparison.
automatic_path=audit/"mcp-automatic.json"
automatic=read(automatic_path) if automatic_path.is_file() else {}
auto_rows=automatic.get("results",{}) if automatic.get("binary_sha256")==binary_hash else {}
compatible=mcp
if auto_rows:
    assert set(auto_rows)==set(ops)
    for name, result in auto_rows.items():
        profile=result["chroma"]
        assert profile in ("444","420") and len(result["mp4_rgb_mae"])==3
        assert len(result["mp4_after_"+profile+"_mae"])==3
    mcp=auto_rows
control_path=audit/"mcp-controls.json"
controls_report=read(control_path) if control_path.exists() else {}
probe_rows=controls_report.get("results",{}) if controls_report.get("binary_sha256")==binary_hash else {}
tested_controls=sum(len(row) for row in probe_rows.values())
failed_controls=sum(not result.startswith(("accepted keys","accepted static value")) for row in probe_rows.values() for result in row.values())
pixels_path=audit/"mcp-pixels.json"
pixel_data=read(pixels_path) if pixels_path.exists() else {}
pixels=pixel_data.get("results",{}) if pixel_data.get("binary_sha256")==binary_hash else {}
# Partial reruns may add a conditional fixture for an unchanged control.
# Preserve the original sample and reject stale or mismatched data.
for path in sorted(audit.glob("mcp-pixels-*.json")):
    retry=read(path)
    if retry.get("binary_sha256")!=binary_hash:
        continue
    for key,row in retry["results"].items():
        for name,probe in row.items():
            original=pixels.get(key,{}).get(name)
            if original and not original["changed"] and "conditional" in probe:
                assert not probe["changed"] and original["sample"]==probe["sample"]
                first=original.get("conditional")
                if first and first!=probe["conditional"]:
                    if first["changed"]:
                        original["additional"]=probe["conditional"]
                        continue
                    original["additional"]=first
                original["conditional"]=probe["conditional"]
panorama_path=audit/"mcp-panorama.json"
panorama_data=read(panorama_path) if panorama_path.exists() else {}
panorama=panorama_data.get("results",{}) if panorama_data.get("binary_sha256")==binary_hash else {}
if panorama:
    assert set(panorama)=={"viewer360","reorient360","vrcombined"}
    assert all(row["frames"]==len(row["mp4_rgb_mae"])==13 and row["reverse_seek"] for row in panorama.values())
chroma_path=audit/"mcp-444.json"
chroma_data=read(chroma_path) if chroma_path.exists() else {}
chroma=chroma_data.get("results",{}) if chroma_data.get("binary_sha256")==binary_hash else {}
detail_path=audit/"mcp-detail.json"
detail_data=read(detail_path) if detail_path.exists() else {}
details=detail_data.get("results",{}) if detail_data.get("binary_sha256")==binary_hash else {}
def same_build(name):
    path=audit/name
    data=read(path) if path.is_file() else {}
    return data if data.get("binary_sha256")==binary_hash else {}

sound=same_build("mcp-blips.json")
audio_results=dict(sound.get("results",{}))
if "customSound" in sound:
    audio_results["customSound"]=sound["customSound"]
preset_report=same_build("mcp-presets.json")
presets=preset_report.get("results",{})
def preset_ok(result):
    return all(result.get(k) is True for k in (
        "source_matches","parameters_match","keyframes_match",
        "persisted","reference_matches","preview_matches")) and result.get("audio_matches",True)
preset_rows=[r for effect in presets.values() for r in effect.values()]
sampled=sum(len(row) for row in pixels.values())
extra_visible=sum(not p["changed"] and p.get("conditional",{}).get("changed",False) for row in pixels.values() for p in row.values())
visible=sum(probe["changed"] for row in pixels.values() for probe in row.values())
history_ok=bool(re.search(r"::runtime_history_archive_and_disable_matrix \.\.\. ok",testlog))
plans={
    "blur":("sampling kernel","white impulse and step edge","measure axial support and cross section"),
    "3d":("projected mesh","numbered face UVs","compare projected corners, face occlusion and light normals"),
    "distort":("inverse sampling map","coordinate grid","check inverse UV landmarks and border samples"),
    "drawing":("stroke or edge field","open polyline with unequal segments","check endpoints, thickness and contour topology"),
    "color":("straight color function","asymmetric RGBA chart","compare numeric channel response and alpha"),
    "opacity":("alpha modulation","held opaque card","measure temporal alpha across start, middle and end"),
    "matte":("coverage mask","key green and a translucent edge","measure alpha ramp and color bleed"),
    "other":("composition operation","layer pair with distinct tracks","compare channel, parent and time dependencies"),
    "repeat":("instance layout","off-center arrow","measure instance count, position and angular spacing"),
    "procedural":("pattern generator","transparent square and offset point","verify phase, scale and reproducibility"),
    "text":("text layout","two lines with digits and spaces","compare glyphs, caret and line positions"),
    "transform":("sampled pose","noncentral anchor","compare anchor, scale and rotation at quarter cycles"),
}
plans.update(move=plans["transform"],key=plans["matte"])
legacy_operations=set("particles turbulentdisplace pyramid flip bumpmap scaleassist parenthelper brightnesscontrast exposure invert saturationvibrance hueshift posterize fade boxblur".split())
def technical(x):
    raw=x['attr']
    attrs={k:v for k,v in raw.items() if k in ["id","type","min","max","default","unit","step","srcType","downsample","format","keyframe","animatable","name","width","height"] and len(str(v))<130}
    return dict(kind=x["type"],**attrs)
def xml(x):
    return dict(file=x["file"],id=x["id"],sha256=x["source_hash"],
                inputs=[technical(p) for p in x["params"] if p["type"]=="texture"],
                controls=[technical(p) for p in x["params"] if p["type"] not in ("texture","section","tip")],
                passes=[v.get("target","output") for v in x["passes"]],
                presets=[p[0] for p in x["presets"]],thumbnail=x["metadata"].get("thumb"),
                affinity=x["metadata"].get("affinity"),tags=x["metadata"].get("tags"))
boundaries={
    "reorient360":"longitude wraps across the last/first texel, latitude clamps at the poles",
    "viewer360":"wrap panorama longitude, clamp poles, transparent outside perspective frame",
    "vrcombined":"longitude wraps, latitude clamps, flatten adds a clipped perspective frame",
    "polar":"angular seam with optional feather and mirror, clipped radial domain",
    "hexgrid":"hex cell coverage intersects layer alpha, optional center alpha sampling",
    "hexagontilerotate":"rotate at the nearest hex center, transparent outside the source",
    "hexagontileshift":"translate per hex cell, transparent outside the source, optional alpha mask",
    "hexagontiling":"wrap or clear texture edges, feather gaps and optionally clip to the layer",
    "voronoicells":"lattice coordinates anchored to the original layer center, preserving incoming alpha",
    "rastertransform":"nearest or bilinear inverse sample of the previous pass, transparent outside",
    "tiles":"repeat or mirror full tile intervals, clamp within the source at seams",
    "smoothedges":"coverage may expand with color propagation or clip to the original alpha",
    "offset":"bilinear wrap around the layer bounds with optional original-alpha mask",
    "stretchaxis":"sample transparent outside projected bounds, optionally mask to input alpha",
    "timequant":"hold previous tick from layer start, preserving audio and half-open visibility",
    "randomjitter":"sample-and-hold one direction per integer tick",
    "randomdisplace":"interpolate seeded samples, bounded by magnitude",
    "autoshake":"bounded displacement sampled at local frequency",
}
cases=read(root/"scripts/effect-cases.json")
assert set(cases)==set(keys), "Every public and local operation needs its own method and verification target"
# Extract direct aliases from the same Rust registry used by project migration.
aliases=collections.defaultdict(dict)
rules=(root/"shared/src/effect_runtime.rs").read_text().split("pub fn param_key")[1].split("pub fn migrate")[0]
# Rust permits alternatives both inside the effect slot and between tuples.
# Do not silently skip an arm when the formatter wraps its body in braces.
rules=rules.split("match (effect, name) {",1)[1].split("_ => name",1)[0]
arms=re.findall(r'(.*?)=>\s*\{?\s*"([^"]+)"\s*\}?,?',rules,re.S)
assert len(arms)==rules.count("=>"), "Review new param_key match arms"
for arm,new in arms:
    tuples=re.findall(r'\((.*?)\)',arm,re.S)
    assert tuples,arm
    for group in tuples:
        *effects,old=re.findall(r'"([^"]+)"',group)
        assert effects,group
        for k in effects:
            assert old not in aliases[k],(k,old)
            aliases[k][old]=new

def mapped_choices(key, values, mapping, params):
    # Menu order, public XML values and stored ExoMotion choice indices can
    # differ independently. These translations describe the reference UI.
    # Project deserialization keeps existing ExoMotion indices unchanged.
    renames={
        ("maskblur","channel"):dict(Lum="Luminance",R="Red",G="Green",B="Blue",A="Alpha"),
        ("displacementmap","typex"):dict(Lum="Luminance"),
        ("displacementmap","typey"):dict(Lum="Luminance"),
        ("texttransform","component"):dict(Letter="Character"),
    }
    directions={"φ":"Twist","r":"Radial","φr":"Spiral","x":"Horizontal","y":"Vertical","xy":"Both"}
    def normalize(label):
        return re.sub(r"[(), ]","",label.lower().replace("grey","gray"))
    definitions={p["id"]:p for p in params}
    out={}
    for param in values:
        field=param["id"]
        if not param.get("choices"):
            continue
        control=definitions[mapping.get(field,field)]
        options=[normalize(option) for option in control["options"]]
        indices={}
        for value in param["choices"]:
            label=value["label"]
            if key in ("turbulentdisplace","warpblur") and field=="direction":
                label=directions[label.lower()]
            else:
                label=renames.get((key,field),{}).get(label,label)
            assert normalize(label) in options, (key,field,label)
            indices[str(value["value"])]=options.index(normalize(label))
        assert len(set(indices.values()))==len(param["choices"]),(key,field,"ambiguous choice")
        out[field]=indices
    return out

entries=[]
for key in keys:
    d=read(assets/(key+".json"))
    page=pages.get(key,{})
    stage=ops.get(key)
    cat=page.get("category",d["category"])
    method,fixture,check=plans[cat]
    controls=page.get("params",[])
    values=[{k:c[k] for k in ("id","type","unit","default","step","min","max","choices","label") if k in c} for c in controls if c.get("id")]
    active=[p["id"] for p in d["params"]]
    verified=[name for name in specific.get(key,[]) if re.search(r'::'+name+r' \.\.\. ok',testlog)]
    assert not verified or stage, (key,"Test names cannot qualify a missing renderer")
    status="targeted checks passed" if verified else ("experimental" if stage else "blocked")
    probe=mcp.get(key,{})
    if max(probe.get("mp4_rgb_mae",[0]))>=9:
        status="video comparison failed"
    detailed_probe=details.get(key,{})
    if probe.get("changed_at_same_frame") is False and not detailed_probe.get("changed_at_same_frame",False):
        status="parameter probe inconclusive"
    test=fixture+" with "+", ".join(active[:4])+". "+check
    if stage and key in ("tiles","smoothedges","rastertransform","voronoicells"):
        method,test={
            "tiles":("periodic inverse tile map","check repeated, mirrored and staggered sample indices and rotations"),
            "smoothedges":("alpha Gaussian with color propagation and optional mask","verify colors across an opaque red-green boundary, transparency and mask containment"),
            "rastertransform":("inverse affine sampler over the preceding pass","check positions, orientation, interpolation, alpha, fill and mask"),
            "voronoicells":("seeded orbiting sites with a nearest-neighbor field","compare against an independent 13 by 13 site search and check bisectors")
        }[key]
    if key in cases:
        method,test=cases[key]
    restriction={"Rig":"visual leaf or null controller","Stroke":"drawing or stroked shape","Text":"text","Instance":"shape, text, image or video, 64 extra copies","Geometry":"shape"}.get(stage,"image or video" if key in ["temperature","exposure","streakstrips","colorwheels","viewer360","reorient360","vrcombined"] else "visual leaf layer")
    if key in ("repeat","repeatalongpath","echo"):
        restriction="shape, text, image or video, up to "+str({"repeat":9999,"repeatalongpath":150,"echo":20}[key])+" copies"
    if key in ("facetrack","stabilizer"): restriction="video clip with decodable source timeline"
    if key=="fontweight": restriction="text with a variable wght axis"
    if key=="morphpath": restriction="shape with a shape or drawing directly below"
    if key in ("movealongpath","repeatalongpath"): restriction+=" with a visual guide directly below"
    if not stage: restriction="cannot insert"
    lifecycle=dict(history_and_zip=bool(history_ok and stage),mcp_track=mcp.get(key),mcp_detail=details.get(key),mcp_444=chroma.get(key),mcp_boundaries=probe_rows.get(key),single_control_pixels=pixels.get(key))
    portable=compatible.get(key,{})
    full=chroma.get(key,{})
    if auto_rows:
        lifecycle["mcp_compatible"]=portable or None
        if probe["chroma"]=="444":
            full=probe
        else:
            portable=probe
    if key in panorama: lifecycle["panorama_video"]=panorama[key]
    if key in presets:
        lifecycle["mcp_presets"]=presets[key]
        if any(not preset_ok(r) for r in presets[key].values()):
            status="preset comparison failed"
    if key=="textblips" and sound:
        lifecycle["mp4_audio"]=sound
    if key=="channelremaphsv": lifecycle["legacy_luma_choice"]=4
    old="no executable dispatch"
    if key in legacy_operations:old="partial native function, separate hard-coded dispatch"
    if key in ("exposure","invert","brightnesscontrast","posterize","saturationvibrance","hueshift"):old="solid color only, bypassed media samples"
    if key=="boxblur":old="single camera pass, clipped strength above one, ignored stack order"
    if not (audit/"legacy"/(key+".json")).exists():old="no distinct catalog identity"
    ref=page.get("ref")
    runtime=registry[key]["runtime"]
    params=[dict(p,animation=runtime["animation"].get(p["id"],"blocked")) for p in d["params"]]
    mapping={
        # Some public IDs also occur in a local project with a different
        # meaning. Map by reference schema only. Never rename stored tracks.
        "texttransform":{"offset":"position"},
        "ribbon":{"tint":"tintAmount"},
        "repeatalongpath":{"start":"rangeStart","end":"rangeEnd","phase":"rangeOffset"},
        "tiles":{"vertoffs":"vertical","phase":"offset","scale":"zoom"},
        "rastertransform":{"maskToLayer":"mask","sample":"sampling"},
        "smoothedges":{"maskToLayer":"mask"},
        "voronoicells":{"scale":"cellScale","color":"color1"},
        "saturationvibrance":{"vib":"vibrance"},
        "invert":{"invertRed":"red","invertGreen":"green","invertBlue":"blue"},
        "posterize":{"stepCount":"levels"},
        "fade":{"inTime":"fadeIn","outTime":"fadeOut"},
        "fractalridges":{"parr":"parallax","offs":"offset"},
        "hexagontiling":{"edges":"edgeMode"},
    }.get(key,{})
    if key in ("linearrepeat","radialrepeat","gridrepeat","scatterrepeat"):
        mapping=dict(offset="rangePosition",angle="rangeRotation",scale="rangeScale",alpha="rangeOpacity",
                     blend="fillAmount",start="rangeStart",end="rangeEnd",phase="rangeOffset")
        if key=="radialrepeat":
            mapping.update(startAngle="angle",baseScale="scale")
    reference_ids={p["id"] for p in values}
    legacy={x:y for x,y in aliases[key].items() if y in active and x not in active}
    mapping.update(legacy)
    mapping={x:y for x,y in mapping.items() if x in reference_ids}
    resolved=[mapping.get(p["id"],p["id"]) for p in values]
    assert len(resolved)==len(set(resolved)), (key, "reference control collision",resolved)
    # Report observed data and pending investigations separately. No visual
    # correctness claim can be inferred from a changed-pixel probe.
    sampled_controls=pixels.get(key,{})
    pending=[id for id,row in sampled_controls.items() if not (
        row["changed"] or row.get("conditional",{}).get("changed", False))]
    accepted=set(active)-set(runtime["unsupported_controls"])
    missing=[p["id"] for p in values if mapping.get(p["id"],p["id"]) not in accepted]
    nonvisual={}
    if key=="textblips":
        for field in pending:
            if audio_results.get(field,{}).get("changed"):
                nonvisual[field]="verified in decoded MP4 audio"
    if key=="hsl" and "hsl_range_shows_one_band_and_preserves_the_others" in verified and "range" in pending:
        nonvisual["range"]="verified inspector hue-band selector"
    if key=="particles" and "particle_more_expands_and_collapses_extra_fields" in verified and "more" in pending:
        nonvisual["more"]="verified extended inspector controls"
    lifecycle["non_pixel_evidence"]=nonvisual
    lifecycle["unresolved_controls"]=sorted((accepted-set(sampled_controls)) | (set(pending)-set(nonvisual)))
    # Some public 3D vectors are edited as a planar point plus depth.
    local_types={p["id"]:p["type"] for p in params}
    depth_fields={}
    for field,target in zip(values,resolved):
        if field["type"]=="xyz" and local_types.get(target)=="point":
            z={"simplestarfield":"depth","scatterfield":"z"}.get(key,"alZ")
            assert z in accepted and z not in resolved,(key,z)
            depth_fields[field["id"]]=z
    choices=mapped_choices(key,values,mapping,params)
    if key=="scatterfield":
        assert [choices["coloring"][str(i)] for i in range(9)]==[0,3,4,5,1,6,7,2,8]
    if key in probe_rows:
        assert set(probe_rows[key])==accepted, (key,"MCP tests missing or stale", accepted^set(probe_rows[key]))
    if key in pixels:
        assert set(sampled_controls)==accepted,(key,"Preview tests missing or stale",accepted^set(sampled_controls))
    progress=dict(discovered=True, public_reference=bool(page),
                  comparison=key in articles, native_dispatch=bool(stage),
                  targeted_assertions=bool(verified), mcp_bounds=key in probe_rows,
                  same_frame=probe.get("changed_at_same_frame") or detailed_probe.get("changed_at_same_frame",False),
                  preview_mp4_automatic=(max(probe["mp4_rgb_mae"])<9 if auto_rows else None),
                  preview_mp4_420=(max(portable["mp4_rgb_mae"])<9 if "mp4_rgb_mae" in portable else None),
                  preview_mp4_444=(max(full["mp4_rgb_mae"])<9 if "mp4_rgb_mae" in full else None))
    entries.append(dict(key=key,progress=progress,unconfirmed_pixel_controls=pending,id=page.get("id",d["id"]),name=page.get("name",d["name"]),
        aliases=["absent."+key,key],search_names=d.get("aliases",[]),category=cat,
        public_comparison=articles.get(key),description=d["description"],url=page.get("url"),page_sha256=page.get("pageHash"),
        provenance="public page + XML inventory" if ref else "ExoMotion legacy catalog",
        source_assets=dict(baseline_sha256=before.get(key+".json"),
                           descriptor_sha256=digest(assets/(key+".json")),
                           reference_art_sha256=reference_hashes.get("thumb/"+str(page.get("art")))),
        reference_flags=dict(members_only=page.get("membersOnly"),experimental=page.get("experimental"),
                             required_affinity=page.get("affinity")) if page else None,
        reference=xml(ref) if ref else None,documented_parameters=values,
        local_only_controls=[p["id"] for p in d["params"]
                             if p["id"] not in resolved and p["id"] not in depth_fields.values()],
        reference_depth_controls=depth_fields,
        reference_to_runtime=mapping,reference_choice_indices=choices,legacy_parameter_aliases=legacy,
        unmatched_controls=missing,
        project_id="absent."+key,parameters=params,presets=registry[key]["presets"],
        experimental=runtime["experimental"] if stage else None,unsupported_controls=runtime["unsupported_controls"],
        xml_properties=[dict(name=p["id"],type={"point":"vec2","color":"color","switch":"bool","wheel":"vec3","xyz":"vec3","quaternion":"quat","text":"string"}.get(p["type"],"float")) for p in d["params"]],
        thumbnail=dict(key=key,kind=art[key],presets=sorted(k for k in art if k.startswith(key+"@")),reference_only=page.get("art")),
        stage=stage,previous=old,compatibility=restriction,
        time="local frame and project fps" if stage else None,
        coordinates="video source pixels and source timestamp" if key in ("stabilizer","facetrack") else "shaped glyph positions" if key in ("texttransform","textpath","textshake") else "layer-local equirectangular UV before media rotation, stage bounds for backdrop stacks"
            if key in {"reorient360","viewer360","vrcombined"} else {"Temporal":"hold visual sampling in local seconds","Backdrop":"isolated sibling composite","Raster":"padded raster in composition samples","Transform":"normalized pose","Instance":"composition units","Text":"pre-layout","Stroke":"path length","Opacity":"layer alpha","Rig":"parent space","Geometry":"layer geometry"}.get(stage),
        edge=boundaries.get(key, "transparent outside intermediate" if stage=="Raster" else None),
        status=status,evidence=verified,verification_target=test,checks=lifecycle,
        implementation=method,blocker=None if stage else "missing native "+method,
        full_acceptance=False))
variants=[]
for e in extras:
    kind="blend" if e["file"].startswith("blend-") else ("deprecated" if e["metadata"].get("deprecated")=="true" else "internal")
    variants.append(dict(**xml(e),kind=kind,proposed_alias=refs["foreign"].get(e['id'],{}).get("to"),status="reference only"))
inspected=sum(len(e["checks"]["non_pixel_evidence"]) for e in entries)
disabled=sum(len(e["unsupported_controls"]) for e in entries)
unresolved=sum(len(e["checks"]["unresolved_controls"]) for e in entries)
stack_count=sum(bool(r.get("stack_check")) for r in mcp.values())
reference_presets=sum(len(e["reference"]["presets"]) for e in entries if e.get("reference"))
count_rows=sum(len(e["documented_parameters"]) for e in entries)
menu_count=sum(len(index) for e in entries for index in e["reference_choice_indices"].values())
local_choices=collections.Counter()
for e in entries:
    for param in e["parameters"]:
        if param["animation"]!="blocked":
            local_choices[param["animation"]]+=1
if articles:
    assert count_rows==sum(x["rows"] for x in articles.values())
if presets:
    assert set(presets)==set(keys)
    for e in entries:
        assert set(presets[e["key"]])=={p["code"] for p in e["presets"]}
if mcp and pixels and probe_rows and presets:
    assert set(mcp)==set(pixels)==set(probe_rows)==set(presets)==set(keys)
# Art changes can land after the renderer tests. Preserve the distinction
# between executable evidence and the pack currently in the source tree.
with binary.open("rb") as stream, mmap.mmap(stream.fileno(),0,access=mmap.ACCESS_READ) as data:
    embedded=data.find((root/"app/assets/effect-art.bin").read_bytes())>=0
result=dict(version=4,project_effect_version=4,effects=entries,additional_xml=variants,
    tested_binary_contains_source_art_pack=embedded,
    legacy_import_hints={k:v.get('to') for k,v in refs["foreign"].items()},
    native_binary_sha256=binary_hash,
    art_pack_sha256=digest(root/"app/assets/effect-art.bin"),
    baseline_inventory_count=len(before),reference_inventory_count=len(reference_hashes),
    duplicate_art={k:v for k,v in bindings.items() if len(v)>1})
assert digest(binary)==binary_hash, "The native executable changed during the inventory"
(root/"shared/effect-manifest.json").write_text(json.dumps(result,ensure_ascii=False,indent=1)+"\n")
count=collections.Counter(e["status"] for e in entries)
print(count,len(ops),len(set(ops)&set(pages)),len(set(keys)-set(pages)))
video_inconclusive=sum(v.get("changed_at_same_frame") is False and not details.get(k,{}).get("changed_at_same_frame",False) for k,v in mcp.items())
detail_resolved=sum(v.get("changed_at_same_frame") is False and details.get(k,{}).get("changed_at_same_frame",False) for k,v in mcp.items())
lines=["# Effect coverage","",
       "This is a partial rebuild. No effect has passed the entire requested device, parameter and export matrix.",
       f"The reference contains {len(pages)} public entries. The app has {len(entries)} distinct descriptors, including {len(entries)-len(pages)} local variants. Of the {len(ops)} operations with native dispatch, {len(set(ops)&set(pages))} map to public entries.",
       f"The manifest lists {sum(len(e['local_only_controls']) for e in entries)} controls that extend beyond the documented parameter lists. {sum(len(e['reference_depth_controls']) for e in entries)} documented vectors use a separate depth field. The manifest records {sum(len(e['legacy_parameter_aliases']) for e in entries)} direct aliases for legacy properties.",
       f"Focused assertions cover {sum(bool(e['evidence']) for e in entries)} entries. {sum(e['experimental'] is True for e in entries)} operations carry an experimental label. {count['blocked']} are blocked.",
       f"Raw video comparisons cover {sum('mp4_rgb_mae' in v for v in mcp.values())} of {len(ops)} native operations. {sum('mp4_rgb_mae' in v and max(v['mp4_rgb_mae'])>=9 for v in mcp.values())} tested entries exceeded the limit. {video_inconclusive} same-frame probes remain inconclusive. {detail_resolved} more changed after a detailed input/control setup.",
       "",
       f"Of {sampled} sampled properties, {visible+extra_visible} changed pixels and {inspected} have separate audio or inspector evidence. {unresolved} available controls remain unresolved. {disabled} other legacy fields are preserved but disabled.",
       f"The preset checks matched {sum(map(preset_ok,preset_rows))} of {len(preset_rows)} tested local entries against explicit edits, including {sum(len(row)-1 for row in presets.values())} named alternatives. This measures local consistency only.",
       "",
       f"The private XML inventory has {reference_presets} reference preset associations. Local presets are tested against explicit local settings. Matching a reference control ID does not guarantee identical default values, numeric ranges, units or menu indices.",
       f"The manifest translates {menu_count} documented option values to local menu indices in reference_choice_indices. Public values can be sparse or use a different order. Local IDs are preserved for existing projects.",
       f"The registry exposes {local_choices['linear, bezier, hold']} interpolated, {local_choices['hold']} stepped and {local_choices['static']} static fields. Read the selected effect’s MCP metadata before editing an enum or track.",
       "",
       "Targeted means the named assertion passed for its fixture only. Experimental implementations need more testing even after a focused check passes. Blocked rows have no matching renderer. Catalog and thumbnail tests do not qualify as visual checks.",
       "",
       "[Parameter and asset inventory](shared/effect-manifest.json) · [Migration and test notes](docs/effect-checks/README.md) · [Samples](docs/effect-checks/native-renders.png) · [Decoded video comparison](docs/effect-checks/preview-export.png) · [Video](docs/effect-checks/effects.mp4)",
       ""]
lines += [f"The source pack contains {len(keys)} effect previews and {sum(bool(k.partition('@')[2]) for k in art)} named preset tiles. [Preset sheet](docs/effect-checks/named-presets.png)", ""]
if auto_rows:
    profiles=collections.Counter(row["chroma"] for row in auto_rows.values())
    passed=sum(max(row["mp4_rgb_mae"])<9 for row in auto_rows.values())
    lines += [f"Desktop automatic profile passed {passed}/{len(auto_rows)} exports on {binary_hash[:12]}. FFprobe confirmed {profiles['444']} full-color and {profiles['420']} compatible outputs. Android uses 4:2:0. [Earlier 4:2:0 limitations](docs/effect-checks/chroma.md) remain relevant for compatible players.", ""]
if not embedded:
    lines += ["The tested release executable predates the latest thumbnail pack. The manifest records the current source artwork separately from the rendering tests.", ""]
if articles:
    lines += [f"Compared all {len(articles)} generated pages against their published articles. Headings, descriptions, tips, effect IDs and {sum(x['rows'] for x in articles.values())} parameter table rows matched. The manifest includes each article digest and the unresolved pixel controls for each operation.",""]
if (root/"docs/effect-checks/compositor.mp4").is_file() and "texttransform" in mcp:
    lines += ["[Twelve native MCP clips in sequence](docs/effect-checks/compositor.mp4)", ""]
if (root/"docs/effect-checks/panorama.mp4").is_file() and all(mcp.get(k,{}).get("stack_check") for k in ("viewer360","reorient360","vrcombined")):
    lines += ["[Panorama projections from native MCP exports](docs/effect-checks/panorama.mp4)", ""]
if panorama and (root/"docs/effect-checks/panorama-input.png").is_file():
    worst=max(max(row["mp4_rgb_mae"]) for row in panorama.values())
    lines += [f"[Moving 2:1 MP4 input](docs/effect-checks/panorama-input.png) · 39 decoded export frames across three projections, yaw landmarks and reverse seeks. Maximum per-frame RGB mean absolute error {worst:.4f} on a 0–255 scale.", ""]
    if all("layer_rotation_mae" in row for row in panorama.values()):
        rotation=max(row["layer_rotation_mae"] for row in panorama.values())
        lines += [f"At frame 6, the 90° layer rotation test compares each projection against a quarter-turn of the unrotated preview. Maximum central 128×128 RGB mean absolute error {rotation:.4f}.", ""]
if chroma and (root/"docs/effect-checks/chroma.md").is_file() and binary_hash in (root/"docs/effect-checks/chroma.md").read_text():
    lines += ["[Per-effect chroma and compression errors](docs/effect-checks/chroma.md)", ""]
if chroma and (root/"docs/effect-checks/chroma-checks.png").is_file():
    lines += ["[Default and full-chroma comparisons](docs/effect-checks/chroma-checks.png)", ""]
if (root/"docs/effect-checks/spatial.mp4").is_file() and all(mcp.get(k,{}).get("stack_check") for k in ("polar","hexgrid","hexagontiling","hexagontileshift","hexagontilerotate")):
    lines += ["[Polar and hexagon animation from native MCP exports](docs/effect-checks/spatial.mp4)", ""]
lines += ["## Public documentation by category","",
    "| Category | Documented | Native dispatch | Targeted checks | Blocked |",
    "| --- | ---: | ---: | ---: | ---: |"]
for cat in sorted({e["category"] for e in entries if e["url"]}):
    public=[e for e in entries if e["category"]==cat and e["url"]]
    native=sum(e["stage"] is not None for e in public)
    coverage=sum(bool(e["evidence"]) for e in public)
    lines.append(f"| {cat.title()} | {len(public)} | {native} | {coverage} | {len(public)-native} |")
lines.extend(["","## Additional checks","",
    f"Changing one parameter at a time on frame 6 affected {visible} out of {sampled} samples. {sampled-visible} were unchanged under the default conditions. A second probe with dependent controls or adjusted values changed {extra_visible} more, leaving {sampled-visible-extra_visible} without a visible difference. Separate checks cover {inspected} of these. See single_control_pixels for the chosen values.",
    f"Typed MCP validation exercised {tested_controls} controls, including invalid input. {failed_controls} failed. See mcp_boundaries for each result. Each result covers input validation.",
    f"Undo, redo, project ZIP import, default render comparison and disabled output passed together for {len(ops) if history_ok else 0} operations.",
    f"The client performed duplicate, removal and reordering checks for {stack_count} operations. Reordering checks include restoration and do not require unrelated stages to change pixels.",
    f"The stdio client exercised a parameter track on {len(mcp)} native operations. See the checks field of each manifest row. This does not certify every parameter.",
    *([f"Desktop H.264 4:4:4 was tested on {len(chroma)} of the original high-error cases at the original size. {sum(max(v['mp4_rgb_mae'])<9 for v in chroma.values())} passed the same limit. Some hardware players require the Compatible profile."] if chroma else []),
    *([f"Separate 384×384 retests cover {len(details)} entries. {sum(max(v['mp4_rgb_mae'])>=9 for v in details.values())} exceeded the same raw limit. {sum(v['changed_at_same_frame'] for v in details.values())} showed a difference at the fixed timestamp. The main status retains the original 128×128 result. See mcp_detail for alternate controls and values."] if details else []),
    "[Remote edits and exported frames](docs/effect-checks/remote-export.png)",
    f"Same-frame changes were confirmed for {sum(r.get('changed_at_same_frame',False) for r in mcp.values())+detail_resolved} of {len(mcp)} operations (including {detail_resolved} after a detailed input/control setup). Decoded H.264 checks cover {sum('mp4_rgb_mae' in r for r in mcp.values())} operations, sampled at 0, 6 and 12 frames. Each raw RGB mean absolute error must be below 9/255. The manifest also reports error after an independent conversion using the detected pixel format.",
    ""])
for cat in sorted(set(e["category"] for e in entries)):
    rows=sorted([e for e in entries if e["category"]==cat],key=lambda e:e["name"])
    lines.extend([f"## {cat.title()}","","| Effect | Local key | Stage | Status | Evidence or missing implementation |","| --- | --- | --- | --- | --- |"])
    for e in rows:
        link=f"[{e['name']}]({e['url']})" if e['url'] else e['name']+" (local)"
        info=", ".join(e['evidence']) or e['blocker'] or e['verification_target']
        if e["key"] in cases and not e["stage"]:
            info+=". "+e["verification_target"]
        track=mcp.get(e["key"],{})
        if "mp4_rgb_mae" in track:
            info+=f". {track['track']} · {track.get('chroma','420')} · max frame MAE {max(track['mp4_rgb_mae']):.2f}"
        if e["key"] in chroma:
            info+=f". 4:4:4 max MAE {max(chroma[e['key']]['mp4_rgb_mae']):.2f}"
        if e["key"] in details:
            detail=details[e["key"]]
            info+=f". 384×384 retry with {detail['track']} · max MAE {max(detail['mp4_rgb_mae']):.2f} · control changed {detail['changed_at_same_frame']}"
        preset_checks=e["checks"].get("mcp_presets",{})
        if len(preset_checks)>1:
            info+=f". {sum(map(preset_ok,preset_checks.values()))}/{len(preset_checks)} local preset checks"
        if e["checks"]["non_pixel_evidence"]:
            info+=". Separate checks for "+", ".join(e["checks"]["non_pixel_evidence"])
        if e["checks"]["unresolved_controls"]:
            info+=". Pending verification of "+", ".join(e["checks"]["unresolved_controls"])
        if e["stage"] and e["unsupported_controls"]:
            info+=f". {len(e['unsupported_controls'])} disabled controls"
        if e["stage"] and e["unmatched_controls"]:
            info+=f". {len(e['unmatched_controls'])} unmatched reference IDs"
        if e["local_only_controls"]:
            info+=f". Additional local fields include {', '.join(e['local_only_controls'])}"
        lines.append(f"| {link} | {e['key']} | {e['stage'] or '—'} | {e['status']} | {info} |")
    lines.append("")
lines.extend(["## Additional XML definitions","","Reference files remain private. Suggested legacy aliases require review before activation.","","| Reference file | ID | Kind | Possible local target |","| --- | --- | --- | --- |"])
for v in variants:
    lines.append(f"| {v['file']} | {v['id']} | {v['kind']} | {v['proposed_alias'] or '—'} |")
(root/"EFFECT_COVERAGE.md").write_text("\n".join(lines)+"\n")
