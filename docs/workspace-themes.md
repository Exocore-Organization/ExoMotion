# Workspace themes

Exocore is the default workspace for new installations and for settings created before workspace preferences existed. The original graphite and periwinkle visual identity uses a studio dashboard, text-based resource navigation, a horizontal desktop command strip, left-hand property index, full-width timeline, and independent Canvas, Timeline, Properties and Insert workspaces on phones. Classic retains the previous ExoMotion workspace arrangement.

Open **Settings → Themes → Open**, then choose Exocore or Classic. **Close** collapses the theme catalogue; the active theme remains visible. New themes share the same list. The selection is independent of Light, Dark or System appearance and is saved in the local `settings.json` alongside other preferences. It does not change project files, media, render colors, layers, imported packs, effects, keyframes or MCP commands. No engine rebuild or app restart is needed to switch presentations.

Both layouts share the native project library, editor, inspector, 2D/3D tools, packs, audio/voice tools, rendering, export and MCP implementation. Classic is not an affiliated third-party theme.

## Verification

The `Exocore workspace QA` workflow compiles the native test target, exercises both workspace variants in phone, tablet and desktop widths and runs the editor regression suite. It also captures actual native-rendered JPEG previews of Home, Settings, the editor, and the original phone timeline/properties/insert screens. Physical Android and Windows runtime behavior require platform-specific testing before a signed production release.
