//! The same allowlist backs tools/list, skill_read, MCP resources and HTTP.
pub(super) struct Skill {
    pub topic: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}
impl Skill {
    pub fn route(&self) -> String {
        format!(
            "/mcp/skills/{}",
            if self.topic == "editing" {
                ""
            } else {
                self.topic
            }
        )
    }
}
macro_rules! topic {
    ($name:literal, $title:literal) => {
        Skill {
            topic: $name,
            title: $title,
            body: include_str!(concat!("../../../mcp/skills/", $name, ".md")),
        }
    };
}
pub(super) const ALL: &[Skill] = &[
    Skill {
        topic: "editing",
        title: "Editable motion design",
        body: super::EDITING_SKILL,
    },
    Skill {
        topic: "gallery",
        title: "Gallery walkthrough",
        body: super::GALLERY_SKILL,
    },
    Skill {
        topic: "cuts",
        title: "Timed shots and effects",
        body: super::CUTS_SKILL,
    },
    Skill {
        topic: "media",
        title: "Media and audio transfer",
        body: super::MEDIA_SKILL,
    },
    topic!("null", "Null controllers, binding and Solo preview"),
    topic!("effects", "Effect discovery, animation and pixel checks"),
    topic!("vector", "Editable vector contours and morphs"),
    topic!("drawing", "Freehand ink and brush widths"),
    topic!("color_fill", "Solid, gradient and media fills"),
    topic!("blending_opacity", "Blending and timed opacity"),
    topic!("edit_shape", "Shape geometry and proportions"),
    topic!("edit_group", "Editing children and moving groups"),
    topic!("masks", "Mask, exclude and stencil order"),
    topic!("border_shadow", "Stroke trim, borders and shadows"),
    topic!("rig2d", "Named 2D character cutout joints and poses"),
    topic!(
        "portrait",
        "Single-image portrait rig and on-screen controls"
    ),
    topic!(
        "sky",
        "Sky library, 2D photo/video replacement and 3D environment"
    ),
    topic!(
        "image_studio",
        "Offline cutout, background fill and image enhancement"
    ),
    topic!("sprites", "Sprite-sheet frame selection and looping GIF layers"),
    topic!("world_scroll", "Editable 2D scrolling worlds and parallax"),
    topic!(
        "advanced_shaders",
        "Advanced native surface shaders and GPU cinematic finish"
    ),
    topic!(
        "animation_director",
        "Story animation direction and measured native review"
    ),
    topic!("transform", "Position, scale, pivot and rotation"),
    topic!("keyframes", "Independent channels and cubic curves"),
    topic!("camera", "Camera view and depth"),
    topic!("rotation_3d", "Native perspective rotation"),
    topic!("scene3d", "Native 3D Studio, model imports and animation"),
    topic!("text", "Editable titles and imported fonts"),
    topic!("timeline", "Move, trim, split and beat markers"),
    topic!("layers", "Select, order, align and duplicate"),
    topic!("presets", "Style presets and effect favorites"),
    topic!("audio", "Sound placement, fades and speed"),
    topic!(
        "elevenlabs",
        "Saved ElevenLabs voice-over profiles and timing"
    ),
    topic!("preview", "Preview quality, inspection and playback"),
    topic!("projects", "Project selection, backup and recovery"),
    topic!("export", "Temporary renders and editable archives"),
    topic!("video", "Video and GIF framing"),
    topic!("templates", "Editable template inspection"),
    topic!(
        "story_assets",
        "Reuse durable private story characters and locations"
    ),
    topic!("exojoint", "Compile portable editable 2D cutout characters"),
    topic!("color_animation", "Animated palette changes"),
];
pub(super) fn find(topic: &str) -> Option<&'static Skill> {
    ALL.iter().find(|s| s.topic == topic)
}
pub(super) fn at(path: &str) -> Option<&'static Skill> {
    let path = path.strip_suffix('/').unwrap_or(path);
    if path == "/mcp/skills" {
        return find("editing");
    }
    find(path.strip_prefix("/mcp/skills/")?)
}
