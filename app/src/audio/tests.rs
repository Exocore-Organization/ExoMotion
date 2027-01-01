use super::*;
use crate::{
    audio,
    media::Asset,
    state::{BorderShadowEasing, ScalarKeyframe},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use eframe::egui;
use exomotion_shared::project::{FrameRate, Project};

const SILENT: &[u8] = include_bytes!("../server/tests/silent.mp4");

fn start(player: &mut Playback, s: &mut EditorState) {
    let begin = std::time::Instant::now();
    loop {
        player.update(Some(s));
        if !player.loading() {
            break;
        }
        assert!(begin.elapsed().as_secs() < 60);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}
fn state(bytes: &[u8]) -> EditorState {
    let mut project = Project::new(
        "test",
        "Playback",
        160,
        120,
        FrameRate {
            numerator: 60,
            denominator: 1,
        },
    );
    project.duration_frames = 1;
    let mut s = EditorState::new(project, None);
    let url = format!("data:video/mp4;base64,{}", STANDARD.encode(bytes));
    Asset::from_url("Recording", &url)
        .unwrap()
        .insert(&egui::Context::default(), &mut s)
        .unwrap();
    s
}

// Test only the application's own mixer. Never open a physical audio device.
fn mixer(s: &EditorState) -> (Playback, rodio::mixer::MixerSource) {
    let (out, src) = device::Output::test_mixer();
    (
        Playback {
            project: s.project.id.clone(),
            output: Some(out),
            ..Default::default()
        },
        src,
    )
}

fn keyframe(time_sec: f32, value: f32) -> ScalarKeyframe {
    ScalarKeyframe {
        time_sec,
        value,
        curve: None,
    }
}

#[test]
fn audio_extract_mutes_the_video_and_undo_restores_one_track() {
    let pcm = audio::decode(SILENT.to_vec(), MAX_SAMPLES).unwrap();
    assert_eq!(
        pcm.samples.len(),
        22050 * 2,
        "AAC priming and padding must not lengthen the clip"
    );
    let mut s = state(SILENT);
    let original = s.layers[0].id.clone();
    let end = s.duration_sec;
    assert_eq!(cues(&s).count(), 1);
    let id = audio::extract(&mut s).unwrap();
    assert_eq!(s.duration_sec, end);
    assert_eq!(cues(&s).count(), 1);
    assert_eq!(cues(&s).next().unwrap().layer.id, id);
    assert!(s.layers[1].muted_audio);
    assert_eq!(s.layers[1].id, original);
    assert_eq!(s.layers[0].end_sec, s.layers[1].end_sec);
    let (peaks, pos, _) = audio::waveform(&s.project, &s.layers[0]).unwrap();
    assert!(!peaks.is_empty() && peaks.len() <= 1536 && pos == 0.);
    s.undo();
    assert_eq!(s.project.media.len(), 1);
    assert_eq!(s.project.tracks.len(), 1);
    assert_eq!(s.layers.len(), 1);
    assert!(!s.layers[0].muted_audio);
    assert_eq!(s.layers[0].id, original);
    s.redo();
    s.sync_project().unwrap();
    s.project.validate().unwrap();
    let reloaded = EditorState::new(s.project, None);
    assert!(audio::waveform(&reloaded.project, &reloaded.layers[0]).is_some());
    assert_eq!(cues(&reloaded).next().unwrap().layer.id, id);
}

#[test]
fn audio_ramps_use_integrated_source_positions_on_trim_and_split() {
    let mut s = state(SILENT);
    let id = audio::extract(&mut s).unwrap();
    let layer = &mut s.layers[0];
    layer.speed_keyframes = vec![keyframe(0.4, 0.5), keyframe(0., 1.5)];
    for (ease, seconds) in [
        (BorderShadowEasing::Linear, 0.4),
        (BorderShadowEasing::EaseIn, 0.4 * (1.5 - 1. / 3.)),
        (BorderShadowEasing::EaseOut, 0.4 * (1.5 - 2. / 3.)),
        (BorderShadowEasing::EaseInOut, 0.4),
    ] {
        layer.speed_easing = ease;
        let clock = audio::SourceClock::new(layer);
        assert!((clock.elapsed(0.4) - seconds).abs() < 0.00001);
        assert!(
            (0..44).all(|i| clock.elapsed((i + 1) as f64 / 100.) > clock.elapsed(i as f64 / 100.))
        );
    }
    layer.speed_easing = BorderShadowEasing::Linear;
    s.seek(0.2);
    assert!((cues(&s).next().unwrap().offset(0.2).unwrap() - 0.25).abs() < 0.0001);
    s.trim_selected_to_playhead(true);
    assert_eq!(cues(&s).next().unwrap().clip.source_in_ms, 250);
    s.seek(0.4);
    let expected = cues(&s).next().unwrap().offset(0.4).unwrap();
    assert!((expected - 0.4).abs() < 0.0001);
    s.split_at_playhead();
    let active: Vec<_> = cues(&s).filter(|c| c.offset(0.4).is_some()).collect();
    assert_eq!(active.len(), 1);
    assert_ne!(active[0].layer.id, id);
    assert_eq!(active[0].clip.source_in_ms, 400);
    assert!((active[0].offset(0.4).unwrap() - expected).abs() < 0.0001);
    s.sync_project().unwrap();
    s.project.validate().unwrap();
    s.undo();
    s.undo();
    assert_eq!(cues(&s).next().unwrap().clip.source_in_ms, 0);
}

#[test]
fn audio_mixer_tracks_rate_changes_pause_seek_mute_and_shared_reload() {
    let mut s = state(SILENT);
    let id = audio::extract(&mut s).unwrap();
    let (mut player, mut src) = mixer(&s);
    s.playing = true;
    start(&mut player, &mut s);
    let key = player.voices[&id].key.clone();
    let samples = player.clips[&key].audio.clone();
    assert_eq!(src.by_ref().take(4410 * 2).count(), 4410 * 2);
    assert_eq!(player.advance(&s, 0.02), 0.);
    s.seek(0.1);
    s.layers[0].speed = 2.;
    s.layers[0].speed_keyframes = vec![keyframe(0., 1.), keyframe(0.1, 2.)];
    player.update(Some(&mut s));
    assert_eq!(src.by_ref().take(2205 * 2).count(), 2205 * 2);
    assert!((player.voices[&id].source.position().unwrap() - 0.25).abs() < 0.001);
    s.layers[0].speed = 1.;
    s.layers[0].speed_keyframes.clear();
    s.seek(0.4);
    player.update(Some(&mut s));
    assert!((player.voices[&id].source.position().unwrap() - 0.4).abs() < 0.001);
    s.project
        .media
        .iter_mut()
        .for_each(|m| m.uri = Arc::from(m.uri.as_ref()));
    player.update(Some(&mut s));
    assert!(Arc::ptr_eq(&samples, &player.clips[&key].audio));
    s.layers[0].muted_audio = true;
    player.update(Some(&mut s));
    assert!(src.next().is_none() && player.voices.is_empty());
    s.layers[0].muted_audio = false;
    s.playing = false;
    player.update(Some(&mut s));
    assert!(player.voices.is_empty());
    s.playing = true;
    player.update(Some(&mut s));
    assert_eq!(player.voices.len(), 1);
    s.layers[0].visible = false;
    player.update(Some(&mut s));
    assert!(player.voices.is_empty());
    player.update(None);
    assert!(player.voices.is_empty() && player.clips.is_empty() && player.output.is_none());
}

#[test]
fn audio_rejects_oversize_and_invalid_sources_before_changing_state() {
    let mut s = state(SILENT);
    let old = s.project.clone();
    let undo = s.undo_stack.len();
    assert!(audio::insert(&mut s, "", vec![1, 2, 3], 0).is_err());
    assert_eq!(s.project, old);
    assert_eq!(s.undo_stack.len(), undo);
    assert!(audio::decode(SILENT.to_vec(), 1).is_err());
    assert!(audio::bytes("data:audio/mp4;base64,!!!!").is_err());
    assert!(audio::bytes("file:///tmp/song.m4a").is_err());
    assert!(audio::decode(vec![0; audio::LIMIT + 1], MAX_SAMPLES).is_err());
}

#[test]
fn audio_fixture_exact_extraction_and_measured_playback_gain_when_supplied() {
    let Some(path) = std::env::var_os("EXOMOTION_MEDIA_FIXTURE") else {
        return;
    };
    let recording = std::fs::read(path).unwrap();
    let decoded = audio::decode(recording.clone(), MAX_SAMPLES).unwrap();
    assert_eq!((decoded.channels, decoded.rate), (2, 44100));
    let mut s = state(&recording);
    let id = audio::extract(&mut s).unwrap();
    let source = cues(&s).next().unwrap();
    assert_eq!(
        source.pcm(MAX_SAMPLES).unwrap().unwrap().samples,
        decoded.samples
    );
    let mut command = std::process::Command::new("ffmpeg");
    let input = audio::render::input(&mut command, &s).unwrap().unwrap();
    assert_eq!(std::fs::read(input.path()).unwrap(), source.data().unwrap());
    let mut audio_only = EditorState::new(
        Project::new(
            "audio-only",
            "Audio",
            64,
            64,
            FrameRate {
                numerator: 30,
                denominator: 1,
            },
        ),
        None,
    );
    audio::insert(&mut audio_only, "Original audio", source.data().unwrap(), 0).unwrap();
    assert_eq!(audio_only.project.tracks[0].clips[0].duration_frames, 344);
    let (mut player, mut src) = mixer(&s);
    s.playing = true;
    start(&mut player, &mut s);
    // Keep the 112 ms of near-silence in the supplied source.
    let n = 11025 * 2;
    let first: Vec<_> = src.by_ref().take(n).collect();
    assert_eq!(first, decoded.samples[..n]);
    assert!(first.iter().any(|v| v.abs() > 0.01));
    s.seek(0.25);
    s.selected_mut().unwrap().volume = 50.;
    player.update(Some(&mut s));
    let second: Vec<_> = src.by_ref().take(n).collect();
    assert!(second
        .iter()
        .zip(&decoded.samples[n..2 * n])
        .all(|(a, b)| *a == *b * 0.5));
    assert_eq!(second.len(), n);
    s.seek(1.);
    player.update(Some(&mut s));
    assert!((player.voices[&id].source.position().unwrap() - 1.).abs() < 0.001);
    let jumped: Vec<_> = src.by_ref().take(n).collect();
    assert_eq!(jumped.len(), n);
    assert!(jumped
        .iter()
        .zip(&decoded.samples[88200..88200 + n])
        .all(|(a, b)| *a == *b * 0.5));
    s.selected_mut().unwrap().volume_keyframes = vec![keyframe(0., 0.), keyframe(1., 100.)];
    s.seek(0.);
    s.sync_project().unwrap();
    assert!(!s.project.tracks.iter().find(|t| t.id == id).unwrap().muted);
    let mut cmd = std::process::Command::new("ffmpeg");
    let temp = audio::render::input(&mut cmd, &s).unwrap().unwrap();
    assert!(cmd.get_args().any(|v| v == "f32le"));
    let data = std::fs::read(temp.path()).unwrap();
    let pcm: Vec<_> = data
        .chunks_exact(4)
        .map(|n| f32::from_le_bytes(n.try_into().unwrap()))
        .collect();
    assert_eq!(pcm[0], 0.);
    assert!(pcm[88200..90000]
        .iter()
        .zip(&decoded.samples[88200..90000])
        .all(|(a, b)| (*a - b.clamp(-1., 1.)).abs() < 0.0001));
}

#[test]
fn timing_source_bounds_reversible_trim_and_move() {
    use crate::state::timing::Edge;
    for audio in [false, true] {
        let mut s = state(SILENT);
        if audio {
            audio::extract(&mut s).unwrap();
        }
        let id = s.layers[0].id.clone();
        s.select_layer(Some(id.clone()));
        let last = s.frame(s.layers[0].end_sec);
        for (edge, delta, expect, ms) in [
            (Edge::End, -3, [0, last - 3], 0),
            (Edge::End, 1000, [0, last], 0),
            (Edge::Start, 6, [6, last], 100),
            (Edge::Move, 60, [66, last + 60], 100),
            (Edge::Start, -1000, [60, last + 60], 0),
        ] {
            s.begin_clip_drag(id.clone(), edge, 0., 60.);
            s.adjust_clip(delta, false);
            s.finish_clip_drag(false);
            let layer = &s.layers[0];
            assert_eq!([s.frame(layer.start_sec), s.frame(layer.end_sec)], expect);
            s.sync_project().unwrap();
            let track = s.project.tracks.iter().find(|t| t.id == id).unwrap();
            let clip = &track.clips[0];
            assert_eq!(clip.source_in_ms, ms);
            assert_eq!(clip.duration_frames, (expect[1] - expect[0]) as u64);
            s.project.validate().unwrap();
        }
    }
}

#[test]
fn timing_playback_accumulates_subframes() {
    let mut s = state(SILENT);
    s.project.tracks.clear();
    s.duration_sec = 2.;
    s.playing = true;
    let mut player = Playback::default();
    for n in 1..=120 {
        player.update(Some(&mut s));
        let t = player.advance(&s, 1. / 120.);
        s.seek(t);
        assert_eq!(s.frame(s.playhead_sec), n / 2);
    }
}

#[test]
fn timing_silent_clock_advances_without_mixer_updates() {
    let mut s = state(SILENT);
    s.project.tracks.clear();
    s.duration_sec = 3.;
    s.playing = true;
    let mut player = Playback::default();
    // Headless rendering and isolated editor UI ticks never call the
    // hardware mixer. They still share the exact composition frame clock.
    for n in 1..=120 {
        let next = player.advance(&s, 1. / 120.);
        s.seek(next);
        assert_eq!(s.frame(s.playhead_sec), n / 2);
    }
    s.seek_frame(90);
    let next = player.advance(&s, 1. / 60.);
    assert_eq!(s.frame(next), 91);
}

#[test]
fn timing_audio_start_holds_nonzero_playhead_through_delayed_open_and_prefetch() {
    let mut s = state(SILENT);
    let id = audio::extract(&mut s).unwrap();
    // SILENT is a 500 ms AAC clip. Start at frame three so 400 ms
    // of simulated hardware prefetch still fits inside the recording.
    s.seek(0.05);
    let (mut player, mut src) = mixer(&s);
    // Simulate the asynchronous platform device open without requiring
    // hardware, and don't count idle or decoder time as playback time.
    let output = player.output.take().unwrap();
    let (ready, wait) = mpsc::sync_channel(1);
    player.opening = Some((std::time::Instant::now(), wait));
    s.playing = true;
    assert_eq!(player.advance(&s, 30.), 0.05);
    player.update(Some(&mut s));
    assert!(player.loading());
    assert_eq!(player.advance(&s, 2.), 0.05);
    assert!(ready.send(Ok(output)).is_ok());
    player.update(Some(&mut s));
    start(&mut player, &mut s);
    assert!((player.voices[&id].source.position().unwrap() - 0.05).abs() < 0.001);
    // The mixer can pull 400ms of audio before the first UI presentation.
    assert_eq!(src.by_ref().take(17640 * 2).count(), 17640 * 2);
    let prefetched = player.voices[&id].source.position().unwrap();
    assert!((prefetched - 0.45).abs() < 0.001);
    let first = player.advance(&s, 1.);
    assert_eq!(first, 0.05);
    s.advance_playback(first);
    player.update(Some(&mut s));
    let next = player.advance(&s, 1. / 60.);
    assert_eq!(s.frame(next), 4);
    s.advance_playback(next);
    player.update(Some(&mut s));
    assert_eq!(player.voices[&id].source.position().unwrap(), prefetched);

    // A genuine seek is exact even when the source is already buffered
    // beyond it, and restarts the visual clock at the selected position.
    s.seek(0.35);
    assert_eq!(player.advance(&s, 5.), 0.35);
    player.update(Some(&mut s));
    assert!((player.voices[&id].source.position().unwrap() - 0.35).abs() < 0.001);
    assert_eq!(player.advance(&s, 1.), 0.35);
    player.update(Some(&mut s));
    assert_eq!(s.frame(player.advance(&s, 1. / 60.)), 22);
}

#[test]
fn timing_sonic_starter_audio_when_supplied() {
    let Some(path) = std::env::var_os("EXOMOTION_SONIC_AUDIO_STARTER") else {
        return;
    };
    let project = crate::archive::read(&std::fs::read(path).unwrap()).unwrap();
    let mut s = EditorState::new(project, None);
    let (id, at) = cues(&s)
        .find_map(|c| {
            let at = c.start + 1. / s.fps();
            (at < c.end).then(|| (c.layer.id.clone(), at))
        })
        .expect("starter contains a playable audio clip");
    s.seek(at);
    let source_offset = cues(&s)
        .find(|c| c.layer.id == id)
        .unwrap()
        .offset(at)
        .unwrap();
    let (mut player, _src) = mixer(&s);
    s.playing = true;
    assert_eq!(player.advance(&s, 10.), at);
    start(&mut player, &mut s);
    assert!((player.voices[&id].source.position().unwrap() - source_offset).abs() < 0.001);
    assert_eq!(player.advance(&s, 1.5), at);
    player.update(Some(&mut s));
    assert_eq!(s.frame(player.advance(&s, 1. / s.fps())), s.frame(at) + 1);
}

#[test]
fn timing_repeated_single_frame_trims_keep_original_source_clock() {
    let mut s = state(SILENT);
    let id = s.layers[0].id.clone();
    s.select_layer(Some(id.clone()));
    for f in (1..=24).chain((0..24).rev()) {
        s.seek_frame(f);
        s.trim_selected_to_playhead(true);
        let clip = &s.project.tracks[0].clips[0];
        assert_eq!(clip.source_in_ms, (f as f64 * 1000. / 60.).round() as u64);
        assert_eq!(clip.start_frame, f as u64);
    }
    assert_eq!(s.layers[0].start_sec, 0.);
}

fn dialogue() -> EditorState {
    let mut project = Project::new(
        "blips",
        "Dialogue",
        256,
        128,
        FrameRate {
            numerator: 60,
            denominator: 1,
        },
    );
    project.duration_frames = 120;
    let mut s = EditorState::new(project, None);
    s.add_layer(
        crate::state::LayerKind::Text,
        "Voice",
        "Text",
        egui::Color32::WHITE,
    );
    s.layers[0].text = "A\u{301}B, C".into();
    assert!(crate::inspector::add_catalog_effect(&mut s, "textblips"));
    let params = serde_json::json!({"speed":10,"delay":0.1,"variation":0,"volume":0.5,"pause":0.2});
    s.layers[0].effects[0]
        .parameters
        .extend(params.as_object().unwrap().clone());
    s
}

#[test]
fn local_textblips() {
    // Listen through the real native output path without opening a hardware device.
    let mut s = dialogue();
    let (mut player, mut reader) = mixer(&s);
    s.playing = true;
    player.update(Some(&mut s));
    let output: Vec<_> = (0..2 * 44100)
        .map(|_| reader.next().unwrap_or(0.))
        .collect();
    let peak = |ms: usize| {
        output
            .iter()
            .skip(ms * 44100 * 2 / 1000)
            .take(4410)
            .map(|v| v.abs())
            .fold(0f32, f32::max)
    };
    for start in [100, 200, 700] {
        assert!(peak(start) > 0.05, "{start} ms");
    }
    for quiet in [0, 300, 400, 500, 600] {
        assert!(peak(quiet) < 1e-6, "{quiet} ms");
    }
    s.playing = false;
    player.update(Some(&mut s));
    assert!(player.blips.is_none());
    let params = &mut s.layers[0].effects[0].parameters;
    params.insert("every".into(), 2.into());
    params.insert("volume".into(), 0.25.into());
    s.playing = true;
    player.update(Some(&mut s));
    let softer: Vec<_> = (0..2 * 44100)
        .map(|_| reader.next().unwrap_or(0.))
        .collect();
    let half = softer
        .iter()
        .skip(8820)
        .take(4410)
        .map(|v| v.abs())
        .fold(0f32, f32::max);
    assert!(
        (half / peak(100) - 0.5).abs() < 0.01,
        "halving the gain changed the first blip peak from {} to {half}",
        peak(100)
    );
    assert!(softer.iter().skip(17640).take(4410).all(|v| v.abs() < 1e-6));
    assert!(softer.iter().skip(61740).any(|v| v.abs() > 0.02));
    s.layers[0].muted_audio = true;
    player.update(Some(&mut s));
    assert!(player.blips.is_none());
}

#[cfg(not(target_os = "android"))]
#[test]
fn textblips_export_samples_match_preview_clock() {
    let mut s = dialogue();
    let mut cmd = std::process::Command::new("ffmpeg");
    let file = audio::render::input(&mut cmd, &s).unwrap().unwrap();
    let bytes = std::fs::read(file.path()).unwrap();
    let mut track = blips::Track::build(&s).unwrap();
    assert_eq!(bytes.len(), 2 * 48_000 * 8);
    let mut count = 0;
    for (i, frame) in bytes.chunks_exact(8).enumerate() {
        assert_eq!(frame[..4], frame[4..]);
        let sample = f32::from_le_bytes(frame[..4].try_into().unwrap());
        assert_eq!(sample, track.sample(i as f64 / 48000.));
        if sample.abs() > 0.005 {
            count += 1;
        }
    }
    assert!(count > 3000);
    s.layers[0].effects[0].enabled = false;
    assert!(audio::render::input(&mut cmd, &s).unwrap().is_none());
}

#[test]
#[ignore = "requires EXO_AUDIO_BENCH MP3 fixture"]
fn audio_marker_first_play() {
    let mut s = state(SILENT);
    s.layers.clear();
    s.project.tracks.clear();
    s.project.media.clear();
    let bytes = std::fs::read(std::env::var_os("EXO_AUDIO_BENCH").unwrap()).unwrap();
    let t = std::time::Instant::now();
    let prepared = audio::prepare(bytes).unwrap();
    eprintln!("prepare={:?}", t.elapsed());
    let t = std::time::Instant::now();
    audio::insert_prepared(&mut s, "Tone", prepared, 0).unwrap();
    let imported = t.elapsed();
    s.markers = (0..120).map(|i| i as f32 * 0.25).collect();
    assert!(audio::waveform(&s.project, &s.layers[0]).is_some());
    let (mut player, mut sink) = mixer(&s);
    s.playing = true;
    let start = std::time::Instant::now();
    player.update(Some(&mut s));
    let tick = start.elapsed();
    while player.voices.is_empty() {
        assert!(start.elapsed().as_secs() < 60, "{:?}", s.status);
        std::thread::sleep(std::time::Duration::from_millis(5));
        player.update(Some(&mut s));
    }
    assert!(sink.by_ref().take(4096).any(|x| x.abs() > 0.001));
    eprintln!(
        "import={imported:?} first_update={tick:?} ready={:?}",
        start.elapsed()
    );
    let t = std::time::Instant::now();
    for i in 0..1000 {
        s.playhead_sec = ((i * 113) % 2900) as f32 / 100.;
        s.playing = i % 10 != 0;
        player.update(Some(&mut s));
        assert_eq!(player.voices.len(), usize::from(s.playing));
        sink.by_ref().take(64).for_each(drop);
    }
    eprintln!("1000 updates={:?}", t.elapsed());
}

#[test]
fn cancel_pending_on_pause_and_switch() {
    let mut s = state(SILENT);
    let (mut player, _sink) = mixer(&s);
    for pause in [true, false] {
        s.playing = true;
        player.update(Some(&mut s));
        let signal = player.pending.as_ref().unwrap().cancel.clone();
        if pause {
            s.playing = false;
            player.update(Some(&mut s));
        } else {
            player.update(None);
        }
        assert!(signal.load(Ordering::Relaxed));
        assert!(player.pending.is_none());
    }
}

/// Wall-clock soak with a phone-width timeline, no platform speaker or GPU.
/// The mixer is drained in 1/30 s chunks. Do not infer device FPS from this.
#[test]
#[ignore = "30 minute soak, requires EXO_AUDIO_BENCH"]
fn audio_timeline_soak() {
    use std::time::{Duration, Instant};
    let mut s = state(SILENT);
    s.layers.clear();
    s.project.tracks.clear();
    s.project.media.clear();
    let data = std::fs::read(std::env::var_os("EXO_AUDIO_BENCH").unwrap()).unwrap();
    audio::insert(&mut s, "Soak", data, 0).unwrap();
    s.markers = (0..120).map(|i| i as f32 * 0.25).collect();
    let (mut player, mut sink) = mixer(&s);
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let seconds = std::env::var("EXO_SOAK_SECONDS")
        .map(|s| s.parse::<u64>().unwrap())
        .unwrap_or(1800);
    let start = Instant::now();
    let mut frames = 0_u64;
    let mut longest = Duration::ZERO;
    while start.elapsed() < Duration::from_secs(seconds) {
        let tick = Instant::now();
        let frame = if frames % 600 < 90 {
            (frames * 103) % 1650
        } else {
            (frames * 2) % 1650
        };
        s.seek_frame(frame as i64);
        s.playing = frames % 300 < 290;
        player.update(Some(&mut s));
        assert_eq!(player.voices.len(), usize::from(s.playing));
        assert!(player.clips.len() <= 1);
        sink.by_ref().take(2940).for_each(drop);
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360., 240.),
                )),
                ..Default::default()
            },
            |ui| crate::timeline::draw(ui, &mut s),
        );
        assert!(!output.shapes.is_empty());
        output.drop_without_applying_deltas();
        frames += 1;
        longest = longest.max(tick.elapsed());
        if frames.is_multiple_of(1800) {
            eprintln!(
                "frames {frames} elapsed {:?} max CPU-side tick {longest:?}",
                start.elapsed()
            );
        }
        std::thread::sleep(Duration::from_secs_f64(1. / 30.).saturating_sub(tick.elapsed()));
    }
    eprintln!(
        "frames {frames} elapsed {:?} max CPU-side tick {longest:?}",
        start.elapsed()
    );
}

#[test]
fn audio_curve_source_integral_and_volume_match_the_editor() {
    use crate::animation::{Curve, Motion};
    let mut s = state(SILENT);
    let l = &mut s.layers[0];
    l.speed_keyframes = vec![keyframe(0., 1.), keyframe(1., 3.)];
    l.volume_keyframes = vec![keyframe(0., 100.), keyframe(1., 0.)];
    for (c, half, end) in [
        (Motion::Steps.curve(), 0.625, 1.75),
        (Curve::Hold, 0.5, 1.),
        (Curve::Cubic([0.25, 0.25, 0.75, 0.75]), 0.75, 2.),
    ] {
        l.speed_keyframes[0].curve = Some(c);
        l.volume_keyframes[0].curve = Some(c);
        let clock = audio::SourceClock::new(l);
        assert!((clock.elapsed(0.5) - half).abs() < 0.0001);
        assert!((clock.elapsed(1.) - end).abs() < 0.0001);
        l.sample(0.4, 1., 60.);
        assert!((l.volume - (100. - 100. * c.sample(0.4))).abs() < 0.001);
        assert!((l.speed - (1. + 2. * c.sample(0.4))).abs() < 0.001);
    }
}
