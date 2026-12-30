//! Small native syntax highlighter for effect source. No parser/runtime dependency.
use eframe::egui::{self, Color32, FontId, TextStyle};
use egui::text::{LayoutJob, TextFormat};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CodeLanguage {
    Wgsl,
    Json,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Token {
    Plain,
    Keyword,
    Type,
    Number,
    String,
    Comment,
    Function,
    Punctuation,
}
fn word_token(word: &str, language: CodeLanguage, following: &str) -> Token {
    if matches!(word, "true" | "false" | "null") {
        return Token::Keyword;
    }
    if language == CodeLanguage::Json {
        return Token::Plain;
    }
    if matches!(
        word,
        "fn" | "let"
            | "var"
            | "const"
            | "override"
            | "return"
            | "if"
            | "else"
            | "switch"
            | "case"
            | "default"
            | "break"
            | "continue"
            | "discard"
            | "for"
            | "while"
            | "loop"
            | "continuing"
            | "struct"
            | "enable"
            | "alias"
            | "diagnostic"
    ) {
        Token::Keyword
    } else if matches!(
        word,
        "f32"
            | "f16"
            | "i32"
            | "u32"
            | "bool"
            | "vec2"
            | "vec3"
            | "vec4"
            | "vec2f"
            | "vec3f"
            | "vec4f"
            | "vec2i"
            | "vec3i"
            | "vec4i"
            | "vec2u"
            | "vec3u"
            | "vec4u"
            | "mat2x2f"
            | "mat3x3f"
            | "mat4x4f"
            | "array"
            | "sampler"
            | "texture_2d"
            | "ptr"
    ) {
        Token::Type
    } else if following.trim_start().starts_with('(') {
        Token::Function
    } else {
        Token::Plain
    }
}
fn spans(s: &str, language: CodeLanguage) -> Vec<(std::ops::Range<usize>, Token)> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let start = i;
        let token = if language == CodeLanguage::Wgsl && b[i..].starts_with(b"//") {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            Token::Comment
        } else if language == CodeLanguage::Wgsl && b[i..].starts_with(b"/*") {
            i += 2;
            let mut depth = 1;
            while i < b.len() && depth > 0 {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            Token::Comment
        } else if b[i] == b'"' {
            i += 1;
            while i < b.len() {
                if b[i] == b'\\' {
                    i = (i + 2).min(b.len());
                } else if b[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            Token::String
        } else if b[i].is_ascii_digit()
            || (b[i] == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i += 1;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'.'
                    || b[i] == b'_'
                    || ((b[i] == b'+' || b[i] == b'-')
                        && matches!(b[i - 1], b'e' | b'E' | b'p' | b'P')))
            {
                i += 1;
            }
            Token::Number
        } else if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            word_token(&s[start..i], language, &s[i..])
        } else {
            let ch = s[i..].chars().next().expect("valid UTF-8");
            i += ch.len_utf8();
            if ch.is_ascii_punctuation() {
                Token::Punctuation
            } else {
                Token::Plain
            }
        };
        // Escaped UTF-8 in malformed draft strings must never split code points.
        while i < b.len() && !s.is_char_boundary(i) {
            i += 1;
        }
        if let Some((range, previous)) = out.last_mut() {
            let range: &mut std::ops::Range<usize> = range;
            if *previous == token {
                range.end = i;
                continue;
            }
        }
        out.push((start..i, token));
    }
    out
}
fn color(t: Token, dark: bool, plain: Color32) -> Color32 {
    match (t, dark) {
        (Token::Plain, _) => plain,
        (Token::Keyword, true) => Color32::from_rgb(221, 158, 255),
        (Token::Type, true) => Color32::from_rgb(104, 214, 222),
        (Token::Number, true) => Color32::from_rgb(255, 196, 123),
        (Token::String, true) => Color32::from_rgb(173, 222, 143),
        (Token::Comment, true) => Color32::from_rgb(135, 156, 173),
        (Token::Function, true) => Color32::from_rgb(126, 181, 255),
        (Token::Punctuation, true) => Color32::from_rgb(174, 187, 211),
        (Token::Keyword, false) => Color32::from_rgb(112, 34, 154),
        (Token::Type, false) => Color32::from_rgb(0, 103, 113),
        (Token::Number, false) => Color32::from_rgb(150, 73, 0),
        (Token::String, false) => Color32::from_rgb(36, 111, 40),
        (Token::Comment, false) => Color32::from_rgb(93, 110, 125),
        (Token::Function, false) => Color32::from_rgb(13, 73, 158),
        (Token::Punctuation, false) => Color32::from_rgb(70, 87, 106),
    }
}
#[derive(Clone)]
struct Cache {
    source: String,
    language: CodeLanguage,
    dark: bool,
    plain: Color32,
    font: FontId,
    job: LayoutJob,
}
fn highlight(
    s: &str,
    language: CodeLanguage,
    dark: bool,
    plain: Color32,
    font: FontId,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    // An oversized pasted draft remains editable and validation rejects it at save.
    if s.len() > 64 * 1024 {
        job.append(s, 0., TextFormat::simple(font, plain));
        return job;
    }
    for (range, token) in spans(s, language) {
        job.append(
            &s[range],
            0.,
            TextFormat::simple(font.clone(), color(token, dark, plain)),
        );
    }
    job
}
pub(super) fn code_editor(ui: &mut egui::Ui, source: &mut String, lang: CodeLanguage) -> bool {
    let p = crate::theme::palette();
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(if lang == CodeLanguage::Wgsl {
                "WGSL"
            } else {
                "JSON"
            })
            .strong()
            .color(p.accent)
            .size(11.),
        );
        ui.label(
            egui::RichText::new(format!(
                "{} lines · {} bytes",
                source.lines().count().max(1),
                source.len()
            ))
            .size(10.)
            .color(p.text_muted),
        );
    });
    let cache_id = ui.make_persistent_id("syntax-cache");
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, width: f32| {
        let font = TextStyle::Monospace.resolve(ui.style());
        let dark = ui.visuals().dark_mode;
        let plain = ui.visuals().text_color();
        let s = buf.as_str();
        let cached = ui.ctx().data(|d| d.get_temp::<Cache>(cache_id));
        let mut job = match cached {
            Some(c)
                if c.source == s
                    && c.language == lang
                    && c.dark == dark
                    && c.plain == plain
                    && c.font == font =>
            {
                c.job
            }
            _ => {
                let job = highlight(s, lang, dark, plain, font.clone());
                if s.len() <= 64 * 1024 {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            cache_id,
                            Cache {
                                source: s.into(),
                                language: lang,
                                dark,
                                plain,
                                font,
                                job: job.clone(),
                            },
                        )
                    });
                }
                job
            }
        };
        job.wrap.max_width = width;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    ui.add(
        egui::TextEdit::multiline(source)
            .code_editor()
            .desired_width(f32::INFINITY)
            .desired_rows(16)
            .layouter(&mut layouter),
    )
    .changed()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlighting_preserves_utf8_and_classifies_shader_and_json() {
        for (s,lang) in [("/* outer /* 内 */ */\nfn effect(uv: vec2f) -> vec4f { let n = 0.5; return current(uv); }",CodeLanguage::Wgsl),("{\"name\": \"Mika 🌸\", \"value\": 1.0e-3, \"enabled\": true}",CodeLanguage::Json),("\"bad\\🌸\n",CodeLanguage::Json)]{
            let parts=spans(s,lang);
            assert_eq!(parts.iter().map(|(r,_)|&s[r.clone()]).collect::<String>(),s);
            assert!(parts.iter().any(|(_,t)| *t != Token::Plain));
            let job=highlight(s,lang,true,Color32::WHITE,FontId::monospace(13.));
            assert_eq!(job.text,s);
            assert!(!job.sections.is_empty());
        }
        let sp = spans(
            "fn effect(uv: vec2f) { return current(uv); } // note",
            CodeLanguage::Wgsl,
        );
        for token in [Token::Keyword, Token::Type, Token::Function, Token::Comment] {
            assert!(sp.iter().any(|(_, t)| *t == token));
        }
    }
}
