//! One timeline drives both visible graphemes and the preview/export sound.
//! The timeline stores events rather than a clip-sized silent PCM buffer.
use super::{EditorState, Layer, LayerKind, MediaKind, Pcm};
use crate::motion_effects as fx;
use exomotion_shared::project::Effect;
use std::{
    collections::HashMap,
    f32::consts::TAU,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;

struct Step {
    index: usize,
    time: f64,
    sound: bool,
}

fn steps<'a>(text: &'a str, e: &'a Effect, fps: f32) -> impl Iterator<Item = Step> + 'a {
    let mut next = fx::value(e, "delay", 0., 0.).max(0.) as f64;
    let mut letter = 0;
    text.graphemes(true).enumerate().map(move |(index, g)| {
        let time = next;
        let frame = time as f32 * fps;
        let speed = fx::value(e, "speed", frame, 30.).clamp(1., 120.);
        next += 1. / speed as f64;
        let c = g.chars().next().unwrap();
        let mut sound = false;
        if c.is_alphanumeric() {
            let every = fx::value(e, "every", frame, 1.).round().clamp(1., 8.) as usize;
            sound = letter % every == 0;
            letter += 1;
        } else if matches!(
            c,
            '.' | ','
                | '!'
                | '?'
                | ':'
                | ';'
                | '…'
                | '。'
                | '、'
                | '，'
                | '！'
                | '？'
                | '؟'
                | '،'
                | '؛'
        ) {
            next += fx::value(e, "pause", frame, 0.25).clamp(0., 3.) as f64;
        }
        Step { index, time, sound }
    })
}

pub(crate) fn visible(text: &str, e: &Effect, frame: f32, fps: f32) -> usize {
    if fx::value(e, "reveal", frame, 1.) < 0.5 {
        return usize::MAX;
    }
    let until = (frame / fps.max(1.)) as f64 + 1e-6;
    steps(text, e, fps)
        .take_while(|step| step.time <= until)
        .count()
}

struct Cue<'a> {
    layer: &'a Layer,
    effect: &'a Effect,
    start: f32,
    end: f32,
}

fn cues(s: &EditorState) -> Vec<Cue<'_>> {
    fn collect<'a>(layers: &'a [Layer], start: f32, end: f32, out: &mut Vec<Cue<'a>>) {
        for layer in layers.iter().filter(|l| l.visible && !l.muted_audio) {
            let start = start.max(layer.start_sec);
            let end = end.min(layer.end_sec);
            if end <= start {
                continue;
            }
            if !layer.children.is_empty() {
                collect(&layer.children, start, end, out);
            }
            if layer.kind == LayerKind::Text && !layer.text.is_empty() {
                for effect in layer
                    .effects
                    .iter()
                    .filter(|e| e.enabled && e.strength > 0. && fx::key(e) == "textblips")
                {
                    out.push(Cue {
                        layer,
                        effect,
                        start,
                        end,
                    });
                }
            }
        }
    }
    let mut result = Vec::new();
    collect(&s.layers, 0., s.duration_sec, &mut result);
    if s.null_preview && s.null_solo {
        let controller = s.preview_controller();
        result.retain(|cue| controller.is_some_and(|n| s.follows_null(cue.layer, &n.id)));
    }
    result
}

// Avoid rebuilding events and decoding custom audio on every preview frame.
pub(super) fn signature(s: &EditorState) -> Option<u64> {
    let cues = cues(s);
    if cues.is_empty() {
        return None;
    }
    let mut hash = DefaultHasher::new();
    s.fps().to_bits().hash(&mut hash);
    for cue in cues {
        let e = cue.effect;
        cue.layer.text.hash(&mut hash);
        for x in [cue.layer.start_sec, cue.start, cue.end, e.strength] {
            x.to_bits().hash(&mut hash)
        }
        e.parameters.hash(&mut hash);
        for (name, keys) in &e.keyframes {
            name.hash(&mut hash);
            for k in keys {
                (k.frame, &k.value, k.interpolation as u8).hash(&mut hash);
            }
        }
    }
    for media in s
        .project
        .media
        .iter()
        .filter(|m| m.kind == MediaKind::Audio)
    {
        (&media.id, media.uri.as_ptr()).hash(&mut hash);
    }
    for track in &s.project.tracks {
        (&track.name, track.clips.first().map(|c| &c.media_id)).hash(&mut hash);
    }
    Some(hash.finish())
}

struct Event {
    start: f64,
    begin: f64,
    end: f64,
    voice: u8,
    gain: f32,
    pitch: f32,
    sample: Option<Arc<Pcm>>,
}

impl Event {
    fn value(&self, absolute: f64) -> f32 {
        let t = (absolute - self.start) as f32;
        let remaining = (self.end - absolute) as f32;
        // Short ramps prevent discontinuities at onset, release, and layer trims.
        let envelope = (t * 1200.).min(1.) * (remaining * 400.).min(1.);
        let dry = if let Some(sample) = &self.sample {
            let p = t * self.pitch * sample.rate as f32;
            let channels = sample.channels as usize;
            let i = p as usize * channels;
            let mut value = 0.;
            for c in i..i + channels {
                let a = sample.samples.get(c).copied().unwrap_or(0.);
                let b = sample.samples.get(c + channels).copied().unwrap_or(a);
                value += a + (b - a) * p.fract();
            }
            value / channels as f32
        } else {
            // Nine short speech and key-click timbres. Phase is relative to
            // onset so random access gives the same samples as continuous play.
            let phase = t * TAU * self.pitch;
            let sine = |hz: f32| (phase * hz).sin();
            let wave = match self.voice {
                0 => sine(580. + 2100. * t) + 0.28 * sine(1160.),
                1 => sine(420.) * 0.8,
                2 => sine(155.) + 0.45 * sine(308.),
                3 => sine(980. + 5800. * t),
                4 => (phase * 340. + 2. * sine(210.)).sin(),
                5 => sine(710. + 14000. * t) * (1. + 0.2 * sine(80.)),
                6 => {
                    let r = fx::noise((t * self.pitch * 14000.) as i32, 0, 5) * 2. - 1.;
                    (r * 0.65 + sine(1630.) * 0.35) * (-110. * t).exp()
                }
                7 => sine(760.).signum() * 0.65,
                _ => sine(246.) + 0.5 * sine(1370.) + 0.25 * sine(1920.),
            };
            0.42 * wave * (-40. * t).exp()
        };
        dry * envelope * self.gain
    }
}

fn custom<'a>(
    s: &'a EditorState,
    e: &Effect,
    frame: f32,
    cache: &mut HashMap<&'a str, Arc<Pcm>>,
) -> Result<Arc<Pcm>, String> {
    let name = e
        .keyframes
        .get("customSound")
        .and_then(|keys| {
            let at = keys.partition_point(|k| k.frame as f32 <= frame);
            keys.get(at.saturating_sub(1)).map(|key| &key.value)
        })
        .or_else(|| e.parameters.get("customSound"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let mut matching = s
        .project
        .tracks
        .iter()
        .filter(|t| t.name == name || t.id == name)
        .filter_map(|t| t.clips.first());
    let clip = matching.next();
    let media = s
        .project
        .media
        .iter()
        .find(|m| {
            m.kind == MediaKind::Audio && (m.id == name || clip.is_some_and(|c| c.media_id == m.id))
        })
        .ok_or_else(|| {
            format!("Text Blips needs an imported audio name or ID. No match for ‘{name}’.")
        })?;
    if matching.next().is_some() {
        return Err("Multiple clips have that name. Enter the audio ID for Text Blips.".into());
    }
    if let Some(value) = cache.get(media.id.as_str()) {
        return Ok(value.clone());
    }
    let mut sample = super::decode(super::bytes(&media.uri)?, super::MAX_SAMPLES)?;
    sample
        .samples
        .truncate(sample.rate as usize / 4 * sample.channels as usize);
    if cache.values().map(|p| p.samples.len()).sum::<usize>() + sample.samples.len()
        > super::MAX_SAMPLES
    {
        return Err("Too many custom Text Blips samples".into());
    }
    let sample = Arc::new(sample);
    cache.insert(&media.id, sample.clone());
    Ok(sample)
}

pub(super) struct Track {
    events: Vec<Event>,
    first: usize,
    end: f64,
}

impl Track {
    pub(super) fn build(s: &EditorState) -> Result<Self, String> {
        let mut events = Vec::new();
        let mut cache = HashMap::new();
        let fps = s.fps();
        let mut end = 0f64;
        for cue in cues(s) {
            let e = cue.effect;
            for step in steps(&cue.layer.text, e, fps) {
                let start = cue.layer.start_sec as f64 + step.time;
                if start >= cue.end as f64 {
                    break;
                }
                if !step.sound {
                    continue;
                }
                let f = step.time as f32 * fps;
                let v = |id, d| fx::value(e, id, f, d);
                let gain = v("volume", 0.6).clamp(0., 1.) * e.strength.min(1.);
                if gain <= 0. {
                    continue;
                }
                let voice = v("voice", 0.).round() as u8;
                let jitter = fx::noise(step.index as i32, 0, v("seed", 1.).to_bits()) * 2. - 1.;
                let pitch = 2f32
                    .powf((v("pitch", 0.) + jitter * v("variation", 1.)).clamp(-36., 36.) / 12.);
                let (duration, sample) = if voice == 9 {
                    let pcm = custom(s, e, f, &mut cache)?;
                    (pcm.seconds() / pitch as f64, Some(pcm))
                } else {
                    (if voice == 6 { 0.022 } else { 0.042 }, None)
                };
                let stop = (start + duration).min(cue.end as f64);
                if stop <= cue.start as f64 {
                    continue;
                }
                end = end.max(stop);
                events.push(Event {
                    start,
                    begin: start.max(cue.start as f64),
                    end: stop,
                    voice,
                    gain,
                    pitch,
                    sample,
                });
            }
        }
        events.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(Self {
            events,
            first: 0,
            end,
        })
    }
    pub(super) fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
    pub(super) fn end(&self) -> f64 {
        self.end
    }
    /// Called with monotone sample times. Seeking opens a fresh cursor.
    pub(super) fn sample(&mut self, time: f64) -> f32 {
        while self.events.get(self.first).is_some_and(|e| e.end <= time) {
            self.first += 1;
        }
        self.events[self.first..]
            .iter()
            .take_while(|e| e.start <= time)
            .filter(|e| e.begin <= time && e.end > time)
            .map(|e| e.value(time))
            .sum()
    }
}
